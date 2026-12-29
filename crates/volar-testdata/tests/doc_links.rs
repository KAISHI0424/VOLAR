//! T1867: every relative link (`[text](path)`, outside code) of the docs
//! pages, the READMEs (workspace, VS Code extension, Python module) and
//! the tools' pages points at a file or folder of the repository. Links
//! with a scheme (`https:`, `mailto:`) are skipped. T1868: an anchor
//! (`page.md#heading` or `#heading`) must name a heading of the target
//! Markdown page, by GitHub's slug rules.

use std::path::{Path, PathBuf};

use volar_testdata::workspace_root;

fn md_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if p.is_dir() {
            if name != "node_modules" && name != "target" && name != "out" {
                md_files(&p, out);
            }
        } else if name.ends_with(".md") {
            out.push(p);
        }
    }
}

/// The page without fenced blocks and inline code, line by line.
fn prose(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut fenced = false;
    for (i, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        // Drop `code` spans.
        let mut kept = String::new();
        for (k, part) in line.split('`').enumerate() {
            if k % 2 == 0 {
                kept.push_str(part);
            }
        }
        out.push((i + 1, kept));
    }
    out
}

/// The link targets of one line.
fn targets(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(k) = rest.find("](") {
        let after = &rest[k + 2..];
        let Some(end) = after.find(')') else { break };
        out.push(after[..end].to_string());
        rest = &after[end..];
    }
    out
}

#[test]
fn every_relative_link_resolves() {
    let root = workspace_root();
    let mut pages = Vec::new();
    md_files(&root.join("docs"), &mut pages);
    md_files(&root.join("tools"), &mut pages);
    pages.push(root.join("README.md"));
    pages.push(root.join("editors/vscode/README.md"));
    pages.push(root.join("python/volar-py/README.md"));
    let (mut checked, mut broken) = (0, Vec::new());
    for page in &pages {
        let text = std::fs::read_to_string(page).unwrap();
        for (line_no, line) in prose(&text) {
            for t in targets(&line) {
                let t = t.split_whitespace().next().unwrap_or("").to_string();
                let scheme = t.split_once(':').is_some_and(|(s, _)| {
                    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '+')
                });
                if t.is_empty() || t.starts_with('#') || scheme {
                    continue;
                }
                let path = t.split('#').next().unwrap();
                checked += 1;
                if !page.parent().unwrap().join(path).exists() {
                    broken.push(format!(
                        "{}:{line_no}: {t}",
                        page.strip_prefix(&root).unwrap().display()
                    ));
                }
            }
        }
    }
    assert!(broken.is_empty(), "broken links:\n{}", broken.join("\n"));
    assert!(checked >= 100, "{checked}");
    eprintln!("{checked} relative links");
}

