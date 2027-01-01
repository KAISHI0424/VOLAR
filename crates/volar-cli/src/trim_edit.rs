//! How `volar trim` (and, from T1663, `volar modes`) edits a run case for
//! its targets: each overridden variable constrained by its own value, as
//! the `.run` file's lines would set it, and `--velocity` as OPER's C1 then
//! V command sets it up.

use volar_aero::exec::{OperatingPoint, RunConstraints};
use volar_io::run::mass::MassValues;
use volar_io::run::read::RunTables;
use volar_io::run::tables::{Constraint, ICTOT, IVTOT, Parameter, Variable};

/// The targets a run case is edited for, controls and moments by control
/// index.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrimTargets {
    /// Alpha, degrees, set directly.
    pub alpha: Option<f64>,
    /// Alpha trimmed to this lift coefficient.
    pub cl: Option<f64>,
    /// Beta, degrees, set directly.
    pub beta: Option<f64>,
    /// p'b/2V, qc/2V and r'b/2V set directly.
    pub rates: [Option<f64>; 3],
    /// Control deflections (control index, degrees) set directly.
    pub controls: Vec<(usize, f64)>,
    /// Controls driven to zero of a moment (control index, constraint).
    pub moment_zero: Vec<(usize, Constraint)>,
    /// Level flight at this velocity (C1, then V with the CL cleared).
    pub velocity: Option<f64>,
    /// A pull-up with the lift at this many times the weight (T3893), at
    /// [`Self::velocity`] or the run case's speed.
    pub load_factor: Option<f64>,
    /// The Mach number.
    pub mach: Option<f64>,
    /// The x of the center of gravity (`X_cg`), in the `.avl` file's lengths (T3313).
    pub x_cg: Option<f64>,
}

impl TrimTargets {
    /// True when the targets change nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.alpha.is_none()
            && self.cl.is_none()
            && self.beta.is_none()
            && self.rates.iter().all(Option::is_none)
            && self.controls.is_empty()
            && self.moment_zero.is_empty()
            && self.velocity.is_none()
            && self.load_factor.is_none()
            && self.mach.is_none()
            && self.x_cg.is_none()
    }
}

/// Edits run case `case` (from 1; nothing past the last) of `tables` for
/// `t`. `refs` are the configuration's Sref, Cref and Bref, and `mass` the
/// mass file's values ([`MassValues::from_file`]), which `--velocity`'s
/// level-flight setup reads, and `--load-factor`'s.
pub fn edit_case(
    tables: &mut RunTables,
    case: usize,
    t: &TrimTargets,
    refs: volar_io::run::flight::FlightReferences,
    mass: &MassValues,
) {
    let ir = case - 1;
    if ir >= tables.nrun {
        return;
    }
    let mut set = |v: Variable, c: Constraint, value: Option<f64>| {
        if let Some(x) = value {
            tables.icon[ir][v as usize] = c.index();
            tables.conval[ir][c.index() - 1] = x;
        }
    };
    set(Variable::Alpha, Constraint::Alpha, t.alpha);
    set(Variable::Alpha, Constraint::Cl, t.cl);
    set(Variable::Beta, Constraint::Beta, t.beta);
    set(Variable::RollRate, Constraint::RollRate, t.rates[0]);
    set(Variable::PitchRate, Constraint::PitchRate, t.rates[1]);
    set(Variable::YawRate, Constraint::YawRate, t.rates[2]);
    for &(i, deg) in &t.controls {
        tables.icon[ir][IVTOT + i] = ICTOT + i + 1;
        tables.conval[ir][ICTOT + i] = deg;
    }
    // T1631: a control driven to zero moment, as the .run line
    // `elevator -> Cm pitchmom = 0` sets it.
    for &(i, c) in &t.moment_zero {
        tables.icon[ir][IVTOT + i] = c.index();
        tables.conval[ir][c.index() - 1] = 0.0;
    }
    // T1631: --velocity V is OPER's C1 then its V command: the
    // level-flight setup, then V with the CL cleared, recomputed. T3893:
    // --load-factor starts there too, with the wings level.
    if t.velocity.is_some() || t.load_factor.is_some() {
        use volar_io::run::flight::{level_flight, level_flight_recompute};
        let (icon, conval, parval) = (
            &mut tables.icon[ir],
            &mut tables.conval[ir],
            &mut tables.parval[ir],
        );
        if t.load_factor.is_some() {
            parval[Parameter::Bank as usize] = 0.0;
        }
        let own = parval[Parameter::Velocity as usize];
        level_flight(icon, conval, parval, case, refs, mass);
        parval[Parameter::Velocity as usize] = t.velocity.unwrap_or(own);
        parval[Parameter::Cl as usize] = 0.0;
        let mut messages = Vec::new();
        level_flight_recompute(
            icon,
            conval,
            parval,
            case,
            refs,
            mass.length_unit,
            &mut messages,
        );
        if let Some(n) = t.load_factor {
            let speed = parval[Parameter::Velocity as usize];
            let gravity = parval[Parameter::Gravity as usize];
            let chord = refs.cref * mass.length_unit;
            let cl = n * parval[Parameter::Cl as usize];
            parval[Parameter::Cl as usize] = cl;
            parval[Parameter::LoadFactor as usize] = n;
            conval[Constraint::Cl.index() - 1] = cl;
            conval[Constraint::PitchRate.index() - 1] =
                (n - 1.0) * gravity * chord / (2.0 * speed * speed);
        }
    }
    if let Some(m) = t.mach {
        tables.parval[ir][Parameter::Mach as usize] = m;
    }
    if let Some(x) = t.x_cg {
        tables.parval[ir][Parameter::XCg as usize] = x;
    }
}

