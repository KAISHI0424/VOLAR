//! T3913: the names that the documentation writes exist: a setting, command
//! or view of the editor extension and a function of the Python package
//! (`volar.x`), a command by its title (**VOLAR: Show Trefftz Plane**), a key
//! of a sweep file (`fast = true`) and a keyword of a Python function
//! (`volar.solve("x.avl", cl=0.5)`). written_options.rs does so for the
//! command lines.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use volar_io::sweep::{DERIVED_KEYS, OUTPUT_KEYS, PARAMETER_KEYS, SWEEP_KEYS};
use volar_testdata::workspace_root;

/// The pages about sweep files, whose `key = value` is a key of one.
const SWEEP_PAGES: [&str; 5] = [
    "docs/sweep.md",
    "docs/sweeps.md",
    "docs/designs.md",
    "docs/vscode-model.md",
    "editors/vscode/README.md",
];

/// Files, not names: `volar.exe`.
const FILES: [&str; 3] = ["exe", "vsix", "pyi"];

struct Known {
    /// What follows `volar.`.
    names: BTreeSet<String>,
    titles: BTreeSet<String>,
    keys: BTreeSet<&'static str>,
    /// Each Python function's keywords, those of its overloads together.
    keywords: BTreeMap<String, BTreeSet<String>>,
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The word that `text` starts with.
fn word(text: &str) -> &str {
    &text[..text.find(|c| !is_word(c)).unwrap_or(text.len())]
}

/// What stands between the bracket `text` starts with and the one that
/// closes it, without what is in brackets or in quotes inside.
fn in_brackets(text: &str) -> String {
    let (mut depth, mut quote, mut out) = (0, None, String::new());
    for c in text.chars() {
        match (quote, c) {
            (Some(q), _) => {
                if c == q {
                    quote = None;
                }
                continue;
            }
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ if depth == 1 => out.push(c),
            _ => {}
        }
    }
    out
}

fn known() -> Known {
    let root = workspace_root();
    let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
    let package: serde_json::Value =
        serde_json::from_str(&read("editors/vscode/package.json")).unwrap();
    let of = &package["contributes"];
    let mut names: BTreeSet<String> = FILES.map(String::from).into();
    let mut add = |name: &str| names.extend(name.strip_prefix("volar.").map(String::from));
    for name in (of["configuration"]["properties"].as_object().unwrap()).keys() {
        add(name);
    }
    let mut titles = BTreeSet::new();
    for c in of["commands"].as_array().unwrap() {
        add(c["command"].as_str().unwrap());
        titles.insert(c["title"].as_str().unwrap().to_string());
    }
    for v in of["views"].as_object().unwrap().values() {
        for v in v.as_array().unwrap() {
            add(v["id"].as_str().unwrap());
        }
    }
    let stubs = read("python/volar-py/volar.pyi").replace("\r\n", "\n");
    let mut keywords: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (at, _) in stubs.match_indices("def ") {
        let name = word(&stubs[at + 4..]);
        let of = keywords.entry(name.to_string()).or_default();
        let arguments = in_brackets(&stubs[at + 4 + name.len()..]);
        of.extend(
            (arguments.split(','))
                .filter_map(|a| a.split_once(':'))
                .map(|(name, _)| name.trim().to_string()),
        );
    }
    for line in stubs.lines() {
        let rest = ["def ", "class "].iter().find_map(|k| line.strip_prefix(k));
        let name = word(rest.unwrap_or(line));
        if rest.is_some() || line[name.len()..].starts_with(':') {
            names.insert(name.to_string());
        }
    }
    names.remove("");
    let keys = (SWEEP_KEYS.iter().chain(&PARAMETER_KEYS))
        .chain(&DERIVED_KEYS)
        .chain(&OUTPUT_KEYS)
        .copied()
        .collect();
    Known {
        names,
        titles,
        keys,
        keywords,
    }
}

/// The unknown names of the page `text`, each with its line, and how many
/// names it has. `sweeps`: a page about sweep files.
fn unknown(text: &str, known: &Known, sweeps: bool) -> (Vec<(usize, String)>, usize) {
    // Two sorts of line ends, and a name that goes on in the next line.
    let text = text.replace("\r\n", "\n");
    let line = |at: usize| text[..at].matches('\n').count() + 1;
    let (mut bad, mut read) = (Vec::new(), 0);
    for (at, _) in text.match_indices("volar.") {
        if text[..at].ends_with(|c: char| is_word(c) || "./-".contains(c)) {
            continue;
        }
        let after = &text[at + "volar.".len()..];
        let name = word(after);
        if name.is_empty() {
            continue;
        }
        read += 1;
        if !known.names.contains(name) {
            bad.push((line(at), format!("volar.{name}")));
        }
        let (Some(keywords), Some('(')) =
            (known.keywords.get(name), after[name.len()..].chars().next())
        else {
            continue;
        };
        for argument in in_brackets(&after[name.len()..]).split(',') {
            let Some((keyword, _)) =
                (argument.split_once('=')).filter(|(_, value)| !value.starts_with('='))
            else {
                continue;
            };
            read += 1;
            let keyword = keyword.trim();
            if !keywords.contains(keyword) {
                bad.push((line(at), format!("volar.{name} has no {keyword}=")));
            }
        }
    }
    for (at, _) in text.match_indices("**VOLAR: ") {
        let title = text[at + 2..].split("**").next().unwrap();
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        read += 1;
        if !known.titles.contains(&title) {
            bad.push((line(at), title));
        }
    }
    for (at, _) in text.match_indices('`').filter(|_| sweeps) {
        let name = word(&text[at + 1..]);
        let key = !name.is_empty()
            && name.chars().all(|c| c.is_ascii_lowercase() || c == '_')
            && text[at + 1 + name.len()..].starts_with(" = ");
        read += usize::from(key);
        if key && !known.keys.contains(name) {
            bad.push((line(at), format!("no key {name} in a sweep file")));
        }
    }
    bad.sort();
    (bad, read)
}

fn pages(folder: &Path, name: &str, out: &mut Vec<String>) {
    for e in std::fs::read_dir(folder).unwrap() {
        let e = e.unwrap();
        let file = e.file_name().into_string().unwrap();
        let path = format!("{name}/{file}");
        let other = ["node_modules", "target", "out", ".vscode-test"];
        if e.file_type().unwrap().is_dir() {
            if !other.contains(&file.as_str()) {
                pages(&e.path(), &path, out);
            }
        } else if file.ends_with(".md") {
            out.push(path);
        }
    }
}

#[test]
fn the_written_names_exist() {
    let root = workspace_root();
    let known = known();
    let mut names = vec!["README.md".to_string(), "CLAUDE.md".to_string()];
    for folder in ["docs", "crates", "python", "editors", "tools"] {
        pages(&root.join(folder), folder, &mut names);
    }
    let (mut read, mut bad) = (0, Vec::new());
    for name in &names {
        let text = std::fs::read_to_string(root.join(name)).unwrap();
        let (found, n) = unknown(&text, &known, SWEEP_PAGES.contains(&name.as_str()));
        bad.extend(
            found
                .iter()
                .map(|(line, what)| format!("{name}:{line}: {what}")),
        );
        read += n;
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    // It reads them, and the lists it holds them against are whole.
    assert!(read > 450, "{read}");
    let sizes = [&known.titles, &known.names].map(BTreeSet::len);
    assert!(sizes[0] >= 38 && sizes[1] > 90, "{sizes:?}");
    assert!(known.keywords["solve"].contains("static_margin"));
}

#[test]
fn a_planted_name_is_found() {
    let page = "`volar.nosuch` and `volar.levels`, volar.exe.\n\
                **VOLAR: Show\nTrefftz Plane** and **VOLAR: Show Nothing**\n\
                `volar.solve(\"a=b.avl\", cl=0.5,\n  controls=dict(x=1), nosuch=[a=1])`\n\
                `fast = true`, `slow = true` and `Cref = 1`\n\
                python/volar.nothing and volar.solve(x == 1)\n";
    let known = known();
    let want = [
        (1, "volar.nosuch"),
        (3, "VOLAR: Show Nothing"),
        (4, "volar.solve has no nosuch="),
        (6, "no key slow in a sweep file"),
    ]
    .map(|(line, what)| (line, what.to_string()));
    for text in [page.to_string(), page.replace('\n', "\r\n")] {
        assert_eq!(unknown(&text, &known, true).0, want);
        // Other pages have other formulas.
        assert_eq!(unknown(&text, &known, false).0, want[..3]);
    }
}
