//! T3059: the section polars' side file (`NAME.polars`, docs/polars.md) that
//! the extension's "New Section Polars File" starts for a model: a line for
//! every section, commented out until its polar is there. T3066: and the
//! marks on such a file in the editor; T3067: the links and hovers of the
//! polar files it names; T3063: completion of its lines; T3070: quick fixes
//! of its marks; T3071: its outline and the places of its names.

use std::path::{Path, PathBuf};

use lsp_types::{
    CodeAction, CodeActionKind, CompletionItem, CompletionItemKind, CompletionTextEdit, Diagnostic,
    DiagnosticSeverity, DocumentLink, DocumentSymbol, Hover, HoverContents, Location,
    MarkupContent, MarkupKind, Position, Range, SymbolKind, TextEdit, Uri, WorkspaceEdit,
};
use serde_json::{Value, json};
use volar_io::avl::{Airfoil, AvlFile, parse_avl};
use volar_io::case::companion_path;
use volar_io::polar::PolarSet;
use volar_io::polar_side::{
    FLAP_KEYWORD, FlapLineProblem, FlapLines, FlapTableProblem, SWEPT_KEYWORD, SideFileError,
    control_comma, name_comma, polar_file_spans, read_table_text, refused_lines, side_words,
};

/// The request of "New Section Polars File".
pub const METHOD: &str = "volar/polarsFile";

/// A polar file's name for sections with this airfoil: sections of one
/// airfoil share it. `,` and `;` part the side file's names, and the name
/// must hold no folder, blank or control character.
fn polar_name(airfoil: Option<&Airfoil>, surface: &str, section: usize) -> String {
    let stem = match airfoil {
        None => "flat".to_string(),
        Some(Airfoil::Naca(digits)) => format!("naca{digits:04}"),
        Some(Airfoil::File(path)) => {
            let name = path.trim().rsplit(['/', '\\']).next().unwrap_or("");
            match name.rsplit_once('.') {
                Some((stem, _)) if !stem.is_empty() => stem.to_string(),
                _ => name.to_string(),
            }
        }
        Some(Airfoil::Coordinates(_)) => format!("{surface}-{section}"),
    };
    let plain = |c: char| {
        if c.is_alphanumeric() || "._+-".contains(c) {
            c
        } else {
            '-'
        }
    };
    format!("{}.csv", stem.chars().map(plain).collect::<String>())
}

/// Why no line of a side file can name `surface`, the surface `k` of `file`.
fn unnamed(file: &AvlFile, k: usize) -> Option<&'static str> {
    let name = file.surfaces[k].name.as_str();
    if name.is_empty() {
        Some("a surface without a name: give it one in the .avl file")
    } else if file.surfaces[..k].iter().any(|s| s.name == name) {
        Some("a line goes to the first surface of this name: rename it in the .avl file")
    } else {
        None
    }
}

/// How [`start_text`] begins, before the model's name.
pub const TITLE: &str = "# Section polars of ";

/// The side file started for `file`, the model `model`: what a line holds,
/// then a commented line for each section with a name for its airfoil's
/// polar. It reads as a side file without a polar.
pub fn start_text(file: &AvlFile, model: &str) -> String {
    let mut out = format!(
        "{TITLE}{model}, a line per section: SURFACE, SECTION, POLAR\n\
         # POLAR is a CSV file with the columns re,mach,alpha,cl,cd,cm, or an XFOIL polar\n\
         # file, by its path from this folder; several (one per Re) are joined with \";\".\n\
         # For the stall curve its angles go past the largest cl.\n\
         #\n\
         # The names below are proposals, one per airfoil. Once a polar is there, take the\n\
         # \"#\" in front of its lines away, for all the sections of a surface: a surface\n\
         # without a line keeps its CDCL drag and does not stall.\n"
    );
    for (k, surface) in file.surfaces.iter().enumerate() {
        out.push('\n');
        if let Some(why) = unnamed(file, k) {
            out.push_str(&format!("# {}: {why}\n", surface.name).replace("# : ", "# "));
            continue;
        }
        for (s, section) in surface.sections.iter().enumerate() {
            let shape = section.airfoil.as_ref().map(|a| &a.shape);
            let polar = polar_name(shape, &surface.name, s + 1);
            out.push_str(&format!("# {}, {}, {polar}\n", surface.name, s + 1));
        }
    }
    out
}

