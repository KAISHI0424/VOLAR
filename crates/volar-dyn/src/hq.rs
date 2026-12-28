//! Handling-qualities levels of the eigenmodes after MIL-F-8785C (a VOLAR
//! addition; AVL prints no ratings). The limits are the specification's
//! tables of short-period damping (Table IV), phugoid stability
//! (3.2.1.2), minimum Dutch roll frequency and damping (Table VI), the
//! maximum roll-mode time constant (Table VII) and spiral stability
//! (Table VIII).
//!
//! T883 checked every limit against the specification's text, the
//! retyped copy in `reference/standards/MIL-F-8785C.pdf`; "p." numbers
//! below are that copy's printed page numbers (the PDF's page is 4 more),
//! not the 1980 print's.

use crate::names::{ModeInfo, ModeName};
use volar_math::Portable;

/// Flight-phase category: A (non-terminal, rapid manoeuvring or precise
/// tracking), B (non-terminal, gradual manoeuvres) or C (terminal: take-off
/// and landing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Category {
    /// Category A.
    A,
    /// Category B.
    B,
    /// Category C.
    C,
}

/// Aircraft class: I small light, II medium weight and manoeuvrability
/// (land-based `IIL` or carrier-based `IIC`, which differ in Category C),
/// III large heavy, IV highly manoeuvrable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AircraftClass {
    /// Class I.
    I,
    /// Class II, land-based.
    #[cfg_attr(feature = "serde", serde(rename = "II-L"))]
    IIL,
    /// Class II, carrier-based.
    #[cfg_attr(feature = "serde", serde(rename = "II-C"))]
    IIC,
    /// Class III.
    III,
    /// Class IV.
    IV,
}

/// A flying-qualities level: 1 is satisfactory, 2 acceptable, 3
/// controllable; `Worse` fails Level 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Level {
    /// Level 1.
    One,
    /// Level 2.
    Two,
    /// Level 3.
    Three,
    /// Below Level 3.
    Worse,
}

/// The first level whose test passes.
fn first(tests: [bool; 3]) -> Level {
    [Level::One, Level::Two, Level::Three]
        .into_iter()
        .zip(tests)
        .find_map(|(l, ok)| ok.then_some(l))
        .unwrap_or(Level::Worse)
}

/// Short-period damping ratio (3.2.2.1.2, Table IV, p. 13): Categories A
/// and C need 0.35 to 1.30 for Level 1 and 0.25 to 2.00 for Level 2,
/// Category B 0.30 to 2.00 and 0.20 to 2.00; Level 3 needs at least 0.15
/// (the table's footnote lets the procuring activity lower it above
/// 20,000 ft; not applied).
#[must_use]
pub fn short_period_level(zeta: f64, cat: Category) -> Level {
    let (l1, l2) = match cat {
        Category::A | Category::C => ((0.35, 1.30), (0.25, 2.00)),
        Category::B => ((0.30, 2.00), (0.20, 2.00)),
    };
    let within = |(lo, hi): (f64, f64)| zeta >= lo && zeta <= hi;
    first([within(l1), within(l2), zeta >= 0.15])
}

