//! Hover help and column hints for `.mass` files (T515).
//!
//! Lines are sorted as AVL's `MASGET` sorts them (see `volar_io::mass`): a
//! `#` or `!` in column 1 is a comment; `*` and `+` lines set multipliers
//! and adders; a line with `=` whose key holds `Lunit`, `Munit`, `Tunit`,
//! `g` or `rho` (first match in that order) sets that value; any other line
//! is a table row `mass x y z Ixx Iyy Izz Ixy Ixz Iyz`, with text after `!`
//! as its label. The column order is the one AVL's code reads (its user
//! guide lists Ixz before Ixy, a known typo).

use lsp_types::{
    Hover, HoverContents, InlayHint, InlayHintKind, InlayHintLabel, InlayHintTooltip,
    MarkupContent, MarkupKind, Position, Range,
};
use volar_math::Portable;

use crate::hover::utf16_column;
use crate::layout::{Column, lsp_lines};

const MU: &str = "Munit";
const LU: &str = "Lunit";
const IU: &str = "Munit Lunit^2";

/// The table columns, in AVL's reading order.
pub const MASS_TABLE: [Column; 10] = [
    Column {
        name: "mass",
        meaning: "the item's mass",
        unit: MU,
    },
    Column {
        name: "x",
        meaning: "x of the item's own CG (same axes and origin as the .avl file)",
        unit: LU,
    },
    Column {
        name: "y",
        meaning: "y of the item's own CG",
        unit: LU,
    },
    Column {
        name: "z",
        meaning: "z of the item's own CG",
        unit: LU,
    },
    Column {
        name: "Ixx",
        meaning: "moment of inertia int (y^2 + z^2) dm about the item's own CG [optional, default 0]",
        unit: IU,
    },
    Column {
        name: "Iyy",
        meaning: "moment of inertia int (x^2 + z^2) dm about the item's own CG [optional, default 0]",
        unit: IU,
    },
    Column {
        name: "Izz",
        meaning: "moment of inertia int (x^2 + y^2) dm about the item's own CG [optional, default 0]",
        unit: IU,
    },
    Column {
        name: "Ixy",
        meaning: "product of inertia int x y dm about the item's own CG [optional, default 0]",
        unit: IU,
    },
    Column {
        name: "Ixz",
        meaning: "product of inertia int x z dm about the item's own CG [optional, default 0]",
        unit: IU,
    },
    Column {
        name: "Iyz",
        meaning: "product of inertia int y z dm about the item's own CG [optional, default 0]",
        unit: IU,
    },
];

/// What a `.mass` line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MassRole {
    Comment,
    /// `*`: multipliers for the table columns of the rows that follow.
    Multipliers,
    /// `+`: adders for the table columns of the rows that follow.
    Adders,
    /// `name = value unit`; the parameter's name (`"Lunit"`, ..., `"rho"`).
    Parameter(&'static str),
    Row,
}

/// `text` (a file's, or a line of it) as AVL reads it: AVL's limits count
/// bytes, one for each letter of a file in Latin-1, which the caller says
/// with [`volar_io::text::with_latin1_widths`] (T3196).
fn parsed(text: &str) -> volar_io::mass::MassFile {
    volar_io::mass::parse_mass_bytes(&volar_io::text::text_bytes(text))
}

/// The role of one line, as AVL's `MASGET` decides it.
pub fn mass_role(line: &str) -> MassRole {
    match line.chars().next() {
        Some('#' | '!') => return MassRole::Comment,
        Some('*') => return MassRole::Multipliers,
        Some('+') => return MassRole::Adders,
        _ => {}
    }
    if let Some(eq) = line.find('=').filter(|&eq| eq > 0) {
        let key = &line[..eq];
        for name in ["Lunit", "Munit", "Tunit", "g", "rho"] {
            if key.contains(name) {
                return MassRole::Parameter(name);
            }
        }
    }
    MassRole::Row
}

/// A number field: 0-based character range in the line, and its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Num {
    start: usize,
    end: usize,
}

/// The leading number fields of `line` from character `from`, before any
/// `!` and character `limit` (AVL reads no further), up to `max`, stopping
/// at the first field that is not a number.
fn numbers(line: &str, from: usize, limit: usize, max: usize) -> Vec<Num> {
    let chars: Vec<char> = line.chars().collect();
    let stop = chars
        .iter()
        .position(|&c| c == '!')
        .unwrap_or(chars.len())
        .min(limit);
    let mut out = Vec::new();
    let mut i = from.min(stop);
    while i < stop && out.len() < max {
        if matches!(chars[i], ' ' | '\t' | ',') {
            i += 1;
            continue;
        }
        let s = i;
        while i < stop && !matches!(chars[i], ' ' | '\t' | ',') {
            i += 1;
        }
        let word: String = chars[s..i].iter().collect();
        let ok = word.replace(['d', 'D'], "e").parse::<f64>().is_ok()
            && !word.contains(['n', 'N', 'i', 'I']);
        if !ok {
            break;
        }
        out.push(Num { start: s, end: i });
    }
    out
}

/// The number fields of a line with their column index.
fn columns_of(line: &str) -> Vec<(usize, Num)> {
    match mass_role(line) {
        MassRole::Row => numbers(line, 0, 128, 10).into_iter().enumerate().collect(),
        MassRole::Multipliers | MassRole::Adders => {
            numbers(line, 1, 80, 10).into_iter().enumerate().collect()
        }
        _ => Vec::new(),
    }
}

fn parameter_doc(name: &str) -> &'static str {
    match name {
        "Lunit" => {
            "**Lunit** - the length unit: its size and name (`Lunit = 0.0254 m` for inches). Scales the table and all lengths and areas of the .avl file; 1 Lunit if absent."
        }
        "Munit" => {
            "**Munit** - the mass unit: its size and name (`Munit = 0.001 kg` for grams); 1 Munit if absent."
        }
        "Tunit" => {
            "**Tunit** - the time unit: its size and name (`Tunit = 1.0 s`); 1 Tunit if absent."
        }
        "g" => {
            "**g** - gravitational acceleration, the default for trim, in the units above; 1.0 if absent. (AVL takes any line with a lowercase g before the = as this one.)"
        }
        _ => "**rho** - air density, the default for trim, in the units above; 1.0 if absent.",
    }
}

