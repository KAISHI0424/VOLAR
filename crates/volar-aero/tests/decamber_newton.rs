//! T1036: decambering's damped Newton iteration
//! (`volar_aero::decamber::decamber`) on a rectangular wing (span 8, chord
//! 1, both halves meshed).
//!
//! - A linear polar of another slope and zero-lift angle than the
//!   lattice's: one Newton step brings every residual below 1e-12 (the
//!   system is linear), from zero decambering.
//! - A stalling polar (linear to 10 deg, peak at 14 deg, falling after):
//!   an alpha sweep in 1 deg steps, each state started from the previous
//!   one's decambering, converges at every alpha up to the wing's CLmax
//!   angle plus 2 deg; past onset the decambering is not zero. Recorded
//!   2026-12-28 with the default options: CLmax 1.1345 at 16 deg,
//!   converged from 0 to 20 deg, not at 21 and 22 deg (largest
//!   residual 1e-2 to 3e-2 left: the strip system's post-stall branches,
//!   T1039), where the steps give up before their limit (T3046).
//! - The iteration limit gives the exact error.

use volar_aero::decamber::{
    DecamberError, DecamberOptions, LiftCurve, StripSection, decamber, residuals, strip_cl_gamma,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::PolarSet;

const AVL: &str = "Rect\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                   SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
                   SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n";

struct Wing {
    file: volar_io::avl::AvlFile,
    mesh: Mesh,
    prep: Prepared,
}

fn wing() -> Wing {
    let file = parse_avl(AVL).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let prep = Prepared::new(&file, &mesh, 0.0, [0.25, 0.0, 0.0], [0.25, 0.0, 0.0]).unwrap();
    Wing { file, mesh, prep }
}

/// The strips' lift without decambering and the sensitivity matrix at
/// `alpha` (degrees).
fn state(w: &Wing, alpha: f64) -> (Vec<f64>, Vec<Vec<f64>>) {
    let p = OperatingPoint {
        alpha: alpha.to_radians(),
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: Vec::new(),
        mach: 0.0,
        xyz_ref: [0.25, 0.0, 0.0],
        cdref: 0.0,
    };
    let units = w.prep.unit_gammas_at(&p, &[]);
    let v = volar_aero::vinfab(p.alpha, 0.0).v;
    let gam: Vec<f64> = (0..w.mesh.vortices.len())
        .map(|i| units[0][i] * v.x + units[1][i] * v.y + units[2][i] * v.z)
        .collect();
    let s = w
        .prep
        .strip_camber(&w.mesh)
        .unwrap()
        .matrix(&w.mesh, v, Vec3::ZERO);
    (strip_cl_gamma(&w.mesh, &gam), s)
}

fn polar(rows: &[(f64, f64)]) -> PolarSet {
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        alpha: rows.iter().map(|r| r.0).collect(),
        cl: rows.iter().map(|r| r.1).collect(),
        cd: vec![0.01; rows.len()],
        cm: vec![0.0; rows.len()],
    }
}

/// `cl = 5.5 (m + 1 deg)` at the method's angles `m` (T3464), from -20 to 40
/// deg, with the lattice's own lift curve (a flat plate's: 2 pi, zero lift at
/// 0), not the polar's: decambering takes up the difference. The polar's own
/// rows are at the flow's angles `e` with `sin e - (m - k) cos e = k`, `k` being
/// `cl / 2 pi`.
fn linear() -> StripSection {
    let two_pi = 2.0 * std::f64::consts::PI;
    let rows: Vec<(f64, f64)> = (-20..=40)
        .map(f64::from)
        .map(|m| {
            let cl = 5.5 * (m + 1.0).to_radians();
            let k = cl / two_pi;
            let c = m.to_radians() - k;
            let e = c.atan() + (k / c.hypot(1.0)).asin();
            (e.to_degrees(), cl)
        })
        .collect();
    let curve = LiftCurve {
        slope: two_pi,
        zero_lift: 0.0,
    };
    let sec = StripSection::with_curve(polar(&rows), curve).unwrap();
    for (m, turned) in (-20..=40).zip(&sec.turned().alpha) {
        assert!((turned - f64::from(m)).abs() < 1e-12, "{m}: {turned}");
    }
    sec
}

#[test]
fn linear_polar_converges_in_one_step() {
    let w = wing();
    let _ = &w.file;
    let sec = linear();
    for alpha in [2.0, 5.0] {
        let (cl0, s) = state(&w, alpha);
        let n = cl0.len();
        let sections = vec![Some(sec.clone()); n];
        let start = vec![0.0; n];
        let r0 = residuals(&cl0, &start, &sections).unwrap();
        assert!(
            r0.iter().any(|x| x.abs() > 1e-3),
            "a real residual at the start"
        );
        let opts = DecamberOptions {
            tolerance: 1e-12,
            ..DecamberOptions::default()
        };
        let d = decamber(&cl0, &s, &sections, &start, opts).unwrap();
        assert_eq!(d.iterations, 1, "alpha {alpha}");
        assert!(d.residual <= 1e-12, "{}", d.residual);
        let r = residuals(&d.cl, &d.delta, &sections).unwrap();
        assert!(r.iter().all(|x| x.abs() <= 1e-12));
    }
}

