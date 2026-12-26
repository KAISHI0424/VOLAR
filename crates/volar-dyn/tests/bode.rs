//! T878: Bode tables: magnitudes from `frequency_response`, phases
//! unwrapped without jumps and equal to the wrapped phase modulo 360, a
//! first-order lag's -45 degrees and -3 dB at its corner, and every
//! state-control pair of the sample systems.

// Index loops kept: state and control index several tables at once.
#![allow(clippy::needless_range_loop)]

mod common;

use common::inputs_of;
use volar_dyn::eigen::least_damped;
use volar_dyn::eigenvalues;
use volar_dyn::response::{
    LoopMargins, bode, bode_summary, closed_loop, closed_loop_mode, frequency_response,
    gust_inputs, log_frequencies, loop_margins,
};
use volar_dyn::sysmat::{NSYS, sysmat};
use volar_testdata::{SYS_CASES, sys_dump};

#[test]
fn first_order_lag_corner() {
    let k = 2.5;
    let mut a = [[0.0; NSYS]; NSYS];
    for (i, row) in a.iter_mut().enumerate() {
        row[i] = -k;
    }
    let b: Vec<Vec<f64>> = (0..NSYS).map(|_| vec![k]).collect();
    let p = bode(&a, &b, 0, 0, &[k / 100.0, k, 100.0 * k]);
    assert!((p[1].phase_deg + 45.0).abs() <= 1e-12, "{}", p[1].phase_deg);
    assert!(
        (p[1].magnitude_db + 10.0 * 2f64.log10()).abs() <= 1e-12,
        "{}",
        p[1].magnitude_db
    );
    assert!(p[0].magnitude_db.abs() < 1e-3 && p[0].phase_deg > -1.0);
    assert!((p[2].magnitude_db + 40.0).abs() < 1e-3 && p[2].phase_deg < -89.0);
}

#[test]
fn log_spacing() {
    let w = log_frequencies(0.01, 100.0, 9);
    assert_eq!(w.len(), 9);
    assert_eq!((w[0], w[8]), (0.01, 100.0));
    for (k, v) in w.iter().enumerate() {
        let want = 10f64.powf(-2.0 + 0.5 * k as f64);
        assert!((v - want).abs() <= 1e-14 * want, "{k}: {v}");
    }
    assert_eq!(log_frequencies(3.0, 5.0, 1), vec![3.0]);
    assert!(log_frequencies(3.0, 5.0, 0).is_empty());
}

#[test]
fn every_sample_pair_is_unwrapped() {
    let freqs = log_frequencies(1e-3, 1e3, 25);
    let mut pairs = 0;
    for name in SYS_CASES {
        for s in sys_dump(name).unwrap() {
            let ss = sysmat(&inputs_of(&s.state)).unwrap();
            let nc = ss.b[0].len();
            let responses: Vec<_> = freqs
                .iter()
                .map(|&w| frequency_response(&ss.a, &ss.b, w))
                .collect();
            for state in 0..8 {
                for control in 0..nc {
                    let p = bode(&ss.a, &ss.b, state, control, &freqs);
                    let g0 = responses[0][state][control];
                    if g0.re == 0.0 && g0.im == 0.0 {
                        continue; // no path from this control to this state
                    }
                    for (k, q) in p.iter().enumerate() {
                        let g = responses[k][state][control];
                        let db = 20.0 * g.re.hypot(g.im).log10();
                        assert!((q.magnitude_db - db).abs() <= 1e-12 * db.abs().max(1.0));
                        let wrapped = g.im.atan2(g.re).to_degrees();
                        let turns = (q.phase_deg - wrapped) / 360.0;
                        assert!(
                            (turns - turns.round()).abs() <= 1e-12,
                            "{name}: {} vs {wrapped}",
                            q.phase_deg
                        );
                        if k > 0 {
                            assert!(
                                (q.phase_deg - p[k - 1].phase_deg).abs() <= 180.0,
                                "{name}: jump at {}",
                                q.w
                            );
                        }
                    }
                    assert!(p[0].phase_deg > -180.0 && p[0].phase_deg <= 180.0);
                    pairs += 1;
                }
            }
        }
    }
    // The eight dynamic states of every control of the 39 systems.
    assert_eq!(pairs, 912);
}

