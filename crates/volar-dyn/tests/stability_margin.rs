//! T1237: `stability_margin` equals the hand chain (sweep, `track_modes`,
//! `crossings`, `refine_crossing`) bit for bit on b737's Cm_w over 0..2;
//! a range without a crossing gives none; refusals name the state.

mod common;

use common::inputs_of;
use volar_dyn::eigen::{
    Derivative, MarginError, SensitivitySweepError, crossings, eigenmodes, refine_crossing,
    stability_margin, stability_margin_until_drop, track_modes,
};
use volar_dyn::eispack::rg_eigenvalues;
use volar_dyn::sysmat::{Missing, SysInputs, ip, sysmat};
use volar_testdata::sys_dump;

fn cm_w() -> Derivative {
    *Derivative::all()
        .iter()
        .find(|d| d.name() == "Cm_w")
        .unwrap()
}

fn modes_at(base: &SysInputs, s: f64) -> Vec<volar_dyn::eigen::Mode> {
    let mut inp = base.clone();
    inp.cmtot_u[2][1] *= s;
    let a = sysmat(&inp).unwrap().a;
    eigenmodes(&a, inp.parval[ip::VEE], inp.bref, inp.unitl).unwrap()
}

fn scaled(base: &SysInputs, d: Derivative, s: f64) -> SysInputs {
    let mut p = base.clone();
    let t = if d.moment {
        &mut p.cmtot_u
    } else {
        &mut p.cftot_u
    };
    t[d.component][d.axis] *= s;
    p
}

#[test]
fn margin_equals_the_hand_chain() {
    let base = inputs_of(&sys_dump("b737").unwrap()[0].state);
    let scales: Vec<f64> = (0..21).map(|i| 0.1 * f64::from(i)).collect();
    let m = stability_margin(&base, cm_w(), &scales).unwrap().unwrap();
    let states: Vec<_> = scales.iter().map(|&s| modes_at(&base, s)).collect();
    let order = track_modes(&states).unwrap();
    let c = crossings(&states, &order, &scales)[0];
    let r = refine_crossing(
        |s| modes_at(&base, s),
        &c,
        scales[c.state],
        scales[c.state + 1],
        1e-10,
    )
    .unwrap();
    assert_eq!(m.scale, r.parameter);
    assert_eq!(m.frequency, r.frequency);
    assert_eq!(m.value, base.cmtot_u[2][1] * r.parameter);
    assert_eq!(m.destabilizing, c.destabilizing);
    assert!(!m.destabilizing);
    assert!(m.scale > 0.1 && m.scale < 0.2, "{}", m.scale);
}

#[test]
fn no_crossing_gives_none() {
    let base = inputs_of(&sys_dump("b737").unwrap()[0].state);
    let scales: Vec<f64> = (0..11).map(|i| 1.0 + 0.1 * f64::from(i)).collect();
    assert_eq!(stability_margin(&base, cm_w(), &scales).unwrap(), None);
    assert_eq!(stability_margin(&base, cm_w(), &[]).unwrap(), None);
    // plane: Cl_p from its value to twice it moves nothing across.
    let plane = inputs_of(&sys_dump("plane").unwrap()[0].state);
    let cl_p = *Derivative::all()
        .iter()
        .find(|d| d.name() == "Cl_p")
        .unwrap();
    assert_eq!(
        stability_margin(&plane, cl_p, &[1.0, 1.5, 2.0]).unwrap(),
        None
    );
}

#[test]
fn refusals_name_the_state() {
    let mut base = inputs_of(&sys_dump("b737").unwrap()[0].state);
    base.parval[ip::MASS] = 0.0;
    let e = stability_margin(&base, cm_w(), &[1.0, 2.0]).unwrap_err();
    assert_eq!(
        e,
        MarginError::State(SensitivitySweepError::Refused {
            index: 0,
            missing: vec![Missing::Mass]
        })
    );
    assert_eq!(
        e.to_string(),
        "state 1: SYSMAT refused it: the mass must be above 0"
    );
}

