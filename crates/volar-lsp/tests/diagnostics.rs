//! T503: the server's diagnostics for every AVL sample and every scenario
//! file in `tests/data/avl-quirks/` are exactly what `volar check` reports
//! (the same library load: warnings with their lines, or the error with its
//! line and column, and the same messages).

use std::path::{Path, PathBuf};

use lsp_server::Notification;
use lsp_types::notification::{DidOpenTextDocument, Notification as _};
use lsp_types::{
    Diagnostic, DiagnosticSeverity, DidOpenTextDocumentParams, PublishDiagnosticsParams,
    TextDocumentItem, Uri,
};
use volar_lsp::Server;
use volar_testdata::{runs_dir, workspace_root};

fn avl_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            avl_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "avl") {
            out.push(p);
        }
    }
}

/// A `file:` URI for a local path, percent-encoding what a URI can't hold.
fn file_uri(path: &Path) -> Uri {
    let s = path.to_str().unwrap().replace('\\', "/");
    let mut enc = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                enc.push(b as char);
            }
            _ => enc.push_str(&format!("%{b:02X}")),
        }
    }
    let lead = if enc.starts_with('/') { "" } else { "/" };
    format!("file://{lead}{enc}").parse().unwrap()
}

/// Open a file in a fresh server, as the editor sends it, and return what
/// the server publishes.
fn published(path: &Path) -> PublishDiagnosticsParams {
    let bytes = std::fs::read(path).unwrap();
    let text = volar_io::text::decode(&bytes).text.into_owned();
    let mut s = Server::new();
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: file_uri(path),
                language_id: "avl".into(),
                version: 7,
                text,
            },
        },
    ));
    let mut out = s.take_outbox();
    assert_eq!(out.len(), 1, "{}", path.display());
    let n = out.remove(0);
    assert_eq!(n.method, "textDocument/publishDiagnostics");
    serde_json::from_value(n.params).unwrap()
}

/// (0-based line, 0-based start character, severity, message) of each
/// diagnostic, and the same from the library load `volar check` uses.
type Key = (u32, u32, DiagnosticSeverity, String);

fn keys(d: &[Diagnostic]) -> Vec<Key> {
    d.iter()
        .map(|d| {
            assert_eq!(d.source.as_deref(), Some("volar"));
            assert_eq!(d.range.start.line, d.range.end.line);
            (
                d.range.start.line,
                d.range.start.character,
                d.severity.unwrap(),
                d.message.clone(),
            )
        })
        .collect()
}

/// T2763: `volar check`'s note on surfaces of one `COMPONENT`, as a hint on
/// the line after the first `COMPONENT` that is not a comment.
fn lag_hint(path: &Path, text: &str, f: &volar_io::avl::AvlFile, latin1: bool) -> Option<Key> {
    let dir = path.parent().unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(f, dir, latin1).ok()?;
    let note = mesh.no_wake_lag()?.to_string();
    let lines: Vec<&str> = text.lines().collect();
    let k = lines
        .iter()
        .position(|l| l.trim().starts_with("COMP") || l.trim().starts_with("INDEX"))
        .unwrap();
    let row = (k + 1..lines.len())
        .find(|&i| !lines[i].trim().is_empty() && !lines[i].starts_with(['#', '!']))
        .unwrap();
    let start = lines[row].len() - lines[row].trim_start().len();
    Some((row as u32, start as u32, DiagnosticSeverity::HINT, note))
}

/// T3014: `volar check`'s notes on wakes whose vortex cores reach a surface,
/// as hints on the line after its `SURFACE` that is not a comment.
fn wake_hints(path: &Path, text: &str, f: &volar_io::avl::AvlFile, latin1: bool) -> Vec<Key> {
    let dir = path.parent().unwrap();
    let Ok(mesh) = volar_geom::mesh::Mesh::from_avl(f, dir, latin1) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let cores = mesh.wake_cores(f.header.core_used());
    let hint = |c: &volar_geom::wake_cores::WakeCore| {
        let comment = |l: &str| l.trim().is_empty() || l.starts_with(['#', '!']);
        let row = (0..lines.len())
            .filter(|&k| lines[k].trim().to_uppercase().starts_with("SURF"))
            .filter_map(|k| (k + 1..lines.len()).find(|&i| !comment(lines[i])))
            .find(|&i| lines[i].trim() == c.downstream)
            .unwrap_or_else(|| panic!("{}", path.display()));
        let start = lines[row].len() - lines[row].trim_start().len();
        let note = c.to_string();
        (row as u32, start as u32, DiagnosticSeverity::HINT, note)
    };
    cores.iter().map(hint).collect()
}

