//! `volar sweep FILE.toml` (T801, plan B5c): run a sweep file with
//! `volar_aero::sweep::run_sweep_file_noted` and write its CSV, with
//! progress and a summary on stderr. A VOLAR addition.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use volar_aero::exec::AxisOptions;
use volar_aero::sweep::{
    SweepFileTable, SweepSummary, best_between, best_rows, between_rows, read_sweep_file_csv,
    run_sweep_file_noted, sweep_summary, table_summary,
};
use volar_aero::sweep_where::{Condition, rows_where};
use volar_cli::sensitivities::{Options, Refused, mesh_decides, table, table_json};
use volar_cli::sweep_best::{
    add_between_json, add_vertex_json, best_json, between_csv, first_found, first_json,
    unreached_lines, vertex_csv,
};

/// `volar sweep FILE --sensitivities PATH,...` (T1558): the base case's
/// sensitivities (`volar_cli::sensitivities::table`), only the
/// columns `wanted` when there are any (T2609), the `top` strongest rows by
/// the column `sort` when it is given (T2613), solved as `fast` says
/// (T3387, [`Options::fast`]), with `doubled` also at twice the vortex
/// counts (T3398; a note on stderr counts the numbers that differ much
/// there, T3415), as CSV to `output` (an existing file refused unless `force`) or stdout; with
/// `json` (T2604) as one JSON object, and nothing on stderr for a file and
/// paths that are not refused. Exit
/// code 1 when the file or a path is refused, and when a path's sides
/// can't be solved (its row says why).
pub fn sensitivities(
    path: &Path,
    (paths, wanted): (&[String], &[String]),
    (sort, top): (Option<&str>, Option<usize>),
    (tol, fast, doubled): (Option<f64>, Option<bool>, bool),
    (output, force): (Option<&Path>, bool),
    (quiet, json): (bool, bool),
) -> ExitCode {
    let fail = |msg: String| {
        volar_cli::tell_line!("volar sweep: {msg}");
        ExitCode::FAILURE
    };
    if !quiet && !json {
        model_warnings(path);
    }
    if let Some(o) = output
        && !force
        && std::fs::symlink_metadata(o).is_ok()
    {
        return fail(format!("{} exists; add --force to replace it", o.display()));
    }
    let wanted = Options {
        tol,
        columns: wanted.to_vec(),
        sort: sort.map(str::to_string),
        top,
        fast,
        doubled,
    };
    let table = match table(path, paths, &wanted) {
        Ok(t) => t,
        Err(Refused::Sweep(e)) => return fail(e),
        Err(Refused::Paths(e)) => return fail(format!("--sensitivities: {e}")),
        Err(Refused::Sort(e)) => return fail(format!("--sort: {e}")),
        Err(Refused::Columns(e)) => return fail(format!("--columns: {e}")),
    };
    let text = if json {
        format!("{}\n", table_json(path, &table))
    } else {
        use volar_aero::sweep::{base_sensitivities_csv, doubled_sensitivities_csv};
        match &table.doubled {
            Some(d) => doubled_sensitivities_csv(&table.columns, &table.rows, d),
            None => base_sensitivities_csv(&table.columns, &table.rows),
        }
    };
    let written = match output {
        Some(o) => volar_cli::output::write_file(o, text, true)
            .map_err(|e| format!("can't write {}: {e}", o.display())),
        None => volar_cli::output::out()
            .write_all(text.as_bytes())
            .map_err(|e| format!("can't write the output: {e}")),
    };
    if let Err(e) = written {
        return fail(e);
    }
    if table.failed > 0 && json {
        return ExitCode::FAILURE;
    }
    if !quiet
        && !json
        && let Some(found) = mesh_decides(&table)
    {
        volar_cli::tell_line!("volar sweep: note: {found}");
    }
    if table.failed > 0 {
        return fail(format!("{} of {} paths failed", table.failed, table.total));
    }
    ExitCode::SUCCESS
}

