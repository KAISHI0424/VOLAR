//! T704: `volar solve --case all` runs every run case of a file in order,
//! one FT listing per case; a case whose trim fails (T759) is named on
//! stderr and skipped, and the exit code is 1 when any was skipped.
//!
//! - Samples with a `.run` file (circle: direct; vanilla, plane: trimmed
//!   in every case): the output equals the listings of the cases
//!   `--case N` prints, in order, exit 0.
//! - A sample without a `.run` file: AVL's default case.
//! - A file with direct, trimmed and failing cases (circle's case, a copy
//!   trimmed to CL 0.3, a direct copy at another alpha, a copy asking for
//!   CL 9): cases 1 to 3 print, case 4 is named with AVL's message, exit
//!   1, exact text.
//! - A `.run` file with no case; `--case` values that are neither a
//!   number from 1 nor `all` (exit 2).

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::runs_dir;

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

/// The lines of `volar check`'s report that `volar solve` also prints on
/// stderr (the .avl file's warnings and notes).
fn avl_warnings(dir: &Path, file: &str) -> String {
    text(&volar(dir, &["check", file]).stdout)
        .lines()
        .filter(|l| {
            l.starts_with(&format!("{file}:"))
                && (l.contains(": warning: ") || l.contains(": note: "))
                && !l.contains(": note: the wake of ")
                && !l.contains(": note: the strips of ")
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

#[test]
fn every_sample_equals_its_single_cases() {
    let dir = runs_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            let stem = p.file_stem()?.to_str()?.to_string();
            (p.extension()? == "run" && dir.join(format!("{stem}.avl")).exists()).then_some(stem)
        })
        .collect();
    names.sort();
    assert_eq!(names.len(), 16);
    // Every case of these trims or is direct; each single case's listing,
    // in order, is the whole output.
    for name in ["circle", "vanilla", "plane"] {
        let file = format!("{name}.avl");
        let warn = avl_warnings(&dir, &file);
        let all = volar(&dir, &["solve", &file, "--case", "all"]);
        let (mut want_out, mut n) = (String::new(), 0);
        loop {
            n += 1;
            let one = volar(&dir, &["solve", &file, "--case", &n.to_string()]);
            let err = text(&one.stderr)[warn.len()..].to_string();
            if err.contains("does not exist") {
                n -= 1;
                break;
            }
            assert_eq!(one.status.code(), Some(0), "{name} case {n}: {err}");
            want_out += &text(&one.stdout);
        }
        assert!(n > 0, "{name}");
        assert_eq!(text(&all.stdout), want_out, "{name}");
        assert_eq!(text(&all.stderr), warn, "{name}");
        assert_eq!(all.status.code(), Some(0), "{name}");
    }
}

#[test]
fn without_a_run_file_the_default_case() {
    let dir = runs_dir();
    let all = volar(&dir, &["solve", "testdes.avl", "--case", "all"]);
    let one = volar(&dir, &["solve", "testdes.avl"]);
    assert_eq!(all.status.code(), Some(0));
    assert_eq!(all.stdout, one.stdout);
    assert_eq!(text(&all.stderr), "");
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-solve-all-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::copy(runs_dir().join("circle.avl"), d.join("circle.avl")).unwrap();
    d
}

#[test]
fn direct_trimmed_and_failing_cases() {
    let dir = scratch("mixed");
    let one = std::fs::read_to_string(runs_dir().join("circle.run"))
        .unwrap()
        .replace("\r\n", "\n");
    assert!(one.contains(" alpha        ->  alpha       =   5.72958    \n"));
    let case = |n: usize, alpha_line: &str, alpha: &str| {
        one.replace("Run case  1:", &format!("Run case  {n}:"))
            .replace(
                " alpha        ->  alpha       =   5.72958    \n",
                alpha_line,
            )
            .replace(
                " alpha     =   5.729578",
                &format!(" alpha     =   {alpha}"),
            )
    };
    let run = case(
        1,
        " alpha        ->  alpha       =   5.72958    \n",
        "5.729578",
    ) + &case(
        2,
        " alpha        ->  CL          =   0.30000    \n",
        "5.729578",
    ) + &case(
        3,
        " alpha        ->  alpha       =   2.00000    \n",
        "2.000000",
    ) + &case(
        4,
        " alpha        ->  CL          =   9.00000    \n",
        "5.729578",
    );
    std::fs::write(dir.join("circle.run"), run).unwrap();
    let all = volar(&dir, &["solve", "circle.avl", "--case", "all"]);
    let c: Vec<Output> = (1..=4)
        .map(|k| volar(&dir, &["solve", "circle.avl", "--case", &k.to_string()]))
        .collect();
    for (k, out) in c.iter().take(3).enumerate() {
        assert_eq!(out.status.code(), Some(0), "case {}", k + 1);
    }
    assert_ne!(c[0].stdout, c[2].stdout);
    assert!(text(&c[2].stdout).contains("  Alpha =   2.00000 "));
    // Case 2 trims alpha to CL 0.3.
    assert!(text(&c[1].stdout).contains("  CLtot =   0.30000\n"));
    assert!(!text(&c[1].stdout).contains("  Alpha =   5.72958 "));
    // Case 4 can't: AVL's message, exit 1.
    assert_eq!(c[3].status.code(), Some(1));
    assert!(c[3].stdout.is_empty());
    let why = text(&c[3].stderr);
    let why = why
        .strip_prefix("volar solve: ")
        .unwrap_or_else(|| panic!("{why}"));
    assert!(
        why.starts_with("run case 4 of circle.run: Cannot trim.  Alpha too large.  a =   "),
        "{why}"
    );
    assert_eq!(
        text(&all.stdout),
        text(&c[0].stdout) + &text(&c[1].stdout) + &text(&c[2].stdout)
    );
    assert_eq!(
        text(&all.stderr),
        format!(
            "volar solve: skipped {why}\
             volar solve: 1 of 4 run cases failed to trim and was skipped\n"
        )
    );
    assert_eq!(all.status.code(), Some(1));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn no_cases_and_bad_values() {
    let dir = scratch("empty");
    std::fs::write(dir.join("circle.run"), "\n").unwrap();
    let out = volar(&dir, &["solve", "circle.avl", "--case", "all"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        text(&out.stderr),
        "volar solve: circle.run holds no run cases; how to write one: \
         https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md\n"
    );
    // `--case=1,2` became a list in T907; `1,,2` is still refused.
    for (bad, why) in [
        (
            "--case=All",
            "must be a whole number from 1 up, all, or a list such as 1,3 or 2-4",
        ),
        (
            "--case=0",
            "must be a whole number from 1 up, all, or a list such as 1,3 or 2-4",
        ),
        (
            "--case=",
            "must be a whole number from 1 up, all, or a list such as 1,3 or 2-4",
        ),
        ("--case=1,,2", "the list \"1,,2\" has an empty item"),
    ] {
        let out = volar(&dir, &["solve", "circle.avl", bad]);
        assert_eq!(out.status.code(), Some(2), "{bad}");
        assert!(
            text(&out.stderr).contains(why),
            "{bad}: {}",
            text(&out.stderr)
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
