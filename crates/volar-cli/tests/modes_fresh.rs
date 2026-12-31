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
//! - T3297: a case that the shared session does not trim but one of its own
//!   does says so and names the cases that have no trim; nothing is said of a
//!   case that has none by itself.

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

/// The hint of T3297 with `who` for the cases that have no trim.
fn hint(who: &str) -> String {
    format!(
        " (it trims by itself, but not from the state that {who}, as in one session of AVL: volar \
         modes --fresh takes every case by itself)"
    )
}

/// At 5 m/s the banked cases 5 to 7 of bd have no trim, and from the state
/// they leave, MODE's EXEC trims none of the seven: the first four say so.
#[test]
fn a_case_that_another_one_spoils_says_so() {
    let dir = scratch("spoiled");
    let slow = ["bd.avl", "--velocity", "5"];
    let with = |more: &[&str]| modes(&dir, &[&slow[..], more].concat());
    let who = "run cases 5, 6 and 7, which have no trim, leave";
    let (code, _, err) = with(&[]);
    assert_eq!(code, Some(1));
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 7, "{err}");
    for (k, line) in (1..).zip(&lines) {
        let start = format!("volar modes: run case {k} of bd.run: Cannot trim.  Beta too large.");
        assert!(line.starts_with(&start), "{line}");
        assert_eq!(line.ends_with(&hint(who)), k <= 4, "{line}");
        assert_eq!(line.contains("--fresh"), k <= 4, "{line}");
    }

    // The same words in the JSON.
    let (code, out, err) = with(&["--json"]);
    assert_eq!((code, err.as_str()), (Some(1), ""));
    let doc: Value = serde_json::from_str(&out).unwrap();
    assert!(doc["cases"].as_array().unwrap().is_empty());
    for (skipped, line) in doc["skipped"].as_array().unwrap().iter().zip(&lines) {
        let why = skipped["message"].as_str().unwrap();
        assert_eq!(format!("volar modes: {why}"), *line);
    }

    // What the hint says is true: by itself, each of the four has its modes.
    let (code, out, err) = with(&["--json", "--fresh"]);
    assert_eq!((code, err.as_str()), (Some(1), ""));
    let doc: Value = serde_json::from_str(&out).unwrap();
    let numbers = |key: &str| -> Vec<u64> {
        let list = doc[key].as_array().unwrap();
        list.iter().map(|c| c["case"].as_u64().unwrap()).collect()
    };
    assert_eq!(numbers("cases"), [1, 2, 3, 4]);
    assert_eq!(numbers("skipped"), [5, 6, 7]);
    assert!(!out.contains("by itself"), "{out}");
}

/// One case without a trim is named alone, and does not blame itself: bd's
/// first five cases, of which only the fifth has none at 5 m/s.
#[test]
fn one_case_without_a_trim() {
    let dir = scratch("one");
    let run = std::fs::read_to_string(dir.join("bd.run")).unwrap();
    let run = run.replace("\r\n", "\n");
    let sixth = run.find(" Run case  6").unwrap();
    std::fs::write(dir.join("bd.run"), &run[..sixth]).unwrap();
    let (code, _, err) = modes(&dir, &["bd.avl", "--velocity", "5"]);
    assert_eq!(code, Some(1));
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 5, "{err}");
    let who = hint("run case 5, which has no trim, leaves");
    for (k, line) in (1..).zip(&lines) {
        assert_eq!(line.ends_with(&who), k <= 4, "{line}");
        assert_eq!(line.contains("by itself"), k <= 4, "{line}");
    }

    // At 5 m/s for case 5 only, the others trim before it.
    let (code, _, err) = modes(&dir, &["bd.avl", "--velocity", "5", "--case", "5"]);
    assert_eq!((code, err.lines().count()), (Some(1), 1), "{err}");
    assert!(!err.contains("by itself"), "{err}");
}

/// T3843: docs/avl-session-state.md's table of how far the first case's
/// reference point of the body moves the later cases' modes.
#[test]
fn the_stale_point_moves_the_modes_little() {
    let modes = |sample: &str, fresh: &[&str]| -> Vec<serde_json::Value> {
        let out = assert_cmd::Command::cargo_bin("volar")
            .unwrap()
            .current_dir(volar_testdata::runs_dir())
            .args([
                "modes",
                &format!("{sample}.avl"),
                "--case",
                "all",
                "--json",
                "-q",
            ])
            .args(fresh)
            .output()
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        v["cases"].as_array().unwrap().clone()
    };
    // Each mode of the session against the nearest of the case alone.
    let largest = |own: &serde_json::Value, fresh: &serde_json::Value| -> (f64, String) {
        let roots = |c: &serde_json::Value| -> Vec<(f64, f64, String)> {
            let list = c["modes"].as_array().unwrap().iter();
            list.map(|m| {
                let part = |k: &str| m[k].as_f64().unwrap();
                (
                    part("re"),
                    part("im"),
                    m["name"].as_str().unwrap().replace('_', " "),
                )
            })
            .collect()
        };
        let there = roots(fresh);
        let far = roots(own).into_iter().map(|(re, im, name)| {
            let off = |(x, y, _): &(f64, f64, String)| (x - re).hypot(y - im);
            let near = there
                .iter()
                .min_by(|a, b| off(a).total_cmp(&off(b)))
                .unwrap();
            assert_eq!(near.2, name);
            (100.0 * off(near) / near.0.hypot(near.1), name)
        });
        far.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
    };
    let columns = ["bd2", "bdc"].map(|s| {
        let (own, fresh) = (modes(s, &[]), modes(s, &["--fresh"]));
        assert_eq!((own.len(), fresh.len()), (7, 7));
        let pairs = own.iter().zip(&fresh);
        pairs.map(|(a, b)| largest(a, b)).collect::<Vec<_>>()
    });
    let mut table = String::new();
    for (k, (a, b)) in columns[0].iter().zip(&columns[1]).enumerate() {
        let mode = match k {
            0 => {
                assert!(a.0 < 1e-9 && b.0 < 1e-9, "the same point: {a:?} {b:?}");
                String::new()
            }
            _ if a.1 == b.1 => format!(" {}", a.1),
            _ => format!(" {}, {}", a.1, b.1),
        };
        let x = 3.5 + 0.5 * k as f64;
        table += &format!("| {x} | {:.2} % | {:.2} % |{mode} |\n", a.0, b.0);
    }
    let page = volar_testdata::doc_text("docs/avl-session-state.md");
    assert!(page.contains(&format!("---|\n{table}\n")), "\n{table}");
}
