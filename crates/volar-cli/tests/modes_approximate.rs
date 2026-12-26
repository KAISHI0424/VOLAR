//! T1057: `volar modes --approximate` takes each run case's dynamics by
//! Etkin's approximate expressions (`APPMAT`, the MODE menu's `C` command
//! after `N`) instead of SYSMAT's full system.
//!
//! - plane: the eigenvalues equal AVL's `C` listing in
//!   `tests/data/modenc/plane-nc.log` to its printed digits (half a unit
//!   of the last digit), and the plain output's equal its `N` listing.
//! - plane, supra (every case) and b737: the output equals
//!   `volar_dyn::eig_file` of the eigenvalues of `appmat` built here from
//!   the inputs `session_systems` trims (with SYSMAT's residuals), byte
//!   for byte; without the flag the output equals the same file of
//!   SYSMAT's eigenvalues byte for byte, as before the flag existed.
//! - `--json` and `--table` take the approximate system too; the flag
//!   can't go with `--animate`.
//! - T947: `volar response --approximate` writes the time history of that
//!   system byte for byte (and SYSMAT's without the flag).
//! - T949: `volar locus --approximate` writes the root locus of that system
//!   (speed, level-flight speed, mass) byte for byte (and SYSMAT's without
//!   the flag).

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::dynamics::{Loaded, Outcome, session_systems};
use volar_dyn::sysmat::{appmat, ip};
use volar_dyn::{Eigenvalue, eig_file, eigenvalues};
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::{runs_dir, workspace_root};

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

fn loaded(path: &Path) -> Loaded {
    let bytes = std::fs::read(path).unwrap();
    let dir = path.parent().unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).unwrap();
    let run_path = companion_path(path, "run");
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(
        &std::fs::read(&run_path).unwrap(),
        &RunNames::new(&controls),
        &mut tables,
    );
    assert!(report.error.is_none());
    let mesh = Mesh::from_avl(&file, dir, latin1).unwrap();
    Loaded {
        file,
        mesh,
        run: RunFile::Read { tables, report },
        run_name: run_path.display().to_string(),
        unitl: Loaded::unitl_for(path),
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    }
}

fn order(a: &Eigenvalue, b: &Eigenvalue) -> std::cmp::Ordering {
    a.re.total_cmp(&b.re).then(b.im.total_cmp(&a.im))
}

/// The eigenvalue files `volar modes` should print for every run case:
/// SYSMAT's and APPMAT's, built here.
fn expected(path: &Path) -> (String, String) {
    let l = loaded(path);
    let n = match &l.run {
        RunFile::Read { tables, .. } => tables.nrun,
        _ => unreachable!(),
    };
    let wanted: Vec<usize> = (1..=n).collect();
    let bref = volar_aero::references(&l.file.header).bref;
    let (mut full, mut approx) = (Vec::new(), Vec::new());
    for (k, outcome) in session_systems(&l, &wanted).unwrap() {
        let Outcome::System(cs) = outcome else {
            panic!("{}: case {k} skipped", path.display());
        };
        let vee = cs.parval[ip::VEE];
        let mut values = eigenvalues(&cs.system.a, vee, bref, l.length_unit()).unwrap();
        values.sort_by(order);
        full.push((k, values));
        let app = appmat(&cs.inputs, cs.system.r).unwrap();
        assert_ne!(app.a, cs.system.a, "{}: case {k}", path.display());
        let mut values = eigenvalues(&app.a, vee, bref, l.length_unit()).unwrap();
        values.sort_by(order);
        approx.push((k, values));
    }
    let title = &l.file.header.title;
    (eig_file(title, &full), eig_file(title, &approx))
}

