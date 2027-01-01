//! T3943: `volar derivs --per-g`: what one g more in a pull-up asks of each
//! control is the slope of `volar trim --load-factor`'s own deflections and
//! angles, and at the maneuver point nearly nothing is asked.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use volar_testdata::{runs_dir, workspace_root};

fn run(dir: &Path, args: &[&str]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_volar"));
    c.current_dir(dir).args(args).output().unwrap()
}

/// The one case that `args` with `--json -q` gives of `model` in AVL's runs.
fn case(command: &str, model: &str, args: &[&str]) -> Value {
    let all = [&[command, model, "--json", "-q"], args].concat();
    let out = run(&runs_dir(), &all);
    assert!(out.status.success(), "{all:?}: {out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    v["cases"][0].clone()
}

fn named<'a>(list: &'a Value, name: &str) -> &'a Value {
    let mut rows = list.as_array().unwrap().iter();
    rows.find(|c| c["name"] == name).unwrap()
}

/// The models with the place of the center of gravity, whether the run case has
/// to be told to trim the elevator, and how much of a g's deflection is left at
/// the maneuver point.
const MODELS: [(&str, &str, bool, f64); 7] = [
    ("b737.avl", "62", false, 1e-3),
    ("b737.avl", "66", false, 1e-3),
    ("b737.avl", "70", false, 1e-3),
    ("vanilla.avl", "0.5", false, 0.04),
    ("plane.avl", "0.02463", true, 1e-3),
    ("supra.avl", "3", true, 0.01),
    ("bd.avl", "3.4", true, 0.01),
];

#[test]
fn a_g_more_is_the_slope_of_the_trims() {
    for (model, x, told, left) in MODELS {
        let what = format!("{model} at {x}");
        let mut at = vec!["--cg", x];
        if told {
            at.extend(["--cm-zero", "elevator"]);
        }
        let trim = |n: f64| {
            let load = format!("{n}");
            let c = case(
                "trim",
                model,
                &[&at[..], &["--load-factor", &load]].concat(),
            );
            let of = |v: &Value| v.as_f64().unwrap();
            let elevator = named(&c["controls"], "elevator");
            [of(&elevator["deflection"]), of(&c["state"]["alpha"])]
        };
        let h = 0.002;
        let (up, down) = (trim(1.0 + h), trim(1.0 - h));
        let own = [&at[..], &["--load-factor=1", "--per-g"]].concat();
        let found = case("derivs", model, &own)["per_g"].clone();
        let turn = named(&found["controls"], "elevator");
        for (k, key) in ["deflection", "alpha"].into_iter().enumerate() {
            let want = (up[k] - down[k]) / (2.0 * h);
            let got = turn[key].as_f64().unwrap();
            assert!(
                (got / want - 1.0).abs() < 2e-6,
                "{what}: {key} {got} {want}"
            );
        }

        // The same state with the weight at the maneuver point.
        let state = case("trim", model, &[&at[..], &["--load-factor=1"]].concat());
        let mut held = vec![
            format!("--cg={}", found["maneuver_point"]),
            format!("--alpha={}", state["state"]["alpha"]),
        ];
        for c in state["controls"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            held.push(format!("--control={name}={}", c["deflection"]));
        }
        let held: Vec<&str> = held.iter().map(String::as_str).collect();
        let there = case("derivs", model, &[&held[..], &["--per-g"]].concat());
        let rest = named(&there["per_g"]["controls"], "elevator")["deflection"].as_f64();
        let whole = turn["deflection"].as_f64().unwrap();
        assert!(
            rest.unwrap().abs() < left * whole.abs(),
            "{what}: {rest:?} of {whole}"
        );
    }
}

/// The two numbers of the pull-up itself are the run case's weight and speed in
/// the mass file's units, and the margin is the point's distance over `Cref`;
/// level flight's own lift coefficient carries one g.
#[test]
fn the_pull_up_is_the_run_cases() {
    let c = case("derivs", "b737.avl", &["--per-g"]);
    let of = |key: &str| c["per_g"][key].as_f64().unwrap();
    let area = 1260.0 * 0.3048 * 0.3048;
    let cl = 2.0 * 77146.0 * 9.81 / (0.38 * 250.0 * 250.0 * area);
    assert!((of("CL") / cl - 1.0).abs() < 1e-12, "{} {cl}", of("CL"));
    assert!((cl - 0.544438).abs() < 1e-5, "{cl}");
    let rate = 9.81 * 11.0 * 0.3048 / (2.0 * 250.0 * 250.0);
    assert!((of("pitch_rate") / rate - 1.0).abs() < 1e-12);
    let margin = (of("maneuver_point") - 65.2686) / 11.0;
    assert!((of("maneuver_margin") - margin).abs() < 1e-12);
    // Behind the neutral point, by what the pitch damping gives.
    let neutral = c["neutral_point"].as_f64().unwrap();
    assert!(of("maneuver_point") > neutral);
    // The mixed axes have the same pitching moment.
    let mixed = case("derivs", "b737.avl", &["--per-g", "--mixed"]);
    assert_eq!(mixed["per_g"], c["per_g"]);
    // A faster flight: less of both.
    let fast = case("derivs", "b737.avl", &["--per-g", "--velocity=500"]);
    let quarter = fast["per_g"]["CL"].as_f64().unwrap();
    assert!((4.0 * quarter / cl - 1.0).abs() < 1e-12);
}

