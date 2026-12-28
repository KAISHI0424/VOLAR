//! The table of `volar sweep FILE --sensitivities PATH,...` (T1558) and its
//! JSON (T2604), shared by the program and the Python module's
//! `volar.sensitivities` (T2616).

use std::path::Path;

use serde_json::{Map, Value, json};
use volar_aero::exec::AxisOptions;
use volar_aero::geomsens::TrimmedSensitivity;
use volar_aero::sweep::{
    RunSweepError, base_sensitivities, checked_sweep_file, doubled_sensitivities,
    pick_sensitivity_columns, sort_sensitivities,
};

/// Which part of the table is wanted.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// `--tol`: the error bounds' tolerance.
    pub tol: Option<f64>,
    /// `--columns` (T2609): only these outputs; every one when empty.
    pub columns: Vec<String>,
    /// `--sort` (T2613): the strongest path by this output first.
    pub sort: Option<String>,
    /// `--top` (T2613): only so many of the sorted rows.
    pub top: Option<usize>,
    /// `--fast` and `--exact` (T3387): whether a path that moves few of the
    /// vortices is solved from the base model's factors; `None` leaves it
    /// to the sweep file's `fast` key, and without one it is on.
    pub fast: Option<bool>,
    /// `--doubled` (T3398): each path also at twice the vortex counts.
    pub doubled: bool,
}

/// The table, one row per path.
#[derive(Debug, Clone)]
pub struct Table {
    /// The outputs' names.
    pub columns: Vec<String>,
    /// The rows, their derivatives and bounds in the columns' order.
    pub rows: Vec<TrimmedSensitivity>,
    /// With [`Options::doubled`], each of `rows`' path at twice the vortex
    /// counts.
    pub doubled: Option<Vec<TrimmedSensitivity>>,
    /// How many of the paths asked for failed (in either table), and how
    /// many there were (`top` leaves rows out, not these counts).
    pub failed: usize,
    pub total: usize,
    /// How they were solved: [`Options::fast`] or what the file says.
    pub fast: bool,
}

/// What was refused, each with its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The sweep file or its model.
    Sweep(String),
    /// A path, or the tolerance.
    Paths(String),
    /// [`Options::sort`].
    Sort(String),
    /// [`Options::columns`].
    Columns(String),
}

/// The sensitivities of the sweep file at `path`'s base run case to the
/// model paths `paths` ([`base_sensitivities`]). A wrong column name is
/// refused before any solve.
///
/// # Errors
/// [`Refused`].
pub fn table(path: &Path, paths: &[String], o: &Options) -> Result<Table, Refused> {
    let axes = AxisOptions::default();
    // A file that is refused is refused below.
    let key = || checked_sweep_file(path).ok().and_then(|c| c.0.fast);
    let fast = o.fast.or_else(key).unwrap_or(true);
    // Sorted by a column that need not be printed.
    let arrange = |columns: Vec<String>, rows| {
        let rows = match &o.sort {
            Some(by) => sort_sensitivities(&columns, rows, by, o.top)
                .map_err(|e| Refused::Sort(e.to_string()))?,
            None => rows,
        };
        if o.columns.is_empty() {
            return Ok((columns, rows));
        }
        pick_sensitivity_columns(&columns, rows, &o.columns)
            .map_err(|e| Refused::Columns(e.to_string()))
    };
    // Without paths only the columns.
    if (o.sort.is_some() || !o.columns.is_empty())
        && let Ok((columns, rows)) = base_sensitivities(path, &[], o.tol, axes, fast)
    {
        arrange(columns, rows)?;
    }
    let refused = |e| match e {
        RunSweepError::Sensitivity(_) => Refused::Paths(e.to_string()),
        e => Refused::Sweep(e.to_string()),
    };
    // First: too many chordwise vortices are refused before any solve.
    let twice = if o.doubled {
        let (all, rows) = doubled_sensitivities(path, paths, o.tol, axes, fast).map_err(refused)?;
        Some(if o.columns.is_empty() {
            rows
        } else {
            let picked = pick_sensitivity_columns(&all, rows, &o.columns);
            picked.map_err(|e| Refused::Columns(e.to_string()))?.1
        })
    } else {
        None
    };
    let (columns, rows) = base_sensitivities(path, paths, o.tol, axes, fast).map_err(refused)?;
    let total = rows.len();
    let bad = |r: &TrimmedSensitivity| r.derivatives.is_err();
    let failed = (0..total)
        .filter(|&k| bad(&rows[k]) || twice.as_ref().is_some_and(|t| bad(&t[k])))
        .count();
    let (columns, rows) = arrange(columns, rows)?;
    // In the rows' order.
    let doubled = twice.map(|t| {
        let of = |r: &TrimmedSensitivity| t.iter().find(|d| d.path == r.path);
        let same = rows.iter().map(|r| of(r).expect("the same paths").clone());
        same.collect()
    });
    Ok(Table {
        columns,
        rows,
        doubled,
        failed,
        total,
        fast,
    })
}

/// `table` as one JSON object (docs/schema/sweep-sensitivities.schema.json);
/// `path` is the sweep file it came from.
#[must_use]
pub fn table_json(path: &Path, table: &Table) -> Value {
    let case = checked_sweep_file(path).map_or(1, |c| c.0.case.unwrap_or(1));
    // By column name; NaN is null.
    let by_name = |v: &[f64]| -> Map<String, Value> {
        let pairs = table.columns.iter().zip(v);
        pairs.map(|(c, x)| (c.clone(), json!(x))).collect()
    };
    let paths: Vec<Value> = table
        .rows
        .iter()
        .enumerate()
        .map(|(n, r)| {
            let d = r.derivatives.as_ref().ok();
            let mut row = json!({
                "path": r.path,
                "value": r.value,
                "step": r.step,
                "derivatives": d.map(|d| by_name(d)),
                "bounds": d.map(|_| by_name(&r.error)),
                "relative_error": d.map(|_| r.relative_error),
                "error": r.derivatives.as_ref().err(),
            });
            if let Some(r) = table.doubled.as_ref().map(|t| &t[n]) {
                let d = r.derivatives.as_ref().ok();
                row["doubled"] = json!({
                    "step": r.step,
                    "derivatives": d.map(|d| by_name(d)),
                    "bounds": d.map(|_| by_name(&r.error)),
                    "relative_error": d.map(|_| r.relative_error),
                    "error": r.derivatives.as_ref().err(),
                });
            }
            row
        })
        .collect();
    json!({"case": case, "columns": table.columns, "fast": table.fast, "paths": paths})
}
