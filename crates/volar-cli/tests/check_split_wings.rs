//! T3964: `volar check` notes surfaces that meet at their ends but stand in
//! different components (`Mesh::split_wings`), and what the note says to do
//! gives the wing its load back.
//!
//! - A wing in three panels without `COMPONENT` lines: the note and the JSON
//!   beside it, which the schema takes and refuses when changed.
//! - The joined panels have the lift and the induced drag of the same wing in
//!   one surface to 1e-9, and so do vortices without cores, where the plain
//!   ones miss 26 % of the lift.
//! - None for the joined ones, nor with `CORE` 0 0.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};

fn volar(dir: &Path, args: &[&str]) -> String {
    let out = (Command::cargo_bin("volar").unwrap())
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

fn parsed(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&volar(dir, args)).unwrap()
}

/// A wing of half span 5 in panels of (name, first and last y), ten strips a
/// unit of span, each with the lines `own`; `core` stands before them.
fn wing(core: &str, own: &str, panels: &[(&str, f64, f64)]) -> String {
    let mut s = format!("M\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0 0 0\n{core}");
    for (name, from, to) in panels {
        let strips = 10.0 * (to - from);
        write!(
            s,
            "SURFACE\n{name}\n4 1.0 {strips} 0.0\n{own}YDUPLICATE\n0.0\n\
             SECTION\n0 {from} 0 1 2\nSECTION\n0 {to} 0 1 2\n"
        )
        .unwrap();
    }
    s
}

const PANELS: [(&str, f64, f64); 3] = [("Root", 0., 2.), ("Mid", 2., 4.), ("Tip", 4., 5.)];

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-split-wings-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in [
        ("plain", wing("", "", &PANELS)),
        ("joined", wing("", "COMPONENT\n1\n", &PANELS)),
        ("lines", wing("CORE\n0 0 1\n", "", &PANELS)),
        ("one", wing("", "", &[("Wing", 0., 5.)])),
    ] {
        std::fs::write(dir.join(format!("{name}.avl")), text).unwrap();
    }
    dir
}

#[test]
fn the_note_and_its_json() {
    let dir = folder();
    let notes = |name: &str| -> Vec<String> {
        let all = volar(&dir, &["check", name]);
        (all.lines().filter(|l| l.contains(": note: ")))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(
        notes("plain.avl"),
        [
            "plain.avl: note: Root, Mid and Tip meet at their ends but stand in components 1, 3 \
             and 5, so AVL's vortex cores weaken what they do to each other there; `COMPONENT` 1 \
             in each joins them"
        ]
    );
    let v = parsed(&dir, &["check", "--json", "plain.avl"]);
    assert_eq!(
        v["split_wings"],
        json!([{"surfaces": ["Root", "Mid", "Tip"], "components": [1, 3, 5], "component": 1}])
    );
    for name in ["joined.avl", "lines.avl", "one.avl"] {
        assert!(!notes(name).iter().any(|n| n.contains("meet")), "{name}");
        let v = parsed(&dir, &["check", "--json", name]);
        assert_eq!(v.get("split_wings"), None, "{name}");
    }
}

#[test]
fn the_named_component_gives_the_wing_its_load_back() {
    let dir = folder();
    let totals = |name: &str| {
        let v = parsed(&dir, &["solve", "--json", "--alpha=4", name]);
        let t = &v["cases"][0]["totals"];
        ["CL", "CDind"].map(|k| t[k].as_f64().unwrap())
    };
    let [one, joined, plain, lines] =
        ["one.avl", "joined.avl", "plain.avl", "lines.avl"].map(totals);
    for (j, o) in joined.into_iter().zip(one) {
        assert!((j / o - 1.).abs() < 1e-9, "{joined:?} {one:?}");
    }
    for (l, o) in lines.into_iter().zip(one) {
        assert!((l / o - 1.).abs() < 1e-9, "{lines:?} {one:?}");
    }
    // docs/cli-recipes.md says 26 %.
    assert!(
        (1. - plain[0] / one[0] - 0.2619).abs() < 1e-4,
        "{plain:?} {one:?}"
    );
}
