//! T3591: what every command prints on standard output goes through here, so
//! that all of them end alike when nobody reads it.
//!
//! A reader that has seen enough (`volar grid ... | head -3`) closes the
//! pipe: the rest is dropped without a word, and the command ends with the
//! exit code that it has for its work. Any other failure, such as a full
//! disk behind `>`, is an error: a message, and exit code 1.

use std::io::{ErrorKind, StdoutLock, Write};
use std::path::Path;

/// Standard output, until it is dropped (see the module's text).
#[derive(Debug)]
pub struct Out(StdoutLock<'static>);

/// Standard output for a command's text.
#[must_use]
pub fn out() -> Out {
    Out(std::io::stdout().lock())
}

/// `done` of what was written, or `whole` when its reader has gone.
fn told<T>(done: std::io::Result<T>, whole: T) -> T {
    match done {
        Ok(v) => v,
        Err(e) if e.kind() == ErrorKind::BrokenPipe => whole,
        Err(e) => {
            crate::tell_line!("volar: can't write the output: {e}");
            std::process::exit(1)
        }
    }
}

impl Write for Out {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        match self.0.write(bytes) {
            Err(e) if e.kind() == ErrorKind::Interrupted => Err(e),
            done => Ok(told(done, bytes.len())),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        told(self.0.flush(), ());
        Ok(())
    }
}

/// What the last line holds is written too, or its failure told: the
/// standard library's own end of the program says nothing of it.
impl Drop for Out {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

/// T3592: writes a command's file `path`, which `replace` lets be there
/// already. When only a part could be written (a full disk), the part is
/// removed, so that nobody takes it for the whole.
///
/// # Errors
/// The error of the file system; `AlreadyExists` for a file that may not be
/// replaced.
pub fn write_file(
    path: impl AsRef<Path>,
    bytes: impl AsRef<[u8]>,
    replace: bool,
) -> std::io::Result<()> {
    let path = path.as_ref();
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if replace {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    let mut file = options.open(path)?;
    let written = file.write_all(bytes.as_ref());
    if written.is_err() {
        drop(file);
        // Not a device or a pipe that the name stands for.
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
            let _ = std::fs::remove_file(path);
        }
    }
    written
}

/// `print!` through [`out`].
#[macro_export]
macro_rules! say {
    ($($text:tt)*) => {{
        use std::io::Write as _;
        // `Out` gives no error: it ends the program on one.
        let _ = write!($crate::output::out(), $($text)*);
    }};
}

/// `println!` through [`out`].
#[macro_export]
macro_rules! say_line {
    ($($text:tt)*) => {{
        use std::io::Write as _;
        // As in `say!`.
        let _ = writeln!($crate::output::out(), $($text)*);
    }};
}

/// `eprint!` for a command's messages (T3595): one that can't be written,
/// as standard error is closed or its disk is full, is dropped, and the
/// command goes on with its work. `eprint!` itself would end the program.
#[macro_export]
macro_rules! tell {
    ($($text:tt)*) => {{
        use std::io::Write as _;
        let _ = write!(std::io::stderr(), $($text)*);
    }};
}

/// `eprintln!` as [`tell!`](crate::tell).
#[macro_export]
macro_rules! tell_line {
    ($($text:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($text)*);
    }};
}
