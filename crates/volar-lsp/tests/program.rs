//! T3377, T3383: the server's requests that wait for the `volar` program,
//! with scripts in its place that never end or say nothing: the others are
//! answered meanwhile, one program runs at a time, and a cancel or the end of
//! the server ends it. With the real program:
//! crates/volar-cli/tests/lsp_sensitivities.rs.

use std::process::Command;

use serde_json::json;
use volar_lsp::program::{Stop, output, runs_it};
use volar_lsp::sensitivities::sweep_sensitivities;

/// A folder of its own for `tag`.
fn folder(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-program-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn without_the_program_the_answer_says_so() {
    let dir = folder("none");
    // Not a file on disk: the text would be run from a copy beside it.
    let path = dir.join("s.sweep.toml");
    let ask =
        |cli: Option<&std::path::Path>| sweep_sensitivities(cli, "[sweep]\n", &path, (&[], false));
    assert_eq!(
        ask(None),
        json!({"sensitivities": null, "error": volar_lsp::run::NO_CLI})
    );
    let said = ask(Some(&dir.join("no-program")));
    let error = said["error"].as_str().unwrap();
    assert!(error.starts_with("can't run ") && error.contains("no-program"));
    // One that was stopped before it began has no answer and runs nothing.
    let stop = Stop::default();
    assert_eq!(stop.answer(|| 1), Some(1));
    stop.stop();
    assert_eq!(stop.answer(|| -> i32 { unreachable!() }), None);
    // No copy is left: the folder is empty.
    std::fs::remove_dir(&dir).unwrap();
}

/// A program after a stop is not started, and this thread's next request is
/// not the stopped one.
#[test]
fn a_stop_is_of_one_request() {
    let stop = Stop::default();
    let program = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_volar-lsp"));
        output(&mut c)
    };
    let mut said = String::new();
    let answer = stop.answer(|| {
        stop.stop();
        said = program().unwrap_err().to_string();
    });
    assert_eq!((answer, said.as_str()), (None, "cancelled"));
    // The language server itself, whose input ends at once: it is not this
    // process' input.
    let out = program().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty() && !out.stderr.is_empty());
}

/// Every request whose answer runs the program is one of [`runs_it`]: the
/// sources call `run::cli_path` for no other method.
#[test]
fn the_requests_that_run_the_program_are_known() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs"),
    )
    .unwrap();
    let mut methods: Vec<String> = Vec::new();
    for part in source.split("        if r.method == ").skip(1) {
        if part.contains("run::cli_path") {
            let head = part.split(" {").next().unwrap();
            methods.extend(head.split(" || r.method == ").map(|m| m.trim().to_string()));
        }
    }
    methods.sort();
    let mut known: Vec<String> = [
        ("run::METHOD", volar_lsp::run::METHOD),
        ("run::ROOTS_METHOD", volar_lsp::run::ROOTS_METHOD),
        ("run::LOCUS_METHOD", volar_lsp::run::LOCUS_METHOD),
        ("run::BODE_METHOD", volar_lsp::run::BODE_METHOD),
        ("run::RESPONSE_METHOD", volar_lsp::run::RESPONSE_METHOD),
        ("run::STALL_METHOD", volar_lsp::run::STALL_METHOD),
        ("run::SURVEY_METHOD", volar_lsp::run::SURVEY_METHOD),
        ("stl::METHOD", volar_lsp::stl::METHOD),
        ("sweep::RERUN_METHOD", volar_lsp::sweep::RERUN_METHOD),
        ("sweep::FIRST_METHOD", volar_lsp::sweep::FIRST_METHOD),
        ("sweep::BEST_METHOD", volar_lsp::sweep::BEST_METHOD),
        ("sweep::SUMMARY_METHOD", volar_lsp::sweep::SUMMARY_METHOD),
    ]
    .map(|(name, method)| {
        assert!(runs_it(method), "{name}");
        name.to_string()
    })
    .to_vec();
    // The one with a thread of its own.
    assert!(!runs_it(volar_lsp::sensitivities::METHOD));
    known.push("sensitivities::METHOD".to_string());
    known.sort();
    assert_eq!(methods, known);
    assert!(!runs_it("textDocument/hover"));
}