/// How many places [`place_at_margin`] tries after the run case's own.
const MOST_PLACES: usize = 20;

/// `--static-margin` (T3889): the x of the center of gravity, in the `.avl`
/// file's lengths, `percent` of `cref` ahead of the neutral point of the case
/// trimmed there, which `neutral_point` gives for a place (`None`: no lift
/// slope). That point moves a little with the trim, so the place is solved
/// for from `own`, the run case's: the next place tried is where the line
/// through the last two has the margin.
///
/// # Errors
/// The outer one is `neutral_point`'s; the inner one says why there is no
/// such place.
pub fn place_at_margin<E>(
    percent: f64,
    cref: f64,
    own: f64,
    mut neutral_point: impl FnMut(f64) -> Result<Option<f64>, E>,
) -> Result<Result<f64, String>, E> {
    // The distance that the margin is off at the place `x`.
    let mut off = |x: f64| Ok(neutral_point(x)?.map(|xnp| xnp - x - percent / 100.0 * cref));
    let none = || Ok(Err("no neutral point, as its CLa is 0".to_string()));
    let Some(mut f) = off(own)? else {
        return none();
    };
    // The first step takes the neutral point as fixed.
    let (mut x, mut slope) = (own, -1.0);
    for _ in 0..MOST_PLACES {
        if f.abs() <= 1e-12 * cref {
            break;
        }
        let next = x - f / slope;
        let Some(f_next) = off(next)? else {
            return none();
        };
        // Nearly -1, as the neutral point hardly moves; round-off over a
        // tiny step says nothing.
        slope = ((f_next - f) / (next - x)).clamp(-2.0, -0.5);
        (x, f) = (next, f_next);
    }
    if f.is_nan() || f.abs() > 1e-10 * cref {
        return Ok(Err(format!(
            "no place found in {MOST_PLACES} steps (the last, {x}, is {} off)",
            f.abs()
        )));
    }
    Ok(Ok(x))
}

