//! T3636: the quick fix of the note on a section without an airfoil among
//! cambered ones (T3631): the airfoil of the section beside it, as it is
//! written there.

use std::path::{Path, PathBuf};

use lsp_types::{CodeAction, Position, Range};
use volar_geom::bare_sections::BareSections;
use volar_geom::input::{load_avl_bytes, thickness_leftover_warnings};
use volar_lsp::bare_sections::{bare_fixes, leftover_fixes};
use volar_lsp::diagnostics::{avl_diagnostics, path_to_uri};
use volar_testdata::runs_dir;

const ALL: (u32, u32) = (0, u32::MAX);
const PLATE: &str = "Write NACA 0000, the flat plate the forces take here";

fn path() -> PathBuf {
    runs_dir().join("not-there.avl")
}

fn fixes(text: &str, path: &Path, lines: (u32, u32)) -> Vec<CodeAction> {
    let uri = path_to_uri(path).unwrap();
    bare_fixes(text, &uri, path, lines, &avl_diagnostics(text, Some(path)))
}

/// `text` with the action's one insertion made.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn applied(text: &str, a: &CodeAction) -> String {
    let edit = a.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let [e] = &edit.values().next().unwrap()[..] else {
        panic!("one edit");
    };
    assert_eq!(e.range.start, e.range.end);
    let line = e.range.start.line as usize;
    let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    let at = start + e.range.start.character as usize;
    format!("{}{}{}", &text[..at], e.new_text, &text[at..])
}

fn wing(sections: &[&str]) -> String {
    let mut text = String::from("T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1 8 1\n");
    for (k, more) in sections.iter().enumerate() {
        text += &format!("#----\nSECTION\n0 {k} 0 1 0\n{more}");
    }
    text
}

#[test]
fn the_fix_copies_what_is_written() {
    // Each keyword, with what may stand beside it: other keywords, a comment,
    // a chord range, an airfoil before it that AVL drops, capitals.
    let naca = "CLAF\n1.1\nNACA ! mine\n 2412\t! sweet\nCONTROL\nflap 1 0.7 0 0 0 1\n";
    let points = "AIRFOIL 0 1\n1 0\n# nose\n0.5 0.08\n0 0\n0.5 -0.04\n1 0\nCLAF\n1.1\n";
    let file = "NACA\n0012\nafile\nag35.dat\n";
    for (given, title, copied) in [
        (naca, "NACA section", "NACA ! mine\n 2412\t! sweet\n"),
        (
            points,
            "AIRFOIL points",
            "AIRFOIL 0 1\n1 0\n0.5 0.08\n0 0\n0.5 -0.04\n1 0\n",
        ),
        (file, "AFILE", "afile\nag35.dat\n"),
    ] {
        for crlf in [false, true] {
            let ends = |t: &str| match crlf {
                true => t.replace('\n', "\r\n"),
                false => t.to_string(),
            };
            let text = ends(&wing(&[given, "CLAF\n1\n"]));
            let got = fixes(&text, &path(), ALL);
            let [a] = &got[..] else {
                panic!("{got:?}");
            };
            assert_eq!(
                a.title,
                format!("Copy the {title} of the section at line 11")
            );
            assert_eq!(a.diagnostics.as_ref().unwrap().len(), 1);
            let fixed = applied(&text, a);
            assert_eq!(fixed, ends(&wing(&[given, &format!("{copied}CLAF\n1\n")])));
            assert_eq!(fixes(&fixed, &path(), ALL), []);
            let avl = load_avl_bytes(fixed.as_bytes(), &runs_dir()).unwrap();
            let [one, two] = &avl.surfaces[0].sections[..] else {
                panic!("two sections");
            };
            assert_eq!(one.airfoil, two.airfoil);
            assert!(one.airfoil.is_some());
        }
    }
}