/// T2816: a pair that splits into two real roots inside the crossing's
/// bracket (found in b737, bd and supra by sweeping every derivative down
/// to minus its value, and up): the margin is where the number of unstable
/// modes changes, not a panic. Every other margin is the hand chain's.
#[test]
fn a_pair_that_splits_inside_the_bracket() {
    let kept = |base: &SysInputs, d: Derivative, s: f64| {
        let p = scaled(base, d, s);
        let a = sysmat(&p).unwrap().a;
        eigenmodes(&a, p.parval[ip::VEE], p.bref, p.unitl).unwrap()
    };
    // T3124: without AVL's tolerance, a slow mode keeps its place up to its
    // crossing; the position's and the heading's exact zeros aside.
    let all = |base: &SysInputs, d: Derivative, s: f64| {
        let p = scaled(base, d, s);
        let mut modes = eigenmodes(&sysmat(&p).unwrap().a, 0.0, p.bref, p.unitl).unwrap();
        modes.retain(|m| (m.value.re, m.value.im) != (0.0, 0.0));
        assert_eq!(modes.len(), 8);
        modes
    };
    let unstable = |base: &SysInputs, d: Derivative, s: f64| {
        let modes = all(base, d, s);
        modes.iter().filter(|m| m.value.re > 0.0).count()
    };
    let mut split = Vec::new();
    let mut chained = 0;
    for name in ["plane", "b737", "bd", "supra"] {
        let base = inputs_of(&sys_dump(name).unwrap()[0].state);
        for d in Derivative::all() {
            for (step, count) in [(-0.1, 21), (-0.3, 7), (0.5, 11)] {
                let scales: Vec<f64> = (0..count).map(|k| 1.0 + step * f64::from(k)).collect();
                let (m, stop) = stability_margin_until_drop(&base, d, &scales).unwrap();
                let n = stop.map_or(scales.len(), |s| {
                    scales.iter().position(|x| *x == s).unwrap()
                });
                let states: Vec<_> = scales[..n].iter().map(|&s| kept(&base, d, s)).collect();
                let order = track_modes(&states).unwrap();
                let Some(c) = crossings(&states, &order, &scales[..n]).first().copied() else {
                    assert_eq!(m, None);
                    continue;
                };
                let (lo, hi) = (scales[c.state], scales[c.state + 1]);
                match refine_crossing(|s| all(&base, d, s), &c, lo, hi, 1e-10) {
                    Ok(r) => {
                        let m = m.unwrap();
                        assert_eq!((m.scale, m.frequency), (r.parameter, r.frequency));
                        chained += 1;
                    }
                    Err(_) => split.push((name, d, step, m)),
                }
            }
        }
    }
    assert!(chained > 50, "{chained}");
    // Steps of 0.1 and 0.3 find the same place.
    let scale = |step: f64| {
        let row = split
            .iter()
            .find(|r| r.0 == "supra" && r.1.name() == "Cm_w" && r.2 == step);
        row.and_then(|r| r.3).unwrap().scale
    };
    assert!((scale(-0.1) - scale(-0.3)).abs() < 1e-8);
    for (name, d, step, m) in split {
        let base = inputs_of(&sys_dump(name).unwrap()[0].state);
        let m = m.unwrap();
        let before = unstable(&base, d, m.scale - 1e-5 * step.signum());
        let after = unstable(&base, d, m.scale + 1e-5 * step.signum());
        assert_eq!(after > before, m.destabilizing);
        assert_ne!(after, before, "{name} {}", d.name());
    }
}

/// T3124: where a real mode crosses, AVL's own reduction (`rg_eigenvalues`,
/// without its tolerance) has that mode at zero, too: its eigenvalue goes
/// from one sign to the other within 1e-9 of the scale around the margin.
/// With the tolerance the spiral's crossings were up to 0.006 beside it.
#[test]
fn a_real_mode_is_at_zero_at_its_margin() {
    // How many real eigenvalues are positive, and the slowest one's size.
    let real = |base: &SysInputs, d: Derivative, s: f64| {
        let a = sysmat(&scaled(base, d, s)).unwrap().a;
        let rows: Vec<Vec<f64>> = a.iter().map(|r| r.to_vec()).collect();
        let mut values = rg_eigenvalues(&rows).unwrap();
        values.retain(|v| *v != (0.0, 0.0));
        assert_eq!(values.len(), 8);
        let real = values.iter().filter(|v| v.1 == 0.0).map(|v| v.0);
        (
            real.clone().filter(|v| *v > 0.0).count(),
            real.fold(f64::INFINITY, |m, v| m.min(v.abs())),
        )
    };
    let mut slow = 0;
    for name in ["plane", "b737", "bd", "supra"] {
        let base = inputs_of(&sys_dump(name).unwrap()[0].state);
        for d in Derivative::all() {
            let scales: Vec<f64> = (0..21).map(|k| 1.0 + 0.1 * f64::from(k)).collect();
            let back: Vec<f64> = (0..21).map(|k| 1.0 - 0.1 * f64::from(k)).collect();
            for scales in [scales, back] {
                let (m, _) = stability_margin_until_drop(&base, d, &scales).unwrap();
                let Some(m) = m.filter(|m| m.frequency == 0.0) else {
                    continue;
                };
                let below = real(&base, d, m.scale - 1e-9);
                let above = real(&base, d, m.scale + 1e-9);
                let what = format!("{name} {}: {below:?} {above:?}", d.name());
                assert_eq!(below.0.abs_diff(above.0), 1, "{what}");
                assert!(below.1 < 1e-7 && above.1 < 1e-7, "{what}");
                slow += 1;
            }
        }
    }
    assert!(slow > 10, "{slow}");
}
