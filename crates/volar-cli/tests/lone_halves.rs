//! T4047: what `volar check` says of a surface that is on one side only, in
//! words and as JSON (which files have one is tested in volar-geom's
//! lone_halves.rs).

use assert_cmd::Command;
use serde_json::{Value, json};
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
fn check_names_the_lone_halves() {
    let file = std::env::temp_dir().join(format!("volar-half-{}.avl", volar_testdata::test_id()));
    let name = file.to_str().unwrap();
    let model = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1 8 1\nSECTION\n0 0 0 1 0\n\
                 SECTION\n0 4.5 0 1 0\nSURFACE\nPlate\n4 1 4 1\nTRANSLATE\n0 -5 0\n\
                 SECTION\n0 -1 0 1 0\nSECTION\n0 -1 1 1 0\n";
    std::fs::write(&file, model).unwrap();
    let said = |args: &[&str]| -> Vec<String> {
        let text = check(args);
        let notes = text.lines().filter_map(|l| l.split_once(": note: "));
        let notes = notes.map(|(_, note)| note.to_string());
        notes.filter(|n| n.contains("side only")).collect()
    };
    assert_eq!(
        said(&[name]),
        [
            "surface `Wing` is on the right side only (y 0 to 4.5), with no surface across from it \
             (is a YDUPLICATE missing, or iYsym 1?)",
            "surface `Plate` is on the left side only (y -6), with no surface across from it (is a \
             YDUPLICATE missing, or iYsym 1?)"
        ]
    );
    let json = |file: &str| -> Value { serde_json::from_str(&check(&["--json", file])).unwrap() };
    assert_eq!(
        json(name)["lone_halves"],
        json!([
            {"surface": "Wing", "side": "right", "y": [0.0, 4.5]},
            {"surface": "Plate", "side": "left", "y": [-6.0, -6.0]},
        ])
    );
    std::fs::remove_file(&file).unwrap();
    // A whole airplane, and half a wing at AVL's own plane of symmetry.
    for file in ["plane.avl", "ellip.avl"] {
        assert_eq!(said(&[file]), [""; 0], "{file}");
        assert_eq!(json(file).get("lone_halves"), None, "{file}");
    }
}
