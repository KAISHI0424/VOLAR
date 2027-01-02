//! T1035: the decambering residual per strip
//! (`volar_aero::decamber::{LiftCurve, StripSection, residuals}`).
//!
//! - plane at alpha 2 deg: with a flat plate's polar (cl = 2 pi sin(alpha + 2
//!   deg), the lattice's own lift at every angle, rows -10 to 20 deg) on every
//!   strip, the residual of the lattice's own
//!   strip lift is zero to 1e-12 of the largest cl, and with a camber
//!   vector it is the lift slope times the vector to 1e-12.
//! - A hand-built two-strip case gives the hand-computed residuals.
//! - The angle a strip sees, turned from the method's and back (T3464).
//! - A polar with no zero-lift crossing, a flat one and an effective angle
//!   outside the polar are refused with their exact messages.

use std::path::Path;

use volar_aero::decamber::{
    ANGLE_LIMIT, DecamberError, LiftCurve, StripSection, residuals, strip_cl_gamma,
};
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

/// `2 pi e`, `e` the angle from zero lift at -2 deg.
fn linear_polar() -> PolarSet {
    lifting(|e| e)
}

/// `2 pi of(e)`.
fn lifting(of: impl Fn(f64) -> f64) -> PolarSet {
    let alpha: Vec<f64> = (-10..=20).map(f64::from).collect();
    let two_pi = 2.0 * std::f64::consts::PI;
    let cl: Vec<f64> = alpha
        .iter()
        .map(|a| two_pi * of((a + 2.0).to_radians()))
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
    // The lattice's lift goes with the sine of the angle.
    let section = StripSection::with_curve(lifting(f64::sin), section.curve).unwrap();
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
    let r = residuals(&cl, &delta, &[Some(s.clone()), Some(s.clone())]).unwrap();
    // The polar's rows at the method's angle, zl + tan e + cl / a0 (1 - 1 / cos e)
    // with e = alpha - zl, worked out apart (T3464).
    let turned = [
        -3.999_472_354_032_717,
        -0.000_305_289_771_255_836,
        3.989_954_201_924_463,
        7.962_117_048_809_771,
        11.976_251_320_107_343,
        16.185_301_868_454_403,
    ];
    for (got, want) in s.turned().alpha.iter().zip(turned) {
        assert!((got - want).abs() <= 1e-12, "{got} {want}");
    }
    // Strip 1: the method's angle 0.8 / 0.11 + zl = 5.4545... deg, strip 2:
    // 1.2 / 0.11 + zl - 0.05 rad in degrees, both between the 4 and 8 deg rows
    // (cl 0.64 to 1).
    let methods = [
        0.8 / 0.11 + zl_deg,
        1.2 / 0.11 + zl_deg - 0.05_f64.to_degrees(),
    ];
    for i in 0..2 {
        let part = (methods[i] - turned[2]) / (turned[3] - turned[2]);
        assert!((0.0..1.0).contains(&part), "{part}");
        let want = cl[i] - (0.64 + 0.36 * part);
        assert!((r[i] - want).abs() <= 1e-12, "{} {want}", r[i]);
        // The section sees the angle as far between the polar's own rows.
        let sees = s.sees(cl[i], delta[i]).to_degrees();
        assert!((sees - (4.0 + 4.0 * part)).abs() <= 1e-12, "{sees}");
    }
    assert!((r[0] - 0.027_263_032_441_635).abs() < 1e-12, "{}", r[0]);
    assert!((r[1] - 0.357_334_661_284_035).abs() < 1e-12, "{}", r[1]);
}

/// The flow's angle and the method's, in the polar's rows, between them and
/// past its ends: with the decambering that gives a section its lift at the
/// flow's angle `e` from zero lift, `cl = a0 (sin e + delta cos e)`, the strip
/// sees `e` (T3464).
#[test]
fn a_strip_sees_the_flows_angle() {
    let rows = [-30.0, -12.0, -4.0, 0.0, 4.0, 12.0, 16.0, 40.0, 60.0, 90.0];
    let lifts = [-0.9, -0.8, -0.24, 0.2, 0.64, 1.3, 0.9, 1.0, 0.7, 0.1];
    let s = StripSection::new(set(&rows, &lifts)).unwrap();
    let (a0, zl) = (s.curve.slope, s.curve.zero_lift);
    let sees = |alpha: f64, cl: f64| {
        let e = alpha.to_radians() - zl;
        let delta = (cl / a0 - e.sin()) / e.cos();
        s.sees(cl, delta).to_degrees()
    };
    for (alpha, cl) in rows.iter().zip(lifts).take(9) {
        let got = sees(*alpha, cl);
        assert!((got - alpha).abs() < 1e-12 * 60.0, "{alpha}: {got}");
    }
    // The last row is past the limit and gives way to one at it, and past 60
    // deg from zero lift the rows stand a degree apart or less.
    let limit = zl.to_degrees() + ANGLE_LIMIT;
    let last = s.polar.alpha.len() - 1;
    assert_eq!(s.polar.alpha[last], limit);
    assert_eq!(s.polar.alpha[..8], rows[..8]);
    let steps = s.polar.alpha[7..].windows(2).map(|w| w[1] - w[0]);
    assert!(steps.fold(0.0, f64::max) <= 1.0 + 1e-12);
    assert!(s.polar.alpha.contains(&60.0));
    let part = (limit - 60.0) / 30.0;
    let end = 0.7 - 0.6 * part;
    assert!(
        (s.polar.cl[last] - end).abs() < 1e-14,
        "{}",
        s.polar.cl[last]
    );
    assert!((sees(limit, end) - limit).abs() < 1e-10);
    // Past the ends with the lift of the end.
    for (alpha, cl) in [
        (-80.0, -0.9),
        (-31.0, -0.9),
        (limit + 1.0, end),
        (87.0, end),
    ] {
        let got = sees(alpha, cl);
        assert!((got - alpha).abs() < 1e-10, "{alpha}: {got}");
    }
    // Between the rows it rises with the method's angle, and the polar read
    // there has the turned one's lift.
    let (first, last) = (s.turned().alpha[0], s.turned().alpha[last]);
    let mut before = f64::NEG_INFINITY;
    for k in 0..=1000 {
        let method = first + (last - first) * f64::from(k) / 1000.0;
        let got = s.sees(0.0, zl - method.to_radians()).to_degrees();
        assert!(got > before, "{method}: {got}");
        before = got;
        let here = got.clamp(-30.0, limit);
        let at = method.clamp(first, last);
        let (a, b) = (s.polar.at_alpha(here), s.turned().at_alpha(at));
        let (a, b) = (a.unwrap().cl, b.unwrap().cl);
        assert!((a - b).abs() < 1e-10, "{method}: {a} {b}");
    }
}