#[test]
fn stalling_polar_converges_past_clmax() {
    let w = wing();
    let two_pi = 2.0 * std::f64::consts::PI;
    let mut rows: Vec<(f64, f64)> = (-10..=10)
        .map(f64::from)
        .map(|a| (a, two_pi * a.to_radians()))
        .collect();
    rows.extend([
        (11.0, 1.17),
        (12.0, 1.21),
        (13.0, 1.24),
        (14.0, 1.25),
        (15.0, 1.23),
        (16.0, 1.18),
        (18.0, 1.05),
        (20.0, 0.95),
        (25.0, 0.85),
        (30.0, 0.80),
        (40.0, 0.80),
    ]);
    let sec = StripSection::new(polar(&rows)).unwrap();
    let area: Vec<f64> = w.mesh.strips.iter().map(|s| s.chord * s.width).collect();
    let total: f64 = area.iter().sum();
    let mut start = vec![0.0; w.mesh.strips.len()];
    let mut wing_cl: Vec<(f64, Option<f64>)> = Vec::new();
    let mut deltas = Vec::new();
    let mut stuck = Vec::new();
    for a in 0..=22 {
        let alpha = f64::from(a);
        let (cl0, s) = state(&w, alpha);
        let sections = vec![Some(sec.clone()); cl0.len()];
        let opts = DecamberOptions::default();
        match decamber(&cl0, &s, &sections, &start, opts) {
            Ok(d) => {
                let cl = d.cl.iter().zip(&area).map(|(c, a)| c * a).sum::<f64>() / total;
                wing_cl.push((alpha, Some(cl)));
                deltas.push(d.delta.iter().fold(0.0_f64, |m, x| m.max(x.abs())));
                start = d.delta;
            }
            Err(e) => {
                eprintln!("alpha {alpha}: {e}");
                stuck.push((a, e));
                wing_cl.push((alpha, None));
                deltas.push(f64::NAN);
            }
        }
    }
    let (amax, clmax) = wing_cl.iter().filter_map(|(a, c)| c.map(|c| (*a, c))).fold(
        (0.0, f64::MIN),
        |m, (a, c)| if c > m.1 { (a, c) } else { m },
    );
    eprintln!("CLmax {clmax} at {amax} deg; {wing_cl:?}");
    assert!(amax < 20.0, "the wing stalls inside the sweep: {wing_cl:?}");
    assert!(clmax < 1.25, "below the section's peak: {clmax}");
    for (k, (alpha, cl)) in wing_cl.iter().enumerate() {
        if *alpha <= amax + 2.0 {
            assert!(cl.is_some(), "converged at {alpha} deg");
        }
        // At small alpha the strips stay in the polar's linear part, which
        // is the lattice's own lift curve: little decambering.
        if *alpha <= 2.0 {
            assert!(deltas[k] < 0.05, "{alpha}: {}", deltas[k]);
        }
    }
    // T3046: steps that get nowhere stop long before the limit of 200, but
    // not before 25 of them, far from a solution.
    let angles: Vec<i32> = stuck.iter().map(|(a, _)| *a).collect();
    assert_eq!(angles, [21, 22]);
    for (_, e) in stuck {
        let DecamberError::NotConverged {
            iterations,
            residual,
            past: None,
        } = e
        else {
            panic!("{e:?}");
        };
        assert!((25..150).contains(&iterations), "{iterations}");
        assert!(residual > 1e-3, "{residual}");
    }
    let past = wing_cl.iter().position(|(a, _)| *a == amax).unwrap();
    assert!(deltas[past] > 1e-3, "decambered at CLmax");
}

#[test]
fn iteration_limit_gives_the_exact_error() {
    let w = wing();
    let sec = linear();
    let (cl0, s) = state(&w, 4.0);
    let n = cl0.len();
    let opts = DecamberOptions {
        max_iterations: 0,
        ..DecamberOptions::default()
    };
    let e = decamber(&cl0, &s, &vec![Some(sec); n], &vec![0.0; n], opts).unwrap_err();
    let DecamberError::NotConverged {
        iterations,
        residual,
        past: None,
    } = e
    else {
        panic!("{e:?}");
    };
    assert_eq!(iterations, 0);
    assert!(residual > 1e-3);
    assert_eq!(
        e.to_string(),
        format!("decambering did not converge in 0 steps (largest residual {residual:.3e})")
    );
}
