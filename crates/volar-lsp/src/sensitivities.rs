//! `volar/sweepSensitivities` (T3377): `volar sweep FILE --sensitivities
//! PATH,... --json` of a sweep file as it stands in the editor. The program
//! solves for minutes on a large model with many paths, so the main loop
//! gives the request a thread of its own ([`Jobs`]) and goes on answering;
//! `$/cancelRequest` ends the program. A VOLAR addition.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use lsp_server::{ErrorCode, Message, RequestId, Response};
use serde_json::{Value, json};

use crate::run::Unsaved;

/// The request.
pub const METHOD: &str = "volar/sweepSensitivities";

/// What a request asks for.
#[derive(Debug, Clone)]
pub struct Asked {
    /// The `volar` program, when there is one.
    pub cli: Option<PathBuf>,
    /// The sweep file, and its text in the editor.
    pub path: PathBuf,
    pub text: String,
    /// The model paths, or `all` or `shape` as `--sensitivities` takes them;
    /// every path when empty.
    pub paths: Vec<String>,
}

#[derive(Debug, Default)]
struct Running {
    stopped: bool,
    child: Option<Child>,
}

/// Ends a run from another thread; its clones are the same run's.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<Mutex<Running>>);

impl Stop {
    fn with<T>(&self, f: impl FnOnce(&mut Running) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Ends the program, or keeps it from starting.
    pub fn stop(&self) {
        self.with(|r| {
            r.stopped = true;
            if let Some(child) = &mut r.child {
                // An error is a program that has ended by itself.
                let _ = child.kill();
            }
        });
    }
}

/// Runs what `asked` asks for: `{"sensitivities", "error"}`, the program's
/// JSON (docs/schema/sweep-sensitivities.schema.json; a path that failed is
/// a row with its message there) or `null` and why there is none. `None`
/// once `stop` ended it. A text that is not the saved file's is read from a
/// copy beside it, which is gone when this returns.
pub fn answer(asked: &Asked, stop: &Stop) -> Option<Value> {
    let result = match run(asked, stop) {
        Ok(None) => return None,
        Ok(Some(v)) => Ok(v),
        Err(e) => Err(e),
    };
    // Also a program that was ended before it could answer.
    if stop.with(|r| r.stopped) {
        return None;
    }
    Some(match result {
        Ok(v) => json!({"sensitivities": v, "error": null}),
        Err(e) => json!({"sensitivities": null, "error": e}),
    })
}

fn run(asked: &Asked, stop: &Stop) -> Result<Option<Value>, String> {
    let Some(cli) = &asked.cli else {
        return Err(crate::run::NO_CLI.into());
    };
    let path = &asked.path;
    let copy = Unsaved::of(path, path, &asked.text, "toml")
        .map_err(|e| format!("can't copy the unsaved sweep file: {e}"))?;
    let paths = if asked.paths.is_empty() {
        "all".to_string()
    } else {
        asked.paths.join(",")
    };
    let mut command = Command::new(cli);
    command
        .arg("sweep")
        .arg(copy.as_ref().map_or(path.as_path(), Unsaved::path))
        .arg(format!("--sensitivities={paths}"))
        .arg("--json")
        .current_dir(path.parent().unwrap_or(Path::new(".")))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Started under the lock, so a stop comes before it or finds it.
    let pipes = stop.with(|r| {
        if r.stopped {
            return Ok(None);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("can't run {}: {e}", cli.display()))?;
        let pipes = child.stdout.take().zip(child.stderr.take());
        r.child = Some(child);
        Ok::<_, String>(pipes)
    })?;
    let Some((mut stdout, mut stderr)) = pipes else {
        return Ok(None);
    };
    // Both at once: the program would wait for a full pipe nobody reads.
    let errors = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });
    let mut out = Vec::new();
    let read = stdout.read_to_end(&mut out);
    let errors = errors.join().unwrap_or_default();
    // Its output has ended, and so has the program, or it is about to.
    stop.with(|r| r.child.as_mut().map(Child::wait));
    read.map_err(|e| format!("can't read the output of {}: {e}", cli.display()))?;
    // A failed path makes the exit code 1, and there is an answer.
    if let Ok(v) = serde_json::from_slice::<Value>(&out) {
        return Ok(Some(v));
    }
    let message = String::from_utf8_lossy(&errors).trim_end().to_string();
    if message.is_empty() {
        return Err(format!("{} gave no answer", cli.display()));
    }
    Err(message)
}

/// The runs of a connection, each on its thread.
#[derive(Debug, Default)]
pub struct Jobs(Vec<(RequestId, Stop, JoinHandle<()>)>);

impl Jobs {
    /// Starts what the request `id` asks for; its answer goes to `send`,
    /// the error `RequestCanceled` for one that was stopped.
    pub fn start(
        &mut self,
        id: RequestId,
        asked: Asked,
        send: impl FnOnce(Message) + Send + 'static,
    ) {
        self.0.retain(|(_, _, thread)| !thread.is_finished());
        let stop = Stop::default();
        let (of, theirs) = (id.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            send(Message::Response(match answer(&asked, &theirs) {
                Some(v) => Response::new_ok(of, v),
                None => canceled(of),
            }));
        });
        self.0.push((id, stop, thread));
    }

    /// Stops the run of the request `id`, if it has one.
    pub fn cancel(&self, id: &RequestId) {
        for (of, stop, _) in &self.0 {
            if of == id {
                stop.stop();
            }
        }
    }

    /// Stops every run and waits for their answers.
    pub fn end(&mut self) {
        for (_, stop, _) in &self.0 {
            stop.stop();
        }
        for (_, _, thread) in self.0.drain(..) {
            let _ = thread.join();
        }
    }
}

/// No program outlives the server.
impl Drop for Jobs {
    fn drop(&mut self) {
        self.end();
    }
}

/// The answer to a request that was cancelled.
#[must_use]
pub fn canceled(id: RequestId) -> Response {
    Response::new_err(
        id,
        ErrorCode::RequestCanceled as i32,
        "the sensitivities were cancelled".to_string(),
    )
}
