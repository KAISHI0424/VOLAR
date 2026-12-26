//! T3199: the commands that print something of a run case take `volar
//! trim`'s targets, `--cl`, `--velocity`, `--cm-zero`, `--roll-zero` and
//! `--yaw-zero`.
//!
//! - With the lift and the zero moments, each prints what it prints for a
//!   `.run` file whose constraint lines say the same, byte for byte.
//! - `--velocity` reaches the angle of attack `volar trim` reaches.
//! - The lift works on AVL's default case, without a `.run` file; the
//!   others are refused there, as `volar trim` refuses them.
//! - Two options that set the same thing are refused by the command line.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{runs_dir, test_id};

/// Each command with the options that make it print all it has to say, and
/// the ones that make it print JSON.
const COMMANDS: [(&str, &[&str], &[&str]); 7] = [
    ("derivs", &[], &["--json"]),
    ("hinge", &[], &["--json"]),
    ("shear", &[], &["--json"]),
    ("loads", &[], &["--json"]),
    (
        "survey",
        &["--line=3,1,0.5:4,1,0.5:3"],
        &["--line=3,1,0.5:4,1,0.5:3", "--json"],
    ),
    ("pressures", &[], &["--json"]),
    (
        "grid",
        &["--vary=beta=0:2:2"],
        &["--vary=beta=0:2:2", "--json"],
    ),
];

const TARGETS: [&str; 4] = [
    "--cl=0.35",
    "--cm-zero=elevator",
    "--roll-zero=aileron",
    "--yaw-zero=rudder",
];

fn volar(dir: &Path, command: &str, options: &[&[&str]]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args([command, "model.avl", "--quiet"])
        .args(options.concat())
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn printed(dir: &Path, command: &str, options: &[&[&str]]) -> String {
    let out = volar(dir, command, options);
    let why = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{command} {options:?}: {why}");
    text(&out.stdout)
}

/// A folder with `sample`'s files as `model.*`, the constraints of its run
/// case 1 changed to `lines` (variable, constraint, value).
fn model(sample: &str, tag: &str, lines: &[(&str, &str, &str)]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-trim-targets-{}-{sample}-{tag}", test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
    }
    for ext in ["avl", "mass"] {
        std::fs::copy(
            runs_dir().join(format!("{sample}.{ext}")),
            d.join(format!("model.{ext}")),
        )
        .unwrap();
    }
    // Windows checks the sample folder out with CRLF line ends.
    let run = std::fs::read_to_string(runs_dir().join(format!("{sample}.run")))
        .unwrap()
        .replace("\r\n", "\n");
    let mut rows: Vec<String> = run.lines().map(str::to_string).collect();
    for (variable, constraint, value) in lines {
        let start = format!(" {variable} ");
        let row = rows
            .iter_mut()
            .find(|r| r.starts_with(&start) && r.contains("->"))
            .unwrap();
        *row = format!(" {variable:<12} ->  {constraint:<12}= {value:>9}");
    }
    std::fs::write(d.join("model.run"), rows.join("\n") + "\n").unwrap();
    d
}

/// The elevator held still, so that `--cm-zero` has something to change.
const HELD: [(&str, &str, &str); 1] = [("elevator", "elevator", "1.5")];