/// What run case `case` of `tables` lacks for `--load-factor` (T3893): its
/// own value of a speed (which `velocity` stands in for), a mass, a gravity
/// or a density, else the mass file's as OPER's C1 menu takes them, must be
/// above zero.
#[must_use]
pub fn load_factor_lacks(
    tables: &RunTables,
    case: usize,
    velocity: Option<f64>,
    mass: &MassValues,
) -> Option<&'static str> {
    let of = |p: Parameter| tables.parval[case - 1][p as usize];
    let or = |p: Parameter, file: f64| if of(p) > 0.0 { of(p) } else { file };
    [
        ("velocity", velocity.unwrap_or(of(Parameter::Velocity))),
        ("mass", or(Parameter::Mass, mass.mass)),
        ("gravity", or(Parameter::Gravity, mass.gravity)),
        ("density", or(Parameter::Density, mass.density)),
    ]
    .into_iter()
    .find_map(|(what, value)| (value <= 0.0 || value.is_nan()).then_some(what))
}

/// Edits the `wanted` run cases (from 1) of the configuration `loaded` from
/// `path` for `t`, as `volar trim` edits its case (T1663): the mass file's
/// values for `--velocity` are read from the file the command would read.
pub fn edit_loaded(
    loaded: &mut crate::dynamics::Loaded,
    path: &std::path::Path,
    wanted: &[usize],
    t: &TrimTargets,
) {
    if t.is_empty() {
        return;
    }
    let mass_file = volar_io::mass::read_mass_file(&crate::mass_file::path_for(path)).ok();
    let mass = MassValues::from_file(mass_file.as_ref());
    let r = volar_aero::references(&loaded.file.header);
    let refs = volar_io::run::flight::FlightReferences {
        sref: r.sref,
        cref: r.cref,
        bref: r.bref,
    };
    if let volar_io::case::RunFile::Read { tables, .. } = &mut loaded.run {
        for &case in wanted {
            edit_case(tables, case, t, refs, &mass);
        }
    }
}

/// AVL's default case (no run file read) solved directly at `t`'s values
/// instead: its rates are zero, so the angles, the Mach number and the
/// controls set directly and the center of gravity are all that changes.
pub fn edit_default_point(p: &mut OperatingPoint, t: &TrimTargets) {
    let dtr = std::f64::consts::PI / 180.0;
    if let Some(a) = t.alpha {
        p.alpha = a * dtr;
    }
    if let Some(b) = t.beta {
        p.beta = b * dtr;
    }
    if let Some(m) = t.mach {
        p.mach = m;
    }
    if let Some(x) = t.x_cg {
        p.xyz_ref[0] = x;
    }
    for &(i, deg) in &t.controls {
        p.delcon[i] = deg;
    }
}

/// The constraints of AVL's default case (no run file read) with `t`: the
/// values of the variables' own constraints, or alpha driven to `t.cl`.
pub fn edit_default_constraints(c: &mut RunConstraints, t: &TrimTargets) {
    if let Some(a) = t.alpha {
        c.conval[Constraint::Alpha.index() - 1] = a;
    }
    if let Some(cl) = t.cl {
        c.icon[Variable::Alpha as usize] = Constraint::Cl.index();
        c.conval[Constraint::Cl.index() - 1] = cl;
    }
    if let Some(b) = t.beta {
        c.conval[Constraint::Beta.index() - 1] = b;
    }
    if let Some(m) = t.mach {
        c.mach = m;
    }
    if let Some(x) = t.x_cg {
        c.xyz_ref[0] = x;
    }
    for &(i, deg) in &t.controls {
        c.conval[ICTOT + i] = deg;
    }
}

/// The index of control `wanted` among `names`, or why the configuration
/// `name` (the file as given) has no such control.
///
/// # Errors
/// The reason, with the controls there are.
pub fn control_index(names: &[&str], wanted: &str, name: &str) -> Result<usize, String> {
    (names.iter().position(|c| *c == wanted))
        .ok_or_else(|| crate::names::no_control(name, wanted, names))
}