/// Markdown for column `i` of a row, a multiplier line or an adder line.
pub fn mass_column_markdown(role: MassRole, i: usize) -> Option<String> {
    let c = MASS_TABLE.get(i)?;
    Some(match role {
        MassRole::Row => format!(
            "**{}** ({}) - {}\n\nmass table, column {}",
            c.name,
            c.unit,
            c.meaning,
            i + 1
        ),
        MassRole::Multipliers => format!(
            "**{}** multiplier - applied to the {} column of every row after this line (until the next * line)",
            c.name, c.name
        ),
        MassRole::Adders => format!(
            "**{}** adder ({}) - added to the {} column of every row after this line (until the next + line)",
            c.name, c.unit, c.name
        ),
        _ => return None,
    })
}

fn markup(value: String) -> MarkupContent {
    MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    }
}

/// The hover at `pos` in a `.mass` document.
pub fn mass_hover(text: &str, pos: Position) -> Option<Hover> {
    let lines = lsp_lines(text);
    let line = *lines.get(pos.line as usize)?;
    let chars: Vec<char> = line.chars().collect();
    let mut units = 0u32;
    let col = chars
        .iter()
        .position(|c| {
            units += c.len_utf16() as u32;
            units > pos.character
        })
        .unwrap_or(chars.len());
    let range = |s: usize, e: usize| {
        Some(Range::new(
            Position::new(pos.line, utf16_column(line, s)),
            Position::new(pos.line, utf16_column(line, e)),
        ))
    };
    let role = mass_role(line);
    if let MassRole::Parameter(name) = role {
        let eq = chars.iter().position(|&c| c == '=')?;
        let first = chars.iter().position(|c| !c.is_whitespace())?;
        if col < first || col >= chars.len() {
            return None;
        }
        // T2449: on the value, the value as AVL reads it.
        if col > eq {
            let start = eq + 1 + chars[eq + 1..].iter().position(|c| !c.is_whitespace())?;
            if col < start {
                return None;
            }
            return Some(Hover {
                contents: HoverContents::Markup(markup(parameter_value_words(text, name, line))),
                range: range(start, chars.len()),
            });
        }
        let mut doc = parameter_doc(name).to_string();
        // T2411: on the unit lines, the units AVL derives from them.
        if matches!(name, "Lunit" | "Munit" | "Tunit") {
            doc.push_str(&derived_units_markdown(text));
        }
        return Some(Hover {
            contents: HoverContents::Markup(markup(doc)),
            range: range(first, eq + 1),
        });
    }
    if role == MassRole::Comment {
        return None;
    }
    // T2441: on a row's `!` label, the item as AVL keeps it.
    if role == MassRole::Row
        && let Some(bang) = chars.iter().position(|&c| c == '!')
        && col >= bang
        && col < chars.len()
    {
        let file = parsed(text);
        let item = file
            .items
            .iter()
            .find(|i| i.line == pos.line as usize + 1)?;
        let n = short_number;
        // T2517: scaled by the Lunit and Munit values, as MASGET keeps it.
        let (um, ul) = (file.mass_unit.value, file.length_unit.value);
        let [x, y, z] = item.xyz.map(|v| v * ul);
        let [ixx, iyy, izz, ixy, ixz, iyz] = item.inertia.map(|v| v * um * ul * ul);
        let (m, l) = (&file.mass_unit.unit, &file.length_unit.unit);
        let label = item.label.as_deref().map_or("", str::trim);
        return Some(Hover {
            contents: HoverContents::Markup(markup(format!(
                "**{label}**: mass {} {m} at x {}, y {}, z {} {l}; Ixx {}, Iyy {}, Izz {}, Ixy {}, Ixz {}, Iyz {} {m}-{l}^2 (after the `*` and `+` lines)",
                n(item.mass * um),
                n(x),
                n(y),
                n(z),
                n(ixx),
                n(iyy),
                n(izz),
                n(ixy),
                n(ixz),
                n(iyz)
            ))),
            range: range(bang, chars.len()),
        });
    }
    let (i, n) = columns_of(line)
        .into_iter()
        .find(|(_, n)| n.start <= col && col < n.end)?;
    let mut doc = mass_column_markdown(role, i)?;
    // T2516: on a row of a file with non-SI unit names, the number in SI
    // units after the `*` and `+` lines.
    if role == MassRole::Row {
        doc.push_str(&row_si_words(text, pos.line as usize + 1, i));
    }
    // T2455: on a `*` or `+` line, the rows it applies to.
    if matches!(role, MassRole::Multipliers | MassRole::Adders) {
        doc.push_str(&rows_applied(text, pos.line as usize, role));
        // T2520: and what the first of them keeps in this column.
        if let Some(&first) = rows_after(text, pos.line as usize, role).first() {
            doc.push_str(&kept_value_words(text, first, i));
        }
    }
    Some(Hover {
        contents: HoverContents::Markup(markup(doc)),
        range: range(n.start, n.end),
    })
}

/// T2455: the words naming the rows a `*` or `+` line on 0-based line
/// `at` applies to: the items after it, up to the next line of its kind.
fn rows_applied(text: &str, at: usize, role: MassRole) -> String {
    let rows = rows_after(text, at, role);
    let kind = if role == MassRole::Multipliers {
        '*'
    } else {
        '+'
    };
    match rows.as_slice() {
        [] => format!("\n\nNo row follows before the next {kind} line."),
        [one] => format!("\n\nApplies to the row on line {one}."),
        [first, .., last] => format!(
            "\n\nApplies to {} rows, on lines {first} to {last}.",
            rows.len()
        ),
    }
}

/// T2520: " Line 32 (wing) keeps mass 11008.7 kg." for
/// column `i` of the row on 1-based line `line`: its value after the `*`
/// and `+` lines, scaled by Munit and Lunit as MASGET keeps it.
fn kept_value_words(text: &str, line: usize, i: usize) -> String {
    let file = parsed(text);
    let Some(item) = file.items.iter().find(|it| it.line == line) else {
        return String::new();
    };
    let (m, l) = (&file.mass_unit.unit, &file.length_unit.unit);
    let (um, ul) = (file.mass_unit.value, file.length_unit.value);
    let (value, unit) = match i {
        0 => (item.mass * um, m.clone()),
        1..=3 => (item.xyz[i - 1] * ul, l.clone()),
        _ => (item.inertia[i - 4] * um * ul * ul, format!("{m}-{l}^2")),
    };
    let label = item
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(String::new, |s| format!(" ({s})"));
    format!(
        " Line {line}{label} keeps {} {} {unit}.",
        MASS_TABLE[i].name,
        short_number(value)
    )
    .replace(" .", ".")
}

