//! AVL's trimmed-flight setups (`TRMSET`, atrim.f, the `C1` command of the
//! `OPER` menu): from a run case's bank angle, CL, velocity, density,
//! gravity and mass, the velocity or CL, turn radius and load factor of
//! level or banked horizontal flight, and the CL and rotation-rate
//! constraints that trim the case to it (T094); and steady pitch rate
//! (looping) flight (the `C2` command): from the CL, turn radius, load
//! factor and velocity, the ones left at zero, and the CL and pitch-rate
//! constraints (T095).

use super::mass::MassValues;
use super::read::RunTables;
use super::tables::{Constraint, IPTOT, Parameter, Variable};
use volar_math::Portable;

/// The reference area, chord and span (in `Lunit`), from the `.avl` file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightReferences {
    /// `SREF`.
    pub sref: f64,
    /// `CREF`.
    pub cref: f64,
    /// `BREF`.
    pub bref: f64,
}

/// `ITRIM` of a level or banked flight case not yet converged.
pub const LEVEL_FLIGHT_UNCONVERGED: i32 = -1;

/// `ITRIM` of a looping flight case not yet converged.
pub const LOOPING_FLIGHT_UNCONVERGED: i32 = -2;

impl RunTables {
    /// `TRMSET`'s setup for level or banked horizontal flight (`C1`), on
    /// run case `ir` (from 1), with the mass file's defaults and length
    /// unit `m` ([`MassValues::from_file`]). As AVL:
    ///
    /// - a CL of zero takes the value of a CL constraint, if a variable is
    ///   driven by one;
    /// - the case is tagged as a level-flight trim not yet converged
    ///   (`ITRIM` = -1);
    /// - a density, gravity or mass of zero or less takes the defaults
    ///   (`RHO0`, `GEE0`, `RMASS0`);
    /// - a velocity of zero or less is set from the CL (if the CL is
    ///   positive), then a CL of zero or less from the velocity (if it is
    ///   positive); the turn radius, load factor (1/cos(bank)) and
    ///   elevation (0) are set;
    /// - alpha is driven by CL, and the three rates by their own values
    ///   (`pb/2V` = 0, `qc/2V` and `rb/2V` from the turn).
    ///
    /// Returns the lines AVL prints, blank ones included; `ITRIM` becomes
    /// [`LEVEL_FLIGHT_UNCONVERGED`] (the tables do not keep it).
    ///
    /// # Panics
    /// If case `ir` is not in the tables.
    pub fn level_flight_setup(
        &mut self,
        ir: usize,
        refs: FlightReferences,
        m: &MassValues,
    ) -> Vec<String> {
        let k = ir - 1;
        level_flight(
            &mut self.icon[k],
            &mut self.conval[k],
            &mut self.parval[k],
            ir,
            refs,
            m,
        )
    }

    /// Run case `ir` (from 1) trimmed for level flight at `velocity`, or its
    /// own speed, as `C1` and its `V` command do with the CL cleared (T1631).
    /// With `load_factor` (T3893, VOLAR's own) the wings are level and the lift
    /// is that many times the weight, n: the CL is n times that of level flight
    /// and the pitch rate (n - 1) g / V. A mass, gravity or density of zero or
    /// less takes `m`'s, as [`level_flight_setup`](Self::level_flight_setup)
    /// has it; what a pull-up needs above zero
    /// ([`super::pull_up::PullUp::lacks`]) is not looked at here.
    ///
    /// # Panics
    /// If case `ir` is not in the tables.
    pub fn fly_level(
        &mut self,
        ir: usize,
        (velocity, load_factor): (Option<f64>, Option<f64>),
        refs: FlightReferences,
        m: &MassValues,
    ) {
        let k = ir - 1;
        if load_factor.is_some() {
            self.parval[k][Parameter::Bank as usize] = 0.0;
        }
        let own = self.parval[k][Parameter::Velocity as usize];
        self.level_flight_setup(ir, refs, m);
        let (icon, conval, parval) = (&mut self.icon[k], &mut self.conval[k], &mut self.parval[k]);
        parval[Parameter::Velocity as usize] = velocity.unwrap_or(own);
        parval[Parameter::Cl as usize] = 0.0;
        let unit = m.length_unit;
        level_flight_recompute(icon, conval, parval, ir, refs, unit, &mut Vec::new());
        if let Some(n) = load_factor {
            let speed = parval[Parameter::Velocity as usize];
            let gravity = parval[Parameter::Gravity as usize];
            let chord = refs.cref * unit;
            let cl = n * parval[Parameter::Cl as usize];
            parval[Parameter::Cl as usize] = cl;
            parval[Parameter::LoadFactor as usize] = n;
            conval[Constraint::Cl.index() - 1] = cl;
            conval[Constraint::PitchRate.index() - 1] =
                (n - 1.0) * gravity * chord / (2.0 * speed * speed);
        }
    }

