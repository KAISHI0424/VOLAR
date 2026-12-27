//! T3287: `volar locus --cg` sweeps the place of the center of gravity: each
//! row is `volar modes` on a run file with the row's `X_cg`, bit for bit (bd,
//! whose third case follows two others in the session, b737 and plane; with the
//! rate terms and Etkin's approximate expressions too). b737's short period is
//! a pair ahead of the neutral point and two real roots, one unstable, behind
//! it. A place without a trim is named, the first one in the sweep's order.
//!
//! T3304: with `--crossings`, the place at which a mode turns unstable: on
//! either side of it `volar modes` has another number of unstable modes, it is
//! next to the neutral point, and it does not depend on the rows.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str]) -> std::process::Output {
    let mut program = Command::cargo_bin("volar").unwrap();
    program.current_dir(dir).args(args).output().unwrap()
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let out = volar(dir, &[args, &["--json", "-q"]].concat());
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A folder with the sample `name` and what it reads.
fn scratch(tag: &str, name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-locus-cg-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        let own = path.file_stem().is_some_and(|s| s == name);
        if own || path.extension().is_some_and(|e| e == "dat") {
            std::fs::copy(&path, d.join(path.file_name().unwrap())).unwrap();
        }
    }
    d
}

/// Writes `name`.run with run case `case`'s `X_cg` at `x`, the rest as the
/// sample has it.
fn with_cg(d: &Path, name: &str, case: usize, x: f64) {
    let run = std::fs::read_to_string(runs_dir().join(format!("{name}.run"))).unwrap();
    let mut at = 0;
    let mut out = String::new();
    for line in run.lines() {
        if line.trim_start().starts_with("X_cg ") {
            at += 1;
            if at == case {
                out += &format!(" X_cg      =   {x}     Lunit\n");
                continue;
            }
        }
        out += line;
        out += "\n";
    }
    assert!(at >= case, "{name}: {at} cases");
    std::fs::write(d.join(format!("{name}.run")), out).unwrap();
}

/// The eigenvalues sorted, for comparing as sets.
fn sorted(mut v: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    v
}

/// Row `k` of a locus' JSON, its eigenvalues with their modes' names.
fn row(v: &Value, k: usize) -> Vec<((f64, f64), String)> {
    let names = v["names"].as_array().unwrap();
    let at = |name: String| v["series"][name][k].as_f64();
    let columns = names.iter().enumerate().filter_map(|(c, names)| {
        let e = (at(format!("re{}", c + 1))?, at(format!("im{}", c + 1))?);
        Some((e, names[k].as_str().unwrap_or("").to_string()))
    });
    columns.collect()
}

fn roots(v: &Value, k: usize) -> Vec<(f64, f64)> {
    sorted(row(v, k).into_iter().map(|(e, _)| e).collect())
}

fn modes(v: &Value) -> Vec<(f64, f64)> {
    let list = v["cases"][0]["eigenvalues"].as_array().unwrap();
    let of = |e: &Value| (e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap());
    sorted(list.iter().map(of).collect())
}

