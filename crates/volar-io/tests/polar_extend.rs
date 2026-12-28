//! T3460: a section polar carried on to 90 deg
//! (`volar_io::polar::PolarSet::extended`).
//!
//! - The rows of the table keep their bits, and the added ones follow Viterna
//!   and Corrigan's formulas, which are written out here in degrees and with
//!   the constants solved from the last row another way.
//! - At the joint the formulas give the last row itself; at 90 deg there is
//!   no lift, the drag asked for and the force at half chord.
//! - A table turned upside down is carried on upside down (proptest), every
//!   table reads back exactly, and its alphas increase.
//! - A flat plate's own polar goes on as a flat plate's.
//! - An end that has not stalled stays, and the refusals' words are exact.

use proptest::prelude::*;
use volar_io::polar::{PolarSet, read_polar_csv, write_polar_csv};
use volar_io::polar_extend::{ExtendError, PLATE_CD};

fn set(rows: &[[f64; 4]]) -> PolarSet {
    let column = |k: usize| rows.iter().map(|r| r[k]).collect();
    PolarSet {
        reynolds: 3e5,
        mach: 0.1,
        alpha: column(0),
        cl: column(1),
        cd: column(2),
        cm: column(3),
    }
}

/// A made-up section: stalls at 13 deg, ends at 17.5; not stalled at -6.
fn section() -> PolarSet {
    set(&[
        [-6.0, -0.4, 0.012, -0.05],
        [0.0, 0.25, 0.008, -0.05],
        [6.0, 0.9, 0.010, -0.045],
        [13.0, 1.45, 0.025, -0.02],
        [15.0, 1.4, 0.05, -0.02],
        [17.5, 1.15, 0.12, -0.06],
    ])
}

