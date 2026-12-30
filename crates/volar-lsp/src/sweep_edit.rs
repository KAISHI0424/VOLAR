//! Sweep edits (T1615, second part of the sweep editor T813): one change
//! of the sweep editor's form applied to the sweep file's text as the
//! edit a hand edit would make. The file is edited with `toml_edit`, so
//! comments, key order and every untouched line stay byte for byte; the
//! answer is a single `TextEdit` over the changed span only. A change
//! whose result `parse_sweep` refuses is refused with the parser's
//! message.

use lsp_types::{Position, Range, TextEdit};
use serde::Deserialize;
use serde_json::Value;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};
use volar_io::sweep::parse_sweep;

/// The request that applies one form change to an open sweep file.
pub const METHOD: &str = "volar/sweepEdit";

/// A parameter's values as the form gives them (the `values` object of
/// `volar/sweep`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ValuesForm {
    /// `values = [...]`.
    List {
        /// The values.
        values: Vec<f64>,
    },
    /// `start`, `stop`, `count`.
    Count {
        /// First value.
        start: f64,
        /// Last value.
        stop: f64,
        /// Number of values.
        count: i64,
    },
    /// `start`, `stop`, `step`.
    Step {
        /// First value.
        start: f64,
        /// Bound.
        stop: f64,
        /// Increment.
        step: f64,
    },
    /// `start`, `stop` (Latin hypercube).
    Bounds {
        /// Lower end.
        start: f64,
        /// Upper end.
        stop: f64,
    },
}

/// T1801: one parameter of [`Change::ReplaceParameters`].
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewParameter {
    /// What it sets.
    pub path: String,
    /// Its values.
    pub values: ValuesForm,
}

/// One change of the sweep editor's form.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    /// Set (or, with `value` null, remove) `key` of the `[sweep]` or
    /// `[output]` table; the table is added at the end when missing.
    Set {
        /// `sweep` or `output`.
        table: String,
        /// The key.
        key: String,
        /// A string, number, boolean or array of them; null removes it.
        value: Value,
    },
    /// Append a `[[parameter]]` after the last one.
    AddParameter {
        /// What it sets.
        path: String,
        /// Its values.
        values: ValuesForm,
    },
    /// Remove parameter `index` (from 0, file order).
    RemoveParameter {
        /// The parameter.
        index: usize,
    },
    /// Move parameter `from` to place `to` (both from 0).
    MoveParameter {
        /// Its place now.
        from: usize,
        /// Its new place.
        to: usize,
    },
    /// Change parameter `index`'s `path`.
    SetParameterPath {
        /// The parameter.
        index: usize,
        /// The new path.
        path: String,
    },
    /// Replace parameter `index`'s value keys (`values`, `start`, `stop`,
    /// `count`, `step`), which may change their kind.
    SetParameterValues {
        /// The parameter.
        index: usize,
        /// The new values.
        values: ValuesForm,
    },
    /// T1801: replace every `[[parameter]]` with `parameters` (where the
    /// first one stood, keeping its comment) and set `sampling = "zip"` in
    /// `[sweep]`, removing `samples` and `seed` (as pasted from "Copy as
    /// parameters").
    ReplaceParameters {
        /// The new parameters, in order (at least one).
        parameters: Vec<NewParameter>,
    },
    /// Append a `[[derived]]` after the last one.
    AddDerived {
        /// The model path it sets.
        path: String,
        /// The expression.
        expr: String,
    },
    /// Remove derived value `index`.
    RemoveDerived {
        /// The derived value.
        index: usize,
    },
    /// T1913: set `[output]`'s `hq_category` and `hq_class` together (the
    /// level columns' MIL-F-8785C category and class, which the parser
    /// takes only together), or remove both when `levels` is null.
    SetLevels {
        /// `[category, class]` such as `["A", "IIL"]`, or null.
        levels: Option<[String; 2]>,
    },
    /// T2597: set `[output]`'s mode-column options (T1603) to exactly these:
    /// each given key is written, each null (or missing) one removed, so
    /// `lag` never stays behind without the `rate_terms = true` it needs.
    SetModeSystem {
        /// Etkin's approximate expressions, or null.
        approximate: Option<bool>,
        /// The alpha-dot and beta-dot terms, or null.
        rate_terms: Option<bool>,
        /// How those take the wake lag (`x` or `along`), or null.
        lag: Option<String>,
        /// T2764: the surfaces that lag (`UPSTREAM:DOWNSTREAM` names, one
        /// per entry); empty or missing removes the key.
        #[serde(default)]
        lag_pairs: Vec<String>,
    },
    /// T2994: set `[sweep]`'s section polars to exactly these: without a
    /// `file` its options go too, which the parser takes only with it.
    SetPolars {
        /// The side file, or null for none.
        file: Option<String>,
        /// Whether the polars were measured at Mach 0, or null.
        karman_tsien: Option<bool>,
        /// The factor of Lock's wave drag, or null.
        wave_drag: Option<f64>,
        /// T3674: whether they are carried on past stall, or null.
        #[serde(default)]
        extend_polars: Option<bool>,
    },
    /// Change derived value `index`'s `path` and `expr` (when given).
    SetDerived {
        /// The derived value.
        index: usize,
        /// The new path, if it changes.
        path: Option<String>,
        /// The new expression, if it changes.
        expr: Option<String>,
    },
}