fn targets_are_the_run_files_lines(sample: &str) {
    let plain = model(sample, "plain", &HELD);
    let edited = model(
        sample,
        "edited",
        &[
            ("alpha", "CL", "0.35"),
            ("elevator", "Cm pitchmom", "0.0"),
            ("aileron", "Cl roll mom", "0.0"),
            ("rudder", "Cn yaw  mom", "0.0"),
        ],
    );
    for (command, listing, json) in COMMANDS {
        for options in [listing, json] {
            let want = printed(&edited, command, &[options]);
            assert_eq!(
                printed(&plain, command, &[options, &TARGETS]),
                want,
                "{command}"
            );
            assert_ne!(printed(&plain, command, &[options]), want, "{command}");
        }
    }
    for d in [plain, edited] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn targets_are_the_run_files_lines_on_plane() {
    targets_are_the_run_files_lines("plane");
}

#[test]
fn targets_are_the_run_files_lines_on_b737() {
    targets_are_the_run_files_lines("b737");
}

/// `alpha` in degrees of `volar COMMAND --json` at `options`.
fn alpha(dir: &Path, command: &str, options: &[&[&str]]) -> f64 {
    let v: Value = serde_json::from_str(&printed(dir, command, options)).unwrap();
    let degrees = |v: &Value| v.as_f64();
    let found = match command {
        "trim" => degrees(&v["cases"][0]["state"]["alpha"]),
        "shear" => degrees(&v["cases"][0]["alpha"]),
        "survey" => degrees(&v["alpha"]).or_else(|| degrees(&v["state"]["alpha"])),
        c => panic!("{c}"),
    };
    found.unwrap_or_else(|| panic!("{command}: no alpha in {v}"))
}

#[test]
fn a_velocity_reaches_the_trims_state() {
    let d = model("plane", "velocity", &HELD);
    let mut before = f64::INFINITY;
    for v in ["55", "70", "90"] {
        let speed = [format!("--velocity={v}")];
        let speed = [speed[0].as_str()];
        let want = alpha(&d, "trim", &[&["--json"], &speed]);
        assert!(want < before, "{v}: {want}");
        before = want;
        for (command, _, json) in COMMANDS {
            if ["shear", "survey"].contains(&command) {
                let got = alpha(&d, command, &[json, &speed]);
                let near = 4.0 * f64::EPSILON * want.abs();
                assert!((got - want).abs() <= near, "{command}: {got} {want}");
            }
            assert_ne!(
                printed(&d, command, &[json, &speed]),
                printed(&d, command, &[json]),
                "{command}"
            );
        }
    }
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn without_a_run_file_a_lift_is_all_there_is() {
    let d = model("plane", "alone", &[]);
    std::fs::remove_file(d.join("model.run")).unwrap();
    let want = alpha(&d, "trim", &[&["--json", "--cl=0.4"]]);
    for (command, _, json) in COMMANDS {
        let at = printed(&d, command, &[json, &["--cl=0.4"]]);
        assert_ne!(at, printed(&d, command, &[json]), "{command}");
        if ["shear", "survey"].contains(&command) {
            let got = alpha(&d, command, &[json, &["--cl=0.4"]]);
            assert!((got - want).abs() <= 4.0 * f64::EPSILON * want, "{command}");
        }
        for option in ["--velocity=60", "--cm-zero=elevator"] {
            let (said, trims) = (
                volar(&d, command, &[json, &[option]]),
                volar(&d, "trim", &[&[option]]),
            );
            assert_eq!(said.status.code(), Some(1), "{command} {option}");
            assert_eq!(
                text(&said.stderr),
                text(&trims.stderr).replacen("volar trim:", &format!("volar {command}:"), 1)
            );
            assert!(text(&said.stderr).contains("has none (model.run can't be read)"));
        }
    }
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn an_unknown_control_and_a_lift_out_of_reach_are_refused() {
    let d = model("plane", "refused", &HELD);
    for (command, _, json) in COMMANDS {
        for option in ["--yaw-zero=ruder", "--cl=500"] {
            let said = volar(&d, command, &[json, &[option]]);
            assert_eq!(said.status.code(), Some(1), "{command} {option}");
            let all = text(&said.stderr) + &text(&said.stdout);
            let word = if option == "--cl=500" {
                "Cannot trim.  Alpha too large."
            } else {
                "did you mean `rudder`?"
            };
            assert!(all.contains(word), "{command}: {all}");
        }
    }
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn options_that_set_the_same_thing_are_refused() {
    let d = model("plane", "conflicts", &[]);
    for (command, _, json) in COMMANDS {
        let mut pairs = vec![["--cl=0.3", "--velocity=60"]];
        if command != "grid" {
            pairs.extend([["--cl=0.3", "--alpha=1"], ["--velocity=60", "--alpha=1"]]);
        }
        if command == "derivs" {
            pairs.extend([
                ["--velocity=60", "--roll-rate=0.1"],
                ["--velocity=60", "--pitch-rate=0.1"],
                ["--velocity=60", "--yaw-rate=0.1"],
            ]);
        }
        if ["derivs", "survey"].contains(&command) {
            for target in TARGETS.iter().chain(&["--velocity=60"]) {
                pairs.push(["--state-from=t.json", target]);
            }
        }
        for pair in pairs {
            let said = volar(&d, command, &[json, &pair]);
            assert_eq!(said.status.code(), Some(2), "{command} {pair:?}");
            let why = text(&said.stderr);
            assert!(why.contains("cannot be used with"), "{command}: {why}");
        }
    }
    std::fs::remove_dir_all(d).unwrap();
}