/// Short-period frequency (3.2.2.1.1, figures 1 to 3, pp. 14-16): the
/// level of an undamped natural frequency `omega_sp` (rad/s) at a load
/// factor per angle of attack `n_alpha` (g/rad), from the bands of the
/// control anticipation parameter `omega_sp^2 / (n/alpha)` and the
/// figures' frequency and `n/alpha` floors. Level 1, Level 2 and the
/// Level 3 floor of the CAP: Category A 0.28 to 3.6, 0.16 to 10, 0.16;
/// B 0.085 to 3.6, 0.038 to 10, 0.038; C 0.16 to 3.6, 0.096 to 10,
/// 0.096. Floors: Category A `omega_sp` 1.0 (Level 1) and 0.6 (Level 2);
/// Category C `omega_sp` and `n/alpha` 0.87 and 2.7 (Level 1), 0.6 and
/// 1.7 (Level 2) for Classes I, II-C and IV, 0.7 and 2.0, 0.4 and 1.0
/// for II-L and III, and `omega_sp` 0.6 for Level 3 for Classes I, II-C
/// and IV (figure 3's note). The floors are read off the figures (the
/// copy prints no numbers for them; within 1 % of the round values but
/// Category C's Level 2 `n/alpha` 1.7, read 1.66). Above the Level 2
/// band (CAP over 10) is Level 3.
#[must_use]
pub fn short_period_frequency_level(
    omega_sp: f64,
    n_alpha: f64,
    cat: Category,
    class: AircraftClass,
) -> Level {
    use AircraftClass as K;
    let cap = omega_sp * omega_sp / n_alpha;
    let light = matches!(class, K::I | K::IIC | K::IV);
    // (CAP low, CAP high, omega floor, n/alpha floor) of Levels 1 and 2,
    // and (CAP low, omega floor) of Level 3.
    let (l1, l2, l3) = match cat {
        Category::A => ((0.28, 3.6, 1.0, 0.0), (0.16, 10.0, 0.6, 0.0), (0.16, 0.0)),
        Category::B => (
            (0.085, 3.6, 0.0, 0.0),
            (0.038, 10.0, 0.0, 0.0),
            (0.038, 0.0),
        ),
        Category::C if light => (
            (0.16, 3.6, 0.87, 2.7),
            (0.096, 10.0, 0.6, 1.7),
            (0.096, 0.6),
        ),
        Category::C => ((0.16, 3.6, 0.7, 2.0), (0.096, 10.0, 0.4, 1.0), (0.096, 0.0)),
    };
    let band = |(lo, hi, w, n): (f64, f64, f64, f64)| {
        cap >= lo && cap <= hi && omega_sp >= w && n_alpha >= n
    };
    if !(n_alpha > 0.0 && omega_sp >= 0.0) {
        return Level::Worse;
    }
    first([band(l1), band(l2), cap >= l3.0 && omega_sp >= l3.1])
}

/// The level of a short period (T885): the worse of its frequency level
/// ([`short_period_frequency_level`]) and its damping level
/// ([`short_period_level`], Table IV).
#[must_use]
pub fn short_period_pair_level(
    zeta: f64,
    omega_sp: f64,
    n_alpha: f64,
    cat: Category,
    class: AircraftClass,
) -> Level {
    short_period_level(zeta, cat).max(short_period_frequency_level(omega_sp, n_alpha, cat, class))
}

/// The natural frequency (rad/s) and damping ratio of a run case's short
/// period (T2754), from its named modes ([`crate::names::mode_infos`]):
/// what [`control_anticipation`] and [`short_period_pair_level`] take
/// ([`mode_pair`]). `None` without a short period.
#[must_use]
pub fn short_period_pair(infos: &[ModeInfo]) -> Option<(f64, f64)> {
    mode_pair(infos, ModeName::ShortPeriod)
}

/// The natural frequency (rad/s) and damping ratio of the mode `name` of a
/// run case's named modes, a short period or (T3370) a Dutch roll. `None`
/// without one.
///
/// An oscillating pair's are the mode's own. An overdamped one is
/// two real roots `a` and `b`, which are one second-order motion
/// `(s - a)(s - b) = s^2 + 2 zeta omega s + omega^2`: `omega = sqrt(a b)`
/// and `zeta = -(a + b) / (2 omega)`, over 1. (Either root's own `|a|`
/// would make the frequency jump where the pair meets the real axis.)
/// When one of the two grows, `a b < 0` has no such frequency: both are
/// `NaN`, which is below Level 3. A root at zero makes the frequency 0 and
/// the damping ratio infinite, or `NaN` for two of them (T3086).
#[must_use]
pub fn mode_pair(infos: &[ModeInfo], name: ModeName) -> Option<(f64, f64)> {
    let named = || infos.iter().filter(|i| i.name == name);
    let own = |i: &ModeInfo| (i.natural_frequency, i.damping_ratio);
    if let Some(i) = named().find(|i| i.period.is_some()) {
        return Some(own(i));
    }
    let mut real = named();
    let first = real.next()?;
    let Some(second) = real.next() else {
        return Some(own(first));
    };
    // A real mode's damping ratio is 1 or -1: the root's sign (0/0 at zero).
    let root = |i: &ModeInfo| match i.natural_frequency {
        0.0 => 0.0,
        size => -i.damping_ratio * size,
    };
    let (a, b) = (root(first), root(second));
    // Without the sign of 0 times a negative root.
    let omega = (a * b).sqrt().abs();
    Some((omega, -(a + b) / (2.0 * omega)))
}

