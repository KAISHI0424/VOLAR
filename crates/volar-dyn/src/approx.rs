//! Classical approximations of the five rigid-body modes from SYSMAT's (or
//! APPMAT's) state matrix, after Etkin and Reid, *Dynamics of Flight:
//! Stability and Control*, 3rd ed., sections 6.3 and 6.4. Not in AVL. They
//! show which terms set each mode: the short period from the `w`, `q`
//! block alone, the phugoid from the `u`, `theta` block with the fast
//! states in quasi-steady balance (Etkin's "reduced" phugoid), the roll
//! mode from roll damping alone, the spiral from the two lowest
//! coefficients of the lateral characteristic polynomial and the Dutch
//! roll from the `v`, `r` block.

use crate::eigen::Eigenvalue;
use crate::sysmat::{NSYS, je};
use volar_math::Portable;

/// The approximate eigenvalues of the five modes. A pair holds the root
/// with the larger real part, or the positive imaginary part, first.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Approximations {
    /// Roots of the `w`, `q` block.
    pub short_period: [Eigenvalue; 2],
    /// Roots of the `u`, `theta` block with `w` and `q` quasi-steady
    /// (`A_ss - A_sf A_ff^-1 A_fs`).
    pub phugoid: [Eigenvalue; 2],
    /// The same with the fast states' lag to first order (T3779): roots of
    /// `(I + A_sf A_ff^-2 A_fs)^-1 (A_ss - A_sf A_ff^-1 A_fs)`. The pitch rate
    /// comes late by the change of alpha on the curved path and by the inertia
    /// in pitch, which takes much of the phugoid's damping (T3025).
    pub phugoid_with_lag: [Eigenvalue; 2],
    /// `A(p, p)`: roll damping alone.
    pub roll: Eigenvalue,
    /// `-c0 / c1` of the lateral characteristic polynomial
    /// `s^4 + c3 s^3 + c2 s^2 + c1 s + c0` of the `v`, `p`, `r`, `phi`
    /// block: its smallest root when the others are much larger.
    pub spiral: Eigenvalue,
    /// Roots of the `v`, `r` block.
    pub dutch_roll: [Eigenvalue; 2],
    /// The same with the airplane's roll (T3783): `p` follows the sideslip, the
    /// yaw rate and the bank with its lag to first order, as `w` and `q` do in
    /// `phugoid_with_lag`. Of the three roots of
    /// `(I + A_sp A_ps / A_pp^2)^-1 (A_ss - A_sp A_ps / A_pp)`, `s` for `v`, `r`
    /// and `phi`, the two besides the spiral: the real root beside a pair, or
    /// the one of three nearest zero.
    pub dutch_roll_with_roll: [Eigenvalue; 2],
}

/// The roots of `s^2 - trace s + det`: a complex pair (positive imaginary
/// part first) or two real roots (larger first). The real pair is
/// computed without cancellation.
#[must_use]
pub fn quadratic_roots(trace: f64, det: f64) -> [Eigenvalue; 2] {
    let half = 0.5 * trace;
    let disc = half * half - det;
    if disc < 0.0 {
        let im = (-disc).sqrt();
        [
            Eigenvalue { re: half, im },
            Eigenvalue { re: half, im: -im },
        ]
    } else {
        let s = disc.sqrt();
        let big = if half >= 0.0 { half + s } else { half - s };
        let small = if big == 0.0 { 0.0 } else { det / big };
        let (hi, lo) = if big >= small {
            (big, small)
        } else {
            (small, big)
        };
        [
            Eigenvalue { re: hi, im: 0.0 },
            Eigenvalue { re: lo, im: 0.0 },
        ]
    }
}

/// The roots of a 2 by 2 matrix.
fn roots2(m: [[f64; 2]; 2]) -> [Eigenvalue; 2] {
    quadratic_roots(m[0][0] + m[1][1], m[0][0] * m[1][1] - m[0][1] * m[1][0])
}

