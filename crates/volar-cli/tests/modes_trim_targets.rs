//! T1663: `volar modes` takes `volar trim`'s targets (`--cl`, `--velocity`,
//! `--cm-zero`, `--roll-zero`, `--yaw-zero`; T3314: `--cg`).
//!
//! - `--cl X` and `--cm-zero`, `--yaw-zero CONTROL` equal `volar modes` on
//!   a copy of the `.run` file whose lines set those targets, byte for
//!   byte, text and JSON (both sides run the same code, so on every
//!   system).
//! - `--velocity V`: the trimmed state is `volar trim --velocity V`'s (to
//!   1e-12), the velocity is V, and the eigenvalues equal `volar modes
//!   --run` on a copy of the `.run` file written (`write_run`, 6 digits)
//!   after `volar trim`'s own edit (`volar_cli::trim_edit::edit_case`) to
//!   1e-6 of their peak; the modes change.
//! - Errors as `volar trim`'s: an unknown control, the same control twice;
//!   clap: `--velocity` with `--cl` or `--animate`, a velocity not above
//!   zero.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::runs_dir;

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

fn ok(out: &Output, what: &str) {
    assert_eq!(out.status.code(), Some(0), "{what}: {}", text(&out.stderr));
}

/// A copy of the sample folder (its `.run` files with LF line ends) with
/// each `from` in the run cases `cases` (from 1) of `name`'s `.run` file
/// replaced by `to`; `count` must match. `volar modes` edits only the
/// cases asked for, and the session's earlier cases start the later ones'
/// Newton loops, so only those cases may change.
fn edited_copy(name: &str, cases: &[usize], edits: &[(&str, &str, usize)], tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-modes-targets-{}-{tag}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
    }
    let path = d.join(format!("{name}.run"));
    // Windows checks the samples out with CRLF line ends.
    let mut run = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    // Each case's block starts with "Run case  N:".
    let starts: Vec<usize> = run.match_indices(" Run case ").map(|(i, _)| i).collect();
    let mut blocks: Vec<String> = Vec::new();
    let mut last = 0;
    for &i in &starts {
        blocks.push(run[last..i].to_string());
        last = i;
    }
    blocks.push(run[last..].to_string());
    for (from, to, count) in edits {
        let mut seen = 0;
        for &c in cases {
            seen += blocks[c].matches(from).count();
            blocks[c] = blocks[c].replace(from, to);
        }
        assert_eq!(seen, *count, "{name}: {from:?}");
    }
    run = blocks.concat();
    std::fs::write(&path, run).unwrap();
    d
}

/// `volar modes` text and `--json` of `args` in `dir`.
fn both(dir: &Path, args: &[&str], what: &str) -> (Vec<u8>, Vec<u8>) {
    let t = volar(dir, args);
    ok(&t, what);
    let mut j_args = args.to_vec();
    j_args.push("--json");
    let j = volar(dir, &j_args);
    ok(&j, &format!("{what} --json"));
    (t.stdout, j.stdout)
}

const ALPHA_CL: &str = " alpha        ->  CL          =  0.700000    ";
const ALPHA_CL_5: &str = " alpha        ->  CL          =  0.500000    ";
const ELEVATOR_CM: &str = " elevator     ->  Cm pitchmom =   0.00000    ";
const ELEVATOR_SET: &str = " elevator     ->  elevator    =   0.00000    ";
const RUDDER_CN: &str = " rudder       ->  Cn yaw  mom =   0.00000    ";
const RUDDER_SET: &str = " rudder       ->  rudder      =   0.00000    ";

#[test]
fn cl_equals_the_run_file_line() {
    let copy = edited_copy("bd", &[2], &[(ALPHA_CL, ALPHA_CL_5, 1)], "cl");
    let dir = runs_dir();
    let ours = both(
        &dir,
        &["modes", "bd.avl", "-q", "--case", "2", "--cl", "0.5"],
        "--cl",
    );
    let file = both(&copy, &["modes", "bd.avl", "-q", "--case", "2"], "copy");
    assert!(ours.0 == file.0, "bd --cl 0.5 text");
    assert!(ours.1 == file.1, "bd --cl 0.5 json");
    let sample = both(&dir, &["modes", "bd.avl", "-q", "--case", "2"], "bd");
    assert!(ours.0 != sample.0, "--cl 0.5 changes the modes");
}

