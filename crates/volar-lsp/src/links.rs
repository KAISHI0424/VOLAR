//! Document links and folding for `.avl` files (T509).
//!
//! - The file name after `AFILE` or `BFILE` links to the file, resolved as
//!   VOLAR's loader resolves it (relative to the `.avl` file's folder). A
//!   file that does not exist gets no link; the error checks already warn
//!   about it.
//! - SURFACE and BODY blocks fold from their keyword to their last
//!   significant line, and so does each SECTION inside a surface.

use std::path::Path;

use lsp_types::{DocumentLink, FoldingRange, FoldingRangeKind, Position, Range};
use volar_io::avl::file_name;

use crate::diagnostics::path_to_uri;
use crate::hover::utf16_column;
use crate::layout::{LineRole, Role, lsp_lines, roles};

/// The character range of the file name in a file-name line's `text`, as
/// [`file_name`] reads it (inside double quotes when there are any).
fn name_span(text: &str) -> Option<(usize, usize)> {
    let name = file_name(text)?;
    if name.is_empty() {
        return None;
    }
    let byte = match text.find('"') {
        Some(q1) => q1 + 1 + text[q1 + 1..].find(&name)?,
        None => text.find(&name)?,
    };
    let start = text[..byte].chars().count();
    Some((start, start + name.chars().count()))
}

/// The file names of the AFILE and BFILE lines of `text`, and where they are
/// (inside the quotes when there are any).
pub fn avl_names(text: &str) -> Vec<(String, Range)> {
    let raw = lsp_lines(text);
    let files = roles(text).into_iter().filter(|r| r.role == Role::FileName);
    let named = files.filter_map(|r| {
        let (s, e) = name_span(r.line.text)?;
        let line = r.line.number - 1;
        let base = r.line.column - 1;
        let at = |k: usize| Position::new(line as u32, utf16_column(raw[line], base + k));
        Some((file_name(r.line.text)?, Range::new(at(s), at(e))))
    });
    named.collect()
}

/// Links for the AFILE and BFILE names of `text` whose files exist under
/// `dir` (the `.avl` file's folder).
pub fn avl_links(text: &str, dir: &Path) -> Vec<DocumentLink> {
    let mut out = Vec::new();
    for (name, range) in avl_names(text) {
        let path = dir.join(&name);
        if !path.is_file() {
            continue;
        }
        let Some(target) = path_to_uri(&path) else {
            continue;
        };
        // T2405: the shape's name and point count, as the hover gives.
        let tooltip = match crate::hover::shape_file_summary(&path) {
            Some((first, points)) => format!(
                "{name}: {first}, {points} point{}.",
                if points == 1 { "" } else { "s" }
            ),
            None => name,
        };
        out.push(DocumentLink {
            range,
            target: Some(target),
            tooltip: Some(tooltip),
            data: None,
        });
    }
    out
}

fn fold(start: &LineRole<'_>, end: &LineRole<'_>) -> Option<FoldingRange> {
    (end.line.number > start.line.number).then(|| FoldingRange {
        start_line: start.line.number as u32 - 1,
        start_character: None,
        end_line: end.line.number as u32 - 1,
        end_character: None,
        kind: Some(FoldingRangeKind::Region),
        collapsed_text: None,
    })
}

/// Folding ranges for SURFACE, BODY and SECTION blocks, in order of their
/// first line.
pub fn avl_folding(text: &str) -> Vec<FoldingRange> {
    let rs = roles(text);
    let mut out = Vec::new();
    let mut block: Option<usize> = None; // SURFACE/BODY keyword
    let mut section: Option<usize> = None;
    let close = |out: &mut Vec<FoldingRange>, open: &mut Option<usize>, last: usize| {
        if let Some(s) = open.take()
            && let Some(f) = fold(&rs[s], &rs[last])
        {
            out.push(f);
        }
    };
    for (i, r) in rs.iter().enumerate() {
        let Role::Keyword(k) = r.role else { continue };
        match k {
            "SURF" | "BODY" | "EOF " => {
                close(&mut out, &mut section, i - 1);
                close(&mut out, &mut block, i - 1);
                if k != "EOF " {
                    block = Some(i);
                }
            }
            "SECT" if block.is_some_and(|b| rs[b].role == Role::Keyword("SURF")) => {
                close(&mut out, &mut section, i - 1);
                section = Some(i);
            }
            _ => {}
        }
    }
    if let Some(last) = rs.len().checked_sub(1) {
        close(&mut out, &mut section, last);
        close(&mut out, &mut block, last);
    }
    out.sort_by_key(|f| (f.start_line, std::cmp::Reverse(f.end_line)));
    out
}

