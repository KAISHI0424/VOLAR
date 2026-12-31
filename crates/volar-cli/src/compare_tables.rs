//! `volar compare FIRST.csv SECOND.csv` (T3032): two tables of `volar grid`
//! or `volar sweep` at the same inputs, such as those of two versions of an
//! airplane: each output's largest change from the second to the first, and
//! the row it is in. [`compared`] gives the comparison as `--json` prints it,
//! [`text`] writes that out, and [`differences_csv`] is the table of every
//! row's differences.

use std::fmt::Write as _;

use serde_json::{Value, json};
use volar_aero::sweep::{SweepFileTable, read_sweep_file_csv};
use volar_io::text::csv_number;

use crate::compare::{change, list, number, text_of};

/// Two inputs are the same when they lie this close, as a share of the
/// column's largest: a trimmed state's differ in their last digits when the
/// airplane's do.
const INPUT_TOL: f64 = 1e-9;

/// Whether a file's `text` is a table of `volar grid` or `volar sweep` (its
/// header ends with the column of the failed rows' errors), and no JSON.
#[must_use]
pub fn is_table(text: &str) -> bool {
    let header = text.lines().next().unwrap_or_default();
    header.ends_with(",error")
}

/// Reads the table of the file `name`.
///
/// # Errors
/// What `volar sweep --summary` says of a file that is no such table.
pub fn table_of(name: &str, text: &str) -> Result<SweepFileTable, String> {
    read_sweep_file_csv(text).map_err(|e| format!("{name}: {e}"))
}

/// Refuses two tables whose inputs differ: other columns, another number of
/// rows, or the first input that is another number.
fn same_inputs(a: &SweepFileTable, b: &SweepFileTable) -> Result<(), String> {
    let lacking = |of: &SweepFileTable, than: &SweepFileTable| {
        let name = of.parameters.iter().find(|p| !than.parameters.contains(p));
        name.cloned()
    };
    if let Some(name) = lacking(a, b) {
        return Err(format!("the second file has no input column {name}"));
    }
    if let Some(name) = lacking(b, a) {
        return Err(format!("the first file has no input column {name}"));
    }
    if a.rows.len() != b.rows.len() {
        return Err(format!(
            "the first file has {} rows and the second {}",
            a.rows.len(),
            b.rows.len()
        ));
    }
    let places: Vec<usize> = a
        .parameters
        .iter()
        .filter_map(|p| b.parameters.iter().position(|q| q == p))
        .collect();
    let largest = |j: usize| {
        let both = a.rows.iter().map(|r| r.values[j]);
        let both = both.chain(b.rows.iter().map(|r| r.values[places[j]]));
        both.fold(0.0, |m: f64, x| m.max(x.abs()))
    };
    let within: Vec<f64> = (0..places.len())
        .map(|j| INPUT_TOL * largest(j) + 1e-12)
        .collect();
    for (row, (r, s)) in a.rows.iter().zip(&b.rows).enumerate() {
        for (j, name) in a.parameters.iter().enumerate() {
            let (x, y) = (r.values[j], s.values[places[j]]);
            // Two that are no numbers (a derived value's) are the same.
            let equal = x == y || (x.is_nan() && y.is_nan()) || (x - y).abs() <= within[j];
            if !equal {
                return Err(format!(
                    "the rows are not at the same inputs: in row {} {name} is {x} in the first file and {y} in the second",
                    row + 1
                ));
            }
        }
    }
    Ok(())
}

/// A number for the JSON: one that is not finite as text.
fn finite_or_text(x: f64) -> Value {
    if x.is_finite() {
        json!(x)
    } else if x.is_nan() {
        json!("NaN")
    } else {
        json!(if x > 0.0 { "Infinity" } else { "-Infinity" })
    }
}

