//! T2778: a surface without vortex elements (`Nchordwise` 0) as an
//! information diagnostic on that number.
//!
//! - None, some and all surfaces empty: exact ranges and texts, with
//!   comments, tabs and commas in the file, and on CRLF text.
//! - All of AVL's samples: none has the note. The recorded files of
//!   `tests/data/empty-strips` have it where AVL lists strips without loads.
//! - When all are empty, the text is `volar check`'s (its own test,
//!   `no_vortices.rs`, pins the same words).

use std::path::Path;

use lsp_types::{Diagnostic, DiagnosticSeverity, Position, Range};
use serde_json::Value;
use volar_lsp::diagnostics::avl_diagnostics;
use volar_testdata::{runs_dir, workspace_root};

const ALL: &str = "no surface has vortex elements (Nchordwise is 0): the surfaces carry no load \
                   and the far field is NaN, as in AVL";

fn notes(text: &str, path: Option<&Path>) -> Vec<Diagnostic> {
    let mut all = avl_diagnostics(text, path);
    let planes = "iYsym and iZsym are both on"; // T3129, greff has one
    all.retain(|d| {
        d.severity == Some(DiagnosticSeverity::INFORMATION) && !d.message.starts_with(planes)
    });
    all
}

/// (line, first and last column, message) of each, 0-based.
fn keys(text: &str) -> Vec<(u32, u32, u32, String)> {
    notes(text, None)
        .into_iter()
        .map(|d| {
            assert_eq!(d.source.as_deref(), Some("volar"));
            assert_eq!(d.range.start.line, d.range.end.line);
            let (a, b) = (d.range.start.character, d.range.end.character);
            (d.range.start.line, a, b, d.message)
        })
        .collect()
}

fn one(name: &str) -> String {
    format!(
        "surface `{name}` has no vortex elements (Nchordwise is below 1): it carries no load, as in AVL"
    )
}

/// A wing and a tail with the given spacing lines, the tail's after a comment.
fn model(wing: &str, tail: &str) -> String {
    format!(
        "T\n0.0\n0 0 0.0\n4.0 1.0 4.0\n0.0 0.0 0.0\n\
         SURFACE\nWing\n{wing}\nSECTION\n0 -2 0 1 0\nSECTION\n0 2 0 1 0\n\
         SURFACE\nTail é\n# Nchord Cspace\n{tail}\nSECTION\n3 -1 0 1 0\nSECTION\n3 1 0 1 0\n"
    )
}

#[test]
fn none_some_and_all() {
    let full = "4 1.0 6 1.0";
    let wing = |a, b, m: &str| (7, a, b, m.to_string());
    let tail = |a, b, m: &str| (15, a, b, m.to_string());
    let wing_only = one("Wing");
    let tail_only = one("Tail é");
    let cases = [
        (full, full, vec![]),
        (full, "0 1.0 4 1.0", vec![tail(0, 1, &tail_only)]),
        (full, "\t 0\t1.0 4 1.0", vec![tail(2, 3, &tail_only)]),
        (full, "  00,1.0,4,1.0", vec![tail(2, 4, &tail_only)]),
        ("0 1.0 6 1.0", full, vec![wing(0, 1, &wing_only)]),
        (
            " 0 1.0 6 1.0",
            "0 1.0 4 1.0",
            vec![wing(1, 2, ALL), tail(0, 1, ALL)],
        ),
        // AVL takes a negative number as none.
        (full, " -2 1.0 4 1.0", vec![tail(1, 3, &tail_only)]),
        // One chordwise vortex is enough.
        ("1 1.0 6 1.0", "1 1.0 4 1.0", vec![]),
    ];
    for (w, t, want) in cases {
        let text = model(w, t);
        assert_eq!(keys(&text), want, "{w:?} {t:?}");
        assert_eq!(keys(&text.replace('\n', "\r\n")), want, "{w:?} {t:?} CRLF");
    }
}

/// A model without any surface has nothing to mark.
#[test]
fn bodies_only() {
    let head = "T\n0.0\n0 0 0.0\n4.0 1.0 4.0\n0.0 0.0 0.0\n";
    assert_eq!(keys(head), []);
}

