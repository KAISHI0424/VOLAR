//! Error checks (T503, T514): VOLAR's load of an `.avl` or `.mass` file as
//! LSP diagnostics.
//!
//! The file is loaded exactly as `volar check` loads it
//! ([`volar_geom::input::load_avl_bytes`]), so the editor shows the same
//! warnings and the same error, with the same messages.

use std::path::{Path, PathBuf};

use lsp_types::{Diagnostic, DiagnosticSeverity, Position, Range, Uri};
use volar_io::text::{UTF8_MARK, decode, is_utf16, latin1_bytes};

/// The `source` every VOLAR diagnostic carries.
pub const SOURCE: &str = "volar";

/// The bytes VOLAR loads for an open document: the bytes the editor saves,
/// so AVL's limits count them as `volar check` counts the saved file's.
/// That is the file's bytes on disk when they read as exactly the editor's
/// text, a byte per character for an edited file that is Latin-1 on disk
/// (T3195; an editor shows its letters only when it reads it, and so saves
/// it, as Latin-1), and otherwise the text as UTF-8, the default of editors.
/// An editor shows a file without its byte order mark and saves it with the
/// same one (T3213): such a file's bytes start with it, and a UTF-16 file's
/// are those on disk.
pub fn load_bytes(text: &str, path: Option<&Path>) -> Vec<u8> {
    let Some(disk) = path.and_then(|p| std::fs::read(p).ok()) else {
        return text.as_bytes().to_vec();
    };
    if is_utf16(&disk) {
        return disk;
    }
    if let Some(rest) = disk.strip_prefix(UTF8_MARK) {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        return [UTF8_MARK, unmarked_bytes(text, rest).as_slice()].concat();
    }
    unmarked_bytes(text, &disk)
}

/// [`load_bytes`] of a file that is `disk` without a byte order mark.
fn unmarked_bytes(text: &str, disk: &[u8]) -> Vec<u8> {
    let saved = decode(disk);
    if saved.text == text {
        return disk.to_vec();
    }
    saved
        .latin1
        .then(|| latin1_bytes(text))
        .flatten()
        .unwrap_or_else(|| text.as_bytes().to_vec())
}

/// The text of a file's bytes, read as VOLAR reads them.
pub fn file_text(bytes: &[u8]) -> String {
    decode(bytes).text.into_owned()
}

/// Diagnostics for the text of an `.avl` file at `path` (if it has one on
/// disk). Airfoil and body files are looked up in the file's folder.
pub fn avl_diagnostics(text: &str, path: Option<&Path>) -> Vec<Diagnostic> {
    let dir = path.and_then(Path::parent).unwrap_or(Path::new(""));
    let bytes = load_bytes(text, path);
    match volar_geom::input::load_avl_bytes(&bytes, dir) {
        Ok(file) => {
            let latin1 = decode(&bytes).latin1;
            let mesh = volar_geom::mesh::Mesh::from_avl(&file, dir, latin1).ok();
            let mesh = mesh.as_ref();
            file.warnings
                .iter()
                .map(|w| diagnostic(text, w.line, 1, DiagnosticSeverity::WARNING, &w.message))
                .chain(both_planes(text, &file))
                .chain(mesh.and_then(|m| wake_lag_hint(text, m)))
                .chain(empty_surfaces(text, &file))
                .chain(control_notes(text, &file))
                .chain(bare_sections(text, &file, dir))
                .chain(turned_fins(text, &file, dir))
                .chain(lone_halves(text, &file))
                .chain(reference_doubts(text, &file))
                // T3014: the wakes whose vortex cores reach a tail.
                .chain(mesh.map_or(Vec::new(), |m| {
                    let cores = m.wake_cores(file.header.core_used());
                    crate::cores::core_hints(text, &file, &cores)
                }))
                // T3964: surfaces that meet but have different components.
                .chain(mesh.map_or(Vec::new(), |m| {
                    let splits = m.split_wings(file.header.core_used());
                    let mut all = crate::split_wings::split_hints(text, &file, &splits);
                    // T3968: and those whose strips differ much in width there.
                    let uneven = m.uneven_joints(&file, dir);
                    all.extend(crate::split_wings::uneven_hints(text, &file, &uneven));
                    all
                }))
                .collect()
        }
        Err(e) => vec![diagnostic(
            text,
            e.line,
            e.column,
            DiagnosticSeverity::ERROR,
            &e.message,
        )],
    }
}

