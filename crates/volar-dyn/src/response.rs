//! Linear time responses of the state-space system (a VOLAR addition; AVL's
//! MODE menu integrates the modes for its plots only): the matrix
//! exponential and the response to a step control input.

use crate::eigen::{EigenError, Eigenvalue, changes, least_damped};
use crate::sysmat::NSYS;
use faer::Mat;
use faer::linalg::solvers::Solve;
use volar_math::Portable;

/// Padé (13, 13) coefficients for the matrix exponential (Higham 2005,
/// "The scaling and squaring method for the matrix exponential revisited").
const PADE13: [f64; 14] = [
    64_764_752_532_480_000.0,
    32_382_376_266_240_000.0,
    7_771_770_303_897_600.0,
    1_187_353_796_428_800.0,
    129_060_195_264_000.0,
    10_559_470_521_600.0,
    670_442_572_800.0,
    33_522_128_640.0,
    1_323_241_920.0,
    40_840_800.0,
    960_960.0,
    16_380.0,
    182.0,
    1.0,
];

/// Largest 1-norm for which Padé (13, 13) needs no scaling (Higham's
/// theta_13).
const THETA13: f64 = 5.371_920_351_148_152;

fn norm1(m: &Mat<f64>) -> f64 {
    (0..m.ncols())
        .map(|j| (0..m.nrows()).map(|i| m[(i, j)].abs()).sum::<f64>())
        .fold(0.0, f64::max)
}

/// The matrix exponential `exp(m)` of a square matrix, by scaling and
/// squaring with a Padé (13, 13) approximant.
///
/// # Panics
/// When `m` is not square.
#[must_use]
pub fn expm(m: &Mat<f64>) -> Mat<f64> {
    let n = m.nrows();
    assert_eq!(n, m.ncols(), "expm needs a square matrix");
    let norm = norm1(m);
    let s = if norm > THETA13 {
        // Exponent of the power of two that brings the norm under theta.
        (norm / THETA13).plog2().ceil().max(0.0) as i32
    } else {
        0
    };
    let a = m * faer::Scale(0.5f64.powi(s));
    let id = Mat::<f64>::identity(n, n);
    let a2 = &a * &a;
    let a4 = &a2 * &a2;
    let a6 = &a2 * &a4;
    let c = &PADE13;
    let u_inner = &a6
        * (&a6 * faer::Scale(c[13]) + &a4 * faer::Scale(c[11]) + &a2 * faer::Scale(c[9]))
        + &a6 * faer::Scale(c[7])
        + &a4 * faer::Scale(c[5])
        + &a2 * faer::Scale(c[3])
        + &id * faer::Scale(c[1]);
    let u = &a * &u_inner;
    let v = &a6 * (&a6 * faer::Scale(c[12]) + &a4 * faer::Scale(c[10]) + &a2 * faer::Scale(c[8]))
        + &a6 * faer::Scale(c[6])
        + &a4 * faer::Scale(c[4])
        + &a2 * faer::Scale(c[2])
        + &id * faer::Scale(c[0]);
    let p = &v + &u;
    let q = &v - &u;
    let mut r = q.partial_piv_lu().solve(&p);
    for _ in 0..s {
        r = &r * &r;
    }
    r
}

/// The state response `x(t)` at each of `times` to a step of the controls
/// `u` (one value per control, the columns of `b`) applied at `t = 0` from
/// `x = 0`: `x(t) = integral_0^t exp(A s) ds B u`, taken from the
/// exponential of the bordered matrix `[[A, B u], [0, 0]] t`. The system is
/// the airplane's or one with more states ([`washed_loop`]).
///
/// # Panics
/// When `b` does not have a row per state or a row's length differs from `u`'s.
#[must_use]
pub fn step_response<const N: usize>(
    a: &[[f64; N]; N],
    b: &[Vec<f64>],
    u: &[f64],
    times: &[f64],
) -> Vec<[f64; N]> {
    assert_eq!(b.len(), N, "b needs one row per state");
    let bu: [f64; N] = std::array::from_fn(|i| {
        assert_eq!(b[i].len(), u.len(), "b row {i} and u differ in length");
        b[i].iter().zip(u).map(|(x, y)| x * y).sum()
    });
    times
        .iter()
        .map(|&t| {
            let m = Mat::<f64>::from_fn(N + 1, N + 1, |i, j| {
                if i == N {
                    0.0
                } else if j == N {
                    bu[i] * t
                } else {
                    a[i][j] * t
                }
            });
            let e = expm(&m);
            std::array::from_fn(|i| e[(i, N)])
        })
        .collect()
}

/// The state response at each of `times` to a control doublet from
/// `x = 0`: `u` for `0 <= t < half`, `-u` for `half <= t < 2 half`, then
/// zero. Superposes step responses: `s(t) - 2 s(t - half) + s(t - 2 half)`,
/// with `s` zero before its step.
///
/// # Panics
/// As [`step_response`].
#[must_use]
pub fn doublet_response<const N: usize>(
    a: &[[f64; N]; N],
    b: &[Vec<f64>],
    u: &[f64],
    half: f64,
    times: &[f64],
) -> Vec<[f64; N]> {
    let step = |t: f64| -> [f64; N] {
        if t <= 0.0 {
            [0.0; N]
        } else {
            step_response(a, b, u, &[t])[0]
        }
    };
    times
        .iter()
        .map(|&t| {
            let (s0, s1, s2) = (step(t), step(t - half), step(t - 2.0 * half));
            std::array::from_fn(|i| s0[i] - 2.0 * s1[i] + s2[i])
        })
        .collect()
}

/// The free response `x(t) = exp(A t) x0` at each of `times` to an initial
/// state perturbation `x0`.
#[must_use]
pub fn initial_response(
    a: &[[f64; NSYS]; NSYS],
    x0: &[f64; NSYS],
    times: &[f64],
) -> Vec<[f64; NSYS]> {
    times
        .iter()
        .map(|&t| {
            let e = expm(&Mat::<f64>::from_fn(NSYS, NSYS, |i, j| a[i][j] * t));
            std::array::from_fn(|i| (0..NSYS).map(|j| e[(i, j)] * x0[j]).sum())
        })
        .collect()
}

/// The real initial state that excites one mode alone (with its conjugate,
/// for an oscillatory mode): `Re(a v)` for the mode's eigenvector `v` and
/// a complex amplitude `a` (its phase picks where in the cycle the motion
/// starts). Its free response ([`initial_response`]) is
/// `Re(a v exp(lambda t))`.
#[must_use]
pub fn mode_initial_state(mode: &crate::eigen::Mode, a: crate::eigen::Complex) -> [f64; NSYS] {
    std::array::from_fn(|i| {
        let v = mode.vector[i];
        a.re * v.re - a.im * v.im
    })
}