/// The same section upside down.
fn turned(p: &PolarSet) -> PolarSet {
    let back = |v: &[f64], s: f64| v.iter().rev().map(|x| s * x + 0.0).collect();
    PolarSet {
        alpha: back(&p.alpha, -1.0),
        cl: back(&p.cl, -1.0),
        cd: back(&p.cd, 1.0),
        cm: back(&p.cm, -1.0),
        ..p.clone()
    }
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn the_rows_follow_the_formulas_and_the_table_keeps_its_bits() {
    let own = section();
    for cd_max in [PLATE_CD, 1.3] {
        let e = own.extended(cd_max).unwrap();
        let n = own.alpha.len();
        // 20, 22, ..., 90 deg: 18 is nearer than a degree to 17.5.
        assert_eq!((e.below, e.above), (0, 36));
        assert_eq!(e.set.alpha.len(), n + 36);
        for (a, b) in [
            (&own.alpha, &e.set.alpha),
            (&own.cl, &e.set.cl),
            (&own.cd, &e.set.cd),
            (&own.cm, &e.set.cm),
        ] {
            assert_eq!(a[..], b[..n]);
        }
        assert_eq!((e.set.reynolds, e.set.mach), (own.reynolds, own.mach));
        // cl sin a / cos a = cd_max sin^2 a + A cos a and
        // cd / cos a = cd_max sin^2 a / cos a + B: A and B by themselves.
        let part = |a: f64, cl: f64, cd: f64| {
            let r = a.to_radians();
            (
                (cl * r.tan() - cd_max * r.sin().powi(2)) / r.cos(),
                (cd - cd_max * (1.0 - r.cos().powi(2))) / r.cos(),
            )
        };
        let (want_a, want_b) = part(17.5, 1.15, 0.12);
        for k in n..e.set.alpha.len() - 1 {
            let (a, cl, cd) = (e.set.alpha[k], e.set.cl[k], e.set.cd[k]);
            assert_eq!(a, 20.0 + 2.0 * (k - n) as f64);
            let (got_a, got_b) = part(a, cl, cd);
            // Near 90 deg a cosine of 0.035 divides the rounding.
            assert!(near(got_a, want_a, 1e-12), "{a}: {got_a} {want_a}");
            assert!(near(got_b, want_b, 1e-12), "{a}: {got_b} {want_b}");
            // The force's place, evenly from the last row's to half chord.
            let place = |a: f64, cl: f64, cd: f64, cm: f64| {
                let r = a.to_radians();
                0.25 - cm / (cl * r.cos() + cd * r.sin())
            };
            let from = place(17.5, 1.15, 0.12, -0.06);
            let want = from + (0.5 - from) * (a - 17.5) / 72.5;
            assert!(near(place(a, cl, cd, e.set.cm[k]), want, 1e-13), "{a}");
        }
        let last = e.set.alpha.len() - 1;
        assert_eq!(
            [
                e.set.alpha[last],
                e.set.cl[last],
                e.set.cd[last],
                e.set.cm[last]
            ],
            [90.0, 0.0, cd_max, -0.25 * cd_max]
        );
    }
}

/// The formulas pass through the table's last row: a table that ends with the
/// first added row goes on as the shorter one did.
#[test]
fn the_joint_is_continuous() {
    let mut own = section();
    let first = own.extended(PLATE_CD).unwrap();
    let n = own.alpha.len();
    for (v, all) in [
        (&mut own.alpha, &first.set.alpha),
        (&mut own.cl, &first.set.cl),
        (&mut own.cd, &first.set.cd),
        (&mut own.cm, &first.set.cm),
    ] {
        v.push(all[n]);
    }
    let second = own.extended(PLATE_CD).unwrap();
    assert_eq!(second.above, 35);
    assert_eq!(second.set.alpha, first.set.alpha);
    for (a, b) in [
        (&second.set.cl, &first.set.cl),
        (&second.set.cd, &first.set.cd),
        (&second.set.cm, &first.set.cm),
    ] {
        for (x, y) in a.iter().zip(b) {
            assert!(near(*x, *y, 1e-13), "{x} {y}");
        }
    }
}

/// A plate whose force is across it: cl = 2 sin a cos a, cd = 2 sin^2 a.
/// Its table from -60 to 60 deg goes on as the same, both constants zero.
#[test]
fn a_flat_plate_stays_a_flat_plate() {
    let plate = |a: f64| {
        let r = a.to_radians();
        [
            a,
            2.0 * r.sin() * r.cos(),
            2.0 * r.sin().powi(2),
            -r.sin() / 2.0,
        ]
    };
    let rows: Vec<[f64; 4]> = (-6..=6).map(|k| plate(f64::from(k) * 10.0)).collect();
    let e = set(&rows).extended(2.0).unwrap();
    assert_eq!((e.below, e.above), (15, 15));
    assert_eq!(e.set.alpha.len(), 13 + 30);
    for k in 0..e.set.alpha.len() {
        let want = plate(e.set.alpha[k]);
        assert!(near(e.set.cl[k], want[1], 1e-14), "{want:?}");
        assert!(near(e.set.cd[k], want[2], 1e-14), "{want:?}");
        assert!(near(e.set.cm[k], want[3], 1e-14), "{want:?}");
    }
}

#[test]
fn only_a_stalled_end_goes_on() {
    let below = turned(&section()).extended(PLATE_CD).unwrap();
    assert_eq!((below.below, below.above), (36, 0));
    assert_eq!(below.set.alpha[0], -90.0);
    // No lift at -90 deg has no sign.
    assert!(below.set.cl[0] == 0.0 && below.set.cl[0].is_sign_positive());
    // The last row is the largest lift, or the lift there is gone or down,
    // or the drag is not positive, or the table is at 90 deg already.
    let with_end = |end: [f64; 4]| {
        let mut p = section();
        for (v, x) in [&mut p.alpha, &mut p.cl, &mut p.cd, &mut p.cm]
            .into_iter()
            .zip(end)
        {
            v.push(x);
        }
        p.extended(PLATE_CD)
    };
    assert!(with_end([30.0, 0.9, 0.5, -0.1]).is_ok());
    for end in [
        [30.0, 1.45, 0.5, -0.1],
        [30.0, 1.6, 0.5, -0.1],
        [30.0, 0.0, 0.5, -0.1],
        [30.0, -0.3, 0.5, -0.1],
        [30.0, 0.9, 0.0, -0.1],
        [90.0, 0.1, 2.0, -0.5],
        [170.0, 0.1, 0.1, 0.1],
    ] {
        assert_eq!(with_end(end), Err(ExtendError::NoStall), "{end:?}");
    }
    let empty = set(&[]);
    assert_eq!(empty.extended(2.0), Err(ExtendError::NoStall));
    assert_eq!(
        ExtendError::NoStall.to_string(),
        "the polar ends before its section stalls: its lift has no peak inside the table"
    );
    for cd in [0.0, -1.0, f64::INFINITY] {
        assert_eq!(section().extended(cd), Err(ExtendError::BadDrag(cd)));
    }
    assert!(matches!(
        section().extended(f64::NAN),
        Err(ExtendError::BadDrag(_))
    ));
    assert_eq!(
        ExtendError::BadDrag(-1.0).to_string(),
        "the drag coefficient at 90 deg must be a positive number, not -1"
    );
}

#[test]
fn the_first_row_is_a_degree_past_the_table() {
    for (end, first) in [
        (17.0, 18.0),
        (17.01, 20.0),
        (18.0, 20.0),
        (19.5, 22.0),
        (87.0, 88.0),
        (87.5, 90.0),
        (89.9, 90.0),
    ] {
        let p = set(&[
            [0.0, 0.0, 0.01, 0.0],
            [12.0, 1.2, 0.02, 0.0],
            [end, 0.8, 0.4, -0.1],
        ]);
        let e = p.extended(PLATE_CD).unwrap();
        assert_eq!(e.set.alpha[3], first, "{end}");
    }
}

proptest! {
    #[test]
    fn any_stalled_table_goes_on_either_way_up(
        end in 12.0f64..60.0,
        peak in 0.5f64..2.0,
        lost in 0.02f64..0.8,
        cd in 0.01f64..1.0,
        cm in -0.3f64..0.1,
        cd_max in 1.0f64..2.2,
    ) {
        let p = set(&[
            [-3.0, -0.2, 0.01, -0.01],
            [1.0, 0.2, 0.01, -0.01],
            [11.0, peak, 0.02, -0.01],
            [end, peak * (1.0 - lost), cd, cm],
        ]);
        let e = p.extended(cd_max).unwrap();
        prop_assert_eq!(e.below, 0);
        prop_assert!(e.set.alpha.windows(2).all(|w| w[1] > w[0]));
        prop_assert_eq!(*e.set.alpha.last().unwrap(), 90.0);
        let text = write_polar_csv(std::slice::from_ref(&e.set));
        prop_assert_eq!(read_polar_csv(&text).unwrap(), vec![e.set.clone()]);
        let back = turned(&p).extended(cd_max).unwrap();
        prop_assert_eq!((back.below, back.above), (e.above, 0));
        prop_assert_eq!(turned(&back.set), e.set);
    }
}
