//! T2923: tools/vscode_tests.py, which runs the extension's tests in a real
//! VS Code, in a folder of its own with shell scripts in npm's, npx's and
//! xvfb-run's place. Linux only, as the other tests that need python3.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;
use volar_testdata::{doc_text, test_id, workspace_root, write_program};

/// What the stand-in for `npx vscode-test` does: it notes its arguments and
/// what it finds, and answers as mocha does. The set "main" has three tests,
/// of which "b (two)" fails when it runs alone, "stand-in" one that fails
/// and "no-program" one that hangs.
const NPX: &str = r#"#!/bin/bash
echo "$* | $(ls server | tr '\n' ' ')| $VOLAR_TEST_CODE | $NODE_OPTIONS$ELECTRON_RUN_AS_NODE" >> "$NOTES"
[ -d "$VOLAR_TEST_PROFILE" ] || exit 9
case "$*" in
*"--label main"*"--grep nothing"*) printf '\n\n  0 passing (1ms)\n' ;;
*"--label main"*"--grep a.c/d\$"*) printf '    ✔ a.c/d\n\n  1 passing (5s)\n' ;;
*"--label main"*"--grep b \\(two\\)\$"*) printf '    1) b (two)\n\n  0 passing (5s)\n  1 failing\n\n  1) S\n       b (two):\n     Error: alone\n'; exit 1 ;;
*"--label main"*"--grep"*) printf '    ✔ c\n\n  1 passing (5s)\n' ;;
*"--label main"*) printf '  S\n    ✔ a.c/d (12ms)\n    ✔ b (two) (1200ms)\n    ✔ c\n\n  3 passing (5s)\n' ;;
*stand-in*) printf '    1) d\n\n  0 passing (5s)\n  1 failing\n\n  1) S\n       d:\n     Error: x\n'; exit 1 ;;
*) sleep 60 & echo $! > "$NOTES.pid"; wait ;;
esac
"#;

/// A copy of the repository's parts that the script needs, and the stand-ins.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-vscode-{}-{name}", test_id()));
    let write = |path: &str, text: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_program(&path, text);
    };
    let script = std::fs::read_to_string(workspace_root().join("tools/vscode_tests.py")).unwrap();
    write("repo/tools/vscode_tests.py", &script);
    write("repo/editors/vscode/node_modules/a", "");
    write("repo/target/release/volar", "v");
    write("repo/target/release/volar-lsp", "l");
    write("code", "");
    write("bin/npx", NPX);
    write("bin/npm", "#!/bin/sh\nmkdir -p out\n");
    write(
        "bin/xvfb-run",
        "#!/bin/bash\necho \"screen $1 $2 ${3#npx}\" >> \"$NOTES\"\nwhile [ \"$(basename \"$1\")\" != npx ]; do shift; done\nexec \"$@\"\n",
    );
    dir
}

/// The script's exit code, output (its folder as `DIR`), error output and the notes.
fn script(dir: &Path, args: &[&str]) -> (i32, String, String, String) {
    let (path, notes) = (std::env::var("PATH").unwrap(), dir.join("notes"));
    let _ = std::fs::remove_file(&notes);
    let out = Command::new("python3")
        .arg(dir.join("repo/tools/vscode_tests.py"))
        .args(["--logs", dir.join("logs").to_str().unwrap()])
        .args(args)
        .env("PATH", format!("{}:{path}", dir.join("bin").display()))
        .env("NOTES", &notes)
        .env("NODE_OPTIONS", "--inspect")
        .env("ELECTRON_RUN_AS_NODE", "1")
        .env_remove("VOLAR_TEST_CODE")
        .env_remove("PYTHONUNBUFFERED")
        .output()
        .expect("run python3");
    let text = |b: Vec<u8>| {
        String::from_utf8(b)
            .unwrap()
            .replace(dir.to_str().unwrap(), "DIR")
    };
    let notes = std::fs::read(&notes).unwrap_or_default();
    (
        out.status.code().unwrap(),
        text(out.stdout),
        text(out.stderr),
        text(notes),
    )
}

