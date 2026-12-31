//! `volar replay FILE.avl KEYS` (task T1058): an AVL keystroke file fed
//! through VOLAR's replays of AVL's OPER and MODE menus
//! (`volar_aero::oper::oper_session` and `volar_dyn::modemenu::mode_session`
//! with OPER's solver), and the terminal text they print.
//!
//! The keystroke file holds what one types into AVL after starting it as
//! `avl FILE`: at the top level `oper` and `mode` enter those menus, a
//! blank line is skipped and `quit` ends the replay. AVL's banner, what it
//! prints as it loads the files, and its first menu come only with
//! `--start-up` (T1056). OPER and MODE share the
//! run cases, the current case and the flow solution as in AVL.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::replay_load;
use crate::startup::{a_character_per_byte, names_as_bytes, titles_as_bytes, units_as_bytes};
use volar_aero::oper::{OperContext, OperStop, RunFiles, oper_session};
use volar_aero::operx::OperSolver;
use volar_aero::options::OperOptions;
use volar_aero::plotmenu::{PlotOptions, plot_menu};
use volar_aero::refmenu::References;
use volar_dyn::modemenu::{
    EigFolder, EigSave, ModeContext, ModeSession, ModeStop, mode_session_with_files,
};
use volar_geom::mesh::Mesh;
use volar_io::case::RunFile;
use volar_io::run::mass::MassValues;
use volar_io::run::read::RunTables;
use volar_io::run::tables::UnitNames;
use volar_io::text::typed_file_name;
use volar_io::userio::askc_split;

/// AVL's default run case (`RUNINI`) when the `.run` file gives none:
/// `volar_aero::startup_tables`, whose case takes the mass file's mass,
/// inertia, gravity and density (T1532: this replay used to leave them
/// at their defaults), also for a `.run` file that read no case.
fn default_tables(case: &volar_io::case::Case, n_controls: usize) -> RunTables {
    let mut missing = case.clone();
    missing.run = RunFile::Missing;
    volar_aero::startup_tables(&missing, n_controls)
}

/// `MSET`'s index from its argument (`GETINT`'s first number, when
/// `GETFLT` reads at least one), or `None` when AVL would ask for it or
/// the argument is not a whole number.
fn mset_index(arg: &str) -> Option<i64> {
    let mut f = [0.0; 20];
    let nf = volar_io::userio::getflt(arg, &mut f, 20).ok()?;
    if nf == 0 {
        return None;
    }
    let mut a = [0; 20];
    let ni = volar_io::userio::getint(arg, &mut a, 20).ok()?;
    (ni >= 1).then_some(i64::from(a[0]))
}

/// Whether `MSET` asks for its index: `GETFLT` reads no number from the
/// argument (blank, or text, which sets its count to 0).
fn mset_asks(arg: &str) -> bool {
    let mut f = [0.0; 20];
    !matches!(volar_io::userio::getflt(arg, &mut f, 20), Ok(n) if n >= 1)
}

/// AVL's top-level menu (avl.f FORMAT 2000), as `?` prints it.
const TOP_MENU: &str = "\n ==========================================================\n   Quit    Exit program\n\n  .OPER    Compute operating-point run cases\n  .MODE    Eigenvalue analysis of run cases\n  .TIME    Time-domain calculations\n\n   LOAD f  Read configuration input file\n   MASS f  Read mass distribution file\n   MSHO    Show mass distribution\n   CASE f  Read run case file\n\n   CINI    Clear and initialize run cases\n   MSET i  Apply mass file data to stored run case(s)\n\n  .PLOP    Plotting options\n   NAME s  Specify new configuration name\n";

/// The message when the keystrokes end inside a menu.
const ENDED: &str = "the keystrokes end inside the menu (a blank line leaves it)";

/// Why a replay stopped before `quit`: the message after `volar replay: `
/// and the exit code (2 for a command VOLAR does not replay, 1 otherwise).
fn stop_message(keys: &str, menu: &str, unsupported: Option<&str>, other: String) -> (String, u8) {
    match unsupported {
        Some(c) => (
            format!(
                "{keys}: {menu} command {:?} is not replayed by VOLAR",
                c.trim_end()
            ),
            2,
        ),
        None => (format!("{keys}: {menu} stopped: {other}"), 1),
    }
}

