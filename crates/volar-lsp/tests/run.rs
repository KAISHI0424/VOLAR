//! T118: `volar/run` without the `volar` program (the answers with it are
//! checked against `volar solve --json` in crates/volar-cli/tests/lsp_run.rs,
//! where the program is built): exact failure answers, the `stale` flag,
//! bad parameters, and no answer for other languages.

use lsp_server::{Notification, Request, RequestId};
use lsp_types::notification::{DidOpenTextDocument, Notification as _};
use lsp_types::{DidOpenTextDocumentParams, TextDocumentItem};
use serde_json::{Value, json};
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::run::{METHOD, run_case};
use volar_lsp::{AVL_LANGUAGE, RUN_LANGUAGE, Server};
use volar_testdata::runs_dir;

fn open(s: &mut Server, uri: &str, language: &str, text: &str) {
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.parse().unwrap(),
                language_id: language.into(),
                version: 1,
                text: text.into(),
            },
        },
    ));
    s.take_outbox();
}

fn ask(s: &mut Server, params: Value) -> Result<Value, String> {
    s.handle_request(Request::new(RequestId::from(3), METHOD.to_string(), params))
        .response_result
        .map_err(|e| e.message)
}

fn ask_eigenvalues(params: Value) -> Result<Value, String> {
    Server::new()
        .handle_request(Request::new(
            RequestId::from(4),
            volar_lsp::run::EIGENVALUES_METHOD.to_string(),
            params,
        ))
        .response_result
        .map_err(|e| e.message)
}

#[test]
fn without_the_program_the_answer_says_so() {
    let path = runs_dir().join("vanilla.avl");
    let text = std::fs::read_to_string(&path).unwrap();
    let uri = path_to_uri(&path).unwrap();
    let mut s = Server::new();
    s.set_cli(None);
    open(&mut s, uri.as_str(), AVL_LANGUAGE, &text);
    let got = ask(
        &mut s,
        json!({"textDocument": {"uri": uri.as_str()}, "case": 1}),
    )
    .unwrap();
    assert_eq!(
        got,
        json!({
            "schema": 1, "ok": false, "result": null, "stale": false,
            "error": "can't find the volar program: set VOLAR_CLI, put volar beside volar-lsp, or add it to PATH",
        })
    );
    // T120: asked for derivatives without the program: null under the key.
    let got = ask(
        &mut s,
        json!({"textDocument": {"uri": uri.as_str()}, "case": 1, "derivatives": true}),
    )
    .unwrap();
    assert_eq!(got["derivatives"], Value::Null);
    assert_eq!(got["ok"], json!(false));
    let got = ask(
        &mut s,
        json!({"textDocument": {"uri": uri.as_str()}, "case": 1, "derivatives": false}),
    )
    .unwrap();
    assert!(got.get("derivatives").is_none(), "{got}");
    // An edited, unsaved document is stale: the file on disk is what runs.
    let edited = format!("{text}\n");
    assert_eq!(run_case(None, &path, 1, &edited)["stale"], json!(true));
    // A program that cannot start.
    let missing = std::env::temp_dir().join(format!(
        "volar-no-such-program-{}",
        volar_testdata::test_id()
    ));
    let got = run_case(Some(&missing), &path, 1, &text);
    assert_eq!(got["ok"], json!(false));
    let e = got["error"].as_str().unwrap();
    assert!(
        e.starts_with(&format!("can't run {}: ", missing.display())),
        "{e}"
    );
    // A file that is not on disk is stale.
    assert_eq!(
        run_case(
            None,
            &std::env::temp_dir().join(format!("volar-none-{}.avl", volar_testdata::test_id())),
            1,
            ""
        )["stale"],
        json!(true)
    );
}