/// T2778: `volar check`'s note on each surface without vortex elements, on
/// the line of its `Nchordwise` (`empty_surfaces.rs` has a model with no
/// vortex at all, which none of the scenario files is).
fn empty_notes(f: &volar_io::avl::AvlFile) -> Vec<Key> {
    let info = DiagnosticSeverity::INFORMATION;
    let empty = volar_geom::input::EmptySurfaces::of(f);
    let lines = empty.surfaces.iter().map(|&k| f.surfaces[k].line as u32);
    let notes = lines.zip(empty.notes(f));
    notes.map(|(l, text)| (l - 1, 0, info, text)).collect()
}

/// T3573: the notes on the controls that a run file can't name, at each of
/// their lines.
fn misread_notes(text: &str, f: &volar_io::avl::AvlFile) -> Vec<Key> {
    let info = DiagnosticSeverity::INFORMATION;
    let misread = volar_geom::input::MisreadControl::of(f);
    let rows: Vec<&str> = text.lines().collect();
    let mut notes = Vec::new();
    for (k, row) in rows.iter().enumerate().skip(1) {
        // AVL ends a name at a blank, and keeps 16 bytes of it.
        let name = row.split(' ').next().unwrap();
        let own = |c: &&volar_geom::input::MisreadControl| {
            c.name == name || c.name.len() > 12 && name.starts_with(&c.name)
        };
        if rows[k - 1].to_ascii_uppercase().starts_with("CONT") {
            let of = misread.iter().filter(own);
            notes.extend(of.map(|c| (k as u32, 0, info, c.to_string())));
        }
    }
    notes
}

/// T4049: and on reference values of half a wing, at each of them.
fn reference_notes(text: &str, f: &volar_io::avl::AvlFile, dir: &Path) -> Vec<Key> {
    let info = DiagnosticSeverity::INFORMATION;
    let all = volar_geom::reference_size::ReferenceDoubt::of(f, dir);
    if all.is_empty() {
        return Vec::new();
    }
    // The fourth line that is no comment, the title included, and the fifth.
    let rows = (text.lines().enumerate())
        .filter(|(_, l)| !l.trim().is_empty() && !l.starts_with(['#', '!']));
    let rows: Vec<(usize, &str)> = rows.skip(3).take(2).collect();
    let places = |line: &str| -> Vec<u32> {
        let mut from = 0;
        (line.split_whitespace().take(3))
            .map(|n| {
                let at = from + line[from..].find(n).unwrap();
                from = at + n.len();
                at as u32
            })
            .collect()
    };
    let of = |d: &volar_geom::reference_size::ReferenceDoubt| {
        let at = |v: &&str| {
            let names = ["Sref", "Cref", "Bref", "Xref", "Yref", "Zref"];
            let k = names.iter().position(|n| n == v).unwrap();
            let (row, line) = rows[k / 3];
            (row as u32, places(line)[k % 3])
        };
        let (note, values) = (d.to_string(), d.values());
        (values.iter())
            .map(|v| (at(v).0, at(v).1, info, note.clone()))
            .collect::<Vec<Key>>()
    };
    all.iter().flat_map(of).collect()
}

