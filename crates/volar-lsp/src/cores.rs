//! `volar check`'s note on a wake whose vortex cores reach a tail (T2675), in
//! the editor (T3014): a hint on the tail's name, and a quick fix that writes
//! the `CORE` line the note names.

use std::path::Path;

use lsp_types::{
    CodeAction, CodeActionKind, Diagnostic, DiagnosticSeverity, Position, Range, TextEdit, Uri,
    WorkspaceEdit,
};
use volar_geom::wake_cores::{WakeCore, advised_core, core_numbers};
use volar_io::avl::AvlFile;

use crate::diagnostics::{diagnostic, load_bytes};
use crate::hover::utf16_column;
use crate::layout::{Data, LineRole, Role, lsp_lines, roles};

/// The notes as hints, each on the name of the surface that the cores reach.
pub(crate) fn core_hints(text: &str, file: &AvlFile, cores: &[WakeCore]) -> Vec<Diagnostic> {
    if cores.is_empty() {
        return Vec::new();
    }
    let rows = roles(text);
    let hint = |c: &WakeCore| {
        // The surface by its place in the file: AVL cuts a long name.
        let name = |s: &volar_io::avl::Surface| s.name.trim_end_matches(' ') == c.downstream;
        let k = file.surfaces.iter().position(name)?;
        let named = |w: &&[LineRole<'_>]| w[0].role == Role::Keyword("SURF");
        let row = &rows.windows(2).filter(named).nth(k)?[1].line;
        let severity = DiagnosticSeverity::HINT;
        Some(diagnostic(
            text,
            row.number,
            row.column,
            severity,
            &c.to_string(),
        ))
    };
    let hints = cores.iter().filter_map(hint);
    crate::diagnostics::explained("a-wake-that-passes-close-to-a-tail", hints)
}

/// The quick fix of the hints on lines `first..=last` (from 0) of the `.avl`
/// editor `text`: a `CORE` line before the first surface or body, or the
/// numbers of the last one the file has, which AVL uses. It ends every hint
/// of the file. Not a preferred fix, since finer strips are the other way.
#[must_use]
pub fn core_fix(
    text: &str,
    uri: &Uri,
    path: &Path,
    (first, last): (u32, u32),
    published: &[Diagnostic],
) -> Option<CodeAction> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let bytes = load_bytes(text, Some(path));
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).ok()?;
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, dir, latin1).ok()?;
    let cores = mesh.wake_cores(file.header.core_used());
    let numbers = core_numbers(advised_core(&cores)?);
    let mine: Vec<Diagnostic> = core_hints(text, &file, &cores)
        .into_iter()
        .filter(|d| published.contains(d))
        .collect();
    if !mine
        .iter()
        .any(|d| (first..=last).contains(&d.range.start.line))
    {
        return None;
    }
    let rows = roles(text);
    let raw = lsp_lines(text);
    let (title, edit) = match rows.iter().rfind(|r| r.role == Role::Data(Data::Core)) {
        Some(r) => {
            let line = r.line.number - 1;
            let at = |c: usize| Position::new(line as u32, utf16_column(raw[line], c));
            let from = r.line.column - 1;
            let old = r.line.text.trim_end();
            let to = from + old.chars().count();
            (
                format!("Change `CORE` to {numbers}"),
                TextEdit::new(Range::new(at(from), at(to)), numbers),
            )
        }
        None => {
            let part = |r: &&LineRole<'_>| matches!(r.role, Role::Keyword("SURF" | "BODY"));
            let at = Position::new(rows.iter().find(part)?.line.number as u32 - 1, 0);
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            (
                format!("Add `CORE` {numbers}"),
                TextEdit::new(Range::new(at, at), format!("CORE{end}{numbers}{end}")),
            )
        }
    };
    Some(CodeAction {
        title,
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: Some(mine),
        edit: Some(WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..WorkspaceEdit::default()
        }),
        ..CodeAction::default()
    })
}
