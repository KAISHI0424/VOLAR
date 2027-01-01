//! T3821: the quick fixes of the warnings on geometry at one place, which
//! makes the influence matrix singular: two surfaces of one component
//! (T3820), a surface on its own image (T3820, T285) and two sections of a
//! surface with strips between them (T3819).

use std::path::Path;

use lsp_types::{
    CodeAction, CodeActionKind, Diagnostic, Position, Range, TextEdit, Uri, WorkspaceEdit,
};
use volar_geom::input::load_avl_bytes;
use volar_io::Warning;
use volar_io::avl::{AvlFile, Surface};

use crate::diagnostics::load_bytes;
use crate::layout::{Data, LineRole, Role, fields, lsp_lines, roles};

/// A fix for each such warning on lines `first..=last` (from 0) of the `.avl`
/// editor `text`: a `COMPONENT` of its own for the second of two surfaces, no
/// `YDUPLICATE` for a surface whose image lies on itself, and one `SECTION`
/// less where two in a row say the same.
#[must_use]
pub fn place_fixes(
    text: &str,
    uri: &Uri,
    path: &Path,
    (first, last): (u32, u32),
    published: &[Diagnostic],
) -> Vec<CodeAction> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let Ok(file) = load_avl_bytes(&load_bytes(text, Some(path)), dir) else {
        return Vec::new();
    };
    let rows = roles(text);
    let mut out: Vec<CodeAction> = Vec::new();
    let here = |w: &&Warning| (first..=last).contains(&(w.line as u32 - 1));
    for w in file.warnings.iter().filter(here) {
        let own = |s: &&Surface| s.line == w.line;
        let surface = file.surfaces.iter().find(own);
        let made = if w
            .message
            .contains("a COMPONENT of its own makes it solvable")
        {
            surface.map(|s| own_component(text, &rows, &file, s))
        } else if w.message.contains("needs no YDUPLICATE") {
            surface.and_then(|s| without_image(&rows, s))
        } else if w.message.contains("lie at one place in y and z") {
            doubled_section(&rows, &file, w.line)
        } else {
            None
        };
        let Some((title, edits)) = made else { continue };
        let mine =
            |d: &&Diagnostic| d.range.start.line as usize == w.line - 1 && d.message == w.message;
        let fixed = published.iter().filter(mine).cloned();
        // One component of its own answers the warnings of all its pairs.
        if let Some(a) = out.iter_mut().find(|a| a.title == title) {
            a.diagnostics.get_or_insert_default().extend(fixed);
            continue;
        }
        out.push(CodeAction {
            title,
            kind: Some(CodeActionKind::QUICKFIX),
            diagnostics: Some(fixed.collect()),
            edit: Some(WorkspaceEdit {
                changes: Some(std::iter::once((uri.clone(), edits)).collect()),
                ..WorkspaceEdit::default()
            }),
            ..CodeAction::default()
        });
    }
    out
}

type Made = (String, Vec<TextEdit>);

/// The significant lines of surface `s` after its `Nchordwise` line and
/// before its first section.
fn head<'a, 'b>(rows: &'b [LineRole<'a>], s: &Surface) -> &'b [LineRole<'a>] {
    let from = rows.partition_point(|r| r.line.number <= s.line);
    let ends = |r: &LineRole<'_>| matches!(r.role, Role::Keyword("SECT" | "SURF" | "BODY"));
    let to = rows[from..].iter().position(ends);
    &rows[from..to.map_or(rows.len(), |n| from + n)]
}

