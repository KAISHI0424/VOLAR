//! The JSON of `volar sweep --summary CSV --best COLUMN` (T2601), shared by
//! the program and the Python module's `volar.sweep_best` (T2620), and of
//! `--first COLUMN=VALUE` (T2689); and the texts of both with `--between`.

use serde_json::{Map, Value, json};
use volar_aero::sweep::{Alone, BestBetween, BestRows, BetweenRows, FirstRows, SweepFileTable};

/// The rows `found` in `table` by the output `column` as one JSON object
/// (docs/schema/sweep-best.schema.json). A NaN is null.
///
/// # Panics
/// If `found` holds a row `table` does not have, or one that failed: it
/// must be [`volar_aero::sweep::best_rows`]' answer for `table`.
#[must_use]
pub fn best_json(table: &SweepFileTable, column: &str, greatest: bool, found: &BestRows) -> Value {
    let rows = rows_json(table, &found.rows);
    json!({"column": column, "greatest": greatest, "per": found.per, "rows": rows})
}

/// Adds `between` to each row of `best` ([`best_json`]' object) (T3283): the
/// varying parameter, its value and the output's at the top of the parabola
/// through the row and the two beside it, and those rows (from 1), null where
/// the row stands alone; `why` then says it, as [`alone_line`] does.
pub fn add_vertex_json(
    best: &mut Value,
    table: &SweepFileTable,
    (column, greatest): (&str, bool),
    between: &BestBetween,
) {
    let number = |row: usize| table.rows[row].number;
    let rows = best["rows"].as_array_mut().into_iter().flatten();
    for (row, p) in rows.zip(&between.points) {
        let why = |a| alone_line(column, greatest, &between.parameter, &row["row"], a);
        row["between"] = json!({
            "parameter": between.parameter,
            "at": p.at,
            "value": p.value,
            "beside": p.beside.ok().map(|(a, b)| [number(a), number(b)]),
            "why": p.beside.err().map(why),
        });
    }
}

/// Why the row `row` (from 1) of the output `column`'s least or `greatest`
/// value stands without a parabola.
#[must_use]
pub fn alone_line(
    column: &str,
    greatest: bool,
    parameter: &str,
    row: &impl std::fmt::Display,
    why: Alone,
) -> String {
    let (most, more) = if greatest {
        ("greatest", "greater")
    } else {
        ("least", "lower")
    };
    match why {
        Alone::End => format!(
            "`{column}` is {most} in row {row}, at an end of `{parameter}`: a wider range may \
             have a {more} value"
        ),
        Alone::NoValue => format!("row {row} or a row beside it has no finite `{column}`"),
        Alone::Flat => format!("the rows on both sides of row {row} have the same `{column}`"),
    }
}

/// The text of `--best COLUMN --between` (T3283): a CSV with the `--per`
/// parameter when there is one, the varying parameter and the output at the
/// top of the parabola; and a line for each row that stands alone.
///
/// # Panics
/// If `found` and `between` are not [`volar_aero::sweep`]'s answers for
/// `table`.
#[must_use]
pub fn vertex_csv(
    table: &SweepFileTable,
    (column, greatest): (&str, bool),
    found: &BestRows,
    between: &BestBetween,
) -> (String, Vec<String>) {
    let points = between.points.iter().map(|p| (p.at, p.value));
    let text = points_csv(
        table,
        (column, &between.parameter),
        (found.per.as_deref(), &found.rows),
        points,
    );
    let alone = (found.rows.iter().zip(&between.points)).filter_map(|(row, p)| {
        let why = p.beside.err()?;
        Some(alone_line(
            column,
            greatest,
            &between.parameter,
            &table.rows[*row].number,
            why,
        ))
    });
    (text, alone.collect())
}

/// A CSV with the `per` parameter's value in each of `rows` when there is one,
/// and each of `points`: the `parameter`'s value and the output `column`'s.
fn points_csv(
    table: &SweepFileTable,
    (column, parameter): (&str, &str),
    (per, rows): (Option<&str>, &[usize]),
    points: impl Iterator<Item = (f64, f64)>,
) -> String {
    use volar_io::text::csv_number;
    let per = per.map(|name| {
        let known = table.parameters.iter().position(|p| p == name);
        (name, known.expect("a parameter column"))
    });
    let mut out = per.map_or(String::new(), |(name, _)| format!("{name},"));
    out += &format!("{parameter},{column}\n");
    for (&row, (at, value)) in rows.iter().zip(points) {
        if let Some((_, k)) = per {
            out += &(csv_number(table.rows[row].values[k]) + ",");
        }
        let [at, value] = [at, value].map(csv_number);
        out += &format!("{at},{value}\n");
    }
    out
}