/// T3549: PyPI and the Marketplace show the two READMEs without the repository
/// beside them, so these link its pages by their full address, and name none
/// without a link. Every such address on any page leads to a file, and to a
/// heading where it names one.
#[test]
fn full_addresses_of_this_repositorys_pages_resolve() {
    const HERE: &str = "https://github.com/KAISHI0424/VOLAR/blob/main/";
    let root = workspace_root();
    let published = ["editors/vscode/README.md", "python/volar-py/README.md"];
    let mut pages: Vec<PathBuf> = published.iter().map(|p| root.join(p)).collect();
    pages.push(root.join("README.md"));
    md_files(&root.join("docs"), &mut pages);
    let mut wrong = Vec::new();
    for (k, page) in pages.iter().enumerate() {
        let text = std::fs::read_to_string(page).unwrap();
        let mut found = 0;
        for (n, line) in prose(&text) {
            let links = targets(&line);
            for link in &links {
                if k < published.len() && !link.starts_with('#') && !link.starts_with("https://") {
                    wrong.push(format!("{}:{n}: {link} is relative", page.display()));
                }
                let Some(to) = link.strip_prefix(HERE) else {
                    continue;
                };
                found += 1;
                let (path, heading) = to.split_once('#').unwrap_or((to, ""));
                let target = std::fs::read_to_string(root.join(path)).unwrap_or_default();
                let there = heading.is_empty() || anchors(&target).iter().any(|a| a == heading);
                if target.is_empty() || !there {
                    wrong.push(format!("{}:{n}: {link} leads nowhere", page.display()));
                }
            }
        }
        if k < published.len() {
            assert!(found >= 5, "{}: {found}", page.display());
            // A page named in words, in code or not, is a link's words.
            for (at, _) in text.match_indices("docs/") {
                let name: String = text[at..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || "/-_.".contains(*c))
                    .collect();
                let before = text[..at].chars().next_back();
                if name.ends_with(".md") && !matches!(before, Some('[' | '/')) {
                    wrong.push(format!("{}: {name} without a link", page.display()));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// GitHub's anchor for a heading: lower case, characters other than
/// letters, digits, `-`, `_` and spaces dropped, spaces turned into `-`.
fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The anchors of a page's headings (outside fenced blocks); a repeated
/// heading gets `-1`, `-2`, ... as on GitHub.
fn anchors(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let hashes = line.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            let base = slug(&line[hashes + 1..]);
            let seen = out
                .iter()
                .filter(|a| {
                    **a == base
                        || a.strip_prefix(&format!("{base}-"))
                            .is_some_and(|n| n.parse::<u32>().is_ok())
                })
                .count();
            out.push(if seen == 0 {
                base
            } else {
                format!("{base}-{seen}")
            });
        }
    }
    out
}

#[test]
fn slugs_follow_github() {
    assert_eq!(slug("Sampling examples"), "sampling-examples");
    assert_eq!(
        slug("`volar sweep` and CSV: the header"),
        "volar-sweep-and-csv-the-header"
    );
    assert_eq!(slug("Phase 12: Follow-ups"), "phase-12-follow-ups");
    assert_eq!(
        anchors("# A\n## A\n```\n# A\n```\n### A\n"),
        ["a", "a-1", "a-2"]
    );
}

#[test]
fn every_anchor_names_a_heading() {
    let root = workspace_root();
    let mut pages = Vec::new();
    md_files(&root.join("docs"), &mut pages);
    md_files(&root.join("tools"), &mut pages);
    pages.push(root.join("README.md"));
    pages.push(root.join("editors/vscode/README.md"));
    pages.push(root.join("python/volar-py/README.md"));
    let (mut checked, mut broken) = (0, Vec::new());
    for page in &pages {
        let text = std::fs::read_to_string(page).unwrap().replace("\r\n", "\n");
        for (line_no, line) in prose(&text) {
            for t in targets(&line) {
                let t = t.split_whitespace().next().unwrap_or("").to_string();
                let Some((path, anchor)) = t.split_once('#') else {
                    continue;
                };
                if path.contains(':') {
                    continue;
                }
                let target = if path.is_empty() {
                    page.clone()
                } else {
                    page.parent().unwrap().join(path)
                };
                if !path.is_empty() && !path.ends_with(".md") {
                    continue;
                }
                let Ok(target_text) = std::fs::read_to_string(&target) else {
                    continue; // every_relative_link_resolves reports it
                };
                checked += 1;
                if !anchors(&target_text.replace("\r\n", "\n"))
                    .iter()
                    .any(|a| a == anchor)
                {
                    broken.push(format!(
                        "{}:{line_no}: {t}",
                        page.strip_prefix(&root).unwrap().display()
                    ));
                }
            }
        }
    }
    assert!(
        broken.is_empty(),
        "anchors with no heading:\n{}",
        broken.join("\n")
    );
    assert!(checked >= 20, "{checked}");
    eprintln!("{checked} anchors");
}

/// T1869: every `docs/...` page, plot or picture that a source file or a
/// test names (in code or comments) exists, so a renamed page can't leave
/// stale pointers (one did: second_load.rs named docs/avl-quirks.md for
/// what docs/avl-session-state.md holds). T3550: so does the heading that a
/// `#` after it names, for the messages with a page's address.
#[test]
fn every_docs_path_named_in_the_code_exists() {
    let root = workspace_root();
    let mut files = Vec::new();
    fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries {
            let p = e.unwrap().path();
            if p.is_dir() {
                if !p.ends_with("target") {
                    rs_files(&p, out);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    rs_files(&root.join("crates"), &mut files);
    let (mut named, mut missing) = (0, Vec::new());
    let mut headings = 0;
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        let mut rest = text.as_str();
        while let Some(k) = rest.find("docs/") {
            let before = rest[..k].chars().next_back();
            let tail = &rest[k..];
            rest = &rest[k + 5..];
            // A path of its own, not the end of a longer one (../docs/x is
            // checked as written relative to the workspace).
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                continue;
            }
            let end = tail
                .find(|c: char| !(c.is_alphanumeric() || "/._-".contains(c)))
                .unwrap_or(tail.len());
            let path = tail[..end].trim_end_matches('.');
            if !(path.ends_with(".md") || path.ends_with(".svg") || path.ends_with(".png")) {
                continue;
            }
            named += 1;
            let heading = tail[end..].strip_prefix('#').map(|t| {
                let word = |c: char| !(c.is_alphanumeric() || "_-".contains(c));
                &t[..t.find(word).unwrap_or(t.len())]
            });
            let heading = heading.filter(|h| !h.is_empty() && path.ends_with(".md"));
            headings += usize::from(heading.is_some());
            let page = std::fs::read_to_string(root.join(path)).unwrap_or_default();
            if let Some(h) = heading.filter(|h| !anchors(&page).iter().any(|a| a == h)) {
                missing.push(format!("{}: {path}#{h}", f.display()));
            }
            if !root.join(path).exists() {
                missing.push(format!(
                    "{}: {path}",
                    f.strip_prefix(&root).unwrap().display()
                ));
            }
        }
    }
    // This test's own doc comment names the old page on purpose.
    missing.retain(|m| !(m.contains("doc_links.rs") && m.ends_with("docs/avl-quirks.md")));
    assert!(
        missing.is_empty(),
        "missing docs paths:\n{}",
        missing.join("\n")
    );
    assert!(named >= 200 && headings >= 1, "{named} {headings}");
    eprintln!("{named} docs paths, {headings} with a heading");
}

/// Whether `path` names something under `base`: the file or folder
/// itself, or a stem of entries of its folder (`plane-mset` for
/// plane-mset.keys and plane-mset.log, `af` for af0.avl ...).
fn names_something(base: &Path, path: &str) -> bool {
    let p = base.join(path);
    if p.exists() {
        return true;
    }
    let (Some(dir), Some(stem)) = (p.parent(), p.file_name()) else {
        return false;
    };
    let stem = stem.to_string_lossy();
    std::fs::read_dir(dir).is_ok_and(|mut entries| {
        entries.any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(stem.as_ref())
        })
    })
}

/// T1870: every `tests/data/...` and `tools/...` path named in crates/
/// (code and comments) and in the docs pages names something: relative to
/// the workspace or, in a crate, to that crate (volar-xtask has its own
/// tests/data), as a file, a folder or a file-name stem. probe_inventory.rs
/// is left out: it writes made-up probe trees to a temporary folder.
#[test]
fn every_data_and_tools_path_named_exists() {
    let root = workspace_root();
    let mut files = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries {
            let p = e.unwrap().path();
            if p.is_dir() {
                if !p.ends_with("target") {
                    walk(&p, out);
                }
            } else if p.extension().is_some_and(|x| x == "rs" || x == "md") {
                out.push(p);
            }
        }
    }
    walk(&root.join("crates"), &mut files);
    walk(&root.join("docs"), &mut files);
    files.retain(|f| !f.ends_with("probe_inventory.rs"));
    let (mut named, mut missing) = (0, Vec::new());
    for f in &files {
        let rel = f.strip_prefix(&root).unwrap();
        // The crate folder (crates/NAME) for files under crates/.
        let krate: Option<PathBuf> = (rel.starts_with("crates"))
            .then(|| root.join(rel.components().take(2).collect::<PathBuf>()));
        let text = std::fs::read_to_string(f).unwrap_or_default();
        for prefix in ["tests/data/", "tools/"] {
            let mut rest = text.as_str();
            while let Some(k) = rest.find(prefix) {
                let before = rest[..k].chars().next_back();
                let tail = &rest[k..];
                rest = &rest[k + prefix.len()..];
                if before.is_some_and(|c| c.is_alphanumeric() || "_-/.".contains(c)) {
                    continue;
                }
                let end = tail
                    .find(|c: char| !(c.is_alphanumeric() || "/._-".contains(c)))
                    .unwrap_or(tail.len());
                let path = tail[..end].trim_end_matches(['.', '/', '_', '-']);
                if path.len() <= prefix.len() || tail[end..].starts_with(['*', '<', '{']) {
                    continue;
                }
                named += 1;
                let found = names_something(&root, path)
                    || krate.as_deref().is_some_and(|c| names_something(c, path));
                if !found {
                    missing.push(format!("{}: {path}", rel.display()));
                }
            }
        }
    }
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "paths naming nothing:\n{}",
        missing.join("\n")
    );
    assert!(named >= 800, "{named}");
    eprintln!("{named} tests/data and tools paths");
}

/// Every file under `dir` that is not built, fetched or git's own.
fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type().unwrap().is_dir() {
            let skipped = [
                "target",
                "node_modules",
                "out",
                ".git",
                ".venv",
                "reference",
            ];
            if !skipped.contains(&name.as_str()) {
                source_files(&e.path(), out);
            }
        } else if e.file_type().unwrap().is_file() {
            out.push(e.path());
        }
    }
}

/// T2691: the repository's address is `KAISHI0424/VOLAR` everywhere; its
/// name before the rename only redirects. (`TASKS.md` tells the history.)
#[test]
fn the_repositorys_address_is_the_new_one() {
    let root = workspace_root();
    let mut files = Vec::new();
    source_files(&root, &mut files);
    let old = concat!("kaishi0424/", "ravl");
    let (mut found, mut new) = (Vec::new(), 0);
    for f in files {
        if f == root.join("TASKS.md") {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).to_lowercase();
        new += usize::from(text.contains("kaishi0424/volar"));
        for (i, line) in text.lines().enumerate() {
            if line.contains(old) {
                found.push(format!("{}:{}", f.display(), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
    // The scan saw the pages, manifests and schemas that name it.
    assert!(new > 25, "{new}");
}
