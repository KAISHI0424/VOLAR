//! `volar solve FILE.avl [--case N]` (task T350): one run case (trimmed by
//! EXEC's Newton loop when it needs trim, T759),
//! solved as a fresh AVL session would (the bodies set up about the case's
//! own reference point, see T098), printed as AVL's `FT` listing (and
//! FN, FS, FE, FB on request, T378), or as JSON (`--json`, T351).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use volar_aero::tpforc::FarFieldValues;
use volar_aero::{
    AxisOptions, BodyForceHeader, ForceOptions, OperatingPoint, Solution, TotalForceHeader,
    TotalForceValues, VariableColumn, VariableDerivative, body_axis_derivatives,
    body_axis_derivatives_text, body_force_row, body_forces_text, element_blocks,
    element_forces_text, force_derivatives, hinge_table, moment_derivatives, operating_point,
    references, stability_derivatives_text, stability_rates, stability_summary, strip_force_blocks,
    strip_forces_text, surface_force_rows, surface_forces_text, total_force_values,
    total_forces_text, variable_derivatives, vinfab,
};
use volar_aero::{Listing, SolvedState, body_moment_derivatives_text};
use volar_aero::{Session, TRIM_ITERATIONS, TrimStep, Trimmed, case_constraints, trim_listing};
use volar_aero::{
    body_axis_derivatives_mrf, body_moment_derivatives, body_moment_derivatives_mrf, image_planes,
    stability_derivatives_mrf, strip_forces_mrf, surface_forces_mrf, total_forces_mrf,
};
use volar_cli::critical::{CRITICAL_BAND, critical_bands};
use volar_geom::mesh::Mesh;
use volar_io::case::{Case, RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunGetError, RunTables, read_run_bytes};
use volar_io::run::tables::Constraint;
use volar_io::run::tables::Parameter;

use serde_json::{Value, json};
use volar_aero::pull_up::{PerG, Pull};
use volar_aero::side_flaps::SideFlap;
use volar_cli::by_surface;
use volar_cli::cli::CaseArg;
use volar_cli::decambered::DecamberedState;
use volar_cli::derivs_json::{Derivs, derivs_json, stability_parts};
use volar_cli::extend_polars::{Extended, extended, own_ends};
use volar_cli::hinge_json::{density_velocity, hinge_json, hinge_rows};
use volar_cli::modes_json::no_run_cases;
use volar_cli::names::no_design;
use volar_cli::per_g;
use volar_cli::shear_json::shear_json;
use volar_cli::solve_json::{
    SolvedCase, add_elements_json, add_pressures_json, run_title, solve_json,
};
pub(crate) use volar_cli::strip_polars::{
    Polars, clamp_note, clamped_json, polar_loads, read_polars, read_polars_with_flaps, strip_runs,
    turned_clamp_note,
};
use volar_cli::strip_polars::{
    ReRange, StripTables, add_drag_sources_json, add_side_json, add_state_json,
};
use volar_cli::trefftz_slopes;
use volar_cli::trim_convergence::TrimConvergence;
use volar_cli::trim_edit::{control_index, edit_default_constraints, edit_default_point};
use volar_cli::wake_cores;
use volar_io::avl::AvlFile;
use volar_io::run::pull_up::PullUp;

use crate::check::{error_text, solve_lines, warning_lines};

/// The run-case file `run` (the `.run` beside the `.avl` file, or the one
/// `--run` names) as AVL's start-up reads it, with its warnings
/// (`<run>:<line>: warning: ...`) printed on stderr; a missing file is
/// AVL's one default case. `Err` with the message when AVL would stop on
/// it. `quiet` (`--quiet`, T916) leaves the warnings out.
pub(crate) fn run_file(run: &Path, controls: &[&[u8]], quiet: bool) -> Result<RunFile, String> {
    let Ok(bytes) = std::fs::read(run) else {
        return Ok(RunFile::Missing);
    };
    let name = run.display().to_string();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(&bytes, &RunNames::new(controls), &mut tables);
    if !quiet {
        for w in &report.warnings {
            volar_cli::tell_line!("{name}:{}: warning: {}", w.line, w.message());
        }
    }
    match report.error {
        None => Ok(RunFile::Read { tables, report }),
        Some(RunGetError::ReadError { line, ref text }) => {
            if !quiet {
                volar_cli::tell_line!(
                    "{name}:{line}: warning: not a number: {text}; AVL 3.52 reads no run \
                     cases from the file and uses its default one"
                );
            }
            Ok(RunFile::ReadError { tables, report })
        }
        Some(RunGetError::AvlCrash { line }) => Err(format!(
            "{name}:{line}: error: a blank value or run-case index; AVL 3.52 stops with \
             \"Fortran runtime error: End of file\""
        )),
    }
}

/// T3322: on stderr, `volar check`'s note (`<run>:<line>: note: ...`) for
/// each run case of `case` in the file `run` that leaves out what the `.avl`
/// file gives (T3319), less the parameters `given` by options, and (T3939) for
/// each whose center of gravity lies far outside the airplane; none when
/// `quiet`.
pub(crate) fn left_out_notes(
    run: &Path,
    file: &AvlFile,
    case: &CaseArg,
    given: &[Parameter],
    quiet: bool,
) {
    let Ok(bytes) = std::fs::read(run) else {
        return;
    };
    if quiet {
        return;
    }
    let controls = file.control_name_bytes();
    let names = RunNames::new(&controls);
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(&bytes, &names, &mut tables);
    let asked = |k: usize| match case {
        CaseArg::One(one) => k == *one,
        CaseArg::All => true,
        CaseArg::List(ks) => ks.contains(&k),
    };
    for mut c in volar_io::run::read::left_out(&bytes, &names, &report, &file.header) {
        c.parameters.retain(|(p, _)| !given.contains(p));
        if asked(c.case) && !c.parameters.is_empty() {
            volar_cli::tell_line!("{}:{}: note: {}", run.display(), c.line, c.message());
        }
    }
    let far = volar_geom::far_center::FarCase::all(file, &bytes, &names, &report, &tables, given);
    for c in far.iter().filter(|c| asked(c.case)) {
        volar_cli::tell_line!("{}:{}: note: {}", run.display(), c.line, c.message);
    }
}

/// T4054: on stderr, `volar check`'s note for a reference point of the `.avl`
/// file `path` far outside the model, where no run case gives a center of
/// gravity in its place and no option either (`x_cg`, for its x).
pub(crate) fn far_point_notes(path: &Path, file: &AvlFile, run: &RunFile, x_cg: bool) {
    if !matches!(run, RunFile::Missing) {
        return;
    }
    let dir = path.parent().unwrap_or(Path::new(""));
    for doubt in volar_geom::reference_size::ReferenceDoubt::of_point(file, dir) {
        if !(x_cg && doubt.values() == ["Xref"]) {
            volar_cli::tell_line!("{}: note: {doubt}", path.display());
        }
    }
}

/// Runs `volar solve` (or `volar derivs`, T379): the listing on stdout; the
/// file's warnings and any error on stderr. Exit code 1 when the file
/// can't be read or is refused, when the run case doesn't exist, when
/// its trim fails, or when the solver stops.
pub fn run(path: &Path, case: CaseArg, overrides: &Overrides, listings: Listings) -> ExitCode {
    let command = if listings.check_solve {
        "check"
    } else if listings.loads.is_some() {
        "loads"
    } else if listings.survey.is_some() {
        "survey"
    } else if listings.pressures.is_some() {
        "pressures"
    } else if listings.grid.is_some() {
        "grid"
    } else if listings.as_run {
        "run"
    } else if listings.hinge {
        "hinge"
    } else if listings.shear {
        "shear"
    } else if listings.trim {
        "trim"
    } else if listings.derivs.is_some() {
        "derivs"
    } else {
        "solve"
    };
    let name = path.display().to_string();
    let fail = |msg: String| {
        volar_cli::tell_line!("volar {command}: {msg}");
        ExitCode::FAILURE
    };
    if !listings.json && listings.elements.is_some_and(|e| e.needs_json()) {
        return fail(
            "--elements=gamma,force,pressure adds to the JSON: give --json too".to_string(),
        );
    }
    // `volar loads`, `survey` and `pressures` for several cases (T942,
    // T3033): `--output` is a folder.
    let case_file = listings
        .case_file()
        .filter(|_| !matches!(case, CaseArg::One(_)));
    if let (Some((what, ext)), None) = (case_file, &listings.output) {
        return fail(format!(
            "several run cases need --output DIR: each case's {what} into DIR/NAME_case<k>.{ext}"
        ));
    }
    // `--output FILE` (T904): refuse an existing file before any work
    // unless `--force`.
    if let Some(out) = &listings.output
        && case_file.is_none()
        && !listings.force
        && std::fs::symlink_metadata(out).is_ok()
    {
        return fail(format!(
            "{} exists; add --force to replace it",
            out.display()
        ));
    }
    // T1580: and the grid's Parquet file; T2972: and `--mrf FILE`.
    let parquet = listings.grid.as_ref().and_then(|g| g.parquet.as_deref());
    for file in [parquet, listings.mrf_file.as_deref()] {
        if let Some(msg) = refuse_existing(file.map(|p| (p, listings.force))) {
            return fail(msg);
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return fail(format!("can't read {name}: {e}")),
    };
    let dir = path.parent().unwrap_or(Path::new(""));
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = match volar_geom::input::load_avl_bytes(&bytes, dir) {
        Ok(f) => f,
        Err(e) => {
            let _ = std::io::stderr()
                .lock()
                .write_all(&error_text(&name, &bytes, latin1, &e));
            return ExitCode::FAILURE;
        }
    };
    if listings.trefftz_slopes
        && let Some(why) = trefftz_slopes::refused(&file)
    {
        return fail(format!("--trefftz-slopes: {name}: {why}"));
    }
    if !listings.quiet {
        // `volar check --solve` has its own notes.
        let lines = if listings.check_solve {
            warning_lines(&name, &file, latin1)
        } else {
            solve_lines(&name, &file, latin1)
        };
        let _ = std::io::stderr().lock().write_all(&lines);
    }
    // `--run FILE` (T903): that file instead of the `.run` beside the
    // `.avl` file, and it must exist.
    let run_path = match &listings.run {
        Some(p) => {
            if let Err(e) = std::fs::read(p) {
                return fail(format!("can't read {}: {e}", p.display()));
            }
            p.clone()
        }
        None => companion_path(path, "run"),
    };
    let run = match run_file(&run_path, &file.control_name_bytes(), listings.quiet) {
        Ok(r) => r,
        Err(msg) => {
            volar_cli::tell_line!("{msg}");
            return ExitCode::FAILURE;
        }
    };
    // T3322: `volar check --solve` has them on stdout.
    if !listings.check_solve {
        let given = [
            (overrides.x_cg.or(overrides.static_margin)).map(|_| Parameter::XCg),
            overrides.mach.map(|_| Parameter::Mach),
        ];
        let given: Vec<Parameter> = given.into_iter().flatten().collect();
        left_out_notes(&run_path, &file, &case, &given, listings.quiet);
        if !listings.quiet {
            far_point_notes(path, &file, &run, given.contains(&Parameter::XCg));
        }
    }
    let mesh = match Mesh::from_avl(&file, dir, latin1) {
        Ok(m) => m,
        Err(e) => return fail(format!("can't build the vortex lattice of {name}: {e}")),
    };
    let control_names = file.control_names();
    let mut controls = Vec::new();
    for (wanted, deg) in &overrides.controls {
        match control_index(&control_names, wanted, &name) {
            Ok(i) => controls.push((i, *deg)),
            Err(why) => return fail(format!("--control {wanted}={deg}: {why}")),
        }
    }
    // T1631: controls trimmed to zero moment.
    let moment_zero = match volar_cli::trim_edit::resolve_zero_moments(
        &overrides.zero_moments,
        &controls,
        &control_names,
        &name,
    ) {
        Ok(m) => m,
        Err(msg) => return fail(msg),
    };
    const RATE_FLAGS: [&str; 3] = ["--roll-rate", "--pitch-rate", "--yaw-rate"];
    let rate_flag = (0..3)
        .find(|&i| overrides.rates[i].is_some())
        .map(|i| RATE_FLAGS[i]);
    let level = overrides.velocity.is_some() || overrides.load_factor.is_some();
    if (level || listings.per_g || !moment_zero.is_empty() || rate_flag.is_some())
        && !matches!(run, RunFile::Read { .. })
    {
        let flag = if overrides.velocity.is_some() {
            "--velocity"
        } else if level {
            "--load-factor"
        } else if let Some(f) = rate_flag {
            f
        } else if moment_zero.is_empty() {
            return fail(format!(
                "--per-g takes the speed and the weight of a run case of a .run file, and {name} has \
                 none ({} can't be read)",
                run_path.display()
            ));
        } else {
            overrides.zero_moments[0].2
        };
        return fail(format!(
            "{flag} changes a run case of a .run file, and {name} has none ({} can't be read)",
            run_path.display()
        ));
    }
    // T1631: the run case's mass, gravity and density defaults and length
    // unit for --velocity, as C1 takes them (MASGET's, MASINI's without a
    // .mass file).
    let mass_file = volar_io::mass::read_mass_file(&volar_cli::mass_file::path_for(path)).ok();
    let mass = volar_io::run::mass::MassValues::from_file(mass_file.as_ref());
    // T3946: two speeds.
    if let (Some(v), true) = (listings.per_g_speed, level) {
        let flag = if overrides.velocity.is_some() {
            "--velocity"
        } else {
            "--load-factor"
        };
        return fail(format!(
            "--per-g={v} gives a speed for the state of --state-from; with {flag} --per-g takes the \
             speed of the trim"
        ));
    }
    // T3893, T3943: a pull-up needs the weight and the speed.
    let pull_up = match overrides.load_factor {
        Some(n) => Some(format!("--load-factor {n}")),
        None => listings.per_g.then(|| "--per-g".to_string()),
    };
    if let (Some(flag), RunFile::Read { tables, .. }) = (pull_up, &run) {
        let cases = case_numbers(&case, &run);
        for k in cases.into_iter().filter(|k| (1..=tables.nrun).contains(k)) {
            let speed = overrides.velocity.or(listings.per_g_speed);
            if let Some(what) = volar_cli::trim_edit::load_factor_lacks(tables, k, speed, &mass) {
                let give = if what == "velocity" {
                    "; give one with --velocity"
                } else {
                    ""
                };
                return fail(format!(
                    "{flag}: run case {k} of {} has no {what} above zero{give}",
                    run_path.display()
                ));
            }
        }
    }
    let design_names = file.design_names();
    let mut deldes = vec![0.0; mesh.n_designs];
    for (wanted, value) in &overrides.designs {
        match design_names.iter().position(|d| d == wanted) {
            Some(i) => deldes[i] = *value,
            None => {
                let why = no_design(&name.to_string(), wanted, &design_names);
                return fail(format!("--design {wanted}={value}: {why}"));
            }
        }
    }
    // T2727: the stall model reads flap tables too.
    let read = if listings.decamber {
        read_polars_with_flaps
    } else {
        read_polars
    };
    let polars = match &listings.polars {
        Some(p) => match read(p, &file, path) {
            Ok(mut polars) => {
                polars.span.karman_tsien = listings.karman_tsien;
                // T1354: Lock's wave drag over each strip's profile drag.
                if let Some(kappa) = listings.wave_drag {
                    match volar_aero::polar::WaveDrag::new(&file, &mesh, dir, kappa) {
                        Ok(w) => polars.span.wave_drag = Some(w),
                        Err(msg) => return fail(format!("--wave-drag: {msg}")),
                    }
                }
                Some(polars.with_mesh(&mesh))
            }
            Err(msg) => return fail(msg),
        },
        None => None,
    };
    let carried = match &polars {
        Some(p) if listings.extend_polars => match extended((&p.span, &p.flaps)) {
            Ok(on) => {
                let command = if listings.trim { "trim" } else { "solve" };
                volar_cli::tell_line!("volar {command}: {}", on.2.note());
                Some(on)
            }
            Err(msg) => return fail(format!("--extend-polars: {msg}")),
        },
        _ => None,
    };
    let model = Model {
        path,
        polars,
        carried,
        deldes,
        run_path,
        name: &name,
        file: &file,
        mesh: &mesh,
        latin1,
        run: &run,
        overrides,
        controls,
        moment_zero,
        mass,
        sink: listings
            .output
            .as_ref()
            .map(|_| std::cell::RefCell::new(String::new())),
        listings,
        mrf_text: std::cell::RefCell::new(String::new()),
        stalls: std::cell::RefCell::new(Vec::new()),
        stages: std::cell::RefCell::new(Vec::new()),
        setup: volar_cli::last_setup::LastSetup::default(),
        setup_shared: std::cell::Cell::new(false),
        grid_failed: std::cell::Cell::new((0, 0)),
        balanced: std::cell::RefCell::default(),
    };
    if model.listings.check_solve {
        return model.check_cases(&run);
    }
    // T1509-T1512: every command of this family (`volar check --solve`
    // has its own report, T1181) names the polars that roll and yaw a
    // symmetric airplane, or can't be a section's (T3932), once per run.
    if let (Some(p), Some(side), false) =
        (&model.polars, &model.listings.polars, model.listings.quiet)
        && model.command() != "volar check"
    {
        warn_polars(model.command(), side, p, &file);
    }
    // T2782: the listings have no line for them, as AVL's have none.
    if !model.listings.quiet {
        volar_cli::force_options::note(model.command(), model.listings.forces);
    }
    if let Some((_, ext)) = case_file {
        return model.case_files(case, &run, ext, &fail);
    }
    // T2972: a file of `--mrf DIR` that exists refuses the whole run.
    if let Some(folder) = &model.listings.mrf {
        for file in case_numbers(&case, &run)
            .iter()
            .flat_map(|&k| mrf_files(folder, k))
        {
            if let Some(msg) = refuse_existing(Some((&file, model.listings.force))) {
                return fail(msg);
            }
        }
    }
    let mut code = model.print_cases(case, &run, &fail);
    // `volar grid` (T950): the table is written whole, failed states with
    // their error; then exit code 1.
    if let (failed @ 1.., total) = model.grid_failed.get() {
        code = fail(format!(
            "{failed} of {total} state{} failed to solve (see the table's error column)",
            if total == 1 { "" } else { "s" }
        ));
    }
    // `--output FILE` (T904): what would have gone to stdout, if anything.
    if let (Some(out), Some(sink)) = (&model.listings.output, &model.sink) {
        let text = sink.borrow();
        if !text.is_empty() {
            // `volar pressures --format avl` writes AVL's own cpoml.dat.
            let avls = model.listings.pressures == Some(Some(volar_cli::cli::PressureFormat::Avl));
            let bytes = crate::check::file_text(&text, avls && model.latin1);
            let written = volar_cli::output::write_file(out, bytes, model.listings.force);
            if let Err(e) = written {
                return fail(format!("can't write {}: {e}", out.display()));
            }
        }
    }
    code
}

/// The run cases `case` asks for (none only for all of a file without any).
fn case_numbers(case: &CaseArg, run: &RunFile) -> Vec<usize> {
    match case {
        CaseArg::One(k) => vec![*k],
        CaseArg::List(ks) => ks.clone(),
        CaseArg::All => match run {
            RunFile::Read { tables, .. } => (1..=tables.nrun).collect(),
            _ => vec![1],
        },
    }
}

/// The files `--mrf DIR` writes for run case `case`: FT, ST, SB, SM, FN, FS.
fn mrf_files(folder: &Path, case: usize) -> [std::path::PathBuf; 6] {
    ["ft", "st", "sb", "sm", "fn", "fs"].map(|kind| folder.join(format!("{kind}-{case}.txt")))
}

/// After `--decamber`'s error for a strip past its polar's end (T3659).
const EXTENDED_DOES: &str = "this state solves with --extend-polars, which carries the polars that end past stall on to 90 deg";

impl Model<'_> {
    /// The listings of the run cases asked for, on stdout or into
    /// `--output`'s text; failures through `fail`.
    fn print_cases(
        &self,
        case: CaseArg,
        run: &RunFile,
        fail: &dyn Fn(String) -> ExitCode,
    ) -> ExitCode {
        let model = self;
        let command = &self.command()["volar ".len()..];
        if model.listings.json {
            return model.print_json(case);
        }
        // T1461: a listing solved with swept polars (the side file's
        // `swept` line) says so in one line before the listings; plain
        // polars and no polars leave AVL's listings as they are. Not on
        // the CSV or JSON of `volar grid` and `volar loads`, nor in `volar
        // check --solve`'s summary.
        let l = &model.listings;
        let avl_text = !l.check_solve && l.grid.is_none() && l.loads.is_none() && !l.loads_json;
        if let (Some(p), Some(side)) = (&model.polars, &l.polars)
            && p.swept
            && avl_text
        {
            model.emit(&volar_cli::strip_polars::swept_header(side));
        }
        // `volar shear --mrf FILE` (T734): the MRF text of every case solved,
        // written once they are all done.
        let write_mrf = || match &model.listings.mrf_file {
            Some(out) => {
                volar_cli::output::write_file(out, model.avl_bytes(&model.mrf_text.borrow()), true)
                    .map_err(|e| format!("can't write {}: {e}", out.display()))
            }
            None => Ok(()),
        };
        match case {
            CaseArg::One(case) => match model.timed_listing(case) {
                Ok(text) => {
                    model.emit(&text);
                    if let Err(msg) = write_mrf() {
                        return fail(msg);
                    }
                }
                Err(Stop::TrimFailed(why)) => return fail(why),
                Err(Stop::Error(msg)) => return fail(msg),
            },
            CaseArg::All | CaseArg::List(_) => {
                let cases = case_numbers(&case, run);
                if cases.is_empty() {
                    return fail(no_run_cases(&model.run_path.display().to_string()));
                }
                let n = cases.len();
                let mut skipped = 0;
                for case in cases {
                    match model.timed_listing(case) {
                        Ok(text) => {
                            model.emit(&text);
                        }
                        Err(Stop::TrimFailed(why)) => {
                            volar_cli::tell_line!("volar {command}: skipped {why}");
                            let row = format!(" {case:6}  not trimmed\n");
                            model.stalls.borrow_mut().push(row);
                            skipped += 1;
                        }
                        Err(Stop::Error(msg)) => return fail(msg),
                    }
                }
                if let Err(msg) = write_mrf() {
                    return fail(msg);
                }
                if n > 1 && model.listings.decamber {
                    let rows = model.stalls.borrow();
                    model.emit(&volar_cli::decambered::summary_block(&rows));
                }
                if skipped > 0 {
                    let cases = |k: usize| format!("{k} run case{}", if k == 1 { "" } else { "s" });
                    return fail(format!(
                        "{} of {} failed to trim and {} skipped",
                        skipped,
                        cases(n),
                        if skipped == 1 { "was" } else { "were" }
                    ));
                }
            }
        }
        ExitCode::SUCCESS
    }

    /// `text` on stdout, or into `--output`'s text; false when stdout
    /// can't take it.
    fn emit(&self, text: &str) -> bool {
        match &self.sink {
            Some(sink) => {
                sink.borrow_mut().push_str(text);
                true
            }
            None => volar_cli::output::out().write_all(text.as_bytes()).is_ok(),
        }
    }
}