/// The new text of a sweep file after `change`.
///
/// # Errors
/// The text is not TOML; the change names a table, key, index or value
/// the form does not have; or [`parse_sweep`] refuses the result
/// (`line N: <message>`, the parser's own).
pub fn apply(text: &str, change: &Change) -> Result<String, String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|_| "the file is not valid TOML; fix it in the text first".to_string())?;
    match change {
        Change::Set { table, key, value } => {
            if table != "sweep" && table != "output" {
                return Err(format!("no table `{table}` in a sweep file"));
            }
            if value.is_null() {
                if let Some(t) = doc.get_mut(table).and_then(Item::as_table_mut) {
                    t.remove(key);
                }
            } else {
                let v = toml_value(value)?;
                if doc.get(table).is_none() {
                    doc.insert(table, Item::Table(Table::new()));
                }
                let t = doc[table.as_str()]
                    .as_table_mut()
                    .ok_or_else(|| format!("`{table}` is not a table"))?;
                set_in(t, key, v);
            }
            if table == "output" && key == "sensitivities" {
                follow_paths(&mut doc, text, value);
            }
        }
        Change::SetLevels { levels } => match levels {
            None => {
                if let Some(t) = doc.get_mut("output").and_then(Item::as_table_mut) {
                    t.remove("hq_category");
                    t.remove("hq_class");
                }
            }
            Some([category, class]) => {
                if doc.get("output").is_none() {
                    doc.insert("output", Item::Table(Table::new()));
                }
                let t = doc["output"]
                    .as_table_mut()
                    .ok_or_else(|| "`output` is not a table".to_string())?;
                set_string(t, "hq_category", category);
                set_string(t, "hq_class", class);
            }
        },
        Change::SetModeSystem {
            approximate,
            rate_terms,
            lag,
            lag_pairs,
        } => {
            let pairs: toml_edit::Array = lag_pairs.iter().map(String::as_str).collect();
            let new: [(&str, Option<toml_edit::Value>); 4] = [
                ("approximate", approximate.map(Into::into)),
                ("rate_terms", rate_terms.map(Into::into)),
                ("lag", lag.as_deref().map(Into::into)),
                ("lag_pairs", (!pairs.is_empty()).then(|| pairs.into())),
            ];
            if doc.get("output").is_none() && new.iter().any(|(_, v)| v.is_some()) {
                doc.insert("output", Item::Table(Table::new()));
            }
            if let Some(output) = doc.get_mut("output") {
                let t = output
                    .as_table_mut()
                    .ok_or_else(|| "`output` is not a table".to_string())?;
                for (key, v) in new {
                    match v {
                        Some(v) => set_in(t, key, v),
                        None => {
                            t.remove(key);
                        }
                    }
                }
            }
        }
        Change::SetPolars {
            file,
            karman_tsien,
            wave_drag,
            extend_polars,
        } => {
            let on = file.is_some();
            let new: [(&str, Option<toml_edit::Value>); 4] = [
                ("polars", file.as_deref().map(Into::into)),
                ("karman_tsien", karman_tsien.filter(|_| on).map(Into::into)),
                ("wave_drag", wave_drag.filter(|_| on).map(Into::into)),
                (
                    "extend_polars",
                    extend_polars.filter(|_| on).map(Into::into),
                ),
            ];
            let t = doc
                .get_mut("sweep")
                .and_then(Item::as_table_mut)
                .ok_or("the file has no [sweep] table")?;
            for (key, v) in new {
                match v {
                    Some(v) => set_in(t, key, v),
                    None => {
                        t.remove(key);
                    }
                }
            }
        }
        Change::AddParameter { path, values } => {
            add_table(&mut doc, "parameter", |t| {
                t.insert("path", toml_edit::value(path.as_str()));
                set_values(t, values);
            });
        }
        Change::RemoveParameter { index } => remove_table(&mut doc, "parameter", *index)?,
        Change::MoveParameter { from, to } => move_table(&mut doc, "parameter", *from, *to)?,
        Change::SetParameterPath { index, path } => {
            let t = nth_table(&mut doc, "parameter", *index)?;
            set_string(t, "path", path);
        }
        Change::SetParameterValues { index, values } => {
            let t = nth_table(&mut doc, "parameter", *index)?;
            for k in ["values", "start", "stop", "count", "step"] {
                t.remove(k);
            }
            set_values(t, values);
        }
        Change::ReplaceParameters { parameters } => {
            if parameters.is_empty() {
                return Err("no parameters to paste".into());
            }
            let new: Vec<Table> = parameters
                .iter()
                .map(|p| {
                    let mut t = Table::new();
                    t.insert("path", toml_edit::value(p.path.as_str()));
                    set_values(&mut t, &p.values);
                    t
                })
                .collect();
            match tables(&mut doc, "parameter") {
                Some(a) if !a.is_empty() => {
                    let first = a.iter().filter_map(Table::position).min();
                    let decor = a.get(0).map(|t| t.decor().clone());
                    a.clear();
                    for (k, mut t) in new.into_iter().enumerate() {
                        t.set_position(first);
                        if k == 0
                            && let Some(d) = &decor
                        {
                            *t.decor_mut() = d.clone();
                        }
                        a.push(t);
                    }
                }
                _ => {
                    for t in new {
                        add_table(&mut doc, "parameter", |slot| *slot = t);
                    }
                }
            }
            if doc.get("sweep").is_none() {
                doc.insert("sweep", Item::Table(Table::new()));
            }
            let sweep = doc["sweep"]
                .as_table_mut()
                .ok_or("`sweep` is not a table")?;
            sweep.remove("samples");
            sweep.remove("seed");
            set_string(sweep, "sampling", "zip");
        }
        Change::AddDerived { path, expr } => {
            add_table(&mut doc, "derived", |t| {
                t.insert("path", toml_edit::value(path.as_str()));
                t.insert("expr", toml_edit::value(expr.as_str()));
            });
        }
        Change::RemoveDerived { index } => remove_table(&mut doc, "derived", *index)?,
        Change::SetDerived { index, path, expr } => {
            let t = nth_table(&mut doc, "derived", *index)?;
            if let Some(p) = path {
                set_string(t, "path", p);
            }
            if let Some(e) = expr {
                set_string(t, "expr", e);
            }
        }
    }
    let new = doc.to_string();
    parse_sweep(&new).map_err(|e| e.to_string())?;
    Ok(new)
}

