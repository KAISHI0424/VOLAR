//! T1247: `sweep::run_sweep_file` runs a sweep file from its path: the
//! model, mass and run files resolved from the sweep file's folder
//! (tests/data/sweepfile: copies of sub.avl and sub.dat with a two-case
//! sub.run), equal to `sweep_file_csv` on the loaded base case; files it
//! names that are missing reported with their resolved paths; a trimmed
//! base case refused with AVL's `variable -> constraint` names.
//! T1248: `run_sweep_file_to` writes the text to the `csv` key's file.
//! T1250: `run_sweep_file_with` reports progress after each batch.
//! T1251: `max_points` refuses a larger sweep before loading anything.
//! T1252: the file's `fast` key picks the path unless the caller does.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use volar_aero::exec::{AxisOptions, CaseValues, case_values, operating_point};
use volar_aero::sweep::{RunSweepError, run_sweep_file, sweep_file_csv};
use volar_geom::mesh::Mesh;
use volar_io::case::load;
use volar_io::sweep::parse_sweep;

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/sweepfile")
}

/// A fresh folder holding copies of the sweepfile data and `sweep` as
/// `sweep.toml`.
fn folder(tag: &str, sweep: &str, files: &[&str]) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-file-run-{tag}-{}-{}",
        volar_testdata::test_id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in files {
        std::fs::copy(data().join(f), d.join(f)).unwrap();
    }
    std::fs::write(d.join("sweep.toml"), sweep).unwrap();
    d
}

