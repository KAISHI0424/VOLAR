//! T4047: the mark on a surface that is on one side only, and its quick fix.

use std::path::{Path, PathBuf};

use lsp_types::{CodeAction, CodeActionKind, Diagnostic, DiagnosticSeverity, Position};
use volar_geom::input::load_avl_bytes;
use volar_geom::mesh::Mesh;
use volar_lsp::diagnostics::{avl_diagnostics, path_to_uri};
use volar_lsp::lone_halves::mirror_fixes;
use volar_testdata::runs_dir;

const ALL: (u32, u32) = (0, u32::MAX);

fn path() -> PathBuf {
    runs_dir().join("not-there.avl")
}

fn marks(text: &str) -> Vec<Diagnostic> {
    let all = avl_diagnostics(text, Some(&path()));
    (all.into_iter())
        .filter(|d| d.message.contains("side only"))
        .collect()
}

fn fixes(text: &str, lines: (u32, u32)) -> Vec<CodeAction> {
    let uri = path_to_uri(&path()).unwrap();
    mirror_fixes(text, &uri, &path(), lines, &marks(text))
}

/// `text` with the action's one insertion, at the start of a line, made.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn applied(text: &str, a: &CodeAction) -> String {
    let edit = a.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let [e] = &edit.values().next().unwrap()[..] else {
        panic!("one edit");
    };
    assert_eq!((e.range.start, e.range.start.character), (e.range.end, 0));
    let line = e.range.start.line as usize;
    let at: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    format!("{}{}{}", &text[..at], e.new_text, &text[at..])
}

fn mesh(text: &str) -> Mesh {
    let file = load_avl_bytes(text.as_bytes(), &runs_dir()).unwrap();
    Mesh::from_avl(&file, Path::new("."), false).unwrap()
}

/// AVL's plane.avl without the `YDUPLICATE` of its wing and its stabilizer.
#[test]
fn the_fix_gives_the_plane_its_other_half_back() {
    let whole = std::fs::read_to_string(runs_dir().join("plane.avl")).unwrap();
    let whole = whole.replace("\r\n", "\n");
    assert_eq!(marks(&whole), []);
    assert_eq!(fixes(&whole, ALL), []);
    let mut text = String::new();
    let mut lines = whole.split_inclusive('\n');
    let mut left_out = 0;
    while let Some(line) = lines.next() {
        if line.to_ascii_uppercase().starts_with("YDUP") {
            lines.by_ref().find(|l| !l.starts_with(['!', '#'])).unwrap();
            left_out += 1;
        } else {
            text += line;
        }
    }
    assert_eq!(left_out, 2);
    for end in ["\n", "\r\n"] {
        let mut text = text.replace('\n', end);
        let strips = |t: &str| mesh(t).strips.len();
        assert!(strips(&text) < strips(&whole));
        let given = marks(&text);
        assert_eq!(given.len(), 2);
        let all = fixes(&text, ALL);
        for (k, name) in ["WING", "STAB"].into_iter().enumerate() {
            // The surface's numbers, the first line below its name that is no
            // comment.
            let rows: Vec<&str> = text.lines().collect();
            let at = rows.iter().position(|r| r.trim() == name).unwrap();
            let line = (at + 1..)
                .find(|&n| !rows[n].starts_with(['!', '#']))
                .unwrap();
            let mark = &marks(&text)[0];
            assert_eq!(mark.range.start, Position::new(line as u32, 0));
            assert_eq!(mark.severity, Some(DiagnosticSeverity::INFORMATION));
            assert_eq!(all[k].title, format!("Mirror {name} with YDUPLICATE 0"));
            assert_eq!(all[k].kind, Some(CodeActionKind::QUICKFIX));
            assert_eq!(all[k].diagnostics.as_deref(), Some(&given[k..=k]));
            // On that line only.
            let n = line as u32;
            let [fix] = &fixes(&text, (n, n))[..] else {
                panic!("one fix for {name}")
            };
            assert_eq!(fixes(&text, (0, n - 1)), []);
            let new = applied(&text, fix);
            let added = format!("{}{end}YDUPLICATE{end}0.0{end}", rows[line]);
            assert!(new.contains(&added), "{new}");
            assert_eq!(
                new.len(),
                text.len() + added.len() - rows[line].len() - end.len()
            );
            assert_eq!(marks(&new).len(), 1 - k);
            text = new;
        }
        // The same lattice as the plane's own.
        let (got, want) = (mesh(&text), mesh(&whole));
        assert_eq!(got.strips.len(), want.strips.len());
        for (a, b) in got.vortices.iter().zip(&want.vortices) {
            assert_eq!(
                (a.left, a.right, a.control_point),
                (b.left, b.right, b.control_point)
            );
        }
    }
    // A text that is no model has none.
    assert_eq!(fixes("T\nno numbers\n", ALL), []);
}

/// T4048: the same words on the surface in the model tree's answer and the 3D
/// view's, with the note on a turned fin (T4046) after them.
#[test]
fn the_tree_and_the_3d_view_say_it_too() {
    let fin = "SURFACE\nFin\n4 1 4 1\nSECTION\n5 0 0 1 2\nSECTION\n5 0 1 1 2\n";
    let plate = "SURFACE\nPlate\n4 1 4 1\nSECTION\n5 9 0 1 0\nSECTION\n5 9 1 1 0\n";
    let tail = "SURFACE\nTail\n4 1 4 1\nYDUPLICATE\n0\nSECTION\n5 0 0 1 0\nSECTION\n5 1 0 1 0\n";
    let text = format!("T\n0\n0 0 0\n1 1 1\n0 0 0\n{tail}{fin}{plate}");
    let said: Vec<String> = (avl_diagnostics(&text, None).into_iter())
        .map(|d| d.message)
        .filter(|m| m.contains("side only") || m.contains("plane of symmetry"))
        .collect();
    // The fin's note is on both its sections.
    let [half, turned, again] = &said[..] else {
        panic!("{said:?}")
    };
    let (half, turned) = if half.contains("side only") {
        (half, turned)
    } else {
        (again, half)
    };
    let doubts = |v: &serde_json::Value| -> Vec<(String, Option<serde_json::Value>)> {
        let list = v["surfaces"].as_array().unwrap().iter();
        list.map(|s| {
            (
                s["name"].as_str().unwrap().to_string(),
                s.get("doubts").cloned(),
            )
        })
        .collect()
    };
    let of = |name: &str, note: Option<&String>| {
        let note = note.map(|n| serde_json::json!([n]));
        (name.to_string(), note)
    };
    let tree = volar_lsp::model::avl_model(&text, None);
    let want = [
        of("Tail", None),
        of("Fin", Some(turned)),
        of("Plate", Some(half)),
    ];
    assert_eq!(doubts(&tree), want);
    // The tail and its image first.
    let drawn = doubts(&volar_lsp::geometry::avl_geometry(&text, None));
    assert_eq!(drawn.len(), 4);
    assert!(drawn[..2].iter().all(|(_, d)| d.is_none()), "{drawn:?}");
    assert_eq!(drawn[2..], want[1..]);
}
