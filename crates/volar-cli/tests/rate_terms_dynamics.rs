//! T1109: `volar response --rate-terms` and `volar locus --rate-terms` use
//! the system with VOLAR's alpha-dot and beta-dot terms
//! (`volar_cli::dynamics::session_systems_opts`).
//!
//! - plane: the response CSV (elevator step, gust, degrees) equals
//!   `volar_dyn::response` of the in-process system with rate terms, byte
//!   for byte, and differs from the plain one.
//! - plane: the speed, level-speed and mass loci equal
//!   `volar_dyn::locus::inputs_locus_with` of SYSMAT plus
//!   `lagterms::with_rate_terms` (the trimmed state's terms, each row's
//!   inputs) byte for byte; with `--approximate`, APPMAT plus the terms.
//! - A sweep starting at the case's own speed starts with the
//!   eigenvalues `volar modes --rate-terms` prints, to its printed digits.
//! - The plain systems carry no rate terms.
//! - T1317: `--lag x` is the default output byte for byte; with `--lag
//!   along` the response and the speed locus equal the in-process system
//!   with the along-the-flow terms (`session_systems_lag`) byte for byte,
//!   and differ from the x lags'; `--lag` without `--rate-terms` exits 2.
//! - T1333: on b737 (one COMPONENT) `--lag-pairs Wing:Stab,Wing:Fin`
//!   gives the response and the speed locus of the in-process system with
//!   the named pairs' terms (`session_systems_model`) byte for byte,
//!   other than without the pairs; an unknown name exits 1 with the
//!   library's message, `--lag-pairs` without `--rate-terms` exits 2.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::cli::sweep_arg;
use volar_cli::dynamics::{
    CaseSystem, LagModel, Loaded, Outcome, session_systems_lag, session_systems_model,
    session_systems_opts,
};
use volar_dyn::lagterms::with_rate_terms;
use volar_dyn::locus::{
    inputs_locus_with, level_speed_inputs, locus_table, mass_inputs, sweep_inputs,
};
use volar_dyn::response::{gust_response, response_csv, response_csv_degrees, step_response};
use volar_dyn::sysmat::{SysInputs, appmat, ip, sysmat};
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::runs_dir;

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

/// The configuration as the CLI reads it, from the library's readers.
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

fn case_system(path: &Path, approximate: bool, rate_terms: bool) -> CaseSystem {
    let mut out = session_systems_opts(&loaded(path), &[1], approximate, rate_terms).unwrap();
    assert_eq!(out.len(), 1);
    match out.remove(0) {
        (1, Outcome::System(cs)) => *cs,
        (_, o) => panic!("{o:?}"),
    }
}

fn stdout_of(args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty(), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn times(end: f64, dt: f64) -> Vec<f64> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (end / dt).round() as usize;
    #[allow(clippy::cast_precision_loss)]
    (0..=n).map(|k| k as f64 * dt).collect()
}

#[test]
fn responses_use_the_rate_terms() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let cs = case_system(&path, false, true);
    let plain = case_system(&path, false, false);
    assert!(cs.rate_terms.is_some());
    assert!(plain.rate_terms.is_none());
    assert_ne!(cs.system.a, plain.system.a);
    let sys = &cs.system;
    let elevator = loaded(&path)
        .file
        .control_names()
        .iter()
        .position(|c| *c == "elevator")
        .unwrap();
    let mut u = vec![0.0; sys.b[0].len()];
    u[elevator] = 1.0;
    let t = times(10.0, 0.1);
    let want = response_csv(&t, &step_response(&sys.a, &sys.b, &u, &t));
    let args = ["response", p, "--control", "elevator", "--step", "1"];
    let got = stdout_of(&[&args[..], &["--rate-terms"]].concat());
    assert_eq!(got, want);
    assert_ne!(got, stdout_of(&args));

    let t = times(3.0, 0.05);
    let want = response_csv_degrees(&t, &gust_response(&sys.a, [0.0, 0.0, 1.5], &t));
    let got = stdout_of(&[
        "response",
        p,
        "--gust",
        "w",
        "--step",
        "1.5",
        "--time",
        "3",
        "--dt",
        "0.05",
        "--degrees",
        "--rate-terms",
    ]);
    assert_eq!(got, want);

    let ap = case_system(&path, true, true);
    let t = times(10.0, 0.1);
    let want = response_csv(&t, &step_response(&ap.system.a, &ap.system.b, &u, &t));
    let got = stdout_of(&[&args[..], &["--rate-terms", "--approximate"]].concat());
    assert_eq!(got, want);
}

