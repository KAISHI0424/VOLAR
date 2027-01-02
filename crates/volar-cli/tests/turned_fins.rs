//! T4046: what `volar check` says of a cambered fin, in words and as JSON
//! (which files have one is tested in volar-geom's turned_fins.rs), and the
//! side force that it speaks of.

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::runs_dir;

fn volar(dir: &std::path::Path, args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// test.avl with `airfoil` in both sections of its fin, whose numbers are on
/// lines 96 and 104 (and two more after each airfoil), the lower one at `ainc`.
fn with_fin(ainc: &str, airfoil: &str) -> String {
    let text = std::fs::read_to_string(runs_dir().join("test.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let (rest, fin) = text.split_at(text.find("V-stab").unwrap());
    let mut out = rest.to_string();
    let mut numbers = 0;
    for line in fin.split_inclusive('\n') {
        let row: Vec<&str> = line.split_whitespace().collect();
        // Xle Yle Zle Chord Ainc Nspan Sspace
        if row.len() == 7 && row.iter().all(|n| n.parse::<f64>().is_ok()) {
            let angle = if numbers == 0 { ainc } else { row[4] };
            numbers += 1;
            out += &format!("{} {angle} 0 0\n{airfoil}", row[..4].join(" "));
        } else {
            out += line;
        }
    }
    assert_eq!(numbers, 2);
    out
}

#[test]
fn check_names_a_cambered_fin() {
    let dir = std::env::temp_dir().join(format!("volar-turned-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    for (ainc, airfoil, words, sections) in [
        ("0", "", "", vec![]),
        ("0", "NACA\n0012\n", "", vec![]),
        (
            "0",
            "NACA\n4412\n",
            "cambered (lines 96 and 106: up to 4.00 % of the chord)",
            vec![(96, 0.04, 0.0), (106, 0.04, 0.0)],
        ),
        (
            "1",
            "",
            "set at an angle (line 96: 1 deg)",
            vec![(96, 0.0, 1.0)],
        ),
    ] {
        std::fs::write(dir.join("fin.avl"), with_fin(ainc, airfoil)).unwrap();
        let text = volar(&dir, &["check", "fin.avl"]);
        let notes: Vec<&str> = (text.lines())
            .filter(|l| l.contains("plane of symmetry"))
            .collect();
        let want = format!(
            "fin.avl: note: surface `V-stab` lies in the plane of symmetry, but it is {words}: it \
             pushes the airplane sideways and yaws it without sideslip"
        );
        let want = if sections.is_empty() {
            vec![]
        } else {
            vec![want.as_str()]
        };
        assert_eq!(notes, want);
        let v: Value = serde_json::from_str(&volar(&dir, &["check", "--json", "fin.avl"])).unwrap();
        if sections.is_empty() {
            assert_eq!(v.get("turned_fins"), None);
        } else {
            let [fin] = &v["turned_fins"].as_array().unwrap()[..] else {
                panic!("{v}")
            };
            assert_eq!(fin["surface"], "V-stab");
            let got = fin["sections"].as_array().unwrap();
            assert_eq!(got.len(), sections.len());
            for (got, &(line, camber, angle)) in got.iter().zip(&sections) {
                assert_eq!((&got["line"], &got["angle"]), (&json!(line), &json!(angle)));
                assert!((got["camber"].as_f64().unwrap() - camber).abs() < 1e-5);
            }
        }
        // And so it is: the side force and the yawing moment at no sideslip.
        let run = ["solve", "fin.avl", "--alpha=0", "--json"];
        let v: Value = serde_json::from_str(&volar(&dir, &run)).unwrap();
        let totals = &v["cases"][0]["totals"];
        for (name, least) in [("CY", 1e-3), ("Cn", 5e-4)] {
            let got = totals[name].as_f64().unwrap().abs();
            if sections.is_empty() {
                assert!(got < 1e-12, "{name} {got}");
            } else {
                assert!(got > least, "{name} {got}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