/// The roots of `s^3 + c2 s^2 + c1 s + c0` but one: the complex pair, or of three
/// real roots the two farther from zero, larger first.
fn cubic_pair([c0, c1, c2]: [f64; 3]) -> [Eigenvalue; 2] {
    // From beyond the outermost root on the side of the inflection point where
    // it lies, Newton's steps go to it without passing it.
    let value = |s: f64| ((s + c2) * s + c1) * s + c0;
    let middle = -c2 / 3.0;
    let at_middle = value(middle);
    // The depressed cubic t^3 + p t + q: |t| <= 1 + max(|p|, |q|).
    let far = 1.0 + (c1 - c2 * c2 / 3.0).abs().max(at_middle.abs());
    let mut root = if at_middle > 0.0 {
        middle - far
    } else if at_middle < 0.0 {
        middle + far
    } else {
        middle
    };
    for _ in 0..500 {
        let step = value(root) / ((3.0 * root + 2.0 * c2) * root + c1);
        let next = root - step;
        // The last step is rounding, back or none.
        if next == root || (next > root) != (at_middle > 0.0) || !next.is_finite() {
            break;
        }
        root = next;
    }
    let b = c2 + root;
    let [x, y] = quadratic_roots(-b, c1 + root * b);
    if x.im != 0.0 {
        return [x, y];
    }
    let mut real = [root, x.re, y.re];
    real.sort_by(|s, t| t.abs().total_cmp(&s.abs()));
    let e = |re| Eigenvalue { re, im: 0.0 };
    [e(real[0].max(real[1])), e(real[0].min(real[1]))]
}

/// The Dutch roll with the roll rate eliminated to first order in its lag.
fn dutch_roll_with_roll(a: &[[f64; NSYS]; NSYS]) -> [Eigenvalue; 2] {
    let p = je::P;
    let slow = [je::V, je::R, je::PH];
    let from_p = slow.map(|i| a[i][p]);
    let to_p = slow.map(|j| a[p][j] / a[p][p]);
    let reduced: [[f64; 3]; 3] =
        std::array::from_fn(|i| std::array::from_fn(|j| a[slow[i]][slow[j]] - from_p[i] * to_p[j]));
    // (I + from_p to_p / A_pp)^-1 = I - from_p to_p / (A_pp + to_p . from_p)
    let size = a[p][p] + (0..3).map(|k| to_p[k] * from_p[k]).sum::<f64>();
    let m: [[f64; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let along: f64 = (0..3).map(|k| to_p[k] * reduced[k][j]).sum();
            reduced[i][j] - from_p[i] * along / size
        })
    });
    let minor = |i: usize, j: usize| m[i][i] * m[j][j] - m[i][j] * m[j][i];
    let det = m[0][0] * minor(1, 2) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let trace = m[0][0] + m[1][1] + m[2][2];
    cubic_pair([-det, minor(0, 1) + minor(0, 2) + minor(1, 2), -trace])
}

/// The coefficients `[c0, c1, c2, c3]` of the characteristic polynomial
/// `s^4 + c3 s^3 + c2 s^2 + c1 s + c0` of a 4 by 4 matrix
/// (Faddeev-LeVerrier).
#[must_use]
pub fn char_poly4(m: &[[f64; 4]; 4]) -> [f64; 4] {
    let mul = |x: &[[f64; 4]; 4], y: &[[f64; 4]; 4]| -> [[f64; 4]; 4] {
        std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| x[i][k] * y[k][j]).sum()))
    };
    let trace = |x: &[[f64; 4]; 4]| (0..4).map(|i| x[i][i]).sum::<f64>();
    let mut c = [0.0; 5];
    c[4] = 1.0;
    let mut mk = [[0.0; 4]; 4];
    for k in 1..=4 {
        // M_k = A M_{k-1} + c_{n-k+1} I, c_{n-k} = -tr(A M_k) / k.
        let mut next = mul(m, &mk);
        for (i, row) in next.iter_mut().enumerate() {
            row[i] += c[5 - k];
        }
        mk = next;
        #[allow(clippy::cast_precision_loss)]
        let ck = -trace(&mul(m, &mk)) / k as f64;
        c[4 - k] = ck;
    }
    [c[0], c[1], c[2], c[3]]
}

