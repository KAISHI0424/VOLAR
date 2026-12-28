//! T3463: which angle a decambered strip's `alpha_eff` is
//! (`volar_aero::decamber::LiftCurve::effective_alpha`).
//!
//! On a wing of aspect ratio 1000 a section away from the tips meets the flow
//! at the wing's own angle of attack `a`, whatever its lift. The lattice's
//! lift there is `cl = s (sin a + delta cos a)`, as the decambering turns the
//! normals, so the method's angle, `cl / a0 - delta`, is
//! `tan a + cl (1 / a0 - 1 / (s cos a))`: every state that solves has it to
//! 1e-5 rad (the tips are 500 chords away), with the lattice's slope `s` from the one at 2 deg. It is 27 deg
//! too large at 56 deg, and the wing's strips run past 90 deg, the end of the
//! polar, at an angle of attack of less than 60.

use volar_aero::decamber::{DecamberOptions, StripSection, stall_sweep};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::read_polar_csv;
use volar_io::polar_extend::PLATE_CD;
use volar_testdata::workspace_root;

#[test]
fn a_long_wings_sections_see_the_tangent_of_its_angle() {
    let text = "Wing\n0.0\n0 0 0.0\n1000.0 1.0 1000.0\n0.25 0.0 0.0\n0.0\n\
                SURFACE\nWing\n8 1.0 20 1.0\nYDUPLICATE\n0.0\n\
                SECTION\n0 0 0 1 0\nSECTION\n0 500 0 1 0\n";
    let file = parse_avl(text).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let r = [0.25, 0.0, 0.0];
    let prep = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let base = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: Vec::new(),
        mach: 0.0,
        xyz_ref: r,
        cdref: 0.0,
    };
    let csv = std::fs::read_to_string(workspace_root().join("tests/data/polars/deep.csv")).unwrap();
    let polar = read_polar_csv(&csv).unwrap()[0].extended(PLATE_CD).unwrap();
    let sec = StripSection::new(polar.set).unwrap();
    let sections = vec![Some(sec.clone()); mesh.strips.len()];
    let alphas: Vec<f64> = (0..=32).map(|k| f64::from(2 * k).to_radians()).collect();
    let options = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let sweep = stall_sweep(&prep, &mesh, &camber, &base, &alphas, &sections, options);
    // The strip at the middle, on the right side.
    let j = (0..mesh.strips.len())
        .filter(|&j| mesh.strips[j].le.y > 0.0)
        .min_by(|&a, &b| mesh.strips[a].le.y.total_cmp(&mesh.strips[b].le.y))
        .unwrap();
    // The lattice's slope: 2 pi less a little for its few chordwise vortices.
    let two = sweep.points[1].solution.as_ref().unwrap();
    let s = two.cl[j] / (alphas[1].sin() + two.delta[j] * alphas[1].cos());
    assert!((6.2..6.29).contains(&s), "{s}");
    let seen = |a: f64, cl: f64| a.tan() + cl * (1.0 / sec.curve.slope - 1.0 / (s * a.cos()));
    let mut last = 0.0;
    for p in &sweep.points {
        let a = p.alpha;
        let Ok(d) = &p.solution else {
            // The first state without a solution: with the lift of a section
            // past 90 deg there is none on the polar.
            assert!((56.0..60.0).contains(&last), "solved to {last} deg");
            assert!(seen(a, 0.0).to_degrees() > 90.0, "{a}");
            break;
        };
        let (cl, eff) = (d.cl[j], sec.curve.effective_alpha(d.cl[j], d.delta[j]));
        let gap = eff - seen(a, cl);
        eprintln!("{:.0} {:.3} {gap:.1e}", a.to_degrees(), eff.to_degrees());
        assert!(gap.abs() < 1e-5, "{:.0} deg: {gap}", a.to_degrees());
        last = a.to_degrees();
    }
    assert!((seen(56f64.to_radians(), 0.23).to_degrees() - 56.0 - 27.0).abs() < 2.0);
}
