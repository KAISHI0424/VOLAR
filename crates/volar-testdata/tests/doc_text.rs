//! T2807: tests read the repository's pages with `doc_text`, which gives LF
//! line ends whatever git checked out (a test that looked for a text across
//! lines failed on Windows only).

use std::path::{Path, PathBuf};
use volar_testdata::{doc_text, workspace_root};

#[test]
fn a_page_has_lf_line_ends() {
    for page in ["docs/sweep.md", "README.md", "docs/theory/validation.md"] {
        let text = doc_text(page);
        assert!(text.lines().count() > 10 && !text.contains('\r'), "{page}");
        let raw = std::fs::read(workspace_root().join(page)).unwrap();
        let raw = String::from_utf8(raw).unwrap();
        assert!(raw.lines().eq(text.lines()), "{page}");
    }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The argument of every call of `name` in `text`, up to its closing
/// parenthesis.
fn arguments<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.match_indices(&format!("{name}("))
        .map(|(at, found)| {
            let rest = &text[at + found.len()..];
            let mut depth = 1;
            let end = rest.find(|c| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                depth == 0
            });
            &rest[..end.unwrap_or(rest.len())]
        })
        .collect()
}

#[test]
fn no_test_reads_a_page_by_itself() {
    let sample = "a(read_to_string(root().join(\"docs/sweep.md\")), 1); read_to_string(p)";
    let found = arguments(sample, "read_to_string");
    assert_eq!(found, ["root().join(\"docs/sweep.md\")", "p"]);

    let mut files = Vec::new();
    for e in std::fs::read_dir(workspace_root().join("crates")).unwrap() {
        rust_files(&e.unwrap().path().join("tests"), &mut files);
    }
    assert!(files.len() > 300, "{}", files.len());
    let mut calls = 0;
    for f in files {
        if f.ends_with("volar-testdata/tests/doc_text.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        for a in arguments(&text, "read_to_string") {
            let page = a.contains(".md\"") && !a.contains("dir.join");
            assert!(!page, "{}: read_to_string({a})", f.display());
        }
        calls += text.matches("doc_text(").count();
    }
    assert!(calls >= 80, "{calls}");
}

/// Where `text` names a task ("T809": a capital T and three or four digits,
/// with no letter, digit or underscore beside them), by line.
fn task_numbers(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (k, line) in text.lines().enumerate() {
        for word in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            let digits = word.strip_prefix('T').unwrap_or("");
            if (3..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
                found.push((k + 1, word.to_string()));
            }
        }
    }
    found
}

/// T2860: `python/volar-py/README.md` is the package's page on PyPI, whose
/// readers know neither the task list nor the repository's folders: it names
/// no task, and its links are whole addresses.
#[test]
fn the_pypi_page_reads_alone() {
    let sample = "a (T805) b\n`T12`, T12345, xT999, T_100, T999x\n[T1234; T809]";
    let found: Vec<(usize, String)> = [(1, "T805"), (3, "T1234"), (3, "T809")]
        .map(|(k, t)| (k, t.to_string()))
        .into();
    assert_eq!(task_numbers(sample), found);

    let page = doc_text("python/volar-py/README.md");
    assert_eq!(task_numbers(&page), []);
    let links: Vec<&str> = page
        .match_indices("](")
        .map(|(at, _)| &page[at + 2..])
        .map(|rest| &rest[..rest.find(')').unwrap()])
        .collect();
    assert!(!links.is_empty());
    for link in links {
        assert!(link.starts_with("https://"), "{link}");
    }
}

/// The functions and methods a stub's text declares, without the private
/// ones and the properties: "volar.load", "Model.prepare".
fn stub_functions(stub: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let (mut class, mut property) = ("volar", false);
    for line in stub.lines() {
        if let Some(name) = line.strip_prefix("class ") {
            class = name.split([':', '(']).next().unwrap();
        } else if line.trim() == "@property" {
            property = true;
        } else if let Some(def) = line.trim_start().strip_prefix("def ") {
            if !line.starts_with(' ') {
                class = "volar";
            }
            let name = def.split('(').next().unwrap();
            let whole = format!("{class}.{name}");
            let public = !property && !name.starts_with('_') && !class.starts_with('_');
            if public && !found.contains(&whole) {
                found.push(whole);
            }
            property = false;
        }
    }
    found
}

/// T2861: the package's changelog starts with the version its Cargo.toml
/// gives (which the release's tag must match), its versions go down, and it
/// names every function of the stubs.
#[test]
fn the_python_changelog_is_complete() {
    let sample = "class _P(X):\n    def a(self): ...\nclass M:\n    @property\n    def b(self): ...\n    \
                  def c(self): ...\n    def __d__(self): ...\n@overload\ndef e(\ndef e(\ndef _f(): ...";
    assert_eq!(stub_functions(sample), ["M.c", "volar.e"]);

    let root = workspace_root().join("python/volar-py");
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let version = cargo
        .lines()
        .find_map(|l| l.strip_prefix("version = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap();
    let page = doc_text("python/volar-py/CHANGELOG.md");
    let versions: Vec<&str> = page.lines().filter_map(|l| l.strip_prefix("## ")).collect();
    assert_eq!(versions[0], version);
    let numbers = |v: &str| -> Vec<u32> { v.split('.').map(|n| n.parse().unwrap()).collect() };
    for w in versions.windows(2) {
        assert!(numbers(w[0]) > numbers(w[1]), "{w:?}");
    }
    // What a version on PyPI says it has stays as it was: a package can't
    // change once it is out there. New lines go under the next version.
    let published = [("0.0.2", 64), ("0.0.1", 6)];
    assert_eq!(
        versions[1..],
        published.map(|(v, _)| v),
        "is {version} out?"
    );
    for (v, lines) in published {
        let section = page.split(&format!("## {v}\n")).nth(1).unwrap();
        let section = section.split("\n## ").next().unwrap();
        assert_eq!(section.lines().count(), lines, "volar {v} is on PyPI");
    }
    assert_eq!(task_numbers(&page), []);
    let functions = stub_functions(&doc_text("python/volar-py/volar.pyi"));
    assert!(functions.len() > 25, "{functions:?}");
    for f in functions {
        assert!(
            page.contains(&format!("`{f}`")),
            "{f} is not in CHANGELOG.md"
        );
    }
}
