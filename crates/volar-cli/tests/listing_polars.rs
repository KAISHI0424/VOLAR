//! T1111: `--polars FILE` on `volar derivs`, `volar hinge` and `volar shear`
//! solves (and trims) as `volar solve --polars` does.
//!
//! - test.avl with `tests/data/polars/test.run` (alpha 4, elevator
//!   trimmed for Cm 0, 30 m/s at 1.225 kg/m^3) and `test.polars`: each
//!   command's output equals `volar solve --polars --listing` of its
//!   listing (ST, HM, VM) byte for byte, with the same clamp warning on
//!   stderr, and differs from the output without the polars (the polars'
//!   section moments move the trimmed elevator: 9.286 to 10.90 degrees).
//! - `--json` names the side file (`polars`) and its numbers differ from
//!   the plain JSON's; without the flag there is no `polars` key.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// A folder with test.avl and its airfoil, tests/data/polars' test.run,
/// test.polars and CSVs.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-listing-polars-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

/// Exit code 0: stdout and stderr.
fn ok(dir: &Path, args: &[&str]) -> (String, String) {
    let out = volar(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        text(&out.stderr)
    );
    (text(&out.stdout), text(&out.stderr))
}

const CLAMPS: &str = "warning: run case 1 of test.avl: section polars read past their \
tables' edges (lift coefficient on strips 1-10, 13-22; Reynolds number on strips 1-2, \
13-14)\n";

/// T1480: the note after the Reynolds number clamps (strips 1-2, 13-14):
/// the range of the strips with a polar, as `volar polars` notes it, and
/// whose tables its ends read (T2658).
const RE_RANGE: &str = "note: run case 1 of test.avl: re_range: Re 872386.4824748174 to \
Re 2050269.5977858643 over the strips with a polar (lowest: strip 30, H-stab sections 1 and 2; \
highest: strip 1, Wing sections 1 and 2)\n";

#[test]
fn listings_equal_the_polar_solve() {
    let d = scratch("text");
    for (cmd, listing) in [("derivs", "st"), ("hinge", "hm"), ("shear", "vm")] {
        let (with, err) = ok(&d, &[cmd, "test.avl", "--polars", "test.polars"]);
        assert_eq!(
            err,
            format!("volar {cmd}: {CLAMPS}volar {cmd}: {RE_RANGE}"),
            "{cmd}"
        );
        let (want, solve_err) = ok(
            &d,
            &[
                "solve",
                "test.avl",
                "--polars",
                "test.polars",
                "--listing",
                listing,
            ],
        );
        assert_eq!(
            solve_err,
            format!("volar solve: {CLAMPS}volar solve: {RE_RANGE}")
        );
        assert_eq!(with, want, "{cmd}");
        let (plain, plain_err) = ok(&d, &[cmd, "test.avl"]);
        assert_eq!(plain_err, "", "{cmd}");
        assert_ne!(with, plain, "{cmd}");
        if cmd == "hinge" {
            let deflection = |t: &str| {
                t.lines()
                    .find(|l| l.trim_start().starts_with("elevator"))
                    .unwrap()
                    .split_whitespace()
                    .nth(2)
                    .unwrap()
                    .to_string()
            };
            assert_eq!(deflection(&plain), "9.286");
            assert_eq!(deflection(&with), "10.90");
        }
    }
}

#[test]
fn json_names_the_side_file() {
    let d = scratch("json");
    for cmd in ["derivs", "hinge", "shear"] {
        let (with, _) = ok(&d, &[cmd, "test.avl", "--polars", "test.polars", "--json"]);
        let (plain, _) = ok(&d, &[cmd, "test.avl", "--json"]);
        let with: serde_json::Value = serde_json::from_str(&with).unwrap();
        let plain: serde_json::Value = serde_json::from_str(&plain).unwrap();
        assert_eq!(with["polars"], "test.polars", "{cmd}");
        assert!(plain.get("polars").is_none(), "{cmd}");
        assert_ne!(with["cases"], plain["cases"], "{cmd}");
    }
}

