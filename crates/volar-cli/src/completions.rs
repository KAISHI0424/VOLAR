//! `volar completions`: clap_complete's script for a shell. For PowerShell
//! (T2623) and Elvish (T3418), whose scripts from clap_complete offer no
//! values, a block that offers those of an option with a list of them. For
//! every shell (T3432, T3629, T3634, T3639) lines that offer the controls,
//! design variables, surfaces and bodies of the model on the command line and
//! the run cases of its `.run` file, and the columns of a sweep's CSV (T3700)
//! or of a sweep file (T3716), which `volar __names` lists.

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
    if shell == Shell::Zsh {
        let text = String::from_utf8(out).expect("clap_complete writes UTF-8");
        return zsh_names(&cmd, &text).into_bytes();
    }
    if shell == Shell::Elvish {
        out.extend(elvish_values(&cmd).into_bytes());
    }
    if shell == Shell::Bash {
        out.extend(bash_names(&cmd).into_bytes());
    }
    if shell == Shell::Fish {
        out.extend(fish_names(&cmd).into_bytes());
    }
    out
}

/// The first word of a command line that asks for the names of a model
/// (T3432): `volar __names control= plane.avl`. It is the scripts' own, and in
/// no help.
pub const NAMES_COMMAND: &str = "__names";

/// What `volar __names` prints for the words after it: a line per name of the
/// `.avl` file, its `control`s or its `design` variables, each with the `=`
/// that `control=` asks for, the states of a damper's loop (`state=`, T3685,
/// whatever the file), a damper's `CONTROL:STATE=` (`damper=`, T3695) in two
/// steps by what is `typed` of it, the third word: the controls with a colon
/// each, then that control's twelve states; both after the variables of the state that `volar
/// grid` can `vary` (T3671; these alone for a file that is no model), or its
/// `surface`s and bodies (T3639); or the
/// number of each `case` of a `.run` file, or of the one beside an `.avl`
/// file, and for `cases` the word `all` too; or the output `column`s of a
/// sweep's CSV, or its `parameter`s (T3700), or what a condition on its rows
/// can name (`where=`, T3716); or the `output`s of a sweep file's
/// sensitivities, and for `outputs` those that follow the comma-separated ones
/// `typed` so far (T3716); or for `paths` the model paths of its
/// sensitivities in the same way, a step up to the next dot (T3923). `None`
/// for other words, or a file
/// that can't be read: a shell then offers nothing.
#[must_use]
pub fn names(words: &[std::ffi::OsString]) -> Option<String> {
    let (kind, file, typed) = match words {
        [kind, file] => (kind, file, ""),
        [kind, file, typed] => (kind, file, typed.to_str()?),
        _ => return None,
    };
    let kind = kind.to_str()?;
    let (kind, end) = match kind.strip_suffix('=') {
        Some(kind) => (kind, "="),
        None => (kind, ""),
    };
    let path = std::path::Path::new(file);
    if let ("case" | "cases", "") = (kind, end) {
        return case_numbers(path, kind == "cases");
    }
    if let ("column", _) | ("parameter", "") | ("where", "=") = (kind, end) {
        return csv_columns(path, kind, end);
    }
    if let ("output" | "outputs", "") = (kind, end) {
        return sweep_outputs(path, (kind == "outputs").then_some(typed));
    }
    if let ("paths", "") = (kind, end) {
        return sweep_paths(path, typed);
    }
    let states = &volar_dyn::response::CSV_HEADER[1..];
    if (kind, end) == ("state", "=") {
        return Some(states.iter().map(|n| format!("{n}=\n")).collect());
    }
    let model = || {
        let bytes = std::fs::read(path).ok()?;
        let dir = path.parent().unwrap_or(std::path::Path::new(""));
        volar_geom::input::load_avl_bytes(&bytes, dir).ok()
    };
    if (kind, end) == ("vary", "=") {
        let model = model();
        let (controls, designs) =
            (model.as_ref()).map_or((vec![], vec![]), |m| (m.control_names(), m.design_names()));
        let mut names = crate::grid_table::STATE_VARIABLES.to_vec();
        for name in controls.into_iter().chain(designs) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        return Some(names.iter().map(|n| format!("{n}=\n")).collect());
    }
    let model = model()?;
    if (kind, end) == ("damper", "=") {
        let controls = model.control_names();
        let chosen = typed
            .rsplit_once(':')
            .filter(|(name, _)| controls.contains(name));
        return Some(match chosen {
            Some((name, _)) => states.iter().map(|s| format!("{name}:{s}=\n")).collect(),
            None => controls.iter().map(|n| format!("{n}:\n")).collect(),
        });
    }
    let names = match kind {
        "control" => model.control_names(),
        "design" => model.design_names(),
        "surface" if end.is_empty() => {
            let surfaces = model.surfaces.iter().map(|s| &s.name);
            let named = surfaces.chain(model.bodies.iter().map(|b| &b.name));
            let mut names: Vec<&str> = Vec::new();
            for name in named.map(|n| n.trim()).filter(|n| !n.is_empty()) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            names
        }
        _ => return None,
    };
    Some(names.iter().map(|n| format!("{n}{end}\n")).collect())
}