/// The locus of `rows` with the rate terms of `cs`, as SYSMAT (or
/// APPMAT with `cs`'s residuals) builds each row.
fn rate_locus(
    label: &str,
    cs: &CaseSystem,
    rows: &[(f64, SysInputs)],
    approximate: bool,
) -> String {
    let terms = cs.rate_terms.unwrap();
    let r = cs.system.r;
    let rows = inputs_locus_with(rows, |p| {
        let s = if approximate { appmat(p, r) } else { sysmat(p) }?;
        Ok(with_rate_terms(&s, p, &terms).unwrap())
    })
    .unwrap();
    locus_table(label, &rows)
}

#[test]
fn loci_use_the_rate_terms() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let cs = case_system(&path, false, true);
    let inp = &cs.inputs;
    let speeds = sweep_arg("10:30:5").unwrap().values();
    let masses = sweep_arg("0.5:2:4").unwrap().values();
    let speed_rows = sweep_inputs(inp, ip::VEE, &speeds);
    for (args, want) in [
        (
            vec!["locus", p, "--speed", "10:30:5", "--rate-terms"],
            rate_locus("velocity", &cs, &speed_rows, false),
        ),
        (
            vec!["locus", p, "--speed", "10:30:5", "--level", "--rate-terms"],
            rate_locus(
                "velocity",
                &cs,
                &level_speed_inputs(inp, &speeds).unwrap(),
                false,
            ),
        ),
        (
            vec!["locus", p, "--mass", "0.5:2:4", "--rate-terms"],
            rate_locus("mass", &cs, &mass_inputs(inp, &masses), false),
        ),
        (
            vec![
                "locus",
                p,
                "--speed",
                "10:30:5",
                "--rate-terms",
                "--approximate",
            ],
            rate_locus("velocity", &cs, &speed_rows, true),
        ),
    ] {
        let got = stdout_of(&args);
        assert_eq!(got, want, "{args:?}");
        let plain: Vec<&str> = args
            .iter()
            .copied()
            .filter(|a| *a != "--rate-terms")
            .collect();
        assert_ne!(got, stdout_of(&plain), "{args:?}");
    }
}

/// Half a unit of the last printed digit of `x` (`-7.46286`,
/// `0.170250E-01`).
fn half_unit(x: &str) -> f64 {
    let (mantissa, exp) = match x.split_once(['E', 'e']) {
        Some((m, e)) => (m, e.parse::<i32>().unwrap()),
        None => (x, 0),
    };
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len());
    0.5001 * 10f64.powi(exp - i32::try_from(decimals).unwrap())
}

#[test]
fn a_locus_from_the_case_speed_starts_at_the_modes() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let cs = case_system(&path, false, true);
    let v0 = cs.inputs.parval[ip::VEE];
    let modes = stdout_of(&["modes", p, "--rate-terms"]);
    let mut want: Vec<(&str, &str)> = modes
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let t: Vec<&str> = l.split_whitespace().collect();
            (t[1], t[2])
        })
        .collect();
    assert_eq!(want.len(), 8);
    let arg = format!("{v0:e}:{}:2", 2.0 * v0);
    let got = stdout_of(&["locus", p, "--speed", &arg, "--rate-terms"]);
    let row: Vec<f64> = got
        .lines()
        .nth(2)
        .unwrap()
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(row[0], v0);
    assert_eq!(row.len(), 1 + 2 * want.len());
    for k in 0..want.len() {
        let (re, im) = (row[1 + 2 * k], row[2 + 2 * k]);
        // The listing's order is not the locus's: match each eigenvalue.
        let at = want
            .iter()
            .position(|(r, i)| {
                (re - r.parse::<f64>().unwrap()).abs() <= half_unit(r)
                    && (im - i.parse::<f64>().unwrap()).abs() <= half_unit(i)
            })
            .unwrap_or_else(|| panic!("{re} {im} not in {want:?}"));
        want.remove(at);
    }
    assert!(want.is_empty());
}

fn case_system_along(path: &Path) -> CaseSystem {
    let mut out = session_systems_lag(&loaded(path), &[1], false, true, true).unwrap();
    match out.remove(0) {
        (1, Outcome::System(cs)) => *cs,
        (_, o) => panic!("{o:?}"),
    }
}

