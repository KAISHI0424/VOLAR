//! T2734: `volar stall --karman-tsien`.
//!
//! `test.avl` with tests/data/polars' stall polar, measured at Mach 0: the
//! table is `stall_sweep`'s on the sections `strip_sections` takes to the
//! case's Mach number, bit for bit; the strips past Korn's critical Mach
//! number are named at the largest lift.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_aero::compress::{KAPPA_CONVENTIONAL, strip_critical_machs, strip_thickness_ratios};
use volar_aero::decamber::{DecamberOptions, StallPoint, StallSweep, lattice_slope, stall_sweep};
use volar_aero::polar::strip_weights;
use volar_aero::strip_sections::strip_sections;
use volar_aero::{OperatingPoint, Prepared};
use volar_cli::critical::{critical_bands, critical_notes};
use volar_cli::strip_polars::{base_state, read_polars_with_flaps, session};
use volar_geom::mesh::Mesh;
use volar_testdata::{runs_dir, workspace_root};

const ARGS: [&str; 5] = [
    "stall",
    "test.avl",
    "--polars=stall.polars",
    "--alpha=0:18:10",
    "--control=elevator=0",
];

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-stall-karman-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["test.avl", "test.run", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    for f in ["stall.polars", "stall.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            d.join(f),
        )
        .unwrap();
    }
    d
}

