//! T355: `volar solve --timing` prints each run case's stage times on
//! stderr, and nothing else changes.
//!
//! - A direct case (test) prints setup, solve, listings and total, in
//!   that order; a trimmed case (vanilla) prints trim, listings and total.
//! - Each line is `volar solve: case N: <stage> <milliseconds> ms` with a
//!   finite number of zero or more; the stages add up to at most the
//!   total. The numbers themselves are not asserted.
//! - stdout is byte for byte what `volar solve` prints without `--timing`,
//!   for one case and for `--case all`, and every case gets its lines.
//! - `--timing` with `--json` is clap's error (exit code 2).

use std::path::Path;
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

const SETUP: &str = "setup (AIC, LU, unit solutions, velocity matrices)";
const SOLVE: &str = "solve (GAMSUM, VELSUM, forces)";
const TRIM: &str = "trim (EXEC: setup and Newton steps)";
/// T3623: a run case that takes the last one's setup.
const TRIM_SHARED: &str = "trim (EXEC: Newton steps on an earlier run case's setup)";

/// The (case, stage, milliseconds) of each `--timing` line of `stderr`;
/// every stderr line must be one.
fn timings(stderr: &str) -> Vec<(usize, String, f64)> {
    stderr
        .lines()
        .map(|line| {
            let rest = line
                .strip_prefix("volar solve: case ")
                .unwrap_or_else(|| panic!("not a timing line: {line:?}"));
            let (case, rest) = rest.split_once(": ").unwrap();
            let rest = rest.strip_suffix(" ms").unwrap();
            let (stage, ms) = rest.rsplit_once(' ').unwrap();
            let (whole, frac) = ms.split_once('.').unwrap();
            assert_eq!(frac.len(), 3, "{line}");
            assert!(whole.bytes().all(|b| b.is_ascii_digit()), "{line}");
            let ms: f64 = ms.parse().unwrap();
            assert!(ms.is_finite() && ms >= 0.0, "{line}");
            (case.parse().unwrap(), stage.to_string(), ms)
        })
        .collect()
}

/// The stage names of case `case`, in order, after checking that its
/// stages add up to at most its total (each printed to 0.001 ms).
fn stages(t: &[(usize, String, f64)], case: usize) -> Vec<String> {
    let mine: Vec<&(usize, String, f64)> = t.iter().filter(|x| x.0 == case).collect();
    let (last, rest) = mine.split_last().unwrap();
    assert_eq!(last.1, "total");
    let sum: f64 = rest.iter().map(|x| x.2).sum();
    assert!(
        sum <= last.2 + 0.0005 * mine.len() as f64,
        "case {case}: {sum} > {}",
        last.2
    );
    mine.iter().map(|x| x.1.clone()).collect()
}

#[test]
fn a_direct_case_times_setup_and_solve() {
    let dir = runs_dir();
    let plain = volar(&dir, &["solve", "test.avl"]);
    let timed = volar(&dir, &["solve", "test.avl", "--timing"]);
    assert_eq!(timed.status.code(), Some(0));
    assert_eq!(timed.stdout, plain.stdout);
    let t = timings(&text(&timed.stderr));
    assert_eq!(stages(&t, 1), [SETUP, SOLVE, "listings", "total"]);
    assert_eq!(t.len(), 4);
}

#[test]
fn a_trimmed_case_times_exec() {
    let dir = runs_dir();
    let plain = volar(&dir, &["solve", "vanilla.avl", "--case", "2"]);
    let timed = volar(&dir, &["solve", "vanilla.avl", "--case", "2", "--timing"]);
    assert_eq!(timed.status.code(), Some(0));
    assert_eq!(timed.stdout, plain.stdout);
    let t = timings(&text(&timed.stderr));
    assert_eq!(stages(&t, 2), [TRIM, "listings", "total"]);
    assert_eq!(t.len(), 3);
}

#[test]
fn every_case_gets_its_lines_in_order() {
    let dir = runs_dir();
    let plain = volar(
        &dir,
        &["solve", "vanilla.avl", "--case", "all", "--surfaces"],
    );
    let timed = volar(
        &dir,
        &[
            "solve",
            "vanilla.avl",
            "--case",
            "all",
            "--surfaces",
            "--timing",
        ],
    );
    assert_eq!(timed.status.code(), plain.status.code());
    assert_eq!(timed.stdout, plain.stdout);
    let t = timings(&text(&timed.stderr));
    let n = text(&plain.stdout).matches("Vortex Lattice Output").count();
    assert!(n > 1, "{n}");
    let cases: Vec<usize> = t.iter().map(|x| x.0).collect();
    let mut sorted = cases.clone();
    sorted.sort_unstable();
    assert_eq!(cases, sorted, "cases in order");
    for case in 1..=n {
        // They are all at one Mach number and reference point.
        let trim = if case == 1 { TRIM } else { TRIM_SHARED };
        assert_eq!(stages(&t, case), [trim, "listings", "total"], "case {case}");
    }
    assert_eq!(t.len(), 3 * n);
}