/// `text` without the path at `index` of `[output]`'s `sensitivities`, and
/// without its step (T3249); the rest of both lists stays as written. With
/// the last path the keys that need one go too. `None` when there is no such
/// path.
pub fn without_sensitivity(text: &str, index: usize) -> Option<String> {
    let mut doc: DocumentMut = text.parse().ok()?;
    let output = doc.get_mut("output")?.as_table_mut()?;
    let paths = output.get_mut("sensitivities")?.as_array_mut()?;
    if index >= paths.len() {
        return None;
    }
    if paths.len() == 1 {
        for key in ["sensitivities", "sensitivity_steps", "sensitivity_tol"] {
            output.remove(key);
        }
        return Some(doc.to_string());
    }
    remove_item(paths, index);
    if let Some(steps) = output
        .get_mut("sensitivity_steps")
        .and_then(Item::as_array_mut)
        .filter(|s| index < s.len())
    {
        remove_item(steps, index);
    }
    Some(doc.to_string())
}

/// Removes an item of a list; the one that becomes the first takes the space
/// before the old first.
fn remove_item(list: &mut toml_edit::Array, index: usize) {
    let gone = list.remove(index);
    if index == 0
        && let (Some(space), Some(first)) = (gone.decor().prefix().cloned(), list.get_mut(0))
        && !first
            .decor()
            .prefix()
            .and_then(toml_edit::RawString::as_str)
            .is_some_and(|p| p.contains('#'))
    {
        first.decor_mut().set_prefix(space);
    }
}

