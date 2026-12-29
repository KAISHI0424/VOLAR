//! T1611: the sensitivities of several states of one geometry share the
//! setups of the model and of each path's sides, and each state's numbers are
//! those of a call for it alone, bit for bit. One test in its own binary, as
//! the count of assemblies is per process.

use volar_aero::exec::{AxisOptions, CaseValues, case_values};
use volar_aero::full_assemblies;
use volar_aero::geomsens::{
    estimated_sensitivities, estimated_sensitivities_at, sensitivities, sensitivities_at,
};
use volar_aero::sweep::run_sweep_file;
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

    // How often the matrix is worked out whole. Before, each point had a
    // setup of its own: 1 for the points and 8 for their sensitivities.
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
    assert_eq!(count(alphas, two), (2, 8));
    assert_eq!(count(&format!("{machs}{alphas}"), two), (4, 16));
    assert_eq!(count(&format!("{chords}{alphas}"), two), (4, 16));
    // One path has two setups of its own, and no third to move them from.
    assert_eq!(count(alphas, "\"STAB.angle\""), (3, 8));
    std::fs::remove_dir_all(&dir).unwrap();
}
