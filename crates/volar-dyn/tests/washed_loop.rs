//! T3341: a damper with a washout filter `T s / (T s + 1)`. On every sample,
//! control and state the eigenvalues of `washed_loop` solve
//! `det(sI - A - B K(s) C) = 0`, the airplane's own twelve states with the
//! filter as a function of `s`; none is missing; an endless time constant is
//! the plain loop, a vanishing one the airplane without a loop.

mod common;

use common::inputs_of;
use faer::linalg::solvers::Solve;
use faer::{Mat, c64};
use volar_dyn::eigen::{Eigenvalue, eigenvalues};
use volar_dyn::response::{
    NWASHED, bode_summary, closed_loop, closed_loop_mode, frequency_response, log_frequencies,
    loop_margins, washed_loop, washed_loop_margins, washed_loop_mode,
};
use volar_dyn::sysmat::{NSYS, StateSpace, sysmat};
use volar_testdata::{SYS_CASES, sys_dump};

/// The time constants looked at, from much faster to much slower than the
/// samples' modes, in s.
const TIMES: [f64; 5] = [0.01, 0.3, 1.0, 4.0, 200.0];

/// Every eigenvalue, without AVL's limit on their size.
fn every<const N: usize>(a: &[[f64; N]; N]) -> Vec<Eigenvalue> {
    eigenvalues(a, 0.0, 1.0, 1.0).unwrap()
}

/// The step that Newton's method takes from `s` on the determinant of
/// `M(s) = sI - A + k H(s) b e^T`, `1 / tr(M^-1 dM/ds)`: how far the nearest
/// zero of the determinant is.
fn newton_step(system: &StateSpace, at: (usize, usize), k: f64, t: f64, s: c64) -> f64 {
    let one = c64::new(1.0, 0.0);
    let filter = s * t / (s * t + one);
    let slope = one * t / ((s * t + one) * (s * t + one));
    let build = |diagonal: c64, by: c64, a: f64| {
        Mat::<c64>::from_fn(NSYS, NSYS, |i, j| {
            let own = c64::new(-a * system.a[i][j], 0.0);
            let own = if i == j { own + diagonal } else { own };
            if j == at.0 {
                own + by * (k * system.b[i][at.1])
            } else {
                own
            }
        })
    };
    let m = build(s, filter, 1.0).partial_piv_lu();
    let x = m.solve(&build(one, slope, 0.0));
    let trace = (0..NSYS).fold(c64::new(0.0, 0.0), |sum, i| sum + x[(i, i)]);
    1.0 / trace.re.hypot(trace.im)
}

/// The largest distance from one of `of` to the nearest of `to`, relative to
/// its size, or to 1 1/s when that is larger.
fn furthest(of: &[Eigenvalue], to: &[Eigenvalue]) -> f64 {
    let far = of.iter().map(|e| {
        let near = to.iter().map(|o| (e.re - o.re).hypot(e.im - o.im));
        near.fold(f64::INFINITY, f64::min) / e.re.hypot(e.im).max(1.0)
    });
    far.fold(0.0, f64::max)
}

/// Runs `look` on every sample's first case, control and one of the first
/// eight states with a gain of each sign that is neither tiny nor huge for it.
fn each_loop(mut look: impl FnMut(&str, &StateSpace, (usize, usize), f64)) {
    for name in SYS_CASES {
        let system = sysmat(&inputs_of(&sys_dump(name).unwrap()[0].state)).unwrap();
        for control in 0..system.b[0].len() {
            for state in 0..8 {
                // The gain that moves the state's own damping by 0.5 1/s, or
                // the fastest other state's rate where it has none.
                let own = system.b[state][control].abs();
                let most = system.b[..8]
                    .iter()
                    .fold(0.0, |m: f64, b| m.max(b[control].abs()));
                let size = if own > 1e-3 * most { own } else { most };
                if size == 0.0 {
                    continue;
                }
                for k in [0.5 / size, -0.5 / size] {
                    look(name, &system, (state, control), k);
                }
            }
        }
    }
}

