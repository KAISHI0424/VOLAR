//! T502: drive the server over an in-memory connection, as the editor does.

use std::thread;

use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, Exit, Initialized,
    Notification as _,
};
use lsp_types::request::{Initialize, Request as _, Shutdown};
use lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams, Position,
    Range, TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentItem, Uri,
    VersionedTextDocumentIdentifier,
};
use serde_json::json;
use volar_lsp::Server;

fn uri() -> Uri {
    "file:///runs/vanilla.avl".parse().unwrap()
}

fn notify<P: serde::Serialize>(method: &str, p: P) -> Notification {
    Notification::new(method.to_string(), p)
}

#[test]
fn initialize_answers_exact_capabilities_and_shutdown_ends_cleanly() {
    let (server_side, client) = Connection::memory();
    let handle = thread::spawn(move || volar_lsp::run(&server_side).map_err(|e| e.to_string()));

    client
        .sender
        .send(Message::Request(Request::new(
            RequestId::from(1),
            Initialize::METHOD.to_string(),
            json!({"capabilities": {}}),
        )))
        .unwrap();
    let Message::Response(Response {
        id,
        response_result,
    }) = client.receiver.recv().unwrap()
    else {
        panic!("expected the initialize response");
    };
    assert_eq!(id, RequestId::from(1));
    assert_eq!(
        response_result.unwrap(),
        json!({
            "capabilities": {
                "positionEncoding": "utf-16",
                "textDocumentSync": {"openClose": true, "change": 2},
                "documentSymbolProvider": true,
                "hoverProvider": true,
                "inlayHintProvider": true,
                // T1946: quick fixes for unknown sweep columns.
                "codeActionProvider": {
                "codeActionKinds": ["quickfix", "refactor", "source", "source.fixAll"]
            },
                "completionProvider": {},
                "definitionProvider": true,
                "documentHighlightProvider": true,
                "referencesProvider": true,
                "renameProvider": {"prepareProvider": true},
                "documentLinkProvider": {"resolveProvider": false},
                "foldingRangeProvider": true
            },
            "serverInfo": {"name": "volar-lsp", "version": env!("CARGO_PKG_VERSION")}
        })
    );
    client
        .sender
        .send(Message::Notification(notify(
            Initialized::METHOD,
            json!({}),
        )))
        .unwrap();

    // An unknown request gets MethodNotFound, with its name.
    client
        .sender
        .send(Message::Request(Request::new(
            RequestId::from(2),
            "volar/nothing".into(),
            json!(null),
        )))
        .unwrap();
    let Message::Response(r) = client.receiver.recv().unwrap() else {
        panic!("expected a response");
    };
    let e = r.response_result.unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (-32601, "unknown request: volar/nothing")
    );

    // An edit to a document that is not open is logged, not fatal.
    client
        .sender
        .send(Message::Notification(notify(
            DidChangeTextDocument::METHOD,
            DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier {
                    uri: uri(),
                    version: 2,
                },
                content_changes: vec![],
            },
        )))
        .unwrap();
    let Message::Notification(log) = client.receiver.recv().unwrap() else {
        panic!("expected a log message");
    };
    assert_eq!(log.method, "window/logMessage");
    assert_eq!(
        log.params,
        json!({"type": 2, "message": "edit to a document that is not open: file:///runs/vanilla.avl"})
    );

    client
        .sender
        .send(Message::Request(Request::new(
            RequestId::from(3),
            Shutdown::METHOD.to_string(),
            json!(null),
        )))
        .unwrap();
    let Message::Response(r) = client.receiver.recv().unwrap() else {
        panic!("expected the shutdown response");
    };
    assert_eq!(r.id, RequestId::from(3));
    assert_eq!(r.response_result.unwrap(), json!(null));
    client
        .sender
        .send(Message::Notification(notify(Exit::METHOD, json!(null))))
        .unwrap();
    assert_eq!(handle.join().unwrap(), Ok(()));
}

