//! Sweep files in the editor (T1614, first part of the sweep editor
//! T813): the parser's error as a diagnostic and the parsed file as the
//! form the extension's sweep editor shows (`volar/sweep`, schema in
//! `docs/vscode-model.md`).

use lsp_types::{Diagnostic, DiagnosticSeverity};
use serde_json::{Value, json};
use volar_io::polar_extend::{Extended, NONE_PAST_STALL};
use volar_io::sweep::{
    LEVEL_COLUMNS, PAST_MCR, STALL_COLUMNS, Sampling, SweepFile, Values, level_needs_hq,
    parse_sweep, stall_needs_polars, wrong_parameter,
};

use crate::diagnostics;

/// The request that answers the form of an open sweep file.
pub const METHOD: &str = "volar/sweep";

/// The run-case names a sweep parameter may set: `volar_io::sweep`'s list,
/// which `volar_aero::sweep` re-exports (T1893: no second copy).
pub use volar_io::sweep::RUN_CASE_NAMES;

/// The paths a parameter of the sweep at `path` may name (T1751), in the
/// order `volar sweep` binds them: the run-case names, then (when the model
/// beside the sweep file reads and parses) its control and design names
/// and its model paths (`volar_io::avl::model_paths`).
fn parameter_paths(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<String> {
    let mut out: Vec<String> = RUN_CASE_NAMES.iter().map(|n| (*n).to_string()).collect();
    let Some(avl) = read_model(s, path) else {
        return out;
    };
    for n in avl.control_names().into_iter().chain(avl.design_names()) {
        if !out.iter().any(|o| o == n) {
            out.push(n.to_string());
        }
    }
    // T1560: the targets the base run case trims variables to.
    for (name, _) in volar_io::sweep::TARGET_NAMES {
        if !out.iter().any(|o| o == name) && target_error(name, s, path).is_none() {
            out.push(name.to_string());
        }
    }
    for p in volar_io::avl::model_paths(&avl) {
        // `Mach` is a run-case name and a header value: listed once.
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// T1946: the quick fixes for unknown `[output]` columns on lines
/// `first..=last` (0-based) of the sweep file `text` at `uri`: for each, the
/// known column names ([`column_names`]) at most 2 edits away (Levenshtein,
/// nearest first, then in [`column_names`] order), at most 3, each a
/// `quickfix` that replaces the name inside its quotes.
pub fn column_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    first: u32,
    last: u32,
) -> Vec<lsp_types::CodeAction> {
    sweep_fixes(text, uri, None, first, last)
}

/// T1947: [`column_fixes`], and for the sweep file at `path` also each
/// `[[parameter]]` `path` on lines `first..=last` that is none of
/// `volar/sweep`'s `paths` (the run-case names, and with the model its
/// control, design and model paths): the nearest of those paths, by the
/// same rule, replacing the name inside the quotes of its `path = ` line;
/// T1948: with the model, also each `[output]` sensitivity path and
/// `[[derived]]` path that names no value of it, against its model paths.
pub fn sweep_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&std::path::Path>,
    first: u32,
    last: u32,
) -> Vec<lsp_types::CodeAction> {
    let s = match parse_sweep(text) {
        Ok(s) => s,
        // T2294: an unknown key: the nearest accepted keys of its table;
        // T2930: a derived value's expression with a parameter a letter off;
        // T2699: a wake lag without its rate terms.
        Err(_) => return refused_fixes(text, uri, path, (first, last)),
    };
    let lines: Vec<&str> = text.lines().collect();
    let in_range = |row: usize| row >= first as usize && row <= last as usize;
    let published = sweep_diagnostics_at(text, path);
    let mut out = Vec::new();
    let names = column_names();
    let all: Vec<&str> = names.iter().map(String::as_str).collect();
    for (name, &line) in s.columns.iter().zip(&s.column_lines) {
        let known = names.contains(name) || volar_io::sweep::part_column(name).is_some();
        if !known && in_range(line - 1) {
            out.extend(fixes_at(
                &lines,
                (line - 1, line - 1),
                name,
                (&names, volar_io::sweep::column_meant(name, &all)),
                uri,
                &published,
            ));
        }
    }
    let model = read_model(&s, path);
    // T3259: a column about a surface that the model does not have.
    let of_model = (model.as_ref()).map_or(Vec::new(), volar_io::sweep::part_columns);
    let near: Vec<&str> = of_model.iter().map(String::as_str).collect();
    for (name, &line) in s.columns.iter().zip(&s.column_lines) {
        let error = (model.as_ref()).and_then(|m| volar_io::sweep::part_column_error(m, name));
        if error.is_some() && in_range(line - 1) {
            let meant = volar_io::sweep::column_meant(name, &near);
            out.extend(fixes_at(
                &lines,
                (line - 1, line - 1),
                name,
                (&of_model, meant),
                uri,
                &published,
            ));
        }
    }
    let place = (&*lines, uri, &*published);
    out.extend(parameter_fixes(&s, path, model.as_ref(), place, &in_range));
    // T2341: a run case the run file lacks: change it to the last one.
    out.extend(case_fixes(&s, text, path, uri, &published, &in_range));
    // T2313: a model, mass or run name whose file does not read.
    out.extend(file_name_fixes(
        &s, &lines, path, uri, &published, &in_range,
    ));
    // T3522: and all of them at once.
    let every = file_name_fixes(&s, &lines, path, uri, &published, &|_| true);
    out.extend(all_files_fix(every, uri, &published, &in_range));
    // T1950: mode columns without a mass file: add a `mass` key naming one
    // of the `.mass` files beside the sweep file.
    out.extend(mass_fixes(&s, path, uri, &published, &in_range));
    // T1951: a level column without the levels: add a common category and class.
    out.extend(levels_fixes(&s, &lines, uri, &published, &in_range));
    // T2770: rate terms without a wake lag: name the surfaces that lag.
    out.extend(lag_fixes(&s, text, path, uri, &published, &in_range));
    // T2220: refused Mach values in a list: remove them.
    out.extend(mach_fixes(&s, &lines, uri, &published, &in_range));
    // T1948: sensitivity and derived paths that name no value of the model,
    // against its model paths.
    if let Some(avl) = &model {
        let model_paths = volar_io::avl::model_paths(avl);
        let unknown = |p: &str| volar_io::avl::model_value(avl, p).is_err();
        for (p, &line) in s.sensitivities.iter().zip(&s.sensitivity_lines) {
            if unknown(p) && in_range(line - 1) {
                out.extend(fixes_at(
                    &lines,
                    (line - 1, line - 1),
                    p,
                    (&model_paths, volar_io::avl::path_meant(avl, p)),
                    uri,
                    &published,
                ));
            }
        }
        out.extend(derived_fixes(&s, avl, place, &in_range));
    }
    out.extend(held_fixes(&s, text, path, uri, &published, &in_range));
    out.extend(idle_fast_fix(&s, text, path, uri, &published, &in_range));
    out.extend(idle_extend_fix(&s, path, uri, &published, &in_range));
    out
}

/// T3425: where `fast = true` changes nothing ([`idle_fast`]) and its line is in
/// range, the fix that takes the line out.
fn idle_fast_fix(
    s: &SweepFile,
    text: &str,
    path: Option<&std::path::Path>,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Option<lsp_types::CodeAction> {
    let note = idle_fast(s, path)?;
    let row = key_row(text, "fast").filter(|&r| in_range(r))?;
    without_row("`fast = true`", row, uri, published, |m| m == note)
}

/// T3693: where `extend_polars = true` carries nothing on, or no column reads it,
/// and its line is in range, the fix that takes the line out.
fn idle_extend_fix(
    s: &SweepFile,
    path: Option<&std::path::Path>,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Option<lsp_types::CodeAction> {
    let line = s.polars.as_ref().filter(|p| p.extend)?.extend_line;
    let row = line.checked_sub(1).filter(|&r| in_range(r))?;
    let refused = extended_polars(s, path).and_then(Result::err);
    if refused.is_none() && s.idle_extend().is_none() {
        return None;
    }
    without_row("`extend_polars = true`", row, uri, published, |m| {
        m == volar_io::sweep::EXTEND_NEEDS_STALL || refused.as_deref() == Some(m)
    })
}

/// The preferred fix that takes the line `row` (from 0), which holds `what`, out;
/// it answers the published diagnostics whose message is one of `its`.
fn without_row(
    what: &str,
    row: usize,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    its: impl Fn(&str) -> bool,
) -> Option<lsp_types::CodeAction> {
    let at = u32::try_from(row).ok()?;
    let edit = lsp_types::TextEdit {
        range: lsp_types::Range::new(
            lsp_types::Position::new(at, 0),
            lsp_types::Position::new(at + 1, 0),
        ),
        new_text: String::new(),
    };
    let marks: Vec<Diagnostic> = published
        .iter()
        .filter(|d| its(&d.message))
        .cloned()
        .collect();
    Some(lsp_types::CodeAction {
        title: format!("Remove {what}"),
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        is_preferred: Some(true),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..lsp_types::WorkspaceEdit::default()
        }),
        diagnostics: (!marks.is_empty()).then_some(marks),
        ..lsp_types::CodeAction::default()
    })
}

/// T3249: for each `[output]` sensitivity on a line in range that is a
/// header value the base run case holds its own of, the fix that takes it out
/// of the list, with its step.
fn held_fixes(
    s: &SweepFile,
    text: &str,
    path: Option<&std::path::Path>,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let held = held_paths(s, path);
    let mut out = Vec::new();
    for (k, (p, &line)) in s.sensitivities.iter().zip(&s.sensitivity_lines).enumerate() {
        let Some(h) = held.iter().find(|h| h.path == p && in_range(line - 1)) else {
            continue;
        };
        let edit = crate::sweep_edit::without_sensitivity(text, k)
            .and_then(|new| crate::sweep_edit::minimal_edit(text, &new));
        let Some(edit) = edit else { continue };
        let marks: Vec<Diagnostic> = published
            .iter()
            .filter(|d| Some(&d.message) == h.sensitivity.as_ref())
            .cloned()
            .collect();
        out.push(lsp_types::CodeAction {
            title: format!("Remove `{p}` from the sensitivities"),
            kind: Some(lsp_types::CodeActionKind::QUICKFIX),
            is_preferred: Some(true),
            edit: Some(lsp_types::WorkspaceEdit {
                changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
                ..lsp_types::WorkspaceEdit::default()
            }),
            diagnostics: (!marks.is_empty()).then_some(marks),
            ..lsp_types::CodeAction::default()
        });
    }
    out
}

/// A header value that the base run case holds its own of, or (T3960) a name that
/// the sweep's `load_factor` sets or takes, with what `volar sweep` says to a
/// sweep over it (`None` where there is one, as for `Mach`, which sweeps the run
/// case's own) and to its sensitivity (`None` where nothing holds it).
struct Held {
    path: &'static str,
    swept: Option<String>,
    sensitivity: Option<String>,
}

/// T3249: every [`Held`] value of the sweep at `path`, those of the run case only
/// with a run file that has it. A sweep over a control or design variable
/// with such a name is one over that variable.
fn held_paths(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<Held> {
    let case = s.case.unwrap_or(1);
    let model = read_model(s, path);
    let named = |p: &str| {
        let of = |m: &volar_io::avl::AvlFile| {
            m.control_names().contains(&p) || m.design_names().contains(&p)
        };
        model.as_ref().is_some_and(of)
    };
    let names = volar_io::sweep::HELD_NAMES.iter().map(|(p, _)| *p);
    let of_case = holding_run(s, path).map_or(Vec::new(), |run| {
        (std::iter::once("Mach").chain(names))
            .map(|p| Held {
                path: p,
                swept: volar_io::sweep::held_refusal(p, case, &run).filter(|_| !named(p)),
                sensitivity: volar_io::sweep::held_sensitivity(p, case, &run),
            })
            .collect()
    });
    let flown = ["alpha", "qc2V", "CL", "Sref", "Cref"].map(|p| Held {
        path: p,
        swept: s.load_factor_sets(p).filter(|_| p != "CL" || !named(p)),
        sensitivity: s.load_factor_holds(p),
    });
    (of_case.into_iter().chain(flown))
        .filter(|h| h.swept.is_some() || h.sensitivity.is_some())
        .collect()
}

/// [`sweep_fixes`] of a file that `volar sweep` refuses to read: those of each
/// refused table that the editor marks (T3082). T2294: an unknown key: the
/// nearest accepted keys of its table; T2930: a derived value's expression
/// with a parameter a letter off; T2699: a wake lag without its rate terms;
/// T2947: a wrong parameter that an expression names rightly; and the other
/// parameter and derived paths that the model doesn't know.
fn refused_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&std::path::Path>,
    (first, last): (u32, u32),
) -> Vec<lsp_types::CodeAction> {
    let dir = path.and_then(std::path::Path::parent);
    let mut fixes = Vec::new();
    for e in &volar_io::sweep::sweep_refusals(text, dir) {
        fixes.extend(key_fixes(text, uri, e, first, last));
        fixes.extend(expr_fix(text, uri, e, first, last));
        fixes.extend(output_key_fixes(text, uri, e, first, last).unwrap_or_default());
    }
    let wrong = dir.and_then(|d| wrong_parameter(text, d));
    if let Some(w) = &wrong {
        fixes.extend(wrong_parameter_fix(text, uri, w, (first, last)));
    }
    let Some(mut s) = volar_io::sweep::readable_tables(text) else {
        return fixes;
    };
    let named = |p: &volar_io::sweep::Parameter| wrong.as_ref().is_none_or(|w| w.path != p.path);
    s.parameters.retain(named);
    let lines: Vec<&str> = text.lines().collect();
    let in_range = |row: usize| row >= first as usize && row <= last as usize;
    let published = sweep_diagnostics_at(text, path);
    let place = (&*lines, uri, &*published);
    if let Some(avl) = &read_model(&s, path) {
        let of = parameter_fixes(&s, path, Some(avl), place, &in_range);
        fixes.extend(of.into_iter().filter(|f| f.diagnostics.is_some()));
        fixes.extend(derived_fixes(&s, avl, place, &in_range));
    }
    fixes
}

/// The lines of a sweep file, its address and its marks.
type Place<'a> = (&'a [&'a str], &'a lsp_types::Uri, &'a [Diagnostic]);

/// T1947: the quick fixes of the parameters of `s` that are none of
/// `volar/sweep`'s `paths`, on their `path` line or their table's header.
fn parameter_fixes(
    s: &SweepFile,
    path: Option<&std::path::Path>,
    model: Option<&volar_io::avl::AvlFile>,
    (lines, uri, published): Place<'_>,
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let paths = parameter_paths(s, path);
    let holds = holding_run(s, path).is_some();
    let named = model.map(|m| [m.control_names(), m.design_names()].concat());
    let named = named.unwrap_or_default();
    let mut out = Vec::new();
    for p in &s.parameters {
        // T3242: the run case's name for a header value it holds.
        let mut held = volar_io::sweep::HELD_NAMES.iter();
        let held = held.find(|(n, _)| holds && *n == p.path && !named.contains(n));
        let own = held.map(|(_, own)| (*own).to_string());
        if own.is_none() && paths.contains(&p.path) {
            continue;
        }
        // T2922: the name its refusal offers.
        let meant = model.and_then(|avl| {
            if volar_io::avl::is_model_path(&p.path) {
                volar_io::avl::path_meant(avl, &p.path)
            } else {
                let (controls, designs) = (avl.control_names(), avl.design_names());
                volar_io::sweep::parameter_meant(&p.path, &controls, &designs)
            }
        });
        // The `path = "..."` line of this `[[parameter]]` table.
        let quoted = format!("\"{}\"", p.path);
        let row = (p.line..lines.len()).find(|&r| {
            let l = lines[r].trim_start();
            l.starts_with("path") && l.contains(&quoted)
        });
        let known = own.as_ref().map_or(&*paths, std::slice::from_ref);
        // T2612: from the header too, which the diagnostic marks.
        if let Some(row) = row.filter(|&r| in_range(r) || in_range(p.line - 1)) {
            out.extend(fixes_at(
                lines,
                (row, p.line - 1),
                &p.path,
                (known, own.clone().or(meant)),
                uri,
                published,
            ));
        }
    }
    out
}

/// T1948: and of its derived paths that name no value of the model `avl`.
fn derived_fixes(
    s: &SweepFile,
    avl: &volar_io::avl::AvlFile,
    (lines, uri, published): Place<'_>,
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let model_paths = volar_io::avl::model_paths(avl);
    let mut out = Vec::new();
    for d in &s.derived {
        if volar_io::avl::model_value(avl, &d.path).is_ok() {
            continue;
        }
        let quoted = format!("\"{}\"", d.path);
        let row = (d.line..lines.len()).find(|&r| {
            let l = lines[r].trim_start();
            l.starts_with("path") && l.contains(&quoted)
        });
        if let Some(row) = row.filter(|&r| in_range(r) || in_range(d.line - 1)) {
            out.extend(fixes_at(
                lines,
                (row, d.line - 1),
                &d.path,
                (&model_paths, volar_io::avl::path_meant(avl, &d.path)),
                uri,
                published,
            ));
        }
    }
    out
}

/// What a run-case (but `Mach`), control or design name sets, in the words
/// of the sweep file hover (T2270-T2275) and the path completion (T2280).
fn name_meaning(name: &str, controls: &[String], designs: &[String]) -> Option<&'static str> {
    Some(match name {
        "alpha" => "the angle of attack, in degrees",
        "beta" => "the sideslip angle, in degrees",
        "pb2V" => "the nondimensional roll rate p b/2V",
        "qc2V" => "the nondimensional pitch rate q c/2V",
        "rb2V" => "the nondimensional yaw rate r b/2V",
        // T2273.
        "CDo" => "the baseline drag coefficient added to CD, as the run case's CDo",
        // T3241.
        "X_cg" => {
            "the center of gravity's place aft, which is also the moment reference point, in the model file's length unit"
        }
        "Y_cg" => {
            "the center of gravity's place to the right, which is also the moment reference point, in the model file's length unit"
        }
        "Z_cg" => {
            "the center of gravity's place up, which is also the moment reference point, in the model file's length unit"
        }
        // T2274: the model's controls (T2275: then its design variables).
        n if controls.iter().any(|c| c == n) => "a control deflection of the model, in degrees",
        n if designs.iter().any(|d| d == n) => {
            "a design variable of the model: its sections' incidence change (times each DESIGN line's weight), in degrees"
        }
        // T2589: the trim targets (T1560), with AVL's signs for Cl and Cn.
        "CL" => "the lift coefficient the base run case trims to",
        "CY" => "the side-force coefficient the base run case trims to",
        "Cl" => {
            "the rolling-moment coefficient the base run case trims to, with the sign AVL prints"
        }
        "Cm" => "the pitching-moment coefficient the base run case trims to",
        "Cn" => {
            "the yawing-moment coefficient the base run case trims to, with the sign AVL prints"
        }
        _ => return None,
    })
}

/// T2589: the trim targets ([`volar_io::sweep::TARGET_NAMES`]) a parameter
/// of the sweep file `text` may name, in that order, for the `path` value
/// on line `at` (from 0). The file need not parse ([`typed_sweep`]).
fn typed_targets(text: &str, path: Option<&std::path::Path>, at: usize) -> Vec<&'static str> {
    let Some(s) = typed_sweep(text, at) else {
        return Vec::new();
    };
    volar_io::sweep::TARGET_NAMES
        .iter()
        .map(|&(n, _)| n)
        .filter(|n| target_error(n, &s, path).is_none())
        .collect()
}

/// The sweep file `text` with a value on line `at` (from 0) half typed: its
/// `[sweep]` table's `model`, `run` and `case` lines and the other
/// parameters' `path` lines. The file itself need not parse.
fn typed_sweep(text: &str, at: usize) -> Option<SweepFile> {
    let mut table = "";
    let mut head = String::from("[sweep]\n");
    // A parameter of its own, so that a file with only this one parses.
    let mut others = vec!["?"];
    for (k, l) in text.lines().enumerate() {
        let t = l.trim();
        if t.starts_with('[') {
            table = t;
            continue;
        }
        let Some((key, value)) = t.split_once('=') else {
            continue;
        };
        match (table, key.trim()) {
            ("[sweep]", "model" | "run" | "case" | "load_factor") => {
                head.push_str(t);
                head.push('\n');
            }
            ("[[parameter]]", "path") if k != at => {
                let name = value.split('"').nth(1).unwrap_or("");
                if !name.is_empty() && !others.contains(&name) {
                    others.push(name);
                }
            }
            _ => {}
        }
    }
    for name in others {
        head.push_str(&format!("[[parameter]]\npath = \"{name}\"\nvalues = [0]\n"));
    }
    volar_io::sweep::parse_sweep(&head).ok()
}

/// The flight phase categories and airplane classes `volar modes --levels`
/// takes, with MIL-F-8785C's meanings (1.3 and 1.2) (T2289).
pub const HQ_CATEGORIES: [(&str, &str); 3] = [
    (
        "A",
        "nonterminal phases needing rapid maneuvering, precise tracking or precise flight-path control",
    ),
    (
        "B",
        "nonterminal phases with gradual maneuvers, less precise tracking",
    ),
    ("C", "terminal phases: takeoff, approach, landing"),
];

/// See [`HQ_CATEGORIES`].
pub const HQ_CLASSES: [(&str, &str); 5] = [
    ("I", "small, light airplanes"),
    (
        "IIL",
        "medium weight, low-to-medium maneuverability, land-based",
    ),
    (
        "IIC",
        "medium weight, low-to-medium maneuverability, carrier-based",
    ),
    (
        "III",
        "large, heavy, low-to-medium maneuverability airplanes",
    ),
    ("IV", "high-maneuverability airplanes"),
];

/// T1603: the values of `[output]` `lag`, with what each means.
pub const LAG_AXES: [(&str, &str); 2] = [
    ("x", "the wake lag along x, Etkin's tail lag (the default)"),
    ("along", "the wake lag along the freestream"),
];

/// T2289: completion inside `hq_category = "`, `hq_class = "` and (T1603)
/// `lag = "` of the `[output]` table: [`HQ_CATEGORIES`], [`HQ_CLASSES`] or
/// [`LAG_AXES`].
pub fn sweep_levels_completion(
    text: &str,
    pos: lsp_types::Position,
) -> Vec<lsp_types::CompletionItem> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let Some(line) = lines.get(at) else {
        return Vec::new();
    };
    let units: Vec<u16> = line.encode_utf16().take(pos.character as usize).collect();
    let upto = String::from_utf16_lossy(&units);
    let open = |key: &str| {
        upto.trim_start()
            .strip_prefix(key)
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('='))
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('"'))
            .is_some_and(|r| !r.contains('"'))
    };
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))
        .map(|l| l.trim());
    if table != Some("[output]") {
        return Vec::new();
    }
    let list: &[(&str, &str)] = if open("hq_category") {
        &HQ_CATEGORIES
    } else if open("hq_class") {
        &HQ_CLASSES
    } else if open("lag") {
        &LAG_AXES
    } else {
        return Vec::new();
    };
    list.iter()
        .map(|(v, d)| lsp_types::CompletionItem {
            label: (*v).to_string(),
            kind: Some(lsp_types::CompletionItemKind::ENUM_MEMBER),
            detail: Some((*d).to_string()),
            ..Default::default()
        })
        .collect()
}