fn modes(args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .arg("modes")
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn approximate_modes_equal_appmat_of_the_session_trim() {
    for name in ["plane.avl", "supra.avl", "b737.avl"] {
        let path = sample(name);
        let p = path.to_str().unwrap();
        let (full, approx) = expected(&path);
        assert_eq!(modes(&[p]), full, "{name}");
        assert_eq!(modes(&[p, "--approximate"]), approx, "{name}");
        assert_ne!(full, approx, "{name}");
    }
}

/// Half a unit of the last digit of a printed number.
fn half_unit(x: &str) -> f64 {
    let (mantissa, exp) = match x.split_once(['E', 'e']) {
        Some((m, e)) => (m, e.parse::<i32>().unwrap()),
        None => (x, 0),
    };
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len());
    0.5 * 10f64.powi(exp - i32::try_from(decimals).unwrap())
}

/// The eigenvalues of the `n`-th (from 0) mode listing in the log, as
/// printed.
fn log_modes(log: &str, n: usize) -> Vec<(String, String)> {
    let mut listings: Vec<Vec<(String, String)>> = Vec::new();
    for l in log.lines() {
        if l.trim_start().starts_with("Run case  1:") {
            listings.push(Vec::new());
        } else if l.starts_with("  mode") {
            let t: Vec<&str> = l[9..].split_whitespace().collect();
            listings
                .last_mut()
                .unwrap()
                .push((t[0].to_string(), t[1].to_string()));
        }
    }
    assert_eq!(listings.len(), 2);
    listings.swap_remove(n)
}

fn printed_eigenvalues(text: &str) -> Vec<(f64, f64)> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let t: Vec<f64> = l.split_whitespace().map(|x| x.parse().unwrap()).collect();
            (t[1], t[2])
        })
        .collect()
}

fn assert_listing(what: &str, ours: &[(f64, f64)], avl: &[(String, String)]) {
    assert_eq!(ours.len(), avl.len(), "{what}");
    for (re, im) in avl {
        let (r, i) = (re.parse::<f64>().unwrap(), im.parse::<f64>().unwrap());
        let hit = ours.iter().any(|&(a, b)| {
            (a - r).abs() <= 1.0001 * half_unit(re) && (b - i).abs() <= 1.0001 * half_unit(im)
        });
        assert!(hit, "{what}: AVL's {re} {im} not in {ours:?}");
    }
}

#[test]
fn plane_approximate_modes_equal_avls_c_listing() {
    let log =
        std::fs::read_to_string(workspace_root().join("tests/data/modenc/plane-nc.log")).unwrap();
    let p = sample("plane.avl");
    let p = p.to_str().unwrap();
    let full = printed_eigenvalues(&modes(&[p]));
    let approx = printed_eigenvalues(&modes(&[p, "--approximate"]));
    assert_listing("N", &full, &log_modes(&log, 0));
    assert_listing("C", &approx, &log_modes(&log, 1));
}

#[test]
fn json_and_table_take_the_approximate_system() {
    let p = sample("plane.avl");
    let p = p.to_str().unwrap();
    let approx = printed_eigenvalues(&modes(&[p, "--approximate"]));
    let v: serde_json::Value =
        serde_json::from_str(&modes(&[p, "--approximate", "--json"])).unwrap();
    let json: Vec<(f64, f64)> = v["cases"][0]["eigenvalues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()))
        .collect();
    assert_eq!(json.len(), approx.len());
    for ((a, b), (c, d)) in json.iter().zip(&approx) {
        // The text prints 8 significant digits.
        assert!((a - c).abs() <= 5e-8 * a.abs().max(1e-30), "{a} {c}");
        assert!((b - d).abs() <= 5e-8 * b.abs().max(1e-7), "{b} {d}");
    }
    // T946: the JSON names the system; its other keys stay as they were.
    assert_eq!(v["system"], "approximate");
    let full: serde_json::Value = serde_json::from_str(&modes(&[p, "--json"])).unwrap();
    assert_eq!(full["system"], "full");
    let keys: Vec<&String> = full.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["cases", "file", "run", "skipped", "system"]);
    let table = modes(&[p, "--approximate", "--table"]);
    assert!(table.contains("-1.3651e1"), "{table}");
    assert!(!modes(&[p, "--table"]).contains("-1.3651e1"));
}