#[test]
fn which_section_it_copies() {
    let (a, b) = ("NACA\n2412\n", "NACA\n4412\n");
    // The nearest before it, past another without one; the next one for the
    // first.
    let text = wing(&["", a, "", "", b]);
    let lines = [11, 19, 22];
    let titles: Vec<String> = (fixes(&text, &path(), ALL).into_iter())
        .map(|a| a.title)
        .collect();
    let copy = "Copy the NACA section of the section at line 14";
    assert_eq!(titles, [copy; 3]);
    // Only on the line of the section's own numbers.
    for line in 0..text.lines().count() as u32 {
        let got = fixes(&text, &path(), (line, line));
        assert_eq!(
            got.len(),
            usize::from(lines.contains(&(line + 1))),
            "{line}"
        );
        for a in got {
            let mark = &a.diagnostics.as_ref().unwrap()[0].range;
            assert_eq!(mark.start, Position::new(line, 0));
        }
    }
    // Each fix ends its own section's note.
    let one = applied(&text, &fixes(&text, &path(), (18, 18))[0]);
    let avl = load_avl_bytes(one.as_bytes(), &runs_dir()).unwrap();
    assert_eq!(BareSections::of(&avl, &runs_dir())[0].lines, [11, 24]);
    // Numbers that end the text.
    let text = wing(&[a, ""]);
    let text = text.trim_end();
    let fixed = applied(text, &fixes(text, &path(), ALL)[0]);
    assert_eq!(fixed, format!("{text}\n{a}"));
}

#[test]
fn none_without_a_note() {
    for sections in [&["", ""][..], &["NACA\n0012\n", ""], &["NACA\n2412\n"; 2]] {
        assert_eq!(fixes(&wing(sections), &path(), ALL), []);
    }
    assert_eq!(fixes("T\nno numbers\n", &path(), ALL), []);
}

#[test]
fn the_samples_and_the_server() {
    use lsp_server::{Notification, Request};
    for (name, line, title) in [
        ("h.avl", 44, "Copy the NACA section of the section at line "),
        ("d81.avl", 232, "Copy the AFILE of the section at line "),
    ] {
        let path = runs_dir().join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let text = text.replace("\r\n", "\n");
        let uri = path_to_uri(&path).unwrap();
        let mut server = volar_lsp::Server::new();
        server.handle_notification(Notification::new(
            "textDocument/didOpen".to_string(),
            serde_json::json!({"textDocument":
                {"uri": uri, "languageId": "avl", "version": 1, "text": text}}),
        ));
        let at = Position::new(line - 1, 3);
        let r = server.handle_request(Request::new(
            1.into(),
            "textDocument/codeAction".to_string(),
            serde_json::json!({"textDocument": {"uri": uri}, "range": Range::new(at, at),
                "context": {"diagnostics": []}}),
        ));
        let got: Vec<CodeAction> = serde_json::from_value(r.response_result.unwrap()).unwrap();
        // On d81 the flat plate comes first (T3646).
        let both = usize::from(name == "d81.avl");
        assert_eq!(got.len(), 1 + both, "{name}: {got:?}");
        let a = &got[both];
        assert!(a.title.starts_with(title), "{}", a.title);
        assert_eq!(both == 1, got[0].title == PLATE);
        let fixed = applied(&text, a);
        let avl = load_avl_bytes(fixed.as_bytes(), &runs_dir()).unwrap();
        assert_eq!(BareSections::of(&avl, &runs_dir()), [], "{name}");
    }
}

