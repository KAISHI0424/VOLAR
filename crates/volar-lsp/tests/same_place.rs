//! T3821: the quick fixes of the warnings on surfaces and sections at one
//! place (T3819, T3820, T285): after each one the file has no such warning
//! and the model solves.

use std::path::PathBuf;

use lsp_types::CodeAction;
use volar_aero::exec::{OperatingPoint, solve};
use volar_geom::Vec3;
use volar_geom::input::load_avl_bytes;
use volar_geom::mesh::Mesh;
use volar_lsp::diagnostics::{avl_diagnostics, path_to_uri};
use volar_lsp::document::offset;
use volar_lsp::same_place::place_fixes;
use volar_testdata::runs_dir;

const ALL: (u32, u32) = (0, u32::MAX);
const WING: &str = "SECTION\n0 0 0 1 0\nSECTION\n0 2 0 1 0\n";

fn path() -> PathBuf {
    runs_dir().join("not-there.avl")
}

fn fixes(text: &str, lines: (u32, u32)) -> Vec<CodeAction> {
    let uri = path_to_uri(&path()).unwrap();
    let published = avl_diagnostics(text, Some(&path()));
    let got = place_fixes(text, &uri, &path(), lines, &published);
    for a in &got {
        // Never the preferred one: Fix All leaves it to the user.
        assert_eq!(a.is_preferred, None);
        assert!(!a.diagnostics.as_ref().unwrap().is_empty(), "{a:?}");
    }
    got
}

/// `text` with the action's edits made.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn applied(text: &str, a: &CodeAction) -> String {
    let changes = a.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let mut edits = changes.values().next().unwrap().clone();
    edits.sort_by_key(|e| std::cmp::Reverse(e.range.start));
    let mut new = text.to_string();
    for e in edits {
        let at = |p| offset(text, p).unwrap();
        new.replace_range(at(e.range.start)..at(e.range.end), &e.new_text);
    }
    new
}

/// The warnings of the file's load, and whether it solves without one.
fn state(text: &str) -> (Vec<String>, bool) {
    let dir = runs_dir();
    let file = load_avl_bytes(text.as_bytes(), &dir).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let point = OperatingPoint {
        alpha: 0.1,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: 0.0,
        xyz_ref: [0.0; 3],
        cdref: 0.0,
    };
    let solved = solve(&file, &mesh, &point, &vec![0.0; mesh.n_designs]);
    let fine = solved.is_ok_and(|s| s.warnings.is_empty() && s.totals.loads.cl > 0.0);
    let said = file.warnings.iter().map(|w| w.message.clone()).collect();
    (said, fine)
}

/// The titles of `text`'s fixes; the only one's result is `want` (or, with a
/// CR LF file, `want` with these line ends), quiet and solvable.
fn fixed(text: &str, title: &str, want: &str) {
    assert_eq!(state(text).0.len(), 1, "{:?}", state(text));
    for crlf in [false, true] {
        let ends = |t: &str| {
            if crlf {
                t.replace('\n', "\r\n")
            } else {
                t.to_string()
            }
        };
        let text = ends(text);
        let got = fixes(&text, ALL);
        let titles: Vec<&str> = got.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(titles, [title]);
        let new = applied(&text, &got[0]);
        assert_eq!(new, ends(want));
        assert_eq!(state(&new), (vec![], true));
        assert!(fixes(&new, ALL).is_empty());
    }
}

fn two(first: &str, second: &str) -> String {
    format!(
        "T\n0\n0 0 0\n4 1 4\n0 0 0\n#---\nSURFACE\nWing\n4 1 8 1\n{first}{WING}\
         SURFACE\nOther\n4 1 8 1\n{second}{WING}"
    )
}

#[test]
fn a_component_of_its_own() {
    let title = |n: i32| format!("Give 'Other' the COMPONENT {n} of its own");
    // Its number changed, the comment beside it kept.
    let text = two("COMPONENT\n1\n", "COMPONENT\n 1  ! as the wing\n");
    let want = two("COMPONENT\n1\n", "COMPONENT\n 3  ! as the wing\n");
    fixed(&text, &title(3), &want);
    // By its older name, and past the largest number.
    let text = two("INDEX\n7\n", "INDEX\n7\n");
    fixed(&text, &title(8), &two("INDEX\n7\n", "INDEX\n8\n"));
    // None of its own: the wing took its place's number.
    let text = two("COMPONENT\n2\n", "");
    fixed(&text, &title(3), &two("COMPONENT\n2\n", "COMPONENT\n3\n"));
    // The place's numbers count the images.
    let text = two("YDUPLICATE\n0\nCOMPONENT\n1\n", "COMPONENT\n1\n");
    let want = two("YDUPLICATE\n0\nCOMPONENT\n1\n", "COMPONENT\n4\n");
    fixed(&text, &title(4), &want);
}

