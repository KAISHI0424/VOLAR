//! T3343: the locus over the gain of a damper with a washout filter. Every
//! row holds `washed_loop`'s eigenvalues bit for bit; the filter's own mode is
//! the one that `-1/T` turns into as the gain grows, followed here in a great
//! many small steps on every sample; at a gain of zero the airplane's modes
//! have the names they have alone, and with an endless time constant the rows
//! are `gain_locus`'.

mod common;

use common::inputs_of;
use volar_dyn::eigen::{Eigenvalue, eigenvalues};
use volar_dyn::locus::{LocusRow, gain_locus, locus_crossings, washed_gain_locus};
use volar_dyn::names::ModeName;
use volar_dyn::response::washed_loop;
use volar_dyn::sysmat::{NSYS, StateSpace, SysInputs, ip, sysmat};
use volar_dyn::washout::WashedLoop;
use volar_testdata::{SYS_CASES, sys_dump};

const TIMES: [f64; 4] = [0.3, 1.0, 4.0, 30.0];

/// Each sample's first case.
fn samples() -> Vec<(&'static str, StateSpace, SysInputs)> {
    let of = |name: &'static str| {
        let inp = inputs_of(&sys_dump(name).unwrap()[0].state);
        (name, sysmat(&inp).unwrap(), inp)
    };
    SYS_CASES.iter().map(|name| of(name)).collect()
}

/// The dampers of a sample: each rate (q, p, r) with the control that moves it
/// most, and the gain that adds 1 1/s to the state's damping.
fn dampers(system: &StateSpace) -> Vec<((usize, usize), f64)> {
    let of = |state: usize| {
        let row = &system.b[state];
        let most = |a: &usize, b: &usize| row[*a].abs().total_cmp(&row[*b].abs());
        let control = (0..row.len()).max_by(most)?;
        (row[control] != 0.0).then(|| ((state, control), 1.0 / row[control]))
    };
    [2, 5, 6].into_iter().filter_map(of).collect()
}

fn far(a: Eigenvalue, b: Eigenvalue) -> f64 {
    (a.re - b.re).hypot(a.im - b.im)
}

fn bits(mut v: Vec<Eigenvalue>) -> Vec<(u64, u64)> {
    let mut k: Vec<_> = (v.drain(..))
        .map(|e| (e.re.to_bits(), e.im.to_bits()))
        .collect();
    k.sort_unstable();
    k
}

fn found(row: &LocusRow) -> Vec<Eigenvalue> {
    row.eigenvalues.iter().flatten().copied().collect()
}

/// A row's eigenvalues of one name.
fn called(row: &LocusRow, name: ModeName) -> Vec<Eigenvalue> {
    let of = row.eigenvalues.iter().zip(&row.names);
    of.filter(|(_, n)| **n == Some(name))
        .filter_map(|(e, _)| *e)
        .collect()
}

#[test]
fn rows_hold_the_washed_loops_eigenvalues() {
    let (mut rows_seen, mut pairs, mut lower) = (0, 0, 0);
    for (name, system, inp) in samples() {
        for (at, unit) in dampers(&system) {
            for t in TIMES {
                let gains = [0.0, 0.2, 1.0, 5.0, -0.5].map(|g| g * unit);
                let rows = washed_gain_locus(&system, &inp, at, t, &gains).unwrap();
                for (n, (row, k)) in rows.iter().zip(gains).enumerate() {
                    let a = washed_loop(&system.a, &system.b, at, k, t);
                    let own = eigenvalues(&a, inp.parval[ip::VEE], inp.bref, inp.unitl).unwrap();
                    assert_eq!(row.value, k);
                    assert_eq!(bits(found(row)), bits(own), "{name} {at:?} {t} {k}");
                    // One filter; every mode named. Of an oscillation of it
                    // the other half has the name of the airplane's mode.
                    let [filter] = called(row, ModeName::Filter)[..] else {
                        panic!("{name} {at:?} {t} {k}: {row:?}")
                    };
                    let pair = filter.im != 0.0;
                    let other = row.eigenvalues.iter().zip(&row.infos);
                    let mut other = other.filter_map(|(e, i)| Some(((*e)?, (*i)?)));
                    let half = Eigenvalue {
                        re: filter.re,
                        im: -filter.im,
                    };
                    if let Some((_, info)) = other.find(|(e, _)| pair && *e == half) {
                        // The filter's is the half with the positive frequency, or
                        // the one in the column that had it in the row before (T3785).
                        let had = |value: Eigenvalue| {
                            let at = row.eigenvalues.iter().position(|e| *e == Some(value));
                            let before =
                                rows[..n].last().and_then(|r| *r.names.get(at.unwrap())?);
                            before == Some(ModeName::Filter)
                        };
                        let first = filter.im > 0.0;
                        assert!(!had(half) && (first || had(filter)), "{row:?}");
                        lower += usize::from(!first);
                        assert!(info.name.is_airplanes(), "{info:?}");
                        assert_eq!(info.period, Some(std::f64::consts::TAU / filter.im.abs()));
                    } else {
                        assert!(!pair, "{name} {at:?} {t} {k}: {row:?}");
                    }
                    let bare = row.eigenvalues.iter().zip(&row.names);
                    assert!(bare.clone().all(|(e, n)| e.is_some() == n.is_some()));
                    rows_seen += 1;
                    pairs += usize::from(pair);
                }
            }
        }
    }
    assert!(rows_seen > 500 && pairs > 5, "{rows_seen} {pairs}");
    assert!(lower > 0);
}