/// T3646: `NACA 0000` for a section that takes the outline points an earlier
/// surface left. It ends the warning and the NaN pressures, and the solution
/// stays the same bit for bit.
#[test]
fn a_flat_plate_for_leftover_points() {
    use volar_aero::{OperatingPoint, Prepared, Solution};
    use volar_geom::{Vec3, mesh::Mesh};
    let dir = runs_dir();
    let solved = |text: &str| -> (Solution, usize) {
        let file = load_avl_bytes(text.as_bytes(), &dir).unwrap();
        let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
        let p = OperatingPoint {
            alpha: 0.05,
            beta: 0.02,
            wrot: Vec3::new(0.001, -0.002, 0.003),
            delcon: vec![1.0; mesh.n_controls],
            mach: file.header.mach,
            xyz_ref: file.header.xyz_ref,
            cdref: 0.0,
        };
        let ready = Prepared::new(&file, &mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
        let s = ready
            .solve(&file, &mesh, &p, &vec![0.0; mesh.n_designs])
            .unwrap();
        let surfaces = volar_aero::oml::oml_surfaces(&mesh, &s.dcp).unwrap();
        let elements = surfaces.iter().flat_map(|s| &s.elements);
        let nan = elements.filter(|e| e.iter().any(|x| x.is_nan())).count();
        (s, nan)
    };
    let mut offered = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "avl") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let text = text.replace("\r\n", "\n");
        let uri = path_to_uri(&path).unwrap();
        let fixes = |text: &str, lines| {
            leftover_fixes(
                text,
                &uri,
                &path,
                lines,
                &avl_diagnostics(text, Some(&path)),
            )
        };
        let got = fixes(&text, ALL);
        let [a] = &got[..] else {
            assert_eq!(got, [], "{}", path.display());
            continue;
        };
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        assert_eq!(a.title, PLATE);
        let marks = a.diagnostics.as_ref().unwrap();
        assert_eq!(marks.len(), 1);
        assert!(
            marks[0]
                .message
                .contains("left over from an earlier surface")
        );
        // On its own line only.
        let line = marks[0].range.start.line;
        assert_eq!(fixes(&text, (line, line)).len(), 1);
        assert_eq!(fixes(&text, (0, line - 1)), []);
        assert_eq!(fixes(&text, (line + 1, u32::MAX)), []);

        let fixed = applied(&text, a);
        let (own, rest) = fixed.split_at(fixed.len() - text.len() + own_end(&text, line));
        assert!(own.ends_with("\nNACA\n0000\n"), "{name}");
        assert!(text.ends_with(rest), "{name}");
        assert_eq!(fixes(&fixed, ALL), [], "{name}");
        let file = load_avl_bytes(fixed.as_bytes(), &dir).unwrap();
        assert_eq!(thickness_leftover_warnings(&file, &dir), [], "{name}");
        // The same edit in a CR LF editor.
        let crlf = text.replace('\n', "\r\n");
        let [b] = &fixes(&crlf, ALL)[..] else {
            panic!("{name}: one fix");
        };
        assert_eq!(applied(&crlf, b), fixed.replace('\n', "\r\n"), "{name}");

        let (before, after) = (solved(&text), solved(&fixed));
        assert_eq!(before.0, after.0, "{name}: the solution");
        assert_eq!((before.1, after.1), (64, 0), "{name}: NaN pressures");
        offered.push(name);
    }
    offered.sort();
    assert_eq!(offered, ["d81", "d81t"]);
}

/// Where the line `line` (from 0) of `text` ends, its line end included.
fn own_end(text: &str, line: u32) -> usize {
    let lines = text.split_inclusive('\n').take(line as usize + 1);
    lines.map(str::len).sum()
}

/// T3646: numbers that end the text, and a model without such a section.
#[test]
fn a_flat_plate_at_the_end_of_the_text() {
    let other = "SURFACE\nTail\n4 1 4 1\nSECTION\n5 0 0 1 0\nNACA\n0012\nSECTION\n5 1 0 1 0";
    let text = format!("{}{other}", wing(&["NACA\n2412\n"; 2]));
    let uri = path_to_uri(&path()).unwrap();
    let fixes = |t: &str| leftover_fixes(t, &uri, &path(), ALL, &avl_diagnostics(t, Some(&path())));
    let got = fixes(&text);
    let [a] = &got[..] else {
        panic!("{got:?}");
    };
    let fixed = applied(&text, a);
    assert_eq!(fixed, format!("{text}\nNACA\n0000\n"));
    assert_eq!(fixes(&fixed), []);
    // Nothing is left over from an earlier surface here.
    assert_eq!(fixes(&wing(&["NACA\n2412\n", ""])), []);
    assert_eq!(fixes("T\nno numbers\n"), []);
}
