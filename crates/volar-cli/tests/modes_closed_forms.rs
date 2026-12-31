//! T3780: `volar modes --closed-forms`: each mode beside its textbook closed
//! form.
//!
//! - In the JSON, on plane, b737, supra and bd's cases, each mode's
//!   `closed_form` is worked out here from the case's own matrix A (as
//!   `--system` gives it): the block, the polynomial or the one element of
//!   it that the textbook takes; every other key is as without the option.
//! - Below the table a line per mode (a pair once) with the JSON's numbers
//!   rounded, and a second one for the phugoid and the Dutch roll (T3783); all
//!   else unchanged.
//! - With `--approximate` the forms are those of that system.
//! - It needs `--table` or `--json`.

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{runs_dir, test_id};

fn volar(args: &[&str]) -> std::process::Output {
    let mut c = Command::cargo_bin("volar").unwrap();
    c.current_dir(runs_dir()).args(args).output().unwrap()
}

fn stdout(args: &[&str]) -> String {
    let out = volar(args);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
    String::from_utf8(out.stdout).unwrap()
}

fn json(args: &[&str]) -> Value {
    serde_json::from_str(&stdout(args)).unwrap()
}

type C = (f64, f64);

fn of(v: &Value) -> C {
    (v["re"].as_f64().unwrap(), v["im"].as_f64().unwrap())
}

/// The roots of `s² - trace s + det`.
fn roots(m: [[f64; 2]; 2]) -> [C; 2] {
    let (half, det) = (
        (m[0][0] + m[1][1]) / 2.0,
        m[0][0] * m[1][1] - m[0][1] * m[1][0],
    );
    let disc = half * half - det;
    let s = disc.abs().sqrt();
    match disc < 0.0 {
        true => [(half, s), (half, -s)],
        false => [(half + s, 0.0), (half - s, 0.0)],
    }
}

fn times(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    std::array::from_fn(|i| std::array::from_fn(|j| a[i][0] * b[0][j] + a[i][1] * b[1][j]))
}

fn inverse(m: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    [
        [m[1][1] / det, -m[0][1] / det],
        [-m[1][0] / det, m[0][0] / det],
    ]
}

/// Whether det(right - s left) is zero next to its terms at `s`: its value over
/// that of the sum of its six products' sizes.
fn is_a_root([right, left]: &[[[f64; 3]; 3]; 2], s: C) -> bool {
    let m: [[C; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| (right[i][j] - s.0 * left[i][j], -s.1 * left[i][j]))
    });
    let by = |x: C, y: C| (x.0 * y.0 - x.1 * y.1, x.0 * y.1 + x.1 * y.0);
    let (mut sum, mut size) = ((0.0, 0.0), 0.0);
    for (k, sign) in [([0, 1, 2], 1.0), ([1, 2, 0], 1.0), ([2, 0, 1], 1.0)]
        .into_iter()
        .chain([([0, 2, 1], -1.0), ([2, 1, 0], -1.0), ([1, 0, 2], -1.0)])
    {
        let x = by(by(m[0][k[0]], m[1][k[1]]), m[2][k[2]]);
        sum = (sum.0 + sign * x.0, sum.1 + sign * x.1);
        size += x.0.hypot(x.1);
    }
    sum.0.hypot(sum.1) <= 1e-12 * size
}

fn distance(a: C, b: C) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

const SAMPLES: [&str; 4] = ["plane.avl", "b737.avl", "supra.avl", "bd.avl"];