/// T1482: `volar trim --polars` and `volar run --polars` give the same
/// clamp warning and Reynolds number range note (T1480) as the listings
/// above, under their own names; with `--json` only the warning.
#[test]
fn trim_and_run_note_the_reynolds_range() {
    let d = scratch("trim-run");
    for (cmd, file) in [("trim", "test.avl"), ("run", "test.run")] {
        let (_, err) = ok(&d, &[cmd, file, "--polars", "test.polars"]);
        assert_eq!(
            err,
            format!("volar {cmd}: {CLAMPS}volar {cmd}: {RE_RANGE}"),
            "{cmd}"
        );
        let (_, err) = ok(&d, &[cmd, file, "--polars", "test.polars", "--json"]);
        assert_eq!(err, format!("volar {cmd}: {CLAMPS}"), "{cmd} --json");
    }
}

/// T1484: every `--polars --json` case holds `re_range`, the numbers of
/// the stderr note (T1480) for solve, derivs, hinge, shear, trim and run
/// (and `volar polars --json`'s, T1453); null with a side file that gives
/// no strip a polar; no key without `--polars`.
#[test]
fn json_cases_hold_the_reynolds_range() {
    let d = scratch("json-re-range");
    let want = serde_json::json!([872_386.482_474_817_4, 2_050_269.597_785_864_3]);
    std::fs::write(d.join("none.polars"), "# no section has a polar\n").unwrap();
    let json =
        |args: &[&str]| -> serde_json::Value { serde_json::from_str(&ok(&d, args).0).unwrap() };
    for (cmd, file) in [
        ("solve", "test.avl"),
        ("derivs", "test.avl"),
        ("hinge", "test.avl"),
        ("shear", "test.avl"),
        ("trim", "test.avl"),
        ("run", "test.run"),
    ] {
        let v = json(&[cmd, file, "--polars", "test.polars", "--json"]);
        assert_eq!(v["cases"][0]["re_range"], want, "{cmd}");
        let v = json(&[cmd, file, "--polars", "none.polars", "--json"]);
        assert_eq!(v["cases"][0]["re_range"], serde_json::Value::Null, "{cmd}");
        let v = json(&[cmd, file, "--json"]);
        assert!(v["cases"][0].get("re_range").is_none(), "{cmd}");
    }
    let v = json(&[
        "polars",
        "test.avl",
        "--polars",
        "test.polars",
        "--alpha=4",
        "--json",
    ]);
    assert_eq!(v["re_range"], want);
}

/// T1485: `volar modes`, `response` and `locus` with `--polars --json`
/// hold the trimmed case's `re_range`, solve's (T1484) on test.avl; null
/// with a side file without polars; no key without `--polars`.
#[test]
fn dynamics_json_holds_the_reynolds_range() {
    let d = scratch("dyn-re-range");
    let want = serde_json::json!([872_386.482_474_817_4, 2_050_269.597_785_864_3]);
    std::fs::write(d.join("none.polars"), "# no section has a polar\n").unwrap();
    let json =
        |args: &[&str]| -> serde_json::Value { serde_json::from_str(&ok(&d, args).0).unwrap() };
    let (solve, _) = ok(
        &d,
        &["solve", "test.avl", "--polars", "test.polars", "--json"],
    );
    let solve: serde_json::Value = serde_json::from_str(&solve).unwrap();
    assert_eq!(solve["cases"][0]["re_range"], want);
    assert!(solve["cases"][0]["re_range_at"]["low"].is_object());
    for args in [
        &["modes", "test.avl", "--json"][..],
        &[
            "response",
            "test.avl",
            "--json",
            "--control",
            "elevator",
            "--step",
            "1",
        ],
        &["bode", "test.avl", "--json", "--control", "elevator"],
        &["locus", "test.avl", "--json", "--speed", "20:30:2"],
    ] {
        let at = |v: &serde_json::Value| {
            if args[0] == "modes" {
                v["cases"][0].clone()
            } else {
                v.clone()
            }
        };
        let run = |side: Option<&str>| {
            let mut a = args.to_vec();
            if let Some(s) = side {
                a.extend(["--polars", s]);
            }
            at(&json(&a))
        };
        let got = run(Some("test.polars"));
        assert_eq!(got["re_range"], want, "{args:?}");
        // T2660: and whose tables its ends read, as solve's (T2659).
        assert_eq!(
            got["re_range_at"], solve["cases"][0]["re_range_at"],
            "{args:?}"
        );
        assert_eq!(
            run(Some("none.polars")).get("re_range_at"),
            Some(&serde_json::Value::Null),
            "{args:?}"
        );
        assert!(run(None).get("re_range_at").is_none(), "{args:?}");
        assert_eq!(
            run(Some("none.polars"))["re_range"],
            serde_json::Value::Null,
            "{args:?}"
        );
        assert!(run(None).get("re_range").is_none(), "{args:?}");
    }
}

