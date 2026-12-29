//! T2382: the server asks the client to refresh inlay hints only when the
//! client said in `initialize` that it takes `workspace/inlayHint/refresh`.

use volar_lsp::Server;

fn caps(refresh: Option<bool>) -> lsp_types::ClientCapabilities {
    serde_json::from_value(serde_json::json!({
        "workspace": {"inlayHint": refresh.map_or(serde_json::json!({}), |r| serde_json::json!({"refreshSupport": r}))}
    }))
    .unwrap()
}

#[test]
fn refresh_goes_out_only_when_the_client_takes_it() {
    let mut s = Server::new();
    // No capabilities given: nothing goes out.
    s.refresh_inlay_hints();
    assert!(s.take_requests().is_empty());
    for (given, sent) in [(None, false), (Some(false), false), (Some(true), true)] {
        let mut s = Server::new();
        s.set_client_capabilities(&caps(given));
        s.refresh_inlay_hints();
        let got = s.take_requests();
        assert_eq!(got.len(), usize::from(sent), "{given:?}");
        if sent {
            assert_eq!(got[0].method, "workspace/inlayHint/refresh");
            assert_eq!(got[0].params, serde_json::Value::Null);
        }
        // Taken once.
        assert!(s.take_requests().is_empty());
    }
    let mut s = Server::new();
    s.set_client_capabilities(&lsp_types::ClientCapabilities::default());
    s.refresh_inlay_hints();
    assert!(s.take_requests().is_empty(), "no workspace capabilities");
    // Each request gets its own id.
    let mut s = Server::new();
    s.set_client_capabilities(&caps(Some(true)));
    s.refresh_inlay_hints();
    s.refresh_inlay_hints();
    let got = s.take_requests();
    assert_eq!(got.len(), 2);
    assert_ne!(got[0].id, got[1].id);
}

