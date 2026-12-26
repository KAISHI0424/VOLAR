//! T3177: OPER's force options in the commands that build a run case's
//! system: `volar modes`, `response`, `bode` and `locus` with
//! `--trailing-legs`, `--no-profile-drag` and `--body-velocity`.
//!
//! - `volar modes` gives the eigenvalues MODE's `N` printed in sessions with
//!   each option switched in OPER (tests/data/force-options), to the printed
//!   digits, and not without the option.
//! - `volar locus` at gain 0 has those eigenvalues too, and `volar response`
//!   and `volar bode` give the library's responses of that system.
//! - The rate terms and the polar trims keep the options.
//! - The note, the JSON's `force_options`, and what is refused.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_aero::{AxisOptions, ForceOptions, NearField, Prepared, Session, case_constraints};
use volar_cli::dynamics::{CaseSystem, Outcome, session_systems_opts};
use volar_cli::modes_json::load_quiet;
use volar_dyn::lagterms::RateTerms;
use volar_dyn::response::{bode, response_csv, step_response};
use volar_testdata::{runs_dir, workspace_root};

const LEGS: &str = "--trailing-legs";
const NO_DRAG: &str = "--no-profile-drag";
const BODY: &str = "--body-velocity";

/// Each recorded session: its name, the sample and the option it has on.
const SESSIONS: [(&str, &str, &str); 3] = [
    ("plane-trim", "plane", LEGS),
    ("plane-nodrag", "plane", NO_DRAG),
    ("bd-body", "bd", BODY),
];

fn data(name: &str) -> PathBuf {
    workspace_root().join("tests/data/force-options").join(name)
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// The program's standard output and error, exit code 0.
fn texts(dir: &Path, args: &[&str]) -> (String, String) {
    let out = volar(dir, args);
    let [o, e] = [out.stdout, out.stderr].map(|b| String::from_utf8(b).unwrap());
    assert_eq!(out.status.code(), Some(0), "{args:?}: {e}");
    (o, e)
}

fn json_of(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&texts(dir, args).0).unwrap()
}

/// A folder with the files session `name` was recorded with.
fn folder(test: &str, name: &str, sample: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-cli-force-dynamics-{test}-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let from = entry.unwrap().path();
        let file = from.file_name().unwrap().to_str().unwrap();
        if file.starts_with(&format!("{sample}.")) || file.ends_with(".dat") {
            std::fs::copy(&from, dir.join(file)).unwrap();
        }
    }
    if name == "plane-nodrag" {
        std::fs::copy(data("plane-cdcl.avl"), dir.join("plane.avl")).unwrap();
    }
    dir
}

/// A number as AVL's `G12.6` shows it: six significant digits.
fn six(x: f64) -> String {
    format!("{x:.5e}")
}

/// The eigenvalues of a case, sorted, with six digits each.
fn sorted(mut values: Vec<(f64, f64)>) -> Vec<(String, String)> {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    values
        .into_iter()
        .map(|(re, im)| (six(re), six(im)))
        .collect()
}

/// The eigenvalues the log's MODE prints, `  mode N:  RE  IM`, by run case.
fn recorded(name: &str) -> Vec<Vec<(f64, f64)>> {
    let log = std::fs::read(data(&format!("{name}.log"))).unwrap();
    let log = String::from_utf8_lossy(&log).into_owned();
    let mut cases: Vec<Vec<(f64, f64)>> = Vec::new();
    for line in log.lines() {
        let Some(rest) = line.strip_prefix("  mode ") else {
            continue;
        };
        let (number, values) = rest.split_once(':').unwrap();
        let v: Vec<f64> = values
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        if number.trim() == "1" {
            cases.push(Vec::new());
        }
        cases.last_mut().unwrap().push((v[0], v[1]));
    }
    cases
}

/// A case's eigenvalues in `volar modes --json`'s object, without zeros.
fn eigenvalues(case: &Value) -> Vec<(f64, f64)> {
    let list = case["eigenvalues"].as_array().unwrap();
    list.iter()
        .map(|e| (e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()))
        .collect()
}