/// T2324: inlay hints of a sweep file that parses, on lines in `range`:
/// after the `[sweep]` header, how many points the sweep runs ("12
/// points", or "too many points" when the count does not fit a `usize`),
/// and after each `[[parameter]]` header, how many values it gives ("3
/// values"; none for a Latin-hypercube parameter, whose count is the
/// sweep's). Tooltips: the sampling (T2327) and the first values (T2328).
/// T2330: after each `[[derived]]` header, its value at the first point
/// ("= 2.5 at the first point"), when it evaluates (not with `lhs`).
pub fn sweep_inlay_hints(text: &str, range: lsp_types::Range) -> Vec<lsp_types::InlayHint> {
    sweep_inlay_hints_at(text, None, range)
}

/// [`sweep_inlay_hints`] of the sweep file at `path` (T2374): with a path
/// whose run file reads (named, or the model's companion), `case = N` in
/// `[sweep]` also gets the run case's title, its tooltip as the `case`
/// hover says it (`Run case 2: trimmed; trims alpha, elevator (from
/// sub.run).`); none for a case the file does not have. T2376: and
/// `model = "..."` the model's title, when it reads.
pub fn sweep_inlay_hints_at(
    text: &str,
    path: Option<&std::path::Path>,
    range: lsp_types::Range,
) -> Vec<lsp_types::InlayHint> {
    use lsp_types::{InlayHint, InlayHintLabel, Position};
    let Ok(s) = parse_sweep(text) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let plural = |n: usize, one: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {one}s")
        }
    };
    let mut wanted: Vec<(usize, String, Option<String>)> = Vec::new();
    if let Some(row) = lines.iter().position(|l| l.trim() == "[sweep]") {
        let label = s
            .point_count()
            .map_or_else(|| "too many points".to_string(), |n| plural(n, "point"));
        wanted.push((row, label, Some(count_tooltip(&s))));
    }
    for p in &s.parameters {
        let n = p.values.len();
        if n > 0 && p.line >= 1 {
            // T2328: its first values as the tooltip.
            wanted.push((
                p.line - 1,
                plural(n, "value"),
                Some(values_tooltip(&p.values)),
            ));
        }
    }
    // T2330: each `[[derived]]` value at the sweep's first point (each
    // parameter's first value; none with `lhs`, whose points are random).
    let first: Option<Vec<f64>> = s
        .parameters
        .iter()
        .map(|p| match &p.values {
            Values::List(v) => v.first().copied(),
            Values::Count { start, .. } | Values::Step { start, .. } => Some(*start),
            Values::Bounds { .. } => None,
        })
        .collect();
    if let Some(row) = first.filter(|_| !matches!(s.sampling, Sampling::Lhs { .. })) {
        // T2332: the points for the range tooltips, up to the cap.
        let points = s
            .point_count()
            .filter(|&n| n <= TOOLTIP_MAX_VALUES)
            .map(|_| s.points());
        for d in s.derived.iter().filter(|d| d.line >= 1) {
            if let Ok(x) = d.expr.eval(&row) {
                let tooltip = points.as_ref().map(|pts| derived_range(&d.expr, pts));
                wanted.push((d.line - 1, format!("= {x} at the first point"), tooltip));
            }
        }
    }
    // T2374: the base run case's title after `case = N`.
    if let Some(hint) = case_hint(&s, text, path) {
        wanted.push(hint);
    }
    // T2376: the model's title after `model = "..."`.
    if let Some(hint) = model_hint(&s, text, path) {
        wanted.push(hint);
    }
    // T2378: the mass file's item count and the run file's case count.
    wanted.extend(file_hints(text, path));
    wanted.sort();
    wanted
        .into_iter()
        .filter(|(row, _, _)| *row >= range.start.line as usize && *row <= range.end.line as usize)
        .filter_map(|(row, label, tooltip)| {
            let line = lines.get(row)?;
            Some(InlayHint {
                position: Position::new(row as u32, line.encode_utf16().count() as u32),
                label: InlayHintLabel::String(label),
                kind: None,
                text_edits: None,
                tooltip: tooltip.map(lsp_types::InlayHintTooltip::String),
                padding_left: Some(true),
                padding_right: None,
                data: None,
            })
        })
        .collect()
}

/// T2328: the tooltip of a `[[parameter]]` count hint: its first ten
/// values, then "and N more" (values in Rust's shortest round-trip form,
/// as `volar sweep --dry-run` prints them); past [`TOOLTIP_MAX_VALUES`]
/// values it lists none, so a huge step range costs nothing.
fn values_tooltip(v: &Values) -> String {
    let n = v.len();
    if n > TOOLTIP_MAX_VALUES {
        return format!("{n} values (too many to list)");
    }
    let values = v.values();
    let first: Vec<String> = values.iter().take(10).map(ToString::to_string).collect();
    let more = if n > 10 {
        format!(" and {} more", n - 10)
    } else {
        String::new()
    };
    format!("{}{more}", first.join(", "))
}

/// T2332: the tooltip of a derived value hint: "from MIN to MAX over the
/// N points" (or "N at every point"), and how many points it divides by
/// zero at, if any.
fn derived_range(expr: &volar_io::sweep::Expr, points: &[Vec<f64>]) -> String {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut zero = 0usize;
    for p in points {
        match expr.eval(p) {
            Ok(x) => {
                lo = lo.min(x);
                hi = hi.max(x);
            }
            Err(_) => zero += 1,
        }
    }
    let n = points.len();
    let mut s = if lo == hi {
        format!("{lo} at every point")
    } else {
        format!("from {lo} to {hi} over the {n} points")
    };
    if zero > 0 {
        s.push_str(&format!(
            "; divides by zero at {zero} point{}",
            if zero == 1 { "" } else { "s" }
        ));
    }
    s
}

/// The most values a parameter's count hint tooltip computes (T2328), and
/// (T2332) the most points a derived value's range tooltip evaluates.
pub const TOOLTIP_MAX_VALUES: usize = 100_000;

/// T2327: the tooltip of the `[sweep]` count hint: the sampling and how
/// the count comes about, "factorial: 3 x 2 (alpha x beta)", "zip: 5
/// values of each parameter together" or "lhs: 7 samples, seed 1".
fn count_tooltip(s: &SweepFile) -> String {
    match s.sampling {
        Sampling::Factorial => {
            let counts: Vec<String> = s
                .parameters
                .iter()
                .map(|p| p.values.len().to_string())
                .collect();
            let paths: Vec<&str> = s.parameters.iter().map(|p| p.path.as_str()).collect();
            format!("factorial: {} ({})", counts.join(" x "), paths.join(" x "))
        }
        Sampling::Zip => {
            let n = s.parameters.first().map_or(0, |p| p.values.len());
            format!("zip: {n} values of each parameter together")
        }
        Sampling::Lhs { samples, seed } => format!("lhs: {samples} samples, seed {seed}"),
    }
}

/// The samplings of `[sweep]` `sampling`, each with what it does
/// (docs/sweep.md's words): the completion (T2288) and the hover (T2322).
pub const SAMPLINGS: [(&str, &str); 3] = [
    ("factorial", "every combination (the default)"),
    ("zip", "the k-th values together; needs equal counts"),
    (
        "lhs",
        "a Latin hypercube; needs samples and seed, each parameter only start and stop",
    ),
];

/// T2288: completion inside `sampling = "` of the `[sweep]` table: the
/// three samplings, each with what it does (docs/sweep.md's words).
pub fn sweep_sampling_completion(
    text: &str,
    pos: lsp_types::Position,
) -> Vec<lsp_types::CompletionItem> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let Some(line) = lines.get(at) else {
        return Vec::new();
    };
    let units: Vec<u16> = line.encode_utf16().take(pos.character as usize).collect();
    let upto = String::from_utf16_lossy(&units);
    let inside = upto
        .trim_start()
        .strip_prefix("sampling")
        .map(str::trim_start)
        .and_then(|r| r.strip_prefix('='))
        .map(str::trim_start)
        .and_then(|r| r.strip_prefix('"'))
        .is_some_and(|r| !r.contains('"'));
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))
        .map(|l| l.trim());
    if !inside || table != Some("[sweep]") {
        return Vec::new();
    }
    SAMPLINGS
        .into_iter()
        .map(|(v, d)| lsp_types::CompletionItem {
            label: v.to_string(),
            kind: Some(lsp_types::CompletionItemKind::ENUM_MEMBER),
            detail: Some(d.to_string()),
            ..Default::default()
        })
        .collect()
}

/// What a sweep-file key sets (T2287), for the key completion's detail.
#[must_use]
pub fn key_detail(table: &str, key: &str) -> &'static str {
    match (table, key) {
        (_, "path") if table == "[[derived]]" => "the model path the expression sets",
        (_, "path") => "the run-case value, control, design variable or model path to sweep",
        ("[sweep]", "model") => "the .avl file, relative to the sweep file",
        ("[sweep]", "mass") => "the .mass file (mode columns need it)",
        ("[sweep]", "run") => "the .run file whose run case is swept",
        ("[sweep]", "case") => "the run case to sweep, from 1",
        ("[sweep]", "sampling") => "\"factorial\" (default), \"zip\" or \"lhs\"",
        ("[sweep]", "samples") => "the Latin-hypercube sample count (\"lhs\" only)",
        ("[sweep]", "seed") => "the Latin-hypercube seed (\"lhs\" only)",
        ("[sweep]", "max_points") => "the most points the sweep may have",
        ("[sweep]", "fast") => "true or false: the fast solve path",
        ("[sweep]", "load_factor") => {
            "every point is a pull-up with the lift at this many times the weight, wings level, at the run case's speed (volar trim --load-factor)"
        }
        ("[sweep]", "polars") => {
            "the section polars' side file, relative to the sweep file: every point trims with them (volar trim --polars)"
        }
        ("[sweep]", "karman_tsien") => {
            "true or false: the polars were measured at Mach 0, read them with the Karman-Tsien rule (with polars)"
        }
        ("[sweep]", "wave_drag") => {
            "add Lock's wave drag with this technology factor: 0.87, or 0.95 for supercritical sections (with polars)"
        }
        ("[sweep]", "extend_polars") => {
            "true or false: polars that end past stall go on to 90 deg for stall_margin, stalled_strips and made_up_strips (volar trim --extend-polars)"
        }
        (_, "values") => "an explicit list of values",
        (_, "start") => "the first value of a range",
        (_, "stop") => "the last value of a range",
        (_, "count") => "how many evenly spaced values, start and stop included",
        (_, "step") => "the step from start while not past stop",
        (_, "expr") => "an arithmetic expression of the sweep's values",
        (_, "columns") => "the CSV's output columns",
        (_, "csv") => "the CSV file to write",
        (_, "sensitivities") => "the model paths to differentiate by central differences",
        (_, "sensitivity_steps") => {
            "one positive step per sensitivity path (where sensitivity_tol starts, with it)"
        }
        (_, "sensitivity_tol") => {
            "halve the steps until the error bounds are within this fraction; adds an error(PATH) column per path"
        }
        (_, "hq_category") => "the MIL-F-8785C flight phase category: \"A\", \"B\" or \"C\"",
        (_, "hq_class") => "the MIL-F-8785C class: \"I\", \"IIL\", \"IIC\", \"III\" or \"IV\"",
        (_, "approximate") => {
            "true or false: the mode columns by Etkin's approximate expressions (volar modes --approximate)"
        }
        (_, "rate_terms") => {
            "true or false: the alpha-dot and beta-dot terms in the mode columns' system (volar modes --rate-terms)"
        }
        (_, "lag") => {
            "how rate_terms takes the wake lag: \"x\" (default) or \"along\" (the freestream)"
        }
        (_, "lag_pairs") => {
            "the surfaces that lag, as \"UPSTREAM:DOWNSTREAM\" names, whatever their COMPONENTs (with rate_terms, not with lag)"
        }
        (_, "kappa") => {
            "Korn's technology factor for past_mcr: 0.87 (default) or 0.95 for supercritical sections"
        }
        _ => "",
    }
}

/// T2287: completion of a key at the start of a line of the sweep file
/// `text`: the keys of the table the line is in (`volar_io::sweep`'s
/// accepted keys, in the parser's order) that the table doesn't hold yet,
/// each with [`key_detail`]. Empty on a line with `=`, a table header, or
/// before any table.
pub fn sweep_key_completion(
    text: &str,
    pos: lsp_types::Position,
) -> Vec<lsp_types::CompletionItem> {
    use volar_io::sweep::{DERIVED_KEYS, OUTPUT_KEYS, PARAMETER_KEYS, SWEEP_KEYS};
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let line = lines.get(at).copied().unwrap_or("");
    let units: Vec<u16> = line.encode_utf16().take(pos.character as usize).collect();
    let upto = String::from_utf16_lossy(&units);
    let word = upto.trim_start();
    if !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Vec::new();
    }
    let Some(header) = lines[..at.min(lines.len())]
        .iter()
        .rposition(|l| l.trim_start().starts_with('['))
    else {
        return Vec::new();
    };
    let table = lines[header].trim();
    let keys: &[&str] = match table {
        "[sweep]" => &SWEEP_KEYS,
        "[[parameter]]" => &PARAMETER_KEYS,
        "[[derived]]" => &DERIVED_KEYS,
        "[output]" => &OUTPUT_KEYS,
        _ => return Vec::new(),
    };
    // The keys this table already holds (up to the next header).
    let held: Vec<&str> = lines[header + 1..]
        .iter()
        .enumerate()
        .take_while(|(_, l)| !l.trim_start().starts_with('['))
        .filter(|&(i, _)| header + 1 + i != at)
        .filter_map(|(_, l)| l.split_once('=').map(|(k, _)| k.trim()))
        .collect();
    keys.iter()
        .filter(|k| !held.contains(k))
        .map(|k| lsp_types::CompletionItem {
            label: (*k).to_string(),
            kind: Some(lsp_types::CompletionItemKind::PROPERTY),
            detail: Some(key_detail(table, k).to_string()),
            insert_text: Some(format!("{k} = ")),
            ..Default::default()
        })
        .collect()
}

/// T2280: completion inside a `path = "..."` value of the sweep file at
/// `path`: every name a parameter may set (as `volar sweep` binds them, from the
/// model beside the file when it reads; the file need not parse: its
/// `model = "..."` line is enough), each with what it sets as its detail
/// (`Mach`: the run case's Mach number; model paths:
/// `volar_io::avl::key_meaning`). In a `[[derived]]` table, the model paths
/// only (T2282), as inside an open quote of the `[output]` table's
/// one-line `sensitivities = [...]` (T2283). A header value that the base
/// run case holds its own of, which `volar sweep` refuses, is left out
/// (T3249). Empty elsewhere.
pub fn sweep_path_completion(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Vec<lsp_types::CompletionItem> {
    let Some(line) = text.lines().nth(pos.line as usize) else {
        return Vec::new();
    };
    let units: Vec<u16> = line.encode_utf16().take(pos.character as usize).collect();
    let upto = String::from_utf16_lossy(&units);
    let value_of = |key: &str| {
        upto.trim_start()
            .strip_prefix(key)
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('='))
            .map(str::trim_start)
    };
    let inside = value_of("path")
        .and_then(|r| r.strip_prefix('"'))
        .is_some_and(|r| !r.contains('"'));
    // T2283: inside an open quote of a one-line `sensitivities = [...]`
    // (T2284: or `columns = [...]`).
    let in_list = |key: &str| {
        value_of(key)
            .and_then(|r| r.strip_prefix('['))
            .is_some_and(|r| !r.contains(']') && r.matches('"').count() % 2 == 1)
    };
    let sensitivity = in_list("sensitivities");
    let columns = in_list("columns");
    if !inside && !sensitivity && !columns {
        return Vec::new();
    }
    // The model name: from the parsed file, else its `model = "..."` line.
    let model_name = volar_io::sweep::parse_sweep(text)
        .map(|s| s.model)
        .ok()
        .or_else(|| {
            text.lines().find_map(|l| {
                let r = l.trim_start().strip_prefix("model")?.trim_start();
                let r = r.strip_prefix('=')?.trim_start().strip_prefix('"')?;
                Some(r[..r.find('"')?].to_string())
            })
        });
    let model = model_name.and_then(|m| read_model_named(std::path::Path::new(&m), path));
    let (controls, designs): (Vec<String>, Vec<String>) = model
        .as_ref()
        .map(|avl| {
            let names = |v: Vec<&str>| v.iter().map(|n| (*n).to_string()).collect();
            (names(avl.control_names()), names(avl.design_names()))
        })
        .unwrap_or_default();
    // T2282: a `[[derived]]` table's path is a model path only (T1927).
    let above: Vec<&str> = text.lines().take(pos.line as usize).collect();
    let table = above
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))
        .map(|l| l.trim());
    if (sensitivity || columns) && table != Some("[output]") {
        return Vec::new();
    }
    if columns {
        let of_model = (model.as_ref()).map_or(Vec::new(), volar_io::sweep::part_columns);
        return (column_names().into_iter().chain(of_model))
            .map(|c| lsp_types::CompletionItem {
                detail: Some(column_meaning(&c)),
                label: c,
                kind: Some(lsp_types::CompletionItemKind::FIELD),
                ..Default::default()
            })
            .collect();
    }
    let derived = sensitivity || table == Some("[[derived]]");
    let mut names: Vec<String> = if derived {
        Vec::new()
    } else {
        RUN_CASE_NAMES.iter().map(|n| (*n).to_string()).collect()
    };
    if let Some(avl) = &model {
        if !derived {
            for n in controls.iter().chain(&designs) {
                if !names.contains(n) {
                    names.push(n.clone());
                }
            }
        }
        // T2589: the targets the base run case trims to.
        if !derived {
            for n in typed_targets(text, path, pos.line as usize) {
                if !names.iter().any(|m| m == n) {
                    names.push(n.to_string());
                }
            }
        }
        // T3249: not those that `volar sweep` refuses here.
        let typed = typed_sweep(text, pos.line as usize);
        let held = typed.map_or_else(Vec::new, |s| held_paths(&s, path));
        let refused = |p: &str| {
            let of = held.iter().find(|h| h.path == p);
            of.is_some_and(|h| match sensitivity {
                true => h.sensitivity.is_some(),
                false => h.swept.is_some(),
            })
        };
        names.retain(|p| !refused(p));
        for p in volar_io::avl::model_paths(avl) {
            if !names.contains(&p) && !refused(&p) {
                names.push(p);
            }
        }
    }
    names
        .into_iter()
        .map(|n| {
            let detail = if n == "Mach" {
                "the run case's Mach number (0 <= Mach < 1)".to_string()
            } else {
                name_meaning(&n, &controls, &designs)
                    .or_else(|| volar_io::avl::key_meaning(&n))
                    .unwrap_or("a value of the model")
                    .to_string()
            };
            lsp_types::CompletionItem {
                label: n,
                kind: Some(lsp_types::CompletionItemKind::VARIABLE),
                detail: Some(detail),
                ..Default::default()
            }
        })
        .collect()
}

/// T2612: makes each of `items` take the place of the whole quoted value
/// `pos` is in (up to `pos` when nothing closes it on its line). An editor
/// left to itself replaces a word only, so that `"Outer W` became
/// `"Outer Outer Wing.section5.chord` and `"WING.s` `"WING.WING.section1.chord`.
/// Nothing outside quotes, where the items are keys.
pub fn replace_quoted(
    text: &str,
    pos: lsp_types::Position,
    items: &mut [lsp_types::CompletionItem],
) {
    let Some(line) = text.lines().nth(pos.line as usize) else {
        return;
    };
    let units: Vec<u16> = line.encode_utf16().collect();
    let at = (pos.character as usize).min(units.len());
    let is = |c: u8| move |u: &u16| *u == u16::from(c);
    let quotes = units[..at].iter().copied().filter(is(b'"')).count();
    if quotes % 2 == 0 {
        return;
    }
    let open = units[..at].iter().rposition(is(b'"')).map_or(0, |q| q + 1);
    // A comma or bracket before the next quote: that one opens another value.
    let close = units[at..]
        .iter()
        .position(|u| b"\",]#".iter().any(|&c| is(c)(u)))
        .filter(|&n| units[at + n] == u16::from(b'"'))
        .map_or(at, |n| at + n);
    let range = lsp_types::Range::new(
        lsp_types::Position::new(pos.line, open as u32),
        lsp_types::Position::new(pos.line, close as u32),
    );
    for item in items {
        let new = item.insert_text.as_ref().unwrap_or(&item.label).clone();
        item.text_edit = Some(lsp_types::CompletionTextEdit::Edit(
            lsp_types::TextEdit::new(range, new),
        ));
    }
}

/// T2291: hover on a key (the word before `=`) of a known table:
/// [`key_detail`]'s meaning, over the key.
fn key_hover(text: &str, pos: lsp_types::Position) -> Option<lsp_types::Hover> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let line = *lines.get(at)?;
    let (left, _) = line.split_once('=')?;
    let key = left.trim();
    let start = line.find(key)?;
    let to16 = |b: usize| line[..b].encode_utf16().count() as u32;
    let (from, to) = (to16(start), to16(start + key.len()));
    if key.is_empty() || pos.character < from || pos.character > to {
        return None;
    }
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))?
        .trim();
    let detail = key_detail(table, key);
    if detail.is_empty() {
        return None;
    }
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::Markdown,
            value: format!("**{key}** ({table}): {detail}."),
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(at as u32, from),
            lsp_types::Position::new(at as u32, to),
        )),
    })
}

/// T2285: hover on a quoted item of the `[output]` table's one-line
/// `columns = [...]`: what the column holds ([`column_meaning`]), over the
/// item's text. Nothing for an unknown column.
fn column_hover(text: &str, pos: lsp_types::Position) -> Option<lsp_types::Hover> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let line = *lines.get(at)?;
    let rest = line.trim_start().strip_prefix("columns")?.trim_start();
    rest.strip_prefix('=')?;
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))?;
    if table.trim() != "[output]" {
        return None;
    }
    // The quoted items, by UTF-16 column.
    let units: Vec<u16> = line.encode_utf16().collect();
    let quotes: Vec<usize> = units
        .iter()
        .enumerate()
        .filter(|&(_, &u)| u == u16::from(b'"'))
        .map(|(i, _)| i)
        .collect();
    let ch = pos.character as usize;
    let (open, close) = quotes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[o, c]| (o, c))
        .find(|&(o, c)| o < ch && ch <= c)?;
    let name = String::from_utf16_lossy(&units[open + 1..close]);
    let meaning = column_meaning(&name);
    if meaning.is_empty() {
        return None;
    }
    let range = lsp_types::Range::new(
        lsp_types::Position::new(at as u32, (open + 1) as u32),
        lsp_types::Position::new(at as u32, close as u32),
    );
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::Markdown,
            value: format!("**{name}**: {meaning}."),
        }),
        range: Some(range),
    })
}

/// T2235: hover help on a `Mach` parameter's one-line `values = [...]`
/// line (T2269: or the `start` line of a `start`/`stop` range): the
/// subsonic range the Prandtl-Glauert correction takes and the values
/// outside it (as Rust prints them, the first ten and how many more),
/// which the solve refuses. T2270: on an `alpha` or `beta` parameter's
/// line, the unit (degrees) and the smallest and largest value (T2271:
/// also on `pb2V`, `qc2V` and `rb2V`, with the rate's meaning; T2273: and
/// `CDo`, naming a negative value). Nothing
/// elsewhere, for Latin-hypercube bounds, or when the file doesn't parse.
pub fn sweep_hover(text: &str, pos: lsp_types::Position) -> Option<lsp_types::Hover> {
    sweep_hover_at(text, None, pos)
}

