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
    Damper, doublet_response, gust_inputs, gust_response, response_csv, response_csv_degrees,
    step_response,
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

/// T3355: `--damper` is `volar_dyn::response::Damper` with the gain per degree
/// or per radian, `--washout` its filter and `--servo` (T3361) its lag, for a gust, a step and a doublet; a
/// gain of zero is the command without it, bit for bit.
#[test]
fn a_damper_at_work_matches_the_library() {
    for (file, control, state, name) in [
        ("bd.avl", "rudder", 6, "r"),
        ("supra.avl", "elevator", 2, "q"),
    ] {
        let path = sample(file);
        let p = path.to_str().unwrap();
        let sys = system(&path, 1);
        let column = control_index(&path, control);
        let mut own = vec![0.0; sys.b[0].len()];
        own[column] = -2.0;
        let gust = gust_inputs(&sys.a);
        let t = times(4.0, 0.1);
        let plant = (&sys.a, &sys.b[..]);
        let base = ["response", p, "--time", "4", "-q", "--step", "-2"];
        let arg = |gain: f64| format!("{control}:{name}={gain}");
        for (input, columns, u, half) in [
            (&["--gust", "v"][..], &gust, &[0.0, -2.0, 0.0][..], None),
            (&["--gust", "w"][..], &gust, &[0.0, 0.0, -2.0][..], None),
            (&["--control", control][..], &sys.b, &own[..], None),
            (
                &["--control", control, "--doublet", "0.5"][..],
                &sys.b,
                &own[..],
                Some(0.5),
            ),
        ] {
            let args = [&base[..], input].concat();
            // T3359: with a last column for the damper's own movement.
            let with = |csv: &str, moved: &[f64]| {
                let last = std::iter::once("damper".to_string());
                let last = last.chain(moved.iter().map(|&m| volar_io::text::csv_number(m)));
                let lines = csv.lines().zip(last).map(|(l, m)| format!("{l},{m}\n"));
                lines.collect::<String>()
            };
            let zero = stdout_of(&[&args[..], &["--damper", &arg(0.0)]].concat());
            assert_eq!(
                zero,
                with(&stdout_of(&args), &[0.0; 41]),
                "{file} {input:?}"
            );
            for (washout, servo, degrees) in [
                (None, None, false),
                (Some(1.5), None, false),
                (Some(1.5), None, true),
                (None, Some(0.2), true),
                (Some(1.5), Some(0.2), false),
            ] {
                let gain = -0.25;
                let arg = arg(gain);
                let mut args = [&args[..], &["--damper", &arg]].concat();
                if washout.is_some() {
                    args.extend(["--washout", "1.5"]);
                }
                if servo.is_some() {
                    args.extend(["--servo", "0.2"]);
                }
                if degrees {
                    args.push("--degrees");
                }
                let d = Damper {
                    state,
                    control: column,
                    gain: if degrees { gain.to_degrees() } else { gain },
                    washout,
                    servo,
                };
                let x = d.response(plant, (columns, u), half, &t);
                let want = match degrees {
                    true => response_csv_degrees(&t, &x.states),
                    false => response_csv(&t, &x.states),
                };
                let want = with(&want, &x.moved);
                let got = stdout_of(&args);
                assert_eq!(got, want, "{args:?}");
                assert_ne!(got, zero, "{args:?}");
            }
        }
    }
}