#[test]
fn each_row_is_the_modes_of_a_run_file_with_its_place() {
    let kinds: [&[&str]; 3] = [&[], &["--approximate"], &["--rate-terms"]];
    for (name, case, sweep, places) in [
        ("bd", 1, "3:4:3", [3.0, 3.5, 4.0]),
        ("bd", 3, "3:4:3", [3.0, 3.5, 4.0]),
        ("b737", 1, "60:76:3", [60.0, 68.0, 76.0]),
        ("plane", 1, "-0.5:0.5:3", [-0.5, 0.0, 0.5]),
    ] {
        let d = scratch(&format!("{name}-{case}"), name);
        let avl = format!("{name}.avl");
        let case_arg = case.to_string();
        let kinds = if name == "plane" {
            &kinds[..]
        } else {
            &kinds[..1]
        };
        for kind in kinds {
            let base = [&[avl.as_str(), "--case", &case_arg][..], kind].concat();
            let swept = [&["locus"][..], &base, &["--cg", sweep]].concat();
            let locus = json(&d, &swept);
            assert_eq!(locus["parameter"], "X_cg");
            assert_eq!(locus["columns"][0], "X_cg");
            assert_eq!(locus["series"]["X_cg"], serde_json::json!(places));
            assert!(locus.get("trims").is_none());
            let mut before = Vec::new();
            for (k, x) in places.into_iter().enumerate() {
                with_cg(&d, name, case, x);
                let want = modes(&json(&d, &[&["modes"][..], &base].concat()));
                assert_eq!(roots(&locus, k), want, "{name} {case} {kind:?} {x}");
                assert!(want.len() >= 7 && want != before, "{name} {case} {x}");
                before = want;
            }
            // The run file's own place says nothing about the rows, which are
            // the same of the last one written.
            assert_eq!(json(&d, &swept)["series"], locus["series"], "{name}");
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}

/// The table and the eigenvalue file say what is swept.
#[test]
fn the_table_and_the_eigenvalue_file_name_the_place() {
    let d = scratch("table", "plane");
    let args = [
        "locus",
        "plane.avl",
        "-q",
        "--cg=0:0.25:2",
        "--eig",
        "p.eig",
    ];
    let out = volar(&d, &args);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "# root locus over X_cg");
    let first: Vec<&str> = lines[1].split_whitespace().collect();
    assert_eq!(first[..4], ["#", "X_cg", "re1", "im1"]);
    assert!(
        lines[3].trim_start().starts_with("2.500000e-1 "),
        "{}",
        lines[3]
    );
    assert_eq!(lines.len(), 4);
    let eig = std::fs::read_to_string(d.join("p.eig")).unwrap();
    assert_eq!(eig.lines().nth(1), Some("# X_cg of the run cases: 0 0.25"));
    std::fs::remove_dir_all(d).unwrap();
}

/// b737's short period over the place of the center of gravity.
#[test]
fn the_short_period_splits_as_the_place_passes_the_neutral_point() {
    let dir = runs_dir();
    let derivs = json(&dir, &["derivs", "b737.avl"]);
    let neutral = derivs["cases"][0]["neutral_point"].as_f64();
    let neutral = neutral
        .or_else(|| derivs["neutral_point"].as_f64())
        .unwrap();
    assert!((neutral - 68.108782).abs() < 1e-5, "{neutral}");
    let (from, to) = (neutral - 4.0, neutral + 4.0);
    let locus = json(&dir, &["locus", "b737.avl", &format!("--cg={from}:{to}:9")]);
    let unstable = |k: usize| -> Vec<(f64, f64)> {
        let fast = |e: &(f64, f64)| e.0 > 0.01;
        roots(&locus, k).into_iter().filter(fast).collect()
    };
    // Ahead of it the short period is a stable pair, slower and slower.
    let mut last = f64::INFINITY;
    for k in 0..3 {
        assert_eq!(unstable(k), [], "row {k}");
        let short = row(&locus, k)
            .into_iter()
            .find(|(e, name)| name == "short_period" && e.1 > 0.0);
        let ((re, im), _) = short.unwrap();
        assert!(re < -0.3 && im < last, "row {k}: {re} {im}");
        last = im;
    }
    // Behind it one real root is unstable, more and more.
    let mut last = 0.0;
    for k in 6..9 {
        let found = unstable(k);
        assert_eq!(found.len(), 1, "row {k}");
        assert!(found[0].1 == 0.0 && found[0].0 > last, "row {k}: {found:?}");
        last = found[0].0;
    }
    assert!(last > 1.0, "{last}");
}

/// The crossings of `avl` in `dir` over `range`: each place with what turns there.
fn crossings(dir: &Path, avl: &str, range: &str, more: &[&str]) -> Vec<(f64, Value)> {
    let sweep = format!("--cg={range}");
    let base = ["locus", avl, &sweep, "--crossings"];
    let v = json(dir, &[&base[..], more].concat());
    let list = v["crossings"].as_array().unwrap();
    let of = |c: &Value| (c["value"].as_f64().unwrap(), c["turns"].clone());
    list.iter().map(of).collect()
}

#[test]
fn a_mode_turns_unstable_next_to_the_neutral_point() {
    for (name, range, neutral, beside) in [
        ("b737", "60:76:2", 68.108_782, 0.05),
        ("plane", "-0.5:2:2", 0.467_933, 0.001),
    ] {
        let d = scratch(&format!("crossing-{name}"), name);
        let avl = format!("{name}.avl");
        let found = crossings(&d, &avl, range, &[]);
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        let (x, turns) = &found[0];
        assert_eq!(turns, "unstable");
        assert!((x - neutral).abs() < beside, "{name}: {x}");
        // One more unstable mode of a run file with the place just behind it
        // than just ahead of it: a slow one, faster the farther.
        let growth = |x: f64| -> Vec<f64> {
            with_cg(&d, name, 1, x);
            let found = modes(&json(&d, &["modes", &avl]));
            let up = found.iter().filter(|e| e.0 > 0.0).map(|e| e.0);
            up.collect()
        };
        let (ahead, behind) = (growth(x - beside), growth(x + beside));
        assert_eq!(ahead.len() + 1, behind.len(), "{name}");
        let farther = growth(x + 2.0 * beside);
        let slowest = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let (near, far) = (slowest(&behind), slowest(&farther));
        assert!(near < 0.1 && far > near, "{name}: {near} {far}");
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn the_place_of_a_crossing_does_not_depend_on_the_rows() {
    let dir = runs_dir();
    for kind in [&[][..], &["--approximate"], &["--rate-terms"]] {
        let of = |range: &str| {
            let found = crossings(&dir, "plane.avl", range, kind);
            assert_eq!(found.len(), 1, "{kind:?} {range}");
            found[0].clone()
        };
        let (x, _) = of("-0.5:2:2");
        for (range, turns) in [
            ("-0.5:2:12", "unstable"),
            ("2:-0.5:3", "stable"),
            ("0.46:0.47:2", "unstable"),
        ] {
            let (there, said) = of(range);
            assert!((there - x).abs() < 1e-9, "{kind:?} {range}: {there} {x}");
            assert_eq!(said, turns, "{kind:?} {range}");
        }
    }
    // Ahead of it nothing turns.
    assert_eq!(crossings(&dir, "plane.avl", "-0.5:0.4:3", &[]), []);
    // The text has the same place under the table.
    let out = volar(
        &dir,
        &["locus", "plane.avl", "-q", "--cg=0:1:2", "--crossings"],
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let want = "# the phugoid turns unstable at X_cg 4.686614e-1, omega 0.000000e0\n";
    assert!(text.ends_with(want), "{text}");
}

#[test]
fn a_place_without_a_trim_and_wrong_options_are_refused() {
    let dir = runs_dir();
    let refused = |args: &[&str], code: i32| {
        let out = volar(&dir, &[&["locus", "bd.avl", "-q"][..], args].concat());
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    // Both first rows have none, and the first is named.
    let err = refused(&["--cg=-2000:4:3"], 1);
    let head = "volar locus: at X_cg -2000: run case 1 of bd.run: ";
    assert!(err.starts_with(head) && err.lines().count() == 1, "{err}");
    let err = refused(&["--cg=4:-2000:2"], 1);
    assert!(err.starts_with(head), "{err}");
    for (args, needle) in [
        (&["--cg", "3:4"][..], "must be FROM:TO:COUNT"),
        (
            &["--cg", "3:4:2", "--speed", "3:4:2"],
            "cannot be used with",
        ),
        (&["--cg", "3:4:2", "--mass", "3:4:2"], "cannot be used with"),
        (
            &["--cg", "3:4:2", "--level"],
            "cannot be used with '--level'",
        ),
        (
            &["--cg", "3:4:2", "--degrees"],
            "cannot be used with '--degrees'",
        ),
        (
            &["--cg", "3:4:2", "--polars", "a.polars", "--trim-each"],
            "cannot be used with",
        ),
        (
            &["--cg", "3:4:2", "--control", "elevator"],
            "cannot be used with",
        ),
    ] {
        let err = refused(args, 2);
        assert!(err.contains(needle), "{args:?}: {err}");
    }
}
