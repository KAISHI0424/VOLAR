//! `volar/stlFacts` (T2970): what Export STL says about the mesh it wrote:
//! the surfaces and bodies that could not be meshed, the solids that overlap
//! and the thinnest wing section (T2982), from `volar stl --info --json` of the file on disk.

use std::path::Path;

use serde_json::{Value, json};

use crate::run::StateFile;

/// The request that answers the facts of an `.avl` file's mesh.
pub const METHOD: &str = "volar/stlFacts";

/// `{"skipped": [{"kind", "name", "reason"}], "overlaps": [[name, name]],
/// "thinnest": {"name", "section", "thickness"}}` (`thinnest` is null with no
/// surface among the solids, and the first of equally thin ones) of
/// the mesh `volar stl` writes for the file at `avl`, its flat surfaces with
/// the thickness `flat` (0: left out); null when the program is missing or
/// writes none. Its own copy of the mesh goes to a temporary file and away.
pub fn stl_facts(cli: Option<&Path>, avl: &Path, flat: f64) -> Value {
    facts(cli, avl, flat).unwrap_or(Value::Null)
}

fn facts(cli: Option<&Path>, avl: &Path, flat: f64) -> Option<Value> {
    let mesh = StateFile::with_text("").ok()?;
    let mut command = std::process::Command::new(cli?);
    command.arg("stl").arg(avl).args(["--info", "--json", "-o"]);
    command.arg(mesh.path());
    if flat > 0.0 {
        command.arg("--flat-thickness").arg(flat.to_string());
    }
    command.current_dir(avl.parent().unwrap_or(Path::new(".")));
    let out = crate::program::output(&mut command).ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let list = |key: &str| v[key].is_array().then(|| v[key].clone());
    Some(json!({
        "skipped": list("skipped")?,
        "overlaps": list("overlaps")?,
        "thinnest": thinnest(v["solids"].as_array()?),
    }))
}

/// The thinnest section of all `solids`, with its solid's name.
fn thinnest(solids: &[Value]) -> Option<Value> {
    let thickness = |s: &Value| s["thinnest"]["thickness"].as_f64();
    let least = (solids.iter())
        .filter_map(|s| Some((s, thickness(s)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    least.map(
        |(s, t)| json!({ "name": s["name"], "section": s["thinnest"]["section"], "thickness": t }),
    )
}
