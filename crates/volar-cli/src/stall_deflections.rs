//! `volar stall --control NAME=LIST` with several deflections (T3049): the
//! largest lift and where stall starts at each, as a table with a row per
//! deflection. Each deflection is a [`StallTable`] of its own, so a row holds
//! what a run with that one deflection prints. The same over places of the
//! center of gravity, `volar stall --cg LIST` (T3455).

use std::fmt::Write as _;

use rayon::prelude::*;
use serde_json::{Value, json};
use volar_geom::mesh::Mesh;

use crate::modes_json::number;
use crate::stall_table::{StallTable, csv_cell};

/// The columns after the control's, those between them only where a row has a
/// first peak (T3474), with `--refine` (T3487), with a stall upside down (T3561)
/// or with a control's stops (T3483).
const HEADER: [&str; 8] = [
    "CLmax,alpha_CLmax,",
    "first_peak,alpha_first_peak,",
    "refined,alpha_refined,",
    "CLmin,alpha_CLmin,",
    "refined_least,alpha_refined_least,",
    "CLmax_stops,alpha_CLmax_stops,",
    "refined_stops,alpha_refined_stops,",
    "alpha_stall,strip,failed,message",
];

/// The first column of a table over places of the center of gravity.
pub const PLACE: &str = "X_cg";

/// The sweeps of one control's deflections, or of the center of gravity's
/// places.
#[derive(Debug, Clone)]
pub struct StallDeflections {
    /// The control's name, or [`PLACE`].
    pub control: String,
    /// Whether the rows are places of the center of gravity (T3455).
    pub places: bool,
    /// The deflections (degrees), or the places (in the file's lengths), in the
    /// order given.
    pub deflections: Vec<f64>,
    /// Each deflection's sweep; the message of one outside a flap table, or of
    /// a place whose run case does not trim.
    pub tables: Vec<Result<StallTable, String>>,
}

/// A deflection's row (T3052).
#[derive(Debug, Clone, PartialEq)]
pub struct DeflectionRow {
    /// The largest lift coefficient and its angle (degrees), with a solution.
    pub clmax: Option<(f64, f64)>,
    /// The peak before it at the stall itself, with its angle (degrees), where
    /// the lift climbs past that again (T3474).
    pub first_peak: Option<(f64, f64)>,
    /// The first of these peaks in steps of 0.05 degrees (T3487), with its
    /// angle (degrees); `None` without `--refine`.
    pub refined: Option<(f64, f64)>,
    /// The least lift of a wing that stalls upside down (T3561), with its angle
    /// (degrees); `None` for one that does not.
    pub clmin: Option<(f64, f64)>,
    /// That lift in steps of 0.05 degrees; `None` without `--refine` as well.
    pub refined_least: Option<(f64, f64)>,
    /// The largest lift that the control of `--cm-zero` holds between its
    /// stops (T3483), with its angle (degrees); `None` without stops, or where
    /// it holds the moment between them at no angle.
    pub within_stops: Option<(f64, f64)>,
    /// That lift in fine steps (T3491), with its angle (degrees); `None`
    /// without `--refine` as well.
    pub refined_stops: Option<(f64, f64)>,
    /// The angle (degrees) where stall starts and its strip, from 1.
    pub start: Option<(f64, usize)>,
    /// How many states did not solve; `None` for a deflection outside a flap
    /// table.
    pub failed: Option<usize>,
    /// At which angles and why, or why there is no row.
    pub message: Option<String>,
}

/// The angles of `alphas` (degrees) without a solution, and the first one's
/// reason, or `None` when every state solved.
fn unsolved(table: &StallTable, alphas: &[f64]) -> Option<String> {
    let failures = table.sweep.points.iter().zip(alphas);
    let failures: Vec<(f64, String)> = failures
        .filter_map(|(p, a)| Some((*a, p.solution.as_ref().err()?.to_string())))
        .collect();
    let (_, why) = failures.first()?;
    let angles: Vec<String> = failures.iter().map(|(a, _)| a.to_string()).collect();
    Some(format!("no solution at alpha {}: {why}", angles.join(", ")))
}

impl StallDeflections {
    /// The sweeps `one` gives at each of `deflections` (degrees) of
    /// `control`, side by side.
    #[must_use]
    pub fn sweep(
        control: &str,
        deflections: &[f64],
        one: impl Fn(f64) -> Result<StallTable, String> + Sync,
    ) -> Self {
        Self {
            control: control.to_string(),
            places: false,
            deflections: deflections.to_vec(),
            tables: deflections.par_iter().map(|d| one(*d)).collect(),
        }
    }

