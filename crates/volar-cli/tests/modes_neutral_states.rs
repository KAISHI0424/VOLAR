//! T3123: the eigenvalues of models whose neutral states form a chain. A
//! body alone (`tests/data/smallest-models/pod.avl`) has no roll damping,
//! so roll rate, bank, side velocity and side position follow one another
//! and their four zero eigenvalues come out of a general eigensolver as
//! about 1e-4 1/s. AVL's balancing finds them exactly zero and leaves them
//! out; so does VOLAR.
//!
//! The recorded MODE sessions (`smallest-models/modes`, see the README) of
//! that body and of the plate with one vortex element: `volar modes` prints
//! AVL's eigenvalue file, and `volar replay` its terminal text, that file
//! and the run-case file.

use std::path::Path;

use assert_cmd::Command;
use volar_testdata::{GLIBC_MATH, workspace_root};

fn models() -> std::path::PathBuf {
    workspace_root().join("tests/data/smallest-models")
}

fn volar(args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn read(path: &Path) -> String {
    String::from_utf8(std::fs::read(path).unwrap()).unwrap()
}

/// The same eigenvalue file: byte for byte with glibc, else each number to
/// one unit of its eighth digit.
fn same_eig(got: &str, want: &str) {
    if GLIBC_MATH {
        assert_eq!(got, want);
        return;
    }
    let rows = |t: &str| -> Vec<Vec<f64>> {
        let row = |l: &str| l.split_whitespace().map(|w| w.parse().unwrap()).collect();
        t.lines().skip(3).map(row).collect()
    };
    let (g, w) = (rows(got), rows(want));
    assert_eq!(g.len(), w.len());
    for (g, w) in g.iter().zip(&w) {
        assert_eq!((g.len(), g[0]), (3, w[0]));
        assert!((g[1] - w[1]).abs() <= 1.01e-7 * w[1].abs(), "{g:?} {w:?}");
        assert_eq!(g[2], w[2]);
    }
}

#[test]
fn eigenvalues_are_those_avl_lists() {
    for (name, count) in [("pod", 5), ("plate", 4)] {
        let file = |f: String| models().join(f).display().to_string();
        let avl = file(format!("{name}.avl"));
        let (run, mass) = (
            file(format!("modes/{name}.run")),
            file(format!("modes/{name}.mass")),
        );
        let args = ["modes", &avl, "--run", &run, "--mass", &mass];
        let eig = volar(&[&args[..], &["--order", "eispack"]].concat());
        let want = read(&models().join(format!("modes/{name}.eig")));
        assert_eq!(want.lines().count(), 3 + count);
        same_eig(&eig, &want);
        // The JSON's modes are the same ones, each with its vector.
        let json: serde_json::Value =
            serde_json::from_str(&volar(&[&args[..], &["--json"]].concat())).unwrap();
        let case = &json["cases"][0];
        assert_eq!(case["modes"].as_array().unwrap().len(), count, "{name}");
        assert_eq!(case["eigenvalues"].as_array().unwrap().len(), count);
    }
}

#[test]
fn sessions_replay_as_recorded() {
    for name in ["pod", "plate"] {
        let dir = std::env::temp_dir().join(format!(
            "volar-neutral-{name}-{}",
            volar_testdata::test_id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let modes = models().join("modes");
        let copy = |from: std::path::PathBuf| {
            std::fs::copy(&from, dir.join(from.file_name().unwrap())).unwrap();
        };
        copy(models().join(format!("{name}.avl")));
        copy(models().join("pod.dat"));
        copy(modes.join(format!("{name}.mass")));
        let at = |p: std::path::PathBuf| p.display().to_string();
        volar(&[
            "replay",
            &at(dir.join(format!("{name}.avl"))),
            &at(modes.join(format!("{name}.keys"))),
            "--check",
            &at(modes.join(format!("{name}.log"))),
            "--round-off",
            "--skip-mode-shapes",
            "--dir",
            &at(dir.clone()),
        ]);
        let eig = format!("{name}.eig");
        same_eig(&read(&dir.join(&eig)), &read(&modes.join(&eig)));
        if GLIBC_MATH {
            let run = format!("{name}.run");
            assert_eq!(read(&dir.join(&run)), read(&modes.join(&run)));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// T3230: plane without gravity. The eigenvalues are AVL's. In each of
/// VOLAR's shapes the bank and pitch angles turn at the roll and pitch rates
/// (`lambda phi = -p`, `lambda the = q` with AVL's axes), which AVL's own
/// listing breaks for the short period and the phugoid.
#[test]
fn shapes_without_gravity() {
    type C = (f64, f64);
    let times = |a: C, b: C| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
    let data = workspace_root().join("tests/data/nogravity");
    let avl = volar_testdata::runs_dir().join("plane.avl");
    let at = |p: &Path| p.display().to_string();
    let run = at(&data.join("plane.run"));
    let args = ["modes", &at(&avl), "--run", &run, "-q"];
    let eig = volar(&args);
    // In any order: RG's goes with round-off here (see the README).
    let sorted = |t: &str| {
        let mut rows: Vec<&str> = t.lines().collect();
        assert_eq!(rows.len(), 9);
        rows[3..].sort_unstable();
        rows.join("\n")
    };
    let (eig, want) = (sorted(&eig), sorted(&read(&data.join("plane.eig"))));
    if GLIBC_MATH {
        assert_eq!(eig, want);
    }
    for (g, w) in eig.lines().zip(want.lines()).skip(3) {
        let row = |l: &str| -> Vec<f64> {
            let numbers = l.split_whitespace().map(|w| w.parse().unwrap());
            numbers.collect()
        };
        let (g, w) = (row(g), row(w));
        assert_eq!((g.len(), w.len()), (3, 3));
        for (g, w) in g.iter().zip(&w) {
            // One unit of the eighth digit.
            assert!((g - w).abs() <= 1.01e-7 * w.abs(), "{g} {w}");
        }
    }
    // Largest first: how far a shape is from turning at its own rates, over
    // the shape's largest rate or lambda times angle.
    let broken = |lambda: C, rate: C, angle: C, sign: f64| {
        let turn = times(lambda, angle);
        let off = (turn.0 - sign * rate.0).hypot(turn.1 - sign * rate.1);
        (off, turn.0.hypot(turn.1).max(rate.0.hypot(rate.1)))
    };
    let json = volar(&[&args[..], &["--json"]].concat());
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let modes = json["cases"][0]["modes"].as_array().unwrap();
    let mut names: Vec<&str> = modes.iter().map(|m| m["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "dutch_roll",
            "dutch_roll",
            "phugoid",
            "roll",
            "short_period",
            "short_period"
        ]
    );
    for m in modes {
        let number = |v: &serde_json::Value| v.as_f64().unwrap();
        let lambda = (number(&m["re"]), number(&m["im"]));
        // u, w, q, the, v, p, r, phi, ...
        let state = |k: usize| (number(&m["vector"][k]["re"]), number(&m["vector"][k]["im"]));
        let size = lambda.0.hypot(lambda.1);
        for (rate, angle, sign) in [(2, 3, 1.0), (5, 7, -1.0)] {
            let (off, _) = broken(lambda, state(rate), state(angle), sign);
            assert!(off <= 1e-13 * size, "{}: {off:e}", m["name"]);
        }
    }
    // AVL's listing: `u : re im v : re im x : re im` and three rows more.
    let log = read(&data.join("plane-n.txt"));
    let mut avls = Vec::new();
    let mut lines = log.lines();
    while let Some(l) = lines.next() {
        let Some(rest) = l.trim_start().strip_prefix("mode ") else {
            continue;
        };
        let value: Vec<f64> = rest
            .split_whitespace()
            .skip(1)
            .map(|w| w.parse().unwrap())
            .collect();
        let rows: Vec<&str> = lines.by_ref().take(4).collect();
        let pair = |row: usize, name: &str| -> C {
            let after = rows[row].split_once(name).unwrap().1;
            let mut n = after.trim_start_matches([' ', ':']).split_whitespace();
            let mut next = || n.next().unwrap().parse::<f64>().unwrap();
            (next(), next())
        };
        let lambda = (value[0], value[1]);
        let (off, most) = broken(lambda, pair(1, "p "), pair(3, "phi"), -1.0);
        avls.push(off / most);
    }
    assert_eq!(avls.len(), 6);
    for (k, off) in avls.iter().enumerate() {
        // Four decimals for the lateral ones, no roll rate at all for the
        // others.
        assert_eq!(*off > 0.99, k >= 3, "AVL's mode {}: {off}", k + 1);
        assert!(*off < 0.01 || k >= 3, "AVL's mode {}: {off}", k + 1);
    }
}
