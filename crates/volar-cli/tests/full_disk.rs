//! T3593: on a full disk `volar fmt --write` leaves the file as it was, and
//! `volar replay` stops with the file's name at the command whose file is not
//! whole, where AVL 3.52 itself ends with "Fortran runtime error" (tried on
//! 2026-12-29 with FT, S and W of OPER and W of MODE). The full disk is a
//! limit on the size of a file, which Linux answers in the same place.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Output;

use volar_testdata::{runs_dir, test_id};

/// `volar` in `dir` with room for `blocks` blocks (512 or 1024 bytes, after
/// the shell) in each file.
fn volar(dir: &Path, blocks: u32, args: &[&str]) -> Output {
    std::process::Command::new("sh")
        .current_dir(dir)
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f \"$1\"; shift; exec \"$@\"",
            "sh",
        ])
        .arg(blocks.to_string())
        .arg(env!("CARGO_BIN_EXE_volar"))
        .args(args)
        .output()
        .unwrap()
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-full-{name}-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.run", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    dir
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn names(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).unwrap();
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn fmt_write_leaves_the_file_as_it_was() {
    let dir = folder("fmt");
    // Its text is under one block, VOLAR's layout of it over two.
    let sections: String = (0..20).map(|k| format!("SECTION\n0 {k} 0 1 0\n")).collect();
    let small = format!("small\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\n{sections}");
    std::fs::write(dir.join("small.avl"), &small).unwrap();
    let whole = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(&dir)
        .args(["fmt", "small.avl"])
        .output()
        .unwrap();
    assert!(
        small.len() < 512 && whole.stdout.len() > 1024,
        "{}",
        whole.stdout.len()
    );
    let before = names(&dir);
    for (blocks, says) in [
        // The copy is not whole.
        (
            0,
            "volar fmt: can't save small.avl.bak: File too large (os error 27)\n",
        ),
        // The copy is, the new file is not.
        (
            1,
            "volar fmt: can't write small.avl: File too large (os error 27) (it is as it was)\n",
        ),
    ] {
        let out = volar(&dir, blocks, &["fmt", "--write", "small.avl"]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
        assert!(text(&out.stderr).ends_with(says), "{}", text(&out.stderr));
        assert_eq!(
            std::fs::read_to_string(dir.join("small.avl")).unwrap(),
            small
        );
        assert_eq!(names(&dir), before, "{blocks} blocks");
    }
    let out = volar(&dir, 100, &["fmt", "--write", "small.avl"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(std::fs::read(dir.join("small.avl")).unwrap() == whole.stdout);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn replay_stops_at_a_file_that_is_not_whole() {
    let dir = folder("replay");
    for (k, (menu, keys)) in [
        ("OPER", "oper\nx\nft\nx.out\n\nquit\n"),
        ("OPER", "oper\nx\nst\nx.out\n\nquit\n"),
        ("OPER", "oper\nx\nmrf\nft\nx.out\n\nquit\n"),
        ("OPER", "oper\ns\nx.out\n\nquit\n"),
        ("OPER", "oper\nx\nw\nx.out\n\nquit\n"),
        ("MODE", "mode\nn\nw\nx.out\n\nquit\n"),
        ("MODE", "mode\n1\ns\nx.out\n\nquit\n"),
        ("MODE", "mode\n1\nsc\nx.out\n\nquit\n"),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("{k}.keys");
        std::fs::write(dir.join(&name), keys).unwrap();
        // Everything before the file is printed as with room for it.
        let whole = volar(&dir, 1000, &["replay", "plane.avl", &name]);
        assert_eq!(
            whole.status.code(),
            Some(0),
            "{keys:?}: {}",
            text(&whole.stderr)
        );
        assert!(
            std::fs::metadata(dir.join("x.out")).unwrap().len() > 0,
            "{keys:?}"
        );
        std::fs::remove_file(dir.join("x.out")).unwrap();
        let full = volar(&dir, 0, &["replay", "plane.avl", &name]);
        let err = text(&full.stderr);
        assert_eq!(full.status.code(), Some(1), "{keys:?}: {err}");
        let says = format!("volar replay: {name}: {menu} stopped: can't write ");
        let line = err
            .lines()
            .find(|l| l.starts_with(&says))
            .unwrap_or_else(|| panic!("{keys:?}: {err}"));
        let why = "x.out: File too large (os error 27) (AVL ends there with an error too)";
        assert!(line.ends_with(why), "{keys:?}: {line}");
        assert!(
            full.stdout.len() > 1000 && whole.stdout.starts_with(&full.stdout),
            "{keys:?}"
        );
        std::fs::remove_file(dir.join("x.out")).unwrap();
    }
    // A name that can't be opened stays AVL's own message.
    std::fs::write(dir.join("k"), "oper\nx\nft\nnone/x\n\nquit\n").unwrap();
    let out = volar(&dir, 0, &["replay", "plane.avl", "k"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out.stdout).contains(" * Filename error *"));
    std::fs::remove_dir_all(&dir).unwrap();
}
