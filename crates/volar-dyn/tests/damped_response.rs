//! T3355: the time response with a damper at work (`Damper::response`). On
//! every sample, control and state it is what the airplane without the loop
//! does when its control is moved by hand as the damper would have moved it;
//! a gain of zero is the airplane alone bit for bit; and by hand on one state.

mod common;

use common::inputs_of;
use volar_dyn::eigen::eigenvalues;
use volar_dyn::response::{
    Damper, closed_loop, doublet_response, gust_inputs, gust_response, input_response,
    step_response, washed_loop,
};
use volar_dyn::sysmat::{NSYS, StateSpace, je, sysmat};
use volar_testdata::{SYS_CASES, sys_dump};

/// Every sample's first case.
fn systems() -> impl Iterator<Item = (&'static str, StateSpace)> {
    SYS_CASES.iter().map(|name| {
        let state = &sys_dump(name).unwrap()[0].state;
        (*name, sysmat(&inputs_of(state)).unwrap())
    })
}

/// The largest magnitude of each state over `of`.
fn peaks(of: &[[f64; NSYS]]) -> [f64; NSYS] {
    std::array::from_fn(|i| of.iter().fold(0.0, |m, x| x[i].abs().max(m)))
}

/// The dampers to look at on a sample: every control with each of the four
/// states that a gyro or an air data probe gives, a gain of each sign that
/// shifts the state's own damping by 0.5 1/s.
fn dampers(system: &StateSpace, washout: Option<f64>) -> Vec<Damper> {
    let mut out = Vec::new();
    for control in 0..system.b[0].len() {
        for state in [je::Q, je::P, je::R, je::V] {
            // Not one that moves the state by rounding only.
            let own = system.b[state][control];
            let of = |m: f64, b: &Vec<f64>| m.max(b[control].abs());
            if own.abs() <= 1e-6 * system.b[..8].iter().fold(0.0, of) {
                continue;
            }
            for by in [0.5, -0.5] {
                out.push(Damper {
                    state,
                    control,
                    gain: by / own,
                    washout,
                    servo: None,
                });
            }
        }
    }
    out
}

/// What the damper does to its control at the states `x`, sampled at `times`:
/// minus the gain times the state, less its slow part `y` with a filter,
/// `y' = (x - y) / T` by the trapezoidal rule.
fn moves(d: &Damper, x: &[[f64; NSYS]], dt: f64) -> Vec<f64> {
    let mut slow = 0.0;
    let mut out = Vec::with_capacity(x.len());
    for (k, now) in x.iter().enumerate() {
        if let (Some(t), true) = (d.washout, k > 0) {
            let h = dt / (2.0 * t);
            slow = (slow * (1.0 - h) + h * (x[k - 1][d.state] + now[d.state])) / (1.0 + h);
        }
        out.push(-d.gain * (now[d.state] - slow));
    }
    out
}

/// The damped answer is the plain airplane's own answer to the input and to
/// the control's movement beside it. The movement is sampled and joined by
/// straight lines, which errs as the step squared: a step of half the size
/// leaves a quarter of the difference.
#[test]
fn it_is_the_plain_airplane_with_its_control_moved() {
    let mut seen = 0;
    for (name, system) in systems() {
        let gust = gust_inputs(&system.a);
        for washout in [None, Some(0.7)] {
            for d in dampers(&system, washout) {
                // Gusts from the side and from below, and the control itself.
                let side = f64::from(u8::from(d.state != je::Q));
                let nc = system.b[0].len();
                let own: Vec<f64> = (0..nc)
                    .map(|c| f64::from(u8::from(c == d.control)))
                    .collect();
                for (inputs, u) in [
                    (&gust, vec![0.0, side, 1.0 - side]),
                    (&system.b, own.clone()),
                ] {
                    let off = |n: usize| -> f64 {
                        #[allow(clippy::cast_precision_loss)]
                        let dt = 1.0 / n as f64;
                        #[allow(clippy::cast_precision_loss)]
                        let times: Vec<f64> = (0..=n).map(|k| k as f64 * dt).collect();
                        let plant = (&system.a, &system.b[..]);
                        let answer = d.response(plant, (inputs, &u), None, &times);
                        let damped = answer.states;
                        // T3359: what it says it does to the control is what
                        // its state asks for.
                        let own_moves = moves(&d, &damped, dt);
                        let most = answer.moved.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
                        for (said, own) in answer.moved.iter().zip(&own_moves) {
                            let off = (said - own).abs() / most;
                            let bound = if washout.is_some() {
                                dt * dt * 100.0
                            } else {
                                0.0
                            };
                            assert!(off <= bound, "{name} {d:?}: {said} {own} {off:e}");
                        }
                        let by: Vec<Vec<f64>> = (answer.moved.iter())
                            .map(|m| own.iter().map(|c| c * m).collect())
                            .collect();
                        let alone = step_response(&system.a, inputs, &u, &times);
                        let beside = input_response(&system.a, &system.b, &times, &by).unwrap();
                        let size = peaks(&damped)[d.state];
                        assert!(size > 0.0, "{name} {d:?}");
                        let far = (0..=n).map(|k| {
                            (damped[k][d.state] - alone[k][d.state] - beside[k][d.state]).abs()
                        });
                        far.fold(0.0, f64::max) / size
                    };
                    let (coarse, fine) = (off(400), off(800));
                    assert!(coarse <= 3e-3, "{name} {d:?}: {coarse:e}");
                    let bound = coarse / 3.5 + 1e-11;
                    assert!(fine <= bound, "{name} {d:?}: {coarse:e} {fine:e}");
                    seen += 1;
                }
            }
        }
    }
    println!("{seen} answers");
    assert!(seen > 200, "{seen}");
}

