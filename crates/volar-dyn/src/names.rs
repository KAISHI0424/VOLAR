//! Names and handling qualities of the eigenmodes (not in AVL, which
//! prints the eigenvalues and eigenvectors only).

use crate::eigen::Mode;
use crate::sysmat::je;
use volar_math::Portable;

/// The classical aircraft modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ModeName {
    /// Longitudinal, mostly angle of attack and pitch (w and q).
    ShortPeriod,
    /// Longitudinal, mostly speed and pitch angle (u and theta).
    Phugoid,
    /// Lateral oscillation of sideslip and yaw.
    DutchRoll,
    /// Lateral, mostly bank angle and roll rate (a real mode).
    Roll,
    /// Lateral, mostly heading and yaw rate (a real mode).
    Spiral,
    /// The roll mode and the spiral joined into one slow lateral
    /// oscillation beside the Dutch roll (T3048; the "lateral phugoid").
    RollSpiral,
    /// The washout filter's own in a damper's loop, none of the airplane's
    /// (T3343, [`crate::washout::WashedLoop::filter_root`]).
    Filter,
    /// The servo's own in the loop of a damper whose control follows with a
    /// lag (T3362, [`crate::washout::LaggedLoop::own_roots`]).
    Servo,
}

impl ModeName {
    /// The usual English name.
    pub fn label(self) -> &'static str {
        match self {
            Self::ShortPeriod => "short period",
            Self::Phugoid => "phugoid",
            Self::DutchRoll => "Dutch roll",
            Self::Roll => "roll",
            Self::Spiral => "spiral",
            Self::RollSpiral => "roll-spiral",
            Self::Filter => "filter",
            Self::Servo => "servo",
        }
    }

    /// The name whose [`Self::label`] is `text`.
    #[must_use]
    pub fn from_label(text: &str) -> Option<Self> {
        [
            Self::ShortPeriod,
            Self::Phugoid,
            Self::DutchRoll,
            Self::Roll,
            Self::Spiral,
            Self::RollSpiral,
            Self::Filter,
            Self::Servo,
        ]
        .into_iter()
        .find(|n| n.label() == text)
    }

    /// Whether the mode is the airplane's, not that of something in a damper's
    /// loop.
    #[must_use]
    pub fn is_airplanes(self) -> bool {
        !matches!(self, Self::Filter | Self::Servo)
    }
}

/// A named mode with its frequency, damping and time scales.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ModeInfo {
    /// The mode's name.
    pub name: ModeName,
    /// Natural frequency |lambda|, rad/s.
    pub natural_frequency: f64,
    /// Damping ratio -Re(lambda) / |lambda| (1 for a stable real mode, -1
    /// for an unstable one).
    pub damping_ratio: f64,
    /// Period 2 pi / |Im(lambda)| of an oscillatory mode, s.
    pub period: Option<f64>,
    /// Time to half amplitude ln 2 / -Re(lambda) of a decaying mode, s.
    pub time_to_half: Option<f64>,
    /// Time to double amplitude ln 2 / Re(lambda) of a growing mode, s.
    pub time_to_double: Option<f64>,
    /// The Dutch roll's roll-to-sideslip ratio `|phi/beta|`
    /// ([`roll_sideslip_ratio`]), which raises its damping limits (T1612);
    /// `None` for the other modes.
    pub roll_sideslip: Option<f64>,
}

/// Names `mode` from its eigenvector and gives its time scales. The
/// longitudinal part (u/V, w/V, theta and q/|lambda|) and the lateral part
/// (v/V, phi, p/|lambda| and r/|lambda|) are compared, leaving out the
/// position and heading states; then a longitudinal mode is the phugoid
/// when u/V outweighs w/V and the short period otherwise, and a lateral
/// mode is the Dutch roll when it oscillates, the roll mode when phi
/// outweighs r/|lambda| and the spiral otherwise. At an eigenvalue of
/// exactly zero the rates over |lambda| are the angles they turn (theta,
/// phi and the heading), their values near zero in level flight, so a mode
/// keeps its name as it slows down (T3090). `vee` is the flight speed in
/// the units of the state's velocities.
pub fn mode_info(mode: &Mode, vee: f64) -> ModeInfo {
    let s = Shares::of(mode, vee);
    let name = if s.longitudinal() {
        if s.u > s.w {
            ModeName::Phugoid
        } else {
            ModeName::ShortPeriod
        }
    } else if mode.value.im != 0.0 {
        ModeName::DutchRoll
    } else if s.ph > s.r {
        ModeName::Roll
    } else {
        ModeName::Spiral
    };
    info(mode, name, vee)
}

