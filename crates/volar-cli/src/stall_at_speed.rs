//! `volar stall --at-speed` (T3788): the lift coefficient of level flight at
//! a speed, from a run case's mass, gravity, density and bank angle, as
//! `volar trim --velocity` takes them; [`crate::stall_at_cl`] then looks for
//! the angle that carries it.

use std::path::Path;

use volar_io::case::{Case, RunFile};
use volar_io::mass::MassFile;
use volar_io::run::flight::{FlightReferences, level_flight};
use volar_io::run::mass::MassValues;
use volar_io::run::tables::{ICTOT, IPTOT, IVTOT, Parameter};

/// A speed asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtSpeed {
    /// The speed, in the units of the mass file.
    pub speed: f64,
    /// The lift coefficient of level flight at it.
    pub cl: f64,
    /// The speed over the run case's: that of the strips' Reynolds numbers too
    /// (T3808). 1 for a run case without a velocity, which has none.
    pub over: f64,
}

/// Each speed with the lift coefficient of level flight at it, in the units of
/// the mass file: that of run case `k` (from 1) of `case`, whose run file goes
/// by `run_name`; without one, of the default run case.
///
/// # Errors
/// A message that names what neither the run case nor the mass file gives.
pub fn case_lifts(
    speeds: &[f64],
    case: &Case,
    k: usize,
    run_name: &str,
) -> Result<Vec<AtSpeed>, String> {
    let (values, which) = values_of(case, k, run_name);
    let r = volar_aero::references(&case.avl.header);
    let refs = FlightReferences {
        sref: r.sref,
        cref: r.cref,
        bref: r.bref,
    };
    let mass = (case.mass.as_ref(), &*case.mass_path);
    let own = values[Parameter::Velocity as usize];
    let of = |(speed, cl): (f64, f64)| AtSpeed {
        speed,
        cl,
        over: if own > 0.0 { speed / own } else { 1.0 },
    };
    let lifts = level_lifts(speeds, (&values, &which), refs, mass)?;
    Ok(lifts.into_iter().map(of).collect())
}

/// The speed at which the weight of run case `k` (from 1) of `case` needs a
/// lift coefficient of 1, `sqrt(2 m g / (rho Sref))`, in the units of the mass
/// file (T3981). A mass, gravity or density of zero or less is the mass file's;
/// `None` where neither gives all three.
#[must_use]
pub fn unit_lift_speed(case: &Case, k: usize) -> Option<f64> {
    let values = match &case.run {
        RunFile::Read { tables, .. } => tables.parval[k - 1],
        _ => [0.0; IPTOT],
    };
    let mass = case.mass.as_ref();
    let own = MassValues::from_file(mass);
    let of = |p: Parameter, of_file: f64| {
        let given = values[p as usize];
        let found = if given > 0.0 {
            Some(given)
        } else {
            mass.map(|_| of_file)
        };
        found.filter(|x| *x > 0.0 && x.is_finite())
    };
    let weight = of(Parameter::Mass, own.mass)? * of(Parameter::Gravity, own.gravity)?;
    let density = of(Parameter::Density, own.density)?;
    let area = volar_aero::references(&case.avl.header).sref * own.length_unit * own.length_unit;
    let speed = (2.0 * weight / (density * area)).sqrt();
    (speed > 0.0 && speed.is_finite()).then_some(speed)
}

/// What the weight lacks of run case `k` (from 1) of `case`, whose run file goes
/// by `run_name`, where neither it nor the mass file gives a mass or a gravity.
#[must_use]
pub fn lacks_weight(case: &Case, k: usize, run_name: &str) -> Option<String> {
    let (values, which) = values_of(case, k, run_name);
    no_weight((&values, &which), (case.mass.as_ref(), &case.mass_path))
}