/// Runs `path`. `fast` forces the solve path (`None`: the file's `fast`
/// key); `progress` prints `volar sweep: N of M points` on stderr after
/// each batch that changes the whole percent; the CSV goes to `output`, else to the sweep file's `csv`
/// (beside it), else to stdout; an existing file is refused unless
/// `force`. With `parquet` the same table is also written as a Parquet
/// file (T800, [`volar_cli::sweep_parquet`]), refused like the CSV when it
/// exists. The summary follows on stderr unless `no_summary`. Exit code 1
/// when the sweep is refused or an output can't be written; rows that fail
/// are in the outputs and the summary, not an error.
pub fn run(
    path: &Path,
    fast: Option<bool>,
    progress: bool,
    (output, parquet, force): (Option<&Path>, Option<&Path>, bool),
    (no_summary, quiet): (bool, bool),
    (rerun, json): (Option<&Path>, bool),
) -> ExitCode {
    let fail = |msg: String| {
        volar_cli::tell_line!("volar sweep: {msg}");
        ExitCode::FAILURE
    };
    // T1555: the model's .avl and .run warnings, as `volar solve` prints
    // them, unless --quiet. A file that can't be read is left to the
    // sweep's own error below.
    if !quiet {
        model_warnings(path);
    }
    // T2213: the points whose Mach value the solve refuses, as the dry run
    // warns of them (T2206); they still run and fail in the outputs.
    if !quiet && rerun.is_none() {
        let parsed = std::fs::read(path)
            .ok()
            .and_then(|b| volar_io::sweep::parse_sweep(&String::from_utf8_lossy(&b)).ok());
        if let Some(s) = parsed {
            print_mach_warnings("volar sweep", &s, &s.points());
        }
    }
    // T2368: and the base case's trims the sweep drops (T2354); T2369:
    // a rerun of failed rows too (T2370: in its JSON with --json).
    if !quiet
        && !json
        && let Ok((s, model, _, run)) = volar_aero::sweep::checked_sweep_file(path)
    {
        for (_, note) in volar_cli::sweep_trims::dropped_trims(&s, &model, &run) {
            volar_cli::tell_line!("volar sweep: note: {note}");
        }
        // T2765: rate terms that find no wake lag in the model.
        if let Some(note) = volar_geom::mesh::sweep_lag_note(&s, &model) {
            volar_cli::tell_line!("volar sweep: note: {note}");
        }
        // T3406: a fast path that this sweep has no use for.
        if let Some(note) = volar_cli::sweep_trims::idle_fast(&s, fast, &model, &run) {
            volar_cli::tell_line!("volar sweep: note: {note}");
        }
        // T3674: what `extend_polars` makes up.
        if let Some(found) = volar_aero::sweep::extended_polars(path) {
            volar_cli::tell_line!("volar sweep: note: {}", found.note());
        }
        // T3770: the flaps whose strips stall as if they weren't turned.
        if let Some(found) = volar_aero::sweep::bare_flaps(path) {
            volar_cli::tell_line!("volar sweep: note: {}", found.note());
        }
        for w in polar_warnings(path, &s, &model) {
            volar_cli::tell_line!("volar sweep: warning: {w}");
        }
        // T3766: what the short period's columns rest on.
        if let Some(moved) = volar_cli::wake_cores::in_sweep(path, &s) {
            volar_cli::tell_line!("volar sweep: note: point 1: {}", moved.note());
        }
    }
    // The csv key (beside the sweep file) when no --output is given.
    let target: Option<PathBuf> = match output {
        Some(o) => Some(o.to_path_buf()),
        None => std::fs::read(path)
            .ok()
            .and_then(|b| volar_io::sweep::parse_sweep(&String::from_utf8_lossy(&b)).ok())
            .and_then(|s| s.csv)
            .map(|c| path.parent().unwrap_or(Path::new("")).join(c)),
    };
    // T1792: the JSON goes to stdout, so the CSV must go to a file.
    if json && target.is_none() {
        return fail(
            "--json with --rerun-failed needs --output or the sweep file's csv key".to_string(),
        );
    }
    for t in target.as_deref().into_iter().chain(parquet) {
        if !force && std::fs::symlink_metadata(t).is_ok() {
            return fail(format!("{} exists; add --force to replace it", t.display()));
        }
    }
    let mut lines = volar_cli::progress::Lines::default();
    let mut report = |done: usize, total: usize| {
        if progress && let Some(line) = lines.next(done, total) {
            volar_cli::tell_line!("volar sweep: {line}");
        }
    };
    // T1790: with a rerun, the failed rows before it.
    let mut failed_before = None;
    // T4022: the rows without a stall state.
    let mut gaps = None;
    let text = match rerun {
        // T1787: only the failed rows of a CSV, merged back into it.
        Some(csv) => match rerun_failed(path, csv, fast, &mut report) {
            Ok((t, before)) => {
                failed_before = Some(before);
                t
            }
            Err(e) => return fail(e),
        },
        None => match run_sweep_file_noted(path, AxisOptions::default(), fast, None, &mut report) {
            Ok((t, found)) => {
                gaps = found;
                t
            }
            Err(e) => return fail(e.to_string()),
        },
    };
    if let Some(p) = parquet {
        let bytes = volar_aero::sweep::read_sweep_file_csv(&text)
            .map_err(|e| format!("the CSV does not read back: {e}"))
            .and_then(|table| volar_cli::sweep_parquet::to_parquet(&table));
        match bytes {
            Ok(b) => {
                if let Err(e) = volar_cli::output::write_file(p, b, true) {
                    return fail(format!("can't write {}: {e}", p.display()));
                }
            }
            Err(e) => return fail(e),
        }
    }
    let written = match &target {
        Some(t) => {
            if let Err(e) = volar_cli::output::write_file(t, text.as_bytes(), true) {
                return fail(format!("can't write {}: {e}", t.display()));
            }
            Some(t)
        }
        None => {
            if let Err(e) = volar_cli::output::out().write_all(text.as_bytes()) {
                return fail(format!("can't write the output: {e}"));
            }
            None
        }
    };
    if json {
        // T1792: the rerun's counts and the merged table's summary.
        return match sweep_summary(&text) {
            Ok(s) => {
                let before = failed_before.unwrap_or(0);
                // T2370: the base case's trims the sweep drops.
                let checked = volar_aero::sweep::checked_sweep_file(path).ok();
                let checked = checked.as_ref();
                let dropped: Vec<serde_json::Value> = checked
                    .map(|(sw, model, _, run)| {
                        volar_cli::sweep_trims::dropped_trims(sw, model, run)
                    })
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(p, m)| serde_json::json!({"path": p, "message": m}))
                    .collect();
                let mut v = serde_json::json!({
                    "rerun": {"before": before, "after": s.failed},
                    "summary": s,
                    "dropped_trims": dropped,
                });
                // T2766: rate terms that find no wake lag in the model.
                if let Some(n) = checked
                    .and_then(|(sw, model, ..)| volar_cli::sweep_trims::no_wake_lag_json(sw, model))
                {
                    v["no_wake_lag"] = n;
                }
                if let Some(n) = checked.and_then(|(sw, model, _, run)| {
                    volar_cli::sweep_trims::left_out_json(sw, model, run)
                }) {
                    v["left_out"] = n;
                }
                // T3794: and the notes that a run has on stderr.
                if let Some((sw, model, _, run)) = checked {
                    add_notes(&mut v, path, sw, fast, (model, run));
                    if let Some(moved) = volar_cli::wake_cores::in_sweep(path, sw) {
                        v["moved_by_cores"] = moved.json();
                        v["moved_by_cores"]["point"] = 1.into();
                    }
                }
                volar_cli::say_line!("{v}");
                ExitCode::SUCCESS
            }
            Err(e) => fail(format!("the CSV does not read back: {e}")),
        };
    }
    if let Some(gaps) = gaps.filter(|_| !quiet) {
        volar_cli::tell_line!("volar sweep: note: {}", gaps.note());
    }
    if !no_summary {
        match sweep_summary(&text) {
            Ok(s) => {
                if let Some(before) = failed_before {
                    volar_cli::tell_line!("{}", rerun_line(before, s.failed));
                }
                volar_cli::tell!("{}", summary_text(&s, None, written.map(PathBuf::as_path)))
            }
            Err(e) => return fail(format!("the CSV does not read back: {e}")),
        }
    }
    ExitCode::SUCCESS
}

