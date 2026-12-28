//! `volar completions`: clap_complete's script for a shell. T2623: for
//! PowerShell, whose script from clap_complete offers no values, a block that
//! offers those of an option with a list of them.

use std::fmt::Write as _;

use clap::Command;
use clap_complete::Shell;

/// The completion script of `cmd` (installed as `volar`) for `shell`.
#[must_use]
pub fn script(shell: Shell, mut cmd: Command) -> Vec<u8> {
    let mut out = Vec::new();
    clap_complete::generate(shell, &mut cmd, "volar", &mut out);
    if shell == Shell::PowerShell {
        let text = String::from_utf8(out).expect("clap_complete writes UTF-8");
        // One command has one completer, so the block goes into clap_complete's.
        let at = text
            .find("    $completions = @(switch ($command) {")
            .expect("clap_complete's completer looks its options up");
        return format!("{}{}{}", &text[..at], power_shell_values(&cmd), &text[at..]).into_bytes();
    }
    out
}

/// The lines that answer with an option's values when the word before the
/// one being typed is an option with a list of them (`volar stl --format `).
/// The word being typed is the last one, unless it is still empty.
fn power_shell_values(cmd: &Command) -> String {
    let mut out = String::from(
        "    $words = @($commandElements | ForEach-Object { $_.Extent.Text })
    if ($words.Count -gt 1 -and $wordToComplete -ne '' -and $words[-1] -eq $wordToComplete) {
        $words = @($words[0..($words.Count - 2)])
    }
    $values = @(switch (\"$($words[1]) $($words[-1])\") {
",
    );
    for sub in cmd.get_subcommands() {
        for a in sub
            .get_arguments()
            .filter(|a| a.get_action().takes_values())
        {
            let values = a.get_possible_values();
            let names = values.iter().filter(|v| !v.is_hide_set());
            let names: Vec<String> = names.map(|v| format!("'{}'", v.get_name())).collect();
            let short = a.get_short().map(|c| format!("-{c}"));
            let long = a.get_long().map(|l| format!("--{l}"));
            for option in short.into_iter().chain(long) {
                if !names.is_empty() {
                    let (sub, names) = (sub.get_name(), names.join(", "));
                    let _ = writeln!(out, "        '{sub} {option}' {{ {names}; break }}");
                }
            }
        }
    }
    out + "    })
    if ($values.Count -gt 0) {
        return $values | Where-Object { $_ -like \"$wordToComplete*\" } | ForEach-Object {
            [CompletionResult]::new($_, $_, [CompletionResultType]::ParameterValue, $_)
        }
    }

"
}
