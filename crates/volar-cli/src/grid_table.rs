//! The states and rows of `volar grid`'s table, for the program and the
//! Python module's `volar.grid` (T2599).

use std::path::Path;

use volar_aero::compress::state_critical_rows;
use volar_aero::exec::{AxisOptions, SolveError};
use volar_aero::polar::StripClamps;
use volar_aero::sweep::{
    GridError, SweepAxis, SweepRow, SweepVariable, grid_designs, printed_moments, row,
    row_with_derivatives,
};
use volar_aero::{OperatingPoint, Solution, references};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::critical::critical_bands;

/// The strips past their critical Mach number at a state, and those in the
/// band below theirs ([`critical_bands`]).
pub type CriticalLists = (Vec<usize>, Vec<usize>);

/// Which columns the table has besides the states' and outputs'.
#[derive(Debug, Clone, Copy, Default)]
pub struct Columns {
    /// `--derivatives`.
    pub derivatives: bool,
    /// `--printed-moments` (T2596): the moments as the FT listing prints
    /// them.
    pub printed_moments: bool,
    /// `--critical-mach` (T2678): how many strips are past their critical
    /// Mach number.
    pub past_mcr: bool,
}

/// The states of a grid.
#[derive(Debug, Clone, Default)]
pub struct States {
    /// Each state's operating point.
    pub points: Vec<OperatingPoint>,
    /// Each state's design changes (T3379), one per design variable.
    pub deldes: Vec<Vec<f64>>,
    /// The table has a column of each state's Mach number: the grid varies
    /// it, or its table of states carries it (T1368).
    pub mach: bool,
    /// The design variables with a column, from 0 in the order of the
    /// `.avl` file: those that the grid varies or its table carries.
    pub designs: Vec<usize>,
}

/// What `volar grid --vary` takes beside a model's controls and design
/// variables.
pub const STATE_VARIABLES: [&str; 7] = ["alpha", "beta", "wx", "wy", "wz", "mach", "xref"];

/// Every combination of `axes`' values (`--vary`: a variable's name and its
/// values, angles in degrees, the first changing slowest), the rest as the
/// run case's state `point`, solved with the design changes `deldes`. A name
/// that a control and a design variable share is the control's, as in a sweep
/// file.
///
/// # Errors
/// An axis the configuration `file` (called `name` in the message) can't
/// vary, as the program prints it.
pub fn vary_states(
    (file, name): (&AvlFile, &str),
    (point, deldes): (&OperatingPoint, &[f64]),
    axes: &[(String, Vec<f64>)],
) -> Result<States, String> {
    let control_names = file.control_names();
    let design_names = file.design_names();
    let dtr = std::f64::consts::PI / 180.0;
    let axes: Vec<SweepAxis> = axes
        .iter()
        .map(|(name, values)| {
            let (variable, scale) = match name.as_str() {
                "alpha" => (SweepVariable::Alpha, dtr),
                "beta" => (SweepVariable::Beta, dtr),
                "mach" => (SweepVariable::Mach, 1.0),
                "xref" => (SweepVariable::Xref, 1.0),
                "wx" => (SweepVariable::P, 1.0),
                "wy" => (SweepVariable::Q, 1.0),
                "wz" => (SweepVariable::R, 1.0),
                g if !control_names.contains(&g) && design_names.contains(&g) => {
                    (SweepVariable::Design(g.to_string()), 1.0)
                }
                c => (SweepVariable::Control(c.to_string()), 1.0),
            };
            SweepAxis {
                variable,
                values: values.iter().map(|v| v * scale).collect(),
            }
        })
        .collect();
    let states =
        grid_designs((point, deldes), &axes, &control_names, &design_names).map_err(|e| {
            let list = if control_names.is_empty() {
                "it has none".to_string()
            } else {
                format!("its controls: {}", control_names.join(", "))
            };
            // T3379: design variables only where the configuration has some.
            let (or, list) = if design_names.is_empty() {
                (" or a control", list)
            } else {
                let designs = design_names.join(", ");
                (
                    ", a control or a design variable",
                    format!("{list}; its design variables: {designs}"),
                )
            };
            // T2931: the variable or control the name is a letter or two off.
            let hint = match &e {
                GridError::UnknownControl(wrong) | GridError::UnknownDesign(wrong) => {
                    let known = [&STATE_VARIABLES[..], &control_names, &design_names].concat();
                    volar_io::sweep::name_hint(wrong, &known)
                }
            };
            let e = if design_names.is_empty() {
                e.to_string()
            } else {
                let (GridError::UnknownControl(wrong) | GridError::UnknownDesign(wrong)) = &e;
                format!("no control or design variable is named \"{wrong}\"")
            };
            format!("{e}; vary alpha, beta, wx, wy, wz, mach, xref{or} of {name} ({list}){hint}")
        })?;
    let (points, deldes) = states.into_iter().unzip();
    let varied = |name: &str| {
        axes.iter()
            .any(|a| matches!(&a.variable, SweepVariable::Design(d) if d == name))
    };
    Ok(States {
        points,
        deldes,
        mach: axes.iter().any(|a| a.variable == SweepVariable::Mach),
        designs: (0..design_names.len())
            .filter(|&k| varied(design_names[k]))
            .collect(),
    })
}