#[test]
fn approximate_refuses_animate() {
    let p = sample("plane.avl");
    let dir = std::env::temp_dir().join(format!("volar-approximate-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(["modes", p.to_str().unwrap(), "--approximate", "--animate"])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("'--approximate' cannot be used with '--animate <DIR>'"),
        "{err}"
    );
    assert!(!dir.exists());
}

/// T947: `volar response --approximate` is the time history of APPMAT's
/// system at the session trim; without the flag SYSMAT's, byte for byte.
#[test]
fn response_takes_the_approximate_system() {
    use volar_dyn::response::{gust_response, response_csv, response_csv_degrees, step_response};
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let l = loaded(&path);
    let Outcome::System(cs) = session_systems(&l, &[1]).unwrap().remove(0).1 else {
        panic!("plane case 1 has a system");
    };
    let app = appmat(&cs.inputs, cs.system.r).unwrap();
    let elevator = l
        .file
        .control_names()
        .iter()
        .position(|c| *c == "elevator")
        .unwrap();
    let t: Vec<f64> = (0..=20).map(|k| f64::from(k) * 0.1).collect();
    for (sys, flag) in [(&cs.system, None), (&app, Some("--approximate"))] {
        let mut u = vec![0.0; sys.b[0].len()];
        u[elevator] = 1.0;
        let step = response_csv(&t, &step_response(&sys.a, &sys.b, &u, &t));
        let gust = response_csv_degrees(&t, &gust_response(&sys.a, [0.0, 0.0, 1.0], &t));
        let mut a = vec![
            "response",
            p,
            "--control",
            "elevator",
            "--step",
            "1",
            "--time",
            "2",
            "--dt",
            "0.1",
        ];
        let mut g = vec![
            "response",
            p,
            "--gust",
            "w",
            "--step",
            "1",
            "--time",
            "2",
            "--dt",
            "0.1",
            "--degrees",
        ];
        a.extend(flag);
        g.extend(flag);
        let run = |args: &[&str]| {
            let out = Command::cargo_bin("volar")
                .unwrap()
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(run(&a), step, "{flag:?}");
        assert_eq!(run(&g), gust, "{flag:?}");
    }
    assert_ne!(cs.system.a, app.a);
}

/// T949: `volar locus --approximate` is the root locus of APPMAT's system
/// (SYSMAT's residuals kept); without the flag SYSMAT's, byte for byte.
#[test]
fn locus_takes_the_approximate_system() {
    use volar_dyn::locus::{
        inputs_locus, inputs_locus_with, level_speed_inputs, locus_table, mass_inputs, sweep_inputs,
    };
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let l = loaded(&path);
    let Outcome::System(cs) = session_systems(&l, &[1]).unwrap().remove(0).1 else {
        panic!("plane case 1 has a system");
    };
    let (inp, r) = (&cs.inputs, cs.system.r);
    let speeds: Vec<f64> = (0..5).map(|k| 10.0 + 5.0 * f64::from(k)).collect();
    let masses = [0.5, 1.0, 1.5, 2.0];
    for (args, label, rows) in [
        (
            vec!["--speed", "10:30:5"],
            "velocity",
            sweep_inputs(inp, ip::VEE, &speeds),
        ),
        (
            vec!["--speed", "10:30:5", "--level"],
            "velocity",
            level_speed_inputs(inp, &speeds).unwrap(),
        ),
        (vec!["--mass", "0.5:2:4"], "mass", mass_inputs(inp, &masses)),
    ] {
        let run = |extra: Option<&str>| {
            let out = Command::cargo_bin("volar")
                .unwrap()
                .args(["locus", p])
                .args(&args)
                .args(extra)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?} {extra:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let full = locus_table(label, &inputs_locus(&rows).unwrap());
        let approx = locus_table(label, &inputs_locus_with(&rows, |q| appmat(q, r)).unwrap());
        assert_eq!(run(None), full, "{args:?}");
        assert_eq!(run(Some("--approximate")), approx, "{args:?}");
        assert_ne!(full, approx, "{args:?}");
    }
}