/// T3314: `--cg` for cases 1 and 3 of bd's session, with and without its
/// first case, whose place the bodies' part of the rate derivatives keeps.
#[test]
fn a_place_of_the_weight_equals_the_run_file_line() {
    const PLACE: &str = " X_cg      =   3.40000 ";
    const MOVED: &str = " X_cg      =   4.75000 ";
    let dir = runs_dir();
    for (cases, list) in [(&[1, 3][..], "1,3"), (&[3], "3")] {
        let copy = edited_copy("bd", cases, &[(PLACE, MOVED, cases.len())], list);
        for more in [&[][..], &["--rate-terms"], &["--fresh"]] {
            let args = [&["modes", "bd.avl", "-q", "--case", list], more].concat();
            let file = both(&copy, &args, "copy");
            let sample = both(&dir, &args, "bd");
            let ours = both(&dir, &[&args[..], &["--cg", "4.75"]].concat(), "--cg");
            assert!(ours.0 == file.0, "bd {list} {more:?} text");
            assert!(ours.1 == file.1, "bd {list} {more:?} json");
            assert!(ours.0 != sample.0, "bd {list} {more:?}: no change");
        }
        std::fs::remove_dir_all(copy).unwrap();
    }
    // Not with a viewer's frames, whose session is one of its own.
    let out = volar(&dir, &["modes", "bd.avl", "--cg", "4", "--animate", "x"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("cannot be used with"));
}

#[test]
fn zero_moment_controls_equal_the_run_file_lines() {
    let dir = runs_dir();
    let copy = edited_copy(
        "bd",
        &[1, 2],
        &[(ELEVATOR_CM, ELEVATOR_SET, 2), (RUDDER_CN, RUDDER_SET, 2)],
        "zero",
    );
    let sample = both(&dir, &["modes", "bd.avl", "-q", "--case", "1,2"], "bd");
    let args = [
        "modes",
        "bd.avl",
        "-q",
        "--case",
        "1,2",
        "--cm-zero",
        "elevator",
        "--yaw-zero",
        "rudder",
    ];
    let ours = both(&copy, &args, "zero moments");
    assert!(ours.0 == sample.0, "bd --cm-zero/--yaw-zero text");
    assert!(ours.1 == sample.1, "bd --cm-zero/--yaw-zero json");
    // The copy without the options differs (the controls set directly).
    let plain = both(&copy, &["modes", "bd.avl", "-q", "--case", "1,2"], "copy");
    assert!(plain.0 != sample.0, "the copy's own modes differ");
}

#[test]
fn velocity_equals_the_edited_run_file() {
    use volar_io::mass::read_mass_file;
    use volar_io::run::mass::MassValues;
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunTables, read_run_bytes};
    use volar_io::run::tables::UnitNames;

    let dir = runs_dir();
    let copy = edited_copy("bd", &[], &[], "velocity");
    // volar trim's edit of case 2 for --velocity 7, written as a .run file.
    let avl = std::fs::read(dir.join("bd.avl")).unwrap();
    let file = volar_geom::input::load_avl_bytes(&avl, &dir).unwrap();
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let run = std::fs::read(copy.join("bd.run")).unwrap();
    let report = read_run_bytes(&run, &RunNames::new(&controls), &mut tables);
    assert!(report.error.is_none());
    let mass_file = read_mass_file(&dir.join("bd.mass")).ok();
    let mass = MassValues::from_file(mass_file.as_ref());
    let r = volar_aero::references(&file.header);
    let refs = volar_io::run::flight::FlightReferences {
        sref: r.sref,
        cref: r.cref,
        bref: r.bref,
    };
    let t = volar_cli::trim_edit::TrimTargets {
        velocity: Some(7.0),
        ..Default::default()
    };
    volar_cli::trim_edit::edit_case(&mut tables, 2, &t, refs, &mass);
    let units = mass_file
        .as_ref()
        .map_or_else(UnitNames::default, UnitNames::from_mass);
    let written = volar_io::run::write::write_run(&tables, &controls, &units, report.latin1);
    std::fs::write(copy.join("edited.run"), written).unwrap();

    let ours = both(
        &dir,
        &["modes", "bd.avl", "-q", "--case", "2", "--velocity", "7"],
        "--velocity",
    );
    let edited = both(
        &copy,
        &[
            "modes",
            "bd.avl",
            "-q",
            "--case",
            "2",
            "--run",
            "edited.run",
        ],
        "edited",
    );
    // The written file holds the edited CL and velocity to 6 digits, so
    // its modes agree to the forces' tolerance only.
    let eig = |j: &[u8]| -> Vec<f64> {
        let v: serde_json::Value = serde_json::from_slice(j).unwrap();
        v["cases"][0]["eigenvalues"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|e| [e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()])
            .collect()
    };
    let (a, b) = (eig(&ours.1), eig(&edited.1));
    assert_eq!(a.len(), b.len());
    let peak = a.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    for (x, y) in a.iter().zip(&b) {
        assert!((x - y).abs() <= 1e-6 * peak, "eigenvalue {x} vs {y}");
    }
    // The trimmed state is volar trim --velocity 7's (the session's case 1
    // runs first here, so to round-off).
    let trim = volar(
        &dir,
        &[
            "trim",
            "bd.avl",
            "-q",
            "--case",
            "2",
            "--velocity",
            "7",
            "--json",
        ],
    );
    ok(&trim, "trim --velocity");
    let trim: serde_json::Value = serde_json::from_slice(&trim.stdout).unwrap();
    let modes: serde_json::Value = serde_json::from_slice(&ours.1).unwrap();
    let (ts, ms) = (&trim["cases"][0]["state"], &modes["cases"][0]["state"]);
    assert_eq!(ms["velocity"].as_f64(), Some(7.0));
    for k in ["alpha", "beta"] {
        let (t, m) = (ts[k].as_f64().unwrap(), ms[k].as_f64().unwrap());
        assert!(
            (t - m).abs() <= 1e-12 * t.abs().max(1.0),
            "{k}: trim {t}, modes {m}"
        );
    }
    let sample = both(&dir, &["modes", "bd.avl", "-q", "--case", "2"], "bd");
    assert!(ours.0 != sample.0, "--velocity 7 changes the modes");
}