/// bd in a banked turn: the rudder's pitching moment is so small there that one g
/// more would take some hundred thousand degrees of it, and it gets none.
#[test]
fn a_control_with_next_to_no_pitching_moment_has_none() {
    let c = case("derivs", "bd.avl", &["--per-g", "--case=2"]);
    let power = named(&c["controls"], "rudder")["Cm"].as_f64().unwrap();
    assert!(power != 0.0 && power.abs() < 1e-4, "{power}");
    let turns = &c["per_g"]["controls"];
    assert!(named(turns, "rudder")["deflection"].is_null());
    let elevator = named(turns, "elevator")["deflection"].as_f64().unwrap();
    assert!((-25.0..-15.0).contains(&elevator), "{elevator}");
}

/// The text has the JSON's numbers, but for a control that turns no moment.
#[test]
fn the_text_has_the_same_numbers() {
    let out = run(&runs_dir(), &["derivs", "b737.avl", "--per-g", "-q"]);
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let v = case("derivs", "b737.avl", &["--per-g"])["per_g"].clone();
    let f = |x: &Value| x.as_f64().unwrap();
    let mut want = format!(
        " One g more in a pull-up from run case 1: CL {:.6} and qc/2V {:.7} more, by the\n \
         derivatives of this state (VOLAR's own)\n\n  one control degrees per g   alpha per g\n",
        f(&v["CL"]),
        f(&v["pitch_rate"])
    );
    let mut idle = Vec::new();
    for c in v["controls"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        if c["deflection"].is_null() {
            assert!(c["alpha"].is_null());
            idle.push(name);
            continue;
        }
        let (turn, alpha) = (f(&c["deflection"]), f(&c["alpha"]));
        want += &format!("  {name:<11}{turn:>14.4}{alpha:>14.4}\n");
    }
    assert_eq!(idle, ["aileron", "rudder"]);
    want += &format!(
        "\n  Maneuver point {:.6}, {:.2} % of Cref behind the center of gravity: there a pull-up\n  \
         needs no deflection\n",
        f(&v["maneuver_point"]),
        100.0 * f(&v["maneuver_margin"])
    );
    assert!(text.ends_with(&want), "{text}\n{want}");
    // Without the option nothing of it, and the rest stays.
    let plain = run(&runs_dir(), &["derivs", "b737.avl", "-q"]);
    let plain = String::from_utf8(plain.stdout).unwrap();
    assert!(text.starts_with(&plain) && !plain.contains("g more"));
    assert!(case("derivs", "b737.avl", &[]).get("per_g").is_none());
    // A center behind the point.
    let out = run(&runs_dir(), &["derivs", "b737.avl", "--per-g", "--cg=70"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains(" % of Cref ahead of the center of gravity: "));
}

/// Why there is none: no speed, no run file, `--body`; and a wing whose one
/// control rolls it alone.
#[test]
fn what_it_needs() {
    let stops = |dir: &Path, args: &[&str]| {
        let out = run(dir, args);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let runs = runs_dir();
    assert!(
        stops(&runs, &["derivs", "test.avl", "--per-g", "-q"]).ends_with(
            "volar derivs: --per-g: run case 1 of test.run has no velocity above zero; give one \
             with --velocity\n"
        )
    );
    let fast = case("derivs", "test.avl", &["--per-g", "--velocity=40"]);
    assert!(fast["per_g"]["maneuver_point"].is_f64());
    let none = stops(&runs, &["derivs", "allegro.avl", "--per-g", "-q"]);
    assert!(
        none.ends_with(
            "--per-g takes the speed and the weight of a run case of a .run file, and allegro.avl \
             has none (allegro.run can't be read)\n"
        ),
        "{none}"
    );
    let body = stops(&runs, &["derivs", "b737.avl", "--per-g", "--body"]);
    assert!(body.contains("cannot be used with"), "{body}");

    let dir: PathBuf = workspace_root().join("tests/data/dropped-wing");
    let out = run(
        &dir,
        &["derivs", "wing.avl", "--per-g", "--velocity=30", "-q"],
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("\n\n  No control turns the airplane in pitch.\n\n  Maneuver point "),
        "{text} {:?}",
        String::from_utf8(out.stderr)
    );
}
