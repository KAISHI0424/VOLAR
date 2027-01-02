//! T1614: sweep files (`volar-sweep`) in the language server: the
//! parser's error as one diagnostic over its line (none when the file
//! parses, cleared on close), and `volar/sweep`'s form of the file, exact
//! for a file with every key and checked against the parser on every
//! edge-case file.

use lsp_server::{Notification, Request, RequestId};
use lsp_types::notification::{DidCloseTextDocument, DidOpenTextDocument, Notification as _};
use lsp_types::{
    DiagnosticSeverity, DidCloseTextDocumentParams, DidOpenTextDocumentParams, Position,
    PublishDiagnosticsParams, Range, TextDocumentIdentifier, TextDocumentItem,
};
use serde_json::{Value, json};
use volar_lsp::sweep::{
    METHOD, POINTS_METHOD, PREVIEW_POINTS, sweep_diagnostics, sweep_diagnostics_at, sweep_form,
    sweep_form_at, sweep_points,
};
use volar_lsp::{SWEEP_LANGUAGE, Server};

const URI: &str = "file:///tmp/s.sweep.toml";

fn open(s: &mut Server, language: &str, text: &str) -> Vec<Notification> {
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: URI.parse().unwrap(),
                language_id: language.into(),
                version: 1,
                text: text.into(),
            },
        },
    ));
    s.take_outbox()
}

fn published(n: &[Notification]) -> Vec<PublishDiagnosticsParams> {
    n.iter()
        .filter(|n| n.method == "textDocument/publishDiagnostics")
        .map(|n| serde_json::from_value(n.params.clone()).unwrap())
        .collect()
}

fn request(s: &mut Server) -> Value {
    let r = s.handle_request(Request::new(
        RequestId::from(7),
        METHOD.to_string(),
        json!({"textDocument": {"uri": URI}}),
    ));
    r.response_result.unwrap()
}

const FULL: &str = r#"# every key
[sweep]
model = "plane.avl"
mass = "plane.mass"
run = "plane.run"
case = 2
sampling = "lhs"
samples = 5
seed = 9007199254740993
max_points = 100
fast = true

[[parameter]]
path = "alpha"
start = -2
stop = 8

[[parameter]]
path = "WING.section2.chord"
start = 0.5
stop = 0.7

[[derived]]
path = "Sref"
expr = "2 * WING.section2.chord"

[output]
columns = ["CL", "Cm"]
sensitivities = ["Sref"]
hq_category = "A"
hq_class = "IIL"
approximate = false
rate_terms = true
lag = "along"
sensitivity_steps = [2.5e-7]
sensitivity_tol = 1e-5
csv = "out.csv"
kappa = 0.95
"#;

#[test]
fn the_form_of_a_file_with_every_key_is_exact() {
    let mut s = Server::new();
    let n = open(&mut s, SWEEP_LANGUAGE, FULL);
    let p = published(&n);
    assert_eq!(p.len(), 1);
    // T1739: the files it names don't exist beside it (the sweep file is
    // opened as /tmp/s.sweep.toml): an error on each key's line.
    let dir = volar_lsp::diagnostics::uri_to_path(&URI.parse().unwrap())
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let d = &p[0].diagnostics;
    assert_eq!(d.len(), 3, "{d:?}");
    for (k, (line, what, name)) in [
        (2, "model", "plane.avl"),
        (3, "mass", "plane.mass"),
        (4, "run", "plane.run"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(d[k].range.start.line, line);
        let head = format!("{what} file {}: ", dir.join(name).display());
        assert!(d[k].message.starts_with(&head), "{}", d[k].message);
    }
    let want = json!({
        "schema": 1,
        "error": null,
        "sweep": {
            "model": "plane.avl",
            "mass": "plane.mass",
            "run": "plane.run",
            "case": 2,
            "sampling": {"kind": "lhs", "samples": 5, "seed": "9007199254740993"},
            "parameters": [
                {"path": "alpha", "line": 13,
                 "values": {"kind": "bounds", "start": -2.0, "stop": 8.0}},
                {"path": "WING.section2.chord", "line": 18,
                 "values": {"kind": "bounds", "start": 0.5, "stop": 0.7}},
            ],
            "derived": [{"path": "Sref", "expr": "2 * WING.section2.chord", "line": 23}],
            "columns": [{"name": "CL", "line": 28}, {"name": "Cm", "line": 28}],
            "sensitivities": [{"name": "Sref", "line": 29}],
            "sensitivity_steps": [2.5e-7],
            "sensitivity_tol": 1e-5,
            "csv": "out.csv",
            "load_factor": null,
            "max_points": 100,
            "fast": true,
            "hq": {"category": "A", "class": "IIL"},
            "mode_system": {"approximate": false, "rate_terms": true, "lag": "along",
                            "lag_pairs": []},
            "kappa": 0.95,
            "polars": null,
        },
        // T1740: each named file's error, as the diagnostics give it.
        "files": {"model": d[0].message, "mass": d[1].message, "run": d[2].message,
                  "polars": null},
        // T1746: the lhs sample count.
        "points": 5,
        // T1751: the model does not read: the run-case names only.
        "paths": ["alpha", "beta", "pb2V", "qc2V", "rb2V", "Mach", "CDo", "X_cg", "Y_cg", "Z_cg"],
        // T1753: the column names volar sweep knows.
        "columns": volar_lsp::sweep::column_names(),
        // T1758: no mass or run file reads, so no run cases.
        "uses": {"mass": null, "run": null},
        // T3096: refused: its files do not read.
        "used_lines": null,
        "cases": [],
        // T1931: no derived expression divides by zero.
        "derived_error": null,
        // T2209: no Mach parameter.
        "mach_warnings": [],
        // T2363: always there.
        "dropped_trims": [],
        "load_factor_error": null,
        "exact_points": null,
            "held": [],
        "companion_notes": {"mass": null, "run": null},
        // T2771: the model does not read.
        "no_wake_lag": null,
        "left_out": null,
        "case_notes": [],
        "split_wings": [],
        "reference_doubts": [],
        // T3682: no section polars.
        "extended_polars": null,
        "no_flap_table": null,
        "polar_warnings": [],
    });
    assert_eq!(request(&mut s), want);
}

#[test]
fn value_kinds_and_defaults() {
    let text = "[sweep]\nmodel = \"m.avl\"\nsampling = \"zip\"\n\
                [[parameter]]\npath = \"alpha\"\nvalues = [0, 2.5]\n\
                [[parameter]]\npath = \"beta\"\nstart = 0\nstop = 1\nstep = 1\n\
                [[parameter]]\npath = \"Mach\"\nstart = 0.1\nstop = 0.3\ncount = 2\n";
    let f = sweep_form(text);
    assert_eq!(f["error"], Value::Null);
    let w = &f["sweep"];
    assert_eq!(w["sampling"], json!({"kind": "zip"}));
    assert_eq!(
        w["parameters"][0]["values"],
        json!({"kind": "list", "values": [0.0, 2.5]})
    );
    assert_eq!(
        w["parameters"][1]["values"],
        json!({"kind": "step", "start": 0.0, "stop": 1.0, "step": 1.0})
    );
    assert_eq!(
        w["parameters"][2]["values"],
        json!({"kind": "count", "start": 0.1, "stop": 0.3, "count": 2})
    );
    for k in ["mass", "run", "case", "csv", "max_points", "fast"] {
        assert_eq!(w[k], Value::Null, "{k}");
    }
    assert_eq!(w["columns"], json!([]));
    assert_eq!(w["derived"], json!([]));
    let f = sweep_form("[sweep]\nmodel = \"m.avl\"\n[[parameter]]\npath = \"a\"\nvalues = [1]\n");
    assert_eq!(f["sweep"]["sampling"], json!({"kind": "factorial"}));
}

#[test]
fn an_error_is_one_diagnostic_over_its_line_and_the_form_names_it() {
    let text = "[sweep]\nmodel = \"m.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = []\n";
    let err = volar_io::sweep::parse_sweep(text).unwrap_err();
    let mut s = Server::new();
    let p = published(&open(&mut s, SWEEP_LANGUAGE, text));
    assert_eq!(p.len(), 1);
    let d = &p[0].diagnostics;
    assert_eq!(d.len(), 1);
    let row = (err.line - 1) as u32;
    let len = text.lines().nth(err.line - 1).unwrap().len() as u32;
    assert_eq!(
        d[0].range,
        Range::new(Position::new(row, 0), Position::new(row, len))
    );
    assert_eq!(d[0].severity, Some(DiagnosticSeverity::ERROR));
    assert_eq!(d[0].message, err.message);
    assert_eq!(d[0].source.as_deref(), Some("volar"));
    assert_eq!(
        request(&mut s),
        json!({"schema": 1, "error": {"line": err.line, "message": err.message}, "sweep": null})
    );
    // Closing clears it.
    s.handle_notification(Notification::new(
        DidCloseTextDocument::METHOD.to_string(),
        DidCloseTextDocumentParams {
            text_document: TextDocumentIdentifier {
                uri: URI.parse().unwrap(),
            },
        },
    ));
    let p = published(&s.take_outbox());
    assert_eq!(p.len(), 1);
    assert!(p[0].diagnostics.is_empty());
}

/// Edge cases: every one gives the parser's own result, as a diagnostic
/// and in the form.
#[test]
fn every_edge_case_follows_the_parser() {
    let cases = [
        "",
        "[sweep]\n",
        "[sweep]\nmodel = 3\n",
        "[sweep]\nmodel = \"m.avl\"\n",
        "[sweep]\nmodel = \"m.avl\"\n[[parameter]]\npath = \"a\"\nvalues = [1]\nstart = 0\n",
        "[sweep]\nmodel = \"m.avl\"\nsampling = \"lhs\"\n[[parameter]]\npath = \"a\"\nvalues = [1]\n",
        "[sweep]\nmodel = \"m.avl\"\n[[parameter]]\npath = \"a\"\nvalues = [1]\n[output]\ncolumns = [\"CL\"]\nbogus = 1\n",
        "[sweep]\nmodel = \"m.avl\"\n[[parameter]]\npath = \"a\"\nvalues = [1]\n[[derived]]\npath = \"Sref\"\nexpr = \"a /\"\n",
        "not toml = = 1\n",
        "[sweep]\r\nmodel = \"m.avl\"\r\n[[parameter]]\r\npath = \"a\"\r\nvalues = [1, 2]\r\n",
        "[sweep]\nmodel = \"m\u{e9}.avl\"\n[[parameter]]\npath = \"\u{3b1}\"\nvalues = [1]\n",
        &std::fs::read_to_string(
            volar_testdata::workspace_root().join("tests/data/sweepfile/sweep.toml"),
        )
        .unwrap(),
    ];
    let (mut ok, mut bad) = (0, 0);
    for text in cases {
        let d = sweep_diagnostics(text);
        let f = sweep_form(text);
        match volar_io::sweep::parse_sweep(text) {
            Ok(p) => {
                ok += 1;
                assert!(d.is_empty(), "{text:?}");
                assert_eq!(f["error"], Value::Null);
                let w = &f["sweep"];
                assert_eq!(w["model"], json!(p.model));
                assert_eq!(
                    w["parameters"].as_array().unwrap().len(),
                    p.parameters.len()
                );
                for (j, q) in p.parameters.iter().enumerate() {
                    assert_eq!(w["parameters"][j]["path"], json!(q.path));
                    assert_eq!(w["parameters"][j]["line"], json!(q.line));
                }
                assert_eq!(w["columns"].as_array().unwrap().len(), p.columns.len());
            }
            Err(e) => {
                bad += 1;
                assert_eq!(d.len(), 1, "{text:?}");
                assert_eq!(d[0].message, e.message);
                assert_eq!(d[0].range.start.line, e.line.saturating_sub(1) as u32);
                assert_eq!(f["error"]["line"], json!(e.line));
                assert_eq!(f["sweep"], Value::Null);
            }
        }
    }
    assert!(ok >= 3 && bad >= 6, "{ok} {bad}");
}

#[test]
fn other_languages_get_no_form_and_no_sweep_checks() {
    let mut s = Server::new();
    let p = published(&open(&mut s, "plaintext", "[sweep]\n"));
    assert!(p.is_empty());
    assert_eq!(request(&mut s), Value::Null);
    let r = s.handle_request(Request::new(
        RequestId::from(8),
        METHOD.to_string(),
        json!({"textDocument": 3}),
    ));
    assert_eq!(
        r.response_result.unwrap_err().message,
        "bad volar/sweep parameters"
    );
}

/// The forms the extension's unit tests read (T1616):
/// `tests/sweep/{full,kinds,error}.json`, rewritten with
/// `VOLAR_UPDATE_SNAPSHOTS=1`; exact text (no floating-point arithmetic).
#[test]
fn form_snapshots_for_the_extension() {
    let kinds = "[sweep]\nmodel = \"m.avl\"\nsampling = \"zip\"\n\
                 [[parameter]]\npath = \"alpha\"\nvalues = [0, 2.5]\n\
                 [[parameter]]\npath = \"beta\"\nstart = 0\nstop = 1\nstep = 1\n\
                 [[parameter]]\npath = \"Mach\"\nstart = 0.1\nstop = 0.3\ncount = 2\n";
    let error = "[sweep]\nmodel = \"m.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = []\n";
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sweep");
    for (name, text) in [("full", FULL), ("kinds", kinds), ("error", error)] {
        let got = serde_json::to_string_pretty(&sweep_form(text)).unwrap() + "\n";
        let path = dir.join(format!("{name}.json"));
        if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &got).unwrap();
        }
        let want = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(
            got, want,
            "{name}; rerun with VOLAR_UPDATE_SNAPSHOTS=1 and review"
        );
    }
}

/// T2992: the form of a sweep with section polars, and the diagnostic of an
/// option without them.
#[test]
fn the_polars_keys() {
    let text = |keys: &str| {
        format!(
            "[sweep]\nmodel = \"a.avl\"\n{keys}\n[[parameter]]\npath = \"Mach\"\nvalues = [0.7]\n"
        )
    };
    for (keys, want) in [
        ("", Value::Null),
        (
            "polars = \"w.polars\"",
            json!({"file": "w.polars", "karman_tsien": false, "wave_drag": null, "extend_polars": false}),
        ),
        (
            "wave_drag = 0.95\nkarman_tsien = true\npolars = \"p/w.polars\"",
            json!({"file": "p/w.polars", "karman_tsien": true, "wave_drag": 0.95, "extend_polars": false}),
        ),
        (
            "polars = \"w.polars\"\nextend_polars = true",
            json!({"file": "w.polars", "karman_tsien": false, "wave_drag": null, "extend_polars": true}),
        ),
    ] {
        assert_eq!(sweep_form(&text(keys))["sweep"]["polars"], want, "{keys}");
    }
    let of = |text: &str| -> Vec<(u32, String)> {
        let d = volar_lsp::sweep::sweep_diagnostics(text);
        (d.into_iter().map(|d| (d.range.start.line, d.message))).collect()
    };
    let needs = |line, key: &str| [(line, format!("`{key}` needs `polars`"))];
    assert_eq!(of(&text("wave_drag = 0.87")), needs(2, "wave_drag"));
    assert_eq!(
        of(&text("extend_polars = false")),
        needs(2, "extend_polars")
    );
    // T3674: and carried on for no column that reads them.
    let on = text("polars = \"w.polars\"\nextend_polars = true") + "\n[output]\ncolumns = ";
    for columns in ["[\"CL\"]", "[\"CL\", \"past_mcr\"]"] {
        let want = volar_io::sweep::EXTEND_NEEDS_STALL.to_string();
        assert_eq!(of(&format!("{on}{columns}\n")), [(3, want)], "{columns}");
    }
    for columns in [
        "[\"stall_margin\"]",
        "[\"CL\", \"stalled_strips\"]",
        "[\"made_up_strips\"]",
    ] {
        assert_eq!(of(&format!("{on}{columns}\n")), [], "{columns}");
    }
    let off = on.replace("true", "false") + "[\"CL\"]\n";
    assert_eq!(of(&off), []);
}

/// The rows of `text` (the sweep file `path`) that offer the fix which takes
/// `extend_polars = true` out, each with the text after it. It answers every
/// mark there, and leaves none.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn extend_fixes(text: &str, path: &std::path::Path) -> Vec<(u32, String)> {
    let uri: lsp_types::Uri = "file:///s.toml".parse().unwrap();
    let marks = |text: &str| -> Vec<lsp_types::Diagnostic> {
        let all = volar_lsp::sweep::sweep_diagnostics_at(text, Some(path));
        let its = |d: &lsp_types::Diagnostic| d.message.starts_with("`extend_polars`");
        all.into_iter().filter(its).collect()
    };
    let mut out = Vec::new();
    for row in 0..u32::try_from(text.lines().count()).unwrap() {
        let fixes = volar_lsp::sweep::sweep_fixes(text, &uri, Some(path), row, row);
        for fix in fixes
            .iter()
            .filter(|f| f.title == "Remove `extend_polars = true`")
        {
            assert_eq!(fix.diagnostics, Some(marks(text)));
            let changes = fix.edit.as_ref().unwrap().changes.as_ref().unwrap();
            let after = apply_edit(text, &changes[&uri][0]);
            assert_eq!(marks(&after), []);
            volar_io::sweep::parse_sweep(&after).unwrap();
            out.push((row, after));
        }
    }
    out
}