#[test]
fn reference_values_of_half_a_wing_are_marked() {
    let model = |refs: &str| {
        format!(
            "T\n0\n0 0 0\n# Sref Cref Bref\n{refs}\n0 0 0\nSURFACE\nW\n4 1 8 1\nYDUPLICATE\n0\n\
             SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n"
        )
    };
    let marks = |refs: &str| -> Vec<(u32, u32, u32, String)> {
        let all = volar_lsp::diagnostics::avl_diagnostics(&model(refs), None);
        (all.into_iter())
            .map(|d| {
                let lsp_types::Range { start, end } = d.range;
                assert_eq!(d.severity, Some(DiagnosticSeverity::INFORMATION));
                assert_eq!(start.line, end.line);
                (start.line, start.character, end.character, d.message)
            })
            .collect()
    };
    assert_eq!(marks("8 1 8"), []);
    let of = |m: &(u32, u32, u32, String)| (m.0, m.1, m.2);
    let got = marks("\t4.0, 1  4.00 ! half");
    assert_eq!(
        got.iter().map(of).collect::<Vec<_>>(),
        [(4, 1, 4), (4, 9, 13)]
    );
    assert!(
        got[0]
            .3
            .starts_with("Sref is 4, half the area of surface `W` (8, both sides)")
    );
    assert!(
        got[1]
            .3
            .starts_with("Bref is 4, half the span of the surfaces (8)")
    );
    // Both of one note in other units.
    let got = marks("8e4 100 800");
    assert_eq!(
        got.iter().map(of).collect::<Vec<_>>(),
        [(4, 0, 3), (4, 8, 11)]
    );
    assert_eq!(got[0].3, got[1].3);
    assert!(
        got[0]
            .3
            .ends_with("(area 8, span 8): are they in other units?")
    );
    // T4051: the line of the reference point, one number at a time.
    let far = model("8 1 8").replace("8 1 8\n0 0 0", "8 1 8\n 250 0 -25.0 ! mm");
    let got: Vec<_> = (volar_lsp::diagnostics::avl_diagnostics(&far, None).into_iter())
        .map(|d| (d.range.start, d.range.end.character, d.message))
        .collect();
    let places: Vec<_> = (got.iter())
        .map(|(at, to, _)| (at.line, at.character, *to))
        .collect();
    assert_eq!(places, [(5, 1, 4), (5, 7, 12)]);
    let starts = [
        "Xref is 250, 249 behind the model (x 0 to 1)",
        "Zref is -25, 25 below the model (z 0 to 0)",
    ];
    for (m, start) in got.iter().zip(starts) {
        assert!(m.2.starts_with(start), "{m:?}");
    }
}

/// T4047: and on a surface that is on one side only, on its numbers.
fn half_notes(f: &volar_io::avl::AvlFile) -> Vec<Key> {
    let info = DiagnosticSeverity::INFORMATION;
    let all = volar_geom::lone_halves::LoneHalf::of(f);
    (all.iter())
        .map(|h| {
            (
                f.surfaces[h.surface].line as u32 - 1,
                0,
                info,
                h.to_string(),
            )
        })
        .collect()
}

/// T4046: and on a fin that is cambered or set at an angle; no sample has one,
/// so a model of two surfaces.
fn turned_notes(f: &volar_io::avl::AvlFile, dir: &Path) -> Vec<Key> {
    let info = DiagnosticSeverity::INFORMATION;
    let all = volar_geom::turned_fins::TurnedFin::of(f, dir);
    (all.iter())
        .flat_map(|t| (t.sections.iter()).map(|c| (c.line as u32 - 1, 0, info, t.to_string())))
        .collect()
}

#[test]
fn a_cambered_fin_is_marked() {
    let text = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1 8 1\nYDUPLICATE\n0\n\
                SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\nSURFACE\nFin\n4 1 4 1\n\
                SECTION\n5 0 0 1 2\nSECTION\n  5 0 1 1 0\nNACA\n2412\nSECTION\n5 0 2 1 0\n";
    let marks = volar_lsp::diagnostics::avl_diagnostics(text, None);
    let about: Vec<_> = (marks.iter())
        .filter(|d| d.message.contains("lies in the plane of symmetry"))
        .collect();
    let at: Vec<_> = (about.iter())
        .map(|d| (d.range.start.line, d.severity))
        .collect();
    let info = Some(DiagnosticSeverity::INFORMATION);
    assert_eq!(at, [(18, info), (20, info)]);
    let words = "surface `Fin` lies in the plane of symmetry, but it is cambered (line 21: 2.00 % of \
                 the chord) and set at an angle (line 19: 2 deg): it pushes the airplane sideways \
                 and yaws it without sideslip";
    assert!(about.iter().all(|d| d.message == words), "{about:?}");
}