/// A list with commas that is being `typed`: all up to its last comma, the
/// names there, and the one after it.
fn list_so_far(typed: &str) -> (&str, Vec<&str>, &str) {
    match typed.rsplit_once(',') {
        Some((had, last)) => (&typed[..=had.len()], had.split(',').collect(), last),
        None => ("", vec![], typed),
    }
}

/// What can follow in the list of model paths `typed` after `volar sweep FILE
/// --sensitivities` (T3923), a line each after what the list already has: of
/// each path up to the next dot after those typed (`WING.`, then
/// `WING.section2.`, then `WING.section2.chord`), and as the whole list `all`
/// and `shape`. A path that the list has, or that holds a comma, is left out.
fn sweep_paths(file: &std::path::Path, typed: &str) -> Option<String> {
    use volar_aero::sweep::{ALL_PATHS, SHAPE_PATHS, base_sensitivity_paths};
    let (head, had, last) = list_so_far(typed);
    let level = &last[..last.rfind('.').map_or(0, |at| at + 1)];
    let paths = base_sensitivity_paths(file).ok()?;
    let mut steps: Vec<&str> = Vec::new();
    if typed.len() == last.len() && level.is_empty() {
        steps.extend([ALL_PATHS, SHAPE_PATHS]);
    }
    for path in &paths {
        if path.contains(',') || had.contains(&path.as_str()) {
            continue;
        }
        let Some(rest) = path.strip_prefix(level) else {
            continue;
        };
        let end = rest.find('.').map_or(path.len(), |at| level.len() + at + 1);
        if !steps.contains(&&path[..end]) {
            steps.push(&path[..end]);
        }
    }
    Some(steps.iter().map(|s| format!("{head}{s}\n")).collect())
}

/// The columns of the derivatives that `volar sweep FILE --sensitivities`
/// prints, a line each. With `typed`, a list with commas, each after the names
/// that the list already has, which are not offered again; a name that holds a
/// comma itself can't stand in one.
fn sweep_outputs(file: &std::path::Path, typed: Option<&str>) -> Option<String> {
    let axes = volar_aero::exec::AxisOptions::default();
    let (columns, _) = volar_aero::sweep::base_sensitivities(file, &[], None, axes, true).ok()?;
    let Some(typed) = typed else {
        return Some(columns.iter().map(|n| format!("{n}\n")).collect());
    };
    let (head, had, _) = list_so_far(typed);
    let more = columns
        .iter()
        .filter(|n| !n.contains(',') && !had.contains(&n.as_str()));
    Some(more.map(|n| format!("{head}{n}\n")).collect())
}

/// The output columns of the CSV of a sweep or a grid (`kind` `column`), its
/// `parameter`s, or for `where` both and `row`, a line each with `end` after
/// the name. Its first line is read alone, and no more than a megabyte of it.
fn csv_columns(file: &std::path::Path, kind: &str, end: &str) -> Option<String> {
    use std::io::{BufRead as _, Read as _};
    let mut header = Vec::new();
    let file = std::fs::File::open(file).ok()?;
    let mut start = std::io::BufReader::new(file).take(1 << 20);
    start.read_until(b'\n', &mut header).ok()?;
    let table = volar_aero::sweep::read_sweep_file_csv(std::str::from_utf8(&header).ok()?).ok()?;
    let names = match kind {
        "parameter" => table.parameters,
        "where" => [table.parameters, table.outputs, vec!["row".to_string()]].concat(),
        _ => table.outputs,
    };
    Some(names.iter().map(|n| format!("{n}{end}\n")).collect())
}

