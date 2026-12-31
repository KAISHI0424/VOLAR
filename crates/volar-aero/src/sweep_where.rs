//! Conditions that keep some rows of a sweep's table (T3811): `volar sweep
//! --summary CSV --where "Mach = 0.3"`, as the sweep editor's filter box
//! keeps them. A VOLAR addition.

use crate::sweep::{SweepFileRow, SweepFileTable};

/// How a [`Condition`] compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    /// `<`
    Below,
    /// `<=`
    AtMost,
    /// `=`: the same number to six digits, as the sweep editor shows them.
    Equal,
    /// `>=`
    AtLeast,
    /// `>`
    Above,
}

/// One condition on a column, such as `CL >= 0.5`.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    /// The column's name, or `row` for the row's number in the file.
    pub column: String,
    /// How the column's value is compared with `value`.
    pub compare: Compare,
    /// The number it is compared with.
    pub value: f64,
}

impl std::fmt::Display for Condition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sign = match self.compare {
            Compare::Below => "<",
            Compare::AtMost => "<=",
            Compare::Equal => "=",
            Compare::AtLeast => ">=",
            Compare::Above => ">",
        };
        write!(f, "{} {sign} {}", self.column, self.value)
    }
}

impl std::str::FromStr for Condition {
    type Err = String;

    /// `COLUMN`, one of `<`, `<=`, `=`, `>=`, `>`, and a finite number, with
    /// or without spaces between them.
    fn from_str(text: &str) -> Result<Self, String> {
        let shape = "expected a column, one of < <= = >= > and a number, such as \"Mach = 0.3\"";
        let at = text.find(['<', '=', '>']).ok_or(shape)?;
        let (column, rest) = text.split_at(at);
        let column = column.trim();
        if column.is_empty() {
            return Err(shape.to_string());
        }
        let signs = [
            ("<=", Compare::AtMost),
            (">=", Compare::AtLeast),
            ("<", Compare::Below),
            (">", Compare::Above),
            ("=", Compare::Equal),
        ];
        let (value, compare) = signs
            .iter()
            .find_map(|&(sign, compare)| Some((rest.strip_prefix(sign)?.trim(), compare)))
            .ok_or(shape)?;
        match value.parse::<f64>() {
            Ok(v) if v.is_finite() => Ok(Condition {
                column: column.to_string(),
                compare,
                value: v,
            }),
            _ => Err(format!("`{value}` is not a finite number")),
        }
    }
}

/// The finite `v` to six digits, half of the last one away from zero: the page
/// shows 100000.5 as 100001, and Rust's own format takes the even digit.
fn six_digits(v: f64) -> String {
    // A half has at most 17 digits, so 40 tell it from its neighbours.
    let exact = format!("{:.40e}", v.abs());
    let half = exact[7..].starts_with('5') && exact[8..41].bytes().all(|d| d == b'0');
    // The next number away from zero is above the half.
    let v = if half {
        f64::from_bits(v.to_bits() + 1)
    } else {
        v
    };
    format!("{v:.5e}")
}

impl Condition {
    /// Whether `v` fits; NaN never does.
    #[must_use]
    pub fn fits(&self, v: f64) -> bool {
        match self.compare {
            Compare::Below => v < self.value,
            Compare::AtMost => v <= self.value,
            Compare::Equal => {
                v == self.value || v.is_finite() && six_digits(v) == six_digits(self.value)
            }
            Compare::AtLeast => v >= self.value,
            Compare::Above => v > self.value,
        }
    }
}

/// The rows of `table` that fit every one of `conditions`, in its order, each
/// with its own [`SweepFileRow::number`]. A failed row has its parameters and
/// its number, but no outputs, so a condition on an output leaves it out.
///
/// # Errors
/// A condition on a column that `table` does not have, with its columns, and
/// conditions that no row fits: the first one that no row fits by itself, with
/// the column's range.
pub fn rows_where(
    table: &SweepFileTable,
    conditions: &[Condition],
) -> Result<SweepFileTable, String> {
    type Read = Box<dyn Fn(&SweepFileRow) -> f64>;
    let read = |c: &Condition| -> Result<Read, String> {
        if let Some(k) = table.parameters.iter().position(|n| *n == c.column) {
            return Ok(Box::new(move |r| r.values[k]));
        }
        if let Some(k) = table.outputs.iter().position(|n| *n == c.column) {
            return Ok(Box::new(move |r| {
                r.result.as_ref().map_or(f64::NAN, |v| v[k])
            }));
        }
        if c.column == "row" {
            #[allow(clippy::cast_precision_loss)] // A row's number is far below 2^53.
            return Ok(Box::new(|r| r.number as f64));
        }
        let names: Vec<&str> = (table.parameters.iter().chain(&table.outputs))
            .map(String::as_str)
            .chain(["row"])
            .collect();
        let hint = volar_io::sweep::column_hint(&c.column, &names);
        let known = names.join(", ");
        Err(format!("`{}` is not a column ({known}){hint}", c.column))
    };
    let reads = conditions
        .iter()
        .map(|c| Ok((c, read(c)?)))
        .collect::<Result<Vec<_>, String>>()?;
    let rows: Vec<SweepFileRow> = (table.rows.iter())
        .filter(|r| reads.iter().all(|(c, of)| c.fits(of(r))))
        .cloned()
        .collect();
    if rows.is_empty() && !conditions.is_empty() {
        for (c, of) in &reads {
            let values = table.rows.iter().map(of).filter(|v| !v.is_nan());
            if values.clone().any(|v| c.fits(v)) {
                continue;
            }
            let range = values.fold(None, |range: Option<(f64, f64)>, v| {
                let (a, b) = range.unwrap_or((v, v));
                Some((a.min(v), b.max(v)))
            });
            let range = match range {
                Some((a, b)) if a == b => format!("it stays {a}"),
                Some((a, b)) => format!("it goes from {a} to {b}"),
                None => "no row has a value".to_string(),
            };
            return Err(format!("no row has `{c}` ({range})"));
        }
        let all: Vec<String> = conditions.iter().map(|c| format!("`{c}`")).collect();
        return Err(format!("no row has all of {}", all.join(", ")));
    }
    Ok(SweepFileTable {
        parameters: table.parameters.clone(),
        outputs: table.outputs.clone(),
        rows,
    })
}