/// The smallest single edit that turns `old` into `new` (their common
/// start and end left alone), in LSP positions (UTF-16 columns); `None`
/// when they are equal.
pub fn minimal_edit(old: &str, new: &str) -> Option<TextEdit> {
    if old == new {
        return None;
    }
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((i, _), _)| i);
    let (o, n) = (&old[prefix..], &new[prefix..]);
    let suffix = o
        .chars()
        .rev()
        .zip(n.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    Some(TextEdit {
        range: Range::new(position(old, prefix), position(old, old.len() - suffix)),
        new_text: new[prefix..new.len() - suffix].to_string(),
    })
}

/// The LSP position of byte `offset` of `text` (lines end at `\n`).
fn position(text: &str, offset: usize) -> Position {
    let before = &text[..offset];
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let col: usize = before[start..].chars().map(char::len_utf16).sum();
    Position::new(line as u32, col as u32)
}

fn toml_value(v: &Value) -> Result<toml_edit::Value, String> {
    Ok(match v {
        Value::String(s) => s.as_str().into(),
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i.into(),
            None => n.as_f64().ok_or("a number out of range")?.into(),
        },
        Value::Array(a) => {
            let mut arr = toml_edit::Array::new();
            for x in a {
                arr.push(toml_value(x)?);
            }
            toml_edit::Value::Array(arr)
        }
        _ => return Err("a value must be a string, number, boolean or array".to_string()),
    })
}

/// The step an added sensitivity path gets beside paths with steps of their
/// own: the default step of a value within 1 (`geomsens::default_step`).
pub const ADDED_STEP: f64 = 1e-4;

/// T2608: after `[output]` `sensitivities` of `text` became `paths` in
/// `doc`: `sensitivity_steps`, if there, keeps each path's own step
/// ([`ADDED_STEP`] for a new path), and without paths it goes with
/// `sensitivity_tol`, since the parser takes neither alone.
fn follow_paths(doc: &mut DocumentMut, text: &str, paths: &Value) {
    let Some(t) = doc.get_mut("output").and_then(Item::as_table_mut) else {
        return;
    };
    let new: Vec<&str> = paths
        .as_array()
        .map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).collect());
    if new.is_empty() {
        t.remove("sensitivity_steps");
        t.remove("sensitivity_tol");
        return;
    }
    let Ok(old) = parse_sweep(text) else { return };
    let steps = &old.sensitivity_control.steps;
    if steps.is_empty() || old.sensitivities == new {
        return;
    }
    let step = |p: &&str| {
        let at = old.sensitivities.iter().position(|o| o == p);
        number(at.map_or(ADDED_STEP, |k| steps[k]))
    };
    let list: toml_edit::Array = new.iter().map(step).collect();
    if let Some(v) = t.get_mut("sensitivity_steps").and_then(Item::as_value_mut) {
        let decor = v.decor().clone();
        *v = toml_edit::Value::Array(list);
        *v.decor_mut() = decor;
    }
}

