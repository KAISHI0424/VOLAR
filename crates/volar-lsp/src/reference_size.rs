//! T4049: the mark on `Sref` and `Bref` that belong to half the wing or to
//! other units ([`volar_geom::reference_size::ReferenceDoubt`]), and T4050:
//! its quick fix, the model's own values. T4051: the mark on a reference point
//! far from the model.

use std::ops::Range;
use std::path::Path;

use lsp_types::{CodeAction, Diagnostic, DiagnosticSeverity, TextEdit, Uri};
use volar_geom::reference_size::{ReferenceDoubt, point_in_units};
use volar_io::avl::AvlFile;

use crate::bare_sections::quick_fixes;
use crate::diagnostics::{diagnostic, load_bytes};
use crate::layout::{Data, Role, roles};

/// The `Sref Cref Bref` or the `Xref Yref Zref` line of a file.
struct Values<'a> {
    /// The names of its numbers.
    names: [&'static str; 3],
    /// The line's number (from 1), its text and the column it starts at.
    number: usize,
    text: &'a str,
    column: usize,
    /// The bytes of each number that is there.
    places: Vec<Range<usize>>,
}

impl<'a> Values<'a> {
    /// The line that holds the value `name`.
    fn with(text: &'a str, name: &str) -> Option<Self> {
        let lines = [
            (Data::RefDims, ["Sref", "Cref", "Bref"]),
            (Data::RefPoint, ["Xref", "Yref", "Zref"]),
        ];
        let (data, names) = (lines.into_iter()).find(|(_, names)| names.contains(&name))?;
        let rows = roles(text);
        let row = rows.iter().find(|r| r.role == Role::Data(data))?;
        let line = row.line.text;
        let mut places = Vec::new();
        let mut at = 0;
        for part in line.split(|c: char| c.is_ascii_whitespace() || c == ',') {
            if !part.is_empty() {
                places.push(at..at + part.len());
            }
            at += part.len() + 1;
        }
        Some(Self {
            names,
            number: row.line.number,
            text: line,
            column: row.line.column,
            places,
        })
    }

    /// The bytes of a value.
    fn place(&self, name: &str) -> Option<Range<usize>> {
        let k = self.names.iter().position(|n| *n == name)?;
        self.places.get(k).cloned()
    }

    /// `note` on the bytes `at` of the line in the editor `text`.
    fn mark(&self, text: &str, at: &Range<usize>, note: &str) -> Diagnostic {
        let column = self.column + self.text[..at.start].chars().count();
        let info = DiagnosticSeverity::INFORMATION;
        let mut d = diagnostic(text, self.number, column, info, note);
        let long = self.text[at.clone()].encode_utf16().count() as u32;
        d.range.end.character = d.range.start.character + long;
        d
    }
}

/// `volar check`'s note on each value that it is about.
pub(crate) fn reference_doubts(text: &str, file: &AvlFile, dir: &Path) -> Vec<Diagnostic> {
    let marks = |doubt: &ReferenceDoubt| {
        let Some(line) = Values::with(text, doubt.values()[0]) else {
            return Vec::new();
        };
        let note = doubt.to_string();
        let places = doubt.values().iter().filter_map(|name| line.place(name));
        let section = match doubt {
            ReferenceDoubt::Far { .. } => "a-reference-point-far-outside",
            _ => "a-reference-size-of-half-the-wing-or-in-other-units",
        };
        let marks = places.map(|at| line.mark(text, &at, &note));
        crate::diagnostics::explained(section, marks)
    };
    let doubts = ReferenceDoubt::of(file, dir);
    doubts.iter().flat_map(marks).collect()
}

