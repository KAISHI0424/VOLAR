//! Sweep output (improvement plan B5): one CSV row per state of a batch
//! ([`crate::Prepared::solve_batch`]), the inputs then the totals and the
//! Trefftz-plane values, with a reader. VOLAR's own format; AVL has none.

use crate::exec::{AxisOptions, OperatingPoint, Solution, SolveError};
use crate::pull_up::{Pull, per_g};
use crate::sfforc::References;
use volar_io::run::pull_up::PullUp;
use volar_math::Portable;

/// The output columns after the inputs, in order: the totals' CL, CD, CY
/// (stability axes), Cl, Cm, Cn (body axes, `CMTOT`) and the Trefftz
/// plane's CLff, CDff, CYff and span efficiency.
pub const OUTPUTS: [&str; 10] = [
    "CL", "CD", "CY", "Cl", "Cm", "Cn", "CLff", "CDff", "CYff", "e",
];

/// The optional derivative columns (stability axes, as the `ST` listing
/// prints them): CLa, CYb, Clp, Cmq, Cnr, Cma.
pub const DERIVATIVES: [&str; 6] = ["CLa", "CYb", "Clp", "Cmq", "Cnr", "Cma"];

/// The optional columns of the moments as AVL prints them (T2595), its
/// `Cltot`, `Cl'tot`, `Cntot` and `Cn'tot` (named apart from `CLtot`, the
/// lift): the `FT` listing's roll and yaw moments, in its axes and signs (by default x
/// forward and z down, so `Cl_std` is minus [`OUTPUTS`]' `Cl`), and the
/// `_stab` ones about the stability axes, which a run case's `Cl roll mom`
/// and `Cn yaw  mom` constrain.
pub const PRINTED_MOMENTS: [&str; 4] = ["Cl_std", "Cl_stab", "Cn_std", "Cn_stab"];

/// [`PRINTED_MOMENTS`]' values of a solved state
/// ([`crate::outtot::total_force_values`]).
#[must_use]
pub fn printed_moments(
    point: &OperatingPoint,
    solution: &Solution,
    refs: References,
    axes: AxisOptions,
) -> [f64; 4] {
    let v = crate::outtot::total_force_values(point, solution, refs, axes);
    [v.cl_roll, v.cl_roll_s, v.cn, v.cn_s]
}

/// [`DERIVATIVES`]' values of a solved state, with the `ST` listing's
/// definitions (`refs` of the file, `axes` the session's axis options).
#[must_use]
pub fn derivative_values(
    point: &OperatingPoint,
    solution: &Solution,
    refs: References,
    axes: AxisOptions,
) -> [f64; 6] {
    use crate::dermats::{force_derivatives, moment_derivatives, stability_rates};
    let dir = axes.dir();
    let t = &solution.totals;
    let fs = crate::vinfab(point.alpha, point.beta);
    let rates = stability_rates(point.wrot, point.alpha, dir);
    let f = force_derivatives(t, &fs, &rates, refs);
    let m = moment_derivatives(t, &fs, &rates, point.alpha, dir, refs);
    [f.cl.alpha, f.cy.beta, m.cl.p, m.cm.q, m.cn.r, m.cm.alpha]
}

/// One row of a sweep table.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepRow {
    /// Angle of attack, radians.
    pub alpha: f64,
    /// Sideslip, radians.
    pub beta: f64,
    /// The rotation rate in geometry axes (`WROT`).
    pub wrot: [f64; 3],
    /// The control deflections, degrees.
    pub delcon: Vec<f64>,
    /// T3379: the design variables that the table carries (`gK`), each by
    /// its number in the `.avl` file (from 1) with the state's value.
    pub designs: Vec<(usize, f64)>,
    /// The state's Mach number, when the table carries a `mach` column
    /// (T1367; `None` in tables without it).
    pub mach: Option<f64>,
    /// [`OUTPUTS`]' values, or the solve's error text (commas written as
    /// semicolons, line breaks as blanks).
    pub result: Result<[f64; 10], String>,
    /// [`DERIVATIVES`]' values, when the table carries them (none for a
    /// failed state).
    pub derivatives: Option<[f64; 6]>,
    /// T2596: [`PRINTED_MOMENTS`]' values, when the table carries them
    /// (none for a failed state).
    pub printed_moments: Option<[f64; 4]>,
    /// T2678: how many strips are past their critical Mach number
    /// ([`crate::compress::strip_critical_machs`]) at the state, when the
    /// table carries it (none for a failed state).
    pub past_mcr: Option<usize>,
}

/// The mesh error columns of a sweep file (T2828).
pub use volar_io::sweep::MESH_ERRORS;
/// The column of [`SweepRow::past_mcr`], the last before `error`.
pub use volar_io::sweep::PAST_MCR;
/// The stall columns of a sweep file with section polars (T3667).
pub use volar_io::sweep::STALL_COLUMNS;
/// The columns about one surface or body: the flow that it gets from the
/// others (T3259) and its part of a derivative (T3277); the derivatives by a
/// control (T3300); and those of the whole airplane that are not among
/// [`DERIVATIVES`] (T3280).
pub use volar_io::sweep::{
    BALANCE_COLUMNS, CONTROL_DERIVATIVES, MORE_DERIVATIVES, PART_COLUMNS, PART_DERIVATIVES,
    PartValue, part_column, whole_column,
};

/// The header of a table with `n_controls` controls: `alpha,beta,wx,wy,wz`,
/// `d1` to `dN`, [`OUTPUTS`], [`DERIVATIVES`] when `derivatives`,
/// `error`.
#[must_use]
pub fn header_with(n_controls: usize, derivatives: bool) -> String {
    header_full(n_controls, derivatives, false)
}

/// [`header_with`], with a `mach` column after `wz` when `mach` (T1367).
#[must_use]
pub fn header_full(n_controls: usize, derivatives: bool, mach: bool) -> String {
    header_printed(n_controls, derivatives, mach, false)
}

/// [`header_full`], with [`PRINTED_MOMENTS`] before `error` when
/// `printed` (T2596).
#[must_use]
pub fn header_printed(n_controls: usize, derivatives: bool, mach: bool, printed: bool) -> String {
    header_critical(n_controls, derivatives, mach, printed, false)
}

/// [`header_printed`], with [`PAST_MCR`] before `error` when `critical`
/// (T2678).
#[must_use]
#[allow(clippy::fn_params_excessive_bools)]
pub fn header_critical(
    n_controls: usize,
    derivatives: bool,
    mach: bool,
    printed: bool,
    critical: bool,
) -> String {
    header_designs((n_controls, &[]), (derivatives, mach, printed, critical))
}

/// [`header_critical`] with a column `gK` after the controls' for each
/// design variable number `K` of `designs` (T3379).
fn header_designs(
    (n_controls, designs): (usize, &[usize]),
    (derivatives, mach, printed, critical): (bool, bool, bool, bool),
) -> String {
    let mut cols: Vec<String> = ["alpha", "beta", "wx", "wy", "wz"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    if mach {
        cols.push("mach".to_string());
    }
    cols.extend((1..=n_controls).map(|k| format!("d{k}")));
    cols.extend(designs.iter().map(|k| format!("g{k}")));
    cols.extend(OUTPUTS.iter().map(|s| (*s).to_string()));
    if derivatives {
        cols.extend(DERIVATIVES.iter().map(|s| (*s).to_string()));
    }
    if printed {
        cols.extend(PRINTED_MOMENTS.iter().map(|s| (*s).to_string()));
    }
    if critical {
        cols.push(PAST_MCR.to_string());
    }
    cols.push("error".to_string());
    cols.join(",")
}

/// [`header_with`] without the derivative columns.
#[must_use]
pub fn header(n_controls: usize) -> String {
    header_with(n_controls, false)
}

/// The row of one solved (or failed) state.
#[must_use]
pub fn row(point: &OperatingPoint, solution: &Result<Solution, SolveError>) -> SweepRow {
    SweepRow {
        alpha: point.alpha,
        beta: point.beta,
        wrot: [point.wrot.x, point.wrot.y, point.wrot.z],
        delcon: point.delcon.clone(),
        designs: Vec::new(),
        mach: None,
        result: match solution {
            Ok(s) => {
                let (t, ff) = (&s.totals.loads, &s.far_field.value);
                Ok([
                    t.cl, t.cd, t.cy, t.cm.x, t.cm.y, t.cm.z, ff.cl, ff.cd, ff.cy, ff.spanef,
                ])
            }
            Err(e) => Err(e.to_string().replace(',', ";").replace(['\n', '\r'], " ")),
        },
        derivatives: None,
        printed_moments: None,
        past_mcr: None,
    }
}

/// [`row`] with [`DERIVATIVES`]' values of a solved state.
#[must_use]
pub fn row_with_derivatives(
    point: &OperatingPoint,
    solution: &Result<Solution, SolveError>,
    refs: References,
    axes: AxisOptions,
) -> SweepRow {
    SweepRow {
        derivatives: solution
            .as_ref()
            .ok()
            .map(|s| derivative_values(point, s, refs, axes)),
        ..row(point, solution)
    }
}

/// Why a sweep table cannot be written or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableError {
    /// The states have different numbers of controls (a row, from 0).
    Controls { row: usize },
    /// The states carry the values of different design variables (a row,
    /// from 0; T3379).
    Designs { row: usize },
    /// Some solved states have derivatives and others not (a row, from 0).
    Derivatives { row: usize },
    /// Some rows carry a Mach number and others not (a row, from 0;
    /// T1367).
    Mach { row: usize },
    /// Some solved states have the printed moments and others not (a
    /// row, from 0; T2596).
    PrintedMoments { row: usize },
    /// Some solved states have the count of strips past their critical
    /// Mach number and others not (a row, from 0; T2678).
    PastMcr { row: usize },
    /// The first line is not a sweep header.
    Header,
    /// Line `line` (from 1) does not fit the header.
    Line { line: usize },
}

impl std::fmt::Display for TableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Controls { row } => {
                write!(f, "state {row} has another number of controls than state 0")
            }
            Self::Designs { row } => {
                write!(f, "state {row} has other design variables than state 0")
            }
            Self::Derivatives { row } => write!(
                f,
                "state {row} has derivatives where the others have none, or none where they have"
            ),
            Self::Mach { row } => write!(
                f,
                "state {row} has a Mach number where state 0 has none, or none where it has"
            ),
            Self::PrintedMoments { row } => write!(
                f,
                "state {row} has printed moments where the others have none, or none where they have"
            ),
            Self::PastMcr { row } => write!(
                f,
                "state {row} has a {PAST_MCR} where the others have none, or none where they have"
            ),
            Self::Header => write!(f, "the first line is not a sweep table header"),
            Self::Line { line } => write!(f, "line {line} does not fit the header"),
        }
    }
}

impl std::error::Error for TableError {}

/// `rows` as CSV: [`header`], then one line per row, numbers in Rust's
/// shortest form that reads back to the same bits; a failed state leaves
/// the output columns empty and fills `error`. Lines end with `\n`.
///
/// # Errors
/// [`TableError::Controls`] when the rows hold different numbers of
/// controls, [`TableError::Designs`] when they hold the values of
/// different design variables (the columns `gK` after the controls', T3379),
/// [`TableError::Derivatives`] when some solved rows carry
/// derivatives and others not (or a failed row carries them),
/// [`TableError::Mach`] when some rows carry a Mach number and others not
/// (the table has a `mach` column after `wz` when they all do, T1367),
/// [`TableError::PrintedMoments`] as for the derivatives ([`PRINTED_MOMENTS`]
/// come before `error`, T2596), and [`TableError::PastMcr`] the same way
/// ([`PAST_MCR`] is the last column before `error`, T2678).
pub fn table_csv(rows: &[SweepRow]) -> Result<String, TableError> {
    use std::fmt::Write;
    let nc = rows.first().map_or(0, |r| r.delcon.len());
    if let Some(row) = rows.iter().position(|r| r.delcon.len() != nc) {
        return Err(TableError::Controls { row });
    }
    let numbers =
        |r: &SweepRow| -> Vec<usize> { r.designs.iter().map(|&(number, _)| number).collect() };
    let designs = rows.first().map_or_else(Vec::new, numbers);
    if let Some(row) = rows.iter().position(|r| numbers(r) != designs) {
        return Err(TableError::Designs { row });
    }
    let solved = rows.iter().find(|r| r.result.is_ok());
    let with = solved.is_some_and(|r| r.derivatives.is_some());
    if let Some(row) = rows
        .iter()
        .position(|r| r.derivatives.is_some() != (with && r.result.is_ok()))
    {
        return Err(TableError::Derivatives { row });
    }
    let printed = solved.is_some_and(|r| r.printed_moments.is_some());
    if let Some(row) = rows
        .iter()
        .position(|r| r.printed_moments.is_some() != (printed && r.result.is_ok()))
    {
        return Err(TableError::PrintedMoments { row });
    }
    let critical = solved.is_some_and(|r| r.past_mcr.is_some());
    if let Some(row) = rows
        .iter()
        .position(|r| r.past_mcr.is_some() != (critical && r.result.is_ok()))
    {
        return Err(TableError::PastMcr { row });
    }
    let mach = rows.first().is_some_and(|r| r.mach.is_some());
    if let Some(row) = rows.iter().position(|r| r.mach.is_some() != mach) {
        return Err(TableError::Mach { row });
    }
    let mut out = header_designs((nc, &designs), (with, mach, printed, critical));
    out.push('\n');
    for r in rows {
        let mut fields: Vec<String> = [r.alpha, r.beta, r.wrot[0], r.wrot[1], r.wrot[2]]
            .iter()
            .chain(&r.mach)
            .chain(&r.delcon)
            .chain(r.designs.iter().map(|(_, value)| value))
            .map(|x| format!("{x:?}"))
            .collect();
        match &r.result {
            Ok(v) => {
                fields.extend(v.iter().map(|x| format!("{x:?}")));
                fields.extend(r.derivatives.iter().flatten().map(|x| format!("{x:?}")));
                fields.extend(r.printed_moments.iter().flatten().map(|x| format!("{x:?}")));
                fields.extend(r.past_mcr.map(|n| n.to_string()));
                fields.push(String::new());
            }
            Err(e) => {
                let blanks = OUTPUTS.len()
                    + if with { DERIVATIVES.len() } else { 0 }
                    + if printed { PRINTED_MOMENTS.len() } else { 0 }
                    + usize::from(critical);
                fields.extend(std::iter::repeat_n(String::new(), blanks));
                fields.push(e.clone());
            }
        }
        let _ = writeln!(out, "{}", fields.join(","));
    }
    Ok(out)
}

/// Reads [`table_csv`]'s text back.
///
/// # Errors
/// [`TableError::Header`] for a first line that is no sweep header,
/// [`TableError::Line`] for a line that does not fit it.
pub fn read_table_csv(text: &str) -> Result<Vec<SweepRow>, TableError> {
    let mut lines = text.lines();
    let first = lines.next().ok_or(TableError::Header)?;
    let ncols = first.split(',').count();
    // T2596: optional printed moments before `error`.
    let tail = first.strip_suffix(",error").ok_or(TableError::Header)?;
    // T2678: an optional count of strips past their critical Mach number.
    let counted = tail
        .strip_suffix(PAST_MCR)
        .and_then(|t| t.strip_suffix(','));
    let nk = usize::from(counted.is_some());
    let tail = counted.unwrap_or(tail);
    let moments = format!(",{}", PRINTED_MOMENTS.join(","));
    let before = tail.strip_suffix(&moments);
    let np = before.map_or(0, |_| PRINTED_MOMENTS.len());
    let with = before.unwrap_or(tail).ends_with(&DERIVATIVES.join(","));
    let nd = if with { DERIVATIVES.len() } else { 0 };
    // T1367: an optional `mach` column after `wz`.
    let nm = usize::from(first.starts_with("alpha,beta,wx,wy,wz,mach,"));
    // T3379: the design variables' columns after the controls'.
    let designs: Vec<usize> = first
        .split(',')
        .filter_map(|c| c.strip_prefix('g')?.parse().ok())
        .collect();
    let ng = designs.len();
    if designs
        .iter()
        .enumerate()
        .any(|(k, d)| *d == 0 || designs[..k].contains(d))
    {
        return Err(TableError::Header);
    }
    let nc = ncols
        .checked_sub(5 + nm + ng + OUTPUTS.len() + nd + np + nk + 1)
        .ok_or(TableError::Header)?;
    if first != header_designs((nc, &designs), (with, nm == 1, np > 0, nk == 1)) {
        return Err(TableError::Header);
    }
    let mut out = Vec::new();
    for (k, line) in lines.enumerate() {
        let bad = || TableError::Line { line: k + 2 };
        let f: Vec<&str> = line.split(',').collect();
        if f.len() != ncols {
            return Err(bad());
        }
        let num = |s: &str| s.parse::<f64>().map_err(|_| bad());
        let inputs: Vec<f64> = f[..5 + nm + nc + ng]
            .iter()
            .map(|s| num(s))
            .collect::<Result<_, _>>()?;
        let outs = &f[5 + nm + nc + ng..ncols - 1];
        let error = f[ncols - 1];
        let (result, derivatives, printed_moments, past_mcr) = if error.is_empty() {
            let (outs, count) = outs.split_at(outs.len() - nk);
            let count = count
                .first()
                .map(|s| s.parse::<usize>().map_err(|_| bad()))
                .transpose()?;
            let v: Vec<f64> = outs.iter().map(|s| num(s)).collect::<Result<_, _>>()?;
            let d = with
                .then(|| v[OUTPUTS.len()..][..nd].try_into().map_err(|_| bad()))
                .transpose()?;
            let m = (np > 0)
                .then(|| v[OUTPUTS.len() + nd..].try_into().map_err(|_| bad()))
                .transpose()?;
            let r = v[..OUTPUTS.len()].try_into().map_err(|_| bad())?;
            (Ok(r), d, m, count)
        } else {
            if outs.iter().any(|s| !s.is_empty()) {
                return Err(bad());
            }
            (Err(error.to_string()), None, None, None)
        };
        out.push(SweepRow {
            alpha: inputs[0],
            beta: inputs[1],
            wrot: [inputs[2], inputs[3], inputs[4]],
            mach: (nm == 1).then(|| inputs[5]),
            delcon: inputs[5 + nm..][..nc].to_vec(),
            designs: designs
                .iter()
                .copied()
                .zip(inputs[5 + nm + nc..].iter().copied())
                .collect(),
            result,
            derivatives,
            printed_moments,
            past_mcr,
        });
    }
    Ok(out)
}

/// A variable a sweep steps through.
#[derive(Debug, Clone, PartialEq)]
pub enum SweepVariable {
    /// Angle of attack, radians.
    Alpha,
    /// Sideslip, radians.
    Beta,
    /// `WROT`'s x component (geometry axes, per unit speed and length).
    P,
    /// `WROT`'s y component.
    Q,
    /// `WROT`'s z component.
    R,
    /// A control's deflection (degrees), by its name in the `.avl` file.
    Control(String),
    /// A design variable's value, by its name in the `.avl` file (T3379);
    /// [`grid_designs`] only.
    Design(String),
    /// The Mach number (each value needs its own [`crate::Prepared`]).
    Mach,
    /// The reference point's x (`XYZREF(1)`; each value needs its own
    /// [`crate::Prepared`]).
    Xref,
}

/// One axis of a full-factorial sweep: a variable and its values.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepAxis {
    pub variable: SweepVariable,
    pub values: Vec<f64>,
}

/// Why a sweep grid cannot be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridError {
    /// No control of that name.
    UnknownControl(String),
    /// No design variable of that name (T3379).
    UnknownDesign(String),
}

impl std::fmt::Display for GridError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownControl(name) => write!(f, "no control is named \"{name}\""),
            Self::UnknownDesign(name) => write!(f, "no design variable is named \"{name}\""),
        }
    }
}

impl std::error::Error for GridError {}

/// The states of a full-factorial sweep: every combination of `axes`'
/// values set on `base` (everything else as `base` has it). The first axis
/// changes slowest and the last fastest, so the count is the product of
/// the value-list lengths (none when a list is empty; `base` alone without
/// axes). `control_names` are the file's controls in order
/// (`AvlFile::control_names`).
///
/// # Errors
/// [`GridError::UnknownControl`] for a control name not in
/// `control_names`, and [`GridError::UnknownDesign`] for a design variable,
/// which an [`OperatingPoint`] does not hold ([`grid_designs`] varies them).
pub fn grid(
    base: &OperatingPoint,
    axes: &[SweepAxis],
    control_names: &[&str],
) -> Result<Vec<OperatingPoint>, GridError> {
    let states = grid_designs((base, &[]), axes, control_names, &[])?;
    Ok(states.into_iter().map(|(p, _)| p).collect())
}

/// [`grid`] with design variables among the axes (T3379): each state with
/// its design changes, `deldes` where no axis varies them (in the order of
/// `design_names`, `AvlFile::design_names`).
///
/// # Errors
/// [`GridError`] for a name in neither list, or for a design variable that
/// `deldes` has no value of.
pub fn grid_designs(
    (base, deldes): (&OperatingPoint, &[f64]),
    axes: &[SweepAxis],
    control_names: &[&str],
    design_names: &[&str],
) -> Result<Vec<(OperatingPoint, Vec<f64>)>, GridError> {
    for a in axes {
        match &a.variable {
            SweepVariable::Control(name) if !control_names.contains(&name.as_str()) => {
                return Err(GridError::UnknownControl(name.clone()));
            }
            SweepVariable::Design(name)
                if design_names
                    .iter()
                    .position(|d| d == name)
                    .is_none_or(|k| k >= deldes.len()) =>
            {
                return Err(GridError::UnknownDesign(name.clone()));
            }
            _ => {}
        }
    }
    let mut out = vec![(base.clone(), deldes.to_vec())];
    for a in axes {
        let mut next = Vec::with_capacity(out.len() * a.values.len());
        for state in &out {
            for &v in &a.values {
                let (mut q, mut g) = state.clone();
                match &a.variable {
                    SweepVariable::Alpha => q.alpha = v,
                    SweepVariable::Beta => q.beta = v,
                    SweepVariable::P => q.wrot.x = v,
                    SweepVariable::Q => q.wrot.y = v,
                    SweepVariable::R => q.wrot.z = v,
                    SweepVariable::Mach => q.mach = v,
                    SweepVariable::Xref => q.xyz_ref[0] = v,
                    SweepVariable::Control(name) => {
                        let k = control_names.iter().position(|c| c == name).unwrap_or(0);
                        if let Some(d) = q.delcon.get_mut(k) {
                            *d = v;
                        }
                    }
                    SweepVariable::Design(name) => {
                        let k = design_names.iter().position(|d| d == name).unwrap_or(0);
                        if let Some(d) = g.get_mut(k) {
                            *d = v;
                        }
                    }
                }
                next.push((q, g));
            }
        }
        out = next;
    }
    Ok(out)
}

/// Solves every state of `points` (from [`grid`] or elsewhere), grouping
/// them by Mach number and reference point (compared bit for bit) and
/// building one [`crate::Prepared`] per group (the bodies' setup about the
/// state's own reference point, as [`crate::solve`] does), one factorized
/// setup per Mach number taken to each reference point. `fast` moves it there
/// ([`crate::Prepared::moved_to`]) and uses [`crate::Prepared::solve_fast`]
/// (both equal to round-off); otherwise [`crate::Prepared::about`] and
/// [`crate::Prepared::solve`] per state (bit for bit [`crate::solve`]'s).
/// Returns the results in `points` order and the number of factorized
/// setups built.
/// A setup that fails (a Mach number of 1 or more) gives its error to every
/// state of its group.
#[must_use]
pub fn solve_grid(
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    points: &[OperatingPoint],
    deldes: &[f64],
    fast: bool,
) -> (Vec<Result<Solution, SolveError>>, usize) {
    let forces = crate::ForceOptions::default();
    solve_grid_with(file, mesh, points, deldes, (fast, forces), &mut |_| ())
}

/// [`solve_grid`], calling `progress(done)` on this thread with the number
/// of states solved so far after every batch of them, as many as there are
/// threads (the last batch may be smaller, so the last call has
/// `points.len()`; none without points). The results don't depend on it. A
/// panic of the callback stops the solve. Every setup has the force options
/// `forces` ([`crate::Prepared::with_force_options`], T3178).
pub fn solve_grid_with(
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    points: &[OperatingPoint],
    deldes: &[f64],
    how: (bool, crate::ForceOptions),
    progress: &mut dyn FnMut(usize),
) -> (Vec<Result<Solution, SolveError>>, usize) {
    solve_states(file, mesh, points, &|_| deldes, how, progress)
}

/// Up to how many states of a Mach number the exact path sums the velocities in one
/// pass, without the velocity matrices (T3583): b737 (1505 vortices) takes 218
/// ms instead of 236 with 8 states, 261 instead of 266 with 16 and 373
/// instead of 348 with 32, in a third of the setup's memory.
const PASS_STATES: usize = 16;

/// [`solve_grid_with`] with design changes of each state's own, `deldes(k)`
/// for `points[k]` (T1280): a setup doesn't depend on them, so states that
/// differ in nothing else share one.
pub fn solve_states<'a>(
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    points: &[OperatingPoint],
    deldes: &(dyn Fn(usize) -> &'a [f64] + Sync),
    (fast, forces): (bool, crate::ForceOptions),
    progress: &mut dyn FnMut(usize),
) -> (Vec<Result<Solution, SolveError>>, usize) {
    use crate::Prepared;
    use rayon::prelude::*;
    let key = |p: &OperatingPoint| (p.mach.to_bits(), p.xyz_ref.map(f64::to_bits));
    // (Mach bits, reference point bits) and the states of that setup.
    type Group = ((u64, [u64; 3]), Vec<usize>);
    let mut groups: Vec<Group> = Vec::new();
    for (k, p) in points.iter().enumerate() {
        match groups.iter_mut().find(|(g, _)| *g == key(p)) {
            Some((_, members)) => members.push(k),
            None => groups.push((key(p), vec![k])),
        }
    }
    // One setup per Mach number goes to its other reference points, without a
    // new factorization: moved on the fast path (`Prepared::moved_to`; with
    // bodies too since T1006), bit for bit on the exact one
    // (`Prepared::about`, T3632). The setups are built in parallel (a setup
    // is most of a large case's cost).
    let mut by_mach: Vec<(u64, Vec<usize>)> = Vec::new();
    for (g, (k, _)) in groups.iter().enumerate() {
        match by_mach.iter_mut().find(|(m, _)| *m == k.0) {
            Some((_, gs)) => gs.push(g),
            None => by_mach.push((k.0, vec![g])),
        }
    }
    // The fast path's velocities are built with the setup, before states
    // race for them.
    let ready = |p: Result<Prepared, SolveError>| {
        p.inspect(|p| {
            if fast {
                let _ = p.unit_velocities();
            }
        })
    };
    // A Mach number's setup about the reference point of group `g`.
    let to = |b: &Prepared, g: usize| {
        let xyz_ref = points[groups[g].1[0]].xyz_ref;
        ready(if fast {
            b.moved_to(file, mesh, xyz_ref)
        } else {
            b.about(file, mesh, xyz_ref, xyz_ref)
        })
    };
    // T3583: few states, so one pass over the pairs of vortices serves them
    // all, at whatever reference points (T3632).
    let in_one_pass =
        |gs: &[usize]| !fast && gs.iter().map(|&g| groups[g].1.len()).sum::<usize>() <= PASS_STATES;
    let mut out: Vec<Option<Result<Solution, SolveError>>> = vec![None; points.len()];
    let mut n_done = 0;
    // A thread's worth of setups at a time, then their states.
    let batch = rayon::current_num_threads().max(1);
    for chunk in by_mach.chunks(batch) {
        let bases: Vec<Result<Prepared, SolveError>> = chunk
            .par_iter()
            .map(|(_, gs)| {
                let p = &points[groups[gs[0]].1[0]];
                // T2814: no other reference point needs its matrices.
                let new = match (fast, gs.len()) {
                    (true, 1) => Prepared::for_fast_states,
                    _ if in_one_pass(gs) => Prepared::for_one_state,
                    _ => Prepared::new,
                };
                let setup = new(file, mesh, p.mach, p.xyz_ref, p.xyz_ref);
                ready(setup.map(|s| s.with_force_options(forces)))
            })
            .collect();
        let passes: Vec<Vec<(usize, Result<Solution, SolveError>)>> = (bases.par_iter())
            .zip(chunk)
            .filter(|(_, (_, gs))| in_one_pass(gs))
            .filter_map(|(base, (_, gs))| {
                let base = base.as_ref().ok()?;
                let others: Vec<_> = gs[1..].par_iter().map(|&g| to(base, g)).collect();
                let setups = std::iter::once(Ok(base)).chain(others.iter().map(Result::as_ref));
                let mut done = Vec::new();
                let mut states = Vec::new();
                for (setup, &g) in setups.zip(gs) {
                    for &k in &groups[g].1 {
                        match setup {
                            Ok(s) => states.push((k, (s, &points[k], deldes(k)))),
                            Err(e) => done.push((k, Err(e.clone()))),
                        }
                    }
                }
                let (which, states): (Vec<usize>, Vec<_>) = states.into_iter().unzip();
                let solved = Prepared::solve_states_of(file, mesh, &states, None);
                done.extend(which.into_iter().zip(solved));
                Some(done)
            })
            .collect();
        for (k, r) in passes.into_iter().flatten() {
            out[k] = Some(r);
        }
        // Each reference point's group with its base setup, and whether
        // the setup is that group's own.
        let of_base: Vec<(&Result<Prepared, SolveError>, usize, bool)> = bases
            .iter()
            .zip(chunk)
            .flat_map(|(b, (_, gs))| gs.iter().enumerate().map(move |(n, &g)| (b, g, n == 0)))
            .collect();
        for some in of_base.chunks(batch) {
            let moved: Vec<Option<Result<Prepared, SolveError>>> = some
                .par_iter()
                .map(|&(base, g, own)| match base {
                    Ok(b) if !own && out[groups[g].1[0]].is_none() => Some(to(b, g)),
                    _ => None,
                })
                .collect();
            let todo: Vec<(&Result<Prepared, SolveError>, usize)> = some
                .iter()
                .zip(&moved)
                .flat_map(|(&(base, g, _), m)| {
                    let setup = m.as_ref().unwrap_or(base);
                    groups[g].1.iter().map(move |&k| (setup, k))
                })
                .collect();
            for states in todo.chunks(batch) {
                let part: Vec<Option<Result<Solution, SolveError>>> = states
                    .par_iter()
                    .map(|&(setup, k)| {
                        out[k].is_none().then(|| {
                            let prep = setup.as_ref().map_err(Clone::clone)?;
                            if fast {
                                prep.solve_fast(file, mesh, &points[k], deldes(k))
                            } else {
                                prep.solve(file, mesh, &points[k], deldes(k))
                            }
                        })
                    })
                    .collect();
                for (&(_, k), r) in states.iter().zip(part) {
                    out[k] = out[k].take().or(r);
                }
                n_done += states.len();
                progress(n_done);
            }
        }
    }
    (
        out.into_iter()
            .map(|r| r.expect("every state solved"))
            .collect(),
        by_mach.len(),
    )
}