/// T3631: `volar check`'s note on the sections without an airfoil among
/// cambered ones, on the numbers of each.
fn bare_notes(f: &volar_io::avl::AvlFile, dir: &Path) -> Vec<Key> {
    let info = DiagnosticSeverity::INFORMATION;
    let all = volar_geom::bare_sections::BareSections::of(f, dir);
    (all.iter())
        .flat_map(|b| {
            b.lines
                .iter()
                .map(|&l| (l as u32 - 1, 0, info, b.to_string()))
        })
        .collect()
}

/// T3129: `volar check`'s note on both symmetry planes, on the two flags.
fn planes_note(text: &str, f: &volar_io::avl::AvlFile) -> Option<Key> {
    let note = volar_geom::input::BothPlanes::of(f)?.to_string();
    // The third line of the header that holds anything but a comment.
    let read = |l: &&str| !l.trim().is_empty() && !l.starts_with(['#', '!']);
    let row = text.lines().filter(read).nth(2)?;
    let k = text.lines().position(|l| l == row)?;
    let start = row.len() - row.trim_start().len();
    let info = DiagnosticSeverity::INFORMATION;
    Some((k as u32, start as u32, info, note))
}

/// T3968: `volar check`'s notes on the strips where two surfaces meet, on the
/// name of the surface with the wide ones, the line under its `SURFACE`.
fn uneven_notes(path: &Path, text: &str, f: &volar_io::avl::AvlFile, latin1: bool) -> Vec<Key> {
    let dir = path.parent().unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(f, dir, latin1);
    let uneven = mesh.map_or(Vec::new(), |m| m.uneven_joints(f, dir));
    let of = |j: volar_geom::split_wings::UnevenJoint| {
        let named = |w: &[&str]| w[0].trim_end() == "SURFACE" && w[1].trim() == j.names[1];
        let lines: Vec<&str> = text.lines().collect();
        let row = 1 + lines.windows(2).position(named).unwrap();
        let info = DiagnosticSeverity::INFORMATION;
        (row as u32, 0, info, j.to_string())
    };
    uneven.into_iter().map(of).collect()
}

fn expected(path: &Path) -> Vec<Key> {
    let bytes = std::fs::read(path).unwrap();
    let text = volar_io::text::decode(&bytes).text.into_owned();
    let line_utf16 = |line: usize, column: usize| -> u32 {
        let l = text.lines().nth(line.saturating_sub(1)).unwrap_or("");
        l.chars()
            .take(column.saturating_sub(1))
            .map(|c| c.len_utf16() as u32)
            .sum()
    };
    match volar_geom::input::load_avl_bytes(&bytes, path.parent().unwrap()) {
        Ok(f) => f
            .warnings
            .iter()
            .map(|w| {
                (
                    w.line.saturating_sub(1) as u32,
                    0,
                    DiagnosticSeverity::WARNING,
                    w.message.clone(),
                )
            })
            .chain(planes_note(&text, &f))
            .chain(lag_hint(
                path,
                &text,
                &f,
                volar_io::text::decode(&bytes).latin1,
            ))
            .chain(empty_notes(&f))
            .chain(misread_notes(&text, &f))
            .chain(bare_notes(&f, path.parent().unwrap()))
            .chain(turned_notes(&f, path.parent().unwrap()))
            .chain(half_notes(&f))
            .chain(reference_notes(&text, &f, path.parent().unwrap()))
            .chain(wake_hints(
                path,
                &text,
                &f,
                volar_io::text::decode(&bytes).latin1,
            ))
            .chain(uneven_notes(
                path,
                &text,
                &f,
                volar_io::text::decode(&bytes).latin1,
            ))
            .collect(),
        Err(e) => vec![(
            e.line.saturating_sub(1) as u32,
            line_utf16(e.line, e.column),
            DiagnosticSeverity::ERROR,
            e.message,
        )],
    }
}

