//! T3964: `volar check`'s note on surfaces that meet at their ends but stand
//! in different components, in the editor: a mark on the name of each surface
//! that the note would move, and a quick fix that gives them one `COMPONENT`.
//! T3968: and its note on those that meet with strips of very different width;
//! T3973: with a quick fix that gives the one with the wide strips more of them.

use std::path::Path;

use lsp_types::{
    CodeAction, CodeActionKind, Diagnostic, DiagnosticSeverity, Position, Range, TextEdit, Uri,
    WorkspaceEdit,
};
use volar_geom::mesh::Mesh;
use volar_geom::split_wings::{SplitWing, UnevenJoint};
use volar_geom::strips::avl_surfaces;
use volar_io::avl::{AvlFile, Surface};

use crate::diagnostics::{diagnostic, load_bytes};
use crate::layout::{LineRole, Role, fields, lsp_lines, roles};
use crate::same_place::component_edit;

/// The surfaces of `file` that `split` gives another component, by their place
/// in the file.
fn moved<'a>(file: &'a AvlFile, split: &SplitWing) -> Vec<(usize, &'a Surface)> {
    let all = avl_surfaces(file);
    (split.surfaces.iter().zip(&split.components))
        .filter(|(_, c)| **c != split.advised())
        .map(|(&k, _)| (all[k].surface, &file.surfaces[all[k].surface]))
        .collect()
}

/// The notes, each on the names of the surfaces it moves.
pub(crate) fn split_hints(text: &str, file: &AvlFile, splits: &[SplitWing]) -> Vec<Diagnostic> {
    if splits.is_empty() {
        return Vec::new();
    }
    let of = |split| (moved(file, split).into_iter()).map(move |(k, _)| (k, split.to_string()));
    let hints = on_names(text, splits.iter().flat_map(of));
    crate::diagnostics::explained("panels-of-one-wing-in-different-components", hints)
}

/// T3968: the notes on surfaces that meet with strips of very different width,
/// each on the name of the one with the wide strips.
pub(crate) fn uneven_hints(text: &str, file: &AvlFile, uneven: &[UnevenJoint]) -> Vec<Diagnostic> {
    if uneven.is_empty() {
        return Vec::new();
    }
    let all = avl_surfaces(file);
    let of = |j: &UnevenJoint| (all[j.surfaces[1]].surface, j.to_string());
    let hints = on_names(text, uneven.iter().map(of));
    crate::diagnostics::explained("strips-of-very-different-width", hints)
}