#[test]
fn equals_sweep_file_csv_on_the_loaded_case() {
    let path = data().join("sweep.toml");
    let axes = AxisOptions::default();
    let got = run_sweep_file(&path, axes, Some(false)).unwrap();

    let case = load(&data().join("sub.avl")).unwrap();
    let n = case.avl.control_names().len();
    let base = case_values(&case.run, &case.avl.header, n, 0).unwrap();
    // The run file's case 1, not the .avl file's defaults.
    assert_eq!(
        base,
        CaseValues {
            alpha: 3.0,
            beta: 0.0,
            pb2v: 0.0,
            qc2v: 0.0,
            rb2v: 0.0,
            controls: vec![2.0, -1.0],
            mach: 0.3,
            xyz_ref: [2.4, 0.0, 0.0],
            cdo: 0.12,
        }
    );
    assert_eq!(
        base.point(&case.avl.header, axes),
        operating_point(&case.run, &case.avl.header, n, 0, axes).unwrap()
    );
    let mesh = Mesh::from_avl(&case.avl, &data(), false).unwrap();
    let sweep = parse_sweep(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let want = sweep_file_csv(&sweep, &case.avl, &mesh, &base, &[], axes, false).unwrap();
    assert_eq!(got, want);
    let lines: Vec<&str> = got.lines().collect();
    assert_eq!(lines[0], "alpha,rudder,CL,Cn,CYb,error");
    assert_eq!(lines.len(), 1 + 6);
    for l in &lines[1..] {
        assert!(l.ends_with(','), "solved: {l}");
    }
    // The fast path is the same text through the same function.
    let fast = run_sweep_file(&path, axes, Some(true)).unwrap();
    let want_fast = sweep_file_csv(&sweep, &case.avl, &mesh, &base, &[], axes, true).unwrap();
    assert_eq!(fast, want_fast);
}

#[test]
fn companion_run_file_when_none_is_named() {
    let named = std::fs::read_to_string(data().join("sweep.toml")).unwrap();
    let d = folder(
        "companion",
        &named.replace("run = \"sub.run\"\n", ""),
        &["sub.avl", "sub.dat", "sub.run"],
    );
    let axes = AxisOptions::default();
    assert_eq!(
        run_sweep_file(&d.join("sweep.toml"), axes, Some(false)).unwrap(),
        run_sweep_file(&data().join("sweep.toml"), axes, Some(false)).unwrap()
    );
    // Without any run file: AVL's default case (zero angles, the .avl
    // file's Mach number and reference point), so other numbers.
    std::fs::remove_file(d.join("sub.run")).unwrap();
    let default = run_sweep_file(&d.join("sweep.toml"), axes, Some(false)).unwrap();
    assert_ne!(
        default,
        run_sweep_file(&data().join("sweep.toml"), axes, Some(false)).unwrap()
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn missing_files_are_named_with_their_resolved_paths() {
    let axes = AxisOptions::default();
    let base = std::fs::read_to_string(data().join("sweep.toml")).unwrap();
    let all = ["sub.avl", "sub.dat", "sub.run"];

    // The sweep file itself.
    let gone = data().join("no-such-sweep.toml");
    match run_sweep_file(&gone, axes, Some(false)) {
        Err(RunSweepError::Read {
            what, line, path, ..
        }) => {
            assert_eq!((what, line, path), ("sweep", 0, gone));
        }
        other => panic!("{other:?}"),
    }

    // The model (T1738: with its key's line).
    let d = folder("model", &base.replace("sub.avl", "nope.avl"), &all);
    let e = run_sweep_file(&d.join("sweep.toml"), axes, Some(false)).unwrap_err();
    match &e {
        RunSweepError::Read {
            what, line, path, ..
        } => {
            assert_eq!((*what, *line, path), ("model", 3, &d.join("nope.avl")));
        }
        other => panic!("{other:?}"),
    }
    assert!(
        e.to_string().starts_with(&format!(
            "line 3: model file {}: ",
            d.join("nope.avl").display()
        )),
        "{e}"
    );
    let _ = std::fs::remove_dir_all(&d);

    // A named run file, and a named mass file (T1737: with the key's line,
    // also when the name is a folder, before any point runs).
    for (what, from, to, line, folder_named) in [
        (
            "run",
            "run = \"sub.run\"",
            "run = \"other/sub.run\"",
            4,
            false,
        ),
        (
            "mass",
            "case = 1",
            "mass = \"sub.mass\"\ncase = 1",
            5,
            false,
        ),
        ("mass", "case = 1", "mass = \"sub.mass\"\ncase = 1", 5, true),
        ("run", "run = \"sub.run\"", "run = \"runs\"", 4, true),
    ] {
        let d = folder(what, &base.replace(from, to), &all);
        let want = d.join(to.split('"').nth(1).unwrap());
        if folder_named {
            std::fs::create_dir_all(&want).unwrap();
        }
        let e = run_sweep_file(&d.join("sweep.toml"), axes, Some(false)).unwrap_err();
        match &e {
            RunSweepError::Read {
                what: w,
                line: l,
                path,
                ..
            } => {
                assert_eq!((*w, *l, path), (what, line, &want));
            }
            other => panic!("{what}: {other:?}"),
        }
        assert!(
            e.to_string()
                .starts_with(&format!("line {line}: {what} file {}: ", want.display())),
            "{e}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    // The sweep file's own errors keep their lines.
    let d = folder("parse", &base.replace("case = 1", "case = 0"), &all);
    match run_sweep_file(&d.join("sweep.toml"), axes, Some(false)) {
        Err(RunSweepError::Parse(e)) => assert_eq!(e.line, 5, "{e}"),
        other => panic!("{other:?}"),
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T1553: a base case that needs trim is trimmed point by point (the
/// values are checked in sweep_trimmed.rs); a missing one is refused.
#[test]
fn trimmed_base_case_trims_and_missing_is_refused() {
    let axes = AxisOptions::default();
    let base = std::fs::read_to_string(data().join("sweep.toml")).unwrap();
    let all = ["sub.avl", "sub.dat", "sub.run"];
    let d = folder("trimmed", &base.replace("case = 1", "case = 2"), &all);
    let text = run_sweep_file(&d.join("sweep.toml"), axes, Some(false)).unwrap();
    assert_eq!(
        text.lines().next(),
        // alpha is a parameter, so only the elevator is trimmed.
        Some("alpha,rudder,CL,Cn,CYb,iterations,trim(elevator),error")
    );
    let _ = std::fs::remove_dir_all(&d);

    // A control driven by a moment: its column carries its own name.
    let run = std::fs::read_to_string(data().join("sub.run"))
        .unwrap()
        .replace(
            " alpha        ->  CL          =   0.200000",
            " alpha        ->  alpha       =    0.00000",
        );
    let d = folder(
        "control",
        &base.replace("case = 1", "case = 2"),
        &["sub.avl", "sub.dat"],
    );
    std::fs::write(d.join("sub.run"), run).unwrap();
    let text = run_sweep_file(&d.join("sweep.toml"), axes, Some(false)).unwrap();
    assert_eq!(
        text.lines().next(),
        Some("alpha,rudder,CL,Cn,CYb,iterations,trim(elevator),error")
    );
    let _ = std::fs::remove_dir_all(&d);

    let d = folder("nocase", &base.replace("case = 1", "case = 3"), &all);
    assert_eq!(
        run_sweep_file(&d.join("sweep.toml"), axes, Some(false))
            .unwrap_err()
            .to_string(),
        "run case 3: does not exist (2 read)"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn csv_key_writes_the_text() {
    use volar_aero::sweep::{SweepOutput, run_sweep_file_to};
    let axes = AxisOptions::default();
    let all = ["sub.avl", "sub.dat", "sub.run"];
    let base = std::fs::read_to_string(data().join("sweep.toml")).unwrap();
    let want = run_sweep_file(&data().join("sweep.toml"), axes, Some(false)).unwrap();

    // No csv key: the text.
    assert_eq!(
        run_sweep_file_to(&data().join("sweep.toml"), axes, Some(false)).unwrap(),
        SweepOutput::Text(want.clone())
    );

    // A csv key: written byte for byte, an old file replaced.
    let d = folder(
        "csv",
        &base.replace("[output]", "[output]\ncsv = \"out/sweep.csv\""),
        &all,
    );
    std::fs::create_dir(d.join("out")).unwrap();
    std::fs::write(
        d.join("out/sweep.csv"),
        "old text that is longer than nothing\n".repeat(50),
    )
    .unwrap();
    assert_eq!(
        run_sweep_file_to(&d.join("sweep.toml"), axes, Some(false)).unwrap(),
        SweepOutput::Written(d.join("out/sweep.csv"))
    );
    assert_eq!(
        std::fs::read(d.join("out/sweep.csv")).unwrap(),
        want.as_bytes()
    );
    let _ = std::fs::remove_dir_all(&d);

    // A missing folder is named by its resolved path and not created.
    let d = folder(
        "csv-nodir",
        &base.replace("[output]", "[output]\ncsv = \"gone/sweep.csv\""),
        &all,
    );
    let e = run_sweep_file_to(&d.join("sweep.toml"), axes, Some(false)).unwrap_err();
    match &e {
        RunSweepError::Write { path, .. } => assert_eq!(path, &d.join("gone/sweep.csv")),
        other => panic!("{other:?}"),
    }
    assert!(
        e.to_string().starts_with(&format!(
            "csv file {}: ",
            d.join("gone/sweep.csv").display()
        )),
        "{e}"
    );
    assert!(!d.join("gone").exists());
    let _ = std::fs::remove_dir_all(&d);

    // A failing sweep writes nothing.
    let d = folder(
        "csv-fail",
        &base
            .replace("case = 1", "case = 3")
            .replace("[output]", "[output]\ncsv = \"sweep.csv\""),
        &all,
    );
    assert!(matches!(
        run_sweep_file_to(&d.join("sweep.toml"), axes, Some(false)),
        Err(RunSweepError::Base { case: 3, .. })
    ));
    assert!(!d.join("sweep.csv").exists());
    let _ = std::fs::remove_dir_all(&d);
}

/// With two threads the calls count two states at a time (T2805), whatever
/// their design changes are (T1280).
#[test]
fn progress_after_each_batch() {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(2);
    pool.build().unwrap().install(progress_on_two_threads);
}

fn progress_on_two_threads() {
    use volar_aero::sweep::run_sweep_file_with;
    let axes = AxisOptions::default();

    // No design changes: one set, a call per two states.
    let path = data().join("sweep.toml");
    let mut calls = Vec::new();
    let text =
        run_sweep_file_with(&path, axes, Some(false), &mut |d, t| calls.push((d, t))).unwrap();
    assert_eq!(calls, [(2, 6), (4, 6), (6, 6)]);
    assert_eq!(text, run_sweep_file(&path, axes, Some(false)).unwrap());

    // testdes (no run file: AVL's default case) over a design variable:
    // two states at a time too.
    let model = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../reference/avl-3.52/runs/testdes.avl")
        .canonicalize()
        .unwrap();
    let design = {
        let case = load(&model).unwrap();
        case.avl.design_names()[0].to_string()
    };
    for (sampling, designs, alphas, want) in [
        ("zip", "[0, 2, 0, 2]", "[1, 1, 3, 3]", vec![(2, 4), (4, 4)]),
        (
            "factorial",
            "[0, 1, 2]",
            "[1, 3]",
            vec![(2, 6), (4, 6), (6, 6)],
        ),
        (
            "factorial",
            "[0, 1]",
            "[1, 3, 5]",
            vec![(2, 6), (4, 6), (6, 6)],
        ),
    ] {
        let mut f = parse_sweep(&format!(
            "[sweep]\nmodel = 'x'\nsampling = '{sampling}'\n\
             [[parameter]]\npath = 'p'\nvalues = {designs}\n\
             [[parameter]]\npath = 'alpha'\nvalues = {alphas}\n"
        ))
        .unwrap();
        f.model = model.display().to_string();
        f.parameters[0].path = design.clone();
        let d = folder(sampling, &volar_io::sweep::write_sweep(&f), &[]);
        let p = d.join("sweep.toml");
        let mut calls = Vec::new();
        let text =
            run_sweep_file_with(&p, axes, Some(true), &mut |d, t| calls.push((d, t))).unwrap();
        assert_eq!(calls, want, "{sampling}");
        assert_eq!(text, run_sweep_file(&p, axes, Some(true)).unwrap());
        assert_eq!(text.lines().count(), 1 + want.last().unwrap().1);
        let _ = std::fs::remove_dir_all(&d);
    }

    // A refused sweep calls nothing.
    let base = std::fs::read_to_string(data().join("sweep.toml")).unwrap();
    let d = folder(
        "progress-refused",
        &base.replace("\"CYb\"", "\"nope\""),
        &["sub.avl", "sub.dat", "sub.run"],
    );
    let mut calls = Vec::new();
    assert!(
        run_sweep_file_with(&d.join("sweep.toml"), axes, Some(false), &mut |d, t| calls
            .push((d, t)))
        .is_err()
    );
    assert!(calls.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn max_points_guard() {
    use volar_aero::sweep::run_sweep_file_with;
    let axes = AxisOptions::default();
    let all = ["sub.avl", "sub.dat", "sub.run"];
    let base = std::fs::read_to_string(data().join("sweep.toml")).unwrap();
    let want = run_sweep_file(&data().join("sweep.toml"), axes, Some(false)).unwrap();

    // At the limit (6 points): runs as without the key.
    let d = folder(
        "max-at",
        &base.replace("case = 1\n", "case = 1\nmax_points = 6\n"),
        &all,
    );
    assert_eq!(
        run_sweep_file(&d.join("sweep.toml"), axes, Some(false)).unwrap(),
        want
    );
    let _ = std::fs::remove_dir_all(&d);

    // Above it: refused before loading anything (the model is missing
    // here), and nothing solved.
    let d = folder(
        "max-over",
        &base.replace("case = 1\n", "case = 1\nmax_points = 5\n"),
        &[],
    );
    let mut calls = 0;
    let e = run_sweep_file_with(&d.join("sweep.toml"), axes, Some(false), &mut |_, _| {
        calls += 1
    })
    .unwrap_err();
    assert_eq!(
        e,
        RunSweepError::TooLarge {
            count: Some(6),
            max: 5,
            line: 6
        }
    );
    assert_eq!(
        e.to_string(),
        "line 6: the sweep has 6 points, more than max_points = 5"
    );
    assert_eq!(calls, 0);
    let _ = std::fs::remove_dir_all(&d);

    // A count past usize::MAX.
    let huge = "[sweep]\nmodel = 'gone.avl'\nmax_points = 1000\n\
                [[parameter]]\npath = 'alpha'\nstart = 0\nstop = 1\ncount = 4294967296\n\
                [[parameter]]\npath = 'beta'\nstart = 0\nstop = 1\ncount = 4294967296\n";
    let d = folder("max-huge", huge, &[]);
    let e = run_sweep_file(&d.join("sweep.toml"), axes, Some(false)).unwrap_err();
    assert_eq!(
        e.to_string(),
        format!(
            "line 3: the sweep has more than {} points, more than max_points = 1000",
            usize::MAX
        )
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn fast_key_in_the_file() {
    let axes = AxisOptions::default();
    let all = ["sub.avl", "sub.dat", "sub.run"];
    let base = std::fs::read_to_string(data().join("sweep.toml")).unwrap();
    let slow = run_sweep_file(&data().join("sweep.toml"), axes, Some(false)).unwrap();
    let fast = run_sweep_file(&data().join("sweep.toml"), axes, Some(true)).unwrap();
    // The file's default is the plain path.
    assert_eq!(
        run_sweep_file(&data().join("sweep.toml"), axes, None).unwrap(),
        slow
    );
    let d = folder(
        "fast-key",
        &base.replace("case = 1\n", "case = 1\nfast = true\n"),
        &all,
    );
    let p = d.join("sweep.toml");
    assert_eq!(run_sweep_file(&p, axes, None).unwrap(), fast);
    assert_eq!(run_sweep_file(&p, axes, Some(true)).unwrap(), fast);
    // The caller's choice wins over the file.
    assert_eq!(run_sweep_file(&p, axes, Some(false)).unwrap(), slow);
    let _ = std::fs::remove_dir_all(&d);
}