/// The sweep's model `.avl` warnings and its run file's warnings on
/// stderr, named as the sweep file names them (relative to its folder),
/// in the words `volar solve` uses (T1555).
fn model_warnings(path: &Path) {
    let Ok((sweep, model, _, run)) = volar_aero::sweep::checked_sweep_file(path) else {
        return;
    };
    let Ok(bytes) = std::fs::read(&model) else {
        return;
    };
    let dir = model.parent().unwrap_or(Path::new(""));
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, dir) else {
        return;
    };
    let name = model.display().to_string();
    let _ = std::io::stderr()
        .lock()
        .write_all(&crate::check::solve_lines(&name, &file, latin1));
    let _ = crate::solve::run_file(&run, &file.control_name_bytes(), false);
    print_left_out(&sweep, &model, &run);
}

/// T3969: the model's surfaces that meet but stand in different components, and
/// (T4058) its doubtful `Sref` and `Bref`, as the run prints them
/// ([`crate::check::solve_lines`]), for what solves nothing.
fn print_model_notes(model: &Path) {
    for split in volar_geom::split_wings::SplitWing::read(model) {
        volar_cli::tell_line!("{}: note: {split}", model.display());
    }
    for doubt in volar_geom::reference_size::ReferenceDoubt::read_size(model) {
        volar_cli::tell_line!("{}: note: {doubt}", model.display());
    }
}

/// T3323: what the base run case leaves out though the model gives it, on
/// stderr as `volar solve` prints it.
fn print_left_out(sweep: &volar_io::sweep::SweepFile, model: &Path, run: &Path) {
    if let Some((line, note)) = volar_geom::input::sweep_left_out(sweep, model, run) {
        volar_cli::tell_line!("{}:{line}: note: {note}", run.display());
    }
    // T3940: and what is odd about its center of gravity and its inertias.
    for (line, note) in volar_aero::sweep::base_case_notes(sweep, model, run) {
        volar_cli::tell_line!("{}:{line}: note: {note}", run.display());
    }
}

/// `volar sweep FILE --rerun-failed CSV` (T1787): the CSV's text with its
/// failed rows replaced ([`volar_aero::sweep::rerun_failed_csv`]), and how
/// many rows had failed (T1790); messages about the CSV name it first.
fn rerun_failed(
    path: &Path,
    csv: &Path,
    fast: Option<bool>,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(String, usize), String> {
    let text = crate::input::read(csv)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .map_err(|e| format!("can't read {}: {e}", csv.display()))?;
    let merged =
        volar_aero::sweep::rerun_failed_csv(path, &text, AxisOptions::default(), fast, progress)
            .map_err(|e| match e {
                volar_aero::sweep::RerunError::Sweep(e) => e.to_string(),
                other => format!("{}: {other}", csv.display()),
            })?;
    // The CSV read as a sweep CSV above, so its summary reads too.
    let before = sweep_summary(&text).map_or(0, |s| s.failed);
    Ok((merged, before))
}

/// T1790: the line `volar sweep --rerun-failed` prints before the summary:
/// how many failed points were solved again and how many still failed.
pub fn rerun_line(before: usize, after: usize) -> String {
    let solved = before.saturating_sub(after);
    format!(
        "volar sweep: {before} failed point{} run again: {solved} solved, {after} still failed",
        if before == 1 { "" } else { "s" }
    )
}

/// T2206: each point (from 1) whose `Mach` parameter value the solve
/// refuses, with the refusal (`volar_aero::mach::prandtl_glauert`).
fn mach_warnings(sweep: &volar_io::sweep::SweepFile, points: &[Vec<f64>]) -> Vec<(usize, String)> {
    let Some(k) = sweep.parameters.iter().position(|p| p.path == "Mach") else {
        return Vec::new();
    };
    points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            volar_aero::mach::prandtl_glauert(p[k])
                .err()
                .map(|e| (i + 1, e.to_string()))
        })
        .collect()
}