/// T2383: a changed .run file re-publishes the open sweep files'
/// diagnostics (here a case the old file did not have becomes valid) and
/// queues one refresh; other files change nothing.
#[test]
fn watched_run_file_change_refreshes_sweeps() {
    use lsp_server::Notification;
    let data = volar_testdata::workspace_root().join("tests/data/sweepfile");
    let dir = std::env::temp_dir().join(format!("volar-watch-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(dir.join("sub.run")).unwrap();
    // Only run case 1 at first.
    let first = &run[..run.find("\n Run case  2").unwrap() + 1];
    std::fs::write(dir.join("sub.run"), first).unwrap();
    let text = std::fs::read_to_string(data.join("sweep.toml"))
        .unwrap()
        .replace("\r\n", "\n")
        .replace("case = 1", "case = 2");
    let sweep = dir.join("t.sweep.toml");
    std::fs::write(&sweep, &text).unwrap();
    let uri: lsp_types::Uri = url_of(&sweep).parse().unwrap();
    let mut s = Server::new();
    s.set_client_capabilities(&caps(Some(true)));
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_string(),
        serde_json::json!({"textDocument": {"uri": uri.as_str(), "languageId": "volar-sweep", "version": 1, "text": text}}),
    ));
    let messages = |s: &mut Server| -> Vec<String> {
        s.take_outbox()
            .into_iter()
            .filter(|n| n.method == "textDocument/publishDiagnostics")
            .flat_map(|n| {
                n.params["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|d| d["message"].as_str().unwrap().to_string())
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    assert!(messages(&mut s).contains(&"run case 2: does not exist (1 read)".to_string()));
    let changed = |s: &mut Server, file: &str| {
        let u = url_of(&dir.join(file));
        s.handle_notification(Notification::new(
            "workspace/didChangeWatchedFiles".to_string(),
            serde_json::json!({"changes": [{"uri": u, "type": 2}]}),
        ));
    };
    // A file of another kind: nothing.
    changed(&mut s, "notes.txt");
    assert!(s.take_outbox().is_empty());
    assert!(s.take_requests().is_empty());
    std::fs::write(dir.join("sub.run"), &run).unwrap();
    changed(&mut s, "sub.run");
    let now = messages(&mut s);
    assert!(!now.iter().any(|m| m.contains("does not exist")), "{now:?}");
    let reqs = s.take_requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].method, "workspace/inlayHint/refresh");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A `file://` URL of an absolute path, as clients send them.
fn url_of(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

/// T2994: a sweep file whose section polars' side file is missing loses its
/// diagnostic once that file is written and its change reported.
#[test]
fn watched_polars_change_republishes_sweep_files() {
    use lsp_server::Notification;
    let dir =
        std::env::temp_dir().join(format!("volar-watch-polars-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/sweepfile");
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let text = volar_testdata::doc_text("tests/data/sweepfile/sweep.toml")
        .replace("case = 1", "case = 1\npolars = \"sub.polars\"");
    let uri = url_of(&dir.join("t.sweep.toml"));
    let mut s = Server::new();
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_string(),
        serde_json::json!({"textDocument": {"uri": uri, "languageId": "volar-sweep", "version": 1, "text": text}}),
    ));
    let missing = |s: &mut Server| -> Vec<bool> {
        s.take_outbox()
            .into_iter()
            .filter(|n| n.method == "textDocument/publishDiagnostics")
            .map(|n| n.params["diagnostics"].to_string().contains("polars file "))
            .collect()
    };
    assert_eq!(missing(&mut s), [true]);
    std::fs::write(dir.join("sub.polars"), "").unwrap();
    s.handle_notification(Notification::new(
        "workspace/didChangeWatchedFiles".to_string(),
        serde_json::json!({"changes": [{"uri": url_of(&dir.join("sub.polars")), "type": 1}]}),
    ));
    assert_eq!(missing(&mut s), [false]);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2391: an open .avl file whose airfoil file is missing gets that
/// diagnostic; once the file is written and its change reported, the
/// diagnostics are published again, now as for the complete folder.
#[test]
fn watched_airfoil_change_republishes_avl_files() {
    use lsp_server::Notification;
    let runs = volar_testdata::runs_dir();
    let dir = std::env::temp_dir().join(format!("volar-watch-dat-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let avl = dir.join("vanilla.avl");
    std::fs::copy(runs.join("vanilla.avl"), &avl).unwrap();
    let text = String::from_utf8_lossy(&std::fs::read(&avl).unwrap()).into_owned();
    let uri: lsp_types::Uri = url_of(&avl).parse().unwrap();
    let mut s = Server::new();
    s.set_client_capabilities(&caps(Some(true)));
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_string(),
        serde_json::json!({"textDocument": {"uri": uri.as_str(), "languageId": "avl", "version": 1, "text": text}}),
    ));
    let published = |s: &mut Server| -> Vec<serde_json::Value> {
        s.take_outbox()
            .into_iter()
            .filter(|n| n.method == "textDocument/publishDiagnostics")
            .map(|n| n.params["diagnostics"].clone())
            .collect()
    };
    let missing = published(&mut s);
    assert_eq!(missing.len(), 1);
    let want_missing =
        serde_json::to_value(volar_lsp::diagnostics::avl_diagnostics(&text, Some(&avl))).unwrap();
    assert_eq!(missing[0], want_missing);
    std::fs::copy(runs.join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let complete =
        serde_json::to_value(volar_lsp::diagnostics::avl_diagnostics(&text, Some(&avl))).unwrap();
    assert_ne!(want_missing, complete, "the missing airfoil file shows");
    s.handle_notification(Notification::new(
        "workspace/didChangeWatchedFiles".to_string(),
        serde_json::json!({"changes": [{"uri": url_of(&dir.join("sd7037.dat")), "type": 1}]}),
    ));
    assert_eq!(published(&mut s), [complete]);
    assert_eq!(s.take_requests().len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2426: an open .run file whose control line names a control the model
/// lacks is marked; once the .avl file beside it gains that control and
/// its change is reported, the marks are published again, now empty.
#[test]
fn watched_model_change_republishes_run_files() {
    use lsp_server::Notification;
    let runs = volar_testdata::runs_dir();
    let dir = std::env::temp_dir().join(format!("volar-watch-run-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let model = String::from_utf8_lossy(&std::fs::read(runs.join("bd.avl")).unwrap()).into_owned();
    // The model without its rudder: rename the rudder's CONTROL lines.
    std::fs::write(dir.join("bd.avl"), model.replace("\nrudder ", "\nyawflap ")).unwrap();
    let run = dir.join("bd.run");
    std::fs::copy(runs.join("bd.run"), &run).unwrap();
    let text = String::from_utf8_lossy(&std::fs::read(&run).unwrap()).into_owned();
    let uri: lsp_types::Uri = url_of(&run).parse().unwrap();
    let mut s = Server::new();
    s.set_client_capabilities(&caps(Some(true)));
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_string(),
        serde_json::json!({"textDocument": {"uri": uri.as_str(), "languageId": "avl-run", "version": 1, "text": text}}),
    ));
    let published = |s: &mut Server| -> Vec<serde_json::Value> {
        s.take_outbox()
            .into_iter()
            .filter(|n| n.method == "textDocument/publishDiagnostics")
            .map(|n| n.params["diagnostics"].clone())
            .collect()
    };
    let before = published(&mut s);
    assert_eq!(before.len(), 1);
    let marked = before[0].as_array().unwrap();
    assert!(!marked.is_empty());
    // T3566: and, on each case's header, what the ignored line leaves open.
    let (ignored, cases): (Vec<_>, Vec<_>) = marked
        .iter()
        .partition(|d| d["message"] == "Ignoring unrecognized variable: rudder");
    assert_eq!((ignored.len(), cases.len()), (7, 7), "{marked:?}");
    for (k, (line, case)) in ignored.iter().zip(&cases).enumerate() {
        let row = line["range"]["start"]["line"].as_u64().unwrap() + 1;
        assert_eq!(
            case["message"],
            format!(
                "run case {} can't be trimmed: without the ignored line {row}, `yawflap` has no \
                 constraint",
                k + 1
            )
        );
    }
    std::fs::write(dir.join("bd.avl"), &model).unwrap();
    s.handle_notification(Notification::new(
        "workspace/didChangeWatchedFiles".to_string(),
        serde_json::json!({"changes": [{"uri": url_of(&dir.join("bd.avl")), "type": 2}]}),
    ));
    assert_eq!(published(&mut s), [serde_json::json!([])]);
    assert_eq!(s.take_requests().len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2507: the starting-value hints of a .run file come only with the
/// client's setting, and a change of the setting refreshes the hints.
#[test]
fn start_value_hints_follow_the_setting() {
    use lsp_server::{Notification, Request, RequestId};
    use serde_json::json;
    let run = volar_testdata::workspace_root().join("reference/avl-3.52/runs/bd.run");
    let uri = volar_lsp::diagnostics::path_to_uri(&run).unwrap();
    let text = String::from_utf8_lossy(&std::fs::read(&run).unwrap()).into_owned();
    let mut s = Server::new();
    s.set_client_capabilities(&caps(Some(true)));
    s.handle_notification(Notification::new(
        "textDocument/didOpen".to_string(),
        json!({"textDocument": {"uri": uri, "languageId": "avl-run", "version": 1, "text": text}}),
    ));
    let starts = |s: &mut Server| {
        let r = s.handle_request(Request::new(
            RequestId::from(1),
            "textDocument/inlayHint".to_string(),
            json!({"textDocument": {"uri": uri}, "range": {
                "start": {"line": 0, "character": 0}, "end": {"line": 100_000, "character": 0}}}),
        ));
        let hints = r.response_result.unwrap();
        hints
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h["label"].as_str().is_some_and(|l| l.starts_with("start ")))
            .count()
    };
    assert_eq!(starts(&mut s), 0, "off at first");
    let say = |s: &mut Server, settings: serde_json::Value| {
        s.handle_notification(Notification::new(
            "workspace/didChangeConfiguration".to_string(),
            json!({ "settings": settings }),
        ));
        s.take_requests().len()
    };
    // Off as it was: no refresh.
    for off in [
        json!(null),
        json!({}),
        json!({"volar": null}),
        json!({"volar": {"startValueHints": false}}),
        json!({"volar": {"startValueHints": "yes"}}),
    ] {
        assert_eq!(say(&mut s, off.clone()), 0, "{off}");
        assert_eq!(starts(&mut s), 0, "{off}");
    }
    let on = json!({"volar": {"startValueHints": true, "autoRun": true}});
    assert_eq!(say(&mut s, on.clone()), 1, "one refresh");
    assert!(starts(&mut s) > 10);
    assert_eq!(say(&mut s, on), 0, "another setting changed");
    assert!(starts(&mut s) > 10);
    assert_eq!(say(&mut s, json!({"volar": {}})), 1);
    assert_eq!(starts(&mut s), 0);
}