#[test]
fn open_change_close_keeps_the_text_in_sync() {
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri(),
                language_id: "avl".into(),
                version: 1,
                text: "Plane Vanilla\r\nSURFACE\r\nWing\r\n".into(),
            },
        },
    ));
    assert_eq!(s.open_documents(), 1);
    s.handle_notification(notify(
        DidChangeTextDocument::METHOD,
        DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: uri(),
                version: 2,
            },
            content_changes: vec![
                TextDocumentContentChangeEvent {
                    range: Some(Range::new(Position::new(2, 0), Position::new(2, 4))),
                    range_length: None,
                    text: "H-stab".into(),
                },
                TextDocumentContentChangeEvent {
                    range: Some(Range::new(Position::new(0, 6), Position::new(0, 6))),
                    range_length: None,
                    text: "Very ".into(),
                },
            ],
        },
    ));
    let d = s.document(&uri()).unwrap();
    assert_eq!(d.text(), "Plane Very Vanilla\r\nSURFACE\r\nH-stab\r\n");
    assert_eq!(d.version(), 2);
    // Opening and the edit each published diagnostics; nothing else was sent.
    let sent = s.take_outbox();
    assert_eq!(
        sent.iter().map(|n| n.method.as_str()).collect::<Vec<_>>(),
        ["textDocument/publishDiagnostics"; 2]
    );
    assert_eq!(sent[1].params["version"], json!(2));

    // A bad edit is logged and changes nothing.
    s.handle_notification(notify(
        DidChangeTextDocument::METHOD,
        DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: uri(),
                version: 3,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: Some(Range::new(Position::new(9, 0), Position::new(9, 0))),
                range_length: None,
                text: "x".into(),
            }],
        },
    ));
    assert_eq!(s.document(&uri()).unwrap().version(), 2);
    let sent = s.take_outbox();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].params,
        json!({"type": 2, "message": "ignored an edit to file:///runs/vanilla.avl: line 9 is past the end of the document (4 lines)"})
    );

    s.handle_notification(notify(
        DidCloseTextDocument::METHOD,
        DidCloseTextDocumentParams {
            text_document: TextDocumentIdentifier { uri: uri() },
        },
    ));
    assert_eq!(s.open_documents(), 0);
    assert!(s.document(&uri()).is_none());
    // Closing clears the file's diagnostics.
    let sent = s.take_outbox();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].params,
        json!({"uri": "file:///runs/vanilla.avl", "diagnostics": []})
    );
}

#[test]
fn document_symbol_request_answers_the_outline() {
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri(),
                language_id: "avl".into(),
                version: 1,
                text: "Plane\n0\nSURFACE\nWing\n8 1.0\n".into(),
            },
        },
    ));
    let ask = |s: &mut Server, id: i32, u: &str| {
        s.handle_request(Request::new(
            RequestId::from(id),
            "textDocument/documentSymbol".into(),
            json!({"textDocument": {"uri": u}}),
        ))
    };
    let r = ask(&mut s, 1, "file:///runs/vanilla.avl");
    assert_eq!(
        r.response_result.unwrap(),
        json!([
            {"name": "Plane", "detail": "configuration", "kind": 4,
             "range": {"start": {"line": 0, "character": 0}, "end": {"line": 1, "character": 1}},
             "selectionRange": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 5}}},
            {"name": "Wing", "detail": "Nchord 8", "kind": 5,
             "range": {"start": {"line": 2, "character": 0}, "end": {"line": 4, "character": 5}},
             "selectionRange": {"start": {"line": 2, "character": 0}, "end": {"line": 2, "character": 7}}}
        ])
    );
    // A document that is not open has no symbols; bad parameters are refused.
    assert_eq!(
        ask(&mut s, 2, "file:///x.avl").response_result.unwrap(),
        json!([])
    );
    let bad = s.handle_request(Request::new(
        RequestId::from(3),
        "textDocument/documentSymbol".into(),
        json!({"nope": 1}),
    ));
    let e = bad.response_result.unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (-32602, "bad documentSymbol parameters")
    );
}