/// The `volar/polarsFile` answer for the model at `model` with the editor's
/// `text`: `{"file", "path", "text"}`, `text` null when the file is there
/// already, or `{"error"}` for a model that can't be read.
pub fn polars_file(model: &Path, text: &str) -> Value {
    let path = companion_path(model, "polars");
    let name = |p: &Path| {
        let name = p.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    let new = std::fs::symlink_metadata(&path).is_err();
    let start = match parse_avl(text) {
        _ if !new => None,
        Ok(file) if file.surfaces.is_empty() => {
            return json!({"error": format!("{} has no surface", name(model))});
        }
        Ok(file) => Some(start_text(&file, &name(model))),
        Err(e) => return json!({"error": format!("{} can't be read: {e}", name(model))}),
    };
    json!({"file": name(&path), "path": path.to_string_lossy(), "text": start})
}

/// The model that the side file `side` is for: the `.avl` file of its name
/// beside it, else one whose side file it is (`w.v2.avl` has `w.polars`).
pub fn model_of(side: &Path) -> Option<PathBuf> {
    model_beside(side, "polars")
}

/// [`model_of`] of a companion file with the extension `ext` (T3216: a
/// `.mass` file).
pub fn model_beside(side: &Path, ext: &str) -> Option<PathBuf> {
    let own = side.with_extension("avl");
    if own.is_file() {
        return Some(own);
    }
    let entries = std::fs::read_dir(side.parent()?).ok()?;
    let mut models: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("avl")))
        .filter(|p| crate::same_path(&companion_path(p, ext), side))
        .collect();
    models.sort();
    models.into_iter().next()
}

