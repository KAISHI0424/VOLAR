//! T3690: where along the span a swept wing alone loses the pitch damping that
//! strips promise it (T3689), at aspect ratio 8, taper 1, swept 25°.
//!
//! The wing (8 chordwise vortices, 12 strips per half) pitches about its
//! aerodynamic center with a small `q̂ = q c̄/2V`. Per strip the lattice gives the
//! load `cnc` and the moment about the strip's own quarter chord. T3689's strips
//! have the load of the angle of attack times the local incidence,
//! `cnc_α · 2 (x_3c/4 − x_ac)/c̄`, and the section's own `π/4`.
//!
//! Findings (printed by this test), per unit of `q̂`:
//!
//! | 2y/b | lattice's load | strips' | own moment over `π/4` | damping | strips' |
//! |---|---|---|---|---|---|
//! | 0.065 | −0.063 | −0.434 | 1.014 | 0.134 | 0.312 |
//! | 0.195 | 0.168 | 0.004 | 0.993 | 0.046 | 0.100 |
//! | 0.321 | 0.462 | 0.451 | 0.971 | 0.019 | 0.024 |
//! | 0.554 | 1.052 | 1.263 | 0.910 | 0.177 | 0.204 |
//! | 0.750 | 1.438 | 1.787 | 0.755 | 0.385 | 0.483 |
//! | 0.895 | 1.379 | 1.735 | 0.395 | 0.340 | 0.451 |
//! | 0.979 | 0.741 | 0.929 | 0.037 | 0.092 | 0.134 |
//!
//! 0.79 of the strips' 2.98 is missing. Outboard of the middle of the half span the
//! lattice's load is 0.80 to 0.83 of the strips' at every station, the even loss of
//! induced flow, and seven tenths of what is missing are there. At the root
//! the strips push down seven times as hard as the lattice, whose center line can't
//! hold a load so far from its neighbours': the inner third of the half span
//! misses 0.24. The sections' own moments, which fall to nothing at the tip, make
//! up 0.15 of the whole (the unswept wing's 0.07 is that part alone).

use std::f64::consts::FRAC_PI_4;
use std::path::Path;

use volar_aero::{OperatingPoint, solve};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;

/// The load, the strips' load, the moment about the quarter chord, and the damping
/// of the lattice and of the strips at `y`, per unit `q̂`; `y` and the strip's
/// `width` over the half span.
struct Station {
    y: f64,
    width: f64,
    load: f64,
    by_strips: f64,
    moment: f64,
    damping: f64,
    damping_by_strips: f64,
}

/// The twelve stations of the untapered wing of aspect ratio 8, and its `−Cm_q`.
fn stations(sweep_deg: f64) -> (Vec<Station>, f64) {
    const SMALL: f64 = 1e-3;
    let (ar, c) = (8.0, 0.2);
    let half = ar * c / 2.0;
    let tan = sweep_deg.to_radians().tan();
    let at = |x_ref: f64, alpha: f64, qhat: f64| {
        let text = format!(
            "W\n0.0\n0 0 0.0\n{} {c} {}\n{x_ref} 0.0 0.0\n\
             SURFACE\nWing\n8 0.0 12 -2.0\nYDUPLICATE\n0.0\n\
             SECTION\n0.0 0.0 0.0 {c} 0.0\nSECTION\n{} {half} 0.0 {c} 0.0\n",
            2.0 * half * c,
            2.0 * half,
            half * tan,
        );
        let f = parse_avl(&text).unwrap();
        let mesh = Mesh::from_avl(&f, Path::new("."), false).unwrap();
        let op = OperatingPoint {
            alpha,
            beta: 0.0,
            wrot: Vec3::new(0.0, qhat * 2.0 / c, 0.0),
            delcon: vec![],
            mach: 0.0,
            xyz_ref: f.header.xyz_ref,
            cdref: 0.0,
        };
        let s = solve(&f, &mesh, &op, &[]).unwrap();
        (mesh, s)
    };
    let still = at(0.0, SMALL, 0.0).1.totals.loads;
    let x_ac = -still.cm.y / still.cl * c;
    let (mesh, lifting) = at(x_ac, SMALL, 0.0);
    let (_, pitching) = at(x_ac, 0.0, SMALL);
    let rows = (0..12).map(|k| {
        let strip = &mesh.strips[k];
        let y = 0.5 * (strip.le_left.y + strip.le_right.y);
        let x = c / 4.0 + y * tan - x_ac;
        let load = pitching.strips[k].cnc / SMALL;
        let by_strips = lifting.strips[k].cnc / SMALL * 2.0 * (x + c / 2.0) / c;
        let moment = -pitching.strips[k].cm_c4.y / SMALL;
        // Both halves of the wing.
        let damping = |load: f64, own: f64| (load * x + own * c * c) * strip.width / (half * c * c);
        Station {
            y: y / half,
            width: strip.width / half,
            load,
            by_strips,
            moment,
            damping: damping(load, moment),
            damping_by_strips: damping(by_strips, FRAC_PI_4),
        }
    });
    (rows.collect(), -pitching.totals.loads.cm.y / SMALL)
}

