//! T3360: a damper whose control follows with a lag, `1 / (S s + 1)`, with a
//! washout filter or without. On every sample, control and state the
//! eigenvalues of `lagged_loop` solve `det(sI - A - B K(s) C) = 0`, the
//! airplane's own twelve states with what is in the loop as a function of `s`,
//! and none is missing; a vanishing lag is the loop without it; one state by
//! hand; and the time response is the airplane's own with its control moved.

mod common;

use common::loops::{each_loop, every, furthest, newton_step, washout};
use faer::c64;
use volar_dyn::eigen::{Eigenvalue, eigenvalues};
use volar_dyn::response::{
    Damper, NLAGGED, bode_summary, closed_loop, frequency_response, gust_inputs, input_response,
    lagged_loop, lagged_loop_margins, lagged_loop_mode, log_frequencies, loop_margins,
    step_response, washed_loop, washed_loop_margins, washed_loop_mode,
};
use volar_dyn::sysmat::{NSYS, je};

/// Servos from much faster to much slower than the samples' modes, in s.
const SERVOS: [f64; 4] = [0.003, 0.05, 0.4, 20.0];

#[test]
fn the_eigenvalues_are_the_zeros_of_the_determinant() {
    let [seen, still] = each_loop(|name, system, at, k| {
        let (mut seen, mut still) = (0, 0);
        for servo in SERVOS {
            for t in [f64::INFINITY, 1.3] {
                let lagged = lagged_loop(&system.a, &system.b, at, k, (t, servo));
                let found = every(&lagged);
                assert_eq!(found.len(), NLAGGED);
                // None is missing: together they are the trace.
                let sum: f64 = found.iter().map(|e| e.re).sum();
                let trace: f64 = (0..NLAGGED).map(|i| lagged[i][i]).sum();
                let size: f64 = found.iter().map(|e| e.re.abs()).sum();
                assert!((sum - trace).abs() <= 1e-12 * size, "{name} {at:?} {servo}");
                // Without a loop the filter and the servo stand beside the
                // airplane, and the determinant has no zero at theirs.
                let mut apart = every(&system.a);
                apart.extend([-1.0 / t, -1.0 / servo].map(|re| Eigenvalue { re, im: 0.0 }));
                if furthest(&found, &apart).max(furthest(&apart, &found)) <= 1e-7 {
                    still += 1;
                    continue;
                }
                for e in found.iter().filter(|e| e.re != 0.0 || e.im != 0.0) {
                    let s = c64::new(e.re, e.im);
                    let one = c64::new(1.0, 0.0);
                    let (h, slope) = match t.is_finite() {
                        true => washout(t, s),
                        false => (one, one * 0.0),
                    };
                    let lag = one / (s * servo + one);
                    let own = (h * lag, slope * lag - h * lag * lag * servo);
                    let off = newton_step(system, at, k, own, s) / e.re.hypot(e.im);
                    let what = format!("{name} {at:?} k {k} T {t} S {servo}");
                    assert!(off <= 1e-8, "{what}: {e:?} off {off:e}");
                    seen += 1;
                }
            }
        }
        [seen, still]
    });
    println!("{seen} eigenvalues, {still} without a loop");
    assert!(seen > 5_000 && still > 100, "{seen} {still}");
}

/// The faster the servo, the nearer the loop without it, in proportion to its
/// time constant.
#[test]
fn a_fast_servo_is_the_loop_without_one() {
    let [seen] = each_loop(|name, system, at, k| {
        for t in [f64::INFINITY, 1.3] {
            let without = every(&washed_loop(&system.a, &system.b, at, k, t));
            let far = [1e-4, 1e-6].map(|servo| {
                let lagged = lagged_loop(&system.a, &system.b, at, k, (t, servo));
                furthest(&without, &every(&lagged))
            });
            assert!(far[0] <= 0.1, "{name} {at:?} {k} {t}: {far:?}");
            let bound = far[0] / 50.0 + 1e-8;
            assert!(far[1] <= bound, "{name} {at:?} {k} {t}: {far:?}");
        }
        [1]
    });
    assert!(seen > 200, "{seen}");
}

