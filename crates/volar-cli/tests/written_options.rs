//! T3886: every `volar` command line written in backticks or in a block of
//! commands, in a page of the documentation, a README or a comment or message
//! of the sources, names a subcommand that exists, with options that this
//! subcommand has. (docs/cli-recipes.md's commands and the `--help` examples
//! also run, in cli_recipes.rs; the others are only read by people.)

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use clap::CommandFactory;
use volar_cli::cli::Cli;
use volar_testdata::workspace_root;

/// Each subcommand's options, as `--long` and `-s`.
type Options = BTreeMap<String, BTreeSet<String>>;

/// Command lines that are wrong on purpose, to show the message: file, command.
const ON_PURPOSE: [(&str, &str); 2] = [
    ("docs/cli-exit-codes.md", "volar frobnicate"),
    (
        "docs/cli-exit-codes.md",
        "volar check --frobnicate vanilla.avl",
    ),
];

fn options() -> Options {
    let mut cli = Cli::command();
    cli.build();
    cli.get_subcommands()
        .map(|c| {
            let mut of = BTreeSet::from(["-h".to_string(), "--help".to_string()]);
            for a in c.get_arguments() {
                of.extend(a.get_long().map(|l| format!("--{l}")));
                of.extend(a.get_short().map(|s| format!("-{s}")));
            }
            (c.get_name().to_string(), of)
        })
        .collect()
}

/// The command lines of `text` with the line each starts on: what stands
/// between backticks, over line ends too, and the lines of a block of
/// commands, each from `volar ` on. `code`: a source file, whose comments'
/// marks are no part of the text.
fn commands(text: &str, code: bool) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text
        .lines()
        .map(|l| {
            let t = l.trim_start();
            let marks = ["///", "//!", "//", "#", "*"];
            match marks.iter().find_map(|m| t.strip_prefix(m)) {
                Some(rest) if code => rest.trim_start(),
                _ => t,
            }
        })
        .collect();
    let mut found = Vec::new();
    // Paragraphs: a backtick left open ends with its paragraph.
    let mut at = 0;
    while at < lines.len() {
        if lines[at].starts_with("```") {
            let mut k = at + 1;
            while k < lines.len() && !lines[k].starts_with("```") {
                let start = k;
                let mut line = lines[k].to_string();
                while line.ends_with('\\') && k + 1 < lines.len() {
                    k += 1;
                    line.pop();
                    line += lines[k];
                }
                let line = line.strip_prefix("$ ").unwrap_or(&line);
                if line.starts_with("volar ") {
                    found.push((start + 1, line.to_string()));
                }
                k += 1;
            }
            at = k + 1;
            continue;
        }
        let end = (at..lines.len())
            .find(|&k| lines[k].is_empty() || lines[k].starts_with("```"))
            .unwrap_or(lines.len());
        let mut spans = (0, String::new());
        let mut open = false;
        for (k, line) in lines[at..end].iter().enumerate() {
            for (n, part) in line.split('`').enumerate() {
                if n > 0 {
                    if open && spans.1.starts_with("volar ") {
                        found.push(spans.clone());
                    }
                    open = !open;
                    spans = (at + k + 1, String::new());
                }
                spans.1 += part;
            }
            spans.1.push(' ');
        }
        at = end.max(at + 1);
    }
    found
}

/// What is wrong with the command line `line`, if anything.
fn wrong(line: &str, options: &Options) -> Vec<String> {
    let mut words = line.split_whitespace().skip(1).peekable();
    let Some(command) = words.peek().copied() else {
        return Vec::new();
    };
    if command.starts_with('-') || !command.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        // `volar --version`, `volar COMMAND`, `volar ...`.
        return Vec::new();
    }
    let Some(of) = options.get(command) else {
        return vec![format!("no subcommand {command}")];
    };
    words
        .skip(1)
        .take_while(|w| !["|", "#", ">", ";", "&&"].contains(w))
        .filter_map(|w| {
            let w = w.trim_start_matches(['[', '(', '"', '\'']);
            let end = w.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'));
            let name = &w[..end.unwrap_or(w.len())];
            let option = name.len() > 1
                && name.starts_with('-')
                && name[1..].starts_with(|c: char| c == '-' || c.is_ascii_alphabetic());
            (option && name != "--" && !of.contains(name))
                .then(|| format!("{command} has no {name}"))
        })
        .collect()
}

fn files(folder: &Path, name: &str, out: &mut Vec<String>) {
    for e in std::fs::read_dir(folder).unwrap() {
        let e = e.unwrap();
        let file = e.file_name().into_string().unwrap();
        let path = format!("{name}/{file}");
        if e.file_type().unwrap().is_dir() {
            let other = ["node_modules", "target", "out", ".vscode-test"];
            if !other.contains(&file.as_str()) {
                files(&e.path(), &path, out);
            }
        } else if [".md", ".rs", ".py", ".pyi", ".ts", ".js", ".mjs", ".sh"]
            .iter()
            .any(|x| file.ends_with(x))
        {
            out.push(path);
        }
    }
}

#[test]
fn the_written_commands_exist() {
    let root = workspace_root();
    let options = options();
    let mut names = vec!["README.md".to_string(), "CLAUDE.md".to_string()];
    for folder in ["docs", "crates", "python", "editors", "tools"] {
        files(&root.join(folder), folder, &mut names);
    }
    let (mut read, mut bad) = (0, Vec::new());
    let mut meant = BTreeSet::new();
    for name in &names {
        // This file's own examples of wrong ones.
        if name.ends_with("tests/written_options.rs") {
            continue;
        }
        let text = std::fs::read_to_string(root.join(name)).unwrap();
        for (line, command) in commands(&text, !name.ends_with(".md")) {
            read += 1;
            for what in wrong(&command, &options) {
                let it = (name.as_str(), command.trim());
                match ON_PURPOSE.iter().find(|&&p| p == it) {
                    Some(p) => _ = meant.insert(p),
                    None => bad.push(format!("{name}:{line}: {what}: {}", it.1)),
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}:\n{}", bad.len(), bad.join("\n"));
    assert_eq!(meant.len(), ON_PURPOSE.len(), "{meant:?}");
    assert!(read > 2500, "{read}");
}

#[test]
fn a_wrong_command_is_seen() {
    let options = options();
    let page = "Run `volar solve x.avl --nosuch` or\n`volar solve x.avl\n-q --json=a [--alpha=2]`.\n\n\
                An open ` ends here.\n\n```console\n$ volar modes x.avl \\\n    --nosuch-one\n\
                $ ls --nosuch\n```\n`volar nosuch` and `volar COMMAND --x` | `volar solve -Z 3 -4`\n";
    let found = |text: &str, code: bool| -> Vec<(usize, String)> {
        commands(text, code)
            .into_iter()
            .flat_map(|(line, c)| wrong(&c, &options).into_iter().map(move |w| (line, w)))
            .collect()
    };
    let want = [
        (1, "solve has no --nosuch"),
        (8, "modes has no --nosuch-one"),
        (12, "no subcommand nosuch"),
        (12, "solve has no -Z"),
    ]
    .map(|(line, what)| (line, what.to_string()));
    assert_eq!(found(page, false), want);
    assert_eq!(found(&page.replace('\n', "\r\n"), false), want);
    // In the comments of a source file the command goes on after their marks.
    let code =
        "//! Runs `volar\n//! modes x.avl\n//! --nosuch`.\nlet x = 1; // `volar trim --nosuch`\n";
    assert_eq!(
        found(code, true),
        [
            (1, "modes has no --nosuch".to_string()),
            (4, "trim has no --nosuch".to_string())
        ]
    );
}