    /// `TRMSET`'s setup for steady pitch rate (looping) flight (`C2`), on
    /// run case `ir` (from 1). The same start as
    /// [`level_flight_setup`](Self::level_flight_setup) (CL from a CL
    /// constraint, the defaults), then, as AVL, in this order:
    ///
    /// - a turn radius of zero is set from a positive CL;
    /// - a CL of zero is set from a positive turn radius;
    /// - a load factor of zero is set from a positive CL, velocity and
    ///   gravity;
    /// - a velocity of zero is set from a positive load factor, CL and
    ///   gravity;
    /// - the elevation becomes 0, alpha is driven by CL, and the three
    ///   rates by their own values (`qc/2V` = Cref/(2 R) for a positive
    ///   radius, the others 0).
    ///
    /// Returns the lines AVL prints; `ITRIM` becomes
    /// [`LOOPING_FLIGHT_UNCONVERGED`] (the tables do not keep it).
    ///
    /// # Panics
    /// If case `ir` is not in the tables.
    pub fn looping_flight_setup(
        &mut self,
        ir: usize,
        refs: FlightReferences,
        m: &MassValues,
    ) -> Vec<String> {
        let k = ir - 1;
        looping_flight(
            &mut self.icon[k],
            &mut self.conval[k],
            &mut self.parval[k],
            ir,
            refs,
            m,
        )
    }
}

/// `TRMSET`'s start for both setups (label 100 to label 5): the CL from a
/// CL constraint when the CL is zero, the blank line, and the defaults for
/// a density, gravity or mass of zero or less.
// Ported from AVL 3.52 atrim.f: TRMSET (label 100 to label 5)
fn setup_start(
    icon: &[usize],
    conval: &[f64],
    p: &mut [f64; IPTOT],
    m: &MassValues,
) -> Vec<String> {
    let mut out = Vec::new();
    let ip = |k: Parameter| k as usize;
    let iccl = Constraint::Cl.index();
    if p[ip(Parameter::Cl)] == 0.0 && icon.contains(&iccl) {
        out.push(String::new());
        out.push("        Setting trim CL from current CL constraint".to_string());
        p[ip(Parameter::Cl)] = conval[iccl - 1];
    }
    out.push(String::new());
    if p[ip(Parameter::Density)] <= 0.0 {
        p[ip(Parameter::Density)] = m.density;
    }
    if p[ip(Parameter::Gravity)] <= 0.0 {
        p[ip(Parameter::Gravity)] = m.gravity;
    }
    if p[ip(Parameter::Mass)] <= 0.0 {
        p[ip(Parameter::Mass)] = m.mass;
    }
    out
}

/// AVL's message for a parameter TRMSET sets (format 7500).
fn setting_new(what: &str, ir: usize) -> String {
    format!("     .. setting new {what} for run case{ir:>3}")
}

/// Alpha driven by CL and the three rates by their own constraints, with
/// these values (the end of both setup loops).
fn set_constraints(icon: &mut [usize], conval: &mut [f64], cl: f64, w: [f64; 3]) {
    let iccl = Constraint::Cl.index();
    conval[iccl - 1] = cl;
    conval[Constraint::RollRate.index() - 1] = w[0];
    conval[Constraint::PitchRate.index() - 1] = w[1];
    conval[Constraint::YawRate.index() - 1] = w[2];
    icon[Variable::Alpha.index() - 1] = iccl;
    icon[Variable::RollRate.index() - 1] = Constraint::RollRate.index();
    icon[Variable::PitchRate.index() - 1] = Constraint::PitchRate.index();
    icon[Variable::YawRate.index() - 1] = Constraint::YawRate.index();
}

/// [`RunTables::level_flight_setup`] on one case's `ICON`, `CONVAL` and
/// `PARVAL`.
// Ported from AVL 3.52 atrim.f: TRMSET (label 100 to the KTRIM = 1 loop)
pub fn level_flight(
    icon: &mut [usize],
    conval: &mut [f64],
    p: &mut [f64; IPTOT],
    ir: usize,
    refs: FlightReferences,
    m: &MassValues,
) -> Vec<String> {
    let mut out = setup_start(icon, conval, p, m);
    level_flight_recompute(icon, conval, p, ir, refs, m.length_unit, &mut out);
    out
}

