//! T1586: decambering's sections from a side file's polars
//! (`volar_aero::strip_sections`), against `volar_io::polar::lookup_mach`
//! (a separate reading of a table by angle) blended by hand.

use proptest::prelude::*;
use std::f64::consts::TAU;
use volar_aero::decamber::{DecamberError, LiftCurve, lattice_slope};
use volar_aero::polar::{
    SpanPolars, StripWeight, quarter_chord_sweep_cos, read_side_file, strip_weights,
};
use volar_aero::strip_sections::{
    StripSectionsError, StripSectionsProblem, strip_sections, table_polar,
};
use volar_geom::mesh::Mesh;
use volar_io::polar::{PolarSet, lookup_mach};
use volar_testdata::{runs_dir, workspace_root};

/// A polar with a stall: rows of its own, values that depend on Re and Mach.
fn set(reynolds: f64, mach: f64, rows: &[f64], k: f64) -> PolarSet {
    let lift = |a: f64| k * (0.1 * a - 2e-4 * a * a * a) + 0.02 * mach + 1e-9 * reynolds;
    PolarSet {
        reynolds,
        mach,
        alpha: rows.to_vec(),
        cl: rows.iter().map(|&a| lift(a)).collect(),
        cd: rows
            .iter()
            .map(|&a| 0.01 + k * 1e-4 * a * a + 0.01 * mach)
            .collect(),
        cm: rows.iter().map(|&a| -0.05 + 0.002 * k * a).collect(),
    }
}

fn table(k: f64) -> Vec<PolarSet> {
    vec![
        set(2e6, 0.3, &[-7.0, -2.0, 0.0, 3.5, 9.0, 14.0, 18.0], 0.95 * k),
        set(5e5, 0.0, &[-6.0, -1.0, 2.0, 8.0, 12.0, 16.0], 0.8 * k),
        set(2e6, 0.0, &[-8.0, -3.0, 1.0, 5.0, 10.0, 15.0, 19.0], 0.9 * k),
        set(5e5, 0.3, &[-5.0, 0.0, 4.0, 11.0, 17.0], 0.85 * k),
    ]
}

/// What `table_polar` should give at `alpha`, the Reynolds number clamped
/// to the table's.
fn want(t: &[PolarSet], reynolds: f64, mach: f64, alpha: f64) -> [f64; 3] {
    let p = lookup_mach(t, mach.clamp(0.0, 0.3), reynolds.clamp(5e5, 2e6), alpha).unwrap();
    [p.cl, p.cd, p.cm]
}

fn at(p: &PolarSet, alpha: f64) -> [f64; 3] {
    let p = p.at_alpha(alpha).unwrap();
    [p.cl, p.cd, p.cm]
}

fn assert_close(a: [f64; 3], b: [f64; 3], what: &str) {
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() <= 1e-14, "{what}: {a:?} vs {b:?}");
    }
}

/// `test.avl`'s wing and stabilizer and `testcdcl-section.avl`'s wing with
/// their side files, at Reynolds numbers inside and outside the tables: every
/// strip's section is the blend of its two sections' tables; strips of a
/// surface without polars get none.
#[test]
fn the_samples_strips_blend_their_two_sections() {
    let data = workspace_root().join("tests/data/polars");
    let mut empty = 0;
    for (sample, side) in [("test", "test"), ("testcdcl-section", "section")] {
        let case = volar_io::case::load(&runs_dir().join(format!("{sample}.avl"))).unwrap();
        let text = std::fs::read_to_string(data.join(format!("{side}.polars"))).unwrap();
        let polars = read_side_file(&text, &case.avl, &data).unwrap();
        let weights = strip_weights(&case.avl).unwrap();
        let n = weights.len();
        #[allow(clippy::cast_precision_loss)]
        let reynolds: Vec<f64> = (0..n)
            .map(|j| 3e5 * 10f64.powf(j as f64 / (n - 1) as f64))
            .collect();
        let got = strip_sections(&polars, &weights, &reynolds, 0.0, &vec![TAU; n]).unwrap();
        assert_eq!(got.sections.len(), n);
        let mut clamped = Vec::new();
        for (j, (s, w)) in got.sections.iter().zip(&weights).enumerate() {
            let secs = &polars.sections[w.surface];
            let (l, r) = (secs[w.section], secs[w.section + 1]);
            assert_eq!(
                s.is_some(),
                l.is_some() || r.is_some(),
                "{sample} strip {j}"
            );
            let Some(s) = s else {
                empty += 1;
                continue;
            };
            let (l, r) = (l.or(r).unwrap(), r.or(l).unwrap());
            if !(5e5..=2e6).contains(&reynolds[j]) {
                clamped.push(j);
            }
            for a in [-4.0, -1.7, 0.0, 3.3, 8.0] {
                let one = |k: usize| want(&polars.tables[k], reynolds[j], 0.0, a);
                let (p, q) = (one(l), one(r));
                let blend = std::array::from_fn(|i| (1.0 - w.frac) * p[i] + w.frac * q[i]);
                assert_close(
                    at(&s.polar, a),
                    blend,
                    &format!("{sample} strip {j} at {a}"),
                );
            }
            // T3828: the lattice's slope, the polar's zero lift.
            let own = LiftCurve::from_set(&s.polar).unwrap();
            assert_eq!((s.curve.slope, s.curve.zero_lift), (TAU, own.zero_lift));
            assert_ne!(own.slope, TAU);
        }
        assert_eq!(got.clamped, clamped);
        assert!(!clamped.is_empty() && clamped.len() < n);
    }
    assert!(empty > 0, "a surface without polars");
}

