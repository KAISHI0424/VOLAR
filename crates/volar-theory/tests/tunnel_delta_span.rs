//! T2005: Glauert's boundary-correction factor δ of a wing that is not small
//! against its closed rectangular tunnel. The wing is T478's (elliptic, AR 6),
//! the tunnels a square one and one with H/B 0.7.
//!
//! - The lifting line with the images' downwash summed to convergence (6
//!   columns either way; rows up to 9, the last two weighted 3/4 and 1/4,
//!   which takes the alternation of the partial sums out) gives a lift gain
//!   `g`, and with `Δα = δ (S/C) CL` an effective
//!   `δ = (1 − 1/(1 + g)) C / (S CL_α)`.
//! - AVL's lattice is solved with 3x3 images and its gain scaled by the lifting
//!   line's converged gain over that with the same 3x3 images.
//!
//! Findings:
//! - δ tends to the small wing's ([`rect_tunnel_delta`]) as the span goes to
//!   zero: 0.35% above it at span/width 0.02, 0.8% at 0.05 in the square
//!   tunnel, linear in the span because the images' upwash is taken half a
//!   chord behind the quarter-chord line (the streamlines' curvature).
//! - In the square tunnel it grows with the span, slowly at first: 5% at
//!   span/width 0.3, 10% at 0.5, 24% at 0.8. In the low tunnel it stays 2 to
//!   4% above the small wing's up to 0.7 and is 7% above at 0.8: the floor's and
//!   the ceiling's upwash is less at the tips, the side walls' more.
//! - The lattice's gain read with the lifting line's slope gives a δ within 5%
//!   of the lifting line's, 4% below it for small spans and 5% above at 0.8.
//!   Most of that is the slope: AR 6 has 4.50 per radian on the lattice, 4.71
//!   on the lifting line. Read with its own slope the lattice's δ is 0.1%
//!   above the lifting line's at span/width 0.1, 1.1 to 1.3% at 0.3, 3.1 to 3.5%
//!   at 0.5 and 9 to 10% at 0.8, where the walls' upwash changes along the
//!   tips' chords, which one control point per section does not see.

mod tunnel_images;
use tunnel_images::{AR, ellipse, lift, lifting_line_gain, text};
use volar_theory::analytic::{lifting_line_lift_slope, rect_tunnel_delta};

/// The weights of rows 0 to 9 of the converged sum.
const ROWS: [f64; 10] = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.75, 0.25];

/// The lift gain of a wing with span/width `ratio` in a tunnel `hb` times as
/// high as wide, all images counted.
fn whole(ratio: f64, hb: f64) -> f64 {
    let b = 2.0 / ratio;
    lifting_line_gain(b, b * hb, 6, &ROWS, 101)
}

/// The lifting line's lift slope of the wing, per radian.
fn line_slope() -> f64 {
    lifting_line_lift_slope(ellipse, AR, 30)
}

/// The δ that a lift gain `g` of a wing with the free lift slope `slope`
/// stands for, over the small wing's.
fn of_small(g: f64, slope: f64, (ratio, hb): (f64, f64)) -> f64 {
    let b = 2.0 / ratio;
    let (section, area) = (b * b * hb, 4.0 / AR);
    (1.0 - 1.0 / (1.0 + g)) * section / (area * slope) / rect_tunnel_delta(b, b * hb)
}

/// The converged sum is one: more columns and rows change δ by 3e-4 at most;
/// it tends to the closed form for a small wing.
#[test]
fn delta_of_a_vanishing_wing() {
    for hb in [1.0, 0.7] {
        let mut last = f64::INFINITY;
        for ratio in [0.1, 0.05, 0.02] {
            let delta = of_small(whole(ratio, hb), line_slope(), (ratio, hb));
            println!("span/width {ratio} H/B {hb}: δ / small wing's {delta:.5}");
            assert!(delta > 1.0 && delta < last, "{delta}");
            last = delta;
        }
        assert!(last < 1.006, "{last}");
    }
    let b = 2.0 / 0.8;
    let mut rows = [1.0; 18];
    (rows[16], rows[17]) = (0.75, 0.25);
    let more = lifting_line_gain(b, b, 12, &rows, 101);
    let [a, b] = [whole(0.8, 1.0), more].map(|g| of_small(g, line_slope(), (0.8, 1.0)));
    assert!((a - b).abs() < 3e-4, "{a} {b}");
}

/// The lifting line's δ over the small wing's, and the lattice's over the
/// lifting line's: with the lifting line's slope, and with its own.
fn check(hb: f64, want: [[f64; 3]; 5]) {
    let free = lift(&text(4.0, 4.0, 0, 0, 8, 2));
    // `lift` is one half wing's, over the whole wing's area.
    let own = 2.0 * free / 2f64.to_radians();
    assert!((own - 4.501).abs() < 1e-3, "{own}");
    for (ratio, want) in [0.1, 0.3, 0.5, 0.65, 0.8].into_iter().zip(want) {
        let (b, at) = (2.0 / ratio, (ratio, hb));
        let g = whole(ratio, hb);
        let three = lift(&text(b, b * hb, 3, 3, 8, 2)) / free - 1.0;
        let scaled = three * g / lifting_line_gain(b, b * hb, 3, &[1.0; 4], 101);
        let line = of_small(g, line_slope(), at);
        let lattice = [line_slope(), own].map(|slope| of_small(scaled, slope, at) / line);
        println!(
            "span/width {ratio} H/B {hb}: δ / small wing's {line:.4}, lattice / lifting line \
             {:.4}, with its own slope {:.4}",
            lattice[0], lattice[1]
        );
        assert!((lattice[0] - 1.0).abs() < 0.05, "{lattice:?}");
        for (got, want) in [line, lattice[0], lattice[1]].into_iter().zip(want) {
            assert!((got - want).abs() < 2e-3, "{ratio} {hb}: {got} for {want}");
        }
    }
}

#[test]
fn square_tunnel() {
    check(
        1.0,
        [
            [1.0162, 0.9561, 1.0010],
            [1.0508, 0.9653, 1.0105],
            [1.0963, 0.9844, 1.0306],
            [1.1485, 1.0080, 1.0553],
            [1.2360, 1.0447, 1.0938],
        ],
    );
}

#[test]
fn low_tunnel() {
    check(
        0.7,
        [
            [1.0198, 0.9565, 1.0014],
            [1.0292, 0.9674, 1.0128],
            [1.0219, 0.9886, 1.0350],
            [1.0294, 1.0130, 1.0605],
            [1.0723, 1.0499, 1.0992],
        ],
    );
}
