//! `volar locus FILE.avl` (task T882): the root locus of a run case (a
//! VOLAR addition): the eigenvalues of SYSMAT's system about the case
//! trimmed as AVL's session does (as `volar modes` builds it) over a sweep
//! of the flight speed (at the case's density or in level flight), of
//! the mass, of a damper's gain or of the place of the center of gravity, as `volar_dyn::locus::locus_table` writes them.

use std::path::Path;
use std::process::ExitCode;

use volar_cli::cli::CaseArg;
use volar_cli::dynamics::{
    LagModel, NO_APPARENT_MASS, Outcome, X_CG, moved_by_cores, session_systems_model,
};
use volar_cli::locus_rows::{
    GainSweep, Swept, add_levels_json, cg_crossings, cg_level_changes, cg_locus_rows, cg_meetings,
    crossings_json, eig_file, level_changes_json, level_changes_text, levels_text, locus_rows,
    meetings_json, own_modes_text, sweep_crossings, sweep_level_changes, sweep_meetings,
    trimmed_locus_rows, trims_json,
};
use volar_cli::names::no_control;
use volar_dyn::eigen::NRMAX;
use volar_dyn::locus::{crossings_text, locus_table};
use volar_dyn::meetings::meetings_text;
use volar_dyn::response::CSV_HEADER;
use volar_io::case::RunFile;

use crate::modes::{load_with_run, wanted_cases};

/// What to sweep, as asked for.
pub enum Asked {
    /// The speed or the mass.
    Of(Swept),
    /// The place of the center of gravity, the case trimmed again at each
    /// (T3287).
    Cg(Vec<f64>),
    /// The gain of the loop from a state, by its row, to a control, by its
    /// name in the `.avl` file (T3174), with a washout filter of so many
    /// seconds in it (T3344) and a servo's lag (T3362).
    Gain {
        control: String,
        state: usize,
        gains: Vec<f64>,
        degrees: bool,
        washout: Option<f64>,
        servo: Option<f64>,
    },
}

