//! T1037: CLmax and stall onset from an alpha sweep with decambering
//! (`volar_aero::decamber::stall_sweep`), on two flat wings of span 8 with
//! the same stalling section polar everywhere (linear to 10 deg, peak 1.25
//! at 14 deg):
//!
//! - rectangular (chord 1): stall starts at the root;
//! - tapered 0.3 (root chord 1, tip 0.3, straight quarter-chord line):
//!   stall starts further out, past 40 % of the semi-span,
//!
//! as lifting-line theory predicts (a rectangular wing loads its root
//! sections most, a strongly tapered one its outer ones). Onset comes at
//! or before CLmax; a polar whose peak lies past the sweep gives no onset.
//! Recorded 2026-12-20 (1 deg steps): rectangular onset at 16 deg on the
//! root strip (0.4 % of the semi-span), CLmax 1.134 at 16 deg; tapered
//! onset at 16 deg at 63 % of the semi-span, CLmax 1.220 at 16 deg.

use volar_aero::decamber::{DecamberOptions, StripSection, stall_alpha, stall_sweep};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::PolarSet;

fn avl(tip_x: f64, tip_chord: f64) -> String {
    format!(
        "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
         SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n{tip_x} 4 0 {tip_chord} 0\n"
    )
}

fn polar(rows: &[(f64, f64)]) -> PolarSet {
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        alpha: rows.iter().map(|r| r.0).collect(),
        cl: rows.iter().map(|r| r.1).collect(),
        cd: vec![0.01; rows.len()],
        cm: vec![0.0; rows.len()],
    }
}

fn stalling() -> PolarSet {
    let two_pi = 2.0 * std::f64::consts::PI;
    let mut rows: Vec<(f64, f64)> = (-10..=10)
        .map(f64::from)
        .map(|a| (a, two_pi * a.to_radians()))
        .collect();
    rows.extend([
        (11.0, 1.17),
        (12.0, 1.21),
        (13.0, 1.24),
        (14.0, 1.25),
        (15.0, 1.23),
        (16.0, 1.18),
        (18.0, 1.05),
        (20.0, 0.95),
        (25.0, 0.85),
        (30.0, 0.80),
        (40.0, 0.80),
    ]);
    polar(&rows)
}

/// Two numbers.
type Pair = (f64, f64);

/// The onset strip's spanwise station as a part of the semi-span, the
/// onset and CLmax angles (degrees) and CLmax.
fn sweep(text: &str, set: PolarSet) -> (Option<Pair>, Option<Pair>) {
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
    let alphas: Vec<f64> = (0..=18).map(|a| f64::from(a).to_radians()).collect();
    let sec = StripSection::new(set).unwrap();
    let sections = vec![Some(sec); mesh.strips.len()];
    let out = stall_sweep(
        &prep,
        &mesh,
        &camber,
        &base,
        &alphas,
        &sections,
        DecamberOptions::default(),
    );
    assert_eq!(out.points.len(), alphas.len());
    let onset = out.onset.map(|(a, j)| {
        let s = &mesh.strips[j];
        let y = (s.le.y + 0.5 * s.width).abs();
        (y.min(4.0) / 4.0, a.to_degrees())
    });
    let clmax = out.clmax.map(|(c, a)| (c, a.to_degrees()));
    eprintln!("onset {onset:?}, CLmax {clmax:?}");
    (onset, clmax)
}

#[test]
fn rectangular_wing_stalls_at_the_root() {
    assert_eq!(stall_alpha(&stalling()), 14.0);
    let (onset, clmax) = sweep(&avl(0.0, 1.0), stalling());
    let (station, at) = onset.expect("stall starts in the sweep");
    let (_, amax) = clmax.unwrap();
    assert!(station < 0.25, "root: {station}");
    assert!(at <= amax, "onset {at} before CLmax {amax}");
}

/// T3459: the polar goes on to 90 deg, and its flat plate's lift at 45 deg
/// (1.3) is above its own peak (1.25). The wing stalls as before.
#[test]
fn a_polar_to_90_degrees_stalls_the_wing_at_its_own_peak() {
    let mut long = stalling();
    for a in [45.0_f64, 50.0, 60.0, 70.0, 80.0, 90.0] {
        long.alpha.push(a);
        long.cl.push(1.3 * (2.0 * a).to_radians().sin());
        long.cd.push(0.01);
        long.cm.push(0.0);
    }
    assert!(long.cl.iter().any(|&c| c > 1.25));
    assert_eq!(stall_alpha(&long), 14.0);
    let text = avl(0.0, 1.0);
    assert_eq!(sweep(&text, long), sweep(&text, stalling()));
}

#[test]
fn tapered_wing_stalls_further_out() {
    // Taper 0.3 with the quarter-chord line straight: the tip's leading
    // edge at x = 0.25 - 0.25 * 0.3.
    let (onset, clmax) = sweep(&avl(0.175, 0.3), stalling());
    let (station, at) = onset.expect("stall starts in the sweep");
    let (_, amax) = clmax.unwrap();
    assert!(station > 0.4, "outboard: {station}");
    assert!(at <= amax, "onset {at} before CLmax {amax}");
    let (rect, _) = sweep(&avl(0.0, 1.0), stalling());
    assert!(station > rect.unwrap().0);
}

#[test]
fn no_onset_inside_a_linear_polar() {
    let two_pi = 2.0 * std::f64::consts::PI;
    let rows: Vec<(f64, f64)> = (-10..=40)
        .map(f64::from)
        .map(|a| (a, two_pi * a.to_radians()))
        .collect();
    let (onset, clmax) = sweep(&avl(0.0, 1.0), polar(&rows));
    assert_eq!(onset, None);
    // The lift keeps rising: CLmax at the last angle.
    assert_eq!(clmax.unwrap().1, 18.0);
}