    /// The sweeps `one` gives with the center of gravity at each of `places`,
    /// by its number from 0.
    #[must_use]
    pub fn over_places(
        places: &[f64],
        one: impl Fn(usize) -> Result<StallTable, String> + Send + Sync,
    ) -> Self {
        Self {
            control: PLACE.to_string(),
            places: true,
            deflections: places.to_vec(),
            tables: (0..places.len()).into_par_iter().map(one).collect(),
        }
    }

    /// Each deflection's row, for the angles `alphas` (degrees).
    #[must_use]
    pub fn rows(&self, alphas: &[f64]) -> Vec<DeflectionRow> {
        let rows = self.tables.iter().map(|table| match table {
            Ok(t) => DeflectionRow {
                clmax: t.clmax.map(|(cl, a)| (cl, a.to_degrees())),
                first_peak: t.first_peak.map(|(cl, a)| (cl, a.to_degrees())),
                refined: t.refined.map(|r| (r.cl.0, r.cl.1.to_degrees())),
                clmin: (t.clmin())
                    .and_then(|k| Some((t.cl[k]?, t.sweep.points[k].alpha.to_degrees()))),
                refined_least: t.refined_least.map(|r| (r.cl.0, r.cl.1.to_degrees())),
                within_stops: (t.within_stops().flatten())
                    .map(|w| (w.clmax.0, w.clmax.1.to_degrees())),
                refined_stops: (t.trimmed.as_ref().and_then(|t| t.refined))
                    .map(|r| (r.cl.0, r.cl.1.to_degrees())),
                start: t.start().map(|(a, i)| (a.to_degrees(), i + 1)),
                failed: Some(t.failed()),
                message: unsolved(t, alphas),
            },
            Err(e) => DeflectionRow {
                clmax: None,
                first_peak: None,
                refined: None,
                clmin: None,
                refined_least: None,
                within_stops: None,
                refined_stops: None,
                start: None,
                failed: None,
                message: Some(e.clone()),
            },
        });
        rows.collect()
    }

    /// Whether every state of every deflection solved.
    #[must_use]
    pub fn solved(&self) -> bool {
        let mut tables = self.tables.iter();
        tables.all(|t| t.as_ref().is_ok_and(|t| t.failed() == 0))
    }

    /// The table: a row per deflection with the largest lift coefficient,
    /// its angle, the angle where stall starts and the strip (from 1) it
    /// starts on (both empty when no strip stalls), how many states of
    /// `alphas` (degrees) did not solve, and at which angles and why. A
    /// deflection outside a flap table has only its message. Where the lift of
    /// some row climbs again past its peak at the stall, that peak and its
    /// angle come after the largest lift's (T3474), and the refined one after
    /// these where some row has one (T3487). Where some wing stalls upside down
    /// its least lift is next, and its refined one (T3561). With the stops of the control that
    /// holds the moment, the largest lift that it holds between them is next
    /// (T3483), and then the refined one where some row has one (T3494).
    #[must_use]
    pub fn csv(&self, alphas: &[f64]) -> String {
        use volar_io::text::csv_number;
        let rows = self.rows(alphas);
        let peaks = rows.iter().any(|r| r.first_peak.is_some());
        let refine = rows.iter().any(|r| r.refined.is_some());
        let down = rows.iter().any(|r| r.clmin.is_some());
        let finer_down = rows.iter().any(|r| r.refined_least.is_some());
        let mut tables = self.tables.iter().flatten();
        let stopped = tables.any(|t| t.within_stops().is_some());
        let finer = rows.iter().any(|r| r.refined_stops.is_some());
        let [
            largest,
            first,
            refined,
            least,
            refined_least,
            stops,
            refined_stops,
            rest,
        ] = HEADER;
        let first = if peaks { first } else { "" };
        let refined = if refine { refined } else { "" };
        let least = if down { least } else { "" };
        let refined_least = if finer_down { refined_least } else { "" };
        let stops = if stopped { stops } else { "" };
        let refined_stops = if finer { refined_stops } else { "" };
        let name = csv_cell(&self.control);
        let start = format!("{name},{largest}{first}{refined}{least}{refined_least}");
        let mut out = format!("{start}{stops}{refined_stops}{rest}\n");
        for (deflection, row) in self.deflections.iter().zip(rows) {
            let deflection = csv_number(*deflection);
            let cells = |(cl, at): (f64, f64)| (csv_number(cl), csv_number(at));
            let (cl, at) = row.clmax.map(cells).unwrap_or_default();
            let two = |shown: bool, found: Option<(f64, f64)>| match found {
                _ if !shown => String::new(),
                Some((cl, at)) => format!("{},{},", csv_number(cl), csv_number(at)),
                None => ",,".to_string(),
            };
            let first = two(peaks, row.first_peak)
                + &two(refine, row.refined)
                + &two(down, row.clmin)
                + &two(finer_down, row.refined_least)
                + &two(stopped, row.within_stops)
                + &two(finer, row.refined_stops);
            let cells = |(at, strip): (f64, usize)| (csv_number(at), strip.to_string());
            let (start, strip) = row.start.map(cells).unwrap_or_default();
            let failed = row.failed.map(|n| n.to_string()).unwrap_or_default();
            let message = csv_cell(&row.message.unwrap_or_default());
            let _ = writeln!(
                out,
                "{deflection},{cl},{at},{first}{start},{strip},{failed},{message}"
            );
        }
        out
    }