/// By hand: a yaw rate that decays at 2 1/s and a filter of 1 s, whose roots
/// solve `s^2 + (3 + k) s + 2 = 0`. The filter's is the slower one, -1, up to
/// where the two meet; then the half with the positive frequency is; and of
/// the two growing roots past it the faster one is.
#[test]
fn a_filter_that_meets_a_mode() {
    let mut a = [[0.0; NSYS]; NSYS];
    a[6][6] = -2.0;
    let mut b = vec![vec![0.0]; NSYS];
    b[6][0] = 1.0;
    let mut system = samples().swap_remove(0).1;
    (system.a, system.b) = (a, b);
    let root = |k: f64| {
        let washed = WashedLoop::new(&system, (6, 0), k, 1.0);
        washed.filter_root().unwrap().unwrap()
    };
    let (half, disc) = (-1.5_f64, |k: f64| (3.0 + k) * (3.0 + k) / 4.0 - 2.0);
    for (k, re, im) in [
        (0.0, -1.0, 0.0),
        (7.0, half - 3.5 + disc(7.0).sqrt(), 0.0),
        (-0.1, half + 0.05 + disc(-0.1).sqrt(), 0.0),
        (-0.5, half + 0.25, (-disc(-0.5)).sqrt()),
        (-3.0, 0.0, 2f64.sqrt()),
        (-6.0, 2.0, 0.0),
        (-9.0, 3.0 + disc(-9.0).sqrt(), 0.0),
    ] {
        let e = root(k);
        assert!(
            far(e, Eigenvalue { re, im }) <= 1e-14,
            "{k}: {e:?} {re} {im}"
        );
    }
}

/// At a gain of zero the filter stands beside the airplane: `-1/T` to the last
/// bit, and the airplane's modes with their own names and time scales.
#[test]
fn without_a_gain_the_airplane_keeps_its_modes() {
    for (name, system, inp) in samples() {
        for (at, _) in dampers(&system) {
            for t in TIMES {
                let washed = &washed_gain_locus(&system, &inp, at, t, &[0.0]).unwrap()[0];
                let own = Eigenvalue {
                    re: -1.0 / t,
                    im: 0.0,
                };
                assert_eq!(called(washed, ModeName::Filter), [own], "{name} {t}");
                let plain = &gain_locus(&system, &inp, at, &[0.0]).unwrap()[0];
                let mut rest = washed.clone();
                let filter = rest.names.iter().position(|n| *n == Some(ModeName::Filter));
                let filter = filter.unwrap();
                rest.eigenvalues.remove(filter);
                rest.names.remove(filter);
                let info = rest.infos.remove(filter).unwrap();
                assert_eq!(rest.eigenvalues, plain.eigenvalues, "{name} {t}");
                assert_eq!(rest.names, plain.names, "{name} {t}");
                let ln2 = std::f64::consts::LN_2;
                assert_eq!((info.natural_frequency, info.damping_ratio), (1.0 / t, 1.0));
                assert_eq!((info.period, info.time_to_double), (None, None));
                let half = info.time_to_half.unwrap();
                assert!((half - ln2 * t).abs() <= 1e-15 * half, "{half}");
            }
        }
    }
}