#[cfg(unix)]
mod with_scripts {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
    use volar_lsp::Server;

    /// `body` as a shell script `volar.sh` in `dir`.
    fn script(dir: &Path, body: &str) -> PathBuf {
        let file = dir.join("volar.sh");
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    /// The text of `file`, once it has a whole line.
    fn line_of(file: &Path) -> String {
        for _ in 0..12_000 {
            match std::fs::read_to_string(file) {
                Ok(s) if s.ends_with('\n') => return s.trim().to_string(),
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        panic!("{} has no line", file.display());
    }

    fn alive(process: &str) -> bool {
        let kill = format!("kill -0 {process} 2>/dev/null");
        let status = Command::new("sh").args(["-c", &kill]).status().unwrap();
        status.success()
    }

    /// Both outputs are read at once, so a program that fills one before it
    /// writes the other ends; and one without a word is told of.
    #[test]
    fn long_and_empty_outputs() {
        let dir = folder("outputs");
        let path = dir.join("s.sweep.toml");
        let ask = |cli: &Path| sweep_sensitivities(Some(cli), "", &path, (&[], false));
        let long = "head -c 300000 /dev/zero | tr '\\0' x >&2\necho '{\"paths\": []}'";
        assert_eq!(
            ask(&script(&dir, long)),
            json!({"sensitivities": {"paths": []}, "error": null})
        );
        let silent = script(&dir, "exit 3");
        let error = format!("{} gave no answer", silent.display());
        assert_eq!(ask(&silent), json!({"sensitivities": null, "error": error}));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    struct Client {
        connection: Connection,
        server: std::thread::JoinHandle<Result<(), String>>,
    }

    impl Client {
        /// A server whose program is `cli`, with `documents` open.
        fn new(cli: &Path, documents: &[(&str, &str, &str)]) -> Client {
            let (server_side, connection) = Connection::memory();
            let mut server = Server::new();
            server.set_cli(Some(cli.into()));
            let server = std::thread::spawn(move || {
                volar_lsp::run_with(&server_side, server).map_err(|e| e.to_string())
            });
            let c = Client { connection, server };
            c.ask(0, "initialize", json!({"capabilities": {}}));
            assert_eq!(c.next().id, RequestId::from(0));
            c.tell("initialized", json!({}));
            for (uri, language, text) in documents {
                c.tell(
                    "textDocument/didOpen",
                    json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
                );
            }
            c
        }

        fn ask(&self, id: i32, method: &str, params: serde_json::Value) {
            let r = Request::new(RequestId::from(id), method.to_string(), params);
            self.connection.sender.send(Message::Request(r)).unwrap();
        }

        fn tell(&self, method: &str, params: serde_json::Value) {
            let n = Notification::new(method.to_string(), params);
            let sent = self.connection.sender.send(Message::Notification(n));
            sent.unwrap();
        }

        /// The next answer; the marks of the documents are passed over.
        fn next(&self) -> Response {
            loop {
                let m = self
                    .connection
                    .receiver
                    .recv_timeout(Duration::from_mins(1));
                if let Message::Response(r) = m.expect("an answer") {
                    return r;
                }
            }
        }

        /// The next answer is that `id` was cancelled.
        fn next_is_canceled(&self, id: i32) {
            let r = self.next();
            assert_eq!(r.id, RequestId::from(id));
            let e = r.response_result.unwrap_err();
            assert_eq!(e.code, ErrorCode::RequestCanceled as i32);
            assert_eq!(e.message, "the request was cancelled");
        }

        /// Shuts the server down: what is still asked, `open`, is cancelled first.
        fn end(self, open: &[i32]) {
            self.ask(99, "shutdown", json!(null));
            for id in open {
                self.next_is_canceled(*id);
            }
            assert_eq!(self.next().id, RequestId::from(99));
            self.tell("exit", json!(null));
            self.server.join().unwrap().unwrap();
        }
    }

    /// While the program solves a case a hover is answered; the next run waits
    /// its turn; a cancel ends the one that runs, or takes the waiting one out;
    /// and the end of the server ends the program.
    #[test]
    fn others_are_answered_while_the_program_runs() {
        let dir = folder("runs");
        // Its process id in a file named by the run case (`solve FILE --case
        // N ...`), then ten minutes in the same process.
        let cli = script(
            &dir,
            "echo $$ > \"$(dirname \"$0\")/case$4.pid\"\nexec sleep 600",
        );
        let avl = dir.join("wing.avl");
        let text = "Wing\n0.0\n0 0 0.0\n1.0 1.0 1.0\n0.0 0.0 0.0\n";
        std::fs::write(&avl, text).unwrap();
        let uri = volar_lsp::diagnostics::path_to_uri(&avl).unwrap();
        let uri = uri.as_str();
        // An open `.run` editor's text is run from a copy.
        let run_uri = uri.replace("wing.avl", "wing.run");
        let c = Client::new(&cli, &[(uri, "avl", text), (&run_uri, "avl-run", "\n")]);
        let run = |id: i32, case: i32| {
            c.ask(
                id,
                "volar/run",
                json!({"textDocument": {"uri": uri}, "case": case}),
            );
        };
        let names = || {
            let mut v: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        };
        let copies = || names().iter().filter(|n| n.starts_with(".volar-")).count();
        run(1, 1);
        run(2, 2);
        run(3, 3);
        let first = line_of(&dir.join("case1.pid"));
        assert!(alive(&first));
        assert_eq!(copies(), 1);
        c.ask(
            4,
            "textDocument/hover",
            json!({"textDocument": {"uri": uri}, "position": {"line": 1, "character": 1}}),
        );
        let r = c.next();
        assert_eq!(r.id, RequestId::from(4));
        assert!(r.response_result.unwrap()["contents"].is_object());
        // One program at a time, in the order asked.
        assert!(!dir.join("case2.pid").exists());
        c.tell("$/cancelRequest", json!({"id": 2}));
        c.tell("$/cancelRequest", json!({"id": 1}));
        c.next_is_canceled(1);
        c.next_is_canceled(2);
        assert!(!alive(&first));
        let third = line_of(&dir.join("case3.pid"));
        assert!(alive(&third));
        assert!(!dir.join("case2.pid").exists(), "it never ran");
        c.end(&[3]);
        assert!(!alive(&third));
        assert_eq!(names(), ["case1.pid", "case3.pid", "volar.sh", "wing.avl"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The answer is of the documents as they were when it was asked for.
    #[test]
    fn a_later_edit_does_not_change_the_answer() {
        let dir = folder("edit");
        // Answers once the file `go` is there.
        let cli = script(
            &dir,
            "while [ ! -e \"$(dirname \"$0\")/go\" ]; do sleep 0.01; done\necho '{\"case\": 1}'",
        );
        let avl = dir.join("wing.avl");
        std::fs::write(&avl, "Wing\n").unwrap();
        let uri = volar_lsp::diagnostics::path_to_uri(&avl).unwrap();
        let uri = uri.as_str();
        let c = Client::new(&cli, &[(uri, "avl", "Wing\n")]);
        let run = |id: i32| {
            c.ask(
                id,
                "volar/run",
                json!({"textDocument": {"uri": uri}, "case": 1}),
            );
        };
        // Waits for its turn when the text changes.
        run(1);
        run(2);
        c.tell(
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": "Tail\n"}]}),
        );
        run(3);
        std::fs::write(dir.join("go"), "").unwrap();
        for (id, stale) in [(1, false), (2, false), (3, true)] {
            let r = c.next();
            assert_eq!(r.id, RequestId::from(id));
            let answer = r.response_result.unwrap();
            assert_eq!(answer["ok"], true, "{answer}");
            assert_eq!(answer["stale"], stale, "{id}");
        }
        c.end(&[]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
