//! `volar response FILE.avl` (task T881): the time history of a run case's
//! linear dynamics (SYSMAT's system about the case trimmed as AVL's
//! session does, as `volar modes` builds it) after a control step or
//! doublet, or a step gust, from rest, as CSV (`volar_dyn::response`); and
//! `volar bode FILE.avl` (T3054): the gain and phase of each state to a sine
//! of a control or of the air, of the same system.

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use volar_cli::dynamics::{
    LagModel, NO_APPARENT_MASS, Outcome, moved_by_cores, session_systems_model, times,
};
use volar_cli::locus_rows::GainSweep;
use volar_cli::names::no_control;
use volar_dyn::response::{
    ANGLE_STATES, BodePoint, BodeSummary, CSV_HEADER, CSV_HEADER_DEG, Damper, LoopMargins, bode,
    bode_summary, closed_loop_mode, decibels, doublet_response, gust_inputs, lagged_loop_margins,
    lagged_loop_mode, loop_margins, response_csv, response_csv_degrees, step_response,
    washed_loop_margins, washed_loop_mode,
};
use volar_dyn::sysmat::{NSYS, ip};
use volar_io::case::RunFile;
use volar_io::text::csv_number;

use crate::modes::{load_with_run, wanted_cases};

/// What disturbs the aircraft.
#[derive(Debug, Clone)]
pub enum Input {
    /// A control, by its name in the `.avl` file, in its own units (degrees
    /// for AVL's controls).
    Control(String),
    /// The air's velocity along a body axis (0 = u, 1 = v, 2 = w).
    Gust(usize),
}

/// What is asked of the system.
#[derive(Debug, Clone)]
pub enum Asked {
    /// `volar response`: the time history after the input goes to `step` at
    /// `t = 0` and holds, or a control's doublet (`step` for `half` seconds,
    /// then `-step` for `half`, then zero).
    Time {
        /// The input's size.
        step: f64,
        /// A doublet's half period, seconds.
        doublet: Option<f64>,
        /// The last time and the time step, seconds.
        range: (f64, f64),
        /// A damper at work (T3355).
        damper: Option<DamperAsked>,
    },
    /// `volar bode` (T3054): the gain and phase of a sine of each frequency
    /// (rad/s), the gain in decibels with `db`.
    Frequency {
        /// The frequencies.
        list: Vec<f64>,
        /// Decibels.
        db: bool,
        /// What is written of them.
        what: Frequencies,
    },
}

/// `volar response --damper` (T3355).
#[derive(Debug, Clone, PartialEq)]
pub struct DamperAsked {
    /// The name of the control that it moves.
    pub control: String,
    /// The state that it feels.
    pub state: usize,
    /// Its gain, the state in the table's units.
    pub gain: f64,
    /// The time constant of the washout filter in its loop, in seconds.
    pub washout: Option<f64>,
    /// The time constant of its control's servo, in seconds (T3361).
    pub servo: Option<f64>,
}

/// What `volar bode` writes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Frequencies {
    /// A row per frequency.
    Table,
    /// Each state's largest gain and bandwidth (T3075).
    Summary,
    /// The margins of the loop that feeds this state back to the control
    /// with this gain (T3169), the state in the table's units, with a washout
    /// filter of so many seconds in it (T3345) and a servo's lag (T3361).
    Loop(usize, f64, (Option<f64>, Option<f64>)),
}

impl Asked {
    /// The command's name.
    fn command(&self) -> &'static str {
        match self {
            Self::Time { .. } => "response",
            Self::Frequency { .. } => "bode",
        }
    }
}