/// The exact discrete system of a zero-order hold with sample time `dt`:
/// `Phi = exp(A dt)` and `Gamma = integral_0^dt exp(A s) ds B`, both read
/// from the exponential of `[[A, B], [0, 0]] dt`.
///
/// # Panics
/// When `b` does not have `NSYS` rows of equal length.
#[must_use]
pub fn discretize(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    dt: f64,
) -> ([[f64; NSYS]; NSYS], Vec<Vec<f64>>) {
    assert_eq!(b.len(), NSYS, "b needs one row per state");
    let nc = b[0].len();
    assert!(b.iter().all(|r| r.len() == nc), "b rows differ in length");
    let n = NSYS + nc;
    let m = Mat::<f64>::from_fn(n, n, |i, j| {
        if i >= NSYS {
            0.0
        } else if j < NSYS {
            a[i][j] * dt
        } else {
            b[i][j - NSYS] * dt
        }
    });
    let e = expm(&m);
    let phi = std::array::from_fn(|i| std::array::from_fn(|j| e[(i, j)]));
    let gamma = (0..NSYS)
        .map(|i| (0..nc).map(|j| e[(i, NSYS + j)]).collect())
        .collect();
    (phi, gamma)
}

/// The states at the sample times `0, dt, 2 dt, ...` for a control history
/// held constant over each sample (`us[k]` from `k dt` to `(k + 1) dt`),
/// from `x = 0`: `x(k + 1) = Phi x(k) + Gamma u(k)`. Returns
/// `us.len() + 1` states.
///
/// # Panics
/// As [`discretize`], or when a sample's length differs from `b`'s columns.
#[must_use]
pub fn sampled_response(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    dt: f64,
    us: &[Vec<f64>],
) -> Vec<[f64; NSYS]> {
    let (phi, gamma) = discretize(a, b, dt);
    let mut x = [0.0; NSYS];
    let mut out = vec![x];
    for u in us {
        assert_eq!(u.len(), b[0].len(), "control sample length");
        x = std::array::from_fn(|i| {
            phi[i].iter().zip(&x).map(|(p, v)| p * v).sum::<f64>()
                + gamma[i].iter().zip(u).map(|(g, c)| g * c).sum::<f64>()
        });
        out.push(x);
    }
    out
}

/// Why [`input_response`] refuses a history.
#[derive(Debug, Clone, PartialEq)]
pub enum InputError {
    /// Fewer than two sample times.
    TooFew(usize),
    /// The numbers of times and input samples differ.
    Lengths {
        /// Number of times.
        times: usize,
        /// Number of input samples.
        inputs: usize,
    },
    /// The first step `times[1] - times[0]` is not positive.
    NotIncreasing(f64),
    /// The sample times are not evenly spaced: time `index` (0-based) is
    /// not `times[0] + index * dt` to 1e-9 of `dt`.
    Uneven {
        /// The first time out of place.
        index: usize,
        /// The time found there.
        found: f64,
        /// The time expected there.
        expected: f64,
    },
}

impl std::fmt::Display for InputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooFew(n) => write!(f, "an input history needs at least 2 times, got {n}"),
            Self::NotIncreasing(step) => {
                write!(f, "times must increase: the first step is {step}")
            }
            Self::Lengths { times, inputs } => {
                write!(f, "{times} times but {inputs} input samples")
            }
            Self::Uneven {
                index,
                found,
                expected,
            } => write!(
                f,
                "time {} is {found}, expected {expected}: times must be evenly spaced",
                index + 1
            ),
        }
    }
}

impl std::error::Error for InputError {}

/// The states at each of `times` for a sampled control history joined by
/// straight lines (a first-order hold, as MATLAB's `lsim` with
/// `'foh'`), from `x = 0` at `times[0]`: `inputs[k]` is the controls at
/// `times[k]`. Exact for a piecewise-linear history: each interval is
/// `x(k + 1) = Phi x(k) + G1 u(k) + G2 (u(k + 1) - u(k))`, read from the
/// exponential of `[[A dt, B dt, 0], [0, 0, I], [0, 0, 0]]`. The times
/// must be evenly spaced.
///
/// # Errors
/// [`InputError`] for fewer than two times, a count of samples that
/// differs from the times', a first step that is not positive or uneven
/// times.
///
/// # Panics
/// As [`discretize`], or when a sample's length differs from `b`'s columns.
pub fn input_response(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    times: &[f64],
    inputs: &[Vec<f64>],
) -> Result<Vec<[f64; NSYS]>, InputError> {
    if times.len() < 2 {
        return Err(InputError::TooFew(times.len()));
    }
    if times.len() != inputs.len() {
        return Err(InputError::Lengths {
            times: times.len(),
            inputs: inputs.len(),
        });
    }
    let dt = times[1] - times[0];
    if dt.is_nan() || dt <= 0.0 {
        return Err(InputError::NotIncreasing(dt));
    }
    for (index, &found) in times.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let expected = times[0] + index as f64 * dt;
        if (found - expected).abs().is_nan() || (found - expected).abs() > 1e-9 * dt {
            return Err(InputError::Uneven {
                index,
                found,
                expected,
            });
        }
    }
    assert_eq!(b.len(), NSYS, "b needs one row per state");
    let nc = b[0].len();
    assert!(b.iter().all(|r| r.len() == nc), "b rows differ in length");
    for u in inputs {
        assert_eq!(u.len(), nc, "control sample length");
    }
    let n = NSYS + 2 * nc;
    let m = Mat::<f64>::from_fn(n, n, |i, j| {
        if i < NSYS && j < NSYS {
            a[i][j] * dt
        } else if i < NSYS && j < NSYS + nc {
            b[i][j - NSYS] * dt
        } else if i >= NSYS && i < NSYS + nc && j == i + nc {
            1.0
        } else {
            0.0
        }
    });
    let e = expm(&m);
    let mut x = [0.0; NSYS];
    let mut out = vec![x];
    for k in 0..inputs.len() - 1 {
        let (u0, u1) = (&inputs[k], &inputs[k + 1]);
        x = std::array::from_fn(|i| {
            let mut v: f64 = (0..NSYS).map(|j| e[(i, j)] * x[j]).sum();
            for c in 0..nc {
                v += e[(i, NSYS + c)] * u0[c] + e[(i, NSYS + nc + c)] * (u1[c] - u0[c]);
            }
            v
        });
        out.push(x);
    }
    Ok(out)
}

