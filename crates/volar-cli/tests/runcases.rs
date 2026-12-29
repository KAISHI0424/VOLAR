//! T626: `volar runcases <file.run>`.
//!
//! - For all 16 samples with a `.run` file (b737, plane and supra among
//!   them) and the `tests/data/run-bytes` scenarios AVL reads, stdout is
//!   the file the reference AVL 3.52 saved right after start-up (OPER, S;
//!   `tests/data/runsav`), byte for byte; stderr is the `.run` file's
//!   warnings, as the library reports them.
//! - `--avl` pairs a `.run` file of any name with a configuration.
//! - A read error (r07: AVL uses its default cases), a blank value (AVL
//!   stops), a missing `.run` or `.avl` file and a refused `.avl` file give
//!   exact errors and exit 1; an empty `.run` file lists nothing, with a
//!   note.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_io::case::{RunFile, load};
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-runcases-{}-{tag}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// AVL's saved run cases for `<folder>__<name>.run`, LF line ends.
fn avl_saved(folder: &str, name: &str) -> Option<Vec<u8>> {
    let p = workspace_root().join(format!("tests/data/runsav/{folder}__{name}.run"));
    std::fs::read(p)
        .ok()
        .map(|b| b.into_iter().filter(|&c| c != b'\r').collect())
}

/// The warnings the library reports for `<dir>/<name>.run`, as printed.
fn warnings(dir: &Path, name: &str) -> String {
    let case = load(&dir.join(format!("{name}.avl"))).unwrap();
    let RunFile::Read { report, .. } = case.run else {
        panic!("{name}")
    };
    report
        .warnings
        .iter()
        .map(|w| format!("{name}.run:{}: warning: {}\n", w.line, w.message()))
        .collect()
}

fn run_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter_map(|n| n.strip_suffix(".run").map(str::to_string))
        .filter(|n| dir.join(format!("{n}.avl")).is_file())
        .collect();
    names.sort();
    names
}

#[test]
fn samples_equal_avls_saved_cases() {
    let dir = runs_dir();
    let names = run_names(&dir);
    for name in &names {
        let out = volar(&dir, &["runcases", &format!("{name}.run")]);
        assert_eq!(out.status.code(), Some(0), "{name}: {}", text(&out.stderr));
        assert!(
            out.stdout == avl_saved("runs", name).unwrap(),
            "{name}:\n{}",
            text(&out.stdout)
        );
        assert_eq!(text(&out.stderr), warnings(&dir, name), "{name}");
    }
    assert_eq!(names.len(), 16);
    for must in ["b737", "plane", "supra"] {
        assert!(names.iter().any(|n| n == must));
    }
}

#[test]
fn scenarios() {
    let dir = workspace_root().join("tests/data/run-bytes");
    let mut equal = 0;
    for name in run_names(&dir) {
        let out = volar(&dir, &["runcases", &format!("{name}.run")]);
        match avl_saved("run-bytes", &name) {
            // AVL kept the first bytes of a UTF-8 character its title cut
            // splits; VOLAR drops them with a warning (T233), so these two
            // differ there only.
            Some(_) if name.starts_with("r04") || name.starts_with("r05") => {
                assert_eq!(out.status.code(), Some(0), "{name}");
                assert!(
                    text(&out.stderr).contains("cut inside a character"),
                    "{name}"
                );
            }
            Some(want) => {
                assert_eq!(out.status.code(), Some(0), "{name}");
                assert!(out.stdout == want, "{name}");
                // T3571: these files, for the reader alone, have cases that
                // no command can trim (`check_run` pins which): VOLAR's own
                // warning, beside AVL's.
                let (trims, said): (Vec<_>, Vec<_>) = text(&out.stderr)
                    .split_inclusive('\n')
                    .map(str::to_string)
                    .partition(|l| {
                        l.contains(": warning: run case ") && l.contains(" can't be trimmed: ")
                    });
                assert!(!trims.is_empty(), "{name}");
                assert_eq!(said.concat(), warnings(&dir, &name), "{name}");
                equal += 1;
            }
            None => {
                // r07: AVL reads a value that is not a number and uses its
                // default cases.
                assert_eq!(name, "r07_latin1_wide_prefix");
                assert_eq!(out.status.code(), Some(1));
                assert!(out.stdout.is_empty());
                let err = text(&out.stderr);
                assert!(
                    err.starts_with("r07_latin1_wide_prefix.run:1: error: not a number: "),
                    "{err}"
                );
                assert!(err.ends_with(
                    "; AVL 3.52 reads no run cases from the file and uses its default ones\n"
                ));
            }
        }
    }
    assert_eq!(equal, 9);
}

#[test]
fn avl_option_pairs_any_name() {
    let dir = scratch("avl");
    std::fs::copy(runs_dir().join("b737.run"), dir.join("cruise.run")).unwrap();
    let avl = runs_dir().join("b737.avl");
    let out = volar(
        &dir,
        &["runcases", "cruise.run", "--avl", avl.to_str().unwrap()],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(out.stdout == avl_saved("runs", "b737").unwrap());
    // Without --avl it looks for cruise.avl.
    let out = volar(&dir, &["runcases", "cruise.run"]);
    let os = std::fs::read(dir.join("cruise.avl"))
        .unwrap_err()
        .to_string();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        format!("volar runcases: can't read cruise.avl: {os}\n")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn errors() {
    let dir = scratch("errors");
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    // No .run file.
    let os = std::fs::read(dir.join("vanilla.run"))
        .unwrap_err()
        .to_string();
    let out = volar(&dir, &["runcases", "vanilla.run"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        format!("volar runcases: can't read vanilla.run: {os}\n")
    );
    // A blank value: AVL stops.
    std::fs::write(
        dir.join("vanilla.run"),
        "\n ---------------------------------------------\n Run case  1:  cruise\n\n alpha        ->  alpha       =\n",
    )
    .unwrap();
    let out = volar(&dir, &["runcases", "vanilla.run"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        text(&out.stderr),
        "vanilla.run:5: error: a blank value or run-case index; AVL 3.52 stops with \
         \"Fortran runtime error: End of file\"\n"
    );
    // An empty .run file: no cases.
    std::fs::write(dir.join("vanilla.run"), "").unwrap();
    let out = volar(&dir, &["runcases", "vanilla.run"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());
    assert_eq!(text(&out.stderr), "vanilla.run: note: no run cases\n");
    // A refused .avl file: check's own error.
    std::fs::write(dir.join("bad.avl"), "Title\n").unwrap();
    std::fs::write(dir.join("bad.run"), "").unwrap();
    let out = volar(&dir, &["runcases", "bad.run"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stderr, volar(&dir, &["check", "bad.avl"]).stderr);
    // Usage.
    let out = volar(&dir, &["runcases"]);
    assert_eq!(out.status.code(), Some(2));
    std::fs::remove_dir_all(&dir).unwrap();
}
