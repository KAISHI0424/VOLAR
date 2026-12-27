//! T802: geometry sensitivities by central differences
//! (`volar_aero::geomsens`): against the analytic 1/Sref scaling, a fine
//! finite-difference reference on plane, and serial runs.

use std::path::{Path, PathBuf};
use volar_aero::exec::{AxisOptions, CaseValues, case_values};
use volar_aero::geomsens::{COLUMNS, default_step, outputs, sensitivities};
use volar_aero::sweep::{DERIVATIVES, OUTPUTS};
use volar_io::avl::{AvlFile, parse_avl, set_model_value};

fn runs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs")
}

/// plane.avl at alpha 4, beta 2 (no run file: plane.run's cases trim).
fn plane() -> (AvlFile, CaseValues) {
    let text = std::fs::read_to_string(runs().join("plane.avl")).unwrap();
    let avl = parse_avl(&text).unwrap();
    let run = volar_io::case::RunFile::Missing;
    let n = avl.control_names().len();
    let mut base = case_values(&run, &avl.header, n, 0).unwrap();
    base.alpha = 4.0;
    base.beta = 2.0;
    (avl, base)
}

fn sens(avl: &AvlFile, base: &CaseValues, paths: &[(&str, Option<f64>)]) -> Vec<[f64; COLUMNS]> {
    let p: Vec<(String, Option<f64>)> = paths.iter().map(|(s, h)| ((*s).to_string(), *h)).collect();
    sensitivities(
        avl,
        &runs(),
        false,
        base,
        &[],
        &p,
        AxisOptions::default(),
        false,
    )
    .unwrap()
    .into_iter()
    .map(|s| s.derivatives.unwrap())
    .collect()
}

/// Every coefficient is divided by Sref, so d/dSref = -value/Sref; the
/// span efficiency e does not change.
#[test]
fn sref_scaling_is_analytic() {
    let (avl, base) = plane();
    let f = outputs(
        &avl,
        &runs(),
        false,
        &base,
        &[],
        AxisOptions::default(),
        false,
    )
    .unwrap();
    let d = sens(&avl, &base, &[("Sref", None)])[0];
    let sref = 12.0;
    let names: Vec<&str> = OUTPUTS.iter().chain(&DERIVATIVES).copied().collect();
    let scale = f.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    for k in 0..COLUMNS {
        let want = if names[k] == "e" { 0.0 } else { -f[k] / sref };
        assert!(
            (d[k] - want).abs() <= 1e-6 * scale,
            "{}: {} vs {want}",
            names[k],
            d[k]
        );
    }
}

/// WING.section2.chord and STAB.translate_x against a fine reference:
/// Richardson's extrapolation of central differences with steps 4e-3 and
/// 2e-3 (error O(h^4)); the default step agrees to 1e-6 of each column's
/// scale.
#[test]
fn matches_a_fine_finite_difference_reference() {
    let (avl, base) = plane();
    for path in ["WING.section2.chord", "STAB.translate_x", "WING.angle"] {
        let got = sens(&avl, &base, &[(path, None)])[0];
        let coarse = sens(&avl, &base, &[(path, Some(4e-3))])[0];
        let fine = sens(&avl, &base, &[(path, Some(2e-3))])[0];
        let f = outputs(
            &avl,
            &runs(),
            false,
            &base,
            &[],
            AxisOptions::default(),
            false,
        )
        .unwrap();
        for k in 0..COLUMNS {
            let reference = (4.0 * fine[k] - coarse[k]) / 3.0;
            let scale = f[k].abs().max(reference.abs()).max(1e-3);
            assert!(
                (got[k] - reference).abs() <= 1e-6 * scale,
                "{path} column {k}: {} vs {reference}",
                got[k]
            );
        }
        // The geometry moves the forces: some column is far from zero.
        assert!(got.iter().any(|v| v.abs() > 1e-3), "{path}: {got:?}");
    }
}

