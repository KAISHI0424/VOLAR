//! T881: `volar response FILE.avl` writes, byte for byte, the CSV of
//! `volar_dyn::response` (step, doublet, gust; radians or degrees) for the
//! system `volar_cli::dynamics::session_systems` builds (the one `volar
//! modes` prints the eigenvalues of), and refuses bad input with exact
//! messages.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::dynamics::{Loaded, Outcome, session_systems};
use volar_dyn::StateSpace;
use volar_dyn::response::{
    doublet_response, gust_response, response_csv, response_csv_degrees, step_response,
};
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::runs_dir;

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

/// The configuration as `volar response` reads it, built here from the
/// library's own readers.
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

fn system(path: &Path, case: usize) -> StateSpace {
    let l = loaded(path);
    let mut out = session_systems(&l, &[case]).unwrap();
    assert_eq!(out.len(), 1);
    match out.remove(0) {
        (c, Outcome::System(cs)) => {
            assert_eq!(c, case);
            cs.system
        }
        (_, Outcome::Skipped(lines)) => panic!("{lines:?}"),
    }
}

fn times(end: f64, dt: f64) -> Vec<f64> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (end / dt).round() as usize;
    #[allow(clippy::cast_precision_loss)]
    (0..=n).map(|k| k as f64 * dt).collect()
}

fn volar(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .args(args)
        .output()
        .unwrap()
}

fn stdout_of(args: &[&str]) -> String {
    let out = volar(args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn control_index(path: &Path, name: &str) -> usize {
    loaded(path)
        .file
        .control_names()
        .iter()
        .position(|c| *c == name)
        .unwrap()
}

#[test]
fn control_steps_match_the_library() {
    for (file, control, step) in [
        ("plane.avl", "elevator", 1.0),
        ("plane.avl", "aileron", -2.5),
        ("plane.avl", "rudder", 3.0),
        ("b737.avl", "elevator", -1.0),
    ] {
        let path = sample(file);
        let sys = system(&path, 1);
        let mut u = vec![0.0; sys.b[0].len()];
        u[control_index(&path, control)] = step;
        // The defaults: 10 seconds in steps of 0.1.
        let t = times(10.0, 0.1);
        assert_eq!(t.len(), 101);
        let want = response_csv(&t, &step_response(&sys.a, &sys.b, &u, &t));
        let p = path.to_str().unwrap();
        let got = stdout_of(&[
            "response",
            p,
            "--control",
            control,
            "--step",
            &step.to_string(),
        ]);
        assert_eq!(got, want, "{file} {control}");
        assert_eq!(got.lines().count(), 102);
        // From rest: the first row is all zeros; the control moves the
        // aircraft at once.
        assert_eq!(got.lines().nth(1).unwrap(), "0,0,0,0,0,0,0,0,0,0,0,0,0");
        assert_ne!(got.lines().nth(2), got.lines().nth(1));
    }
}

#[test]
fn doublets_gusts_and_degrees_match_the_library() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let sys = system(&path, 1);
    let mut u = vec![0.0; sys.b[0].len()];
    u[control_index(&path, "aileron")] = 2.0;
    let t = times(3.0, 0.05);
    assert_eq!(t.len(), 61);
    let want = response_csv(&t, &doublet_response(&sys.a, &sys.b, &u, 0.5, &t));
    let got = stdout_of(&[
        "response",
        p,
        "--control",
        "aileron",
        "--step",
        "2",
        "--doublet",
        "0.5",
        "--time",
        "3",
        "--dt",
        "0.05",
    ]);
    assert_eq!(got, want);

    for (axis, i) in [("u", 0), ("v", 1), ("w", 2)] {
        let mut g = [0.0; 3];
        g[i] = -1.5;
        let t = times(2.0, 0.25);
        let states = gust_response(&sys.a, g, &t);
        for (degrees, want) in [
            (false, response_csv(&t, &states)),
            (true, response_csv_degrees(&t, &states)),
        ] {
            let mut args = vec![
                "response", p, "--gust", axis, "--step", "-1.5", "--time", "2", "--dt", "0.25",
            ];
            if degrees {
                args.push("--degrees");
            }
            assert_eq!(stdout_of(&args), want, "{axis} {degrees}");
        }
    }
}

#[test]
fn the_response_is_linear_in_the_step() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let read = |step: &str| -> Vec<Vec<f64>> {
        stdout_of(&[
            "response",
            p,
            "--control",
            "elevator",
            "--step",
            step,
            "--time",
            "5",
        ])
        .lines()
        .skip(1)
        .map(|l| l.split(',').map(|x| x.parse().unwrap()).collect())
        .collect()
    };
    let (one, three) = (read("1"), read("-3"));
    assert_eq!(one.len(), 51);
    for (a, b) in one.iter().zip(&three) {
        assert_eq!(a[0], b[0]);
        let peak = a[1..].iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        for (x, y) in a[1..].iter().zip(&b[1..]) {
            assert!((y + 3.0 * x).abs() <= 1e-12 * peak.max(1e-300), "{x} {y}");
        }
    }
}

#[test]
fn bad_input_gets_exact_messages() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let out = volar(&["response", p, "--control", "flap", "--step", "1"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "volar response: {p} has no control named \"flap\" (its controls: aileron, \
             elevator, rudder)\n"
        )
    );

    let out = volar(&["response", p, "--case", "2", "--gust", "w", "--step", "1"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let run = companion_path(&path, "run");
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!("volar response: {} has 1 run case, not 2\n", run.display())
    );

    for (args, needle) in [
        (
            vec!["response", p, "--step", "1"],
            "error: the following required arguments were not provided:
  <--control <NAME>|--gust <AXIS>>

Usage: volar response",
        ),
        (
            vec!["response", p],
            "error: the following required arguments were not provided:
  --step <SIZE>
  <--control <NAME>|--gust <AXIS>>

Usage: volar response",
        ),
        (
            vec!["response", p, "--control", "elevator"],
            "error: the following required arguments were not provided:
  --step <SIZE>

Usage: volar response",
        ),
        (
            vec![
                "response",
                p,
                "--control",
                "elevator",
                "--gust",
                "w",
                "--step",
                "1",
            ],
            "the argument '--control <NAME>' cannot be used with '--gust <AXIS>'",
        ),
        (
            vec![
                "response",
                p,
                "--gust",
                "w",
                "--step",
                "1",
                "--doublet",
                "1",
            ],
            "the argument '--gust <AXIS>' cannot be used with '--doublet <HALF>'",
        ),
        (
            vec!["response", p, "--gust", "x", "--step", "1"],
            "invalid value 'x' for '--gust <AXIS>'",
        ),
        (
            vec!["response", p, "--gust", "w", "--step", "nan"],
            "must be a finite number",
        ),
        (
            vec!["response", p, "--gust", "w", "--step", "1", "--dt", "0"],
            "must be a finite number above zero",
        ),
        (
            vec!["response", p, "--gust", "w", "--step", "1", "--time=-1"],
            "must be a finite number above zero",
        ),
        (
            vec![
                "response",
                p,
                "--control",
                "elevator",
                "--step",
                "1",
                "--doublet",
                "inf",
            ],
            "must be a finite number above zero",
        ),
        (
            vec!["response", p, "--gust", "w", "--step", "1", "--case", "0"],
            "must be a whole number from 1 up",
        ),
    ] {
        let out = volar(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains(needle), "{args:?}: {err}");
    }

    // A missing file.
    let out = volar(&["response", "no-such.avl", "--gust", "w", "--step", "1"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("volar response: can't read no-such.avl: "),
    );
}
