//! `volar runcases <file.run>`: the run cases of a `.run` file as AVL reads
//! them at start-up, printed as AVL's `RUNSAV` writes them (task T626):
//! per case its number and title, each variable's constraint and value, and
//! the parameters with their units.
//!
//! The `.run` file names controls, so it is read with its configuration:
//! the `.avl` file given with `--avl`, else the `.run` file's name with
//! `.avl` (AVL's start-up pairs `<name>.avl` with `<name>.run`). The units
//! come from the configuration's `.mass` file when there is one, as in AVL.
//!
//! With `--json` (task T627) the same cases are one JSON object on stdout
//! (see `docs/cli-json.md`), numbers in the geometry JSON's rules: shortest
//! form that reads back bit for bit, and `"NaN"`, `"Infinity"` or
//! `"-Infinity"` for the values JSON can't hold.
//!
//! Task T909: each JSON case lists under `trim` the variables driven by a
//! constraint other than their own value (the case then needs EXEC's
//! trim, as `volar solve` does it); `--needs-trim` notes them on stderr
//! with the text output.
//!
//! Task T3955: `--mset` prints them as AVL's `MSET 0` changes them, with the
//! mass properties of the configuration's `.mass` file in every case.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use volar_io::case::companion_path;
use volar_io::run::mass::{MSET_PARAMETERS, MassValues, put_mass};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunGetError, RunTables, parameters_given, read_run_bytes};
use volar_io::run::tables::{Constraint, ICTOT, IPTOT, IVTOT, Parameter, UnitNames, Variable};
use volar_io::run::write::write_run;

use crate::check::error_text;
use volar_cli::cli::CaseArg;

/// The `.avl` file `volar runcases` reads `run` with: `avl`, else `run`'s
/// name up to its first `.`, then `avl` (as [`companion_path`] names the
/// `.run` file of an `.avl` file).
pub fn avl_for(run: &Path, avl: Option<&Path>) -> PathBuf {
    avl.map_or_else(|| companion_path(run, "avl"), Path::to_path_buf)
}

