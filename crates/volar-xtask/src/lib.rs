//! Build helper for VOLAR (task T132): writes the shell completions and man
//! pages of the `volar` program from its argument definitions
//! ([`volar_cli::cli::Cli`]), so they always match the program.
//!
//! Run `cargo run -p volar-xtask -- assets <dir>` to write them to `<dir>`,
//! or `cargo run -p volar-xtask -- man <dir>` for the man pages only (the
//! snapshot test's `crates/volar-xtask/tests/data/man` is refreshed so).

use std::io;
use std::path::{Path, PathBuf};

use clap::CommandFactory;
use clap_complete::Shell;
use volar_cli::cli::Cli;

/// The shells completions are written for.
pub const SHELLS: [Shell; 4] = [Shell::Bash, Shell::Zsh, Shell::Fish, Shell::PowerShell];

/// The `volar` command as clap builds it.
pub fn command() -> clap::Command {
    Cli::command()
}

/// The completion script of `volar` for `shell`.
pub fn completion(shell: Shell) -> Vec<u8> {
    completion_of(command(), shell)
}

/// The completion script of `cmd` (installed as `volar`) for `shell`.
pub fn completion_of(cmd: clap::Command, shell: Shell) -> Vec<u8> {
    volar_cli::completions::script(shell, cmd)
}

/// `--help`, `--version` and their short forms, which every subcommand
/// has and the option lists below leave out.
const COMMON: [&str; 4] = ["-h", "--help", "-V", "--version"];

/// The option (`-q`, `--quiet`) that `text` starts with, as far as its
/// name goes; empty when it starts with none.
fn option_word(text: &str) -> String {
    let name = |c: &char| c.is_ascii_alphanumeric() || *c == '-' || *c == '_';
    if text.starts_with('-') {
        text.chars().take_while(name).collect()
    } else {
        String::new()
    }
}

/// Every subcommand of `cmd` with its options, in clap's order (task
/// T382): `(name, options)`, each option with its dashes, a short one
/// (task T1571) before the long one of the same argument, `--help` and
/// `--version` left out. The tests read the command line from here instead
/// of a hand-written list.
pub fn subcommands_of(cmd: &clap::Command) -> Vec<(String, Vec<String>)> {
    cmd.get_subcommands()
        .map(|s| {
            let options = s
                .get_arguments()
                .flat_map(|a| {
                    let short = a.get_short().map(|c| format!("-{c}"));
                    let long = a.get_long().map(|l| format!("--{l}"));
                    short.into_iter().chain(long)
                })
                .filter(|o| !COMMON.contains(&o.as_str()))
                .collect();
            (s.get_name().to_string(), options)
        })
        .collect()
}

/// The subcommands the table at the top of a command-line page
/// (`docs/cli.md`) leaves out, and the rows it holds for no subcommand of
/// `cmd` (task T1290), each in its order: a subcommand added without
/// regenerating the page is named, not only a diff. Hidden subcommands
/// and `help` have no row.
pub fn subcommand_rows_missing(page: &str, cmd: &clap::Command) -> (Vec<String>, Vec<String>) {
    let rows: Vec<String> = page
        .lines()
        .filter_map(|l| l.strip_prefix("| [`volar "))
        .filter_map(|l| l.split('`').next())
        .map(str::to_string)
        .collect();
    let names: Vec<String> = cmd
        .get_subcommands()
        .filter(|s| s.get_name() != "help" && !s.is_hide_set())
        .map(|s| s.get_name().to_string())
        .collect();
    let missing = names
        .iter()
        .filter(|n| !rows.contains(n))
        .cloned()
        .collect();
    let extra = rows
        .iter()
        .filter(|r| !names.contains(r))
        .cloned()
        .collect();
    (missing, extra)
}

