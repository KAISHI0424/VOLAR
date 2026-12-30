//! T3689: a flying wing's pitch damping, which has no tail to give it, by
//! strips against the lattice.
//!
//! A wing alone (flat, 8 chordwise vortices, 16 strips per half, its quarter
//! chord line swept) pitches about its aerodynamic center. The estimate has two
//! parts, in terms of the mean aerodynamic chord `c̄` and the lattice's `CL_α`:
//! each section's own `π/4` (T3680), `(π/4) ∫c³dy / (S c̄²)`, and the heaving of
//! the sections ahead of and behind the center: a section at `x` meets the pitch
//! rate at its three-quarter chord and lifts at its quarter chord, which gives
//! `2 CL_α ⟨(x_c/4 − x_ac)(x_3c/4 − x_ac)⟩/c̄²`, averaged with the wing's own load
//! at an angle of attack, or with its area (a uniform load).
//!
//! Findings (printed by this test), the estimate over the lattice's `−Cm_q`:
//!
//! | AR | Λ | taper | `−Cm_q` | own load | area |
//! |---|---|---|---|---|---|
//! | 5 | 0° | 1 | 0.7352 | 1.143 | 1.143 |
//! | 5 | 15° | 0.5 | 0.8345 | 1.149 | 1.208 |
//! | 5 | 25° | 0.5 | 1.0336 | 1.278 | 1.368 |
//! | 5 | 35° | 0.5 | 1.4306 | 1.415 | 1.514 |
//! | 8 | 0° | 1 | 0.7491 | 1.097 | 1.097 |
//! | 8 | 15° | 0.5 | 1.1002 | 1.194 | 1.279 |
//! | 8 | 25° | 0.5 | 1.9017 | 1.328 | 1.426 |
//! | 8 | 35° | 0.5 | 3.3972 | 1.382 | 1.473 |
//!
//! The row's 10% fails for every swept wing: strips promise up to 47% more pitch
//! damping than the lattice has with the wing's own load and 79% with a uniform
//! one, the more the wing is swept. A pitching swept wing lifts at the tips and
//! pushes down at the root, and the wake between the two takes a larger part of
//! such a load than of the lift at an angle of attack, whose slope `CL_α` the
//! strips use. So the short period of a swept flying wing needs the lattice's
//! `Cm_q`, not a hand estimate.

use std::f64::consts::FRAC_PI_4;
use std::path::Path;

use volar_aero::{
    OperatingPoint, force_derivatives, moment_derivatives, references, solve, stability_rates,
    vinfab,
};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;

/// A wing's `CL_α` and `−Cm_q` about its aerodynamic center, and the parts of the
/// estimate: the sections' own, and their heaving by area and by the wing's load.
struct Wing {
    cla: f64,
    own: f64,
    section: f64,
    uniform: f64,
    loaded: f64,
}

