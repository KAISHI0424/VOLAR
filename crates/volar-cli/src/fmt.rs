//! `volar fmt <file.avl>`: print the file rewritten in VOLAR's layout (task
//! T624).
//!
//! The file is loaded as `volar check` loads it (so `fmt` accepts exactly
//! the files AVL accepts), then written by `volar_io::avl::write_avl`:
//! every value AVL reads is kept, comments and spacing are not. Reading the
//! output back gives the same model.
//!
//! `--check` only tells whether the file would change (exit code 1 if it
//! would); `--write` rewrites it in place after saving the original as
//! `<file>.bak` (task T625).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::check::{error_text, formatted, warning_lines};

/// What `volar fmt` does with the formatted text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Print it on stdout.
    Print,
    /// Only say whether the file would change (`--check`).
    Check,
    /// Rewrite the file, keeping `<file>.bak` (`--write`).
    Write,
}

impl Mode {
    /// The mode for the `--check` and `--write` flags (clap refuses both).
    pub fn of(check: bool, write: bool) -> Self {
        match (check, write) {
            (true, _) => Mode::Check,
            (false, true) => Mode::Write,
            (false, false) => Mode::Print,
        }
    }
}

/// `<file>.bak`: the file's whole name with `.bak` added.
pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".bak");
    name.into()
}

/// Runs `volar fmt`: the file's warnings (as `volar check` prints them;
/// none with `quiet`, T1515) on stderr, then, by `mode`, the formatted file on stdout, nothing or a
/// line saying the file would change, or the file rewritten. A file that
/// can't be read, that AVL refuses, or that can't be written gives exit
/// code 1 and nothing on stdout, as does a file `--check` finds would
/// change.
pub fn run(path: &Path, mode: Mode, quiet: bool) -> ExitCode {
    let name = path.display().to_string();
    // T3589: `-` is standard input, which has no file to rewrite.
    if mode == Mode::Write && crate::input::is_stdin(path) {
        volar_cli::tell_line!("volar fmt: --write needs a file, not standard input (-)");
        return ExitCode::from(2);
    }
    let bytes = match crate::input::read(path) {
        Ok(b) => b,
        Err(e) => {
            volar_cli::tell_line!("volar fmt: can't read {name}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let dir = path.parent().unwrap_or(Path::new(""));
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = match volar_geom::input::load_avl_bytes(&bytes, dir) {
        Ok(f) => f,
        Err(e) => {
            let _ = std::io::stderr()
                .lock()
                .write_all(&error_text(&name, &bytes, latin1, &e));
            return ExitCode::FAILURE;
        }
    };
    if !quiet {
        let _ = std::io::stderr()
            .lock()
            .write_all(&warning_lines(&name, &file, latin1));
    }
    let out = match formatted(&file, latin1) {
        Ok(out) => out,
        Err(e) => {
            volar_cli::tell_line!("volar fmt: can't write {name} in VOLAR's layout: {e}");
            return ExitCode::FAILURE;
        }
    };
    match mode {
        Mode::Print => {
            let mut stdout = volar_cli::output::out();
            if stdout
                .write_all(&out)
                .and_then(|()| stdout.flush())
                .is_err()
            {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Mode::Check if out == bytes => ExitCode::SUCCESS,
        Mode::Check => {
            volar_cli::tell_line!("volar fmt: {name} would change");
            ExitCode::FAILURE
        }
        Mode::Write if out == bytes => ExitCode::SUCCESS,
        Mode::Write => write_in_place(path, &name, &bytes, &out),
    }
}

/// Saves `old` as `<path>.bak` (never over an existing file), then writes
/// `new` to `path`.
fn write_in_place(path: &Path, name: &str, old: &[u8], new: &[u8]) -> ExitCode {
    let bak = backup_path(path);
    let bak_name = bak.display().to_string();
    // Windows writes a file through to the disk only for who may write it.
    let on_disk = || {
        let file = std::fs::OpenOptions::new().write(true).open(&bak)?;
        file.sync_all()
    };
    let saved = volar_cli::output::write_file(&bak, old, false).and_then(|()| on_disk());
    if let Err(e) = saved {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            volar_cli::tell_line!("volar fmt: {bak_name} exists; move it away to rewrite {name}");
        } else {
            volar_cli::tell_line!("volar fmt: can't save {bak_name}: {e}");
        }
        return ExitCode::FAILURE;
    }
    if let Err(e) = volar_cli::output::write_file(path, new, true) {
        // T3593: the original goes back, which needs no room.
        let original = match std::fs::rename(&bak, path) {
            Ok(()) => "it is as it was".to_string(),
            Err(_) => format!("the original is in {bak_name}"),
        };
        volar_cli::tell_line!("volar fmt: can't write {name}: {e} ({original})");
        return ExitCode::FAILURE;
    }
    volar_cli::tell_line!("volar fmt: rewrote {name} (the original is in {bak_name})");
    ExitCode::SUCCESS
}