/// Where a command-line page (`docs/cli.md`) and a command-line snapshot
/// ([`command_line_of`]'s text, `tests/data/command-line.txt`) disagree
/// on a subcommand's options (task T1295; the short ones too, T1571), one
/// line each, in the snapshot's order: `volar <sub>: --<long> only in the
/// snapshot`, `... only on the page`, or `volar <sub>: no section on the
/// page`. Empty when they agree. The page's options are the names in the
/// first cell of each section's option table.
pub fn option_differences(page: &str, command_line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in command_line.lines() {
        let mut words = line.split_whitespace();
        let Some(name) = words.next() else { continue };
        let snap: Vec<&str> = words.collect();
        let head = format!("\n## `volar {name}`\n");
        let Some(start) = page.find(&head) else {
            out.push(format!("volar {name}: no section on the page"));
            continue;
        };
        let rest = &page[start + head.len()..];
        let section = &rest[..rest.find("\n## ").unwrap_or(rest.len())];
        let listed: Vec<&str> = section
            .lines()
            .skip_while(|l| !l.starts_with("| Option |"))
            .skip(2)
            .take_while(|l| l.starts_with('|'))
            .filter_map(|l| l.split('|').nth(1))
            .flat_map(|cell| cell.split('`'))
            .filter(|w| w.starts_with('-'))
            .collect();
        for option in &snap {
            if !listed.contains(option) {
                out.push(format!("volar {name}: {option} only in the snapshot"));
            }
        }
        for option in &listed {
            if !snap.contains(option) {
                out.push(format!("volar {name}: {option} only on the page"));
            }
        }
    }
    out
}

/// One option as a page prints it: what [`word_differences`] compares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionWords {
    /// The option's names as the page lists them, such as `-o, --output`.
    pub names: String,
    /// Its value's name with its brackets, or the values it takes
    /// (`x, along`); empty for a flag.
    pub value: String,
    /// The default value, empty without one.
    pub default: String,
    /// What the option does.
    pub meaning: String,
}

/// The words of each option in `docs/cli.md`'s section of the subcommand
/// `name` (task T2622), in the page's order; `None` without such a section.
pub fn page_option_words(page: &str, name: &str) -> Option<Vec<OptionWords>> {
    let head = format!("\n## `volar {name}`\n");
    let rest = &page[page.find(&head)? + head.len()..];
    let section = &rest[..rest.find("\n## ").unwrap_or(rest.len())];
    let rows = section
        .lines()
        .skip_while(|l| !l.starts_with("| Option |"))
        .skip(2)
        .take_while(|l| l.starts_with('|'));
    let read = |row: &str| {
        // A bar inside a cell is written `\|`.
        let row = row.replace("\\|", "\0");
        let mut cells = row
            .trim_matches('|')
            .splitn(4, '|')
            .map(|c| c.trim().replace('\0', "|"));
        let mut next = || cells.next().unwrap_or_default();
        let (names, value, default) = (next(), next(), next());
        OptionWords {
            names: names.replace('`', ""),
            value: value.trim_matches('`').into(),
            default: default.trim_matches('`').into(),
            meaning: next(),
        }
    };
    Some(rows.map(read).collect())
}

/// The words of each option on a subcommand's man page (`volar-<sub>.1`, as
/// [`man_pages`] writes it; task T2622), in its order, `--help` and
/// `--version` left out. A listed set of values stands for the value's name,
/// as on `docs/cli.md`.
pub fn man_option_words(man: &str) -> Vec<OptionWords> {
    let plain = |s: &str| {
        s.replace("\\-", "-")
            .replace("\\*(Aq", "'")
            .replace("\\\\", "\\")
    };
    let mut out = Vec::new();
    let options = man.split_once("\n.SH OPTIONS\n").map_or("", |(_, o)| o);
    let options = options.split("\n.SH ").next().unwrap_or_default();
    // Each entry starts with `.TP`; the options are those that start in bold.
    for entry in format!("\n{options}").split("\n.TP\n").skip(1) {
        let (head, body) = entry.split_once('\n').unwrap_or((entry, ""));
        if !head.starts_with("\\fB") {
            continue;
        }
        let (names, rest) = match head.split_once(" \\fI") {
            Some((names, rest)) => (names, rest),
            None => (head, ""),
        };
        let names = plain(names).replace("\\fB", "").replace("\\fR", "");
        if COMMON.iter().any(|c| names.split(", ").any(|n| n == *c)) {
            continue;
        }
        let (value, default) = rest.split_once("\\fR").unwrap_or((rest, ""));
        let default = default
            .trim()
            .strip_prefix("[default: ")
            .and_then(|d| d.strip_suffix(']'))
            .unwrap_or_default();
        let (meaning, values) = match body.split_once("\n.br\n\n.br\n\\fIPossible values:\\fR\n") {
            Some((meaning, values)) => (meaning, values),
            None => (body, ""),
        };
        let values: Vec<String> = values
            .split(".IP \\(bu 2\n")
            .skip(1)
            .filter_map(|v| v.lines().next())
            .map(plain)
            .collect();
        out.push(OptionWords {
            names,
            value: if values.is_empty() {
                plain(value)
            } else {
                values.join(", ")
            },
            default: plain(default),
            meaning: plain(meaning.trim_end()).replace('\n', " "),
        });
    }
    out
}

