//! T3406: `volar sweep`, its `--dry-run` and `volar check FILE.toml` say that
//! `fast` changes nothing where every point goes through AVL's trim loop and
//! the sweep asks for no sensitivities (nor, T3609, for mesh errors of moved
//! geometries), and the CSV is then the same bytes with
//! and without it.

use std::path::{Path, PathBuf};
use std::process::Command;

use volar_testdata::workspace_root;

/// The sample of tests/data/sweepfile in a folder of its own.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-idle-fast-{name}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.run", "sub.dat"] {
        std::fs::copy(
            workspace_root().join("tests/data/sweepfile").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    dir
}

/// Stdout, and the lines of stderr about `fast`.
fn volar(dir: &Path, args: &[&str]) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{args:?}: {err}");
    let notes = err
        .split_inclusive('\n')
        .filter(|l| l.contains(": note: fast "))
        .collect();
    (String::from_utf8(out.stdout).unwrap(), notes)
}

/// A sweep of base run case `case` with `keys` in `[sweep]` and `output`.
fn sweep(case: usize, keys: &str, path: &str, output: &str) -> String {
    format!(
        "[sweep]\nmodel = \"sub.avl\"\ncase = {case}\n{keys}[[parameter]]\npath = \"{path}\"\n\
         values = [0, 1]\n[output]\n{output}\n"
    )
}

const POLARS: &str = "polars = \"sub.polars\"\n";
const CL: &str = "columns = [\"CL\", \"CDff\"]";