/// The controls `--cm-zero`, `--roll-zero` and `--yaw-zero` name, by
/// index, with their moment constraints (T1631; `volar modes` too, T1663),
/// or the message for an unknown or twice-named control. `controls` are
/// the ones `--control` sets; each moment comes with its control's name
/// and the option's, for the messages.
///
/// # Errors
/// The message, starting with the option's name.
pub fn resolve_zero_moments(
    zero_moments: &[(Constraint, String, &'static str)],
    controls: &[(usize, f64)],
    control_names: &[&str],
    name: &str,
) -> Result<Vec<(usize, Constraint)>, String> {
    let mut moment_zero = Vec::new();
    for (c, wanted, flag) in zero_moments {
        match control_names.iter().position(|n| n == wanted) {
            Some(i) if controls.iter().any(|&(k, _)| k == i) => {
                return Err(format!(
                    "{flag} {wanted}: --control already sets {wanted:?}"
                ));
            }
            Some(i) if moment_zero.iter().any(|&(k, _)| k == i) => {
                return Err(format!("{flag} {wanted}: {wanted:?} is already trimmed"));
            }
            Some(i) => moment_zero.push((i, *c)),
            None => {
                let why = crate::names::no_control(name, wanted, control_names);
                return Err(format!("{flag} {wanted}: {why}"));
            }
        }
    }
    Ok(moment_zero)
}

#[cfg(test)]
mod tests {
    use super::place_at_margin;
    use std::convert::Infallible;

    /// The place for a neutral point, and how many places it tried.
    fn place(percent: f64, xnp: impl Fn(f64) -> Option<f64>) -> (Result<f64, String>, usize) {
        let mut tried = 0;
        let found = place_at_margin(percent, 2.0, 0.5, |x| {
            tried += 1;
            Ok::<_, Infallible>(xnp(x))
        });
        (found.unwrap(), tried)
    }

    #[test]
    fn a_place_has_the_margin() {
        // A neutral point that stays: the first step is exact.
        assert_eq!(place(10.0, |_| Some(1.0)), (Ok(0.8), 2));
        assert_eq!(place(-10.0, |_| Some(1.0)), (Ok(1.2), 2));
        // The run case's own place has the margin already.
        assert_eq!(place(25.0, |_| Some(1.0)), (Ok(0.5), 1));
        // One that moves with the place, straight or curved.
        for xnp in [
            (|x| 1.0 + 0.1 * (x - 0.5)) as fn(f64) -> f64,
            |x| 1.0 - 0.3 * x,
            |x| 1.0 + 0.1 * x * x,
        ] {
            for percent in [-40.0, 0.0, 5.0, 300.0] {
                let (found, tried) = place(percent, |x| Some(xnp(x)));
                let x = found.unwrap();
                let margin = 100.0 * (xnp(x) - x) / 2.0;
                assert!((margin - percent).abs() < 1e-10, "{percent}: {margin}");
                assert!(tried <= 8, "{percent}: {tried} places");
            }
        }
    }

    #[test]
    fn no_place_has_the_margin() {
        let (why, tried) = place(10.0, |_| None);
        assert_eq!(why.unwrap_err(), "no neutral point, as its CLa is 0");
        assert_eq!(tried, 1);
        // It is lost on the way.
        let (why, _) = place(10.0, |x| (x == 0.5).then_some(1.0));
        assert_eq!(why.unwrap_err(), "no neutral point, as its CLa is 0");
        // It is always as far ahead of the place, and one that is no number.
        let (why, tried) = place(12.5, |x| Some(x + 1.0));
        let why = why.unwrap_err();
        assert!(why.starts_with("no place found in 20 steps (the last, "));
        assert!(why.ends_with(" is 0.75 off)"), "{why}");
        assert_eq!(tried, 21);
        assert!(place(10.0, |_| Some(f64::NAN)).0.is_err());
        // The solver's own error comes back as it is.
        let failed = place_at_margin(10.0, 2.0, 0.5, |_| Err("no trim"));
        assert_eq!(failed, Err("no trim"));
    }
}