/// Etkin's approximations of the five modes of the state matrix `a` (state
/// order of [`je`]). A singular `w`, `q` block gives non-finite phugoid
/// roots.
#[must_use]
pub fn mode_approximations(a: &[[f64; NSYS]; NSYS]) -> Approximations {
    let (u, w, q, th) = (je::U, je::W, je::Q, je::TH);
    let (v, p, r, ph) = (je::V, je::P, je::R, je::PH);
    let short_period = roots2([[a[w][w], a[w][q]], [a[q][w], a[q][q]]]);
    // Fast states w, q quasi-steady: A_ss - A_sf A_ff^-1 A_fs.
    let det_f = a[w][w] * a[q][q] - a[w][q] * a[q][w];
    let inv_f = [
        [a[q][q] / det_f, -a[w][q] / det_f],
        [-a[q][w] / det_f, a[w][w] / det_f],
    ];
    let slow = [u, th];
    let fast = [w, q];
    // `to - A_sf M A_fs` for a 2 by 2 `M` of the fast states.
    let less = |to: [[f64; 2]; 2], m: &[[f64; 2]; 2]| -> [[f64; 2]; 2] {
        std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let mut x = to[i][j];
                for k in 0..2 {
                    for l in 0..2 {
                        x -= a[slow[i]][fast[k]] * m[k][l] * a[fast[l]][slow[j]];
                    }
                }
                x
            })
        })
    };
    let reduced = less(slow.map(|i| slow.map(|j| a[i][j])), &inv_f);
    let phugoid = roots2(reduced);
    // The next term of `A_sf (s I - A_ff)^-1 A_fs` in s: `-s A_sf A_ff^-2 A_fs`
    // goes to the left side, `s (I + A_sf A_ff^-2 A_fs) x = reduced x`.
    let inv_f2: [[f64; 2]; 2] = std::array::from_fn(|i| {
        std::array::from_fn(|j| -(inv_f[i][0] * inv_f[0][j] + inv_f[i][1] * inv_f[1][j]))
    });
    let n = less([[1.0, 0.0], [0.0, 1.0]], &inv_f2);
    let det_n = n[0][0] * n[1][1] - n[0][1] * n[1][0];
    let phugoid_with_lag = roots2(std::array::from_fn(|j| {
        [
            (n[1][1] * reduced[0][j] - n[0][1] * reduced[1][j]) / det_n,
            (n[0][0] * reduced[1][j] - n[1][0] * reduced[0][j]) / det_n,
        ]
    }));
    let lat = [v, p, r, ph];
    let m: [[f64; 4]; 4] = std::array::from_fn(|i| std::array::from_fn(|j| a[lat[i]][lat[j]]));
    let c = char_poly4(&m);
    Approximations {
        short_period,
        phugoid,
        phugoid_with_lag,
        roll: Eigenvalue {
            re: a[p][p],
            im: 0.0,
        },
        spiral: Eigenvalue {
            re: -c[0] / c[1],
            im: 0.0,
        },
        dutch_roll: roots2([[a[v][v], a[v][r]], [a[r][v], a[r][r]]]),
        dutch_roll_with_roll: dutch_roll_with_roll(a),
    }
}

/// The approximation of a named mode whose full-system eigenvalue is
/// `full`: for a pair, the root nearest `full`. A washout filter's own mode
/// has none, and is given as it is.
#[must_use]
pub fn approximation_of(
    ap: &Approximations,
    name: crate::names::ModeName,
    full: Eigenvalue,
) -> Eigenvalue {
    use crate::names::ModeName;
    let near = |c: &[Eigenvalue; 2]| {
        let d = |e: &Eigenvalue| (e.re - full.re).phypot(e.im - full.im);
        if d(&c[1]) < d(&c[0]) { c[1] } else { c[0] }
    };
    match name {
        ModeName::ShortPeriod => near(&ap.short_period),
        ModeName::Phugoid => near(&ap.phugoid),
        ModeName::Roll => ap.roll,
        ModeName::Spiral => ap.spiral,
        ModeName::DutchRoll => near(&ap.dutch_roll),
        // The two real roots that it takes the place of.
        ModeName::RollSpiral => near(&[ap.roll, ap.spiral]),
        ModeName::Filter | ModeName::Servo => full,
    }
}

