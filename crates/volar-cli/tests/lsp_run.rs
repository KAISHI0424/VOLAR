//! T118: the language server's `volar/run` with this crate's `volar`
//! program: for vanilla, b737 and bd (and every run case of vanilla) the
//! answer's `result` is exactly what `volar solve FILE --case N --json`
//! prints for the file's full path, `ok` is true and nothing is stale; a run case that does not
//! exist gives `ok: false` with the command's own message.

use std::process::Command;

use lsp_server::{Notification, Request, RequestId};
use lsp_types::notification::{DidOpenTextDocument, Notification as _};
use lsp_types::{DidOpenTextDocumentParams, TextDocumentItem};
use serde_json::{Value, json};
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::{AVL_LANGUAGE, Server};
use volar_testdata::runs_dir;

fn server_with(name: &str) -> (Server, String) {
    server_at(&runs_dir().join(format!("{name}.avl")))
}

fn server_at(path: &std::path::Path) -> (Server, String) {
    let bytes = std::fs::read(path).unwrap();
    let text = volar_io::text::decode(&bytes).text.into_owned();
    let uri = path_to_uri(path).unwrap().as_str().to_string();
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.parse().unwrap(),
                language_id: AVL_LANGUAGE.into(),
                version: 1,
                text,
            },
        },
    ));
    s.take_outbox();
    (s, uri)
}

fn run(s: &mut Server, uri: &str, case: usize) -> Value {
    s.handle_request(Request::new(
        RequestId::from(1),
        volar_lsp::run::METHOD.to_string(),
        json!({"textDocument": {"uri": uri}, "case": case}),
    ))
    .response_result
    .unwrap()
}

/// The path the server runs for `name`: the open document's URI turned
/// back into a path, as the server does.
fn served_path(name: &str) -> std::path::PathBuf {
    let uri = path_to_uri(&runs_dir().join(format!("{name}.avl"))).unwrap();
    volar_lsp::diagnostics::uri_to_path(&uri).unwrap()
}

fn solve_json(name: &str, case: usize) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(runs_dir())
        .arg("solve")
        .arg(served_path(name))
        .args(["--case", &case.to_string(), "--json", "--quiet"])
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn the_result_is_volar_solve_json() {
    for (name, cases) in [("vanilla", 1..=5), ("b737", 1..=1), ("bd", 1..=1)] {
        let (mut s, uri) = server_with(name);
        for case in cases {
            let got = run(&mut s, &uri, case);
            let (ok, stdout, stderr) = solve_json(name, case);
            assert!(ok, "{name} {case}: {stderr}");
            assert_eq!(got["ok"], json!(true), "{name} {case}: {got}");
            assert_eq!(got["stale"], json!(false));
            assert_eq!(got["error"], Value::Null, "{name} {case}");
            // The same text, so the same JSON value (the run is deterministic).
            let want: Value = serde_json::from_str(&stdout).unwrap();
            assert_eq!(got["result"], want, "{name} {case}");
            assert_eq!(got["result"]["cases"][0]["case"], json!(case));
        }
    }
}

#[test]
fn a_missing_case_gives_the_commands_message() {
    let (mut s, uri) = server_with("vanilla");
    let got = run(&mut s, &uri, 9);
    let (ok, stdout, stderr) = solve_json("vanilla", 9);
    assert!(!ok);
    assert_eq!(stdout, "");
    assert_eq!(
        got,
        json!({
            "schema": 1, "ok": false, "result": null, "stale": false,
            "error": stderr.trim_end(),
        })
    );
    assert_eq!(
        stderr.trim_end(),
        format!(
            "volar solve: {}: run case 9 does not exist (5 read)",
            // The server finds the .run file beside the .avl one (a join, so
            // Windows writes a backslash before the name).
            served_path("vanilla")
                .parent()
                .unwrap()
                .join("vanilla.run")
                .display()
        )
    );
}

/// T119: `volar/runCases` lists, for every sample with a `.run` file, the
/// cases `volar runcases FILE.run --json` reads (number, title, trimmed
/// variables and, T1676, their constraints; T1717: the CL and velocity
/// parameters as `"level"`, T1718: with the velocity's unit), and AVL's one default case for every sample without one.
#[test]
fn run_cases_are_volar_runcases_json() {
    let mut with_run = 0;
    let mut names: Vec<String> = std::fs::read_dir(runs_dir())
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            (p.extension()? == "avl").then(|| p.file_stem()?.to_str().map(str::to_string))?
        })
        .collect();
    names.sort();
    for name in &names {
        let (mut s, uri) = server_with(name);
        let got = s
            .handle_request(Request::new(
                RequestId::from(2),
                volar_lsp::run::CASES_METHOD.to_string(),
                json!({"textDocument": {"uri": uri}}),
            ))
            .response_result
            .unwrap();
        let run = volar_io::case::companion_path(&served_path(name), "run");
        if !run.is_file() {
            assert_eq!(
                got,
                json!({"schema": 1, "run": null, "error": null,
                       "cases": [{"number": 1, "title": "-unnamed-", "trim": [], "constraints": []}]}),
                "{name}"
            );
            continue;
        }
        with_run += 1;
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .arg("runcases")
            .arg(&run)
            .args(["--avl"])
            .arg(served_path(name))
            .arg("--json")
            .output()
            .unwrap();
        assert!(out.status.success(), "{name}");
        let cli: Value = serde_json::from_slice(&out.stdout).unwrap();
        // T2835: the lines of `variables` that aren't the same in every
        // case of the same title and trimmed variables.
        let title = |c: &Value| {
            c["title"]
                .as_str()
                .unwrap_or("-unnamed-")
                .trim()
                .to_string()
        };
        let apart = |c: &Value| -> Vec<Value> {
            let all = cli["cases"].as_array().unwrap();
            let alike = all
                .iter()
                .filter(|o| title(o) == title(c) && o["trim"] == c["trim"]);
            let lines = c["variables"].as_array().unwrap().iter().enumerate();
            lines
                .filter(|(k, v)| alike.clone().any(|o| &o["variables"][k] != *v))
                .map(|(_, v)| v.clone())
                .collect()
        };
        let want: Vec<Value> = cli["cases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                // T1676: the trimmed variables' lines of `variables`.
                let trim = c["trim"].as_array().unwrap();
                let constraints: Vec<&Value> = c["variables"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|v| trim.contains(&v["variable"]))
                    .collect();
                assert_eq!(constraints.len(), trim.len(), "{name}");
                // T1717: the case's CL and velocity parameters.
                let parameter = |n: &str, key: &str| {
                    c["parameters"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|p| p["name"] == n)
                        .unwrap_or_else(|| panic!("{name}: no {n}"))[key]
                        .clone()
                };
                // T2858: AVL names the velocity's unit after the length's and the time's.
                let velocity = parameter("velocity", "unit");
                let time = velocity.as_str().unwrap().split_once('/').unwrap().1;
                json!({
                    "number": c["number"],
                    "title": c["title"].as_str().unwrap_or("-unnamed-").trim(),
                    "trim": c["trim"],
                    "constraints": constraints,
                    "apart": apart(c),
                    "level": {"CL": parameter("CL", "value"), "velocity": parameter("velocity", "value"),
                              "velocityUnit": velocity,
                              "lengthUnit": parameter("turn_rad.", "unit"), "timeUnit": time},
                    "xCg": parameter("X_cg", "value"),
                })
            })
            .collect();
        assert!(!want.is_empty(), "{name}");
        assert_eq!(
            got,
            json!({"schema": 1, "run": run.display().to_string(), "error": null, "cases": want}),
            "{name}"
        );
    }
    assert_eq!(with_run, 16, "samples with a .run file");
}

/// The `volar/run` answer with derivatives (T120).
fn run_with_derivatives(s: &mut Server, uri: &str, case: usize) -> Value {
    s.handle_request(Request::new(
        RequestId::from(3),
        volar_lsp::run::METHOD.to_string(),
        json!({"textDocument": {"uri": uri}, "case": case, "derivatives": true}),
    ))
    .response_result
    .unwrap()
}

/// The answer as the results panel reads it: file names cut to the base
/// name (snapshots must not hold this machine's folders), and without the
/// per-surface strips and the trim history, which the panel doesn't show
/// (a strip's x_cp of a strip with almost no lift is rounding noise off
/// glibc, and Newton's history can take another step there).
fn portable(mut v: Value) -> Value {
    if let Some(cases) = v["result"]["cases"].as_array_mut() {
        for c in cases {
            if let Some(c) = c.as_object_mut() {
                c.remove("surfaces");
                c.remove("trim");
            }
        }
    }
    for part in ["result", "derivatives"] {
        for key in ["file", "run"] {
            if let Some(p) = v[part][key].as_str() {
                let base = std::path::Path::new(p).file_name().unwrap();
                v[part][key] = json!(base.to_str().unwrap());
            }
        }
    }
    v
}

/// An eigenvector (`[{"state", "re", "im"}, ...]`) times the unit complex
/// number that makes its largest component real and positive (the first
/// of equal ones); the component itself gets exactly zero imaginary part.
/// Only IEEE-exact operations, so the result is the same with every libm.
fn phase_fixed(vector: &Value) -> Value {
    let parts: Vec<(f64, f64)> = vector
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["re"].as_f64().unwrap(), c["im"].as_f64().unwrap()))
        .collect();
    let (k, _) = parts
        .iter()
        .enumerate()
        .fold((0, -1.0), |(bk, bm), (i, &(re, im))| {
            let m = re * re + im * im;
            if m > bm { (i, m) } else { (bk, bm) }
        });
    // sqrt and the four basic operations round the same everywhere (IEEE
    // 754); hypot comes from the math library, whose last bit differs
    // between glibc versions (CI's Ubuntu against this fixture's).
    let (br, bi) = parts[k];
    let r = (br * br + bi * bi).sqrt();
    let (pr, pi) = (br / r, -bi / r);
    let fixed: Vec<Value> = vector
        .as_array()
        .unwrap()
        .iter()
        .zip(&parts)
        .enumerate()
        .map(|(i, (c, &(re, im)))| {
            let (re, im) = if i == k {
                (r, 0.0)
            } else {
                (re * pr - im * pi, re * pi + im * pr)
            };
            json!({"im": im, "re": re, "state": c["state"]})
        })
        .collect();
    Value::Array(fixed)
}

/// The largest magnitude of any number in `v`.
fn peak(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap().abs(),
        Value::Array(a) => a.iter().map(peak).fold(0.0, f64::max),
        Value::Object(o) => o.values().map(peak).fold(0.0, f64::max),
        _ => 0.0,
    }
}

/// `a` equals `b`, numbers within `tol`.
fn assert_close(a: &Value, b: &Value, tol: f64, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= tol, "{at}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}");
            for (i, (x, y)) in x.iter().zip(y).enumerate() {
                assert_close(x, y, tol, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(
                x.keys().collect::<Vec<_>>(),
                y.keys().collect::<Vec<_>>(),
                "{at}"
            );
            for (k, x) in x {
                assert_close(x, &y[k], tol, &format!("{at}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

/// T120: with `derivatives`, the answer adds `volar derivs --json` for the
/// case; the b737 and bd answers (T1642: and bd case 2's, bd-2.json, for
/// the comparison of two cases), as the panel reads them, are the
/// extension's results-panel fixtures in crates/volar-lsp/tests/run/ (bit for bit with glibc's math,
/// 1e-12 of the answer's peak off it, Kaishi's 2026-12-07 rule). Set
/// `VOLAR_UPDATE_SNAPSHOTS=1` to rewrite them.
#[test]
fn derivatives_are_volar_derivs_json_and_the_panel_fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../volar-lsp/tests/run");
    for (name, case) in [("vanilla", 1), ("b737", 1), ("bd", 1), ("bd", 2)] {
        let (mut s, uri) = server_with(name);
        let got = run_with_derivatives(&mut s, &uri, case);
        assert_eq!(got["ok"], json!(true), "{name}: {got}");
        assert_eq!(got["error"], Value::Null, "{name}");
        let (_, stdout, _) = solve_json(name, case);
        assert_eq!(
            got["result"],
            serde_json::from_str::<Value>(&stdout).unwrap()
        );
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .args(["derivs", "--by-surface", "--per-g"])
            .arg(served_path(name))
            .args(["--case", &case.to_string(), "--json", "--quiet"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{name}");
        let want: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(got["derivatives"], want, "{name}");
        assert_eq!(got["derivatives"]["cases"][0]["listing"], json!("ST"));
        if name == "vanilla" {
            continue;
        }
        let got = portable(got);
        let snap = dir.join(match case {
            1 => format!("{name}.json"),
            _ => format!("{name}-{case}.json"),
        });
        if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        }
        let fixture: Value =
            serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
        match volar_testdata::exact_match_tol() {
            None => assert_eq!(got, fixture, "{name}"),
            Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), name),
        }
    }
}

/// T3778: greff has both symmetry planes on, so its derivatives come with
/// `--trefftz-slopes`; those of the controls, as the panel reads them, are
/// crates/volar-lsp/tests/run/greff-slopes.json.
#[test]
fn both_planes_add_the_right_trefftz_slopes() {
    let (mut s, uri) = server_with("greff");
    let got = run_with_derivatives(&mut s, &uri, 1);
    assert_eq!((&got["ok"], &got["error"]), (&json!(true), &Value::Null));
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(runs_dir())
        .args(["derivs", "--by-surface", "--trefftz-slopes"])
        .arg(served_path("greff"))
        .args(["--case=1", "--json", "--quiet"])
        .output()
        .unwrap();
    let want: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(got["derivatives"], want);
    let case = &want["cases"][0];
    assert_eq!(
        case["trefftz_slopes"]["controls"].as_array().unwrap().len(),
        3
    );
    let mut kept = json!({"trefftz_slopes": case["trefftz_slopes"], "controls": case["controls"]});
    for key in ["derivatives", "neutral_point", "spiral"] {
        kept[key] = case[key].clone();
    }
    let got = json!({"derivatives": {"cases": [kept]}});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/greff-slopes.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(got, fixture),
        Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), "greff slopes"),
    }
}

/// T3786: testdes's derivatives by its design variables, as the panel reads
/// them, are crates/volar-lsp/tests/run/testdes-designs.json.
#[test]
fn design_derivatives_are_the_panel_fixture() {
    let (mut s, uri) = server_with("testdes");
    let got = run_with_derivatives(&mut s, &uri, 1);
    assert_eq!((&got["ok"], &got["error"]), (&json!(true), &Value::Null));
    let case = &got["derivatives"]["cases"][0];
    assert_eq!(case["designs"].as_array().unwrap().len(), 5);
    let mut kept = json!({});
    for key in [
        "controls",
        "designs",
        "derivatives",
        "neutral_point",
        "spiral",
    ] {
        kept[key] = case[key].clone();
    }
    let got = json!({"derivatives": {"cases": [kept]}});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/testdes-designs.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(got, fixture),
        Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), "testdes designs"),
    }
}

/// T138: vanilla case 1's strip lift coefficients for the 3D panel's
/// colour test (crates/volar-lsp/tests/run/vanilla-strips.json): each
/// surface's name and per strip `cl`, `cl_norm` and `c_cl`, as `volar solve
/// --json` gives them (bit for bit with glibc's math, 1e-12 of the peak
/// off it). Set `VOLAR_UPDATE_SNAPSHOTS=1` to rewrite it.
#[test]
fn vanilla_strip_fixture() {
    let (mut s, uri) = server_with("vanilla");
    let got = run(&mut s, &uri, 1);
    let surfaces: Vec<Value> = got["result"]["cases"][0]["surfaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let strips: Vec<Value> = f["strips"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| json!({"cl": t["cl"], "cl_norm": t["cl_norm"], "c_cl": t["c_cl"]}))
                .collect();
            json!({"name": f["name"], "strips": strips})
        })
        .collect();
    assert_eq!(surfaces.len(), 5);
    let got = json!({"cases": [{"surfaces": surfaces}]});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/vanilla-strips.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(got, fixture),
        Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), "vanilla strips"),
    }
}

/// T3758: vanilla's modes with `moved_by_cores`, and the note that `volar
/// modes` prints, are the results panel's fixture
/// crates/volar-lsp/tests/run/vanilla-modes.json, checked as bd's below.
#[test]
fn modes_with_the_cores_note_are_the_panel_fixture() {
    let (mut s, uri) = server_with("vanilla");
    let got = s
        .handle_request(Request::new(
            RequestId::from(3),
            volar_lsp::run::METHOD.to_string(),
            json!({"textDocument": {"uri": uri}, "case": 1, "modes": true}),
        ))
        .response_result
        .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(runs_dir())
        .args(["modes", "vanilla.avl"])
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    let start = "volar modes: run case 1 of vanilla.run: ";
    let note = said.lines().find_map(|l| l.strip_prefix(start)).unwrap();
    let modes = got["modes"]["cases"][0]["modes"].as_array().unwrap();
    let modes = modes.iter().map(|m| {
        let mut m = m.clone();
        m.as_object_mut().unwrap().remove("vector");
        m
    });
    let got = json!({
        "modes": {
            "cases": [{"case": 1, "modes": modes.collect::<Vec<_>>()}],
            "moved_by_cores": got["modes"]["moved_by_cores"],
        },
        "note": note,
    });
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/vanilla-modes.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(got, fixture),
        Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), "vanilla modes"),
    }
}