/// T3934: `polar_warnings` of the form's answer are what `volar sweep` warns of,
/// with the side file as the sweep names it, by the text on the screen.
#[test]
fn the_form_tells_which_polar_cant_be() {
    let data = volar_testdata::workspace_root().join("tests/data/flap-tables");
    let dir = std::env::temp_dir().join(format!("volar-lsp-doubt-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for f in ["wing.avl", "wing.polars", "up.csv", "ten.csv", "twenty.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let row = |alpha: f64| format!("1e6,0,{alpha},{},80,0\n", 0.1 * alpha);
    let counts = ["re,mach,alpha,cl,cd,cm\n".to_string(), row(-2.0), row(2.0)].concat();
    std::fs::write(dir.join("counts.csv"), counts).unwrap();
    let side = std::fs::read_to_string(dir.join("wing.polars")).unwrap();
    std::fs::write(
        dir.join("counts.polars"),
        side.replacen("up.csv", "counts.csv", 1),
    )
    .unwrap();
    let text = |up: &str, polars: &str| {
        format!(
            "[sweep]\nmodel = \"{up}wing.avl\"\npolars = \"{up}{polars}.polars\"\n\
             [[parameter]]\npath = \"alpha\"\nvalues = [1, 2]\n"
        )
    };
    for (up, path) in [
        ("", dir.join("new.toml")),
        ("../", dir.join("sub/new.toml")),
    ] {
        let form = volar_lsp::sweep::sweep_form_at(&text(up, "counts"), Some(&path));
        let want = format!(
            "{up}counts.polars:1: counts.csv: cd is 80 at its least at Re 1000000, Mach 0, a \
             laminar flat plate's 0.00266: is cd in drag counts? It has to be a coefficient, \
             0.0001 per count"
        );
        assert_eq!(form["polar_warnings"], json!([want]));
        for polars in ["wing", "missing"] {
            let form = volar_lsp::sweep::sweep_form_at(&text(up, polars), Some(&path));
            assert_eq!(form["polar_warnings"], json!([]), "{polars}");
        }
    }
    let form = volar_lsp::sweep::sweep_form_at(&text("", "counts"), None);
    assert_eq!(form["polar_warnings"], json!([]));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3795: `no_flap_table` of the form's answer is what `volar sweep` finds in
/// the same files (T3770), by the text on the screen and not the saved one.
#[test]
fn the_form_tells_which_flap_has_no_table() {
    let data = volar_testdata::workspace_root().join("tests/data/flap-tables");
    let dir = std::env::temp_dir().join(format!("volar-lsp-bare-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for e in std::fs::read_dir(data).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
    }
    let side = std::fs::read_to_string(dir.join("wing.polars")).unwrap();
    let (sections, _) = side.split_once("flap ").unwrap();
    std::fs::write(dir.join("bare.polars"), sections).unwrap();
    let run = std::fs::read_to_string(dir.join("wing.run")).unwrap();
    let own = "flap         ->  flap        =   0.00000";
    assert!(run.contains(own));
    let set = run.replace(own, "flap         ->  flap        =   -12.500");
    std::fs::write(dir.join("set.run"), set).unwrap();
    let values =
        |path: &str, list: &str| format!("[[parameter]]\npath = \"{path}\"\nvalues = [{list}]\n");
    let count =
        |n: usize| format!("[[parameter]]\npath = \"flap\"\nstart = 0\nstop = 17.5\ncount = {n}\n");
    let saved = dir.join("saved.toml");
    for (polars, more, tables, column, most) in [
        (
            "bare",
            "",
            values("flap", "0, 17.5"),
            "stall_margin",
            Some("17.5"),
        ),
        (
            "bare",
            "run = \"set.run\"",
            values("alpha", "2"),
            "stalled_strips",
            Some("12.5"),
        ),
        ("bare", "", values("alpha", "2"), "stalled_strips", None),
        ("bare", "", values("flap", "0, 17.5"), "CL", None),
        ("wing", "", values("flap", "0, 17.5"), "stall_margin", None),
        ("none", "", values("flap", "0, 17.5"), "stall_margin", None),
        ("bare", "", count(100_000), "stall_margin", Some("17.5")),
    ] {
        let text = |up: &str| {
            format!(
                "[sweep]\nmodel = \"{up}wing.avl\"\npolars = \"{up}{polars}.polars\"\n{}\n{tables}\
                 [output]\ncolumns = [\"{column}\"]\n",
                more.replace("set.run", &format!("{up}set.run"))
            )
        };
        std::fs::write(&saved, text("")).unwrap();
        let found = volar_aero::sweep::bare_flaps(&saved);
        assert_eq!(found.is_some(), most.is_some(), "{}", text(""));
        let want = found.map_or(Value::Null, |f| {
            let by = format!("turned by up to {} deg", most.unwrap());
            assert!(f.note().contains(&by), "{}", f.note());
            json!({"controls": ["flap"], "message": f.note()})
        });
        // Neither the unsaved file nor its folder's name matters.
        for (up, path) in [
            ("", dir.join("new.toml")),
            ("../", dir.join("sub/new.toml")),
        ] {
            let form = volar_lsp::sweep::sweep_form_at(&text(up), Some(&path));
            assert_eq!(form["no_flap_table"], want, "{}", text(up));
        }
        let form = volar_lsp::sweep::sweep_form_at(&text(""), None);
        assert_eq!(form["no_flap_table"], Value::Null);
    }
    // More points than the form looks through.
    let many = format!(
        "[sweep]\nmodel = \"wing.avl\"\npolars = \"bare.polars\"\n{}\
         [output]\ncolumns = [\"stall_margin\"]\n",
        count(100_001)
    );
    let form = volar_lsp::sweep::sweep_form_at(&many, Some(&saved));
    assert_eq!(
        (&form["points"], &form["no_flap_table"]),
        (&json!(100_001), &Value::Null)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3682: `extended_polars` of the form's answer is what `volar sweep` makes
/// up of the same files, and polars of which none can be carried on have its
/// refusal on the `extend_polars` line.
#[test]
fn the_form_tells_which_polars_are_made_up() {
    let root = volar_testdata::workspace_root();
    let dir = std::env::temp_dir().join(format!("volar-lsp-made-up-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
        "reference/avl-3.52/runs/test.avl",
        "reference/avl-3.52/runs/sd7037.dat",
        "tests/data/polars/test.run",
        "tests/data/polars/deep.polars",
        "tests/data/polars/deep.csv",
        "tests/data/polars/stall.csv",
        "tests/data/polars/root.csv",
        "tests/data/flap-tables/wing.avl",
        "tests/data/flap-tables/wing.run",
        "tests/data/flap-tables/wing.polars",
        "tests/data/flap-tables/up.csv",
        "tests/data/flap-tables/ten.csv",
        "tests/data/flap-tables/twenty.csv",
    ] {
        let from = root.join(f);
        std::fs::copy(&from, dir.join(from.file_name().unwrap())).unwrap();
    }
    let sides = [
        (
            "mixed.polars",
            "Wing, 1, deep.csv\nWing, 2, stall.csv\nH-stab, 1, root.csv\n",
        ),
        ("early.polars", "Wing, 1, root.csv\n"),
        // A flap table that goes on, and one whose polars don't go on the same way.
        (
            "flap.polars",
            "Wing, 1, deep.csv\nflap flap, 0 = deep.csv; 10 = deep.csv\n",
        ),
        (
            "uneven.polars",
            "Wing, 1, deep.csv\nflap flap, 0 = deep.csv; 10 = rising.csv\n",
        ),
        ("broken.polars", "Wing, 9, root.csv\n"),
    ];
    for (name, text) in sides {
        std::fs::write(dir.join(name), text).unwrap();
    }
    // deep.csv's rows with a lift that rises to the last one: no stall.
    let deep = std::fs::read_to_string(dir.join("deep.csv")).unwrap();
    let rising = |l: &str| {
        let cells: Vec<&str> = l.split(',').collect();
        match cells[2].parse::<f64>() {
            Ok(alpha) => format!("1e6,0,{alpha},{},{},{}\n", 0.1 * alpha, cells[4], cells[5]),
            Err(_) => format!("{l}\n"),
        }
    };
    let rising: String = deep.lines().map(rising).collect();
    std::fs::write(dir.join("rising.csv"), rising).unwrap();
    let path = dir.join("s.toml");
    let refusal = "`extend_polars`: no polar ends past its section's stall and before 90 deg, \
                   so none can be carried on";
    // root.csv holds two polars, at two Reynolds numbers.
    let (up_and_down, left) = (json!([20.0, -20.0, 0]), json!([20.0, -20.0, 2]));
    for (model, side, extend, want) in [
        ("test", "deep", "true", up_and_down),
        ("test", "mixed", "true", left),
        ("test", "deep", "false", Value::Null),
        ("test", "flap", "true", json!([20.0, -20.0, 0])),
        ("test", "uneven", "true", json!([20.0, -20.0, 2])),
        ("test", "early", "true", Value::Null),
        // Those that `volar sweep` refuses for another reason.
        ("test", "broken", "true", Value::Null),
        ("test", "none", "true", Value::Null),
        ("none", "deep", "true", Value::Null),
        ("wing", "wing", "true", Value::Null),
    ] {
        let text = format!(
            "[sweep]\nmodel = \"{model}.avl\"\npolars = \"{side}.polars\"\nextend_polars = {extend}\n\n\
             [[parameter]]\npath = \"alpha\"\nvalues = [1, 2]\n\n[output]\ncolumns = [\"stall_margin\"]\n"
        );
        std::fs::write(&path, &text).unwrap();
        let form = volar_lsp::sweep::sweep_form_at(&text, Some(&path));
        let got = &form["extended_polars"];
        let of = volar_aero::sweep::extended_polars(&path);
        let told = of.map(
            |e| json!({"above": e.above, "below": e.below, "left": e.left, "message": e.note()}),
        );
        assert_eq!(*got, told.unwrap_or(Value::Null), "{model} {side} {extend}");
        let brief = json!([got["above"], got["below"], got["left"]]);
        assert_eq!(
            if got.is_null() { &Value::Null } else { &brief },
            &want,
            "{side}"
        );
        let marks: Vec<(u32, String)> = volar_lsp::sweep::sweep_diagnostics_at(&text, Some(&path))
            .into_iter()
            .filter(|d| d.message.contains("carried on"))
            .map(|d| (d.range.start.line, d.message))
            .collect();
        let refused = ["early", "wing"].contains(&side);
        let mark = if refused {
            vec![(3, refusal.to_string())]
        } else {
            vec![]
        };
        assert_eq!(marks, mark, "{side}");
        // T3693: the fix for it takes the line out, on that line alone.
        let fixed = text.replace(&format!("extend_polars = {extend}\n"), "");
        assert_eq!(
            extend_fixes(&text, &path),
            refused.then_some((3, fixed)).as_slice()
        );
        // And where no column reads the polars that are carried on.
        let idle = text.replace("stall_margin", "CL");
        let fixed = idle.replace(&format!("extend_polars = {extend}\n"), "");
        let want = (extend == "true").then_some((3, fixed));
        assert_eq!(extend_fixes(&idle, &path), want.as_slice(), "{side}");
        assert_eq!(
            form["files"].get("extend_polars"),
            refused.then(|| json!(refusal)).as_ref()
        );
        // The words of the program itself, which then solves no point.
        let axes = volar_aero::exec::AxisOptions::default();
        let run = volar_aero::sweep::run_sweep_file(&path, axes, None);
        assert_eq!(refused, format!("{run:?}").contains(refusal), "{run:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1739: a model, mass or run key whose file does not read gets an error
/// on its line, with `volar sweep`'s message; files that read get none.
#[test]
fn keys_naming_missing_files_get_their_line() {
    let data = volar_testdata::workspace_root().join("tests/data/sweepfile");
    let base = std::fs::read_to_string(data.join("sweep.toml")).unwrap();
    let here = data.join("sweep.toml");
    assert!(sweep_diagnostics_at(&base, Some(&here)).is_empty());
    let text = base
        .replace("sub.avl", "nope.avl")
        .replace("case = 1", "mass = \"nope.mass\"\ncase = 1");
    let d = sweep_diagnostics_at(&text, Some(&here));
    let missing = |name: &str| std::fs::read(data.join(name)).unwrap_err().to_string();
    assert_eq!(
        d.iter()
            .map(|d| (d.range.start.line, d.message.clone()))
            .collect::<Vec<_>>(),
        vec![
            (
                2,
                format!(
                    "model file {}: {}",
                    data.join("nope.avl").display(),
                    missing("nope.avl")
                )
            ),
            (
                4,
                format!(
                    "mass file {}: {}",
                    data.join("nope.mass").display(),
                    missing("nope.mass")
                )
            ),
        ]
    );
    assert!(
        d.iter()
            .all(|d| d.severity == Some(DiagnosticSeverity::ERROR))
    );
    // T1740: the form's files: each key's message, null when it reads or
    // is not given; all null without a path.
    assert_eq!(
        sweep_form_at(&text, Some(&here))["files"],
        json!({"model": d[0].message, "mass": d[1].message, "run": null, "polars": null})
    );
    assert_eq!(
        sweep_form_at(&base, Some(&here))["files"],
        json!({"model": null, "mass": null, "run": null, "polars": null})
    );
    assert_eq!(
        sweep_form(&text)["files"],
        json!({"model": null, "mass": null, "run": null, "polars": null})
    );
    // T2992: the section polars' side file.
    let polars = base.replace("case = 1", "polars = \"nope.polars\"\ncase = 1");
    let d = sweep_diagnostics_at(&polars, Some(&here));
    let found: Vec<_> = d.iter().map(|d| (d.range.start.line, &d.message)).collect();
    let path = data.join("nope.polars");
    let want = format!("polars file {}: {}", path.display(), missing("nope.polars"));
    assert_eq!(found, [(4, &want)]);
    assert_eq!(
        sweep_form_at(&polars, Some(&here))["files"]["polars"],
        json!(want)
    );
    // A folder is no mass file either; without a path nothing is checked.
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-sweep-keys-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(dir.join("m.mass")).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let folder = base.replace("case = 1", "mass = \"m.mass\"\ncase = 1");
    let d = sweep_diagnostics_at(&folder, Some(&dir.join("s.toml")));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 4);
    assert!(
        d[0].message
            .starts_with(&format!("mass file {}: ", dir.join("m.mass").display()))
    );
    assert!(sweep_diagnostics(&text).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3667: a stall column without section polars gets `volar sweep`'s refusal
/// on its line; with the polars, and without the column, there is none.
#[test]
fn stall_columns_without_polars_get_their_line() {
    let head = |keys: &str| {
        format!(
            "[sweep]\nmodel = \"plane.avl\"\n{keys}\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n[output]\n"
        )
    };
    for column in volar_io::sweep::STALL_COLUMNS {
        let columns = format!("columns = [\"CL\",\n  \"{column}\"]\n");
        let d = sweep_diagnostics(&(head("") + &columns));
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].range.start.line, 9);
        assert_eq!(d[0].severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(
            d[0].message,
            format!("column `{column}` needs section polars ([sweep] `polars`)")
        );
        let with = head("polars = \"wing.polars\"\n") + &columns;
        assert!(sweep_diagnostics(&with).is_empty());
    }
    assert!(sweep_diagnostics(&(head("") + "columns = [\"CL\"]\n")).is_empty());
}

/// T1922: an `sp_level` column without the levels gets `volar sweep`'s
/// message on its line when the mass file reads; none with the levels,
/// without the column, without a mass file or without a path.
#[test]
fn sp_level_without_levels_gets_its_line() {
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-sp-level-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.mass", "plane.run"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    let here = dir.join("s.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"CL\",\n  \"sp_level\"]\n";
    let d = sweep_diagnostics_at(text, Some(&here));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 10);
    assert_eq!(d[0].severity, Some(DiagnosticSeverity::ERROR));
    assert_eq!(
        d[0].message,
        "mode column `sp_level` needs [output] `hq_category` and `hq_class` (such as \"A\" and \"IIL\")"
    );
    assert_eq!(d[0].message, volar_io::sweep::level_needs_hq("sp_level"));
    let with = format!("{text}hq_category = \"A\"\nhq_class = \"IIL\"\n");
    assert!(sweep_diagnostics_at(&with, Some(&here)).is_empty());
    let without = text.replace(",\n  \"sp_level\"", "");
    assert!(sweep_diagnostics_at(&without, Some(&here)).is_empty());
    assert!(sweep_diagnostics(text).is_empty());
    std::fs::remove_file(dir.join("plane.mass")).unwrap();
    // T1923: without a mass file the first mode column is marked instead,
    // with volar sweep's message (crates/volar-cli/tests/sweep_modes.rs).
    let d = sweep_diagnostics_at(text, Some(&here));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 10);
    assert_eq!(
        d[0].message,
        "mode column `sp_level` needs a mass file (the system's mass and inertia)"
    );
    let roll = text.replace("\"sp_level\"", "\"roll.re\", \"cap\"");
    // T1943: each mode column gets its own diagnostic.
    let d = sweep_diagnostics_at(&roll, Some(&here));
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!(
        d[0].message,
        "mode column `roll.re` needs a mass file (the system's mass and inertia)"
    );
    assert_eq!(
        d[1].message,
        "mode column `cap` needs a mass file (the system's mass and inertia)"
    );
    assert_eq!(d[1].range.start.line, 10);
    assert!(sweep_diagnostics_at(&without, Some(&here)).is_empty());
    assert!(sweep_diagnostics(&roll).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1924: an unknown `[output]` column gets `volar sweep`'s refusal
/// (without its "line N: ") on its line, with or without a path (T1943:
/// every one); known columns get none.
#[test]
fn an_unknown_column_gets_volar_sweeps_message() {
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"CL\",\n  \"CLtot\", \"nope\"]\n";
    // T1943: every unknown column gets its own diagnostic.
    let d = sweep_diagnostics(text);
    assert_eq!(d.len(), 2, "{d:?}");
    // T2930: with the column meant.
    assert!(d[0].message.ends_with("; did you mean `CL`?"));
    for (k, name) in ["CLtot", "nope"].into_iter().enumerate() {
        assert_eq!(d[k].range.start.line, 9);
        let want = volar_aero::sweep::SweepFileError::Column {
            name: name.into(),
            line: 10,
        }
        .to_string();
        assert_eq!(format!("line 10: {}", d[k].message), want);
    }
    assert!(
        d[0].message
            .starts_with("[output] column `CLtot` is none of CL, CD, ")
    );
    assert!(
        sweep_diagnostics(&text.replace(",\n  \"CLtot\", \"nope\"", ", \"spiral.cond\", \"Cnr\""))
            .is_empty()
    );
}

/// T1925: with the model beside the sweep file, a parameter `volar sweep`
/// can't bind gets its message on its `[[parameter]]` line: a model path
/// naming no value first (`volar_io::avl::model_value`'s message), then a
/// name that is none of the run-case, control and design names.
#[test]
fn an_unknown_parameter_gets_volar_sweeps_message() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-bind-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let here = dir.join("s.toml");
    let head = "[sweep]\nmodel = \"plane.avl\"\n\n";
    let param = |p: &str| format!("[[parameter]]\npath = \"{p}\"\nvalues = [0]\n");
    let ok = format!(
        "{head}{}{}{}",
        param("alpha"),
        param("elevator"),
        param("WING.angle")
    );
    assert!(
        sweep_diagnostics_at(&ok, Some(&here)).is_empty(),
        "{:?}",
        sweep_diagnostics_at(&ok, Some(&here))
    );
    // The `[[parameter]]` of `nope` is line 7, of `WING.nope` line 10: the
    // model path comes first, as `volar sweep` checks model paths first
    // (T1945: and `nope` is marked too).
    let both = format!(
        "{head}{}{}{}",
        param("alpha"),
        param("nope"),
        param("WING.nope")
    );
    let d = sweep_diagnostics_at(&both, Some(&here));
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!(d[0].range.start.line, 9);
    assert_eq!(d[1].range.start.line, 6);
    assert_eq!(
        d[1].message,
        "`nope` is not a run-case variable, control or design variable"
    );
    assert_eq!(d[0].severity, Some(DiagnosticSeverity::ERROR));
    let avl =
        volar_io::avl::parse_avl(&std::fs::read_to_string(dir.join("plane.avl")).unwrap()).unwrap();
    assert_eq!(
        d[0].message,
        volar_io::avl::model_value(&avl, "WING.nope").unwrap_err()
    );
    let plain = format!("{head}{}{}", param("alpha"), param("nope"));
    let d = sweep_diagnostics_at(&plain, Some(&here));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 6);
    assert_eq!(
        d[0].message,
        "`nope` is not a run-case variable, control or design variable"
    );
    // Without a path, or without the model, nothing is checked.
    assert!(sweep_diagnostics(&both).is_empty());
    std::fs::remove_file(dir.join("plane.avl")).unwrap();
    let d = sweep_diagnostics_at(&both, Some(&here));
    assert!(d.iter().all(|d| !d.message.contains("nope")), "{d:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3242: a header value that the base run case holds its own of is marked
/// with `volar sweep`'s message, and one quick fix writes the run case's name;
/// neither without a run file, nor for a case the file lacks.
#[test]
fn a_header_value_the_run_case_holds_is_marked() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-held-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.run"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    let here = dir.join("s.toml");
    let text = |path: &str, case: u32| {
        format!(
            "[sweep]\nmodel = \"plane.avl\"\ncase = {case}\n\n[[parameter]]\npath = \"{path}\"\n\
             values = [0, 0.1]\n"
        )
    };
    let uri = volar_lsp::diagnostics::path_to_uri(&here).unwrap();
    let fixes = |t: &str| volar_lsp::sweep::sweep_fixes(t, &uri, Some(&here), 0, 9);
    for (header, own) in [("Xref", "X_cg"), ("Yref", "Y_cg"), ("Zref", "Z_cg")] {
        let t = text(header, 1);
        let marks = sweep_diagnostics_at(&t, Some(&here));
        assert_eq!(marks.len(), 1, "{marks:?}");
        assert_eq!(marks[0].range.start.line, 4);
        assert_eq!(marks[0].severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(
            marks[0].message,
            volar_io::sweep::held_refusal(header, 1, std::path::Path::new("plane.run")).unwrap()
        );
        let [fix] = &fixes(&t)[..] else {
            panic!("{:?}", fixes(&t));
        };
        assert_eq!(fix.is_preferred, Some(true));
        assert_eq!(fix.diagnostics.as_deref(), Some(&marks[..]));
        #[allow(clippy::mutable_key_type)]
        let changes = fix.edit.clone().unwrap().changes.unwrap();
        let [e] = &changes[&uri][..] else { panic!() };
        assert_eq!((e.range.start.line, e.new_text.as_str()), (5, own));
        assert_eq!((e.range.start.character, e.range.end.character), (8, 12));
        assert!(sweep_diagnostics_at(&text(own, 1), Some(&here)).is_empty());
    }
    // T3244: a sensitivity to one, and to the Mach number; T3249: each with
    // one fix, which takes it out of the list.
    let slopes = text("beta", 1)
        + "\n[output]\ncolumns = [\"CL\"]\nsensitivities = [\"Sref\",\n\"Mach\", \"Zref\"]\n";
    let marks = sweep_diagnostics_at(&slopes, Some(&here));
    let said: Vec<_> = marks.iter().map(|m| &*m.message).collect();
    let want = ["Mach", "Zref"].map(|p| {
        volar_io::sweep::held_sensitivity(p, 1, std::path::Path::new("plane.run")).unwrap()
    });
    assert_eq!(said, want);
    assert!(marks.iter().all(|m| m.range.start.line == 11), "{marks:?}");
    let after = |t: &str, fix: &lsp_types::CodeAction| {
        #[allow(clippy::mutable_key_type)]
        let changes = fix.edit.clone().unwrap().changes.unwrap();
        apply_edit(t, &changes[&uri][0])
    };
    let on = |t: &str| volar_lsp::sweep::sweep_fixes(t, &uri, Some(&here), 11, 11);
    let of_list = |list: &str| text("beta", 1) + "\n[output]\ncolumns = [\"CL\"]\n" + list;
    let both = on(&slopes);
    let titles: Vec<_> = both.iter().map(|f| &*f.title).collect();
    let title = |p: &str| format!("Remove `{p}` from the sensitivities");
    assert_eq!(titles, [title("Mach"), title("Zref")]);
    for (k, (fix, left)) in both.iter().zip(["\"Zref\"", "\"Mach\""]).enumerate() {
        assert_eq!(fix.diagnostics.as_deref(), Some(&marks[k..=k]));
        assert_eq!(fix.is_preferred, Some(true));
        let want = of_list(&format!("sensitivities = [\"Sref\",\n{left}]\n"));
        // The new line stays where it was: before the second path.
        let got = after(&slopes, fix);
        assert_eq!(got.replace(",\n", ", "), want.replace(",\n", ", "), "{k}");
    }
    assert!(fixes(&slopes).is_empty(), "none on another line");
    // With steps, comments and a list over several lines.
    let list = "sensitivities = [\n  \"Mach\", # one\n  \"Sref\", # two\n  \"CDp\",\n]\n\
                sensitivity_steps = [0.1, 0.2, 0.3] # steps\nsensitivity_tol = 1e-3\n";
    let t = of_list(list);
    let of = |line: u32| volar_lsp::sweep::sweep_fixes(&t, &uri, Some(&here), line, line);
    let [mach] = &of(11)[..] else { panic!() };
    let mach = after(&t, mach);
    assert!(
        mach.contains("sensitivity_steps = [0.2, 0.3] # steps\n"),
        "{mach}"
    );
    assert!(mach.contains("\"Sref\", # two\n  \"CDp\",\n]"), "{mach}");
    let [cdp] = &of(13)[..] else { panic!() };
    let cdp = after(&t, cdp);
    assert!(cdp.contains("[\n  \"Mach\", # one\n  \"Sref\","), "{cdp}");
    assert!(
        cdp.contains("sensitivity_steps = [0.1, 0.2] # steps\n"),
        "{cdp}"
    );
    for t in [&mach, &cdp] {
        assert_eq!(sweep_diagnostics_at(t, Some(&here)).len(), 1, "{t}");
    }
    // The last one goes with the steps and the tolerance.
    let alone =
        of_list("sensitivities = [\"Mach\"]\nsensitivity_steps = [0.1]\nsensitivity_tol = 1e-3\n");
    let [fix] = &volar_lsp::sweep::sweep_fixes(&alone, &uri, Some(&here), 10, 10)[..] else {
        panic!()
    };
    assert_eq!(after(&alone, fix), of_list(""));
    // A derived value too, and a case the file lacks has its own mark.
    let derived = text("Sref", 1) + "\n[[derived]]\npath = \"Xref\"\nexpr = \"Sref / 10\"\n";
    let marks = sweep_diagnostics_at(&derived, Some(&here));
    assert_eq!(marks.len(), 1, "{marks:?}");
    assert_eq!(marks[0].range.start.line, 8);
    let missing = sweep_diagnostics_at(&text("Xref", 99), Some(&here));
    assert!(!missing.is_empty() && missing.iter().all(|m| !m.message.contains("nothing")));
    // Without the run file the sweep moves the header's value.
    std::fs::remove_file(dir.join("plane.run")).unwrap();
    for t in [text("Xref", 1), derived, slopes] {
        assert!(sweep_diagnostics_at(&t, Some(&here)).is_empty());
        assert!(fixes(&t).is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `text` with one edit made.
fn apply_edit(text: &str, e: &lsp_types::TextEdit) -> String {
    let at = |p: lsp_types::Position| {
        let line: usize = text
            .split_inclusive('\n')
            .take(p.line as usize)
            .map(str::len)
            .sum();
        line + p.character as usize
    };
    [
        &text[..at(e.range.start)],
        &e.new_text,
        &text[at(e.range.end)..],
    ]
    .concat()
}

/// T3249: a header value that the base run case holds its own of isn't
/// offered where `volar sweep` refuses it, and `volar/sweep` lists it with
/// what it says; the Mach number stays a parameter.
#[test]
fn a_held_header_value_is_not_offered() {
    use lsp_types::Position;
    let dir = std::env::temp_dir().join(format!("volar-lsp-offer-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.run"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    let here = dir.join("s.toml");
    let all =
        volar_io::avl::model_paths(&volar_io::case::load(&dir.join("plane.avl")).unwrap().avl);
    let typed =
        |case: u32, rest: &str| format!("[sweep]\nmodel = \"plane.avl\"\ncase = {case}\n{rest}");
    let offered = |text: &str| -> Vec<String> {
        let last = text.lines().last().unwrap();
        let at = Position::new(text.lines().count() as u32 - 1, last.len() as u32);
        let items = volar_lsp::sweep::sweep_path_completion(text, Some(&here), at);
        items.into_iter().map(|i| i.label).collect()
    };
    let list = "[output]\nsensitivities = [\"Sref\", \"";
    let derived = "[[derived]]\npath = \"";
    let swept = "[[parameter]]\npath = \"";
    let held = ["Mach", "Xref", "Yref", "Zref", "CDp"];
    let without = |names: &[&str]| -> Vec<String> {
        let left = all.iter().filter(|p| !names.contains(&p.as_str()));
        left.cloned().collect()
    };
    assert_eq!(offered(&typed(1, list)), without(&held));
    assert_eq!(offered(&typed(1, derived)), without(&held[1..]));
    let names = offered(&typed(1, swept));
    assert!(names.iter().any(|n| n == "Mach") && names.iter().any(|n| n == "X_cg"));
    assert!(held[1..].iter().all(|h| !names.iter().any(|n| n == h)));
    // A case the file lacks holds nothing.
    assert_eq!(offered(&typed(9, list)), all);

    let whole = typed(1, "[[parameter]]\npath = \"alpha\"\nvalues = [0]\n");
    let answer = |t: &str| volar_lsp::sweep::sweep_form_at(t, Some(&here));
    let run = std::path::Path::new("plane.run");
    let want: Vec<serde_json::Value> = ["Mach", "Xref", "Yref", "Zref", "CDp"]
        .map(|p| {
            serde_json::json!({
                "path": p,
                "swept": volar_io::sweep::held_refusal(p, 1, run),
                "sensitivity": volar_io::sweep::held_sensitivity(p, 1, run).unwrap(),
            })
        })
        .into();
    assert_eq!(answer(&whole)["held"], serde_json::json!(want));
    assert_eq!(want[0]["swept"], serde_json::Value::Null);

    std::fs::remove_file(dir.join("plane.run")).unwrap();
    assert_eq!(offered(&typed(1, list)), all);
    assert_eq!(offered(&typed(1, derived)), all);
    assert_eq!(answer(&whole)["held"], serde_json::json!([]));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T1926: a sensitivity path that names no value of the model gets
/// `volar_io::avl::model_value`'s message on its line (T1944: each one, and
/// beside a parameter's error, not instead of it).
#[test]
fn an_unknown_sensitivity_gets_its_line() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-sens-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let here = dir.join("s.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"WING.nope\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"CL\"]\nsensitivities = [\"Sref\",\n  \"STAB.nope\"]\n";
    // T1944: the sensitivity and the parameter each get their diagnostic.
    let d = sweep_diagnostics_at(text, Some(&here));
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!(d[0].range.start.line, 10);
    let avl =
        volar_io::avl::parse_avl(&std::fs::read_to_string(dir.join("plane.avl")).unwrap()).unwrap();
    assert_eq!(
        d[0].message,
        volar_io::avl::model_value(&avl, "STAB.nope").unwrap_err()
    );
    assert_eq!(d[1].range.start.line, 3);
    assert_eq!(
        d[1].message,
        volar_io::avl::model_value(&avl, "WING.nope").unwrap_err()
    );
    // T1944: every unknown sensitivity path, each on its line.
    let two = text
        .replace("WING.nope", "alpha")
        .replace("\"Sref\",", "\"FIN.nope\",");
    let d = sweep_diagnostics_at(&two, Some(&here));
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!((d[0].range.start.line, d[1].range.start.line), (9, 10));
    assert_eq!(
        d[0].message,
        volar_io::avl::model_value(&avl, "FIN.nope").unwrap_err()
    );
    let known = text
        .replace("\"STAB.nope\"", "\"Cref\"")
        .replace("WING.nope", "alpha");
    assert!(sweep_diagnostics_at(&known, Some(&here)).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1927: a `[[derived]]` path that is not a model value gets
/// `volar sweep`'s message on its header line, after the parameters' model
/// paths and before their other names, as `volar sweep` checks them.
#[test]
fn an_unknown_derived_path_gets_its_line() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-derived-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let here = dir.join("s.toml");
    let text = |derived: &str, name: &str| {
        format!(
            "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"{name}\"\nvalues = [1]\n\n\
             [[derived]]\npath = \"{derived}\"\nexpr = \"2\"\n"
        )
    };
    let avl =
        volar_io::avl::parse_avl(&std::fs::read_to_string(dir.join("plane.avl")).unwrap()).unwrap();
    // T1945: the derived path first, then the parameter's name, each marked.
    let d = sweep_diagnostics_at(&text("STAB.nope", "nope"), Some(&here));
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!(d[0].range.start.line, 7);
    assert_eq!(d[1].range.start.line, 3);
    assert_eq!(
        d[0].message,
        volar_io::avl::model_value(&avl, "STAB.nope").unwrap_err()
    );
    let d = sweep_diagnostics_at(&text("elevator", "alpha"), Some(&here));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 7);
    assert_eq!(
        d[0].message,
        "derived path `elevator` must be a model value, not a run-case, control or design variable"
    );
    assert!(sweep_diagnostics_at(&text("Cref", "alpha"), Some(&here)).is_empty());
    // T1945: two bad derived paths give two diagnostics.
    let two = format!(
        "{}\n[[derived]]\npath = \"FIN.nope\"\nexpr = \"3\"\n",
        text("STAB.nope", "alpha")
    );
    let d = sweep_diagnostics_at(&two, Some(&here));
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!((d[0].range.start.line, d[1].range.start.line), (7, 11));
    assert_eq!(
        d[1].message,
        volar_io::avl::model_value(&avl, "FIN.nope").unwrap_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1928: a derived expression that divides by zero at some point gets
/// `SweepFile::derived_values`' message on its line, as `volar sweep`
/// refuses it.
#[test]
fn a_derived_division_by_zero_gets_its_line() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-zero-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let here = dir.join("s.toml");
    let text = |values: &str| {
        format!(
            "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"Bref\"\nvalues = {values}\n\n\
             [[derived]]\npath = \"Cref\"\nexpr = \"1 / Bref\"\n"
        )
    };
    let bad = text("[2, 0, 1]");
    let d = sweep_diagnostics_at(&bad, Some(&here));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 7);
    let s = volar_io::sweep::parse_sweep(&bad).unwrap();
    let want = s.derived_values(&[0.0]).unwrap_err();
    assert_eq!(d[0].message, want.message);
    assert_eq!(d[0].message, "`expr` of `Cref` divides by zero");
    assert!(sweep_diagnostics_at(&text("[2, 1]"), Some(&here)).is_empty());
    // T1931: the form's answer names it too, without a path as well.
    assert_eq!(
        sweep_form(&bad)["derived_error"],
        json!({"line": 8, "message": "`expr` of `Cref` divides by zero"})
    );
    assert_eq!(sweep_form(&text("[2, 1]"))["derived_error"], json!(null));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1929: a sweep with more points than `max_points` gets `volar sweep`'s
/// refusal on the `max_points` line, with or without a path.
#[test]
fn too_many_points_get_the_max_points_line() {
    let text = |max: usize| {
        format!(
            "[sweep]\nmodel = \"m.avl\"\nmax_points = {max}\n\n[[parameter]]\npath = \"alpha\"\n\
             values = [0, 1, 2]\n[[parameter]]\npath = \"beta\"\nvalues = [0, 1]\n"
        )
    };
    let d = sweep_diagnostics(&text(5));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 2);
    assert_eq!(d[0].severity, Some(DiagnosticSeverity::ERROR));
    let want = volar_aero::sweep::RunSweepError::TooLarge {
        count: Some(6),
        max: 5,
        line: 3,
    }
    .to_string();
    assert_eq!(format!("line 3: {}", d[0].message), want);
    assert!(sweep_diagnostics(&text(6)).is_empty());
    let huge = "[sweep]\nmodel = \"m.avl\"\nmax_points = 10\n\n[[parameter]]\npath = \"alpha\"\n\
                start = 0\nstop = 1e300\nstep = 1e-300\n";
    let d = sweep_diagnostics(huge);
    assert_eq!(d.len(), 1, "{d:?}");
    let want = volar_aero::sweep::RunSweepError::TooLarge {
        count: None,
        max: 10,
        line: 3,
    }
    .to_string();
    assert_eq!(format!("line 3: {}", d[0].message), want);
}

/// T1942: a dividing derived expression comes before a parameter's path
/// error, as `volar sweep` refuses it first (T1936), and is marked without
/// the model (or a path).
#[test]
fn a_derived_division_by_zero_comes_first() {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-zero-first-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let here = dir.join("s.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"Bref\"\nvalues = [0, 1]\n\n\
                [[parameter]]\npath = \"WING.nope\"\nvalues = [1]\n\n\
                [[derived]]\npath = \"Cref\"\nexpr = \"1 / Bref\"\n";
    let want = "`expr` of `Cref` divides by zero";
    let d = sweep_diagnostics_at(text, Some(&here));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 11);
    assert_eq!(d[0].message, want);
    let d = sweep_diagnostics(text);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].message, want);
    // Without the division the path error shows.
    let d = sweep_diagnostics_at(&text.replace("1 / Bref", "1 / (Bref + 1)"), Some(&here));
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 7);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1946: an unknown column's quick fixes are the known names at most 2
/// edits away, nearest first then in `column_names` order, at most 3, each
/// replacing the name inside its quotes; a far-off name, a known name or a
/// line outside the range gets none.
#[test]
fn an_unknown_column_offers_the_nearest_names() {
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"CL\",\n  \"Cmm\", \"nope\"]\n";
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    let fixes = volar_lsp::sweep::column_fixes(text, &uri, 0, 20);
    let got: Vec<(String, String, lsp_types::Range)> = fixes
        .iter()
        .map(|a| {
            assert_eq!(a.kind, Some(lsp_types::CodeActionKind::QUICKFIX));
            // Read the edit as JSON: a map keyed by Uri is a mutable key type.
            let v = serde_json::to_value(a).unwrap();
            let edits = v["edit"]["changes"]["file:///w/s.toml"]
                .as_array()
                .unwrap()
                .clone();
            assert_eq!(edits.len(), 1);
            let range: lsp_types::Range =
                serde_json::from_value(edits[0]["range"].clone()).unwrap();
            (
                a.title.clone(),
                edits[0]["newText"].as_str().unwrap().to_string(),
                range,
            )
        })
        .collect();
    let range = lsp_types::Range::new(
        lsp_types::Position::new(9, 3),
        lsp_types::Position::new(9, 6),
    );
    assert_eq!(
        got,
        [
            ("Change to `Cm`".to_string(), "Cm".to_string(), range),
            ("Change to `Cmq`".to_string(), "Cmq".to_string(), range),
            ("Change to `Cma`".to_string(), "Cma".to_string(), range),
        ]
    );
    // The edited text is the known name, and its diagnostic is gone.
    let fixed = text.replace("\"Cmm\"", "\"Cm\"");
    assert_eq!(sweep_diagnostics(&fixed).len(), 1, "only `nope` is left");
    // Outside the range, nothing.
    assert!(volar_lsp::sweep::column_fixes(text, &uri, 0, 8).is_empty());
    assert!(volar_lsp::sweep::column_fixes("not toml [", &uri, 0, 20).is_empty());
    // Through the server: textDocument/codeAction on the column's line.
    let mut s = Server::new();
    open(&mut s, SWEEP_LANGUAGE, text);
    let answer = s.handle_request(Request::new(
        RequestId::from(7),
        "textDocument/codeAction".to_string(),
        json!({
            "textDocument": {"uri": URI},
            "range": {"start": {"line": 9, "character": 0}, "end": {"line": 9, "character": 0}},
            "context": {"diagnostics": []}
        }),
    ));
    let actions = answer.response_result.unwrap();
    let titles: Vec<&str> = actions
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        titles,
        ["Change to `Cm`", "Change to `Cmq`", "Change to `Cma`"]
    );
    assert_eq!(
        actions[0]["edit"]["changes"][URI][0]["newText"],
        json!("Cm")
    );
}

/// T1947: a parameter path that is none of `volar/sweep`'s `paths` gets the
/// nearest paths as quick fixes on its `path = ` line; a known path none.
#[test]
fn an_unknown_parameter_offers_the_nearest_paths() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-fix-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let here = dir.join("s.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpah\"\nvalues = [0]\n\n\
                [[parameter]]\npath = \"WING.angel\"\nvalues = [1]\n\n\
                [[parameter]]\npath = \"beta\"\nvalues = [0]\n";
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    let fixes = volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20);
    let got: Vec<(String, u32, u32, u32)> = fixes
        .iter()
        .map(|a| {
            let v = serde_json::to_value(a).unwrap();
            let e = &v["edit"]["changes"]["file:///w/s.toml"][0];
            (
                e["newText"].as_str().unwrap().to_string(),
                e["range"]["start"]["line"].as_u64().unwrap() as u32,
                e["range"]["start"]["character"].as_u64().unwrap() as u32,
                e["range"]["end"]["character"].as_u64().unwrap() as u32,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("alpha".to_string(), 4, 8, 13),
            ("WING.angle".to_string(), 8, 8, 18),
        ]
    );
    // Without the model only the run-case names are known: `alpah` still
    // gets `alpha`, and the model path is left alone (nothing to compare).
    let bare = volar_lsp::sweep::sweep_fixes(text, &uri, None, 0, 20);
    let titles: Vec<&str> = bare.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(titles, ["Change to `alpha`"]);
    // Only lines in the range; the table's header, which the diagnostic
    // marks, counts as the path's (T2612).
    assert!(volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 5, 6).is_empty());
    let mut marked = sweep_diagnostics_at(text, Some(&here));
    marked.retain(|d| d.message.contains("`WING.angel`"));
    assert!(!marked.is_empty() && marked.iter().all(|d| d.range.start.line == 7));
    let there = volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 7, 7);
    assert_eq!(there, fixes[1..]);
    assert_eq!(there[0].diagnostics.as_ref(), Some(&marked));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1948: an unknown sensitivity path and an unknown derived path each get
/// the nearest model paths as quick fixes.
#[test]
fn unknown_sensitivity_and_derived_paths_offer_the_nearest() {
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-fix-paths-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let here = dir.join("s.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
                [[derived]]\npath = \"STAB.angel\"\nexpr = \"2\"\n\n\
                [output]\ncolumns = [\"CL\"]\nsensitivities = [\"Sref\", \"STAB.angel\"]\n";
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    let got: Vec<(String, u64, u64)> =
        volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20)
            .iter()
            .map(|a| {
                let v = serde_json::to_value(a).unwrap();
                let e = &v["edit"]["changes"]["file:///w/s.toml"][0];
                (
                    e["newText"].as_str().unwrap().to_string(),
                    e["range"]["start"]["line"].as_u64().unwrap(),
                    e["range"]["start"]["character"].as_u64().unwrap(),
                )
            })
            .collect();
    assert_eq!(
        got,
        [
            ("STAB.angle".to_string(), 13, 26),
            ("STAB.angle".to_string(), 8, 8),
        ]
    );
    // Without the model, nothing for them.
    assert!(volar_lsp::sweep::sweep_fixes(text, &uri, None, 0, 20).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1949: a quick fix names the published diagnostic it fixes, and is
/// preferred only when it is the one candidate.
#[test]
fn quick_fixes_name_their_diagnostics() {
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-fix-diag-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let here = dir.join("s.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpah\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"Cmm\"]\n";
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    let published = sweep_diagnostics_at(text, Some(&here));
    assert_eq!(published.len(), 2, "{published:?}");
    let fixes = volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20);
    let summary: Vec<(&str, Option<bool>, Vec<String>)> = fixes
        .iter()
        .map(|a| {
            let names = a
                .diagnostics
                .iter()
                .flatten()
                .map(|d| d.message.clone())
                .collect();
            (a.title.as_str(), a.is_preferred, names)
        })
        .collect();
    let column = published
        .iter()
        .find(|d| d.message.contains("`Cmm`"))
        .unwrap();
    let param = published
        .iter()
        .find(|d| d.message.contains("`alpah`"))
        .unwrap();
    assert_eq!(
        summary,
        [
            ("Change to `Cm`", None, vec![column.message.clone()]),
            ("Change to `Cmq`", None, vec![column.message.clone()]),
            ("Change to `Cma`", None, vec![column.message.clone()]),
            ("Change to `alpha`", Some(true), vec![param.message.clone()]),
        ]
    );
    assert_eq!(fixes[3].diagnostics.as_ref().unwrap()[0], *param);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1950: a mode column without a mass file offers adding `mass = ` for
/// each `.mass` file beside the sweep file, after the `model` line.
#[test]
fn a_missing_mass_file_offers_the_mass_files_beside() {
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-fix-mass-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.run"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    let here = dir.join("s.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"CL\", \"roll.re\"]\n";
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    // No .mass file at all: nothing to offer.
    assert!(volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20).is_empty());
    for f in ["light.mass", "heavy.mass"] {
        std::fs::copy(volar_testdata::runs_dir().join("plane.mass"), dir.join(f)).unwrap();
    }
    let fixes = volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20);
    let got: Vec<(String, Value)> = fixes
        .iter()
        .map(|a| {
            let v = serde_json::to_value(a).unwrap();
            (
                a.title.clone(),
                v["edit"]["changes"]["file:///w/s.toml"][0].clone(),
            )
        })
        .collect();
    let edit = |name: &str| {
        json!({"range": {"start": {"line": 2, "character": 0}, "end": {"line": 2, "character": 0}},
               "newText": format!("mass = \"{name}\"\n")})
    };
    assert_eq!(
        got,
        [
            (
                "Add `mass = \"heavy.mass\"`".to_string(),
                edit("heavy.mass")
            ),
            (
                "Add `mass = \"light.mass\"`".to_string(),
                edit("light.mass")
            ),
        ]
    );
    let published = sweep_diagnostics_at(text, Some(&here));
    assert_eq!(fixes[0].diagnostics.as_ref().unwrap(), &published);
    // The fixed file has no diagnostic left.
    let fixed = text.replace("plane.avl\"\n", "plane.avl\"\nmass = \"heavy.mass\"\n");
    assert!(sweep_diagnostics_at(&fixed, Some(&here)).is_empty());
    // A companion plane.mass reads: nothing to offer.
    std::fs::copy(
        volar_testdata::runs_dir().join("plane.mass"),
        dir.join("plane.mass"),
    )
    .unwrap();
    assert!(volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1951: `sp_level` without the levels offers three category/class pairs,
/// each adding both keys after `[output]`; the fixed file is clean.
#[test]
fn sp_level_without_levels_offers_three_pairs() {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-fix-levels-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.mass", "plane.run"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    let here = dir.join("s.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"CL\",\n  \"sp_level\"]\n";
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    let published = sweep_diagnostics_at(text, Some(&here));
    assert_eq!(published.len(), 1);
    let fixes = volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20);
    let titles: Vec<&str> = fixes.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Add levels for category A, class IIL",
            "Add levels for category B, class IIL",
            "Add levels for category C, class IIL",
        ]
    );
    let v = serde_json::to_value(&fixes[1]).unwrap();
    assert_eq!(
        v["edit"]["changes"]["file:///w/s.toml"][0],
        json!({"range": {"start": {"line": 9, "character": 0}, "end": {"line": 9, "character": 0}},
               "newText": "hq_category = \"B\"\nhq_class = \"IIL\"\n"})
    );
    assert_eq!(fixes[0].diagnostics.as_ref().unwrap(), &published);
    let fixed = text.replace(
        "[output]\n",
        "[output]\nhq_category = \"B\"\nhq_class = \"IIL\"\n",
    );
    assert!(sweep_diagnostics_at(&fixed, Some(&here)).is_empty());
    assert!(volar_lsp::sweep::sweep_fixes(&fixed, &uri, Some(&here), 0, 20).is_empty());
    // T2733: the Dutch roll's level column gets them too.
    let roll = text.replace("sp_level", "dutch_roll_level");
    let published = sweep_diagnostics_at(&roll, Some(&here));
    assert_eq!(published.len(), 1);
    assert_eq!(
        published[0].message,
        "mode column `dutch_roll_level` needs [output] `hq_category` and `hq_class` (such as \"A\" and \"IIL\")"
    );
    let fixes = volar_lsp::sweep::sweep_fixes(&roll, &uri, Some(&here), 0, 20);
    let titles: Vec<&str> = fixes.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(titles.len(), 3);
    assert!(titles.iter().all(|t| t.starts_with("Add levels for ")));
    assert_eq!(fixes[0].diagnostics.as_ref().unwrap(), &published);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1746: `points` is the point count `volar sweep` checks, for each
/// sampling, and null when it does not fit.
#[test]
fn the_form_gives_the_point_count() {
    let head = "[sweep]\nmodel = \"m.avl\"\n";
    let two = "[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\
               [[parameter]]\npath = \"beta\"\nstart = 0\nstop = 4\ncount = 3\n";
    for (text, want) in [
        (format!("{head}{two}"), json!(6)),
        (
            format!(
                "{head}sampling = \"lhs\"\nsamples = 7\nseed = 3\n\
                 [[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 4\n"
            ),
            json!(7),
        ),
        (
            format!(
                "{head}[[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1e300\nstep = 1e-300\n"
            ),
            json!(null),
        ),
    ] {
        let f = sweep_form(&text);
        assert_eq!(f["error"], json!(null), "{text}");
        assert_eq!(f["points"], want, "{text}");
        let parsed = volar_io::sweep::parse_sweep(&text).unwrap();
        assert_eq!(f["points"], json!(parsed.point_count()), "{text}");
    }
    let zip = sweep_form(&format!(
        "{head}sampling = \"zip\"\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2, 4]\n\
         [[parameter]]\npath = \"beta\"\nvalues = [1, 2, 3]\n"
    ));
    assert_eq!(zip["points"], json!(3));
    // A file that does not parse has no count.
    assert_eq!(sweep_form("[sweep]\n")["points"], json!(null));
}

/// T1748: `volar/sweepPoints` gives the first points `volar sweep` runs.
#[test]
fn the_first_points_are_the_sweeps_points() {
    let factorial = "[sweep]\nmodel = \"m.avl\"\n\
                     [[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 10\ncount = 6\n\
                     [[parameter]]\npath = \"beta\"\nvalues = [-1, 0, 1, 2]\n";
    let kinds = "[sweep]\nmodel = \"m.avl\"\nsampling = \"zip\"\n\
                 [[parameter]]\npath = \"alpha\"\nvalues = [0, 2.5]\n\
                 [[parameter]]\npath = \"beta\"\nstart = 0\nstop = 1\nstep = 1\n";
    for (text, total, shown) in [(FULL, 5, 5), (kinds, 2, 2), (factorial, 24, PREVIEW_POINTS)] {
        let parsed = volar_io::sweep::parse_sweep(text).unwrap();
        let mut want = parsed.points();
        assert_eq!(want.len(), total);
        want.truncate(PREVIEW_POINTS);
        assert_eq!(want.len(), shown);
        let paths: Vec<&str> = parsed.parameters.iter().map(|p| p.path.as_str()).collect();
        // T2594: FULL's derived values come with them.
        let mut answer = json!({"parameters": paths, "total": total, "points": want});
        assert_eq!(text == FULL, !parsed.derived.is_empty());
        if !parsed.derived.is_empty() {
            let of = |p: &Vec<f64>| parsed.derived_values(p).unwrap();
            let paths: Vec<&str> = parsed.derived.iter().map(|d| d.path.as_str()).collect();
            answer["derived"] =
                json!({"paths": paths, "points": want.iter().map(of).collect::<Vec<_>>()});
        }
        assert_eq!(sweep_points(text), answer, "{text}");
    }
    // The factorial order: the last parameter varies fastest.
    assert_eq!(sweep_points(factorial)["points"][5], json!([2.0, 0.0]));
    // Too large to build, too large to count, and a file that does not parse.
    let big = "[sweep]\nmodel = \"m.avl\"\n\
               [[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1\ncount = 1000\n\
               [[parameter]]\npath = \"beta\"\nstart = 0\nstop = 1\ncount = 1000\n";
    assert_eq!(
        sweep_points(big),
        json!({"parameters": ["alpha", "beta"], "total": 1_000_000, "points": null})
    );
    let huge = "[sweep]\nmodel = \"m.avl\"\n\
                [[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1e300\nstep = 1e-300\n";
    assert_eq!(
        sweep_points(huge),
        json!({"parameters": ["alpha"], "total": null, "points": null})
    );
    assert_eq!(sweep_points("[sweep]\n"), Value::Null);
}

/// T2594: with `[[derived]]` tables the answer has their values at the
/// points shown; without one, or when one divides by zero there, none.
#[test]
fn the_points_come_with_their_derived_values() {
    let text = "[sweep]\nmodel = \"m.avl\"\n\
                [[parameter]]\npath = \"Bref\"\nstart = 1\nstop = 30\ncount = 30\n\
                [[derived]]\npath = \"Sref\"\nexpr = \"0.05 * Bref\"\n\
                [[derived]]\npath = \"Cref\"\nexpr = \"1 / (Bref - 25)\"\n";
    let got = sweep_points(text);
    let want: Vec<[f64; 2]> = (1..=PREVIEW_POINTS)
        .map(|k| [0.05 * k as f64, 1.0 / (k as f64 - 25.0)])
        .collect();
    assert_eq!(
        got["derived"],
        json!({"paths": ["Sref", "Cref"], "points": want})
    );
    assert_eq!(got["points"].as_array().unwrap().len(), PREVIEW_POINTS);
    let zero = sweep_points(&text.replace("- 25", "- 5"));
    assert!(zero.get("derived").is_none());
    assert_eq!(zero["points"], got["points"]);
    let plain = sweep_points(&text[..text.find("[[derived]]").unwrap()]);
    assert!(plain.get("derived").is_none());
    assert_eq!(plain["points"], got["points"]);
}

/// T1748: the request answers for open sweep files only.
#[test]
fn the_points_request_answers_open_sweep_files() {
    let mut s = Server::new();
    open(&mut s, SWEEP_LANGUAGE, FULL);
    let ask = |s: &mut Server, uri: &str| {
        s.handle_request(Request::new(
            RequestId::from(8),
            POINTS_METHOD.to_string(),
            json!({"textDocument": {"uri": uri}}),
        ))
    };
    assert_eq!(
        ask(&mut s, URI).response_result.unwrap(),
        sweep_points(FULL)
    );
    assert_eq!(
        ask(&mut s, "file:///tmp/other.sweep.toml")
            .response_result
            .unwrap(),
        Value::Null
    );
    let bad = s.handle_request(Request::new(
        RequestId::from(9),
        POINTS_METHOD.to_string(),
        json!({}),
    ));
    assert!(bad.response_result.is_err());
}

/// T1751: the names a parameter may set: the run-case names, then the
/// model's controls, design variables and model paths.
#[test]
fn the_form_lists_the_parameter_paths() {
    assert_eq!(
        volar_lsp::sweep::RUN_CASE_NAMES,
        volar_aero::sweep::RUN_CASE_NAMES
    );
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    let here = runs.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"vanilla.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let avl = volar_io::avl::parse_avl(&std::fs::read_to_string(runs.join("vanilla.avl")).unwrap())
        .unwrap();
    let mut want: Vec<String> = volar_lsp::sweep::RUN_CASE_NAMES
        .iter()
        .map(|n| n.to_string())
        .collect();
    let controls = ["flap", "aileron", "elevator", "rudder"];
    assert_eq!(avl.control_names(), controls);
    want.extend(controls.map(String::from));
    assert!(avl.design_names().is_empty());
    // T1560: vanilla.run case 1 trims to these; its CL's alpha is swept.
    want.extend(["Cl", "Cm", "Cn"].map(String::from));
    for p in volar_io::avl::model_paths(&avl) {
        if !want.contains(&p) {
            want.push(p);
        }
    }
    assert_eq!(want.iter().filter(|p| *p == "Mach").count(), 1);
    assert_eq!(sweep_form_at(text, Some(&here))["paths"], json!(want));
    assert!(want.contains(&"Wing.section2.flap.gain".to_string()));
    // A missing model, or no path: the run-case names only.
    let names = json!(volar_lsp::sweep::RUN_CASE_NAMES);
    let missing = text.replace("vanilla.avl", "no-such.avl");
    assert_eq!(sweep_form_at(&missing, Some(&here))["paths"], names);
    assert_eq!(sweep_form(text)["paths"], names);
}

/// T1560: `paths` holds, after the control and design names, the trim
/// targets the base run case trims a variable to that the sweep does not
/// set itself; a sweep of one gets no diagnostic.
#[test]
fn the_paths_hold_the_base_cases_targets() {
    let runs = volar_testdata::runs_dir();
    let here = runs.join("s.sweep.toml");
    let targets = |model: &str, swept: &str| {
        let text = format!(
            "[sweep]\nmodel = \"{model}\"\n[[parameter]]\npath = \"{swept}\"\nvalues = [0]\n"
        );
        let paths: Vec<String> =
            serde_json::from_value(sweep_form_at(&text, Some(&here))["paths"].clone()).unwrap();
        let names = volar_io::sweep::TARGET_NAMES.map(|(n, _)| n);
        paths
            .into_iter()
            .filter(|p| names.contains(&p.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(targets("plane.avl", "Mach"), ["CL", "Cl", "Cm", "Cn"]);
    assert_eq!(targets("plane.avl", "CL"), ["CL", "Cl", "Cm", "Cn"]);
    assert_eq!(targets("plane.avl", "alpha"), ["Cl", "Cm", "Cn"]);
    assert_eq!(targets("plane.avl", "rudder"), ["CL", "Cl", "Cm"]);
    assert_eq!(targets("b737.avl", "Mach"), ["CL", "Cm"]);
    assert!(targets("square.avl", "Mach").is_empty());
    // plane.avl's paths in full: the targets come right after `rudder`.
    let text = "[sweep]\nmodel = \"plane.avl\"\n[[parameter]]\npath = \"CL\"\nvalues = [0]\n";
    let form = sweep_form_at(text, Some(&here));
    let paths = form["paths"].as_array().unwrap();
    let at = paths.iter().position(|p| p == "CL").unwrap();
    assert_eq!(paths[at - 1], "rudder");
    assert!(
        sweep_diagnostics_at(text, Some(&here))
            .iter()
            .all(|d| d.severity != Some(DiagnosticSeverity::ERROR))
    );
}

/// T1753: the column names are the CLI's own.
#[test]
fn the_column_names_are_the_clis() {
    use volar_aero::sweep::{
        BALANCE_COLUMNS, DERIVATIVES, MESH_ERRORS, MODE_COLUMNS, MORE_DERIVATIVES, OUTPUTS,
        PAST_MCR, PRINTED_MOMENTS, STALL_COLUMNS,
    };
    let want: Vec<&str> = OUTPUTS
        .iter()
        .chain(&DERIVATIVES)
        .chain(&PRINTED_MOMENTS)
        .chain(&[PAST_MCR])
        .chain(&MESH_ERRORS)
        .chain(&STALL_COLUMNS)
        .chain(&MORE_DERIVATIVES)
        .chain(&BALANCE_COLUMNS)
        .chain(&MODE_COLUMNS)
        .copied()
        .collect();
    assert_eq!(volar_lsp::sweep::column_names(), want);
    assert_eq!(sweep_form(FULL)["columns"], json!(want));
}

/// T3280: a column that is no mode column needs no mass file: `Cl_std`,
/// `past_mcr` and the mesh errors were marked as if they did. (The stall
/// columns need section polars, `stall_columns_without_polars_get_their_line`,
/// and those about a pull-up a run case's speed, which sub doesn't have either:
/// `part_columns_follow_the_models_surfaces`.)
#[test]
fn only_the_mode_columns_need_a_mass_file() {
    use volar_aero::sweep::{MODE_COLUMNS, STALL_COLUMNS};
    // sub has no mass file.
    let beside = volar_testdata::runs_dir().join("bare.sweep.toml");
    assert!(!beside.with_file_name("sub.mass").exists());
    let marked: Vec<String> = (volar_lsp::sweep::column_names().into_iter())
        .filter(|c| !STALL_COLUMNS.contains(&c.as_str()) && !volar_io::sweep::is_pull_up(c))
        .filter(|c| {
            let text = format!(
                "[sweep]\nmodel = \"sub.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
                 [output]\nhq_category = \"A\"\nhq_class = \"I\"\ncolumns = [\"{c}\"]\n"
            );
            let marks = sweep_diagnostics_at(&text, Some(&beside));
            let why =
                format!("mode column `{c}` needs a mass file (the system's mass and inertia)");
            assert!(marks.iter().all(|d| d.message == why), "{marks:?}");
            !marks.is_empty()
        })
        .collect();
    assert_eq!(marked, MODE_COLUMNS);
    // T3941: the same columns take the run case's speed, mass and inertias.
    let of_modes: Vec<String> = (volar_lsp::sweep::column_names().into_iter())
        .filter(|c| volar_io::sweep::takes_modes(c))
        .collect();
    assert_eq!(of_modes, MODE_COLUMNS);
    for (column, takes) in [
        ("margin(Cm_q)", true),
        ("CLa(roll)", false),
        ("roll", false),
        ("Wing.re", false),
    ] {
        assert_eq!(volar_io::sweep::takes_modes(column), takes, "{column}");
    }
}

/// T3959: what can't go with a `load_factor` is marked on its line in the words
/// of `volar sweep`; the run case's own trim of alpha is no dropped trim beside
/// it, and `fast` has nothing to do.
#[test]
fn what_a_load_factor_sets_is_marked() {
    let beside = volar_testdata::runs_dir().join("pull.sweep.toml");
    let text = |model: &str, path: &str, more: &str| {
        format!(
            "[sweep]\nmodel = \"{model}.avl\"\nload_factor = 2.5\nfast = true\n\n\
             [[parameter]]\npath = \"{path}\"\nvalues = [0.5]\n\n[output]\n{more}"
        )
    };
    let marks = |text: &str| -> Vec<(u32, String)> {
        (sweep_diagnostics_at(text, Some(&beside)).into_iter())
            .filter(|d| !d.message.contains("fast changes nothing"))
            .map(|d| (d.range.start.line, d.message))
            .collect()
    };
    assert_eq!(marks(&text("b737", "beta", "")), []);
    for (path, sets) in [
        ("alpha", "trims the angle of attack to"),
        ("CL", "gives the lift coefficient of"),
        ("qc2V", "gives the pitch rate of"),
    ] {
        let why = format!("`{path}`: load_factor = 2.5 {sets} every point; leave one out");
        assert_eq!(marks(&text("b737", path, "")), [(5, why)]);
    }
    let slope = text("b737", "beta", "sensitivities = [\"Sref\"]\n");
    let why = "no sensitivity to `Sref`: the lift coefficient at load_factor = 2.5 comes from it, \
               and a sensitivity holds that; leave it out";
    assert_eq!(marks(&slope), [(10, why.to_string())]);
    let modes = text("b737", "beta", "columns = [\"CL\", \"roll.re\"]\n");
    let why = "mode column `roll.re`: the modes are those of a steady flight, not of a pull-up at \
               load_factor = 2.5";
    assert_eq!(marks(&modes), [(10, why.to_string())]);
    // allegro has no run file, and test.avl's run case no speed.
    let [(2, why)] = &marks(&text("allegro", "beta", ""))[..] else {
        panic!("one mark on the line of `load_factor`");
    };
    let told = "`load_factor`: it takes the speed and the weight of a run case of a .run file, and \
                allegro.avl has none (";
    assert!(why.starts_with(told), "{why}");
    let [(2, why)] = &marks(&text("test", "beta", ""))[..] else {
        panic!("one mark on the line of `load_factor`");
    };
    assert!(
        why.ends_with("test.run has no velocity above zero"),
        "{why}"
    );

    let idle = "fast changes nothing here: at load_factor = 2.5 every point is trimmed exactly, \
                and the sweep asks for no sensitivities";
    let all = sweep_diagnostics_at(&text("b737", "beta", ""), Some(&beside));
    let told: Vec<&str> = all.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(told, [idle]);
    // The key as you type it, with its meaning.
    let typed = "[sweep]\nmodel = \"b737.avl\"\nload\n";
    let items = volar_lsp::sweep::sweep_key_completion(typed, Position::new(2, 4));
    let item = items.iter().find(|i| i.label == "load_factor").unwrap();
    let detail = item.detail.as_deref().unwrap();
    assert!(detail.contains("volar trim --load-factor"), "{detail}");
}

/// T3960: the form has the load factor and what the run case lacks for it, and
/// neither it nor completion offers the names that it sets or takes; the field's
/// change writes the key.
#[test]
fn the_form_has_the_load_factor() {
    let beside = volar_testdata::runs_dir().join("pull.sweep.toml");
    let text = |model: &str, load: &str| {
        format!(
            "[sweep]\nmodel = \"{model}.avl\"\n{load}\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n"
        )
    };
    let form = |model: &str, load: &str| sweep_form_at(&text(model, load), Some(&beside));
    let held = |f: &Value| -> Vec<(String, bool, bool)> {
        (f["held"].as_array().unwrap().iter())
            .map(|h| {
                let path = h["path"].as_str().unwrap().to_string();
                (path, h["swept"].is_string(), h["sensitivity"].is_string())
            })
            .collect()
    };
    let (none, on) = (form("b737", ""), form("b737", "load_factor = 2.5\n"));
    assert_eq!(none["sweep"]["load_factor"], Value::Null);
    assert_eq!(on["sweep"]["load_factor"], 2.5);
    for f in [&none, &on] {
        assert_eq!(f["load_factor_error"], Value::Null);
    }
    let own = held(&none);
    assert_eq!(own.len(), 5, "{own:?}");
    let more = held(&on);
    assert_eq!(more[..5], own);
    let more: Vec<(&str, bool, bool)> = (more[5..].iter())
        .map(|(p, swept, slope)| (p.as_str(), *swept, *slope))
        .collect();
    assert_eq!(
        more,
        [
            ("alpha", true, false),
            ("qc2V", true, false),
            ("CL", true, false),
            ("Sref", false, true),
            ("Cref", false, true),
        ]
    );
    assert!(
        on["used_lines"]
            .to_string()
            .contains("run case 1, load factor 2.5")
    );
    // Without a run file the load factor's own are left.
    let bare = form("allegro", "load_factor = 2\n");
    assert_eq!(held(&bare).len(), 5);
    let why = bare["load_factor_error"].as_str().unwrap();
    assert!(why.contains("allegro.avl has none ("), "{why}");
    let why = form("test", "load_factor = 2\n")["load_factor_error"].to_string();
    assert!(why.contains("has no velocity above zero"), "{why}");

    let offered = |load: &str, rest: &str| -> Vec<String> {
        let typed = format!("[sweep]\nmodel = \"b737.avl\"\n{load}\n{rest}");
        let last = typed.lines().last().unwrap().len() as u32;
        let at = Position::new(typed.lines().count() as u32 - 1, last);
        let items = volar_lsp::sweep::sweep_path_completion(&typed, Some(&beside), at);
        items.into_iter().map(|i| i.label).collect()
    };
    for (rest, gone) in [
        ("[[parameter]]\npath = \"", &["alpha", "qc2V", "CL"][..]),
        ("[output]\nsensitivities = [\"", &["Sref", "Cref"]),
        ("[[derived]]\npath = \"", &[]),
    ] {
        let mut all = offered("", rest);
        assert!(all.len() > 20 && gone.iter().all(|g| all.iter().any(|n| n == g)));
        all.retain(|n| !gone.contains(&n.as_str()));
        assert_eq!(offered("load_factor = 2.5", rest), all, "{rest}");
    }

    let change = |value: Value| {
        let change = json!({"op": "set", "table": "sweep", "key": "load_factor", "value": value});
        let change = serde_json::from_value(change).unwrap();
        volar_lsp::sweep_edit::apply(&text("b737", "load_factor = 2.5\n"), &change).unwrap()
    };
    assert_eq!(change(json!(3)), text("b737", "load_factor = 3\n"));
    assert_eq!(change(Value::Null), text("b737", ""));
}

/// T1758: the mass and run files volar sweep reads (named, or the model's
/// companions) and the run file's cases.
#[test]
fn the_form_names_the_files_used_and_the_run_cases() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/sweepfile");
    let here = data.join("s.sweep.toml");
    let text = std::fs::read_to_string(data.join("sweep.toml")).unwrap();
    let f = sweep_form_at(&text, Some(&here));
    assert_eq!(
        f["uses"],
        json!({"mass": null, "run": data.join("sub.run").display().to_string()})
    );
    assert_eq!(
        f["cases"],
        // T2346: with the variables a trim drives.
        json!([
            {"number": 1, "title": "direct", "trim": []},
            {"number": 2, "title": "trimmed", "trim": ["alpha", "elevator"]}
        ])
    );
    // Without a run key the model's companion sub.run is used.
    let companion = text.replace("run = \"sub.run\"\n", "");
    assert_ne!(companion, text);
    let f = sweep_form_at(&companion, Some(&here));
    assert_eq!(
        f["uses"]["run"],
        json!(data.join("sub.run").display().to_string())
    );
    assert_eq!(f["cases"].as_array().unwrap().len(), 2);
    // A run file that does not read: no cases (the named file's note says why).
    let missing = text.replace("sub.run", "nope.run");
    let f = sweep_form_at(&missing, Some(&here));
    assert_eq!(f["uses"]["run"], json!(null));
    assert_eq!(f["cases"], json!([]));
    assert_eq!(sweep_form(&text)["cases"], json!([]));
    assert_eq!(sweep_form(&text)["uses"], json!(null));
}

/// T1762: the starter sweep file the extension writes parses, with
/// 8 points (alpha -4 to 10 by 2).
#[test]
fn the_extensions_starter_sweep_parses() {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sweep/starter.sweep.toml"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    let s = volar_io::sweep::parse_sweep(&text).unwrap();
    assert_eq!(s.model, "vanilla.avl");
    assert_eq!(s.point_count(), Some(8));
    assert_eq!(s.columns, ["CL", "CD", "Cm"]);
    // T2834: its results go to a file of its name.
    assert_eq!(s.csv.as_deref(), Some("vanilla.csv"));
}

/// T2592: the trimmed drag polar New Sweep File writes for plane: ten
/// points over CL, without an error or warning beside plane's files.
#[test]
fn the_extensions_polar_sweep_parses() {
    let text = include_str!("sweep/polar.sweep.toml").replace("\r\n", "\n");
    let s = volar_io::sweep::parse_sweep(&text).unwrap();
    assert_eq!((s.model.as_str(), s.case), ("plane.avl", Some(1)));
    assert_eq!(s.parameters[0].path, "CL");
    assert_eq!(s.point_count(), Some(10));
    assert_eq!(s.columns, ["CL", "CD", "CDff", "e"]);
    assert_eq!(s.csv.as_deref(), Some("plane.csv"));
    let beside = volar_testdata::runs_dir().join("polar.sweep.toml");
    let d = volar_lsp::sweep::sweep_diagnostics_at(&text, Some(&beside));
    assert!(d.is_empty(), "{d:?}");
}

/// T1786: the rerun file the extension writes for the full form's two
/// failed points parses, with exactly those points (zip sampling) and the
/// form's other keys.
#[test]
fn the_extensions_rerun_sweep_parses() {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sweep/rerun.sweep.toml"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    let s = volar_io::sweep::parse_sweep(&text).unwrap();
    assert_eq!(s.points(), vec![vec![1.25, 0.6125], vec![7.5, 0.55]]);
    let full = volar_io::sweep::parse_sweep(FULL).unwrap();
    assert_eq!(
        (s.model, s.mass, s.run, s.case, s.max_points, s.fast),
        (
            full.model,
            full.mass,
            full.run,
            full.case,
            full.max_points,
            full.fast
        )
    );
    assert_eq!(s.columns, full.columns);
    assert_eq!(s.sensitivities, full.sensitivities);
    // T1913: the levels' category and class too.
    assert_eq!(s.hq, full.hq);
    assert!(s.hq.is_some());
    // T1603: and how the mode columns' system is built.
    assert_eq!(s.mode_system, full.mode_system);
    assert_eq!(s.sensitivity_control, full.sensitivity_control);
    assert_eq!(s.sensitivity_control.tol, Some(1e-5));
    assert_eq!(s.mode_system.lag.as_deref(), Some("along"));
    assert_eq!(s.derived.len(), 1);
    assert_eq!(s.csv.as_deref(), Some("out-failed.csv"));
}

/// T1771: `volar/sweepSummary` without the `volar` program: each reason
/// there is no summary, exact (the answer with the program is checked in
/// crates/volar-cli/tests/lsp_sweep_summary.rs).
#[test]
fn the_summary_request_says_why_there_is_none() {
    use volar_lsp::diagnostics::path_to_uri;
    use volar_lsp::run::NO_CLI;
    use volar_lsp::sweep::{SUMMARY_METHOD, sweep_summary};
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-sweep-summary-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("s.sweep.toml");
    let base = "[sweep]\nmodel = \"p.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 1]\n";
    let with_csv = format!("{base}\n[output]\ncsv = \"out.csv\"\n");
    let csv = dir.join("out.csv").to_string_lossy().into_owned();
    // Does not parse, no csv key, not written yet.
    assert_eq!(
        sweep_summary(None, "[sweep", &path),
        json!({"csv": null, "summary": null, "error": "the sweep file does not parse"})
    );
    assert_eq!(
        sweep_summary(None, base, &path),
        json!({"csv": null, "summary": null, "error": "the sweep file has no csv key: name a CSV file under Output"})
    );
    assert_eq!(
        sweep_summary(None, &with_csv, &path),
        json!({"csv": csv, "summary": null, "error": "out.csv is not written yet: run the sweep"})
    );
    // Written, but no program.
    std::fs::write(dir.join("out.csv"), "alpha,CL\n0,0.1\n").unwrap();
    assert_eq!(
        sweep_summary(None, &with_csv, &path),
        json!({"csv": csv, "summary": null, "error": NO_CLI})
    );
    // A program that can't start: its own message.
    let missing = dir.join("no-such-volar");
    let got = sweep_summary(Some(&missing), &with_csv, &path);
    assert_eq!(got["summary"], Value::Null);
    assert!(
        got["error"]
            .as_str()
            .unwrap()
            .starts_with(&format!("can't run {}: ", missing.display())),
        "{got}"
    );
    // Through the server: the open document at its path; other documents
    // and bad parameters as for the other requests.
    let uri = path_to_uri(&path).unwrap();
    let mut s = Server::new();
    s.set_cli(None);
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.as_str().parse().unwrap(),
                language_id: SWEEP_LANGUAGE.into(),
                version: 1,
                text: with_csv.clone(),
            },
        },
    ));
    s.take_outbox();
    let ask = |s: &mut Server, params: Value| {
        s.handle_request(Request::new(
            RequestId::from(10),
            SUMMARY_METHOD.to_string(),
            params,
        ))
        .response_result
    };
    // The server's path comes from the URI (on Windows "C:/.../dir\\out.csv",
    // separators mixed), so build the expected one the same way.
    let served_csv = volar_lsp::diagnostics::uri_to_path(&uri)
        .unwrap()
        .parent()
        .unwrap()
        .join("out.csv")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        ask(&mut s, json!({"textDocument": {"uri": uri.as_str()}})).unwrap(),
        json!({"csv": served_csv, "summary": null, "error": NO_CLI})
    );
    assert_eq!(
        ask(&mut s, json!({"textDocument": {"uri": URI}})).unwrap(),
        Value::Null
    );
    assert!(ask(&mut s, json!({})).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2306: hover on the `[sweep]` mass and run names.
#[test]
fn mass_and_run_file_hover() {
    use lsp_types::{HoverContents, Position};
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-mass-run-hover-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    for f in ["b737.avl", "b737.mass", "b737.run"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    // T2308: a missing mass or run file, in the diagnostic's words.
    let missing = "[sweep]\nmodel = \"b737.avl\"\nmass = \"no.mass\"\nrun = \"no.run\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let diagnostics =
        volar_lsp::sweep::sweep_diagnostics_at(missing, Some(&dir.join("s.sweep.toml")));
    for (line, what) in [(2u32, "mass file "), (3, "run file ")] {
        let got = match volar_lsp::sweep::sweep_hover_at(
            missing,
            Some(&dir.join("s.sweep.toml")),
            Position::new(line, 9),
        )
        .unwrap()
        .contents
        {
            HoverContents::Markup(m) => m.value,
            other => panic!("{other:?}"),
        };
        assert!(got.starts_with(what), "{got}");
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message == got && d.range.start.line == line),
            "{got}: {diagnostics:?}"
        );
    }
    std::fs::write(
        dir.join("bad.run"),
        "\n Run case  1:  x\n alpha -> alpha = \n",
    )
    .unwrap();
    let sweep = dir.join("s.sweep.toml");
    let value = |text: &str, line: u32, ch: u32| -> String {
        match volar_lsp::sweep::sweep_hover_at(text, Some(&sweep), Position::new(line, ch))
            .unwrap()
            .contents
        {
            HoverContents::Markup(m) => m.value,
            other => panic!("{other:?}"),
        }
    };
    let text = "[sweep]\nmodel = \"b737.avl\"\nmass = \"b737.mass\"\nrun = \"b737.run\"\n";
    assert_eq!(
        value(text, 2, 10),
        "b737.mass: Lunit = 0.3048 m, Munit = 0.4535 kg, Tunit = 1 s; 11 mass items."
    );
    assert_eq!(value(text, 3, 9), "b737.run: 1 run case (1: -unnamed-).");
    // Many cases, read in place beside the reference model.
    let in_runs = runs.join("s.sweep.toml");
    let bd = "[sweep]\nmodel = \"bd.avl\"\nrun = \"bd.run\"\n";
    let got = match volar_lsp::sweep::sweep_hover_at(bd, Some(&in_runs), Position::new(2, 9))
        .unwrap()
        .contents
    {
        HoverContents::Markup(m) => m.value,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        got,
        "bd.run: 7 run cases (1: 0 deg. bank; 2: 10 deg. bank; 3: 20 deg. bank; 4: 30 deg. bank; 5: 40 deg. bank; 6: 50 deg. bank; 7: 60 deg. bank)."
    );
    let no_model = "[sweep]\nrun = \"b737.run\"\n";
    assert_eq!(
        value(no_model, 1, 9),
        "b737.run: no model line above, so the control names are unknown"
    );
    let bad = "[sweep]\nmodel = \"b737.avl\"\nrun = \"bad.run\"\n";
    assert_eq!(
        value(bad, 2, 9),
        "bad.run:3: a blank value or run-case index; AVL 3.52 stops here"
    );
    let bad_model = "[sweep]\nmodel = \"nope.avl\"\nrun = \"b737.run\"\n";
    assert!(value(bad_model, 2, 9).starts_with("b737.run: the model nope.avl doesn't load: "));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T1788: `volar/sweepRerun` without the `volar` program: each refusal
/// before running, exact (the run itself is checked in
/// crates/volar-cli/tests/lsp_sweep_summary.rs).
#[test]
fn the_rerun_request_refuses_before_running() {
    use volar_lsp::run::NO_CLI;
    use volar_lsp::sweep::sweep_rerun;
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-sweep-rerun-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("s.sweep.toml");
    let base = "[sweep]\nmodel = \"p.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 1]\n";
    let with_csv = format!("{base}\n[output]\ncsv = \"out.csv\"\n");
    let csv = dir.join("out.csv").to_string_lossy().into_owned();
    let refused = |csv: Value, error: &str| json!({"csv": csv, "ok": false, "error": error, "before": null, "after": null, "stillFailed": null});
    assert_eq!(
        sweep_rerun(None, "[sweep", &path),
        refused(Value::Null, "the sweep file does not parse")
    );
    assert_eq!(
        sweep_rerun(None, base, &path),
        refused(
            Value::Null,
            "the sweep file has no csv key: name a CSV file under Output"
        )
    );
    assert_eq!(
        sweep_rerun(None, &with_csv, &path),
        refused(json!(csv), "save the sweep file first")
    );
    std::fs::write(&path, &with_csv).unwrap();
    assert_eq!(
        sweep_rerun(None, &with_csv, &path),
        refused(json!(csv), "out.csv is not written yet: run the sweep")
    );
    std::fs::write(dir.join("out.csv"), "alpha,CL,error\n0,,bad\n").unwrap();
    assert_eq!(
        sweep_rerun(None, &with_csv, &path),
        refused(json!(csv), NO_CLI)
    );
    // An edited, unsaved text is refused even with everything else there.
    assert_eq!(
        sweep_rerun(None, &with_csv.replace("[0, 1]", "[0, 2]"), &path),
        refused(json!(csv), "save the sweep file first")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T1791: the rerun counts from `volar sweep --rerun-failed`'s line.
#[test]
fn rerun_counts_read_the_programs_line() {
    use volar_lsp::sweep::rerun_counts;
    assert_eq!(
        rerun_counts(
            "volar sweep: 2 failed points run again: 2 solved, 0 still failed\nvolar sweep: 6 points: 6 solved, 0 failed\n"
        ),
        Some((2, 0))
    );
    assert_eq!(
        rerun_counts("volar sweep: 1 failed point run again: 0 solved, 1 still failed\n"),
        Some((1, 1))
    );
    assert_eq!(
        rerun_counts("volar sweep: 6 points: 6 solved, 0 failed\n"),
        None
    );
    assert_eq!(rerun_counts(""), None);
}

/// T1793: the rerun counts from `volar sweep --rerun-failed --json`.
#[test]
fn rerun_json_counts_read_the_programs_object() {
    use volar_lsp::sweep::rerun_json_counts;
    assert_eq!(
        rerun_json_counts("{\"rerun\":{\"before\":2,\"after\":1},\"summary\":{}}\n"),
        Some((2, 1))
    );
    assert_eq!(rerun_json_counts("{\"summary\":{}}"), None);
    assert_eq!(
        rerun_json_counts("{\"rerun\":{\"before\":-1,\"after\":0}}"),
        None
    );
    assert_eq!(rerun_json_counts("{\"rerun\":{\"before\":2}}"), None);
    assert_eq!(
        rerun_json_counts("volar sweep: 2 failed points run again: 2 solved, 0 still failed"),
        None
    );
    assert_eq!(rerun_json_counts(""), None);
}

/// T1794: the rows still failing after a rerun, from the JSON answer.
#[test]
fn rerun_json_rows_read_the_summary() {
    use volar_lsp::sweep::rerun_json_rows;
    assert_eq!(
        rerun_json_rows(
            "{\"rerun\":{\"before\":2,\"after\":2},\"summary\":{\"failed_rows\":[3,6]}}"
        ),
        Some(vec![3, 6])
    );
    assert_eq!(
        rerun_json_rows("{\"summary\":{\"failed_rows\":[]}}"),
        Some(vec![])
    );
    assert_eq!(
        rerun_json_rows("{\"summary\":{\"failed_rows\":[1,-2]}}"),
        None
    );
    assert_eq!(rerun_json_rows("{\"summary\":{}}"), None);
    assert_eq!(rerun_json_rows(""), None);
}

/// T1892: with the sweep file's path, the points answer also counts the
/// geometries and design sets as `volar sweep --dry-run --json` does
/// (`volar_aero::sweep::dry_run_groups`), and leaves them out when the
/// model does not parse; the request answers with the document's path.
#[test]
fn the_points_answer_counts_geometries_and_design_sets() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-groups-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/sweepfile");
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(
        volar_testdata::runs_dir().join("testdes.avl"),
        dir.join("testdes.avl"),
    )
    .unwrap();
    let sref = "[sweep]\nmodel = \"sub.avl\"\ncase = 1\n\
                [[parameter]]\npath = \"Sref\"\nvalues = [10, 12, 10]\n\
                [[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n";
    let des = "[sweep]\nmodel = \"testdes.avl\"\ncase = 1\n\
               [[parameter]]\npath = \"Des1\"\nvalues = [0, 1]\n\
               [[parameter]]\npath = \"Des2\"\nvalues = [0, 1, 2]\n";
    let alpha = "[sweep]\nmodel = \"nope.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n";
    let at = dir.join("s.sweep.toml");
    for (text, want) in [(sref, (2, 1)), (des, (1, 6)), (alpha, (1, 1))] {
        let got = volar_lsp::sweep::sweep_points_at(text, Some(&at));
        assert_eq!(
            (got["geometries"].clone(), got["design_sets"].clone()),
            (json!(want.0), json!(want.1)),
            "{text}"
        );
        // The rest is the plain answer.
        let mut plain = got.clone();
        plain.as_object_mut().unwrap().remove("geometries");
        plain.as_object_mut().unwrap().remove("design_sets");
        assert_eq!(plain, sweep_points(text));
        // The CLI's library gives the same counts.
        let sweep = volar_io::sweep::parse_sweep(text).unwrap();
        if let Some(g) = volar_aero::sweep::dry_run_groups(&sweep, &dir.join(&sweep.model)) {
            assert_eq!((g.geometries, g.design_sets), want, "{text}");
        }
    }
    // A model that does not parse, and no path: no counts.
    std::fs::write(dir.join("sub.avl"), "not an avl file\n").unwrap();
    assert_eq!(
        volar_lsp::sweep::sweep_points_at(sref, Some(&at)),
        sweep_points(sref)
    );
    assert!(sweep_points(sref).get("geometries").is_none());
    // The request passes the document's path.
    std::fs::copy(data.join("sub.avl"), dir.join("sub.avl")).unwrap();
    let mut s = Server::new();
    let uri = file_uri(&at);
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.parse().unwrap(),
                language_id: SWEEP_LANGUAGE.into(),
                version: 1,
                text: sref.into(),
            },
        },
    ));
    let got = s
        .handle_request(Request::new(
            RequestId::from(8),
            POINTS_METHOD.to_string(),
            json!({"textDocument": {"uri": uri}}),
        ))
        .response_result
        .unwrap();
    assert_eq!(got["geometries"], json!(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `file:` URI for a local path (as tests/diagnostics.rs builds them).
fn file_uri(path: &std::path::Path) -> String {
    let s = path.to_str().unwrap().replace('\\', "/");
    let mut enc = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                enc.push(b as char);
            }
            _ => enc.push_str(&format!("%{b:02X}")),
        }
    }
    let lead = if enc.starts_with('/') { "" } else { "/" };
    format!("file://{lead}{enc}")
}

/// T2208: a Mach parameter value the solve refuses is a warning on the
/// parameter's line, naming its points; the message is volar_aero's.
#[test]
fn supersonic_mach_values_are_warned() {
    use lsp_types::DiagnosticSeverity;
    use volar_lsp::sweep::{mach_message, mach_warnings};
    for m in [1.2, -0.1, 1.0, f64::NAN] {
        assert_eq!(
            mach_message(m),
            volar_aero::mach::prandtl_glauert(m)
                .unwrap_err()
                .to_string()
        );
    }
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n\
                [[parameter]]\npath = \"Mach\"\nvalues = [0.5, 1.2, -0.1]\n";
    let s = volar_io::sweep::parse_sweep(text).unwrap();
    // Factorial: alpha 0 then 2, Mach fastest; the parameter's line is 8.
    assert_eq!(
        mach_warnings(&s),
        vec![
            (8, format!("{} (points 2, 5)", mach_message(1.2))),
            (8, format!("{} (points 3, 6)", mach_message(-0.1))),
        ]
    );
    let d = sweep_diagnostics(text);
    let warned: Vec<_> = d
        .iter()
        .filter(|x| x.severity == Some(DiagnosticSeverity::WARNING))
        .map(|x| (x.range.start.line, x.message.clone()))
        .collect();
    assert_eq!(
        warned,
        vec![
            (7, format!("{} (points 2, 5)", mach_message(1.2))),
            (7, format!("{} (points 3, 6)", mach_message(-0.1))),
        ]
    );
    // One point: "point".
    let one = text
        .replace("[0.5, 1.2, -0.1]", "[1.5]")
        .replace("[0, 2]", "[0]");
    let s = volar_io::sweep::parse_sweep(&one).unwrap();
    assert_eq!(
        mach_warnings(&s),
        vec![(8, format!("{} (point 1)", mach_message(1.5)))]
    );
    // Subsonic values: none.
    let fine = text.replace("[0.5, 1.2, -0.1]", "[0, 0.5, 0.99]");
    assert!(mach_warnings(&volar_io::sweep::parse_sweep(&fine).unwrap()).is_empty());
}

/// T2209: the form's answer lists the Mach warnings of T2208.
#[test]
fn the_form_lists_mach_warnings() {
    let text =
        "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5, 1.2]\n";
    let v = volar_lsp::sweep::sweep_form(text);
    assert_eq!(
        v["mach_warnings"],
        json!([{"line": 4, "message": format!("{} (point 2)", volar_lsp::sweep::mach_message(1.2))}])
    );
}

/// T2219: past ten points a Mach warning lists the first ten and how many
/// more.
#[test]
fn long_mach_warnings_are_capped() {
    use volar_lsp::sweep::{mach_message, mach_warnings};
    let alphas: Vec<String> = (0..12).map(|a| a.to_string()).collect();
    let text = format!(
        "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [1.2, 0.5]\n\n\
         [[parameter]]\npath = \"alpha\"\nvalues = [{}]\n",
        alphas.join(", ")
    );
    let s = volar_io::sweep::parse_sweep(&text).unwrap();
    assert_eq!(
        mach_warnings(&s),
        vec![(
            4,
            format!(
                "{} (points 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more)",
                mach_message(1.2)
            )
        )]
    );
    // Exactly ten: no "more".
    let ten = text.replace(&alphas.join(", "), &alphas[..10].join(", "));
    let s = volar_io::sweep::parse_sweep(&ten).unwrap();
    assert_eq!(
        mach_warnings(&s),
        vec![(
            4,
            format!(
                "{} (points 1, 2, 3, 4, 5, 6, 7, 8, 9, 10)",
                mach_message(1.2)
            )
        )]
    );
}

/// T2220: a list with refused Mach values offers to remove them; bounds,
/// a list of only refused values and a clean list offer nothing.
#[test]
fn refused_mach_values_have_a_quick_fix() {
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    let text =
        "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5, 1.2, -0.1]\n";
    let fixes = volar_lsp::sweep::sweep_fixes(text, &uri, None, 0, 20);
    assert_eq!(fixes.len(), 1, "{fixes:?}");
    let a = &fixes[0];
    assert_eq!(a.title, "Remove the Mach values outside 0 <= Mach < 1");
    assert_eq!(a.kind, Some(lsp_types::CodeActionKind::QUICKFIX));
    let edits = &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri];
    assert_eq!(edits.len(), 1);
    let e = &edits[0];
    assert_eq!(
        (
            e.range.start.line,
            e.range.start.character,
            e.range.end.line,
            e.range.end.character
        ),
        (5, 10, 5, 24)
    );
    assert_eq!(e.new_text, "0.5");
    // Applied, the file has no Mach warning left.
    let fixed = text.replace("0.5, 1.2, -0.1", &e.new_text);
    assert!(
        volar_lsp::sweep::mach_warnings(&volar_io::sweep::parse_sweep(&fixed).unwrap()).is_empty()
    );
    // It names the published warnings on the parameter's line.
    let named = a.diagnostics.as_ref().unwrap();
    assert_eq!(named.len(), 2);
    assert!(named.iter().all(|d| d.range.start.line == 3));
    // Out of range: nothing.
    assert!(volar_lsp::sweep::sweep_fixes(text, &uri, None, 0, 4).is_empty());
    for other in [
        "values = [1.2, 2]",
        "values = [0, 0.5]",
        "start = 0.5\nstop = 1.5\ncount = 3",
    ] {
        let t = text.replace("values = [0.5, 1.2, -0.1]", other);
        assert!(
            volar_lsp::sweep::sweep_fixes(&t, &uri, None, 0, 20).is_empty(),
            "{other}"
        );
    }
}

/// T2235: hover on a Mach parameter's values line names the subsonic range
/// and the list's values outside it; nothing on other lines, for start/stop
/// values or another parameter.
#[test]
fn mach_values_hover() {
    use lsp_types::{HoverContents, Position};
    let text_of = |h: lsp_types::Hover| match h.contents {
        HoverContents::Markup(m) => (m.value, h.range.unwrap()),
        other => panic!("{other:?}"),
    };
    let head =
        "**Mach**: the Prandtl-Glauert correction takes the subsonic range 0 <= Mach < 1.\n\n";
    let file = |values: &str| {
        format!(
            "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n\
             [[parameter]]\npath = \"Mach\"\n{values}\n"
        )
    };
    let text = file("values = [0.5, 1.2]");
    let (value, range) =
        text_of(volar_lsp::sweep::sweep_value_hover(&text, Position::new(9, 3)).unwrap());
    assert_eq!(
        value,
        format!("{head}Outside it (the solve refuses these points): 1.2.")
    );
    assert_eq!(
        (range.start, range.end),
        (Position::new(9, 0), Position::new(9, 19))
    );
    let text = file("values = [0.5, 1.2, -0.1, 1, 0]");
    let (value, _) =
        text_of(volar_lsp::sweep::sweep_value_hover(&text, Position::new(9, 0)).unwrap());
    assert_eq!(
        value,
        format!("{head}Outside it (the solve refuses these points): 1.2, -0.1, 1.")
    );
    let text = file("values = [0, 0.3, 0.95]");
    let (value, _) =
        text_of(volar_lsp::sweep::sweep_value_hover(&text, Position::new(9, 5)).unwrap());
    assert_eq!(
        value,
        format!("{head}Every value of this list is inside it.")
    );
    // Other lines: the path line, the header.
    for line in [8, 7, 0] {
        assert!(
            volar_lsp::sweep::sweep_value_hover(&text, Position::new(line, 0)).is_none(),
            "{line}"
        );
    }
    // T2269: a start/stop range, on its start line only.
    let text = file("start = 0.2\nstop = 1.4\nstep = 0.4");
    let (value, range) =
        text_of(volar_lsp::sweep::sweep_value_hover(&text, Position::new(9, 0)).unwrap());
    assert_eq!(
        value,
        format!("{head}Outside it (the solve refuses these points): 1, 1.4000000000000001.")
    );
    assert_eq!(
        (range.start, range.end),
        (Position::new(9, 0), Position::new(9, 11))
    );
    for line in [10, 11] {
        assert!(volar_lsp::sweep::sweep_value_hover(&text, Position::new(line, 0)).is_none());
    }
    let text = file("start = 0\nstop = 0.9\ncount = 4");
    let (value, _) =
        text_of(volar_lsp::sweep::sweep_value_hover(&text, Position::new(9, 3)).unwrap());
    assert_eq!(
        value,
        format!("{head}Every value of this range is inside it.")
    );
    // More than ten outside: the first ten and how many more.
    let text = file("start = 1\nstop = 2.4\ncount = 15");
    let (value, _) =
        text_of(volar_lsp::sweep::sweep_value_hover(&text, Position::new(9, 0)).unwrap());
    let ten: Vec<String> = (0..10)
        .map(|i| (1.0 + 1.4 * f64::from(i) / 14.0).to_string())
        .collect();
    assert_eq!(
        value,
        format!(
            "{head}Outside it (the solve refuses these points): {} and 5 more.",
            ten.join(", ")
        )
    );
    // A file that doesn't parse: none.
    assert!(
        volar_lsp::sweep::sweep_value_hover("[sweep\nvalues = [2]", Position::new(1, 0)).is_none()
    );
}

/// T2270: hover on an alpha or beta parameter's values line: the unit and
/// the smallest and largest value; not on other parameters.
#[test]
fn angle_values_hover() {
    use lsp_types::{HoverContents, Position};
    let value_at = |text: &str, line: u32| {
        volar_lsp::sweep::sweep_value_hover(text, Position::new(line, 1)).map(|h| {
            match h.contents {
                HoverContents::Markup(m) => m.value,
                other => panic!("{other:?}"),
            }
        })
    };
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [2, -4, 10.5]\n\n\
                [[parameter]]\npath = \"beta\"\nstart = -5\nstop = 5\ncount = 3\n\n\
                [[parameter]]\npath = \"CDo\"\nvalues = [0.01]\n";
    assert_eq!(
        value_at(text, 5).unwrap(),
        "**alpha**: the angle of attack, in degrees.\n\nThis list: -4 to 10.5 (3 values)."
    );
    assert_eq!(
        value_at(text, 9).unwrap(),
        "**beta**: the sideslip angle, in degrees.\n\nThis range: -5 to 5 (3 values)."
    );
    assert_eq!(
        value_at(text, 15).unwrap(),
        "**CDo**: the baseline drag coefficient added to CD, as the run case's CDo.\n\nThis list: 0.01 to 0.01 (1 value)."
    );
    for line in [4, 8, 10, 11, 14] {
        assert!(value_at(text, line).is_none(), "{line}");
    }
    let one = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n";
    assert_eq!(
        value_at(one, 5).unwrap(),
        "**beta**: the sideslip angle, in degrees.\n\nThis list: 0 to 0 (1 value)."
    );
}

/// T2271: hover on a rate parameter's values line: the rate's meaning and
/// the smallest and largest value.
#[test]
fn rate_values_hover() {
    use lsp_types::{HoverContents, Position};
    for (path, meaning) in [
        ("pb2V", "the nondimensional roll rate p b/2V"),
        ("qc2V", "the nondimensional pitch rate q c/2V"),
        ("rb2V", "the nondimensional yaw rate r b/2V"),
    ] {
        let text = format!(
            "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"{path}\"\nvalues = [0.05, -0.1, 0]\n"
        );
        let h = volar_lsp::sweep::sweep_value_hover(&text, Position::new(5, 0)).unwrap();
        let HoverContents::Markup(m) = h.contents else {
            panic!()
        };
        assert_eq!(
            m.value,
            format!("**{path}**: {meaning}.\n\nThis list: -0.1 to 0.05 (3 values).")
        );
        assert!(volar_lsp::sweep::sweep_value_hover(&text, Position::new(4, 0)).is_none());
    }
}

/// T3241: the center of gravity's three names, by hand on the values line.
#[test]
fn center_of_gravity_hover() {
    let side = |name: &str| {
        let text = format!(
            "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"{name}\"\nvalues = [3.2, 3.6]\n"
        );
        let h = volar_lsp::sweep::sweep_value_hover(&text, lsp_types::Position::new(5, 0)).unwrap();
        let lsp_types::HoverContents::Markup(m) = h.contents else {
            panic!()
        };
        m.value
    };
    for (name, to) in [("X_cg", "aft"), ("Y_cg", "to the right"), ("Z_cg", "up")] {
        assert_eq!(
            side(name),
            format!(
                "**{name}**: the center of gravity's place {to}, which is also the moment reference \
                 point, in the model file's length unit.\n\nThis list: 3.2 to 3.6 (2 values)."
            )
        );
    }
}

/// T2273: a negative CDo is named.
#[test]
fn negative_cdo_hover() {
    use lsp_types::{HoverContents, Position};
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"CDo\"\nvalues = [0.02, -0.005]\n\n\
                [[parameter]]\npath = \"Mach\"\nvalues = [0.1]\n";
    let h = volar_lsp::sweep::sweep_value_hover(text, Position::new(5, 0)).unwrap();
    let HoverContents::Markup(m) = h.contents else {
        panic!()
    };
    assert_eq!(
        m.value,
        "**CDo**: the baseline drag coefficient added to CD, as the run case's CDo.\n\n\
         This list: -0.005 to 0.02 (2 values). A negative CDo lowers CD."
    );
}

/// T2274: hover on a control parameter's values line, when the model beside
/// the sweep file names it; not without the model or for other names.
#[test]
fn control_values_hover() {
    use lsp_types::{HoverContents, Position};
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-control-hover-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::workspace_root().join("reference/avl-3.52/runs/plane.avl"),
        dir.join("plane.avl"),
    )
    .unwrap();
    let sweep = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"elevator\"\nvalues = [-5, 0, 5]\n\n\
                [[parameter]]\npath = \"flap\"\nvalues = [1]\n";
    let value_at = |path: Option<&std::path::Path>, line: u32| {
        volar_lsp::sweep::sweep_value_hover_at(text, path, Position::new(line, 0)).map(|h| match h
            .contents
        {
            HoverContents::Markup(m) => m.value,
            other => panic!("{other:?}"),
        })
    };
    assert_eq!(
        value_at(Some(&sweep), 5).unwrap(),
        "**elevator**: a control deflection of the model, in degrees.\n\nThis list: -5 to 5 (3 values)."
    );
    // `flap` is not a control of plane.avl; no model, no control hover.
    assert!(value_at(Some(&sweep), 9).is_none());
    assert!(value_at(None, 5).is_none());
    assert!(value_at(Some(&dir.join("elsewhere").join("s.sweep.toml")), 5).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2275: hover on a design-variable parameter's values line.
#[test]
fn design_values_hover() {
    use lsp_types::{HoverContents, Position};
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-design-hover-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::workspace_root().join("reference/avl-3.52/runs/testdes.avl"),
        dir.join("testdes.avl"),
    )
    .unwrap();
    let sweep = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"testdes.avl\"\n\n[[parameter]]\npath = \"Des2\"\nstart = 0\nstop = 2\ncount = 5\n";
    let h =
        volar_lsp::sweep::sweep_value_hover_at(text, Some(&sweep), Position::new(5, 0)).unwrap();
    let HoverContents::Markup(m) = h.contents else {
        panic!()
    };
    assert_eq!(
        m.value,
        "**Des2**: a design variable of the model: its sections' incidence change (times each DESIGN \
         line's weight), in degrees.\n\nThis range: 0 to 2 (5 values)."
    );
    assert!(volar_lsp::sweep::sweep_value_hover_at(text, None, Position::new(5, 0)).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2277: hover on a model-path parameter's values line gives the model's
/// own value; a path the model lacks gets none.
#[test]
fn model_path_values_hover() {
    use lsp_types::{HoverContents, Position};
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-path-hover-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let avl = volar_testdata::workspace_root().join("reference/avl-3.52/runs/plane.avl");
    std::fs::copy(&avl, dir.join("plane.avl")).unwrap();
    let file = volar_io::avl::parse_avl(&std::fs::read_to_string(&avl).unwrap()).unwrap();
    let sweep = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"Sref\"\nvalues = [10, 12]\n\n\
                [[parameter]]\npath = \"Wing.angel\"\nvalues = [1]\n";
    let h =
        volar_lsp::sweep::sweep_value_hover_at(text, Some(&sweep), Position::new(5, 0)).unwrap();
    let HoverContents::Markup(m) = h.contents else {
        panic!()
    };
    let sref = volar_io::avl::model_value(&file, "Sref").unwrap();
    assert_eq!(sref, 12.0, "plane.avl's Sref line");
    assert_eq!(
        m.value,
        format!(
            "**Sref**: the reference area (Sref), {sref} in the model file.\n\nThis list: 10 to 12 (2 values)."
        )
    );
    assert!(
        volar_lsp::sweep::sweep_value_hover_at(text, Some(&sweep), Position::new(9, 0)).is_none()
    );
    assert!(volar_lsp::sweep::sweep_value_hover_at(text, None, Position::new(5, 0)).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2589: a parameter's completion offers the trim targets the base run
/// case uses, also while the file doesn't parse, and hovering a target's
/// values says what it sets.
#[test]
fn target_completion_and_hover() {
    use lsp_types::{HoverContents, Position};
    let here = volar_testdata::runs_dir().join("s.sweep.toml");
    let names = volar_io::sweep::TARGET_NAMES.map(|(n, _)| n);
    let offered = |text: &str, line: u32, ch: u32| -> Vec<(String, String)> {
        volar_lsp::sweep::sweep_path_completion(text, Some(&here), Position::new(line, ch))
            .into_iter()
            .filter(|i| names.contains(&i.label.as_str()))
            .map(|i| (i.label, i.detail.unwrap()))
            .collect()
    };
    let words = |n: &str| match n {
        "CL" => "the lift coefficient the base run case trims to",
        "CY" => "the side-force coefficient the base run case trims to",
        "Cl" => {
            "the rolling-moment coefficient the base run case trims to, with the sign AVL prints"
        }
        "Cm" => "the pitching-moment coefficient the base run case trims to",
        _ => "the yawing-moment coefficient the base run case trims to, with the sign AVL prints",
    };
    let with = |l: &[&str]| -> Vec<(String, String)> {
        l.iter()
            .map(|n| ((*n).to_string(), words(n).to_string()))
            .collect()
    };
    // Half typed.
    let half = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"C\n";
    assert_eq!(offered(half, 4, 9), with(&["CL", "Cl", "Cm", "Cn"]));
    // Beside a parameter that sets the elevator, Cm is of no use; the line
    // typed on does not count.
    let two = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"elevator\"\nvalues = [1]\n\n[[parameter]]\npath = \"alpha\"\n";
    assert_eq!(offered(two, 8, 9), with(&["CL", "Cl", "Cn"]));
    assert_eq!(offered(two, 4, 9), with(&["Cl", "Cm", "Cn"]));
    // The case and run file the `[sweep]` table names; none without trims.
    let square = half.replace("plane.avl", "square.avl");
    assert_eq!(offered(&square, 4, 9), []);
    let run = square.replace("\n\n", "\nrun = \"w.run\"\n\n");
    assert_eq!(offered(&run, 5, 9), with(&["CL"]));
    let missing = half.replace("\n\n", "\ncase = 99\n\n");
    assert_eq!(offered(&missing, 5, 9), []);
    // Never as a derived path.
    let derived = half.replace("[[parameter]]", "[[derived]]");
    assert_eq!(offered(&derived, 4, 9), []);

    let hover = |text: &str, line: u32| {
        volar_lsp::sweep::sweep_value_hover_at(text, Some(&here), Position::new(line, 0)).map(|h| {
            match h.contents {
                HoverContents::Markup(m) => m.value,
                _ => panic!(),
            }
        })
    };
    for n in ["CL", "Cl", "Cm", "Cn"] {
        let text = half.replace("\"C", &format!("\"{n}\"")) + "values = [0.3, -0.5]\n";
        assert_eq!(
            hover(&text, 5),
            Some(format!(
                "**{n}**: {}.\n\nThis list: -0.5 to 0.3 (2 values).",
                words(n)
            ))
        );
        // A base case that trims nothing to it: the diagnostic says so.
        assert_eq!(hover(&text.replace("plane", "square"), 5), None);
    }
}

/// T2280: completion inside a `path = "..."` value lists every name a
/// parameter may set, with what it sets; nothing outside the quotes.
#[test]
fn path_completion() {
    use lsp_types::Position;
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-path-completion-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let avl_path = volar_testdata::workspace_root().join("reference/avl-3.52/runs/plane.avl");
    std::fs::copy(&avl_path, dir.join("plane.avl")).unwrap();
    let avl = volar_io::avl::parse_avl(&std::fs::read_to_string(&avl_path).unwrap()).unwrap();
    let sweep = dir.join("s.sweep.toml");
    // Half typed: the file doesn't parse, the model line is enough.
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"al\n";
    let items = volar_lsp::sweep::sweep_path_completion(text, Some(&sweep), Position::new(4, 10));
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    let mut want: Vec<String> = volar_lsp::sweep::RUN_CASE_NAMES
        .iter()
        .map(|n| (*n).to_string())
        .collect();
    want.extend(["aileron", "elevator", "rudder"].map(String::from));
    for p in volar_io::avl::model_paths(&avl) {
        if !want.contains(&p) {
            want.push(p);
        }
    }
    assert_eq!(labels, want);
    let detail = |label: &str| {
        items
            .iter()
            .find(|i| i.label == label)
            .unwrap()
            .detail
            .clone()
            .unwrap()
    };
    assert_eq!(detail("alpha"), "the angle of attack, in degrees");
    assert_eq!(detail("Mach"), "the run case's Mach number (0 <= Mach < 1)");
    assert_eq!(
        detail("elevator"),
        "a control deflection of the model, in degrees"
    );
    assert_eq!(detail("Sref"), "the reference area (Sref)");
    let ainc = want.iter().find(|p| p.ends_with(".section1.ainc")).unwrap();
    assert_eq!(
        detail(ainc),
        "the section's incidence angle, in degrees (Ainc)"
    );
    // Without the model: the run-case names only.
    let alone = volar_lsp::sweep::sweep_path_completion(text, None, Position::new(4, 10));
    assert_eq!(alone.len(), volar_lsp::sweep::RUN_CASE_NAMES.len());
    // Outside the quotes or on another key: nothing.
    for (line, ch) in [(4, 6), (1, 10), (3, 5)] {
        assert!(
            volar_lsp::sweep::sweep_path_completion(text, Some(&sweep), Position::new(line, ch))
                .is_empty(),
            "{line}:{ch}"
        );
    }
    let closed = "[[parameter]]\npath = \"alpha\" \n";
    assert!(volar_lsp::sweep::sweep_path_completion(closed, None, Position::new(1, 15)).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2282: in a `[[derived]]` table the path completion offers the model
/// paths only.
#[test]
fn derived_path_completion() {
    use lsp_types::Position;
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-derived-completion-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let avl_path = volar_testdata::workspace_root().join("reference/avl-3.52/runs/plane.avl");
    std::fs::copy(&avl_path, dir.join("plane.avl")).unwrap();
    let avl = volar_io::avl::parse_avl(&std::fs::read_to_string(&avl_path).unwrap()).unwrap();
    let sweep = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
                [[derived]]\npath = \"\nexpr = \"2\"\n";
    let items = volar_lsp::sweep::sweep_path_completion(text, Some(&sweep), Position::new(8, 8));
    let labels: Vec<String> = items.iter().map(|i| i.label.clone()).collect();
    assert_eq!(labels, volar_io::avl::model_paths(&avl));
    assert!(!labels.iter().any(|l| l == "alpha" || l == "elevator"));
    // The parameter table above still gets every name.
    let above = volar_lsp::sweep::sweep_path_completion(text, Some(&sweep), Position::new(4, 8));
    assert!(above.iter().any(|i| i.label == "alpha"));
    assert!(above.iter().any(|i| i.label == "elevator"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2283: inside an open quote of `[output]`'s `sensitivities = [...]`, the
/// model paths; not after a closed item or outside `[output]`.
#[test]
fn sensitivity_completion() {
    use lsp_types::Position;
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-sens-completion-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let avl_path = volar_testdata::workspace_root().join("reference/avl-3.52/runs/plane.avl");
    std::fs::copy(&avl_path, dir.join("plane.avl")).unwrap();
    let avl = volar_io::avl::parse_avl(&std::fs::read_to_string(&avl_path).unwrap()).unwrap();
    let sweep = dir.join("s.sweep.toml");
    let head =
        "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n";
    let text = format!("{head}[output]\nsensitivities = [\"Sref\", \"W\n");
    let line = "sensitivities = [\"Sref\", \"W";
    let at = |ch: usize| Position::new(8, ch as u32);
    let labels = |ch: usize| -> Vec<String> {
        volar_lsp::sweep::sweep_path_completion(&text, Some(&sweep), at(ch))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    assert_eq!(labels(line.len()), volar_io::avl::model_paths(&avl));
    // Inside the first item's quote too; not after it closes, nor before `[`.
    assert_eq!(
        labels(line.find("Sref").unwrap() + 2),
        volar_io::avl::model_paths(&avl)
    );
    assert!(labels(line.find(", ").unwrap() + 1).is_empty());
    assert!(labels(10).is_empty());
    // Outside an [output] table: nothing.
    let other = format!("{head}[sweep2]\nsensitivities = [\"W\n");
    assert!(
        volar_lsp::sweep::sweep_path_completion(&other, Some(&sweep), Position::new(8, 19))
            .is_empty()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2284: inside an open quote of `[output]`'s `columns = [...]`, every
/// known column with its meaning.
#[test]
fn column_completion() {
    use lsp_types::Position;
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[output]\ncolumns = [\"CL\", \"dutch\n";
    let line = "columns = [\"CL\", \"dutch";
    let items =
        volar_lsp::sweep::sweep_path_completion(text, None, Position::new(4, line.len() as u32));
    let labels: Vec<String> = items.iter().map(|i| i.label.clone()).collect();
    assert_eq!(labels, volar_lsp::sweep::column_names());
    let detail = |l: &str| {
        items
            .iter()
            .find(|i| i.label == l)
            .unwrap()
            .detail
            .clone()
            .unwrap()
    };
    assert_eq!(detail("CL"), "the lift coefficient");
    assert_eq!(detail("Cma"), "dCm/dalpha, per radian");
    // T3373: what the two numbers are where the mode is two real roots, on
    // the short period and the Dutch roll alone.
    let pair = " (of two real roots, the two as one motion's; NaN when one of them grows)";
    for mode in ["short_period", "phugoid", "dutch_roll", "roll", "spiral"] {
        let words = mode.replace('_', " ");
        let pair = match mode {
            "short_period" | "dutch_roll" => pair,
            _ => "",
        };
        let of = |q: &str| detail(&format!("{mode}.{q}"));
        assert_eq!(of("zeta"), format!("the {words} damping ratio{pair}"));
        assert_eq!(
            of("wn"),
            format!("the {words} natural frequency, rad/s{pair}")
        );
        assert_eq!(of("re"), format!("the {words} eigenvalue's real part, 1/s"));
        assert_eq!(
            of("cond"),
            format!("the {words} eigenvalue's condition number")
        );
    }
    assert_eq!(
        detail("sp_level"),
        "the short period's MIL-F-8785C level (needs `hq_category` and `hq_class`)"
    );
    // Every column has a meaning.
    for c in volar_lsp::sweep::column_names() {
        assert!(!volar_lsp::sweep::column_meaning(&c).is_empty(), "{c}");
    }
    assert_eq!(volar_lsp::sweep::column_meaning("nope"), "");
    // After the item closes: nothing.
    assert!(volar_lsp::sweep::sweep_path_completion(text, None, Position::new(4, 16)).is_empty());
}

/// T2285: hover on an `[output]` columns item gives the column's meaning.
#[test]
fn column_item_hover() {
    use lsp_types::{HoverContents, Position};
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"CL\", \"dutch_roll.zeta\", \"nope\"]\n";
    let line = "columns = [\"CL\", \"dutch_roll.zeta\", \"nope\"]";
    let hover = |ch: usize| {
        volar_lsp::sweep::sweep_value_hover(text, Position::new(8, ch as u32)).map(|h| {
            let HoverContents::Markup(m) = h.contents else {
                panic!()
            };
            let r = h.range.unwrap();
            (m.value, r.start.character, r.end.character)
        })
    };
    let cl = line.find("CL").unwrap();
    assert_eq!(
        hover(cl),
        Some((
            "**CL**: the lift coefficient.".to_string(),
            cl as u32,
            cl as u32 + 2
        ))
    );
    let dz = line.find("dutch").unwrap();
    assert_eq!(
        hover(dz + 5).unwrap().0,
        "**dutch_roll.zeta**: the dutch roll damping ratio (of two real roots, the two as one \
         motion's; NaN when one of them grows)."
    );
    // An unknown column, the gap between items, the key: nothing.
    assert!(hover(line.find("nope").unwrap() + 1).is_none());
    assert!(hover(cl + 3).is_none());
    assert!(hover(2).is_none());
    // The same line outside [output]: nothing.
    let other = text.replace("[output]", "[other]");
    assert!(volar_lsp::sweep::sweep_value_hover(&other, Position::new(8, cl as u32)).is_none());
}

/// T2287: key completion at the start of a line: the table's keys the
/// parser accepts and the table doesn't hold yet, each with a detail.
#[test]
fn key_completion() {
    use lsp_types::Position;
    use volar_io::sweep::{DERIVED_KEYS, OUTPUT_KEYS, PARAMETER_KEYS, SWEEP_KEYS};
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nst\n\n[[derived]]\n\n[output]\n\n[nope]\n\n";
    let labels = |line: u32, ch: u32| -> Vec<String> {
        volar_lsp::sweep::sweep_key_completion(text, Position::new(line, ch))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    let without = |keys: &[&str], held: &[&str]| -> Vec<String> {
        keys.iter()
            .filter(|k| !held.contains(k))
            .map(|k| (*k).to_string())
            .collect()
    };
    assert_eq!(labels(2, 0), without(&SWEEP_KEYS, &["model"]));
    assert_eq!(labels(5, 2), without(&PARAMETER_KEYS, &["path"]));
    assert_eq!(labels(8, 0), without(&DERIVED_KEYS, &[]));
    assert_eq!(labels(10, 0), without(&OUTPUT_KEYS, &[]));
    // An unknown table, a header line, a line with `=`, before any table.
    assert!(labels(12, 0).is_empty());
    assert!(labels(3, 3).is_empty());
    assert!(labels(4, 9).is_empty());
    assert!(volar_lsp::sweep::sweep_key_completion("\nmo", Position::new(1, 2)).is_empty());
    // Every accepted key has a detail, and the insert text adds ` = `.
    for (table, keys) in [
        ("[sweep]", &SWEEP_KEYS[..]),
        ("[[parameter]]", &PARAMETER_KEYS[..]),
        ("[[derived]]", &DERIVED_KEYS[..]),
        ("[output]", &OUTPUT_KEYS[..]),
    ] {
        for k in keys {
            assert!(
                !volar_lsp::sweep::key_detail(table, k).is_empty(),
                "{table} {k}"
            );
        }
    }
    let item = volar_lsp::sweep::sweep_key_completion(text, Position::new(5, 2)).remove(0);
    assert_eq!(item.insert_text.as_deref(), Some("values = "));
    assert_eq!(item.detail.as_deref(), Some("an explicit list of values"));
    assert_eq!(
        volar_lsp::sweep::key_detail("[[derived]]", "path"),
        "the model path the expression sets"
    );
}

/// T2288: inside `sampling = "` of `[sweep]`, the three samplings.
#[test]
fn sampling_completion() {
    use lsp_types::Position;
    let text = "[sweep]\nmodel = \"m.avl\"\nsampling = \"z\n\n[output]\nsampling = \"\n";
    let items = volar_lsp::sweep::sweep_sampling_completion(text, Position::new(2, 13));
    let got: Vec<(String, String)> = items
        .into_iter()
        .map(|i| (i.label, i.detail.unwrap()))
        .collect();
    assert_eq!(
        got,
        [
            ("factorial", "every combination (the default)"),
            ("zip", "the k-th values together; needs equal counts"),
            (
                "lhs",
                "a Latin hypercube; needs samples and seed, each parameter only start and stop"
            ),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    // Before the quote, outside [sweep], or after the value closes: nothing.
    assert!(volar_lsp::sweep::sweep_sampling_completion(text, Position::new(2, 9)).is_empty());
    assert!(volar_lsp::sweep::sweep_sampling_completion(text, Position::new(5, 12)).is_empty());
    let closed = "[sweep]\nsampling = \"zip\" \n";
    assert!(volar_lsp::sweep::sweep_sampling_completion(closed, Position::new(1, 17)).is_empty());
}

/// T2289: inside `hq_category = "` and `hq_class = "` of `[output]`, the
/// categories and classes `volar modes --levels` takes (each accepted by its
/// parser), with their meanings.
#[test]
fn levels_completion() {
    use lsp_types::Position;
    let text = "[output]\nhq_category = \"\nhq_class = \"I\n\n[sweep]\nhq_class = \"\n";
    let labels = |line: u32, ch: u32| -> Vec<String> {
        volar_lsp::sweep::sweep_levels_completion(text, Position::new(line, ch))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    assert_eq!(labels(1, 15), ["A", "B", "C"]);
    assert_eq!(labels(2, 13), ["I", "IIL", "IIC", "III", "IV"]);
    assert!(labels(1, 12).is_empty());
    assert!(labels(5, 12).is_empty());
    for (c, _) in volar_lsp::sweep::HQ_CATEGORIES {
        for (k, _) in volar_lsp::sweep::HQ_CLASSES {
            assert!(volar_cli_levels_ok(&format!("{c},{k}")), "{c},{k}");
        }
    }
    assert!(!volar_cli_levels_ok("D,I") && !volar_cli_levels_ok("A,V"));
    // T1603: and inside `lag = "`, each taken by the parser.
    let lag = "[output]\nrate_terms = true\nlag = \"\n";
    let lags = volar_lsp::sweep::sweep_levels_completion(lag, Position::new(2, 7));
    assert_eq!(
        lags.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        volar_io::sweep::LAG_AXES
    );
    assert!(volar_lsp::sweep::sweep_levels_completion(lag, Position::new(2, 6)).is_empty());
    let item = volar_lsp::sweep::sweep_levels_completion(text, Position::new(1, 15)).remove(2);
    assert_eq!(
        item.detail.as_deref(),
        Some("terminal phases: takeoff, approach, landing")
    );
}

/// Whether the sweep parser takes `hq_category` and `hq_class` from
/// "CAT,CLASS" (the names `volar modes --levels` takes).
fn volar_cli_levels_ok(levels: &str) -> bool {
    let (c, k) = levels.split_once(',').unwrap();
    let text = format!(
        "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
         [output]\ncolumns = [\"sp_level\"]\nhq_category = \"{c}\"\nhq_class = \"{k}\"\n"
    );
    volar_io::sweep::parse_sweep(&text).is_ok()
}

/// T2291: hover on a key gives its meaning for its table.
#[test]
fn key_hover() {
    use lsp_types::{HoverContents, Position};
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 1]\n\n\
                [[derived]]\npath = \"Sref\"\nexpr = \"2\"\n\n[output]\n  csv = \"o.csv\"\n\n[nope]\nx = 1\n";
    let hover = |line: u32, ch: u32| {
        volar_lsp::sweep::sweep_hover(text, Position::new(line, ch)).map(|h| {
            let HoverContents::Markup(m) = h.contents else {
                panic!()
            };
            let r = h.range.unwrap();
            (m.value, r.start.character, r.end.character)
        })
    };
    assert_eq!(
        hover(1, 2),
        Some((
            "**model** ([sweep]): the .avl file, relative to the sweep file.".to_string(),
            0,
            5
        ))
    );
    assert_eq!(
        hover(4, 4).unwrap().0,
        "**path** ([[parameter]]): the run-case value, control, design variable or model path to sweep."
    );
    assert_eq!(
        hover(8, 0).unwrap().0,
        "**path** ([[derived]]): the model path the expression sets."
    );
    assert_eq!(
        hover(12, 3),
        Some((
            "**csv** ([output]): the CSV file to write.".to_string(),
            2,
            5
        ))
    );
    // On a values line the values hover wins, also over its key.
    let parsed = text.split("[nope]").next().unwrap();
    let on_values = volar_lsp::sweep::sweep_hover(parsed, Position::new(5, 1)).unwrap();
    let HoverContents::Markup(m) = on_values.contents else {
        panic!()
    };
    assert!(
        m.value.starts_with("**alpha**: the angle of attack"),
        "{}",
        m.value
    );
    // Past the key, an unknown table: no key hover.
    assert!(hover(12, 6).is_none());
    assert!(hover(15, 0).is_none());
    // T2292: a header line gets the table's hover, not a key's.
    assert!(hover(0, 2).unwrap().0.starts_with("**[sweep]**: "));
}

/// T2292: hover on a table header says what the table does.
#[test]
fn header_hover() {
    use lsp_types::{HoverContents, Position};
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
                [[derived]]\npath = \"Sref\"\nexpr = \"2\"\n\n  [output]\ncsv = \"o.csv\"\n";
    let hover = |line: u32| {
        volar_lsp::sweep::sweep_hover(text, Position::new(line, 3)).map(|h| {
            let HoverContents::Markup(m) = h.contents else {
                panic!()
            };
            let r = h.range.unwrap();
            (m.value, r.start.character, r.end.character)
        })
    };
    for (line, header) in [(0, "[sweep]"), (3, "[[parameter]]"), (7, "[[derived]]")] {
        let (value, from, to) = hover(line).unwrap();
        let meaning = volar_lsp::sweep::table_meaning(header).unwrap();
        assert_eq!(value, format!("**{header}**: {meaning}."));
        assert_eq!((from, to as usize), (0, header.len()));
    }
    assert_eq!(
        hover(11),
        Some((
            "**[output]**: the CSV's columns, its file, the sensitivities and the handling-qualities levels."
                .to_string(),
            2,
            10
        ))
    );
    assert_eq!(volar_lsp::sweep::table_meaning("[nope]"), None);
    assert!(hover(2).is_none());
}

/// T2294: an unknown key's diagnostic (the parser's message) gets quick
/// fixes to the nearest keys of its table.
#[test]
fn unknown_key_fixes() {
    let uri: lsp_types::Uri = "file:///s.sweep.toml".parse().unwrap();
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\n  vlues = [0]\n";
    let d = volar_lsp::sweep::sweep_diagnostics(text);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].message, "unknown key `vlues` in [[parameter]]");
    assert_eq!(d[0].range.start.line, 5);
    let fixes = volar_lsp::sweep::column_fixes(text, &uri, 0, 9);
    let titles: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles, ["Change to `values`"]);
    assert_eq!(fixes[0].is_preferred, Some(true));
    assert_eq!(fixes[0].diagnostics.as_ref().unwrap(), &d);
    let edit = &fixes[0].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
    assert_eq!(edit.new_text, "values");
    assert_eq!(
        (edit.range.start.character, edit.range.end.character),
        (2, 7)
    );
    // Out of the asked range, or nothing near: no fix.
    assert!(volar_lsp::sweep::column_fixes(text, &uri, 0, 4).is_empty());
    let far = text.replace("vlues", "zzzzzzz");
    assert!(volar_lsp::sweep::column_fixes(&far, &uri, 0, 9).is_empty());
    // Two near keys in [sweep]: nearest first, none preferred.
    let two = "[sweep]\nmas = \"m.mass\"\n";
    let fixes = volar_lsp::sweep::column_fixes(two, &uri, 0, 5);
    let titles: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles[0], "Change to `mass`");
    assert!(titles.len() > 1, "{titles:?}");
    assert!(fixes.iter().all(|f| f.is_preferred.is_none()));
}

/// T2930: AVL's own label for a column is changed to VOLAR's, first and
/// preferred, though it is no letter or two off.
#[test]
fn avls_column_label_is_changed_to_volars() {
    let uri: lsp_types::Uri = "file:///s.sweep.toml".parse().unwrap();
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"Cl'tot\"]\n";
    let fixes = volar_lsp::sweep::column_fixes(text, &uri, 0, 20);
    assert_eq!(fixes[0].title, "Change to `Cl_stab`");
    assert_eq!(fixes[0].is_preferred, Some(true));
    assert_eq!(fixes[0].diagnostics, Some(sweep_diagnostics(text)));
    let edit = &fixes[0].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
    assert_eq!(edit.new_text, "Cl_stab");
    assert!(sweep_diagnostics(&text.replace("Cl'tot", "Cl_stab")).is_empty());
}

/// T2930: a parameter a letter off in a derived value's expression gets one
/// fix, preferred, at its place in the line; none for a line not asked for,
/// or where nothing is meant.
#[test]
fn a_derived_expressions_parameter_is_put_right() {
    let uri: lsp_types::Uri = "file:///s.sweep.toml".parse().unwrap();
    for quote in ['"', '\''] {
        let head = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"Flügel.section2.chord\"\n\
                    values = [1]\n\n[[derived]]\npath = \"Sref\"\n";
        let expr = |e: &str| format!("{head}expr = {quote}{e}{quote}  # ü\n");
        let text = expr("2 * Flügel.section2.chrod + 1");
        let d = sweep_diagnostics(&text);
        assert_eq!(d.len(), 1);
        assert_eq!(
            d[0].message,
            "`expr`: `F` at column 5 starts no number, parameter path or `(`; did you mean \
             `Flügel.section2.chord`?"
        );
        let fixes = volar_lsp::sweep::column_fixes(&text, &uri, 0, 20);
        assert_eq!(fixes.len(), 1);
        assert_eq!(fixes[0].title, "Change to `Flügel.section2.chord`");
        assert_eq!(fixes[0].is_preferred, Some(true));
        assert_eq!(fixes[0].diagnostics, Some(d));
        let edit = &fixes[0].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
        let (from, to) = (edit.range.start, edit.range.end);
        assert_eq!((from.line, to.line), (9, 9));
        // `expr = "2 * ` is twelve characters, the path twenty-one.
        assert_eq!((from.character, to.character), (12, 33));
        assert_eq!(edit.new_text, "Flügel.section2.chord");
        assert!(sweep_diagnostics(&expr("2 * Flügel.section2.chord + 1")).is_empty());
        assert!(volar_lsp::sweep::column_fixes(&text, &uri, 0, 8).is_empty());
        for other in ["2 * Bref", "2 *", "2 ^ 3"] {
            assert_eq!(sweep_diagnostics(&expr(other)).len(), 1);
            assert!(volar_lsp::sweep::column_fixes(&expr(other), &uri, 0, 20).is_empty());
        }
    }
}

/// T2295: an unknown table header gets the nearest table name.
#[test]
fn unknown_table_fixes() {
    let uri: lsp_types::Uri = "file:///s.sweep.toml".parse().unwrap();
    for (header, row_text, want, (from, to)) in [
        ("[outptu]", "outptu", "output", (1, 7)),
        ("[[paramter]]", "paramter", "parameter", (2, 10)),
    ] {
        let text = format!("[sweep]\nmodel = \"m.avl\"\n{header}\n");
        let d = volar_lsp::sweep::sweep_diagnostics(&text);
        assert_eq!(d.len(), 1);
        assert_eq!(
            d[0].message,
            format!("unknown key `{row_text}` in the file")
        );
        let fixes = volar_lsp::sweep::column_fixes(&text, &uri, 0, 5);
        assert_eq!(fixes.len(), 1, "{header}");
        assert_eq!(fixes[0].title, format!("Change to `{want}`"));
        let edit = &fixes[0].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
        assert_eq!(
            (
                edit.range.start.line,
                edit.range.start.character,
                edit.range.end.character
            ),
            (2, from, to)
        );
        assert_eq!(edit.new_text, want);
    }
}

/// T2297: a sweep file's outline: each table, parameters and derived
/// values named by their paths, ranges to the table's last line.
#[test]
fn sweep_outline() {
    use lsp_types::SymbolKind;
    let text = "# a sweep\n[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n\
                [[parameter]]\nvalues = [1]\n\n[[derived]]\npath = \"WING.angle\"\nexpr = \"alpha\"\n\n[output]\ncsv = \"o.csv\"\n";
    let got: Vec<(String, String, SymbolKind, u32, u32, u32)> =
        volar_lsp::sweep::sweep_symbols(text)
            .into_iter()
            .map(|s| {
                (
                    s.name,
                    s.detail.unwrap(),
                    s.kind,
                    s.range.start.line,
                    s.range.end.line,
                    s.range.end.character,
                )
            })
            .collect();
    let row = |n: &str, d: &str, k, a, b, c| (n.to_string(), d.to_string(), k, a, b, c);
    assert_eq!(
        got,
        [
            row("[sweep]", "[sweep]", SymbolKind::NAMESPACE, 1, 2, 15),
            row("alpha", "[[parameter]]", SymbolKind::VARIABLE, 4, 6, 15),
            row(
                "[[parameter]]",
                "[[parameter]]",
                SymbolKind::VARIABLE,
                8,
                9,
                12
            ),
            row(
                "WING.angle",
                "[[derived]]",
                SymbolKind::VARIABLE,
                11,
                13,
                14
            ),
            row("[output]", "[output]", SymbolKind::NAMESPACE, 15, 16, 13),
        ]
    );
    assert!(volar_lsp::sweep::sweep_symbols("model = 1\n").is_empty());
}

/// T2299: each table that spans more than its header folds, header to its
/// last non-blank line.
#[test]
fn sweep_folding() {
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n\
                [output]\n\n[[derived]]\npath = \"Sref\"\nexpr = \"2\"\n";
    let got: Vec<(u32, u32)> = volar_lsp::sweep::sweep_folding(text)
        .into_iter()
        .map(|f| {
            assert_eq!(f.kind, Some(lsp_types::FoldingRangeKind::Region));
            (f.start_line, f.end_line)
        })
        .collect();
    assert_eq!(got, [(0, 1), (3, 5), (9, 11)]);
}

/// T2300: the model, mass, run and csv names link to their files when
/// they exist beside the sweep file.
#[test]
fn sweep_links() {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-sweep-links-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for f in ["plane.avl", "sub/plane.mass", "o.csv", "w.polars"] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let text = "[sweep]\nmodel = \"plane.avl\"\nmass = \"sub/plane.mass\"\nrun = \"gone.run\"\npolars = \"w.polars\"\n\
                [[parameter]]\npath = \"plane.avl\"\n\n[output]\n  csv = \"o.csv\"\n";
    let got: Vec<(u32, u32, u32, String)> = volar_lsp::sweep::sweep_links(text, &dir)
        .into_iter()
        .map(|l| {
            let target = volar_lsp::diagnostics::uri_to_path(&l.target.unwrap()).unwrap();
            let line = text.lines().nth(l.range.start.line as usize).unwrap();
            let name = &line[l.range.start.character as usize..l.range.end.character as usize];
            assert!(volar_lsp::same_path(&target, &dir.join(name)));
            (
                l.range.start.line,
                l.range.start.character,
                l.range.end.character,
                name.to_string(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (1, 9, 18, "plane.avl".to_string()),
            (2, 8, 22, "sub/plane.mass".to_string()),
            (4, 10, 18, "w.polars".to_string()),
            (9, 9, 14, "o.csv".to_string()),
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2403: each link's tooltip holds the name hover's words: the model's
/// title and counts, the mass units and items, the run cases, the csv rows.
#[test]
fn sweep_link_tooltips() {
    use lsp_types::{HoverContents, Position};
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-link-tips-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    for f in ["b737.avl", "b737.mass", "b737.run"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    std::fs::write(dir.join("o.csv"), "a,b\n1,2\n3,4\n").unwrap();
    let text = "[sweep]\nmodel = \"b737.avl\"\nmass = \"b737.mass\"\nrun = \"b737.run\"\n\n\
                [[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n[output]\ncsv = \"o.csv\"\n";
    let links = volar_lsp::sweep::sweep_links(text, &dir);
    assert_eq!(links.len(), 4);
    let sweep = dir.join("s.sweep.toml");
    for l in &links {
        let hover = volar_lsp::sweep::sweep_hover_at(text, Some(&sweep), l.range.start).unwrap();
        let HoverContents::Markup(m) = hover.contents else {
            panic!("plain text hover")
        };
        assert_eq!(l.tooltip.as_deref(), Some(m.value.as_str()));
    }
    let tips: Vec<&str> = links
        .iter()
        .map(|l| l.tooltip.as_deref().unwrap())
        .collect();
    assert_eq!(tips[0], "Boeing 737-800: 7 surfaces, 0 bodies.");
    assert!(tips[1].starts_with("b737.mass"), "{}", tips[1]);
    assert!(tips[1].contains("11 mass items"), "{}", tips[1]);
    assert!(tips[2].starts_with("b737.run"), "{}", tips[2]);
    assert_eq!(tips[3], "o.csv: 2 rows below the header (12 bytes).");
    // The hover only takes the name's characters; the link's start is one.
    assert!(
        volar_lsp::sweep::sweep_hover_at(text, Some(&sweep), Position::new(1, 2)).is_none_or(
            |h| !matches!(h.contents, HoverContents::Markup(ref m) if m.value == tips[0])
        )
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2302: inside `model = "`, `mass = "` and `run = "` of `[sweep]`, the
/// files of that kind beside the sweep file.
#[test]
fn file_name_completion() {
    use lsp_types::Position;
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-file-completion-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(dir.join("folder.avl")).unwrap();
    std::fs::create_dir_all(dir.join("z").join("deeper")).unwrap();
    for f in [
        "b.avl",
        "a.AVL",
        "plane.mass",
        "plane.run",
        "notes.txt",
        "z/sub.avl",
        "z/deeper/no.avl",
    ] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let sweep = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"\nmass = \"p\nrun = \"\n\n[output]\nmodel = \"\n";
    let labels = |line: u32, ch: u32, path: Option<&std::path::Path>| -> Vec<String> {
        volar_lsp::sweep::sweep_file_completion(text, path, Position::new(line, ch))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    // T2303: then the sub folders' (one level), after the folder's own.
    assert_eq!(labels(1, 9, Some(&sweep)), ["a.AVL", "b.avl", "z/sub.avl"]);
    assert_eq!(labels(2, 9, Some(&sweep)), ["plane.mass"]);
    assert_eq!(labels(3, 7, Some(&sweep)), ["plane.run"]);
    // Before the quote, outside [sweep], without a path: nothing.
    assert!(labels(1, 6, Some(&sweep)).is_empty());
    assert!(labels(6, 9, Some(&sweep)).is_empty());
    assert!(labels(1, 9, None).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2305: hover on the `[sweep]` model name: the model's title and counts,
/// or why it doesn't read.
#[test]
fn model_file_hover() {
    use lsp_types::{HoverContents, Position};
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-model-hover-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let vanilla = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../reference/avl-3.52/runs/vanilla.avl");
    std::fs::copy(&vanilla, dir.join("plane.avl")).unwrap();
    let sweep = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"plane.avl\"\n\n[sweep2]\nmodel = \"missing.avl\"\n";
    let value = |text: &str, line: u32, ch: u32| -> Option<String> {
        volar_lsp::sweep::sweep_hover_at(text, Some(&sweep), Position::new(line, ch)).map(|h| {
            match h.contents {
                HoverContents::Markup(m) => m.value,
                other => panic!("{other:?}"),
            }
        })
    };
    let got = value(text, 1, 12).unwrap();
    assert_eq!(got, "Plane Vanilla: 3 surfaces, 0 bodies.");
    let missing =
        "[sweep]\nmodel = \"missing.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let got = value(missing, 1, 12).unwrap();
    // T2308: in the words of the diagnostic on that line.
    let diagnostic = volar_lsp::sweep::sweep_diagnostics_at(missing, Some(&sweep));
    assert!(
        diagnostic
            .iter()
            .any(|d| d.message == got && d.range.start.line == 1),
        "{diagnostic:?}"
    );
    assert!(
        got.starts_with("model file ") && got.contains("missing.avl"),
        "{got}"
    );
    // Outside the name: not this hover.
    let key = value(text, 1, 2).unwrap_or_default();
    assert!(!key.contains("surface"), "{key}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2994: hover on the section polars' side file: how many sections it
/// gives a polar, by surface, and whether it is swept.
#[test]
fn polars_file_hover() {
    use lsp_types::{HoverContents, Position};
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-polars-hover-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let sweep = dir.join("s.sweep.toml");
    let value = |name: &str| -> String {
        let text = format!("[sweep]\nmodel = \"m.avl\"\npolars = \"{name}\"\n");
        let at = Position::new(2, 12);
        match volar_lsp::sweep::sweep_hover_at(&text, Some(&sweep), at)
            .unwrap()
            .contents
        {
            HoverContents::Markup(m) => m.value,
            other => panic!("{other:?}"),
        }
    };
    let b737 = volar_testdata::workspace_root().join("tests/data/polars-b737/b737.polars");
    std::fs::copy(b737, dir.join("b737.polars")).unwrap();
    for (text, want) in [
        ("", "w.polars: section polars for 0 sections."),
        (
            "# one\r\n Wing , 2, a.csv\r\n",
            "w.polars: section polars for 1 section (Wing 1).",
        ),
        (
            "Wing, 1, a.csv\n\n swept \nTail, 1, b.csv\nWing, 2, a.csv; c.csv\n",
            "w.polars: section polars for 3 sections (Wing 2, Tail 1); simple sweep theory on.",
        ),
    ] {
        std::fs::write(dir.join("w.polars"), text).unwrap();
        assert_eq!(value("w.polars"), want);
    }
    assert_eq!(
        value("b737.polars"),
        "b737.polars: section polars for 7 sections (Wing 7)."
    );
    let gone = value("gone.polars");
    assert!(gone.starts_with("polars file "), "{gone}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2309: hover on the `[output]` csv name: rows and size, or not written.
#[test]
fn csv_file_hover() {
    use lsp_types::{HoverContents, Position};
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-csv-hover-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("out.csv"), "alpha,CL\n0,0.1\n2,0.3\n\n").unwrap();
    std::fs::write(dir.join("one.csv"), "alpha,CL\n0,0.1\n").unwrap();
    let sweep = dir.join("s.sweep.toml");
    let value = |text: &str, line: u32, ch: u32| -> Option<String> {
        volar_lsp::sweep::sweep_hover_at(text, Some(&sweep), Position::new(line, ch)).map(|h| {
            match h.contents {
                HoverContents::Markup(m) => m.value,
                other => panic!("{other:?}"),
            }
        })
    };
    let text = |name: &str| format!("[sweep]\nmodel = \"m.avl\"\n\n[output]\ncsv = \"{name}\"\n");
    assert_eq!(
        value(&text("out.csv"), 4, 8).unwrap(),
        "out.csv: 2 rows below the header (22 bytes)."
    );
    assert_eq!(
        value(&text("one.csv"), 4, 8).unwrap(),
        "one.csv: 1 row below the header (15 bytes)."
    );
    assert_eq!(
        value(&text("new.csv"), 4, 8).unwrap(),
        "new.csv: not written yet (`volar sweep` writes it)"
    );
    // A csv key in [sweep] is not an output name.
    let wrong = "[sweep]\ncsv = \"out.csv\"\n";
    assert!(value(wrong, 1, 8).is_none_or(|v| !v.contains("row")));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2311: inside `csv = "` of `[output]`: the sweep file's own name with
/// `.csv` first, then the csv files beside it.
#[test]
fn csv_name_completion() {
    use lsp_types::Position;
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-csv-completion-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["old.csv", "wing.csv", "wing.avl"] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let text = "[sweep]\ncsv = \"\n\n[output]\ncsv = \"\n";
    let labels = |line: u32, ch: u32, name: &str| -> Vec<String> {
        volar_lsp::sweep::sweep_file_completion(
            text,
            Some(&dir.join(name)),
            Position::new(line, ch),
        )
        .into_iter()
        .map(|i| i.label)
        .collect()
    };
    assert_eq!(
        labels(4, 7, "polar.sweep.toml"),
        ["polar.csv", "old.csv", "wing.csv"]
    );
    // An existing file of that name is listed once, first.
    assert_eq!(labels(4, 7, "wing.sweep.toml"), ["wing.csv", "old.csv"]);
    assert_eq!(
        labels(4, 7, "plain.toml"),
        ["plain.csv", "old.csv", "wing.csv"]
    );
    // Not in [sweep], nor before the quote.
    assert!(labels(1, 7, "polar.sweep.toml").is_empty());
    assert!(labels(4, 4, "polar.sweep.toml").is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2313: a model, mass or run name whose file doesn't read: the nearest
/// files of that kind beside the sweep file, as quick fixes.
#[test]
fn file_name_fixes() {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-file-fixes-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    std::fs::copy(runs.join("vanilla.avl"), dir.join("vanilla.avl")).unwrap();
    for f in ["plane.mass", "plain.mass", "sub/plane.run", "other.run"] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let here = dir.join("s.sweep.toml");
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    let text = "[sweep]\nmodel = \"vanila.avl\"\nmass = \"plame.mass\"\nrun = \"sub/plane.rn\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let fixes = volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20);
    let got: Vec<(String, u32, bool, usize)> = fixes
        .iter()
        .map(|a| {
            let edits = &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri];
            assert_eq!(edits.len(), 1);
            let diagnostics = a.diagnostics.as_ref().unwrap();
            assert!(
                diagnostics
                    .iter()
                    .all(|d| d.range.start.line == edits[0].range.start.line)
            );
            (
                edits[0].new_text.clone(),
                edits[0].range.start.line,
                a.is_preferred == Some(true),
                diagnostics.len(),
            )
        })
        .collect();
    // The model's line has one candidate; the mass name two (plane, plain);
    // the run name the sub folder's file (other.run is too far).
    assert_eq!(
        got,
        [
            ("vanilla.avl".to_string(), 1, true, 1),
            ("plane.mass".to_string(), 2, false, 1),
            ("plain.mass".to_string(), 2, false, 1),
            ("sub/plane.run".to_string(), 3, true, 1),
        ]
    );
    // The edit replaces just the name inside the quotes.
    let e = &fixes[0].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
    assert_eq!((e.range.start.character, e.range.end.character), (9, 19));
    // Outside the asked lines, or without a path: none.
    assert!(volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 5, 7).is_empty());
    assert!(volar_lsp::sweep::sweep_fixes(text, &uri, None, 0, 20).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2318: the model's companion mass and run files come first.
#[test]
fn companion_files_first() {
    use lsp_types::Position;
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-companion-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for f in [
        "a.mass",
        "plane.mass",
        "z.run",
        "plane.run",
        "sub/wing.mass",
        "a.run",
    ] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let sweep = dir.join("s.sweep.toml");
    let labels = |text: &str, line: u32, ch: u32| -> Vec<String> {
        volar_lsp::sweep::sweep_file_completion(text, Some(&sweep), Position::new(line, ch))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    let text = "[sweep]\nmodel = \"plane.avl\"\nmass = \"\nrun = \"\n";
    assert_eq!(
        labels(text, 2, 8),
        ["plane.mass", "a.mass", "sub/wing.mass"]
    );
    assert_eq!(labels(text, 3, 7), ["plane.run", "a.run", "z.run"]);
    // A model in a sub folder: its companion there comes first.
    let sub = "[sweep]\nmodel = \"sub/wing.avl\"\nmass = \"\n";
    assert_eq!(labels(sub, 2, 8), ["sub/wing.mass", "a.mass", "plane.mass"]);
    // No companion, or no model line: the plain order.
    let none = "[sweep]\nmodel = \"other.avl\"\nmass = \"\n";
    assert_eq!(
        labels(none, 2, 8),
        ["a.mass", "plane.mass", "sub/wing.mass"]
    );
    let bare = "[sweep]\nmass = \"\n";
    assert_eq!(
        labels(bare, 1, 8),
        ["a.mass", "plane.mass", "sub/wing.mass"]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2267: hover on the `hq_category` and `hq_class` values.
#[test]
fn hq_value_hover() {
    use lsp_types::{HoverContents, Position};
    let value = |text: &str, line: u32, ch: u32| -> Option<String> {
        volar_lsp::sweep::sweep_hover_at(text, None, Position::new(line, ch)).map(|h| {
            match h.contents {
                HoverContents::Markup(m) => m.value,
                other => panic!("{other:?}"),
            }
        })
    };
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[output]\nhq_category = \"C\"\nhq_class = \"IIL\"\n";
    assert_eq!(
        value(text, 4, 15).unwrap(),
        "Category C: terminal phases: takeoff, approach, landing (MIL-F-8785C 1.3)."
    );
    assert_eq!(
        value(text, 5, 13).unwrap(),
        "Class IIL: medium weight, low-to-medium maneuverability, land-based (MIL-F-8785C 1.2)."
    );
    // Every category and class has its words.
    for (v, d) in volar_lsp::sweep::HQ_CATEGORIES {
        let t = format!("[output]\nhq_category = \"{v}\"\n");
        assert_eq!(
            value(&t, 1, 15).unwrap(),
            format!("Category {v}: {d} (MIL-F-8785C 1.3).")
        );
    }
    for (v, d) in volar_lsp::sweep::HQ_CLASSES {
        let t = format!("[output]\nhq_class = \"{v}\"\n");
        assert_eq!(
            value(&t, 1, 12).unwrap(),
            format!("Class {v}: {d} (MIL-F-8785C 1.2).")
        );
    }
    // On the key: the key's hover, not the value's.
    assert!(!value(text, 4, 2).unwrap().starts_with("Category"));
    // A value that is none of them, or another table: not this hover.
    let bad = "[output]\nhq_category = \"D\"\n";
    assert!(value(bad, 1, 15).is_none_or(|v| !v.starts_with("Category")));
    let other = "[sweep]\nhq_category = \"A\"\n";
    assert!(value(other, 1, 15).is_none_or(|v| !v.starts_with("Category")));
}

/// T2322: hover on the `sampling` value, for each sampling.
#[test]
fn sampling_value_hover() {
    use lsp_types::{HoverContents, Position};
    let value = |text: &str, line: u32, ch: u32| -> Option<String> {
        volar_lsp::sweep::sweep_hover_at(text, None, Position::new(line, ch)).map(|h| {
            match h.contents {
                HoverContents::Markup(m) => m.value,
                other => panic!("{other:?}"),
            }
        })
    };
    assert_eq!(
        volar_lsp::sweep::SAMPLINGS.map(|(v, _)| v),
        ["factorial", "zip", "lhs"]
    );
    for (v, d) in volar_lsp::sweep::SAMPLINGS {
        let t = format!("[sweep]\nmodel = \"m.avl\"\nsampling = \"{v}\"\n");
        assert_eq!(value(&t, 2, 13).unwrap(), format!("Sampling {v}: {d}."));
    }
    assert_eq!(
        value("[sweep]\nsampling = \"zip\"\n", 1, 13).unwrap(),
        "Sampling zip: the k-th values together; needs equal counts."
    );
    // Not in another table, nor for an unknown sampling.
    assert!(
        value("[output]\nsampling = \"zip\"\n", 1, 13).is_none_or(|v| !v.starts_with("Sampling"))
    );
    assert!(
        value("[sweep]\nsampling = \"grid\"\n", 1, 13).is_none_or(|v| !v.starts_with("Sampling"))
    );
}

/// T2324: inlay hints: the sweep's point count and each parameter's
/// value count, at the ends of their header lines.
#[test]
fn sweep_inlay_hints() {
    use lsp_types::{InlayHintLabel, Position, Range};
    let all = Range::new(Position::new(0, 0), Position::new(100, 0));
    let hints = |text: &str, range: Range| -> Vec<(u32, u32, String)> {
        volar_lsp::sweep::sweep_inlay_hints(text, range)
            .into_iter()
            .map(|h| {
                assert_eq!(h.padding_left, Some(true));
                let InlayHintLabel::String(s) = h.label else {
                    panic!()
                };
                (h.position.line, h.position.character, s)
            })
            .collect()
    };
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2, 4]\n\n[[parameter]] # Mach\npath = \"Mach\"\nstart = 0.1\nstop = 0.3\ncount = 2\n\n[[parameter]]\npath = \"beta\"\nvalues = [1]\n";
    assert_eq!(
        hints(text, all),
        [
            (0, 7, "6 points".to_string()),
            (3, 13, "3 values".to_string()),
            (7, 20, "2 values".to_string()),
            (13, 13, "1 value".to_string()),
        ]
    );
    // Only the asked lines.
    assert_eq!(
        hints(text, Range::new(Position::new(3, 0), Position::new(7, 0))),
        [
            (3, 13, "3 values".to_string()),
            (7, 20, "2 values".to_string())
        ]
    );
    // zip: the first parameter's count; step ranges count their values.
    let zip = "[sweep]\nmodel = \"m.avl\"\nsampling = \"zip\"\n\n[[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1\nstep = 0.25\n\n[[parameter]]\npath = \"beta\"\nvalues = [1, 2, 3, 4, 5]\n";
    assert_eq!(
        hints(zip, all),
        [
            (0, 7, "5 points".to_string()),
            (4, 13, "5 values".to_string()),
            (10, 13, "5 values".to_string())
        ]
    );
    // lhs: the samples, and no per-parameter count.
    let lhs = "[sweep]\nmodel = \"m.avl\"\nsampling = \"lhs\"\nsamples = 7\nseed = 1\n\n[[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1\n";
    assert_eq!(hints(lhs, all), [(0, 7, "7 points".to_string())]);
    // A file that doesn't parse: none.
    assert!(hints("[sweep]\nmodel = 3\n", all).is_empty());
}

/// T2327: the `[sweep]` count hint's tooltip.
#[test]
fn count_hint_tooltip() {
    use lsp_types::{InlayHintTooltip, Position, Range};
    let all = Range::new(Position::new(0, 0), Position::new(100, 0));
    let tips = |text: &str| -> Vec<Option<String>> {
        volar_lsp::sweep::sweep_inlay_hints(text, all)
            .into_iter()
            .map(|h| {
                h.tooltip.map(|t| match t {
                    InlayHintTooltip::String(s) => s,
                    other => panic!("{other:?}"),
                })
            })
            .collect()
    };
    let factorial = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2, 4]\n\n[[parameter]]\npath = \"beta\"\nvalues = [0, 5]\n";
    assert_eq!(
        tips(factorial),
        [
            Some("factorial: 3 x 2 (alpha x beta)".to_string()),
            // T2328: each parameter's hint lists its values.
            Some("0, 2, 4".to_string()),
            Some("0, 5".to_string())
        ]
    );
    let zip = "[sweep]\nmodel = \"m.avl\"\nsampling = \"zip\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n[[parameter]]\npath = \"beta\"\nvalues = [0, 5]\n";
    assert_eq!(
        tips(zip),
        [
            Some("zip: 2 values of each parameter together".to_string()),
            Some("0, 2".to_string()),
            Some("0, 5".to_string())
        ]
    );
    // T2328: a count range, a long step range and one too long to list.
    let ranges = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"Mach\"\nstart = 0.1\nstop = 0.3\ncount = 3\n\n[[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 12\nstep = 1\n\n[[parameter]]\npath = \"beta\"\nstart = 0\nstop = 1\nstep = 1e-6\n";
    let got = tips(ranges);
    let mach: Vec<String> = volar_io::sweep::parse_sweep(ranges).unwrap().parameters[0]
        .values
        .values()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(mach.len(), 3);
    assert_eq!(got[1].as_deref(), Some(mach.join(", ").as_str()));
    assert_eq!(
        got[2].as_deref(),
        Some("0, 1, 2, 3, 4, 5, 6, 7, 8, 9 and 3 more")
    );
    assert_eq!(got[3].as_deref(), Some("1000001 values (too many to list)"));
    const { assert!(1_000_001 > volar_lsp::sweep::TOOLTIP_MAX_VALUES) };
    let lhs = "[sweep]\nmodel = \"m.avl\"\nsampling = \"lhs\"\nsamples = 7\nseed = 3\n\n[[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1\n";
    assert_eq!(tips(lhs), [Some("lhs: 7 samples, seed 3".to_string())]);
}

/// T2330: a derived value's hint at the first point.
#[test]
fn derived_value_hint() {
    use lsp_types::{InlayHintLabel, Position, Range};
    let all = Range::new(Position::new(0, 0), Position::new(100, 0));
    let hints = |text: &str| -> Vec<(u32, String)> {
        volar_lsp::sweep::sweep_inlay_hints(text, all)
            .into_iter()
            .map(|h| {
                let InlayHintLabel::String(s) = h.label else {
                    panic!()
                };
                (h.position.line, s)
            })
            .collect()
    };
    let text = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nstart = 3\nstop = 5\ncount = 3\n\n[[parameter]]\npath = \"beta\"\nvalues = [2, 4]\n\n[[derived]]\npath = \"geometry.surfaces[0].sections[0].chord\"\nexpr = \"alpha / beta\"\n";
    assert_eq!(
        hints(text),
        [
            (0, "6 points".to_string()),
            (3, "3 values".to_string()),
            (9, "2 values".to_string()),
            (13, "= 1.5 at the first point".to_string()),
        ]
    );
    // Divides by zero at the first point: no value hint.
    let zero = text.replace("values = [2, 4]", "values = [0, 4]");
    assert!(
        hints(&zero).iter().all(|(_, s)| !s.starts_with('=')),
        "{:?}",
        hints(&zero)
    );
    // lhs: no value hint.
    let lhs = "[sweep]\nmodel = \"m.avl\"\nsampling = \"lhs\"\nsamples = 4\nseed = 1\n\n[[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1\n\n[[derived]]\npath = \"geometry.surfaces[0].sections[0].chord\"\nexpr = \"alpha + 1\"\n";
    assert_eq!(hints(lhs), [(0, "4 points".to_string())]);
}

/// T2332: the derived value hint's tooltip: its range over the points.
#[test]
fn derived_range_tooltip() {
    use lsp_types::{InlayHintLabel, InlayHintTooltip, Position, Range};
    let all = Range::new(Position::new(0, 0), Position::new(100, 0));
    let derived_tip = |text: &str| -> Option<String> {
        volar_lsp::sweep::sweep_inlay_hints(text, all)
            .into_iter()
            .find_map(|h| {
                let InlayHintLabel::String(s) = h.label else {
                    panic!()
                };
                s.starts_with('=').then(|| match h.tooltip {
                    Some(InlayHintTooltip::String(t)) => t,
                    None => "none".to_string(),
                    other => panic!("{other:?}"),
                })
            })
    };
    let base = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nstart = 3\nstop = 5\ncount = 3\n\n[[parameter]]\npath = \"beta\"\nvalues = [2, 4]\n\n[[derived]]\npath = \"geometry.surfaces[0].sections[0].chord\"\nexpr = \"EXPR\"\n";
    let with = |e: &str| base.replace("EXPR", e);
    // alpha / beta over {3,4,5} x {2,4}: 0.75 .. 2.5.
    assert_eq!(
        derived_tip(&with("alpha / beta")).unwrap(),
        "from 0.75 to 2.5 over the 6 points"
    );
    assert_eq!(derived_tip(&with("2")).unwrap(), "2 at every point");
    // Divides by zero at the two points with alpha = 4.
    assert_eq!(
        derived_tip(&with("1 / (alpha - 4)")).unwrap(),
        "from -1 to 1 over the 6 points; divides by zero at 2 points"
    );
    // Past the cap: no tooltip.
    let big = "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1\nstep = 1e-6\n\n[[derived]]\npath = \"geometry.surfaces[0].sections[0].chord\"\nexpr = \"alpha + 1\"\n";
    assert_eq!(derived_tip(big).unwrap(), "none");
}

/// T2334: docs/sweep.md's "In the editor" section lists the editor's
/// sweep-file helps, each of which the extension README describes.
#[test]
fn sweep_doc_lists_the_editor_helps() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| {
        std::fs::read_to_string(root.join(p))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let doc = read("docs/sweep.md");
    let readme = read("editors/vscode/README.md")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let start = doc
        .find("\n## In the editor\n")
        .expect("docs/sweep.md has an \"In the editor\" section");
    let section = &doc[start..];
    assert!(section.contains("[editors/vscode/README.md](../editors/vscode/README.md)"));
    // Each bullet, and the README words that back it.
    for (bullet, backed_by) in [
        (
            "**Hovers**",
            "Hovering a key or a table header says what it sets or holds",
        ),
        (
            "**Completion**",
            "completion offers the table's keys it doesn't hold yet",
        ),
        (
            "**Quick fixes**",
            "gets a quick fix to the nearest one the file accepts",
        ),
        (
            "**Hints**",
            "count the sweep's points and the parameter's values",
        ),
        (
            "**Outline, folding and links**",
            "The Outline view lists the file's tables",
        ),
    ] {
        assert!(
            section.contains(&format!("- {bullet}")),
            "{bullet} is missing from docs/sweep.md"
        );
        assert!(
            readme.contains(backed_by),
            "the README no longer says: {backed_by}"
        );
    } // T2380: the hints on the file and case lines, backed by the README.
    let hints = section.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(hints.contains(
        "the `model` and `case` lines show the model's and run case's titles, and the `mass` and `run` lines count the mass items and run cases of their files"
    ));
    // T2408: the csv row hint (T2407), in both.
    assert!(hints.contains("and the `csv` line the rows of a written output file."));
    assert!(
        readme
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .contains("and the `[output]` `csv` line the rows of a written file.")
    );
    for backed_by in [
        "The `case = N` line shows that run case's title",
        "and the `model` line the model's title",
        "The `mass` and `run` lines count the mass items and run cases",
    ] {
        assert!(
            readme.contains(backed_by),
            "the README no longer says: {backed_by}"
        );
    }
}

/// T2335: hovers on the samples, seed, max_points and fast values.
#[test]
fn number_value_hover() {
    use lsp_types::{HoverContents, Position};
    let value = |text: &str, line: u32, ch: u32| -> Option<String> {
        volar_lsp::sweep::sweep_hover_at(text, None, Position::new(line, ch)).map(|h| {
            match h.contents {
                HoverContents::Markup(m) => m.value,
                other => panic!("{other:?}"),
            }
        })
    };
    let lhs = "[sweep]\nmodel = \"m.avl\"\nsampling = \"lhs\"\nsamples = 7  # points\nseed = 42\nmax_points = 10\nfast = true\n\n[[parameter]]\npath = \"alpha\"\nstart = 0\nstop = 1\n";
    assert_eq!(value(lhs, 3, 11).unwrap(), "7 Latin-hypercube points.");
    assert_eq!(
        value(lhs, 4, 8).unwrap(),
        "Seeds the Latin hypercube: the same seed gives the same points on every system."
    );
    assert_eq!(
        value(lhs, 5, 14).unwrap(),
        "`volar sweep` refuses more than 10 points; this sweep has 7."
    );
    assert_eq!(
        value(lhs, 6, 8).unwrap(),
        "The sweep solves on the fast path unless `--exact` is given."
    );
    // In the comment after the value: not this hover.
    assert!(value(lhs, 3, 16).is_none_or(|v| !v.contains("Latin")));
    let zip = "[sweep]\nmodel = \"m.avl\"\nsampling = \"zip\"\nsamples = 3\nseed = 1\nfast = false\nmax_points = 1\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 1]\n";
    // samples and seed go with lhs only: that file doesn't parse, so no hover.
    assert!(volar_io::sweep::parse_sweep(zip).is_err());
    assert!(value(zip, 3, 11).is_none_or(|v| !v.contains("Latin")));
    let factorial = "[sweep]\nmodel = \"m.avl\"\nfast = false\nmax_points = 1\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 1]\n";
    assert_eq!(
        value(factorial, 2, 8).unwrap(),
        "The sweep solves on the exact path unless `--fast` is given."
    );
    assert_eq!(
        value(factorial, 3, 14).unwrap(),
        "`volar sweep` refuses more than 1 points; this sweep has 2."
    );
}

/// T2337: hover on the `case` value: the run case's title.
#[test]
fn case_value_hover() {
    use lsp_types::{HoverContents, Position};
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    let sweep = runs.join("s.sweep.toml");
    let value = |text: &str, path: Option<&std::path::Path>| -> Option<String> {
        volar_lsp::sweep::sweep_hover_at(text, path, Position::new(2, 8)).map(|h| {
            match h.contents {
                HoverContents::Markup(m) => m.value,
                other => panic!("{other:?}"),
            }
        })
    };
    let text = |case: usize, run: &str| {
        format!(
            "[sweep]\nmodel = \"bd.avl\"\ncase = {case}\n{run}\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n"
        )
    };
    // The model's companion bd.run.
    assert_eq!(
        value(&text(3, ""), Some(&sweep)).unwrap(),
        "Run case 3: 20 deg. bank; trims alpha, beta, elevator, rudder (from bd.run)."
    );
    assert_eq!(
        value(&text(1, ""), Some(&sweep)).unwrap(),
        "Run case 1: 0 deg. bank; trims alpha, beta, elevator, rudder (from bd.run)."
    );
    assert_eq!(
        value(&text(9, ""), Some(&sweep)).unwrap(),
        "bd.run has 7 run cases; there is no case 9."
    );
    // A named run file.
    assert_eq!(
        value(&text(2, "run = \"bd2.run\""), Some(&sweep)).unwrap(),
        "Run case 2: 0 deg. bank; trims alpha, beta, elevator, rudder (from bd2.run)."
    );
    // T2348: a case without trim names none; one with trim names it.
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/sweepfile");
    let sub = std::fs::read_to_string(data.join("sweep.toml"))
        .unwrap()
        .replace("\r\n", "\n");
    let row = sub.lines().position(|l| l.starts_with("case =")).unwrap() as u32;
    let at = |text: &str| -> String {
        match volar_lsp::sweep::sweep_hover_at(
            text,
            Some(&data.join("s.sweep.toml")),
            Position::new(row, 7),
        )
        .unwrap()
        .contents
        {
            HoverContents::Markup(m) => m.value,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(at(&sub), "Run case 1: direct (from sub.run).");
    assert_eq!(
        at(&sub.replace("case = 1", "case = 2")),
        "Run case 2: trimmed; trims alpha, elevator (from sub.run)."
    );
    // No run file reads.
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-case-hover-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(
        value(&text(3, ""), Some(&dir.join("s.sweep.toml"))).unwrap(),
        "No run file reads (the named one, or the model's companion)."
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2338: completion after `case =`: the run cases with their titles.
#[test]
fn case_completion() {
    use lsp_types::Position;
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    let sweep = runs.join("s.sweep.toml");
    let items = |text: &str, line: u32, ch: u32| -> Vec<(String, String)> {
        volar_lsp::sweep::sweep_case_completion(text, Some(&sweep), Position::new(line, ch))
            .into_iter()
            .map(|i| (i.label, i.detail.unwrap_or_default()))
            .collect()
    };
    let text =
        "[sweep]\nmodel = \"bd.avl\"\ncase = \n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let got = items(text, 2, 7);
    assert_eq!(got.len(), 7);
    assert_eq!(
        got[0],
        (
            "1".to_string(),
            "0 deg. bank (trims alpha, beta, elevator, rudder)".to_string()
        )
    );
    assert_eq!(
        got[2],
        (
            "3".to_string(),
            "20 deg. bank (trims alpha, beta, elevator, rudder)".to_string()
        )
    );
    assert_eq!(
        got[6],
        (
            "7".to_string(),
            "60 deg. bank (trims alpha, beta, elevator, rudder)".to_string()
        )
    );
    // While typing a number, too.
    assert_eq!(items(&text.replace("case = ", "case = 4"), 2, 8).len(), 7);
    // Not before the `=`, not in another table, not without a path.
    assert!(items(text, 2, 2).is_empty());
    let other = "[output]\ncase = \n";
    assert!(items(other, 1, 7).is_empty());
    assert!(volar_lsp::sweep::sweep_case_completion(text, None, Position::new(2, 7)).is_empty());
}

/// T2340: a run case the run file doesn't have: an error on the `case`
/// line, in the words `volar sweep` refuses it with.
#[test]
fn case_diagnostic() {
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-case-diag-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let model = runs.join("bd.avl").display().to_string().replace('\\', "/");
    let text = |case: usize| {
        format!(
            "[sweep]\nmodel = \"{model}\"\ncase = {case}\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n"
        )
    };
    let sweep = dir.join("s.sweep.toml");
    let case_diagnostics = |text: &str| -> Vec<(u32, String)> {
        volar_lsp::sweep::sweep_diagnostics_at(text, Some(&sweep))
            .into_iter()
            .filter(|d| d.message.starts_with("run case"))
            .map(|d| (d.range.start.line, d.message))
            .collect()
    };
    assert_eq!(
        case_diagnostics(&text(9)),
        [(2, "run case 9: does not exist (7 read)".to_string())]
    );
    assert!(case_diagnostics(&text(7)).is_empty());
    assert!(case_diagnostics(&text(1)).is_empty());
    // The same words as `volar sweep`'s refusal.
    std::fs::write(&sweep, text(9)).unwrap();
    let e =
        volar_aero::sweep::run_sweep_file(&sweep, volar_aero::exec::AxisOptions::default(), None)
            .unwrap_err();
    assert_eq!(e.to_string(), "run case 9: does not exist (7 read)");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2341: the run case diagnostic's quick fix: the last run case.
#[test]
fn case_fix() {
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    let here = runs.join("s.sweep.toml");
    let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
    let text = "[sweep]\nmodel = \"bd.avl\"\ncase = 12   # too far\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let fixes = volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 0, 20);
    assert_eq!(fixes.len(), 1, "{fixes:?}");
    let a = &fixes[0];
    assert_eq!(a.title, "Change to run case 7");
    assert_eq!(a.is_preferred, Some(true));
    let d = a.diagnostics.as_ref().unwrap();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].message, "run case 12: does not exist (7 read)");
    let e = &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
    assert_eq!(e.new_text, "7");
    assert_eq!(
        (
            e.range.start.line,
            e.range.start.character,
            e.range.end.character
        ),
        (2, 7, 9)
    );
    // A case the file has, or lines outside the range: no fix.
    assert!(
        volar_lsp::sweep::sweep_fixes(&text.replace("12", "3"), &uri, Some(&here), 0, 20)
            .is_empty()
    );
    assert!(volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), 3, 20).is_empty());
}

/// T2343: the sweep form's Case note (media/sweep-form.js `caseNote`) is
/// the run case diagnostic's message for the same numbers.
#[test]
fn case_note_matches_the_diagnostic() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let js = std::fs::read_to_string(root.join("editors/vscode/media/sweep-form.js"))
        .unwrap()
        .replace("\r\n", "\n");
    let start = js.find("export function caseNote(").expect("caseNote");
    let body = &js[start..start + js[start..].find("\n}\n").unwrap()];
    let template = body
        .split("note: `")
        .nth(1)
        .and_then(|r| r.split('`').next())
        .expect("caseNote's note template");
    // The form's words for case 9 of a file with 7 cases.
    let form = template
        .replace("${n}", "9")
        .replace("${cases.length}", "7");
    // The diagnostic for the same numbers (bd.run has 7 run cases).
    let runs = root.join("reference/avl-3.52/runs");
    let text =
        "[sweep]\nmodel = \"bd.avl\"\ncase = 9\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let diagnostics =
        volar_lsp::sweep::sweep_diagnostics_at(text, Some(&runs.join("s.sweep.toml")));
    let message = diagnostics
        .iter()
        .find(|d| d.message.starts_with("run case"))
        .map(|d| d.message.clone())
        .expect("the run case diagnostic");
    assert_eq!(form, message);
}

/// T2350: hover on a parameter path the base case trims.
#[test]
fn trimmed_path_hover() {
    use lsp_types::{HoverContents, Position};
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/sweepfile");
    let here = data.join("s.sweep.toml");
    let value = |text: &str, line: u32, ch: u32| -> Option<String> {
        volar_lsp::sweep::sweep_hover_at(text, Some(&here), Position::new(line, ch)).map(
            |h| match h.contents {
                HoverContents::Markup(m) => m.value,
                other => panic!("{other:?}"),
            },
        )
    };
    let text = |case: usize, swept: &str| {
        format!(
            "[sweep]\nmodel = \"sub.avl\"\nrun = \"sub.run\"\ncase = {case}\n\n[[parameter]]\npath = \"{swept}\"\nvalues = [0, 2]\n"
        )
    };
    // sub.run case 2 trims alpha and elevator.
    assert_eq!(
        value(&text(2, "alpha"), 6, 9).unwrap(),
        "Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped."
    );
    // Case 1 trims nothing; beta is not trimmed by case 2.
    assert!(value(&text(1, "alpha"), 6, 9).is_none_or(|v| !v.contains("trim")));
    assert!(value(&text(2, "beta"), 6, 9).is_none_or(|v| !v.contains("trim")));
    // Without a path, the cases are unknown.
    let none = volar_lsp::sweep::sweep_hover_at(&text(2, "alpha"), None, Position::new(6, 9));
    assert!(none.is_none_or(|h| !format!("{h:?}").contains("trims")));
}

/// T2352: the dropped trim as information on the parameter's path line.
#[test]
fn trimmed_path_diagnostic() {
    use lsp_types::DiagnosticSeverity;
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/sweepfile");
    let here = data.join("s.sweep.toml");
    let text = |case: usize| {
        format!(
            "[sweep]\nmodel = \"sub.avl\"\nrun = \"sub.run\"\ncase = {case}\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n"
        )
    };
    let infos = |text: &str| -> Vec<(u32, String)> {
        volar_lsp::sweep::sweep_diagnostics_at(text, Some(&here))
            .into_iter()
            .filter(|d| d.severity == Some(DiagnosticSeverity::INFORMATION))
            .map(|d| (d.range.start.line, d.message))
            .collect()
    };
    assert_eq!(
        infos(&text(2)),
        [(
            10,
            "Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped."
                .to_string()
        )]
    );
    assert!(infos(&text(1)).is_empty());
    assert!(
        volar_lsp::sweep::sweep_diagnostics_at(&text(2), None)
            .iter()
            .all(|d| d.severity != Some(DiagnosticSeverity::INFORMATION))
    );
}

/// T2357: the extension's copies of the level words (results-tables.ts
/// LEVEL_MEANINGS, media/sweep-form.js LEVEL_WORDS) are
/// `volar_aero::sweep::LEVEL_WORDS`, in order.
#[test]
fn extension_level_words_match_the_library() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| {
        std::fs::read_to_string(root.join(p))
            .unwrap()
            .replace("\r\n", "\n")
    };
    // The quoted strings after `name` up to the closing brace.
    let quoted_after = |src: &str, name: &str| -> Vec<String> {
        let start = src.find(name).unwrap_or_else(|| panic!("{name}"));
        let body = &src[start..start + src[start..].find('}').unwrap()];
        let body = &body[body.find('{').unwrap() + 1..];
        // Each `key: "value"` pair's value.
        body.split(',')
            .filter_map(|pair| pair.split_once(':'))
            .filter_map(|(_, v)| {
                v.trim()
                    .strip_prefix('"')?
                    .strip_suffix('"')
                    .map(str::to_string)
            })
            .collect()
    };
    let want: Vec<String> = volar_aero::sweep::LEVEL_WORDS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let tables = read("editors/vscode/src/panels/results-tables.ts");
    assert_eq!(quoted_after(&tables, "export const LEVEL_MEANINGS"), want);
    let form = read("editors/vscode/media/sweep-form.js");
    assert_eq!(quoted_after(&form, "export const LEVEL_WORDS"), want);
}

/// T2359: the sweep form's category and class lists (media/sweep-form.js
/// LEVELS_TEXT and LEVEL_CHOICES) are `volar_io::sweep::{HQ_CATEGORIES,
/// HQ_CLASSES}`, and so are the lsp's completion lists.
#[test]
fn extension_hq_choices_match_the_parser() {
    use volar_io::sweep::{HQ_CATEGORIES, HQ_CLASSES};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let js = std::fs::read_to_string(root.join("editors/vscode/media/sweep-form.js"))
        .unwrap()
        .replace("\r\n", "\n");
    let line = |name: &str| -> String {
        js.lines()
            .find(|l| l.starts_with(&format!("export const {name} =")))
            .unwrap_or_else(|| panic!("{name}"))
            .to_string()
    };
    let regex = format!(
        "/^([{}]),({})$/;",
        HQ_CATEGORIES.concat(),
        HQ_CLASSES.join("|")
    );
    assert!(
        line("LEVELS_TEXT").ends_with(&regex),
        "{}",
        line("LEVELS_TEXT")
    );
    let quoted = |v: &[&str]| {
        v.iter()
            .map(|s| format!("\"{s}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let choices = format!(
        "export const LEVEL_CHOICES = [{}].flatMap((c) => [{}].map((k) => `${{c}},${{k}}`));",
        quoted(&HQ_CATEGORIES),
        quoted(&HQ_CLASSES)
    );
    assert_eq!(line("LEVEL_CHOICES"), choices);
    assert_eq!(
        volar_lsp::sweep::HQ_CATEGORIES.map(|(v, _)| v),
        HQ_CATEGORIES
    );
    assert_eq!(volar_lsp::sweep::HQ_CLASSES.map(|(v, _)| v), HQ_CLASSES);
}

/// T2360: the sweep form's sampling choices (media/sweep-form.js) are
/// `SAMPLINGS`' names in order, and its field hint opens each with the
/// same first two words as the lsp's.
#[test]
fn extension_samplings_match() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let js = std::fs::read_to_string(root.join("editors/vscode/media/sweep-form.js"))
        .unwrap()
        .replace("\r\n", "\n");
    let names: Vec<&str> = volar_lsp::sweep::SAMPLINGS
        .iter()
        .map(|(n, _)| *n)
        .collect();
    let quoted = names
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ");
    assert!(
        js.contains(&format!("choices: [{quoted}],")),
        "the form's sampling choices"
    );
    let hint = js
        .lines()
        .find_map(|l| l.trim().strip_prefix("sampling: \""))
        .and_then(|r| r.strip_suffix("\","))
        .expect("FIELD_HINTS.sampling");
    let parts: Vec<(&str, &str)> = hint
        .split("; ")
        .filter_map(|p| p.split_once(": "))
        .collect();
    assert_eq!(parts.iter().map(|(n, _)| *n).collect::<Vec<_>>(), names);
    for ((_, words), (_, lsp)) in parts.iter().zip(volar_lsp::sweep::SAMPLINGS) {
        let two = |s: &str| s.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        assert_eq!(
            two(words),
            two(lsp.trim_end_matches(|c: char| !c.is_alphanumeric()))
        );
    }
}

/// T2361: the mode-column example the form's Columns hint and the
/// README's Field hints table give (`short_period.zeta`) is a real column.
#[test]
fn the_mode_column_example_is_a_column() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| {
        std::fs::read_to_string(root.join(p))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let example = "a mode column (such as short_period.zeta) needs a mass file";
    assert!(read("editors/vscode/media/sweep-form.js").contains(example));
    assert!(read("editors/vscode/README.md").contains(example));
    assert!(
        volar_lsp::sweep::column_names()
            .iter()
            .any(|c| c == "short_period.zeta")
    );
}

/// T2363: `volar/sweep`'s `dropped_trims`: empty for base case 1 of tests/data/sweepfile, alpha's
/// note for case 2 (which trims alpha and elevator); empty without a path.
#[test]
fn form_lists_dropped_trims() {
    let data = volar_testdata::workspace_root().join("tests/data/sweepfile");
    let here = data.join("sweep.toml");
    let base = std::fs::read_to_string(&here)
        .unwrap()
        .replace("\r\n", "\n");
    let form = volar_lsp::sweep::sweep_form_at(&base, Some(&here));
    assert_eq!(form["dropped_trims"], serde_json::json!([]));
    let two = base.replace("case = 1", "case = 2");
    let form = volar_lsp::sweep::sweep_form_at(&two, Some(&here));
    // crates/volar-cli/tests/sweep_cmd.rs checks it equals the dry run's.
    assert_eq!(
        form["dropped_trims"],
        serde_json::json!([{"path": "alpha", "message": "Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped."}])
    );
    let form = volar_lsp::sweep::sweep_form_at(&two, None);
    assert_eq!(form["dropped_trims"], serde_json::json!([]));
}

/// T3397: where the base run case trims, or with section polars, the form and
/// the hover on `fast` say that it is for the sensitivities alone
/// (crates/volar-cli/tests/sweep_cmd.rs has the program's side).
#[test]
fn the_form_says_when_fast_is_for_the_sensitivities_alone() {
    let data = volar_testdata::workspace_root().join("tests/data/sweepfile");
    let here = data.join("sweep.toml");
    let base = std::fs::read_to_string(&here).unwrap();
    let base = base.replace("\r\n", "\n");
    let trims = "Run case 2 trims, so every point is trimmed exactly: only the sensitivities take the \
                 fast path here.";
    let polars = "With section polars every point is solved exactly: only the sensitivities take the \
                  fast path here.";
    let with_polars = |text: &str| text.replace("case = ", "polars = \"sub.polars\"\ncase = ");
    let two = base.replace("case = 1", "case = 2");
    let both = "Run case 2 trims, so every point is trimmed exactly: only the sensitivities and the \
                mesh errors take the fast path here.";
    let column = "The column CL_mesh_error has every point solved exactly: only the sensitivities \
                  and the mesh errors take the fast path here.";
    let mesh_errors = |text: &str, path: &str| {
        text.replace("\"rudder\"", &format!("\"{path}\""))
            .replace("\"CYb\"", "\"CL_mesh_error\"")
    };
    for (text, want) in [
        (base.clone(), None),
        (two.clone(), Some(trims)),
        (with_polars(&base), Some(polars)),
        (with_polars(&two), Some(trims)),
        (base.replace("case = 1", "case = 9"), None),
        // T3609: and for the mesh errors, where a geometry moves.
        (mesh_errors(&two, "rudder"), Some(trims)),
        (mesh_errors(&two, "Vertical tail.angle"), Some(both)),
        (mesh_errors(&base, "Vertical tail.angle"), Some(column)),
    ] {
        let form = volar_lsp::sweep::sweep_form_at(&text, Some(&here));
        assert_eq!(form["error"], serde_json::Value::Null, "{text}");
        assert_eq!(form["exact_points"], serde_json::json!(want), "{text}");
        let fast = text.replacen("case = ", "fast = true\ncase = ", 1);
        let line = fast.lines().position(|l| l == "fast = true").unwrap();
        let at = lsp_types::Position::new(line as u32, 8);
        let hover = volar_lsp::sweep::sweep_hover_at(&fast, Some(&here), at).unwrap();
        let lsp_types::HoverContents::Markup(said) = hover.contents else {
            panic!("no markup")
        };
        let own = "The sweep solves on the fast path unless `--exact` is given.";
        let all = want.map_or(own.to_string(), |w| format!("{own} {w}"));
        assert_eq!(said.value, all, "{text}");
    }
    let form = volar_lsp::sweep::sweep_form_at(&two, None);
    assert_eq!(form["exact_points"], serde_json::Value::Null, "no path");
}

/// T2374: `case = N` gets the run case's title (tests/data/sweepfile's
/// sub.run: 1 "direct", 2 "trimmed"), with the `case` hover's words as
/// its tooltip; none for case 9, or without a path.
#[test]
fn case_line_shows_the_run_case_title() {
    let data = volar_testdata::workspace_root().join("tests/data/sweepfile");
    let here = data.join("sweep.toml");
    let base = std::fs::read_to_string(&here)
        .unwrap()
        .replace("\r\n", "\n");
    let row = base.lines().position(|l| l.starts_with("case =")).unwrap();
    let all = lsp_types::Range::new(
        lsp_types::Position::new(0, 0),
        lsp_types::Position::new(1000, 0),
    );
    let case_hint = |text: &str, path: Option<&std::path::Path>| {
        volar_lsp::sweep::sweep_inlay_hints_at(text, path, all)
            .into_iter()
            .find(|h| h.position.line as usize == row)
            .map(|h| {
                let label = match h.label {
                    lsp_types::InlayHintLabel::String(s) => s,
                    _ => panic!("a plain label"),
                };
                let tip = match h.tooltip {
                    Some(lsp_types::InlayHintTooltip::String(s)) => s,
                    _ => panic!("a plain tooltip"),
                };
                (h.position.character, label, tip)
            })
    };
    let width = base.lines().nth(row).unwrap().len() as u32;
    assert_eq!(
        case_hint(&base, Some(&here)),
        Some((
            width,
            "direct".to_string(),
            "Run case 1: direct (from sub.run).".to_string()
        ))
    );
    let two = base.replace("case = 1", "case = 2");
    assert_eq!(
        case_hint(&two, Some(&here)),
        Some((
            width,
            "trimmed".to_string(),
            "Run case 2: trimmed; trims alpha, elevator (from sub.run).".to_string()
        ))
    );
    let nine = base.replace("case = 1", "case = 9");
    assert_eq!(case_hint(&nine, Some(&here)), None);
    assert_eq!(case_hint(&base, None), None);
    // The hint repeats the hover's words.
    let hover = volar_lsp::sweep::sweep_hover_at(
        &two,
        Some(&here),
        lsp_types::Position::new(row as u32, width - 1),
    )
    .unwrap();
    let lsp_types::HoverContents::Markup(m) = hover.contents else {
        panic!("markup")
    };
    assert_eq!(m.value, case_hint(&two, Some(&here)).unwrap().2);
}

/// T2376: `model = "..."` gets the model's title, with the model-name
/// hover's words as its tooltip; none for a model that does not read, or
/// without a path.
#[test]
fn model_line_shows_the_model_title() {
    let runs = volar_testdata::runs_dir();
    let dir = std::env::temp_dir().join(format!("volar-model-hint-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs.join("vanilla.avl"), dir.join("vanilla.avl")).unwrap();
    let here = dir.join("t.sweep.toml");
    let text =
        "[sweep]\nmodel = \"vanilla.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n";
    let all = lsp_types::Range::new(
        lsp_types::Position::new(0, 0),
        lsp_types::Position::new(1000, 0),
    );
    let model_hint = |text: &str, path: Option<&std::path::Path>| {
        volar_lsp::sweep::sweep_inlay_hints_at(text, path, all)
            .into_iter()
            .find(|h| h.position.line == 1)
            .map(|h| {
                let label = match h.label {
                    lsp_types::InlayHintLabel::String(s) => s,
                    _ => panic!("a plain label"),
                };
                let tip = match h.tooltip {
                    Some(lsp_types::InlayHintTooltip::String(s)) => s,
                    _ => panic!("a plain tooltip"),
                };
                (h.position.character, label, tip)
            })
    };
    let got = model_hint(text, Some(&here));
    assert_eq!(
        got,
        Some((
            21,
            "Plane Vanilla".to_string(),
            "Plane Vanilla: 3 surfaces, 0 bodies.".to_string()
        ))
    );
    // The tooltip repeats the hover's words.
    let hover =
        volar_lsp::sweep::sweep_hover_at(text, Some(&here), lsp_types::Position::new(1, 12))
            .unwrap();
    let lsp_types::HoverContents::Markup(m) = hover.contents else {
        panic!("markup")
    };
    assert_eq!(m.value, got.unwrap().2);
    assert_eq!(model_hint(text, None), None);
    let gone = text.replace("vanilla.avl", "gone.avl");
    assert_eq!(model_hint(&gone, Some(&here)), None);
    std::fs::write(dir.join("bad.avl"), "not an avl file\n").unwrap();
    let bad = text.replace("vanilla.avl", "bad.avl");
    assert_eq!(model_hint(&bad, Some(&here)), None);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2378: `mass = "..."` and `run = "..."` get the file's item or case
/// count, with the name hover's words as the tooltip; none for a file
/// that does not read.
#[test]
fn mass_and_run_lines_show_their_counts() {
    let runs = volar_testdata::runs_dir();
    let dir = std::env::temp_dir().join(format!("volar-file-hints-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["b737.avl", "b737.mass", "b737.run"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    let here = dir.join("t.sweep.toml");
    let text = "[sweep]\nmodel = \"b737.avl\"\nmass = \"b737.mass\"\nrun = \"b737.run\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n";
    let all = lsp_types::Range::new(
        lsp_types::Position::new(0, 0),
        lsp_types::Position::new(1000, 0),
    );
    let hint = |text: &str, path: Option<&std::path::Path>, line: u32| {
        volar_lsp::sweep::sweep_inlay_hints_at(text, path, all)
            .into_iter()
            .find(|h| h.position.line == line)
            .map(|h| {
                let label = match h.label {
                    lsp_types::InlayHintLabel::String(s) => s,
                    _ => panic!("a plain label"),
                };
                let tip = match h.tooltip {
                    Some(lsp_types::InlayHintTooltip::String(s)) => s,
                    _ => panic!("a plain tooltip"),
                };
                (h.position.character, label, tip)
            })
    };
    let hover = |line: u32, ch: u32| {
        let h =
            volar_lsp::sweep::sweep_hover_at(text, Some(&here), lsp_types::Position::new(line, ch))
                .unwrap();
        let lsp_types::HoverContents::Markup(m) = h.contents else {
            panic!("markup")
        };
        m.value
    };
    let mass = hint(text, Some(&here), 2).unwrap();
    assert_eq!((mass.0, mass.1.as_str()), (18, "11 mass items"));
    assert_eq!(mass.2, hover(2, 10));
    assert!(
        mass.2.starts_with("b737.mass: Lunit = 0.3048 m"),
        "{}",
        mass.2
    );
    let run = hint(text, Some(&here), 3).unwrap();
    assert_eq!((run.0, run.1.as_str()), (16, "1 run case"));
    assert_eq!(run.2, hover(3, 9));
    assert!(run.2.starts_with("b737.run: 1 run case ("), "{}", run.2);
    assert_eq!(hint(text, None, 2), None);
    let gone = text.replace("\"b737.mass\"", "\"gone.mass\"");
    assert_eq!(hint(&gone, Some(&here), 2), None);
    // A run file AVL reads no case from gets no count.
    std::fs::write(dir.join("bad.run"), "x\n").unwrap();
    let bad = text.replace("\"b737.run\"", "\"bad.run\"");
    assert_eq!(hint(&bad, Some(&here), 3), None);
    // T2407: the csv name of a written file counts its rows.
    let out = format!("{text}\n[output]\ncsv = \"o.csv\"\n");
    assert_eq!(hint(&out, Some(&here), 10), None, "not written yet");
    for (body, label) in [
        ("a,b\n1,2\n3,4\n", "2 rows"),
        ("a,b\n1,2\n\n", "1 row"),
        ("a,b\n", "0 rows"),
    ] {
        std::fs::write(dir.join("o.csv"), body).unwrap();
        let csv = hint(&out, Some(&here), 10).unwrap();
        assert_eq!((csv.0, csv.1.as_str()), (13, label));
        let h =
            volar_lsp::sweep::sweep_hover_at(&out, Some(&here), lsp_types::Position::new(10, 8))
                .unwrap();
        let lsp_types::HoverContents::Markup(m) = h.contents else {
            panic!("markup")
        };
        assert_eq!(csv.2, m.value);
    }
    assert_eq!(hint(&out, None, 10), None);
    let empty = out.replace("\"o.csv\"", "\"\"");
    assert_eq!(hint(&empty, Some(&here), 10), None);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2320: a named mass or run file beside a model that has its own
/// companion gets an information note naming both; none when the name is
/// the companion itself, when there is no companion, or no path.
#[test]
fn named_files_beside_a_companion_get_a_note() {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-companion-note-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    for f in ["b737.avl", "b737.mass", "b737.run"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(runs.join("b737.mass"), dir.join("heavy.mass")).unwrap();
    std::fs::copy(runs.join("b737.run"), dir.join("sub/cruise.run")).unwrap();
    let here = dir.join("t.sweep.toml");
    let notes = |text: &str, path: Option<&std::path::Path>| -> Vec<(u32, String)> {
        volar_lsp::sweep::sweep_diagnostics_at(text, path)
            .into_iter()
            .filter(|d| d.severity == Some(lsp_types::DiagnosticSeverity::INFORMATION))
            .filter(|d| d.message.starts_with("`volar sweep` reads "))
            .map(|d| (d.range.start.line, d.message))
            .collect()
    };
    let text = "[sweep]\nmodel = \"b737.avl\"\nmass = \"heavy.mass\"\nrun = \"sub/cruise.run\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n";
    assert_eq!(
        notes(text, Some(&here)),
        [
            (
                2,
                "`volar sweep` reads heavy.mass here, not the model's own b737.mass beside it"
                    .to_string()
            ),
            (
                3,
                "`volar sweep` reads sub/cruise.run here, not the model's own b737.run beside it"
                    .to_string()
            ),
        ]
    );
    // T2434: the form carries the same words for its mass and run fields.
    let form = volar_lsp::sweep::sweep_form_at(text, Some(&here));
    assert_eq!(
        form["companion_notes"],
        serde_json::json!({
            "mass": "`volar sweep` reads heavy.mass here, not the model's own b737.mass beside it",
            "run": "`volar sweep` reads sub/cruise.run here, not the model's own b737.run beside it",
        })
    );
    // Naming the companion itself (also as ./b737.mass): no note.
    let own = text
        .replace("\"heavy.mass\"", "\"./b737.mass\"")
        .replace("\"sub/cruise.run\"", "\"b737.run\"");
    assert!(notes(&own, Some(&here)).is_empty());
    assert_eq!(
        volar_lsp::sweep::sweep_form_at(&own, Some(&here))["companion_notes"],
        serde_json::json!({"mass": null, "run": null})
    );
    // No companion beside the model: no note.
    std::fs::remove_file(dir.join("b737.mass")).unwrap();
    assert_eq!(notes(text, Some(&here)).len(), 1);
    // A named file that does not read gets the error, not the note.
    let gone = text.replace("\"sub/cruise.run\"", "\"sub/gone.run\"");
    assert!(notes(&gone, Some(&here)).is_empty());
    assert!(notes(text, None).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2764: a `lag_pairs` name the model has no surface for is an error on
/// its own line, in `volar sweep`'s words; known names are none.
#[test]
fn lag_pair_names_are_checked_against_the_model() {
    let beside = volar_testdata::runs_dir().join("lag.sweep.toml");
    let text = |pairs: &str| {
        format!(
            "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n\n\
             [output]\ncolumns = [\"roll.re\"]\nrate_terms = true\nlag_pairs = [{pairs}]\n"
        )
    };
    let marks = |t: &str| -> Vec<(u32, String)> {
        volar_lsp::sweep::sweep_diagnostics_at(t, Some(&beside))
            .into_iter()
            .map(|d| (d.range.start.line, d.message))
            .collect()
    };
    assert_eq!(marks(&text("\"Wing:Stab\", \"Wing (YDUP):Fin\"")), []);
    let has =
        "(the model has Wing, Stab, Fin, Fuselage H, Fuselage V Bottom, Fuselage V Top, Nacelle)";
    assert_eq!(
        marks(&text("\"Wing:Stab\",\n \"Wing:Tail\",\n \"wing:Fin\"")),
        [
            (
                11,
                format!("lag pair `Wing:Tail`: no surface is named `Tail` {has}")
            ),
            (
                12,
                format!(
                    "lag pair `wing:Fin`: no surface is named `wing` {has}; did you mean `Wing`?"
                )
            ),
        ]
    );
    // The parser's own refusal comes alone.
    assert_eq!(
        marks(&text("\"Wing\"")),
        [(
            10,
            "a lag pair is \"UPSTREAM:DOWNSTREAM\" surface names, not `Wing`".to_string()
        )]
    );
}

/// T3259, T3277: the columns about one surface or body of the model: offered
/// as you type and in the form, explained on hover, a wrong name marked in
/// `volar sweep`'s words with a quick fix to the one meant.
#[test]
fn part_columns_follow_the_models_surfaces() {
    use lsp_types::Position;
    let beside = volar_testdata::runs_dir().join("wash.sweep.toml");
    let text = |columns: &str| {
        format!(
            "[sweep]\nmodel = \"bd.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0.5]\n\n\
             [output]\ncolumns = [{columns}]\n"
        )
    };
    let of_bd = [
        "downwash(WING)",
        "downwash(Horizontal tail)",
        "downwash(Vertical tail)",
    ];
    let mut every = volar_lsp::sweep::column_names();
    every.extend(of_bd.map(String::from));
    // T3961: and what each surface carries.
    for name in ["WING", "Horizontal tail", "Vertical tail"] {
        every.extend(["shear", "bending"].map(|what| format!("{what}({name})")));
    }
    for name in ["WING", "Horizontal tail", "Vertical tail", "Fuse pod"] {
        every.extend(volar_io::sweep::PART_DERIVATIVES.map(|d| format!("{d}({name})")));
    }
    // T3300: and those about its controls.
    for name in ["elevator", "rudder"] {
        every.extend(volar_io::sweep::CONTROL_DERIVATIVES.map(|d| format!("{d}({name})")));
    }
    // T3944: and what each turns for one g more.
    every.extend(["elevator", "rudder"].map(|name| format!("per_g({name})")));
    // T3155: and the margins of the modes' system.
    every.extend(volar_io::sweep::MARGIN_DERIVATIVES.map(|d| format!("margin({d})")));
    let good = text("\"downwash(Horizontal tail)\", \"CL\"");
    let errors = |t: &str, at: Option<&std::path::Path>| -> Vec<(u32, String)> {
        (sweep_diagnostics_at(t, at).into_iter())
            .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
            .map(|d| (d.range.start.line, d.message))
            .collect()
    };
    assert_eq!(errors(&good, Some(&beside)), []);
    let form = |at: Option<&std::path::Path>| volar_lsp::sweep::sweep_form_at(&good, at);
    assert_eq!(form(Some(&beside))["columns"], json!(every));
    // Without the model no surface is known, and none is refused.
    let none = form(None);
    assert_eq!(none["columns"], json!(volar_lsp::sweep::column_names()));
    let wrong = text("\"downwash(Vertical tial)\",\n  \"downwash(Nacelle)\"");
    assert_eq!(errors(&wrong, None), []);
    let has = "(the model has WING, Horizontal tail, Vertical tail)";
    let marks = [
        (
            8,
            format!(
                "column `downwash(Vertical tial)`: no surface is named `Vertical tial` {has}; \
                 did you mean `Vertical tail`?"
            ),
        ),
        (
            9,
            format!("column `downwash(Nacelle)`: no surface is named `Nacelle` {has}"),
        ),
    ];
    assert_eq!(errors(&wrong, Some(&beside)), marks);
    // T3944: bd's run case has a speed, and allegro has no run file.
    let pull = text("\"CL\",\n  \"maneuver_point\"");
    assert_eq!(errors(&pull, Some(&beside)), []);
    let why = "column `maneuver_point` takes the speed and the weight of a run case of a .run \
               file, and allegro.avl has none (";
    let [(9, told)] = &errors(&pull.replace("bd.avl", "allegro.avl"), Some(&beside))[..] else {
        panic!("one error on the column's line");
    };
    assert!(
        told.starts_with(why) && told.ends_with("allegro.run can't be read)"),
        "{told}"
    );

    // T3941: and no mode without a run case; bd's has all that one takes.
    let modes = text("\"CL\",\n  \"roll.re\", \"spiral.re\"");
    assert_eq!(errors(&modes, Some(&beside)), []);
    let dir = std::env::temp_dir().join(format!("volar-lsp-modes-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (from, to) in [("allegro.avl", "bd.avl"), ("bd.mass", "bd.mass")] {
        std::fs::copy(volar_testdata::runs_dir().join(from), dir.join(to)).unwrap();
    }
    let told = errors(&modes, Some(&dir.join("sweep.toml")));
    std::fs::remove_dir_all(&dir).unwrap();
    let why = "mode column `roll.re` takes the speed, the mass and the inertias of a run case of \
               a .run file, and bd.avl has none (";
    assert!(
        told.iter().any(|(k, m)| *k == 9 && m.starts_with(why)),
        "{told:?}"
    );

    // As you type, each with its meaning.
    let line = "columns = [\"CL\", \"downwash(Ho";
    let typed = text("").replace("columns = []", line);
    let at = Position::new(8, line.len() as u32);
    let items = volar_lsp::sweep::sweep_path_completion(&typed, Some(&beside), at);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, every);
    let meaning = "the flow that `Horizontal tail` gets from the other surfaces and the bodies, \
                   degrees along its own normal (negative for a downwash)";
    let tail = items.iter().find(|i| i.label == of_bd[1]).unwrap();
    assert_eq!(tail.detail.as_deref(), Some(meaning));
    for (column, meaning) in [
        (
            "shear(WING)",
            "the largest shear along the span of `WING`, over q and Sref (Vz/(q*Sref) of volar shear)",
        ),
        (
            "bending(WING)",
            "the largest bending moment along the span of `WING`, most often at its root, over q, Sref and Bref \
             (Mx/(q*Bref*Sref) of volar shear)",
        ),
        (
            "Cma(Fuse pod)",
            "what `Fuse pod` adds to dCm/dalpha, per radian",
        ),
        ("CYb(WING)", "what `WING` adds to dCY/dbeta, per radian"),
        ("Clp(WING)", "what `WING` adds to dCl/d(pb/2V)"),
        ("CDq(WING)", "what `WING` adds to dCD/d(qc/2V)"),
        (
            "Cnr(Vertical tail)",
            "what `Vertical tail` adds to dCn/d(rb/2V)",
        ),
        (
            "Cnd(rudder)",
            "dCn/drudder, per degree of its deflection at a gain of 1",
        ),
        (
            "per_g(rudder)",
            "how many degrees rudder turns for one g more in a pull-up, at the run case's speed \
             and weight (volar derivs --per-g); NaN where it turns next to no pitching moment",
        ),
        (
            "margin(Cm_q)",
            "how many times its value Cm_q has left where a mode turns unstable as it shrinks \
             (volar modes --margins 1,0); NaN where none does",
        ),
    ] {
        assert_eq!(volar_lsp::sweep::column_meaning(column), meaning);
    }
    let hover = volar_lsp::sweep::sweep_hover_at(&good, Some(&beside), Position::new(8, 20));
    let Some(lsp_types::HoverContents::Markup(m)) = hover.map(|h| h.contents) else {
        panic!("no hover");
    };
    assert_eq!(m.value, format!("**{}**: {meaning}.", of_bd[1]));

    // T3155: a margin needs a mass file, as a mode column does, and its derivative.
    let margin = text("\"margin(Cm_q)\",\n  \"margin(Cm_Q)\"");
    let wrong_name = [(
        9,
        "column `margin(Cm_Q)`: no derivative is named `Cm_Q` (there are CX, CY, CZ, Cl, Cm and \
         Cn by u, v, w, p, q and r: CX_u to Cn_r); did you mean `Cm_q`?"
            .to_string(),
    )];
    assert_eq!(errors(&margin, Some(&beside)), wrong_name);
    assert_eq!(errors(&margin, None), []);
    let bare = std::env::temp_dir().join(format!("volar-margins-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&bare).unwrap();
    for file in ["bd.avl", "bd.run"] {
        std::fs::copy(volar_testdata::runs_dir().join(file), bare.join(file)).unwrap();
    }
    let massless = errors(
        &text("\"CL\", \"margin(Cm_q)\""),
        Some(&bare.join("wash.sweep.toml")),
    );
    std::fs::remove_dir_all(&bare).unwrap();
    let needs = "mode column `margin(Cm_q)` needs a mass file (the system's mass and inertia)";
    assert_eq!(massless, [(8, needs.to_string())]);
    let etkin = text("\"margin(Cm_q)\"") + "approximate = true\n";
    let refused = "`approximate = true` can't go with the column `margin(Cm_q)`";
    assert_eq!(errors(&etkin, Some(&beside)), [(9, refused.to_string())]);

    // A part of a derivative: the bodies are named too.
    let part = text("\"Cma(Fuse pd)\"");
    let mark = format!(
        "column `Cma(Fuse pd)`: no surface or body is named `Fuse pd` {}; did you mean `Fuse pod`?",
        has.replace(')', ", Fuse pod)")
    );
    assert_eq!(errors(&part, Some(&beside)), [(8, mark)]);
    assert_eq!(errors(&part, None), []);
    let part = text("\"Cmd(elevatr)\"");
    let mark = "column `Cmd(elevatr)`: no control is named `elevatr` (the model has elevator, \
                rudder); did you mean `elevator`?";
    assert_eq!(errors(&part, Some(&beside)), [(8, mark.to_string())]);

    // The fix writes the name meant.
    let uri = volar_lsp::diagnostics::path_to_uri(&beside).unwrap();
    let fixes = volar_lsp::sweep::sweep_fixes(&wrong, &uri, Some(&beside), 8, 9);
    let named: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(named, ["Change to `downwash(Vertical tail)`"]);
    assert_eq!(
        fixes[0].diagnostics.as_ref().unwrap()[0].message,
        marks[0].1
    );
}

/// T2765: `rate_terms = true` on a model without a wake lag (b737, one
/// `COMPONENT`) is marked on its line; not with `lag_pairs`, on plane, or
/// with the rate terms off.
#[test]
fn rate_terms_without_a_wake_lag_are_noted() {
    let beside = volar_testdata::runs_dir().join("lag.sweep.toml");
    let marks = |model: &str, options: &str| -> Vec<(u32, String)> {
        let text = format!(
            "[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n\n\
             [output]\ncolumns = [\"roll.re\"]\n{options}"
        );
        volar_lsp::sweep::sweep_diagnostics_at(&text, Some(&beside))
            .into_iter()
            .map(|d| {
                assert_eq!(d.severity, Some(lsp_types::DiagnosticSeverity::INFORMATION));
                (d.range.start.line, d.message)
            })
            .collect()
    };
    let note = "all 11 surfaces of the model share COMPONENT 1, so rate_terms finds no wake lag \
                between them; add lag_pairs = [\"Wing:Stab\", \"Wing:Fin\"]";
    // T2770: with `lag`, which can't stand beside `lag_pairs`.
    let instead = note.replace("add lag_pairs", "give lag_pairs") + " in place of lag";
    for (options, line, note) in [
        ("rate_terms = true\n", 9, note),
        ("approximate = true\n  rate_terms=true\n", 10, note),
        ("lag = \"along\"\nrate_terms = true\n", 10, &instead),
    ] {
        assert_eq!(
            marks("b737.avl", options),
            [(line, note.to_string())],
            "{options}"
        );
    }
    for (model, options) in [
        (
            "b737.avl",
            "rate_terms = true\nlag_pairs = [\"Wing:Stab\"]\n",
        ),
        ("b737.avl", "rate_terms = false\n"),
        ("b737.avl", ""),
        ("plane.avl", "rate_terms = true\n"),
        ("hershey.avl", "rate_terms = true\n"),
    ] {
        let d = marks_of(&beside, model, options);
        assert!(
            d.iter().all(|m| !m.contains("wake lag")),
            "{model} {options}: {d:?}"
        );
    }
}

/// T3329: a base run case without its `X_cg` line, though the model gives
/// `Xref`, is marked on the `case` line, else on `run`'s, else on `model`'s,
/// and the form's answer has the same words; nothing with that line, with
/// `X_cg` swept or for a case the run file does not have.
#[test]
fn what_the_base_case_leaves_out_is_noted() {
    let dir = std::env::temp_dir().join(format!("volar-form-out-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let runs = volar_testdata::runs_dir();
    for name in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs.join(name), dir.join(name)).unwrap();
    }
    // The third case alone has no `X_cg` line; in own.run every case has one.
    let whole = std::fs::read_to_string(runs.join("vanilla.run")).unwrap();
    std::fs::write(dir.join("own.run"), &whole).unwrap();
    let (mut case, mut start, mut cut) = (0, 0, String::new());
    for (k, line) in whole.lines().enumerate() {
        if line.starts_with(" Run case") {
            case += 1;
            if case == 3 {
                start = k + 1;
            }
        }
        if case != 3 || !line.starts_with(" X_cg") {
            cut += line;
            cut.push('\n');
        }
    }
    for name in ["vanilla.run", "cut.run"] {
        std::fs::write(dir.join(name), &cut).unwrap();
    }
    // The same with the first case cut, for a sweep file without a `case`.
    let first: String = whole.replacen(" X_cg ", " none ", 1);
    std::fs::write(dir.join("first.run"), &first).unwrap();
    std::fs::copy(runs.join("vanilla.avl"), dir.join("first.avl")).unwrap();
    let here = dir.join("s.sweep.toml");
    let of = |keys: &str, path: &str| {
        let text = format!("[sweep]\n{keys}\n[[parameter]]\npath = \"{path}\"\nvalues = [0.1]\n");
        let form = volar_lsp::sweep::sweep_form_at(&text, Some(&here));
        assert_eq!(form["error"], Value::Null, "{form}");
        let marks: Vec<(u32, String)> = volar_lsp::sweep::sweep_diagnostics_at(&text, Some(&here))
            .into_iter()
            .filter(|d| d.message.contains(" line; AVL 3.52 takes 0 there"))
            .map(|d| {
                assert_eq!(d.severity, Some(lsp_types::DiagnosticSeverity::INFORMATION));
                (d.range.start.line, d.message)
            })
            .collect();
        (marks, form["left_out"].clone())
    };
    let words = |case: usize| {
        format!("run case {case} has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 0.5")
    };
    let top = 1 + whole
        .lines()
        .position(|l| l.starts_with(" Run case"))
        .unwrap();
    for (keys, row, case, line) in [
        ("model = \"vanilla.avl\"\ncase = 3", 2, 3, start),
        (
            "case = 3\nmodel = \"vanilla.avl\"\nrun = \"cut.run\"",
            1,
            3,
            start,
        ),
        ("model = \"vanilla.avl\"\nrun = \"first.run\"", 2, 1, top),
        ("model = \"first.avl\"", 1, 1, top),
    ] {
        let want = json!({"line": line, "message": words(case)});
        assert_eq!(of(keys, "beta"), (vec![(row, words(case))], want), "{keys}");
        assert_eq!(of(keys, "X_cg"), (Vec::new(), Value::Null), "{keys}");
    }
    for keys in [
        "model = \"vanilla.avl\"",
        "model = \"vanilla.avl\"\nrun = \"own.run\"\ncase = 3",
        "model = \"vanilla.avl\"\ncase = 9",
        "model = \"gone.avl\"\nrun = \"cut.run\"\ncase = 3",
        "model = \"vanilla.avl\"\nrun = \"gone.run\"\ncase = 3",
    ] {
        assert_eq!(of(keys, "beta"), (Vec::new(), Value::Null), "{keys}");
    }
    // Without a path nothing is known about the files.
    let text = "[sweep]\nmodel = \"vanilla.avl\"\ncase = 3\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n";
    assert_eq!(
        volar_lsp::sweep::sweep_form_at(text, None)["left_out"],
        Value::Null
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3940: the form's `case_notes` and the marks at the same line name a base
/// case's center of gravity far outside the airplane, less the coordinates that
/// the sweep sets, and, with mode columns, inertias that no solid body has.
#[test]
fn the_base_case_says_what_is_odd_about_it() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-odd-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let runs = volar_testdata::runs_dir();
    for f in ["plane.avl", "plane.mass"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(runs.join("plane.run")).unwrap();
    let odd: String = (run.lines())
        .map(|l| match l.split('=').next().unwrap().trim() {
            "X_cg" => " X_cg = 24.63\n".into(),
            "Izz" => " Izz = 4\n".into(),
            _ => format!("{l}\n"),
        })
        .collect();
    std::fs::write(dir.join("odd.run"), &odd).unwrap();
    std::fs::write(dir.join("plane.run"), &run).unwrap();
    let start = 1 + odd
        .lines()
        .position(|l| l.starts_with(" Run case"))
        .unwrap();
    let here = dir.join("s.sweep.toml");
    let of = |run: &str, path: &str, column: &str| {
        let text = format!(
            "[sweep]\nmodel = \"plane.avl\"\nrun = \"{run}\"\n[[parameter]]\npath = \"{path}\"\n\
             values = [0.1]\n[output]\ncolumns = [\"{column}\"]\n"
        );
        let form = volar_lsp::sweep::sweep_form_at(&text, Some(&here));
        let notes: Vec<String> = (form["case_notes"].as_array().unwrap().iter())
            .map(|n| {
                assert_eq!(n["line"], start);
                n["message"].as_str().unwrap().to_string()
            })
            .collect();
        let marks: Vec<String> = volar_lsp::sweep::sweep_diagnostics_at(&text, Some(&here))
            .into_iter()
            .filter(|d| d.message.starts_with("run case 1: "))
            .map(|d| {
                assert_eq!(d.severity, Some(lsp_types::DiagnosticSeverity::INFORMATION));
                assert_eq!(d.range.start.line, 2, "the `run` line");
                d.message
            })
            .collect();
        assert_eq!(marks, notes);
        notes
    };
    let far = "run case 1: X_cg 24.63 is far outside the airplane, which lies between x = -0.25 \
               and 6.3: is it in other units than the .avl file's?";
    let body = "run case 1: Izz 4 is over Ixx + Iyy = 2.1009, which no body's is: are two of them \
                exchanged, or is one missing or in other units?";
    for (run, path, column, want) in [
        ("odd.run", "alpha", "roll.re", &[far, body][..]),
        ("odd.run", "alpha", "CL", &[far]),
        ("odd.run", "X_cg", "roll.re", &[body]),
        ("odd.run", "X_cg", "CL", &[]),
        ("plane.run", "alpha", "roll.re", &[]),
    ] {
        assert_eq!(of(run, path, column), want, "{run}, {path}, {column}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T4058: the form's `reference_doubts` and the marks on the `model` line name
/// an area and a span that are not the model's, in `volar check`'s words.
#[test]
fn the_model_says_whose_its_reference_size_is() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-size-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let here = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"w.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [1]\n";
    for (size, count) in [("8 1 8", 0), ("4 1 8", 1), ("4 1 4", 2), ("800 10 80", 1)] {
        // The point is the run case's: none of the note on one far away.
        let model = format!(
            "W\n0\n0 0 0\n{size}\n500 0 0\nSURFACE\nW\n4 1 10 0\nYDUPLICATE\n0\n\
             SECTION\n0 0 0 1 2\nSECTION\n0 4 0 1 2\n"
        );
        std::fs::write(dir.join("w.avl"), &model).unwrap();
        let file = volar_io::avl::parse_avl(&model).unwrap();
        let notes = volar_geom::reference_size::ReferenceDoubt::of_size(&file);
        let notes: Vec<String> = notes.iter().map(ToString::to_string).collect();
        assert_eq!(notes.len(), count, "{size}");
        let form = volar_lsp::sweep::sweep_form_at(text, Some(&here));
        assert_eq!(form["reference_doubts"], serde_json::json!(notes), "{size}");
        let marks = volar_lsp::sweep::sweep_diagnostics_at(text, Some(&here));
        let marks: Vec<_> = (marks.iter())
            .filter(|d| d.message.contains("ref "))
            .inspect(|d| {
                assert_eq!(d.severity, Some(lsp_types::DiagnosticSeverity::INFORMATION));
                assert_eq!(d.range.start.line, 1, "the `model` line");
            })
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(marks, notes, "{size}");
    }
    // Without a path there is no model to read.
    let form = volar_lsp::sweep::sweep_form_at(text, None);
    assert_eq!(form["reference_doubts"], serde_json::json!([]));
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3969: the form's `split_wings` and the marks on the `model` line name the
/// model's surfaces that meet but stand in different components.
#[test]
fn the_model_says_which_surfaces_weaken_each_other() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-split-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let here = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"w.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [1]\n";
    let want = "In and Out meet at their ends but stand in components 1 and 3, so AVL's vortex \
                cores weaken what they do to each other there; `COMPONENT` 1 in each joins them";
    for (own, notes) in [("", vec![want]), ("COMPONENT\n1\n", vec![])] {
        let panel = |name: &str, a: u8, b: u8| {
            format!(
                "SURFACE\n{name}\n4 1 10 0\n{own}YDUPLICATE\n0\nSECTION\n0 {a} 0 1 2\nSECTION\n0 {b} 0 1 2\n"
            )
        };
        let panels = [panel("In", 0, 2), panel("Out", 2, 4)].concat();
        let model = format!("W\n0\n0 0 0\n8 1 8\n0.1 0 0\n{panels}");
        std::fs::write(dir.join("w.avl"), model).unwrap();
        let form = volar_lsp::sweep::sweep_form_at(text, Some(&here));
        assert_eq!(form["split_wings"], serde_json::json!(notes));
        let marks = volar_lsp::sweep::sweep_diagnostics_at(text, Some(&here));
        let marks: Vec<_> = (marks.iter())
            .filter(|d| d.message.contains(" meet at their ends "))
            .inspect(|d| {
                assert_eq!(d.severity, Some(lsp_types::DiagnosticSeverity::INFORMATION));
                assert_eq!(d.range.start.line, 1, "the `model` line");
            })
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(marks, notes);
    }
    // Without a path there is no model to read.
    assert_eq!(
        volar_lsp::sweep::sweep_form_at(text, None)["split_wings"],
        serde_json::json!([])
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3330: the quick fix on that mark makes the edit that T3320's makes in the
/// run file, in the run file the sweep reads, and the mark is gone; none off
/// the mark's line, without a mark, or while the run file's editor has
/// changes that are not saved.
#[test]
fn what_the_base_case_leaves_out_is_filled_in_from_the_sweep_file() {
    let dir = std::env::temp_dir().join(format!("volar-t3330-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let runs = volar_testdata::runs_dir();
    for name in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs.join(name), dir.join(name)).unwrap();
    }
    let whole = std::fs::read_to_string(runs.join("vanilla.run")).unwrap();
    let cut = whole
        .replace("\r\n", "\n")
        .replacen(" X_cg      =  0.650000", "", 1);
    assert_ne!(cut, whole);
    let mass = "Lunit = 0.3048 m\nMunit = 1 kg\nTunit = 1 s\n1 0 0 0 1 1 1\n";
    std::fs::write(dir.join("sub/light.mass"), mass).unwrap();
    let uri_of = |p: &std::path::Path| volar_lsp::diagnostics::path_to_uri(p).unwrap();
    let ask = |s: &mut Server, uri: &lsp_types::Uri, row: u32| -> Vec<Value> {
        let answer = s.handle_request(Request::new(
            RequestId::from(7),
            "textDocument/codeAction".to_string(),
            json!({
                "textDocument": {"uri": uri},
                "range": {"start": {"line": row, "character": 0}, "end": {"line": row, "character": 0}},
                "context": {"diagnostics": []}
            }),
        ));
        serde_json::from_value(answer.response_result.unwrap()).unwrap()
    };
    let show = |s: &mut Server, uri: &lsp_types::Uri, language: &str, text: &str| {
        s.handle_notification(lsp_server::Notification::new(
            "textDocument/didOpen".to_string(),
            json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
        ));
    };
    let title = "Add X_cg = 0.5 from the .avl file";
    for (keys, row, run) in [
        ("model = \"vanilla.avl\"", 1, "vanilla.run"),
        (
            "model = \"vanilla.avl\"\nmass = \"sub/light.mass\"\nrun = \"sub/../sub/own.run\"",
            3,
            "sub/own.run",
        ),
    ] {
        let run = dir.join(run);
        let (sweep, run_uri) = (dir.join("s.sweep.toml"), uri_of(&run));
        let text = |path: &str| {
            format!("[sweep]\n{keys}\n[[parameter]]\npath = \"{path}\"\nvalues = [0.1]\n")
        };
        std::fs::write(&run, &cut).unwrap();
        std::fs::write(&sweep, text("beta")).unwrap();
        let sweep_uri = uri_of(&sweep);
        let mut s = Server::new();
        show(&mut s, &sweep_uri, SWEEP_LANGUAGE, &text("beta"));
        let fixes = ask(&mut s, &sweep_uri, row);
        assert_eq!(fixes.len(), 1, "{fixes:?}");
        let name = run.file_name().unwrap().to_str().unwrap();
        assert_eq!(fixes[0]["title"], json!(format!("{title} to {name}")));
        assert_eq!(fixes[0]["isPreferred"], json!(true));
        let mark = &fixes[0]["diagnostics"];
        assert_eq!(mark.as_array().unwrap().len(), 1);
        assert_eq!(mark[0]["range"]["start"]["line"], json!(row));
        for other in (0..7).filter(|r| *r != row) {
            assert_eq!(ask(&mut s, &sweep_uri, other), Vec::<Value>::new());
        }
        // T3320's fix beside a model of the same name.
        let beside = dir.join("vanilla.run");
        let at = cut
            .lines()
            .position(|l| l.starts_with(" Run case"))
            .unwrap() as u32;
        let own = volar_lsp::run::run_fill_left_out(&cut, &run_uri, Some(&beside), at).unwrap();
        assert_eq!(own.title, title);
        assert_eq!(fixes[0]["edit"], serde_json::to_value(&own.edit).unwrap());
        // With the run file open as it is saved: the same; with a change: none.
        show(&mut s, &run_uri, "avl-run", &cut);
        assert_eq!(ask(&mut s, &sweep_uri, row), fixes);
        let mut s = Server::new();
        show(&mut s, &sweep_uri, SWEEP_LANGUAGE, &text("beta"));
        show(&mut s, &run_uri, "avl-run", &format!("{cut}\n"));
        assert_eq!(ask(&mut s, &sweep_uri, row), Vec::<Value>::new());
        // A sweep of `X_cg` has no mark.
        let mut s = Server::new();
        show(&mut s, &sweep_uri, SWEEP_LANGUAGE, &text("X_cg"));
        assert_eq!(ask(&mut s, &sweep_uri, row), Vec::<Value>::new());
        // The mark is gone after the edit.
        std::fs::write(&run, applied(&cut, &own)).unwrap();
        let mut s = Server::new();
        show(&mut s, &sweep_uri, SWEEP_LANGUAGE, &text("beta"));
        assert_eq!(ask(&mut s, &sweep_uri, row), Vec::<Value>::new());
        let marks = volar_lsp::sweep::sweep_diagnostics_at(&text("beta"), Some(&sweep));
        assert!(
            marks.iter().all(|d| !d.message.contains("has no")),
            "{marks:?}"
        );
        std::fs::write(dir.join("vanilla.run"), &whole).unwrap();
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// `text` with the one edit of `action`.
fn applied(text: &str, action: &lsp_types::CodeAction) -> String {
    let v = serde_json::to_value(action).unwrap();
    let changes = v["edit"]["changes"].as_object().unwrap();
    let edits: Vec<lsp_types::TextEdit> = changes
        .values()
        .flat_map(|e| serde_json::from_value::<Vec<lsp_types::TextEdit>>(e.clone()).unwrap())
        .collect();
    assert_eq!(edits.len(), 1);
    let at = |p: lsp_types::Position| -> usize {
        let row: usize = text
            .split_inclusive('\n')
            .take(p.line as usize)
            .map(str::len)
            .sum();
        // A position counts UTF-16 units.
        let mut units = 0;
        let before = text[row..].chars().take_while(|c| {
            units += c.len_utf16();
            units <= p.character as usize
        });
        row + before.map(char::len_utf8).sum::<usize>()
    };
    let (a, b) = (at(edits[0].range.start), at(edits[0].range.end));
    format!("{}{}{}", &text[..a], edits[0].new_text, &text[b..])
}

/// T2771: the form's answer carries the mark's words and the names its button
/// fills in, the same ones the quick fix writes; `null` without the mark,
/// and no names when one can't stand in the list.
#[test]
fn the_form_names_the_missing_wake_lag() {
    let dir = std::env::temp_dir().join(format!("volar-form-lag-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let runs = volar_testdata::runs_dir();
    for name in ["b737.avl", "plane.avl"] {
        std::fs::copy(runs.join(name), dir.join(name)).unwrap();
    }
    // The same airplane with a comma in the wing's name.
    let model = std::fs::read(runs.join("b737.avl")).unwrap();
    let model = volar_io::text::decode(&model).text.replace("\r\n", "\n");
    assert_eq!(model.matches("\nWing \n").count(), 1);
    let comma = model.replace("\nWing \n", "\nWing, main\n");
    std::fs::write(dir.join("comma.avl"), comma).unwrap();
    let here = dir.join("lag.sweep.toml");
    let of = |model: &str, options: &str| {
        let text = format!(
            "[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
             [output]\ncolumns = [\"roll.re\"]\n{options}"
        );
        let form = volar_lsp::sweep::sweep_form_at(&text, Some(&here));
        assert_eq!(form["error"], Value::Null, "{form}");
        let marks = volar_lsp::sweep::sweep_diagnostics_at(&text, Some(&here));
        let mark = marks.iter().find(|d| d.message.contains("no wake lag"));
        assert_eq!(
            form["no_wake_lag"]["message"].as_str(),
            mark.map(|d| d.message.as_str())
        );
        form["no_wake_lag"].clone()
    };
    let pairs = json!(["Wing:Stab", "Wing:Fin"]);
    assert_eq!(of("b737.avl", "rate_terms = true\n")["lag_pairs"], pairs);
    let lagged = of("b737.avl", "rate_terms = true\nlag = \"x\"\n");
    assert_eq!(lagged["lag_pairs"], pairs);
    assert!(
        lagged["message"]
            .as_str()
            .unwrap()
            .ends_with(" in place of lag")
    );
    let nameless = of("comma.avl", "rate_terms = true\n");
    assert_eq!(nameless["lag_pairs"], Value::Null);
    assert!(
        nameless["message"]
            .as_str()
            .unwrap()
            .contains("COMPONENT of their own")
    );
    for (model, options) in [
        ("b737.avl", ""),
        ("b737.avl", "rate_terms = false\n"),
        (
            "b737.avl",
            "rate_terms = true\nlag_pairs = [\"Wing:Stab\"]\n",
        ),
        ("plane.avl", "rate_terms = true\n"),
        ("gone.avl", "rate_terms = true\n"),
    ] {
        assert_eq!(of(model, options), Value::Null, "{model} {options}");
    }
    // An unsaved document knows no model.
    let text = "[sweep]\nmodel = \"b737.avl\"\n[output]\ncolumns = [\"roll.re\"]\nrate_terms = true\n\
                [[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let form = volar_lsp::sweep::sweep_form_at(text, None);
    assert_eq!(
        (&form["error"], &form["no_wake_lag"]),
        (&Value::Null, &Value::Null)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2770: the mark's quick fix adds the `lag_pairs` line it names (in place
/// of `lag`, which it can't stand beside), names the mark and takes it away;
/// the rest of the file stays, CRLF line ends and an end without a break
/// too. None off the line, without the mark, or for a name the list can't
/// hold.
#[test]
fn a_missing_wake_lag_has_a_quick_fix() {
    let here = volar_testdata::runs_dir().join("lag.sweep.toml");
    let uri: lsp_types::Uri = "file:///w/lag.sweep.toml".parse().unwrap();
    let head = "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n\n\
                [output]\ncolumns = [\"roll.re\"]\n";
    let key = "lag_pairs = [\"Wing:Stab\", \"Wing:Fin\"]";
    let add = format!("Add `{key}`");
    let replace = format!("Replace `lag` with `{key}`");
    let fixes =
        |text: &str, line: u32| volar_lsp::sweep::sweep_fixes(text, &uri, Some(&here), line, line);
    for (options, row, title, want) in [
        (
            "rate_terms = true\napproximate = true\n",
            9,
            &add,
            format!("rate_terms = true\n{key}\napproximate = true\n"),
        ),
        (
            "  rate_terms = true # why",
            9,
            &add,
            format!("  rate_terms = true # why\n  {key}"),
        ),
        (
            "  lag = \"along\"  # was x\nrate_terms = true\n",
            10,
            &replace,
            format!("  {key}  # was x\nrate_terms = true\n"),
        ),
        (
            "rate_terms = true\nlag = \"x\"\n",
            9,
            &replace,
            format!("rate_terms = true\n{key}\n"),
        ),
    ] {
        for end in ["\n", "\r\n"] {
            let text = format!("{head}{options}").replace('\n', end);
            let got = fixes(&text, row);
            assert_eq!(got.len(), 1, "{text}");
            assert_eq!(&got[0].title, title);
            assert_eq!(got[0].is_preferred, Some(true));
            assert_eq!(got[0].kind, Some(lsp_types::CodeActionKind::QUICKFIX));
            let marks = sweep_diagnostics_at(&text, Some(&here));
            assert_eq!(marks.len(), 1, "{marks:?}");
            assert_eq!(got[0].diagnostics.as_ref(), Some(&marks));
            let fixed = applied(&text, &got[0]);
            assert_eq!(fixed, format!("{head}{want}").replace('\n', end));
            assert_eq!(sweep_diagnostics_at(&fixed, Some(&here)), []);
            assert!(fixes(&fixed, row).is_empty());
            // Only on the marked line.
            for line in (0..11).filter(|&l| l != row) {
                assert!(fixes(&text, line).is_empty(), "line {line}");
            }
        }
    }
    // No mark, no fix.
    let plane = format!("{head}rate_terms = true\n").replace("b737", "plane");
    assert!(fixes(&plane, 9).is_empty());
    assert!(fixes(&format!("{head}rate_terms = false\n"), 9).is_empty());
    // A surface name with a colon: the mark says it in words, without a fix.
    let dir = std::env::temp_dir().join(format!("volar-lsp-lag-fix-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let surface = |name: &str, x: f64, tip: f64| {
        format!(
            "SURFACE\n{name}\n4 1. 6 1.\nCOMPONENT\n1\nSECTION\n{x} -{tip} 0. 1. 0.\nSECTION\n{x} {tip} 0. 1. 0.\n"
        )
    };
    let avl = format!(
        "M\n0.0\n0 0 0.0\n10. 1. 10.\n0. 0. 0.\n0.\n{}{}",
        surface("Wing", 0.0, 5.0),
        surface("Tail:left", 6.0, 2.0)
    );
    std::fs::write(dir.join("b737.avl"), avl).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("b737.mass"),
        dir.join("b737.mass"),
    )
    .unwrap();
    let there = dir.join("s.toml");
    let text = format!("{head}rate_terms = true\n");
    let marks = sweep_diagnostics_at(&text, Some(&there));
    assert!(
        marks
            .iter()
            .any(|m| m.message.contains("COMPONENT of their own")),
        "{marks:?}"
    );
    assert!(volar_lsp::sweep::sweep_fixes(&text, &uri, Some(&there), 9, 9).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// T2699: a wake lag without its rate terms has two quick fixes, one that
/// writes `rate_terms = true` (over the value there, else above the lag)
/// and one that takes the lag out; every other line stays, and the file is
/// then without that mark.
#[test]
fn a_lag_without_rate_terms_has_quick_fixes() {
    let uri: lsp_types::Uri = "file:///w/lag.sweep.toml".parse().unwrap();
    let head =
        "[sweep]\nmodel = \"plane.avl\" # é𝒙\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n\n";
    let fixes = |text: &str, line| volar_lsp::sweep::sweep_fixes(text, &uri, None, line, line);
    // The options, the lag's line from [output] on, its key, and both files.
    for (options, row, key, written, removed) in [
        (
            "columns = [\"CL\"]\nlag = \"along\"\napproximate = true\n",
            2,
            "lag",
            "columns = [\"CL\"]\nrate_terms = true\nlag = \"along\"\napproximate = true\n",
            "columns = [\"CL\"]\napproximate = true\n",
        ),
        (
            "rate_terms = false # 𝒙 off\n\n  lag = \"x\" # why\ncolumns = [\"CL\"]\n",
            3,
            "lag",
            "rate_terms = true # 𝒙 off\n\n  lag = \"x\" # why\ncolumns = [\"CL\"]\n",
            "rate_terms = false # 𝒙 off\n\ncolumns = [\"CL\"]\n",
        ),
        (
            "columns = [\"CL\"]\n  lag_pairs = [\n    \"Wing:Stab\",\n  ] # both\n# end\n",
            2,
            "lag_pairs",
            "columns = [\"CL\"]\n  rate_terms = true\n  lag_pairs = [\n    \"Wing:Stab\",\n  ] # both\n# end\n",
            "columns = [\"CL\"]\n# end\n",
        ),
        // The file's last line, without a break; the value below the lag.
        (
            "columns = [\"CL\"]\nlag = \"x\"",
            2,
            "lag",
            "columns = [\"CL\"]\nrate_terms = true\nlag = \"x\"",
            "columns = [\"CL\"]",
        ),
        (
            "\tlag = \"x\"\ncolumns = [\"CL\"]\nrate_terms = false",
            1,
            "lag",
            "\tlag = \"x\"\ncolumns = [\"CL\"]\nrate_terms = true",
            "columns = [\"CL\"]\nrate_terms = false",
        ),
    ] {
        for end in ["\n", "\r\n"] {
            let whole = |o: &str| format!("{head}[output]\n{o}").replace('\n', end);
            let (text, row) = (whole(options), 7 + row);
            let marks = sweep_diagnostics_at(&text, None);
            assert_eq!(marks.len(), 1, "{marks:?}");
            let message = format!("`{key}` needs `rate_terms = true`");
            assert!(marks[0].message.contains(&message), "{marks:?}");
            assert_eq!(marks[0].range.start.line, row);
            let got = fixes(&text, row);
            let titles: Vec<&str> = got.iter().map(|f| f.title.as_str()).collect();
            let remove = format!("Remove `{key}`");
            assert_eq!(titles, ["Write `rate_terms = true`", remove.as_str()]);
            assert_eq!(got[0].is_preferred, Some(true));
            assert_eq!(got[1].is_preferred, None);
            for (fix, want) in got.iter().zip([written, removed]) {
                assert_eq!(fix.kind, Some(lsp_types::CodeActionKind::QUICKFIX));
                assert_eq!(fix.diagnostics.as_ref(), Some(&marks));
                let fixed = applied(&text, fix);
                assert_eq!(fixed, whole(want));
                assert_eq!(sweep_diagnostics_at(&fixed, None), [], "{fixed}");
                assert!(fixes(&fixed, row).is_empty());
            }
            // Only on the marked line.
            for line in (0..14).filter(|&l| l != row) {
                assert!(fixes(&text, line).is_empty(), "line {line}");
            }
        }
    }
    // The whole table in one line: no fix, and no panic.
    let text = "output = { columns = [\"CL\"], lag = \"x\" }\n[sweep]\nmodel = \"plane.avl\"\n\n\
                [[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n";
    assert!(
        sweep_diagnostics_at(text, None)[0]
            .message
            .contains("`lag` needs")
    );
    assert!(fixes(text, 0).is_empty());
}

/// T2938: `lag` beside `lag_pairs` has a quick fix that takes either out,
/// and `hq_category` or `hq_class` alone one that writes the other below it
/// for each value `volar modes --levels` knows; every other line stays byte
/// for byte, and the file is then without that mark.
#[test]
fn output_keys_that_need_or_exclude_another_have_quick_fixes() {
    let uri: lsp_types::Uri = "file:///w/keys.sweep.toml".parse().unwrap();
    let head =
        "[sweep]\nmodel = \"plane.avl\" # é𝒙\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n\n";
    let fixes = |text: &str, line| volar_lsp::sweep::sweep_fixes(text, &uri, None, line, line);
    let written = |key: &str, values: &[&str], file: &str| -> Vec<(String, String)> {
        let of = |v: &&str| {
            let set = format!("{key} = \"{v}\"");
            (format!("Write `{set}`"), file.replace("@", &set))
        };
        values.iter().map(of).collect()
    };
    let removed = |a: &str, b: &str| {
        vec![
            ("Remove `lag_pairs`".to_string(), a.to_string()),
            ("Remove `lag`".to_string(), b.to_string()),
        ]
    };
    let classes = ["I", "IIL", "IIC", "III", "IV"];
    let categories = ["A", "B", "C"];
    let not_both = "give `lag` or `lag_pairs`, not both";
    let needs_class = "`hq_category` needs `hq_class`";
    let needs_category = "`hq_class` needs `hq_category`";
    // The options, the marked line from [output] on, its message, and each fix's title and file.
    for (options, row, message, want) in [
        (
            "rate_terms = true\nlag = \"x\" # one\nlag_pairs = [\n  \"WING:STAB\", # 𝒙\n] # two\ncolumns = [\"CL\"]\n",
            3,
            not_both,
            removed(
                "rate_terms = true\nlag = \"x\" # one\ncolumns = [\"CL\"]\n",
                "rate_terms = true\nlag_pairs = [\n  \"WING:STAB\", # 𝒙\n] # two\ncolumns = [\"CL\"]\n",
            ),
        ),
        // The pairs first, and the lag the file's last line without a break.
        (
            "  lag_pairs = [\"WING:STAB\"]\nrate_terms = true\n\nlag = \"along\"",
            1,
            not_both,
            removed(
                "rate_terms = true\n\nlag = \"along\"",
                "  lag_pairs = [\"WING:STAB\"]\nrate_terms = true\n",
            ),
        ),
        (
            "columns = [\"CL\"]\n  hq_category = \"B\" # é𝒙\napproximate = true\n",
            2,
            needs_class,
            written(
                "hq_class",
                &classes,
                "columns = [\"CL\"]\n  hq_category = \"B\" # é𝒙\n  @\napproximate = true\n",
            ),
        ),
        (
            "columns = [\"sp_level\"]\nhq_category = \"A\"",
            2,
            needs_class,
            written(
                "hq_class",
                &classes,
                "columns = [\"sp_level\"]\nhq_category = \"A\"\n@",
            ),
        ),
        (
            "\thq_class = \"IV\"\ncolumns = [\"CL\"]\n",
            1,
            needs_category,
            written(
                "hq_category",
                &categories,
                "\thq_class = \"IV\"\n\t@\ncolumns = [\"CL\"]\n",
            ),
        ),
    ] {
        for end in ["\n", "\r\n"] {
            let whole = |o: &str| format!("{head}[output]\n{o}").replace('\n', end);
            let (text, row) = (whole(options), 7 + row);
            let marks = sweep_diagnostics_at(&text, None);
            assert_eq!(marks.len(), 1, "{marks:?}");
            assert!(marks[0].message.contains(message), "{marks:?}");
            assert_eq!(marks[0].range.start.line, row);
            let got = fixes(&text, row);
            let titles: Vec<&str> = got.iter().map(|f| f.title.as_str()).collect();
            assert_eq!(titles, want.iter().map(|w| &w.0).collect::<Vec<_>>());
            for (fix, (_, file)) in got.iter().zip(&want) {
                assert_eq!(fix.kind, Some(lsp_types::CodeActionKind::QUICKFIX));
                assert_eq!(fix.diagnostics.as_ref(), Some(&marks));
                // Which one is the user's to say.
                assert_eq!(fix.is_preferred, None);
                let fixed = applied(&text, fix);
                assert_eq!(fixed, whole(file));
                assert_eq!(sweep_diagnostics_at(&fixed, None), [], "{fixed}");
                assert!(fixes(&fixed, row).is_empty());
            }
            for line in (0..18).filter(|&l| l != row) {
                assert!(fixes(&text, line).is_empty(), "line {line}");
            }
        }
    }
    // [output] in one line: no fix, and no panic.
    for (keys, message) in [
        ("hq_class = \"IV\"", needs_category),
        (
            "rate_terms = true, lag = \"x\", lag_pairs = [\"WING:STAB\"]",
            not_both,
        ),
    ] {
        let text = format!(
            "output = {{ columns = [\"CL\"], {keys} }}\n[sweep]\nmodel = \"plane.avl\"\n\n\
             [[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n"
        );
        let marks = sweep_diagnostics_at(&text, None);
        assert!(marks[0].message.contains(message), "{marks:?}");
        assert!(fixes(&text, 0).is_empty());
    }
}

/// The messages of a one-point Mach sweep of `model` with `options`.
fn marks_of(beside: &std::path::Path, model: &str, options: &str) -> Vec<String> {
    let text = format!(
        "[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n\n\
         [output]\ncolumns = [\"CL\"]\n{options}"
    );
    volar_lsp::sweep::sweep_diagnostics_at(&text, Some(beside))
        .into_iter()
        .map(|d| d.message)
        .collect()
}

/// T2922: the name a refusal offers is the first quick fix and the preferred
/// one, however many letters it changes; with it applied, the line has no
/// diagnostic.
#[test]
fn a_name_meant_is_the_first_quick_fix() {
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-fix-meant-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The body is one only with its shape file.
    let shape = "fuseBD.dat";
    std::fs::copy(volar_testdata::runs_dir().join(shape), dir.join(shape)).unwrap();
    for (model, path, meant) in [
        (
            "plane.avl",
            "wing.section2.CHORD",
            Some("WING.section2.chord"),
        ),
        (
            "plane.avl",
            "WING.section2.twist",
            Some("WING.section2.ainc"),
        ),
        (
            "plane.avl",
            "stba.section1.ELEVATR.hinge",
            Some("STAB.section1.elevator.xhinge"),
        ),
        ("bd.avl", "fuse POD.dX", Some("Fuse pod.translate_x")),
        ("plane.avl", "SREF", Some("Sref")),
        // A parameter only: no derived or sensitivity path.
        ("plane.avl", "ALPHA", Some("alpha")),
        ("plane.avl", "Alierons", Some("aileron")),
        // No name meant: a section must be picked, or nothing is near.
        ("plane.avl", "WING.chord", None),
        ("plane.avl", "TAIL.chord", None),
    ] {
        std::fs::copy(volar_testdata::runs_dir().join(model), dir.join(model)).unwrap();
        let here = dir.join("s.toml");
        let uri: lsp_types::Uri = "file:///w/s.toml".parse().unwrap();
        let of_case = ["ALPHA", "Alierons"].contains(&path);
        let parameter = |p: &str| {
            format!("[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\npath = \"{p}\"\nvalues = [1]\n")
        };
        let derived = |p: &str| {
            parameter("alpha") + &format!("\n[[derived]]\npath = \"{p}\"\nexpr = \"alpha + 9\"\n")
        };
        let sensitivity =
            |p: &str| parameter("alpha") + &format!("\n[output]\nsensitivities = [\"{p}\"]\n");
        let mut texts = vec![(parameter(path), meant.map(&parameter))];
        if !of_case {
            texts.push((derived(path), meant.map(&derived)));
            texts.push((sensitivity(path), meant.map(&sensitivity)));
        }
        for (text, want) in texts {
            let found = sweep_diagnostics_at(&text, Some(&here));
            assert_eq!(found.len(), 1, "{text}: {found:?}");
            let fixes = volar_lsp::sweep::sweep_fixes(&text, &uri, Some(&here), 0, 20);
            let Some((want, meant)) = want.zip(meant) else {
                assert!(
                    fixes.iter().all(|f| f.is_preferred.is_none()),
                    "{text}: {fixes:?}"
                );
                continue;
            };
            assert!(!fixes.is_empty(), "{text}: {found:?}");
            assert_eq!(fixes[0].title, format!("Change to `{meant}`"), "{text}");
            assert_eq!(fixes[0].is_preferred, Some(true), "{text}");
            assert_eq!(fixes[0].diagnostics, Some(found), "{text}");
            assert!(fixes[1..].iter().all(|f| f.is_preferred.is_none()));
            let v = serde_json::to_value(&fixes[0]).unwrap();
            let e = &v["edit"]["changes"]["file:///w/s.toml"][0];
            let at = |end: &str, key: &str| e["range"][end][key].as_u64().unwrap() as usize;
            let mut lines: Vec<String> = text.lines().map(String::from).collect();
            lines[at("start", "line")].replace_range(
                at("start", "character")..at("end", "character"),
                e["newText"].as_str().unwrap(),
            );
            let fixed = lines.join("\n") + "\n";
            assert_eq!(fixed, want);
            assert_eq!(sweep_diagnostics_at(&fixed, Some(&here)), [], "{fixed}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2612: a sweep over supra.avl, whose surfaces are named `Inner Wing` and
/// `Outer Wing`: the points, hints, outline, hover, completion and quick
/// fixes take such a name whole, in a parameter, a derived path, its
/// expression and a sensitivity.
#[test]
fn surface_names_with_spaces() {
    use volar_lsp::sweep;
    let at = volar_testdata::runs_dir().join("spaces.sweep.toml");
    let at = Some(at.as_path());
    let text = "[sweep]\nmodel = \"supra.avl\"\n\n[[parameter]]\n\
                path = \"Outer Wing.section5.chord\"\nvalues = [3.0, 4.0]\n\n[[derived]]\n\
                path = \"Outer Wing.section4.chord\"\nexpr = \"Outer Wing.section5.chord * 2\"\n\n\
                [output]\ncolumns = [\"CL\"]\nsensitivities = [\"Outer Wing.translate_x\"]\n";
    assert_eq!(sweep_diagnostics_at(text, at), []);
    let points = sweep::sweep_points_at(text, at);
    assert_eq!(points["parameters"], json!(["Outer Wing.section5.chord"]));
    assert_eq!(points["points"], json!([[3.0], [4.0]]));
    assert_eq!(
        points["derived"],
        json!({"paths": ["Outer Wing.section4.chord"], "points": [[6.0], [8.0]]})
    );
    let names: Vec<String> = (sweep::sweep_symbols(text).into_iter())
        .map(|s| s.name)
        .collect();
    assert_eq!(
        names,
        [
            "[sweep]",
            "Outer Wing.section5.chord",
            "Outer Wing.section4.chord",
            "[output]"
        ]
    );
    let hover = sweep::sweep_hover_at(text, at, lsp_types::Position::new(5, 12)).unwrap();
    let lsp_types::HoverContents::Markup(m) = hover.contents else {
        panic!("markup")
    };
    assert_eq!(
        m.value,
        "**Outer Wing.section5.chord**: the section's chord (Chord), 2.3 in the model file.\n\n\
         This list: 3 to 4 (2 values)."
    );
    // Each place with another spelling: the marked line, and the text its
    // first quick fix, asked for at that line, gives; none for a surface no
    // name is near to.
    let uri: lsp_types::Uri = "file:///w/spaces.sweep.toml".parse().unwrap();
    let whole = |l: &str| format!("\"Outer Wing.section5.chord{l}");
    for (from, to, line, fixed) in [
        (
            "Outer Wing.section4",
            "OuterWing.section4",
            7,
            Some("Outer Wing.section4"),
        ),
        (
            "Outer Wing.section4",
            "Outer_Wing.section4",
            7,
            Some("Outer Wing.section4"),
        ),
        ("Outer Wing.section4", "Tail Boom.section4", 7, None),
        ("Outer Wing.tr", "outer wing.tr", 13, Some("Outer Wing.tr")),
        (
            whole(" *").as_str(),
            "\"OuterWing.section5.chord *",
            9,
            Some(whole(" *").as_str()),
        ),
        (
            whole(" *").as_str(),
            "\"Outer  Wing.section5.chord *",
            9,
            Some(whole(" *").as_str()),
        ),
    ] {
        let text = text.replace(from, to);
        let marks = sweep_diagnostics_at(&text, at);
        assert_eq!(marks.len(), 1, "{to}: {marks:?}");
        assert_eq!(marks[0].range.start.line, line, "{to}");
        let fixes = sweep::sweep_fixes(&text, &uri, at, line, line);
        let got = fixes.first().map(|f| applied(&text, f));
        assert_eq!(got, fixed.map(|f| text.replace(to, f)), "{to}");
        if let Some(got) = got {
            assert_eq!(sweep_diagnostics_at(&got, at), []);
            assert_eq!(fixes[0].diagnostics.as_ref(), Some(&marks));
        }
    }
}

/// T2612: a completion inside quotes takes the place of the whole value,
/// spaces and dots included: a word only would leave `Outer Outer Wing...`.
/// Up to the cursor where the next quote opens another value.
#[test]
fn a_completion_replaces_the_whole_quoted_value() {
    let uri =
        volar_lsp::diagnostics::path_to_uri(&volar_testdata::runs_dir().join("spaces.sweep.toml"))
            .unwrap();
    // `|` is the cursor and `<`, `>` the ends of what an item replaces.
    for (head, line, label) in [
        (
            "[[parameter]]",
            "path = \"<Outer W|>\"",
            "Outer Wing.section5.chord",
        ),
        (
            "[[parameter]]",
            "path = \"<Outer Wing.s|ection2.chord>\"",
            "Outer Wing.section5.chord",
        ),
        ("[[parameter]]", "path = \"<|>\"", "alpha"),
        (
            "[[parameter]]",
            "path = \"<Outer W|>",
            "Outer Wing.section5.chord",
        ),
        (
            "[[derived]]",
            "  path = \"<Inner Wing.|>\" # é𝒙 \"a\"",
            "Inner Wing.translate_x",
        ),
        (
            "[output]",
            "sensitivities = [\"Stab.angle\", \"<Outer W|>\"]",
            "Outer Wing.angle",
        ),
        (
            "[output]",
            "sensitivities = [\"<Outer W|>, \"Stab.angle\"]",
            "Outer Wing.angle",
        ),
        (
            "[output]",
            "columns = [\"CL\", \"<dutch_roll.|>\"]",
            "dutch_roll.zeta",
        ),
        ("[output]", "hq_class = \"<I|>\"", "IIL"),
        ("[sweep]", "sampling = \"<f|>\"", "factorial"),
        ("[sweep]", "model = \"<supra.|>\"", "supra.avl"),
        ("[sweep]", "model = \"<supra.a|vl>\"", "bd.avl"),
    ] {
        let clean = line.replace(['<', '|', '>'], "");
        let column = |mark: char| {
            let before = &line[..line.find(mark).unwrap()];
            before.replace(['<', '|'], "").encode_utf16().count()
        };
        let text = if head == "[sweep]" {
            format!("[sweep]\n\n\n{clean}\n")
        } else {
            format!("[sweep]\nmodel = \"supra.avl\"\n{head}\n{clean}\n")
        };
        let mut s = Server::new();
        s.handle_notification(Notification::new(
            DidOpenTextDocument::METHOD.to_string(),
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri.clone(),
                    language_id: SWEEP_LANGUAGE.into(),
                    version: 1,
                    text: text.clone(),
                },
            },
        ));
        let items = s
            .handle_request(Request::new(
                RequestId::from(1),
                "textDocument/completion".to_string(),
                json!({
                    "textDocument": {"uri": uri.as_str()},
                    "position": {"line": 3, "character": column('|')},
                }),
            ))
            .response_result
            .unwrap();
        let items = items.as_array().unwrap();
        assert!(!items.is_empty(), "{line}");
        let range = json!({
            "start": {"line": 3, "character": column('<')},
            "end": {"line": 3, "character": column('>')},
        });
        for item in items {
            assert_eq!(
                item["textEdit"],
                json!({"range": range, "newText": item["label"]}),
                "{line}"
            );
        }
        assert!(items.iter().any(|i| i["label"] == label), "{line}: {label}");
    }
}

/// T2947: where an expression names a value of the model rightly and the
/// parameter it means is a letter off, the parameter is refused, at its
/// table, in the words of `volar sweep`; its quick fix is the expression's
/// name. Where the model doesn't say so, the expression is refused.
#[test]
fn a_wrong_parameter_that_an_expression_names_rightly() {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-wrong-parameter-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("supra.avl"),
        dir.join("supra.avl"),
    )
    .unwrap();
    let file = dir.join("t.sweep.toml");
    let uri = volar_lsp::diagnostics::path_to_uri(&file).unwrap();
    let write = |model: &str, path: &str, expr: &str| {
        format!(
            "[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\nvalues = [1, 2]\npath = \"{path}\"  # é\n\n\
             [[derived]]\npath = \"Outer Wing.section1.chord\"\nexpr = \"{expr}\"\n"
        )
    };
    let refusal = |text: &str, marks: usize| {
        let d = volar_lsp::sweep::sweep_diagnostics_at(text, Some(&file));
        assert_eq!(d.len(), marks, "{text}: {d:?}");
        // The form's answer and the program say the same.
        let form = volar_lsp::sweep::sweep_form_at(text, Some(&file));
        assert_eq!(form["error"]["line"], json!(d[0].range.start.line + 1));
        assert_eq!(form["error"]["message"], json!(d[0].message));
        std::fs::write(&file, text).unwrap();
        let ran = volar_aero::sweep::sweep_file_refusal(&file).unwrap_err();
        assert_eq!(
            ran.to_string(),
            format!("line {}: {}", d[0].range.start.line + 1, d[0].message)
        );
        d
    };
    let fixes = |text: &str, first, last| {
        volar_lsp::sweep::sweep_fixes(text, &uri, Some(&file), first, last)
    };
    for (path, right, message) in [
        (
            "Innr Wing.section1.chord",
            "Inner Wing.section1.chord",
            "`Innr Wing.section1.chord` names no header value (Mach, Sref, Cref, Bref, Xref, \
             Yref, Zref, Zsym, CDp), SURFACE or BODY; did you mean `Inner Wing`?",
        ),
        (
            "elevatr",
            "elevator",
            "`elevatr` is not a run-case variable, control or design variable; did you mean \
             `elevator`?",
        ),
        (
            "Creff",
            "Cref",
            "`Creff` is not a run-case variable, control or design variable; did you mean \
             `Cref`?",
        ),
    ] {
        let expr = format!("0.5 * ({right} + 1)");
        let text = write("supra.avl", path, &expr);
        let d = refusal(&text, 1);
        assert_eq!((d[0].range.start.line, &*d[0].message), (3, message));
        for (first, last) in [(3, 3), (5, 5), (0, 99)] {
            let got = fixes(&text, first, last);
            assert_eq!(got.len(), 1, "{first} {last}: {got:?}");
            assert_eq!(got[0].title, format!("Change to `{right}`"));
            assert_eq!(got[0].is_preferred, Some(true));
            assert_eq!(got[0].diagnostics.as_ref(), Some(&d));
            let edit = &got[0].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
            assert_eq!(edit.new_text, right);
            let (from, to) = (edit.range.start, edit.range.end);
            assert_eq!((from.line, from.character), (5, 8));
            assert_eq!((to.line, to.character), (5, 8 + path.len() as u32));
        }
        for (first, last) in [(4, 4), (6, 99)] {
            assert!(fixes(&text, first, last).is_empty());
        }
        let put = text.replace(path, right);
        assert!(volar_lsp::sweep::sweep_diagnostics_at(&put, Some(&file)).is_empty());
    }
    // The expression is the wrong one: the parameter is in the model, the
    // model can't say, or it knows neither.
    for (model, path, expr, marks) in [
        (
            "supra.avl",
            "Inner Wing.section1.chord",
            "Innr Wing.section1.chord",
            1,
        ),
        (
            "none.avl",
            "Innr Wing.section1.chord",
            "Inner Wing.section1.chord",
            1,
        ),
        // Both are marked (T3078), the expression first.
        (
            "supra.avl",
            "Innr Wing.section1.chord",
            "Innrr Wing.section1.chord",
            2,
        ),
    ] {
        let text = write(model, path, expr);
        let d = refusal(&text, marks);
        assert_eq!(d[0].range.start.line, 9);
        assert_eq!(
            d[0].message,
            format!(
                "`expr`: `I` at column 1 starts no number, parameter path or `(`; did you mean \
                 `{path}`?"
            )
        );
        assert_eq!(d[..1], volar_lsp::sweep::sweep_diagnostics(&text));
        assert_eq!(fixes(&text, 0, 99)[0].title, format!("Change to `{path}`"));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3078: the editor marks every refused table, on the lines and in the
/// words of `volar_io::sweep::sweep_refusals` (which `volar check` prints).
#[test]
fn every_refused_table_is_marked() {
    let dir = volar_testdata::runs_dir();
    let path = dir.join("s.sweep.toml");
    let text = "[sweep]\nmodel = \"supra.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = []\n\
                [[parameter]]\npath = \"elevatr\"\nvalues = [1]\n\
                [[derived]]\npath = \"Sref\"\nexpr = \"2 * alpha elevatr\"\n";
    let marks = |path| {
        let d = volar_lsp::sweep::sweep_diagnostics_at(text, path);
        let error = Some(lsp_types::DiagnosticSeverity::ERROR);
        assert!(d.iter().all(|d| d.severity == error), "{d:?}");
        d.iter()
            .map(|d| (d.range.start.line as usize + 1, d.message.clone()))
            .collect::<Vec<_>>()
    };
    for (path, lines) in [(None, &[5, 11][..]), (Some(&*path), &[5, 6, 11])] {
        let got = marks(path);
        let want = volar_io::sweep::sweep_refusals(text, path.and_then(|p| p.parent()));
        let want: Vec<_> = want.into_iter().map(|e| (e.line, e.message)).collect();
        assert_eq!(got, want);
        assert_eq!(got.iter().map(|(n, _)| *n).collect::<Vec<_>>(), lines);
    }
}

/// T3082: each refused table of a file has its own quick fix, at its own
/// lines, and taking one leaves the marks of the others.
#[test]
fn every_refused_table_has_its_fix() {
    let path = volar_testdata::runs_dir().join("s.sweep.toml");
    let uri = volar_lsp::diagnostics::path_to_uri(&path).unwrap();
    let text = "[sweep]\nmodel = \"supra.avl\"\n\
                [[parameter]]\npath = \"alpha\"\nvaluse = [1]\n\
                [[parameter]]\npath = \"elevatr\"\nvalues = [1]\n\
                [[parameter]]\npath = \"Inner Wing.section1.chord\"\nvalues = [1]\n\
                [[derived]]\npath = \"Outer Wnig.angle\"\nexpr = \"2 * alpha\"\n\
                [[derived]]\npath = \"Cref\"\nexpr = \"2 * alhpa\"\n\
                [[derived]]\npath = \"Bref\"\nexpr = \"2 * Innr Wing.section1.chord\"\n";
    let marks = |text: &str| -> Vec<(u32, String)> {
        let d = volar_lsp::sweep::sweep_diagnostics_at(text, Some(&path));
        let mut d: Vec<_> = (d.into_iter())
            .map(|d| (d.range.start.line, d.message))
            .collect();
        d.sort();
        d
    };
    let fixes =
        |text: &str, from, to| volar_lsp::sweep::sweep_fixes(text, &uri, Some(&path), from, to);
    let before = marks(text);
    let rows: Vec<u32> = before.iter().map(|(n, _)| *n).collect();
    assert_eq!(rows, [4, 5, 11, 16, 19]);
    let mut every = 0;
    for ((row, _), title) in before.iter().zip([
        "values",
        "elevator",
        "Outer Wing.angle",
        "alpha",
        "Inner Wing.section1.chord",
    ]) {
        let own: Vec<_> = (fixes(text, *row, *row).into_iter())
            .filter(|f| f.is_preferred == Some(true))
            .collect();
        assert_eq!(own.len(), 1, "{title}: {own:?}");
        assert_eq!(own[0].title, format!("Change to `{title}`"));
        // It says which mark it is for.
        let of = own[0].diagnostics.as_ref().unwrap();
        assert_eq!((of.len(), of[0].range.start.line), (1, *row));
        let edit = &own[0].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
        let (from, to) = (edit.range.start, edit.range.end);
        assert_eq!(from.line, to.line);
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        let line = &mut lines[from.line as usize];
        line.replace_range(
            from.character as usize..to.character as usize,
            &edit.new_text,
        );
        let left = marks(&(lines.join("\n") + "\n"));
        let mut want = before.clone();
        want.retain(|(n, _)| n != row);
        assert_eq!(left, want, "{title}");
        every += fixes(text, *row, *row).len();
    }
    assert_eq!(fixes(text, 0, 99).len(), every);
    // The parameter's own `path` line has it too.
    assert_eq!(fixes(text, 6, 6)[0].title, "Change to `elevator`");
    assert!(fixes(text, 0, 3).is_empty());
}

/// T3096: the lines `volar check` prints in the sweep file's folder
/// (volar-cli's `check_sweep.rs` has the same ones for these files).
#[test]
fn the_form_lists_what_the_sweep_uses() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/sweepfile");
    let here = data.join("s.sweep.toml");
    let text = std::fs::read_to_string(data.join("sweep.toml")).unwrap();
    let lines = |text: &str| sweep_form_at(text, Some(&here))["used_lines"].clone();
    let first = "model sub.avl, mass none, run sub.run, run case 1";
    assert_eq!(lines(&text), json!([first]));
    // The model's companion, another case, levels and the mode system.
    let more = text
        .replace("run = \"sub.run\"\ncase = 1\n", "case = 2\n")
        .replace(
            "[output]\n",
            "[output]\nhq_category = \"A\"\nhq_class = \"I\"\nrate_terms = true\n\
             lag_pairs = [\"Wing:Tail\"]\n",
        );
    assert_eq!(
        lines(&more),
        json!([
            "model sub.avl, mass none, run sub.run, run case 2",
            "levels: category A, class I",
            "mode system: rate terms, lag pairs Wing:Tail",
        ])
    );
    // Section polars, whose side file must read.
    let polars = text.replace(
        "case = 1\n",
        "case = 1\npolars = \"sub.avl\"\nkarman_tsien = true\nwave_drag = 0.95\n",
    );
    let want = json!([first, "polars sub.avl, Karman-Tsien, wave drag 0.95"]);
    assert_eq!(lines(&polars), want);
    for refused in [
        polars.replace("polars = \"sub.avl\"", "polars = \"nope.polars\""),
        text.replace("sub.run", "nope.run"),
        text.replace("sub.avl", "nope.avl"),
        format!("{text}\n[[derived]]\npath = \"Cref\"\nexpr = \"1 / (alpha - alpha)\"\n"),
    ] {
        assert_ne!(refused, text);
        assert_eq!(lines(&refused), json!(null), "{refused}");
    }
    assert_eq!(sweep_form(&text)["used_lines"], json!(null));
}