/// Why [`bind_points`] refused a sweep file: the parameter's line and what
/// was wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindError {
    /// The `[[parameter]]` line, from 1.
    pub line: usize,
    /// What was wrong.
    pub message: String,
}

impl std::fmt::Display for BindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for BindError {}

pub use volar_io::sweep::{
    LEVEL_COLUMNS, PointGroups, RUN_CASE_NAMES, TARGET_NAMES, level_needs_hq, parameter_column,
    point_groups,
};

/// The run-case values and design changes of each point of a sweep file
/// ([`volar_io::sweep::SweepFile::points`]): each parameter's value set on
/// `base` and `base_deldes` (everything else kept), by name: first
/// [`RUN_CASE_NAMES`], then `control_names`, then `design_names`.
/// [`crate::exec::CaseValues::point`] gives each point's operating point.
///
/// # Errors
/// [`BindError`] for a name that is none of these, with its parameter's
/// line.
///
/// # Panics
/// When `base` has fewer controls than `control_names` or `base_deldes`
/// fewer entries than `design_names`.
pub fn bind_points(
    sweep: &volar_io::sweep::SweepFile,
    base: &crate::exec::CaseValues,
    base_deldes: &[f64],
    control_names: &[&str],
    design_names: &[&str],
) -> Result<Vec<(crate::exec::CaseValues, Vec<f64>)>, BindError> {
    let params: Vec<&volar_io::sweep::Parameter> = sweep.parameters.iter().collect();
    bind_rows(
        &params,
        sweep.points(),
        base,
        base_deldes,
        control_names,
        design_names,
    )
}

/// [`bind_points`] for `rows` of values of `params` (in that order).
fn bind_rows(
    params: &[&volar_io::sweep::Parameter],
    rows: Vec<Vec<f64>>,
    base: &crate::exec::CaseValues,
    base_deldes: &[f64],
    control_names: &[&str],
    design_names: &[&str],
) -> Result<Vec<(crate::exec::CaseValues, Vec<f64>)>, BindError> {
    enum Slot {
        Run(usize),
        Control(usize),
        Design(usize),
    }
    let slots = params
        .iter()
        .map(|p| {
            let name = p.path.as_str();
            if let Some(k) = RUN_CASE_NAMES.iter().position(|n| *n == name) {
                Ok(Slot::Run(k))
            } else if let Some(k) = control_names.iter().position(|n| *n == name) {
                Ok(Slot::Control(k))
            } else if let Some(k) = design_names.iter().position(|n| *n == name) {
                Ok(Slot::Design(k))
            } else {
                // T1560: this base sets every variable directly.
                let message = if volar_io::sweep::target_constraint(name).is_some() {
                    volar_io::sweep::target_refusal(name, None)
                } else {
                    volar_io::sweep::unknown_parameter(name, control_names, design_names)
                };
                Err(BindError {
                    line: p.line,
                    message,
                })
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let mut v = base.clone();
            let mut d = base_deldes.to_vec();
            for (slot, x) in slots.iter().zip(row) {
                match *slot {
                    Slot::Run(0) => v.alpha = x,
                    Slot::Run(1) => v.beta = x,
                    Slot::Run(2) => v.pb2v = x,
                    Slot::Run(3) => v.qc2v = x,
                    Slot::Run(4) => v.rb2v = x,
                    Slot::Run(5) => v.mach = x,
                    Slot::Run(6) => v.cdo = x,
                    Slot::Run(k) => v.xyz_ref[k - 7] = x,
                    Slot::Control(k) => v.controls[k] = x,
                    Slot::Design(k) => d[k] = x,
                }
            }
            (v, d)
        })
        .collect())
}

/// Why [`sweep_file_csv`] stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SweepFileError {
    /// A parameter name ([`bind_points`]).
    Bind(BindError),
    /// An `[output]` column that is none of [`OUTPUTS`], [`DERIVATIVES`],
    /// [`PRINTED_MOMENTS`], [`PAST_MCR`], [`MESH_ERRORS`], [`STALL_COLUMNS`],
    /// [`MORE_DERIVATIVES`], [`BALANCE_COLUMNS`],
    /// [`PART_COLUMNS`]'s kind and [`MODE_COLUMNS`], and its line.
    Column {
        /// The column's name.
        name: String,
        /// Its line, from 1.
        line: usize,
    },
}

impl std::fmt::Display for SweepFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bind(e) => e.fmt(f),
            Self::Column { name, line } => {
                let (past, errors) = ([PAST_MCR], MESH_ERRORS);
                let others = [
                    &OUTPUTS[..],
                    &DERIVATIVES,
                    &PRINTED_MOMENTS,
                    &past,
                    &errors,
                    &STALL_COLUMNS,
                    &MORE_DERIVATIVES,
                    &BALANCE_COLUMNS,
                ]
                .concat();
                let all = [&others[..], &MODE_COLUMNS].concat();
                write!(
                    f,
                    "line {line}: [output] column `{name}` is none of {}, {PART_COLUMNS} and the \
                     mode columns {}{}",
                    others.join(", "),
                    MODE_COLUMNS.join(", "),
                    volar_io::sweep::column_hint(name, &all)
                )
            }
        }
    }
}

impl std::error::Error for SweepFileError {}

/// A sweep file's run-case points solved, as CSV: one column per
/// parameter (its path, the point's value in the file's units) and
/// `[[derived]]` value (T1602; [`input_columns`]), then the `[output]` columns in their order ([`OUTPUTS`] when none are given),
/// then `error`. The points come from [`bind_points`] on `base` and
/// `base_deldes`, are solved as [`solve_grid`] does (`fast` as it takes it),
/// design changes sharing the setups, and written in the
/// sweep's order; numbers in Rust's shortest round-trip form, a failed
/// state with empty outputs and its error text.
///
/// # Errors
/// [`SweepFileError`]: an unknown parameter name or output column.
pub fn sweep_file_csv(
    sweep: &volar_io::sweep::SweepFile,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    base: &crate::exec::CaseValues,
    base_deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
) -> Result<String, SweepFileError> {
    sweep_file_csv_with(
        sweep,
        file,
        mesh,
        base,
        base_deldes,
        axes,
        fast,
        &mut |_, _| {},
    )
}

/// [`sweep_file_csv`] calling `progress(done, total)` after each set of
/// design changes is solved: `done` points solved so far of `total`, so
/// the last call is `(total, total)`. Nothing is called when the sweep is
/// refused.
///
/// # Errors
/// As [`sweep_file_csv`].
#[allow(clippy::too_many_arguments)]
pub fn sweep_file_csv_with(
    sweep: &volar_io::sweep::SweepFile,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    base: &crate::exec::CaseValues,
    base_deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<String, SweepFileError> {
    if let (Some(path), Some(&line)) =
        (sweep.sensitivities.first(), sweep.sensitivity_lines.first())
    {
        return Err(SweepFileError::Bind(BindError {
            line,
            message: format!(
                "sensitivity path `{path}` needs the model's folder (sweep_file_csv_models_with)"
            ),
        }));
    }
    if let Some(d) = sweep.derived.first() {
        return Err(SweepFileError::Bind(BindError {
            line: d.line,
            message: format!(
                "derived path `{}` needs the model's folder (sweep_file_csv_models_with)",
                d.path
            ),
        }));
    }
    polars_need_trim(sweep)?;
    let (columns, pick) = output_columns(sweep)?;
    let controls = file.control_names();
    let designs = file.design_names();
    let bound =
        bind_points(sweep, base, base_deldes, &controls, &designs).map_err(SweepFileError::Bind)?;
    let total = bound.len();
    let (points, results) = solve_bound(file, mesh, &bound, axes, fast, &mut |done| {
        progress(done, total);
    });
    let refs = crate::exec::references(&file.header);
    let rows = sweep.points();
    Ok(csv_text(
        sweep,
        &[],
        &columns,
        &pick,
        axes,
        rows.iter()
            .zip(&points)
            .zip(&results)
            .map(|((v, p), r)| (v.as_slice(), p, Ok(r), refs, &[][..])),
    ))
}

/// [`sweep_file_csv_with`] with model paths too (T798, plan B4e): a
/// parameter whose path is not a run-case, control or design name but a
/// model path ([`volar_io::avl::is_model_path`]) sets that number of the
/// `.avl` file ([`volar_io::avl::set_model_value`]). The points are grouped
/// by their model values (bit for bit, in order of first appearance);
/// each group's geometry is built from the edited file
/// ([`volar_geom::mesh::Mesh::from_avl`] in `model_dir`, `latin1` as the
/// file was read) and its states solved as [`sweep_file_csv_with`] solves
/// them, the groups in parallel. Each row equals [`sweep_file_csv`] on
/// that group's edited file and mesh. A geometry that can't be built
/// gives its rows the error `geometry: <message>`. The header's values
/// (`Sref`, ...) are the edited file's; a run case's own values (its
/// Mach number, its `X_cg`) still win, as in AVL. Without model paths the
/// text is [`sweep_file_csv_with`]'s.
///
/// # Errors
/// [`SweepFileError`]: an unknown parameter name (a model path that
/// names no value of the file, with [`volar_io::avl::model_value`]'s
/// message) or output column.
#[allow(clippy::too_many_arguments)]
pub fn sweep_file_csv_models_with(
    sweep: &volar_io::sweep::SweepFile,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &crate::exec::CaseValues,
    base_deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<String, SweepFileError> {
    models_csv(
        (sweep, false),
        file,
        mesh,
        model_dir,
        latin1,
        base,
        base_deldes,
        axes,
        fast,
        progress,
    )
}

/// The reference point and the drag of a base run case that AVL sets up from
/// the `.avl` file's header (there is no run file, T3242) after `edited`'s
/// header: a sweep of `Xref` or `CDp` then moves them, as editing the file
/// does.
fn from_header(edited: &volar_io::avl::AvlFile, xyz_ref: &mut [f64; 3], cdref: &mut f64) {
    *xyz_ref = edited.header.xyz_ref;
    *cdref = edited.header.cdp_used();
}

/// [`sweep_file_csv_models_with`]; `follows` for a base from the header
/// ([`from_header`]).
#[allow(clippy::too_many_arguments)]
fn models_csv(
    (sweep, follows): (&volar_io::sweep::SweepFile, bool),
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &crate::exec::CaseValues,
    base_deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<String, SweepFileError> {
    use rayon::prelude::*;
    let controls = file.control_names();
    let designs = file.design_names();
    let is_model = |path: &str| {
        !RUN_CASE_NAMES.contains(&path)
            && !controls.contains(&path)
            && !designs.contains(&path)
            && volar_io::avl::is_model_path(path)
    };
    let model: Vec<usize> = (0..sweep.parameters.len())
        .filter(|&k| is_model(&sweep.parameters[k].path))
        .collect();
    if model.is_empty() && sweep.sensitivities.is_empty() && sweep.derived.is_empty() {
        return sweep_file_csv_with(sweep, file, mesh, base, base_deldes, axes, fast, progress);
    }
    polars_need_trim(sweep)?;
    let (columns, pick) = output_columns(sweep)?;
    let sens_paths = sensitivity_paths(sweep, file)?;
    for &k in &model {
        let p = &sweep.parameters[k];
        volar_io::avl::model_value(file, &p.path).map_err(|message| {
            SweepFileError::Bind(BindError {
                line: p.line,
                message,
            })
        })?;
    }
    let run: Vec<usize> = (0..sweep.parameters.len())
        .filter(|k| !model.contains(k))
        .collect();
    let run_params: Vec<&volar_io::sweep::Parameter> =
        run.iter().map(|&k| &sweep.parameters[k]).collect();
    let rows = sweep.points();
    let derived = derived_rows(sweep, file, &controls, &designs, &rows)?;
    // Check the run-case names once, before any geometry is built.
    bind_rows(
        &run_params,
        Vec::new(),
        base,
        base_deldes,
        &controls,
        &designs,
    )
    .map_err(SweepFileError::Bind)?;
    let base_of = |edited: &volar_io::avl::AvlFile| {
        let mut b = base.clone();
        if follows {
            from_header(edited, &mut b.xyz_ref, &mut b.cdo);
        }
        b
    };
    let groups = geometry_groups(&model, &rows, &derived);
    let total = rows.len();
    type Solved = (
        Vec<usize>,
        Vec<OperatingPoint>,
        Result<Vec<Result<Solution, SolveError>>, String>,
        References,
        Vec<Vec<String>>,
    );
    // T804: the sensitivity cells of the rows of `bound` that `setup` solved
    // (empty for a failed side), d(column)/d(path) per path. T1611: the rows
    // with the same design changes share the setups of the sides.
    let sensitivity_cells = |edited: &volar_io::avl::AvlFile,
                             setup: (&volar_geom::mesh::Mesh, &crate::Prepared),
                             bound: &[Bound],
                             solved: Placed|
     -> Vec<(usize, Vec<String>)> {
        let meshing = crate::geomsens::Meshing::new(model_dir, latin1);
        let mut out = Vec::with_capacity(solved.len());
        let mut left = solved;
        while let Some(&(first, _)) = left.first() {
            let changes = |j: usize| bound[j].1.iter().map(|x| x.to_bits());
            let (set, others): (Vec<_>, Vec<_>) =
                (left.into_iter()).partition(|(j, _)| changes(*j).eq(changes(first)));
            left = others;
            let states: Vec<crate::exec::CaseValues> =
                set.iter().map(|&(j, _)| bound[j].0.clone()).collect();
            let d = &bound[first].1;
            // T1559: with a tolerance, estimated steps and each path's
            // largest relative error bound.
            let tol = sweep.sensitivity_control.tol;
            let each: Vec<Vec<crate::geomsens::Estimated>> = crate::geomsens::at_states(
                edited,
                meshing,
                &[setup],
                &states,
                d,
                &sens_paths,
                tol,
                axes,
                fast,
            )
            .expect("checked above");
            let each = each.into_iter().map(|row| -> Vec<_> {
                (row.into_iter())
                    .map(|e| (e.sensitivity.derivatives, tol.map(|_| e.relative_error)))
                    .collect()
            });
            for ((j, point), all) in set.into_iter().zip(each) {
                let cells = (all.iter())
                    .flat_map(|(derivatives, error)| {
                        let point = &point;
                        let cells = pick.iter().map(move |&p| match derivatives {
                            Ok(d) => match p {
                                Pick::Output(k) => d[k],
                                Pick::Derivative(k) => d[OUTPUTS.len() + k],
                                // T2595: linear in Cl and Cn at the row's
                                // state, as `total_force_values` makes them.
                                Pick::Moment(k) => {
                                    let (x, z) = (d[3], d[5]);
                                    let (ca, sa) = (point.alpha.pcos(), point.alpha.psin());
                                    let dir = axes.dir();
                                    [
                                        dir * x,
                                        dir * (x * ca + z * sa),
                                        dir * z,
                                        dir * (z * ca - x * sa),
                                    ][k]
                                }
                            }
                            .to_string(),
                            Err(_) => String::new(),
                        });
                        cells.chain(error.map(|e| error_cell(derivatives.is_ok(), e)))
                    })
                    .collect();
                out.push((j, cells));
            }
        }
        out
    };
    // `last` is the setup of a geometry solved before, which this one's moves
    // and leaves behind (T3605, `solve_bound_by_setup`).
    let solve_group = |members: &Vec<usize>, last: &mut LastSetup| -> Solved {
        let i = members[0];
        let edited = edited_model(sweep, file, &model, &rows[i], &derived[i]);
        let values: Vec<Vec<f64>> = members
            .iter()
            .map(|&i| run.iter().map(|&k| rows[i][k]).collect())
            .collect();
        let bound = bind_rows(
            &run_params,
            values,
            &base_of(&edited),
            base_deldes,
            &controls,
            &designs,
        )
        .expect("checked above");
        let refs = crate::exec::references(&edited.header);
        let n = sens_paths.len() * per_path(sweep, &pick);
        let mut sens: Vec<Vec<String>> = vec![vec![String::new(); n]; bound.len()];
        let mut progress = |_| {};
        let (points, results) = match volar_geom::mesh::Mesh::from_avl(&edited, model_dir, latin1) {
            // T3602: each setup of the points serves their sensitivities too.
            Ok(m) if n > 0 => {
                let mut then = |setup: &crate::Prepared, solved: Placed| {
                    for (j, cells) in sensitivity_cells(&edited, (&m, setup), &bound, solved) {
                        sens[j] = cells;
                    }
                };
                let (p, r, setup) =
                    solve_bound_by_setup(&edited, &m, &bound, axes, fast, last.take(), &mut then);
                *last = setup.map(|s| (m, s));
                (p, Ok(r))
            }
            Ok(m) => {
                let (p, r) = solve_bound(&edited, &m, &bound, axes, fast, &mut progress);
                (p, Ok(r))
            }
            Err(e) => {
                let points = bound
                    .iter()
                    .map(|(v, _)| v.point(&edited.header, axes))
                    .collect();
                // One line: the CSV row holds the message.
                let text = e.to_string();
                let lines: Vec<&str> = text.lines().map(str::trim).collect();
                (points, Err(format!("geometry: {}", lines.join(" "))))
            }
        };
        (members.clone(), points, results, refs, sens)
    };
    // T1606/T1609, T1610: every geometry meshed: for each Mach number, the
    // setups of the groups that have rows there as a chain of moves, each from
    // the previous one (`Prepared::into_moved`, bit for bit a fresh setup; with
    // `fast`, `into_moved_fast` through the chain's first setup's bordered
    // factors), side by side (`strands`). A group's other reference points
    // take the matrices of its setup (T3633).
    let chained = |progress: &mut dyn FnMut(usize, usize)| -> Option<Vec<Solved>> {
        if !sweep.sensitivities.is_empty() || groups.len() < 2 {
            return None;
        }
        let mut parts = Vec::with_capacity(groups.len());
        for (_, members) in &groups {
            let i = members[0];
            let edited = edited_model(sweep, file, &model, &rows[i], &derived[i]);
            let m = volar_geom::mesh::Mesh::from_avl(&edited, model_dir, latin1).ok()?;
            let values: Vec<Vec<f64>> = members
                .iter()
                .map(|&i| run.iter().map(|&k| rows[i][k]).collect())
                .collect();
            let bound = bind_rows(
                &run_params,
                values,
                &base_of(&edited),
                base_deldes,
                &controls,
                &designs,
            )
            .expect("checked above");
            let points: Vec<OperatingPoint> = bound
                .iter()
                .map(|(v, _)| v.point(&edited.header, axes))
                .collect();
            parts.push((edited, m, bound, points));
        }
        // Each chain's first point and its links: a group and its rows at the
        // point's Mach number, in order.
        type Link = (usize, Vec<usize>);
        // The group a setup is at, and the setup.
        type Strand = Option<(usize, crate::Prepared)>;
        type Chain<'a> = (&'a OperatingPoint, Vec<Link>);
        let mut chains: Vec<Chain> = Vec::new();
        for (g, (_, _, _, points)) in parts.iter().enumerate() {
            for (j, p) in points.iter().enumerate() {
                let here = |c: &Chain| c.0.mach.to_bits() == p.mach.to_bits();
                let c = match chains.iter().position(here) {
                    Some(c) => &mut chains[c],
                    None => {
                        chains.push((p, Vec::new()));
                        chains.last_mut().expect("just pushed")
                    }
                };
                match c.1.last_mut() {
                    Some((last, rows)) if *last == g => rows.push(j),
                    _ => c.1.push((g, vec![j])),
                }
            }
        }
        // With fewer moves than full setups the groups are better solved
        // apart, in parallel.
        let links: usize = chains.iter().map(|c| c.1.len()).sum();
        if links < 2 * chains.len() {
            return None;
        }
        let mut moving = Vec::new();
        if fast {
            let mut any = vec![false; parts[0].1.vortices.len()];
            for (_, m, _, _) in &parts[1..] {
                for k in crate::aic::changed_vortices(&parts[0].1, m)? {
                    any[k] = true;
                }
            }
            moving = (0..any.len()).filter(|&k| any[k]).collect();
            // A move of most of the lattice gains nothing.
            if moving.len() * 2 > any.len() {
                return None;
            }
        }
        let mut results: Vec<Vec<Option<Result<Solution, SolveError>>>> =
            parts.iter().map(|p| vec![None; p.3.len()]).collect();
        let mut n_done = 0;
        for (at, links) in &chains {
            let base = &parts[links[0].0];
            let prep =
                crate::Prepared::new(&base.0, &base.1, at.mach, at.xyz_ref, at.xyz_ref).ok()?;
            let bordered = if fast && links.len() > 1 {
                Some(prep.bordered(&moving).ok()?)
            } else {
                None
            };
            // Some of a group's rows, all at the reference point of `prep`.
            let solve_place = |prep: &crate::Prepared, g: usize, here: &[usize]| {
                let (edited, m, bound, points) = &parts[g];
                let changes = |j: usize| bound[j].1.iter().map(|x| x.to_bits());
                let mut done: Vec<(usize, Result<Solution, SolveError>)> = Vec::new();
                // One solve per design-change set: `solve_batch` takes one.
                for &i in here {
                    if done.iter().any(|(j, _)| *j == i) {
                        continue;
                    }
                    let set: Vec<usize> = (here.iter().copied())
                        .filter(|&j| changes(j).eq(changes(i)))
                        .collect();
                    let pts: Vec<OperatingPoint> = set.iter().map(|&j| points[j].clone()).collect();
                    // The fast path's unit velocities cost a few exact
                    // states, so a set with fewer is solved exactly.
                    let solved: Vec<Result<Solution, SolveError>> =
                        if fast && pts.len() >= CHAIN_BATCH_MIN {
                            prep.solve_batch(edited, m, &pts, &bound[i].1)
                        } else {
                            pts.par_iter()
                                .map(|p| prep.solve(edited, m, p, &bound[i].1))
                                .collect()
                        };
                    done.extend(set.into_iter().zip(solved));
                }
                done
            };
            // One link's rows on its setup, taken to each reference point.
            let solve_link = |prep: &crate::Prepared, (g, here): &Link| {
                let (edited, m, _, points) = &parts[*g];
                let mut places: Vec<([f64; 3], Vec<usize>)> = Vec::new();
                for &j in here {
                    let at = points[j].xyz_ref;
                    let same = |x: &[f64; 3]| x.map(f64::to_bits) == at.map(f64::to_bits);
                    match places.iter_mut().find(|(x, _)| same(x)) {
                        Some((_, rows)) => rows.push(j),
                        None => places.push((at, vec![j])),
                    }
                }
                let of_place = |(x, rows): &([f64; 3], Vec<usize>)| {
                    if prep.is_at(prep.mach(), *x) {
                        return Some(solve_place(prep, *g, rows));
                    }
                    let there = if fast {
                        prep.moved_to(edited, m, *x)
                    } else {
                        prep.about(edited, m, *x, *x)
                    };
                    Some(solve_place(&there.ok()?, *g, rows))
                };
                let done: Option<Vec<Vec<_>>> = places.par_iter().map(of_place).collect();
                Some(done?.concat())
            };
            let mut keep = |(g, here): &Link, done: Vec<(usize, _)>| {
                for (j, r) in done {
                    results[*g][j] = Some(r);
                }
                n_done += here.len();
                progress(n_done, total);
            };
            let (first, rest) = links.split_first().expect("a chain has links");
            keep(first, solve_link(&prep, first)?);
            // T3438, T3594: the chain goes on in several strands side by side,
            // each moving a setup of its own, as most of a move runs on one
            // thread. A setup's numbers do not depend on the one it was moved
            // from, so neither do the rows on the count of strands.
            let count = strands(rest.len(), prep.memory(), rayon::current_num_threads());
            let mut strands: Vec<Strand> = vec![Some((first.0, prep)); count];
            for links in rest.chunks(count) {
                let done: Vec<Option<Vec<_>>> = (strands.par_iter_mut())
                    .zip(links)
                    .map(|(strand, link)| {
                        let (prev, prep) = strand.take()?;
                        let (edited, m, _, _) = &parts[link.0];
                        let old = &parts[prev].1;
                        let prep = match &bordered {
                            Some(b) => prep.into_moved_fast(b, old, edited, m),
                            None => prep.into_moved(old, edited, m),
                        }
                        .ok()?;
                        let done = solve_link(&prep, link)?;
                        *strand = Some((link.0, prep));
                        Some(done)
                    })
                    .collect();
                for (link, done) in links.iter().zip(done) {
                    keep(link, done?);
                }
            }
        }
        let out = parts
            .iter()
            .zip(results)
            .zip(&groups)
            .map(|(((edited, _, _, points), r), (_, members))| {
                let r = r.into_iter().map(|r| r.expect("every point solved"));
                (
                    members.clone(),
                    points.clone(),
                    Ok(r.collect()),
                    crate::exec::references(&edited.header),
                    vec![Vec::new(); members.len()],
                )
            })
            .collect();
        Some(out)
    };
    let chain = chained(progress);
    // Otherwise the groups in parallel, a thread's worth at a time, so
    // `progress` (not `Send`) is called here after each batch.
    let solved: Vec<Solved> = match chain {
        Some(s) => s,
        None => {
            // How many groups are solved side by side without a chain.
            let mut batch = rayon::current_num_threads().max(1);
            if !sweep.sensitivities.is_empty() && groups.len() > 1 {
                // T3604.
                let n = volar_geom::mesh::Mesh::from_avl(file, model_dir, latin1);
                batch = with_sides(n.map_or(0, |m| m.vortices.len()), false, batch);
            }
            let mut solved: Vec<Solved> = Vec::with_capacity(groups.len());
            let mut n_done = 0;
            // T3605: each place in the batch keeps its last setup.
            let mut lasts: Vec<LastSetup> = (0..batch).map(|_| None).collect();
            for chunk in groups.chunks(batch) {
                let part: Vec<Solved> = (chunk.par_iter().zip(&mut lasts))
                    .map(|((_, m), last)| solve_group(m, last))
                    .collect();
                n_done += part.iter().map(|g| g.0.len()).sum::<usize>();
                solved.extend(part);
                progress(n_done, total);
            }
            solved
        }
    };
    let mut order: Vec<Option<(usize, usize)>> = vec![None; total];
    for (g, (members, ..)) in solved.iter().enumerate() {
        for (j, &i) in members.iter().enumerate() {
            order[i] = Some((g, j));
        }
    }
    Ok(csv_text(
        sweep,
        &[],
        &columns,
        &pick,
        axes,
        rows.iter().zip(order).map(|(v, o)| {
            let (g, j) = o.expect("every row in a group");
            let (_, points, results, refs, sens) = &solved[g];
            let r = match results {
                Ok(r) => Ok(&r[j]),
                Err(e) => Err(e.as_str()),
            };
            (v.as_slice(), &points[j], r, *refs, sens[j].as_slice())
        }),
    ))
}

/// T3259, T3277, T3300: the cells of the `wanted` columns about one surface,
/// body or control ([`part_column`]), or without a name about the whole airplane (T3280), at
/// the solved `state` (its point, design changes and solution).
fn part_cells<'a>(
    wanted: impl Iterator<Item = (PartValue, Option<&'a str>)> + Clone,
    (file, mesh): (&volar_io::avl::AvlFile, &volar_geom::mesh::Mesh),
    prepared: &crate::Prepared,
    (point, deldes, solution): (&OperatingPoint, &[f64], &Solution),
    axes: AxisOptions,
    pull_up: Option<&PullUp>,
) -> Result<Vec<String>, SolveError> {
    use crate::dermats::{
        force_derivatives, moment_derivatives, stability_rates, stability_summary,
        variable_derivatives,
    };
    let any = |of: fn(PartValue) -> bool| {
        (wanted.clone()).any(|(value, name)| name.is_some() && of(value))
    };
    let flow = (any(|v| v == PartValue::Downwash))
        .then(|| prepared.normalwash_parts(mesh, point, deldes))
        .transpose()?;
    // T3961: as `volar shear` has them, with this point's reference lengths.
    let curves = any(|v| matches!(v, PartValue::Shear | PartValue::Bending)).then(|| {
        let cnc: Vec<f64> = solution.strips.iter().map(|s| s.cnc).collect();
        crate::shear_bending(mesh, &cnc, crate::exec::references(&file.header))
    });
    let shares =
        any(|v| matches!(v, PartValue::Derivative(_))).then(|| solution.shares(&file.header, mesh));
    let refs = crate::exec::references(&file.header);
    let dir = axes.dir();
    let fs = crate::vinfab(point.alpha, point.beta);
    let rates = stability_rates(point.wrot, point.alpha, dir);
    let own = |s: &crate::Share| match *s {
        crate::Share::Surface(k) => mesh.surfaces[k].name.trim(),
        crate::Share::Body(k) => mesh.bodies[k].name.trim(),
    };
    let derivative = |t: &crate::Totals, d: usize| {
        let f = force_derivatives(t, &fs, &rates, refs);
        let m = moment_derivatives(t, &fs, &rates, point.alpha, dir, refs);
        let by = [f.cl, f.cy, f.cd, m.cl, m.cm, m.cn][d / 5];
        [by.alpha, by.beta, by.p, by.q, by.r][d % 5]
    };
    let controls = any(|v| matches!(v, PartValue::Control(_)))
        .then(|| variable_derivatives(&solution.totals, point.alpha, dir).0);
    // T3944: with the reference lengths of this point's geometry.
    let pulled = pull_up.map(|p| {
        let pull = Pull::new(p, &file.header);
        per_g(&file.header, point, solution, pull)
    });
    // The names are the model's (`check_surfaces`): NaN stands for one whose
    // share the totals leave out.
    let part = |value: PartValue, name: &str| match value {
        PartValue::Downwash => {
            let at = (0..mesh.surfaces.len())
                .find(|&k| mesh.image_of(k).is_none() && mesh.surfaces[k].name.trim() == name);
            (at.zip(flow.as_ref())).map_or(f64::NAN, |(k, f)| f.from_others(mesh, k))
        }
        // T3961: the number of the largest size on either half, with its sign.
        PartValue::Shear | PartValue::Bending => {
            let own = |k: usize| mesh.surfaces[mesh.image_of(k).unwrap_or(k)].name.trim() == name;
            let halves = (curves.iter().flatten().enumerate())
                .filter(|&(k, _)| own(k))
                .map(|(_, curve)| match (value, curve.largest()) {
                    (PartValue::Shear, (shear, _)) => shear,
                    (_, (_, moment)) => moment,
                });
            // Without the sign of a surface that carries nothing.
            halves.reduce(crate::getvm::larger).unwrap_or(f64::NAN) + 0.0
        }
        PartValue::Derivative(d) => {
            let share = shares.iter().flatten().find(|(s, _)| own(s) == name);
            // Without the sign of a part that adds nothing.
            share.map_or(f64::NAN, |(_, t)| derivative(t, d) + 0.0)
        }
        // T3300.
        PartValue::Control(d) => {
            let at = file.control_names().iter().position(|n| *n == name);
            let by = at.zip(controls.as_ref()).and_then(|(k, by)| by.get(k));
            by.map_or(f64::NAN, |v| [v.cl, v.cy, v.cd, v.roll, v.pitch, v.yaw][d])
        }
        // T3944.
        PartValue::PerG => {
            let at = file.control_names().iter().position(|n| *n == name);
            let turn = at.zip(pulled.as_ref()).and_then(|(k, p)| p.controls[k]);
            turn.map_or(f64::NAN, |t| t.deflection)
        }
        // `mode_cells` has the margins.
        PartValue::NeutralPoint
        | PartValue::StaticMargin
        | PartValue::ManeuverPoint
        | PartValue::ManeuverMargin
        | PartValue::Margin => f64::NAN,
    };
    let value = |(value, name): (PartValue, Option<&str>)| match (value, name) {
        (PartValue::Derivative(d), None) => derivative(&solution.totals, d),
        // T3312: NaN without a lift slope.
        (PartValue::NeutralPoint | PartValue::StaticMargin, None) => {
            let xref = point.xyz_ref[0];
            let own = stability_summary(&solution.totals, &fs, &rates, point.alpha, xref, refs);
            own.neutral_point.map_or(f64::NAN, |xnp| match value {
                PartValue::StaticMargin => (xnp - xref) / refs.cref,
                _ => xnp,
            })
        }
        // T3944.
        (PartValue::ManeuverPoint | PartValue::ManeuverMargin, None) => {
            let found = pulled.as_ref().and_then(|p| p.maneuver);
            found.map_or(f64::NAN, |(x, margin)| match value {
                PartValue::ManeuverPoint => x,
                _ => margin,
            })
        }
        (
            PartValue::Downwash
            | PartValue::Shear
            | PartValue::Bending
            | PartValue::Control(_)
            | PartValue::PerG
            | PartValue::Margin,
            None,
        ) => f64::NAN,
        (value, Some(name)) => part(value, name),
    };
    Ok(wanted.map(|w| value(w).to_string()).collect())
}

/// T2764: refuses a `lag_pairs` name the model `file` has no surface for,
/// with the pair's line; T3259, T3277, T3300: and such a column about one
/// surface, body or control.
fn check_surfaces(
    sweep: &volar_io::sweep::SweepFile,
    file: &volar_io::avl::AvlFile,
) -> Result<(), SweepFileError> {
    let pairs = sweep.mode_system.lag_pairs.iter();
    for (pair, &line) in pairs.zip(&sweep.lag_pair_lines) {
        if let Some(message) = volar_io::sweep::lag_pair_error(file, pair) {
            return Err(SweepFileError::Bind(BindError { line, message }));
        }
    }
    for (column, &line) in sweep.columns.iter().zip(&sweep.column_lines) {
        if let Some(message) = volar_io::sweep::part_column_error(file, column) {
            return Err(SweepFileError::Bind(BindError { line, message }));
        }
    }
    Ok(())
}

/// T3242: the first path that changes nothing beside the base run case's own
/// values ([`volar_io::sweep::SweepFile::held_refusals`]), else (T3944) the first
/// column about a pull-up or (T3941) the modes that the run case has no speed,
/// weight or inertia for ([`volar_io::sweep::SweepFile::case_refusals`]).
fn check_held(
    sweep: &volar_io::sweep::SweepFile,
    case: &volar_io::case::Case,
) -> Result<(), SweepFileError> {
    sweep
        .held_refusals(case)
        .into_iter()
        .chain(sweep.case_refusals(case))
        .next()
        .map_or(Ok(()), |e| {
            Err(SweepFileError::Bind(BindError {
                line: e.line,
                message: e.message,
            }))
        })
}

/// The `[output]` sensitivity paths with the default step, after checking
/// that each names a value of `file`.
fn sensitivity_paths(
    sweep: &volar_io::sweep::SweepFile,
    file: &volar_io::avl::AvlFile,
) -> Result<Vec<(String, Option<f64>)>, SweepFileError> {
    for (path, &line) in sweep.sensitivities.iter().zip(&sweep.sensitivity_lines) {
        volar_io::avl::model_value(file, path)
            .map_err(|message| SweepFileError::Bind(BindError { line, message }))?;
    }
    // T1559: the file's own steps.
    let steps = &sweep.sensitivity_control.steps;
    let step = |(k, p): (usize, &String)| (p.clone(), steps.get(k).copied());
    Ok(sweep.sensitivities.iter().enumerate().map(step).collect())
}

/// The cells one sensitivity path adds to a row: the output columns and,
/// with `sensitivity_tol` (T1559), [`sensitivity_error_column`].
fn per_path(sweep: &volar_io::sweep::SweepFile, pick: &[Pick]) -> usize {
    pick.len() + usize::from(sweep.sensitivity_control.tol.is_some())
}

/// The cell of a path's [`sensitivity_error_column`]: `error`, empty when
/// the path has no derivatives.
fn error_cell(solved: bool, error: f64) -> String {
    if solved {
        error.to_string()
    } else {
        String::new()
    }
}

/// The CSV name of the error column of the sensitivities to model path
/// `path` (T1559, `sensitivity_tol`): `error(WING.section2.chord)`, the
/// largest error bound of the path's derivatives as a fraction of its
/// output ([`crate::geomsens::Estimated::relative_error`]), which is at
/// most the tolerance where the step control reached it.
#[must_use]
pub fn sensitivity_error_column(path: &str) -> String {
    format!("error({path})")
}

/// The derived values (T1551) of every row, after checking that each
/// derived path is a model value of `file`: a run-case, control or
/// design name is refused, so is a path the file has no value for, and
/// a row whose expression divides by zero, each with its line.
fn derived_rows(
    sweep: &volar_io::sweep::SweepFile,
    file: &volar_io::avl::AvlFile,
    controls: &[&str],
    designs: &[&str],
    rows: &[Vec<f64>],
) -> Result<Vec<Vec<f64>>, SweepFileError> {
    for d in &sweep.derived {
        let path = d.path.as_str();
        let message = if RUN_CASE_NAMES.contains(&path)
            || controls.contains(&path)
            || designs.contains(&path)
        {
            Some(volar_io::sweep::derived_case_name(path))
        } else {
            volar_io::avl::model_value(file, path).err()
        };
        if let Some(message) = message {
            return Err(SweepFileError::Bind(BindError {
                line: d.line,
                message,
            }));
        }
    }
    rows.iter()
        .map(|row| {
            sweep.derived_values(row).map_err(|e| {
                SweepFileError::Bind(BindError {
                    line: e.line,
                    message: e.message,
                })
            })
        })
        .collect()
}

/// The geometry groups of a sweep's rows: the values (bits) of the `model`
/// parameters and the derived paths, and the rows that share them, in the
/// order they first appear.
fn geometry_groups(
    model: &[usize],
    rows: &[Vec<f64>],
    derived: &[Vec<f64>],
) -> Vec<(Vec<u64>, Vec<usize>)> {
    let mut groups: Vec<(Vec<u64>, Vec<usize>)> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let key: Vec<u64> = model
            .iter()
            .map(|&k| row[k].to_bits())
            .chain(derived[i].iter().map(|x| x.to_bits()))
            .collect();
        match groups.iter_mut().find(|(g, _)| *g == key) {
            Some((_, members)) => members.push(i),
            None => groups.push((key, vec![i])),
        }
    }
    groups
}

/// `file` with the `model` parameters' values of `row` and the derived
/// values of that row, whose paths were checked before.
fn edited_model(
    sweep: &volar_io::sweep::SweepFile,
    file: &volar_io::avl::AvlFile,
    model: &[usize],
    row: &[f64],
    derived: &[f64],
) -> volar_io::avl::AvlFile {
    let mut edited = file.clone();
    let swept = model
        .iter()
        .map(|&k| (&sweep.parameters[k].path, row[k]))
        .chain(
            sweep
                .derived
                .iter()
                .map(|d| &d.path)
                .zip(derived.iter().copied()),
        );
    for (path, x) in swept {
        volar_io::avl::set_model_value(&mut edited, path, x).expect("checked before");
    }
    edited
}

/// The fewest states of one design-change set that a chained fast
/// geometry sweep (T1609) solves on the fast path
/// ([`crate::Prepared::solve_batch`]); a set with fewer is solved exactly,
/// because the fast path's unit velocities, built anew for every moved
/// setup, cost about as much as three exact states (b737).
pub const CHAIN_BATCH_MIN: usize = 4;

/// The most bytes that the setups of a chain's strands may add to the first
/// one's ([`strands`]): b737's velocities and AIC matrix are 126 MB.
const STRANDS_MEMORY: usize = 512 << 20;

/// In how many strands a chained geometry sweep takes the `links` after its
/// first setup, which holds `memory` (T3438, T3594): one for each thread and
/// link, as many as [`STRANDS_MEMORY`] holds. The copy of a setup's matrices
/// costs less than a link's move waiting for another's.
fn strands(links: usize, memory: crate::exec::SetupMemory, threads: usize) -> usize {
    let copy = memory.velocities + memory.aic;
    let copies = STRANDS_MEMORY / copy.max(1);
    threads.min(links).min(copies.saturating_add(1)).max(1)
}

/// The memory that the geometries a sweep with sensitivity columns solves side
/// by side may take (T3604).
const SIDES_MEMORY: u64 = 4 << 30;

/// How many geometries of `n` vortices a sweep with sensitivity columns
/// solves side by side (T3604): one for each of the `threads`, as many as
/// [`SIDES_MEMORY`] holds. Each has the setup of its points and one of a side
/// in work, 64 bytes per pair of vortices each (b737: 145 MB), and for mesh
/// errors (`doubled`) the doubled mesh's, half as much for each pair of its
/// four times as many vortices (b737: 1.2 GB).
fn with_sides(n: usize, doubled: bool, threads: usize) -> usize {
    let one = (2 * 64 + if doubled { 16 * 32 } else { 0 }) * (n as u64).pow(2);
    let most = usize::try_from(SIDES_MEMORY / one.max(1)).unwrap_or(usize::MAX);
    threads.min(most).max(1)
}

/// The fewest vortices with which a trimmed geometry sweep (T2831) tells its
/// progress after a geometry of each thread. Those of a smaller lattice take
/// milliseconds, and each thread goes through some 32 rows first.
pub const CHAIN_ALONE_MIN: usize = 1000;

/// About how many rows of a small lattice a thread's setup is moved through
/// (T2831) before the progress is told.
const CHAIN_ROWS: usize = 32;

/// How many rows per thread are solved before their mesh errors come from one
/// pass over the doubled mesh (T3582) or their sensitivities from shared
/// setups (T3601), and before the progress is told.
const SHARED_ROWS: usize = 4;

/// The CSV name of the column of a trimmed variable (T1553):
/// `trim(alpha)`, `trim(pb2V)`, `trim(elevator)`.
#[must_use]
pub fn trim_column(variable: &str) -> String {
    format!("trim({variable})")
}

/// T2992: the column of a sweep with section polars and `wave_drag`: Lock's
/// wave drag's share of CD at the point ([`crate::polar::wave_drag_share`]),
/// as `volar trim --polars --wave-drag --json` names it.
pub const WAVE_DRAG_COLUMN: &str = "cdw";

/// The first output column of `sweep` that has every point go through AVL's
/// trim loop ([`sweep_file_csv_trimmed`]), also where the base run case trims
/// nothing: a mode column, `past_mcr`, a mesh error, a stall column, a derivative that
/// [`OUTPUTS`] and [`DERIVATIVES`] leave out or a column about one surface.
/// The fast path is then for the sensitivities alone (T3406).
#[must_use]
pub fn exact_column(sweep: &volar_io::sweep::SweepFile) -> Option<&str> {
    let exact = |c: &&String| MODE_COLUMNS.contains(&c.as_str()) || volar_io::sweep::exact_only(c);
    sweep.columns.iter().find(exact).map(String::as_str)
}

/// The section polars [`sweep_file_csv_trimmed`] solves every point with
/// (T2992).
#[derive(Debug, Clone)]
pub struct PolarBase {
    /// The tables and which section of the model reads which
    /// ([`crate::polar::read_side_file`]).
    pub span: crate::polar::SpanPolars,
    /// Whether simple sweep theory is on ([`crate::polar::side_file_swept`]).
    pub swept: bool,
    /// The flap tables of the side file, for the [`STALL_COLUMNS`] alone
    /// (T3667): the drag and the moments of a deflected strip come from the
    /// section's own table ([`crate::side_flaps::read_side_file_with_flaps`]).
    pub flaps: Vec<crate::side_flaps::SideFlap>,
    /// T3674: the tables and the flap tables that the [`STALL_COLUMNS`] read
    /// in place of those ([`crate::extend_polars::extended`]), if they are
    /// carried on past stall.
    pub carried: Option<(crate::polar::SpanPolars, Vec<crate::side_flaps::SideFlap>)>,
    /// Korn's technology factor of Lock's wave drag, if it is added.
    pub wave_drag: Option<f64>,
    /// The base run case's `PARVAL`, whose velocity and density give the
    /// strips' Reynolds numbers.
    pub parval: [f64; volar_dyn::sysmat::ip::TOT],
    /// The units of that velocity and density and of the geometry.
    pub scales: crate::polar::UnitScales,
}

/// A [`PolarBase`] on one geometry: the polars (swept, with that geometry's
/// wave drag), each strip's weight between its sections and its Reynolds
/// number.
#[derive(Debug, Clone)]
pub(crate) struct GeometryPolars {
    span: crate::polar::SpanPolars,
    /// Those of [`PolarBase::carried`], for the stall alone.
    carried: Option<crate::polar::SpanPolars>,
    weights: Vec<crate::polar::StripWeight>,
    reynolds: Vec<f64>,
}

/// What a strip's polar gives at a lift coefficient: its drag, or its moment,
/// and the slope.
type AtLift = Option<(f64, f64)>;

impl GeometryPolars {
    /// The strips' drag and section moments at the Mach number `mach`.
    pub(crate) fn lookups(
        &self,
        mach: f64,
    ) -> (
        impl Fn(usize, f64) -> AtLift + Sync + '_,
        impl Fn(usize, f64) -> AtLift + Sync + '_,
    ) {
        let (span, weights, re) = (&self.span, &self.weights[..], &self.reynolds[..]);
        (
            crate::polar::polar_drag(span, weights, re, mach),
            crate::polar::polar_moment(span, weights, re, mach),
        )
    }

    /// [`crate::exec::exec_with_polars`] with these on the geometry's setup,
    /// and what its last solve read ([`crate::polar::PolarSetup::reading`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn trim(
        &self,
        prepared: &crate::Prepared,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        (icon, conval): (&[usize], &[f64]),
        start: &OperatingPoint,
        deldes: &[f64],
        niter: usize,
        axes: AxisOptions,
    ) -> Result<(crate::exec::Trimmed, crate::polar::PolarReading), crate::exec::TrimError> {
        let (drag, moment) = self.lookups(start.mach);
        let t = crate::exec::exec_with_polars(
            prepared,
            file,
            mesh,
            icon,
            conval,
            start,
            deldes,
            niter,
            axes,
            crate::TrimOptions::default(),
            &drag,
            &moment,
        )?;
        let setup = crate::polar::PolarSetup {
            polars: &self.span,
            weights: self.weights.clone(),
            sweep_cos: None,
        };
        let (point, re) = (&t.point, &self.reynolds);
        let read = setup
            .reading(
                prepared.force_options(),
                file,
                mesh,
                point,
                &t.solution,
                re,
                None,
            )
            .expect("one weight and Reynolds number per strip");
        Ok((t, read))
    }
}