/// The comparison of the table `a` with `b`: for each output of both the row
/// with its largest change, and the inputs there that the table varies.
///
/// # Errors
/// Tables whose rows are not at the same inputs.
pub fn compared(a: &SweepFileTable, b: &SweepFileTable) -> Result<Value, String> {
    same_inputs(a, b)?;
    let varied: Vec<usize> = (0..a.parameters.len())
        .filter(|&j| a.rows.iter().any(|r| r.values[j] != a.rows[0].values[j]))
        .collect();
    let mut outputs = Vec::new();
    for (j, name) in a.outputs.iter().enumerate() {
        let Some(k) = b.outputs.iter().position(|o| o == name) else {
            continue;
        };
        // (row, first, second) of the rows with a number in both.
        let mut rows = 0;
        let mut most: Option<(usize, f64, f64)> = None;
        for (row, (r, s)) in a.rows.iter().zip(&b.rows).enumerate() {
            let (Ok(r), Ok(s)) = (&r.result, &s.result) else {
                continue;
            };
            let (x, y) = (r[j], s[k]);
            if !(x - y).is_finite() {
                continue;
            }
            rows += 1;
            if most.is_none_or(|(_, p, q)| (x - y).abs() > (p - q).abs()) {
                most = Some((row, x, y));
            }
        }
        let largest = most.map(|(row, x, y)| {
            let at: Vec<Value> = varied
                .iter()
                .map(|&j| {
                    let value = finite_or_text(a.rows[row].values[j]);
                    json!({ "name": a.parameters[j], "value": value })
                })
                .collect();
            json!({ "row": row + 1, "at": at, "first": x, "second": y, "change": x - y })
        });
        outputs.push(json!({ "name": name, "rows": rows, "largest": largest }));
    }
    let rows_where = |first: bool, second: bool| -> Vec<usize> {
        let both = a.rows.iter().zip(&b.rows).enumerate();
        both.filter(|(_, (r, s))| r.result.is_ok() == first && s.result.is_ok() == second)
            .map(|(row, _)| row + 1)
            .collect()
    };
    let only = |of: &SweepFileTable, than: &SweepFileTable| -> Vec<String> {
        let names = of.outputs.iter().filter(|o| !than.outputs.contains(o));
        names.cloned().collect()
    };
    Ok(json!({
        "rows": a.rows.len(),
        "inputs": a.parameters,
        "outputs": outputs,
        "failed_in_first": rows_where(false, true),
        "failed_in_second": rows_where(true, false),
        "failed_in_both": rows_where(false, false),
        "only_first": only(a, b),
        "only_second": only(b, a),
    }))
}

/// T3541: the table `a` minus the table `b` as `volar sweep` writes one, for
/// `--output`: `a`'s inputs, each output of both, a number of `a` minus that
/// of `b`, and the error of a row that failed in either (`b`'s after its name,
/// `second`), whose outputs are empty.
///
/// # Errors
/// Tables whose rows are not at the same inputs, or without an output in both.
pub fn differences_csv(
    a: &SweepFileTable,
    b: &SweepFileTable,
    second: &str,
) -> Result<String, String> {
    same_inputs(a, b)?;
    let place = |o: &String| b.outputs.iter().position(|p| p == o);
    let places: Vec<(usize, usize)> = (a.outputs.iter().enumerate())
        .filter_map(|(j, o)| Some((j, place(o)?)))
        .collect();
    if places.is_empty() {
        return Err("the files have no output in both".to_string());
    }
    let mut out = String::new();
    for name in &a.parameters {
        let _ = write!(out, "{name},");
    }
    for &(j, _) in &places {
        let _ = write!(out, "{},", a.outputs[j]);
    }
    out.push_str("error\n");
    for (r, s) in a.rows.iter().zip(&b.rows) {
        for x in &r.values {
            out.push_str(&(csv_number(*x) + ","));
        }
        let error = match (&r.result, &s.result) {
            (Ok(x), Ok(y)) => {
                for &(j, k) in &places {
                    out.push_str(&(csv_number(x[j] - y[k]) + ","));
                }
                String::new()
            }
            (Err(e), _) => e.clone(),
            (_, Err(e)) => format!("{second}: {e}"),
        };
        if !error.is_empty() {
            out.push_str(&",".repeat(places.len()));
        }
        let _ = writeln!(out, "{error}");
    }
    Ok(out)
}

/// The size below which an output's two numbers would both read 0.00000, and
/// the one from which they are no round-off (a trimmed moment is up to about
/// 1e-9).
const TINY: std::ops::Range<f64> = 1e-8..5e-6;

