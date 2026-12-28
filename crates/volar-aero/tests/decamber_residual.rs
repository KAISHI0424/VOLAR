//! T1035: the decambering residual per strip
//! (`volar_aero::decamber::{LiftCurve, StripSection, residuals}`).
//!
//! - plane at alpha 2 deg: with a linear polar (cl = 2 pi (alpha + 2 deg),
//!   rows -10 to 20 deg) on every strip, the residual of the lattice's own
//!   strip lift is zero to 1e-12 of the largest cl, and with a camber
//!   vector it is the lift slope times the vector to 1e-12.
//! - A hand-built two-strip case gives the hand-computed residuals.
//! - A polar with no zero-lift crossing, a flat one and an effective angle
//!   outside the polar are refused with their exact messages.

use std::path::Path;

use volar_aero::decamber::{DecamberError, LiftCurve, StripSection, residuals, strip_cl_gamma};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::polar::PolarSet;
use volar_testdata::runs_dir;

fn set(alpha: &[f64], cl: &[f64]) -> PolarSet {
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        alpha: alpha.to_vec(),
        cl: cl.to_vec(),
        cd: vec![0.01; cl.len()],
        cm: vec![0.0; cl.len()],
    }
}

fn linear_polar() -> PolarSet {
    let alpha: Vec<f64> = (-10..=20).map(f64::from).collect();
    let two_pi = 2.0 * std::f64::consts::PI;
    let cl: Vec<f64> = alpha
        .iter()
        .map(|a| two_pi * (a + 2.0).to_radians())
        .collect();
    set(&alpha, &cl)
}

