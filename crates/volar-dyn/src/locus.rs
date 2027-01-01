//! Root-locus tables (a VOLAR addition; AVL's MODE menu plots one run
//! case's eigenvalues at a time): the eigenvalues of SYSMAT's system over
//! a sweep of one run-case parameter, with each mode followed from one
//! row to the next.

use crate::eigen::{
    ETOL, EigenError, Eigenvalue, airplane_modes, eigenmodes, eigenvalues, moving_modes,
    pair_with_data,
};
use crate::names::{ModeInfo, ModeName, mode_infos, time_scales};
use crate::response::closed_loop;
use crate::sysmat::{Missing, StateSpace, SysInputs, ip, not_positive, sysmat};
use crate::washout::{LaggedLoop, OwnRoots, RowSystem, WashedLoop};
use volar_math::Portable;

/// One row of a root-locus table: the swept value and the eigenvalues,
/// one column per mode (`None` where a mode has no eigenvalue in this
/// row: `ETOL` dropped one next to zero). A complex pair that splits goes on
/// as two real modes in its two columns, the larger in that of the positive
/// frequency.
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
    /// Each eigenvalue's mode with its frequency, damping and time scales, as
    /// `names` has its name (T3299).
    pub infos: Vec<Option<ModeInfo>>,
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
            Self::Refused(v, m) => write!(f, "SYSMAT refused the row at {v}: {}", not_positive(m)),
            Self::Eigen(v, e) => write!(f, "no eigenvalues at {v}: {}", e.0),
            Self::NoLift(cl) => write!(f, "level flight needs a positive CL, not {cl}"),
        }
    }
}

impl std::error::Error for LocusError {}

/// The eigenvalues of SYSMAT's system with run-case parameter `index`
/// (`PARVAL`, see [`ip`]) set to each of `values` in turn, every other
/// input kept. The first row holds [`eigenvalues`]' result by real part, the
/// positive imaginary part of a pair first, as `volar modes` lists it (T3325:
/// the eigensolver's own order depends on the processor);
/// each later row puts each eigenvalue in the column of the nearest one of
/// the row before (closest pairs first, as [`pair_with_data`]), with the halves
/// of an oscillation kept together and real roots by their names, and an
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
        let found = named(&system.a.into(), p, false).map_err(|e| LocusError::Eigen(value, e))?;
        Ok((value, found))
    }))
}

/// [`inputs_locus`] of rows whose systems the caller has built already, each
/// row its value, its system and the inputs that is of (T3287): for a sweep
/// that solves and trims each row, such as `volar locus --cg`, whose systems
/// can hold rate terms or be APPMAT's.
///
/// # Errors
/// When the eigensolver fails.
pub fn systems_locus(rows: &[(f64, &StateSpace, &SysInputs)]) -> Result<Vec<LocusRow>, LocusError> {
    followed(rows.iter().map(|&(value, system, p)| {
        let found = named(&system.a.into(), p, false).map_err(|e| LocusError::Eigen(value, e))?;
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
        let found = named(&closed.into(), inp, false);
        Ok((k, found.map_err(|e| LocusError::Eigen(k, e))?))
    }))
}

/// [`gain_locus`] of a damper with a washout filter of the time constant
/// `time`, in seconds ([`crate::response::washed_loop`], T3343). A row has one
/// eigenvalue more, the filter's own ([`WashedLoop::filter_root`]), which is
/// named [`ModeName::Filter`]; the others have the names of the airplane's
/// modes, by what the airplane does in them. Where the filter's and a real mode
/// of the airplane are one oscillation, the half with the positive frequency
/// has the filter's name and the other keeps the airplane's (T3362), or the other
/// way round where the row before has the filter in that column (T3785). A filter so slow that its
/// eigenvalue is under AVL's size limit has none.
///
/// # Errors
/// When the eigensolver fails.
///
/// # Panics
/// As [`crate::response::washed_loop`].
pub fn washed_gain_locus(
    system: &StateSpace,
    inp: &SysInputs,
    at: (usize, usize),
    time: f64,
    gains: &[f64],
) -> Result<Vec<LocusRow>, LocusError> {
    followed(gains.iter().map(|&k| {
        let washed = WashedLoop::new(system, at, k, time);
        let found = named(&washed.into(), inp, false);
        Ok((k, found.map_err(|e| LocusError::Eigen(k, e))?))
    }))
}