/// T3129: `volar check`'s note on both symmetry planes
/// ([`volar_geom::input::BothPlanes`]), on the file's `iYsym` and `iZsym`.
fn both_planes(text: &str, file: &volar_io::avl::AvlFile) -> Option<Diagnostic> {
    use crate::layout::{Data, Role, roles};
    let note = volar_geom::input::BothPlanes::of(file)?.to_string();
    let rows = roles(text);
    let row = rows.iter().find(|r| r.role == Role::Data(Data::Symmetry))?;
    let info = DiagnosticSeverity::INFORMATION;
    // A tab stays at the line's start; AVL's READ skips it.
    let line = row.line.text;
    let flags = line.trim_start_matches(char::is_whitespace);
    let column = row.line.column + line.chars().count() - flags.chars().count();
    let mut d = diagnostic(text, row.line.number, column, info, &note);
    d.range.end.character = d.range.start.character + flags_width(flags);
    Some(d)
}

/// The width of the first two numbers of `line`, which starts with the first.
fn flags_width(line: &str) -> u32 {
    let separator = |c: char| c.is_whitespace() || c == ',';
    let first = line.find(separator).unwrap_or(line.len());
    let rest = line[first..].trim_start_matches(separator);
    let second = rest.find(separator).unwrap_or(rest.len());
    (line.len() - rest.len() + second) as u32
}

/// T2763: `volar check`'s note on a model whose surfaces all share one
/// `COMPONENT` though one lies behind another
/// (`volar_geom::mesh::NoWakeLag`), on the first `COMPONENT` number. A hint:
/// AVL reads such a file as it should, only the rate terms find no wake lag.
fn wake_lag_hint(text: &str, mesh: &volar_geom::mesh::Mesh) -> Option<Diagnostic> {
    use crate::layout::{Data, Role, roles};
    let note = mesh.no_wake_lag()?.to_string();
    let rows = roles(text);
    let row = rows
        .iter()
        .find(|r| r.role == Role::Data(Data::Component))?;
    let column = row.line.column;
    let hint = DiagnosticSeverity::HINT;
    Some(diagnostic(text, row.line.number, column, hint, &note))
}

/// T2778: a note on the `Nchordwise` of each surface that has no vortex
/// element, in the words of `volar check` (T2777, T3085).
fn empty_surfaces(text: &str, file: &volar_io::avl::AvlFile) -> Vec<Diagnostic> {
    let empty = volar_geom::input::EmptySurfaces::of(file);
    let of = |&k: &usize| {
        let s = &file.surfaces[k];
        let message = empty.note(file, k).unwrap_or_default();
        let line = nth_line(text, s.line.saturating_sub(1));
        let blank = line.chars().take_while(|c| c.is_whitespace()).count();
        let number = line.trim_start().split([' ', '\t', ',']).next();
        let width = number.unwrap_or("").encode_utf16().count() as u32;
        let info = DiagnosticSeverity::INFORMATION;
        let mut d = diagnostic(text, s.line, blank + 1, info, &message);
        d.range.end.character = d.range.start.character + width;
        d
    };
    empty.surfaces.iter().map(of).collect()
}

/// T3631: `volar check`'s note on the sections without an airfoil among
/// cambered ones ([`volar_geom::bare_sections::BareSections`]), on the numbers
/// of each.
fn bare_sections(text: &str, file: &volar_io::avl::AvlFile, dir: &Path) -> Vec<Diagnostic> {
    let info = DiagnosticSeverity::INFORMATION;
    let all = volar_geom::bare_sections::BareSections::of(file, dir);
    let of = |b: &volar_geom::bare_sections::BareSections| -> Vec<Diagnostic> {
        let note = b.to_string();
        (b.lines.iter())
            .map(|&line| diagnostic(text, line, 1, info, &note))
            .collect()
    };
    all.iter().flat_map(of).collect()
}

/// T4049: `volar check`'s note on reference values that belong to half the wing
/// or to other units ([`volar_geom::reference_size::ReferenceDoubt`]), on each
/// value that it is about.
fn reference_doubts(text: &str, file: &volar_io::avl::AvlFile) -> Vec<Diagnostic> {
    use crate::layout::{Data, Role, roles};
    let doubts = volar_geom::reference_size::ReferenceDoubt::of(file);
    if doubts.is_empty() {
        return Vec::new();
    }
    let rows = roles(text);
    let Some(row) = rows.iter().find(|r| r.role == Role::Data(Data::RefDims)) else {
        return Vec::new();
    };
    // The bytes of the line's numbers: Sref, Cref and Bref.
    let line = row.line.text;
    let separator = |c: char| c.is_whitespace() || c == ',';
    let mut numbers = Vec::new();
    let mut at = 0;
    for part in line.split(separator) {
        if !part.is_empty() {
            numbers.push(at..at + part.len());
        }
        at += part.len() + 1;
    }
    let mut marks = Vec::new();
    for doubt in &doubts {
        let note = doubt.to_string();
        for value in doubt.values() {
            let place = if *value == "Sref" { 0 } else { 2 };
            let Some(span) = numbers.get(place).cloned() else {
                continue;
            };
            let column = row.line.column + line[..span.start].chars().count();
            let info = DiagnosticSeverity::INFORMATION;
            let mut d = diagnostic(text, row.line.number, column, info, &note);
            d.range.end.character = d.range.start.character + span.len() as u32;
            marks.push(d);
        }
    }
    marks
}

