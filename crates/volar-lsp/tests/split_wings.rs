//! T3964: the note on surfaces that meet at their ends but stand in different
//! components, in the editor, and the quick fix that gives them one.
//!
//! - The note stands on the name of each surface that it moves, and is
//!   `volar check`'s; the fix, offered on each of these lines alone, ends it.
//! - It changes a number and keeps the comment behind it, adds the lines where
//!   there are none (also for the surface whose number the others take), on LF
//!   and CRLF text, and changes nothing else.
//! - Two groups have a fix each. None on AVL's samples.
//!
//! T3968, T3973: the note on uneven strips at a joint, and the fix that gives
//! the wide ones' surface more of them.

use std::path::{Path, PathBuf};

use lsp_types::{CodeAction, Diagnostic, DiagnosticSeverity, TextEdit};
use volar_lsp::diagnostics::{avl_diagnostics, path_to_uri};
use volar_lsp::split_wings::{even_fixes, split_fixes};
use volar_testdata::runs_dir;

fn here() -> PathBuf {
    runs_dir().join("no-such-model.avl")
}

fn notes(text: &str, path: &Path) -> Vec<Diagnostic> {
    let mut all = avl_diagnostics(text, Some(path));
    all.retain(|d| d.message.contains(" meet at their ends "));
    all
}

fn fixes(text: &str, lines: (u32, u32)) -> Vec<CodeAction> {
    let path = here();
    let published = avl_diagnostics(text, Some(&path));
    split_fixes(text, &path_to_uri(&path).unwrap(), &path, lines, &published)
}

/// `text` (ASCII) with the action's edits made.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn applied(text: &str, a: &CodeAction) -> String {
    let changes = a.edit.as_ref().unwrap().changes.as_ref().unwrap();
    assert_eq!(changes.len(), 1);
    let mut edits: Vec<TextEdit> = changes[&path_to_uri(&here()).unwrap()].clone();
    edits.sort_by_key(|e| std::cmp::Reverse(e.range.start));
    let at = |p: lsp_types::Position| {
        let before = text.split_inclusive('\n').take(p.line as usize);
        before.map(str::len).sum::<usize>() + p.character as usize
    };
    let mut out = text.to_string();
    for e in edits {
        out.replace_range(at(e.range.start)..at(e.range.end), &e.new_text);
    }
    out
}

/// Panels of a wing side by side at `x`, a name and the lines after its
/// spacings each.
fn panels(x: f64, of: &[(&str, &str)]) -> String {
    let panel = |(k, (name, own)): (usize, &(&str, &str))| {
        let (a, b) = (k, k + 1);
        format!(
            "SURFACE\n{name}\n4 1.0 5 1.0\n{own}SECTION\n{x} {a} 0 1 0\nSECTION\n{x} {b} 0 1 0\n"
        )
    };
    of.iter().enumerate().map(panel).collect()
}

const HEADER: &str = "M\n0.0\n0 0 0.0\n8. 1. 8.\n0. 0. 0.\n";

/// The lines that the notes of `text` stand on.
fn on(text: &str) -> Vec<&str> {
    let line = |d: &Diagnostic| text.lines().nth(d.range.start.line as usize).unwrap();
    notes(text, &here()).iter().map(line).collect()
}