/// T3355: long after a gust what is left of it goes as the closed loop's least
/// damped mode that `volar bode --loop` gives, with the filter and without.
#[test]
fn a_damped_tail_goes_as_the_closed_loop() {
    let path = sample("bd.avl");
    let p = path.to_str().unwrap();
    for (gain, lags, after) in [
        ("-20", &[][..], 12.0),
        ("-5", &["--washout", "1"], 50.0),
        ("-5", &[], 30.0),
        ("20", &[], 40.0),
        ("-20", &["--washout", "1"], 60.0),
        // T3361: a servo's lag.
        ("-20", &["--servo", "0.3"], 20.0),
        ("-20", &["--washout", "1", "--servo", "0.3"], 60.0),
    ] {
        let feedback = format!("r={gain}");
        let bode = ["bode", p, "--control", "rudder", "-q", "--loop", &feedback];
        let said = stdout_of(&[&bode[..], lags].concat());
        let last = said.lines().last().unwrap();
        let mode: Vec<f64> = (last.strip_prefix("closed_loop,").unwrap().split(','))
            .map(|x| x.parse().unwrap())
            .collect();
        let (im, re) = (mode[0], mode[1]);
        let damper = format!("rudder:r={gain}");
        let end = format!("{}", after + 1.0);
        let base = ["response", p, "--gust", "v", "--step", "1", "-q", "--dt"];
        let more = ["0.5", "--time", &end, "--damper", &damper];
        let said = stdout_of(&[&base[..], &more, lags].concat());
        let rows: Vec<Vec<f64>> = (said.lines().skip(1))
            .map(|l| l.split(',').map(|x| x.parse().unwrap()).collect())
            .collect();
        let [a, b, c] = &rows[rows.len() - 3..] else {
            unreachable!()
        };
        assert_eq!((a[0], c[0]), (after, after + 1.0));
        let grow = (re * 0.5).exp();
        for state in ["p", "r"] {
            let i = 1 + ["u", "w", "q", "theta", "v", "p", "r"]
                .iter()
                .position(|s| *s == state)
                .unwrap();
            // Of any e^(re t) cos(im t + phase), halves of a second apart.
            let next = 2.0 * grow * (im * 0.5).cos() * b[i] - grow * grow * a[i];
            let size = a[i].abs().max(b[i].abs()).max(c[i].abs());
            let off = (c[i] - next).abs() / size;
            println!("{gain} {lags:?} {state}: {re} {im} off {off:e}");
            assert!(size > 0.0 && off <= 1e-6, "{gain} {lags:?}: {off:e}");
        }
    }
}

/// T3355: what `--damper` refuses.
#[test]
fn a_bad_damper_gets_exact_messages() {
    let path = sample("bd.avl");
    let p = path.to_str().unwrap();
    let base = ["response", p, "--gust", "v", "--step", "1", "-q"];
    let says = |args: &[&str], code: i32| -> String {
        let out = volar(&[&base[..], args].concat());
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    assert_eq!(
        says(&["--damper", "flap:r=1"], 1),
        format!(
            "volar response: --damper: {p} has no control named \"flap\" (its controls: \
             elevator, rudder)\n"
        )
    );
    for (degrees, state) in [(&[][..], "q"), (&["--degrees"][..], "q_deg")] {
        assert_eq!(
            says(&[&["--damper", "rudder:q=-1"], degrees].concat(), 1),
            format!(
                "volar response: {p}: --damper: the control \"rudder\" does not move {state}, \
                 so there is no loop\n"
            )
        );
    }
    let must = "must be CONTROL:STATE=GAIN";
    let states = "u, w, q, theta, v, p, r, phi, x, y, z, psi";
    for (given, why) in [
        ("rudder", ", such as rudder:r=-20".to_string()),
        ("r=2", ", such as rudder:r=-20".into()),
        ("rudder:r", ", such as rudder:r=-20".into()),
        (":r=2", ": the control's name is missing".into()),
        ("rudder:r_deg=2", format!(": \"r_deg\" is none of {states}")),
        ("rudder:=2", format!(": \"\" is none of {states}")),
        ("rudder:r=", ": \"\" is not a finite number".into()),
        ("rudder:r=inf", ": \"inf\" is not a finite number".into()),
    ] {
        let said = says(&["--damper", given], 2);
        let want = format!(
            "error: invalid value '{given}' for '--damper <CONTROL:STATE=GAIN>': {must}{why}\n"
        );
        assert!(said.starts_with(&want), "{said}");
    }
    let alone = says(&["--washout", "2"], 2);
    assert!(
        alone.contains("  --damper <CONTROL:STATE=GAIN>\n"),
        "{alone}"
    );
    let zero = says(&["--damper", "rudder:r=1", "--washout", "0"], 2);
    assert!(
        zero.contains("invalid value '0' for '--washout <T>'"),
        "{zero}"
    );
}
