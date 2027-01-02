//! T631: `docs/cli.md` is the command-line reference generated from the
//! program's own argument definitions (`cargo run -p volar-xtask --
//! cli-docs docs/cli.md`).
//!
//! - The committed page equals the generated one, so changing an option
//!   without regenerating the page fails here.
//! - Every subcommand and every option (its long name, value and default)
//!   is on the page, in its subcommand's section.
//! - A changed help text, a new option or a changed default each change
//!   the generated page.
//! - `xtask cli-docs FILE` writes the page; an unwritable path fails.
//! - T1514: every subcommand is listed below as quiet or not; each quiet
//!   one has `-q, --quiet` with the one help text, and its page row says
//!   the same; the others have no such option. A new subcommand fails
//!   here until it is listed.

use std::path::PathBuf;

use clap::Arg;
use std::process::Command;

/// The options of every subcommand together.
const OPTIONS: usize = 551;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn page() -> String {
    volar_testdata::doc_text("docs/cli.md")
}

#[test]
fn committed_page_is_current() {
    assert!(
        page() == volar_xtask::cli_markdown(),
        "docs/cli.md is out of date; run `cargo run -p volar-xtask -- cli-docs docs/cli.md`"
    );
}

/// The page's section for `volar <name>`.
fn section(page: &str, name: &str) -> String {
    let head = format!("\n## `volar {name}`\n");
    let start = page
        .find(&head)
        .unwrap_or_else(|| panic!("no section {name}"));
    let rest = &page[start + head.len()..];
    rest[..rest.find("\n## ").unwrap_or(rest.len())].to_string()
}

#[test]
fn every_option_is_on_the_page() {
    let page = page();
    let mut cmd = volar_xtask::command();
    cmd.build();
    let mut options = 0;
    let subs: Vec<String> = cmd
        .get_subcommands()
        .map(|s| s.get_name().to_string())
        .filter(|n| n != "help")
        .collect();
    // The subcommands come from clap (T382), the same list the command-line
    // snapshot (tests/data/command-line.txt) shows.
    let names: Vec<String> = volar_xtask::subcommands_of(&volar_xtask::command())
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(subs, names);
    assert!(subs.len() >= 17, "{subs:?}");
    for s in cmd.get_subcommands().filter(|s| s.get_name() != "help") {
        let text = section(&page, s.get_name());
        assert!(
            page.contains(&format!("| [`volar {0}`](#volar-{0}) |", s.get_name())),
            "{}",
            s.get_name()
        );
        for a in s.get_arguments() {
            if a.get_id() == "help" || a.get_id() == "version" {
                assert!(!text.contains(&format!("`--{}`", a.get_id())));
                continue;
            }
            match a.get_long() {
                Some(l) => {
                    let rows: Vec<&str> = text
                        .lines()
                        .filter(|r| r.contains(&format!("`--{l}`")))
                        .collect();
                    assert_eq!(rows.len(), 1, "{} --{l}", s.get_name());
                    let help = a.get_help().unwrap().to_string();
                    assert!(
                        rows[0].ends_with(&format!(" {} |", help.replace('|', "\\|"))),
                        "{} --{l}: {}",
                        s.get_name(),
                        rows[0]
                    );
                    // Flags (true/false) show no default.
                    let flag = matches!(a.get_action(), clap::ArgAction::SetTrue);
                    for d in a.get_default_values().iter().filter(|_| !flag) {
                        let d = d.to_string_lossy();
                        assert!(rows[0].contains(&format!("| `{d}` |")), "{l}");
                    }
                    options += 1;
                }
                None => {
                    assert!(text.contains(&format!("| `<{}>` |", a.get_value_names().unwrap()[0])))
                }
            }
        }
    }
    assert_eq!(options, OPTIONS);
}

#[test]
fn changes_change_the_page() {
    let base = volar_xtask::cli_markdown_of(volar_xtask::command());
    assert_eq!(base, volar_xtask::cli_markdown());
    let changed = [
        volar_xtask::command().mut_subcommand("stl", |s| s.mut_arg("ascii", |a| a.help("other"))),
        volar_xtask::command().mut_subcommand("mass", |s| {
            s.arg(Arg::new("extra").long("extra").help("new"))
        }),
        volar_xtask::command().mut_subcommand("stl", |s| {
            s.mut_arg("body_points", |a| a.default_value("32"))
        }),
        volar_xtask::command().mut_subcommand("fmt", |s| s.about("changed")),
    ];
    for (i, c) in changed.into_iter().enumerate() {
        assert_ne!(volar_xtask::cli_markdown_of(c), base, "change {i}");
    }
}

