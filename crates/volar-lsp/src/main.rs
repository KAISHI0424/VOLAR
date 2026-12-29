//! `volar-lsp`: the VOLAR language server on stdin/stdout (T502).

use std::io::Write;
use std::process::ExitCode;

use lsp_server::Connection;

fn main() -> ExitCode {
    let (connection, io_threads) = Connection::stdio();
    let result = volar_lsp::run(&connection);
    drop(connection);
    let joined = io_threads.join();
    let error = match (result, joined) {
        (Ok(()), Ok(())) => return ExitCode::SUCCESS,
        (Err(e), _) => e.to_string(),
        (_, Err(e)) => e.to_string(),
    };
    // An editor that has gone reads no message: not `eprintln!`, which
    // panics then (T3596).
    let _ = writeln!(std::io::stderr(), "volar-lsp: {error}");
    ExitCode::FAILURE
}