#[test]
fn bad_parameters_and_other_documents() {
    let mut s = Server::new();
    s.set_cli(None);
    open(&mut s, "file:///tmp/m.mass", "avl-mass", "Lunit = 1 m\n");
    for p in [
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 0}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": "1"}),
        json!({"textDocument": 3, "case": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "derivatives": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "derivatives": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": "yes"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": null}),
        // T2694: forces is true or false, and true only with elements.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": true, "forces": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": true, "forces": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "forces": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": false, "forces": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimCl": "0.5"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimCl": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimVelocity": 0}),
        // T3895: trimLoadFactor is a number, not with trimCl or modes.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimLoadFactor": "2"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimLoadFactor": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimLoadFactor": 2, "trimCl": 0.5}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimLoadFactor": 2, "modes": true}),
        // T3316: trimCg is a number.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimCg": "0.5"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimCg": null}),
        // T3914: trimStaticMargin is a number, and not with trimCg.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimStaticMargin": "10"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimStaticMargin": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimStaticMargin": 10, "trimCg": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimVelocity": -230}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimVelocity": "230"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimVelocity": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimVelocity": 230, "trimCl": 0.5}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "zeroMoments": ["elevator"]}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "zeroMoments": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "zeroMoments": {"cm": "elevator"}}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "zeroMoments": {"cm": [1]}}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "zeroMoments": {"cm": [" "]}}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "zeroMoments": {"pitch": ["elevator"]}}),
        // T1907: levels is a category and class, upper case.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": "a,iil"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": "D,IIL"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": "A,II"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": "A, IIL"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": "A"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": ""}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": 1}),
        // T2676: criticalMach is true or false.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": 0.87}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": null}),
        // T2944: technologyFactor is what `--kappa` takes, with criticalMach only.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": true, "technologyFactor": 0}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": true, "technologyFactor": -0.95}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": true, "technologyFactor": "0.95"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": true, "technologyFactor": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": false, "technologyFactor": 0.95}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "technologyFactor": 0.95}),
        // T3002: sectionPolars is true or false.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "sectionPolars": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "sectionPolars": "test.polars"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "sectionPolars": null}),
        // T3643: and decamber, which needs them.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "sectionPolars": true, "decamber": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "sectionPolars": true, "decamber": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "sectionPolars": false, "decamber": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "decamber": true}),
        // T3179: forceOptions holds the three names, each once.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "forceOptions": "trailing-legs"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "forceOptions": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "forceOptions": ["--trailing-legs"]}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "forceOptions": ["trailing-legs", 1]}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "forceOptions": ["body-velocity", "body-velocity"]}),
        // T1890: conditions is true or false.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "conditions": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "conditions": "true"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "conditions": null}),
        // T3298: and fresh, which needs modes.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "fresh": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": false, "fresh": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": true, "fresh": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": true, "fresh": null}),
        // T3250: and downwash, which needs elements.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "downwash": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": true, "downwash": 1}),
        // T3647: and pressures.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "pressures": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": true, "pressures": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": true, "pressures": "upper"}),
        // T3245: and wholeAngles.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "wholeAngles": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "wholeAngles": null}),
        // T2827: convergence is true or false.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": null}),
        // T2961: the other file is named by a file's URI.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "casesOf": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "casesOf": null}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "casesOf": "untitled:a.avl"}),
        // T2671: shear is true or false.
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "shear": 1}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "shear": null}),
    ] {
        assert_eq!(
            ask(&mut s, p.clone()).unwrap_err(),
            "bad volar/run parameters (case is a number from 1; derivatives, modes and elements are true or false; fresh is true or false, true only with modes true; forces, downwash and pressures are true or false, none true without elements; trimCl is a finite number and trimVelocity a positive one, not both; trimLoadFactor is a finite number, not with trimCl or modes; trimCg and trimStaticMargin are finite numbers, not both; zeroMoments holds lists of control names under cm, roll and yaw; levels is CAT,CLASS such as A,IIL; conditions and criticalMach are true or false; eig is a file name, only with modes true; technologyFactor is a positive number, only with criticalMach true; sectionPolars is true or false; decamber is true or false, true only with sectionPolars true; forceOptions holds trailing-legs, no-profile-drag or body-velocity, each once; casesOf is the URI of a file; shear, convergence and wholeAngles are true or false)",
            "{p}"
        );
    }
    assert_eq!(
        ask(
            &mut s,
            json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1})
        )
        .unwrap(),
        Value::Null
    );
    // Well-formed trim targets pass the checks (a .mass document has no
    // answer); empty lists and missing keys are no target.
    assert_eq!(
        ask(
            &mut s,
            json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimVelocity": 230, "shear": true,
                   "zeroMoments": {"cm": ["elevator"], "roll": [], "yaw": ["rudder"]}})
        )
        .unwrap(),
        Value::Null
    );
    assert_eq!(
        ask(
            &mut s,
            json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": true, "zeroMoments": {"cm": []}})
        )
        .unwrap(),
        Value::Null
    );
    // T2827, T3205: convergence, alone and with each trim target.
    for p in [
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": true, "trimCl": 0.5}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": true, "trimVelocity": 230}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": true, "trimLoadFactor": 2, "trimVelocity": 230}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimLoadFactor": -1, "modes": false}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": true, "zeroMoments": {"cm": ["elevator"]}}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": false, "trimCl": 0.5}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "convergence": true, "zeroMoments": {"cm": []}}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": true, "downwash": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": true, "pressures": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "elements": false, "pressures": false}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "wholeAngles": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "wholeAngles": false, "convergence": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "wholeAngles": true, "trimCl": 0.5}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "shear": true, "modes": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "shear": false, "trimCl": 0.5}),
    ] {
        assert_eq!(ask(&mut s, p.clone()).unwrap(), Value::Null, "{p}");
    }
    // T1663: a trim goes with modes (volar modes takes the same targets).
    // T1907: every category and class passes.
    for p in [
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": true, "levels": "A,I"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": true, "levels": "B,IIL"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": true, "levels": "C,IIC"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": "A,III"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "levels": "B,IV"}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": true, "conditions": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "conditions": false}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "modes": true, "fresh": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "fresh": false}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": true, "trimCl": 0.5}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "sectionPolars": true, "trimCl": 0.5, "modes": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "sectionPolars": true, "decamber": true, "trimCl": 0.5}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "decamber": false}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "forceOptions": []}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "forceOptions": ["body-velocity", "no-profile-drag", "trailing-legs"]}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "criticalMach": true, "technologyFactor": 0.95}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimCl": 0.5, "modes": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "trimVelocity": 230, "modes": true}),
        json!({"textDocument": {"uri": "file:///tmp/m.mass"}, "case": 1, "zeroMoments": {"yaw": ["rudder"]}, "modes": true}),
    ] {
        assert_eq!(ask(&mut s, p.clone()).unwrap(), Value::Null, "{p}");
    }
    assert_eq!(
        ask(
            &mut s,
            json!({"textDocument": {"uri": "file:///tmp/closed.avl"}, "case": 1})
        )
        .unwrap(),
        Value::Null
    );
}

