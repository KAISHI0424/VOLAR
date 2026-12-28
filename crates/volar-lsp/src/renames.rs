//! The names of renamed files (T3507): what the `AFILE` and `BFILE` lines of
//! an `.avl` file and the polar files of a `.polars` file say once files have
//! new names or places, so that the document reads the same files as before.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use lsp_types::{CodeAction, CodeActionKind, Diagnostic, Range, TextEdit, Uri, WorkspaceEdit};
use serde_json::{Value, json};
use volar_io::avl::AvlFile;
use volar_io::case::companion_path;

use crate::document::offset;
use crate::links::avl_names;
use crate::same_path;
use crate::side_file::{TITLE, side_names};

/// The request's name.
pub const METHOD: &str = "volar/renamedNames";

/// A document whose names may change: its text, as its editor has it, and
/// what it is.
#[derive(Debug)]
pub enum Names<'a> {
    /// An `.avl` file.
    Avl(&'a str),
    /// A `.polars` file, and its model where there is one.
    Polars(&'a str, Option<&'a AvlFile>),
}

impl Names<'_> {
    /// The files that `text`, a document as this one, names and where.
    fn of(&self, text: &str) -> Vec<(String, Range)> {
        match self {
            Self::Avl(_) => avl_names(text),
            Self::Polars(_, model) => side_names(text, *model),
        }
    }

    /// How `next` is written over the `range` of the name `i` (from 0) of the
    /// document: as it stands, or in quotes where the line has none yet;
    /// `None` when both would be read as another name.
    pub(crate) fn written(&self, i: usize, range: Range, next: &str) -> Option<String> {
        let (Self::Avl(text) | Self::Polars(text, _)) = self;
        let start = offset(text, range.start).ok()?;
        let end = offset(text, range.end).ok()?;
        let reads = |written: &String| {
            let again = self.of(&[&text[..start], written, &text[end..]].concat());
            again.get(i).is_some_and(|(read, _)| read == next)
        };
        [next.to_string(), format!("\"{next}\"")]
            .into_iter()
            .find(reads)
    }
}

/// T3522: the edits that put in the likely file's name (T3520) for every
/// name of the document `names` in the folder `dir` whose file is missing;
/// none where fewer than two have one, or none on the lines `first..=last`.
pub(crate) fn likely_edits(names: &Names, dir: &Path, (first, last): (u32, u32)) -> Vec<TextEdit> {
    let (Names::Avl(text) | Names::Polars(text, _)) = names;
    let all = names.of(text).into_iter().enumerate();
    let missing: Vec<_> = all.filter(|(_, (n, _))| !dir.join(n).is_file()).collect();
    let here = |r: &Range| (first..=last).contains(&r.start.line);
    if missing.len() < 2 || !missing.iter().any(|(_, (_, range))| here(range)) {
        return Vec::new();
    }
    // A model names one airfoil at many sections: it is looked for once.
    let mut found: HashMap<&str, Option<String>> = HashMap::new();
    let mut edits = Vec::new();
    for (i, (name, range)) in &missing {
        let likely = found
            .entry(name)
            .or_insert_with(|| volar_io::text::likely(dir, &dir.join(name)));
        let written = (likely.as_ref()).and_then(|new| names.written(*i, *range, new));
        edits.extend(written.map(|new| TextEdit::new(*range, new)));
    }
    all_at_once(edits, here)
}

/// `edits` where there are two or more and one of them is `here`, else none.
pub(crate) fn all_at_once(edits: Vec<TextEdit>, here: impl Fn(&Range) -> bool) -> Vec<TextEdit> {
    if edits.len() < 2 || !edits.iter().any(|e| here(&e.range)) {
        return Vec::new();
    }
    edits
}

/// T3522: the quick fix that makes the `edits` of [`likely_edits`] in the
/// document at `uri`, for those of its `marks` that name a likely file.
pub(crate) fn likely_files_fix(
    uri: &Uri,
    edits: Vec<TextEdit>,
    marks: &[Diagnostic],
) -> Option<CodeAction> {
    if edits.is_empty() {
        return None;
    }
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start.line).collect();
    let own =
        |d: &&Diagnostic| d.message.contains("; there is ") && lines.contains(&d.range.start.line);
    Some(CodeAction {
        title: format!("Change all {} names of missing files", edits.len()),
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: Some(marks.iter().filter(own).cloned().collect()),
        edit: Some(WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), edits)).collect()),
            ..WorkspaceEdit::default()
        }),
        ..CodeAction::default()
    })
}

