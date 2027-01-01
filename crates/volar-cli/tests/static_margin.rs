//! T3889: `--static-margin PERCENT` of `volar trim` and `volar derivs`, the
//! center of gravity at that margin of the case's own trim.
//!
//! - The margin that `volar derivs --json` gives is the asked one to 1e-9, and
//!   so is -Cma/CLa there, on b737, bd (bodies, seven cases), vanilla, plane
//!   and supra, for a margin ahead, none and one behind.
//! - Everything printed is what `--cg` prints at the place of the note.
//! - It goes with the targets of a trim, section polars and AVL's default case.
//! - A model without a neutral point, a second place and a margin that is no
//!   number are refused with the reason.

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use volar_testdata::{runs_dir, test_id, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n")
}

/// The cases of `volar derivs ARGS --json`, and its stderr.
fn derivs(dir: &Path, args: &[&str]) -> (Vec<Value>, String) {
    let args = [&["derivs"], args, &["--json"]].concat();
    let out = volar(dir, &args);
    let why = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {why}");
    let all: Value = serde_json::from_slice(&out.stdout).unwrap();
    (all["cases"].as_array().unwrap().clone(), why)
}

/// The places that the notes in `text` tell, one for each case.
fn places(text: &str) -> Vec<&str> {
    let at = " % is at X_cg = ";
    (text.lines())
        .filter_map(|l| l.split_once(at).map(|(_, x)| x))
        .collect()
}

/// That `case` has the static margin `percent`.
fn assert_margin(case: &Value, percent: f64, what: &str) {
    let of = |v: &Value| v.as_f64().unwrap_or_else(|| panic!("{what}: {v}"));
    let wanted = percent / 100.0;
    let margin = of(&case["static_margin"]);
    assert!((margin - wanted).abs() < 1e-9, "{what}: {margin}");
    // Written out: the moment's slope over the lift's.
    let d = &case["derivatives"];
    let slopes = -of(&d["Cma"]) / of(&d["CLa"]);
    assert!((slopes - wanted).abs() < 1e-9, "{what}: {slopes}");
}

/// A folder of this test alone with these files: a sample's name, or the
/// path of another one from the repository's root.
fn folder(name: &str, files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-static-margin-{name}-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        let from = match f.contains('/') {
            true => workspace_root().join(f),
            false => runs_dir().join(f),
        };
        let to = dir.join(Path::new(f).file_name().unwrap());
        std::fs::copy(from, to).unwrap();
    }
    dir
}

#[test]
fn the_margin_is_the_asked_one() {
    let runs = runs_dir();
    for (model, cases) in [
        ("b737.avl", 1),
        ("bd.avl", 7),
        ("vanilla.avl", 5),
        ("plane.avl", 1),
        ("supra.avl", 5),
    ] {
        for percent in [10.0, 0.0, -7.5] {
            let asked = format!("--static-margin={percent}");
            let (got, notes) = derivs(&runs, &[model, "--case", "all", &asked]);
            assert_eq!((got.len(), places(&notes).len()), (cases, cases), "{notes}");
            for case in &got {
                assert_margin(case, percent, &format!("{model} {asked} {}", case["case"]));
            }
        }
    }
    // The cases of bd fly at other angles of bank: each has a place of its own.
    let (_, notes) = derivs(&runs, &["bd.avl", "--case", "all", "--static-margin=10"]);
    let mut of = places(&notes);
    of.sort_unstable();
    of.dedup();
    assert_eq!(of.len(), 7, "{notes}");
}

