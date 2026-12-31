//! T3766: a sweep with a column that rests on the neutral point says once on
//! stderr where the wake's vortex cores move it at its first point, as
//! `volar modes` says of its run case (T3755).
//!
//! - vanilla: the numbers of `volar derivs --wake-cores` at that point, also
//!   with section polars, for each column of the short period, its level and
//!   `cap`;
//! - for the first point's own geometry: nothing with the tail set out of the
//!   cores there, though the second point has it back in them;
//! - the same numbers in the JSON of `--rerun-failed` (T3794);
//! - nothing with `-q`, without such a column, or for plane, moved by less
//!   than 2 % of Cref; the CSV is byte for byte the same.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use volar_testdata::{runs_dir, test_id, workspace_root};

/// Stdout, and the lines of stderr about the cores.
fn volar(dir: &Path, args: &[&str]) -> (String, Vec<String>) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_volar"));
    let out = c.current_dir(dir).args(args).output().unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{args:?}: {said}");
    let own = said.lines().filter(|l| l.contains("vortex cores"));
    (
        String::from_utf8(out.stdout).unwrap(),
        own.map(str::to_string).collect(),
    )
}

/// A folder with vanilla and plane, a mass file for each, and polars.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-sweep-cores-{tag}-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
        "vanilla.avl",
        "vanilla.run",
        "sd7037.dat",
        "plane.avl",
        "plane.run",
        "plane.mass",
    ] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    // AVL has no mass file for vanilla.
    let mass = "Lunit = 1.0 m\nMunit = 1.0 kg\nTunit = 1.0 s\ng = 9.81\nrho = 1.225\n\
                10.0 0.65 0.0 0.0 4.0 3.0 6.0\n";
    std::fs::write(dir.join("vanilla.mass"), mass).unwrap();
    let csv = workspace_root().join("tests/data/polars/stall.csv");
    std::fs::copy(csv, dir.join("stall.csv")).unwrap();
    let rows = "Wing, 1, stall.csv\nWing, 2, stall.csv\n";
    std::fs::write(dir.join("w.polars"), rows).unwrap();
    dir
}

/// Runs a sweep of `path` over two values.
fn sweep(
    dir: &Path,
    (model, keys): (&str, &str),
    (path, values): (&str, &str),
    output: &str,
    args: &[&str],
) -> (String, Vec<String>) {
    let text = format!(
        "[sweep]\nmodel = \"{model}.avl\"\n{keys}\n[[parameter]]\npath = \"{path}\"\n\
         values = [{values}]\n\n[output]\n{output}\n"
    );
    std::fs::write(dir.join("s.toml"), text).unwrap();
    volar(dir, &[&["sweep", "s.toml"], args].concat())
}

const WN: &str = "columns = [\"short_period.wn\"]";

#[test]
fn the_numbers_are_those_of_derivs() {
    let dir = folder("same");
    let mut seen = Vec::new();
    for (alpha, keys, args) in [
        (1.0, "", &[][..]),
        (3.0, "", &[]),
        (1.0, "polars = \"w.polars\"", &["--polars=w.polars"]),
    ] {
        let at = format!("--alpha={alpha}");
        let derivs = ["derivs", "vanilla.avl", &at, "--wake-cores", "--json"];
        let (json, _) = volar(&dir, &[&derivs, args].concat());
        let v: Value = serde_json::from_str(&json).unwrap();
        let (case, bare) = (&v["cases"][0], &v["cases"][0]["wake_cores"]);
        let [with, without] = [case, bare].map(|v| v["neutral_point"].as_f64().unwrap());
        // vanilla.avl's Cref.
        let shift = (without - with) / 0.9;
        assert!(shift > 0.02, "{shift}");
        let want = format!(
            "volar sweep: note: point 1: H-stab inside the vortex cores of Wing's wake: they \
             move the neutral point {:.1} % of Cref forward (Xnp {with:.6}, without them \
             {without:.6}), and the short period with it; see volar derivs --wake-cores",
            100.0 * shift
        );
        let points = ("alpha", &*format!("{alpha}, 6"));
        let (_, got) = sweep(&dir, ("vanilla", keys), points, WN, &[]);
        assert_eq!(got, std::slice::from_ref(&want), "{alpha} {keys}");
        // T3794: the same numbers in the JSON of a rerun, and no line for them.
        let rerun = ["sweep", "s.toml", "--rerun-failed", "o.csv", "--force"];
        volar(&dir, &["sweep", "s.toml", "-o", "o.csv", "--force", "-q"]);
        let (json, none) = volar(&dir, &[&rerun[..], &["-o", "o.csv", "--json"]].concat());
        assert!(none.is_empty(), "{none:?}");
        let rerun: Value = serde_json::from_str(&json).unwrap();
        let moved = json!({
            "point": 1, "case": 1, "neutral_point": with, "without_cores": without,
            "pairs": [{"upstream": "Wing", "downstream": "H-stab"}],
            "shift": rerun["moved_by_cores"]["shift"],
        });
        assert_eq!(rerun["moved_by_cores"], moved);
        let got = moved["shift"].as_f64().unwrap();
        assert!((got + shift).abs() < 1e-12, "{got} {shift}");
        seen.push(want);
    }
    seen.dedup();
    assert_eq!(seen.len(), 3, "each point has its own numbers");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_for_columns_that_rest_on_it() {
    let dir = folder("columns");
    let level = "columns = [\"sp_level\"]\nhq_category = \"A\"\nhq_class = \"I\"";
    let points = ("alpha", "1, 3");
    for (output, said) in [
        (WN, true),
        ("columns = [\"CL\", \"short_period.re\"]", true),
        ("columns = [\"cap\"]", true),
        (level, true),
        ("columns = [\"CL\", \"n_alpha\"]", false),
        ("columns = [\"dutch_roll.wn\"]", false),
    ] {
        let (csv, notes) = sweep(&dir, ("vanilla", ""), points, output, &[]);
        assert_eq!(notes.len(), usize::from(said), "{output}: {notes:?}");
        let (quiet, none) = sweep(&dir, ("vanilla", ""), points, output, &["-q"]);
        assert!(none.is_empty(), "{output}: {none:?}");
        assert_eq!(csv, quiet, "{output}");
        assert_eq!(csv.lines().count(), 3, "{output}: {csv}");
        let (_, plane) = sweep(&dir, ("plane", ""), points, output, &[]);
        assert!(plane.is_empty(), "{output}: {plane:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_geometry_is_the_first_points() {
    let dir = folder("geometry");
    for (heights, said) in [("0, 2", 1), ("2, 0", 0)] {
        let points = ("H-stab.translate_z", heights);
        let (_, notes) = sweep(&dir, ("vanilla", ""), points, WN, &[]);
        assert_eq!(notes.len(), said, "{heights}: {notes:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