/// T4047: `volar check`'s note on a surface that is on one side only
/// ([`volar_geom::lone_halves::LoneHalf`]), on the surface's numbers.
fn lone_halves(text: &str, file: &volar_io::avl::AvlFile) -> Vec<Diagnostic> {
    let info = DiagnosticSeverity::INFORMATION;
    let of = |h: &volar_geom::lone_halves::LoneHalf| {
        diagnostic(text, file.surfaces[h.surface].line, 1, info, &h.to_string())
    };
    let all = volar_geom::lone_halves::LoneHalf::of(file);
    all.iter().map(of).collect()
}

/// T4046: `volar check`'s note on a surface in the plane of symmetry that is
/// cambered or set at an angle ([`volar_geom::turned_fins::TurnedFin`]), on the
/// numbers of each such section.
fn turned_fins(text: &str, file: &volar_io::avl::AvlFile, dir: &Path) -> Vec<Diagnostic> {
    let info = DiagnosticSeverity::INFORMATION;
    let of = |t: volar_geom::turned_fins::TurnedFin| -> Vec<Diagnostic> {
        let note = t.to_string();
        (t.sections.iter())
            .map(|c| diagnostic(text, c.line, 1, info, &note))
            .collect()
    };
    let all = volar_geom::turned_fins::TurnedFin::of(file, dir);
    all.into_iter().flat_map(of).collect()
}

/// `volar check`'s notes on a control that moves nothing (T3215) and on one
/// that a run file can't name (T3573), on the name in each of its `CONTROL`
/// lines.
fn control_notes(text: &str, file: &volar_io::avl::AvlFile) -> Vec<Diagnostic> {
    use crate::layout::{Data, Role, roles};
    use volar_geom::input::{IdleControl, MisreadControl};
    let idle = IdleControl::of(file).into_iter();
    let misread = MisreadControl::of(file).into_iter();
    let notes: Vec<(String, String)> = idle
        .map(|c| (c.to_string(), c.name))
        .chain(misread.map(|c| (c.to_string(), c.name)))
        .collect();
    if notes.is_empty() {
        return Vec::new();
    }
    let info = DiagnosticSeverity::INFORMATION;
    let mut out = Vec::new();
    let rows = roles(text);
    for row in rows.iter().filter(|r| r.role == Role::Data(Data::Control)) {
        // AVL's name ends at the first blank (a tab is none) and keeps 16
        // bytes.
        let line = row.line.text;
        let blank = line.len() - line.trim_start_matches(' ').len();
        let name = line[blank..].split(' ').next().unwrap_or_default();
        let is = |own: &str| own == name || own.len() > 12 && name.starts_with(own);
        for (note, _) in notes.iter().filter(|(_, own)| is(own)) {
            let (at, column) = (row.line.number, row.line.column + blank);
            let mut d = diagnostic(text, at, column, info, note);
            let width = name.encode_utf16().count() as u32;
            d.range.end.character = d.range.start.character + width;
            out.push(d);
        }
    }
    out
}

