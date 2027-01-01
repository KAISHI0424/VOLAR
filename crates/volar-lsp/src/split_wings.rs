//! T3964: `volar check`'s note on surfaces that meet at their ends but stand
//! in different components, in the editor: a mark on the name of each surface
//! that the note would move, and a quick fix that gives them one `COMPONENT`.
//! T3968: and its note on those that meet with strips of very different width.

use std::path::Path;

use lsp_types::{
    CodeAction, CodeActionKind, Diagnostic, DiagnosticSeverity, TextEdit, Uri, WorkspaceEdit,
};
use volar_geom::mesh::Mesh;
use volar_geom::split_wings::{SplitWing, UnevenJoint};
use volar_geom::strips::avl_surfaces;
use volar_io::avl::{AvlFile, Surface};

use crate::diagnostics::{diagnostic, load_bytes};
use crate::layout::{Role, roles};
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
    on_names(text, splits.iter().flat_map(of))
}

/// T3968: the notes on surfaces that meet with strips of very different width,
/// each on the name of the one with the wide strips.
pub(crate) fn uneven_hints(text: &str, file: &AvlFile, uneven: &[UnevenJoint]) -> Vec<Diagnostic> {
    if uneven.is_empty() {
        return Vec::new();
    }
    let all = avl_surfaces(file);
    let of = |j: &UnevenJoint| (all[j.surfaces[1]].surface, j.to_string());
    on_names(text, uneven.iter().map(of))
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
