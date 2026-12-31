//! T3130: `volar modes` on a configuration without a `.mass` file. AVL's
//! start-up computes the air's apparent mass (`APPGET`) only after it has
//! read a mass file, so without one the systems have none; VOLAR added it.
//! Checked against the recorded MODE sessions of `tests/data/modenomass`.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

/// A folder with `sample`'s `.avl` and airfoil files and its `.run` file
/// with the values the recorded session types in OPER.
fn folder(sample: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-modes-no-mass-{sample}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let path = f.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if Path::new(&name).extension().is_some_and(|e| e == "dat")
            || name == format!("{sample}.avl")
        {
            std::fs::copy(&path, dir.join(&name)).unwrap();
        }
    }
    let run = std::fs::read_to_string(runs_dir().join(format!("{sample}.run"))).unwrap();
    let typed = [
        ("velocity", "20"),
        ("density", "1.2"),
        ("grav.acc.", "9.81"),
        ("mass", "3"),
        ("Ixx", "2"),
        ("Iyy", "3"),
        ("Izz", "4"),
    ];
    let mut out = String::new();
    let mut set = 0;
    for line in run.lines() {
        if line.trim_start().starts_with("alpha        ->") {
            out += " alpha        ->  alpha       =   5.00000\n";
            set += 1;
            continue;
        }
        let name = line.split('=').next().unwrap().trim();
        if let Some((n, v)) = typed.iter().find(|(n, _)| *n == name) {
            out += &format!(" {n:<9} = {v}\n");
            set += 1;
        } else {
            out += line.trim_end();
            out.push('\n');
        }
    }
    assert_eq!(set, 8, "{sample}: each value set once");
    std::fs::write(dir.join(format!("{sample}.run")), out).unwrap();
    dir
}

