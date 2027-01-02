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
use crate::stall_table::{RefinedGlide, StallTable, csv_cell};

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

/// The columns of the glides with `--induced-drag` (T3992), each after
/// the others but the last ones where a row has it: the best `CL/CD`, the same
/// in steps of 0.05 degrees with `--refine`, and with a weight the least sink
/// rate and that one in fine steps, each with its angle (degrees) in the
/// column `alpha_NAME`.
pub const GLIDES: [&str; 4] = ["best_glide", "refined_glide", "least_sink", "refined_sink"];

/// The [`GLIDES`] of the table `t` at the angles `alphas` (degrees).
fn glides_of(t: &StallTable, alphas: &[f64]) -> [Option<(f64, f64)>; 4] {
    let sinks = |r: &RefinedGlide| Some(t.glide_speed(r.cl, r.best.0)?.1);
    [
        t.best_glide().map(|(k, glide, _)| (glide, alphas[k])),
        t.refined_glide.map(|r| (r.best.0, r.best.1.to_degrees())),
        t.least_sink()
            .map(|least| (least.sink, alphas[least.state])),
        (t.refined_sink).and_then(|r| Some((sinks(&r)?, r.best.1.to_degrees()))),
    ]
}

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
    /// The glides of [`GLIDES`] (T3992).
    pub glides: [Option<(f64, f64)>; 4],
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
                glides: glides_of(t, alphas),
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
                glides: [None; 4],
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
    /// (T3483), and then the refined one where some row has one (T3494). With
    /// the induced drag the best glide and the least sink rate are last before
    /// the start of stall (T3992).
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
        let glides: [bool; 4] = std::array::from_fn(|k| rows.iter().any(|r| r.glides[k].is_some()));
        let glide_names: String = (GLIDES.iter().zip(glides))
            .filter(|(_, shown)| *shown)
            .map(|(name, _)| format!("{name},alpha_{name},"))
            .collect();
        let name = csv_cell(&self.control);
        let start = format!("{name},{largest}{first}{refined}{least}{refined_least}");
        let mut out = format!("{start}{stops}{refined_stops}{glide_names}{rest}\n");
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
                + &two(finer, row.refined_stops)
                + &(row.glides.iter().zip(glides))
                    .map(|(found, shown)| two(shown, *found))
                    .collect::<String>();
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
                    let same = t.left_out_line();
                    let glides = t.glide_lines().into_iter();
                    let glides = glides.filter(|line| Some(line) != same.as_ref());
                    out.extend(glides.map(|line| format!("{at}: {line}")));
                    let rolls = t.reversal_lines().into_iter().chain(t.spin_summary());
                    out.extend(rolls.map(|line| format!("{at}: {line}")));
                    out.extend(unsolved(t, alphas).map(|e| format!("{at}: {e}")));
                }
                Err(e) => out.push(format!("{at}: {e}")),
            }
        }
        // The one run case's (T3978), once for all rows.
        let mut glides = self.tables.iter().flatten();
        let glides = glides.find(|t| t.best_glide().is_some());
        out.extend(glides.and_then(StallTable::left_out_line));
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

    /// [`crate::stall_table::other_speed_note`] of all the tables in one.
    #[must_use]
    pub fn other_speed_note(&self, velocity: f64, option: &str) -> Option<String> {
        let tables = self.tables.iter().filter_map(|t| t.as_ref().ok());
        crate::stall_table::other_speed_note(tables, velocity, option)
    }

    /// [`crate::stall_table::own_mach_note`] of all the tables in one.
    #[must_use]
    pub fn own_mach_note(&self, mach: f64) -> Option<String> {
        let tables = self.tables.iter().filter_map(|t| t.as_ref().ok());
        crate::stall_table::own_mach_note(tables, mach)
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