/// The strips' least stall margin (degrees) with its strip, how many stall
/// ([`crate::strip_stall::least_margin`]) and (T3694) how many see an angle past
/// their own polar's ends, 0 where that isn't asked for; or why there is none.
type StallState = Result<(Option<(usize, f64)>, usize, usize), String>;

impl GeometryPolars {
    /// T3667: how far the strips are from stall at `point`, with the design
    /// changes `deldes`, as `volar solve --decamber` solves it; with `count` also
    /// the strips on the part of a polar that `base` carried on.
    fn stall(
        &self,
        prepared: &crate::Prepared,
        (file, mesh, camber): (
            &volar_io::avl::AvlFile,
            &volar_geom::mesh::Mesh,
            &crate::decamber::StripCamber,
        ),
        (base, count): (&PolarBase, bool),
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> StallState {
        use crate::extend_polars::{made_up, own_ends};
        use crate::strip_stall::{least_margin, polars_of_strips, raised_to};
        let at = (point.mach, &point.delcon[..]);
        let span = self.carried.as_ref().unwrap_or(&self.span);
        let sections =
            polars_of_strips((file, mesh), (span, base.stall_flaps()), &self.reynolds, at)?;
        let twisted = (deldes.iter().any(|d| *d != 0.0)).then(|| prepared.clone().twisted(deldes));
        let prepared = twisted.as_ref().unwrap_or(prepared);
        let (state, _) = raised_to(prepared, (mesh, camber), &sections.sections, point)?;
        let (least, stalled) = least_margin(&sections.sections, &state);
        let made_up = if count && self.carried.is_some() {
            let own = own_ends((file, mesh), (&self.span, &base.flaps), &self.reynolds, at)?;
            made_up(&sections.sections, &own, &state).len()
        } else {
            0
        };
        Ok((least, stalled, made_up))
    }
}

/// Where a sweep's points have no stall state, as they are solved (T4022): the
/// row (from 0) and the program's reason.
type Unstalled = std::sync::Mutex<Vec<(usize, String)>>;

/// The rows of a sweep whose [`STALL_COLUMNS`] are `NaN` as the strips have no
/// state at the point (T4022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StallGaps {
    /// How many.
    pub rows: usize,
    /// The first of them, from 1.
    pub first: usize,
    /// Why that one has none.
    pub why: String,
    /// The stall columns of the sweep.
    pub columns: Vec<String>,
    /// Whether a strip is past the end of its polar in one of them, which
    /// `extend_polars = true` would mend.
    pub extend: bool,
}

impl StallGaps {
    /// Those among `found`, if any.
    fn new(sweep: &volar_io::sweep::SweepFile, found: Unstalled) -> Option<Self> {
        let found = found.into_inner().unwrap_or_else(|e| e.into_inner());
        let (first, why) = found.iter().min_by_key(|(row, _)| *row)?;
        let stall = |c: &&String| STALL_COLUMNS.contains(&c.as_str());
        let extended = sweep.polars.as_ref().is_some_and(|p| p.extend);
        Some(Self {
            rows: found.len(),
            first: first + 1,
            why: why.clone(),
            columns: sweep.columns.iter().filter(stall).cloned().collect(),
            extend: !extended
                && found
                    .iter()
                    .any(|(_, why)| why.contains(" its polar's range ")),
        })
    }

    /// The note that the program and Python give.
    #[must_use]
    pub fn note(&self) -> String {
        let (rows, first) = match self.rows {
            1 => ("1 row has".to_string(), String::new()),
            n => (format!("{n} rows have"), "the first, ".to_string()),
        };
        let more = match self.extend {
            true => {
                "; extend_polars = true in the sweep file carries polars that end past stall on \
                 to 90 degrees"
            }
            false => "",
        };
        format!(
            "{rows} no stall state, hence NaN in {}; {first}row {}, {}{more}",
            self.columns.join(", "),
            self.first,
            self.why
        )
    }
}

impl PolarBase {
    /// The flap tables that the [`STALL_COLUMNS`] read.
    fn stall_flaps(&self) -> &[crate::side_flaps::SideFlap] {
        self.carried
            .as_ref()
            .map_or(&self.flaps, |(_, flaps)| flaps)
    }

    /// The polars on `file`'s `mesh`, its airfoils read from `dir`.
    pub(crate) fn on(
        &self,
        file: &volar_io::avl::AvlFile,
        mesh: &volar_geom::mesh::Mesh,
        dir: &std::path::Path,
    ) -> Result<GeometryPolars, String> {
        let on_mesh = |span: &crate::polar::SpanPolars| match self.swept {
            true => span.clone().swept(mesh),
            false => span.clone(),
        };
        let mut span = on_mesh(&self.span);
        if let Some(kappa) = self.wave_drag {
            let wave = crate::polar::WaveDrag::new(file, mesh, dir, kappa);
            span.wave_drag = Some(wave.map_err(|e| format!("wave_drag: {e}"))?);
        }
        let conditions = crate::polar::strip_conditions_in_units(mesh, &self.parval, self.scales)
            .map_err(|e| format!("polars: {e}"))?;
        Ok(GeometryPolars {
            span,
            carried: self.carried.as_ref().map(|(span, _)| on_mesh(span)),
            weights: crate::polar::strip_weights(file)
                .map_err(|e| format!("polars: spanwise spacing: {e}"))?,
            reynolds: conditions.reynolds,
        })
    }
}

/// The CSV column of [`sweep_file_csv_trimmed`]'s Newton step counts.
pub const ITERATIONS_COLUMN: &str = "iterations";

/// The modes of [`MODE_COLUMNS`], in order, with their column prefixes
/// (T1554).
const MODE_PREFIXES: [(volar_dyn::ModeName, &str); 6] = [
    (volar_dyn::ModeName::ShortPeriod, "short_period"),
    (volar_dyn::ModeName::Phugoid, "phugoid"),
    (volar_dyn::ModeName::DutchRoll, "dutch_roll"),
    (volar_dyn::ModeName::Roll, "roll"),
    (volar_dyn::ModeName::Spiral, "spiral"),
    (volar_dyn::ModeName::RollSpiral, "roll_spiral"),
];

/// The quantities of each mode column, in order: the eigenvalue's real
/// and imaginary parts (1/s), the damping ratio and the natural
/// frequency (rad/s), and (T1888) the eigenvalue's condition number
/// ([`volar_dyn::eigen::condition_numbers`]).
const MODE_QUANTITIES: [&str; 5] = ["re", "im", "zeta", "wn", "cond"];

/// What each level column's value 1 to 4 means (MIL-F-8785C's levels, and
/// worse than Level 3), as `volar sweep --summary` writes it after the
/// number (T1987).
pub const LEVEL_WORDS: [&str; 4] = [
    "satisfactory",
    "acceptable",
    "controllable",
    "worse than Level 3",
];

/// The `[output]` columns that give a point's eigenmodes (T1554, plan
/// B5a): `MODE.QUANTITY` for the modes `short_period`, `phugoid`,
/// `dutch_roll`, `roll`, `spiral` and (T3162) `roll_spiral`, the last two
/// joined into one oscillation, and the quantities `re`, `im`
/// (the eigenvalue, 1/s), `zeta` (damping ratio), `wn` (natural
/// frequency, rad/s) and `cond` (T1888: the eigenvalue's condition
/// number), as `volar modes --json --conditions` names and gives them
/// (T3371: `zeta` and `wn` of a short period or Dutch roll of two real roots
/// are those of the two as one motion, [`volar_dyn::hq::mode_pair`]);
/// then (T1283) the handling-qualities columns `n_alpha` (load factor per
/// angle of attack, g per radian, [`volar_dyn::hq::load_factor_per_alpha`]
/// of [`volar_dyn::hq::lift_and_slope`] at the point's system) and `cap`
/// (the control anticipation parameter,
/// [`volar_dyn::hq::control_anticipation`] of the short period's natural
/// frequency; `NaN` without a short period; T2754: two real roots are one
/// motion, [`volar_dyn::hq::short_period_pair`]), built from the same system;
/// and (T1905) `sp_level`, the short period's MIL-F-8785C level
/// ([`volar_dyn::hq::short_period_pair_level`] of its damping ratio and
/// natural frequency and `n_alpha`) for `[output]`'s `hq_category` and
/// `hq_class`, as a number: 1, 2 or 3, and 4 for worse than Level 3
/// (`NaN` without a short period); and (T2733) the Dutch roll's
/// roll-to-sideslip ratio `dutch_roll.phi_beta`
/// ([`volar_dyn::ModeInfo::roll_sideslip`]), `dutch_roll.omega2_phi_beta`
/// ([`volar_dyn::hq::omega2_phi_beta`], T2741) and its level
/// `dutch_roll_level`, which that ratio raises the limits of
/// ([`volar_dyn::hq::dutch_roll_ratio_level`]), as `sp_level` is written;
/// and (T2750) the levels of the other named modes
/// ([`volar_dyn::hq::mode_level`]): `phugoid_level`, `roll_level` (its time
/// constant), `spiral_level` (its time to double) and `roll_spiral_level`
/// (its damping times frequency), each the worst of the modes with that
/// name.
pub const MODE_COLUMNS: [&str; 40] = [
    "short_period.re",
    "short_period.im",
    "short_period.zeta",
    "short_period.wn",
    "short_period.cond",
    "phugoid.re",
    "phugoid.im",
    "phugoid.zeta",
    "phugoid.wn",
    "phugoid.cond",
    "dutch_roll.re",
    "dutch_roll.im",
    "dutch_roll.zeta",
    "dutch_roll.wn",
    "dutch_roll.cond",
    "roll.re",
    "roll.im",
    "roll.zeta",
    "roll.wn",
    "roll.cond",
    "spiral.re",
    "spiral.im",
    "spiral.zeta",
    "spiral.wn",
    "spiral.cond",
    "roll_spiral.re",
    "roll_spiral.im",
    "roll_spiral.zeta",
    "roll_spiral.wn",
    "roll_spiral.cond",
    "n_alpha",
    "cap",
    "sp_level",
    "dutch_roll.phi_beta",
    "dutch_roll.omega2_phi_beta",
    "dutch_roll_level",
    "phugoid_level",
    "roll_level",
    "spiral_level",
    "roll_spiral_level",
];

/// The index in [`MODE_COLUMNS`] of the first handling-qualities column
/// (`n_alpha`, then `cap`, T1283; `sp_level`, T1905; and the Dutch roll's
/// ratio, `omega^2 |phi/beta|` and level, T2733, T2741; the phugoid's, the
/// roll mode's and the spiral's levels, T2750, and the last two joined, T3162).
const HQ_FIRST: usize = MODE_PREFIXES.len() * MODE_QUANTITIES.len();

/// T1905: a sweep file's `hq_category` and `hq_class` (checked by
/// [`volar_io::sweep::parse_sweep`]) as [`volar_dyn::hq`]'s types.
fn hq_names(
    category: &str,
    class: &str,
) -> (volar_dyn::hq::Category, volar_dyn::hq::AircraftClass) {
    use volar_dyn::hq::{AircraftClass as K, Category as C};
    let cat = match category {
        "A" => C::A,
        "B" => C::B,
        _ => C::C,
    };
    let class = match class {
        "I" => K::I,
        "IIL" => K::IIL,
        "IIC" => K::IIC,
        "III" => K::III,
        _ => K::IV,
    };
    (cat, class)
}