/// T2457: at the end of each `*` and `+` line in `range`, how many rows it
/// applies to ("9 rows", "1 row", "no rows"), as on the hover.
pub fn mass_factor_hints(text: &str, range: Range) -> Vec<InlayHint> {
    lsp_lines(text)
        .iter()
        .enumerate()
        .filter(|(k, _)| (range.start.line..=range.end.line).contains(&(*k as u32)))
        .filter_map(|(k, line)| {
            let role = mass_role(line);
            if !matches!(role, MassRole::Multipliers | MassRole::Adders) {
                return None;
            }
            let label = match rows_after(text, k, role).len() {
                0 => "no rows".to_string(),
                1 => "1 row".to_string(),
                n => format!("{n} rows"),
            };
            Some(InlayHint {
                position: Position::new(k as u32, line.encode_utf16().count() as u32),
                label: InlayHintLabel::String(label),
                kind: None,
                text_edits: None,
                tooltip: None,
                padding_left: Some(true),
                padding_right: None,
                data: None,
            })
        })
        .collect()
}

/// The 1-based lines of the rows a `*` or `+` line on 0-based line `at`
/// applies to: the items after it, up to the next line of its kind.
fn rows_after(text: &str, at: usize, role: MassRole) -> Vec<usize> {
    let lines = lsp_lines(text);
    let next = lines
        .iter()
        .enumerate()
        .skip(at + 1)
        .find(|(_, l)| mass_role(l) == role)
        .map_or(usize::MAX, |(k, _)| k);
    let file = parsed(text);
    file.items
        .iter()
        .map(|i| i.line)
        .filter(|&l| l > at + 1 && l <= next)
        .collect()
}

/// T2513: the size in SI units of a unit name AVL does not know but
/// people write in `.mass` files: (name, SI unit, factor). Exact by
/// definition (the slug from the pound, g0 and the foot).
const NON_SI_UNITS: [(&str, &str, f64); 10] = [
    ("ft", "m", 0.3048),
    ("in", "m", 0.0254),
    ("cm", "m", 0.01),
    ("mm", "m", 0.001),
    ("km", "m", 1000.0),
    ("slug", "kg", 0.45359237 * 9.80665 / 0.3048),
    ("lb", "kg", 0.45359237),
    ("lbm", "kg", 0.45359237),
    ("g", "kg", 0.001),
    ("min", "s", 60.0),
];

/// T2516: the size in `si` of one `unit` (1 when `unit` is `si`), from
/// [`NON_SI_UNITS`].
fn si_factor(unit: &str, si: &str) -> Option<f64> {
    if unit == si {
        return Some(1.0);
    }
    NON_SI_UNITS
        .iter()
        .find(|(u, s, _)| *u == unit && *s == si)
        .map(|&(_, _, f)| f)
}

/// T2525: the size in SI units of one `length^l mass^m time^t` in the
/// file's named units (the Lunit, Munit and Tunit names, not their
/// values), when every name it needs is known (ft, in, slug, lb, min, ...) and at
/// least one of them is not SI already; `None` otherwise.
pub fn named_si_scale(file: &volar_io::mass::MassFile, l: i32, m: i32, t: i32) -> Option<f64> {
    let parts = [
        (&file.length_unit.unit, "m", l),
        (&file.mass_unit.unit, "kg", m),
        (&file.time_unit.unit, "s", t),
    ];
    let mut scale = 1.0;
    let mut non_si = false;
    for (name, si, e) in parts {
        if e == 0 {
            continue;
        }
        scale *= si_factor(name, si)?.powi(e);
        non_si |= name.as_str() != si;
    }
    non_si.then_some(scale)
}

/// T2516: for column `i` of the row on 1-based line `line`, when its unit
/// names are not all SI but all known: "In SI units, after the `*` and
/// `+` lines: 0.36576 m" (the value MASGET keeps, times the factors).
fn row_si_words(text: &str, line: usize, i: usize) -> String {
    let file = parsed(text);
    let Some(item) = file.items.iter().find(|it| it.line == line) else {
        return String::new();
    };
    let (m, l) = (&file.mass_unit.unit, &file.length_unit.unit);
    let (um, ul) = (file.mass_unit.value, file.length_unit.value);
    let (value, si, factor, si_names) = match i {
        0 => (item.mass * um, "kg", si_factor(m, "kg"), m == "kg"),
        1..=3 => (item.xyz[i - 1] * ul, "m", si_factor(l, "m"), l == "m"),
        _ => (
            item.inertia[i - 4] * um * ul * ul,
            "kg-m^2",
            si_factor(m, "kg")
                .zip(si_factor(l, "m"))
                .map(|(a, b)| a * b * b),
            m == "kg" && l == "m",
        ),
    };
    match factor {
        Some(f) if !si_names => format!(
            "\n\nIn SI units, after the `*` and `+` lines: {} {si}",
            short_number(value * f)
        ),
        _ => String::new(),
    }
}

