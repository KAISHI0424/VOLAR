//! T4047: the quick fix of the note on a surface that is on one side only
//! ([`volar_geom::lone_halves::LoneHalf`]): `YDUPLICATE` below its numbers.

use std::path::Path;

use lsp_types::{CodeAction, Diagnostic, Uri};
use volar_geom::lone_halves::LoneHalf;

use crate::bare_sections::{below, quick_fix};
use crate::diagnostics::load_bytes;

/// A fix for each such surface whose numbers are on lines `first..=last` (from
/// 0) of the `.avl` editor `text`.
#[must_use]
pub fn mirror_fixes(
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
    let fix = |half: &LoneHalf| {
        let line = file.surfaces[half.surface].line;
        if !(first..=last).contains(&(line as u32 - 1)) {
            return None;
        }
        let words = half.to_string();
        let mine = |d: &&Diagnostic| d.range.start.line as usize == line - 1 && d.message == words;
        let fixed = published.iter().filter(mine).cloned().collect();
        let title = format!("Mirror {} with YDUPLICATE 0", half.name.trim());
        Some(quick_fix(
            title,
            uri,
            fixed,
            below(text, line, &["YDUPLICATE", "0.0"]),
        ))
    };
    LoneHalf::of(&file).iter().filter_map(fix).collect()
}

/// T4048: per surface of `file`, whose airfoil files are in `dir`, the notes
/// that say it may not be as it was meant: that it is on one side only, and
/// that it is a fin with camber or an angle
/// ([`volar_geom::turned_fins::TurnedFin`]).
#[must_use]
pub fn surface_doubts(file: &volar_io::avl::AvlFile, dir: &Path) -> Vec<Vec<String>> {
    let mut doubts = vec![Vec::new(); file.surfaces.len()];
    for half in LoneHalf::of(file) {
        doubts[half.surface].push(half.to_string());
    }
    for fin in volar_geom::turned_fins::TurnedFin::of(file, dir) {
        doubts[fin.surface].push(fin.to_string());
    }
    doubts
}