/// The nearer form of a named mode that counts a coupling the textbook's leaves
/// out: the phugoid with the lag (T3779), the Dutch roll with the roll (T3783);
/// `None` for the others.
#[must_use]
pub fn nearer_form_of(
    ap: &Approximations,
    name: crate::names::ModeName,
    full: Eigenvalue,
) -> Option<Eigenvalue> {
    use crate::names::ModeName;
    let coupled = Approximations {
        phugoid: ap.phugoid_with_lag,
        dutch_roll: ap.dutch_roll_with_roll,
        ..*ap
    };
    matches!(name, ModeName::Phugoid | ModeName::DutchRoll)
        .then(|| approximation_of(&coupled, name, full))
}

/// How far the approximation `a` is from the eigenvalue `full`, over the size
/// of `full`.
#[must_use]
pub fn off_by(a: Eigenvalue, full: Eigenvalue) -> f64 {
    (a.re - full.re).phypot(a.im - full.im) / full.re.phypot(full.im)
}

/// `modes` and their `infos` in the order given, but for a name that two or more
/// oscillations go by, as in a steady sideslip: the one that the name's closed
/// form in the system `a` is nearest to comes first of them (T3796), so that who
/// takes the first of a name stays on the same motion there. That form is
/// [`nearer_form_of`]'s where the name has one.
///
/// # Panics
/// When `modes` and `infos` differ in length.
#[must_use]
pub fn nearest_first(
    modes: Vec<crate::eigen::Mode>,
    infos: Vec<crate::names::ModeInfo>,
    a: &[[f64; NSYS]; NSYS],
) -> (Vec<crate::eigen::Mode>, Vec<crate::names::ModeInfo>) {
    assert_eq!(modes.len(), infos.len(), "one info per mode");
    let ap = mode_approximations(a);
    let off = |k: usize| {
        let (name, full) = (infos[k].name, modes[k].value);
        let form = nearer_form_of(&ap, name, full);
        off_by(
            form.unwrap_or_else(|| approximation_of(&ap, name, full)),
            full,
        )
    };
    let mut order: Vec<usize> = (0..modes.len()).collect();
    for name in infos.iter().map(|i| i.name).filter(|n| n.is_airplanes()) {
        let turning = |&k: &usize| infos[k].name == name && modes[k].value.im > 0.0;
        let all: Vec<usize> = (0..modes.len()).filter(turning).collect();
        let nearest = all.iter().min_by(|&&a, &&b| off(a).total_cmp(&off(b)));
        let first = order.iter().position(|&k| infos[k].name == name);
        if let (true, Some(&k), Some(first)) = (all.len() > 1, nearest, first) {
            order.retain(|&o| o != k);
            order.insert(first, k);
        }
    }
    let modes = order.iter().map(|&k| modes[k].clone()).collect();
    (modes, order.iter().map(|&k| infos[k]).collect())
}

/// A run case's modes next to their approximations, for people: one line
/// per mode with its name, the full system's eigenvalue, the
/// approximation ([`approximation_of`]) and their distance relative to
/// the full eigenvalue's size. Laid out as
/// [`crate::listing::mode_summary`]. Not in AVL.
///
/// # Panics
/// When `modes` and `infos` differ in length.
#[must_use]
pub fn approximation_summary(
    ir: usize,
    title: &str,
    modes: &[crate::eigen::Mode],
    infos: &[crate::names::ModeInfo],
    ap: &Approximations,
) -> String {
    assert_eq!(modes.len(), infos.len(), "one info per mode");
    let mut out = format!(" Run case {ir}: {title}\n");
    out.push_str(&format!(
        "   {:<13}{:>12}{:>12}{:>12}{:>12}{:>12}\n",
        "mode", "real", "imag", "approx real", "approx imag", "distance"
    ));
    for (m, i) in modes.iter().zip(infos) {
        let full = m.value;
        let a = approximation_of(ap, i.name, full);
        let d = off_by(a, full);
        out.push_str(&format!(
            "   {:<13}{:>12.4e}{:>12.4e}{:>12.4e}{:>12.4e}{:>12.4e}\n",
            i.name.label(),
            full.re,
            full.im,
            a.re,
            a.im,
            d
        ));
    }
    out
}
