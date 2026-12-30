//! T478: a 3D wing in a closed rectangular tunnel. AVL has one image
//! plane per axis, so the tunnel is built from explicit image wings, as
//! in T437: the wing (elliptic, AR 6, span 2, incidence 2°, 8 intervals
//! per half, 2 chordwise vortices, y symmetry) and copies at `(jB, kH)`
//! for |j| ≤ J, |k| ≤ K with incidence `(−1)^k` · 2° (walls at y = ±B/2
//! and z = ±H/2), all in one `COMPONENT`, at α = 0. Tunnels: span/width
//! 0.5 and 0.75 in a square tunnel, and 0.5 with H/B 0.7.
//!
//! Against two estimates of the lift gain over free air:
//! - Glauert's small-wing correction `Δα = δ (S/C) CL`
//!   ([`rect_tunnel_delta`]: δ = 0.1368 square, 0.1190 at H/B 0.7, from
//!   the image lattice in closed form), so the lift grows by
//!   `1/(1 − δ (S/C) CL_α)`; and the same sum over the truncated image
//!   set AVL has;
//! - the lifting line with the same images' downwash at the Pistolesi
//!   point (as T437).
//!
//! Findings:
//! - The lattice's gain is within 2% of the lifting line with the same
//!   images at span/width 0.5 and 3.5% above it at 0.75 (2x2 and 3x3
//!   image sets).
//! - Against the small-wing δ over the same images, the gain is 0% to 10%
//!   higher at span/width 0.5 (the row's 10%), but 19% to 30% higher at
//!   0.75: a wing whose tips approach the side walls sees more of their
//!   upwash than a small wing at the centre, which Glauert's tables give
//!   as a δ growing with span. The small-wing δ is a fair estimate only up
//!   to about half the tunnel width.
//! - The image sum converges slowly and alternates with the number of
//!   image rows (the rows alternate in sign, the columns are a
//!   conditionally convergent dipole lattice): 1x1, 2x2, 3x3 images give
//!   gains of 3.41%, 2.67%, 3.21% at span/width 0.5 against 2.76% for
//!   the infinite tunnel's small-wing estimate. Comparing like with like
//!   (the same image set in every estimate) removes that.

use std::f64::consts::PI;

use volar_theory::analytic::{lifting_line_lift_slope, rect_tunnel_delta};

mod tunnel_images;
use tunnel_images::{AR, ellipse, lift, lifting_line_gain, text};

fn delta_trunc(b: f64, h: f64, cols: i32, rows: i32) -> f64 {
    let mut s = 0.0;
    for j in -cols..=cols {
        for k in -rows..=rows {
            if j == 0 && k == 0 {
                continue;
            }
            let (y, z) = (f64::from(j) * b, f64::from(k) * h);
            let r2 = y * y + z * z;
            let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
            s += sign * (y * y - z * z) / (r2 * r2);
        }
    }
    b * h / (8.0 * PI) * s
}

/// `(lattice gain, lifting-line gain, small-wing gain over the same
/// images)` at span/width `ratio`, H/B `hb`, `n`x`n` images.
fn gains(free: f64, ratio: f64, hb: f64, n: i32) -> (f64, f64, f64) {
    let cla = lifting_line_lift_slope(ellipse, AR, 30);
    let area = 4.0 / AR;
    let b = 2.0 / ratio;
    let h = b * hb;
    let gain = lift(&text(b, h, n, n, 8, 2)) / free - 1.0;
    let small = 1.0 / (1.0 - delta_trunc(b, h, n, n) * area / (b * h) * cla) - 1.0;
    (
        gain,
        lifting_line_gain(b, h, n, &vec![1.0; n as usize + 1], 401),
        small,
    )
}

fn check(ratio: f64, hb: f64, ll: [f64; 2], small: [f64; 2]) {
    let free = lift(&text(4.0, 4.0, 0, 0, 8, 2));
    let mut last = Vec::new();
    for n in [1, 2, 3] {
        let (g, l, sm) = gains(free, ratio, hb, n);
        println!(
            "span/width {ratio} H/B {hb} images {n}x{n}: gain {g:.4e}, / lifting line {:.4}, / small wing {:.4}",
            g / l,
            g / sm
        );
        if n > 1 {
            assert!(
                (ll[0]..ll[1]).contains(&(g / l)),
                "{ratio} {hb} {n}: {}",
                g / l
            );
            assert!(
                (small[0]..small[1]).contains(&(g / sm)),
                "{ratio} {hb} {n}: {}",
                g / sm
            );
        }
        last.push(g);
    }
    // Alternation with the number of image rows.
    assert!(last[0] > last[1] && last[2] > last[1], "{last:?}");
}

#[test]
fn half_span_square_tunnel() {
    check(0.5, 1.0, [0.98, 0.99], [1.0, 1.10]);
}

#[test]
fn three_quarter_span_square_tunnel() {
    check(0.75, 1.0, [1.02, 1.04], [1.15, 1.35]);
}

#[test]
fn half_span_low_tunnel() {
    check(0.5, 0.7, [0.98, 1.0], [1.0, 1.03]);
}

#[test]
fn glauert_delta_values() {
    let (sq, low) = (rect_tunnel_delta(4.0, 4.0), rect_tunnel_delta(4.0, 2.8));
    let area = 4.0 / AR;
    let cla = lifting_line_lift_slope(ellipse, AR, 30);
    let gain = 1.0 / (1.0 - sq * area / 16.0 * cla) - 1.0;
    println!(
        "delta square {sq:.4}, H/B 0.7 {low:.4}; small-wing gain at span/width 0.5 {gain:.4e}"
    );
    assert!((sq - 0.1368).abs() < 1e-4 && (low - 0.1190).abs() < 1e-4);
    assert!((gain - 0.0276).abs() < 1e-4, "{gain}");
}
