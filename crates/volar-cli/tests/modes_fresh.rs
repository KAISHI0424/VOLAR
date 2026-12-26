//! `volar modes --fresh` (T3099): each run case from a session of its own.
//!
//! - bd2.avl and bdc.avl, whose cases move the CG and whose fuselage's rate
//!   derivatives AVL's session leaves about case 1's: every case's JSON is
//!   the one of a run file that holds only that case, digit for digit, and
//!   AVL's session differs from the second case on.
//! - A model without bodies, and a file's first case, are the same either
//!   way.
//! - Each table, eigenvalue file, `--rate-terms` and `--approximate` system
//!   is that case's own too; the option goes with every output but not with
//!   `--polars` or `--animate`, which always trim so.

use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::cargo::CommandCargoExt;
use serde_json::{Value, json};
use volar_testdata::workspace_root;

fn runs_dir() -> PathBuf {
    workspace_root().join("reference/avl-3.52/runs")
}

/// A folder of `test`'s own with the samples' files.
fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-modes-fresh-{test}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let from = entry.unwrap().path();
        if from.is_file() {
            std::fs::copy(&from, dir.join(from.file_name().unwrap())).unwrap();
        }
    }
    dir
}

/// `volar modes` in `dir`: its exit code, stdout and stderr.
fn modes(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("modes")
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// Its standard output, which it gives without a word on stderr.
fn output(dir: &Path, args: &[&str]) -> String {
    let (code, out, err) = modes(dir, args);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
    out
}

/// Writes case `k` of `sample`.run into `one.run` as its only case.
fn alone(dir: &Path, sample: &str, k: usize) {
    let bytes = std::fs::read(dir.join(format!("{sample}.run"))).unwrap();
    let run = volar_io::text::decode(&bytes).text.replace("\r\n", "\n");
    let rule = " ---------------------------------------------\n";
    let head = format!("Run case {k:2}:");
    let block = run.split(rule).find(|b| b.contains(&head)).unwrap();
    let block = block.replace(&head, "Run case  1:");
    std::fs::write(dir.join("one.run"), format!("\n{rule}{block}")).unwrap();
}

/// A JSON answer's cases without their numbers in the file.
fn cases(text: &str) -> Vec<Value> {
    let v: Value = serde_json::from_str(text).unwrap();
    assert_eq!(v["skipped"], json!([]));
    let mut cases = v["cases"].as_array().unwrap().clone();
    for c in &mut cases {
        assert!(c.as_object_mut().unwrap().remove("case").is_some());
    }
    cases
}

/// The eigenvalues' largest difference over the largest eigenvalue.
fn apart(a: &Value, b: &Value) -> f64 {
    let roots = |c: &Value| -> Vec<(f64, f64)> {
        let of = |e: &Value, k: &str| e[k].as_f64().unwrap();
        let all = c["eigenvalues"].as_array().unwrap().iter();
        all.map(|e| (of(e, "re"), of(e, "im"))).collect()
    };
    let (a, b) = (roots(a), roots(b));
    assert_eq!(a.len(), b.len());
    let size = b.iter().map(|x| x.0.hypot(x.1)).fold(0.0, f64::max);
    a.iter()
        .zip(&b)
        .map(|(x, y)| (x.0 - y.0).hypot(x.1 - y.1) / size)
        .fold(0.0, f64::max)
}

#[test]
fn each_case_is_the_one_of_its_own_run_file() {
    let dir = scratch("alone");
    for (sample, n) in [("bd2", 7), ("bdc", 7)] {
        let avl = format!("{sample}.avl");
        for extra in [&[] as &[&str], &["--rate-terms"], &["--approximate"]] {
            let ask = |more: &[&str]| {
                let mut args = vec![avl.as_str(), "--json", "-q"];
                args.extend(extra);
                args.extend(more);
                output(&dir, &args)
            };
            let (fresh, session) = (cases(&ask(&["--fresh"])), cases(&ask(&[])));
            assert_eq!((fresh.len(), session.len()), (n, n));
            for k in 1..=n {
                alone(&dir, sample, k);
                let one = cases(&ask(&["--run", "one.run"]));
                assert_eq!(one, [fresh[k - 1].clone()], "{sample} {extra:?} case {k}");
                // The first case's reference point is the session's.
                let d = apart(&fresh[k - 1], &session[k - 1]);
                let same = if k == 1 { d <= 1e-10 } else { d > 1e-6 };
                assert!(same, "{sample} {extra:?} case {k}: {d:e}");
            }
            // One case asked for: the same as among all.
            assert_eq!(cases(&ask(&["--fresh", "--case", "5"])), [fresh[4].clone()]);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every output of a case is its own run file's: the table, the eigenvalue
/// file, the system, the root locus and the CG margin.
#[test]
fn the_tables_and_files_are_the_cases_own() {
    let dir = scratch("files");
    alone(&dir, "bd2", 7);
    let run = |args: &[&str]| {
        let mut all = vec!["bd2.avl", "-q", "--table", "--force", "--cg-margin"];
        all.extend(["--eig", "a.eig", "--system", "a.sys", "--locus", "a.csv"]);
        all.extend(args);
        let table = output(&dir, &all);
        let file = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        // The case's number is all that may differ.
        [table, file("a.eig"), file("a.sys"), file("a.csv")].map(|t| {
            t.replace("Run case 7:", "Run case 1:")
                .replace("Run case  7:", "Run case  1:")
                .replace("\n7,", "\n1,")
                .replace("\n       7 ", "\n       1 ")
                .replace("bd2.run", "one.run")
        })
    };
    let fresh = run(&["--fresh", "--case", "7"]);
    let one = run(&["--run", "one.run"]);
    let session = run(&["--case", "7"]);
    for k in 0..4 {
        assert_eq!(fresh[k], one[k], "output {k}");
        assert_ne!(fresh[k], session[k], "output {k}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without bodies the session leaves nothing behind but its last trim, so
/// that each eigenvalue is the same to the trim's last step.
#[test]
fn a_model_without_bodies_is_the_same_either_way() {
    let dir = scratch("nobody");
    let ask = |more: &[&str]| {
        let mut args = vec!["vanilla.avl", "--json", "-q"];
        args.extend(more);
        let v: Value = serde_json::from_str(&output(&dir, &args)).unwrap();
        assert_eq!(v.get("fresh"), more.first().map(|_| &json!(true)));
        v["cases"].as_array().unwrap().clone()
    };
    let (fresh, session) = (ask(&["--fresh"]), ask(&[]));
    assert!(fresh.len() > 1 && fresh.len() == session.len());
    for (a, b) in fresh.iter().zip(&session) {
        let d = apart(a, b);
        assert!(d <= 1e-9, "{d:e}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refused_where_every_case_is_trimmed_so_anyway() {
    let dir = scratch("refused");
    for (other, value) in [("--polars", "x.polars"), ("--animate", "out")] {
        let (code, out, err) = modes(&dir, &["bd2.avl", "--fresh", other, value]);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{other}");
        let first = err.lines().next().unwrap();
        assert!(
            first.contains("--fresh") && first.contains(other),
            "{first}"
        );
        assert!(first.contains("cannot be used with"), "{first}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