/// One section's table at one end, both, and none; a swept wing; the
/// refusals.
#[test]
fn one_sided_swept_and_refused_strips() {
    let weight = |section, frac| StripWeight {
        surface: 0,
        section,
        frac,
        cdcl: None,
    };
    let mut polars = SpanPolars {
        tables: vec![table(1.0), table(1.3)],
        sections: vec![vec![Some(0), Some(1), None, None]],
        karman_tsien: false,
        wave_drag: None,
        sweep_cos: None,
    };
    let weights = [weight(0, 0.25), weight(1, 0.6), weight(2, 0.5)];
    let re = [8e5; 3];
    let got = strip_sections(&polars, &weights, &re, 0.12, &[TAU; 3]).unwrap();
    assert!(got.clamped.is_empty() && got.sections[2].is_none());
    // The strip between a section with a polar and one without takes it whole.
    let (whole, _) = table_polar(&polars.tables[1], 8e5, 0.12).unwrap();
    assert_eq!(got.sections[1].as_ref().unwrap().polar, whole);
    let first = &got.sections[0].as_ref().unwrap().polar;
    for a in [-5.0, -4.2, 0.0, 2.9, 13.0, 16.0] {
        let (p, q) = (
            want(&polars.tables[0], 8e5, 0.12, a),
            want(&polars.tables[1], 8e5, 0.12, a),
        );
        let blend = std::array::from_fn(|i| 0.75 * p[i] + 0.25 * q[i]);
        assert_close(at(first, a), blend, &format!("{a}"));
    }
    // Only the angles all four sets of both tables hold.
    assert_eq!((first.alpha[0], *first.alpha.last().unwrap()), (-5.0, 16.0));

    // Simple sweep theory: Mach, angles, lift, drag and moment.
    let c = 0.8;
    polars.sweep_cos = Some(vec![c; 3]);
    let swept = strip_sections(&polars, &weights[..1], &re[..1], 0.12 / c, &[TAU]).unwrap();
    let swept = swept.sections[0].as_ref().unwrap();
    assert_eq!(swept.polar.alpha.len(), first.alpha.len());
    for a in [-5.0, 0.0, 2.9, 16.0] {
        let plain = at(first, a);
        // At the ends rounding may leave the row just outside.
        let x = (a * c).clamp(swept.polar.alpha[0], *swept.polar.alpha.last().unwrap());
        assert_close(
            at(&swept.polar, x),
            plain.map(|v| v * c * c),
            &format!("swept {a}"),
        );
    }
    // The normal Mach number is 0.12 in both.
    let slope = got.sections[0].as_ref().unwrap().curve.slope;
    assert!((slope - TAU / (1.0 - 0.12f64 * 0.12).sqrt()).abs() <= 1e-14 * slope);
    assert!((swept.curve.slope - c * slope).abs() <= 1e-13 * slope);

    let refused = |p: &SpanPolars| strip_sections(p, &weights, &re, 0.12, &[TAU; 3]).unwrap_err();
    polars.sweep_cos = None;
    // Two sections whose angles never meet, and a polar that never lifts zero.
    polars.tables[1] = vec![set(1e6, 0.0, &[18.5, 19.0], 1.0)];
    let e = refused(&polars);
    assert!(matches!(
        e,
        StripSectionsError::Strip {
            strip: 0,
            problem: StripSectionsProblem::NoCommonAlphas
        }
    ));
    assert_eq!(
        e.to_string(),
        "strip 1: its section polars share no range of alpha"
    );
    polars.sections[0][1] = Some(0);
    polars.sections[0][2] = Some(1);
    polars.sections[0][3] = Some(1);
    let e = strip_sections(
        &polars,
        &[weight(0, 0.5), weight(2, 0.5)],
        &re[..2],
        0.0,
        &[TAU; 2],
    )
    .unwrap_err();
    assert_eq!(
        e,
        StripSectionsError::Strip {
            strip: 1,
            problem: StripSectionsProblem::Polar(DecamberError::NoZeroLift)
        }
    );
    assert!(e.to_string().starts_with("strip 2: "));
}

