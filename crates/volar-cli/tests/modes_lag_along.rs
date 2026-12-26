//! T1316: `volar modes --rate-terms --lag along` builds each case's system
//! with the rate terms of the lags along the freestream
//! (`volar_aero::lag::rate_terms_along`).
//!
//! - `--lag x` is today's `--rate-terms` output byte for byte.
//! - plane: the case's terms equal `rate_terms_along` at the trimmed
//!   state (a fresh session's trim, as MODE's `N`) bit for bit, and its
//!   system equals the plain system plus those terms
//!   (`lagterms::with_rate_terms`) bit for bit; the JSON's eigenvalues
//!   differ from the x lags' and it says `"lag": "along"`.
//! - `--lag` without `--rate-terms` exits 2.

use std::path::Path;

use assert_cmd::Command;
use volar_cli::dynamics::{CaseSystem, Loaded, MODE_ITERATIONS, Outcome, session_systems_lag};
use volar_dyn::lagterms::with_rate_terms;
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::runs_dir;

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

fn case_system(l: &Loaded, rate_terms: bool, along: bool) -> CaseSystem {
    let mut out = session_systems_lag(l, &[1], false, rate_terms, along).unwrap();
    match out.remove(0) {
        (1, Outcome::System(cs)) => *cs,
        (_, o) => panic!("{o:?}"),
    }
}

fn run(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(args)
        .output()
        .unwrap()
}

fn stdout(args: &[&str]) -> String {
    let out = run(args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty(), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn lag_x_is_todays_output() {
    for extra in [&[][..], &["--json"], &["--table"]] {
        let base = [&["modes", "plane.avl", "--rate-terms"][..], extra].concat();
        let x = [&base[..], &["--lag", "x"]].concat();
        assert_eq!(stdout(&x), stdout(&base), "{extra:?}");
    }
}

#[test]
fn along_takes_the_librarys_terms() {
    use volar_aero::{AxisOptions, Prepared, Session, TRIM_ITERATIONS, case_constraints};
    let path = runs_dir().join("plane.avl");
    let l = loaded(&path);
    let plain = case_system(&l, false, false);
    let x = case_system(&l, true, false);
    let along = case_system(&l, true, true);
    let terms = along.rate_terms.expect("rate terms");
    assert_ne!(Some(terms), x.rate_terms);
    // The trimmed state as MODE's N reaches it: OPER's X for every case,
    // then case 1 again.
    let RunFile::Read { tables, .. } = &l.run else {
        unreachable!()
    };
    let deldes = vec![0.0; l.mesh.n_designs];
    let mut session = Session::new();
    let mut exec = |ir: usize, niter: usize| {
        let c = case_constraints(&l.run, &l.file.header, l.mesh.n_controls, ir).unwrap();
        session.exec(&l.file, &l.mesh, &c, &deldes, niter, AxisOptions::default())
    };
    for ir in 0..tables.nrun {
        let _ = exec(ir, TRIM_ITERATIONS);
    }
    let t = exec(0, MODE_ITERATIONS).unwrap();
    let p = &t.point;
    assert!(p.alpha != 0.0);
    let prep = Prepared::new(&l.file, &l.mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
    let want = volar_aero::lag::rate_terms_along(&prep, &l.file, &l.mesh, p, &deldes).unwrap();
    assert_eq!(terms, want);
    // The system is the plain one plus those terms.
    let sys = with_rate_terms(&plain.system, &plain.inputs, &terms).unwrap();
    assert_eq!(sys.a, along.system.a);
    assert_eq!(sys.b, along.system.b);
    // The CLI's JSON: another system than the x lags', marked.
    let v: serde_json::Value = serde_json::from_str(&stdout(&[
        "modes",
        "plane.avl",
        "--rate-terms",
        "--lag",
        "along",
        "--json",
    ]))
    .unwrap();
    assert_eq!(v["rate_terms"], true);
    assert_eq!(v["lag"], "along");
    let vx: serde_json::Value =
        serde_json::from_str(&stdout(&["modes", "plane.avl", "--rate-terms", "--json"])).unwrap();
    assert!(vx.get("lag").is_none());
    let eig = |v: &serde_json::Value| -> Vec<(f64, f64)> {
        v["cases"][0]["eigenvalues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()))
            .collect()
    };
    let (ea, ex) = (eig(&v), eig(&vx));
    assert_eq!(ea.len(), ex.len());
    assert_ne!(ea, ex);
    // The along-the-flow eigenvalues are those of the system checked above.
    let mut want = volar_dyn::eigen::eigenvalues(
        &sys.a,
        along.inputs.parval[volar_dyn::sysmat::ip::VEE],
        along.inputs.bref,
        along.inputs.unitl,
    )
    .unwrap();
    let mut got = ea.clone();
    let key = |a: &(f64, f64), b: &(f64, f64)| a.partial_cmp(b).unwrap();
    want.sort_by(|a, b| key(&(a.re, a.im), &(b.re, b.im)));
    got.sort_by(key);
    assert_eq!(want.len(), got.len());
    for (w, g) in want.iter().zip(&got) {
        let scale = w.re.abs().max(w.im.abs()).max(1.0);
        assert!((w.re - g.0).abs() <= 1e-12 * scale, "{w:?} {g:?}");
        assert!((w.im - g.1).abs() <= 1e-12 * scale, "{w:?} {g:?}");
    }
}

#[test]
fn lag_needs_rate_terms() {
    let out = run(&["modes", "plane.avl", "--lag", "along"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--rate-terms"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