/// [`gain_locus`] of a damper whose control follows with the lag of a servo
/// ([`crate::response::lagged_loop`], T3362): `lags` are the washout filter's
/// time constant, endless for none, and the servo's, in seconds. A row has the
/// servo's own eigenvalue too ([`LaggedLoop::own_roots`]), which is named
/// [`ModeName::Servo`]. Where the filter's and the servo's are one
/// oscillation, the half with the positive frequency has the filter's name;
/// where one of them and a real mode of the airplane are, the other half has
/// the airplane's, as in [`washed_gain_locus`]. A name that stands in one of the
/// two columns in the row before stays there (T3785).
///
/// # Errors
/// When the eigensolver fails.
///
/// # Panics
/// As [`crate::response::lagged_loop`].
pub fn lagged_gain_locus(
    system: &StateSpace,
    inp: &SysInputs,
    at: (usize, usize),
    lags: (f64, f64),
    gains: &[f64],
) -> Result<Vec<LocusRow>, LocusError> {
    followed(gains.iter().map(|&k| {
        let lagged = LaggedLoop::new(system, at, k, lags);
        let found = named(&lagged.into(), inp, false);
        Ok((k, found.map_err(|e| LocusError::Eigen(k, e))?))
    }))
}

/// The eigenvalues of `system`, that of the inputs `p`, that AVL keeps, or
/// with `all` every one that is not exactly zero, as those of the position
/// and the heading are.
fn roots_of(system: &RowSystem, p: &SysInputs, all: bool) -> Result<Vec<Eigenvalue>, EigenError> {
    let vee = if all { 0.0 } else { p.parval[ip::VEE] };
    let mut found = match system {
        RowSystem::Plain(a) => eigenvalues(a, vee, p.bref, p.unitl),
        RowSystem::Washed(washed) => eigenvalues(&washed.system(), vee, p.bref, p.unitl),
        RowSystem::Lagged(lagged) => eigenvalues(&lagged.system(), vee, p.bref, p.unitl),
    }?;
    if all {
        found.retain(|e| e.re != 0.0 || e.im != 0.0);
    }
    Ok(found)
}

/// An eigenvalue and its named mode, if it has an eigenvector.
pub(crate) type Named = (Eigenvalue, Option<ModeInfo>);

/// The mode's name of a [`Named`].
fn name_of(n: &Named) -> Option<ModeName> {
    n.1.map(|info| info.name)
}

/// The eigenvalues of `system`, that of the inputs `p` (with a loop closed
/// or not), each with its named mode; with `all`, those under AVL's size limit
/// too. By real part, the positive imaginary part of a pair first.
pub(crate) fn named(
    system: &RowSystem,
    p: &SysInputs,
    all: bool,
) -> Result<Vec<Named>, EigenError> {
    let vee = p.parval[ip::VEE];
    let mut values = roots_of(system, p, all)?;
    values.sort_by(|a, b| a.re.total_cmp(&b.re).then(b.im.total_cmp(&a.im)));
    // The eigenvectors are for the names only: a row without them keeps its
    // eigenvalues.
    let units = (vee, p.bref, p.unitl);
    let mut own = OwnRoots {
        filter: None,
        servo: None,
    };
    let modes = match system {
        RowSystem::Plain(a) if all => moving_modes(a),
        RowSystem::Plain(a) => eigenmodes(a, vee, p.bref, p.unitl),
        RowSystem::Washed(washed) => {
            own.filter = washed.filter_root()?;
            airplane_modes(&washed.system(), units, all, |e| {
                own_name(&own, e, &values).is_some()
            })
        }
        RowSystem::Lagged(lagged) => {
            own = lagged.own_roots()?;
            airplane_modes(&lagged.system(), units, all, |e| {
                own_name(&own, e, &values).is_some()
            })
        }
    };
    let mut modes = modes.unwrap_or_default();
    let theirs: Vec<Eigenvalue> = modes.iter().map(|m| m.value).collect();
    // The airplane's half of an oscillation with the filter or the servo is
    // its real mode that met them, and goes by the name of that.
    for mode in &mut modes {
        let e = mode.value;
        if [own.filter, own.servo]
            .into_iter()
            .flatten()
            .any(|r| same_mode(&e, &r, &values))
        {
            mode.value = Eigenvalue {
                re: e.re.phypot(e.im).copysign(e.re),
                im: 0.0,
            };
        }
    }
    let infos = mode_infos(&modes, vee);
    let mut names = vec![None; values.len()];
    let mut rest: Vec<usize> = Vec::new();
    for (i, value) in values.iter().enumerate() {
        if let Some(mut name) = own_name(&own, value, &values) {
            // Of two equal real ones the second is the servo's.
            let first = names[..i]
                .iter()
                .flatten()
                .any(|n: &ModeInfo| n.name == name);
            if first && value.im == 0.0 && own.servo == own.filter {
                name = ModeName::Servo;
            }
            names[i] = Some(time_scales(*value, name));
        } else {
            rest.push(i);
        }
    }
    let left: Vec<Eigenvalue> = rest.iter().map(|&i| values[i]).collect();
    for &(i, j, _) in &pair_with_data(&left, &theirs).pairs {
        names[rest[i]] = Some(match theirs[j] == modes[j].value {
            true => infos[j],
            false => time_scales(left[i], infos[j].name),
        });
    }
    Ok(values.into_iter().zip(names).collect())
}

