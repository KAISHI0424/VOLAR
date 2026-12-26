//! T1339: `volar solve --polars FILE --karman-tsien` and `volar trim ...`
//! read the Mach-0 polar tables with the Karman-Tsien rule.
//!
//! - test.avl (Mach 0) with test.polars: the switch changes nothing, byte
//!   for byte, for solve (with strips) and trim.
//! - At Mach 0.5 (`--mach 0.5`) the outputs differ from the plain polar
//!   solve's.
//! - `--karman-tsien` without `--polars` exits 2.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

/// A folder of its own with test.avl, its polars and their tables.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-kt-{name}-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    dir
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn stdout(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn mach_zero_is_unchanged_and_mach_half_is_not() {
    let dir = folder("solve");
    for base in [
        vec!["solve", "test.avl", "--polars", "test.polars", "--strips"],
        vec!["trim", "test.avl", "--polars", "test.polars"],
    ] {
        let plain = stdout(&dir, &base);
        let kt = stdout(&dir, &[&base[..], &["--karman-tsien"]].concat());
        assert_eq!(kt, plain, "{base:?}");
        let half = [&base[..], &["--mach", "0.5"]].concat();
        let plain = stdout(&dir, &half);
        let kt = stdout(&dir, &[&half[..], &["--karman-tsien"]].concat());
        assert_ne!(kt, plain, "{base:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn karman_tsien_needs_polars() {
    for cmd in ["solve", "trim"] {
        let out = volar(&runs_dir(), &[cmd, "test.avl", "--karman-tsien"]);
        assert_eq!(out.status.code(), Some(2), "{cmd}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("--polars"));
    }
}

/// T1343: the numbers docs/cli-recipes.md quotes for the Karman-Tsien
/// recipe (test.avl's trimmed case with test.polars at Mach 0.5): the
/// elevator 12.32494 / 12.19405 degrees, CDvis 0.01478 / 0.01474, and the
/// Mach warning only without the rule.
#[test]
fn recipe_numbers() {
    let dir = folder("recipe");
    // The recipe's copy of the samples has test.avl's airfoil file.
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let base = [
        "solve",
        "test.avl",
        "--polars",
        "test.polars",
        "--mach",
        "0.5",
    ];
    let plain = volar(&dir, &base);
    let kt = volar(&dir, &[&base[..], &["--karman-tsien"]].concat());
    for (out, elevator, cdvis, mach_warning) in [
        (&plain, "12.32494", "0.01478", true),
        (&kt, "12.19405", "0.01474", false),
    ] {
        assert_eq!(out.status.code(), Some(0));
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains(&format!("   elevator        =  {elevator}\n")),
            "{text}"
        );
        assert!(text.contains(&format!("  CDvis =   {cdvis}  ")), "{text}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            err.contains("Mach number on strips 1-36"),
            mach_warning,
            "{err}"
        );
    }
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    assert!(page.contains("from 12.325 to 12.194 degrees"));
    assert!(page.contains("CDvis from 0.01478 to 0.01474"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1344: with `--karman-tsien`, the strips whose Korn critical Mach the
/// solve's Mach number passes are named on stderr (test.avl's trimmed
/// case with test.polars): none at Mach 0 and 0.5, the inner wing at 0.7,
/// most strips at 0.8 (each list holding the one before), and no such
/// line without the switch.
#[test]
fn critical_mach_warning() {
    let dir = folder("critical");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let line = |mach: &str, kt: bool| -> Option<String> {
        let mut args = vec![
            "solve",
            "test.avl",
            "--polars",
            "test.polars",
            "--mach",
            mach,
        ];
        if kt {
            args.push("--karman-tsien");
        }
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(0));
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .find(|l| l.contains("passes Korn's critical Mach"))
            .map(str::to_string)
    };
    let head = "volar solve: warning: run case 1 of test.avl: Mach";
    let tail = "(the Karman-Tsien rule no longer holds there)";
    assert_eq!(line("0", true), None);
    assert_eq!(line("0.5", true), None);
    assert_eq!(
        line("0.7", true).unwrap(),
        format!("{head} 0.7 passes Korn's critical Mach on strips 1-24, 28-29, 34-35 {tail}")
    );
    assert_eq!(
        line("0.8", true).unwrap(),
        format!("{head} 0.8 passes Korn's critical Mach on strips 1-24, 26-30, 32-41 {tail}")
    );
    for mach in ["0.7", "0.8"] {
        assert_eq!(line(mach, false), None, "{mach}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1045 (plan C3): with `--karman-tsien`, the strips whose critical Mach
/// number is less than 0.05 above the solve's Mach number get a "drag rise
/// is near" line of their own (test.avl's trimmed case with test.polars):
/// none at Mach 0.45, the inner wings at 0.5, the next strips at 0.55 and
/// 0.6 (beside the past ones), the stabilizer's at 0.7; never a strip in
/// both lines; no such line without the switch.
#[test]
fn critical_mach_band_warning() {
    let dir = folder("band");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let lines = |mach: &str, kt: bool| -> Vec<String> {
        let mut args = vec![
            "solve",
            "test.avl",
            "--polars",
            "test.polars",
            "--mach",
            mach,
        ];
        if kt {
            args.push("--karman-tsien");
        }
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(0));
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter(|l| l.contains("critical Mach"))
            .map(str::to_string)
            .collect()
    };
    let head = "volar solve: warning: run case 1 of test.avl: Mach";
    let past = "(the Karman-Tsien rule no longer holds there)";
    let near = "(drag rise is near)";
    assert!(lines("0.45", true).is_empty());
    assert_eq!(
        lines("0.5", true),
        [format!(
            "{head} 0.5 is within 0.05 of Korn's critical Mach on strips 1-9, 13-21 {near}"
        )]
    );
    assert_eq!(
        lines("0.55", true),
        [
            format!("{head} 0.55 passes Korn's critical Mach on strips 1-9, 13-21 {past}"),
            format!(
                "{head} 0.55 is within 0.05 of Korn's critical Mach on strips 10-11, 22-23 {near}"
            ),
        ]
    );
    assert_eq!(
        lines("0.6", true),
        [
            format!("{head} 0.6 passes Korn's critical Mach on strips 1-11, 13-23 {past}"),
            format!("{head} 0.6 is within 0.05 of Korn's critical Mach on strips 12, 24 {near}"),
        ]
    );
    assert_eq!(
        lines("0.7", true),
        [
            format!("{head} 0.7 passes Korn's critical Mach on strips 1-24, 28-29, 34-35 {past}"),
            format!(
                "{head} 0.7 is within 0.05 of Korn's critical Mach on strips 27, 30, 33, 36 {near}"
            ),
        ]
    );
    for mach in ["0.5", "0.7"] {
        assert!(lines(mach, false).is_empty(), "{mach}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1376: `volar solve --json --karman-tsien` cases hold
/// `near_critical_strips`, the strips the band line names (none at Mach
/// 0.45, 1-9 and 13-21 at 0.5, 12 and 24 at 0.6, 27, 30, 33 and 36 at 0.7;
/// T1045's lines), next to `critical_mach_strips`; without the switch
/// neither key.
#[test]
fn near_critical_strips_in_json() {
    let dir = folder("near-json");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let case = |mach: &str, kt: bool| -> serde_json::Value {
        let mut args = vec![
            "solve",
            "test.avl",
            "--polars",
            "test.polars",
            "--mach",
            mach,
            "--json",
        ];
        if kt {
            args.push("--karman-tsien");
        }
        let v: serde_json::Value = serde_json::from_str(&stdout(&dir, &args)).unwrap();
        v["cases"][0].clone()
    };
    let list = |c: &serde_json::Value| -> Vec<u64> {
        c["near_critical_strips"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_u64().unwrap())
            .collect()
    };
    let span = |a: u64, b: u64| (a..=b).collect::<Vec<u64>>();
    assert!(list(&case("0.45", true)).is_empty());
    assert_eq!(
        list(&case("0.5", true)),
        [span(1, 9), span(13, 21)].concat()
    );
    assert_eq!(list(&case("0.6", true)), vec![12, 24]);
    let c = case("0.7", true);
    assert_eq!(list(&c), vec![27, 30, 33, 36]);
    assert_eq!(
        c["critical_mach_strips"],
        serde_json::json!([span(1, 24), span(28, 29), span(34, 35)].concat())
    );
    let plain = case("0.7", false);
    assert!(plain.get("near_critical_strips").is_none());
    assert!(plain.get("critical_mach_strips").is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1379: `--kappa 0.95` with `--karman-tsien` sets the critical Mach
/// checks' factor: at Mach 0.6 `volar solve --json` names exactly the
/// strips whose `critical_mach(cl, t/c, sweep, 0.95)` (each strip's
/// listed cl, `strip_thickness_ratios`, `quarter_chord_sweep`) is below
/// 0.6, fewer than with 0.87; `volar trim` names the same strips on stderr;
/// `volar grid` takes it; with `--wave-drag` or without `--karman-tsien`
/// it is refused (exit 2).
#[test]
fn kappa_sets_the_critical_checks() {
    use volar_aero::compress::{critical_mach, quarter_chord_sweep, strip_thickness_ratios};
    let dir = folder("kappa");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let base = ["--polars", "test.polars", "--mach", "0.6", "--karman-tsien"];
    let solve = |extra: &[&str]| -> serde_json::Value {
        let args = [&["solve", "test.avl", "--json"][..], &base, extra].concat();
        let v: serde_json::Value = serde_json::from_str(&stdout(&dir, &args)).unwrap();
        v["cases"][0].clone()
    };
    let named = |c: &serde_json::Value| -> Vec<u64> {
        c["critical_mach_strips"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_u64().unwrap())
            .collect()
    };
    let c = solve(&["--kappa", "0.95"]);
    let bytes = std::fs::read(dir.join("test.avl")).unwrap();
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, &dir, false).unwrap();
    let t = strip_thickness_ratios(&file, &dir).unwrap();
    let mut want = Vec::new();
    let mut j = 0;
    for surface in c["surfaces"].as_array().unwrap() {
        for strip in surface["strips"].as_array().unwrap() {
            let cl = strip["cl"].as_f64().unwrap();
            if critical_mach(cl, t[j], quarter_chord_sweep(&mesh.strips[j]), 0.95) < 0.6 {
                want.push(j as u64 + 1);
            }
            j += 1;
        }
    }
    assert_eq!(j, mesh.strips.len());
    assert!(!want.is_empty());
    assert_eq!(named(&c), want);
    let conventional = named(&solve(&[]));
    assert!(conventional.len() > want.len(), "{conventional:?}");
    // `volar trim` names the same strips.
    let out = volar(
        &dir,
        &[&["trim", "test.avl"][..], &base, &["--kappa", "0.95"]].concat(),
    );
    assert_eq!(out.status.code(), Some(0));
    let err = String::from_utf8_lossy(&out.stderr);
    let solve_err = String::from_utf8_lossy(
        &volar(
            &dir,
            &[&["solve", "test.avl"][..], &base, &["--kappa", "0.95"]].concat(),
        )
        .stderr,
    )
    .to_string();
    let pass = |e: &str| -> String {
        e.lines()
            .find(|l| l.contains("passes Korn's critical Mach"))
            .unwrap()
            .split(" passes ")
            .last()
            .unwrap()
            .to_string()
    };
    assert_eq!(pass(&err), pass(&solve_err));
    // `volar grid` has no --mach: its states are the run case's (Mach 0).
    let grid = volar(
        &dir,
        &[
            "grid",
            "test.avl",
            "--vary",
            "alpha=0:4:2",
            "--polars",
            "test.polars",
            "--karman-tsien",
            "--kappa",
            "0.95",
        ],
    );
    assert_eq!(grid.status.code(), Some(0));
    let extra = ["--kappa", "0.9", "--wave-drag", "0.95"];
    let out = volar(&dir, &[&["solve", "test.avl"][..], &base, &extra].concat());
    assert_eq!(out.status.code(), Some(2));
    let out = volar(
        &dir,
        &[
            "solve",
            "test.avl",
            "--polars",
            "test.polars",
            "--kappa",
            "0.95",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1380: the lines docs/cli-recipes.md quotes for the kappa recipe
/// (test.avl's trimmed case with test.polars at Mach 0.6 with the rule),
/// exactly: the default's and `--kappa 0.95`'s.
#[test]
fn kappa_recipe_lines() {
    let dir = folder("kappa-recipe");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let lines = |extra: &[&str]| -> Vec<String> {
        let args = [
            &[
                "solve",
                "test.avl",
                "--polars",
                "test.polars",
                "--mach",
                "0.6",
                "--karman-tsien",
            ][..],
            extra,
        ]
        .concat();
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(0));
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter(|l| l.contains("Korn's critical Mach"))
            .map(str::to_string)
            .collect()
    };
    let head = "volar solve: warning: run case 1 of test.avl: Mach 0.6";
    let past = "(the Karman-Tsien rule no longer holds there)";
    let near = "(drag rise is near)";
    assert_eq!(
        lines(&[]),
        [
            format!("{head} passes Korn's critical Mach on strips 1-11, 13-23 {past}"),
            format!("{head} is within 0.05 of Korn's critical Mach on strips 12, 24 {near}"),
        ]
    );
    assert_eq!(
        lines(&["--kappa", "0.95"]),
        [
            format!("{head} passes Korn's critical Mach on strips 1-8, 13-20 {past}"),
            format!("{head} is within 0.05 of Korn's critical Mach on strips 9-10, 21-22 {near}"),
        ]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1381: derivs, hinge, shear, run and loads print the solve's critical
/// Mach lines and take `--kappa` (test.avl's case at Mach 0.7 with test.polars
/// and the rule): with `--kappa 0.95` each prints the lines `volar solve`
/// prints with it (the command's name aside), which differ from the
/// default's.
#[test]
fn kappa_on_the_listing_commands() {
    let dir = folder("kappa-commands");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let old = " Mach      =   0.00000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("t7.run"),
        run.replace(old, " Mach      =   0.70000"),
    )
    .unwrap();
    let korn = |args: &[&str]| -> Vec<String> {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter(|l| l.contains("Korn's critical Mach"))
            .map(|l| l.split_once(": ").unwrap().1.to_string())
            .collect()
    };
    let p = ["--polars", "test.polars", "--karman-tsien"];
    let k = ["--kappa", "0.95"];
    let solve = korn(&[&["solve", "test.avl", "--run", "t7.run"][..], &p, &k].concat());
    let plain = korn(&[&["solve", "test.avl", "--run", "t7.run"][..], &p].concat());
    assert_eq!(solve.len(), 2);
    assert_ne!(solve, plain);
    for cmd in [
        vec!["derivs", "test.avl", "--run", "t7.run"],
        vec!["hinge", "test.avl", "--run", "t7.run"],
        vec!["shear", "test.avl", "--run", "t7.run"],
        vec!["run", "t7.run", "--avl", "test.avl"],
        vec!["loads", "test.avl", "--run", "t7.run"],
    ] {
        assert_eq!(korn(&[&cmd[..], &p, &k].concat()), solve, "{cmd:?}");
        assert_eq!(korn(&[&cmd[..], &p].concat()), plain, "{cmd:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1384: modes, response and locus with `--polars --karman-tsien` print
/// the trimmed case's critical Mach lines as `volar solve` does (test.avl
/// with its run file at Mach 0.7 beside it), with and without
/// `--kappa 0.95`; none without the rule.
#[test]
fn dynamics_print_the_critical_lines() {
    let dir = folder("kappa-dynamics");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let old = " Mach      =   0.00000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("test.run"),
        run.replace(old, " Mach      =   0.70000"),
    )
    .unwrap();
    let korn = |args: &[&str]| -> Vec<String> {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter(|l| l.contains("Korn's critical Mach"))
            .map(|l| l.split_once(": ").unwrap().1.to_string())
            .collect()
    };
    let p = ["--polars", "test.polars", "--karman-tsien"];
    for extra in [&[][..], &["--kappa", "0.95"][..]] {
        let solve = korn(&[&["solve", "test.avl"][..], &p, extra].concat());
        assert_eq!(solve.len(), 2, "{extra:?}");
        for cmd in [
            vec!["modes", "test.avl", "-q"],
            vec![
                "response",
                "test.avl",
                "--control",
                "elevator",
                "--step",
                "1",
                "--time",
                "1",
                "-q",
            ],
            vec!["bode", "test.avl", "--control", "elevator", "-q"],
            vec!["locus", "test.avl", "--speed", "20:30:2", "-q"],
        ] {
            assert_eq!(
                korn(&[&cmd[..], &p, extra].concat()),
                solve,
                "{cmd:?} {extra:?}"
            );
            assert!(
                korn(&[&cmd[..], &["--polars", "test.polars"]].concat()).is_empty(),
                "{cmd:?}"
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1385: `volar modes --json --polars --karman-tsien` cases hold
/// `critical_mach_strips` and `near_critical_strips`, equal to `volar solve
/// --json`'s for the case (test.avl at Mach 0.7), with and without
/// `--kappa 0.95`; without the rule neither key.
#[test]
fn modes_json_names_the_critical_strips() {
    let dir = folder("modes-json");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let old = " Mach      =   0.00000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("test.run"),
        run.replace(old, " Mach      =   0.70000"),
    )
    .unwrap();
    let case = |args: &[&str]| -> serde_json::Value {
        let v: serde_json::Value = serde_json::from_str(&stdout(&dir, args)).unwrap();
        v["cases"][0].clone()
    };
    let p = ["--polars", "test.polars", "--karman-tsien", "--json"];
    for extra in [&[][..], &["--kappa", "0.95"][..]] {
        let s = case(&[&["solve", "test.avl"][..], &p, extra].concat());
        let m = case(&[&["modes", "test.avl", "-q"][..], &p, extra].concat());
        for key in ["critical_mach_strips", "near_critical_strips"] {
            assert!(!s[key].as_array().unwrap().is_empty(), "{key} {extra:?}");
            assert_eq!(m[key], s[key], "{key} {extra:?}");
        }
    }
    let plain = case(&[
        "modes",
        "test.avl",
        "-q",
        "--polars",
        "test.polars",
        "--json",
    ]);
    assert!(plain.get("critical_mach_strips").is_none());
    assert!(plain.get("near_critical_strips").is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1386: `volar derivs`, `hinge` and `shear --json` cases name the
/// critical-Mach strips as `volar solve --json` does, with and without
/// `--kappa`, and only with `--karman-tsien`.
#[test]
fn listing_json_names_the_critical_strips() {
    let dir = folder("listing-json");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let old = " Mach      =   0.00000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("test.run"),
        run.replace(old, " Mach      =   0.70000"),
    )
    .unwrap();
    let case = |args: &[&str]| -> serde_json::Value {
        let v: serde_json::Value = serde_json::from_str(&stdout(&dir, args)).unwrap();
        v["cases"][0].clone()
    };
    let p = ["--polars", "test.polars", "--karman-tsien", "--json"];
    for extra in [&[][..], &["--kappa", "0.95"][..]] {
        let s = case(&[&["solve", "test.avl"][..], &p, extra].concat());
        for command in ["derivs", "hinge", "shear"] {
            let l = case(&[&[command, "test.avl"][..], &p, extra].concat());
            for key in ["critical_mach_strips", "near_critical_strips"] {
                assert!(!s[key].as_array().unwrap().is_empty(), "{key} {extra:?}");
                assert_eq!(l[key], s[key], "{command} {key} {extra:?}");
            }
        }
    }
    for command in ["derivs", "hinge", "shear"] {
        let plain = case(&[command, "test.avl", "--polars", "test.polars", "--json"]);
        assert!(plain.get("critical_mach_strips").is_none(), "{command}");
        assert!(plain.get("near_critical_strips").is_none(), "{command}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1387: `volar loads --json` names the critical-Mach strips of its case
/// at the top, as `volar solve --json` does, with and without `--kappa`,
/// and only with `--karman-tsien`.
#[test]
fn loads_json_names_the_critical_strips() {
    let dir = folder("loads-json");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let old = " Mach      =   0.00000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("test.run"),
        run.replace(old, " Mach      =   0.70000"),
    )
    .unwrap();
    let json =
        |args: &[&str]| -> serde_json::Value { serde_json::from_str(&stdout(&dir, args)).unwrap() };
    let p = ["--polars", "test.polars", "--karman-tsien", "--json"];
    for extra in [&[][..], &["--kappa", "0.95"][..]] {
        let s = json(&[&["solve", "test.avl"][..], &p, extra].concat());
        let l = json(&[&["loads", "test.avl"][..], &p, extra].concat());
        for key in ["critical_mach_strips", "near_critical_strips"] {
            let want = &s["cases"][0][key];
            assert!(!want.as_array().unwrap().is_empty(), "{key} {extra:?}");
            assert_eq!(&l[key], want, "{key} {extra:?}");
        }
    }
    let plain = json(&["loads", "test.avl", "--polars", "test.polars", "--json"]);
    assert!(plain.get("critical_mach_strips").is_none());
    assert!(plain.get("near_critical_strips").is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1391: `volar response --json` names the critical-Mach strips of its
/// trimmed case at the top, as `volar solve --json` does, with and without
/// `--kappa`, and only with `--karman-tsien`.
#[test]
fn response_json_names_the_critical_strips() {
    let dir = folder("response-json");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let old = " Mach      =   0.00000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("test.run"),
        run.replace(old, " Mach      =   0.70000"),
    )
    .unwrap();
    let json =
        |args: &[&str]| -> serde_json::Value { serde_json::from_str(&stdout(&dir, args)).unwrap() };
    let response = [
        "response",
        "test.avl",
        "--control",
        "elevator",
        "--step",
        "1",
        "--time",
        "0.5",
        "-q",
        "--json",
        "--polars",
        "test.polars",
    ];
    for extra in [&[][..], &["--kappa", "0.95"][..]] {
        let s = json(
            &[
                &[
                    "solve",
                    "test.avl",
                    "--polars",
                    "test.polars",
                    "--karman-tsien",
                    "--json",
                ][..],
                extra,
            ]
            .concat(),
        );
        let r = json(&[&response[..], &["--karman-tsien"], extra].concat());
        for key in ["critical_mach_strips", "near_critical_strips"] {
            let want = &s["cases"][0][key];
            assert!(!want.as_array().unwrap().is_empty(), "{key} {extra:?}");
            assert_eq!(&r[key], want, "{key} {extra:?}");
        }
    }
    let plain = json(&response);
    assert!(plain.get("critical_mach_strips").is_none());
    assert!(plain.get("near_critical_strips").is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1393: `volar locus --json` names the critical-Mach strips of its
/// trimmed case at the top, as `volar solve --json` does, with and without
/// `--kappa`, and only with `--karman-tsien`.
#[test]
fn locus_json_names_the_critical_strips() {
    let dir = folder("locus-json");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let old = " Mach      =   0.00000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("test.run"),
        run.replace(old, " Mach      =   0.70000"),
    )
    .unwrap();
    let json =
        |args: &[&str]| -> serde_json::Value { serde_json::from_str(&stdout(&dir, args)).unwrap() };
    let locus = [
        "locus",
        "test.avl",
        "--speed",
        "20:30:2",
        "-q",
        "--json",
        "--polars",
        "test.polars",
    ];
    for extra in [&[][..], &["--kappa", "0.95"][..]] {
        let s = json(
            &[
                &[
                    "solve",
                    "test.avl",
                    "--polars",
                    "test.polars",
                    "--karman-tsien",
                    "--json",
                ][..],
                extra,
            ]
            .concat(),
        );
        let l = json(&[&locus[..], &["--karman-tsien"], extra].concat());
        for key in ["critical_mach_strips", "near_critical_strips"] {
            let want = &s["cases"][0][key];
            assert!(!want.as_array().unwrap().is_empty(), "{key} {extra:?}");
            assert_eq!(&l[key], want, "{key} {extra:?}");
        }
    }
    let plain = json(&locus);
    assert!(plain.get("critical_mach_strips").is_none());
    assert!(plain.get("near_critical_strips").is_none());
    std::fs::remove_dir_all(dir).unwrap();
}