/// T1629: `volar/run` with `"modes": true` adds `volar modes FILE --case N
/// --cg-margin --closed-forms --json --quiet` (T2821, T3781) under `"modes"`, and bd's modes table (each mode's name,
/// eigenvalue and the derived columns, without the eigenvectors) is the
/// results panel's fixture crates/volar-lsp/tests/run/bd-modes.json (bit for
/// bit with glibc's math, 1e-12 of the peak off it), and (T1634) its
/// eigenvectors are crates/volar-lsp/tests/run/bd-mode-shapes.json, checked
/// the same way. Set `VOLAR_UPDATE_SNAPSHOTS=1` to rewrite them.
#[test]
fn modes_are_volar_modes_json_and_the_panel_fixture() {
    for name in ["vanilla", "b737", "bd"] {
        for case in [1, 2] {
            let (mut s, uri) = server_with(name);
            let got = s
                .handle_request(Request::new(
                    RequestId::from(3),
                    volar_lsp::run::METHOD.to_string(),
                    json!({"textDocument": {"uri": uri}, "case": case, "modes": true}),
                ))
                .response_result
                .unwrap();
            let out = Command::new(env!("CARGO_BIN_EXE_volar"))
                .current_dir(runs_dir())
                .arg("modes")
                .arg(served_path(name))
                .args(["--case", &case.to_string(), "--json", "--quiet"])
                .args(["--cg-margin", "--closed-forms"])
                .output()
                .unwrap();
            let (ok, _, _) = solve_json(name, case);
            if !ok {
                // vanilla and b737 have one run case: no modes without a solve.
                assert_eq!(got["ok"], json!(false), "{name} {case}");
                assert_eq!(got["modes"], Value::Null, "{name} {case}");
                continue;
            }
            assert!(out.status.success(), "{name} {case}");
            assert_eq!(got["error"], Value::Null, "{name} {case}");
            assert!(got.get("derivatives").is_none(), "{name} {case}");
            let want: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(got["modes"], want, "{name} {case}");
            assert_eq!(
                got["modes"]["cases"][0]["case"],
                json!(case),
                "{name} {case}"
            );
            if name != "bd" || case != 1 {
                continue;
            }
            let modes: Vec<Value> = got["modes"]["cases"][0]["modes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| {
                    let mut m = m.clone();
                    m.as_object_mut().unwrap().remove("vector");
                    m
                })
                .collect();
            assert_eq!(modes.len(), 8);
            let got = json!({"modes": {"cases": [{"case": 1, "modes": modes}]}});
            let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../volar-lsp/tests/run/bd-modes.json");
            if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
                std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
            }
            let fixture: Value =
                serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
            match volar_testdata::exact_match_tol() {
                None => assert_eq!(got, fixture),
                Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), "bd modes"),
            }
            // T1634: each mode's name and eigenvector, for the shape tables
            // (crates/volar-lsp/tests/run/bd-mode-shapes.json), with its
            // phase fixed (largest component real and positive): a
            // complex eigenvector holds only up to a complex factor, and
            // faer's phase follows the math library's rounding (Windows
            // gave the Dutch roll's conjugate phase). The panel shows
            // shapes relative to the largest angle, whatever the phase.
            let shapes: Vec<Value> = want["cases"][0]["modes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| json!({"name": m["name"], "vector": phase_fixed(&m["vector"])}))
                .collect();
            assert!(
                shapes
                    .iter()
                    .all(|m| m["vector"].as_array().unwrap().len() == 12)
            );
            let got = json!({"modes": {"cases": [{"case": 1, "modes": shapes}]}});
            let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../volar-lsp/tests/run/bd-mode-shapes.json");
            if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
                std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
            }
            let fixture: Value =
                serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
            match volar_testdata::exact_match_tol() {
                None => assert_eq!(got, fixture),
                Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), "bd mode shapes"),
            }
        }
    }
}

/// T2896: bd case 1 with its CG moved aft (X_cg 5.0 in place of 3.4), where
/// the short period is two real roots and the modes' order differs: `volar
/// modes --json` is the results panel's fixture
/// crates/volar-lsp/tests/run/bd-modes-aft.json (eigenvectors phase-fixed as
/// above; bit for bit with glibc's math, 1e-12 of the peak off it). Set
/// `VOLAR_UPDATE_SNAPSHOTS=1` to rewrite it.
#[test]
fn modes_at_an_aft_cg_are_the_panel_fixture() {
    let dir = std::env::temp_dir().join(format!("volar-aft-cg-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let f = f.unwrap().path();
        if f.is_file() {
            std::fs::copy(&f, dir.join(f.file_name().unwrap())).unwrap();
        }
    }
    let run = dir.join("bd.run");
    let text = std::fs::read_to_string(&run).unwrap();
    assert!(text.contains("X_cg      =   3.40000"), "bd.run's own CG");
    std::fs::write(
        &run,
        text.replacen("X_cg      =   3.40000", "X_cg      =   5.00000", 1),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .arg("modes")
        .arg(dir.join("bd.avl"))
        .args(["--case", "1", "--json", "--quiet"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let want: Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut modes = want["cases"][0]["modes"].as_array().unwrap().clone();
    for m in &mut modes {
        m["vector"] = phase_fixed(&m["vector"]);
    }
    let short: Vec<&Value> = modes
        .iter()
        .filter(|m| m["name"] == "short_period")
        .collect();
    assert_eq!(short.len(), 2);
    assert!(short.iter().all(|m| m["im"] == 0.0), "two real roots");
    let got = json!({"modes": {"cases": [{"case": 1, "modes": modes}]}});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/bd-modes-aft.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(got, fixture),
        Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), "bd modes, aft CG"),
    }
}

/// T1630: `volar/run` with `"trimCl": X` is `volar trim FILE --case N --json
/// --quiet --cl X` (CL reaches X), and its derivatives are `volar derivs` at
/// the trimmed alpha and deflections.
#[test]
fn a_cl_target_is_volar_trim_cl_and_derivs_at_its_state() {
    for (name, cl) in [("b737", 0.5), ("bd", 0.3), ("vanilla", 1.0)] {
        let (mut s, uri) = server_with(name);
        let got = s
            .handle_request(Request::new(
                RequestId::from(3),
                volar_lsp::run::METHOD.to_string(),
                json!({"textDocument": {"uri": uri}, "case": 1, "trimCl": cl, "derivatives": true}),
            ))
            .response_result
            .unwrap();
        assert_eq!(got["ok"], json!(true), "{name}: {got}");
        assert_eq!(got["error"], Value::Null, "{name}");
        let volar = |args: &[String]| -> Value {
            let out = Command::new(env!("CARGO_BIN_EXE_volar"))
                .current_dir(runs_dir())
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "{name} {args:?}");
            serde_json::from_slice(&out.stdout).unwrap()
        };
        let file = served_path(name).display().to_string();
        let common = |cmd: &str| -> Vec<String> {
            [cmd, &file, "--case", "1", "--json", "--quiet"]
                .map(String::from)
                .to_vec()
        };
        let mut trim = common("trim");
        trim.extend(["--cl".to_string(), format!("{cl}")]);
        assert_eq!(got["result"], volar(&trim), "{name}");
        let reached = got["result"]["cases"][0]["totals"]["CL"].as_f64().unwrap();
        assert!((reached - cl).abs() < 1e-10, "{name}: CL {reached}");
        assert!(
            got["result"]["cases"][0]["trim"].is_object()
                || got["result"]["cases"][0]["trim"].is_array(),
            "{name}"
        );
        let mut derivs = common("derivs");
        derivs.extend(["--by-surface", "--per-g"].map(String::from));
        derivs.extend(volar_lsp::run::trimmed_state(&got["result"]));
        assert_eq!(got["derivatives"], volar(&derivs), "{name}");
        // At another state than the run case's own: other derivatives.
        let own = volar(
            &[
                common("derivs"),
                ["--by-surface", "--per-g"].map(String::from).to_vec(),
            ]
            .concat(),
        );
        assert_ne!(got["derivatives"], own, "{name}");
    }
}

/// T3945: test.run has no speed, so its derivatives come without `per_g`, and
/// with nothing said; b737's own have it.
#[test]
fn derivatives_without_a_speed_have_no_pull_up() {
    for (name, speed) in [("test", false), ("b737", true)] {
        let (mut s, uri) = server_with(name);
        let got = s
            .handle_request(Request::new(
                RequestId::from(3),
                volar_lsp::run::METHOD.to_string(),
                json!({"textDocument": {"uri": uri}, "case": 1, "derivatives": true}),
            ))
            .response_result
            .unwrap();
        assert_eq!(got["ok"], true, "{name}: {}", got["error"]);
        assert!(got["error"].is_null(), "{name}: {}", got["error"]);
        let case = &got["derivatives"]["cases"][0];
        assert!(case["neutral_point"].is_number(), "{name}");
        assert_eq!(case.get("per_g").is_some(), speed, "{name}");
    }
}

/// T3914: a static margin is `volar trim --static-margin`, and all else the
/// run is asked for is that of the place it found.
#[test]
fn a_static_margin_is_volar_trims_and_the_rest_is_at_its_place() {
    let (mut s, uri) = server_with("b737");
    let mut ask = |target: Value| -> Value {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 1, "derivatives": true,
            "modes": true, "convergence": true, "wholeAngles": true, "shear": true,
            "zeroMoments": {"cm": ["elevator"]}});
        for (k, v) in target.as_object().unwrap() {
            p[k] = v.clone();
        }
        let got = s.handle_request(Request::new(
            RequestId::from(3),
            volar_lsp::run::METHOD.to_string(),
            p,
        ));
        got.response_result.unwrap()
    };
    let file = served_path("b737").display().to_string();
    for percent in [10.0, -7.5] {
        let got = ask(json!({"trimStaticMargin": percent}));
        assert_eq!(got["ok"], json!(true), "{got}");
        assert_eq!(got["error"], Value::Null);
        let margin = format!("--static-margin={percent}");
        let args = ["trim", &file, "--case", "1", "--json", "--quiet"];
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .args(args)
            .args(["--cm-zero", "elevator", &margin])
            .output()
            .unwrap();
        assert!(out.status.success());
        let own: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(got["result"], own);
        let reached = &got["derivatives"]["cases"][0]["static_margin"];
        let reached = reached.as_f64().unwrap();
        assert!((reached - percent / 100.0).abs() < 1e-9, "{reached}");
        for key in ["modes", "margins", "shear", "convergence"] {
            assert!(got[key].is_object(), "{key}");
        }
        // The same as with that place typed in.
        let x = &got["result"]["cases"][0]["reference"]["xyz"][0];
        assert_eq!(got, ask(json!({"trimCg": x})), "{percent}");
    }
}

/// T1648: `volar/run` with `"trimVelocity": V` and `"zeroMoments"` is `volar
/// trim FILE --case N --json --quiet --velocity V --cm-zero NAME ...`, and
/// its derivatives are `volar derivs` at the trimmed alpha and deflections.
#[test]
fn velocity_and_zero_moment_targets_are_volar_trim() {
    let volar = |args: &[String]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let (mut s, uri) = server_with("b737");
    let file = served_path("b737").display().to_string();
    let common = |cmd: &str| -> Vec<String> {
        [cmd, &file, "--case", "1", "--json", "--quiet"]
            .map(String::from)
            .to_vec()
    };
    for (params, extra) in [
        (json!({"trimVelocity": 230}), vec!["--velocity", "230"]),
        (
            json!({"trimVelocity": 230, "zeroMoments": {"cm": ["elevator"], "roll": ["aileron"], "yaw": ["rudder"]}}),
            vec![
                "--velocity",
                "230",
                "--cm-zero",
                "elevator",
                "--roll-zero",
                "aileron",
                "--yaw-zero",
                "rudder",
            ],
        ),
        (
            json!({"zeroMoments": {"roll": ["aileron"]}}),
            vec!["--roll-zero", "aileron"],
        ),
        // T3895: a pull-up, a push-over at another speed, and with a control.
        (json!({"trimLoadFactor": 2}), vec!["--load-factor", "2"]),
        (
            json!({"trimLoadFactor": -0.5, "trimVelocity": 230}),
            vec!["--load-factor=-0.5", "--velocity", "230"],
        ),
        (
            json!({"trimLoadFactor": 2, "trimCg": 67, "zeroMoments": {"cm": ["elevator"]}}),
            vec!["--load-factor", "2", "--cm-zero", "elevator", "--cg=67"],
        ),
        // T3316: the center of gravity, by itself and with a target.
        (json!({"trimCg": 67}), vec!["--cg=67"]),
        (
            json!({"trimCg": 60.5, "trimCl": 0.5}),
            vec!["--cl", "0.5", "--cg=60.5"],
        ),
    ] {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 1, "derivatives": true});
        for (k, v) in params.as_object().unwrap() {
            p[k] = v.clone();
        }
        let got = s
            .handle_request(Request::new(
                RequestId::from(3),
                volar_lsp::run::METHOD.to_string(),
                p,
            ))
            .response_result
            .unwrap();
        assert_eq!(got["ok"], json!(true), "{params}: {got}");
        assert_eq!(got["error"], Value::Null, "{params}");
        let mut trim = common("trim");
        trim.extend(extra.iter().map(|a| a.to_string()));
        assert_eq!(got["result"], volar(&trim), "{params}");
        let mut derivs = common("derivs");
        derivs.push("--by-surface".to_string());
        // T3946: the state file of a trim for a speed doesn't hold it.
        let speed = params["trimVelocity"].as_f64();
        derivs.push(speed.map_or("--per-g".to_string(), |v| format!("--per-g={v}")));
        derivs.extend(volar_lsp::run::trimmed_state(&got["result"]));
        // T3316: about the place asked for, with the static margin there.
        if let Some(x) = params["trimCg"].as_f64() {
            derivs.push(format!("--cg={x}"));
            assert_eq!(got["result"]["cases"][0]["reference"]["xyz"][0], json!(x));
            let d = &got["derivatives"]["cases"][0];
            let (np, margin) = (&d["neutral_point"], &d["static_margin"]);
            let (np, margin) = (np.as_f64().unwrap(), margin.as_f64().unwrap());
            assert!((margin - (np - x) / 11.0).abs() < 1e-12, "{margin} {np}");
        }
        assert_eq!(got["derivatives"], volar(&derivs), "{params}");
    }
    // T3895: test.run's case has no speed: the program's reason comes back.
    let (mut still, still_uri) = server_with("test");
    let got = still
        .handle_request(Request::new(
            RequestId::from(6),
            volar_lsp::run::METHOD.to_string(),
            json!({"textDocument": {"uri": still_uri}, "case": 1, "trimLoadFactor": 2}),
        ))
        .response_result
        .unwrap();
    assert_eq!(got["ok"], json!(false), "{got}");
    let why = got["error"].as_str().unwrap();
    assert!(
        why.contains("--load-factor 2: run case 1 of")
            && why.contains("has no velocity above zero; give one with --velocity"),
        "{why}"
    );
    // T1649: bd case 2, a banked turn: the velocity turns its rates, and
    // the derivatives take them (and beta) from the trim.
    let (mut bd, bd_uri) = server_with("bd");
    let got = bd
        .handle_request(Request::new(
            RequestId::from(5),
            volar_lsp::run::METHOD.to_string(),
            json!({"textDocument": {"uri": bd_uri}, "case": 2, "derivatives": true, "trimVelocity": 7}),
        ))
        .response_result
        .unwrap();
    assert_eq!(got["ok"], json!(true), "{got}");
    let at = volar_lsp::run::trimmed_state(&got["result"]);
    // (p'b/2V is trimmed to zero: round-off with glibc, exactly zero with
    // musl, so --roll-rate may be left out.)
    for flag in [
        "--alpha",
        "--beta",
        "--pitch-rate",
        "--yaw-rate",
        "--control",
    ] {
        assert!(at.iter().any(|a| a == flag), "{flag} in {at:?}");
    }
    let bd_file = served_path("bd").display().to_string();
    let mut derivs: Vec<String> = [
        "derivs",
        "--by-surface",
        "--per-g=7",
        &bd_file,
        "--case",
        "2",
        "--json",
        "--quiet",
    ]
    .map(String::from)
    .to_vec();
    derivs.extend(at);
    assert_eq!(got["derivatives"], volar(&derivs));
    let mut own: Vec<String> = [
        "derivs",
        "--by-surface",
        "--per-g",
        &bd_file,
        "--case",
        "2",
        "--json",
        "--quiet",
    ]
    .map(String::from)
    .to_vec();
    own.extend([
        "--alpha".to_string(),
        format!("{}", got["result"]["cases"][0]["state"]["alpha"]),
    ]);
    assert_ne!(got["derivatives"], volar(&own));
    // A control the trim can't use: volar trim's own error, no derivatives.
    let got = s
        .handle_request(Request::new(
            RequestId::from(4),
            volar_lsp::run::METHOD.to_string(),
            json!({"textDocument": {"uri": uri}, "case": 1, "derivatives": true, "zeroMoments": {"cm": ["canard"]}}),
        ))
        .response_result
        .unwrap();
    assert_eq!(got["ok"], json!(false), "{got}");
    assert_eq!(got["derivatives"], Value::Null);
    let error = got["error"].as_str().unwrap();
    assert!(error.contains("has no control named"), "{error}");
}