/// The part of [`level_flight`] that `TRMSET` reruns after each command of
/// its `C1` menu (label 5: `B` sets the bank angle and clears the
/// velocity, `C` sets the CL and clears the velocity and turn radius):
/// the velocity or CL, turn radius, load factor, elevation and the
/// constraints, from the parameters as they are. `unitl` is the length
/// unit ([`MassValues::length_unit`]); AVL's messages are appended to
/// `out`.
// Ported from AVL 3.52 atrim.f: TRMSET (label 5, the KTRIM = 1 loop)
pub fn level_flight_recompute(
    icon: &mut [usize],
    conval: &mut [f64],
    p: &mut [f64; IPTOT],
    ir: usize,
    refs: FlightReferences,
    unitl: f64,
    out: &mut Vec<String>,
) {
    let ip = |k: Parameter| k as usize;
    let crefd = refs.cref * unitl;
    let brefd = refs.bref * unitl;
    let srefd = refs.sref * (unitl * unitl);
    let msg = |what: &str| setting_new(what, ir);

    let phi = p[ip(Parameter::Bank)];
    let mut cl = p[ip(Parameter::Cl)];
    let mut vee = p[ip(Parameter::Velocity)];
    let rho = p[ip(Parameter::Density)];
    let gee = p[ip(Parameter::Gravity)];
    let rmass = p[ip(Parameter::Mass)];
    let dtr = 4.0 * 1.0f64.patan() / 180.0;
    let sinp = (phi * dtr).psin();
    let cosp = (phi * dtr).pcos();
    if vee <= 0.0 && cl > 0.0 {
        vee = (2.0 * rmass * gee / (rho * srefd * cl * cosp)).sqrt();
        p[ip(Parameter::Velocity)] = vee;
        out.push(msg("velocity"));
    }
    if cl <= 0.0 && vee > 0.0 {
        cl = 2.0 * rmass * gee / (rho * srefd * (vee * vee) * cosp);
        p[ip(Parameter::Cl)] = cl;
        out.push(msg("CL"));
    }
    let rad = if sinp == 0.0 {
        0.0
    } else {
        (vee * vee) * cosp / (gee * sinp)
    };
    p[ip(Parameter::TurnRadius)] = rad;
    out.push(msg("turn radius"));
    p[ip(Parameter::LoadFactor)] = 1.0 / cosp;
    out.push(msg("load factor"));
    p[ip(Parameter::Elevation)] = 0.0;
    let (whx, why, whz) = if rad > 0.0 {
        (0.0, sinp * crefd / (2.0 * rad), cosp * brefd / (2.0 * rad))
    } else {
        (0.0, 0.0, 0.0)
    };
    set_constraints(icon, conval, cl, [whx, why, whz]);
}

/// [`RunTables::looping_flight_setup`] on one case's `ICON`, `CONVAL` and
/// `PARVAL`.
// Ported from AVL 3.52 atrim.f: TRMSET (label 100 to the KTRIM = 2 loop)
pub fn looping_flight(
    icon: &mut [usize],
    conval: &mut [f64],
    p: &mut [f64; IPTOT],
    ir: usize,
    refs: FlightReferences,
    m: &MassValues,
) -> Vec<String> {
    let mut out = setup_start(icon, conval, p, m);
    looping_flight_recompute(icon, conval, p, ir, refs, m.length_unit, &mut out);
    out
}

/// The part of [`looping_flight`] that `TRMSET` reruns after each command
/// of its `C2` menu (label 5: `C` sets the CL and clears the turn radius
/// and load factor, `R` sets the turn radius and clears the CL and load
/// factor, `L` sets the load factor and clears the velocity). `unitl` is
/// the length unit; AVL's messages are appended to `out`.
// Ported from AVL 3.52 atrim.f: TRMSET (label 5, the KTRIM = 2 loop)
pub fn looping_flight_recompute(
    icon: &mut [usize],
    conval: &mut [f64],
    p: &mut [f64; IPTOT],
    ir: usize,
    refs: FlightReferences,
    unitl: f64,
    out: &mut Vec<String>,
) {
    let ip = |k: Parameter| k as usize;
    let crefd = refs.cref * unitl;
    let srefd = refs.sref * (unitl * unitl);

    let mut cl = p[ip(Parameter::Cl)];
    let mut vee = p[ip(Parameter::Velocity)];
    let mut rad = p[ip(Parameter::TurnRadius)];
    let rho = p[ip(Parameter::Density)];
    let gee = p[ip(Parameter::Gravity)];
    let mut fac = p[ip(Parameter::LoadFactor)];
    let rmass = p[ip(Parameter::Mass)];
    if rad == 0.0 && cl > 0.0 {
        rad = rmass / (0.5 * rho * srefd * cl);
        p[ip(Parameter::TurnRadius)] = rad;
        out.push(setting_new("turn radius", ir));
    }
    if rad > 0.0 && cl == 0.0 {
        cl = rmass / (0.5 * rho * srefd * rad);
        p[ip(Parameter::Cl)] = cl;
        out.push(setting_new("CL", ir));
    }
    if fac == 0.0 && cl > 0.0 && vee > 0.0 && gee > 0.0 {
        fac = 0.5 * rho * (vee * vee) * srefd * cl / (rmass * gee);
        p[ip(Parameter::LoadFactor)] = fac;
        out.push(setting_new("load factor", ir));
    }
    if fac > 0.0 && cl > 0.0 && vee == 0.0 && gee > 0.0 {
        vee = (fac * rmass * gee / (0.5 * rho * srefd * cl)).sqrt();
        p[ip(Parameter::Velocity)] = vee;
        out.push(setting_new("velocity", ir));
    }
    p[ip(Parameter::Elevation)] = 0.0;
    let why = if rad > 0.0 { crefd / (2.0 * rad) } else { 0.0 };
    set_constraints(icon, conval, cl, [0.0, why, 0.0]);
}