/// T3075: a lag's bandwidth is its corner, its largest gain the slowest
/// frequency's; a gain that has not fallen by 3 dB has no bandwidth, a state
/// that does not move no peak either.
#[test]
fn a_lags_summary() {
    let mut a = [[0.0; NSYS]; NSYS];
    let corner = |i: usize| [2.5, 0.03, 40.0, 1.0][i % 4] * (1.0 + i as f64 / 7.0);
    for (i, row) in a.iter_mut().enumerate() {
        row[i] = -corner(i);
    }
    let b: Vec<Vec<f64>> = (0..NSYS)
        .map(|i| vec![9.0, if i == 5 { 0.0 } else { 3.0 * corner(i) }])
        .collect();
    // From 1e-7 rad/s the slowest gain is the steady one to 1e-11.
    for freqs in [
        log_frequencies(1e-7, 1e4, 30),
        vec![1e4, 1e-7],
        vec![1e-7, 1.0, 1e4, 1.0, 1e-7],
    ] {
        for (i, s) in bode_summary(&a, &b, 1, &freqs).iter().enumerate() {
            if i == 5 {
                assert_eq!((s.slowest_gain, s.peak_gain), (0.0, 0.0));
                assert_eq!((s.peak_frequency, s.bandwidth), (None, None));
                continue;
            }
            assert!((s.slowest_gain - 3.0).abs() <= 1e-10, "{i}: {s:?}");
            assert_eq!(s.peak_gain, s.slowest_gain);
            assert_eq!(s.peak_frequency, Some(1e-7));
            let w = s.bandwidth.unwrap();
            assert!((w / corner(i) - 1.0).abs() <= 1e-9, "{i}: {w}");
            let deg = s.to_degrees();
            assert_eq!(deg.slowest_gain, s.slowest_gain.to_degrees());
            assert_eq!(deg.peak_gain, s.peak_gain.to_degrees());
            assert_eq!(
                (deg.peak_frequency, deg.bandwidth),
                (s.peak_frequency, s.bandwidth)
            );
        }
    }
    // Up to just below and just above the corner.
    for (to, falls) in [(0.999, false), (1.001, true)] {
        let s = bode_summary(&a, &b, 1, &[1e-7, to * corner(0)]);
        assert_eq!(s[0].bandwidth.is_some(), falls);
    }
    let one = bode_summary(&a, &b, 1, &[corner(0)])[0];
    assert_eq!((one.peak_frequency, one.bandwidth), (Some(corner(0)), None));
}

/// T3075: a pair of damping ratio `zeta` has its largest gain
/// `1 / (2 zeta sqrt(1 - zeta^2))` at `wn sqrt(1 - 2 zeta^2)` and falls 3 dB
/// at the known corner, from two frequencies alone, however narrow the peak.
#[test]
fn a_pairs_summary() {
    for zeta in [1e-4f64, 0.004, 0.05, 0.3, 0.6] {
        for wn in [0.02f64, 3.0, 70.0] {
            let mut a = [[0.0; NSYS]; NSYS];
            for (i, row) in a.iter_mut().enumerate() {
                row[i] = -1.0;
            }
            // x' = v; v' = wn^2 (u - x) - 2 zeta wn v.
            a[0] = [0.0; NSYS];
            a[0][1] = 1.0;
            a[1] = [0.0; NSYS];
            (a[1][0], a[1][1]) = (-wn * wn, -2.0 * zeta * wn);
            let mut b = vec![vec![0.0]; NSYS];
            b[1][0] = wn * wn;
            let s = bode_summary(&a, &b, 0, &[1e-6 * wn, 1e3 * wn])[0];
            let want = 1.0 / (2.0 * zeta * (1.0 - zeta * zeta).sqrt());
            assert!(
                (s.peak_gain / want - 1.0).abs() <= 1e-10,
                "{zeta} {wn}: {s:?}"
            );
            let at = wn * (1.0 - 2.0 * zeta * zeta).sqrt();
            let peak = s.peak_frequency.unwrap();
            assert!((peak / at - 1.0).abs() <= 1e-10, "{zeta} {wn}: {peak} {at}");
            let c = 1.0 - 2.0 * zeta * zeta;
            let corner = wn * (c + (c * c + 1.0).sqrt()).sqrt();
            let w = s.bandwidth.unwrap();
            assert!(
                (w / corner - 1.0).abs() <= 1e-10,
                "{zeta} {wn}: {w} {corner}"
            );
        }
    }
}