/// T1626: vanilla case 1's surfaces and strips as the results panel's strip
/// tables read them (crates/volar-lsp/tests/run/vanilla-strip-table.json):
/// each surface's name, its CL on Sref and on its own area (T1632) and each
/// strip's FS listing values from `volar solve
/// --json` (bit for bit with glibc's math, 1e-12 of the peak off it),
/// without `xcp`: a strip with almost no lift (the fin's) has a centre of
/// pressure that is rounding noise off glibc (0.43 against 0.29 under
/// musl). Set `VOLAR_UPDATE_SNAPSHOTS=1` to rewrite it.
#[test]
fn vanilla_strip_table_fixture() {
    const KEYS: [&str; 14] = [
        "number", "Xle", "Yle", "Zle", "chord", "area", "c_cl", "ai", "cl_norm", "cl", "cd", "cdv",
        "cm_c4", "cm_LE",
    ];
    let (mut s, uri) = server_with("vanilla");
    let got = run(&mut s, &uri, 1);
    let (_, stdout, _) = solve_json("vanilla", 1);
    assert_eq!(
        got["result"],
        serde_json::from_str::<Value>(&stdout).unwrap()
    );
    let surfaces: Vec<Value> = got["result"]["cases"][0]["surfaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let strips: Vec<Value> = f["strips"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| {
                    let mut o = serde_json::Map::new();
                    for k in KEYS {
                        assert!(!t[k].is_null(), "strip key {k}");
                        o.insert(k.to_string(), t[k].clone());
                    }
                    Value::Object(o)
                })
                .collect();
            json!({"name": f["name"], "CL": f["CL"], "CL_surface": f["CL_surface"], "strips": strips})
        })
        .collect();
    let got = json!({"schema": 1, "ok": true, "error": null, "stale": false,
                     "result": {"cases": [{"surfaces": surfaces}]}});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/vanilla-strip-table.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(got, fixture),
        Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), "vanilla strip table"),
    }
}

/// T3111: runs of the models with a surface without vortex elements
/// (tests/data/empty-strips) as the results panel's tables read them, with
/// the 3D view's words for each of their surfaces (`noVortices`):
/// crates/volar-lsp/tests/run/empty-strips.json. Set
/// `VOLAR_UPDATE_SNAPSHOTS=1` to rewrite it.
#[test]
fn empty_strips_fixture() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut got = serde_json::Map::new();
    for name in ["tail-last", "all-empty"] {
        let avl = root.join(format!("tests/data/empty-strips/{name}.avl"));
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
            .args(["solve", "--json"])
            .arg(&avl)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let run: Value = serde_json::from_slice(&out.stdout).unwrap();
        let text = std::fs::read_to_string(&avl).unwrap();
        let drawn = volar_lsp::geometry::avl_geometry(&text, Some(&avl));
        let notes: Vec<Value> = drawn["surfaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.get("noVortices").cloned().unwrap_or(Value::Null))
            .collect();
        let surfaces: Vec<Value> = run["cases"][0]["surfaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                let strips = f["strips"].as_array().unwrap().iter();
                let strips: Vec<Value> = strips.map(|t| json!({"number": t["number"]})).collect();
                json!({"name": f["name"], "chordwise": f["chordwise"], "strips": strips})
            })
            .collect();
        assert_eq!(surfaces.len(), notes.len(), "{name}");
        got.insert(name.into(), json!({"notes": notes, "surfaces": surfaces}));
    }
    let got = Value::Object(got);
    let snap = root.join("crates/volar-lsp/tests/run/empty-strips.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    assert_eq!(got, fixture);
}

/// T3195: the unsaved editor of a Latin-1 `.run` file runs with the names
/// of its Latin-1 model: the copy is Latin-1 too, so the answer is that of
/// `volar solve` on the edited file as the editor saves it.
#[test]
fn an_unsaved_latin1_run_editor_runs() {
    use volar_lsp::RUN_LANGUAGE;
    let d = std::env::temp_dir().join(format!(
        "volar-lsp-unsaved-latin1-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let latin1 = volar_testdata::workspace_root().join("tests/data/accents/latin1");
    for f in ["plane.avl", "plane.mass", "plane.run", "rumpf.dat"] {
        std::fs::copy(latin1.join(f), d.join(f)).unwrap();
    }
    let text = |f: &str| {
        let bytes = std::fs::read(d.join(f)).unwrap();
        volar_io::text::decode(&bytes).text.into_owned()
    };
    let edited = text("plane.run").replacen("1.50000", "4.50000", 1);
    assert_ne!(edited, text("plane.run"));
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    let uri = |f: &str| path_to_uri(&d.join(f)).unwrap();
    for (f, language, text) in [
        ("plane.avl", AVL_LANGUAGE, text("plane.avl")),
        ("plane.run", RUN_LANGUAGE, edited.clone()),
    ] {
        s.handle_notification(Notification::new(
            DidOpenTextDocument::METHOD.to_string(),
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri(f),
                    language_id: language.into(),
                    version: 1,
                    text,
                },
            },
        ));
        s.take_outbox();
    }
    let got = s
        .handle_request(Request::new(
            RequestId::from(9),
            volar_lsp::run::METHOD.to_string(),
            json!({"textDocument": {"uri": uri("plane.avl").as_str()}, "case": 1}),
        ))
        .response_result
        .unwrap();
    assert_eq!(got["ok"], json!(true), "{got}");
    assert_eq!(got["error"], Value::Null, "{got}");
    assert_eq!(got["stale"], json!(true));
    let saved = volar_io::text::latin1_bytes(&edited).unwrap();
    std::fs::write(d.join("saved.run"), saved).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(&d)
        .args(["solve", "plane.avl", "--case", "1", "--json", "--quiet"])
        .args(["--run", "saved.run"])
        .output()
        .unwrap();
    let want: Value = serde_json::from_slice(&out.stdout).unwrap();
    let case = &got["result"]["cases"][0];
    assert_eq!(*case, want["cases"][0]);
    assert_eq!(
        case["title"],
        json!("0\u{b0} Schr\u{e4}ge, gr\u{f6}\u{df}er")
    );
    let flap = &case["controls"][0];
    assert_eq!(flap["name"], json!("Kl\u{f6}ppe"), "{case}");
    let deflection = flap["deflection"].as_f64().unwrap();
    assert!((deflection - 4.5).abs() < 1e-12, "{flap}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// T1639: an open `.run` editor's unsaved text runs: vanilla's `.run` with
/// a sixth case added (case 5 retitled), not saved, runs case 6 (with its
/// derivatives and modes) exactly as `volar solve`, `derivs` and `modes`
/// do with `--run` naming a saved copy of that text; the answer is stale,
/// the temporary copy beside the `.avl` file is gone afterwards, and the
/// saved text (the editor equal to the file) runs without a copy.
#[test]
fn an_unsaved_run_editor_runs() {
    use volar_lsp::RUN_LANGUAGE;
    let d = std::env::temp_dir().join(format!(
        "volar-lsp-unsaved-run-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
    }
    let avl = d.join("vanilla.avl");
    let uri = path_to_uri(&avl).unwrap();
    let path = volar_lsp::diagnostics::uri_to_path(&uri).unwrap();
    let run = std::fs::read_to_string(d.join("vanilla.run")).unwrap();
    let last = run.rfind(" -----").unwrap();
    let sixth = run[last..].replacen("Run case  5:   -unnamed-", "Run case  6:   Added case", 1);
    assert_ne!(sixth, run[last..]);
    let edited = format!("{run}{sixth}");
    let saved_copy = d.join("saved-copy.run");
    std::fs::write(&saved_copy, &edited).unwrap();
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    let open = |s: &mut Server, uri: &str, language: &str, text: &str| {
        s.handle_notification(Notification::new(
            DidOpenTextDocument::METHOD.to_string(),
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri.parse().unwrap(),
                    language_id: language.into(),
                    version: 1,
                    text: text.to_string(),
                },
            },
        ));
        s.take_outbox();
    };
    open(
        &mut s,
        uri.as_str(),
        AVL_LANGUAGE,
        &std::fs::read_to_string(&avl).unwrap(),
    );
    let run_uri = path_to_uri(&d.join("vanilla.run")).unwrap();
    open(&mut s, run_uri.as_str(), RUN_LANGUAGE, &edited);
    let ask = |s: &mut Server, case: usize| -> Value {
        s.handle_request(Request::new(
            RequestId::from(9),
            volar_lsp::run::METHOD.to_string(),
            json!({"textDocument": {"uri": uri.as_str()}, "case": case, "derivatives": true, "modes": true,
                   "convergence": true, "shear": true}),
        ))
        .response_result
        .unwrap()
    };
    let cli = |command: &str, case: usize| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(&d)
            .arg(command)
            .arg(&path)
            .args(["--case", &case.to_string(), "--json", "--quiet", "--run"])
            .arg(&saved_copy)
            .args((command == "modes").then_some("--cg-margin"))
            .args((command == "modes").then_some("--closed-forms"))
            .args((command == "derivs").then_some("--by-surface"))
            .args((command == "derivs").then_some("--per-g"))
            .args((command == "shear").then_some("--torsion"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{command}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    // The `.run` path in each answer names the file read: blank it.
    let blank = |mut v: Value| {
        if v.get("run").is_some() {
            v["run"] = Value::Null;
        }
        v
    };
    let got = ask(&mut s, 6);
    assert_eq!(got["ok"], json!(true), "{got}");
    assert_eq!(got["error"], Value::Null, "{got}");
    assert_eq!(got["stale"], json!(true));
    assert_eq!(got["result"]["cases"][0]["title"], json!("Added case"));
    assert_eq!(blank(got["result"].clone()), blank(cli("solve", 6)));
    assert_eq!(blank(got["derivatives"].clone()), blank(cli("derivs", 6)));
    assert_eq!(blank(got["modes"].clone()), blank(cli("modes", 6)));
    // T2671: the shear and bending curves too, a torsion at each station.
    assert_eq!(blank(got["shear"].clone()), blank(cli("shear", 6)));
    let stations = got["shear"]["cases"][0]["surfaces"][0]["stations"].as_array();
    assert!(stations.unwrap().iter().all(|s| s["torsion"].is_number()));
    // T2827: the mesh convergence reads the same text.
    let (want, _) = convergence_of(&path, 6, &["--run", saved_copy.to_str().unwrap()]);
    assert_eq!(got["convergence"], want["cases"][0]["convergence"]);
    assert!(want["cases"][0]["convergence"]["CL"]["error"].is_number());
    let left: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".volar-unsaved-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // The editor equal to the file: no copy, not stale; case 6 is gone.
    open(&mut s, run_uri.as_str(), RUN_LANGUAGE, &run);
    let got = ask(&mut s, 5);
    assert_eq!(got["stale"], json!(false), "{got}");
    let read = got["result"]["run"].as_str().unwrap();
    assert!(
        read.ends_with("vanilla.run") && !read.contains(".volar-unsaved-"),
        "{read}"
    );
    assert_eq!(ask(&mut s, 6)["ok"], json!(false));
    let _ = std::fs::remove_dir_all(&d);
}

/// T1671: an open `.mass` editor's unsaved text runs: bd.mass with Lunit
/// 0.03 m (for 0.0254 m), not saved, trims bd case 1 to 10 velocity units
/// (with its derivatives and modes) exactly as `volar trim`, `derivs` and
/// `modes` do with `--mass` naming a saved copy of that text, and not as
/// the saved bd.mass does; the answer is stale, the temporary copy beside
/// the `.avl` file is gone afterwards, and the saved text runs as before.
#[test]
fn an_unsaved_mass_editor_runs() {
    use volar_lsp::MASS_LANGUAGE;
    let d = std::env::temp_dir().join(format!(
        "volar-lsp-unsaved-mass-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
    }
    let avl = d.join("bd.avl");
    let uri = path_to_uri(&avl).unwrap();
    let path = volar_lsp::diagnostics::uri_to_path(&uri).unwrap();
    let mass = std::fs::read_to_string(d.join("bd.mass")).unwrap();
    let edited = mass.replacen("Lunit = 0.0254 m", "Lunit = 0.03 m", 1);
    assert_ne!(edited, mass);
    let saved_copy = d.join("saved-copy.mass");
    std::fs::write(&saved_copy, &edited).unwrap();
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    let open = |s: &mut Server, uri: &str, language: &str, text: &str| {
        s.handle_notification(Notification::new(
            DidOpenTextDocument::METHOD.to_string(),
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri.parse().unwrap(),
                    language_id: language.into(),
                    version: 1,
                    text: text.to_string(),
                },
            },
        ));
        s.take_outbox();
    };
    open(
        &mut s,
        uri.as_str(),
        AVL_LANGUAGE,
        &std::fs::read_to_string(&avl).unwrap(),
    );
    let mass_uri = path_to_uri(&d.join("bd.mass")).unwrap();
    open(&mut s, mass_uri.as_str(), MASS_LANGUAGE, &edited);
    let ask = |s: &mut Server| -> Value {
        s.handle_request(Request::new(
            RequestId::from(9),
            volar_lsp::run::METHOD.to_string(),
            json!({"textDocument": {"uri": uri.as_str()}, "case": 1, "derivatives": true,
                   "modes": true, "trimVelocity": 10}),
        ))
        .response_result
        .unwrap()
    };
    let cli = |command: &str, extra: &[String], mass: Option<&std::path::Path>| -> Value {
        let mut c = Command::new(env!("CARGO_BIN_EXE_volar"));
        c.current_dir(&d)
            .arg(command)
            .arg(&path)
            .args(["--case", "1", "--json", "--quiet"])
            .args((command == "modes").then_some("--cg-margin"))
            .args((command == "modes").then_some("--closed-forms"))
            .args((command == "derivs").then_some("--by-surface"))
            .args((command == "derivs").then_some("--per-g=10"))
            .args(extra);
        if let Some(m) = mass {
            c.arg("--mass").arg(m);
        }
        let out = c.output().unwrap();
        assert!(
            out.status.success(),
            "{command}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let velocity = ["--velocity".to_string(), "10".to_string()];
    let got = ask(&mut s);
    assert_eq!(got["ok"], json!(true), "{got}");
    assert_eq!(got["error"], Value::Null, "{got}");
    assert_eq!(got["stale"], json!(true));
    let trim = cli("trim", &velocity, Some(&saved_copy));
    assert_eq!(got["result"], trim);
    assert_ne!(got["result"], cli("trim", &velocity, None));
    let at = volar_lsp::run::trimmed_state(&got["result"]);
    assert_eq!(got["derivatives"], cli("derivs", &at, Some(&saved_copy)));
    assert_eq!(got["modes"], cli("modes", &velocity, Some(&saved_copy)));
    assert_ne!(got["modes"], cli("modes", &velocity, None));
    let left: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".volar-unsaved-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // The editor equal to the file: no copy, not stale, the saved mass.
    open(&mut s, mass_uri.as_str(), MASS_LANGUAGE, &mass);
    let got = ask(&mut s);
    assert_eq!(got["stale"], json!(false), "{got}");
    assert_eq!(got["result"], cli("trim", &velocity, None));
    let _ = std::fs::remove_dir_all(&d);
}

/// T1663: a trim target with `"modes": true` runs `volar modes` with the
/// same targets: the answer's `"modes"` is that command's JSON.
#[test]
fn trim_targets_go_with_modes() {
    let (mut s, uri) = server_with("bd");
    let file = served_path("bd").display().to_string();
    for (params, extra) in [
        (json!({"trimCl": 0.5}), vec!["--cl", "0.5"]),
        (json!({"trimVelocity": 7}), vec!["--velocity", "7"]),
        (
            json!({"trimCl": 0.6, "zeroMoments": {"cm": ["elevator"], "yaw": ["rudder"]}}),
            vec![
                "--cl",
                "0.6",
                "--cm-zero",
                "elevator",
                "--yaw-zero",
                "rudder",
            ],
        ),
    ] {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 2, "modes": true});
        for (k, v) in params.as_object().unwrap() {
            p[k] = v.clone();
        }
        let got = s
            .handle_request(Request::new(
                RequestId::from(3),
                volar_lsp::run::METHOD.to_string(),
                p,
            ))
            .response_result
            .unwrap();
        assert_eq!(got["ok"], json!(true), "{params}: {got}");
        assert_eq!(got["error"], Value::Null, "{params}");
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .args([
                "modes",
                &file,
                "--case",
                "2",
                "--json",
                "--quiet",
                "--cg-margin",
                "--closed-forms",
            ])
            .args(&extra)
            .output()
            .unwrap();
        assert!(out.status.success(), "{extra:?}");
        let want: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(got["modes"], want, "{params}");
        // The targets change the modes.
        let plain = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .args([
                "modes",
                &file,
                "--case",
                "2",
                "--json",
                "--quiet",
                "--cg-margin",
                "--closed-forms",
            ])
            .output()
            .unwrap();
        let plain: Value = serde_json::from_slice(&plain.stdout).unwrap();
        assert_ne!(got["modes"], plain, "{params}");
    }
}

/// T1907: `"levels"` with `"modes": true` runs `volar modes --levels`: the
/// answer's `"modes"` is that command's JSON, every mode has a `level` and
/// the short period its `cap`; without it no mode has a level, and with a
/// trim target the levels go with the targets.
#[test]
fn levels_go_to_volar_modes() {
    let (mut s, uri) = server_with("bd");
    let file = served_path("bd").display().to_string();
    let modes = |v: &Value| v["cases"][0]["modes"].as_array().unwrap().clone();
    for (params, extra) in [
        (json!({"levels": "A,IIL"}), vec!["--levels", "A,IIL"]),
        // T1890: with the condition numbers too.
        (
            json!({"levels": "A,IIL", "conditions": true}),
            vec!["--levels", "A,IIL", "--conditions"],
        ),
        (json!({"levels": "C,IV"}), vec!["--levels", "C,IV"]),
        (
            json!({"levels": "B,I", "trimCl": 0.5}),
            vec!["--cl", "0.5", "--levels", "B,I"],
        ),
    ] {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 2, "modes": true});
        for (k, v) in params.as_object().unwrap() {
            p[k] = v.clone();
        }
        let got = s
            .handle_request(Request::new(
                RequestId::from(3),
                volar_lsp::run::METHOD.to_string(),
                p,
            ))
            .response_result
            .unwrap();
        assert_eq!(got["ok"], json!(true), "{params}: {got}");
        assert_eq!(got["error"], Value::Null, "{params}");
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .args([
                "modes",
                &file,
                "--case",
                "2",
                "--json",
                "--quiet",
                "--cg-margin",
                "--closed-forms",
            ])
            .args(&extra)
            .output()
            .unwrap();
        assert!(out.status.success(), "{extra:?}");
        let want: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(got["modes"], want, "{params}");
        let got = modes(&got["modes"]);
        assert!(got.iter().all(|m| m["level"].is_string()), "{params}");
        let sp: Vec<&Value> = got.iter().filter(|m| m["name"] == "short_period").collect();
        assert!(!sp.is_empty(), "{params}");
        assert!(sp.iter().all(|m| m["cap"].is_number()), "{params}");
        assert!(
            got.iter()
                .filter(|m| m["name"] != "short_period")
                .all(|m| m.get("cap").is_none()),
            "{params}"
        );
    }
    let plain = s
        .handle_request(Request::new(
            RequestId::from(4),
            volar_lsp::run::METHOD.to_string(),
            json!({"textDocument": {"uri": uri}, "case": 2, "modes": true}),
        ))
        .response_result
        .unwrap();
    assert!(
        modes(&plain["modes"])
            .iter()
            .all(|m| m.get("level").is_none())
    );
}

