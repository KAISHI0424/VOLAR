//! Root-locus tables (a VOLAR addition; AVL's MODE menu plots one run
//! case's eigenvalues at a time): the eigenvalues of SYSMAT's system over
//! a sweep of one run-case parameter, with each mode followed from one
//! row to the next.

use crate::eigen::{EigenError, Eigenvalue, eigenmodes, eigenvalues, pair_with_data};
use crate::names::{ModeName, mode_infos};
use crate::response::closed_loop;
use crate::sysmat::{Missing, NSYS, StateSpace, SysInputs, ip, sysmat};

/// One row of a root-locus table: the swept value and the eigenvalues,
/// one column per mode (`None` where a mode has no eigenvalue in this
/// row, as when a complex pair splits or `ETOL` drops a value).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LocusRow {
    /// The value of the swept parameter.
    pub value: f64,
    /// The eigenvalues, one column per followed mode.
    pub eigenvalues: Vec<Option<Eigenvalue>>,
    /// Each eigenvalue's mode by name, as [`mode_infos`] names those of the
    /// row's system together (T3289): `None` where there is no eigenvalue, or
    /// no eigenvector to name it by. A column can change its name along the
    /// sweep, as its eigenvalue's motion does.
    pub names: Vec<Option<ModeName>>,
}

/// Why a root locus stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum LocusError {
    /// SYSMAT refused a row (its value, and what was missing).
    Refused(f64, Vec<Missing>),
    /// The eigensolver failed on a row.
    Eigen(f64, EigenError),
    /// A level-flight sweep needs a positive run-case CL (the value held).
    NoLift(f64),
}

impl std::fmt::Display for LocusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(v, m) => write!(f, "SYSMAT refused the row at {v}: missing {m:?}"),
            Self::Eigen(v, e) => write!(f, "no eigenvalues at {v}: {}", e.0),
            Self::NoLift(cl) => write!(f, "level flight needs a positive CL, not {cl}"),
        }
    }
}

impl std::error::Error for LocusError {}

/// The eigenvalues of SYSMAT's system with run-case parameter `index`
/// (`PARVAL`, see [`ip`]) set to each of `values` in turn, every other
/// input kept. The first row holds [`eigenvalues`]' result in its order;
/// each later row puts each eigenvalue in the column of the nearest one of
/// the row before (closest pairs first, as [`pair_with_data`]), and an
/// eigenvalue left over starts a new column.
///
/// # Errors
/// When SYSMAT refuses a row or the eigensolver fails.
///
/// # Panics
/// When `index` is not a `PARVAL` index.
pub fn root_locus(
    inp: &SysInputs,
    index: usize,
    values: &[f64],
) -> Result<Vec<LocusRow>, LocusError> {
    inputs_locus(&sweep_inputs(inp, index, values))
}

/// The eigenvalues over a sweep of the flight speed in level flight: each
/// row sets `VEE` to its speed and the density to
/// `2 m g / (V^2 Sref CL)`, so lift equals weight at the run case's CL
/// (`PARVAL(IPCL)`, the trimmed value). Rows and columns as
/// [`root_locus`]'s; a row's `value` is its speed.
///
/// # Errors
/// When the run case's CL is not positive, SYSMAT refuses a row or the
/// eigensolver fails.
pub fn level_speed_locus(inp: &SysInputs, speeds: &[f64]) -> Result<Vec<LocusRow>, LocusError> {
    inputs_locus(&level_speed_inputs(inp, speeds)?)
}

/// The rows of [`level_speed_locus`]: a copy of `inp` per speed with
/// `VEE` set to it and the density to [`level_density`] at the run
/// case's CL, ready for [`inputs_locus`] or [`inputs_locus_with`].
///
/// # Errors
/// [`LocusError::NoLift`] when the run case's CL is not positive.
pub fn level_speed_inputs(
    inp: &SysInputs,
    speeds: &[f64],
) -> Result<Vec<(f64, SysInputs)>, LocusError> {
    let cl = inp.parval[ip::CL];
    if cl.is_nan() || cl <= 0.0 {
        return Err(LocusError::NoLift(cl));
    }
    Ok(rows_by(inp, speeds, |p, v| {
        p.parval[ip::VEE] = v;
        p.parval[ip::RHO] = level_density(p, v, cl);
    }))
}

/// The eigenvalues over a sweep of the mass with the radii of gyration
/// kept: each row sets the mass to its value and scales the six inertias
/// (`Ixx` ... `Izx`) by the same factor. Rows and columns as
/// [`root_locus`]'s; a row's `value` is its mass.
///
/// # Errors
/// When SYSMAT refuses a row (a zero mass) or the eigensolver fails.
pub fn mass_locus(inp: &SysInputs, masses: &[f64]) -> Result<Vec<LocusRow>, LocusError> {
    inputs_locus(&mass_inputs(inp, masses))
}

