//! T330: the force-check harness. A sample's files (`.avl`, `.run`) go
//! through `volar_io::case::load`, `operating_point` and `solve`, and the
//! result is compared with what AVL wrote for that run case: every number
//! of the `FT` output (state, reference point, totals, Trefftz plane,
//! deflections), and the rate, alpha and beta derivatives of the `ST`
//! output by central differences of the run case's own values. Nothing is
//! taken from AVL's output to set up the solve.

mod common;

use common::{DTR, load_case, untrimmed_cases};

use volar_aero::{
    AxisOptions, DirectError, OperatingPoint, Solution, SolveError, operating_point, references,
    solve,
};
use volar_geom::mesh::Mesh;
use volar_io::case::{Case, RunFile};
use volar_io::run::read::{RunGetReport, RunTables};
use volar_io::run::tables::{Constraint, ICTOT, Parameter, Variable};
use volar_testdata::{MrfFile, reference_case, workspace_root};

/// The run cases checked here (sample, case from 1): vanilla2 has no
/// `.run` file (AVL's default case); circle and square are the two
/// untrimmed reference cases with a nonzero value (alpha), and circle's
/// run case moves the reference point off the `.avl` file's.
const CASES: [(&str, usize); 3] = [("vanilla2", 1), ("circle", 1), ("square", 1)];

/// Totals are compared to this fraction of the case's largest total.
const TOL: f64 = 1e-12;

fn point_of(case: &Case, mesh: &Mesh, ir: usize) -> Result<OperatingPoint, DirectError> {
    operating_point(
        &case.run,
        &case.avl.header,
        mesh.n_controls,
        ir,
        AxisOptions::default(),
    )
}

fn solve_case(name: &str, ir: usize) -> (Case, Mesh, OperatingPoint, Solution) {
    let (case, mesh) = load_case(name);
    let point = point_of(&case, &mesh, ir - 1).unwrap_or_else(|e| panic!("{name} {ir}: {e}"));
    let sol = solve(&case.avl, &mesh, &point, &vec![0.0; mesh.n_designs])
        .unwrap_or_else(|e| panic!("{name} {ir}: {e}"));
    (case, mesh, point, sol)
}

/// What the `FT` output prints for a solution, by the name it has in the
/// file: the state lines, then the totals, then the Trefftz plane.
fn ft_values(case: &Case, p: &OperatingPoint, s: &Solution) -> Vec<(&'static str, f64)> {
    let refs = references(&case.avl.header);
    let dir = AxisOptions::default().dir();
    let (ca, sa) = (p.alpha.cos(), p.alpha.sin());
    let w = p.wrot;
    let (cf, cm) = (s.totals.loads.cf, s.totals.loads.cm);
    let ff = s.far_field.value;
    vec![
        ("Sref", refs.sref),
        ("Cref", refs.cref),
        ("Bref", refs.bref),
        ("Xref", p.xyz_ref[0]),
        ("Yref", p.xyz_ref[1]),
        ("Zref", p.xyz_ref[2]),
        ("Alpha", p.alpha / DTR),
        ("pb/2V", dir * w.x * refs.bref / 2.0),
        ("p'b/2V", dir * (w.x * ca + w.z * sa) * refs.bref / 2.0),
        ("Beta", p.beta / DTR),
        ("qc/2V", w.y * refs.cref / 2.0),
        ("Mach", p.mach),
        ("rb/2V", dir * w.z * refs.bref / 2.0),
        ("r'b/2V", dir * (w.z * ca - w.x * sa) * refs.bref / 2.0),
        ("CXtot", dir * cf.x),
        ("Cltot", dir * cm.x),
        ("Cl'tot", dir * (cm.x * ca + cm.z * sa)),
        ("CYtot", cf.y),
        ("Cmtot", cm.y),
        ("CZtot", dir * cf.z),
        ("Cntot", dir * cm.z),
        ("Cn'tot", dir * (cm.z * ca - cm.x * sa)),
        ("CLtot", s.totals.loads.cl),
        ("CDtot", s.totals.loads.cd),
        ("CDvis", s.totals.cdv),
        ("CDind", s.totals.loads.cd - s.totals.cdv),
        ("CLff", ff.cl),
        ("CDff", ff.cd),
        ("CYff", ff.cy),
        ("e", ff.spanef),
    ]
}