/// `volar solve FILE --case N --convergence --json --quiet` with `extra`:
/// its JSON (null without one) and its error output.
fn convergence_of(file: &std::path::Path, case: usize, extra: &[&str]) -> (Value, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(file.parent().unwrap())
        .arg("solve")
        .arg(file)
        .args(["--case", &case.to_string(), "--convergence", "--json"])
        .arg("--quiet")
        .args(extra)
        .output()
        .unwrap();
    let json = match out.status.success() {
        true => serde_json::from_slice(&out.stdout).unwrap(),
        false => Value::Null,
    };
    (json, String::from_utf8(out.stderr).unwrap())
}

/// T2827: `"convergence": true` adds the `convergence` object of `volar
/// solve --convergence --json` (and leaves `result` the plain solve's); d81,
/// whose doubled fuselage AVL can't take, keeps its result and says why
/// there is no estimate; without it (or with false) there is no key.
#[test]
fn convergence_is_volar_solves() {
    // b737 with three vortices along each chord: the estimate solves a mesh
    // twice as fine, which takes 16 s with its own (T2725).
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-converge-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["b737.run", "b737.mass", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let text = std::fs::read_to_string(runs_dir().join("b737.avl")).unwrap();
    let coarse = volar_testdata::with_chordwise(&text, 3);
    std::fs::write(dir.join("b737.avl"), coarse).unwrap();
    for (name, case) in [("bd", 2), ("b737", 1), ("d81", 1)] {
        let folder = if name == "b737" { &dir } else { &runs_dir() };
        let (mut s, uri) = server_at(&folder.join(format!("{name}.avl")));
        let file = volar_lsp::diagnostics::uri_to_path(&uri.parse().unwrap()).unwrap();
        let mut ask = |convergence: Option<bool>| {
            let mut p = json!({"textDocument": {"uri": uri}, "case": case});
            if let Some(c) = convergence {
                p["convergence"] = json!(c);
            }
            s.handle_request(Request::new(
                RequestId::from(6),
                volar_lsp::run::METHOD.to_string(),
                p,
            ))
            .response_result
            .unwrap()
        };
        let plain = ask(None);
        assert_eq!(plain["ok"], json!(true), "{name}");
        assert_eq!(plain["error"], Value::Null, "{name}");
        assert!(plain.get("convergence").is_none(), "{name}");
        assert_eq!(ask(Some(false)), plain, "{name}");
        let got = ask(Some(true));
        assert_eq!(got["ok"], json!(true), "{name}");
        assert_eq!(got["result"], plain["result"], "{name}");
        let (want, stderr) = convergence_of(&file, case, &[]);
        if name == "d81" {
            assert_eq!(got["convergence"], Value::Null);
            assert_eq!(want, Value::Null);
            let e = got["error"].as_str().unwrap();
            assert_eq!(
                e.trim_end(),
                format!("volar solve --convergence: {}", stderr.trim_end())
            );
            assert!(
                e.contains("surface 'Fuselage': twice its Nchordwise is 64, over AVL's 50"),
                "{e}"
            );
            continue;
        }
        assert_eq!(got["error"], Value::Null, "{name}");
        assert_eq!(
            got["convergence"], want["cases"][0]["convergence"],
            "{name}"
        );
        for k in ["CL", "CDind"] {
            assert!(got["convergence"][k]["error"].is_number(), "{name} {k}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3153: with `"modes": true` come the `margins` of `volar modes --margins`,
/// `1,0` as `down` and `1,3` as `up`, of a trim's targets too; plane's are
/// crates/volar-lsp/tests/run/plane-margins.json. Without the modes there is
/// no key, and where a case has no modes they are null without a word of
/// their own.
#[test]
fn margins_are_volar_modes_and_the_panel_fixture() {
    let mut fixture = Value::Null;
    for (name, case, asked, targets) in [
        ("plane", 1, json!({"modes": true}), &[][..]),
        (
            "bd",
            2,
            json!({"modes": true, "trimCl": 0.5}),
            &["--cl=0.5"],
        ),
    ] {
        let (mut s, uri) = server_with(name);
        let mut ask = |more: &Value| {
            let mut p = more.clone();
            p["textDocument"] = json!({"uri": uri});
            p["case"] = json!(case);
            let id = RequestId::from(6);
            let r = Request::new(id, volar_lsp::run::METHOD.to_string(), p);
            s.handle_request(r).response_result.unwrap()
        };
        let got = ask(&asked);
        assert_eq!(got["error"], Value::Null, "{name}");
        for (key, range) in [("down", "--margins=1,0"), ("up", "--margins=1,3")] {
            let out = Command::new(env!("CARGO_BIN_EXE_volar"))
                .current_dir(runs_dir())
                .arg("modes")
                .arg(served_path(name))
                .args(["--case", &case.to_string(), "--json", "--quiet", range])
                .args(targets)
                .output()
                .unwrap();
            let want: Value = serde_json::from_slice(&out.stdout).unwrap();
            let want = &want["cases"][0]["margins"];
            assert_eq!(want.as_array().unwrap().len(), 40, "{name} {key}");
            assert_eq!(got["margins"][key], *want, "{name} {key}");
        }
        assert_eq!(got["margins"].as_object().unwrap().len(), 2);
        assert!(ask(&json!({})).get("margins").is_none(), "{name}");
        if name == "plane" {
            fixture = json!({"margins": got["margins"]});
        }
    }
    // d81's run case has no mass: a solve without modes.
    let (mut s, uri) = server_with("d81");
    let p = json!({"textDocument": {"uri": uri}, "case": 1, "modes": true});
    let r = Request::new(RequestId::from(6), volar_lsp::run::METHOD.to_string(), p);
    let got = s.handle_request(r).response_result.unwrap();
    assert_eq!((&got["ok"], &got["modes"]), (&json!(true), &Value::Null));
    assert_eq!(got["margins"], Value::Null);
    let said = got["error"].as_str().unwrap();
    assert!(
        said.contains("volar modes: ") && !said.contains("--margins"),
        "{said}"
    );
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/plane-margins.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(
            &snap,
            serde_json::to_string_pretty(&fixture).unwrap() + "\n",
        )
        .unwrap();
    }
    let want: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(fixture, want),
        Some(rel) => assert_close(&fixture, &want, rel * peak(&want), "plane's margins"),
    }
}

/// T3791: with `"convergence": true` comes the `trim_convergence` object of
/// `volar trim --trim-convergence --json`: of a trim's targets, which is
/// crates/volar-lsp/tests/run/vanilla-trim-convergence.json, of the run case's
/// own (vanilla's elevator) and with nothing moved where it has none. A case
/// that doesn't trim on the finer mesh keeps `convergence` and says why.
#[test]
fn trim_convergence_is_volar_trims_and_the_panel_fixture() {
    let mut fixture = Value::Null;
    for (name, case, asked, targets, moved) in [
        (
            "vanilla",
            1,
            json!({"trimCl": 0.4, "zeroMoments": {"cm": ["elevator"]}}),
            &["--cl=0.4", "--cm-zero=elevator"][..],
            Some(4),
        ),
        ("vanilla", 1, json!({}), &[], Some(4)),
        ("allegro", 1, json!({}), &[], Some(0)),
        ("bd", 1, json!({"trimCl": 4.267}), &["--cl=4.267"], None),
    ] {
        let (mut s, uri) = server_with(name);
        let mut ask = |convergence: bool| {
            let mut p = asked.clone();
            p["textDocument"] = json!({"uri": uri});
            p["case"] = json!(case);
            p["convergence"] = json!(convergence);
            let id = RequestId::from(6);
            let r = Request::new(id, volar_lsp::run::METHOD.to_string(), p);
            s.handle_request(r).response_result.unwrap()
        };
        let cli = |more: &[&str]| {
            let out = Command::new(env!("CARGO_BIN_EXE_volar"))
                .current_dir(runs_dir())
                .arg("trim")
                .arg(served_path(name))
                .args(["--case", &case.to_string(), "--json", "--quiet"])
                .args(targets)
                .args(more)
                .output()
                .unwrap();
            let said = String::from_utf8(out.stderr).unwrap();
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            let why = v["skipped"][0]["message"].as_str().unwrap_or(&said);
            let why = why.to_string();
            (out.status.success(), v["cases"][0].clone(), why)
        };
        let (got, plain) = (ask(true), ask(false));
        assert!(plain.get("trimConvergence").is_none(), "{name}");
        assert_eq!(got["result"], plain["result"], "{name}");
        let (_, held, _) = cli(&["--convergence"]);
        assert!(held["convergence"]["CL"]["error"].is_number(), "{name}");
        assert_eq!(got["convergence"], held["convergence"], "{name}");
        let (trims, again, said) = cli(&["--trim-convergence"]);
        assert_eq!(trims, moved.is_some(), "{name}: {said}");
        let Some(moved) = moved else {
            assert_eq!(got["trimConvergence"], Value::Null);
            let e = got["error"].as_str().unwrap();
            let last = format!("volar trim --trim-convergence: {}", said.trim_end());
            assert!(e.ends_with(&last), "{e}");
            assert!(e.contains("with twice the vortices"), "{e}");
            continue;
        };
        assert_eq!(got["trimConvergence"], again["trim_convergence"], "{name}");
        assert_eq!(got["error"], plain["error"], "{name}");
        let of = got["trimConvergence"]["moved"].as_array().unwrap();
        assert_eq!(of.len(), moved, "{name}: {of:?}");
        if fixture.is_null() {
            fixture = json!({"convergence": got["convergence"],
                             "trimConvergence": got["trimConvergence"]});
        }
    }
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/vanilla-trim-convergence.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(
            &snap,
            serde_json::to_string_pretty(&fixture).unwrap() + "\n",
        )
        .unwrap();
    }
    let want: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(fixture, want),
        Some(rel) => assert_close(&fixture, &want, rel * peak(&want), "vanilla trim"),
    }
}

/// T3245: `"wholeAngles": true` adds the `whole_angle_trim` object of `volar
/// trim --whole-angles --json`, with a trim's targets and the force options,
/// and leaves the rest; without it (or with false) there is no key.
#[test]
fn whole_angles_are_volar_trims() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-whole-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["b737.avl", "b737.run", "b737.mass", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    // Case 1 trims its Cm with the elevator; with the flap down.
    let run = std::fs::read_to_string(dir.join("b737.run")).unwrap();
    let flap = " flap         ->  flap        =   0.00000";
    assert!(run.contains(flap));
    let down = run.replacen(flap, " flap         ->  flap        =   10.0000", 1);
    std::fs::write(dir.join("b737.run"), down).unwrap();
    let (mut s, uri) = server_at(&dir.join("b737.avl"));
    let file = volar_lsp::diagnostics::uri_to_path(&uri.parse().unwrap()).unwrap();
    let mut ask = |more: Value| {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 1});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        let method = volar_lsp::run::METHOD.to_string();
        s.handle_request(Request::new(RequestId::from(6), method, p))
            .response_result
            .unwrap()
    };
    for (more, flags) in [
        (json!({}), &[][..]),
        (
            json!({"trimCl": 0.8, "forceOptions": ["trailing-legs"]}),
            &["--cl=0.8", "--trailing-legs"],
        ),
    ] {
        let mut plain = ask(more.clone());
        assert_eq!(plain["error"], Value::Null);
        assert!(plain.get("wholeAngles").is_none());
        let mut asked = more.clone();
        asked["wholeAngles"] = json!(false);
        assert_eq!(ask(asked.clone()), plain);
        asked["wholeAngles"] = json!(true);
        let got = ask(asked);
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(&dir)
            .arg("trim")
            .arg(&file)
            .args(["--json", "--quiet", "--whole-angles"])
            .args(flags)
            .output()
            .unwrap();
        let want: Value = serde_json::from_slice(&out.stdout).unwrap();
        let want = &want["cases"][0]["whole_angle_trim"];
        assert!(want["state"]["alpha"].is_number());
        assert_ne!(want["state"], plain["result"]["cases"][0]["state"]);
        plain["wholeAngles"] = want.clone();
        assert_eq!(got, plain, "{more}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2671: `"shear": true` adds `volar shear FILE --case N --torsion --json
/// --quiet` under `"shear"` and changes nothing else; without it (or with
/// false) there is no key. bd's curves are the results panel's fixture
/// crates/volar-lsp/tests/run/bd-shear.json (bit for bit with glibc's math,
/// 1e-12 of the peak off it; `VOLAR_UPDATE_SNAPSHOTS=1` rewrites it), and
/// supra's case 5 another with its `joints` (T3965), supra-shear.json.
#[test]
fn shear_is_volar_shears_and_the_panel_fixture() {
    for (name, case) in [
        ("plane", 1),
        ("bd", 1),
        ("bd", 2),
        ("b737", 1),
        ("supra", 5),
    ] {
        let (mut s, uri) = server_with(name);
        let mut ask = |shear: Option<bool>| {
            let mut p = json!({"textDocument": {"uri": uri}, "case": case});
            if let Some(v) = shear {
                p["shear"] = json!(v);
            }
            s.handle_request(Request::new(
                RequestId::from(6),
                volar_lsp::run::METHOD.to_string(),
                p,
            ))
            .response_result
            .unwrap()
        };
        let plain = ask(None);
        assert_eq!(plain["ok"], json!(true), "{name}");
        assert!(plain.get("shear").is_none(), "{name}");
        assert_eq!(ask(Some(false)), plain, "{name}");
        let mut got = ask(Some(true));
        let shear = got.as_object_mut().unwrap().remove("shear").unwrap();
        assert_eq!(got, plain, "{name}");
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .arg("shear")
            .arg(served_path(name))
            .args(["--case", &case.to_string(), "--torsion", "--json"])
            .arg("--quiet")
            .output()
            .unwrap();
        assert!(out.status.success(), "{name}");
        let want: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(shear, want, "{name} {case}");
        let surfaces = shear["cases"][0]["surfaces"].as_array().unwrap();
        assert_eq!(
            surfaces.len(),
            plain["result"]["cases"][0]["surfaces"]
                .as_array()
                .unwrap()
                .len(),
            "{name}"
        );
        // T2891: a strip of the solution's between each two of the root's,
        // the strips' and the tip's stations, at its own y (the panel's
        // stations outline their strip).
        let solved = &plain["result"]["cases"][0];
        let half = solved["reference"]["Bref"].as_f64().unwrap() / 2.0;
        for (curves, f) in surfaces.iter().zip(solved["surfaces"].as_array().unwrap()) {
            let stations = curves["stations"].as_array().unwrap();
            let strips = f["strips"].as_array().unwrap();
            assert_eq!(curves["name"], f["name"], "{name}");
            assert_eq!(stations.len(), strips.len() + 2, "{name}");
            for (station, strip) in stations[1..].iter().zip(strips) {
                let y = strip["Yle"].as_f64().unwrap() / half;
                assert!(
                    (station["y"].as_f64().unwrap() - y).abs() <= 1e-12,
                    "{name}"
                );
            }
        }
        let mut one = json!({"case": case, "surfaces": surfaces});
        let fixture = match (name, case) {
            ("bd", 1) => {
                assert!(shear["cases"][0].get("joints").is_none());
                "../volar-lsp/tests/run/bd-shear.json"
            }
            ("supra", 5) => {
                one["joints"] = shear["cases"][0]["joints"].clone();
                "../volar-lsp/tests/run/supra-shear.json"
            }
            _ => continue,
        };
        let got = json!({"shear": {"cases": [one]}});
        let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
        if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
            std::fs::write(&snap, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        }
        let fixture: Value =
            serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
        match volar_testdata::exact_match_tol() {
            None => assert_eq!(got, fixture),
            Some(rel) => assert_close(&got, &fixture, rel * peak(&fixture), name),
        }
    }
}

/// T1890: `"conditions": true` with `"modes": true` runs `volar modes
/// --conditions`: the answer's `"modes"` is that command's JSON and every
/// mode has a `condition` of at least 1; without it (or with false) none
/// has one, so the bd modes fixture keeps its fields.
#[test]
fn conditions_go_to_volar_modes() {
    let (mut s, uri) = server_with("bd");
    let file = served_path("bd").display().to_string();
    let ask = |s: &mut Server, conditions: Option<bool>| {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 1, "modes": true});
        if let Some(c) = conditions {
            p["conditions"] = json!(c);
        }
        s.handle_request(Request::new(
            RequestId::from(5),
            volar_lsp::run::METHOD.to_string(),
            p,
        ))
        .response_result
        .unwrap()
    };
    let got = ask(&mut s, Some(true));
    assert_eq!(got["error"], Value::Null);
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(runs_dir())
        .args([
            "modes",
            &file,
            "--case",
            "1",
            "--json",
            "--quiet",
            "--conditions",
            "--cg-margin",
            "--closed-forms",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let want: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(got["modes"], want);
    let modes = got["modes"]["cases"][0]["modes"].as_array().unwrap();
    assert_eq!(modes.len(), 8);
    assert!(
        modes
            .iter()
            .all(|m| m["condition"].as_f64().is_some_and(|c| c >= 1.0))
    );
    for c in [None, Some(false)] {
        let plain = ask(&mut s, c);
        let modes = plain["modes"]["cases"][0]["modes"].as_array().unwrap();
        assert!(modes.iter().all(|m| m.get("condition").is_none()), "{c:?}");
    }
}

/// T3250: `"downwash": true` adds `--elements=normalwash` to the solve or the
/// trim, beside `forces` too, and nothing without it. The panel's fixture
/// crates/volar-lsp/tests/run/b737-downwash.json is b737's case 1 with two
/// vortices along the chord: what the Downwash by source table and its chart
/// (T3254) read, and the strips' lists that its numbers are the averages of.
#[test]
fn downwash_is_the_normalwash_of_the_strips() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-wash-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["b737.run", "b737.mass", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let avl = std::fs::read_to_string(runs_dir().join("b737.avl")).unwrap();
    let coarse = volar_testdata::with_chordwise(&avl, 2);
    std::fs::write(dir.join("b737.avl"), coarse).unwrap();
    let (mut s, uri) = server_at(&dir.join("b737.avl"));
    let file = volar_lsp::diagnostics::uri_to_path(&uri.parse().unwrap()).unwrap();
    let mut fixture_now = Value::Null;
    for (more, args) in [
        (json!({}), &["solve", "--elements"][..]),
        (
            json!({"downwash": false, "forces": true}),
            &["solve", "--elements=force"],
        ),
        (
            json!({"downwash": true, "forces": true}),
            &["solve", "--elements=force,normalwash"],
        ),
        (
            json!({"pressures": true}),
            &["solve", "--elements=pressure"],
        ),
        (
            json!({"downwash": true, "forces": true, "pressures": true, "trimCl": 0.5}),
            &["trim", "--cl=0.5", "--elements=force,normalwash,pressure"],
        ),
        (
            json!({"downwash": true, "trimCl": 0.5}),
            &["trim", "--cl=0.5", "--elements=normalwash"],
        ),
        (
            json!({"downwash": true}),
            &["solve", "--elements=normalwash"],
        ),
    ] {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 1, "elements": true});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        let method = volar_lsp::run::METHOD.to_string();
        let got = s
            .handle_request(Request::new(RequestId::from(7), method, p))
            .response_result
            .unwrap();
        assert_eq!(got["error"], Value::Null, "{more}");
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(&dir)
            .arg(args[0])
            .arg(&file)
            .args(["--json", "--quiet"])
            .args(&args[1..])
            .output()
            .unwrap();
        let want: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(got["result"], want, "{more}");
        let strip = &want["cases"][0]["surfaces"][2]["strips"][0];
        let asked = more["downwash"] == json!(true);
        assert_eq!(strip.get("normalwash").is_some(), asked, "{more}");
        let asked = more["pressures"] == json!(true);
        assert_eq!(strip["pressure"]["upper"].is_array(), asked, "{more}");
        fixture_now = want;
    }
    std::fs::remove_dir_all(&dir).unwrap();
    // What the table reads.
    let surfaces: Vec<Value> = fixture_now["cases"][0]["surfaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let strips: Vec<Value> = f["strips"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| {
                    json!({"Xle": t["Xle"], "Yle": t["Yle"], "Zle": t["Zle"],
                           "area": t["area"], "chord": t["chord"],
                           "normalwash": t["normalwash"]})
                })
                .collect();
            json!({"chordwise": f["chordwise"], "image_of": f["image_of"],
                   "name": f["name"], "strips": strips})
        })
        .collect();
    let downwash = &fixture_now["cases"][0]["downwash"];
    let bref = &fixture_now["cases"][0]["reference"]["Bref"];
    let fixture_now = json!({"cases": [
        {"downwash": downwash, "reference": {"Bref": bref}, "surfaces": surfaces}
    ]});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/b737-downwash.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string(&fixture_now).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(fixture_now, fixture),
        Some(rel) => assert_close(
            &fixture_now,
            &fixture,
            rel * peak(&fixture),
            "b737 downwash",
        ),
    }
}