/// `x' = -a x + b d`, `S d' = -k x - d`: `s^2 + (a + 1/S) s + (a + b k)/S = 0`,
/// and with a washout filter `(s + a)(s + 1/S)(s + 1/T) + b k s/S = 0`.
#[test]
fn one_state_by_hand() {
    let (a0, b0, k, servo, t) = (0.8, 0.5, 3.0, 0.4, 2.0);
    let mut a = [[0.0; NSYS]; NSYS];
    a[je::R][je::R] = -a0;
    let mut b = vec![vec![0.0]; NSYS];
    b[je::R][0] = b0;
    let at = (je::R, 0);
    let roots = |t: f64| -> Vec<Eigenvalue> {
        let mut found = every(&lagged_loop(&a, &b, at, k, (t, servo)));
        found.retain(|e| e.re != 0.0 || e.im != 0.0);
        found
    };
    let (p, q) = (a0 + 1.0 / servo, (a0 + b0 * k) / servo);
    let turn = (q - p * p / 4.0).sqrt();
    let found = roots(f64::INFINITY);
    assert_eq!(found.len(), 2);
    let want = [turn, -turn].map(|im| Eigenvalue { re: -p / 2.0, im });
    assert!(furthest(&want, &found) <= 1e-14, "{found:?} {want:?}");
    let found = roots(t);
    assert_eq!(found.len(), 3);
    for e in found {
        let s = c64::new(e.re, e.im);
        let part = |v: f64| s + c64::new(v, 0.0);
        let left = part(a0) * part(1.0 / servo) * part(1.0 / t) + s * (b0 * k / servo);
        assert!(left.re.hypot(left.im) <= 1e-13, "{e:?}: {left:?}");
    }

    // What the damper does to the control in the end: all of it without a
    // washout filter, nothing with one.
    let mut d = Damper {
        state: je::R,
        control: 0,
        gain: k,
        washout: None,
        servo: Some(servo),
    };
    let long = [200.0];
    let all = d.response((&a, &b), (&b, &[2.0]), None, &long);
    let rest = b0 * 2.0 / (a0 + b0 * k);
    assert!((all.states[0][je::R] - rest).abs() <= 1e-13, "{all:?}");
    assert!((all.moved[0] + k * rest).abs() <= 1e-12, "{all:?}");
    d.washout = Some(t);
    let all = d.response((&a, &b), (&b, &[2.0]), None, &long);
    assert!((all.states[0][je::R] - b0 * 2.0 / a0).abs() <= 1e-12);
    assert!(all.moved[0].abs() <= 1e-12, "{all:?}");
}

/// The time response in a side gust is the airplane's own to the gust and to
/// its control moved as `moved` says, which lags behind what the damper asks
/// for by the servo's own equation. The movements are sampled and joined by
/// straight lines, which errs as the step squared.
#[test]
fn the_answer_is_the_plain_airplane_with_its_control_moved() {
    let [seen] = each_loop(|name, system, at, k| {
        if ![je::P, je::R].contains(&at.0) || k * system.b[at.0][at.1] < 0.49 {
            return [0];
        }
        let mut seen = 0;
        let gust = gust_inputs(&system.a);
        let air = [0.0, 1.0, 0.0];
        for (t, servo) in [(None, 0.2), (Some(1.3), 0.2), (None, 3.0)] {
            let d = Damper {
                state: at.0,
                control: at.1,
                gain: k,
                washout: t,
                servo: Some(servo),
            };
            let off = |n: usize| -> [f64; 2] {
                #[allow(clippy::cast_precision_loss)]
                let dt = 1.0 / n as f64;
                #[allow(clippy::cast_precision_loss)]
                let times: Vec<f64> = (0..=n).map(|k| k as f64 * dt).collect();
                let got = d.response((&system.a, &system.b), (&gust, &air), None, &times);
                let nc = system.b[0].len();
                let by: Vec<Vec<f64>> = (got.moved.iter())
                    .map(|m| (0..nc).map(|c| if c == at.1 { *m } else { 0.0 }).collect())
                    .collect();
                let alone = step_response(&system.a, &gust, &air, &times);
                let beside = input_response(&system.a, &system.b, &times, &by).unwrap();
                // The servo by the trapezoidal rule, and the filter's slow part.
                let (mut slow, mut moved, mut asked) = (0.0, 0.0, 0.0);
                let (mut worst, mut size, mut lag, mut most) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
                for i in 0..=n {
                    let x = got.states[i][at.0];
                    if let (Some(t), true) = (t, i > 0) {
                        let h = dt / (2.0 * t);
                        slow = (slow * (1.0 - h) + h * (got.states[i - 1][at.0] + x)) / (1.0 + h);
                    }
                    let now = -k * (x - slow);
                    if i > 0 {
                        let h = dt / (2.0 * servo);
                        moved = (moved * (1.0 - h) + h * (asked + now)) / (1.0 + h);
                    }
                    asked = now;
                    worst = worst.max((x - alone[i][at.0] - beside[i][at.0]).abs());
                    size = size.max(x.abs());
                    lag = lag.max((moved - got.moved[i]).abs());
                    most = most.max(got.moved[i].abs());
                }
                [worst / size, lag / most]
            };
            let (coarse, fine) = (off(200), off(400));
            for (coarse, fine) in coarse.into_iter().zip(fine) {
                let what = format!("{name} {d:?}: {coarse:e} {fine:e}");
                assert!(coarse <= 3e-3 && fine <= coarse / 3.5 + 1e-11, "{what}");
            }
            seen += 1;
        }
        [seen]
    });
    println!("{seen} answers");
    assert!(seen > 50, "{seen}");
}