/// T2513: at the end of each `Lunit`, `Munit` or `Tunit` line inside
/// `range` whose unit name is a common non-SI one (ft, in, slug, lb, min, ...), the value in SI
/// units ("= 0.3048 m"). AVL itself uses the name only as a label.
pub fn mass_unit_si_hints(text: &str, range: Range) -> Vec<InlayHint> {
    let mut out = Vec::new();
    for (row, line) in lsp_lines(text).into_iter().enumerate() {
        let Some((name, _)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if !["Lunit", "Munit", "Tunit"].contains(&name) {
            continue;
        }
        let own = parsed(line);
        let q = match name {
            "Lunit" => own.length_unit,
            "Munit" => own.mass_unit,
            _ => own.time_unit,
        };
        let Some(&(unit, si, factor)) = NON_SI_UNITS.iter().find(|(u, _, _)| *u == q.unit) else {
            continue;
        };
        let wanted_si = match name {
            "Lunit" => "m",
            "Munit" => "kg",
            _ => "s",
        };
        if si != wanted_si {
            continue;
        }
        let pos = Position::new(row as u32, utf16_column(line, line.trim_end().len()));
        if pos < range.start || pos >= range.end {
            continue;
        }
        let value = short_number(q.value * factor);
        out.push(InlayHint {
            position: pos,
            label: InlayHintLabel::String(format!("= {value} {si}")),
            kind: None,
            text_edits: None,
            tooltip: Some(InlayHintTooltip::String(format!(
                "1 {unit} = {} {si}. AVL 3.52 uses the unit name only as a label.",
                short_number(factor)
            ))),
            padding_left: Some(true),
            padding_right: None,
            data: None,
        });
    }
    out
}

/// T2531: at the end of each `g` and `rho` line inside `range`, the value
/// in SI units when the file's unit names are non-SI ones
/// ([`named_si_scale`]): "= 9.80846 m/s^2", "= 1.22555 kg/m^3".
pub fn mass_g_rho_si_hints(text: &str, range: Range) -> Vec<InlayHint> {
    let file = parsed(text);
    let mut out = Vec::new();
    for (row, line) in lsp_lines(text).into_iter().enumerate() {
        let MassRole::Parameter(name) = mass_role(line) else {
            continue;
        };
        let own = parsed(line);
        let (q, scale, si) = match name {
            "g" => (own.gravity, named_si_scale(&file, 1, 0, -2), "m/s^2"),
            "rho" => (own.density, named_si_scale(&file, -3, 1, 0), "kg/m^3"),
            _ => continue,
        };
        let Some(scale) = scale else {
            continue;
        };
        let pos = Position::new(row as u32, utf16_column(line, line.trim_end().len()));
        if pos < range.start || pos >= range.end {
            continue;
        }
        out.push(InlayHint {
            position: pos,
            label: InlayHintLabel::String(format!("= {} {si}", short_number(q.value * scale))),
            kind: None,
            text_edits: None,
            tooltip: Some(InlayHintTooltip::String(
                "In SI units, from the file's Lunit, Munit and Tunit names.".to_string(),
            )),
            padding_left: Some(true),
            padding_right: None,
            data: None,
        });
    }
    out
}

/// Column hints before each number of the table rows and the `*` and `+`
/// lines whose position lies in `range`.
pub fn mass_inlay_hints(text: &str, range: Range) -> Vec<InlayHint> {
    let mut out = Vec::new();
    for (row, line) in lsp_lines(text).into_iter().enumerate() {
        let role = mass_role(line);
        for (i, n) in columns_of(line) {
            let pos = Position::new(row as u32, utf16_column(line, n.start));
            if pos < range.start || pos >= range.end {
                continue;
            }
            out.push(InlayHint {
                position: pos,
                label: InlayHintLabel::String(format!("{}:", MASS_TABLE[i].name)),
                kind: Some(InlayHintKind::PARAMETER),
                text_edits: None,
                tooltip: mass_column_markdown(role, i)
                    .map(|m| InlayHintTooltip::MarkupContent(markup(m))),
                padding_left: None,
                padding_right: Some(true),
                data: None,
            });
        }
    }
    out
}

/// T2409: a hint at the end of the last mass row: the total mass and CG
/// in the file's named units ("total 1.2 kg, CG x 0.3 y 0 z 0.1 m"), as
/// AVL's MASGET sums them ([`volar_io::mass::MassFile::properties`]), with
/// the inertia about the CG as tooltip. None when the file has no rows or
/// their masses sum to zero, or the row's end is outside `range`.
pub fn mass_total_hint(text: &str, range: Range) -> Option<InlayHint> {
    let file = parsed(text);
    let last = file.items.last()?;
    let p = file.properties()?;
    let lines = lsp_lines(text);
    let line = *lines.get(last.line - 1)?;
    let pos = Position::new((last.line - 1) as u32, line.encode_utf16().count() as u32);
    if pos < range.start || pos >= range.end {
        return None;
    }
    let n = |x: f64| short_number(x);
    let (m, l) = (&file.mass_unit.unit, &file.length_unit.unit);
    let [x, y, z] = p.cg;
    let [ixx, iyy, izz, ixy, ixz, iyz] = p.inertia;
    let items = file.items.len();
    // T2523: in SI units too when the names are known non-SI ones.
    let si = match (si_factor(m, "kg"), si_factor(l, "m")) {
        (Some(fm), Some(fl)) if !(m == "kg" && l == "m") => format!(
            " In SI units: {} kg, CG x {} y {} z {} m; Ixx {}, Iyy {}, Izz {} kg-m^2.",
            n(p.mass * fm),
            n(x * fl),
            n(y * fl),
            n(z * fl),
            n(ixx * fm * fl * fl),
            n(iyy * fm * fl * fl),
            n(izz * fm * fl * fl)
        ),
        _ => String::new(),
    };
    Some(InlayHint {
        position: pos,
        label: InlayHintLabel::String(format!(
            "total {} {m}, CG x {} y {} z {} {l}",
            n(p.mass),
            n(x),
            n(y),
            n(z)
        )),
        kind: None,
        text_edits: None,
        tooltip: Some(InlayHintTooltip::String(format!(
            "{items} mass item{}. About the CG, in {m}-{l}^2: Ixx {}, Iyy {}, Izz {}, Ixy {}, Ixz {}, Iyz {}.{si}",
            if items == 1 { "" } else { "s" },
            n(ixx),
            n(iyy),
            n(izz),
            n(ixy),
            n(ixz),
            n(iyz)
        ))),
        padding_left: Some(true),
        padding_right: None,
        data: None,
    })
}

/// T3216: `h` with `words` after its tooltip's text.
pub fn with_words(mut h: InlayHint, words: Option<&str>) -> InlayHint {
    if let (Some(words), Some(InlayHintTooltip::String(tip))) = (words, &mut h.tooltip) {
        tip.push(' ');
        tip.push_str(words);
    }
    h
}

/// T3216: the apparent mass of the air around the model `avl` (its bytes
/// `model`) and its inertia about the model's origin, in the units of the
/// mass file `text` and at its density, as `volar mass --apparent --json`
/// gives them: AVL adds them to the airplane's own for the modes. None for a
/// model AVL refuses.
pub fn apparent_words(text: &str, avl: &std::path::Path, model: &[u8]) -> Option<String> {
    let mass = parsed(text);
    let dir = avl.parent().unwrap_or(std::path::Path::new(""));
    let file = volar_geom::input::load_avl_bytes(model, dir).ok()?;
    let latin1 = volar_io::text::decode(model).latin1;
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, dir, latin1).ok()?;
    let a = volar_geom::apparent::apparent_mass(&mesh, mass.length_unit.value);
    let n = |x: f64| short_number(x * mass.density.value);
    let (m, l) = (&mass.mass_unit.unit, &mass.length_unit.unit);
    let (p, i) = (&a.mass, &a.inertia);
    Some(format!(
        "The air around {} adds (for the modes) an apparent mass, in {m}, of mxx {}, myy {}, \
         mzz {}, and about the model's origin, in {m}-{l}^2, Ixx {}, Iyy {}, Izz {}.",
        avl.file_name()?.to_string_lossy(),
        n(p[0][0]),
        n(p[1][1]),
        n(p[2][2]),
        n(i[0][0]),
        n(i[1][1]),
        n(i[2][2])
    ))
}