/// What a sweep's mode columns (T1554) need besides each point's trimmed
/// state: the base run case's parameters (`PARVAL`: velocity, density,
/// gravity, mass and inertia in the mass file's units, as
/// [`crate::case_parameters`] gives them) and the mass file's length
/// unit, as `volar modes` builds the system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModeBase {
    /// The base run case's parameters.
    pub parval: [f64; volar_io::run::tables::IPTOT],
    /// The mass file's length unit (`UNITL`).
    pub unitl: f64,
}

/// The mode columns a sweep asks for: their indices into
/// [`MODE_COLUMNS`], the category and class of the level columns and (T1603) how
/// each point's system is built.
#[derive(Clone, Copy)]
struct Wanted<'a> {
    columns: &'a [usize],
    /// The derivatives of the `margin(NAME)` columns (T3155).
    margins: &'a [volar_dyn::eigen::Derivative],
    hq: Option<(volar_dyn::hq::Category, volar_dyn::hq::AircraftClass)>,
    system: &'a volar_io::sweep::ModeSystem,
}

/// The mode cells of one trimmed point (T1554), in the order of `wanted`
/// (indices into [`MODE_COLUMNS`]): `SYSMAT` at the point (`parval` with
/// the trimmed state stored as `MODE` stores it), the eigenmodes ordered
/// as `volar modes` lists them (by real part, the positive imaginary part
/// first) and named; each mode's cells come from the first of that name
/// with a non-negative imaginary part, and are `NaN` when there is none. Of two
/// oscillations with that name they are the one's that its closed form is
/// nearest to ([`volar_dyn::approx::nearest_first`], T3796).
///
/// T1603: `approximate` takes the system by Etkin's approximate
/// expressions (`APPMAT`, as the MODE menu's `C` after `N`) and
/// `rate_terms` adds the alpha-dot and beta-dot terms of the point's
/// state, solved on `prepared` (the point's own setup).
fn mode_cells(
    (file, mesh): (&volar_io::avl::AvlFile, &volar_geom::mesh::Mesh),
    ModeBase { parval, unitl }: ModeBase,
    t: &crate::exec::Trimmed,
    Wanted {
        columns: wanted,
        margins,
        hq,
        system: options,
    }: Wanted<'_>,
    prepared: &crate::Prepared,
    deldes: &[f64],
) -> Result<Vec<String>, String> {
    use volar_io::run::tables::Parameter as P;
    let refs = crate::exec::references(&file.header);
    let mut parval = parval;
    crate::exec::store_converged(t, &refs, &mut parval);
    let inp = crate::sys_inputs(file, mesh, parval, unitl, &t.solution);
    let mut system = volar_dyn::sysmat::sysmat(&inp)
        .and_then(|s| {
            if options.approximate == Some(true) {
                volar_dyn::sysmat::appmat(&inp, s.r)
            } else {
                Ok(s)
            }
        })
        .map_err(|missing| {
            let lines: Vec<&str> = missing.iter().map(|m| m.message().trim()).collect();
            format!("modes: {}", lines.join(" "))
        })?;
    if options.rate_terms == Some(true) {
        // T2764: the pairs by name, on the point's own mesh.
        let terms = if !options.lag_pairs.is_empty() {
            let names = options.lag_pairs.iter();
            let names: Vec<(&str, &str)> = names.map(|(a, b)| (&**a, &**b)).collect();
            let pairs = crate::lag::lag_distances_named(mesh, &names)
                .map_err(|e| format!("modes: no rate terms: {e}"))?;
            crate::lag::rate_terms_with(prepared, file, mesh, &t.point, deldes, &pairs)
        } else if options.lag.as_deref() == Some("along") {
            crate::lag::rate_terms_along(prepared, file, mesh, &t.point, deldes)
        } else {
            crate::lag::rate_terms(prepared, file, mesh, &t.point, deldes)
        }
        .map_err(|e| format!("modes: no rate terms: {e}"))?;
        system = volar_dyn::lagterms::with_rate_terms(&system, &inp, &terms)
            .map_err(|e| format!("modes: no rate terms: {e}"))?;
    }
    let vee = parval[P::Velocity as usize];
    let mut modes = volar_dyn::eigen::eigenmodes(&system.a, vee, refs.bref, unitl)
        .map_err(|e| format!("modes: {}", e.0))?;
    modes.sort_by(|a, b| {
        a.value
            .re
            .total_cmp(&b.value.re)
            .then(b.value.im.total_cmp(&a.value.im))
    });
    let infos = volar_dyn::mode_infos(&modes, vee);
    // T3796: of two oscillations of one name the cells are always the same one's.
    let (modes, infos) = volar_dyn::approx::nearest_first(modes, infos, &system.a);
    let cond = |c: &usize| *c < HQ_FIRST && c % MODE_QUANTITIES.len() == 4;
    let kappas = if wanted.iter().any(cond) {
        volar_dyn::eigen::condition_numbers(&system.a, &modes)
            .map_err(|e| format!("modes: {}", e.0))?
    } else {
        Vec::new()
    };
    // T1283: the handling-qualities columns.
    let n_alpha = {
        let (cl, cl_a) = volar_dyn::hq::lift_and_slope(&inp);
        volar_dyn::hq::load_factor_per_alpha(cl, cl_a)
    };
    let named = |name| {
        let mut both = modes.iter().zip(&infos);
        both.find(|(m, i)| i.name == name && m.value.im >= 0.0)
            .map(|(_, i)| i)
    };
    // T2754: two real roots as one motion.
    let short_period = volar_dyn::hq::short_period_pair(&infos);
    let dutch_roll = named(volar_dyn::ModeName::DutchRoll);
    let level = |level| match level {
        volar_dyn::hq::Level::One => 1.0,
        volar_dyn::hq::Level::Two => 2.0,
        volar_dyn::hq::Level::Three => 3.0,
        volar_dyn::hq::Level::Worse => 4.0,
    };
    // The worst of the modes with the name: two real roots can share it, one
    // of them growing.
    let worst_level = |name| {
        let (cat, class) = hq.expect("a level column needs hq_category and hq_class");
        (infos.iter().filter(|i| i.name == name))
            .map(|i| volar_dyn::hq::mode_level(i, cat, class))
            .max()
            .map_or(f64::NAN, level)
            .to_string()
    };
    // T3155: as `volar modes --margins 1,0` finds them.
    let scales = volar_dyn::listing::margin_scales((1.0, 0.0));
    let left = |&d: &volar_dyn::eigen::Derivative| {
        let (found, _) = volar_dyn::eigen::stability_margin_until_drop(&inp, d, &scales)
            .map_err(|e| format!("modes: {e}"))?;
        let scale = found.filter(|m| m.destabilizing).map(|m| m.scale);
        Ok(scale.unwrap_or(f64::NAN).to_string())
    };
    let left: Result<Vec<String>, String> = margins.iter().map(left).collect();
    let cells = wanted
        .iter()
        .map(|&c| {
            if c == HQ_FIRST {
                return n_alpha.to_string();
            }
            if c == HQ_FIRST + 1 {
                return short_period
                    .map_or(f64::NAN, |(w, _)| {
                        volar_dyn::hq::control_anticipation(w, n_alpha)
                    })
                    .to_string();
            }
            if c == HQ_FIRST + 2 {
                // T1905: checked before the sweep runs.
                let (cat, class) = hq.expect("sp_level needs hq_category and hq_class");
                return short_period
                    .map_or(f64::NAN, |(w, zeta)| {
                        level(volar_dyn::hq::short_period_pair_level(
                            zeta, w, n_alpha, cat, class,
                        ))
                    })
                    .to_string();
            }
            // T2733: the Dutch roll's ratio and level.
            let ratio = |i: &volar_dyn::ModeInfo| i.roll_sideslip.unwrap_or(f64::NAN);
            if c == HQ_FIRST + 3 {
                return dutch_roll.map_or(f64::NAN, ratio).to_string();
            }
            if c == HQ_FIRST + 4 {
                let of = |i: &volar_dyn::ModeInfo| {
                    volar_dyn::hq::omega2_phi_beta(i.natural_frequency, ratio(i))
                };
                return dutch_roll.map_or(f64::NAN, of).to_string();
            }
            if c == HQ_FIRST + 5 {
                return worst_level(volar_dyn::ModeName::DutchRoll);
            }
            // T2750: the other modes' levels.
            if let Some(k) = c.checked_sub(HQ_FIRST + 6) {
                use volar_dyn::ModeName as N;
                return worst_level([N::Phugoid, N::Roll, N::Spiral, N::RollSpiral][k]);
            }
            let (name, _) = MODE_PREFIXES[c / MODE_QUANTITIES.len()];
            let quantity = c % MODE_QUANTITIES.len();
            // T3371: `zeta` and `wn` of two real roots are the one motion's.
            use volar_dyn::ModeName::{DutchRoll, ShortPeriod};
            if (2..4).contains(&quantity) && [ShortPeriod, DutchRoll].contains(&name) {
                return volar_dyn::hq::mode_pair(&infos, name)
                    .map_or(f64::NAN, |(w, zeta)| if quantity == 2 { zeta } else { w })
                    .to_string();
            }
            modes
                .iter()
                .zip(&infos)
                .enumerate()
                .find(|(_, (m, i))| i.name == name && m.value.im >= 0.0)
                .map_or_else(
                    || f64::NAN.to_string(),
                    |(k, (m, i))| {
                        match quantity {
                            0 => m.value.re,
                            1 => m.value.im,
                            2 => i.damping_ratio,
                            3 => i.natural_frequency,
                            _ => kappas[k],
                        }
                        .to_string()
                    },
                )
        })
        .chain(left?);
    Ok(cells.collect())
}

/// The constraint (from 1) that sets variable `v` (from 0) to its own
/// value.
fn own_constraint(v: usize) -> usize {
    use volar_io::run::tables::{ICTOT, IVTOT, Variable};
    if v < IVTOT {
        Variable::ALL[v].default_constraint().index()
    } else {
        ICTOT + (v - IVTOT + 1)
    }
}

/// T2992: the refusal of a sweep whose section polars the caller didn't
/// give, so they are never left out without a word.
fn polars_need_trim(sweep: &volar_io::sweep::SweepFile) -> Result<(), SweepFileError> {
    let Some(p) = &sweep.polars else {
        return Ok(());
    };
    Err(SweepFileError::Bind(BindError {
        line: p.line,
        message: "`polars` needs the model's folder and run case (run_sweep_file)".to_string(),
    }))
}

/// T3667: the refusal of the column `column` of [`STALL_COLUMNS`] at `line` of
/// a sweep without section polars.
fn stall_refusal(column: &str, line: usize) -> SweepFileError {
    let message = volar_io::sweep::stall_needs_polars(column);
    SweepFileError::Bind(BindError { line, message })
}

/// The variables (from 0) `icon` drives by another constraint than their
/// own value.
pub(crate) fn trimmed_variables(icon: &[usize]) -> Vec<usize> {
    (0..icon.len())
        .filter(|&v| icon[v] != own_constraint(v))
        .collect()
}

/// The names of the variables that `icon` (the constraint of each variable,
/// then of each control of `controls`, as in [`crate::RunConstraints`]) trims,
/// as a run file has them: `alpha`, `beta`, `pb/2V`, `qc/2V`, `rb/2V` and the controls.
#[must_use]
pub fn trimmed_names<'a>(icon: &[usize], controls: &[&'a str]) -> Vec<&'a str> {
    let ivtot = volar_io::run::tables::IVTOT;
    let own = ["alpha", "beta", "pb/2V", "qc/2V", "rb/2V"];
    (trimmed_variables(icon).into_iter())
        .map(|v| {
            if v < ivtot {
                own[v]
            } else {
                controls[v - ivtot]
            }
        })
        .collect()
}

/// Variable `v`'s name (from 0) as a sweep file has it.
pub(crate) fn variable_name<'a>(v: usize, controls: &[&'a str]) -> &'a str {
    let ivtot = volar_io::run::tables::IVTOT;
    if v < ivtot {
        RUN_CASE_NAMES[v]
    } else {
        controls[v - ivtot]
    }
}

/// A trimmed state's value of variable `v` (from 0: alpha, beta, the
/// three rates, then the controls) in the run file's units: degrees,
/// `pb/2V`, `qc/2V`, `rb/2V` (stability or body axes as `axes` say, the
/// inverse of [`crate::exec::CaseValues::point`]) and the deflections.
pub(crate) fn run_file_value(
    p: &OperatingPoint,
    v: usize,
    bref: f64,
    cref: f64,
    axes: AxisOptions,
) -> f64 {
    // AVL's own conversion (OUTTOT: ALFA/DTR), so that a sweep's angle is the
    // listing's to the last digit.
    let dtr = std::f64::consts::PI / 180.0;
    let dir = axes.dir();
    let (ca, sa) = if axes.stability_axis_rates {
        (p.alpha.pcos(), p.alpha.psin())
    } else {
        (1.0, 0.0)
    };
    let (w, ivtot) = (p.wrot, volar_io::run::tables::IVTOT);
    match v {
        0 => p.alpha / dtr,
        1 => p.beta / dtr,
        2 => dir * (w.x * ca + w.z * sa) * bref / 2.0,
        3 => w.y * cref / 2.0,
        4 => dir * (w.z * ca - w.x * sa) * bref / 2.0,
        _ => p.delcon[v - ivtot],
    }
}

