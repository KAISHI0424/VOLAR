//! T3458: which zero of a polar's lift is its zero-lift angle
//! (`volar_aero::decamber::LiftCurve::from_set`).
//!
//! - A polar over -90 to 90 deg (and over -180 to 180) has the curve of its
//!   own rows from -10 to 10 deg, bit for bit, and its strips the same
//!   residuals.
//! - Every polar table in `tests/data` keeps the curve of the rule
//!   before (the first pair of rows whose lift changes sign), which is
//!   written out here.
//! - Any polar: the rising pair nearest to 0 deg, found another way.
//! - A lift that crosses zero only while it falls, or stays there, is refused.

use proptest::prelude::*;
use volar_aero::decamber::{DecamberError, LiftCurve, StripSection, residuals};
use volar_io::polar::PolarSet;
use volar_testdata::workspace_root;

fn set(alpha: Vec<f64>, cl: Vec<f64>) -> PolarSet {
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        cd: vec![0.01; cl.len()],
        cm: vec![0.0; cl.len()],
        alpha,
        cl,
    }
}

/// The rule before T3458.
fn first_crossing(set: &PolarSet) -> Option<LiftCurve> {
    let k = (1..set.cl.len()).find(|&k| set.cl[k - 1] * set.cl[k] <= 0.0)?;
    let (a0, a1) = (set.alpha[k - 1].to_radians(), set.alpha[k].to_radians());
    let slope = (set.cl[k] - set.cl[k - 1]) / (a1 - a0);
    Some(LiftCurve {
        slope,
        zero_lift: a0 - set.cl[k - 1] / slope,
    })
}

/// A cambered section's lift from -180 to 180 deg: 0.11 per degree about
/// -2.3 deg to its stalls, then a flat plate's, which is zero at 90 deg
/// (falling) and at 180 (rising).
fn whole_circle(a: f64) -> f64 {
    if (-13.0..=13.0).contains(&a) {
        0.11 * (a + 2.3)
    } else {
        1.1 * (2.0 * a).to_radians().sin()
    }
}

#[test]
fn a_polar_far_past_stall_has_the_curve_of_its_middle() {
    let rows = |to: i32| {
        let alpha: Vec<f64> = (-to..=to).map(f64::from).collect();
        let cl = alpha.iter().map(|&a| whole_circle(a)).collect();
        set(alpha, cl)
    };
    let middle = StripSection::new(rows(10)).unwrap();
    assert!((middle.curve.zero_lift.to_degrees() + 2.3).abs() < 1e-12);
    for to in [90, 95, 170, 180] {
        let whole = StripSection::new(rows(to)).unwrap();
        assert_eq!(whole.curve, middle.curve, "to {to} deg");
        let (cl, delta) = ([-0.4, 0.0, 0.9], [0.0, 0.01, -0.02]);
        let of = |s: &StripSection| residuals(&cl, &delta, &vec![Some(s.clone()); 3]).unwrap();
        assert_eq!(of(&whole), of(&middle), "to {to} deg");
    }
    // The rule before took a zero deep in stall from the wider ones.
    for to in [95, 180] {
        let old = first_crossing(&rows(to)).unwrap();
        assert!(old.zero_lift.to_degrees() < -85.0, "{old:?}");
    }
}

#[test]
fn every_polar_of_the_repository_keeps_its_curve() {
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
    let (mut read, mut sets) = (0, 0);
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(table) = volar_io::polar::read_polar_csv(&text) else {
            continue;
        };
        read += 1;
        for s in &table {
            // A table of a few angles past stall has no zero lift.
            match (LiftCurve::from_set(s), first_crossing(s)) {
                (Ok(got), Some(want)) => assert_eq!(got, want, "{}", f.display()),
                (Err(e), want) => {
                    assert_eq!(e, DecamberError::NoZeroLift, "{}", f.display());
                    assert!(want.is_none(), "{}", f.display());
                }
                (got, want) => panic!("{}: {got:?} {want:?}", f.display()),
            }
            sets += 1;
        }
    }
    assert!(read >= 8 && sets >= read, "{read} tables, {sets} sets");
}

