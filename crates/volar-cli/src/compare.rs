//! `volar compare FIRST SECOND` (T2960): the differences of two `volar solve
//! --json` files, such as two versions of an airplane's, as the VS Code
//! extension's results panel shows them (T2901): each number of the first
//! file, the second's and the change from the second to the first. Surfaces
//! go together by name, their strips by their place on the surface (AVL
//! numbers strips through the whole airplane, T2958). [`compared`] gives the
//! comparison as `--json` prints it (T2964), and [`text`] writes that out.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

/// The numbers of a surface that `volar compare` shows, by their JSON keys.
const SURFACE_KEYS: [&str; 8] = ["area", "CL", "CD", "CY", "Cl", "Cm", "Cn", "CL_surface"];

/// The numbers of a strip that `--strips` shows, by their JSON keys.
const STRIP_KEYS: [&str; 4] = ["cl", "c_cl", "cd", "cm_c4"];

/// The run cases of a `volar solve --json` file's `text`; `name` is the file's.
pub fn cases_of(name: &str, text: &str) -> Result<Vec<Value>, String> {
    let whole: Value =
        serde_json::from_str(text).map_err(|e| format!("{name} is not a JSON file: {e}"))?;
    let wrong = format!("{name} is not a `volar solve --json` file");
    match whole.get("cases") {
        Some(Value::Array(c)) if c.is_empty() => Err(format!("{name} holds no solved run case")),
        Some(Value::Array(c)) if are_solved(c) => Ok(c.clone()),
        _ => Err(wrong),
    }
}

/// Whether each of `cases` is a run case as `volar solve --json` gives it.
pub fn are_solved(cases: &[Value]) -> bool {
    // The keys that only a solve's cases have together.
    let solved = |c: &Value| {
        c["case"].is_u64()
            && ["state", "totals"].iter().all(|k| c[*k].is_object())
            && ["controls", "surfaces"].iter().all(|k| c[*k].is_array())
    };
    cases.iter().all(solved)
}

/// The cases to compare, by their places in the two files: the one case of
/// each file whatever their numbers, else those of the same number, in the
/// first file's order; with `only`, that number's alone.
pub fn pairs(
    first: &[Value],
    second: &[Value],
    only: Option<usize>,
) -> Result<Vec<(usize, usize)>, String> {
    let number = |c: &Value| c["case"].as_u64().unwrap_or(0) as usize;
    let find = |cases: &[Value], n: usize| cases.iter().position(|c| number(c) == n);
    if let Some(n) = only {
        return match (find(first, n), find(second, n)) {
            (Some(a), Some(b)) => Ok(vec![(a, b)]),
            (None, _) => Err(format!("the first file has no run case {n}")),
            (_, None) => Err(format!("the second file has no run case {n}")),
        };
    }
    if first.len() == 1 && second.len() == 1 {
        return Ok(vec![(0, 0)]);
    }
    let both: Vec<_> = first
        .iter()
        .enumerate()
        .filter_map(|(a, c)| find(second, number(c)).map(|b| (a, b)))
        .collect();
    if both.is_empty() {
        return Err("the two files have no run case of the same number".to_string());
    }
    Ok(both)
}

/// One number of two objects as `{"first", "second", "change"}`: null where
/// a file doesn't have it, and no change unless both are finite numbers.
fn pair(a: &Value, b: &Value) -> Value {
    let change = match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => json!(a - b),
        _ => Value::Null,
    };
    json!({ "first": a, "second": b, "change": change })
}

/// The numbers `keys` of two objects, each as a [`pair`].
fn numbers<'a>(a: &Value, b: &Value, keys: impl Iterator<Item = &'a str>) -> Map<String, Value> {
    keys.map(|k| (k.to_string(), pair(&a[k], &b[k]))).collect()
}

/// Every number of two objects, those of the second only too.
fn all_numbers(a: &Value, b: &Value) -> Value {
    let keys = |v: &'_ Value| -> Vec<String> {
        v.as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k.clone())
            .collect()
    };
    let both = [keys(a), keys(b)].concat();
    Value::Object(numbers(a, b, both.iter().map(String::as_str)))
}

/// Two lists of named objects, as pairs of places: each name's first with the
/// other's first, its second with the second; then the second list's others.
fn by_name(a: &[Value], b: &[Value]) -> (Vec<(usize, Option<usize>)>, Vec<usize>) {
    let mut left: Vec<usize> = (0..b.len()).collect();
    let found = a
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let at = left.iter().position(|&k| b[k]["name"] == x["name"]);
            (i, at.map(|at| left.remove(at)))
        })
        .collect();
    (found, left)
}

pub(crate) fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// The deflections of two lists of controls or design variables.
fn deflections(a: &Value, b: &Value) -> Value {
    let (a, b) = (list(a), list(b));
    let one = |x: &Value, y: &Value, name: &Value| {
        let mut row = pair(&x["deflection"], &y["deflection"]);
        row["name"] = name.clone();
        row
    };
    let (found, left) = by_name(a, b);
    let of_first = found.into_iter().map(|(i, k)| {
        let other = k.map_or(&Value::Null, |k| &b[k]);
        one(&a[i], other, &a[i]["name"])
    });
    let of_second = left
        .into_iter()
        .map(|k| one(&Value::Null, &b[k], &b[k]["name"]));
    of_first.chain(of_second).collect()
}