/// The paths in parallel equal each alone, bit for bit, in order.
#[test]
fn parallel_equals_serial() {
    let (avl, base) = plane();
    let paths = [
        ("WING.section2.chord", None),
        ("Sref", Some(0.01)),
        ("FIN.section1.rudder.gain", None),
        ("STAB.scale_y", None),
    ];
    let all = sens(&avl, &base, &paths);
    for (k, p) in paths.iter().enumerate() {
        let one = sens(&avl, &base, std::slice::from_ref(p))[0];
        assert_eq!(all[k].map(f64::to_bits), one.map(f64::to_bits), "{}", p.0);
    }
    // A central difference by hand.
    let x = 0.7;
    let h = default_step(x);
    let side = |v: f64| {
        let mut f = avl.clone();
        set_model_value(&mut f, "WING.section2.chord", v).unwrap();
        outputs(
            &f,
            &runs(),
            false,
            &base,
            &[],
            AxisOptions::default(),
            false,
        )
        .unwrap()
    };
    let (plus, minus) = (side(x + h), side(x - h));
    for k in 0..COLUMNS {
        assert_eq!(all[0][k], (plus[k] - minus[k]) / ((x + h) - (x - h)));
    }
}

/// T3039: many paths take their sides' matrices from the unedited model's
/// setup, one path alone builds its own: the same numbers bit for bit, for
/// every path of plane's shape and its reference values, exact and fast,
/// with a tolerance, and trimmed.
#[test]
fn many_paths_equal_each_path_alone() {
    use volar_aero::geomsens::{estimated_sensitivities, trimmed_sensitivities};
    let (avl, base) = plane();
    let axes = AxisOptions::default();
    let mut names = volar_io::avl::shape_paths(&avl);
    assert!(names.len() > 40, "{}", names.len());
    names.extend(["Sref", "Bref", "Xref"].map(String::from));
    let paths: Vec<(String, Option<f64>)> = names.into_iter().map(|p| (p, None)).collect();
    for fast in [false, true] {
        let run = |p| sensitivities(&avl, &runs(), false, &base, &[], p, axes, fast).unwrap();
        let all = run(&paths);
        assert_eq!(all.len(), paths.len());
        for (one, got) in paths.iter().zip(&all) {
            assert!(got.derivatives.is_ok(), "{}", one.0);
            assert_eq!(&run(std::slice::from_ref(one))[0], got, "{} {fast}", one.0);
        }
    }
    let few = &paths[..12];
    let run = |p| {
        estimated_sensitivities(&avl, &runs(), false, &base, &[], p, 1e-6, axes, false).unwrap()
    };
    for (one, got) in few.iter().zip(run(few)) {
        assert_eq!(run(std::slice::from_ref(one))[0], got, "{}", one.0);
    }
    let case = volar_io::case::load(&runs().join("plane.avl")).unwrap();
    let n = avl.control_names().len();
    let c = volar_aero::exec::case_constraints(&case.run, &avl.header, n, 0).unwrap();
    let run =
        |p| trimmed_sensitivities(&avl, &runs(), false, &c, &[], p, None, axes, false).unwrap();
    for (one, got) in few.iter().zip(run(few)) {
        // Whole rows hold a NaN: there is no error bound without a tolerance.
        assert!(got.derivatives.is_ok(), "{}", one.0);
        let alone = &run(std::slice::from_ref(one))[0];
        assert_eq!(alone.derivatives, got.derivatives, "{}", one.0);
    }
}