/// The frequency response `(i w I - A)^-1 B` at the angular frequency `w`
/// (rad/s): one row per state, one column per control (the columns of
/// `b`). At `w = 0` this is `-A^-1 B`, which needs a nonsingular `A`; the
/// position and heading states make SYSMAT's `A` singular, so use `w > 0`
/// there or read only the first eight states of a nonzero `w`.
///
/// # Panics
/// When `b` does not have `NSYS` rows of equal length.
#[must_use]
pub fn frequency_response(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    w: f64,
) -> Vec<Vec<crate::eigen::Complex>> {
    use faer::c64;
    assert_eq!(b.len(), NSYS, "b needs one row per state");
    let nc = b[0].len();
    assert!(b.iter().all(|r| r.len() == nc), "b rows differ in length");
    let m = Mat::<c64>::from_fn(NSYS, NSYS, |i, j| {
        c64::new(-a[i][j], if i == j { w } else { 0.0 })
    });
    let rhs = Mat::<c64>::from_fn(NSYS, nc, |i, j| c64::new(b[i][j], 0.0));
    let x = m.partial_piv_lu().solve(&rhs);
    (0..NSYS)
        .map(|i| {
            (0..nc)
                .map(|j| crate::eigen::Complex {
                    re: x[(i, j)].re,
                    im: x[(i, j)].im,
                })
                .collect()
        })
        .collect()
}

/// The input columns of a gust: one column each for a gust velocity along
/// the body axes `u`, `v` and `w` (air moving with that velocity). The
/// aerodynamic forces and moments see the velocity relative to the air,
/// so a force or moment row gets minus its `A` entry in the `u`, `v` or
/// `w` column; the kinematic rows (angles and positions) follow the
/// aircraft's own velocity and get zero.
#[must_use]
pub fn gust_inputs(a: &[[f64; NSYS]; NSYS]) -> Vec<Vec<f64>> {
    use crate::sysmat::je;
    let dynamic = [je::U, je::W, je::Q, je::V, je::P, je::R];
    (0..NSYS)
        .map(|i| {
            [je::U, je::V, je::W]
                .iter()
                .map(|&c| if dynamic.contains(&i) { -a[i][c] } else { 0.0 })
                .collect()
        })
        .collect()
}

/// The state response at each of `times` to a step gust `gust` (body-axis
/// `u`, `v`, `w` components of the air's velocity) from `x = 0`:
/// [`step_response`] with [`gust_inputs`].
#[must_use]
pub fn gust_response(a: &[[f64; NSYS]; NSYS], gust: [f64; 3], times: &[f64]) -> Vec<[f64; NSYS]> {
    step_response(a, &gust_inputs(a), &gust, times)
}

/// The column names of a response CSV: time, then the twelve states in
/// AVL's order (`sysmat::je`).
pub const CSV_HEADER: [&str; NSYS + 1] = [
    "t", "u", "w", "q", "theta", "v", "p", "r", "phi", "x", "y", "z", "psi",
];

/// A time history as CSV: the header line, then one line per time with
/// the time and the twelve states, each number written in Rust's shortest
/// form that reads back to the same bits.
///
/// # Panics
/// When `times` and `states` differ in length.
#[must_use]
pub fn response_csv(times: &[f64], states: &[[f64; NSYS]]) -> String {
    use volar_io::text::csv_number;
    assert_eq!(times.len(), states.len(), "one state per time");
    let mut out = CSV_HEADER.join(",");
    out.push('\n');
    for (t, x) in times.iter().zip(states) {
        out.push_str(&csv_number(*t));
        for v in x {
            out.push(',');
            out.push_str(&csv_number(*v));
        }
        out.push('\n');
    }
    out
}

/// [`CSV_HEADER`] with the angle and angular-rate columns in degrees
/// (`q`, `theta`, `p`, `r`, `phi`, `psi` get a `_deg` suffix), as
/// [`response_csv_degrees`] writes it.
pub const CSV_HEADER_DEG: [&str; NSYS + 1] = [
    "t",
    "u",
    "w",
    "q_deg",
    "theta_deg",
    "v",
    "p_deg",
    "r_deg",
    "phi_deg",
    "x",
    "y",
    "z",
    "psi_deg",
];

/// The states (indices of [`crate::sysmat::je`]) that are angles or
/// angular rates.
pub const ANGLE_STATES: [usize; 6] = [
    crate::sysmat::je::Q,
    crate::sysmat::je::TH,
    crate::sysmat::je::P,
    crate::sysmat::je::R,
    crate::sysmat::je::PH,
    crate::sysmat::je::PS,
];

/// The unit of a response CSV's angle and angular-rate columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum AngleUnit {
    /// Radians and radians per second ([`CSV_HEADER`]).
    Radians,
    /// Degrees and degrees per second ([`CSV_HEADER_DEG`]).
    Degrees,
}

/// [`response_csv`] with the angle and angular-rate columns in degrees:
/// each such value times `180 / pi` (`f64::to_degrees`), under
/// [`CSV_HEADER_DEG`].
///
/// # Panics
/// When `times` and `states` differ in length.
#[must_use]
pub fn response_csv_degrees(times: &[f64], states: &[[f64; NSYS]]) -> String {
    let deg: Vec<[f64; NSYS]> = states
        .iter()
        .map(|x| {
            let mut y = *x;
            for &i in &ANGLE_STATES {
                y[i] = y[i].to_degrees();
            }
            y
        })
        .collect();
    let text = response_csv(times, &deg);
    let body = &text[text.find('\n').unwrap_or(text.len())..];
    CSV_HEADER_DEG.join(",") + body
}

/// A read response CSV: its angle unit, times and states.
pub type UnitHistory = (AngleUnit, Vec<f64>, Vec<[f64; NSYS]>);

/// Reads a CSV that [`response_csv`] or [`response_csv_degrees`] wrote,
/// with the unit its header names; the values are returned as written
/// (degrees stay degrees).
///
/// # Errors
/// As [`read_response_csv`]; a header that is neither form is
/// [`CsvError::Header`].
pub fn read_response_csv_any(text: &str) -> Result<UnitHistory, CsvError> {
    let header = text.lines().next().unwrap_or("").trim_end_matches('\r');
    if header == CSV_HEADER_DEG.join(",") {
        let start = text.find('\n').map_or(text.len(), |k| k + 1);
        let swapped = CSV_HEADER.join(",") + "\n" + &text[start..];
        let (t, x) = read_response_csv(&swapped)?;
        return Ok((AngleUnit::Degrees, t, x));
    }
    let (t, x) = read_response_csv(text)?;
    Ok((AngleUnit::Radians, t, x))
}

/// Why a response CSV could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvError {
    /// The first line is not [`CSV_HEADER`].
    Header(String),
    /// A line has another number of fields than the header.
    Fields {
        /// The line, 1-based.
        line: usize,
        /// Its number of fields.
        found: usize,
    },
    /// A field is not a number.
    Number {
        /// The line, 1-based.
        line: usize,
        /// The column, 1-based.
        column: usize,
        /// The field's text.
        text: String,
    },
}