#[test]
fn no_yduplicate() {
    let wing = |dup: &str, a: &str, b: &str| {
        format!(
            "T\n0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nWing\n4 1 8 1\n{dup}COMPONENT\n1\n\
             SECTION\n0 {a} 1 0\nSECTION\n0 {b} 1 5\n"
        )
    };
    let title = "Remove the YDUPLICATE of 'Wing'";
    // A wing drawn on both sides; the comment between the two lines stays.
    let whole = |dup: &str| wing(dup, "-2 0", "2 0");
    fixed(
        &whole("YDUPLICATE\n! the plane\n0.0 ! here\n"),
        title,
        &whole("! the plane\n"),
    );
    // A fin on the plane (T285's warning; this one alone has no lift in the xz plane).
    let fin = |dup: &str| wing(dup, "0 0", "0 2");
    let got = fixes(&fin("YDUPLICATE\n0\n"), ALL);
    let on_plane: Vec<&CodeAction> = got.iter().filter(|a| a.title == title).collect();
    assert_eq!((got.len(), on_plane.len()), (1, 1), "{got:?}");
    let new = applied(&fin("YDUPLICATE\n0\n"), &got[0]);
    assert_eq!(new, fin(""));
    assert_eq!(state(&new).0, Vec::<String>::new());
}

#[test]
fn one_section_less() {
    let wing = |middle: &str| {
        format!(
            "T\n0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nWing\n4 1\n#--\nSECTION\n0 0 0 1 0 3 0\n\
             #--\n{middle}SECTION\n0 2 0 1 0\n"
        )
    };
    let one = |spans: &str, more: &str| format!("SECTION\n0 1 0 1 0 {spans}\n{more}#-\n");
    let more = "NACA\n2412\nCONTROL\nflap 1 0.7 0 0 0 1\n";
    let title = "Remove section 2 of 'Wing', the same as section 3";
    let text = wing(&(one("2 0", more) + &one("4 1", more)));
    // The second one's Nspan and Sspace are those of the strips after it.
    fixed(&text, title, &wing(&one("4 1", more)));
    // Not where they differ: which one is meant is the user's choice.
    for other in [
        "NACA\n2412\n",
        "",
        "NACA\n2412\nCONTROL\nflap 1 0.8 0 0 0 1\n",
    ] {
        let text = wing(&(one("2 0", more) + &one("4 1", other)));
        assert_eq!(state(&text).0.len(), 1, "{other}");
        assert_eq!(fixes(&text, ALL), [], "{other}");
    }
    let angled = one("4 1", more).replace("0 1 0 1 0 4", "0 1 0 1 2 4");
    assert_eq!(fixes(&wing(&(one("2 0", more) + &angled)), ALL), []);
    // Nor where the surface would keep one section.
    let last = "T\n0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nWing\n4 1 3 0\nSECTION\n0 0 0 1 0\nSECTION\n0 0 0 1 0\n";
    assert_eq!(state(last).0.len(), 1);
    assert_eq!(fixes(last, ALL), []);
}

/// Only on the warning's own line, and none on the samples.
#[test]
fn on_its_line_alone() {
    let text = two("COMPONENT\n1\n", "COMPONENT\n1\n");
    let line = 1 + text.lines().position(|l| l == "Other").unwrap() as u32;
    assert_eq!(fixes(&text, (line, line)).len(), 1);
    assert_eq!(fixes(&text, (0, line - 1)), []);
    assert_eq!(fixes(&text, (line + 1, u32::MAX)), []);
    // Three at one place: each of the later two gets one fix for its pairs.
    let third = format!("{text}SURFACE\nThird\n4 1 8 1\nCOMPONENT\n1\n{WING}");
    let got = fixes(&third, ALL);
    let said: Vec<_> = (got.iter())
        .map(|a| (a.title.as_str(), a.diagnostics.as_ref().unwrap().len()))
        .collect();
    let of = |name: &str| format!("Give '{name}' the COMPONENT 4 of its own");
    assert_eq!(said, [(of("Other").as_str(), 1), (of("Third").as_str(), 2)]);
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "avl") {
            let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into_owned();
            let uri = path_to_uri(&p).unwrap();
            assert_eq!(
                place_fixes(&text, &uri, &p, ALL, &[]),
                [],
                "{}",
                p.display()
            );
        }
    }
}
