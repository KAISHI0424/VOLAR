//! What a sweep file's checks note: the base run case's trims a sweep drops
//! (T2354, T2362) and rate terms without a wake lag (T2766); shared by
//! `volar sweep --dry-run`, `volar check` and the Python module.

use std::path::Path;

use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_io::run::tables::{IVTOT, Variable};
use volar_io::sweep::SweepFile;

/// The variables run case `case` (from 1) of the `.run` file `run` trims
/// (driven by another constraint), named as `volar runcases --json`'s
/// `trim` names them, with the control names of the `.avl` file `avl`
/// (cut to 12 bytes, as AVL keeps them); empty when either file does not
/// read or load, AVL would stop on the run file, or it has no such case.
pub fn case_trims(avl: &Path, run: &Path, case: usize) -> Vec<String> {
    let (Ok(avl_bytes), Ok(run_bytes)) = (std::fs::read(avl), std::fs::read(run)) else {
        return Vec::new();
    };
    let dir = avl.parent().unwrap_or(Path::new(""));
    let Ok(file) = volar_geom::input::load_avl_bytes(&avl_bytes, dir) else {
        return Vec::new();
    };
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(&run_bytes, &RunNames::new(&controls), &mut tables);
    if report.error.is_some() || case == 0 || case > tables.nrun {
        return Vec::new();
    }
    let text = |b: &[u8], latin1: bool| {
        let end = b.iter().rposition(|&c| c != b' ').map_or(0, |e| e + 1);
        volar_io::run::lines::text_of(&b[..end], latin1)
    };
    tables
        .trimmed_variables(case - 1)
        .into_iter()
        .map(|k| {
            if k < IVTOT {
                text(&Variable::ALL[k].name(), false)
            } else {
                let b = controls[k - IVTOT];
                text(&b[..b.len().min(12)], report.latin1)
            }
        })
        .collect()
}

/// A sweep file's refusal as the JSON has it: `{line, message}`, the line
/// from the message's `line N: `, or null, and the rest.
#[must_use]
pub fn at_line(message: &str) -> serde_json::Value {
    let split = message
        .strip_prefix("line ")
        .and_then(|r| r.split_once(": "));
    match split.map(|(n, rest)| (n.parse::<usize>(), rest)) {
        Some((Ok(n), rest)) => serde_json::json!({"line": n, "message": rest}),
        _ => serde_json::json!({"line": null, "message": message}),
    }
}

/// The `uses` of `volar check FILE.toml --json` (T3084), what the text's
/// indented lines name (T2758): the `model`, `mass` and `run` files (null for
/// a companion that does not exist), the base run case, the section `polars`
/// (null without; its side file as the sweep file at `path` names it and,
/// T3094, as `path` from there) and how the mode columns' system is built.
/// T3089: also the dry run's.
pub fn uses_json(
    path: &Path,
    sweep: &SweepFile,
    (model, mass, run): (&Path, &Path, &Path),
) -> serde_json::Value {
    let found = |p: &Path| std::fs::read(p).ok().map(|_| p.display().to_string());
    let polars = sweep.polars.as_ref().map(|p| {
        serde_json::json!({
            "file": p.file,
            "path": path.with_file_name(&p.file).display().to_string(),
            "karman_tsien": p.karman_tsien,
            "wave_drag": p.wave_drag,
            "extend_polars": p.extend,
        })
    });
    let system = &sweep.mode_system;
    serde_json::json!({
        "model": model.display().to_string(),
        "mass": found(mass),
        "run": found(run),
        "case": sweep.case.unwrap_or(1),
        "load_factor": sweep.load_factor,
        "polars": polars,
        "mode_system": {
            "approximate": system.approximate == Some(true),
            "rate_terms": system.rate_terms == Some(true),
            "lag": system.lag,
            "lag_pairs": system.lag_pairs,
        },
    })
}

/// The `no_wake_lag` of a sweep's JSON (T2766), when its rate terms find no
/// wake lag in the model (`volar_geom::mesh::sweep_no_wake_lag`): the
/// surfaces' `component`, how many `surfaces` share it, the `lag_pairs` to
/// name instead and the note as `message`.
#[must_use]
pub fn no_wake_lag_json(sweep: &SweepFile, model: &Path) -> Option<serde_json::Value> {
    let n = volar_geom::mesh::sweep_no_wake_lag(sweep, model)?;
    Some(serde_json::json!({
        "component": n.component,
        "surfaces": n.surfaces,
        "lag_pairs": n.pairs,
        "message": n.sweep_note(sweep.mode_system.lag.is_some()),
    }))
}

