//! T1611: the sensitivities of several states of one geometry share the
//! setups of the model and of each path's sides, and each state's numbers are
//! those of a call for it alone, bit for bit; T3601: so do states that are
//! trimmed. One test in its own binary, as the count of assemblies is per
//! process.

use volar_aero::exec::{AxisOptions, CaseValues, RunConstraints, case_constraints, case_values};
use volar_aero::full_assemblies;
use volar_aero::geomsens::{
    estimated_sensitivities, estimated_sensitivities_at, sensitivities, sensitivities_at,
    trimmed_sensitivities, trimmed_sensitivities_at,
};
use volar_aero::sweep::{run_sweep_file, run_sweep_file_with};
use volar_testdata::{runs_dir, test_id};

fn bits(d: &Result<[f64; volar_aero::geomsens::COLUMNS], String>) -> Result<Vec<u64>, String> {
    d.clone().map(|d| d.iter().map(|x| x.to_bits()).collect())
}

#[test]
fn the_states_of_a_geometry_share_its_setups() {
    let dir = std::env::temp_dir().join(format!("volar-sens-count-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("plane.avl"), dir.join("plane.avl")).unwrap();
    let case = volar_io::case::load(&dir.join("plane.avl")).unwrap();
    let n = case.avl.control_names().len();
    let base = case_values(&case.run, &case.avl.header, n, 0).unwrap();
    let paths = |all: &[&str]| -> Vec<(String, Option<f64>)> {
        all.iter().map(|p| (p.to_string(), None)).collect()
    };
    let axes = AxisOptions::default();

    // States with two Mach numbers and two reference points, one of them
    // supersonic, which no setup takes.
    let state = |alpha: f64, mach: f64, xref: f64| {
        let mut s: CaseValues = base.clone();
        (s.alpha, s.beta, s.mach) = (alpha, 0.5 * alpha, mach);
        s.xyz_ref[0] = xref;
        s.controls[0] = 2.0 * alpha;
        s
    };
    let states = [
        state(-4.0, 0.0, 0.1),
        state(3.0, 0.3, 0.1),
        state(0.0, 0.0, 0.1),
        state(2.0, 1.2, 0.1),
        state(9.0, 0.3, 0.2),
        state(20.0, 0.0, 0.1),
        state(5.0, 0.3, 0.1),
    ];
    for of in [
        paths(&["WING.section2.chord"]),
        // Of the header and of the geometry; a step to a Mach number below 0.
        paths(&["Mach", "Xref", "WING.angle", "WING.section1.xle"]),
    ] {
        for fast in [false, true] {
            let at = |s: &[CaseValues]| {
                sensitivities_at(&case.avl, &dir, false, s, &[], &of, axes, fast).unwrap()
            };
            let together = at(&states);
            assert_eq!(together.len(), states.len());
            for (k, s) in states.iter().enumerate() {
                let alone = sensitivities(&case.avl, &dir, false, s, &[], &of, axes, fast).unwrap();
                assert_eq!(together[k].len(), of.len());
                for (a, b) in together[k].iter().zip(&alone) {
                    assert_eq!((&a.path, a.value, a.step), (&b.path, b.value, b.step));
                    assert_eq!(bits(&a.derivatives), bits(&b.derivatives), "{k} {}", a.path);
                    assert_eq!(a.derivatives.is_err(), k == 3, "{k} {}", a.path);
                }
            }
            // The steps halved apart, state by state, from a coarse one.
            let coarse: Vec<_> = of.iter().map(|(p, _)| (p.clone(), Some(0.05))).collect();
            let of = &coarse;
            let mut halved = std::collections::BTreeSet::new();
            for tol in [1e-3, 1e-6] {
                let together = estimated_sensitivities_at(
                    &case.avl,
                    &dir,
                    false,
                    &states,
                    &[],
                    of,
                    tol,
                    axes,
                    fast,
                )
                .unwrap();
                for (k, s) in states.iter().enumerate() {
                    let alone = estimated_sensitivities(
                        &case.avl,
                        &dir,
                        false,
                        s,
                        &[],
                        of,
                        tol,
                        axes,
                        fast,
                    )
                    .unwrap();
                    for (a, b) in together[k].iter().zip(&alone) {
                        let (x, y) = (&a.sensitivity, &b.sensitivity);
                        assert_eq!(bits(&x.derivatives), bits(&y.derivatives), "{k}");
                        assert_eq!(x.step.to_bits(), y.step.to_bits());
                        assert_eq!(a.error.map(f64::to_bits), b.error.map(f64::to_bits));
                        assert_eq!(a.relative_error.to_bits(), b.relative_error.to_bits());
                        assert_eq!(a.halvings, b.halvings);
                        halved.insert(a.halvings);
                    }
                }
            }
            assert!(halved.len() > 1, "{halved:?}");
        }
    }
    assert!(
        sensitivities_at(
            &case.avl,
            &dir,
            false,
            &[],
            &[],
            &paths(&["Sref"]),
            axes,
            false
        )
        .unwrap()
        .is_empty()
    );

    // How often the matrix is worked out whole. Before T1611 each point had a
    // setup of its own: 1 for the points and 8 for their sensitivities. Since
    // T3602 the sensitivities start from the points' setup, also of one path.
    let count = |parameters: &str, paths: &str| {
        let text = format!(
            "[sweep]\nmodel = \"plane.avl\"\nsampling = \"factorial\"\n{parameters}\
             [output]\ncolumns = [\"CL\", \"Cma\"]\nsensitivities = [{paths}]\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let before = full_assemblies();
        let csv = run_sweep_file(&dir.join("s.toml"), axes, None).unwrap();
        assert!(csv.lines().skip(1).all(|r| r.ends_with(',')), "{csv}");
        (full_assemblies() - before, csv.lines().count() - 1)
    };
    let alphas = "[[parameter]]\npath = \"alpha\"\nvalues = [-3, -2, -1, 0, 1, 2, 3, 4]\n";
    let machs = "[[parameter]]\npath = \"Mach\"\nvalues = [0.1, 0.3]\n";
    let chords = "[[parameter]]\npath = \"WING.section2.chord\"\nvalues = [0.6, 0.7]\n";
    let two = "\"WING.section2.ainc\", \"STAB.angle\"";
    assert_eq!(count(alphas, two), (1, 8));
    assert_eq!(count(&format!("{machs}{alphas}"), two), (2, 16));
    let threads = rayon::current_num_threads();
    assert_eq!(
        count(&format!("{chords}{alphas}"), two),
        (threads.min(2), 16)
    );
    // T3605: each place among the geometries solved side by side moves its
    // last setup, unless the next one flies at another Mach number, and the
    // rows are those of each geometry alone.
    let values: Vec<f64> = (0..11).map(|k| 0.6 + 0.01 * f64::from(k)).collect();
    let many = format!("[[parameter]]\npath = \"WING.section2.chord\"\nvalues = {values:?}\n");
    assert_eq!(count(&many, two), (threads.min(11), 11));
    assert_eq!(count(&format!("{machs}{many}"), two), (22, 22));
    let rows = |parameters: &str, fast: bool| {
        let text = format!(
            "[sweep]\nmodel = \"plane.avl\"\nsampling = \"zip\"\nfast = {fast}\n{parameters}[output]\n\
             columns = [\"CL\", \"Cma\"]\nsensitivities = [{two}]\nsensitivity_tol = 1e-6\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let csv = run_sweep_file(&dir.join("s.toml"), axes, None).unwrap();
        csv.lines().skip(1).map(str::to_string).collect::<Vec<_>>()
    };
    let machs: Vec<f64> = (0..11).map(|k| if k > 7 { 0.3 } else { 0.0 }).collect();
    let at = |chord: &[f64], mach: &[f64]| {
        format!(
            "[[parameter]]\npath = \"WING.section2.chord\"\nvalues = {chord:?}\n\
             [[parameter]]\npath = \"Mach\"\nvalues = {mach:?}\n"
        )
    };
    for fast in [false, true] {
        let all = rows(&at(&values, &machs), fast);
        assert_eq!(all.len(), 11);
        for (k, row) in all.iter().enumerate() {
            assert!(row.ends_with(','), "{row}");
            assert_eq!(*row, rows(&at(&values[k..=k], &machs[k..=k]), fast)[0]);
        }
    }
    assert_eq!(count(alphas, "\"STAB.angle\""), (1, 8));
    trimmed_states_share_them_too(&dir);
    trimmed_geometries_of_a_large_lattice_move_their_setups(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3601, called by the one test above.
fn trimmed_states_share_them_too(dir: &std::path::Path) {
    let case = volar_io::case::load(&dir.join("plane.avl")).unwrap();
    let n = case.avl.control_names().len();
    let base = case_constraints(&case.run, &case.avl.header, n, 0).unwrap();
    let axes = AxisOptions::default();
    // Alpha for a lift, the elevator for no pitching moment.
    let state = |cl: f64, mach: f64, xref: f64| {
        let mut s: RunConstraints = base.clone();
        s.icon[0] = 6;
        s.conval[5] = cl;
        let elevator = (case.avl.control_names().iter())
            .position(|c| *c == "elevator")
            .unwrap();
        s.icon[5 + elevator] = 9;
        s.conval[8] = 0.0;
        (s.mach, s.xyz_ref[0]) = (mach, xref);
        (s, Vec::new())
    };
    // One of them supersonic, which no setup takes, and one whose lift no
    // angle gives.
    let states = [
        state(0.2, 0.0, 0.1),
        state(0.5, 0.3, 0.1),
        state(0.4, 0.0, 0.1),
        state(0.3, 1.2, 0.1),
        state(40.0, 0.0, 0.1),
        state(0.6, 0.3, 0.2),
        state(0.9, 0.0, 0.1),
    ];
    let failed = |k: usize| k == 3 || k == 4;
    let mut halved = std::collections::BTreeSet::new();
    for of in [
        &["WING.section2.chord"][..],
        &["Mach", "Xref", "WING.angle", "WING.section1.xle"],
    ] {
        for (tol, step) in [
            (None, None),
            (Some(1e-3), Some(0.05)),
            (Some(1e-6), Some(0.05)),
        ] {
            let of: Vec<_> = of.iter().map(|p| (p.to_string(), step)).collect();
            for fast in [false, true] {
                let together =
                    trimmed_sensitivities_at(&case.avl, dir, false, &states, &of, tol, axes, fast)
                        .unwrap();
                assert_eq!(together.len(), states.len());
                for (k, (s, d)) in states.iter().enumerate() {
                    let alone =
                        trimmed_sensitivities(&case.avl, dir, false, s, d, &of, tol, axes, fast)
                            .unwrap();
                    assert_eq!(together[k].len(), of.len());
                    for (a, b) in together[k].iter().zip(&alone) {
                        let of = format!("{k} {} {tol:?} {fast}", a.path);
                        // The numbers print and read back exactly; NaN too.
                        assert_eq!(format!("{a:?}"), format!("{b:?}"), "{of}");
                        assert_eq!(a.derivatives.is_err(), failed(k), "{of}: {a:?}");
                        halved.insert(a.halvings);
                    }
                }
            }
        }
    }
    assert!(halved.len() > 1, "{halved:?}");
    let none = trimmed_sensitivities_at(&case.avl, dir, false, &[], &[], None, axes, false);
    assert!(none.unwrap().is_empty());

    // How often the matrix is worked out whole, and the rows' own cells: each
    // state's are those of a sweep of it alone.
    std::fs::copy(runs_dir().join("plane.run"), dir.join("plane.run")).unwrap();
    std::fs::copy(runs_dir().join("plane.mass"), dir.join("plane.mass")).unwrap();
    let sweep = |values: &[f64], paths: &str, more: &str| {
        let text = format!(
            "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\
             [[parameter]]\npath = \"CL\"\nvalues = {values:?}\n\
             [output]\ncolumns = [\"CD\", \"Cma\", \"CL_mesh_error\"]\n\
             sensitivities = [{paths}]\n{more}"
        );
        std::fs::write(dir.join("t.toml"), text).unwrap();
        let before = full_assemblies();
        let csv = run_sweep_file(&dir.join("t.toml"), axes, None).unwrap();
        let rows: Vec<String> = csv.lines().skip(1).map(str::to_string).collect();
        assert!(rows.iter().all(|r| r.ends_with(',')), "{csv}");
        (full_assemblies() - before, rows)
    };
    let two = "\"WING.section2.ainc\", \"STAB.angle\"";
    let lifts: Vec<f64> = (0..8).map(|k| 0.2 + 0.1 * f64::from(k)).collect();
    // Two for the points (the mesh and the doubled one), and none for their
    // sensitivities, which start from the points' setup (T3602).
    for (paths, more) in [
        (two, ""),
        (two, "sensitivity_tol = 1e-6\n"),
        ("\"STAB.angle\"", ""),
    ] {
        let (n, rows) = sweep(&lifts, paths, more);
        assert_eq!(rows.len(), 8);
        for (row, &cl) in rows.iter().zip(&lifts) {
            let (n, alone) = sweep(&[cl], paths, more);
            assert_eq!(*row, alone[0]);
            assert_eq!(n, 2, "{paths} {more}");
        }
        // Before T3601, 10, and 18 for the one path.
        assert_eq!(n, 2, "{paths} {more}");
    }
}

/// T3607, called by the one test above: b737's geometries are solved one in
/// each thread, and each place moves the setup of its last one, the first
/// geometry's to begin with (T3611).
fn trimmed_geometries_of_a_large_lattice_move_their_setups(dir: &std::path::Path) {
    for f in ["b737.avl", "b737.run", "b737.mass", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let sweep = |angles: &[f64]| {
        let text = format!(
            "[sweep]\nmodel = \"b737.avl\"\ncase = 1\nfast = true\n\
             [[parameter]]\npath = \"Stab.section2.ainc\"\nvalues = {angles:?}\n\
             [output]\ncolumns = [\"CD\"]\nsensitivities = [\"Stab.angle\"]\n"
        );
        std::fs::write(dir.join("u.toml"), text).unwrap();
        let (before, mut told) = (full_assemblies(), Vec::new());
        let (path, mut progress) = (dir.join("u.toml"), |done, _| told.push(done));
        let csv = run_sweep_file_with(&path, AxisOptions::default(), None, &mut progress);
        let rows: Vec<String> = (csv.unwrap().lines().skip(1)).map(str::to_string).collect();
        assert_eq!(rows.len(), angles.len());
        assert!(rows.iter().all(|r| r.ends_with(',')), "{rows:?}");
        (full_assemblies() - before, rows, told)
    };
    let angles: Vec<f64> = (0..8).map(|k| 0.25 * f64::from(k)).collect();
    let (n, rows, told) = sweep(&angles);
    // 14 of them fit the 4 GB.
    let places = rayon::current_num_threads().min(14);
    if places <= 4 {
        assert_eq!(n, 1);
        // The progress is told after the first one, and then after a geometry
        // of each place.
        let steps: Vec<usize> = (0..=7usize.div_ceil(places))
            .map(|k| (1 + k * places).min(8))
            .collect();
        assert_eq!(told, steps);
    }
    for k in [0, 5, 7] {
        assert_eq!(rows[k], sweep(&angles[k..=k]).1[0]);
    }
}