/// Where two pages say an option of `volar <sub>` in other words (task
/// T2622): one line per word that differs, `volar <sub> <names>: <value,
/// default or meaning> "<a>" on the page, "<b>" on the man page`. Options
/// that only one of them has are [`option_differences`]' to name.
pub fn word_differences(sub: &str, page: &[OptionWords], man: &[OptionWords]) -> Vec<String> {
    let mut out = Vec::new();
    let long = |o: &OptionWords| o.names.rsplit(", ").next().map(str::to_string);
    for a in page {
        let Some(b) = man.iter().find(|b| long(b) == long(a)) else {
            continue;
        };
        for (what, a_word, b_word) in [
            ("names", &a.names, &b.names),
            ("value", &a.value, &b.value),
            ("default", &a.default, &b.default),
            ("meaning", &a.meaning, &b.meaning),
        ] {
            if a_word != b_word {
                out.push(format!(
                    "volar {sub} {}: {what} \"{a_word}\" on the page, \"{b_word}\" on the man page",
                    a.names
                ));
            }
        }
    }
    out
}

/// The options a subcommand's man page (`volar-<sub>.1`, as
/// [`man_pages`] writes it) defines, in its order (task T1569; the short
/// ones too, T1571): the names at the start of the lines that start an
/// option's entry (`\fB\-q\fR, \fB\-\-quiet\fR`), `--help` and
/// `--version` left out, so the page can be checked against `docs/cli.md`
/// with [`option_differences`].
pub fn man_page_options(man: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in man.lines().filter(|l| l.starts_with("\\fB")) {
        // The usage line lists every option in brackets: skip it.
        if line.starts_with("\\fBvolar") {
            continue;
        }
        let line = line
            .replace("\\-", "-")
            .replace("\\fB", " ")
            .replace("\\fR", " ");
        for word in line
            .split([' ', ','])
            .filter(|w| !w.is_empty())
            .take_while(|w| w.starts_with('-'))
        {
            let name = option_word(word);
            if !COMMON.contains(&name.as_str()) && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// The options a completion script ([`completion_of`]) offers for
/// subcommand `name`, in its order, `--help` and `--version` left out
/// (task T1570; the short ones too, T1571); `None` when the script has no
/// block for it.
pub fn completion_options(script: &str, shell: Shell, name: &str) -> Option<Vec<String>> {
    let lines: Vec<&str> = script.lines().collect();
    let mut out: Vec<String> = Vec::new();
    match shell {
        Shell::Bash => {
            let key = format!("volar__subcmd__{})", name.replace('-', "__subcmd__"));
            let at = lines.iter().position(|l| l.trim() == key)?;
            let opts = lines[at..].iter().find_map(|l| {
                l.trim()
                    .strip_prefix("opts=\"")
                    .and_then(|o| o.strip_suffix('"'))
            })?;
            out.extend(opts.split_whitespace().map(option_word));
        }
        Shell::Zsh => {
            let key = format!("({name})");
            let at = lines.iter().position(|l| l.trim() == key)?;
            for l in lines[at + 1..].iter().take_while(|l| l.trim() != ";;") {
                let Some(spec) = l.strip_prefix('\'') else {
                    continue;
                };
                // `(--write)*--check=[...`: the options it excludes, and
                // the star of one that repeats.
                let spec = match spec.strip_prefix('(') {
                    Some(s) => s.split_once(')').map_or("", |(_, rest)| rest),
                    None => spec,
                };
                out.push(option_word(spec.trim_start_matches('*')));
            }
        }
        Shell::Fish => {
            let key = format!("-n \"__fish_volar_using_subcommand {name}\"");
            let mine: Vec<&&str> = lines.iter().filter(|l| l.contains(&key)).collect();
            if mine.is_empty() {
                return None;
            }
            for l in mine {
                // The options stand before the help text (-d '...').
                let head = &l[..l.find(" -d ").unwrap_or(l.len())];
                let mut words = head.split_whitespace();
                while let Some(w) = words.next() {
                    let dashes = match w {
                        "-s" => "-",
                        "-l" => "--",
                        _ => continue,
                    };
                    let name = words.next().unwrap_or_default();
                    out.push(option_word(&format!("{dashes}{name}")));
                }
            }
        }
        Shell::PowerShell => {
            let key = format!("'volar;{name}' {{");
            let at = lines.iter().position(|l| l.trim() == key)?;
            for l in lines[at + 1..]
                .iter()
                .take_while(|l| !l.trim().starts_with("break"))
            {
                if let Some(o) = l.trim().strip_prefix("[CompletionResult]::new('") {
                    out.push(option_word(o));
                }
            }
        }
        _ => return None,
    }
    out.retain(|o| !o.is_empty() && !COMMON.contains(&o.as_str()));
    out.dedup();
    Some(out)
}

/// Where a completion script for `shell` and `cmd`'s options
/// ([`subcommands_of`]) disagree (task T1570), one line each:
/// `<shell>: volar <sub>: --<long> not offered`, `... --<long> offered but
/// not an option`, or `<shell>: volar <sub>: no block`. Empty when they
/// agree.
pub fn completion_differences(script: &str, shell: Shell, cmd: &clap::Command) -> Vec<String> {
    let mut out = Vec::new();
    for (name, options) in subcommands_of(cmd) {
        if name == "help" {
            continue;
        }
        let Some(offered) = completion_options(script, shell, &name) else {
            out.push(format!("{shell}: volar {name}: no block"));
            continue;
        };
        for o in &options {
            if !offered.contains(o) {
                out.push(format!("{shell}: volar {name}: {o} not offered"));
            }
        }
        for o in &offered {
            if !options.contains(o) {
                out.push(format!(
                    "{shell}: volar {name}: {o} offered but not an option"
                ));
            }
        }
    }
    out
}

/// The values a completion script ([`completion_of`]) offers after the long
/// option `option` (`--order`) of subcommand `name`, in its order (task
/// T1572): empty when it offers none, as for a file or a number. `None`
/// when the script has no block for the subcommand and no entry for the
/// option there.
pub fn completion_values(
    script: &str,
    shell: Shell,
    name: &str,
    option: &str,
) -> Option<Vec<String>> {
    let lines: Vec<&str> = script.lines().collect();
    let words = |s: &str| s.split_whitespace().map(str::to_string).collect();
    match shell {
        Shell::Bash => {
            let key = format!("volar__subcmd__{})", name.replace('-', "__subcmd__"));
            let at = lines.iter().position(|l| l.trim() == key)?;
            let mut mine = lines[at + 1..]
                .iter()
                .take_while(|l| !l.trim().starts_with("volar__subcmd__"));
            mine.find(|l| l.trim().strip_suffix(')') == Some(option))?;
            let reply = mine.next()?;
            let list = reply
                .split_once("compgen -W \"")
                .and_then(|(_, r)| r.split_once('"'));
            Some(list.map_or(Vec::new(), |(list, _)| words(list)))
        }
        Shell::Zsh => {
            let at = lines.iter().position(|l| l.trim() == format!("({name})"))?;
            let entry = lines[at + 1..]
                .iter()
                .take_while(|l| l.trim() != ";;")
                .find(|l| l[..l.find('[').unwrap_or(0)].contains(&format!("{option}=")))?;
            // `'--order=[help]:ORDER:(real eispack)' \\`.
            let list = entry
                .trim_end_matches([' ', '\\'])
                .strip_suffix(")'")
                .and_then(|e| e.rsplit_once(":("));
            Some(list.map_or(Vec::new(), |(_, list)| words(list)))
        }
        Shell::Fish => {
            let key = format!("-n \"__fish_volar_using_subcommand {name}\"");
            let flag = format!("-l {}", option.trim_start_matches('-'));
            let at = lines.iter().position(|l| {
                let head = &l[..l.find(" -d ").unwrap_or(l.len())];
                let words: Vec<&str> = head.split_whitespace().collect();
                l.contains(&key) && words.windows(2).any(|w| w.join(" ") == flag)
            })?;
            // `-a "real\t''` and one line for each further value; the last
            // one ends with the quote.
            let Some((_, first)) = lines[at].rsplit_once(" -a \"") else {
                return Some(Vec::new());
            };
            let mut values = Vec::new();
            for l in std::iter::once(&first).chain(&lines[at + 1..]) {
                values.push(l.split("\\t").next().unwrap_or_default().to_string());
                if l.ends_with('"') {
                    break;
                }
            }
            Some(values)
        }
        Shell::PowerShell => {
            // `'stl --format' { 'stl', 'obj', 'vtk'; break }`.
            let key = format!("'{name} {option}' {{ ");
            let list = lines.iter().find_map(|l| l.trim().strip_prefix(&key));
            let Some(list) = list.and_then(|l| l.strip_suffix("; break }")) else {
                let offered = completion_options(script, shell, name)?;
                return offered.iter().any(|o| o == option).then(Vec::new);
            };
            Some(
                list.split(", ")
                    .map(|v| v.trim_matches('\'').to_string())
                    .collect(),
            )
        }
        _ => None,
    }
}

/// Where a completion script for `shell` and the values `cmd`'s options
/// allow disagree (task T1572), one line each: `<shell>: volar <sub>:
/// --<long>: <value> not offered`, `... <value> offered but not allowed`,
/// or `... --<long>: no entry`. An option that takes any text or number has
/// no list and must offer none. Empty when they agree.
pub fn completion_value_differences(
    script: &str,
    shell: Shell,
    cmd: &clap::Command,
) -> Vec<String> {
    let mut out = Vec::new();
    for s in cmd.get_subcommands() {
        let name = s.get_name();
        for a in s.get_arguments().filter(|a| a.get_action().takes_values()) {
            let Some(long) = a.get_long() else { continue };
            let allowed: Vec<String> = a
                .get_possible_values()
                .iter()
                .filter(|v| !v.is_hide_set())
                .map(|v| v.get_name().to_string())
                .collect();
            let at = format!("{shell}: volar {name}: --{long}");
            let Some(offered) = completion_values(script, shell, name, &format!("--{long}")) else {
                out.push(format!("{at}: no entry"));
                continue;
            };
            for v in allowed.iter().filter(|v| !offered.contains(v)) {
                out.push(format!("{at}: {v} not offered"));
            }
            for v in offered.iter().filter(|v| !allowed.contains(v)) {
                out.push(format!("{at}: {v} offered but not allowed"));
            }
        }
    }
    out
}

/// The command line as text, one line per subcommand: its name and its
/// options (`check --json --controls ...`). The snapshot
/// `tests/data/command-line.txt` holds it for `volar`.
pub fn command_line_of(cmd: &clap::Command) -> String {
    let mut text = String::new();
    for (name, options) in subcommands_of(cmd) {
        text += &name;
        for option in options {
            text.push(' ');
            text += &option;
        }
        text.push('\n');
    }
    text
}

/// The file names [`write_assets`] writes for `cmd`, in its order: the
/// completion scripts, `volar.1`, one `volar-<subcommand>.1` per subcommand
/// and `volar-help.1`.
pub fn asset_names_of(cmd: &clap::Command) -> Vec<String> {
    let mut names: Vec<String> = SHELLS
        .iter()
        .map(|s| completion_file_name(*s).to_string())
        .collect();
    names.extend(man_page_names_of(cmd));
    names
}

/// The man page file names of `cmd`: `volar.1`, one per subcommand, then
/// `volar-help.1` (the help subcommand clap adds when building).
pub fn man_page_names_of(cmd: &clap::Command) -> Vec<String> {
    let mut names = vec!["volar.1".to_string()];
    names.extend(
        cmd.get_subcommands()
            .map(|s| format!("volar-{}.1", s.get_name())),
    );
    if !names.iter().any(|n| n == "volar-help.1") {
        names.push("volar-help.1".to_string());
    }
    names
}

/// The completion script's file name for `shell`, as shells look for it.
pub fn completion_file_name(shell: Shell) -> &'static str {
    match shell {
        Shell::Bash => "volar.bash",
        Shell::Zsh => "_volar",
        Shell::Fish => "volar.fish",
        Shell::PowerShell => "_volar.ps1",
        _ => unreachable!("no completion file for {shell}"),
    }
}

/// The man pages: `volar.1` and one `volar-<subcommand>.1` per subcommand,
/// as (file name, roff text).
pub fn man_pages() -> io::Result<Vec<(String, Vec<u8>)>> {
    man_pages_of(command())
}

/// The man pages of `cmd`, as [`man_pages`] writes them for `volar`.
///
/// # Errors
/// Any error clap_mangen reports while rendering.
pub fn man_pages_of(mut cmd: clap::Command) -> io::Result<Vec<(String, Vec<u8>)>> {
    // Building propagates the version and help flags to the subcommands.
    cmd.build();
    let mut pages = Vec::new();
    let mut page = |name: String, c: clap::Command| -> io::Result<()> {
        // The "Examples:" of `--help` become an EXAMPLES section (T911),
        // one command per entry, instead of clap_mangen's EXTRA section,
        // which would run the lines together.
        let examples = volar_cli::cli::examples(&c);
        let c = if examples.is_empty() {
            c
        } else {
            c.after_help(None::<&str>)
        };
        let mut out = Vec::new();
        clap_mangen::Man::new(c).render(&mut out)?;
        if !examples.is_empty() {
            let mut section = String::from(".SH EXAMPLES\n");
            for (command, what) in &examples {
                section += &format!(".TP\n\\fB{}\\fR\n{}\n", roff_text(command), roff_text(what));
            }
            let text = String::from_utf8(out).expect("clap_mangen writes UTF-8");
            let at = text.find(".SH VERSION").unwrap_or(text.len());
            out = format!("{}{section}{}", &text[..at], &text[at..]).into_bytes();
        }
        pages.push((format!("{name}.1"), out));
        Ok(())
    };
    page("volar".to_string(), cmd.clone())?;
    for sub in cmd.get_subcommands() {
        let name = format!("volar-{}", sub.get_name());
        page(name.clone(), sub.clone().name(name))?;
    }
    Ok(pages)
}

/// `s` as roff text on one line: backslashes and hyphens escaped (as
/// clap_mangen writes them), a leading `.` or `'` guarded.
fn roff_text(s: &str) -> String {
    let t = s.replace('\\', "\\e").replace('-', "\\-");
    if t.starts_with('.') || t.starts_with('\'') {
        format!("\\&{t}")
    } else {
        t
    }
}

/// Writes the man pages into `dir` (created if missing) and returns the
/// files written.
///
/// # Errors
/// Any I/O error creating `dir` or writing a file.
pub fn write_man_pages(dir: &Path) -> io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    for (name, text) in man_pages()? {
        let path = dir.join(name);
        std::fs::write(&path, text)?;
        written.push(path);
    }
    Ok(written)
}

/// Writes every completion script and man page into `dir` (created if
/// missing) and returns the files written, in a fixed order.
///
/// # Errors
/// Any I/O error creating `dir` or writing a file.
pub fn write_assets(dir: &Path) -> io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    for shell in SHELLS {
        let path = dir.join(completion_file_name(shell));
        std::fs::write(&path, completion(shell))?;
        written.push(path);
    }
    written.extend(write_man_pages(dir)?);
    Ok(written)
}

