//! `volar stall FILE.avl --alpha 0:20:21` (T2712, a VOLAR addition): the lift
//! curve past stall, every strip decambered onto its section polar
//! (`volar_cli::stall_table`), at one deflection of each control or at several
//! of one (`volar_cli::stall_deflections`, T3049).

use std::path::Path;
use std::process::ExitCode;

use rayon::prelude::*;
use serde_json::Value;
use volar_aero::compress::KAPPA_CONVENTIONAL;
use volar_aero::{OperatingPoint, Prepared};
use volar_io::case::{Case, RunFile, companion_path};
use volar_io::run::tables::Parameter;

use volar_cli::cli::{AngleList, CaseArg};
use volar_cli::critical::{add_lists_json, critical_notes, thickness_ratios};
use volar_cli::extend_polars::extended;
use volar_cli::modes_json::number;
use volar_cli::names::no_control;
use volar_cli::stall_deflections::StallDeflections;
use volar_cli::stall_table::{PAST_THE_END, StallTable, StallWanted, half_refusal, stall_table};
use volar_cli::strip_polars::no_side_file;

use crate::modes::{load_with_run, wanted_cases};
use crate::polars::design_values;
use crate::solve::{emit, refuse_existing, warn_polars};

/// What `volar stall` sweeps.
pub struct State<'a> {
    /// `--case`, from 1.
    pub case: usize,
    /// `--alpha`, degrees, in the order given.
    pub alphas: &'a [f64],
    /// `--mach`.
    pub mach: Option<f64>,
    /// `--beta`, degrees.
    pub beta: Option<f64>,
    /// `--control NAME=LIST`: one deflection each, or several of one
    /// control (T3049).
    pub controls: &'a [(String, AngleList)],
    /// `--design NAME=VAL` (T2724): design variables (DELDES) set on every
    /// state and in the trim.
    pub designs: &'a [(String, f64)],
    /// `--trim-with-polars` (T3006): the trim's drag is the polars'.
    pub trim_with_polars: bool,
    /// `--karman-tsien` (T2734): the polars were measured at Mach 0.
    pub karman_tsien: bool,
    /// `--kappa`: the technology factor of the critical Mach check then.
    pub kappa: Option<f64>,
    /// `--induced-drag` (T3726): the induced drag of the strips' lift.
    pub induced: bool,
    /// `--other-drag[=CD]` (T3972): the drag of what has no strips, in the
    /// best glide, the run case's `CDo` without a number.
    pub other_drag: Option<Option<f64>>,
    /// Add the speed and the sink rate of each state's glide (T3985).
    pub speed_polar: bool,
    /// `--own-speed` (T4005): each state's polars at the speed that the
    /// airplane flies at there.
    pub own_speed: bool,
    /// `--damping` (T3010): the roll damping and the controls' rolling
    /// moments at every angle.
    pub damping: bool,
    /// `--autorotation` (T3382): the steady roll rates a dropped wing settles
    /// at, at every angle.
    pub autorotation: bool,
    /// `--cm-zero CONTROL` (T3448): the control that holds the pitching moment
    /// at zero at every angle, with its stops if they are given (T3480).
    pub cm_zero: Option<&'a str>,
    /// `--cg LIST` (T3453): the center of gravity's x, in the file's lengths,
    /// or several (T3455); empty without the option.
    pub x_cg: &'a [f64],
    /// `--extend-polars` (T3461): the polars that end past stall go on to 90
    /// degrees.
    pub extend_polars: bool,
    /// `--refine` (T3487): the largest lift in steps of 0.05 degrees too.
    pub refine: bool,
    /// `--at-cl LIST` (T3749, T3753): the angle that carries each of these
    /// lifts too; empty without the option.
    pub at_cl: &'a [f64],
    /// `--at-speed LIST` (T3788): the angle that carries level flight at each
    /// of these speeds too; empty without the option.
    pub at_speed: &'a [f64],
}

/// A control's least and largest deflection, degrees.
type Stops = (f64, f64);

/// `--cm-zero`'s control in `given`, and its stops (T3480): `NAME`, one of
/// `names`, or `NAME=MIN:MAX`, two deflections in degrees.
fn control_and_stops<'a>(
    given: &'a str,
    names: &[&str],
) -> Result<(&'a str, Option<Stops>), String> {
    let Some((name, range)) = given.rsplit_once('=').filter(|_| !names.contains(&given)) else {
        return Ok((given, None));
    };
    let ends = range.split_once(':').map(|(a, b)| [a, b].map(str::parse));
    match ends {
        Some([Ok(least), Ok(most)])
            if f64::is_finite(least) && least < most && most.is_finite() =>
        {
            Ok((name, Some((least, most))))
        }
        _ => Err(format!(
            "--cm-zero {given}: the stops must be MIN:MAX, two deflections in degrees, as in \
             {name}=-25:15"
        )),
    }
}

