//! T2814: `velsum::unit_velocities_once` and the fast grid, which uses it
//! where a Mach number has one reference point, and the exact grid (T3118), against `unit_velocities`
//! and a kept setup, bit for bit.
//!
//! T2826: `velsum::velsum_once`, VELSUM without holding the velocity
//! matrices, and `exec::solve`, which uses it for its one state, against
//! `velsum` and a kept setup, bit for bit, with bodies, controls, design
//! variables, image planes and cores.
//!
//! T3581: `velsum::velsum_once_states`, several states in one pass, against
//! `velsum_once` of each, bit for bit.

mod common;

use volar_aero::body_setup::BodyVelocities;
use volar_aero::exec::{Session, solve};
use volar_aero::gamsum::{Flow, gamsum};
use volar_aero::sweep::solve_grid;
use volar_aero::velsum::{
    unit_velocities, unit_velocities_once, velocity_matrices, velsum, velsum_once,
    velsum_once_states,
};
use volar_aero::{
    OperatingPoint, Prepared, all_unit_solutions, core_size, image_planes, normalwash_aic,
    prandtl_glauert,
};
use volar_geom::Vec3;

/// b737 has cores and slats, bd and supra bodies, testdes a design
/// variable; the image plane is a ground set below them.
const SAMPLES: [&str; 6] = ["plane", "b737", "bd", "supra", "testdes", "vanilla"];

fn state(mesh: &volar_geom::mesh::Mesh, xyz_ref: [f64; 3]) -> OperatingPoint {
    OperatingPoint {
        alpha: 0.06,
        beta: -0.03,
        wrot: Vec3::new(0.01, -0.002, 0.004),
        delcon: (0..mesh.n_controls).map(|k| 1.5 - k as f64).collect(),
        mach: 0.3,
        xyz_ref,
        cdref: 0.01,
    }
}

