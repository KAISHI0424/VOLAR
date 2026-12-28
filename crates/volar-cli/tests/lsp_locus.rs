//! T3284: `volar/locus` of the language server is `volar locus --json` of the
//! run case over the speed, the mass, the center of gravity or a damper's gain it is asked for, with
//! the unsaved `.run` and `.mass` editors in the files' places.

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
            "volar-lsp-locus-{tag}-{}",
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

    /// `volar locus FILE --case CASE --json --quiet ARGS`: its JSON, null for none, and its messages.
    fn cli(&self, file: &str, case: usize, args: &[&str]) -> (Value, String) {
        let out = Command::new(VOLAR)
            .current_dir(&self.0)
            .arg("locus")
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

fn ask(s: &mut Server, uri: &str, case: usize, sweep: Value, more: Value) -> Result<Value, String> {
    let mut params = json!({"textDocument": {"uri": uri}, "case": case, "sweep": sweep});
    for (key, v) in more.as_object().unwrap() {
        params[key] = v.clone();
    }
    request(s, params)
}

fn request(s: &mut Server, params: Value) -> Result<Value, String> {
    s.handle_request(Request::new(
        RequestId::from(1),
        volar_lsp::run::LOCUS_METHOD.to_string(),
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

#[test]
fn every_sweep_is_volar_locus_json() {
    let m = Models::new("sweeps");
    let (mut s, uri) = m.server("bd.avl");
    let speed = json!({"parameter": "speed", "range": "20:60:5"});
    let level = json!({"parameter": "speed", "range": " 20 : 60 : 5 ", "level": true});
    let mass = json!({"parameter": "mass", "range": "1:3:3"});
    let cg = json!({"parameter": "cg", "range": "3 : 4 : 3"});
    let gain = json!({"parameter": "loop", "control": "elevator", "state": "q", "range": "-1:0:3"});
    let mut degrees = gain.clone();
    degrees["degrees"] = json!(true);
    let mut washed = gain.clone();
    washed["washout"] = json!(" 0.5 ");
    let mut lagged = washed.clone();
    lagged["servo"] = json!("0.1 ");
    let mut seen: Vec<Value> = Vec::new();
    for (case, sweep, args, columns, rows) in [
        (1, &speed, vec!["--speed", "20:60:5"], "velocity", 5),
        (3, &speed, vec!["--speed", "20:60:5"], "velocity", 5),
        (
            1,
            &level,
            vec!["--speed", "20:60:5", "--level"],
            "velocity",
            5,
        ),
        (1, &mass, vec!["--mass", "1:3:3"], "mass", 3),
        (1, &cg, vec!["--cg", "3:4:3"], "X_cg", 3),
        (2, &cg, vec!["--cg", "3:4:3"], "X_cg", 3),
        (
            1,
            &gain,
            vec!["--loop", "q=-1:0:3", "--control", "elevator"],
            "gain",
            3,
        ),
        (
            1,
            &degrees,
            vec!["--loop", "q=-1:0:3", "--control", "elevator", "--degrees"],
            "gain",
            3,
        ),
        (
            1,
            &washed,
            vec!["--loop=q=-1:0:3", "--control=elevator", "--washout=0.5"],
            "gain",
            3,
        ),
        (
            1,
            &lagged,
            vec![
                "--loop=q=-1:0:3",
                "--control=elevator",
                "--washout=0.5",
                "--servo=0.1",
            ],
            "gain",
            3,
        ),
    ] {
        let got = ask(&mut s, &uri, case, sweep.clone(), json!({})).unwrap();
        assert_eq!(said(&got), (true, false, None), "{args:?}");
        let (want, messages) = m.cli("bd.avl", case, &args);
        assert_eq!((&got["result"], messages.as_str()), (&want, ""), "{args:?}");
        assert_eq!(want["parameter"], columns);
        assert_eq!(want["series"][columns].as_array().unwrap().len(), rows);
        // No two of these sweeps are the same.
        assert!(!seen.contains(&want["series"]), "{args:?}");
        seen.push(want["series"].clone());
    }
    // T3294: where a mode turns unstable or stable.
    let mut with = json!({"parameter": "speed", "range": "2.8:8.4:3", "crossings": true});
    let got = ask(&mut s, &uri, 1, with.clone(), json!({})).unwrap();
    let args = ["--speed", "2.8:8.4:3", "--crossings"];
    assert_eq!(got["result"], m.cli("bd.avl", 1, &args).0);
    assert_eq!(got["result"]["crossings"].as_array().unwrap().len(), 1);
    with["crossings"] = json!(false);
    let got = ask(&mut s, &uri, 1, with.clone(), json!({})).unwrap();
    assert_eq!(got["result"], m.cli("bd.avl", 1, &args[..2]).0);
    with["crossings"] = json!("yes");
    assert!(ask(&mut s, &uri, 1, with, json!({})).is_err());
    // T3335: each mode's level, for two classes.
    let few = json!({"parameter": "speed", "range": "3:6:7"});
    for (levels, class) in [("B,I", "I"), ("A,IIL", "IIL")] {
        let got = ask(&mut s, &uri, 1, few.clone(), json!({"levels": levels})).unwrap();
        let args = ["--speed", "3:6:7", "--levels", levels];
        assert_eq!(said(&got), (true, false, None));
        assert_eq!(got["result"], m.cli("bd.avl", 1, &args).0);
        assert_eq!(got["result"]["levels"]["class"], class);
        assert_eq!(got["result"]["mode_levels"].as_array().unwrap().len(), 8);
    }
    // The force options (T3179), and one that is none.
    let forces = json!({"forceOptions": ["trailing-legs"]});
    let got = ask(&mut s, &uri, 1, speed.clone(), forces).unwrap();
    let args = ["--speed", "20:60:5", "--trailing-legs"];
    assert_eq!(got["result"], m.cli("bd.avl", 1, &args).0);
    assert_ne!(got["result"]["series"], seen[0]);
}

#[test]
fn section_polars_and_a_trim_for_each_speed() {
    let m = Models::new("polars");
    let (mut s, uri) = m.server("test.avl");
    let speed = json!({"parameter": "speed", "range": "20:40:3"});
    let mut each = speed.clone();
    each["trimEach"] = json!(true);
    let on = json!({"sectionPolars": true});
    let plain = ask(&mut s, &uri, 1, speed.clone(), json!({})).unwrap();
    let with = ask(&mut s, &uri, 1, speed.clone(), on.clone()).unwrap();
    let trimmed = ask(&mut s, &uri, 1, each.clone(), on).unwrap();
    let args = [
        "--speed",
        "20:40:3",
        "--polars",
        "test.polars",
        "--trim-each",
    ];
    for (got, n) in [(&plain, 2), (&with, 4), (&trimmed, 5)] {
        assert_eq!(said(got), (true, false, None));
        assert_eq!(got["result"], m.cli("test.avl", 1, &args[..n]).0);
    }
    assert_ne!(plain["result"]["series"], with["result"]["series"]);
    assert_eq!(trimmed["result"]["trims"].as_array().unwrap().len(), 3);
    // Without the polars the command says what is missing.
    let refused = ask(&mut s, &uri, 1, each, json!({})).unwrap();
    let (none, message) = m.cli("test.avl", 1, &["--speed", "20:40:3", "--trim-each"]);
    assert_eq!(none, Value::Null);
    assert!(message.contains("--polars"), "{message}");
    assert_eq!(said(&refused), (false, false, Some(message.as_str())));
}

#[test]
fn unsaved_editors_and_the_eigenvalue_file() {
    let m = Models::new("unsaved");
    let (mut s, uri) = m.server("bd.avl");
    let speed = json!({"parameter": "speed", "range": "20:60:5"});
    let saved = ask(&mut s, &uri, 2, speed.clone(), json!({})).unwrap();
    // The file is written over the one that is there, and is the command's.
    let eig = m.0.join("a file.eig");
    std::fs::write(&eig, "old").unwrap();
    let written = json!({"eig": eig.to_str().unwrap()});
    let got = ask(&mut s, &uri, 2, speed.clone(), written).unwrap();
    assert_eq!(got, saved);
    let own = m.0.join("own.eig");
    let args = ["--speed", "20:60:5", "--eig", own.to_str().unwrap()];
    m.cli("bd.avl", 2, &args);
    let bytes = std::fs::read(&eig).unwrap();
    assert!(bytes.len() > 500);
    assert_eq!(bytes, std::fs::read(&own).unwrap());

    // Both editors with another text: another CL to trim to, and length unit.
    let run = m.text("bd.run").replace("0.700000", "0.500000");
    let mass = m.text("bd.mass").replace("0.0254 m", "0.0300 m");
    assert!(run != m.text("bd.run") && mass != m.text("bd.mass"));
    m.open(&mut s, "bd.run", "avl-run", &run);
    m.open(&mut s, "bd.mass", "avl-mass", &mass);
    let got = ask(&mut s, &uri, 2, speed, json!({})).unwrap();
    assert_eq!(said(&got), (true, true, None));
    std::fs::write(m.0.join("copy.run"), &run).unwrap();
    std::fs::write(m.0.join("copy.mass"), &mass).unwrap();
    let args = ["--run", "copy.run", "--mass-file", "copy.mass"];
    let args = [&args[..], &["--speed", "20:60:5"]].concat();
    assert_eq!(
        got["result"]["series"],
        m.cli("bd.avl", 2, &args).0["series"]
    );
    // Each of the two counts.
    for args in [&args[2..], &[&args[..2], &args[4..]].concat()] {
        assert_ne!(
            got["result"]["series"],
            m.cli("bd.avl", 2, args).0["series"]
        );
    }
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
    for (case, sweep, args) in [
        (
            1,
            json!({"parameter": "speed", "range": "20:60"}),
            vec!["--speed=20:60"],
        ),
        (
            99,
            json!({"parameter": "mass", "range": "1:2:2"}),
            vec!["--mass=1:2:2"],
        ),
        (
            1,
            json!({"parameter": "loop", "control": "none", "state": "q", "range": "0:1:2"}),
            vec!["--loop=q=0:1:2", "--control=none"],
        ),
        (
            1,
            json!({"parameter": "loop", "control": "elevator", "state": "q", "range": "0:1:2",
                "washout": "0"}),
            vec!["--loop=q=0:1:2", "--control=elevator", "--washout=0"],
        ),
        (
            1,
            json!({"parameter": "mass", "range": "1:2:2", "level": true}),
            vec!["--mass=1:2:2", "--level"],
        ),
    ] {
        let got = ask(&mut s, &uri, case, sweep, json!({})).unwrap();
        let (none, message) = m.cli("bd.avl", case, &args);
        assert_eq!((none, message.is_empty()), (Value::Null, false), "{args:?}");
        // clap names the options that were given in the order they came.
        assert_eq!(
            said(&got),
            (false, false, Some(message.as_str())),
            "{args:?}"
        );
        assert_eq!(got["result"], Value::Null);
    }
    // Requests that are none.
    let good = json!({"parameter": "speed", "range": "20:60:5"});
    let params = json!({"textDocument": {"uri": uri}, "case": 1, "sweep": good});
    assert_eq!(request(&mut s, params.clone()).unwrap()["ok"], true);
    for (key, bad) in [
        ("textDocument", Value::Null),
        ("case", json!(0)),
        ("case", Value::Null),
        ("sweep", Value::Null),
        ("sweep", json!({"range": "20:60:5"})),
        ("sweep", json!({"parameter": "speed"})),
        ("sweep", json!({"parameter": "beta", "range": "20:60:5"})),
        (
            "sweep",
            json!({"parameter": "loop", "range": "0:1:2", "state": "q"}),
        ),
        (
            "sweep",
            json!({"parameter": "loop", "range": "0:1:2", "control": "elevator"}),
        ),
        (
            "sweep",
            json!({"parameter": "loop", "range": "0:1:2", "control": "elevator", "state": "q",
                "washout": 4}),
        ),
        (
            "sweep",
            json!({"parameter": "speed", "range": "20:60:5", "level": 1}),
        ),
        ("sectionPolars", json!("yes")),
        ("forceOptions", json!(["none-such"])),
        ("eig", json!(3)),
        ("levels", json!("D,I")),
        ("levels", json!("B, I")),
        ("levels", json!("")),
        ("levels", Value::Null),
    ] {
        let mut p = params.clone();
        p[key] = bad.clone();
        let err = request(&mut s, p).unwrap_err();
        assert_eq!(err, "bad volar/locus parameters", "{key}: {bad}");
    }
    // Another kind of file, and no program.
    let run = m.open(&mut s, "bd.run", "avl-run", &m.text("bd.run"));
    assert_eq!(
        ask(&mut s, &run, 1, params["sweep"].clone(), json!({})),
        Ok(Value::Null)
    );
    let text = m.text("bd.avl");
    let gone = volar_lsp::run::locus(
        None,
        &m.path("bd.avl"),
        (1, &[], None),
        &text,
        None,
        None,
        (false, &[], None),
    );
    assert!(
        gone["error"]
            .as_str()
            .unwrap()
            .starts_with("can't find the volar program")
    );
    assert_eq!(
        (&gone["ok"], &gone["result"]),
        (&json!(false), &Value::Null)
    );
}