fn check_all(files: &[PathBuf]) -> (usize, usize, usize) {
    let (mut clean, mut warned, mut refused) = (0, 0, 0);
    for path in files {
        let p = published(path);
        assert_eq!(p.uri, file_uri(path));
        assert_eq!(p.version, Some(7));
        let got = keys(&p.diagnostics);
        assert_eq!(got, expected(path), "{}", path.display());
        match got.first() {
            None => clean += 1,
            Some((_, _, DiagnosticSeverity::ERROR, _)) => refused += 1,
            Some(_) => warned += 1,
        }
    }
    (clean, warned, refused)
}

#[test]
fn every_sample_gets_exactly_volar_checks_warnings() {
    let mut files = Vec::new();
    avl_files(&runs_dir(), &mut files);
    files.sort();
    assert_eq!(files.len(), 55);
    let (clean, warned, refused) = check_all(&files);
    // AVL loads every sample; some have warnings.
    assert_eq!(refused, 0);
    assert_eq!(clean + warned, 55);
    assert!(warned > 0);
}

/// T3129: the note is under the two flags alone, however they are written.
#[test]
fn both_planes_are_marked_on_their_flags() {
    let half = |flags: &str| {
        format!(
            "Hälf ! é\n0.0\n{flags}\n10. 1. 10.\n0. 0. 0.\n0.\nSURFACE\nWing\n4 1. 6 1.\n\
             SECTION\n0. 0. 0. 1. 0.\nCONTROL\nflap 1. 0.7 0. 0. 0. 1.\n\
             SECTION\n0. 5. 0. 1. 0.\nCONTROL\nflap 1. 0.7 0. 0. 0. 1.\n"
        )
    };
    for (flags, marked) in [
        ("1 1 -1.0", Some("1 1")),
        ("  1   -1   0.0  ! both", Some("1   -1")),
        ("\t-1,1,-2.", Some("-1,1")),
        ("1 , 2 0.", Some("1 , 2")),
        ("1 0 -1.0", None),
        ("0 1 -1.0", None),
    ] {
        let text = half(flags);
        let d = volar_lsp::diagnostics::avl_diagnostics(&text, None);
        let notes: Vec<&Diagnostic> = d
            .iter()
            .filter(|d| d.message.starts_with("iYsym and iZsym are both on: "))
            .collect();
        let got = notes.first().map(|d| {
            assert_eq!(d.severity, Some(DiagnosticSeverity::INFORMATION));
            assert_eq!((d.range.start.line, d.range.end.line), (2, 2));
            let r = d.range.start.character as usize..d.range.end.character as usize;
            &flags[r]
        });
        assert_eq!(
            (got, notes.len()),
            (marked, usize::from(marked.is_some())),
            "{flags}"
        );
    }
}

/// T2763: b737's hint, and that it goes once the stabilizer and the fin have
/// a `COMPONENT` of their own; none for a wing alone or for plane.
#[test]
fn surfaces_of_one_component_get_a_hint() {
    let path = runs_dir().join("b737.avl");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    let d = volar_lsp::diagnostics::avl_diagnostics(&text, Some(&path));
    let hints: Vec<&Diagnostic> = d
        .iter()
        .filter(|d| d.severity == Some(DiagnosticSeverity::HINT))
        .collect();
    assert_eq!(hints.len(), 1, "{d:?}");
    assert_eq!(
        hints[0].message,
        "all 11 surfaces share COMPONENT 1, so --rate-terms finds no wake lag between them; \
         add --lag-pairs Wing:Stab,Wing:Fin"
    );
    let row = hints[0].range.start.line as usize;
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[row - 1].starts_with("COMPONENT") && lines[row].trim() == "1");
    assert_eq!(
        lines[..row - 1]
            .iter()
            .filter(|l| l.starts_with("COMP"))
            .count(),
        0
    );
    // The fin's own number. (plane has T3014's hint, on its tail's name.)
    let fin = text.find("\nFin").unwrap();
    let own = text[..fin].to_string() + &text[fin..].replacen("COMPONENT\n1", "COMPONENT\n2", 1);
    assert_ne!(own, text);
    for (t, p) in [
        (own, path),
        (
            std::fs::read_to_string(runs_dir().join("plane.avl")).unwrap(),
            runs_dir().join("plane.avl"),
        ),
        (
            std::fs::read_to_string(runs_dir().join("hershey.avl")).unwrap(),
            runs_dir().join("hershey.avl"),
        ),
    ] {
        let d = volar_lsp::diagnostics::avl_diagnostics(&t, Some(&p));
        assert!(
            !d.iter().any(|d| d.message.contains("share COMPONENT")
                || (d.severity == Some(DiagnosticSeverity::HINT)
                    && !d.message.starts_with("the wake of "))),
            "{}: {d:?}",
            p.display()
        );
    }
}