/// The marks on the side file `text` at `side`: each line that `volar check`
/// refuses, all of them at once, in its words, and (T3899) each polar file
/// whose lift slope or drag can't be a section's, or (T4044) that would roll and
/// yaw a symmetric airplane; `model` is the model's path and text ([`model_of`]). Without a model that can be read nothing is
/// checked, and the first line says so.
pub fn side_diagnostics(text: &str, side: &Path, model: Option<(&Path, &str)>) -> Vec<Diagnostic> {
    let mark = |line, severity, message: &str| {
        crate::diagnostics::diagnostic(text, line, 1, severity, message)
    };
    let unchecked = |why: String| {
        let note = format!("{why}: the lines of this file are not checked");
        vec![mark(1, DiagnosticSeverity::INFORMATION, &note)]
    };
    let name = |p: &Path| {
        let name = p.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    let Some((model, model_text)) = model else {
        let wanted = name(&side.with_extension("avl"));
        return unchecked(format!("there is no {wanted} beside it"));
    };
    let file = match parse_avl(model_text) {
        Ok(file) => file,
        Err(e) => return unchecked(format!("{} can't be read ({e})", name(model))),
    };
    let dir = side.parent().unwrap_or(Path::new(""));
    let mut marks: Vec<Diagnostic> = refused_lines(text, &file, dir, FlapLines::Read)
        .iter()
        .map(|e| refused_mark(text, dir, e))
        .collect();
    for s in volar_aero::polar_doubt::side_polar_doubts(text, &file, dir) {
        let raw = text.lines().nth(s.line - 1).unwrap_or_default();
        marks.push(Diagnostic {
            range: span_range(raw, s.line as u32 - 1, &s.span),
            ..mark(s.line, DiagnosticSeverity::WARNING, &s.doubt.to_string())
        });
    }
    marks.extend(rolling_marks(text, &file, dir).0);
    marks
}

/// T4044: the marks of the lines of the side file `text` in `dir` that give a
/// surface in the plane of symmetry a polar with a moment at zero lift, in
/// `volar check`'s words, which count the tables where a line is its own; and
/// T4045: the polar files of its section lines whose sections are symmetric,
/// as the lines write them.
fn rolling_marks(text: &str, file: &AvlFile, dir: &Path) -> (Vec<Diagnostic>, Vec<String>) {
    use volar_aero::polar::{SpanPolars, symmetry_plane_warnings};
    use volar_io::polar_side::{SideLine, SideReader};
    let mut reader = SideReader::new(text, file, dir, FlapLines::Read);
    let mut sections: Vec<Vec<Option<usize>>> =
        (file.surfaces.iter().map(|s| vec![None; s.sections.len()])).collect();
    let mut lines = Vec::new();
    for (k, raw) in text.lines().enumerate() {
        let Ok(Some(SideLine::Section {
            surface,
            section,
            table,
        })) = reader.read(k + 1, raw)
        else {
            continue;
        };
        sections[surface][section] = Some(table);
        let files = polar_file_spans(raw, Some(file));
        if let (Some(first), Some(last)) = (files.first(), files.last()) {
            lines.push((k, raw, first.start..last.end, surface, table));
        }
    }
    let span = SpanPolars {
        tables: reader.into_tables(),
        sections,
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
    };
    let warnings = symmetry_plane_warnings(&span, file);
    let mut marks = Vec::new();
    let mut symmetric: Vec<String> = Vec::new();
    for (k, raw, at, surface, table) in lines {
        let own = (warnings.iter()).find(|w| (w.surface, w.table) == (surface, table));
        if let Some(w) = own {
            let counted = format!("polar table {} has", table + 1);
            let words = w.to_string().replace(&counted, "this polar has");
            let severity = DiagnosticSeverity::WARNING;
            marks.push(Diagnostic {
                range: span_range(raw, k as u32, &at),
                ..crate::diagnostics::diagnostic(text, k + 1, 1, severity, &words)
            });
        } else if span.tables[table].iter().all(is_symmetric) {
            let files = raw[at].to_string();
            if !symmetric.contains(&files) {
                symmetric.push(files);
            }
        }
    }
    (marks, symmetric)
}

/// Whether `set` is a symmetric section's: no lift at 0 deg and no moment
/// without lift.
fn is_symmetric(set: &PolarSet) -> bool {
    // A program writes four decimals, and the last one may be off.
    let no_lift = (set.at_alpha(0.0)).is_ok_and(|p| p.cl.abs() <= 1e-3);
    no_lift && volar_aero::polar::set_at_cl(set, 0.0).cm == 0.0
}

/// The mark of the refused line `error` of the side file `text` in `dir`.
fn refused_mark(text: &str, dir: &Path, error: &SideFileError) -> Diagnostic {
    // The place says the line, and the files are beside this one.
    let folder = dir.join("").display().to_string();
    let words = error.message().replace(&folder, "");
    crate::diagnostics::diagnostic(text, error.line(), 1, DiagnosticSeverity::ERROR, &words)
}

/// The range of the bytes `span` of the line `raw`, line `line` (from 0).
fn span_range(raw: &str, line: u32, span: &std::ops::Range<usize>) -> Range {
    let position = |byte: usize| {
        let column = raw[..byte].chars().count();
        Position::new(line, crate::hover::utf16_column(raw, column))
    };
    Range::new(position(span.start), position(span.end))
}

/// The flap line `raw` with its `degrees = file` parts in the order of their
/// deflections, and where the parts are; none when two deflections are equal.
/// What is between the parts stays.
fn sorted_flap(raw: &str, model: &AvlFile) -> Option<(std::ops::Range<usize>, String)> {
    let name = side_words(raw, Some(model))?.name;
    let from = name.end + raw[name.end..].find(',')? + 1;
    let mut parts: Vec<(f64, &str)> = Vec::new();
    for part in raw[from..].split(';') {
        let (degrees, _) = part.split_once('=')?;
        parts.push((degrees.trim().parse().ok()?, part.trim()));
    }
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    if parts.windows(2).any(|w| w[0].0 >= w[1].0) {
        return None;
    }
    let mut sorted = String::new();
    for (old, (_, new)) in raw[from..].split(';').zip(&parts) {
        let lead = old.len() - old.trim_start().len();
        let after = &old[lead + old.trim().len()..];
        sorted.push_str(&format!("{}{new}{after};", &old[..lead]));
    }
    sorted.pop();
    Some((from..raw.len(), sorted))
}

/// T3070: the quick fixes of the marks on lines `first..=last` (from 0) of
/// the side file `text` at `uri` in `dir`: a surface's or a control's name
/// that is nearly right is changed to the one meant, a flap table's
/// deflections are put in order, and a missing polar file gets the name of
/// the likely one that its mark gives (T3521); a last fix does that for all
/// of them, where there are two or more (T3522). A cambered polar on a surface
/// in the plane of symmetry gives way to a symmetric one that the file already
/// names (T4045).
pub fn side_fixes(
    text: &str,
    uri: &Uri,
    dir: &Path,
    model: Option<&AvlFile>,
    (first, last): (u32, u32),
) -> Vec<CodeAction> {
    let Some(file) = model else {
        return Vec::new();
    };
    let lines = crate::layout::lsp_lines(text);
    let fix = |error: &SideFileError| -> Option<CodeAction> {
        let line = u32::try_from(error.line() - 1).ok()?;
        if !(first..=last).contains(&line) {
            return None;
        }
        let raw = *lines.get(line as usize)?;
        let (title, range, new) = match error {
            SideFileError::UnknownSurface { hint, .. }
            | SideFileError::Flap {
                problem: FlapLineProblem::UnknownControl(_, hint),
                ..
            } => {
                let meant = hint.split('`').nth(1)?;
                let name = side_words(raw, model)?.name;
                let range = span_range(raw, line, &name);
                (format!("Change to `{meant}`"), range, meant.to_string())
            }
            SideFileError::Flap {
                problem: FlapLineProblem::Table(FlapTableProblem::NotIncreasing { .. }),
                ..
            } => {
                let (span, sorted) = sorted_flap(raw, file)?;
                let range = span_range(raw, line, &span);
                ("Put the deflections in order".to_string(), range, sorted)
            }
            SideFileError::Csv { path, .. } if !path.exists() => {
                let names = side_names(text, model);
                let on_line =
                    |(name, at): &(String, Range)| at.start.line == line && dir.join(name) == *path;
                let i = names.iter().position(on_line)?;
                let range = names[i].1;
                let likely = volar_io::text::likely(dir, path)?;
                let names = crate::renames::Names::Polars(text, model);
                let written = names.written(i, range, &likely)?;
                (format!("Change to `{likely}`"), range, written)
            }
            _ => return None,
        };
        let edit = TextEdit::new(range, new);
        Some(CodeAction {
            title,
            kind: Some(CodeActionKind::QUICKFIX),
            diagnostics: Some(vec![refused_mark(text, dir, error)]),
            edit: Some(WorkspaceEdit {
                changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
                ..WorkspaceEdit::default()
            }),
            is_preferred: Some(true),
            ..CodeAction::default()
        })
    };
    let refused = refused_lines(text, file, dir, FlapLines::Read);
    let names = crate::renames::Names::Polars(text, model);
    let edits = crate::renames::likely_edits(&names, dir, (first, last));
    let marks: Vec<_> = (refused.iter())
        .map(|error| refused_mark(text, dir, error))
        .collect();
    (refused.iter().filter_map(fix))
        .chain(crate::renames::likely_files_fix(uri, edits, &marks))
        .chain(symmetric_fixes(text, uri, dir, file, (first, last)))
        .collect()
}

/// T4045: for each mark of [`rolling_marks`] on lines `first..=last`, a fix for
/// each symmetric section's polar that the side file names; the sure one where
/// there is one only.
fn symmetric_fixes(
    text: &str,
    uri: &Uri,
    dir: &Path,
    file: &AvlFile,
    (first, last): (u32, u32),
) -> Vec<CodeAction> {
    let (marks, symmetric) = rolling_marks(text, file, dir);
    let fix = |mark: &Diagnostic, files: &String| CodeAction {
        title: format!("Use the symmetric section's polar `{files}`"),
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: Some(vec![mark.clone()]),
        edit: Some(WorkspaceEdit {
            changes: Some(
                std::iter::once((uri.clone(), vec![TextEdit::new(mark.range, files.clone())]))
                    .collect(),
            ),
            ..WorkspaceEdit::default()
        }),
        is_preferred: Some(symmetric.len() == 1),
        ..CodeAction::default()
    };
    (marks.iter())
        .filter(|m| (first..=last).contains(&m.range.start.line))
        .flat_map(|m| symmetric.iter().map(move |files| fix(m, files)))
        .collect()
}

/// T3071: the outline of the side file `text`: a surface with its sections'
/// lines for each run of lines of one surface, each control's flap table, and
/// the `swept` line.
pub fn side_symbols(text: &str, model: Option<&AvlFile>) -> Vec<DocumentSymbol> {
    #[allow(deprecated)] // `DocumentSymbol::deprecated` must still be filled in.
    let symbol = |name: String, detail: String, kind, range, selection_range| DocumentSymbol {
        name,
        detail: Some(detail).filter(|d| !d.is_empty()),
        kind,
        tags: None,
        deprecated: None,
        range,
        selection_range,
        children: None,
    };
    let mut out: Vec<DocumentSymbol> = Vec::new();
    // Whether the last symbol is a surface that the next line may go on with.
    let mut open = false;
    for (raw, line) in crate::layout::lsp_lines(text).into_iter().zip(0..) {
        let whole = span_range(raw, line, &(0..raw.trim_end().len()));
        let Some(words) = side_words(raw, model) else {
            if raw.trim() == SWEPT_KEYWORD {
                let detail = "simple sweep theory".to_string();
                let name = SWEPT_KEYWORD.to_string();
                out.push(symbol(name, detail, SymbolKind::CONSTANT, whole, whole));
                open = false;
            }
            continue;
        };
        let name = raw[words.name.clone()].to_string();
        if name.is_empty() {
            continue;
        }
        let files: Vec<&str> = polar_file_spans(raw, model)
            .into_iter()
            .map(|s| &raw[s])
            .collect();
        let at = span_range(raw, line, &words.name);
        if words.flap {
            let after = raw[words.name.end..].split_once(',');
            let after = after.map_or("", |(_, parts)| parts);
            let parts = after.split(';').filter_map(|p| p.split_once('='));
            let degrees: Vec<&str> = parts.map(|(d, _)| d.trim()).collect();
            let detail = match degrees.is_empty() {
                true => "flap table".to_string(),
                false => format!("flap table at {} deg", degrees.join(", ")),
            };
            out.push(symbol(name, detail, SymbolKind::EVENT, whole, at));
            open = false;
            continue;
        }
        if !open || out.last().is_none_or(|s| s.name != name) {
            out.push(symbol(name, String::new(), SymbolKind::CLASS, whole, at));
            open = true;
        }
        let number = words.section.filter(|s| !s.is_empty());
        if let (Some(surface), Some(number)) = (out.last_mut(), number) {
            surface.range.end = whole.end;
            let section = symbol(
                format!("Section {}", &raw[number.clone()]),
                files.join("; "),
                SymbolKind::PROPERTY,
                whole,
                span_range(raw, line, &number),
            );
            surface.children.get_or_insert_default().push(section);
        }
    }
    out
}

/// T3071: where in the model at `model` (with its text) the name at `at` of
/// the side file `text` is: a surface's name, the numbers of its section, or
/// the lines that define a control.
pub fn side_definition(text: &str, model: (&Path, &str), at: Position) -> Vec<Location> {
    let find = || -> Option<Vec<Location>> {
        let raw = crate::hover::nth_line(text, at.line as usize)?;
        let file = parse_avl(model.1).ok()?;
        let uri = crate::diagnostics::path_to_uri(model.0)?;
        let words = side_words(raw, Some(&file))?;
        let on = |span: &std::ops::Range<usize>| {
            let range = span_range(raw, at.line, span);
            range.start <= at && at < range.end
        };
        let name = &raw[words.name.clone()];
        if words.flap {
            return on(&words.name).then(|| crate::run::control_places(model.1, &uri, name));
        }
        let surface = file.surfaces.iter().find(|s| s.name == name)?;
        let lines = crate::layout::lsp_lines(model.1);
        let line = if on(&words.name) {
            // The name, on a line above the numbers'.
            let above = lines.get(..surface.line)?;
            above.iter().rposition(|l| l.trim() == name)?
        } else {
            let number = words.section.filter(on)?;
            let k: usize = raw[number].parse().ok()?;
            surface
                .sections
                .get(k.checked_sub(1)?)?
                .line
                .checked_sub(1)?
        };
        let there = lines.get(line)?;
        let start = there.len() - there.trim_start().len();
        let span = start..there.trim_end().len();
        let range = span_range(there, u32::try_from(line).ok()?, &span);
        Some(vec![Location::new(uri, range)])
    };
    find().unwrap_or_default()
}

/// T3074: the edits that give the control `old` of the model `model` the name
/// `new` in the flap lines of the side file `side`, its text and its path.
/// Refused (Err) for a name that such a line can't hold (`flap NAME` must not
/// be a surface's name) and for one that has a flap table there already.
pub fn flap_edits(
    (text, path): (&str, &Path),
    model: &str,
    old: &str,
    new: &str,
) -> Result<Vec<TextEdit>, String> {
    let file = parse_avl(model).ok();
    // The model with the new name reads the lines with it.
    let mut after = file.clone();
    let sections = after.iter_mut().flat_map(|f| &mut f.surfaces);
    for control in sections
        .flat_map(|s| &mut s.sections)
        .flat_map(|s| &mut s.controls)
        .filter(|c| c.name == old)
    {
        control.name = new.to_string();
    }
    let name_in = |raw: &str, file: &Option<AvlFile>| {
        let words = side_words(raw, file.as_ref()).filter(|w| w.flap)?;
        Some((raw[words.name.clone()].to_string(), words.name))
    };
    let name_of = |raw: &str| name_in(raw, &file);
    let lines = crate::layout::lsp_lines(text);
    let mut edits = Vec::new();
    for (raw, line) in lines.iter().zip(0..) {
        let Some((_, span)) = name_of(raw).filter(|(name, _)| name == old) else {
            continue;
        };
        let changed = format!("{}{new}{}", &raw[..span.start], &raw[span.end..]);
        if name_in(&changed, &after).is_none_or(|(name, _)| name != new) {
            return Err(format!(
                "{} can't have a flap table for `{new}`: its line would be read as another name",
                file_name(path)
            ));
        }
        edits.push(TextEdit::new(span_range(raw, line, &span), new.to_string()));
    }
    let taken = |raw: &&str| name_of(raw).is_some_and(|(name, _)| name == new);
    if !edits.is_empty() && old != new && lines.iter().any(taken) {
        return Err(format!(
            "{} has a flap table for `{new}` already",
            file_name(path)
        ));
    }
    Ok(edits)
}

/// T3074: where the control's name under `at` of the side file `text` is, when
/// `model` (its text) has that control.
pub fn flap_name_at(text: &str, model: &str, at: Position) -> Option<Range> {
    let raw = crate::hover::nth_line(text, at.line as usize)?;
    let file = parse_avl(model).ok()?;
    let words = side_words(raw, Some(&file)).filter(|w| w.flap)?;
    let range = span_range(raw, at.line, &words.name);
    let on = range.start <= at && at <= range.end;
    (on && file.control_names().contains(&&raw[words.name])).then_some(range)
}

/// T3074: rename the control under `at` of the side file `side`: the edits of
/// [`crate::run::control_rename_from_avl`] in the model, its run file `run` and
/// the side file. `Ok(None)` off such a name.
pub fn side_rename(
    side: (&str, &Path),
    model: (&str, &Path),
    run: Option<(&str, &Path)>,
    at: Position,
    new_name: &str,
) -> Result<Option<WorkspaceEdit>, String> {
    use crate::variables::{Kind, occurrences};
    let Some(range) = flap_name_at(side.0, model.0, at) else {
        return Ok(None);
    };
    let raw = crate::hover::nth_line(side.0, at.line as usize).unwrap_or_default();
    let chars: Vec<u16> = raw.encode_utf16().collect();
    let name = &chars[range.start.character as usize..range.end.character as usize];
    let name = String::from_utf16_lossy(name);
    let all = occurrences(model.0);
    let Some(hit) = (all.iter()).find(|o| o.kind == Kind::Control && o.name == name) else {
        return Ok(None);
    };
    let polars = Some(side);
    crate::run::control_rename_from_avl(
        model,
        crate::run::Beside { run, polars },
        hit.range.start,
        new_name,
    )
}

/// A path's last part, for a message.
fn file_name(p: &Path) -> String {
    let name = p.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The polar files that line `line` (from 0) of a side file names: each name
/// and where it is.
fn named_files<'a>(raw: &'a str, line: u32, model: Option<&AvlFile>) -> Vec<(&'a str, Range)> {
    polar_file_spans(raw, model)
        .into_iter()
        .map(|s| (&raw[s.clone()], span_range(raw, line, &s)))
        .collect()
}

/// The polar file at `path`, or why it can't be read.
fn polar_file(path: &Path) -> Result<Vec<PolarSet>, String> {
    let text = volar_io::text::read_polar_text(path).map_err(|e| e.to_string())?;
    read_table_text(&text)
}

/// The polar files that the side file `text` names, and where.
pub fn side_names(text: &str, model: Option<&AvlFile>) -> Vec<(String, Range)> {
    let lines = crate::layout::lsp_lines(text).into_iter().zip(0..);
    let named = lines.flat_map(|(raw, line)| named_files(raw, line, model));
    named.map(|(name, at)| (name.to_string(), at)).collect()
}

/// T3067: links for the polar files that the side file `text` in `dir`
/// names, those that exist.
pub fn side_links(text: &str, dir: &Path, model: Option<&AvlFile>) -> Vec<DocumentLink> {
    let lines = crate::layout::lsp_lines(text).into_iter().zip(0..);
    let named = lines.flat_map(|(raw, line)| named_files(raw, line, model));
    named
        .filter_map(|(name, range)| {
            let path = dir.join(name);
            let target = path
                .is_file()
                .then(|| crate::diagnostics::path_to_uri(&path))??;
            let tooltip = match polar_file(&path) {
                Ok(sets) => format!("{name}: {}", polars(sets.len())),
                Err(_) => name.to_string(),
            };
            Some(DocumentLink {
                range,
                target: Some(target),
                tooltip: Some(tooltip),
                data: None,
            })
        })
        .collect()
}

/// `1 polar` or `n polars`.
fn polars(n: usize) -> String {
    format!("{n} polar{}", if n == 1 { "" } else { "s" })
}

/// How many of a file's polars a hover lists.
const LISTED: usize = 12;

/// T3067: the hover on a polar file's name at `at`: a line for each of its
/// polars with the Reynolds and Mach numbers and the ranges of alpha and cl,
/// or why the file can't be read.
pub fn side_hover(text: &str, dir: &Path, model: Option<&AvlFile>, at: Position) -> Option<Hover> {
    let raw = crate::hover::nth_line(text, at.line as usize)?;
    let mut named = named_files(raw, at.line, model).into_iter();
    let (name, range) = named.find(|(_, r)| r.start <= at && at < r.end)?;
    let value = match polar_file(&dir.join(name)) {
        Err(why) => format!("**{name}** can't be read: {why}"),
        Ok(sets) => {
            let mut value = format!("**{name}** - {}\n", polars(sets.len()));
            for s in sets.iter().take(LISTED) {
                // A polar's alphas increase, and it has a row.
                let alphas = [s.alpha.first(), s.alpha.last()].map(|a| a.copied().unwrap_or(0.0));
                let low = s.cl.iter().copied().fold(f64::INFINITY, f64::min);
                let high = s.cl.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                value.push_str(&format!(
                    "\n- Re {:.3e}, Mach {:.2}: alpha {} to {} deg, cl {low:.3} to {high:.3}",
                    s.reynolds, s.mach, alphas[0], alphas[1]
                ));
            }
            if sets.len() > LISTED {
                value.push_str(&format!("\n- and {} more", sets.len() - LISTED));
            }
            value
        }
    };
    Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: Some(range),
    })
}