/// A sweep file's points trimmed (T1553, part of T799, plan B5a): the
/// base is a run case whose variables may be driven by other constraints
/// (`alpha -> CL`, `elevator -> Cm pitchmom`); each point sets its
/// parameters as `volar trim` sets its options (a run-case variable or a
/// control parameter makes that variable direct at the value, `Mach` and
/// `CDo` replace the case's, a design variable sets its change, a model
/// path edits the geometry as [`sweep_file_csv_models_with`] does; a
/// [`TARGET_NAMES`] name (T1560) sets the value a variable is trimmed to,
/// as `volar trim --cl` does, its column [`parameter_column`]'s
/// `target(CL)`) and is
/// trimmed with `EXEC` ([`crate::exec::exec_with_setup`],
/// [`crate::exec::TRIM_ITERATIONS`]) from a fresh session's state (zero
/// angles, rates and deflections), the bodies set up about the case's
/// reference point: bit for bit what [`crate::exec::exec`] gives for the
/// case so edited. Points of one geometry, Mach number and reference
/// point share their setup.
///
/// The CSV is [`sweep_file_csv`]'s with, after the outputs, the column
/// [`ITERATIONS_COLUMN`] (the Newton steps taken) and one
/// [`trim_column`] per variable the base drives by another constraint
/// and no parameter sets, in the run file's units. A point whose trim
/// fails gets AVL's message (`Trim convergence failed`, `Cannot trim.
/// ...`) in its `error` cell. Each trim is exact; `fast` is for the
/// sensitivities alone (T3395).
///
/// With `polars` the [`STALL_COLUMNS`] (T3667) follow
/// [`crate::polar::CLAMPED_COLUMN`]: the strips at the point's state on their
/// own section polars ([`crate::strip_stall::raised_to`]), as
/// `volar solve --decamber` has them after a trim. Where that doesn't solve,
/// as with polars that end before the angles the strips see, these cells
/// hold `NaN`, as a mode column's do for a mode the point doesn't have, and
/// the rest of the row stays.
///
/// The [`PAST_MCR`] column (T2680), how many strips are past Korn's
/// critical Mach number at the point ([`crate::compress`], with `[output]`
/// `kappa`, 0.87 without it), comes after those, before the mode columns.
/// Between them stand the [`MESH_ERRORS`] columns (T2828): each point's
/// state solved again at twice the vortex counts
/// ([`crate::convergence::Doubled`], set up once for the points that share a
/// setup, T2829, and moved from geometry to geometry with it, T3390), so such a sweep takes several times as long; a point whose mesh can't have them fails.
/// After them stand the [`PART_COLUMNS`] in the file's order:
/// [`crate::lag::NormalwashParts::from_others`] of a surface (T3259) and what a
/// surface with its image or a body adds to a derivative of the `ST` listing
/// (T3277, [`Solution::shares`]), and the derivatives by a control's deflection
/// (T3300, [`crate::dermats::variable_derivatives`]); with them stand the
/// [`MORE_DERIVATIVES`] and the [`BALANCE_COLUMNS`] (T3312) of the airplane.
/// The `margin(NAME)` columns (T3155) stand after the mode columns. The columns
/// about a pull-up (T3944, [`volar_io::sweep::is_pull_up`]) are refused here: they
/// need the run case's speed and weight, which [`run_sweep_file`] takes.
///
/// With `polars` (T2992, the `[sweep]` keys `polars`, `karman_tsien` and
/// `wave_drag`) every point is trimmed with the section polars' drag and
/// moments ([`crate::exec::exec_with_polars`], as `volar trim --polars` runs
/// it), each strip's Reynolds number from the base case's velocity and
/// density and its chord in that point's geometry; the mode columns then
/// come from that state, as `volar modes --polars` takes them. After the
/// [`trim_column`]s stand [`WAVE_DRAG_COLUMN`] (with a wave drag) and
/// [`crate::polar::CLAMPED_COLUMN`], how many strips read their table past an
/// edge. The `past_mcr` column takes the wave drag's factor.
///
/// With `[output]` `sensitivities` (T2602) each path adds, after the
/// outputs, [`sensitivity_column`] of every output column, and at the end
/// (before `error`) one of every [`trim_column`]:
/// [`crate::geomsens::trimmed_sensitivities`] of the row's edited file and
/// constraints, so each side is trimmed again, with `fast` as it takes it.
///
/// # Errors
/// [`SweepFileError`]: an unknown parameter name, output column or
/// sensitivity path, and a target no variable is trimmed to.
#[allow(clippy::too_many_arguments)]
pub fn sweep_file_csv_trimmed(
    sweep: &volar_io::sweep::SweepFile,
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &crate::exec::RunConstraints,
    base_deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
    modes: Option<&ModeBase>,
    polars: Option<&PolarBase>,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<String, SweepFileError> {
    trimmed_csv(
        (sweep, false, fast),
        file,
        mesh,
        model_dir,
        latin1,
        base,
        base_deldes,
        axes,
        (modes, None, None),
        (polars, &Unstalled::default()),
        progress,
    )
}

/// [`sweep_file_csv_trimmed`]; `follows` for a base from the header
/// ([`from_header`]). The points without a stall state go to `unstalled`.
#[allow(clippy::too_many_arguments)]
fn trimmed_csv(
    (sweep, follows, fast): (&volar_io::sweep::SweepFile, bool, bool),
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &crate::exec::RunConstraints,
    base_deldes: &[f64],
    axes: AxisOptions,
    (modes, pull_up, flown): (Option<&ModeBase>, Option<&PullUp>, Option<&Flown>),
    (polars, unstalled): (Option<&PolarBase>, &Unstalled),
    progress: &mut dyn FnMut(usize, usize),
) -> Result<String, SweepFileError> {
    use crate::exec::{Session, TRIM_ITERATIONS, exec_with_setup};
    use rayon::prelude::*;
    use volar_io::run::tables::IVTOT;
    if polars.is_none() {
        polars_need_trim(sweep)?;
    }
    let sens_paths = sensitivity_paths(sweep, file)?;
    check_surfaces(sweep, file)?;
    // T1905: the category and class of the level columns.
    let hq = sweep.hq.as_ref().map(|(a, b)| hq_names(a, b));
    // T1554: the mode columns, apart from the other outputs.
    let mut rest = sweep.clone();
    rest.columns.clear();
    rest.column_lines.clear();
    let mut wanted_modes = Vec::new();
    let mut margins = Vec::new();
    let needs_mass = |column: &str, line: usize| {
        SweepFileError::Bind(BindError {
            line,
            message: format!(
                "mode column `{column}` needs a mass file (the system's mass and inertia)"
            ),
        })
    };
    // T3944: [`run_sweep_file`] has refused it with the reason.
    let no_pull_up = |column: &str, line: usize| {
        SweepFileError::Bind(BindError {
            line,
            message: format!("column `{column}` needs the speed and the weight of a run case"),
        })
    };
    // T2680: the critical Mach count, from the same solved state.
    let past_mcr = sweep.columns.iter().any(|c| c == PAST_MCR);
    let kappa = (sweep.kappa)
        .or(polars.and_then(|p| p.wave_drag))
        .unwrap_or(crate::compress::KAPPA_CONVENTIONAL);
    // T2828: the mesh errors asked for, by index in `MESH_ERRORS`.
    let mut mesh_errors = Vec::new();
    // T3667: the stall columns, by index in `STALL_COLUMNS`.
    let mut stall = Vec::new();
    // T3259, T3277, T3300: the columns about one surface, body or control, and (T3280) the
    // whole airplane's derivatives beside `DERIVATIVES`.
    let mut parts = Vec::new();
    for (c, &line) in sweep.columns.iter().zip(&sweep.column_lines) {
        if let Some(k) = MESH_ERRORS.iter().position(|m| m == c) {
            mesh_errors.push(k);
            continue;
        }
        if let Some(k) = STALL_COLUMNS.iter().position(|s| s == c) {
            if polars.is_none() {
                return Err(stall_refusal(c, line));
            }
            stall.push(k);
            continue;
        }
        if let Some((value, name)) = part_column(c) {
            // T3155: from the modes' system, with the mode columns.
            if value == PartValue::Margin {
                if modes.is_none() {
                    return Err(needs_mass(c, line));
                }
                let all = volar_dyn::eigen::Derivative::all();
                margins.extend(all.into_iter().filter(|d| d.name() == name));
                continue;
            }
            if value == PartValue::PerG && pull_up.is_none() {
                return Err(no_pull_up(c, line));
            }
            parts.push((c, (value, Some(name))));
            continue;
        }
        // T3280, T3312.
        if let Some(value) = whole_column(c) {
            if volar_io::sweep::is_pull_up(c) && pull_up.is_none() {
                return Err(no_pull_up(c, line));
            }
            parts.push((c, (value, None)));
            continue;
        }
        match MODE_COLUMNS.iter().position(|m| m == c) {
            Some(k) => {
                if modes.is_none() {
                    return Err(needs_mass(c, line));
                }
                // T1905: a level column needs the category and class.
                if LEVEL_COLUMNS.contains(&MODE_COLUMNS[k]) && hq.is_none() {
                    return Err(SweepFileError::Bind(BindError {
                        line,
                        message: level_needs_hq(c),
                    }));
                }
                wanted_modes.push(k);
            }
            None if c == PAST_MCR => {}
            None => {
                rest.columns.push(c.clone());
                rest.column_lines.push(line);
            }
        }
    }
    let (columns, pick) = if !sweep.columns.is_empty() && rest.columns.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        output_columns(&rest)?
    };
    let controls = file.control_names();
    let designs = file.design_names();
    enum Slot {
        Run(usize),
        Control(usize),
        Design(usize),
        /// T1560: a constraint's value, by its index (from 0).
        Target(usize),
        Model,
    }
    let mut slots = Vec::with_capacity(sweep.parameters.len());
    for p in &sweep.parameters {
        let name = p.path.as_str();
        let bind = |message| {
            SweepFileError::Bind(BindError {
                line: p.line,
                message,
            })
        };
        slots.push(
            if let Some(k) = RUN_CASE_NAMES.iter().position(|n| *n == name) {
                Slot::Run(k)
            } else if let Some(k) = controls.iter().position(|n| *n == name) {
                Slot::Control(k)
            } else if let Some(k) = designs.iter().position(|n| *n == name) {
                Slot::Design(k)
            } else if let Some(c) = volar_io::sweep::target_constraint(name) {
                Slot::Target(c.index() - 1)
            } else if volar_io::avl::is_model_path(name) {
                volar_io::avl::model_value(file, name).map_err(bind)?;
                Slot::Model
            } else {
                return Err(bind(volar_io::sweep::unknown_parameter(
                    name, &controls, &designs,
                )));
            },
        );
    }
    // The variable each parameter makes direct (from 0).
    let direct = |slot: &Slot| match *slot {
        Slot::Run(k) if k < IVTOT => Some(k),
        Slot::Control(k) => Some(IVTOT + k),
        _ => None,
    };
    let trimmed: Vec<usize> = trimmed_variables(&base.icon)
        .into_iter()
        .filter(|&v| !slots.iter().any(|s| direct(s) == Some(v)))
        .collect();
    let variable = |v: usize| variable_name(v, &controls);
    // T1560: a target must still drive a variable.
    for (slot, p) in slots.iter().zip(&sweep.parameters) {
        if let Slot::Target(c) = *slot
            && !trimmed.iter().any(|&v| base.icon[v] == c + 1)
        {
            let dropped = (0..base.icon.len()).find(|&v| base.icon[v] == c + 1);
            return Err(SweepFileError::Bind(BindError {
                line: p.line,
                message: volar_io::sweep::target_refusal(&p.path, dropped.map(variable)),
            }));
        }
    }
    let with_wave = polars.is_some_and(|p| p.wave_drag.is_some());
    let mut extra = vec![ITERATIONS_COLUMN.to_string()];
    extra.extend(trimmed.iter().map(|&v| trim_column(variable(v))));
    if polars.is_some() {
        if with_wave {
            extra.push(WAVE_DRAG_COLUMN.to_string());
        }
        extra.push(crate::polar::CLAMPED_COLUMN.to_string());
        extra.extend(stall.iter().map(|&k| STALL_COLUMNS[k].to_string()));
    }
    if past_mcr {
        extra.push(PAST_MCR.to_string());
    }
    for &k in &mesh_errors {
        extra.push(MESH_ERRORS[k].to_string());
    }
    extra.extend(parts.iter().map(|(c, _)| (*c).clone()));
    extra.extend(wanted_modes.iter().map(|&k| MODE_COLUMNS[k].to_string()));
    extra.extend(margins.iter().map(|d| format!("margin({})", d.name())));
    // T2602: the trimmed variables' own sensitivities, path by path.
    for (path, _) in &sens_paths {
        extra.extend(
            trimmed
                .iter()
                .map(|&v| sensitivity_column(&trim_column(variable(v)), path)),
        );
        // T3615: and the wave drag's.
        extra.extend(with_wave.then(|| sensitivity_column(WAVE_DRAG_COLUMN, path)));
    }
    let n_last = sens_paths.len() * (trimmed.len() + usize::from(with_wave));
    let tol = sweep.sensitivity_control.tol;
    let n_sens = sens_paths.len() * per_path(sweep, &pick);
    let model: Vec<usize> = (0..slots.len())
        .filter(|&k| matches!(slots[k], Slot::Model))
        .collect();
    let rows = sweep.points();
    let derived = derived_rows(sweep, file, &controls, &designs, &rows)?;
    let groups = geometry_groups(&model, &rows, &derived);
    let n_controls = controls.len();
    // One row's outcome: its state, the solution (or the whole error
    // text), the reference quantities and the cells after the outputs.
    type Trimmed = (
        OperatingPoint,
        Result<Result<Solution, SolveError>, String>,
        References,
        Vec<String>,
    );
    let empty = vec![String::new(); n_sens + extra.len()];
    // T3242: whether the points move what the base takes from the header.
    let paths = (model.iter().map(|&k| &sweep.parameters[k].path))
        .chain(sweep.derived.iter().map(|d| &d.path));
    let held = volar_io::sweep::HELD_NAMES;
    let follows = follows && { paths.clone() }.any(|p| held.iter().any(|(n, _)| n == p));
    // T3959: or the areas that the lift and the pitch rate at a load factor
    // come from.
    let flown = flown.filter(|_| { paths }.any(|p| p == "Sref" || p == "Cref"));
    // The run case and the design changes of a row.
    let row_case = |i: usize| {
        let mut c = base.clone();
        if follows || flown.is_some() {
            let edited = edited_model(sweep, file, &model, &rows[i], &derived[i]);
            if follows {
                from_header(&edited, &mut c.xyz_ref, &mut c.cdref);
            }
            if let Some(f) = flown {
                f.fly(&edited, &mut c.conval);
            }
        }
        let mut deldes = base_deldes.to_vec();
        for (slot, &x) in slots.iter().zip(&rows[i]) {
            if let Some(v) = direct(slot) {
                c.icon[v] = own_constraint(v);
                c.conval[own_constraint(v) - 1] = x;
            }
            match *slot {
                Slot::Run(5) => c.mach = x,
                Slot::Run(6) => c.cdref = x,
                Slot::Run(k @ 7..) => c.xyz_ref[k - 7] = x,
                Slot::Design(k) => deldes[k] = x,
                Slot::Target(k) => c.conval[k] = x,
                _ => {}
            }
        }
        (c, deldes)
    };
    // T2828: why a point has no mesh errors, on one line.
    let mesh_error = |e: crate::convergence::ConvergenceError| {
        let text = e.to_string();
        let text = text.strip_prefix("mesh: ").unwrap_or(&text);
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        format!("mesh error: {}", lines.join(" "))
    };
    // What the rows of one geometry share: the edited file, its mesh, the
    // strips' thickness ratios and the setups by Mach number and reference
    // point (bits), each with the doubled mesh's when mesh errors are asked
    // for (T2829).
    type Finer = Result<crate::convergence::Doubled, String>;
    type Setup = ([u64; 4], Result<crate::Prepared, String>, Option<Finer>);
    struct Shared<'a> {
        edited: volar_io::avl::AvlFile,
        mesh: Result<std::borrow::Cow<'a, volar_geom::mesh::Mesh>, String>,
        thickness: Option<Result<Vec<f64>, String>>,
        polars: Option<Result<GeometryPolars, String>>,
        setups: Vec<Setup>,
    }
    let setup_key = |c: &crate::exec::RunConstraints| {
        let r = c.xyz_ref;
        [c.mach, r[0], r[1], r[2]].map(f64::to_bits)
    };
    // Some rows by their setup.
    let by_setup = |some: &[usize]| {
        let mut sets: Vec<([u64; 4], Vec<usize>)> = Vec::new();
        for &i in some {
            let key = setup_key(&row_case(i).0);
            match sets.iter_mut().find(|(k, _)| *k == key) {
                Some((_, rows)) => rows.push(i),
                None => sets.push((key, vec![i])),
            }
        }
        sets
    };
    // `set_up` makes its setups when the geometries are solved apart.
    let share = |members: &Vec<usize>| -> Shared<'_> {
        let i = members[0];
        let edited = edited_model(sweep, file, &model, &rows[i], &derived[i]);
        let mesh = if model.is_empty() && sweep.derived.is_empty() {
            Ok(std::borrow::Cow::Borrowed(mesh))
        } else {
            let built = volar_geom::mesh::Mesh::from_avl(&edited, model_dir, latin1);
            built.map(std::borrow::Cow::Owned).map_err(|e| {
                let text = e.to_string();
                let lines: Vec<&str> = text.lines().map(str::trim).collect();
                format!("geometry: {}", lines.join(" "))
            })
        };
        // T2680: the strips' thickness ratios of this geometry.
        let thickness = past_mcr.then(|| {
            crate::compress::strip_thickness_ratios(&edited, model_dir)
                .map_err(|e| format!("past_mcr: {e}"))
        });
        let polars = (polars.zip(mesh.as_ref().ok())).map(|(p, m)| p.on(&edited, m, model_dir));
        Shared {
            edited,
            mesh,
            thickness,
            polars,
            setups: Vec::new(),
        }
    };
    // T3390: the doubled mesh's setup of a geometry, moved from the last one's
    // when there is one.
    let doubled = |last: Option<crate::convergence::Doubled>,
                   edited: &volar_io::avl::AvlFile,
                   key: &[u64; 4]|
     -> Option<Finer> {
        let dir = (model_dir, latin1);
        (!mesh_errors.is_empty()).then(|| {
            match last {
                Some(d) if fast => d.into_moved_fast(edited, dir),
                Some(d) => d.into_moved(edited, dir),
                None => {
                    let [mach, x, y, z] = key.map(f64::from_bits);
                    crate::convergence::Doubled::new(edited, dir, mach, [x, y, z])
                }
            }
            .and_then(|d| match polars {
                Some(p) => d.with_polars(p, model_dir),
                None => Ok(d),
            })
            .map_err(mesh_error)
        })
    };
    let set_up = |s: &Shared<'_>, members: &Vec<usize>| -> Vec<Setup> {
        let mut setups: Vec<Setup> = Vec::new();
        if let Ok(mesh) = &s.mesh {
            for &i in members {
                let (c, _) = row_case(i);
                let key = setup_key(&c);
                if setups.iter().all(|(k, ..)| *k != key) {
                    // T3632: the matrices of another point at this Mach number.
                    let near = setups.iter().find(|(k, p, _)| k[0] == key[0] && p.is_ok());
                    let p = match near {
                        Some((_, Ok(p), _)) => p.about(&s.edited, mesh, c.xyz_ref, c.xyz_ref),
                        _ => crate::Prepared::new(&s.edited, mesh, c.mach, c.xyz_ref, c.xyz_ref),
                    };
                    let finer = match near {
                        Some((_, _, Some(Ok(d)))) => Some(d.about(c.xyz_ref).map_err(mesh_error)),
                        _ => doubled(None, &s.edited, &key),
                    };
                    setups.push((key, p.map_err(|e| e.to_string()), finer));
                }
            }
        }
        setups
    };
    // T3582: a solved row whose mesh errors are still to come, for all the
    // rows of a setup at once: the place of their cells and the state.
    struct Waits {
        at: usize,
        point: OperatingPoint,
        deldes: Vec<f64>,
        totals: crate::totals::Totals,
    }
    let count_made_up = stall.iter().any(|&k| STALL_COLUMNS[k] == "made_up_strips");
    type Camber = Option<Result<crate::decamber::StripCamber, SolveError>>;
    let solve_row = |shared: &Shared<'_>,
                     setup: Option<&Setup>,
                     camber: &Camber,
                     i: usize,
                     waits: &mut Option<Waits>|
     -> Trimmed {
        let Shared {
            edited,
            mesh,
            thickness,
            polars: on_mesh,
            ..
        } = shared;
        let refs = crate::exec::references(&edited.header);
        let (bref, cref) = (edited.header.bref_used(), edited.header.cref_used());
        let (c, deldes) = row_case(i);
        let start = Session::new().start(&c, n_controls);
        if let Some(why) = volar_geom::input::held_twice(edited, &c.icon) {
            return (start, Err(why), refs, empty.clone());
        }
        let mesh = match mesh {
            Ok(m) => m.as_ref(),
            Err(e) => return (start, Err(e.clone()), refs, empty.clone()),
        };
        let (_, prepared, doubled) = setup.expect("a setup for each mesh and key");
        let prepared = match prepared {
            Ok(p) => p,
            Err(e) => return (start, Err(e.clone()), refs, empty.clone()),
        };
        let on_mesh = match on_mesh.as_ref().map(Result::as_ref).transpose() {
            Ok(p) => p,
            Err(e) => return (start, Err(e.clone()), refs, empty.clone()),
        };
        let r = match on_mesh {
            // T2992: as `volar trim --polars`.
            Some(p) => (p.trim(
                prepared,
                edited,
                mesh,
                (&c.icon, &c.conval),
                &start,
                &deldes,
                TRIM_ITERATIONS,
                axes,
            ))
            .map(|(t, read)| (t, Some(read))),
            None => exec_with_setup(
                prepared,
                edited,
                mesh,
                &c.icon,
                &c.conval,
                &start,
                &deldes,
                TRIM_ITERATIONS,
                axes,
            )
            .map(|t| (t, None)),
        };
        match r {
            Ok((t, read)) => {
                // The sensitivities' cells here and at the row's end are
                // `sensitivity_cells`' to fill.
                let mut cells = vec![String::new(); n_sens];
                cells.push(t.steps.len().to_string());
                cells.extend(
                    trimmed
                        .iter()
                        .map(|&v| run_file_value(&t.point, v, bref, cref, axes).to_string()),
                );
                if let Some(read) = read {
                    cells.extend(read.wave_share.map(|s| s.to_string()));
                    cells.push(read.clamps.len().to_string());
                }
                if let (Some(base), Some(p), Some(Ok(camber))) = (polars, on_mesh, camber) {
                    let model = (edited, mesh, camber);
                    let state = p.stall(prepared, model, (base, count_made_up), &t.point, &deldes);
                    if let Err(why) = &state {
                        let mut found = unstalled.lock().unwrap_or_else(|e| e.into_inner());
                        found.push((i, why.clone()));
                    }
                    cells.extend(stall.iter().map(|&k| match (&state, STALL_COLUMNS[k]) {
                        (Ok((least, ..)), "stall_margin") => {
                            least.map_or(f64::NAN, |(_, m)| m).to_string()
                        }
                        (Ok((_, stalled, _)), "stalled_strips") => stalled.to_string(),
                        (Ok((_, _, made_up)), _) => made_up.to_string(),
                        (Err(_), _) => f64::NAN.to_string(),
                    }));
                } else {
                    cells.extend(stall.iter().map(|_| f64::NAN.to_string()));
                }
                match thickness {
                    Some(Ok(tc)) => {
                        let rows = crate::compress::state_critical_rows(
                            mesh,
                            &t.point,
                            &t.solution,
                            tc,
                            kappa,
                        );
                        let past = rows.iter().filter(|r| c.mach > r.mach).count();
                        cells.push(past.to_string());
                    }
                    Some(Err(e)) => {
                        return (t.point, Err(e.clone()), refs, empty.clone());
                    }
                    None => {}
                }
                match doubled {
                    Some(Ok(_)) => {
                        *waits = Some(Waits {
                            at: cells.len(),
                            point: t.point.clone(),
                            deldes: deldes.clone(),
                            totals: t.solution.totals.clone(),
                        });
                        cells.extend(mesh_errors.iter().map(|_| String::new()));
                    }
                    Some(Err(e)) => return (t.point, Err(e.clone()), refs, empty.clone()),
                    None => {}
                }
                if !parts.is_empty() {
                    let wanted = parts.iter().map(|(_, p)| *p);
                    let state = (&t.point, &deldes[..], &t.solution);
                    match part_cells(wanted, (edited, mesh), prepared, state, axes, pull_up) {
                        Ok(more) => cells.extend(more),
                        Err(e) => return (t.point, Err(e.to_string()), refs, empty.clone()),
                    }
                }
                if let Some(m) = modes.filter(|_| !(wanted_modes.is_empty() && margins.is_empty()))
                {
                    use volar_io::run::tables::Parameter as P;
                    let mut parval = m.parval;
                    parval[P::Mach as usize] = c.mach;
                    parval[P::Cd0 as usize] = c.cdref;
                    // T3241.
                    for (p, x) in [P::XCg, P::YCg, P::ZCg].into_iter().zip(c.xyz_ref) {
                        parval[p as usize] = x;
                    }
                    // `volar modes` on a run file of this case
                    // alone: OPER's X (the trim above), then
                    // MODE's own EXEC from the state X left. T2992:
                    // with polars it takes the trim's state itself.
                    let again = match polars {
                        Some(_) => Ok(t.clone()),
                        None => exec_with_setup(
                            prepared,
                            edited,
                            mesh,
                            &c.icon,
                            &c.conval,
                            &t.point,
                            &deldes,
                            crate::MODE_ITERATIONS,
                            AxisOptions::default(),
                        ),
                    };
                    let more = again.map_err(|e| format!("modes: {e}")).and_then(|t2| {
                        mode_cells(
                            (edited, mesh),
                            ModeBase {
                                parval,
                                unitl: m.unitl,
                            },
                            &t2,
                            Wanted {
                                columns: &wanted_modes,
                                margins: &margins,
                                hq,
                                system: &sweep.mode_system,
                            },
                            prepared,
                            &deldes,
                        )
                    });
                    match more {
                        Ok(more) => cells.extend(more),
                        Err(e) => return (t.point, Err(e), refs, empty.clone()),
                    }
                }
                cells.extend(vec![String::new(); n_last]);
                (t.point, Ok(Ok(t.solution)), refs, cells)
            }
            Err(e) => {
                let why = volar_geom::input::IdleControl::trim_reason(edited, &c.icon);
                let mut e = e.to_string();
                if !why.is_empty() {
                    e.truncate(e.trim_end().len());
                    e += &why;
                }
                (start, Err(e), refs, empty.clone())
            }
        }
    };
    // T2602: d(column)/d(path) of each trimmed row's state trimmed again on
    // each side (empty for a failed side), and of its trimmed variables at the
    // row's end. T3601: the rows of one geometry share the sides' setups.
    // They start from the points' own (T3602).
    let sensitivity_cells = |shared: &Shared<'_>,
                             setup: Option<&Setup>,
                             rows: &mut [(usize, Trimmed)]| {
        if sens_paths.is_empty() {
            return;
        }
        let lent: Vec<_> = match (&shared.mesh, setup) {
            (Ok(m), Some((_, Ok(p), _))) => vec![(m.as_ref(), p)],
            _ => Vec::new(),
        };
        let mut good: Vec<_> = rows.iter_mut().filter(|(_, r)| r.1.is_ok()).collect();
        let states: Vec<_> = good.iter().map(|(i, _)| row_case(*i)).collect();
        let states: Vec<crate::geomsens::ToTrim<'_>> =
            (states.iter()).map(|(c, d)| (c.clone(), &d[..])).collect();
        let sens = crate::geomsens::trimmed_at(
            &shared.edited,
            crate::geomsens::Meshing {
                polars,
                ..crate::geomsens::Meshing::new(model_dir, latin1)
            },
            &lent,
            &states,
            &sens_paths,
            tol,
            axes,
            fast,
        )
        .expect("checked above");
        let cell = |d: &Result<Vec<f64>, String>, k: usize| {
            d.as_ref()
                .map_or_else(|_| String::new(), |d| d[k].to_string())
        };
        let own = crate::geomsens::COLUMNS + PRINTED_MOMENTS.len();
        for ((_, row), sens) in good.iter_mut().zip(&sens) {
            let first = sens.iter().flat_map(|s| {
                let error = tol.map(|_| error_cell(s.derivatives.is_ok(), s.relative_error));
                (pick.iter().map(|&p| cell(&s.derivatives, p.index()))).chain(error)
            });
            let ends = trimmed.len() + usize::from(with_wave);
            let last = (sens.iter()).flat_map(|s| (0..ends).map(|k| cell(&s.derivatives, own + k)));
            let end = row.3.len() - n_last;
            row.3.splice(..n_sens, first);
            row.3.splice(end.., last);
        }
    };
    // Rows of one setup, side by side, then their mesh errors in one pass and
    // their sensitivities.
    let solve_rows = |shared: &Shared<'_>, setup: Option<&Setup>, some: &[usize]| {
        // T3667: once for the rows of a setup.
        let camber: Camber = match (setup, &shared.mesh) {
            (Some((_, Ok(p), _)), Ok(m)) if !stall.is_empty() => Some(p.strip_camber(m)),
            _ => None,
        };
        let solved: Vec<(Trimmed, Option<Waits>)> = some
            .par_iter()
            .map(|&i| {
                let mut waits = None;
                (solve_row(shared, setup, &camber, i, &mut waits), waits)
            })
            .collect();
        let states: Vec<_> = (solved.iter())
            .filter_map(|(_, w)| w.as_ref().map(|w| (&w.point, &w.deldes[..], &w.totals)))
            .collect();
        let checked = match setup {
            Some((_, _, Some(Ok(d)))) => d.check_states(&states),
            _ => Vec::new(),
        };
        let mut checked = checked.into_iter();
        let each = solved.into_iter().map(|(mut row, waits)| {
            let Some(w) = waits else { return row };
            match checked.next().expect("one per state") {
                Ok(e) if row.1.is_ok() => {
                    let both = [e.cl.coarse_error(), e.cdi.coarse_error()];
                    for (cell, &k) in row.3[w.at..].iter_mut().zip(&mesh_errors) {
                        *cell = both[k].to_string();
                    }
                }
                Ok(_) => {}
                Err(e) => row = (w.point, Err(mesh_error(e)), row.2, empty.clone()),
            }
            row
        });
        let mut rows: Vec<(usize, Trimmed)> = some.iter().copied().zip(each).collect();
        sensitivity_cells(shared, setup, &mut rows);
        rows
    };
    let total = rows.len();
    let batch = rayon::current_num_threads().max(1);
    // T3607: how many geometries at a time, each with its setups.
    let places = if sens_paths.is_empty() && mesh_errors.is_empty() {
        batch
    } else {
        with_sides(mesh.vortices.len(), !mesh_errors.is_empty(), batch)
    };
    // T3582, T3601: more rows at a time where they share the doubled mesh's
    // pass or the setups of the sensitivities' sides.
    let at_once = batch
        * if mesh_errors.is_empty() && sens_paths.is_empty() {
            1
        } else {
            SHARED_ROWS
        };
    let mut solved: Vec<Option<Trimmed>> = (0..total).map(|_| None).collect();
    let mut n_done = 0;
    // T2831: for each Mach number, the geometries with rows there
    // (`(group, its rows)`).
    type Links = Vec<(usize, Vec<usize>)>;
    let mut chains: Vec<(u64, Links)> = Vec::new();
    for (g, (_, members)) in groups.iter().enumerate() {
        for &i in members {
            let key = row_case(i).0.mach.to_bits();
            let c = match chains.iter().position(|c| c.0 == key) {
                Some(c) => &mut chains[c].1,
                None => {
                    chains.push((key, Vec::new()));
                    &mut chains.last_mut().expect("just pushed").1
                }
            };
            match c.last_mut() {
                Some((last, rows)) if *last == g => rows.push(i),
                _ => c.push((g, vec![i])),
            }
        }
    }
    let links: usize = chains.iter().map(|c| c.1.len()).sum();
    // With fewer moves than full setups the geometries are better solved
    // apart.
    let chained = links >= 2 * chains.len();
    if chained {
        let shared: Vec<Shared<'_>> = groups.par_iter().map(|(_, m)| share(m)).collect();
        // The rows of `links`, each geometry's setup moved from the previous
        // one's; `after` sees them geometry by geometry.
        // What the next geometry's setups are moved from: the last one's
        // number and setup, and the doubled mesh's.
        type Before = (
            Option<(usize, [u64; 4], crate::Prepared)>,
            Option<crate::convergence::Doubled>,
        );
        let follow = |links: &[(usize, Vec<usize>)],
                      (last, last_doubled): &mut Before,
                      after: &mut dyn FnMut(Vec<(usize, Trimmed)>)| {
            for (g, here) in links {
                let s = &shared[*g];
                let setup: Option<Setup> = s.mesh.as_ref().ok().map(|mesh| {
                    let (c, _) = row_case(here[0]);
                    let (key, made) = match last.take() {
                        Some((old, key, p)) => {
                            let old = shared[old].mesh.as_ref().expect("it had a setup");
                            (key, p.into_moved(old, &s.edited, mesh))
                        }
                        None => (
                            setup_key(&c),
                            crate::Prepared::new(&s.edited, mesh, c.mach, c.xyz_ref, c.xyz_ref),
                        ),
                    };
                    let finer = doubled(last_doubled.take(), &s.edited, &key);
                    (key, made.map_err(|e| e.to_string()), finer)
                });
                for (key, rows) in by_setup(here) {
                    // T3633: the other reference points take its matrices.
                    let there = setup.as_ref().filter(|s| s.0 != key).map(|(_, p, finer)| {
                        let at = row_case(rows[0]).0.xyz_ref;
                        let mesh = s.mesh.as_ref().expect("it has a setup");
                        let p = (p.as_ref().map_err(Clone::clone)).and_then(|p| {
                            let p = p.about(&s.edited, mesh, at, at);
                            p.map_err(|e| e.to_string())
                        });
                        let finer = (finer.as_ref()).map(|d| match d {
                            Ok(d) => d.about(at).map_err(mesh_error),
                            Err(e) => Err(e.clone()),
                        });
                        (key, p, finer)
                    });
                    for some in rows.chunks(at_once) {
                        after(solve_rows(s, there.as_ref().or(setup.as_ref()), some));
                    }
                }
                if let Some((key, made, finer)) = setup {
                    *last = made.ok().map(|p| (*g, key, p));
                    *last_doubled = finer.and_then(Result::ok);
                }
            }
        };
        for (_, links) in &chains {
            let mut keep = |rows: Vec<(usize, Trimmed)>| {
                n_done += rows.len();
                for (i, t) in rows {
                    solved[i] = Some(t);
                }
                progress(n_done, total);
            };
            // T3607, T3611: after the first geometry that has a setup several places go on side
            // by side, each moving its own copy of the setups. The progress is
            // told after a geometry of each, on a small lattice after some
            // CHAIN_ROWS rows of each.
            let mut one: Before = (None, None);
            let mut rest = &links[..];
            while let (None, Some((first, after))) = (&one.0, rest.split_first()) {
                follow(std::slice::from_ref(first), &mut one, &mut keep);
                rest = after;
            }
            let count = match &one.0 {
                Some((_, _, p)) if sens_paths.is_empty() && mesh_errors.is_empty() => {
                    strands(rest.len(), p.memory(), batch)
                }
                _ => places.min(rest.len()).max(1),
            };
            if count == 1 {
                follow(rest, &mut one, &mut keep);
                continue;
            }
            let rows: usize = rest.iter().map(|(_, here)| here.len()).sum();
            let round = match mesh.vortices.len() < CHAIN_ALONE_MIN {
                true => (CHAIN_ROWS * rest.len()).div_ceil(rows.max(1)).max(1),
                false => 1,
            };
            let mut before = vec![one; count];
            for some in rest.chunks(count * round) {
                let parts: Vec<Vec<(usize, Trimmed)>> = some
                    .par_chunks(some.len().div_ceil(count))
                    .zip(&mut before)
                    .map(|(links, before)| {
                        let mut rows = Vec::new();
                        follow(links, before, &mut |r| rows.extend(r));
                        rows
                    })
                    .collect();
                keep(parts.into_iter().flatten().collect());
            }
        }
    }
    // Otherwise the geometries a thread's worth at a time, their rows in
    // parallel.
    let apart = if chained { &groups[..0] } else { &groups[..] };
    for chunk in apart.chunks(places) {
        let shared: Vec<Shared<'_>> = chunk
            .par_iter()
            .map(|(_, m)| {
                let mut s = share(m);
                s.setups = set_up(&s, m);
                s
            })
            .collect();
        let todo: Vec<(&Shared<'_>, usize)> = shared
            .iter()
            .zip(chunk)
            .flat_map(|(s, (_, m))| m.iter().map(move |&i| (s, i)))
            .collect();
        for some in todo.chunks(at_once) {
            // The rows of each setup together.
            type Rows<'a, 'b> = (&'a Shared<'b>, Option<&'a Setup>, Vec<usize>);
            let mut sets: Vec<Rows<'_, '_>> = Vec::new();
            for &(s, i) in some {
                let key = setup_key(&row_case(i).0);
                let setup = s.setups.iter().find(|(k, ..)| *k == key);
                let same = |x: &&mut Rows<'_, '_>| {
                    std::ptr::eq(x.0, s) && x.1.map(|t| t.0) == setup.map(|t| t.0)
                };
                match sets.iter_mut().find(same) {
                    Some(x) => x.2.push(i),
                    None => sets.push((s, setup, vec![i])),
                }
            }
            let parts: Vec<Vec<(usize, Trimmed)>> = (sets.par_iter())
                .map(|(s, setup, rows)| solve_rows(s, *setup, rows))
                .collect();
            for (i, t) in parts.into_iter().flatten() {
                solved[i] = Some(t);
            }
            n_done += some.len();
            progress(n_done, total);
        }
    }
    let solved: Vec<Trimmed> = solved
        .into_iter()
        .map(|t| t.expect("every row in a group"))
        .collect();
    Ok(csv_text(
        sweep,
        &extra,
        &columns,
        &pick,
        axes,
        rows.iter().zip(&solved).map(|(v, (p, r, refs, cells))| {
            let r = match r {
                Ok(r) => Ok(r),
                Err(e) => Err(e.as_str()),
            };
            (v.as_slice(), p, r, *refs, cells.as_slice())
        }),
    ))
}

/// The CSV name of the sensitivity column of output `column` to model
/// path `path` (T804): `d(CL)/d(WING.section2.chord)`.
#[must_use]
pub fn sensitivity_column(column: &str, path: &str) -> String {
    format!("d({column})/d({path})")
}

/// Where each output column comes from (see [`output_columns`]).
/// Where an `[output]` column comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pick {
    /// [`OUTPUTS`]`[k]`.
    Output(usize),
    /// [`DERIVATIVES`]`[k]`.
    Derivative(usize),
    /// [`PRINTED_MOMENTS`]`[k]`.
    Moment(usize),
}

impl Pick {
    /// Its place in [`crate::geomsens::trimmed_columns`].
    fn index(self) -> usize {
        match self {
            Self::Output(k) => k,
            Self::Derivative(k) => OUTPUTS.len() + k,
            Self::Moment(k) => OUTPUTS.len() + DERIVATIVES.len() + k,
        }
    }
}

/// The refusal ([`SweepFileError::Column`]) of every `[output]` column of
/// `sweep` that is none of those a sweep knows, in the file's order (T3256).
/// A run stops at the first.
#[must_use]
pub fn column_refusals(sweep: &volar_io::sweep::SweepFile) -> Vec<SweepFileError> {
    let (past, errors) = ([PAST_MCR], MESH_ERRORS);
    let known = [
        &OUTPUTS[..],
        &DERIVATIVES,
        &PRINTED_MOMENTS,
        &past,
        &errors,
        &STALL_COLUMNS,
        &MORE_DERIVATIVES,
        &BALANCE_COLUMNS,
        &MODE_COLUMNS,
    ]
    .concat();
    (sweep.columns.iter().zip(&sweep.column_lines))
        .filter(|(name, _)| !known.contains(&name.as_str()) && part_column(name).is_none())
        .map(|(name, &line)| SweepFileError::Column {
            name: name.clone(),
            line,
        })
        .collect()
}

/// The `[output]` columns ([`OUTPUTS`] when none are given) and where each
/// comes from.
fn output_columns(
    sweep: &volar_io::sweep::SweepFile,
) -> Result<(Vec<String>, Vec<Pick>), SweepFileError> {
    let columns: Vec<String> = if sweep.columns.is_empty() {
        OUTPUTS.iter().map(|s| (*s).to_string()).collect()
    } else {
        sweep.columns.clone()
    };
    let mut pick = Vec::with_capacity(columns.len());
    for (i, c) in columns.iter().enumerate() {
        let at = |names: &[&str]| names.iter().position(|o| o == c);
        let found = at(&OUTPUTS)
            .map(Pick::Output)
            .or_else(|| at(&DERIVATIVES).map(Pick::Derivative))
            .or_else(|| at(&PRINTED_MOMENTS).map(Pick::Moment));
        pick.push(found.ok_or_else(|| SweepFileError::Column {
            name: c.clone(),
            line: sweep.column_lines.get(i).copied().unwrap_or(0),
        })?);
    }
    Ok((columns, pick))
}

type Bound = (crate::exec::CaseValues, Vec<f64>);

/// The operating points of `bound` on `file`'s header and their results, as
/// [`solve_grid`] solves them, one setup for all design changes (T1280);
/// `progress(done)` after each batch.
fn solve_bound(
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    bound: &[Bound],
    axes: AxisOptions,
    fast: bool,
    progress: &mut dyn FnMut(usize),
) -> (Vec<OperatingPoint>, Vec<Result<Solution, SolveError>>) {
    let points: Vec<OperatingPoint> = bound
        .iter()
        .map(|(v, _)| v.point(&file.header, axes))
        .collect();
    let how = (fast, crate::ForceOptions::default());
    let deldes = |k: usize| bound[k].1.as_slice();
    let (results, _) = solve_states(file, mesh, &points, &deldes, how, progress);
    (points, results)
}

/// Points with their places among the rows.
type Placed = Vec<(usize, OperatingPoint)>;

/// The mesh and the setup of a geometry solved before, if any.
type LastSetup = Option<(volar_geom::mesh::Mesh, crate::Prepared)>;

/// [`solve_bound`], bit for bit, one Mach number and reference point after
/// another, each on a whole setup (T3602). `then` has that setup and the
/// points solved on it (their places in `bound` and operating points), before
/// the next one is built: a large airplane's takes gigabytes (T3603).
///
/// Points of a single Mach number and reference point take their setup from
/// `last`'s when that has the same ones, bit for bit a new one, and theirs is
/// returned for the next geometry (T3605).
#[allow(clippy::too_many_arguments)]
fn solve_bound_by_setup(
    file: &volar_io::avl::AvlFile,
    mesh: &volar_geom::mesh::Mesh,
    bound: &[Bound],
    axes: AxisOptions,
    fast: bool,
    mut last: LastSetup,
    then: &mut dyn FnMut(&crate::Prepared, Placed),
) -> (
    Vec<OperatingPoint>,
    Vec<Result<Solution, SolveError>>,
    Option<crate::Prepared>,
) {
    use rayon::prelude::*;
    let points: Vec<OperatingPoint> = bound
        .iter()
        .map(|(v, _)| v.point(&file.header, axes))
        .collect();
    let key = |p: &OperatingPoint| (p.mach.to_bits(), p.xyz_ref.map(f64::to_bits));
    let mut out: Vec<Option<Result<Solution, SolveError>>> = vec![None; points.len()];
    let mut kept = None;
    let mut before_point: Option<crate::Prepared> = None;
    while let Some(first) = out.iter().position(Option::is_none) {
        let p = &points[first];
        let set: Vec<usize> = (first..points.len())
            .filter(|&k| key(&points[k]) == key(p))
            .collect();
        let one = set.len() == points.len();
        let before = last.take().filter(|(_, s)| one && s.serves(p));
        // T3632: another reference point at the Mach number of the last one.
        let near = before_point
            .take()
            .filter(|s| s.mach().to_bits() == p.mach.to_bits());
        let setup = match (before, near) {
            (Some((old, s)), _) => s.into_moved(&old, file, mesh),
            (None, Some(s)) => s.about(file, mesh, p.xyz_ref, p.xyz_ref),
            (None, None) => crate::Prepared::new(file, mesh, p.mach, p.xyz_ref, p.xyz_ref),
        };
        if let Some(s) = setup.as_ref().ok().filter(|_| fast) {
            let _ = s.unit_velocities();
        }
        let results: Vec<_> = (set.par_iter())
            .map(|&k| {
                let (setup, deldes) = (setup.as_ref().map_err(Clone::clone)?, &bound[k].1);
                if fast {
                    setup.solve_fast(file, mesh, &points[k], deldes)
                } else {
                    setup.solve(file, mesh, &points[k], deldes)
                }
            })
            .collect();
        let good = (set.iter().zip(&results)).filter(|(_, r)| r.is_ok());
        let good: Vec<_> = good.map(|(&k, _)| (k, points[k].clone())).collect();
        if let (Ok(s), false) = (&setup, good.is_empty()) {
            then(s, good);
        }
        for (k, r) in set.into_iter().zip(results) {
            out[k] = Some(r);
        }
        if one {
            kept = setup.ok();
        } else {
            before_point = setup.ok();
        }
    }
    let results = out.into_iter().map(|r| r.expect("every state solved"));
    (points, results.collect(), kept)
}

