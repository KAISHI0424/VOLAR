//! T1002: sweeps over the Mach number and the reference point. On bd
//! (bodies) and supra (controls, design variables) a grid over Mach,
//! Xref and alpha is solved with one setup per (Mach, Xref) pair: the
//! exact path equals one `solve` per state bit for bit, the fast path (one
//! setup per Mach number, moved to each Xref) to 1e-12 of the largest total; a Mach number of 1 gives every state of
//! its group the setup's error and leaves the others.

mod common;

use common::load_case;
use volar_aero::sweep::{SweepAxis, SweepVariable, grid, solve_grid};
use volar_aero::{OperatingPoint, SolveError, solve};
use volar_geom::Vec3;

fn totals(s: &volar_aero::Solution) -> [f64; 9] {
    let t = &s.totals.loads;
    [
        t.cf.x, t.cf.y, t.cf.z, t.cm.x, t.cm.y, t.cm.z, t.cl, t.cd, t.cy,
    ]
}

#[test]
fn grid_over_mach_and_xref() {
    for name in ["bd", "supra"] {
        let (case, mesh) = load_case(name);
        let h = &case.avl.header;
        let base = OperatingPoint {
            alpha: 0.0,
            beta: 0.02,
            wrot: Vec3::new(0.01, 0.0, -0.01),
            delcon: vec![1.0; mesh.n_controls],
            mach: h.mach,
            xyz_ref: h.xyz_ref,
            cdref: h.cdp_used(),
        };
        let axes = [
            SweepAxis {
                variable: SweepVariable::Mach,
                values: vec![0.0, 0.3, 0.6],
            },
            SweepAxis {
                variable: SweepVariable::Xref,
                values: vec![h.xyz_ref[0], h.xyz_ref[0] + 0.5],
            },
            SweepAxis {
                variable: SweepVariable::Alpha,
                values: vec![0.02, 0.08],
            },
        ];
        let points = grid(&base, &axes, &case.avl.control_names()).unwrap();
        assert_eq!(points.len(), 12);
        let deldes = vec![0.5; mesh.n_designs];
        let (exact, setups) = solve_grid(&case.avl, &mesh, &points, &deldes, false);
        // One setup per Mach number goes to the other reference point (T3632).
        assert_eq!(setups, 3, "{name}");
        let (fast, setups_fast) = solve_grid(&case.avl, &mesh, &points, &deldes, true);
        // The fast path moves one setup per Mach number to the other
        // reference point (with bodies too since T1006).
        assert_eq!(setups_fast, 3, "{name}");
        for (k, p) in points.iter().enumerate() {
            let what = format!("{name} state {k}");
            let single = solve(&case.avl, &mesh, p, &deldes).unwrap();
            let e = exact[k].as_ref().unwrap();
            assert_eq!(
                format!("{e:?}"),
                format!("{single:?}"),
                "{what}: exact path"
            );
            let f = fast[k].as_ref().unwrap();
            let (a, b) = (totals(f), totals(&single));
            let peak = b.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            for i in 0..9 {
                assert!((a[i] - b[i]).abs() <= 1e-12 * peak, "{what} item {i}");
            }
        }
        // The Mach number changes the answer (Prandtl-Glauert reaches it).
        let cl = |k: usize| exact[k].as_ref().unwrap().totals.loads.cl;
        assert!(cl(9) > cl(1), "{name}: CL at Mach 0.6 above Mach 0");
    }
}

/// T3632: on the exact path the reference points of one Mach number share its
/// matrices, whether one pass sums the velocities of few states or the
/// velocity matrices serve many, with bodies and without: each state is a
/// solve's of its own, bit for bit.
#[test]
fn reference_points_share_a_setup_bit_for_bit() {
    for (name, alphas) in [("bd", 2), ("bd", 9), ("vanilla", 9), ("b737", 3)] {
        let (case, mesh) = load_case(name);
        let h = &case.avl.header;
        let deldes = vec![0.5; mesh.n_designs];
        let mut points = Vec::new();
        for (n, mach) in [0.2, 1.0, 0.0].into_iter().enumerate() {
            for a in 0..alphas {
                for dx in [0.0, 0.4, -0.3] {
                    let mut xyz_ref = h.xyz_ref;
                    xyz_ref[0] += dx * h.cref;
                    xyz_ref[2] += 0.1 * dx;
                    points.push(OperatingPoint {
                        alpha: f64::from(a) * 0.03 - 0.02,
                        beta: 0.01 * n as f64,
                        wrot: Vec3::new(0.01, 0.002, -0.01),
                        delcon: vec![1.5; mesh.n_controls],
                        mach,
                        xyz_ref,
                        cdref: h.cdp_used(),
                    });
                }
            }
        }
        let (got, setups) = solve_grid(&case.avl, &mesh, &points, &deldes, false);
        assert_eq!((got.len(), setups), (9 * alphas as usize, 3), "{name}");
        for (p, r) in points.iter().zip(&got) {
            let single = solve(&case.avl, &mesh, p, &deldes);
            assert_eq!(format!("{r:?}"), format!("{single:?}"), "{name}");
            assert_eq!(r.is_ok(), p.mach < 1.0);
        }
    }
}