/// Runs `volar locus`: the table on stdout, warnings and errors on stderr.
/// Exit code 1 when the files can't be read, the run case doesn't exist
/// or gets no system, or a row of the sweep gets no eigenvalues.
///
/// With `approximate` (task T949) each row's system is APPMAT's (Etkin's
/// approximate expressions, the MODE menu's `C`; the residuals SYSMAT
/// gives at the case kept) instead of SYSMAT's. With `rate_terms` (task
/// T1109) each row's system also has the alpha-dot and beta-dot terms of
/// the case's trimmed state (`volar_dyn::lagterms::with_rate_terms` with
/// that row's inputs). With `trim_each` (T1297) each row is trimmed again
/// with the polars, at its own speed and density. A sweep of the center of
/// gravity (T3287) trims each row again always. With `crossings` (T3292)
/// the values at which a mode turns unstable or stable are under the table,
/// and with `levels` (T3299) each mode's MIL-F-8785C level along the sweep;
/// with both (T3338) the values at which a mode changes it.
#[allow(clippy::too_many_arguments)]
pub fn run(
    (path, run): (&Path, Option<&Path>),
    case: usize,
    asked: Asked,
    (approximate, rate_terms, lag): (bool, bool, &LagModel),
    (polars, karman_tsien, wave_drag, kappa): (Option<&Path>, bool, Option<f64>, Option<f64>),
    (trim_each, crossings, levels): (bool, bool, Option<volar_cli::cli::Levels>),
    (designs, forces): (&[(String, f64)], volar_aero::ForceOptions),
    (quiet, json, output): (bool, bool, Option<(&Path, bool)>),
    eig: Option<(&Path, bool)>,
) -> ExitCode {
    let fail = |msg: String| {
        volar_cli::tell_line!("volar locus: {msg}");
        ExitCode::FAILURE
    };
    // T1523: an existing --output file is refused before any work; T3141:
    // so is an existing --eig file.
    if let Some(msg) =
        crate::solve::refuse_existing(output).or_else(|| crate::solve::refuse_existing(eig))
    {
        return fail(msg);
    }
    let mut loaded = match load_with_run(path, run, quiet, "locus") {
        Ok(l) => l,
        Err(code) => return code,
    };
    let n = match &loaded.run {
        RunFile::Read { tables, .. } => tables.nrun,
        _ => 0,
    };
    if let Err(msg) = wanted_cases(CaseArg::One(case), n, &loaded.run_name) {
        return fail(msg);
    }
    // T3322: what the case leaves out, less a swept center of gravity.
    let swept_cg = match asked {
        Asked::Cg(_) => Some(volar_io::run::tables::Parameter::XCg),
        _ => None,
    };
    crate::solve::left_out_notes(
        Path::new(&loaded.run_name),
        &loaded.file,
        &CaseArg::One(case),
        swept_cg.as_slice(),
        quiet,
    );
    // T3030: the design variables' values.
    match crate::polars::design_values(&loaded.file, path, designs) {
        Ok(d) => loaded.designs = d,
        Err(msg) => return fail(msg),
    }
    // T3177: OPER's force options.
    loaded.forces = forces;
    if !quiet {
        volar_cli::force_options::note("volar locus", forces);
    }
    let places = match &asked {
        Asked::Cg(places) => places.clone(),
        _ => Vec::new(),
    };
    let swept = match asked {
        Asked::Of(swept) => Some(swept),
        Asked::Cg(_) => None,
        Asked::Gain {
            control,
            state,
            gains,
            degrees,
            washout,
            servo,
        } => {
            let controls = loaded.file.control_names();
            let Some(column) = controls.iter().position(|c| *c == control) else {
                return fail(no_control(&path.display().to_string(), &control, &controls));
            };
            Some(Swept::Gain(GainSweep {
                control: column,
                state,
                gains,
                degrees,
                washout,
                servo,
            }))
        }
    };
    let swept = swept.as_ref();
    if let LagModel::Named(names) = lag
        && let Err(e) =
            volar_cli::names::lag_pairs(&path.display().to_string(), &loaded.mesh, names)
    {
        return fail(format!("--lag-pairs: {e}"));
    }
    // T1117: with --polars the case is trimmed with the section polars
    // from a fresh session, as `volar modes --polars` does; the rows are
    // SYSMAT's at that state with each row's speed or mass.
    let mut used = None;
    let outcomes = match polars {
        Some(side) => match crate::solve::read_polars_kt(side, &loaded.file, path, karman_tsien)
            .and_then(|p| {
                crate::solve::with_wave_drag(p, &loaded.file, &loaded.mesh, path, wave_drag)
            }) {
            Ok(p) => {
                // T1511: the polars that roll and yaw a symmetric airplane.
                if !quiet {
                    crate::solve::warn_polars(
                        "volar locus",
                        side,
                        &p.span,
                        &p.doubts,
                        &loaded.file,
                    );
                }
                let o = volar_cli::dynamics::polar_systems(&loaded, &[case], (&p.span, p.scales));
                // T1384: the trimmed cases' critical Mach lines.
                if let Ok(o) = &o
                    && let Err(msg) = crate::solve::warn_dynamics_critical(
                        "volar locus",
                        (&loaded.file, &loaded.mesh, path),
                        o,
                        &p,
                        kappa,
                    )
                {
                    return fail(msg);
                }
                used = Some(p);
                o
            }
            Err(msg) => return fail(msg),
        },
        None => session_systems_model(&loaded, &[case], false, rate_terms, lag),
    };
    let outcomes = match outcomes {
        Ok(o) => o,
        Err(msg) => return fail(msg),
    };
    // T3755: how far a wake's vortex cores move the neutral point, said below.
    let span = used.as_ref().map(|p| (&p.span, p.scales));
    let told = !quiet || json;
    let moved = told.then(|| moved_by_cores(&loaded, &outcomes, span));
    let moved = moved.flatten();
    let (cs, critical) = match outcomes.into_iter().next() {
        Some((_, Outcome::System(cs))) => {
            // T1393: with --karman-tsien, the strips past Korn's critical
            // Mach and near it at the trimmed state, for `--json`.
            let critical = if json && karman_tsien {
                let kappa =
                    wave_drag.unwrap_or(kappa.unwrap_or(volar_aero::compress::KAPPA_CONVENTIONAL));
                match crate::solve::case_critical_lists(
                    (&loaded.file, &loaded.mesh, path),
                    &cs,
                    kappa,
                ) {
                    Ok(c) => c,
                    Err(msg) => return fail(msg),
                }
            } else {
                None
            };
            (cs, critical)
        }
        Some((_, Outcome::Skipped(lines))) => {
            for l in &lines {
                volar_cli::tell_line!("volar locus: {l}");
            }
            return ExitCode::FAILURE;
        }
        None => return fail(format!("run case {case} got no system")),
    };
    // T3138: as `volar modes` says it.
    let no_apparent_mass = loaded.no_apparent_mass(approximate);
    if no_apparent_mass && !quiet {
        volar_cli::tell_line!("volar locus: {}: {NO_APPARENT_MASS}", path.display());
    }
    if let (Some(note), false) = (cs.zero_note(), quiet) {
        volar_cli::tell_line!(
            "volar locus: run case {case} of {}: {note}",
            loaded.run_name
        );
    }
    if let (Some(m), false) = (&moved, quiet) {
        volar_cli::tell_line!(
            "volar locus: run case {case} of {}: {}",
            loaded.run_name,
            m.note()
        );
    }
    if let Some(Swept::Gain(s)) = swept
        && !s.is_loop(&cs.system)
    {
        return fail(format!(
            "{}: the control {:?} does not move {}, so there is no loop",
            path.display(),
            loaded.file.control_names()[s.control],
            CSV_HEADER[1 + s.state]
        ));
    }
    let label = swept.map_or(X_CG, Swept::label);
    let row_polars = used.as_ref().filter(|_| trim_each || swept.is_none());
    let span = row_polars.map(|p| (&p.span, p.scales));
    let rows = match (swept, span) {
        (None, span) => {
            let system = (approximate, rate_terms, lag);
            cg_locus_rows(&loaded, case, &places, system, span)
        }
        (Some(swept), Some(span)) => trimmed_locus_rows(&loaded, &cs, swept, span),
        (Some(swept), None) => {
            locus_rows(&cs, &loaded.run_name, swept, approximate).map(|rows| (rows, Vec::new()))
        }
    };
    let (rows, trims) = match rows {
        Ok(rows) => rows,
        Err(msg) => return fail(msg),
    };
    let crossings = crossings.then(|| match swept {
        Some(swept) => sweep_crossings(&cs, &loaded.run_name, swept, approximate),
        None => {
            let system = (approximate, rate_terms, lag);
            cg_crossings(&loaded, case, (&places, &trims), system, span)
        }
    });
    let crossings = match crossings.transpose() {
        Ok(c) => c,
        Err(msg) => return fail(msg),
    };
    // T3164: and where an oscillation parts, or two real modes join.
    let meetings = crossings.is_some().then(|| match swept {
        Some(swept) => sweep_meetings(&cs, &loaded.run_name, swept, approximate),
        None => {
            let system = (approximate, rate_terms, lag);
            cg_meetings(&loaded, case, (&places, &trims), system, span)
        }
    });
    let meetings = match meetings.transpose() {
        Ok(m) => m,
        Err(msg) => return fail(msg),
    };
    // T3338: with both, where a mode changes its level.
    let changes = levels.filter(|_| crossings.is_some()).map(|l| match swept {
        Some(swept) => sweep_level_changes(&cs, &loaded.run_name, swept, approximate, l),
        None => {
            let system = (approximate, rate_terms, lag);
            cg_level_changes(&loaded, case, (&places, &trims), system, span, l)
        }
    });
    let changes = match changes.transpose() {
        Ok(c) => c,
        Err(msg) => return fail(msg),
    };
    if let Some((eig, _)) = eig {
        let swept_polars = polars.filter(|p| volar_cli::strip_polars::side_swept(p));
        let bytes = eig_file(path, &loaded.file.header.title, label, &rows, swept_polars);
        if let Err(e) = volar_cli::output::write_file(eig, bytes, true) {
            return fail(format!("can't write {}: {e}", eig.display()));
        }
        if rows.len() > NRMAX && !quiet {
            volar_cli::tell_line!(
                "volar locus: {}: {} rows, and AVL reads the first {NRMAX} run cases of an \
                 eigenvalue file",
                eig.display(),
                rows.len()
            );
        }
    }
    let text = if json {
        let mut v = locus_json(label, &rows);
        v["file"] = serde_json::Value::String(path.display().to_string());
        v["run"] = serde_json::Value::String(loaded.run_name.clone());
        v["case"] = serde_json::json!(case);
        if let Some(Swept::Gain(s)) = swept {
            v["loop"] = serde_json::json!({
                "control": loaded.file.control_names()[s.control],
                "state": s.state_name(),
            });
            if let Some(time) = s.washout {
                v["loop"]["washout"] = crate::solve::number(time);
            }
            if let Some(time) = s.servo {
                v["loop"]["servo"] = crate::solve::number(time);
            }
        }
        if !designs.is_empty() {
            v["designs"] = loaded.designs_json();
        }
        volar_cli::force_options::add_json(&mut v, forces);
        volar_cli::modes_json::add_zero_json(&mut v, &cs.zero());
        if no_apparent_mass {
            v["no_apparent_mass"] = serde_json::Value::Bool(true);
        }
        if let Some(m) = &moved {
            v["moved_by_cores"] = m.json();
        }
        if let Some(p) = polars {
            volar_cli::strip_polars::add_side_json(&mut v, p);
            if let Some(c) = &cs.clamped {
                // T1485: with the trimmed case's Reynolds number range.
                volar_cli::strip_polars::add_state_json(&mut v, c, &cs.re_range);
            }
        }
        // T1297: what each row's own trim read.
        if row_polars.is_some() {
            v["trims"] = trims_json(&trims);
        }
        if let Some(c) = &crossings {
            v["crossings"] = crossings_json(c);
        }
        if let Some(m) = &meetings {
            v["meetings"] = meetings_json(m);
        }
        if let Some(l) = levels {
            add_levels_json(&mut v, &rows, l);
        }
        if let Some(c) = &changes {
            v["level_changes"] = level_changes_json(c);
        }
        if karman_tsien {
            v["karman_tsien"] = serde_json::Value::Bool(true);
        }
        if let Some((past, near)) = critical {
            v["critical_mach_strips"] = serde_json::json!(past);
            v["near_critical_strips"] = serde_json::json!(near);
        }
        // T1419: with --wave-drag, its share of CD at the trimmed case.
        if let Some(cdw) = cs.cdw {
            v["cdw"] = crate::solve::number(cdw);
        }
        if let Some(k) = wave_drag {
            v["wave_drag"] = crate::solve::number(k);
        }
        format!("{v}\n")
    } else {
        // T1481: with swept polars, the sweep named in a comment line
        // before the table's own (T1461's line).
        let header = match polars {
            Some(p) if volar_cli::strip_polars::side_swept(p) => {
                format!("# {}", volar_cli::strip_polars::swept_header(p))
            }
            _ => String::new(),
        };
        let under = crossings.map_or_else(String::new, |c| crossings_text(label, &c));
        let met = meetings.map_or_else(String::new, |m| meetings_text(label, &m));
        let judged = levels.map_or_else(String::new, |l| levels_text(label, &rows, l));
        let changed = changes.map_or_else(String::new, |c| level_changes_text(label, &c));
        let filter = match swept {
            Some(Swept::Gain(s)) => own_modes_text(s, &rows),
            _ => String::new(),
        };
        header + &locus_table(label, &rows) + &filter + &under + &met + &judged + &changed
    };
    // T1522: or into the --output file.
    match crate::solve::emit(&text, output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) if msg.is_empty() => ExitCode::FAILURE,
        Err(msg) => fail(msg),
    }
}