/// [`mode_info`] for all the modes of one run case, which names them
/// better when their motions are clear: when exactly four modes are
/// longitudinal, the two fastest (largest |lambda|) are the short period
/// and the two slowest the phugoid, whether they oscillate or not (an
/// overdamped short period is two real modes) - or, when the middle two are
/// the halves of one oscillation (T2755: a center of gravity far aft), that
/// oscillation is the phugoid and the two real modes about it are the short
/// period, so that both halves have one name; when exactly two real modes
/// are lateral, the faster is the roll mode and the slower the spiral;
/// when the lateral modes are two oscillations and no real one (T3048), the
/// slower is the roll mode and the spiral joined and the faster the Dutch
/// roll; when they are four real ones and no oscillation (T3364: a Dutch
/// roll damped, or driven, until it no longer oscillates), the most damped is
/// the roll mode, the two beside each other that were the halves of the Dutch
/// roll keep its name, and the fourth is the spiral: the largest of them if
/// the halves are stable, for a stable oscillation parts to the left of the
/// spiral, else the second. Otherwise each mode is named alone, as
/// [`mode_info`] does.
pub fn mode_infos(modes: &[Mode], vee: f64) -> Vec<ModeInfo> {
    let mut out: Vec<ModeInfo> = modes.iter().map(|m| mode_info(m, vee)).collect();
    let size = |k: usize| modes[k].value.re.phypot(modes[k].value.im);
    let by_size = |mut ks: Vec<usize>| {
        ks.sort_by(|&a, &b| size(a).total_cmp(&size(b)));
        ks
    };
    let lon = by_size(
        (0..modes.len())
            .filter(|&k| Shares::of(&modes[k], vee).longitudinal())
            .collect(),
    );
    if lon.len() == 4 {
        let (b, c) = (modes[lon[1]].value, modes[lon[2]].value);
        let middle_pair = b.im != 0.0 && b.im == -c.im && b.re == c.re;
        for (n, &k) in lon.iter().enumerate() {
            let slow = if middle_pair { n == 1 || n == 2 } else { n < 2 };
            let name = if slow {
                ModeName::Phugoid
            } else {
                ModeName::ShortPeriod
            };
            out[k] = info(&modes[k], name, vee);
        }
    }
    let lat_real = by_size(
        (0..modes.len())
            .filter(|&k| modes[k].value.im == 0.0 && !Shares::of(&modes[k], vee).longitudinal())
            .collect(),
    );
    let oscillates =
        |k: &usize| modes[*k].value.im != 0.0 && !Shares::of(&modes[*k], vee).longitudinal();
    if lat_real.len() == 4 && !(0..modes.len()).any(|k| oscillates(&k)) {
        let mut order = lat_real.clone();
        order.sort_by(|&a, &b| modes[a].value.re.total_cmp(&modes[b].value.re));
        // A damped Dutch roll parts left of the spiral, a growing one right of it.
        let spiral = if modes[order[2]].value.re < 0.0 { 3 } else { 1 };
        for (n, &k) in order.iter().enumerate() {
            let name = match n {
                0 => ModeName::Roll,
                n if n == spiral => ModeName::Spiral,
                _ => ModeName::DutchRoll,
            };
            out[k] = info(&modes[k], name, vee);
        }
    }
    if lat_real.len() == 2 {
        out[lat_real[0]] = info(&modes[lat_real[0]], ModeName::Spiral, vee);
        out[lat_real[1]] = info(&modes[lat_real[1]], ModeName::Roll, vee);
    }
    let pairs = by_size(
        (0..modes.len())
            .filter(|&k| modes[k].value.im != 0.0 && !Shares::of(&modes[k], vee).longitudinal())
            .collect(),
    );
    // Each pair's two halves have one size, so they stand side by side.
    let two = pairs.len() == 4 && size(pairs[1]) < size(pairs[2]);
    if two && lat_real.is_empty() {
        for &k in &pairs[..2] {
            out[k] = info(&modes[k], ModeName::RollSpiral, vee);
        }
    }
    out
}

/// The lateral part of `mode`'s motion, from 0 to 1: the lateral share
/// (v/V, phi, p/|lambda|, r/|lambda|) over the lateral and longitudinal
/// shares together (u/V, w/V, theta, q/|lambda|), as [`mode_info`]
/// compares them; position and heading are left out. `vee` is the flight
/// speed in the units of the state's velocities. Not in AVL.
#[must_use]
pub fn lateral_share(mode: &Mode, vee: f64) -> f64 {
    let s = Shares::of(mode, vee);
    s.lat / (s.lat + s.lon)
}