/// A polar within 60 deg keeps its rows, and one within the limit its lines;
/// one past that on both sides is cut there, drag and moment too.
#[test]
fn a_polar_is_used_to_86_degrees_from_zero_lift() {
    let kept = set(&[-60.0, -4.0, 4.0, 60.0], &[-0.1, -0.44, 0.44, 0.1]);
    let s = StripSection::new(kept.clone()).unwrap();
    assert_eq!(s.polar, kept);
    assert_eq!((&s.turned().cd, &s.turned().cm), (&kept.cd, &kept.cm));
    let lines = set(&[-85.0, -4.0, 4.0, 85.0], &[-0.1, -0.44, 0.44, 0.1]);
    let s = StripSection::new(lines.clone()).unwrap();
    let p = &s.polar;
    assert_eq!(
        (p.alpha.len(), p.alpha[0], p.alpha[163]),
        (164, -85.0, 85.0)
    );
    for (alpha, cl) in p.alpha.iter().zip(&p.cl) {
        let want = lines.at_alpha(*alpha).unwrap().cl;
        assert!((cl - want).abs() < 1e-15, "{alpha}: {cl} {want}");
    }
    let mut whole = set(
        &[-180.0, -96.0, -90.0, -80.0, -4.0, 4.0, 80.0, 96.0, 180.0],
        &[0.0, 0.0, 0.0, -0.3, -0.44, 0.44, 0.3, -0.1, 0.0],
    );
    whole.cd = vec![0.0, 1.5, 2.0, 1.9, 0.01, 0.01, 1.9, 2.1, 0.0];
    whole.cm = vec![0.5, 0.45, 0.4, 0.3, 0.0, 0.0, -0.3, -0.5, -0.5];
    let s = StripSection::new(whole).unwrap();
    assert!(s.curve.zero_lift.abs() < 1e-15);
    let want = [
        (-86.0, -0.12, 1.96, 0.36),
        (-80.0, -0.3, 1.9, 0.3),
        (-4.0, -0.44, 0.01, 0.0),
        (4.0, 0.44, 0.01, 0.0),
        (80.0, 0.3, 1.9, -0.3),
        (86.0, 0.15, 1.975, -0.375),
    ];
    let p = &s.polar;
    assert_eq!((p.alpha[0], p.alpha[p.alpha.len() - 1]), (-86.0, 86.0));
    for (alpha, cl, cd, cm) in want {
        let i = p.alpha.iter().position(|a| *a == alpha).unwrap();
        for (got, want) in [(p.cl[i], cl), (p.cd[i], cd), (p.cm[i], cm)] {
            assert!((got - want).abs() < 1e-12, "{alpha}: {got} {want}");
        }
    }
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
    // tan e + 4 deg (1 - 1 / cos e) = 2 / 0.11 deg, worked out apart.
    assert!((alpha - 17.788_203_120_338_89).abs() < 1e-9, "{alpha}");
    assert_eq!(
        e.to_string(),
        "strip 2: effective alpha 17.7882 deg is outside its polar's range -4 to 4 deg"
    );
    // T4023: the same with the strip's name as the caller gives it, counted
    // from 0; an error without a strip stays as it is.
    assert_eq!(
        e.with_strips(&|i| format!("<{i}>")),
        "<1>: effective alpha 17.7882 deg is outside its polar's range -4 to 4 deg"
    );
    let flat = DecamberError::FlatLiftCurve;
    assert_eq!(flat.with_strips(&|_| unreachable!()), flat.to_string());
    // A jump of the lift at a large angle: no order of the method's angles.
    let jump = set(
        &[-4.0, 4.0, 60.0, 60.1, 80.0],
        &[-0.44, 0.44, 0.3, 1.5, 1.5],
    );
    let e = StripSection::new(jump).unwrap_err();
    assert_eq!(e, DecamberError::SteepLift { alpha: 60.0 });
    assert_eq!(
        e.to_string(),
        "the polar's lift rises too steeply past alpha 60 deg"
    );
}