#[test]
fn the_eigenvalues_are_the_zeros_of_the_determinant() {
    let (mut seen, mut still, mut worst) = (0, 0, 0.0_f64);
    each_loop(|name, system, at, k| {
        let list = log_frequencies(0.01, 100.0, 21);
        let moves = bode_summary(&system.a, &system.b, at.1, &list)[at.0]
            .peak_frequency
            .is_some();
        for t in TIMES {
            let washed = washed_loop(&system.a, &system.b, at, k, t);
            let found = every(&washed);
            assert_eq!(found.len(), NWASHED);
            if !moves {
                // The control does not move the state: there is no loop, and
                // the filter stands beside the airplane.
                let mut apart = every(&system.a);
                apart.push(Eigenvalue {
                    re: -1.0 / t,
                    im: 0.0,
                });
                let far = furthest(&found, &apart).max(furthest(&apart, &found));
                assert!(far <= 1e-9, "{name} {at:?} k {k} T {t}: {far:e}");
                still += 1;
                continue;
            }
            // None is missing: together they are the trace.
            let sum: f64 = found.iter().map(|e| e.re).sum();
            let trace: f64 = (0..NWASHED).map(|i| washed[i][i]).sum();
            let size: f64 = found.iter().map(|e| e.re.abs()).sum();
            assert!((sum - trace).abs() <= 1e-12 * size, "{name} {at:?} {t}");
            for e in found.iter().filter(|e| e.re != 0.0 || e.im != 0.0) {
                let step = newton_step(system, at, k, t, c64::new(e.re, e.im));
                let off = step / e.re.hypot(e.im);
                worst = worst.max(off);
                assert!(off <= 1e-9, "{name} {at:?} k {k} T {t}: {e:?} off {off:e}");
                seen += 1;
            }
        }
    });
    println!("{seen} eigenvalues, worst {worst:e}, {still} without a loop");
    assert!(seen > 5_000 && still > 100, "{seen} {still}");
}

/// The slower the filter, the nearer the plain loop, in proportion to `1/T`, or
/// to its square root where the plain loop has a mode at zero, beside which the
/// filter's own then lies; an endless `T` is the plain loop. The faster, the
/// nearer the airplane without a loop, in proportion to `T`.
#[test]
fn the_ends_are_the_plain_loop_and_no_loop() {
    let mut seen = 0;
    each_loop(|name, system, at, k| {
        let washed = |t: f64| every(&washed_loop(&system.a, &system.b, at, k, t));
        let plain = every(&closed_loop(&system.a, &system.b, at, k));
        let endless = washed(f64::INFINITY);
        assert_eq!(endless.len(), plain.len() + 1);
        assert!(furthest(&plain, &endless) <= 1e-12, "{name} {at:?}");
        let open = every(&system.a);
        for (to, from, times, less) in [
            ("plain", &plain, [1e4, 1e6], 9.0),
            ("open", &open, [1e-4, 1e-6], 50.0),
        ] {
            let far = times.map(|t| furthest(from, &washed(t)));
            assert!(far[0] <= 0.1, "{name} {at:?} {k} {to}: {far:?}");
            let bound = far[0] / less + 1e-9;
            assert!(far[1] <= bound, "{name} {at:?} {k} {to}: {far:?}");
        }
        seen += 1;
    });
    assert!(seen > 200, "{seen}");
}

/// What the filter is for: a state that lasts moves no control. The system
/// `x' = f - k y_washed` holds `x` at `f`'s own steady value, where the plain
/// loop holds it back.
#[test]
fn a_lasting_state_goes_through() {
    let mut a = [[0.0; NSYS]; NSYS];
    a[6][6] = -2.0;
    let mut b = vec![vec![0.0]; NSYS];
    b[6][0] = 1.0;
    let washed = washed_loop(&a, &b, (6, 0), 3.0, 1.5);
    // Steady: x = y, and the rate of x is that without the loop.
    let steady = |row: usize| washed[row][6] + washed[row][NSYS];
    assert_eq!(steady(6), -2.0);
    assert_eq!(steady(NSYS), 0.0);
    // By hand: s^2 + (2 + 3 + 1/1.5) s + 2/1.5 = 0.
    let (p, q): (f64, f64) = (5.0 + 1.0 / 1.5, 2.0 / 1.5);
    let root = (p * p / 4.0 - q).sqrt();
    let mut found: Vec<f64> = every(&washed).iter().map(|e| e.re).collect();
    found.retain(|re| *re != 0.0);
    found.sort_by(f64::total_cmp);
    let want = [-p / 2.0 - root, -p / 2.0 + root];
    assert_eq!(found.len(), 2);
    for (f, w) in found.iter().zip(want) {
        assert!((f - w).abs() <= 1e-14 * w.abs(), "{f} {w}");
    }
}

#[test]
fn a_time_constant_must_be_above_zero() {
    let b = vec![vec![1.0]; NSYS];
    for t in [0.0, -1.0, f64::NAN] {
        let of = || washed_loop(&[[0.0; NSYS]; NSYS], &b, (6, 0), 1.0, t);
        assert!(std::panic::catch_unwind(of).is_err(), "{t}");
    }
}

