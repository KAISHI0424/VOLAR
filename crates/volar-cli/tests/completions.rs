//! T915: `volar completions <shell>` prints the completion script of the
//! CLI for bash, elvish, fish, powershell and zsh.
//!
//! - Each script, but for the lines VOLAR adds, equals what clap_complete
//!   generates from the program's own command tree, byte for byte, and names every subcommand and every
//!   long option of each (read from that tree).
//! - An unknown shell is a clap error naming the possible values, exit 2.

use assert_cmd::Command;
use clap::CommandFactory;
use clap_complete::Shell;
use volar_cli::cli::Cli;

/// T3685: the states of a damper's loop, as `volar __names state=` has them.
const STATES: &str = "u= w= q= theta= v= p= r= phi= x= y= z= psi=";

/// T3695: the same after a damper's control.
fn states_of(control: &str) -> String {
    let states = STATES.split(' ').map(|s| format!("{control}:{s}"));
    states.collect::<Vec<_>>().join(" ")
}

fn volar(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .args(args)
        .output()
        .unwrap()
}

/// PowerShell's script without the blocks of T2623 and T3629.
fn without_values(script: &str) -> String {
    let start = script.find("    $words = @(").unwrap();
    let end = script.find("    $completions = @(").unwrap();
    format!("{}{}", &script[..start], &script[end..])
}

/// T2623: what PowerShell itself offers after `line`, with the script loaded.
/// `None` where there is no PowerShell; GitHub's Linux and Windows have it.
fn power_shell_offers(line: &str) -> Option<Vec<String>> {
    let script = volar(&["completions", "powershell"]).stdout;
    power_shell_completes(&String::from_utf8(script).unwrap(), line)
}

/// What PowerShell gives a completer after `line`: the word being typed and the
/// command's parts, for a test's message.
const POWER_SHELL_GIVES: &str = "\
Register-ArgumentCompleter -Native -CommandName 'volar' -ScriptBlock {
    param($word, $ast, $cursor)
    $parts = $ast.CommandElements | ForEach-Object { '{' + $_.Extent.Text + '}' }
    $text = \"[$word] $parts\"
    [System.Management.Automation.CompletionResult]::new($text, $text, 'ParameterValue', $text)
}";