/// A number as a hand edit writes it: an integer when it is one.
fn number(x: f64) -> toml_edit::Value {
    if x.fract() == 0.0 && x.abs() < 9.0e15 {
        (x as i64).into()
    } else {
        x.into()
    }
}

fn set_values(t: &mut Table, values: &ValuesForm) {
    let mut put = |k: &str, v: toml_edit::Value| {
        t.insert(k, Item::Value(v));
    };
    match values {
        ValuesForm::List { values } => {
            let arr: toml_edit::Array = values.iter().map(|&x| number(x)).collect();
            put("values", toml_edit::Value::Array(arr));
        }
        ValuesForm::Count { start, stop, count } => {
            put("start", number(*start));
            put("stop", number(*stop));
            put("count", (*count).into());
        }
        ValuesForm::Step { start, stop, step } => {
            put("start", number(*start));
            put("stop", number(*stop));
            put("step", number(*step));
        }
        ValuesForm::Bounds { start, stop } => {
            put("start", number(*start));
            put("stop", number(*stop));
        }
    }
}

fn set_string(t: &mut Table, key: &str, s: &str) {
    set_in(t, key, s.into());
}

/// Set `key` of `t`, keeping its own spacing and comment when it is there.
fn set_in(t: &mut Table, key: &str, v: toml_edit::Value) {
    match t.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            let decor = old.decor().clone();
            *old = v;
            *old.decor_mut() = decor;
        }
        None => {
            t.insert(key, Item::Value(v));
        }
    }
}

fn tables<'d>(doc: &'d mut DocumentMut, name: &str) -> Option<&'d mut ArrayOfTables> {
    doc.get_mut(name).and_then(Item::as_array_of_tables_mut)
}

fn nth_table<'d>(
    doc: &'d mut DocumentMut,
    name: &str,
    index: usize,
) -> Result<&'d mut Table, String> {
    tables(doc, name)
        .and_then(|a| a.get_mut(index))
        .ok_or_else(|| format!("no {name} {index}"))
}

/// Append a table to the array `name`, printed right after its last
/// table (or at the end of the file for the first one).
fn add_table(doc: &mut DocumentMut, name: &str, fill: impl FnOnce(&mut Table)) {
    let mut t = Table::new();
    fill(&mut t);
    match tables(doc, name) {
        Some(a) if !a.is_empty() => {
            let last = a.iter().filter_map(Table::position).max();
            if let Some(p) = last {
                t.set_position(Some(p));
            }
            a.push(t);
        }
        _ => {
            let mut a = ArrayOfTables::new();
            a.push(t);
            doc.insert(name, Item::ArrayOfTables(a));
        }
    }
}

fn remove_table(doc: &mut DocumentMut, name: &str, index: usize) -> Result<(), String> {
    let a = tables(doc, name).filter(|a| index < a.len());
    let a = a.ok_or_else(|| format!("no {name} {index}"))?;
    a.remove(index);
    if a.is_empty() {
        doc.remove(name);
    }
    Ok(())
}

/// Move table `from` of the array `name` to place `to`: the tables keep
/// their text, and their places in the file are dealt out again in the
/// new order.
fn move_table(doc: &mut DocumentMut, name: &str, from: usize, to: usize) -> Result<(), String> {
    let a = tables(doc, name).ok_or_else(|| format!("no {name} {from}"))?;
    if from >= a.len() || to >= a.len() {
        return Err(format!("no {name} {}", from.max(to)));
    }
    let mut list: Vec<Table> = a.iter().cloned().collect();
    let places: Vec<Option<isize>> = list.iter().map(Table::position).collect();
    let t = list.remove(from);
    list.insert(to, t);
    for (t, p) in list.iter_mut().zip(places) {
        t.set_position(p);
    }
    a.clear();
    for t in list {
        a.push(t);
    }
    Ok(())
}