/// Whose the mode of the eigenvalue `e` of a loop is, one of `values`: the
/// washout filter's, the servo's or, `None`, the airplane's. Of an oscillation
/// that two of them share, the half with the positive frequency is the filter's
/// or else the servo's.
fn own_name(own: &OwnRoots, e: &Eigenvalue, values: &[Eigenvalue]) -> Option<ModeName> {
    let is = |root: Option<Eigenvalue>| root.is_some_and(|r| same_mode(e, &r, values));
    match (is(own.filter), is(own.servo)) {
        (true, true) if e.im < 0.0 => Some(ModeName::Servo),
        // The other half is the airplane's real mode that they met.
        _ if e.im < 0.0 => None,
        (true, _) => Some(ModeName::Filter),
        (false, true) => Some(ModeName::Servo),
        (false, false) => None,
    }
}

/// Whether the eigenvalue `e`, from the eigenvectors' solver or the other one,
/// is the mode of `root`, one of `values`, or the other half of its
/// oscillation: no other of `values` is nearer to `e`.
fn same_mode(e: &Eigenvalue, root: &Eigenvalue, values: &[Eigenvalue]) -> bool {
    let far = |o: &Eigenvalue| (e.re - o.re).phypot(e.im.abs() - o.im.abs());
    values.iter().all(|o| far(root) <= far(o))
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
            Some(prev) => names_stay(prev, follow(prev, &found)),
        };
        out.push(LocusRow {
            value,
            eigenvalues: columns.iter().map(|c| c.map(|(e, _)| e)).collect(),
            names: (columns.iter())
                .map(|c| c.as_ref().and_then(name_of))
                .collect(),
            infos: columns.iter().map(|c| c.and_then(|(_, n)| n)).collect(),
        });
    }
    // Earlier rows get empty cells for the columns started later.
    let width = out.last().map_or(0, |r| r.eigenvalues.len());
    for r in &mut out {
        r.eigenvalues.resize(width, None);
        r.names.resize(width, None);
        r.infos.resize(width, None);
    }
    Ok(out)
}