#[test]
fn the_forms_are_the_textbooks_of_the_cases_matrix() {
    let dir = std::env::temp_dir().join(format!("volar-closed-forms-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for file in SAMPLES {
        for more in [&[][..], &["--approximate"]] {
            let plain = json(&[&["modes", file, "--json", "-q"], more].concat());
            let sys = dir.join(format!("{file}-{}.txt", more.len()));
            let with = ["modes", file, "--json", "-q", "--closed-forms", "--system"];
            let mut with = json(&[&with[..], &[sys.to_str().unwrap()], more].concat());
            for case in with["cases"].as_array_mut().unwrap() {
                let matrices = case.as_object_mut().unwrap().remove("matrices").unwrap();
                let states: Vec<&str> = (matrices["states"].as_array().unwrap().iter())
                    .map(|s| s.as_str().unwrap())
                    .collect();
                let a = |i: &str, j: &str| {
                    let at = |s: &str| states.iter().position(|x| *x == s).unwrap();
                    matrices["a"][at(i)][at(j)].as_f64().unwrap()
                };
                let block = |rows: [&str; 2], cols: [&str; 2]| rows.map(|i| cols.map(|j| a(i, j)));
                let (slow, fast) = (["u", "the"], ["w", "q"]);
                let quick = inverse(block(fast, fast));
                let held = times(times(block(slow, fast), quick), block(fast, slow));
                let mut reduced = block(slow, slow);
                let late = times(times(quick, quick), block(fast, slow));
                let mut left = times(block(slow, fast), late);
                for i in 0..2 {
                    left[i][i] += 1.0;
                    for j in 0..2 {
                        reduced[i][j] -= held[i][j];
                    }
                }
                let with_lag = roots(times(inverse(left), reduced));
                // v, r and phi, with p after them by its lag to first order:
                // the roots of det(right - s left) (T3783).
                let slow = ["v", "r", "phi"];
                let along = |i: &str, j: &str| a(i, "p") * a("p", j) / a("p", "p");
                let right = slow.map(|i| slow.map(|j| a(i, j) - along(i, j)));
                let left = slow
                    .map(|i| slow.map(|j| f64::from(u8::from(i == j)) + along(i, j) / a("p", "p")));
                let rolling = [right, left];
                for mode in case["modes"].as_array_mut().unwrap() {
                    let form = mode.as_object_mut().unwrap().remove("closed_form").unwrap();
                    let (full, name) = (of(mode), mode["name"].as_str().unwrap().to_string());
                    let nearest = |c: [C; 2]| match distance(c[1], full) < distance(c[0], full) {
                        true => c[1],
                        false => c[0],
                    };
                    let want = match name.as_str() {
                        "short_period" => Some(nearest(roots(block(fast, fast)))),
                        "phugoid" => Some(nearest(roots(reduced))),
                        "dutch_roll" => Some(nearest(roots(block(["v", "r"], ["v", "r"])))),
                        "roll" => Some((a("p", "p"), 0.0)),
                        // The library's tests check the polynomial's.
                        _ => None,
                    };
                    let same = |form: &Value, want: C| {
                        let size = want.0.hypot(want.1);
                        let got = of(form);
                        let what = format!("{file} {name}: {got:?} {want:?}");
                        assert!(distance(got, want) <= 1e-9 * size, "{what}");
                        let off = distance(got, full) / full.0.hypot(full.1);
                        let told = form["off_by"].as_f64().unwrap();
                        assert!((told - off).abs() <= 1e-12 * off.max(1.0), "{what}");
                    };
                    same(&form, want.unwrap_or(of(&form)));
                    assert_eq!(form.get("with_lag").is_some(), name == "phugoid");
                    if let Some(l) = form.get("with_lag") {
                        same(l, nearest(with_lag));
                    }
                    assert_eq!(form.get("with_roll").is_some(), name == "dutch_roll");
                    if let Some(l) = form.get("with_roll") {
                        same(l, of(l));
                        assert!(is_a_root(&rolling, of(l)), "{file}: {l}");
                    }
                    *seen.entry(name).or_default() += 1;
                }
            }
            assert_eq!(with, plain, "{file}");
        }
    }
    let names: Vec<&str> = seen.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["dutch_roll", "phugoid", "roll", "short_period", "spiral"]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_table_gains_the_same_numbers() {
    const TITLE: &str = "   textbook closed forms of these modes, and how far off they are\n";
    for file in SAMPLES {
        let plain = stdout(&["modes", file, "--table", "-q"]);
        let with = stdout(&["modes", file, "--table", "--closed-forms", "-q"]);
        let v = json(&["modes", file, "--json", "--closed-forms", "-q"]);
        let mut rest = String::new();
        let mut cases = with.split_inclusive(TITLE);
        rest += cases.next().unwrap().strip_suffix(TITLE).unwrap();
        for (case, block) in v["cases"].as_array().unwrap().iter().zip(cases) {
            let mut lines = block.split_inclusive('\n');
            let heads = lines.next().unwrap();
            let mut want = Vec::new();
            for m in case["modes"].as_array().unwrap() {
                if m["im"].as_f64().unwrap() >= 0.0 {
                    let name = match m["name"].as_str().unwrap() {
                        "dutch_roll" => "Dutch roll".to_string(),
                        n => n.replace('_', " "),
                    };
                    want.push((name, m["closed_form"].clone()));
                    for what in ["lag", "roll"] {
                        if let Some(l) = m["closed_form"].get(format!("with_{what}")) {
                            want.push((format!("  with {what}"), l.clone()));
                        }
                    }
                }
            }
            for (name, form) in want {
                let line = lines.next().unwrap();
                assert_eq!(line.len(), heads.len(), "{line}");
                let (re, im) = of(&form);
                let off = 100.0 * form["off_by"].as_f64().unwrap();
                let numbers = format!("{re:.4e} {im:.4e} {off:.1} %");
                assert_eq!(line[3..16].trim_end(), name);
                assert_eq!(
                    line[16..].split_whitespace().collect::<Vec<_>>().join(" "),
                    numbers
                );
            }
            let after: String = lines.collect();
            rest += after.strip_suffix(TITLE).unwrap_or(&after);
        }
        assert_eq!(rest, plain, "{file}");
    }
}

#[test]
fn it_needs_a_table_or_json() {
    let out = volar(&["modes", "plane.avl", "--closed-forms"]);
    assert_eq!(out.status.code(), Some(2));
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("<--json|--table>"), "{said}");
}