/// T1486: `volar grid --polars --json` holds one `re_range`, solve's
/// (T1484) on test.avl: no `--vary` quantity (alpha, Mach here) moves
/// the strips' Reynolds numbers; null with a side file without polars;
/// no key without `--polars`.
#[test]
fn grid_json_holds_the_reynolds_range() {
    let d = scratch("grid-re-range");
    let want = serde_json::json!([872_386.482_474_817_4, 2_050_269.597_785_864_3]);
    std::fs::write(d.join("none.polars"), "# no section has a polar\n").unwrap();
    let grid = |side: Option<&str>| -> serde_json::Value {
        let mut a = vec![
            "grid",
            "test.avl",
            "--vary",
            "alpha=0:4:2",
            "--vary",
            "mach=0:0.2:2",
            "--json",
        ];
        if let Some(s) = side {
            a.extend(["--polars", s]);
        }
        serde_json::from_str(&ok(&d, &a).0).unwrap()
    };
    let v = grid(Some("test.polars"));
    assert_eq!(v["re_range"], want);
    // T2660: whose tables its ends read.
    assert_eq!(
        v["re_range_at"],
        serde_json::json!({
            "low": {"strip": 30, "surface": "H-stab", "sections": [1, 2]},
            "high": {"strip": 1, "surface": "Wing", "sections": [1, 2]},
        })
    );
    assert_eq!(
        grid(Some("none.polars")).get("re_range_at"),
        Some(&serde_json::Value::Null)
    );
    assert!(grid(None).get("re_range_at").is_none());
    assert_eq!(v["rows"].as_array().unwrap().len(), 4);
    assert_eq!(
        grid(Some("none.polars"))["re_range"],
        serde_json::Value::Null
    );
    assert!(grid(None).get("re_range").is_none());
}

/// T1487: `volar check --polars test.polars --solve` notes the Reynolds
/// number range (T1480's numbers) of the case whose lookups clamp in
/// Reynolds number, before the summary line, without counting it as a
/// warning; no note without `--polars`.
#[test]
fn check_solve_notes_the_reynolds_range() {
    let d = scratch("check-re-range");
    let (out, _) = ok(
        &d,
        &["check", "test.avl", "--polars", "test.polars", "--solve"],
    );
    let tail: Vec<&str> = out.lines().rev().take(2).collect();
    assert_eq!(
        tail,
        [
            "test.avl: solved 1 run case, 0 failed, 0 warnings",
            "test.avl: run case 1: note: re_range: Re 872386.4824748174 to Re \
             2050269.5977858643 over the strips with a polar (lowest: strip 30, H-stab \
             sections 1 and 2; highest: strip 1, Wing sections 1 and 2)",
        ]
    );
    assert_eq!(out.matches("re_range").count(), 1);
    let (plain, _) = ok(&d, &["check", "test.avl", "--solve"]);
    assert!(!plain.contains("re_range"));
    assert!(plain.ends_with("test.avl: solved 1 run case, 0 failed, 0 warnings\n"));
}