/// `volar locus --json` (T1392): the rows `locus_table` prints, at full
/// precision: `parameter` (velocity, mass, gain or X_cg), `columns` (the parameter,
/// then `re1`, `im1`, ... as the table's header names them) and
/// `series`, each column's values by name (null where the table prints
/// `-`, a mode with no eigenvalue in that row: one next to zero, which
/// AVL's MODE leaves out), and `names`, for each column pair the mode's name
/// at each value as `volar modes` has it (T3289; null with no eigenvalue).
#[must_use]
pub fn locus_json(parameter: &str, rows: &[volar_dyn::locus::LocusRow]) -> serde_json::Value {
    use serde_json::Value;
    let width = rows.first().map_or(0, |r| r.eigenvalues.len());
    let mut columns = vec![parameter.to_string()];
    for c in 1..=width {
        columns.push(format!("re{c}"));
        columns.push(format!("im{c}"));
    }
    let mut series: Vec<Vec<Value>> = vec![Vec::new(); columns.len()];
    for r in rows {
        series[0].push(crate::solve::number(r.value));
        for (c, e) in r.eigenvalues.iter().enumerate() {
            let (re, im) = match e {
                Some(e) => (crate::solve::number(e.re), crate::solve::number(e.im)),
                None => (Value::Null, Value::Null),
            };
            series[1 + 2 * c].push(re);
            series[2 + 2 * c].push(im);
        }
    }
    let names: Vec<Vec<_>> = (0..width)
        .map(|c| rows.iter().map(|r| r.names[c]).collect())
        .collect();
    serde_json::json!({
        "parameter": parameter,
        "names": names,
        "columns": columns,
        "series": columns
            .iter()
            .cloned()
            .zip(series.into_iter().map(Value::Array))
            .collect::<serde_json::Map<String, Value>>(),
    })
}
