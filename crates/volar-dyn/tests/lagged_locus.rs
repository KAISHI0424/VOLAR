//! T3362: the locus over the gain of a damper whose control follows with a
//! servo's lag, with a washout filter or without. Every row holds
//! `lagged_loop`'s eigenvalues bit for bit; the filter's and the servo's own
//! modes are the ones that `-1/T` and `-1/S` turn into as the gain grows,
//! followed here in a great many small steps on every sample; at a gain of
//! zero the airplane's modes have the names they have alone; and a servo that
//! takes no time gives the rows without one.

mod common;

use common::inputs_of;
use volar_dyn::eigen::{Eigenvalue, eigenvalues};
use volar_dyn::hq::{AircraftClass, Category, Level, mode_level, requirement};
use volar_dyn::locus::{
    LocusRow, gain_locus, lagged_gain_locus, locus_crossings, washed_gain_locus,
};
use volar_dyn::names::ModeName;
use volar_dyn::response::{closed_loop, lagged_loop};
use volar_dyn::sysmat::{NSYS, StateSpace, SysInputs, ip, je, sysmat};
use volar_dyn::washout::LaggedLoop;
use volar_testdata::{SYS_CASES, sys_dump};

const ENDLESS: f64 = f64::INFINITY;

/// The filter and the servo: each alone in its range, one the other's equal,
/// and none of the first.
const LAGS: [(f64, f64); 6] = [
    (4.0, 0.1),
    (1.0, 0.4),
    (0.3, 0.02),
    (0.5, 0.5),
    (0.2, 2.0),
    (ENDLESS, 0.1),
];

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

fn real(re: f64) -> Eigenvalue {
    Eigenvalue { re, im: 0.0 }
}