/// Runs `volar stall`: the table (or JSON) on stdout or into `output`, the
/// largest lift and the start of stall on stderr; `quiet` leaves out the
/// files' warnings. Exit code 1 when the files can't be read, the polars don't fit, or a state
/// does not solve (its row then has the message).
pub fn run(
    path: &Path,
    (run, given): (Option<&Path>, Option<&Path>),
    state: &State<'_>,
    (output, force): (Option<&Path>, bool),
    (json, quiet): (bool, bool),
) -> ExitCode {
    match table(path, (run, given), state, (output, force), (json, quiet)) {
        Ok(code) => code,
        Err(Some(msg)) => {
            volar_cli::tell_line!("volar stall: {msg}");
            ExitCode::FAILURE
        }
        Err(None) => ExitCode::FAILURE,
    }
}

/// The numbers as an option's list.
fn list_of(numbers: &[f64]) -> String {
    let numbers: Vec<String> = numbers.iter().map(f64::to_string).collect();
    numbers.join(",")
}

/// [`run`] with the message of a refusal (`None` when it is printed).
fn table(
    path: &Path,
    (run, given): (Option<&Path>, Option<&Path>),
    state: &State<'_>,
    (output, force): (Option<&Path>, bool),
    (json, quiet): (bool, bool),
) -> Result<ExitCode, Option<String>> {
    let output = output.map(|o| (o, force));
    if let Some(message) = refuse_existing(output) {
        return Err(Some(message));
    }
    let side = given.map_or_else(|| companion_path(path, "polars"), Path::to_path_buf);
    if given.is_none() && !side.is_file() {
        return Err(Some(no_side_file(path)));
    }
    let mut loaded = load_with_run(path, run, quiet, "stall").map_err(|_| None)?;
    let n = match &loaded.run {
        RunFile::Read { tables, .. } => tables.nrun,
        _ => 0,
    };
    let k = wanted_cases(CaseArg::One(state.case), n, &loaded.run_name)?[0];
    // T3323: what the case leaves out though the `.avl` file gives it.
    crate::solve::left_out_notes(
        Path::new(&loaded.run_name),
        &loaded.file,
        &CaseArg::One(state.case),
        &(state.mach.map(|_| Parameter::Mach))
            .into_iter()
            .chain(state.x_cg.first().map(|_| Parameter::XCg))
            .collect::<Vec<_>>(),
        quiet,
    );
    let names = loaded.file.control_names();
    let mut deflections = Vec::new();
    // T3049: the control with several deflections.
    let mut varied: Option<(usize, &str, &[f64])> = None;
    for (wanted, list) in state.controls {
        let given = |list: &AngleList| format!("--control {wanted}={}", list_of(&list.0));
        let Some(i) = names.iter().position(|c| c == wanted) else {
            let why = no_control(&path.display().to_string(), wanted, &names);
            return Err(Some(format!("{}: {why}", given(list))));
        };
        if let [deg] = list.0[..] {
            deflections.push((i, deg));
            continue;
        }
        if let Some((_, other, _)) = varied {
            return Err(Some(format!(
                "{}: only one control may have several deflections, and {other} has them",
                given(list)
            )));
        }
        varied = Some((i, wanted, &list.0));
    }
    // What a table with a row per deflection or per place has no column for;
    // the JSON has each row's own states (T3999, T4001).
    let more_columns = [
        (state.damping, "--damping"),
        (state.autorotation, "--autorotation"),
        (state.speed_polar, "--speed-polar"),
    ];
    let more_columns = more_columns.into_iter().find(|(on, _)| *on && !json);
    let more_columns = more_columns.map(|(_, option)| option);
    if let Some((i, name, list)) = varied {
        if deflections.iter().any(|(j, _)| *j == i) {
            return Err(Some(format!(
                "--control {name} is given with one deflection and with {}",
                list.len()
            )));
        }
        if let Some(option) = more_columns {
            return Err(Some(format!(
                "{option} needs one deflection of {name}: the table over {} has no column for it, but --json does",
                list.len()
            )));
        }
    }
    // T3455: the places of the center of gravity, when there are several.
    let places = Some(state.x_cg).filter(|places| places.len() > 1);
    if let Some(places) = places {
        if let Some((_, name, list)) = varied {
            return Err(Some(format!(
                "--cg {}: only one of --cg and --control may have several values, and {name} has {}",
                list_of(places),
                list.len()
            )));
        }
        if let Some(option) = more_columns {
            return Err(Some(format!(
                "{option} needs one --cg: the table over {} places has no column for it, but --json does",
                places.len()
            )));
        }
    }
    let (cm_zero_name, stops) = match state.cm_zero.map(|given| control_and_stops(given, &names)) {
        None => (None, None),
        Some(Ok((name, stops))) => (Some(name), stops),
        Some(Err(why)) => return Err(Some(why)),
    };
    let cm_zero = match cm_zero_name {
        None => None,
        Some(wanted) => {
            let Some(i) = names.iter().position(|c| *c == wanted) else {
                let why = no_control(&path.display().to_string(), wanted, &names);
                return Err(Some(format!("--cm-zero {wanted}: {why}")));
            };
            let set = deflections.iter().map(|(j, _)| *j);
            if set.chain(varied.map(|(j, ..)| j)).any(|j| j == i) {
                return Err(Some(format!(
                    "--cm-zero {wanted}: --control sets the deflection of {wanted}"
                )));
            }
            Some(i)
        }
    };
    let deldes = design_values(&loaded.file, path, state.designs)?;
    // `--mach` and `--cg` as the run case's lines would set them, for the
    // trim too.
    let x_cg = state.x_cg.first().copied();
    let set = [(Parameter::Mach, state.mach), (Parameter::XCg, x_cg)];
    if let RunFile::Read { tables, .. } = &mut loaded.run {
        for (parameter, value) in set.iter().filter_map(|(p, v)| Some((*p, (*v)?))) {
            for case in 0..tables.nrun {
                tables.parval[case][parameter as usize] = value;
            }
        }
    }
    let mass_path = volar_cli::mass_file::path_for(path);
    let case = Case {
        avl_path: path.to_path_buf(),
        avl: loaded.file,
        mass: volar_io::mass::read_mass_file(&mass_path).ok(),
        mass_path,
        run_path: run.map_or_else(|| companion_path(path, "run"), Path::to_path_buf),
        run: loaded.run,
    };
    let (file, mesh) = (&case.avl, &loaded.mesh);
    let mut polars = volar_cli::strip_polars::read_polars_with_flaps(&side, file, path)?;
    polars.span.karman_tsien = state.karman_tsien;
    let session =
        volar_cli::strip_polars::session(&case, mesh, k, &loaded.run_name, Some(&polars))?;
    if !quiet {
        warn_polars("volar stall", &side, &polars, file);
    }
    // T3007: with the side file's `swept` line (a swept session keeps its
    // cosines out of `session.polars`).
    let polars = polars.with_mesh(mesh);
    let in_case = |e: String| format!("run case {k} of {}: {e}", path.display());
    let trim = state.trim_with_polars.then_some((&polars, &session));
    // The state of `case` with the options' sideslip and deflections, and its
    // solutions.
    let state_of = |case: &Case| -> Result<(OperatingPoint, Prepared), String> {
        // T3624: a trim's setup is the curve's.
        let last = volar_cli::last_setup::LastSetup::default();
        let mut point = volar_cli::strip_polars::stall_state(
            case,
            mesh,
            k,
            &loaded.run_name,
            &deldes,
            trim,
            &last,
        )?;
        if let Some(b) = state.beta {
            point.beta = b.to_radians();
        }
        for (i, deg) in &deflections {
            point.delcon[*i] = *deg;
        }
        let of = (file, mesh, volar_aero::ForceOptions::default());
        let prep = (last.into_setup(of, point.mach, point.xyz_ref))
            .map_err(|e| in_case(e.to_string()))?
            .twisted(&deldes);
        Ok((point, prep))
    };
    // One per place, or the run case's own.
    let mut states: Vec<Result<(OperatingPoint, Prepared), String>> = match places {
        None => vec![state_of(&case)],
        Some(places) => (places.par_iter())
            .map(|&x| {
                let mut case = case.clone();
                if let RunFile::Read { tables, .. } = &mut case.run {
                    tables.parval[k - 1][Parameter::XCg as usize] = x;
                }
                state_of(&case)
            })
            .collect(),
    };
    // The Mach number and the sideslip are the same at every place that trims.
    let first = states.iter().position(Result::is_ok).unwrap_or(0);
    let (point, prep) = match places {
        None => states.remove(0)?,
        Some(_) => states[first].clone()?,
    };
    let reynolds = &session.conditions.reynolds;
    // The trim above reads the tables as they are.
    let (strips, extended) = if state.extend_polars {
        let (span, flaps, found) =
            extended((&polars.span, &polars.flaps)).map_err(|e| format!("--extend-polars: {e}"))?;
        ((span, flaps), Some(found))
    } else {
        ((polars.span.clone(), polars.flaps.clone()), None)
    };
    // T3788: a place of the center of gravity changes no weight.
    let speeds = state.at_speed;
    let at_speed = volar_cli::stall_at_speed::case_lifts(speeds, &case, k, &loaded.run_name)?;
    if state.speed_polar
        && let Some(lacks) = volar_cli::stall_at_speed::lacks_weight(&case, k, &loaded.run_name)
    {
        return Err(Some(format!(
            "--speed-polar: the speed of a glide needs the airplane's mass and gravity: {lacks}"
        )));
    }
    let unit_lift_speed = volar_cli::stall_at_speed::unit_lift_speed(&case, k);
    let own_speed = (state.own_speed)
        .then(|| volar_cli::stall_at_speed::own_speed(&case, k, &loaded.run_name))
        .transpose()
        .map_err(|lacks| format!("--own-speed: {lacks}"))?;
    // T4009: what `--own-speed` would read the polars with, where it can.
    let velocity = volar_cli::stall_at_speed::own_speed(&case, k, &loaded.run_name).ok();
    let radians: Vec<f64> = state.alphas.iter().map(|a| a.to_radians()).collect();
    let sweep = |prep: &Prepared, point: &OperatingPoint| {
        let mut table = stall_table(
            prep,
            (file, mesh),
            (&strips.0, &strips.1),
            reynolds,
            point,
            &radians,
            StallWanted {
                induced: state.induced,
                other_drag: state.other_drag.map(|cd| cd.unwrap_or(point.cdref)),
                unit_lift_speed,
                own_speed,
                damping: state.damping,
                autorotation: state.autorotation,
                faster_rolls: json,
                cm_zero,
                stops,
                also_held: varied.is_none() && places.is_none(),
                refine: state.refine,
                at_cl: state.at_cl,
                at_speed: &at_speed,
            },
        )?;
        table.speed_polar = state.speed_polar;
        if extended.is_some() {
            let own = (&polars.span, &polars.flaps[..]);
            let at = (point.mach, &point.delcon[..]);
            table.carried_on((file, mesh), own, reynolds, at)?;
        }
        Ok(table)
    };
    let thickness = if state.karman_tsien {
        Some(thickness_ratios(file, path).map_err(in_case)?)
    } else {
        None
    };
    // T2734: the critical Mach numbers at the largest lift.
    let criticals = |table: &StallTable| {
        thickness.as_ref().map_or_else(Vec::new, |t| {
            table.criticals_at_clmax(mesh, t, state.kappa.unwrap_or(KAPPA_CONVENTIONAL))
        })
    };
    let critical_notes_of = |table: &StallTable| {
        let machs: Vec<f64> = criticals(table).iter().map(|r| r.mach).collect();
        critical_notes(&machs, point.mach)
    };
    // The JSON's keys that both kinds of table have.
    let heading = |v: &mut Value| {
        v["file"] = Value::String(path.display().to_string());
        v["run"] = Value::String(loaded.run_name.clone());
        v["case"] = k.into();
        v["polars"] = Value::String(side.display().to_string());
        v["swept"] = polars.swept.into();
        v["Mach"] = number(point.mach);
        v["beta"] = number(point.beta.to_degrees());
        let designs = file.design_names().into_iter().zip(&deldes);
        v["designs"] = designs
            .map(|(name, x)| (name.to_string(), number(*x)))
            .collect::<serde_json::Map<_, _>>()
            .into();
        if let ([x], None) = (state.x_cg, places) {
            v["X_cg"] = number(*x);
        }
        if let Some(control) = cm_zero_name {
            v["cm_zero"] = control.into();
        }
        if let Some(extended) = &extended {
            v["extended_polars"] = volar_cli::extend_polars::extended_json(extended);
        }
        // T4060: an `Sref` or `Bref` of half the wing or of other units.
        let doubts = volar_geom::reference_size::ReferenceDoubt::of_size(file);
        if !doubts.is_empty() {
            v["reference_doubts"] = volar_cli::wake_cores::doubts_json(&doubts);
        }
        if state.trim_with_polars {
            v["trim_with_polars"] = Value::Bool(true);
        }
        if state.karman_tsien {
            v["karman_tsien"] = Value::Bool(true);
        }
    };
    let lists = |v: &mut Value, table: &StallTable| {
        if state.karman_tsien {
            add_lists_json(v, &criticals(table), point.mach);
        }
    };
    // T4001: once, not on every row.
    if (varied.is_some() || places.is_some())
        && let Some(why) = half_refusal(file, state.damping, state.autorotation)
    {
        return Err(Some(in_case(why)));
    }
    let all = if let Some((i, name, list)) = varied {
        Some(StallDeflections::sweep(name, list, |deg| {
            let mut point = point.clone();
            point.delcon[i] = deg;
            sweep(&prep, &point)
        }))
    } else {
        places.map(|places| {
            StallDeflections::over_places(places, |place| {
                let (point, prep) = states[place].as_ref().map_err(String::clone)?;
                sweep(prep, point)
            })
        })
    };
    if let Some(all) = all {
        let text = if json {
            let mut v = all.json(mesh, state.alphas);
            heading(&mut v);
            let rows = if all.places { "places" } else { "deflections" };
            for (k, table) in all.tables.iter().enumerate() {
                if let Ok(table) = table {
                    lists(&mut v[rows][k], table);
                }
            }
            format!("{v}\n")
        } else {
            all.csv(state.alphas)
        };
        emit(&text, output)?;
        if let Some(extended) = &extended {
            volar_cli::tell_line!("volar stall: {}", extended.note());
        }
        let mut notes = all.notes(StallTable::clamp_note);
        notes.extend(all.notes(StallTable::speed_clamp_note));
        notes.extend(all.bare_flap_note());
        notes.extend(velocity.and_then(|v| all.other_speed_note(v, "--own-speed")));
        notes.extend(all.own_mach_note(point.mach));
        notes.extend(all.notes(|t| t.spin_note(state.alphas)));
        notes.extend(all.notes_at_clmax(critical_notes_of));
        for note in notes {
            volar_cli::tell_line!("volar stall: warning: {note}");
        }
        for line in all.summary(mesh, state.alphas) {
            volar_cli::tell_line!("volar stall: {line}");
        }
        return Ok(if all.solved() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    let table = sweep(&prep, &point).map_err(in_case)?;
    let text = if json {
        let mut v = table.json(mesh, state.alphas);
        heading(&mut v);
        lists(&mut v, &table);
        format!("{v}\n")
    } else {
        table.csv(state.alphas)
    };
    emit(&text, output)?;
    if let Some(extended) = &extended {
        volar_cli::tell_line!("volar stall: {}", extended.note());
    }
    if let Some(note) = table.clamp_note() {
        volar_cli::tell_line!("volar stall: warning: {note}");
    }
    if let Some(note) = table.speed_clamp_note() {
        volar_cli::tell_line!("volar stall: warning: {note}");
    }
    if let Some(note) = table.bare_flap_note() {
        volar_cli::tell_line!("volar stall: warning: {note}");
    }
    let other_speed = |v| volar_cli::stall_table::other_speed_note([&table], v, "--own-speed");
    if let Some(note) = velocity.and_then(other_speed) {
        volar_cli::tell_line!("volar stall: warning: {note}");
    }
    if let Some(note) = volar_cli::stall_table::own_mach_note([&table], point.mach) {
        volar_cli::tell_line!("volar stall: warning: {note}");
    }
    if let Some(note) = table.spin_note(state.alphas) {
        volar_cli::tell_line!("volar stall: warning: {note}");
    }
    for note in critical_notes_of(&table) {
        volar_cli::tell_line!("volar stall: warning: at the largest CL, {note}");
    }
    let summary = table.summary(mesh).into_iter();
    let summary = summary.chain(table.own_speed_line());
    let summary = summary.chain(table.at_cl_lines());
    let summary = summary.chain(table.glide_lines());
    let summary = summary.chain(table.reversal_lines());
    for line in summary.chain(table.spin_summary()) {
        volar_cli::tell_line!("volar stall: {line}");
    }
    Ok(match table.failed() {
        0 => ExitCode::SUCCESS,
        failed => {
            let total = state.alphas.len();
            let more = table.past_polars().then(|| format!("; {PAST_THE_END}"));
            let more = more.unwrap_or_default();
            // T4031: at which angles, and on which strip.
            if let Some(line) = table.unsolved_line(state.alphas) {
                volar_cli::tell_line!("volar stall: {line}");
            }
            volar_cli::tell_line!("volar stall: {failed} of {total} states did not solve{more}");
            ExitCode::FAILURE
        }
    })
}