/// T3075: on every sample system and control, no gain of a list of 2,000
/// frequencies is above the peak, the peak is above the list's largest by
/// less than 1 % of it (a lightly damped mode's between two of the list), the gain at the peak's
/// frequency is the peak, the gain at the bandwidth is 3 dB down and every
/// frequency of the list before it is above that.
#[test]
fn every_sample_pairs_summary() {
    let freqs = log_frequencies(1e-2, 1e2, 2000);
    let few = log_frequencies(1e-2, 1e2, 41);
    let (mut inside, mut falls, mut still) = (0, 0, 0);
    for name in SYS_CASES {
        let s = &sys_dump(name).unwrap()[0];
        let ss = sysmat(&inputs_of(&s.state)).unwrap();
        for control in 0..ss.b[0].len() {
            let got = bode_summary(&ss.a, &ss.b, control, &few);
            // The longitudinal states and the lateral ones, of which a
            // symmetric airplane's control moves one kind alone (T3080).
            let kind = |of: [usize; 4]| of.map(|s| got[s].peak_frequency.is_some());
            for of in [kind([0, 1, 2, 3]), kind([4, 5, 6, 7])] {
                assert!(
                    of == [true; 4] || of == [false; 4],
                    "{name} {control}: {of:?}"
                );
            }
            for state in 0..8 {
                let (sum, table) = (got[state], bode(&ss.a, &ss.b, state, control, &freqs));
                let what = format!("{name} {state} {control}: {sum:?}");
                assert_eq!(sum.slowest_gain, table[0].gain, "{what}");
                let most = table.iter().map(|p| p.gain).fold(0.0, f64::max);
                if most == 0.0 {
                    assert_eq!((sum.peak_gain, sum.peak_frequency), (0.0, None), "{what}");
                    continue;
                }
                if sum.peak_frequency.is_none() {
                    // Only rounding moves it.
                    let gusts = gust_inputs(&ss.a);
                    let gust = |c| bode_summary(&ss.a, &gusts, c, &few)[state].peak_gain;
                    let largest = gust(0).max(gust(1)).max(gust(2));
                    assert!(sum.peak_gain <= 1e-8 * largest, "{what} {largest}");
                    assert_eq!(sum.bandwidth, None, "{what}");
                    still += 1;
                    continue;
                }
                assert!(sum.peak_gain >= most * (1.0 - 1e-12), "{what} {most}");
                assert!(sum.peak_gain <= most * (1.0 + 1e-2), "{what} {most}");
                let w = sum.peak_frequency.unwrap();
                let at = |w: f64| bode(&ss.a, &ss.b, state, control, &[w])[0].gain;
                assert!((at(w) / sum.peak_gain - 1.0).abs() <= 1e-12, "{what}");
                if w > 1e-2 && w < 1e2 {
                    inside += 1;
                    assert!(at(w * 0.9999) < sum.peak_gain, "{what}");
                    assert!(at(w * 1.0001) < sum.peak_gain, "{what}");
                }
                let down = sum.slowest_gain * std::f64::consts::FRAC_1_SQRT_2;
                let first = table.iter().find(|p| p.gain <= down);
                assert_eq!(first.is_some(), sum.bandwidth.is_some(), "{what}");
                if let Some(w) = sum.bandwidth {
                    falls += 1;
                    assert!((at(w) / down - 1.0).abs() <= 1e-9, "{what}");
                    let first = first.unwrap().w;
                    assert!(w <= first && w > first / 1.0047, "{what} {first}");
                }
            }
        }
    }
    assert!(inside >= 75 && falls >= 100, "{inside} {falls}");
    assert!(still >= 80, "{still}");
}