#[test]
fn the_servo_needs_a_time_above_zero() {
    let b = vec![vec![1.0]; NSYS];
    for (t, servo, what) in [
        (1.0, 0.0, "a servo's time constant of 0 s"),
        (1.0, f64::INFINITY, "a servo's time constant of inf s"),
        (1.0, f64::NAN, "a servo's time constant of NaN s"),
        (0.0, 1.0, "a washout filter's time constant of 0 s"),
    ] {
        let of = || lagged_loop(&[[0.0; NSYS]; NSYS], &b, (6, 0), 1.0, (t, servo));
        let said = std::panic::catch_unwind(of).unwrap_err();
        assert_eq!(said.downcast_ref::<String>().unwrap(), what);
    }
    // A gain of zero is the airplane alone, whatever is in the loop.
    let a = closed_loop(&[[0.0; NSYS]; NSYS], &b, (6, 0), 0.5);
    let d = Damper {
        state: 6,
        control: 0,
        gain: 0.0,
        washout: None,
        servo: Some(0.1),
    };
    let got = d.response((&a, &b), (&b, &[1.0]), None, &[1.0]);
    assert_eq!(got.states, step_response(&a, &b, &[1.0], &[1.0]));
    assert_eq!(got.moved, [0.0]);
}

/// T3361: every margin is one of the loop's own transfer over `i w S + 1`: where
/// the gain passes one with that phase, and where a pair of the closed loop's
/// modes neither grows nor decays with that much more gain.
#[test]
fn margins_with_the_servo() {
    let list = log_frequencies(0.01, 100.0, 41);
    let [gains, phases, moved] = each_loop(|name, system, at, k| {
        let (mut gains, mut phases, mut moved) = (0, 0, 0);
        let (a, b) = (&system.a, &system.b);
        let k = 2.0 * k;
        for (t, servo) in [(f64::INFINITY, 0.05), (f64::INFINITY, 0.6), (4.0, 0.2)] {
            let what = format!("{name} {at:?} k {k} T {t} S {servo}");
            let open = |w: f64| {
                let g = frequency_response(a, b, w)[at.0][at.1];
                let (s, one) = (c64::new(0.0, w), c64::new(1.0, 0.0));
                let h = if t.is_finite() { washout(t, s).0 } else { one };
                c64::new(k * g.re, k * g.im) * h / (s * servo + one)
            };
            let without = match t.is_finite() {
                true => washed_loop_margins(a, b, at, (k, t), &list),
                false => loop_margins(a, b, at, k, &list),
            };
            let m = lagged_loop_margins(a, b, at, (k, (t, servo)), &list);
            moved += usize::from(m != without);
            for p in &m.phase {
                let l = open(p.w);
                assert!(
                    (l.re.hypot(l.im) - 1.0).abs() <= 1e-9,
                    "{what}: {p:?} {l:?}"
                );
                let phase = (-l.im).atan2(-l.re).to_degrees();
                let off = (phase - p.degrees).rem_euclid(360.0);
                assert!(off.min(360.0 - off) <= 1e-9, "{what}: {p:?} {phase}");
                phases += 1;
            }
            for g in &m.gain {
                let l = open(g.w);
                assert!((l.re * g.factor + 1.0).abs() <= 1e-9, "{what}: {g:?} {l:?}");
                let lagged = lagged_loop(a, b, at, k * g.factor, (t, servo));
                let size = lagged.iter().flatten();
                let size = size.fold(0.0_f64, |m, x| m.max(x.abs()));
                let near = every(&lagged);
                let near = near.iter().map(|e| e.re.hypot(e.im - g.w));
                let near = near.fold(f64::INFINITY, f64::min);
                let bound = 1e-6 * size.min(g.w.max(1.0));
                assert!(near <= bound, "{what}: {g:?} {near:e}");
                gains += 1;
            }
            // None is missed: along the list the gain passes one as often.
            let passes = (list.windows(2))
                .filter(|w| {
                    let over = [w[0], w[1]].map(open).map(|l| l.re.hypot(l.im) > 1.0);
                    over[0] != over[1]
                })
                .count();
            let still = bode_summary(a, b, at.1, &list)[at.0]
                .peak_frequency
                .is_none();
            assert!(still || m.phase.len() >= passes, "{what}: {passes} {m:?}");
        }
        [gains, phases, moved]
    });
    println!("{gains} gain margins, {phases} phase margins, {moved} loops that differ");
    assert!(
        gains > 100 && phases > 300 && moved > 300,
        "{gains} {phases} {moved}"
    );
}

