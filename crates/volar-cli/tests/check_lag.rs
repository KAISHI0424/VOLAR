//! T2761: `volar check` notes a model whose surfaces all share one
//! `COMPONENT` though one lies behind another: the rate terms find no wake
//! lag in it.
//!
//! - b737's exact line and JSON key, and the four samples that have one.
//! - The option it names is one `volar modes --rate-terms` takes, and it
//!   changes the modes; without it the rate terms change nothing.
//! - No note for models of several components, for a wing alone, for
//!   surfaces side by side, nor for a surface that starts beside the end of
//!   the one ahead.
//! - The widest surface ahead is named, a canard ahead of its wing too, and
//!   a name `--lag-pairs` can't hold is given in words instead.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The note's text after `FILE: note: `, if `file` has one.
fn note(dir: &Path, file: &str) -> Option<String> {
    let out = volar(dir, &["check", file]);
    let head = format!("{file}: note: all ");
    let lines: Vec<&str> = out.lines().filter(|l| l.starts_with(&head)).collect();
    assert!(lines.len() <= 1, "{out}");
    lines.first().map(|l| {
        let i = head.len() - "all ".len();
        l[i..].to_string()
    })
}

/// A model of flat surfaces: name, `COMPONENT`, x of the leading edge,
/// chord, y of the left and right tips.
fn model(tag: &str, surfaces: &[(&str, i32, f64, f64, [f64; 2])]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-check-lag-{}-{tag}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = String::from("Model\n0.0\n0 0 0.0\n10. 1. 10.\n0. 0. 0.\n0.\n");
    for (name, component, x, chord, y) in surfaces {
        text += &format!("SURFACE\n{name}\n4 1. 6 1.\nCOMPONENT\n{component}\n");
        for y in y {
            text += &format!("SECTION\n{x} {y} 0. {chord} 0.\n");
        }
    }
    std::fs::write(dir.join("m.avl"), text).unwrap();
    dir
}

#[test]
fn b737_is_told_which_pairs_to_name() {
    let dir = runs_dir();
    let want = "all 11 surfaces share COMPONENT 1, so --rate-terms finds no wake lag between \
                them; add --lag-pairs Wing:Stab,Wing:Fin";
    assert_eq!(note(&dir, "b737.avl").as_deref(), Some(want));
    let out = volar(&dir, &["check", "b737.avl"]);
    let lines: Vec<&str> = out.lines().collect();
    let at = lines.iter().position(|l| l.ends_with(want)).unwrap();
    assert!(lines[at - 1].contains(": loaded, "), "{out}");
    assert_eq!(lines[at + 1], volar_cli::check::NOTES_LINE);
    assert!(lines[at + 2].starts_with("b737.mass: "), "{out}");
    let v: Value = serde_json::from_str(&volar(&dir, &["check", "--json", "b737.avl"])).unwrap();
    assert_eq!(
        v["no_wake_lag"],
        json!({"component": 1, "surfaces": 11, "lag_pairs": [["Wing", "Stab"], ["Wing", "Fin"]]})
    );
    // What it says holds: the rate terms change nothing, the pairs do.
    let modes = |more: &[&str]| {
        let mut a = vec!["modes", "b737.avl", "-q"];
        a.extend_from_slice(more);
        volar(&dir, &a)
    };
    let plain = modes(&[]);
    assert_eq!(modes(&["--rate-terms"]), plain);
    let pairs = want.split("--lag-pairs ").nth(1).unwrap();
    assert_ne!(modes(&["--rate-terms", "--lag-pairs", pairs]), plain);
}

#[test]
fn the_samples_with_a_note() {
    let dir = runs_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".avl"))
        .collect();
    names.sort();
    let mut found = Vec::new();
    for n in &names {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["check", "--json", n])
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        if let Some(l) = v.get("no_wake_lag") {
            assert_eq!(out.status.code(), Some(0), "{n}");
            assert!(note(&dir, n).is_some(), "{n}");
            found.push((n.as_str(), l["lag_pairs"][0].clone()));
        }
    }
    assert!(names.len() > 40, "{}", names.len());
    assert_eq!(
        found,
        [
            ("b737.avl", json!(["Wing", "Stab"])),
            ("d81.avl", json!(["Wing", "Stab"])),
            ("ellip2.avl", json!(["WING 1a", "Rear WING"])),
            ("hers-gp10.avl", json!(["GND Plane1 z=-0.25", "Wing"])),
        ]
    );
    for n in ["plane.avl", "bd.avl", "hershey.avl"] {
        assert_eq!(note(&dir, n), None, "{n}");
    }
}