#[test]
fn hover_request_answers_keyword_and_column_help() {
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri(),
                language_id: "avl".into(),
                version: 1,
                text: "Plane\n0.3\n0 0 0\n1 1 1\n0 0 0\nNOWAKE\n".into(),
            },
        },
    ));
    let ask = |s: &mut Server, id: i32, u: &str, line: u32, ch: u32| {
        s.handle_request(Request::new(
            RequestId::from(id),
            "textDocument/hover".into(),
            json!({"textDocument": {"uri": u}, "position": {"line": line, "character": ch}}),
        ))
    };
    assert_eq!(
        ask(&mut s, 1, "file:///runs/vanilla.avl", 1, 1)
            .response_result
            .unwrap(),
        json!({
            "contents": {"kind": "markdown", "value": "**Mach** - default freestream Mach number for the Prandtl-Glauert correction\n\nheader line 2: Mach, column 1"},
            "range": {"start": {"line": 1, "character": 0}, "end": {"line": 1, "character": 3}}
        })
    );
    assert_eq!(
        ask(&mut s, 2, "file:///runs/vanilla.avl", 5, 0)
            .response_result
            .unwrap(),
        json!({
            "contents": {"kind": "markdown", "value": "**NOWAKE**\n\nThis surface sheds no wake: its strips get no Kutta condition, so it has near-zero net lift but still a moment."},
            "range": {"start": {"line": 5, "character": 0}, "end": {"line": 5, "character": 6}}
        })
    );
    // Blank space, a closed document and bad parameters.
    assert_eq!(
        ask(&mut s, 3, "file:///runs/vanilla.avl", 2, 1)
            .response_result
            .unwrap(),
        json!(null)
    );
    assert_eq!(
        ask(&mut s, 4, "file:///x.avl", 0, 0)
            .response_result
            .unwrap(),
        json!(null)
    );
    let bad = s.handle_request(Request::new(
        RequestId::from(5),
        "textDocument/hover".into(),
        json!({"nope": 1}),
    ));
    let e = bad.response_result.unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (-32602, "bad hover parameters")
    );
}

#[test]
fn inlay_hint_request_answers_column_hints_in_the_range() {
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri(),
                language_id: "avl".into(),
                version: 1,
                text: "Plane\n0.3\n0 0 0\n1 1 1\n0 0 0\n".into(),
            },
        },
    ));
    let ask = |s: &mut Server, id: i32, u: &str, from: u32, to: u32| {
        s.handle_request(Request::new(
            RequestId::from(id),
            "textDocument/inlayHint".into(),
            json!({"textDocument": {"uri": u}, "range": {
                "start": {"line": from, "character": 0}, "end": {"line": to, "character": 0}}}),
        ))
    };
    assert_eq!(
        ask(&mut s, 1, "file:///runs/vanilla.avl", 1, 2)
            .response_result
            .unwrap(),
        json!([{
            "position": {"line": 1, "character": 0},
            "label": "Mach:",
            "kind": 2,
            "tooltip": {"kind": "markdown", "value": "**Mach** - default freestream Mach number for the Prandtl-Glauert correction\n\nheader line 2: Mach, column 1"},
            "paddingRight": true
        }])
    );
    let all = ask(&mut s, 2, "file:///runs/vanilla.avl", 0, 99)
        .response_result
        .unwrap();
    let labels: Vec<&str> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "Mach:", "iYsym:", "iZsym:", "Zsym:", "Sref:", "Cref:", "Bref:", "Xref:", "Yref:",
            "Zref:"
        ]
    );
    assert_eq!(
        ask(&mut s, 3, "file:///x.avl", 0, 99)
            .response_result
            .unwrap(),
        json!([])
    );
    let bad = s.handle_request(Request::new(
        RequestId::from(4),
        "textDocument/inlayHint".into(),
        json!({"nope": 1}),
    ));
    let e = bad.response_result.unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (-32602, "bad inlayHint parameters")
    );
}