/// An integrator `x' = u` by hand: `L = k / (i w (1 + i w S))` has a gain of one
/// at `w^2 = (sqrt(1 + 4 k^2 S^2) - 1) / (2 S^2)`, 90 degrees less `atan(w S)`
/// above -180.
#[test]
fn a_margin_by_hand() {
    let mut b = vec![vec![0.0]; NSYS];
    b[6][0] = 1.0;
    let still = [[0.0; NSYS]; NSYS];
    let (k, servo) = (3.0_f64, 0.5_f64);
    let lags = (f64::INFINITY, servo);
    let m = lagged_loop_margins(&still, &b, (6, 0), (k, lags), &[0.1, 50.0]);
    assert_eq!((m.gain.len(), m.phase.len()), (0, 1), "{m:?}");
    let square = ((1.0 + 4.0 * k * k * servo * servo).sqrt() - 1.0) / (2.0 * servo * servo);
    let w = square.sqrt();
    assert!((m.phase[0].w - w).abs() <= 1e-13 * w, "{m:?} {w}");
    let degrees = 90.0 - (w * servo).atan().to_degrees();
    assert!((m.phase[0].degrees - degrees).abs() <= 1e-12, "{m:?}");
}

/// T3361: the least damped mode that the loop moves is one of the lagged
/// loop's, and no mode that differs from the airplane's own is less damped; a
/// fast servo gives that of the loop without it.
#[test]
fn the_least_damped_mode_with_the_servo() {
    let units = (1.0, 1.0, 1.0);
    let [seen] = each_loop(|name, system, at, k| {
        let mut seen = 0;
        let (a, b) = (&system.a, &system.b);
        let list = log_frequencies(0.01, 100.0, 21);
        if bode_summary(a, b, at.1, &list)[at.0]
            .peak_frequency
            .is_none()
        {
            return [0];
        }
        let own = every(a);
        for t in [f64::INFINITY, 1.3] {
            for servo in SERVOS {
                let lagged = lagged_loop(a, b, at, k, (t, servo));
                let lagged = eigenvalues(&lagged, 1.0, 1.0, 1.0).unwrap();
                let least = lagged_loop_mode(a, b, at, (k, (t, servo)), units);
                let least = least.unwrap().unwrap();
                let what = format!("{name} {at:?} {t} {servo}");
                assert!(furthest(&[least], &lagged) <= 1e-12, "{what}");
                for e in &lagged {
                    let same = furthest(&[*e], &own) <= 1e-6;
                    assert!(same || e.re <= least.re + 1e-9, "{what} {e:?} {least:?}");
                }
                seen += 1;
            }
            let fast = lagged_loop_mode(a, b, at, (k, (t, 1e-7)), units)
                .unwrap()
                .unwrap();
            let without = washed_loop_mode(a, b, at, (k, t), units).unwrap().unwrap();
            assert!(furthest(&[fast], &[without]) <= 1e-4, "{name} {at:?} {t}");
        }
        [seen]
    });
    assert!(seen > 500, "{seen}");
}