/// Phugoid (3.2.1.2, p. 12): damping ratio at least 0.04 for Level 1 and
/// 0 for Level 2; Level 3 allows an unstable phugoid whose time to double
/// is at least 55 s.
#[must_use]
pub fn phugoid_level(zeta: f64, time_to_double: Option<f64>) -> Level {
    first([
        zeta >= 0.04,
        zeta >= 0.0,
        zeta >= 0.0 || time_to_double.is_some_and(|t| t >= 55.0),
    ])
}

/// Dutch roll (3.3.1.1, Table VI, p. 22): minimum damping ratio, damping
/// times frequency (rad/s) and frequency (rad/s) for each level. Level 1:
/// Category A 0.19, 0.35 (frequency 1.0 for Classes I and IV, else 0.4);
/// Category B 0.08, 0.15, 0.4; Category C 0.08, 0.15, 1.0 for Classes I,
/// II-C and IV and 0.08, 0.10, 0.4 for II-L and III. Level 2: 0.02, 0.05,
/// 0.4; Level 3: 0, 0, 0.4. Footnote: a damping ratio of 0.7 is the most
/// required of Class III (it passes the damping test whatever the
/// product). Not applied: the 0.4 damping ratio of Category A's CO and GA
/// phases for Class IV (VOLAR's categories have no phases). The larger
/// product needed when `omega^2 |phi/beta|` passes 20 is
/// [`dutch_roll_ratio_level`]'s, which this is for a ratio of 0.
#[must_use]
pub fn dutch_roll_level(zeta: f64, wn: f64, cat: Category, class: AircraftClass) -> Level {
    dutch_roll_ratio_level(zeta, wn, 0.0, cat, class)
}

/// `omega^2 |phi/beta|` ((rad/s)^2; T2741) at frequency `wn` (rad/s) and
/// roll-to-sideslip ratio `phi_beta`: what over 20 raises the Dutch roll's
/// limits ([`dutch_roll_product_rise`]).
#[must_use]
pub fn omega2_phi_beta(wn: f64, phi_beta: f64) -> f64 {
    wn * wn * phi_beta
}

/// How much Table VI's last footnote (p. 22; T1612) raises the least damping
/// times frequency (rad/s) of Levels 1, 2 and 3 at frequency `wn` (rad/s) and
/// roll-to-sideslip ratio `phi_beta`: 0.014, 0.009 and 0.004 times what
/// [`omega2_phi_beta`] is over 20 (rad/s)^2, zeros up to 20.
#[must_use]
pub fn dutch_roll_product_rise(wn: f64, phi_beta: f64) -> [f64; 3] {
    let over = (omega2_phi_beta(wn, phi_beta) - 20.0).max(0.0);
    [0.014 * over, 0.009 * over, 0.004 * over]
}

