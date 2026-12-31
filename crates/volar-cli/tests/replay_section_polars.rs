//! T1120, T1092: `volar replay` with OPER's `O` menu item `PO` (VOLAR's own,
//! off by default), which takes the section polars of the model's side file.
//!
//! - `X`'s totals are the text of `volar solve --polars`, byte for byte.
//! - MODE's `N` lists the eigenvalues of `volar modes --polars` to its digits.

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

#[test]
fn x_and_n_are_the_commands_with_polars() {
    let dir = std::env::temp_dir().join(format!("volar-replay-po-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for name in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(name), dir.join(name)).unwrap();
    }
    std::fs::write(dir.join("po.keys"), "oper\no\npo\n\nx\n\nmode\nn\n\nquit\n").unwrap();
    let volar = |args: &[&str]| {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output();
        let out = out.unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let replayed = volar(&["replay", "test.avl", "po.keys"]);
    let solved = volar(&["solve", "test.avl", "--polars=test.polars", "-q"]);
    let rule = "---------------------------------------------------------------";
    let of_x = solved.trim();
    assert!(
        of_x.starts_with(rule) && of_x.contains("  CDvis =   0.01"),
        "{solved}"
    );
    assert!(replayed.contains(of_x), "{replayed}");
    let plain = volar(&["solve", "test.avl", "-q"]);
    assert!(!replayed.contains(plain.trim()));

    let of_n = |text: &str| -> Vec<[f64; 2]> {
        let lines = text.lines().filter(|l| l.starts_with("  mode"));
        let two = lines.map(|l| {
            let n: Vec<f64> = l[9..]
                .split_whitespace()
                .map(|t| t.parse().unwrap())
                .collect();
            [n[0], n[1]]
        });
        two.collect()
    };
    let listed = of_n(&replayed);
    let modes = |more: &[&str]| -> Vec<[f64; 2]> {
        let json = volar(&[&["modes", "test.avl", "--json", "-q"], more].concat());
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let modes = v["cases"][0]["modes"].as_array().unwrap().clone();
        let of = |m: &serde_json::Value, k: &str| m[k].as_f64().unwrap();
        modes.iter().map(|m| [of(m, "re"), of(m, "im")]).collect()
    };
    let off = |want: &[[f64; 2]]| {
        let near = |w: &[f64; 2]| {
            let apart = |g: &[f64; 2]| (g[0] - w[0]).hypot(g[1] - w[1]);
            listed.iter().map(apart).fold(f64::INFINITY, f64::min) / w[0].hypot(w[1]).max(1.0)
        };
        want.iter().map(near).fold(0.0, f64::max)
    };
    let with = modes(&["--polars=test.polars"]);
    assert_eq!(listed.len(), with.len());
    assert!(off(&with) < 1e-4, "{listed:?} {with:?}");
    assert!(off(&modes(&[])) > 1e-2);
    std::fs::remove_dir_all(&dir).unwrap();
}
