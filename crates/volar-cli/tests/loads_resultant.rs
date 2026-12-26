//! T1164: `volar loads --resultant` prints on stderr, for each kind of load
//! present (surface, viscous, body) and then in all, the summed force and
//! its moment about the run case's reference point.
//!
//! - test.avl with tests/data/polars' test.run and test.polars (trimmed):
//!   the total force over Sref equals minus `volar solve --polars --json`'s
//!   CX and CZ and plus its CY (geometry axes against AVL's body axes: a
//!   half turn about y reverses x and z) to 1e-12 of the largest; every line's numbers
//!   equal the sums of the CSV's loads (parsed back) bit for bit, and the
//!   kinds' lines add up to the total line to 1e-12 of its largest term
//!   (acceptance adjusted: the numbers are printed in full precision, so
//!   "the printed digits" are the sums themselves).
//! - bd (body loads): a body line, and the kinds add up to the total.
//! - Without the flag the stderr has no such lines and the stdout is the
//!   same byte for byte.
//! - T1270: `--case all -o DIR` prints each case's lines, equal to the
//!   single-case runs' byte for byte (vanilla).
//! - T1271: with `--polars` a `couple` line sums the strips' section
//!   couples (in the CSV only with `--couples`), and the total moment then
//!   equals the solve's Cl, Cm, Cn times Sref and Bref or Cref to 1e-12 of
//!   the largest term; polars whose `cm` are all zero give a zero couple
//!   line, and without `--polars` there is none.
//! - T1301: a last `coefficients` line holds the total as CX, CY, CZ,
//!   Cl, Cm, Cn in AVL's body axes (the force ones with the run case's
//!   CDo along the wind, which no load carries: bd.run's 0.017 would
//!   miss them by 1e-2 without it); they equal `volar solve --json`'s
//!   totals to 1e-12 of the largest (test.avl with the polars, and bd
//!   with its bodies), and `--q 2` prints the same line byte for byte.
//! - T1503: with `--json` the object's `coefficients` holds that line's
//!   numbers bit for bit (test.avl with the polars, and bd); without
//!   `--resultant` the key is absent.
//! - T1504: `--case all -o DIR` prints one coefficients line per case,
//!   cases 1..N in order, each equal to that case's `volar solve --case
//!   all --json` totals to 1e-12 of its largest (vanilla, and test.avl
//!   with the polars).
//! - T1267: with `--json` the object's `resultant` holds each line's
//!   numbers bit for bit (and `--q 2` doubles them exactly); without
//!   `--resultant` the key is absent; the schema test in json_schema.rs
//!   refuses a short vector.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::loads::{Load, read_csv};
use volar_testdata::{runs_dir, workspace_root};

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

/// A scratch folder of its own per test (`tag`): the tests run in
/// parallel in one process.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-loads-resultant-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

/// One resultant line: (kind, force, moment).
type Line = (String, [f64; 3], [f64; 3]);

/// Each resultant line of `stderr`.
fn lines(stderr: &str) -> Vec<Line> {
    stderr
        .lines()
        .filter_map(|l| l.strip_prefix("volar loads: case 1: "))
        .filter(|l| !l.starts_with("coefficients "))
        .map(|l| {
            let w: Vec<&str> = l.split(' ').collect();
            assert_eq!(w.len(), 9, "{l}");
            assert_eq!((w[1], w[5]), ("force", "moment"), "{l}");
            let n = |i: usize| w[i].parse::<f64>().unwrap();
            (w[0].to_string(), [n(2), n(3), n(4)], [n(6), n(7), n(8)])
        })
        .collect()
}