#[test]
fn refusals_and_failed_sides() {
    let (avl, base) = plane();
    let run = |paths: &[(&str, Option<f64>)]| {
        let p: Vec<(String, Option<f64>)> =
            paths.iter().map(|(s, h)| ((*s).to_string(), *h)).collect();
        sensitivities(
            &avl,
            &runs(),
            false,
            &base,
            &[],
            &p,
            AxisOptions::default(),
            false,
        )
    };
    assert_eq!(
        run(&[("WING.chord", None)]).unwrap_err(),
        "`WING.chord`: `chord` is not a SURFACE key (angle, cspace, ydup, scale_x, scale_y, scale_z, translate_x, translate_y, translate_z, or sectionK.key); did you mean `sectionK.chord`?"
    );
    for h in [0.0, -1.0, f64::NAN] {
        assert_eq!(
            run(&[("Sref", Some(h))]).unwrap_err(),
            format!("`Sref`: the step must be positive, not {h}")
        );
    }
    // A side whose geometry can't be built: that path's message only.
    let src = "Three sections\n0.0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nW\n2 1.0 4 0.0\n\
               SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\nSECTION\n0 2 0 1 0\n";
    let w = parse_avl(src).unwrap();
    let p = vec![
        ("W.section2.yle".to_string(), Some(0.99)),
        ("W.section2.chord".to_string(), None),
    ];
    let mut wbase = base.clone();
    wbase.controls.clear();
    let s = sensitivities(
        &w,
        &runs(),
        false,
        &wbase,
        &[],
        &p,
        AxisOptions::default(),
        false,
    )
    .unwrap();
    let e = s[0].derivatives.as_ref().unwrap_err();
    assert!(
        e.starts_with("geometry: surface 'W': Nspanwise 4 is too few for its sections"),
        "{e}"
    );
    assert!(s[1].derivatives.is_ok(), "{:?}", s[1].derivatives);
    assert_eq!((s[0].value, s[0].step), (1.0, 0.99));
    assert_eq!(default_step(0.0), 1e-4);
    assert_eq!(default_step(-50.0), 5e-3);
}

/// T803: the error estimate bounds the true error where the derivative is
/// known: d/dSref = -value/Sref for every column (e: 0), and for Cref
/// dCm/dCref = -Cm/Cref with CL, CD and CY unchanged.
#[test]
fn error_estimate_bounds_the_true_error() {
    use volar_aero::geomsens::estimated_sensitivities;
    let (avl, base) = plane();
    let f = outputs(
        &avl,
        &runs(),
        false,
        &base,
        &[],
        AxisOptions::default(),
        false,
    )
    .unwrap();
    let names: Vec<&str> = OUTPUTS.iter().chain(&DERIVATIVES).copied().collect();
    for (h, tol) in [
        (None, 1e-6),
        (Some(0.5), 1e-6),
        (Some(2.0), 1e-3),
        (Some(0.5), 1e-12),
    ] {
        let p = vec![("Sref".to_string(), h), ("Cref".to_string(), h)];
        let est = estimated_sensitivities(
            &avl,
            &runs(),
            false,
            &base,
            &[],
            &p,
            tol,
            AxisOptions::default(),
            false,
        )
        .unwrap();
        let sref = &est[0];
        let d = sref.sensitivity.derivatives.as_ref().unwrap();
        for k in 0..COLUMNS {
            let want = if names[k] == "e" { 0.0 } else { -f[k] / 12.0 };
            assert!(
                (d[k] - want).abs() <= sref.error[k],
                "Sref {}: |{} - {want}| > {} (h {:?}, tol {tol})",
                names[k],
                d[k],
                sref.error[k],
                h
            );
        }
        let cref = &est[1];
        let d = cref.sensitivity.derivatives.as_ref().unwrap();
        for (name, want) in [("Cm", -f[4] / 1.0), ("CL", 0.0), ("CD", 0.0), ("CY", 0.0)] {
            let k = names.iter().position(|n| *n == name).unwrap();
            assert!(
                (d[k] - want).abs() <= cref.error[k],
                "Cref {name}: |{} - {want}| > {}",
                d[k],
                cref.error[k]
            );
        }
        // The bounds are small where the step is.
        for e in [sref, cref] {
            assert!(e.halvings <= volar_aero::geomsens::MAX_HALVINGS);
            assert!(e.error.iter().all(|x| x.is_finite() && *x > 0.0));
        }
    }
}

