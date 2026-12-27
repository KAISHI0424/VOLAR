//! T3352: `volar/response` of the language server is `volar response --json` of
//! the run case for the control or gust it is asked for, with the unsaved
//! `.run` and `.mass` editors in the files' places.

use std::path::{Path, PathBuf};
use std::process::Command;

use lsp_server::{Notification, Request, RequestId};
use serde_json::{Value, json};
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_testdata::runs_dir;

const VOLAR: &str = env!("CARGO_BIN_EXE_volar");

/// A folder with bd's files, and test.avl's with section polars.
struct Models(PathBuf);

impl Models {
    fn new(tag: &str) -> Models {
        let dir = std::env::temp_dir().join(format!(
            "volar-lsp-response-{tag}-{}",
            volar_testdata::test_id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for e in std::fs::read_dir(runs_dir()).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_file() {
                std::fs::copy(e.path(), dir.join(e.file_name())).unwrap();
            }
        }
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/polars");
        for (from, to) in [
            ("stall.polars", "test.polars"),
            ("stall.csv", "stall.csv"),
            ("test.run", "test.run"),
        ] {
            std::fs::copy(data.join(from), dir.join(to)).unwrap();
        }
        Models(dir)
    }

    /// The file's path as the server names it.
    fn path(&self, file: &str) -> PathBuf {
        let uri = path_to_uri(&self.0.join(file)).unwrap();
        volar_lsp::diagnostics::uri_to_path(&uri).unwrap()
    }

    /// `volar response FILE --case CASE --json --quiet ARGS`: its JSON, null for none, and its messages.
    fn cli(&self, file: &str, case: usize, args: &[&str]) -> (Value, String) {
        let out = Command::new(VOLAR)
            .current_dir(&self.0)
            .arg("response")
            .arg(self.path(file))
            .args(["--case", &case.to_string(), "--json", "--quiet"])
            .args(args)
            .output()
            .unwrap();
        (
            serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
            String::from_utf8_lossy(&out.stderr).trim_end().to_string(),
        )
    }

    fn text(&self, file: &str) -> String {
        let bytes = std::fs::read(self.0.join(file)).unwrap();
        String::from_utf8(bytes).unwrap().replace("\r\n", "\n")
    }

    fn open(&self, s: &mut Server, file: &str, language: &str, text: &str) -> String {
        let uri = path_to_uri(&self.0.join(file))
            .unwrap()
            .as_str()
            .to_string();
        s.handle_notification(Notification::new(
            "textDocument/didOpen".to_string(),
            json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
        ));
        s.take_outbox();
        uri
    }

    /// A server with the saved `file` open, and its URI.
    fn server(&self, file: &str) -> (Server, String) {
        let mut s = Server::default();
        s.set_cli(Some(VOLAR.into()));
        let text = String::from_utf8(std::fs::read(self.0.join(file)).unwrap()).unwrap();
        let uri = self.open(&mut s, file, "avl", &text);
        (s, uri)
    }
}

impl Drop for Models {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ask(s: &mut Server, uri: &str, case: usize, input: Value, more: Value) -> Result<Value, String> {
    let mut params = json!({"textDocument": {"uri": uri}, "case": case, "input": input});
    for (key, v) in more.as_object().unwrap() {
        params[key] = v.clone();
    }
    request(s, params)
}

fn request(s: &mut Server, params: Value) -> Result<Value, String> {
    s.handle_request(Request::new(
        RequestId::from(1),
        volar_lsp::run::RESPONSE_METHOD.to_string(),
        params,
    ))
    .response_result
    .map_err(|e| e.message)
}

/// The answer's `ok`, `stale` and `error`.
fn said(answer: &Value) -> (bool, bool, Option<&str>) {
    let flag = |key: &str| answer[key].as_bool().unwrap();
    (flag("ok"), flag("stale"), answer["error"].as_str())
}

/// Every run case of two samples, with every kind of input.
#[test]
fn every_case_and_input_is_volar_response_json() {
    let m = Models::new("cases");
    for (file, cases, control) in [("bd.avl", 7, "elevator"), ("supra.avl", 5, "rudder")] {
        let (mut s, uri) = m.server(file);
        let mut seen: Vec<Value> = Vec::new();
        for case in 1..=cases {
            for (input, args) in [
                (
                    json!({"control": control, "step": " 2 ", "time": "2", "dt": " 0.25"}),
                    vec!["--step=2", "--time=2", "--dt=0.25"],
                ),
                (
                    json!({"control": control, "step": "1", "doublet": " 0.5 ", "time": "2",
                        "dt": "0.25", "degrees": true}),
                    vec![
                        "--step=1",
                        "--doublet=0.5",
                        "--time=2",
                        "--dt=0.25",
                        "--degrees",
                    ],
                ),
                (
                    json!({"gust": "w", "step": "-1.5", "time": "2", "dt": "0.25"}),
                    vec!["--gust=w", "--step=-1.5", "--time=2", "--dt=0.25"],
                ),
                // T3357: with a damper at work.
                (
                    json!({"gust": "v", "step": "1", "time": "2", "dt": "0.25",
                        "damper": {"control": "rudder", "state": "r", "gain": " -0.5 "}}),
                    vec![
                        "--gust=v",
                        "--step=1",
                        "--time=2",
                        "--dt=0.25",
                        "--damper=rudder:r=-0.5",
                    ],
                ),
                (
                    json!({"gust": "v", "step": "1", "time": "2", "dt": "0.25", "degrees": true,
                        "damper": {"control": "rudder", "state": "r", "gain": "-0.5",
                            "washout": " 2", "servo": "0.1"}}),
                    vec![
                        "--gust=v",
                        "--step=1",
                        "--time=2",
                        "--dt=0.25",
                        "--degrees",
                        "--damper=rudder:r=-0.5",
                        "--washout=2",
                        "--servo=0.1",
                    ],
                ),
            ] {
                let of = format!("--control={control}");
                let mut all = args.clone();
                if !all.iter().any(|a| a.starts_with("--gust")) {
                    all.push(&of);
                }
                let got = ask(&mut s, &uri, case, input, json!({})).unwrap();
                assert_eq!(said(&got), (true, false, None), "{file} {case} {all:?}");
                let (want, messages) = m.cli(file, case, &all);
                assert_eq!((&got["result"], messages.as_str()), (&want, ""), "{all:?}");
                assert_eq!(want["case"], json!(case));
                assert_eq!(want["series"]["t"].as_array().unwrap().len(), 9);
                assert!(!seen.contains(&want["series"]), "{file} {case} {all:?}");
                seen.push(want["series"].clone());
            }
        }
        // There is no further case.
        let past = json!({"control": control, "step": "1"});
        let got = ask(&mut s, &uri, cases + 1, past, json!({})).unwrap();
        let of = format!("--control={control}");
        let (none, message) = m.cli(file, cases + 1, &[&of, "--step=1"]);
        assert_eq!((none, message.is_empty()), (Value::Null, false));
        assert_eq!(said(&got), (false, false, Some(message.as_str())));
    }
}

#[test]
fn the_defaults_the_settings_and_the_unsaved_editors() {
    let m = Models::new("settings");
    let (mut s, uri) = m.server("bd.avl");
    let input = json!({"control": "elevator", "step": "1", "degrees": false});
    // Without a number the command's own.
    let got = ask(&mut s, &uri, 1, input.clone(), json!({})).unwrap();
    let plain = m.cli("bd.avl", 1, &["--control=elevator", "--step=1"]);
    assert_eq!((&got["result"], plain.1.as_str()), (&plain.0, ""));
    assert!(plain.0.is_object());
    let forces = json!({"forceOptions": ["trailing-legs"]});
    let got = ask(&mut s, &uri, 1, input.clone(), forces).unwrap();
    let legs = m.cli(
        "bd.avl",
        1,
        &["--control=elevator", "--step=1", "--trailing-legs"],
    );
    assert_eq!(got["result"], legs.0);
    assert_ne!(legs.0["series"], plain.0["series"]);

    let run = m.text("bd.run").replace("0.700000", "0.500000");
    let mass = m.text("bd.mass").replace("0.0254 m", "0.0300 m");
    assert!(run != m.text("bd.run") && mass != m.text("bd.mass"));
    m.open(&mut s, "bd.run", "avl-run", &run);
    m.open(&mut s, "bd.mass", "avl-mass", &mass);
    let got = ask(&mut s, &uri, 2, input, json!({})).unwrap();
    assert_eq!(said(&got), (true, true, None));
    std::fs::write(m.0.join("copy.run"), &run).unwrap();
    std::fs::write(m.0.join("copy.mass"), &mass).unwrap();
    let (run, mass) = ("--run=copy.run", "--mass=copy.mass");
    let want = |more: &[&str]| {
        let args = [&["--control=elevator", "--step=1"], more].concat();
        m.cli("bd.avl", 2, &args).0["series"].clone()
    };
    assert_eq!(got["result"]["series"], want(&[run, mass]));
    // Each of the two counts.
    assert_ne!(got["result"]["series"], want(&[run]));
    assert_ne!(got["result"]["series"], want(&[mass]));

    // The section polars.
    let (mut s, uri) = m.server("test.avl");
    let input = json!({"gust": "w", "step": "1", "time": "1", "dt": "0.5"});
    let on = json!({"sectionPolars": true});
    let plain = ask(&mut s, &uri, 1, input.clone(), json!({})).unwrap();
    let with = ask(&mut s, &uri, 1, input, on).unwrap();
    let args = [
        "--gust=w",
        "--step=1",
        "--time=1",
        "--dt=0.5",
        "--polars=test.polars",
    ];
    assert_eq!(plain["result"], m.cli("test.avl", 1, &args[..4]).0);
    assert_eq!(with["result"], m.cli("test.avl", 1, &args).0);
    assert!(with["result"].is_object());
    assert_ne!(plain["result"]["series"], with["result"]["series"]);
}

#[test]
fn what_is_refused() {
    let m = Models::new("refused");
    let (mut s, uri) = m.server("bd.avl");
    // The command's own message, for what it refuses.
    for (input, args) in [
        (
            json!({"control": "none", "step": "1"}),
            vec!["--control=none", "--step=1"],
        ),
        (
            json!({"gust": "x", "step": "1"}),
            vec!["--gust=x", "--step=1"],
        ),
        (
            json!({"control": "elevator", "step": ""}),
            vec!["--control=elevator", "--step="],
        ),
        (
            json!({"control": "elevator", "step": "1", "time": "-1"}),
            vec!["--control=elevator", "--step=1", "--time=-1"],
        ),
        (
            json!({"control": "elevator", "step": "1", "dt": "0"}),
            vec!["--control=elevator", "--step=1", "--dt=0"],
        ),
        (
            json!({"gust": "w", "step": "1", "doublet": "1"}),
            vec!["--gust=w", "--step=1", "--doublet=1"],
        ),
        (
            json!({"gust": "w", "step": "1",
                "damper": {"control": "none", "state": "r", "gain": "1"}}),
            vec!["--gust=w", "--step=1", "--damper=none:r=1"],
        ),
        (
            json!({"gust": "w", "step": "1",
                "damper": {"control": "rudder", "state": "q", "gain": "soon"}}),
            vec!["--gust=w", "--step=1", "--damper=rudder:q=soon"],
        ),
    ] {
        let got = ask(&mut s, &uri, 1, input, json!({})).unwrap();
        let (none, message) = m.cli("bd.avl", 1, &args);
        assert_eq!((none, message.is_empty()), (Value::Null, false), "{args:?}");
        assert_eq!(
            said(&got),
            (false, false, Some(message.as_str())),
            "{args:?}"
        );
        assert_eq!(got["result"], Value::Null);
    }
    // What is no request: one key of a good one wrong or gone.
    let good = json!({"textDocument": {"uri": uri}, "case": 1, "input": {"control": "elevator",
        "step": "1", "doublet": "0.5", "time": "1", "dt": "0.5", "degrees": true,
        "damper": {"control": "elevator", "state": "q", "gain": "0.1", "washout": "2", "servo": "1"}}});
    assert!(request(&mut s, good.clone()).is_ok());
    for (at, bad) in [
        ("/textDocument", json!(1)),
        ("/case", json!(0)),
        ("/input", Value::Null),
        ("/input", json!({"step": "1"})),
        (
            "/input",
            json!({"control": "elevator", "gust": "u", "step": "1"}),
        ),
        ("/input", json!({"control": "elevator"})),
        ("/input/control", json!(1)),
        ("/input/step", json!(1)),
        ("/input/doublet", Value::Null),
        ("/input/time", json!(1)),
        ("/input/dt", json!([])),
        ("/input/degrees", json!("yes")),
        ("/input/damper", Value::Null),
        ("/input/damper", json!("elevator:q=0.1")),
        ("/input/damper/control", json!(1)),
        ("/input/damper/state", Value::Null),
        ("/input/damper/gain", json!(0.1)),
        ("/input/damper/washout", json!(2)),
        ("/input/damper/servo", json!(0.1)),
    ] {
        let mut params = good.clone();
        *params.pointer_mut(at).unwrap() = bad;
        let refused = request(&mut s, params).unwrap_err();
        assert_eq!(refused, "bad volar/response parameters", "{at}");
    }
    let mut closed = good.clone();
    closed["textDocument"]["uri"] = json!("file:///no/such.avl");
    assert_eq!(request(&mut s, closed).unwrap(), Value::Null);
}