/// The loads of `csv` of kind `kind` (all with `None`) summed as the
/// command sums them, about `about`.
fn sums(csv: &str, kind: Option<&str>, about: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let (mut f, mut m) = ([0.0; 3], [0.0; 3]);
    for l in read_csv(csv).unwrap() {
        let (k, p, g) = match l {
            Load::Surface(e) => ("surface", e.point, e.force),
            Load::Viscous(v) => ("viscous", v.point, v.force),
            Load::Body(b) => ("body", b.point, b.force),
            Load::Couple(c) => ("couple", c.point, c.moment),
        };
        if kind.is_some_and(|want| want != k) {
            continue;
        }
        let r = [p.x - about[0], p.y - about[1], p.z - about[2]];
        let g = [g.x, g.y, g.z];
        if k == "couple" {
            // T1118: a couple adds its moment, no force.
            for i in 0..3 {
                m[i] += g[i];
            }
            continue;
        }
        for i in 0..3 {
            f[i] += g[i];
        }
        m[0] += r[1] * g[2] - r[2] * g[1];
        m[1] += r[2] * g[0] - r[0] * g[2];
        m[2] += r[0] * g[1] - r[1] * g[0];
    }
    (f, m)
}

/// Runs `volar loads` with and without `--resultant`: the resultant lines,
/// the CSV; checks the stdout is the same and the plain stderr has none.
fn run(dir: &Path, args: &[&str]) -> (Vec<Line>, String) {
    let plain = volar(dir, args);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain.stderr));
    let out = volar(dir, &[args, &["--resultant"]].concat());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(out.stdout, plain.stdout);
    assert!(lines(&text(&plain.stderr)).is_empty());
    let extra: Vec<String> = text(&out.stderr)
        .lines()
        .filter(|l| !text(&plain.stderr).lines().any(|p| p == *l))
        .map(String::from)
        .collect();
    let found = lines(&text(&out.stderr));
    // T1301: the coefficients line comes last.
    assert_eq!(extra.len(), found.len() + 1, "{extra:?}");
    assert!(
        extra
            .last()
            .is_some_and(|l| l.starts_with("volar loads: case 1: coefficients CX ")),
        "{extra:?}"
    );
    (found, text(&out.stdout))
}

/// The kinds' lines add up to the total line.
fn kinds_add_up(found: &[Line]) {
    let (total, kinds) = found.split_last().unwrap();
    assert_eq!(total.0, "total");
    let peak = total
        .1
        .iter()
        .chain(&total.2)
        .fold(0.0_f64, |a, x| a.max(x.abs()));
    for i in 0..3 {
        let f: f64 = kinds.iter().map(|k| k.1[i]).sum();
        let m: f64 = kinds.iter().map(|k| k.2[i]).sum();
        assert!((f - total.1[i]).abs() <= 1e-12 * peak, "force {i}");
        assert!((m - total.2[i]).abs() <= 1e-12 * peak, "moment {i}");
    }
}