/// T2711: tables measured at Mach 0 with the Karman-Tsien rule. A section's
/// own set comes back with each row's lift and moment as
/// `compress::karman_tsien` gives them and its angles and drag; between two
/// sections the corrected ones are blended; a swept strip's rule is at its
/// normal Mach number; at Mach 0 nothing changes. The lift found at an
/// angle and the drag and moment there are `lookup_karman_tsien`'s at that
/// lift on a table's row.
#[test]
fn mach_zero_tables_by_the_karman_tsien_rule() {
    use volar_aero::compress::{karman_tsien, lookup_karman_tsien};
    let incompressible = |k: f64| vec![set(1e6, 0.0, &[-6.0, -1.0, 2.0, 8.0, 12.0, 16.0], k)];
    let mut polars = SpanPolars {
        tables: vec![incompressible(1.0), incompressible(1.3)],
        sections: vec![vec![Some(0), Some(0), Some(1)]],
        karman_tsien: true,
        wave_drag: None,
        sweep_cos: None,
    };
    let weight = |section, frac| StripWeight {
        surface: 0,
        section,
        frac,
        cdcl: None,
    };
    let weights = [weight(0, 0.3), weight(1, 0.4)];
    let re = [1e6; 2];
    for mach in [0.2, 0.5, 0.75] {
        let got = strip_sections(&polars, &weights, &re, mach, &[TAU; 2]).unwrap();
        // The table's Mach number is the rule's 0, not a clamp.
        assert!(got.clamped.is_empty());
        let raw = [&polars.tables[0][0], &polars.tables[1][0]];
        let own = &got.sections[0].as_ref().unwrap().polar;
        assert_eq!((&own.alpha, &own.cd), (&raw[0].alpha, &raw[0].cd));
        assert_eq!(own.mach, mach);
        let blend = &got.sections[1].as_ref().unwrap().polar;
        for i in 0..own.alpha.len() {
            let at = format!("Mach {mach}, row {i}");
            for (got, was) in [(own.cl[i], raw[0].cl[i]), (own.cm[i], raw[0].cm[i])] {
                assert_eq!(got, karman_tsien(was, mach), "{at}");
                assert_ne!(got, was, "{at}");
            }
            let mix = |a: f64, b: f64| 0.6 * karman_tsien(a, mach) + 0.4 * karman_tsien(b, mach);
            assert!(
                (blend.cl[i] - mix(raw[0].cl[i], raw[1].cl[i])).abs() <= 1e-14,
                "{at}"
            );
            assert!(
                (blend.cm[i] - mix(raw[0].cm[i], raw[1].cm[i])).abs() <= 1e-14,
                "{at}"
            );
            assert!((blend.cd[i] - (0.6 * raw[0].cd[i] + 0.4 * raw[1].cd[i])).abs() <= 1e-15);
            // Up to the largest lift, where a lift has one angle.
            if own.alpha[i] <= 12.0 {
                let same = lookup_karman_tsien(&polars.tables[0], own.cl[i], 1e6, mach);
                assert!((same.cd - own.cd[i]).abs() <= 1e-14, "{at}: {}", same.cd);
                assert!((same.cm - own.cm[i]).abs() <= 1e-14, "{at}: {}", same.cm);
            }
        }
        // The polar's lift slope rises with the Mach number, and the lattice's.
        let slope = LiftCurve::from_set(own).unwrap().slope;
        let lattice = got.sections[0].as_ref().unwrap().curve.slope;
        assert!((lattice * (1.0 - mach * mach).sqrt() - TAU).abs() < 1e-14);
        let plain = LiftCurve::from_set(raw[0]).unwrap().slope;
        assert!(slope > plain, "{at}: {slope} vs {plain}", at = mach);

        // A swept strip.
        let c = 0.8;
        let mut swept = polars.clone();
        swept.sweep_cos = Some(vec![c; 2]);
        let got = strip_sections(&swept, &weights, &re, mach, &[TAU; 2]).unwrap();
        let own = &got.sections[0].as_ref().unwrap().polar;
        for i in 0..own.alpha.len() {
            let want = c * c * karman_tsien(raw[0].cl[i], c * mach);
            assert!((own.cl[i] - want).abs() <= 1e-15, "{} {want}", own.cl[i]);
            assert_eq!(own.alpha[i], c * raw[0].alpha[i]);
        }
    }
    // At Mach 0, and without the rule, the plain sections.
    let zero = strip_sections(&polars, &weights, &re, 0.0, &[TAU; 2]).unwrap();
    polars.karman_tsien = false;
    assert_eq!(
        zero,
        strip_sections(&polars, &weights, &re, 0.0, &[TAU; 2]).unwrap()
    );

    // Lift so negative that the rule would turn its sign.
    polars.karman_tsien = true;
    polars.tables[1][0].cl[0] = -5.01;
    let e = strip_sections(&polars, &weights, &re, 0.7, &[TAU; 2]).unwrap_err();
    assert_eq!(
        e.to_string(),
        "strip 2: its section polar's lift or moment is too negative for the Karman-Tsien rule at \
         its Mach number"
    );
    // Just short of it the rule gives a lift of hundreds, which no section's
    // angle goes with.
    polars.tables[1][0].cl[0] = -4.98;
    let e = strip_sections(&polars, &weights, &re, 0.7, &[TAU; 2]).unwrap_err();
    let row = polars.tables[1][0].alpha[0];
    assert_eq!(
        e.to_string(),
        format!("strip 2: the polar's lift rises too steeply past alpha {row} deg")
    );
    polars.tables[1][0].cl[0] = -3.0;
    strip_sections(&polars, &weights, &re, 0.7, &[TAU; 2]).unwrap();
}