/// The Dutch roll of one run case's modes, by eigenvector content: of
/// the oscillations (positive imaginary part) whose motion is mostly
/// lateral ([`lateral_share`] above one half), the one whose sideslip
/// (v/V) has the largest part of the scaled motion. `None` without such
/// an oscillation. Unlike [`mode_infos`] it does not need the five
/// classical modes to separate (with profile drag the phugoid can look
/// lateral to [`mode_info`]). Not in AVL.
#[must_use]
pub fn dutch_roll(modes: &[Mode], vee: f64) -> Option<usize> {
    let sideslip = |m: &Mode| {
        let s = Shares::of(m, vee);
        let v = m.vector[je::V].re.phypot(m.vector[je::V].im) / vee;
        v * v / (s.lat + s.lon)
    };
    (0..modes.len())
        .filter(|&k| modes[k].value.im > 0.0 && lateral_share(&modes[k], vee) > 0.5)
        .max_by(|&a, &b| sideslip(&modes[a]).total_cmp(&sideslip(&modes[b])))
}

/// The roll mode of one run case's modes, by eigenvector content: of the
/// real, decaying modes whose motion is mostly lateral
/// ([`lateral_share`] above one half), the fastest (most negative
/// eigenvalue). `None` without one. Not in AVL.
#[must_use]
pub fn roll_mode(modes: &[Mode], vee: f64) -> Option<usize> {
    (0..modes.len())
        .filter(|&k| {
            modes[k].value.im == 0.0
                && modes[k].value.re < 0.0
                && lateral_share(&modes[k], vee) > 0.5
        })
        .min_by(|&a, &b| modes[a].value.re.total_cmp(&modes[b].value.re))
}

/// The phugoid of one run case's modes, by eigenvector content: the
/// slowest (smallest |lambda|) oscillation whose longitudinal motion is
/// mostly speed (u/V above w/V), whatever its lateral part (with profile
/// drag the phugoid can carry bank angle and side drift, so [`mode_info`]
/// calls it lateral). `None` without one (an overdamped phugoid is two
/// real modes: [`mode_infos`] names those). Not in AVL.
#[must_use]
pub fn phugoid(modes: &[Mode], vee: f64) -> Option<usize> {
    let size = |k: usize| modes[k].value.re.phypot(modes[k].value.im);
    (0..modes.len())
        .filter(|&k| {
            let s = Shares::of(&modes[k], vee);
            modes[k].value.im > 0.0 && s.u > s.w
        })
        .min_by(|&a, &b| size(a).total_cmp(&size(b)))
}

/// The short period of one run case's modes, by eigenvector content: the
/// fastest (largest |lambda|) oscillation whose motion is mostly
/// longitudinal ([`lateral_share`] at most one half) and, of that, mostly
/// angle of attack (w/V at least u/V). `None` when the short period is
/// overdamped (two real modes). Not in AVL.
#[must_use]
pub fn short_period(modes: &[Mode], vee: f64) -> Option<usize> {
    let size = |k: usize| modes[k].value.re.phypot(modes[k].value.im);
    (0..modes.len())
        .filter(|&k| {
            let s = Shares::of(&modes[k], vee);
            modes[k].value.im > 0.0 && s.lat <= s.lon && s.w >= s.u
        })
        .max_by(|&a, &b| size(a).total_cmp(&size(b)))
}

/// The roll-to-sideslip ratio `|phi/beta|` of a mode (MIL-F-8785C's
/// Dutch-roll measure): the bank angle's amplitude over the sideslip's,
/// with the sideslip `beta = v / V` (small angles, as SYSMAT's state
/// is). `vee` is the flight speed in the units of the side velocity
/// `v`. Infinite when the mode has no side velocity. Not in AVL.
#[must_use]
pub fn roll_sideslip_ratio(mode: &Mode, vee: f64) -> f64 {
    let c = |j: usize| mode.vector[j].re.phypot(mode.vector[j].im);
    c(je::PH) / (c(je::V) / vee)
}

/// The state shares of a mode's eigenvector that name it.
struct Shares {
    u: f64,
    w: f64,
    ph: f64,
    r: f64,
    lon: f64,
    lat: f64,
}

impl Shares {
    fn of(mode: &Mode, vee: f64) -> Self {
        let size = mode.value.re.phypot(mode.value.im);
        let c = |j: usize| mode.vector[j].re.phypot(mode.vector[j].im);
        // T3088, T3090: a mode at zero stands still, so its rates over
        // |lambda| are 0/0; near zero they go to the angles they turn.
        let rate = |j: usize, angle: usize| {
            if size == 0.0 { c(angle) } else { c(j) / size }
        };
        let (u, w, th, q) = (
            c(je::U) / vee,
            c(je::W) / vee,
            c(je::TH),
            rate(je::Q, je::TH),
        );
        let (v, ph) = (c(je::V) / vee, c(je::PH));
        let (p, r) = (rate(je::P, je::PH), rate(je::R, je::PS));
        Self {
            u,
            w,
            ph,
            r,
            lon: u * u + w * w + th * th + q * q,
            lat: v * v + ph * ph + p * p + r * r,
        }
    }

