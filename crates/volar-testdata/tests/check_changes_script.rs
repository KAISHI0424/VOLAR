//! T3642: tools/check_changes.py, which runs a branch's changed tests with
//! musl, with Windows' line ends and against the snapshots, and (T3644) the
//! Python package's and the extension's, on a small repository of its own with
//! shell scripts in the place of cargo, npm, the virtual environment's Python
//! and VS Code: which it picks, and that a part that fails, or whose tools are
//! missing, makes it fail and is named in its last line, whatever comes after
//! it. Linux only, as the other tests that need python3.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

use std::path::{Path, PathBuf};
use std::process::Command;
use volar_testdata::{test_id, workspace_root, write_program};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=a", "-c", "user.email=a@b.invalid"])
        .args(args)
        .output()
        .expect("run git");
    assert!(out.status.success(), "{args:?}: {out:?}");
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The files of the first commit.
const FILES: [(&str, &str); 14] = [
    ("python/volar-py/tests/test_a.py", "a\n"),
    ("editors/vscode/a.ts", "a\n"),
    ("crates/volar-lsp/src/run.rs", "// first\n"),
    ("crates/volar-testdata/src/lib.rs", "// first\n"),
    // As the real one, it runs its own part with Windows' line ends.
    (
        "tools/vscode_tests.py",
        "import os, sys\nsys.exit(os.system(os.environ['CODE'] + ' ' + ' '.join(sys.argv[1:])) >> 8)\n",
    ),
    ("pages/page.md", "a\n"),
    ("pages/other.md", "a\n"),
    ("crates/one/src/lib.rs", "// pages/page.md\n"),
    ("crates/one/tests/changed.rs", "// first\n"),
    ("crates/one/tests/reader.rs", "// reads pages/page.md\n"),
    ("crates/one/tests/other.rs", "// reads pages/other.md\n"),
    ("crates/two/tests/common/mod.rs", "// first\n"),
    ("crates/two/tests/takes.rs", "mod common;\n"),
    (
        "crates/two/tests/snapshot.rs",
        "// std::env::var_os(\"VOLAR_UPDATE_SNAPSHOTS\")\n",
    ),
];

/// A repository with [`FILES`] as branch `first`, then a commit that changes
/// the paths `changed`, and a `cargo`, an `npm`, a virtual environment's
/// Python and a VS Code (`code`) that note their arguments and run `commands`
/// with the part's name in `$part`.
fn folder(name: &str, changed: &[&str], commands: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-check-{}-{name}", test_id()));
    let repo = dir.join("repo");
    for (path, text) in FILES {
        write(&repo.join(path), text);
    }
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    git(&repo, &["branch", "first"]);
    for path in changed {
        let was = std::fs::read_to_string(repo.join(path)).unwrap_or_default();
        write(&repo.join(path), &format!("{was}// more\n"));
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "second"]);
    let cargo = dir.join("bin/cargo");
    std::fs::create_dir_all(cargo.parent().unwrap()).unwrap();
    // The snapshots' part runs the test programs that cargo names itself.
    write_program(&dir.join("test"), "#!/bin/sh\n");
    let home = repo.join("crates/two");
    let message = format!(
        "{{\"reason\":\"compiler-artifact\",\"manifest_path\":{:?},\"target\":{{\
         \"kind\":[\"test\"],\"name\":\"snapshot\",\"src_path\":{:?}}},\
         \"profile\":{{\"test\":true}},\"executable\":{:?}}}",
        home.join("Cargo.toml"),
        home.join("tests/snapshot.rs"),
        dir.join("test"),
    );
    // A page with Windows' line ends says that the part is the one with them.
    let ends = format!(
        "[ $(tr -dc '\\r' < '{}' | wc -c) = 0 ] || part=$part-crlf\n",
        repo.join("pages/other.md").display()
    );
    let note = format!(
        "echo \"$part: $*\" >> '{}'\n{commands}\n",
        dir.join("cargo.txt").display()
    );
    let script = format!(
        "#!/bin/sh\n\
         case \"$*\" in *--target=*) part=musl;; build*) part=build;; \
         *--test=*--no-run*) part=snapshots;; *--test=*) part=crlf;; *--doc) exit 0;; *) part=cli;; esac\n\
         {note}case \"$*\" in *--no-run*) echo '{message}';; esac\n",
    );
    write_program(&cargo, &script);
    let python = dir.join("venv/bin/python");
    std::fs::create_dir_all(python.parent().unwrap()).unwrap();
    // It has the modules it is asked for.
    let build =
        "case \"$*\" in -c*) exit 0;; *maturin*) part=python-build;; *) part=python;; esac\n";
    write_program(&python, &format!("#!/bin/sh\n{build}{ends}{note}"));
    write_program(
        &dir.join("bin/npm"),
        &format!("#!/bin/sh\npart=unit\n{ends}{note}"),
    );
    let code = "case \"$*\" in *--crlf*) part=vscode-crlf;; *) part=vscode;; esac\n";
    write_program(&dir.join("code"), &format!("#!/bin/sh\n{code}{note}"));
    dir
}