/// Runs `volar runcases`: the run cases on stdout, the `.run` file's
/// warnings (`file:line: warning: ...`) on stderr. Exit code 1 when the
/// `.avl` or `.run` file can't be read or is refused, or when AVL would
/// stop on or reject the `.run` file (it then uses its default run cases).
///
/// `case` (task T918) selects the run cases printed (all by default; a
/// list in the order given); a case past the file is an error.
/// `mset` (T3955): with the `.mass` file's values, as `MSET 0` puts them in
/// (AVL puts zeros without a file, which is refused here).
pub fn run(
    path: &Path,
    avl: Option<&Path>,
    json: bool,
    (needs_trim, mset): (bool, bool),
    case: &CaseArg,
) -> ExitCode {
    let name = path.display().to_string();
    let avl_path = avl_for(path, avl);
    let avl_name = avl_path.display().to_string();
    // With --json every failure is one error object on stdout.
    // `message` as JSON has it; the text form adds the program's or the
    // file's name in front.
    let fail = |line: Option<usize>, message: String| {
        if json {
            volar_cli::say_line!("{}", json_error(&name, line, &message));
        } else if let Some(line) = line {
            volar_cli::tell_line!("{name}:{line}: error: {message}");
        } else {
            volar_cli::tell_line!("volar runcases: {message}");
        }
        ExitCode::FAILURE
    };
    // T3589: `-` is standard input, without a name to pair with the .avl file's.
    if avl.is_none() && crate::input::is_stdin(path) {
        return fail(
            None,
            "standard input (-) needs --avl FILE, whose controls the run cases name".to_string(),
        );
    }
    let avl_bytes = match std::fs::read(&avl_path) {
        Ok(b) => b,
        Err(e) => return fail(None, format!("can't read {avl_name}: {e}")),
    };
    let dir = avl_path.parent().unwrap_or(Path::new(""));
    let latin1 = volar_io::text::decode(&avl_bytes).latin1;
    let file = match volar_geom::input::load_avl_bytes(&avl_bytes, dir) {
        Ok(f) => f,
        Err(e) => {
            if json {
                let text = error_text(&avl_name, &avl_bytes, latin1, &e);
                let first = String::from_utf8_lossy(&text);
                let first = first.lines().next().unwrap_or("").to_string();
                return fail(None, first);
            }
            let _ = std::io::stderr()
                .lock()
                .write_all(&error_text(&avl_name, &avl_bytes, latin1, &e));
            return ExitCode::FAILURE;
        }
    };
    let bytes = match crate::input::read(path) {
        Ok(b) => b,
        Err(e) => return fail(None, format!("can't read {name}: {e}")),
    };
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(&bytes, &RunNames::new(&controls), &mut tables);
    // T3571: with the cases that no command can trim, as `volar check` has them.
    let warnings = volar_cli::check::run_warnings(&file, &bytes, &report, &tables);
    if !json {
        for (line, message) in &warnings {
            volar_cli::tell_line!("{name}:{line}: warning: {message}");
        }
    }
    match &report.error {
        Some(RunGetError::ReadError { line, text }) => {
            let msg = format!(
                "not a number: {text}; AVL 3.52 reads no run cases from the file and uses \
                 its default ones"
            );
            return fail(Some(*line), msg);
        }
        Some(RunGetError::AvlCrash { line }) => {
            let msg = "a blank value or run-case index; AVL 3.52 stops with \
                       \"Fortran runtime error: End of file\""
                .to_string();
            return fail(Some(*line), msg);
        }
        None => {}
    }
    // `--case` (T918): the cases asked for, from 0.
    let wanted: Vec<usize> = match case {
        CaseArg::All => (0..tables.nrun).collect(),
        CaseArg::One(k) => vec![k - 1],
        CaseArg::List(ks) => ks.iter().map(|k| k - 1).collect(),
    };
    if let Some(&ir) = wanted.iter().find(|&&ir| ir >= tables.nrun) {
        return fail(
            None,
            format!(
                "{name}: run case {} does not exist ({} read)",
                ir + 1,
                tables.nrun
            ),
        );
    }
    let mass_path = companion_path(&avl_path, "mass");
    let mass = volar_io::mass::read_mass_file(&mass_path);
    let units = (mass.as_ref()).map_or_else(|_| UnitNames::default(), UnitNames::from_mass);
    let mut given = parameters_given(&bytes, &RunNames::new(&controls), &report, tables.nrun);
    if mset {
        let mass = match &mass {
            Ok(m) => m,
            Err(e) => {
                let text = format!(
                    "--mset writes the .mass file's values, and {} can't be read: {e}",
                    mass_path.display()
                );
                return fail(None, text);
            }
        };
        if mass.properties().is_none() && !json {
            volar_cli::tell_line!(
                "{}: note: no masses, so --mset gives every case a mass of 0, as AVL's MSET does",
                mass_path.display()
            );
        }
        let all = 1..=tables.nrun;
        put_mass(&mut tables, all, &MassValues::from_file(Some(mass)));
        for g in &mut given {
            MSET_PARAMETERS.iter().for_each(|&p| g[p as usize] = true);
        }
    }
    if json {
        let mut v = json_report(
            (&name, &avl_name),
            &tables,
            (report.latin1, &warnings),
            &controls,
            &units,
            &given,
        );
        if !matches!(case, CaseArg::All) {
            let all = v["cases"].as_array().cloned().unwrap_or_default();
            v["cases"] = wanted.iter().map(|&ir| all[ir].clone()).collect();
        }
        volar_cli::say_line!("{v}");
        return ExitCode::SUCCESS;
    }
    let mut out = write_run(&tables, &controls, &units, report.latin1);
    if !matches!(case, CaseArg::All) {
        // Each case's block starts with RUNSAV's separator line.
        let sep: &[u8] = b"\n ---------------------------------------------\n Run case";
        let mut starts: Vec<usize> = out
            .windows(sep.len())
            .enumerate()
            .filter(|(_, w)| *w == sep)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(starts.len(), tables.nrun, "one separator per run case");
        starts.push(out.len());
        out = wanted
            .iter()
            .flat_map(|&ir| out[starts[ir]..starts[ir + 1]].to_vec())
            .collect();
    }
    if tables.nrun == 0 {
        volar_cli::tell_line!("{name}: note: no run cases");
    }
    let mut stdout = volar_cli::output::out();
    if stdout
        .write_all(&out)
        .and_then(|()| stdout.flush())
        .is_err()
    {
        return ExitCode::FAILURE;
    }
    if needs_trim {
        let names = Names::new(&controls, report.latin1);
        for &ir in &wanted {
            let trimmed = trimmed_variables(&tables, ir);
            if trimmed.is_empty() {
                continue;
            }
            let list: Vec<String> = trimmed
                .iter()
                .map(|&k| {
                    let ic = tables.icon[ir][k];
                    format!("{} -> {}", names.variable(k + 1), names.constraint(ic))
                })
                .collect();
            volar_cli::tell_line!(
                "{name}: note: run case {} needs trim: {}",
                ir + 1,
                list.join(", ")
            );
        }
    }
    ExitCode::SUCCESS
}