/// What `--alpha`, `--beta`, `--mach` and `--control` set (task T381).
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    /// Alpha, degrees, set directly.
    pub alpha: Option<f64>,
    /// Beta, degrees, set directly.
    pub beta: Option<f64>,
    /// The Mach number.
    pub mach: Option<f64>,
    /// Control deflections by name, degrees, set directly.
    pub controls: Vec<(String, f64)>,
    /// Design variables by name (`DELDES`; T917), the rest zero.
    pub designs: Vec<(String, f64)>,
    /// `volar trim --cl X` (T914): alpha trimmed to this lift coefficient.
    pub cl: Option<f64>,
    /// `volar trim --velocity V` (T1631): level flight at this velocity, as
    /// the C1 menu's `V` sets it (the CL from the run case's weight).
    pub velocity: Option<f64>,
    /// `volar trim --load-factor N` (T3893): a pull-up at N times the weight.
    pub load_factor: Option<f64>,
    /// `volar trim --cm-zero`, `--roll-zero`, `--yaw-zero` (T1631): each
    /// control driven to zero of that moment, with the option's name.
    pub zero_moments: Vec<(Constraint, String, &'static str)>,
    /// `volar derivs --roll-rate`, `--pitch-rate`, `--yaw-rate` (T1649):
    /// p'b/2V, qc/2V and r'b/2V set directly, as a .run file's rate lines.
    pub rates: [Option<f64>; 3],
    /// `volar trim --cg` (T3313): the x of the center of gravity.
    pub x_cg: Option<f64>,
    /// `volar trim --static-margin` (T3889): the center of gravity at this
    /// static margin of each case's own trim, in percent of `Cref`.
    pub static_margin: Option<f64>,
}

/// Why one run case printed no listing.
enum Stop {
    /// EXEC's Newton loop stopped without trimming the case (T759):
    /// `run case N of X.run: <AVL's message>`; `--case all` skips it.
    TrimFailed(String),
    /// Any other error, as printed after `volar solve: `.
    Error(String),
}

/// `--timing`'s stage names (T355), in the order they run.
pub const SETUP_STAGE: &str = "setup (AIC, LU, unit solutions, velocity matrices)";
/// The solve at the state.
pub const SOLVE_STAGE: &str = "solve (GAMSUM, VELSUM, forces)";
/// EXEC's whole trim, instead of the two above.
pub const TRIM_STAGE: &str = "trim (EXEC: setup and Newton steps)";
/// The setup and the trim of a run case at the last case's Mach number and
/// reference point, whose setup serves it too (T3623).
pub const SHARED_SETUP_STAGE: &str = "setup (an earlier run case's)";
pub const SHARED_TRIM_STAGE: &str = "trim (EXEC: Newton steps on an earlier run case's setup)";
/// The names of `--whole-angles`' totals.
const TOTAL_NAMES: [&str; 7] = [
    "CLtot", "CYtot", "CDtot", "CDind", "Cltot", "Cmtot", "Cntot",
];

/// A row of `--whole-angles` (T3234): AVL's number `a`, that with the
/// controls turned by their whole angles, `b`, and what `b` is above `a`.
fn beside(name: &str, a: f64, b: f64) -> String {
    // Round-off prints as 0, whatever its sign.
    let shown = |x: f64| if x.abs() < 5e-8 { 0.0 } else { x };
    let (a, b, d) = (shown(a), shown(b), shown(b - a));
    let mut out = format!("{name} {a:>12.7} {b:>14.7} {d:>14.7}");
    if a != 0.0 && d != 0.0 {
        out += &format!(" ({:+.2} %)", 100.0 * d / a.abs());
    }
    out + "\n"
}

/// `--convergence`'s setup and solve at twice the vortex counts (T1601).
pub const CONVERGENCE_STAGE: &str = "mesh convergence (setup and solve at twice the counts)";
/// The listings' text, after the solve.
pub const LISTING_STAGE: &str = "listings";
/// `volar grid --timing`'s stage of every state's setup and solve (T953).
pub const GRID_STAGE: &str = "grid (setups and solves of every state)";

/// One run case solved.
struct Solved {
    /// The run case, from 1.
    case: usize,
    point: OperatingPoint,
    solution: Solution,
    values: TotalForceValues,
    /// The run case's title as the FT listing prints it.
    run_title: String,
    /// EXEC's Newton steps when the case was trimmed (T758), else none.
    steps: Vec<TrimStep>,
    /// `--polars` (T1171): the strips whose lookups went past a table's
    /// edge at the solved state; empty without `--polars`.
    clamps: volar_aero::polar::StripClamps,
}

/// A loaded configuration and its run cases.
struct Model<'a> {
    path: &'a Path,
    /// The run-case file read (`--run`, or the `.run` beside the file).
    run_path: PathBuf,
    name: &'a str,
    file: &'a AvlFile,
    mesh: &'a Mesh,
    /// Whether the file's bytes were read as Latin-1.
    latin1: bool,
    run: &'a RunFile,
    overrides: &'a Overrides,
    /// T1631: controls driven to zero of a moment (control index, constraint).
    moment_zero: Vec<(usize, Constraint)>,
    /// T1631: the mass file's values (`MassValues::from_file`) for --velocity.
    mass: volar_io::run::mass::MassValues,
    /// `overrides.controls` by control index.
    controls: Vec<(usize, f64)>,
    /// `DELDES`: `overrides.designs` by design index, the rest zero.
    deldes: Vec<f64>,
    listings: Listings,
    /// The MRF files of `listings.listing` for each case solved, in
    /// order, when `listings.mrf_file` is set.
    mrf_text: std::cell::RefCell<String>,
    /// `--output FILE` (T904): the text that would go to stdout.
    sink: Option<std::cell::RefCell<String>>,
    /// `--decamber`'s line of each case solved, for the block after the last
    /// of several (T3660).
    stalls: std::cell::RefCell<Vec<String>>,
    /// `--timing` (T355): the stages of the case being solved, in order.
    stages: std::cell::RefCell<Vec<(&'static str, std::time::Duration)>>,
    /// The last setup, for the next run case or listing at its Mach number
    /// and reference point (T3623), and whether the last one asked for was it.
    setup: volar_cli::last_setup::LastSetup,
    setup_shared: std::cell::Cell<bool>,
    /// `volar grid` (T950): the states that failed to solve, and how many
    /// the table holds.
    grid_failed: std::cell::Cell<(usize, usize)>,
    /// `--static-margin` (T3889): the place of the center of gravity of each
    /// case ([`Self::balance`]).
    balanced: std::cell::RefCell<std::collections::BTreeMap<usize, f64>>,
    /// `--polars FILE` (T1032), read.
    polars: Option<Polars>,
    /// `--extend-polars` (T3655): they and their flap tables carried on, for
    /// `--decamber` only, and what is made up in them.
    carried: Option<(volar_aero::polar::SpanPolars, Vec<SideFlap>, Extended)>,
}

/// The listings `volar solve` prints after the total forces (task T378),
/// in this order: AVL's FN, FS, FE and FB; or JSON instead (T351).
#[derive(Debug, Clone, Default)]
pub struct Listings {
    /// Print the solved cases as one JSON object instead of text.
    pub json: bool,
    /// FN: the forces of each surface.
    pub surfaces: bool,
    /// FS: the forces of each strip.
    pub strips: bool,
    /// FE: the vortex strengths and loads of each element.
    pub elements: Option<volar_cli::solve_json::Elements>,
    /// FB: the forces of each body.
    pub bodies: bool,
    /// `volar derivs` (T379): the derivative listing printed after FT.
    pub derivs: Option<Derivs>,
    /// `volar hinge` (T380): AVL's HM table alone, instead of FT.
    pub hinge: bool,
    /// `volar shear` (T705): names the command in messages; `listing`
    /// holds VM.
    pub shear: bool,
    /// `volar trim` (T738): every case goes through EXEC, a direct one
    /// too (its one step), as OPER's X command does.
    pub trim: bool,
    /// `--trace` (T758): EXEC's iteration listing before each trimmed
    /// case's totals.
    pub trace: bool,
    /// `--mrf DIR` (T717): also write AVL's machine-readable files of
    /// each solved case into this folder.
    pub mrf: Option<std::path::PathBuf>,
    /// `--listing CMD` (T748): print these listings (through
    /// `SolvedState`) instead of the default text.
    pub listing: Vec<Listing>,
    /// `volar shear --mrf FILE` (T734): also write the MRF file of each
    /// listing in `listing` of every case solved into this file.
    pub mrf_file: Option<std::path::PathBuf>,
    /// `--run FILE` (T903): read the run cases from this file instead of
    /// the `.run` file beside the `.avl` file.
    pub run: Option<std::path::PathBuf>,
    /// `--output FILE` (T904): write the listing (or JSON) to this file
    /// instead of stdout.
    pub output: Option<std::path::PathBuf>,
    /// `--force` (T904): replace an existing `--output` file.
    pub force: bool,
    /// `volar trim --max-iterations N` (T910): EXEC's iteration limit
    /// instead of AVL's `NITMAX` (20).
    pub max_iterations: Option<usize>,
    /// `--quiet` (T916): no `.avl` or `.run` warnings on stderr.
    pub quiet: bool,
    /// `volar run FILE.run` (T114): `volar solve --case all` under its own
    /// name (messages say `volar run:`).
    pub as_run: bool,
    /// `volar loads` (T994): instead of FT, every load of the state
    /// (`Prepared::loads`) times this dynamic pressure, as
    /// `volar_aero::loads::write_csv` writes them.
    pub loads: Option<f64>,
    /// `volar loads --json` (T1210): the loads as one JSON object instead
    /// of the CSV (docs/schema/loads.schema.json).
    pub loads_json: bool,
    /// `volar loads --resultant` (T1164): each kind's summed force and its
    /// moment about the reference point on stderr.
    pub loads_resultant: bool,
    /// `volar loads --couples` (T1118, with `--polars`): a `couple` line
    /// per strip with its section moment after the other loads.
    pub loads_couples: bool,
    /// `volar loads --per-strip` (T2664): one force and moment per strip
    /// instead of one force per vortex, the moment about this fraction of
    /// the strip's chord (`--at`, T2666).
    pub loads_per_strip: Option<f64>,
    /// `volar survey` (T2792): instead of FT, the velocities at these
    /// points.
    pub survey: Option<(Vec<volar_geom::Vec3>, volar_cli::survey::SurveyFormat)>,
    /// `volar pressures` (T2799): instead of FT, the pressures on the
    /// outer surfaces in this format.
    pub pressures: Option<Option<volar_cli::cli::PressureFormat>>,
    /// `volar shear --torsion` (T2668): each station's torsional moment
    /// about this fraction of the chord (`--at`).
    pub torsion: Option<f64>,
    /// `volar solve --timing` (T355): each case's stage times on stderr.
    pub timing: bool,
    /// `volar check --solve` (T941): solve every run case and print what
    /// went wrong as check diagnostics instead of any listing.
    pub check_solve: bool,
    /// `volar grid` (T950): instead of FT, the sweep table about the
    /// case's state.
    pub grid: Option<Grid>,
    /// `volar solve --polars FILE` (T1032), `volar trim --polars FILE`
    /// (T1105) and `volar grid --polars FILE` (T1104): each strip's
    /// profile drag and section moment from the section polars this side
    /// file names
    /// (`volar_aero::polar::solve_with_span_polars_clamps`, and
    /// `volar_aero::exec::exec_with_polars` for a trim).
    pub polars: Option<PathBuf>,
    /// `volar solve/trim --polars FILE --karman-tsien` (T1339): read the
    /// polars with the Karman-Tsien rule
    /// (`volar_aero::polar::SpanPolars::karman_tsien`).
    pub karman_tsien: bool,
    /// `volar solve/trim --polars FILE --wave-drag KAPPA` (T1354): Lock's
    /// wave drag with Korn's technology factor KAPPA
    /// (`volar_aero::polar::SpanPolars::wave_drag`).
    pub wave_drag: Option<f64>,
    /// `volar solve/trim/grid --karman-tsien --kappa KAPPA` (T1379): the
    /// critical Mach checks' technology factor without `--wave-drag`.
    pub kappa: Option<f64>,
    /// `volar solve --critical-mach` (T1338): every strip's Korn critical
    /// Mach number after the listings, or in the JSON's strips.
    pub critical_mach: bool,
    /// `volar solve --decamber` (T1592): the strips' stall margins by
    /// decambering onto `polars`, after the listings.
    pub decamber: bool,
    /// `volar solve/trim --decamber --extend-polars` (T3655): with the polars
    /// that end past stall carried on to 90 degrees.
    pub extend_polars: bool,
    /// `volar solve --convergence` (T1601), or `volar trim`'s at the trimmed
    /// state (T3205): CL and CDind against their Richardson estimates from a mesh at twice the vortex counts, after
    /// the listings.
    pub convergence: bool,
    /// `volar trim --trim-convergence` (T3212): the trimmed angles and
    /// deflections against their Richardson estimates from the case trimmed on
    /// a mesh at twice the vortex counts, after the listings.
    pub trim_convergence: bool,
    /// `volar solve --whole-angles` (T3234): the totals with the controls
    /// turned by their whole angles beside AVL's, after the listings.
    pub whole_angles: bool,
    /// `volar trim --whole-angles` (T3246): the case trimmed again with the
    /// controls turned by their whole angles, after the listings.
    pub whole_angle_trim: bool,
    /// `volar derivs --by-surface` (T3272): what each surface and body adds
    /// to every derivative, after the ST or SM listing.
    pub by_surface: bool,
    /// `volar derivs --per-g` (T3943): what one g more in a pull-up asks of
    /// each control, and the maneuver point.
    pub per_g: bool,
    /// `--per-g=V` (T3946): the speed of that pull-up, in place of the run case's.
    pub per_g_speed: Option<f64>,
    /// `volar derivs --wake-cores` (T3016): the neutral point without vortex
    /// cores where those of a wake reach another surface.
    pub wake_cores: bool,
    /// `volar derivs --trefftz-slopes` (T3151).
    pub trefftz_slopes: bool,
    /// `volar derivs --alpha-dot` (T1106): VOLAR's alpha-dot block
    /// (`volar_aero::operx::alpha_dot_text`) after the ST listing.
    pub alpha_dot: bool,
    /// With `alpha_dot`: the lags along the freestream
    /// (`volar_aero::lag::alpha_dot_derivatives_along`,
    /// `beta_dot_derivatives_along`, T1315) instead of x.
    pub lag_along: bool,
    /// `volar derivs --lag-pairs` (T1331): with `alpha_dot`, the lag pairs
    /// by surface name (`volar_aero::lag::lag_distances_named`) instead of
    /// the COMPONENT rule.
    pub lag_pairs: Vec<(String, String)>,
    /// `--trailing-legs`, `--no-profile-drag` and `--body-velocity`
    /// (T2782): OPER's force options `T`, `V` and `N`.
    pub forces: ForceOptions,
}