/// A coarse start is halved until the bound meets the tolerance; a loose
/// tolerance keeps the start.
#[test]
fn step_control_halves_until_the_tolerance() {
    use volar_aero::geomsens::estimated_sensitivities;
    let (avl, base) = plane();
    let run = |h: f64, tol: f64| {
        estimated_sensitivities(
            &avl,
            &runs(),
            false,
            &base,
            &[],
            &[("Sref".to_string(), Some(h))],
            tol,
            AxisOptions::default(),
            false,
        )
        .unwrap()
        .remove(0)
    };
    let loose = run(0.5, 1e-1);
    assert_eq!((loose.halvings, loose.sensitivity.step), (0, 0.5));
    let tight = run(2.0, 1e-7);
    assert!(tight.halvings > 0, "{}", tight.halvings);
    assert_eq!(
        tight.sensitivity.step,
        2.0 / f64::from(1u32 << tight.halvings)
    );
    let worst = tight
        .error
        .iter()
        .zip(tight.sensitivity.derivatives.as_ref().unwrap())
        .map(|(e, d)| e / d.abs().max(1e-3))
        .fold(0.0f64, f64::max);
    assert!(worst <= 1e-7 * 10.0, "{worst}");
    let e = estimated_sensitivities(
        &avl,
        &runs(),
        false,
        &base,
        &[],
        &[],
        0.0,
        AxisOptions::default(),
        false,
    )
    .unwrap_err();
    assert_eq!(e, "the tolerance must be positive, not 0");
}