/// T3215: a control on empty surfaces alone is marked at its name on each of
/// its lines, and nowhere when one of them can move it.
#[test]
fn a_control_that_moves_nothing() {
    let with = |wing: &str, tail: &str| {
        let text = model("4 1.0 6 1.0", "0 1.0 4 1.0");
        let second = text.rfind("SURFACE").unwrap();
        let (a, b) = text.split_at(second);
        format!("{a}{wing}{b}{tail}")
    };
    let found = |text: &str| -> Vec<(u32, u32, u32, String)> {
        let of = |d: &lsp_types::Diagnostic| {
            let r = d.range;
            assert_eq!(r.start.line, r.end.line);
            assert_eq!(d.severity, Some(lsp_types::DiagnosticSeverity::INFORMATION));
            let at = (r.start.line, r.start.character, r.end.character);
            (at.0, at.1, at.2, d.message.clone())
        };
        let all = volar_lsp::diagnostics::avl_diagnostics(text, None);
        let idle = all.iter().filter(|d| d.message.contains("moves nothing"));
        idle.map(of).collect()
    };
    let line = |text: &str, n: usize, what: &str| {
        let at = text.match_indices(what).nth(n).unwrap().0;
        text[..at].matches('\n').count() as u32
    };
    let note = |name: &str| {
        format!("control `{name}` moves nothing: its surface `Tail é` has no vortex elements")
    };
    let tail = "CONTROL\n  flap 1 0.6\nCONTROL\ntab 1\t0.6\n";
    let text = with("", tail);
    let want = vec![
        (line(&text, 0, "flap"), 2, 6, note("flap")),
        (line(&text, 0, "tab 1"), 0, 3, note("tab")),
    ];
    assert_eq!(found(&text), want);
    let text = with("CONTROL\nflap 1 0.6\n", tail);
    let want = vec![(line(&text, 0, "tab 1"), 0, 3, note("tab"))];
    assert_eq!(found(&text), want);
    // AVL ends a name at a blank, not at a tab.
    let text = with("", "CONTROL\ntab\t1 0.6\n");
    let want = vec![(line(&text, 0, "tab\t"), 0, 5, note("tab\t1"))];
    assert_eq!(found(&text), want);
    // It keeps 16 bytes of one; the whole word is marked.
    let text = with("", "CONTROL\na-name-of-20-letters 1 0.6\n");
    let want = vec![(line(&text, 0, "a-name"), 0, 20, note("a-name-of-20-let"))];
    assert_eq!(found(&text), want);
    assert_eq!(found(&with("", "")), []);
}

#[test]
fn the_recorded_files() {
    let dir = workspace_root().join("tests/data/empty-strips");
    for (file, line, message, controls) in [
        ("tail-last.avl", 16, one("Tail"), &[20, 24][..]),
        ("all-empty.avl", 7, ALL.to_string(), &[]),
    ] {
        let path = dir.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        // T3215: the elevator's two lines.
        let (idle, got): (Vec<_>, Vec<_>) = notes(&text, Some(&path))
            .into_iter()
            .partition(|d| d.message.starts_with("control `elevator` moves nothing: "));
        let of = |&l: &u32| Range::new(Position::new(l, 0), Position::new(l, 8));
        let want: Vec<Range> = controls.iter().map(of).collect();
        let idle: Vec<Range> = idle.iter().map(|d| d.range).collect();
        assert_eq!(idle, want, "{file}");
        // T4047: their surfaces are halves, as recorded.
        let (halves, got): (Vec<_>, Vec<_>) =
            (got.into_iter()).partition(|d| d.message.contains(" on the right side only ("));
        assert!(!halves.is_empty(), "{file}");
        let [d] = &got[..] else {
            panic!("{file}: {got:?}");
        };
        let at = |c| Position::new(line, c);
        assert_eq!(d.range, Range::new(at(0), at(1)), "{file}");
        assert_eq!(d.message, message, "{file}");
    }
}

#[test]
fn no_sample_has_one() {
    let mut files = 0;
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "avl") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let text = volar_io::text::decode(&bytes).text.into_owned();
        let mut found = notes(&text, Some(&path));
        found.retain(|d| !d.message.contains("no airfoil")); // T3631, three have one
        found.retain(|d| !d.message.contains(" times as wide as ")); // T3968, two have one
        assert_eq!(found, [], "{}", path.display());
        let none = marked(&text, Some(&path)).concat();
        assert!(none.iter().all(Option::is_none), "{}", path.display());
        files += 1;
    }
    assert!(files > 20, "{files}");
}

/// T3087: the `noVortices` of each surface of the model tree's answer and of
/// the 3D view's (images included), whose empty surfaces have no panel but
/// their strips.
fn marked(text: &str, path: Option<&Path>) -> [Vec<Option<String>>; 2] {
    let of = |v: &Value| -> Vec<Option<String>> {
        let list = v["surfaces"].as_array().unwrap().iter();
        list.map(|s| s.get("noVortices").map(|n| n.as_str().unwrap().into()))
            .collect()
    };
    let drawn = volar_lsp::geometry::avl_geometry(text, path);
    for s in drawn["surfaces"].as_array().unwrap() {
        let count = |key: &str| s[key].as_array().unwrap().len();
        assert_eq!(s.get("noVortices").is_some(), count("panels") == 0, "{s}");
        assert!(count("strips") > 0, "{s}");
    }
    [of(&volar_lsp::model::avl_model(text, path)), of(&drawn)]
}