/// [`sweep_hover`] for the sweep file at `path` (T2274): also on a control
/// (T2275: or design variable; T2277: or model path, with the model's own
/// value) parameter's line, when the model beside the sweep file reads and
/// names it.
pub fn sweep_hover_at(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    // T2291: a key's meaning where no value hover applies.
    sweep_value_hover_at(text, path, pos)
        .or_else(|| model_file_hover(text, path, pos))
        .or_else(|| hq_value_hover(text, pos))
        .or_else(|| number_value_hover(text, path, pos))
        .or_else(|| case_value_hover(text, path, pos))
        .or_else(|| trimmed_path_hover(text, path, pos))
        .or_else(|| key_hover(text, pos))
        .or_else(|| header_hover(text, pos))
}

/// T2297: the outline of a sweep file: one symbol per table header (the
/// file need not parse), over its lines up to the last non-blank one before
/// the next header; a `[[parameter]]` or `[[derived]]` table is named by its
/// `path` (the header when it has none), with the header as its detail.
#[allow(deprecated)] // `DocumentSymbol::deprecated` must still be filled in.
pub fn sweep_symbols(text: &str) -> Vec<lsp_types::DocumentSymbol> {
    use lsp_types::{DocumentSymbol, Position, Range, SymbolKind};
    let lines: Vec<&str> = text.lines().collect();
    let headers: Vec<usize> = (0..lines.len())
        .filter(|&r| lines[r].trim_start().starts_with('['))
        .collect();
    let utf16 = |s: &str| s.encode_utf16().count() as u32;
    headers
        .iter()
        .enumerate()
        .map(|(k, &row)| {
            let next = headers.get(k + 1).copied().unwrap_or(lines.len());
            let last = (row..next)
                .rev()
                .find(|&r| !lines[r].trim().is_empty())
                .unwrap_or(row);
            let header = lines[row].trim();
            let path = lines[row + 1..next].iter().find_map(|l| {
                let r = l.trim_start().strip_prefix("path")?.trim_start();
                let r = r.strip_prefix('=')?.trim_start().strip_prefix('"')?;
                Some(r[..r.find('"')?].to_string())
            });
            let (name, kind) = match header {
                "[[parameter]]" | "[[derived]]" => (
                    path.filter(|p| !p.is_empty())
                        .unwrap_or_else(|| header.to_string()),
                    SymbolKind::VARIABLE,
                ),
                _ => (header.to_string(), SymbolKind::NAMESPACE),
            };
            let start = Position::new(row as u32, 0);
            DocumentSymbol {
                name,
                detail: Some(header.to_string()),
                kind,
                tags: None,
                deprecated: None,
                range: Range::new(start, Position::new(last as u32, utf16(lines[last]))),
                selection_range: Range::new(start, Position::new(row as u32, utf16(lines[row]))),
                children: None,
            }
        })
        .collect()
}

/// T2302: completion inside `model = "`, `mass = "` or `run = "` of the
/// `[sweep]` table of the sweep file at `path`: the `.avl`, `.mass` or
/// `.run` files in its folder, sorted by name (T2303: then those of its sub
/// folders, one level down, as `sub/x.avl`). T2311: inside `csv = "` of
/// `[output]`, the sweep file's own name with `.csv` (for `.sweep.toml`
/// or `.toml`) first, then the `.csv` files the same way. T2318: for
/// `mass` and `run`, the `model` file's companion (same name, that
/// extension) comes first when it is there.
pub fn sweep_file_completion(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Vec<lsp_types::CompletionItem> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let (Some(line), Some(path)) = (lines.get(at), path) else {
        return Vec::new();
    };
    let units: Vec<u16> = line.encode_utf16().take(pos.character as usize).collect();
    let upto = String::from_utf16_lossy(&units);
    let Some((key, value)) = upto.split_once('=') else {
        return Vec::new();
    };
    let ext = match key.trim() {
        "model" => "avl",
        "mass" => "mass",
        "run" => "run",
        "polars" => "polars",
        "csv" => "csv",
        _ => return Vec::new(),
    };
    let open = value
        .trim_start()
        .strip_prefix('"')
        .is_some_and(|r| !r.contains('"'));
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))
        .map(|l| l.trim());
    // T2311: `csv` belongs to `[output]`, the others to `[sweep]`.
    let wanted = if ext == "csv" { "[output]" } else { "[sweep]" };
    if !open || table != Some(wanted) {
        return Vec::new();
    }
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let mut names = files_of_kind(dir, ext);
    // T2318: for `mass` and `run`, the model's companion first (named like
    // the `model` line's file), when it is there.
    if ext == "mass" || ext == "run" {
        let model = lines.iter().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            let v = v.trim();
            (k.trim() == "model" && v.len() > 1 && v.starts_with('"') && v.ends_with('"'))
                .then(|| v[1..v.len() - 1].to_string())
        });
        if let Some(model) = model {
            let p = std::path::Path::new(&model);
            let companion = p.with_extension(ext).to_string_lossy().replace('\\', "/");
            if let Some(k) = names.iter().position(|n| *n == companion) {
                let c = names.remove(k);
                names.insert(0, c);
            }
        }
    }
    // T2311: for `csv`, first the sweep file's own name with `.csv`.
    if ext == "csv" {
        let own = path.file_name().and_then(|n| n.to_str()).map(|n| {
            let stem = n
                .strip_suffix(".sweep.toml")
                .or_else(|| n.strip_suffix(".toml"))
                .unwrap_or(n);
            format!("{stem}.csv")
        });
        if let Some(own) = own {
            names.retain(|n| *n != own);
            names.insert(0, own);
        }
    }
    names
        .into_iter()
        .map(|n| lsp_types::CompletionItem {
            label: n,
            kind: Some(lsp_types::CompletionItemKind::FILE),
            ..Default::default()
        })
        .collect()
}

/// The files with extension `ext` (any case) in folder `dir`, sorted by
/// name, then (T2303) those of its sub folders, one level down, as
/// `sub/x.avl` (T2313: shared by the completion and the quick fixes).
pub(crate) fn files_of_kind(dir: &std::path::Path, ext: &str) -> Vec<String> {
    let files = |d: &std::path::Path, prefix: &str| -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(d) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                std::path::Path::new(n)
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case(ext))
            })
            .map(|n| format!("{prefix}{n}"))
            .collect();
        names.sort();
        names
    };
    let mut names = files(dir, "");
    let mut subs: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    subs.sort();
    for s in subs {
        names.extend(files(&dir.join(&s), &format!("{s}/")));
    }
    names
}

/// T2313: for each `[sweep]` model, mass or run name on lines
/// `first..=last` whose file does not read (the diagnostic of T1739), the
/// nearest names (edit distance up to 2, at most three) among the files of
/// that kind beside the sweep file ([`files_of_kind`]), each replacing the
/// name inside its quotes; a lone candidate is the preferred fix, and the
/// likely file that the diagnostic names (T3520) comes first.
fn file_name_fixes(
    s: &SweepFile,
    lines: &[&str],
    path: Option<&std::path::Path>,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let Some(path) = path else {
        return Vec::new();
    };
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let mut out = Vec::new();
    for (what, _, message) in file_errors(s, Some(path)) {
        let Some(message) = message else { continue };
        let (name, line, ext) = match what {
            "model" => (Some(&s.model), s.model_line, "avl"),
            "mass" => (s.mass.as_ref(), s.mass_line, "mass"),
            "polars" => match &s.polars {
                Some(p) => (Some(&p.file), p.line, "polars"),
                None => continue,
            },
            // T3682: another file is no cure for polars that end too early.
            "extend_polars" => continue,
            _ => (s.run.as_ref(), s.run_line, "run"),
        };
        let Some(name) = name else { continue };
        if line == 0 || !in_range(line - 1) {
            continue;
        }
        let known = files_of_kind(dir, ext);
        let missing = !dir.join(name).exists();
        let likely = (missing
            .then(|| volar_io::text::likely(dir, &dir.join(name)))
            .flatten())
        .filter(|n| !n.contains(['"', '\\']));
        let fixed: Vec<Diagnostic> = published
            .iter()
            .filter(|d| d.range.start.line as usize == line - 1 && d.message == message)
            .cloned()
            .collect();
        for mut action in fixes_at(
            lines,
            (line - 1, line - 1),
            name,
            (&known, likely),
            uri,
            published,
        ) {
            action.diagnostics = Some(fixed.clone());
            out.push(action);
        }
    }
    out
}

/// T3522: one fix for all of the missing files that have a likely one (T3520),
/// two or more, from the `fixes` of [`file_name_fixes`] of the whole file.
fn all_files_fix(
    fixes: Vec<lsp_types::CodeAction>,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Option<lsp_types::CodeAction> {
    let likely = |fix: &lsp_types::CodeAction| {
        let mut own = fix.diagnostics.iter().flatten();
        fix.is_preferred == Some(true) && own.any(|d| d.message.contains("; there is "))
    };
    let edits = (fixes.into_iter().filter(likely))
        .filter_map(|fix| fix.edit?.changes?.remove(uri))
        .flatten()
        .collect();
    let here = |range: &lsp_types::Range| in_range(range.start.line as usize);
    let edits = crate::renames::all_at_once(edits, here);
    crate::renames::likely_files_fix(uri, edits, published)
}

/// T2300: links on the file names of a sweep file in folder `dir`: the
/// `[sweep]` table's `model`, `mass`, `run` and `polars` and the `[output]` table's
/// `csv`, over the name inside its quotes, to the file beside the sweep
/// file when it exists (the file need not parse).
pub fn sweep_links(text: &str, dir: &std::path::Path) -> Vec<lsp_types::DocumentLink> {
    let mut out = Vec::new();
    let mut table = "";
    for (row, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            table = trimmed;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let wanted = match table {
            "[sweep]" => ["model", "mass", "run", "polars"].contains(&key),
            "[output]" => key == "csv",
            _ => false,
        };
        if !wanted {
            continue;
        }
        let Some(open) = value.find('"') else {
            continue;
        };
        let Some(len) = value[open + 1..].find('"') else {
            continue;
        };
        let name = &value[open + 1..open + 1 + len];
        let path = dir.join(name);
        if name.is_empty() || !path.is_file() {
            continue;
        }
        let Some(target) = diagnostics::path_to_uri(&path) else {
            continue;
        };
        let start = line.len() - value.len() + open + 1;
        let utf16 = |b: usize| line[..b].encode_utf16().count() as u32;
        // T2403: the name hover's words (title and counts) as tooltip;
        // the hover reads only the folder of the sweep file's path.
        let at = lsp_types::Position::new(row as u32, utf16(start));
        let tooltip = match model_file_hover(text, Some(&dir.join("sweep.toml")), at) {
            Some(lsp_types::Hover {
                contents: lsp_types::HoverContents::Markup(m),
                ..
            }) => m.value,
            _ => name.to_string(),
        };
        out.push(lsp_types::DocumentLink {
            range: lsp_types::Range::new(
                lsp_types::Position::new(row as u32, utf16(start)),
                lsp_types::Position::new(row as u32, utf16(start + name.len())),
            ),
            target: Some(target),
            tooltip: Some(tooltip),
            data: None,
        });
    }
    out
}

/// T2299: folding ranges of a sweep file: each table of [`sweep_symbols`]
/// that spans more than its header line, from the header to its last
/// non-blank line.
pub fn sweep_folding(text: &str) -> Vec<lsp_types::FoldingRange> {
    sweep_symbols(text)
        .into_iter()
        .filter(|s| s.range.end.line > s.range.start.line)
        .map(|s| lsp_types::FoldingRange {
            start_line: s.range.start.line,
            end_line: s.range.end.line,
            kind: Some(lsp_types::FoldingRangeKind::Region),
            ..Default::default()
        })
        .collect()
}

/// T2305: hover on the `[sweep]` table's `model` file name: the model's
/// title and its surface and body counts when it reads and parses, else
/// why not (the message `volar sweep` would give for a missing file).
/// T2306: on `mass`, the units and item count ([`mass_meaning`]); on
/// `run`, the run cases ([`run_meaning`]). T2309: on the `[output]`
/// table's `csv` name, its rows below the header and its size, or that it
/// is not written yet.
fn model_file_hover(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    let path = path?;
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let line = *lines.get(at)?;
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))?
        .trim();
    let known = match table {
        "[sweep]" => matches!(key, "model" | "mass" | "run" | "polars"),
        "[output]" => key == "csv",
        _ => false,
    };
    if !known {
        return None;
    }
    let open = value.find('"')?;
    let len = value[open + 1..].find('"')?;
    let name = &value[open + 1..open + 1 + len];
    let start = line.len() - value.len() + open + 1;
    let to16 = |b: usize| line[..b].encode_utf16().count() as u32;
    let (from, to) = (to16(start), to16(start + name.len()));
    if pos.character < from || pos.character > to {
        return None;
    }
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let file = dir.join(name);
    let body = match std::fs::read(&file) {
        // T2309: the output file, which may not be written yet.
        Err(_) if key == "csv" => format!("{name}: not written yet (`volar sweep` writes it)"),
        Ok(bytes) if key == "csv" => {
            let text = String::from_utf8_lossy(&bytes);
            let rows = text
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
                .saturating_sub(1);
            let b = bytes.len();
            format!(
                "{name}: {rows} row{} below the header ({b} byte{}).",
                if rows == 1 { "" } else { "s" },
                if b == 1 { "" } else { "s" }
            )
        }
        // T2308: the words of the diagnostic `volar sweep` gives (T1739).
        Err(e) => format!("{key} file {}: {e}", file.display()),
        Ok(bytes) if key == "mass" => mass_meaning(name, &bytes),
        Ok(bytes) if key == "run" => run_meaning(&lines[..at], dir, name, &bytes),
        Ok(bytes) if key == "polars" => polars_meaning(name, &String::from_utf8_lossy(&bytes)),
        Ok(bytes) => {
            let folder = file.parent().unwrap_or(std::path::Path::new(""));
            match volar_io::avl::parse_avl_bytes_in_checking(&bytes, folder, |_| Ok(())) {
                Ok(avl) => {
                    let n = |k: usize, one: &str, many: &str| {
                        format!("{k} {}", if k == 1 { one } else { many })
                    };
                    format!(
                        "{}: {}, {}.",
                        avl.header.title.trim(),
                        n(avl.surfaces.len(), "surface", "surfaces"),
                        n(avl.bodies.len(), "body", "bodies")
                    )
                }
                Err(e) => format!("{name}: {}", e.message),
            }
        }
    };
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::PlainText,
            value: body,
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(at as u32, from),
            lsp_types::Position::new(at as u32, to),
        )),
    })
}

/// T2267: hover on the value of `[output]` `hq_category` or `hq_class`:
/// "Category A: ..." or "Class IIL: ..." in the words of the completion
/// ([`HQ_CATEGORIES`], [`HQ_CLASSES`]; MIL-F-8785C 1.3 and 1.2). A value
/// that is none of them gets no hover (the parser's error names them).
/// T2322: on `[sweep]` `sampling`, "Sampling zip: ..." ([`SAMPLINGS`]).
fn hq_value_hover(text: &str, pos: lsp_types::Position) -> Option<lsp_types::Hover> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let line = *lines.get(at)?;
    let (key, value) = line.split_once('=')?;
    // T2322: also `[sweep]` `sampling`.
    let (list, what, wanted): (&[(&str, &str)], _, _) = match key.trim() {
        "hq_category" => (&HQ_CATEGORIES, "Category", "[output]"),
        "hq_class" => (&HQ_CLASSES, "Class", "[output]"),
        "sampling" => (&SAMPLINGS, "Sampling", "[sweep]"),
        _ => return None,
    };
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))?;
    if table.trim() != wanted {
        return None;
    }
    let open = value.find('"')?;
    let len = value[open + 1..].find('"')?;
    let name = &value[open + 1..open + 1 + len];
    let start = line.len() - value.len() + open + 1;
    let to16 = |b: usize| line[..b].encode_utf16().count() as u32;
    let (from, to) = (to16(start), to16(start + name.len()));
    if pos.character < from || pos.character > to {
        return None;
    }
    let (_, meaning) = list.iter().find(|(v, _)| *v == name)?;
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::PlainText,
            value: match what {
                "Category" => format!("{what} {name}: {meaning} (MIL-F-8785C 1.3)."),
                "Class" => format!("{what} {name}: {meaning} (MIL-F-8785C 1.2)."),
                _ => format!("{what} {name}: {meaning}."),
            },
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(at as u32, from),
            lsp_types::Position::new(at as u32, to),
        )),
    })
}

/// T2335: hover on the value of `[sweep]` `samples`, `seed`, `max_points`
/// or `fast` in a file that parses: what it does here (`samples` and
/// `seed` parse only with `lhs`); `max_points` names this sweep's point
/// count, and `fast` says when it is for the sensitivities alone (T3397).
fn number_value_hover(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let line = *lines.get(at)?;
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    if !matches!(key, "samples" | "seed" | "max_points" | "fast") {
        return None;
    }
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))?;
    if table.trim() != "[sweep]" {
        return None;
    }
    let token = value.split('#').next()?.trim();
    if token.is_empty() {
        return None;
    }
    let start = line.len() - value.len() + value.find(token)?;
    let to16 = |b: usize| line[..b].encode_utf16().count() as u32;
    let (from, to) = (to16(start), to16(start + token.len()));
    if pos.character < from || pos.character > to {
        return None;
    }
    let s = parse_sweep(text).ok()?;
    let body = match (key, s.sampling) {
        ("samples", Sampling::Lhs { samples, .. }) => format!("{samples} Latin-hypercube points."),
        ("seed", Sampling::Lhs { .. }) => {
            "Seeds the Latin hypercube: the same seed gives the same points on every system."
                .to_string()
        }
        // The parser refuses `samples` and `seed` with another sampling.
        ("samples" | "seed", _) => return None,
        ("max_points", _) => {
            let max = s.max_points?;
            let has = s
                .point_count()
                .map_or_else(|| format!("more than {}", usize::MAX), |n| n.to_string());
            format!("`volar sweep` refuses more than {max} points; this sweep has {has}.")
        }
        _ => {
            let own = match s.fast? {
                true => "The sweep solves on the fast path unless `--exact` is given.",
                false => "The sweep solves on the exact path unless `--fast` is given.",
            };
            match exact_points(&s, path) {
                Some(more) => format!("{own} {more}"),
                None => own.to_string(),
            }
        }
    };
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::PlainText,
            value: body,
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(at as u32, from),
            lsp_types::Position::new(at as u32, to),
        )),
    })
}

/// T2338: completion after `case =` in `[sweep]` of the sweep file at
/// `path`: the run cases of the run file `volar sweep` reads (as the
/// hover's, T2337), each number a label with its title as the detail.
/// Needs the rest of the file to parse (with the `case` line taken out).
pub fn sweep_case_completion(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Vec<lsp_types::CompletionItem> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let Some(line) = lines.get(at) else {
        return Vec::new();
    };
    let units: Vec<u16> = line.encode_utf16().take(pos.character as usize).collect();
    let upto = String::from_utf16_lossy(&units);
    let Some((key, value)) = upto.split_once('=') else {
        return Vec::new();
    };
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))
        .map(|l| l.trim());
    if key.trim() != "case"
        || !value.trim().chars().all(|c| c.is_ascii_digit())
        || table != Some("[sweep]")
    {
        return Vec::new();
    }
    // The file without the line being typed, which may not parse yet.
    let rest: String = lines
        .iter()
        .enumerate()
        .filter(|&(k, _)| k != at)
        .map(|(_, l)| format!("{l}\n"))
        .collect();
    let Ok(s) = parse_sweep(&rest) else {
        return Vec::new();
    };
    let uses = used_files(&s, path);
    used_cases(&s, path, uses[1].as_deref())
        .iter()
        .filter_map(|c| {
            Some(lsp_types::CompletionItem {
                label: c["number"].as_u64()?.to_string(),
                kind: Some(lsp_types::CompletionItemKind::VALUE),
                // T2348: and its trim.
                detail: c["title"].as_str().map(|t| match trim_words(c) {
                    Some(w) => format!("{t} ({w})"),
                    None => t.to_string(),
                }),
                ..Default::default()
            })
        })
        .collect()
}

/// T2350: hover on a `[[parameter]]` `path` value that the base run case
/// (`case`, default 1) trims: at each point the sweep sets that variable
/// directly, as `volar trim` sets its options, so its trim is dropped
/// (`volar_aero::sweep::sweep_file_csv_trimmed`).
fn trimmed_path_hover(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let line = *lines.get(at)?;
    let (key, value) = line.split_once('=')?;
    if key.trim() != "path" {
        return None;
    }
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))?;
    if table.split('#').next()?.trim() != "[[parameter]]" {
        return None;
    }
    let open = value.find('"')?;
    let len = value[open + 1..].find('"')?;
    let name = &value[open + 1..open + 1 + len];
    let start = line.len() - value.len() + open + 1;
    let to16 = |b: usize| line[..b].encode_utf16().count() as u32;
    let (from, to) = (to16(start), to16(start + name.len()));
    if pos.character < from || pos.character > to {
        return None;
    }
    let s = parse_sweep(text).ok()?;
    let message = trimmed_paths(&s, path)
        .into_iter()
        .find(|(p, _)| p == name)
        .map(|(_, m)| m)?;
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::PlainText,
            value: message,
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(at as u32, from),
            lsp_types::Position::new(at as u32, to),
        )),
    })
}

/// T3397: that the fast path is not for the points of this sweep: where the
/// base run case trims, with section polars, or (T3421) for an output column
/// that needs it, each goes through AVL's trim loop
/// (`volar_aero::sweep::sweep_file_csv_trimmed`). `None` otherwise.
fn exact_points(s: &SweepFile, path: Option<&std::path::Path>) -> Option<String> {
    let why = exact_why(s, path)?;
    let (first, rest) = why.split_at(1);
    let which = match s.fast_mesh_errors() {
        true => "the sensitivities and the mesh errors",
        false => "the sensitivities",
    };
    Some(format!(
        "{}{rest}: only {which} take the fast path here.",
        first.to_uppercase()
    ))
}

/// T3425: that this sweep's `fast = true` changes nothing, since every point is
/// solved exactly and it asks for no sensitivities and no mesh errors of moved
/// geometries (T3609): the words of `volar sweep`
/// (`volar_cli::sweep_trims::idle_fast`, T3406).
fn idle_fast(s: &SweepFile, path: Option<&std::path::Path>) -> Option<String> {
    if s.fast != Some(true) || !s.sensitivities.is_empty() || s.fast_mesh_errors() {
        return None;
    }
    let why = exact_why(s, path)?;
    Some(format!(
        "fast changes nothing here: {why}, and the sweep asks for no sensitivities"
    ))
}