/// The wing of aspect ratio `ar`, its quarter chord line swept `sweep_deg`.
fn wing(ar: f64, sweep_deg: f64, taper: f64) -> Wing {
    let root = 0.2;
    let tip = root * taper;
    let mean = 0.5 * (root + tip);
    let b = ar * mean;
    let mac = 2.0 / 3.0 * root * (1.0 + taper + taper * taper) / (1.0 + taper);
    let tan = sweep_deg.to_radians().tan();
    let x_tip = root / 4.0 + b / 2.0 * tan - tip / 4.0;
    let at = |x_ref: f64, alpha: f64| {
        let text = format!(
            "W\n0.0\n0 0 0.0\n{} {mac} {b}\n{x_ref} 0.0 0.0\n\
             SURFACE\nWing\n8 0.0 16 -2.0\nYDUPLICATE\n0.0\nSECTION\n0.0 0.0 0.0 {root} 0.0\nSECTION\n{x_tip} {} 0.0 {tip} 0.0\n",
            b * mean,
            b / 2.0
        );
        let f = parse_avl(&text).unwrap();
        let mesh = Mesh::from_avl(&f, Path::new("."), false).unwrap();
        let op = OperatingPoint {
            alpha,
            beta: 0.0,
            wrot: Vec3::ZERO,
            delcon: vec![],
            mach: 0.0,
            xyz_ref: f.header.xyz_ref,
            cdref: 0.0,
        };
        let s = solve(&f, &mesh, &op, &[]).unwrap();
        (f, mesh, s)
    };
    let d = |x_ref: f64| {
        let (f, _, s) = at(x_ref, 0.0);
        let rates = stability_rates(Vec3::ZERO, 0.0, -1.0);
        let (refs, v) = (references(&f.header), vinfab(0.0, 0.0));
        let fd = force_derivatives(&s.totals, &v, &rates, refs);
        let md = moment_derivatives(&s.totals, &v, &rates, 0.0, -1.0, refs);
        (fd.cl.alpha, md.cm.alpha, md.cm.q)
    };
    let (cla, cma, _) = d(0.0);
    let x_ac = -cma / cla * mac;
    let (cla, _, cmq) = d(x_ac);
    let (_, mesh, s) = at(x_ac, 0.01);
    let (mut section, mut uniform, mut loaded, mut total) = (0.0, 0.0, 0.0, 0.0);
    for (st, sf) in mesh.strips.iter().zip(&s.strips) {
        let y = (0.5 * (st.le_left.y + st.le_right.y)).abs();
        let c = root + (tip - root) * y / (b / 2.0);
        let x4 = root / 4.0 + y * tan;
        let x34 = x4 + c / 2.0;
        let heaving = (x4 - x_ac) * (x34 - x_ac) * st.width;
        section += c.powi(3) * st.width;
        uniform += c * heaving;
        loaded += sf.cnc * heaving;
        total += sf.cnc * st.width;
    }
    let sref = b * mean;
    Wing {
        cla,
        own: -cmq,
        section: FRAC_PI_4 * section / (sref * mac * mac),
        uniform: 2.0 * cla * uniform / (sref * mac * mac),
        loaded: 2.0 * cla * loaded / total / (mac * mac),
    }
}

#[test]
#[allow(clippy::approx_constant)] // One measured damping happens to be π/4 to four digits.
fn strips_promise_too_much_damping() {
    // (AR, sweep, taper, −Cm_q, estimate with the wing's own load, with its area).
    let want = [
        (5.0, 0.0, 1.0, 0.7352, 1.1435, 1.1435),
        (5.0, 15.0, 1.0, 0.8663, 1.2586, 1.4817),
        (5.0, 25.0, 1.0, 1.1298, 1.3852, 1.6928),
        (5.0, 35.0, 1.0, 1.6142, 1.4734, 1.7933),
        (5.0, 0.0, 0.5, 0.7735, 1.1173, 1.1165),
        (5.0, 15.0, 0.5, 0.8345, 1.1489, 1.2079),
        (5.0, 25.0, 0.5, 1.0336, 1.2785, 1.3675),
        (5.0, 35.0, 0.5, 1.4306, 1.4150, 1.5143),
        (8.0, 0.0, 1.0, 0.7491, 1.0973, 1.0973),
        (8.0, 15.0, 1.0, 1.2405, 1.2665, 1.5313),
        (8.0, 25.0, 1.0, 2.2094, 1.3550, 1.6317),
        (8.0, 35.0, 1.0, 3.9302, 1.3709, 1.6082),
        (8.0, 0.0, 0.5, 0.7854, 1.0719, 1.0715),
        (8.0, 15.0, 0.5, 1.1002, 1.1945, 1.2795),
        (8.0, 25.0, 0.5, 1.9017, 1.3278, 1.4264),
        (8.0, 35.0, 0.5, 3.3972, 1.3820, 1.4727),
    ];
    let mut last = 0.0;
    for (ar, sweep, taper, own, load, area) in want {
        let w = wing(ar, sweep, taper);
        let by = |heaving: f64| (w.section + heaving) / w.own;
        let (loaded, uniform) = (by(w.loaded), by(w.uniform));
        println!(
            "AR {ar} sweep {sweep} taper {taper}: CL_a {:.4}, -Cm_q {:.4}, estimate {loaded:.4} (area {uniform:.4})",
            w.cla, w.own
        );
        assert!((w.own - own).abs() < 1e-4, "{}", w.own);
        assert!((loaded - load).abs() < 1e-4, "{loaded}");
        assert!((uniform - area).abs() < 1e-4, "{uniform}");
        // Never too little, more with each step of the sweep, and most with a uniform load.
        assert!(loaded > if sweep == 0.0 { 1.05 } else { last } && loaded < 1.48);
        assert!(uniform > loaded - 1e-3 && uniform < 1.80);
        last = loaded;
    }
}