/// T3623: of bd's seven run cases, the second at another Mach number and the
/// fifth with another CG build a setup of their own, and so does the case
/// after each; the others take the last one's. What each prints is what it
/// prints alone.
#[test]
fn a_setup_serves_the_next_cases_at_its_mach_number_and_reference_point() {
    let dir =
        std::env::temp_dir().join(format!("volar-shared-setup-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let from = runs_dir();
    for name in ["bd.avl", "fuseBD.dat", "ag35.dat", "ag36.dat", "ag37.dat"] {
        std::fs::copy(from.join(name), dir.join(name)).unwrap();
    }
    let run = std::fs::read_to_string(from.join("bd.run")).unwrap();
    let mut case = 0;
    let mut changed = [0; 2];
    let run: String = (run.lines())
        .map(|l| {
            case += usize::from(l.trim_start().starts_with("Run case"));
            let l = match (case, l.split_whitespace().next()) {
                (2, Some("Mach")) => {
                    changed[0] += 1;
                    " Mach      =  0.200000"
                }
                (5, Some("X_cg")) => {
                    changed[1] += 1;
                    " X_cg      =  3.60000     Lunit"
                }
                _ => l,
            };
            format!("{l}\n")
        })
        .collect();
    assert_eq!((case, changed), (7, [1, 1]));
    std::fs::write(dir.join("bd.run"), run).unwrap();
    for options in [&["--surfaces"][..], &["--strips", "--no-profile-drag"]] {
        let all = |more: &[&str]| {
            let args = [&["solve", "bd.avl", "--case"], more, options].concat();
            let out = volar(&dir, &args);
            assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
            out
        };
        let timed = all(&["all", "--timing"]);
        let t: Vec<_> = (text(&timed.stderr).lines())
            .filter(|l| l.contains(": case "))
            .map(|l| format!("{l}\n"))
            .collect();
        let t = timings(&t.concat());
        for case in 1..=7 {
            let own = [1, 2, 3, 5, 6].contains(&case);
            let trim = if own { TRIM } else { TRIM_SHARED };
            assert_eq!(stages(&t, case)[0], trim, "case {case}");
        }
        let alone: String = (1..=7)
            .map(|k| text(&all(&[&k.to_string()]).stdout))
            .collect();
        assert_eq!(text(&all(&["all"]).stdout), alone);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3623: run cases that need no trim share a setup too, with section polars
/// as without.
#[test]
fn direct_cases_share_a_setup() {
    let dir =
        std::env::temp_dir().join(format!("volar-shared-direct-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("testcdcl-section.avl"), dir.join("w.avl")).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("section.polars", "w.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
    ] {
        std::fs::copy(data.join(from), dir.join(to)).unwrap();
    }
    let one = std::fs::read_to_string(data.join("section.run")).unwrap();
    assert_eq!(one.matches("Run case  1:").count(), 1);
    let two = one.replace("Run case  1:", "Run case  2:");
    std::fs::write(dir.join("w.run"), format!("{one}{two}")).unwrap();
    for polars in [&[][..], &["--polars", "w.polars"]] {
        let run = |more: &[&str]| {
            let args = [&["solve", "w.avl", "--quiet"], polars, more].concat();
            volar(&dir, &args)
        };
        let timed = run(&["--case", "all", "--timing"]);
        assert_eq!(timed.status.code(), Some(0), "{}", text(&timed.stderr));
        let t = timings(&text(&timed.stderr));
        assert_eq!(stages(&t, 1), [SETUP, SOLVE, "listings", "total"]);
        let shared = "setup (an earlier run case's)";
        assert_eq!(stages(&t, 2), [shared, SOLVE, "listings", "total"]);
        let alone = [1, 2].map(|k: usize| text(&run(&["--case", &k.to_string()]).stdout));
        assert_eq!(text(&timed.stdout), alone.concat());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn timing_and_json_conflict() {
    let dir = runs_dir();
    let out = volar(&dir, &["solve", "test.avl", "--timing", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stderr)
            .starts_with("error: the argument '--timing' cannot be used with '--json'\n"),
        "{}",
        text(&out.stderr)
    );
}