/// The first 14 of [`ft_values`] are inputs (exact but for the degree
/// conversion); the rest are results.
const N_STATE: usize = 14;

/// The names of [`ft_values`], in order.
const FT_NAMES: [&str; 30] = [
    "Sref", "Cref", "Bref", "Xref", "Yref", "Zref", "Alpha", "pb/2V", "p'b/2V", "Beta", "qc/2V",
    "Mach", "rb/2V", "r'b/2V", "CXtot", "Cltot", "Cl'tot", "CYtot", "Cmtot", "CZtot", "Cntot",
    "Cn'tot", "CLtot", "CDtot", "CDvis", "CDind", "CLff", "CDff", "CYff", "e",
];

fn scalar(t: &MrfFile, what: &str, k: &str) -> f64 {
    t.scalar(k).unwrap_or_else(|| panic!("{what}: no {k}"))
}

/// The size FT results are measured against: the largest total AVL
/// printed, at least 1e-3.
fn ft_size(what: &str, ft: &MrfFile) -> f64 {
    FT_NAMES[N_STATE..]
        .iter()
        .fold(1e-3f64, |a, k| a.max(scalar(ft, what, k).abs()))
}

/// Compares the numbers of [`ft_values`] with AVL's; returns the worst
/// result error as a fraction of [`ft_size`].
fn compare_values(what: &str, ours: &[(&'static str, f64)], ft: &MrfFile) -> Result<f64, String> {
    let size = ft_size(what, ft);
    let mut worst = 0.0f64;
    for (i, (k, got)) in ours.iter().enumerate() {
        let want = scalar(ft, what, k);
        let (err, tol) = if i < N_STATE {
            ((got - want).abs(), 1e-14 * want.abs().max(1.0))
        } else {
            ((got - want).abs() / size, TOL)
        };
        if i >= N_STATE {
            worst = worst.max(err);
        }
        // A NaN is an error too.
        if err.is_nan() || err > tol {
            return Err(format!("{what}: {k} {got:e} vs {want:e} (error {err:e})"));
        }
    }
    Ok(worst)
}

/// Compares a solution with AVL's FT output; returns the values compared
/// and the worst result error as a fraction of the largest total.
fn compare_ft(
    what: &str,
    case: &Case,
    p: &OperatingPoint,
    s: &Solution,
    ft: &MrfFile,
) -> Result<(usize, f64), String> {
    let ours = ft_values(case, p, s);
    let worst = compare_values(what, &ours, ft)?;
    let names: Vec<String> = case
        .avl
        .control_names()
        .iter()
        .map(|n| n.to_string())
        .collect();
    let avl_names: Vec<String> = ft.controls.iter().map(|c| c.0.clone()).collect();
    if names != avl_names {
        return Err(format!("{what}: controls {names:?} vs {avl_names:?}"));
    }
    for ((name, want), got) in ft.controls.iter().zip(&p.delcon) {
        if got.to_bits() != want.to_bits() {
            return Err(format!("{what}: {name} {got:e} vs {want:e}"));
        }
    }
    if p.delcon.len() != ft.controls.len() || !ft.designs.iter().all(|d| d.1 == 0.0) {
        return Err(format!("{what}: deflection counts or design values"));
    }
    Ok((ours.len() + ft.controls.len(), worst))
}

#[test]
fn direct_run_cases_give_avls_ft_output() {
    let mut values = 0;
    let mut worst = 0.0f64;
    for (name, ir) in CASES {
        let (case, _, point, sol) = solve_case(name, ir);
        let reference = reference_case(name).unwrap();
        // AVL ran every run case of the sample.
        assert_eq!(reference.forces.len(), 1, "{name}");
        let ft = &reference.forces[ir - 1];
        assert!(
            ft.text.iter().any(|l| l.contains("Standard axis")),
            "{name}: AVL's default axes"
        );
        let what = format!("{name} ft-{ir}");
        let (n, w) = compare_ft(&what, &case, &point, &sol, ft).unwrap_or_else(|e| panic!("{e}"));
        values += n;
        worst = worst.max(w);
    }
    // 30 numbers per FT file, and vanilla2's four deflections.
    assert_eq!(values, 3 * 30 + 4);
    eprintln!("worst FT error: {worst:e} of the case's largest total");
}

/// The run case decides the reference point, not the `.avl` file: circle's
/// `.avl` file says 0.5, its run case 0.25, and AVL's numbers need 0.25.
#[test]
fn the_run_cases_reference_point_mach_and_cdo_count() {
    let (case, mesh, point, _) = solve_case("circle", 1);
    assert_eq!(case.avl.header.xyz_ref, [0.5, 0.0, 0.0]);
    assert_eq!(point.xyz_ref, [0.25, 0.0, 0.0]);
    let reference = reference_case("circle").unwrap();
    let ft = &reference.forces[0];
    let run = |p: &OperatingPoint| solve(&case.avl, &mesh, p, &[]).unwrap();

    // With the file's reference point the pitching moment is off, by the
    // moment of the force: Cm' = Cm - dx CFz / Cref for a shift dx.
    let mut moved = point.clone();
    moved.xyz_ref = case.avl.header.xyz_ref;
    let (base, off) = (run(&point), run(&moved));
    let err = compare_ft("circle", &case, &moved, &off, ft).unwrap_err();
    assert!(err.starts_with("circle: Xref "), "{err}");
    let refs = references(&case.avl.header);
    let want = base.totals.loads.cm.y + 0.25 * base.totals.loads.cf.z / refs.cref;
    let got = off.totals.loads.cm.y;
    assert!((got - want).abs() <= 1e-13, "{got:e} vs {want:e}");
    assert!((got - base.totals.loads.cm.y).abs() > 0.05);
    assert_eq!(off.totals.loads.cf, base.totals.loads.cf);

    // CDo adds to the drag along the freestream, and nothing else.
    let mut drag = point.clone();
    drag.cdref = 0.0125;
    let d = run(&drag);
    assert!((d.totals.loads.cd - base.totals.loads.cd - 0.0125).abs() <= 1e-15);
    assert!((d.totals.cdv - 0.0125).abs() <= 1e-15);
    assert_eq!(d.totals.loads.cl.to_bits(), base.totals.loads.cl.to_bits());
    assert!(
        compare_ft("circle", &case, &drag, &d, ft)
            .unwrap_err()
            .contains("CXtot")
    );

    // A Mach number changes the loading: Prandtl-Glauert raises the lift,
    // by about 3% at Mach 0.6 for this aspect ratio of 1.27 (Helmbold's
    // lift slope 2 pi A / (2 + sqrt(A^2 beta^2 + 4)) gives 1.030).
    let mut fast = point.clone();
    fast.mach = 0.6;
    let f = run(&fast);
    let ratio = f.totals.loads.cl / base.totals.loads.cl;
    assert!(ratio > 1.02 && ratio < 1.06, "{ratio}");
    assert!(
        compare_ft("circle", &case, &fast, &f, ft)
            .unwrap_err()
            .contains("Mach")
    );

    // And a small error in any state value is seen by the comparison.
    for k in 0..5 {
        let mut p = point.clone();
        match k {
            0 => p.alpha += 1e-9,
            1 => p.beta += 1e-9,
            2 => p.wrot.x += 1e-9,
            3 => p.wrot.y += 1e-9,
            _ => p.wrot.z += 1e-9,
        }
        assert!(
            compare_ft("circle", &case, &p, &run(&p), ft).is_err(),
            "state value {k}"
        );
    }
    // Mach 1 and above has no Prandtl-Glauert factor.
    fast.mach = 1.0;
    assert!(matches!(
        solve(&case.avl, &mesh, &fast, &[]),
        Err(SolveError::Mach(_))
    ));
}

/// A run file holding one case: `case`'s case `ir` (from 0), or AVL's
/// default case when the sample has no run file.
fn tables_of(case: &Case, mesh: &Mesh, ir: usize) -> RunTables {
    match &case.run {
        RunFile::Read { tables, .. } => {
            let mut t = RunTables::zeroed(mesh.n_controls);
            t.nrun = 1;
            t.icon[0] = tables.icon[ir].clone();
            t.conval[0] = tables.conval[ir].clone();
            t.parval[0] = tables.parval[ir];
            t
        }
        _ => {
            assert_eq!(ir, 0);
            let h = &case.avl.header;
            let mut t = RunTables::zeroed(mesh.n_controls);
            t.nrun = 1;
            for (iv, v) in Variable::ALL.iter().enumerate() {
                t.icon[0][iv] = v.default_constraint().index();
            }
            for n in 1..=mesh.n_controls {
                t.icon[0][Variable::ALL.len() + n - 1] = ICTOT + n;
            }
            t.parval[0][Parameter::Mach as usize] = h.mach;
            t.parval[0][Parameter::XCg as usize] = h.xyz_ref[0];
            t.parval[0][Parameter::YCg as usize] = h.xyz_ref[1];
            t.parval[0][Parameter::ZCg as usize] = h.xyz_ref[2];
            t.parval[0][Parameter::Cd0 as usize] = h.cdp_used();
            t
        }
    }
}

fn read(tables: RunTables) -> RunFile {
    RunFile::Read {
        tables,
        report: RunGetReport {
            messages: Vec::new(),
            warnings: Vec::new(),
            error: None,
            latin1: false,
        },
    }
}

/// The outputs the `ST` listing differentiates: CL, CY, CD, Cl', Cm, Cn'
/// in stability axes, then the Trefftz-plane drag and span efficiency
/// (which it lists for the controls only).
fn st_outputs(p: &OperatingPoint, s: &Solution) -> [f64; 8] {
    let dir = AxisOptions::default().dir();
    let (ca, sa) = (p.alpha.cos(), p.alpha.sin());
    let l = &s.totals.loads;
    [
        l.cl,
        l.cy,
        l.cd,
        dir * (l.cm.x * ca + l.cm.z * sa),
        l.cm.y,
        dir * (l.cm.z * ca - l.cm.x * sa),
        s.far_field.value.cd,
        s.far_field.value.spanef,
    ]
}

const ST_ROWS: [&str; 6] = ["CL", "CY", "CD", "Cl", "Cm", "Cn"];

/// The control rows of the ST listing, in [`st_outputs`] order.
const ST_CONTROL_ROWS: [&str; 8] = [
    "CLd*", "CYd*", "CDd*", "Cld*", "Cmd*", "Cnd*", "CDffd*", "ed*",
];

/// The run case's own values drive the solve as AVL's do: stepping a run
/// case's alpha, beta, `pb/2V`, `qc/2V`, `rb/2V` or a deflection up and
/// down changes the totals at the rates AVL's ST output lists. This checks
/// the degrees, the sign of beta, the stability-axis rates with their
/// standard-axis signs at nonzero alpha (circle and square), and each
/// control's deflection, none of which the all-zero reference states can
/// show.
#[test]
fn stepping_the_run_case_gives_avls_st_derivatives() {
    let mut checked = 0;
    let mut worst = [0.0f64; 3];
    for (name, ir) in CASES {
        let (case, mesh) = load_case(name);
        let st = &reference_case(name).unwrap().stability[ir - 1];
        let base = tables_of(&case, &mesh, ir - 1);
        // The rebuilt run file gives the same operating point.
        let direct = point_of(&case, &mesh, ir - 1).unwrap();
        let h = &case.avl.header;
        let again = |t: &RunTables| {
            operating_point(
                &read(t.clone()),
                h,
                mesh.n_controls,
                0,
                AxisOptions::default(),
            )
            .unwrap()
        };
        assert_eq!(again(&base), direct, "{name}");
        let outputs = |ic: usize, step: f64| {
            let mut t = base.clone();
            t.conval[0][ic - 1] += step;
            let p = again(&t);
            let s = solve(&case.avl, &mesh, &p, &vec![0.0; mesh.n_designs]).unwrap();
            st_outputs(&p, &s)
        };
        // The totals are quadratic in the rates, so a central difference
        // is exact but for rounding; in the angles it has a step error.
        for (c, suffix, step, per, tol, w) in [
            (Constraint::Alpha, "a", 1e-3, DTR, 1e-9, 0),
            (Constraint::Beta, "b", 1e-3, DTR, 1e-9, 0),
            (Constraint::RollRate, "p", 1e-2, 1.0, 1e-12, 1),
            (Constraint::PitchRate, "q", 1e-2, 1.0, 1e-12, 1),
            (Constraint::YawRate, "r", 1e-2, 1.0, 1e-12, 1),
        ] {
            let (up, down) = (outputs(c.index(), step), outputs(c.index(), -step));
            let want: Vec<f64> = ST_ROWS
                .iter()
                .map(|r| scalar(st, name, &format!("{r}{suffix}")))
                .collect();
            let size = want.iter().fold(1e-2f64, |a, x| a.max(x.abs()));
            for (k, r) in ST_ROWS.iter().enumerate() {
                let got = (up[k] - down[k]) / (2.0 * step * per);
                let err = (got - want[k]).abs() / size;
                worst[w] = worst[w].max(err);
                assert!(
                    err <= tol,
                    "{name}: {r}{suffix} {got:e} vs {:e} ({err:e})",
                    want[k]
                );
                checked += 1;
            }
        }
        // The controls, per degree: the totals and the Trefftz drag are
        // quadratic in the deflection too; the span efficiency is a
        // ratio, so its difference has a step error.
        assert_eq!(st.control_names.len(), mesh.n_controls, "{name}");
        for n in 0..mesh.n_controls {
            let ic = ICTOT + n + 1;
            let slope = |step: f64| {
                let (up, down) = (outputs(ic, step), outputs(ic, -step));
                std::array::from_fn::<f64, 8, _>(|k| (up[k] - down[k]) / (2.0 * step))
            };
            let (wide, narrow) = (slope(0.25), slope(0.01));
            let want: Vec<f64> = ST_CONTROL_ROWS
                .iter()
                .map(|r| st.vector(r).unwrap_or_else(|| panic!("{name}: {r}"))[n])
                .collect();
            let size = want[..7].iter().fold(1e-3f64, |a, x| a.max(x.abs()));
            for (k, r) in ST_CONTROL_ROWS.iter().enumerate() {
                let (got, err, tol, w) = if k < 7 {
                    (wide[k], (wide[k] - want[k]).abs() / size, 1e-12, 1)
                } else {
                    let scale = want[k].abs().max(1e-3);
                    (narrow[k], (narrow[k] - want[k]).abs() / scale, 2e-6, 2)
                };
                worst[w] = worst[w].max(err);
                assert!(
                    err <= tol,
                    "{name}: {r} of control {} {got:e} vs {:e} ({err:e})",
                    n + 1,
                    want[k]
                );
                checked += 1;
            }
        }
    }
    // Five state values by six outputs per case, and vanilla2's four
    // controls by eight outputs.
    assert_eq!(checked, 3 * 5 * 6 + 4 * 8);
    eprintln!(
        "worst ST difference: angles {:e}, rates and controls {:e} of the largest in the group, span efficiency {:e}",
        worst[0], worst[1], worst[2]
    );
}

/// The three cases are in T089's list of untrimmed cases with the values
/// the harness finds.
#[test]
fn the_cases_are_in_the_untrimmed_list_with_these_values() {
    let list =
        std::fs::read_to_string(workspace_root().join("tests/data/untrimmed-cases.txt")).unwrap();
    for (name, ir) in CASES {
        let (case, mesh) = load_case(name);
        let p = point_of(&case, &mesh, ir - 1).unwrap();
        let refs = references(&case.avl.header);
        let prefix = format!("{name} {ir}: ");
        let line = list
            .lines()
            .find(|l| l.starts_with(&prefix))
            .unwrap_or_else(|| panic!("{name} {ir} is not listed"));
        let listed: Vec<(&str, f64)> = line[prefix.len()..]
            .split_whitespace()
            .map(|kv| {
                let (k, v) = kv.split_once('=').unwrap();
                (k, v.parse().unwrap())
            })
            .collect();
        let dir = AxisOptions::default().dir();
        let (ca, sa) = (p.alpha.cos(), p.alpha.sin());
        let mut ours = vec![
            ("alpha".to_string(), p.alpha / DTR),
            ("beta".to_string(), p.beta / DTR),
            (
                "pb/2V".to_string(),
                dir * (p.wrot.x * ca + p.wrot.z * sa) * refs.bref / 2.0,
            ),
            ("qc/2V".to_string(), p.wrot.y * refs.cref / 2.0),
            (
                "rb/2V".to_string(),
                dir * (p.wrot.z * ca - p.wrot.x * sa) * refs.bref / 2.0,
            ),
        ];
        let names = case.avl.control_names();
        ours.extend(
            names
                .iter()
                .zip(&p.delcon)
                .map(|(n, d)| (n.to_string(), *d)),
        );
        assert_eq!(ours.len(), listed.len(), "{name}");
        for ((k, got), (lk, want)) in ours.iter().zip(&listed) {
            assert_eq!(k, lk, "{name}");
            assert!(
                (got - want).abs() <= 1e-14 * want.abs().max(1.0),
                "{name}: {k} {got:e} vs {want:e}"
            );
        }
    }
}

#[test]
fn run_cases_that_are_not_direct_are_refused_with_the_reason() {
    // vanilla's first run case trims: alpha is driven by CL.
    let (case, mesh) = load_case("vanilla");
    let e = point_of(&case, &mesh, 0).unwrap_err();
    assert_eq!(
        e,
        DirectError::Trimmed {
            variable: 0,
            constraint: Constraint::Cl.index()
        }
    );
    assert_eq!(
        e.to_string(),
        "alpha is driven by constraint 6: the case needs trim"
    );
    // With alpha set directly, the next trimmed variable is named: the
    // aileron (control 2, variable 7) is driven by the rolling moment.
    let mut t = tables_of(&case, &mesh, 0);
    t.icon[0][0] = Constraint::Alpha.index();
    let h = &case.avl.header;
    let point = |t: &RunTables, n: usize, ir: usize| {
        operating_point(&read(t.clone()), h, n, ir, AxisOptions::default())
    };
    assert_eq!(
        point(&t, mesh.n_controls, 0),
        Err(DirectError::Trimmed {
            variable: 6,
            constraint: Constraint::RollMoment.index()
        })
    );
    // A variable the file never set.
    t.icon[0][1] = 0;
    let e = point(&t, mesh.n_controls, 0).unwrap_err();
    assert_eq!(e, DirectError::Unset { variable: 1 });
    assert_eq!(e.to_string(), "beta has no constraint");
    // T3564: each by its name in the run file, a control by its place.
    let names: Vec<String> = (0..7)
        .map(|variable| DirectError::Unset { variable }.to_string())
        .collect();
    let want = [
        "alpha",
        "beta",
        "pb/2V",
        "qc/2V",
        "rb/2V",
        "control 1",
        "control 2",
    ];
    assert_eq!(names, want.map(|n| format!("{n} has no constraint")));
    let trimmed = DirectError::Trimmed {
        variable: 6,
        constraint: Constraint::RollMoment.index(),
    };
    assert_eq!(
        trimmed.to_string(),
        "control 2 is driven by constraint 8: the case needs trim"
    );
    // A case past the end, with and without a run file.
    let e = point_of(&case, &mesh, 5).unwrap_err();
    assert_eq!(e, DirectError::NoSuchCase { case: 5, nrun: 5 });
    assert_eq!(e.to_string(), "run case 6 does not exist (5 read)");
    let (v2, m2) = load_case("vanilla2");
    assert!(matches!(v2.run, RunFile::Missing));
    assert_eq!(
        point_of(&v2, &m2, 1),
        Err(DirectError::NoSuchCase { case: 1, nrun: 1 })
    );
    // Tables read for another number of controls.
    let e = point(&t, mesh.n_controls + 1, 0).unwrap_err();
    assert_eq!(
        e,
        DirectError::Controls {
            expected: mesh.n_controls + 1,
            found: mesh.n_controls
        }
    );
    assert_eq!(
        e.to_string(),
        "the run cases hold 4 controls, the configuration 5"
    );
}

#[test]
fn deflection_counts_must_fit_the_mesh() {
    let (case, mesh, point, _) = solve_case("vanilla2", 1);
    assert_eq!(mesh.n_controls, 4);
    let mut short = point.clone();
    short.delcon.pop();
    let e = solve(&case.avl, &mesh, &short, &[]).unwrap_err();
    assert_eq!(
        e,
        SolveError::Deflections {
            controls: (3, 4),
            designs: (0, 0)
        }
    );
    assert_eq!(
        e.to_string(),
        "3 control deflections for 4 controls, 0 design values for 0 design variables"
    );
    assert!(solve(&case.avl, &mesh, &point, &[0.0]).is_err());
}

/// The default case without a run file is the `.avl` file's own Mach,
/// reference point and `CDp`, all else zero (RUNINI).
#[test]
fn without_a_run_file_the_default_case_is_the_avl_files() {
    let (case, mesh) = load_case("vanilla2");
    let p = point_of(&case, &mesh, 0).unwrap();
    let h = &case.avl.header;
    assert_eq!(p.xyz_ref, h.xyz_ref);
    assert_eq!(p.mach.to_bits(), h.mach.to_bits());
    assert_eq!(p.cdref.to_bits(), h.cdp_used().to_bits());
    assert_eq!(p.delcon, vec![0.0; 4]);
    for v in [p.alpha, p.beta, p.wrot.x, p.wrot.y, p.wrot.z] {
        assert_eq!(v.to_bits(), 0.0f64.to_bits());
    }
    // A header with other values gives them to the default case.
    let mut other = h.clone();
    other.mach = 0.3;
    other.xyz_ref = [1.0, 2.0, 3.0];
    other.cdp = Some(0.02);
    let q = operating_point(&case.run, &other, 4, 0, AxisOptions::default()).unwrap();
    assert_eq!((q.mach, q.xyz_ref, q.cdref), (0.3, [1.0, 2.0, 3.0], 0.02));
}

/// What one untrimmed case gave: the number of values compared, the
/// worst result error, and the features it exercises.
struct CaseResult {
    what: String,
    values: usize,
    worst: f64,
    features: [bool; 8],
}

/// The features counted over the untrimmed cases, in `CaseResult` order.
const FEATURES: [&str; 8] = [
    "a run file",
    "a reference point moved by the run case",
    "controls",
    "design variables",
    "bodies",
    "a drag polar",
    "a y symmetry plane",
    "a z symmetry plane or ground",
];

fn check_untrimmed(name: &str, ir: usize) -> Result<CaseResult, String> {
    let what = format!("{name} ft-{ir}");
    let (case, mesh) = load_case(name);
    let point = point_of(&case, &mesh, ir - 1).map_err(|e| format!("{what}: {e}"))?;
    let sol = solve(&case.avl, &mesh, &point, &vec![0.0; mesh.n_designs])
        .map_err(|e| format!("{what}: {e}"))?;
    let reference = reference_case(name).map_err(|e| format!("{what}: {e:?}"))?;
    let ft = &reference.forces[ir - 1];
    let (values, worst) = compare_ft(&what, &case, &point, &sol, ft)?;

    // The comparison sees an error of 1e-9 of the largest total in any
    // single result, so an empty list of differences means something.
    let ours = ft_values(&case, &point, &sol);
    let size = ft_size(&what, ft);
    for i in N_STATE..ours.len() {
        let mut off = ours.clone();
        off[i].1 += 1e-9 * size;
        match compare_values(&what, &off, ft) {
            Err(e) if e.starts_with(&format!("{what}: {} ", FT_NAMES[i])) => {}
            other => return Err(format!("{what}: a shifted {} gave {other:?}", FT_NAMES[i])),
        }
    }
    let h = &case.avl.header;
    Ok(CaseResult {
        what,
        values,
        worst,
        features: [
            matches!(case.run, RunFile::Read { .. }),
            point.xyz_ref != h.xyz_ref,
            mesh.n_controls > 0,
            mesh.n_designs > 0,
            !mesh.bodies.is_empty(),
            mesh.strips.iter().any(|s| s.viscous),
            h.iysym != 0,
            h.izsym != 0,
        ],
    })
}

/// T331: every untrimmed reference case, from its files to AVL's FT
/// output. The list of differences must be empty.
#[test]
fn every_untrimmed_reference_case_gives_avls_ft_output() {
    use rayon::prelude::*;
    let cases = untrimmed_cases();
    assert_eq!(cases.len(), 43);
    let results: Vec<Result<CaseResult, String>> = cases
        .par_iter()
        .map(|(name, ir)| check_untrimmed(name, *ir))
        .collect();
    let differences: Vec<&String> = results.iter().filter_map(|r| r.as_ref().err()).collect();
    assert!(
        differences.is_empty(),
        "{} of {} cases differ:\n{}",
        differences.len(),
        cases.len(),
        differences
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    let ok: Vec<&CaseResult> = results.iter().map(|r| r.as_ref().unwrap()).collect();
    let values: usize = ok.iter().map(|r| r.values).sum();
    let worst = ok
        .iter()
        .max_by(|a, b| a.worst.total_cmp(&b.worst))
        .unwrap();
    eprintln!(
        "{values} values; worst FT error {:e} of the largest total ({})",
        worst.worst, worst.what
    );
    let counts: Vec<usize> = (0..FEATURES.len())
        .map(|k| ok.iter().filter(|r| r.features[k]).count())
        .collect();
    for (f, n) in FEATURES.iter().zip(&counts) {
        eprintln!("{n:3} cases with {f}");
    }
    // 30 numbers per FT output plus every deflection; and what the 43
    // cases cover, so a change of the reference set shows here.
    assert_eq!(values, 1350);
    assert_eq!(counts, [4, 1, 26, 5, 3, 2, 10, 2]);
}