/// Why every point of this sweep is solved exactly, for [`exact_points`] and
/// [`idle_fast`].
fn exact_why(s: &SweepFile, path: Option<&std::path::Path>) -> Option<String> {
    let number = s.case.unwrap_or(1);
    let uses = used_files(s, path);
    let cases = used_cases(s, path, uses[1].as_deref());
    let trims = |c: &Value| {
        let trim = c["trim"].as_array();
        c["number"].as_u64() == Some(number as u64) && trim.is_some_and(|t| !t.is_empty())
    };
    let why = if let Some(n) = s.load_factor {
        format!("at load_factor = {n} every point is trimmed exactly")
    } else if cases.iter().any(trims) {
        format!("run case {number} trims, so every point is trimmed exactly")
    } else if s.polars.is_some() {
        "with section polars every point is solved exactly".to_string()
    } else {
        // `volar_aero::sweep::exact_column`.
        let modes = &column_names()[OTHER_COLUMNS..];
        let exact = |c: &&String| modes.contains(*c) || volar_io::sweep::exact_only(c);
        let column = s.columns.iter().find(exact)?;
        format!("the column {column} has every point solved exactly")
    };
    Some(why)
}

/// The swept paths the base run case (`case`, default 1) trims, each with
/// the words of T2350's hover and T2352's diagnostic.
fn trimmed_paths(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<(String, String)> {
    let case = s.case.unwrap_or(1);
    let uses = used_files(s, path);
    let cases = used_cases(s, path, uses[1].as_deref());
    let Some(trim) = cases
        .iter()
        .find(|c| c["number"].as_u64() == Some(case as u64))
        .and_then(|c| c["trim"].as_array())
    else {
        return Vec::new();
    };
    s.parameters
        .iter()
        .filter(|p| {
            trim.iter()
                .filter_map(Value::as_str)
                .any(|v| s.drops_trim(&p.path, v))
        })
        .map(|p| {
            let name = &p.path;
            (
                name.clone(),
                format!(
                    "Run case {case} trims {name}; at each point the sweep sets {name} directly instead, so that trim is dropped."
                ),
            )
        })
        .collect()
}

/// T2348: "trims alpha, elevator" for a run case (`used_cases` entry)
/// whose trim drives variables, else `None`.
fn trim_words(case: &Value) -> Option<String> {
    let trim: Vec<&str> = case["trim"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    (!trim.is_empty()).then(|| format!("trims {}", trim.join(", ")))
}

/// T2340: the line (from 1) of `[sweep]` `case` and the message `volar
/// sweep` refuses it with ("run case 9: does not exist (7 read)", as
/// `volar_aero::sweep::RunSweepError::Base` writes it), when a run file
/// reads (named, or the model's companion) and has fewer cases.
fn case_error(
    s: &SweepFile,
    text: &str,
    path: Option<&std::path::Path>,
) -> Option<(usize, String)> {
    let case = s.case?;
    let run = used_files(s, path)[1].clone()?;
    let cases = used_cases(s, path, Some(&run));
    if cases.is_empty() || case <= cases.len() {
        return None;
    }
    let mut table = "";
    let line = text.lines().enumerate().find_map(|(k, l)| {
        let t = l.trim();
        if t.starts_with('[') {
            table = t;
            return None;
        }
        let key = l.split_once('=')?.0.trim();
        (table == "[sweep]" && key == "case").then_some(k + 1)
    })?;
    Some((
        line,
        format!("run case {case}: does not exist ({} read)", cases.len()),
    ))
}

/// T2374: the row (from 0) of `[sweep]` `case`, the run case's title and
/// the `case` hover's words, when a run file reads and has that case.
fn case_hint(
    s: &SweepFile,
    text: &str,
    path: Option<&std::path::Path>,
) -> Option<(usize, String, Option<String>)> {
    let case = s.case?;
    let run = used_files(s, path)[1].clone()?;
    let cases = used_cases(s, path, Some(&run));
    let c = cases
        .iter()
        .find(|c| c["number"].as_u64() == Some(case as u64))?;
    let title = c["title"].as_str().unwrap_or("").trim().to_string();
    let mut table = "";
    let row = text.lines().enumerate().find_map(|(k, l)| {
        let t = l.trim();
        if t.starts_with('[') {
            table = t;
            return None;
        }
        let key = l.split_once('=')?.0.trim();
        (table == "[sweep]" && key == "case").then_some(k)
    })?;
    let name = run
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let tooltip = format!(
        "Run case {case}: {title}{} (from {name}).",
        trim_words(c).map_or_else(String::new, |w| format!("; {w}"))
    );
    (!title.is_empty()).then_some((row, title, Some(tooltip)))
}

/// T2376: the row (from 0) of `[sweep]` `model`, the model's title and
/// the model-name hover's words (`Plane Vanilla: 3 surfaces, 0 bodies.`),
/// when the model beside the sweep file reads.
fn model_hint(
    s: &SweepFile,
    text: &str,
    path: Option<&std::path::Path>,
) -> Option<(usize, String, Option<String>)> {
    let dir = path?.parent().unwrap_or(std::path::Path::new(""));
    let file = dir.join(&s.model);
    let bytes = std::fs::read(&file).ok()?;
    let folder = file.parent().unwrap_or(std::path::Path::new(""));
    let avl = volar_io::avl::parse_avl_bytes_in_checking(&bytes, folder, |_| Ok(())).ok()?;
    let title = avl.header.title.trim().to_string();
    let mut table = "";
    let row = text.lines().enumerate().find_map(|(k, l)| {
        let t = l.trim();
        if t.starts_with('[') {
            table = t;
            return None;
        }
        let key = l.split_once('=')?.0.trim();
        (table == "[sweep]" && key == "model").then_some(k)
    })?;
    let n = |k: usize, one: &str, many: &str| format!("{k} {}", if k == 1 { one } else { many });
    let tooltip = format!(
        "{title}: {}, {}.",
        n(avl.surfaces.len(), "surface", "surfaces"),
        n(avl.bodies.len(), "body", "bodies")
    );
    (!title.is_empty()).then_some((row, title, Some(tooltip)))
}

/// T2378: the rows (from 0) of `[sweep]` `mass` and `run` naming a file
/// that reads, each with a short label ("11 mass items", "2 run cases")
/// and the name hover's words as the tooltip; none for a file that does
/// not read, or a run file AVL would read no case from. T2407: also the
/// `[output]` `csv` name of a written file ("2 rows", the rows below its
/// header).
fn file_hints(text: &str, path: Option<&std::path::Path>) -> Vec<(usize, String, Option<String>)> {
    let Some(dir) = path.map(|p| p.parent().unwrap_or(std::path::Path::new(""))) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut table = "";
    let mut out = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.starts_with('[') {
            table = t;
            continue;
        }
        let Some((key, value)) = l.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let csv = table == "[output]" && key == "csv";
        if !csv && (table != "[sweep]" || !matches!(key, "mass" | "run")) {
            continue;
        }
        let Some(open) = value.find('"') else {
            continue;
        };
        let Some(len) = value[open + 1..].find('"') else {
            continue;
        };
        let name = &value[open + 1..open + 1 + len];
        if name.is_empty() {
            continue;
        }
        let Ok(bytes) = std::fs::read(dir.join(name)) else {
            continue;
        };
        if csv {
            let b = l.len() - value.len() + open + 1;
            let at = lsp_types::Position::new(k as u32, l[..b].encode_utf16().count() as u32);
            let Some(lsp_types::Hover {
                contents: lsp_types::HoverContents::Markup(m),
                ..
            }) = model_file_hover(text, path, at)
            else {
                continue;
            };
            let rows = String::from_utf8_lossy(&bytes)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
                .saturating_sub(1);
            out.push((
                k,
                format!("{rows} row{}", if rows == 1 { "" } else { "s" }),
                Some(m.value),
            ));
            continue;
        }
        let (meaning, unit) = if key == "mass" {
            (mass_meaning(name, &bytes), "mass item")
        } else {
            (run_meaning(&lines[..k], dir, name, &bytes), "run case")
        };
        // The count right after "NAME: " (run) or after "; " (mass).
        let rest = meaning.strip_prefix(&format!("{name}: ")).unwrap_or("");
        let rest = if key == "mass" {
            rest.split_once("; ").map_or("", |(_, r)| r)
        } else {
            rest
        };
        let count: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let Ok(n) = count.parse::<usize>() else {
            continue;
        };
        if !rest[count.len()..].starts_with(&format!(" {unit}")) {
            continue;
        }
        let label = format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
        out.push((k, label, Some(meaning)));
    }
    out
}

/// T2341: for the run case diagnostic (T2340) on lines `first..=last`, a
/// preferred quick fix changing the number to the last run case the file
/// has ("Change to run case 7").
fn case_fixes(
    s: &SweepFile,
    text: &str,
    path: Option<&std::path::Path>,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let Some((line, message)) = case_error(s, text, path) else {
        return Vec::new();
    };
    if !in_range(line - 1) {
        return Vec::new();
    }
    let row = text.lines().nth(line - 1).unwrap_or("");
    let Some((key, value)) = row.split_once('=') else {
        return Vec::new();
    };
    let token = value.split('#').next().unwrap_or("").trim();
    let Some(at) = value.find(token).filter(|_| !token.is_empty()) else {
        return Vec::new();
    };
    let start = key.len() + 1 + at;
    let to16 = |b: usize| row[..b].encode_utf16().count() as u32;
    let range = lsp_types::Range::new(
        lsp_types::Position::new((line - 1) as u32, to16(start)),
        lsp_types::Position::new((line - 1) as u32, to16(start + token.len())),
    );
    let Some(last) = message
        .rsplit_once('(')
        .and_then(|(_, r)| r.split(' ').next())
        .and_then(|n| n.parse::<usize>().ok())
    else {
        return Vec::new();
    };
    let fixed: Vec<Diagnostic> = published
        .iter()
        .filter(|d| d.range.start.line as usize == line - 1 && d.message == message)
        .cloned()
        .collect();
    let edit = lsp_types::TextEdit::new(range, last.to_string());
    vec![lsp_types::CodeAction {
        title: format!("Change to run case {last}"),
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        diagnostics: Some(fixed),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..Default::default()
        }),
        is_preferred: Some(true),
        ..Default::default()
    }]
}

/// T2337: hover on the `[sweep]` `case` value of the sweep file at `path`:
/// that run case's number and title in the run file `volar sweep` reads
/// (the named `run`, else the model's companion), or that the file has no
/// such case, or that no run file reads.
fn case_value_hover(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    let line = *lines.get(at)?;
    let (key, value) = line.split_once('=')?;
    if key.trim() != "case" {
        return None;
    }
    let table = lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('['))?;
    if table.trim() != "[sweep]" {
        return None;
    }
    let token = value.split('#').next()?.trim();
    if token.is_empty() {
        return None;
    }
    let start = line.len() - value.len() + value.find(token)?;
    let to16 = |b: usize| line[..b].encode_utf16().count() as u32;
    let (from, to) = (to16(start), to16(start + token.len()));
    if pos.character < from || pos.character > to {
        return None;
    }
    let s = parse_sweep(text).ok()?;
    let case = s.case?;
    let uses = used_files(&s, path);
    let body = match uses[1].as_deref() {
        None => "No run file reads (the named one, or the model's companion).".to_string(),
        Some(run) => {
            let name = run
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let cases = used_cases(&s, path, Some(run));
            match cases
                .iter()
                .find(|c| c["number"].as_u64() == Some(case as u64))
            {
                Some(c) => format!(
                    "Run case {case}: {}{} (from {name}).",
                    c["title"].as_str().unwrap_or(""),
                    trim_words(c).map_or_else(String::new, |w| format!("; {w}"))
                ),
                None => format!(
                    "{name} has {} run case{}; there is no case {case}.",
                    cases.len(),
                    if cases.len() == 1 { "" } else { "s" }
                ),
            }
        }
    };
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::PlainText,
            value: body,
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(at as u32, from),
            lsp_types::Position::new(at as u32, to),
        )),
    })
}

/// T2306: what the `.mass` file `name` (its `bytes`) holds: its length,
/// mass and time units and how many mass items, and how many lines AVL
/// would skip.
fn mass_meaning(name: &str, bytes: &[u8]) -> String {
    let m = volar_io::mass::parse_mass_bytes(bytes);
    let unit = |q: &volar_io::mass::Quantity| format!("{} {}", q.value, q.unit);
    let items = m.items.len();
    let mut s = format!(
        "{name}: Lunit = {}, Munit = {}, Tunit = {}; {items} mass item{}",
        unit(&m.length_unit),
        unit(&m.mass_unit),
        unit(&m.time_unit),
        if items == 1 { "" } else { "s" }
    );
    match m.warnings.len() {
        0 => s.push('.'),
        1 => s.push_str(" (1 line AVL skips)."),
        w => s.push_str(&format!(" ({w} lines AVL skips).")),
    }
    s
}

/// T2994: what the section polars' side file `name` holds: how many sections
/// have a polar, by surface in the file's order, and whether simple sweep
/// theory is on. The surfaces and tables themselves `volar sweep` checks.
fn polars_meaning(name: &str, text: &str) -> String {
    let mut surfaces: Vec<(&str, usize)> = Vec::new();
    let mut swept = false;
    for l in text.lines().map(str::trim) {
        if l == "swept" {
            swept = true;
        } else if !l.is_empty()
            && !l.starts_with('#')
            && let Some((surface, _)) = l.split_once(',')
        {
            let surface = surface.trim();
            match surfaces.iter_mut().find(|(s, _)| *s == surface) {
                Some((_, n)) => *n += 1,
                None => surfaces.push((surface, 1)),
            }
        }
    }
    let total: usize = surfaces.iter().map(|(_, n)| n).sum();
    let each: Vec<String> = surfaces.iter().map(|(s, n)| format!("{s} {n}")).collect();
    format!(
        "{name}: section polars for {total} section{}{}{}.",
        if total == 1 { "" } else { "s" },
        if each.is_empty() {
            String::new()
        } else {
            format!(" ({})", each.join(", "))
        },
        if swept {
            "; simple sweep theory on"
        } else {
            ""
        }
    )
}

/// T2306: the run cases of the `.run` file `name` (its `bytes`), read
/// with the control names of the model that the `model` line in `before`
/// (the sweep file's lines above) names: "N run cases (1: title; ...)", the
/// first ten of them. Without a model that loads, or when AVL would stop
/// or reads no case, says so.
fn run_meaning(before: &[&str], dir: &std::path::Path, name: &str, bytes: &[u8]) -> String {
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunGetError, RunTables, read_run_bytes};
    let model = before.iter().rev().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "model").then(|| v.trim().trim_matches('"').to_string())
    });
    let Some(model) = model else {
        return format!("{name}: no model line above, so the control names are unknown");
    };
    let avl = dir.join(&model);
    let loaded = std::fs::read(&avl)
        .map_err(|e| e.to_string())
        .and_then(|b| volar_geom::input::load_avl_bytes(&b, dir).map_err(|e| e.to_string()));
    let file = match loaded {
        Ok(f) => f,
        Err(e) => return format!("{name}: the model {model} doesn't load: {e}"),
    };
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(bytes, &RunNames::new(&controls), &mut tables);
    match report.error {
        Some(RunGetError::AvlCrash { line }) => {
            return format!("{name}:{line}: a blank value or run-case index; AVL 3.52 stops here");
        }
        Some(RunGetError::ReadError { .. }) => {
            return format!("{name}: AVL reads no run case from it (a value that is not a number)");
        }
        None => {}
    }
    let n = tables.nrun;
    if n == 0 {
        return format!("{name}: no run cases");
    }
    let shown: Vec<String> = (0..n.min(10))
        .map(|i| {
            let title = tables.titles[i].as_deref().unwrap_or("").trim();
            format!("{}: {title}", i + 1).trim_end().to_string()
        })
        .collect();
    let more = if n > 10 {
        format!(" and {} more", n - 10)
    } else {
        String::new()
    };
    format!(
        "{name}: {n} run case{} ({}{more}).",
        if n == 1 { "" } else { "s" },
        shown.join("; ")
    )
}

/// What a sweep file's table does (T2292), for the hover on its header.
#[must_use]
pub fn table_meaning(header: &str) -> Option<&'static str> {
    Some(match header {
        "[sweep]" => {
            "the model, its mass and run files, the run case and how the points are sampled"
        }
        "[[parameter]]" => "one swept value: its path and its values (a list, or start and stop)",
        "[[derived]]" => "a model path set at every point from an expression of the swept values",
        "[output]" => {
            "the CSV's columns, its file, the sensitivities and the handling-qualities levels"
        }
        _ => return None,
    })
}

/// T2292: hover on a table header line: [`table_meaning`].
fn header_hover(text: &str, pos: lsp_types::Position) -> Option<lsp_types::Hover> {
    let line = text.lines().nth(pos.line as usize)?;
    let header = line.trim();
    let meaning = table_meaning(header)?;
    let start = line.find(header)?;
    let to16 = |b: usize| line[..b].encode_utf16().count() as u32;
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::Markdown,
            value: format!("**{header}**: {meaning}."),
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(pos.line, to16(start)),
            lsp_types::Position::new(pos.line, to16(start + header.len())),
        )),
    })
}

/// [`sweep_hover`] without the key hover (T2291): a values line's or a
/// column item's.
pub fn sweep_value_hover(text: &str, pos: lsp_types::Position) -> Option<lsp_types::Hover> {
    sweep_value_hover_at(text, None, pos)
}

/// [`sweep_hover_at`] without the key hover (T2291).
pub fn sweep_value_hover_at(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    column_hover(text, pos).or_else(|| values_hover(text, path, pos))
}

/// The values-line part of [`sweep_hover_at`].
fn values_hover(
    text: &str,
    path: Option<&std::path::Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    use volar_io::sweep::Values;
    let s = volar_io::sweep::parse_sweep(text).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let at = pos.line as usize;
    // T2275: and its design variables.
    let model = read_model(&s, path);
    let (controls, designs): (Vec<String>, Vec<String>) = model
        .as_ref()
        .map(|avl| {
            let names = |v: Vec<&str>| v.iter().map(|n| (*n).to_string()).collect();
            (names(avl.control_names()), names(avl.design_names()))
        })
        .unwrap_or_default();
    // The parameter whose `values = [...]` (or `start = ...`) line, before
    // the next table, is the hovered one.
    let (p, what) = s.parameters.iter().find_map(|p| {
        // T2277: a model path the model has.
        let in_model = || {
            volar_io::avl::is_model_path(&p.path)
                && model
                    .as_ref()
                    .is_some_and(|avl| volar_io::avl::model_value(avl, &p.path).is_ok())
        };
        if !RUN_CASE_NAMES.contains(&p.path.as_str())
            && !controls.contains(&p.path)
            && !designs.contains(&p.path)
            && !in_model()
            // T2589: a trim target of the base run case.
            && (volar_io::sweep::target_constraint(&p.path).is_none()
                || target_error(&p.path, &s, path).is_some())
        {
            return None;
        }
        let (key, what) = match &p.values {
            Values::List(_) => ("values", "list"),
            Values::Count { .. } | Values::Step { .. } => ("start", "range"),
            Values::Bounds { .. } => return None,
        };
        let row = (p.line..lines.len())
            .take_while(|&r| r == p.line || !lines[r].trim_start().starts_with('['))
            .find(|&r| {
                lines[r]
                    .trim_start()
                    .strip_prefix(key)
                    .is_some_and(|rest| rest.trim_start().starts_with('='))
            })?;
        (row == at && (key != "values" || lines[row].contains(']'))).then_some((p, what))
    })?;
    let values = p.values.values();
    let value = if p.path == "Mach" {
        // As `mach_warnings` (volar_aero::mach::prandtl_glauert's range).
        let outside: Vec<String> = values
            .iter()
            .filter(|&&m| !(0.0..1.0).contains(&m))
            .map(ToString::to_string)
            .collect();
        let tail = if outside.is_empty() {
            format!("Every value of this {what} is inside it.")
        } else {
            let more = if outside.len() > 10 {
                format!(" and {} more", outside.len() - 10)
            } else {
                String::new()
            };
            format!(
                "Outside it (the solve refuses these points): {}{more}.",
                outside[..outside.len().min(10)].join(", ")
            )
        };
        format!(
            "**Mach**: the Prandtl-Glauert correction takes the subsonic range 0 <= Mach < 1.\n\n{tail}"
        )
    } else {
        // T2271: the rates are nondimensional.
        let model_line;
        let name = match name_meaning(&p.path, &controls, &designs) {
            Some(m) => m,
            // T2277: a model path, with the model's own value.
            None => {
                let n = p.path.as_str();
                let now = model
                    .as_ref()
                    .and_then(|avl| volar_io::avl::model_value(avl, n).ok())
                    .unwrap_or(f64::NAN);
                // T2278: what the key sets.
                model_line = match volar_io::avl::key_meaning(n) {
                    Some(m) => format!("{m}, {now} in the model file"),
                    None => format!("a value of the model, {now} in the model file"),
                };
                &model_line
            }
        };
        let least = values.iter().copied().fold(f64::INFINITY, f64::min);
        let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let n = values.len();
        let count = if n == 1 {
            "1 value".to_string()
        } else {
            format!("{n} values")
        };
        // T2273: a negative baseline drag lowers CD.
        let negative = if p.path == "CDo" && least < 0.0 {
            " A negative CDo lowers CD."
        } else {
            ""
        };
        format!(
            "**{}**: {name}.\n\nThis {what}: {least} to {most} ({count}).{negative}",
            p.path
        )
    };
    let l = lines[at];
    let range = lsp_types::Range::new(
        lsp_types::Position::new(at as u32, 0),
        lsp_types::Position::new(at as u32, l.encode_utf16().count() as u32),
    );
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::Markdown,
            value,
        }),
        range: Some(range),
    })
}

/// T2220: for a `Mach` parameter whose one-line `values = [...]` list (on a
/// line in range) holds values outside 0 <= Mach < 1 and at least one
/// inside, a quick fix that rewrites the list with only the values inside
/// (as Rust prints them); it names the published Mach warnings. Nothing for
/// `start`/`stop` values, or when every value is refused.
fn mach_fixes(
    s: &SweepFile,
    lines: &[&str],
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let Some(p) = s.parameters.iter().find(|p| p.path == "Mach") else {
        return Vec::new();
    };
    let volar_io::sweep::Values::List(values) = &p.values else {
        return Vec::new();
    };
    // As `mach_warnings` (volar_aero::mach::prandtl_glauert's range).
    let ok = |m: f64| (0.0..1.0).contains(&m);
    let kept: Vec<String> = values
        .iter()
        .filter(|&&m| ok(m))
        .map(|m| m.to_string())
        .collect();
    if kept.is_empty() || kept.len() == values.len() {
        return Vec::new();
    }
    // The `values = [...]` line of this table (before the next table).
    let row = (p.line..lines.len())
        .take_while(|&r| r == p.line || !lines[r].trim_start().starts_with('['))
        .find(|&r| lines[r].trim_start().starts_with("values"));
    let Some(row) = row.filter(|&r| in_range(r)) else {
        return Vec::new();
    };
    let l = lines[row];
    let (Some(open), Some(close)) = (l.find('['), l.rfind(']')) else {
        return Vec::new();
    };
    let at = |c: usize| lsp_types::Position::new(row as u32, l[..c].encode_utf16().count() as u32);
    let edit = lsp_types::TextEdit::new(
        lsp_types::Range::new(at(open + 1), at(close)),
        kept.join(", "),
    );
    let fixes: Vec<Diagnostic> = published
        .iter()
        .filter(|d| {
            d.range.start.line as usize == p.line - 1 && d.message.contains("subsonic range")
        })
        .cloned()
        .collect();
    vec![lsp_types::CodeAction {
        title: "Remove the Mach values outside 0 <= Mach < 1".to_string(),
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..lsp_types::WorkspaceEdit::default()
        }),
        diagnostics: (!fixes.is_empty()).then_some(fixes),
        ..lsp_types::CodeAction::default()
    }]
}

