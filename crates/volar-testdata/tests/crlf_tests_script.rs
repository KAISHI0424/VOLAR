//! T2810: tools/crlf_tests.py, which runs tests with the text files as
//! Windows checks them out, on a small repository of its own with a shell
//! script in cargo's place. Linux only, as the other tests that need python3.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;
use volar_testdata::{test_id, workspace_root, write_program};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=a", "-c", "user.email=a@b.invalid"])
        .args(args)
        .output()
        .expect("run git");
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn write(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Each file as committed, and whether Windows checks it out with CR LF.
const FILES: [(&str, &[u8], bool); 11] = [
    (
        ".gitattributes",
        b"data/** -text\n*.snap text eol=lf\n",
        true,
    ),
    ("pages/page.md", b"a\nb\n\nc", true),
    ("pages/p\u{e9}.md", b"\xc3\xa9\n", true),
    ("runs/a.avl", b"T\n0.0\n", true),
    ("runs/old.avl", b"T\r\n0.0\r\n", false),
    ("data/stored.txt", b"a\n", false),
    ("tests/a.snap", b"a\n", false),
    ("src/lib.rs", b"fn a() {}\n", false),
    ("run.sh", b"exit 0\n", false),
    ("tool.mjs", b"#!/usr/bin/env node\n1;\n", false),
    ("picture.bin", b"\x00\x01\n\x00", false),
];

/// A repository `repo` with [`FILES`] committed, and beside it a `cargo`
/// that notes its arguments, keeps the files as it sees them in `seen` and
/// then runs `commands`.
fn folder(name: &str, commands: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-crlf-{}-{name}", test_id()));
    let repo = dir.join("repo");
    for (path, text, _) in FILES {
        write(&repo.join(path), text);
    }
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    let cargo = dir.join("bin/cargo");
    let (noted, seen) = (dir.join("cargo.txt"), dir.join("seen"));
    let script = format!(
        "#!/bin/sh\necho \"$*\" > '{}'\ncp -r . '{}'\n{commands}\n",
        noted.display(),
        seen.display()
    );
    std::fs::create_dir_all(cargo.parent().unwrap()).unwrap();
    write_program(&cargo, &script);
    dir
}

/// The script's exit code, output and error output.
fn script(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let path = std::env::var("PATH").unwrap();
    let out = Command::new("python3")
        .arg(workspace_root().join("tools/crlf_tests.py"))
        .args(args)
        .env("VOLAR_CRLF_ROOT", dir.join("repo"))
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

/// The files of `repo` are as committed, for git and byte for byte.
fn assert_restored(repo: &Path) {
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
    for (path, text, _) in FILES {
        assert_eq!(std::fs::read(repo.join(path)).unwrap(), text, "{path}");
    }
}

#[test]
fn the_tests_see_what_windows_checks_out() {
    let dir = folder("runs", "echo tested");
    let (code, out, err) = script(&dir, &["-p", "one", "--test", "a"]);
    let said = "4 files with CR LF line ends\ntested\n";
    assert_eq!((code, &*out, &*err), (0, said, ""));
    assert_eq!(
        std::fs::read_to_string(dir.join("cargo.txt")).unwrap(),
        "test --release --no-fail-fast -p one --test a\n"
    );
    for (path, text, windows) in FILES {
        let want = if windows {
            let lines: Vec<&[u8]> = text.split(|&b| b == b'\n').collect();
            lines.join(&b"\r\n"[..])
        } else {
            text.to_vec()
        };
        assert_eq!(
            std::fs::read(dir.join("seen").join(path)).unwrap(),
            want,
            "{path}"
        );
    }
    assert_restored(&dir.join("repo"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// The files come back after a failed test, one that writes a file git
/// knows, and a stop from outside.
#[test]
fn the_files_come_back() {
    for (name, commands, want) in [
        ("fails", "exit 101", 101),
        ("writes", "echo mine > pages/page.md", 0),
        ("stopped", "kill -TERM $PPID; sleep 1", 143),
        ("interrupted", "kill -INT $PPID; sleep 1", 130),
    ] {
        let dir = folder(name, commands);
        let (code, _, err) = script(&dir, &["-p", "one"]);
        assert_eq!((code, &*err), (want, ""), "{name}");
        assert_restored(&dir.join("repo"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// T3544: `--run` runs another program, from the PATH or by its path from the
/// root, with its own arguments and exit code.
#[test]
fn any_other_program() {
    let dir = folder("other", "exit 7");
    // By its name, by its path, and one from the root of the repository.
    let bin = dir.join("bin");
    std::fs::copy(bin.join("cargo"), bin.join("checker")).unwrap();
    let whole = bin.join("checker").to_str().unwrap().to_string();
    for name in ["checker", "../bin/checker", &whole] {
        let (code, out, err) = script(&dir, &["--run", name, "--test", "a b"]);
        let said = "4 files with CR LF line ends\n";
        assert_eq!((code, &*out, &*err), (7, said, ""), "{name}");
        let noted = std::fs::read_to_string(dir.join("cargo.txt")).unwrap();
        assert_eq!(noted, "--test a b\n", "{name}");
        let page = std::fs::read(dir.join("seen/pages/page.md")).unwrap();
        assert_eq!(page, b"a\r\nb\r\n\r\nc");
        assert_restored(&dir.join("repo"));
        std::fs::remove_file(dir.join("cargo.txt")).unwrap();
        std::fs::remove_dir_all(dir.join("seen")).unwrap();
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_it_refuses() {
    let dir = folder("refuses", "true");
    let (code, out, err) = script(&dir, &[]);
    let usage = "usage: crlf_tests.py CARGO TEST ARGUMENTS..., or --run PROGRAM ARGUMENTS...\n";
    assert_eq!((code, &*out, &*err), (1, "", usage));
    assert_eq!(script(&dir, &["--run"]), (1, String::new(), usage.into()));
    for name in ["volar-no-such", "./cargo", "/volar-no-such/cargo"] {
        let (code, out, err) = script(&dir, &["--run", name, "-q"]);
        let says = format!("no program {name}\n");
        assert_eq!((code, &*out, &*err), (1, "", &*says));
    }
    assert_restored(&dir.join("repo"));
    // A change of one's own would be lost.
    for path in ["pages/page.md", "new.txt"] {
        let file = dir.join("repo").join(path);
        write(&file, b"by hand\n");
        let (code, out, err) = script(&dir, &["-p", "one"]);
        let says = "needs a working tree without changes\n";
        assert_eq!((code, &*out, &*err), (1, "", says), "{path}");
        assert_eq!(std::fs::read(&file).unwrap(), b"by hand\n");
        git(&dir.join("repo"), &["checkout", "--", "."]);
    }
    assert!(!dir.join("cargo.txt").exists(), "no test ran");
    std::fs::remove_dir_all(dir).unwrap();
}
