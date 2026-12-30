//! T1855: the docs pages whose ```text or ```toml blocks (T1863: or
//! ```console blocks) no test or source
//! file reads (none names the page's path) are pinned here, so a new page
//! with examples can't go unchecked unnoticed, and the list shrinks as
//! pages get tests. Since T1862 every such page has a reader, so the list
//! is empty.

use std::path::{Path, PathBuf};

use volar_testdata::workspace_root;

/// Every file below `dir` whose name ends with one of `exts`.
fn files(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if p.is_dir() {
            if name != "node_modules" && name != "target" && name != "out" {
                files(&p, exts, out);
            }
        } else if exts.iter().any(|x| name.ends_with(x)) {
            out.push(p);
        }
    }
}

const UNREAD: [&str; 0] = [];

#[test]
fn pages_with_unread_examples_are_the_pinned_ones() {
    let root = workspace_root();
    let mut readers = Vec::new();
    files(&root.join("crates"), &[".rs"], &mut readers);
    files(&root.join("python"), &[".py", ".rs"], &mut readers);
    files(&root.join("editors/vscode/src"), &[".ts"], &mut readers);
    let mut text = String::new();
    for f in &readers {
        // This file names the pinned pages; it reads none of them.
        if f.ends_with("docs_blocks_read.rs") {
            continue;
        }
        text.push_str(&std::fs::read_to_string(f).unwrap_or_default());
    }
    let mut pages = Vec::new();
    files(&root.join("docs"), &[".md"], &mut pages);
    let mut unread: Vec<String> = pages
        .iter()
        .filter(|p| {
            let s = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
            s.contains("```text\n") || s.contains("```toml\n") || s.contains("```console\n")
        })
        .map(|p| {
            p.strip_prefix(&root)
                .unwrap()
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .filter(|rel| !text.contains(rel.as_str()))
        .collect();
    unread.sort();
    assert_eq!(unread, UNREAD);
    // T1863: the console pages are among those checked: seven pages show
    // console examples, each with a reader.
    let console = pages
        .iter()
        .filter(|p| std::fs::read_to_string(p).unwrap().contains("```console"))
        .count();
    assert_eq!(console, 7);
    // The pages read do exist: sweep.md is among them.
    assert!(text.contains("docs/sweep.md"));
}

/// T1866: every docs page with a ```rust block is compiled as a doc test:
/// some crate's src includes it with `#[doc = include_str!(...)]`, so its
/// Rust examples can't go stale. Four pages have such blocks today.
#[test]
fn every_page_with_rust_examples_is_a_doc_test() {
    let root = workspace_root();
    let mut srcs = Vec::new();
    files(&root.join("crates"), &[".rs"], &mut srcs);
    let includes: String = srcs
        .iter()
        .filter(|p| p.components().any(|c| c.as_os_str() == "src"))
        .map(|p| std::fs::read_to_string(p).unwrap_or_default())
        .filter(|t| t.contains("include_str!"))
        .collect();
    let mut pages = Vec::new();
    files(&root.join("docs"), &[".md"], &mut pages);
    let mut with_rust = Vec::new();
    for p in &pages {
        if !std::fs::read_to_string(p).unwrap().contains("```rust") {
            continue;
        }
        let rel = p
            .strip_prefix(&root)
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let include = format!("#[doc = include_str!(\"../../../{rel}\")]");
        assert!(
            includes.contains(&include),
            "{rel}: no `{include}` in any crate"
        );
        with_rust.push(rel);
    }
    with_rust.sort();
    assert_eq!(
        with_rust,
        [
            "docs/dynamics.md",
            "docs/loads.md",
            "docs/polars-method.md",
            "docs/sweeps.md"
        ]
    );
}
