//! T2789: `volar check --avl-text` prints what AVL 3.52 prints while it
//! loads the file: every scenario file of `tests/data/startup/load-text.txt`
//! (recorded AVL loads, T1056) byte for byte, exit code 2 and nothing on
//! standard output where VOLAR does not have all of the text, exit code 1
//! where the plain check refuses the file, with its message.

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{runs_dir, test_id, workspace_root};

fn check(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("check")
        .args(args)
        .output()
        .unwrap()
}

/// The records of `load-text.txt`: `=== PATH N`, then N bytes and a line end.
fn records(all: &[u8]) -> Vec<(String, &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < all.len() {
        let end = at + all[at..].iter().position(|&b| b == b'\n').unwrap();
        let head = std::str::from_utf8(&all[at..end]).unwrap();
        let (path, n) = head.strip_prefix("=== ").unwrap().rsplit_once(' ').unwrap();
        let n: usize = n.parse().unwrap();
        out.push((path.to_string(), &all[end + 1..end + 1 + n]));
        at = end + 2 + n;
    }
    out
}

#[test]
fn every_recorded_load() {
    let data = workspace_root().join("tests/data");
    let all = std::fs::read(data.join("startup/load-text.txt")).unwrap();
    let (mut equal, mut partial, mut refused) = (0, 0, 0);
    for (path, avl) in records(&all) {
        let file = data.join(&path);
        let (dir, name) = (file.parent().unwrap(), file.file_name().unwrap());
        let name = name.to_str().unwrap();
        let out = check(dir, &["--avl-text", name]);
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        match out.status.code() {
            Some(0) => {
                assert!(out.stdout == avl, "{path}");
                assert_eq!(err, "", "{path}");
                equal += 1;
            }
            Some(2) => {
                assert_eq!(out.stdout, b"", "{path}");
                let start = format!("volar check: {name}:");
                let end = "; VOLAR does not have all of AVL's text\n";
                assert!(err.starts_with(&start) && err.ends_with(end), "{err}");
                partial += 1;
            }
            code => {
                assert_eq!((code, &out.stdout[..]), (Some(1), &b""[..]), "{path}");
                assert_eq!(err.as_bytes(), check(dir, &[name]).stderr, "{path}");
                refused += 1;
            }
        }
    }
    assert_eq!((equal, partial, refused), (387, 19, 3));
}

/// AVL names the file as it was typed; one that can't be read or that AVL
/// refuses gives the plain check's message.
#[test]
fn the_name_as_given_and_refused_files() {
    let runs = runs_dir();
    let own = check(&runs, &["--avl-text", "vanilla.avl"]).stdout;
    let given = runs.join("vanilla.avl").display().to_string();
    let full = check(&workspace_root(), &["--avl-text", &given]).stdout;
    let head = |name: &str| format!("\n Reading file: {name}  ...\n").into_bytes();
    let rest = own.strip_prefix(&head("vanilla.avl")[..]).unwrap();
    assert_eq!(full, [head(&given), rest.to_vec()].concat());

    let dir = std::env::temp_dir().join(format!("volar-avl-text-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("title.avl"), "only a title\n").unwrap();
    for name in ["title.avl", "missing.avl"] {
        let out = check(&dir, &["--avl-text", name]);
        assert_eq!((out.status.code(), &out.stdout[..]), (Some(1), &b""[..]));
        assert_eq!(out.stderr, check(&dir, &[name]).stderr, "{name}");
        assert!(!out.stderr.is_empty(), "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The text goes with no other option, and a sweep file has none.
#[test]
fn alone() {
    let runs = runs_dir();
    let options = "json controls designs airfoils limits names solve";
    let mut all: Vec<Vec<String>> = options.split(' ').map(|o| vec![format!("--{o}")]).collect();
    all.push(vec!["--polars".into(), "x.polars".into()]);
    for option in all {
        let mut args = vec!["--avl-text", "vanilla.avl"];
        args.extend(option.iter().map(String::as_str));
        let out = check(&runs, &args);
        assert_eq!(out.status.code(), Some(2), "{option:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains("cannot be used with"), "{option:?}: {err}");
    }
    let out = check(&runs, &["--avl-text", "x.toml"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar check: x.toml is a sweep file: its check takes only --json\n"
    );
}
