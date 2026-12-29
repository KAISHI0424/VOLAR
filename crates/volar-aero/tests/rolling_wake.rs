//! T3405: how far the lattice's wake, straight behind the wing, is from the
//! wake of a wing in a steady roll, which is a helix: the wing turns by p x/V
//! while the wake runs the distance x. The downwash of both on a flat wing
//! with an elliptic load and with a rolling one (the first two terms of
//! Glauert's series), from Biot and Savart's law along the trailing vortices,
//! at the rates that `volar_aero::autorotation` looks at. The numbers stand in
//! docs/stall.md, "The rate a dropped wing settles at".

use volar_aero::autorotation::RATE_LIMIT;

/// Strips over the span, by equal steps of the angle in y = -cos(angle).
const STRIPS: usize = 60;
/// Straight pieces of a trailing vortex.
const PIECES: usize = 1600;
/// The wake's length in half spans.
const LENGTH: f64 = 26.0;

/// A strip's middle, its width and its load, on the span from -1 to 1.
fn strips(load: fn(f64) -> f64) -> Vec<[f64; 3]> {
    let step = std::f64::consts::PI / STRIPS as f64;
    (0..STRIPS)
        .map(|k| {
            let (a, b) = (step * k as f64, step * (k + 1) as f64);
            let mid = (a + b) / 2.0;
            [-mid.cos(), a.cos() - b.cos(), load(mid)]
        })
        .collect()
}

/// The upward velocity at (0, `y`, 0) from a vortex of unit strength that
/// leaves the wing at (0, `from`, 0) and turns by `rate` in every half span.
fn trailing(from: f64, y: f64, rate: f64) -> f64 {
    let point = |k: usize| {
        // Fine at the wing, coarse far behind.
        let x = (9.5 * k as f64 / PIECES as f64).exp_m1() / 9.5_f64.exp_m1() * LENGTH;
        let turn = rate * x;
        [x, from * turn.cos() - y, from * turn.sin()]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut up = 0.0;
    let mut r1 = point(0);
    for k in 1..=PIECES {
        let r2 = point(k);
        let cross = [
            r1[1] * r2[2] - r1[2] * r2[1],
            r1[2] * r2[0] - r1[0] * r2[2],
            r1[0] * r2[1] - r1[1] * r2[0],
        ];
        let along = [r2[0] - r1[0], r2[1] - r1[1], r2[2] - r1[2]];
        let (n1, n2) = (dot(r1, r1).sqrt(), dot(r2, r2).sqrt());
        up += cross[2] * (dot(r1, along) / n1 - dot(r2, along) / n2) / dot(cross, cross);
        r1 = r2;
    }
    up / (4.0 * std::f64::consts::PI)
}

/// The downwash at every strip.
fn downwash(strips: &[[f64; 3]], rate: f64) -> Vec<f64> {
    let step = std::f64::consts::PI / STRIPS as f64;
    let shed = |j: usize| {
        let load = |k: Option<usize>| k.and_then(|k| strips.get(k)).map_or(0.0, |s| s[2]);
        load(Some(j)) - load(j.checked_sub(1))
    };
    strips
        .iter()
        .map(|s| {
            let at = |j: usize| -(step * j as f64).cos();
            -(0..=STRIPS)
                .map(|j| shed(j) * trailing(at(j), s[0], rate))
                .sum::<f64>()
        })
        .collect()
}

#[test]
fn a_straight_wake_stands_for_a_rolling_wings() {
    let elliptic: fn(f64) -> f64 = f64::sin;
    let rolling: fn(f64) -> f64 = |t| (2.0 * t).sin();
    for (what, load, at_limit, at_a_fifth) in [
        ("elliptic", elliptic, 0.023, 0.012),
        ("rolling", rolling, -0.042, -0.007),
    ] {
        let strips = strips(load);
        // The mean by the load: what the wake takes from the wing's power.
        let mean = |w: &[f64]| -> f64 {
            let of = |(s, w): (&[f64; 3], &f64)| s[1] * s[2] * w;
            strips.iter().zip(w).map(of).sum()
        };
        let straight = downwash(&strips, 0.0);
        // Glauert: the load sin(n t) of the half span 1 has the downwash
        // n sin(n t) / (4 sin t), so the mean is n pi / 8.
        let n = if what == "elliptic" { 1.0 } else { 2.0 };
        let theory = n * std::f64::consts::PI / 8.0;
        assert!(
            (mean(&straight) / theory - 1.0).abs() < 2e-3,
            "{what}: {} {theory}",
            mean(&straight)
        );
        let change = |w: &[f64]| mean(w) / mean(&straight) - 1.0;
        let turned = downwash(&strips, RATE_LIMIT);
        let slower = downwash(&strips, 0.2);
        for (rate, w, want) in [(RATE_LIMIT, &turned, at_limit), (0.2, &slower, at_a_fifth)] {
            let got = change(w);
            println!("{what} {rate}: {got:.4}");
            assert!((got - want).abs() < 0.002, "{what} at {rate}: {got}");
        }
        // The mirrored roll has the same change.
        let mirrored = change(&downwash(&strips, -RATE_LIMIT));
        assert!((mirrored - change(&turned)).abs() < 1e-12, "{what}");
        // The worst strip but for the outer 3 % of each half, over the
        // largest downwash.
        let inner = || (0..STRIPS).filter(|&k| strips[k][0].abs() < 0.97);
        let most = inner().fold(0.0_f64, |m, k| m.max(straight[k].abs()));
        let worst = inner().fold(0.0_f64, |m, k| m.max((turned[k] - straight[k]).abs()));
        println!("{what}: worst {:.4}", worst / most);
        assert!(worst < 0.08 * most, "{what}: {}", worst / most);
    }
}