/// T1557: plane.run's case 1 (alpha to CL, the controls to zero moments):
/// each path's sensitivity holds the balance (CL and the moments do not
/// move) and obeys the chain rule: a column's trimmed derivative is its
/// derivative at the fixed trimmed state plus its slopes along alpha and
/// the elevator times theirs.
#[test]
fn trimmed_sensitivities_hold_the_balance_and_the_chain_rule() {
    use volar_aero::exec::{TRIM_ITERATIONS, case_constraints};
    use volar_aero::geomsens::{trimmed_columns, trimmed_outputs, trimmed_sensitivities};
    use volar_aero::sweep::solve_grid;
    let case = volar_io::case::load(&runs().join("plane.avl")).unwrap();
    let avl = &case.avl;
    let controls = avl.control_names();
    let base = case_constraints(&case.run, &avl.header, controls.len(), 0).unwrap();
    let axes = AxisOptions::default();
    let names = trimmed_columns(&base, &controls);
    assert_eq!(
        names[COLUMNS..],
        [
            "Cl_std",
            "Cl_stab",
            "Cn_std",
            "Cn_stab",
            "trim(alpha)",
            "trim(aileron)",
            "trim(elevator)",
            "trim(rudder)"
        ]
    );
    let at = |n: &str| names.iter().position(|c| c == n).unwrap();
    let paths = ["WING.section2.chord", "STAB.translate_x", "Sref"];
    let p: Vec<(String, Option<f64>)> = paths.iter().map(|s| ((*s).to_string(), None)).collect();
    let got =
        trimmed_sensitivities(avl, &runs(), false, &base, &[], &p, None, axes, false).unwrap();
    // The trimmed state, and the outputs' slopes along alpha and elevator
    // there (per degree) on the unchanged geometry.
    let mesh = volar_geom::mesh::Mesh::from_avl(avl, &runs(), false).unwrap();
    let start = volar_aero::Session::new().start(&base, controls.len());
    let t = volar_aero::exec(
        avl,
        &mesh,
        &base.icon,
        &base.conval,
        &start,
        &[],
        TRIM_ITERATIONS,
        axes,
        base.xyz_ref,
    )
    .unwrap();
    let state = |file: &AvlFile, point: &volar_aero::OperatingPoint| -> [f64; 10] {
        let mesh = volar_geom::mesh::Mesh::from_avl(file, &runs(), false).unwrap();
        let (r, _) = solve_grid(file, &mesh, std::slice::from_ref(point), &[], false);
        volar_aero::sweep::row(point, &r[0]).result.unwrap()
    };
    let slope = |alpha: f64, elevator: f64| -> [f64; 10] {
        let moved = |s: f64| {
            let mut q = t.point.clone();
            q.alpha += s * alpha.to_radians();
            q.delcon[1] += s * elevator;
            state(avl, &q)
        };
        let (a, b) = (moved(1.0), moved(-1.0));
        std::array::from_fn(|k| (a[k] - b[k]) / (2.0 * (alpha + elevator)))
    };
    let (by_alpha, by_elevator) = (slope(1e-3, 0.0), slope(0.0, 1e-3));
    for (path, s) in paths.iter().zip(&got) {
        assert_eq!((s.path.as_str(), s.step), (*path, default_step(s.value)));
        assert!(s.error.is_empty() && s.halvings == 0);
        let d = s.derivatives.as_ref().unwrap();
        assert_eq!(d.len(), names.len());
        for zero in ["CL", "Cl", "Cm", "Cn"] {
            assert!(d[at(zero)].abs() < 1e-6, "{path} {zero}: {}", d[at(zero)]);
        }
        let (da, de) = (d[at("trim(alpha)")], d[at("trim(elevator)")]);
        assert!(da.abs() > 1e-3, "{path}: alpha does not move, {da}");
        let h = s.step;
        let fixed = |v: f64| {
            let mut f = avl.clone();
            set_model_value(&mut f, path, v).unwrap();
            state(&f, &t.point)
        };
        let (up, down) = (fixed(s.value + h), fixed(s.value - h));
        for k in 0..10 {
            let partial = (up[k] - down[k]) / (2.0 * h);
            let want = partial + by_alpha[k] * da + by_elevator[k] * de;
            assert!(
                (d[k] - want).abs() < 2e-6 * d[k].abs().max(1.0),
                "{path} {}: {} {want}",
                names[k],
                d[k]
            );
        }
    }
    // The drag at a fixed lift does change: the check is not all zeros.
    let cd = |k: usize| got[k].derivatives.as_ref().unwrap()[at("CDff")];
    assert!(cd(0).abs() > 1e-5, "{}", cd(0));
    // With a tolerance: the same derivatives within the two's bounds.
    let est = trimmed_sensitivities(
        avl,
        &runs(),
        false,
        &base,
        &[],
        &p[..1],
        Some(1e-4),
        axes,
        false,
    )
    .unwrap();
    let (e, g) = (&est[0], got[0].derivatives.as_ref().unwrap());
    assert_eq!(e.error.len(), names.len());
    for (k, d) in e.derivatives.as_ref().unwrap().iter().enumerate() {
        assert!(
            (d - g[k]).abs() <= 2.0 * e.error[k] + 1e-6 * d.abs().max(1.0),
            "{}: {d} {} (bound {})",
            names[k],
            g[k],
            e.error[k]
        );
    }
    // A side that can't trim gives its path AVL's message, the others stay.
    let mut far = base.clone();
    far.conval[5] = 50.0;
    let bad = trimmed_outputs(avl, &runs(), false, &far, &[], axes).unwrap_err();
    assert!(bad.contains("Cannot trim.  Alpha too large"), "{bad}");
    let s =
        trimmed_sensitivities(avl, &runs(), false, &far, &[], &p[..1], None, axes, false).unwrap();
    let mut up = avl.clone();
    set_model_value(&mut up, paths[0], s[0].value + s[0].step).unwrap();
    let side = trimmed_outputs(&up, &runs(), false, &far, &[], axes).unwrap_err();
    assert_ne!(side, bad);
    assert_eq!(s[0].derivatives, Err(side));
}