fn modes(dir: &Path, sample: &str) -> serde_json::Value {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["modes", &format!("{sample}.avl"), "--case", "1", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{sample}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The eigenvalues of the only case, by real then imaginary part.
fn eigenvalues(v: &serde_json::Value) -> Vec<(f64, f64)> {
    let list = v["cases"][0]["modes"].as_array().unwrap();
    let mut out: Vec<(f64, f64)> = list
        .iter()
        .map(|m| (m["re"].as_f64().unwrap(), m["im"].as_f64().unwrap()))
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

/// The eigenvalues MODE's `N` listed in the recorded session.
fn recorded(sample: &str) -> Vec<(f64, f64)> {
    let log = workspace_root().join(format!("tests/data/modenomass/{sample}-nomass.log"));
    let log = String::from_utf8_lossy(&std::fs::read(log).unwrap()).into_owned();
    let mut out: Vec<(f64, f64)> = log
        .lines()
        .filter(|l| l.starts_with("  mode ") && l[7..].contains(':'))
        .map(|l| {
            let mut n = l.split(':').nth(1).unwrap().split_whitespace();
            let mut next = || n.next().unwrap().parse::<f64>().unwrap();
            (next(), next())
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

#[test]
fn eigenvalues_without_a_mass_file_are_avls() {
    for sample in ["square", "greff", "test", "w"] {
        let dir = folder(sample);
        let got = eigenvalues(&modes(&dir, sample));
        let want = recorded(sample);
        assert_eq!(got.len(), want.len(), "{sample}: {got:?} {want:?}");
        assert!(want.len() >= 3, "{sample}");
        for (g, w) in got.iter().zip(&want) {
            for (g, w) in [(g.0, w.0), (g.1, w.1)] {
                // AVL prints six digits.
                assert!((g - w).abs() <= 0.6e-5 * w.abs(), "{sample}: {g} {w}");
            }
        }
        // With a mass file beside it, whose masses the run case's replace,
        // the air's mass counts: other modes.
        let mass = "Lunit = 1.0 m\nMunit = 1.0 kg\nTunit = 1.0 s\ng = 9.81\nrho = 1.2\n\
                    3. 0. 0. 0. 2. 3. 4.\n";
        std::fs::write(dir.join(format!("{sample}.mass")), mass).unwrap();
        let heavier = eigenvalues(&modes(&dir, sample));
        let differ = |a: &[(f64, f64)], b: &[(f64, f64)]| {
            a.len() != b.len()
                || a.iter()
                    .zip(b)
                    .any(|(a, b)| (a.0 - b.0).abs() > 0.01 * a.0.abs())
        };
        assert!(differ(&got, &heavier), "{sample}: {got:?} {heavier:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// T3131: the note on stderr, and its words.
const NOTE: &str = "no .mass file was read, so the air's apparent mass is left out, as in AVL (any mass file adds it: see docs/dynamics.md)";

/// T3131, T3138: the note and the JSON's `no_apparent_mass` come exactly where
/// the full system has no apparent mass: without a mass file. `-q` drops the
/// note only, and `--approximate`'s system never holds the apparent mass.
#[test]
fn a_note_says_there_is_no_apparent_mass() {
    says_there_is_no_apparent_mass("modes", &[], &[&["--table"]]);
    let gust = ["--gust", "w"];
    says_there_is_no_apparent_mass("response", &[&gust[..], &["--step", "1"]].concat(), &[]);
    says_there_is_no_apparent_mass("bode", &gust, &[&["--summary"]]);
    says_there_is_no_apparent_mass("locus", &["--speed", "20:30:2"], &[]);
}

fn says_there_is_no_apparent_mass(command: &str, given: &[&str], formats: &[&[&str]]) {
    let dir = folder("test");
    let run = |args: &[&str]| {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args([command, "test.avl", "--case", "1"])
            .args(given)
            .args(args)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{command} {args:?}: {err}");
        (String::from_utf8(out.stdout).unwrap(), err)
    };
    let note = format!("volar {command}: test.avl: {NOTE}\n");
    let key = |json: &str| -> Option<bool> {
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        v.get("no_apparent_mass").map(|k| k.as_bool().unwrap())
    };
    for format in [&[&[][..], &["--json"]], formats].concat() {
        let (out, err) = run(format);
        assert_eq!(err.matches(&note).count(), 1, "{format:?}: {err}");
        assert!(!out.contains("apparent mass"), "{format:?}: {out}");
        let (quiet, err) = run(&[format, &["-q"]].concat());
        assert_eq!((quiet, err), (out, String::new()), "{format:?}");
    }
    assert_eq!(key(&run(&["--json"]).0), Some(true));
    assert_eq!(key(&run(&["--json", "-q"]).0), Some(true));
    let (out, err) = run(&["--json", "--approximate"]);
    assert_eq!(key(&out), None);
    assert!(!err.contains("apparent"), "{err}");
    // A mass file given, or beside the model.
    let mass = "Lunit = 1.0 m\nMunit = 1.0 kg\nTunit = 1.0 s\ng = 9.81\nrho = 1.2\n\
                3. 0. 0. 0. 2. 3. 4.\n";
    std::fs::write(dir.join("other.mass"), mass).unwrap();
    // Only `volar modes` has `--mass`.
    let given = (command == "modes").then(|| run(&["--json", "--mass", "other.mass"]));
    std::fs::write(dir.join("test.mass"), mass).unwrap();
    let beside = run(&["--json"]);
    assert_eq!(key(&beside.0), None, "{command}");
    assert!(!beside.1.contains("apparent"), "{}", beside.1);
    if let Some(given) = given {
        assert_eq!(given, beside);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3131: the extension's note under the Modes table has the same words, and
/// (T3884) that of its plots.
#[test]
fn the_extensions_note_has_the_same_words() {
    let ts = workspace_root().join("editors/vscode/src/panels/results-tables.ts");
    let ts = std::fs::read_to_string(ts).unwrap();
    assert_eq!(ts.matches(&format!("\"{NOTE}\";")).count(), 1);
    assert!(ts.contains("export const NO_APPARENT_MASS"));
    let js = workspace_root().join("editors/vscode/media/numbers.js");
    let js = std::fs::read_to_string(js).unwrap();
    assert_eq!(js.matches(&format!("\"{NOTE}\"")).count(), 1);
}
