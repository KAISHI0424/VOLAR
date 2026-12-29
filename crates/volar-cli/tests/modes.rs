//! T847: `volar modes FILE.avl [--case N|all]` prints the eigenvalues of
//! each run case as AVL's `eig.txt` holds them.
//!
//! - The nine samples with a reference `eig.txt` (39 run cases, 312
//!   eigenvalues): the header lines byte for byte, and per run case the
//!   same lines once both sides are sorted (an eigenvalue solver's order
//!   is its own): every eigenvalue to AVL's printed digits.
//! - `--case N` prints that case's lines alone (the session still trims
//!   every case in order).
//! - A run case with zero mass: AVL's message, no eigenvalues for it,
//!   exit code 1; a run case that doesn't exist: exit code 1.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{SYS_CASES, outputs_dir, runs_dir};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// The header (3 lines) and, per run case, its sorted lines.
fn split(eig: &str) -> (Vec<String>, std::collections::BTreeMap<u32, Vec<String>>) {
    let lines: Vec<&str> = eig.lines().collect();
    let head = lines[..3].iter().map(|l| l.to_string()).collect();
    let mut cases: std::collections::BTreeMap<u32, Vec<String>> = Default::default();
    for l in &lines[3..] {
        let k: u32 = l[..8].trim().parse().unwrap();
        cases.entry(k).or_default().push(l.to_string());
    }
    for v in cases.values_mut() {
        v.sort();
    }
    (head, cases)
}

/// Eigenvalue lines equal to AVL's (with glibc), over all nine samples.
const LINES: usize = 312;

#[test]
fn every_sample_matches_eig_txt() {
    let dir = runs_dir();
    let (mut equal, mut cases) = (0, 0);
    for name in SYS_CASES {
        let out = volar(&dir, &["modes", &format!("{name}.avl")]);
        assert_eq!(out.status.code(), Some(0), "{name}: {}", text(&out.stderr));
        let got = text(&out.stdout);
        let want = std::fs::read_to_string(outputs_dir().join(name).join("eig.txt"))
            .unwrap()
            .replace("\r\n", "\n");
        let (gh, gc) = split(&got);
        let (wh, wc) = split(&want);
        assert_eq!(gh, wh, "{name}");
        assert_eq!(
            gc.keys().collect::<Vec<_>>(),
            wc.keys().collect::<Vec<_>>(),
            "{name}"
        );
        for (k, w) in &wc {
            let g = &gc[k];
            assert_eq!(g.len(), w.len(), "{name} case {k}");
            for (a, b) in g.iter().zip(w) {
                if a == b {
                    equal += 1;
                } else {
                    // Off glibc the last printed digit may differ: same
                    // layout, numbers within 1e-6 of the value's size.
                    if volar_testdata::GLIBC_MATH {
                        panic!("{name} case {k}:\n{a}\n{b}");
                    }
                    let nums = |l: &str| -> Vec<f64> {
                        l.split_whitespace()
                            .skip(1)
                            .map(|t| t.parse().unwrap())
                            .collect()
                    };
                    let (x, y) = (nums(a), nums(b));
                    let size = y[0].hypot(y[1]);
                    assert!(
                        (x[0] - y[0]).hypot(x[1] - y[1]) <= 1e-6 * size,
                        "{name} case {k}:\n{a}\n{b}"
                    );
                }
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 39);
    if volar_testdata::GLIBC_MATH {
        assert_eq!(equal, LINES);
    }
}

#[test]
fn one_case() {
    let dir = runs_dir();
    let all = text(&volar(&dir, &["modes", "supra.avl"]).stdout);
    let out = volar(&dir, &["modes", "supra.avl", "--case", "2"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let one = text(&out.stdout);
    let want: Vec<&str> = all
        .lines()
        .take(3)
        .chain(all.lines().skip(3).filter(|l| l[..8].trim() == "2"))
        .collect();
    assert!(want.len() > 3);
    assert_eq!(one.lines().collect::<Vec<_>>(), want);
    let out = volar(&dir, &["modes", "supra.avl", "--case", "9"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(
        text(&out.stderr),
        "volar modes: supra.run has 5 run cases, not 9\n"
    );
    let out = volar(&dir, &["modes", "supra.avl", "--case", "0"]);
    assert_eq!(out.status.code(), Some(2));
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-modes-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for ext in ["avl", "mass"] {
        std::fs::copy(
            runs_dir().join(format!("plane.{ext}")),
            d.join(format!("plane.{ext}")),
        )
        .unwrap();
    }
    d
}

#[test]
fn zero_mass() {
    let dir = scratch("zero-mass");
    let run = std::fs::read_to_string(runs_dir().join("plane.run"))
        .unwrap()
        .replace("\r\n", "\n");
    let mass_line = run
        .lines()
        .find(|l| l.trim_start().starts_with("mass "))
        .unwrap()
        .to_string();
    let zero = format!(
        "{}   0.00000     kg",
        &mass_line[..mass_line.find('=').unwrap() + 1]
    );
    std::fs::write(dir.join("plane.run"), run.replace(&mass_line, &zero)).unwrap();
    let out = volar(&dir, &["modes", "plane.avl"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stderr),
        "volar modes: run case 1 of plane.run: ** Zero Mass.  Specify with mass file or M menu\n\
         volar modes: eigenmodes not computed for run case 1; what it needs: \
         https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md\n"
    );
    // The header alone.
    assert_eq!(text(&out.stdout).lines().count(), 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T1639: `--run FILE` reads the run cases from that file: bd's own
/// `.run` named again gives the same listing and JSON, byte for byte; a
/// copy with case 1's velocity changed gives other eigenvalues; a missing
/// file is refused with the system's message, as `volar polars --run` does.
#[test]
fn run_option() {
    let d = std::env::temp_dir().join(format!(
        "volar-modes-run-option-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
    }
    let plain = volar(&d, &["modes", "bd.avl", "--case", "1", "-q"]);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain.stderr));
    let named = volar(
        &d,
        &["modes", "bd.avl", "--case", "1", "-q", "--run", "bd.run"],
    );
    assert_eq!(text(&named.stdout), text(&plain.stdout));
    let json = |args: &[&str]| {
        let out = volar(&d, args);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        text(&out.stdout)
    };
    assert_eq!(
        json(&[
            "modes", "bd.avl", "--case", "1", "-q", "--json", "--run", "bd.run"
        ]),
        json(&["modes", "bd.avl", "--case", "1", "-q", "--json"])
    );
    let run = std::fs::read_to_string(d.join("bd.run")).unwrap();
    let velocity = run
        .lines()
        .find(|l| l.trim_start().starts_with("velocity"))
        .unwrap();
    let faster = run.replacen(velocity, &velocity.replacen(" =", " = 1", 1), 1);
    assert_ne!(faster, run);
    std::fs::write(d.join("faster.run"), &faster).unwrap();
    let other = volar(
        &d,
        &[
            "modes",
            "bd.avl",
            "--case",
            "1",
            "-q",
            "--run",
            "faster.run",
        ],
    );
    assert_eq!(other.status.code(), Some(0), "{}", text(&other.stderr));
    assert_ne!(text(&other.stdout), text(&plain.stdout));
    let missing = volar(&d, &["modes", "bd.avl", "--run", "missing.run"]);
    assert_eq!(missing.status.code(), Some(1));
    assert_eq!(text(&missing.stdout), "");
    let os = std::fs::read(d.join("missing.run")).unwrap_err();
    assert_eq!(
        text(&missing.stderr).lines().last(),
        Some(format!("volar modes: can't read missing.run: {os}").as_str())
    );
    let _ = std::fs::remove_dir_all(&d);
}