/// Puts `found` in the columns of `prev` by nearest value; leftovers go to
/// new columns. Two things keep the modes together over a wide step (T3327):
/// where the halves of an oscillation would part, whole oscillations are
/// placed first ([`whole_pairs_first`]), and real roots keep their names
/// ([`reals_by_name`]). Where an oscillation parts into two real roots, or two
/// real ones meet, the larger goes with the positive frequency
/// ([`larger_with_upper`]).
fn follow(prev: &LocusRow, found: &[Named]) -> Vec<Option<Named>> {
    let width = prev.eigenvalues.len();
    let named = |c: usize| Some((c, prev.eigenvalues[c]?, prev.infos[c]));
    let before: Vec<(usize, Eigenvalue, Option<ModeInfo>)> = (0..width).filter_map(named).collect();
    let known: Vec<Eigenvalue> = before.iter().map(|b| b.1).collect();
    let values: Vec<Eigenvalue> = found.iter().map(|(e, _)| *e).collect();
    let pairing = pair_with_data(&values, &known);
    let mut places: Vec<(usize, usize)> = pairing.pairs.iter().map(|p| (p.0, p.1)).collect();
    if parted(&values, &known, &places) {
        places = whole_pairs_first(&values, &known);
    }
    let theirs: Vec<Named> = before.iter().map(|b| (b.1, b.2)).collect();
    reals_by_name(found, &theirs, &mut places);
    larger_with_upper(&values, &known, &mut places);
    let mut row = vec![None; width];
    for &(i, j) in &places {
        row[before[j].0] = Some(found[i]);
    }
    let placed = |i: usize| places.iter().any(|p| p.0 == i);
    row.extend(
        (0..found.len())
            .filter(|&i| !placed(i))
            .map(|i| Some(found[i])),
    );
    row
}

/// The two halves of an oscillation have two names where the filter's or the
/// servo's mode shares it with another ([`own_name`]). They are one motion, so
/// the filter's and the servo's name stay in the column that had them in the row
/// `prev` (T3785), whatever the other half is called there; a pair that starts
/// here keeps the names it has.
fn names_stay(prev: &LocusRow, mut row: Vec<Option<Named>>) -> Vec<Option<Named>> {
    let filled: Vec<usize> = (0..row.len()).filter(|&c| row[c].is_some()).collect();
    let values: Vec<Eigenvalue> = row.iter().flatten().map(|(e, _)| *e).collect();
    for (up, down) in oscillations(&values) {
        let (up, down) = (filled[up], filled[down]);
        let now = [up, down].map(|c| row[c].as_ref().and_then(name_of));
        let [Some(a), Some(b)] = now else {
            continue;
        };
        let stays = |c: usize, name: ModeName| {
            !name.is_airplanes() && prev.names.get(c).copied().flatten() == Some(name)
        };
        let kept = |upper, lower| u8::from(stays(up, upper)) + u8::from(stays(down, lower));
        if kept(b, a) > kept(a, b) {
            for (c, name) in [(up, b), (down, a)] {
                if let Some((_, Some(info))) = &mut row[c] {
                    info.name = name;
                }
            }
        }
    }
    row
}

/// Each oscillation of `values`: its half with the positive imaginary part and
/// the other one.
fn oscillations(values: &[Eigenvalue]) -> Vec<(usize, usize)> {
    let mirrored = |a: Eigenvalue, b: Eigenvalue| a.re == b.re && a.im == -b.im;
    (0..values.len())
        .filter(|&i| values[i].im > 0.0)
        .filter_map(|i| {
            let other = (0..values.len()).find(|&k| mirrored(values[k], values[i]))?;
            Some((i, other))
        })
        .collect()
}

/// Whether `places` (an index into `values`, one into `known`) puts one half of
/// an oscillation into a column that held a half of another and the other half
/// somewhere else. Two columns of real roots may become an oscillation.
fn parted(values: &[Eigenvalue], known: &[Eigenvalue], places: &[(usize, usize)]) -> bool {
    let before = oscillations(known);
    let mate = |j: usize| {
        let of = before.iter().find(|p| p.0 == j || p.1 == j)?;
        Some(if of.0 == j { of.1 } else { of.0 })
    };
    let at = |i: usize| places.iter().find(|p| p.0 == i).map(|p| p.1);
    oscillations(values).iter().any(|&(a, b)| {
        let (a, b) = (at(a), at(b));
        let split =
            |x: Option<usize>, y: Option<usize>| x.and_then(mate).is_some_and(|m| y != Some(m));
        split(a, b) || split(b, a)
    })
}