/// `n` equal lags `c / (s + c)` in a row from input 0 to state `n - 1`, every
/// other state a lag of its own that no input moves.
fn lags(n: usize, c: f64) -> ([[f64; NSYS]; NSYS], Vec<Vec<f64>>) {
    let mut a = [[0.0; NSYS]; NSYS];
    for (i, row) in a.iter_mut().enumerate() {
        row[i] = -c;
        if i > 0 && i < n {
            row[i - 1] = c;
        }
    }
    let mut b = vec![vec![0.0]; NSYS];
    b[0][0] = c;
    (a, b)
}

/// T3081: three equal lags in a row pass -180 degrees at `sqrt(3) c` with an
/// eighth of the gain, and the gain passes one where `(1 + (w/c)^2)^1.5` is
/// it; two never pass it, and a loop whose gain stays below one has no phase
/// margin.
#[test]
fn margins_of_three_lags() {
    for c in [0.04, 1.0, 25.0] {
        let (a, b) = lags(3, c);
        for freqs in [
            vec![1e-4 * c, 1e3 * c],
            log_frequencies(1e-4 * c, 1e3 * c, 60),
        ] {
            for k in [0.3, 1.5, 6.0, 40.0f64] {
                let m = loop_margins(&a, &b, (2, 0), k, &freqs);
                let what = format!("{c} {k}: {m:?}");
                assert_eq!(m.gain.len(), 1, "{what}");
                assert!((m.gain[0].factor * k / 8.0 - 1.0).abs() <= 1e-9, "{what}");
                assert!(
                    (m.gain[0].w / (3f64.sqrt() * c) - 1.0).abs() <= 1e-9,
                    "{what}"
                );
                if k < 1.0 {
                    assert!(m.phase.is_empty(), "{what}");
                    continue;
                }
                assert_eq!(m.phase.len(), 1, "{what}");
                let w = (k.powf(2.0 / 3.0) - 1.0).sqrt();
                let degrees = 180.0 - 3.0 * w.atan().to_degrees();
                assert!((m.phase[0].w / (w * c) - 1.0).abs() <= 1e-9, "{what}");
                assert!(
                    (m.phase[0].degrees - degrees).abs() <= 1e-9 * 180.0,
                    "{what}"
                );
                // The two margins agree on which side the loop is.
                assert_eq!(m.phase[0].degrees > 0.0, m.gain[0].factor > 1.0, "{what}");
            }
            // Fed back the other way round the loop starts at -180 degrees
            // and never passes it again: at rest, where nothing is listed.
            let m = loop_margins(&a, &b, (2, 0), -40.0, &freqs);
            assert!(m.gain.is_empty(), "{m:?}");
            let w = (40f64.powf(2.0 / 3.0) - 1.0).sqrt();
            let degrees = 360.0 - 3.0 * w.atan().to_degrees();
            assert_eq!(m.phase.len(), 1);
            assert!((m.phase[0].degrees - degrees).abs() <= 1e-7, "{m:?}");
        }
        let (a, b) = lags(2, c);
        let m = loop_margins(&a, &b, (1, 0), 9.0, &[1e-4 * c, 1e3 * c]);
        assert_eq!((m.gain.len(), m.phase.len()), (0, 1), "{m:?}");
        // Neither a state that no input moves nor no gain at all.
        let none = LoopMargins::default();
        assert_eq!(
            loop_margins(&a, &b, (7, 0), 9.0, &[1e-4 * c, 1e3 * c]),
            none
        );
        assert_eq!(
            loop_margins(&a, &b, (1, 0), 0.0, &[1e-4 * c, 1e3 * c]),
            none
        );
    }
}