/// The run cases that `file` has, or for another file than a `.run` file the
/// one beside it, a line each; `all` after them where that may be asked for.
fn case_numbers(file: &std::path::Path, all: bool) -> Option<String> {
    let run = match file.extension() {
        Some(e) if e == "run" => file.to_path_buf(),
        _ => volar_io::case::companion_path(file, "run"),
    };
    let headers = volar_io::run::read::case_headers(&std::fs::read(run).ok()?, false);
    let cases: std::collections::BTreeSet<usize> = headers.iter().map(|&(n, _)| n).collect();
    let mut out: String = cases.iter().map(|n| format!("{n}\n")).collect();
    if all && !out.is_empty() {
        out.push_str("all\n");
    }
    Some(out)
}

/// Each option of a subcommand that takes the name of a control, a design
/// variable, a variable of a grid (T3671), a state of a loop (T3685), a
/// damper (T3695), a surface, a run case (T3639; but `compare`'s, whose files
/// are no models), a column of a sweep's CSV (T3700, T3716) or an output of a
/// sweep file (T3716), or its model's paths (T3923): the subcommand, the option without its dashes, and what
/// `volar __names` is to list for it.
fn model_names(cmd: &Command) -> Vec<(String, String, &'static str)> {
    let mut all = Vec::new();
    for sub in cmd.get_subcommands() {
        for a in sub.get_arguments() {
            let (Some(long), Some([value])) = (a.get_long(), a.get_value_names()) else {
                continue;
            };
            let kind = match (long, value.contains('=') && !value.contains('[')) {
                ("control", true) => "control=",
                ("control", false) | ("cm-zero" | "roll-zero" | "yaw-zero", _) => "control",
                ("design", _) => "design=",
                ("vary", _) => "vary=",
                ("loop", _) => "state=",
                ("damper", _) => "damper=",
                ("skip", _) if sub.get_name() == "stl" => "surface",
                ("first", _) if sub.get_name() == "sweep" => "column=",
                ("best", _) if sub.get_name() == "sweep" => "column",
                ("per", _) if sub.get_name() == "sweep" => "parameter",
                ("where", _) if sub.get_name() == "sweep" => "where=",
                ("sort", _) if sub.get_name() == "sweep" => "output",
                ("columns", _) if sub.get_name() == "sweep" => "outputs",
                ("sensitivities", _) if sub.get_name() == "sweep" => "paths",
                ("case", _) if sub.get_name() == "compare" => continue,
                ("case", _) if value.contains("all") => "cases",
                ("case", _) => "case",
                _ => continue,
            };
            all.push((sub.get_name().to_string(), long.to_string(), kind));
        }
    }
    all
}