fn sum(rows: &[Station], of: impl Fn(&Station) -> f64) -> f64 {
    rows.iter().map(of).sum()
}

#[test]
fn where_the_strips_promise_too_much() {
    let (rows, cmq) = stations(25.0);
    for r in &rows {
        println!(
            "2y/b {:.4}: load {:.4} (strips {:.4}), own moment {:.4} of pi/4, damping {:.4} (strips {:.4})",
            r.y,
            r.load,
            r.by_strips,
            r.moment / FRAC_PI_4,
            r.damping,
            r.damping_by_strips
        );
    }
    // The stations add up to the lattice's own derivative.
    let (whole, by_strips) = (
        sum(&rows, |r| r.damping),
        sum(&rows, |r| r.damping_by_strips),
    );
    println!("-Cm_q {cmq:.4}, the stations' sum {whole:.4}, by strips {by_strips:.4}");
    assert!((whole / cmq - 1.0).abs() < 0.01, "{whole} {cmq}");
    let near = |got: f64, want: f64, tol: f64| assert!((got - want).abs() < tol, "{got} {want}");
    near(cmq, 2.2053, 1e-4);
    near(by_strips, 2.9829, 2e-4);
    // The load: down at the root, up at the tip.
    let want = [
        (-0.0632, -0.4345),
        (0.1681, 0.0036),
        (0.4618, 0.4507),
        (0.7674, 0.8790),
        (1.0515, 1.2635),
        (1.2851, 1.5775),
        (1.4380, 1.7874),
        (1.4785, 1.8527),
        (1.3788, 1.7347),
        (1.1279, 1.4187),
        (0.7409, 0.9291),
        (0.2582, 0.3232),
    ];
    for (r, (load, strips)) in rows.iter().zip(want) {
        near(r.load, load, 1e-4);
        near(r.by_strips, strips, 1e-4);
    }
    // An even loss outboard, and what the inner third and the outer half miss.
    for r in rows.iter().filter(|r| r.y > 0.5) {
        let of = r.load / r.by_strips;
        assert!((0.79..0.84).contains(&of), "{of} at {}", r.y);
    }
    let missing = |from: f64, to: f64| {
        sum(&rows, |r| {
            let inside = (from..to).contains(&r.y);
            f64::from(inside) * (r.damping_by_strips - r.damping)
        })
    };
    let (all, root, outer) = (missing(0.0, 1.0), missing(0.0, 0.35), missing(0.5, 1.0));
    println!("missing {all:.4}: the inner third {root:.4}, the outer half {outer:.4}");
    near(all, 0.7882, 1e-3);
    near(root, 0.2356, 1e-3);
    near(outer, 0.5501, 1e-3);
    // The share of the sections' own moments in it.
    let own = |rows: &[Station]| sum(rows, |r| (FRAC_PI_4 - r.moment) * r.width);
    println!("the sections' own moments miss {:.4}", own(&rows));
    near(own(&rows), 0.146, 1e-3);
    // Unswept the loads are the same to 3% inboard, and the own moments are what is missing.
    let (rows, _) = stations(0.0);
    near(own(&rows), 0.0734, 1e-3);
}
