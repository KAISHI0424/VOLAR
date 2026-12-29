//! T3642: tools/check_changes.py, which runs a branch's changed tests with
//! musl, with Windows' line ends and against the snapshots, on a small
//! repository of its own with a shell script in cargo's place: which tests it
//! picks, and that a part that fails makes it fail and is named in its last
//! line, whatever comes after it. Linux only, as the other tests that need
//! python3.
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
const FILES: [(&str, &str); 9] = [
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
/// the paths `changed`, and a `cargo` that notes its arguments and runs
/// `commands` with the part's name in `$part`.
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
    let script = format!(
        "#!/bin/sh\n\
         case \"$*\" in *--target=*) part=musl;; *--no-run*) part=snapshots;; *) part=crlf;; esac\n\
         echo \"$part: $*\" >> '{}'\n{commands}\n\
         [ $part != snapshots ] || echo '{message}'\n",
        dir.join("cargo.txt").display()
    );
    write_program(&cargo, &script);
    dir
}

/// The script's exit code, output and error output.
fn script(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let path = std::env::var("PATH").unwrap();
    let out = Command::new("python3")
        .arg(workspace_root().join("tools/check_changes.py"))
        .args(args)
        .env("VOLAR_CHECK_ROOT", dir.join("repo"))
        .env("PATH", format!("{}:{path}", dir.join("bin").display()))
        // Not set on GitHub's machines: with it, Python writes in order anyway.
        .env_remove("PYTHONUNBUFFERED")
        .output()
        .expect("run python3");
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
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
        "crates/one/src/lib.rs",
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
        ("source", &["crates/one/src/lib.rs"], "snapshots"),
        ("nothing", &[], "snapshots"),
    ] {
        let dir = folder(name, changed, "true");
        let (code, out, err) = script(&dir, &["first"]);
        assert_eq!((code, &*err), (0, ""), "{out}");
        let parts: Vec<String> = (noted(&dir).lines())
            .map(|l| l.split_once(':').unwrap().0.to_string())
            .collect();
        assert_eq!(parts.join(" "), want, "{name}");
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

#[test]
fn what_it_refuses() {
    let dir = folder("refuses", &["pages/page.md"], "true");
    let usage = "usage: check_changes.py BASE [--logs DIR]\n";
    for args in [
        &[][..],
        &["first", "second"],
        &["--logs", "a"],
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