/// The swept paths whose trim in the base run case (the sweep's `case`,
/// default 1, of the run file `run` read with the model `model`) the
/// sweep drops, each with the note the VS Code editor gives it (T2352):
/// `(path, message)`.
pub fn dropped_trims(sweep: &SweepFile, model: &Path, run: &Path) -> Vec<(String, String)> {
    let case = sweep.case.unwrap_or(1);
    let trims = case_trims(model, run, case);
    sweep
        .parameters
        .iter()
        .filter(|p| trims.iter().any(|v| sweep.drops_trim(&p.path, v)))
        .map(|p| {
            let name = &p.path;
            (
                name.clone(),
                format!(
                    "Run case {case} trims {name}; at each point the sweep sets {name} directly instead, so that trim is dropped."
                ),
            )
        })
        .collect()
}

/// The `left_out` of a sweep's JSON (T3324): what
/// [`volar_geom::input::sweep_left_out`] finds, as
/// `line` and `message`.
#[must_use]
pub fn left_out_json(sweep: &SweepFile, model: &Path, run: &Path) -> Option<serde_json::Value> {
    let (line, message) = volar_geom::input::sweep_left_out(sweep, model, run)?;
    Some(serde_json::json!({"line": line, "message": message}))
}

/// That `fast` changes nothing in this sweep (T3406), when `fast`
/// (`--fast`, else the file's key) asks for it: every point goes through AVL's
/// trim loop, since the base run case trims, or for section polars or an
/// output column that needs it ([`volar_aero::sweep::exact_column`]), and
/// there are no sensitivities and no mesh errors of moved geometries (T3609),
/// which alone would take the fast path. `None`
/// where it does change something or is not asked for.
#[must_use]
pub fn idle_fast(
    sweep: &SweepFile,
    fast: Option<bool>,
    model: &Path,
    run: &Path,
) -> Option<String> {
    if !fast.or(sweep.fast).unwrap_or(false) || !sweep.sensitivities.is_empty() {
        return None;
    }
    if sweep.fast_mesh_errors() {
        return None;
    }
    let case = sweep.case.unwrap_or(1);
    let why = if let Some(n) = sweep.load_factor {
        format!("at load_factor = {n} every point is trimmed exactly")
    } else if !case_trims(model, run, case).is_empty() {
        format!("run case {case} trims, so every point is trimmed exactly")
    } else if sweep.polars.is_some() {
        "with section polars every point is solved exactly".to_string()
    } else {
        let column = volar_aero::sweep::exact_column(sweep)?;
        format!("the column {column} has every point solved exactly")
    };
    Some(format!(
        "fast changes nothing here: {why}, and the sweep asks for no sensitivities"
    ))
}

/// The refusals of [`every_refusal`] as lines of text (T3264): the names of
/// every output column stand in the first message about an unknown one alone,
/// since the others stand under it.
#[must_use]
pub fn refusal_lines(all: Vec<String>) -> Vec<String> {
    let (name, line) = (String::new(), 0);
    let unknown = volar_aero::sweep::SweepFileError::Column { name, line }.to_string();
    let Some((_, names)) = unknown.split_once(" is none of ") else {
        return all;
    };
    let names = format!(" is none of {names}");
    let mut told = false;
    (all.into_iter())
        .map(|m| {
            let again = told && m.contains(&names);
            told |= m.contains(&names);
            if again {
                m.replace(&names, " is none of these either")
            } else {
                m
            }
        })
        .collect()
}

/// Every refusal of the sweep file at `path` (T3078), each as `line N: ...`:
/// `first`, which `volar sweep` stops with, then every other refused
/// parameter, `[[derived]]` table, sensitivity and lag pair
/// ([`volar_io::sweep::sweep_refusals`]) and unknown output column (T3256,
/// [`volar_aero::sweep::column_refusals`]), by line.
#[must_use]
pub fn every_refusal(path: &Path, first: String) -> Vec<String> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let text = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let refused = volar_io::sweep::sweep_refusals(&text, Some(dir));
    let mut others: Vec<(usize, String)> =
        refused.iter().map(|e| (e.line, e.to_string())).collect();
    if let Some(sweep) = volar_io::sweep::readable_tables(&text) {
        for e in volar_aero::sweep::column_refusals(&sweep) {
            if let volar_aero::sweep::SweepFileError::Column { line, .. } = &e {
                others.push((*line, e.to_string()));
            }
        }
    }
    others.sort_by_key(|(line, _)| *line);
    let mut all = vec![first];
    for (_, e) in others {
        if !all.contains(&e) {
            all.push(e);
        }
    }
    all
}
