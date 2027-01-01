//! T3199: the commands that print something of a run case take `volar
//! trim`'s targets, `--cl`, `--velocity`, `--cm-zero`, `--roll-zero` and
//! `--yaw-zero` (`--load-factor`: load_factor.rs).
//!
//! - With the lift and the zero moments, each prints what it prints for a
//!   `.run` file whose constraint lines say the same, byte for byte.
//! - So does `--cg` (T3313), for a `.run` file with that `X_cg`; without a
//!   `.run` file, for an `.avl` file with that `Xref`.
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

/// Run case 1 of `d`'s run file with its center of gravity at `x`.
fn put_weight(d: &Path, x: &str) {
    let run = std::fs::read_to_string(d.join("model.run")).unwrap();
    let (before, rest) = run.split_once(" X_cg ").unwrap();
    let after = rest.split_once('\n').unwrap().1;
    let moved = format!("{before} X_cg      =   {x}     Lunit\n{after}");
    std::fs::write(d.join("model.run"), moved).unwrap();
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

/// `--cg` of the commands `of`, for a place ahead of the sample's own and one
/// behind its neutral point or close to it.
fn a_place_is_the_run_files(sample: &str, of: &[&str], places: [&str; 2]) {
    let plain = model(sample, "cg", &HELD);
    let edited = model(sample, "cg-edited", &HELD);
    let trim = ["--cm-zero=elevator"];
    for x in places {
        put_weight(&edited, x);
        let cg = [format!("--cg={x}")];
        let cg = [cg[0].as_str()];
        for (command, listing, json) in
            COMMANDS
                .into_iter()
                .chain([("trim", &[][..], &["--json"][..])])
        {
            if !of.contains(&command) {
                continue;
            }
            for options in [listing, json] {
                let want = printed(&edited, command, &[options, &trim]);
                let got = printed(&plain, command, &[options, &trim, &cg]);
                assert_eq!(got, want, "{command} {x}");
                let own = printed(&plain, command, &[options, &trim]);
                assert_ne!(own, want, "{command} {x}");
            }
        }
    }
    for d in [plain, edited] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn a_place_of_the_weight_is_the_run_files_on_plane() {
    let mut all = COMMANDS.map(|(c, ..)| c).to_vec();
    all.push("trim");
    a_place_is_the_run_files("plane", &all, ["-0.2", "0.35"]);
}

#[test]
fn a_place_of_the_weight_is_the_run_files_on_b737() {
    a_place_is_the_run_files("b737", &["derivs", "trim"], ["62.5", "69"]);
}

#[test]
fn without_a_run_file_the_place_is_the_xref() {
    let (own, moved) = (model("b737", "xref", &[]), model("b737", "xref-moved", &[]));
    for d in [&own, &moved] {
        std::fs::remove_file(d.join("model.run")).unwrap();
    }
    let avl = std::fs::read_to_string(moved.join("model.avl")).unwrap();
    let line = avl.lines().find(|l| l.starts_with("60.0 ")).unwrap();
    let there = line.replacen("60.0", "63.0", 1);
    std::fs::write(moved.join("model.avl"), avl.replacen(line, &there, 1)).unwrap();
    for lift in [&["--alpha=2"][..], &["--cl=0.4"]] {
        for (command, _, json) in COMMANDS {
            if !["derivs", "loads"].contains(&command) {
                continue;
            }
            let want = printed(&moved, command, &[json, lift]);
            let got = printed(&own, command, &[json, lift, &["--cg=63"]]);
            assert_eq!(got, want, "{command}");
            // The loads don't change with it, unless something is trimmed.
            let changed = printed(&own, command, &[json, lift]) != want;
            assert_eq!(changed, command == "derivs");
        }
    }
    for d in [own, moved] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn a_place_that_is_no_number_is_refused() {
    let d = model("plane", "cg-refused", &[]);
    for (command, _, json) in COMMANDS {
        for x in ["--cg=NaN", "--cg=inf", "--cg=aft"] {
            let said = volar(&d, command, &[json, &[x]]);
            assert_eq!(said.status.code(), Some(2), "{command} {x}");
            assert!(text(&said.stderr).contains("--cg <X>"), "{command} {x}");
        }
    }
    std::fs::remove_dir_all(d).unwrap();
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
        let mut pairs = vec![
            ["--cl=0.3", "--velocity=60"],
            ["--cl=0.3", "--load-factor=2"],
        ];
        if command != "grid" {
            for target in ["--cl=0.3", "--velocity=60", "--load-factor=2"] {
                pairs.push([target, "--alpha=1"]);
            }
        }
        if command == "derivs" {
            pairs.extend([
                ["--velocity=60", "--roll-rate=0.1"],
                ["--velocity=60", "--pitch-rate=0.1"],
                ["--velocity=60", "--yaw-rate=0.1"],
                ["--load-factor=2", "--roll-rate=0.1"],
                ["--load-factor=2", "--pitch-rate=0.1"],
                ["--load-factor=2", "--yaw-rate=0.1"],
            ]);
        }
        if ["derivs", "survey"].contains(&command) {
            for target in TARGETS.iter().chain(&["--velocity=60", "--load-factor=2"]) {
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
