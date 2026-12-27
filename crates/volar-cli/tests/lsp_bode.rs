//! T3348: `volar/bode` of the language server is `volar bode --json` of the run
//! case for the control or gust it is asked for, with the unsaved `.run` and
//! `.mass` editors in the files' places.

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
            "volar-lsp-bode-{tag}-{}",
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

    /// `volar bode FILE --case CASE --json --quiet ARGS`: its JSON, null for none, and its messages.
    fn cli(&self, file: &str, case: usize, args: &[&str]) -> (Value, String) {
        let out = Command::new(VOLAR)
            .current_dir(&self.0)
            .arg("bode")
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
        volar_lsp::run::BODE_METHOD.to_string(),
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

/// Every run case of two samples, a control and a gust.
#[test]
fn every_case_is_volar_bode_json() {
    let m = Models::new("cases");
    for (file, cases, control) in [("bd.avl", 7, "elevator"), ("supra.avl", 5, "rudder")] {
        let (mut s, uri) = m.server(file);
        let mut seen: Vec<Value> = Vec::new();
        for case in 1..=cases {
            for (input, args) in [
                (
                    json!({"control": control, "frequency": " 0.1 : 10 : 5, 20 "}),
                    vec!["--control".to_string(), control.to_string()],
                ),
                (
                    json!({"gust": "w", "frequency": "0.1:10:5,20"}),
                    vec!["--gust".to_string(), "w".to_string()],
                ),
            ] {
                let got = ask(&mut s, &uri, case, input, json!({})).unwrap();
                assert_eq!(said(&got), (true, false, None), "{file} {case} {args:?}");
                let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
                args.extend(["--frequency", "0.1:10:5,20"]);
                let (want, messages) = m.cli(file, case, &args);
                assert_eq!((&got["result"], messages.as_str()), (&want, ""), "{args:?}");
                assert_eq!(want["case"], json!(case));
                assert_eq!(want["series"]["frequency"].as_array().unwrap().len(), 6);
                assert!(!seen.contains(&want["series"]), "{file} {case} {args:?}");
                seen.push(want["series"].clone());
            }
        }
        // There is no further case.
        let past = json!({"control": control});
        let got = ask(&mut s, &uri, cases + 1, past, json!({})).unwrap();
        let (none, message) = m.cli(file, cases + 1, &["--control", control]);
        assert_eq!((none, message.is_empty()), (Value::Null, false));
        assert_eq!(said(&got), (false, false, Some(message.as_str())));
    }
}

#[test]
fn every_option_is_the_command_s() {
    let m = Models::new("options");
    let (mut s, uri) = m.server("bd.avl");
    let with = |more: Value| {
        let mut input = json!({"control": "elevator", "frequency": "1:4:3"});
        for (key, v) in more.as_object().unwrap() {
            input[key] = v.clone();
        }
        input
    };
    let plain = ask(&mut s, &uri, 1, with(json!({})), json!({})).unwrap()["result"].clone();
    let q = |gain: &str| json!({"state": "q", "gain": gain});
    let washed = json!({"state": "q", "gain": "-0.1", "washout": " 2 ", "servo": "0.1 "});
    let forces = json!({"forceOptions": ["trailing-legs"]});
    for (more, params, args) in [
        (json!({"degrees": true}), json!({}), vec!["--degrees"]),
        (json!({"db": true}), json!({}), vec!["--db"]),
        (
            json!({"loop": q(" -0.1 ")}),
            json!({}),
            vec!["--loop=q=-0.1"],
        ),
        (
            json!({"loop": washed}),
            json!({}),
            vec!["--loop=q=-0.1", "--washout=2", "--servo=0.1"],
        ),
        (json!({}), forces, vec!["--trailing-legs"]),
    ] {
        let got = ask(&mut s, &uri, 1, with(more), params).unwrap();
        let args = [&["--control=elevator", "--frequency=1:4:3"][..], &args].concat();
        let (want, message) = m.cli("bd.avl", 1, &args);
        let message = Some(message.as_str()).filter(|t| !t.is_empty());
        assert_eq!(said(&got), (want.is_object(), false, message), "{args:?}");
        assert_eq!(got["result"], want, "{args:?}");
        assert_ne!(got["result"], plain, "{args:?}");
    }
    let off = with(json!({"degrees": false, "db": false}));
    let got = ask(&mut s, &uri, 1, off, json!({})).unwrap();
    assert_eq!(got["result"], plain);
    // Without frequencies they are the command's own.
    let got = ask(&mut s, &uri, 1, json!({"gust": "v"}), json!({})).unwrap();
    assert_eq!(got["result"], m.cli("bd.avl", 1, &["--gust=v"]).0);
}

#[test]
fn section_polars_trim_the_case() {
    let m = Models::new("polars");
    let (mut s, uri) = m.server("test.avl");
    let input = json!({"gust": "w", "frequency": "1"});
    let plain = ask(&mut s, &uri, 1, input.clone(), json!({})).unwrap();
    let with = ask(&mut s, &uri, 1, input, json!({"sectionPolars": true})).unwrap();
    let args = ["--gust=w", "--frequency=1", "--polars=test.polars"];
    assert_eq!(plain["result"], m.cli("test.avl", 1, &args[..2]).0);
    assert_eq!(with["result"], m.cli("test.avl", 1, &args).0);
    assert!(with["result"].is_object());
    assert_ne!(plain["result"]["series"], with["result"]["series"]);
}

#[test]
fn unsaved_editors_are_in_the_files_places() {
    let m = Models::new("unsaved");
    let (mut s, uri) = m.server("bd.avl");
    let input = json!({"control": "elevator", "frequency": "1:4:3"});
    let run = m.text("bd.run").replace("0.700000", "0.500000");
    let mass = m.text("bd.mass").replace("0.0254 m", "0.0300 m");
    assert!(run != m.text("bd.run") && mass != m.text("bd.mass"));
    m.open(&mut s, "bd.run", "avl-run", &run);
    m.open(&mut s, "bd.mass", "avl-mass", &mass);
    let got = ask(&mut s, &uri, 2, input, json!({})).unwrap();
    assert_eq!(said(&got), (true, true, None));
    std::fs::write(m.0.join("copy.run"), &run).unwrap();
    std::fs::write(m.0.join("copy.mass"), &mass).unwrap();
    let own = ["--control=elevator", "--frequency=1:4:3"];
    let (run, mass) = ("--run=copy.run", "--mass=copy.mass");
    let want = |more: &[&str]| m.cli("bd.avl", 2, &[&own, more].concat()).0["series"].clone();
    assert_eq!(got["result"]["series"], want(&[run, mass]));
    // Each of the two counts.
    assert_ne!(got["result"]["series"], want(&[run]));
    assert_ne!(got["result"]["series"], want(&[mass]));
    assert!(!std::fs::read_dir(&m.0).unwrap().any(|e| {
        let name = e.unwrap().file_name();
        name.to_string_lossy().starts_with(".volar-unsaved-")
    }));
}

#[test]
fn what_is_refused() {
    let m = Models::new("refused");
    let (mut s, uri) = m.server("bd.avl");
    // The command's own message, for what it refuses.
    for (input, args) in [
        (json!({"control": "none"}), vec!["--control=none"]),
        (json!({"gust": "x"}), vec!["--gust=x"]),
        (
            json!({"gust": "u", "frequency": "0"}),
            vec!["--gust=u", "--frequency=0"],
        ),
        (
            json!({"control": "elevator", "frequency": ""}),
            vec!["--control=elevator", "--frequency="],
        ),
        (
            json!({"control": "elevator", "loop": {"state": "alpha", "gain": "1"}}),
            vec!["--control=elevator", "--loop=alpha=1"],
        ),
        (
            json!({"gust": "u", "loop": {"state": "q", "gain": "1"}}),
            vec!["--gust=u", "--loop=q=1"],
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
    let good = json!({"textDocument": {"uri": uri}, "case": 1, "sectionPolars": false,
        "input": {"control": "elevator", "frequency": "1", "degrees": true,
            "loop": {"state": "q", "gain": "0.1", "washout": "2", "servo": "1"}}});
    assert!(request(&mut s, good.clone()).is_ok());
    for (at, bad) in [
        ("/textDocument", json!(1)),
        ("/case", json!(0)),
        ("/case", json!("1")),
        ("/sectionPolars", json!("no")),
        ("/input", Value::Null),
        ("/input", json!({"frequency": "1"})),
        ("/input", json!({"control": "elevator", "gust": "u"})),
        ("/input/control", json!(1)),
        ("/input/frequency", json!(1)),
        ("/input/degrees", json!("yes")),
        ("/input/loop", json!("q=1")),
        ("/input/loop/gain", json!(0.1)),
        ("/input/loop/state", Value::Null),
        ("/input/loop/washout", json!(2)),
        ("/input/loop/servo", json!(0.1)),
    ] {
        let mut params = good.clone();
        *params.pointer_mut(at).unwrap() = bad;
        let refused = request(&mut s, params).unwrap_err();
        assert_eq!(refused, "bad volar/bode parameters", "{at}");
    }
    let mut options = good.clone();
    options["forceOptions"] = json!(["none such"]);
    assert_eq!(
        request(&mut s, options).unwrap_err(),
        "bad volar/bode parameters"
    );
    // A document that is not an open .avl file, and no program.
    let mut closed = good.clone();
    closed["textDocument"]["uri"] = json!("file:///no/such.avl");
    assert_eq!(request(&mut s, closed).unwrap(), Value::Null);
    let run = m.open(&mut s, "bd.run", "avl-run", &m.text("bd.run"));
    let mut other = good.clone();
    other["textDocument"]["uri"] = json!(run);
    assert_eq!(request(&mut s, other).unwrap(), Value::Null);
    s.set_cli(None);
    let none = request(&mut s, good).unwrap();
    assert_eq!(none["ok"], false);
    assert_eq!(none["result"], Value::Null);
}