#[test]
fn the_note_and_its_fix() {
    let own = ["", "COMPONENT ! group\n 4 ! mine\n", "INDEX\n1\n", ""];
    let named: Vec<(&str, &str)> = ["A", "B", "C", "D"].into_iter().zip(own).collect();
    let fixed = [
        "COMPONENT\n1\n",
        "COMPONENT ! group\n 1 ! mine\n",
        "INDEX\n1\n",
        "COMPONENT\n1\n",
    ];
    let good: Vec<(&str, &str)> = ["A", "B", "C", "D"].into_iter().zip(fixed).collect();
    for end in ["\n", "\r\n"] {
        let text = (HEADER.to_string() + &panels(0., &named)).replace('\n', end);
        let want = (HEADER.to_string() + &panels(0., &good)).replace('\n', end);
        // Not on A, whose number the others take, nor on C, which has it.
        assert_eq!(on(&text), ["B", "D"]);
        let found = notes(&text, &here());
        for d in &found {
            assert_eq!(d.severity, Some(DiagnosticSeverity::INFORMATION));
            assert_eq!(
                d.message,
                "A, B, C and D meet at their ends but stand in components 1, 4, 1 and 4, so AVL's \
                 vortex cores weaken what they do to each other there; `COMPONENT` 1 in each \
                 joins them"
            );
        }
        let lines: Vec<u32> = found.iter().map(|d| d.range.start.line).collect();
        for n in 0..text.lines().count() as u32 {
            let got = fixes(&text, (n, n));
            assert_eq!(got.len(), usize::from(lines.contains(&n)), "line {n}");
            let Some(a) = got.first() else { continue };
            assert_eq!(a.title, "Put A, B, C and D in COMPONENT 1");
            assert_eq!(a.is_preferred, Some(true));
            assert_eq!(a.diagnostics.as_ref(), Some(&found));
            assert_eq!(applied(&text, a), want);
        }
        assert_eq!(notes(&want, &here()), []);
        assert!(fixes(&want, (0, u32::MAX)).is_empty());
    }
}

#[test]
fn two_groups_have_a_fix_each() {
    let wing = [("A", ""), ("B", "")];
    let tail = [("C", "COMPONENT\n9\n"), ("D", "")];
    let text = format!("{HEADER}{}{}", panels(0., &wing), panels(7., &tail));
    assert_eq!(on(&text), ["B", "D"]);
    let all = fixes(&text, (0, u32::MAX));
    let titles: Vec<&str> = all.iter().map(|a| &a.title[..]).collect();
    assert_eq!(
        titles,
        ["Put A and B in COMPONENT 1", "Put C and D in COMPONENT 9"]
    );
    let once = applied(&text, &all[1]);
    assert_eq!(on(&once), ["B"]);
    let both = applied(&once, &fixes(&once, (0, u32::MAX))[0]);
    assert!(on(&both).is_empty());
    assert_eq!(both.matches("COMPONENT\n1\n").count(), 2);
    assert_eq!(both.matches("COMPONENT\n9\n").count(), 2);
}

#[test]
fn none_on_avls_samples() {
    let mut files = 0;
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|x| x == "avl") {
            let bytes = std::fs::read(&path).unwrap();
            let text = volar_io::text::decode(&bytes).text;
            assert_eq!(notes(&text, &path), [], "{}", path.display());
            files += 1;
        }
    }
    assert_eq!(files, 55);
}

/// T3968: surfaces that meet with strips of very different width: the note of
/// `volar check` on the name of the one with the wide strips.
#[test]
fn uneven_strips_at_a_joint_are_marked_on_the_wide_ones() {
    let of = |strips: [u32; 2]| {
        let panel = |k: usize| {
            format!(
                "SURFACE\nP{k}\n4 1.0 {} 0\nCOMPONENT\n1\nSECTION\n0 {k} 0 1 0\nSECTION\n0 {} 0 1 0\n",
                strips[k],
                k + 1
            )
        };
        let text = format!("M\n0\n0 0 0\n8 1 8\n0 0 0\n{}{}", panel(0), panel(1));
        let mut all = avl_diagnostics(&text, Some(&here()));
        all.retain(|d| d.message.contains(" times as wide as "));
        let lines: Vec<&str> = text.lines().collect();
        (all.iter())
            .map(|d| {
                assert_eq!(d.severity, Some(DiagnosticSeverity::INFORMATION));
                let note = d.message.split(", which ").next().unwrap().to_string();
                (lines[d.range.start.line as usize].to_string(), note)
            })
            .collect::<Vec<_>>()
    };
    let note = |wide: &str, fine: &str| {
        let note = format!(
            "the strips of {wide} are 5.0 times as wide as those of {fine} where the two meet (1 and 0.2)"
        );
        vec![(wide.to_string(), note)]
    };
    assert_eq!(of([5, 1]), note("P1", "P0"));
    assert_eq!(of([1, 5]), note("P0", "P1"));
    assert_eq!(of([5, 5]), []);
}

