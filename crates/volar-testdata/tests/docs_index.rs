//! T3548: docs/README.md lists every page of `docs` once, and the README
//! leads to it. (`doc_links.rs` checks that its links lead to files.)

use volar_testdata::{doc_text, workspace_root};

/// The targets of the first link of each table row.
fn listed(page: &str) -> Vec<String> {
    page.lines()
        .filter_map(|l| l.strip_prefix("| [")?.split_once("]("))
        .map(|(_, rest)| rest.split(')').next().unwrap().to_string())
        .collect()
}

#[test]
fn the_index_lists_every_page_once() {
    let mut pages: Vec<String> = std::fs::read_dir(workspace_root().join("docs"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.ends_with(".md") && f != "README.md")
        .collect();
    // The theory pages have a list of their own (`theory_docs.rs`).
    pages.push("theory/README.md".to_string());
    pages.sort();
    let index = doc_text("docs/README.md");
    let mut found = listed(&index);
    found.sort();
    assert_eq!(found, pages);
    // Each row says something, and no two rows the same.
    let rows = index.lines().filter(|l| l.starts_with("| ["));
    let mut words: Vec<&str> = rows.map(|l| l.split(" | ").nth(1).unwrap()).collect();
    assert!(words.iter().all(|w| w.len() > 20), "{words:?}");
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), pages.len());
    assert!(doc_text("README.md").contains("](docs/README.md)"));
}

#[test]
fn a_row_without_a_link_is_no_page() {
    let page = "| Page | What |\n|---|---|\n| [A b](a.md) | x [c](c.md) |\n| d | [e](e.md) |\n";
    assert_eq!(listed(page), ["a.md"]);
}