#[test]
fn document_link_and_folding_requests() {
    let runs = volar_testdata::runs_dir();
    let uri = volar_lsp::diagnostics::path_to_uri(&runs.join("vanilla.avl")).unwrap();
    let text = std::fs::read_to_string(runs.join("vanilla.avl")).unwrap();
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.clone(),
                language_id: "avl".into(),
                version: 1,
                text,
            },
        },
    ));
    let ask = |s: &mut Server, id: i32, method: &str, u: &str| {
        s.handle_request(Request::new(
            RequestId::from(id),
            method.into(),
            json!({"textDocument": {"uri": u}}),
        ))
    };
    let links = ask(&mut s, 1, "textDocument/documentLink", uri.as_str())
        .response_result
        .unwrap();
    let links = links.as_array().unwrap();
    assert_eq!(links.len(), 2);
    assert_eq!(
        links[0]["range"],
        json!({"start": {"line": 28, "character": 0}, "end": {"line": 28, "character": 10}})
    );
    assert!(
        links[0]["target"]
            .as_str()
            .unwrap()
            .ends_with("/runs/sd7037.dat")
    );
    assert_eq!(
        links[0]["tooltip"],
        json!("sd7037.dat: SD7037, 160 points.")
    );
    let folds = ask(&mut s, 2, "textDocument/foldingRange", uri.as_str())
        .response_result
        .unwrap();
    assert_eq!(
        folds.as_array().unwrap()[..2],
        [
            json!({"startLine": 12, "endLine": 55, "kind": "region"}),
            json!({"startLine": 23, "endLine": 38, "kind": "region"})
        ]
    );
    // A document that is not open, and bad parameters.
    for (id, m) in [
        (3, "textDocument/documentLink"),
        (4, "textDocument/foldingRange"),
    ] {
        assert_eq!(
            ask(&mut s, id, m, "file:///x.avl").response_result.unwrap(),
            json!([])
        );
    }
    for (id, m, msg) in [
        (
            5,
            "textDocument/documentLink",
            "bad documentLink parameters",
        ),
        (
            6,
            "textDocument/foldingRange",
            "bad foldingRange parameters",
        ),
    ] {
        let bad = s.handle_request(Request::new(
            RequestId::from(id),
            m.into(),
            json!({"nope": 1}),
        ));
        let e = bad.response_result.unwrap_err();
        assert_eq!((e.code, e.message.as_str()), (-32602, msg));
    }
}

#[test]
fn mass_documents_get_hover_and_hints_through_the_server() {
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: "file:///runs/plane.mass".parse().unwrap(),
                language_id: "avl-mass".into(),
                version: 1,
                text: "Lunit = 1 m\n 2.0 1.0 0 0\n".into(),
            },
        },
    ));
    let hover = s.handle_request(Request::new(
        RequestId::from(1),
        "textDocument/hover".into(),
        json!({"textDocument": {"uri": "file:///runs/plane.mass"}, "position": {"line": 1, "character": 5}}),
    ));
    assert_eq!(
        hover.response_result.unwrap(),
        json!({
            "contents": {"kind": "markdown", "value": "**x** (Lunit) - x of the item's own CG (same axes and origin as the .avl file)\n\nmass table, column 2"},
            "range": {"start": {"line": 1, "character": 5}, "end": {"line": 1, "character": 8}}
        })
    );
    let hints = s.handle_request(Request::new(
        RequestId::from(2),
        "textDocument/inlayHint".into(),
        json!({"textDocument": {"uri": "file:///runs/plane.mass"},
               "range": {"start": {"line": 0, "character": 0}, "end": {"line": 9, "character": 0}}}),
    ));
    let labels: Vec<String> = hints
        .response_result
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            format!(
                "{} {}",
                h["position"]["character"],
                h["label"].as_str().unwrap()
            )
        })
        .collect();
    // T2409: and the total after the last row.
    assert_eq!(
        labels,
        [
            "1 mass:",
            "5 x:",
            "9 y:",
            "11 z:",
            "12 total 2 Munit, CG x 1 y 0 z 0 m"
        ]
    );
}