/// T1691: `volar/run` with `"elements": true` adds `--elements` to the
/// solve (vanilla case 1) or the trim (bd case 2 to CL 0.5), so the result
/// is that command's JSON with each strip's `dcp`; without it no strip has
/// one. Vanilla's per-strip Delta Cp is the 3D panel's colour fixture
/// crates/volar-lsp/tests/run/vanilla-dcp.json (bit for bit with glibc's
/// math, 1e-12 of the peak off it; `VOLAR_UPDATE_SNAPSHOTS=1` rewrites it).
#[test]
fn elements_give_each_strip_its_delta_cp() {
    let ask = |s: &mut Server, p: Value| {
        s.handle_request(Request::new(
            RequestId::from(4),
            volar_lsp::run::METHOD.to_string(),
            p,
        ))
        .response_result
        .unwrap()
    };
    let cli = |name: &str, args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .arg(args[0])
            .arg(served_path(name))
            .args(&args[1..])
            .args(["--json", "--quiet"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let (mut s, uri) = server_with("vanilla");
    let got = ask(
        &mut s,
        json!({"textDocument": {"uri": uri}, "case": 1, "elements": true}),
    );
    assert_eq!(got["ok"], json!(true), "{got}");
    assert_eq!(
        got["result"],
        cli("vanilla", &["solve", "--case", "1", "--elements"])
    );
    let plain = run(&mut s, &uri, 1);
    assert!(
        plain["result"]["cases"][0]["surfaces"][0]["strips"][0]
            .get("dcp")
            .is_none()
    );
    // The fixture: each surface's name and per strip its dcp and (T1698)
    // x_c.
    let surfaces: Vec<Value> = got["result"]["cases"][0]["surfaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let strips: Vec<Value> = f["strips"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| json!({"dcp": t["dcp"], "x_c": t["x_c"]}))
                .collect();
            json!({"name": f["name"], "strips": strips})
        })
        .collect();
    let fixture_now = json!({"cases": [{"surfaces": surfaces}]});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/vanilla-dcp.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string(&fixture_now).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(fixture_now, fixture),
        Some(rel) => assert_close(&fixture_now, &fixture, rel * peak(&fixture), "vanilla dcp"),
    }
    // T3648: the pressures on both sides, the 3D panel's other fixture.
    let p = json!({"textDocument": {"uri": uri}, "case": 1, "elements": true, "pressures": true});
    let got = ask(&mut s, p);
    let args = ["solve", "--case", "1", "--elements=pressure"];
    assert_eq!(got["result"], cli("vanilla", &args));
    let surfaces = got["result"]["cases"][0]["surfaces"].as_array().unwrap();
    let of = |f: &Value| {
        let strips = f["strips"].as_array().unwrap().iter();
        let strips: Vec<Value> = strips.map(|t| json!({"pressure": t["pressure"]})).collect();
        json!({"name": f["name"], "strips": strips})
    };
    let surfaces: Vec<Value> = surfaces.iter().map(of).collect();
    let fixture_now = json!({"cases": [{"surfaces": surfaces}]});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/vanilla-pressures.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string(&fixture_now).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(fixture_now, fixture),
        Some(rel) => assert_close(
            &fixture_now,
            &fixture,
            rel * peak(&fixture),
            "vanilla pressures",
        ),
    }
    // A trim takes --elements too.
    let (mut s, uri) = server_with("bd");
    let got = ask(
        &mut s,
        json!({"textDocument": {"uri": uri}, "case": 2, "trimCl": 0.5, "elements": true}),
    );
    assert_eq!(got["ok"], json!(true), "{got}");
    assert_eq!(
        got["result"],
        cli("bd", &["trim", "--case", "2", "--cl", "0.5", "--elements"])
    );
    assert!(got["result"]["cases"][0]["surfaces"][0]["strips"][0]["dcp"].is_array());
    // T2694: with `forces`, each vortex's force too, of the solve and the trim.
    for (name, asked, args) in [
        (
            "vanilla",
            json!({"case": 1}),
            &["solve", "--case", "1", "--elements=force"][..],
        ),
        (
            "bd",
            json!({"case": 2, "trimCl": 0.5}),
            &["trim", "--case", "2", "--cl", "0.5", "--elements=force"],
        ),
    ] {
        let (mut s, uri) = server_with(name);
        let mut params = asked;
        params["textDocument"] = json!({"uri": uri});
        params["elements"] = json!(true);
        params["forces"] = json!(true);
        let got = ask(&mut s, params.clone());
        assert_eq!(got["ok"], json!(true), "{got}");
        assert_eq!(got["result"], cli(name, args));
        let strips = got["result"]["cases"][0]["surfaces"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|f| f["strips"].as_array().unwrap());
        let mut vortices = 0;
        for t in strips {
            let (dcp, force) = (t["dcp"].as_array().unwrap(), t["force"].as_array().unwrap());
            assert_eq!(dcp.len(), force.len());
            assert!(force.iter().all(|f| f.as_array().unwrap().len() == 3));
            vortices += force.len();
        }
        assert!(vortices > 100, "{name}: {vortices}");
        // Not asked for, no strip has them.
        params["forces"] = json!(false);
        let plain = ask(&mut s, params);
        let first = &plain["result"]["cases"][0]["surfaces"][0]["strips"][0];
        assert!(first["dcp"].is_array() && first.get("force").is_none());
    }
}

/// T2676: `volar/run` with `"criticalMach": true` adds `--critical-mach` to
/// the solve (b737 case 1, Mach 0.7) or the trim (to CL 0.9), so the result
/// is that command's JSON with each strip's `mcr`; without it no strip has
/// one. The solve's strip numbers are the results panel's fixture
/// crates/volar-lsp/tests/run/b737-critical.json (bit for bit with glibc's
/// math, 1e-12 of the peak off it; `VOLAR_UPDATE_SNAPSHOTS=1` rewrites it).
#[test]
fn critical_mach_gives_each_strip_its_critical_mach_number() {
    let (mut s, uri) = server_with("b737");
    let mut ask = |p: Value| {
        let got = s
            .handle_request(Request::new(
                RequestId::from(4),
                volar_lsp::run::METHOD.to_string(),
                p,
            ))
            .response_result
            .unwrap();
        assert_eq!(got["ok"], json!(true), "{got}");
        got["result"].clone()
    };
    let cli = |args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .arg(args[0])
            .arg(served_path("b737"))
            .args(&args[1..])
            .args(["--case", "1", "--json", "--quiet"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let doc = json!({"uri": uri});
    let got = ask(json!({"textDocument": doc, "case": 1, "criticalMach": true}));
    assert_eq!(got, cli(&["solve", "--critical-mach"]));
    assert_eq!(
        ask(json!({"textDocument": doc, "case": 1, "criticalMach": true, "trimCl": 0.9})),
        cli(&["trim", "--cl", "0.9", "--critical-mach"])
    );
    // T2944: `technologyFactor` is its `--kappa`, which raises every strip's
    // critical Mach number by the factor's change over cos(sweep).
    let supercritical = ask(
        json!({"textDocument": doc, "case": 1, "criticalMach": true, "technologyFactor": 0.95}),
    );
    assert_eq!(
        supercritical,
        cli(&["solve", "--critical-mach", "--kappa", "0.95"])
    );
    assert_eq!(supercritical["kappa"], json!(0.95));
    let numbers = |v: &Value| -> Vec<(f64, f64)> {
        v["cases"][0]["surfaces"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|f| f["strips"].as_array().unwrap())
            .map(|t| (t["mcr"].as_f64().unwrap(), t["sweep"].as_f64().unwrap()))
            .collect()
    };
    let (usual, raised) = (numbers(&got), numbers(&supercritical));
    assert_eq!(usual.len(), raised.len());
    for (i, ((m, sweep), (k, _))) in usual.iter().zip(&raised).enumerate() {
        let up = (0.95 - 0.87) / sweep.to_radians().cos();
        assert!(
            (k - m - up).abs() < 1e-12,
            "strip {i}: {m} to {k}, not + {up}"
        );
    }
    assert_eq!(
        ask(
            json!({"textDocument": doc, "case": 1, "criticalMach": true, "technologyFactor": 0.95, "trimCl": 0.9})
        ),
        cli(&["trim", "--cl", "0.9", "--critical-mach", "--kappa", "0.95"])
    );
    for p in [
        json!({"textDocument": doc, "case": 1}),
        json!({"textDocument": doc, "case": 1, "criticalMach": false}),
    ] {
        let plain = ask(p);
        assert_eq!(plain, cli(&["solve"]));
        let c = &plain["cases"][0];
        assert!(c.get("critical_mach_strips").is_none());
        assert!(c["surfaces"][0]["strips"][0].get("mcr").is_none());
    }
    // The fixture: the case's Mach number and lists, and per strip what the
    // panel's critical columns read (not `sweep`, which they don't: its last
    // bit is glibc's own on each processor).
    let c = &got["cases"][0];
    let surfaces: Vec<Value> = c["surfaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let strips: Vec<Value> = f["strips"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| json!({"number": t["number"], "cl": t["cl"], "t_c": t["t_c"], "mcr": t["mcr"]}))
                .collect();
            json!({"name": f["name"], "strips": strips})
        })
        .collect();
    let now = json!({"schema": 1, "ok": true, "error": null, "stale": false, "result": {"kappa": got["kappa"], "cases": [{
        "case": c["case"], "name": c["name"], "converged": c["converged"],
        "state": {"Mach": c["state"]["Mach"], "alpha": c["state"]["alpha"]},
        "critical_mach_strips": c["critical_mach_strips"],
        "near_critical_strips": c["near_critical_strips"],
        "surfaces": surfaces}]}});
    let snap = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../volar-lsp/tests/run/b737-critical.json");
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(&snap, serde_json::to_string(&now).unwrap() + "\n").unwrap();
    }
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
    match volar_testdata::exact_match_tol() {
        None => assert_eq!(now, fixture),
        Some(rel) => assert_close(&now, &fixture, rel * peak(&fixture), "b737 critical"),
    }
}