/// Why a file of a menu's command stops the replay (T3593), as it ends AVL:
/// the file and the error.
fn not_whole(why: &str) -> String {
    format!("can't write {why} (AVL ends there with an error too)")
}

/// T3211: why the keystroke file or log `name` is refused.
fn utf16_message(name: &str) -> String {
    format!("{name} is {}", volar_io::text::UTF16_TEXT)
}

/// Why a top-level command stops the replay where VOLAR does not do as AVL,
/// with exit code 2.
fn unlike(keys: &str, command: &str, why: &str) -> (String, u8) {
    (
        format!("{keys}: the top-level command {command:?} is not replayed by VOLAR here: {why}"),
        2,
    )
}

/// Runs `volar replay`: the OPER and MODE text on stdout, as AVL's bytes;
/// why it stopped on stderr. Exit code 0 at `quit` (or the end of the
/// file at the top level), 2 at a command of AVL's VOLAR does not replay
/// (named),
/// 1 when the files can't be read or a menu stops otherwise (the input
/// ends inside a menu, a failed trim VOLAR does not go past, ...).
///
/// KEYS `-` (task T945) reads the keystrokes from standard input (empty
/// is fine: the replay ends at once); FILE.avl can't be `-` (exit 2),
/// since the run cases and masses come from the files beside it.
///
/// Files the menus write (`S`, `W`) and read (`F`, MODE's `D`) are named
/// from the current directory, as in AVL.
///
/// With `dir` (task T956) those files are named from `dir` instead, made
/// first if missing.
///
/// With `polars` (T3771) OPER and MODE solve with that side file's section
/// polars from the start, as with the `O` menu's `PO` on.
///
/// With `check` (task T959), once the replay reaches `quit` (or the end of
/// the keystrokes) its text is compared with AVL's terminal log there
/// (`volar_cli::logcheck::check_log`); a difference gives exit code 1.
/// `rules` (T1529, T1530) let lines differ in round-off numbers and in
/// MODE's eigenvector numbers (`volar_cli::logcheck::Rules`).
///
/// With `start_up` (T1056) AVL's text from its banner to its first prompt
/// comes first (`crate::startup::text`), and `check` compares the log from
/// its first line. A FILE.avl given without its `.avl` is tried with it, as
/// AVL does. With `progress` (T2815) stderr counts the keystroke lines as
/// the menus read them.
pub fn run(
    path: &Path,
    keys_path: &Path,
    (dir, polars): (Option<&Path>, Option<PathBuf>),
    check: Option<&Path>,
    rules: volar_cli::logcheck::Rules,
    (json, start_up, progress): (bool, bool, bool),
) -> ExitCode {
    let fail = |msg: String| {
        volar_cli::tell_line!("volar replay: {msg}");
        ExitCode::FAILURE
    };
    if crate::input::is_stdin(path) {
        volar_cli::tell_line!(
            "volar replay: FILE.avl can't be standard input (-): the replay reads the .run \
             and .mass files beside it; give the keystrokes as - instead"
        );
        return ExitCode::from(2);
    }
    let stdin = crate::input::is_stdin(keys_path);
    let keys_name = if stdin {
        "standard input".to_string()
    } else {
        keys_path.display().to_string()
    };
    let read = if stdin {
        let mut b = Vec::new();
        std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut b).map(|_| b)
    } else {
        std::fs::read(keys_path)
    };
    // The answers are read as AVL's files are: UTF-8, or a byte per character.
    let keys_marked;
    let (keys, keys_latin1) = match read {
        Ok(b) if volar_io::text::is_utf16(&b) => return fail(utf16_message(&keys_name)),
        Ok(b) => {
            keys_marked = b.starts_with(volar_io::text::UTF8_MARK);
            let d = volar_io::text::decode(&b);
            (d.text.replace("\r\n", "\n"), d.latin1)
        }
        Err(e) => return fail(format!("can't read {keys_name}: {e}")),
    };
    // T1056: like AVL, a name that can't be opened is tried with `.avl`.
    let with_ext = {
        let mut p = path.as_os_str().to_owned();
        p.push(".avl");
        PathBuf::from(p)
    };
    let typed = (!path.exists() && with_ext.is_file()).then_some(path);
    let path = if typed.is_some() { &with_ext } else { path };
    let name = path.display().to_string();
    let mut case = match volar_io::case::load(path) {
        Ok(c) => c,
        Err(e) => return fail(format!("{name}: {e}")),
    };
    let avl_dir = path.parent().unwrap_or(Path::new(""));
    let mut latin1 = std::fs::read(path)
        .map(|b| volar_io::text::decode(&b).latin1)
        .unwrap_or(false);
    // T1550: a unit name AVL cuts inside a character keeps its bytes.
    if case.mass.is_some()
        && let Ok(bytes) = std::fs::read(volar_io::case::companion_path(path, "mass"))
    {
        case.mass = Some(crate::startup::mass_file(&bytes, latin1));
    }
    // T3209: so does a title or name of the model.
    let cut_names = std::fs::read(path)
        .is_ok_and(|b| volar_io::avl::keep_cut_names(&mut case.avl, &b, avl_dir));
    let mut mesh = match Mesh::from_avl(&case.avl, avl_dir, latin1 || cut_names) {
        Ok(m) => m,
        Err(e) => return fail(format!("can't build the vortex lattice of {name}: {e}")),
    };
    let mut tables = match &case.run {
        RunFile::Read { tables, .. } if tables.nrun > 0 => tables.clone(),
        _ => default_tables(&case, mesh.n_controls),
    };
    // With a mass file or answers of bytes that are not UTF-8 every text is
    // printed a byte per character from here on.
    if !latin1 && (keys_latin1 || cut_names || case.mass.as_ref().is_some_and(|m| m.latin1)) {
        if !cut_names {
            names_as_bytes(&mut case.avl, &mut mesh);
        }
        case.mass.iter_mut().for_each(units_as_bytes);
        titles_as_bytes(&mut tables);
        latin1 = true;
    }
    // T3209: the titles of a run case file of UTF-8 text, too, with the first
    // bytes of a character AVL cuts.
    if latin1
        && let RunFile::Read {
            tables: read,
            report,
        } = &case.run
        && read.nrun > 0
        && !report.latin1
        && let Ok(bytes) = std::fs::read(&case.run_path)
    {
        let controls = case.avl.control_name_bytes();
        let names = volar_io::run::names::RunNames::new(&controls);
        tables = volar_io::run::read::RunTables::zeroed(controls.len());
        volar_io::run::read::read_run_in(&bytes, true, &names, &mut tables);
    }
    // T3192: AVL keeps the bytes of UTF-8 answers beside such texts; T3203:
    // from the line on where a file read midway brings the first of them.
    let keys_as_bytes = if keys_latin1 {
        keys.clone()
    } else {
        a_character_per_byte(&keys)
    };
    let of_bytes = std::cell::Cell::new(latin1);
    let mut units = case
        .mass
        .as_ref()
        .map_or_else(UnitNames::default, UnitNames::from_mass);
    let mut mass = MassValues::from_file(case.mass.as_ref());
    let mut options = OperOptions::new(&case.avl);
    // T3771: `PO` is on from the start, with this file.
    if let Some(side) = &polars {
        if let Err(e) = volar_aero::polar::side_file_polars(&case, side) {
            return fail(e.to_string());
        }
        options.polars = true;
    }
    let mut references = References::new(&case.avl);
    // T3200: a file's name as the session's other texts are.
    let as_typed = |name: &std::ffi::OsStr| -> String {
        let name = name.to_string_lossy();
        if latin1 {
            a_character_per_byte(&name)
        } else {
            name.into_owned()
        }
    };
    let mut fildef = path.file_stem().map_or_else(String::new, as_typed);
    let files_dir = dir.map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    if let Some(d) = dir
        && let Err(e) = std::fs::create_dir_all(d)
    {
        return fail(format!("can't make {}: {e}", d.display()));
    }
    let mut files = RunFiles {
        misread: Vec::new(),
        dir: files_dir.clone(),
        default_name: format!("{fildef}.run"),
    };
    if let RunFile::Read { report, .. } = &case.run {
        let run = volar_io::case::companion_path(path, "run");
        files.keep_misread(run, false, volar_aero::oper::misread_lines(report));
    }
    let mut avl = case.avl.clone();
    // T1544: MSHO's text, from the configuration as loaded.
    let mut msho = match case.mass.as_ref() {
        Some(m) => crate::mass::msho_bytes(m, case.avl.header.xyz_ref, &mesh),
        // T1545: AVL's internal mass defaults.
        None => crate::mass::msho_default_bytes(case.avl.header.xyz_ref),
    };
    // T1542: CINI's RUNINI case, as at start-up without a .run file.
    let mut runini = default_tables(&case, mesh.n_controls);
    // T1547: MASS's file name (FMSDEF), as start-up named it.
    let mut fmsdef = format!("{fildef}.mass");
    // T2786: LOAD's file name (FILDEF), as start-up named it, and what the
    // run cases keep of controls the configuration no longer has.
    let mut loaded = replay_load::Loads::new(
        path.file_name().map_or_else(String::new, as_typed),
        matches!(&case.run, RunFile::Read { tables, .. } if tables.nrun > 0),
    );
    let mut solver = OperSolver::new(case, mesh);
    solver.polars = options.polars;
    solver.side_file = polars;
    let mut session = ModeSession::default();
    let mut plots = PlotOptions::default();
    let (mut irun, mut irune) = (1, 0);
    let count = keys.lines().count();
    let mut told = volar_cli::progress::Lines::default();
    // The number of the line read last, and T3135: of the first one the main
    // menu did not know with what it holds, and how many there were.
    let at = std::cell::Cell::new(0);
    let mut unknown: Option<(usize, String, usize)> = None;
    let both = keys.lines().zip(keys_as_bytes.lines()).enumerate();
    let mut lines = both.map(|(k, (as_text, as_bytes))| {
        at.set(k + 1);
        if progress && let Some(n) = told.next_of(k + 1, count, "commands") {
            volar_cli::tell_line!("volar replay: {n}");
        }
        if of_bytes.get() { as_bytes } else { as_text }
    });
    let mut stdout = volar_cli::output::out();
    let mut stop: Option<(String, u8)> = None;
    // The text of each top-level command before `quit` (empty for a blank
    // line), for `--check`.
    let mut segments: Vec<Vec<u8>> = Vec::new();
    let start_up = if start_up {
        let mass = solver.case.mass.as_ref();
        match crate::startup::text(path, typed, mass, &msho, TOP_MENU) {
            Ok(text) => Some(text),
            Err(why) => {
                drop(stdout);
                volar_cli::tell_line!(
                    "volar replay: {name}: AVL's start-up text is not printed by VOLAR here: {why}"
                );
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    if let (Some(text), false) = (&start_up, json) {
        let _ = stdout.write_all(text);
    }
    while let Some(line) = lines.next() {
        let (com, arg) = askc_split(line);
        match com.as_str() {
            "    " => segments.push(Vec::new()),
            // T1540: `MSET i` (avl.f): MASPUT on run case i, or on all of
            // them for 0; an index out of range does nothing. Prints
            // nothing. A number that is not whole stops the replay.
            // T1543: `NAME s` (avl.f): TITLE (CHARACTER*80) from the
            // argument, or asked with ASKS when there is none; the listings
            // and MODE's W files show it.
            "NAME" => {
                let (text, title): (&[u8], String) = if arg.trim_matches(' ').is_empty() {
                    let Some(answer) = lines.next() else {
                        let text = b"\nEnter new name   s>  ";
                        if !json {
                            let _ = stdout.write_all(text);
                        }
                        segments.push(text.to_vec());
                        stop = Some(stop_message(&keys_name, "NAME", None, ENDED.to_string()));
                        break;
                    };
                    (
                        b"\nEnter new name   s>  ",
                        answer.chars().take(80).collect(),
                    )
                } else {
                    (b"", arg.chars().take(80).collect())
                };
                let title = title.trim_end_matches(' ').to_string();
                avl.header.title.clone_from(&title);
                solver.case.avl.header.title = title;
                if !json {
                    let _ = stdout.write_all(text);
                }
                segments.push(text.to_vec());
            }
            // T1544: `MSHO` (avl.f): MASSHO, a dashed line, APPSHO (T1545:
            // AVL's defaults without a mass file).
            "MSHO" => {
                if !json {
                    let _ = stdout.write_all(&msho);
                }
                segments.push(msho.clone());
            }
            // T1546: `CASE f` (avl.f): RUNGET of the file (named, or
            // asked) with its messages and titles, then VARINI.
            "CASE" => {
                let (text, end) = {
                    let mut cx = OperContext {
                        file: &avl,
                        tables: &mut tables,
                        irun: &mut irun,
                        irune: &mut irune,
                        units: &units,
                        latin1,
                        files: Some(&mut files),
                        mass: Some(&mass),
                        options: Some(&mut options),
                        references: Some(&mut references),
                        solver: None,
                    };
                    volar_aero::oper::case_command(&mut cx, &arg, &mut lines)
                };
                if !json {
                    let _ = stdout.write_all(&text);
                }
                segments.push(text);
                if let Err(e) = end {
                    let why = match &e {
                        OperStop::InputEnded => ENDED.to_string(),
                        e => format!("{e:?}"),
                    };
                    stop = Some(stop_message(&keys_name, "CASE", None, why));
                    break;
                }
                // VARINI: ALFA, BETA, WROT, DELCON, DELDES zeroed; LSOL false.
                solver.session.clear_state();
                solver.deldes.fill(0.0);
                solver.last = None;
            }
            // T1547: `MASS f` (avl.f): MASGET of the file (named, or asked
            // with the last name), then "Mass distribution read ...",
            // MASSHO, APPGET, APPSHO and the MSET hint; later MSHO, MSET,
            // CINI and the menus' units use it. A file AVL warns about
            // stops the replay (its line messages are not replayed).
            "MASS" => {
                let mut text: Vec<u8> = Vec::new();
                if arg.trim_matches(' ').is_empty() {
                    let shown = fmsdef.trim_matches(' ').to_string();
                    text.extend_from_slice(b" Enter mass filename: ");
                    text.extend(crate::check::file_text(
                        if shown.is_empty() { " " } else { &shown },
                        latin1,
                    ));
                    text.push(b'\n');
                    let Some(answer) = lines.next() else {
                        if !json {
                            let _ = stdout.write_all(&text);
                        }
                        segments.push(text);
                        stop = Some(stop_message(&keys_name, "MASS", None, ENDED.to_string()));
                        break;
                    };
                    let answer: String = answer.chars().take(256).collect();
                    if answer.trim_matches(' ').is_empty() {
                        if shown.is_empty() {
                            if !json {
                                let _ = stdout.write_all(&text);
                            }
                            segments.push(text);
                            continue;
                        }
                    } else {
                        fmsdef = answer;
                    }
                } else {
                    fmsdef = arg.clone();
                }
                let name = fmsdef.trim_matches(' ').to_string();
                fmsdef.clone_from(&name);
                match std::fs::read(files_dir.join(&*typed_file_name(&name, latin1))) {
                    Err(_) => {
                        text.extend(crate::check::file_text(
                            &format!("\n Mass file  {name}  open error\n"),
                            latin1,
                        ));
                    }
                    Ok(bytes) => {
                        let file = crate::startup::mass_file(&bytes, latin1);
                        if file.latin1 && !latin1 {
                            // T3203: what was typed and read until now keeps its bytes.
                            names_as_bytes(&mut avl, &mut Mesh::default());
                            names_as_bytes(&mut solver.case.avl, &mut solver.mesh);
                            titles_as_bytes(&mut tables);
                            for name in [&mut fildef, &mut fmsdef, &mut files.default_name] {
                                *name = a_character_per_byte(name);
                            }
                            loaded.as_bytes();
                            latin1 = true;
                            of_bytes.set(true);
                        }
                        // T1548, T1549: the rows MASGET skips.
                        text.extend(crate::startup::bad_mass_rows(&bytes, &file));
                        msho = crate::mass::msho_bytes(&file, avl.header.xyz_ref, &solver.mesh);
                        text.extend_from_slice(b"\n Mass distribution read ...\n");
                        text.extend_from_slice(&msho);
                        text.extend_from_slice(
                            b"\n Use MSET to apply these mass,inertias to run cases\n",
                        );
                        mass = MassValues::from_file(Some(&file));
                        units = UnitNames::from_mass(&file);
                        solver.case.mass = Some(file);
                        solver.apparent = None;
                        runini = default_tables(&solver.case, solver.mesh.n_controls);
                    }
                }
                if !json {
                    let _ = stdout.write_all(&text);
                }
                segments.push(text);
            }
            // T2786: `LOAD f` (avl.f): INPUT of the file (named, or asked with
            // the last name) with its text; the run cases, the mass file and
            // the menus' options stay, the state and the solution go.
            "LOAD" => {
                let mut text = Vec::new();
                let read = loaded.read(
                    (&arg, latin1),
                    || lines.next(),
                    (&files_dir, tables.nrun),
                    &mut text,
                );
                if !json {
                    let _ = stdout.write_all(&text);
                }
                segments.push(text);
                match read {
                    Ok(None) => {}
                    Ok(Some(mut new)) => {
                        loaded.follow_controls(
                            &mut tables,
                            solver.mesh.n_controls,
                            new.mesh.n_controls,
                        );
                        // T3203: the bytes each text was read or typed with.
                        if latin1 && !new.latin1 {
                            names_as_bytes(&mut new.avl, &mut new.mesh);
                        }
                        if new.latin1 && !latin1 {
                            if let Some(m) = &mut solver.case.mass {
                                units_as_bytes(m);
                                units = UnitNames::from_mass(m);
                            }
                            titles_as_bytes(&mut tables);
                            for name in [&mut fmsdef, &mut files.default_name] {
                                *name = a_character_per_byte(name);
                            }
                            loaded.as_bytes();
                            latin1 = true;
                            of_bytes.set(true);
                        }
                        fildef = loaded.stem();
                        options.load(&new.avl);
                        references = References {
                            locals: references.locals,
                            ..References::new(&new.avl)
                        };
                        avl = new.avl.clone();
                        solver.load(new.avl, new.path, new.mesh, &options);
                        runini = default_tables(&solver.case, solver.mesh.n_controls);
                        if tables.nrun == 0 {
                            tables = runini.clone();
                            loaded.run_cases_set_up();
                            irun = 1;
                            irune = 0;
                        }
                        msho = match (&solver.case.mass, &solver.apparent) {
                            (Some(m), Some(a)) => {
                                crate::mass::msho_bytes_with(m, avl.header.xyz_ref, a)
                            }
                            _ => crate::mass::msho_default_bytes(avl.header.xyz_ref),
                        };
                    }
                    Err(replay_load::Stop::Ended) => {
                        stop = Some(stop_message(&keys_name, "LOAD", None, ENDED.to_string()));
                        break;
                    }
                    Err(replay_load::Stop::Unlike(why)) => {
                        stop = Some(unlike(&keys_name, "LOAD", &why));
                        break;
                    }
                }
            }
            // T1542: `CINI` (avl.f): RUNINI, which says so and sets up one
            // default run case (the mass file's values), IRUN 1, IRUNE 0.
            "CINI" => {
                tables = runini.clone();
                loaded.run_cases_set_up();
                irun = 1;
                irune = 0;
                let text = replay_load::RUNINI;
                if !json {
                    let _ = stdout.write_all(text);
                }
                segments.push(text.to_vec());
            }
            // T1542: `?` prints the top-level menu (FORMAT 2000).
            "?   " => {
                if !json {
                    let _ = stdout.write_all(TOP_MENU.as_bytes());
                }
                segments.push(TOP_MENU.as_bytes().to_vec());
            }
            "MSET" if mset_index(&arg).is_some() || mset_asks(&arg) => {
                // T1541: without a number, label 60 asks with READI until
                // an answer reads (a blank one keeps 0).
                let mut text = Vec::new();
                let i = match mset_index(&arg) {
                    Some(i) => Some(i),
                    None => {
                        let mut ir1 = [0_i32];
                        loop {
                            text.extend_from_slice(
                                b"\n Enter index of target run case (0=all, -1=abort):  0\n",
                            );
                            let Some(answer) = lines.next() else {
                                break None;
                            };
                            if !volar_io::userio::readi(answer, &mut ir1) {
                                break Some(i64::from(ir1[0]));
                            }
                        }
                    }
                };
                if !json {
                    let _ = stdout.write_all(&text);
                }
                segments.push(text);
                let Some(i) = i else {
                    stop = Some(stop_message(&keys_name, "MSET", None, ENDED.to_string()));
                    break;
                };
                if let Some(cases) = volar_io::run::mass::mset_cases(i, tables.nrun) {
                    volar_io::run::mass::put_mass(&mut tables, cases, &mass);
                    // LSOL and LSEN false.
                    solver.last = None;
                }
            }
            // T3128: AVL's plot options, which VOLAR's plots don't use.
            "PLOP" => {
                let mut text = String::new();
                let end = plot_menu(&mut plots, &mut lines.by_ref(), &mut text);
                if !json {
                    let _ = stdout.write_all(text.as_bytes());
                }
                segments.push(text.into_bytes());
                if end.is_err() {
                    stop = Some(stop_message(&keys_name, "PLOP", None, ENDED.to_string()));
                    break;
                }
            }
            // T1056: `TIME` (avl.f) is not in AVL 3.52.
            "TIME" => {
                let text = b" ** TIME domain operation not available\n";
                if !json {
                    let _ = stdout.write_all(text);
                }
                segments.push(text.to_vec());
            }
            "QUIT" | "Q   " => break,
            "OPER" | "MODE"
                if let Some(why) = loaded.unusable_case(&tables, solver.mesh.n_controls) =>
            {
                stop = Some((
                    format!(
                        "{keys_name}: the top-level command {:?} is not replayed by VOLAR here: {why}",
                        com.trim_end()
                    ),
                    2,
                ));
                break;
            }
            "OPER" => {
                let (text, end) = {
                    let mut cx = OperContext {
                        file: &avl,
                        tables: &mut tables,
                        irun: &mut irun,
                        irune: &mut irune,
                        units: &units,
                        latin1,
                        files: Some(&mut files),
                        mass: Some(&mass),
                        options: Some(&mut options),
                        references: Some(&mut references),
                        solver: Some(&mut solver),
                    };
                    oper_session(&mut cx, lines.by_ref())
                };
                // T1537: with --json the verdict replaces the menus' text.
                if !json {
                    let _ = stdout.write_all(&text);
                }
                segments.push(text);
                if let Err(e) = end {
                    let unsupported = match &e {
                        OperStop::Unsupported(c) => Some(c.as_str()),
                        _ => None,
                    };
                    let why = match &e {
                        OperStop::InputEnded => ENDED.to_string(),
                        OperStop::WriteFailed(why) => not_whole(why),
                        e => format!("{e:?}"),
                    };
                    stop = Some(stop_message(&keys_name, "OPER", unsupported, why));
                    break;
                }
            }
            "MODE" => {
                let (text, end) = {
                    let mut cx = ModeContext {
                        tables: &mut tables,
                        irun: &mut irun,
                        units: &units,
                        fildef: &fildef,
                        solver: Some(&mut solver),
                    };
                    // T1525: MODE's W writes into the files' folder, asking
                    // before it overwrites as AVL's LOWRIT does.
                    let mut eig_files = EigFolder(files_dir.clone());
                    let save = EigSave {
                        title: &avl.header.title,
                        files: &mut eig_files,
                    };
                    volar_io::text::with_latin1_widths(latin1, || {
                        mode_session_with_files(
                            &mut session,
                            &mut cx,
                            lines.by_ref(),
                            |p| volar_io::text::read_text(&files_dir.join(p)),
                            Some(save),
                        )
                    })
                };
                let text = crate::check::file_text(&text, latin1);
                if !json {
                    let _ = stdout.write_all(&text);
                }
                segments.push(text);
                if let Err(e) = end {
                    let unsupported = match &e {
                        ModeStop::Unsupported(c) => Some(c.as_str()),
                        _ => None,
                    };
                    let why = match &e {
                        ModeStop::InputEnded => ENDED.to_string(),
                        ModeStop::WriteFailed(why) => not_whole(why),
                        e => format!("{e:?}"),
                    };
                    stop = Some(stop_message(&keys_name, "MODE", unsupported, why));
                    break;
                }
            }
            // T2788: AVL's answer (FORMAT 1050) to a command it does not
            // have, T3211: its first four bytes, wherever they cut a letter
            // beyond ASCII. `MSET` gets here with an index that is not a
            // whole number.
            other if other != "MSET" => {
                let com = if other.is_ascii() || latin1 {
                    com
                } else {
                    askc_split(&a_character_per_byte(line)).0
                };
                let text = format!(" {com} command not recognized.  Type a \"?\" for list\n");
                let text = crate::check::file_text(&text, true);
                unknown
                    .get_or_insert_with(|| (at.get(), line.trim().to_string(), 0))
                    .2 += 1;
                if !json {
                    let _ = stdout.write_all(&text);
                }
                segments.push(text);
            }
            other => {
                stop = Some(stop_message(
                    &keys_name,
                    "the top-level",
                    Some(other),
                    String::new(),
                ));
                break;
            }
        }
    }
    let flushed = stdout.flush().is_ok();
    drop(stdout);
    if keys_marked {
        // T3211: AVL has no command that starts with the mark.
        volar_cli::tell_line!(
            "volar replay: note: {keys_name} starts with a UTF-8 byte order mark, which AVL reads \
             as part of the first command; save it without one"
        );
    }
    if let Some((k, line, n)) = unknown.filter(|(k, ..)| !(keys_marked && *k == 1)) {
        let all = if n == 1 {
            String::new()
        } else {
            format!(" (the first of {n} such lines)")
        };
        volar_cli::tell_line!(
            "volar replay: note: {keys_name}: line {k}: the main menu has no command {line:?}{all}; \
             a blank line too many leaves OPER or MODE early"
        );
    }
    // T3575, T3580: AVL writes and reads such a file without a word.
    for file in &files.misread {
        let lines = &file.lines;
        let (first, what) = &lines[0];
        let rest = volar_io::run::read::listed(lines[1..].iter().map(|(n, _)| n.to_string()));
        let rest = match lines.len() {
            1 => String::new(),
            2 => format!(" (and line {rest})"),
            _ => format!(" (and lines {rest})"),
        };
        volar_cli::tell_line!(
            "volar replay: note: {}{}: line {first}: {what}{rest}",
            file.path.display(),
            if file.saved {
                " does not read back as it was saved"
            } else {
                ""
            }
        );
    }
    if let (None, Some(log_path)) = (&stop, check) {
        let log_name = log_path.display().to_string();
        let log = match std::fs::read(log_path) {
            Ok(l) if volar_io::text::is_utf16(&l) => {
                return fail(format!("--check {log_name}: {}", utf16_message(&log_name)));
            }
            Ok(l) => l,
            Err(e) => return fail(format!("--check {log_name}: can't read {log_name}: {e}")),
        };
        // T3211: a mark is the program's that saved the log, not AVL's.
        let log = log.strip_prefix(volar_io::text::UTF8_MARK).unwrap_or(&log);
        let verdict =
            volar_cli::logcheck::check_log_from_start(log, start_up.as_deref(), &segments, rules);
        if json {
            let v = volar_cli::logcheck::verdict_json(segments.len(), rules, &verdict);
            let mut out = volar_cli::output::out();
            if writeln!(out, "{v}").and_then(|()| out.flush()).is_err() {
                return ExitCode::FAILURE;
            }
        }
        return match verdict {
            Ok(noise) => {
                // T1529, T1530: how many numbers differed.
                let what = match (rules.round_off, rules.skip_mode_shapes) {
                    (true, true) => " round-off or mode-shape",
                    (true, false) => " round-off",
                    _ => " mode-shape",
                };
                let apart = if rules.round_off || rules.skip_mode_shapes {
                    format!(
                        ", apart from {noise}{what} number{}",
                        if noise == 1 { "" } else { "s" }
                    )
                } else {
                    String::new()
                };
                volar_cli::tell_line!(
                    "volar replay: --check {log_name}: the text matches AVL's log ({} top-level \
                     command{}{apart})",
                    segments.len(),
                    if segments.len() == 1 { "" } else { "s" }
                );
                if flushed {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(msg) => fail(format!("--check {log_name}: {msg}")),
        };
    }
    match stop {
        Some((msg, code)) => {
            volar_cli::tell_line!("volar replay: {msg}");
            ExitCode::from(code)
        }
        None if flushed => ExitCode::SUCCESS,
        None => ExitCode::FAILURE,
    }
}