#[test]
fn errors_are_trims() {
    let dir = runs_dir();
    let out = volar(&dir, &["modes", "bd.avl", "-q", "--cm-zero", "aileron"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "volar modes: --cm-zero aileron: bd.avl has no control named \"aileron\" \
         (its controls: elevator, rudder)\n"
    );
    let out = volar(
        &dir,
        &[
            "modes",
            "bd.avl",
            "-q",
            "--cm-zero",
            "elevator",
            "--yaw-zero",
            "elevator",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "volar modes: --yaw-zero elevator: \"elevator\" is already trimmed\n"
    );
    // The same message as volar trim's.
    let trim = volar(
        &dir,
        &[
            "trim",
            "bd.avl",
            "-q",
            "--cm-zero",
            "elevator",
            "--yaw-zero",
            "elevator",
        ],
    );
    assert_eq!(
        text(&trim.stderr).replace("volar trim:", "volar modes:"),
        text(&out.stderr)
    );
    for args in [
        &["modes", "bd.avl", "--velocity", "7", "--cl", "0.5"][..],
        &["modes", "bd.avl", "--velocity", "7", "--animate", "x"][..],
        &["modes", "bd.avl", "--cm-zero", "elevator", "--animate", "x"][..],
        &["modes", "bd.avl", "--velocity", "0"][..],
        &["modes", "bd.avl", "--velocity", "-3"][..],
    ] {
        let out = volar(&dir, args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            text(&out.stderr)
        );
    }
}
