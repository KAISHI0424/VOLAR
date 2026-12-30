//! T3680: a tail's own pitch damping, the part of `Cm_q` that Etkin's
//! `−2 CL_α l_t l_r/c²` leaves out (T2124), against sweep and aspect ratio.
//!
//! The planforms of T2122 (constant chord, 8 chordwise vortices, 12 strips
//! per half, swept 0 to 45° at aspect ratios 2, 4 and 8) alone, with their own
//! chord and area as the references, pitch about their mean chord's quarter
//! point: `−Cm_q` there is the damping without an arm. T2124's 0.121 is this
//! over `2 CL_α`.
//!
//! Thin-airfoil theory: a section that pitches about its quarter chord at `q`
//! sees the incidence `(qc/2V)(1/2 − cos θ)`, so `A0 = qc/4V`, `A1 = qc/2V` and
//! `cm = −(π/4)(A1 − A2) = −(π/4)(qc/2V)`: `−Cm_q = π/4`, whatever its lift slope.
//! `N` vortices along the chord give `(1 − 1/N²) π/4`. In a sweep the sections
//! ahead of and behind the middle one also heave: by strips with a uniform load
//! that adds `2 CL_α (AR tan Λ)²/48`.
//!
//! Findings (printed by this test), `−Cm_q` over `π/4`:
//!
//! | AR | 0° | 15° | 30° | 45° | the strips' sum at 45° |
//! |---|---|---|---|---|---|
//! | 2 | 0.732 | 0.677 | 0.650 | 0.689 | + 0.48 |
//! | 4 | 0.840 | 0.795 | 1.046 | 1.856 | + 2.56 |
//! | 8 | 0.907 | 1.311 | 3.472 | 8.583 | + 12.09 |
//!
//! Unswept it is the section's within 10% at aspect ratio 8. At 64 it is 0.990 of
//! the lattice's section, `(1 − 1/N²) π/4`, for 4, 8 and 16 vortices alike. At small aspect ratios a sweep first lowers it. At
//! large ones the heaving sections decide, and the uniform strips tell too much:
//! 1.6 times the gain at aspect ratio 8 and 45°, 1.08 times at 64, since the wake
//! of a lift that changes along the span works against the change.

use std::f64::consts::FRAC_PI_4;
use std::path::Path;

use volar_aero::{
    OperatingPoint, force_derivatives, moment_derivatives, references, solve, stability_rates,
    vinfab,
};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;

const C_T: f64 = 0.2;

/// `(CL_α, −Cm_q)` of a tail of aspect ratio `ar`, swept `sweep_deg`, with its
/// own area and chord, about its mean chord's quarter point; `nc`
/// chordwise vortices.
fn tail(ar: f64, sweep_deg: f64, nc: usize) -> (f64, f64) {
    let b = ar * C_T;
    let tan = sweep_deg.to_radians().tan();
    let x_t = -C_T / 4.0 - b / 4.0 * tan;
    let x_tip = x_t + b / 2.0 * tan;
    let text = format!(
        "T\n0.0\n0 0 0.0\n{} {C_T} {b}\n0.0 0.0 0.0\n\
         SURFACE\nTail\n{nc} 0.0 12 -2.0\nYDUPLICATE\n0.0\nSECTION\n{x_t} 0.0 0.0 {C_T} 0.0\nSECTION\n{x_tip} {} 0.0 {C_T} 0.0\n",
        b * C_T,
        b / 2.0
    );
    let f = parse_avl(&text).unwrap();
    let mesh = Mesh::from_avl(&f, Path::new("."), false).unwrap();
    let op = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![],
        mach: 0.0,
        xyz_ref: f.header.xyz_ref,
        cdref: 0.0,
    };
    let s = solve(&f, &mesh, &op, &[]).unwrap();
    let rates = stability_rates(Vec3::ZERO, 0.0, -1.0);
    let (refs, v) = (references(&f.header), vinfab(0.0, 0.0));
    let fd = force_derivatives(&s.totals, &v, &rates, refs);
    let md = moment_derivatives(&s.totals, &v, &rates, 0.0, -1.0, refs);
    (fd.cl.alpha, -md.cm.q)
}

/// What strips with a uniform load add to `−Cm_q` in a sweep.
fn heaving(cla: f64, ar: f64, sweep_deg: f64) -> f64 {
    2.0 * cla * (ar * sweep_deg.to_radians().tan()).powi(2) / 48.0
}

#[test]
fn own_damping_against_sweep_and_aspect_ratio() {
    const SWEEPS: [f64; 4] = [0.0, 15.0, 30.0, 45.0];
    let want = [
        (2.0, [0.7319, 0.6774, 0.6505, 0.6891]),
        (4.0, [0.8400, 0.7949, 1.0460, 1.8555]),
        (8.0, [0.9072, 1.3111, 3.4717, 8.5833]),
    ];
    for (ar, values) in want {
        let got = SWEEPS.map(|sweep| {
            let (cla, own) = tail(ar, sweep, 8);
            let (own, strips) = (own / FRAC_PI_4, heaving(cla, ar, sweep) / FRAC_PI_4);
            println!("AR {ar} sweep {sweep}: CL_a {cla:.4}, own damping {own:.4} of pi/4, strips + {strips:.4}");
            (own, strips)
        });
        for ((own, strips), want) in got.iter().zip(values) {
            assert!((own - want).abs() < 1e-4, "{own} for {want} at AR {ar}");
            // The uniform strips' sum is never too small.
            assert!(own - got[0].0 <= *strips, "{own} at AR {ar}");
        }
        // The row's band, unswept at aspect ratio 8; less at the others.
        assert_eq!((got[0].0 - 1.0).abs() < 0.10, ar == 8.0);
    }
    // T2124's number for the tail of aspect ratio 4 swept 30 degrees.
    let (cla, own) = tail(4.0, 30.0, 8);
    assert!((own / (2.0 * cla) - 0.1214).abs() < 1e-4);
}

#[test]
fn a_long_tail_is_the_section() {
    // The span's loss is one factor, whatever the vortices along the chord.
    for nc in [4_u8, 8, 16] {
        let section = (1.0 - 1.0 / f64::from(nc).powi(2)) * FRAC_PI_4;
        let (_, own) = tail(64.0, 0.0, usize::from(nc));
        let of = own / section;
        println!("{nc} vortices along the chord: {of:.4} of the section's");
        assert!((of - 0.9897).abs() < 5e-4, "{of}");
    }
    let (cla, own) = tail(64.0, 45.0, 8);
    let gain = heaving(cla, 64.0, 45.0) / (own - FRAC_PI_4);
    println!("AR 64 sweep 45: the strips' sum {gain:.4} times the gain");
    assert!((gain - 1.0845).abs() < 1e-3, "{gain}");
}
