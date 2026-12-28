//! T132: shell completions and man pages of `volar`. Every completion script
//! is for the `volar` command and offers every subcommand and every long
//! option; the man pages match the snapshots in `tests/data/man`
//! (refresh with `cargo run -p volar-xtask -- man crates/volar-xtask/tests/data/man`
//! after changing the command line, and review the diff).

use std::path::PathBuf;
use std::process::Command;

use clap_complete::Shell;
use volar_xtask::{
    SHELLS, asset_names_of, command, command_line_of, completion, completion_file_name,
    completion_of, man_page_names_of, man_pages, man_pages_of, subcommands_of, write_assets,
};

/// (subcommand, its options) for every subcommand users run, read
/// from clap (T382).
fn subcommands() -> Vec<(String, Vec<String>)> {
    subcommands_of(&command())
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

#[test]
fn the_command_line_is_the_programs() {
    // The generator documents what `volar` parses. The subcommands and
    // their long options come from clap; the snapshot shows a change in
    // review (refresh with VOLAR_UPDATE_SNAPSHOTS=1).
    let text = command_line_of(&command());
    let path = data_dir().join("command-line.txt");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(text, want, "refresh tests/data/command-line.txt");
    // Spot checks that the summary is the parser's: every subcommand has a
    // line, and a few options users rely on are there.
    assert_eq!(text.lines().count(), subcommands().len());
    for line in ["diff-mrf --tol", "completions"] {
        assert!(text.lines().any(|l| l == line), "{line}");
    }
    assert!(text.starts_with("check --json --controls "));
    assert!(text.contains("\nsolve --case --run --mass --alpha"));
    assert!(!text.contains("--help") && !text.contains("--version"));
}

/// A fixture command: `volar` with an extra flag on `solve` and an extra
/// subcommand, as a later change to the program would add them.
fn fixture() -> clap::Command {
    command()
        .mut_subcommand("solve", |s| {
            s.arg(
                clap::Arg::new("fixture-flag")
                    .long("fixture-flag")
                    .action(clap::ArgAction::SetTrue)
                    .help("A flag only the test has"),
            )
        })
        .subcommand(
            clap::Command::new("fixture-sub")
                .about("A subcommand only the test has")
                .arg(clap::Arg::new("depth").long("depth")),
        )
}

#[test]
fn a_new_flag_and_subcommand_are_found_without_editing_the_tests() {
    let cmd = fixture();
    let subs = subcommands_of(&cmd);
    let solve = &subs.iter().find(|(n, _)| n == "solve").unwrap().1;
    assert_eq!(solve.last().map(String::as_str), Some("--fixture-flag"));
    assert_eq!(
        subs.last(),
        Some(&("fixture-sub".to_string(), vec!["--depth".to_string()]))
    );
    let text = command_line_of(&cmd);
    assert!(text.contains(" -q --quiet --fixture-flag\n"), "{text}");
    assert!(text.ends_with("fixture-sub --depth\n"), "{text}");
    for shell in SHELLS {
        let script = String::from_utf8(completion_of(cmd.clone(), shell)).unwrap();
        let option = match shell {
            Shell::Fish => "-l fixture-flag",
            _ => "--fixture-flag",
        };
        assert!(script.contains(option), "{shell}");
        assert!(script.contains("fixture-sub"), "{shell}");
        // The real program's script has neither.
        let real = String::from_utf8(completion(shell)).unwrap();
        assert!(!real.contains("fixture"), "{shell}");
    }
    let pages = man_pages_of(cmd.clone()).unwrap();
    let names: Vec<String> = pages.iter().map(|(n, _)| n.clone()).collect();
    assert_eq!(names, man_page_names_of(&cmd));
    assert!(names.contains(&"volar-fixture-sub.1".to_string()));
    let solve_page = &pages.iter().find(|(n, _)| n == "volar-solve.1").unwrap().1;
    assert!(String::from_utf8_lossy(solve_page).contains("\\-\\-fixture\\-flag"));
    // The snapshot check would fail on the fixture: the change is seen.
    assert_ne!(text, command_line_of(&command()));
    assert_eq!(
        asset_names_of(&cmd).len(),
        asset_names_of(&command()).len() + 1
    );
}

#[test]
fn every_completion_offers_every_subcommand_and_option() {
    let subs = subcommands();
    for shell in SHELLS {
        let text = String::from_utf8(completion(shell)).unwrap();
        assert!(text.len() > 1000, "{shell}: {} bytes", text.len());
        let marker = match shell {
            Shell::Bash => "complete -F _volar -o nosort -o bashdefault -o default volar",
            Shell::Zsh => "#compdef volar",
            Shell::Fish => "complete -c volar ",
            Shell::PowerShell => "Register-ArgumentCompleter -Native -CommandName 'volar'",
            _ => unreachable!(),
        };
        assert!(text.contains(marker), "{shell}: no {marker:?}");
        for (name, options) in &subs {
            assert!(
                text.contains(name.as_str()),
                "{shell}: no subcommand {name}"
            );
            for option in options {
                let option = match (shell, option.strip_prefix("--")) {
                    (Shell::Fish, Some(long)) => format!("-l {long}"),
                    (Shell::Fish, None) => format!("-s {}", &option[1..]),
                    _ => option.clone(),
                };
                assert!(text.contains(&option), "{shell}: no {option} for {name}");
            }
        }
        for global in ["help", "version"] {
            let option = match shell {
                Shell::Fish => format!("-l {global}"),
                _ => format!("--{global}"),
            };
            assert!(text.contains(&option), "{shell}: no {option}");
        }
    }
}

fn snapshot_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/man")
}