#[test]
fn a_set_or_one_test_with_the_programs_beside_the_extension() {
    let dir = folder("set");
    let code = dir.join("code");
    let (rc, out, err, notes) = script(&dir, &["main", "--code", code.to_str().unwrap()]);
    assert_eq!(
        (rc, out.as_str(), err.as_str()),
        (0, "main: 3 passing, 0 failing (DIR/logs/main.log)\n", "")
    );
    assert_eq!(
        notes,
        "screen -a DIR/bin/npx vscode-test\nvscode-test --label main | volar volar-lsp | DIR/code | \n"
    );
    // Nothing is left behind.
    let extension = dir.join("repo/editors/vscode");
    assert!(!extension.join("server").exists() && !extension.join("out").exists());

    // One test on a small screen; a `server` that was there is used and stays.
    std::fs::create_dir(extension.join("server")).unwrap();
    std::fs::write(extension.join("server/mine"), "").unwrap();
    let (rc, out, _, notes) = script(&dir, &["main", "--grep", "the c", "--screen", "1024x768"]);
    assert_eq!(
        (rc, out.as_str()),
        (0, "main: 1 passing, 0 failing (DIR/logs/main.log)\n")
    );
    assert_eq!(
        notes,
        "screen -a -s -screen 0 1024x768x24\nvscode-test --label main --grep the c | mine |  | \n"
    );
    assert!(extension.join("server/mine").exists() && !extension.join("out").exists());

    // No test of that name is no success.
    let (rc, out, ..) = script(&dir, &["main", "--grep", "nothing"]);
    assert_eq!(rc, 1);
    assert!(
        out.ends_with("no test ran: none has \"nothing\" in its name\n"),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn failures_are_shown_and_each_test_runs_alone() {
    let dir = folder("each");
    let (rc, out, ..) = script(&dir, &[]);
    assert_eq!(rc, 1);
    assert_eq!(
        out,
        "main: 3 passing, 0 failing (DIR/logs/main.log)\n\
         stand-in: 0 passing, 1 failing (DIR/logs/stand-in.log)\n  1) S\n       d:\n     Error: x\n"
    );
    let (rc, out, _, notes) = script(&dir, &["main", "--each", "--cpus", "1"]);
    assert_eq!(rc, 1);
    assert_eq!(
        out,
        "main: 3 passing, 0 failing (DIR/logs/main.log)\n  \
         fails alone: b (two) (DIR/logs/main-2.log)\nmain: each of 3 run alone\n"
    );
    assert_eq!(notes.lines().filter(|l| l.contains("--grep")).count(), 3);
    // The logs of the tests that pass alone go.
    let mut logs: Vec<_> = std::fs::read_dir(dir.join("logs"))
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    logs.sort();
    assert_eq!(logs, ["main-2.log", "main.log", "stand-in.log"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_run_that_hangs_is_stopped_with_what_it_started() {
    let dir = folder("hang");
    let (rc, out, ..) = script(&dir, &["no-program", "--timeout", "2"]);
    assert_eq!(rc, 1);
    assert_eq!(
        out,
        "no-program: 0 passing, 0 failing, stopped after 2 s (DIR/logs/no-program.log)\n"
    );
    let pid = std::fs::read_to_string(dir.join("notes.pid")).unwrap();
    // Gone, or ended and waiting for its parent to ask (state Z).
    let state = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).unwrap_or_default();
    assert!(state.is_empty() || state.contains(") Z "), "{state}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_is_missing_or_misspelt_is_named() {
    let dir = folder("missing");
    for (args, words) in [
        (
            vec!["mian"],
            "no set \"mian\" (the sets are main, stand-in, no-program)",
        ),
        (
            vec!["--screen", "small"],
            "--screen \"small\" is not a size such as 1024x768",
        ),
        (
            vec!["--screen", "0x768"],
            "--screen \"0x768\" is not a size such as 1024x768",
        ),
        (vec!["--cpus", "0"], "--cpus needs at least 1"),
        (vec!["--code", "/no/code"], "no VS Code at /no/code"),
        (
            vec!["--programs", "/no"],
            "no /no/volar: cargo build --release -p volar-lsp -p volar-cli",
        ),
    ] {
        let (rc, out, err, notes) = script(&dir, &args);
        assert_eq!((rc, out.as_str(), notes.as_str()), (2, "", ""), "{args:?}");
        assert!(err.ends_with(&format!("{words}\n")), "{args:?}: {err}");
    }
    let extension = dir.join("repo/editors/vscode");
    assert!(!extension.join("server").exists());
    std::fs::remove_dir_all(extension.join("node_modules")).unwrap();
    let (rc, _, err, _) = script(&dir, &[]);
    assert_eq!(
        (rc, err.as_str()),
        (
            2,
            "vscode_tests.py: no editors/vscode/node_modules: run npm install there first\n"
        )
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_sets_are_the_extensions_and_the_readme_names_the_script() {
    let sets = doc_text("editors/vscode/.vscode-test.mjs");
    let labels: Vec<_> = sets
        .lines()
        .filter_map(|l| l.trim().strip_prefix("label: \"")?.strip_suffix("\","))
        .collect();
    let script = doc_text("tools/vscode_tests.py");
    assert!(
        script.contains(&format!("SETS = (\"{}\")\n", labels.join("\", \""))),
        "{labels:?}"
    );
    let readme = doc_text("editors/vscode/README.md");
    assert!(readme.contains("tools/vscode_tests.py"));
    for option in ["--code", "--grep", "--each", "--screen"] {
        assert!(
            readme.contains(option) && script.contains(option),
            "{option}"
        );
    }
}