/// The states at `times` are those of the closed system, whose input has no
/// column of the damper's; the filter's own state is left out.
#[test]
fn it_is_the_closed_system() {
    let times = [0.0, 0.3, 2.0, 11.0];
    let mut seen = 0;
    for (_, system) in systems() {
        let plant = (&system.a, &system.b[..]);
        let gust = gust_inputs(&system.a);
        let g = [0.3, -1.0, 2.0];
        for d in dampers(&system, None) {
            let at = (d.state, d.control);
            let closed = closed_loop(&system.a, &system.b, at, d.gain);
            let want = step_response(&closed, &gust, &g, &times);
            let got = d.response(plant, (&gust, &g), None, &times);
            assert_eq!(got.states, want);
            seen += 1;
        }
        for d in dampers(&system, Some(3.0)) {
            let at = (d.state, d.control);
            let washed = washed_loop(&system.a, &system.b, at, d.gain, 3.0);
            let mut inputs = system.b.clone();
            inputs.push(vec![0.0; system.b[0].len()]);
            let mut u = vec![0.0; system.b[0].len()];
            u[d.control] = -1.5;
            let want = doublet_response(&washed, &inputs, &u, 0.4, &times);
            let got = d.response(plant, (&system.b, &u), Some(0.4), &times);
            for (k, want) in want.iter().enumerate() {
                assert_eq!(got.states[k][..], want[..NSYS]);
                let felt = want[d.state] - want[NSYS];
                assert_eq!(got.moved[k], -d.gain * felt);
            }
            seen += 1;
        }
    }
    assert!(seen > 100, "{seen}");
}

#[test]
fn a_gain_of_zero_is_the_airplane_alone() {
    let times: Vec<f64> = (0..20).map(|k| 0.4 * f64::from(k)).collect();
    for (_, system) in systems() {
        let plant = (&system.a, &system.b[..]);
        let mut u = vec![0.0; system.b[0].len()];
        u[0] = 2.0;
        for (gain, washout) in [(0.0, None), (-0.0, None), (0.0, Some(1.5))] {
            let d = Damper {
                state: je::R,
                control: 0,
                gain,
                washout,
                servo: None,
            };
            let step = d.response(plant, (&system.b, &u), None, &times);
            assert_eq!(step.states, step_response(&system.a, &system.b, &u, &times));
            for d in &step.moved {
                assert_eq!(d.to_bits(), 0.0_f64.to_bits());
            }
            let doublet = d.response(plant, (&system.b, &u), Some(0.5), &times);
            let want = doublet_response(&system.a, &system.b, &u, 0.5, &times);
            assert_eq!(doublet.states, want);
            let (gust, g) = (gust_inputs(&system.a), [0.0, 1.0, 0.0]);
            let blown = d.response(plant, (&gust, &g), None, &times);
            assert_eq!(blown.states, gust_response(&system.a, g, &times));
        }
    }
}

/// One state by hand: `x' = -a x + b (u - k x)` goes to `b u / (a + b k)`
/// at the rate `a + b k`; with a washout filter it goes where it goes without
/// the damper, `b u / a`.
#[test]
fn one_state_by_hand() {
    let (a0, b0, k, u) = (0.8, 0.5, 3.0, 2.0);
    let mut a = [[0.0; NSYS]; NSYS];
    a[je::R][je::R] = -a0;
    let mut b = vec![vec![0.0]; NSYS];
    b[je::R][0] = b0;
    let mut d = Damper {
        state: je::R,
        control: 0,
        gain: k,
        washout: None,
        servo: None,
    };
    let times: Vec<f64> = (0..40).map(|k| 0.25 * f64::from(k)).collect();
    let rate = a0 + b0 * k;
    let answer = d.response((&a, &b), (&b, &[u]), None, &times);
    for ((t, x), by) in times.iter().zip(&answer.states).zip(&answer.moved) {
        assert_eq!(*by, -k * x[je::R]);
        let want = b0 * u / rate * (1.0 - (-rate * t).exp());
        assert!((x[je::R] - want).abs() <= 1e-14, "{t}: {} {want}", x[je::R]);
    }
    d.washout = Some(2.0);
    // Its slowest root, for how long to wait.
    let washed = washed_loop(&a, &b, (je::R, 0), k, 2.0);
    let slowest = (eigenvalues(&washed, 0.0, 1.0, 1.0).unwrap().iter())
        .filter(|e| e.re != 0.0)
        .fold(f64::NEG_INFINITY, |m, e| m.max(e.re));
    assert!(slowest < 0.0, "{slowest}");
    let long = [40.0 / -slowest];
    let answer = d.response((&a, &b), (&b, &[u]), None, &long);
    let x = answer.states[0][je::R];
    assert!((x - b0 * u / a0).abs() <= 1e-13, "{x}");
    // And then the damper leaves its control alone.
    assert!(answer.moved[0].abs() <= 1e-13, "{answer:?}");
}

#[test]
fn the_filter_needs_a_time_above_zero() {
    let b = vec![vec![1.0]; NSYS];
    let d = Damper {
        state: 6,
        control: 0,
        gain: 1.0,
        washout: Some(0.0),
        servo: None,
    };
    let of = || d.response((&[[0.0; NSYS]; NSYS], &b), (&b, &[1.0]), None, &[1.0]);
    let said = std::panic::catch_unwind(of).unwrap_err();
    let said = said.downcast_ref::<String>().unwrap();
    assert_eq!(said, "a washout filter's time constant of 0 s");
}