/// T1951: the category and class pairs the level columns' quick fix offers:
/// flight phase category A, B and C for class II-L.
const LEVEL_FIXES: [(&str, &str); 3] = [("A", "IIL"), ("B", "IIL"), ("C", "IIL")];

/// T1951: for a level column (`LEVEL_COLUMNS`) on a line in range without
/// `hq_category`/`hq_class`, one quick fix per [`LEVEL_FIXES`] pair adding
/// both keys right after the `[output]` header; each names the published
/// diagnostics on that column's line that name it.
fn levels_fixes(
    s: &SweepFile,
    lines: &[&str],
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let mut columns = s.columns.iter().zip(&s.column_lines);
    let Some((column, &line)) =
        columns.find(|(c, l)| LEVEL_COLUMNS.contains(&c.as_str()) && in_range(**l - 1))
    else {
        return Vec::new();
    };
    if s.hq.is_some() {
        return Vec::new();
    }
    let named = format!("`{column}`");
    let Some(header) = lines.iter().position(|l| l.trim() == "[output]") else {
        return Vec::new();
    };
    let fixes: Vec<Diagnostic> = published
        .iter()
        .filter(|d| d.range.start.line as usize == line - 1 && d.message.contains(&named))
        .cloned()
        .collect();
    let at = lsp_types::Position::new(header as u32 + 1, 0);
    LEVEL_FIXES
        .iter()
        .map(|(cat, class)| {
            let text = format!("hq_category = \"{cat}\"\nhq_class = \"{class}\"\n");
            let edit = lsp_types::TextEdit::new(lsp_types::Range::new(at, at), text);
            lsp_types::CodeAction {
                title: format!("Add levels for category {cat}, class {class}"),
                kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                edit: Some(lsp_types::WorkspaceEdit {
                    changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
                    ..lsp_types::WorkspaceEdit::default()
                }),
                diagnostics: (!fixes.is_empty()).then(|| fixes.clone()),
                ..lsp_types::CodeAction::default()
            }
        })
        .collect()
}

/// [`parse_sweep`] of the sweep file at `path`, with the model beside it
/// (T2947).
fn parse_at(
    text: &str,
    path: Option<&std::path::Path>,
) -> Result<SweepFile, volar_io::sweep::SweepError> {
    match path.and_then(std::path::Path::parent) {
        Some(dir) => volar_io::sweep::parse_sweep_beside(text, dir),
        None => parse_sweep(text),
    }
}

/// T2947: the quick fix of the parameter `wrong`, on its `path` line or its
/// table's header: the name that the expression has.
fn wrong_parameter_fix(
    text: &str,
    uri: &lsp_types::Uri,
    wrong: &volar_io::sweep::WrongParameter,
    (first, last): (u32, u32),
) -> Vec<lsp_types::CodeAction> {
    let lines: Vec<&str> = text.lines().collect();
    let header = wrong.error.line - 1;
    let quoted = format!("\"{}\"", wrong.path);
    let row = (header..lines.len()).find(|&r| {
        let line = lines[r].trim_start();
        line.starts_with("path") && line.contains(&quoted)
    });
    let asked = |r: usize| (first as usize..=last as usize).contains(&r);
    let Some(row) = row.filter(|&r| asked(r) || asked(header)) else {
        return Vec::new();
    };
    let error = &wrong.error;
    let published =
        diagnostics::line_diagnostic(text, error.line, DiagnosticSeverity::ERROR, &error.message);
    let meant = Some(wrong.meant.clone());
    fixes_at(
        &lines,
        (row, header),
        &wrong.path,
        (&[], meant),
        uri,
        &[published],
    )
}

/// The file `name` of the sweep file at `path`: beside it, or as given when
/// it is absolute.
fn beside(path: &std::path::Path, name: &str) -> std::path::PathBuf {
    path.parent().unwrap_or(std::path::Path::new("")).join(name)
}

/// T3682: which angles of the section polars are made up by `extend_polars`
/// in the sweep file at `path`, as `volar sweep --dry-run --json` has it;
/// `None` without the key, or when the model or a polar does not read. The
/// error is `volar sweep`'s, for polars of which none can be carried on.
fn extended_polars(
    s: &SweepFile,
    path: Option<&std::path::Path>,
) -> Option<Result<Extended, String>> {
    let p = s.polars.as_ref().filter(|p| p.extend)?;
    let (model, side) = (beside(path?, &s.model), beside(path?, &p.file));
    let folder = |p: &std::path::Path| p.parent().unwrap_or(std::path::Path::new("")).to_path_buf();
    let avl = std::fs::read(&model).ok()?;
    let avl = volar_geom::input::load_avl_bytes(&avl, &folder(&model)).ok()?;
    let text = volar_io::text::read_polar_text(&side).ok()?;
    let found = Extended::of_side_file(&text, &avl, &folder(&side)).ok()?;
    Some(if found.above.is_none() && found.below.is_none() {
        Err(format!("`extend_polars`: {NONE_PAST_STALL}"))
    } else {
        Ok(found)
    })
}

/// T3934: the warnings of `volar sweep` about the section polars of the sweep
/// file at `path`, with the side file as the sweep names it; empty without any.
fn polar_warnings(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<String> {
    let (Some(p), Some(path)) = (&s.polars, path) else {
        return Vec::new();
    };
    let (model, side) = (beside(path, &s.model), beside(path, &p.file));
    volar_aero::polar_doubt::side_file_warnings(&model, &side, &p.file)
}

/// T3795: the controls that the sweep file at `path` turns though its side
/// file has no flap table for them, as `volar sweep --dry-run --json` has them;
/// `None` too for more points than anyone waits for while typing.
fn no_flap_table(
    s: &SweepFile,
    path: Option<&std::path::Path>,
) -> Option<volar_aero::sweep::BareFlaps> {
    s.point_count().filter(|&n| n <= 100_000)?;
    volar_aero::sweep::bare_flaps_of(s, path?)
}

/// T3329: [`volar_geom::input::sweep_left_out`] of the sweep file at `path`
/// and the run file it reads.
fn left_out(s: &SweepFile, path: Option<&std::path::Path>) -> Option<(usize, String)> {
    let run = used_files(s, path)[1].take()?;
    volar_geom::input::sweep_left_out(s, &beside(path?, &s.model), &run)
}

/// T3940: [`volar_aero::sweep::base_case_notes`] of the sweep file at `path`
/// and the run file it reads.
fn case_notes(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<(usize, String)> {
    let (Some(path), Some(run)) = (path, used_files(s, path)[1].take()) else {
        return Vec::new();
    };
    volar_aero::sweep::base_case_notes(s, &beside(path, &s.model), &run)
}

/// T3969: the notes of `volar sweep` on the surfaces of the model that meet
/// but stand in different components ([`volar_geom::split_wings::SplitWing`]),
/// for the sweep file at `path`.
fn split_wings(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<String> {
    let splits = path.map(|p| volar_geom::split_wings::SplitWing::read(&beside(p, &s.model)));
    (splits.iter().flatten().map(ToString::to_string)).collect()
}

/// T4058: those on its `Sref` and `Bref`
/// ([`volar_geom::reference_size::ReferenceDoubt`]).
fn reference_doubts(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<String> {
    use volar_geom::reference_size::ReferenceDoubt;
    let doubts = path.map(|p| ReferenceDoubt::read_size(&beside(p, &s.model)));
    (doubts.iter().flatten().map(ToString::to_string)).collect()
}

/// The line (0-based) of that mark: the `case` line, else the run file's or
/// the model's.
fn left_out_row(text: &str) -> Option<usize> {
    (["case", "run", "model"].iter()).find_map(|key| key_row(text, key))
}

/// `path` without its `.` and `..` parts, as an editor names the file.
fn plain_path(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = std::path::PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// T3330: the quick fix on the mark of T3329: write the missing lines into
/// the run file, as [`run::run_fill_left_out`] does there. `open` gives the
/// address and the text of the run file's editor, if it has one; none with
/// changes that are not saved, since the mark is about the saved file.
///
/// [`run::run_fill_left_out`]: crate::run::run_fill_left_out
pub fn sweep_fill_left_out(
    text: &str,
    path: Option<&std::path::Path>,
    open: impl Fn(&std::path::Path) -> Option<(lsp_types::Uri, String)>,
    (first, last): (u32, u32),
) -> Option<lsp_types::CodeAction> {
    let s = parse_sweep(text).ok()?;
    let row = left_out_row(text)?;
    if !(first as usize..=last as usize).contains(&row) {
        return None;
    }
    let (line, note) = left_out(&s, path)?;
    let run = plain_path(used_files(&s, path)[1].as_deref()?);
    let saved = std::fs::read(&run).ok()?;
    let saved = volar_io::text::decode(&saved).text;
    let saved = saved.strip_prefix('\u{feff}').unwrap_or(&saved);
    let uri = match open(&run) {
        Some((_, shown)) if shown.strip_prefix('\u{feff}').unwrap_or(&shown) != saved => {
            return None;
        }
        Some((uri, _)) => uri,
        None => diagnostics::path_to_uri(&run)?,
    };
    let dir = path?.parent().unwrap_or(std::path::Path::new(""));
    let mass = (s.mass.as_ref()).map_or_else(
        || volar_io::case::companion_path(&dir.join(&s.model), "mass"),
        |m| dir.join(m),
    );
    let model = read_model(&s, path)?;
    let line = u32::try_from(line).ok()?.checked_sub(1)?;
    let mut fix = crate::run::fill_left_out(saved, &uri, &run, (&model, &mass), line)?;
    let name = run.file_name()?.to_string_lossy().into_owned();
    fix.title = format!("{} to {name}", fix.title);
    let mark = |d: &Diagnostic| d.range.start.line as usize == row && d.message == note;
    fix.diagnostics = Some(
        sweep_diagnostics_at(text, path)
            .into_iter()
            .filter(mark)
            .collect(),
    );
    fix.is_preferred = Some(true);
    Some(fix)
}

/// The first line (0-based) of `text` that sets the TOML key `key`.
fn key_row(text: &str, key: &str) -> Option<usize> {
    text.lines().position(|l| {
        l.trim_start()
            .strip_prefix(key)
            .is_some_and(|r| r.trim_start().starts_with('='))
    })
}

/// T2770: for the `rate_terms` line in range whose rate terms find no wake
/// lag in the model (the information of T2765), the preferred quick fix
/// that writes the `lag_pairs = [...]` line it names: after the
/// `rate_terms` line, or over the `lag` key, which a sweep file can't have
/// beside it. None when a surface's name can't stand in the list.
fn lag_fixes(
    s: &SweepFile,
    text: &str,
    path: Option<&std::path::Path>,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let Some(row) = key_row(text, "rate_terms").filter(|&r| in_range(r)) else {
        return Vec::new();
    };
    let key = path
        .and_then(|p| volar_geom::mesh::sweep_no_wake_lag(s, &beside(p, &s.model)))
        .and_then(|n| n.sweep_key());
    let Some(key) = key else {
        return Vec::new();
    };
    let utf16 = |s: &str| s.encode_utf16().count() as u32;
    let lines: Vec<&str> = text.lines().collect();
    let (title, edit) = match key_row(text, "lag") {
        // The key and its value; its indent and comment stay (neither value
        // `lag` takes holds a `#`).
        Some(at) => {
            let line = lines[at];
            let start = line.len() - line.trim_start().len();
            let end = line.split('#').next().unwrap_or(line).trim_end().len();
            let at = at as u32;
            let range = lsp_types::Range::new(
                lsp_types::Position::new(at, utf16(&line[..start])),
                lsp_types::Position::new(at, utf16(&line[..end])),
            );
            (
                format!("Replace `lag` with `{key}`"),
                lsp_types::TextEdit::new(range, key),
            )
        }
        None => {
            let line = lines[row];
            let indent = &line[..line.len() - line.trim_start().len()];
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            // At the end of the line, which the file may end without a break.
            let at = lsp_types::Position::new(row as u32, utf16(line));
            (
                format!("Add `{key}`"),
                lsp_types::TextEdit::new(
                    lsp_types::Range::new(at, at),
                    format!("{end}{indent}{key}"),
                ),
            )
        }
    };
    let fixes: Vec<Diagnostic> = published
        .iter()
        .filter(|d| d.range.start.line as usize == row && d.message.contains("no wake lag"))
        .cloned()
        .collect();
    vec![lsp_types::CodeAction {
        title,
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..lsp_types::WorkspaceEdit::default()
        }),
        diagnostics: (!fixes.is_empty()).then_some(fixes),
        is_preferred: Some(true),
        ..lsp_types::CodeAction::default()
    }]
}

/// T2699, T2938: the quick fixes of an `[output]` key that needs another or
/// can't stand beside it, each fixing the published diagnostic; None when
/// `[output]` is written in one line.
///
/// - A lag without its rate terms (`lag` or `lag_pairs`): write
///   `rate_terms = true` (over the value the file gives, else as a line of
///   its own above), or take the lag's lines out.
/// - `lag` and `lag_pairs` together: take either out.
/// - `hq_category` or `hq_class` alone: write the other below it, one fix
///   for each value it takes.
fn output_key_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    e: &volar_io::sweep::SweepError,
    first: u32,
    last: u32,
) -> Option<Vec<lsp_types::CodeAction>> {
    let row = u32::try_from(e.line.checked_sub(1)?).ok()?;
    if !(first..=last).contains(&row) {
        return None;
    }
    let doc = toml_edit::Document::parse(text).ok()?;
    let output = doc.get("output")?.as_table()?;
    let span = |key: &str| {
        let (name, value) = output.get_key_value(key)?;
        Some((name.span()?.start, value.span()?.end))
    };
    let line_of = |at: usize| text[..at].rfind('\n').map_or(0, |n| n + 1);
    let end_of_line = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let position = |at: usize| {
        let line = line_of(at);
        let before = text[..line].matches('\n').count() as u32;
        lsp_types::Position::new(before, text[line..at].encode_utf16().count() as u32)
    };
    let edit = |from, to, new: String| {
        lsp_types::TextEdit::new(lsp_types::Range::new(position(from), position(to)), new)
    };
    // The key's lines, with the break after them, or before them at the file's end.
    let remove = |key: &str| {
        let (start, end) = span(key)?;
        let line = line_of(start);
        Some(match text[end..].find('\n') {
            Some(n) => edit(line, end + n + 1, String::new()),
            None => {
                let above = text[..line].strip_suffix('\n').unwrap_or("");
                let above = above.strip_suffix('\r').unwrap_or(above);
                edit(above.len(), text.len(), String::new())
            }
        })
    };
    let published =
        diagnostics::line_diagnostic(text, e.line, DiagnosticSeverity::ERROR, &e.message);
    let action = |title: String, edit, preferred: bool| lsp_types::CodeAction {
        title,
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..lsp_types::WorkspaceEdit::default()
        }),
        diagnostics: Some(vec![published.clone()]),
        is_preferred: preferred.then_some(true),
        ..lsp_types::CodeAction::default()
    };
    if e.message == "give `lag` or `lag_pairs`, not both" {
        return ["lag_pairs", "lag"]
            .map(|key| Some(action(format!("Remove `{key}`"), remove(key)?, false)))
            .into_iter()
            .collect();
    }
    let (key, needed) = e.message.strip_prefix('`')?.split_once("` needs `")?;
    let (start, end) = span(key)?;
    let line = line_of(start);
    let indent = &text[line..start];
    if needed == "rate_terms = true`" {
        let write = match output.get("rate_terms").and_then(toml_edit::Item::span) {
            Some(old) => edit(old.start, old.end, "true".into()),
            None => {
                let new = format!("{indent}rate_terms = true{end_of_line}");
                edit(line, line, new)
            }
        };
        return Some(vec![
            action("Write `rate_terms = true`".into(), write, true),
            action(format!("Remove `{key}`"), remove(key)?, false),
        ]);
    }
    let (other, values): (_, &[&str]) = match needed {
        "hq_class`" => ("hq_class", &volar_io::sweep::HQ_CLASSES),
        "hq_category`" => ("hq_category", &volar_io::sweep::HQ_CATEGORIES),
        _ => return None,
    };
    // Below the key's line, whose own break stays where it is.
    let rest = &text[end..];
    let below = end
        + rest
            .find('\n')
            .map_or(rest.len(), |n| rest[..n].trim_end_matches('\r').len());
    let write = |value: &&str| {
        let set = format!("{other} = \"{value}\"");
        let new = edit(below, below, format!("{end_of_line}{indent}{set}"));
        action(format!("Write `{set}`"), new, false)
    };
    Some(values.iter().map(write).collect())
}

/// T1950: when a mode column needs a mass file, no mass file reads and the
/// sweep names none, one quick fix per `.mass` file beside the sweep file
/// (by name, at most 3) adding `mass = "NAME"` after the `model` line; each
/// names the published "needs a mass file" diagnostics on lines in range.
fn mass_fixes(
    s: &SweepFile,
    path: Option<&std::path::Path>,
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
    in_range: &dyn Fn(usize) -> bool,
) -> Vec<lsp_types::CodeAction> {
    let Some(dir) = path.map(|p| p.parent().unwrap_or(std::path::Path::new(""))) else {
        return Vec::new();
    };
    let modes = &column_names()[OTHER_COLUMNS..];
    let wanted = s
        .columns
        .iter()
        .zip(&s.column_lines)
        .any(|(c, &l)| modes.contains(c) && in_range(l - 1));
    if !wanted || s.mass.is_some() || used_files(s, path)[0].is_some() {
        return Vec::new();
    }
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n.ends_with(".mass"))
        .collect();
    files.sort();
    let fixes: Vec<Diagnostic> = published
        .iter()
        .filter(|d| {
            d.message.contains("needs a mass file") && in_range(d.range.start.line as usize)
        })
        .cloned()
        .collect();
    let at = lsp_types::Position::new(s.model_line as u32, 0);
    files
        .into_iter()
        .take(3)
        .map(|name| {
            let line = format!("mass = \"{name}\"\n");
            let edit = lsp_types::TextEdit::new(lsp_types::Range::new(at, at), line);
            lsp_types::CodeAction {
                title: format!("Add `mass = \"{name}\"`"),
                kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                edit: Some(lsp_types::WorkspaceEdit {
                    changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
                    ..lsp_types::WorkspaceEdit::default()
                }),
                diagnostics: (!fixes.is_empty()).then(|| fixes.clone()),
                ..lsp_types::CodeAction::default()
            }
        })
        .collect()
}

/// The quick fixes replacing `name` (quoted on line `row`) by the name its
/// refusal offers (`meant`, T2922), then by the entries of `known` at most 2
/// edits away: nearest first, then in `known` order, at most 3 in all; each
/// names the `published` diagnostics on line `diagnosed` that name it
/// (T1949), and the name meant, or a lone candidate, is preferred.
fn fixes_at(
    lines: &[&str],
    (row, diagnosed): (usize, usize),
    name: &str,
    (known, meant): (&[String], Option<String>),
    uri: &lsp_types::Uri,
    published: &[Diagnostic],
) -> Vec<lsp_types::CodeAction> {
    let Some(at) = lines.get(row).and_then(|l| l.find(&format!("\"{name}\""))) else {
        return Vec::new();
    };
    let utf16 = |s: &str| s.encode_utf16().count() as u32;
    let start = utf16(&lines[row][..=at]);
    let range = lsp_types::Range::new(
        lsp_types::Position::new(row as u32, start),
        lsp_types::Position::new(row as u32, start + utf16(name)),
    );
    let mut near: Vec<(usize, usize)> = known
        .iter()
        .enumerate()
        .map(|(k, n)| (edit_distance(name, n), k))
        .filter(|&(d, _)| d <= 2)
        .collect();
    near.sort_unstable();
    let mut names: Vec<&str> = near.iter().map(|&(_, k)| known[k].as_str()).collect();
    if let Some(m) = &meant {
        names.retain(|n| n != m);
        names.insert(0, m);
    }
    // T1949: the diagnostics this fixes (on its line, naming it), and a
    // lone candidate is the preferred fix.
    let fixes: Vec<Diagnostic> = published
        .iter()
        .filter(|d| {
            d.range.start.line == diagnosed as u32 && d.message.contains(&format!("`{name}`"))
        })
        .cloned()
        .collect();
    let sure = meant.is_some() || names.len() == 1;
    names
        .into_iter()
        .take(3)
        .enumerate()
        .map(|(k, new)| {
            let edit = lsp_types::TextEdit::new(range, new.to_string());
            lsp_types::CodeAction {
                title: format!("Change to `{new}`"),
                kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                edit: Some(lsp_types::WorkspaceEdit {
                    changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
                    ..lsp_types::WorkspaceEdit::default()
                }),
                diagnostics: (!fixes.is_empty()).then(|| fixes.clone()),
                is_preferred: (sure && k == 0).then_some(true),
                ..lsp_types::CodeAction::default()
            }
        })
        .collect()
}

/// T2294: for the parser's "unknown key `K` in TABLE" refusal on a line in
/// `first..=last`, the table's accepted keys at most 2 edits from `K`
/// (nearest first, then in the parser's order), at most 3, each replacing
/// the key; a lone one is preferred. They fix the published diagnostic.
/// T2295: also an unknown table header ("in the file"), against the four
/// table names, inside its brackets.
fn key_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    e: &volar_io::sweep::SweepError,
    first: u32,
    last: u32,
) -> Vec<lsp_types::CodeAction> {
    use volar_io::sweep::{DERIVED_KEYS, OUTPUT_KEYS, PARAMETER_KEYS, SWEEP_KEYS, TABLES};
    let Some(rest) = e.message.strip_prefix("unknown key `") else {
        return Vec::new();
    };
    let Some((key, table)) = rest.split_once("` in ") else {
        return Vec::new();
    };
    let keys: &[&str] = match table {
        "[sweep]" => &SWEEP_KEYS,
        "[[parameter]]" => &PARAMETER_KEYS,
        "[[derived]]" => &DERIVED_KEYS,
        "[output]" => &OUTPUT_KEYS,
        // T2295: an unknown table header.
        "the file" => &TABLES,
        _ => return Vec::new(),
    };
    let row = e.line.saturating_sub(1);
    if row < first as usize || row > last as usize {
        return Vec::new();
    }
    let Some(line) = text.lines().nth(row) else {
        return Vec::new();
    };
    let Some(at) = line.find(key) else {
        return Vec::new();
    };
    let utf16 = |s: &str| s.encode_utf16().count() as u32;
    let range = lsp_types::Range::new(
        lsp_types::Position::new(row as u32, utf16(&line[..at])),
        lsp_types::Position::new(row as u32, utf16(&line[..at + key.len()])),
    );
    let published =
        diagnostics::line_diagnostic(text, e.line, DiagnosticSeverity::ERROR, &e.message);
    let mut near: Vec<(usize, usize)> = keys
        .iter()
        .enumerate()
        .map(|(k, n)| (edit_distance(key, n), k))
        .filter(|&(d, _)| d <= 2)
        .collect();
    near.sort_unstable();
    let preferred = near.len() == 1;
    near.into_iter()
        .take(3)
        .map(|(_, k)| lsp_types::CodeAction {
            title: format!("Change to `{}`", keys[k]),
            kind: Some(lsp_types::CodeActionKind::QUICKFIX),
            edit: Some(lsp_types::WorkspaceEdit {
                changes: Some(
                    std::iter::once((
                        uri.clone(),
                        vec![lsp_types::TextEdit::new(range, keys[k].to_string())],
                    ))
                    .collect(),
                ),
                ..lsp_types::WorkspaceEdit::default()
            }),
            diagnostics: Some(vec![published.clone()]),
            is_preferred: preferred.then_some(true),
            ..lsp_types::CodeAction::default()
        })
        .collect()
}

