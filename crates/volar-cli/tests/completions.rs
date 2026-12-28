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
        assert!(out.stdout == want, "{name}: not clap_complete's script");
        let text = String::from_utf8(out.stdout).unwrap();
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