/// `volar check FILE.toml` (T2223): the checks `volar sweep` makes before
/// solving ([`volar_aero::sweep::checked_sweep_file`], then the derived
/// expressions), each refusal as `volar check: MESSAGE` with exit code 1;
/// a sweep that passes prints `FILE: sweep file OK, N point(s)` and what it uses (T2758) on stdout,
/// then the Mach warnings on stderr (`volar check: warning: point N: ...`),
/// which leave the exit code 0. With `json` (T2225) stdout holds one
/// object instead (`docs/schema/check-sweep.schema.json`): `file`,
/// `status` (`ok` or `error`), `points` (null when refused), `error`
/// (`{line, message}`, `line` from the message's `line N: ` or null; null
/// when it passes), `errors` (T3078: `error` and then every other refused
/// parameter and derived table; the text has a line for each),
/// `mach_warnings` (`{point, message}` each) and
/// `dropped_trims` (T2364: `{path, message}` each, as the dry run's), with
/// `uses` (T3084, [`volar_cli::sweep_trims::uses_json`]) for a sweep that
/// passes, `levels` (T2437: `{category, class}`) when a sweep that passes has
/// `hq_category` and `hq_class` and `no_wake_lag` (T2766) when its rate
/// terms find no wake lag and `left_out` (T3324) when its base run case leaves
/// out what the model gives, and stderr nothing. Without `json` each dropped trim is a
/// `volar check: note: ...` line on stderr after the warnings.
/// T2780: also refused is what the run refuses once the model is loaded
/// ([`volar_aero::sweep::sweep_file_refusal`]); nothing is solved.
pub fn check(path: &Path, json: bool) -> ExitCode {
    if json {
        let (text, passed) = check_json(path);
        volar_cli::say!("{text}");
        return if passed {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let (sweep, model, mass, run) = match checked(path) {
        Ok(c) => c,
        Err(all) => {
            for message in volar_cli::sweep_trims::refusal_lines(all) {
                volar_cli::tell_line!("volar check: {message}");
            }
            return ExitCode::FAILURE;
        }
    };
    let points = sweep.points();
    let n = points.len();
    volar_cli::say_line!(
        "{}: sweep file OK, {n} point{}",
        path.display(),
        if n == 1 { "" } else { "s" }
    );
    volar_cli::say!("{}", used_lines(&sweep, (&model, &mass, &run)));
    print_mach_warnings("volar check", &sweep, &points);
    print_model_notes(&model);
    print_left_out(&sweep, &model, &run);
    // T2364: the base case's trims the sweep drops (T2354).
    for (_, note) in &volar_cli::sweep_trims::dropped_trims(&sweep, &model, &run) {
        volar_cli::tell_line!("volar check: note: {note}");
    }
    if let Some(note) = volar_geom::mesh::sweep_lag_note(&sweep, &model) {
        volar_cli::tell_line!("volar check: note: {note}");
    }
    // T3406: a `fast` key that the sweep has no use for.
    if let Some(note) = volar_cli::sweep_trims::idle_fast(&sweep, None, &model, &run) {
        volar_cli::tell_line!("volar check: note: {note}");
    }
    // T3674: what `extend_polars` makes up.
    if let Some(found) = volar_aero::sweep::extended_polars(path) {
        volar_cli::tell_line!("volar check: note: {}", found.note());
    }
    // T3770: the flaps whose strips stall as if they weren't turned.
    if let Some(found) = volar_aero::sweep::bare_flaps(path) {
        volar_cli::tell_line!("volar check: note: {}", found.note());
    }
    for w in polar_warnings(path, &sweep, &model) {
        volar_cli::tell_line!("volar check: warning: {w}");
    }
    ExitCode::SUCCESS
}

/// The sweep file `path` with its model, mass and run files, or every
/// reason it is refused (T3078), the first one the sweep's own.
fn checked(
    path: &Path,
) -> Result<(volar_io::sweep::SweepFile, PathBuf, PathBuf, PathBuf), Vec<String>> {
    let refuse = |first: String| volar_cli::sweep_trims::every_refusal(path, first);
    let checked = volar_aero::sweep::checked_sweep_file(path).map_err(|e| refuse(e.to_string()))?;
    // T2780: whatever else the run refuses before its first point.
    volar_aero::sweep::sweep_file_refusal(path).map_err(|e| refuse(e.to_string()))?;
    Ok(checked)
}

/// `volar check --json`'s line for the sweep file `path` (see [`check`]),
/// and whether its exit code is 0.
pub fn check_json(path: &Path) -> (String, bool) {
    let name = path.display().to_string();
    let (sweep, model, mass, run) = match checked(path) {
        Ok(c) => c,
        Err(all) => {
            let at_line =
                |m: &String| crate::check::with_likely(volar_cli::sweep_trims::at_line(m));
            let errors: Vec<serde_json::Value> = all.iter().map(at_line).collect();
            let v = serde_json::json!({
                "file": name, "status": "error", "points": null,
                "error": errors[0], "errors": errors, "mach_warnings": [],
                "dropped_trims": [],
            });
            return (format!("{v}\n"), false);
        }
    };
    let points = sweep.points();
    let dropped = volar_cli::sweep_trims::dropped_trims(&sweep, &model, &run);
    let mut v = serde_json::json!({
        "file": name, "status": "ok", "points": points.len(), "error": null, "errors": [],
        "mach_warnings": mach_warnings(&sweep, &points)
            .iter()
            .map(|(n, m)| serde_json::json!({"point": n, "message": m}))
            .collect::<Vec<_>>(),
        "dropped_trims": dropped
            .iter()
            .map(|(p, m)| serde_json::json!({"path": p, "message": m}))
            .collect::<Vec<_>>(),
        // T3084: the files and options the text names.
        "uses": volar_cli::sweep_trims::uses_json(path, &sweep, (&model, &mass, &run)),
    });
    // T2437: the level columns' category and class, as the dry run's.
    if let Some((a, b)) = &sweep.hq {
        v["levels"] = serde_json::json!({"category": a, "class": b});
    }
    // T2766: what the text notes about the rate terms.
    if let Some(n) = volar_cli::sweep_trims::no_wake_lag_json(&sweep, &model) {
        v["no_wake_lag"] = n;
    }
    if let Some(n) = volar_cli::sweep_trims::left_out_json(&sweep, &model, &run) {
        v["left_out"] = n;
    }
    add_notes(&mut v, path, &sweep, None, (&model, &run));
    (format!("{v}\n"), true)
}

/// The notes on a sweep that the files alone tell, a key each: a `fast` key
/// that it has no use for (T3406), what `extend_polars` makes up (T3679), the
/// flaps without a flap table (T3770), the warnings about its section polars
/// (T3934), what is odd about its base run case (T3940), and the surfaces of
/// its model that meet but stand in different components (T3969).
fn add_notes(
    v: &mut serde_json::Value,
    path: &Path,
    sweep: &volar_io::sweep::SweepFile,
    fast: Option<bool>,
    (model, run): (&Path, &Path),
) {
    if let Some(n) = volar_cli::sweep_trims::idle_fast(sweep, fast, model, run) {
        v["idle_fast"] = n.into();
    }
    if let Some(found) = volar_aero::sweep::extended_polars(path) {
        v["extended_polars"] = volar_cli::extend_polars::extended_json(&found);
    }
    if let Some(found) = volar_aero::sweep::bare_flaps(path) {
        v["no_flap_table"] = serde_json::json!({"controls": found.controls, "note": found.note()});
    }
    let odd = volar_aero::sweep::base_case_notes(sweep, model, run);
    if !odd.is_empty() {
        let item = |(line, message)| serde_json::json!({"line": line, "message": message});
        v["case_notes"] = odd.into_iter().map(item).collect();
    }
    let splits = volar_geom::split_wings::SplitWing::read(model);
    if !splits.is_empty() {
        v["split_wings"] = volar_cli::wake_cores::splits_json(&splits);
    }
    let doubts = volar_geom::reference_size::ReferenceDoubt::read_size(model);
    if !doubts.is_empty() {
        v["reference_doubts"] = volar_cli::wake_cores::doubts_json(&doubts);
    }
    let polars = polar_warnings(path, sweep, model);
    if !polars.is_empty() {
        v["polar_warnings"] = polars.into();
    }
}

/// T3934: [`volar_cli::strip_polars::side_file_warnings`] of the sweep's side
/// file, as it is found from the sweep file `path`.
fn polar_warnings(path: &Path, sweep: &volar_io::sweep::SweepFile, model: &Path) -> Vec<String> {
    volar_cli::strip_polars::sweep_file_warnings(path, sweep, model)
}

/// The path of a file that reads, else nothing.
fn found(p: &Path) -> Option<String> {
    std::fs::read(p).ok().map(|_| p.display().to_string())
}

/// T2758: what a sweep that passes `volar check` uses, an indented line each:
/// [`volar_io::sweep::SweepFile::used_lines`] of the files read.
fn used_lines(sweep: &volar_io::sweep::SweepFile, files: (&Path, &Path, &Path)) -> String {
    let (model, mass, run) = files;
    let [mass, run] = [mass, run].map(found);
    let lines = sweep.used_lines(
        &model.display().to_string(),
        mass.as_deref(),
        run.as_deref(),
    );
    lines.iter().map(|l| format!("  {l}\n")).collect()
}

/// How many Mach warning lines the text outputs print (T2218).
const MACH_WARNING_LINES: usize = 10;

/// T2218: the first [`MACH_WARNING_LINES`] of [`mach_warnings`] on
/// stderr, then, when there are more, `volar sweep: warning: N of M points
/// are outside the subsonic range 0 <= Mach < 1 (the first 10 shown)`.
/// `who` (T2223) is `volar sweep` or `volar check`.
fn print_mach_warnings(who: &str, sweep: &volar_io::sweep::SweepFile, points: &[Vec<f64>]) {
    let all = mach_warnings(sweep, points);
    for (n, e) in all.iter().take(MACH_WARNING_LINES) {
        volar_cli::tell_line!("{who}: warning: point {n}: {e}");
    }
    if all.len() > MACH_WARNING_LINES {
        volar_cli::tell_line!(
            "{who}: warning: {} of {} points are outside the subsonic range 0 <= Mach < 1 \
             (the first {MACH_WARNING_LINES} shown)",
            all.len(),
            points.len()
        );
    }
}

/// `volar sweep --dry-run FILE` (T1767): the checks `volar sweep` makes
/// before solving ([`volar_aero::sweep::checked_sweep_file`]), then the
/// points on stdout as CSV (a header of the parameter paths, one row per
/// point, values as Rust prints them) and the files on stderr: `volar
/// sweep: N points; model M, mass X, run R` (a companion that does not
/// exist: `none`). Nothing is loaded or solved. Exit code 1 when a check
/// fails, with `volar sweep`'s message. With `json` (T1769) stdout holds
/// one JSON object instead (`parameters`, `points`, `model`, `mass`,
/// `run`; `null` for a companion that does not exist) and stderr nothing.
/// T2593: with `[[derived]]` tables each row ends with their values, as
/// the CSV's do, and the JSON has `derived` (`{paths, points}`).
///
/// T1556: when a parameter is not a run-case name, the model is parsed
/// (not built) to tell model paths and design variables apart, and the
/// files line is followed by `volar sweep: G geometries from P, Q` and
/// `volar sweep: D design sets from X, Y` for the kinds present
/// ([`volar_aero::sweep::point_groups`]); the JSON always holds
/// `geometries` and `design_sets` (each 1 without such parameters). A
/// model that does not parse leaves the counts out (`null` in the JSON):
/// the run itself reports it. T1932: the JSON's `derived_error`
/// (`{line, message}`, only when one does) names the first `[[derived]]`
/// expression that divides by zero at a point; without `json` (T1933)
/// such a file is refused with that message and exit code 1. T2781: so is
/// whatever else the run refuses before its first point
/// ([`volar_aero::sweep::sweep_file_refusal`]), which the JSON names as
/// `refusal` (`{line, message}`, only then) beside its points. T2206: the
/// text output warns on stderr of each point whose `Mach` parameter value
/// is outside 0 <= Mach < 1 (`volar sweep: warning: point N: Mach ...`).
/// T2354: each swept path whose trim in the base case the sweep drops:
/// `volar sweep: note: Run case N trims alpha; ...` on stderr, and the
/// JSON's `dropped_trims` (`{path, message}` each, always there).
///
/// T3251: a refused file has a line per refusal, as `volar check` tells them
/// ([`volar_cli::sweep_trims::every_refusal`]); the JSON has them in
/// `refusals`, the first one `refusal`.
pub fn dry_run(path: &Path, json: bool) -> ExitCode {
    let refused = |first: String| {
        let all = volar_cli::sweep_trims::every_refusal(path, first);
        for message in volar_cli::sweep_trims::refusal_lines(all) {
            volar_cli::tell_line!("volar sweep: {message}");
        }
        ExitCode::FAILURE
    };
    let (sweep, model, mass, run) = match volar_aero::sweep::checked_sweep_file(path) {
        Ok(c) => c,
        Err(e) => return refused(e.to_string()),
    };
    let exists = |p: &Path| std::fs::read(p).is_ok();
    let groups = volar_aero::sweep::dry_run_groups(&sweep, &model);
    if json {
        let file = |p: &Path| p.display().to_string();
        let v = serde_json::json!({
            "parameters": sweep.parameters.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(),
            "points": sweep.points(),
            "model": file(&model),
            "mass": exists(&mass).then(|| file(&mass)),
            "run": exists(&run).then(|| file(&run)),
            "geometries": groups.as_ref().map(|g| g.geometries),
            "design_sets": groups.as_ref().map(|g| g.design_sets),
            // T3089: with the run case, the polars and the mode system.
            "uses": volar_cli::sweep_trims::uses_json(path, &sweep, (&model, &mass, &run)),
        });
        // T1921: the level columns' category and class, when given.
        let mut v = v;
        if let Some((a, b)) = &sweep.hq {
            v["levels"] = serde_json::json!({"category": a, "class": b});
        }
        // T2593: the derived values, one row per point as the points are.
        if !sweep.derived.is_empty() && sweep.derived_error().is_none() {
            let n = sweep.parameters.len();
            let paths: Vec<&str> = sweep.derived.iter().map(|d| d.path.as_str()).collect();
            let values: Vec<Vec<f64>> = sweep
                .points()
                .iter()
                .map(|p| volar_aero::sweep::input_values(&sweep, p).split_off(n))
                .collect();
            v["derived"] = serde_json::json!({"paths": paths, "points": values});
        }
        // T1932: the first derived expression that divides by zero at a
        // point, which the run refuses before its first solve.
        if let Some(e) = sweep.derived_error() {
            v["derived_error"] = serde_json::json!({"line": e.line, "message": e.message});
        }
        // T2781: what the run refuses before its first point, this or
        // something that only the loaded model shows.
        if let Err(e) = volar_aero::sweep::sweep_file_refusal(path) {
            let all: Vec<serde_json::Value> =
                volar_cli::sweep_trims::every_refusal(path, e.to_string())
                    .iter()
                    .map(|m| volar_cli::sweep_trims::at_line(m))
                    .collect();
            v["refusal"] = all[0].clone();
            v["refusals"] = all.into();
        }
        // T2207: the points whose Mach the solve refuses; T2231: always
        // there, empty when none is.
        v["mach_warnings"] = mach_warnings(&sweep, &sweep.points())
            .iter()
            .map(|(n, m)| serde_json::json!({"point": n, "message": m}))
            .collect();
        // T2354: the base case's trims the sweep drops.
        v["dropped_trims"] = volar_cli::sweep_trims::dropped_trims(&sweep, &model, &run)
            .iter()
            .map(|(p, m)| serde_json::json!({"path": p, "message": m}))
            .collect();
        // T2766: what the text notes about the rate terms.
        if let Some(n) = volar_cli::sweep_trims::no_wake_lag_json(&sweep, &model) {
            v["no_wake_lag"] = n;
        }
        if let Some(n) = volar_cli::sweep_trims::left_out_json(&sweep, &model, &run) {
            v["left_out"] = n;
        }
        add_notes(&mut v, path, &sweep, None, (&model, &run));
        volar_cli::say_line!("{v}");
        return ExitCode::SUCCESS;
    }
    // T1933, T2781: without --json whatever the run refuses before its first
    // point is refused as the run refuses it (the JSON names it instead).
    if let Err(e) = volar_aero::sweep::sweep_file_refusal(path) {
        return refused(e.to_string());
    }
    let mut out = String::new();
    // T2593: with the derived values, as the CSV has them.
    let header = volar_aero::sweep::input_columns(&sweep);
    out.push_str(&header.join(","));
    out.push('\n');
    let points = sweep.points();
    for p in &points {
        let row: Vec<String> = volar_aero::sweep::input_values(&sweep, p)
            .iter()
            .map(|v| format!("{v}"))
            .collect();
        out.push_str(&row.join(","));
        out.push('\n');
    }
    if let Err(e) = volar_cli::output::out().write_all(out.as_bytes()) {
        volar_cli::tell_line!("volar sweep: can't write the output: {e}");
        return ExitCode::FAILURE;
    }
    let n = points.len();
    volar_cli::tell_line!(
        "volar sweep: {n} point{}; {}",
        if n == 1 { "" } else { "s" },
        volar_io::sweep::files_line(
            &model.display().to_string(),
            found(&mass).as_deref(),
            found(&run).as_deref()
        )
    );
    // T2206: a Mach parameter value the solve will refuse, named per point
    // (the run lists such points as failed rows).
    print_mach_warnings("volar sweep", &sweep, &points);
    print_model_notes(&model);
    print_left_out(&sweep, &model, &run);
    // T2354: the base case's trims the sweep drops.
    for (_, note) in volar_cli::sweep_trims::dropped_trims(&sweep, &model, &run) {
        volar_cli::tell_line!("volar sweep: note: {note}");
    }
    // T2765: rate terms that find no wake lag in the model.
    if let Some(note) = volar_geom::mesh::sweep_lag_note(&sweep, &model) {
        volar_cli::tell_line!("volar sweep: note: {note}");
    }
    // T3406: a `fast` key that the sweep has no use for.
    if let Some(note) = volar_cli::sweep_trims::idle_fast(&sweep, None, &model, &run) {
        volar_cli::tell_line!("volar sweep: note: {note}");
    }
    // T3674: what `extend_polars` makes up.
    if let Some(found) = volar_aero::sweep::extended_polars(path) {
        volar_cli::tell_line!("volar sweep: note: {}", found.note());
    }
    // T3770: the flaps whose strips stall as if they weren't turned.
    if let Some(found) = volar_aero::sweep::bare_flaps(path) {
        volar_cli::tell_line!("volar sweep: note: {}", found.note());
    }
    for w in polar_warnings(path, &sweep, &model) {
        volar_cli::tell_line!("volar sweep: warning: {w}");
    }
    if let Some(g) = groups {
        let plural =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        if !g.model_paths.is_empty() {
            volar_cli::tell_line!(
                "volar sweep: {} from {}",
                plural(g.geometries, "geometry", "geometries"),
                g.model_paths.join(", ")
            );
        }
        if !g.designs.is_empty() {
            volar_cli::tell_line!(
                "volar sweep: {} from {}",
                plural(g.design_sets, "design set", "design sets"),
                g.designs.join(", ")
            );
        }
    }
    ExitCode::SUCCESS
}

/// `volar sweep --summary CSV` (T1307, T1309): the summary of a CSV a
/// sweep wrote, read with `read_sweep_file_csv`, on stdout: the lines
/// [`summary_text`] gives, or with `json` the `SweepSummary` as one JSON
/// object (rows from 1, `null` for a column without values). Exit code 1
/// when the file can't be read or is not a sweep CSV. With `conditions`
/// (`--where`, T3811) of the rows that fit them alone.
pub fn summary(csv: &Path, conditions: &[Condition], json: bool) -> ExitCode {
    picked(csv, conditions, |rows, of| {
        let s = table_summary(rows);
        Ok(Picked::Text(if json {
            let s = serde_json::to_string(&s);
            s.map_err(|e| format!("can't write the JSON: {e}"))? + "\n"
        } else {
            let of = (!conditions.is_empty()).then_some(of);
            summary_text(&s, of, None)
        }))
    })
}

/// `volar sweep --summary CSV --failed` (T1785): the CSV's header line and
/// its failed rows' lines on stdout, each as in the file (line ends
/// included). Exit code 1 and `conditions` as for [`summary`].
pub fn failed_rows(csv: &Path, conditions: &[Condition]) -> ExitCode {
    picked(csv, conditions, |rows, _| {
        let failed = |&k: &usize| rows.rows[k].result.is_err();
        Ok(Picked::Rows((0..rows.rows.len()).filter(failed).collect()))
    })
}

/// `volar sweep --summary CSV --best COLUMN` (T2601): the CSV's header line
/// and the rows [`best_rows`] picks, each as in the file, or with `json`
/// one object with each row's number, parameters and outputs. Exit code 1
/// as for [`summary`] and for a name that is no column. With `between` (T3283)
/// the top of the parabola through each row and the two beside it instead
/// ([`best_between`]), in the JSON beside each row; a row without one is
/// printed itself and noted on stderr.
pub fn best(
    csv: &Path,
    conditions: &[Condition],
    (column, greatest, per): (&str, bool, Option<&str>),
    between: bool,
    json: bool,
) -> ExitCode {
    picked(csv, conditions, |table, _| {
        let found = best_rows(table, column, greatest, per)?;
        let top = between
            .then(|| best_between(table, column, &found))
            .transpose()?;
        if json {
            let mut v = best_json(table, column, greatest, &found);
            if let Some(b) = &top {
                add_vertex_json(&mut v, table, (column, greatest), b);
            }
            return Ok(Picked::Json(v));
        }
        Ok(match top {
            Some(b) => {
                let (text, alone) = vertex_csv(table, (column, greatest), &found, &b);
                for l in alone {
                    volar_cli::tell_line!("volar sweep: note: {l}");
                }
                Picked::Text(text)
            }
            None => Picked::Rows(found.rows),
        })
    })
}

/// `volar sweep --summary CSV --first COLUMN=VALUE` (T2689): the rows
/// [`volar_aero::sweep::first_rows`] picks, printed as [`best`] prints its own. Rows of one
/// parameter value that never reach the value are named on stderr (with
/// `json`, in the object); when no row at all reaches it, that is the
/// error and the exit code is 1. With `between` (T2692) the varying
/// parameter's value on the straight line from the row before instead
/// ([`between_rows`]), in the JSON beside each row.
pub fn first(
    csv: &Path,
    conditions: &[Condition],
    (column, value, per): (&str, f64, Option<&str>),
    between: bool,
    json: bool,
) -> ExitCode {
    picked(csv, conditions, |table, _| {
        let found = first_found(table, column, value, per)?;
        let line = between
            .then(|| between_rows(table, column, value, &found))
            .transpose()?;
        if json {
            let mut v = first_json(table, column, value, &found);
            if let Some(b) = &line {
                add_between_json(&mut v, table, b);
            }
            return Ok(Picked::Json(v));
        }
        for l in unreached_lines(column, value, &found) {
            volar_cli::tell_line!("volar sweep: note: {l}");
        }
        Ok(match line {
            Some(b) => Picked::Text(between_csv(table, column, value, &found, &b)),
            None => Picked::Rows(found.rows),
        })
    })
}

/// What a search in a CSV prints.
enum Picked {
    /// The header line and the lines of these of the table's rows (from 0), as
    /// in the file.
    Rows(Vec<usize>),
    /// This text.
    Text(String),
    /// This JSON on one line.
    Json(serde_json::Value),
}

/// Reads `csv` and prints what `pick` finds in its rows that fit
/// `conditions`; `pick` also gets the number of all its rows.
fn picked(
    csv: &Path,
    conditions: &[Condition],
    pick: impl Fn(&SweepFileTable, usize) -> Result<Picked, String>,
) -> ExitCode {
    let fail = |msg: String| {
        volar_cli::tell_line!("volar sweep: {msg}");
        ExitCode::FAILURE
    };
    let text = match crate::input::read(csv) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => return fail(format!("can't read {}: {e}", csv.display())),
    };
    let table = match read_sweep_file_csv(&text) {
        Ok(t) => t,
        Err(e) => return fail(format!("{}: {e}", csv.display())),
    };
    let all = table.rows.len();
    let table = match rows_where(&table, conditions) {
        Ok(t) => t,
        Err(e) => return fail(format!("{}: {e}", csv.display())),
    };
    let out = match pick(&table, all) {
        Ok(Picked::Json(v)) => format!("{v}\n"),
        Ok(Picked::Text(t)) => t,
        Ok(Picked::Rows(rows)) => {
            // Line k of the file (from 0) is row k (from 1; the header is 0).
            let lines: Vec<&str> = text.split_inclusive('\n').collect();
            std::iter::once(0)
                .chain(rows.iter().map(|&k| table.rows[k].number))
                .map(|k| lines.get(k).copied().unwrap_or(""))
                .collect()
        }
        Err(e) => return fail(format!("{}: {e}", csv.display())),
    };
    if let Err(e) = volar_cli::output::out().write_all(out.as_bytes()) {
        return fail(format!("can't write the output: {e}"));
    }
    ExitCode::SUCCESS
}

/// T1803: `volar sweep FILE --failed-parameters CSV`: the failed points of
/// `csv` as `[[parameter]]` tables on stdout
/// ([`volar_aero::sweep::failed_parameters`]); nothing when no row failed.
/// Exit code 1 with the `--rerun-failed` refusals.
pub fn failed_parameters(file: &Path, csv: &Path) -> ExitCode {
    let fail = |msg: String| {
        volar_cli::tell_line!("volar sweep: {msg}");
        ExitCode::FAILURE
    };
    let text = match crate::input::read(csv) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => return fail(format!("can't read {}: {e}", csv.display())),
    };
    match volar_aero::sweep::failed_parameters(file, &text) {
        Ok(tables) => {
            if let Err(e) = volar_cli::output::out().write_all(tables.as_bytes()) {
                return fail(format!("can't write the output: {e}"));
            }
            ExitCode::SUCCESS
        }
        Err(volar_aero::sweep::RerunError::Sweep(e)) => fail(e.to_string()),
        Err(e) => fail(format!("{}: {e}", csv.display())),
    }
}