/// Runs `volar response` or `volar bode`: the CSV on stdout, warnings and errors on
/// stderr. Exit code 1 when the files can't be read, the run case doesn't
/// exist or gets no system (its trim fails, it is ill-posed, or its mass,
/// speed or inertia is zero), or the control doesn't exist.
///
/// With `approximate` (task T947) the system is APPMAT's (Etkin's
/// approximate expressions, the MODE menu's `C`) instead of SYSMAT's;
/// with `rate_terms` (task T1109) it has the alpha-dot and beta-dot terms
/// (`dynamics::session_systems_model`; with `LagModel::Along`, task
/// T1317, the rate terms' lags along the freestream, with
/// `LagModel::Named`, task T1333, from the named surface pairs).
pub fn run(
    (path, run): (&Path, Option<&Path>),
    case: usize,
    input: &Input,
    asked: &Asked,
    (degrees, approximate, rate_terms, lag): (bool, bool, bool, &LagModel),
    (polars, karman_tsien, wave_drag, kappa): (Option<&Path>, bool, Option<f64>, Option<f64>),
    (designs, forces): (&[(String, f64)], volar_aero::ForceOptions),
    (quiet, json, output): (bool, bool, Option<(&Path, bool)>),
) -> ExitCode {
    let name = path.display().to_string();
    let command = format!("volar {}", asked.command());
    let fail = |msg: String| {
        volar_cli::tell_line!("{command}: {msg}");
        ExitCode::FAILURE
    };
    // T1523: an existing --output file is refused before any work.
    if let Some(msg) = crate::solve::refuse_existing(output) {
        return fail(msg);
    }
    let mut loaded = match load_with_run(path, run, quiet, asked.command()) {
        Ok(l) => l,
        Err(code) => return code,
    };
    let n = match &loaded.run {
        RunFile::Read { tables, .. } => tables.nrun,
        _ => 0,
    };
    if let Err(msg) = wanted_cases(volar_cli::cli::CaseArg::One(case), n, &loaded.run_name) {
        return fail(msg);
    }
    // T3322: what the case leaves out.
    crate::solve::left_out_notes(
        Path::new(&loaded.run_name),
        &loaded.file,
        &volar_cli::cli::CaseArg::One(case),
        &[],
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
        volar_cli::force_options::note(&command, forces);
    }
    let controls = loaded.file.control_names();
    let control = match input {
        Input::Control(wanted) => match controls.iter().position(|c| c == wanted) {
            Some(i) => Some(i),
            None => {
                return fail(no_control(&name.to_string(), wanted, &controls));
            }
        },
        Input::Gust(_) => None,
    };
    let damper = match asked {
        Asked::Time {
            damper: Some(d), ..
        } => match controls.iter().position(|c| *c == d.control) {
            Some(column) => Some(GainSweep {
                control: column,
                state: d.state,
                gains: vec![d.gain],
                degrees,
                washout: d.washout,
                servo: d.servo,
            }),
            None => {
                let msg = no_control(&name, &d.control, &controls);
                return fail(format!("--damper: {msg}"));
            }
        },
        _ => None,
    };
    if let LagModel::Named(names) = lag
        && let Err(e) = volar_cli::names::lag_pairs(&name, &loaded.mesh, names)
    {
        return fail(format!("--lag-pairs: {e}"));
    }
    // T1117: with --polars the case is trimmed with the section polars
    // from a fresh session, as `volar modes --polars` does.
    let mut used = None;
    let outcomes = match polars {
        Some(side) => match crate::solve::read_polars_kt(side, &loaded.file, path, karman_tsien)
            .and_then(|p| {
                crate::solve::with_wave_drag(p, &loaded.file, &loaded.mesh, path, wave_drag)
            }) {
            Ok(p) => {
                // T1511: the polars that roll and yaw a symmetric airplane.
                if !quiet {
                    crate::solve::warn_polars(&command, side, &p, &loaded.file);
                }
                let o = volar_cli::dynamics::polar_systems(&loaded, &[case], (&p.span, p.scales));
                // T1384: the trimmed cases' critical Mach lines.
                if let Ok(o) = &o
                    && let Err(msg) = crate::solve::warn_dynamics_critical(
                        &command,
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
        None => session_systems_model(&loaded, &[case], approximate, rate_terms, lag),
    };
    let outcomes = match outcomes {
        Ok(o) => o,
        Err(msg) => return fail(msg),
    };
    // T3759: how far a wake's vortex cores move the neutral point.
    let span = used.as_ref().map(|p| (&p.span, p.scales));
    let told = !quiet || json;
    let moved = told.then(|| moved_by_cores(&loaded, &outcomes, span));
    let moved = moved.flatten();
    let zero;
    let inertia;
    let (system, vee, (clamped, re_range), (critical, cdw)) = match outcomes.into_iter().next() {
        Some((_, Outcome::System(cs))) => {
            // T1391: with --karman-tsien, the strips past Korn's critical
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
            for note in cs.notes().into_iter().filter(|_| !quiet) {
                volar_cli::tell_line!("{command}: run case {case} of {}: {note}", loaded.run_name);
            }
            let vee = cs.parval[ip::VEE];
            zero = cs.zero();
            inertia = cs.inertia_note();
            (
                cs.system,
                vee,
                (cs.clamped, cs.re_range),
                (critical, cs.cdw),
            )
        }
        Some((_, Outcome::Skipped(lines))) => {
            for l in &lines {
                volar_cli::tell_line!("{command}: {l}");
            }
            return ExitCode::FAILURE;
        }
        None => return fail(format!("run case {case} got no system")),
    };
    // T3138: as `volar modes` says it.
    let no_apparent_mass = loaded.no_apparent_mass(approximate);
    if no_apparent_mass && !quiet {
        volar_cli::tell_line!("{command}: {name}: {NO_APPARENT_MASS}");
    }
    if let (Some(m), false) = (&moved, quiet) {
        let (run, note) = (&loaded.run_name, m.note());
        volar_cli::tell_line!("{command}: run case {case} of {run}: {note}");
    }
    // The part of the JSON that is `volar bode --summary`'s or `--loop`'s own.
    let mut summed = None;
    // `volar response --damper`'s own part (T3355).
    let mut damped = None;
    let csv = match asked {
        Asked::Time {
            step,
            doublet,
            range: (end, dt),
            damper: asked,
        } => {
            let t = times(*end, *dt);
            let (inputs, column) = match (input, control) {
                (Input::Gust(axis), _) => (gust_inputs(&system.a), *axis),
                (_, control) => (
                    system.b.clone(),
                    control.expect("the control was found above"),
                ),
            };
            let mut u = vec![0.0; inputs[0].len()];
            u[column] = *step;
            // What the damper does to its control (T3359).
            let mut turned = None;
            let states = match (&damper, doublet) {
                (Some(d), _) => {
                    if !d.is_loop(&system) {
                        return fail(format!(
                            "{name}: --damper: the control {:?} does not move {}, so there is \
                             no loop",
                            controls[d.control],
                            d.state_name()
                        ));
                    }
                    let gain = d.gains[0];
                    let at_work = Damper {
                        state: d.state,
                        control: d.control,
                        gain: d.per_unit(gain),
                        washout: d.washout,
                        servo: asked.as_ref().and_then(|a| a.servo),
                    };
                    let mut own = serde_json::json!({
                        "control": controls[d.control],
                        "state": d.state_name(),
                        "gain": gain,
                    });
                    add_lags(&mut own, (at_work.washout, at_work.servo));
                    damped = Some(own);
                    let plant = (&system.a, &system.b[..]);
                    let answer = at_work.response(plant, (&inputs, &u), *doublet, &t);
                    turned = Some(answer.moved);
                    answer.states
                }
                (None, Some(half)) => doublet_response(&system.a, &inputs, &u, *half, &t),
                (None, None) => step_response(&system.a, &inputs, &u, &t),
            };
            let csv = if degrees {
                response_csv_degrees(&t, &states)
            } else {
                response_csv(&t, &states)
            };
            match turned {
                Some(turned) => with_damper(&csv, &turned),
                None => csv,
            }
        }
        Asked::Frequency { list, db, what } => {
            let (b, column) = match (input, control) {
                (Input::Gust(axis), _) => (gust_inputs(&system.a), *axis),
                (_, control) => (
                    system.b.clone(),
                    control.expect("the control was found above"),
                ),
            };
            let ends = |f: fn(f64, f64) -> f64| list.iter().copied().reduce(f);
            let range = serde_json::json!([ends(f64::min), ends(f64::max)]);
            match *what {
                Frequencies::Table => bode_csv(&system.a, &b, column, list, (degrees, *db)),
                Frequencies::Summary => {
                    let rows = bode_summary(&system.a, &b, column, list);
                    let (csv, rows) = summary_table(&rows, (degrees, *db));
                    summed = Some(serde_json::json!({ "frequencies": range, "summary": rows }));
                    csv
                }
                Frequencies::Loop(state, gain, (washout, servo)) => {
                    let still = bode_summary(&system.a, &b, column, list)[state].peak_frequency;
                    if still.is_none() {
                        return fail(format!(
                            "{name}: the control {:?} does not move {}, so there is no loop",
                            controls[column],
                            CSV_HEADER[1 + state]
                        ));
                    }
                    // The control's degrees per degree of the state.
                    let turned = degrees && ANGLE_STATES.contains(&state);
                    let k = if turned { gain.to_degrees() } else { gain };
                    let (a, at) = (&system.a, (state, column));
                    let endless = washout.unwrap_or(f64::INFINITY);
                    let margins = match (washout, servo) {
                        (_, Some(s)) => lagged_loop_margins(a, &b, at, (k, (endless, s)), list),
                        (Some(t), None) => washed_loop_margins(a, &b, at, (k, t), list),
                        (None, None) => loop_margins(a, &b, at, k, list),
                    };
                    let names = if degrees {
                        &CSV_HEADER_DEG
                    } else {
                        &CSV_HEADER
                    };
                    let (mut csv, mut own) = margins_table(&margins, *db);
                    // T3170: whether that loop is stable.
                    let bref = volar_aero::references(&loaded.file.header).bref;
                    let units = (vee, bref, loaded.length_unit());
                    let mode = match (washout, servo) {
                        (_, Some(s)) => lagged_loop_mode(a, &b, at, (k, (endless, s)), units),
                        (Some(t), None) => washed_loop_mode(a, &b, at, (k, t), units),
                        (None, None) => closed_loop_mode(a, &b, at, k, units),
                    };
                    let mode = match mode {
                        Ok(m) => m,
                        Err(e) => return fail(format!("{name}: {}", e.0)),
                    };
                    if let Some(e) = mode {
                        let _ =
                            writeln!(csv, "closed_loop,{},{}", csv_number(e.im), csv_number(e.re));
                        own["closed_loop"] =
                            serde_json::json!({ "stable": e.re < 0.0, "re": e.re, "im": e.im });
                    }
                    own["frequencies"] = range;
                    own["loop"] = serde_json::json!({ "state": names[1 + state], "gain": gain });
                    add_lags(&mut own["loop"], (washout, servo));
                    summed = Some(own);
                    csv
                }
            }
        }
    };
    let out = if json {
        let mut v = summed.unwrap_or_else(|| response_json(&csv));
        v["file"] = serde_json::Value::String(name);
        v["run"] = serde_json::Value::String(loaded.run_name.clone());
        v["case"] = serde_json::json!(case);
        if let Some(own) = damped {
            v["damper"] = own;
        }
        if !designs.is_empty() {
            v["designs"] = loaded.designs_json();
        }
        volar_cli::force_options::add_json(&mut v, forces);
        volar_cli::modes_json::add_zero_json(&mut v, &zero);
        volar_cli::modes_json::add_inertia_json(&mut v, inertia);
        if no_apparent_mass {
            v["no_apparent_mass"] = serde_json::Value::Bool(true);
        }
        if let Some(m) = &moved {
            v["moved_by_cores"] = m.json();
        }
        if let Some(p) = polars {
            volar_cli::strip_polars::add_side_json(&mut v, p);
            if let Some(c) = &clamped {
                // T1485: with the trimmed case's Reynolds number range.
                volar_cli::strip_polars::add_state_json(&mut v, c, &re_range);
            }
        }
        if karman_tsien {
            v["karman_tsien"] = serde_json::Value::Bool(true);
        }
        if let Some((past, near)) = critical {
            v["critical_mach_strips"] = serde_json::json!(past);
            v["near_critical_strips"] = serde_json::json!(near);
        }
        // T1419: with --wave-drag, its share of CD at the trimmed case.
        if let Some(cdw) = cdw {
            v["cdw"] = crate::solve::number(cdw);
        }
        if let Some(k) = wave_drag {
            v["wave_drag"] = crate::solve::number(k);
        }
        format!("{v}\n")
    } else {
        csv
    };
    // T1522: or into the --output file.
    match crate::solve::emit(&out, output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) if msg.is_empty() => ExitCode::FAILURE,
        Err(msg) => fail(msg),
    }
}

/// Puts the time constants of what is in a damper's loop into its JSON object.
fn add_lags(own: &mut serde_json::Value, (washout, servo): (Option<f64>, Option<f64>)) {
    for (key, time) in [("washout", washout), ("servo", servo)] {
        if let Some(t) = time {
            own[key] = serde_json::json!(t);
        }
    }
}

/// `volar bode`'s CSV: a row per frequency of `list` (rad/s) with the gain
/// (`NAME_gain`, or `NAME_db` with `db`) and the phase (`NAME_phase`,
/// degrees; empty for a state that only rounding moves) of each state to the input
/// `column` of `b`; with `degrees` the
/// angles and rates are in degrees and carry `_deg` in their names.
fn bode_csv(
    a: &[[f64; NSYS]; NSYS],
    b: &[Vec<f64>],
    column: usize,
    list: &[f64],
    (degrees, db): (bool, bool),
) -> String {
    let names = if degrees {
        &CSV_HEADER_DEG[1..]
    } else {
        &CSV_HEADER[1..]
    };
    let gain = if db { "db" } else { "gain" };
    let mut out = String::from("frequency");
    for name in names {
        let _ = write!(out, ",{name}_{gain},{name}_phase");
    }
    out.push('\n');
    let tables: Vec<Vec<BodePoint>> = (0..NSYS)
        .map(|state| bode(a, b, state, column, list))
        .collect();
    let moves = bode_summary(a, b, column, list).map(|s| s.peak_frequency.is_some());
    for (k, w) in list.iter().enumerate() {
        let _ = write!(out, "{}", csv_number(*w));
        for (state, table) in tables.iter().enumerate() {
            let p = match degrees && ANGLE_STATES.contains(&state) {
                true => table[k].to_degrees(),
                false => table[k],
            };
            let gain = if db { p.magnitude_db } else { p.gain };
            let _ = write!(out, ",{},", csv_number(gain));
            // T3223, T3224: a state that doesn't move has no phase.
            if moves[state] && p.gain != 0.0 {
                let _ = write!(out, "{}", csv_number(p.phase_deg));
            }
        }
        out.push('\n');
    }
    out
}

/// `volar bode --summary`'s CSV and its JSON rows (T3075): a row per state
/// with its gain at the slowest frequency and its largest (in decibels with
/// `db`), the largest one's frequency and the bandwidth (rad/s; empty and
/// null where there is none). The names are the table's.
fn summary_table(
    states: &[BodeSummary; NSYS],
    (degrees, db): (bool, bool),
) -> (String, Vec<serde_json::Value>) {
    let names = if degrees {
        &CSV_HEADER_DEG[1..]
    } else {
        &CSV_HEADER[1..]
    };
    let unit = if db { "db" } else { "gain" };
    let mut out = format!("state,slowest_{unit},peak_{unit},peak_frequency,bandwidth\n");
    let mut rows = Vec::with_capacity(NSYS);
    for (state, (s, name)) in states.iter().zip(names).enumerate() {
        let s = match degrees && ANGLE_STATES.contains(&state) {
            true => s.to_degrees(),
            false => *s,
        };
        let gain = |g: f64| if db { decibels(g) } else { g };
        let (slowest, peak) = (gain(s.slowest_gain), gain(s.peak_gain));
        let cell = |w: Option<f64>| w.map_or(String::new(), csv_number);
        let (at, bandwidth) = (cell(s.peak_frequency), cell(s.bandwidth));
        let gains = [slowest, peak].map(csv_number).join(",");
        let _ = writeln!(out, "{name},{gains},{at},{bandwidth}");
        let mut row = serde_json::json!({
            "state": name,
            "peak_frequency": s.peak_frequency,
            "bandwidth": s.bandwidth,
        });
        row[format!("slowest_{unit}")] = crate::solve::number(slowest);
        row[format!("peak_{unit}")] = crate::solve::number(peak);
        rows.push(row);
    }
    (out, rows)
}

/// `volar bode --loop`'s CSV and its own part of the JSON (T3169): a row per
/// gain margin (the factor, or its decibels with `db`), then one per phase
/// margin (degrees), each kind from the slowest frequency on. The closed
/// loop's own row follows them.
fn margins_table(margins: &LoopMargins, db: bool) -> (String, serde_json::Value) {
    let unit = if db { "db" } else { "factor" };
    let mut out = String::from("margin,frequency,value\n");
    let mut gains = Vec::with_capacity(margins.gain.len());
    for m in &margins.gain {
        let value = if db { decibels(m.factor) } else { m.factor };
        let _ = writeln!(out, "gain_{unit},{},{}", csv_number(m.w), csv_number(value));
        gains.push(serde_json::json!({ "frequency": m.w, unit: value }));
    }
    let mut phases = Vec::with_capacity(margins.phase.len());
    for m in &margins.phase {
        let _ = writeln!(out, "phase,{},{}", csv_number(m.w), csv_number(m.degrees));
        phases.push(serde_json::json!({ "frequency": m.w, "degrees": m.degrees }));
    }
    let own = serde_json::json!({ "gain_margins": gains, "phase_margins": phases });
    (out, own)
}

/// The CSV `csv` of a time history with a last column `damper`, a number of
/// `turned` for each row (T3359).
fn with_damper(csv: &str, turned: &[f64]) -> String {
    let mut lines = csv.lines();
    let mut out = format!("{},damper\n", lines.next().unwrap_or(""));
    for (line, turned) in lines.zip(turned) {
        let _ = writeln!(out, "{line},{}", csv_number(*turned));
    }
    out
}

/// `volar response --json` (T1296): the CSV `csv` (as `response_csv` or
/// `response_csv_degrees` wrote it) as `columns`, the header's names in
/// order, and `series`, each column's values by name, read back from the
/// CSV's own text (so they are the CSV's numbers bit for bit).
#[must_use]
pub fn response_json(csv: &str) -> serde_json::Value {
    let mut lines = csv.lines();
    let names: Vec<&str> = lines.next().unwrap_or("").split(',').collect();
    let mut series: Vec<Vec<serde_json::Value>> = vec![Vec::new(); names.len()];
    for line in lines {
        for (col, cell) in series.iter_mut().zip(line.split(',')) {
            col.push(if cell.is_empty() {
                serde_json::Value::Null
            } else {
                crate::solve::number(cell.parse().expect("the CSV's own number"))
            });
        }
    }
    serde_json::json!({
        "columns": names,
        "series": names
            .iter()
            .zip(series)
            .map(|(n, c)| ((*n).to_string(), serde_json::Value::Array(c)))
            .collect::<serde_json::Map<String, serde_json::Value>>(),
    })
}