/// The variables (from 0: alpha, beta, pb/2V, qc/2V, rb/2V, then each
/// control) of run case `ir` that a constraint other than their own value
/// drives, so that the case needs trim (task T909; as volar-aero's
/// `operating_point` refuses a direct solve). Unset constraints are not
/// listed.
pub fn trimmed_variables(tables: &RunTables, ir: usize) -> Vec<usize> {
    tables.trimmed_variables(ir)
}

/// Variable and constraint names as AVL keeps them (a control's name cut
/// to 12 bytes), without trailing blanks.
struct Names<'a> {
    controls: &'a [&'a [u8]],
    latin1: bool,
}

impl<'a> Names<'a> {
    fn new(controls: &'a [&'a [u8]], latin1: bool) -> Self {
        Self { controls, latin1 }
    }

    fn control(&self, n: usize) -> String {
        let b = self.controls[n];
        name_text(&b[..b.len().min(12)], self.latin1)
    }

    /// Variable `iv`, from 1.
    fn variable(&self, iv: usize) -> String {
        if iv <= IVTOT {
            name_text(&Variable::ALL[iv - 1].name(), false)
        } else {
            self.control(iv - IVTOT - 1)
        }
    }

    /// Constraint `ic`, from 1.
    fn constraint(&self, ic: usize) -> String {
        if ic <= ICTOT {
            name_text(&Constraint::ALL[ic - 1].name(), false)
        } else {
            self.control(ic - ICTOT - 1)
        }
    }
}

/// A number in the geometry JSON's rules: a JSON number when finite, else
/// `"NaN"`, `"Infinity"` or `"-Infinity"`.
fn number(v: f64) -> serde_json::Value {
    match serde_json::Number::from_f64(v) {
        Some(n) => serde_json::Value::Number(n),
        None if v.is_nan() => "NaN".into(),
        None if v > 0.0 => "Infinity".into(),
        None => "-Infinity".into(),
    }
}

/// Bytes of a fixed-width name as text, trailing blanks dropped.
fn name_text(bytes: &[u8], latin1: bool) -> String {
    let end = bytes.iter().rposition(|&b| b != b' ').map_or(0, |e| e + 1);
    volar_io::run::lines::text_of(&bytes[..end], latin1)
}

/// The `--json` error object.
pub fn json_error(file: &str, line: Option<usize>, message: &str) -> serde_json::Value {
    serde_json::json!({
        "error": {"line": line, "message": message},
        "file": file,
        "status": "error",
    })
}

/// The `--json` object of a `.run` file read without an error, whose
/// `warnings` have their lines; `given` is [`parameters_given`]'s.
pub fn json_report(
    (file, avl): (&str, &str),
    tables: &RunTables,
    (latin1, warnings): (bool, &[(usize, String)]),
    controls: &[&[u8]],
    units: &UnitNames,
    given: &[[bool; IPTOT]],
) -> serde_json::Value {
    // A control's name as AVL keeps it: 16 bytes, then cut to 12 in the
    // tables' names, as RUNSAV writes it.
    let names = Names::new(controls, latin1);
    let var_name = |iv: usize| names.variable(iv);
    let con_name = |ic: usize| names.constraint(ic);
    let cases: Vec<serde_json::Value> = (0..tables.nrun)
        .map(|ir| {
            let variables: Vec<serde_json::Value> = tables.icon[ir]
                .iter()
                .enumerate()
                .map(|(k, &ic)| {
                    let (constraint, value) = if ic == 0 {
                        (serde_json::Value::Null, serde_json::Value::Null)
                    } else {
                        (con_name(ic).into(), number(tables.conval[ir][ic - 1]))
                    };
                    serde_json::json!({
                        "variable": var_name(k + 1),
                        "constraint": constraint,
                        "value": value,
                    })
                })
                .collect();
            let parameters: Vec<serde_json::Value> = Parameter::ALL
                .iter()
                .zip(&tables.parval[ir])
                .zip(&given[ir])
                .map(|((p, &v), given)| {
                    serde_json::json!({
                        "given": given,
                        "name": name_text(&p.name(), false),
                        "unit": p.unit(units).trim_end().to_string(),
                        "value": number(v),
                    })
                })
                .collect();
            serde_json::json!({
                "number": ir + 1,
                "title": tables.titles[ir],
                "variables": variables,
                "parameters": parameters,
                "trim": trimmed_variables(tables, ir)
                    .into_iter()
                    .map(|k| var_name(k + 1))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    let warnings: Vec<serde_json::Value> = warnings
        .iter()
        .map(|(line, message)| serde_json::json!({"line": line, "message": message}))
        .collect();
    serde_json::json!({
        "avl": avl,
        "cases": cases,
        "file": file,
        "latin1": latin1,
        "status": "read",
        "warnings": warnings,
    })
}