/// `path` without `.` and `..`, by its letters alone.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `path` after the renames `files` (`from`, `to`), of files or of folders.
fn now(path: &Path, files: &[(PathBuf, PathBuf)]) -> PathBuf {
    for (from, to) in files {
        let n = plain(from).components().count();
        let head: PathBuf = path.components().take(n).collect();
        if same_path(&head, &plain(from)) {
            return plain(to)
                .components()
                .chain(path.components().skip(n))
                .collect();
        }
    }
    path.to_path_buf()
}

/// `path` as a name in the folder `dir`, with `/`; whole where no other way
/// leads there (another drive).
fn name_in(dir: &Path, path: &Path) -> String {
    let same = |a: &Component, b: &Component| same_path(a.as_ref(), b.as_ref());
    let shared = dir.components().zip(path.components());
    let shared = shared.take_while(|(a, b)| same(a, b)).count();
    let up = dir.components().skip(shared).map(|_| "..".to_string());
    let down = path.components().skip(shared);
    let down = down.map(|c| c.as_os_str().to_string_lossy().into_owned());
    // The drive and the root are the first two parts of a path on Windows.
    if shared < dir.components().count() - names_in(dir) {
        return path.to_string_lossy().replace('\\', "/");
    }
    up.chain(down).collect::<Vec<_>>().join("/")
}

/// How many parts of `dir` are names, not its drive or root.
fn names_in(dir: &Path) -> usize {
    let name = |c: &Component| matches!(c, Component::Normal(_));
    dir.components().filter(name).count()
}

/// The edit of the first line of the `.polars` file `file` where it still is
/// as [`start_text`](crate::side_file::start_text) began it, with the name of
/// its model that is one of the renamed `files` (T3516).
fn title(text: &str, file: &Path, files: &[(PathBuf, PathBuf)]) -> Option<Value> {
    let head = text.lines().next()?.strip_prefix(TITLE)?;
    let new = files.iter().find_map(|(from, to)| {
        let old = from.file_name()?.to_str()?;
        let own = same_path(&companion_path(from, "polars"), file);
        (own && head.starts_with(&format!("{old}, "))).then_some((old, to.file_name()?))
    });
    let (old, new) = new?;
    let units = |s: &str| s.encode_utf16().count();
    let from = units(TITLE);
    let new = new.to_str().filter(|n| *n != old)?;
    Some(json!({"line": 0, "from": from, "to": from + units(old), "text": new}))
}

/// What the document `names` of the file `file` says once the `files`
/// (`from`, `to`; files or folders) are renamed: `edits`, each a `line`, its
/// characters `from` and `to` (UTF-16) and the new name's `text`, and `kept`,
/// the `name`s on a `line` that stay because their new one, `now`, would be
/// read as another there. Only files that exist count, and a name that leads
/// to its file as it is stays.
#[must_use]
pub fn renamed_names(names: &Names, file: &Path, files: &[(PathBuf, PathBuf)]) -> Value {
    let (Names::Avl(text) | Names::Polars(text, _)) = names;
    let (dir, later) = (file.parent(), now(&plain(file), files));
    let (dir, later) = (dir.unwrap_or(Path::new("")), later.parent());
    let later = later.unwrap_or(Path::new(""));
    let (mut edits, mut kept) = (Vec::new(), Vec::new());
    if let Names::Polars(text, _) = names {
        edits.extend(title(text, file, files));
    }
    for (i, (name, range)) in names.of(text).into_iter().enumerate() {
        let old = plain(&dir.join(&name));
        let new = now(&old, files);
        if same_path(&plain(&later.join(&name)), &new) || !old.is_file() {
            continue;
        }
        let mut next = if Path::new(&name).is_absolute() {
            new.to_string_lossy().replace('\\', "/")
        } else {
            name_in(later, &new)
        };
        if name.starts_with("./") && !next.starts_with("../") {
            next = format!("./{next}");
        }
        match names.written(i, range, &next) {
            Some(text) => edits.push(json!({
                "line": range.start.line,
                "from": range.start.character,
                "to": range.end.character,
                "text": text,
            })),
            None => kept.push(json!({"line": range.start.line, "name": name, "now": next})),
        }
    }
    json!({"edits": edits, "kept": kept})
}
