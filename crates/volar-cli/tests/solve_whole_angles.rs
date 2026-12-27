//! T3234: `volar solve --whole-angles`, each case's totals with its controls
//! turned by their whole angles beside AVL's: docs/trim.md's table on plane,
//! supra and b737 from the command alone, the block's text, and the JSON.

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use volar_testdata::{runs_dir, test_id};

const SAMPLES: [&str; 3] = ["plane", "supra", "b737"];

/// The samples' models and airfoils, without run files, so that each solves
/// AVL's default case about the header's reference point.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-whole-{tag}-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let p = f.unwrap().path();
        let (stem, ext) = (p.file_stem().unwrap(), p.extension().unwrap_or_default());
        if ext == "dat" || ext == "avl" && SAMPLES.iter().any(|s| stem == *s) {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    dir
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .arg("solve")
        .args(args)
        .arg("-q")
        .output()
        .unwrap()
}

fn text(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success() && err.is_empty(), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

fn case(dir: &Path, args: &[&str]) -> Value {
    let mut all = args.to_vec();
    all.push("--json");
    let mut v: Value = serde_json::from_str(&text(dir, &all)).unwrap();
    v["cases"][0].take()
}

/// Every row of the page's second table.
#[test]
fn the_pages_table_comes_out() {
    let dir = folder("table");
    let page = volar_testdata::doc_text("docs/trim.md");
    let (_, table) = page
        .split_once("| Sample | Control | Coefficient | Degrees | AVL | Normals turned |")
        .unwrap();
    let mut n = 0;
    let mut zeros = std::collections::BTreeMap::new();
    for row in table.lines().skip(2).take_while(|l| l.starts_with('|')) {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let [_, sample, control, name, degrees, avl, whole, ..] = cells[..] else {
            panic!("{row}");
        };
        let at = |d: &str| {
            let set = format!("{control}={d}");
            let model = format!("{sample}.avl");
            case(
                &dir,
                &[&model, "--alpha", "4", "--control", &set, "--whole-angles"],
            )
        };
        let zero = zeros.entry((sample, control)).or_insert_with(|| at("0"));
        let turned = at(degrees);
        // The page's moments are about the model file's axes, x aft.
        let sign = if name == "Cl" || name == "Cn" {
            -1.0
        } else {
            1.0
        };
        for (key, want) in [("totals", avl), ("whole_angles", whole)] {
            let x = |c: &Value| c[key][name].as_f64().unwrap();
            let got = sign * (x(&turned) - x(zero));
            assert_eq!(format!("{got:.4e}"), want, "{row}: {key}");
        }
        // Nothing turned: the same numbers.
        assert_eq!(zero["totals"], zero["whole_angles"], "{row}");
        n += 1;
    }
    assert_eq!(n, 30);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The block follows the listings, which stay as they are without it.
#[test]
fn the_block_of_plane() {
    let dir = folder("text");
    for more in [&[][..], &["--strips"], &["--listing", "st"]] {
        let mut args = vec!["plane.avl", "--alpha", "4", "--control", "aileron=10"];
        args.extend(["--control", "elevator=-5"]);
        args.extend(more);
        let plain = text(&dir, &args);
        assert!(!plain.contains("whole angles"));
        args.push("--whole-angles");
        let out = text(&dir, &args);
        let block = out.strip_prefix(&plain).expect("the listings first");
        assert_eq!(block, BLOCK);
        // The numbers are the JSON's.
        let c = case(&dir, &[&args[..7], &["--whole-angles"]].concat());
        let lines = block.lines().skip(4);
        let names = ["CL", "CY", "CD", "CDind", "Cl", "Cm", "Cn"];
        assert_eq!(lines.clone().count(), names.len());
        for (line, name) in lines.zip(names) {
            let cells: Vec<f64> = line
                .split_whitespace()
                .skip(1)
                .take(3)
                .map(|x| x.parse().unwrap())
                .collect();
            let [a, b] = ["totals", "whole_angles"].map(|k| c[k][name].as_f64().unwrap());
            for (x, want) in cells.iter().zip([a, b, b - a]) {
                assert!((x - want).abs() <= 5.1e-8, "{line}: {want}");
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

const BLOCK: &str = " ---------------------------------------------------------------
 Controls turned by their whole angles, run case 1 (VOLAR's own)

               AVL's   whole angles     difference
  CLtot    0.7766706      0.7881731      0.0115025 (+1.48 %)
  CYtot   -0.0509381     -0.0520123     -0.0010742 (-2.11 %)
  CDtot    0.0398717      0.0414416      0.0015699 (+3.94 %)
  CDind    0.0398717      0.0414416      0.0015699 (+3.94 %)
  Cltot   -0.2015848     -0.2057834     -0.0041986 (-2.08 %)
  Cmtot    0.1396628      0.1418836      0.0022209 (+1.59 %)
  Cntot   -0.0061974     -0.0061826      0.0000149 (+0.24 %)
";

/// A trimmed case keeps its state: what the turned controls leave of its
/// moment. The force options hold for both solves; section polars don't go
/// with it.
#[test]
fn the_state_and_the_force_options_are_kept() {
    let runs = runs_dir();
    let trimmed = case(
        &runs,
        &[
            "b737.avl",
            "--alpha",
            "4",
            "--control",
            "flap=10",
            "--whole-angles",
        ],
    );
    let of = |c: &Value, k: &str, n: &str| c[k][n].as_f64().unwrap();
    assert!(of(&trimmed, "totals", "Cm").abs() < 1e-9);
    let left = of(&trimmed, "whole_angles", "Cm");
    assert!((0.007..0.009).contains(&left), "{left}");

    let args = [
        "plane.avl",
        "--whole-angles",
        "--beta",
        "3",
        "--trailing-legs",
    ];
    let (with, without) = (case(&runs, &args), case(&runs, &args[..4]));
    for key in ["totals", "whole_angles"] {
        let moved = of(&with, key, "CY") - of(&without, key, "CY");
        assert!(moved.abs() > 1e-6, "{key}: {moved}");
    }
    let refused = volar(&runs, &["plane.avl", "--whole-angles", "--polars", "x"]);
    assert_eq!(refused.status.code(), Some(2));
}
