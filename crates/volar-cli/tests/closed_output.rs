//! T3591: a command whose output nobody reads to its end (`| head -3`) ends
//! quietly with the exit code of its work; one whose output can't be written
//! (a full disk) says so and ends with exit code 1. Every command that prints
//! has a line here. T3595: messages that nobody can read end nothing.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use volar_testdata::{doc_text, runs_dir, workspace_root};

/// Command lines that print, the first word the command's.
const LINES: [&str; 46] = [
    "check vanilla.avl",
    "check vanilla.avl --json",
    "check vanilla.avl plane.avl --json",
    "check vanilla.avl plane.avl --controls --limits --names --airfoils",
    "check testdes.avl --designs",
    "check --avl-text vanilla.avl",
    "check refused.avl --json",
    "mass bd.mass",
    "mass bd.mass --json",
    "mass missing.mass --json",
    "fmt vanilla.avl",
    "runcases bd.run",
    "runcases bd.run --json",
    "runcases missing.run --json",
    "stl vanilla.avl --info --json",
    "diff-mrf fs.txt fs.txt",
    "diff-mrf fs.txt other.txt",
    "compare a.json b.json",
    "compare a.json b.json --json",
    "compare a.csv b.csv",
    "solve plane.avl",
    "solve plane.avl --json",
    "solve plane.avl --mrf out --force",
    "derivs plane.avl",
    "hinge plane.avl",
    "modes plane.avl",
    "modes plane.avl --json",
    "trim plane.avl",
    "trim plane.avl --json",
    "shear plane.avl",
    "run plane.run",
    "loads plane.avl",
    "survey plane.avl --line 0,0,1:1,0,1:3",
    "pressures vanilla.avl",
    "grid plane.avl --vary alpha=0:4:3",
    "response plane.avl --control elevator --step 1",
    "bode plane.avl --control elevator",
    "locus plane.avl --speed 10:20:3",
    "polars polar.avl --alpha=0,2",
    "stall polar.avl --alpha=0:2:2",
    "sweep a.toml",
    "sweep a.toml --dry-run",
    "sweep --summary a.csv",
    "replay plane.avl oper.keys",
    "airfoil 2412",
    "completions bash",
];

/// Command lines with messages, for the tests of standard error.
const TOLD: [&str; 14] = [
    "runcases bd.run --needs-trim",
    "stl vanilla.avl --info",
    "stl plane.avl",
    "solve missing.avl",
    "loads missing.avl",
    "fmt --check vanilla.avl",
    "sweep a.toml --progress",
    "sweep missing.toml",
    "grid plane.avl --vary alpha=0:4:3 --progress",
    "replay plane.avl oper.keys --progress",
    "polars polar.avl --alpha=0,30",
    "check refused.avl",
    "diff-mrf fs.txt missing.txt",
    "airfoil 24012 -o n.dat --force",
];

/// A folder with what the command lines read.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-{name}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
        "vanilla.avl",
        "vanilla.run",
        "sd7037.dat",
        "plane.avl",
        "plane.run",
        "plane.mass",
        "testdes.avl",
        "bd.avl",
        "bd.run",
        "bd.mass",
        "fuseBD.dat",
        "ag35.dat",
        "ag36.dat",
        "ag37.dat",
    ] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(runs_dir().join("test.avl"), dir.join("polar.avl")).unwrap();
    let polars = workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("test.run", "polar.run"),
        ("test.polars", "polar.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
    ] {
        std::fs::copy(polars.join(from), dir.join(to)).unwrap();
    }
    let mrf = workspace_root().join("reference/outputs/vanilla/mrf/fs-1.txt");
    let mrf = std::fs::read_to_string(mrf).unwrap();
    std::fs::write(dir.join("fs.txt"), &mrf).unwrap();
    let last = mrf.trim_end().rfind('\n').unwrap();
    std::fs::write(dir.join("other.txt"), &mrf[..=last]).unwrap();
    std::fs::write(dir.join("refused.avl"), "only a title\n").unwrap();
    std::fs::write(dir.join("oper.keys"), "oper\nx\n\nquit\n").unwrap();
    let sweep = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpha\"\n\
                 values = [0, 2]\n\n[output]\ncolumns = [\"CL\"]\n";
    std::fs::write(dir.join("a.toml"), sweep).unwrap();
    for (line, file) in [
        ("solve plane.avl --json", "a.json"),
        ("solve plane.avl --alpha=2 --json", "b.json"),
        ("grid plane.avl --vary alpha=0:4:3", "a.csv"),
        ("grid plane.avl --vary alpha=0:4:3 --fast", "b.csv"),
    ] {
        let out = volar(&dir, line).output().unwrap();
        assert!(out.status.success(), "{line}");
        std::fs::write(dir.join(file), out.stdout).unwrap();
    }
    // Its JSON says whether it replaced a file, as it does from now on.
    assert!(volar(&dir, "stl vanilla.avl").status().unwrap().success());
    dir
}