#[test]
fn a_failing_setup_fails_only_its_group() {
    let (case, mesh) = load_case("vanilla");
    let h = &case.avl.header;
    let base = OperatingPoint {
        alpha: 0.05,
        beta: 0.0,
        wrot: Vec3::new(0.0, 0.0, 0.0),
        delcon: vec![0.0; mesh.n_controls],
        mach: 0.0,
        xyz_ref: h.xyz_ref,
        cdref: 0.0,
    };
    let axes = [
        SweepAxis {
            variable: SweepVariable::Mach,
            values: vec![0.2, 1.0],
        },
        SweepAxis {
            variable: SweepVariable::Alpha,
            values: vec![0.0, 0.1],
        },
    ];
    let points = grid(&base, &axes, &[]).unwrap();
    let (res, setups) = solve_grid(&case.avl, &mesh, &points, &[], false);
    assert_eq!(setups, 2);
    assert!(res[0].is_ok() && res[1].is_ok());
    for r in &res[2..] {
        assert!(matches!(r, Err(SolveError::Mach(_))), "{r:?}");
    }
}

/// T1005: without bodies the fast path factors once per Mach number and
/// moves that setup to the other reference points; the results still equal
/// single solves to 1e-12 of the largest total.
#[test]
fn fast_grid_without_bodies_reuses_one_setup_per_mach() {
    let (case, mesh) = load_case("plane");
    assert!(mesh.bodies.is_empty());
    let h = &case.avl.header;
    let base = OperatingPoint {
        alpha: 0.0,
        beta: 0.03,
        wrot: Vec3::new(0.01, 0.005, -0.01),
        delcon: vec![1.0; mesh.n_controls],
        mach: h.mach,
        xyz_ref: h.xyz_ref,
        cdref: h.cdp_used(),
    };
    let axes = [
        SweepAxis {
            variable: SweepVariable::Mach,
            values: vec![0.0, 0.5],
        },
        SweepAxis {
            variable: SweepVariable::Xref,
            values: vec![h.xyz_ref[0], h.xyz_ref[0] + 0.3, h.xyz_ref[0] - 0.2],
        },
        SweepAxis {
            variable: SweepVariable::Alpha,
            values: vec![0.02, 0.09],
        },
    ];
    let points = grid(&base, &axes, &case.avl.control_names()).unwrap();
    let (fast, setups) = solve_grid(&case.avl, &mesh, &points, &[], true);
    assert_eq!((fast.len(), setups), (12, 2));
    let (_, exact_setups) = solve_grid(&case.avl, &mesh, &points, &[], false);
    assert_eq!(exact_setups, 2);
    for (k, p) in points.iter().enumerate() {
        let single = solve(&case.avl, &mesh, p, &[]).unwrap();
        let (a, b) = (totals(fast[k].as_ref().unwrap()), totals(&single));
        let peak = b.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        for i in 0..9 {
            assert!((a[i] - b[i]).abs() <= 1e-12 * peak, "state {k} item {i}");
        }
    }
}

/// T2805: `solve_grid_with` calls back after every batch of states, as many
/// as there are threads, on both paths; the results are the same bits
/// whatever the number of threads, with more setups than threads and one
/// that fails.
#[test]
fn progress_after_each_batch_of_states() {
    use volar_aero::sweep::solve_grid_with;
    let plain = volar_aero::ForceOptions::default();
    let (case, mesh) = load_case("bd");
    let base = OperatingPoint {
        alpha: 0.0,
        beta: 0.02,
        wrot: Vec3::new(0.01, 0.0, -0.01),
        mach: 0.0,
        xyz_ref: case.avl.header.xyz_ref,
        delcon: vec![0.0; case.avl.control_names().len()],
        cdref: 0.0,
    };
    let axis = |variable, values| SweepAxis { variable, values };
    let axes = [
        axis(SweepVariable::Mach, vec![0.0, 0.2, 1.0, 0.4]),
        axis(SweepVariable::Xref, vec![0.0, 1.0, 2.0]),
        axis(SweepVariable::Alpha, vec![0.0, 0.05]),
    ];
    let points = grid(&base, &axes, &case.avl.control_names()).unwrap();
    assert_eq!(points.len(), 24);
    let deldes = vec![0.0; case.avl.design_names().len()];
    let run = |threads: usize, fast: bool| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        pool.build().unwrap().install(|| {
            let mut calls = Vec::new();
            let (res, setups) = solve_grid_with(
                &case.avl,
                &mesh,
                &points,
                &deldes,
                (fast, plain),
                &mut |n| {
                    calls.push(n);
                },
            );
            let bits: Vec<Option<[u64; 9]>> = res
                .iter()
                .map(|r| r.as_ref().ok().map(|s| totals(s).map(f64::to_bits)))
                .collect();
            (bits, setups, calls)
        })
    };
    for (fast, setups) in [(false, 4), (true, 4)] {
        let (bits, n, calls) = run(1, fast);
        assert_eq!(n, setups, "fast {fast}");
        assert_eq!(calls, (1..=24).collect::<Vec<_>>());
        // Every state at Mach 1 fails, no other.
        for (p, b) in points.iter().zip(&bits) {
            assert_eq!(b.is_none(), p.mach.to_bits() == 1.0_f64.to_bits());
        }
        for threads in [2, 3, 5, 32] {
            let (same, n, calls) = run(threads, fast);
            assert_eq!(same, bits, "fast {fast}, {threads} threads");
            assert_eq!(n, setups);
            // Never more than a thread's worth between two calls.
            let mut last = 0;
            for &c in &calls {
                assert!(c > last && c - last <= threads, "{calls:?}");
                last = c;
            }
            assert_eq!(last, 24);
        }
    }
    // No points: no calls.
    let (res, setups) =
        solve_grid_with(&case.avl, &mesh, &[], &deldes, (false, plain), &mut |_| {
            panic!("called without points")
        });
    assert!(res.is_empty() && setups == 0);
}
