//! `volar/sweepSensitivities` (T3377): `volar sweep FILE --sensitivities
//! PATH,... --json` of a sweep file as it stands in the editor. The program
//! solves for minutes on a large model with many paths, so the main loop
//! gives the request a thread of its own ([`crate::program::Jobs`]) and goes
//! on answering. A VOLAR addition.

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use crate::run::Unsaved;

/// The request.
pub const METHOD: &str = "volar/sweepSensitivities";

/// The sensitivities of the sweep file at `path`, whose text in the editor is
/// `text`, to the model paths `paths` (or `all` or `shape`, as
/// `--sensitivities` takes them; every path when empty): `{"sensitivities",
/// "error"}`, the program's JSON
/// (docs/schema/sweep-sensitivities.schema.json; a path that failed is a row
/// with its message there) or `null` and why there is none. With `doubled`
/// each path has its numbers at twice the vortex counts too (T3408). A text that is
/// not the saved file's is read from a copy beside it, which is gone when
/// this returns.
pub fn sweep_sensitivities(
    cli: Option<&Path>,
    text: &str,
    path: &Path,
    (paths, doubled): (&[String], bool),
) -> Value {
    match run(cli, text, path, paths, doubled) {
        Ok(v) => json!({"sensitivities": v, "error": null}),
        Err(e) => json!({"sensitivities": null, "error": e}),
    }
}

fn run(
    cli: Option<&Path>,
    text: &str,
    path: &Path,
    paths: &[String],
    doubled: bool,
) -> Result<Value, String> {
    let cli = cli.ok_or(crate::run::NO_CLI)?;
    let copy = Unsaved::of(path, path, text, "toml")
        .map_err(|e| format!("can't copy the unsaved sweep file: {e}"))?;
    let paths = if paths.is_empty() {
        "all".to_string()
    } else {
        paths.join(",")
    };
    let mut command = Command::new(cli);
    command
        .arg("sweep")
        .arg(copy.as_ref().map_or(path, Unsaved::path))
        .arg(format!("--sensitivities={paths}"))
        .arg("--json")
        .args(doubled.then_some("--doubled"))
        .current_dir(path.parent().unwrap_or(Path::new(".")));
    let out = crate::program::output(&mut command)
        .map_err(|e| format!("can't run {}: {e}", cli.display()))?;
    // A failed path makes the exit code 1, and there is an answer.
    if let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) {
        return Ok(v);
    }
    let message = String::from_utf8_lossy(&out.stderr).trim_end().to_string();
    if message.is_empty() {
        return Err(format!("{} gave no answer", cli.display()));
    }
    Err(message)
}
