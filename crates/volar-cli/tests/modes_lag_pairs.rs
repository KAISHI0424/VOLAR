//! T1332: `volar modes --rate-terms --lag-pairs Wing:Stab,Wing:Fin` builds
//! each case's system with the rate terms of the named lag pairs
//! (`volar_aero::lag::rate_terms_with` on `lag_distances_named`).
//!
//! - b737 (one COMPONENT, so the plain rate terms have no lag): the case's
//!   terms equal `rate_terms_with` at the trimmed state (MODE's `N`
//!   session) bit for bit, its system equals the plain system plus those
//!   terms bit for bit, and the JSON's eigenvalues equal that system's bit
//!   for bit; the JSON says `"lag": "pairs"` and lists the pairs; the
//!   short period is better damped than without the pairs.
//! - an unknown name exits 1 with the library's message, a malformed pair,
//!   `--lag-pairs` without `--rate-terms` or with `--lag along` exit 2.

use std::path::Path;

use assert_cmd::Command;
use volar_cli::dynamics::{
    CaseSystem, LagModel, Loaded, MODE_ITERATIONS, Outcome, session_systems_model,
};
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

fn case_system(l: &Loaded, rate_terms: bool, lag: &LagModel) -> CaseSystem {
    let mut out = session_systems_model(l, &[1], false, rate_terms, lag).unwrap();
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

fn named() -> LagModel {
    LagModel::Named(vec![
        ("Wing".to_string(), "Stab".to_string()),
        ("Wing".to_string(), "Fin".to_string()),
    ])
}

#[test]
fn named_pairs_take_the_librarys_terms() {
    use volar_aero::{AxisOptions, Prepared, Session, TRIM_ITERATIONS, case_constraints};
    let path = runs_dir().join("b737.avl");
    let l = loaded(&path);
    let plain = case_system(&l, false, &LagModel::X);
    let x = case_system(&l, true, &LagModel::X);
    let pairs = case_system(&l, true, &named());
    let terms = pairs.rate_terms.expect("rate terms");
    assert_ne!(Some(terms), x.rate_terms);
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
    let prep = Prepared::new(&l.file, &l.mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
    let lp = volar_aero::lag::lag_distances_named(&l.mesh, &[("Wing", "Stab"), ("Wing", "Fin")])
        .unwrap();
    let want = volar_aero::lag::rate_terms_with(&prep, &l.file, &l.mesh, p, &deldes, &lp).unwrap();
    assert_eq!(terms, want);
    let sys = with_rate_terms(&plain.system, &plain.inputs, &terms).unwrap();
    assert_eq!(sys.a, pairs.system.a);
    assert_eq!(sys.b, pairs.system.b);

    let args = [
        "modes",
        "b737.avl",
        "--rate-terms",
        "--lag-pairs",
        "Wing:Stab,Wing:Fin",
        "--json",
    ];
    let v: serde_json::Value = serde_json::from_str(&stdout(&args)).unwrap();
    assert_eq!(v["rate_terms"], true);
    assert_eq!(v["lag"], "pairs");
    assert_eq!(
        v["lag_pairs"],
        serde_json::json!([["Wing", "Stab"], ["Wing", "Fin"]])
    );
    let vx: serde_json::Value =
        serde_json::from_str(&stdout(&["modes", "b737.avl", "--rate-terms", "--json"])).unwrap();
    assert!(vx.get("lag").is_none() && vx.get("lag_pairs").is_none());
    let eig = |v: &serde_json::Value| -> Vec<(f64, f64)> {
        v["cases"][0]["eigenvalues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()))
            .collect()
    };
    let (ep, ex) = (eig(&v), eig(&vx));
    assert_eq!(ep.len(), ex.len());
    let mut want = volar_dyn::eigen::eigenvalues(
        &sys.a,
        pairs.inputs.parval[volar_dyn::sysmat::ip::VEE],
        pairs.inputs.bref,
        pairs.inputs.unitl,
    )
    .unwrap();
    let mut got = ep.clone();
    let key = |a: &(f64, f64), b: &(f64, f64)| a.partial_cmp(b).unwrap();
    want.sort_by(|a, b| key(&(a.re, a.im), &(b.re, b.im)));
    got.sort_by(key);
    assert_eq!(want.len(), got.len());
    for (w, g) in want.iter().zip(&got) {
        assert_eq!(
            (w.re.to_bits(), w.im.to_bits()),
            (g.0.to_bits(), g.1.to_bits())
        );
    }
    // The short period, b737's most damped oscillation, is better damped.
    let zeta = |e: &[(f64, f64)]| {
        e.iter()
            .filter(|(_, im)| *im > 0.0)
            .map(|(re, im)| -re / re.hypot(*im))
            .fold(0.0f64, f64::max)
    };
    let (zp, zx) = (zeta(&ep), zeta(&ex));
    eprintln!("short-period damping {zx:.4} -> {zp:.4}");
    assert!(zp > zx + 0.02, "{zx} {zp}");
}

#[test]
fn lag_pairs_refusals() {
    let out = run(&[
        "modes",
        "b737.avl",
        "--rate-terms",
        "--lag-pairs",
        "Wing:Tail",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "volar modes: --lag-pairs: b737.avl has no surface named \"Tail\" \
         (its surfaces: Wing, Stab, Fin, Fuselage H, Fuselage V Bottom, Fuselage V Top, Nacelle)\n"
    );
    for bad in [
        vec!["--rate-terms", "--lag-pairs", "Wing"],
        vec!["--lag-pairs", "Wing:Stab"],
        vec!["--rate-terms", "--lag", "along", "--lag-pairs", "Wing:Stab"],
    ] {
        let mut args = vec!["modes", "b737.avl"];
        args.extend(&bad);
        let out = run(&args);
        assert_eq!(out.status.code(), Some(2), "{bad:?}");
        assert!(out.stdout.is_empty(), "{bad:?}");
    }
}

// T1335: the pairs the COMPONENT rule finds, named, change nothing.
const EQUIVALENT: [(&str, &str); 2] = [
    ("plane.avl", "WING:STAB,WING:FIN,STAB:FIN,FIN:STAB"),
    (
        "supra.avl",
        "Inner Wing:Stab,Inner Wing:Fin,Outer Wing:Stab,Outer Wing:Fin,Stab:Fin",
    ),
];

#[test]
fn naming_the_component_pairs_changes_nothing() {
    for (file, pairs) in EQUIVALENT {
        let plain = stdout(&["derivs", file, "--alpha-dot"]);
        let named = stdout(&["derivs", file, "--alpha-dot", "--lag-pairs", pairs]);
        let heading = |s: &str| {
            s.replace(
                "(lagged wake of the named pairs, not in AVL)",
                "(lagged wake, not in AVL)",
            )
        };
        assert_ne!(named, plain, "{file}: the heading names the pairs");
        assert_eq!(heading(&named), plain, "{file}");

        let mut v: serde_json::Value =
            serde_json::from_str(&stdout(&["modes", file, "--rate-terms", "--json"])).unwrap();
        let mut w: serde_json::Value = serde_json::from_str(&stdout(&[
            "modes",
            file,
            "--rate-terms",
            "--lag-pairs",
            pairs,
            "--json",
        ]))
        .unwrap();
        assert_eq!(w["lag"], "pairs");
        let o = w.as_object_mut().unwrap();
        o.remove("lag");
        o.remove("lag_pairs");
        assert_ne!(v["cases"][0]["eigenvalues"], serde_json::Value::Null);
        assert_eq!(&mut v, &mut w, "{file}");
    }
}