/// `command`'s stderr lines for the section polars `polars` read from `side`
/// for `file` ([`Polars::warnings`]).
pub(crate) fn warn_polars(command: &str, side: &Path, polars: &Polars, file: &AvlFile) {
    for w in polars.warnings(side, file) {
        volar_cli::tell_line!("{command}: warning: {w}");
    }
}

/// T1523: the refusal of an existing `--output` FILE without `--force`,
/// before any work, as the listings refuse it (T904): `FILE exists; add
/// --force to replace it`.
pub(crate) fn refuse_existing(output: Option<(&Path, bool)>) -> Option<String> {
    match output {
        Some((out, false)) if std::fs::symlink_metadata(out).is_ok() => Some(format!(
            "{} exists; add --force to replace it",
            out.display()
        )),
        _ => None,
    }
}

/// T1522: `text` on standard output, or with `output` = (FILE, force)
/// into FILE as `--output` writes a listing (T904: an existing file is
/// refused unless `force`). `Err` holds the message (`can't write ...`)
/// or is empty when stdout can't be written.
pub(crate) fn emit(text: &str, output: Option<(&Path, bool)>) -> Result<(), String> {
    match output {
        None => volar_cli::output::out()
            .write_all(text.as_bytes())
            .map_err(|_| String::new()),
        Some((out, force)) => {
            let written = volar_cli::output::write_file(out, text.as_bytes(), force);
            written.map_err(|e| format!("can't write {}: {e}", out.display()))
        }
    }
}

/// `read_polars`, then the tables read with the Karman-Tsien rule when
/// `karman_tsien` is set (`--karman-tsien`, T1341).
pub(crate) fn read_polars_kt(
    side: &Path,
    file: &AvlFile,
    avl_path: &Path,
    karman_tsien: bool,
) -> Result<Polars, String> {
    let mut polars = read_polars(side, file, avl_path)?;
    polars.span.karman_tsien = karman_tsien;
    Ok(polars)
}

/// `--wave-drag KAPPA` (T1354, T1355): `polars` with Lock's wave drag
/// for `mesh`'s strips (the airfoils read beside `avl_path`); unchanged
/// without a KAPPA. The polars are first put on `mesh`
/// ([`Polars::with_mesh`]: swept when the side file says so, T1456).
pub(crate) fn with_wave_drag(
    mut polars: Polars,
    file: &AvlFile,
    mesh: &Mesh,
    avl_path: &Path,
    kappa: Option<f64>,
) -> Result<Polars, String> {
    // T1456: the side file's `swept` line.
    polars = polars.with_mesh(mesh);
    if let Some(kappa) = kappa {
        let dir = avl_path.parent().unwrap_or(Path::new(""));
        polars.span.wave_drag = Some(
            volar_aero::polar::WaveDrag::new(file, mesh, dir, kappa)
                .map_err(|e| format!("--wave-drag: {e}"))?,
        );
    }
    Ok(polars)
}

/// One resultant of `volar loads --resultant` (T1164): the kind
/// (`surface`, `viscous`, `body`, `couple` or `total`), the summed force
/// and its moment.
type Resultant = (&'static str, [f64; 3], [f64; 3]);

/// `volar loads --resultant` (T1164): for each kind of load present
/// (surface, viscous, body, couple), then for all of them (`total`), the
/// summed force and its moment about `about` (`sum (point - about) x
/// force`; a couple (T1118) adds its moment and no force). With
/// `polars` (T1271) the couple line is always there (zero when no strip
/// has a section moment), so the total moment holds the section moments.
fn resultants(loads: &[volar_aero::loads::Load], about: [f64; 3], polars: bool) -> Vec<Resultant> {
    use volar_aero::loads::Load;
    let parts = |l: &Load| match l {
        Load::Surface(e) => ("surface", e.point, e.force),
        Load::Viscous(v) => ("viscous", v.point, v.force),
        Load::Body(b) => ("body", b.point, b.force),
        Load::Couple(c) => ("couple", c.point, c.moment),
    };
    let sum = |keep: &dyn Fn(&str) -> bool| {
        let (mut f, mut m) = ([0.0; 3], [0.0; 3]);
        for (kind, p, g) in loads.iter().map(parts).filter(|(k, _, _)| keep(k)) {
            let g = [g.x, g.y, g.z];
            if kind == "couple" {
                for k in 0..3 {
                    m[k] += g[k];
                }
                continue;
            }
            let r = [p.x - about[0], p.y - about[1], p.z - about[2]];
            for k in 0..3 {
                f[k] += g[k];
            }
            m[0] += r[1] * g[2] - r[2] * g[1];
            m[1] += r[2] * g[0] - r[0] * g[2];
            m[2] += r[0] * g[1] - r[1] * g[0];
        }
        (f, m)
    };
    let mut out = Vec::new();
    for kind in ["surface", "viscous", "body", "couple"] {
        if loads.iter().any(|l| parts(l).0 == kind) || (polars && kind == "couple") {
            let (f, m) = sum(&|k| k == kind);
            out.push((kind, f, m));
        }
    }
    let (f, m) = sum(&|_| true);
    out.push(("total", f, m));
    out
}

/// The stderr lines of [`resultants`] for run case `case`, one each, the
/// numbers in full precision (`{:e}`: they read back to the same bits).
fn resultant_text(case: usize, res: &[Resultant]) -> String {
    res.iter()
        .map(|(name, f, m)| {
            format!(
                "volar loads: case {case}: {name} force {:e} {:e} {:e} moment {:e} {:e} {:e}\n",
                f[0], f[1], f[2], m[0], m[1], m[2]
            )
        })
        .collect()
}

/// `volar loads --resultant` (T1301): the `total` line of [`resultants`]
/// as coefficients in AVL's body axes (x forward, z down: a half turn
/// about y from the geometry axes), so it reads against the FT listing:
/// CX, CY, CZ = the force over `q` Sref plus the run case's baseline
/// drag `cdref` along the freestream `wind` (as AVL adds `CDREF` to
/// `CFTOT`; it is no load, and it adds no moment), Cl and Cn = the moment
/// over `q` Sref Bref, Cm = over `q` Sref Cref.
fn resultant_coefficients(
    res: &[Resultant],
    q: f64,
    refs: volar_aero::sfforc::References,
    (cdref, wind): (f64, volar_geom::Vec3),
) -> [f64; 6] {
    let (_, f, m) = res.last().expect("resultants end with the total");
    let qs = q * refs.sref;
    [
        -(f[0] / qs + cdref * wind.x),
        f[1] / qs + cdref * wind.y,
        -(f[2] / qs + cdref * wind.z),
        -m[0] / (qs * refs.bref),
        m[1] / (qs * refs.cref),
        -m[2] / (qs * refs.bref),
    ]
}

/// The names of [`resultant_coefficients`]' numbers, in order.
const COEFFICIENT_NAMES: [&str; 6] = ["CX", "CY", "CZ", "Cl", "Cm", "Cn"];

/// The stderr line of [`resultant_coefficients`] for run case `case`,
/// in full precision.
fn coefficients_text(case: usize, c: &[f64; 6]) -> String {
    let words: String = COEFFICIENT_NAMES
        .iter()
        .zip(c)
        .map(|(k, x)| format!(" {k} {x:e}"))
        .collect();
    format!("volar loads: case {case}: coefficients{words}\n")
}

/// `volar loads --resultant --json` (T1267): [`resultants`] as an object
/// keyed by kind, each with `force` and `moment`.
fn resultant_json(res: &[Resultant]) -> Value {
    let v = |a: &[f64; 3]| Value::Array(a.iter().map(|x| number(*x)).collect());
    Value::Object(
        res.iter()
            .map(|(name, f, m)| ((*name).to_string(), json!({"force": v(f), "moment": v(m)})))
            .collect(),
    )
}

/// `volar grid --polars`'s extras for the JSON rows: each state's clamped
/// strips (T1172), and with `--wave-drag` its wave drag's share of CDvis
/// (T1371).
type GridPolarExtras = (Vec<volar_aero::polar::StripClamps>, Vec<Option<f64>>);

/// `--karman-tsien` (T1344, T1045): a warning for each of
/// [`volar_cli::critical::critical_notes`]; `command` is the command's name
/// (`volar solve`), `name` the .avl file's.
pub(crate) fn print_critical_lines(
    command: &str,
    case: usize,
    name: &str,
    mach: f64,
    critical: &[f64],
) {
    for note in volar_cli::critical::critical_notes(critical, mach) {
        volar_cli::tell_line!("{command}: warning: run case {case} of {name}: {note}");
    }
}

/// `volar modes/response/locus --polars --karman-tsien` (T1384): the
/// critical Mach lines of each trimmed case of `outcomes` (from its
/// `CaseSystem::strip_cl`), as `volar solve` prints them; the kappa is
/// `--wave-drag`'s, else `--kappa`'s, else the conventional 0.87. Nothing
/// without the rule. `Err` with the message when the airfoils can't be
/// read.
pub(crate) fn warn_dynamics_critical(
    command: &str,
    (file, mesh, avl_path): (&AvlFile, &Mesh, &Path),
    outcomes: &[(usize, volar_cli::dynamics::Outcome)],
    polars: &Polars,
    kappa: Option<f64>,
) -> Result<(), String> {
    use volar_aero::compress::KAPPA_CONVENTIONAL;
    if !polars.span.karman_tsien {
        return Ok(());
    }
    let name = avl_path.display().to_string();
    let kappa = polars
        .span
        .wave_drag
        .as_ref()
        .map_or(kappa.unwrap_or(KAPPA_CONVENTIONAL), |w| w.kappa);
    for (k, outcome) in outcomes {
        if let volar_cli::dynamics::Outcome::System(cs) = outcome
            && let Some((critical, mach)) =
                volar_cli::critical::case_criticals((file, mesh, avl_path), cs, kappa)?
        {
            print_critical_lines(command, *k, &name, mach, &critical);
        }
    }
    Ok(())
}

pub(crate) use volar_cli::grid_table::CriticalLists;

/// `volar modes --json --polars --karman-tsien` (T1385): a trimmed case's
/// strips past Korn's critical Mach and within [`CRITICAL_BAND`] below
/// it (from 1), from its `CaseSystem::strip_cl`, with technology factor
/// `kappa`; `None` for a case without strip cl. `Err` with the message
/// when the airfoils can't be read.
pub(crate) fn case_critical_lists(
    (file, mesh, avl_path): (&AvlFile, &Mesh, &Path),
    cs: &volar_cli::dynamics::CaseSystem,
    kappa: f64,
) -> Result<Option<CriticalLists>, String> {
    Ok(
        volar_cli::critical::case_criticals((file, mesh, avl_path), cs, kappa)?
            .map(|(critical, mach)| critical_bands(&critical, mach)),
    )
}

/// What `volar grid` (T950) sweeps and how.
#[derive(Debug, Clone, Default)]
pub struct Grid {
    /// Each `--vary`: the variable's name (`alpha`, `beta`, `wx`, `wy`,
    /// `wz`, `mach`, `xref` or a control's name) and its values (degrees for angles and
    /// deflections), the first changing slowest.
    pub axes: Vec<(String, Vec<f64>)>,
    /// `--fast`: `Prepared::solve_batch` and moved setups.
    pub fast: bool,
    /// `--derivatives`: the table's derivative columns.
    pub derivatives: bool,
    /// `--printed-moments` (T2596): the table's `PRINTED_MOMENTS` columns.
    pub printed_moments: bool,
    /// `--json` (T952): one JSON object instead of the CSV.
    pub json: bool,
    /// `--progress` (T2806): the states solved so far on stderr.
    pub progress: bool,
    /// `--states TABLE.csv` (T957): the states of a sweep table instead of
    /// `axes`.
    pub states: Option<PathBuf>,
    /// `--parquet FILE` (T1580): the table also as a Parquet file.
    pub parquet: Option<PathBuf>,
}

impl Listings {
    /// For the commands that write each of several run cases into its own
    /// file, what goes into the files and their extension: `volar loads`
    /// (JSON with `--json`, T1211), `survey` and `pressures` (T3033).
    fn case_file(&self) -> Option<(&'static str, &'static str)> {
        use volar_cli::cli::PressureFormat;
        use volar_cli::survey::SurveyFormat;
        if self.loads.is_some() {
            return Some(("loads go", if self.loads_json { "json" } else { "csv" }));
        }
        if let Some((_, format)) = &self.survey {
            let ext = match format {
                SurveyFormat::Listing => "txt",
                SurveyFormat::Csv => "csv",
                SurveyFormat::Json => "json",
                SurveyFormat::Vtk(_) => "vtk",
            };
            return Some(("survey goes", ext));
        }
        let ext = match self.pressures? {
            None => "json",
            Some(PressureFormat::Csv) => "csv",
            Some(PressureFormat::Avl) => "dat",
            Some(PressureFormat::Vtk) => "vtk",
        };
        Some(("pressures go", ext))
    }
}

/// ST's columns of the controls or design variables.
fn columns<'a>(
    names: &[&'a str],
    derivs: &[VariableDerivative],
    far_field: &[FarFieldValues],
) -> Vec<VariableColumn<'a>> {
    names
        .iter()
        .zip(derivs)
        .zip(far_field)
        .map(|((n, d), f)| VariableColumn {
            name: n,
            derivs: *d,
            far_field: *f,
        })
        .collect()
}

/// A number in the geometry JSON's rules: a JSON number when finite (the
/// shortest form that reads back to the same bits), else `"NaN"`,
/// `"Infinity"` or `"-Infinity"`.
pub(crate) fn number(v: f64) -> Value {
    volar_cli::modes_json::number(v)
}