/// Each note on the name of the surface with that place in the file.
fn on_names(text: &str, notes: impl Iterator<Item = (usize, String)>) -> Vec<Diagnostic> {
    let rows = roles(text);
    let named = |w: &&[crate::layout::LineRole<'_>]| w[0].role == Role::Keyword("SURF");
    let on = |(k, note): (usize, String)| {
        let row = &rows.windows(2).filter(named).nth(k)?[1].line;
        let severity = DiagnosticSeverity::INFORMATION;
        Some(diagnostic(text, row.number, row.column, severity, &note))
    };
    notes.filter_map(on).collect()
}

/// A quick fix for each such note on lines `first..=last` (from 0) of the
/// `.avl` editor `text`: the component of the group's first surface for every
/// other one, its number changed or the `COMPONENT` lines added.
#[must_use]
pub fn split_fixes(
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
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let Ok(mesh) = Mesh::from_avl(&file, dir, latin1) else {
        return Vec::new();
    };
    let rows = roles(text);
    let fix = |split: &SplitWing| {
        let mine: Vec<Diagnostic> = split_hints(text, &file, std::slice::from_ref(split))
            .into_iter()
            .filter(|d| published.contains(d))
            .collect();
        let here = |d: &Diagnostic| (first..=last).contains(&d.range.start.line);
        if !mine.iter().any(here) {
            return None;
        }
        // The first surface keeps its number, which it may have by its place
        // in the file alone: a line of its own says it where others name it.
        let to = i64::from(split.advised());
        let root = &file.surfaces[avl_surfaces(&file)[split.surfaces[0]].surface];
        let edits: Vec<TextEdit> = (root.component.is_none().then_some(root).into_iter())
            .chain(moved(&file, split).into_iter().map(|(_, s)| s))
            .map(|s| component_edit(text, &rows, s, to))
            .collect();
        Some(CodeAction {
            title: format!("Put {} in COMPONENT {to}", split.listed()),
            kind: Some(CodeActionKind::QUICKFIX),
            diagnostics: Some(mine),
            edit: Some(WorkspaceEdit {
                changes: Some(std::iter::once((uri.clone(), edits)).collect()),
                ..WorkspaceEdit::default()
            }),
            is_preferred: Some(true),
            ..CodeAction::default()
        })
    };
    let splits = mesh.split_wings(file.header.core_used());
    splits.iter().filter_map(fix).collect()
}

/// T3973: a quick fix for the note on uneven strips, on lines `first..=last`
/// (from 0) of the `.avl` editor `text`: the `Nspan` of the surface with the
/// wide strips raised until they are as narrow at the joint as the other's
/// ([`UnevenJoint::strips`]).
#[must_use]
pub fn even_fixes(
    text: &str,
    uri: &Uri,
    path: &Path,
    (first, last): (u32, u32),
    published: &[Diagnostic],
) -> Vec<CodeAction> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let here = |d: &&Diagnostic| {
        (first..=last).contains(&d.range.start.line) && d.message.contains(" times as wide as ")
    };
    let mine: Vec<&Diagnostic> = published.iter().filter(here).collect();
    if mine.is_empty() {
        return Vec::new();
    }
    let bytes = load_bytes(text, Some(path));
    let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, dir) else {
        return Vec::new();
    };
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let Ok(mesh) = Mesh::from_avl(&file, dir, latin1) else {
        return Vec::new();
    };
    let all = avl_surfaces(&file);
    let rows = roles(text);
    let fix = |j: &UnevenJoint| {
        let note = uneven_hints(text, &file, std::slice::from_ref(j)).pop()?;
        let note = mine.iter().find(|d| ***d == note)?;
        let s = &file.surfaces[all[j.surfaces[1]].surface];
        let edit = strips_edit(text, &rows, s)?;
        let n = j.strips?;
        let [fine, wide] = &j.names;
        Some(CodeAction {
            title: format!("Give {wide} {n} strips, as narrow as those of {fine} where they meet"),
            kind: Some(CodeActionKind::QUICKFIX),
            diagnostics: Some(vec![(*note).clone()]),
            edit: Some(WorkspaceEdit {
                changes: Some(std::iter::once((uri.clone(), vec![edit(n)])).collect()),
                ..WorkspaceEdit::default()
            }),
            ..CodeAction::default()
        })
    };
    mesh.uneven_joints(&file, dir)
        .iter()
        .filter_map(fix)
        .collect()
}

/// The edit that gives surface `s` another `Nspan` on its `Nchordwise` line;
/// `None` where that number isn't written there as such (`2*4`).
fn strips_edit(text: &str, rows: &[LineRole<'_>], s: &Surface) -> Option<impl Fn(i32) -> TextEdit> {
    let row = &rows.iter().find(|r| r.line.number == s.line)?.line;
    let all = fields(row);
    let plain = |f: &crate::layout::Field<'_>| f.text.parse::<f64>().is_ok();
    let f = all.get(2).filter(|_| all[..3].iter().all(plain))?;
    let line = lsp_lines(text)[s.line - 1];
    let at = |chars: usize| {
        let units: usize = line.chars().take(chars).map(char::len_utf16).sum();
        Position::new(s.line as u32 - 1, units as u32)
    };
    let range = Range::new(at(f.start), at(f.end));
    Some(move |n: i32| TextEdit::new(range, n.to_string()))
}