/// T3298: a run case that can't be trimmed leaves a state from which the
/// session does not trim the cases after it; with `"fresh": true` the modes of
/// `volar/run` and `volar/roots` are `volar modes --fresh`'s, each case by
/// itself. With section polars, whose modes are always found so, it changes
/// nothing.
#[test]
fn fresh_takes_each_case_by_itself() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-fresh-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.avl", "bd.mass", "bd.run", "fuseBD.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for k in 35..39 {
        let f = format!("ag{k}.dat");
        std::fs::copy(runs_dir().join(&f), dir.join(&f)).unwrap();
    }
    // Case 1 at a lift that the airplane has at no angle.
    let run = std::fs::read_to_string(dir.join("bd.run")).unwrap();
    let edited = run.replacen("CL          =  0.700000", "CL          =   5.00000", 1);
    assert_ne!(edited, run);
    std::fs::write(dir.join("bd.run"), edited).unwrap();
    let text = std::fs::read_to_string(dir.join("bd.avl")).unwrap();
    let uri = path_to_uri(&dir.join("bd.avl")).unwrap();
    let mut s = Server::default();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_string(),
        json!({"textDocument": {"uri": uri, "languageId": "avl", "version": 1, "text": text}}),
    ));
    let mut ask = |method: &str, more: Value| -> Value {
        let mut p = json!({"textDocument": {"uri": uri}});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        let r = Request::new(RequestId::from(8), method.to_string(), p);
        s.handle_request(r).response_result.unwrap()
    };
    // The words that the extension looks for (src/commands/report.ts).
    const HINT: &str = "volar modes --fresh takes every case by itself";
    let numbers = |cases: &Value| -> Vec<u64> {
        let cases = cases.as_array().unwrap().iter();
        cases.map(|c| c["case"].as_u64().unwrap()).collect()
    };

    let spoiled = ask(volar_lsp::run::ROOTS_METHOD, json!({}));
    assert_eq!(spoiled["ok"], json!(false), "{spoiled}");
    assert_eq!(spoiled["error"].as_str().unwrap().matches(HINT).count(), 6);
    let alone = ask(volar_lsp::run::ROOTS_METHOD, json!({"fresh": true}));
    assert_eq!(alone["ok"], json!(true), "{alone}");
    assert_eq!(numbers(&alone["result"]["cases"]), [2, 3, 4, 5, 6, 7]);
    assert_eq!(numbers(&alone["result"]["skipped"]), [1]);
    assert!(!alone["error"].as_str().unwrap().contains(HINT), "{alone}");

    // One case: the solve is right either way.
    let case = json!({"case": 3, "modes": true});
    let spoiled = ask("volar/run", case);
    assert_eq!(spoiled["ok"], json!(true), "{spoiled}");
    assert_eq!(spoiled["modes"], Value::Null);
    assert_eq!(spoiled["error"].as_str().unwrap().matches(HINT).count(), 1);
    let one = ask(
        "volar/run",
        json!({"case": 3, "modes": true, "fresh": true}),
    );
    assert_eq!(one["error"], Value::Null);
    assert_eq!(one["result"], spoiled["result"]);
    let of = &one["modes"]["cases"][0];
    assert_eq!(of["case"], json!(3));
    assert_eq!(
        of["eigenvalues"],
        alone["result"]["cases"][1]["eigenvalues"]
    );
    let eig = json!({"case": 3, "modes": true, "fresh": true, "eig": "x.eig"});
    assert_eq!(ask("volar/run", eig)["error"], Value::Null);
    assert!(dir.join("x.eig").exists());

    for bad in [json!(1), json!(null), json!("true")] {
        let p = json!({"textDocument": {"uri": uri}, "fresh": bad});
        let method = volar_lsp::run::ROOTS_METHOD.to_string();
        let r = s.handle_request(Request::new(RequestId::from(9), method, p));
        let said = r.response_result.unwrap_err().message;
        assert_eq!(said, "bad volar/roots parameters");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4043: the programs run with `--quiet`, which leaves out what they say about
/// the side file: each answer that takes it has those lines, in the program's
/// words and before its others, once; none without the polars, and none with
/// polars in order.
#[test]
fn every_answer_with_the_polars_says_what_they_cant_be() {
    use volar_lsp::run::{BODE_METHOD, LOCUS_METHOD, METHOD, RESPONSE_METHOD, ROOTS_METHOD};
    let dir = std::env::temp_dir().join(format!("volar-lsp-doubts-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/polars");
    for f in ["test.polars", "test.run", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    // A cambered section on the fin, its drag in counts.
    let rows = [(-10.0, -1.0), (0.0, 0.0), (10.0, 1.0)];
    let rows = rows.map(|(a, cl)| format!("1e6,0,{a},{cl},80,-0.05\n"));
    let fin = format!("re,mach,alpha,cl,cd,cm\n{}", rows.concat());
    std::fs::write(dir.join("fin.csv"), fin).unwrap();
    let side = std::fs::read_to_string(dir.join("test.polars")).unwrap();
    let lines = "V-stab, 1, fin.csv\nV-stab, 2, fin.csv\n";
    std::fs::write(dir.join("test.polars"), format!("{side}{lines}")).unwrap();

    let (mut s, uri) = server_at(&dir.join("test.avl"));
    let mut ask = |method: &str, more: Value| -> Vec<String> {
        let mut p = json!({"textDocument": {"uri": uri}, "sectionPolars": true});
        if method != ROOTS_METHOD {
            p["case"] = json!(1);
        }
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        let got = s.handle_request(Request::new(RequestId::from(9), method.to_string(), p));
        let got = got.response_result.unwrap();
        assert!(got["result"].is_object(), "{method}: {got}");
        let said = got["error"].as_str().unwrap_or_default();
        said.lines().map(String::from).collect()
    };
    let doubts = |lines: &[String]| -> Vec<String> {
        let ours = lines
            .iter()
            .filter(|l| l.contains(": warning: test.polars:"));
        ours.cloned().collect()
    };
    let program = |args: &[&str]| -> Vec<String> {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(&dir)
            .args([&args[..1], &["test.avl"], &args[1..]].concat())
            .args(["--case=1", "--json", "--polars=test.polars"])
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        doubts(&err.lines().map(String::from).collect::<Vec<_>>())
    };
    let speeds = json!({"parameter": "speed", "range": "20:40:2"});
    let moved = json!({"control": "elevator"});
    let mut step = moved.clone();
    step["step"] = json!("1");
    let asked = [
        (METHOD, json!({}), &["solve"][..]),
        (
            METHOD,
            json!({"trimCl": 0.3, "derivatives": true, "modes": true}),
            &["trim", "--cl=0.3"],
        ),
        (ROOTS_METHOD, json!({}), &["modes"]),
        (
            LOCUS_METHOD,
            json!({"sweep": speeds}),
            &["locus", "--speed=20:40:2"],
        ),
        (
            RESPONSE_METHOD,
            json!({"input": step}),
            &["response", "--control=elevator", "--step=1"],
        ),
        (
            BODE_METHOD,
            json!({"input": moved}),
            &["bode", "--control=elevator"],
        ),
    ];
    for (method, more, args) in &asked {
        let want = program(args);
        assert_eq!(want.len(), 2, "{args:?}: {want:?}");
        let got = ask(method, more.clone());
        assert_eq!(got[..2], want, "{args:?}");
        assert_eq!(doubts(&got), want, "{args:?}");
        let mut without = more.clone();
        without["sectionPolars"] = json!(false);
        assert_eq!(doubts(&ask(method, without)), [""; 0], "{args:?}");
    }
    std::fs::write(dir.join("test.polars"), side).unwrap();
    for (method, more, args) in &asked {
        assert_eq!(doubts(&ask(method, more.clone())), [""; 0], "{args:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3002: `volar/run` with `"sectionPolars": true` gives every command the
/// NAME.polars beside the file: the result, the derivatives (at a trim's
/// state too), the modes and the shear are those commands' JSON with
/// `--polars`, and the polars' profile drag is in CD; the mesh error, which
/// `volar solve --polars` refuses, stays the lattice's. Without the option,
/// or without the side file, every answer is the run's without polars. And
/// `volar/roots` with it is `volar modes --polars` of every case (T3005).
#[test]
fn section_polars_go_to_every_command() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-polars-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/polars");
    for f in ["test.polars", "test.run", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let text = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let uri = path_to_uri(&dir.join("test.avl")).unwrap();
    // The path the server gives the commands.
    let avl = volar_lsp::diagnostics::uri_to_path(&uri).unwrap();
    let mut s = Server::default();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_string(),
        json!({"textDocument": {"uri": uri, "languageId": "avl", "version": 1, "text": text}}),
    ));
    // T3005: the root locus plot's numbers.
    let mut roots = |more: Value| -> Result<Value, String> {
        let mut p = json!({"textDocument": {"uri": uri}});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        let id = RequestId::from(8);
        s.handle_request(Request::new(
            id,
            volar_lsp::run::ROOTS_METHOD.to_string(),
            p,
        ))
        .response_result
        .map_err(|e| e.message)
    };
    let all_cases = |extra: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(&dir)
            .arg("modes")
            .arg(&avl)
            .args(["--json", "--quiet"])
            .args(extra)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let with = roots(json!({"sectionPolars": true})).unwrap();
    assert_eq!(with["ok"], json!(true), "{with}");
    assert_eq!(with["result"], all_cases(&["--polars", "test.polars"]));
    assert_eq!(with["result"]["polars"], json!("test.polars"));
    // T3298: `volar modes` refuses `--fresh` beside `--polars`, which does the same.
    let fresh = roots(json!({"sectionPolars": true, "fresh": true})).unwrap();
    assert_eq!(fresh, with);
    for off in [json!({}), json!({"sectionPolars": false})] {
        let without = roots(off).unwrap();
        assert_eq!(without["result"], all_cases(&[]));
        assert_ne!(
            without["result"]["cases"][0]["eigenvalues"],
            with["result"]["cases"][0]["eigenvalues"]
        );
    }
    for bad in [json!(null), json!(1), json!("test.polars")] {
        assert_eq!(
            roots(json!({ "sectionPolars": bad })).unwrap_err(),
            "bad volar/roots parameters"
        );
    }
    let mut ask = |more: Value| -> Value {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 1});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        let got = s
            .handle_request(Request::new(
                RequestId::from(9),
                volar_lsp::run::METHOD.to_string(),
                p,
            ))
            .response_result
            .unwrap();
        assert_eq!(got["ok"], json!(true), "{more}: {got}");
        got
    };
    let cli = |args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(&dir)
            .arg(args[0])
            .arg(&avl)
            .args(&args[1..])
            .args(["--case", "1", "--json", "--quiet"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let side = "--polars=test.polars";
    let all = json!({"derivatives": true, "modes": true, "shear": true, "convergence": true});
    let mut with = all.clone();
    with["sectionPolars"] = json!(true);
    let (got, plain) = (ask(with.clone()), ask(all.clone()));
    assert_eq!(got["result"], cli(&["solve", side]));
    assert_eq!(got["result"]["polars"], json!("test.polars"));
    assert_eq!(
        got["derivatives"],
        cli(&["derivs", "--by-surface", "--per-g", side])
    );
    assert_eq!(
        got["modes"],
        cli(&["modes", side, "--cg-margin", "--closed-forms"])
    );
    assert_eq!(got["shear"], cli(&["shear", side, "--torsion"]));
    assert!(!plain["convergence"].is_null(), "{plain}");
    // T3617: the mesh check with them too, beside the panel's own totals.
    let mesh = cli(&["solve", "--convergence", side]);
    assert_eq!(got["convergence"], mesh["cases"][0]["convergence"]);
    assert_eq!(
        got["convergence"]["CL"]["mesh"],
        got["result"]["cases"][0]["totals"]["CL"]
    );
    // The clamped strips' warning, once, is the only message.
    let error = got["error"].as_str().unwrap();
    assert!(error.contains("read past their tables' edges"), "{error}");
    assert_eq!(error.lines().count(), 1, "{error}");
    assert_eq!(plain["result"], cli(&["solve"]));
    assert_eq!(plain["result"].get("polars"), None);
    let cd = |v: &Value| v["result"]["cases"][0]["totals"]["CDvis"].as_f64().unwrap();
    assert!(cd(&got) > cd(&plain) + 0.005, "{} {}", cd(&got), cd(&plain));
    // A trim, with its derivatives at the trimmed state.
    let trim = [
        "trim",
        "--cl",
        "0.3",
        side,
        "--critical-mach",
        "--kappa",
        "0.95",
    ];
    let got = ask(
        json!({"trimCl": 0.3, "sectionPolars": true, "derivatives": true,
                         "criticalMach": true, "technologyFactor": 0.95}),
    );
    let want = cli(&trim);
    assert_eq!(got["result"], want);
    let state = dir.join("state.json");
    std::fs::write(&state, want.to_string()).unwrap();
    assert_eq!(
        got["derivatives"],
        cli(&[
            "derivs",
            "--by-surface",
            "--per-g",
            side,
            "--state-from",
            state.to_str().unwrap()
        ])
    );
    // T3201: the shear and bending curves of a trim, with each kind of target.
    for (more, targets) in [
        (json!({"trimCl": 0.3}), &["--cl=0.3"][..]),
        (json!({"trimVelocity": 20}), &["--velocity=20"]),
        (
            json!({"trimLoadFactor": 2, "trimVelocity": 20}),
            &["--load-factor=2", "--velocity=20"],
        ),
        (
            json!({"trimCl": 0.3, "zeroMoments": {"cm": ["elevator"], "roll": [], "yaw": []}}),
            &["--cl=0.3", "--cm-zero=elevator"],
        ),
    ] {
        let mut p = more.clone();
        p["shear"] = json!(true);
        p["sectionPolars"] = json!(true);
        let got = ask(p);
        let all = [&["shear", side, "--torsion"], targets].concat();
        assert_eq!(got["shear"], cli(&all), "{more}");
        assert_ne!(got["shear"], plain["shear"]);
        // T3205, T3617: and the mesh error of that same trimmed state.
        let mut p = more.clone();
        p["convergence"] = json!(true);
        p["sectionPolars"] = json!(true);
        let got_mesh = ask(p);
        let want = cli(&[&["trim", "--convergence", side], targets].concat());
        assert_eq!(got_mesh["error"], got["error"], "{more}");
        let mesh = &got_mesh["convergence"];
        assert_eq!(*mesh, want["cases"][0]["convergence"], "{more}");
        assert_eq!(
            mesh["CL"]["mesh"],
            got_mesh["result"]["cases"][0]["totals"]["CL"]
        );
        assert_ne!(*mesh, plain["convergence"]);
        // The state the panel's other tables show.
        let (c, t) = (&got["shear"]["cases"][0], &got["result"]["cases"][0]);
        assert_eq!(c["CL"], t["totals"]["CL"], "{more}");
    }
    // T3245, T3618: the whole angles take them too.
    let mut p = with.clone();
    p["wholeAngles"] = json!(true);
    let whole = ask(p.clone());
    let want = cli(&["trim", "--whole-angles", side]);
    let want = &want["cases"][0]["whole_angle_trim"];
    assert!(want["state"]["alpha"].is_number());
    assert_eq!(whole["wholeAngles"], *want);
    assert_eq!(whole["error"], json!(error));
    p["sectionPolars"] = json!(false);
    assert_ne!(ask(p)["wholeAngles"], *want);
    // Off, and on without the side file: today's runs.
    let mut off = all.clone();
    off["sectionPolars"] = json!(false);
    assert_eq!(ask(off), plain);
    // T3625: the strips that leave their tables only when turned.
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let mut flap_down = run.clone();
    for (from, to) in [
        ("alpha       =   4.00000", "alpha       =  -2.00000"),
        ("flap        =   0.00000", "flap        =   12.0000"),
        ("Cm pitchmom =   0.00000", "elevator    =   0.00000"),
    ] {
        assert_eq!(flap_down.matches(from).count(), 1, "{from}");
        flap_down = flap_down.replace(from, to);
    }
    std::fs::write(dir.join("test.run"), flap_down).unwrap();
    let got = ask(json!({"wholeAngles": true, "sectionPolars": true}));
    let error: Vec<&str> = got["error"].as_str().unwrap().lines().collect();
    assert_eq!(error.len(), 2, "{error:?}");
    assert!(error[0].ends_with("Reynolds number on strips 1-2, 13-14)"));
    let own =
        "(lift coefficient on strips 11, 23) only with the controls turned by their whole angles";
    assert!(error[1].starts_with("volar trim: warning: ") && error[1].ends_with(own));
    std::fs::write(dir.join("test.run"), run).unwrap();
    std::fs::remove_file(dir.join("test.polars")).unwrap();
    assert_eq!(ask(with), plain);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3179: `volar/run` with `"forceOptions"` gives the solve, the derivatives
/// (at a trim's state too) and the modes those options, so that they are the
/// commands' JSON with them, on bd with a `CDCL` line at each section, and
/// so is the shear (T3189); the mesh error, whose command has none, stays
/// the run's without. `volar/roots` is `volar modes` with them. Each option changes the
/// solve, and none is sent by default.
#[test]
fn force_options_go_to_the_commands_that_take_them() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-forces-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().into_string().unwrap();
        if name.starts_with("bd.") || name.ends_with(".dat") {
            std::fs::copy(e.path(), dir.join(name)).unwrap();
        }
    }
    let text = std::fs::read_to_string(dir.join("bd.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let drag = text.replace("AFIL\n", "CDCL\n-0.8 0.02 0.3 0.008 1.4 0.03\nAFIL\n");
    assert_ne!(text, drag);
    std::fs::write(dir.join("bd.avl"), &drag).unwrap();
    let uri = path_to_uri(&dir.join("bd.avl")).unwrap();
    let avl = volar_lsp::diagnostics::uri_to_path(&uri).unwrap();
    let mut s = Server::default();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_string(),
        json!({"textDocument": {"uri": uri, "languageId": "avl", "version": 1, "text": drag}}),
    ));
    let mut ask = |method: &str, more: Value| -> Value {
        let mut p = json!({"textDocument": {"uri": uri}});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        let request = Request::new(RequestId::from(9), method.to_string(), p);
        let got = s.handle_request(request).response_result.unwrap();
        assert_eq!(got["ok"], json!(true), "{more}: {got}");
        got
    };
    let cli = |args: &[&str], options: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(&dir)
            .arg(args[0])
            .arg(&avl)
            .args(&args[1..])
            .args(options.iter().map(|o| format!("--{o}")))
            .args(["--json", "--quiet"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let (run, roots) = (volar_lsp::run::METHOD, volar_lsp::run::ROOTS_METHOD);
    let plain = ask(run, json!({"case": 1}));
    assert_eq!(plain, ask(run, json!({"case": 1, "forceOptions": []})));
    assert_eq!(plain["result"], cli(&["solve", "--case=1"], &[]));
    assert!(plain["result"].get("force_options").is_none());
    let every = ["body-velocity", "no-profile-drag", "trailing-legs"];
    for name in every {
        let got = ask(run, json!({"case": 1, "forceOptions": [name]}));
        assert_eq!(got["result"], cli(&["solve", "--case=1"], &[name]));
        assert_ne!(
            got["result"]["cases"][0]["totals"],
            plain["result"]["cases"][0]["totals"]
        );
    }
    let all = json!({"case": 1, "derivatives": true, "modes": true, "shear": true,
                     "convergence": true});
    let mut with = all.clone();
    with["forceOptions"] = json!(every);
    let (got, without) = (ask(run, with), ask(run, all));
    assert_eq!(got["result"], cli(&["solve", "--case=1"], &every));
    assert_eq!(
        got["result"]["force_options"],
        json!({"trailing_legs": true, "profile_drag": false, "body_velocity": true})
    );
    assert_eq!(
        got["derivatives"],
        cli(&["derivs", "--by-surface", "--per-g", "--case=1"], &every)
    );
    assert_ne!(got["derivatives"], without["derivatives"]);
    assert_eq!(
        got["modes"],
        cli(
            &["modes", "--cg-margin", "--closed-forms", "--case=1"],
            &every
        )
    );
    assert_ne!(got["modes"], without["modes"]);
    assert_eq!(
        got["shear"],
        cli(&["shear", "--torsion", "--case=1"], &every)
    );
    assert_ne!(got["shear"], without["shear"]);
    for same in ["convergence", "trimConvergence", "error", "stale"] {
        assert_eq!(got[same], without[same], "{same}");
    }
    assert!(got["convergence"].is_object());
    // A trim, and the derivatives at its state.
    let got = ask(
        run,
        json!({"case": 1, "trimCl": 0.5, "derivatives": true, "forceOptions": every}),
    );
    let want = cli(&["trim", "--case=1", "--cl=0.5"], &every);
    assert_eq!(got["result"], want);
    let state = dir.join("state.json");
    std::fs::write(&state, want.to_string()).unwrap();
    let from = format!("--state-from={}", state.display());
    assert_eq!(
        got["derivatives"],
        cli(
            &["derivs", "--by-surface", "--per-g", "--case=1", &from],
            &every
        )
    );
    let got = ask(roots, json!({ "forceOptions": every }));
    assert_eq!(got["result"], cli(&["modes"], &every));
    assert_ne!(got["result"], ask(roots, json!({}))["result"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3202: what the 3D view and the results panel draw of a run with
/// `"forceOptions": ["body-velocity"]` holds the bodies' velocity, on bd's
/// first case (trimmed, so its state moves too): each strip's `dcp` is `volar
/// pressures --body-velocity`'s lower less upper `cp`, each vortex force
/// (T2694) is `volar loads --body-velocity`'s, both different from the run's
/// without, and the flow around it (T2855, `volar/survey`, which has no such
/// option) at the run's state is `volar survey --body-velocity`'s.
#[test]
fn what_is_drawn_has_the_bodies_velocity() {
    let (mut s, uri) = server_with("bd");
    let mut ask = |method: &str, more: Value| -> Value {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 1});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        let request = Request::new(RequestId::from(9), method.to_string(), p);
        let got = s.handle_request(request).response_result.unwrap();
        assert_eq!((&got["ok"], &got["error"]), (&json!(true), &Value::Null));
        got["result"].clone()
    };
    let cli = |args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .arg(args[0])
            .arg(served_path("bd"))
            .args(["--case=1", "--json", "--quiet"])
            .args(&args[1..])
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let strips = |run: &Value| -> Vec<Value> {
        let surfaces = run["cases"][0]["surfaces"].as_array().unwrap();
        let of = |s: &Value| s["strips"].as_array().unwrap().clone();
        surfaces.iter().flat_map(of).collect()
    };
    let list = |v: &Value| v.as_array().unwrap().clone();
    let numbers = |v: &[Value]| -> Vec<f64> { v.iter().map(|x| x.as_f64().unwrap()).collect() };
    let run = volar_lsp::run::METHOD;
    let mut seen = Vec::new();
    for option in [&[][..], &["body-velocity"]] {
        let flags: Vec<String> = option.iter().map(|o| format!("--{o}")).collect();
        let with = |more: &[&str]| -> Value {
            cli(&[more, &flags.iter().map(String::as_str).collect::<Vec<_>>()].concat())
        };
        // Delta Cp, of the 3D view's colours and loading and the panel's tables.
        let got = ask(run, json!({"elements": true, "forceOptions": option}));
        let dcp: Vec<Value> = strips(&got).iter().flat_map(|t| list(&t["dcp"])).collect();
        let dcp = numbers(&dcp);
        let cp = |e: &Value, side: &str| e[side]["cp"].as_f64().unwrap();
        let pressures = list(&with(&["pressures"])["elements"]);
        assert_eq!((dcp.len(), pressures.len()), (484, 484));
        for (k, (d, e)) in dcp.iter().zip(&pressures).enumerate() {
            let want = cp(e, "lower") - cp(e, "upper");
            assert!((d - want).abs() < 1e-14, "{option:?} {k}: {d} {want}");
        }
        // The vortex forces, asked for as the 3D view does.
        let got_forces = ask(
            run,
            json!({"forces": true, "elements": true, "forceOptions": option}),
        );
        let forces: Vec<Value> = strips(&got_forces)
            .iter()
            .flat_map(|t| list(&t["force"]))
            .collect();
        let loads = list(&with(&["loads"])["loads"]);
        let want: Vec<Value> = loads
            .iter()
            .filter(|l| l["kind"] == "surface")
            .map(|l| l["force"].clone())
            .collect();
        assert_eq!((forces.len(), &forces), (484, &want), "{option:?}");
        // The flow, at the run's state as the 3D view sends it.
        let line = "10,2,3:60,2,3:6";
        let c = &got["cases"][0];
        let state = json!({"cases": [{"case": 1, "state": c["state"], "controls": c["controls"]}]});
        let flow = ask(
            volar_lsp::run::SURVEY_METHOD,
            json!({"points": line, "state": state}),
        );
        let want = with(&["survey", &format!("--line={line}")]);
        let speeds = |v: &Value| -> Vec<f64> {
            let points = list(&v["points"]);
            points
                .iter()
                .flat_map(|p| numbers(&list(&p["velocity"])))
                .collect()
        };
        let (flow, want) = (speeds(&flow), speeds(&want));
        assert_eq!(flow.len(), 18);
        for (a, b) in flow.iter().zip(&want) {
            assert!((a - b).abs() < 1e-12, "{option:?}: {a} {b}");
        }
        seen.push((dcp, forces, flow));
    }
    let far = |a: &[f64], b: &[f64]| {
        a.iter()
            .zip(b)
            .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()))
    };
    assert!(far(&seen[0].0, &seen[1].0) > 1e-3, "Delta Cp");
    assert!(far(&seen[0].2, &seen[1].2) > 1e-7, "the flow");
    assert!(seen[0].1.iter().zip(&seen[1].1).all(|(a, b)| a != b));
}

/// T2845: `volar/roots` is `volar modes FILE --json`, every case; an unsaved
/// `.run` editor's cases take the file's place; a case without a mass is
/// named in `error` beside the others' eigenvalues; and what is refused.
#[test]
fn roots_are_volar_modes_json() {
    use volar_lsp::RUN_LANGUAGE;
    let ask = |s: &mut Server, uri: &str| -> Value {
        s.handle_request(Request::new(
            RequestId::from(1),
            volar_lsp::run::ROOTS_METHOD.to_string(),
            json!({"textDocument": {"uri": uri}}),
        ))
        .response_result
        .unwrap()
    };
    let modes = |avl: &std::path::Path, extra: &[&std::path::Path]| -> Value {
        let mut c = Command::new(env!("CARGO_BIN_EXE_volar"));
        c.arg("modes").arg(avl).args(["--json", "--quiet"]);
        for run in extra {
            c.arg("--run").arg(run);
        }
        serde_json::from_slice(&c.output().unwrap().stdout).unwrap()
    };
    let (mut s, uri) = server_with("bd");
    let got = ask(&mut s, &uri);
    assert_eq!(
        (&got["ok"], &got["stale"], &got["error"]),
        (&json!(true), &json!(false), &Value::Null)
    );
    assert_eq!(got["schema"], 1);
    assert_eq!(got["result"], modes(&served_path("bd"), &[]));
    assert_eq!(got["result"]["cases"].as_array().unwrap().len(), 7);

    // An unsaved editor in which case 2 has no mass.
    let d = std::env::temp_dir().join(format!("volar-lsp-roots-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
    }
    let run = std::fs::read_to_string(d.join("bd.run"))
        .unwrap()
        .replace("\r\n", "\n");
    let at = run.find("Run case  2").unwrap();
    let line = at + run[at..].find("\n mass ").unwrap() + 1;
    let end = line + run[line..].find('\n').unwrap();
    let edited = format!("{} mass      =   0.0{}", &run[..line], &run[end..]);
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    let open = |s: &mut Server, file: &str, language: &str, text: &str| -> String {
        let uri = path_to_uri(&d.join(file)).unwrap().as_str().to_string();
        s.handle_notification(Notification::new(
            DidOpenTextDocument::METHOD.to_string(),
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri.parse().unwrap(),
                    language_id: language.into(),
                    version: 1,
                    text: text.to_string(),
                },
            },
        ));
        s.take_outbox();
        uri
    };
    let avl = std::fs::read_to_string(d.join("bd.avl")).unwrap();
    let uri = open(&mut s, "bd.avl", AVL_LANGUAGE, &avl);
    let run_uri = open(&mut s, "bd.run", RUN_LANGUAGE, &edited);
    let got = ask(&mut s, &uri);
    assert_eq!(
        (&got["ok"], &got["stale"]),
        (&json!(true), &json!(true)),
        "{got}"
    );
    let numbers: Vec<i64> = got["result"]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["case"].as_i64().unwrap())
        .collect();
    assert_eq!(numbers, [1, 3, 4, 5, 6, 7]);
    let skipped = &got["result"]["skipped"];
    assert_eq!(skipped.as_array().unwrap().len(), 1);
    assert_eq!(skipped[0]["case"], 2);
    assert_eq!(got["error"], skipped[0]["message"]);
    let copy = d.join("copy.run");
    std::fs::write(&copy, &edited).unwrap();
    let path = volar_lsp::diagnostics::uri_to_path(&uri.parse().unwrap()).unwrap();
    assert_eq!(got["result"]["cases"], modes(&path, &[&copy])["cases"]);
    assert!(!std::fs::read_dir(&d).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".volar-unsaved-")
    }));

    // A .run document, and a request without a document.
    assert_eq!(ask(&mut s, &run_uri), Value::Null);
    let err = s
        .handle_request(Request::new(
            RequestId::from(2),
            volar_lsp::run::ROOTS_METHOD.to_string(),
            json!({}),
        ))
        .response_result
        .unwrap_err();
    assert_eq!(err.message, "bad volar/roots parameters");
    // Without the volar program, and with a file that has no run cases.
    let gone = volar_lsp::run::roots(None, &path, &avl, None, None, (false, &[], false), None);
    assert_eq!(
        (&gone["ok"], &gone["result"]),
        (&json!(false), &Value::Null)
    );
    std::fs::remove_file(d.join("bd.run")).unwrap();
    let none = volar_lsp::run::roots(
        Some(std::path::Path::new(env!("CARGO_BIN_EXE_volar"))),
        &path,
        &avl,
        None,
        None,
        (false, &[], false),
        None,
    );
    assert_eq!(none["ok"], json!(false));
    assert!(none["error"].as_str().unwrap().contains("bd.run"), "{none}");
    let _ = std::fs::remove_dir_all(&d);
}

