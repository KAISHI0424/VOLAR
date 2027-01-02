//! T289: `docs/non-ascii.md` explains how VOLAR reads non-ASCII input. Every
//! warning or note text VOLAR gives for non-ASCII input is quoted on it
//! exactly (one example of each kind, made from a scenario file the page
//! names), every message template for them in the source has an example,
//! and every scenario folder the page names exists.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_io::Warning;
use volar_testdata::workspace_root;

fn page() -> String {
    volar_testdata::doc_text("docs/non-ascii.md")
}

fn quirks() -> PathBuf {
    workspace_root().join("tests/data/avl-quirks")
}

/// The warnings VOLAR gives for an `.avl` scenario file.
fn avl_warnings(folder: &str, name: &str) -> Vec<Warning> {
    let dir = quirks().join(folder);
    let bytes = std::fs::read(dir.join(name)).unwrap();
    volar_geom::input::load_avl_bytes(&bytes, &dir)
        .unwrap()
        .warnings
}

fn mass_warnings(name: &str) -> Vec<Warning> {
    volar_io::mass::read_mass_file(&quirks().join("utf8-mass").join(name))
        .unwrap()
        .warnings
}

/// The one warning of `warnings` that contains `part`.
fn one(warnings: &[Warning], part: &str) -> String {
    let found: Vec<&Warning> = warnings
        .iter()
        .filter(|w| w.message.contains(part))
        .collect();
    assert!(!found.is_empty(), "no '{part}' in {warnings:?}");
    found[0].message.clone()
}

/// The note `volar check` prints for a Latin-1 file.
fn latin1_note() -> String {
    let dir = quirks().join("latin1");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["check", "l01_short.avl"])
        .output()
        .unwrap();
    let text = volar_io::text::decode(&out.stdout).text;
    let line = text
        .lines()
        .find(|l| l.contains(": note: "))
        .unwrap_or_else(|| panic!("no note in {text}"));
    line.split_once(": note: ").unwrap().1.to_string()
}

/// (kind, the exact text VOLAR gives), one of each kind.
fn examples() -> Vec<(&'static str, String)> {
    let names = |file: &str| avl_warnings("utf8-names", file);
    let coords = {
        let name = format!("a{}\n1 0\n0 0\n", "\u{e9}".repeat(40));
        volar_io::coords::read_coordinates(&name).unwrap().warnings
    };
    vec![
        ("latin1 note", latin1_note()),
        (
            "name kept",
            one(&names("l01_latin1.avl"), "the surface name is longer than"),
        ),
        (
            "name split",
            one(&names("u09_control_split.avl"), "AVL cuts it inside"),
        ),
        (
            "name split 4-byte",
            one(&names("u03_title_4byte.avl"), "AVL cuts it inside"),
        ),
        (
            "avl line split",
            one(
                &avl_warnings("utf8-lines", "w06_split_at_byte_256_comment.avl"),
                "the line is longer than 256 bytes",
            ),
        ),
        (
            "mass unit split",
            one(
                &mass_warnings("v02_unit_split.mass"),
                "the unit name is longer",
            ),
        ),
        (
            "mass line split",
            one(
                &mass_warnings("v06_unit_split_256.mass"),
                "the line is longer than 256 bytes",
            ),
        ),
        (
            "mass number split",
            one(&mass_warnings("v11_number_split_256.mass"), "and part of"),
        ),
        ("coordinate name split", one(&coords, "the name line")),
    ]
}

#[test]
fn every_warning_text_is_quoted_exactly() {
    let page = page();
    let missing: Vec<String> = examples()
        .into_iter()
        .filter(|(_, text)| !page.contains(&format!("`{text}`")))
        .map(|(kind, text)| format!("{kind}: `{text}`"))
        .collect();
    assert!(
        missing.is_empty(),
        "not on the page:\n{}",
        missing.join("\n")
    );
}

