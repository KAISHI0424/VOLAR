//! `volar completions`: clap_complete's script for a shell. For PowerShell
//! (T2623) and Elvish (T3418), whose scripts from clap_complete offer no
//! values, a block that offers those of an option with a list of them.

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
    if shell == Shell::Elvish {
        out.extend(elvish_values(&cmd).into_bytes());
    }
    out
}

/// Each option of a subcommand that has a list of values: the subcommand and
/// the option as they are typed (`stl --format`), and the list.
fn completion_values(cmd: &Command) -> Vec<(String, Vec<String>)> {
    let mut all = Vec::new();
    for sub in cmd.get_subcommands() {
        for a in sub
            .get_arguments()
            .filter(|a| a.get_action().takes_values())
        {
            let values = a.get_possible_values();
            let names = values.iter().filter(|v| !v.is_hide_set());
            let names: Vec<String> = names.map(|v| v.get_name().to_string()).collect();
            let short = a.get_short().map(|c| format!("-{c}"));
            let long = a.get_long().map(|l| format!("--{l}"));
            for option in short.into_iter().chain(long) {
                if !names.is_empty() {
                    all.push((format!("{} {option}", sub.get_name()), names.clone()));
                }
            }
        }
    }
    all
}

/// Lines after clap_complete's script that put a completer before its own: it
/// answers with an option's values when the word before the one being typed is
/// an option with a list of them. Elvish calls a completer with every word of
/// the command, the last being the one typed (perhaps empty), and keeps those
/// of its answers that start as that does
/// (<https://elv.sh/ref/edit.html#completion-api>).
fn elvish_values(cmd: &Command) -> String {
    let mut out = String::from(
        "
var volar-options~ = $edit:completion:arg-completer[volar]
var volar-values = [
",
    );
    for (option, names) in completion_values(cmd) {
        let _ = writeln!(out, "    &'{option}'= [{}]", names.join(" "));
    }
    out + "]
set edit:completion:arg-completer[volar] = {|@words|
    var option = ''
    if (> (count $words) 2) {
        set option = $words[1]' '$words[-2]
    }
    if (has-key $volar-values $option) {
        all $volar-values[$option]
    } else {
        volar-options $@words
    }
}
"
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
    for (option, names) in completion_values(cmd) {
        let names: Vec<String> = names.iter().map(|v| format!("'{v}'")).collect();
        let names = names.join(", ");
        let _ = writeln!(out, "        '{option}' {{ {names}; break }}");
    }
    out + "    })
    if ($values.Count -gt 0) {
        return $values | Where-Object { $_ -like \"$wordToComplete*\" } | ForEach-Object {
            [CompletionResult]::new($_, $_, [CompletionResultType]::ParameterValue, $_)
        }
    }

"
}