/// Among the real roots of `found` that `places` puts into columns of real
/// roots (`known`), gives each name that as many of both have its own columns:
/// the short period and the roll mode may pass each other. Of several with one
/// name, and of those left, the least goes to the least.
fn reals_by_name(found: &[Named], known: &[Named], places: &mut [(usize, usize)]) {
    let ks: Vec<usize> = (0..places.len())
        .filter(|&k| found[places[k].0].0.im == 0.0 && known[places[k].1].0.im == 0.0)
        .collect();
    let new: Vec<usize> = ks.iter().map(|&k| places[k].0).collect();
    let old: Vec<usize> = ks.iter().map(|&k| places[k].1).collect();
    let count = |of: &[Named], at: &[usize], name: Option<ModeName>| {
        at.iter().filter(|&&k| name_of(&of[k]) == name).count()
    };
    // The names that stay come first, each on its own; the rest is one group.
    let ordered = |of: &[Named], at: &[usize]| {
        let group = |k: usize| {
            let name = name_of(&of[k]);
            let stays = count(found, &new, name) == count(known, &old, name);
            name.filter(|_| stays).map_or(u8::MAX, |n| n as u8)
        };
        let mut at = at.to_vec();
        at.sort_by(|&a, &b| {
            let by_value = of[a].0.re.total_cmp(&of[b].0.re);
            group(a).cmp(&group(b)).then(by_value)
        });
        at
    };
    let (is, js) = (ordered(found, &new), ordered(known, &old));
    for (k, (i, j)) in ks.into_iter().zip(is.into_iter().zip(js)) {
        places[k] = (i, j);
    }
}

/// Where the columns of an oscillation go on as two real roots, puts the larger
/// into the column of the half with the positive frequency, and where two real
/// roots become an oscillation, that half into the column of the larger. Nearest
/// values can't tell, since both halves are as near to either root. The rule of
/// [`crate::eigen::track_modes`] (T3765).
fn larger_with_upper(values: &[Eigenvalue], known: &[Eigenvalue], places: &mut [(usize, usize)]) {
    let real = |e: &Eigenvalue| e.im == 0.0;
    for (up, down) in oscillations(known) {
        let at = |j: usize| places.iter().position(|p| p.1 == j);
        if let (Some(x), Some(y)) = (at(up), at(down)) {
            let (a, b) = (places[x].0, places[y].0);
            if real(&values[a]) && real(&values[b]) && values[a].re < values[b].re {
                (places[x].0, places[y].0) = (b, a);
            }
        }
    }
    for (up, down) in oscillations(values) {
        let at = |i: usize| places.iter().position(|p| p.0 == i);
        if let (Some(x), Some(y)) = (at(up), at(down)) {
            let (a, b) = (places[x].1, places[y].1);
            if real(&known[a]) && real(&known[b]) && known[a].re < known[b].re {
                (places[x].1, places[y].1) = (b, a);
            }
        }
    }
}

/// The places of [`follow`] with the oscillations of `values` in those of
/// `known` first, nearest first, and then what is left by nearest value.
fn whole_pairs_first(values: &[Eigenvalue], known: &[Eigenvalue]) -> Vec<(usize, usize)> {
    let (new, old) = (oscillations(values), oscillations(known));
    let upper = |of: &[Eigenvalue], pairs: &[(usize, usize)]| -> Vec<Eigenvalue> {
        pairs.iter().map(|p| of[p.0]).collect()
    };
    let mut places = Vec::new();
    for (i, j, _) in pair_with_data(&upper(values, &new), &upper(known, &old)).pairs {
        places.push((new[i].0, old[j].0));
        places.push((new[i].1, old[j].1));
    }
    let left = |n: usize, taken: &dyn Fn(&(usize, usize)) -> usize| -> Vec<usize> {
        (0..n)
            .filter(|k| places.iter().all(|p| taken(p) != *k))
            .collect()
    };
    let (is, js) = (left(values.len(), &|p| p.0), left(known.len(), &|p| p.1));
    let of = |all: &[Eigenvalue], ks: &[usize]| -> Vec<Eigenvalue> {
        ks.iter().map(|&k| all[k]).collect()
    };
    let rest = pair_with_data(&of(values, &is), &of(known, &js)).pairs;
    places.extend(rest.iter().map(|&(i, j, _)| (is[i], js[j])));
    places
}