/// T3379: a warning for each name of `axes` that a control and a design
/// variable of `file` (called `model`) share: [`vary_states`] takes the
/// control, which `option` names (`--vary`).
#[must_use]
pub fn shared_names(
    (file, model): (&AvlFile, &str),
    option: &str,
    axes: &[(String, Vec<f64>)],
) -> Vec<String> {
    let (controls, designs) = (file.control_names(), file.design_names());
    axes.iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| controls.contains(name) && designs.contains(name))
        .map(|name| {
            format!(
                "{name} is a control and a design variable of {model}; {option} turns the control"
            )
        })
        .collect()
}

/// That a grid over a control or a design variable of `file` keeps the alpha
/// of run case `case`'s one trim (T3416), so that `CL` changes along it:
/// `icon` is the constraint of each variable, `axes` what `--vary` gives. The
/// note names every trimmed variable that no axis sets. `None` when the case
/// does not trim alpha, `--vary` sets it, or no such axis is given.
#[must_use]
pub fn one_trim_note(
    file: &AvlFile,
    case: usize,
    icon: &[usize],
    axes: &[(String, Vec<f64>)],
) -> Option<String> {
    let (controls, designs) = (file.control_names(), file.design_names());
    let varied: Vec<&str> = axes.iter().map(|(name, _)| name.as_str()).collect();
    let turned: Vec<&str> = (varied.iter().copied())
        .filter(|name| controls.contains(name) || designs.contains(name))
        .collect();
    // A rotation rate's axis has a name of its own here.
    let sets = |name: &str| match name {
        "pb/2V" => varied.contains(&"wx"),
        "qc/2V" => varied.contains(&"wy"),
        "rb/2V" => varied.contains(&"wz"),
        _ => varied.contains(&name),
    };
    let held: Vec<&str> = volar_aero::sweep::trimmed_names(icon, &controls)
        .into_iter()
        .filter(|name| !sets(name))
        .collect();
    if turned.is_empty() || !held.contains(&"alpha") {
        return None;
    }
    let list = |names: &[&str]| match names {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => names.join(""),
    };
    Some(format!(
        "run case {case} is trimmed once, so every state keeps its {}, and CL and the \
         moments change with {}; a sweep file trims each state (volar sweep)",
        list(&held),
        list(&turned)
    ))
}

