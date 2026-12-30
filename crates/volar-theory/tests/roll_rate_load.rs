//! T3696: a wing's roll damping `Cl_p` and its yawing moment due to roll `Cn_p`,
//! station by station against strips, at aspect ratio 8, taper 1, swept 0 and 25°.
//!
//! The wing (8 chordwise vortices, 12 strips per half) at 0.05 rad rolls with a
//! small `p̂ = p b/2V` about its root's quarter chord. By strips a station at
//! `η = 2y/b` answers the roll as it answers an angle of attack of `p̂ η`: its
//! rolling and yawing moments are `η` times their slopes with the angle, with
//! the lattice's own load.
//!
//! Findings (printed by this test), body axes, per unit of `p̂`:
//!
//! | Λ | | lattice | strips | the share by stations, root to tip |
//! |---|---|---|---|---|
//! | 0° | `Cl_p` | −0.5170 | −0.6246 | 0.855 to 0.794 |
//! | 0° | `Cn_p` | −0.0405 | −0.0473 | 0.868 to 0.849 |
//! | 25° | `Cl_p` | −0.4946 | −0.6190 | 0.771, 0.808 half way out, 0.774 |
//! | 25° | `Cn_p` | −0.0503 | −0.0628 | 0.704 to 0.807 |
//!
//! Both are strips' numbers less an even fifth or so, whatever the station: the
//! twist of a rolling wing goes evenly with `y`, and the wake takes the same part
//! of it everywhere. So a factor corrects a hand estimate of the roll mode, swept
//! or not, where the pitch damping (T3690) has the root's push that no factor
//! has. A sweep changes `Cl_p` by 4% and makes `Cn_p` a quarter larger.

use std::path::Path;

use volar_aero::{OperatingPoint, Solution, solve};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;

/// The roll and yaw moments (body axes) of a station and of its mirror image,
/// per unit `p̂`, the lattice's and by strips.
#[derive(Debug)]
struct Station {
    eta: f64,
    roll: [f64; 2],
    yaw: [f64; 2],
}

/// The twelve stations, and the lattice's own `Cl_p` and `Cn_p`.
fn stations(sweep_deg: f64) -> (Vec<Station>, [f64; 2]) {
    const ALPHA: f64 = 0.05;
    const SMALL: f64 = 1e-3;
    let (ar, c) = (8.0, 0.2);
    let half = ar * c / 2.0;
    let solved = |alpha: f64, phat: f64| {
        let text = format!(
            "W\n0.0\n0 0 0.0\n{} {c} {}\n{} 0.0 0.0\n\
             SURFACE\nWing\n8 0.0 12 -2.0\nYDUPLICATE\n0.0\n\
             SECTION\n0.0 0.0 0.0 {c} 0.0\nSECTION\n{} {half} 0.0 {c} 0.0\n",
            2.0 * half * c,
            2.0 * half,
            c / 4.0,
            half * sweep_deg.to_radians().tan(),
        );
        let f = parse_avl(&text).unwrap();
        let mesh = Mesh::from_avl(&f, Path::new("."), false).unwrap();
        let op = OperatingPoint {
            alpha,
            beta: 0.0,
            // Right wing down is a turn about the negative x axis, which points aft.
            wrot: Vec3::new(-phat / half, 0.0, 0.0),
            delcon: vec![],
            mach: 0.0,
            xyz_ref: f.header.xyz_ref,
            cdref: 0.0,
        };
        let s = solve(&f, &mesh, &op, &[]).unwrap();
        (mesh, s)
    };
    let (mesh, down) = solved(ALPHA, SMALL);
    let up = solved(ALPHA, -SMALL).1;
    let (more, less) = (solved(ALPHA + SMALL, 0.0).1, solved(ALPHA - SMALL, 0.0).1);
    let slope = |a: &Solution, b: &Solution, of: &dyn Fn(&Solution) -> Vec3| {
        let (a, b) = (of(a), of(b));
        // Body axes: x forward, z down.
        [-(a.x - b.x) / (2.0 * SMALL), -(a.z - b.z) / (2.0 * SMALL)]
    };
    let rows = (0..12).map(|k| {
        let strip = &mesh.strips[k];
        let eta = 0.5 * (strip.le_left.y + strip.le_right.y) / half;
        // From the strip's area and chord to the wing's area and span, both sides.
        let share = 2.0 * strip.width / (2.0 * half) * c / (2.0 * half);
        let own = |s: &Solution| s.strips[k].cm;
        let [roll, yaw] = slope(&down, &up, &own).map(|m| m * share);
        let [by_roll, by_yaw] = slope(&more, &less, &own).map(|m| m * share * eta);
        Station {
            eta,
            roll: [roll, by_roll],
            yaw: [yaw, by_yaw],
        }
    });
    let whole = slope(&down, &up, &|s| s.totals.loads.cm);
    (rows.collect(), whole)
}

#[test]
fn a_rolling_wing_is_its_strips_less_an_even_part() {
    for (sweep, whole, strips) in [
        (0.0, [-0.5170, -0.0405], [-0.6246, -0.0473]),
        (25.0, [-0.4946, -0.0503], [-0.6190, -0.0628]),
    ] {
        let (rows, derivatives) = stations(sweep);
        println!(
            "sweep {sweep}: Cl_p {:.4}, Cn_p {:.4}",
            derivatives[0], derivatives[1]
        );
        for r in &rows {
            println!(
                "  2y/b {:.4}: roll {:.5} ({:.3} of the strips'), yaw {:.6} ({:.3})",
                r.eta,
                r.roll[0],
                r.roll[0] / r.roll[1],
                r.yaw[0],
                r.yaw[0] / r.yaw[1]
            );
        }
        for (k, of) in [|r: &Station| r.roll, |r: &Station| r.yaw]
            .iter()
            .enumerate()
        {
            let sum = |way: usize| rows.iter().map(|r| of(r)[way]).sum::<f64>();
            println!("  sums {:.5} and by strips {:.5}", sum(0), sum(1));
            assert!((sum(0) / derivatives[k] - 1.0).abs() < 0.01, "{}", sum(0));
            assert!(
                (derivatives[k] - whole[k]).abs() < 1e-4,
                "{}",
                derivatives[k]
            );
            assert!((sum(1) - strips[k]).abs() < 1e-4, "{}", sum(1));
        }
        // No station is far from the whole wing's share: the pitch rate's go from 0.15 to 1.02.
        for r in &rows {
            let (roll, yaw) = (r.roll[0] / r.roll[1], r.yaw[0] / r.yaw[1]);
            assert!((0.77..0.86).contains(&roll), "{roll} at {}", r.eta);
            assert!((0.70..0.87).contains(&yaw), "{yaw} at {}", r.eta);
        }
    }
}
