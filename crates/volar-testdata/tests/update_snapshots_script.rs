//! T3055: tools/update_snapshots.py, which rewrites the tests' snapshots, on
//! a small repository of its own with a shell script in cargo's place. Linux
//! only, as the other tests that need python3.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;
use volar_testdata::{test_id, workspace_root, write_program};

const READS: &str = "if std::env::var_os(\"VOLAR_UPDATE_SNAPSHOTS\").is_some() {}\n";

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

fn program(path: &Path, commands: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_program(path, &format!("#!/bin/sh\n{commands}\n"));
}

/// A repository `repo` with the files `files` committed, and beside it a
/// `cargo` that notes its arguments and names one test program, which runs
/// `commands` in `crates/one`.
fn folder(name: &str, files: &[(&str, &str)], commands: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-snapshots-{}-{name}", test_id()));
    let repo = dir.join("repo");
    for (path, text) in files {
        write(&repo.join(path), text);
    }
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    program(&dir.join("test"), commands);
    let home = repo.join("crates/one");
    let message = format!(
        "{{\"reason\":\"compiler-artifact\",\"manifest_path\":{:?},\"target\":{{\
         \"kind\":[\"test\"],\"name\":\"a\",\"src_path\":{:?}}},\
         \"profile\":{{\"test\":true}},\"executable\":{:?}}}",
        home.join("Cargo.toml"),
        home.join("tests/a.rs"),
        dir.join("test"),
    );
    let noted = format!("echo \"$*\" > '{}'", dir.join("cargo.txt").display());
    program(
        &dir.join("bin/cargo"),
        &format!("{noted}\necho '{message}'"),
    );
    dir
}

/// The script's exit code, output and error output.
fn script(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let path = std::env::var("PATH").unwrap();
    let out = Command::new("python3")
        .arg(workspace_root().join("tools/update_snapshots.py"))
        .args(args)
        .env("VOLAR_SNAPSHOTS_ROOT", dir.join("repo"))
        .env("PATH", format!("{}:{path}", dir.join("bin").display()))
        .env_remove("VOLAR_UPDATE_SNAPSHOTS")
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

const FILES: [(&str, &str); 6] = [
    ("crates/one/tests/a.rs", READS),
    // The doc comment alone names it, so this one writes nothing.
    ("crates/one/tests/b.rs", "//! VOLAR_UPDATE_SNAPSHOTS=1\n"),
    ("crates/two/src/inner/c.rs", READS),
    (
        "crates/one/tests/old.json",
        "{\"modes\": [{\"re\": 1, \"was\": []}, {\"re\": 2, \"was\": {}}], \"same\": null}\n",
    ),
    ("crates/one/tests/text.csv", "a,b\n"),
    ("crates/one/tests/mine.txt", "committed\n"),
];

const WRITES: &str = "\
test \"$VOLAR_UPDATE_SNAPSHOTS\" = 1 || exit 1
echo '{\"modes\": [{\"re\": 1, \"pair\": 3}, {\"re\": 2.5, \"pair\": 4}], \"same\": null}' > tests/old.json
echo a,c > tests/text.csv
echo '{}' > tests/new.json";

const SAID: &str = "\
crates/one/tests/new.json (new file)
crates/one/tests/old.json
  new: modes[].pair (2 times)
  changed: modes[].re (1 times)
  gone: modes[].was (2 times)
crates/one/tests/text.csv
3 snapshots changed
";

#[test]
fn the_changed_snapshots_and_their_keys() {
    let dir = folder("keys", &FILES, WRITES);
    let repo = dir.join("repo");
    // A change of one's own is no snapshot's.
    write(&repo.join("crates/one/tests/mine.txt"), "by hand\n");
    write(&repo.join("notes.txt"), "by hand\n");
    let (code, out, err) = script(&dir, &[]);
    assert_eq!((code, &*out, &*err), (0, SAID, ""));
    let cargo = std::fs::read_to_string(dir.join("cargo.txt")).unwrap();
    assert_eq!(
        cargo,
        "test --release --package=one --package=two --lib --test=a \
         --no-run --message-format=json\n"
    );
    let text = |name: &str| std::fs::read_to_string(repo.join("crates/one/tests").join(name));
    assert_eq!(text("text.csv").unwrap(), "a,c\n");
    assert_eq!(text("mine.txt").unwrap(), "by hand\n");
    // Again: they are as the tests write them.
    let (code, out, err) = script(&dir, &[]);
    assert_eq!((code, &*out, &*err), (0, "0 snapshots changed\n", ""));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_check_puts_them_back() {
    let dir = folder("check", &FILES, WRITES);
    let repo = dir.join("repo");
    let (code, out, err) = script(&dir, &["--check"]);
    let advice = "run tools/update_snapshots.py and look at its changes\n";
    assert_eq!((code, &*out, &*err), (1, SAID, advice));
    for (path, text) in FILES {
        assert_eq!(std::fs::read_to_string(repo.join(path)).unwrap(), text);
    }
    assert!(!repo.join("crates/one/tests/new.json").exists());
    // With a change of one's own it could not: git would take that back too.
    write(&repo.join("crates/one/tests/mine.txt"), "by hand\n");
    let (code, out, err) = script(&dir, &["--check"]);
    let want = "--check needs a tree without changes: crates/one/tests/mine.txt\n";
    assert_eq!((code, &*out, &*err), (1, "", want));
    std::fs::remove_dir_all(dir).unwrap();

    let dir = folder("clean", &FILES, "true");
    let (code, out, err) = script(&dir, &["--check"]);
    assert_eq!((code, &*out, &*err), (0, "0 snapshots changed\n", ""));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_it_refuses() {
    // A test that fails although it wrote its file: its words are shown.
    let dir = folder("fails", &FILES, &format!("{WRITES}\necho not this; exit 1"));
    let (code, out, err) = script(&dir, &[]);
    assert_eq!((code, &*err), (1, "a test failed even so\n"));
    assert!(out.starts_with(SAID) && out.contains("not this"), "{out}");
    let (code, _, err) = script(&dir, &["--all"]);
    assert_eq!((code, &*err), (1, "usage: update_snapshots.py [--check]\n"));
    program(&dir.join("bin/cargo"), "exit 101");
    let (code, _, err) = script(&dir, &[]);
    assert_eq!((code, &*err), (1, "the tests don't build\n"));
    std::fs::remove_dir_all(dir).unwrap();
    for (name, file, want) in [
        (
            "module",
            ("crates/one/tests/common/mod.rs", READS),
            "crates/one/tests/common/mod.rs writes snapshots, but is neither in src/ nor a \
             test of its own\n",
        ),
        (
            "none",
            ("crates/one/tests/a.rs", "fn main() {}\n"),
            "no test reads VOLAR_UPDATE_SNAPSHOTS\n",
        ),
    ] {
        let dir = folder(name, &[file], "true");
        let (code, out, err) = script(&dir, &[]);
        assert_eq!((code, &*out, &*err), (1, "", want));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