/// Diagnostics for the text of a `.mass` file at `path` (if it has one on
/// disk): the lines AVL skips and the text it drops, as warnings
/// ([`volar_io::mass::parse_mass_bytes`], which never fails), and as
/// information a unit's name with another one's size, (T3938) a center of
/// gravity far outside the airplane of the model beside it, (T3935) a row whose
/// inertias no solid body has and (T3858) a `g` or
/// `rho` that a file with named units doesn't set.
pub fn mass_diagnostics(text: &str, path: Option<&Path>) -> Vec<Diagnostic> {
    let bytes = load_bytes(text, path);
    let latin1 = decode(&bytes).latin1;
    let uri = path.and_then(path_to_uri);
    let mixups = volar_io::text::with_latin1_widths(latin1, || crate::mass::unit_mixups(text));
    let file = volar_io::mass::parse_mass_bytes(&bytes);
    // T3858: at the first line that sets anything, as the missing one has none.
    let first = volar_io::text::with_latin1_widths(latin1, || crate::mass::first_parameter(text));
    let not_set = file.not_set();
    file.warnings
        .iter()
        .map(|w| {
            let mut d = diagnostic(text, w.line, 1, DiagnosticSeverity::WARNING, &w.message);
            // T2451: a parameter set again points at the line it replaces.
            if let Some(uri) = &uri
                && let Some(before) = w
                    .message
                    .split_once("(before on line ")
                    .and_then(|(_, r)| r.split_once(')'))
                    .and_then(|(n, _)| n.parse::<usize>().ok())
            {
                let earlier = diagnostic(text, before, 1, DiagnosticSeverity::WARNING, "");
                let name = w.message.split(' ').next().unwrap_or("");
                d.related_information = Some(vec![lsp_types::DiagnosticRelatedInformation {
                    location: lsp_types::Location::new(uri.clone(), earlier.range),
                    message: format!("{name} set before here; AVL drops this value"),
                }]);
            }
            d
        })
        // T2536: a unit line naming ft with ft's size in m.
        .chain(mixups.iter().map(|m| {
            diagnostic(
                text,
                m.row as usize + 1,
                1,
                DiagnosticSeverity::INFORMATION,
                &crate::mass::unit_mixup_message(m),
            )
        }))
        // T3938: a center of gravity far outside the airplane of the model
        // beside it, where the units stand.
        .chain(
            (path.and_then(crate::run::model_beside))
                .and_then(|avl| volar_geom::far_center::far_mass_center(&avl, &file))
                .map(|m| diagnostic(text, first, 1, DiagnosticSeverity::INFORMATION, &m)),
        )
        // T3935: a row with the inertias of no body.
        .chain(file.odd_inertias().iter().map(|(line, message)| {
            diagnostic(text, *line, 1, DiagnosticSeverity::INFORMATION, message)
        }))
        .chain(not_set.iter().map(|(_, message)| {
            diagnostic(text, first, 1, DiagnosticSeverity::INFORMATION, message)
        }))
        .collect()
}

/// A diagnostic covering a whole 1-based line (line 0: the first line).
pub fn line_diagnostic(
    text: &str,
    line: usize,
    severity: DiagnosticSeverity,
    message: &str,
) -> Diagnostic {
    diagnostic(text, line, 1, severity, message)
}

/// A diagnostic from a 1-based line and 1-based character column, running
/// to the end of that line. Line 0 (no line known) means the first line.
pub(crate) fn diagnostic(
    text: &str,
    line: usize,
    column: usize,
    severity: DiagnosticSeverity,
    message: &str,
) -> Diagnostic {
    let row = line.saturating_sub(1);
    let line_text = nth_line(text, row);
    let utf16 = |chars: usize| -> u32 {
        line_text
            .chars()
            .take(chars)
            .map(|c| c.len_utf16() as u32)
            .sum()
    };
    let start = utf16(column.saturating_sub(1));
    let end = utf16(usize::MAX).max(start);
    Diagnostic {
        range: Range::new(
            Position::new(row as u32, start),
            Position::new(row as u32, end),
        ),
        severity: Some(severity),
        source: Some(SOURCE.to_string()),
        message: message.to_string(),
        ..Diagnostic::default()
    }
}

/// Line `n` (0-based) without its line end; empty past the end.
fn nth_line(text: &str, n: usize) -> &str {
    let mut rest = text;
    for _ in 0..n {
        match rest.find(['\n', '\r']) {
            Some(i) => {
                let skip = if rest[i..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[i + skip..];
            }
            None => return "",
        }
    }
    let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
    &rest[..end]
}

/// The `file:` URI of an absolute local path (the reverse of
/// [`uri_to_path`]): a backslash becomes `/`, a drive letter gets a leading `/`,
/// and every byte but `A-Z a-z 0-9 - . _ ~ / :` is percent-encoded.
pub fn path_to_uri(path: &std::path::Path) -> Option<Uri> {
    let s = path.to_str()?.replace('\\', "/");
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out.parse().ok()
}

/// The local path of a `file:` URI (percent-decoded; `/c:/x` becomes `c:/x`
/// on Windows-style paths). `None` for other schemes.
pub fn uri_to_path(uri: &Uri) -> Option<PathBuf> {
    let s = uri.as_str();
    let rest = s.strip_prefix("file://")?;
    // Drop an authority ("file://host/path"); "localhost" or empty is local.
    let path = match rest.find('/') {
        Some(0) => rest,
        Some(i) if &rest[..i] == "localhost" => &rest[i..],
        _ => return None,
    };
    let bytes = percent_decode(path)?;
    let mut decoded = String::from_utf8(bytes).ok()?;
    let b = decoded.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        decoded.remove(0);
    }
    Some(PathBuf::from(decoded))
}