/// The texts of an output's two numbers and of their [`change`], blank without
/// one; of two [`TINY`] numbers with an exponent (T3872).
fn texts(largest: &Value) -> [String; 3] {
    let own = |key: &str| largest[key].as_f64();
    if let (Some(a), Some(b)) = (own("first"), own("second"))
        && TINY.contains(&a.abs().max(b.abs()))
    {
        let text = |x: f64| match x {
            0.0 => "0.00000".to_string(),
            x => format!("{x:.4e}"),
        };
        let change = format!("{:+.4e}", a - b);
        let change = if text(a) == text(b) { "" } else { &change };
        return [text(a), text(b), change.to_string()];
    }
    let (first, second) = (number(&largest["first"]), number(&largest["second"]));
    [first, second, change(largest)]
}

/// Whether an output's two numbers are the same as [`texts`] has them.
fn same(largest: &Value) -> bool {
    let [first, second, change] = texts(largest);
    change.is_empty() && first == second
}

/// `x` with six significant digits.
fn six_digits(x: f64) -> String {
    let rounded = format!("{x:.5e}").parse::<f64>().unwrap_or(x);
    rounded.to_string()
}

/// `rows` as `row 3` or `rows 3, 5, 8`, the first ten with the number left.
fn rows_text(rows: &[Value]) -> String {
    let shown: Vec<String> = rows.iter().take(10).map(Value::to_string).collect();
    let more = match rows.len().saturating_sub(10) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let s = if rows.len() == 1 { "" } else { "s" };
    format!("row{s} {}{more}", shown.join(", "))
}

/// A comparison ([`compared`]) as text; `names` are the files', and with
/// `changed` only the outputs whose two numbers differ as printed.
#[must_use]
pub fn text(c: &Value, names: [&str; 2], changed: bool) -> String {
    let rows = &c["rows"];
    let mut out = format!("first:  {}\nsecond: {}\n", names[0], names[1]);
    let s = if rows == 1 { "" } else { "s" };
    let _ = writeln!(out, "{rows} row{s} at the same inputs");
    let shown: Vec<&Value> = list(&c["outputs"])
        .iter()
        .filter(|o| !changed || !o["largest"].is_object() || !same(&o["largest"]))
        .collect();
    if shown.is_empty() {
        out.push_str("\nNo number differs.\n");
    } else {
        // Sensitivity columns have long names.
        let width = shown.iter().map(|o| text_of(&o["name"]).len()).max();
        let width = width.unwrap_or(0).max(16);
        let _ = writeln!(
            out,
            "\n{:<w$}{:>12}{:>12}{:>12}{:>7}",
            "Largest change",
            "first",
            "second",
            "change",
            "row",
            w = width + 2
        );
        for o in shown {
            let (name, most) = (text_of(&o["name"]), &o["largest"]);
            if most.is_null() {
                let _ = writeln!(out, "  {name:<width$}  no row with a number in both");
                continue;
            }
            let at: Vec<String> = list(&most["at"])
                .iter()
                .map(|p| {
                    let value = p["value"].as_f64().map(six_digits);
                    let value = value.unwrap_or_else(|| text_of(&p["value"]).to_string());
                    format!("{} {value}", text_of(&p["name"]))
                })
                .collect();
            let [first, second, change] = texts(most);
            let line = format!(
                "  {name:<width$}{first:>12}{second:>12}{change:>12}{:>7}  {}",
                most["row"].to_string(),
                at.join(", ")
            );
            let _ = writeln!(out, "{}", line.trim_end());
        }
    }
    for (key, words) in [
        ("failed_in_first", "Failed in the first only"),
        ("failed_in_second", "Failed in the second only"),
        ("failed_in_both", "Failed in both"),
    ] {
        let rows = list(&c[key]);
        if !rows.is_empty() {
            let _ = writeln!(out, "\n{words}: {}", rows_text(rows));
        }
    }
    for (key, file) in [("only_first", "first"), ("only_second", "second")] {
        let names: Vec<&str> = list(&c[key]).iter().map(text_of).collect();
        if !names.is_empty() {
            let _ = writeln!(out, "\nOnly in the {file}: {}", names.join(", "));
        }
    }
    out
}
