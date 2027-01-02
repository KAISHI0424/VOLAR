//! T4049: the mark on `Sref` and `Bref` that belong to half the wing or to
//! other units ([`volar_geom::reference_size::ReferenceDoubt`]), and T4050:
//! its quick fix, the model's own values. T4051: the mark on a reference point
//! far from the model.

use std::ops::Range;
use std::path::Path;

use lsp_types::{CodeAction, Diagnostic, DiagnosticSeverity, TextEdit, Uri};
use volar_geom::reference_size::ReferenceDoubt;
use volar_io::avl::AvlFile;

use crate::bare_sections::quick_fix;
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
        let marks: Vec<Diagnostic> = places.map(|at| line.mark(text, &at, &note)).collect();
        marks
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

/// A fix for each doubt on the area and the span, and one for both halves, where the line of `Sref` is
/// among the lines `first..=last` (from 0) of the `.avl` editor `text`. It
/// changes those numbers only, to six digits.
#[must_use]
pub fn reference_fixes(
    text: &str,
    uri: &Uri,
    path: &Path,
    (first, last): (u32, u32),
    published: &[Diagnostic],
) -> Vec<CodeAction> {
    let Some(line) = Values::with(text, "Sref") else {
        return Vec::new();
    };
    let row = line.number as u32 - 1;
    if !(first..=last).contains(&row) {
        return Vec::new();
    }
    let bytes = load_bytes(text, Some(path));
    let dir = path.parent().unwrap_or(Path::new(""));
    let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, dir) else {
        return Vec::new();
    };
    let mut doubts = ReferenceDoubt::of(&file, dir);
    doubts.retain(|d| !matches!(d, ReferenceDoubt::Far { .. }));
    let fix = |doubts: &[ReferenceDoubt]| {
        let notes: Vec<String> = doubts.iter().map(ToString::to_string).collect();
        let values = doubts.iter().flat_map(|d| corrected(d, file.header.cref));
        let values: Vec<(&str, f64, Range<usize>)> = values
            .map(|(name, x)| Some((name, volar_io::text::six_digits(x), line.place(name)?)))
            .collect::<Option<_>>()?;
        let (start, end) = (values.first()?.2.start, values.last()?.2.end);
        // One edit from the first number to the last one, with what stands
        // between them.
        let (mut new, mut at) = (String::new(), start);
        for (_, x, place) in &values {
            new += &line.text[at..place.start];
            new += &x.to_string();
            at = place.end;
        }
        let range = line.mark(text, &(start..end), "").range;
        let mine = |d: &&Diagnostic| d.range.start.line == row && notes.contains(&d.message);
        let fixed = published.iter().filter(mine).cloned().collect();
        let list = values.iter().map(|(name, x, _)| format!("{name} to {x}"));
        let title = format!("Set {}", volar_io::run::read::listed(list));
        Some(quick_fix(title, uri, fixed, TextEdit::new(range, new)))
    };
    let both = (doubts.len() > 1).then_some(&doubts[..]);
    let each = doubts.iter().map(std::slice::from_ref);
    both.into_iter().chain(each).filter_map(fix).collect()
}