/// `volar grid --states TABLE` (T957): the states a sweep table lists
/// (alpha, beta, the rotation rate and the deflections, the Mach number
/// where the table has a `mach` column, T1368, and the design variables where
/// it has theirs, T3379), the rest (Mach number, reference point, CDo and
/// other design changes) as the case's state `point` and its `deldes`.
///
/// # Errors
/// A table that can't be read, or whose controls or design variables are not
/// the configuration's (`file`, called `model` in the message).
pub fn table_states(
    (file, model): (&AvlFile, &str),
    (point, deldes): (&OperatingPoint, &[f64]),
    table: &Path,
) -> Result<States, String> {
    let name = table.display();
    let text = std::fs::read(table).map_err(|e| format!("can't read {name}: {e}"))?;
    let rows = volar_aero::sweep::read_table_csv(&String::from_utf8_lossy(&text))
        .map_err(|e| format!("{name}: {e}"))?;
    let with_mach = rows.first().is_some_and(|r| r.mach.is_some());
    let designs: Vec<usize> = rows
        .first()
        .map_or_else(Vec::new, |r| r.designs.iter().map(|(k, _)| k - 1).collect());
    if let Some(k) = designs.iter().find(|&&k| k >= deldes.len()) {
        let n = deldes.len();
        return Err(format!(
            "{name}: it has a column g{}, {model} has {n} design variable{}",
            k + 1,
            if n == 1 { "" } else { "s" }
        ));
    }
    let n = file.control_names().len();
    let (points, deldes) = rows
        .iter()
        .enumerate()
        .map(|(k, r)| {
            if r.delcon.len() != n {
                return Err(format!(
                    "{name}: state {k} has {} control deflection{}, {model} has {n} control{}",
                    r.delcon.len(),
                    if r.delcon.len() == 1 { "" } else { "s" },
                    if n == 1 { "" } else { "s" }
                ));
            }
            let mut p = point.clone();
            p.alpha = r.alpha;
            p.beta = r.beta;
            p.wrot = volar_geom::Vec3::new(r.wrot[0], r.wrot[1], r.wrot[2]);
            p.delcon.clone_from(&r.delcon);
            // T1368: the table's Mach number where it has the column.
            if let Some(m) = r.mach {
                p.mach = m;
            }
            let mut g = deldes.to_vec();
            for &(number, value) in &r.designs {
                g[number - 1] = value;
            }
            Ok((p, g))
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .unzip();
    Ok(States {
        points,
        deldes,
        mach: with_mach,
        designs,
    })
}

/// Each state's strips past Korn's critical Mach number (T1370) and those
/// in the band below theirs (T1375), from the strips' thickness ratios `t`
/// ([`crate::critical::thickness_ratios`]) and the technology factor
/// `kappa`; empty for a state that failed.
#[must_use]
pub fn critical_lists(
    (mesh, t): (&Mesh, &[f64]),
    points: &[OperatingPoint],
    results: &[Result<Solution, SolveError>],
    kappa: f64,
) -> Vec<CriticalLists> {
    points
        .iter()
        .zip(results)
        .map(|(p, r)| {
            r.as_ref().map_or_else(
                |_| CriticalLists::default(),
                |s| {
                    let rows = state_critical_rows(mesh, p, s, t, kappa);
                    let machs: Vec<f64> = rows.iter().map(|r| r.mach).collect();
                    critical_bands(&machs, p.mach)
                },
            )
        })
        .collect()
}

/// The table's rows with `columns`; `critical` is [`critical_lists`]' (read
/// with [`Columns::past_mcr`] only).
#[must_use]
pub fn rows(
    file: &AvlFile,
    states: &States,
    results: &[Result<Solution, SolveError>],
    critical: &[CriticalLists],
    columns: Columns,
) -> Vec<SweepRow> {
    let refs = references(&file.header);
    let axes = AxisOptions::default();
    states
        .points
        .iter()
        .zip(results)
        .enumerate()
        .map(|(k, (p, r))| {
            let mut out = if columns.derivatives {
                row_with_derivatives(p, r, refs, axes)
            } else {
                row(p, r)
            };
            if states.mach {
                out.mach = Some(p.mach);
            }
            let deldes = &states.deldes[k];
            out.designs = states.designs.iter().map(|&g| (g + 1, deldes[g])).collect();
            if let Ok(s) = r {
                if columns.printed_moments {
                    out.printed_moments = Some(printed_moments(p, s, refs, axes));
                }
                if columns.past_mcr {
                    out.past_mcr = critical.get(k).map(|(past, _)| past.len());
                }
            }
            out
        })
        .collect()
}

/// `volar grid --polars` (T1104): each state solved with the section
/// polars' drag and moments (`solve_with_span_polars_clamps`, as `volar
/// solve --polars` solves one), one `Prepared` per Mach number, taken to each
/// reference point (`Prepared::about`, T3632). Returns the solutions in `points`' order, the setups
/// built, every strip whose lookups clamped at any state (what clamped,
/// joined over the states), and each state's own clamped strips (T1172;
/// none for a failed state). The side file's own stops (the strips'
/// spacing) end the whole grid. With `cdw` (T1371), each solved state's
/// wave drag share of CDvis too (`volar_aero::polar::polar_reading`,
/// from the same setup). Every setup has the force options `forces`
/// (T3178), and each state its own design changes (T3379). `progress` is called as
/// `volar_aero::sweep::solve_grid_with` calls it (T2806).
///
/// # Errors
/// The side file's stop.
///
/// # Panics
/// Never: every state is in one group.
pub fn polar_grid(
    file: &AvlFile,
    mesh: &Mesh,
    (points, deldes): (&[OperatingPoint], &[Vec<f64>]),
    span: &volar_aero::polar::SpanPolars,
    reynolds: &[f64],
    (cdw, forces): (bool, volar_aero::ForceOptions),
    progress: &mut dyn FnMut(usize),
) -> Result<PolarGrid, volar_aero::polar::PolarSolveError> {
    use rayon::prelude::*;
    use volar_aero::polar::{PolarSolveError, polar_reading, solve_with_span_polars_clamps};
    let key = |p: &OperatingPoint| (p.mach.to_bits(), p.xyz_ref.map(f64::to_bits));
    let mut groups: Vec<GridGroup> = Vec::new();
    for (k, p) in points.iter().enumerate() {
        match groups.iter_mut().find(|(g, _)| *g == key(p)) {
            Some((_, members)) => members.push(k),
            None => groups.push((key(p), vec![k])),
        }
    }
    // The groups of one Mach number one after the other: they share its matrices.
    let mut machs: Vec<u64> = Vec::new();
    for ((mach, _), _) in &groups {
        if !machs.contains(mach) {
            machs.push(*mach);
        }
    }
    groups.sort_by_key(|((mach, _), _)| machs.iter().position(|m| m == mach));
    type Setup = Result<volar_aero::Prepared, SolveError>;
    let mut last: Option<(u64, Setup)> = None;
    type Solved = Result<Solution, SolveError>;
    let mut results: Vec<Option<Solved>> = (0..points.len()).map(|_| None).collect();
    let mut solved: Vec<(usize, PolarState)> = Vec::with_capacity(points.len());
    let batch = rayon::current_num_threads().max(1);
    // A thread's worth of setups at a time, then their states.
    for some in groups.chunks(batch) {
        let mut bases: Vec<(u64, Setup)> = (last.take().into_iter())
            .filter(|(mach, _)| *mach == some[0].0.0)
            .collect();
        let mut new: Vec<&GridGroup> = Vec::new();
        for g in some {
            let mach = g.0.0;
            if bases.iter().all(|b| b.0 != mach) && new.iter().all(|n| n.0.0 != mach) {
                new.push(g);
            }
        }
        bases.par_extend(new.par_iter().map(|((mach, _), members)| {
            let first = &points[members[0]];
            let p = volar_aero::Prepared::new(file, mesh, first.mach, first.xyz_ref, first.xyz_ref);
            (*mach, p.map(|p| p.with_force_options(forces)))
        }));
        let setups: Vec<Setup> = some
            .par_iter()
            .map(|((mach, _), members)| {
                let at = points[members[0]].xyz_ref;
                let base = bases.iter().find(|b| b.0 == *mach).expect("just built");
                let base = base.1.as_ref().map_err(Clone::clone)?;
                if base.is_at(base.mach(), at) {
                    return Ok(base.clone());
                }
                base.about(file, mesh, at, at)
            })
            .collect();
        last = bases.pop();
        let states: Vec<_> = setups
            .iter()
            .zip(some)
            .flat_map(|(prep, (_, members))| members.iter().map(move |&k| (prep, k)))
            .collect();
        for states in states.chunks(batch) {
            solved.par_extend(states.par_iter().map(|&(prep, k)| {
                let r = prep
                    .as_ref()
                    .map_err(|e| PolarSolveError::Solve(e.clone()))
                    .and_then(|prep| {
                        let (point, deldes) = (&points[k], &deldes[k]);
                        let (s, c) = solve_with_span_polars_clamps(
                            prep,
                            file,
                            mesh,
                            point,
                            deldes,
                            Some(span),
                            reynolds,
                        )?;
                        let share = if cdw {
                            polar_reading(forces, file, mesh, point, &s, span, reynolds)?.wave_share
                        } else {
                            None
                        };
                        Ok((s, c, share))
                    });
                (k, r)
            }));
            progress(solved.len());
        }
    }
    let mut clamped: Vec<(usize, volar_aero::polar::Clamped)> = Vec::new();
    let mut each: Vec<StripClamps> = vec![Vec::new(); points.len()];
    let mut shares: Vec<Option<f64>> = vec![None; points.len()];
    for (k, r) in solved {
        let r = match r {
            Err(PolarSolveError::Solve(e)) => Err(e),
            Err(e) => return Err(e),
            Ok(r) => Ok(r),
        };
        if let Ok((_, clamps, _)) = &r {
            for &(strip, c) in clamps {
                match clamped.iter_mut().find(|(s, _)| *s == strip) {
                    Some((_, all)) => {
                        all.cl |= c.cl;
                        all.reynolds |= c.reynolds;
                        all.mach |= c.mach;
                    }
                    None => clamped.push((strip, c)),
                }
            }
        }
        results[k] = Some(r.map(|(s, c, share)| {
            each[k] = c;
            shares[k] = share;
            s
        }));
    }
    clamped.sort_by_key(|&(s, _)| s);
    let results = results
        .into_iter()
        .map(|r| r.expect("every state solved"))
        .collect();
    Ok((results, machs.len(), clamped, each, shares))
}

/// What [`polar_grid`] returns: the states' solutions, the setups built
/// and the clamped strips, joined and per state, and each state's wave
/// drag share of CDvis (T1371; `None` unless asked for and solved).
pub type PolarGrid = (
    Vec<Result<Solution, SolveError>>,
    usize,
    StripClamps,
    Vec<StripClamps>,
    Vec<Option<f64>>,
);
/// A setup's key in [`polar_grid`] (Mach number and reference point
/// bits) and the states it serves.
type GridGroup = ((u64, [u64; 3]), Vec<usize>);
/// One state of [`polar_grid`]: its solution, clamped strips and wave
/// drag share.
type PolarState = Result<(Solution, StripClamps, Option<f64>), volar_aero::polar::PolarSolveError>;