#[test]
fn modes_are_avls_with_the_options_switched() {
    for (name, sample, option) in SESSIONS {
        let dir = folder("modes", name, sample);
        let avl = format!("{sample}.avl");
        let want = recorded(name);
        assert_eq!(want.len(), if sample == "bd" { 7 } else { 1 }, "{name}");
        let with = json_of(&dir, &["modes", &avl, "-q", "--json", option]);
        let without = json_of(&dir, &["modes", &avl, "-q", "--json"]);
        let of = |v: &Value| -> Vec<_> {
            let cases = v["cases"].as_array().unwrap();
            cases.iter().map(|c| sorted(eigenvalues(c))).collect()
        };
        let want: Vec<_> = want.into_iter().map(sorted).collect();
        assert_eq!(of(&with), want, "{name}");
        for (k, (a, b)) in of(&without).iter().zip(&want).enumerate() {
            assert_ne!(a, b, "{name} case {}", k + 1);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// A gain sweep's first row, gain 0, is the case's own system.
#[test]
fn a_locus_starts_at_the_modes_of_volar_modes() {
    for (name, sample, option) in SESSIONS {
        let dir = folder("locus", name, sample);
        let avl = format!("{sample}.avl");
        let modes = json_of(&dir, &["modes", &avl, "-q", "--json", option]);
        let modes = sorted(eigenvalues(&modes["cases"][0]));
        let first_row = |options: &[&str]| {
            let args = ["locus", &avl, "--control", "elevator", "--loop", "q=0:1:2"];
            let text = texts(&dir, &[&args[..], &["-q"], options].concat()).0;
            let row = text.lines().find(|l| !l.starts_with('#')).unwrap();
            let v: Vec<f64> = row.split_whitespace().map(|x| x.parse().unwrap()).collect();
            assert_eq!(v[0], 0.0);
            let values = v[1..].as_chunks::<2>().0.iter().map(|c| (c[0], c[1]));
            sorted(values.filter(|&(re, im)| (re, im) != (0.0, 0.0)).collect())
        };
        assert_eq!(first_row(&[option]), modes, "{name}");
        assert_ne!(first_row(&[]), modes, "{name}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// `volar_cli::dynamics`' own case 1 of the files in `dir`, with `forces`.
fn library_case(avl: &Path, forces: ForceOptions, rate_terms: bool) -> CaseSystem {
    let mut l = load_quiet(avl, "modes").unwrap();
    l.forces = forces;
    match session_systems_opts(&l, &[1], false, rate_terms)
        .unwrap()
        .remove(0)
        .1
    {
        Outcome::System(cs) => *cs,
        Outcome::Skipped(lines) => panic!("{lines:?}"),
    }
}

fn options(option: &str) -> ForceOptions {
    let mut o = ForceOptions::default();
    match option {
        LEGS => o.trailing_legs = true,
        NO_DRAG => o.viscous = false,
        _ => o.near_field = NearField::Total,
    }
    o
}

/// Every number of the time and frequency responses is the library's for
/// the system whose modes are AVL's.
#[test]
fn responses_are_of_that_system() {
    for (name, sample, option) in SESSIONS {
        let dir = folder("response", name, sample);
        let avl = format!("{sample}.avl");
        let sys = library_case(&dir.join(&avl), options(option), false).system;
        let file = load_quiet(&dir.join(&avl), "modes").unwrap().file;
        let names = file.control_names();
        let column = names.iter().position(|c| *c == "elevator").unwrap();
        let mut u = vec![0.0; sys.b[0].len()];
        u[column] = 1.0;
        let times: Vec<f64> = (0..=20).map(|k| f64::from(k) * 0.1).collect();
        let want = response_csv(&times, &step_response(&sys.a, &sys.b, &u, &times));
        let step = [
            "response",
            &avl,
            "-q",
            "--control",
            "elevator",
            "--step",
            "1",
        ];
        let step = [&step[..], &["--time", "2"]].concat();
        assert_eq!(
            texts(&dir, &[&step[..], &[option]].concat()).0,
            want,
            "{name}"
        );
        assert_ne!(texts(&dir, &step).0, want, "{name}");

        let q = 2;
        let w = [0.5, 5.0];
        let args = ["bode", &avl, "-q", "--control", "elevator"];
        let args = [&args[..], &["--frequency", "0.5:5:2", "--json", option]].concat();
        let v = json_of(&dir, &args);
        for (k, p) in bode(&sys.a, &sys.b, q, column, &w).iter().enumerate() {
            assert_eq!(v["series"]["q_gain"][k], json!(p.gain), "{name}");
            assert_eq!(v["series"]["q_phase"][k], json!(p.phase_deg), "{name}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// `--rate-terms` takes its lagged forces with the options too.
#[test]
fn the_rate_terms_keep_the_options() {
    for (name, sample, option) in SESSIONS {
        let dir = folder("lag", name, sample);
        let avl = dir.join(format!("{sample}.avl"));
        let l = load_quiet(&avl, "modes").unwrap();
        let deldes = vec![0.0; l.mesh.n_designs];
        let mut session = Session::new();
        session.set_force_options(options(option));
        let c = case_constraints(&l.run, &l.file.header, l.mesh.n_controls, 0).unwrap();
        let axes = AxisOptions::default();
        let t = session
            .exec(&l.file, &l.mesh, &c, &deldes, 20, axes)
            .unwrap();
        let p = &t.point;
        let terms = |o| {
            let prep = Prepared::new(&l.file, &l.mesh, p.mach, p.xyz_ref, p.xyz_ref)
                .unwrap()
                .with_force_options(o);
            volar_aero::lag::rate_terms(&prep, &l.file, &l.mesh, p, &deldes).unwrap()
        };
        let ours = library_case(&avl, options(option), true)
            .rate_terms
            .unwrap();
        let flat = |t: &RateTerms| [t.cf_alpha, t.cm_alpha, t.cf_beta, t.cm_beta].concat();
        let want = flat(&terms(options(option)));
        let peak = want.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        for (a, b) in flat(&ours).iter().zip(&want) {
            assert!((a - b).abs() <= 1e-10 * peak, "{name}: {a} {b}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// With section polars each case is trimmed as `volar trim` trims it with
/// the same options: in a yaw rate, where the trailing legs carry forces.
#[test]
fn a_polar_trim_keeps_the_options() {
    let dir = folder("polars", "test", "test");
    let polars = workspace_root().join("tests/data/polars");
    for f in [
        "test.polars",
        "root.csv",
        "tip.csv",
        "test.run",
        "test.mass",
    ] {
        if polars.join(f).exists() {
            std::fs::copy(polars.join(f), dir.join(f)).unwrap();
        }
    }
    let state = |command: &str, options: &[&str]| {
        let args = [command, "test.avl", "--polars", "test.polars", "--json"];
        let args = [&args[..], &["-q", "--cl", "0.6"], options].concat();
        json_of(&dir, &args)["cases"][0].clone()
    };
    let alphas = [&[][..], &[LEGS], &[BODY, LEGS]].map(|options| {
        let trimmed = state("trim", options)["state"]["alpha"].as_f64().unwrap();
        let modes = state("modes", options)["state"]["alpha"].as_f64().unwrap();
        assert!((trimmed - modes).abs() < 1e-11, "{trimmed} {modes}");
        modes
    });
    // The legs of the tapered wing lift a little; there is no body.
    assert!((alphas[0] - alphas[1]).abs() > 1e-6, "{alphas:?}");
    assert_eq!(alphas[1], alphas[2]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_note_and_the_json_name_what_is_switched() {
    let dir = folder("note", "plane-trim", "plane");
    let commands = [
        &["modes"][..],
        &["response", "--control", "elevator", "--step", "1"],
        &["bode", "--control", "elevator"],
        &["locus", "--speed", "20:30:2"],
    ];
    for command in commands {
        let args = |options: &[&str]| {
            let mut a = command.to_vec();
            a.insert(1, "plane.avl");
            a.extend(options);
            texts(&dir, &a)
        };
        let of = |v: Value| match command[0] {
            "modes" => v["cases"][0].get("force_options").cloned(),
            _ => v.get("force_options").cloned(),
        };
        let name = command[0];
        for (options, words, want) in [
            (
                &[LEGS][..],
                "the trailing legs' forces (OPER's option T)",
                (true, true, false),
            ),
            (&[NO_DRAG], "no profile drag (V)", (false, false, false)),
            (
                &[BODY, NO_DRAG],
                "no profile drag (V), the bodies' velocity at the bound legs (N)",
                (false, false, true),
            ),
        ] {
            let (out, err) = args(&[options, &["--json"]].concat());
            assert_eq!(
                err,
                format!("volar {name}: note: with {words}\n"),
                "{options:?}"
            );
            let (legs, drag, body) = want;
            let want = json!({"trailing_legs": legs, "profile_drag": drag, "body_velocity": body});
            assert_eq!(of(serde_json::from_str(&out).unwrap()), Some(want));
            assert_eq!(args(&[options, &["-q"]].concat()).1, "", "{name}");
        }
        let (out, err) = args(&["--json"]);
        assert_eq!(err, "", "{name}");
        assert_eq!(of(serde_json::from_str(&out).unwrap()), None, "{name}");
        let refused = [command, &["--polars", "p.polars", NO_DRAG, "plane.avl"]].concat();
        let out = volar(&dir, &refused);
        assert_eq!(out.status.code(), Some(2), "{name}");
        assert!(out.stdout.is_empty(), "{name}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