/// T3081: a narrow peak of a pair is not stepped over: from two frequencies
/// alone its gain passes one on both sides of the peak.
#[test]
fn a_pairs_peak_passes_one_twice() {
    for zeta in [1e-3f64, 0.02, 0.2] {
        let mut a = [[0.0; NSYS]; NSYS];
        for (i, row) in a.iter_mut().enumerate() {
            row[i] = -1.0;
        }
        a[0] = [0.0; NSYS];
        a[0][1] = 1.0;
        a[1] = [0.0; NSYS];
        (a[1][0], a[1][1]) = (-9.0, -6.0 * zeta);
        let mut b = vec![vec![0.0]; NSYS];
        b[1][0] = 9.0;
        // Of the pair's largest gain over its steady one, half way up.
        let peak = 1.0 / (2.0 * zeta * (1.0 - zeta * zeta).sqrt());
        let k = 2.0 / (1.0 + peak);
        let m = loop_margins(&a, &b, (0, 0), k, &[1e-3, 1e3]);
        assert_eq!(m.phase.len(), 2, "{m:?}");
        // (1 - x)^2 + 4 zeta^2 x = k^2 for x = (w / wn)^2.
        let c = 1.0 - 2.0 * zeta * zeta;
        let root = (c * c - 1.0 + k * k).sqrt();
        for (got, x) in m.phase.iter().zip([c - root, c + root]) {
            assert!((got.w / (3.0 * x.sqrt()) - 1.0).abs() <= 1e-9, "{m:?}");
            let phase = -(2.0 * zeta * x.sqrt()).atan2(1.0 - x).to_degrees();
            assert!((got.degrees - (180.0 + phase)).abs() <= 1e-6, "{m:?}");
        }
    }
}

/// T3170: a mode that the loop leaves alone does not count, even where it is
/// the least damped of all, and a mode of the loop does, however little it
/// moves; of no values there is no least damped one.
#[test]
fn a_mode_outside_the_loop() {
    // State 0 decays and is fed back; state 1 grows and hears nothing of it.
    let mut a = [[0.0; NSYS]; NSYS];
    (a[0][0], a[1][1]) = (-1.0, 0.5);
    let mut b = vec![vec![0.0]; NSYS];
    b[0][0] = 2.0;
    let units = (1.0, 1.0, 1.0);
    let mode = |a: &[[f64; NSYS]; NSYS], b: &[Vec<f64>], k| {
        closed_loop_mode(a, b, (0, 0), k, units).unwrap()
    };
    for (k, re) in [(0.0, -1.0), (3.0, -7.0), (-2.0, 3.0)] {
        let e = mode(&a, &b, k).unwrap();
        assert!(
            (e.re - re).abs() <= 1e-14 * re.abs() && e.im == 0.0,
            "{k} {e:?}"
        );
    }
    // Coupled both ways, by little: the growing mode is in the loop.
    (a[0][1], a[1][0]) = (1e-3, 1e-3);
    assert!((mode(&a, &b, 3.0).unwrap().re - 0.5).abs() < 1e-5);
    // A control that moves nothing has no loop.
    b[0][0] = 0.0;
    assert_eq!(mode(&a, &b, 3.0), None);
    assert_eq!(least_damped(&[]), None);
}

