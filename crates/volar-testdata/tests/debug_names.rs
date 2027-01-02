//! T3909: a message that a person reads says things in words, not in the
//! debug form of a Rust value (`RunCrash { line: 4 }`). Debug forms (`{x:?}`)
//! are fine for a quoted text and for a number with all its digits; each one
//! in the sources stands below with what it prints. A new one is added here
//! only if it prints one of those.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use volar_testdata::workspace_root;

const TEXT: &str = "a text in quotes";
const DIGITS: &str = "a number with all its digits";
const LETTER: &str = "the category's letter (an enum of A, B and C)";

/// What stands between `{` and `:?}`, with how often.
type Forms = &'static [(&'static str, usize)];

/// File, what stands between `{` and `:?}` (with how often), and what it is.
const FINE: &[(&str, Forms, &str)] = &[
    (
        "volar-aero/src/exec.rs",
        &[
            ("b", 1),
            ("body_nodes", 1),
            ("counts", 1),
            ("s", 1),
            ("strips", 1),
        ],
        "no message: fed to a hash",
    ),
    ("volar-aero/src/loads.rs", &[("", 9)], DIGITS),
    (
        "volar-aero/src/oml.rs",
        &[
            ("cl", 1),
            ("cu", 1),
            ("xl", 1),
            ("xu", 1),
            ("yl", 1),
            ("yu", 1),
            ("zl", 1),
            ("zu", 1),
        ],
        DIGITS,
    ),
    ("volar-aero/src/oper.rs", &[("", 1)], TEXT),
    (
        "volar-aero/src/sweep.rs",
        &[("p", 1), ("x", 4)],
        "x: a number with all its digits; p: a text in quotes",
    ),
    (
        "volar-cli/src/cli.rs",
        &[
            ("count", 1),
            ("deg", 1),
            ("gain", 2),
            ("item", 2),
            ("name", 3),
            ("s", 2),
            ("t", 1),
            ("value", 1),
            ("x", 1),
        ],
        TEXT,
    ),
    ("volar-cli/src/locus.rs", &[("", 1)], TEXT),
    ("volar-cli/src/locus_rows.rs", &[("", 1)], LETTER),
    ("volar-cli/src/modes.rs", &[("", 1)], LETTER),
    ("volar-cli/src/names.rs", &[("wanted", 1)], TEXT),
    ("volar-cli/src/replay.rs", &[("", 3), ("command", 1)], TEXT),
    ("volar-cli/src/response.rs", &[("", 2)], TEXT),
    ("volar-cli/src/stl.rs", &[("unknown", 1)], TEXT),
    ("volar-cli/src/trim_edit.rs", &[("wanted", 2)], TEXT),
    (
        "volar-dyn/src/animation.rs",
        &[
            ("", 1),
            ("FRAMES_CSV_HEADER", 1),
            ("h", 1),
            ("text", 1),
            ("v", 1),
        ],
        "the time and v: numbers with all their digits; the others: texts in quotes",
    ),
    (
        "volar-dyn/src/listing.rs",
        &[("", 2), ("name", 1), ("t", 5)],
        TEXT,
    ),
    ("volar-dyn/src/modemenu.rs", &[("", 1)], TEXT),
    (
        "volar-dyn/src/response.rs",
        &[("", 1), ("h", 1), ("text", 1)],
        TEXT,
    ),
    (
        "volar-io/src/avl/write.rs",
        &[("", 1), ("name", 2), ("path", 1), ("x", 1)],
        "name and path: texts in quotes; the others: numbers with all their digits",
    ),
    ("volar-io/src/polar_side.rs", &[("text", 1)], TEXT),
    ("volar-io/src/stl.rs", &[("name", 1)], TEXT),
    ("volar-io/src/sweep.rs", &[("x", 1)], DIGITS),
    (
        "volar-lsp/src/document.rs",
        &[("range", 1)],
        "an editor's faulty edit, for the log",
    ),
    (
        "volar-lsp/src/run.rs",
        &[("cd", 1), ("x", 1)],
        "x: the JSON value of a faulty request; cd: a text in quotes",
    ),
    (
        "volar-py/src/lib.rs",
        &[
            ("axes", 1),
            ("axis", 1),
            ("c", 1),
            ("control", 1),
            ("key", 1),
            ("name", 3),
            ("other", 1),
            ("state", 1),
            ("x", 1),
        ],
        "x: a number with all its digits; the others: texts in quotes",
    ),
];

/// What stands between `{` and `:?}` (or `:#?}`) in the code of `text`, with
/// how often: no comments, and nothing from the unit tests on.
fn debug_forms(text: &str) -> BTreeMap<String, usize> {
    let text = text.replace("\r\n", "\n");
    let code = text.split("#[cfg(test)]\nmod ").next().unwrap();
    let mut found = BTreeMap::new();
    for line in code.lines() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for (at, _) in line.match_indices("?}") {
            let Some(open) = line[..at].rfind('{') else {
                continue;
            };
            let Some((name, _)) = line[open + 1..at].split_once(':') else {
                continue;
            };
            // A `{` of the text itself, as in a JSON example.
            if name.contains(|c: char| !(c.is_alphanumeric() || "_.".contains(c))) {
                continue;
            }
            *found.entry(name.to_string()).or_default() += 1;
        }
    }
    found
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_message_prints_a_rust_value() {
    let root = workspace_root();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root.join("crates"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.push(root.join("python/volar-py"));
    let mut got = BTreeMap::new();
    let mut read = 0;
    for dir in dirs {
        let name = dir.file_name().unwrap().to_str().unwrap().to_string();
        // The tests' own helper crate prints for the developer.
        if name == "volar-testdata" || !dir.join("src").is_dir() {
            continue;
        }
        let mut files = Vec::new();
        sources(&dir.join("src"), &mut files);
        for file in files {
            read += 1;
            let forms = debug_forms(&std::fs::read_to_string(&file).unwrap());
            if !forms.is_empty() {
                let within = file.strip_prefix(&dir).unwrap();
                let parts: Vec<&str> = within.iter().map(|p| p.to_str().unwrap()).collect();
                got.insert(format!("{name}/{}", parts.join("/")), forms);
            }
        }
    }
    assert!(read > 150, "{read} files read");
    let want: BTreeMap<String, BTreeMap<String, usize>> = FINE
        .iter()
        .map(|(file, forms, what)| {
            assert!(!what.is_empty(), "{file}");
            let forms = forms.iter().map(|&(n, k)| (n.to_string(), k)).collect();
            (file.to_string(), forms)
        })
        .collect();
    for (file, forms) in &got {
        assert_eq!(
            Some(forms),
            want.get(file),
            "{file}: a message says things in words (Display), not in a Rust value's debug form"
        );
    }
    assert_eq!(got.len(), want.len(), "a file on the list has none left");
}

#[test]
fn debug_forms_are_found() {
    let code = "// {a:?}\nf(\"{b:?} {} {:#?} {c} {\\\"d\\\": e?}\", x);\ng!(\"{b:?}{{}}\")\n\
                #[cfg(test)]\nmod tests { \"{d:?}\" }\n";
    let want = [("".to_string(), 1), ("b".to_string(), 2)].into();
    assert_eq!(debug_forms(code), want);
    assert_eq!(debug_forms(&code.replace('\n', "\r\n")), want);
}
