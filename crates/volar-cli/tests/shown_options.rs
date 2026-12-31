//! T3158: every option of every subcommand is shown in use, or stands in
//! `tests/data/cli/unshown-options.txt`. Shown means: in a command line
//! `volar SUBCOMMAND ... --option` of a page of `docs/` (docs/cli.md lists
//! every option, so it does not count), of the README, or of the
//! subcommand's own `--help` examples. The list may only get shorter: a new
//! option needs an example, a shown one leaves the list.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use clap::CommandFactory;
use volar_cli::cli::Cli;
use volar_testdata::{doc_text, workspace_root};

type Options = BTreeMap<String, BTreeSet<String>>;

/// Adds the options of the command lines in `text`: a line that a backslash
/// ends goes on in the next one; a backtick, a pipe or a `#` ends a command.
fn shown_in(text: &str, short: &BTreeMap<(String, char), String>, shown: &mut Options) {
    for line in text.replace("\\\n", " ").lines() {
        for part in line.split("volar ").skip(1) {
            let end = part.find(['`', '|', '#', ';', '>']).unwrap_or(part.len());
            let mut words = part[..end].split_whitespace();
            let Some(command) = words.next() else {
                continue;
            };
            let of = shown.entry(command.to_string()).or_default();
            for w in words {
                let w = w
                    .trim_start_matches('[')
                    .trim_end_matches([',', '.', ']', ')']);
                if let Some(long) = w.strip_prefix("--") {
                    of.insert(long.split('=').next().unwrap().to_string());
                } else if let Some(c) = w.strip_prefix('-').and_then(|r| r.chars().next())
                    && let Some(long) = short.get(&(command.to_string(), c))
                {
                    of.insert(long.clone());
                }
            }
        }
    }
}

/// Every Markdown page under `docs/`, but docs/cli.md, as paths from the
/// repository's root.
fn pages(folder: &Path, name: &str, out: &mut Vec<String>) {
    for e in std::fs::read_dir(folder).unwrap() {
        let e = e.unwrap();
        let path = format!("{name}/{}", e.file_name().into_string().unwrap());
        if e.file_type().unwrap().is_dir() {
            pages(&e.path(), &path, out);
        } else if path.ends_with(".md") && path != "docs/cli.md" {
            out.push(path);
        }
    }
}

/// The options that no command line shows, by subcommand.
fn unshown() -> Options {
    let cli = Cli::command();
    let mut short = BTreeMap::new();
    let mut every = Options::new();
    let mut shown = Options::new();
    for c in cli.get_subcommands() {
        for a in c.get_arguments().filter(|a| !a.is_hide_set()) {
            let Some(long) = a.get_long() else {
                continue;
            };
            every
                .entry(c.get_name().to_string())
                .or_default()
                .insert(long.to_string());
            if let Some(s) = a.get_short() {
                short.insert((c.get_name().to_string(), s), long.to_string());
            }
        }
    }
    let mut names = vec!["README.md".to_string()];
    pages(&workspace_root().join("docs"), "docs", &mut names);
    assert!(names.len() > 40, "{names:?}");
    for page in &names {
        shown_in(&doc_text(page), &short, &mut shown);
    }
    for c in cli.get_subcommands() {
        if let Some(help) = c.get_after_help() {
            shown_in(&help.to_string(), &short, &mut shown);
        }
    }
    for (command, options) in &mut every {
        if let Some(s) = shown.get(command) {
            options.retain(|o| !s.contains(o));
        }
    }
    every
}

#[test]
fn every_option_is_shown_or_on_the_list() {
    let file = "tests/data/cli/unshown-options.txt";
    let mut listed = Options::new();
    for line in doc_text(file).lines().filter(|l| !l.starts_with('#')) {
        let (command, options) = line.split_once(':').expect(line);
        let options: BTreeSet<String> = options.split_whitespace().map(Into::into).collect();
        assert!(!options.is_empty(), "{line}");
        assert!(listed.insert(command.into(), options).is_none(), "{line}");
    }
    let mut unshown = unshown();
    unshown.retain(|_, o| !o.is_empty());
    let none = BTreeSet::new();
    let mut wrong = Vec::new();
    for command in unshown.keys().chain(listed.keys()).collect::<BTreeSet<_>>() {
        let now = unshown.get(command).unwrap_or(&none);
        let list = listed.get(command).unwrap_or(&none);
        for o in now.difference(list) {
            wrong.push(format!(
                "no example shows `volar {command} --{o}`: add one to docs/cli-recipes.md"
            ));
        }
        for o in list.difference(now) {
            wrong.push(format!(
                "`volar {command} --{o}` is shown, or gone: take it off {file}"
            ));
        }
    }
    let lines: Vec<String> = unshown
        .iter()
        .map(|(c, o)| format!("{c}: {}", o.iter().cloned().collect::<Vec<_>>().join(" ")))
        .collect();
    assert!(
        wrong.is_empty(),
        "{}\nthe list now:\n{}",
        wrong.join("\n"),
        lines.join("\n")
    );
    // Options that no subcommand shows at all.
    let mut nowhere: BTreeSet<&String> = unshown.values().flatten().collect();
    let cli = Cli::command();
    for c in cli.get_subcommands() {
        for long in c.get_arguments().filter_map(|a| a.get_long()) {
            if !unshown.get(c.get_name()).is_some_and(|o| o.contains(long)) {
                nowhere.remove(&long.to_string());
            }
        }
    }
    assert_eq!(nowhere.into_iter().collect::<Vec<_>>(), ["progress"]);
}

#[test]
fn command_lines_are_read_as_a_shell_would() {
    let short = BTreeMap::from([(("solve".to_string(), 'o'), "output".to_string())]);
    let mut shown = Options::new();
    let text = "$ volar solve a.avl --alpha=-2 \\\n  -o x --json | jq --raw\n\
        say `volar trim --cl` and --case; `--mach` alone counts nowhere\n\
        volar solve b.avl > c --beta # --cg\n";
    shown_in(text, &short, &mut shown);
    let of = |c: &str| shown[c].iter().map(String::as_str).collect::<Vec<_>>();
    assert_eq!(of("solve"), ["alpha", "json", "output"]);
    assert_eq!(of("trim"), ["cl"]);
    assert_eq!(shown.len(), 2);
}