/// Surface `s` with a `COMPONENT` that no other surface of `file` has or
/// takes by its place in it.
fn own_component(text: &str, rows: &[LineRole<'_>], file: &AvlFile, s: &Surface) -> Made {
    let all = volar_geom::strips::avl_surfaces(file);
    let most = all.iter().map(|a| a.component).max().unwrap_or(0);
    let free = i64::from(most).max(all.len() as i64) + 1;
    let title = format!("Give '{}' the COMPONENT {free} of its own", s.name);
    (title, vec![component_edit(text, rows, s, free)])
}

/// Surface `s` with `COMPONENT` `to`: its number changed, or the lines put
/// below its `Nchordwise` line.
pub(crate) fn component_edit(text: &str, rows: &[LineRole<'_>], s: &Surface, to: i64) -> TextEdit {
    let number = head(rows, s)
        .iter()
        .rev()
        .find(|r| r.role == Role::Data(Data::Component))
        .and_then(|r| fields(&r.line).into_iter().next().map(|f| (r, f)));
    match number {
        Some((r, f)) => {
            let row = r.line.number as u32 - 1;
            let line = lsp_lines(text)[r.line.number - 1];
            let at = |chars: usize| {
                let units: usize = line.chars().take(chars).map(char::len_utf16).sum();
                Position::new(row, units as u32)
            };
            TextEdit::new(Range::new(at(f.start), at(f.end)), to.to_string())
        }
        None => {
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            // A surface's sections follow, so a line does.
            let at = Position::new(s.line as u32, 0);
            TextEdit::new(Range::new(at, at), format!("COMPONENT{end}{to}{end}"))
        }
    }
}

/// Line `line` (from 1), with its end.
fn whole(line: usize) -> TextEdit {
    let at = |n: usize| Position::new(n as u32, 0);
    TextEdit::new(Range::new(at(line - 1), at(line)), String::new())
}

/// Surface `s` without its `YDUPLICATE` lines.
fn without_image(rows: &[LineRole<'_>], s: &Surface) -> Option<Made> {
    let dup =
        |r: &&LineRole<'_>| matches!(r.role, Role::Keyword("YDUP") | Role::Data(Data::YDuplicate));
    let edits: Vec<TextEdit> = (head(rows, s).iter().filter(dup))
        .map(|r| whole(r.line.number))
        .collect();
    let title = format!("Remove the YDUPLICATE of '{}'", s.name);
    (!edits.is_empty()).then_some((title, edits))
}

/// The first of two sections in a row, with its numbers on line `line`,
/// removed, when the second says the same but for `Nspan` and `Sspace` and
/// the surface keeps two: the second's are those of the strips after it.
fn doubled_section(rows: &[LineRole<'_>], file: &AvlFile, line: usize) -> Option<Made> {
    let (s, k) = (file.surfaces.iter()).find_map(|s| {
        let k = s.sections.iter().position(|t| t.line == line)?;
        Some((s, k))
    })?;
    let next = s.sections.get(k + 1)?;
    if s.sections.len() < 3 {
        return None;
    }
    // Each section's lines: from its keyword to the next one that ends it.
    let block = |line: usize| {
        let data = rows.iter().position(|r| r.line.number == line)?;
        let ends =
            |r: &LineRole<'_>| matches!(r.role, Role::Keyword("SECT" | "SURF" | "BODY" | "EOF "));
        let more = rows[data + 1..].iter().position(ends);
        let to = more.map_or(rows.len(), |n| data + 1 + n);
        Some((rows.get(data.checked_sub(1)?)?.line.number, data, to))
    };
    let ((from, a, a_end), (to, b, b_end)) = (block(line)?, block(next.line)?);
    let numbers = |i: usize| -> Vec<String> {
        let words = fields(&rows[i].line).into_iter().take(5);
        words.map(|f| f.text.to_string()).collect()
    };
    let more = |from: usize, to: usize| -> Vec<&str> {
        rows[from..to].iter().map(|r| r.line.text.trim()).collect()
    };
    if numbers(a) != numbers(b) || more(a + 1, a_end) != more(b + 1, b_end) {
        return None;
    }
    let at = |n: usize| Position::new(n as u32 - 1, 0);
    let title = format!(
        "Remove section {} of '{}', the same as section {}",
        k + 1,
        s.name,
        k + 2
    );
    Some((
        title,
        vec![TextEdit::new(Range::new(at(from), at(to)), String::new())],
    ))
}