impl std::fmt::Display for CsvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Header(h) => write!(
                f,
                "line 1: expected the header {:?}, found {h:?}",
                CSV_HEADER.join(",")
            ),
            Self::Fields { line, found } => {
                write!(f, "line {line}: {found} fields, expected {}", NSYS + 1)
            }
            Self::Number { line, column, text } => {
                write!(f, "line {line}, column {column}: {text:?} is not a number")
            }
        }
    }
}

impl std::error::Error for CsvError {}

/// Reads a CSV that [`response_csv`] wrote (CRLF line ends accepted, a
/// last line without its end too) back into the times and states.
///
/// # Errors
/// On another header, a line with another number of fields, or a field
/// that is not a number.
pub fn read_response_csv(text: &str) -> Result<(Vec<f64>, Vec<[f64; NSYS]>), CsvError> {
    let mut lines = text.lines();
    let header = lines.next().unwrap_or("").trim_end_matches('\r');
    if header != CSV_HEADER.join(",") {
        return Err(CsvError::Header(header.to_string()));
    }
    let (mut times, mut states) = (Vec::new(), Vec::new());
    for (k, l) in lines.enumerate() {
        let line = k + 2;
        let fields: Vec<&str> = l.trim_end_matches('\r').split(',').collect();
        if fields.len() != NSYS + 1 {
            return Err(CsvError::Fields {
                line,
                found: fields.len(),
            });
        }
        let mut nums = [0.0; NSYS + 1];
        for (c, (f, n)) in fields.iter().zip(&mut nums).enumerate() {
            *n = f.parse().map_err(|_| CsvError::Number {
                line,
                column: c + 1,
                text: (*f).to_string(),
            })?;
        }
        times.push(nums[0]);
        states.push(std::array::from_fn(|i| nums[i + 1]));
    }
    Ok((times, states))
}

/// One point of a Bode table.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BodePoint {
    /// Angular frequency, rad/s.
    pub w: f64,
    /// Gain `|G|`, the state's units per unit of the input.
    pub gain: f64,
    /// Magnitude `20 log10 |G|`, dB.
    pub magnitude_db: f64,
    /// Phase of `G`, degrees, unwrapped along the table (the first point
    /// in (-180, 180]). It means nothing where the gain is zero.
    pub phase_deg: f64,
}

/// A gain in decibels, `20 log10` of it (minus infinity for zero).
#[must_use]
pub fn decibels(gain: f64) -> f64 {
    20.0 * gain.plog10()
}

impl BodePoint {
    /// The point of an angle or a rate in radians, in degrees.
    #[must_use]
    pub fn to_degrees(self) -> Self {
        let gain = self.gain.to_degrees();
        Self {
            gain,
            magnitude_db: decibels(gain),
            ..self
        }
    }
}

/// The Bode table of state `state`'s response to control `control` at
/// each of `freqs` (rad/s, in the order given; use [`log_frequencies`]
/// for a log-spaced set): magnitude in dB and phase in degrees, the phase
/// unwrapped so that it never jumps by more than 180 degrees from one
/// point to the next.
///
/// # Panics
/// As [`frequency_response`], or when `state` or `control` is out of range.
#[must_use]
pub fn bode(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    state: usize,
    control: usize,
    freqs: &[f64],
) -> Vec<BodePoint> {
    let mut out: Vec<BodePoint> = Vec::with_capacity(freqs.len());
    for &w in freqs {
        let g = frequency_response(a, b, w)[state][control];
        let mut phase = g.im.patan2(g.re).to_degrees();
        if let Some(prev) = out.last() {
            phase += 360.0 * ((prev.phase_deg - phase) / 360.0).round();
        }
        let gain = g.re.phypot(g.im);
        out.push(BodePoint {
            w,
            gain,
            magnitude_db: decibels(gain),
            phase_deg: phase,
        });
    }
    out
}

/// What a state's gains come to over a range of frequencies
/// ([`bode_summary`], T3075).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BodeSummary {
    /// The gain at the slowest frequency, the state's units per unit of the
    /// input.
    pub slowest_gain: f64,
    /// The largest gain.
    pub peak_gain: f64,
    /// Where the gain is largest, rad/s; none for a state that does not move,
    /// or that only rounding moves ([`STILL`]).
    pub peak_frequency: Option<f64>,
    /// The bandwidth, rad/s: the lowest frequency where the gain has fallen
    /// to `1/sqrt(2)` (3 dB below) of [`Self::slowest_gain`]; none where it
    /// never does within the range, and for a state without a peak.
    pub bandwidth: Option<f64>,
}

impl BodeSummary {
    /// The summary of an angle or a rate in radians, in degrees.
    #[must_use]
    pub fn to_degrees(self) -> Self {
        Self {
            slowest_gain: self.slowest_gain.to_degrees(),
            peak_gain: self.peak_gain.to_degrees(),
            ..self
        }
    }
}

/// Rounding alone moves a state whose largest gain is below this part of the
/// largest one that a gust along a body axis gives it (T3080): a symmetric
/// airplane's lateral states under its elevator come out near 1e-15 of that,
/// from AVL's own matrices up to 1e-8, and the smallest real gain of its
/// samples is 3e-3 of it.
pub const STILL: f64 = 1e-8;

/// `freqs` in order with the frequencies of `a`'s own modes between its ends,
/// each once.
fn with_own_frequencies(a: &[[f64; NSYS]; NSYS], freqs: &[f64]) -> Vec<f64> {
    let mut at = freqs.to_vec();
    at.sort_by(f64::total_cmp);
    let (first, last) = (at[0], at[at.len() - 1]);
    if let Ok(own) = crate::eigen::eigenvalues(a, 0.0, 1.0, 1.0) {
        let own = own.iter().map(|e| e.im.abs());
        at.extend(own.filter(|w| first < *w && *w < last));
        at.sort_by(f64::total_cmp);
    }
    at.dedup();
    at
}

/// Each state's gain to a sine of control `control` at `w`, and half its
/// square's slope over the frequency: `dG/dw = -i (i w I - A)^-1 G`.
fn gains_and_slopes(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    control: usize,
    w: f64,
) -> [(f64, f64); NSYS] {
    let g = frequency_response(a, b, w);
    let parts = g.iter().map(|g| vec![g[control].re, g[control].im]);
    let parts: Vec<Vec<f64>> = parts.collect();
    let x = frequency_response(a, &parts, w);
    std::array::from_fn(|s| {
        let (re, im) = (x[s][0].re - x[s][1].im, x[s][0].im + x[s][1].re);
        let g = g[s][control];
        (g.re.phypot(g.im), g.re * im - g.im * re)
    })
}