/// The largest file that completion reads to see whether it is a polar.
const LARGEST_POLAR: u64 = 4 << 20;

/// T3063: what can stand at `at` in the side file `text` in `dir`: at a
/// line's start the model's surfaces that have a section without a line, and
/// the words `flap` and `swept`; after a surface its sections that have no
/// line yet; after `flap` the controls that have none; and where a polar file
/// goes, those of the folder and one down that read as one. Each takes the
/// place of what stands between the commas (or `;` and `=`) around `at`.
pub fn side_completion(
    text: &str,
    dir: &Path,
    model: Option<&AvlFile>,
    at: Position,
) -> Vec<CompletionItem> {
    let lines = crate::layout::lsp_lines(text);
    let Some(&raw) = lines.get(at.line as usize) else {
        return Vec::new();
    };
    let cursor: usize = {
        let column = crate::hover::char_column(raw, at.character);
        raw.chars().take(column).map(char::len_utf8).sum()
    };
    let (before, after) = raw.split_at(cursor);
    if before.trim_start().starts_with('#') {
        return Vec::new();
    }
    let surfaces = model.map_or(&[][..], |m| &m.surfaces);
    let others = || {
        let lines = lines.iter().enumerate();
        lines
            .filter(|(k, _)| *k != at.line as usize)
            .map(|(_, l)| l.trim())
    };
    // The line of a flap table, unless a surface has the word's name.
    let names: Vec<&str> = surfaces.iter().map(|s| s.name.as_str()).collect();
    let mut name_end = typed_name_end(raw, cursor, name_comma(raw, surfaces), &names);
    let first = raw[..name_end].trim();
    let typed_flap = before.trim_start().strip_prefix(FLAP_KEYWORD);
    let flap = typed_flap.is_some_and(|t| t.starts_with(char::is_whitespace));
    let flap = flap && !names.contains(&first);
    let mut name_from = 0;
    if flap {
        name_from = before.len() - before.trim_start().len() + FLAP_KEYWORD.len();
        let rest = &raw[name_from..];
        let names = model.map(AvlFile::control_names).unwrap_or_default();
        let comma = control_comma(rest, &names);
        name_end = name_from + typed_name_end(rest, cursor - name_from, comma, &names);
        if !names.contains(&raw[name_from..name_end].trim()) {
            let marks = raw.get(cursor..name_end).and_then(|t| t.find([';', '=']));
            name_end = marks.map_or(name_end, |k| cursor + k);
        }
    }
    // The commas before the cursor, those of the name left out.
    let commas = before.get(name_end..).unwrap_or("").matches(',').count();
    // What the item takes the place of: from the mark before the cursor.
    let marks: &[char] = if flap { &[',', ';', '='] } else { &[',', ';'] };
    let mut start = before.rfind(marks).map_or(0, |k| k + 1);
    let mut end = cursor + after.find(marks).unwrap_or(after.len());
    if commas == 0 {
        (start, end) = (name_from, name_end);
    }
    let field = &raw[start..end];
    let start = (start + field.len() - field.trim_start().len()).min(cursor);
    let end = (start + raw[start..end].trim_end().len()).max(cursor);
    let range = span_range(raw, at.line, &(start..end));
    let mut items: Vec<CompletionItem> = Vec::new();
    let mut offer = |label: String, kind, detail: String| {
        items.push(CompletionItem {
            // In this order, which for section 10 is not the letters'.
            sort_text: Some(format!("{:04}", items.len())),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(
                range,
                label.clone(),
            ))),
            label,
            kind: Some(kind),
            detail: Some(detail),
            ..CompletionItem::default()
        });
    };
    // The sections of `name` that no other line gives a polar.
    let open = |name: &str, count: usize| -> Vec<usize> {
        let taken: Vec<usize> = others()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let words = side_words(l, model).filter(|w| !w.flap)?;
                (&l[words.name] == name).then(|| l[words.section?].parse().ok())?
            })
            .collect();
        (1..=count).filter(|k| !taken.contains(k)).collect()
    };
    match (flap, commas) {
        (true, 0) => {
            let named = |l| Some((l, side_words(l, model).filter(|w| w.flap)?.name));
            let taken: Vec<&str> = others().filter_map(named).map(|(l, n)| &l[n]).collect();
            let names = model.map(AvlFile::control_names).unwrap_or_default();
            for name in names {
                if !taken.contains(&name) {
                    let detail = "control without a flap table".to_string();
                    offer(name.to_string(), CompletionItemKind::VARIABLE, detail);
                }
            }
        }
        (false, 0) => {
            for (k, s) in surfaces.iter().enumerate() {
                // The reader takes the first surface of a name.
                let again = surfaces[..k].iter().any(|o| o.name == s.name);
                let left = open(&s.name, s.sections.len()).len();
                if again || left == 0 || s.name.trim() != s.name {
                    continue;
                }
                let of = s.sections.len();
                let detail = format!("surface: {left} of {of} sections without a polar");
                offer(s.name.clone(), CompletionItemKind::CLASS, detail);
            }
            let words = [
                (FLAP_KEYWORD, "a control's polars, one per deflection"),
                (SWEPT_KEYWORD, "simple sweep theory for every polar"),
            ];
            for (word, detail) in words {
                if word != SWEPT_KEYWORD || others().all(|l| l != SWEPT_KEYWORD) {
                    offer(
                        word.to_string(),
                        CompletionItemKind::KEYWORD,
                        detail.to_string(),
                    );
                }
            }
        }
        (false, 1) => {
            let surface = surfaces.iter().find(|s| s.name == first);
            if let Some(s) = surface {
                for k in open(first, s.sections.len()) {
                    let section = &s.sections[k - 1];
                    let [_, y, z] = section.xle;
                    let detail = format!("section at y {y}, z {z}, chord {}", section.chord);
                    offer(k.to_string(), CompletionItemKind::VALUE, detail);
                }
            }
        }
        // After a deflection's `=`, or a section's number.
        (true, 1) if before[..start].trim_end().ends_with('=') => {
            polar_items(dir, &mut offer);
        }
        (false, 2) => polar_items(dir, &mut offer),
        _ => {}
    }
    items
}