/// [`dutch_roll_level`] with Table VI's last footnote (T1612): the least
/// damping times frequency is the table's plus
/// [`dutch_roll_product_rise`]. `phi_beta` is the Dutch roll's roll-to-sideslip ratio
/// ([`crate::names::roll_sideslip_ratio`]). (The retyped copy lost the
/// parentheses about `omega^2 |phi/beta| - 20`; without them the limit
/// would jump at 20.)
#[must_use]
pub fn dutch_roll_ratio_level(
    zeta: f64,
    wn: f64,
    phi_beta: f64,
    cat: Category,
    class: AircraftClass,
) -> Level {
    use AircraftClass as K;
    let w1 = match (cat, class) {
        (Category::A, K::I | K::IV) | (Category::C, K::I | K::IIC | K::IV) => 1.0,
        _ => 0.4,
    };
    let (z1, zw1) = match (cat, class) {
        (Category::A, _) => (0.19, 0.35),
        (Category::C, K::IIL | K::III) => (0.08, 0.10),
        (Category::B | Category::C, _) => (0.08, 0.15),
    };
    let capped = class == K::III && zeta >= 0.7;
    let rise = dutch_roll_product_rise(wn, phi_beta);
    let meets = |z: f64, zw: f64, w: f64| wn >= w && ((zeta >= z && zeta * wn >= zw) || capped);
    first([
        meets(z1, zw1 + rise[0], w1),
        meets(0.02, 0.05 + rise[1], 0.4),
        meets(0.0, rise[2], 0.4),
    ])
}

/// Roll mode (3.3.1.2, Table VII, p. 23): maximum time constant (s) for
/// each level: 1.0 and 1.4 for Categories A and C with Classes I and IV
/// (and II-C in C), else 1.4 and 3.0; Level 3 10 s.
/// `tau` is `1 / -lambda` of a stable roll mode; an unstable roll mode
/// (no time constant) is below Level 3.
#[must_use]
pub fn roll_level(tau: Option<f64>, cat: Category, class: AircraftClass) -> Level {
    use AircraftClass as K;
    let (l1, l2) = match (cat, class) {
        (Category::A, K::I | K::IV) | (Category::C, K::I | K::IIC | K::IV) => (1.0, 1.4),
        _ => (1.4, 3.0),
    };
    let Some(t) = tau else {
        return Level::Worse;
    };
    first([t <= l1, t <= l2, t <= 10.0])
}

/// Spiral (3.3.1.3, Table VIII, p. 23): minimum time to double amplitude
/// (s) of an unstable spiral, 12, 8 and 4 s for Categories A and C, 20, 8
/// and 4 s for B; a stable spiral (`None`) is Level 1.
#[must_use]
pub fn spiral_level(time_to_double: Option<f64>, cat: Category) -> Level {
    let Some(t) = time_to_double else {
        return Level::One;
    };
    let l1 = match cat {
        Category::A | Category::C => 12.0,
        Category::B => 20.0,
    };
    first([t >= l1, t >= 8.0, t >= 4.0])
}

/// Coupled roll-spiral oscillation (3.3.1.4, p. 23; T3048): the roll mode and
/// the spiral joined. Its damping ratio times its frequency (rad/s) has to
/// exceed 0.5, 0.3 and 0.15 for Levels 1, 2 and 3 in Categories B and C;
/// phases of more than gentle maneuvering (Category A here) shall not have
/// it at all, which is below Level 3.
#[must_use]
pub fn roll_spiral_level(zeta: f64, wn: f64, cat: Category) -> Level {
    let product = zeta * wn;
    let allowed = cat != Category::A;
    first([0.5, 0.3, 0.15].map(|least| allowed && product > least))
}

/// The MIL-F-8785C requirement [`mode_level`] judges a named mode by
/// (T1917), as the VS Code Modes table's hover names it.
#[must_use]
pub fn requirement(name: ModeName) -> &'static str {
    match name {
        ModeName::ShortPeriod => "MIL-F-8785C 3.2.2.1.2, Table IV: short-period damping ratio",
        ModeName::Phugoid => {
            "MIL-F-8785C 3.2.1.2: phugoid damping ratio (unstable: time to double)"
        }
        ModeName::DutchRoll => {
            "MIL-F-8785C 3.3.1.1, Table VI: Dutch roll damping ratio, damping times frequency and frequency"
        }
        ModeName::Roll => "MIL-F-8785C 3.3.1.2, Table VII: roll mode time constant",
        ModeName::Spiral => "MIL-F-8785C 3.3.1.3, Table VIII: spiral time to double amplitude",
        ModeName::RollSpiral => {
            "MIL-F-8785C 3.3.1.4: coupled roll-spiral damping times frequency (none in Category A)"
        }
        ModeName::Filter => "none: the washout filter's mode, not the airplane's",
        ModeName::Servo => "none: the servo's mode, not the airplane's",
    }
}