#[test]
fn completion_request_offers_keywords_where_one_fits() {
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri(),
                language_id: "avl".into(),
                version: 1,
                text: "Plane\n0\n0 0 0\n1 1 1\n0 0 0\nSE\n".into(),
            },
        },
    ));
    let ask = |s: &mut Server, id: i32, line: u32| {
        s.handle_request(Request::new(
            RequestId::from(id),
            "textDocument/completion".into(),
            json!({"textDocument": {"uri": "file:///runs/vanilla.avl"}, "position": {"line": line, "character": 2}}),
        ))
        .response_result
        .unwrap()
    };
    let items = ask(&mut s, 1, 5);
    let items = items.as_array().unwrap();
    assert_eq!(items.len(), 24);
    let section = items.iter().find(|i| i["label"] == "SECTION").unwrap();
    assert_eq!(section["kind"], json!(14));
    assert_eq!(section["insertTextFormat"], json!(2));
    assert_eq!(
        section["insertText"],
        json!("SECTION\n${1:Xle}  ${2:Yle}  ${3:Zle}  ${4:Chord}  ${5:Ainc}")
    );
    // In the header: nothing.
    assert_eq!(ask(&mut s, 2, 1), json!([]));
    let bad = s.handle_request(Request::new(
        RequestId::from(3),
        "textDocument/completion".into(),
        json!({"nope": 1}),
    ));
    let e = bad.response_result.unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (-32602, "bad completion parameters")
    );
}

#[test]
fn definition_and_references_requests() {
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri(),
                language_id: "avl".into(),
                version: 1,
                text: "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1 4 1\nSECTION\n0 0 0 1 0\nCONTROL\nflap 1 .7 0 0 0 1\nSECTION\n0 1 0 1 0\nCONTROL\nflap 1 .7 0 0 0 1\n".into(),
            },
        },
    ));
    let at = json!({"uri": "file:///runs/vanilla.avl"});
    let def = s.handle_request(Request::new(
        RequestId::from(1),
        "textDocument/definition".into(),
        json!({"textDocument": at, "position": {"line": 15, "character": 2}}),
    ));
    let loc = |line: u32| {
        json!({"uri": "file:///runs/vanilla.avl",
        "range": {"start": {"line": line, "character": 0}, "end": {"line": line, "character": 4}}})
    };
    assert_eq!(def.response_result.unwrap(), loc(11));
    let refs = s.handle_request(Request::new(
        RequestId::from(2),
        "textDocument/references".into(),
        json!({"textDocument": at, "position": {"line": 11, "character": 0}, "context": {"includeDeclaration": true}}),
    ));
    assert_eq!(refs.response_result.unwrap(), json!([loc(11), loc(15)]));
    let none = s.handle_request(Request::new(
        RequestId::from(3),
        "textDocument/definition".into(),
        json!({"textDocument": at, "position": {"line": 9, "character": 0}}),
    ));
    assert_eq!(none.response_result.unwrap(), json!(null));
    for (id, m, msg) in [
        (4, "textDocument/definition", "bad definition parameters"),
        (5, "textDocument/references", "bad references parameters"),
    ] {
        let bad = s.handle_request(Request::new(
            RequestId::from(id),
            m.into(),
            json!({"nope": 1}),
        ));
        let e = bad.response_result.unwrap_err();
        assert_eq!((e.code, e.message.as_str()), (-32602, msg));
    }
}

/// T2235: sweep files get the Mach values hover through the server.
#[test]
fn sweep_documents_get_the_mach_hover_through_the_server() {
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: "file:///runs/sweep.toml".parse().unwrap(),
                language_id: "volar-sweep".into(),
                version: 1,
                text: "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5, 1.2]\n".into(),
            },
        },
    ));
    let hover = s.handle_request(Request::new(
        RequestId::from(1),
        "textDocument/hover".into(),
        json!({"textDocument": {"uri": "file:///runs/sweep.toml"}, "position": {"line": 5, "character": 2}}),
    ));
    assert_eq!(
        hover.response_result.unwrap(),
        json!({
            "contents": {"kind": "markdown", "value": "**Mach**: the Prandtl-Glauert correction takes the subsonic range 0 <= Mach < 1.\n\nOutside it (the solve refuses these points): 1.2."},
            "range": {"start": {"line": 5, "character": 0}, "end": {"line": 5, "character": 19}}
        })
    );
}