/// T2930: for the parser's refusal of a `[[derived]]` `expr` on a line in
/// `first..=last`, the parameter path it says was meant in the place of the
/// wrong one. It fixes the published diagnostic and is preferred.
fn expr_fix(
    text: &str,
    uri: &lsp_types::Uri,
    e: &volar_io::sweep::SweepError,
    first: u32,
    last: u32,
) -> Option<lsp_types::CodeAction> {
    e.message.strip_prefix("`expr`: ")?;
    let row = e.line.checked_sub(1)?;
    if row < first as usize || row > last as usize {
        return None;
    }
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    let paths: Vec<&str> = (doc.get("parameter")?.as_array_of_tables()?.iter())
        .filter_map(|t| t.get("path")?.as_str())
        .collect();
    let line = text.lines().nth(row)?;
    // The expression between its quotes, as written: one with escapes is left.
    let exprs = doc.get("derived")?.as_array_of_tables()?;
    let (at, expr) = exprs
        .iter()
        .filter_map(|t| t.get("expr")?.as_str())
        .find_map(|x| {
            ['"', '\'']
                .iter()
                .find_map(|q| line.find(&format!("{q}{x}{q}")))
                .map(|at| (at + 1, x))
        })?;
    let (range, path) = volar_io::sweep::expr_meant(expr, &paths)?;
    let utf16 = |s: &str| s.encode_utf16().count() as u32;
    let to = |n: usize| {
        let before: String = expr.chars().take(n).collect();
        lsp_types::Position::new(row as u32, utf16(&line[..at]) + utf16(&before))
    };
    let edit = lsp_types::TextEdit::new(
        lsp_types::Range::new(to(range.start), to(range.end)),
        path.clone(),
    );
    Some(lsp_types::CodeAction {
        title: format!("Change to `{path}`"),
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..lsp_types::WorkspaceEdit::default()
        }),
        diagnostics: Some(vec![diagnostics::line_diagnostic(
            text,
            e.line,
            DiagnosticSeverity::ERROR,
            &e.message,
        )]),
        is_preferred: Some(true),
        ..lsp_types::CodeAction::default()
    })
}

