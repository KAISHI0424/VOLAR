//! T3312: the `neutral_point` and `static_margin` columns of a sweep file.
//!
//! - b737 over the place of its center of gravity, trimmed at each, from 20 %
//!   of the chord ahead of its neutral point to behind it: both are those of
//!   `volar derivs --json` for a run file with that `X_cg`, and the margin
//!   turns negative where `Cma` turns positive;
//! - `--first static_margin=0.1 --between` finds the place with a margin of
//!   10 %, which `volar derivs` then gives there;
//! - without a run file the margin is counted from the model's `Xref`;
//! - they stand in the file's order with the derivatives that have no
//!   sensitivities.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// The files of the sample `name` that `keep` takes, and every airfoil, in a
/// folder of their own.
fn sample(tag: &str, name: &str, keep: impl Fn(&str) -> bool) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-balance-{name}-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let file = p.file_name().unwrap().to_str().unwrap().to_string();
        if (file.starts_with(&format!("{name}.")) && keep(&file)) || file.ends_with(".dat") {
            std::fs::copy(&p, d.join(file)).unwrap();
        }
    }
    d
}

/// The table's columns, and its rows' numbers (no row failed).
fn table(csv: &str) -> (Vec<&str>, Vec<Vec<f64>>) {
    let mut lines = csv.lines();
    let mut head: Vec<&str> = lines.next().unwrap().split(',').collect();
    assert_eq!(head.pop(), Some("error"));
    let rows = lines.map(|l| {
        let cells = l.strip_suffix(',').unwrap_or_else(|| panic!("{l}"));
        cells.split(',').map(|x| x.parse().unwrap()).collect()
    });
    (head, rows.collect())
}

/// `neutral_point`, `static_margin` and `Cma` of `volar derivs --json` with
/// `args`.
fn derivs(dir: &Path, args: &[&str]) -> [f64; 3] {
    let text = volar(dir, &[&["derivs", "--json", "-q"], args].concat());
    let v: Value = serde_json::from_str(&text).unwrap();
    let c = &v["cases"][0];
    let (xnp, margin) = (&c["neutral_point"], &c["static_margin"]);
    [xnp, margin, &c["derivatives"]["Cma"]].map(|x| x.as_f64().unwrap())
}

/// The same with b737's run case trimmed with its center of gravity at `x`.
fn b737_at(dir: &Path, x: f64) -> [f64; 3] {
    let own = std::fs::read_to_string(runs_dir().join("b737.run")).unwrap();
    let text: String = (own.lines())
        .map(|l| match l.trim_start().starts_with("X_cg ") {
            true => format!(" X_cg      =   {x}     Lunit\n"),
            false => format!("{l}\n"),
        })
        .collect();
    std::fs::write(dir.join("moved.run"), text).unwrap();
    derivs(dir, &["b737.avl", "--run", "moved.run"])
}

#[test]
fn b737_from_a_wide_margin_to_none() {
    let d = sample("cg", "b737", |_| true);
    let sweep = "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"X_cg\"\n\
                 start = 66\nstop = 69\nstep = 0.5\n\n\
                 [output]\ncolumns = [\"static_margin\", \"Cma\", \"Cnb\", \"neutral_point\"]\n";
    std::fs::write(d.join("cg.toml"), sweep).unwrap();
    volar(&d, &["sweep", "cg.toml", "-o", "cg.csv"]);
    let csv = std::fs::read_to_string(d.join("cg.csv")).unwrap();
    let (head, rows) = table(&csv);
    // After Cma, which has sensitivities, in the file's order.
    let at = head.iter().position(|c| *c == "static_margin").unwrap();
    assert_eq!(head[at..], ["static_margin", "Cnb", "neutral_point"]);
    let cma = head.iter().position(|c| *c == "Cma").unwrap();
    assert!(cma < at);
    assert_eq!(rows.len(), 7);
    let mut behind = 0;
    for row in &rows {
        let x = row[0];
        let [xnp, margin, slope] = b737_at(&d, x);
        for (got, want) in [(row[at + 2], xnp), (row[at], margin), (row[cma], slope)] {
            assert!((got - want).abs() <= 1e-12 * xnp, "{x}: {got} {want}");
        }
        assert_eq!(row[at].is_sign_negative(), row[cma] > 0.0, "{x}");
        behind += usize::from(row[at] < 0.0);
    }
    assert_eq!(behind, 2);

    // Where the margin is 10 %.
    let args = ["sweep", "--summary", "cg.csv", "--first"];
    let first = ["static_margin=0.1", "--between", "--json"];
    let v: Value = serde_json::from_str(&volar(&d, &[&args[..], &first].concat())).unwrap();
    let x = v["rows"][0]["between"]["at"].as_f64();
    let x = x.unwrap_or_else(|| panic!("{v}"));
    let [xnp, margin, _] = b737_at(&d, x);
    assert!((margin - 0.1).abs() < 2e-5, "{x} {margin}");
    assert!((xnp - x - 1.1).abs() < 2e-4, "{x} {xnp}");
}

#[test]
fn b737_without_a_run_file_counts_from_its_xref() {
    let d = sample("alone", "b737", |f| f == "b737.avl");
    let sweep = "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"alpha\"\n\
                 values = [0, 4]\n\n\
                 [output]\ncolumns = [\"neutral_point\", \"static_margin\"]\n";
    std::fs::write(d.join("a.toml"), sweep).unwrap();
    let csv = volar(&d, &["sweep", "a.toml"]);
    let (head, rows) = table(&csv);
    let at = head.iter().position(|c| *c == "neutral_point").unwrap();
    assert_eq!(head[at + 1], "static_margin");
    for row in &rows {
        let [xnp, margin, _] = derivs(&d, &["b737.avl", &format!("--alpha={}", row[0])]);
        for (got, want) in [(row[at], xnp), (row[at + 1], margin)] {
            assert!((got - want).abs() <= 1e-12, "{}: {got} {want}", row[0]);
        }
    }
    // The header's Xref 60 and Cref 11.
    let row = &rows[0];
    let want = (row[at] - 60.0) / 11.0;
    assert!((row[at + 1] - want).abs() <= 1e-13, "{row:?}");
}
