//! T1771: the language server's `volar/sweepSummary` with this crate's
//! `volar` program: once `volar sweep` has written the sweep file's `csv`,
//! the answer's `summary` is exactly what `volar sweep --summary CSV --json`
//! prints; a CSV that is not a sweep CSV gives the program's own message.

use std::path::PathBuf;
use std::process::Command;

use lsp_server::{Notification, Request, RequestId};
use lsp_types::notification::{DidOpenTextDocument, Notification as _};
use lsp_types::{DidOpenTextDocumentParams, TextDocumentItem};
use serde_json::{Value, json};
use volar_lsp::diagnostics::{path_to_uri, uri_to_path};
use volar_lsp::sweep::{BEST_METHOD, FIRST_METHOD, SUMMARY_METHOD};
use volar_lsp::{SWEEP_LANGUAGE, Server};
use volar_testdata::workspace_root;

fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-lsp-sweep-{tag}-cli-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let data = workspace_root().join("tests/data/sweepfile");
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

fn volar(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_summary_is_the_programs() {
    let dir = folder("summary");
    let text = std::fs::read_to_string(workspace_root().join("tests/data/sweepfile/sweep.toml"))
        .unwrap()
        .replace("[output]\n", "[output]\ncsv = \"out.csv\"\n");
    assert!(text.contains("csv = \"out.csv\""));
    let path = dir.join("s.sweep.toml");
    std::fs::write(&path, &text).unwrap();
    let uri = path_to_uri(&path).unwrap();
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.as_str().parse().unwrap(),
                language_id: SWEEP_LANGUAGE.into(),
                version: 1,
                text: text.clone(),
            },
        },
    ));
    s.take_outbox();
    let mut ask = || {
        s.handle_request(Request::new(
            RequestId::from(1),
            SUMMARY_METHOD.to_string(),
            json!({"textDocument": {"uri": uri.as_str()}}),
        ))
        .response_result
        .unwrap()
    };
    // The CSV's path as the server builds it (on Windows with "/" from the
    // URI and "\\" from the join).
    let csv = uri_to_path(&uri).unwrap().parent().unwrap().join("out.csv");
    let csv_name = csv.to_string_lossy().into_owned();
    assert_eq!(
        ask(),
        json!({"csv": csv_name, "summary": null, "error": "out.csv is not written yet: run the sweep"})
    );
    let run = volar(&dir, &["sweep", "s.sweep.toml"]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let printed = volar(&dir, &["sweep", "--summary", "out.csv", "--json"]);
    assert!(printed.status.success());
    let expected: Value = serde_json::from_slice(&printed.stdout).unwrap();
    assert_eq!(expected["solved"], json!(6));
    assert_eq!(
        ask(),
        json!({"csv": csv_name, "summary": expected, "error": null})
    );
    // Not a sweep CSV: the program's message.
    std::fs::write(&csv, "not,a\nsweep\n").unwrap();
    let printed = volar(&dir, &["sweep", "--summary", "out.csv", "--json"]);
    assert!(!printed.status.success());
    let message = String::from_utf8_lossy(&printed.stderr)
        .trim_end()
        .replace("out.csv", &csv_name);
    let got = ask();
    assert_eq!(got["summary"], Value::Null);
    assert_eq!(got["csv"], json!(csv_name));
    assert_eq!(got["error"], json!(message), "{got}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2702: `volar/sweepFirst` is `volar sweep --summary CSV --first
/// COLUMN=VALUE --between --json`, with and without `--per`, and each
/// refusal is the program's message.
#[test]
fn the_first_row_is_the_programs() {
    let dir = folder("first");
    let text = std::fs::read_to_string(workspace_root().join("tests/data/sweepfile/sweep.toml"))
        .unwrap()
        .replace("[output]\n", "[output]\ncsv = \"out.csv\"\n");
    let path = dir.join("s.sweep.toml");
    std::fs::write(&path, &text).unwrap();
    let run = volar(&dir, &["sweep", "s.sweep.toml"]);
    assert!(run.status.success());
    let uri = path_to_uri(&path).unwrap();
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.as_str().parse().unwrap(),
                language_id: SWEEP_LANGUAGE.into(),
                version: 1,
                text,
            },
        },
    ));
    s.take_outbox();
    let mut ask = |more: Value| {
        let mut params = json!({"textDocument": {"uri": uri.as_str()}});
        for (key, value) in more.as_object().unwrap() {
            params[key] = value.clone();
        }
        s.handle_request(Request::new(
            RequestId::from(1),
            FIRST_METHOD.to_string(),
            params,
        ))
        .response_result
    };
    let csv = uri_to_path(&uri).unwrap().parent().unwrap().join("out.csv");
    let csv_name = csv.to_string_lossy().into_owned();
    // (column, value, per): two answers, then six refusals.
    let cases = [
        ("CL", "0.05", Some("rudder")),
        ("Cn", "-0.01", Some("alpha")),
        ("CL", "0.05", None),
        ("CL", "9", Some("rudder")),
        ("CLx", "1", None),
        ("CL", "0.05", Some("Mach")),
        ("CL", "", None),
        ("CL", "x", None),
    ];
    for (k, (column, value, per)) in cases.into_iter().enumerate() {
        let first = format!("{column}={value}");
        let mut args = vec!["sweep", "--summary", "out.csv", "--json", "--between"];
        args.extend(["--first", &first]);
        args.extend(per.iter().flat_map(|p| ["--per", p]));
        let printed = volar(&dir, &args);
        let got = ask(json!({"column": column, "value": value, "per": per})).unwrap();
        assert_eq!(printed.status.success(), k < 2, "{first}");
        let expected = if k < 2 {
            let first: Value = serde_json::from_slice(&printed.stdout).unwrap();
            assert_eq!(first["rows"].as_array().unwrap().len(), [2, 3][k]);
            json!({"csv": csv_name, "first": first, "error": null})
        } else {
            let message = String::from_utf8_lossy(&printed.stderr)
                .trim_end()
                .replace("out.csv", &csv_name);
            assert!(!message.is_empty());
            json!({"csv": csv_name, "first": null, "error": message})
        };
        assert_eq!(got, expected);
    }
    // T3825: of the rows that fit the conditions of `where`.
    let kept = ["--where=rudder = 0", "--where=row > 1"];
    let args = ["sweep", "--summary", "out.csv", "--json", "--between"];
    let printed = volar(&dir, &[&args[..], &["--first=CL=0.05"], &kept].concat());
    let where_ = json!(["rudder = 0", "row > 1"]);
    let got = ask(json!({"column": "CL", "value": "0.05", "where": where_})).unwrap();
    let first: Value = serde_json::from_slice(&printed.stdout).unwrap();
    assert_eq!(got["first"], first);
    assert_eq!(first["rows"][0]["parameters"]["rudder"], json!(0.0));
    // The column and the value are needed, as texts.
    for bad in [
        json!({}),
        json!({"column": "CL"}),
        json!({"column": "CL", "value": 1}),
        json!({"column": "CL", "value": "1", "where": "row > 1"}),
        json!({"column": "CL", "value": "1", "where": [1]}),
    ] {
        let e = ask(bad).unwrap_err();
        assert_eq!(e.message, "bad volar/sweepFirst parameters");
    }
    std::fs::remove_file(&csv).unwrap();
    assert_eq!(
        ask(json!({"column": "CL", "value": "0"})).unwrap(),
        json!({"csv": csv_name, "first": null, "error": "out.csv is not written yet: run the sweep"})
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2621: `volar/sweepBest` is `volar sweep --summary CSV --best COLUMN
/// --json`, with and without `--greatest` and `--per`, on a CSV with a
/// failed row and one whose value is NaN; each refusal is the program's.
/// T3303: with `--between` where one parameter varies besides that of `--per`.
#[test]
fn the_best_rows_are_the_programs() {
    let dir = folder("best");
    let text = std::fs::read_to_string(workspace_root().join("tests/data/sweepfile/sweep.toml"))
        .unwrap()
        .replace("[output]\n", "[output]\ncsv = \"out.csv\"\n");
    let path = dir.join("s.sweep.toml");
    std::fs::write(&path, &text).unwrap();
    let run = volar(&dir, &["sweep", "s.sweep.toml"]);
    assert!(run.status.success());
    let uri = path_to_uri(&path).unwrap();
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.as_str().parse().unwrap(),
                language_id: SWEEP_LANGUAGE.into(),
                version: 1,
                text,
            },
        },
    ));
    s.take_outbox();
    let mut ask = |more: Value| {
        let mut params = json!({"textDocument": {"uri": uri.as_str()}});
        for (key, value) in more.as_object().unwrap() {
            params[key] = value.clone();
        }
        s.handle_request(Request::new(
            RequestId::from(1),
            BEST_METHOD.to_string(),
            params,
        ))
        .response_result
    };
    let csv = uri_to_path(&uri).unwrap().parent().unwrap().join("out.csv");
    let csv_name = csv.to_string_lossy().into_owned();
    // The rows of each answer without and with the changed CSV below, then
    // two refusals.
    let cases = [
        ("CL", false, None, Some(1), false),
        ("CL", true, None, Some(1), false),
        ("CL", false, Some("alpha"), Some(3), true),
        ("CL", true, Some("rudder"), Some(2), true),
        ("CLx", false, None, None, false),
        ("CL", false, Some("Mach"), None, false),
    ];
    let mut seen = Vec::new();
    for changed in [false, true] {
        if changed {
            // Row 1 failed and row 2's CL is NaN: both leave the answers.
            let written = std::fs::read_to_string(&csv).unwrap();
            let mut lines: Vec<String> = written.lines().map(str::to_string).collect();
            let head: Vec<&str> = lines[0].split(',').collect();
            let (cl, error) = (
                head.iter().position(|h| *h == "CL").unwrap(),
                head.iter().position(|h| *h == "error").unwrap(),
            );
            let edit = |line: &str, change: &dyn Fn(usize, &str) -> String| -> String {
                let cells = line.split(',').enumerate();
                cells
                    .map(|(k, c)| change(k, c))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            lines[1] = edit(&lines[1], &|k, c| match k {
                k if k == error => "no answer".into(),
                k if k >= cl => String::new(),
                _ => c.into(),
            });
            lines[2] = edit(&lines[2], &|k, c| if k == cl { "NaN" } else { c }.into());
            std::fs::write(&csv, lines.join("\n") + "\n").unwrap();
        }
        for (column, greatest, per, rows, between) in cases {
            let mut args = vec!["sweep", "--summary", "out.csv", "--json", "--best", column];
            args.extend(greatest.then_some("--greatest"));
            args.extend(per.iter().flat_map(|p| ["--per", p]));
            let with = [&args[..], &["--between"]].concat();
            assert_eq!(volar(&dir, &with).status.success(), between);
            let printed = volar(&dir, if between { &with } else { &args });
            let stderr = String::from_utf8_lossy(&printed.stderr);
            let mut asked = json!({"column": column, "per": per});
            // Left out, `greatest` is false.
            if greatest {
                asked["greatest"] = json!(true);
            }
            let got = ask(asked).unwrap();
            assert_eq!(printed.status.success(), rows.is_some(), "{stderr}");
            let expected = if let Some(n) = rows {
                let best: Value = serde_json::from_slice(&printed.stdout).unwrap();
                let found = best["rows"].as_array().unwrap();
                assert!(found.len() == n || changed, "{best}");
                assert!(found.iter().all(|r| r["between"].is_object() == between));
                assert!(
                    !changed || found.iter().all(|r| r["row"].as_u64() > Some(2)),
                    "{best}"
                );
                seen.push(best.clone());
                json!({"csv": csv_name, "best": best, "error": null})
            } else {
                let message = stderr.trim_end().replace("out.csv", &csv_name);
                assert!(!message.is_empty());
                json!({"csv": csv_name, "best": null, "error": message})
            };
            assert_eq!(got, expected);
        }
    }
    // No parabola through levels and counts.
    let counts = "alpha,rudder,CL,past_mcr,stalled_strips,made_up_strips,sp_level,error\n\
                  0,0,1,1,1,1,1,\n2,0,3,3,3,3,3,\n4,0,2,2,2,2,2,\n";
    let written = std::fs::read_to_string(&csv).unwrap();
    std::fs::write(&csv, counts).unwrap();
    for column in [
        "CL",
        "past_mcr",
        "stalled_strips",
        "made_up_strips",
        "sp_level",
    ] {
        let got = ask(json!({"column": column, "greatest": true})).unwrap();
        let row = &got["best"]["rows"][0];
        assert_eq!(row["row"], json!(2), "{got}");
        let turn = row["between"]["at"].as_f64();
        assert_eq!(
            turn.is_some_and(|at| (2.0..3.0).contains(&at)),
            column == "CL",
            "{got}"
        );
    }
    std::fs::write(&csv, written).unwrap();
    // The changed CSV changes answers: its rows count.
    assert_ne!(seen[..4], seen[4..]);
    // T3825: of the rows that fit the conditions of `where`, `--between` too.
    let args = ["sweep", "--summary", "out.csv", "--json", "--between"];
    let kept = ["--best=CL", "--greatest", "--where=rudder = 0"];
    let printed = volar(&dir, &[&args[..], &kept].concat());
    let asked = json!({"column": "CL", "greatest": true, "where": ["rudder = 0"]});
    let best: Value = serde_json::from_slice(&printed.stdout).unwrap();
    assert!(best["rows"][0]["between"].is_object(), "{best}");
    assert_eq!(
        ask(asked).unwrap(),
        json!({"csv": csv_name, "best": best, "error": null})
    );
    let none = ask(json!({"column": "CL", "where": ["rudder = 77"]})).unwrap();
    let why = none["error"].as_str().unwrap();
    assert!(
        why.contains("no row has `rudder = 77` (it goes from "),
        "{why}"
    );
    let null = ask(json!({"column": "CL", "where": null})).unwrap();
    assert_eq!(null, ask(json!({"column": "CL"})).unwrap());
    // The column is needed, as a text, and `greatest` is yes or no.
    for bad in [
        json!({"column": "CL", "where": {"row": 1}}),
        json!({}),
        json!({"column": 1}),
        json!({"column": "CL", "greatest": "yes"}),
    ] {
        let e = ask(bad).unwrap_err();
        assert_eq!(e.message, "bad volar/sweepBest parameters");
    }
    std::fs::remove_file(&csv).unwrap();
    assert_eq!(
        ask(json!({"column": "CL"})).unwrap(),
        json!({"csv": csv_name, "best": null, "error": "out.csv is not written yet: run the sweep"})
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T1788: `volar/sweepRerun` completes the CSV in place: a CSV whose rows 2
/// and 5 failed becomes the fresh sweep's byte for byte; a CSV that is not
/// the sweep's gives the program's message and stays as it was.
#[test]
fn the_rerun_completes_the_csv() {
    rerun_completes_the_csv("rerun", env!("CARGO_BIN_EXE_volar").into(), json!([]));
}

/// T1793: a program older than T1792 refuses `--json` with
/// `--rerun-failed` (a usage error, exit code 2): the request runs it
/// again without `--json` and reads the counts from its stderr line. The
/// stand-in old program is a shell script that refuses `--json` and runs
/// `volar` otherwise.
#[cfg(unix)]
#[test]
fn the_rerun_reads_an_older_programs_line() {
    let dir = folder("rerun-old-cli");
    let script = dir.join("old-volar");
    volar_testdata::write_program(
        &script,
        &format!(
            "#!/bin/sh\nfor a in \"$@\"; do\n  if [ \"$a\" = --json ]; then\n    echo \"error: unexpected argument '--json' found\" >&2\n    exit 2\n  fi\ndone\nexec '{}' \"$@\"\n",
            env!("CARGO_BIN_EXE_volar")
        ),
    );
    rerun_completes_the_csv("rerun-old", script, Value::Null);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `still` is the answer's `stillFailed`: `[]` from a program that answers
/// JSON, `null` from an older one.
fn rerun_completes_the_csv(tag: &str, cli: std::path::PathBuf, still: Value) {
    let dir = folder(tag);
    let text = std::fs::read_to_string(workspace_root().join("tests/data/sweepfile/sweep.toml"))
        .unwrap()
        .replace("[output]\n", "[output]\ncsv = \"out.csv\"\n");
    let path = dir.join("s.sweep.toml");
    std::fs::write(&path, &text).unwrap();
    let run = volar(&dir, &["sweep", "s.sweep.toml"]);
    assert!(run.status.success());
    let fresh = std::fs::read_to_string(dir.join("out.csv")).unwrap();
    let lines: Vec<&str> = fresh.lines().collect();
    let width = lines[0].split(',').count();
    let mut broken: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    for k in [2, 5] {
        let cells: Vec<&str> = lines[k].split(',').collect();
        broken[k] = format!(
            "{},{},{}singular",
            cells[0],
            cells[1],
            ",".repeat(width - 3)
        );
    }
    std::fs::write(dir.join("out.csv"), broken.join("\n") + "\n").unwrap();
    let uri = path_to_uri(&path).unwrap();
    let mut s = Server::new();
    s.set_cli(Some(cli));
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.as_str().parse().unwrap(),
                language_id: SWEEP_LANGUAGE.into(),
                version: 1,
                text: text.clone(),
            },
        },
    ));
    s.take_outbox();
    let mut ask = || {
        s.handle_request(Request::new(
            RequestId::from(2),
            volar_lsp::sweep::RERUN_METHOD.to_string(),
            json!({"textDocument": {"uri": uri.as_str()}}),
        ))
        .response_result
        .unwrap()
    };
    // As the server builds it (see the_summary_is_the_programs).
    let csv = uri_to_path(&uri)
        .unwrap()
        .parent()
        .unwrap()
        .join("out.csv")
        .to_string_lossy()
        .into_owned();
    // T1791: two failed rows, both solved.
    assert_eq!(
        ask(),
        json!({"csv": csv, "ok": true, "error": null, "before": 2, "after": 0, "stillFailed": still})
    );
    assert_eq!(std::fs::read_to_string(dir.join("out.csv")).unwrap(), fresh);
    // Not this sweep's CSV: the program's message, the file unchanged.
    let other = fresh.replacen("rudder", "elevator", 1);
    std::fs::write(dir.join("out.csv"), &other).unwrap();
    let got = ask();
    assert_eq!(got["ok"], json!(false));
    let message = got["error"].as_str().unwrap();
    assert!(
        message.starts_with("volar sweep: ")
            && message.contains("are not the sweep file's (alpha, rudder)"),
        "{message}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("out.csv")).unwrap(), other);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3056: the summary that the stand-in `volar` of the extension's tests
/// prints is the program's own for a CSV of those rows.
#[test]
fn the_stand_ins_summary_is_the_programs() {
    let dir = folder("stand-in");
    let rows =
        "alpha,CL,CD,error\n1,0.1,0.01,\n2,0.2,0.012,\n3,,,no\n4,0.4,0.02,\n5,0.5,0.03,\n6,,,no\n";
    std::fs::write(dir.join("stand-in.csv"), rows).unwrap();
    let out = volar(&dir, &["sweep", "--summary", "stand-in.csv", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let program: Value = serde_json::from_slice(&out.stdout).unwrap();
    let kept = workspace_root().join("editors/vscode/test/stand-in/summary.json");
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(kept).unwrap()).unwrap();
    assert_eq!(kept, program);
    let _ = std::fs::remove_dir_all(&dir);
}