/// Swept as the side file's `swept` line sets it: the cosine of b737's
/// strips (a sanity check that the mesh's strips and the weights agree).
#[test]
fn b737_sections_follow_the_strips_sweep() {
    let path = runs_dir().join("b737.avl");
    let case = volar_io::case::load(&path).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let weights = strip_weights(&case.avl).unwrap();
    assert_eq!(weights.len(), mesh.strips.len());
    let sections = case
        .avl
        .surfaces
        .iter()
        .map(|s| vec![Some(0); s.sections.len()]);
    let plain = SpanPolars {
        tables: vec![table(1.0)],
        sections: sections.collect(),
        karman_tsien: false,
        wave_drag: None,
        sweep_cos: None,
    };
    let re = vec![1e6; weights.len()];
    let slopes: Vec<f64> = (0..weights.len())
        .map(|j| lattice_slope(&mesh, j))
        .collect();
    let a = strip_sections(&plain, &weights, &re, 0.0, &slopes).unwrap();
    let b = strip_sections(&plain.swept(&mesh), &weights, &re, 0.0, &slopes).unwrap();
    let mut slowed = 0;
    for ((a, b), s) in a.sections.iter().zip(&b.sections).zip(&mesh.strips) {
        let c = quarter_chord_sweep_cos(s);
        let (a, b) = (
            a.as_ref().unwrap().curve.slope,
            b.as_ref().unwrap().curve.slope,
        );
        assert!((b - c * a).abs() <= 1e-13 * a);
        slowed += usize::from(c < 0.95);
    }
    assert!(slowed > 20, "{slowed} swept strips");
}

proptest! {
    /// Any angle, Reynolds and Mach number: `lookup_mach`'s value to 1e-14,
    /// a set's own numbers give that set bit for bit, and the clamp flag is
    /// whether the numbers lie outside the table.
    #[test]
    fn a_tables_polar_equals_the_lookup_by_angle(
        k in 0.5..1.5f64, t in 0.0..1.0f64, re in 2e5..5e6f64, mach in 0.0..0.5f64,
    ) {
        let table = table(k);
        let (p, clamped) = table_polar(&table, re, mach).unwrap();
        prop_assert_eq!(clamped, !(5e5..=2e6).contains(&re) || mach > 0.3);
        prop_assert!(p.alpha.windows(2).all(|w| w[0] < w[1]));
        let a = p.alpha[0] + t * (p.alpha[p.alpha.len() - 1] - p.alpha[0]);
        assert_close(at(&p, a), want(&table, re, mach, a), "table");
        for s in &table {
            let (own, clamped) = table_polar(&table, s.reynolds, s.mach).unwrap();
            prop_assert!(&own == s && !clamped);
        }
    }
}