/// The rows of [`mass_locus`]: a copy of `inp` per mass with the mass set
/// and the six inertias scaled by the same factor, ready for
/// [`inputs_locus`] or [`inputs_locus_with`].
#[must_use]
pub fn mass_inputs(inp: &SysInputs, masses: &[f64]) -> Vec<(f64, SysInputs)> {
    let m0 = inp.parval[ip::MASS];
    rows_by(inp, masses, |p, m| {
        // At the run case's own mass the factor is exactly 1.
        let f = m / m0;
        p.parval[ip::MASS] = m;
        for k in ip::IXX..ip::IXX + 6 {
            p.parval[k] = inp.parval[k] * f;
        }
    })
}

/// The density at which lift equals weight at speed `v` and lift
/// coefficient `cl`: `2 m g / (v^2 Sref Lunit^2 cl)`.
#[must_use]
pub fn level_density(inp: &SysInputs, v: f64, cl: f64) -> f64 {
    let srefd = inp.sref * (inp.unitl * inp.unitl);
    2.0 * inp.parval[ip::MASS] * inp.parval[ip::GEE] / (v * v * srefd * cl)
}

/// The inputs of a sweep of run-case parameter `index` (`PARVAL`, see
/// [`ip`]): a copy of `inp` per value with that parameter set, ready for
/// [`inputs_locus`] or [`sweep_mode_table`].
///
/// # Panics
/// When `index` is not a `PARVAL` index.
#[must_use]
pub fn sweep_inputs(inp: &SysInputs, index: usize, values: &[f64]) -> Vec<(f64, SysInputs)> {
    assert!(index < ip::TOT, "PARVAL index {index}");
    values
        .iter()
        .map(|&v| {
            let mut p = inp.clone();
            p.parval[index] = v;
            (v, p)
        })
        .collect()
}

/// The named modes of each row of a sweep, as text for people: a `#`
/// header naming the parameter and the columns, then for each row one
/// line per mode with the row's value, the mode's name
/// ([`crate::names::mode_infos`] on that row's own system), eigenvalue,
/// natural frequency and damping ratio. Not in AVL.
///
/// # Errors
/// When SYSMAT refuses a row or the eigensolver fails.
pub fn sweep_mode_table(parameter: &str, rows: &[(f64, SysInputs)]) -> Result<String, LocusError> {
    let mut out = format!(
        "# modes over {parameter}\n# {:>13}  {:<13}{:>15} {:>15} {:>12} {:>9}\n",
        parameter, "mode", "real", "imag", "freq rad/s", "damping"
    );
    for (value, p) in rows {
        let value = *value;
        let system = sysmat(p).map_err(|m| LocusError::Refused(value, m))?;
        let vee = p.parval[ip::VEE];
        let modes = crate::eigen::eigenmodes(&system.a, vee, p.bref, p.unitl)
            .map_err(|e| LocusError::Eigen(value, e))?;
        for (m, i) in modes.iter().zip(crate::names::mode_infos(&modes, vee)) {
            out.push_str(&format!(
                "  {value:>13.6e}  {:<13}{:>15.7e} {:>15.7e} {:>12.5e} {:>9.5}\n",
                i.name.label(),
                m.value.re,
                m.value.im,
                i.natural_frequency,
                i.damping_ratio
            ));
        }
    }
    Ok(out)
}

/// The rows of a sweep: `set` puts each value into a copy of `inp`.
fn rows_by(
    inp: &SysInputs,
    values: &[f64],
    set: impl Fn(&mut SysInputs, f64),
) -> Vec<(f64, SysInputs)> {
    values
        .iter()
        .map(|&value| {
            let mut p = inp.clone();
            set(&mut p, value);
            (value, p)
        })
        .collect()
}

/// A root locus from SYSMAT inputs built by the caller, one per row: for a
/// sweep that changes the aerodynamics (such as the CG position, which
/// needs a new trim and solve per row; the solver is not part of this
/// crate). Each pair is the row's value and its inputs; rows and columns
/// as [`root_locus`]'s.
///
/// # Errors
/// When SYSMAT refuses a row or the eigensolver fails.
pub fn inputs_locus(rows: &[(f64, SysInputs)]) -> Result<Vec<LocusRow>, LocusError> {
    inputs_locus_with(rows, sysmat)
}

/// [`inputs_locus`] with each row's system built by `build` instead of
/// SYSMAT: for APPMAT's approximate system (`|p| appmat(p, r)`, `r` the
/// residuals to keep). Its refusals are [`LocusError::Refused`] too.
///
/// # Errors
/// When `build` refuses a row or the eigensolver fails.
pub fn inputs_locus_with(
    rows: &[(f64, SysInputs)],
    build: impl Fn(&SysInputs) -> Result<StateSpace, Vec<Missing>>,
) -> Result<Vec<LocusRow>, LocusError> {
    followed(rows.iter().map(|&(value, ref p)| {
        let system = build(p).map_err(|m| LocusError::Refused(value, m))?;
        let found = named(&system.a, p).map_err(|e| LocusError::Eigen(value, e))?;
        Ok((value, found))
    }))
}

