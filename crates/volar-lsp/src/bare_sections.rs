//! The quick fix of the note on a section without an airfoil among cambered
//! ones (T3631, T3636): the airfoil of the section beside it. And that of the
//! warning on one that takes outline points an earlier surface left (T3646):
//! the flat plate it stands for.

use std::path::Path;

use lsp_types::{
    CodeAction, CodeActionKind, Diagnostic, Position, Range, TextEdit, Uri, WorkspaceEdit,
};
use volar_geom::bare_sections::BareSections;
use volar_geom::input::thickness_leftover_warnings;

use crate::diagnostics::load_bytes;
use crate::layout::{Data, LineRole, Role, lsp_lines, roles};

/// A fix for each such section whose numbers are on lines `first..=last` (from
/// 0) of the `.avl` editor `text`: below them the `NACA`, `AFILE` or `AIRFOIL`
/// lines, as they are written, of the nearest section before it that has an
/// airfoil, or after it where none before it has.
#[must_use]
pub fn bare_fixes(
    text: &str,
    uri: &Uri,
    path: &Path,
    (first, last): (u32, u32),
    published: &[Diagnostic],
) -> Vec<CodeAction> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let bytes = load_bytes(text, Some(path));
    let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, dir) else {
        return Vec::new();
    };
    let all = BareSections::of(&file, dir);
    if all.is_empty() {
        return Vec::new();
    }
    let rows = roles(text);
    let raw = lsp_lines(text);
    let fix = |note: &BareSections, line: usize| -> Option<CodeAction> {
        let sections = &file.surfaces[note.surface].sections;
        let k = sections.iter().position(|s| s.line == line)?;
        let (before, after) = (sections[..k].iter().rev(), &sections[k + 1..]);
        let from = before.chain(after).find(|s| s.airfoil.is_some())?;
        let (word, lines) = airfoil_lines(&rows, from.line)?;
        let lines: Vec<&str> = lines.iter().map(|&n| raw[n - 1]).collect();
        let mine = |d: &&Diagnostic| {
            d.range.start.line as usize == line - 1 && d.message == note.to_string()
        };
        let title = format!("Copy the {word} of the section at line {}", from.line);
        let fixed = published.iter().filter(mine).cloned().collect();
        Some(quick_fix(title, uri, fixed, below(text, line, &lines)))
    };
    let here = |line: &usize| (first..=last).contains(&(*line as u32 - 1));
    (all.iter())
        .flat_map(|note| note.lines.iter().map(move |&line| (note, line)))
        .filter(|(_, line)| here(line))
        .filter_map(|(note, line)| fix(note, line))
        .collect()
}

/// A fix for each of those sections that takes the outline points an earlier
/// surface left ([`thickness_leftover_warnings`], T3646): `NACA 0000` below its
/// numbers, whose outline is the flat plate that the forces take there anyway.
#[must_use]
pub fn leftover_fixes(
    text: &str,
    uri: &Uri,
    path: &Path,
    (first, last): (u32, u32),
    published: &[Diagnostic],
) -> Vec<CodeAction> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let bytes = load_bytes(text, Some(path));
    let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, dir) else {
        return Vec::new();
    };
    let warnings = thickness_leftover_warnings(&file, dir).into_iter();
    warnings
        .filter(|w| (first..=last).contains(&(w.line as u32 - 1)))
        .map(|w| {
            let mine = |d: &&Diagnostic| {
                d.range.start.line as usize == w.line - 1 && d.message == w.message
            };
            quick_fix(
                "Write NACA 0000, the flat plate the forces take here".to_string(),
                uri,
                published.iter().filter(mine).cloned().collect(),
                below(text, w.line, &["NACA", "0000"]),
            )
        })
        .collect()
}

pub(crate) fn quick_fix(
    title: String,
    uri: &Uri,
    fixed: Vec<Diagnostic>,
    edit: TextEdit,
) -> CodeAction {
    quick_fixes(title, uri, fixed, vec![edit])
}

/// The same with several edits of the one file.
pub(crate) fn quick_fixes(
    title: String,
    uri: &Uri,
    fixed: Vec<Diagnostic>,
    edits: Vec<TextEdit>,
) -> CodeAction {
    CodeAction {
        title,
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: Some(fixed),
        edit: Some(WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), edits)).collect()),
            ..WorkspaceEdit::default()
        }),
        ..CodeAction::default()
    }
}

/// `lines` put below the `line` (from 1) of `text`, which may end the file.
pub(crate) fn below(text: &str, line: usize, lines: &[&str]) -> TextEdit {
    let raw = lsp_lines(text);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let new = format!("{}{end}", lines.join(end));
    let (at, new) = match raw.get(line) {
        Some(_) => (Position::new(line as u32, 0), new),
        None => (
            Position::new(line as u32 - 1, raw[line - 1].encode_utf16().count() as u32),
            format!("{end}{new}"),
        ),
    };
    TextEdit::new(Range::new(at, at), new)
}

/// The keyword and the lines (from 1) of the airfoil that AVL takes for the
/// section with its numbers on line `section`: its last one.
fn airfoil_lines(rows: &[LineRole<'_>], section: usize) -> Option<(&'static str, Vec<usize>)> {
    let own = rows.iter().skip_while(|r| r.line.number <= section);
    let own: Vec<&LineRole<'_>> = own
        .take_while(|r| !matches!(r.role, Role::Keyword("SECT" | "SURF" | "BODY")))
        .collect();
    let word = |r: &LineRole<'_>| match r.role {
        Role::Keyword("NACA") => Some("NACA section"),
        Role::Keyword("AFIL") => Some("AFILE"),
        Role::Keyword("AIRF") => Some("AIRFOIL points"),
        _ => None,
    };
    let at = own.iter().rposition(|r| word(r).is_some())?;
    let data = own[at + 1..].iter().take_while(|r| {
        matches!(
            r.role,
            Role::FileName | Role::Data(Data::Naca | Data::AirfoilPoint)
        )
    });
    let lines = std::iter::once(&own[at]).chain(data);
    Some((word(own[at])?, lines.map(|r| r.line.number).collect()))
}
