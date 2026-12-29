//! T3459: the angle where a section stalls
//! (`volar_aero::decamber::stall_alpha`) is its polar's first real peak.
//!
//! - A table over -90 to 90 deg whose flat plate's lift at 45 deg is above
//!   its peak at 12 deg stalls at 12.
//! - A dip of less than a twentieth on the way up is no stall, a deeper one
//!   is, and without any the largest lift counts, the first of several.
//! - Every polar table in `tests/data` keeps the angle of its largest lift.
//! - Any polar: the same angle whatever rows follow a fall of a twentieth.
//! - T3552: the angle of the stall upside down is that of the polar turned
//!   upside down, with its sign turned, and none where the table ends before it.

use proptest::prelude::*;
use volar_aero::decamber::{stall_alpha, stall_alpha_down};
use volar_io::polar::PolarSet;
use volar_testdata::workspace_root;

fn set(alpha: Vec<f64>, cl: Vec<f64>) -> PolarSet {
    PolarSet {
        reynolds: 1e5,
        mach: 0.0,
        cd: vec![0.01; cl.len()],
        cm: vec![0.0; cl.len()],
        alpha,
        cl,
    }
}

/// The angle of the largest lift of all: the rule before T3459.
fn largest(set: &PolarSet) -> f64 {
    let mut k = 0;
    for i in 1..set.cl.len() {
        if set.cl[i] > set.cl[k] {
            k = i;
        }
    }
    set.alpha[k]
}

/// A thin section at a low Reynolds number: a peak of 0.9 at 12 deg, a fall
/// to 0.7 at 16, then a flat plate's 1.1 sin(2 alpha); below, the same.
fn low_reynolds(to: i32) -> PolarSet {
    let lift = |a: f64| match a.abs() {
        x if x <= 12.0 => 0.075 * a,
        x if x <= 16.0 => (0.9 - 0.05 * (x - 12.0)).copysign(a),
        _ => 1.1 * (2.0 * a).to_radians().sin(),
    };
    let alpha: Vec<f64> = (-to..=to).map(f64::from).collect();
    let cl = alpha.iter().map(|&a| lift(a)).collect();
    set(alpha, cl)
}

/// The polar of the same section flying upside down.
fn turned(set: &PolarSet) -> PolarSet {
    let minus = |v: &[f64]| v.iter().rev().map(|x| -x).collect::<Vec<_>>();
    PolarSet {
        alpha: minus(&set.alpha),
        cl: minus(&set.cl),
        ..set.clone()
    }
}

#[test]
fn the_stall_upside_down_is_the_turned_polars() {
    for to in [16, 45, 90, 180] {
        let of = low_reynolds(to);
        assert_eq!(stall_alpha_down(&of), Some(-12.0), "to {to} deg");
        assert_eq!(stall_alpha_down(&turned(&of)), Some(-12.0), "to {to} deg");
    }
    let of = |cl: [f64; 7]| {
        stall_alpha_down(&set(
            vec![-20.0, -16.0, -12.0, -8.0, -4.0, 0.0, 4.0],
            cl.to_vec(),
        ))
    };
    // A wiggle of 4.9 %, and a rise of 5.1 %.
    assert_eq!(of([-1.0, -1.2, -0.761, -0.8, -0.4, 0.0, 0.4]), Some(-16.0));
    assert_eq!(of([-1.0, -1.2, -0.759, -0.8, -0.4, 0.0, 0.4]), Some(-8.0));
    // The first of two equal ones on the way down.
    assert_eq!(of([-1.0, -1.0, -1.0, -0.8, -0.4, 0.0, 0.4]), Some(-12.0));
    // The table ends at its least lift, begins at zero lift or above, or is one row.
    assert_eq!(of([-1.2, -1.1, -1.0, -0.8, -0.4, 0.0, 0.4]), None);
    assert_eq!(of([0.0, 0.4, 0.8, 1.2, 1.1, 1.0, 0.4]), None);
    assert_eq!(stall_alpha_down(&set(vec![3.0], vec![0.4])), None);
}