/// T3345: the margins of the loop with the filter. At a phase margin the loop's
/// transfer, that of the plain loop times `T s / (T s + 1)`, has the size one and
/// that phase; at a gain margin it is real, and with the gain times the factor
/// `washed_loop` has a pair on the imaginary axis at the frequency; an endless
/// time constant gives the plain loop's margins bit for bit.
#[test]
fn margins_with_the_filter() {
    let list = log_frequencies(0.01, 100.0, 41);
    let (mut gains, mut phases, mut moved) = (0, 0, 0);
    each_loop(|name, system, at, k| {
        let (a, b) = (&system.a, &system.b);
        let k = 2.0 * k;
        let plain = loop_margins(a, b, at, k, &list);
        let endless = washed_loop_margins(a, b, at, (k, f64::INFINITY), &list);
        assert_eq!(plain, endless, "{name} {at:?}");
        for t in [0.3, 4.0] {
            let what = format!("{name} {at:?} k {k} T {t}");
            let open = |w: f64| {
                let g = frequency_response(a, b, w)[at.0][at.1];
                let (s, one) = (c64::new(0.0, w * t), c64::new(1.0, 0.0));
                c64::new(k * g.re, k * g.im) * s / (s + one)
            };
            let m = washed_loop_margins(a, b, at, (k, t), &list);
            moved += usize::from(m != plain);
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
                let washed = washed_loop(a, b, at, k * g.factor, t);
                let size = washed.iter().flatten();
                let size = size.fold(0.0_f64, |m, x| m.max(x.abs()));
                let near = every(&washed);
                let near = near.iter().map(|e| e.re.hypot(e.im - g.w));
                let near = near.fold(f64::INFINITY, f64::min);
                assert!(
                    near <= 1e-6 * size.min(g.w.max(1.0)),
                    "{what}: {g:?} {near:e}"
                );
                gains += 1;
            }
        }
    });
    println!("{gains} gain margins, {phases} phase margins, {moved} loops that differ");
    assert!(
        gains > 100 && phases > 300 && moved > 300,
        "{gains} {phases} {moved}"
    );
}

/// By hand: a state that is the control's own integral, `1/s`, with the filter
/// has `L = k T / (T s + 1)`, whose gain passes one at `sqrt((k T)^2 - 1) / T`.
#[test]
fn a_margin_by_hand() {
    let mut b = vec![vec![0.0]; NSYS];
    b[6][0] = 1.0;
    let still = [[0.0; NSYS]; NSYS];
    let (k, t) = (3.0_f64, 0.5_f64);
    let m = washed_loop_margins(&still, &b, (6, 0), (k, t), &[0.1, 50.0]);
    assert_eq!((m.gain.len(), m.phase.len()), (0, 1), "{m:?}");
    let w = ((k * t).powi(2) - 1.0).sqrt() / t;
    assert!((m.phase[0].w - w).abs() <= 1e-13 * w, "{m:?} {w}");
    let degrees = 180.0 - (w * t).atan().to_degrees();
    assert!((m.phase[0].degrees - degrees).abs() <= 1e-12, "{m:?}");
}

/// T3345: the least damped mode among those that the loop moves is one of the
/// washed loop's, and no mode that differs from the airplane's own is less
/// damped; the filter's own is one of them. An endless time constant gives the
/// plain loop's.
#[test]
fn the_least_damped_mode_with_the_filter() {
    let units = (1.0, 1.0, 1.0);
    let mut seen = 0;
    each_loop(|name, system, at, k| {
        let (a, b) = (&system.a, &system.b);
        let plain = closed_loop_mode(a, b, at, k, units).unwrap();
        let endless = washed_loop_mode(a, b, at, (k, f64::INFINITY), units).unwrap();
        match (plain, endless) {
            (Some(p), Some(e)) => assert!(furthest(&[p], &[e]) <= 1e-9, "{name} {at:?}"),
            (p, e) => assert_eq!(p, e, "{name} {at:?}"),
        }
        let list = log_frequencies(0.01, 100.0, 21);
        if bode_summary(a, b, at.1, &list)[at.0]
            .peak_frequency
            .is_none()
        {
            return;
        }
        let own = every(a);
        for t in TIMES {
            let washed = eigenvalues(&washed_loop(a, b, at, k, t), 1.0, 1.0, 1.0).unwrap();
            let least = washed_loop_mode(a, b, at, (k, t), units).unwrap().unwrap();
            assert!(furthest(&[least], &washed) <= 1e-12, "{name} {at:?} {t}");
            for e in &washed {
                let same = furthest(&[*e], &own) <= 1e-6;
                assert!(
                    same || e.re <= least.re + 1e-9,
                    "{name} {at:?} {t} {e:?} {least:?}"
                );
            }
            seen += 1;
        }
    });
    assert!(seen > 500, "{seen}");
    // The filter's own: a fast state, a slow filter.
    let mut a = [[0.0; NSYS]; NSYS];
    a[6][6] = -2.0;
    let mut b = vec![vec![0.0]; NSYS];
    b[6][0] = 1.0;
    let e = washed_loop_mode(&a, &b, (6, 0), (1.0, 10.0), units).unwrap();
    // s^2 + 3.1 s + 0.2 = 0.
    let want = -1.55 + (1.55_f64 * 1.55 - 0.2).sqrt();
    let e = e.unwrap();
    assert!((e.re - want).abs() <= 1e-14 && e.im == 0.0, "{e:?} {want}");
}