/// The velocity of run case `k` (from 1) of `case` for
/// [`crate::stall_table::StallWanted::own_speed`] (T4005).
///
/// # Errors
/// What it lacks: the weight that the speed at each angle carries, or the
/// velocity that the strips' Reynolds numbers are scaled from. `run_name` is
/// how the message names the run file.
pub fn own_speed(case: &Case, k: usize, run_name: &str) -> Result<f64, String> {
    let (values, which) = values_of(case, k, run_name);
    let needs = "the speed at each angle needs the airplane's";
    if let Some(lacks) = lacks_weight(case, k, run_name) {
        return Err(format!("{needs} mass and gravity: {lacks}"));
    }
    if unit_lift_speed(case, k).is_none() {
        return Err(format!("{needs} density: {which} has none above zero"));
    }
    let velocity = values[Parameter::Velocity as usize];
    if velocity > 0.0 {
        return Ok(velocity);
    }
    Err(format!(
        "the Reynolds numbers go with the speed from the run case's, and {which} has no velocity \
         above zero"
    ))
}

/// The parameters of run case `k` (from 1) of `case`, all zero without a run
/// file, and its name for a reader.
fn values_of(case: &Case, k: usize, run_name: &str) -> ([f64; IPTOT], String) {
    match &case.run {
        RunFile::Read { tables, .. } => {
            (tables.parval[k - 1], format!("run case {k} of {run_name}"))
        }
        _ => ([0.0; IPTOT], "the default run case".to_string()),
    }
}

/// [`lacks_weight`] of a run case's `values`; `case` says which it is.
fn no_weight(
    (values, case): (&[f64; IPTOT], &str),
    (mass, mass_path): (Option<&MassFile>, &Path),
) -> Option<String> {
    let own = MassValues::from_file(mass);
    let needed = [
        ("mass", Parameter::Mass, own.mass),
        ("gravity", Parameter::Gravity, own.gravity),
    ];
    let missing: Vec<&str> = (needed.into_iter())
        .filter(|(_, p, of_file)| {
            let given = values[*p as usize] > 0.0 || (mass.is_some() && *of_file > 0.0);
            !given
        })
        .map(|(name, ..)| name)
        .collect();
    let file = mass_path.display();
    let file = match mass {
        Some(_) => format!("{file} has none either"),
        None => format!("there is no mass file {file}"),
    };
    let missing = (!missing.is_empty()).then(|| missing.join(" and no "))?;
    Some(format!("{case} has no {missing} above zero and {file}"))
}

/// Each speed with the lift coefficient of level flight at it. `values` are
/// the run case's parameters, all zero without a run file; a mass, gravity or
/// density of zero or less is the mass file's. `refs` are in the model's
/// lengths, the speeds in the units of the mass file. (A run case without a
/// density has no Reynolds numbers and so no polars: that is told before.)
///
/// # Errors
/// A message that names what neither the run case (`case` says which) nor the
/// mass file gives.
fn level_lifts(
    speeds: &[f64],
    (values, case): (&[f64; IPTOT], &str),
    refs: FlightReferences,
    (mass, mass_path): (Option<&MassFile>, &Path),
) -> Result<Vec<(f64, f64)>, String> {
    if speeds.is_empty() {
        return Ok(Vec::new());
    }
    let own = MassValues::from_file(mass);
    if let Some(lacks) = no_weight((values, case), (mass, mass_path)) {
        return Err(format!(
            "--at-speed: the lift of level flight needs the airplane's mass and gravity: {lacks}"
        ));
    }
    let lift = |&speed: &f64| {
        let mut p = *values;
        p[Parameter::Velocity as usize] = speed;
        p[Parameter::Cl as usize] = 0.0;
        // No variable driven by a CL constraint, whose value it would take.
        let (mut icon, mut conval) = ([0; IVTOT], [0.0; ICTOT]);
        level_flight(&mut icon, &mut conval, &mut p, 1, refs, &own);
        (speed, p[Parameter::Cl as usize])
    };
    Ok(speeds.iter().map(lift).collect())
}
