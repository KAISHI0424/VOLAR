//! T4050: the quick fix of the mark on `Sref` and `Bref` (T4049, whose marks
//! diagnostics.rs tests).

use std::path::PathBuf;

use lsp_types::{CodeAction, CodeActionKind, Diagnostic};
use volar_geom::input::load_avl_bytes;
use volar_lsp::diagnostics::{avl_diagnostics, path_to_uri};
use volar_lsp::reference_size::reference_fixes;
use volar_testdata::runs_dir;

const ALL: (u32, u32) = (0, u32::MAX);

fn path() -> PathBuf {
    runs_dir().join("not-there.avl")
}

fn marks(text: &str) -> Vec<Diagnostic> {
    let all = avl_diagnostics(text, Some(&path()));
    (all.into_iter())
        .filter(|d| d.message.contains("ref "))
        .collect()
}

fn fixes(text: &str, lines: (u32, u32)) -> Vec<CodeAction> {
    let uri = path_to_uri(&path()).unwrap();
    reference_fixes(text, &uri, &path(), lines, &marks(text))
}

/// `text` with the action's one edit, within a line, made.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn applied(text: &str, a: &CodeAction) -> String {
    let edit = a.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let [e] = &edit.values().next().unwrap()[..] else {
        panic!("one edit");
    };
    assert_eq!(e.range.start.line, e.range.end.line);
    let line = e.range.start.line as usize;
    let at: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    let at = |character: u32| at + character as usize;
    let (start, end) = (at(e.range.start.character), at(e.range.end.character));
    format!("{}{}{}", &text[..start], e.new_text, &text[end..])
}

/// A wing of area 8, span 8 and chord 1, its reference line given.
fn wing(refs: &str) -> String {
    format!(
        "T\n0\n0 0 0\n# Sref Cref Bref\n{refs}\n0 0 0\nSURFACE\nW\n4 1 8 1\nYDUPLICATE\n0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n"
    )
}

#[test]
fn each_fix_writes_the_wings_own_values() {
    // The line as given, then each fix: its title, the line it makes, and how
    // many marks it takes away and leaves.
    type Fix = (&'static str, &'static str, usize, usize);
    let table: &[(&str, &[Fix])] = &[
        ("8 1 8", &[]),
        ("8.5 1 7.9 ! 4 1 4", &[]),
        ("4 1 8", &[("Set Sref to 8", "8 1 8", 1, 0)]),
        // A point far away (T4051) has no fix, and none of these.
        ("8 1 8\n500 0 0", &[]),
        ("8 1 4 ! 4 1 4", &[("Set Bref to 8", "8 1 8 ! 4 1 4", 1, 0)]),
        (
            "\t4.0, 1.5E0   4.00\t! half",
            &[
                (
                    "Set Sref to 8 and Bref to 8",
                    "\t8, 1.5E0   8\t! half",
                    2,
                    0,
                ),
                ("Set Sref to 8", "\t8, 1.5E0   4.00\t! half", 1, 1),
                ("Set Bref to 8", "\t4.0, 1.5E0   8\t! half", 1, 1),
            ],
        ),
        // In other units, the chord with them...
        (
            "8e4 100.0 800",
            &[("Set Sref to 8, Cref to 1 and Bref to 8", "8 1 8", 2, 0)],
        ),
        (
            "0.08 0.123456789 0.8",
            &[(
                "Set Sref to 8, Cref to 1.23457 and Bref to 8",
                "8 1.23457 8",
                2,
                0,
            )],
        ),
        // ...or in the model's own, or not there at all.
        (
            "8e4 1.2 800",
            &[("Set Sref to 8 and Bref to 8", "8 1.2 8", 2, 0)],
        ),
        (
            "8e4 0 800",
            &[("Set Sref to 8 and Bref to 8", "8 0 8", 2, 0)],
        ),
    ];
    for end in ["\n", "\r\n"] {
        for (refs, want) in table {
            let text = wing(refs).replace('\n', end);
            let given = marks(&text);
            let all = fixes(&text, ALL);
            let titles: Vec<&str> = all.iter().map(|a| &a.title[..]).collect();
            let wanted: Vec<&str> = want.iter().map(|w| w.0).collect();
            assert_eq!(titles, wanted, "{refs}");
            assert_eq!(fixes(&text, (4, 4)), all);
            assert_eq!(fixes(&text, (0, 3)), []);
            assert_eq!(fixes(&text, (5, 99)), []);
            for (a, (_, line, fixed, left)) in all.iter().zip(*want) {
                assert_eq!(a.kind, Some(CodeActionKind::QUICKFIX));
                let of = a.diagnostics.as_ref().unwrap();
                assert!(of.iter().all(|d| given.contains(d)));
                assert_eq!((of.len(), given.len()), (*fixed, fixed + left), "{refs}");
                let new = applied(&text, a);
                assert_eq!(new, wing(line).replace('\n', end));
                assert_eq!(marks(&new).len(), *left, "{line}");
            }
        }
    }
    // A text that is no model has none.
    assert_eq!(fixes("T\nno numbers\n", ALL), []);
}

/// AVL's own models with half their area and span, or given in centimeters
/// for meters: the first fix leaves no mark, and the model's own size.
#[test]
fn the_samples_get_their_size_back() {
    let (mut halves, mut units) = (0, 0);
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let file = entry.unwrap().path();
        if file.extension().is_none_or(|e| e != "avl") {
            continue;
        }
        let name = file.file_name().unwrap().to_str().unwrap().to_string();
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
        let h = |t: &str| {
            let h = load_avl_bytes(t.as_bytes(), &runs_dir()).unwrap().header;
            [h.sref, h.cref, h.bref]
        };
        let [s, c, b] = h(&text);
        // The line of the three numbers: the fourth that is no comment.
        let rows: Vec<&str> = text.split_inclusive('\n').collect();
        let data = |r: &&str| !r.trim().is_empty() && !r.starts_with(['#', '!']);
        let Some(row) = (rows.iter().copied()).filter(data).nth(3) else {
            continue;
        };
        for (count, [area, chord, span]) in [
            (&mut halves, [0.5, 1.0, 0.5]),
            (&mut units, [1e4, 100.0, 100.0]),
        ] {
            let other = format!("{} {} {}\n", s * area, c * chord, b * span);
            let text = text.replacen(row, &other, 1);
            assert_eq!(h(&text), [s * area, c * chord, b * span], "{name}");
            let all = fixes(&text, ALL);
            let Some(fix) = all.first() else {
                continue;
            };
            let new = applied(&text, fix);
            if marks(&text).len() < 2 {
                continue;
            }
            assert_eq!(marks(&new), [], "{name}");
            let [s2, c2, b2] = h(&new);
            let near = |a: f64, b: f64, by: f64| (a / b - 1.0).abs() < by;
            assert!(near(b2, b, 0.3) && near(s2, s, 0.5), "{name}: {s2} {b2}");
            assert!(near(c2, c, 0.3), "{name}: {c2} {c}");
            *count += 1;
        }
    }
    assert_eq!((halves, units), (38, 47));
}
