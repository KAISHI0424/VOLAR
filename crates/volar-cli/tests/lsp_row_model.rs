//! T3143: the language server's `volar/sweepRowModel`: the text for each row
//! of a sweep's CSV is byte for byte the `model-N.avl` that `volar sweep
//! --models` writes for that point (models.csv says which), the unsaved
//! editor it opens in has the geometry of the written file, and a CSV that is
//! not the sweep's, or a row it does not have, is refused by name.

use std::path::{Path, PathBuf};

use lsp_server::{Notification, Request, RequestId};
use lsp_types::notification::{DidOpenTextDocument, Notification as _};
use serde_json::{Value, json};
use volar_aero::sweep::{RerunError, row_model};
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::sweep::ROW_MODEL_METHOD;
use volar_lsp::{Server, geometry};
use volar_testdata::{runs_dir, workspace_root};

/// b737 and the sweep of tests/data/sweepmodels: two chords by two alphas.
fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-row-model-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("out")).unwrap();
    for f in ["b737.avl", "b737.mass", "b737.run", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/sweepmodels");
    std::fs::copy(data.join("b737.toml"), d.join("s.sweep.toml")).unwrap();
    d
}

/// The sweep's CSV as a run writes it, but without one solved: the first
/// point failed, the others with made-up numbers.
const CSV: &str = "Wing.section2.chord,alpha,Sref,CL,CD,Cm,error\n\
    15,0,1200,,,,singular\n\
    15,2,1200,1,2,3,\n\
    16,0,1280,1,2,3,\n\
    16,2,1280,1,2,3,\n";

fn ask(s: &mut Server, method: &str, params: Value) -> Value {
    s.handle_request(Request::new(RequestId::from(1), method.to_string(), params))
        .response_result
        .unwrap()
}

fn row(s: &mut Server, dir: &Path, csv: &str, row: usize) -> Value {
    let uri = path_to_uri(&dir.join("s.sweep.toml")).unwrap();
    let p = json!({"textDocument": {"uri": uri.as_str()}, "csv": csv, "row": row});
    ask(s, ROW_MODEL_METHOD, p)
}

/// Whether `got` is the path `want`: on Windows a path from a URI has `/`
/// where the folder's own has `\`.
fn is_path(got: &Value, want: &Path) -> bool {
    volar_lsp::same_path(Path::new(got.as_str().unwrap()), want)
}

fn models(dir: &Path) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(["sweep", "s.sweep.toml", "--models", "out"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn every_row_has_the_model_that_the_program_writes() {
    let dir = folder("rows");
    std::fs::write(dir.join("a.csv"), CSV).unwrap();
    models(&dir);
    let index = std::fs::read_to_string(dir.join("out/models.csv")).unwrap();
    let names: Vec<&str> = index
        .lines()
        .skip(1)
        .map(|l| l.split(',').next().unwrap())
        .collect();
    assert_eq!(
        names,
        ["model-1.avl", "model-1.avl", "model-2.avl", "model-2.avl"]
    );
    let mut s = Server::new();
    for (k, name) in names.iter().enumerate() {
        let got = row(&mut s, &dir, "a.csv", k + 1);
        assert!(is_path(&got["path"], &dir.join(name)), "{got}");
        let written = std::fs::read_to_string(dir.join("out").join(name)).unwrap();
        assert_eq!(got["text"], json!(written), "{name}");
        assert_eq!(got.as_object().unwrap().len(), 2);
    }

    // In an unsaved editor of that path it has its airfoil file, as the
    // written model has the copy beside it.
    let text = row(&mut s, &dir, "a.csv", 3)["text"].clone();
    let file = path_to_uri(&dir.join("out/model-2.avl")).unwrap();
    let beside = path_to_uri(&dir.join("model-2.avl")).unwrap();
    let unsaved = beside.as_str().replacen("file://", "untitled:", 1);
    let mut shapes = Vec::new();
    for uri in [file.as_str(), &unsaved, "untitled:Untitled-1"] {
        s.handle_notification(Notification::new(
            DidOpenTextDocument::METHOD.to_string(),
            json!({"textDocument": {"uri": uri, "languageId": "avl", "version": 1, "text": text}}),
        ));
        shapes.push(ask(
            &mut s,
            geometry::METHOD,
            json!({"textDocument": {"uri": uri}}),
        ));
    }
    assert!(
        shapes[0]["surfaces"]
            .as_array()
            .is_some_and(|s| !s.is_empty())
    );
    assert_eq!(shapes[0], shapes[1]);
    assert_ne!(shapes[0], shapes[2]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_sweep_of_run_case_values_has_its_own_model() {
    let dir = folder("own");
    let text = "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n[output]\ncolumns = [\"CL\"]\n";
    std::fs::write(dir.join("s.sweep.toml"), text).unwrap();
    std::fs::write(dir.join("a.csv"), "alpha,CL,error\n0,1,\n3,1,\n").unwrap();
    let refused = row(&mut Server::new(), &dir, "a.csv", 2);
    assert_eq!(
        refused,
        json!({"error": "a.csv: row 2 is not the sweep file's point 2"})
    );
    std::fs::write(dir.join("a.csv"), "alpha,CL,error\n0,1,\n2,1,\n").unwrap();
    for k in [1, 2] {
        let got = row(&mut Server::new(), &dir, "a.csv", k);
        assert!(is_path(&got["path"], &dir.join("b737.avl")), "{got}");
        assert!(got["text"].is_null() && got.as_object().unwrap().len() == 2);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn another_sweeps_csv_is_refused() {
    let dir = folder("refused");
    std::fs::write(dir.join("a.csv"), CSV).unwrap();
    let path = dir.join("s.sweep.toml");
    let mut s = Server::new();
    let mut said = |csv: &str, k: usize| row(&mut s, &dir, csv, k)["error"].clone();
    assert_eq!(said("a.csv", 0), "a.csv: there is no row 0: it has 4");
    assert_eq!(said("a.csv", 5), "a.csv: there is no row 5: it has 4");
    let missing = said("b.csv", 1);
    assert!(
        missing.as_str().unwrap().starts_with("b.csv: "),
        "{missing}"
    );
    std::fs::write(dir.join("b.csv"), CSV.replace("16,0,1280", "17,0,1280")).unwrap();
    assert_eq!(
        said("b.csv", 1),
        "b.csv: row 3 is not the sweep file's point 3"
    );
    assert!(matches!(
        row_model(&path, "nothing\n", 1),
        Err(RerunError::Csv(_))
    ));
    let first = row_model(&path, CSV, 1).unwrap();
    assert_eq!((first.number, first.swept, first.latin1), (1, true, false));
    assert_eq!(first.model, dir.join("b737.avl"));
    // Not a file on disk, or a word left out.
    let odd = json!({"textDocument": {"uri": "untitled:Untitled-1"}, "csv": "a.csv", "row": 1});
    assert_eq!(ask(&mut s, ROW_MODEL_METHOD, odd), Value::Null);
    let bad = json!({"textDocument": {"uri": "file:///x"}, "row": 1});
    let r = Request::new(RequestId::from(1), ROW_MODEL_METHOD.to_string(), bad);
    assert!(s.handle_request(r).response_result.is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