#[test]
fn a_fast_that_changes_nothing_is_said() {
    let dir = folder("said");
    let trims = "run case 2 trims, so every point is trimmed exactly";
    // The output, and why the points are exact (nothing: `fast` is used).
    let cases = [
        (1, "beta", CL, None),
        (1, "Vertical tail.translate_z", CL, None),
        (2, "beta", CL, Some(trims.to_string())),
        // The sweep drops the one trim, and still trims the rest.
        (2, "elevator", CL, Some(trims.to_string())),
        (2, "Vertical tail.translate_z", CL, Some(trims.to_string())),
        (
            1,
            "beta",
            "columns = [\"CL\", \"Cnb(Vertical tail)\", \"past_mcr\"]",
            Some("the column Cnb(Vertical tail) has every point solved exactly".to_string()),
        ),
        (
            1,
            "beta",
            "columns = [\"past_mcr\"]",
            Some("the column past_mcr has every point solved exactly".to_string()),
        ),
        // T3609: the finer mesh of the mesh errors has fast setups where a
        // geometry moves, and only there.
        (
            1,
            "beta",
            "columns = [\"CL_mesh_error\"]",
            Some("the column CL_mesh_error has every point solved exactly".to_string()),
        ),
        (
            1,
            "Vertical tail.translate_z",
            "columns = [\"CDind_mesh_error\"]",
            None,
        ),
        (
            2,
            "Vertical tail.translate_z",
            "columns = [\"CL_mesh_error\"]",
            None,
        ),
    ];
    let mut told = 0;
    for (case, path, output, why) in cases {
        let note = why.map_or(String::new(), |w| {
            told += 1;
            format!("note: fast changes nothing here: {w}, and the sweep asks for no sensitivities")
        });
        let line = |who: &str| match note.as_str() {
            "" => String::new(),
            n => format!("volar {who}: {n}\n"),
        };
        let what = format!("case {case}, {path}, {output}");
        let write = |text: String| std::fs::write(dir.join("s.toml"), text).unwrap();

        // Without the key nothing is said, but for a run with --fast.
        write(sweep(case, "", path, output));
        let (exact, none) = volar(&dir, &["sweep", "s.toml", "--no-summary"]);
        assert_eq!(none, "", "{what}");
        assert_eq!(
            volar(&dir, &["sweep", "s.toml", "--dry-run"]).1,
            "",
            "{what}"
        );
        assert_eq!(volar(&dir, &["check", "s.toml"]).1, "", "{what}");
        let (fast, said) = volar(&dir, &["sweep", "s.toml", "--fast", "--no-summary"]);
        assert_eq!(said, line("sweep"), "{what}");
        if !note.is_empty() {
            assert_eq!(fast, exact, "{what}");
        }

        write(sweep(case, "fast = true\n", path, output));
        let (fast, said) = volar(&dir, &["sweep", "s.toml", "--no-summary"]);
        assert_eq!(said, line("sweep"), "{what}");
        if !note.is_empty() {
            assert_eq!(fast, exact, "{what}");
        }
        assert_eq!(
            volar(&dir, &["sweep", "s.toml", "--no-summary", "-q"]).1,
            ""
        );
        assert_eq!(volar(&dir, &["sweep", "s.toml", "--exact"]).1, "", "{what}");
        assert_eq!(
            volar(&dir, &["sweep", "s.toml", "--dry-run"]).1,
            line("sweep"),
            "{what}"
        );
        assert_eq!(volar(&dir, &["check", "s.toml"]).1, line("check"), "{what}");
        for args in [
            &["sweep", "s.toml", "--dry-run", "--json"][..],
            &["check", "s.toml", "--json"],
        ] {
            let (json, said) = volar(&dir, args);
            assert_eq!(said, "", "{what}");
            let v: serde_json::Value = serde_json::from_str(&json).unwrap();
            let got = v.get("idle_fast").and_then(|n| n.as_str());
            assert_eq!(
                got.unwrap_or(""),
                note.trim_start_matches("note: "),
                "{what}"
            );
        }

        editor(&dir, &note, &sweep(case, "", path, output));

        // With a sensitivity the fast path has its use.
        let with = format!("{output}\nsensitivities = [\"Vertical tail.translate_x\"]");
        write(sweep(case, "fast = true\n", path, &with));
        assert_eq!(volar(&dir, &["check", "s.toml"]).1, "", "{what}");
        assert_eq!(
            volar(&dir, &["sweep", "s.toml", "--dry-run"]).1,
            "",
            "{what}"
        );
    }
    assert_eq!(told, 6);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3425: the editor marks the `fast` line of the sweep file in `dir` in the
/// words of the program's `note` (none for an empty one), and its fix makes the
/// file `without` the line.
fn editor(dir: &Path, note: &str, without: &str) {
    use volar_lsp::sweep::{sweep_diagnostics_at, sweep_fixes};
    let file = dir.join("s.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let uri = volar_lsp::diagnostics::path_to_uri(&file).unwrap();
    let words = note.trim_start_matches("note: ");
    let about = |text: &str| {
        let mut marks = sweep_diagnostics_at(text, Some(&file));
        marks.retain(|d| d.message.starts_with("fast "));
        marks
    };
    let marks = about(&text);
    let row = text.lines().position(|l| l.starts_with("fast")).unwrap() as u32;
    let fixes = |at: u32| {
        let mut all = sweep_fixes(&text, &uri, Some(&file), at, at);
        all.retain(|f| f.title.contains("fast"));
        all
    };
    if note.is_empty() {
        assert!(marks.is_empty() && fixes(row).is_empty(), "{marks:?}");
        return;
    }
    let [mark] = &marks[..] else {
        panic!("{marks:?}")
    };
    assert_eq!(mark.message, words);
    assert_eq!(mark.range.start.line, row);
    assert_eq!(
        mark.severity,
        Some(lsp_types::DiagnosticSeverity::INFORMATION)
    );
    assert!(fixes(row - 1).is_empty() && fixes(row + 1).is_empty());
    let [fix] = &fixes(row)[..] else { panic!() };
    assert_eq!(fix.title, "Remove `fast = true`");
    assert_eq!(fix.diagnostics.as_deref(), Some(&marks[..]));
    #[allow(clippy::mutable_key_type)]
    let changes = fix.edit.clone().unwrap().changes.unwrap();
    let [edit] = &changes[&uri][..] else { panic!() };
    let (from, to) = (edit.range.start, edit.range.end);
    assert_eq!((from.line, from.character), (row, 0));
    assert_eq!((to.line, to.character), (row + 1, 0));
    assert_eq!(edit.new_text, "");
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    lines.remove(row as usize);
    let fixed = lines.concat();
    assert_eq!(fixed, without);
    assert!(about(&fixed).is_empty());
}

/// With section polars every point is solved exactly too, and the committed
/// sweep file, which has no `fast`, says nothing.
#[test]
fn section_polars_are_a_reason_and_the_sample_has_none() {
    use volar_cli::sweep_trims::idle_fast;
    let dir = workspace_root().join("tests/data/sweepfile");
    let (model, run) = (dir.join("sub.avl"), dir.join("sub.run"));
    let of = |text: &str, fast: Option<bool>| {
        let s = volar_io::sweep::parse_sweep(text).unwrap();
        idle_fast(&s, fast, &model, &run)
    };
    let one = sweep(1, POLARS, "beta", CL);
    let want = "fast changes nothing here: with section polars every point is solved exactly, and \
                the sweep asks for no sensitivities";
    assert_eq!(of(&one, Some(true)).as_deref(), Some(want));
    assert_eq!(of(&one, None), None);
    assert_eq!(of(&one, Some(false)), None);
    let key = sweep(1, &format!("fast = true\n{POLARS}"), "beta", CL);
    assert_eq!(of(&key, None).as_deref(), Some(want));
    assert_eq!(of(&key, Some(false)), None);
    let sample = std::fs::read_to_string(dir.join("sweep.toml")).unwrap();
    assert_eq!(of(&sample, None), None);
    assert_eq!(of(&sample, Some(true)), None);
}
