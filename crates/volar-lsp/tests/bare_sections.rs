//! T3636: the quick fix of the note on a section without an airfoil among
//! cambered ones (T3631): the airfoil of the section beside it, as it is
//! written there.

use std::path::{Path, PathBuf};

use lsp_types::{CodeAction, Position, Range};
use volar_geom::bare_sections::BareSections;
use volar_geom::input::load_avl_bytes;
use volar_lsp::bare_sections::bare_fixes;
use volar_lsp::diagnostics::{avl_diagnostics, path_to_uri};
use volar_testdata::runs_dir;

const ALL: (u32, u32) = (0, u32::MAX);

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
        let [a] = &got[..] else {
            panic!("{name}: {got:?}");
        };
        assert!(a.title.starts_with(title), "{}", a.title);
        let fixed = applied(&text, a);
        let avl = load_avl_bytes(fixed.as_bytes(), &runs_dir()).unwrap();
        assert_eq!(BareSections::of(&avl, &runs_dir()), [], "{name}");
    }
}