/// The averages of the `downwash` (T3258) of two cases, a [`pair`] per surface
/// and source in degrees, in the first file's order and then the second's
/// others; nothing unless both were solved with it.
fn downwash(a: &Value, b: &Value) -> Option<Value> {
    let (a, b) = (list(a.get("downwash")?), list(b.get("downwash")?));
    let find = |among: &[Value], s: &Value| {
        let of = among.iter();
        of.clone()
            .position(|t| t["surface"] == s["surface"] && t["from"] == s["from"])
    };
    let row = |s: &Value, x: &Value, y: &Value| {
        let mut row = pair(x, y);
        row["surface"] = s["surface"].clone();
        row["from"] = s["from"].clone();
        row
    };
    let of_first = a.iter().map(|s| {
        let other = find(b, s).map_or(&Value::Null, |k| &b[k]["average"]);
        row(s, &s["average"], other)
    });
    let of_second =
        (b.iter().filter(|s| find(a, s).is_none())).map(|s| row(s, &Value::Null, &s["average"]));
    Some(of_first.chain(of_second).collect())
}

/// The comparison of run case `a` with run case `b`; `strips` adds each
/// strip's numbers, where a surface has as many strips in both.
pub fn compared(a: &Value, b: &Value, strips: bool) -> Value {
    let from = |c: &Value| json!({ "case": c["case"], "configuration": c["configuration"], "title": c["title"] });
    let (x, y) = (list(&a["surfaces"]), list(&b["surfaces"]));
    let (found, left) = by_name(x, y);
    let mut surfaces = Vec::new();
    let mut alone = Vec::new();
    for (i, k) in found {
        let Some(k) = k else {
            alone.push(x[i]["name"].clone());
            continue;
        };
        let mut one = numbers(&x[i], &y[k], SURFACE_KEYS.into_iter());
        one.insert("name".into(), x[i]["name"].clone());
        let (s, t) = (list(&x[i]["strips"]), list(&y[k]["strips"]));
        let counts = json!({ "first": s.len(), "second": t.len() });
        one.insert("strip_counts".into(), counts);
        if strips && s.len() == t.len() {
            let rows = s.iter().zip(t).map(|(p, q)| {
                let mut row = numbers(p, q, STRIP_KEYS.into_iter());
                row.insert("Yle".into(), p["Yle"].clone());
                Value::Object(row)
            });
            one.insert("strips".into(), rows.collect());
        }
        surfaces.push(Value::Object(one));
    }
    let rest: Vec<&Value> = left.iter().map(|&k| &y[k]["name"]).collect();
    let mut c = json!({
        "first": from(a),
        "second": from(b),
        "state": all_numbers(&a["state"], &b["state"]),
        "totals": all_numbers(&a["totals"], &b["totals"]),
        "controls": deflections(&a["controls"], &b["controls"]),
        "designs": deflections(&a["designs"], &b["designs"]),
        "surfaces": surfaces,
        "only_first": alone,
        "only_second": rest,
    });
    if let Some(d) = downwash(a, b) {
        c["downwash"] = d;
    }
    c
}

/// The most characters of a number, so that a blank parts it from the column
/// before it.
const LONGEST: usize = 11;

/// `x` with 5 decimals, never as `-0.00000`; one too long for its column with
/// an exponent (T3872).
fn fixed(x: f64) -> String {
    let s = format!("{x:.5}");
    if s.len() > LONGEST {
        format!("{x:.4e}")
    } else if s.trim_start_matches(['-', '0', '.']).is_empty() {
        s.trim_start_matches('-').to_string()
    } else {
        s
    }
}

/// A number with 5 decimals, `-` when its file doesn't have it, and the text
/// that stands for a NaN or an infinite one.
pub(crate) fn number(v: &Value) -> String {
    match v {
        Value::Null => "-".to_string(),
        Value::String(s) => s.clone(),
        v => fixed(v.as_f64().unwrap_or(f64::NAN)),
    }
}

/// A [`pair`]'s change with its sign, blank when it rounds to zero or there
/// is none.
pub(crate) fn change(pair: &Value) -> String {
    let Some(d) = pair["change"].as_f64() else {
        return String::new();
    };
    let s = fixed(d);
    if s.trim_matches(['0', '.']).is_empty() {
        String::new()
    } else if s.starts_with('-') {
        s
    } else {
        format!("+{s}")
    }
}

/// Whether both files show the same number: without a [`change`], and the
/// same digits (0.00000 and 0.00001 can lie closer than a change shows).
pub(crate) fn same(pair: &Value) -> bool {
    change(pair).is_empty() && number(&pair["first"]) == number(&pair["second"])
}

/// A table of the text: its lines, by name, and what follows them.
struct Table<'a> {
    title: &'a str,
    pairs: Vec<(&'a str, &'a Value)>,
    after: String,
}

/// The width of a table's names.
const NAMES: usize = 16;