/// T2855: `volar/survey` is `volar survey --json` at the points its text
/// names, at the state of the run it is given (a trimmed one's too), with an
/// unsaved `.run` editor in the file's place; what is wrong with the points
/// is the answer's error, and nothing it writes is left behind.
#[test]
fn a_survey_is_volar_survey_json_at_the_runs_state() {
    let cli = |args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .arg(args[0])
            .arg(served_path("bd"))
            .args(["--json", "--quiet"])
            .args(&args[1..])
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let ask = |s: &mut Server, params: Value| {
        s.handle_request(Request::new(
            RequestId::from(1),
            volar_lsp::run::SURVEY_METHOD.to_string(),
            params,
        ))
        .response_result
    };
    let (mut s, uri) = server_with("bd");
    let id = json!({"uri": uri});
    let with = |case: u64, points: &str, state: Value| json!({"textDocument": id, "case": case, "points": points, "state": state});
    let grid = "60,-20,-5:60,20,-5:60,20,10:60,-20,10:5:4";
    let line = "-10,0,0:-10,0,3:3";

    let got = ask(&mut s, with(1, &format!("{grid}; {line}"), Value::Null)).unwrap();
    assert_eq!(
        (&got["ok"], &got["stale"], &got["error"]),
        (&json!(true), &json!(false), &Value::Null)
    );
    let (g, l) = (format!("--grid={grid}"), format!("--line={line}"));
    assert_eq!(got["result"], cli(&["survey", "--case", "1", &g, &l]));
    assert_eq!(got["result"]["points"].as_array().unwrap().len(), 23);

    // A turning trim's state, at points given one by one.
    let trim = cli(&["trim", "--case", "2", "--velocity", "7"]);
    let d = std::env::temp_dir().join(format!("volar-lsp-survey-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let (state, points) = (d.join("trim.json"), d.join("points.txt"));
    std::fs::write(&state, trim.to_string()).unwrap();
    std::fs::write(&points, "60 0.1 0\n0 60 1e-3\n").unwrap();
    let (state, points) = (state.to_str().unwrap(), points.to_str().unwrap());
    let args = ["survey", "--case", "2", "--points", points];
    let got = ask(&mut s, with(2, "60,0.1,0;0,60,1e-3", trim)).unwrap();
    let want = cli(&[&args[..], &["--state-from", state]].concat());
    assert_eq!((&got["ok"], &got["result"]), (&json!(true), &want));
    assert_ne!(want, cli(&args));
    let _ = std::fs::remove_dir_all(&d);

    // Refused points, each with its own message only.
    for (points, why) in [
        ("", "give the points: X,Y,Z, a line, a grid or a file"),
        ("0,0,0:1,0,0:1", "'1' is not a whole number from 2 up"),
        ("0,0,0:1,x,0:4", "'x' is not a number"),
    ] {
        let got = ask(&mut s, with(1, points, Value::Null)).unwrap();
        assert_eq!(
            (&got["ok"], &got["result"], &got["error"]),
            (&json!(false), &Value::Null, &json!(why)),
            "{points:?}"
        );
    }
    let got = ask(&mut s, with(1, "no such file.txt", Value::Null)).unwrap();
    assert_eq!(got["ok"], json!(false));
    let error = got["error"].as_str().unwrap();
    assert!(
        error.starts_with("volar survey: ") && error.contains("no such file.txt"),
        "{error}"
    );
    let got = ask(&mut s, with(99, "0,0,0", Value::Null)).unwrap();
    assert_eq!(got["ok"], json!(false));
    assert!(got["error"].is_string());

    for bad in [
        json!({"textDocument": id, "case": 0, "points": "0,0,0"}),
        json!({"textDocument": id, "points": "0,0,0"}),
        json!({"textDocument": id, "case": 1}),
        json!({"case": 1, "points": "0,0,0"}),
        json!({"textDocument": id, "case": 1, "points": "0,0,0", "state": 3}),
    ] {
        let e = ask(&mut s, bad).unwrap_err();
        assert_eq!(e.message, "bad volar/survey parameters");
    }
    let other =
        json!({"textDocument": {"uri": "file:///nowhere.avl"}, "case": 1, "points": "0,0,0"});
    assert_eq!(ask(&mut s, other).unwrap(), Value::Null);
}

/// T2961: a second version of an airplane without a `.run` file flies the
/// other's run cases when the request names it as `casesOf`: a copy of bd.avl
/// under another name answers exactly as bd.avl does, with its `.run` and
/// `.mass` files or, unsaved, their editors; its own `.run` file goes first,
/// its own `.mass` file replaces only that one, and without a `.run` file
/// there either nothing changes.
#[test]
fn cases_of_another_file() {
    use volar_lsp::{MASS_LANGUAGE, RUN_LANGUAGE};
    let d = std::env::temp_dir().join(format!("volar-lsp-cases-of-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("next one")).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
            std::fs::copy(e.path(), d.join("next one").join(e.file_name())).unwrap();
        }
    }
    // The second version stands in another folder, where there is no bd.run.
    let v2 = d.join("next one").join("v2.avl");
    std::fs::rename(d.join("next one").join("bd.avl"), &v2).unwrap();
    std::fs::copy(&v2, d.join("bare.avl")).unwrap();
    let mut s = Server::new();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    let uri = |p: &std::path::Path| path_to_uri(p).unwrap().as_str().to_string();
    let read = |p: &std::path::Path| {
        volar_io::text::decode(&std::fs::read(p).unwrap())
            .text
            .into_owned()
    };
    let open = |s: &mut Server, p: &std::path::Path, language: &str, text: String| {
        s.handle_notification(Notification::new(
            DidOpenTextDocument::METHOD.to_string(),
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri(p).parse().unwrap(),
                    language_id: language.into(),
                    version: 1,
                    text,
                },
            },
        ));
        s.take_outbox();
    };
    let ask = |s: &mut Server, file: &std::path::Path, case: usize, of: Option<&str>| -> Value {
        let mut p = json!({"textDocument": {"uri": uri(file)}, "case": case, "derivatives": true, "modes": true});
        if let Some(name) = of {
            p["casesOf"] = json!(uri(&d.join(name)));
        }
        let mut a = s
            .handle_request(Request::new(
                RequestId::from(9),
                volar_lsp::run::METHOD.to_string(),
                p,
            ))
            .response_result
            .unwrap();
        // The paths name the files read: blank them.
        for part in ["result", "derivatives", "modes"] {
            for key in ["file", "run", "mass"] {
                if a[part].get(key).is_some() {
                    a[part][key] = Value::Null;
                }
            }
        }
        a
    };
    let bd = d.join("bd.avl");
    open(&mut s, &v2, AVL_LANGUAGE, read(&v2));
    // Before the other file is open: its cases all the same.
    for case in [1, 3] {
        let got = ask(&mut s, &v2, case, Some("bd.avl"));
        assert_eq!(got["ok"], json!(true), "{got}");
        assert_eq!(got["error"], Value::Null, "{got}");
        assert_eq!(got["stale"], json!(false));
        assert_eq!(got["casesFrom"], json!("bd.run and bd.mass"));
        if case == 1 {
            open(&mut s, &bd, AVL_LANGUAGE, read(&bd));
        }
        let mut want = ask(&mut s, &bd, case, None);
        assert_eq!(want.get("casesFrom"), None);
        want["casesFrom"] = json!("bd.run and bd.mass");
        assert!(want["modes"]["cases"][0]["modes"].is_array(), "{want}");
        assert_eq!(got, want, "case {case}");
    }
    // Without the key, or with a file that has no .run file: AVL's default case.
    let plain = ask(&mut s, &v2, 1, None);
    assert_eq!(plain["ok"], json!(true), "{plain}");
    assert_eq!(plain["result"]["cases"][0]["state"]["alpha"], json!(0.0));
    assert_eq!(plain.get("casesFrom"), None);
    assert_eq!(ask(&mut s, &v2, 1, Some("bare.avl")), plain);
    // bd.run open with an unsaved change: that text, and the answer is stale.
    let text = read(&d.join("bd.run"));
    let (head, rest) = text.split_at(text.find("Run case  1:").unwrap());
    let edited = format!(
        "{head}Run case  1:  Edited{}",
        &rest[rest.find('\n').unwrap()..]
    );
    open(&mut s, &d.join("bd.run"), RUN_LANGUAGE, edited);
    let got = ask(&mut s, &v2, 1, Some("bd.avl"));
    assert_eq!(got["stale"], json!(true));
    assert_eq!(got["casesFrom"], json!("bd.run and bd.mass"));
    assert_eq!(got["result"]["cases"][0]["title"], json!("Edited"));
    open(&mut s, &d.join("bd.run"), RUN_LANGUAGE, text);
    // The same for bd.mass, whose length unit scales the masses' answer.
    let mass = read(&d.join("bd.mass"));
    open(
        &mut s,
        &d.join("bd.mass"),
        MASS_LANGUAGE,
        format!("{mass}\n# edited\n"),
    );
    assert_eq!(ask(&mut s, &v2, 1, Some("bd.avl"))["stale"], json!(true));
    open(&mut s, &d.join("bd.mass"), MASS_LANGUAGE, mass);
    assert_eq!(ask(&mut s, &v2, 1, Some("bd.avl"))["stale"], json!(false));
    // Its own .mass file stands in for the other's, its own .run file for both.
    std::fs::copy(d.join("bd.mass"), v2.with_extension("mass")).unwrap();
    assert_eq!(
        ask(&mut s, &v2, 1, Some("bd.avl"))["casesFrom"],
        json!("bd.run")
    );
    std::fs::copy(d.join("bd.run"), v2.with_extension("run")).unwrap();
    assert_eq!(ask(&mut s, &v2, 1, Some("bd.avl")).get("casesFrom"), None);
    for folder in [&d, &d.join("next one")] {
        let left = std::fs::read_dir(folder).unwrap().any(|e| {
            let name = e.unwrap().file_name();
            name.to_string_lossy().starts_with(".volar-unsaved-")
        });
        assert!(!left);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T3271: `eig` writes AVL's eigenvalue file of the modes, over one that is
/// there, as `volar modes --eig` does: `volar/run`'s of its case, trimmed or
/// not, and `volar/roots`' of every case; the answer is the same as without.
#[test]
fn the_modes_eigenvalue_file_is_volar_modes_eig() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-eig-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (mut s, uri) = server_with("bd");
    let mut ask = |method: &str, mut params: Value| -> Result<Value, String> {
        params["textDocument"] = json!({"uri": uri});
        s.handle_request(Request::new(RequestId::from(1), method.to_string(), params))
            .response_result
            .map_err(|e| e.message)
    };
    let own = |args: &[&str]| -> Vec<u8> {
        let file = dir.join("own.eig");
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .args(["modes", "bd.avl", "--quiet", "--force", "--eig"])
            .arg(&file)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        std::fs::read(file).unwrap()
    };
    let file = dir.join("the panel's.eig");
    std::fs::write(&file, "old").unwrap();
    let eig = file.to_str().unwrap();
    let (run, roots) = (volar_lsp::run::METHOD, volar_lsp::run::ROOTS_METHOD);
    let mut files: Vec<Vec<u8>> = Vec::new();
    for (method, params, args) in [
        (run, json!({"case": 1, "modes": true}), vec!["--case=1"]),
        (run, json!({"case": 3, "modes": true}), vec!["--case=3"]),
        (
            run,
            json!({"case": 3, "modes": true, "trimCl": 0.5, "conditions": true, "levels": "A,I"}),
            vec!["--case=3", "--cl=0.5"],
        ),
        (roots, json!({}), vec!["--case=all"]),
        (
            roots,
            json!({"forceOptions": ["trailing-legs"]}),
            vec!["--case=all", "--trailing-legs"],
        ),
    ] {
        let plain = ask(method, params.clone()).unwrap();
        let mut with = params.clone();
        with["eig"] = json!(eig);
        assert_eq!(ask(method, with).unwrap(), plain, "{params}");
        assert_eq!(plain["ok"], true);
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!(bytes, own(&args), "{args:?}");
        assert!(!files.contains(&bytes), "{args:?}");
        files.push(bytes);
    }
    // A folder that isn't there: the command's message.
    let nowhere = dir.join("none").join("a.eig");
    let params = json!({"case": 1, "modes": true, "eig": nowhere.to_str().unwrap()});
    let got = ask(run, params).unwrap();
    let error = got["error"].as_str().unwrap();
    assert!(
        error.starts_with("volar modes: volar modes: can't write "),
        "{error}"
    );
    // Without modes there is nothing to write; and a name is a text.
    let _ = std::fs::remove_file(&file);
    for (method, params) in [
        (run, json!({"case": 1, "eig": eig})),
        (run, json!({"case": 1, "modes": true, "eig": 1})),
        (roots, json!({"eig": null})),
    ] {
        assert!(
            ask(method, params)
                .unwrap_err()
                .starts_with(&format!("bad {method} parameters"))
        );
    }
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3648: the program's warnings on strips without a pressure stay out of the
/// editor's answer, whose numbers say so; every other warning stays in it.
#[test]
fn strips_without_a_pressure_are_no_error() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-cp-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let part = volar_testdata::workspace_root().join("tests/data/cpoml/files/part-range.avl");
    std::fs::copy(part, dir.join("part.avl")).unwrap();
    for (path, why) in [
        (runs_dir().join("d81.avl"), ": no pressures (NaN, "),
        (dir.join("part.avl"), " has no surface pressures: "),
    ] {
        let (mut s, uri) = server_at(&path);
        let mut ask = |elements: bool| {
            let p = json!({"textDocument": {"uri": uri}, "case": 1,
                           "elements": elements, "pressures": elements});
            let method = volar_lsp::run::METHOD.to_string();
            s.handle_request(Request::new(RequestId::from(4), method, p))
                .response_result
                .unwrap()
        };
        let (with, without) = (ask(true), ask(false));
        assert_eq!(with["ok"], json!(true));
        assert_eq!(with["error"], without["error"], "{uri}");
        let strips = with["result"]["cases"][0]["surfaces"].as_array().unwrap();
        let text = json!(strips).to_string();
        assert!(text.contains("\"NaN\"") || text.contains("\"pressure\":null"));
        // The program does warn.
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .args(["solve", "--json", "-q", "--elements=pressure"])
            .arg(&path)
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            err.contains(": warning: run case ") && err.contains(why),
            "{err}"
        );
        assert_eq!(err.lines().count(), 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3643: `volar/run` with `"decamber": true` gives the `decambered` object of
/// `volar solve --decamber`, or of `volar trim --decamber` with a trim's
/// targets, before stall and past it (with the command's own warning, once),
/// of an unsaved `.run` editor's state too; `null` without the side file or
/// where the program refuses, with its message; and nothing else changes.
#[test]
fn decamber_gives_the_strips_that_stall() {
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-decamber-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("test.run", "test.run"),
        ("stall.polars", "test.polars"),
        ("stall.csv", "stall.csv"),
    ] {
        std::fs::copy(data.join(from), dir.join(to)).unwrap();
    }
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let text = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let uri = path_to_uri(&dir.join("test.avl")).unwrap();
    let avl = volar_lsp::diagnostics::uri_to_path(&uri).unwrap();
    let mut s = Server::default();
    s.set_cli(Some(env!("CARGO_BIN_EXE_volar").into()));
    let open = |s: &mut Server, uri: &lsp_types::Uri, language: &str, text: &str| {
        s.handle_notification(Notification::new(
            "textDocument/didOpen".to_string(),
            json!({"textDocument":
                {"uri": uri, "languageId": language, "version": 1, "text": text}}),
        ));
    };
    open(&mut s, &uri, "avl", &text);
    let ask = |s: &mut Server, more: Value| -> Value {
        let mut p = json!({"textDocument": {"uri": uri}, "case": 1, "sectionPolars": true});
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        s.handle_request(Request::new(
            RequestId::from(9),
            volar_lsp::run::METHOD.to_string(),
            p,
        ))
        .response_result
        .unwrap()
    };
    let cli = |args: &[&str]| -> (Value, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(&dir)
            .args([args[0], avl.to_str().unwrap()])
            .args(&args[1..])
            .args(["--polars=test.polars", "--decamber", "--json", "--quiet"])
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
        (v["cases"][0]["decambered"].clone(), err)
    };
    let stalled = |v: &Value| v["stalled"].as_array().unwrap().len();
    for (more, args, stalls) in [
        (json!({}), &["solve"][..], false),
        (json!({"trimCl": 0.5}), &["trim", "--cl=0.5"], false),
        (json!({"trimCl": 2.1}), &["trim", "--cl=2.1"], true),
    ] {
        let plain = ask(&mut s, more.clone());
        assert_eq!(plain.get("decambered"), None);
        let mut with = more.clone();
        with["decamber"] = json!(true);
        let mut got = ask(&mut s, with);
        let (want, err) = cli(args);
        assert_eq!(got["decambered"], want, "{more}");
        assert_eq!(stalled(&want) > 0, stalls, "{more}");
        // Every line of the command, once; the solve's first.
        let error = got["error"].as_str().unwrap_or("");
        assert_eq!(error, err.trim_end(), "{more}");
        assert_eq!(error.contains("--decamber"), stalls, "{error}");
        got.as_object_mut().unwrap().remove("decambered");
        got["error"] = plain["error"].clone();
        assert_eq!(got, plain, "{more}");
    }
    // An open `.run` editor's state, not the saved one's.
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let alpha = "alpha       =   4.00000";
    assert_eq!(run.matches(alpha).count(), 1);
    let steep = run.replace(alpha, "alpha       =   20.0000");
    std::fs::write(dir.join("steep.txt"), &steep).unwrap();
    let run_uri = path_to_uri(&dir.join("test.run")).unwrap();
    open(&mut s, &run_uri, "avl-run", &steep);
    let got = ask(&mut s, json!({"decamber": true}));
    let (want, _) = cli(&["solve", "--run=steep.txt"]);
    assert_eq!(got["decambered"], want);
    assert_eq!(got["stale"], json!(true));
    assert!(stalled(&want) > 0);
    assert_ne!(want, cli(&["solve"]).0);
    // A polar that ends too early for a strip's angle: why, once, and the run as without.
    let table = std::fs::read_to_string(dir.join("stall.csv")).unwrap();
    let (short, _) = table.split_once("1e6,0,9,").unwrap();
    std::fs::write(dir.join("stall.csv"), short).unwrap();
    let got = ask(&mut s, json!({"decamber": true}));
    let (none, err) = cli(&["solve", "--run=steep.txt"]);
    assert_eq!((&none, &got["decambered"]), (&Value::Null, &Value::Null));
    let why = got["notDecambered"].as_str().unwrap();
    let start = "no solution at alpha 20.000 deg, nor at 0.000 deg on the way from 0: strip ";
    assert!(why.starts_with(start), "{why}");
    assert!(
        why.ends_with(" deg is outside its polar's range -20 to 8 deg"),
        "{why}"
    );
    assert!(err.contains(&format!("--decamber: {why}\n")), "{err}");
    assert_eq!(got["error"], ask(&mut s, json!({}))["error"]);
    std::fs::write(dir.join("stall.csv"), table).unwrap();
    // T3658: one that ends past stall, but before a strip's angle, is carried
    // on, which the answer says; and as it is where no strip needs more.
    let plain = std::fs::read_to_string(dir.join("test.polars")).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("deep.csv"), dir.join("deep.csv")).unwrap();
    std::fs::copy(data.join("deep.polars"), dir.join("test.polars")).unwrap();
    let got = ask(&mut s, json!({"decamber": true}));
    let (none, _) = cli(&["solve", "--run=steep.txt"]);
    let (want, err) = cli(&["solve", "--run=steep.txt", "--extend-polars"]);
    assert_eq!((&none, &got["decambered"]), (&Value::Null, &want));
    assert!(!want["made_up"].as_array().unwrap().is_empty());
    let (note, rest) = err.trim_end().split_once('\n').unwrap();
    let up = got["madeUpPolars"].as_str().unwrap();
    assert_eq!(note, format!("volar solve: {up}"));
    assert!(up.starts_with("above 20 deg and below -20 deg the polars are made up"));
    assert_eq!(got["error"], json!(rest));
    assert_eq!(got.get("notDecambered"), None);
    let got = ask(&mut s, json!({"decamber": true, "trimCl": 0.5}));
    let (want, _) = cli(&["trim", "--run=steep.txt", "--cl=0.5"]);
    assert_eq!(got["decambered"], want);
    assert_eq!((want.get("made_up"), got.get("madeUpPolars")), (None, None));
    std::fs::write(dir.join("test.polars"), plain).unwrap();
    // The force options that the program refuses beside it.
    for option in ["trailing-legs", "body-velocity"] {
        let got = ask(&mut s, json!({"decamber": true, "forceOptions": [option]}));
        assert_eq!(got["ok"], json!(true));
        assert_eq!(got["decambered"], Value::Null);
        let flag = format!("--{option}");
        let (none, err) = cli(&["solve", "--run=steep.txt", &flag]);
        assert_eq!(none, Value::Null);
        assert!(err.contains("--decamber") && err.contains(&flag), "{err}");
        // The usage lines below it name each run's own files.
        assert_eq!(got["notDecambered"], json!(err.lines().next().unwrap()));
        let plain = ask(&mut s, json!({ "forceOptions": [option] }));
        assert_eq!(got["error"], plain["error"]);
    }
    std::fs::remove_file(dir.join("test.polars")).unwrap();
    let got = ask(&mut s, json!({"decamber": true}));
    assert_eq!(
        (&got["ok"], &got["decambered"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(got["error"], Value::Null);
    std::fs::remove_dir_all(dir).unwrap();
}