#[test]
fn man_pages_match_the_snapshots() {
    let pages = man_pages().unwrap();
    let names: Vec<&str> = pages.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, man_page_names_of(&command()));
    assert_eq!(names.first().copied(), Some("volar.1"));
    assert_eq!(names.last().copied(), Some("volar-help.1"));
    assert_eq!(names.len(), subcommands().len() + 2);
    let mut on_disk: Vec<String> = std::fs::read_dir(snapshot_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    on_disk.sort();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(on_disk, sorted, "stale or missing snapshots");
    for (name, text) in &pages {
        let want = std::fs::read_to_string(snapshot_dir().join(name))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(String::from_utf8(text.clone()).unwrap(), want, "{name}");
    }
}

#[test]
fn main_page_names_version_avl_and_license() {
    let pages = man_pages().unwrap();
    let main = String::from_utf8(pages[0].1.clone()).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    assert!(main.contains(&format!(".TH volar 1  \"volar {version}\"")));
    assert!(main.contains("Rust port of AVL 3.52 (Mark Drela and Harold Youngren, MIT)"));
    assert!(main.contains("License GPL\\-3.0\\-or\\-later"));
    for (name, _) in subcommands() {
        // Man pages escape every `-` (diff-mrf too).
        let escaped = name.replace('-', "\\-");
        assert!(main.contains(&format!("volar\\-{escaped}(1)")), "{name}");
    }
}

fn xtask() -> Command {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
}