fn volar(dir: &PathBuf, line: &str) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_volar"));
    c.current_dir(dir)
        .args(line.split(' '))
        .stdin(Stdio::null());
    c
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn every_command_has_a_line() {
    let page = doc_text("docs/cli.md");
    let commands: BTreeSet<&str> = page
        .lines()
        .filter_map(|l| l.strip_prefix("## `volar ")?.strip_suffix('`'))
        .collect();
    let here: BTreeSet<&str> = LINES.iter().map(|l| l.split(' ').next().unwrap()).collect();
    assert_eq!(here, commands);
}

#[test]
fn a_reader_that_leaves_changes_nothing_else() {
    let dir = folder("closed");
    for line in LINES {
        let whole = volar(&dir, line).output().unwrap();
        assert!(!whole.stdout.is_empty(), "{line}: {}", stderr(&whole));
        let mut child = volar(&dir, line)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(child.stdout.take());
        let left = child.wait_with_output().unwrap();
        assert_eq!(
            left.status.code(),
            whole.status.code(),
            "{line}: {}",
            stderr(&left)
        );
        assert_eq!(stderr(&left), stderr(&whole), "{line}");
    }
    assert!(dir.join("out").join("ft-1.txt").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Linux's /dev/full takes nothing, as a full disk.
#[cfg(target_os = "linux")]
#[test]
fn output_that_cannot_be_written_is_an_error() {
    let dir = folder("full");
    for line in LINES {
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let out = volar(&dir, line)
            .stdout(full)
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        let err = stderr(&out);
        assert_eq!(out.status.code(), Some(1), "{line}: {err}");
        assert!(
            err.ends_with("volar: can't write the output: No space left on device (os error 28)\n"),
            "{line}: {err}"
        );
        assert_eq!(err.matches("No space left").count(), 1, "{line}: {err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3595: standard error closed, alone and with standard output, as after
/// `2>&1 | head -1`: the exit code stays, standard output is whole and so are
/// the files.
#[test]
fn a_reader_of_the_messages_that_leaves_changes_nothing_else() {
    let dir = folder("closed-err");
    for line in LINES.iter().chain(&TOLD) {
        let whole = volar(&dir, line).output().unwrap();
        assert!(!TOLD.contains(line) || !whole.stderr.is_empty(), "{line}");
        for both in [false, true] {
            let mut child = volar(&dir, line)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            drop(child.stderr.take());
            if both {
                drop(child.stdout.take());
            }
            let left = child.wait_with_output().unwrap();
            assert_eq!(
                left.status.code(),
                whole.status.code(),
                "{line}, both {both}"
            );
            assert!(both || left.stdout == whole.stdout, "{line}");
        }
    }
    for (line, file) in [
        ("polars polar.avl --alpha=0,2 -o a.polars", "a.polars"),
        (
            "sweep a.toml -o all.csv --parquet all.parquet",
            "all.parquet",
        ),
        ("stl vanilla.avl -o a.stl", "a.stl"),
        ("fmt plane.avl --write", "plane.avl"),
    ] {
        let original = std::fs::read(dir.join("plane.avl")).unwrap();
        let mut texts = Vec::new();
        for closed in [false, true] {
            let mut child = volar(&dir, line).stderr(Stdio::piped()).spawn().unwrap();
            if closed {
                drop(child.stderr.take());
            }
            let out = child.wait_with_output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{line}, closed {closed}");
            texts.push(std::fs::read(dir.join(file)).unwrap());
            std::fs::write(dir.join("plane.avl"), &original).unwrap();
            for made in [file, "all.csv", "plane.avl.bak"] {
                if made != "plane.avl" && dir.join(made).exists() {
                    std::fs::remove_file(dir.join(made)).unwrap();
                }
            }
        }
        assert!(texts[0] == texts[1] && !texts[0].is_empty(), "{line}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `> log 2>&1` on a full disk: exit code 1, not a program that breaks off.
#[cfg(target_os = "linux")]
#[test]
fn messages_that_cannot_be_written_end_nothing() {
    let dir = folder("full-err");
    let full = || {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).open("/dev/full").unwrap()
    };
    for line in LINES.iter().chain(&TOLD) {
        let whole = volar(&dir, line).output().unwrap();
        let told = volar(&dir, line).stderr(full()).output().unwrap();
        assert_eq!(told.status.code(), whole.status.code(), "{line}");
        assert!(told.stdout == whole.stdout, "{line}");
        let status = volar(&dir, line)
            .stdout(full())
            .stderr(full())
            .status()
            .unwrap();
        let code = if whole.stdout.is_empty() {
            whole.status.code()
        } else {
            Some(1)
        };
        assert_eq!(status.code(), code, "{line}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