/// A row of the CSV: numbers below 1e-5 in size (T3562) and from 1e16 on
/// (T3579) with an exponent, the error text, its last cell, as it is.
fn csv_row(mut cells: Vec<String>) -> String {
    let error = cells.pop().unwrap_or_default();
    let numbers = cells.into_iter().map(volar_io::text::csv_shortened);
    numbers.map(|c| c + ",").collect::<String>() + &error
}

/// [`sweep_file_csv`]'s text from each row's parameter values, operating
/// point, result (or the row's whole error text) and reference
/// quantities, and its cells after the outputs (sensitivities, then the
/// `extra` columns).
fn csv_text<'a>(
    sweep: &volar_io::sweep::SweepFile,
    extra: &[String],
    columns: &[String],
    pick: &[Pick],
    axes: AxisOptions,
    rows: impl Iterator<
        Item = (
            &'a [f64],
            &'a OperatingPoint,
            Result<&'a Result<Solution, SolveError>, &'a str>,
            References,
            &'a [String],
        ),
    >,
) -> String {
    let with_derivatives = pick.iter().any(|p| matches!(p, Pick::Derivative(_)));
    let mut out = input_columns(sweep);
    out.extend(columns.iter().cloned());
    for path in &sweep.sensitivities {
        out.extend(columns.iter().map(|c| sensitivity_column(c, path)));
        if sweep.sensitivity_control.tol.is_some() {
            out.push(sensitivity_error_column(path));
        }
    }
    out.extend(extra.iter().cloned());
    out.push("error".to_string());
    let mut text = out.join(",");
    text.push('\n');
    for (row_values, p, r, refs, sens) in rows {
        let mut cells: Vec<String> = input_values(sweep, row_values)
            .iter()
            .map(f64::to_string)
            .collect();
        let r = match r {
            Ok(r) => r,
            Err(message) => {
                cells.extend(pick.iter().map(|_| String::new()));
                cells.extend(sens.iter().cloned());
                cells.push(message.to_string());
                text.push_str(&csv_row(cells));
                text.push('\n');
                continue;
            }
        };
        let row = if with_derivatives {
            row_with_derivatives(p, r, refs, axes)
        } else {
            row(p, r)
        };
        match &row.result {
            Ok(v) => {
                let d = row.derivatives.unwrap_or([f64::NAN; 6]);
                let m = r
                    .as_ref()
                    .map_or([f64::NAN; 4], |s| printed_moments(p, s, refs, axes));
                cells.extend(pick.iter().map(|&p| {
                    match p {
                        Pick::Output(k) => v[k],
                        Pick::Derivative(k) => d[k],
                        Pick::Moment(k) => m[k],
                    }
                    .to_string()
                }));
                cells.extend(sens.iter().cloned());
                cells.push(String::new());
            }
            Err(e) => {
                cells.extend(pick.iter().map(|_| String::new()));
                cells.extend(sens.iter().cloned());
                cells.push(e.clone());
            }
        }
        text.push_str(&csv_row(cells));
        text.push('\n');
    }
    text
}

/// The columns of a sweep's table before the outputs: each parameter's
/// ([`parameter_column`]), then (T1602) each `[[derived]]` path's.
#[must_use]
pub fn input_columns(sweep: &volar_io::sweep::SweepFile) -> Vec<String> {
    let parameters = sweep.parameters.iter().map(|p| parameter_column(&p.path));
    let derived = sweep.derived.iter().map(|d| d.path.clone());
    parameters.chain(derived).collect()
}

/// The values of [`input_columns`] at the point `row` of `sweep`: its
/// parameters', then its derived ones
/// ([`volar_io::sweep::SweepFile::derived_values`]; `NaN` for an
/// expression that divides by zero, which no sweep solves).
#[must_use]
pub fn input_values(sweep: &volar_io::sweep::SweepFile, row: &[f64]) -> Vec<f64> {
    let derived = sweep
        .derived_values(row)
        .unwrap_or_else(|_| vec![f64::NAN; sweep.derived.len()]);
    row.iter().copied().chain(derived).collect()
}

/// A sweep file's results read back from [`sweep_file_csv`]'s text (T1256).
#[derive(Debug, Clone, PartialEq)]
pub struct SweepFileTable {
    /// The parameter columns, in order, then the derived values' (T1602);
    /// [`input_columns`] of the sweep file.
    pub parameters: Vec<String>,
    /// The output columns' names ([`OUTPUTS`] and [`DERIVATIVES`]), in order.
    pub outputs: Vec<String>,
    /// One row per point, in the file's order.
    pub rows: Vec<SweepFileRow>,
}

/// One point of a [`SweepFileTable`].
#[derive(Debug, Clone, PartialEq)]
pub struct SweepFileRow {
    /// The row's number in the file, from 1 (the header line is 0), which it
    /// keeps where [`crate::sweep_where::rows_where`] leaves others out.
    pub number: usize,
    /// The parameters' and derived values, as the file wrote them.
    pub values: Vec<f64>,
    /// The outputs in column order, or the failed state's error text.
    pub result: Result<Vec<f64>, String>,
}

/// Why [`read_sweep_file_csv`] refused a text: the line (from 1) and what
/// is wrong with it.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepCsvError {
    /// The line, from 1.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl std::fmt::Display for SweepCsvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for SweepCsvError {}

/// [`sweep_file_csv`]'s text read back (T1256): the parameter columns,
/// the output columns and each row's numbers (bit for bit, as Rust's
/// shortest round-trip form writes them) or its error text. The output
/// columns are the longest run of [`OUTPUTS`], [`DERIVATIVES`],
/// [`PRINTED_MOMENTS`], [`PAST_MCR`], [`MESH_ERRORS`], [`STALL_COLUMNS`],
/// `downwash(...)`, `Cma(...)` and later column names
/// before `error` that leaves at least one parameter column. An error
/// text keeps any commas it holds (it is the row's last field). A
/// sensitivity's empty cell in a solved row (T2606: a side of its path
/// could not be built or solved) is NaN.
///
/// # Errors
/// [`SweepCsvError`]: a header that does not end in `error` or has no
/// parameter or output column (line 1); a row with too few fields, a
/// solved row with too many, a number that does not read, or a failed row
/// with output values.
pub fn read_sweep_file_csv(text: &str) -> Result<SweepFileTable, SweepCsvError> {
    let mut lines = text.lines();
    let header = lines.next().ok_or_else(|| SweepCsvError {
        line: 1,
        message: "no header line".to_string(),
    })?;
    let head: Vec<&str> = header.split(',').collect();
    let refuse = |message: &str| SweepCsvError {
        line: 1,
        message: message.to_string(),
    };
    if head.last() != Some(&"error") {
        return Err(refuse("the header's last column is not 'error'"));
    }
    let names = &head[..head.len() - 1];
    let output =
        |c: &str| OUTPUTS.contains(&c) || DERIVATIVES.contains(&c) || PRINTED_MOMENTS.contains(&c);
    // T804: `d(CL)/d(PATH)` sensitivity columns count as outputs, and
    // T1553's `iterations` and `trim(VARIABLE)` columns (T2602: and
    // theirs), and T1559's `error(PATH)`.
    let named = |c: &str, prefix: &str| {
        c.strip_prefix(prefix)
            .is_some_and(|v| v.len() > 1 && v.ends_with(')'))
    };
    let trim = |c: &str| named(c, "trim(");
    let sensitivity = |c: &str| {
        named(c, "error(")
            || c.strip_prefix("d(")
                .and_then(|r| r.split_once(")/d("))
                .is_some_and(|(o, p)| (output(o) || trim(o)) && p.ends_with(')') && p.len() > 1)
    };
    let known = |c: &&&str| {
        output(c)
            || STALL_COLUMNS.contains(*c)
            || **c == ITERATIONS_COLUMN
            || **c == PAST_MCR
            || **c == WAVE_DRAG_COLUMN
            || **c == crate::polar::CLAMPED_COLUMN
            || MESH_ERRORS.contains(*c)
            || part_column(c).is_some()
            || whole_column(c).is_some()
            || MODE_COLUMNS.contains(*c)
            || trim(c)
            || sensitivity(c)
    };
    let n_out = names
        .iter()
        .rev()
        .take_while(known)
        .count()
        .min(names.len().saturating_sub(1));
    if n_out == 0 {
        return Err(refuse("no output column before 'error'"));
    }
    let n_par = names.len() - n_out;
    if n_par == 0 {
        return Err(refuse("no parameter column"));
    }
    let mut table = SweepFileTable {
        parameters: names[..n_par].iter().map(|s| (*s).to_string()).collect(),
        outputs: names[n_par..].iter().map(|s| (*s).to_string()).collect(),
        rows: Vec::new(),
    };
    let fixed = n_par + n_out;
    for (k, line) in lines.enumerate() {
        let at = k + 2;
        let bad = |message: String| SweepCsvError { line: at, message };
        let f: Vec<&str> = line.splitn(fixed + 1, ',').collect();
        if f.len() != fixed + 1 {
            return Err(bad(format!("{} fields, expected {}", f.len(), fixed + 1)));
        }
        let num = |s: &str| {
            s.parse::<f64>()
                .map_err(|_| bad(format!("not a number: '{s}'")))
        };
        let values = f[..n_par]
            .iter()
            .map(|s| num(s))
            .collect::<Result<Vec<_>, _>>()?;
        let error = f[fixed];
        let result = if error.is_empty() {
            // T2606: a sensitivity's empty cell (a side that can't be
            // built or solved) in a solved row is no number.
            Ok(f[n_par..fixed]
                .iter()
                .zip(&names[n_par..])
                .map(|(s, name)| {
                    if s.is_empty() && sensitivity(name) {
                        Ok(f64::NAN)
                    } else {
                        num(s)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?)
        } else {
            if f[n_par..fixed].iter().any(|s| !s.is_empty()) {
                return Err(bad("a failed row with output values".to_string()));
            }
            Err(error.to_string())
        };
        table.rows.push(SweepFileRow {
            number: k + 1,
            values,
            result,
        });
    }
    Ok(table)
}

/// One output column's range in a [`SweepSummary`]: the least and the
/// greatest value with their rows (from 1, in the file's order; the first
/// such row on a tie), `None` when no solved row has a number there.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ColumnRange {
    /// The output column's name.
    pub name: String,
    /// The least value and its row.
    pub least: Option<(f64, usize)>,
    /// The greatest value and its row.
    pub greatest: Option<(f64, usize)>,
    /// T1898: how many solved rows hold `NaN` here (a mode column whose
    /// mode the point does not have); left out of the JSON when 0.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_zero"))]
    pub missing: usize,
    /// T1915: for a level column (`LEVEL_COLUMNS`), how many solved rows are
    /// at level 1, 2 and 3 and worse (the values 1 to 4); `None` for any
    /// other column, and left out of the JSON then.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub level_counts: Option<[usize; 4]>,
}

/// Whether `n` is 0 (serde's `skip_serializing_if` for
/// [`ColumnRange::missing`]).
#[cfg(feature = "serde")]
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// What [`best_rows`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BestRows {
    /// The parameter column's name, when one was asked for.
    pub per: Option<String>,
    /// The rows, from 0.
    pub rows: Vec<usize>,
}

/// [`volar_io::sweep::column_hint`] of `name` among a table's columns.
fn column_hint(name: &str, columns: &[String]) -> String {
    let names: Vec<&str> = columns.iter().map(String::as_str).collect();
    volar_io::sweep::column_hint(name, &names)
}

/// The output column `column` and the parameter column `per` names, for
/// [`best_rows`] and [`first_rows`].
fn picked_columns(
    table: &SweepFileTable,
    column: &str,
    per: Option<&str>,
) -> Result<(usize, Option<usize>), String> {
    let find = |names: &[String], name: &str, kind: &str| {
        names.iter().position(|n| n == name).ok_or_else(|| {
            let known = if names.is_empty() {
                "none".to_string()
            } else {
                names.join(", ")
            };
            let hint = column_hint(name, names);
            format!("`{name}` is not {kind} ({known}){hint}")
        })
    };
    let k = find(&table.outputs, column, "an output column")?;
    let per = per
        .map(|p| {
            let target = volar_io::sweep::parameter_column(p);
            match table.parameters.iter().position(|n| *n == target) {
                Some(at) if !table.parameters.iter().any(|n| n == p) => Ok(at),
                _ => find(&table.parameters, p, "a parameter column"),
            }
        })
        .transpose()?;
    Ok((k, per))
}

/// The rows of `table` with the least value of the output
/// `column`, or with `greatest` the greatest (T2601): one row of the whole
/// table, or with `per` one for each value of that parameter, in the order
/// the values first appear. `per` is the column's name, or for a target a
/// trim is driven to, `target(CL)`, also the sweep file's path `CL`. The
/// first row wins a tie. Failed rows and
/// values that are NaN take no part, so a parameter value with nothing else
/// has no row.
///
/// # Errors
/// The message when `column` is no output or `per` no parameter.
pub fn best_rows(
    table: &SweepFileTable,
    column: &str,
    greatest: bool,
    per: Option<&str>,
) -> Result<BestRows, String> {
    let (k, per) = picked_columns(table, column, per)?;
    // Per parameter value, its best row so far and the value there.
    let mut best: Vec<(f64, Option<(usize, f64)>)> = Vec::new();
    for (at, row) in table.rows.iter().enumerate() {
        let group = per.map_or(0.0, |p| row.values[p]);
        let slot = match best.iter().position(|(g, _)| *g == group) {
            Some(i) => i,
            None => {
                best.push((group, None));
                best.len() - 1
            }
        };
        let Ok(values) = &row.result else { continue };
        let v = values[k];
        let better = |old: f64| if greatest { v > old } else { v < old };
        if !v.is_nan() && best[slot].1.is_none_or(|(_, old)| better(old)) {
            best[slot].1 = Some((at, v));
        }
    }
    Ok(BestRows {
        per: per.map(|p| table.parameters[p].clone()),
        rows: best.into_iter().filter_map(|(_, b)| Some(b?.0)).collect(),
    })
}

/// What [`first_rows`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct FirstRows {
    /// The parameter column's name, when one was asked for.
    pub per: Option<String>,
    /// The rows, from 0.
    pub rows: Vec<usize>,
    /// The parameter's values (one entry without a parameter) whose rows
    /// never reach the value.
    pub unreached: Vec<Unreached>,
}

/// Rows that never reach the value [`first_rows`] looks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unreached {
    /// The parameter's value there, when one was asked for.
    pub at: Option<f64>,
    /// The column's least and greatest value there; `None` when no solved
    /// row has one.
    pub range: Option<(f64, f64)>,
}

/// The first row of `table` where the output `column` reaches `value`
/// (T2689): the first one that equals it or lies on the other side of it
/// than the first solved row, so a count that falls to 0 and a lift
/// coefficient that rises past 0.5 are both found. One row of the whole
/// table, or with `per` (named as for [`best_rows`]) one for each value of
/// that parameter, in the order the values first appear. Rows are taken in
/// file order; failed rows and values that are NaN take no part.
///
/// # Errors
/// The message when `column` is no output or `per` no parameter.
pub fn first_rows(
    table: &SweepFileTable,
    column: &str,
    value: f64,
    per: Option<&str>,
) -> Result<FirstRows, String> {
    /// One parameter value's rows so far.
    struct Group {
        at: f64,
        /// Whether the first solved row lies above `value`.
        above: Option<bool>,
        found: Option<usize>,
        range: Option<(f64, f64)>,
    }
    let (k, per) = picked_columns(table, column, per)?;
    let mut groups: Vec<Group> = Vec::new();
    for (at, row) in table.rows.iter().enumerate() {
        let key = per.map_or(0.0, |p| row.values[p]);
        let slot = groups.iter().position(|g| g.at == key).unwrap_or_else(|| {
            groups.push(Group {
                at: key,
                above: None,
                found: None,
                range: None,
            });
            groups.len() - 1
        });
        let group = &mut groups[slot];
        let Ok(values) = &row.result else { continue };
        let v = values[k];
        if v.is_nan() || group.found.is_some() {
            continue;
        }
        let above = *group.above.get_or_insert(v > value);
        if v == value || (v > value) != above {
            group.found = Some(at);
        }
        let (least, greatest) = group.range.unwrap_or((v, v));
        group.range = Some((least.min(v), greatest.max(v)));
    }
    if groups.is_empty() && per.is_none() {
        groups.push(Group {
            at: 0.0,
            above: None,
            found: None,
            range: None,
        });
    }
    Ok(FirstRows {
        per: per.map(|p| table.parameters[p].clone()),
        rows: groups.iter().filter_map(|g| g.found).collect(),
        unreached: groups
            .iter()
            .filter(|g| g.found.is_none())
            .map(|g| Unreached {
                at: per.map(|_| g.at),
                range: g.range,
            })
            .collect(),
    })
}

/// What [`between_rows`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct BetweenRows {
    /// The name of the one parameter column that varies.
    pub parameter: String,
    /// One for each of [`FirstRows::rows`], in their order.
    pub points: Vec<Between>,
}

/// Where a straight line between two rows meets a value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Between {
    /// The parameter's value there; `NaN` when the output is infinite in
    /// one of the two rows.
    pub at: f64,
    /// The row (from 0) the line starts from: the last one with a value
    /// before the row found. `None` when the row found has the value itself.
    pub before: Option<usize>,
}

/// The one parameter column (its index) that varies between rows with the same
/// value of the parameter `per`, for [`between_rows`] and [`best_between`].
fn varying_parameter(table: &SweepFileTable, per: Option<usize>) -> Result<usize, String> {
    let same = |a: &SweepFileRow, b: &SweepFileRow| per.is_none_or(|p| a.values[p] == b.values[p]);
    // Each group's first row, against which the others are compared.
    let mut firsts: Vec<&SweepFileRow> = Vec::new();
    let mut varies = vec![false; table.parameters.len()];
    for row in &table.rows {
        match firsts.iter().find(|f| same(f, row)) {
            Some(f) => {
                for (v, (a, b)) in varies.iter_mut().zip(f.values.iter().zip(&row.values)) {
                    *v |= a != b;
                }
            }
            None => firsts.push(row),
        }
    }
    let varying: Vec<usize> = (0..varies.len()).filter(|&i| varies[i]).collect();
    let [x] = varying[..] else {
        let names: Vec<&str> = varying
            .iter()
            .map(|&i| table.parameters[i].as_str())
            .collect();
        return Err(if names.is_empty() {
            "no parameter varies, so there is nothing between two rows".to_string()
        } else {
            format!(
                "{} vary together: a value between two rows needs one varying parameter{}",
                names.join(", "),
                if per.is_none() {
                    " (--per takes one)"
                } else {
                    ""
                }
            )
        });
    };
    Ok(x)
}

/// For each row of `found` ([`first_rows`]' answer for `table`, `column`
/// and `value`), the value of the varying parameter where a straight line
/// from the row before it meets `value` (T2692), so that a coarse sweep
/// gives a finer answer. The row before is the last solved one of the same
/// `per` value whose output is not NaN.
///
/// The least stall margin (`stall_margin`) drops where the first strip stalls,
/// so a line across that place meets a `value` of 0 or more too early (T3676).
/// There the line through the last two rows before the stall is carried on to
/// the value, held between the two rows; without a second such row, the line
/// across. A `value` below 0 is met on the line from the stall, where the
/// first one is 0, to the row past it (T3683).
///
/// # Errors
/// The message when `column` is no output, or not exactly one parameter
/// column besides `per` varies between rows with the same `per` value.
///
/// # Panics
/// If `found` is not [`first_rows`]' answer for these arguments.
pub fn between_rows(
    table: &SweepFileTable,
    column: &str,
    value: f64,
    found: &FirstRows,
) -> Result<BetweenRows, String> {
    let (k, per) = picked_columns(table, column, found.per.as_deref())?;
    let same = |a: &SweepFileRow, b: &SweepFileRow| per.is_none_or(|p| a.values[p] == b.values[p]);
    let x = varying_parameter(table, per)?;
    let output = |row: &SweepFileRow| row.result.as_ref().map_or(f64::NAN, |v| v[k]);
    let points = found.rows.iter().map(|&at| {
        let row = &table.rows[at];
        let (x1, v1) = (row.values[x], output(row));
        if v1 == value {
            return Between {
                at: x1,
                before: None,
            };
        }
        let before = (0..at)
            .rev()
            .find(|&b| same(&table.rows[b], row) && !output(&table.rows[b]).is_nan())
            .expect("a row on the value's other side before the one found");
        let place = |b: usize| (table.rows[b].values[x], output(&table.rows[b]));
        let (x0, v0) = place(before);
        // The two rows the line goes through: across, or on the stall's near side.
        let (mut from, mut to) = ((x0, v0), (x1, v1));
        if column == "stall_margin" && v0.min(v1) < 0.0 && v0.max(v1) >= 0.0 {
            let usable = |&b: &usize| same(&table.rows[b], row) && !output(&table.rows[b]).is_nan();
            let beyond = if v0 > v1 {
                (0..before).rev().find(usable)
            } else {
                (at + 1..table.rows.len()).find(usable)
            };
            let (near, past) = if v0 > v1 { (from, to) } else { (to, from) };
            if let Some(far) = beyond.map(place)
                && far.1 > near.1
                && far.1.is_finite()
            {
                // Where the margin drops: at 0, or at the row past it if that comes first.
                let stall = near.0 + near.1 / (far.1 - near.1) * (near.0 - far.0);
                let corner = if (stall - near.0).abs() <= (past.0 - near.0).abs() {
                    (stall, 0.0)
                } else {
                    let left = 1.0 - (past.0 - near.0) / (stall - near.0);
                    (past.0, near.1 * left)
                };
                (from, to) = if value >= corner.1 {
                    (far, near)
                } else {
                    (corner, past)
                };
            }
        }
        let t = (value - from.1) / (to.1 - from.1);
        let line = from.0 + t * (to.0 - from.0);
        Between {
            // Rounding must not leave the two rows; an infinite output is no line.
            at: if v0.is_finite() && v1.is_finite() {
                line.clamp(x0.min(x1), x0.max(x1))
            } else {
                f64::NAN
            },
            before: Some(before),
        }
    });
    Ok(BetweenRows {
        points: points.collect(),
        parameter: table.parameters[x].clone(),
    })
}

/// What [`best_between`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct BestBetween {
    /// The name of the one parameter column that varies.
    pub parameter: String,
    /// One for each of [`BestRows::rows`], in their order.
    pub points: Vec<Vertex>,
}

/// The top of the parabola through a best row and the two beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    /// The parameter's value there, and the output's: the row's own where
    /// there is no parabola.
    pub at: f64,
    /// The output's value there.
    pub value: f64,
    /// The rows (from 0) with the next lower and the next higher value of the
    /// parameter, or why the row stands alone.
    pub beside: Result<(usize, usize), Alone>,
}

/// Why a best row has no parabola through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alone {
    /// No row has a lower (or none a higher) value of the parameter.
    End,
    /// A row beside it has no finite value of the output, or it has none itself.
    NoValue,
    /// Both rows beside it have its value.
    Flat,
}

/// For each row of `found` ([`best_rows`]' answer for `table` and `column`),
/// the least or greatest point of the parabola through it and the two rows
/// beside it in the order of the varying parameter (T3283), so that a coarse
/// sweep gives a finer answer. The point lies no further from the row than
/// half way to either neighbour. The rows beside it are those of the same
/// `per` value, wherever they stand in the file.
///
/// # Errors
/// The message when `column` is no output, or not exactly one parameter
/// column besides `per` varies between rows with the same `per` value.
///
/// # Panics
/// If `found` is not [`best_rows`]' answer for these arguments.
pub fn best_between(
    table: &SweepFileTable,
    column: &str,
    found: &BestRows,
) -> Result<BestBetween, String> {
    let (k, per) = picked_columns(table, column, found.per.as_deref())?;
    let x = varying_parameter(table, per)?;
    let output = |row: usize| (table.rows[row].result.as_ref()).map_or(f64::NAN, |v| v[k]);
    let points = found.rows.iter().map(|&best| {
        let own = &table.rows[best].values;
        let (at, value) = (own[x], output(best));
        let of = |r: usize| table.rows[r].values[x];
        let group = (0..table.rows.len())
            .filter(|&r| per.is_none_or(|p| table.rows[r].values[p] == own[p]));
        let lower =
            (group.clone().filter(|&r| of(r) < at)).max_by(|&a, &b| of(a).total_cmp(&of(b)));
        let higher = (group.filter(|&r| of(r) > at)).min_by(|&a, &b| of(a).total_cmp(&of(b)));
        let alone = |why| Vertex {
            at,
            value,
            beside: Err(why),
        };
        let (Some(lower), Some(higher)) = (lower, higher) else {
            return alone(Alone::End);
        };
        // The parabola's rises over the row's own value, p at a < 0 and q at
        // b > 0, are of one sign or 0, so it turns between a / 2 and b / 2.
        let (a, b) = (of(lower) - at, of(higher) - at);
        let (p, q) = (output(lower) - value, output(higher) - value);
        if !p.is_finite() || !q.is_finite() {
            return alone(Alone::NoValue);
        }
        if p == 0.0 && q == 0.0 {
            return alone(Alone::Flat);
        }
        // With the greater rise as 1 and the wider step as 1 nothing overflows.
        let (rise, step) = (p.abs().max(q.abs()), b.max(-a));
        let (p, q, u, v) = (p / rise, q / rise, a / step, b / step);
        let turn = 0.5 * (v * v * p - u * u * q) / (v * p - u * q);
        let turn = turn.clamp(0.5 * u, 0.5 * v);
        let slope = (u * u * q - v * v * p) / (u * v * (u - v));
        Vertex {
            at: at + step * turn,
            value: value + rise * 0.5 * slope * turn,
            beside: Ok((lower, higher)),
        }
    });
    Ok(BestBetween {
        points: points.collect(),
        parameter: table.parameters[x].clone(),
    })
}

/// What [`sweep_summary`] gives.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SweepSummary {
    /// Rows whose state was solved.
    pub solved: usize,
    /// Rows whose state failed.
    pub failed: usize,
    /// T1775: the failed rows, from 1, in file order (`failed` of them).
    pub failed_rows: Vec<usize>,
    /// Each output column's range over the solved rows, in column order.
    pub columns: Vec<ColumnRange>,
}

/// A summary of [`sweep_file_csv`]'s text (T1254): how many states were
/// solved and how many failed (and, T1775, which rows failed), and each
/// output column's least and greatest value with its row. NaN values (a derivative AVL leaves
/// undefined) take no part in the ranges.
///
/// # Errors
/// As [`read_sweep_file_csv`].
pub fn sweep_summary(text: &str) -> Result<SweepSummary, SweepCsvError> {
    Ok(table_summary(&read_sweep_file_csv(text)?))
}

/// [`sweep_summary`] of the rows that `t` holds, by their numbers in the file.
#[must_use]
pub fn table_summary(t: &SweepFileTable) -> SweepSummary {
    let mut columns: Vec<ColumnRange> = t
        .outputs
        .iter()
        .map(|name| ColumnRange {
            name: name.clone(),
            least: None,
            greatest: None,
            missing: 0,
            level_counts: LEVEL_COLUMNS.contains(&name.as_str()).then_some([0; 4]),
        })
        .collect();
    let mut solved = 0;
    let mut failed_rows = Vec::new();
    for r in &t.rows {
        let Ok(values) = &r.result else {
            failed_rows.push(r.number);
            continue;
        };
        solved += 1;
        for (c, &v) in columns.iter_mut().zip(values) {
            if v.is_nan() {
                c.missing += 1;
                continue;
            }
            if c.least.is_none_or(|(m, _)| v < m) {
                c.least = Some((v, r.number));
            }
            if c.greatest.is_none_or(|(m, _)| v > m) {
                c.greatest = Some((v, r.number));
            }
            // T1915: a level column's rows at each level.
            if let Some(counts) = &mut c.level_counts
                && let Some(slot) = [1.0, 2.0, 3.0, 4.0].iter().position(|&l| l == v)
            {
                counts[slot] += 1;
            }
        }
    }
    SweepSummary {
        solved,
        failed: t.rows.len() - solved,
        failed_rows,
        columns,
    }
}

/// Why [`run_sweep_file`] stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum RunSweepError {
    /// A file could not be read: what it is (`sweep`, `model`, `mass`,
    /// `run`, `polars`), its
    /// path as resolved from the sweep file's folder, and the system's
    /// message.
    Read {
        /// `sweep`, `model`, `mass`, `run` or `polars`.
        what: &'static str,
        /// T1737: the line of the sweep file's key that names the file,
        /// from 1 (0: the sweep file itself, or a file found beside the
        /// model).
        line: usize,
        /// The resolved path.
        path: std::path::PathBuf,
        /// The system's message.
        message: String,
    },
    /// The sweep file itself ([`volar_io::sweep::parse_sweep`]).
    Parse(volar_io::sweep::SweepError),
    /// The model or its run file ([`volar_io::case::load_with`]).
    Load(volar_io::case::LoadError),
    /// The model's geometry ([`volar_geom::mesh::Mesh::from_avl`]): the
    /// `.avl` path and the message.
    Mesh {
        /// The resolved `.avl` path.
        path: std::path::PathBuf,
        /// The geometry error.
        message: String,
    },
    /// The base run case (from 1) can't be read
    /// ([`crate::exec::case_values`]; one that needs trim is trimmed,
    /// T1553): its text.
    Base {
        /// The run case, from 1.
        case: usize,
        /// What is wrong.
        message: String,
    },
    /// The sweep's parameters or columns ([`sweep_file_csv`]).
    Sweep(SweepFileError),
    /// The sweep has more points than its `max_points`
    /// ([`volar_io::sweep::SweepFile::point_count`]; `None` past
    /// `usize::MAX`), refused before the model is loaded.
    TooLarge {
        /// The sweep's point count.
        count: Option<usize>,
        /// Its `max_points`.
        max: usize,
        /// The line of `max_points`, from 1.
        line: usize,
    },
    /// A sensitivity path or tolerance is refused
    /// ([`base_sensitivities`]): the message.
    Sensitivity(String),
    /// The `csv` file could not be written ([`run_sweep_file_to`]): its
    /// resolved path and the system's message.
    Write {
        /// The resolved path.
        path: std::path::PathBuf,
        /// The system's message.
        message: String,
    },
}

