//! Running the `volar` program for the editor: a run that another thread can
//! end ([`Stop`], T3377), and the threads on which the server's requests
//! that need the program wait for it ([`Jobs`], T3383). A VOLAR addition.

use std::cell::RefCell;
use std::io::Read;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use lsp_server::{ErrorCode, Message, RequestId, Response};

#[derive(Debug, Default)]
struct Running {
    stopped: bool,
    ended: bool,
    child: Option<Child>,
}

/// Ends the programs of a request from another thread; its clones are the
/// same request's.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<Mutex<Running>>);

thread_local! {
    /// The request that this thread answers.
    static CURRENT: RefCell<Stop> = RefCell::default();
}

impl Stop {
    fn with<T>(&self, f: impl FnOnce(&mut Running) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Ends the program that runs, and keeps the next ones from starting.
    pub fn stop(&self) {
        self.with(|r| {
            r.stopped = true;
            if let Some(child) = &mut r.child {
                // An error is a program that has ended by itself.
                let _ = child.kill();
            }
        });
    }

    /// Answers with `f`, whose programs ([`output`]) this ends; `None` once
    /// it was stopped, also before `f` began.
    pub fn answer<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        if self.with(|r| r.stopped) {
            return None;
        }
        let before = CURRENT.replace(self.clone());
        let answer = f();
        CURRENT.set(before);
        self.with(|r| (!r.stopped).then_some(answer))
    }
}

/// [`Command::output`] of a program that the [`Stop`] of the request this
/// thread answers can end.
///
/// # Errors
/// The program can't be started or read, or its request was stopped.
pub fn output(command: &mut Command) -> std::io::Result<Output> {
    // The server's own input is the editor's.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let stop = CURRENT.with_borrow(Stop::clone);
    // Started under the lock, so a stop comes before it or finds it.
    let pipes = stop.with(|r| {
        if r.stopped {
            return Err(std::io::Error::other("cancelled"));
        }
        let mut child = command.spawn()?;
        let pipes = child.stdout.take().zip(child.stderr.take());
        r.child = Some(child);
        Ok(pipes)
    })?;
    // Both at once: a program waits when nobody reads a full pipe.
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let mut read = Ok(0);
    if let Some((mut out, mut err)) = pipes {
        std::thread::scope(|s| {
            s.spawn(|| err.read_to_end(&mut stderr));
            read = out.read_to_end(&mut stdout);
        });
    }
    // Its output has ended, and so has the program, or it is about to.
    let status = stop.with(|r| {
        let ended = r.child.as_mut().map(Child::wait);
        r.child = None;
        ended
    });
    read?;
    Ok(Output {
        status: status.unwrap_or_else(|| Err(std::io::Error::other("the program is gone")))?,
        stdout,
        stderr,
    })
}

/// The answer to a request that was cancelled.
#[must_use]
pub fn canceled(id: RequestId) -> Response {
    Response::new_err(
        id,
        ErrorCode::RequestCanceled as i32,
        "the request was cancelled".to_string(),
    )
}

/// What is left to do for a request, on another thread.
type Work = Box<dyn FnOnce() + Send>;

/// The requests of a connection that wait for the program.
#[derive(Debug, Default)]
pub struct Jobs {
    running: Vec<(RequestId, Stop)>,
    /// The thread that answers them one after another, once there is one.
    queue: Option<(Sender<Work>, JoinHandle<()>)>,
    /// Those with a thread of their own.
    own: Vec<JoinHandle<()>>,
}

impl Jobs {
    /// What answers the request `id` with `answer` through `send`; the
    /// error `RequestCanceled` when it was stopped.
    fn work(
        &mut self,
        id: RequestId,
        answer: impl FnOnce() -> Response + Send + 'static,
        send: impl FnOnce(Message) + Send + 'static,
    ) -> Work {
        self.running.retain(|(_, stop)| !stop.with(|r| r.ended));
        let stop = Stop::default();
        self.running.push((id.clone(), stop.clone()));
        Box::new(move || {
            let response = stop.answer(answer).unwrap_or_else(|| canceled(id));
            stop.with(|r| r.ended = true);
            send(Message::Response(response));
        })
    }

    /// Answers the request `id` after those before it: one program at a
    /// time, as each takes every core.
    pub fn queue(
        &mut self,
        id: RequestId,
        answer: impl FnOnce() -> Response + Send + 'static,
        send: impl FnOnce(Message) + Send + 'static,
    ) {
        let work = self.work(id, answer, send);
        let (sender, _) = self.queue.get_or_insert_with(|| {
            let (sender, receiver) = std::sync::mpsc::channel::<Work>();
            let thread = std::thread::spawn(move || receiver.into_iter().for_each(|work| work()));
            (sender, thread)
        });
        // The thread ends only with this sender.
        let _ = sender.send(work);
    }

    /// Answers the request `id` on a thread of its own, for one that can take
    /// minutes and must not keep the others waiting.
    pub fn start(
        &mut self,
        id: RequestId,
        answer: impl FnOnce() -> Response + Send + 'static,
        send: impl FnOnce(Message) + Send + 'static,
    ) {
        let work = self.work(id, answer, send);
        self.own.retain(|thread| !thread.is_finished());
        self.own.push(std::thread::spawn(work));
    }

    /// Stops the request `id`, if it waits for the program or for its turn.
    pub fn cancel(&self, id: &RequestId) {
        for (of, stop) in &self.running {
            if of == id {
                stop.stop();
            }
        }
    }

    /// Stops every request and waits for their answers.
    pub fn end(&mut self) {
        for (_, stop) in self.running.drain(..) {
            stop.stop();
        }
        let queue = self.queue.take().map(|(sender, thread)| {
            drop(sender);
            thread
        });
        for thread in self.own.drain(..).chain(queue) {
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

/// Whether the answer to `method` waits for the program.
#[must_use]
pub fn runs_it(method: &str) -> bool {
    use crate::{mass_table, run, stl, sweep};
    [
        run::METHOD,
        run::ROOTS_METHOD,
        run::LOCUS_METHOD,
        run::BODE_METHOD,
        run::RESPONSE_METHOD,
        run::STALL_METHOD,
        run::SURVEY_METHOD,
        stl::METHOD,
        mass_table::METHOD,
        sweep::RERUN_METHOD,
        sweep::FIRST_METHOD,
        sweep::BEST_METHOD,
        sweep::SUMMARY_METHOD,
    ]
    .contains(&method)
}