#[test]
fn polar_loads_add_up_to_the_totals() {
    let d = scratch("polar");
    let (found, csv) = run(&d, &["loads", "test.avl", "--polars", "test.polars"]);
    let kinds: Vec<&str> = found.iter().map(|l| l.0.as_str()).collect();
    // T1271: with the polars a couple line sums the section couples,
    // which the CSV holds only with --couples.
    assert_eq!(kinds, ["surface", "viscous", "couple", "total"]);
    assert!(!csv.contains("\ncouple,"));
    let with_couples = text(
        &volar(
            &d,
            &["loads", "test.avl", "--polars", "test.polars", "--couples"],
        )
        .stdout,
    );
    assert!(with_couples.starts_with(&csv));
    let solved: serde_json::Value = serde_json::from_slice(
        &volar(
            &d,
            &[
                "solve",
                "test.avl",
                "--polars",
                "test.polars",
                "--json",
                "-q",
            ],
        )
        .stdout,
    )
    .unwrap();
    let case = &solved["cases"][0];
    let about: Vec<f64> = case["reference"]["xyz"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let about = [about[0], about[1], about[2]];
    for (kind, f, m) in &found {
        let want = sums(
            &with_couples,
            (kind != "total").then_some(kind.as_str()),
            about,
        );
        assert_eq!((*f, *m), want, "{kind}");
    }
    kinds_add_up(&found);
    let sref = case["reference"]["Sref"].as_f64().unwrap();
    // T1271: the total moment is the solve's Cl, Cm, Cn times Sref and
    // Bref or Cref (geometry axes: x and z reversed), to 1e-12 of the
    // largest kind's term; the couple line is what closes Cm.
    let (cref, bref) = (
        case["reference"]["Cref"].as_f64().unwrap(),
        case["reference"]["Bref"].as_f64().unwrap(),
    );
    let c = |k: &str| case["totals"][k].as_f64().unwrap();
    let want_m = [
        -c("Cl") * sref * bref,
        c("Cm") * sref * cref,
        -c("Cn") * sref * bref,
    ];
    let peak_m = found
        .iter()
        .flat_map(|l| l.2)
        .fold(0.0_f64, |a, x| a.max(x.abs()));
    let moment = found.last().unwrap().2;
    for i in 0..3 {
        assert!(
            (moment[i] - want_m[i]).abs() <= 1e-12 * peak_m,
            "moment {i}: {:e} against {:e}",
            moment[i],
            want_m[i]
        );
    }
    let couple = found[2].2;
    assert!(couple[1].abs() > 1e-3 * peak_m, "{couple:?}");
    let total = found.last().unwrap().1;
    let c = |k: &str| case["totals"][k].as_f64().unwrap();
    let want = [-c("CX"), c("CY"), -c("CZ")];
    let peak = want.iter().fold(0.0_f64, |a, x| a.max(x.abs()));
    for i in 0..3 {
        assert!(
            (total[i] / sref - want[i]).abs() <= 1e-12 * peak,
            "{i}: {} against {}",
            total[i] / sref,
            want[i]
        );
    }
}

/// T1301: the case-1 `coefficients` line's six numbers, after checking
/// its names.
fn coefficients(stderr: &str) -> [f64; 6] {
    let l = stderr
        .lines()
        .find_map(|l| l.strip_prefix("volar loads: case 1: coefficients "))
        .expect("a coefficients line");
    let w: Vec<&str> = l.split(' ').collect();
    assert_eq!(w.len(), 12, "{l}");
    let names: Vec<&str> = w.iter().step_by(2).copied().collect();
    assert_eq!(names, ["CX", "CY", "CZ", "Cl", "Cm", "Cn"], "{l}");
    std::array::from_fn(|i| w[2 * i + 1].parse().unwrap())
}

/// T1301: `--resultant`'s coefficients equal the solve's totals to 1e-12
/// of the largest, and `--q` leaves the line unchanged.
fn coefficients_match_the_solve(dir: &Path, args: &[&str]) {
    let loads = volar(dir, &[&["loads"], args, &["--resultant"]].concat());
    assert_eq!(loads.status.code(), Some(0), "{}", text(&loads.stderr));
    let got = coefficients(&text(&loads.stderr));
    let solved = volar(dir, &[&["solve"], args, &["--json", "-q"]].concat());
    assert_eq!(solved.status.code(), Some(0), "{}", text(&solved.stderr));
    let v: serde_json::Value = serde_json::from_slice(&solved.stdout).unwrap();
    let totals = &v["cases"][0]["totals"];
    let want: Vec<f64> = ["CX", "CY", "CZ", "Cl", "Cm", "Cn"]
        .iter()
        .map(|k| totals[*k].as_f64().unwrap())
        .collect();
    let peak = want.iter().fold(0.0_f64, |a, x| a.max(x.abs()));
    assert!(peak > 0.0);
    for i in 0..6 {
        assert!(
            (got[i] - want[i]).abs() <= 1e-12 * peak,
            "{args:?} {i}: {:e} against {:e}",
            got[i],
            want[i]
        );
    }
    // T1503: the JSON's coefficients are the line's numbers.
    let json = volar(
        dir,
        &[&["loads"], args, &["--resultant", "--json"]].concat(),
    );
    assert_eq!(json.status.code(), Some(0), "{}", text(&json.stderr));
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    for (i, k) in ["CX", "CY", "CZ", "Cl", "Cm", "Cn"].iter().enumerate() {
        assert_eq!(v["coefficients"][*k].as_f64(), Some(got[i]), "{args:?} {k}");
    }
    assert_eq!(coefficients(&text(&json.stderr)), got);
    let plain = volar(dir, &[&["loads"], args, &["--json"]].concat());
    let v: serde_json::Value = serde_json::from_slice(&plain.stdout).unwrap();
    assert!(v.get("coefficients").is_none());
    let doubled = volar(
        dir,
        &[&["loads"], args, &["--resultant", "--q", "2"]].concat(),
    );
    let line = |s: &[u8]| {
        text(s)
            .lines()
            .find(|l| l.contains(": coefficients "))
            .map(String::from)
    };
    assert_eq!(line(&doubled.stderr), line(&loads.stderr));
}

#[test]
fn coefficients_read_against_the_solve() {
    let d = scratch("coefficients");
    coefficients_match_the_solve(&d, &["test.avl", "--polars", "test.polars"]);
    // In the sample folder itself (bd's bodies come from files beside it).
    coefficients_match_the_solve(&runs_dir(), &["bd.avl"]);
    let _ = std::fs::remove_dir_all(&d);
}

/// T1504: every case's coefficients line against the solve's totals.
fn every_case_matches_the_solve(dir: &Path, args: &[&str]) {
    let loads = volar(
        dir,
        &[
            &["loads"],
            args,
            &["--case", "all", "-o", "out", "--resultant"],
        ]
        .concat(),
    );
    assert_eq!(loads.status.code(), Some(0), "{}", text(&loads.stderr));
    let found: Vec<(usize, [f64; 6])> = text(&loads.stderr)
        .lines()
        .filter_map(|l| l.strip_prefix("volar loads: case "))
        .filter_map(|l| l.split_once(": coefficients "))
        .map(|(k, rest)| {
            let one = format!("volar loads: case 1: coefficients {rest}");
            (k.parse().unwrap(), coefficients(&one))
        })
        .collect();
    let solved = volar(
        dir,
        &[&["solve"], args, &["--case", "all", "--json", "-q"]].concat(),
    );
    assert_eq!(solved.status.code(), Some(0), "{}", text(&solved.stderr));
    let v: serde_json::Value = serde_json::from_slice(&solved.stdout).unwrap();
    let cases = v["cases"].as_array().unwrap();
    assert!(cases.len() > 1, "{args:?}: {} cases", cases.len());
    let order: Vec<usize> = found.iter().map(|c| c.0).collect();
    assert_eq!(order, (1..=cases.len()).collect::<Vec<_>>(), "{args:?}");
    for ((k, got), case) in found.iter().zip(cases) {
        assert_eq!(case["case"].as_u64(), Some(*k as u64));
        let want: Vec<f64> = ["CX", "CY", "CZ", "Cl", "Cm", "Cn"]
            .iter()
            .map(|n| case["totals"][*n].as_f64().unwrap())
            .collect();
        let peak = want.iter().fold(0.0_f64, |a, x| a.max(x.abs()));
        for i in 0..6 {
            assert!(
                (got[i] - want[i]).abs() <= 1e-12 * peak,
                "{args:?} case {k} {i}: {:e} against {:e}",
                got[i],
                want[i]
            );
        }
    }
}

#[test]
fn every_case_reads_against_the_solve() {
    let d = scratch("every-case");
    for f in ["vanilla.avl", "vanilla.run"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    every_case_matches_the_solve(&d, &["vanilla.avl"]);
    let _ = std::fs::remove_dir_all(d.join("out"));
    // test.run's case, then a copy at alpha 2 and beta 3 degrees (side
    // force and roll and yaw moments too).
    let one = std::fs::read_to_string(d.join("test.run")).unwrap();
    let two = one
        .replace("Run case  1:", "Run case  2:")
        .replace(
            "alpha        ->  alpha       =   4.00000",
            "alpha        ->  alpha       =   2.00000",
        )
        .replace(
            "beta         ->  beta        =   0.00000",
            "beta         ->  beta        =   3.00000",
        );
    assert_eq!(
        two.matches("=   2.00000").count() + two.matches("=   3.00000").count(),
        2
    );
    std::fs::write(d.join("test.run"), one + &two).unwrap();
    every_case_matches_the_solve(&d, &["test.avl", "--polars", "test.polars"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn body_loads_have_their_line() {
    // In the sample folder itself: bd's bodies come from files beside it,
    // and the command writes nothing there.
    let (found, _) = run(&runs_dir(), &["loads", "bd.avl"]);
    let kinds: Vec<&str> = found.iter().map(|l| l.0.as_str()).collect();
    assert!(kinds.contains(&"body"), "{kinds:?}");
    assert_eq!(kinds.last(), Some(&"total"));
    kinds_add_up(&found);
}

#[test]
fn json_holds_the_lines() {
    let d = scratch("plain");
    let args = [
        "loads",
        "test.avl",
        "--polars",
        "test.polars",
        "--resultant",
    ];
    for q in ["1", "2"] {
        let out = volar(&d, &[&args[..], &["--json", "--q", q]].concat());
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let found = lines(&text(&out.stderr));
        let r = v["resultant"].as_object().unwrap();
        assert_eq!(r.len(), found.len());
        let vector = |x: &serde_json::Value| -> [f64; 3] {
            let a: Vec<f64> = x
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_f64().unwrap())
                .collect();
            [a[0], a[1], a[2]]
        };
        for (kind, f, m) in &found {
            assert_eq!(vector(&r[kind]["force"]), *f, "{kind} q {q}");
            assert_eq!(vector(&r[kind]["moment"]), *m, "{kind} q {q}");
        }
        if q == "2" {
            let once = volar(&d, &[&args[..], &["--json"]].concat());
            let one = lines(&text(&once.stderr));
            for ((_, f2, m2), (_, f1, m1)) in found.iter().zip(&one) {
                for i in 0..3 {
                    assert_eq!(f2[i], 2.0 * f1[i]);
                    assert_eq!(m2[i], 2.0 * m1[i]);
                }
            }
        }
    }
    let plain = volar(&d, &["loads", "test.avl", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&plain.stdout).unwrap();
    assert!(v.get("resultant").is_none());
}

#[test]
fn every_case_prints_its_own_lines() {
    let d = std::env::temp_dir().join(format!(
        "volar-loads-resultant-cases-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["vanilla.avl", "vanilla.run"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let ours = |stderr: &[u8]| -> Vec<String> {
        text(stderr)
            .lines()
            .filter(|l| l.contains(" force ") && l.starts_with("volar loads: case "))
            .map(String::from)
            .collect()
    };
    let all = volar(
        &d,
        &[
            "loads",
            "vanilla.avl",
            "--case",
            "all",
            "-o",
            "out",
            "--resultant",
        ],
    );
    assert_eq!(all.status.code(), Some(0), "{}", text(&all.stderr));
    let got = ours(&all.stderr);
    let n = std::fs::read_dir(d.join("out")).unwrap().count();
    assert!(n > 1, "{n} cases");
    let mut want = Vec::new();
    for k in 1..=n {
        let one = volar(
            &d,
            &[
                "loads",
                "vanilla.avl",
                "--case",
                &k.to_string(),
                "--resultant",
            ],
        );
        assert_eq!(one.status.code(), Some(0));
        let lines = ours(&one.stderr);
        assert!(
            lines
                .iter()
                .all(|l| l.starts_with(&format!("volar loads: case {k}: ")))
        );
        assert_eq!(
            lines.last().map(|l| l.contains(" total force ")),
            Some(true)
        );
        want.extend(lines);
    }
    assert_eq!(got, want);
    let _ = std::fs::remove_dir_all(&d);
}

/// T1271: polars without section moments (every `cm` zero) still give the
/// couple line, with no force and, on flat sections, a zero moment; without
/// `--polars` there is none. T3171: with test.avl's airfoil the couples take
/// the camber line's (nose-down) moment out of the lattice's, so theirs is
/// nose up.
#[test]
fn zero_section_moments_give_a_zero_couple_line() {
    let d = scratch("zero-cm");
    for f in ["root.csv", "tip.csv"] {
        let t = std::fs::read_to_string(d.join(f))
            .unwrap()
            .replace("\r\n", "\n");
        let mut lines = t.lines();
        let mut out = format!("{}\n", lines.next().unwrap());
        assert!(out.ends_with(",cm\n"), "{out}");
        for l in lines {
            let (head, _) = l.rsplit_once(',').unwrap();
            out.push_str(&format!("{head},0\n"));
        }
        std::fs::write(d.join(format!("zero-{f}")), out).unwrap();
    }
    let side = std::fs::read_to_string(d.join("test.polars"))
        .unwrap()
        .replace("root.csv", "zero-root.csv")
        .replace("tip.csv", "zero-tip.csv");
    std::fs::write(d.join("zero.polars"), side).unwrap();
    let (found, _) = run(&d, &["loads", "test.avl", "--polars", "zero.polars"]);
    let kinds: Vec<&str> = found.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(kinds, ["surface", "viscous", "couple", "total"]);
    assert_eq!(found[2].1, [0.0; 3]);
    let [roll, pitch, yaw] = found[2].2;
    assert!(pitch > 0.1, "{pitch}");
    assert!(roll.abs().max(yaw.abs()) < 1e-15, "{roll} {yaw}");
    // The same model with its AFILE lines out.
    let sample = std::fs::read_to_string(d.join("test.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut flat = String::new();
    let mut lines = sample.lines();
    while let Some(l) = lines.next() {
        if l.trim().to_ascii_uppercase().starts_with("AFIL") {
            lines.next();
        } else {
            flat += l;
            flat.push('\n');
        }
    }
    assert_ne!(flat, sample);
    std::fs::write(d.join("test.avl"), flat).unwrap();
    let (found, _) = run(&d, &["loads", "test.avl", "--polars", "zero.polars"]);
    assert_eq!(found[2].0, "couple");
    assert_eq!(found[2].1, [0.0; 3]);
    assert_eq!(found[2].2, [0.0; 3]);
    let (plain, _) = run(&d, &["loads", "test.avl"]);
    assert!(plain.iter().all(|l| l.0 != "couple"));
}

/// The six numbers after `coefficients` in a line (`CX x CY y ...`).
fn coefficient_numbers(line: &str) -> [f64; 6] {
    let w: Vec<&str> = line
        .split_once("coefficients ")
        .expect("a coefficients line")
        .1
        .split_whitespace()
        .collect();
    assert_eq!(w.len(), 12, "{line}");
    std::array::from_fn(|k| w[2 * k + 1].parse().unwrap())
}

/// Every number after `key` in `page` (up to the next `|` or line end)
/// as f64, for the doc's tables and sentences.
fn number_after(page: &str, key: &str) -> f64 {
    let at = page
        .find(key)
        .unwrap_or_else(|| panic!("docs/loads.md: no `{key}`"));
    page[at + key.len()..]
        .split(|c: char| c == '|' || c == '\n' || c.is_whitespace())
        .find(|w| !w.is_empty())
        .unwrap()
        .trim_end_matches([',', '.'])
        .parse()
        .unwrap_or_else(|e| panic!("`{key}`: {e}"))
}

/// T1505: docs/loads.md's worked example. Its `coefficients` line and its
/// solve numbers are the run's and the JSON's to 1e-12 of the largest
/// coefficient, and bd's `CDo` table adds up: total force over Sref in
/// body axes plus `-CDo` along the wind is the coefficients line and the
/// solve's CX and CZ.
#[test]
fn docs_worked_example_holds() {
    let page = volar_testdata::doc_text("docs/loads.md");
    let close = |a: f64, b: f64, size: f64, what: &str| {
        assert!((a - b).abs() <= 1e-12 * size, "{what}: {a:e} vs {b:e}");
    };
    // test.avl with the polars and couples.
    let d = scratch("doc");
    let args = [
        "loads",
        "test.avl",
        "--polars",
        "test.polars",
        "--couples",
        "--resultant",
    ];
    let out = volar(&d, &args);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let err = text(&out.stderr);
    let run_line = err.lines().find(|l| l.contains(" coefficients ")).unwrap();
    let doc_line = page
        .lines()
        .find(|l| l.starts_with("volar loads: case 1: coefficients "))
        .unwrap();
    let (run, doc) = (coefficient_numbers(run_line), coefficient_numbers(doc_line));
    let size = run.iter().fold(0.0f64, |a, x| a.max(x.abs()));
    let json = |dir: &Path, args: &[&str]| -> serde_json::Value {
        let o = volar(dir, args);
        assert_eq!(o.status.code(), Some(0), "{}", text(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap()
    };
    let v = json(
        &d,
        &["solve", "test.avl", "--polars", "test.polars", "--json"],
    );
    let t = &v["cases"][0]["totals"];
    for (k, key) in ["CX", "CY", "CZ", "Cl", "Cm", "Cn"].iter().enumerate() {
        let want = t[*key].as_f64().unwrap();
        close(run[k], want, size, &format!("run {key}"));
        close(doc[k], want, size, &format!("doc {key}"));
    }
    for key in ["`CX` ", "`CZ` "] {
        let want = t[key.trim_matches(['`', ' '])].as_f64().unwrap();
        close(number_after(&page, key), want, size, key);
    }
    // bd: the CDo term.
    let bd = std::env::temp_dir().join(format!(
        "volar-loads-resultant-bd-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&bd);
    std::fs::create_dir_all(&bd).unwrap();
    for f in ["bd.avl", "bd.run", "bd.mass"] {
        std::fs::copy(runs_dir().join(f), bd.join(f)).unwrap();
    }
    let out = volar(&bd, &["loads", "bd.avl", "--resultant"]);
    let err = text(&out.stderr);
    let total = lines(&err).into_iter().find(|l| l.0 == "total").unwrap().1;
    let coef = coefficient_numbers(err.lines().find(|l| l.contains(" coefficients ")).unwrap());
    let v = json(&bd, &["solve", "bd.avl", "--json"]);
    let alpha = v["cases"][0]["state"]["alpha"]
        .as_f64()
        .unwrap()
        .to_radians();
    let (cdo, sref) = (0.017, 1000.0);
    let table = |row: &str| -> [f64; 2] {
        let l = page
            .lines()
            .find(|l| l.starts_with(&format!("| {row}")))
            .unwrap();
        let c: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
        [c[1].parse().unwrap(), c[2].parse().unwrap()]
    };
    let rows = [
        table("total force"),
        table("over `Sref`"),
        table("`CDo` along"),
        table("`coefficients`"),
    ];
    let want = [
        [total[0], total[2]],
        [-total[0] / sref, -total[2] / sref],
        [-cdo * alpha.cos(), -cdo * alpha.sin()],
        [coef[0], coef[2]],
    ];
    for (r, (got, want)) in rows.iter().zip(&want).enumerate() {
        for j in 0..2 {
            close(
                got[j],
                want[j],
                want[j].abs().max(1e-3),
                &format!("bd row {r}"),
            );
        }
    }
    // Body axes plus the CDo term is the coefficients line and the solve.
    let t = &v["cases"][0]["totals"];
    for (j, key) in ["CX", "CZ"].iter().enumerate() {
        close(want[1][j] + want[2][j], want[3][j], 1.0, key);
        close(t[*key].as_f64().unwrap(), want[3][j], 1.0, key);
    }
    let gives = "`volar solve bd.avl --json` gives ";
    close(
        number_after(&page, &format!("{gives}`CX` ")),
        t["CX"].as_f64().unwrap(),
        1.0,
        "bd CX",
    );
    let after = &page[page.find(gives).unwrap()..];
    close(
        number_after(after, "and `CZ`"),
        t["CZ"].as_f64().unwrap(),
        1.0,
        "bd CZ",
    );
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::remove_dir_all(&bd);
}

/// T1864: docs/loads.md's console example prints the surface, viscous,
/// couple and total lines the command prints, in that order, every force
/// and moment to 1e-12 of the largest force (a moment's own peak for the
/// moments), and the page's command line is the one run.
#[test]
fn docs_console_lines_are_the_output() {
    let page = volar_testdata::doc_text("docs/loads.md");
    assert!(page.contains(
        "$ volar loads test.avl --polars test.polars --couples --resultant > loads.csv\n"
    ));
    let d = scratch("doc-lines");
    let args = [
        "loads",
        "test.avl",
        "--polars",
        "test.polars",
        "--couples",
        "--resultant",
    ];
    let out = volar(&d, &args);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let run = lines(&text(&out.stderr));
    let doc_text: String = page
        .lines()
        .filter(|l| l.starts_with("volar loads: case 1: "))
        .map(|l| format!("{l}\n"))
        .collect();
    let doc = lines(&doc_text);
    let kinds = |v: &[Line]| v.iter().map(|l| l.0.clone()).collect::<Vec<_>>();
    assert_eq!(kinds(&doc), ["surface", "viscous", "couple", "total"]);
    assert_eq!(kinds(&run), kinds(&doc));
    let peak = |v: &[Line], k: usize| {
        v.iter()
            .flat_map(|l| if k == 0 { l.1 } else { l.2 })
            .fold(0.0f64, |a, x| a.max(x.abs()))
    };
    let (fpk, mpk) = (peak(&run, 0), peak(&run, 1));
    for (r, w) in run.iter().zip(&doc) {
        for i in 0..3 {
            assert!(
                (r.1[i] - w.1[i]).abs() <= 1e-12 * fpk,
                "{} force {i}: {r:?} vs {w:?}",
                r.0
            );
            assert!(
                (r.2[i] - w.2[i]).abs() <= 1e-12 * mpk,
                "{} moment {i}: {r:?} vs {w:?}",
                r.0
            );
        }
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T1575: docs/loads.md's JSON form of the worked example is the run's
/// `coefficients` and `resultant`: the same keys, each number to 1e-12 of
/// its object's largest, and the coefficients those of the stderr line.
#[test]
fn docs_json_example_holds() {
    let page = volar_testdata::doc_text("docs/loads.md");
    let (_, rest) = page
        .split_once("### A worked example")
        .and_then(|(_, r)| r.split_once("```json\n"))
        .unwrap();
    let doc: serde_json::Value = serde_json::from_str(rest.split_once("```\n").unwrap().0).unwrap();
    let d = scratch("docjson");
    let out = volar(
        &d,
        &[
            "loads",
            "test.avl",
            "--polars",
            "test.polars",
            "--couples",
            "--resultant",
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let run: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    // Every number by its path.
    fn numbers(v: &serde_json::Value, at: String, out: &mut Vec<(String, f64)>) {
        match v {
            serde_json::Value::Object(o) => {
                for (k, x) in o {
                    numbers(x, format!("{at}/{k}"), out);
                }
            }
            serde_json::Value::Array(a) => {
                for (k, x) in a.iter().enumerate() {
                    numbers(x, format!("{at}/{k}"), out);
                }
            }
            x => out.push((at, x.as_f64().unwrap())),
        }
    }
    assert_eq!(doc.as_object().unwrap().len(), 2);
    for (key, count) in [("coefficients", 6), ("resultant", 24)] {
        let (mut shown, mut fresh) = (Vec::new(), Vec::new());
        numbers(&doc[key], String::new(), &mut shown);
        numbers(&run[key], String::new(), &mut fresh);
        assert_eq!(shown.len(), count, "{key}");
        let size = fresh.iter().fold(0.0f64, |a, x| a.max(x.1.abs()));
        assert!(size > 1.0);
        assert_eq!(fresh.len(), count, "{key}");
        for ((a, x), (b, y)) in shown.iter().zip(&fresh) {
            assert_eq!(a, b);
            assert!((x - y).abs() <= 1e-12 * size, "{key}{a}: {x:e} vs {y:e}");
        }
    }
    let line = page
        .lines()
        .find(|l| l.starts_with("volar loads: case 1: coefficients "))
        .unwrap();
    for (key, want) in ["CX", "CY", "CZ", "Cl", "Cm", "Cn"]
        .iter()
        .zip(coefficient_numbers(line))
    {
        assert_eq!(doc["coefficients"][key].as_f64(), Some(want), "{key}");
    }
    let _ = std::fs::remove_dir_all(&d);
}