fn cases(s: &mut Server, uri: &str) -> Value {
    s.handle_request(Request::new(
        RequestId::from(4),
        volar_lsp::run::CASES_METHOD.to_string(),
        json!({"textDocument": {"uri": uri}}),
    ))
    .response_result
    .unwrap()
}

/// A unique scratch folder for one test.
fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-lsp-runcases-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// T119: `volar/runCases` from the files alone: vanilla's five cases with
/// their trimmed variables and titles, AVL's default case without a
/// `.run` file or with a value that is not a number, the stop on a blank
/// value, an `.avl` file that doesn't load, and no answer for other
/// documents.
#[test]
fn run_cases_from_the_files() {
    let path = runs_dir().join("vanilla.avl");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut s = Server::new();
    let uri = path_to_uri(&path).unwrap();
    open(&mut s, uri.as_str(), AVL_LANGUAGE, &text);
    let got = cases(&mut s, uri.as_str());
    let trim = json!(["alpha", "aileron", "elevator", "rudder"]);
    // T1676: each trimmed variable's constraint and target, as the .run
    // file's lines read them (T1717: and the case's level-flight CL and
    // velocity, its `CL =` and `velocity =` lines).
    let constraints = json!([
        {"variable": "alpha", "constraint": "CL", "value": 1.16647},
        {"variable": "aileron", "constraint": "Cl roll mom", "value": 0.0},
        {"variable": "elevator", "constraint": "Cm pitchmom", "value": 0.0},
        {"variable": "rudder", "constraint": "Cn yaw  mom", "value": 0.0},
    ]);
    assert_eq!(got["error"], Value::Null);
    assert_eq!(got["cases"].as_array().unwrap().len(), 5);
    // T2835: the five cases differ by their sideslip alone.
    let betas = [0.0, 5.0, 10.0, 15.0, 20.0];
    for (k, c) in got["cases"].as_array().unwrap().iter().enumerate() {
        let apart = json!([{"variable": "beta", "constraint": "beta", "value": betas[k]}]);
        assert_eq!(
            c,
            &json!({"number": k + 1, "title": "-unnamed-", "trim": trim, "constraints": constraints,
                    "apart": apart,
                    "level": {"CL": 1.16647, "velocity": 30.8633, "velocityUnit": "Lunit/Tunit",
                              "lengthUnit": "Lunit", "timeUnit": "Tunit"},
                    "xCg": 0.65})
        );
    }
    // Copies in a scratch folder: titles, no .run, a bad number, a blank.
    let d = scratch("files");
    let avl = d.join("v.avl");
    std::fs::write(&avl, &text).unwrap();
    let run = std::fs::read_to_string(runs_dir().join("vanilla.run")).unwrap();
    let uri = path_to_uri(&avl).unwrap();
    open(&mut s, uri.as_str(), AVL_LANGUAGE, &text);
    let default = json!([{"number": 1, "title": "-unnamed-", "trim": [], "constraints": []}]);
    assert_eq!(
        cases(&mut s, uri.as_str()),
        json!({"schema": 1, "run": null, "error": null, "cases": default})
    );
    let titled = run.replacen(
        "Run case  1:   -unnamed-",
        "Run case  1:   Cruise at 5 deg",
        1,
    );
    assert_ne!(titled, run, "vanilla.run's first header");
    std::fs::write(d.join("v.run"), &titled).unwrap();
    let got = cases(&mut s, uri.as_str());
    // The server names the .run file as it finds it: beside the document's
    // path (on Windows, forward slashes from the URI, then a backslash).
    let run_name = volar_lsp::diagnostics::uri_to_path(&uri)
        .unwrap()
        .parent()
        .unwrap()
        .join("v.run")
        .display()
        .to_string();
    assert_eq!(got["run"], json!(run_name));
    assert_eq!(got["cases"][0]["title"], json!("Cruise at 5 deg"));
    assert_eq!(got["cases"][1]["title"], json!("-unnamed-"));
    // T2835: its title tells the first case apart, the sideslip the others.
    let apart = |got: &Value| -> Vec<Value> {
        let cases = got["cases"].as_array().unwrap();
        cases.iter().map(|c| c["apart"].clone()).collect()
    };
    let one = |variable: &str, constraint: &str, value: f64| json!({"variable": variable, "constraint": constraint, "value": value});
    let beta = |v: f64| json!([one("beta", "beta", v)]);
    let none = json!([]);
    assert_eq!(
        apart(&got),
        [none.clone(), beta(5.0), beta(10.0), beta(15.0), beta(20.0)]
    );
    // Equal cases stay equal; then a lift target and a control's deflection
    // that differ, in the file's order of variables.
    let cut = |text: &str, n: usize| -> String {
        let at = text.find(&format!("Run case  {n}:")).unwrap();
        let line = text[..at].rfind("-----").unwrap();
        text[..text[..line].rfind('\n').unwrap() + 1].to_string()
    };
    let mut equal = run.clone();
    for v in ["5.00000", "10.0000", "15.0000", "20.0000"] {
        let line = format!("beta        =   {v}");
        assert!(equal.contains(&line), "{line}");
        equal = equal.replace(&line, "beta        =   0.00000");
    }
    std::fs::write(d.join("v.run"), &equal).unwrap();
    assert_eq!(apart(&cases(&mut s, uri.as_str())), vec![none.clone(); 5]);
    let two = cut(&equal, 3);
    let second = two.find("Run case  2:").unwrap();
    let (first, rest) = two.split_at(second);
    let rest = rest
        .replacen("CL          =   1.16647", "CL          =  0.500000", 1)
        .replacen("flap        =   0.00000", "flap        =   12.0000", 1);
    std::fs::write(d.join("v.run"), format!("{first}{rest}")).unwrap();
    assert_eq!(
        apart(&cases(&mut s, uri.as_str())),
        [
            json!([one("alpha", "CL", 1.16647), one("flap", "flap", 0.0)]),
            json!([one("alpha", "CL", 0.5), one("flap", "flap", 12.0)]),
        ]
    );
    // Cases that trim other variables are told apart by those alone.
    let other = rest.replacen(
        "alpha        ->  CL          =  0.500000",
        "alpha        ->  alpha       =   3.00000",
        1,
    );
    assert_ne!(other, rest);
    std::fs::write(d.join("v.run"), format!("{first}{other}")).unwrap();
    assert_eq!(apart(&cases(&mut s, uri.as_str())), [none.clone(), none]);
    // T3571: the cases that no command can trim say why; the others have no such key.
    assert!(got["cases"][0].get("cantTrim").is_none());
    let ill: Vec<&str> = run
        .lines()
        .enumerate()
        .filter(|(k, l)| *k > 40 || !l.starts_with(" pb/2V        ->"))
        .map(|(_, l)| l)
        .collect();
    let ill = ill.join("\n");
    let at = ill.find("Run case  2:").unwrap();
    let ill = ill[..at].to_string()
        + &ill[at..]
            .replacen("Cm pitchmom", "Cl roll mom", 1)
            .replacen(" rudder       ->", " ruder        ->", 2);
    std::fs::write(d.join("v.run"), &ill).unwrap();
    let why: Vec<Value> = cases(&mut s, uri.as_str())["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["cantTrim"].clone())
        .collect();
    let row = |n: usize| {
        let ignored = ill
            .lines()
            .enumerate()
            .filter(|(_, l)| l.starts_with(" ruder "));
        ignored.map(|(k, _)| k + 1).nth(n).unwrap()
    };
    let without = |n: usize| {
        let row = row(n);
        json!(format!(
            "without the ignored line {row}, `rudder` has no constraint"
        ))
    };
    assert_eq!(
        why,
        [
            json!("add `pb/2V -> pb/2V = 0` to the run case"),
            without(0),
            without(1),
            Value::Null,
            Value::Null
        ]
    );
    // A value that is not a number: AVL reads no case and uses its default.
    let bad = run.replacen("=   8.24035", "=   abc", 1);
    assert_ne!(bad, run);
    std::fs::write(d.join("v.run"), &bad).unwrap();
    let got = cases(&mut s, uri.as_str());
    assert_eq!(got["cases"], default, "{got}");
    // A blank value: AVL stops.
    let blank = run.replacen("CL          =   1.16647", "CL          =", 1);
    assert_ne!(blank, run);
    std::fs::write(d.join("v.run"), blank).unwrap();
    let got = cases(&mut s, uri.as_str());
    assert_eq!(got["cases"], json!([]));
    assert_eq!(
        got["error"],
        json!(format!(
            "{run_name}:5: a blank value or run-case index; AVL 3.52 stops with \
             \"Fortran runtime error: End of file\""
        ))
    );
    // An .avl file with an error: no cases, the reason.
    let broken = format!("{text}\nSURFACE\n");
    open(&mut s, uri.as_str(), AVL_LANGUAGE, &broken);
    let got = cases(&mut s, uri.as_str());
    assert_eq!(got["cases"], json!([]));
    assert!(
        got["error"]
            .as_str()
            .unwrap()
            .starts_with("the .avl file doesn't load: "),
        "{got}"
    );
    // Other documents get no answer; parameters must name a document.
    open(&mut s, "file:///tmp/m.mass", "avl-mass", "Lunit = 1 m\n");
    assert_eq!(cases(&mut s, "file:///tmp/m.mass"), Value::Null);
    let err = s
        .handle_request(Request::new(
            RequestId::from(5),
            volar_lsp::run::CASES_METHOD.to_string(),
            json!({}),
        ))
        .response_result
        .unwrap_err();
    assert_eq!(err.message, "bad volar/runCases parameters");
    let _ = std::fs::remove_dir_all(&d);
}

/// T1619: an open `.run` editor is read in place of the file on disk:
/// vanilla's `.run` with a sixth case added (unsaved) lists six cases,
/// and five again once it is closed unsaved; an open `.run` with no file
/// on disk gives its own cases; a document of another language at the
/// `.run` path is not read.
#[test]
fn run_cases_from_an_open_run_editor() {
    use lsp_types::notification::DidCloseTextDocument;
    let path = runs_dir().join("vanilla.avl");
    let text = std::fs::read_to_string(&path).unwrap();
    let run_path = runs_dir().join("vanilla.run");
    let run = std::fs::read_to_string(&run_path).unwrap();
    let mut s = Server::new();
    let uri = path_to_uri(&path).unwrap();
    let run_uri = path_to_uri(&run_path).unwrap();
    open(&mut s, uri.as_str(), AVL_LANGUAGE, &text);
    let titles = |got: &Value| -> Vec<String> {
        got["cases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["title"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(titles(&cases(&mut s, uri.as_str())).len(), 5);
    // Case 5 again as case 6, with a title.
    let last = run.rfind(" -----").unwrap();
    let sixth = run[last..].replacen("Run case  5:   -unnamed-", "Run case  6:   Added case", 1);
    assert_ne!(sixth, run[last..], "vanilla.run's fifth header");
    let edited = format!("{run}{sixth}");
    open(&mut s, run_uri.as_str(), RUN_LANGUAGE, &edited);
    let got = cases(&mut s, uri.as_str());
    assert_eq!(got["error"], Value::Null);
    assert_eq!(
        titles(&got),
        [
            "-unnamed-",
            "-unnamed-",
            "-unnamed-",
            "-unnamed-",
            "-unnamed-",
            "Added case"
        ]
    );
    assert_eq!(got["cases"][5]["trim"], got["cases"][4]["trim"]);
    assert_eq!(got["cases"][5]["number"], json!(6));
    // Closed without saving: the file on disk again.
    s.handle_notification(Notification::new(
        DidCloseTextDocument::METHOD.to_string(),
        lsp_types::DidCloseTextDocumentParams {
            text_document: lsp_types::TextDocumentIdentifier {
                uri: run_uri.as_str().parse().unwrap(),
            },
        },
    ));
    assert_eq!(
        std::fs::read_to_string(&run_path).unwrap(),
        run,
        "the sample is unchanged"
    );
    assert_eq!(titles(&cases(&mut s, uri.as_str())).len(), 5);
    // In a scratch folder with no .run file on disk: the editor's cases;
    // another language at that path is not a .run editor.
    let d = scratch("open-run");
    let avl = d.join("v.avl");
    std::fs::write(&avl, &text).unwrap();
    let avl_uri = path_to_uri(&avl).unwrap();
    let v_run = path_to_uri(&d.join("v.run")).unwrap();
    open(&mut s, avl_uri.as_str(), AVL_LANGUAGE, &text);
    open(&mut s, v_run.as_str(), "plaintext", &edited);
    assert_eq!(cases(&mut s, avl_uri.as_str())["run"], Value::Null);
    open(&mut s, v_run.as_str(), RUN_LANGUAGE, &edited);
    let got = cases(&mut s, avl_uri.as_str());
    assert_eq!(titles(&got).len(), 6);
    assert_eq!(
        got["run"],
        json!(
            volar_lsp::diagnostics::uri_to_path(&avl_uri)
                .unwrap()
                .parent()
                .unwrap()
                .join("v.run")
                .display()
                .to_string()
        )
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// T1619: paths compare by components (the `.run` path the server makes
/// from a URI's path mixes separators on Windows).
#[test]
fn same_path_by_components() {
    use std::path::Path;
    use volar_lsp::same_path;
    assert!(same_path(Path::new("/x/y/v.run"), Path::new("/x/y/v.run")));
    assert!(same_path(
        Path::new("/x/y/v.run"),
        Path::new("/x//y/./v.run")
    ));
    assert!(!same_path(Path::new("/x/y/v.run"), Path::new("/x/y/w.run")));
    if cfg!(windows) {
        assert!(same_path(
            Path::new("d:/x/y\\v.run"),
            Path::new("D:\\x\\y\\V.run")
        ));
    } else {
        assert!(!same_path(Path::new("/x/y/V.run"), Path::new("/x/y/v.run")));
    }
}

/// T119: snapshots in `tests/runcases/` for the extension's node unit tests
/// (the `.run` path cut to its file name, which is all the tree shows).
/// Set `VOLAR_UPDATE_SNAPSHOTS=1` to rewrite them.
#[test]
fn run_cases_snapshots() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/runcases");
    for name in ["vanilla", "bd", "b737", "testdes"] {
        let path = runs_dir().join(format!("{name}.avl"));
        let text = volar_io::text::decode(&std::fs::read(&path).unwrap())
            .text
            .into_owned();
        let mut got = volar_lsp::run::run_cases(&path, &text, None);
        if let Some(run) = got["run"].as_str() {
            let base = std::path::Path::new(run).file_name().unwrap();
            got["run"] = json!(base.to_str().unwrap());
        }
        let got = serde_json::to_string_pretty(&got).unwrap() + "\n";
        let snap = dir.join(format!("{name}.json"));
        if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&snap, &got).unwrap();
        }
        let want = std::fs::read_to_string(&snap)
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(got, want, "{name}");
    }
}

/// T3860: no test's end removes a state file. A test's thread that ends
/// removes the temporary files named `volar...PID-THREAD`
/// ([`volar_testdata::test_id`]), and state file 4 was named as thread 4's.
#[test]
fn a_tests_end_leaves_the_state_files() {
    let files: Vec<_> = (0..100)
        .map(|_| volar_lsp::run::StateFile::new(&json!({})).unwrap())
        .collect();
    let ids: Vec<String> = (0..100)
        .map(|_| std::thread::spawn(volar_testdata::test_id).join().unwrap())
        .collect();
    assert_ne!(ids[0], ids[1]);
    for f in &files {
        assert!(f.path().is_file(), "{}", f.path().display());
    }
}

/// T1662: the trim's JSON goes to `volar derivs` as `--state-from FILE`:
/// the file holds the answer exactly, each state file is new, and dropping
/// it removes the file.
#[test]
fn trimmed_state_file() {
    let result = json!({"cases": [{"case": 2, "state": {"alpha": 1.5, "beta": -0.25}}]});
    let one = volar_lsp::run::StateFile::new(&result).unwrap();
    let two = volar_lsp::run::StateFile::new(&result).unwrap();
    assert_ne!(one.path(), two.path());
    let path = one.path().to_path_buf();
    assert_eq!(
        one.args(),
        [
            "--state-from".to_string(),
            path.to_string_lossy().into_owned()
        ]
    );
    assert!(path.is_absolute(), "{}", path.display());
    let back: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(back, result);
    drop(one);
    assert!(!path.exists(), "{}", path.display());
    assert!(two.path().exists());
    let other = two.path().to_path_buf();
    drop(two);
    assert!(!other.exists());
}

/// T1630: the arguments that put `volar derivs` at the state `volar trim
/// --json` reached: alpha and every control, in the shortest form that
/// reads back to the same f64 (T1649: and beta always, each nonzero
/// stability-axis rate).
#[test]
fn trimmed_state_arguments() {
    let result = json!({"cases": [{
        "state": {"alpha": 1.5499594672785568, "beta": 0.0},
        "controls": [
            {"name": "flap", "deflection": 0.0},
            {"name": "elevator", "deflection": 1.06528552348422},
            {"name": "rudder", "deflection": -2.5e-17},
        ],
    }]});
    assert_eq!(
        volar_lsp::run::trimmed_state(&result),
        [
            "--alpha",
            "1.5499594672785568",
            "--beta",
            "0",
            "--control",
            "flap=0",
            "--control",
            "elevator=1.06528552348422",
            "--control",
            "rudder=-0.000000000000000025",
        ]
    );
    // T1649: nonzero rates follow beta; a zero rate is left out.
    let turning = json!({"cases": [{
        "state": {"alpha": 2.0, "beta": -0.5, "p'b/2V": -4.9e-20, "qc/2V": 0.0, "r'b/2V": 0.0123},
        "controls": [],
    }]});
    assert_eq!(
        volar_lsp::run::trimmed_state(&turning),
        [
            "--alpha",
            "2",
            "--beta",
            "-0.5",
            "--roll-rate",
            "-0.000000000000000000049",
            "--yaw-rate",
            "0.0123",
        ]
    );
    assert!(volar_lsp::run::trimmed_state(&Value::Null).is_empty());
    assert!(volar_lsp::run::trimmed_state(&json!({"cases": [{"state": {}}]})).is_empty());
}

/// T2846: `volar/eigenvalues` on the file AVL overlaid in
/// `roots-overlay.ps`, which holds blank lines, commas, D exponents, a value
/// on the next line, more on a line than is read, cases outside 1 to 25 and
/// 13 roots of one case; the extension's unit test finds the answer's roots
/// (`overlay.json`) in AVL's plot.
#[test]
fn an_eigenvalue_file_reads_as_avls_overlay() {
    let plots = volar_testdata::workspace_root().join("tests/data/plots/plane");
    let text = std::fs::read_to_string(plots.join("overlay.eig")).unwrap();
    let got = ask_eigenvalues(json!({"text": text})).unwrap();
    let recorded = plots.join("overlay.json");
    let want: Value = serde_json::from_str(&std::fs::read_to_string(recorded).unwrap()).unwrap();
    assert_eq!(got, want);
    let count = |n: u64| {
        got["roots"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["case"] == n)
            .count()
    };
    assert_eq!([0, 1, 2, 3, 9, 10, 26].map(count), [0, 3, 12, 2, 1, 1, 0]);
    // As Windows saves it.
    let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
    assert_eq!(ask_eigenvalues(json!({"text": crlf})).unwrap(), want);
}

/// T2846: the files AVL refuses, and those without a root to draw.
#[test]
fn refused_eigenvalue_files_say_why() {
    let head = "#\n#\n#\n";
    let short = "not an eigenvalue file: it has fewer than the three lines of its heading";
    let bad =
        "not an eigenvalue file: a line under its heading isn't a run case, a sigma and an omega";
    for (text, error) in [
        (String::new(), short),
        ("1 2 3\n1 2 3".to_string(), short),
        (format!("{head}SURFACE\nWing\n"), bad),
        (format!("{head}1 -1 2\n1.5 1 1\n"), bad),
        (head.to_string(), "the file has no eigenvalues"),
        (format!("{head}1 -1"), "the file has no eigenvalues"),
        (
            format!("{head}26 1 1\n1 NaN 1\n"),
            "the file has no eigenvalues",
        ),
    ] {
        assert_eq!(
            ask_eigenvalues(json!({"text": text})).unwrap(),
            json!({"schema": 1, "roots": [], "error": error}),
            "{text:?}"
        );
    }
    assert_eq!(
        ask_eigenvalues(json!({"text": format!("{head}25 -1.5 2D0 more\n")})).unwrap(),
        json!({"schema": 1, "roots": [{"case": 25, "re": -1.5, "im": 2.0}], "error": null})
    );
    for params in [json!({}), json!({"text": 3}), Value::Null] {
        assert_eq!(
            ask_eigenvalues(params).unwrap_err(),
            "bad volar/eigenvalues parameters"
        );
    }
}

/// T2855: what the text of a survey's points names, and that points given
/// one by one keep every digit.
#[test]
fn survey_points_read_as_volar_surveys_options() {
    use volar_lsp::run::survey_points;
    let args = |s: &str| survey_points(s).unwrap();
    let none: Vec<String> = Vec::new();
    assert_eq!(args("1,2,3"), (none.clone(), vec![[1.0, 2.0, 3.0]]));
    assert_eq!(
        args(" -1.5e-3 , +2 ,.5;0.1,0.2,0.30000000000000004; "),
        (
            none,
            vec![[-1.5e-3, 2.0, 0.5], [0.1, 0.2, 0.300_000_000_000_000_04]]
        )
    );
    let line = "0,-1,0:0,1,0:5";
    let grid = "0,0,0:0,1,0:0,1,1:0,0,1:2:3";
    let (options, points) = args(&format!(
        "{line}; my points.txt;{grid};4,5,6;C:\\\\wake.dat"
    ));
    assert_eq!(
        options,
        [
            format!("--line={line}"),
            "--points=my points.txt".to_string(),
            format!("--grid={grid}"),
            "--points=C:\\\\wake.dat".to_string(),
        ]
    );
    assert_eq!(points, [[4.0, 5.0, 6.0]]);
    // Neither three numbers nor a line or grid: a file's name.
    for s in ["1,2", "1,2,3,4", "1,2,inf", "1,2,nan", "a:b"] {
        assert_eq!(args(s), (vec![format!("--points={s}")], vec![]), "{s}");
    }
    for s in ["", "  ", ";", " ; ;"] {
        assert_eq!(
            survey_points(s).unwrap_err(),
            "give the points: X,Y,Z, a line, a grid or a file"
        );
    }
}