/// An endless time constant is no filter: the rows of the plain loop.
#[test]
fn an_endless_filter_is_the_plain_loop() {
    for (name, system, inp) in samples() {
        for (at, unit) in dampers(&system) {
            let gains = [0.0, 0.3, 2.0].map(|g| g * unit);
            let washed = washed_gain_locus(&system, &inp, at, f64::INFINITY, &gains).unwrap();
            let plain = gain_locus(&system, &inp, at, &gains).unwrap();
            for (w, p) in washed.iter().zip(&plain) {
                assert_eq!(w.names, p.names, "{name} {at:?}");
                for (a, b) in found(w).into_iter().zip(found(p)) {
                    assert!(
                        far(a, b) <= 1e-9 * a.re.hypot(a.im).max(1e-3),
                        "{a:?} {b:?}"
                    );
                }
            }
        }
    }
}

/// The filter's root found from one gain alone is the one that 4,000 even
/// steps from no gain lead to, wherever those steps never come near a meeting
/// of two modes, where which is which is a rule and no fact.
#[test]
fn the_filter_is_where_small_steps_lead() {
    const STEPS: usize = 4000;
    let (mut seen, mut met) = (0, 0);
    for (name, system, _) in samples() {
        for (at, unit) in dampers(&system) {
            for t in TIMES {
                let all = |k: f64| {
                    let a = washed_loop(&system.a, &system.b, at, k, t);
                    let mut found = eigenvalues(&a, 0.0, 1.0, 1.0).unwrap();
                    found.retain(|e| e.re != 0.0 || e.im != 0.0);
                    found
                };
                let last = 4.0 * unit;
                let mut root = Eigenvalue {
                    re: -1.0 / t,
                    im: 0.0,
                };
                let mut clear = true;
                for step in 0..=STEPS {
                    let k = last * step as f64 / STEPS as f64;
                    let mut roots = all(k);
                    roots.sort_by(|a, b| far(*a, root).total_cmp(&far(*b, root)));
                    // The nearest one must be far nearer than the next.
                    clear &= far(roots[0], root) <= 0.2 * far(roots[1], root);
                    root = roots[0];
                    if !clear {
                        met += 1;
                        break;
                    }
                    if step % (STEPS / 4) == 0 {
                        let washed = WashedLoop::new(&system, at, k, t);
                        let own = washed.filter_root().unwrap().unwrap();
                        assert_eq!(own, root, "{name} {at:?} T {t} k {k}");
                        seen += 1;
                    }
                }
            }
        }
    }
    println!("{seen} gains, {met} loops where the filter meets a mode");
    assert!(seen > 300 && met > 5, "{seen} {met}");
}

/// plane with a slow filter in a strong yaw damper: the spiral, which holds
/// most of the filter's state then, stays the spiral, and turns stable nowhere,
/// as it does with the plain damper: the filter lets a steady turn through.
#[test]
fn a_spiral_beside_a_slow_filter_stays_the_spiral() {
    let (_, system, inp) = samples().swap_remove(0);
    let (at, unit) = dampers(&system)[2];
    assert_eq!(at.0, 6);
    let gains: Vec<f64> = (0..=30).map(|n| 0.1 * f64::from(n) * unit).collect();
    let rows = washed_gain_locus(&system, &inp, at, 10.0, &gains).unwrap();
    let mut before = f64::INFINITY;
    for row in &rows {
        let spiral = called(row, ModeName::Spiral);
        let slowest = spiral
            .iter()
            .map(|e| e.re)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(slowest > 0.0 && slowest < before, "{row:?}");
        before = slowest;
    }
    let plain = |k: f64| {
        let a = volar_dyn::response::closed_loop(&system.a, &system.b, at, k);
        Ok((a, inp.clone()))
    };
    let turns = locus_crossings(&gains, plain).unwrap();
    assert_eq!(turns.len(), 1, "{turns:?}");
    assert_eq!(turns[0].name, Some(ModeName::Spiral));
    let washed = |k: f64| Ok((WashedLoop::new(&system, at, k, 10.0), inp.clone()));
    assert_eq!(locus_crossings(&gains, washed).unwrap(), []);
}
