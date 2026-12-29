//! T1080: a run case solved with the case's section polars. On a temp case
//! (wing, `.run` with velocity and density, `.mass` with `Lunit`, side
//! file) `solve_case_with_polars` equals the pieces called by hand bit for
//! bit (the run case's velocity and density in the mass file's units,
//! T1124); without the side file it equals `Prepared::solve` of the run
//! case's point bit for bit; a non-ISA density, a missing run file and a
//! trimmed run case give their exact messages.

use volar_aero::exec::{AxisOptions, Prepared, operating_point};
use volar_aero::polar::{
    CasePolarSolveError, case_polars, solve_case_with_polars, solve_with_span_polars,
    strip_conditions_in_units, unit_scales,
};
use volar_geom::mesh::Mesh;
use volar_io::case::{Case, RunFile, load};

const AVL: &str = "Side\n0.0\n0 0 0.0\n6.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                   SURFACE\nWing\n4 1.0 8 1.0\nYDUPLICATE\n0.0\n\
                   SECTION\n0 0 0 1 0\nSECTION\n0.2 2 0 0.7 0\nSECTION\n0.5 4 0 0.4 0\n";
const CSV: &str = "re,mach,alpha,cl,cd,cm\n\
                   5e4,0,-4,-0.3,0.020,-0.02\n5e4,0,8,0.9,0.030,-0.05\n\
                   5e5,0,-4,-0.32,0.010,-0.025\n5e5,0,8,0.95,0.014,-0.055\n";
const MASS: &str = "Lunit = 0.5 m\nMunit = 1.0 kg\nTunit = 1.0 s\n\
                    g = 9.81\nrho = 1.225\n\
                    1.0 0.25 0.0 0.0 0.0 0.0 0.0\n";

fn run_file(cases: &[(f64, &str, f64)]) -> String {
    let mut s = String::new();
    for (k, (alpha, cl_line, rho)) in cases.iter().enumerate() {
        s.push_str(&format!(
            "\n ---------------------------------------------\n Run case  {}:  test\n\n\
             {cl_line}\n beta         ->  beta        =   0.00000\n\
             pb/2V        ->  pb/2V       =   0.00000\n qc/2V        ->  qc/2V       =   0.00000\n\
             rb/2V        ->  rb/2V       =   0.00000\n\n\
             alpha     =   {alpha}     deg\n velocity  =   20.0000     m/s\n\
             density   =   {rho}     kg/m^3\n X_cg      =  0.250000     Lunit\n",
            k + 1
        ));
    }
    s
}

fn folder(test: &str, run: Option<String>, side: bool) -> Case {
    let d = std::env::temp_dir().join(format!(
        "volar-case-polar-solve-{}-{test}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("wing.avl"), AVL).unwrap();
    std::fs::write(d.join("wing.mass"), MASS).unwrap();
    std::fs::write(d.join("polar.csv"), CSV).unwrap();
    if let Some(run) = run {
        std::fs::write(d.join("wing.run"), run).unwrap();
    }
    if side {
        std::fs::write(
            d.join("wing.polars"),
            "Wing, 1, polar.csv\nWing, 2, polar.csv\nWing, 3, polar.csv\n",
        )
        .unwrap();
    }
    load(&d.join("wing.avl")).unwrap()
}

/// 1.225 kg/m^3: AVL keeps the run case's density and velocity in the
/// mass file's named units (kg and m here), while the geometry is in
/// Lunit (0.5 m).
const RHO: f64 = 1.225;

const DIRECT: &str = " alpha        ->  alpha       =   4.00000";
const TRIMMED: &str = " alpha        ->  CL          =   0.50000";

fn setup(case: &Case) -> (Mesh, Prepared) {
    let dir = case.avl_path.parent().unwrap();
    let mesh = Mesh::from_avl(&case.avl, dir, false).unwrap();
    let h = &case.avl.header;
    let p = Prepared::new(&case.avl, &mesh, h.mach, [0.25, 0.0, 0.0], [0.25, 0.0, 0.0]).unwrap();
    (mesh, p)
}

#[test]
fn one_call_equals_the_pieces() {
    let case = folder("pieces", Some(run_file(&[(4.0, DIRECT, RHO)])), true);
    let (mesh, p) = setup(&case);
    let axes = AxisOptions::default();
    let got = solve_case_with_polars(&p, &case, &mesh, 0, axes, &[]).unwrap();
    // By hand.
    let polars = case_polars(&case).unwrap().unwrap();
    let RunFile::Read { tables, .. } = &case.run else {
        panic!("run file read");
    };
    let scales = unit_scales(case.mass.as_ref()).unwrap();
    assert_eq!(
        (scales.length, scales.velocity, scales.density),
        (0.5, 1.0, 1.0)
    );
    let re = strip_conditions_in_units(&mesh, &tables.parval[0], scales)
        .unwrap()
        .reynolds;
    assert!(re.iter().all(|&r| r > 1e5 && r < 1e6), "{re:?}");
    let point = operating_point(&case.run, &case.avl.header, 0, 0, axes).unwrap();
    assert!((point.alpha - 4f64.to_radians()).abs() < 1e-15);
    let want =
        solve_with_span_polars(&p, &case.avl, &mesh, &point, &[], Some(&polars), &re).unwrap();
    assert_eq!(got, want);
    let plain = p.solve(&case.avl, &mesh, &point, &[]).unwrap();
    assert!(got.totals.cdv > plain.totals.cdv + 1e-3);
}

#[test]
fn no_side_file_equals_solve() {
    let case = folder("plain", Some(run_file(&[(4.0, DIRECT, RHO)])), false);
    let (mesh, p) = setup(&case);
    let axes = AxisOptions::default();
    let got = solve_case_with_polars(&p, &case, &mesh, 0, axes, &[]).unwrap();
    let point = operating_point(&case.run, &case.avl.header, 0, 0, axes).unwrap();
    assert_eq!(got, p.solve(&case.avl, &mesh, &point, &[]).unwrap());
}

#[test]
fn errors_are_exact() {
    let axes = AxisOptions::default();
    let case = folder("density", Some(run_file(&[(4.0, DIRECT, 2.0)])), true);
    let (mesh, p) = setup(&case);
    assert_eq!(
        solve_case_with_polars(&p, &case, &mesh, 0, axes, &[])
            .unwrap_err()
            .to_string(),
        "density 2 kg/m^3 is outside the ISA's 0.08803 to 1.47808 (20 km to -2 km)"
    );
    let case = folder("norun", None, true);
    let (mesh, p) = setup(&case);
    let err = solve_case_with_polars(&p, &case, &mesh, 0, axes, &[]).unwrap_err();
    assert_eq!(err, CasePolarSolveError::NoRunFile);
    assert_eq!(
        err.to_string(),
        "section polars need the run case's velocity and density: the case has no run file"
    );
    let case = folder("trim", Some(run_file(&[(4.0, TRIMMED, RHO)])), true);
    let (mesh, p) = setup(&case);
    let err = solve_case_with_polars(&p, &case, &mesh, 0, axes, &[]).unwrap_err();
    assert!(matches!(err, CasePolarSolveError::Direct(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "alpha is driven by constraint 6: the case needs trim"
    );
    let err = solve_case_with_polars(&p, &case, &mesh, 3, axes, &[]).unwrap_err();
    assert_eq!(err.to_string(), "run case 4 does not exist (1 read)");
}
