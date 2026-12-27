//! T3386: the sensitivities to a shape dimension from the unedited
//! matrix's factors (`volar_aero::geomsens` with `fast`): against the exact
//! ones, for every shape dimension of vanilla, bd and supra.

use volar_aero::aic::changed_vortices;
use volar_aero::exec::{AxisOptions, CaseValues, case_constraints, case_values};
use volar_aero::geomsens::{Estimated, estimated_sensitivities, trimmed_sensitivities};
use volar_geom::mesh::Mesh;
use volar_io::avl::{AvlFile, model_value, parse_avl, set_model_value, shape_paths};
use volar_testdata::{runs_dir, with_chordwise};

/// The sample at alpha 4, beta 2, its controls at 1, 2, ... degrees.
/// supra with 3 vortices along the chord instead of 7: its 218 dimensions
/// would take most of a minute.
fn sample(name: &str) -> (AvlFile, CaseValues) {
    let text = std::fs::read_to_string(runs_dir().join(format!("{name}.avl"))).unwrap();
    let avl = parse_avl(&if name == "supra" {
        with_chordwise(&text, 3)
    } else {
        text
    })
    .unwrap();
    let n = avl.control_names().len();
    let run = volar_io::case::RunFile::Missing;
    let mut base = case_values(&run, &avl.header, n, 0).unwrap();
    (base.alpha, base.beta) = (4.0, 2.0);
    for (k, c) in base.controls.iter_mut().enumerate() {
        *c = 1.0 + k as f64;
    }
    (avl, base)
}

/// The share of the vortices that a step of `path` moves.
fn moved_share(avl: &AvlFile, path: &str) -> f64 {
    let mesh = |f: &AvlFile| Mesh::from_avl(f, &runs_dir(), false).unwrap();
    let mut edited = avl.clone();
    let x = model_value(avl, path).unwrap();
    set_model_value(&mut edited, path, x + 1e-4 * x.abs().max(1.0)).unwrap();
    let (old, new) = (mesh(avl), mesh(&edited));
    let moved = changed_vortices(&old, &new).expect("the same layout");
    moved.len() as f64 / old.vortices.len() as f64
}

/// Every shape dimension of `name`: the fast derivative is within the bound
/// that it states of the exact one, with the same step and halvings; bit
/// for bit the exact one where nothing or more than half of the vortices
/// move. Returns the numbers of paths of either kind.
fn compare(name: &str) -> (usize, usize) {
    let (avl, base) = sample(name);
    let paths: Vec<_> = shape_paths(&avl).into_iter().map(|p| (p, None)).collect();
    let deldes = vec![0.0; avl.design_names().len()];
    let run = |fast| {
        let (dir, axes) = (runs_dir(), AxisOptions::default());
        estimated_sensitivities(&avl, &dir, false, &base, &deldes, &paths, 1e-6, axes, fast)
            .unwrap()
    };
    let (exact, fast) = (run(false), run(true));
    assert_eq!((exact.len(), fast.len()), (paths.len(), paths.len()));
    let (mut from_factors, mut as_before) = (0, 0);
    for (e, f) in exact.iter().zip(&fast) {
        let path = &e.sensitivity.path;
        assert_eq!(&f.sensitivity.path, path);
        let share = moved_share(&avl, path);
        if share == 0.0 || share > 0.5 {
            assert_eq!(e, f, "{name} {path}");
            as_before += 1;
            continue;
        }
        from_factors += 1;
        within(name, e, f);
    }
    (from_factors, as_before)
}

fn within(name: &str, e: &Estimated, f: &Estimated) {
    let path = &e.sensitivity.path;
    let d = |s: &Estimated| *s.sensitivity.derivatives.as_ref().unwrap();
    let (x, y) = (d(e), d(f));
    for k in 0..x.len() {
        // The same step's truncation cancels; another step brings its own.
        let bound = if e.sensitivity.step == f.sensitivity.step {
            f.error[k]
        } else {
            f.error[k] + e.error[k]
        };
        let off = (x[k] - y[k]).abs();
        assert!(
            off <= bound,
            "{name} {path} column {k}: {off:e} > {bound:e}"
        );
    }
    // Other factors round otherwise: else nothing was tested here.
    assert_ne!(x.map(f64::to_bits), y.map(f64::to_bits), "{name} {path}");
}

#[test]
fn vanilla_within_its_bound() {
    assert_eq!(compare("vanilla"), (34, 51));
}

#[test]
fn bd_within_its_bound() {
    assert_eq!(compare("bd"), (57, 47));
}

#[test]
fn supra_within_its_bound() {
    assert_eq!(compare("supra"), (114, 104));
}

/// The trimmed state's sensitivities too: bd's case 1, whose elevator and
/// alpha are trimmed again on each side.
#[test]
fn trimmed_sides_within_their_bound() {
    let case = volar_io::case::load(&runs_dir().join("bd.avl")).unwrap();
    let avl = &case.avl;
    let n = avl.control_names().len();
    let base = case_constraints(&case.run, &avl.header, n, 0).unwrap();
    let all = shape_paths(avl);
    let paths: Vec<_> = all.iter().map(|p| (p.clone(), None)).collect();
    let deldes = vec![0.0; avl.design_names().len()];
    let run = |fast| {
        let (dir, axes, tol) = (runs_dir(), AxisOptions::default(), Some(1e-6));
        trimmed_sensitivities(avl, &dir, false, &base, &deldes, &paths, tol, axes, fast).unwrap()
    };
    let (exact, fast) = (run(false), run(true));
    let mut other = 0;
    for (e, f) in exact.iter().zip(&fast) {
        let (x, y) = (e.derivatives.as_ref(), f.derivatives.as_ref());
        let (x, y) = (x.unwrap(), y.unwrap());
        assert_eq!((x.len(), f.error.len()), (y.len(), y.len()));
        for k in 0..x.len() {
            let off = (x[k] - y[k]).abs();
            let bound = f.error[k] + e.error[k];
            assert!(off <= bound, "{} column {k}: {off:e} > {bound:e}", e.path);
        }
        other += usize::from(x != y);
    }
    assert!(other > paths.len() / 2, "{other} of {}", paths.len());
}