#[test]
fn xtask_writes_the_page() {
    let dir = std::env::temp_dir().join(format!("volar-clidocs-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cli.md");
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["cli-docs", file.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("{}\n", file.display())
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        volar_xtask::cli_markdown()
    );
    let bad = dir.join("no-folder/cli.md");
    let os = std::fs::write(&bad, b"").unwrap_err().to_string();
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["cli-docs", bad.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!("xtask cli-docs: {}: {os}\n", bad.display())
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T1514: the subcommands with `-q, --quiet` (they read a configuration
/// and print its files' warnings on stderr).
const QUIET: [&str; 19] = [
    "fmt",
    "stl",
    "solve",
    "derivs",
    "hinge",
    "modes",
    "trim",
    "shear",
    "run",
    "loads",
    "survey",
    "pressures",
    "grid",
    "response",
    "bode",
    "locus",
    "polars",
    "stall",
    "sweep",
];

/// T1514: the subcommands without it: `check` reports the warnings as its
/// output, `mass` and `runcases` report their own file's warnings as
/// theirs, and `compare`, `diff-mrf`, `replay`, `airfoil` and `completions` print no `.avl`
/// warnings on stderr. (T1515 gave `fmt` and `stl` -q, T1555 `sweep`.)
const NOT_QUIET: [&str; 8] = [
    "check",
    "mass",
    "runcases",
    "compare",
    "diff-mrf",
    "replay",
    "airfoil",
    "completions",
];

/// `--quiet`'s help text, the same everywhere.
const QUIET_HELP: &str =
    "Leave out the .avl and .run files' warnings on stderr (errors are still printed)";

/// `volar stall`'s, which also leaves out the side file's warnings (T4039).
const STALL_QUIET_HELP: &str = "Leave out the .avl, .run and .polars files' warnings on stderr \
     (errors and the summary, with the angles that have no solution, are still printed)";

/// T1519: the page's "Warnings and `-q`" paragraph names every quiet
/// command, and no other.
#[test]
fn quiet_paragraph_names_the_quiet_commands() {
    let page = page();
    let start = page
        .find("\n## Warnings and `-q`\n")
        .expect("the paragraph");
    let end = start + 1 + page[start + 1..].find("\n## ").unwrap();
    let para = &page[start..end];
    for name in QUIET.iter().chain(&NOT_QUIET) {
        assert_eq!(
            para.contains(&format!("`volar {name}`")),
            QUIET.contains(name),
            "{name}"
        );
    }
    assert!(para.contains("the same byte for byte"));
}

/// T3038: the page's "Run cases" says for every command with `--case` whether
/// it takes several, as its option's parser has it, and what it does without
/// the option.
#[test]
fn the_run_cases_words_are_the_parsers() {
    use clap::CommandFactory;
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    let page = page();
    let (_, words) = page.split_once("\n## Run cases\n\n").unwrap();
    let (words, _) = words.split_once("\n## ").unwrap();
    let part = |from: &str, to: &str| {
        let (_, rest) = words.split_once(from).unwrap_or_else(|| panic!("{from}"));
        let (part, _) = rest.split_once(to).unwrap_or_else(|| panic!("{to}"));
        let names = part.split('`').skip(1).step_by(2);
        let names = names.filter_map(|n| n.strip_prefix("volar "));
        names.map(str::to_string).collect::<Vec<_>>()
    };
    let of_first = part("from 1. ", " take `all`");
    let of_all = part("without the option; ", " do every case");
    let of_one = part("One case at a time is for ", ": each works");
    let of_pairs = part("leaves the others alone too. ", " compares every");
    let command = volar_cli::cli::Cli::command();
    let mut seen = [0; 4];
    for s in command.get_subcommands() {
        let name = s.get_name();
        let Some(arg) = s.get_arguments().find(|a| a.get_id() == "case") else {
            for list in [&of_first, &of_all, &of_one, &of_pairs] {
                assert!(!list.iter().any(|n| n == name), "{name}");
            }
            continue;
        };
        // Whether `--case`'s own parser refuses `value`, whatever else the
        // command misses.
        let refuses = |value: &str| {
            let args = ["volar", name, "--case", value];
            let e = command.clone().try_get_matches_from(args).unwrap_err();
            let of = e.get(ContextKind::InvalidArg);
            let ours = |v: &ContextValue| v.to_string().starts_with("--case");
            e.kind() == ErrorKind::ValueValidation && of.is_some_and(ours)
        };
        assert!(!refuses("3") && refuses("0") && refuses("x"), "{name}");
        let several = ["all", "1,3", "2-4", "5,1-2"].map(|v| !refuses(v));
        assert!(several == [several[0]; 4], "{name}: {several:?}");
        let default = arg.get_default_values().first().and_then(|d| d.to_str());
        let k = match (several[0], default) {
            (true, Some("1")) => 0,
            (true, Some("all")) => 1,
            (false, Some("1")) => 2,
            (false, None) => 3,
            other => panic!("{name}: {other:?}"),
        };
        seen[k] += 1;
        for (i, list) in [&of_first, &of_all, &of_one, &of_pairs].iter().enumerate() {
            assert_eq!(list.iter().any(|n| n == name), i == k, "{name}");
        }
    }
    let lens = [&of_first, &of_all, &of_one, &of_pairs].map(Vec::len);
    assert_eq!((seen, lens), ([9, 2, 5, 1], [9, 2, 5, 1]));
}

#[test]
fn every_solving_subcommand_is_quiet() {
    let quiet = QUIET;
    let cmd = volar_xtask::command();
    let page = page();
    let mut seen = 0;
    for sub in cmd.get_subcommands() {
        let name = sub.get_name();
        if name == "help" {
            continue;
        }
        let arg = sub.get_arguments().find(|a| a.get_id() == "quiet");
        if quiet.contains(&name) {
            let a = arg.unwrap_or_else(|| panic!("volar {name} has no --quiet"));
            let help = [QUIET_HELP, STALL_QUIET_HELP][usize::from(name == "stall")];
            assert_eq!(a.get_short(), Some('q'), "{name}");
            assert_eq!(a.get_long(), Some("quiet"), "{name}");
            assert_eq!(
                a.get_help().map(ToString::to_string).as_deref(),
                Some(help),
                "{name}"
            );
            assert!(
                section(&page, name).contains(&format!("| `-q`, `--quiet` |  |  | {help} |")),
                "{name}"
            );
        } else {
            assert!(
                NOT_QUIET.contains(&name),
                "volar {name}: list it in QUIET or NOT_QUIET"
            );
            assert!(arg.is_none(), "volar {name} has --quiet: move it to QUIET");
        }
        seen += 1;
    }
    assert_eq!(seen, quiet.len() + NOT_QUIET.len());
}

/// T1290: the page's subcommand table names every subcommand, and a
/// subcommand added (or a row left for one removed) is named.
#[test]
fn the_table_names_every_subcommand() {
    use volar_xtask::subcommand_rows_missing;
    let page = page();
    let cmd = volar_xtask::command();
    let none: (Vec<String>, Vec<String>) = (vec![], vec![]);
    assert_eq!(subcommand_rows_missing(&page, &cmd), none);
    let rows = page.lines().filter(|l| l.starts_with("| [`volar ")).count();
    assert!(rows >= 20, "{rows} rows");
    // A fixture command with an extra subcommand, and a hidden one.
    let more = cmd
        .clone()
        .subcommand(clap::Command::new("extra").about("A fixture"))
        .subcommand(clap::Command::new("secret").hide(true));
    assert_eq!(
        subcommand_rows_missing(&page, &more),
        (vec!["extra".to_string()], vec![])
    );
    // A row for a subcommand that is gone.
    let page2 = page.replacen(
        "| [`volar check`]",
        "| [`volar gone`](#volar-gone) | Removed |\n| [`volar check`]",
        1,
    );
    assert_eq!(
        subcommand_rows_missing(&page2, &cmd),
        (vec![], vec!["gone".to_string()])
    );
}

/// T1295: the page's option tables and the command-line snapshot list the
/// same options per subcommand, and a difference is named.
#[test]
fn option_tables_match_the_command_line_snapshot() {
    use volar_xtask::{command_line_of, option_differences};
    let page = page();
    let snapshot =
        std::fs::read_to_string(root().join("crates/volar-xtask/tests/data/command-line.txt"))
            .unwrap()
            .replace("\r\n", "\n");
    assert_eq!(option_differences(&page, &snapshot), Vec::<String>::new());
    // A fixture command with an extra flag: its snapshot names it, and so
    // does the page generated from it against the real snapshot.
    let more = volar_xtask::command().mut_subcommand("mass", |s| {
        s.arg(
            clap::Arg::new("fixture")
                .long("fixture")
                .action(clap::ArgAction::SetTrue)
                .help("A fixture flag"),
        )
    });
    assert_eq!(
        option_differences(&page, &command_line_of(&more)),
        ["volar mass: --fixture only in the snapshot"]
    );
    assert_eq!(
        option_differences(&volar_xtask::cli_markdown_of(more), &snapshot),
        ["volar mass: --fixture only on the page"]
    );
    // T1571: a short form added, or dropped from one side.
    let more =
        volar_xtask::command().mut_subcommand("mass", |s| s.mut_arg("json", |a| a.short('j')));
    assert_eq!(
        option_differences(&page, &command_line_of(&more)),
        ["volar mass: -j only in the snapshot"]
    );
    assert_eq!(
        option_differences(&volar_xtask::cli_markdown_of(more), &snapshot),
        ["volar mass: -j only on the page"]
    );
    assert_eq!(
        option_differences(
            &page,
            &snapshot.replacen("\nfmt --check --write -q ", "\nfmt --check --write ", 1)
        ),
        ["volar fmt: -q only on the page"]
    );
    // A subcommand without a section.
    assert_eq!(
        option_differences(&page, "nosuch --x\n"),
        ["volar nosuch: no section on the page"]
    );
}

/// T2622: an option has the same names, value, default and meaning on
/// `docs/cli.md` and on its man page, and a difference is named.
#[test]
fn the_man_pages_say_each_option_in_the_pages_words() {
    use volar_xtask::{man_option_words, man_pages_of, page_option_words, word_differences};
    let page = page();
    let differences = |man: &dyn Fn(&str) -> Option<String>, page: &str| -> Vec<String> {
        let mut out = Vec::new();
        for sub in volar_xtask::command().get_subcommands() {
            let name = sub.get_name();
            let (Some(man), Some(on_page)) = (man(name), page_option_words(page, name)) else {
                continue;
            };
            let on_man = man_option_words(&man);
            assert_eq!(on_man.len(), on_page.len(), "{name}");
            out.extend(word_differences(name, &on_page, &on_man));
        }
        out
    };
    let dir = root().join("crates/volar-xtask/tests/data/man");
    let committed = |name: &str| {
        let text = std::fs::read_to_string(dir.join(format!("volar-{name}.1"))).ok()?;
        Some(text.replace("\r\n", "\n"))
    };
    assert_eq!(differences(&committed, &page), Vec::<String>::new());

    // What is read, for a flag, a value with a default, a set of values and
    // a name with a bar.
    let words = |sub: &str, names: &str| {
        let man = man_option_words(&committed(sub).unwrap());
        let on_page = page_option_words(&page, sub).unwrap();
        let get =
            |of: &[volar_xtask::OptionWords]| of.iter().find(|o| o.names == names).unwrap().clone();
        assert_eq!(get(&man), get(&on_page), "{sub} {names}");
        (get(&man).value, get(&man).default)
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(words("locus", "--json"), pair("", ""));
    assert_eq!(words("locus", "--case"), pair("<N>", "1"));
    assert_eq!(words("locus", "--lag"), pair("x, along", "x"));
    assert_eq!(words("solve", "--case"), pair("<N|all>", "1"));
    assert_eq!(words("locus", "-o, --output"), pair("<FILE>", ""));
    let count: usize = volar_xtask::command()
        .get_subcommands()
        .filter_map(|s| Some(man_option_words(&committed(s.get_name())?).len()))
        .sum();
    assert_eq!(count, OPTIONS);

    // A hand edit of the page: another value name, default, value of a set
    // and word of the meaning.
    let edited = page.replacen(
        "| `--case` | `<N>` | `1` | The run case, from 1; every",
        "| `--case` | `<K>` | `2` | The run cases, from 1; every",
        1,
    );
    let locus: Vec<String> = differences(&committed, &edited);
    let sub = locus[0].split_whitespace().nth(1).unwrap();
    assert_eq!(locus.len(), 3, "{locus:?}");
    assert_eq!(
        locus[..2],
        [
            format!("volar {sub} --case: value \"<K>\" on the page, \"<N>\" on the man page"),
            format!("volar {sub} --case: default \"2\" on the page, \"1\" on the man page"),
        ]
    );
    assert!(
        locus[2].starts_with(&format!(
            "volar {sub} --case: meaning \"The run cases, from 1;"
        )),
        "{locus:?}"
    );

    // And man pages of a command with other words.
    let other = volar_xtask::command()
        .mut_subcommand("locus", |s| s.mut_arg("eig", |a| a.value_name("PATH")))
        .mut_subcommand("modes", |s| {
            s.mut_arg("order", |a| a.default_value("eispack"))
        });
    let other = man_pages_of(other).unwrap();
    let other = |name: &str| {
        let file = format!("volar-{name}.1");
        let (_, bytes) = other.iter().find(|(f, _)| *f == file)?;
        Some(String::from_utf8_lossy(bytes).replace("\r\n", "\n"))
    };
    assert_eq!(
        differences(&other, &page),
        [
            "volar modes --order: default \"real\" on the page, \"eispack\" on the man page",
            "volar locus --eig: value \"<FILE>\" on the page, \"<PATH>\" on the man page",
        ]
    );
}

/// T1569: each subcommand's man page defines the same options as
/// the page's section for it, and a difference is named.
#[test]
fn man_pages_match_the_page() {
    use volar_xtask::{man_page_options, man_pages_of, option_differences};
    let page = page();
    let as_line = |pages: &[(String, Vec<u8>)]| -> String {
        let mut text = String::new();
        for (file, bytes) in pages {
            let Some(sub) = file
                .strip_prefix("volar-")
                .and_then(|f| f.strip_suffix(".1"))
            else {
                continue;
            };
            if sub == "help" {
                continue;
            }
            let man = String::from_utf8_lossy(bytes).replace("\r\n", "\n");
            text += sub;
            for o in man_page_options(&man) {
                text.push(' ');
                text += &o;
            }
            text.push('\n');
        }
        text
    };
    let dir = root().join("crates/volar-xtask/tests/data/man");
    let committed: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            (
                p.file_name().unwrap().to_string_lossy().to_string(),
                std::fs::read(&p).unwrap(),
            )
        })
        .collect();
    let lines = as_line(&committed);
    assert!(lines.lines().count() >= 20, "{lines}");
    assert!(
        lines.contains("sweep ") && lines.contains("--no-summary"),
        "{lines}"
    );
    assert_eq!(option_differences(&page, &lines), Vec::<String>::new());
    // A fixture with an extra option: its man page names it.
    let more = volar_xtask::command().mut_subcommand("mass", |s| {
        s.arg(
            clap::Arg::new("fixture-flag")
                .long("fixture-flag")
                .action(clap::ArgAction::SetTrue)
                .help("A fixture flag"),
        )
    });
    assert_eq!(
        option_differences(&page, &as_line(&man_pages_of(more).unwrap())),
        ["volar mass: --fixture-flag only in the snapshot"]
    );
    // T1571: and one with a new short form.
    let more = volar_xtask::command()
        .mut_subcommand("mass", |s| s.mut_arg("json", |a| a.short('j')))
        .mut_subcommand("solve", |s| s.mut_arg("run", |a| a.short('r')));
    assert_eq!(
        option_differences(&page, &as_line(&man_pages_of(more).unwrap())),
        [
            "volar mass: -j only in the snapshot",
            "volar solve: -r only in the snapshot"
        ]
    );
}