/// What is printed is the state at the place found, trimmed once.
#[test]
fn all_is_as_with_the_place_given() {
    let runs = runs_dir();
    for args in [
        &["trim", "b737.avl"][..],
        &["trim", "bd.avl", "--case", "2", "--json"],
        &[
            "trim",
            "bd.avl",
            "--load-factor",
            "2",
            "--cm-zero",
            "elevator",
        ],
        &["trim", "vanilla.avl", "--cl", "0.4", "--trim-convergence"],
        &["derivs", "vanilla.avl", "--case", "3", "--alpha", "2"],
        &["derivs", "bd.avl", "--wake-cores", "--by-surface"],
        &["derivs", "b737.avl", "--body"],
    ] {
        let found = volar(&runs, &[args, &["--static-margin=12.5"]].concat());
        let notes = stderr(&found);
        assert_eq!(found.status.code(), Some(0), "{args:?}: {notes}");
        let [place] = places(&notes)[..] else {
            panic!("{args:?}: {notes}");
        };
        let given = volar(&runs, &[args, &["--cg", place]].concat());
        assert_eq!(given.status.code(), Some(0), "{args:?}");
        assert!(found.stdout == given.stdout, "{args:?}");
        // The note is all it adds.
        let rest: String = (notes.lines())
            .filter(|l| !l.contains(" % is at X_cg = "))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(rest, stderr(&given), "{args:?}");
    }
    let out = volar(&runs, &["trim", "b737.avl", "--static-margin=12.5", "-q"]);
    assert_eq!(stderr(&out), "");
}

/// The note that docs/cli-recipes.md shows, its place to 1e-9 feet.
#[test]
fn the_page_shows_the_note() {
    let runs = runs_dir();
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let shown = (page.lines())
        .find(|l| l.contains(" % is at X_cg = "))
        .unwrap();
    let note = stderr(&volar(&runs, &["trim", "b737.avl", "--static-margin=10"]));
    let parts = |l: &str| {
        let (text, x) = l.trim_end().rsplit_once(' ').unwrap();
        (text.to_string(), x.parse::<f64>().unwrap())
    };
    let ((text, x), (want, at)) = (parts(shown), parts(&note));
    assert_eq!(text, want);
    assert!((x - at).abs() < 1e-9, "{x} {at}");
}

#[test]
fn with_polars_and_without_a_run_file() {
    let polars = "tests/data/polars/";
    let files = ["test.avl", "sd7037.dat"];
    let more = ["test.run", "stall.polars", "stall.csv"].map(|f| format!("{polars}{f}"));
    let all: Vec<&str> = files.into_iter().chain(more.iter().map(|f| &**f)).collect();
    let dir = folder("polars", &all);
    let args = ["test.avl", "--polars", "stall.polars", "--static-margin=8"];
    let (with, notes) = derivs(&dir, &args);
    assert_margin(&with[0], 8.0, "polars");
    assert_eq!(places(&notes).len(), 1, "{notes}");
    let (without, _) = derivs(&dir, &["test.avl", "--static-margin=8"]);
    assert_margin(&without[0], 8.0, "no polars");
    assert_ne!(with[0]["neutral_point"], without[0]["neutral_point"]);

    let dir = folder("default", &["vanilla.avl", "sd7037.dat"]);
    let (got, notes) = derivs(&dir, &["vanilla.avl", "--alpha", "3", "--static-margin=-4"]);
    assert_margin(&got[0], -4.0, "default case");
    assert_eq!(places(&notes).len(), 1, "{notes}");
}

#[test]
fn refusals() {
    let runs = runs_dir();
    for (args, why) in [
        (
            &["trim", "bd.avl", "--static-margin=5", "--cg", "3"][..],
            "the argument '--static-margin <PERCENT>' cannot be used with '--cg <X>'",
        ),
        (
            &[
                "derivs",
                "bd.avl",
                "--static-margin=5",
                "--state-from",
                "x.json",
            ],
            "the argument '--static-margin <PERCENT>' cannot be used with '--state-from <FILE>'",
        ),
        (
            &["trim", "bd.avl", "--static-margin=nan"],
            "invalid value 'nan' for '--static-margin <PERCENT>'",
        ),
    ] {
        let out = volar(&runs, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(stderr(&out).contains(why), "{args:?}: {}", stderr(&out));
    }

    // A fin alone has no lift at any angle of attack.
    let dir = folder("fin", &[]);
    let fin = "fin\n0.0\n0 0 0\n1.0 1.0 1.0\n0 0 0\nSURFACE\nFin\n4 1.0 6 1.0\n\
               SECTION\n0 0 0 1 0\nSECTION\n0 0 1 1 0\n";
    std::fs::write(dir.join("fin.avl"), fin).unwrap();
    let out = volar(&dir, &["derivs", "fin.avl", "--static-margin=5"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        stderr(&out),
        "volar derivs: --static-margin 5: run case 1 of fin.avl: no neutral point, as its CLa is 0\n"
    );
}