/// What PowerShell offers after `line` with the completer of `script`.
fn power_shell_completes(script: &str, line: &str) -> Option<Vec<String>> {
    let dir = models();
    let file = dir.join("complete.ps1");
    // A quote inside a quoted string is written twice.
    let typed = line.replace('\'', "''");
    let ask = format!(
        "{script}\n$line = '{typed}'\n\
         $got = [System.Management.Automation.CommandCompletion]::CompleteInput($line, $line.Length, $null)\n\
         $got.CompletionMatches | Where-Object {{ $_.ResultType -like 'Parameter*' }} | \
         ForEach-Object {{ $_.CompletionText }}\n"
    );
    std::fs::write(&file, ask).unwrap();
    let out = std::process::Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(&file)
        .current_dir(&dir)
        .env("PATH", path_with_volar())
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
    // T3629: the model's own controls and design variables. All of them are
    // tried before the test says which are wrong: only GitHub has PowerShell.
    let mut wrong = Vec::new();
    for (line, want) in [
        ("trim plane.avl --cm-zero ", "aileron elevator rudder"),
        ("trim plane.avl --cm-zero ele", "elevator"),
        // A quote that is still open.
        ("trim plane.avl --cm-zero 'ele", "elevator"),
        ("stl plane.avl --format 'o", "obj"),
        ("stl bd.avl --skip \"Horizontal t", "'Horizontal tail'"),
        (
            "trim supra.avl --control ",
            "flap= aileron= elevator= rudder=",
        ),
        (
            "trim testdes.avl --design ",
            "Des1= Des2= Des3= Des4= Des5=",
        ),
        ("trim \"my plane.avl\" --yaw-zero a", "aileron"),
        // T3671: what a grid can vary.
        (
            "grid plane.avl --vary ",
            "alpha= beta= wx= wy= wz= mach= xref= aileron= elevator= rudder=",
        ),
        (
            "grid testdes.avl --vary De",
            "Des1= Des2= Des3= Des4= Des5=",
        ),
        ("grid notes.avl --vary a", "alpha="),
        // T3685: the states of a damper's loop.
        ("bode supra.avl --loop ", STATES),
        ("locus supra.avl --loop th", "theta="),
        // T3695: a damper's control, then its state.
        (
            "response supra.avl --damper ",
            "flap: aileron: elevator: rudder:",
        ),
        ("response supra.avl --damper rud", "rudder:"),
        ("response supra.avl --damper rudder:", &states_of("rudder")),
        (
            "response supra.avl --damper rudder:p",
            "rudder:p= rudder:phi= rudder:psi=",
        ),
        ("response supra.avl --damper rudder:r=-20", ""),
        ("response nofile.avl --damper ", ""),
        // T3639: surfaces and bodies, quoted, and a .run file's cases.
        (
            "stl bd.avl --skip ",
            "WING 'Horizontal tail' 'Vertical tail' 'Fuse pod'",
        ),
        ("stl bd.avl --skip Hor", "'Horizontal tail'"),
        ("stl bd.avl --skip \"Horizontal t\"", "'Horizontal tail'"),
        ("trim supra.avl --case ", "1 2 3 4 5 all"),
        ("stall supra.avl --case ", "1 2 3 4 5"),
        (
            "trim supra.avl --run seven.run --case ",
            "1 2 3 4 5 6 7 all",
        ),
        (
            "trim supra.avl --run=seven.run --case ",
            "1 2 3 4 5 6 7 all",
        ),
        ("trim bd.avl --case ", ""),
        // T3700: a sweep's columns, one that a value follows without quotes.
        (
            "sweep --summary swept.csv --first ",
            "CL= trim`(flap`)= d`(CL`)/d`(Wing:` tip`[1`].chord`)=",
        ),
        ("sweep --summary swept.csv --first tr", "trim`(flap`)="),
        ("sweep --summary swept.csv --first trim`(f", "trim`(flap`)="),
        (
            "sweep --summary=swept.csv --best d`(",
            "'d(CL)/d(Wing: tip[1].chord)'",
        ),
        (
            "sweep --summary swept.csv --best CL --per ",
            "alpha 'Wing: tip[1].chord'",
        ),
        (
            "sweep --summary swept.csv --best CL --per \"Wing: tip[\"",
            "'Wing: tip[1].chord'",
        ),
        ("sweep --summary none.csv --best ", ""),
        ("sweep --summary nofile.csv --best ", ""),
        // T3716.
        ("sweep --summary=swept.csv --where ro", "row="),
        ("sweep few.toml --sensitivities all --sort ", OUTPUTS),
        (
            "sweep few.toml --sensitivities all --columns 'CL,Cn",
            "'CL,Cn' 'CL,Cnr'",
        ),
        ("sweep none.toml --sensitivities all --sort ", ""),
        // T3923.
        ("sweep few.toml --sensitivities ", STEPS),
        (
            "sweep few.toml --sensitivities WING.section1.c",
            "WING.section1.chord",
        ),
        ("sweep few.toml --sensitivities 'Sref,F", "Sref`,FIN."),
        ("sweep blanks.toml --sensitivities V", "Vertical` tail."),
        (
            "sweep blanks.toml --sensitivities Vertical` tail.section2.ai",
            "'Vertical tail.section2.ainc'",
        ),
        ("trim nofile.avl --cm-zero ", ""),
        ("trim notes.avl --cm-zero ", ""),
        ("trim plane.avl --cm-z", "--cm-zero"),
        ("trim plane.avl --alph", "--alpha"),
        ("stl plane.avl -o a.stl --form", "--format"),
        ("trim --cm-z", "--cm-zero"),
    ] {
        let line = format!("volar {line}");
        let got = offers(&line).join(" ");
        if got != want {
            let gives = power_shell_completes(POWER_SHELL_GIVES, &line);
            wrong.push(format!(
                "{line}: {got}, not {want}; PowerShell gives {gives:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T3418: Elvish's script without the lines after clap_complete's own.
fn without_elvish_values(script: &str) -> &str {
    &script[..script.find("\nuse str\nvar volar-options~ = ").unwrap()]
}

/// What an Elvish outside of a terminal lacks of the module that the script
/// uses.
const ELVISH_EDIT: &str = "var edit: = (ns [\n  &completion:=(ns [&arg-completer=[&]])\n  \
     &complex-candidate~={|text &display=''| put $text}\n  &wcswidth~={|t| count $t}\n])\n";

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
    let lists = part(&powershell, "    $values = @(switch", "\n    })\n");
    assert_eq!(lists.matches("; break }").count(), listed.len());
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
    let dir = models();
    let file = dir.join("complete.elv");
    let script = String::from_utf8(volar(&["completions", "elvish"]).stdout).unwrap();
    let ask = format!(
        "{ELVISH_EDIT}{script}\nfn offers {{|@w| echo ($edit:completion:arg-completer[volar] volar $@w) }}\n\
         offers stl --format ''\noffers stl plane.avl --format o\noffers modes --order ''\n\
         offers stl --output ''\noffers solve --format ''\noffers st\n\
         offers trim plane.avl --cm-zero ''\noffers trim 'my plane.avl' --yaw-zero a\n\
         offers trim supra.avl --control ''\noffers trim testdes.avl --design ''\n\
         offers stl bd.avl --skip ''\noffers trim supra.avl --case ''\n\
         offers stall supra.avl --case ''\noffers trim supra.avl --run seven.run --case ''\n\
         offers trim supra.avl --run=seven.run --case ''\noffers trim bd.avl --case ''\n\
         offers trim nofile.avl --cm-zero ''\noffers trim notes.avl --cm-zero ''\n\
         offers grid plane.avl --vary ''\noffers grid testdes.avl --vary ''\n\
         offers grid notes.avl --vary ''\noffers bode supra.avl --loop ''\n\
         offers response supra.avl --damper ''\noffers response supra.avl --damper rudder:p\n\
         offers sweep --summary swept.csv --first ''\noffers sweep --summary=swept.csv --best ''\n\
         offers sweep --summary swept.csv --best CL --per ''\noffers sweep --summary none.csv --per ''\n\
         offers sweep --summary=swept.csv --where ''\noffers sweep few.toml --sensitivities all --sort ''\n\
         offers sweep few.toml --sensitivities all --columns CD,Cm,\noffers sweep none.toml --sort ''\n\
         offers sweep few.toml --sensitivities ''\noffers sweep blanks.toml --sensitivities Sref,Cref,V\n\
         offers sweep none.toml --sensitivities ''\n\
         offers trim --cm-zero ''\noffers trim plane.avl --cm-z\noffers stl plane.avl -o a.stl --f\n"
    );
    std::fs::write(&file, ask).unwrap();
    let out = std::process::Command::new("elvish")
        .arg("-norc")
        .arg(&file)
        .current_dir(&dir)
        .env("PATH", path_with_volar())
        .output();
    std::fs::remove_dir_all(&dir).unwrap();
    let Ok(out) = out else { return };
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let [
        stl,
        begun,
        order,
        output,
        solve,
        first,
        ref names @ ..,
        no_model,
        after_file,
        after_two,
    ] = lines[..]
    else {
        panic!("{text}")
    };
    // T3634: the model's own controls and design variables, nothing for a
    // missing file or one that is no model, and the options without one.
    assert_eq!(
        names,
        [
            "aileron elevator rudder",
            "aileron elevator rudder",
            "flap= aileron= elevator= rudder=",
            "Des1= Des2= Des3= Des4= Des5=",
            // T3639: the surfaces and bodies, and the run cases.
            "WING Horizontal tail Vertical tail Fuse pod",
            "1 2 3 4 5 all",
            "1 2 3 4 5",
            "1 2 3 4 5 6 7 all",
            "1 2 3 4 5 6 7 all",
            "",
            "",
            "",
            // T3671: what a grid can vary.
            "alpha= beta= wx= wy= wz= mach= xref= aileron= elevator= rudder=",
            "alpha= beta= wx= wy= wz= mach= xref= Des1= Des2= Des3= Des4= Des5=",
            "alpha= beta= wx= wy= wz= mach= xref=",
            STATES,
            // T3695: a damper's control, then its state.
            "flap: aileron: elevator: rudder:",
            &states_of("rudder"),
            // T3700: a sweep's columns.
            "CL= trim(flap)= d(CL)/d(Wing: tip[1].chord)=",
            "CL trim(flap) d(CL)/d(Wing: tip[1].chord)",
            "alpha Wing: tip[1].chord",
            "",
            // T3716.
            "alpha= Wing: tip[1].chord= CL= trim(flap)= d(CL)/d(Wing: tip[1].chord)= row=",
            OUTPUTS,
            &(OUTPUTS.split(' '))
                .filter(|n| !["CD", "Cm"].contains(n))
                .map(|n| format!("CD,Cm,{n}"))
                .collect::<Vec<_>>()
                .join(" "),
            "",
            // T3923.
            STEPS,
            "Sref,Cref,Mach Sref,Cref,Bref Sref,Cref,Xref Sref,Cref,Yref Sref,Cref,Zref Sref,Cref,CDp Sref,Cref,WING. Sref,Cref,Horizontal tail. Sref,Cref,Vertical tail. Sref,Cref,Fuse pod.",
            "",
        ]
    );
    assert!(no_model.contains(" --help "), "{no_model}");
    // The subcommand's options also behind a file, as in front of it.
    assert_eq!(after_file, no_model);
    assert!(after_file.contains(" --cm-zero "), "{after_file}");
    assert!(after_two.contains(" --format ") && !after_two.contains(" --cm-zero "));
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

/// T3432: bash's or fish's script without the lines after clap_complete's own.
fn without_names(script: &str) -> &str {
    let at = script
        .find("\n_volar_names() {")
        .or_else(|| script.find("\nfunction __fish_volar_names"));
    &script[..at.unwrap()]
}

/// T3629: zsh's script as clap_complete writes it: files where the model's names
/// are offered, and no function for them.
fn without_zsh_names(script: &str) -> String {
    let start = script.find("\n(( $+functions[_volar_names] ))").unwrap();
    let end = script.find("\nif [ \"$funcstack[1]\"").unwrap();
    let mut out = format!("{}{}", &script[..start], &script[end..]);
    for kind in [
        "control=",
        "control",
        "design=",
        "vary=",
        "state=",
        "damper=",
        "surface",
        "cases",
        "case",
        "column=",
        "column",
        "parameter",
        "where=",
        "output",
        "outputs",
        "paths",
    ] {
        out = out.replace(&format!(":_volar_names {kind}' \\\n"), ":_default' \\\n");
    }
    assert!(!out.contains("_volar_names"));
    // T3671: the value names that hold a colon, which clap_complete leaves bare.
    let options = |l: &&str| l.contains("--") && l.contains("\\:") && l.contains("]:");
    let mut escaped = 0;
    for line in out.clone().lines().filter(options) {
        let (head, value) = line.rsplit_once("]:").unwrap();
        let bare = format!("{head}]:{}", value.replace("\\:", ":"));
        escaped += usize::from(bare != line);
        out = out.replace(line, &bare);
    }
    assert!(escaped > 5, "{escaped}");
    out
}

/// A folder with the samples whose names the shells are asked for, one of them
/// under a name with a space.
fn models() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-names-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    for name in [
        "plane.avl",
        "supra.avl",
        "supra.run",
        "testdes.avl",
        "bd.avl",
        "fuseBD.dat",
    ] {
        std::fs::copy(runs.join(name), dir.join(name)).unwrap();
    }
    // T3639: another run file than the one beside supra.avl; bd.avl and
    // testdes.avl have none here.
    std::fs::copy(runs.join("bd.run"), dir.join("seven.run")).unwrap();
    std::fs::copy(runs.join("plane.avl"), dir.join("my plane.avl")).unwrap();
    std::fs::write(dir.join("notes.avl"), "not a model\n").unwrap();
    // T3700: a sweep's CSV, a row of it that is no text, and one that is none.
    let rows = b"0,1,0.5,0.1,2,\n\xff\xfe\n";
    std::fs::write(dir.join("swept.csv"), [SWEPT.as_bytes(), rows].concat()).unwrap();
    std::fs::write(dir.join("none.csv"), "no,sweep\n").unwrap();
    // T3716: a sweep file without outputs of its own, and one that is none.
    std::fs::write(dir.join("few.toml"), FEW).unwrap();
    std::fs::write(dir.join("blanks.toml"), BLANKS).unwrap();
    std::fs::write(dir.join("none.toml"), "[package]\n").unwrap();
    dir
}

/// T3700: the header of a sweep's CSV with a blank, colons, brackets and
/// parentheses in its columns' names.
const SWEPT: &str = "alpha,Wing: tip[1].chord,CL,trim(flap),d(CL)/d(Wing: tip[1].chord),error\n";

/// T3716: a sweep file of plane.avl, whose run case trims nothing.
const FEW: &str =
    "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 1]\n";

/// T3716: the columns of its sensitivities.
const OUTPUTS: &str = "CL CD CY Cl Cm Cn CLff CDff CYff e CLa CYb Clp Cmq Cnr Cma";

/// T3923: the first steps of its model's paths.
const STEPS: &str = "all shape Mach Sref Cref Bref Xref Yref Zref WING. STAB. FIN.";

/// T3923: a sweep file of bd.avl, whose surfaces have blanks in their names.
const BLANKS: &str =
    "[sweep]\nmodel = \"bd.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";

/// The `PATH` of the shells that the tests start, with the program on it.
fn path_with_volar() -> std::ffi::OsString {
    let bin = std::path::PathBuf::from(Command::cargo_bin("volar").unwrap().get_program());
    let mut path = vec![bin.parent().unwrap().to_path_buf()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    std::env::join_paths(path).unwrap()
}

/// What `shell` prints for its completion script followed by `ask`, run in
/// [`models`]' folder with the program on its path. `None` where that shell
/// isn't installed.
#[cfg(unix)]
fn shell_answers(shell: &str, args: &[&str], ask: &str) -> Option<Vec<String>> {
    let dir = models();
    let script = String::from_utf8(volar(&["completions", shell]).stdout).unwrap();
    std::fs::write(dir.join("ask"), format!("{script}\n{ask}")).unwrap();
    let out = std::process::Command::new(shell)
        .args(args)
        .arg("ask")
        .current_dir(&dir)
        .env("PATH", path_with_volar())
        .output();
    std::fs::remove_dir_all(&dir).unwrap();
    let out = out.ok()?;
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    Some(text.lines().map(str::to_string).collect())
}

/// T3432: bash offers a model's own controls and design variables, and what it
/// offered before everywhere else. Its words are split as bash splits them, a
/// `=` on its own.
#[cfg(unix)]
#[test]
fn bash_offers_a_models_names() {
    let cases: [(&str, &str); 77] = [
        ("trim plane.avl --cm-zero ''", "aileron elevator rudder"),
        ("trim plane.avl --cm-zero ele", "elevator"),
        ("trim plane.avl --cm-zero = ''", "aileron elevator rudder"),
        ("trim plane.avl --cm-zero = r", "rudder"),
        ("trim plane.avl --cm-zero x", ""),
        ("bode plane.avl --control ''", "aileron elevator rudder"),
        ("stall plane.avl --cm-zero e", "elevator"),
        (
            "trim supra.avl --control ''",
            "flap= aileron= elevator= rudder=",
        ),
        ("trim supra.avl --roll-zero a", "aileron"),
        (
            "trim testdes.avl --design ''",
            "Des1= Des2= Des3= Des4= Des5=",
        ),
        ("trim '\"my plane.avl\"' --cm-zero a", "aileron"),
        (
            "trim 'my\\ plane.avl' --yaw-zero ''",
            "aileron elevator rudder",
        ),
        // T3639: surfaces and bodies, quoted, and a .run file's cases.
        (
            "stl bd.avl --skip ''",
            "WING Horizontal\\ tail Vertical\\ tail Fuse\\ pod",
        ),
        ("stl bd.avl --skip Hor", "Horizontal\\ tail"),
        ("stl bd.avl --skip 'Horizontal\\ t'", "Horizontal\\ tail"),
        ("stl bd.avl --skip '\"Horizontal t'", "Horizontal tail"),
        ("stl supra.avl --skip O", "Outer\\ Wing"),
        // T3671: what a grid can vary, and that alone for no model.
        (
            "grid plane.avl --vary ''",
            "alpha= beta= wx= wy= wz= mach= xref= aileron= elevator= rudder=",
        ),
        (
            "grid testdes.avl --vary = ''",
            "alpha= beta= wx= wy= wz= mach= xref= Des1= Des2= Des3= Des4= Des5=",
        ),
        ("grid plane.avl --vary al", "alpha="),
        // T3685: the states of a damper's loop.
        ("bode supra.avl --loop ''", STATES),
        ("locus nofile.avl --loop = ph", "phi="),
        ("locus supra.avl --loop q = 0", ""),
        // T3695: a damper's control, then its state, a word each side of the colon.
        (
            "response supra.avl --damper ''",
            "flap: aileron: elevator: rudder:",
        ),
        ("response supra.avl --damper rud", "rudder:"),
        ("response supra.avl --damper = rud", "rudder:"),
        ("response supra.avl --damper rudder :", STATES),
        ("response supra.avl --damper rudder : ''", STATES),
        ("response supra.avl --damper = rudder : p", "p= phi= psi="),
        ("response supra.avl --damper fin : ''", ""),
        ("response supra.avl --damper rudder : r = -20", ""),
        ("response nofile.avl --damper ''", ""),
        // Where colons break no words (COMP_WORDBREAKS) the word is whole.
        ("response supra.avl --damper rudder:th", "rudder:theta="),
        (
            "grid nofile.avl --vary ''",
            "alpha= beta= wx= wy= wz= mach= xref=",
        ),
        ("grid plane.avl --vary alpha = 0", ""),
        ("trim supra.avl --case ''", "1 2 3 4 5 all"),
        ("stall supra.avl --case = ''", "1 2 3 4 5"),
        (
            "trim supra.avl --run seven.run --case ''",
            "1 2 3 4 5 6 7 all",
        ),
        (
            "trim bd.avl --run = seven.run --case ''",
            "1 2 3 4 5 6 7 all",
        ),
        ("runcases seven.run --case a", "all"),
        ("trim bd.avl --case ''", ""),
        // T3700: a sweep's columns, which bash splits at each colon.
        (
            "sweep --summary swept.csv --first ''",
            r"CL= trim\(flap\)= d\(CL\)/d\(Wing:\ tip\[1\].chord\)=",
        ),
        ("sweep --summary = swept.csv --first = tr", r"trim\(flap\)="),
        (
            r"sweep --summary swept.csv --first 'trim\(f'",
            r"trim\(flap\)=",
        ),
        ("sweep --summary swept.csv --first CL = 0", ""),
        ("sweep --summary swept.csv --best C", "CL"),
        (
            r"sweep --summary swept.csv --best 'd\(CL\)/d\(Wing' : ''",
            r"\ tip\[1\].chord\)",
        ),
        (
            r"sweep --summary swept.csv --best 'd\(CL\)/d\(Wing' :",
            r"\ tip\[1\].chord\)",
        ),
        (
            r"sweep --summary swept.csv --best 'd\(CL\)/d\(Win' : ''",
            "",
        ),
        (
            "sweep --summary swept.csv --best CL --per ''",
            r"alpha Wing:\ tip\[1\].chord",
        ),
        (
            r"sweep --summary swept.csv --best CL --per = Wing : '\ t'",
            r"\ tip\[1\].chord",
        ),
        ("sweep --summary none.csv --best ''", ""),
        ("sweep --summary nofile.csv --first ''", ""),
        // T3716: what a condition on its rows can name, and the outputs of a
        // sweep file's sensitivities, for --columns after a comma too.
        (
            "sweep --summary swept.csv --where ''",
            r"alpha= Wing:\ tip\[1\].chord= CL= trim\(flap\)= d\(CL\)/d\(Wing:\ tip\[1\].chord\)= row=",
        ),
        ("sweep --summary = swept.csv --where = r", "row="),
        ("sweep few.toml --sensitivities all --sort ''", OUTPUTS),
        ("sweep few.toml --sensitivities all --sort = CDf", "CDff"),
        ("sweep few.toml --sensitivities all --columns ''", OUTPUTS),
        (
            "sweep few.toml --sensitivities all --columns CL,CY,C",
            r"CL\,CY\,CD CL\,CY\,Cl CL\,CY\,Cm CL\,CY\,Cn CL\,CY\,CLff CL\,CY\,CDff CL\,CY\,CYff CL\,CY\,CLa CL\,CY\,CYb CL\,CY\,Clp CL\,CY\,Cmq CL\,CY\,Cnr CL\,CY\,Cma",
        ),
        (
            "sweep few.toml --sensitivities all --columns = 'CL\\,e'",
            r"CL\,e",
        ),
        ("sweep none.toml --sensitivities all --sort ''", ""),
        // T3923: the paths of a sweep file's model, a step at each dot.
        ("sweep few.toml --sensitivities ''", STEPS),
        ("sweep few.toml --sensitivities = W", "WING."),
        (
            "sweep few.toml --sensitivities WING.section1.",
            "WING.section1.xle WING.section1.yle WING.section1.zle WING.section1.chord WING.section1.ainc WING.section1.aileron.",
        ),
        (
            "sweep few.toml --sensitivities Sref,STAB.section2.elevator.g",
            r"Sref\,STAB.section2.elevator.gain",
        ),
        // The list's own path and the words for many are not offered again.
        (
            "sweep few.toml --sensitivities Cref,",
            r"Cref\,Mach Cref\,Sref Cref\,Bref Cref\,Xref Cref\,Yref Cref\,Zref Cref\,WING. Cref\,STAB. Cref\,FIN.",
        ),
        ("sweep blanks.toml --sensitivities V", r"Vertical\ tail."),
        (
            r"sweep blanks.toml --sensitivities Vertical\\\ tail.section2.ai",
            r"Vertical\ tail.section2.ainc",
        ),
        ("sweep few.toml --sensitivities TAIL.", ""),
        ("sweep none.toml --sensitivities ''", ""),
        ("sweep --summary swept.csv --first CL=0 --bes", "--best"),
        // A model's option asks for a model, whatever else is on the line.
        ("trim plane.avl swept.csv --cm-zero e", "elevator"),
        // Nothing for a value, a missing file, or one that is no model.
        ("trim plane.avl --control flap = 3", ""),
        ("trim nofile.avl --cm-zero ''", ""),
        ("trim notes.avl --cm-zero ''", ""),
        // clap_complete's own answers.
        ("trim plane.avl --cm", "--cm-zero"),
        ("stl plane.avl --format o", "obj"),
    ];
    let mut ask = String::from(
        "offers() {\n  COMP_WORDS=(volar \"$@\"); COMP_CWORD=$#; COMPREPLY=()\n  \
         _volar_names volar \"${COMP_WORDS[COMP_CWORD]}\" \"${COMP_WORDS[COMP_CWORD-1]}\"\n  \
         echo \"${COMPREPLY[*]}\"\n}\n",
    );
    for (line, _) in cases {
        ask.push_str(&format!("offers {line}\n"));
    }
    ask.push_str("complete -p volar\n");
    let got = shell_answers("bash", &["--norc", "--noprofile"], &ask).expect("bash");
    assert_eq!(got.len(), cases.len() + 1, "{got:?}");
    for ((line, want), got) in cases.iter().zip(&got) {
        assert_eq!(got, want, "{line}");
    }
    assert!(got[cases.len()].contains("-F _volar_names "), "{got:?}");
}

/// T3432: fish, where it is installed, offers the same (it sorts them).
#[cfg(unix)]
#[test]
fn fish_offers_a_models_names() {
    let cases: [(&str, &str); 35] = [
        ("trim plane.avl --cm-zero ", "aileron elevator rudder"),
        ("trim plane.avl --cm-zero=e", "--cm-zero=elevator"),
        (
            "trim supra.avl --control ",
            "aileron= elevator= flap= rudder=",
        ),
        (
            "trim testdes.avl --design ",
            "Des1= Des2= Des3= Des4= Des5=",
        ),
        ("trim my\\ plane.avl --yaw-zero a", "aileron"),
        ("stl bd.avl --skip Hor", "Horizontal tail"),
        ("trim supra.avl --case ", "1 2 3 4 5 all"),
        ("stall supra.avl --case ", "1 2 3 4 5"),
        (
            "trim supra.avl --run=seven.run --case ",
            "1 2 3 4 5 6 7 all",
        ),
        ("trim bd.avl --case ", ""),
        ("trim nofile.avl --cm-zero ", ""),
        ("trim notes.avl --cm-zero ", ""),
        (
            "grid plane.avl --vary ",
            "aileron= alpha= beta= elevator= mach= rudder= wx= wy= wz= xref=",
        ),
        ("grid testdes.avl --vary D", "Des1= Des2= Des3= Des4= Des5="),
        ("grid notes.avl --vary w", "wx= wy= wz="),
        (
            "bode supra.avl --loop ",
            "p= phi= psi= q= r= theta= u= v= w= x= y= z=",
        ),
        ("locus supra.avl --loop p", "p= phi= psi="),
        // T3695: fish has its own order.
        (
            "response supra.avl --damper ",
            "aileron: elevator: flap: rudder:",
        ),
        (
            "response supra.avl --damper rudder:p",
            "rudder:p= rudder:phi= rudder:psi=",
        ),
        (
            "response supra.avl --damper=rudder:th",
            "--damper=rudder:theta=",
        ),
        // T3700: a sweep's columns.
        (
            "sweep --summary swept.csv --first ",
            "CL= d(CL)/d(Wing: tip[1].chord)= trim(flap)=",
        ),
        ("sweep --summary=swept.csv --first tr", "trim(flap)="),
        (
            "sweep --summary swept.csv --best d",
            "d(CL)/d(Wing: tip[1].chord)",
        ),
        (
            "sweep --summary swept.csv --best CL --per ",
            "alpha Wing: tip[1].chord",
        ),
        // T3716.
        ("sweep --summary=swept.csv --where ro", "row="),
        ("sweep few.toml --sensitivities all --sort Cm", "Cm Cma Cmq"),
        (
            "sweep few.toml --sensitivities all --columns CL,Cn",
            "CL,Cn CL,Cnr",
        ),
        ("sweep none.toml --sensitivities all --sort ", ""),
        // T3923. fish itself leaves no space after a dot.
        (
            "sweep few.toml --sensitivities ",
            "all Bref Cref FIN. Mach shape Sref STAB. WING. Xref Yref Zref",
        ),
        (
            "sweep few.toml --sensitivities=Sref,WING.section1.c",
            "--sensitivities=Sref,WING.section1.chord",
        ),
        ("sweep blanks.toml --sensitivities V", "Vertical tail."),
        ("sweep none.toml --sensitivities ", ""),
        ("sweep --summary none.csv --best ", ""),
        ("trim plane.avl --cm-z", "--cm-zero"),
        ("stl plane.avl --format ", "obj stl vtk"),
    ];
    let ask: String = (cases.iter())
        .map(|(line, _)| {
            format!(
                "string join -- ' ' '' (complete -C \"volar {}\" | string replace -r '\\t.*' '')\n",
                line.replace('\\', "\\\\")
            )
        })
        .collect();
    let Some(got) = shell_answers("fish", &["--no-config"], &ask) else {
        return;
    };
    let got: Vec<&str> = got.iter().map(|l| l.trim()).collect();
    assert_eq!(got, cases.map(|(_, want)| want));
}

/// T3629: zsh, where it is installed, offers the same: what its completion adds
/// (`compadd`) in a shell of its own terminal, where a line is typed and Tab
/// pressed.
#[cfg(unix)]
#[test]
fn zsh_offers_a_models_names() {
    let cases: [(&str, &str); 48] = [
        ("trim plane.avl --cm-zero ", "aileron elevator rudder"),
        ("trim plane.avl --cm-zero ele", "elevator"),
        ("trim plane.avl --cm-zero=r", "rudder"),
        ("trim plane.avl --cm-zero x", ""),
        (
            "trim supra.avl --control ",
            "flap= aileron= elevator= rudder=",
        ),
        ("bode plane.avl --control ", "aileron elevator rudder"),
        (
            "trim testdes.avl --design ",
            "Des1= Des2= Des3= Des4= Des5=",
        ),
        ("trim my\\ plane.avl --yaw-zero a", "aileron"),
        ("trim 'my plane.avl' --yaw-zero a", "aileron"),
        (
            "stl bd.avl --skip ",
            "WING Horizontal\\ tail Vertical\\ tail Fuse\\ pod",
        ),
        ("stl bd.avl --skip Horizontal\\ t", "Horizontal\\ tail"),
        ("trim supra.avl --case ", "1 2 3 4 5 all"),
        ("stall supra.avl --case=", "1 2 3 4 5"),
        (
            "trim supra.avl --run seven.run --case ",
            "1 2 3 4 5 6 7 all",
        ),
        (
            "trim supra.avl --run=seven.run --case ",
            "1 2 3 4 5 6 7 all",
        ),
        ("trim bd.avl --case ", ""),
        (
            "grid plane.avl --vary ",
            "alpha= beta= wx= wy= wz= mach= xref= aileron= elevator= rudder=",
        ),
        ("grid testdes.avl --vary=D", "Des1= Des2= Des3= Des4= Des5="),
        ("grid notes.avl --vary a", "alpha="),
        ("bode supra.avl --loop ", STATES),
        ("locus supra.avl --loop=ps", "psi="),
        // T3695: a damper's control, then its state.
        (
            "response supra.avl --damper ",
            "flap: aileron: elevator: rudder:",
        ),
        ("response supra.avl --damper rud", "rudder:"),
        ("response supra.avl --damper rudder:", &states_of("rudder")),
        ("response supra.avl --damper=rudder:ps", "rudder:psi="),
        // T3700: a sweep's columns, quoted.
        (
            "sweep --summary swept.csv --first ",
            r"CL= trim\(flap\)= d\(CL\)/d\(Wing:\ tip\[1\].chord\)=",
        ),
        ("sweep --summary=swept.csv --first=tr", r"trim\(flap\)="),
        (r"sweep --summary swept.csv --best trim\(f", r"trim\(flap\)"),
        (
            "sweep --summary swept.csv --best CL --per ",
            r"alpha Wing:\ tip\[1\].chord",
        ),
        (
            r"sweep --summary swept.csv --best CL --per Wing:\ t",
            r"Wing:\ tip\[1\].chord",
        ),
        ("sweep --summary none.csv --best ", ""),
        ("sweep --summary nofile.csv --best ", ""),
        // T3716.
        ("sweep --summary=swept.csv --where ro", "row="),
        ("sweep few.toml --sensitivities all --sort Cm", "Cm Cmq Cma"),
        (
            "sweep few.toml --sensitivities all --columns=CL,Cn",
            "CL,Cn CL,Cnr",
        ),
        ("sweep none.toml --sensitivities all --sort ", ""),
        // T3923: first those after which more is to follow.
        (
            "sweep few.toml --sensitivities ",
            "WING. STAB. FIN. all shape Mach Sref Cref Bref Xref Yref Zref",
        ),
        (
            "sweep few.toml --sensitivities=WING.section1.c",
            "WING.section1.chord",
        ),
        ("sweep few.toml --sensitivities Sref,F", "Sref,FIN."),
        ("sweep blanks.toml --sensitivities V", r"Vertical\ tail."),
        (
            r"sweep blanks.toml --sensitivities Vertical\ tail.section2.ai",
            r"Vertical\ tail.section2.ainc",
        ),
        ("sweep none.toml --sensitivities ", ""),
        // Files for a value whose name holds colons, and no error.
        ("locus supra.avl --speed not", "notes.avl"),
        // Nothing for a missing file, or one that is no model.
        ("trim nofile.avl --cm-zero ", ""),
        ("trim notes.avl --cm-zero ", ""),
        // clap_complete's own answers, and files where no model is on the line.
        ("trim plane.avl --cm-z", "--cm-zero"),
        ("stl plane.avl --format o", "obj"),
        ("trim --cm-zero not", "notes.avl"),
    ];
    let mut ask = String::from(ZSH_ASK);
    for (line, _) in cases {
        ask.push_str(&format!("offers {}\n", line_quoted(line)));
    }
    let Some(got) = shell_answers("zsh", &["-f", "-c", ZSH_FIRST], &ask) else {
        return;
    };
    assert_eq!(got, cases.map(|(_, want)| want));
}

/// T3923: a step of a path that more is to follow goes in without a space
/// after it, and the last one with one, in bash and zsh.
#[cfg(unix)]
#[test]
fn a_space_follows_the_last_step_of_a_path_alone() {
    let lines = [
        ("sweep few.toml --sensitivities W", "WING."),
        ("sweep few.toml --sensitivities WING.section1.a", "a"),
        (
            "sweep few.toml --sensitivities WING.section1.ch",
            "WING.section1.chord ",
        ),
        ("sweep few.toml --sensitivities Sr", "Sref "),
        ("sweep few.toml --sensitivities all --sort CLf", "CLff "),
        ("trim supra.avl --control fl", "flap="),
    ];
    let mut ask = String::from(
        "compopt() { end=''; }\noffers() {\n  COMP_WORDS=(volar \"$@\"); COMP_CWORD=$#; \
         COMPREPLY=(); end=' '\n  _volar_names volar \"${COMP_WORDS[COMP_CWORD]}\"\n  \
         echo \"${COMPREPLY[*]}$end|\"\n}\n",
    );
    for (line, _) in lines {
        ask.push_str(&format!("offers {line}\n"));
    }
    let got = shell_answers("bash", &["--norc", "--noprofile"], &ask).expect("bash");
    for ((line, want), got) in lines.iter().zip(&got) {
        // Of several, each to be typed on, bash puts in none.
        if *want != "a" {
            assert_eq!(*got, format!("{want}|"), "{line}");
        }
    }
    let mut ask = ZSH_ASK.replace("<<<$got>>>", "<<<$BUFFER|>>>");
    assert_ne!(ask, ZSH_ASK);
    for (line, _) in lines {
        ask.push_str(&format!("offers {}\n", line_quoted(line)));
    }
    let Some(got) = shell_answers("zsh", &["-f", "-c", ZSH_FIRST], &ask) else {
        return;
    };
    for ((line, want), got) in lines.iter().zip(&got) {
        let typed = line.rfind(' ').unwrap() + 1;
        // What the two have in common: `ainc` and `aileron.`.
        let want = if *want == "a" {
            "WING.section1.ai"
        } else {
            want
        };
        assert_eq!(*got, format!("volar {}{want}|", &line[..typed]), "{line}");
    }
}

/// T3635: the lines of docs/cli-recipes.md that install the script, run in a home
/// folder of their own; a new shell there then offers a model's names. Unix
/// only: on Windows PowerShell's profile is the user's own wherever `HOME` is.
#[cfg(unix)]
#[test]
fn the_recipes_lines_install_the_script() {
    let home = models();
    let run = |shell: &str, args: &[&str], text: &str| -> Option<String> {
        std::fs::write(home.join("lines"), text).unwrap();
        let out = std::process::Command::new(shell)
            .args(args)
            .arg("lines")
            .current_dir(&home)
            .env("PATH", path_with_volar())
            .env("HOME", &home)
            .env("ZDOTDIR", &home)
            .env_remove("XDG_CONFIG_HOME")
            .output();
        let out = out.ok()?;
        assert!(out.status.success(), "{shell}: {out:?}");
        Some(String::from_utf8(out.stdout).unwrap())
    };
    let lines = |shell: &str| {
        let blocks = volar_testdata::doc_blocks("docs/cli-recipes.md", shell);
        let [lines] = &blocks[..] else {
            panic!("{shell}: {blocks:?}");
        };
        lines.clone()
    };
    let names = "aileron elevator rudder";

    assert_eq!(run("bash", &["--norc"], &lines("bash")).unwrap(), "");
    let ask = "COMP_WORDS=(volar trim plane.avl --cm-zero ''); COMP_CWORD=4; COMPREPLY=()\n\
               _volar_names volar '' --cm-zero; echo \"<<<${COMPREPLY[*]}>>>\"\n";
    let got = run("bash", &["-i"], ask).unwrap();
    assert!(got.contains(&format!("<<<{names}>>>")), "{got}");

    // A Mac's own completion folders may be writable for its group, on which
    // compinit asks a question.
    if cfg!(target_os = "linux") && run("zsh", &["-f"], &lines("zsh")).is_some() {
        let ask = ZSH_ASK.replace("zsh -f -i", "zsh -i");
        let ask = ask.replace("autoload -Uz compinit; compinit -u -D\n", "\n");
        let ask = ask.replace("source <(volar completions zsh)\n", "");
        assert!(!ask.contains("compinit") && !ask.contains("source"));
        let ask = format!("{ask}offers 'trim plane.avl --cm-zero '\n");
        assert_eq!(run("zsh", &["-f"], &ask).unwrap().trim(), names);
    }

    if run("fish", &["--no-config"], &lines("fish")).is_some() {
        let ask = "complete -C 'volar trim plane.avl --cm-zero '\n";
        let got = run("fish", &[], ask).unwrap();
        let got: Vec<&str> = got.split_whitespace().collect();
        assert_eq!(got.join(" "), names);
    }

    let there = std::process::Command::new("pwsh").arg("-Version").output();
    if there.is_ok() {
        // PowerShell runs a file by its extension.
        let file = home.join("lines.ps1");
        let pwsh = |args: &[&str], text: &str| {
            std::fs::write(&file, text).unwrap();
            let out = std::process::Command::new("pwsh")
                .args(args)
                .arg(&file)
                .current_dir(&home)
                .env("PATH", path_with_volar())
                .env("HOME", &home)
                .env_remove("XDG_CONFIG_HOME")
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        pwsh(&["-NoProfile", "-File"], &lines("powershell"));
        let ask = "$line = 'volar trim plane.avl --cm-zero '\n\
             $got = [System.Management.Automation.CommandCompletion]::CompleteInput($line, $line.Length, $null)\n\
             $got.CompletionMatches | ForEach-Object { $_.CompletionText }\n";
        let got = pwsh(&["-NonInteractive", "-File"], ask);
        let got: Vec<&str> = got.split_whitespace().collect();
        assert_eq!(got.join(" "), names);
    }

    if run("elvish", &["-norc"], &lines("elvish")).is_some() {
        // Only an Elvish in a terminal reads the file and has `edit:`.
        let rc = std::fs::read_to_string(home.join(".config/elvish/rc.elv")).unwrap();
        let ask = format!(
            "{ELVISH_EDIT}{rc}\n\
             echo ($edit:completion:arg-completer[volar] volar trim plane.avl --cm-zero '')\n"
        );
        assert_eq!(run("elvish", &["-norc"], &ask).unwrap().trim(), names);
    }
    std::fs::remove_dir_all(&home).unwrap();
}

/// `text` as one word of a POSIX shell.
#[cfg(unix)]
fn line_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Reads a file that holds the completion script outside of a terminal.
#[cfg(unix)]
const ZSH_FIRST: &str = "compdef() { : }; source ./$0";

/// zsh's `offers LINE`: a second zsh in a terminal of its own reads the
/// script, `volar LINE` is typed there, and what a Tab adds is printed.
#[cfg(unix)]
const ZSH_ASK: &str = r#"
zmodload zsh/zpty
offers() {
  local out
  zpty inner zsh -f -i
  zpty -w inner 'TMOUT=60; PS1=; stty -echo; autoload -Uz compinit; compinit -u -D
source <(volar completions zsh)
compadd() {
  if [[ ${@[1,(i)(-|--)]} != *-(O|A|D)\ * ]]; then
    local -a hits; builtin compadd -A hits "$@"; got+=($hits)
  fi
  builtin compadd "$@"
}
report() { got=(); zle complete-word; print -r -- "<<<$got>>>"; exit }
zle -N report; bindkey "^I" report; print READY'
  while zpty -r inner out; do [[ $out == *READY* && $out != *print* ]] && break; done
  zpty -w -n inner "volar $1"$'\t'
  while zpty -r inner out; do [[ $out == *'<<<'*'>>>'* ]] && break; done
  out=${out##*<<<}; print -r -- ${out%%>>>*}
  zpty -d inner
}
"#;

/// T3432, T3629: every option that takes a control or a design variable is in
/// the scripts, with the names it asks for.
#[test]
fn every_option_with_a_models_names_asks_for_them() {
    let script = |shell: &str| String::from_utf8(volar(&["completions", shell]).stdout).unwrap();
    let (bash, fish) = (script("bash"), script("fish"));
    let (zsh, power_shell) = (script("zsh"), script("powershell"));
    let elvish = script("elvish");
    let mut wanted = 0;
    for sub in Cli::command().get_subcommands() {
        for arg in sub.get_arguments() {
            let Some(long) = arg.get_long() else { continue };
            let value = arg.get_value_names().map_or("", |v| v[0].as_str());
            let kind = match (long, value) {
                ("design", "NAME=VAL") => "design=",
                ("vary", "VAR=FROM:TO:COUNT") => "vary=",
                ("loop", "STATE=GAIN" | "STATE=FROM:TO:COUNT") => "state=",
                ("damper", "CONTROL:STATE=GAIN") => "damper=",
                ("control", "NAME=DEG" | "NAME=LIST") => "control=",
                ("control", "NAME") => "control",
                (_, "CONTROL" | "CONTROL[=MIN:MAX]") => "control",
                ("skip", "NAME") if sub.get_name() == "stl" => "surface",
                ("first", "COLUMN=VALUE") => "column=",
                ("best", "COLUMN") => "column",
                ("per", "PARAMETER") => "parameter",
                ("where", "CONDITION") => "where=",
                ("sort", "NAME") => "output",
                ("columns", "NAME,...") => "outputs",
                ("sensitivities", "PATH,...") => "paths",
                // The files of `volar compare` are no models.
                ("case", _) if sub.get_name() == "compare" => continue,
                ("case", "N|all") => "cases",
                ("case", "N") => "case",
                ("design" | "control" | "case" | "skip" | "vary" | "loop" | "damper", _)
                | ("first" | "best" | "per" | "where" | "sort" | "columns" | "sensitivities", _)
                // `volar compare`, which has none of these, takes no column.
                | (_, "COLUMN" | "COLUMN=VALUE" | "PARAMETER" | "CONDITION" | "NAME" | "NAME,..." | "PATH,...") => {
                    panic!("{} --{long} {value}", sub.get_name())
                }
                _ => continue,
            };
            wanted += 1;
            let name = sub.get_name();
            let line =
                format!("subcommand {name}\" -l {long} -x -a \"(__fish_volar_names {kind})\"\n");
            assert!(fish.contains(&line), "{line}");
            let option = format!("{name}' '--{long}");
            let case = (bash.lines())
                .find(|l| l.ends_with(&format!(") kind='{kind}' ;;")))
                .unwrap();
            let (of, _) = case.trim().split_once(')').unwrap();
            assert!(of.split(" | ").any(|o| o == option), "{option}: {case}");
            let line = part(&zsh, &format!("\n({name})\n"), "\n(")
                .lines()
                .find(|l| l.contains(&format!("--{long}=[")))
                .unwrap();
            assert!(
                line.ends_with(&format!(":_volar_names {kind}' \\")),
                "{line}"
            );
            let line = format!("        '{name} --{long}' {{ '{kind}' }}\n");
            assert!(power_shell.contains(&line), "{line}");
            let line = format!("\n    &'{name} --{long}'='{kind}'\n");
            assert!(elvish.contains(&line), "{line}");
        }
    }
    assert!(wanted > 40, "{wanted}");
    assert_eq!(
        fish.matches(" -x -a \"(__fish_volar_names ").count(),
        wanted
    );
    assert_eq!(bash.matches("' '--").count(), wanted);
    assert_eq!(zsh.matches(":_volar_names ").count(), wanted);
    let kinds = part(&elvish, "\nvar volar-kinds = [", "\n]\n");
    assert_eq!(kinds.lines().count(), 1 + wanted);
    let kinds = part(&power_shell, "    $kind = switch", "\n    }\n");
    assert_eq!(kinds.matches("' { '").count(), wanted);
}

/// T3432: what the scripts run: a name per line, and nothing but exit code 1
/// for a file that can't be read or for other words. No help names it.
#[test]
fn names_of_a_model() {
    let dir = models();
    let file = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let ask = |args: &[&str]| {
        let out = volar(args);
        assert!(out.stderr.is_empty(), "{out:?}");
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
        )
    };
    let (plane, testdes) = (file("plane.avl"), file("testdes.avl"));
    let said = |text: &str| (0, text.to_string());
    let none = (1, String::new());
    assert_eq!(
        ask(&["__names", "control", &plane]),
        said("aileron\nelevator\nrudder\n")
    );
    assert_eq!(
        ask(&["__names", "control=", &plane]),
        said("aileron=\nelevator=\nrudder=\n")
    );
    assert_eq!(
        ask(&["__names", "design", &testdes]),
        said("Des1\nDes2\nDes3\nDes4\nDes5\n")
    );
    assert_eq!(ask(&["__names", "design", &plane]), said(""));
    assert_eq!(ask(&["__names", "control", &file("nofile.avl")]), none);
    // T3671: the names that `volar grid` itself takes, a shared one once.
    let own = "alpha=\nbeta=\nwx=\nwy=\nwz=\nmach=\nxref=\n";
    let more = said(&format!("{own}aileron=\nelevator=\nrudder=\n"));
    assert_eq!(ask(&["__names", "vary=", &plane]), more);
    let designs = std::fs::read_to_string(&testdes).unwrap();
    assert!(designs.contains("Des2") && designs.contains("Des1"));
    std::fs::write(dir.join("shared.avl"), designs.replace("Des2", "mach")).unwrap();
    let more = said(&format!("{own}Des1=\nDes3=\nDes4=\nDes5=\n"));
    assert_eq!(ask(&["__names", "vary=", &file("shared.avl")]), more);
    for no_model in ["nofile.avl", "notes.avl"] {
        assert_eq!(ask(&["__names", "vary=", &file(no_model)]), said(own));
    }
    for name in own.lines() {
        let vary = format!("--vary={name}0:0.1:2");
        assert_eq!(ask(&["grid", &plane, &vary, "-q"]).0, 0, "{name}");
    }
    // T3685: the states that the loops themselves take, whatever the file.
    let states = STATES.replace(' ', "\n") + "\n";
    for file in ["plane.avl", "notes.avl"].map(file) {
        assert_eq!(ask(&["__names", "state=", &file]), said(&states));
    }
    for (command, value) in [("bode", "no=1"), ("locus", "no=0:1:2")] {
        let out = volar(&[command, &plane, &format!("--loop={value}")]);
        let refusal = String::from_utf8(out.stderr).unwrap();
        let of = refusal.split_once(" is none of ").unwrap().1;
        let of = of.lines().next().unwrap().replace(", ", "= ") + "=";
        assert_eq!(of, STATES, "{command}");
    }
    let supra = file("supra.avl");
    // T3695: a damper's controls, and the states of the one that is typed, each
    // of which the option takes.
    let controls = "flap:\naileron:\nelevator:\nrudder:\n";
    let rudder = states_of("rudder").replace(' ', "\n") + "\n";
    for (typed, want) in [
        ("", controls),
        ("rud", controls),
        ("fin:", controls),
        (":", controls),
        ("rudder:", &rudder),
        ("rudder:x=-2", &rudder),
    ] {
        assert_eq!(
            ask(&["__names", "damper=", &supra, typed]),
            said(want),
            "{typed}"
        );
    }
    assert_eq!(ask(&["__names", "damper=", &supra]), said(controls));
    let runs = concat!(env!("CARGO_MANIFEST_DIR"), "/../../reference/avl-3.52/runs");
    let whole = format!("{runs}/supra.avl");
    for name in rudder.lines() {
        let damper = format!("--damper={name}0");
        let input = ["--control=flap", "--step=1", "--time=0.1"];
        let out = volar(&["response", &whole, input[0], input[1], input[2], &damper]);
        // A rudder moves nothing in the plane of symmetry: no loop, but a name.
        let refusal = String::from_utf8(out.stderr).unwrap();
        assert!(
            out.status.success() || refusal.contains("\"rudder\" does not move "),
            "{name}: {refusal}"
        );
    }
    // T3639: surfaces and bodies without the blanks around them, each once,
    // and the cases of a .run file or of the one beside a model.
    let bd = "WING\nHorizontal tail\nVertical tail\nFuse pod\n";
    assert_eq!(ask(&["__names", "surface", &file("bd.avl")]), said(bd));
    let twice = std::fs::read_to_string(dir.join("plane.avl")).unwrap();
    assert_eq!(twice.matches("\nSTAB").count(), 1);
    std::fs::write(dir.join("twice.avl"), twice.replace("\nSTAB", "\n  WING  ")).unwrap();
    assert_eq!(
        ask(&["__names", "surface", &file("twice.avl")]),
        said("WING\nFIN\n")
    );
    assert_eq!(ask(&["__names", "case", &supra]), said("1\n2\n3\n4\n5\n"));
    assert_eq!(
        ask(&["__names", "cases", &supra]),
        said("1\n2\n3\n4\n5\nall\n")
    );
    assert_eq!(
        ask(&["__names", "case", &file("seven.run")]),
        said("1\n2\n3\n4\n5\n6\n7\n")
    );
    std::fs::write(dir.join("empty.run"), "no case\n").unwrap();
    assert_eq!(ask(&["__names", "cases", &file("empty.run")]), said(""));
    // T3700: a sweep's columns, from its first line alone, each of which the
    // command itself takes.
    let swept = file("swept.csv");
    let outputs = "CL\ntrim(flap)\nd(CL)/d(Wing: tip[1].chord)\n";
    for (kind, want) in [
        ("column", outputs.to_string()),
        ("column=", outputs.replace('\n', "=\n")),
        ("parameter", "alpha\nWing: tip[1].chord\n".to_string()),
    ] {
        assert_eq!(ask(&["__names", kind, &swept]), said(&want), "{kind}");
    }
    let rows = "0,1,0.5,0.1,2,\n0,2,-0.5,-0.1,-2,\n1,1,-0.5,-0.1,-2,\n1,2,0.5,0.1,2,\n";
    let whole = [SWEPT, rows].concat();
    std::fs::write(dir.join("whole.csv"), &whole).unwrap();
    std::fs::write(dir.join("windows.csv"), whole.replace('\n', "\r\n")).unwrap();
    std::fs::write(dir.join("header.csv"), SWEPT.trim_end()).unwrap();
    for name in ["windows.csv", "header.csv"] {
        assert_eq!(ask(&["__names", "column", &file(name)]), said(outputs));
    }
    let whole = file("whole.csv");
    for column in outputs.lines() {
        let first = format!("{column}=0");
        for pick in [["--first", &first], ["--best", column]] {
            for parameter in ["alpha", "Wing: tip[1].chord"] {
                let given = ["sweep", "--summary", &whole];
                let (code, text) = ask(&[&given[..], &pick, &["--per", parameter]].concat());
                assert_eq!(code, 0, "{pick:?} {parameter}");
                assert!(text.starts_with(SWEPT) && text.lines().count() > 1);
            }
        }
    }
    // T3716: the same for a condition, `row` among them, each of which one takes.
    let conditions = format!(
        "alpha=\nWing: tip[1].chord=\n{}row=\n",
        outputs.replace('\n', "=\n")
    );
    assert_eq!(ask(&["__names", "where=", &swept]), said(&conditions));
    for column in conditions.lines() {
        let fits = column.replace('=', ">=-9");
        let given = ["sweep", "--summary", &whole, "--best", "CL", "--where"];
        let (code, text) = ask(&[&given[..], &[&fits]].concat());
        assert_eq!((code, text.lines().count()), (0, 2), "{column}");
    }
    // A sweep file's outputs: the columns that the sensitivities themselves
    // print, also of a case that trims, and as a list without those it has.
    let few = file("few.toml");
    let lines = |text: &str| text.replace(' ', "\n") + "\n";
    for kind in ["output", "outputs"] {
        assert_eq!(ask(&["__names", kind, &few]), said(&lines(OUTPUTS)));
    }
    let more = lines(OUTPUTS).replace("CL\n", "").replace("CY\n", "");
    let more: String = more.lines().map(|n| format!("CY,CL,{n}\n")).collect();
    for typed in ["CY,CL,", "CY,CL,Cm", "CY,CL,CL"] {
        assert_eq!(ask(&["__names", "outputs", &few, typed]), said(&more));
    }
    let trimmed = format!("{runs}/supra.avl");
    std::fs::write(
        dir.join("trims.toml"),
        FEW.replace("plane.avl", &trimmed.replace('\\', "/")),
    )
    .unwrap();
    for name in ["few.toml", "trims.toml"] {
        let path = file(name);
        let (_, offered) = ask(&["__names", "output", &path]);
        let (code, csv) = ask(&["sweep", &path, "-q", "--sensitivities", "Sref"]);
        assert_eq!(code, 0, "{name}");
        let header = csv.lines().next().unwrap();
        let printed = header
            .split(',')
            .filter_map(|c| c.strip_prefix("d(")?.strip_suffix(')'));
        assert_eq!(
            printed.collect::<Vec<_>>(),
            offered.lines().collect::<Vec<_>>(),
            "{name}"
        );
        assert!(
            (name == "few.toml") == (offered == lines(OUTPUTS)),
            "{offered}"
        );
        let sort = offered.lines().last().unwrap();
        let (code, _) = ask(&[
            "sweep",
            &path,
            "-q",
            "--sensitivities",
            "Sref",
            "--columns",
            "CY,CL,Cm",
            "--sort",
            sort,
        ]);
        assert_eq!(code, 0, "{name}");
    }
    // T3923: the steps lead to every path that `all` stands for, each once, and
    // the command takes them all by their names; a run case holds some of its
    // own. One list for each model: with blanks, with a run case, with neither.
    for (name, paths, held) in [
        ("few.toml", 99, ""),
        ("blanks.toml", 0, ""),
        ("trims.toml", 0, "Mach"),
    ] {
        let path = file(name);
        let steps = |typed: &str| -> Vec<String> {
            let (code, text) = ask(&["__names", "paths", &path, typed]);
            assert_eq!(code, 0, "{name} {typed}");
            text.lines().map(str::to_string).collect()
        };
        assert_eq!(steps("")[..2], ["all", "shape"]);
        let (mut open, mut found) = (steps("")[2..].to_vec(), Vec::new());
        while let Some(step) = open.pop() {
            if step.ends_with('.') {
                let next = steps(&step);
                assert!(next.iter().all(|n| n.starts_with(&step)), "{step}");
                assert!(!next.is_empty() && !next.contains(&step), "{step}");
                open.extend(next);
            } else {
                found.push(step);
            }
        }
        let first = |paths: &str| -> Vec<String> {
            let quick = ["--tol", "1", "--columns", "CL"];
            let (_, csv) = ask(&[
                &["sweep", &path, "-q", "--sensitivities", paths],
                &quick[..],
            ]
            .concat());
            let rows = csv.lines().skip(1);
            rows.map(|l| l.split(',').next().unwrap().to_string())
                .collect()
        };
        let mut all = first("all");
        assert!(paths == 0 || all.len() == paths, "{name}: {}", all.len());
        assert!(all.len() > 90, "{name}: {}", all.len());
        assert_eq!(first(&found.join(",")), found, "{name}");
        assert!(held.is_empty() || !steps("").contains(&held.to_string()));
        all.sort();
        found.sort();
        assert_eq!(found, all, "{name}");
    }
    // A path that the list has is not offered again, nor the words for many.
    let bref: String = ([
        "Mach", "Bref", "Xref", "Yref", "Zref", "WING.", "STAB.", "FIN.",
    ]
    .iter())
    .map(|n| format!("Cref,Sref,{n}\n"))
    .collect();
    assert_eq!(ask(&["__names", "paths", &few, "Cref,Sref,"]), said(&bref));
    assert_eq!(ask(&["__names", "paths", &few, "WING.section9."]), said(""));
    for words in [
        ["case", &plane],
        ["column", &plane],
        ["column=", &file("none.csv")],
        ["parameter", &file("nofile.csv")],
        ["parameter=", &swept],
        ["where", &swept],
        ["where=", &file("none.csv")],
        ["output", &file("none.toml")],
        ["output", &plane],
        ["output=", &few],
        ["paths=", &few],
        ["paths", &plane],
        ["path", &few],
        ["outputs", &file("nofile.toml")],
        ["control", &swept],
        ["case", &file("nofile.run")],
        ["case=", &supra],
        ["surface=", &plane],
        ["vary", &plane],
        ["state", &plane],
        ["damper", &plane],
        ["damper=", &file("notes.avl")],
        ["body", &plane],
    ] {
        assert_eq!(ask(&["__names", words[0], words[1]]), none, "{words:?}");
    }
    assert_eq!(ask(&["__names", "control"]), none);
    assert_eq!(ask(&["__names"]), none);
    assert_eq!(ask(&["__names", "control", &plane, "", &plane]), none);
    std::fs::remove_dir_all(&dir).unwrap();
    let help = String::from_utf8(volar(&["--help"]).stdout).unwrap();
    assert!(!help.contains("__names"), "{help}");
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
            Shell::Bash | Shell::Fish => without_names(&text).to_string(),
            Shell::Zsh => without_zsh_names(&text),
            _ => panic!("{name}"),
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
        "induced-drag",
        "other-drag",
        "speed-polar",
        "own-speed",
        "damping",
        "autorotation",
        "cm-zero",
        "cg",
        "extend-polars",
        "refine",
        "at-cl",
        "at-speed",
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