#[test]
fn velsum_row_by_row() {
    for name in SAMPLES {
        let (case, mesh) = common::load_case(name);
        for izsym in [0, 1] {
            // With 1, over the ground 20 chords below.
            let mut avl = case.avl.clone();
            avl.header.izsym = izsym;
            avl.header.zsym = -20.0 * avl.header.cref;
            let p = state(&mesh, avl.header.xyz_ref);
            let setup = Prepared::new(&avl, &mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
            let units: [Vec<f64>; 6] = std::array::from_fn(|u| setup.unit_gamma(u).to_vec());
            let controls: Vec<_> = (0..mesh.n_controls)
                .map(|k| setup.control_gammas(k).clone())
                .collect();
            let flow = Flow {
                vinf: Vec3::new(0.99, 0.02, 0.07),
                wrot: p.wrot,
            };
            let circ = gamsum(&units, &controls, &[], &p.delcon, &[], &flow);
            let beta = prandtl_glauert(p.mach).unwrap();
            let (planes, core) = (image_planes(&avl.header), core_size(&avl.header));
            let m = velocity_matrices(&mesh, beta, &planes, &core);
            let kept = velsum(&m, &circ, None, &flow);
            let options = (beta, &planes, &core);
            let once = velsum_once(&mesh, options, &circ, None, &flow);
            assert_eq!(kept.control.len(), mesh.n_controls);
            assert_eq!(kept, once, "{name} izsym {izsym}");

            let aic = normalwash_aic(&mesh, beta, &planes, &core);
            let sol = all_unit_solutions(&mesh, &aic, p.xyz_ref, None).unwrap();
            let once = unit_velocities_once(&mesh, options, &sol);
            assert_eq!(unit_velocities(&m, &sol), once, "{name} izsym {izsym}");
        }
    }
}

/// None, one, two and eight states of a setup, with bodies, designs, image
/// planes and cores: each is what it is alone, whatever stands beside it.
#[test]
fn states_in_one_pass_are_each_alone() {
    for name in SAMPLES {
        let (case, mesh) = common::load_case(name);
        for izsym in [0, 1] {
            let mut avl = case.avl.clone();
            avl.header.izsym = izsym;
            avl.header.zsym = -20.0 * avl.header.cref;
            let beta = prandtl_glauert(0.3).unwrap();
            let (planes, core) = (image_planes(&avl.header), core_size(&avl.header));
            let options = (beta, &planes, &core);
            let aic = normalwash_aic(&mesh, beta, &planes, &core);
            let sol = all_unit_solutions(&mesh, &aic, avl.header.xyz_ref, None).unwrap();
            // Bodies' velocities of any numbers: 6 per vortex and kind.
            let some = |k: usize| Vec3::new(0.01 * k as f64, -0.003, 1.0 / (k + 1) as f64);
            let at: Vec<Vec3> = (0..6 * mesh.vortices.len()).map(some).collect();
            let bodies = BodyVelocities {
                at_control: at.iter().rev().copied().collect(),
                at_bound: at,
            };
            let states: Vec<_> = (0..8)
                .map(|k| {
                    let x = f64::from(k);
                    let flow = Flow {
                        vinf: Vec3::new(1.0 - 0.01 * x, 0.02 * x, 0.1 - 0.05 * x),
                        wrot: Vec3::new(0.01 * x, 0.002, -0.004 * x),
                    };
                    let delcon: Vec<f64> = (0..mesh.n_controls).map(|n| x - n as f64).collect();
                    let deldes: Vec<f64> =
                        (0..mesh.n_designs).map(|n| 0.5 * x + n as f64).collect();
                    let circ = gamsum(&sol.g0, &sol.gd, &sol.gg, &delcon, &deldes, &flow);
                    (circ, flow)
                })
                .collect();
            for bodies in [None, Some(&bodies)] {
                let alone: Vec<_> = (states.iter())
                    .map(|(c, f)| velsum_once(&mesh, options, c, bodies, f))
                    .collect();
                assert_ne!(alone[0], alone[1], "{name}");
                for some in [0..0, 0..1, 3..5, 0..8] {
                    let set: Vec<_> = states[some.clone()].iter().map(|(c, f)| (c, f)).collect();
                    let once = velsum_once_states(&mesh, options, &set, bodies);
                    assert!(once == alone[some.clone()], "{name} izsym {izsym} {some:?}");
                }
            }
        }
    }
}

#[test]
fn one_solve_is_the_kept_setups() {
    let mut designs = 0;
    for name in SAMPLES {
        let (case, mesh) = common::load_case(name);
        let p = state(&mesh, case.avl.header.xyz_ref);
        let deldes: Vec<f64> = (0..mesh.n_designs).map(|k| 0.7 + k as f64).collect();
        designs += deldes.len();
        let kept = Prepared::new(&case.avl, &mesh, p.mach, p.xyz_ref, p.xyz_ref)
            .unwrap()
            .solve(&case.avl, &mesh, &p, &deldes)
            .unwrap();
        // Debug text tells every number's bits apart, and equal NaNs together.
        let kept = format!("{kept:?}");
        let once = solve(&case.avl, &mesh, &p, &deldes).unwrap();
        assert_eq!(kept, format!("{once:?}"), "{name}");
        let session = Session::new().solve(&case.avl, &mesh, &p, &deldes).unwrap();
        assert_eq!(kept, format!("{session:?}"), "{name}");
    }
    assert!(designs > 0);
}

/// Two Mach numbers with one reference point each and one with two, several
/// states each: every state of the fast grid is its kept setup's; and of the
/// exact one, with a single state at some of them.
#[test]
fn the_grids_are_the_kept_setups() {
    for name in SAMPLES {
        let (case, mesh) = common::load_case(name);
        let deldes: Vec<f64> = (0..mesh.n_designs).map(|k| 0.7 + k as f64).collect();
        let base = state(&mesh, case.avl.header.xyz_ref);
        let mut points = Vec::new();
        for (mach, dx) in [(0.0, 0.0), (0.3, 0.0), (0.5, 0.0), (0.5, 0.2)] {
            for alpha in [0.02, 0.06] {
                let mut p = base.clone();
                (p.mach, p.alpha) = (mach, alpha);
                p.xyz_ref[0] += dx;
                points.push(p);
            }
        }
        let (results, setups) = solve_grid(&case.avl, &mesh, &points, &deldes, true);
        assert_eq!((results.len(), setups), (8, 3), "{name}");
        for (p, got) in points.iter().zip(results) {
            // The second reference point's setup is the first one's, moved.
            let mut first = p.xyz_ref;
            first[0] = base.xyz_ref[0];
            let kept = Prepared::new(&case.avl, &mesh, p.mach, first, first)
                .unwrap()
                .moved_to(&case.avl, &mesh, p.xyz_ref)
                .unwrap()
                .solve_fast(&case.avl, &mesh, p, &deldes)
                .unwrap();
            assert_eq!(format!("{kept:?}"), format!("{:?}", got.unwrap()), "{name}");
        }
        for k in [3, 1] {
            points.remove(k);
        }
        let (results, setups) = solve_grid(&case.avl, &mesh, &points, &deldes, false);
        assert_eq!((results.len(), setups), (6, 4), "{name}");
        for (p, got) in points.iter().zip(results) {
            let kept = Prepared::new(&case.avl, &mesh, p.mach, p.xyz_ref, p.xyz_ref)
                .unwrap()
                .solve(&case.avl, &mesh, p, &deldes)
                .unwrap();
            assert_eq!(format!("{kept:?}"), format!("{:?}", got.unwrap()), "{name}");
        }
    }
}

/// T3583: an exact grid whose setups have one state, a few, as many as go in
/// one pass and one more, listed in turn, with force options, a state that
/// can't be solved among them and a Mach number without a setup: each state
/// is its kept setup's.
#[test]
fn an_exact_grid_in_passes() {
    use volar_aero::sweep::solve_grid_with;
    let options = volar_aero::ForceOptions {
        trailing_legs: true,
        ..Default::default()
    };
    for name in ["plane", "bd", "testdes"] {
        let (case, mesh) = common::load_case(name);
        let deldes: Vec<f64> = (0..mesh.n_designs).map(|k| 0.7 + k as f64).collect();
        let base = state(&mesh, case.avl.header.xyz_ref);
        let groups = [(0.0, 1), (0.1, 3), (0.2, 16), (0.3, 17), (1.0, 2)];
        let mut points = Vec::new();
        for k in 0..17 {
            for (mach, n) in groups {
                if k < n {
                    let mut p = base.clone();
                    (p.mach, p.alpha) = (mach, 0.01 * f64::from(k));
                    if (mach, k) == (0.2, 5) {
                        p.delcon.push(1.0);
                    }
                    points.push(p);
                }
            }
        }
        for forces in [volar_aero::ForceOptions::default(), options] {
            let mut told = Vec::new();
            let how = (false, forces);
            let mut tell = |n| told.push(n);
            let (results, setups) =
                solve_grid_with(&case.avl, &mesh, &points, &deldes, how, &mut tell);
            assert_eq!((results.len(), setups), (39, 5), "{name}");
            assert!(told.is_sorted() && told.last() == Some(&39), "{told:?}");
            let kept: Vec<_> = (groups.iter())
                .map(|&(mach, _)| {
                    let at = (mach, base.xyz_ref, base.xyz_ref);
                    Prepared::new(&case.avl, &mesh, at.0, at.1, at.2)
                        .map(|p| p.with_force_options(forces))
                })
                .collect();
            let mut failed = 0;
            for (p, got) in points.iter().zip(results) {
                let g = groups.iter().position(|(m, _)| *m == p.mach).unwrap();
                let want = (kept[g].as_ref().map_err(Clone::clone))
                    .and_then(|s| s.solve(&case.avl, &mesh, p, &deldes));
                failed += usize::from(want.is_err());
                assert_eq!(format!("{want:?}"), format!("{got:?}"), "{name}");
            }
            assert_eq!(failed, 3, "{name}");
        }
    }
}