/// T2471: textDocument/rename from an open .run document: the edit covers
/// the .avl beside it (read from disk) and the .run; a refused name is an
/// InvalidParams error with AVL's reason; a non-control word gives null.
#[test]
fn rename_a_control_through_the_server() {
    let runs = volar_testdata::runs_dir();
    let run_path = runs.join("bd.run");
    let run_uri = volar_lsp::diagnostics::path_to_uri(&run_path).unwrap();
    let avl_uri = volar_lsp::diagnostics::path_to_uri(&runs.join("bd.avl")).unwrap();
    let text = String::from_utf8(std::fs::read(&run_path).unwrap()).unwrap();
    let mut s = Server::new();
    s.handle_notification(notify(
        DidOpenTextDocument::METHOD,
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: run_uri.clone(),
                language_id: "avl-run".into(),
                version: 1,
                text: text.clone(),
            },
        },
    ));
    let row = text
        .lines()
        .position(|l| l.trim_start().starts_with("rudder "))
        .unwrap();
    let alpha = text
        .lines()
        .position(|l| l.trim_start().starts_with("alpha "))
        .unwrap();
    let ask = |s: &mut Server, line: usize, name: &str| {
        s.handle_request(Request::new(
            RequestId::from(7),
            "textDocument/rename".into(),
            json!({"textDocument": {"uri": run_uri.as_str()}, "position": {"line": line, "character": 3}, "newName": name}),
        ))
    };
    let ok = ask(&mut s, row, "yaw_flap").response_result.unwrap();
    let changes = ok["changes"].as_object().unwrap();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[avl_uri.as_str()].as_array().unwrap().len(), 3);
    assert!(changes[run_uri.as_str()].as_array().unwrap().len() >= 2);
    let bad = ask(&mut s, row, "elevator");
    let e = bad.response_result.unwrap_err();
    assert_eq!(e.code, lsp_server::ErrorCode::InvalidParams as i32);
    assert_eq!(e.message, "a control named `elevator` exists already");
    assert_eq!(
        ask(&mut s, alpha, "x").response_result.unwrap(),
        serde_json::Value::Null
    );
}

/// T2473: textDocument/prepareRename names the control's range in a .run
/// or .avl document, and answers null off a control name.
#[test]
fn prepare_rename_names_only_controls() {
    let runs = volar_testdata::runs_dir();
    let mut s = Server::new();
    let open = |s: &mut Server, name: &str, language: &str| {
        let path = runs.join(name);
        let uri = volar_lsp::diagnostics::path_to_uri(&path).unwrap();
        let text = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        s.handle_notification(notify(
            DidOpenTextDocument::METHOD,
            DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri.clone(),
                    language_id: language.into(),
                    version: 1,
                    text: text.clone(),
                },
            },
        ));
        (uri, text)
    };
    let (run_uri, run) = open(&mut s, "bd.run", "avl-run");
    let (avl_uri, _) = open(&mut s, "bd.avl", "avl");
    let ask = |s: &mut Server, u: &lsp_types::Uri, line: usize, ch: u32| {
        s.handle_request(Request::new(
            RequestId::from(9),
            "textDocument/prepareRename".into(),
            json!({"textDocument": {"uri": u.as_str()}, "position": {"line": line, "character": ch}}),
        ))
        .response_result
        .unwrap()
    };
    let row = run
        .lines()
        .position(|l| l.trim_start().starts_with("rudder "))
        .unwrap();
    let alpha = run
        .lines()
        .position(|l| l.trim_start().starts_with("alpha "))
        .unwrap();
    let lead = run.lines().nth(row).unwrap().find('r').unwrap();
    assert_eq!(
        ask(&mut s, &run_uri, row, 3),
        json!({"start": {"line": row, "character": lead}, "end": {"line": row, "character": lead + 6}})
    );
    assert_eq!(ask(&mut s, &run_uri, alpha, 2), serde_json::Value::Null);
    assert_eq!(ask(&mut s, &run_uri, row, 40), serde_json::Value::Null);
    assert_eq!(
        ask(&mut s, &avl_uri, 103, 2),
        json!({"start": {"line": 103, "character": 0}, "end": {"line": 103, "character": 6}})
    );
    assert_eq!(ask(&mut s, &avl_uri, 102, 2), serde_json::Value::Null);
}