#[test]
fn a_flat_plates_lift_past_stall_is_no_peak_of_the_section() {
    for to in [16, 45, 90, 180] {
        assert_eq!(stall_alpha(&low_reynolds(to)), 12.0, "to {to} deg");
    }
    assert_eq!(largest(&low_reynolds(90)), 45.0);
    // From -180 deg the rows below zero lift hold the largest lift of all.
    assert_eq!(largest(&low_reynolds(180)), -135.0);
}

#[test]
fn a_fall_of_a_twentieth_is_a_stall_and_less_is_not() {
    let of = |cl: [f64; 7]| {
        stall_alpha(&set(
            vec![-4.0, 0.0, 4.0, 8.0, 12.0, 16.0, 20.0],
            cl.to_vec(),
        ))
    };
    // A wiggle of 1 % and one of 4.9 %.
    assert_eq!(of([-0.4, 0.0, 0.4, 0.8, 0.792, 1.2, 1.0]), 16.0);
    assert_eq!(of([-0.4, 0.0, 0.4, 0.8, 0.761, 1.2, 1.0]), 16.0);
    // 5.1 %, in one step and in two.
    assert_eq!(of([-0.4, 0.0, 0.4, 0.8, 0.759, 1.2, 1.0]), 8.0);
    assert_eq!(of([-0.4, 0.0, 0.8, 0.77, 0.759, 1.2, 1.0]), 4.0);
    // No fall, and the first of two equal ones.
    assert_eq!(of([-0.4, 0.0, 0.4, 0.8, 1.0, 1.1, 1.2]), 20.0);
    assert_eq!(of([-0.4, 0.0, 0.4, 0.8, 1.0, 1.0, 1.0]), 12.0);
    // A table without a zero-lift angle, and one row alone.
    assert_eq!(of([0.4, 0.5, 0.6, 0.8, 0.7, 0.9, 0.8]), 8.0);
    assert_eq!(stall_alpha(&set(vec![3.0], vec![0.4])), 3.0);
    // All below zero lift.
    assert_eq!(of([-0.9, -0.8, -0.7, -0.6, -0.5, -0.4, -0.5]), 16.0);
    // Zero lift at the last row: none above it.
    assert_eq!(of([-0.6, -0.5, -0.4, -0.3, -0.2, -0.1, 0.0]), 20.0);
}

#[test]
fn every_polar_of_the_repository_keeps_its_stall_angle() {
    fn tables(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                tables(&p, out);
            } else if p.extension().is_some_and(|x| x == "csv") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    tables(&workspace_root().join("tests/data"), &mut files);
    let mut sets = 0;
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        for s in volar_io::polar::read_polar_csv(&text).unwrap_or_default() {
            assert_eq!(stall_alpha(&s), largest(&s), "{}", f.display());
            let last = *s.alpha.last().unwrap();
            let want = Some(-stall_alpha(&s)).filter(|a| *a != -last);
            assert_eq!(stall_alpha_down(&turned(&s)), want, "{}", f.display());
            sets += 1;
        }
    }
    assert!(sets >= 8, "{sets} sets");
}

proptest! {
    /// Lift rising by any steps to a peak, a fall to at most 0.94 of it, and
    /// any lift after: the peak's angle.
    #[test]
    fn what_follows_the_stall_does_not_count(
        rise in prop::collection::vec(0.01f64..0.3, 1..12),
        fall in 0.0f64..0.94,
        after in prop::collection::vec(-2.0f64..3.0, 0..12),
    ) {
        let mut cl = vec![-0.2, 0.0];
        for r in &rise {
            cl.push(cl[cl.len() - 1] + r);
        }
        let peak = cl.len() - 1;
        cl.push(cl[peak] * fall);
        cl.extend(&after);
        // Kept below 1 deg a row so that no later zero is nearer to 0 deg.
        let alpha: Vec<f64> = (0..cl.len()).map(|k| k as f64 - 1.0).collect();
        let want = alpha[peak];
        let polar = set(alpha, cl);
        prop_assert_eq!(stall_alpha(&polar), want);
        prop_assert_eq!(stall_alpha_down(&turned(&polar)), Some(-want));
    }
}