/// Adds a table with a line `name first second change` for each of its
/// pairs; with `changed` (T2967) without those that are the [`same`], and
/// without the table when nothing is left of it.
fn add(out: &mut String, t: Table, changed: bool) {
    add_wide(out, t, NAMES, changed);
}

/// [`add`] with names of up to `width` characters.
fn add_wide(out: &mut String, mut t: Table, width: usize, changed: bool) {
    if changed {
        t.pairs.retain(|(_, pair)| !same(pair));
        if t.pairs.is_empty() && t.after.is_empty() {
            return;
        }
    }
    let _ = writeln!(
        out,
        "\n{:<w$}{:>12}{:>12}{:>12}",
        t.title,
        "first",
        "second",
        "change",
        w = width + 2
    );
    for (name, pair) in t.pairs {
        let (a, b) = (number(&pair["first"]), number(&pair["second"]));
        let line = format!("  {name:<width$}{a:>12}{b:>12}{:>12}", change(pair));
        let _ = writeln!(out, "{}", line.trim_end());
    }
    out.push_str(&t.after);
}

pub(crate) fn text_of(v: &Value) -> &str {
    v.as_str().unwrap_or("").trim()
}

/// A comparison ([`compared`]) as text; with `changed` (T2967) only the
/// lines whose numbers differ.
pub fn text(c: &Value, changed: bool) -> String {
    let mut heading = String::new();
    for (of, label) in [("first", "first: "), ("second", "second:")] {
        let (name, title) = (text_of(&c[of]["configuration"]), text_of(&c[of]["title"]));
        let _ = writeln!(
            heading,
            "{label} {name}, run case {}: {title}",
            c[of]["case"]
        );
    }
    let mut out = String::new();
    for (title, key) in [("State", "state"), ("Totals", "totals")] {
        let numbers = c[key].as_object().into_iter().flatten();
        let pairs = numbers.map(|(name, pair)| (name.as_str(), pair)).collect();
        let after = String::new();
        add(
            &mut out,
            Table {
                title,
                pairs,
                after,
            },
            changed,
        );
    }
    for (title, key) in [
        ("Controls (deg)", "controls"),
        ("Design variables", "designs"),
    ] {
        let all = list(&c[key]);
        let pairs = all.iter().map(|p| (text_of(&p["name"]), p)).collect();
        let after = String::new();
        if !all.is_empty() {
            add(
                &mut out,
                Table {
                    title,
                    pairs,
                    after,
                },
                changed,
            );
        }
    }
    for s in list(&c["surfaces"]) {
        let title = text_of(&s["name"]);
        let pairs = SURFACE_KEYS.iter().map(|&key| (key, &s[key])).collect();
        let (n, m) = (&s["strip_counts"]["first"], &s["strip_counts"]["second"]);
        let mut after = String::new();
        if n != m {
            let _ = writeln!(
                after,
                "  strips not compared: {n} in the first, {m} in the second"
            );
        }
        strip_table(&mut after, list(&s["strips"]), changed);
        add(
            &mut out,
            Table {
                title,
                pairs,
                after,
            },
            changed,
        );
    }
    let sources: Vec<(String, &Value)> = (list(&c["downwash"]).iter())
        .map(|s| {
            let name = format!("{} from {}", text_of(&s["surface"]), text_of(&s["from"]));
            (name, s)
        })
        .collect();
    if !sources.is_empty() {
        let width = sources.iter().map(|(name, _)| name.chars().count()).max();
        let table = Table {
            title: "Downwash by source (deg)",
            pairs: sources.iter().map(|(name, s)| (&**name, *s)).collect(),
            after: String::new(),
        };
        add_wide(&mut out, table, NAMES.max(width.unwrap_or(0)), changed);
    }
    for (key, file) in [("only_first", "first"), ("only_second", "second")] {
        let names: Vec<&str> = list(&c[key]).iter().map(text_of).collect();
        if !names.is_empty() {
            let _ = writeln!(out, "\nOnly in the {file}: {}", names.join(", "));
        }
    }
    if out.is_empty() {
        out.push_str("\nNo number differs.\n");
    }
    heading + &out
}

/// The strips of a surface: each number of the first file and its change;
/// with `changed` only the strips where one differs. Nothing without strips.
fn strip_table(out: &mut String, strips: &[Value], changed: bool) {
    let differs = |s: &Value| STRIP_KEYS.iter().any(|k| !same(&s[k]));
    let mut rows = strips
        .iter()
        .enumerate()
        .filter(|(_, s)| !changed || differs(s))
        .peekable();
    if rows.peek().is_none() {
        return;
    }
    let _ = write!(out, "\n  {:>5}{:>10}", "strip", "Yle");
    for key in STRIP_KEYS {
        let _ = write!(out, "{key:>10}{:>10}", "change");
    }
    out.push('\n');
    for (j, s) in rows {
        let mut line = format!("  {:>5}{:>10}", j + 1, number(&s["Yle"]));
        for key in STRIP_KEYS {
            let first = number(&s[key]["first"]);
            let _ = write!(line, "{first:>10}{:>10}", change(&s[key]));
        }
        let _ = writeln!(out, "{}", line.trim_end());
    }
}
