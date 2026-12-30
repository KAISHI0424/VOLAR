//! T3755, T3759: `volar modes`, `locus`, `response` and `bode` say on stderr where a wake's vortex
//! cores reach another surface and move the neutral point.
//!
//! - vanilla: the numbers of `volar derivs --wake-cores` for the same case,
//!   also when it is trimmed for a lift, turned to another file's `CORE` line
//!   or solved with section polars;
//! - with `--json` each has the same as `moved_by_cores` (T3758);
//! - once, for the first case with a system; stdout stays byte for byte, and
//!   with `-q` nothing is said;
//! - nothing for plane, supra and bd, moved by less than 2 % of Cref, nor for
//!   b737, whose tail no core reaches.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::{runs_dir, test_id, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    let mut c = Command::cargo_bin("volar").unwrap();
    let out = c.current_dir(dir).args(args).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {said}");
    out
}

/// The lines about the cores that a command gives on stderr.
fn notes(out: &Output) -> Vec<String> {
    let said = String::from_utf8(out.stderr.clone()).unwrap();
    let own = said.lines().filter(|l| l.contains("vortex cores"));
    own.map(str::to_string).collect()
}

/// A folder with vanilla, whose run case has a mass, and its polars.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-cores-note-{tag}-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(runs_dir().join("vanilla.run")).unwrap();
    std::fs::write(dir.join("vanilla.run"), run.replace("\r\n", "\n")).unwrap();
    let csv = workspace_root().join("tests/data/polars/stall.csv");
    std::fs::copy(csv, dir.join("stall.csv")).unwrap();
    let rows = "Wing, 1, stall.csv\nWing, 2, stall.csv\n";
    std::fs::write(dir.join("w.polars"), rows).unwrap();
    dir
}

/// The note that `volar derivs --wake-cores --json` with `args` gives.
fn wanted(dir: &Path, command: &str, args: &[&str]) -> String {
    let args = [&["derivs", "vanilla.avl", "--wake-cores", "--json"], args].concat();
    let v: Value = serde_json::from_slice(&volar(dir, &args).stdout).unwrap();
    let case = &v["cases"][0];
    let of = |v: &Value, key: &str| v[key].as_f64().unwrap();
    let both = [case, &case["wake_cores"]];
    let [with, without] = both.map(|v| of(v, "neutral_point"));
    let shift = of(case, "static_margin") - of(&case["wake_cores"], "static_margin");
    assert!(shift < -0.02, "{case}");
    format!(
        "volar {command}: run case 1 of vanilla.run: H-stab inside the vortex cores of Wing's \
         wake: they move the neutral point {:.1} % of Cref forward (Xnp {with:.6}, without them \
         {without:.6}), and the short period with it; see volar derivs --wake-cores",
        -100.0 * shift
    )
}

/// The key `moved_by_cores` of `volar COMMAND vanilla.avl ... --json -q`.
fn in_json(dir: &Path, command: &[&str], args: &[&str]) -> Value {
    let args = [command, &["--json", "-q"], args].concat();
    let v: Value = serde_json::from_slice(&volar(dir, &args).stdout).unwrap();
    v["moved_by_cores"].clone()
}

/// The same out of `volar derivs --wake-cores --json`.
fn in_derivs(dir: &Path, args: &[&str]) -> Value {
    let args = [&["derivs", "vanilla.avl", "--wake-cores", "--json"], args].concat();
    let v: Value = serde_json::from_slice(&volar(dir, &args).stdout).unwrap();
    let (case, bare) = (&v["cases"][0], &v["cases"][0]["wake_cores"]);
    let [with, without] = [case, bare].map(|v| v["neutral_point"].as_f64().unwrap());
    // vanilla.avl's Cref.
    json!({
        "case": 1, "pairs": [{"upstream": "Wing", "downstream": "H-stab"}],
        "neutral_point": with, "without_cores": without, "shift": (with - without) / 0.9,
    })
}

/// The commands that the note is on: the first is `volar modes`.
const COMMANDS: [&[&str]; 4] = [
    &["modes", "vanilla.avl"],
    &["locus", "vanilla.avl", "--speed=20:40:3"],
    &["response", "vanilla.avl", "--gust=w", "--step=1"],
    &["bode", "vanilla.avl", "--gust=w"],
];