/// Lines after clap_complete's script that put a completer before its own: it
/// answers with the model's names after an option that takes one, when an
/// `.avl` file is on the line (for a sweep's columns, its `.csv` or `.toml`). bash splits
/// `--cm-zero=ele` into three words, and at each colon too: `head` is what a
/// damper's or a column's word has before the one being typed. A name goes in quoted, and is never run through the shell.
fn bash_names(cmd: &Command) -> String {
    let mut options: Vec<(&str, Vec<String>)> = Vec::new();
    let all = model_names(cmd);
    for (sub, long, kind) in &all {
        let option = format!("{sub}' '--{long}");
        match options.iter_mut().find(|(k, _)| k == kind) {
            Some((_, of)) => of.push(option),
            None => options.push((kind, vec![option])),
        }
    }
    let mut cases = String::new();
    for (kind, of) in options {
        let _ = writeln!(cases, "        {}) kind='{kind}' ;;", of.join(" | "));
    }
    format!(
        r#"
_volar_names() {{
    local cur="$2" kind="" file="" run="" csv="" toml="" head="" word name at=$((COMP_CWORD - 1))
    if [[ "${{COMP_WORDS[COMP_CWORD]}}" == ":" ]]; then
        cur=""
        head="${{COMP_WORDS[at]}}:"
        at=$((at - 1))
    fi
    while [[ "$at" -gt 2 && "${{COMP_WORDS[at]}}" == ":" ]]; do
        head="${{COMP_WORDS[at - 1]}}:$head"
        at=$((at - 2))
    done
    if [[ -n "$head" ]]; then
        [[ "${{COMP_WORDS[at]}}" == "=" ]] && at=$((at - 1))
    elif [[ "${{COMP_WORDS[COMP_CWORD]}}" == "=" ]]; then
        cur=""
    elif [[ "${{COMP_WORDS[at]}}" == "=" ]]; then
        at=$((at - 1))
    fi
    case "${{COMP_WORDS[1]}} ${{COMP_WORDS[at]}}" in
{cases}    esac
    for word in "${{COMP_WORDS[@]:2}}"; do
        case "$word" in
            \"*\" | \'*\') word="${{word:1:${{#word}}-2}}" ;;
            *) word="${{word//\\/}}" ;;
        esac
        [[ "$word" == "~/"* ]] && word="$HOME/${{word:2}}"
        [[ "$word" == *.avl ]] && file="$word"
        [[ "$word" == *.run ]] && run="$word"
        [[ "$word" == *.csv ]] && csv="$word"
        [[ "$word" == *.toml ]] && toml="$word"
    done
    [[ "$kind" == case* && -n "$run" ]] && file="$run"
    case "$kind" in
        column* | parameter | where=) file="$csv" ;;
        output* | paths) file="$toml" ;;
        damper=) ;;
        *) [[ -n "$head" ]] && kind="" ;;
    esac
    if [[ -z "$kind" || -z "$file" ]]; then
        _volar "$@"
        return
    fi
    COMPREPLY=()
    cur="${{cur//\\/}}"
    cur="${{cur#[\"\']}}"
    head="${{head//\\/}}"
    while IFS= read -r name; do
        [[ "$name" == "$head"* ]] || continue
        name="${{name#"$head"}}"
        [[ "$name" == "$cur"* ]] || continue
        # Inside a quote that was opened the name goes in as it is.
        [[ "${{COMP_WORDS[COMP_CWORD]}}" == [\"\']* ]] || name="$(printf '%q' "$name")"
        COMPREPLY+=("$name")
    done < <("$1" {NAMES_COMMAND} "$kind" "$file" "$head$cur" 2>/dev/null)
    [[ "$kind" == *= || "$kind${{COMPREPLY[0]}}" == paths*. ]] && compopt -o nospace 2>/dev/null
    return 0
}}
if [[ "${{BASH_VERSINFO[0]}}" -eq 4 && "${{BASH_VERSINFO[1]}}" -ge 4 || "${{BASH_VERSINFO[0]}}" -gt 4 ]]; then
    complete -F _volar_names -o nosort -o bashdefault -o default volar
else
    complete -F _volar_names -o bashdefault -o default volar
fi
"#
    )
}

/// Lines after clap_complete's script that offer the model's names after an
/// option that takes one, when an `.avl` file is on the line, or a sweep's
/// columns when its `.csv` or `.toml` is. fish quotes what
/// it puts in itself, and leaves no space after a `=` or a `:`.
fn fish_names(cmd: &Command) -> String {
    let mut out = format!(
        "
function __fish_volar_names
    set -l words (string replace -r -- '^--(run|summary)=' '' (commandline -opc))
    set -l file (string match -- '*.avl' $words)
    string match -q -- 'case*' $argv; and set -p file (string match -- '*.run' $words)
    string match -qr -- '^(column|parameter|where)' $argv; and set file (string match -- '*.csv' $words)
    string match -qr -- '^(output|paths)' $argv; and set file (string match -- '*.toml' $words)
    set -l typed (string replace -r -- '^--[a-z-]+=' '' (commandline -ct))
    set -q file[1]; and command volar {NAMES_COMMAND} $argv $file[1] \"$typed\" 2>/dev/null
end
"
    );
    for (sub, long, kind) in model_names(cmd) {
        let _ = writeln!(
            out,
            "complete -c volar -n \"__fish_volar_using_subcommand {sub}\" -l {long} -x -a \"(__fish_volar_names {kind})\""
        );
    }
    out
}

/// An option's line of clap_complete's script for zsh, a `:` in the name of its
/// value (`FROM:TO:COUNT`) with a `\` before it: zsh took what stands after the
/// first one for a function to call (T3671).
fn escaped_value(line: &str) -> String {
    let (Some(start), Some(end)) = (line.rfind("]:"), line.rfind(":_")) else {
        return line.to_string();
    };
    if end < start + 2 || !line.contains("--") {
        return line.to_string();
    }
    let name = line[start + 2..end].replace(':', "\\:");
    format!("{}{name}{}", &line[..start + 2], &line[end..])
}

/// clap_complete's script for zsh with `_volar_names` in the place of the files
/// that it offers for a control or a design variable (T3629). zsh's
/// `_arguments` has split `--cm-zero=ele` when it calls that function, with
/// what `compadd` needs before the function's own argument, and `words` holds
/// the line's words from the subcommand on, as they were typed.
fn zsh_names(cmd: &Command, script: &str) -> String {
    let names = model_names(cmd);
    let end = script
        .find("\nif [ \"$funcstack[1]\" = \"_volar\" ]; then")
        .expect("clap_complete's script ends with its first call");
    let mut sub = "";
    let mut offered = 0;
    let mut out = String::new();
    let options: String = (script[..end].split_inclusive('\n'))
        .map(escaped_value)
        .collect();
    for line in options.split_inclusive('\n') {
        let bare = line.trim_end();
        if let Some(name) = bare.strip_prefix('(').and_then(|l| l.strip_suffix(')')) {
            sub = name;
        }
        let option = |(of, long, _): &&(String, String, &str)| {
            of == sub && bare.contains(&format!("--{long}=["))
        };
        match (names.iter().find(option), line.strip_suffix(ZSH_DEFAULT)) {
            (Some((_, _, kind)), Some(head)) => {
                offered += 1;
                let _ = writeln!(out, "{head}:_volar_names {kind}' \\");
            }
            _ => out.push_str(line),
        }
    }
    assert_eq!(
        offered,
        names.len(),
        "an option clap_complete writes otherwise"
    );
    let function = format!(
        r#"
(( $+functions[_volar_names] )) ||
_volar_names() {{
    local kind="${{@[-1]}}" file="" run="" csv="" toml="" word
    local -a names
    for word in "${{(@)words[2,-1]}}"; do
        word="${{${{${{(Q)word}}#--run=}}#--summary=}}"
        [[ "$word" == "~/"* ]] && word="$HOME/${{word#??}}"
        [[ "$word" == *.avl ]] && file="$word"
        [[ "$word" == *.run ]] && run="$word"
        [[ "$word" == *.csv ]] && csv="$word"
        [[ "$word" == *.toml ]] && toml="$word"
    done
    [[ "$kind" == case* && -n "$run" ]] && file="$run"
    [[ "$kind" == (column*|parameter|where=) ]] && file="$csv"
    [[ "$kind" == (output*|paths) ]] && file="$toml"
    if [[ -z "$file" ]]; then
        _default "${{@[1,-2]}}"
        return
    fi
    names=(${{(f)"$(command volar {NAMES_COMMAND} "$kind" "$file" "${{(Q)PREFIX}}" 2>/dev/null)"}})
    if [[ "$kind" == *= ]]; then
        compadd "${{@[1,-2]}}" -S "" -a names
    elif [[ "$kind" == paths ]]; then
        local -a steps=(${{(M)names:#*.}})
        names=(${{names:#*.}})
        compadd "${{@[1,-2]}}" -S "" -a steps
        compadd "${{@[1,-2]}}" -a names
    else
        compadd "${{@[1,-2]}}" -a names
    fi
}}
"#
    );
    out + &function + &script[end..]
}

/// How clap_complete's script for zsh ends the line of an option whose value
/// is any text.
const ZSH_DEFAULT: &str = ":_default' \\\n";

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
/// (<https://elv.sh/ref/edit.html#completion-api>). After an option that takes
/// a control or a design variable it answers with the model's (T3634).
/// clap_complete's completer knows no words but the subcommands, and fails
/// after a file, so it is asked without the words in between.
fn elvish_values(cmd: &Command) -> String {
    let mut out = String::from(
        "
use str
var volar-options~ = $edit:completion:arg-completer[volar]
var volar-values = [
",
    );
    for (option, names) in completion_values(cmd) {
        let _ = writeln!(out, "    &'{option}'= [{}]", names.join(" "));
    }
    out.push_str("]\nvar volar-kinds = [\n");
    for (sub, long, kind) in model_names(cmd) {
        let _ = writeln!(out, "    &'{sub} --{long}'='{kind}'");
    }
    out + "]
set edit:completion:arg-completer[volar] = {|@words|
    var option = ''
    var file = ''
    var run = ''
    var csv = ''
    var toml = ''
    if (> (count $words) 2) {
        set option = $words[1]' '$words[-2]
        for word $words[2..] {
            if (str:has-suffix $word .avl) {
                set file = $word
            } elif (str:has-suffix $word .run) {
                set run = (str:trim-prefix $word '--run=')
            } elif (str:has-suffix $word .csv) {
                set csv = (str:trim-prefix $word '--summary=')
            } elif (str:has-suffix $word .toml) {
                set toml = $word
            }
        }
        if (and (not-eq $run '') (has-key $volar-kinds $option) (str:has-prefix $volar-kinds[$option] case)) {
            set file = $run
        }
        if (and (has-key $volar-kinds $option) (has-value [column= column parameter where=] $volar-kinds[$option])) {
            set file = $csv
        }
        if (and (has-key $volar-kinds $option) (has-value [output outputs paths] $volar-kinds[$option])) {
            set file = $toml
        }
    }
    if (has-key $volar-values $option) {
        all $volar-values[$option]
    } elif (and (has-key $volar-kinds $option) (not-eq $file '')) {
        try { e:volar "
        + NAMES_COMMAND
        + " $volar-kinds[$option] $file $words[-1] | from-lines } catch { }
    } elif (and (> (count $words) 3) (not-eq $words[1] help)) {
        volar-options volar $words[1] $words[-1]
    } else {
        volar-options $@words
    }
}
"
}

/// The lines that answer with an option's values when the word before the
/// one being typed is an option with a list of them (`volar stl --format `).
/// The word being typed is the last one, unless it is still empty; PowerShell may
/// give it with both quotes when only the first is typed, so they are compared
/// without.
fn power_shell_values(cmd: &Command) -> String {
    let mut out = String::from(
        "    $words = @($commandElements | ForEach-Object { $_.Extent.Text })
    $quotes = [char[]]@(39, 34)
    $bare = $wordToComplete.Trim($quotes)
    if ($words.Count -gt 1 -and
        ($words[-1].Trim($quotes) -eq $bare -or ($bare -ne '' -and $commandElements[-1].Value -eq $bare))) {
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
        return $values | Where-Object { $_ -like \"$bare*\" } | ForEach-Object {
            [CompletionResult]::new($_, $_, [CompletionResultType]::ParameterValue, $_)
        }
    }
" + &power_shell_names(cmd)
}

/// The lines after [`power_shell_values`]' that answer with the model's names
/// when the word before the one being typed is an option that takes one and an
/// `.avl` file is on the line (T3629), or a sweep's columns when its `.csv` is
/// (T3700) or its `.toml` (T3716). A name with other characters goes in quoted, but one that a value is
/// to follow with a backtick before each: a quote's end would end the word.
/// After a file clap_complete's completer
/// knows no subcommand and offers nothing: for an option it gets the
/// subcommand alone.
fn power_shell_names(cmd: &Command) -> String {
    let mut out =
        String::from("    $kind = switch -CaseSensitive (\"$($words[1]) $($words[-1])\") {\n");
    for (sub, long, kind) in model_names(cmd) {
        let _ = writeln!(out, "        '{sub} --{long}' {{ '{kind}' }}");
    }
    let _ = write!(
        out,
        "    }}
    $texts = @($commandElements | ForEach-Object {{ if ($_.Value) {{ $_.Value }} else {{ $_.Extent.Text }} }})
    $file = $texts | Where-Object {{ $_ -like '*.avl' }} | Select-Object -Last 1
    if ($kind -like 'case*') {{
        $run = $texts -replace '^--run=', '' | Where-Object {{ $_ -like '*.run' }} | Select-Object -Last 1
        if ($run) {{ $file = $run }}
    }}
    if ($kind -match '^(column|parameter|where)') {{
        $file = $texts -replace '^--summary=', '' | Where-Object {{ $_ -like '*.csv' }} | Select-Object -Last 1
    }}
    if ($kind -match '^(output|paths)') {{
        $file = $texts | Where-Object {{ $_ -like '*.toml' }} | Select-Object -Last 1
    }}
    if ($kind -and $file) {{
        $file = $file -replace '^~(?=[/\\\\])', $HOME
        $typed = $bare -replace '`(.)', '$1'
        return & volar {NAMES_COMMAND} $kind $file $typed 2>$null |
            Where-Object {{ $_.StartsWith($typed, [StringComparison]::OrdinalIgnoreCase) }} | ForEach-Object {{
                $text = if ($_ -match '^[\\w=:.-]+$') {{ $_ }}
                elseif ($_ -match '[=:.]$') {{ $_ -replace '([^\\w=:./-])', '`$1' }}
                else {{ \"'\" + ($_ -replace \"'\", \"''\") + \"'\" }}
                [CompletionResult]::new($text, $_, [CompletionResultType]::ParameterValue, $_)
            }}
    }}
    if ($wordToComplete -like '-*' -and $words.Count -gt 2 -and $words[1] -ne 'help') {{
        $command = \"volar;$($words[1])\"
    }}

"
    );
    out
}