/// Where along a locus a mode turns unstable, or stable again
/// ([`locus_crossings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LocusCrossing {
    /// The swept value at which its real part is zero.
    pub value: f64,
    /// Its frequency there, rad/s: 0 for a real root.
    pub frequency: f64,
    /// Its name there ([`mode_infos`]); `None` without an eigenvector.
    pub name: Option<ModeName>,
    /// Whether it turns unstable along the sweep, not stable.
    pub destabilizing: bool,
}

/// How often one interval between two values is searched again past a
/// crossing found in it: more than there are modes.
pub(crate) const MOST_CROSSINGS: usize = 16;

/// What one system of the search for crossings has: its value and its
/// eigenvalues, all of them ([`roots_of`]) and those that AVL keeps.
#[derive(Clone)]
struct Probe {
    x: f64,
    all: Vec<Eigenvalue>,
    kept: Vec<Eigenvalue>,
    /// Whether each of `all` is a mode, slow as it may be, and none the
    /// round-off of a zero: the sizes of the two are far apart
    /// ([`ROUND_OFF`]).
    modes: bool,
}

/// The share of AVL's size limit of an eigenvalue ([`ETOL`]) below which one is
/// taken for the round-off of a zero: those come out some 1e-13 of the limit
/// and smaller.
const ROUND_OFF: f64 = 1e-6;

/// Whether each of the eigenvalues `all` ([`roots_of`]) of the system of the
/// inputs `p` is a mode, slow as it may be, and none the round-off of a zero.
pub(crate) fn only_modes(all: &[Eigenvalue], p: &SysInputs) -> bool {
    let limit = ROUND_OFF * ETOL * p.parval[ip::VEE] / (p.bref * p.unitl);
    all.iter().all(|e| e.re.phypot(e.im) >= limit)
}

impl Probe {
    fn roots(&self, all: bool) -> &[Eigenvalue] {
        if all { &self.all } else { &self.kept }
    }

    /// How many modes are unstable.
    fn unstable(&self, all: bool) -> usize {
        self.roots(all).iter().filter(|e| e.re > 0.0).count()
    }

    /// The eigenvalue next to the imaginary axis.
    fn nearest(&self, all: bool) -> Option<Eigenvalue> {
        let near = |a: &&Eigenvalue, b: &&Eigenvalue| a.re.abs().total_cmp(&b.re.abs());
        self.roots(all).iter().min_by(near).copied()
    }
}

/// The share of the way from `lo` to `hi` at which the search for a crossing
/// looks next, its `step`th look: in turn where it is `expected`, twice as far
/// from the closer one, so that it is soon between two near values, and the
/// middle, which is also where none is expected. Never closer than `least` to
/// either.
pub(crate) fn next_look(expected: Option<f64>, step: usize, least: f64) -> f64 {
    let share = match (expected, step % 3) {
        (Some(at), 0) => at,
        (Some(at), 1) if at < 0.5 => 2.0 * at,
        (Some(at), 1) => 2.0 * at - 1.0,
        _ => 0.5,
    };
    if share.is_nan() {
        return 0.5;
    }
    share.max(least).min(1.0 - least)
}