/// The end of `lo..hi` past which `past` holds, `past` of `hi` being so and of
/// `lo` not, halved down to neighbouring numbers.
fn halve(mut lo: f64, mut hi: f64, past: &dyn Fn(f64) -> bool) -> f64 {
    loop {
        let mid = lo + 0.5 * (hi - lo);
        if mid <= lo || mid >= hi {
            return hi;
        }
        if past(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
}

/// The frequencies between which a gain only rises or only falls, each with
/// the gain: those of `at`, where `own` holds the gain and its slope, and the
/// turns between them, found with `look`.
fn gain_turns(at: &[f64], own: &[(f64, f64)], look: &dyn Fn(f64) -> (f64, f64)) -> Vec<(f64, f64)> {
    let mut turns = vec![(at[0], own[0].0)];
    for k in 1..at.len() {
        let (before, after) = (own[k - 1].1, own[k].1);
        if before * after < 0.0 {
            let w = halve(at[k - 1], at[k], &|w| look(w).1 * after > 0.0);
            turns.push((w, look(w).0));
        }
        turns.push((at[k], own[k].0));
    }
    turns
}

/// Each state's largest gain to a sine of control `control` between the
/// slowest and the fastest of `freqs` (rad/s, in any order), and its
/// bandwidth (T3075). Both are found between the frequencies, not only on
/// them: the gain's slope over the frequency is looked at at each of them and
/// at the frequencies of `a`'s own modes (so that a lightly damped mode's
/// narrow peak is not stepped over), and each change of its sign is halved
/// down to neighbouring numbers. Two changes of sign between two such
/// frequencies are missed: more `freqs` find them.
///
/// # Panics
/// As [`frequency_response`], or when `control` is out of range or `freqs` is
/// empty.
#[must_use]
pub fn bode_summary(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    control: usize,
    freqs: &[f64],
) -> [BodeSummary; NSYS] {
    let at = with_own_frequencies(a, freqs);
    let look = |w: f64| gains_and_slopes(a, b, control, w);
    let looks: Vec<[(f64, f64); NSYS]> = at.iter().map(|&w| look(w)).collect();
    // The largest gain of each state to a gust, at the same frequencies.
    let gusts = gust_inputs(a);
    let mut to_gusts = [0.0f64; NSYS];
    for &w in &at {
        for (most, row) in to_gusts.iter_mut().zip(frequency_response(a, &gusts, w)) {
            *most = (row.iter().map(|g| g.re.phypot(g.im))).fold(*most, f64::max);
        }
    }
    std::array::from_fn(|s| {
        let own: Vec<(f64, f64)> = looks.iter().map(|l| l[s]).collect();
        let turns = gain_turns(&at, &own, &|w| look(w)[s]);
        let slowest = turns[0].1;
        let peak = turns
            .iter()
            .fold(turns[0], |p, t| if t.1 > p.1 { *t } else { p });
        let moves = peak.1 > 0.0 && peak.1 >= STILL * to_gusts[s];
        let half_power = slowest * std::f64::consts::FRAC_1_SQRT_2;
        let fallen =
            (turns.iter().position(|t| t.1 <= half_power)).filter(|_| moves && slowest > 0.0);
        let bandwidth =
            fallen.map(|k| halve(turns[k - 1].0, turns[k].0, &|w| look(w)[s].0 <= half_power));
        BodeSummary {
            slowest_gain: slowest,
            peak_gain: peak.1,
            peak_frequency: moves.then_some(peak.0),
            bandwidth,
        }
    })
}

/// Where a loop's phase passes -180 degrees ([`loop_margins`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GainMargin {
    /// The frequency, rad/s: that of the oscillation the closed loop then
    /// keeps up.
    pub w: f64,
    /// What the gain has to be multiplied by for it: above one a gain that
    /// may still grow so far, below one a gain that may fall so far.
    pub factor: f64,
}

/// Where a loop's gain passes one ([`loop_margins`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PhaseMargin {
    /// The frequency, rad/s.
    pub w: f64,
    /// The loop's phase there above -180 degrees, in (-180, 180]: a positive
    /// one is the lag that the loop can still take at `w`.
    pub degrees: f64,
}

/// The margins of a loop, each kind from the slowest frequency on
/// ([`loop_margins`], T3081).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LoopMargins {
    /// Every frequency where the phase passes -180 degrees.
    pub gain: Vec<GainMargin>,
    /// Every frequency where the gain passes one.
    pub phase: Vec<PhaseMargin>,
}

/// The gain and phase margins of the loop that feeds state `state` back to
/// control `control` with the gain `k` (a pitch or yaw damper, T3081): the
/// control moves by `-k` times the state, so that the loop's own transfer is
/// `L(i w) = k G(i w)` with `G` of [`frequency_response`], and the closed
/// loop's system is `A - k b e^T`. Where `L` is `-1` the closed loop has a
/// mode of no damping at that frequency.
///
/// They are found between the slowest and the fastest of `freqs` (rad/s, in
/// any order) as [`bode_summary`] finds its peaks: between the frequencies,
/// not only on them, and at those of `a`'s own modes. The margin at rest,
/// where a real mode passes zero (a spiral that starts to diverge), is not
/// one of them. A stable airplane stays stable in the closed loop up to the
/// smallest factor above one (and down to any gain, unless a factor below one
/// is listed); of an unstable one the factors say where a pair of modes
/// crosses, not which side is stable. A state that the control does not move,
/// or that only rounding moves ([`STILL`]), has no margins.
///
/// # Panics
/// As [`frequency_response`], or when `state` or `control` is out of range or
/// `freqs` is empty.
#[must_use]
pub fn loop_margins(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    at: (usize, usize),
    k: f64,
    freqs: &[f64],
) -> LoopMargins {
    margins(a, b, at, (k, None, None), freqs)
}

/// [`loop_margins`] of a loop with a washout filter of the time constant `t`,
/// in seconds, in it ([`washed_loop`], T3345): the loop's own transfer is
/// `L(i w) = k G(i w) i w t / (i w t + 1)`.
///
/// # Panics
/// As [`loop_margins`] and [`washed_loop`].
#[must_use]
pub fn washed_loop_margins(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    at: (usize, usize),
    (k, t): (f64, f64),
    freqs: &[f64],
) -> LoopMargins {
    assert!(t > 0.0, "a washout filter's time constant of {t} s");
    margins(a, b, at, (k, Some(t), None), freqs)
}

/// [`washed_loop_margins`] of a loop with a servo's lag in it too
/// ([`lagged_loop`], T3361): the loop's own transfer is that of the loop
/// without the servo over `i w servo + 1`. `t` may be endless, for no washout
/// filter.
///
/// # Panics
/// As [`loop_margins`] and [`lagged_loop`].
#[must_use]
pub fn lagged_loop_margins(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    at: (usize, usize),
    (k, (t, servo)): (f64, (f64, f64)),
    freqs: &[f64],
) -> LoopMargins {
    must_lag((t, servo));
    margins(a, b, at, (k, Some(t), Some(servo)), freqs)
}