/// T2399: quick fixes for the AFILE and BFILE names on lines
/// `first..=last` (from 0) of `text` whose file does not exist under `dir`:
/// "Change to `NAME`" for the `.dat` files beside it (and one folder down)
/// at most 2 edits away, nearest first, at most three; each names the
/// `published` diagnostics on its line, and a lone candidate is preferred.
/// The likely file that the diagnostic names (T3520) is the first and the
/// preferred one, wherever it is (T3521). With two such names or more in the
/// file a last fix changes them all (T3522).
pub fn avl_file_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    dir: &Path,
    (first, last): (u32, u32),
    published: &[lsp_types::Diagnostic],
) -> Vec<lsp_types::CodeAction> {
    let raw = lsp_lines(text);
    let known = crate::sweep::files_of_kind(dir, "dat");
    let all = avl_names(text);
    let mut out = Vec::new();
    for r in roles(text) {
        if r.role != Role::FileName {
            continue;
        }
        let line = r.line.number - 1;
        if (line as u32) < first || (line as u32) > last {
            continue;
        }
        let Some(name) = file_name(r.line.text).filter(|n| !n.is_empty()) else {
            continue;
        };
        if dir.join(&name).is_file() {
            continue;
        }
        let Some((s, e)) = name_span(r.line.text) else {
            continue;
        };
        let base = r.line.column - 1;
        let range = Range::new(
            Position::new(line as u32, utf16_column(raw[line], base + s)),
            Position::new(line as u32, utf16_column(raw[line], base + e)),
        );
        let mut near: Vec<(usize, usize)> = known
            .iter()
            .enumerate()
            .map(|(k, n)| (crate::sweep::edit_distance(&name, n), k))
            .filter(|&(d, _)| d <= 2)
            .collect();
        near.sort_unstable();
        let fixes: Vec<lsp_types::Diagnostic> = published
            .iter()
            .filter(|d| d.range.start.line == line as u32)
            .cloned()
            .collect();
        let mut new: Vec<(String, String)> = near
            .into_iter()
            .map(|(_, k)| (known[k].clone(), known[k].clone()))
            .collect();
        let likely = volar_io::text::likely(dir, &dir.join(&name));
        if let Some(likely) = &likely {
            new.retain(|(n, _)| n != likely);
            // As the line needs it: in quotes, or not at all.
            let at = all.iter().position(|(_, r)| *r == range);
            let names = crate::renames::Names::Avl(text);
            if let Some(w) = at.and_then(|i| names.written(i, range, likely)) {
                new.insert(0, (likely.clone(), w));
            }
        }
        let sure = new.len() == 1;
        for (name, written) in new.into_iter().take(3) {
            let edit = lsp_types::TextEdit::new(range, written);
            let preferred = sure || likely.as_ref() == Some(&name);
            out.push(lsp_types::CodeAction {
                title: format!("Change to `{name}`"),
                kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                edit: Some(lsp_types::WorkspaceEdit {
                    changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
                    ..lsp_types::WorkspaceEdit::default()
                }),
                diagnostics: (!fixes.is_empty()).then(|| fixes.clone()),
                is_preferred: preferred.then_some(true),
                ..lsp_types::CodeAction::default()
            });
        }
    }
    let names = crate::renames::Names::Avl(text);
    let edits = crate::renames::likely_edits(&names, dir, (first, last));
    out.extend(crate::renames::likely_files_fix(uri, edits, published));
    out
}

/// T2577: the command of [`naca_fixes`]' action, which the editor runs: its
/// one argument is `{"uri", "path", "file", "text", "edits"}`. It writes
/// `text` to `path` (not when `text` is null: the file is there already)
/// and then makes `edits` in the document `uri`.
pub const NACA_COMMAND: &str = "volar.useNacaAirfoil";

