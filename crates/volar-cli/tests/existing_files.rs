//! T2697: the "Files that exist already" table of `docs/cli-exit-codes.md`:
//! each row's command writes the file it names; run again with another text in
//! that file, it either replaces it with the same bytes, or refuses, changes
//! nothing in the folder and replaces it with `--force`. Every option of
//! `docs/cli.md` that takes a file or a folder to write has a row.
//! T2972: one file of several refuses the whole run, and a mistyped `--mrf`
//! can't cost the run file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Output;

use volar_testdata::{doc_text, runs_dir, workspace_root};

/// The options that take a file or a folder to read.
const READ: [&str; 9] = [
    "--run",
    "--mass",
    "--mass-file",
    "--polars",
    "--points",
    "--state-from",
    "--summary",
    "--rerun-failed",
    "--failed-parameters",
];

/// The rows: the command line's words after `volar`, the file, and whether
/// one of that name is replaced (else refused).
fn rows() -> Vec<(Vec<String>, String, bool)> {
    let page = doc_text("docs/cli-exit-codes.md");
    let (_, table) = page.split_once("## Files that exist already").unwrap();
    let row = |l: &str| {
        let cells: Vec<&str> = l.trim_matches('|').split(" | ").map(str::trim).collect();
        assert_eq!(cells.len(), 3, "{l}");
        let words: Vec<String> = cells[0]
            .trim_matches('`')
            .split(' ')
            .map(str::to_string)
            .collect();
        assert_eq!(words[0], "volar");
        let replaced = cells[2].starts_with("replaced");
        assert!(replaced || cells[2] == "refused", "{l}");
        let file = cells[1].trim_matches('`').to_string();
        (words[1..].to_vec(), file, replaced)
    };
    let rows = table.lines().filter(|l| l.starts_with("| `volar"));
    rows.map(row).collect()
}

fn volar(dir: &Path, args: &[String]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// Every file of the folder and of its folders, with its bytes.
fn contents(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            all.extend(contents(&path));
        } else {
            all.insert(path.display().to_string(), std::fs::read(&path).unwrap());
        }
    }
    all
}