/// The margins of the loop of the gain `k`, with a washout filter and a servo
/// or without.
fn margins(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    (state, control): (usize, usize),
    (k, washout, servo): (f64, Option<f64>, Option<f64>),
    freqs: &[f64],
) -> LoopMargins {
    // A state that only rounding moves is in no loop.
    if bode_summary(a, b, control, freqs)[state]
        .peak_frequency
        .is_none()
    {
        return LoopMargins::default();
    }
    let at = with_own_frequencies(a, freqs);
    let open = |w: f64| {
        let g = frequency_response(a, b, w)[state][control];
        let (re, im) = (k * g.re, k * g.im);
        let (re, im) = match washout {
            Some(t) if t.is_finite() => {
                // i x / (i x + 1) = (x^2 + i x) / (1 + x^2) for x = w t.
                let x = w * t;
                let (hr, hi) = (1.0 / (1.0 + 1.0 / (x * x)), 1.0 / (x + 1.0 / x));
                (re * hr - im * hi, re * hi + im * hr)
            }
            _ => (re, im),
        };
        match servo {
            Some(s) => {
                // 1 / (i z + 1) = (1 - i z) / (1 + z^2) for z = w s.
                let z = w * s;
                let part = 1.0 / (1.0 + z * z);
                ((re + im * z) * part, (im - re * z) * part)
            }
            None => (re, im),
        }
    };
    let mut out = LoopMargins::default();
    let loops: Vec<(f64, f64)> = at.iter().map(|&w| open(w)).collect();
    // `L` is real where its imaginary part changes sign.
    for n in 0..at.len() {
        let after = loops[n].1;
        let w = if after == 0.0 {
            at[n]
        } else if n > 0 && loops[n - 1].1 * after < 0.0 {
            halve(at[n - 1], at[n], &|w| open(w).1 * after > 0.0)
        } else {
            continue;
        };
        let re = open(w).0;
        if re < 0.0 {
            out.gain.push(GainMargin {
                w,
                factor: -1.0 / re,
            });
        }
    }
    let look = |w: f64| {
        let (mut gain, mut slope) = gains_and_slopes(a, b, control, w)[state];
        if let Some(s) = servo {
            // The servo's gain squared, and half its slope.
            let z = w * s;
            let part = 1.0 / (1.0 + z * z);
            slope = slope * part - gain * gain * z * s * part * part;
            gain *= part.sqrt();
        }
        match washout {
            Some(t) if t.is_finite() => {
                // The filter's gain squared, and half its slope.
                let x = w * t;
                let part = 1.0 / (1.0 + 1.0 / (x * x));
                let rise = if w == 0.0 {
                    0.0
                } else {
                    part / (1.0 + x * x) / w
                };
                let slope = slope * part + gain * gain * rise;
                (k.abs() * gain * part.sqrt(), slope)
            }
            _ => (k.abs() * gain, slope),
        }
    };
    let own: Vec<(f64, f64)> = at.iter().map(|&w| look(w)).collect();
    let turns = gain_turns(&at, &own, &look);
    for n in 0..turns.len() {
        let over = turns[n].1 > 1.0;
        let w = if turns[n].1 == 1.0 {
            turns[n].0
        } else if n > 0 && turns[n - 1].1 != 1.0 && (turns[n - 1].1 > 1.0) != over {
            halve(turns[n - 1].0, turns[n].0, &|w| (look(w).0 > 1.0) == over)
        } else {
            continue;
        };
        let (re, im) = open(w);
        // The angle of `-L`, which is the phase of `L` above -180 degrees.
        let degrees = (-im).patan2(-re).to_degrees();
        out.phase.push(PhaseMargin { w, degrees });
    }
    out
}

/// The system `A - k b e^T` of the loop of [`loop_margins`], in which the
/// control `control` moves by `-k` times the state `state` (T3170).
///
/// # Panics
/// When `state` or `control` is out of range.
#[must_use]
pub fn closed_loop(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    (state, control): (usize, usize),
    k: f64,
) -> [[f64; NSYS]; NSYS] {
    let mut closed = *a;
    for (row, b) in closed.iter_mut().zip(b) {
        row[state] -= k * b[control];
    }
    closed
}

/// The states of [`washed_loop`]: the airplane's, then the filter's.
pub const NWASHED: usize = NSYS + 1;

/// The system of [`closed_loop`] with a washout filter in the loop (T3341):
/// the control moves by `-k` times the state passed through
/// `T s / (T s + 1)`, with `T` the time constant `t` in seconds, which lets a
/// lasting state through and stops only its changes. A yaw damper has one so
/// that it does not fight the steady yaw rate of a turn.
///
/// The filter is one state more, the last: the slow part `y` of the state
/// `x`, `dy/dt = (x - y) / T`, and the control moves by `-k (x - y)`. An
/// endless `t` leaves `y` at zero, the plain loop; towards a `t` of zero `y`
/// follows `x` at once, which leaves the airplane alone. [`crate::eigen::eigenvalues`]
/// takes the system as it is.
///
/// # Panics
/// When `state` or `control` is out of range, or `t` is not above zero.
#[must_use]
pub fn washed_loop(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    (state, control): (usize, usize),
    k: f64,
    t: f64,
) -> [[f64; NWASHED]; NWASHED] {
    assert!(t > 0.0, "a washout filter's time constant of {t} s");
    let plain = closed_loop(a, b, (state, control), k);
    let mut washed = [[0.0; NWASHED]; NWASHED];
    for ((row, plain), b) in washed.iter_mut().zip(&plain).zip(b) {
        row[..NSYS].copy_from_slice(plain);
        row[NSYS] = k * b[control];
    }
    washed[NSYS][state] = 1.0 / t;
    washed[NSYS][NSYS] = -1.0 / t;
    washed
}

/// A damper at work in a time response (T3355): a control that moves by minus
/// `gain` times a state, the loop of [`closed_loop`], of [`washed_loop`] with a
/// washout filter in it, or of [`lagged_loop`] with a servo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Damper {
    /// The state that it feels, SYSMAT's index.
    pub state: usize,
    /// The control that it moves, a column of the system's `B`.
    pub control: usize,
    /// The control's units per unit of the state (radians for an angle).
    pub gain: f64,
    /// The time constant of the washout filter, in seconds.
    pub washout: Option<f64>,
    /// The time constant of the control's servo, in seconds: the control then
    /// follows the damper with a lag, as [`lagged_loop`] has it (T3360).
    pub servo: Option<f64>,
}

/// What [`Damper::response`] gives, a row per time.
#[derive(Debug, Clone, PartialEq)]
pub struct DampedResponse {
    /// The airplane's states.
    pub states: Vec<[f64; NSYS]>,
    /// How far the damper has moved its control, in the control's units; the
    /// input comes on top of it when it is the same control (T3359).
    pub moved: Vec<f64>,
}