/// T3038: the page's words on how many run cases each of `subs` takes, by
/// `--case`'s value name and default.
fn run_cases(subs: &[&clap::Command]) -> String {
    let with = |name: &str, default: Option<&str>| {
        let takes = |s: &&&clap::Command| {
            s.get_arguments().any(|a| {
                let names = a.get_value_names().unwrap_or_default();
                let given = a.get_default_values();
                a.get_id() == "case"
                    && names.iter().map(|n| n.as_str()).eq([name])
                    && given.iter().filter_map(|d| d.to_str()).eq(default)
            })
        };
        let names = subs.iter().filter(takes);
        let all: Vec<String> = names.map(|s| format!("`volar {}`", s.get_name())).collect();
        match all.split_last() {
            Some((last, first)) if !first.is_empty() => {
                format!("{} and {last}", first.join(", "))
            }
            _ => all.concat(),
        }
    };
    format!(
        "\n## Run cases\n\n\
         `--case N` is the case of that number in the `.run` file, from 1. {} \
         take `all` or a list such as `1,3` or `2-4` as well, and do case 1 \
         without the option; {} do every case without it. A case whose trim \
         fails is named on stderr, the others are done, and the exit code is 1.\n\n\
         One case at a time is for {}: each works about the state of one case, \
         many angles, speeds or times to a case. For several, run them in turn, \
         such as `for n in 1 2 3; do volar stall wing.avl --case $n --alpha \
         0:20:21 -o stall$n.csv; done` (in PowerShell `foreach ($n in 1..3) \
         {{ volar stall wing.avl --case $n --alpha 0:20:21 -o \"stall$n.csv\" }}`, at \
         Windows' Command Prompt `for %n in (1 2 3) do volar stall wing.avl \
         --case %n --alpha 0:20:21 -o stall%n.csv`); one that can't be trimmed then leaves \
         the others alone too. {} compares every case that both files have, or \
         the one that `--case` names.\n\n\
         `volar run` and `volar check --solve` do every case of the file, a sweep \
         file names its own ([`case = 2`](sweep.md)), and `volar replay` goes by \
         the keys that pick one in AVL.\n",
        with("N|all", Some("1")),
        with("N|all", Some("all")),
        with("N", Some("1")),
        with("N", None),
    )
}

