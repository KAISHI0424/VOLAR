//! `volar compare FIRST SECOND [--case N] [--strips] [--changed] [--json]
//! [--output FILE]`
//! (tasks T2960, T2964, T2967): prints the differences of two `volar solve
//! --json` files ([`volar_cli::compare`]), or of two tables of `volar grid`
//! or `volar sweep` (T3032, [`volar_cli::compare_tables`]).

use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};
use volar_cli::compare::{cases_of, compared, pairs, text};
use volar_cli::compare_tables::{self, is_table, table_of};

/// Runs `volar compare`: exit 0 when the files could be compared, whatever
/// their differences, 1 when they couldn't, or when the `output` (T3541: a
/// CSV of two tables' differences, and whether it may replace a file) couldn't
/// be written.
pub fn run(
    first: &Path,
    second: &Path,
    (case, strips): (Option<usize>, bool),
    (changed, as_json): (bool, bool),
    output: Option<(&Path, bool)>,
) -> ExitCode {
    let names = [first.display().to_string(), second.display().to_string()];
    let names = [names[0].as_str(), names[1].as_str()];
    let compared = comparison(names, [first, second], case, strips);
    let compared = compared.and_then(|c| write_differences(&c, output).map(|()| c));
    match compared {
        Ok(Comparison::Tables(mut c, _)) if as_json => {
            (c["first"], c["second"]) = (json!(names[0]), json!(names[1]));
            volar_cli::say_line!("{c}");
        }
        Ok(Comparison::Tables(c, _)) => {
            volar_cli::say!("{}", compare_tables::text(&c, names, changed))
        }
        Ok(Comparison::Cases(cases)) if as_json => {
            let c = json!({ "first": names[0], "second": names[1], "cases": cases });
            volar_cli::say_line!("{c}");
        }
        Ok(Comparison::Cases(cases)) => {
            let parts: Vec<String> = cases.iter().map(|c| text(c, changed)).collect();
            volar_cli::say!("{}", parts.join("\n"));
        }
        Err(e) => {
            volar_cli::tell_line!("volar compare: {e}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// What the two files are compared as.
enum Comparison {
    /// Each pair of run cases.
    Cases(Vec<Value>),
    /// Two tables, and the CSV of their differences or why there is none.
    Tables(Value, Result<String, String>),
}

/// Writes the CSV of two tables' differences to `output`.
fn write_differences(c: &Comparison, output: Option<(&Path, bool)>) -> Result<(), String> {
    let Some((path, force)) = output else {
        return Ok(());
    };
    let Comparison::Tables(_, csv) = c else {
        return Err(
            "--output is for two tables, and these are `volar solve --json` files".to_string(),
        );
    };
    if path.exists() && !force {
        return Err(format!(
            "{} exists; add --force to replace it",
            path.display()
        ));
    }
    let csv = csv.as_ref().map_err(String::clone)?;
    volar_cli::output::write_file(path, csv, true)
        .map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// The comparison of the two tables, or of every pair of run cases.
fn comparison(
    names: [&str; 2],
    files: [&Path; 2],
    case: Option<usize>,
    strips: bool,
) -> Result<Comparison, String> {
    let read = |k: usize| {
        std::fs::read_to_string(files[k]).map_err(|e| format!("can't read {}: {e}", names[k]))
    };
    let first = read(0)?;
    if !is_table(&first) {
        let a = cases_of(names[0], &first)?;
        let second = read(1)?;
        if is_table(&second) {
            return Err(two_kinds(names[1], names[0]));
        }
        let b = cases_of(names[1], &second)?;
        let pairs = pairs(&a, &b, case)?.into_iter();
        let cases = pairs.map(|(i, j)| compared(&a[i], &b[j], strips));
        return Ok(Comparison::Cases(cases.collect()));
    }
    let second = read(1)?;
    if cases_of(names[1], &second).is_ok() {
        return Err(two_kinds(names[0], names[1]));
    }
    let a = table_of(names[0], &first)?;
    let b = table_of(names[1], &second)?;
    for (given, option) in [(case.is_some(), "--case"), (strips, "--strips")] {
        if given {
            return Err(format!(
                "{option} is for `volar solve --json` files, and these are tables"
            ));
        }
    }
    let c = compare_tables::compared(&a, &b)?;
    let csv = compare_tables::differences_csv(&a, &b, names[1]);
    Ok(Comparison::Tables(c, csv))
}

/// The message for a table beside a solve's file.
fn two_kinds(table: &str, solve: &str) -> String {
    format!("{table} is a table and {solve} a `volar solve --json` file: compare two of one kind")
}
