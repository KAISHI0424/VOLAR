//! T3000: docs/stall.md's table of what stands between the lift of `volar
//! stall`, the Trefftz plane's `CLff`, and the `CLtot` of `volar solve`: the
//! bodies' lift, the wake along the airplane's axis (`-CDff sin(alpha)`), and
//! the rest. Each number is the program's to the table's four decimals, the
//! terms add up, and the bodies' lift is what the surfaces leave of the total.

use assert_cmd::Command;
use serde_json::Value;

fn volar(args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(volar_testdata::runs_dir())
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_lifts_and_what_stands_between_them() {
    let page = volar_testdata::doc_text("docs/stall.md");
    let table = page.split_once("\n| Sample | Alpha | `CLff` |").unwrap().1;
    let rows: Vec<Vec<&str>> = (table.lines().skip(2))
        .take_while(|l| l.starts_with("| "))
        .map(|l| l.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    assert_eq!(rows.len(), 6);
    let mut most = 0.0_f64;
    for row in &rows {
        let alpha: f64 = row[1].parse().unwrap();
        let (file, angle) = (format!("{}.avl", row[0]), format!("--alpha={alpha}"));
        let solve = ["solve", &file, "--case=1", &angle, "-q"];
        let json: Value =
            serde_json::from_str(&volar(&[&solve[..], &["--json"]].concat())).unwrap();
        let case = &json["cases"][0];
        let total = |name: &str| case["totals"][name].as_f64().unwrap();
        let surfaces = case["surfaces"].as_array().unwrap().iter();
        let surfaces: f64 = surfaces.map(|s| s["CL"].as_f64().unwrap()).sum();
        let bodies = total("CL") - surfaces;
        let wake = -total("CDff") * alpha.to_radians().sin();
        let gap = total("CL") - total("CLff");
        let want = [
            total("CLff"),
            total("CL"),
            gap,
            bodies,
            wake,
            gap - bodies - wake,
        ];
        for (cell, want) in row[2..].iter().zip(want) {
            let shown = format!("{want:.4}").replace("-0.0000", "0.0000");
            assert_eq!(*cell, shown, "{row:?}");
        }
        most = most.max(bodies.abs());
    }
    assert!(most < 1.5e-4, "{most}");
}

/// T3718: docs/cli-recipes.md's two lifts of b737 at 8 degrees are the
/// command's, whose standard error stays without a word on them.
#[test]
fn the_recipes_two_lifts() {
    let args = ["solve", "b737.avl", "--alpha=8"];
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(volar_testdata::runs_dir())
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let json: Value = serde_json::from_str(&volar(&[&args[..], &["--json"]].concat())).unwrap();
    let total = |name: &str| json["cases"][0]["totals"][name].as_f64().unwrap();
    let (near, wake) = (total("CL"), total("CLff"));
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let apart = 100.0 * (wake - near) / wake;
    let words = format!("`b737.avl` at 8 degrees has {near:.4} and {wake:.4}, {apart:.1} % apart.");
    assert!(page.contains(&words), "{words}");
}