#[test]
fn xtask_writes_every_asset() {
    let dir = std::env::temp_dir().join(format!("volar-xtask-test-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = xtask().arg("assets").arg(&dir).output().unwrap();
    assert!(out.status.success());
    assert_eq!(out.stderr, b"");
    let listed: Vec<String> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    let names = asset_names_of(&command());
    assert_eq!(
        names[..4],
        ["volar.bash", "_volar", "volar.fish", "_volar.ps1"]
    );
    let expected: Vec<String> = names
        .iter()
        .map(|n| dir.join(n).display().to_string())
        .collect();
    assert_eq!(listed, expected);
    for shell in SHELLS {
        let file = std::fs::read(dir.join(completion_file_name(shell))).unwrap();
        assert_eq!(file, completion(shell), "{shell}");
    }
    for (name, text) in man_pages().unwrap() {
        assert_eq!(std::fs::read(dir.join(&name)).unwrap(), text, "{name}");
    }
    // The library call writes the same files.
    let again = write_assets(&dir).unwrap();
    assert_eq!(again.len(), names.len());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn xtask_usage_errors() {
    for args in [
        &[][..],
        &["assets"][..],
        &["build", "x"][..],
        &["man", "a", "b"][..],
        &["cli-docs"][..],
        &["cli-docs", "a", "b"][..],
    ] {
        let out = xtask().args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(out.stdout, b"");
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            "usage: cargo run -p volar-xtask -- (assets | man) <dir>\n       \
             cargo run -p volar-xtask -- cli-docs <file>\n"
        );
    }
}

#[test]
fn xtask_reports_write_errors() {
    // A file where the folder should be.
    let file = std::env::temp_dir().join(format!("volar-xtask-file-{}", volar_testdata::test_id()));
    std::fs::write(&file, "x").unwrap();
    for task in ["assets", "man"] {
        let out = xtask().arg(task).arg(&file).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{task}");
        assert_eq!(out.stdout, b"");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.starts_with(&format!("xtask {task}: ")), "{err}");
        assert!(err.ends_with('\n') && err.lines().count() == 1, "{err}");
    }
    std::fs::remove_file(&file).unwrap();
}

/// T1570: each shell's completion script offers exactly each
/// subcommand's long options, and a fixture flag missing from a script
/// is named for every shell.
#[test]
fn completions_offer_each_subcommands_options() {
    use volar_xtask::completion_differences;
    let cmd = command();
    for shell in SHELLS {
        let script = String::from_utf8(completion(shell)).unwrap();
        assert_eq!(
            completion_differences(&script, shell, &cmd),
            Vec::<String>::new(),
            "{shell}"
        );
        // The script of a command with one more flag, checked against the
        // real command (an option offered that is none) and the real
        // script against that command (an option not offered).
        let more = cmd.clone().mut_subcommand("mass", |s| {
            s.arg(
                clap::Arg::new("fixture-flag")
                    .long("fixture-flag")
                    .action(clap::ArgAction::SetTrue)
                    .help("A fixture flag"),
            )
        });
        let fixture = String::from_utf8(completion_of(more.clone(), shell)).unwrap();
        assert_eq!(
            completion_differences(&fixture, shell, &cmd),
            [format!(
                "{shell}: volar mass: --fixture-flag offered but not an option"
            )]
        );
        assert_eq!(
            completion_differences(&script, shell, &more),
            [format!("{shell}: volar mass: --fixture-flag not offered")]
        );
        // T1571: a short form added to an option, on its own beside a long
        // one, and on one that repeats and takes a value.
        let more = cmd
            .clone()
            .mut_subcommand("mass", |s| s.mut_arg("json", |a| a.short('j')))
            .mut_subcommand("solve", |s| s.mut_arg("controls", |a| a.short('c')))
            .mut_subcommand("fmt", |s| s.arg(short_only()));
        let fixture = String::from_utf8(completion_of(more.clone(), shell)).unwrap();
        // (Changing a subcommand moves it in clap's order: compare sorted.)
        let sorted = |mut lines: Vec<String>| {
            lines.sort();
            lines
        };
        let named = ["fmt: -x", "mass: -j", "solve: -c"];
        assert_eq!(
            sorted(completion_differences(&fixture, shell, &cmd)),
            named.map(|n| format!("{shell}: volar {n} offered but not an option"))
        );
        assert_eq!(
            sorted(completion_differences(&script, shell, &more)),
            named.map(|n| format!("{shell}: volar {n} not offered"))
        );
        assert_eq!(
            completion_differences(&fixture, shell, &more),
            Vec::<String>::new()
        );
    }
}

/// An option with a short form only.
fn short_only() -> clap::Arg {
    clap::Arg::new("short-only")
        .short('x')
        .action(clap::ArgAction::SetTrue)
        .help("A fixture flag -y of --z")
}

/// T1571: the option lists hold the short forms, before their long ones,
/// and names in help texts and values are no options.
#[test]
fn short_options_are_listed() {
    use volar_xtask::man_page_options;
    let line = |cmd: &clap::Command, name: &str| -> String {
        let text = command_line_of(cmd);
        let head = format!("{name} ");
        text.lines()
            .find(|l| l.starts_with(&head))
            .unwrap()
            .to_string()
    };
    assert_eq!(line(&command(), "fmt"), "fmt --check --write -q --quiet");
    assert!(line(&command(), "stl").starts_with("stl -o --output --format "));
    let more = command().mut_subcommand("fmt", |s| s.arg(short_only()));
    assert_eq!(line(&more, "fmt"), "fmt --check --write -q --quiet -x");
    let pages = man_pages_of(more).unwrap();
    let (_, page) = pages.iter().find(|(n, _)| n == "volar-fmt.1").unwrap();
    assert_eq!(
        man_page_options(&String::from_utf8_lossy(page)),
        ["--check", "--write", "-q", "--quiet", "-x"]
    );
    // A default or a value that looks like an option is none.
    assert_eq!(
        man_page_options(
            "\\fBvolar x\\fR [\\fB\\-\\-u\\fR]\n\\fB\\-a\\fR, \\fB\\-\\-al\\-pha\\fR \\fI<DEG>\\fR [default: \\-\\-1]\n\
             \\fB\\-\\-b\\fR=\\fI\\-c\\fR\ntext \\-\\-d\n"
        ),
        ["-a", "--al-pha", "--b"]
    );
}

/// T1572: after an option with a list of values each shell's script offers
/// exactly those, and none after one that takes any text; a value added or
/// dropped on one side is named.
#[test]
fn completions_offer_each_options_values() {
    use volar_xtask::{completion_value_differences, completion_values};
    let cmd = command();
    // The options with a list, from clap.
    let lists = |cmd: &clap::Command| -> Vec<(String, String, Vec<String>)> {
        let mut out = Vec::new();
        for s in cmd.get_subcommands() {
            for a in s.get_arguments().filter(|a| a.get_action().takes_values()) {
                let values: Vec<String> = a
                    .get_possible_values()
                    .iter()
                    .map(|v| v.get_name().to_string())
                    .collect();
                if let (Some(l), false) = (a.get_long(), values.is_empty()) {
                    out.push((s.get_name().to_string(), format!("--{l}"), values));
                }
            }
        }
        out
    };
    let known = lists(&cmd);
    assert!(known.len() >= 6, "{known:?}");
    for (sub, option, values) in [
        ("stl", "--format", &["stl", "obj", "vtk"][..]),
        ("modes", "--order", &["real", "eispack"]),
    ] {
        assert!(
            known
                .iter()
                .any(|(s, o, v)| s == sub && o == option && v == values),
            "{known:?}"
        );
    }
    let more = cmd
        .clone()
        .mut_subcommand("stl", |s| {
            s.mut_arg("format", |a| a.value_parser(["stl", "obj", "ply"]))
        })
        .mut_subcommand("mass", |s| {
            s.arg(clap::Arg::new("kind").long("kind").value_parser(["one"]))
        });
    for shell in SHELLS {
        let script = String::from_utf8(completion(shell)).unwrap();
        let fixture = String::from_utf8(completion_of(more.clone(), shell)).unwrap();
        for (sub, option, values) in &known {
            assert_eq!(
                completion_values(&script, shell, sub, option).as_ref(),
                Some(values),
                "{shell}: {sub} {option}"
            );
        }
        // A file, and an option or a subcommand that is not there.
        assert_eq!(
            completion_values(&script, shell, "stl", "--output"),
            Some(vec![])
        );
        assert_eq!(completion_values(&script, shell, "stl", "--order"), None);
        assert_eq!(completion_values(&script, shell, "nosuch", "--order"), None);
        let none = Vec::<String>::new();
        assert_eq!(completion_value_differences(&script, shell, &cmd), none);
        assert_eq!(completion_value_differences(&fixture, shell, &more), none);
        let sorted = |mut lines: Vec<String>| {
            lines.sort();
            lines
        };
        assert_eq!(
            sorted(completion_value_differences(&script, shell, &more)),
            [
                format!("{shell}: volar mass: --kind: no entry"),
                format!("{shell}: volar stl: --format: ply not offered"),
                format!("{shell}: volar stl: --format: vtk offered but not allowed"),
            ]
        );
        assert_eq!(
            sorted(completion_value_differences(&fixture, shell, &cmd)),
            [
                format!("{shell}: volar stl: --format: ply offered but not allowed"),
                format!("{shell}: volar stl: --format: vtk not offered"),
            ]
        );
    }
}