impl Damper {
    /// The airplane's answer at each of `times` with this damper at work, from
    /// rest: the [`step_response`] to `u` or, with `half`, the
    /// [`doublet_response`]. `inputs` has the columns that `u` belongs to: the
    /// system's own `b`, or its [`gust_inputs`], which must be those of the
    /// airplane without the damper, as a damper feels how the airplane moves
    /// and not how the air does. `u` comes on top of what the damper does to
    /// its control.
    ///
    /// A `gain` of zero is the airplane alone, bit for bit.
    ///
    /// # Panics
    /// As [`step_response`], [`washed_loop`] and [`lagged_loop`].
    #[must_use]
    pub fn response(
        &self,
        (a, b): (&[[f64; NSYS]; NSYS], &[Vec<f64>]),
        (inputs, u): (&[Vec<f64>], &[f64]),
        half: Option<f64>,
        times: &[f64],
    ) -> DampedResponse {
        let at = (self.state, self.control);
        // From zero, so that no movement is not minus zero.
        let by = |felt: f64| 0.0 - self.gain * felt;
        let plain = |states: Vec<[f64; NSYS]>| DampedResponse {
            moved: states.iter().map(|x| by(x[self.state])).collect(),
            states,
        };
        match (self.washout, self.servo) {
            _ if self.gain == 0.0 => plain(answer(a, inputs, u, half, times)),
            (t, Some(servo)) => {
                let lags = (t.unwrap_or(f64::INFINITY), servo);
                let lagged = lagged_loop(a, b, at, self.gain, lags);
                // The input reaches neither the filter nor the servo.
                let mut inputs = inputs.to_vec();
                inputs.extend([vec![0.0; u.len()], vec![0.0; u.len()]]);
                let all = answer(&lagged, &inputs, u, half, times);
                DampedResponse {
                    states: (all.iter())
                        .map(|x| std::array::from_fn(|i| x[i]))
                        .collect(),
                    moved: all.iter().map(|x| x[NLAGGED - 1]).collect(),
                }
            }
            (None, None) => {
                let closed = closed_loop(a, b, at, self.gain);
                plain(answer(&closed, inputs, u, half, times))
            }
            (Some(t), None) => {
                let washed = washed_loop(a, b, at, self.gain, t);
                // The input does not reach the filter's own state.
                let mut inputs = inputs.to_vec();
                inputs.push(vec![0.0; u.len()]);
                let all = answer(&washed, &inputs, u, half, times);
                DampedResponse {
                    states: (all.iter())
                        .map(|x| std::array::from_fn(|i| x[i]))
                        .collect(),
                    moved: (all.iter()).map(|x| by(x[self.state] - x[NSYS])).collect(),
                }
            }
        }
    }
}

/// The [`doublet_response`] where there is a `half`, else the
/// [`step_response`].
fn answer<const N: usize>(
    a: &[[f64; N]; N],
    b: &[Vec<f64>],
    u: &[f64],
    half: Option<f64>,
    times: &[f64],
) -> Vec<[f64; N]> {
    match half {
        Some(half) => doublet_response(a, b, u, half, times),
        None => step_response(a, b, u, times),
    }
}

/// Panics for time constants that [`lagged_loop`] does not take.
fn must_lag((t, servo): (f64, f64)) {
    assert!(t > 0.0, "a washout filter's time constant of {t} s");
    assert!(
        servo > 0.0 && servo.is_finite(),
        "a servo's time constant of {servo} s"
    );
}

/// The states of [`lagged_loop`]: the airplane's, the washout filter's and the
/// servo's.
pub const NLAGGED: usize = NSYS + 2;

/// The system of [`washed_loop`] with a servo in the loop too (T3360): the
/// control does not follow what the damper asks for at once but with a lag of
/// the first order, `1 / (S s + 1)` with `servo` the time constant `S` in
/// seconds. The washout's `t` may be endless, for none.
///
/// The last state is how far the damper has moved the control, `d`, with
/// `dd/dt = (-k (x - y) - d) / servo`, `x` and `y` as there. Towards a `servo`
/// of zero the loop is that without it. A slow servo takes the damper's
/// movements late and small, which makes it weaker and in the end harmful.
///
/// # Panics
/// As [`washed_loop`], or when `servo` is not a number above zero.
#[must_use]
pub fn lagged_loop(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    (state, control): (usize, usize),
    k: f64,
    (t, servo): (f64, f64),
) -> [[f64; NLAGGED]; NLAGGED] {
    must_lag((t, servo));
    let (filter, moved) = (NSYS, NSYS + 1);
    let mut lagged = [[0.0; NLAGGED]; NLAGGED];
    for ((row, a), b) in lagged.iter_mut().zip(a).zip(b) {
        row[..NSYS].copy_from_slice(a);
        row[moved] = b[control];
    }
    lagged[filter][state] = 1.0 / t;
    lagged[filter][filter] = -1.0 / t;
    lagged[moved][state] = -k / servo;
    lagged[moved][filter] = k / servo;
    lagged[moved][moved] = -1.0 / servo;
    lagged
}

/// A mode is outside a loop when the loop's gain moves its eigenvalue by less
/// than this part of what it moves the others ([`closed_loop_mode`]): a pitch
/// damper moves the spiral of the samples by 1e-15 of that and less, and the
/// least that a loop moves a mode of its own is 3e-8.
pub const OUTSIDE: f64 = 1e-11;

/// The least damped mode ([`crate::eigen::least_damped`]) of the airplane with
/// the loop of [`loop_margins`] closed ([`closed_loop`]), among the modes that
/// the loop moves (T3170): its real part is below zero when the loop is
/// stable, which the margins of an airplane that is unstable without it do not
/// say. A mode that the loop leaves alone, as a pitch damper leaves the spiral
/// ([`OUTSIDE`]), is not looked at: it is the one the airplane has anyway.
/// `(vee, bref, unitl)` are those of [`crate::eigen::eigenmodes`]. `None` when
/// the loop moves no mode.
///
/// # Errors
/// As [`crate::eigen::left_modes`].
///
/// # Panics
/// As [`closed_loop`].
pub fn closed_loop_mode(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    at: (usize, usize),
    k: f64,
    units: (f64, f64, f64),
) -> Result<Option<Eigenvalue>, EigenError> {
    let closed = closed_loop(a, b, at, k);
    // The change of the system with the gain, `-b e^T`.
    let by_gain = closed_loop(&[[0.0; NSYS]; NSYS], b, at, 1.0);
    least_moved(&closed, &by_gain, units)
}