/// The rows `picked` (from 0) of `table`, each with its number in the file, its
/// parameters and its outputs by name.
fn rows_json(table: &SweepFileTable, picked: &[usize]) -> Vec<Value> {
    let by_name = |names: &[String], values: &[f64]| -> Value {
        let pairs = names.iter().zip(values);
        pairs
            .map(|(n, v)| (n.clone(), json!(v)))
            .collect::<Map<_, _>>()
            .into()
    };
    picked
        .iter()
        .map(|&k| {
            let r = &table.rows[k];
            let outputs = r.result.as_ref().expect("a solved row");
            json!({
                "row": r.number,
                "parameters": by_name(&table.parameters, &r.values),
                "outputs": by_name(&table.outputs, outputs),
            })
        })
        .collect()
}

/// `--first`'s argument: the column and the value after the last `=`.
///
/// # Errors
/// The message for text that is not `COLUMN=VALUE` with a finite number.
pub fn parse_first(text: &str) -> Result<(String, f64), String> {
    let (column, value) = text
        .rsplit_once('=')
        .map(|(c, v)| (c.trim(), v.trim()))
        .filter(|(c, _)| !c.is_empty())
        .ok_or("expected COLUMN=VALUE, such as past_mcr=0")?;
    match value.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok((column.to_string(), v)),
        _ => Err(format!("`{value}` is not a finite number")),
    }
}

/// [`volar_aero::sweep::first_rows`]' answer, when at least one row reaches
/// the value.
///
/// # Errors
/// Its messages, and [`unreached_lines`] when no row at all reaches it.
pub fn first_found(
    table: &SweepFileTable,
    column: &str,
    value: f64,
    per: Option<&str>,
) -> Result<FirstRows, String> {
    let found = volar_aero::sweep::first_rows(table, column, value, per)?;
    if found.rows.is_empty() {
        return Err(unreached_lines(column, value, &found).join("; "));
    }
    Ok(found)
}

/// The rows `found` in `table` where the output `column` first reaches
/// `value`, as one JSON object (docs/schema/sweep-first.schema.json).
///
/// # Panics
/// If `found` is not [`volar_aero::sweep::first_rows`]' answer for `table`,
/// as [`best_json`].
#[must_use]
pub fn first_json(table: &SweepFileTable, column: &str, value: f64, found: &FirstRows) -> Value {
    let unreached: Vec<Value> = found
        .unreached
        .iter()
        .map(|u| {
            json!({
                "at": u.at,
                "least": u.range.map(|r| r.0),
                "greatest": u.range.map(|r| r.1),
            })
        })
        .collect();
    json!({
        "column": column,
        "value": value,
        "per": found.per,
        "rows": rows_json(table, &found.rows),
        "unreached": unreached,
    })
}

/// Adds `between` to each row of `first` ([`first_json`]' object) (T2692):
/// the varying parameter, its value where the output meets the value, and
/// the row (from 1) the straight line starts from, null when the row found
/// has the value itself.
pub fn add_between_json(first: &mut Value, table: &SweepFileTable, between: &BetweenRows) {
    let rows = first["rows"].as_array_mut().into_iter().flatten();
    for (row, p) in rows.zip(&between.points) {
        row["between"] = json!({
            "parameter": between.parameter,
            "at": p.at,
            "before": p.before.map(|b| table.rows[b].number),
        });
    }
}

/// The text of `--first COLUMN=VALUE --between` (T2692): a CSV with the
/// `--per` parameter when there is one, the varying parameter where the
/// output meets the value, and the value.
///
/// # Panics
/// If `found` and `between` are not [`volar_aero::sweep`]'s answers for
/// `table`.
#[must_use]
pub fn between_csv(
    table: &SweepFileTable,
    column: &str,
    value: f64,
    found: &FirstRows,
    between: &BetweenRows,
) -> String {
    points_csv(
        table,
        (column, &between.parameter),
        (found.per.as_deref(), &found.rows),
        between.points.iter().map(|p| (p.at, value)),
    )
}

/// One line for each group of rows that never reaches the value.
#[must_use]
pub fn unreached_lines(column: &str, value: f64, found: &FirstRows) -> Vec<String> {
    let per = found.per.as_deref().unwrap_or_default();
    found
        .unreached
        .iter()
        .map(|u| {
            let at = u.at.map_or(String::new(), |v| format!(" at {per} = {v}"));
            let range = match u.range {
                Some((a, b)) if a == b => format!("it stays {a}"),
                Some((a, b)) => format!("it goes from {a} to {b}"),
                None => "no solved row has a value".to_string(),
            };
            format!("`{column}` never reaches {value}{at} ({range})")
        })
        .collect()
}