/// T2577: the quick fix for a `NACA` number that AVL misreads though the
/// section exists (T2572's warning), on lines `first..=last` (from 0) of
/// `text`: its section's `SECTION` or values line, the `NACA` line or the
/// number. The action
/// writes the section's coordinates beside the model ([`NACA_COMMAND`]) and
/// makes an `AFILE` of every such `NACA` in the file. A file of that name
/// with other text in it is kept, and `naca23012-2.dat` (and on) written.
pub fn naca_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    dir: &Path,
    (first, last): (u32, u32),
    published: &[lsp_types::Diagnostic],
) -> Vec<lsp_types::CodeAction> {
    use volar_geom::naca_airfoil::Naca;
    let raw = lsp_lines(text);
    // The current SECTION line and its values line, which has the warnings.
    let (mut section, mut values) = ((0, 0), false);
    let mut keyword = None;
    // Each misread number: its digits, its section's two lines, its keyword
    // and itself.
    let mut found: Vec<(String, (u32, u32), Range, Range)> = Vec::new();
    for r in roles(text) {
        let line = r.line.number - 1;
        let range = |len: usize| {
            let base = r.line.column - 1;
            Range::new(
                Position::new(line as u32, utf16_column(raw[line], base)),
                Position::new(line as u32, utf16_column(raw[line], base + len)),
            )
        };
        let word = || {
            r.line
                .text
                .split_whitespace()
                .next()
                .map_or(0, |w| w.chars().count())
        };
        if std::mem::take(&mut values) {
            section.1 = line as u32;
        }
        match r.role {
            Role::Keyword("SECT") => (section.0, values) = (line as u32, true),
            Role::Keyword("NACA") => keyword = Some(range(word())),
            Role::Data(crate::layout::Data::Naca) => {
                let Some(keyword) = keyword.take() else {
                    continue;
                };
                let digits: String = r
                    .line
                    .text
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                let warned = published.iter().any(|d| {
                    d.range.start.line == section.1
                        && d.message
                            .contains(&format!("NACA {digits} is not a 4-digit section"))
                });
                if warned && digits.chars().count() == word() && Naca::parse(&digits).is_ok() {
                    found.push((digits.clone(), section, keyword, range(digits.len())));
                }
            }
            _ => {}
        }
    }
    let at = |f: &(String, (u32, u32), Range, Range)| {
        [f.1.0, f.1.1, f.2.start.line, f.3.start.line]
            .iter()
            .any(|l| (first..=last).contains(l))
    };
    let mut out = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for (digits, ..) in found.iter().filter(|f| at(f)) {
        if done.contains(&digits.as_str()) {
            continue;
        }
        done.push(digits);
        let Ok(naca) = Naca::parse(digits) else {
            continue;
        };
        let place = crate::airfoil::airfoil_file(dir, &format!("naca{digits}"), &naca);
        let Some(crate::airfoil::AirfoilFile { file, path, text }) = place else {
            continue;
        };
        let same: Vec<_> = found.iter().filter(|f| f.0 == *digits).collect();
        let edits: Vec<lsp_types::TextEdit> = same
            .iter()
            .flat_map(|f| {
                [
                    lsp_types::TextEdit::new(f.2, "AFILE".to_string()),
                    lsp_types::TextEdit::new(f.3, file.clone()),
                ]
            })
            .collect();
        let fixes: Vec<lsp_types::Diagnostic> = published
            .iter()
            .filter(|d| {
                d.message
                    .contains(&format!("NACA {digits} is not a 4-digit section"))
            })
            .cloned()
            .collect();
        let sections = match same.len() {
            1 => "1 section".to_string(),
            n => format!("{n} sections"),
        };
        let title = format!("Use the real NACA {digits} for {sections} (AFILE {file})");
        out.push(lsp_types::CodeAction {
            title: title.clone(),
            kind: Some(lsp_types::CodeActionKind::QUICKFIX),
            diagnostics: Some(fixes),
            is_preferred: Some(true),
            command: Some(lsp_types::Command {
                title,
                command: NACA_COMMAND.to_string(),
                arguments: Some(vec![serde_json::json!({
                    "uri": uri,
                    "path": path.to_string_lossy(),
                    "file": file,
                    "text": text,
                    "edits": edits,
                })]),
            }),
            ..lsp_types::CodeAction::default()
        });
    }
    out
}