/// The Levenshtein distance between `a` and `b`, by characters.
pub(crate) fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, &cb) in b.iter().enumerate() {
            cur.push(
                (prev[j] + usize::from(ca != cb))
                    .min(prev[j + 1] + 1)
                    .min(cur[j] + 1),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}

/// T1928: the most points whose derived values the diagnostics evaluate
/// (a larger sweep is left to `volar sweep`).
pub const DERIVED_CHECK_POINTS: usize = 100_000;

/// T1928/T1931: the first derived expression that divides by zero at a
/// point of `s` (its line and `volar sweep`'s message), checked only up to
/// [`DERIVED_CHECK_POINTS`] points.
fn derived_zero(s: &SweepFile) -> Option<(usize, String)> {
    if s.derived.is_empty() || s.point_count().is_none_or(|n| n > DERIVED_CHECK_POINTS) {
        return None;
    }
    s.derived_error().map(|e| (e.line, e.message))
}

/// The model beside the sweep file at `path`, when it reads and parses.
fn read_model(s: &SweepFile, path: Option<&std::path::Path>) -> Option<volar_io::avl::AvlFile> {
    read_model_named(std::path::Path::new(&s.model), path)
}

/// T2476: rename from a sweep file's `path = "NAME"` value when NAME is a
/// control or a DESIGN name of the model beside it: the model's edits
/// ([`crate::run::control_rename_from_avl`], with the model's own `.run`
/// file, or [`crate::variables::design_rename`]) and every `path` value of
/// the sweep file naming it. `text_of` reads a file (an open editor's text
/// first). `Ok(None)` off such a value.
pub fn sweep_rename(
    text: &str,
    sweep_path: &std::path::Path,
    pos: lsp_types::Position,
    new_name: &str,
    text_of: impl Fn(&std::path::Path) -> Option<String>,
) -> Result<Option<lsp_types::WorkspaceEdit>, String> {
    use crate::variables::{Kind, occurrences};
    let lines = crate::layout::lsp_lines(text);
    let Some(line) = lines.get(pos.line as usize) else {
        return Ok(None);
    };
    let Some((s, e)) = path_value_span(line) else {
        return Ok(None);
    };
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    if pos.character < col(s) || pos.character > col(e) {
        return Ok(None);
    }
    let name = &line[s..e];
    let Some(model) = model_name_in(text) else {
        return Ok(None);
    };
    let dir = sweep_path.parent().unwrap_or(std::path::Path::new(""));
    let avl_path = dir.join(model);
    let Some(avl_text) = text_of(&avl_path) else {
        return Ok(None);
    };
    let Some(hit) = occurrences(&avl_text).into_iter().find(|o| o.name == name) else {
        return Ok(None);
    };
    let found = if hit.kind == Kind::Control {
        let beside = ["run", "polars"].map(|ext| volar_io::case::companion_path(&avl_path, ext));
        let texts = [text_of(&beside[0]), text_of(&beside[1])];
        let of = |k: usize| texts[k].as_deref().map(|t| (t, beside[k].as_path()));
        crate::run::control_rename_from_avl(
            (&avl_text, &avl_path),
            crate::run::Beside {
                run: of(0),
                polars: of(1),
            },
            hit.range.start,
            new_name,
        )?
    } else {
        let Some(uri) = crate::diagnostics::path_to_uri(&avl_path) else {
            return Ok(None);
        };
        crate::variables::design_rename(&avl_text, &uri, hit.range.start, new_name)?
    };
    let Some(edit) = found else {
        return Ok(None);
    };
    let Some(sweep_uri) = crate::diagnostics::path_to_uri(sweep_path) else {
        return Ok(Some(edit));
    };
    let mine: Vec<lsp_types::TextEdit> = lines
        .iter()
        .enumerate()
        .filter_map(|(k, l)| {
            let (s, e) = path_value_span(l)?;
            (&l[s..e] == name).then(|| {
                let col = |b: usize| l[..b].encode_utf16().count() as u32;
                lsp_types::TextEdit::new(
                    lsp_types::Range::new(
                        lsp_types::Position::new(k as u32, col(s)),
                        lsp_types::Position::new(k as u32, col(e)),
                    ),
                    new_name.to_string(),
                )
            })
        })
        .collect();
    let mut changes: Vec<(lsp_types::Uri, Vec<lsp_types::TextEdit>)> =
        edit.changes.unwrap_or_default().into_iter().collect();
    changes.push((sweep_uri, mine));
    Ok(Some(lsp_types::WorkspaceEdit {
        changes: Some(changes.into_iter().collect()),
        ..Default::default()
    }))
}

/// T2476: for prepareRename, the range of a `path` value under `pos` that
/// names a control or design of the model beside the sweep file.
pub fn sweep_rename_range(
    text: &str,
    sweep_path: &std::path::Path,
    pos: lsp_types::Position,
    text_of: impl Fn(&std::path::Path) -> Option<String>,
) -> Option<lsp_types::Range> {
    let lines = crate::layout::lsp_lines(text);
    let line = *lines.get(pos.line as usize)?;
    let (s, e) = path_value_span(line)?;
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    if pos.character < col(s) || pos.character > col(e) {
        return None;
    }
    let dir = sweep_path.parent().unwrap_or(std::path::Path::new(""));
    let avl = text_of(&dir.join(model_name_in(text)?))?;
    crate::variables::occurrences(&avl)
        .iter()
        .any(|o| o.name == line[s..e])
        .then(|| {
            lsp_types::Range::new(
                lsp_types::Position::new(pos.line, col(s)),
                lsp_types::Position::new(pos.line, col(e)),
            )
        })
}

/// The byte span of the text inside the quotes of a `path = "..."` line.
fn path_value_span(line: &str) -> Option<(usize, usize)> {
    let lead = line.len() - line.trim_start().len();
    let rest = line[lead..].strip_prefix("path")?;
    let after = rest.trim_start().strip_prefix('=')?.trim_start();
    let s = line.len() - after.len() + 1;
    after.strip_prefix('"')?;
    let e = s + line[s..].find('"')?;
    Some((s, e))
}

/// The sweep file's model name: from the parsed file, else its
/// `model = "..."` line.
fn model_name_in(text: &str) -> Option<String> {
    volar_io::sweep::parse_sweep(text)
        .map(|s| s.model)
        .ok()
        .or_else(|| {
            text.lines().find_map(|l| {
                let r = l.trim_start().strip_prefix("model")?.trim_start();
                let r = r.strip_prefix('=')?.trim_start().strip_prefix('"')?;
                Some(r[..r.find('"')?].to_string())
            })
        })
}

/// [`read_model`] for the model file name `name` (T2280).
fn read_model_named(
    name: &std::path::Path,
    path: Option<&std::path::Path>,
) -> Option<volar_io::avl::AvlFile> {
    let dir = path.map(|p| p.parent().unwrap_or(std::path::Path::new("")))?;
    let model = dir.join(name);
    let bytes = std::fs::read(&model).ok()?;
    let folder = model.parent().unwrap_or(std::path::Path::new(""));
    volar_io::avl::parse_avl_bytes_in_checking(&bytes, folder, |_| Ok(())).ok()
}

/// T1926/T1944: every `[output]` sensitivity path that names no value of
/// the model beside the sweep file (when it reads), each with its line and
/// `volar_io::avl::model_value`'s message, as `volar sweep` refuses the first,
/// or a header value that the base run case holds its own of (T3244).
fn sensitivity_errors(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<(usize, String)> {
    if s.sensitivities.is_empty() {
        return Vec::new();
    }
    let Some(avl) = read_model(s, path) else {
        return Vec::new();
    };
    let run = holding_run(s, path);
    let held =
        |p: &String| volar_io::sweep::held_sensitivity(p, s.case.unwrap_or(1), run.as_deref()?);
    s.sensitivities
        .iter()
        .zip(&s.sensitivity_lines)
        .filter_map(|(p, &line)| {
            let unknown = volar_io::avl::model_value(&avl, p).err();
            unknown.or_else(|| held(p)).map(|m| (line, m))
        })
        .collect()
}

/// The base run case's trimmed variables (T1560) and the constraint each
/// is trimmed to, by the run file's names; empty without a run file or
/// such a case.
fn base_trims(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<(String, String)> {
    let run = used_files(s, path)[1].clone();
    let cases = all_cases(s, path, run.as_deref());
    let case = s.case.unwrap_or(1) as u64;
    let Some(rows) = cases
        .iter()
        .find(|c| c["number"].as_u64() == Some(case))
        .and_then(|c| c["constraints"].as_array())
    else {
        return Vec::new();
    };
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    rows.iter()
        .map(|c| (text(&c["variable"]), text(&c["constraint"])))
        .collect()
}

/// T1560: why `volar sweep` refuses a parameter named after the trim
/// target `name` ([`volar_io::sweep::TARGET_NAMES`]): the base run case
/// trims no variable to it, or only ones the sweep sets directly.
fn target_error(name: &str, s: &SweepFile, path: Option<&std::path::Path>) -> Option<String> {
    // T3959: refused for the load factor, which gives every point's lift.
    if name == "CL" && s.load_factor.is_some() {
        return None;
    }
    let constraint = volar_io::sweep::target_constraint(name)?.name();
    let to_it: Vec<String> = base_trims(s, path)
        .into_iter()
        .filter(|(_, c)| c.as_bytes() == constraint.trim_ascii_end())
        .map(|(v, _)| v)
        .collect();
    let swept = |v: &String| {
        s.parameters
            .iter()
            .find(|p| volar_io::sweep::sets_variable(&p.path, v))
            .map(|p| p.path.as_str())
    };
    if to_it.iter().any(|v| swept(v).is_none()) {
        return None;
    }
    Some(volar_io::sweep::target_refusal(
        name,
        to_it.first().and_then(swept),
    ))
}

/// The run file of the sweep at `path` when its base run case is one of the
/// file's, which holds its own `X_cg`, `Y_cg`, `Z_cg` and `CDo` (T3242).
fn holding_run(s: &SweepFile, path: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    let model = path?.with_file_name("").join(&s.model);
    let [_, run] = used_files(s, path);
    let run = run?;
    let case = volar_io::case::load_with(&model, std::path::Path::new(""), &run).ok()?;
    let volar_io::case::RunFile::Read { tables, .. } = case.run else {
        return None;
    };
    (s.case.unwrap_or(1) <= tables.nrun).then_some(run)
}

/// T1925: the parameters and derived paths `volar sweep` refuses to bind,
/// when the model beside the sweep file reads: each one's line and
/// `volar sweep`'s message (T1945: every one, not only the first), in the
/// order `volar_aero::sweep::sweep_file_csv_models_with` checks them: model
/// paths (`volar_io::avl::is_model_path`, not a run-case, control or design
/// name) that name no value of the model, with
/// `volar_io::avl::model_value`'s message; then (T1927) `[[derived]]` paths
/// that are run-case, control or design names or name no value; then the
/// other names that are none of the run-case, control and design names, and
/// (T1560) the trim targets the base run case has no use for, and (T3944) the
/// columns about a pull-up that it has no speed or weight for.
fn binding_errors(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<(usize, String)> {
    let Some(avl) = read_model(s, path) else {
        return Vec::new();
    };
    let controls = avl.control_names();
    let designs = avl.design_names();
    let named =
        |p: &str| RUN_CASE_NAMES.contains(&p) || controls.contains(&p) || designs.contains(&p);
    let model = s
        .parameters
        .iter()
        .filter(|p| !named(&p.path) && volar_io::avl::is_model_path(&p.path))
        .filter_map(|p| {
            volar_io::avl::model_value(&avl, &p.path)
                .err()
                .map(|m| (p.line, m))
        });
    let derived = s.derived.iter().filter_map(|d| {
        if named(&d.path) {
            Some((d.line, volar_io::sweep::derived_case_name(&d.path)))
        } else {
            volar_io::avl::model_value(&avl, &d.path)
                .err()
                .map(|m| (d.line, m))
        }
    });
    let plain = s
        .parameters
        .iter()
        .filter(|p| !named(&p.path) && !volar_io::avl::is_model_path(&p.path))
        .filter_map(|p| {
            let message = if volar_io::sweep::target_constraint(&p.path).is_some() {
                // T1560.
                target_error(&p.path, s, path)?
            } else {
                volar_io::sweep::unknown_parameter(
                    &p.path,
                    &avl.control_names(),
                    &avl.design_names(),
                )
            };
            Some((p.line, message))
        });
    // T2764: the lag pairs' surface names.
    let lagged = s.mode_system.lag_pairs.iter().zip(&s.lag_pair_lines);
    let lagged = lagged.filter_map(|(pair, &line)| {
        let message = volar_io::sweep::lag_pair_error(&avl, pair)?;
        Some((line, message))
    });
    // T3259, T3277: the names in the columns about one surface.
    let columns = s.columns.iter().zip(&s.column_lines);
    let columns = columns.filter_map(|(c, &line)| {
        let message = volar_io::sweep::part_column_error(&avl, c)?;
        Some((line, message))
    });
    // T3242: header values that the base run case holds its own of.
    let run = holding_run(s, path);
    let paths = (s.parameters.iter().map(|p| (&p.path, p.line)))
        .chain(s.derived.iter().map(|d| (&d.path, d.line)));
    let held = paths.filter(|(p, _)| !named(p)).filter_map(|(p, line)| {
        let message = volar_io::sweep::held_refusal(p, s.case.unwrap_or(1), run.as_deref()?)?;
        Some((line, message))
    });
    // T3944, T3941: the columns about a pull-up and the modes without the run
    // case's speed, weight or inertias.
    let asks = s.asks_of_the_case();
    let dir = path.filter(|_| asks).and_then(std::path::Path::parent);
    let case = dir.and_then(|d| s.case_beside(d));
    let lacks = case.map_or(Vec::new(), |case| s.case_refusals(&case));
    let lacks = lacks.into_iter().map(|e| (e.line, e.message));
    let named = model.chain(derived).chain(plain).chain(lagged);
    named.chain(columns).chain(held).chain(lacks).collect()
}

/// The mass and run files `volar sweep` reads for the sweep at `path`
/// (T1758): each named file beside the sweep file, or else the model's
/// companion (`volar_io::case::companion_path`), when it reads; `None`
/// otherwise (and without a path).
fn used_files(s: &SweepFile, path: Option<&std::path::Path>) -> [Option<std::path::PathBuf>; 2] {
    let Some(dir) = path.map(|p| p.parent().unwrap_or(std::path::Path::new(""))) else {
        return [None, None];
    };
    let model = dir.join(&s.model);
    let pick = |name: Option<&String>, ext: &str| {
        let p = name.map_or_else(
            || volar_io::case::companion_path(&model, ext),
            |n| dir.join(n),
        );
        std::fs::read(&p).is_ok().then_some(p)
    };
    [pick(s.mass.as_ref(), "mass"), pick(s.run.as_ref(), "run")]
}

/// T3096: what the sweep file at `path` uses, as `volar check` lists it
/// (T2758) in the file's own folder; `None` while a file it names does not
/// read or a derived expression divides by zero, as the check refuses it.
fn used_lines(
    s: &SweepFile,
    path: &std::path::Path,
    uses: &[Option<std::path::PathBuf>; 2],
) -> Option<Vec<String>> {
    let unread = |(_, _, e): &(_, _, Option<String>)| e.is_some();
    let refused = derived_zero(s).is_some() || file_errors(s, Some(path)).iter().any(unread);
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let shown = |f: &Option<std::path::PathBuf>| {
        let f = f.as_deref()?;
        Some(f.strip_prefix(dir).unwrap_or(f).display().to_string())
    };
    let [mass, run] = uses.each_ref().map(shown);
    (!refused).then(|| s.used_lines(&s.model, mass.as_deref(), run.as_deref()))
}

/// The run cases of the run file `volar sweep` reads (T1758): `{number,
/// title, trim}` each (T2346: `trim` as `volar/runCases` gives it), as the
/// tree's run cases give them; empty when there is
/// no run file or the model does not read.
fn used_cases(
    s: &SweepFile,
    path: Option<&std::path::Path>,
    run: Option<&std::path::Path>,
) -> Vec<Value> {
    all_cases(s, path, run)
        .iter()
        // T2346: and the variables a trim drives.
        .map(|c| json!({"number": c["number"], "title": c["title"], "trim": c["trim"]}))
        .collect()
}

/// [`used_cases`] with all that [`crate::run::run_cases`] gives of a case.
fn all_cases(
    s: &SweepFile,
    path: Option<&std::path::Path>,
    run: Option<&std::path::Path>,
) -> Vec<Value> {
    let (Some(dir), Some(run)) = (
        path.map(|p| p.parent().unwrap_or(std::path::Path::new(""))),
        run,
    ) else {
        return Vec::new();
    };
    let model = dir.join(&s.model);
    let (Ok(model_bytes), Ok(run_bytes)) = (std::fs::read(&model), std::fs::read(run)) else {
        return Vec::new();
    };
    let answer = crate::run::run_cases(
        &model,
        &crate::diagnostics::file_text(&model_bytes),
        Some(&crate::diagnostics::file_text(&run_bytes)),
    );
    answer["cases"].as_array().cloned().unwrap_or_default()
}

/// T3259: [`column_names`] and the columns about one surface of the model that
/// the sweep `s` at `path` names, when it reads.
fn columns_of(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<String> {
    let model = read_model(s, path);
    let of_model = model.as_ref().map(volar_io::sweep::part_columns);
    let mut names = column_names();
    names.extend(of_model.unwrap_or_default());
    names
}

/// How many of [`column_names`] come before the mode columns.
const OTHER_COLUMNS: usize = 54;

/// The `[output]` column names `volar sweep` knows (T1753): its outputs and
/// derivatives (`volar_aero::sweep::OUTPUTS`, `DERIVATIVES`), the moments as
/// AVL prints them (T2595, `PRINTED_MOMENTS`), `past_mcr` (T2680), the mesh errors (T2828, `MESH_ERRORS`), the stall columns (T3667), the other
/// derivatives (T3280, `MORE_DERIVATIVES`), the neutral point, the static margin and the two of a pull-up (T3312, T3944, `BALANCE_COLUMNS`), then the mode
/// columns (`MODE_COLUMNS`: each mode's `re`, `im`, `zeta`, `wn`, `cond`, then `n_alpha`, `cap`, `sp_level`, `dutch_roll.phi_beta`, `dutch_roll.omega2_phi_beta`, `dutch_roll_level`, `phugoid_level`, `roll_level`, `spiral_level` and `roll_spiral_level`); a test
/// checks they are the CLI's. The columns about one surface of the model
/// (`volar_io::sweep::part_columns`, T3259, T3277, T3300) are not among them.
pub fn column_names() -> Vec<String> {
    const OUTPUTS: [&str; 26] = [
        "CL",
        "CD",
        "CY",
        "Cl",
        "Cm",
        "Cn",
        "CLff",
        "CDff",
        "CYff",
        "e",
        "CLa",
        "CYb",
        "Clp",
        "Cmq",
        "Cnr",
        "Cma",
        "Cl_std",
        "Cl_stab",
        "Cn_std",
        "Cn_stab",
        volar_io::sweep::PAST_MCR,
        volar_io::sweep::MESH_ERRORS[0],
        volar_io::sweep::MESH_ERRORS[1],
        STALL_COLUMNS[0],
        STALL_COLUMNS[1],
        STALL_COLUMNS[2],
    ];
    const MODES: [&str; 6] = [
        "short_period",
        "phugoid",
        "dutch_roll",
        "roll",
        "spiral",
        "roll_spiral",
    ];
    const QUANTITIES: [&str; 5] = ["re", "im", "zeta", "wn", "cond"];
    let more = &volar_io::sweep::MORE_DERIVATIVES;
    let mut out: Vec<String> = (OUTPUTS
        .iter()
        .chain(more)
        .chain(&volar_io::sweep::BALANCE_COLUMNS))
    .map(|c| (*c).to_string())
    .collect();
    for m in MODES {
        out.extend(QUANTITIES.iter().map(|q| format!("{m}.{q}")));
    }
    // T1283: the handling-qualities columns (T1905: and the short period's
    // level; T2733: the Dutch roll's ratio and level; T2750: the other
    // modes' levels).
    let more = [
        "n_alpha",
        "cap",
        "sp_level",
        "dutch_roll.phi_beta",
        "dutch_roll.omega2_phi_beta",
        "dutch_roll_level",
        "phugoid_level",
        "roll_level",
        "spiral_level",
        "roll_spiral_level",
    ];
    out.extend(more.map(str::to_string));
    out
}

/// T3277: `dCm/dalpha, per radian`: one of `volar_io::sweep::PART_DERIVATIVES`
/// by its index.
fn derivative_meaning(k: usize) -> String {
    let coefficient = &volar_io::sweep::PART_DERIVATIVES[k][..2];
    let by = [
        "dalpha, per radian",
        "dbeta, per radian",
        "d(pb/2V)",
        "d(qc/2V)",
        "d(rb/2V)",
    ][k % 5];
    format!("d{coefficient}/{by}")
}

/// What an `[output]` column of [`column_names`] holds (T2284), in one
/// line, as the completion's detail.
#[must_use]
pub fn column_meaning(column: &str) -> String {
    // T3259, T3277.
    if let Some((value, name)) = volar_io::sweep::part_column(column) {
        use volar_io::sweep::PartValue;
        let k = match value {
            PartValue::Derivative(k) => k,
            // Of the whole airplane only.
            PartValue::NeutralPoint
            | PartValue::StaticMargin
            | PartValue::ManeuverPoint
            | PartValue::ManeuverMargin => return String::new(),
            // T3944.
            PartValue::PerG => {
                return format!(
                    "how many degrees {name} turns for one g more in a pull-up, at the run case's speed and weight (volar derivs --per-g); NaN where it turns next to no pitching moment"
                );
            }
            // T3155.
            PartValue::Margin => {
                return format!(
                    "how many times its value {name} has left where a mode turns unstable as it shrinks (volar modes --margins 1,0); NaN where none does"
                );
            }
            PartValue::Downwash => {
                return format!(
                    "the flow that `{name}` gets from the other surfaces and the bodies, degrees along its own normal (negative for a downwash)"
                );
            }
            // T3961.
            PartValue::Shear => {
                return format!(
                    "the largest shear along the span of `{name}`, over q and Sref (Vz/(q*Sref) of volar shear)"
                );
            }
            PartValue::Bending => {
                return format!(
                    "the largest bending moment along the span of `{name}`, most often at its root, over q, Sref and Bref (Mx/(q*Bref*Sref) of volar shear)"
                );
            }
            // T3300.
            PartValue::Control(k) => {
                let coefficient = &volar_io::sweep::CONTROL_DERIVATIVES[k][..2];
                return format!(
                    "d{coefficient}/d{name}, per degree of its deflection at a gain of 1"
                );
            }
        };
        let what = derivative_meaning(k);
        return format!("what `{name}` adds to {what}");
    }
    let derivatives = volar_io::sweep::PART_DERIVATIVES;
    if let Some(k) = derivatives.iter().position(|d| *d == column) {
        return derivative_meaning(k);
    }
    let fixed = match column {
        "CL" => "the lift coefficient",
        "CD" => "the drag coefficient",
        "CY" => "the side-force coefficient",
        "Cl" => "the rolling-moment coefficient about the geometry's x axis (aft): minus Cl_std",
        "Cm" => "the pitching-moment coefficient",
        "Cn" => "the yawing-moment coefficient about the geometry's z axis (up): minus Cn_std",
        "CLff" => "the Trefftz-plane lift coefficient",
        "CDff" => "the Trefftz-plane induced drag coefficient",
        "CYff" => "the Trefftz-plane side-force coefficient",
        "e" => "the span efficiency",
        // T2595.
        "Cl_std" => "the rolling-moment coefficient in body axes, x forward (AVL's Cltot)",
        "Cl_stab" => {
            "the rolling-moment coefficient about the stability axes, which a run case trims (AVL's Cl'tot)"
        }
        "Cn_std" => "the yawing-moment coefficient in body axes, z down (AVL's Cntot)",
        "Cn_stab" => {
            "the yawing-moment coefficient about the stability axes, which a run case trims (AVL's Cn'tot)"
        }
        volar_io::sweep::PAST_MCR => {
            "how many strips are past their critical Mach number (Korn's equation, `kappa`)"
        }
        // T2828.
        "CL_mesh_error" => {
            "how far CL is from an endlessly fine mesh's (volar solve --convergence; slow: a second solve at twice the vortex counts)"
        }
        "CDind_mesh_error" => {
            "how far the induced drag is from an endlessly fine mesh's (volar solve --convergence; slow: a second solve at twice the vortex counts)"
        }
        // T3667.
        "stall_margin" => {
            "the least stall margin of the strips, degrees: negative past a section's largest lift (needs `polars` in [sweep])"
        }
        "stalled_strips" => {
            "how many strips are past their section's largest lift (needs `polars` in [sweep])"
        }
        // T3694.
        "made_up_strips" => {
            "how many strips see an angle past their own polar's ends, where `extend_polars` made it up (needs `polars` in [sweep])"
        }
        // T3312.
        "neutral_point" => "the x of the neutral point (AVL's Xnp), Lunit",
        "static_margin" => {
            "how far the center of gravity is ahead of the neutral point, over Cref (0.1 is 10 %; negative is unstable in pitch)"
        }
        // T3944.
        "maneuver_point" => {
            "the x of the center of gravity at which one g more in a pull-up needs no deflection, at the run case's speed and weight, Lunit"
        }
        "maneuver_margin" => {
            "how far the center of gravity is ahead of the maneuver point, over Cref (0.1 is 10 %)"
        }
        "n_alpha" => "the short period's load factor per angle of attack, g per radian",
        "cap" => "the short period's control anticipation parameter, (rad/s)^2 per g",
        "sp_level" => "the short period's MIL-F-8785C level (needs `hq_category` and `hq_class`)",
        "dutch_roll.phi_beta" => "the Dutch roll's bank angle over its sideslip, |phi/beta|",
        "dutch_roll.omega2_phi_beta" => {
            "omega^2 |phi/beta| of the Dutch roll, (rad/s)^2; over 20 it raises the damping limits"
        }
        "dutch_roll_level" => {
            "the Dutch roll's MIL-F-8785C level (needs `hq_category` and `hq_class`)"
        }
        "phugoid_level" => "the phugoid's MIL-F-8785C level (needs `hq_category` and `hq_class`)",
        "roll_level" => {
            "the roll mode's MIL-F-8785C level, by its time constant (needs `hq_category` and `hq_class`)"
        }
        "spiral_level" => {
            "the spiral's MIL-F-8785C level, by its time to double (needs `hq_category` and `hq_class`)"
        }
        "roll_spiral_level" => {
            "the MIL-F-8785C level of a roll mode and a spiral joined into one oscillation, by its damping times frequency (needs `hq_category` and `hq_class`)"
        }
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_string();
    }
    let Some((mode, q)) = column.split_once('.') else {
        return String::new();
    };
    // T3371: the pairs that can be two real roots which are one motion.
    let pair = match mode {
        "short_period" | "dutch_roll" => {
            " (of two real roots, the two as one motion's; NaN when one of them grows)"
        }
        _ => "",
    };
    let mode = match mode {
        "roll_spiral" => "joined roll and spiral".to_string(),
        _ => mode.replace('_', " "),
    };
    match q {
        "re" => format!("the {mode} eigenvalue's real part, 1/s"),
        "im" => format!("the {mode} eigenvalue's imaginary part, rad/s"),
        "zeta" => format!("the {mode} damping ratio{pair}"),
        "wn" => format!("the {mode} natural frequency, rad/s{pair}"),
        "cond" => format!("the {mode} eigenvalue's condition number"),
        _ => String::new(),
    }
}

/// The request that answers the summary of the CSV a sweep wrote (T1771).
pub const SUMMARY_METHOD: &str = "volar/sweepSummary";

/// The summary of the CSV the sweep file at `path` names under `csv`
/// (beside the sweep file, as `volar sweep` writes it): `{"csv", "summary",
/// "error"}`. `summary` is what `volar sweep --summary CSV --json` prints
/// (`docs/cli-json.md`), `null` with `error` saying why there is none: the
/// file does not parse, has no `csv` key, the CSV is not written yet, the
/// program is missing, or its own message.
pub fn sweep_summary(cli: Option<&std::path::Path>, text: &str, path: &std::path::Path) -> Value {
    summary_answer(cli, text, path, "summary", &[])
}

/// The request that answers where an output of that CSV reaches a value
/// (T2702).
pub const FIRST_METHOD: &str = "volar/sweepFirst";

/// Where the output `column` first reaches `value` (as typed) in the CSV of
/// [`sweep_summary`]: `{"csv", "first", "error"}`, with `first` what `volar
/// sweep --summary CSV --first COLUMN=VALUE --between --json` prints
/// (docs/schema/sweep-first.schema.json), a row for each value of the
/// parameter `per` when it is given, among the rows that fit `kept`
/// ([`conditions`]).
pub fn sweep_first(
    cli: Option<&std::path::Path>,
    text: &str,
    path: &std::path::Path,
    (column, value, per): (&str, &str, Option<&str>),
    kept: &[String],
) -> Value {
    let mut more = vec![format!("--first={column}={value}"), "--between".into()];
    more.extend(per.map(|p| format!("--per={p}")));
    more.extend(kept.iter().map(|c| format!("--where={c}")));
    summary_answer(cli, text, path, "first", &more)
}

/// The conditions of a request's `where` (T3825), a list of texts as `volar
/// sweep --summary --where` takes them: none without the key or with `null`,
/// and `None` for anything else.
pub fn conditions(params: &Value) -> Option<Vec<String>> {
    match params.get("where") {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Array(all)) => (all.iter())
            .map(|c| Some(c.as_str()?.to_string()))
            .collect(),
        Some(_) => None,
    }
}

/// The request that answers which rows of that CSV have an output's least
/// or greatest value (T2621).
pub const BEST_METHOD: &str = "volar/sweepBest";

/// The rows with the least value of the output `column`, or with `greatest`
/// the greatest, in the CSV of [`sweep_summary`]: `{"csv", "best",
/// "error"}`, with `best` what `volar sweep --summary CSV --best COLUMN
/// --json` prints (docs/schema/sweep-best.schema.json), a row for each value
/// of the parameter `per` when it is given. T3303: with `--between`, where the
/// parabola through each row and the two beside it turns, unless several
/// parameters vary or the output counts something. `kept` as in
/// [`sweep_first`].
pub fn sweep_best(
    cli: Option<&std::path::Path>,
    text: &str,
    path: &std::path::Path,
    (column, greatest, per): (&str, bool, Option<&str>),
    kept: &[String],
) -> Value {
    let mut more = vec![format!("--best={column}")];
    more.extend(greatest.then(|| "--greatest".into()));
    more.extend(per.map(|p| format!("--per={p}")));
    more.extend(kept.iter().map(|c| format!("--where={c}")));
    let counts = [PAST_MCR, STALL_COLUMNS[1], STALL_COLUMNS[2]];
    if !LEVEL_COLUMNS.contains(&column) && !counts.contains(&column) {
        let between = [&more[..], &["--between".into()]].concat();
        let answer = summary_answer(cli, text, path, "best", &between);
        if !answer["best"].is_null() {
            return answer;
        }
        // Refused, perhaps for the option alone.
    }
    summary_answer(cli, text, path, "best", &more)
}

/// The answer of `volar sweep --summary CSV --json` with the arguments
/// `more` under `key`.
fn summary_answer(
    cli: Option<&std::path::Path>,
    text: &str,
    path: &std::path::Path,
    key: &str,
    more: &[String],
) -> Value {
    let answer = |csv: Option<&std::path::Path>, summary: Value, error: Option<String>| {
        json!({
            "csv": csv.map(|c| c.to_string_lossy().into_owned()),
            key: summary,
            "error": error,
        })
    };
    let Ok(s) = parse_sweep(text) else {
        return answer(
            None,
            Value::Null,
            Some("the sweep file does not parse".into()),
        );
    };
    let Some(name) = s.csv else {
        return answer(
            None,
            Value::Null,
            Some("the sweep file has no csv key: name a CSV file under Output".into()),
        );
    };
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let csv = dir.join(&name);
    if !csv.is_file() {
        return answer(
            Some(&csv),
            Value::Null,
            Some(format!("{name} is not written yet: run the sweep")),
        );
    }
    let Some(cli) = cli else {
        return answer(Some(&csv), Value::Null, Some(crate::run::NO_CLI.into()));
    };
    let mut command = std::process::Command::new(cli);
    command
        .arg("sweep")
        .arg("--summary")
        .arg(&csv)
        .arg("--json")
        .args(more)
        .current_dir(dir);
    let out = match crate::program::output(&mut command) {
        Ok(o) => o,
        Err(e) => {
            let msg = format!("can't run {}: {e}", cli.display());
            return answer(Some(&csv), Value::Null, Some(msg));
        }
    };
    let summary = serde_json::from_slice::<Value>(&out.stdout).unwrap_or(Value::Null);
    if out.status.success() && !summary.is_null() {
        answer(Some(&csv), summary, None)
    } else {
        let msg = String::from_utf8_lossy(&out.stderr).trim_end().to_string();
        answer(Some(&csv), Value::Null, Some(msg))
    }
}

/// The request that solves a sweep's failed points again into its CSV
/// (T1788).
pub const RERUN_METHOD: &str = "volar/sweepRerun";

/// T1791: the failed rows before and after a rerun, from `volar sweep
/// --rerun-failed`'s stderr line `volar sweep: N failed point(s) run again:
/// S solved, A still failed`.
pub fn rerun_counts(stderr: &str) -> Option<(usize, usize)> {
    let line = stderr.lines().find(|l| l.contains(" run again: "))?;
    let rest = line.strip_prefix("volar sweep: ")?;
    let before = rest.split_whitespace().next()?.parse().ok()?;
    let after = rest
        .rsplit(", ")
        .next()?
        .strip_suffix(" still failed")?
        .parse()
        .ok()?;
    Some((before, after))
}

/// T1793: the failed rows before and after a rerun, from `volar sweep
/// --rerun-failed --json`'s object `{"rerun": {"before", "after"}, ...}`.
pub fn rerun_json_counts(stdout: &str) -> Option<(usize, usize)> {
    let v: Value = serde_json::from_str(stdout.trim()).ok()?;
    let r = v.get("rerun")?;
    let count = |k: &str| r.get(k)?.as_u64().and_then(|n| usize::try_from(n).ok());
    Some((count("before")?, count("after")?))
}

/// T1794: the rows (from 1, in file order) that still fail after a rerun,
/// from `volar sweep --rerun-failed --json`'s `summary.failed_rows`.
pub fn rerun_json_rows(stdout: &str) -> Option<Vec<usize>> {
    let v: Value = serde_json::from_str(stdout.trim()).ok()?;
    v.get("summary")?
        .get("failed_rows")?
        .as_array()?
        .iter()
        .map(|n| n.as_u64().and_then(|n| usize::try_from(n).ok()))
        .collect()
}

/// The request for the model of one row of a sweep's results (T3143).
pub const ROW_MODEL_METHOD: &str = "volar/sweepRowModel";

/// The answer to [`ROW_MODEL_METHOD`] for row `row` (from 1) of `csv`, a file
/// that the sweep file at `path` names and wrote: `{"path", "text"}`, the
/// model `volar sweep --models` writes for the point as `model-N.avl`, here
/// for the folder of the sweep's own model, where its airfoil files are.
/// `text` is `null` where nothing of the model is swept: `path` is the
/// sweep's model then. `{"error"}` when the saved sweep file is not the one
/// that wrote the CSV.
pub fn sweep_row_model(path: &std::path::Path, csv: &str, row: usize) -> Value {
    let file = path.parent().unwrap_or(std::path::Path::new("")).join(csv);
    let found = std::fs::read(&file)
        .map_err(|e| volar_io::text::missing(std::path::Path::new(""), &file, &e))
        .and_then(|bytes| {
            let text = volar_io::text::decode(&bytes).text.into_owned();
            volar_aero::sweep::row_model(path, &text, row).map_err(|e| e.to_string())
        });
    let model = match found {
        Ok(model) => model,
        Err(e) => return json!({ "error": format!("{csv}: {e}") }),
    };
    if !model.swept {
        return json!({ "path": model.model.to_string_lossy(), "text": null });
    }
    match volar_io::avl::write_avl(&model.file) {
        Ok(text) => json!({
            "path": model.model.with_file_name(format!("model-{}.avl", model.number)).to_string_lossy(),
            "text": text,
        }),
        Err(e) => json!({ "error": e.to_string() }),
    }
}

/// `volar sweep FILE --rerun-failed CSV --output CSV --force --json` for the sweep
/// file at `path` (whose editor text is `text`) and the CSV its `csv` key
/// names: `{"csv", "ok", "error"}`. Refused, with `ok: false` and why,
/// before running when the file does not parse, has no csv key, differs
/// from the saved file (the program reads the saved one), its CSV is not
/// written yet, or the program is missing; otherwise the program's own
/// message on failure. T1791: `before` and `after` are the failed rows'
/// counts before and after the rerun, `null` without a run. T1793: they
/// come from the program's JSON answer ([`rerun_json_counts`]); a program
/// older than T1792 refuses `--json` there (a usage error, exit code 2),
/// so the request runs again without it and reads the `volar sweep: N failed points run again: ...`
/// line ([`rerun_counts`]). T1794: `stillFailed` lists the rows (from 1)
/// that still fail, from the JSON answer; `null` without it.
pub fn sweep_rerun(cli: Option<&std::path::Path>, text: &str, path: &std::path::Path) -> Value {
    let answer = |csv: Option<&std::path::Path>, error: Option<String>| {
        json!({
            "csv": csv.map(|c| c.to_string_lossy().into_owned()),
            "ok": error.is_none(),
            "error": error,
            "before": null,
            "after": null,
            "stillFailed": null,
        })
    };
    let Ok(s) = parse_sweep(text) else {
        return answer(None, Some("the sweep file does not parse".into()));
    };
    let Some(name) = s.csv else {
        return answer(
            None,
            Some("the sweep file has no csv key: name a CSV file under Output".into()),
        );
    };
    let dir = path.parent().unwrap_or(std::path::Path::new(""));
    let csv = dir.join(&name);
    let saved = std::fs::read(path).map(|b| volar_io::text::decode(&b).text.into_owned());
    if saved.as_deref().ok() != Some(text) {
        return answer(Some(&csv), Some("save the sweep file first".into()));
    }
    if !csv.is_file() {
        return answer(
            Some(&csv),
            Some(format!("{name} is not written yet: run the sweep")),
        );
    }
    let Some(cli) = cli else {
        return answer(Some(&csv), Some(crate::run::NO_CLI.into()));
    };
    let run = |json: bool| {
        let mut c = std::process::Command::new(cli);
        c.arg("sweep")
            .arg(path)
            .arg("--rerun-failed")
            .arg(&csv)
            .arg("--output")
            .arg(&csv)
            .arg("--force")
            .current_dir(dir);
        if json {
            c.arg("--json");
        }
        // Not `program::output`: ended while it writes, it would leave half a CSV.
        c.output()
    };
    let mut out = run(true);
    if let Ok(o) = &out {
        // A usage error (exit code 2, as clap's): a program older than T1792.
        if o.status.code() == Some(2) {
            out = run(false);
        }
    }
    match out {
        Err(e) => answer(
            Some(&csv),
            Some(format!("can't run {}: {e}", cli.display())),
        ),
        Ok(o) if o.status.success() => {
            let mut a = answer(Some(&csv), None);
            let stdout = String::from_utf8_lossy(&o.stdout);
            let counts = rerun_json_counts(&stdout)
                .or_else(|| rerun_counts(&String::from_utf8_lossy(&o.stderr)));
            if let Some(rows) = rerun_json_rows(&stdout) {
                a["stillFailed"] = json!(rows);
            }
            if let Some((before, after)) = counts {
                a["before"] = json!(before);
                a["after"] = json!(after);
            }
            a
        }
        Ok(o) => {
            let msg = String::from_utf8_lossy(&o.stderr).trim_end().to_string();
            answer(Some(&csv), Some(msg))
        }
    }
}

/// The request that answers the first points of an open sweep file (T1748).
pub const POINTS_METHOD: &str = "volar/sweepPoints";

/// How many points `volar/sweepPoints` gives at most.
pub const PREVIEW_POINTS: usize = 20;

/// The largest sweep whose points `volar/sweepPoints` builds (they are all
/// built to take the first ones, as `volar sweep` builds them).
pub const PREVIEW_BUILD_MAX: usize = 100_000;

/// The `volar/sweepPoints` answer for a sweep file's text (T1748): `null`
/// when it does not parse; else `{"parameters": [path...], "total": n,
/// "points": [[value...]...]}` with the first [`PREVIEW_POINTS`] of
/// `SweepFile::points` (one value per parameter, in file order), `total`
/// its point count (`null` when too large to count) and `points` `null`
/// when the sweep has more than [`PREVIEW_BUILD_MAX`] points. T2594: with
/// `[[derived]]` tables also `derived`, `{"paths", "points"}` as `volar
/// sweep --dry-run --json` gives it, one row per point given (left out
/// when an expression divides by zero at one of them).
pub fn sweep_points(text: &str) -> Value {
    sweep_points_at(text, None)
}

/// [`sweep_points`] of the sweep file at `path` (T1892): when the points
/// are built and the model (beside the sweep file) parses, also
/// `geometries` and `design_sets` as `volar sweep --dry-run --json` gives
/// them ([`volar_io::sweep::point_groups`]; 1 and 1 for a sweep of
/// run-case names only, without reading the model).
pub fn sweep_points_at(text: &str, path: Option<&std::path::Path>) -> Value {
    let Ok(s) = parse_sweep(text) else {
        return Value::Null;
    };
    let total = s.point_count();
    let built = matches!(total, Some(n) if n <= PREVIEW_BUILD_MAX);
    let points = built.then(|| {
        let mut p = s.points();
        p.truncate(PREVIEW_POINTS);
        p
    });
    let parameters: Vec<&str> = s.parameters.iter().map(|p| p.path.as_str()).collect();
    let mut out = json!({"parameters": parameters, "total": total, "points": points});
    // T2594: the derived values at those points, as the dry run gives them.
    if let Some(points) = points.filter(|_| !s.derived.is_empty()) {
        let values: Result<Vec<_>, _> = points.iter().map(|p| s.derived_values(p)).collect();
        if let Ok(values) = values {
            let paths: Vec<&str> = s.derived.iter().map(|d| d.path.as_str()).collect();
            out["derived"] = json!({"paths": paths, "points": values});
        }
    }
    if let Some(path) = path.filter(|_| built) {
        let groups = if s.derived.is_empty()
            && s.parameters
                .iter()
                .all(|p| RUN_CASE_NAMES.contains(&p.path.as_str()))
        {
            Some((1, 1))
        } else {
            let model = path
                .parent()
                .unwrap_or(std::path::Path::new(""))
                .join(&s.model);
            std::fs::read(&model).ok().and_then(|bytes| {
                let dir = model.parent().unwrap_or(std::path::Path::new(""));
                volar_geom::input::load_avl_bytes(&bytes, dir)
                    .ok()
                    .map(|file| {
                        let g = volar_io::sweep::point_groups(&s, &file);
                        (g.geometries, g.design_sets)
                    })
            })
        };
        if let Some((g, d)) = groups {
            out["geometries"] = json!(g);
            out["design_sets"] = json!(d);
        }
    }
    out
}

/// T2208: `volar_aero::mach::MachError`'s message for a Mach number the
/// Prandtl-Glauert correction can't use (volar-lsp does not link
/// volar-aero; a test compares the two).
pub fn mach_message(mach: f64) -> String {
    format!(
        "Mach {mach} is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs"
    )
}

/// T2208: for a `Mach` parameter, each value outside 0 <= Mach < 1 (in
/// the order the points first take it) with the points (from 1) that
/// take it, as `(line, message)` on the parameter's line; none for a
/// sweep of more than [`DERIVED_CHECK_POINTS`] points.
pub fn mach_warnings(s: &volar_io::sweep::SweepFile) -> Vec<(usize, String)> {
    let Some(k) = s.parameters.iter().position(|p| p.path == "Mach") else {
        return Vec::new();
    };
    if s.point_count().is_none_or(|n| n > DERIVED_CHECK_POINTS) {
        return Vec::new();
    }
    let mut bad: Vec<(f64, Vec<usize>)> = Vec::new();
    for (i, p) in s.points().iter().enumerate() {
        let m = p[k];
        if (0.0..1.0).contains(&m) {
            continue;
        }
        match bad.iter_mut().find(|(v, _)| v.to_bits() == m.to_bits()) {
            Some((_, pts)) => pts.push(i + 1),
            None => bad.push((m, vec![i + 1])),
        }
    }
    let line = s.parameters[k].line;
    bad.into_iter()
        .map(|(m, pts)| {
            // T2219: the first ten points, then how many more.
            let list: Vec<String> = pts.iter().take(10).map(ToString::to_string).collect();
            let more = if pts.len() > 10 {
                format!(" and {} more", pts.len() - 10)
            } else {
                String::new()
            };
            let what = if pts.len() == 1 { "point" } else { "points" };
            (
                line,
                format!("{} ({what} {}{more})", mach_message(m), list.join(", ")),
            )
        })
        .collect()
}

/// The diagnostics of a sweep file's text: [`parse_sweep`]'s error, from
/// the start of its line to the line's end (none when the file parses).
pub fn sweep_diagnostics(text: &str) -> Vec<Diagnostic> {
    sweep_diagnostics_at(text, None)
}

/// [`sweep_diagnostics`] of the sweep file at `path` (T1739): when it
/// parses, also each model, mass, run or polars key whose file (beside the sweep
/// file) does not read, on that key's line, with the message `volar sweep`
/// gives ("mass file DIR/x.mass: No such file or directory (os error 2)"),
/// and (T1922) a level column without the levels' category and
/// class, on its line, when the mass file reads, or (T1923) the first mode
/// column, on its line, when no mass file reads; (T1924) the first
/// `[output]` column `volar sweep` does not know, with its message, with or
/// without a path.
pub fn sweep_diagnostics_at(text: &str, path: Option<&std::path::Path>) -> Vec<Diagnostic> {
    match parse_at(text, path) {
        Ok(s) => {
            let mut d: Vec<Diagnostic> = file_errors(&s, path)
                .into_iter()
                .filter_map(|(_, line, message)| {
                    Some(diagnostics::line_diagnostic(
                        text,
                        line,
                        DiagnosticSeverity::ERROR,
                        &message?,
                    ))
                })
                .collect();
            let mass = used_files(&s, path)[0].is_some();
            // T2320: a named mass or run file that reads while the model's
            // own companion also exists: which one `volar sweep` uses.
            for (line, message) in companion_notes(&s, path) {
                d.push(diagnostics::line_diagnostic(
                    text,
                    line,
                    DiagnosticSeverity::INFORMATION,
                    &message,
                ));
            }
            // T2352: each swept path the base case trims, as information
            // on its `path` line.
            for (name, message) in trimmed_paths(&s, path) {
                let Some(p) = s.parameters.iter().find(|p| p.path == name) else {
                    continue;
                };
                let quoted = format!("\"{name}\"");
                let lines: Vec<&str> = text.lines().collect();
                let row = (p.line..lines.len()).find(|&r| {
                    let l = lines[r].trim_start();
                    l.starts_with("path") && l.contains(&quoted)
                });
                if let Some(row) = row {
                    d.push(diagnostics::line_diagnostic(
                        text,
                        row + 1,
                        DiagnosticSeverity::INFORMATION,
                        &message,
                    ));
                }
            }
            // T2765: rate terms that find no wake lag in the model, on
            // the `rate_terms` line.
            let model = path.map(|p| beside(p, &s.model));
            if let Some(note) = model.and_then(|m| volar_geom::mesh::sweep_lag_note(&s, &m))
                && let Some(row) = key_row(text, "rate_terms")
            {
                d.push(diagnostics::line_diagnostic(
                    text,
                    row + 1,
                    DiagnosticSeverity::INFORMATION,
                    &note,
                ));
            }
            // T3329: what the base run case leaves out though the model
            // gives it.
            if let Some((_, note)) = left_out(&s, path)
                && let Some(row) = left_out_row(text)
            {
                d.push(diagnostics::line_diagnostic(
                    text,
                    row + 1,
                    DiagnosticSeverity::INFORMATION,
                    &note,
                ));
            }
            // T3969: the model's surfaces that weaken each other; T4058: its
            // doubtful reference size.
            let doubts = reference_doubts(&s, path);
            for note in split_wings(&s, path).into_iter().chain(doubts) {
                if let Some(row) = key_row(text, "model") {
                    d.push(diagnostics::line_diagnostic(
                        text,
                        row + 1,
                        DiagnosticSeverity::INFORMATION,
                        &note,
                    ));
                }
            }
            // T3940: and what is odd about it.
            for (_, note) in case_notes(&s, path) {
                if let Some(row) = left_out_row(text) {
                    d.push(diagnostics::line_diagnostic(
                        text,
                        row + 1,
                        DiagnosticSeverity::INFORMATION,
                        &note,
                    ));
                }
            }
            // T3425: a fast path that no point takes.
            if let Some(note) = idle_fast(&s, path)
                && let Some(row) = key_row(text, "fast")
            {
                d.push(diagnostics::line_diagnostic(
                    text,
                    row + 1,
                    DiagnosticSeverity::INFORMATION,
                    &note,
                ));
            }
            // T2340: a run case the run file the sweep reads does not have.
            if let Some((line, message)) = case_error(&s, text, path) {
                d.push(diagnostics::line_diagnostic(
                    text,
                    line,
                    DiagnosticSeverity::ERROR,
                    &message,
                ));
            }
            // T1924: the first column `volar sweep` does not know, with its message.
            // (volar-lsp does not link volar-aero: the names come from
            // `column_names`, and a test checks the text against
            // `volar_aero::sweep::SweepFileError::Column`.)
            let names = column_names();
            let all: Vec<&str> = names.iter().map(String::as_str).collect();
            // T1943: every such column, each on its line.
            let unknown =
                |c: &String| !names.contains(c) && volar_io::sweep::part_column(c).is_none();
            for k in (0..s.columns.len()).filter(|&k| unknown(&s.columns[k])) {
                d.push(diagnostics::line_diagnostic(
                    text,
                    s.column_lines[k],
                    DiagnosticSeverity::ERROR,
                    &format!(
                        "[output] column `{}` is none of {}, {} and the mode columns {}{}",
                        s.columns[k],
                        names[..OTHER_COLUMNS].join(", "),
                        volar_io::sweep::PART_COLUMNS,
                        names[OTHER_COLUMNS..].join(", "),
                        volar_io::sweep::column_hint(&s.columns[k], &all)
                    ),
                ));
            }
            // T1929: more points than `max_points`, as `volar sweep` refuses
            // it before reading any file.
            if let Some(max) = s.max_points {
                let count = s.point_count();
                if count.is_none_or(|n| n > max) {
                    let message = match count {
                        Some(n) => {
                            format!("the sweep has {n} points, more than max_points = {max}")
                        }
                        None => format!(
                            "the sweep has more than {} points, more than max_points = {max}",
                            usize::MAX
                        ),
                    };
                    d.push(diagnostics::line_diagnostic(
                        text,
                        s.max_points_line,
                        DiagnosticSeverity::ERROR,
                        &message,
                    ));
                }
            }
            // T2208: a Mach parameter value the solve refuses, a warning on
            // the parameter's line naming its points.
            d.extend(mach_warnings(&s).into_iter().map(|(line, message)| {
                diagnostics::line_diagnostic(text, line, DiagnosticSeverity::WARNING, &message)
            }));
            // T1944: each unknown sensitivity path.
            for (line, message) in sensitivity_errors(&s, path) {
                d.push(diagnostics::line_diagnostic(
                    text,
                    line,
                    DiagnosticSeverity::ERROR,
                    &message,
                ));
            }
            // T1925: the parameter `volar sweep` can't bind; T1942: after a
            // derived expression that divides by zero, which `volar sweep`
            // refuses before loading the model (T1936), so it needs none.
            let binding = match derived_zero(&s) {
                Some(zero) => vec![zero],
                None => binding_errors(&s, path),
            };
            for (line, message) in binding {
                d.push(diagnostics::line_diagnostic(
                    text,
                    line,
                    DiagnosticSeverity::ERROR,
                    &message,
                ));
            }
            // T1923: a mode column when no mass file reads (with a path),
            // as `volar sweep` refuses it; T1943: every one, each on its line.
            let modes = &column_names()[OTHER_COLUMNS..];
            let no_mass = path.is_some() && !mass;
            let of_modes = |c: &String| modes.contains(c) || volar_io::sweep::is_margin(c);
            for k in (0..s.columns.len()).filter(|&k| no_mass && of_modes(&s.columns[k])) {
                d.push(diagnostics::line_diagnostic(
                    text,
                    s.column_lines[k],
                    DiagnosticSeverity::ERROR,
                    &format!(
                        "mode column `{}` needs a mass file (the system's mass and inertia)",
                        s.columns[k]
                    ),
                ));
            }
            // T3667: a stall column without section polars.
            if s.polars.is_none()
                && let Some(k) =
                    (s.columns.iter()).position(|c| STALL_COLUMNS.contains(&c.as_str()))
            {
                d.push(diagnostics::line_diagnostic(
                    text,
                    s.column_lines[k],
                    DiagnosticSeverity::ERROR,
                    &stall_needs_polars(&s.columns[k]),
                ));
            }
            // T3674: polars carried on for nothing.
            if let Some(line) = s.idle_extend() {
                d.push(diagnostics::line_diagnostic(
                    text,
                    line,
                    DiagnosticSeverity::ERROR,
                    volar_io::sweep::EXTEND_NEEDS_STALL,
                ));
            }
            // T1922: a level column without the levels, which `volar sweep`
            // refuses before any point runs (when the mass file reads).
            if s.hq.is_none()
                && mass
                && let Some(k) =
                    (s.columns.iter()).position(|c| LEVEL_COLUMNS.contains(&c.as_str()))
            {
                d.push(diagnostics::line_diagnostic(
                    text,
                    s.column_lines[k],
                    DiagnosticSeverity::ERROR,
                    &level_needs_hq(&s.columns[k]),
                ));
            }
            d
        }
        // T3078: every refused table, the one `volar sweep` stops with first.
        Err(_) => volar_io::sweep::sweep_refusals(text, path.and_then(std::path::Path::parent))
            .iter()
            .map(|e| {
                diagnostics::line_diagnostic(text, e.line, DiagnosticSeverity::ERROR, &e.message)
            })
            .collect(),
    }
}

/// T2320: for `[sweep]` `mass` and `run` names whose files read, while
/// the model's companion file of that kind (same name, `.mass` or `.run`)
/// exists and is another file, the line and a note that `volar sweep` reads
/// the named file, not the companion.
fn companion_notes(s: &SweepFile, path: Option<&std::path::Path>) -> Vec<(usize, String)> {
    let Some(dir) = path.map(|p| p.parent().unwrap_or(std::path::Path::new(""))) else {
        return Vec::new();
    };
    let model = dir.join(&s.model);
    [
        ("mass", s.mass.as_ref(), s.mass_line),
        ("run", s.run.as_ref(), s.run_line),
    ]
    .into_iter()
    .filter_map(|(ext, name, line)| {
        let named = dir.join(name?);
        let companion = volar_io::case::companion_path(&model, ext);
        let same = match (named.canonicalize(), companion.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        (std::fs::read(&named).is_ok() && companion.is_file() && !same).then(|| {
            let file = |p: &std::path::Path| {
                p.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            };
            (
                line,
                format!(
                    "`volar sweep` reads {} here, not the model's own {} beside it",
                    name.map_or_else(String::new, |n| n.to_string()),
                    file(&companion)
                ),
            )
        })
    })
    .collect()
}

/// T1739, T1740: the model, mass, run and (T2992) polars keys of `s` (the sweep file at
/// `path`) as `(key, line, error)`: the message `volar sweep` gives when
/// the file the key names (beside the sweep file) does not read, else
/// `None`; `None` for every key without a path or without the key. T3682: last
/// `extend_polars`, only where the polars have nothing to carry on.
fn file_errors(
    s: &SweepFile,
    path: Option<&std::path::Path>,
) -> Vec<(&'static str, usize, Option<String>)> {
    let dir = path.map(|p| p.parent().unwrap_or(std::path::Path::new("")));
    let extend = extended_polars(s, path).and_then(Result::err);
    let extend_line = s.polars.as_ref().map_or(0, |p| p.extend_line);
    [
        ("model", Some(&s.model), s.model_line),
        ("mass", s.mass.as_ref(), s.mass_line),
        ("run", s.run.as_ref(), s.run_line),
        // T2992: the section polars' side file.
        (
            "polars",
            s.polars.as_ref().map(|p| &p.file),
            s.polars.as_ref().map_or(0, |p| p.line),
        ),
    ]
    .into_iter()
    .map(|(what, name, line)| {
        let message = dir.zip(name).and_then(|(dir, name)| {
            let p = dir.join(name);
            let e = std::fs::read(&p).err()?;
            let why = volar_io::text::missing(dir, &p, &e);
            Some(format!("{what} file {}: {why}", p.display()))
        });
        (what, line, message)
    })
    .chain(extend.map(|e| ("extend_polars", extend_line, Some(e))))
    .collect()
}

/// The `volar/sweep` answer for a sweep file's text: `{"schema": 1,
/// "error": null, "sweep": {...}, "files": {...}}` when it parses,
/// `{"schema": 1, "error": {"line", "message"}, "sweep": null}` when not.
/// `files` (T1740) has a `model`, `mass`, `run` and `polars` key each: `null` here
/// (no path), see [`sweep_form_at`]. `points` (T1746) is the number of
/// points the sweep runs (`SweepFile::point_count`, the count `volar sweep`
/// checks against `max_points`), `null` when it does not fit a `usize`.
/// `paths` (T1751) lists the names a parameter may set: here only the
/// run-case names (no model to read), see [`sweep_form_at`]. `columns`
/// (T1753) lists the `[output]` column names ([`column_names`]).
pub fn sweep_form(text: &str) -> Value {
    sweep_form_at(text, None)
}

/// [`sweep_form`] of the sweep file at `path` (T1740): `files` gives each
/// model, mass or run key's error when its file does not read (the
/// diagnostic's message), else `null`; `paths` (T1751) also has the
/// model's control, design and model paths when the model reads; `uses`
/// (T1758) names the mass and run files `volar sweep` reads (named, or the
/// model's companions; `null` when none reads; `uses` itself is `null`
/// without a path), `used_lines` (T3096) what the sweep uses in the lines of
/// `volar check` (`null` for one the check refuses for a file or a division by zero) and `cases` the run cases
/// of that run file (`{number, title, trim}`; empty without one); `derived_error`
/// (T1931) is `{line, message}` of the first `[[derived]]` expression that
/// divides by zero at a point (up to [`DERIVED_CHECK_POINTS`] points), else
/// `null`; `mach_warnings` (T2209) lists [`mach_warnings`] as `{line,
/// message}` (empty without a refused Mach value); `dropped_trims` (T2363)
/// lists each swept path whose trim in the base run case the sweep drops
/// as `{path, message}` (empty without one, or without a path);
/// `companion_notes` (T2434) has a `mass` and `run` key each: the
/// information note the text editor gives a named file that is not the
/// model's own while that one exists (T2320), else `null`; `no_wake_lag`
/// (T2771) is `{message, lag_pairs}` when the rate terms find no wake lag in
/// the model (T2765), its pairs as `UPSTREAM:DOWNSTREAM` or `null` when a
/// name can't stand in the list, else `null`; `left_out` (T3329) is `{line,
/// message}` when the base run case has no line for a value that the model
/// gives and the sweep doesn't set, else `null`; `case_notes` (T3940) lists
/// [`volar_aero::sweep::base_case_notes`] the same way; `split_wings` (T3969),
/// the notes on the model's surfaces that meet in different components, and
/// `reference_doubts` (T4058), on its `Sref` and `Bref`; `exact_points` (T3397) says
/// that `fast` is for the sensitivities alone, else `null`; `extended_polars`
/// (T3682) is `{above, below, left, message}`: past which angles the section
/// polars are made up with `extend_polars`, else `null` (then `files` has the
/// key `extend_polars` when no polar can be carried on); `no_flap_table`
/// (T3795) is `{controls, message}` when the sweep turns a control on strips
/// with a polar and the side file has no flap table for it, else `null`.
pub fn sweep_form_at(text: &str, path: Option<&std::path::Path>) -> Value {
    match parse_at(text, path) {
        Ok(s) => {
            let uses = used_files(&s, path);
            let notes = companion_notes(&s, path);
            let note_on = |line: usize| {
                notes
                    .iter()
                    .find(|(l, _)| *l == line && line > 0)
                    .map(|(_, m)| m.clone())
            };
            let companion = json!({"mass": note_on(s.mass_line), "run": note_on(s.run_line)});
            let files: serde_json::Map<String, Value> = file_errors(&s, path)
                .into_iter()
                .map(|(what, _, m)| (what.to_string(), json!(m)))
                .collect();
            json!({
                "schema": 1,
                "error": null,
                "sweep": form(&s),
                "files": files,
                "points": s.point_count(),
                "paths": parameter_paths(&s, path),
                // T3249: the header values that the base run case has its own of.
                "held": held_paths(&s, path)
                    .into_iter()
                    .map(|h| json!({"path": h.path, "swept": h.swept, "sensitivity": h.sensitivity}))
                    .collect::<Vec<_>>(),
                "columns": columns_of(&s, path),
                // Without a path nothing is known about the files.
                "uses": path.map(|_| json!({"mass": uses[0].as_ref().map(|p| p.display().to_string()),
                         "run": uses[1].as_ref().map(|p| p.display().to_string())})),
                "used_lines": path.and_then(|p| used_lines(&s, p, &uses)),
                "cases": used_cases(&s, path, uses[1].as_deref()),
                "derived_error": derived_zero(&s).map(|(line, message)| json!({"line": line, "message": message})),
                // T2209: the Mach values the solve refuses (T2208).
                "mach_warnings": mach_warnings(&s)
                    .into_iter()
                    .map(|(line, message)| json!({"line": line, "message": message}))
                    .collect::<Vec<_>>(),
                // T2363: the base case's trims the sweep drops (T2350).
                "dropped_trims": trimmed_paths(&s, path)
                    .into_iter()
                    .map(|(name, message)| json!({"path": name, "message": message}))
                    .collect::<Vec<_>>(),
                // T2434: the T2320 notes, for the mass and run fields.
                "companion_notes": companion,
                "no_wake_lag": path
                    .and_then(|p| volar_geom::mesh::sweep_no_wake_lag(&s, &beside(p, &s.model)))
                    .map(|n| json!({
                        "message": n.sweep_note(s.mode_system.lag.is_some()),
                        "lag_pairs": n.options(),
                    })),
                "left_out": left_out(&s, path)
                    .map(|(line, message)| json!({"line": line, "message": message})),
                "case_notes": (case_notes(&s, path).into_iter())
                    .map(|(line, message)| json!({"line": line, "message": message}))
                    .collect::<Vec<_>>(),
                "split_wings": split_wings(&s, path),
                "reference_doubts": reference_doubts(&s, path),
                "exact_points": exact_points(&s, path),
                "extended_polars": extended_polars(&s, path).and_then(Result::ok).map(|e| {
                    json!({"above": e.above, "below": e.below, "left": e.left, "message": e.note()})
                }),
                // T3960: what the run case lacks for the load factor.
                "load_factor_error": path
                    .filter(|_| s.load_factor.is_some())
                    .and_then(|p| s.case_beside(p.parent()?))
                    .and_then(|case| {
                        let all = s.load_factor_refusals(&case);
                        all.into_iter().find(|e| e.line == s.load_factor_line)
                    })
                    .map(|e| e.message),
                "no_flap_table": no_flap_table(&s, path)
                    .map(|f| json!({"controls": f.controls, "message": f.note()})),
                "polar_warnings": polar_warnings(&s, path),
            })
        }
        Err(e) => json!({
            "schema": 1,
            "error": {"line": e.line, "message": e.message},
            "sweep": null,
        }),
    }
}

fn form(s: &SweepFile) -> Value {
    let sampling = match s.sampling {
        Sampling::Factorial => json!({"kind": "factorial"}),
        Sampling::Zip => json!({"kind": "zip"}),
        // The seed as text: a u64 does not fit a JavaScript number.
        Sampling::Lhs { samples, seed } => {
            json!({"kind": "lhs", "samples": samples, "seed": seed.to_string()})
        }
    };
    let parameters: Vec<Value> = s
        .parameters
        .iter()
        .map(|p| {
            let values = match &p.values {
                Values::List(v) => json!({"kind": "list", "values": v}),
                Values::Count { start, stop, count } => {
                    json!({"kind": "count", "start": start, "stop": stop, "count": count})
                }
                Values::Step { start, stop, step } => {
                    json!({"kind": "step", "start": start, "stop": stop, "step": step})
                }
                Values::Bounds { start, stop } => {
                    json!({"kind": "bounds", "start": start, "stop": stop})
                }
            };
            json!({"path": p.path, "line": p.line, "values": values})
        })
        .collect();
    let derived: Vec<Value> = s
        .derived
        .iter()
        .map(|d| json!({"path": d.path, "expr": d.text, "line": d.line}))
        .collect();
    let lines = |names: &[String], lines: &[usize]| -> Vec<Value> {
        names
            .iter()
            .zip(lines)
            .map(|(n, l)| json!({"name": n, "line": l}))
            .collect()
    };
    json!({
        "model": s.model,
        "mass": s.mass,
        "run": s.run,
        "case": s.case,
        // T3960: at how many g every point is flown, or null.
        "load_factor": s.load_factor,
        "sampling": sampling,
        "parameters": parameters,
        "derived": derived,
        "columns": lines(&s.columns, &s.column_lines),
        "sensitivities": lines(&s.sensitivities, &s.sensitivity_lines),
        // T1559: the sensitivities' steps (empty when not given) and
        // tolerance (or null).
        "sensitivity_steps": s.sensitivity_control.steps,
        "sensitivity_tol": s.sensitivity_control.tol,
        "csv": s.csv,
        "max_points": s.max_points,
        // T1913: the level columns' category and class, or null.
        "hq": s.hq.as_ref().map(|(a, b)| json!({"category": a, "class": b})),
        // T1603: the mode columns' options the file has (each null when
        // not given), or null with none of them.
        "mode_system": (s.mode_system != volar_io::sweep::ModeSystem::default()).then(|| {
            json!({
                "approximate": s.mode_system.approximate,
                "rate_terms": s.mode_system.rate_terms,
                "lag": s.mode_system.lag,
                // T2764: as the file writes them, empty when not given.
                "lag_pairs": s.mode_system.lag_pairs.iter()
                    .map(|(a, b)| format!("{a}:{b}")).collect::<Vec<_>>(),
            })
        }),
        // T2680: the past_mcr column's technology factor, or null.
        "kappa": s.kappa,
        // T2992: the section polars and their options, or null.
        "polars": s.polars.as_ref().map(|p| {
            json!({
                "file": p.file,
                "karman_tsien": p.karman_tsien,
                "wave_drag": p.wave_drag,
                "extend_polars": p.extend,
            })
        }),
        "fast": s.fast,
    })
}