#[test]
fn a_row_at_zero_lift_gives_the_pair_before_it() {
    // -1 to 0 deg and 0 to 2 deg meet at zero lift with other slopes.
    let s = set(vec![-1.0, 0.0, 2.0], vec![-0.1, 0.0, 0.3]);
    let c = LiftCurve::from_set(&s).unwrap();
    assert_eq!(c, first_crossing(&s).unwrap());
    assert!((c.slope - 0.1 / 1f64.to_radians()).abs() < 1e-12);
    // At other angles too, where the two pairs' differ in rounding alone.
    for k in -200..200 {
        let a = f64::from(k) * 0.1;
        let s = set(vec![a - 2.2, a, a + 4.4], vec![-0.3, 0.0, 0.3]);
        let c = LiftCurve::from_set(&s).unwrap();
        assert_eq!(c, first_crossing(&s).unwrap(), "{a}");
    }
    // At the table's start there is no pair before it.
    let s = set(vec![0.0, 2.0], vec![0.0, 0.3]);
    let c = LiftCurve::from_set(&s).unwrap();
    assert_eq!((c.zero_lift, c.slope), (0.0, 0.3 / 2f64.to_radians()));
}

#[test]
fn a_lift_that_only_falls_through_zero_is_refused() {
    let of = |cl: &[f64]| {
        let alpha = (0..cl.len()).map(|k| k as f64 * 4.0 - 4.0).collect();
        LiftCurve::from_set(&set(alpha, cl.to_vec()))
    };
    let e = of(&[0.4, 0.1, -0.3]).unwrap_err();
    assert_eq!(e, DecamberError::FallingLiftCurve);
    assert_eq!(
        e.to_string(),
        "the polar's lift falls where it crosses zero"
    );
    // From above zero down to it, and from it downwards.
    assert_eq!(of(&[0.4, 0.0]), Err(DecamberError::FallingLiftCurve));
    assert_eq!(of(&[0.0, -0.4]), Err(DecamberError::FallingLiftCurve));
    // The first pair names the reason where there are two.
    assert_eq!(of(&[0.4, 0.0, 0.0]), Err(DecamberError::FallingLiftCurve));
    assert_eq!(of(&[0.0, 0.0, -0.1]), Err(DecamberError::FlatLiftCurve));
    assert_eq!(of(&[0.4, 0.1]), Err(DecamberError::NoZeroLift));
    assert_eq!(of(&[0.4]), Err(DecamberError::NoZeroLift));
    assert_eq!(of(&[]), Err(DecamberError::NoZeroLift));
    // A rise anywhere is a lift curve.
    assert!((of(&[0.4, -0.1, 0.1]).unwrap().zero_lift.to_degrees() - 2.0).abs() < 1e-12);
    assert!(of(&[0.0, 0.0, 0.1]).unwrap().slope > 0.0);
}

proptest! {
    /// Lifts without a zero among them, at rows a whole number of degrees
    /// apart: the rising crossing nearest to 0 deg by sorting them all.
    #[test]
    fn the_nearest_rise_of_any_polar(
        start in -180i32..0,
        rows in prop::collection::vec((1i32..9, prop_oneof![-1.5f64..-0.01, 0.01f64..1.5]), 2..60),
    ) {
        let mut a = start;
        let alpha: Vec<f64> = rows.iter().map(|r| { a += r.0; f64::from(a) }).collect();
        let cl: Vec<f64> = rows.iter().map(|r| r.1).collect();
        let mut rises: Vec<(f64, f64)> = (1..cl.len())
            .filter(|&k| cl[k - 1] < 0.0 && cl[k] > 0.0)
            .map(|k| {
                let (run, rise) = (alpha[k] - alpha[k - 1], cl[k] - cl[k - 1]);
                (alpha[k] - cl[k] * run / rise, rise / run)
            })
            .collect();
        rises.sort_by(|x, y| x.0.abs().total_cmp(&y.0.abs()));
        let falls = cl.windows(2).any(|w| w[0] > 0.0 && w[1] < 0.0);
        match LiftCurve::from_set(&set(alpha, cl)) {
            Ok(c) => {
                let (zero, slope) = rises[0];
                prop_assert!((c.zero_lift.to_degrees() - zero).abs() < 1e-10, "{c:?} {zero}");
                prop_assert!((c.slope.to_radians() / slope - 1.0).abs() < 1e-12, "{c:?} {slope}");
            }
            Err(e) => {
                prop_assert!(rises.is_empty());
                let want = if falls { DecamberError::FallingLiftCurve } else { DecamberError::NoZeroLift };
                prop_assert_eq!(e, want);
            }
        }
    }
}
