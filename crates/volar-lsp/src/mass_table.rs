//! `volar/massTable` (T3240): what `volar mass NAME.mass --apparent
//! --by-surface` prints of a mass file and the model beside it, as their
//! editors have them: the summary, the apparent mass and inertia of the air,
//! and each surface's share of it.

use std::path::Path;

use serde_json::{Value, json};

use crate::run::{NO_CLI, Unsaved};
use crate::side_file::model_beside;

/// The request that answers a `.mass` file's table.
pub const METHOD: &str = "volar/massTable";

/// `{"text": TABLE, "error": null}` of the file at `mass`, whose editor holds
/// `text`; `model` gives that of the
/// model beside it, when it is open. The table is the
/// command's output, byte for byte, and `error` what it had to say; without a
/// table `text` is null and `error` is why.
#[must_use]
pub fn mass_table(
    cli: Option<&Path>,
    mass: &Path,
    text: &str,
    model: impl FnOnce(&Path) -> Option<String>,
) -> Value {
    match table(cli, mass, text, model) {
        Ok((text, said)) => json!({"text": text, "error": (!said.is_empty()).then_some(said)}),
        Err(why) => json!({"text": null, "error": why}),
    }
}

fn table(
    cli: Option<&Path>,
    mass: &Path,
    text: &str,
    model: impl FnOnce(&Path) -> Option<String>,
) -> Result<(String, String), String> {
    let cli = cli.ok_or(NO_CLI)?;
    let name = |p: &Path| {
        let name = p.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    let avl = model_beside(mass, "mass").ok_or_else(|| {
        let (own, file) = (name(&mass.with_extension("avl")), name(mass));
        format!("the air's apparent mass needs the model: there is no {own} beside {file}")
    })?;
    // The editors' texts, where they aren't the files'.
    let copy = |saved: &Path, text: &str, ext| {
        Unsaved::of(&avl, saved, text, ext)
            .map_err(|e| format!("can't copy the unsaved .{ext} file: {e}"))
    };
    let own = copy(mass, text, "mass")?;
    let shape = match model(&avl) {
        Some(text) => copy(&avl, &text, "avl")?,
        None => None,
    };
    let read = |copy: &Option<Unsaved>, saved: &Path| {
        copy.as_ref()
            .map_or(saved.to_path_buf(), |c| c.path().to_path_buf())
    };
    let (own_file, model_file) = (read(&own, mass), read(&shape, &avl));
    let mut run = std::process::Command::new(cli);
    run.arg("mass")
        .arg(&own_file)
        .arg("--avl")
        .arg(&model_file)
        .args(["--apparent", "--by-surface"])
        .current_dir(avl.parent().unwrap_or(Path::new(".")));
    let out = crate::program::output(&mut run)
        .map_err(|e| format!("can't run {}: {e}", cli.display()))?;
    // A copy's messages are about the file that it stands for.
    let mut said = String::from_utf8_lossy(&out.stderr).trim_end().to_string();
    for (file, saved) in [(&own_file, mass), (&model_file, &avl)] {
        said = said.replace(&*file.to_string_lossy(), &name(saved));
    }
    match out.status.success() {
        true => Ok((String::from_utf8_lossy(&out.stdout).into_owned(), said)),
        false => Err(said),
    }
}