#[test]
fn every_scenario_file_gets_exactly_volar_checks_result() {
    let mut files = Vec::new();
    avl_files(&workspace_root().join("tests/data/avl-quirks"), &mut files);
    files.sort();
    assert!(files.len() > 100, "{} scenario files", files.len());
    let (_, warned, refused) = check_all(&files);
    assert!(
        warned > 0 && refused > 0,
        "warned {warned}, refused {refused}"
    );
}

/// A Latin-1 file is loaded as its bytes on disk; edited, as the Latin-1
/// bytes the editor saves (T3195), or as UTF-8 when it holds a character
/// Latin-1 has not: one typed, or the U+FFFD of an editor that read the
/// file as UTF-8.
#[test]
fn a_latin1_file_is_loaded_as_the_editor_saves_it() {
    use volar_lsp::diagnostics::load_bytes;
    let path = workspace_root().join("tests/data/avl-quirks/avl-blanks/v44_ctrl_nbsp_lead.avl");
    let disk = std::fs::read(&path).unwrap();
    let text = volar_io::text::decode(&disk).text.into_owned();
    assert!(volar_io::text::decode(&disk).latin1);
    assert_eq!(load_bytes(&text, Some(&path)), disk);
    let edited = format!("{text}\u{e9}\n");
    assert_eq!(
        load_bytes(&edited, Some(&path)),
        [&disk[..], b"\xe9\n"].concat()
    );
    let unread = String::from_utf8_lossy(&disk).into_owned();
    for other in [format!("{text}\u{2013}"), unread] {
        assert_eq!(load_bytes(&other, Some(&path)), other.as_bytes());
    }
    assert_eq!(load_bytes(&text, None), text.as_bytes());
    // A UTF-8 file stays UTF-8.
    let utf8 = workspace_root().join("tests/data/accents/utf8/plane.avl");
    let edited = std::fs::read_to_string(&utf8).unwrap() + "\u{e9}\n";
    assert_eq!(load_bytes(&edited, Some(&utf8)), edited.as_bytes());
}

/// T3195: AVL keeps 40 bytes of a surface's name, so 40 umlauts fit in a
/// Latin-1 file with unsaved edits and are cut in a UTF-8 one, which the
/// editor marks as `volar check` does.
#[test]
fn a_long_accented_name_is_marked_by_its_bytes() {
    for (folder, marked) in [("latin1", false), ("utf8", true)] {
        let path = workspace_root().join(format!("tests/data/accents/{folder}/plane.avl"));
        let text = volar_io::text::decode(&std::fs::read(&path).unwrap())
            .text
            .into_owned();
        let edited = text.replacen("Tragfl\u{fc}gel", &"\u{fc}".repeat(40), 1);
        assert_ne!(edited, text);
        let on = |t: &str| {
            volar_lsp::diagnostics::avl_diagnostics(t, Some(&path))
                .iter()
                .filter(|d| d.message.contains("40"))
                .count()
        };
        assert_eq!(on(&text), 0);
        assert_eq!(on(&edited), usize::from(marked), "{folder}");
    }
}