/// Every source line that builds one of these messages: each must be one
/// of the kinds above, so a new message needs a new example (and a page
/// entry).
#[test]
fn every_message_template_has_an_example() {
    let mut sites = Vec::new();
    for file in [
        "crates/volar-io/src/avl/parse.rs",
        "crates/volar-io/src/lexer.rs",
        "crates/volar-io/src/coords.rs",
        "crates/volar-io/src/mass.rs",
        "crates/volar-cli/src/check.rs",
    ] {
        let src = std::fs::read_to_string(workspace_root().join(file)).unwrap();
        // Only the code before the unit tests.
        let code = src.split("#[cfg(test)]").next().unwrap();
        for line in code.lines() {
            let t = line.trim_start();
            if t.starts_with("//") {
                continue;
            }
            for marker in [
                "which are not text",
                "AVL keeps only",
                "and part of",
                "read as Latin-1:",
            ] {
                if t.contains(marker) {
                    sites.push(format!("{file}: {marker}"));
                }
            }
        }
    }
    sites.sort();
    assert_eq!(
        sites,
        [
            "crates/volar-cli/src/check.rs: read as Latin-1:",
            "crates/volar-io/src/avl/parse.rs: AVL keeps only",
            "crates/volar-io/src/avl/parse.rs: which are not text",
            "crates/volar-io/src/coords.rs: which are not text",
            "crates/volar-io/src/lexer.rs: which are not text",
            "crates/volar-io/src/mass.rs: and part of",
            "crates/volar-io/src/mass.rs: which are not text",
        ]
    );
    // The kinds above cover each site (the mass split message is shared by
    // the unit name and the line, and the .avl name messages by the title
    // and every name).
    assert_eq!(examples().len(), 9);
}

#[test]
fn every_scenario_folder_named_exists() {
    let page = page();
    let mut named = 0;
    for part in page.split('`').skip(1).step_by(2) {
        let Some(folder) = part.strip_prefix("tests/data/avl-quirks/") else {
            continue;
        };
        let folder = folder.trim_end_matches('/');
        let path: &Path = &quirks().join(folder);
        assert!(path.is_dir(), "{part}");
        assert!(
            std::fs::read_dir(path).unwrap().next().is_some(),
            "{part} is empty"
        );
        named += 1;
    }
    assert!(named >= 6, "{named} folders named");
    // The folders of the non-ASCII tasks are all on the page.
    for folder in [
        "latin1",
        "latin1-mass",
        "utf8-names",
        "utf8-lines",
        "utf8-mass",
    ] {
        assert!(
            page.contains(&format!("`tests/data/avl-quirks/{folder}/`")),
            "{folder}"
        );
    }
}

/// The retired warning is not quoted as a current one, and VOLAR gives it
/// nowhere: no file of the non-ASCII folders gets it.
#[test]
fn the_retired_warning_is_gone() {
    for folder in ["utf8-names", "utf8-lines", "latin1"] {
        let dir = quirks().join(folder);
        for e in std::fs::read_dir(&dir).unwrap() {
            let name = e.unwrap().file_name().into_string().unwrap();
            if !name.ends_with(".avl") {
                continue;
            }
            let bytes = std::fs::read(dir.join(&name)).unwrap();
            if let Ok(f) = volar_geom::input::load_avl_bytes(&bytes, &dir) {
                assert!(
                    f.warnings
                        .iter()
                        .all(|w| !w.message.starts_with("non-ASCII text")),
                    "{folder}/{name}"
                );
            }
        }
    }
    // T292: no source builds it any more.
    for krate in ["volar-io", "volar-geom", "volar-cli"] {
        let src = workspace_root().join("crates").join(krate).join("src");
        let mut stack = vec![src];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let path = e.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    assert!(
                        !text.contains("non-ASCII text:") && !text.contains("non_ascii_warning"),
                        "{}",
                        path.display()
                    );
                }
            }
        }
    }
    for e in std::fs::read_dir(quirks().join("utf8-mass")).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".mass") {
            assert!(
                mass_warnings(&name)
                    .iter()
                    .all(|w| !w.message.starts_with("non-ASCII text")),
                "{name}"
            );
        }
    }
}