    fn longitudinal(&self) -> bool {
        self.lon >= self.lat
    }
}

/// `mode`'s time scales under `name`.
fn info(mode: &Mode, name: ModeName, vee: f64) -> ModeInfo {
    ModeInfo {
        roll_sideslip: (name == ModeName::DutchRoll).then(|| roll_sideslip_ratio(mode, vee)),
        ..time_scales(mode.value, name)
    }
}

/// The time scales of the eigenvalue `value` under `name`.
pub(crate) fn time_scales(value: crate::eigen::Eigenvalue, name: ModeName) -> ModeInfo {
    let (re, im) = (value.re, value.im);
    let size = re.phypot(im);
    let ln2 = std::f64::consts::LN_2;
    ModeInfo {
        name,
        natural_frequency: size,
        damping_ratio: -re / size,
        period: (im != 0.0).then(|| 2.0 * std::f64::consts::PI / im.abs()),
        time_to_half: (re < 0.0).then(|| ln2 / -re),
        time_to_double: (re > 0.0).then(|| ln2 / re),
        roll_sideslip: None,
    }
}

/// A mode's shape for display: each state relative to a reference state
/// (pitch angle for the short period and phugoid, bank angle for the
/// lateral modes), after making the states comparable: speeds per flight
/// speed `V`, rates per `|lambda|`, positions per the distance `V /
/// |lambda|` flown in one time unit of the mode, angles as they are.
/// Not in AVL.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ModeShape {
    /// The reference state (`sysmat::je::TH` or `sysmat::je::PH`).
    pub reference: usize,
    /// Each state's scaled component over the reference state's (the
    /// reference itself is exactly 1).
    pub ratios: [crate::eigen::Complex; crate::sysmat::NSYS],
}

impl ModeShape {
    /// The amplitude of state `j` relative to the reference.
    #[must_use]
    pub fn amplitude(&self, j: usize) -> f64 {
        self.ratios[j].re.phypot(self.ratios[j].im)
    }

    /// The phase of state `j` relative to the reference, degrees in
    /// (-180, 180].
    #[must_use]
    pub fn phase_degrees(&self, j: usize) -> f64 {
        // A zero of either sign is the same phase: 180, not -180.
        (self.ratios[j].im + 0.0)
            .patan2(self.ratios[j].re)
            .to_degrees()
    }
}

/// The scale [`ModeShape`] puts on state `j` of a mode of size `size`
/// (`|lambda|`) at speed `vee`. A mode at zero stands still: its rates are
/// scaled by 0, not by 1/0 (T3093); the sign their ratio would go to
/// depends on whether the mode decays or grows.
#[must_use]
pub fn shape_scale(j: usize, size: f64, vee: f64) -> f64 {
    use crate::sysmat::je;
    match j {
        je::U | je::V | je::W => 1.0 / vee,
        // Below about 1e-309 the reciprocal is infinite too.
        je::P | je::Q | je::R => match 1.0 / size {
            f if f.is_finite() => f,
            _ => 0.0,
        },
        je::X | je::Y | je::Z => size / vee,
        _ => 1.0,
    }
}

/// The shape of `mode`, named `name`, at speed `vee`; `None` when the
/// reference state does not move in the mode.
#[must_use]
pub fn mode_shape(mode: &Mode, name: ModeName, vee: f64) -> Option<ModeShape> {
    use crate::eigen::Complex;
    use crate::sysmat::je;
    let reference = match name {
        ModeName::ShortPeriod | ModeName::Phugoid => je::TH,
        ModeName::DutchRoll | ModeName::Roll | ModeName::Spiral | ModeName::RollSpiral => je::PH,
        ModeName::Filter | ModeName::Servo => return None,
    };
    let size = mode.value.re.phypot(mode.value.im);
    let scaled = |j: usize| {
        let f = shape_scale(j, size, vee);
        Complex {
            re: mode.vector[j].re * f,
            im: mode.vector[j].im * f,
        }
    };
    let r = scaled(reference);
    let d = r.re * r.re + r.im * r.im;
    if d == 0.0 || !d.is_finite() {
        return None;
    }
    let ratios = std::array::from_fn(|j| {
        if j == reference {
            return Complex { re: 1.0, im: 0.0 };
        }
        let c = scaled(j);
        Complex {
            re: (c.re * r.re + c.im * r.im) / d,
            im: (c.im * r.re - c.re * r.im) / d,
        }
    });
    Some(ModeShape { reference, ratios })
}