#[test]
fn non_avl_documents_get_no_diagnostics() {
    let mut s = Server::new();
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: "file:///runs/notes.txt".parse().unwrap(),
                language_id: "plaintext".into(),
                version: 1,
                text: "garbage".into(),
            },
        },
    ));
    assert!(s.take_outbox().is_empty());
    // T2424: a .run file gets marks; with no model beside it, none.
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: "file:///runs/b737.run".parse().unwrap(),
                language_id: "avl-run".into(),
                version: 1,
                text: "garbage".into(),
            },
        },
    ));
    let out = s.take_outbox();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].params["diagnostics"], serde_json::json!([]));
}

#[test]
fn a_broken_file_gets_one_error_at_the_column() {
    let mut s = Server::new();
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: "untitled:Untitled-1".parse().unwrap(),
                language_id: "avl".into(),
                version: 1,
                text: "T\n0\n0 0 x\n".into(),
            },
        },
    ));
    let out = s.take_outbox();
    let p: PublishDiagnosticsParams = serde_json::from_value(out[0].params.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&p.diagnostics).unwrap(),
        serde_json::json!([{
            "range": {"start": {"line": 2, "character": 4}, "end": {"line": 2, "character": 5}},
            "severity": 1,
            "source": "volar",
            "message": "expected a number, found 'x'"
        }])
    );
}

/// T3213: an editor shows a file without its byte order mark and saves it
/// with the same one, so the marked file is what is loaded, edited or not,
/// and its diagnostics name the mark on the line AVL stops at.
#[test]
fn a_file_with_a_byte_order_mark() {
    use volar_lsp::diagnostics::{avl_diagnostics, load_bytes};
    let marks = workspace_root().join("tests/data/marks");
    let read = |name: &str| std::fs::read(marks.join(name)).unwrap();
    let shown = |name: &str| {
        let text = String::from_utf8(read(name)).unwrap();
        text.strip_prefix('\u{feff}').unwrap().to_string()
    };
    for name in [
        "comment.avl",
        "title.avl",
        "title.mass",
        "note.run",
        "foil.dat",
    ] {
        let (path, text) = (marks.join(name), shown(name));
        assert_eq!(load_bytes(&text, Some(&path)), read(name), "{name}");
        // An editor that shows the mark as a character has it once too.
        let whole = format!("\u{feff}{text}");
        assert_eq!(load_bytes(&whole, Some(&path)), read(name), "{name}");
        let edited = format!("{text}# \u{e9}\n");
        let want = [b"\xef\xbb\xbf", edited.as_bytes()].concat();
        assert_eq!(load_bytes(&edited, Some(&path)), want, "{name}");
    }
    let wide = marks.join("wide.avl");
    let text = shown("title.avl");
    assert_eq!(load_bytes(&text, Some(&wide)), read("wide.avl"));

    let one = |text: &str, name: &str| {
        let mut d = avl_diagnostics(text, Some(&marks.join(name)));
        d.retain(|d| d.severity != Some(lsp_types::DiagnosticSeverity::HINT));
        assert_eq!(d.len(), 1, "{name}: {d:?}");
        (
            d[0].severity.unwrap(),
            d[0].range.start.line,
            d[0].message.clone(),
        )
    };
    let error = lsp_types::DiagnosticSeverity::ERROR;
    let (severity, line, message) = one(&shown("comment.avl"), "comment.avl");
    assert_eq!((severity, line), (error, 1));
    assert_eq!(
        message,
        "expected a number, found 'Marked'; the file starts with a UTF-8 byte order mark, so AVL \
         takes line 1 for the title: save it without one"
    );
    let (severity, line, message) = one(&text, "wide.avl");
    assert_eq!((severity, line), (error, 1));
    assert!(
        message.starts_with("the file is UTF-16 text ("),
        "{message}"
    );
    let (severity, line, message) = one(&text, "title.avl");
    assert_eq!(
        (severity, line),
        (lsp_types::DiagnosticSeverity::WARNING, 0)
    );
    assert!(message.contains("UTF-8 byte order mark"), "{message}");
    // Without the mark nothing is wrong: a file not on disk, or the text
    // of a file saved without it.
    let d = avl_diagnostics(&shown("comment.avl"), None);
    let hint = Some(lsp_types::DiagnosticSeverity::HINT);
    assert!(d.iter().all(|d| d.severity == hint), "{d:?}");
}