/// A folder with what the table's rows read.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-{name}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("models")).unwrap();
    for f in ["vanilla.avl", "vanilla.run", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["plane.avl", "plane.run", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(runs_dir().join("test.avl"), dir.join("polar.avl")).unwrap();
    for (from, to) in [
        ("test.run", "polar.run"),
        ("test.polars", "polar.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
        ("stall.polars", "stall.polars"),
        ("stall.csv", "stall.csv"),
    ] {
        let polars = workspace_root().join("tests/data/polars");
        std::fs::copy(polars.join(from), dir.join(to)).unwrap();
    }
    let sweep = "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"alpha\"\n\
                 values = [0, 2]\n\n[output]\ncolumns = [\"CL\"]\n";
    std::fs::write(dir.join("plane.sweep.toml"), sweep).unwrap();
    dir
}

#[test]
fn every_row_does_what_it_says() {
    let dir = folder("existing");
    let rows = rows();
    let (mut replaced_rows, mut refused_rows) = (0, 0);
    for (args, name, replaced) in &rows {
        let file = dir.join(name);
        let line = args.join(" ");
        assert!(!file.exists(), "{line}: {name} is there before it ran");
        let run = |args: &[String], code: i32| {
            let out = volar(&dir, args);
            let err = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!(out.status.code(), Some(code), "{line}: {err}");
            (out.stdout, err)
        };
        run(args, 0);
        let written = std::fs::read(&file).unwrap_or_else(|e| panic!("{line}: {name}: {e}"));
        assert!(!written.is_empty(), "{line}");
        std::fs::write(&file, "mine\n").unwrap();
        if *replaced {
            replaced_rows += 1;
            run(args, 0);
        } else {
            refused_rows += 1;
            let before = contents(&dir);
            let (stdout, err) = run(args, 1);
            assert!(
                err.ends_with(" exists; add --force to replace it\n"),
                "{line}: {err}"
            );
            assert_eq!(String::from_utf8_lossy(&stdout), "", "{line}");
            assert!(
                contents(&dir) == before,
                "{line}: a refused run changed a file"
            );
            run(&[args.as_slice(), &["--force".to_string()]].concat(), 0);
        }
        assert!(
            std::fs::read(&file).unwrap() == written,
            "{line}: not as the first run wrote it"
        );
    }
    assert_eq!((replaced_rows, refused_rows), (1, 36));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3584: `-` as the value of every option that writes (the table's, which
/// has them all) is refused before the command does anything, and the message
/// names the option; `./-` and `./-/` name a file and a folder.
#[test]
fn a_dash_is_not_a_file_to_write() {
    let dir = std::env::temp_dir().join(format!("volar-dash-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.run", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let before = contents(&dir);
    let mut options = BTreeSet::new();
    for (args, _, _) in rows() {
        let line = args.join(" ");
        let at = args.iter().rposition(|w| w.starts_with('-')).unwrap();
        let long = if args[at] == "-o" {
            "--output"
        } else {
            &args[at]
        };
        let joined = if args[at] == "-o" {
            "-o-".to_string()
        } else {
            format!("{long}=-")
        };
        let mut apart = args.clone();
        apart[at + 1] = "-".to_string();
        let mut together = args.clone();
        together.splice(at..at + 2, [joined]);
        for dash in [apart, together] {
            let out = volar(&dir, &dash);
            let err = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(2), "{line}: {err}");
            let start = format!("error: invalid value '-' for '{long} <");
            assert!(err.starts_with(&start), "{line}: {err}");
            let why =
                ">': this option writes a file, never standard output (./- is a file named -)\n";
            assert!(err.contains(why), "{line}: {err}");
            assert!(out.stdout.is_empty(), "{line}");
        }
        options.insert((args[0].clone(), long.to_string()));
    }
    assert_eq!(options.len(), 34);
    assert!(contents(&dir) == before, "a refused run wrote a file");

    let words = |l: &str| l.split(' ').map(str::to_string).collect::<Vec<_>>();
    let printed = volar(&dir, &words("solve plane.avl"));
    let written = volar(&dir, &words("solve plane.avl -o ./-"));
    assert_eq!(written.status.code(), Some(0));
    assert_eq!(std::fs::read(dir.join("-")).unwrap(), printed.stdout);
    std::fs::remove_file(dir.join("-")).unwrap();
    let cases = volar(&dir, &words("solve plane.avl --mrf ./-/"));
    assert_eq!(cases.status.code(), Some(0));
    assert!(dir.join("-").join("ft-1.txt").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3592: with no room for a byte (a limit on the size of a file, which Linux
/// answers as a full disk is), every row's command names its file, ends with
/// exit code 1, and leaves nothing behind that could pass for its output.
#[cfg(target_os = "linux")]
#[test]
fn a_file_that_cannot_be_written_leaves_no_part_of_it() {
    let dir = folder("full-disk");
    for (args, name, _) in rows() {
        let line = args.join(" ");
        let before = contents(&dir);
        let out = std::process::Command::new("sh")
            .current_dir(&dir)
            .args(["-c", "trap '' XFSZ; ulimit -f 0; exec \"$0\" \"$@\""])
            .arg(env!("CARGO_BIN_EXE_volar"))
            .args(&args)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{line}: {err}");
        // The first of its files (the row may name a later one of its folder).
        let given = args.iter().find(|w| name.starts_with(*w)).unwrap();
        let why = err.split("can't write ").nth(1).unwrap_or_default();
        assert!(why.starts_with(given.as_str()), "{line}: {err}");
        assert!(why.contains(": File too large"), "{line}: {err}");
        assert!(contents(&dir) == before, "{line}: a part is left");
        // A later row may read this one's file.
        assert_eq!(volar(&dir, &args).status.code(), Some(0), "{line}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each subcommand's options of `docs/cli.md` with a file or a folder to
/// write, by their long names, are those of the table.
#[test]
fn every_option_that_writes_has_a_row() {
    let mut writes = BTreeSet::new();
    let mut read = BTreeSet::new();
    let mut command = String::new();
    for l in doc_text("docs/cli.md").lines() {
        if let Some(name) = l.strip_prefix("## `volar ") {
            command = name.trim_end_matches('`').to_string();
        }
        let cells: Vec<&str> = l.split(" | ").collect();
        let takes_a_file = cells.get(1).is_some_and(|v| {
            ["FILE", "DIR", "OUT", "CSV"]
                .iter()
                .any(|k| v.contains(&format!("<{k}")))
        });
        if !l.starts_with("| `-") || !takes_a_file {
            continue;
        }
        let long = cells[0].split('`').find(|w| w.starts_with("--")).unwrap();
        if READ.contains(&long) {
            read.insert(long.to_string());
        } else {
            writes.insert((command.clone(), long.to_string()));
        }
    }
    assert_eq!(read.len(), READ.len(), "{read:?}");
    // The keystrokes' own files, which AVL's menus ask about.
    assert!(writes.remove(&("replay".to_string(), "--dir".to_string())));
    let mut in_table = BTreeSet::new();
    for (args, name, _) in rows() {
        let at = args.iter().rposition(|w| w.starts_with('-')).unwrap();
        let long = if args[at] == "-o" {
            "--output"
        } else {
            &args[at]
        };
        assert!(name.starts_with(&args[at + 1]), "{args:?} writes {name}");
        in_table.insert((args[0].clone(), long.to_string()));
    }
    assert_eq!(in_table, writes);
}

/// T2972: `--mrf DIR` of three run cases and `--animate DIR` with one file
/// there already: nothing on stdout and nothing else in the folder, until
/// `--force`; `--mrf` on the run file leaves it alone.
#[test]
fn one_existing_file_refuses_them_all() {
    let dir = std::env::temp_dir().join(format!("volar-one-file-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("out")).unwrap();
    for f in ["vanilla.avl", "vanilla.run", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["plane.avl", "plane.run", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let words = |s: &str| -> Vec<String> { s.split(' ').map(str::to_string).collect() };
    for (line, kept, files) in [
        ("solve vanilla.avl --case 1-3 --mrf out", "sb-2.txt", 18),
        ("trim vanilla.avl --case all --mrf out", "fs-5.txt", 30),
        (
            "modes plane.avl --case 1 --animate out",
            "plane_mode7.csv",
            8,
        ),
    ] {
        let out = dir.join("out");
        std::fs::remove_dir_all(&out).unwrap();
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join(kept), "mine\n").unwrap();
        let before = contents(&dir);
        let r = volar(&dir, &words(line));
        assert_eq!((r.status.code(), r.stdout.len()), (Some(1), 0), "{line}");
        let err = String::from_utf8_lossy(&r.stderr);
        let name = Path::new("out").join(kept);
        let want = format!("{} exists; add --force to replace it\n", name.display());
        assert!(
            err.ends_with(&want) && err.lines().count() == 1,
            "{line}: {err}"
        );
        assert!(contents(&dir) == before, "{line}");
        let r = volar(&dir, &words(&format!("{line} --force")));
        assert_eq!(r.status.code(), Some(0), "{line}");
        assert_eq!(contents(&out).len(), files, "{line}");
        assert_ne!(std::fs::read(out.join(kept)).unwrap(), b"mine\n");
    }
    let before = contents(&dir);
    for command in ["derivs", "hinge", "shear"] {
        let r = volar(
            &dir,
            &words(&format!("{command} vanilla.avl --mrf vanilla.run")),
        );
        assert_eq!((r.status.code(), r.stdout.len()), (Some(1), 0), "{command}");
        // `--force` alone has nothing to replace.
        let r = volar(&dir, &words(&format!("{command} vanilla.avl --force")));
        assert_eq!(r.status.code(), Some(2), "{command}");
    }
    assert!(contents(&dir) == before);
    std::fs::remove_dir_all(&dir).unwrap();
}