/// [`uri_to_path`], and for an unsaved editor that has a whole path already
/// (`untitled:/x/model-2.avl`, as the extension opens a sweep's model, T3143)
/// the path it will be saved at: the airfoil files are found beside it.
pub fn saved_path(uri: &Uri) -> Option<PathBuf> {
    match uri.as_str().strip_prefix("untitled:") {
        None => uri_to_path(uri),
        // An empty authority may be written out: `untitled:///x`.
        Some(rest) => {
            let rest = rest.strip_prefix("//").unwrap_or(rest);
            let file = rest.starts_with('/').then(|| format!("file://{rest}"))?;
            uri_to_path(&file.parse().ok()?)
        }
    }
}

fn percent_decode(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(s: &str) -> Uri {
        s.parse().unwrap()
    }

    #[test]
    fn file_uris_become_paths() {
        let cases = [
            (
                "file:///home/k/runs/vanilla.avl",
                Some("/home/k/runs/vanilla.avl"),
            ),
            (
                "file:///c%3A/dev/VOLAR/b737.avl",
                Some("c:/dev/VOLAR/b737.avl"),
            ),
            (
                "file:///C:/dev/My%20Planes/a.avl",
                Some("C:/dev/My Planes/a.avl"),
            ),
            ("file://localhost/tmp/x.avl", Some("/tmp/x.avl")),
            ("file:///tmp/%E2%9C%88.avl", Some("/tmp/\u{2708}.avl")),
            ("file://server/share/x.avl", None),
            ("untitled:Untitled-1", None),
        ];
        for (u, want) in cases {
            assert_eq!(uri_to_path(&uri(u)), want.map(PathBuf::from), "{u}");
        }
    }

    #[test]
    fn an_unsaved_editor_with_a_path_is_beside_its_files() {
        for (u, want) in [
            ("untitled:Untitled-1", None),
            ("untitled:", None),
            ("untitled:/tmp/a%20b/m.avl", Some("/tmp/a b/m.avl")),
            ("untitled:///tmp/m.avl", Some("/tmp/m.avl")),
            ("untitled:/c%3A/x/m.avl", Some("c:/x/m.avl")),
            ("file:///tmp/m.avl", Some("/tmp/m.avl")),
        ] {
            assert_eq!(saved_path(&uri(u)), want.map(PathBuf::from), "{u}");
        }
    }

    #[test]
    fn bad_percent_escapes_are_refused() {
        assert_eq!(percent_decode("a%20b"), Some(b"a b".to_vec()));
        assert_eq!(percent_decode("bad%zz"), None);
        assert_eq!(percent_decode("cut%4"), None);
        assert_eq!(percent_decode("%"), None);
    }

    #[test]
    fn nth_line_handles_every_line_end() {
        let t = "a\r\nbb\rccc\nd";
        assert_eq!(
            (0..5).map(|n| nth_line(t, n)).collect::<Vec<_>>(),
            ["a", "bb", "ccc", "d", ""]
        );
    }

    #[test]
    fn ranges_count_utf16_from_the_column_to_the_line_end() {
        let t = "x\n\u{1F600}é 1.0 zz\n";
        let d = diagnostic(t, 2, 4, DiagnosticSeverity::ERROR, "m");
        // Column 4 is after the emoji (2 units), 'é' and ' '.
        assert_eq!(
            d.range,
            Range::new(Position::new(1, 4), Position::new(1, 10))
        );
        assert_eq!(d.severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(d.source.as_deref(), Some("volar"));
        assert_eq!(d.message, "m");
        // Line 0 means the first line; a column past the end is an empty range at the end.
        let d = diagnostic(t, 0, 9, DiagnosticSeverity::WARNING, "w");
        assert_eq!(
            d.range,
            Range::new(Position::new(0, 1), Position::new(0, 1))
        );
        // A line past the end of the text gives an empty range there.
        let d = diagnostic(t, 9, 1, DiagnosticSeverity::WARNING, "w");
        assert_eq!(
            d.range,
            Range::new(Position::new(8, 0), Position::new(8, 0))
        );
    }
}