impl Model<'_> {
    /// `volar solve`, `volar derivs` or `volar hinge`, for messages.
    fn command(&self) -> &'static str {
        if self.listings.check_solve {
            "volar check"
        } else if self.listings.loads.is_some() {
            "volar loads"
        } else if self.listings.survey.is_some() {
            "volar survey"
        } else if self.listings.pressures.is_some() {
            "volar pressures"
        } else if self.listings.grid.is_some() {
            "volar grid"
        } else if self.listings.as_run {
            "volar run"
        } else if self.listings.hinge {
            "volar hinge"
        } else if self.listings.shear {
            "volar shear"
        } else if self.listings.trim {
            "volar trim"
        } else if self.listings.derivs.is_some() {
            "volar derivs"
        } else {
            "volar solve"
        }
    }

    /// `volar derivs --alpha-dot` (T1106): the alpha-dot and beta-dot
    /// derivatives at `point` (`volar_aero::lag::alpha_dot_derivatives`,
    /// `beta_dot_derivatives` on a setup at the point, the bodies about
    /// its reference point) as OPER's `ST` prints them with its `AD`
    /// switch on.
    fn alpha_dot_block(
        &self,
        case: usize,
        point: &volar_aero::OperatingPoint,
        dir: f64,
    ) -> Result<String, Stop> {
        let (a, b) = self.lag_derivatives(case, point)?;
        // With --lag-pairs the heading names the pairs' origin (T1331),
        // with --lag along the lag axis (T1315).
        Ok(if self.listings.lag_pairs.is_empty() {
            volar_aero::operx::alpha_dot_text_with(
                &a,
                &b,
                point.alpha,
                dir,
                self.listings.lag_along,
            )
        } else {
            volar_aero::operx::alpha_dot_text_named(&a, &b, point.alpha, dir)
        })
    }

    /// The alpha-dot and beta-dot derivatives at `point` (T1106, T1110).
    fn lag_derivatives(
        &self,
        case: usize,
        point: &volar_aero::OperatingPoint,
    ) -> Result<
        (
            volar_aero::lag::LagDerivatives,
            volar_aero::lag::LagDerivatives,
        ),
        Stop,
    > {
        let (file, mesh) = (self.file, self.mesh);
        let fail = |e: volar_aero::SolveError| {
            Stop::Error(format!(
                "can't get the alpha-dot derivatives of run case {case} of {}: {e}",
                self.name
            ))
        };
        let prep = self.prepared(point.mach, point.xyz_ref).map_err(fail)?;
        let (a, b) = if !self.listings.lag_pairs.is_empty() {
            let pairs = volar_cli::names::lag_pairs(self.name, mesh, &self.listings.lag_pairs)
                .map_err(|e| Stop::Error(format!("--lag-pairs: {e}")))?;
            (
                volar_aero::lag::alpha_dot_derivatives_with(
                    &prep,
                    file,
                    mesh,
                    point,
                    &self.deldes,
                    &pairs,
                )
                .map_err(fail)?,
                volar_aero::lag::beta_dot_derivatives_with(
                    &prep,
                    file,
                    mesh,
                    point,
                    &self.deldes,
                    &pairs,
                )
                .map_err(fail)?,
            )
        } else if self.listings.lag_along {
            (
                volar_aero::lag::alpha_dot_derivatives_along(
                    &prep,
                    file,
                    mesh,
                    point,
                    &self.deldes,
                )
                .map_err(fail)?,
                volar_aero::lag::beta_dot_derivatives_along(&prep, file, mesh, point, &self.deldes)
                    .map_err(fail)?,
            )
        } else {
            (
                volar_aero::lag::alpha_dot_derivatives(&prep, file, mesh, point, &self.deldes)
                    .map_err(fail)?,
                volar_aero::lag::beta_dot_derivatives(&prep, file, mesh, point, &self.deldes)
                    .map_err(fail)?,
            )
        };
        Ok((a, b))
    }

    /// `volar derivs --alpha-dot --json` (T1115): the block's twelve
    /// numbers (`volar_aero::operx::alpha_dot_columns`) under their names
    /// (`CLad` ... `Cnad`, `CLbd` ... `Cnbd`).
    fn alpha_dot_json(&self, s: &Solved) -> Result<Value, Stop> {
        let (a, b) = self.lag_derivatives(s.case, &s.point)?;
        let dir = AxisOptions::default().dir();
        let cols = volar_aero::operx::alpha_dot_columns(&a, &b, s.point.alpha, dir);
        let mut o = serde_json::Map::new();
        for (col, tail) in cols.iter().zip(["ad", "bd"]) {
            for (q, v) in ["CL", "CY", "CD", "Cl", "Cm", "Cn"].iter().zip(col) {
                o.insert(format!("{q}{tail}"), number(*v));
            }
        }
        Ok(Value::Object(o))
    }

    /// `--polars` (T1100): one warning naming the strips whose lookups
    /// went past a table's edge (none in `check --solve`).
    fn warn_clamps(&self, case: usize, clamps: &volar_aero::polar::StripClamps) {
        if !clamps.is_empty() && !self.listings.check_solve {
            volar_cli::tell_line!(
                "{}: warning: run case {case} of {}: {}",
                self.command(),
                self.name,
                clamp_note(clamps)
            );
        }
    }

    /// `--polars` (T1480, T2656): the range of `reynolds` (each strip's)
    /// over the strips with a polar and its ends' tables; nothing without
    /// `--polars` or when no strip has one.
    fn re_range(&self, reynolds: &[f64]) -> ReRange {
        let weights = volar_aero::polar::strip_weights(self.file).ok();
        self.polars
            .as_ref()
            .zip(weights)
            .map(|(p, w)| ReRange::new(self.file, &p.span, &w, reynolds))
            .unwrap_or_default()
    }

    /// `--polars --json` (T1484, T2659): run case `case`'s
    /// [`Model::re_range`].
    fn case_re_range(&self, case: usize) -> Result<ReRange, Stop> {
        let Some(polars) = &self.polars else {
            return Ok(ReRange::default());
        };
        Ok(self.re_range(&self.strip_reynolds(case, polars.scales)?))
    }

    /// `--polars` (T1480): after a Reynolds number clamp, the smallest and
    /// largest Reynolds number of the strips with a polar (`reynolds`,
    /// each strip's), to choose the tables' runs by; text output only,
    /// as `volar polars` notes it (T1454).
    fn note_re_range(
        &self,
        case: usize,
        clamps: &volar_aero::polar::StripClamps,
        reynolds: &[f64],
    ) {
        let l = &self.listings;
        if l.check_solve
            || l.json
            || l.loads_json
            || l.grid.is_some()
            || !clamps.iter().any(|(_, k)| k.reynolds)
        {
            return;
        }
        let re = self.re_range(reynolds);
        let Some((lo, hi)) = re.range else {
            return;
        };
        let at = StripTables::ends_text(re.ends);
        volar_cli::tell_line!(
            "{}: note: run case {case} of {}: re_range: Re {lo} to Re {hi} over the strips \
             with a polar{at}",
            self.command(),
            self.name
        );
    }

    /// `--karman-tsien` (T1339): the polar tables are read with the
    /// Karman-Tsien rule.
    fn karman_tsien(&self) -> bool {
        self.polars.as_ref().is_some_and(|p| p.span.karman_tsien)
    }

    /// `--karman-tsien` (T1344): one warning naming the strips whose
    /// Korn critical Mach number the solve's Mach number passes
    /// ([`Model::critical_machs`] passed), where the rule no longer holds.
    fn warn_critical_mach(
        &self,
        case: usize,
        point: &volar_aero::OperatingPoint,
        solution: &volar_aero::Solution,
    ) -> Result<(), Stop> {
        let critical = self.critical_machs(case, point, solution)?;
        print_critical_lines(self.command(), case, self.name, point.mach, &critical);
        Ok(())
    }

    /// `--karman-tsien` (T1344): every strip's Korn critical Mach number
    /// ([`Self::strip_criticals`]); empty without the rule or in `check
    /// --solve`.
    fn critical_machs(
        &self,
        case: usize,
        point: &volar_aero::OperatingPoint,
        solution: &volar_aero::Solution,
    ) -> Result<Vec<f64>, Stop> {
        if !self.karman_tsien() || self.listings.check_solve {
            return Ok(Vec::new());
        }
        let rows = self.strip_criticals(case, point, solution)?;
        Ok(rows.iter().map(|r| r.mach).collect())
    }

    /// The technology factor of the critical Mach numbers: `--wave-drag`'s
    /// where it is given (T1363), so the strips named are the ones the
    /// rule adds drag to, else `--kappa`'s, else a conventional section's.
    fn critical_kappa(&self) -> f64 {
        self.listings
            .wave_drag
            .or(self.listings.kappa)
            .unwrap_or(volar_aero::compress::KAPPA_CONVENTIONAL)
    }

    /// Every strip's Korn critical Mach number at the solved state: the
    /// strip's cl from the spanloading, its thickness ratio and
    /// quarter-chord sweep, and [`Self::critical_kappa`].
    fn strip_criticals(
        &self,
        case: usize,
        point: &volar_aero::OperatingPoint,
        solution: &volar_aero::Solution,
    ) -> Result<Vec<volar_aero::compress::StripCritical>, Stop> {
        volar_cli::critical::strip_criticals(
            (self.file, self.mesh, self.path),
            point,
            solution,
            self.critical_kappa(),
        )
        .map_err(|e| Stop::Error(format!("run case {case} of {}: {e}", self.name)))
    }

    /// The tables that `--decamber` reads: `polars`, or with
    /// `--extend-polars` those carried on (T3655).
    fn stall_polars<'a>(
        &'a self,
        polars: &'a Polars,
    ) -> (&'a volar_aero::polar::SpanPolars, &'a [SideFlap]) {
        match &self.carried {
            Some((span, flaps, _)) => (span, flaps),
            None => (&polars.span, &polars.flaps),
        }
    }

    /// `state`, with its strips on made-up polars where `--extend-polars`
    /// carried `polars` on (T3655).
    fn told_made_up(
        &self,
        state: DecamberedState,
        polars: &Polars,
        reynolds: &[f64],
        point: &OperatingPoint,
    ) -> Result<DecamberedState, String> {
        if self.carried.is_none() {
            return Ok(state);
        }
        let own = own_ends(
            (self.file, self.mesh),
            (&polars.span, &polars.flaps),
            reynolds,
            (point.mach, &point.delcon),
        )?;
        Ok(state.with_own_ends(&own))
    }

    /// `volar solve --decamber` (T1592): the state `point` of run case
    /// `case` with its strips decambered; past stall, which branch it
    /// follows on stderr.
    fn decambered(&self, case: usize, point: &OperatingPoint) -> Result<DecamberedState, Stop> {
        let run = format!("run case {case} of {}", self.name);
        let fail = |e: String| Stop::Error(format!("{run}: --decamber: {e}"));
        let polars = self.polars.as_ref().expect("clap: --polars");
        let reynolds = self.strip_reynolds(case, polars.scales)?;
        let (file, mesh, p) = (self.file, self.mesh, point);
        // T2730: with the design variables' twist.
        let prep = self
            .prepared(p.mach, p.xyz_ref)
            .map_err(|e| fail(e.to_string()))?;
        let prep = volar_aero::Prepared::clone(&prep).twisted(&self.deldes);
        let on = |polars: (&volar_aero::polar::SpanPolars, &[SideFlap])| {
            let model = (file, mesh);
            volar_cli::decambered::decambered_state(&prep, model, polars, &reynolds, point)
        };
        // T3659: whether the polars carried on would do. Near a polar's end
        // the steps can also go to and fro over it without settling (T3828).
        let would_do = |e: &str| {
            let ends = [" is outside its polar's range ", " did not converge in "];
            self.carried.is_none()
                && ends.iter().any(|end| e.contains(end))
                && !self.listings.quiet
                && extended((&polars.span, &polars.flaps))
                    .is_ok_and(|(span, flaps, _)| on((&span, &flaps[..])).is_ok())
        };
        let state = on(self.stall_polars(polars))
            .and_then(|state| self.told_made_up(state, polars, &reynolds, point))
            .map_err(|e| {
                let note = match would_do(&e) {
                    true => format!("\n{}: note: {run}: {EXTENDED_DOES}", self.command()),
                    false => String::new(),
                };
                fail(e + &note)
            })?;
        if let Some(w) = &state.warning {
            volar_cli::tell_line!("{}: warning: {run}: --decamber: {w}", self.command());
        }
        Ok(state)
    }

    /// `--whole-angles --decamber` (T3627): [`Self::decambered`]'s state with
    /// the controls turned by their whole angles.
    fn whole_angles_decambered(
        &self,
        case: usize,
        point: &OperatingPoint,
    ) -> Result<DecamberedState, Stop> {
        let run = format!("run case {case} of {}", self.name);
        let both = "--whole-angles --decamber";
        let polars = self.polars.as_ref().expect("clap: --polars");
        let reynolds = self.strip_reynolds(case, polars.scales)?;
        let state = volar_cli::decambered::decambered_whole_angles(
            (self.file, self.mesh),
            self.stall_polars(polars),
            &reynolds,
            point,
            &self.deldes,
        )
        .and_then(|state| self.told_made_up(state, polars, &reynolds, point))
        .map_err(|e| Stop::Error(format!("{run}: {both}: {e}")))?;
        if let Some(w) = &state.warning {
            volar_cli::tell_line!("{}: warning: {run}: {both}: {w}", self.command());
        }
        Ok(state)
    }

    /// The stall block of [`Self::decambered`]'s state, a line of dashes
    /// above it.
    fn decambered_text(&self, case: usize, point: &OperatingPoint) -> Result<String, Stop> {
        let state = self.decambered(case, point)?;
        let row = state.summary(self.mesh, case, point.alpha);
        self.stalls.borrow_mut().push(row);
        let block = state.listing(self.mesh, point.alpha);
        Ok(format!(" {}\n{block}", "-".repeat(63)))
    }

    /// `volar solve --convergence` (T1601): the estimates for run case
    /// `case` solved at `point`, from one more setup and solve.
    fn convergence(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<volar_aero::convergence::Convergence, Stop> {
        use volar_aero::convergence::{check_solved, check_solved_with_polars};
        let dir = (self.path.parent().unwrap_or(Path::new("")), self.latin1);
        // T3616: with the section polars on the finer mesh too.
        let edited = self.edited_run(case);
        let run = edited.as_ref().unwrap_or(self.run);
        let base = (self.polars.as_ref().map(|p| p.base(run, case))).transpose();
        let base = base.map_err(|why| {
            let name = &self.name;
            Stop::Error(format!("run case {case} of {name}: --polars needs {why}"))
        })?;
        let (deldes, totals) = (&self.deldes, &solution.totals);
        self.timed(CONVERGENCE_STAGE, || match &base {
            Some(p) => check_solved_with_polars(self.file, dir, point, deldes, totals, p),
            None => check_solved(self.file, dir, point, deldes, totals),
        })
        .map_err(|e| {
            Stop::Error(format!(
                "run case {case} of {}: --convergence: {e}",
                self.name
            ))
        })
    }

    /// [`Self::convergence`]'s block, a line of dashes above it.
    fn convergence_text(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<String, Stop> {
        let c = self.convergence(case, point, solution)?;
        let mut out = format!(
            " {}\n Mesh convergence of run case {case} (Richardson, first order; VOLAR's own)\n\n",
            "-".repeat(63)
        );
        out += "            this mesh   twice the counts   extrapolated    this mesh is off by\n";
        for (name, e) in [("CLtot", c.cl), ("CDind", c.cdi)] {
            let percent = 100.0 * e.coarse_error() / e.extrapolated;
            out += &format!(
                "  {name} {:>13.7} {:>18.7} {:>14.7} {:>12.7} ({percent:+.2} %)\n",
                e.coarse,
                e.fine,
                e.extrapolated,
                e.coarse_error(),
            );
        }
        Ok(out)
    }

    /// The surfaces that the vortex cores of another one's wake reach.
    fn reached_by_cores(&self) -> Vec<volar_geom::wake_cores::WakeCore> {
        self.mesh.wake_cores(self.file.header.core_used())
    }

    /// `--wake-cores` (T3016): the neutral point of run case `case` of the
    /// model `bare`, this one without vortex cores, solved (and trimmed) as
    /// the listing's was.
    fn neutral_without_cores(
        &self,
        case: usize,
        bare: &AvlFile,
    ) -> Result<wake_cores::Neutral, Stop> {
        let model = self.with_geometry(bare, self.mesh, self.polars.clone());
        let s = model.solved(case).map_err(|e| match e {
            Stop::TrimFailed(why) | Stop::Error(why) => {
                Stop::Error(format!("--wake-cores: without vortex cores: {why}"))
            }
        })?;
        let header = &bare.header;
        let d = stability_parts(header, Derivs::Stability, &s.point, &s.solution.totals);
        let (xref, cref) = (s.point.xyz_ref[0], references(header).cref);
        Ok(wake_cores::Neutral::of(&d.summary, xref, cref))
    }

    /// This model with another file and mesh, solved and trimmed as this one
    /// is, without its warnings, which this one's own solve gave.
    fn with_geometry<'b>(
        &'b self,
        file: &'b AvlFile,
        mesh: &'b Mesh,
        polars: Option<Polars>,
    ) -> Model<'b> {
        Model {
            file,
            path: self.path,
            run_path: self.run_path.clone(),
            name: self.name,
            mesh,
            latin1: self.latin1,
            run: self.run,
            overrides: self.overrides,
            moment_zero: self.moment_zero.clone(),
            mass: self.mass,
            controls: self.controls.clone(),
            deldes: self.deldes.clone(),
            listings: Listings {
                check_solve: true,
                ..self.listings.clone()
            },
            mrf_text: std::cell::RefCell::default(),
            sink: None,
            stalls: std::cell::RefCell::default(),
            stages: std::cell::RefCell::default(),
            setup: volar_cli::last_setup::LastSetup::default(),
            setup_shared: std::cell::Cell::default(),
            grid_failed: std::cell::Cell::default(),
            balanced: self.balanced.clone(),
            polars,
            carried: None,
        }
    }

    /// `volar trim --trim-convergence` (T3212): run case `case`, trimmed to
    /// `point` and `solution`, trimmed to the same targets on the mesh with
    /// twice the vortices.
    fn trim_convergence(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<TrimConvergence, Stop> {
        let because = |failed: bool, why: String| {
            let name = self.run_name();
            let why = format!("run case {case} of {name}: --trim-convergence: {why}");
            match failed {
                true => Stop::TrimFailed(why),
                false => Stop::Error(why),
            }
        };
        let icon = self.constraints(case)?.icon;
        let dir = self.path.parent().unwrap_or(Path::new(""));
        let finer = self.timed(CONVERGENCE_STAGE, || {
            let mesh_error = |why: String| because(false, format!("mesh: {why}"));
            let file = volar_aero::convergence::doubled(self.file).map_err(mesh_error)?;
            let mesh = Mesh::from_avl_past_limits(&file, dir, self.latin1)
                .map_err(|e| mesh_error(e.to_string()))?;
            let polars = (self.polars.as_ref()).map(|p| p.on_mesh(&file, &mesh, dir));
            let polars = polars.transpose().map_err(mesh_error)?;
            let model = self.with_geometry(&file, &mesh, polars);
            model.exec_case(case).map_err(|e| {
                let (Stop::TrimFailed(why) | Stop::Error(why)) = &e;
                let own = format!("run case {case} of {}: ", self.run_name());
                let why = why.strip_prefix(&own).unwrap_or(why);
                let failed = matches!(e, Stop::TrimFailed(_));
                because(failed, format!("with twice the vortices: {why}"))
            })
        })?;
        let refs = references(&self.file.header);
        let of = |p, s| volar_aero::total_force_values(p, s, refs, AxisOptions::default());
        let (a, b) = (of(point, solution), of(&finer.point, &finer.solution));
        Ok(TrimConvergence::new(
            &icon,
            &self.file.control_names(),
            (&a, &point.delcon),
            (&b, &finer.point.delcon),
        ))
    }

    /// The block of `--wake-cores`, `listed` the listing's neutral point.
    fn wake_cores_text(&self, case: usize, listed: wake_cores::Neutral) -> Result<String, Stop> {
        let cores = self.reached_by_cores();
        if cores.is_empty() {
            return Ok(wake_cores::text(case, &cores, None));
        }
        let bare = wake_cores::without_cores(self.file);
        let without = self.neutral_without_cores(case, &bare)?;
        let both = Some((listed, without, bare.header.core_used()));
        Ok(wake_cores::text(case, &cores, both))
    }

    /// The same of `--json`.
    fn wake_cores_json(&self, case: usize) -> Result<Value, Stop> {
        let cores = self.reached_by_cores();
        let bare = (!cores.is_empty()).then(|| {
            let bare = wake_cores::without_cores(self.file);
            self.neutral_without_cores(case, &bare)
        });
        Ok(wake_cores::json(&cores, bare.transpose()?))
    }

    /// `--trefftz-slopes` (T3151): the far field of run case `case` at `point`
    /// with its own slopes.
    fn own_slopes(
        &self,
        case: usize,
        point: &OperatingPoint,
    ) -> Result<volar_aero::tpforc::FarField, Stop> {
        (self.prepared(point.mach, point.xyz_ref))
            .and_then(|p| p.far_field_with_own_slopes(self.file, self.mesh, point, &self.deldes))
            .map_err(|e| {
                let name = self.name;
                Stop::Error(format!("run case {case} of {name}: --trefftz-slopes: {e}"))
            })
    }

    /// The block of `--elements=normalwash` (T3255): what the flow at each
    /// surface behind another one comes from.
    fn downwash_text(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<String, Stop> {
        let parts = self
            .prepared(point.mach, point.xyz_ref)
            .and_then(|prep| prep.normalwash_parts(self.mesh, point, &self.deldes))
            .map_err(|e| {
                Stop::Error(format!("can't solve run case {case} of {}: {e}", self.name))
            })?;
        let dir = AxisOptions::default().dir();
        let blocks = strip_force_blocks(self.mesh, solution, point.xyz_ref, dir);
        let sources = volar_cli::downwash::sources(self.mesh, &blocks, &parts);
        Ok(volar_cli::downwash::text(case, sources.as_deref()))
    }

    /// `f` with the strips' drag and moments that run case `case` takes from
    /// `--polars` at the Mach number `mach`, `None` without it (T3618).
    fn with_strip_polars<T>(
        &self,
        case: usize,
        mach: f64,
        f: impl FnOnce(Option<volar_aero::whole_angles::StripPolars<'_>>) -> T,
    ) -> Result<T, Stop> {
        let polars = match &self.polars {
            Some(p) => Some((&p.span, self.strip_reynolds(case, p.scales)?)),
            None => None,
        };
        let polars = polars.as_ref().map(|(span, re)| (*span, &re[..]));
        volar_aero::whole_angles::with_strip_polars(self.file, polars, mach, f)
            .map_err(volar_aero::polar::PolarSolveError::Spacing)
            .map_err(|e| Stop::Error(format!("{}: {e}", self.name)))
    }

    /// `--whole-angles` with `--polars` (T3625): a warning naming the strips
    /// that leave their polars' tables in the `turned` solve (its point and
    /// solution) and not in AVL's `plain` one.
    fn warn_turned_clamps(
        &self,
        case: usize,
        plain: (&OperatingPoint, &Solution),
        turned: (&OperatingPoint, &Solution),
    ) -> Result<(), Stop> {
        let Some(polars) = &self.polars else {
            return Ok(());
        };
        let reynolds = self.strip_reynolds(case, polars.scales)?;
        let clamps = |(point, solution)| {
            volar_aero::polar::polar_reading(
                self.listings.forces,
                self.file,
                self.mesh,
                point,
                solution,
                &polars.span,
                &reynolds,
            )
            .map(|r| r.clamps)
            .map_err(|e| Stop::Error(format!("run case {case} of {}: {e}", self.name)))
        };
        if let Some(note) = turned_clamp_note(&clamps(plain)?, &clamps(turned)?) {
            volar_cli::tell_line!(
                "{}: warning: run case {case} of {}: {note}",
                self.command(),
                self.name
            );
        }
        Ok(())
    }

    /// `volar solve --whole-angles` (T3234): run case `case`, `solution` in
    /// AVL's way, solved at `point` with the controls turned by their whole angles.
    fn whole_angles(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<Solution, Stop> {
        let whole = self
            .with_strip_polars(case, point.mach, |polars| {
                volar_aero::whole_angles::solve_whole_angles_with(
                    self.file,
                    self.mesh,
                    point,
                    &self.deldes,
                    self.listings.forces,
                    polars,
                )
            })?
            .map_err(|e| {
                Stop::Error(format!(
                    "run case {case} of {}: --whole-angles: {e}",
                    self.name
                ))
            })?;
        self.warn_turned_clamps(case, (point, solution), (point, &whole))?;
        Ok(whole)
    }

    /// [`Self::whole_angles`]'s block, a line of dashes above it.
    fn whole_angles_text(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<String, Stop> {
        let whole = self.whole_angles(case, point, solution)?;
        let refs = references(&self.file.header);
        let [a, b] = [solution, &whole].map(|s| {
            let v = volar_aero::total_force_values(point, s, refs, AxisOptions::default());
            [v.cl, v.cy, v.cd, v.cdi, v.cl_roll, v.cm, v.cn]
        });
        let mut out = format!(
            " {}\n Controls turned by their whole angles, run case {case} (VOLAR's own)\n\n",
            "-".repeat(63)
        );
        out += "               AVL's   whole angles     difference\n";
        for (name, (a, b)) in TOTAL_NAMES.iter().zip(a.into_iter().zip(b)) {
            out += &beside(&format!("  {name}"), a, b);
        }
        // T3627: and the strips that stall that way.
        if self.listings.decamber {
            let state = self.whole_angles_decambered(case, point)?;
            out += "\n";
            out += &state.listing(self.mesh, point.alpha);
        }
        Ok(out)
    }

    /// `volar trim --whole-angles` (T3246): run case `case`, trimmed by AVL's
    /// loop to `point` and `solution`, trimmed again with the controls turned by their
    /// whole angles.
    fn whole_angle_trim(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<Trimmed, Stop> {
        let c = self.constraints(case)?;
        let whole = self
            .with_strip_polars(case, point.mach, |polars| {
                volar_aero::whole_angles::trim_whole_angles_with(
                    self.file,
                    self.mesh,
                    &c.icon,
                    &c.conval,
                    point,
                    &self.deldes,
                    AxisOptions::default(),
                    self.listings.forces,
                    polars,
                )
            })?
            .map_err(|e| {
                Stop::TrimFailed(format!(
                    "run case {case} of {}: --whole-angles: {}",
                    self.run_name(),
                    e.to_string().trim_end()
                ))
            })?;
        self.warn_turned_clamps(case, (point, solution), (&whole.point, &whole.solution))?;
        Ok(whole)
    }

    /// [`Self::whole_angle_trim`]'s block, a line of dashes above it: alpha,
    /// the other variables of flight that aren't 0, every control, and the
    /// totals.
    fn whole_angle_trim_text(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<String, Stop> {
        let whole = self.whole_angle_trim(case, point, solution)?;
        let refs = references(&self.file.header);
        let of = |p, s| volar_aero::total_force_values(p, s, refs, AxisOptions::default());
        let (a, b) = (of(point, solution), of(&whole.point, &whole.solution));
        let names = self.file.control_names();
        let width = names.iter().map(|n| n.chars().count()).max().unwrap_or(0);
        let width = width.max(5);
        let mut out = format!(
            " {}\n Trimmed with the controls turned by their whole angles, run case {case} (VOLAR's own)\n\n",
            "-".repeat(63)
        );
        out += &format!(
            "  {:width$}        AVL's   whole angles     difference\n",
            ""
        );
        let mut row = |name: &str, a, b| out += &beside(&format!("  {name:<width$}"), a, b);
        row("alpha", a.alpha, b.alpha);
        for (name, a, b) in [
            ("beta", a.beta, b.beta),
            ("pb/2V", a.pb2v, b.pb2v),
            ("qc/2V", a.qc2v, b.qc2v),
            ("rb/2V", a.rb2v, b.rb2v),
        ] {
            if a.abs().max(b.abs()) >= 5e-8 {
                row(name, a, b);
            }
        }
        for (name, (a, b)) in names
            .iter()
            .zip(point.delcon.iter().zip(&whole.point.delcon))
        {
            row(name, *a, *b);
        }
        let [a, b] = [a, b].map(|v| [v.cl, v.cy, v.cd, v.cdi, v.cl_roll, v.cm, v.cn]);
        for (name, (a, b)) in TOTAL_NAMES.iter().zip(a.into_iter().zip(b)) {
            row(name, a, b);
        }
        // T3641: and the strips that stall there.
        if self.listings.decamber {
            let state = self.whole_angles_decambered(case, &whole.point)?;
            out += "\n";
            out += &state.listing(self.mesh, whole.point.alpha);
        }
        Ok(out)
    }

    /// `volar solve --critical-mach` (T1338): the table of every strip's
    /// critical Mach number, a line of dashes above it as AVL's listings
    /// have; a strip the case's Mach number passes is marked `past`, one
    /// within [`CRITICAL_BAND`] below its critical Mach number `near`.
    fn critical_text(
        &self,
        case: usize,
        point: &volar_aero::OperatingPoint,
        solution: &volar_aero::Solution,
    ) -> Result<String, Stop> {
        use std::fmt::Write;
        let rows = self.strip_criticals(case, point, solution)?;
        let machs: Vec<f64> = rows.iter().map(|r| r.mach).collect();
        let (past, near) = critical_bands(&machs, point.mach);
        let mut out = format!(
            " {}\n Critical Mach number of each strip (Korn's equation; not in AVL)\n\n  Mach = {:.4}    kappa = {:.4}\n",
            "-".repeat(63),
            point.mach,
            self.critical_kappa()
        );
        for (n, surface) in self.mesh.surfaces.iter().enumerate() {
            let _ = write!(
                out,
                "\n  Surface # {:2}     {}\n    strip      cl       t/c     sweep      Mcr    M-Mcr\n",
                n + 1,
                surface.name.trim_end()
            );
            for j in self.mesh.surface_strips(n) {
                let r = &rows[j];
                let mark = if past.contains(&(j + 1)) {
                    "  past"
                } else if near.contains(&(j + 1)) {
                    "  near"
                } else {
                    ""
                };
                let _ = writeln!(
                    out,
                    "    {:5} {:9.4} {:9.4} {:9.3} {:8.4} {:8.4}{mark}",
                    j + 1,
                    r.cl,
                    r.thickness_ratio,
                    r.sweep.to_degrees(),
                    r.mach,
                    point.mach - r.mach,
                );
            }
        }
        let _ = writeln!(
            out,
            "\n  {} of {} strips past their critical Mach number, {} within {CRITICAL_BAND} below it",
            past.len(),
            rows.len(),
            near.len()
        );
        Ok(out)
    }

    /// `volar grid --karman-tsien` (T1346): one warning naming the strips
    /// past Korn's critical Mach at any of the grid's solved states, each
    /// state at its own Mach number; then (T1374) one naming the strips
    /// within `CRITICAL_BAND` below theirs at any state.
    fn warn_grid_critical_mach(
        &self,
        case: usize,
        points: &[volar_aero::OperatingPoint],
        results: &[Result<volar_aero::Solution, volar_aero::SolveError>],
    ) -> Result<(), Stop> {
        let (mut past, mut near): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        for (p, r) in points.iter().zip(results) {
            if let Ok(solution) = r {
                let critical = self.critical_machs(case, p, solution)?;
                let (a, b) = critical_bands(&critical, p.mach);
                past.extend(a);
                // T1374: the strips within CRITICAL_BAND below theirs.
                near.extend(b);
            }
        }
        past.sort_unstable();
        past.dedup();
        near.sort_unstable();
        near.dedup();
        if !past.is_empty() {
            volar_cli::tell_line!(
                "{}: warning: run case {case} of {}: states of the grid pass Korn's critical Mach on {} (the Karman-Tsien rule no longer holds there)",
                self.command(),
                self.name,
                strip_runs(&past)
            );
        }
        if !near.is_empty() {
            volar_cli::tell_line!(
                "{}: warning: run case {case} of {}: states of the grid are within {CRITICAL_BAND} of Korn's critical Mach on {} (drag rise is near)",
                self.command(),
                self.name,
                strip_runs(&near)
            );
        }
        Ok(())
    }

    /// `--polars` (T1105): after a trim, the clamped lookups at the
    /// trimmed state (`solve_with_span_polars_clamps` there) as
    /// [`Model::warn_clamps`] names them, and returned (T1171); nothing
    /// without `--polars`.
    fn warn_trimmed_clamps(
        &self,
        case: usize,
        point: &volar_aero::OperatingPoint,
        solution: &Solution,
    ) -> Result<volar_aero::polar::StripClamps, Stop> {
        let Some(polars) = &self.polars else {
            return Ok(Vec::new());
        };
        let (file, mesh) = (self.file, self.mesh);
        let reynolds = self.strip_reynolds(case, polars.scales)?;
        let fail =
            |e: String| Stop::Error(format!("can't solve run case {case} of {}: {e}", self.name));
        let clamps = volar_aero::polar::polar_reading(
            self.listings.forces,
            file,
            mesh,
            point,
            solution,
            &polars.span,
            &reynolds,
        )
        .map_err(|e| fail(e.to_string()))?
        .clamps;
        self.warn_clamps(case, &clamps);
        self.note_re_range(case, &clamps, &reynolds);
        self.warn_critical_mach(case, point, solution)?;
        Ok(clamps)
    }

    /// `--polars` (T1032): each strip's Reynolds number at run case
    /// `case`'s velocity, the viscosity at its density's ISA altitude,
    /// the velocity, density and chords turned into SI with `scales`
    /// first (T1125: `volar_aero::polar::strip_conditions_in_units`).
    fn strip_reynolds(
        &self,
        case: usize,
        scales: volar_aero::polar::UnitScales,
    ) -> Result<Vec<f64>, Stop> {
        let edited = self.edited_run(case);
        let run = edited.as_ref().unwrap_or(self.run);
        volar_cli::strip_polars::case_reynolds(self.mesh, run, case, scales).map_err(|why| {
            Stop::Error(format!(
                "run case {case} of {}: --polars needs {why}",
                self.name
            ))
        })
    }

    /// The run case's density and velocity, which scale the HM table's
    /// moments.
    fn density_velocity(&self, case: usize) -> (f64, f64) {
        let edited = self.edited_run(case);
        density_velocity(edited.as_ref().unwrap_or(self.run), case)
    }

    /// T3943: what one g more asks for at the state of run case `case`, with
    /// `--per-g` (`run` has refused a case without a speed or a weight).
    fn per_g(&self, case: usize, point: &OperatingPoint, solution: &Solution) -> Option<PerG> {
        let edited = self.edited_run(case);
        let RunFile::Read { tables, .. } = edited.as_ref().unwrap_or(self.run) else {
            return None;
        };
        (self.listings.per_g).then(|| {
            let header = &self.file.header;
            let mut of = PullUp::of(tables, case, &self.mass);
            of.velocity = self.listings.per_g_speed.unwrap_or(of.velocity);
            let pull = Pull::new(&of, header);
            volar_aero::pull_up::per_g(header, point, solution, pull)
        })
    }

    /// The case a `SolvedState` of run case `case` needs: the files as
    /// given, with the run cases as the overrides edit them.
    fn state_case(&self, case: usize) -> Case {
        Case {
            avl_path: self.path.to_path_buf(),
            avl: self.file.clone(),
            mass_path: volar_cli::mass_file::path_for(self.path),
            mass: None,
            run_path: self.run_path.clone(),
            run: self.edited_run(case).unwrap_or_else(|| self.run.clone()),
        }
    }

    /// `text` as the bytes AVL writes to a file (T3191): Latin-1 when the
    /// `.avl` file is.
    fn avl_bytes(&self, text: &str) -> Vec<u8> {
        crate::check::file_text(text, self.latin1)
    }

    /// With `--mrf FILE` (T734, T900), add the MRF files of `which` of
    /// `state` to what the file will hold.
    fn push_mrf(&self, state: &SolvedState, which: &[Listing]) -> Result<(), Stop> {
        if self.listings.mrf_file.is_some() {
            for w in which {
                let text = state
                    .mrf_with_designs(*w, &self.deldes)
                    .map_err(|e| Stop::Error(e.to_string()))?;
                self.mrf_text.borrow_mut().push_str(&text);
            }
        }
        Ok(())
    }

    /// The constraints of run case `case` (from 1) with the overrides.
    fn constraints(&self, case: usize) -> Result<volar_aero::RunConstraints, Stop> {
        let file = self.file;
        let n = file.control_names().len();
        let edited = self.edited_run(case);
        let run = edited.as_ref().unwrap_or(self.run);
        let mut c = case_constraints(run, &file.header, n, case - 1)
            .map_err(|e| Stop::Error(format!("{}: {e}", self.run_name())))?;
        if edited.is_none() {
            // AVL's default case (no run file): the overrides set the
            // values of the variables' own constraints.
            edit_default_constraints(&mut c, &self.targets(case));
        }
        Ok(c)
    }

    /// EXEC on run case `case` (from 1) with the overrides, from a fresh
    /// session's state (zero angles, rates and deflections), the bodies set
    /// up about the case's own reference point (T759, T396).
    fn exec_case(&self, case: usize) -> Result<Trimmed, Stop> {
        let (file, mesh) = (self.file, self.mesh);
        let n = file.control_names().len();
        let c = self.constraints(case)?;
        if let Some(why) = volar_cli::modes_json::held_twice(file, &c.icon) {
            let name = self.run_name();
            return Err(Stop::TrimFailed(format!(
                "run case {case} of {name}: {why}"
            )));
        }
        let start = Session::new().start(&c, n);
        let niter = self.listings.max_iterations.unwrap_or(TRIM_ITERATIONS);
        let r = match &self.polars {
            // T1101: EXEC with the section polars' drag and moments
            // (a direct case's one step for the JSON's `trim`).
            Some(polars) => {
                use volar_cli::strip_polars::{PolarTrimError, exec_with_side_polars};
                let reynolds = self.strip_reynolds(case, polars.scales)?;
                let prep = self.prepared(start.mach, c.xyz_ref).map_err(|e| {
                    Stop::Error(format!("can't solve run case {case} of {}: {e}", self.name))
                })?;
                let trimmed = exec_with_side_polars(
                    &prep,
                    file,
                    mesh,
                    &c,
                    &start,
                    &self.deldes,
                    niter,
                    (&polars.span, &reynolds),
                );
                match trimmed {
                    Err(PolarTrimError::Spacing(e)) => {
                        return Err(Stop::Error(format!("{}: {e}", self.name)));
                    }
                    Err(PolarTrimError::Trim(e)) => Err(e),
                    Ok(t) => Ok(t),
                }
            }
            None => self
                .prepared(start.mach, c.xyz_ref)
                .map_err(volar_aero::TrimError::Solve)
                .and_then(|prep| {
                    volar_aero::exec::exec_with_setup(
                        &prep,
                        file,
                        mesh,
                        &c.icon,
                        &c.conval,
                        &start,
                        &self.deldes,
                        niter,
                        AxisOptions::default(),
                    )
                }),
        };
        r.map_err(|e| {
            Stop::TrimFailed(format!(
                "run case {case} of {}: {}{}",
                self.run_name(),
                e.to_string().trim_end(),
                volar_cli::modes_json::trim_reason(file, &c.icon)
            ))
        })
    }

    /// The `.run` file's name as messages print it.
    fn run_name(&self) -> String {
        self.run_path.display().to_string()
    }

    /// `volar solve --json` (T351): every case asked for as one object;
    /// cases whose trim fails are listed under `skipped` (exit code 1).
    fn print_json(&self, case: CaseArg) -> ExitCode {
        let cases: Vec<usize> = match case {
            CaseArg::One(k) => vec![k],
            CaseArg::List(ks) => ks,
            CaseArg::All => {
                let n = match self.run {
                    RunFile::Read { tables, .. } => tables.nrun,
                    _ => 1,
                };
                if n == 0 {
                    volar_cli::tell_line!(
                        "{}: {}",
                        self.command(),
                        no_run_cases(&self.run_path.display().to_string())
                    );
                    return ExitCode::FAILURE;
                }
                (1..=n).collect()
            }
        };
        let mut solved = Vec::new();
        let mut skipped = Vec::new();
        for k in cases {
            let solved_json = |s: &Solved| {
                // T1174: the listings' cases name the clamped strips too.
                // T1386: and the critical-Mach strips.
                let with_clamps = |mut v: Value| {
                    if self.polars.is_some() {
                        // T1484: with the strips' Reynolds number range.
                        add_state_json(&mut v, &s.clamps, &self.case_re_range(s.case)?);
                    }
                    self.add_critical_json(s, &mut v)?;
                    // T1415: and the wave drag's share of CD (T1412).
                    if let Some(cdw) = self.wave_drag_share(s.case, &s.point, &s.solution)? {
                        v["cdw"] = number(cdw);
                    }
                    Ok(v)
                };
                if self.listings.hinge {
                    with_clamps(hinge_json(
                        self.file,
                        self.density_velocity(s.case),
                        s.case,
                        &s.point,
                        &s.solution,
                    ))
                } else if self.listings.shear {
                    with_clamps(shear_json(
                        self.file,
                        self.mesh,
                        s.case,
                        &s.point,
                        &s.solution,
                        self.listings.torsion,
                    ))
                } else if let Some(kind) = self.listings.derivs {
                    let mut v = derivs_json(self.file, kind, s.case, &s.point, &s.solution);
                    // T3272: the parts of the derivatives.
                    if self.listings.by_surface {
                        let parts =
                            by_surface::parts(self.file, self.mesh, kind, &s.point, &s.solution);
                        v["by_surface"] = by_surface::json(self.file, &parts);
                    }
                    if let Some(found) = self.per_g(s.case, &s.point, &s.solution) {
                        v["per_g"] = per_g::json(self.file, &found);
                    }
                    if self.listings.wake_cores {
                        v["wake_cores"] = self.wake_cores_json(s.case)?;
                    }
                    if self.listings.trefftz_slopes {
                        let own = self.own_slopes(s.case, &s.point)?;
                        v["trefftz_slopes"] = trefftz_slopes::json(self.file, &own);
                    }
                    // T1115: the alpha-dot block's numbers.
                    if self.listings.alpha_dot {
                        v["alpha_dot"] = self.alpha_dot_json(s)?;
                    }
                    with_clamps(v)
                } else {
                    self.json(s)
                }
            };
            match self.solved(k).and_then(|s| solved_json(&s)) {
                Ok(v) => solved.push(v),
                Err(Stop::TrimFailed(why)) => {
                    skipped.push(json!({"case": k, "message": why}));
                }
                Err(Stop::Error(msg)) => {
                    volar_cli::tell_line!("{}: {msg}", self.command());
                    return ExitCode::FAILURE;
                }
            }
        }
        let run = match self.run {
            RunFile::Read { .. } => Value::String(self.run_path.display().to_string()),
            _ => Value::Null,
        };
        let failed = !skipped.is_empty();
        let mut out = json!({
            "file": self.name,
            "run": run,
            "cases": solved,
            "skipped": skipped,
        });
        // T1101: the side file `--polars` read, as given.
        if let Some(p) = &self.listings.polars {
            add_side_json(&mut out, p);
        }
        // T3967: a wing's panels in different components.
        let noted = matches!(
            self.command(),
            "volar solve" | "volar run" | "volar trim" | "volar derivs" | "volar shear"
        );
        let splits = self.mesh.split_wings(self.file.header.core_used());
        if noted && !splits.is_empty() {
            out["split_wings"] = wake_cores::splits_json(&splits);
        }
        // T4059: an `Sref` or `Bref` of half the wing or of other units.
        let doubts = volar_geom::reference_size::ReferenceDoubt::of_size(self.file);
        if noted && !doubts.is_empty() {
            out["reference_doubts"] = wake_cores::doubts_json(&doubts);
        }
        // T3655: what `--extend-polars` made up in it.
        if let Some((.., found)) = &self.carried {
            out["extended_polars"] = volar_cli::extend_polars::extended_json(found);
        }
        // T1350: the tables read with the Karman-Tsien rule.
        if self.karman_tsien() {
            out["karman_tsien"] = Value::Bool(true);
        }
        // T1355: Lock's wave drag's kappa.
        if let Some(k) = self.listings.wave_drag {
            out["wave_drag"] = number(k);
        }
        volar_cli::force_options::add_json(&mut out, self.listings.forces);
        // T1338: the critical Mach numbers' kappa, as `volar polars` has it.
        if self.listings.critical_mach {
            out["kappa"] = number(self.critical_kappa());
        }
        // T1336: the alpha-dot block's lag model, as `volar modes` names it.
        if self.listings.alpha_dot {
            if !self.listings.lag_pairs.is_empty() {
                out["lag"] = Value::String("pairs".into());
                out["lag_pairs"] = json!(self.listings.lag_pairs);
            } else if self.listings.lag_along {
                out["lag"] = Value::String("along".into());
            }
        }
        if !self.emit(&format!("{out}\n")) || failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }

    /// One solved case as JSON ([`volar_cli::solve_json`]), with what the
    /// section polars add.
    fn json(&self, s: &Solved) -> Result<Value, Stop> {
        // T770: EXEC's steps (a direct case's one step from running EXEC
        // on it, as AVL does).
        let steps = if s.steps.is_empty() {
            self.exec_case(s.case)?.steps
        } else {
            s.steps.clone()
        };
        let mut case = solve_json(
            self.file,
            self.mesh,
            &SolvedCase {
                case: s.case,
                title: &s.run_title,
                point: &s.point,
                solution: &s.solution,
                steps: &steps,
                deldes: &self.deldes,
                elements: self.listings.elements.is_some(),
            },
        );
        // T2655: the values `--elements` names beside `dcp`.
        if let Some(e) = self.listings.elements.filter(|e| e.adds()) {
            let fail = |e: String| {
                Stop::Error(format!(
                    "can't solve run case {} of {}: {e}",
                    s.case, self.name
                ))
            };
            let p = &s.point;
            let prep = self
                .prepared(p.mach, p.xyz_ref)
                .map_err(|e| fail(e.to_string()))?;
            add_elements_json(
                &mut case,
                e,
                self.mesh,
                &prep,
                (p, &s.solution),
                &self.deldes,
            )
            .map_err(|e| fail(e.to_string()))?;
        }
        // T3647: the pressures on both sides, of this very state.
        if self.listings.elements.is_some_and(|e| e.pressure) {
            let dcp = &s.solution.dcp;
            add_pressures_json(&mut case, self.mesh, dcp);
            let note = volar_cli::survey::pressure_note(self.name, self.file, self.mesh, dcp);
            if let Some(note) = note {
                volar_cli::tell_line!("{}: warning: run case {} of {note}", self.command(), s.case);
            }
        }
        // T1171: with `--polars`, the strips whose lookups went past a
        // table's edge, by what was outside (the warning's strips).
        if let Some(polars) = &self.polars {
            // T1484: with the strips' Reynolds number range (as `volar
            // polars --json` has it, T1453).
            add_state_json(&mut case, &s.clamps, &self.case_re_range(s.case)?);
            // T3001: and where each strip's profile drag comes from.
            add_drag_sources_json(&mut case, self.file, &polars.span).map_err(|e| {
                Stop::Error(format!(
                    "can't solve run case {} of {}: {e}",
                    s.case, self.name
                ))
            })?;
        }
        self.add_critical_json(s, &mut case)?;
        // T1412: with --wave-drag, Lock's wave drag's share of CD (as T1371
        // gives grid rows).
        if let Some(cdw) = self.wave_drag_share(s.case, &s.point, &s.solution)? {
            case["cdw"] = number(cdw);
        }
        // T2714: the strips decambered onto their section polars.
        if self.listings.decamber {
            case["decambered"] = self.decambered(s.case, &s.point)?.json();
        }
        // T1601: against a mesh at twice the vortex counts.
        if self.listings.convergence {
            let c = self.convergence(s.case, &s.point, &s.solution)?;
            case["convergence"] = volar_cli::solve_json::convergence_json(&c);
        }
        // T3212: and the case trimmed on that mesh.
        if self.listings.trim_convergence {
            let t = self.trim_convergence(s.case, &s.point, &s.solution)?;
            case["trim_convergence"] = t.json();
        }
        // T3234: the controls turned by their whole angles.
        if self.listings.whole_angles {
            let whole = self.whole_angles(s.case, &s.point, &s.solution)?;
            case["whole_angles"] = volar_cli::solve_json::totals_json(self.file, &s.point, &whole);
            if self.listings.decamber {
                case["whole_angles_decambered"] =
                    self.whole_angles_decambered(s.case, &s.point)?.json();
            }
        }
        // T3246: and trimmed that way.
        if self.listings.whole_angle_trim {
            let t = self.whole_angle_trim(s.case, &s.point, &s.solution)?;
            case["whole_angle_trim"] =
                volar_cli::solve_json::state_json(self.file, &t.point, &t.solution);
            if self.listings.decamber {
                case["whole_angle_trim"]["decambered"] =
                    self.whole_angles_decambered(s.case, &t.point)?.json();
            }
        }
        Ok(case)
    }

    /// `--polars --wave-drag` (T1412): the wave drag's share of CD at the
    /// solved state (`volar_aero::polar::polar_reading`, the solve's own
    /// lookups and projection) of run case `case` at `point`; `None`
    /// without the rule.
    fn wave_drag_share(
        &self,
        case: usize,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<Option<f64>, Stop> {
        let Some(polars) = &self.polars else {
            return Ok(None);
        };
        if polars.span.wave_drag.is_none() {
            return Ok(None);
        }
        let (file, mesh, p) = (self.file, self.mesh, point);
        let fail =
            |e: String| Stop::Error(format!("can't solve run case {case} of {}: {e}", self.name));
        let reynolds = self.strip_reynolds(case, polars.scales)?;
        volar_aero::polar::polar_reading(
            self.listings.forces,
            file,
            mesh,
            p,
            solution,
            &polars.span,
            &reynolds,
        )
        .map(|r| r.wave_share)
        .map_err(|e| fail(e.to_string()))
    }

    /// With `--karman-tsien`, a case's JSON gets the strips past Korn's
    /// critical Mach (T1347, the warning's strips) and those within
    /// [`CRITICAL_BAND`] below theirs (T1376, the second warning's
    /// strips). `volar solve` and, from T1386, the derivs, hinge and shear
    /// listings. `volar solve --critical-mach` (T1338) gives both lists
    /// without the rule too.
    fn add_critical_json(&self, s: &Solved, case: &mut Value) -> Result<(), Stop> {
        if self.karman_tsien() || self.listings.critical_mach {
            let rows = self.strip_criticals(s.case, &s.point, &s.solution)?;
            // T1338: `volar solve --critical-mach` gives each strip its own.
            if self.listings.critical_mach {
                volar_cli::critical::add_strips_json(case, &rows);
            }
            volar_cli::critical::add_lists_json(case, &rows, s.point.mach);
        }
        Ok(())
    }

    /// The run file with run case `case` (from 1) edited as a `.run`
    /// file's lines would set the overrides: each overridden variable
    /// constrained by its own value. `None` without a run file read (the
    /// default case then takes the overrides in
    /// [`Self::edited_default_point`]) or without overrides.
    fn edited_run(&self, case: usize) -> Option<RunFile> {
        let targets = self.targets(case);
        if targets.is_empty() {
            return None;
        }
        let RunFile::Read { tables, report } = self.run else {
            return None;
        };
        let mut tables = tables.clone();
        let r = references(&self.file.header);
        let refs = volar_io::run::flight::FlightReferences {
            sref: r.sref,
            cref: r.cref,
            bref: r.bref,
        };
        volar_cli::trim_edit::edit_case(&mut tables, case, &targets, refs, &self.mass);
        Some(RunFile::Read {
            tables,
            report: report.clone(),
        })
    }

    /// The overrides as [`volar_cli::trim_edit::TrimTargets`] (T1663: the
    /// edit `volar modes` shares).
    fn targets(&self, case: usize) -> volar_cli::trim_edit::TrimTargets {
        let o = self.overrides;
        volar_cli::trim_edit::TrimTargets {
            alpha: o.alpha,
            cl: o.cl,
            beta: o.beta,
            rates: o.rates,
            controls: self.controls.clone(),
            moment_zero: self.moment_zero.clone(),
            velocity: o.velocity,
            load_factor: o.load_factor,
            mach: o.mach,
            x_cg: o
                .x_cg
                .or_else(|| self.balanced.borrow().get(&case).copied()),
        }
    }

    /// `--static-margin` (T3889): the place of run case `case`'s center of
    /// gravity from which its own trim has that margin.
    fn balance(&self, case: usize) -> Result<(), Stop> {
        let Some(percent) = self.overrides.static_margin else {
            return Ok(());
        };
        if self.balanced.borrow().contains_key(&case) {
            return Ok(());
        }
        let header = &self.file.header;
        let cref = references(header).cref;
        let because = |why: String| {
            Stop::Error(format!(
                "--static-margin {percent}: run case {case} of {}: {why}",
                self.name
            ))
        };
        let neutral_point = |x: f64| {
            let there = self.with_geometry(self.file, self.mesh, self.polars.clone());
            there.balanced.borrow_mut().insert(case, x);
            let s = there.solved(case)?;
            let d = stability_parts(header, Derivs::Stability, &s.point, &s.solution.totals);
            Ok::<_, Stop>(d.summary.neutral_point)
        };
        let own = self.constraints(case)?.xyz_ref[0];
        let x = volar_cli::trim_edit::place_at_margin(percent, cref, own, neutral_point)?
            .map_err(because)?;
        self.balanced.borrow_mut().insert(case, x);
        if !self.listings.quiet {
            volar_cli::tell_line!(
                "{}: note: run case {case} of {}: a static margin of {percent} % is at X_cg = {x}",
                self.command(),
                self.name
            );
        }
        Ok(())
    }

    /// AVL's default case (no run file read) with the overrides: its
    /// rates are zero, so the angles set directly are all that changes.
    fn edited_default_point(&self, case: usize, mut p: OperatingPoint) -> OperatingPoint {
        edit_default_point(&mut p, &self.targets(case));
        p
    }

    /// The solver's setup at `mach` and `xyz_ref` (the bodies' point too)
    /// with the force options (T2782): the last one again when it is there
    /// (T3623).
    fn prepared(
        &self,
        mach: f64,
        xyz_ref: [f64; 3],
    ) -> Result<std::sync::Arc<volar_aero::Prepared>, volar_aero::SolveError> {
        let of = (self.file, self.mesh, self.listings.forces);
        let (setup, shared) = self.setup.at(of, mach, xyz_ref)?;
        self.setup_shared.set(shared);
        Ok(setup)
    }

    /// Run case `case` (from 1), solved afresh: the bodies set up about
    /// the case's own reference point (T098).
    fn solved(&self, case: usize) -> Result<Solved, Stop> {
        self.balance(case)?;
        let (file, mesh) = (self.file, self.mesh);
        let edited = self.edited_run(case);
        let run = edited.as_ref().unwrap_or(self.run);
        let axes = AxisOptions::default();
        let control_names = file.control_names();
        let deldes = &self.deldes;
        let mut clamped = Vec::new();
        let (point, solution, steps) =
            match operating_point(run, &file.header, control_names.len(), case - 1, axes) {
                // T738: AVL's X command runs EXEC on a direct case too, and
                // a lift drives alpha in AVL's default case (T3199).
                Ok(_) if self.listings.trim || self.overrides.cl.is_some() => {
                    let t = self.timed(TRIM_STAGE, || self.exec_case(case))?;
                    clamped = self.warn_trimmed_clamps(case, &t.point, &t.solution)?;
                    (t.point, t.solution, t.steps)
                }
                Ok(p) => {
                    let p = if edited.is_none() {
                        self.edited_default_point(case, p)
                    } else {
                        p
                    };
                    let cant = |e: volar_aero::SolveError| {
                        Stop::Error(format!("can't solve run case {case} of {}: {e}", self.name))
                    };
                    let solution = if let Some(polars) = &self.polars {
                        let reynolds = self.strip_reynolds(case, polars.scales)?;
                        let prep = self.timed(SETUP_STAGE, || self.prepared(p.mach, p.xyz_ref));
                        let prep = prep.map_err(cant)?;
                        let (solution, clamps) = self
                            .timed(SOLVE_STAGE, || {
                                volar_aero::polar::solve_with_span_polars_clamps(
                                    &prep,
                                    file,
                                    mesh,
                                    &p,
                                    deldes,
                                    Some(&polars.span),
                                    &reynolds,
                                )
                            })
                            .map_err(|e| {
                                Stop::Error(format!(
                                    "can't solve run case {case} of {}: {e}",
                                    self.name
                                ))
                            })?;
                        // T1100: which strips read past a table's edge.
                        self.warn_clamps(case, &clamps);
                        self.note_re_range(case, &clamps, &reynolds);
                        self.warn_critical_mach(case, &p, &solution)?;
                        clamped = clamps;
                        solution
                    } else if self.listings.timing {
                        // `solve`'s two halves, timed apart: the same calls.
                        let prep = self.timed(SETUP_STAGE, || self.prepared(p.mach, p.xyz_ref));
                        let prep = prep.map_err(cant)?;
                        self.timed(SOLVE_STAGE, || prep.solve(file, mesh, &p, deldes))
                            .map_err(cant)?
                    } else {
                        // `volar_aero::solve`, with the force options.
                        self.prepared(p.mach, p.xyz_ref)
                            .and_then(|prep| prep.solve(file, mesh, &p, deldes))
                            .map_err(cant)?
                    };
                    (p, solution, Vec::new())
                }
                Err(
                    volar_aero::DirectError::Trimmed { .. } | volar_aero::DirectError::Unset { .. },
                ) => {
                    // A case that lacks a constraint gets the message of the
                    // same EXEC (T3564).
                    // T759: EXEC's Newton loop from a fresh session's state
                    // (zero angles, rates and deflections), the bodies set
                    // up about the case's own reference point (T396).
                    let t = self.timed(TRIM_STAGE, || self.exec_case(case))?;
                    clamped = self.warn_trimmed_clamps(case, &t.point, &t.solution)?;
                    (t.point, t.solution, t.steps)
                }
                Err(e) => {
                    let source = match run {
                        RunFile::Read { .. } => self.run_name(),
                        _ => format!(
                            "{} (no run-case file read: AVL's one default case)",
                            self.name
                        ),
                    };
                    return Err(Stop::Error(format!("{source}: {e}")));
                }
            };
        // T1015: VOLAR's own solver warnings (a nearly singular influence
        // matrix, T995), which AVL does not give, on stderr so scripts
        // see them; stdout stays AVL's listing.
        for w in solution
            .warnings
            .iter()
            .filter(|_| !self.listings.check_solve)
        {
            volar_cli::tell_line!(
                "{}: warning: run case {case} of {}: {w}",
                self.command(),
                self.name
            );
        }
        let refs = references(&file.header);
        let values = total_force_values(&point, &solution, refs, axes);
        let run_title = run_title(run, case);
        Ok(Solved {
            case,
            point,
            solution,
            values,
            run_title,
            steps,
            clamps: clamped,
        })
    }

    /// `volar loads` (T994): every load of run case `case`'s solved state
    /// `point` (the bodies set up about its reference point, as the solve
    /// did), each force times `q`, as CSV.
    fn loads_csv(
        &self,
        case: usize,
        (point, solution): (&OperatingPoint, &volar_aero::Solution),
        q: f64,
        clamps: &volar_aero::polar::StripClamps,
    ) -> Result<String, Stop> {
        use volar_aero::loads::{Load, write_csv};
        let (file, mesh) = (self.file, self.mesh);
        let fail = |e: volar_aero::SolveError| {
            Stop::Error(format!(
                "can't compute the loads of run case {case} of {}: {e}",
                self.name
            ))
        };
        let prep = self.prepared(point.mach, point.xyz_ref).map_err(fail)?;
        let times = |v: volar_geom::Vec3| volar_geom::Vec3::new(q * v.x, q * v.y, q * v.z);
        let loads = match &self.polars {
            // T1112: the viscous loads from the section polars' drag.
            Some(polars) => {
                let reynolds = self.strip_reynolds(case, polars.scales)?;
                polar_loads(
                    &prep,
                    file,
                    mesh,
                    point,
                    &self.deldes,
                    &polars.span,
                    &reynolds,
                    // T1271: `--resultant` sums the couples even when the
                    // CSV leaves them out.
                    self.listings.loads_couples || self.listings.loads_resultant,
                )
                .map_err(|e| {
                    Stop::Error(format!(
                        "can't compute the loads of run case {case} of {}: {e}",
                        self.name
                    ))
                })?
            }
            None => prep.loads(mesh, point, &self.deldes).map_err(fail)?,
        };
        let loads: Vec<Load> = loads
            .into_iter()
            .map(|l| match l {
                Load::Surface(mut e) => {
                    e.force = times(e.force);
                    Load::Surface(e)
                }
                Load::Viscous(mut v) => {
                    v.force = times(v.force);
                    Load::Viscous(v)
                }
                Load::Body(mut b) => {
                    b.force = times(b.force);
                    Load::Body(b)
                }
                Load::Couple(mut c) => {
                    c.moment = times(c.moment);
                    Load::Couple(c)
                }
            })
            .collect();
        let res = self
            .listings
            .loads_resultant
            .then(|| resultants(&loads, point.xyz_ref, self.polars.is_some()));
        // T1301: the total in coefficients, as the FT listing has them.
        let coefficients = res.as_ref().map(|r| {
            resultant_coefficients(
                r,
                q,
                references(&file.header),
                (point.cdref, vinfab(point.alpha, point.beta).v),
            )
        });
        if let (Some(r), Some(c)) = (&res, &coefficients) {
            volar_cli::tell!("{}", resultant_text(case, r));
            volar_cli::tell!("{}", coefficients_text(case, c));
        }
        let loads: Vec<Load> = if self.listings.loads_couples {
            loads
        } else {
            loads
                .into_iter()
                .filter(|l| !matches!(l, Load::Couple(_)))
                .collect()
        };
        let csv = if let Some(at) = self.listings.loads_per_strip {
            use volar_aero::loads::{strip_loads, write_strip_csv};
            write_strip_csv(&strip_loads(mesh, &loads, at), &loads)
        } else {
            write_csv(&loads)
        };
        Ok(if self.listings.loads_json {
            // T1387: with --karman-tsien, the critical-Mach strips.
            let critical = if self.karman_tsien() {
                let machs = self.critical_machs(case, point, solution)?;
                Some(critical_bands(&machs, point.mach))
            } else {
                None
            };
            // T1417: with --wave-drag, its share of CD.
            let cdw = self.wave_drag_share(case, point, solution)?;
            let res = res.as_deref().zip(coefficients);
            self.loads_json(case, q, &csv, clamps, res, (critical, cdw))?
        } else {
            csv
        })
    }

    /// `volar survey` (T2792): the velocities of run case `case`'s solved
    /// state `point` at `points`, as OPER's `OB` lists them or as CSV.
    fn survey_text(
        &self,
        case: usize,
        point: &OperatingPoint,
        points: &[volar_geom::Vec3],
        format: &volar_cli::survey::SurveyFormat,
        title: &str,
    ) -> Result<String, Stop> {
        use volar_cli::survey::SurveyFormat;
        let (file, mesh) = (self.file, self.mesh);
        let fail = |e: volar_aero::SolveError| {
            Stop::Error(format!(
                "can't compute the flow survey of run case {case} of {}: {e}",
                self.name
            ))
        };
        let r = point.xyz_ref;
        let prep = self.prepared(point.mach, r).map_err(fail)?;
        let v = volar_cli::survey::velocities(&prep, file, mesh, point, &self.deldes, points)
            .map_err(fail)?;
        let state = self.survey_state(point);
        Ok(match format {
            SurveyFormat::Listing => volar_aero::off_body_listing(&state, points, &v),
            SurveyFormat::Csv => volar_cli::survey::survey_csv(&state, points, &v),
            SurveyFormat::Vtk(shapes) => volar_cli::survey::survey_vtk(&state, points, &v, shapes),
            SurveyFormat::Json => {
                let head = self.case_json(case, title);
                let mut v = volar_cli::survey::survey_json(head, &state, points, &v);
                volar_cli::force_options::add_json(&mut v, self.listings.forces);
                format!("{v}\n")
            }
        })
    }

    /// `volar pressures` (T2799): the outer surfaces with the pressures of
    /// the loads `dcp`, as JSON without a `format`.
    fn pressures_text(
        &self,
        (case, title): (usize, &str),
        point: &OperatingPoint,
        dcp: &[f64],
        format: Option<volar_cli::cli::PressureFormat>,
    ) -> Result<String, Stop> {
        let surfaces = volar_aero::oml::oml_surfaces(self.mesh, dcp)
            .map_err(|_| Stop::Error(volar_cli::survey::no_pressures(self.name, self.mesh)))?;
        if let Some(note) = volar_cli::survey::nan_note(self.file, self.mesh, &surfaces) {
            volar_cli::tell_line!(
                "{}: warning: run case {case} of {}: {note}",
                self.command(),
                self.name
            );
        }
        let Some(format) = format else {
            let (head, state) = (self.case_json(case, title), self.survey_state(point));
            let mut v = volar_cli::survey::pressures_json(head, &state, &surfaces);
            volar_cli::force_options::add_json(&mut v, self.listings.forces);
            return Ok(format!("{v}\n"));
        };
        Ok(match format {
            volar_cli::cli::PressureFormat::Avl => volar_aero::oml::oml_text(&surfaces),
            volar_cli::cli::PressureFormat::Csv => volar_aero::oml::oml_csv(&surfaces),
            volar_cli::cli::PressureFormat::Vtk => volar_aero::oml::oml_vtk(&surfaces),
        })
    }

    /// The solved state and the reference values for the survey's listing
    /// and the JSON objects.
    fn survey_state(&self, point: &OperatingPoint) -> volar_aero::SurveyState {
        volar_aero::SurveyState {
            refs: references(&self.file.header),
            xyz_ref: point.xyz_ref,
            axes: AxisOptions::default(),
            alpha: point.alpha,
            beta: point.beta,
            mach: point.mach,
        }
    }

    /// The first keys of the JSON of one run case: the files, the case, its
    /// title and the design variables.
    fn case_json(&self, case: usize, title: &str) -> Value {
        json!({
            "file": self.name,
            "run": self.run_json(),
            "case": case,
            "title": title.trim(),
            "designs": self.designs_json(),
        })
    }

    /// The run file's name for a JSON object, null without one.
    fn run_json(&self) -> Value {
        match self.run {
            RunFile::Read { .. } => json!(self.run_path.display().to_string()),
            _ => Value::Null,
        }
    }

    /// T1219: every design variable with its value (`--design`).
    fn designs_json(&self) -> Value {
        let names = self.file.design_names().into_iter().zip(&self.deldes);
        names
            .map(|(name, v)| (name.to_string(), number(*v)))
            .collect::<serde_json::Map<String, Value>>()
            .into()
    }

    /// `volar loads --json` (T1210): the loads CSV `csv` of run case `case`
    /// as one JSON object: the file, run file, case and `q`, then one
    /// object per load in the CSV's order (`kind`, `surface_or_body`,
    /// `strip_or_segment`, `vortex` (null for the viscous and body loads),
    /// `point`, `force`), the numbers as the CSV has them (they read back
    /// to the same bits); `polars` names the side file with `--polars`.
    fn loads_json(
        &self,
        case: usize,
        q: f64,
        csv: &str,
        clamps: &volar_aero::polar::StripClamps,
        res: Option<(&[Resultant], [f64; 6])>,
        (critical, cdw): (Option<CriticalLists>, Option<f64>),
    ) -> Result<String, Stop> {
        let loads: Vec<Value> = csv
            .lines()
            .skip(1)
            .map(|line| {
                let f: Vec<&str> = line.split(',').collect();
                let int = |i: usize| -> Value {
                    if f[i].is_empty() {
                        Value::Null
                    } else {
                        json!(f[i].parse::<usize>().expect("the CSV's own index"))
                    }
                };
                let num = |i: usize| number(f[i].parse::<f64>().expect("the CSV's own number"));
                // T2664: `--per-strip`'s rows, with a moment and no vortex.
                if self.listings.loads_per_strip.is_some() {
                    return json!({
                        "kind": f[0],
                        "surface_or_body": int(1),
                        "strip_or_segment": int(2),
                        "point": [num(3), num(4), num(5)],
                        "force": [num(6), num(7), num(8)],
                        "moment": [num(9), num(10), num(11)],
                    });
                }
                json!({
                    "kind": f[0],
                    "surface_or_body": int(1),
                    "strip_or_segment": int(2),
                    "vortex": int(3),
                    "point": [num(4), num(5), num(6)],
                    "force": [num(7), num(8), num(9)],
                })
            })
            .collect();
        let mut v = json!({
            "file": self.name,
            "run": self.run_json(),
            "case": case,
            "designs": self.designs_json(),
            "q": number(q),
            "loads": loads,
        });
        if self.karman_tsien() {
            v["karman_tsien"] = Value::Bool(true);
        }
        // T1355: Lock's wave drag's kappa.
        if let Some(k) = self.listings.wave_drag {
            v["wave_drag"] = number(k);
        }
        volar_cli::force_options::add_json(&mut v, self.listings.forces);
        // T1417: the wave drag's share of CD (T1412).
        if let Some(cdw) = cdw {
            v["cdw"] = number(cdw);
        }
        if let Some(p) = &self.listings.polars {
            add_side_json(&mut v, p);
            // T1214, T2662: the strips whose polar lookups went past a
            // table's edges and the strips' Reynolds number range, as the
            // listings' JSON has them.
            add_state_json(&mut v, clamps, &self.case_re_range(case)?);
        }
        if let Some((r, c)) = res {
            v["resultant"] = resultant_json(r);
            // T1503: the coefficients line's numbers.
            v["coefficients"] = Value::Object(
                COEFFICIENT_NAMES
                    .iter()
                    .zip(c)
                    .map(|(k, x)| ((*k).to_string(), number(x)))
                    .collect(),
            );
        }
        // T1387: the strips past Korn's critical Mach and near it, as
        // `volar solve --json` names them.
        if let Some((past, near)) = critical {
            v["critical_mach_strips"] = json!(past);
            v["near_critical_strips"] = json!(near);
        }
        Ok(format!("{v}\n"))
    }

    /// `volar grid` (T950): every combination of `g`'s values set on run
    /// case `case`'s solved state `point` (`volar_aero::sweep::grid`),
    /// solved by `solve_grid` and written by `table_csv` (angles in the
    /// table in radians, as the library writes them). A state that fails
    /// to solve has its error in the table.
    fn grid_csv(&self, case: usize, point: &OperatingPoint, g: &Grid) -> Result<String, Stop> {
        use volar_aero::sweep::{solve_states, table_csv};
        use volar_cli::grid_table::{
            Columns, critical_lists, one_trim_note, polar_grid, rows, shared_names, table_states,
            vary_states,
        };
        let file = self.file;
        let model = (file, self.name);
        let base = (point, self.deldes.as_slice());
        let states = match &g.states {
            Some(table) => table_states(model, base, table).map_err(Stop::Error)?,
            None => vary_states(model, base, &g.axes)
                .map_err(|e| Stop::Error(format!("--vary: {e}")))?,
        };
        let points = &states.points;
        // T3379: a name that is a control's and a design variable's.
        if !self.listings.quiet {
            for text in shared_names(model, "--vary", &g.axes) {
                volar_cli::tell_line!("volar grid: warning: {text}");
            }
            // T3416: a grid of the one trimmed alpha.
            let icon = self.constraints(case)?.icon;
            if let Some(note) = one_trim_note(file, case, &icon, &g.axes) {
                volar_cli::tell_line!("volar grid: note: {note}");
            }
        }
        // T2806: `--quiet` leaves the lines out.
        let total = points.len();
        let mut lines = volar_cli::progress::Lines::default();
        let mut report = |done: usize| {
            if g.progress
                && !self.listings.quiet
                && let Some(line) = lines.next(done, total)
            {
                volar_cli::tell_line!("volar grid: {line}");
            }
        };
        // T3178: OPER's force options, at every state.
        let forces = self.listings.forces;
        let (results, setups, each) = match &self.polars {
            // T1104: each state with the section polars, as `solve --polars`.
            Some(polars) => {
                let reynolds = self.strip_reynolds(case, polars.scales)?;
                // T1371: the wave drag's share of CDvis, for the JSON rows.
                let cdw = g.json && polars.span.wave_drag.is_some();
                let (results, setups, clamps, each, shares) = self
                    .timed(GRID_STAGE, || {
                        polar_grid(
                            file,
                            self.mesh,
                            (points, &states.deldes),
                            &polars.span,
                            &reynolds,
                            (cdw, forces),
                            &mut report,
                        )
                    })
                    .map_err(|e| {
                        Stop::Error(format!("can't solve run case {case} of {}: {e}", self.name))
                    })?;
                self.warn_clamps(case, &clamps);
                self.warn_grid_critical_mach(case, points, &results)?;
                (results, setups, Some((each, shares)))
            }
            None => {
                let (results, setups) = self.timed(GRID_STAGE, || {
                    let how = (g.fast, forces);
                    let deldes = |k: usize| states.deldes[k].as_slice();
                    solve_states(file, self.mesh, points, &deldes, how, &mut report)
                });
                (results, setups, None)
            }
        };
        // T1370: each state's strips past Korn's critical Mach, and (T1375)
        // those in the band below theirs; T2678: without polars too.
        let critical = if self.karman_tsien() || self.listings.critical_mach {
            let t = volar_cli::critical::thickness_ratios(file, self.path)
                .map_err(|e| Stop::Error(format!("run case {case} of {}: {e}", self.name)))?;
            critical_lists((self.mesh, &t), points, &results, self.critical_kappa())
        } else {
            vec![CriticalLists::default(); points.len()]
        };
        if self.listings.timing {
            let plural = |n: usize| if n == 1 { "" } else { "s" };
            volar_cli::tell_line!(
                "volar grid: case {case}: {} state{}, {setups} factorized setup{}",
                points.len(),
                plural(points.len()),
                plural(setups)
            );
        }
        let failed = results.iter().filter(|r| r.is_err()).count();
        self.grid_failed.set((failed, results.len()));
        let columns = Columns {
            derivatives: g.derivatives,
            printed_moments: g.printed_moments,
            past_mcr: self.listings.critical_mach,
        };
        let rows = rows(file, &states, &results, &critical, columns);
        let csv = table_csv(&rows)
            .map_err(|e| Stop::Error(format!("can't write the table of run case {case}: {e}")))?;
        // T1580: the CSV's columns and numbers, as `volar sweep --parquet`.
        if let Some(p) = &g.parquet {
            volar_aero::sweep::read_sweep_file_csv(&csv)
                .map_err(|e| e.to_string())
                .and_then(|table| volar_cli::sweep_parquet::to_parquet(&table))
                .and_then(|bytes| {
                    volar_cli::output::write_file(p, bytes, true).map_err(|e| e.to_string())
                })
                .map_err(|e| Stop::Error(format!("can't write {}: {e}", p.display())))?;
        }
        if g.json {
            let re_range = self.case_re_range(case)?;
            return Ok(self.grid_json(case, &rows, g, (each.as_ref(), &critical), &re_range));
        }
        Ok(csv)
    }

    /// `volar grid --json` (T952): the table's rows as one JSON object
    /// (docs/schema/grid.schema.json), the numbers as the CSV has them.
    fn grid_json(
        &self,
        case: usize,
        rows: &[volar_aero::sweep::SweepRow],
        g: &Grid,
        (clamps, critical): (Option<&GridPolarExtras>, &[CriticalLists]),
        re_range: &ReRange,
    ) -> String {
        use volar_aero::sweep::{DERIVATIVES, OUTPUTS, PRINTED_MOMENTS};
        let named = |names: &[&str], values: &[f64]| -> Value {
            names
                .iter()
                .zip(values)
                .map(|(n, v)| ((*n).to_string(), number(*v)))
                .collect::<serde_json::Map<_, _>>()
                .into()
        };
        // T3379: the design variables with a value in each row.
        let names = self.file.design_names();
        let designs: Vec<&str> = rows.first().map_or_else(Vec::new, |r| {
            r.designs
                .iter()
                .map(|&(number, _)| names[number - 1])
                .collect()
        });
        let rows: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let mut row = json!({
                    "alpha": number(r.alpha),
                    "beta": number(r.beta),
                    "wrot": r.wrot.iter().map(|v| number(*v)).collect::<Vec<_>>(),
                    "delcon": r.delcon.iter().map(|v| number(*v)).collect::<Vec<_>>(),
                    "outputs": r.result.as_ref().map_or(Value::Null, |v| named(&OUTPUTS, v)),
                    "derivatives": r.derivatives.as_ref().map_or(Value::Null, |v| named(&DERIVATIVES, v)),
                    "error": r.result.as_ref().err().map_or(Value::Null, |e| json!(e)),
                });
                // T3379: the design variables' values, with the CSV's columns.
                if !r.designs.is_empty() {
                    row["deldes"] = r.designs.iter().map(|(_, v)| number(*v)).collect();
                }
                // T1368: the state's Mach number, with the CSV's column.
                if let Some(m) = r.mach {
                    row["mach"] = number(m);
                }
                // T2596: with `--printed-moments`, null for a failed state.
                if g.printed_moments {
                    row["printed_moments"] = r
                        .printed_moments
                        .as_ref()
                        .map_or(Value::Null, |v| named(&PRINTED_MOMENTS, v));
                }
                if let Some(n) = r.past_mcr {
                    row["past_mcr"] = json!(n);
                } else if self.listings.critical_mach {
                    row["past_mcr"] = Value::Null;
                }
                // T1172: with `--polars`, the state's clamped strips.
                if let Some((c, _)) = clamps {
                    row["clamped"] = clamped_json(&c[k]);
                }
                if clamps.is_some() || self.listings.critical_mach {
                    // T1370: the strips past Korn's critical Mach there
                    // (empty without --karman-tsien).
                    row["critical_mach_strips"] = json!(critical[k].0);
                    // T1375: the strips within CRITICAL_BAND below theirs.
                    row["near_critical_strips"] = json!(critical[k].1);
                }
                if let Some((_, shares)) = clamps {
                    // T1371: with --wave-drag, Lock's wave drag's share of
                    // CDvis (the same lookups and projection as CD's).
                    if let Some(cdw) = shares[k] {
                        row["cdw"] = number(cdw);
                    }
                }
                row
            })
            .collect();
        let run = match self.run {
            RunFile::Read { .. } => json!(self.run_path.display().to_string()),
            _ => Value::Null,
        };
        let mut v = json!({
            "file": self.name,
            "run": run,
            "case": case,
            "controls": self.file.control_names(),
            "derivatives": g.derivatives,
            "rows": rows,
        });
        if !designs.is_empty() {
            v["designs"] = json!(designs);
        }
        // T1113: the side file `--polars` read, as given.
        if let Some(p) = &self.listings.polars {
            add_side_json(&mut v, p);
            // T1486: the strips' Reynolds number range, the same at every
            // row (the run case's velocity and density set it; no --vary
            // quantity moves it).
            re_range.add_json(&mut v);
        }
        volar_cli::force_options::add_json(&mut v, self.listings.forces);
        // T1350: the tables read with the Karman-Tsien rule.
        if self.karman_tsien() {
            v["karman_tsien"] = Value::Bool(true);
        }
        // T2678: the critical Mach numbers' kappa.
        if self.listings.critical_mach {
            v["kappa"] = number(self.critical_kappa());
        }
        // T1355: Lock's wave drag's kappa.
        if let Some(k) = self.listings.wave_drag {
            v["wave_drag"] = number(k);
        }
        format!("{v}\n")
    }

    /// `volar loads`, `survey` or `pressures` with `--case all|LIST
    /// --output DIR` (T942, T3033): each run case's file as
    /// `DIR/NAME_case<k>.EXT` (an existing file refused unless `--force`),
    /// each path listed on stdout; a case whose trim fails is named on
    /// stderr and skipped, exit code 1 at the end.
    fn case_files(
        &self,
        case: CaseArg,
        run: &RunFile,
        ext: &str,
        fail: &dyn Fn(String) -> ExitCode,
    ) -> ExitCode {
        let dir = self.listings.output.as_deref().expect("checked by run");
        let command = self.command();
        let cases: Vec<usize> = match case {
            CaseArg::List(ks) => ks,
            _ => {
                let n = match run {
                    RunFile::Read { tables, .. } => tables.nrun,
                    _ => 1,
                };
                (1..=n).collect()
            }
        };
        if let Err(e) = std::fs::create_dir_all(dir) {
            return fail(format!("can't make {}: {e}", dir.display()));
        }
        let stem = self
            .path
            .file_stem()
            .map_or_else(|| "volar".into(), |s| s.to_string_lossy().into_owned());
        let mut skipped = 0;
        for &k in &cases {
            let text = match self.listing(k) {
                Ok(t) => t,
                Err(Stop::TrimFailed(why)) => {
                    volar_cli::tell_line!("{command}: skipped {why}");
                    skipped += 1;
                    continue;
                }
                Err(Stop::Error(msg)) => return fail(msg),
            };
            let file = dir.join(format!("{stem}_case{k}.{ext}"));
            let written =
                volar_cli::output::write_file(&file, text.as_bytes(), self.listings.force);
            if let Err(e) = written {
                let why = if e.kind() == std::io::ErrorKind::AlreadyExists {
                    "it exists; add --force to replace it".to_string()
                } else {
                    e.to_string()
                };
                return fail(format!("can't write {}: {why}", file.display()));
            }
            volar_cli::say_line!("{}", file.display());
        }
        if skipped > 0 {
            let n = cases.len();
            return fail(format!(
                "{skipped} of {n} run case{} failed to trim and {} skipped",
                if n == 1 { "" } else { "s" },
                if skipped == 1 { "was" } else { "were" }
            ));
        }
        ExitCode::SUCCESS
    }

    /// `volar check --solve` (T941): every run case solved as `volar solve
    /// --case all` solves it; on stdout a line per failed trim or other
    /// error (`RUN: run case K: error: ...`) and per solver warning
    /// (`FILE: run case K: warning: ...`), then a summary line. Exit code 1
    /// when a case failed.
    fn check_cases(&self, run: &RunFile) -> ExitCode {
        let n = match run {
            RunFile::Read { tables, .. } => tables.nrun,
            _ => 1,
        };
        let run_name = self.run_name();
        let mut text = String::new();
        let (mut failed, mut warned) = (0, 0);
        for k in 1..=n {
            match self.solved(k) {
                Ok(s) => {
                    for w in &s.solution.warnings {
                        warned += 1;
                        text.push_str(&format!("{}: run case {k}: warning: {w}\n", self.name));
                    }
                    // T1487: a Reynolds number clamp gets the strips'
                    // range (T1480's note), not counted as a warning.
                    if let Some(p) = &self.polars
                        && s.clamps.iter().any(|(_, c)| c.reynolds)
                    {
                        let reynolds = match self.strip_reynolds(k, p.scales) {
                            Ok(r) => r,
                            Err(Stop::TrimFailed(msg) | Stop::Error(msg)) => {
                                failed += 1;
                                text.push_str(&format!(
                                    "{}: run case {k}: error: {msg}\n",
                                    self.name
                                ));
                                continue;
                            }
                        };
                        let re = self.re_range(&reynolds);
                        if let Some((lo, hi)) = re.range {
                            let at = StripTables::ends_text(re.ends);
                            text.push_str(&format!(
                                "{}: run case {k}: note: re_range: Re {lo} to Re {hi} over the \
                                 strips with a polar{at}\n",
                                self.name
                            ));
                        }
                    }
                }
                Err(Stop::TrimFailed(why)) => {
                    failed += 1;
                    let prefix = format!("run case {k} of {run_name}: ");
                    let msg = why.strip_prefix(&prefix).unwrap_or(&why);
                    text.push_str(&format!("{run_name}: run case {k}: error: {msg}\n"));
                }
                Err(Stop::Error(msg)) => {
                    failed += 1;
                    text.push_str(&format!("{}: run case {k}: error: {msg}\n", self.name));
                }
            }
        }
        let plural =
            |k: usize, one: &str, many: &str| format!("{k} {}", if k == 1 { one } else { many });
        // T1458: a side file with the `swept` line was solved swept.
        let swept = if self.polars.as_ref().is_some_and(|p| p.swept) {
            ", with simple sweep theory"
        } else {
            ""
        };
        text.push_str(&format!(
            "{}: solved {}{swept}, {} failed, {}\n",
            self.name,
            plural(n - failed, "run case", "run cases"),
            failed,
            plural(warned, "warning", "warnings")
        ));
        let _ = volar_cli::output::out().write_all(text.as_bytes());
        if failed > 0 {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }

    /// `f()`, its time kept as stage `name` when `--timing` is on.
    fn timed<T>(&self, name: &'static str, f: impl FnOnce() -> T) -> T {
        let start = std::time::Instant::now();
        let out = f();
        if self.listings.timing {
            let name = match (self.setup_shared.get(), name) {
                (true, SETUP_STAGE) => SHARED_SETUP_STAGE,
                (true, TRIM_STAGE) => SHARED_TRIM_STAGE,
                _ => name,
            };
            self.stages.borrow_mut().push((name, start.elapsed()));
        }
        out
    }

    /// [`Model::listing`], with `--timing`'s lines for the case on stderr
    /// once it is done (T355): each stage, the listings (the rest of the
    /// time) and the total, in milliseconds.
    fn timed_listing(&self, case: usize) -> Result<String, Stop> {
        if !self.listings.timing {
            return self.listing(case);
        }
        self.stages.borrow_mut().clear();
        let start = std::time::Instant::now();
        let out = self.listing(case);
        let total = start.elapsed();
        let stages = std::mem::take(&mut *self.stages.borrow_mut());
        let solved: std::time::Duration = stages.iter().map(|(_, d)| *d).sum();
        let command = self.command();
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
        let mut text = String::new();
        for (name, d) in &stages {
            text.push_str(&format!(
                "{command}: case {case}: {name} {:.3} ms\n",
                ms(*d)
            ));
        }
        if out.is_ok() {
            text.push_str(&format!(
                "{command}: case {case}: {LISTING_STAGE} {:.3} ms\n",
                ms(total.saturating_sub(solved))
            ));
        }
        text.push_str(&format!(
            "{command}: case {case}: total {:.3} ms\n",
            ms(total)
        ));
        let _ = std::io::stderr().lock().write_all(text.as_bytes());
        out
    }

    /// The text `volar solve` prints for run case `case`: FT, then the
    /// listings asked for.
    fn listing(&self, case: usize) -> Result<String, Stop> {
        volar_io::text::with_latin1_widths(self.latin1, || self.listing_text(case))
    }

    fn listing_text(&self, case: usize) -> Result<String, Stop> {
        let (file, mesh) = (self.file, self.mesh);
        let Solved {
            point,
            solution,
            values,
            run_title,
            steps,
            clamps,
            ..
        } = self.solved(case)?;
        if let Some(q) = self.listings.loads {
            return self.loads_csv(case, (&point, &solution), q, &clamps);
        }
        if let Some(g) = &self.listings.grid {
            return self.grid_csv(case, &point, g);
        }
        if let Some((points, format)) = &self.listings.survey {
            return self.survey_text(case, &point, points, format, &run_title);
        }
        if let Some(format) = self.listings.pressures {
            return self.pressures_text((case, &run_title), &point, &solution.dcp, format);
        }
        let axes = AxisOptions::default();
        let control_names = file.control_names();
        let refs = references(&file.header);
        let head = TotalForceHeader {
            title: &file.header.title,
            n_surfaces: mesh.surfaces.len(),
            n_strips: mesh.strips.len(),
            n_vortices: mesh.vortices.len(),
            refs,
            xyz_ref: point.xyz_ref,
            axes,
            run_title: &run_title,
        };
        let controls: Vec<(&str, f64)> = control_names
            .iter()
            .copied()
            .zip(point.delcon.iter().copied())
            .collect();
        let designs: Vec<(&str, f64)> = file
            .design_names()
            .iter()
            .copied()
            .zip(self.deldes.iter().copied())
            .collect();
        let l = &self.listings;
        if l.hinge {
            // AVL's HM prints the table alone; `--mrf FILE` (T900) also
            // keeps its MRF file.
            if l.mrf_file.is_some() {
                let state_case = self.state_case(case);
                let state = SolvedState {
                    case: &state_case,
                    mesh,
                    point: &point,
                    solution: &solution,
                    run_case: case - 1,
                    axes,
                };
                self.push_mrf(&state, &[Listing::Hm])?;
            }
            let (density, velocity) = self.density_velocity(case);
            let rows = hinge_rows(&control_names, &solution, &point);
            return Ok(hinge_table(refs, &rows, density, velocity));
        }
        // T758: EXEC's iteration listing first, as AVL prints it before
        // the totals (FORMAT 1902 and 1905); none for a direct case.
        let mut out = String::new();
        if l.trace && !steps.is_empty() {
            let text = trim_listing(&file.control_name_bytes(), &steps);
            out += &volar_io::text::decode(&text).text;
        }
        out += &total_forces_text(&head, &values, &controls, &designs);
        let (dir, xyz_ref) = (axes.dir(), point.xyz_ref);
        if let Some(folder) = &l.mrf {
            let t = &solution.totals;
            let fs = vinfab(point.alpha, point.beta);
            let rates = stability_rates(point.wrot, point.alpha, dir);
            let design_names = file.design_names();
            let planes = image_planes(&file.header);
            let tot = |id: &str| total_forces_mrf(id, &head, planes, &values, &controls, &designs);
            let (dc, dg) = variable_derivatives(t, point.alpha, dir);
            let st = tot("DERMATS")
                + &stability_derivatives_mrf(
                    &force_derivatives(t, &fs, &rates, refs),
                    &moment_derivatives(t, &fs, &rates, point.alpha, dir, refs),
                    &columns(&control_names, &dc, &solution.far_field.d),
                    &columns(&design_names, &dg, &solution.far_field.g),
                    &stability_summary(t, &fs, &rates, point.alpha, xyz_ref[0], refs),
                );
            let m = body_moment_derivatives(t, &fs, &rates, dir, xyz_ref[0], refs);
            let sm = tot("DERMATM")
                + &body_moment_derivatives_mrf(
                    &m.forces,
                    &m.moments,
                    &columns(&control_names, &m.controls, &solution.far_field.d),
                    &columns(&design_names, &m.designs, &solution.far_field.g),
                    &m.summary,
                );
            let sb = tot("DERMATB")
                + &body_axis_derivatives_mrf(
                    &body_axis_derivatives(t, dir, refs),
                    &control_names,
                    &design_names,
                );
            let fn_ = surface_forces_mrf(
                refs,
                xyz_ref,
                axes,
                &surface_force_rows(mesh, &solution, dir),
            );
            let fs_ = strip_forces_mrf(
                refs,
                xyz_ref,
                axes,
                &strip_force_blocks(mesh, &solution, xyz_ref, dir),
            );
            std::fs::create_dir_all(folder).map_err(|e| {
                Stop::Error(format!("can't make the folder {}: {e}", folder.display()))
            })?;
            let texts = [tot("TOT"), st, sb, sm, fn_, fs_];
            for (path, text) in mrf_files(folder, case).iter().zip(texts) {
                volar_cli::output::write_file(path, self.avl_bytes(&text), true)
                    .map_err(|e| Stop::Error(format!("can't write {}: {e}", path.display())))?;
            }
        }
        if !l.listing.is_empty() {
            let state_case = self.state_case(case);
            let state = SolvedState {
                case: &state_case,
                mesh,
                point: &point,
                solution: &solution,
                run_case: case - 1,
                axes,
            };
            self.push_mrf(&state, &l.listing)?;
            // T3963: what the listing's curves leave out.
            if l.shear && !l.quiet {
                for note in volar_cli::shear_json::joint_notes(self.file, mesh, &solution) {
                    volar_cli::tell_line!(
                        "{}: note: run case {case} of {}: {note}",
                        self.command(),
                        self.name
                    );
                }
            }
            if let Some(at) = l.torsion {
                return Ok(state.shear_torsion_text(at));
            }
            let mut out: String = l
                .listing
                .iter()
                .map(|w| state.text_with_designs(*w, &self.deldes))
                .collect();
            if l.critical_mach {
                out += &self.critical_text(case, &point, &solution)?;
            }
            if l.decamber {
                out += &self.decambered_text(case, &point)?;
            }
            if l.convergence {
                out += &self.convergence_text(case, &point, &solution)?;
            }
            if l.trim_convergence {
                out += &self.trim_convergence(case, &point, &solution)?.text(case);
            }
            if l.whole_angles {
                out += &self.whole_angles_text(case, &point, &solution)?;
            }
            if l.whole_angle_trim {
                out += &self.whole_angle_trim_text(case, &point, &solution)?;
            }
            return Ok(out);
        }
        if l.surfaces {
            let rows = surface_force_rows(mesh, &solution, dir);
            out += &surface_forces_text(refs, xyz_ref, axes, &rows);
        }
        if l.strips {
            let blocks = strip_force_blocks(mesh, &solution, xyz_ref, dir);
            out += &strip_forces_text(refs, xyz_ref, axes, &blocks);
        }
        if l.elements.is_some_and(|e| e.dcp) {
            out += &element_forces_text(axes, &element_blocks(mesh, &solution, xyz_ref, dir));
        }
        if let (Some(kind), Some(_)) = (l.derivs, &l.mrf_file) {
            // `volar derivs --mrf FILE` (T901): the printed listing's MRF.
            let state_case = self.state_case(case);
            let state = SolvedState {
                case: &state_case,
                mesh,
                point: &point,
                solution: &solution,
                run_case: case - 1,
                axes,
            };
            let which = match kind {
                Derivs::Stability => Listing::St,
                Derivs::Body => Listing::Sb,
                Derivs::Mixed => Listing::Sm,
            };
            self.push_mrf(&state, &[which])?;
        }
        match l.derivs {
            Some(Derivs::Body) => {
                out += &body_axis_derivatives_text(
                    &body_axis_derivatives(&solution.totals, dir, refs),
                    &control_names,
                    &file.design_names(),
                );
            }
            Some(kind) => {
                let d = stability_parts(&self.file.header, kind, &point, &solution.totals);
                let design_names = file.design_names();
                let text = if kind == Derivs::Mixed {
                    body_moment_derivatives_text
                } else {
                    stability_derivatives_text
                };
                out += &text(
                    &d.forces,
                    &d.moments,
                    &columns(&control_names, &d.controls, &solution.far_field.d),
                    &columns(&design_names, &d.designs, &solution.far_field.g),
                    &d.summary,
                );
                if l.by_surface {
                    let parts = by_surface::parts(file, mesh, kind, &point, &solution);
                    out += &by_surface::text(case, file, kind, &parts, &d);
                }
                if let Some(found) = self.per_g(case, &point, &solution) {
                    out += &per_g::text(case, file, &found, self.listings.per_g_speed);
                }
                if l.wake_cores {
                    let xref = point.xyz_ref[0];
                    let listed = wake_cores::Neutral::of(&d.summary, xref, refs.cref);
                    out += &self.wake_cores_text(case, listed)?;
                }
                if l.trefftz_slopes {
                    let own = self.own_slopes(case, &point)?;
                    out += &trefftz_slopes::text(case, file, &own, &solution.far_field);
                }
                if l.alpha_dot {
                    out += &self.alpha_dot_block(case, &point, dir)?;
                }
            }
            None => {}
        }
        if l.bodies {
            let rows: Vec<_> = mesh
                .bodies
                .iter()
                .zip(&solution.bodies)
                .map(|(b, f)| body_force_row(b, f, dir))
                .collect();
            let head = BodyForceHeader {
                refs,
                xyz_ref,
                axes,
                run_title: &run_title,
            };
            out += &body_forces_text(&head, &values, &rows);
        }
        if l.elements.is_some_and(|e| e.normalwash) {
            out += &self.downwash_text(case, &point, &solution)?;
        }
        if l.critical_mach {
            out += &self.critical_text(case, &point, &solution)?;
        }
        if l.decamber {
            out += &self.decambered_text(case, &point)?;
        }
        if l.convergence {
            out += &self.convergence_text(case, &point, &solution)?;
        }
        if l.trim_convergence {
            out += &self.trim_convergence(case, &point, &solution)?.text(case);
        }
        if l.whole_angles {
            out += &self.whole_angles_text(case, &point, &solution)?;
        }
        if l.whole_angle_trim {
            out += &self.whole_angle_trim_text(case, &point, &solution)?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::{CRITICAL_BAND, clamp_note, critical_bands, turned_clamp_note};

    /// T1045: a strip is past when the Mach number is above its critical
    /// Mach, in the band when it is above `mcr - 0.05` and at most `mcr`,
    /// and in neither below; the edges exactly.
    #[test]
    fn critical_bands_split_at_their_edges() {
        let m = 0.6;
        let critical = [
            0.5,
            m,
            m + CRITICAL_BAND * 0.5,
            m + CRITICAL_BAND,
            0.9,
            f64::from_bits(m.to_bits() - 1),
        ];
        let (past, near) = critical_bands(&critical, m);
        assert_eq!(past, [1, 6]);
        // mcr - 0.05 < m holds for 0.6 and 0.625; for 0.65, 0.65 - 0.05
        // rounds to the value it is compared with.
        let edge = (m + CRITICAL_BAND) - CRITICAL_BAND;
        let mut want = vec![2, 3];
        if m > edge {
            want.push(4);
        }
        assert_eq!(near, want);
        assert_eq!(critical_bands(&[], m), (vec![], vec![]));
    }
    use volar_aero::polar::Clamped;

    #[test]
    fn clamp_notes_name_runs_of_strips_by_kind() {
        let c = |cl, reynolds, mach| Clamped { cl, reynolds, mach };
        let clamps = vec![
            (0, c(true, false, false)),
            (1, c(true, true, false)),
            (2, c(true, false, false)),
            (4, c(false, true, false)),
            (6, c(false, true, true)),
            (7, c(false, true, false)),
        ];
        assert_eq!(
            clamp_note(&clamps),
            "section polars read past their tables' edges (lift coefficient on strips 1-3; \
             Reynolds number on strips 2, 5, 7-8; Mach number on strip 7)"
        );
        assert_eq!(
            clamp_note(&vec![(9, c(false, false, true))]),
            "section polars read past their tables' edges (Mach number on strip 10)"
        );
    }

    /// T3625: only what the turned solve's lookups left and the plain one's
    /// did not, by strip and by kind.
    #[test]
    fn turned_clamp_notes_name_the_new_ones() {
        let c = |cl, reynolds, mach| Clamped { cl, reynolds, mach };
        let plain = vec![(0, c(true, true, false)), (4, c(false, true, false))];
        let note = |turned: &[(usize, Clamped)]| turned_clamp_note(&plain, &turned.to_vec());
        assert_eq!(note(&plain), None);
        assert_eq!(note(&[]), None);
        assert_eq!(note(&[(4, c(false, true, false))]), None);
        let turned = [
            (0, c(true, true, true)),
            (3, c(true, false, false)),
            (4, c(true, true, false)),
            (9, c(false, true, false)),
        ];
        assert_eq!(
            note(&turned).unwrap(),
            "section polars read past their tables' edges (lift coefficient on strips 4-5; \
             Reynolds number on strip 10; Mach number on strip 1) only with the controls \
             turned by their whole angles"
        );
    }
}
