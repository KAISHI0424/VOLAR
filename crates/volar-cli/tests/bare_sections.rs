//! T3631: what `volar check` says of the sections without an airfoil among
//! cambered ones, in words and as JSON (which files have one is tested in
//! volar-geom's bare_sections.rs).

use assert_cmd::Command;
use volar_testdata::runs_dir;

fn check(args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .arg("check")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn check_names_the_bare_sections() {
    for (file, surface, line) in [
        ("h.avl", "Wing", 44),
        ("d81.avl", "Fuselage", 232),
        ("d81t.avl", "Fuselage", 232),
    ] {
        let text = check(&[file]);
        let notes: Vec<&str> = text.lines().filter(|l| l.contains(": note: ")).collect();
        let want = format!(
            "{file}: note: surface `{surface}`: the section at line {line} has no airfoil, though \
             the surface has cambered ones: AVL takes a flat plate there, and the camber fades \
             away towards it (is an AFILE or NACA line missing?)"
        );
        assert!(notes.contains(&want.as_str()), "{notes:?}");
        // The line is the one with the section's numbers.
        let model = std::fs::read_to_string(runs_dir().join(file)).unwrap();
        let row = model.lines().nth(line - 1).unwrap();
        let numbers: Vec<f64> = row
            .split_whitespace()
            .map_while(|n| n.parse().ok())
            .collect();
        assert!(numbers.len() >= 5, "{row}");
        let v: serde_json::Value = serde_json::from_str(&check(&["--json", file])).unwrap();
        assert_eq!(
            v["bare_sections"],
            serde_json::json!([{"surface": surface, "lines": [line]}])
        );
    }
    // Its sections are all symmetric, or have camber each.
    for file in ["plane.avl", "vanilla.avl", "longwing.avl"] {
        assert!(!check(&[file]).contains("no airfoil"), "{file}");
        assert!(
            !check(&["--json", file]).contains("bare_sections"),
            "{file}"
        );
    }
}