/// The root locus over the gain of a damper (T3174): the control `control`
/// moves by minus each of `gains` times the state `state`, so that a row's
/// system is [`closed_loop`]'s of `system`, whose inputs are `inp`. Rows and
/// columns as [`root_locus`]'s; the row of a gain of zero holds the
/// eigenvalues of `system` itself.
///
/// # Errors
/// When the eigensolver fails.
///
/// # Panics
/// As [`closed_loop`].
pub fn gain_locus(
    system: &StateSpace,
    inp: &SysInputs,
    (state, control): (usize, usize),
    gains: &[f64],
) -> Result<Vec<LocusRow>, LocusError> {
    followed(gains.iter().map(|&k| {
        let closed = closed_loop(&system.a, &system.b, (state, control), k);
        let found = named(&closed, inp);
        Ok((k, found.map_err(|e| LocusError::Eigen(k, e))?))
    }))
}

/// An eigenvalue and its mode's name, if it has an eigenvector.
type Named = (Eigenvalue, Option<ModeName>);

/// The eigenvalues of `a`, the system of the inputs `p` (with a loop closed
/// or not), each with its mode's name.
fn named(a: &[[f64; NSYS]; NSYS], p: &SysInputs) -> Result<Vec<Named>, EigenError> {
    let vee = p.parval[ip::VEE];
    let values = eigenvalues(a, vee, p.bref, p.unitl)?;
    // The eigenvectors are for the names only: a row without them keeps its
    // eigenvalues.
    let modes = eigenmodes(a, vee, p.bref, p.unitl).unwrap_or_default();
    let infos = mode_infos(&modes, vee);
    let theirs: Vec<Eigenvalue> = modes.iter().map(|m| m.value).collect();
    let mut names = vec![None; values.len()];
    for &(i, j, _) in &pair_with_data(&values, &theirs).pairs {
        names[i] = Some(infos[j].name);
    }
    Ok(values.into_iter().zip(names).collect())
}

/// The rows of a locus from each one's value and named eigenvalues, which are
/// put in the columns of the row before ([`follow`]).
fn followed(
    rows: impl Iterator<Item = Result<(f64, Vec<Named>), LocusError>>,
) -> Result<Vec<LocusRow>, LocusError> {
    let mut out: Vec<LocusRow> = Vec::new();
    for row in rows {
        let (value, found) = row?;
        let columns: Vec<Option<Named>> = match out.last() {
            None => found.into_iter().map(Some).collect(),
            Some(prev) => follow(&prev.eigenvalues, &found),
        };
        out.push(LocusRow {
            value,
            eigenvalues: columns.iter().map(|c| c.map(|(e, _)| e)).collect(),
            names: columns.iter().map(|c| c.and_then(|(_, n)| n)).collect(),
        });
    }
    // Earlier rows get empty cells for the columns started later.
    let width = out.last().map_or(0, |r| r.eigenvalues.len());
    for r in &mut out {
        r.eigenvalues.resize(width, None);
        r.names.resize(width, None);
    }
    Ok(out)
}

/// Puts `found` in the columns of `prev` by nearest value; leftovers go to
/// new columns.
fn follow(prev: &[Option<Eigenvalue>], found: &[Named]) -> Vec<Option<Named>> {
    let cols: Vec<usize> = (0..prev.len()).filter(|&c| prev[c].is_some()).collect();
    let known: Vec<Eigenvalue> = cols.iter().filter_map(|&c| prev[c]).collect();
    let values: Vec<Eigenvalue> = found.iter().map(|(e, _)| *e).collect();
    let pairing = pair_with_data(&values, &known);
    let mut row = vec![None; prev.len()];
    for &(i, j, _) in &pairing.pairs {
        row[cols[j]] = Some(found[i]);
    }
    for &i in &pairing.unpaired_computed {
        row.push(Some(found[i]));
    }
    row
}

/// The text of a root-locus table: a `#` header naming the parameter and
/// the columns, then one line per row with the value and each column's
/// real and imaginary parts (`ES15.7` style; a missing cell prints `-`).
#[must_use]
pub fn locus_table(parameter: &str, rows: &[LocusRow]) -> String {
    let width = rows.first().map_or(0, |r| r.eigenvalues.len());
    let mut out = format!("# root locus over {parameter}\n# {:>13}", parameter);
    for c in 1..=width {
        out.push_str(&format!(
            " {:>15} {:>15}",
            format!("re{c}"),
            format!("im{c}")
        ));
    }
    out.push('\n');
    let num = |x: f64| format!(" {x:>15.7e}");
    for r in rows {
        out.push_str(&format!("  {:>13.6e}", r.value));
        for e in &r.eigenvalues {
            match e {
                Some(e) => {
                    out.push_str(&num(e.re));
                    out.push_str(&num(e.im));
                }
                None => out.push_str(&format!(" {:>15} {:>15}", "-", "-")),
            }
        }
        out.push('\n');
    }
    out
}
