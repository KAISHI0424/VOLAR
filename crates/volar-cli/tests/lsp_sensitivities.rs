//! T3377: the language server's `volar/sweepSensitivities` with this crate's
//! `volar` program: the answer is what `volar sweep FILE --sensitivities
//! PATH,... --json` prints, of the text in the editor; a cancelled request
//! ends the program while the server goes on answering.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{Cancel, DidOpenTextDocument, Notification as _};
use lsp_types::{DidOpenTextDocumentParams, TextDocumentItem};
use serde_json::{Value, json};
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::sensitivities::METHOD;
use volar_lsp::{SWEEP_LANGUAGE, Server};
use volar_testdata::{runs_dir, workspace_root};

const VOLAR: &str = env!("CARGO_BIN_EXE_volar");

fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-lsp-sensitivities-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run", "sweep.toml"] {
        let from = workspace_root().join("tests/data/sweepfile").join(f);
        std::fs::copy(from, d.join(f)).unwrap();
    }
    d
}

/// sub.run with its two cases at another Mach number, as `name` in `dir`.
fn with_mach(dir: &Path, name: &str, mach: &str) {
    let run = std::fs::read_to_string(dir.join("sub.run")).unwrap();
    let is_mach = |l: &str| l.trim_start().starts_with("Mach");
    assert_eq!(run.lines().filter(|l| is_mach(l)).count(), 2);
    let lines = run.lines().map(|l| {
        if is_mach(l) {
            format!(" Mach      =   {mach}\n")
        } else {
            format!("{l}\n")
        }
    });
    std::fs::write(dir.join(name), lines.collect::<String>()).unwrap();
}

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn open(path: &Path, text: &str) -> Notification {
    Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: path_to_uri(path).unwrap(),
                language_id: SWEEP_LANGUAGE.into(),
                version: 1,
                text: text.to_string(),
            },
        },
    )
}

fn request(id: i32, path: &Path, paths: Option<&[&str]>) -> Request {
    let mut params = json!({"textDocument": {"uri": path_to_uri(path).unwrap().as_str()}});
    if let Some(paths) = paths {
        params["paths"] = json!(paths);
    }
    Request::new(RequestId::from(id), METHOD.to_string(), params)
}

/// The answer for `text` in the editor of `path`.
fn ask(path: &Path, text: &str, paths: Option<&[&str]>) -> Value {
    let mut s = Server::new();
    s.set_cli(Some(VOLAR.into()));
    s.handle_notification(open(path, text));
    s.handle_request(request(1, path, paths))
        .response_result
        .unwrap()
}