/// The values that take a doubt away. In other units the chord goes along,
/// unless it already is one of the model's.
fn corrected(doubt: &ReferenceDoubt, cref: f64) -> Vec<(&'static str, f64)> {
    match *doubt {
        ReferenceDoubt::HalfSpan { span, .. } => vec![("Bref", span)],
        ReferenceDoubt::HalfArea { area, .. } => vec![("Sref", area)],
        ReferenceDoubt::Scaled {
            model: [area, span],
            factor,
            ..
        } => {
            let off = |chord: f64| {
                let r = chord / (area / span);
                r.max(1.0 / r)
            };
            let chord = cref / factor;
            let chord = (cref > 0.0 && off(chord) < off(cref)).then_some(("Cref", chord));
            let own = [Some(("Sref", area)), chord, Some(("Bref", span))];
            own.into_iter().flatten().collect()
        }
        // Where it should be is not known.
        ReferenceDoubt::Far { .. } => Vec::new(),
    }
}

/// `values` of one line, in its order, to six digits: the values as written
/// and one edit, from the first number to the last one, with what stands
/// between them. None where a number is missing.
fn edit(text: &str, values: &[(&'static str, f64)]) -> Option<(Vec<String>, TextEdit)> {
    let line = Values::with(text, values.first()?.0)?;
    let places = (values.iter().map(|(name, _)| line.place(name))).collect::<Option<Vec<_>>>()?;
    let (start, end) = (places.first()?.start, places.last()?.end);
    let (mut new, mut at, mut said) = (String::new(), start, Vec::new());
    for ((name, x), place) in values.iter().zip(places) {
        let x = volar_io::text::six_digits(*x).to_string();
        new += &line.text[at..place.start];
        new += &x;
        at = place.end;
        said.push(format!("{name} to {x}"));
    }
    let range = line.mark(text, &(start..end), "").range;
    Some((said, TextEdit::new(range, new)))
}

/// A fix for each doubt on the area and the span, and one for both halves,
/// where a line that it changes is among the lines `first..=last` (from 0) of
/// the `.avl` editor `text`. It changes those numbers only.
#[must_use]
pub fn reference_fixes(
    text: &str,
    uri: &Uri,
    path: &Path,
    (first, last): (u32, u32),
    published: &[Diagnostic],
) -> Vec<CodeAction> {
    let bytes = load_bytes(text, Some(path));
    let dir = path.parent().unwrap_or(Path::new(""));
    let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, dir) else {
        return Vec::new();
    };
    let doubts = ReferenceDoubt::of(&file, dir);
    let (points, doubts): (Vec<_>, Vec<_>) =
        (doubts.into_iter()).partition(|d| matches!(d, ReferenceDoubt::Far { .. }));
    let fix = |doubts: &[ReferenceDoubt]| {
        let values = doubts.iter().flat_map(|d| corrected(d, file.header.cref));
        let point = match doubts {
            [ReferenceDoubt::Scaled { factor, .. }] => point_in_units(&file, dir, *factor),
            _ => None,
        };
        // Its zeros stay as they are written.
        let point = ["Xref", "Yref", "Zref"]
            .into_iter()
            .zip(point.unwrap_or_default());
        let point: Vec<_> = point.filter(|(_, x)| *x != 0.0).collect();
        let (mut said, size) = edit(text, &values.collect::<Vec<_>>())?;
        let mut edits = vec![size];
        let mut mine: Vec<&ReferenceDoubt> = doubts.iter().collect();
        if let Some((more, place)) = edit(text, &point) {
            said.extend(more);
            edits.push(place);
            mine.extend(&points);
        }
        let here = |e: &TextEdit| (first..=last).contains(&e.range.start.line);
        if !edits.iter().any(here) {
            return None;
        }
        let notes: Vec<String> = mine.iter().map(ToString::to_string).collect();
        let fixed = published.iter().filter(|d| notes.contains(&d.message));
        let title = format!("Set {}", volar_io::run::read::listed(said.into_iter()));
        Some(quick_fixes(title, uri, fixed.cloned().collect(), edits))
    };
    let both = (doubts.len() > 1).then_some(&doubts[..]);
    let each = doubts.iter().map(std::slice::from_ref);
    both.into_iter().chain(each).filter_map(fix).collect()
}