fn bits(v: &[Eigenvalue]) -> Vec<(u64, u64)> {
    let mut k: Vec<_> = v.iter().map(|e| (e.re.to_bits(), e.im.to_bits())).collect();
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

/// Whether `v` is the two halves of one oscillation.
fn is_pair(v: &[Eigenvalue]) -> bool {
    matches!(v, [a, b] if a.re == b.re && a.im == -b.im && a.im != 0.0)
}

#[test]
fn rows_hold_the_lagged_loops_eigenvalues() {
    let (mut rows_seen, mut pairs, mut moved) = (0, 0, 0);
    for (name, system, inp) in samples() {
        for (at, unit) in dampers(&system) {
            for lags in LAGS {
                let gains = [0.0, 0.2, 1.0, 5.0, -0.5].map(|g| g * unit);
                let rows = lagged_gain_locus(&system, &inp, at, lags, &gains).unwrap();
                for (n, (row, k)) in rows.iter().zip(gains).enumerate() {
                    let what = format!("{name} {at:?} {lags:?} {k}");
                    let a = lagged_loop(&system.a, &system.b, at, k, lags);
                    let own = eigenvalues(&a, inp.parval[ip::VEE], inp.bref, inp.unitl).unwrap();
                    assert_eq!(row.value, k);
                    assert_eq!(bits(&found(row)), bits(&own), "{what}");
                    // One each. In an oscillation of the two the servo's is
                    // the half with the negative frequency; in one with a mode
                    // of the airplane that mode's is. But a name stays in the
                    // column that has it in the row before (T3785).
                    let had = |c: usize, name: ModeName| {
                        n > 0 && rows[n - 1].names.get(c).copied().flatten() == Some(name)
                    };
                    let stays = |own: &Eigenvalue, name: ModeName| {
                        let at = |e: Eigenvalue| row.eigenvalues.iter().position(|x| *x == Some(e));
                        let (here, mate) = (
                            at(*own).unwrap(),
                            at(Eigenvalue {
                                re: own.re,
                                im: -own.im,
                            }),
                        );
                        assert_eq!(row.names[here], Some(name));
                        (had(here, name), mate.is_some_and(|c| had(c, name)))
                    };
                    let filter = called(row, ModeName::Filter);
                    let servo = called(row, ModeName::Servo);
                    let all = [filter.clone(), servo.clone()].concat();
                    let both = is_pair(&all);
                    if both && filter[0].im < 0.0 {
                        let kept = [
                            stays(&filter[0], ModeName::Filter).0,
                            stays(&servo[0], ModeName::Servo).0,
                        ];
                        assert!(kept.contains(&true), "{what}");
                        moved += 1;
                    }
                    assert_eq!(filter.len(), usize::from(lags.0.is_finite()), "{what}");
                    assert_eq!(servo.len(), 1, "{what}: {servo:?}");
                    let mut shared = 0;
                    for own in all.iter().filter(|e| !both && e.im != 0.0) {
                        let its = match filter.contains(own) {
                            true => ModeName::Filter,
                            false => ModeName::Servo,
                        };
                        let (kept, left) = stays(own, its);
                        assert!(!left, "{what}: {its:?} left its column");
                        assert!(own.im > 0.0 || kept, "{what}: {own:?}");
                        moved += usize::from(own.im < 0.0);
                        let other = row.eigenvalues.iter().zip(&row.names);
                        let mut other = other.filter(|(e, _)| is_pair(&[*own, e.unwrap_or(*own)]));
                        let name = other.next().unwrap().1.unwrap();
                        assert!(name.is_airplanes(), "{what}: {name:?}");
                        shared += 1;
                    }
                    let mut bare = row.eigenvalues.iter().zip(&row.names);
                    assert!(bare.all(|(e, n)| e.is_some() == n.is_some()), "{what}");
                    rows_seen += 1;
                    pairs += usize::from(both || shared > 0);
                }
            }
        }
    }
    println!("{rows_seen} rows, {pairs} oscillations, {moved} the other way round");
    assert!(moved > 0);
    assert!(rows_seen > 700 && pairs > 20, "{rows_seen} {pairs}");
}

/// By hand: a yaw rate that decays at 100 1/s, a filter of 1 s and a servo of
/// 0.5 s, whose roots solve `(s + 100)(s + 1)(s + 2) + 2 k s = 0`. The slow
/// two are near those of `s^2 + (3 + k / 50) s + 2 = 0`: they meet each other
/// at a gain of about -8.6, are one oscillation of both, and end in two
/// growing roots past about -290, of which the faster is the servo's.
#[test]
fn a_filter_and_a_servo_that_meet() {
    let mut a = [[0.0; NSYS]; NSYS];
    a[6][6] = -100.0;
    let mut b = vec![vec![0.0]; NSYS];
    b[6][0] = 1.0;
    let mut system = samples().swap_remove(0).1;
    (system.a, system.b) = (a, b);
    let roots = |k: f64| {
        let own = LaggedLoop::new(&system, (6, 0), k, (1.0, 0.5)).own_roots();
        let own = own.unwrap();
        (own.filter.unwrap(), own.servo.unwrap())
    };
    assert_eq!(roots(0.0), (real(-1.0), real(-2.0)));
    let solves = |k: f64, e: Eigenvalue| {
        // In complex numbers, by Horner: s^3 + 103 s^2 + (302 + 2 k) s + 200.
        let (mut re, mut im, mut size) = (1.0, 0.0, 1.0);
        for c in [103.0, 302.0 + 2.0 * k, 200.0_f64] {
            (re, im) = (re * e.re - im * e.im + c, re * e.im + im * e.re);
            size = size * e.re.hypot(e.im) + c.abs();
        }
        assert!(re.hypot(im) <= 1e-13 * size, "{k}: {e:?} {re:e} {im:e}");
    };
    for (k, together) in [
        (50.0, false),
        (-5.0, false),
        (-20.0, true),
        (-150.0, true),
        (-250.0, true),
        (-400.0, false),
        (-1000.0, false),
    ] {
        let (filter, servo) = roots(k);
        solves(k, filter);
        solves(k, servo);
        assert_eq!(filter == servo, together, "{k}: {filter:?} {servo:?}");
        assert_eq!(filter.im > 0.0, together, "{k}");
        if !together {
            assert!(servo.re.abs() > filter.re.abs(), "{k}");
            // Neither is the airplane's fast one.
            assert!(servo.re.abs() < 20.0, "{k}: {servo:?}");
        }
    }
}

/// At a gain of zero the two stand beside the airplane: `-1/T` and `-1/S` to
/// the last bit, also when they are the same, and the airplane's modes with
/// their own names and time scales.
#[test]
fn without_a_gain_the_airplane_keeps_its_modes() {
    for (name, system, inp) in samples() {
        for (at, _) in dampers(&system) {
            for (t, servo) in LAGS {
                let lagged = lagged_gain_locus(&system, &inp, at, (t, servo), &[0.0]).unwrap();
                let mut rest = lagged[0].clone();
                let filter = match t.is_finite() {
                    true => vec![real(-1.0 / t)],
                    false => vec![],
                };
                assert_eq!(called(&rest, ModeName::Filter), filter, "{name} {t}");
                assert_eq!(called(&rest, ModeName::Servo), [real(-1.0 / servo)]);
                for (whose, time) in [(ModeName::Filter, t), (ModeName::Servo, servo)] {
                    let Some(i) = rest.names.iter().position(|n| *n == Some(whose)) else {
                        assert!(!time.is_finite());
                        continue;
                    };
                    rest.eigenvalues.remove(i);
                    rest.names.remove(i);
                    let info = rest.infos.remove(i).unwrap();
                    assert_eq!(info.name, whose);
                    assert_eq!(info.damping_ratio, 1.0);
                    assert_eq!(info.natural_frequency, 1.0 / time);
                    assert!(!whose.is_airplanes());
                    // No requirement is about it.
                    let level = mode_level(&info, Category::A, AircraftClass::III);
                    assert_eq!(level, Level::One);
                    assert!(requirement(whose).starts_with("none: "), "{whose:?}");
                }
                let plain = &gain_locus(&system, &inp, at, &[0.0]).unwrap()[0];
                assert_eq!(rest.eigenvalues, plain.eigenvalues, "{name} {t} {servo}");
                assert_eq!(rest.names, plain.names, "{name} {t} {servo}");
            }
        }
    }
}

/// A servo that takes next to no time: the rows without one, and its own mode
/// far off at `-1/S`.
#[test]
fn a_servo_without_a_lag_is_the_washed_loop() {
    const FAST: f64 = 1e-7;
    for (name, system, inp) in samples() {
        for (at, unit) in dampers(&system) {
            let gains = [0.0, 0.3, 2.0].map(|g| g * unit);
            for t in [4.0, ENDLESS] {
                let lagged = lagged_gain_locus(&system, &inp, at, (t, FAST), &gains).unwrap();
                let without = match t.is_finite() {
                    true => washed_gain_locus(&system, &inp, at, t, &gains).unwrap(),
                    false => gain_locus(&system, &inp, at, &gains).unwrap(),
                };
                for (l, w) in lagged.iter().zip(&without) {
                    let [servo] = called(l, ModeName::Servo)[..] else {
                        panic!("{name}: {l:?}")
                    };
                    assert!((servo.re * FAST + 1.0).abs() < 1e-4, "{name}: {servo:?}");
                    let names = |r: &LocusRow| {
                        let its = r.eigenvalues.iter().zip(&r.names);
                        let its = its.filter(|(_, n)| **n != Some(ModeName::Servo));
                        let mut its: Vec<_> = its.map(|(e, n)| (e.unwrap(), n.unwrap())).collect();
                        its.sort_by(|a, b| {
                            (a.0.re.total_cmp(&b.0.re)).then(a.0.im.total_cmp(&b.0.im))
                        });
                        its
                    };
                    let (l, w) = (names(l), names(w));
                    assert_eq!(l.len(), w.len(), "{name} {at:?} {t}");
                    for (a, b) in l.iter().zip(&w) {
                        assert_eq!(a.1, b.1, "{name} {at:?} {t}: {a:?} {b:?}");
                        let size = b.0.re.hypot(b.0.im).max(1.0);
                        assert!(far(a.0, b.0) <= 1e-4 * size, "{name}: {a:?} {b:?}");
                    }
                }
            }
        }
    }
}

/// The two found from one gain alone are the ones that even small steps from
/// no gain lead to, wherever those never come near a meeting of two modes,
/// where which is which is a rule and no fact.
#[test]
fn the_filter_and_the_servo_are_where_small_steps_lead() {
    const STEPS: usize = 1000;
    let (mut seen, mut met) = (0, 0);
    for (name, system, _) in samples() {
        for (at, unit) in dampers(&system) {
            for lags in LAGS.into_iter().filter(|(t, s)| t != s) {
                let last = 3.0 * unit;
                let mut now = [-1.0 / lags.0, -1.0 / lags.1].map(real);
                let mut clear = true;
                for step in 0..=STEPS {
                    let k = last * step as f64 / STEPS as f64;
                    let a = lagged_loop(&system.a, &system.b, at, k, lags);
                    let mut roots = eigenvalues(&a, 0.0, 1.0, 1.0).unwrap();
                    roots.retain(|e| e.re != 0.0 || e.im != 0.0);
                    for root in now.iter_mut().filter(|r| r.re != 0.0) {
                        roots.sort_by(|a, b| far(*a, *root).total_cmp(&far(*b, *root)));
                        // The nearest one must be far nearer than the next.
                        clear &= far(roots[0], *root) <= 0.2 * far(roots[1], *root);
                        *root = roots[0];
                    }
                    if !clear {
                        met += 1;
                        break;
                    }
                    if step % (STEPS / 4) == 0 {
                        let own = LaggedLoop::new(&system, at, k, lags).own_roots().unwrap();
                        let what = format!("{name} {at:?} {lags:?} k {k}");
                        let filter = lags.0.is_finite().then_some(now[0]);
                        assert_eq!((own.filter, own.servo), (filter, Some(now[1])), "{what}");
                        seen += 1;
                    }
                }
            }
        }
    }
    println!("{seen} gains, {met} loops where one of them meets a mode");
    assert!(seen > 200 && met > 5, "{seen} {met}");
}

/// The states of the longitudinal and of the lateral motion.
const LONGITUDINAL: [usize; 4] = [je::U, je::W, je::Q, je::TH];
const LATERAL: [usize; 4] = [je::V, je::P, je::R, je::PH];

/// T3368: in level flight a pitch damper moves none of the lateral modes and a
/// roll or yaw damper none of the longitudinal ones. The filter's and the
/// servo's modes are then those of the damper's own half of the airplane alone,
/// also past the value of a mode of the other half, whose modes keep their
/// names at every gain.
#[test]
fn a_mode_that_the_loop_does_not_move_keeps_its_name() {
    const STEPS: usize = 16;
    let (mut passed, mut loops) = (0, 0);
    for (name, system, inp) in samples() {
        // Coupled no more than by rounding.
        let level = (LONGITUDINAL.iter())
            .flat_map(|&i| LATERAL.map(|j| [system.a[i][j], system.a[j][i]]))
            .flatten()
            .all(|v| v.abs() < 1e-9);
        for (at, unit) in dampers(&system).into_iter().filter(|_| level) {
            let own_half = if at.0 == je::Q { LONGITUDINAL } else { LATERAL };
            let other = if at.0 == je::Q { LATERAL } else { LONGITUDINAL };
            // The airplane whose other half stands still.
            let mut half = system.clone();
            for i in 0..NSYS {
                for (j, v) in half.a[i].iter_mut().enumerate() {
                    if !own_half.contains(&i) || !own_half.contains(&j) {
                        *v = 0.0;
                    }
                }
                if !own_half.contains(&i) {
                    half.b[i].fill(0.0);
                }
            }
            let mut theirs = Vec::new();
            let there = eigenvalues(&system.a, 0.0, 1.0, 1.0).unwrap();
            let own = eigenvalues(&half.a, 0.0, 1.0, 1.0).unwrap();
            let near = |e: &Eigenvalue, of: &[Eigenvalue]| of.iter().any(|o| far(*e, *o) < 1e-9);
            theirs.extend(there.into_iter().filter(|e| !near(e, &own)));
            assert!(theirs.len() >= other.len() - 1, "{name} {theirs:?}");
            for lags in LAGS {
                for sign in [1.0, -1.0] {
                    loops += 1;
                    let gains: Vec<f64> = (0..=STEPS)
                        .map(|k| sign * 6.0 * unit * k as f64 / STEPS as f64)
                        .collect();
                    let rows = lagged_gain_locus(&system, &inp, at, lags, &gains).unwrap();
                    let mut names: Vec<Option<ModeName>> = vec![None; theirs.len()];
                    for (row, &k) in rows.iter().zip(&gains) {
                        let what = format!("{name} {at:?} {lags:?} gain {k}");
                        let all = LaggedLoop::new(&system, at, k, lags).own_roots().unwrap();
                        let alone = LaggedLoop::new(&half, at, k, lags).own_roots().unwrap();
                        for (a, b) in [(all.filter, alone.filter), (all.servo, alone.servo)] {
                            assert_eq!(a.is_some(), b.is_some(), "{what}");
                            if let (Some(a), Some(b)) = (a, b) {
                                assert!(
                                    far(a, b) <= 1e-7 * a.re.hypot(a.im),
                                    "{what}: {a:?} {b:?}"
                                );
                                // On the far side of a mode that stands still.
                                let from = if Some(a) == all.servo {
                                    -1.0 / lags.1
                                } else {
                                    -1.0 / lags.0
                                };
                                let past = |e: &&Eigenvalue| (e.re - from) * (e.re - a.re) < 0.0;
                                passed +=
                                    theirs.iter().filter(|e| e.im == 0.0).filter(past).count();
                            }
                        }
                        // Away from the own modes each still mode has one name.
                        for (mode, called) in theirs.iter().zip(&mut names) {
                            let mut at: Vec<_> = (row.eigenvalues.iter().zip(&row.names))
                                .filter_map(|(e, n)| Some((far((*e)?, *mode), (*n)?)))
                                .collect();
                            at.sort_by(|a, b| a.0.total_cmp(&b.0));
                            let apart = at.len() > 1 && at[1].0 > 1e-6 && at[0].0 < 1e-9;
                            if apart {
                                assert_eq!(
                                    *called.get_or_insert(at[0].1),
                                    at[0].1,
                                    "{what} {mode:?}"
                                );
                            }
                        }
                    }
                    assert!(names.iter().filter(|n| n.is_some()).count() + 1 >= names.len());
                    assert!(
                        names.iter().flatten().all(|n| n.is_airplanes()),
                        "{names:?}"
                    );
                }
            }
        }
    }
    println!("{loops} loops, {passed} gains past a mode");
    assert!(loops >= 100 && passed >= 40, "{loops} {passed}");
}

/// T3369: an airplane that is not quite symmetric, or turns slowly, has
/// longitudinal and lateral modes that a damper of the other half moves a
/// little. The own roots stay as near to those without that coupling as the
/// coupling is small, on both sides of a mode they pass (b737's pitch damper
/// with a servo of 0.2 s and the roll mode).
#[test]
fn a_mode_that_the_loop_hardly_moves_is_passed_too() {
    const STEPS: usize = 6;
    let half = |i: usize| (LONGITUDINAL.contains(&i), LATERAL.contains(&i));
    let (mut passed, mut worst) = (0, 0.0_f64);
    for (name, system, _) in samples() {
        for (at, unit) in dampers(&system) {
            for coupling in [1e-5, 1e-4] {
                let (mut alone, mut both) = (system.clone(), system.clone());
                for i in 0..NSYS {
                    for j in 0..NSYS {
                        if (half(i).0 && half(j).1) || (half(i).1 && half(j).0) {
                            alone.a[i][j] = 0.0;
                            // Of either sign, so that two may veer or meet.
                            let sign = if (3 * i + 5 * j) % 4 < 2 { 1.0 } else { -1.0 };
                            both.a[i][j] = sign * coupling;
                        }
                    }
                }
                let still = eigenvalues(&alone.a, 0.0, 1.0, 1.0).unwrap();
                for lags in [(4.0, 0.1), (1.0, 0.1), (ENDLESS, 0.2)] {
                    for k in (1..=STEPS).flat_map(|k| [k as f64, -(k as f64)]) {
                        let gain = 6.0 * unit * k / STEPS as f64;
                        let of = |s| LaggedLoop::new(s, at, gain, lags).own_roots().unwrap();
                        let (a, b) = (of(&both), of(&alone));
                        let what = format!("{name} {at:?} {lags:?} gain {gain}, {coupling}");
                        for (a, b, from) in [
                            (a.filter, b.filter, -1.0 / lags.0),
                            (a.servo, b.servo, -1.0 / lags.1),
                        ] {
                            let (Some(a), Some(b)) = (a, b) else {
                                assert_eq!(a, b, "{what}");
                                continue;
                            };
                            let off = far(a, b) / coupling;
                            assert!(off <= 10.0, "{what}: {a:?} {b:?}");
                            worst = worst.max(off);
                            let past = |e: &&Eigenvalue| (e.re - from) * (e.re - b.re) < 0.0;
                            passed += still.iter().filter(|e| e.im == 0.0).filter(past).count();
                        }
                    }
                }
            }
        }
    }
    println!("{passed} gains past a mode, {worst} off");
    assert!(passed >= 40, "{passed}");
}

/// b737's yaw damper with a servo of 0.2 s, whose mode meets the airplane's
/// roll: up to 1.8 times the gain that adds 1 1/s of yaw damping that is still
/// the roll, as fast as it was, and the spiral, now the only lateral real mode,
/// stays the spiral and does not become a slow roll.
#[test]
fn a_roll_that_meets_the_servo_stays_the_roll() {
    let index = SYS_CASES.iter().position(|n| *n == "b737").unwrap();
    let (_, system, inp) = samples().swap_remove(index);
    let (at, unit) = dampers(&system)[2];
    let gains: Vec<f64> = (0..=30).map(|n| 0.06 * f64::from(n) * unit).collect();
    let lags = (ENDLESS, 0.2);
    let rows = lagged_gain_locus(&system, &inp, at, lags, &gains).unwrap();
    let one = |row: &LocusRow, name: ModeName| match called(row, name)[..] {
        [e] => e,
        _ => panic!("{name:?} {row:?}"),
    };
    let alone = one(&rows[0], ModeName::Roll).re;
    let mut met = 0;
    for row in &rows {
        let (roll, spiral) = (one(row, ModeName::Roll), one(row, ModeName::Spiral));
        assert!((roll.re / alone - 1.0).abs() < 0.3, "{roll:?} {alone}");
        assert!(spiral.im == 0.0 && spiral.re > 0.2 * alone, "{spiral:?}");
        met += usize::from(is_pair(&[one(row, ModeName::Servo), roll]));
    }
    println!("met in {met} of {} rows", rows.len());
    assert!(met > 5, "{met}");
}

/// b737's ailerons against a bank angle: without a lag no gain makes that
/// unstable, with a servo's one does, and the sooner the slower the servo is.
/// The crossing is that of the loop with the servo in it.
#[test]
fn a_servo_turns_a_bank_hold_unstable() {
    let index = SYS_CASES.iter().position(|n| *n == "b737").unwrap();
    let (_, system, inp) = samples().swap_remove(index);
    let ((_, aileron), unit) = dampers(&system)[1];
    let at = (je::PH, aileron);
    // The bank angle and the roll rate of SYSMAT have opposite signs.
    let gains: Vec<f64> = (0..=20).map(|n| -5.0 * f64::from(n) * unit).collect();
    let plain = |k: f64| Ok((closed_loop(&system.a, &system.b, at, k), inp.clone()));
    assert_eq!(locus_crossings(&gains, plain).unwrap(), []);
    let mut least = f64::INFINITY;
    for lags in [(ENDLESS, 0.1), (ENDLESS, 0.3), (ENDLESS, 0.5)] {
        let lagged = |k: f64| Ok((LaggedLoop::new(&system, at, k, lags), inp.clone()));
        let turns = locus_crossings(&gains, lagged).unwrap();
        let [turn] = &turns[..] else {
            panic!("{lags:?}: {turns:?}")
        };
        assert_eq!(turn.name, Some(ModeName::DutchRoll));
        assert!(turn.value.abs() < least, "{lags:?}: {turn:?}");
        least = turn.value.abs();
        let a = lagged_loop(&system.a, &system.b, at, turn.value, lags);
        let on = eigenvalues(&a, 0.0, 1.0, 1.0).unwrap();
        let there = Eigenvalue {
            re: 0.0,
            im: turn.frequency,
        };
        let near = on.iter().map(|e| far(*e, there)).fold(ENDLESS, f64::min);
        assert!(near <= 1e-9, "{turn:?}: {near:e}");
    }
}

/// T3785: over a fine sweep the servo's and the filter's name change their
/// column only where that column holds none of their oscillation: where the two
/// halves are the pair that the row before had it in, never.
#[test]
fn a_name_stays_in_its_column_over_a_meeting() {
    let (mut meetings, mut lower) = (0, 0);
    for (name, system, inp) in samples() {
        for (at, unit) in dampers(&system) {
            for lags in LAGS {
                let gains: Vec<f64> = (0..=80).map(|k| f64::from(k) * 0.05 * unit).collect();
                let rows = lagged_gain_locus(&system, &inp, at, lags, &gains).unwrap();
                for w in rows.windows(2) {
                    for own in [ModeName::Filter, ModeName::Servo] {
                        let column = |r: &LocusRow| r.names.iter().position(|n| *n == Some(own));
                        let (Some(was), Some(is)) = (column(&w[0]), column(&w[1])) else {
                            continue;
                        };
                        let value = |r: &LocusRow, c: usize| r.eigenvalues[c].unwrap();
                        let now = value(&w[1], is);
                        if now.im == 0.0 {
                            continue;
                        }
                        let what = format!("{name} {at:?} {lags:?} {} {own:?}", w[1].value);
                        let there = w[1].eigenvalues[was];
                        let half = there.is_some_and(|e| is_pair(&[now, e]));
                        // The other name of a filter and a servo that meet may
                        // stand there with as good a right.
                        let taken = w[1].names[was].is_some_and(|n| !n.is_airplanes());
                        assert!(!half || taken, "{what}: from {was} to {is}");
                        meetings += usize::from(value(&w[0], was).im == 0.0);
                        lower += usize::from(now.im < 0.0);
                    }
                }
            }
        }
    }
    println!("{meetings} meetings, {lower} rows with the lower half");
    assert!(meetings > 20 && lower > 20, "{meetings} {lower}");
}
