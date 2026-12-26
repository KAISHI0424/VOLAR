//! T3218: `volar/checkFiles` marks models that no editor has open, and
//! keeps those marks in step with the files on disk.

use lsp_server::{Notification, Request, RequestId};
use lsp_types::Uri;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use volar_lsp::Server;
use volar_lsp::diagnostics::{avl_diagnostics, path_to_uri};

/// The outbox's `publishDiagnostics`, in order: the file, its marks.
fn published(s: &mut Server) -> Vec<(String, Value)> {
    let sent = s.take_outbox().into_iter();
    sent.map(|n| {
        assert_eq!(n.method, "textDocument/publishDiagnostics");
        let uri = n.params["uri"].as_str().unwrap().to_owned();
        (uri, n.params["diagnostics"].clone())
    })
    .collect()
}

fn check(s: &mut Server, uris: &[&Uri]) -> Value {
    let uris: Vec<&str> = uris.iter().map(|u| u.as_str()).collect();
    let r = s.handle_request(Request::new(
        RequestId::from(1),
        "volar/checkFiles".to_owned(),
        json!({ "uris": uris }),
    ));
    r.response_result.unwrap()["files"].clone()
}

fn counts(uri: &Uri, errors: impl Into<Value>, warnings: impl Into<Value>) -> Value {
    json!({"uri": uri.as_str(), "errors": errors.into(), "warnings": warnings.into()})
}

fn notify(s: &mut Server, method: &str, params: Value) {
    s.handle_notification(Notification::new(method.to_owned(), params));
}

fn changed(s: &mut Server, file: &Path) {
    let uri = path_to_uri(file).unwrap();
    notify(
        s,
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": uri.as_str(), "type": 2}]}),
    );
}

/// The marks an editor with the file open gets.
fn marks(file: &Path) -> Value {
    let text = std::fs::read_to_string(file).unwrap();
    serde_json::to_value(avl_diagnostics(&text, Some(file))).unwrap()
}