#[test]
fn the_tree_and_the_3d_view_mark_the_same_surfaces() {
    let full = "4 1.0 6 1.0";
    let (wing, tail) = (Some(one("Wing")), Some(one("Tail é")));
    let all = Some(ALL.to_string());
    let cases = [
        (full, full, [None, None]),
        (full, "0 1.0 4 1.0", [None, tail.clone()]),
        (full, "-2 1.0 4 1.0", [None, tail]),
        ("0 1.0 6 1.0", full, [wing, None]),
        ("0 1.0 6 1.0", "0 1.0 4 1.0", [all.clone(), all]),
    ];
    for (w, t, want) in cases {
        let text = model(w, t);
        let both = [want.to_vec(), want.to_vec()];
        assert_eq!(marked(&text, None), both, "{w:?} {t:?}");
    }
    // An image has its surface's note.
    let text = model("0 1.0 6 1.0", full).replacen("SECTION", "YDUPLICATE\n0\nSECTION", 1);
    let wing = Some(one("Wing"));
    let want = [vec![wing.clone(), None], vec![wing.clone(), wing, None]];
    assert_eq!(marked(&text, None), want);
    // Nothing is marked while the file has an error.
    let broken = format!("{}SURFACE\nX\nno number\n", model("0 1.0 6 1.0", full));
    let m = volar_lsp::model::avl_model(&broken, None);
    assert_eq!(m["status"], "error");
    for s in m["surfaces"].as_array().unwrap() {
        assert!(s.get("noVortices").is_none(), "{s}");
    }
}

/// T3573: a control that a run file can't name is marked at its name on each
/// of its lines.
#[test]
fn a_control_that_a_run_file_can_not_name() {
    let path = workspace_root().join("tests/data/names-in-names/wing.avl");
    let text = std::fs::read_to_string(&path).unwrap();
    let row = |name: &str, n: usize| {
        let mut rows = (text.lines().enumerate()).filter(|(_, l)| l.starts_with(name));
        rows.nth(n).unwrap().0 as u32
    };
    let marks: Vec<(Range, String)> = notes(&text, Some(&path))
        .into_iter()
        .map(|d| {
            assert_eq!(d.severity, Some(lsp_types::DiagnosticSeverity::INFORMATION));
            (d.range, d.message)
        })
        .collect();
    let mark = |name: &str, n: usize, why: &str| {
        let at = |c: usize| Position::new(row(name, n), c as u32);
        let message = format!("control `{name}` can't be {why}; another name avoids it");
        (Range::new(at(0), at(name.len())), message)
    };
    let flap = "set in a run file: AVL 3.52 takes its line for that of `yawflap`, which has \
                `flap` in it";
    let roll = "given a value in a run file: AVL 3.52 takes `roll -> roll` for one that holds \
                `Cl roll mom`, which has `roll` in it";
    assert_eq!(
        marks,
        [
            mark("flap", 0, flap),
            mark("roll", 0, roll),
            mark("flap", 1, flap),
            mark("roll", 1, roll),
        ]
    );
}

/// T3631: the numbers of each section without an airfoil among cambered ones
/// are marked, with `volar check`'s note.
#[test]
fn a_section_without_an_airfoil() {
    let path = volar_testdata::runs_dir().join("h.avl");
    let text = std::fs::read_to_string(&path).unwrap();
    let bare = |text: &str| -> Vec<(u32, u32, u32, String)> {
        (notes(text, Some(&path)).into_iter())
            .filter(|d| d.message.contains("no airfoil"))
            .map(|d| {
                let r = d.range;
                assert_eq!(r.start.line, r.end.line);
                (r.start.line, r.start.character, r.end.character, d.message)
            })
            .collect()
    };
    let width = |line: u32| text.lines().nth(line as usize).unwrap().len() as u32;
    let note = |sections: &str| {
        format!(
            "surface `Wing`: the {sections} no airfoil, though the surface has cambered ones: \
             AVL takes a flat plate there, and the camber fades away towards it (is an AFILE or \
             NACA line missing?)"
        )
    };
    assert_eq!(
        bare(&text),
        [(43, 0, width(43), note("section at line 44 has"))]
    );
    // As it is typed: an airfoil there, and one more section without.
    let marked: Vec<&str> = text.lines().collect();
    let mut given = marked.clone();
    given.insert(44, "NACA\n2412");
    assert_eq!(bare(&(given.join("\n") + "\n")), []);
    let mut more = marked;
    more.extend(["SECTION", "0 1.5 1 1 0"]);
    let last = more.len() as u32;
    let sections = format!("sections at lines 44 and {last} have");
    let got = bare(&(more.join("\n") + "\n"));
    let want = [
        (43, 0, width(43), note(&sections)),
        (last - 1, 0, 11, note(&sections)),
    ];
    assert_eq!(got, want);
}