/// [`closed_loop_mode`] of the loop with a washout filter of the time constant
/// `t`, in seconds, in it ([`washed_loop`], T3345). The filter's own mode is one
/// of those that the loop moves.
///
/// # Errors
/// As [`closed_loop_mode`].
///
/// # Panics
/// As [`washed_loop`].
pub fn washed_loop_mode(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    at: (usize, usize),
    (k, t): (f64, f64),
    units: (f64, f64, f64),
) -> Result<Option<Eigenvalue>, EigenError> {
    let mut by_gain = washed_loop(&[[0.0; NSYS]; NSYS], b, at, 1.0, t);
    // The filter itself is there at any gain.
    by_gain[NSYS] = [0.0; NWASHED];
    least_moved(&washed_loop(a, b, at, k, t), &by_gain, units)
}

/// [`washed_loop_mode`] of a loop with a servo's lag in it too
/// ([`lagged_loop`], T3361): the servo's own mode is one of those that the
/// loop moves. `t` may be endless, for no washout filter.
///
/// # Errors
/// As [`closed_loop_mode`].
///
/// # Panics
/// As [`lagged_loop`].
pub fn lagged_loop_mode(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    at: (usize, usize),
    (k, lags): (f64, (f64, f64)),
    units: (f64, f64, f64),
) -> Result<Option<Eigenvalue>, EigenError> {
    let lagged = lagged_loop(a, b, at, k, lags);
    // Only the servo's row has the gain in it.
    let mut by_gain = [[0.0; NLAGGED]; NLAGGED];
    (by_gain[NLAGGED - 1][at.0], by_gain[NLAGGED - 1][NSYS]) = (-1.0 / lags.1, 1.0 / lags.1);
    least_moved(&lagged, &by_gain, units)
}

/// The least damped mode of `closed` among those that the change `by_gain` of
/// it moves.
fn least_moved<const N: usize>(
    closed: &[[f64; N]; N],
    by_gain: &[[f64; N]; N],
    units: (f64, f64, f64),
) -> Result<Option<Eigenvalue>, EigenError> {
    let moved: Vec<(Eigenvalue, f64)> = changes(closed, by_gain, units)?
        .iter()
        .map(|(value, by)| (*value, by.re.phypot(by.im)))
        .collect();
    let most = moved.iter().fold(0.0f64, |m, (_, by)| m.max(*by));
    let inside: Vec<Eigenvalue> = moved
        .iter()
        .filter(|(_, by)| *by > OUTSIDE * most)
        .map(|(e, _)| *e)
        .collect();
    Ok(least_damped(&inside))
}

/// `n` frequencies spaced evenly in log from `w0` to `w1` (both included;
/// `n` of 1 gives `w0`).
#[must_use]
pub fn log_frequencies(w0: f64, w1: f64, n: usize) -> Vec<f64> {
    let (l0, l1) = (w0.plog10(), w1.plog10());
    (0..n)
        .map(|k| {
            if k == 0 {
                w0
            } else if k + 1 == n {
                w1
            } else {
                10f64.ppowf(l0 + (l1 - l0) * k as f64 / (n - 1) as f64)
            }
        })
        .collect()
}

/// Peak, overshoot and settling of one state's step response.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StepMetrics {
    /// The state at the end of the horizon (the settled value when the
    /// horizon is long enough).
    pub final_value: f64,
    /// The largest value in the direction of `final_value`.
    pub peak: f64,
    /// When the peak happens, s.
    pub time_to_peak: f64,
    /// `(peak - final) / |final|`, 0 when the response never passes its
    /// final value.
    pub overshoot: f64,
    /// The last time the state is more than 5 % of `|final|` away from
    /// `final`, s (0 when it never is).
    pub settling_time: f64,
}

/// [`StepMetrics`] of state `state` after a step `u` of the controls,
/// over `[0, t_end]`: the response is sampled at `samples` (at least 3)
/// even steps, then the peak is refined by bisection on the state's rate
/// and the settling time by bisection on the band, both to 1e-12 s.
///
/// # Panics
/// As [`step_response`], or with fewer than 3 samples.
#[must_use]
pub fn step_metrics(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    u: &[f64],
    state: usize,
    t_end: f64,
    samples: usize,
) -> StepMetrics {
    assert!(samples >= 3, "at least 3 samples");
    let x = |t: f64| step_response(a, b, u, &[t])[0][state];
    let times: Vec<f64> = (0..samples)
        .map(|k| t_end * k as f64 / (samples - 1) as f64)
        .collect();
    let xs: Vec<f64> = step_response(a, b, u, &times)
        .iter()
        .map(|s| s[state])
        .collect();
    let final_value = xs[samples - 1];
    let sign = if final_value < 0.0 { -1.0 } else { 1.0 };
    // Coarse peak, then bisection on the state's rate (A x + B u) between
    // its neighbours, where the rate changes sign.
    let bu: Vec<f64> = b
        .iter()
        .map(|r| r.iter().zip(u).map(|(p, q)| p * q).sum())
        .collect();
    let rate = |t: f64| {
        let s = step_response(a, b, u, &[t])[0];
        a[state].iter().zip(&s).map(|(p, q)| p * q).sum::<f64>() + bu[state]
    };
    let k = (0..samples)
        .max_by(|&p, &q| (sign * xs[p]).total_cmp(&(sign * xs[q])))
        .unwrap_or(0);
    let (mut time_to_peak, mut peak) = (times[k], xs[k]);
    if k > 0 && k + 1 < samples {
        for (lo0, hi0) in [(times[k - 1], times[k]), (times[k], times[k + 1])] {
            let (mut lo, mut hi) = (lo0, hi0);
            if sign * rate(lo) <= 0.0 || sign * rate(hi) >= 0.0 {
                continue; // no rising-to-falling change in this interval
            }
            while hi - lo > 1e-12 {
                let mid = 0.5 * (lo + hi);
                if sign * rate(mid) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let t = 0.5 * (lo + hi);
            let v = x(t);
            if sign * v >= sign * peak {
                (time_to_peak, peak) = (t, v);
            }
        }
    }
    // A response still rising at the end of the horizon never passed its
    // final value.
    let overshoot = if final_value == 0.0 || time_to_peak == t_end {
        0.0
    } else {
        ((peak - final_value) * sign / final_value.abs()).max(0.0)
    };
    // Settling: the last sample outside the 5 % band, then bisection.
    let band = 0.05 * final_value.abs();
    let outside = |v: f64| (v - final_value).abs() > band;
    let settling_time = match (0..samples).rev().find(|&k| outside(xs[k])) {
        None => 0.0,
        Some(k) if k + 1 == samples => t_end,
        Some(k) => {
            let (mut lo, mut hi) = (times[k], times[k + 1]);
            while hi - lo > 1e-12 {
                let mid = 0.5 * (lo + hi);
                if outside(x(mid)) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            0.5 * (lo + hi)
        }
    };
    StepMetrics {
        final_value,
        peak,
        time_to_peak,
        overshoot,
        settling_time,
    }
}