/// The wing of vanilla.avl with NACA airfoils; as it is, but without its airfoil file
/// (two warnings); and cut off after its fourth line (an error).
fn models(name: &str) -> (PathBuf, [PathBuf; 3]) {
    let dir = std::env::temp_dir().join(format!("{name}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let runs = volar_testdata::workspace_root().join("reference/avl-3.52/runs");
    let good = std::fs::read_to_string(runs.join("vanilla.avl")).unwrap();
    let warned = good.replace("\r\n", "\n");
    let tail = warned.match_indices("\nSURFACE").nth(1).unwrap().0;
    let warned = warned[..tail].to_owned();
    let good = warned.replace("AFILE\nsd7037.dat", "NACA\n0012");
    let files = ["good", "warned", "broken"].map(|n| dir.join(format!("{n}.avl")));
    assert_ne!(good, warned);
    std::fs::write(&files[0], &good).unwrap();
    std::fs::write(&files[1], warned).unwrap();
    let cut = good.lines().take(4).collect::<Vec<_>>().join("\n");
    std::fs::write(&files[2], cut).unwrap();
    (dir, files)
}

#[test]
fn models_not_open_get_the_marks_an_editor_shows() {
    let (dir, files) = models("volar-check-files");
    let uris = files.each_ref().map(|f| path_to_uri(f).unwrap());
    let [good, warned, broken] = &uris;
    let gone = path_to_uri(&dir.join("gone.avl")).unwrap();
    let mut s = Server::new();
    let answer = check(&mut s, &[good, warned, broken, &gone]);
    assert_eq!(
        answer,
        json!([
            counts(good, 0, 0),
            counts(warned, 0, 2),
            counts(broken, 1, 0),
            counts(&gone, Value::Null, Value::Null),
        ])
    );
    let want: Vec<(String, Value)> = (uris.iter().zip(&files))
        .map(|(u, f)| (u.as_str().to_owned(), marks(f)))
        .chain([(gone.as_str().to_owned(), json!([]))])
        .collect();
    assert_eq!(published(&mut s), want);
    assert_eq!(want[0].1, json!([]));
    assert_eq!(want[1].1[0]["severity"], 2);
    assert_eq!(want[2].1[0]["severity"], 1);

    // The missing airfoil written, and the broken model mended: each change
    // marks the checked models again.
    std::fs::write(
        dir.join("sd7037.dat"),
        "flat\n1 0\n0.5 0.05\n0 0\n0.5 -0.05\n1 0\n",
    )
    .unwrap();
    changed(&mut s, &dir.join("sd7037.dat"));
    let now = published(&mut s);
    assert_eq!(now.len(), 4);
    assert_eq!(now[1], (warned.as_str().to_owned(), marks(&files[1])));
    assert_eq!(now[1].1, json!([]));
    assert_eq!(now[2], want[2]);
    std::fs::copy(&files[0], &files[2]).unwrap();
    changed(&mut s, &files[2]);
    let now = published(&mut s);
    assert!(now.iter().all(|(_, marks)| *marks == json!([])), "{now:?}");
    // A file no model reads changes nothing.
    changed(&mut s, &dir.join("notes.md"));
    assert_eq!(published(&mut s), []);

    // A model deleted has no marks left.
    std::fs::write(&files[2], "cut short\n").unwrap();
    changed(&mut s, &files[2]);
    assert_eq!(published(&mut s)[2].1, marks(&files[2]));
    std::fs::remove_file(&files[2]).unwrap();
    changed(&mut s, &files[2]);
    assert_eq!(
        published(&mut s)[2],
        (broken.as_str().to_owned(), json!([]))
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_open_model_keeps_its_editors_marks() {
    let (dir, files) = models("volar-check-open");
    let uris = files.each_ref().map(|f| path_to_uri(f).unwrap());
    let [good, _, broken] = &uris;
    let mut s = Server::new();
    // The editor has mended the broken model, but not saved it.
    let text = std::fs::read_to_string(&files[0]).unwrap();
    let open = |s: &mut Server| {
        notify(
            s,
            "textDocument/didOpen",
            json!({"textDocument": {"uri": broken.as_str(), "languageId": "avl", "version": 1, "text": text}}),
        );
    };
    let close = |s: &mut Server| {
        notify(
            s,
            "textDocument/didClose",
            json!({"textDocument": {"uri": broken.as_str()}}),
        );
    };
    open(&mut s);
    assert_eq!(published(&mut s), [(broken.as_str().to_owned(), json!([]))]);
    // Counted as the editor has it, and its marks not sent again.
    let answer = check(&mut s, &[good, broken]);
    assert_eq!(answer, json!([counts(good, 0, 0), counts(broken, 0, 0)]));
    assert_eq!(published(&mut s), [(good.as_str().to_owned(), json!([]))]);
    changed(&mut s, &files[0]);
    let sent = published(&mut s);
    let named: Vec<&str> = sent.iter().map(|(u, _)| u.as_str()).collect();
    assert_eq!(named, [good.as_str(), broken.as_str()]);
    assert_eq!(sent[1].1, json!([]), "the editor's text, not the disk's");
    // Closed without saving: the marks of the file on disk.
    close(&mut s);
    assert_eq!(
        published(&mut s),
        [(broken.as_str().to_owned(), marks(&files[2]))]
    );
    // The next check leaves it out: its marks go, and closing an editor
    // clears them again, as before any check.
    assert_eq!(check(&mut s, &[good]), json!([counts(good, 0, 0)]));
    let sent = published(&mut s);
    assert_eq!(sent[0], (broken.as_str().to_owned(), json!([])));
    assert_eq!(sent.len(), 2);
    open(&mut s);
    published(&mut s);
    close(&mut s);
    assert_eq!(published(&mut s), [(broken.as_str().to_owned(), json!([]))]);
    // None at all: everything goes.
    assert_eq!(check(&mut s, &[]), json!([]));
    assert_eq!(published(&mut s), [(good.as_str().to_owned(), json!([]))]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_model_with_a_hidden_mark_reads_as_in_an_editor() {
    let (dir, files) = models("volar-check-mark");
    let text = std::fs::read(&files[1]).unwrap();
    std::fs::write(&files[1], [b"\xef\xbb\xbf".as_slice(), &text].concat()).unwrap();
    let uri = path_to_uri(&files[1]).unwrap();
    let mut s = Server::new();
    check(&mut s, &[&uri]);
    let closed = published(&mut s);
    // An editor shows the text without the mark.
    let text = String::from_utf8(text).unwrap();
    notify(
        &mut s,
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri.as_str(), "languageId": "avl", "version": 1, "text": text}}),
    );
    assert_eq!(closed, published(&mut s));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn bad_parameters_are_refused() {
    let mut s = Server::new();
    for params in [
        json!({}),
        json!({"uris": 3}),
        json!({"uris": [3]}),
        Value::Null,
    ] {
        let r = s.handle_request(Request::new(
            RequestId::from(1),
            "volar/checkFiles".to_owned(),
            params.clone(),
        ));
        let e = r.response_result.unwrap_err();
        assert_eq!(e.message, "bad volar/checkFiles parameters", "{params}");
    }
    assert!(s.take_outbox().is_empty());
}

/// Who has the answer has the marks it counts: they are sent first.
#[test]
fn the_marks_come_before_the_answer() {
    use lsp_server::{Connection, Message};
    let (dir, files) = models("volar-check-order");
    let uris = files.each_ref().map(|f| path_to_uri(f).unwrap());
    let (server, client) = Connection::memory();
    let running = std::thread::spawn(move || volar_lsp::run(&server).map_err(|e| e.to_string()));
    let request = |id: i32, method: &str, params: Value| {
        let r = Request::new(RequestId::from(id), method.to_owned(), params);
        client.sender.send(Message::Request(r)).unwrap();
    };
    let tell = |method: &str, params: Value| {
        let n = Notification::new(method.to_owned(), params);
        client.sender.send(Message::Notification(n)).unwrap();
    };
    let next = || match client.receiver.recv().unwrap() {
        Message::Response(r) => format!("answer {}", r.id),
        Message::Notification(n) => n.params["uri"].as_str().unwrap().to_owned(),
        Message::Request(r) => panic!("{r:?}"),
    };
    request(1, "initialize", json!({"capabilities": {}}));
    assert_eq!(next(), "answer 1");
    tell("initialized", json!({}));
    let names = uris.each_ref().map(|u| u.as_str());
    request(2, "volar/checkFiles", json!({ "uris": names }));
    assert_eq!(
        std::array::from_fn(|_| next()),
        [names[0], names[1], names[2], "answer 2"]
    );
    request(3, "shutdown", Value::Null);
    assert_eq!(next(), "answer 3");
    tell("exit", Value::Null);
    running.join().unwrap().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}