/// plane's strip lift coefficients from circulation at alpha 2 deg.
fn plane_cl() -> Vec<f64> {
    let path = runs_dir().join("plane.avl");
    let case = volar_io::case::load(&path).unwrap();
    let mesh = Mesh::from_avl(&case.avl, path.parent().unwrap_or(Path::new(".")), false).unwrap();
    let h = &case.avl.header;
    let p = OperatingPoint {
        alpha: 2f64.to_radians(),
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: h.mach,
        xyz_ref: h.xyz_ref,
        cdref: 0.0,
    };
    let prep = Prepared::new(&case.avl, &mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
    let units = prep.unit_gammas_at(&p, &vec![0.0; mesh.n_designs]);
    let v = volar_aero::vinfab(p.alpha, p.beta).v;
    let w = [v.x, v.y, v.z, 0.0, 0.0, 0.0];
    let gam: Vec<f64> = (0..mesh.vortices.len())
        .map(|i| (0..6).map(|u| units[u][i] * w[u]).sum())
        .collect();
    strip_cl_gamma(&mesh, &gam)
}

#[test]
fn linear_polar_gives_zero_residual_in_the_linear_range() {
    let cl = plane_cl();
    let peak = cl.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    assert!(peak > 0.1, "{peak}");
    let section = StripSection::new(linear_polar()).unwrap();
    let two_pi = 2.0 * std::f64::consts::PI;
    assert!((section.curve.slope - two_pi).abs() <= 1e-12 * two_pi);
    assert!((section.curve.zero_lift + 2f64.to_radians()).abs() <= 1e-14);
    let sections: Vec<Option<StripSection>> = cl.iter().map(|_| Some(section.clone())).collect();
    let zero = vec![0.0; cl.len()];
    let r = residuals(&cl, &zero, &sections).unwrap();
    for (i, x) in r.iter().enumerate() {
        assert!(x.abs() <= 1e-12 * peak, "strip {i}: {x}");
    }
    // With decambering, the residual is the slope times delta.
    let delta: Vec<f64> = (0..cl.len())
        .map(|j| 0.01 * (f64::from(u32::try_from(j).unwrap()) * 0.3).cos())
        .collect();
    let r = residuals(&cl, &delta, &sections).unwrap();
    for (i, (x, d)) in r.iter().zip(&delta).enumerate() {
        assert!(
            (x - section.curve.slope * d).abs() <= 1e-12 * peak,
            "strip {i}: {x}"
        );
    }
    // A strip without a section is left alone.
    let mut some = sections.clone();
    some[0] = None;
    assert_eq!(residuals(&cl, &delta, &some).unwrap()[0], 0.0);
}

#[test]
fn two_strips_by_hand() {
    // Rows every 4 deg; lift crosses zero between -4 and 0 deg: 0.11 per
    // degree there, zero lift at -4 + 0.24 / 0.11 deg.
    let polar = set(
        &[-4.0, 0.0, 4.0, 8.0, 12.0, 16.0],
        &[-0.24, 0.2, 0.64, 1.0, 1.1, 0.9],
    );
    let s = StripSection::new(polar).unwrap();
    let per_rad = 0.44 / 4f64.to_radians();
    assert!((s.curve.slope - per_rad).abs() <= 1e-13 * per_rad);
    let zl_deg = -4.0 + 0.24 / 0.11;
    assert!((s.curve.zero_lift.to_degrees() - zl_deg).abs() <= 1e-12);
    let cl = [0.8, 1.2];
    let delta = [0.0, 0.05];
    let r = residuals(&cl, &delta, &[Some(s.clone()), Some(s)]).unwrap();
    // Strip 1: alpha_eff = 0.8 / 0.11 + zl = 5.4545... deg, between the
    // 4 and 8 deg rows (0.09 per degree): cl 0.64 + 0.09 (alpha - 4).
    let a1 = 0.8 / 0.11 + zl_deg;
    let want1 = 0.8 - (0.64 + 0.09 * (a1 - 4.0));
    assert!((want1 - 0.32 / 11.0).abs() < 1e-12);
    // Strip 2: 1.2 / 0.11 + zl - 0.05 rad in degrees, also between 4 and 8.
    let a2 = 1.2 / 0.11 + zl_deg - 0.05_f64.to_degrees();
    assert!((4.0..8.0).contains(&a2), "{a2}");
    let want2 = 1.2 - (0.64 + 0.09 * (a2 - 4.0));
    assert!((r[0] - want1).abs() <= 1e-12, "{} {want1}", r[0]);
    assert!((r[1] - want2).abs() <= 1e-12, "{} {want2}", r[1]);
    assert!((r[1] - 0.359_649_2).abs() < 1e-6, "{}", r[1]);
}

#[test]
fn refusals_have_exact_messages() {
    let no_cross = set(&[0.0, 4.0, 8.0], &[0.2, 0.6, 1.0]);
    let e = LiftCurve::from_set(&no_cross).unwrap_err();
    assert_eq!(e, DecamberError::NoZeroLift);
    assert_eq!(
        e.to_string(),
        "the polar's lift does not cross zero between two rows"
    );
    let flat = set(&[0.0, 4.0], &[0.0, 0.0]);
    let e = LiftCurve::from_set(&flat).unwrap_err();
    assert_eq!(e, DecamberError::FlatLiftCurve);
    assert_eq!(e.to_string(), "the polar's lift curve is flat at zero lift");
    let s = StripSection::new(set(&[-4.0, 0.0, 4.0], &[-0.44, 0.0, 0.44])).unwrap();
    let e = residuals(&[0.1, 2.0], &[0.0, 0.0], &[Some(s.clone()), Some(s)]).unwrap_err();
    let DecamberError::OutsidePolar {
        strip,
        alpha,
        range,
    } = e
    else {
        panic!("{e:?}");
    };
    assert_eq!((strip, range), (1, (-4.0, 4.0)));
    assert!((alpha - 2.0 / 0.11).abs() < 1e-9, "{alpha}");
    assert_eq!(
        e.to_string(),
        "strip 2: effective alpha 18.1818 deg is outside its polar's range -4 to 4 deg"
    );
}