#[test]
fn which_surfaces_make_a_pair() {
    let wing = ("Wing", 1, 0.0, 1.0, [-5.0, 5.0]);
    let tail = ("Tail", 1, 4.0, 1.0, [-1.0, 1.0]);
    let pod = ("Pod", 1, 0.0, 2.0, [0.5, 1.0]);
    let canard = ("Fore plane", 1, -3.0, 0.5, [-1.0, 1.0]);
    let advice = |tag: &str, s: &[(&str, i32, f64, f64, [f64; 2])]| {
        note(&model(tag, s), "m.avl").map(|t| t.split_once("; ").unwrap().1.to_string())
    };
    let some = |t: &str| Some(format!("add --lag-pairs {t}"));
    assert_eq!(advice("tail", &[wing, tail]), some("Wing:Tail"));
    // File order doesn't matter, and the widest surface ahead is named.
    assert_eq!(advice("order", &[tail, pod, wing]), some("Wing:Tail"));
    assert_eq!(
        advice("canard", &[canard, wing]),
        some("\"Fore plane:Wing\"")
    );
    assert_eq!(
        advice("three", &[canard, wing, tail]),
        some("\"Fore plane:Wing,Wing:Tail\"")
    );
    // One COMPONENT of its own is enough for a lag.
    let own = ("Tail", 2, 4.0, 1.0, [-1.0, 1.0]);
    assert_eq!(advice("own", &[wing, own]), None);
    assert_eq!(advice("alone", &[wing]), None);
    // Side by side, and an outer panel that starts behind but further out.
    assert_eq!(advice("beside", &[wing, pod]), None);
    let outer = ("Outer", 1, 4.0, 1.0, [5.0, 9.0]);
    assert_eq!(advice("outer", &[wing, outer]), None);
    // A surface that starts before the one ahead ends is not behind it.
    let close = ("Tail", 1, 0.9, 1.0, [-1.0, 1.0]);
    assert_eq!(advice("close", &[wing, close]), None);
    let split = ("Tail:left", 1, 4.0, 1.0, [-1.0, 1.0]);
    assert_eq!(
        advice("words", &[wing, split]).as_deref(),
        Some(
            "give the surfaces behind others a COMPONENT of their own (\"Tail:left\" behind \"Wing\")"
        )
    );
    // Two surfaces of one name are one pair.
    let twin = ("Tail", 1, 7.0, 1.0, [-1.0, 1.0]);
    assert_eq!(advice("twin", &[wing, tail, twin]), some("Wing:Tail"));
}

/// T2766: the JSON of a sweep file's check, dry run and rerun hold what the
/// text notes about its rate terms, and only when it notes it.
#[test]
fn sweep_json_holds_the_note() {
    let dir = std::env::temp_dir().join(format!(
        "volar-check-lag-{}-sweep",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sweep = |model: &str, output: &str| {
        let model = runs_dir().join(model).display().to_string();
        let text = format!(
            "[sweep]\nmodel = '{model}'\n[[parameter]]\npath = \"alpha\"\nvalues = [1]\n[output]\n\
             columns = [\"short_period.zeta\"]\n{output}\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
    };
    sweep("b737.avl", "rate_terms = true");
    let want = json!({
        "component": 1,
        "surfaces": 11,
        "lag_pairs": [["Wing", "Stab"], ["Wing", "Fin"]],
        "message": "all 11 surfaces of the model share COMPONENT 1, so rate_terms finds no wake lag \
                    between them; add lag_pairs = [\"Wing:Stab\", \"Wing:Fin\"]",
    });
    let read = |args: &[&str]| -> Value { serde_json::from_str(&volar(&dir, args)).unwrap() };
    let check = ["check", "s.toml", "--json"];
    let dry = ["sweep", "s.toml", "--dry-run", "--json"];
    assert_eq!(read(&check)["no_wake_lag"], want);
    assert_eq!(read(&dry)["no_wake_lag"], want);
    // The text's own words.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["check", "s.toml"])
        .output()
        .unwrap();
    let note = format!("volar check: note: {}\n", want["message"].as_str().unwrap());
    assert!(String::from_utf8(out.stderr).unwrap().contains(&note));
    let csv = volar(&dir, &["sweep", "s.toml", "-q"]);
    std::fs::write(dir.join("old.csv"), csv).unwrap();
    let rerun = [
        "sweep",
        "s.toml",
        "--rerun-failed",
        "old.csv",
        "--json",
        "-o",
        "new.csv",
        "--force",
    ];
    assert_eq!(read(&rerun)["no_wake_lag"], want);
    for (model, output) in [
        ("b737.avl", "rate_terms = true\nlag_pairs = [\"Wing:Stab\"]"),
        ("b737.avl", "rate_terms = false"),
        ("b737.avl", ""),
        ("plane.avl", "rate_terms = true"),
    ] {
        sweep(model, output);
        assert_eq!(read(&check).get("no_wake_lag"), None, "{model} {output}");
        assert_eq!(read(&dry).get("no_wake_lag"), None, "{model} {output}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