/// The summary lines: the point counts (and the file written), the failed
/// rows when any failed (T1784), then each
/// output column's least and greatest value with its row (from 1), as
/// `volar sweep` prints them on stderr. `of` is the number of all the CSV's
/// rows where `--where` keeps some of them (T3811).
pub fn summary_text(s: &SweepSummary, of: Option<usize>, written: Option<&Path>) -> String {
    let total = s.solved + s.failed;
    let mut out = format!(
        "volar sweep: {total}{} point{}: {} solved, {} failed",
        of.map_or(String::new(), |n| format!(" of {n}")),
        if of.unwrap_or(total) == 1 { "" } else { "s" },
        s.solved,
        s.failed
    );
    if let Some(w) = written {
        out.push_str(&format!("; wrote {}", w.display()));
    }
    out.push('\n');
    // T1775/T1784: which rows failed (the first ten).
    if !s.failed_rows.is_empty() {
        let shown: Vec<String> = s
            .failed_rows
            .iter()
            .take(10)
            .map(|r| r.to_string())
            .collect();
        let more = s.failed_rows.len().saturating_sub(10);
        out.push_str(&format!("  failed rows: {}", shown.join(", ")));
        if more > 0 {
            out.push_str(&format!(" and {more} more"));
        }
        out.push('\n');
    }
    let width = s.columns.iter().map(|c| c.name.len()).max().unwrap_or(0);
    // T1984/T1985: a level column's value with its meaning (MIL-F-8785C).
    // T1987: the words are volar_aero::sweep::LEVEL_WORDS.
    let level = |v: f64, sp: bool| {
        let k = [1.0, 2.0, 3.0, 4.0].iter().position(|&n| n == v);
        match k {
            Some(k) if sp => format!("{v} ({})", volar_aero::sweep::LEVEL_WORDS[k]),
            _ => v.to_string(),
        }
    };
    for c in &s.columns {
        let sp = c.level_counts.is_some();
        let line = match (c.least, c.greatest) {
            (Some((lo, i)), Some((hi, j))) => {
                format!("{} (row {i}) to {} (row {j})", level(lo, sp), level(hi, sp))
            }
            _ => "no values".to_string(),
        };
        // T1898: solved rows without a value (NaN: a mode not found).
        let missing = match c.missing {
            0 => String::new(),
            1 => "; 1 row NaN".to_string(),
            n => format!("; {n} rows NaN"),
        };
        // T1915: a level column's rows at each level.
        let levels = c.level_counts.map_or_else(String::new, |n| {
            let parts: Vec<String> = n
                .iter()
                .zip(["at level 1", "at level 2", "at level 3", "worse"])
                .filter(|(k, _)| **k > 0)
                .map(|(k, what)| format!("{k} {what}"))
                .collect();
            if parts.is_empty() {
                String::new()
            } else {
                format!("; {}", parts.join(", "))
            }
        });
        out.push_str(&format!("  {:width$}  {line}{missing}{levels}\n", c.name));
    }
    out
}