/// Text for a Markdown table cell: `|` escaped, line breaks as blanks.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

/// The command-line reference page `docs/cli.md` (task T631), generated
/// from `cmd` (normally [`command`]): a table of the subcommands, then per
/// subcommand its description, usage, arguments and options with their
/// values, defaults and possible values. `--help` and `--version` are left
/// out (every subcommand has them).
pub fn cli_markdown_of(mut cmd: clap::Command) -> String {
    cmd.build();
    let mut md = String::new();
    md.push_str("# `volar` command-line reference\n\n");
    md.push_str(
        "<!-- Generated from the program's own argument definitions by\n     \
         `cargo run -p volar-xtask -- cli-docs docs/cli.md`; do not edit by hand. -->\n\n",
    );
    if let Some(about) = cmd.get_about() {
        md.push_str(&format!("{about}\n\n"));
    }
    md.push_str(&format!(
        "Usage: `{}`\n\n",
        cmd.render_usage().to_string().trim_start_matches("Usage: ")
    ));
    md.push_str("| Command | What it does |\n|---------|--------------|\n");
    let subs: Vec<&clap::Command> = cmd
        .get_subcommands()
        .filter(|s| s.get_name() != "help" && !s.is_hide_set())
        .collect();
    for s in &subs {
        let about = s.get_about().map(|a| a.to_string()).unwrap_or_default();
        md.push_str(&format!(
            "| [`volar {0}`](#volar-{0}) | {1} |\n",
            s.get_name(),
            cell(&about)
        ));
    }
    // T1518: which commands take -q and what it leaves out.
    let quiet: Vec<String> = subs
        .iter()
        .filter(|s| s.get_arguments().any(|a| a.get_id() == "quiet"))
        .map(|s| format!("`volar {}`", s.get_name()))
        .collect();
    md.push_str(&format!(
        "\n## Warnings and `-q`\n\n\
         These commands print the warnings of the files they read (the \
         `.avl` file and, where they read one, the `.run` file) on stderr, \
         and where they solve with `--polars` (all but `volar polars`, `volar \
         fmt` and `volar stl`) the side file's warnings about polars that \
         would roll and yaw a symmetric airplane: {}. Those that solve also \
         note each surface without vortex elements (`Nchordwise` below 1), \
         whose loads are all 0 (T3114), and an `Sref` or `Bref` of half the wing or \
         of other units, by which every coefficient is divided (T4054), and those that \
         fly a run case the lines it leaves \
         out though the `.avl` file gives the value, such as `X_cg` (T3322). \
         Their `-q, --quiet` \
         leaves out only those lines. Errors, the solve's own warnings \
         (such as polar lookups past a table's edges) and other notes still print, \
         and standard output, text or `--json`, is the same byte for byte \
         with or without `-q`.\n",
        quiet.join(", ")
    ));
    md.push_str(
        "\n## Files to read and to write\n\n\
         `-` is standard input where the tables below say so: for a file that \
         needs no other beside it, and for a table, a list of points or a \
         state that another command prints (`volar grid wing.avl --vary \
         alpha=0:8:9 | volar sweep --summary -`). Every other file to read \
         needs a name (T3589, T3590).\n\n\
         What a command prints goes to standard output unless `-o, --output` \
         names a file (`volar stl` always writes a file). `-` is not a name for \
         standard output there: every option that writes a file or a folder \
         refuses it, and `./-` names a file `-` (T3584). What each does with a \
         file that is there already is in [the exit codes' \
         page](cli-exit-codes.md#files-that-exist-already).\n",
    );
    md.push_str(&run_cases(&subs));
    for s in subs {
        // Rendering the usage needs `&mut`.
        let mut s = s.clone();
        md.push_str(&format!("\n## `volar {}`\n\n", s.get_name()));
        if let Some(about) = s.get_long_about().or(s.get_about()) {
            md.push_str(&format!("{about}\n\n"));
        }
        let usage = s.render_usage().to_string();
        let usage = usage.trim_start_matches("Usage: ");
        md.push_str(&format!("Usage: `{usage}`\n\n"));
        let args: Vec<&clap::Arg> = s
            .get_arguments()
            .filter(|a| !a.is_hide_set() && a.get_id() != "help" && a.get_id() != "version")
            .collect();
        let help = |a: &clap::Arg| {
            a.get_long_help()
                .or(a.get_help())
                .map(|h| h.to_string())
                .unwrap_or_default()
        };
        let positional: Vec<&&clap::Arg> = args.iter().filter(|a| a.is_positional()).collect();
        if !positional.is_empty() {
            md.push_str("| Argument | Meaning |\n|----------|---------|\n");
            for a in positional {
                let name = a
                    .get_value_names()
                    .map(|v| {
                        v.iter()
                            .map(|n| format!("<{n}>"))
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_else(|| format!("<{}>", a.get_id().as_str().to_uppercase()));
                md.push_str(&format!("| `{}` | {} |\n", cell(&name), cell(&help(a))));
            }
            md.push('\n');
        }
        let options: Vec<&&clap::Arg> = args.iter().filter(|a| !a.is_positional()).collect();
        if !options.is_empty() {
            md.push_str(
                "| Option | Value | Default | Meaning |\n|--------|-------|---------|---------|\n",
            );
            for a in options {
                let mut flags = Vec::new();
                if let Some(c) = a.get_short() {
                    flags.push(format!("`-{c}`"));
                }
                if let Some(l) = a.get_long() {
                    flags.push(format!("`--{l}`"));
                }
                let takes_value = a.get_num_args().is_some_and(|n| n.takes_values())
                    && !matches!(a.get_action(), clap::ArgAction::SetTrue);
                let value = if takes_value {
                    let mut v = a
                        .get_value_names()
                        .map(|v| {
                            v.iter()
                                .map(|n| format!("<{n}>"))
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_else(|| format!("<{}>", a.get_id().as_str().to_uppercase()));
                    let possible: Vec<String> = a
                        .get_possible_values()
                        .iter()
                        .filter(|p| !p.is_hide_set())
                        .map(|p| p.get_name().to_string())
                        .collect();
                    if !possible.is_empty() {
                        v = possible.join(", ");
                    }
                    format!("`{}`", cell(&v))
                } else {
                    String::new()
                };
                let default = if takes_value {
                    let d: Vec<String> = a
                        .get_default_values()
                        .iter()
                        .map(|d| d.to_string_lossy().into_owned())
                        .collect();
                    if d.is_empty() {
                        String::new()
                    } else {
                        format!("`{}`", cell(&d.join(" ")))
                    }
                } else {
                    String::new()
                };
                md.push_str(&format!(
                    "| {} | {value} | {default} | {} |\n",
                    flags.join(", "),
                    cell(&help(a))
                ));
            }
        }
    }
    md
}

/// [`cli_markdown_of`] the `volar` command: the text of `docs/cli.md`.
pub fn cli_markdown() -> String {
    cli_markdown_of(command())
}