/// T2449: the words for a parameter line's value: `1 Lunit = 0.3048 m`
/// for a unit line, `g = 9.81 m/s^2` with the unit AVL gives g or rho
/// from the file's unit names, and a note when another line of the file
/// sets the value AVL keeps.
fn parameter_value_words(text: &str, name: &str, line: &str) -> String {
    let file = parsed(text);
    let own = parsed(line);
    let pick = |f: &volar_io::mass::MassFile| match name {
        "Lunit" => f.length_unit.clone(),
        "Munit" => f.mass_unit.clone(),
        "Tunit" => f.time_unit.clone(),
        "g" => f.gravity.clone(),
        _ => f.density.clone(),
    };
    let (kept, here) = (pick(&file), pick(&own));
    let (l, m, t) = (
        &file.length_unit.unit,
        &file.mass_unit.unit,
        &file.time_unit.unit,
    );
    let say = |q: &volar_io::mass::Quantity| match name {
        "Lunit" | "Munit" | "Tunit" => format!("1 {name} = {} {}", short_number(q.value), q.unit),
        "g" => format!("g = {} {l}/{t}^2", short_number(q.value)),
        _ => format!("rho = {} {m}/{l}^3", short_number(q.value)),
    };
    let mut s = format!("**{}**", say(&here));
    if kept != here {
        s.push_str(&format!(
            "\n\nAVL keeps another line's value: {}.",
            say(&kept)
        ));
    }
    s
}