/// Where the number of unstable modes changes along the sweep of `values`, in
/// that order, each place found by narrowing the interval of two neighbouring
/// values until it is `1e-12` of it (T3292), in about a dozen systems where the
/// mode that crosses is the one nearest to the axis (T3304). `system_at` gives
/// the system at a value, its matrix and its inputs. Between two values of which
/// as many modes are unstable nothing is looked for: two crossings there that
/// undo each other stay unseen, and need a finer sweep. Beside another crossing
/// they are found where one of the systems of its search lies between them
/// (T3446).
///
/// AVL's size limit of an eigenvalue, which drops a slow mode before it gets to
/// zero, is left out wherever all it drops at the two values is such a mode and
/// not the round-off of a zero, so that the place does not depend on how close
/// the values are.
///
/// # Errors
/// What `system_at` refuses, or when the eigensolver fails.
pub fn locus_crossings<S: Into<RowSystem>>(
    values: &[f64],
    system_at: impl Fn(f64) -> Result<(S, SysInputs), LocusError>,
) -> Result<Vec<LocusCrossing>, LocusError> {
    let look = |x: f64| -> Result<Probe, LocusError> {
        let (system, p) = system_at(x)?;
        let system = system.into();
        let of = |all: bool| roots_of(&system, &p, all).map_err(|e| LocusError::Eigen(x, e));
        let (all, kept) = (of(true)?, of(false)?);
        let modes = only_modes(&all, &p);
        Ok(Probe {
            x,
            all,
            kept,
            modes,
        })
    };
    let mut out = Vec::new();
    let Some((first, rest)) = values.split_first().filter(|(_, rest)| !rest.is_empty()) else {
        return Ok(out);
    };
    let mut next = look(*first)?;
    for &to in rest {
        let from = std::mem::replace(&mut next, look(to)?);
        let whole = to - from.x;
        let all = from.modes && next.modes;
        // Every system looked at stays, in the sweep's order: one that another
        // search passed can show a crossing before or after it (T3446).
        let mut probes = vec![from, next.clone()];
        // How many of them are before the place where the next search starts.
        let mut done = 0;
        for _ in 0..MOST_CROSSINGS {
            let changes = |w: &[Probe]| w[0].unstable(all) != w[1].unstable(all);
            let Some(ahead) = probes[done..].windows(2).position(changes) else {
                break;
            };
            let mut k = done + ahead;
            let start = probes[k].unstable(all);
            for step in 0.. {
                let (lo, end) = (&probes[k], &probes[k + 1]);
                let width = end.x - lo.x;
                if width.abs() <= 1e-12 * whole.abs() {
                    break;
                }
                let re = |p: &Probe| p.nearest(all).map_or(f64::NAN, |e| e.re);
                let least = 0.5e-12 * (whole / width).abs();
                // Where the line through the two real parts nearest to the
                // axis meets it; two of one sign are those of two modes.
                let (a, b) = (re(lo), re(end));
                let meets = (a * b < 0.0).then(|| a / (a - b));
                let x = lo.x + next_look(meets, step, least) * width;
                if x == lo.x || x == end.x {
                    break;
                }
                let probe = look(x)?;
                let same = probe.unstable(all) == start;
                probes.insert(k + 1, probe);
                k += usize::from(same);
            }
            done = k + 1;
            let (lo, end) = (&probes[k], &probes[k + 1]);
            // The mode that crosses is the one next to the axis on either
            // side: at the value itself it can be zero, as those of the
            // position and the heading are.
            let sides = [end.nearest(all), lo.nearest(all)];
            let near = |a: &Eigenvalue, b: &Eigenvalue| a.re.abs().total_cmp(&b.re.abs());
            let root = sides.into_iter().flatten().min_by(near);
            let mut crossing = LocusCrossing {
                value: end.x,
                frequency: f64::NAN,
                name: None,
                destabilizing: end.unstable(all) > start,
            };
            if let Some(root) = root {
                crossing.frequency = root.im.abs();
                // Its name is read a little beside the crossing: the rates of
                // a motion that stands still are the round-off of zero.
                let beside = 1e-6 * whole;
                let within = (to - end.x).abs() > beside.abs();
                let x = if within {
                    end.x + beside
                } else {
                    lo.x - beside
                };
                let (system, p) = system_at(x)?;
                let theirs = named(&system.into(), &p, all).map_err(|e| LocusError::Eigen(x, e))?;
                let far = |e: &Eigenvalue| e.re.phypot(e.im - crossing.frequency);
                let same = theirs
                    .iter()
                    .min_by(|(a, _), (b, _)| far(a).total_cmp(&far(b)));
                crossing.name = same.and_then(name_of);
            }
            out.push(crossing);
        }
    }
    Ok(out)
}

/// The lines under a root-locus table that say where its modes turn unstable
/// or stable ([`locus_crossings`]), each a comment as the table's header is.
#[must_use]
pub fn crossings_text(parameter: &str, crossings: &[LocusCrossing]) -> String {
    if crossings.is_empty() {
        return "# no mode turns unstable or stable\n".into();
    }
    let line = |c: &LocusCrossing| {
        let name = c.name.map_or("mode", ModeName::label);
        let turns = if c.destabilizing {
            "unstable"
        } else {
            "stable"
        };
        let w = c.frequency;
        format!(
            "# the {name} turns {turns} at {parameter} {:.6e}, omega {w:.6e}\n",
            c.value
        )
    };
    crossings.iter().map(line).collect()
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