/// T3081: on every sample's system, each control and each of the first eight
/// states: at a gain margin the closed loop `A - k b e^T` has a pair of
/// eigenvalues on the imaginary axis at that frequency; a phase margin's gain
/// is one and its angle the Bode table's; margins of twice the gain are half
/// the factors at the same frequencies. T3170: where that pair is the least
/// damped mode, the closed loop is stable on one side of the gain and not on
/// the other.
#[test]
fn margins_of_every_sample() {
    let freqs = log_frequencies(1e-2, 1e2, 41);
    let (mut gains, mut phases, mut turned) = (0, 0, 0);
    for name in SYS_CASES {
        let s = &sys_dump(name).unwrap()[0];
        let ss = sysmat(&inputs_of(&s.state)).unwrap();
        let size = ss.a.iter().flatten().fold(0.0f64, |m, x| m.max(x.abs()));
        for control in 0..ss.b[0].len() {
            let peaks = bode_summary(&ss.a, &ss.b, control, &freqs);
            for state in 0..8 {
                for sign in [1.0, -1.0] {
                    let what = format!("{name} {state} {control} {sign}");
                    let k = 2.0 * sign / peaks[state].peak_gain;
                    let m = loop_margins(&ss.a, &ss.b, (state, control), k, &freqs);
                    if peaks[state].peak_frequency.is_none() {
                        assert_eq!(m, LoopMargins::default(), "{what}");
                        continue;
                    }
                    let twice = loop_margins(&ss.a, &ss.b, (state, control), 2.0 * k, &freqs);
                    assert_eq!(m.gain.len(), twice.gain.len(), "{what}");
                    for (g, t) in m.gain.iter().zip(&twice.gain) {
                        assert_eq!((g.w, g.factor), (t.w, 2.0 * t.factor), "{what}");
                        let side = |f: f64| {
                            let k = f * g.factor * k;
                            let closed = closed_loop(&ss.a, &ss.b, (state, control), k);
                            for (i, (row, open)) in closed.iter().zip(&ss.a).enumerate() {
                                for j in 0..row.len() {
                                    let fed = if j == state {
                                        k * ss.b[i][control]
                                    } else {
                                        0.0
                                    };
                                    assert_eq!(row[j], open[j] - fed, "{what} {i} {j}");
                                }
                            }
                            closed
                        };
                        let closed = side(1.0);
                        let loop_mode = |f: f64| {
                            let k = f * g.factor * k;
                            let at = (state, control);
                            let e = closed_loop_mode(&ss.a, &ss.b, at, k, (1.0, 1.0, 1.0));
                            let e = e.unwrap().unwrap();
                            let all = eigenvalues(&side(f), 1.0, 1.0, 1.0).unwrap();
                            assert!(all.iter().any(|o| {
                                let apart = (o.re - e.re).hypot(o.im.abs() - e.im);
                                apart <= 1e-6 * size.min(1.0)
                            }));
                            assert!(least_damped(&all).unwrap().re >= e.re - 1e-6);
                            e
                        };
                        if (loop_mode(1.0).im - g.w).abs() <= 1e-6 * g.w {
                            let (inside, outside) = (loop_mode(0.999), loop_mode(1.001));
                            assert!(
                                inside.re * outside.re < 0.0,
                                "{what}: {g:?} {inside:?} {outside:?}"
                            );
                            turned += 1;
                        }
                        let big = closed.iter().flatten().fold(size, |m, x| m.max(x.abs()));
                        let near = eigenvalues(&closed, 0.0, 1.0, 1.0).unwrap();
                        let near = near.iter().map(|e| e.re.hypot(e.im - g.w));
                        let near = near.fold(f64::INFINITY, f64::min);
                        assert!(
                            near <= 1e-6 * big.min(g.w.max(1.0)),
                            "{what}: {g:?} {near:e}"
                        );
                        gains += 1;
                    }
                    for p in &m.phase {
                        let at = bode(&ss.a, &ss.b, state, control, &[p.w])[0];
                        assert!((k.abs() * at.gain - 1.0).abs() <= 1e-10, "{what}: {p:?}");
                        let turn = if sign < 0.0 { 180.0 } else { 0.0 };
                        let apart = p.degrees - (at.phase_deg + turn + 180.0);
                        let apart = apart - 360.0 * (apart / 360.0).round();
                        assert!(apart.abs() <= 1e-9, "{what}: {p:?} {at:?}");
                        assert!(p.degrees > -180.0 && p.degrees <= 180.0);
                        phases += 1;
                    }
                    let order = |w: Vec<f64>| assert!(w.windows(2).all(|w| w[0] < w[1]));
                    order(m.gain.iter().map(|g| g.w).collect());
                    order(m.phase.iter().map(|p| p.w).collect());
                }
            }
        }
    }
    assert!(
        gains > 50 && phases > 100 && turned > 20,
        "{gains} {phases} {turned}"
    );
}
