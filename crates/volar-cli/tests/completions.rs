//! T915: `volar completions <shell>` prints the completion script of the
//! CLI for bash, elvish, fish, powershell and zsh.
//!
//! - Each script equals what clap_complete generates from the program's
//!   own command tree, byte for byte, and names every subcommand and every
//!   long option of each (read from that tree).
//! - An unknown shell is a clap error naming the possible values, exit 2.

use assert_cmd::Command;
use clap::CommandFactory;
use clap_complete::Shell;
use volar_cli::cli::Cli;

fn volar(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .args(args)
        .output()
        .unwrap()
}

/// PowerShell's script without the block of T2623.
fn without_values(script: &str) -> String {
    let start = script.find("    $words = @(").unwrap();
    let end = script.find("    $completions = @(").unwrap();
    format!("{}{}", &script[..start], &script[end..])
}

/// T2623: what PowerShell itself offers after `line`, with the script loaded.
/// `None` where there is no PowerShell; GitHub's Linux and Windows have it.
fn power_shell_offers(line: &str) -> Option<Vec<String>> {
    let dir = std::env::temp_dir().join(format!("volar-pwsh-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("complete.ps1");
    let script = String::from_utf8(volar(&["completions", "powershell"]).stdout).unwrap();
    let ask = format!(
        "{script}\n$line = '{line}'\n\
         $got = [System.Management.Automation.CommandCompletion]::CompleteInput($line, $line.Length, $null)\n\
         $got.CompletionMatches | Where-Object {{ $_.ResultType -like 'Parameter*' }} | \
         ForEach-Object {{ $_.CompletionText }}\n"
    );
    std::fs::write(&file, ask).unwrap();
    let out = std::process::Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(&file)
        .output();
    std::fs::remove_dir_all(&dir).unwrap();
    let out = out.ok()?;
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    Some(text.lines().map(|l| l.trim().to_string()).collect())
}

#[test]
fn power_shell_offers_values() {
    let there = power_shell_offers("volar stl --form");
    let github = std::env::var_os("GITHUB_ACTIONS").is_some();
    let x86 = cfg!(all(target_arch = "x86_64", not(target_os = "macos")));
    assert!(there.is_some() || !(github && x86), "no PowerShell");
    let Some(option) = there else { return };
    assert_eq!(option, ["--format"]);
    let offers = |line: &str| power_shell_offers(line).unwrap();
    assert_eq!(offers("volar stl --format "), ["stl", "obj", "vtk"]);
    assert_eq!(
        offers("volar stl plane.avl --format "),
        ["stl", "obj", "vtk"]
    );
    assert_eq!(offers("volar stl --format o"), ["obj"]);
    assert_eq!(offers("volar modes --order "), ["real", "eispack"]);
    // No list: no value of another option, or of another subcommand's.
    for line in [
        "volar stl --output ",
        "volar solve --format ",
        "volar stl --format x",
    ] {
        let got = offers(line);
        assert!(
            !got.iter().any(|v| v == "obj" || v == "eispack"),
            "{line}: {got:?}"
        );
    }
    // The script puts what it offers in order.
    assert_eq!(offers("volar st"), ["stall", "stl"]);
}

/// T3418: Elvish's script without the lines after clap_complete's own.
fn without_elvish_values(script: &str) -> &str {
    &script[..script.find("\nvar volar-options~ = ").unwrap()]
}

/// T3418: the values Elvish's script lists are the program's own, each
/// option's by its subcommand, and PowerShell's script lists the same.
#[test]
fn elvish_lists_the_values() {
    let script = |shell: &str| String::from_utf8(volar(&["completions", shell]).stdout).unwrap();
    let elvish = script("elvish");
    let list = part(&elvish, "var volar-values = [\n", "\n]\n");
    let listed: Vec<(&str, Vec<&str>)> = (list.lines())
        .map(|l| {
            let (option, values) = l
                .strip_prefix("    &'")
                .unwrap()
                .split_once("'= [")
                .unwrap();
            let values = values.strip_suffix(']').unwrap();
            (option, values.split(' ').collect())
        })
        .collect();
    assert!(listed.contains(&("stl --format", vec!["stl", "obj", "vtk"])));
    assert!(listed.contains(&("modes --order", vec!["real", "eispack"])));
    let powershell = script("powershell");
    for (option, values) in &listed {
        let quoted: Vec<String> = values.iter().map(|v| format!("'{v}'")).collect();
        let line = format!("        '{option}' {{ {}; break }}\n", quoted.join(", "));
        assert!(powershell.contains(&line), "{line}");
        // The program names the same ones when it refuses another.
        let (sub, flag) = option.split_once(' ').unwrap();
        let out = volar(&[sub, "x.avl", &format!("{flag}=no-such-value")]);
        let err = String::from_utf8(out.stderr).unwrap();
        let names = format!("[possible values: {}]", values.join(", "));
        assert!(err.contains(&names), "{option}: {err}");
    }
    assert_eq!(
        powershell.matches("; break }").count(),
        listed.len() + {
            // clap_complete's own cases end so too.
            without_values(&powershell).matches("; break }").count()
        }
    );
    // Letters, digits and hyphens need no quotes in Elvish.
    assert!(
        (listed.iter().flat_map(|(_, v)| v))
            .all(|v| v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    );
}

/// T3418: what Elvish offers after the words of a command, where it is
/// installed (GitHub's machines have none). Its `edit:` module is only there
/// at a terminal, so the parts that the script uses stand in for it.
#[test]
fn elvish_offers_values() {
    let dir = std::env::temp_dir().join(format!("volar-elvish-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("complete.elv");
    let script = String::from_utf8(volar(&["completions", "elvish"]).stdout).unwrap();
    let ask = format!(
        "var edit: = (ns [\n  &completion:=(ns [&arg-completer=[&]])\n  \
         &complex-candidate~={{|text &display=''| put $text}}\n  &wcswidth~={{|t| count $t}}\n])\n\
         {script}\nfn offers {{|@w| echo ($edit:completion:arg-completer[volar] volar $@w) }}\n\
         offers stl --format ''\noffers stl plane.avl --format o\noffers modes --order ''\n\
         offers stl --output ''\noffers solve --format ''\noffers st\n"
    );
    std::fs::write(&file, ask).unwrap();
    let out = std::process::Command::new("elvish")
        .arg("-norc")
        .arg(&file)
        .output();
    std::fs::remove_dir_all(&dir).unwrap();
    let Ok(out) = out else { return };
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let [stl, begun, order, output, solve, first] = lines[..] else {
        panic!("{text}")
    };
    // Elvish itself keeps those that start with the word typed.
    assert_eq!(
        [stl, begun, order],
        ["stl obj vtk", "stl obj vtk", "real eispack"]
    );
    for other in [output, solve] {
        assert!(
            other.contains(" --help ") && !other.contains(" obj"),
            "{other}"
        );
    }
    assert!(
        first.contains(" stl ") && first.contains(" solve "),
        "{first}"
    );
}

#[test]
fn scripts_name_every_subcommand_and_option() {
    let cmd = Cli::command();
    let subs: Vec<(String, Vec<String>)> = cmd
        .get_subcommands()
        .map(|s| {
            let longs = s
                .get_arguments()
                .filter_map(|a| a.get_long().map(str::to_string))
                .collect();
            (s.get_name().to_string(), longs)
        })
        .collect();
    assert!(subs.len() >= 13);
    for (shell, name) in [
        (Shell::Bash, "bash"),
        (Shell::Elvish, "elvish"),
        (Shell::Fish, "fish"),
        (Shell::PowerShell, "powershell"),
        (Shell::Zsh, "zsh"),
    ] {
        let out = volar(&["completions", name]);
        assert_eq!(out.status.code(), Some(0), "{name}");
        assert!(out.stderr.is_empty(), "{name}");
        let mut want = Vec::new();
        clap_complete::generate(shell, &mut Cli::command(), "volar", &mut want);
        let text = String::from_utf8(out.stdout).unwrap();
        let plain = match shell {
            Shell::PowerShell => without_values(&text),
            Shell::Elvish => without_elvish_values(&text).to_string(),
            _ => text.clone(),
        };
        assert!(
            plain.as_bytes() == want,
            "{name}: not clap_complete's script"
        );
        for (sub, longs) in &subs {
            assert!(text.contains(sub.as_str()), "{name}: no {sub}");
            for long in longs {
                let option = match shell {
                    Shell::Fish => format!("-l {long}"),
                    _ => format!("--{long}"),
                };
                assert!(text.contains(&option), "{name}: no {option} for {sub}");
            }
        }
    }
}

#[test]
fn unknown_shells() {
    for bad in ["tcsh", "", "Bash"] {
        let out = volar(&["completions", bad]);
        assert_eq!(out.status.code(), Some(2), "{bad:?}");
        assert!(out.stdout.is_empty(), "{bad:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("[possible values: bash, elvish, fish, powershell, zsh]"),
            "{bad:?}: {err}"
        );
    }
    let out = volar(&["completions"]);
    assert_eq!(out.status.code(), Some(2));
}

/// T1208: `volar polars`' options are exactly the ones its rows name, and
/// bash's completion of `volar polars` offers each of them (its own `opts`
/// line); the other shells' scripts name each one.
#[test]
fn polars_options_complete() {
    let want = [
        "case",
        "run",
        "mass",
        "polars",
        "trim-with-polars",
        "karman-tsien",
        "wave-drag",
        "critical-mach",
        "kappa",
        "strips",
        "alpha",
        "mach",
        "beta",
        "control",
        "design",
        "timing",
        "output",
        "parquet",
        "force",
        "json",
        "quiet",
    ];
    let cmd = Cli::command();
    let polars = cmd
        .get_subcommands()
        .find(|s| s.get_name() == "polars")
        .unwrap();
    let longs: Vec<&str> = polars
        .get_arguments()
        .filter_map(|a| a.get_long())
        .collect();
    assert_eq!(longs, want);
    let bash = String::from_utf8(volar(&["completions", "bash"]).stdout).unwrap();
    let at = bash.find("        volar__subcmd__polars)\n").unwrap();
    let opts = bash[at..].lines().nth(1).unwrap();
    for long in want {
        assert!(
            opts.split(['"', ' ']).any(|w| w == format!("--{long}")),
            "bash: {opts}"
        );
    }
    for (name, prefix) in [
        ("zsh", "--"),
        ("fish", "-l "),
        ("elvish", "--"),
        ("powershell", "--"),
    ] {
        let text = String::from_utf8(volar(&["completions", name]).stdout).unwrap();
        for long in want {
            assert!(text.contains(&format!("{prefix}{long}")), "{name}: {long}");
        }
    }
}

/// T2712: `volar stall`'s options are exactly these, and the completions
/// of `volar stall` offer each (within its own part of the script).
#[test]
fn stall_options_complete() {
    let want = [
        "case",
        "run",
        "mass",
        "polars",
        "trim-with-polars",
        "karman-tsien",
        "kappa",
        "alpha",
        "mach",
        "beta",
        "control",
        "design",
        "damping",
        "autorotation",
        "cm-zero",
        "cg",
        "extend-polars",
        "refine",
        "output",
        "force",
        "json",
        "quiet",
    ];
    let cmd = Cli::command();
    let stall = cmd
        .get_subcommands()
        .find(|s| s.get_name() == "stall")
        .unwrap();
    let longs: Vec<&str> = stall.get_arguments().filter_map(|a| a.get_long()).collect();
    assert_eq!(longs, want);
    let script = |shell: &str| String::from_utf8(volar(&["completions", shell]).stdout).unwrap();
    let (bash, zsh, fish) = (script("bash"), script("zsh"), script("fish"));
    let opts = part(&bash, "        volar__subcmd__stall)\n", "\n");
    let zsh = part(&zsh, "\n(stall)\n", "\n(");
    for long in want {
        let flag = format!("--{long}");
        assert!(opts.split(['"', ' ']).any(|w| w == flag), "bash: {opts}");
        assert!(zsh.contains(&flag), "zsh: {long}");
        assert!(
            fish.lines()
                .any(|l| l.contains("subcommand stall\"") && l.contains(&format!("-l {long}"))),
            "fish: {long}"
        );
    }
}

/// T1264: the subcommands that take `--design` are exactly these, each
/// help names it, and every shell's completion of each of them offers it
/// (within that subcommand's own part of the script).
#[test]
fn design_completes_on_every_subcommand_that_takes_it() {
    let want = [
        "solve",
        "derivs",
        "hinge",
        "trim",
        "shear",
        "run",
        "loads",
        "survey",
        "pressures",
        "grid",
        "polars",
        "stall",
        "modes",
        "response",
        "bode",
        "locus",
    ];
    let cmd = Cli::command();
    let mut have: Vec<&str> = cmd
        .get_subcommands()
        .filter(|s| s.get_arguments().any(|a| a.get_long() == Some("design")))
        .map(|s| s.get_name())
        .collect();
    have.sort_unstable();
    let mut sorted = want;
    sorted.sort_unstable();
    assert_eq!(have, sorted);
    let script = |shell: &str| String::from_utf8(volar(&["completions", shell]).stdout).unwrap();
    let (bash, zsh, fish, elvish, powershell) = (
        script("bash"),
        script("zsh"),
        script("fish"),
        script("elvish"),
        script("powershell"),
    );
    for sub in want {
        let help = String::from_utf8(volar(&[sub, "--help"]).stdout).unwrap();
        assert!(help.contains("--design <NAME=VAL>"), "{sub} --help");
        // bash: the `opts` line right after the subcommand's case label.
        let opts = part(&bash, &format!("        volar__subcmd__{sub})\n"), "\n");
        assert!(
            opts.split(['"', ' ']).any(|w| w == "--design"),
            "bash {sub}: {opts}"
        );
        assert!(
            part(&zsh, &format!("\n({sub})\n"), "\n(").contains("'*--design=["),
            "zsh {sub}"
        );
        assert!(
            fish.contains(&format!(
                "-n \"__fish_volar_using_subcommand {sub}\" -l design "
            )),
            "fish {sub}"
        );
        assert!(
            part(&elvish, &format!("&'volar;{sub}'= {{"), "&'volar;").contains("cand --design "),
            "elvish {sub}"
        );
        assert!(
            part(&powershell, &format!("'volar;{sub}' {{"), "'volar;")
                .contains("[CompletionResult]::new('--design', '--design',"),
            "powershell {sub}"
        );
    }
}

/// The part of `text` after `start` up to the next `next`.
fn part<'a>(text: &'a str, start: &str, next: &str) -> &'a str {
    let at = text.find(start).unwrap_or_else(|| panic!("no {start:?}"));
    let rest = &text[at + start.len()..];
    &rest[..rest.find(next).unwrap_or(rest.len())]
}
