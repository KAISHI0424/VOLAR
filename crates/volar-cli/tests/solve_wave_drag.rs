//! T1354: `volar solve/trim --polars FILE --wave-drag KAPPA` adds Lock's
//! wave drag to each strip's profile drag.
//!
//! - test.avl's trimmed case with test.polars at Mach 0.5 (below every
//!   strip's critical Mach): solve and trim byte for byte unchanged.
//! - At Mach 0.7 the trim converges with a larger CDvis and CDtot, and a
//!   supercritical kappa (0.95) gives less wave drag than 0.87.
//! - `--wave-drag` without `--polars`, or with 0 or a negative KAPPA,
//!   exits 2.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-wave-{name}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    dir
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn stdout(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The number after `name =` in a listing.
fn value(text: &str, name: &str) -> f64 {
    let at = text
        .find(&format!("{name} ="))
        .unwrap_or_else(|| panic!("{name}"));
    text[at..]
        .split('=')
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn below_unchanged_above_more_drag() {
    let dir = folder("solve");
    for cmd in ["solve", "trim"] {
        let base = [cmd, "test.avl", "--polars", "test.polars", "--mach"];
        let low = [&base[..], &["0.5"]].concat();
        assert_eq!(
            stdout(&dir, &[&low[..], &["--wave-drag", "0.87"]].concat()),
            stdout(&dir, &low),
            "{cmd}"
        );
    }
    let high = [
        "solve",
        "test.avl",
        "--polars",
        "test.polars",
        "--mach",
        "0.7",
    ];
    let plain = stdout(&dir, &high);
    let conv = stdout(&dir, &[&high[..], &["--wave-drag", "0.87"]].concat());
    let sup = stdout(&dir, &[&high[..], &["--wave-drag", "0.95"]].concat());
    let (p, c, s) = (
        value(&plain, "CDvis"),
        value(&conv, "CDvis"),
        value(&sup, "CDvis"),
    );
    assert!(c > p && s > p && c > s, "{p} {c} {s}");
    assert!(value(&conv, "CDtot") > value(&plain, "CDtot"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn usage_errors() {
    let dir = runs_dir();
    for args in [
        &["solve", "test.avl", "--wave-drag", "0.87"][..],
        &["trim", "test.avl", "--wave-drag", "0.87"],
        &[
            "solve",
            "test.avl",
            "--polars",
            "x.polars",
            "--wave-drag",
            "0",
        ],
        &[
            "solve",
            "test.avl",
            "--polars",
            "x.polars",
            "--wave-drag",
            "-1",
        ],
    ] {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
    }
}

/// T1356: the numbers docs/cli-recipes.md quotes for the wave-drag
/// recipe (test.avl's trimmed case with test.polars at Mach 0.7 with the
/// Karman-Tsien rule): CDvis 0.01475 / 0.04435 and the elevator 14.12232 /
/// 14.46899 degrees without and with `--wave-drag 0.87`, and (T1423) the
/// JSON's cdw 0.02959 of that CDvis.
#[test]
fn recipe_numbers() {
    let dir = folder("recipe");
    let base = [
        "solve",
        "test.avl",
        "--polars",
        "test.polars",
        "--mach",
        "0.7",
        "--karman-tsien",
    ];
    let plain = stdout(&dir, &base);
    let waved = stdout(&dir, &[&base[..], &["--wave-drag", "0.87"]].concat());
    for (text, cdvis, elevator) in [
        (&plain, "0.01475", "14.12232"),
        (&waved, "0.04435", "14.46899"),
    ] {
        assert!(text.contains(&format!("  CDvis =   {cdvis}  ")), "{text}");
        assert!(
            text.contains(&format!("   elevator        =  {elevator}\n")),
            "{text}"
        );
    }
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    assert!(page.contains("CDvis goes from 0.01475 to 0.04435"));
    assert!(page.contains("elevator from 14.122 to 14.469 degrees"));
    // T1423: the JSON's cdw, the wave drag's part of that CDvis.
    let v: serde_json::Value = serde_json::from_str(&stdout(
        &dir,
        &[&base[..], &["--wave-drag", "0.87", "--json"]].concat(),
    ))
    .unwrap();
    let case = &v["cases"][0];
    let cdw = case["cdw"].as_f64().unwrap();
    assert_eq!(format!("{cdw:.5}"), "0.02959");
    assert_eq!(
        format!("{:.5}", case["totals"]["CDvis"].as_f64().unwrap()),
        "0.04435"
    );
    assert!(page.contains("at the trimmed state: 0.02959 of the 0.04435."));
    std::fs::remove_dir_all(dir).unwrap();
}