/// T2452: quick fixes for the parameter lines between lines `first` and
/// `last` (0-based) that set a parameter again: each removes the earlier
/// line, whose value AVL drops.
pub fn mass_repeat_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    (first, last): (u32, u32),
) -> Vec<lsp_types::CodeAction> {
    let file = parsed(text);
    let lines = lsp_lines(text);
    let mut out = Vec::new();
    for w in &file.warnings {
        let Some((name, before)) = w
            .message
            .split_once(" is set again (before on line ")
            .and_then(|(name, r)| Some((name, r.split_once(')')?.0.parse::<usize>().ok()?)))
        else {
            continue;
        };
        let row = w.line as u32 - 1;
        if row < first || row > last || before == 0 || before > lines.len() {
            continue;
        }
        let start = Position::new(before as u32 - 1, 0);
        let end = if before < lines.len() {
            Position::new(before as u32, 0)
        } else {
            Position::new(
                before as u32 - 1,
                lines[before - 1].encode_utf16().count() as u32,
            )
        };
        out.push(lsp_types::CodeAction {
            title: format!("Remove line {before}, whose {name} AVL drops"),
            kind: Some(lsp_types::CodeActionKind::QUICKFIX),
            edit: Some(lsp_types::WorkspaceEdit {
                changes: Some(
                    std::iter::once((
                        uri.clone(),
                        vec![lsp_types::TextEdit::new(
                            Range::new(start, end),
                            String::new(),
                        )],
                    ))
                    .collect(),
                ),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    out
}

/// T2446: quick fixes for the rows between lines `first` and `last`
/// (0-based) that give only 1 to 3 of mass, x, y, z: each writes the
/// zeros AVL reads in their place after the last number, before any
/// `!` label, so the row says what AVL does with it.
pub fn mass_pad_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    (first, last): (u32, u32),
) -> Vec<lsp_types::CodeAction> {
    let file = parsed(text);
    let lines = lsp_lines(text);
    let mut out = Vec::new();
    for w in &file.warnings {
        let Some(given) = w
            .message
            .strip_prefix("only ")
            .and_then(|m| m.strip_suffix(" of mass, x, y, z given: the rest are 0, as in AVL"))
            .and_then(|n| n.parse::<usize>().ok())
        else {
            continue;
        };
        let row = w.line as u32 - 1;
        if row < first || row > last {
            continue;
        }
        let Some(line) = lines.get(row as usize) else {
            continue;
        };
        let body = line.find('!').map_or(*line, |k| &line[..k]);
        let end = body.trim_end().encode_utf16().count() as u32;
        let at = Position::new(row, end);
        let zeros = " 0".repeat(4 - given);
        out.push(lsp_types::CodeAction {
            title: format!("Write the {} zero(s) AVL reads here", 4 - given),
            kind: Some(lsp_types::CodeActionKind::QUICKFIX),
            edit: Some(lsp_types::WorkspaceEdit {
                changes: Some(
                    std::iter::once((
                        uri.clone(),
                        vec![lsp_types::TextEdit::new(Range::new(at, at), zeros)],
                    ))
                    .collect(),
                ),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    out
}

/// T2444: completion while a line holds only letters up to the cursor:
/// the parameter lines AVL reads (`Lunit`, `Munit`, `Tunit`, `g`, `rho`,
/// in its order) that no line of the file sets yet, each inserting
/// `NAME = ` over the letters typed, with its hover words.
pub fn mass_completion(text: &str, pos: Position) -> Vec<lsp_types::CompletionItem> {
    let lines = lsp_lines(text);
    let Some(line) = lines.get(pos.line as usize) else {
        return Vec::new();
    };
    let units: Vec<u16> = line.encode_utf16().take(pos.character as usize).collect();
    let typed = String::from_utf16_lossy(&units);
    // T2534: after a unit line's number, the unit names.
    if let Some(items) = unit_name_completion(&typed, pos) {
        return items;
    }
    if !typed.chars().all(|c| c.is_ascii_alphabetic()) {
        return Vec::new();
    }
    let set: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(k, _)| *k != pos.line as usize)
        .filter_map(|(_, l)| match mass_role(l) {
            MassRole::Parameter(name) => Some(name),
            _ => None,
        })
        .collect();
    let range = Range::new(Position::new(pos.line, 0), pos);
    ["Lunit", "Munit", "Tunit", "g", "rho"]
        .into_iter()
        .filter(|n| !set.contains(n))
        .enumerate()
        .map(|(k, name)| lsp_types::CompletionItem {
            label: name.to_string(),
            kind: Some(lsp_types::CompletionItemKind::PROPERTY),
            documentation: Some(lsp_types::Documentation::MarkupContent(markup(
                parameter_doc(name).to_string(),
            ))),
            sort_text: Some(format!("{k}")),
            filter_text: Some(name.to_string()),
            text_edit: Some(lsp_types::CompletionTextEdit::Edit(lsp_types::TextEdit {
                range,
                new_text: format!("{name} = "),
            })),
            ..Default::default()
        })
        .collect()
}

/// T2536: a unit line whose value is the SI size of the non-SI unit it
/// names (`Lunit = 0.3048 ft`), within 1e-3: 0-based row, the line's
/// name, unit name, that size and the SI unit.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitMixup {
    /// 0-based line.
    pub row: u32,
    /// `Lunit`, `Munit` or `Tunit`.
    pub name: &'static str,
    /// The unit name on the line (`ft`).
    pub unit: &'static str,
    /// Its size in SI units (0.3048).
    pub factor: f64,
    /// The SI unit (`m`).
    pub si: &'static str,
}

/// T3863: quick fixes for a `g` or `rho` that no line of a file with named
/// units sets ([`volar_io::mass::MassFile::not_set`]), when their note is
/// between lines `first` and `last`: a line after the last parameter's with
/// the earth's gravity or the air's density at sea level in the file's units.
/// None for a unit whose size isn't known.
pub fn not_set_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    (first, last): (u32, u32),
) -> Vec<lsp_types::CodeAction> {
    let row = first_parameter(text).saturating_sub(1) as u32;
    let lines = lsp_lines(text);
    let is_parameter = |line: &&str| matches!(mass_role(line), MassRole::Parameter(_));
    let Some(at) = lines.iter().rposition(is_parameter) else {
        return Vec::new();
    };
    if row < first || row > last {
        return Vec::new();
    }
    let file = parsed(text);
    let length = si_factor(&file.length_unit.unit, "m");
    let mass = si_factor(&file.mass_unit.unit, "kg");
    let time = si_factor(&file.time_unit.unit, "s");
    let end = Position::new(at as u32, utf16_column(lines[at], lines[at].len()));
    let line_end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let units = file.derived_units();
    (file.not_set().into_iter())
        .filter_map(|(name, _)| {
            let (value, unit, of) = if name == "g" {
                let one = length? / time?.powi(2);
                (
                    9.80665 / one,
                    &units.acceleration.unit,
                    "the earth's gravity",
                )
            } else {
                let one = mass? / length?.powi(3);
                (1.225 / one, &units.density.unit, "air at sea level")
            };
            let line = format!("{name} = {} {unit}", short_number(value));
            Some(lsp_types::CodeAction {
                title: format!("Write {line} ({of})"),
                kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                edit: Some(lsp_types::WorkspaceEdit {
                    changes: Some(
                        std::iter::once((
                            uri.clone(),
                            vec![lsp_types::TextEdit::new(
                                Range::new(end, end),
                                format!("{line_end}{line}"),
                            )],
                        ))
                        .collect(),
                    ),
                    ..Default::default()
                }),
                ..Default::default()
            })
        })
        .collect()
}

/// T3858: the 1-based line of the file's first `name = value`; 0 for none.
pub fn first_parameter(text: &str) -> usize {
    (lsp_lines(text).into_iter())
        .position(|line| matches!(mass_role(line), MassRole::Parameter(_)))
        .map_or(0, |row| row + 1)
}

/// T2536: every [`UnitMixup`] of the file.
pub fn unit_mixups(text: &str) -> Vec<UnitMixup> {
    let mut out = Vec::new();
    for (row, line) in lsp_lines(text).into_iter().enumerate() {
        let MassRole::Parameter(name) = mass_role(line) else {
            continue;
        };
        let own = parsed(line);
        let (q, si) = match name {
            "Lunit" => (own.length_unit, "m"),
            "Munit" => (own.mass_unit, "kg"),
            "Tunit" => (own.time_unit, "s"),
            _ => continue,
        };
        if let Some(&(unit, _, factor)) = NON_SI_UNITS
            .iter()
            .find(|(u, s, _)| *u == q.unit && *s == si)
            && (q.value - factor).abs() <= 1e-3 * factor
        {
            out.push(UnitMixup {
                row: row as u32,
                name,
                unit,
                factor,
                si,
            });
        }
    }
    out
}

/// T2536: the diagnostic's words for a [`UnitMixup`].
pub fn unit_mixup_message(m: &UnitMixup) -> String {
    let f = short_number(m.factor);
    format!(
        "{} = {f} {} makes one unit {f} {} ({} {}); if the file is in {}, write 1 {} or {f} {}.",
        m.name,
        m.unit,
        m.unit,
        short_number(m.factor * m.factor),
        m.si,
        m.unit,
        m.unit,
        m.si
    )
}

/// T2536: quick fixes for the [`UnitMixup`]s between lines `first` and
/// `last`: write `1 ft` or `0.3048 m` in place of the value and unit.
pub fn unit_mixup_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    (first, last): (u32, u32),
) -> Vec<lsp_types::CodeAction> {
    let lines = lsp_lines(text);
    let mut out = Vec::new();
    for m in unit_mixups(text) {
        if m.row < first || m.row > last {
            continue;
        }
        let line = lines[m.row as usize];
        let Some(eq) = line.find('=') else { continue };
        let start = eq + 1 + (line[eq + 1..].len() - line[eq + 1..].trim_start().len());
        let range = Range::new(
            Position::new(m.row, utf16_column(line, start)),
            Position::new(m.row, utf16_column(line, line.trim_end().len())),
        );
        for new in [
            format!("1 {}", m.unit),
            format!("{} {}", short_number(m.factor), m.si),
        ] {
            out.push(lsp_types::CodeAction {
                title: format!("Write {} = {new}", m.name),
                kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                edit: Some(lsp_types::WorkspaceEdit {
                    changes: Some(
                        std::iter::once((uri.clone(), vec![lsp_types::TextEdit::new(range, new)]))
                            .collect(),
                    ),
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
    }
    out
}

/// T2534: on an `Lunit`, `Munit` or `Tunit` line whose text up to the
/// cursor (`typed`) is `NAME = number ` and then only letters, the unit
/// names of that kind with a known SI size (the SI name first), each
/// replacing those letters, with its size as detail.
fn unit_name_completion(typed: &str, pos: Position) -> Option<Vec<lsp_types::CompletionItem>> {
    let (name, rest) = typed.split_once('=')?;
    let si = match name.trim() {
        "Lunit" => "m",
        "Munit" => "kg",
        "Tunit" => "s",
        _ => return None,
    };
    let rest = rest.trim_start();
    let number_end = rest.find(char::is_whitespace)?;
    rest[..number_end].parse::<f64>().ok()?;
    let letters = rest[number_end..].trim_start();
    if !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let start = pos.character - letters.encode_utf16().count() as u32;
    let range = Range::new(Position::new(pos.line, start), pos);
    let names = std::iter::once((si, 1.0)).chain(
        NON_SI_UNITS
            .iter()
            .filter(|(u, s, _)| *s == si && *u != "lbm")
            .map(|&(u, _, f)| (u, f)),
    );
    Some(
        names
            .enumerate()
            .map(|(k, (unit, factor))| lsp_types::CompletionItem {
                label: unit.to_string(),
                kind: Some(lsp_types::CompletionItemKind::UNIT),
                detail: Some(if unit == si {
                    format!("SI ({si})")
                } else {
                    format!("1 {unit} = {} {si}", short_number(factor))
                }),
                sort_text: Some(format!("{k:02}")),
                filter_text: Some(unit.to_string()),
                text_edit: Some(lsp_types::CompletionTextEdit::Edit(lsp_types::TextEdit {
                    range,
                    new_text: unit.to_string(),
                })),
                ..Default::default()
            })
            .collect(),
    )
}

/// T2487: the range of the label (trimmed, after the `!`) of the row at
/// `pos` when the cursor is on it, for prepareRename.
pub fn mass_label_range(text: &str, pos: Position) -> Option<Range> {
    let lines = lsp_lines(text);
    let line = *lines.get(pos.line as usize)?;
    let (s, e) = label_span(line)?;
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    (mass_role(line) == MassRole::Row && col(s) <= pos.character && pos.character <= col(e)).then(
        || {
            Range::new(
                Position::new(pos.line, col(s)),
                Position::new(pos.line, col(e)),
            )
        },
    )
}

/// T2487: rename the row label at `pos` on every row with the same label.
/// Refused (Err) for an empty name. `Ok(None)` off a label.
pub fn mass_label_rename(
    text: &str,
    uri: &lsp_types::Uri,
    pos: Position,
    new_name: &str,
) -> Result<Option<lsp_types::WorkspaceEdit>, String> {
    let Some(at) = mass_label_range(text, pos) else {
        return Ok(None);
    };
    if new_name.trim().is_empty() {
        return Err("a label needs some text after the `!`".to_string());
    }
    let lines = lsp_lines(text);
    let label = {
        let l = lines[at.start.line as usize];
        let (s, e) = label_span(l).unwrap_or((0, 0));
        &l[s..e]
    };
    let edits: Vec<lsp_types::TextEdit> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| mass_role(l) == MassRole::Row)
        .filter_map(|(k, l)| {
            let (s, e) = label_span(l)?;
            (&l[s..e] == label).then(|| {
                let col = |b: usize| l[..b].encode_utf16().count() as u32;
                lsp_types::TextEdit::new(
                    Range::new(
                        Position::new(k as u32, col(s)),
                        Position::new(k as u32, col(e)),
                    ),
                    new_name.trim().to_string(),
                )
            })
        })
        .collect();
    Ok(Some(lsp_types::WorkspaceEdit {
        changes: Some(std::iter::once((uri.clone(), edits)).collect()),
        ..Default::default()
    }))
}

/// The byte span of a row's label: the text after its `!`, trimmed.
fn label_span(line: &str) -> Option<(usize, usize)> {
    let bang = line.find('!')?;
    let rest = &line[bang + 1..];
    let s = bang + 1 + (rest.len() - rest.trim_start().len());
    let e = bang + 1 + rest.trim_end().len();
    (s < e).then_some((s, e))
}

/// T2485: document highlights. On a row's `!` label: the labels of every
/// row with the same label (trimmed). On a `*` or `+` line: the line
/// itself (as a write) and the rows it applies to (as reads).
pub fn mass_highlights(text: &str, pos: Position) -> Vec<lsp_types::DocumentHighlight> {
    use lsp_types::{DocumentHighlight, DocumentHighlightKind};
    let lines = lsp_lines(text);
    let at = pos.line as usize;
    let Some(line) = lines.get(at) else {
        return Vec::new();
    };
    let whole = |k: usize, kind| DocumentHighlight {
        range: Range::new(
            Position::new(k as u32, 0),
            Position::new(k as u32, lines[k].encode_utf16().count() as u32),
        ),
        kind: Some(kind),
    };
    let role = mass_role(line);
    if matches!(role, MassRole::Multipliers | MassRole::Adders) {
        return std::iter::once(whole(at, DocumentHighlightKind::WRITE))
            .chain(
                rows_after(text, at, role)
                    .into_iter()
                    .map(|l| whole(l - 1, DocumentHighlightKind::READ)),
            )
            .collect();
    }
    if role != MassRole::Row {
        return Vec::new();
    }
    let Some(bang) = line.find('!') else {
        return Vec::new();
    };
    if pos.character < line[..bang].encode_utf16().count() as u32 {
        return Vec::new();
    }
    let label = line[bang + 1..].trim();
    if label.is_empty() {
        return Vec::new();
    }
    parsed(text)
        .items
        .iter()
        .filter(|i| i.label.as_deref().map(str::trim) == Some(label))
        .filter_map(|i| {
            let l = lines.get(i.line - 1)?;
            let b = l.find('!')?;
            Some(DocumentHighlight {
                range: Range::new(
                    Position::new(i.line as u32 - 1, l[..b].encode_utf16().count() as u32),
                    Position::new(i.line as u32 - 1, l.encode_utf16().count() as u32),
                ),
                kind: Some(DocumentHighlightKind::TEXT),
            })
        })
        .collect()
}

/// T2464: Find All References on a `*` or `+` line: the rows it applies
/// to (whole lines), after the line itself when `include_declaration`.
pub fn mass_references(
    text: &str,
    uri: &lsp_types::Uri,
    pos: Position,
    include_declaration: bool,
) -> Vec<lsp_types::Location> {
    let lines = lsp_lines(text);
    let at = pos.line as usize;
    let Some(line) = lines.get(at) else {
        return Vec::new();
    };
    let role = mass_role(line);
    if !matches!(role, MassRole::Multipliers | MassRole::Adders) {
        return Vec::new();
    }
    let whole = |k: usize| {
        let end = lines[k].encode_utf16().count() as u32;
        lsp_types::Location::new(
            uri.clone(),
            Range::new(Position::new(k as u32, 0), Position::new(k as u32, end)),
        )
    };
    let rows = rows_after(text, at, role).into_iter().map(|l| whole(l - 1));
    include_declaration
        .then(|| whole(at))
        .into_iter()
        .chain(rows)
        .collect()
}

/// T2462: Go to Definition on a table row: the `*` line and the `+`
/// line that apply to it (the last of each kind above it), in file order.
/// None on other lines and on rows nothing applies to.
pub fn mass_definition(
    text: &str,
    uri: &lsp_types::Uri,
    pos: Position,
) -> Option<lsp_types::GotoDefinitionResponse> {
    let lines = lsp_lines(text);
    let at = pos.line as usize;
    if mass_role(lines.get(at)?) != MassRole::Row {
        return None;
    }
    let file = parsed(text);
    file.items.iter().find(|i| i.line == at + 1)?;
    let mut found: Vec<usize> = [MassRole::Multipliers, MassRole::Adders]
        .into_iter()
        .filter_map(|role| (0..at).rev().find(|&k| mass_role(lines[k]) == role))
        .collect();
    if found.is_empty() {
        return None;
    }
    found.sort_unstable();
    Some(lsp_types::GotoDefinitionResponse::Array(
        found
            .into_iter()
            .map(|k| {
                let end = lines[k].encode_utf16().count() as u32;
                lsp_types::Location::new(
                    uri.clone(),
                    Range::new(Position::new(k as u32, 0), Position::new(k as u32, end)),
                )
            })
            .collect(),
    ))
}

/// T2459: folding ranges of a `.mass` file: each run of two or more
/// comment lines (`#` or `!` in column 1), and each `*` line with the
/// rows it applies to, up to its last row. (`+` blocks can cross `*`
/// blocks, so they get none.)
pub fn mass_folding(text: &str) -> Vec<lsp_types::FoldingRange> {
    let lines = lsp_lines(text);
    let mut out = Vec::new();
    let mut k = 0;
    while k < lines.len() {
        if matches!(lines[k].chars().next(), Some('#' | '!')) {
            let start = k;
            while k + 1 < lines.len() && matches!(lines[k + 1].chars().next(), Some('#' | '!')) {
                k += 1;
            }
            if k > start {
                out.push(lsp_types::FoldingRange {
                    start_line: start as u32,
                    end_line: k as u32,
                    kind: Some(lsp_types::FoldingRangeKind::Comment),
                    ..Default::default()
                });
            }
        } else if mass_role(lines[k]) == MassRole::Multipliers
            && let Some(&last) = rows_after(text, k, MassRole::Multipliers).last()
        {
            out.push(lsp_types::FoldingRange {
                start_line: k as u32,
                end_line: last as u32 - 1,
                ..Default::default()
            });
        }
        k += 1;
    }
    out.sort_by_key(|f| (f.start_line, f.end_line));
    out
}

/// T2439: the Outline of a `.mass` file: each parameter line AVL reads
/// (`Lunit`, `Munit`, `Tunit`, `g`, `rho`; detail the text after its `=`)
/// and each table row AVL keeps ([`volar_io::mass::parse_mass`], after the
/// `*` and `+` lines), named by its `!` label or else "line N", with its
/// mass and location as detail, in file order.
#[allow(deprecated)] // DocumentSymbol::deprecated must still be given.
pub fn mass_symbols(text: &str) -> Vec<lsp_types::DocumentSymbol> {
    use lsp_types::{DocumentSymbol, SymbolKind};
    let lines = lsp_lines(text);
    let whole = |row: usize| {
        let l = lines.get(row).copied().unwrap_or("");
        Range::new(
            Position::new(row as u32, 0),
            Position::new(row as u32, l.encode_utf16().count() as u32),
        )
    };
    let symbol = |name: String, detail: String, kind, row: usize| DocumentSymbol {
        name,
        detail: Some(detail),
        kind,
        tags: None,
        deprecated: None,
        range: whole(row),
        selection_range: whole(row),
        children: None,
    };
    let mut out: Vec<(usize, DocumentSymbol)> = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        if let MassRole::Parameter(name) = mass_role(line) {
            let value = line.split_once('=').map_or("", |(_, v)| v);
            let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
            out.push((
                row,
                symbol(name.to_string(), value, SymbolKind::CONSTANT, row),
            ));
        }
    }
    let file = parsed(text);
    for item in &file.items {
        let row = item.line - 1;
        let name = item
            .label
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map_or_else(|| format!("line {}", item.line), str::to_string);
        // T2519: scaled by Munit and Lunit and named, as the label hover.
        let (um, ul) = (file.mass_unit.value, file.length_unit.value);
        let (m, l) = (&file.mass_unit.unit, &file.length_unit.unit);
        let [x, y, z] = item.xyz.map(|v| v * ul);
        let detail = format!(
            "{} {m} at ({}, {}, {}) {l}",
            short_number(item.mass * um),
            short_number(x),
            short_number(y),
            short_number(z)
        );
        out.push((row, symbol(name, detail, SymbolKind::OBJECT, row)));
    }
    out.sort_by_key(|(row, _)| *row);
    out.into_iter().map(|(_, s)| s).collect()
}

/// T2411: the units AVL's UNITSET derives from the file's `Lunit`,
/// `Munit` and `Tunit` ([`volar_io::mass::MassFile::derived_units`]), as a
/// markdown list after a blank line.
fn derived_units_markdown(text: &str) -> String {
    let d = parsed(text).derived_units();
    let mut s = String::from("\n\nUnits AVL derives from this file's Lunit, Munit and Tunit:");
    for (what, q) in [
        ("force", &d.force),
        ("area", &d.area),
        ("velocity", &d.velocity),
        ("acceleration", &d.acceleration),
        ("inertia", &d.inertia),
        ("density", &d.density),
    ] {
        s.push_str(&format!(
            "\n- {what}: {} `{}`",
            short_number(q.value),
            q.unit
        ));
    }
    s
}

/// A number to 6 significant digits, without trailing zeros ("1234.57",
/// "0.3", "0", "1.5e-7"); exponent form below 1e-4 or from 1e9.
pub fn short_number(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { "0".into() } else { x.to_string() };
    }
    let a = x.abs();
    if !(1e-4..1e9).contains(&a) {
        let s = format!("{x:.5e}");
        let (mant, exp) = s.split_once('e').unwrap_or((&s, "0"));
        let mant = mant.trim_end_matches('0').trim_end_matches('.');
        return format!("{mant}e{exp}");
    }
    let digits = (5 - a.plog10().floor() as i32).max(0) as usize;
    let s = format!("{x:.digits$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    if s == "-0" { "0".into() } else { s }
}