/// The level of one named mode (see [`crate::names::mode_infos`]). The own
/// mode of a washout filter or a servo has no requirement to miss: Level 1.
#[must_use]
pub fn mode_level(info: &ModeInfo, cat: Category, class: AircraftClass) -> Level {
    match info.name {
        ModeName::ShortPeriod => short_period_level(info.damping_ratio, cat),
        ModeName::Phugoid => phugoid_level(info.damping_ratio, info.time_to_double),
        ModeName::DutchRoll => {
            // Without the ratio (an info read from an older JSON), the
            // table's own limits.
            let ratio = info.roll_sideslip.unwrap_or(0.0);
            dutch_roll_ratio_level(
                info.damping_ratio,
                info.natural_frequency,
                ratio,
                cat,
                class,
            )
        }
        ModeName::Roll => roll_level(
            info.time_to_half.map(|t| t / std::f64::consts::LN_2),
            cat,
            class,
        ),
        ModeName::Spiral => spiral_level(info.time_to_double, cat),
        ModeName::RollSpiral => roll_spiral_level(info.damping_ratio, info.natural_frequency, cat),
        ModeName::Filter | ModeName::Servo => Level::One,
    }
}

/// Lift coefficient and lift slope per radian (`CL`, `CL_alpha`) of a
/// system's flight state, from AVL's body-axis totals `CFTOT` and their
/// unit-velocity sensitivities `CFTOT_U` (geometry axes: x aft, z up).
/// The lift direction is normal to the freestream in the x-z plane,
/// `(-sin a, 0, cos a)`; turning alpha moves the freestream by
/// `(-sin a cos b, 0, cos a cos b)` and the lift direction by
/// `(-cos a, 0, -sin a)`, so `CL_alpha = dCF/da . e_L + CF . de_L/da`.
#[must_use]
pub fn lift_and_slope(inp: &crate::sysmat::SysInputs) -> (f64, f64) {
    let v = inp.vinf;
    let alpha = v[2].patan2(v[0]);
    let cos_b = (v[0] * v[0] + v[2] * v[2]).sqrt();
    let (sa, ca) = alpha.psin_cos();
    let dv = [-sa * cos_b, 0.0, ca * cos_b];
    let cf_a: [f64; 3] =
        std::array::from_fn(|i| (0..3).map(|k| inp.cftot_u[k][i] * dv[k]).sum::<f64>());
    let cf = inp.cftot;
    let cl = -cf[0] * sa + cf[2] * ca;
    let cl_a = -cf_a[0] * sa + cf_a[2] * ca - cf[0] * ca - cf[2] * sa;
    (cl, cl_a)
}

/// Load factor per angle of attack `n/alpha` (g per radian) in level
/// flight, where lift equals weight: `CL_alpha / CL`.
#[must_use]
pub fn load_factor_per_alpha(cl: f64, cl_alpha: f64) -> f64 {
    cl_alpha / cl
}

/// Control anticipation parameter (the ratio behind MIL-F-8785C's
/// short-period frequency limits, 3.2.2.1.1, figures 1 to 3, pp. 14-16):
/// the short period's undamped natural frequency squared over the load
/// factor per angle of attack, `omega_sp^2 / (n/alpha)` (rad/s^2 per g).
#[must_use]
pub fn control_anticipation(omega_sp: f64, n_alpha: f64) -> f64 {
    omega_sp * omega_sp / n_alpha
}