    /// A line per deflection for stderr, and one more for each with states
    /// that did not solve.
    #[must_use]
    pub fn summary(&self, mesh: &Mesh, alphas: &[f64]) -> Vec<String> {
        let mut out = Vec::new();
        for (deflection, table) in self.deflections.iter().zip(&self.tables) {
            let at = self.at(*deflection);
            match table {
                Ok(t) => {
                    out.push(format!("{at}: {}", t.summary(mesh).join("; ")));
                    out.extend(t.at_cl_lines().map(|line| format!("{at}: {line}")));
                    out.extend(unsolved(t, alphas).map(|e| format!("{at}: {e}")));
                }
                Err(e) => out.push(format!("{at}: {e}")),
            }
        }
        out
    }

    /// The control and `deflection` for a reader: `flap 10 deg`, or the place:
    /// `X_cg 0.3`.
    #[must_use]
    pub fn at(&self, deflection: f64) -> String {
        let unit = if self.places { "" } else { " deg" };
        format!("{} {deflection}{unit}", self.control)
    }

    /// The warnings of the deflections' own `notes`: one that every
    /// deflection has once, else each with its deflection.
    #[must_use]
    pub fn notes(&self, notes: impl Fn(&StallTable) -> Option<String>) -> Vec<String> {
        let all: Vec<(f64, Option<String>)> = self
            .deflections
            .iter()
            .zip(&self.tables)
            .filter_map(|(d, t)| Some((*d, notes(t.as_ref().ok()?))))
            .collect();
        match &all[..] {
            [(_, first), rest @ ..] if rest.iter().all(|(_, note)| note == first) => {
                first.iter().cloned().collect()
            }
            _ => all
                .into_iter()
                .filter_map(|(d, note)| Some(format!("{}: {}", self.at(d), note?)))
                .collect(),
        }
    }

    /// [`StallTable::bare_flap_note`] once for all, as the row at 0 has none.
    #[must_use]
    pub fn bare_flap_note(&self) -> Option<String> {
        let tables = self.tables.iter().filter_map(|t| t.as_ref().ok());
        let most = tables.max_by_key(|t| t.bare_flaps.len())?;
        most.bare_flap_note()
    }

    /// The notes `of` gives of each deflection's table at its largest lift.
    #[must_use]
    pub fn notes_at_clmax(&self, of: impl Fn(&StallTable) -> Vec<String>) -> Vec<String> {
        let mut out = Vec::new();
        for (deflection, table) in self.deflections.iter().zip(&self.tables) {
            let at = self.at(*deflection);
            let notes = table.as_ref().map_or_else(|_| Vec::new(), &of);
            out.extend(
                notes
                    .iter()
                    .map(|n| format!("{at}: at the largest CL, {n}")),
            );
        }
        out
    }

    /// The table's parts of the JSON: `control` and `deflections`, each with
    /// its `deflection`, the `points`, `CLmax` and `onset` of its sweep
    /// ([`StallTable::json`]) and the `message` of one outside a flap table
    /// (whose `points` are empty); over places `places`, each with its `X_cg`.
    #[must_use]
    pub fn json(&self, mesh: &Mesh, alphas: &[f64]) -> Value {
        let rows = self.deflections.iter().zip(&self.tables).map(|(d, table)| {
            let mut row = match table {
                Ok(t) => t.json(mesh, alphas),
                Err(_) => json!({"points": [], "CLmax": null, "onset": null}),
            };
            row[if self.places { PLACE } else { "deflection" }] = number(*d);
            row["message"] = json!(table.as_ref().err());
            row
        });
        let rows: Vec<Value> = rows.collect();
        match self.places {
            true => json!({"places": rows}),
            false => json!({"control": self.control, "deflections": rows}),
        }
    }
}