/// What the program prints for `file` in `dir`, and its exit code.
fn printed(dir: &Path, file: &str, paths: &str) -> (Value, Option<i32>) {
    let out = Command::new(VOLAR)
        .current_dir(dir)
        .args(["sweep", file, "--sensitivities", paths, "--json"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    (serde_json::from_str(&text).unwrap(), out.status.code())
}

#[test]
fn the_answer_is_the_programs_json() {
    let d = folder("same");
    let path = d.join("sweep.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let before = names(&d);
    // Two paths, in the order asked; and every one, with and without a list.
    for (asked, listed) in [
        (Some(&["Cref", "Sref"][..]), "Cref,Sref"),
        (Some(&[][..]), "all"),
        (None, "all"),
    ] {
        let (want, code) = printed(&d, "sweep.toml", listed);
        assert_eq!(code, Some(0));
        assert!(!want["paths"].as_array().unwrap().is_empty());
        assert_eq!(
            ask(&path, &text, asked),
            json!({"sensitivities": want, "error": null}),
            "{listed}"
        );
    }
    // T3408: at twice the vortex counts too.
    let asked = |doubled: Value| {
        let mut s = Server::new();
        s.set_cli(Some(VOLAR.into()));
        s.handle_notification(open(&path, &text));
        let mut r = request(1, &path, Some(&["Cref", "Sref"]));
        r.params["doubled"] = doubled;
        s.handle_request(r).response_result
    };
    let out = Command::new(VOLAR)
        .current_dir(&d)
        .args(["sweep", "sweep.toml", "--sensitivities=Cref,Sref", "--json"])
        .arg("--doubled")
        .output()
        .unwrap();
    let want: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(want["paths"][1]["doubled"]["derivatives"]["CL"].is_number());
    let answer = asked(json!(true)).unwrap();
    assert_eq!(answer, json!({"sensitivities": want, "error": null}));
    let own = ask(&path, &text, Some(&["Cref", "Sref"]));
    assert_eq!(asked(json!(false)).unwrap(), own);
    assert_ne!(own, answer);
    assert!(asked(json!("yes")).is_err());
    assert_eq!(names(&d), before);
    std::fs::remove_dir_all(&d).unwrap();
}

/// The text in the editor counts, not the file on disk, which stays as it
/// is; no copy is left.
#[test]
fn an_unsaved_text_is_the_one_that_is_run() {
    let d = folder("unsaved");
    let path = d.join("sweep.toml");
    let saved = std::fs::read_to_string(&path).unwrap();
    // Another run file in the editor.
    with_mach(&d, "fast.run", "0.5");
    let edited = saved.replace("sub.run", "fast.run");
    assert_ne!(edited, saved);
    std::fs::write(d.join("other.toml"), &edited).unwrap();
    let (want, _) = printed(&d, "other.toml", "Sref");
    let (old, _) = printed(&d, "sweep.toml", "Sref");
    assert_ne!(want, old);
    let before = names(&d);
    assert_eq!(
        ask(&path, &edited, Some(&["Sref"])),
        json!({"sensitivities": want, "error": null})
    );
    assert_eq!(names(&d), before);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
    // What is wrong in it, in the program's words, which do not name the copy.
    let wrong = edited.replace("sub.avl", "none.avl");
    let a = ask(&path, &wrong, None);
    assert_eq!(a["sensitivities"], Value::Null);
    let error = a["error"].as_str().unwrap();
    assert!(error.starts_with("volar sweep: "), "{error}");
    assert!(
        error.contains("none.avl") && !error.contains("volar-unsaved"),
        "{error}"
    );
    let a = ask(&path, "[sweep\n", None);
    let error = a["error"].as_str().unwrap();
    assert!(error.starts_with("volar sweep: line 1: "), "{error}");
    assert!(!error.contains("volar-unsaved"), "{error}");
    // A path the model does not have.
    let a = ask(&path, &saved, Some(&["Nowhere.scale_y"]));
    let error = a["error"].as_str().unwrap();
    assert!(
        error.contains("--sensitivities: ") && error.contains("Nowhere"),
        "{error}"
    );
    assert_eq!(names(&d), before);
    std::fs::remove_dir_all(&d).unwrap();
}

/// A path that fails is a row with its message, and the others are there.
#[test]
fn a_failed_path_is_a_row() {
    let d = folder("failed");
    let path = d.join("sweep.toml");
    with_mach(&d, "sub.run", "1.2");
    let text = std::fs::read_to_string(&path).unwrap();
    let (want, code) = printed(&d, "sweep.toml", "Sref,Cref");
    assert_eq!(code, Some(1));
    let a = ask(&path, &text, Some(&["Sref", "Cref"]));
    assert_eq!(a, json!({"sensitivities": want, "error": null}));
    let rows = a["sensitivities"]["paths"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for (row, name) in rows.iter().zip(["Sref", "Cref"]) {
        assert_eq!(row["path"], name);
        assert_eq!(row["derivatives"], Value::Null);
        assert!(row["error"].as_str().unwrap().contains("Mach"), "{row}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// Over a connection: while the program runs the server answers others, a
/// cancel ends the program and is its request's answer, and other requests'
/// runs go on; so does a shutdown.
#[test]
fn a_cancel_ends_the_program() {
    let d = folder("cancel");
    for f in ["b737.avl", "b737.run", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let (large, small) = (d.join("large.toml"), d.join("sweep.toml"));
    // Every path of this model takes minutes; the text is not saved, so the
    // copy beside it shows when the program is to run.
    let text = "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    let before = names(&d);
    let running = || names(&d).len() > before.len();

    let (server_side, client) = Connection::memory();
    let mut server = Server::new();
    server.set_cli(Some(VOLAR.into()));
    let server = std::thread::spawn(move || {
        volar_lsp::run_with(&server_side, server).map_err(|e| e.to_string())
    });
    let send = |m: Message| client.sender.send(m).unwrap();
    // The next answer; the marks of the documents are passed over.
    let next = || -> Response {
        loop {
            match client.receiver.recv_timeout(Duration::from_mins(1)) {
                Ok(Message::Response(r)) => return r,
                Ok(_) => {}
                Err(e) => panic!("no answer: {e}"),
            }
        }
    };
    let cancel = |id: i32| {
        send(Message::Notification(Notification::new(
            Cancel::METHOD.to_string(),
            json!({"id": id}),
        )));
    };
    let canceled = |r: Response, id: i32| {
        assert_eq!(r.id, RequestId::from(id));
        let e = r.response_result.unwrap_err();
        assert_eq!(e.code, ErrorCode::RequestCanceled as i32);
        assert_eq!(e.message, "the request was cancelled");
    };
    let wait = || {
        while !running() {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    send(Message::Request(Request::new(
        RequestId::from(0),
        "initialize".to_string(),
        json!({"capabilities": {}}),
    )));
    assert_eq!(next().id, RequestId::from(0));
    send(Message::Notification(Notification::new(
        "initialized".to_string(),
        json!({}),
    )));
    let saved = std::fs::read_to_string(&small).unwrap();
    send(Message::Notification(open(&large, text)));
    send(Message::Notification(open(&small, &saved)));

    // Another request is answered first, and so is another run.
    send(Message::Request(request(1, &large, None)));
    wait();
    send(Message::Request(request(2, &small, Some(&["Sref"]))));
    let r = next();
    assert_eq!(r.id, RequestId::from(2));
    let (want, _) = printed(&d, "sweep.toml", "Sref");
    assert_eq!(
        r.response_result.unwrap(),
        json!({"sensitivities": want, "error": null})
    );
    assert!(running());
    // A cancel of a request that has its answer changes nothing.
    cancel(2);
    cancel(1);
    canceled(next(), 1);
    assert_eq!(names(&d), before);

    // Wrong parameters, and a document that is not open, are answered.
    send(Message::Request(Request::new(
        RequestId::from(3),
        METHOD.to_string(),
        json!({"textDocument": {"uri": path_to_uri(&small).unwrap().as_str()}, "paths": "Sref"}),
    )));
    let r = next();
    assert_eq!(r.id, RequestId::from(3));
    let e = r.response_result.unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidParams as i32);
    assert_eq!(e.message, "bad volar/sweepSensitivities parameters");
    send(Message::Request(request(4, &d.join("no.toml"), None)));
    let r = next();
    assert_eq!(
        (r.id, r.response_result.unwrap()),
        (RequestId::from(4), Value::Null)
    );

    // The server's end is the program's.
    send(Message::Request(request(5, &large, None)));
    wait();
    send(Message::Request(Request::new(
        RequestId::from(6),
        "shutdown".to_string(),
        json!(null),
    )));
    canceled(next(), 5);
    assert_eq!(names(&d), before);
    assert_eq!(next().id, RequestId::from(6));
    send(Message::Notification(Notification::new(
        "exit".to_string(),
        json!(null),
    )));
    server.join().unwrap().unwrap();
    std::fs::remove_dir_all(&d).unwrap();
}