#[test]
fn lag_along_in_responses_and_loci() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let cs = case_system_along(&path);
    let x = case_system(&path, false, true);
    assert_ne!(cs.rate_terms, x.rate_terms);
    let elevator = loaded(&path)
        .file
        .control_names()
        .iter()
        .position(|c| *c == "elevator")
        .unwrap();
    let mut u = vec![0.0; cs.system.b[0].len()];
    u[elevator] = 1.0;
    let t = times(10.0, 0.1);
    let args = [
        "response",
        p,
        "--control",
        "elevator",
        "--step",
        "1",
        "--rate-terms",
    ];
    let with_x = stdout_of(&args);
    assert_eq!(stdout_of(&[&args[..], &["--lag", "x"]].concat()), with_x);
    let got = stdout_of(&[&args[..], &["--lag", "along"]].concat());
    let want = response_csv(&t, &step_response(&cs.system.a, &cs.system.b, &u, &t));
    assert_eq!(got, want);
    assert_ne!(got, with_x);

    let speeds = sweep_arg("10:30:5").unwrap().values();
    let rows = sweep_inputs(&cs.inputs, ip::VEE, &speeds);
    let args = ["locus", p, "--speed", "10:30:5", "--rate-terms"];
    let with_x = stdout_of(&args);
    assert_eq!(stdout_of(&[&args[..], &["--lag", "x"]].concat()), with_x);
    let got = stdout_of(&[&args[..], &["--lag", "along"]].concat());
    assert_eq!(got, rate_locus("velocity", &cs, &rows, false));
    assert_ne!(got, with_x);

    for cmd in [
        vec!["response", p, "--control", "elevator", "--step", "1"],
        vec!["locus", p, "--speed", "10:30:5"],
    ] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .args([&cmd[..], &["--lag", "along"]].concat())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{cmd:?}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("--rate-terms"));
    }
}

fn case_system_pairs(path: &Path) -> CaseSystem {
    let lag = LagModel::Named(vec![
        ("Wing".to_string(), "Stab".to_string()),
        ("Wing".to_string(), "Fin".to_string()),
    ]);
    let mut out = session_systems_model(&loaded(path), &[1], false, true, &lag).unwrap();
    match out.remove(0) {
        (1, Outcome::System(cs)) => *cs,
        (_, o) => panic!("{o:?}"),
    }
}

#[test]
fn lag_pairs_in_responses_and_loci() {
    let path = sample("b737.avl");
    let p = path.to_str().unwrap();
    let cs = case_system_pairs(&path);
    let x = case_system(&path, false, true);
    assert_ne!(cs.rate_terms, x.rate_terms);
    let elevator = loaded(&path)
        .file
        .control_names()
        .iter()
        .position(|c| *c == "elevator")
        .unwrap();
    let mut u = vec![0.0; cs.system.b[0].len()];
    u[elevator] = 1.0;
    let t = times(10.0, 0.1);
    let args = [
        "response",
        p,
        "--control",
        "elevator",
        "--step",
        "1",
        "--rate-terms",
    ];
    let without = stdout_of(&args);
    let pairs = ["--lag-pairs", "Wing:Stab,Wing:Fin"];
    let got = stdout_of(&[&args[..], &pairs].concat());
    let want = response_csv(&t, &step_response(&cs.system.a, &cs.system.b, &u, &t));
    assert_eq!(got, want);
    assert_ne!(got, without);

    let speeds = sweep_arg("200:300:25").unwrap().values();
    let rows = sweep_inputs(&cs.inputs, ip::VEE, &speeds);
    let args = ["locus", p, "--speed", "200:300:25", "--rate-terms"];
    let without = stdout_of(&args);
    let got = stdout_of(&[&args[..], &pairs].concat());
    assert_eq!(got, rate_locus("velocity", &cs, &rows, false));
    assert_ne!(got, without);

    for cmd in [
        vec!["response", p, "--control", "elevator", "--step", "1"],
        vec!["locus", p, "--speed", "200:300:25"],
    ] {
        let run = |extra: &[&str]| {
            Command::cargo_bin("volar")
                .unwrap()
                .args([&cmd[..], extra].concat())
                .output()
                .unwrap()
        };
        let out = run(&pairs);
        assert_eq!(out.status.code(), Some(2), "{cmd:?}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("--rate-terms"));
        let out = run(&["--rate-terms", "--lag-pairs", "Wing:Tail"]);
        assert_eq!(out.status.code(), Some(1), "{cmd:?}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!(
                "volar {}: --lag-pairs: {p} has no surface named \"Tail\" \
                 (its surfaces: Wing, Stab, Fin, Fuselage H, Fuselage V Bottom, Fuselage V Top, Nacelle)\n",
                cmd[0]
            )
        );
    }
}