/// Where the name that `rest` starts with ends, with the cursor at `cursor`:
/// at `comma`, the one the reader takes, or, while a name that holds a comma
/// is only typed in part, at the next one after the cursor.
fn typed_name_end(rest: &str, cursor: usize, comma: Option<usize>, names: &[&str]) -> usize {
    let is_name = |t: &str| names.contains(&t.trim());
    let end = comma.filter(|_| !is_name(rest)).unwrap_or(rest.len());
    let named = is_name(&rest[..end]);
    let typed = rest[..cursor].trim_start();
    let more = typed.contains(',') && !(named && typed.trim_end().ends_with(','));
    let starts = |n: &&str| n.contains(',') && n.starts_with(typed);
    if more && !(named && cursor <= end) && names.iter().any(starts) {
        return cursor + rest[cursor..].find(',').unwrap_or(rest.len() - cursor);
    }
    end
}

/// Offers the polar files of `dir` and one folder down.
fn polar_items(dir: &Path, offer: &mut impl FnMut(String, CompletionItemKind, String)) {
    let mut names: Vec<String> = ["csv", "pol", "txt"]
        .iter()
        .flat_map(|ext| crate::sweep::files_of_kind(dir, ext))
        .filter(|n| !n.contains([',', ';']) && n.trim() == n)
        .collect();
    // The folder's own first, as they are found.
    names.sort_by_key(|n| (n.contains('/'), n.clone()));
    for name in names {
        let path = dir.join(&name);
        let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= LARGEST_POLAR);
        if let Some(sets) = small.then(|| polar_file(&path).ok()).flatten() {
            let detail = format!("polar file: {}", polars(sets.len()));
            offer(name, CompletionItemKind::FILE, detail);
        }
    }
}
