//! T3596: the language server on a full disk. The editors' unsaved texts and
//! the states it hands to the program can't be written: the answer says so,
//! nothing else is run in their place, and no part of a file stays.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use volar_lsp::run::{self, RunOptions};
use volar_testdata::{runs_dir, test_id};

/// Set for this file's test when it runs itself on the full disk.
const FOLDER: &str = "VOLAR_TEST_FULL_DISK";

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The tests' own process can't be limited: it starts itself again with
/// files of no bytes at most, in a temporary folder of its own.
#[test]
fn nothing_is_run_in_the_place_of_what_cannot_be_written() {
    if let Some(dir) = std::env::var_os(FOLDER) {
        return on_the_full_disk(&PathBuf::from(dir));
    }
    let dir = std::env::temp_dir().join(format!("volar-lsp-full-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    for name in [
        "bd.avl",
        "bd.run",
        "bd.mass",
        "fuseBD.dat",
        "ag35.dat",
        "ag36.dat",
        "ag37.dat",
    ] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    std::fs::write(
        dir.join("a.toml"),
        "[sweep]\nmodel = \"bd.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [1.0]\n",
    )
    .unwrap();
    let before = names(&dir);
    let out = std::process::Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 0; exec \"$@\"", "sh"])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "nothing_is_run_in_the_place_of_what_cannot_be_written",
        ])
        .env(FOLDER, &dir)
        .env("TMPDIR", dir.join("tmp"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
    assert_eq!(names(&dir), before);
    assert_eq!(names(&dir.join("tmp")), Vec::<String>::new());
    std::fs::remove_dir_all(&dir).unwrap();
}

fn on_the_full_disk(dir: &Path) {
    let cli = Some(Path::new(env!("CARGO_BIN_EXE_volar")));
    let avl = dir.join("bd.avl");
    let text = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let model = text("bd.avl");
    let changed = |name: &str| Some(format!("{}\n", text(name)));
    let full = "File too large (os error 27)";
    let refused = |v: &Value, message: &str| {
        assert_eq!(v["ok"], json!(false), "{v}");
        assert_eq!(v["result"], Value::Null, "{v}");
        assert_eq!(v["error"], json!(message));
    };

    // `volar/run`: the saved files need no copy, and run.
    let run = |opts: RunOptions| run::run_case_opts(cli, &avl, 1, &model, opts);
    let saved = run(RunOptions {
        run_text: Some(text("bd.run")),
        ..RunOptions::default()
    });
    assert_eq!(saved["ok"], json!(true), "{saved}");
    // An editor that can't be copied is not run as it was saved.
    for (options, message) in [
        (
            RunOptions {
                run_text: changed("bd.run"),
                derivatives: true,
                ..RunOptions::default()
            },
            format!("can't copy the unsaved .run file: {full}"),
        ),
        (
            RunOptions {
                run_text: changed("bd.run"),
                mass_text: changed("bd.mass"),
                ..RunOptions::default()
            },
            format!(
                "can't copy the unsaved .run file: {full}\n\
                 can't copy the unsaved .mass file: {full}"
            ),
        ),
    ] {
        let derivatives = options.derivatives;
        let got = run(options);
        refused(&got, &message);
        assert_eq!(got.get("derivatives"), derivatives.then_some(&Value::Null));
    }

    // A trim's state for the derivatives: the trim stands, and there are no
    // derivatives of the state before it.
    let trimmed = run(RunOptions {
        trim_cl: Some(0.5),
        derivatives: true,
        ..RunOptions::default()
    });
    assert_eq!(trimmed["ok"], json!(true), "{trimmed}");
    let cl = trimmed["result"]["cases"][0]["totals"]["CL"]
        .as_f64()
        .unwrap();
    assert!((cl - 0.5).abs() < 1e-6, "{cl}");
    assert_eq!(trimmed["derivatives"], Value::Null);
    assert_eq!(
        trimmed["error"],
        json!(format!(
            "volar derivs: can't write the trimmed state: {full}"
        ))
    );

    // The root locus plot and the points of a survey.
    let edited = changed("bd.run");
    let roots = run::roots(
        cli,
        &avl,
        &model,
        edited.as_deref(),
        None,
        (false, &[], false),
        None,
    );
    refused(&roots, &format!("can't copy the unsaved .run file: {full}"));
    let survey = |state: &Value, points: &str| {
        run::survey(cli, &avl, (1, points, state), &model, None, None)
    };
    for (state, points, what) in [
        (Value::Null, "0,0,1", "points"),
        (saved["result"].clone(), "grid", "run's state"),
    ] {
        let points = if points == "grid" {
            "0:1:2:0:0:1"
        } else {
            points
        };
        let got = survey(&state, points);
        assert_eq!(got["ok"], json!(false), "{got}");
        assert_eq!(got["result"], Value::Null, "{got}");
        assert_eq!(
            got["error"],
            json!(format!("can't write the {what}: {full}"))
        );
    }

    // The sweep editor's sensitivities of an unsaved sweep file.
    let sweep = dir.join("a.toml");
    let edited = text("a.toml").replace("1.0", "2.0");
    let got = volar_lsp::sensitivities::sweep_sensitivities(cli, &edited, &sweep, (&[], false));
    assert_eq!(
        got,
        json!({"sensitivities": null,
               "error": format!("can't copy the unsaved sweep file: {full}")})
    );
}
