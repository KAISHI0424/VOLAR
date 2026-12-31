//! T3083: one action that makes every sure fix of a sweep file or a section
//! polars file: the preferred quick fix of each mark (a choice has none), then
//! those of the marks that are left, until there are no more.

use lsp_types::{CodeAction, CodeActionKind, Range, TextEdit, Uri, WorkspaceEdit};

use crate::document::offset;
use crate::sweep_edit::minimal_edit;

/// The most rounds: a table that is read again shows its own marks, and theirs
/// come from its keys, its paths and its files.
const ROUNDS: usize = 10;

/// The edits of the sure fixes among `fixes` in the document at `uri`, a list
/// for each fix, without those that touch the place of another one.
///
/// Not the run case nearest to one that the file does not have, though its fix
/// is the preferred one: another case is another flight condition.
fn sure(fixes: Vec<CodeAction>, uri: &Uri) -> Vec<Vec<TextEdit>> {
    let mut own: Vec<Vec<TextEdit>> = Vec::new();
    for fix in fixes {
        if fix.is_preferred != Some(true) || fix.title.starts_with("Change to run case ") {
            continue;
        }
        let Some(mut changes) = fix.edit.and_then(|e| e.changes) else {
            continue;
        };
        let edits = changes.remove(uri).unwrap_or_default();
        // One fix may answer two marks.
        if changes.is_empty() && !edits.is_empty() && !own.contains(&edits) {
            own.push(edits);
        }
    }
    let clash = |a: &[TextEdit], b: &[TextEdit]| {
        (a.iter()).any(|x| b.iter().any(|y| touch(&x.range, &y.range)))
    };
    let alone = |k: usize| (0..own.len()).all(|j| j == k || !clash(&own[k], &own[j]));
    let kept: Vec<usize> = (0..own.len()).filter(|&k| alone(k)).collect();
    kept.into_iter().map(|k| own[k].clone()).collect()
}

/// Whether two edits' ranges share a place: more than an end, or an end where
/// one of them only puts text in.
fn touch(a: &Range, b: &Range) -> bool {
    if a.start == a.end || b.start == b.end {
        a.start <= b.end && b.start <= a.end
    } else {
        a.start < b.end && b.start < a.end
    }
}

/// `text` with `edits`, which do not touch one another, made; `None` when one
/// is outside it.
fn made(text: &str, edits: &[TextEdit]) -> Option<String> {
    let mut places = Vec::new();
    for edit in edits {
        let from = offset(text, edit.range.start).ok()?;
        places.push((from, offset(text, edit.range.end).ok()?, &edit.new_text));
    }
    places.sort_unstable();
    let mut new = String::with_capacity(text.len());
    let mut at = 0;
    for (from, to, with) in places {
        new.push_str(text.get(at..from)?);
        new.push_str(with);
        at = to;
    }
    new.push_str(&text[at..]);
    Some(new)
}

/// `text` with every sure fix made, and how many they were (0: as it was).
/// `fixes_of` gives the quick fixes of a whole text; a fix whose text `spoils`
/// the one before is not made.
#[must_use]
pub fn fixed(
    text: &str,
    uri: &Uri,
    fixes_of: impl Fn(&str) -> Vec<CodeAction>,
    spoils: impl Fn(&str, &str) -> bool,
) -> (String, usize) {
    let (mut now, mut count) = (text.to_string(), 0);
    for _ in 0..ROUNDS {
        // The fixes that go well together, in the order of the marks.
        let (mut edits, mut round) = (Vec::new(), (now.clone(), 0));
        for fix in sure(fixes_of(&now), uri) {
            let more = [&edits[..], &fix].concat();
            match made(&now, &more) {
                Some(new) if new != round.0 && !spoils(&now, &new) => {
                    (edits, round) = (more, (new, round.1 + 1));
                }
                _ => {}
            }
        }
        if round.1 == 0 {
            break;
        }
        (now, count) = (round.0, count + round.1);
    }
    (now, count)
}

/// The action of `kind` that turns `text` into `new` by `count` sure fixes;
/// none without one.
#[must_use]
pub fn action(
    text: &str,
    uri: &Uri,
    (new, count): &(String, usize),
    kind: CodeActionKind,
) -> Option<CodeAction> {
    let title = match count {
        1 => "Make the one sure fix".to_string(),
        n => format!("Make all {n} sure fixes"),
    };
    Some(CodeAction {
        title,
        kind: Some(kind),
        edit: Some(WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![minimal_edit(text, new)?])).collect()),
            ..WorkspaceEdit::default()
        }),
        ..CodeAction::default()
    })
}

/// The actions that a request for `only` these kinds (none: any) gets beside
/// the quick fixes `own` of its lines: `source.fixAll` where the request names
/// it or `source`, and a quick fix with the same edit beside a sure one of its
/// lines, where there are two or more.
#[must_use]
pub fn actions(
    text: &str,
    uri: &Uri,
    (own, only): (&[CodeAction], Option<&[CodeActionKind]>),
    fixes_of: impl Fn(&str) -> Vec<CodeAction>,
    spoils: impl Fn(&str, &str) -> bool,
) -> Vec<CodeAction> {
    let fix_all = CodeActionKind::SOURCE_FIX_ALL;
    // A kind stands for those below it, so `source` for this one.
    let asked = |kind: &CodeActionKind| fix_all.as_str().starts_with(kind.as_str());
    let source = only.is_some_and(|only| only.iter().any(asked));
    let quick = only.is_none_or(|only| only.contains(&CodeActionKind::QUICKFIX))
        && !sure(own.to_vec(), uri).is_empty();
    if !source && !quick {
        return Vec::new();
    }
    let all = fixed(text, uri, fixes_of, spoils);
    let quick = (quick && all.1 > 1).then_some(CodeActionKind::QUICKFIX);
    let kinds = quick.into_iter().chain(source.then_some(fix_all));
    kinds
        .filter_map(|kind| action(text, uri, &all, kind))
        .collect()
}
