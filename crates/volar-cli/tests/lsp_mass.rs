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

/// T3240: `volar/massTable` is `volar mass --apparent --by-surface`, byte for
/// byte, of the files and of the editors' unsaved texts; a file without a
/// model, an unread one and a missing program say why.
#[test]
fn the_table_is_the_programs() {
    let dir = std::env::temp_dir().join(format!("volar-mass-table-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("alone")).unwrap();
    let runs = volar_testdata::runs_dir();
    for f in ["plane.avl", "plane.mass", "supra.avl", "supra.mass"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    for e in std::fs::read_dir(&runs).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().into_string().unwrap();
        if name.starts_with("ag4") || name == "fuseSupra.dat" {
            std::fs::copy(e.path(), dir.join(name)).unwrap();
        }
    }
    let volar = env!("CARGO_BIN_EXE_volar");
    let program = |mass: &str, avl: &str| {
        let args = ["mass", mass, "--avl", avl, "--apparent", "--by-surface"];
        let out = std::process::Command::new(volar)
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let ask = |s: &mut Server, file: &Path| -> Value {
        let uri = path_to_uri(file).unwrap();
        s.handle_request(Request::new(
            RequestId::from(1),
            volar_lsp::mass_table::METHOD.to_owned(),
            json!({"textDocument": {"uri": uri.as_str()}}),
        ))
        .response_result
        .unwrap()
    };
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let mut s = Server::new();
    s.set_cli(Some(volar.into()));
    for name in ["plane", "supra"] {
        let (mass, avl) = (format!("{name}.mass"), format!("{name}.avl"));
        let file = dir.join(&mass);
        assert_eq!(ask(&mut s, &file), Value::Null, "not open");
        open(&mut s, &file, "avl-mass", &read(&mass));
        let want = program(&mass, &avl);
        assert!(want.contains(" all, over the airplane's own"), "{want}");
        assert_eq!(ask(&mut s, &file), json!({"text": want, "error": null}));
    }

    // The editors' texts: twice the weight, then a fin of twice the height too.
    let mass = read("plane.mass");
    let heavy = mass.replacen(" 0.1773 ", " 0.3546 ", 1);
    let avl = read("plane.avl");
    let tall = avl.replacen("-0.075  0.     1.0 ", "-0.075  0.     2.0 ", 1);
    std::fs::write(dir.join("heavy.mass"), &heavy).unwrap();
    std::fs::write(dir.join("tall.avl"), &tall).unwrap();
    let file = dir.join("plane.mass");
    let model = dir.join("plane.avl");
    let mut s = Server::new();
    s.set_cli(Some(volar.into()));
    open(&mut s, &file, "avl-mass", &heavy);
    let mut before = program("plane.mass", "plane.avl");
    for (avl, text) in [("plane.avl", &avl), ("tall.avl", &tall)] {
        open(&mut s, &model, "avl", text);
        let want = program("heavy.mass", avl);
        assert_ne!(want, before);
        assert_eq!(ask(&mut s, &file), json!({"text": want, "error": null}));
        before = want;
    }
    // Their copies are gone.
    let copies = std::fs::read_dir(&dir).unwrap();
    let copies = copies.filter(|e| {
        let name = e.as_ref().unwrap().file_name();
        name.to_string_lossy().contains("unsaved")
    });
    assert_eq!(copies.count(), 0);

    let error = |s: &mut Server, file: &Path| {
        let answer = ask(s, file);
        assert_eq!(answer["text"], Value::Null, "{answer}");
        answer["error"].as_str().unwrap().to_owned()
    };
    let lone = dir.join("alone").join("lone.mass");
    std::fs::write(&lone, &mass).unwrap();
    open(&mut s, &lone, "avl-mass", &mass);
    assert_eq!(
        error(&mut s, &lone),
        "the air's apparent mass needs the model: there is no lone.avl beside lone.mass"
    );
    // The program's own words, about the file and not its copy.
    open(&mut s, &model, "avl", "Plane\n0.0\n0 0 zero\n");
    let why = error(&mut s, &file);
    assert!(
        why.starts_with("volar mass: ") && why.contains("plane.avl"),
        "{why}"
    );
    assert!(!why.contains("unsaved"), "{why}");
    let mut s = Server::new();
    s.set_cli(Some(dir.join("no-such-volar")));
    open(&mut s, &file, "avl-mass", &mass);
    assert!(error(&mut s, &file).starts_with("can't run "));
    std::fs::remove_dir_all(&dir).unwrap();
}