fn volar(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(ARGS)
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// The library's sweep at `mach`, with or without the rule.
fn library(d: &Path, mach: f64, rule: bool) -> (Mesh, StallSweep) {
    let case = volar_io::case::load(&d.join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, d, false).unwrap();
    let side = d.join("stall.polars");
    let mut polars = read_polars_with_flaps(&side, &case.avl, &case.avl_path).unwrap();
    polars.span.karman_tsien = rule;
    let name = "test.run";
    let reynolds = session(&case, &mesh, 1, name, Some(&polars)).unwrap();
    let reynolds = reynolds.conditions.reynolds;
    let deldes = vec![0.0; mesh.n_designs];
    let (point, _) = base_state(&case, &mesh, 1, name, &deldes).unwrap();
    let point = OperatingPoint {
        mach,
        delcon: vec![0.0; point.delcon.len()],
        ..point
    };
    let weights = strip_weights(&case.avl).unwrap();
    let slopes: Vec<f64> = (0..mesh.strips.len())
        .map(|j| lattice_slope(&mesh, j))
        .collect();
    let sections = strip_sections(&polars.span, &weights, &reynolds, mach, &slopes).unwrap();
    let xyz = point.xyz_ref;
    let prep = Prepared::new(&case.avl, &mesh, mach, xyz, xyz).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let alphas: Vec<f64> = (0..10).map(|k| (2.0 * f64::from(k)).to_radians()).collect();
    let opts = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let sections = sections.sections;
    let sweep = stall_sweep(&prep, &mesh, &camber, &point, &alphas, &sections, opts);
    (mesh, sweep)
}

/// The sweep's lift at each angle, and the largest.
fn lifts(d: &Path, (mesh, sweep): &(Mesh, StallSweep)) -> (Vec<Value>, Value) {
    let file = volar_io::case::load(&d.join("test.avl")).unwrap().avl;
    let lift = |p: &StallPoint| {
        let strips = &p.solution.as_ref().unwrap().cl;
        volar_cli::decambered::airplane_lift((&file, mesh), strips)
    };
    let points = sweep.points.iter().map(|p| json!(lift(p))).collect();
    let top = |a: &&StallPoint, b: &&StallPoint| lift(a).total_cmp(&lift(b));
    let top = sweep.points.iter().max_by(top).unwrap();
    let largest = json!({"CL": lift(top), "alpha": top.alpha.to_degrees()});
    (points, largest)
}

#[test]
fn the_rule_is_on_every_state() {
    let d = scratch("states");
    let run = |args: &[&str]| -> Value {
        let (code, out, err) = volar(&d, &[args, &["--json"]].concat());
        assert_eq!(code, Some(0), "{args:?}: {err}");
        serde_json::from_str(&out).unwrap()
    };
    let mut largest = Vec::new();
    for (rule, options) in [
        (true, &["--mach=0.5", "--karman-tsien"][..]),
        (false, &["--mach=0.5"]),
    ] {
        let v = run(options);
        let (points, clmax) = lifts(&d, &library(&d, 0.5, rule));
        let got: Vec<Value> = v["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["CL"].clone())
            .collect();
        assert_eq!(got, points, "rule {rule}");
        assert_eq!(v["CLmax"], clmax, "rule {rule}");
        assert_eq!(v["Mach"], json!(0.5));
        for key in [
            "karman_tsien",
            "critical_mach_strips",
            "near_critical_strips",
        ] {
            assert_eq!(v.get(key).is_some(), rule, "{key}");
        }
        largest.push(v["CLmax"]["CL"].as_f64().unwrap());
    }
    // The rule raises every positive section lift.
    assert!(largest[0] > largest[1] + 0.03, "{largest:?}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// At Mach 0 the rule changes no number and nothing is near critical: the
/// CSV and stderr are the same bytes.
#[test]
fn nothing_changes_at_mach_zero() {
    let d = scratch("zero");
    let plain = volar(&d, &["--mach=0"]);
    assert_eq!(plain.0, Some(0));
    assert_eq!(volar(&d, &["--mach=0", "--karman-tsien"]), plain);
    std::fs::remove_dir_all(&d).unwrap();
}

/// The strips past Korn's critical Mach number and those near it, at the
/// state of the largest lift and by the strips' decambered lift there.
#[test]
fn the_critical_strips_at_the_largest_lift() {
    let d = scratch("critical");
    let case = volar_io::case::load(&d.join("test.avl")).unwrap();
    let t = strip_thickness_ratios(&case.avl, &d).unwrap();
    for (mach, kappa) in [(0.4, None), (0.5, None), (0.6, None), (0.6, Some(0.95))] {
        let at = format!("Mach {mach}, kappa {kappa:?}");
        let swept = library(&d, mach, true);
        let most = lifts(&d, &swept).1;
        let (mesh, sweep) = swept;
        let at_most = |p: &&StallPoint| json!(p.alpha.to_degrees()) == most["alpha"];
        let top = sweep.points.iter().find(at_most).unwrap();
        let strips = &top.solution.as_ref().unwrap().cl;
        let factor = kappa.unwrap_or(KAPPA_CONVENTIONAL);
        let machs = strip_critical_machs(&mesh, strips, &t, factor);
        let (past, near) = critical_bands(&machs, mach);
        // A supercritical section's factor puts the drag rise later.
        assert_eq!(past.is_empty(), mach < 0.6 || kappa.is_some(), "{at}");
        assert_eq!(near.is_empty(), mach < 0.5, "{at}");

        let mut args = vec![format!("--mach={mach}"), "--karman-tsien".into()];
        args.extend(kappa.map(|k| format!("--kappa={k}")));
        let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (code, _, err) = volar(&d, &args);
        assert_eq!(code, Some(0), "{at}: {err}");
        let got: Vec<&str> = err.lines().filter(|l| l.contains("Korn")).collect();
        let notes = critical_notes(&machs, mach);
        let head = "volar stall: warning: at the largest CL, ";
        let want: Vec<String> = notes.iter().map(|n| format!("{head}{n}")).collect();
        assert_eq!(got, want, "{at}");
        args.push("--json");
        let v: Value = serde_json::from_str(&volar(&d, &args).1).unwrap();
        assert_eq!(v["karman_tsien"], json!(true), "{at}");
        assert_eq!(v["critical_mach_strips"], json!(past), "{at}");
        assert_eq!(v["near_critical_strips"], json!(near), "{at}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// No state solved: no largest lift, so no strips to name.
#[test]
fn no_state_no_critical_strips() {
    let d = scratch("none");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&d)
        .args(["stall", "test.avl", "--polars=stall.polars", "--alpha=60"])
        .args(["--mach=0.6", "--karman-tsien", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["CLmax"], Value::Null);
    assert_eq!(v["critical_mach_strips"], json!([]));
    assert_eq!(v["near_critical_strips"], json!([]));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(!err.contains("Korn"), "{err}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn what_the_options_refuse() {
    let d = scratch("refused");
    let (code, out, err) = volar(&d, &["--kappa=0.9"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.contains("--karman-tsien"), "{err}");
    for kappa in ["0", "-1", "nan", "x"] {
        let (code, _, err) = volar(&d, &["--karman-tsien", &format!("--kappa={kappa}")]);
        assert_eq!(code, Some(2), "{kappa}: {err}");
        assert!(err.contains("--kappa"), "{kappa}: {err}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}
