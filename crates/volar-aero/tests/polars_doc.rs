//! T1070: docs/polars-method.md, with docs/polars.md, names every public item of `volar_io::polar`
//! and `volar_aero::polar` (methods included) and every test file of the
//! polar work, and only test files that exist. (Its code block runs as a
//! doc test through `volar_aero::PolarsDoc`.)

use volar_testdata::workspace_root;

fn read(path: &str) -> String {
    std::fs::read_to_string(workspace_root().join(path))
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .replace("\r\n", "\n")
}

/// The public items of a source file: `pub fn|struct|enum|const|type` at
/// the top level, and `pub fn` methods as `Type::method`.
fn public_items(src: &str) -> Vec<String> {
    let name = |rest: &str| -> String {
        rest.chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    };
    let mut items = Vec::new();
    let mut owner: Option<String> = None;
    for l in src.lines() {
        if let Some(rest) = l.strip_prefix("impl ") {
            let rest = rest.split(" for ").last().unwrap_or(rest);
            owner = (!l.contains(" for ")).then(|| name(rest));
        }
        for k in ["fn", "struct", "enum", "const", "type"] {
            if let Some(rest) = l.strip_prefix(&format!("pub {k} ")) {
                items.push(name(rest));
            }
        }
        if let (Some(rest), Some(o)) = (l.strip_prefix("    pub fn "), &owner) {
            items.push(format!("{o}::{}", name(rest)));
        }
    }
    items
}

/// The page on the method and the library, and the one for users.
fn pages() -> String {
    ["docs/polars-method.md", "docs/polars.md"]
        .map(read)
        .concat()
}

#[test]
fn the_page_names_every_public_item() {
    let page = pages();
    let quoted: Vec<&str> = page.split('`').skip(1).step_by(2).collect();
    for (src, module, least) in [
        ("crates/volar-io/src/polar.rs", "volar_io::polar", 20),
        ("crates/volar-aero/src/polar.rs", "volar_aero::polar", 30),
    ] {
        let items = public_items(&read(src));
        assert!(items.len() >= least, "{module}: {items:?}");
        for item in &items {
            let full = format!("{module}::{item}");
            assert!(
                quoted.iter().any(|q| *q == item || *q == full),
                "docs/polars-method.md does not name `{item}` of {module}"
            );
        }
    }
}

#[test]
fn the_page_names_the_polar_tests_and_only_real_ones() {
    let page = pages();
    let quoted: Vec<&str> = page.split('`').skip(1).step_by(2).collect();
    let dirs = ["crates/volar-io/tests", "crates/volar-aero/tests"];
    for q in quoted.iter().filter(|q| q.ends_with(".rs")) {
        assert!(
            dirs.iter()
                .any(|d| workspace_root().join(d).join(q).is_file()),
            "docs/polars-method.md names {q}, which is not a test file"
        );
    }
    // Every test file of the polar work is named.
    for d in dirs {
        for e in std::fs::read_dir(workspace_root().join(d)).unwrap() {
            let f = e.unwrap().file_name().into_string().unwrap();
            let polar = f.contains("polar") || f == "section_moment.rs" || f == "strip_reynolds.rs";
            if polar && f.ends_with(".rs") && f != "polars_doc.rs" {
                assert!(
                    quoted.contains(&f.as_str()),
                    "docs/polars-method.md does not name {d}/{f}"
                );
            }
        }
    }
}