#[test]
fn the_numbers_are_those_of_derivs() {
    let dir = folder("same");
    let polars = ["--polars=w.polars"];
    let mut seen = Vec::new();
    for args in [&[][..], &polars, &["--trailing-legs"]] {
        let want = wanted(&dir, "modes", args);
        for command in COMMANDS {
            let out = volar(&dir, &[command, args].concat());
            let want = want.replace("volar modes", &format!("volar {}", command[0]));
            assert_eq!(notes(&out), [want], "{command:?} {args:?}");
            let same = in_json(&dir, command, args);
            assert_eq!(
                same,
                in_json(&dir, COMMANDS[0], args),
                "{command:?} {args:?}"
            );
        }
        let mut got = in_json(&dir, COMMANDS[0], args);
        let mut want_json = in_derivs(&dir, args);
        // The two commands trim on ways of their own.
        for key in ["neutral_point", "without_cores", "shift"] {
            let [a, b] = [&mut got, &mut want_json].map(|v| v[key].take().as_f64().unwrap());
            assert!((a - b).abs() <= 1e-12 * b.abs(), "{args:?} {key}: {a} {b}");
        }
        assert_eq!(got, want_json, "{args:?}");
        seen.push(want);
    }
    // Trimmed for a lift, which only `volar modes` can be asked for.
    let cl = ["--cl=0.3"];
    let out = volar(&dir, &["modes", "vanilla.avl", cl[0]]);
    let want = wanted(&dir, "modes", &cl);
    assert_eq!(notes(&out), std::slice::from_ref(&want));
    seen.push(want);
    seen.sort();
    seen.dedup();
    // The trailing legs, along x, add no moment here.
    assert_eq!(seen.len(), 3, "each state has its own numbers");

    // With a CORE line of its own; without cores there is nothing to say.
    let avl = std::fs::read_to_string(dir.join("vanilla.avl")).unwrap();
    let avl = avl.replace("\r\n", "\n");
    for (core, said) in [("0 1.5 1", true), ("0 0 1", false)] {
        let with = avl.replacen("\nSURFACE", &format!("\nCORE\n{core}\nSURFACE"), 1);
        assert_ne!(with, avl);
        std::fs::write(dir.join("vanilla.avl"), with).unwrap();
        let got = notes(&volar(&dir, &["modes", "vanilla.avl"]));
        match said {
            true => assert_eq!(got, [wanted(&dir, "modes", &[])]),
            false => assert!(got.is_empty(), "{got:?}"),
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn once_and_only_on_stderr() {
    let dir = folder("once");
    // A second case, and a first one that can't have a system.
    let run = std::fs::read_to_string(dir.join("vanilla.run")).unwrap();
    let second = run.replacen("Run case  1:", "Run case  2:", 1);
    let none = run.replacen("velocity  =   30.8633", "velocity  =   0.00000", 1);
    assert!(second != run && none != run);
    std::fs::write(dir.join("two.run"), format!("{run}{second}")).unwrap();
    std::fs::write(dir.join("none.run"), format!("{none}{second}")).unwrap();
    for (run, case) in [("two.run", 1), ("none.run", 2)] {
        let args = ["modes", "vanilla.avl", "--run", run, "--json"];
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(&dir).args(args).output().unwrap();
        let got = notes(&out);
        assert_eq!(got.len(), 1, "{run}: {got:?}");
        let start = format!("volar modes: run case {case} of {run}: H-stab inside");
        assert!(got[0].starts_with(&start), "{got:?}");
    }
    let table: &[&str] = &["modes", "vanilla.avl", "--table"];
    let json = COMMANDS.map(|c| [c, &["--json"]].concat());
    let json = json.iter().map(|c| &c[..]);
    for args in COMMANDS.into_iter().chain([table]).chain(json) {
        let said = volar(&dir, args);
        let quiet = volar(&dir, &[args, &["-q"]].concat());
        assert_eq!(notes(&said).len(), 1, "{args:?}");
        assert!(notes(&quiet).is_empty(), "{args:?}");
        assert!(!String::from_utf8_lossy(&said.stdout).contains("vortex cores"));
        // Only the JSON has the numbers.
        let key = String::from_utf8_lossy(&quiet.stdout).contains("\"moved_by_cores\"");
        assert_eq!(key, args.contains(&"--json"), "{args:?}");
        assert_eq!(said.stdout, quiet.stdout, "{args:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_small_shift_and_none_are_not_told() {
    for (name, reached) in [
        ("plane.avl", true),
        ("supra.avl", true),
        ("bd.avl", true),
        ("b737.avl", false),
    ] {
        let v = volar(
            &runs_dir(),
            &["derivs", name, "--case=1", "--wake-cores", "--json", "-q"],
        );
        let v: Value = serde_json::from_slice(&v.stdout).unwrap();
        let case = &v["cases"][0];
        let bare = case["wake_cores"]["static_margin"].as_f64();
        assert_eq!(bare.is_some(), reached, "{name}");
        if let Some(bare) = bare {
            let shift = (case["static_margin"].as_f64().unwrap() - bare).abs();
            assert!((0.004..0.02).contains(&shift), "{name}: {shift}");
        }
        for command in COMMANDS {
            let args = [&[command[0], name, "--case=1", "--json"], &command[2..]].concat();
            let out = volar(&runs_dir(), &args);
            assert!(notes(&out).is_empty(), "{args:?}");
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(v.get("moved_by_cores"), None, "{args:?}");
        }
    }
}