/// T3973: two panels with the span line `own` of the second, 1 long over
/// strips of 0.05.
fn beside(own: &str) -> String {
    format!(
        "{HEADER}SURFACE\nIn\n4 1.0 20 0\nCOMPONENT\n1\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n\
         SURFACE\nOut é\n{own}\nCOMPONENT\n1\nSECTION\n0 1 0 1 0\nSECTION\n0 2 0 1 0\n"
    )
}

/// The notes on uneven strips of `text`, and the fixes for its lines `lines`.
fn evens(text: &str, lines: (u32, u32)) -> (Vec<Diagnostic>, Vec<CodeAction>) {
    let path = here();
    let mut notes = avl_diagnostics(text, Some(&path));
    let uri = path_to_uri(&path).unwrap();
    let fixes = even_fixes(text, &uri, &path, lines, &notes);
    notes.retain(|d| d.message.contains(" times as wide as "));
    (notes, fixes)
}

const ALL: (u32, u32) = (0, u32::MAX);

#[test]
fn more_strips_even_a_joint() {
    // Even spacing, AVL's commas, and a comment that stays; cosine spacing.
    let lines = [
        ("4 1.0 5 0 ! mine", "4 1.0 20 0 ! mine"),
        ("\t4, 1.0, 5.0, 0", "\t4, 1.0, 20, 0"),
        ("4 1.0 2 1.0", "4 1.0 7 1.0"),
    ];
    for (own, fixed) in lines {
        for end in ["\n", "\r\n"] {
            let text = beside(own).replace('\n', end);
            let (notes, all) = evens(&text, ALL);
            assert_eq!((notes.len(), all.len()), (1, 1), "{own}");
            let n = fixed.split([' ', ',']).filter(|f| !f.is_empty()).nth(2);
            let title = format!(
                "Give Out é {} strips, as narrow as those of In where they meet",
                n.unwrap()
            );
            assert_eq!(all[0].title, title);
            assert_eq!(all[0].diagnostics.as_ref(), Some(&notes));
            // Strips cost time: not one that is made without a look at it.
            assert_eq!(all[0].is_preferred, None);
            let now = applied(&text, &all[0]);
            assert_eq!(now, beside(fixed).replace('\n', end));
            assert_eq!(evens(&now, ALL), (vec![], vec![]));
            // On the note's line alone.
            let at = notes[0].range.start.line;
            for k in 0..text.lines().count() as u32 {
                let count = evens(&text, (k, k)).1.len();
                assert_eq!(count, usize::from(k == at), "line {k}");
            }
        }
    }
}

/// None where the line doesn't set the strips or writes them in Fortran's way,
/// nor where AVL's arrays are too small, though the note is there.
#[test]
fn no_strips_are_offered_that_cant_be() {
    let of = |text: &str| {
        let (notes, all) = evens(text, ALL);
        (notes.len(), all.len())
    };
    assert_eq!(of(&beside("4 1.0 5 0")), (1, 1));
    assert_eq!(
        of(&beside("4 1.0 5 0").replace("4 1.0 20", "10 1.0 251")),
        (1, 0)
    );
    assert_eq!(
        of(&beside("4 1.0 5 0").replace("4 1.0 20", "10 1.0 250")),
        (1, 1)
    );
    let sections =
        beside("4 1.0").replace("0 1 0 1 0\nSECTION\n0 2", "0 1 0 1 0 5 0\nSECTION\n0 2");
    assert_eq!(of(&sections), (1, 0));
    // A note from before an edit is none of these.
    let path = here();
    let text = beside("4 1.0 5 0");
    let old = avl_diagnostics(&text, Some(&path));
    let uri = path_to_uri(&path).unwrap();
    let now = beside("4 1.0 4 0");
    assert!(even_fixes(&now, &uri, &path, ALL, &old).is_empty());
}
