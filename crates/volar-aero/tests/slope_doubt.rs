//! T3899: `slope_doubt`: a section polar whose lift slope can't be a
//! section's, such as one with its angles in radians or its drag in the lift's
//! column; and no doubt about any table that VOLAR's own files hold.

use volar_aero::slope_doubt::{DOUBT, side_slope_doubts, slope_doubt};
use volar_io::polar::{PolarSet, read_polar_csv};
use volar_testdata::workspace_root;

/// A thin airfoil's lift slope per degree.
const THIN: f64 = std::f64::consts::PI * std::f64::consts::PI / 90.0;

/// A table of slope `slope` (per degree) through zero lift at `zero`, a row
/// for each of `alphas`.
fn line(alphas: &[f64], slope: f64, zero: f64, mach: f64) -> PolarSet {
    let rows = alphas.len();
    PolarSet {
        reynolds: 5e5,
        mach,
        alpha: alphas.to_vec(),
        cl: alphas.iter().map(|a| slope * (a - zero)).collect(),
        cd: vec![0.01; rows],
        cm: vec![0.0; rows],
    }
}

#[test]
fn slopes_three_times_off_are_doubted() {
    let alphas = [-4.0, -1.0, 0.5, 3.0, 9.0];
    for (mach, beta) in [(0.0, 1.0), (0.6, 0.8), (0.8, 0.6)] {
        for zero in [-1.7, 0.0, 2.2] {
            // Too steep: against the slope at the table's Mach number.
            let most = DOUBT * THIN / beta;
            assert_eq!(slope_doubt(&line(&alphas, 0.999 * most, zero, mach)), None);
            let doubt = slope_doubt(&line(&alphas, 1.001 * most, zero, mach)).unwrap();
            assert!((doubt.slope / (1.001 * most) - 1.0).abs() < 1e-12);
            assert!((doubt.thin / (THIN / beta) - 1.0).abs() < 1e-14);
            assert_eq!((doubt.reynolds, doubt.mach), (5e5, mach));
            // Too flat: against the one without compressibility.
            let least = THIN / DOUBT;
            assert_eq!(slope_doubt(&line(&alphas, 1.001 * least, zero, mach)), None);
            for slope in [0.999 * least, 0.0, -0.1] {
                assert!(slope_doubt(&line(&alphas, slope, zero, mach)).is_some());
            }
        }
    }
    // No slope to hold it against at Mach 1, and no angle of zero lift or 0 in
    // the table.
    for mach in [1.0, 1.4] {
        assert_eq!(slope_doubt(&line(&alphas, 9.0, 0.0, mach)), None);
    }
    assert_eq!(slope_doubt(&line(&[3.0, 9.0], 9.0, 0.0, 0.0)), None);
    assert!(slope_doubt(&line(&[0.0, 9.0], 9.0, 0.0, 0.0)).is_some());
    // The slope is the one around zero lift, not that of the nearest two rows:
    // a laminar bubble's step there is no mistake of the table.
    let mut step = line(&[-3.0, -0.1, 0.1, 3.0], THIN, 0.0, 0.0);
    (step.cl[1], step.cl[2]) = (-0.1, 0.1);
    assert_eq!(slope_doubt(&step), None);
}

#[test]
fn radians_and_the_drags_column_are_named() {
    let stall = std::fs::read_to_string(workspace_root().join("tests/data/polars/stall.csv"));
    let sets = read_polar_csv(&stall.unwrap()).unwrap();
    assert!(!sets.is_empty());
    for set in sets {
        assert_eq!(slope_doubt(&set), None);
        let mut radians = set.clone();
        radians.alpha.iter_mut().for_each(|a| *a = a.to_radians());
        let doubt = slope_doubt(&radians).unwrap();
        // Over the whole table, as it ends within 2 of its units.
        let (first, last) = (set.alpha[0], set.alpha[set.alpha.len() - 1]);
        let rise = set.cl[set.cl.len() - 1] - set.cl[0];
        let want = rise / (last - first).to_radians();
        assert!((doubt.slope / want - 1.0).abs() < 1e-12, "{doubt:?} {want}");
        assert!(
            doubt
                .to_string()
                .ends_with("is alpha in radians? It has to be in degrees"),
            "{doubt}"
        );
        let mut swapped = set.clone();
        std::mem::swap(&mut swapped.cl, &mut swapped.cd);
        let doubt = slope_doubt(&swapped).unwrap();
        assert!(
            doubt
                .to_string()
                .ends_with("does its cl column hold the lift?"),
            "{doubt}"
        );
    }
    let doubt = slope_doubt(&line(&[-4.0, 4.0], 1.0, 0.0, 0.0)).unwrap();
    assert_eq!(
        doubt.to_string(),
        "cl changes by 1 a degree at Re 500000, Mach 0, a thin airfoil's by 0.11: \
         do its alpha and cl columns hold the angle and the lift?"
    );
}

/// Every side file of the repository beside the model it is for, and every
/// table of its polar files.
#[test]
fn the_repositorys_own_polars_have_no_doubt() {
    let data = workspace_root().join("tests/data");
    let runs = volar_testdata::runs_dir();
    let mut named = 0;
    for (side, avl) in [
        (
            "dropped-wing/wing.polars",
            data.join("dropped-wing/wing.avl"),
        ),
        ("flap-tables/wing.polars", data.join("flap-tables/wing.avl")),
        ("polars-b737/b737.polars", runs.join("b737.avl")),
        ("polars/section.polars", runs.join("testcdcl-section.avl")),
        ("polars/test.polars", runs.join("test.avl")),
        ("polars/stall.polars", runs.join("test.avl")),
        ("polars/deep.polars", runs.join("test.avl")),
    ] {
        let model = std::fs::read(&avl).unwrap();
        let model = volar_geom::input::load_avl_bytes(&model, avl.parent().unwrap()).unwrap();
        let side = data.join(side);
        let text = std::fs::read_to_string(&side).unwrap();
        let dir = side.parent().unwrap();
        assert_eq!(side_slope_doubts(&text, &model, dir), [], "{side:?}");
        let lines = text.lines();
        named += lines
            .map(|l| volar_io::polar_side::polar_file_spans(l, Some(&model)).len())
            .sum::<usize>();
    }
    assert!(named > 15, "{named}");
    let xfoil = std::fs::read_to_string(data.join("polars-xfoil/naca2412.csv")).unwrap();
    for set in read_polar_csv(&xfoil).unwrap() {
        assert_eq!(slope_doubt(&set), None);
    }
}
