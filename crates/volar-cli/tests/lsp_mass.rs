//! T3216: the tooltip of a `.mass` file's total gives the apparent mass and
//! inertia of the air around the model beside it, those of `volar mass
//! --apparent --json`.

use lsp_server::{Notification, Request, RequestId};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::mass::short_number;

fn open(s: &mut Server, file: &Path, language: &str, text: &str) {
    let uri = path_to_uri(file).unwrap();
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_owned(),
        json!({"textDocument": {"uri": uri.as_str(), "languageId": language, "version": 1, "text": text}}),
    ));
}

/// The tooltip of the total's hint in the mass file `file`.
fn tip(s: &mut Server, file: &Path) -> String {
    let uri = path_to_uri(file).unwrap();
    let r = s.handle_request(Request::new(
        RequestId::from(1),
        "textDocument/inlayHint".to_owned(),
        json!({
            "textDocument": {"uri": uri.as_str()},
            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 9999, "character": 0}},
        }),
    ));
    let hints = r.response_result.unwrap();
    let total = |h: &&Value| h["label"].as_str().is_some_and(|l| l.starts_with("total "));
    let h = hints.as_array().unwrap().iter().find(total).unwrap();
    h["tooltip"].as_str().unwrap().to_owned()
}

/// What the program says of the same files, in the tooltip's words.
fn program(mass: &Path, model: &str) -> String {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .args(["mass", "--apparent", "--json"])
        .arg(mass)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let of = |what: &str, key: &str| short_number(v["apparent"][what][key].as_f64().unwrap());
    let unit = |of: &str| v["units"][of]["name"].as_str().unwrap().to_owned();
    let (m, l) = (unit("mass"), unit("length"));
    format!(
        " The air around {model} adds (for the modes) an apparent mass, in {m}, of mxx {}, myy {}, \
         mzz {}, and about the model's origin, in {m}-{l}^2, Ixx {}, Iyy {}, Izz {}.",
        of("mass", "mxx"),
        of("mass", "myy"),
        of("mass", "mzz"),
        of("inertia", "ixx"),
        of("inertia", "iyy"),
        of("inertia", "izz"),
    )
}

/// A folder of its own with these files of AVL's samples.
fn folder(name: &str, files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("{name}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    dir
}

#[test]
fn the_samples_tooltips_are_the_programs_numbers() {
    let runs = volar_testdata::runs_dir();
    for name in ["b737", "bd", "plane", "supra"] {
        let mass = runs.join(format!("{name}.mass"));
        let mut s = Server::new();
        let text = volar_testdata::doc_text(&format!("reference/avl-3.52/runs/{name}.mass"));
        open(&mut s, &mass, "avl-mass", &text);
        let got = tip(&mut s, &mass);
        let want = program(&mass, &format!("{name}.avl"));
        assert!(got.ends_with(&want), "{name}: {got}\n{want}");
        // The air resists a wing's motion across it, none along it.
        assert!(want.contains("mxx 0, myy "), "{want}");
        assert!(!want.contains("mzz 0,"), "{want}");
    }
}

/// The model as its editor has it; no word of the air without a model, or
/// with one AVL refuses.
#[test]
fn it_follows_the_model() {
    let dir = folder("volar-lsp-mass", &["plane.mass", "plane.avl"]);
    let (mass, model) = (dir.join("plane.mass"), dir.join("plane.avl"));
    let text = std::fs::read_to_string(&mass).unwrap();
    let mut s = Server::new();
    open(&mut s, &mass, "avl-mass", &text);
    let full = tip(&mut s, &mass);
    assert!(full.ends_with(&program(&mass, "plane.avl")), "{full}");
    // An unsaved edit: only the first surface left.
    let avl = std::fs::read_to_string(&model).unwrap();
    let second = avl.match_indices("\nSURFACE").nth(1).unwrap().0;
    open(&mut s, &model, "avl", &avl[..second]);
    let less = tip(&mut s, &mass);
    assert_ne!(less, full);
    std::fs::write(&model, &avl[..second]).unwrap();
    assert!(less.ends_with(&program(&mass, "plane.avl")), "{less}");
    // Cut off in its header: refused, so the total alone.
    let mut s = Server::new();
    open(&mut s, &mass, "avl-mass", &text);
    std::fs::write(&model, "plane\n0.0\n").unwrap();
    let alone = tip(&mut s, &mass);
    assert!(full.starts_with(&alone), "{alone}");
    assert!(!alone.contains("The air"), "{alone}");
    std::fs::remove_file(&model).unwrap();
    assert_eq!(tip(&mut s, &mass), alone);
    // `plane.v2.avl` has `plane.mass` too.
    std::fs::write(dir.join("plane.v2.avl"), &avl).unwrap();
    let named = full.replace("plane.avl", "plane.v2.avl");
    assert_eq!(tip(&mut s, &mass), named);
    std::fs::remove_dir_all(&dir).unwrap();
}