/// The script's exit code, output (without the parts' times) and error output.
fn script(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let path = std::env::var("PATH").unwrap();
    let path = format!("{}:{path}", dir.join("bin").display());
    run_script(dir, args, &path)
}

fn run_script(dir: &Path, args: &[&str], path: &str) -> (i32, String, String) {
    let out = Command::new("python3")
        .arg(workspace_root().join("tools/check_changes.py"))
        .args(args)
        .env("VOLAR_CHECK_ROOT", dir.join("repo"))
        .env("PATH", path)
        .env("VIRTUAL_ENV", dir.join("venv"))
        .env("CODE", dir.join("code"))
        .env("CARGO_TARGET_DIR", "/programs")
        // Not set on GitHub's machines: with it, Python writes in order anyway.
        .env_remove("PYTHONUNBUFFERED")
        .output()
        .expect("run python3");
    // "musl: passed, 0 min 01 s", "musl: failed (exit code 1), 0 min 01 s, LOG".
    let untimed = |line: &str| match line.split_once(" min ") {
        None => format!("{line}\n"),
        Some((before, after)) => {
            let (before, minutes) = before.rsplit_once(", ").unwrap();
            let (seconds, after) = after.split_at(4);
            assert!(minutes.parse::<u32>().is_ok() && seconds.ends_with(" s"));
            assert!(seconds[..2].parse::<u32>().unwrap() < 60, "{line}");
            format!("{before}{after}\n")
        }
    };
    let said = String::from_utf8(out.stdout).unwrap();
    (
        out.status.code().unwrap(),
        said.lines().map(untimed).collect(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// The parts that ran, in turn, and each one's line of [`noted`].
fn parts(dir: &Path) -> Vec<String> {
    let part = |l: &str| l.split_once(':').unwrap().0.to_string();
    noted(dir).lines().map(part).collect()
}

fn noted(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("cargo.txt")).unwrap_or_default()
}

/// The changed tests, one that takes in a changed folder and one that reads
/// a changed page, each in the parts it belongs to.
#[test]
fn what_a_branch_changed_runs() {
    let changed = [
        "pages/page.md",
        "crates/one/tests/changed.rs",
        "crates/one/tests/new.rs",
        "crates/two/tests/common/mod.rs",
    ];
    let dir = folder("runs", &changed, "echo a run of $part");
    let logs = dir.join("logs");
    let (code, out, err) = script(&dir, &["first", "--logs", logs.to_str().unwrap()]);
    let said = "3 changed tests, 1 that read a changed file\n\
                musl: passed\ncrlf: passed\nsnapshots: passed\nall passed\n";
    assert_eq!((code, &*out, &*err), (0, said, ""));
    let own = "--test=changed --test=new --test=takes";
    let crates = "--package=one --package=two";
    let test = "test --release --no-fail-fast";
    let readers = "--test=changed --test=new --test=reader --test=takes";
    assert_eq!(
        noted(&dir),
        format!(
            "musl: {test} --target=x86_64-unknown-linux-musl {crates} {own}\n\
             crlf: {test} {crates} {readers}\n\
             snapshots: test --release --package=two --test=snapshot --no-run --message-format=json\n"
        )
    );
    let log = std::fs::read_to_string(logs.join("musl.txt")).unwrap();
    assert_eq!(log, "a run of musl\n");
    std::fs::remove_dir_all(dir).unwrap();

    // Only a page: nothing for musl. Nothing at all: the snapshots alone.
    for (name, changed, want) in [
        ("page", &["pages/page.md"][..], "crlf snapshots"),
        ("tests", &["crates/volar-testdata/src/lib.rs"], "snapshots"),
        ("nothing", &[], "snapshots"),
    ] {
        let dir = folder(name, changed, "true");
        let (code, out, err) = script(&dir, &["first"]);
        assert_eq!((code, &*err), (0, ""), "{out}");
        assert_eq!(parts(&dir).join(" "), want, "{name}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Each part's failure, alone and all together, is the script's: the other
/// parts still run, and the last line names the ones that failed.
#[test]
fn a_part_that_fails_is_named() {
    for (failing, code) in [
        (&["musl"][..], 101),
        (&["crlf"], 101),
        (&["snapshots"], 101),
        (&["musl", "crlf", "snapshots"], 2),
    ] {
        let cases = failing.join("|");
        let commands = format!(
            "case $part in {cases}) echo 'test in::a ... FAILED'; echo 'test b ... ok'\n\
             printf 'failures:\\n    in::a\\n    c\\n'; exit {code};; esac"
        );
        let dir = folder(
            &failing.join("-"),
            &["crates/one/tests/changed.rs"],
            &commands,
        );
        let logs = dir.join("logs");
        let (got, out, err) = script(&dir, &["first", "--logs", logs.to_str().unwrap()]);
        assert_eq!((got, &*err), (1, ""), "{out}");
        let last = format!("FAILED: {}", failing.join(", "));
        assert_eq!(out.lines().last().unwrap(), last);
        assert_eq!(noted(&dir).lines().count(), 3, "every part ran");
        for part in ["musl", "crlf", "snapshots"] {
            let log = logs.join(format!("{part}.txt"));
            let line = if !failing.contains(&part) {
                format!("\n{part}: passed\n")
            } else if part == "snapshots" {
                // Its script says so itself, with an exit code of 1.
                let says = "    the tests don't build";
                format!(
                    "\n{part}: failed (exit code 1), {}\n{says}\n",
                    log.display()
                )
            } else {
                let tests = "    in::a\n    c";
                format!(
                    "\n{part}: failed (exit code {code}), {}\n{tests}\n",
                    log.display()
                )
            };
            assert!(out.contains(&line), "{line}{out}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// T3644: the Python package's and the extension's tests run when their
/// folder, or a crate they are built from, changed: the programs first, then
/// each in turn, then each with Windows' line ends. T3653: and every test of
/// the programs' crates with a crate's source.
#[test]
fn the_other_packages_tests() {
    let python = ["python-build", "python", "python-crlf"];
    let editor = ["unit", "vscode", "unit-crlf", "vscode-crlf"];
    for (name, changed, of_python, of_editor, of_cli) in [
        (
            "python",
            "python/volar-py/tests/test_a.py",
            true,
            false,
            false,
        ),
        ("editor", "editors/vscode/a.ts", false, true, false),
        ("server", "crates/volar-lsp/src/run.rs", false, true, true),
        ("source", "crates/one/src/lib.rs", true, true, true),
    ] {
        let dir = folder(name, &[changed], "true");
        let (code, out, err) = script(&dir, &["first"]);
        assert_eq!((code, &*err), (0, ""), "{out}");
        let ran = parts(&dir);
        let mut want = vec!["build"];
        want.extend(python.iter().filter(|_| of_python));
        want.extend(editor.iter().filter(|_| of_editor));
        want.extend(["cli"].iter().filter(|_| of_cli));
        want.push("snapshots");
        let mut sorted = ran.clone();
        sorted.sort_unstable();
        let mut all = want.clone();
        all.sort_unstable();
        assert_eq!(sorted, all, "{name}");
        // The first and the last, and every one with other line ends after every one without.
        assert_eq!((&*ran[0], &*ran[ran.len() - 1]), ("build", "snapshots"));
        let first = ran.iter().position(|p| p.ends_with("-crlf")).unwrap();
        let rest = &ran[first..ran.len() - 1];
        assert!(rest.iter().all(|p| p.ends_with("-crlf")), "{ran:?}");
        for part in want {
            assert!(
                out.contains(&format!("\n{part}: passed\n")),
                "{part}: {out}"
            );
        }
        let noted = noted(&dir);
        for (line, runs) in [
            (
                "build: build --release --package=volar-cli --package=volar-lsp",
                true,
            ),
            (
                "cli: test --release --package=volar-cli --package=volar-lsp --no-run --message-format=json-render-diagnostics",
                of_cli,
            ),
            (
                "python-build: -m maturin develop --release --manifest-path python/volar-py/Cargo.toml",
                of_python,
            ),
            (
                "python-crlf: -m pytest -q -W error::UserWarning python/volar-py/tests",
                of_python,
            ),
            (
                "unit-crlf: --prefix editors/vscode run test:unit",
                of_editor,
            ),
            (
                "vscode: --programs=/programs/release --cpus=2 main stand-in no-program",
                of_editor,
            ),
            (
                "vscode-crlf: --programs=/programs/release --crlf main stand-in no-program",
                of_editor,
            ),
        ] {
            assert_eq!(noted.lines().any(|l| l == line), runs, "{line}\n{noted}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// T3644: how the other test programs name a failed test, a program that
/// doesn't build, and tools that aren't there.
#[test]
fn the_other_packages_failures() {
    let source = &["crates/one/src/lib.rs"];
    let fails = "case $part in\n\
        python-crlf) echo 'FAILED python/volar-py/tests/test_a.py::test_b - x'; exit 1;;\n\
        unit) echo 'not ok 3 - a table'; exit 1;;\n\
        vscode) printf '  1 failing\n\n  1) results panel\n       a file\n         no table:\n\n      Error: 2\n\n  2) a hook:\n\n'; exit 1;;\nesac";
    let dir = folder("words", source, fails);
    let logs = dir.join("logs");
    let (code, out, err) = script(&dir, &["first", "--logs", logs.to_str().unwrap()]);
    assert_eq!((code, &*err), (1, ""), "{out}");
    for (part, test) in [
        ("python-crlf", "python/volar-py/tests/test_a.py::test_b"),
        ("unit", "a table"),
        ("vscode", "results panel: a file: no table\n    a hook"),
    ] {
        let log = logs.join(format!("{part}.txt"));
        let line = format!(
            "\n{part}: failed (exit code 1), {}\n    {test}\n",
            log.display()
        );
        assert!(out.contains(&line), "{line}{out}");
    }
    let last = "FAILED: unit, vscode, python-crlf";
    assert_eq!(out.lines().last().unwrap(), last, "in the parts' order");
    std::fs::remove_dir_all(dir).unwrap();

    let dir = folder("build", source, "[ $part != build ] || exit 1");
    let (code, out, _) = script(&dir, &["first"]);
    assert_eq!(code, 1);
    assert_eq!(parts(&dir), ["build", "cli", "snapshots"]);
    for part in ["python", "python-crlf", "unit", "vscode", "vscode-crlf"] {
        let line = format!("\n{part}: not run, the programs don't build\n");
        assert!(out.contains(&line), "{line}{out}");
    }
    let last = "FAILED: build, unit, vscode, python, python-crlf, unit-crlf, vscode-crlf";
    assert_eq!(out.lines().last().unwrap(), last);
    std::fs::remove_dir_all(dir).unwrap();

    // Neither npm nor maturin: only what the scripts themselves need.
    let dir = folder("tools", source, "true");
    std::fs::remove_file(dir.join("bin/npm")).unwrap();
    std::fs::remove_file(dir.join("venv/bin/python")).unwrap();
    let find = |name: &str| -> PathBuf {
        let path = std::env::var_os("PATH").unwrap();
        let mut all = std::env::split_paths(&path).map(|p| p.join(name));
        all.find(|p| p.is_file()).expect(name)
    };
    for name in ["git", "tr", "wc", "python3"] {
        std::os::unix::fs::symlink(find(name), dir.join("bin").join(name)).unwrap();
    }
    let (code, out, err) = run_script(&dir, &["first"], dir.join("bin").to_str().unwrap());
    assert_eq!((code, &*err), (1, ""), "{out}");
    assert_eq!(parts(&dir), ["build", "cli", "snapshots"]);
    let python = "it needs a virtual environment with maturin and pytest (VIRTUAL_ENV)";
    for (part, why) in [
        ("python", python),
        ("python-crlf", python),
        ("unit", "it needs npm"),
        ("vscode-crlf", "it needs npm"),
    ] {
        let line = format!("\n{part}: not run, {why}\n");
        assert!(out.contains(&line), "{line}{out}");
    }
    let last = "FAILED: unit, vscode, python, python-crlf, unit-crlf, vscode-crlf";
    assert_eq!(out.lines().last().unwrap(), last);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3789: without a BASE the script goes on from the last commit on which
/// everything passed, whichever working tree that was in.
#[test]
fn from_the_last_commit_that_passed() {
    let fail = "case $part in crlf) [ ! -e \"$FAIL\" ] || exit 1;; esac";
    let dir = folder("last", &["pages/page.md"], &fail.replace("$FAIL", "fail"));
    let repo = dir.join("repo");
    std::fs::write(repo.join(".git/info/exclude"), "fail\n").unwrap();
    let hash = |what: &str| {
        let out = Command::new("git")
            .current_dir(&repo)
            .args(["rev-parse", what])
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    let refused = |want: &str| {
        let (code, out, err) = script(&dir, &[]);
        assert_eq!((code, &*out, &*err), (1, "", want));
    };
    refused("no commit has passed here yet: name a BASE\n");
    // One that failed is not kept.
    std::fs::write(repo.join("fail"), "").unwrap();
    assert_eq!(script(&dir, &["first"]).0, 1);
    refused("no commit has passed here yet: name a BASE\n");
    std::fs::remove_file(repo.join("fail")).unwrap();
    assert_eq!(script(&dir, &["first"]).0, 0);
    let first = hash("HEAD");
    // The next commit's change alone: the page's reader ran before.
    let commit = |path: &str| {
        write(&repo.join(path), "// next\n");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "next"]);
    };
    commit("crates/one/tests/changed.rs");
    let logs = dir.join("logs");
    let (code, out, err) = script(&dir, &["--logs", logs.to_str().unwrap()]);
    let said = format!(
        "since {}, the last commit that passed\n1 changed tests, 0 that read a changed file\n\
         musl: passed\ncrlf: passed\nsnapshots: passed\nall passed\n",
        &first[..12]
    );
    assert_eq!((code, &*out, &*err), (0, &*said, ""));
    assert!(logs.join("musl.txt").is_file());
    // It is kept for the other working trees too, and nothing is new now.
    let second = hash("HEAD");
    let (_, out, _) = script(&dir, &[]);
    let since = format!(
        "since {}, the last commit that passed\n0 changed",
        &second[..12]
    );
    assert!(out.starts_with(&since), "{out}");
    let other = dir.join("other");
    git(&repo, &["worktree", "add", "-q", other.to_str().unwrap()]);
    let out = Command::new("python3")
        .arg(workspace_root().join("tools/check_changes.py"))
        .env("VOLAR_CHECK_ROOT", &other)
        .env(
            "PATH",
            format!(
                "{}:{}",
                dir.join("bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.starts_with(&since), "{said}");
    // A branch without that commit asks for a BASE.
    git(&repo, &["checkout", "-q", "first"]);
    commit("crates/one/tests/other.rs");
    let short = &second[..12];
    refused(&format!(
        "the last commit that passed, {short}, is not in this branch: name a BASE\n"
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_it_refuses() {
    let dir = folder("refuses", &["pages/page.md"], "true");
    let usage = "usage: check_changes.py [BASE] [--logs DIR]\n";
    for args in [
        &["first", "second"][..],
        &["first", "second", "--logs", "a"],
        &["first", "--logs"],
        &["--help"],
        &["no-such-commit"],
    ] {
        let (code, out, err) = script(&dir, args);
        assert_eq!((code, &*out), (1, ""), "{args:?}");
        assert!(err.ends_with(usage), "{args:?}: {err}");
    }
    // The line ends' part would lose a change of one's own.
    write(&dir.join("repo/pages/page.md"), "by hand\n");
    let (code, out, err) = script(&dir, &["first"]);
    let says = "needs a working tree without changes\n";
    assert_eq!((code, &*out, &*err), (1, "", says));
    assert_eq!(noted(&dir), "", "nothing ran");
    std::fs::remove_dir_all(dir).unwrap();
}