impl std::fmt::Display for RunSweepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read {
                what,
                line: 0,
                path,
                message,
            } => write!(f, "{what} file {}: {message}", path.display()),
            Self::Read {
                what,
                line,
                path,
                message,
            } => write!(f, "line {line}: {what} file {}: {message}", path.display()),
            Self::Parse(e) => e.fmt(f),
            Self::Load(e) => e.fmt(f),
            Self::Mesh { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Base { case, message } => write!(f, "run case {case}: {message}"),
            Self::Sweep(e) => e.fmt(f),
            Self::TooLarge { count, max, line } => match count {
                Some(n) => write!(
                    f,
                    "line {line}: the sweep has {n} points, more than max_points = {max}"
                ),
                None => write!(
                    f,
                    "line {line}: the sweep has more than {} points, more than max_points = {max}",
                    usize::MAX
                ),
            },
            Self::Sensitivity(message) => f.write_str(message),
            Self::Write { path, message } => {
                write!(f, "csv file {}: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for RunSweepError {}

/// The text of a base-case refusal: a run case that does not exist, or
/// another [`crate::exec::DirectError`].
fn base_message(e: &crate::exec::DirectError) -> String {
    match *e {
        crate::exec::DirectError::NoSuchCase { nrun, .. } => {
            format!("does not exist ({nrun} read)")
        }
        ref other => other.to_string(),
    }
}

/// Run a sweep file from its path: read it ([`volar_io::sweep::parse_sweep`]),
/// load its `model` with its `mass` and `run` files (each relative to the
/// sweep file's folder; the `.avl` file's companions when not given,
/// [`volar_io::case::companion_path`]), take run case `case` (or 1) as the
/// base ([`crate::exec::case_values`], design changes zero) and return
/// [`sweep_file_csv_models_with`]'s text (model paths sweep the
/// geometry); a base case that needs trim (`alpha -> CL`) gives
/// [`sweep_file_csv_trimmed`]'s instead (T1553). A `mass` or `run` file the sweep names must
/// exist; companions may be missing, as at AVL's start-up. A sweep with
/// more points than its `max_points` is refused before anything is
/// loaded. `fast` picks the solve path as [`sweep_file_csv`] takes it (in a
/// sweep that trims, the sensitivities' alone);
/// `None` leaves it to the file's `fast` key (default `false`). The `csv`
/// key is ignored here: [`run_sweep_file_to`] writes that file.
///
/// # Errors
/// [`RunSweepError`]: a file that can't be read (named with its resolved
/// path), the sweep file's own errors, a model or geometry error, a base
/// case that does not exist, and [`sweep_file_csv`]'s errors.
pub fn run_sweep_file(
    path: &std::path::Path,
    axes: AxisOptions,
    fast: Option<bool>,
) -> Result<String, RunSweepError> {
    run_sweep_file_with(path, axes, fast, &mut |_, _| {})
}

/// [`run_sweep_file`] calling `progress(done, total)` as
/// [`sweep_file_csv_with`] does, so a command line can show progress.
///
/// # Errors
/// As [`run_sweep_file`].
pub fn run_sweep_file_with(
    path: &std::path::Path,
    axes: AxisOptions,
    fast: Option<bool>,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<String, RunSweepError> {
    run_parsed(path, axes, fast, None, progress).map(|(_, text)| text)
}

/// [`run_sweep_file_with`] over the given points instead of the sweep
/// file's own (T1787): each point holds one value per parameter, in the
/// file's parameter order; the sweep runs them in order as a zip sweep
/// over lists, with everything else from the file (to rerun the points of
/// a CSV that failed). The checks of [`checked_sweep_file`] still apply to
/// the file's own points.
///
/// # Errors
/// As [`run_sweep_file`].
pub fn run_sweep_file_points(
    path: &std::path::Path,
    axes: AxisOptions,
    fast: Option<bool>,
    points: &[Vec<f64>],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<String, RunSweepError> {
    run_parsed(path, axes, fast, Some(points), progress).map(|(_, text)| text)
}

/// [`run_sweep_file_with`], or with `points` [`run_sweep_file_points`], and what is
/// to be said of the rows whose stall columns are `NaN` (T4022).
///
/// # Errors
/// As [`run_sweep_file`].
pub fn run_sweep_file_noted(
    path: &std::path::Path,
    axes: AxisOptions,
    fast: Option<bool>,
    points: Option<&[Vec<f64>]>,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(String, Option<StallGaps>), RunSweepError> {
    let unstalled = Unstalled::default();
    let (sweep, text) = run_edited(path, axes, fast, points, None, (progress, &unstalled))?;
    Ok((text, StallGaps::new(&sweep, unstalled)))
}

/// Why [`rerun_failed_csv`] stopped (T1787, T1789).
#[derive(Debug, Clone, PartialEq)]
pub enum RerunError {
    /// The CSV is not a sweep CSV ([`read_sweep_file_csv`]).
    Csv(SweepCsvError),
    /// The CSV is not one this sweep file writes: what differs.
    Mismatch(String),
    /// The sweep file or the new solve ([`run_sweep_file_points`]).
    Sweep(RunSweepError),
}

impl std::fmt::Display for RerunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Csv(e) => write!(f, "{e}"),
            Self::Mismatch(m) => f.write_str(m),
            Self::Sweep(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for RerunError {}

/// The text of a CSV the sweep file at `path` wrote (`csv`) with its failed
/// rows' lines replaced by a new solve of those points
/// ([`run_sweep_file_points`]), every other line as in the text (line
/// ends kept): what `volar sweep FILE --rerun-failed CSV` writes (T1787;
/// here since T1789 for the Python API). The CSV must be one the file
/// writes: its parameter columns are [`parameter_column`]'s, its rows
/// its points in order (bit for bit), and the new rows' header equals its
/// header. A CSV without failed rows comes back as it is.
///
/// # Errors
/// [`RerunError`].
pub fn rerun_failed_csv(
    path: &std::path::Path,
    csv: &str,
    axes: AxisOptions,
    fast: Option<bool>,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<String, RerunError> {
    let (failed, points, _) = failed_rows_of(path, csv)?;
    if failed.is_empty() {
        return Ok(csv.to_string());
    }
    let chosen: Vec<Vec<f64>> = failed.iter().map(|&k| points[k].clone()).collect();
    let new =
        run_sweep_file_points(path, axes, fast, &chosen, progress).map_err(RerunError::Sweep)?;
    let mut lines: Vec<String> = csv.split_inclusive('\n').map(str::to_string).collect();
    let mut fresh = new.split_inclusive('\n');
    let (old_head, new_head) = (lines[0].trim_end(), fresh.next().unwrap_or("").trim_end());
    if old_head != new_head {
        return Err(RerunError::Mismatch(
            "its header is not the one the sweep file writes now".to_string(),
        ));
    }
    for (&k, line) in failed.iter().zip(fresh) {
        // Keep the file's own line end.
        let end = if lines[k + 1].ends_with("\r\n") {
            "\r\n"
        } else if lines[k + 1].ends_with('\n') {
            "\n"
        } else {
            ""
        };
        lines[k + 1] = format!("{}{end}", line.trim_end_matches(['\r', '\n']));
    }
    Ok(lines.concat())
}

/// T1802: the failed points of `csv` (the text of a CSV the sweep file at
/// `path` wrote) as `[[parameter]]` tables, one value list per parameter
/// (the points in row order, for `sampling = "zip"`), blank-line separated
/// with a final line end: what the editor's "Copy as parameters" copies
/// (values in Rust's shortest round-trip form, the path quoted as Rust's
/// `{:?}` writes it, which TOML reads alike for a sweep's paths); `""`
/// when no row failed.
///
/// # Errors
/// As [`rerun_failed_csv`] before it solves: the CSV does not read, or is
/// not this sweep's, or the sweep file is refused.
pub fn failed_parameters(path: &std::path::Path, csv: &str) -> Result<String, RerunError> {
    let (failed, points, paths) = failed_rows_of(path, csv)?;
    if failed.is_empty() {
        return Ok(String::new());
    }
    let blocks: Vec<String> = paths
        .iter()
        .enumerate()
        .map(|(j, p)| {
            let values: Vec<String> = failed
                .iter()
                .map(|&k| format!("{}", points[k][j]))
                .collect();
            let quoted = format!("{p:?}");
            format!(
                "[[parameter]]\npath = {quoted}\nvalues = [{}]",
                values.join(", ")
            )
        })
        .collect();
    Ok(blocks.join("\n\n") + "\n")
}

/// The failed rows (from 0) of a CSV, the sweep file's points and its
/// parameter paths.
type FailedRows = (Vec<usize>, Vec<Vec<f64>>, Vec<String>);

/// The failed rows (from 0) of `csv`, the sweep file's points and its
/// parameter paths, after [`rerun_failed_csv`]'s checks.
fn failed_rows_of(path: &std::path::Path, csv: &str) -> Result<FailedRows, RerunError> {
    let (table, points, sweep) = rows_of(path, csv)?;
    let failed: Vec<usize> = (0..points.len())
        .filter(|&k| table.rows[k].result.is_err())
        .collect();
    let paths = sweep.parameters.iter().map(|p| p.path.clone()).collect();
    Ok((failed, points, paths))
}

/// A sweep's table, its file's points and the file.
type SweepRows = (SweepFileTable, Vec<Vec<f64>>, volar_io::sweep::SweepFile);

/// `csv` and the sweep file's points, which are its rows in order: refused
/// otherwise ([`rerun_failed_csv`]'s checks).
fn rows_of(path: &std::path::Path, csv: &str) -> Result<SweepRows, RerunError> {
    let table = read_sweep_file_csv(csv).map_err(RerunError::Csv)?;
    let (sweep, ..) = checked_sweep_file(path).map_err(RerunError::Sweep)?;
    let paths = input_columns(&sweep);
    if table.parameters != paths {
        return Err(RerunError::Mismatch(format!(
            "its parameter columns ({}) are not the sweep file's ({})",
            table.parameters.join(", "),
            paths.join(", ")
        )));
    }
    let points = sweep.points();
    if table.rows.len() != points.len() {
        return Err(RerunError::Mismatch(format!(
            "{} rows, but the sweep file has {} points",
            table.rows.len(),
            points.len()
        )));
    }
    let same = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits());
    if let Some(k) =
        (0..points.len()).find(|&k| !same(&table.rows[k].values, &input_values(&sweep, &points[k])))
    {
        return Err(RerunError::Mismatch(format!(
            "row {} is not the sweep file's point {}",
            k + 1,
            k + 1
        )));
    }
    Ok((table, points, sweep))
}

/// What [`run_sweep_file_to`] produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SweepOutput {
    /// The CSV text was written to this file (the sweep file's `csv`,
    /// resolved from its folder).
    Written(std::path::PathBuf),
    /// The sweep file names no `csv`: the text.
    Text(String),
}

/// [`run_sweep_file`], then the text written to the sweep file's `csv`
/// path (relative to the sweep file's folder; an existing file is
/// replaced) or, when it names none, returned. Nothing is written when
/// the sweep fails.
///
/// # Errors
/// [`run_sweep_file`]'s, and [`RunSweepError::Write`] when the file can't
/// be written (a missing folder is not created).
pub fn run_sweep_file_to(
    path: &std::path::Path,
    axes: AxisOptions,
    fast: Option<bool>,
) -> Result<SweepOutput, RunSweepError> {
    let (sweep, text) = run_parsed(path, axes, fast, None, &mut |_, _| {})?;
    match &sweep.csv {
        None => Ok(SweepOutput::Text(text)),
        Some(name) => {
            let dir = path.parent().unwrap_or(std::path::Path::new(""));
            let out = dir.join(name);
            std::fs::write(&out, text).map_err(|e| RunSweepError::Write {
                path: out.clone(),
                message: e.to_string(),
            })?;
            Ok(SweepOutput::Written(out))
        }
    }
}

/// The models of a sweep file's points ([`sweep_models`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SweepModels {
    /// One edited `.avl` model per geometry, in the order the points first
    /// use them: a single one, the sweep's own, when nothing of the model
    /// is swept.
    pub files: Vec<volar_io::avl::AvlFile>,
    /// Whether anything of the model is swept or derived.
    pub swept: bool,
    /// Whether the sweep's `.avl` file is Latin-1 text.
    pub latin1: bool,
    /// Every point's model (an index of `files`).
    pub model_of: Vec<usize>,
    /// The parameter and derived columns ([`input_columns`]).
    pub columns: Vec<String>,
    /// Their values at every point ([`input_values`]).
    pub rows: Vec<Vec<f64>>,
    /// The sweep's `.avl` file, whose folder `AFILE` and `BFILE` names are
    /// relative to.
    pub model: std::path::PathBuf,
    /// The mass file (which may not exist).
    pub mass: std::path::PathBuf,
    /// The run file (which may not exist).
    pub run: std::path::PathBuf,
}

/// The models a sweep file's points use (T1552), without solving: the
/// sweep's `.avl` model with each geometry's swept and derived values, as
/// [`run_sweep_file`] solves them.
///
/// # Errors
/// As [`run_sweep_file`], for what can be checked without a mesh.
pub fn sweep_models(path: &std::path::Path) -> Result<SweepModels, RunSweepError> {
    let (sweep, model_path, mass, run) = checked_sweep_file(path)?;
    let (case, latin1) = load_model(&model_path, &mass, &run)?;
    let file = &case.avl;
    let (controls, designs) = (file.control_names(), file.design_names());
    let mut model = Vec::new();
    for (k, p) in sweep.parameters.iter().enumerate() {
        let name = p.path.as_str();
        let message = if RUN_CASE_NAMES.contains(&name)
            || controls.contains(&name)
            || designs.contains(&name)
            || volar_io::sweep::target_constraint(name).is_some()
        {
            continue;
        } else if volar_io::avl::is_model_path(name) {
            model.push(k);
            volar_io::avl::model_value(file, name).err()
        } else {
            Some(volar_io::sweep::unknown_parameter(
                name, &controls, &designs,
            ))
        };
        if let Some(message) = message {
            return Err(RunSweepError::Sweep(SweepFileError::Bind(BindError {
                line: p.line,
                message,
            })));
        }
    }
    check_held(&sweep, &case).map_err(RunSweepError::Sweep)?;
    let rows = sweep.points();
    let derived =
        derived_rows(&sweep, file, &controls, &designs, &rows).map_err(RunSweepError::Sweep)?;
    let groups = geometry_groups(&model, &rows, &derived);
    let mut model_of = vec![0; rows.len()];
    for (g, (_, members)) in groups.iter().enumerate() {
        for &i in members {
            model_of[i] = g;
        }
    }
    let files = groups
        .iter()
        .map(|(_, m)| edited_model(&sweep, file, &model, &rows[m[0]], &derived[m[0]]))
        .collect();
    Ok(SweepModels {
        files,
        swept: !model.is_empty() || !sweep.derived.is_empty(),
        latin1,
        model_of,
        columns: input_columns(&sweep),
        rows: rows.iter().map(|r| input_values(&sweep, r)).collect(),
        model: model_path,
        mass,
        run,
    })
}

/// The model of one row of a sweep's CSV ([`row_model`]).
#[derive(Debug, Clone, PartialEq)]
pub struct RowModel {
    /// The edited model.
    pub file: volar_io::avl::AvlFile,
    /// Its number among the sweep's models, from 1: `volar sweep --models`
    /// writes it as `model-N.avl`.
    pub number: usize,
    /// Whether anything of the model is swept or derived: without that every
    /// row has the sweep's own model.
    pub swept: bool,
    /// Whether the sweep's `.avl` file is Latin-1 text.
    pub latin1: bool,
    /// The sweep's `.avl` file.
    pub model: std::path::PathBuf,
}

/// The model of row `row` (from 1) of `csv`, a CSV that the sweep file at
/// `path` wrote, without solving (T3143).
///
/// # Errors
/// As [`rerun_failed_csv`] before it solves, and a row that the CSV does not
/// have ([`RerunError::Mismatch`]).
pub fn row_model(path: &std::path::Path, csv: &str, row: usize) -> Result<RowModel, RerunError> {
    let (table, ..) = rows_of(path, csv)?;
    if !(1..=table.rows.len()).contains(&row) {
        return Err(RerunError::Mismatch(format!(
            "there is no row {row}: it has {}",
            table.rows.len()
        )));
    }
    let mut models = sweep_models(path).map_err(RerunError::Sweep)?;
    let k = models.model_of[row - 1];
    Ok(RowModel {
        file: models.files.swap_remove(k),
        number: k + 1,
        swept: models.swept,
        latin1: models.latin1,
        model: models.model,
    })
}

/// The [`PointGroups`] `volar sweep --dry-run` reports (T1556, T1891): for
/// a sweep of run-case names only, one geometry and one design set
/// without reading the model; otherwise [`point_groups`] over the model at
/// `model` (parsed, not built), or `None` when it does not read or parse.
#[must_use]
pub fn dry_run_groups(
    sweep: &volar_io::sweep::SweepFile,
    model: &std::path::Path,
) -> Option<PointGroups> {
    if sweep.derived.is_empty()
        && sweep
            .parameters
            .iter()
            .all(|p| RUN_CASE_NAMES.contains(&p.path.as_str()))
    {
        return Some(PointGroups {
            model_paths: Vec::new(),
            geometries: 1,
            designs: Vec::new(),
            design_sets: 1,
        });
    }
    let bytes = std::fs::read(model).ok()?;
    let dir = model.parent().unwrap_or(std::path::Path::new(""));
    volar_geom::input::load_avl_bytes(&bytes, dir)
        .ok()
        .map(|file| point_groups(sweep, &file))
}

/// What [`run_sweep_file`] reads before solving (T1767): the parsed sweep
/// file and its model, mass and run paths (a mass or run path not named
/// is the model's companion, which may not exist), after the same checks
/// in the same order: the sweep file reads and parses, its point count is
/// within `max_points`, the model and each named file read, and (T1921)
/// a level column has its levels' category and class when the mass
/// file reads.
///
/// # Errors
/// The [`RunSweepError`] `run_sweep_file` stops with first.
pub fn checked_sweep_file(
    path: &std::path::Path,
) -> Result<
    (
        volar_io::sweep::SweepFile,
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
    ),
    RunSweepError,
> {
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let read_at = |what, line, p: &std::path::Path, e: std::io::Error| RunSweepError::Read {
        what,
        line,
        path: p.to_path_buf(),
        // T3520: with the file that is likely meant.
        message: volar_io::text::missing(dir, p, &e),
    };
    let read_err = |what, p: &std::path::Path, e: std::io::Error| read_at(what, 0, p, e);
    let bytes = std::fs::read(path).map_err(|e| read_err("sweep", path, e))?;
    let text = String::from_utf8_lossy(&bytes);
    let sweep = volar_io::sweep::parse_sweep_beside(&text, dir).map_err(RunSweepError::Parse)?;
    if let Some(max) = sweep.max_points {
        let count = sweep.point_count();
        if count.is_none_or(|n| n > max) {
            return Err(RunSweepError::TooLarge {
                count,
                max,
                line: sweep.max_points_line,
            });
        }
    }
    let model = dir.join(&sweep.model);
    // T1737: a named file must read (a folder doesn't), before any point
    // runs; its error names the key's line.
    let named = |what, given: &Option<String>, line, ext| -> Result<_, RunSweepError> {
        match given {
            Some(name) => {
                let p = dir.join(name);
                std::fs::read(&p).map_err(|e| read_at(what, line, &p, e))?;
                Ok(p)
            }
            None => Ok(volar_io::case::companion_path(&model, ext)),
        }
    };
    // T1738: the model too, with its key's line.
    std::fs::read(&model).map_err(|e| read_at("model", sweep.model_line, &model, e))?;
    let mass = named("mass", &sweep.mass, sweep.mass_line, "mass")?;
    let run = named("run", &sweep.run, sweep.run_line, "run")?;
    // T2992: and the polars' side file.
    if let Some(p) = &sweep.polars {
        let side = dir.join(&p.file);
        std::fs::read(&side).map_err(|e| read_at("polars", p.line, &side, e))?;
    }
    // T3667: a stall column without them.
    if sweep.polars.is_none()
        && let Some(k) = (sweep.columns.iter()).position(|c| STALL_COLUMNS.contains(&c.as_str()))
    {
        let refused = stall_refusal(&sweep.columns[k], sweep.column_lines[k]);
        return Err(RunSweepError::Sweep(refused));
    }
    // T3674: polars carried on for nothing.
    if let Some(line) = sweep.idle_extend() {
        return Err(RunSweepError::Sweep(SweepFileError::Bind(BindError {
            line,
            message: volar_io::sweep::EXTEND_NEEDS_STALL.to_string(),
        })));
    }
    // T1921: a level column without the levels' category and class, before the
    // model loads (so a dry run refuses it too); without a mass file the
    // run names that first, as before.
    if sweep.hq.is_none()
        && std::fs::read(&mass).is_ok()
        && let Some(k) = (sweep.columns.iter()).position(|c| LEVEL_COLUMNS.contains(&c.as_str()))
    {
        return Err(RunSweepError::Sweep(SweepFileError::Bind(BindError {
            line: sweep.column_lines[k],
            message: level_needs_hq(&sweep.columns[k]),
        })));
    }
    Ok((sweep, model, mass, run))
}

/// A sweep's model with its mass and run files, and whether the `.avl`
/// file's text is Latin-1.
fn load_model(
    model: &std::path::Path,
    mass: &std::path::Path,
    run: &std::path::Path,
) -> Result<(volar_io::case::Case, bool), RunSweepError> {
    let case = volar_io::case::load_with(model, mass, run).map_err(RunSweepError::Load)?;
    let bytes = std::fs::read(model).map_err(|e| RunSweepError::Read {
        what: "model",
        line: 0,
        path: model.to_path_buf(),
        message: e.to_string(),
    })?;
    Ok((case, volar_io::text::decode(&bytes).latin1))
}

/// The section polars `p` of a sweep file (T2992), its side file at `side`,
/// for the base run case `ir` (from 1) of `case`: `Err` holds why they can't
/// be used. Flap tables are read for the [`STALL_COLUMNS`] (`stall`, T3667) and
/// refused without one, as `volar trim --polars` has it without `--decamber`.
fn polar_base(
    (p, stall): (&volar_io::sweep::SweepPolars, bool),
    side: &std::path::Path,
    case: &volar_io::case::Case,
    ir: usize,
) -> Result<PolarBase, String> {
    use crate::polar::{read_side_file, side_file_swept, unit_scales};
    use crate::side_flaps::read_side_file_with_flaps;
    let shown = side.display();
    let text =
        volar_io::text::read_polar_text(side).map_err(|e| format!("can't read {shown}: {e}"))?;
    let dir = side.parent().unwrap_or(std::path::Path::new(""));
    let read = match stall {
        true => read_side_file_with_flaps(&text, &case.avl, dir),
        false => read_side_file(&text, &case.avl, dir).map(|span| (span, Vec::new())),
    };
    let (mut span, flaps) = read.map_err(|e| format!("{shown}: {e}"))?;
    span.karman_tsien = p.karman_tsien;
    let parval = crate::case_parameters(case, ir - 1).map_err(|e| base_message(&e))?;
    let velocity = parval[volar_dyn::sysmat::ip::VEE];
    if !(velocity.is_finite() && velocity > 0.0) {
        return Err(format!(
            "`polars` needs a positive velocity in run case {ir} for the strips' Reynolds \
             numbers (it is {velocity})"
        ));
    }
    Ok(PolarBase {
        span,
        swept: side_file_swept(&text),
        flaps,
        carried: None,
        wave_drag: p.wave_drag,
        parval,
        scales: unit_scales(case.mass.as_ref())
            .map_err(|e| format!("{}: {e}", case.mass_path.display()))?,
    })
}

/// Why the section polars `p` of a sweep file can't be used, at their line.
fn polar_refusal(p: &volar_io::sweep::SweepPolars, message: String) -> RunSweepError {
    let line = p.line;
    RunSweepError::Sweep(SweepFileError::Bind(BindError { line, message }))
}

/// The [`polar_base`] of the sweep file at `path`, if it names section polars.
fn sweep_polars(
    sweep: &volar_io::sweep::SweepFile,
    path: &std::path::Path,
    case: &volar_io::case::Case,
    ir: usize,
) -> Result<Option<PolarBase>, RunSweepError> {
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let Some(p) = &sweep.polars else {
        return Ok(None);
    };
    let stall = sweep.has_stall_column();
    let base = polar_base((p, stall), &dir.join(&p.file), case, ir);
    let mut base = base.map_err(|e| polar_refusal(p, e))?;
    // T3674: carried on for the stall columns.
    if p.extend {
        let on = crate::extend_polars::extended((&base.span, &base.flaps)).map_err(|e| {
            RunSweepError::Sweep(SweepFileError::Bind(BindError {
                line: p.extend_line,
                message: format!("`extend_polars`: {e}"),
            }))
        })?;
        base.carried = Some((on.0, on.1));
    }
    Ok(Some(base))
}

/// What `extend_polars = true` of the sweep file at `path` makes up of its
/// section polars (T3674); `None` without the key and for a sweep that is
/// refused.
#[must_use]
pub fn extended_polars(path: &std::path::Path) -> Option<crate::extend_polars::Extended> {
    let (sweep, model, mass, run) = checked_sweep_file(path).ok()?;
    let p = sweep.polars.as_ref().filter(|p| p.extend)?;
    let (case, _) = load_model(&model, &mass, &run).ok()?;
    let side = path.with_file_name(&p.file);
    let base = polar_base((p, true), &side, &case, sweep.case.unwrap_or(1)).ok()?;
    let on = crate::extend_polars::extended((&base.span, &base.flaps));
    on.ok().map(|(_, _, found)| found)
}

/// The controls of a sweep with [`STALL_COLUMNS`] that turn strips with
/// section polars and have no flap table in the side file (T3770).
#[derive(Debug, Clone, PartialEq)]
pub struct BareFlaps {
    /// Their names, in the model's order.
    pub controls: Vec<String>,
    /// The largest deflection of a strip that they reach, degrees.
    pub most: f64,
}

impl BareFlaps {
    /// What the stall columns get wrong for it.
    #[must_use]
    pub fn note(&self) -> String {
        format!(
            "the side file has no flap table for {}, turned by up to {} deg: the strips it turns \
             stall as the section as drawn does, so the stall columns aren't those of the \
             flapped wing; see {}",
            self.controls.join(", "),
            (self.most * 1e6).round() / 1e6,
            crate::side_flaps::WITHOUT_FLAP_TABLE
        )
    }
}

/// The [`BareFlaps`] of the sweep file at `path`: the controls that a
/// parameter or the base run case sets, by [`crate::side_flaps::TURNED`] or
/// more on a strip with a polar. A control
/// that the base case trims is left out, as only the solve knows its value.
/// `None` when there is none, without a stall column and for a sweep that is
/// refused.
#[must_use]
pub fn bare_flaps(path: &std::path::Path) -> Option<BareFlaps> {
    bare_flaps_of(&checked_sweep_file(path).ok()?.0, path)
}

/// [`bare_flaps`] of the sweep `sweep`, whose text need not be the one that is
/// saved at `path`, such as an editor's: only the path's folder counts.
#[must_use]
pub fn bare_flaps_of(
    sweep: &volar_io::sweep::SweepFile,
    path: &std::path::Path,
) -> Option<BareFlaps> {
    let model = path.with_file_name(&sweep.model);
    let named = |name: &Option<String>, ext| match name {
        Some(name) => path.with_file_name(name),
        None => volar_io::case::companion_path(&model, ext),
    };
    let (mass, run) = (named(&sweep.mass, "mass"), named(&sweep.run, "run"));
    let p = sweep.polars.as_ref().filter(|_| sweep.has_stall_column())?;
    let (case, latin1) = load_model(&model, &mass, &run).ok()?;
    let (file, ir) = (&case.avl, sweep.case.unwrap_or(1));
    let base = polar_base((p, true), &path.with_file_name(&p.file), &case, ir).ok()?;
    let (ivtot, ictot) = (volar_io::run::tables::IVTOT, volar_io::run::tables::ICTOT);
    let names = file.control_names();
    let bare: Vec<usize> = (0..names.len())
        .filter(|k| base.flaps.iter().all(|f| f.control != *k))
        .collect();
    if bare.is_empty() {
        return None;
    }
    // The values each control takes: the sweep's, else the base case's own.
    let set = crate::exec::case_constraints(&case.run, &file.header, names.len(), ir - 1).ok()?;
    let own = |k: usize| {
        let (variable, constraint) = (ivtot + k, ictot + k + 1);
        (set.icon[variable] == constraint).then(|| set.conval[constraint - 1])
    };
    let points = sweep.points();
    let most = |k: usize| {
        let largest = |m: f64, x: f64| m.max(x.abs());
        match sweep.parameters.iter().position(|p| p.path == names[k]) {
            Some(c) => points.iter().map(|p| p[c]).fold(0.0, largest),
            None => own(k).map_or(0.0, f64::abs),
        }
    };
    // How far each turns the strips that have a polar.
    let dir = model.parent().unwrap_or(std::path::Path::new(""));
    let mesh = volar_geom::mesh::Mesh::from_avl(file, dir, latin1).ok()?;
    let weights = crate::polar::strip_weights(file).ok()?;
    let covered = |w: &crate::polar::StripWeight| {
        let of = &base.span.sections[w.surface];
        of[w.section].or(of[w.section + 1]).is_some()
    };
    let strips: Vec<usize> = (0..weights.len())
        .filter(|&n| covered(&weights[n]))
        .collect();
    let turned = bare.into_iter().filter_map(|k| {
        let mut delcon = vec![0.0; names.len()];
        delcon[k] = most(k);
        let turn = |&n: &usize| crate::decamber::strip_deflection(&mesh, n, k, &delcon).abs();
        let turn = strips.iter().map(turn).fold(0.0, f64::max);
        (turn >= crate::side_flaps::TURNED).then(|| (names[k].to_string(), turn))
    });
    let (controls, turns): (Vec<String>, Vec<f64>) = turned.unzip();
    let most = turns.into_iter().reduce(f64::max)?;
    Some(BareFlaps { controls, most })
}

/// The tolerance [`base_sensitivities`] takes when neither its caller nor
/// the sweep file (`sensitivity_tol`) gives one.
pub const DEFAULT_SENSITIVITY_TOL: f64 = 1e-6;

/// The word for every model path in [`base_sensitivities`]' paths.
pub const ALL_PATHS: &str = "all";

/// The word for every model path that changes the airplane's shape
/// ([`volar_io::avl::shape_paths`]) in [`base_sensitivities`]' paths.
pub const SHAPE_PATHS: &str = "shape";

/// The sensitivities of the sweep file at `path`'s base run case, as the
/// run file has it (its parameters and `[[derived]]` values left out), to
/// the model paths `paths` (T1558): the column names, then per path
/// [`crate::geomsens::estimated_sensitivities`] to the tolerance `tol`, or
/// [`crate::geomsens::trimmed_sensitivities`] when the case trims. Without
/// `tol` the file's `sensitivity_tol` counts, else
/// [`DEFAULT_SENSITIVITY_TOL`]; a path the file lists with a step
/// (`sensitivity_steps`) starts from it (T2607). The single path
/// [`ALL_PATHS`] stands for every model path of the model, in
/// [`volar_io::avl::model_paths`]' order (T2609), and [`SHAPE_PATHS`] for
/// those that change the airplane's shape (T2642). The header values a run
/// case of a run file holds its own of are refused, and [`ALL_PATHS`]
/// leaves them out (T3244, [`volar_io::sweep::held_sensitivity`]). `fast`
/// is [`crate::geomsens::sensitivities`]' (T3387).
///
/// # Errors
/// As [`run_sweep_file`]; [`RunSweepError::Sensitivity`] for a path the
/// model has no value for and a tolerance that is not positive.
pub fn base_sensitivities(
    path: &std::path::Path,
    paths: &[String],
    tol: Option<f64>,
    axes: AxisOptions,
    fast: bool,
) -> Result<(Vec<String>, Vec<crate::geomsens::TrimmedSensitivity>), RunSweepError> {
    case_sensitivities(path, paths, tol, axes, fast, false)
}

/// [`base_sensitivities`] of the model at twice its vortex counts
/// ([`crate::convergence::doubled`], T3398): bit for bit those of a sweep
/// file whose model has them, also where AVL's arrays are too small for so
/// many. A derivative that differs much between the two is the mesh's more
/// than the airplane's.
///
/// # Errors
/// As [`base_sensitivities`]; [`RunSweepError::Mesh`] for a surface with
/// more than half of AVL's chordwise vortices.
pub fn doubled_sensitivities(
    path: &std::path::Path,
    paths: &[String],
    tol: Option<f64>,
    axes: AxisOptions,
    fast: bool,
) -> Result<(Vec<String>, Vec<crate::geomsens::TrimmedSensitivity>), RunSweepError> {
    case_sensitivities(path, paths, tol, axes, fast, true)
}

/// The model paths that [`ALL_PATHS`] stands for in [`base_sensitivities`]
/// of the sweep file at `path`, each of which it takes by itself too (T3923).
/// Nothing is solved.
///
/// # Errors
/// As [`run_sweep_file`] for a sweep file, a model or a run file that can't
/// be read.
pub fn base_sensitivity_paths(path: &std::path::Path) -> Result<Vec<String>, RunSweepError> {
    let (sweep, model, mass, run) = checked_sweep_file(path)?;
    let (case, _) = load_model(&model, &mass, &run)?;
    Ok(all_paths(&sweep, &case))
}

/// Every model path of `case` but those that the sweep's base run case or its
/// `load_factor` holds.
fn all_paths(sweep: &volar_io::sweep::SweepFile, case: &volar_io::case::Case) -> Vec<String> {
    let mut every = volar_io::avl::model_paths(&case.avl);
    every.retain(|p| held_path(sweep, case, p).is_none());
    every
}

/// Why there is no sensitivity to the model path `p`: the sweep's base run case
/// holds its own value of it (T3244), or its `load_factor` takes it (T3959).
fn held_path(
    sweep: &volar_io::sweep::SweepFile,
    case: &volar_io::case::Case,
    p: &str,
) -> Option<String> {
    let ir = sweep.case.unwrap_or(1);
    sweep.load_factor_holds(p).or_else(|| match &case.run {
        volar_io::case::RunFile::Read { tables, .. } if ir <= tables.nrun => {
            volar_io::sweep::held_sensitivity(p, ir, &case.run_path)
        }
        _ => None,
    })
}

/// [`base_sensitivities`], or with `doubled` [`doubled_sensitivities`].
fn case_sensitivities(
    path: &std::path::Path,
    paths: &[String],
    tol: Option<f64>,
    axes: AxisOptions,
    fast: bool,
    doubled: bool,
) -> Result<(Vec<String>, Vec<crate::geomsens::TrimmedSensitivity>), RunSweepError> {
    use crate::geomsens::{
        Meshing, TrimmedSensitivity, estimated_with, trimmed_columns, trimmed_with,
    };
    let (sweep, model, mass, run) = checked_sweep_file(path)?;
    let (mut case, latin1) = load_model(&model, &mass, &run)?;
    if doubled {
        case.avl = crate::convergence::doubled(&case.avl).map_err(|message| {
            let path = model.clone();
            RunSweepError::Mesh { path, message }
        })?;
    }
    // T3959: the load factor's own refusals, at their line.
    if let Some(e) = sweep.load_factor_refusals(&case).into_iter().next() {
        return Err(RunSweepError::Sweep(SweepFileError::Bind(BindError {
            line: e.line,
            message: e.message,
        })));
    }
    let flown = Flown::set_up(&sweep, &mut case);
    let ir = sweep.case.unwrap_or(1);
    // T3413: with the sweep's section polars, as its points are solved.
    let polars = sweep_polars(&sweep, path, &case, ir)?;
    let meshing = Meshing {
        dir: model.parent().unwrap_or(std::path::Path::new("")),
        latin1,
        past_limits: doubled,
        polars: polars.as_ref(),
    };
    // Refused at their line, as the sweep itself does, not once per path.
    if let (Some(b), Some(p)) = (&polars, &sweep.polars)
        && let Ok(mesh) = meshing.mesh(&case.avl)
    {
        b.on(&case.avl, &mesh, meshing.dir)
            .map_err(|message| polar_refusal(p, message))?;
    }
    let controls = case.avl.control_names();
    let deldes = vec![0.0; case.avl.design_names().len()];
    let base_err = |e: crate::exec::DirectError| RunSweepError::Base {
        case: ir,
        message: base_message(&e),
    };
    // T2607: the file's own steps and tolerance.
    let control = &sweep.sensitivity_control;
    let tol = tol.or(control.tol).unwrap_or(DEFAULT_SENSITIVITY_TOL);
    let step = |p: &String| {
        let at = sweep.sensitivities.iter().position(|s| s == p)?;
        control.steps.get(at).copied()
    };
    if let Some(message) = paths.iter().find_map(|p| held_path(&sweep, &case, p)) {
        return Err(RunSweepError::Sensitivity(message));
    }
    let every;
    let paths = if paths == [ALL_PATHS] {
        every = all_paths(&sweep, &case);
        &every
    } else if paths == [SHAPE_PATHS] {
        every = volar_io::avl::shape_paths(&case.avl);
        &every
    } else {
        paths
    };
    let paths: Vec<(String, Option<f64>)> = paths.iter().map(|p| (p.clone(), step(p))).collect();
    match crate::exec::case_values(&case.run, &case.avl.header, controls.len(), ir - 1) {
        Ok(base) if polars.is_none() && flown.is_none() => {
            let all = estimated_with(&case.avl, meshing, &base, &deldes, &paths, tol, axes, fast)
                .map_err(RunSweepError::Sensitivity)?;
            let columns = OUTPUTS.iter().chain(&DERIVATIVES);
            let rows = all.into_iter().map(|e| TrimmedSensitivity {
                relative_error: e.relative_error,
                error: e
                    .sensitivity
                    .derivatives
                    .as_ref()
                    .map_or(Vec::new(), |_| e.error.to_vec()),
                path: e.sensitivity.path,
                value: e.sensitivity.value,
                step: e.sensitivity.step,
                derivatives: e.sensitivity.derivatives.map(|d| d.to_vec()),
                halvings: e.halvings,
            });
            Ok((columns.map(|c| (*c).to_string()).collect(), rows.collect()))
        }
        // With section polars or a load factor every state goes through the
        // trim loop.
        Ok(_) | Err(crate::exec::DirectError::Trimmed { .. }) => {
            let c =
                crate::exec::case_constraints(&case.run, &case.avl.header, controls.len(), ir - 1)
                    .map_err(base_err)?;
            let rows = trimmed_with(
                &case.avl,
                meshing,
                &c,
                &deldes,
                &paths,
                Some(tol),
                axes,
                fast,
            )
            .map_err(RunSweepError::Sensitivity)?;
            let mut columns = trimmed_columns(&c, &controls);
            // T3615.
            let wave = polars.as_ref().and_then(|p| p.wave_drag);
            columns.extend(wave.map(|_| WAVE_DRAG_COLUMN.to_string()));
            Ok((columns, rows))
        }
        Err(e) => Err(base_err(e)),
    }
}

/// [`base_sensitivities`]' result with only the columns `wanted`, in that
/// order (T2609). The relative errors stay those of every column.
///
/// # Errors
/// [`RunSweepError::Sensitivity`]: a name that is no column, or is given
/// twice.
pub fn pick_sensitivity_columns(
    columns: &[String],
    rows: Vec<crate::geomsens::TrimmedSensitivity>,
    wanted: &[String],
) -> Result<(Vec<String>, Vec<crate::geomsens::TrimmedSensitivity>), RunSweepError> {
    let mut at: Vec<usize> = Vec::with_capacity(wanted.len());
    for w in wanted {
        let refuse = |m: String| Err(RunSweepError::Sensitivity(m));
        match columns.iter().position(|c| c == w) {
            Some(k) if at.contains(&k) => return refuse(format!("column `{w}` is given twice")),
            Some(k) => at.push(k),
            None => {
                let (known, hint) = (columns.join(", "), column_hint(w, columns));
                return refuse(format!("`{w}` is not a column ({known}){hint}"));
            }
        }
    }
    let pick = |v: &[f64]| -> Vec<f64> { at.iter().map(|&k| v[k]).collect() };
    let rows = rows
        .into_iter()
        .map(|mut r| {
            if let Ok(d) = &r.derivatives {
                r.error = pick(&r.error);
                r.derivatives = Ok(pick(d));
            }
            r
        })
        .collect();
    Ok((wanted.to_vec(), rows))
}

/// [`base_sensitivities`]' rows with the strongest first (T2613): by the
/// size of the change of `column` for the same relative change of each
/// path's value, `|derivative * value|`, the largest first. Equal rows
/// keep their order; a value of zero has no such change and comes after
/// the others, then a derivative that is not a number, then the paths that
/// failed. `top` keeps that many rows.
///
/// # Errors
/// [`RunSweepError::Sensitivity`]: `column` is no column.
pub fn sort_sensitivities(
    columns: &[String],
    mut rows: Vec<crate::geomsens::TrimmedSensitivity>,
    column: &str,
    top: Option<usize>,
) -> Result<Vec<crate::geomsens::TrimmedSensitivity>, RunSweepError> {
    let Some(k) = columns.iter().position(|c| c == column) else {
        let (known, hint) = (columns.join(", "), column_hint(column, columns));
        return Err(RunSweepError::Sensitivity(format!(
            "`{column}` is not a column ({known}){hint}"
        )));
    };
    // Below every size: not a number, then failed.
    let size = |r: &crate::geomsens::TrimmedSensitivity| match &r.derivatives {
        Ok(d) => {
            let size = (d[k] * r.value).abs();
            if size.is_nan() { -1.0 } else { size }
        }
        Err(_) => -2.0,
    };
    rows.sort_by(|a, b| size(b).total_cmp(&size(a)));
    rows.truncate(top.unwrap_or(usize::MAX));
    Ok(rows)
}

/// [`base_sensitivities`]' result as CSV: `path,value,step`, then
/// `d(COLUMN)` and `bound(COLUMN)` for each column, then `error` (a path
/// whose sides can't be built or solved: its message, the numbers empty).
#[must_use]
pub fn base_sensitivities_csv(
    columns: &[String],
    rows: &[crate::geomsens::TrimmedSensitivity],
) -> String {
    sensitivities_csv(columns, rows, None)
}

/// [`base_sensitivities_csv`] with the rows of [`doubled_sensitivities`]
/// beside it (T3398; one for each of `rows`, for the same path): after each
/// column's `bound(COLUMN)` also `doubled(COLUMN)` and
/// `doubled_bound(COLUMN)`. A path that failed only at twice the counts has
/// those cells empty and its message after `doubled: `.
#[must_use]
pub fn doubled_sensitivities_csv(
    columns: &[String],
    rows: &[crate::geomsens::TrimmedSensitivity],
    doubled: &[crate::geomsens::TrimmedSensitivity],
) -> String {
    sensitivities_csv(columns, rows, Some(doubled))
}

/// [`base_sensitivities_csv`], or with `doubled`
/// [`doubled_sensitivities_csv`].
fn sensitivities_csv(
    columns: &[String],
    rows: &[crate::geomsens::TrimmedSensitivity],
    doubled: Option<&[crate::geomsens::TrimmedSensitivity]>,
) -> String {
    let mut head = vec!["path".to_string(), "value".to_string(), "step".to_string()];
    for c in columns {
        head.extend([format!("d({c})"), format!("bound({c})")]);
        if doubled.is_some() {
            head.extend([format!("doubled({c})"), format!("doubled_bound({c})")]);
        }
    }
    head.push("error".to_string());
    let mut out = head.join(",") + "\n";
    for (n, r) in rows.iter().enumerate() {
        let twice = doubled.map(|d| &d[n]);
        let mut cells = vec![r.path.clone(), r.value.to_string(), r.step.to_string()];
        for k in 0..columns.len() {
            for r in std::iter::once(r).chain(twice) {
                cells.extend(match &r.derivatives {
                    Ok(d) => [d[k].to_string(), r.error[k].to_string()],
                    Err(_) => [String::new(), String::new()],
                });
            }
        }
        let why = match (&r.derivatives, twice.map(|r| &r.derivatives)) {
            (Err(e), _) => e.clone(),
            (Ok(_), Some(Err(e))) => format!("doubled: {e}"),
            (Ok(_), _) => String::new(),
        };
        cells.push(why.replace(',', ";").replace(['\n', '\r'], " "));
        out.push_str(&csv_row(cells));
        out.push('\n');
    }
    out
}

/// What [`run_sweep_file`] refuses the sweep file at `path` with before its
/// first point is solved (T2780), found by running it with no point: the
/// model and its files load and the model's lattice is built, every
/// parameter and `[[derived]]` path names something in the model, the
/// columns are known and the base run case fits them. An error of a single
/// point (its row's `error` cell) is not one of these.
///
/// # Errors
/// The error `run_sweep_file` returns.
pub fn sweep_file_refusal(path: &std::path::Path) -> Result<(), RunSweepError> {
    // The run's own order: a derived value is wrong at a point, and there
    // is none below.
    let (sweep, ..) = checked_sweep_file(path)?;
    if let Some(e) = sweep.derived_error() {
        return Err(RunSweepError::Sweep(SweepFileError::Bind(BindError {
            line: e.line,
            message: e.message,
        })));
    }
    let axes = AxisOptions::default();
    run_parsed(path, axes, Some(false), Some(&[]), &mut |_, _| {}).map(|_| ())
}

/// [`run_sweep_file`] keeping the parsed sweep file.
fn run_parsed(
    path: &std::path::Path,
    axes: AxisOptions,
    fast: Option<bool>,
    points: Option<&[Vec<f64>]>,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(volar_io::sweep::SweepFile, String), RunSweepError> {
    let unstalled = Unstalled::default();
    run_edited(path, axes, fast, points, None, (progress, &unstalled))
}

/// T3959: the base run case of a sweep with a `load_factor`, as every point is
/// flown.
struct Flown {
    /// The run file's tables, with the case at the load factor.
    tables: volar_io::run::read::RunTables,
    /// The case, from 1.
    case: usize,
    load_factor: f64,
    mass: volar_io::run::mass::MassValues,
}

impl Flown {
    /// Trims the base run case of `case` for the sweep's `load_factor`, as `volar
    /// trim --load-factor` does; none without one, or without the run case.
    /// [`check_held`] has refused a case without a speed or a weight.
    fn set_up(sweep: &volar_io::sweep::SweepFile, case: &mut volar_io::case::Case) -> Option<Self> {
        let load_factor = sweep.load_factor?;
        let ir = sweep.case.unwrap_or(1);
        let refs = flight_references(&case.avl);
        let mass = volar_io::run::mass::MassValues::from_file(case.mass.as_ref());
        let volar_io::case::RunFile::Read { tables, .. } = &mut case.run else {
            return None;
        };
        if ir > tables.nrun {
            return None;
        }
        tables.fly_level(ir, (None, Some(load_factor)), refs, &mass);
        Some(Self {
            tables: tables.clone(),
            case: ir,
            load_factor,
            mass,
        })
    }

    /// The constraints' values `conval` with the lift coefficient and the pitch
    /// rate of `file`'s own reference area and chord.
    fn fly(&self, file: &volar_io::avl::AvlFile, conval: &mut [f64]) {
        use volar_io::run::tables::Constraint::{Cl, PitchRate};
        let mut tables = self.tables.clone();
        let refs = flight_references(file);
        tables.fly_level(self.case, (None, Some(self.load_factor)), refs, &self.mass);
        for c in [Cl, PitchRate] {
            conval[c.index() - 1] = tables.conval[self.case - 1][c.index() - 1];
        }
    }
}

/// The reference area, chord and span of `file` as the flight setups take them.
fn flight_references(file: &volar_io::avl::AvlFile) -> volar_io::run::flight::FlightReferences {
    let r = crate::references(&file.header);
    volar_io::run::flight::FlightReferences {
        sref: r.sref,
        cref: r.cref,
        bref: r.bref,
    }
}

/// What [`first_neutral_point`] changes in a sweep: its `[output]` columns
/// and its model.
type Edit<'a> = (&'a [&'a str], &'a dyn Fn(&mut volar_io::avl::AvlFile));

/// The neutral point of a sweep's first point (T3766), solved or trimmed as
/// [`run_sweep_file`] does, with the sweep's model changed by `edit` before
/// the point's own values go in; `None` where the point fails or has none.
///
/// # Errors
/// As [`run_sweep_file`].
pub fn first_neutral_point(
    path: &std::path::Path,
    edit: &dyn Fn(&mut volar_io::avl::AvlFile),
) -> Result<Option<f64>, RunSweepError> {
    let (sweep, ..) = checked_sweep_file(path)?;
    let first: Vec<Vec<f64>> = sweep.points().into_iter().take(1).collect();
    let edit: Edit = (&["neutral_point"], edit);
    let axes = AxisOptions::default();
    let apart: (&mut dyn FnMut(usize, usize), _) = (&mut |_, _| {}, &Unstalled::default());
    let (_, text) = run_edited(path, axes, None, Some(&first), Some(edit), apart)?;
    let mut rows = text.lines().map(|l| l.split(','));
    let head = rows.next().into_iter().flatten();
    let mut cells = head.zip(rows.next().into_iter().flatten());
    let cell = cells.find(|(name, _)| *name == "neutral_point");
    let xnp = cell.and_then(|(_, x)| x.parse::<f64>().ok());
    Ok(xnp.filter(|x| x.is_finite()))
}

/// [`run_parsed`], the sweep changed by `edit`.
fn run_edited(
    path: &std::path::Path,
    axes: AxisOptions,
    fast: Option<bool>,
    points: Option<&[Vec<f64>]>,
    edit: Option<Edit>,
    (progress, unstalled): (&mut dyn FnMut(usize, usize), &Unstalled),
) -> Result<(volar_io::sweep::SweepFile, String), RunSweepError> {
    let (mut sweep, model, mass, run) = checked_sweep_file(path)?;
    if let Some((columns, _)) = edit {
        sweep.columns = columns.iter().map(|c| (*c).to_string()).collect();
        sweep.column_lines = vec![0; columns.len()];
        sweep.sensitivities.clear();
        sweep.sensitivity_lines.clear();
    }
    // T1787: the given points as a zip sweep over lists.
    if let Some(points) = points {
        for (k, p) in sweep.parameters.iter_mut().enumerate() {
            p.values = volar_io::sweep::Values::List(points.iter().map(|q| q[k]).collect());
        }
        sweep.sampling = volar_io::sweep::Sampling::Zip;
    }
    // T1936: a derived expression that divides by zero at a point is
    // refused before the model is loaded or built, as `--dry-run` does.
    if let Some(e) = sweep.derived_error() {
        return Err(RunSweepError::Sweep(SweepFileError::Bind(BindError {
            line: e.line,
            message: e.message,
        })));
    }
    let (mut case, latin1) = load_model(&model, &mass, &run)?;
    if let Some((_, model)) = edit {
        model(&mut case.avl);
    }
    check_surfaces(&sweep, &case.avl).map_err(RunSweepError::Sweep)?;
    let follows = !matches!(case.run, volar_io::case::RunFile::Read { .. });
    check_held(&sweep, &case).map_err(RunSweepError::Sweep)?;
    let flown = Flown::set_up(&sweep, &mut case);
    let model_dir = model.parent().unwrap_or(std::path::Path::new(""));
    let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, model_dir, latin1).map_err(|e| {
        RunSweepError::Mesh {
            path: model.clone(),
            message: e.to_string(),
        }
    })?;
    let controls = case.avl.control_names();
    let ir = sweep.case.unwrap_or(1);
    let base_err = |e: &crate::exec::DirectError| RunSweepError::Base {
        case: ir,
        message: base_message(e),
    };
    let deldes = vec![0.0; case.avl.design_names().len()];
    // T1554: mode columns go through EXEC as `volar modes` does, also
    // when the base case sets every variable directly.
    let with_modes = sweep
        .columns
        .iter()
        .any(|c| MODE_COLUMNS.contains(&c.as_str()) || volar_io::sweep::is_margin(c));
    // T2992: with the base case's own velocity and density.
    let polars = sweep_polars(&sweep, path, &case, ir)?;
    if let (Some(b), Some(p)) = (&polars, &sweep.polars) {
        b.on(&case.avl, &mesh, model_dir)
            .map_err(|message| polar_refusal(p, message))?;
    }
    // T2680, T2828, T3259, T3277, T3280: and so do the critical Mach count, the
    // mesh errors, the columns about one surface and the other derivatives.
    let with_exec = flown.is_some() || polars.is_some() || exact_column(&sweep).is_some();
    let fast = fast.or(sweep.fast).unwrap_or(false);
    let trimmed = |progress: &mut dyn FnMut(usize, usize)| -> Result<String, RunSweepError> {
        let c = crate::exec::case_constraints(&case.run, &case.avl.header, controls.len(), ir - 1)
            .map_err(|e| base_err(&e))?;
        let modes = match &case.mass {
            Some(m) if with_modes => Some(ModeBase {
                parval: crate::case_parameters(&case, ir - 1).map_err(|e| base_err(&e))?,
                unitl: m.length_unit.value,
            }),
            _ => None,
        };
        // T3944.
        let pulls = sweep.columns.iter().any(|c| volar_io::sweep::is_pull_up(c));
        let pull_up = pulls.then(|| sweep.pull_up(&case)).flatten();
        trimmed_csv(
            (&sweep, follows, fast),
            &case.avl,
            &mesh,
            model_dir,
            latin1,
            &c,
            &deldes,
            axes,
            (modes.as_ref(), pull_up.as_ref(), flown.as_ref()),
            (polars.as_ref(), unstalled),
            progress,
        )
        .map_err(RunSweepError::Sweep)
    };
    let base = match crate::exec::case_values(&case.run, &case.avl.header, controls.len(), ir - 1) {
        Ok(_) if with_exec => {
            let text = trimmed(progress)?;
            return Ok((sweep, text));
        }
        Ok(b) => b,
        // T1553: a base case that needs trim trims every point.
        Err(crate::exec::DirectError::Trimmed { .. }) => {
            let text = trimmed(progress)?;
            return Ok((sweep, text));
        }
        Err(e) => return Err(base_err(&e)),
    };
    let text = models_csv(
        (&sweep, follows),
        &case.avl,
        &mesh,
        model_dir,
        latin1,
        &base,
        &deldes,
        axes,
        fast,
        progress,
    )
    .map_err(RunSweepError::Sweep)?;
    Ok((sweep, text))
}

/// T3940: what is odd about the base run case of a sweep (its `case`, default
/// 1, of the run file `run` read with the model `model`), as the header's line
/// and the note `volar check` has for it: a center of gravity far outside the
/// airplane ([`volar_geom::far_center::FarCase`]), by the coordinates that no
/// parameter of the sweep sets, and, with mode columns, moments of inertia that
/// no solid body has ([`volar_io::run::mass::OddInertia`]).
#[must_use]
pub fn base_case_notes(
    sweep: &volar_io::sweep::SweepFile,
    model: &std::path::Path,
    run: &std::path::Path,
) -> Vec<(usize, String)> {
    use volar_io::run::read::{RunTables, read_run_bytes};
    use volar_io::run::tables::Parameter;
    let (Ok(avl), Ok(bytes)) = (std::fs::read(model), std::fs::read(run)) else {
        return Vec::new();
    };
    let dir = model.parent().unwrap_or(std::path::Path::new(""));
    let Ok(file) = volar_geom::input::load_avl_bytes(&avl, dir) else {
        return Vec::new();
    };
    let controls = file.control_name_bytes();
    let names = volar_io::run::names::RunNames::new(&controls);
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(&bytes, &names, &mut tables);
    let replaced: Vec<Parameter> = [Parameter::XCg, Parameter::YCg, Parameter::ZCg]
        .into_iter()
        .filter(|p| {
            let name = p.name();
            (sweep.parameters.iter()).any(|s| s.path.as_bytes() == name.trim_ascii_end())
        })
        .collect();
    let base = sweep.case.unwrap_or(1);
    let far =
        volar_geom::far_center::FarCase::all(&file, &bytes, &names, &report, &tables, &replaced);
    let mut out: Vec<(usize, String)> = (far.into_iter())
        .filter(|c| c.case == base)
        .map(|c| (c.line, c.message))
        .collect();
    let modes = |c: &String| MODE_COLUMNS.contains(&c.as_str());
    if sweep.columns.iter().any(modes) {
        let odd = volar_io::run::mass::OddInertia::all(&bytes, &names, &report, &tables);
        out.extend((odd.into_iter().filter(|c| c.case == base)).map(|c| (c.line, c.message)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{strands, with_sides};
    use crate::exec::SetupMemory;

    /// The setup of a lattice of `n` vortices.
    fn memory(n: usize) -> SetupMemory {
        SetupMemory {
            velocities: 48 * n * n,
            aic: 8 * n * n,
            lu: 8 * n * n,
        }
    }

    #[test]
    fn strands_need_links_threads_and_memory() {
        // b737's 1505 vortices, on four threads.
        for (links, count) in [(0, 1), (1, 1), (2, 2), (3, 3), (4, 4), (19, 4), (900, 4)] {
            assert_eq!(strands(links, memory(1505), 4), count, "{links} links");
        }
        assert_eq!(strands(19, memory(1505), 1), 1);
        // Four copies of it at most, and none of a lattice twice as fine.
        assert_eq!(strands(900, memory(1505), 64), 5);
        assert_eq!(strands(900, memory(3000), 64), 2);
        assert_eq!(strands(900, memory(6020), 64), 1);
        assert_eq!(strands(900, memory(0), 64), 64);
    }

    #[test]
    fn geometries_with_sides_need_threads_and_memory() {
        for (n, doubled, threads, count) in [
            (1505, false, 4, 4),
            (1505, false, 64, 14),
            (3000, false, 64, 3),
            (4016, false, 64, 2),
            (4016, false, 1, 1),
            (4096, false, 64, 2),
            (4097, false, 64, 1),
            (6020, false, 64, 1),
            (100_000, false, 64, 1),
            (100, false, 64, 64),
            (0, false, 3, 3),
            (100, false, 0, 1),
            (1505, true, 4, 2),
            (1505, true, 1, 1),
            (2600, true, 64, 1),
            (300, true, 64, 64),
        ] {
            assert_eq!(
                with_sides(n, doubled, threads),
                count,
                "{n} vortices, {doubled}, {threads} threads"
            );
        }
    }
}
