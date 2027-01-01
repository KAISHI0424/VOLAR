//! T801: `volar sweep FILE.toml` runs a sweep file
//! (`volar_aero::sweep::run_sweep_file_with`): the CSV on stdout, into
//! `--output` or into the file's `csv` key, progress and a summary on
//! stderr, exit codes.

use assert_cmd::Command;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use volar_aero::exec::AxisOptions;
use volar_aero::sweep::{run_sweep_file, sweep_summary};
use volar_testdata::{runs_dir, workspace_root};

fn data() -> PathBuf {
    workspace_root().join("tests/data/sweepfile")
}

/// A fresh folder with copies of tests/data/sweepfile and `sweep` as
/// `s.toml`.
fn folder(sweep: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-cmd-{}-{}",
        volar_testdata::test_id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(data().join(f), d.join(f)).unwrap();
    }
    std::fs::write(d.join("s.toml"), sweep).unwrap();
    d
}

fn sweep_text() -> String {
    std::fs::read_to_string(data().join("sweep.toml")).unwrap()
}

fn volar(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("sweep")
        .args(args)
        .output()
        .unwrap()
}

const SUMMARY: &str = "volar sweep: 6 points: 6 solved, 0 failed\n";

#[test]
fn csv_on_stdout_and_the_summary_on_stderr() {
    let dir = folder(&sweep_text());
    let out = volar(&dir, &["s.toml"]);
    assert_eq!(out.status.code(), Some(0));
    let want = run_sweep_file(&dir.join("s.toml"), AxisOptions::default(), None).unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), want);
    let err = String::from_utf8(out.stderr).unwrap();
    let s = sweep_summary(&want).unwrap();
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines[0], SUMMARY.trim_end());
    assert_eq!(lines.len(), 1 + s.columns.len());
    // Each column: its range, the names padded to the longest.
    for (line, c) in lines[1..].iter().zip(&s.columns) {
        let (lo, i) = c.least.unwrap();
        let (hi, j) = c.greatest.unwrap();
        assert_eq!(
            *line,
            format!("  {:3}  {lo} (row {i}) to {hi} (row {j})", c.name)
        );
    }
    // The recorded numbers (shortest round-trip digits) need glibc's math
    // library; off glibc the lines above still equal the CSV's summary.
    if volar_testdata::GLIBC_MATH {
        assert_eq!(
            lines[1],
            "  CL   -0.01666664145605879 (row 1) to 0.15104171188076249 (row 5)"
        );
    }
    // --no-summary leaves it out.
    let out = volar(&dir, &["s.toml", "--no-summary"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert_eq!(String::from_utf8(out.stdout).unwrap(), want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fast_and_exact_override_the_file() {
    let dir = folder(&sweep_text());
    let path = dir.join("s.toml");
    let exact = run_sweep_file(&path, AxisOptions::default(), Some(false)).unwrap();
    let fast = run_sweep_file(&path, AxisOptions::default(), Some(true)).unwrap();
    assert_eq!(
        String::from_utf8(volar(&dir, &["s.toml", "--exact"]).stdout).unwrap(),
        exact
    );
    assert_eq!(
        String::from_utf8(volar(&dir, &["s.toml", "--fast"]).stdout).unwrap(),
        fast
    );
    let out = volar(&dir, &["s.toml", "--fast", "--exact"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("the argument '--fast' cannot be used with '--exact'")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn output_file_and_the_csv_key() {
    let dir = folder(&sweep_text());
    let want = run_sweep_file(&dir.join("s.toml"), AxisOptions::default(), None).unwrap();
    let out = volar(&dir, &["s.toml", "-o", "out.csv"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());
    assert_eq!(std::fs::read_to_string(dir.join("out.csv")).unwrap(), want);
    assert_eq!(
        String::from_utf8(out.stderr).unwrap().lines().next(),
        Some("volar sweep: 6 points: 6 solved, 0 failed; wrote out.csv")
    );
    // An existing file needs --force.
    let out = volar(&dir, &["s.toml", "-o", "out.csv"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: out.csv exists; add --force to replace it\n"
    );
    std::fs::write(dir.join("out.csv"), "old").unwrap();
    let out = volar(&dir, &["s.toml", "-o", "out.csv", "--force"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(dir.join("out.csv")).unwrap(), want);
    // The csv key, beside the sweep file (here run from another folder).
    let with_csv = format!("{}csv = \"k.csv\"\n", sweep_text());
    let dir2 = folder(&with_csv);
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("sweep")
        .arg(dir2.join("s.toml"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());
    assert_eq!(std::fs::read_to_string(dir2.join("k.csv")).unwrap(), want);
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("sweep")
        .arg(dir2.join("s.toml"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "volar sweep: {} exists; add --force to replace it\n",
            dir2.join("k.csv").display()
        )
    );
    // --output wins over the key.
    let out = volar(&dir2, &["s.toml", "-o", "other.csv"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(dir2.join("other.csv")).unwrap(),
        want
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
fn progress_lines() {
    let dir = folder(&sweep_text());
    // One line per batch of points, as many as there are threads.
    for (threads, fast, want) in [
        ("1", "--exact", vec![1, 2, 3, 4, 5, 6]),
        ("2", "--exact", vec![2, 4, 6]),
        ("2", "--fast", vec![2, 4, 6]),
        ("4", "--exact", vec![4, 6]),
        ("8", "--fast", vec![6]),
    ] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .args(["sweep", "s.toml", "--progress", "--no-summary", fast])
            .current_dir(&dir)
            .env("RAYON_NUM_THREADS", threads)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        let err = String::from_utf8(out.stderr).unwrap();
        let want: String = want
            .iter()
            .map(|n| format!("volar sweep: {n} of 6 points\n"))
            .collect();
        assert_eq!(err, want, "{threads} threads, {fast}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2808: at most a line for every whole percent, and always the last.
#[test]
fn progress_lines_of_a_long_sweep() {
    let dir = folder(&sweep_text());
    for (points, threads, lines) in [(1000, "2", 100), (1000, "8", 100), (250, "1", 100)] {
        let values: Vec<String> = (0..points)
            .map(|k| format!("{}", f64::from(k) / 500.0))
            .collect();
        let text = format!(
            "[sweep]\nmodel = \"sub.avl\"\ncase = 1\n\n[[parameter]]\npath = \"alpha\"\nvalues = [{}]\n",
            values.join(", ")
        );
        std::fs::write(dir.join("long.toml"), text).unwrap();
        let out = Command::cargo_bin("volar")
            .unwrap()
            .args(["sweep", "long.toml", "--progress", "--no-summary"])
            .current_dir(&dir)
            .env("RAYON_NUM_THREADS", threads)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        let err = String::from_utf8(out.stderr).unwrap();
        let done: Vec<i32> = err
            .lines()
            .map(|l| {
                let l = l.strip_prefix("volar sweep: ").unwrap();
                let n = l.strip_suffix(&format!(" of {points} points")).unwrap();
                n.parse().unwrap()
            })
            .collect();
        assert_eq!(done.len(), lines, "{points} points, {threads} threads");
        let percent: Vec<i32> = done.iter().map(|n| n * 100 / points).collect();
        assert_eq!(percent, (1..=100).collect::<Vec<_>>());
        assert_eq!(done.last(), Some(&points));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Failed rows are in the CSV and the counts; the exit code stays 0.
#[test]
fn failed_rows_are_counted() {
    let sweep = sweep_text().replace(
        "[[parameter]]\npath = \"rudder\"",
        "[[parameter]]\npath = \"Mach\"\nvalues = [0, 1.5]\n\n[[parameter]]\npath = \"rudder\"",
    );
    let dir = folder(&sweep);
    let out = volar(&dir, &["s.toml"]);
    assert_eq!(out.status.code(), Some(0));
    let err = String::from_utf8(out.stderr).unwrap();
    // T2213: the six Mach 1.5 points are warned of first.
    let (warned, rest): (Vec<&str>, Vec<&str>) = err
        .lines()
        .partition(|l| l.starts_with("volar sweep: warning: point "));
    let rows: Vec<String> = [3, 4, 7, 8, 11, 12]
        .iter()
        .map(|n| format!("volar sweep: warning: point {n}: Mach 1.5 is outside"))
        .collect();
    assert_eq!(warned.len(), 6, "{err}");
    assert!(
        warned
            .iter()
            .zip(&rows)
            .all(|(l, w)| l.starts_with(w.as_str())),
        "{err}"
    );
    assert!(
        warned.iter().all(|l| l.contains(": Mach 1.5 is outside")),
        "{err}"
    );
    assert_eq!(
        rest.first().copied(),
        Some("volar sweep: 12 points: 6 solved, 6 failed")
    );
    // T1784: the failed rows (Mach 1.5), rows from 1.
    assert_eq!(
        rest.get(1).copied(),
        Some("  failed rows: 3, 4, 7, 8, 11, 12")
    );
    let text = String::from_utf8(out.stdout).unwrap();
    // The solved rows end with an empty error cell.
    assert_eq!(text.lines().filter(|l| l.ends_with(',')).count(), 6);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refusals_are_exact() {
    let dir = folder(&sweep_text());
    let out = volar(&dir, &["missing.toml"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.starts_with("volar sweep: sweep file missing.toml: "),
        "{err}"
    );
    std::fs::write(
        dir.join("bad.toml"),
        "[sweep]\nmodel = \"sub.avl\"\n[[parameter]]\npath = \"flap\"\nvalues = [1]\n",
    )
    .unwrap();
    let out = volar(&dir, &["bad.toml"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: line 3: `flap` is not a run-case variable, control or design variable\n"
    );
    assert!(out.stdout.is_empty());
    // A refused sweep writes no file.
    let out = volar(&dir, &["bad.toml", "-o", "x.csv"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!dir.join("x.csv").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1307: `--summary CSV` prints a written CSV's summary on stdout
/// without solving again.
#[test]
fn summary_of_a_written_csv() {
    let dir = folder(&sweep_text());
    let out = volar(&dir, &["s.toml", "-o", "w.csv", "--no-summary"]);
    assert_eq!(out.status.code(), Some(0));
    let run = volar(&dir, &["s.toml"]);
    let out = volar(&dir, &["--summary", "w.csv"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    // The same lines the run printed on stderr.
    assert_eq!(out.stdout, run.stderr);
    // The recorded numbers need glibc's math library (Windows printed
    // other last digits); everywhere the run's own stderr above.
    if volar_testdata::GLIBC_MATH {
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "volar sweep: 6 points: 6 solved, 0 failed\n\
             \x20 CL   -0.01666664145605879 (row 1) to 0.15104171188076249 (row 5)\n\
             \x20 Cn   -0.029084029246949833 (row 4) to 0.00000000000000000040517771151562166 (row 5)\n\
             \x20 CYb  -1.6065347090690172 (row 3) to -1.6026082342316246 (row 5)\n"
        );
    } else {
        // Off glibc: the same words and rows, each number within 1e-12 of
        // its line's peak (`exact_match_tol`).
        let want = [
            "volar sweep: 6 points: 6 solved, 0 failed",
            "  CL   -0.01666664145605879 (row 1) to 0.15104171188076249 (row 5)",
            "  Cn   -0.029084029246949833 (row 4) to 0.00000000000000000040517771151562166 (row 5)",
            "  CYb  -1.6065347090690172 (row 3) to -1.6026082342316246 (row 5)",
        ];
        let got = String::from_utf8(out.stdout).unwrap();
        let tol = volar_testdata::exact_match_tol().unwrap();
        assert_eq!(got.lines().count(), want.len());
        for (g, w) in got.lines().zip(want) {
            let (gw, ww): (Vec<&str>, Vec<&str>) = (
                g.split_whitespace().collect(),
                w.split_whitespace().collect(),
            );
            assert_eq!(gw.len(), ww.len(), "{g}");
            let peak = ww
                .iter()
                .filter_map(|t| t.parse::<f64>().ok())
                .fold(0.0_f64, |m, x| m.max(x.abs()));
            for (a, b) in gw.iter().zip(&ww) {
                match (a.parse::<f64>(), b.parse::<f64>()) {
                    (Ok(x), Ok(y)) if a.contains('.') => {
                        assert!((x - y).abs() <= tol * peak, "{g}\n{w}");
                    }
                    _ => assert_eq!(a, b, "{g}\n{w}"),
                }
            }
        }
    }
    // A ragged CSV: the reader's line message.
    let text = std::fs::read_to_string(dir.join("w.csv")).unwrap();
    std::fs::write(dir.join("r.csv"), format!("{text}1,2\n")).unwrap();
    let out = volar(&dir, &["--summary", "r.csv"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    let csv_err = volar_aero::sweep::read_sweep_file_csv(&format!("{text}1,2\n")).unwrap_err();
    assert_eq!(err, format!("volar sweep: r.csv: {csv_err}\n"));
    assert!(err.contains("line 8"), "{err}");
    // A missing file is named.
    let out = volar(&dir, &["--summary", "none.csv"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.starts_with("volar sweep: can't read none.csv: "),
        "{err}"
    );
    // --summary takes no sweep file and none of the run's options.
    for extra in [
        &["s.toml"][..],
        &["--fast"],
        &["-o", "x.csv"],
        &["--progress"],
    ] {
        let mut args = vec!["--summary", "w.csv"];
        args.extend_from_slice(extra);
        assert_eq!(volar(&dir, &args).status.code(), Some(2), "{extra:?}");
    }
    // Without either, clap asks for the sweep file.
    assert_eq!(volar(&dir, &[]).status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1309: `--summary CSV --json` prints `SweepSummary` as JSON.
#[test]
fn summary_as_json() {
    let dir = folder(&sweep_text());
    volar(&dir, &["s.toml", "-o", "w.csv", "--no-summary"]);
    let out = volar(&dir, &["--summary", "w.csv", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let text = std::fs::read_to_string(dir.join("w.csv")).unwrap();
    let want = serde_json::to_value(sweep_summary(&text).unwrap()).unwrap();
    assert_eq!(v, want);
    assert_eq!(v["solved"], 6);
    assert_eq!(v["columns"][0]["least"][1], 1);
    // Back into the summary, bit for bit.
    let back: volar_aero::sweep::SweepSummary = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(back, sweep_summary(&text).unwrap());
    // Errors stay on stderr with nothing on stdout.
    std::fs::write(dir.join("r.csv"), format!("{text}1,2\n")).unwrap();
    let out = volar(&dir, &["--summary", "r.csv", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    // --json needs --summary.
    assert_eq!(volar(&dir, &["s.toml", "--json"]).status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1737: a mass key naming a missing file, or a folder, is refused
/// before any point runs, with the key's line; no CSV is written.
#[test]
fn a_mass_key_that_does_not_read_is_refused_with_its_line() {
    let with_mass =
        sweep_text().replace("case = 1", "mass = \"sub.mass\"\ncase = 1") + "csv = \"k.csv\"\n";
    for folder_named in [false, true] {
        let dir = folder(&with_mass);
        if folder_named {
            std::fs::create_dir_all(dir.join("sub.mass")).unwrap();
        }
        let out = volar(&dir, &["s.toml", "--progress"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        let err = String::from_utf8(out.stderr).unwrap();
        let head = format!(
            "volar sweep: line 5: mass file {}: ",
            Path::new("sub.mass").display()
        );
        assert!(err.starts_with(&head), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(!dir.join("k.csv").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// T1738: a model key naming a missing file says its line.
#[test]
fn a_missing_model_is_refused_with_its_line() {
    let dir = folder(&sweep_text().replace("sub.avl", "nope.avl"));
    let out = volar(&dir, &["s.toml"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.starts_with("volar sweep: line 3: model file nope.avl: "),
        "{err}"
    );
    assert_eq!(err.lines().count(), 1, "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1755: an unknown column's refusal names every column `volar sweep`
/// accepts, the mode columns too.
#[test]
fn an_unknown_column_is_refused_with_every_known_name() {
    let text = sweep_text().replace(
        r#"columns = ["CL", "Cn", "CYb"]"#,
        r#"columns = ["CL", "Lift"]"#,
    );
    let line = text.lines().position(|l| l.contains("Lift")).unwrap() + 1;
    let dir = folder(&text);
    let out = volar(&dir, &["s.toml"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        err,
        format!(
            "volar sweep: line {line}: [output] column `Lift` is none of CL, CD, CY, Cl, Cm, Cn, \
             CLff, CDff, CYff, e, CLa, CYb, Clp, Cmq, Cnr, Cma, Cl_std, Cl_stab, Cn_std, \
             Cn_stab, past_mcr, CL_mesh_error, CDind_mesh_error, stall_margin, stalled_strips, made_up_strips, CLb, CLp, CLq, CLr, CYa, CYp, CYq, CYr, CDa, CDb, CDp, CDq, CDr, Cla, Clb, Clq, Clr, Cmb, Cmp, Cmr, Cna, Cnb, Cnp, Cnq, neutral_point, static_margin, maneuver_point, maneuver_margin, downwash(SURFACE), shear(SURFACE), bending(SURFACE), CLa(SURFACE) to Cnr(SURFACE), CLd(CONTROL) to Cnd(CONTROL), per_g(CONTROL), margin(CX_u) to margin(Cn_r) and the mode columns \
             short_period.re, short_period.im, short_period.zeta, short_period.wn, \
             short_period.cond, phugoid.re, phugoid.im, phugoid.zeta, phugoid.wn, \
             phugoid.cond, dutch_roll.re, dutch_roll.im, dutch_roll.zeta, dutch_roll.wn, \
             dutch_roll.cond, roll.re, roll.im, roll.zeta, roll.wn, roll.cond, spiral.re, \
             spiral.im, spiral.zeta, spiral.wn, spiral.cond, roll_spiral.re, roll_spiral.im, roll_spiral.zeta, roll_spiral.wn, roll_spiral.cond, n_alpha, cap, sp_level, \
             dutch_roll.phi_beta, dutch_roll.omega2_phi_beta, dutch_roll_level, \
             phugoid_level, roll_level, spiral_level, roll_spiral_level\n"
        )
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1767: `--dry-run` prints the points and the files, solving nothing.
#[test]
fn dry_run_prints_the_points_and_the_files() {
    let dir = folder(&sweep_text());
    let out = volar(&dir, &["s.toml", "--dry-run"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "alpha,rudder\n-2,0\n-2,3\n0,0\n0,3\n4,0\n4,3\n"
    );
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "volar sweep: 6 points; model {}, mass none, run {}\n",
            Path::new("sub.avl").display(),
            Path::new("sub.run").display()
        )
    );
    // The same refusals as a run, and no file written.
    let out = volar(&dir, &["s.toml", "--dry-run", "-o", "x.csv"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(!dir.join("x.csv").exists());
    let bad = folder(&sweep_text().replace("sub.avl", "nope.avl"));
    let out = volar(&bad, &["s.toml", "--dry-run"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.starts_with("volar sweep: line 3: model file nope.avl: "),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&bad);
}

/// T1556: `--dry-run` counts the geometries (model paths) and design
/// sets (design variables) the points make; plain text and JSON agree.
#[test]
fn dry_run_counts_geometries_and_design_sets() {
    let dir = folder(
        "[sweep]\nmodel = \"sub.avl\"\ncase = 1\n\n\
         [[parameter]]\npath = \"Sref\"\nvalues = [10, 12, 10]\n\n\
         [[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n",
    );
    let out = volar(&dir, &["s.toml", "--dry-run"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "volar sweep: 6 points; model {}, mass none, run {}\n\
             volar sweep: 2 geometries from Sref\n",
            Path::new("sub.avl").display(),
            Path::new("sub.run").display()
        )
    );
    let out = volar(&dir, &["s.toml", "--dry-run", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (v["geometries"].clone(), v["design_sets"].clone()),
        (2.into(), 1.into())
    );
    // Design variables (testdes): Des1 x Des2 settings, alpha left out.
    std::fs::copy(runs_dir().join("testdes.avl"), dir.join("testdes.avl")).unwrap();
    std::fs::write(
        dir.join("d.toml"),
        "[sweep]\nmodel = \"testdes.avl\"\ncase = 1\n\n\
         [[parameter]]\npath = \"Des1\"\nvalues = [0, 1]\n\n\
         [[parameter]]\npath = \"Des2\"\nvalues = [0, 1, 2]\n\n\
         [[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n",
    )
    .unwrap();
    let out = volar(&dir, &["d.toml", "--dry-run"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "volar sweep: 12 points; model {}, mass none, run none\n\
             volar sweep: 6 design sets from Des1, Des2\n",
            Path::new("testdes.avl").display()
        )
    );
    let out = volar(&dir, &["d.toml", "--dry-run", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (v["geometries"].clone(), v["design_sets"].clone()),
        (1.into(), 6.into())
    );
    // A model that does not parse: no counts (the run reports it).
    std::fs::write(dir.join("sub.avl"), "not an avl file\n").unwrap();
    let out = volar(&dir, &["s.toml", "--dry-run", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (v["geometries"].clone(), v["design_sets"].clone()),
        (serde_json::Value::Null, serde_json::Value::Null)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2593: the dry run shows the derived values as the CSV's first columns,
/// and counts the geometries they make, also when they follow a run-case
/// parameter.
#[test]
fn dry_run_shows_the_derived_values() {
    let dir = folder(
        "[sweep]\nmodel = \"sub.avl\"\ncase = 1\n\n\
         [[parameter]]\npath = \"alpha\"\nvalues = [-2, 0, 2]\n\n\
         [[derived]]\npath = \"Sref\"\nexpr = \"0.3 + alpha * alpha\"\n\n\
         [[derived]]\npath = \"Bref\"\nexpr = \"4 - alpha / 3\"\n\n\
         [output]\ncolumns = [\"CL\"]\n",
    );
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    let run = volar(&dir, &["s.toml"]);
    assert_eq!(run.status.code(), Some(0));
    let first = |csv: &str, n: usize| -> String {
        csv.lines()
            .map(|l| l.split(',').take(n).collect::<Vec<_>>().join(",") + "\n")
            .collect()
    };
    let csv = text(run.stdout);
    assert!(csv.starts_with("alpha,Sref,Bref,CL,error\n"), "{csv}");
    let out = volar(&dir, &["s.toml", "--dry-run"]);
    assert_eq!(text(out.stdout), first(&csv, 3));
    let files = format!(
        "volar sweep: 3 points; model {}, mass none, run {}\n",
        Path::new("sub.avl").display(),
        Path::new("sub.run").display()
    );
    // Sref is the same at -2 and 2, Bref is not.
    assert_eq!(
        text(out.stderr),
        format!("{files}volar sweep: 3 geometries from Sref, Bref\n")
    );
    let json = |args: &[&str]| -> serde_json::Value {
        serde_json::from_slice(&volar(&dir, args).stdout).unwrap()
    };
    let v = json(&["s.toml", "--dry-run", "--json"]);
    assert_eq!(v["parameters"], serde_json::json!(["alpha"]));
    assert_eq!(v["geometries"], 3);
    assert_eq!(
        v["derived"],
        serde_json::json!({
            "paths": ["Sref", "Bref"],
            "points": [[4.3, 4.0 + 2.0 / 3.0], [0.3, 4.0], [4.3, 4.0 - 2.0 / 3.0]]
        })
    );
    // Sref alone: two geometries; the editor's preview counts the same.
    let s = std::fs::read_to_string(dir.join("s.toml")).unwrap();
    let one = s.replace(
        "[[derived]]\npath = \"Bref\"\nexpr = \"4 - alpha / 3\"\n",
        "",
    );
    assert_ne!(one, s);
    std::fs::write(dir.join("one.toml"), &one).unwrap();
    let v = json(&["one.toml", "--dry-run", "--json"]);
    assert_eq!(v["geometries"], 2);
    let preview = volar_lsp::sweep::sweep_points_at(&one, Some(&dir.join("one.toml")));
    assert_eq!(preview["geometries"], 2);
    // T2594: and shows the same values.
    assert_eq!(preview["derived"], v["derived"]);
    assert_eq!(v["derived"]["points"].as_array().unwrap().len(), 3);
    // No derived table, no key.
    let plain = one.replace(
        "[[derived]]\npath = \"Sref\"\nexpr = \"0.3 + alpha * alpha\"\n",
        "",
    );
    assert!(!plain.contains("derived"));
    std::fs::write(dir.join("plain.toml"), plain).unwrap();
    let v = json(&["plain.toml", "--dry-run", "--json"]);
    assert!(v.get("derived").is_none());
    assert_eq!(v["geometries"], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1769: `--dry-run --json` prints the dry run as one JSON object.
#[test]
fn dry_run_as_json() {
    let dir = folder(&sweep_text());
    let out = volar(&dir, &["s.toml", "--dry-run", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v,
        serde_json::json!({
            "parameters": ["alpha", "rudder"],
            "points": [[-2.0, 0.0], [-2.0, 3.0], [0.0, 0.0], [0.0, 3.0], [4.0, 0.0], [4.0, 3.0]],
            "model": Path::new("sub.avl").display().to_string(),
            "mass": null,
            "run": Path::new("sub.run").display().to_string(),
            "geometries": 1,
            "design_sets": 1,
            // T2231: always there.
            "mach_warnings": [],
            // T2354: always there.
            "dropped_trims": [],
            // T3089: as `volar check --json` gives it.
            "uses": {
                "model": Path::new("sub.avl").display().to_string(),
                "mass": null,
                "run": Path::new("sub.run").display().to_string(),
                "case": 1,
                "load_factor": null,
                "polars": null,
                "mode_system": {
                    "approximate": false, "rate_terms": false, "lag": null, "lag_pairs": [],
                },
            },
        })
    );
    // --json goes with --summary or --dry-run only.
    assert_eq!(volar(&dir, &["s.toml", "--json"]).status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1932: `--dry-run --json` names the first derived expression that
/// divides by zero at a point (`derived_error`), as the run refuses it;
/// no key when none does. T1933: the text dry run refuses it.
#[test]
fn dry_run_json_names_a_division_by_zero() {
    let text = format!(
        "{}\n[[derived]]\npath = \"Cref\"\nexpr = \"1 / alpha\"\n",
        sweep_text()
    );
    let line = text.lines().count() - 2;
    let dir = folder(&text);
    let out = volar(&dir, &["s.toml", "--dry-run", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["derived_error"],
        serde_json::json!({"line": line, "message": "`expr` of `Cref` divides by zero"})
    );
    // The run refuses it with that line and message.
    let run = volar(&dir, &["s.toml"]);
    assert_eq!(run.status.code(), Some(1));
    let stderr = String::from_utf8(run.stderr).unwrap();
    assert!(
        stderr.contains(&format!("line {line}: `expr` of `Cref` divides by zero")),
        "{stderr}"
    );
    // T1933: the text dry run refuses it as the run does.
    let dry = volar(&dir, &["s.toml", "--dry-run"]);
    assert_eq!(dry.status.code(), Some(1));
    assert!(dry.stdout.is_empty());
    assert_eq!(
        String::from_utf8(dry.stderr).unwrap(),
        format!("volar sweep: line {line}: `expr` of `Cref` divides by zero\n")
    );
    std::fs::write(
        dir.join("s.toml"),
        text.replace("1 / alpha", "1 / (alpha + 10)"),
    )
    .unwrap();
    let out = volar(&dir, &["s.toml", "--dry-run", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v.get("derived_error").is_none(), "{v}");
    let dry = volar(&dir, &["s.toml", "--dry-run"]);
    assert_eq!(dry.status.code(), Some(0));
    assert!(
        String::from_utf8(dry.stdout)
            .unwrap()
            .starts_with("alpha,rudder,Cref\n")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1936: the run refuses a dividing derived expression before the model
/// is used: a wrong model-path parameter in the same file does not come
/// first, the same message as `--dry-run` gives, which tells the other too
/// (T3251).
#[test]
fn the_run_refuses_a_division_by_zero_first() {
    let text = format!(
        "{}\n[[parameter]]\npath = \"WING.nope\"\nvalues = [1]\n\n[[derived]]\npath = \"Cref\"\nexpr = \"1 / alpha\"\n",
        sweep_text()
    );
    let line = text.lines().count() - 2;
    let dir = folder(&text);
    let first = format!("volar sweep: line {line}: `expr` of `Cref` divides by zero\n");
    let both = format!(
        "{first}volar sweep: line {}: `WING.nope` names no header value (Mach, Sref, Cref, Bref, \
         Xref, Yref, Zref, Zsym, CDp), SURFACE or BODY\n",
        line - 4
    );
    for (args, want) in [(&["s.toml"][..], first), (&["s.toml", "--dry-run"], both)] {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(String::from_utf8(out.stderr).unwrap(), want, "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1898: a column's `NaN` cells on solved rows (a mode not found) are
/// counted: `missing` in the JSON (left out when 0) and `; N rows NaN` on
/// the text line; failed rows are not counted there.
#[test]
fn summary_counts_nan_cells() {
    let dir = folder(&sweep_text());
    std::fs::write(
        dir.join("f.csv"),
        "alpha,CL,spiral.re,error\n0,0.5,NaN,\n2,0.7,-0.1,\n4,,,singular\n6,0.9,NaN,\n",
    )
    .unwrap();
    let out = volar(&dir, &["--summary", "f.csv"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "volar sweep: 4 points: 3 solved, 1 failed\n\
         \x20 failed rows: 3\n\
         \x20 CL         0.5 (row 1) to 0.9 (row 4)\n\
         \x20 spiral.re  -0.1 (row 2) to -0.1 (row 2); 2 rows NaN\n"
    );
    let out = volar(&dir, &["--summary", "f.csv", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["columns"][0].get("missing").is_none());
    assert_eq!(v["columns"][1]["missing"], 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1915: `--summary` names how many rows of an `sp_level` column are at
/// each level (levels with no rows left out), and `--json` gives
/// `level_counts` on that column only. T1985: the least and greatest
/// level say their meaning; the JSON keeps the numbers.
#[test]
fn summary_counts_sp_levels() {
    let dir = folder(&sweep_text());
    std::fs::write(
        dir.join("f.csv"),
        "alpha,CL,sp_level,error\n0,0.5,1,\n2,0.7,1,\n4,,,singular\n6,0.9,4,\n8,1.1,NaN,\n",
    )
    .unwrap();
    let out = volar(&dir, &["--summary", "f.csv"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "volar sweep: 5 points: 4 solved, 1 failed\n\
         \x20 failed rows: 3\n\
         \x20 CL        0.5 (row 1) to 1.1 (row 5)\n\
         \x20 sp_level  1 (satisfactory) (row 1) to 4 (worse than Level 3) (row 4); 1 row NaN; 2 at level 1, 1 worse\n"
    );
    let out = volar(&dir, &["--summary", "f.csv", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["columns"][0].get("level_counts").is_none());
    assert_eq!(v["columns"][1]["least"], serde_json::json!([1.0, 1]));
    assert_eq!(v["columns"][1]["greatest"], serde_json::json!([4.0, 4]));
    assert_eq!(
        v["columns"][1]["level_counts"],
        serde_json::json!([2, 0, 0, 1])
    );
    // T2733: the Dutch roll's level column too.
    std::fs::write(
        dir.join("f.csv"),
        "alpha,dutch_roll_level,dutch_roll.phi_beta,error\n0,2,1,\n2,3,2,\n",
    )
    .unwrap();
    let out = volar(&dir, &["--summary", "f.csv"]);
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "volar sweep: 2 points: 2 solved, 0 failed\n\
         \x20 dutch_roll_level     2 (acceptable) (row 1) to 3 (controllable) (row 2); 1 at level 2, 1 at level 3\n\
         \x20 dutch_roll.phi_beta  1 (row 1) to 2 (row 2)\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1784: `--summary` of a CSV with more than ten failed rows names the
/// first ten and how many more.
#[test]
fn summary_names_at_most_ten_failed_rows() {
    let dir = folder(&sweep_text());
    let mut csv = String::from("alpha,CL,error\n0,0.5,\n");
    for k in 0..12 {
        csv.push_str(&format!("{k},,singular\n"));
    }
    std::fs::write(dir.join("f.csv"), csv).unwrap();
    let out = volar(&dir, &["--summary", "f.csv"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "volar sweep: 13 points: 1 solved, 12 failed\n\
         \x20 failed rows: 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 and 2 more\n\
         \x20 CL  0.5 (row 1) to 0.5 (row 1)\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1785: `--summary CSV --failed` prints the header and the failed rows'
/// lines as they are in the file (CRLF line ends kept); refused without
/// --summary and with --json.
#[test]
fn failed_prints_the_failed_lines() {
    let dir = folder(&sweep_text());
    let csv = "alpha,CL,error\r\n0,0.5,\r\n1,,singular\r\n2,0.7,\r\n3,,no \"trim\"\r\n";
    std::fs::write(dir.join("f.csv"), csv).unwrap();
    let out = volar(&dir, &["--summary", "f.csv", "--failed"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "alpha,CL,error\r\n1,,singular\r\n3,,no \"trim\"\r\n"
    );
    // No failed row: the header only (without a final line end, as written).
    std::fs::write(dir.join("ok.csv"), "alpha,CL,error\n0,0.5,").unwrap();
    let out = volar(&dir, &["--summary", "ok.csv", "--failed"]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "alpha,CL,error\n");
    // A file that is not a sweep CSV: the --summary message.
    std::fs::write(dir.join("bad.csv"), "nothing\n").unwrap();
    let plain = volar(&dir, &["--summary", "bad.csv"]);
    let out = volar(&dir, &["--summary", "bad.csv", "--failed"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr, plain.stderr);
    for args in [
        &["s.toml", "--failed"][..],
        &["--summary", "f.csv", "--failed", "--json"],
    ] {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2601: `--summary CSV --best COLUMN` prints the header and the best
/// row's line as it is in the file, one per value of `--per`'s parameter.
#[test]
fn best_prints_the_best_lines() {
    let dir = folder(&sweep_text());
    let csv =
        "flap,target(CL),CD,error\r\n0,1,0.50,\r\n0,2,3e-1,\r\n5,1,0.40,\r\n5,2,,singular\r\n";
    std::fs::write(dir.join("b.csv"), csv).unwrap();
    let line = |k: usize| csv.split_inclusive('\n').nth(k).unwrap();
    for (args, rows) in [
        (&["--best", "CD"][..], &[2][..]),
        (&["--best", "CD", "--greatest"], &[1]),
        (&["--best=CD", "--per=CL"], &[3, 2]),
        (&["--best=CD", "--per=flap", "--greatest"], &[1, 3]),
    ] {
        let out = volar(&dir, &[&["--summary", "b.csv"], args].concat());
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(out.stderr.is_empty());
        let want: String = std::iter::once(&0).chain(rows).map(|&k| line(k)).collect();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), want, "{args:?}");
    }
    std::fs::write(dir.join("bad.csv"), "nothing\n").unwrap();
    let plain = volar(&dir, &["--summary", "bad.csv"]);
    for (args, code, want) in [
        (
            &["--summary", "b.csv", "--best", "CL"][..],
            1,
            "volar sweep: b.csv: `CL` is not an output column (CD)\n",
        ),
        (
            &["--summary", "b.csv", "--best", "CDtot"],
            1,
            "volar sweep: b.csv: `CDtot` is not an output column (CD); did you mean `CD`?\n",
        ),
        (
            &["--summary", "b.csv", "--first", "cd=0.1"],
            1,
            "volar sweep: b.csv: `cd` is not an output column (CD); did you mean `CD`?\n",
        ),
        (
            &["--summary", "b.csv", "--best=CD", "--per=CD"],
            1,
            "volar sweep: b.csv: `CD` is not a parameter column (flap, target(CL))\n",
        ),
        (
            &["--summary", "bad.csv", "--best=CD"],
            1,
            std::str::from_utf8(&plain.stderr).unwrap(),
        ),
    ] {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(out.stdout.is_empty());
        assert_eq!(String::from_utf8_lossy(&out.stderr), want);
    }
    for args in [
        &["s.toml", "--best=CD"][..],
        &["--summary=b.csv", "--greatest"],
        &["--summary=b.csv", "--per=flap"],
        &["--summary=b.csv", "--best=CD", "--failed"],
    ] {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3811: `--where` answers as a CSV of the rows that fit alone would, but
/// for the rows' numbers, which stay the file's.
#[test]
fn where_answers_as_a_csv_of_its_rows() {
    use serde_json::{Value, json};
    let dir = folder(&sweep_text());
    // Three Mach numbers by five angles, in an order that mixes them.
    let mut csv = "Mach,alpha,CL,CD,error\n".to_string();
    let mut machs = Vec::new();
    for alpha in [-2.0, 0.0, 2.0, 4.0, 6.0] {
        for mach in [0.6, 0.0, 0.3] {
            let cl = (0.1 * alpha + 0.02) / f64::sqrt(1.0 - mach * mach);
            let cd = 0.02 + 0.05 * (cl - mach) * (cl - mach);
            csv += &match (mach == 0.0, alpha == 4.0) {
                (true, true) => format!("{mach},{alpha},,,no trim\n"),
                _ => format!("{mach},{alpha},{cl},{cd},\n"),
            };
            machs.push((mach, alpha, cl));
        }
    }
    std::fs::write(dir.join("all.csv"), &csv).unwrap();
    // A number of a row in the part's answer as the file's.
    fn renumbered(v: &mut Value, rows: &[usize], own: bool) {
        match v {
            Value::Number(n) if own => *v = json!(rows[n.as_u64().unwrap() as usize - 1]),
            Value::Array(a) => a.iter_mut().for_each(|v| renumbered(v, rows, own)),
            Value::Object(o) => {
                for (key, v) in o {
                    if let ("least" | "greatest", Some(pair)) = (key.as_str(), v.as_array_mut()) {
                        renumbered(&mut pair[1], rows, true);
                    } else if key == "why" && v.is_string() {
                        *v = json!(in_words(v.as_str().unwrap(), rows));
                    } else {
                        let own =
                            ["row", "beside", "before", "failed_rows"].contains(&key.as_str());
                        renumbered(v, rows, own);
                    }
                }
            }
            _ => {}
        }
    }
    fn in_words(text: &str, rows: &[usize]) -> String {
        let mut out = String::new();
        for (k, part) in text.split("row ").enumerate() {
            if k == 0 {
                out += part;
                continue;
            }
            let digits = part.chars().take_while(char::is_ascii_digit).count();
            let n: usize = part[..digits].parse().unwrap();
            out += &format!("row {}{}", rows[n - 1], &part[digits..]);
        }
        out
    }
    let wheres = [
        (&["Mach = 0.3"][..], 5),
        (&["Mach=0"], 5),
        (&["Mach > 0.1", "alpha >= 0"], 8),
        (&["CL<0.5", "row>2"], 8),
    ];
    let mut answered = 0;
    for (conditions, count) in wheres {
        let fits = |k: usize| {
            let (mach, alpha, cl) = machs[k];
            let failed = mach == 0.0 && alpha == 4.0;
            match conditions[0] {
                "Mach = 0.3" => mach == 0.3,
                "Mach=0" => mach == 0.0,
                "Mach > 0.1" => mach > 0.1 && alpha >= 0.0,
                _ => cl < 0.5 && !failed && k + 1 > 2,
            }
        };
        let rows: Vec<usize> = (0..15).filter(|&k| fits(k)).map(|k| k + 1).collect();
        assert_eq!(rows.len(), count, "{conditions:?}");
        let part: String = csv
            .split_inclusive('\n')
            .enumerate()
            .filter(|(k, _)| *k == 0 || rows.contains(k))
            .map(|(_, l)| l)
            .collect();
        std::fs::write(dir.join("part.csv"), part).unwrap();
        for args in [
            &[][..],
            &["--failed"],
            &["--best=CD"],
            &["--best=CL", "--greatest", "--per=alpha"],
            &["--best=CD", "--per=Mach", "--between"],
            &["--best=CL", "--per=Mach", "--between"],
            &["--best=CD", "--between"],
            &["--first=CL=0.2"],
            &["--first=CL=0.2", "--between"],
            &["--first=CL=0.2", "--between", "--per=Mach"],
            &["--first=CL=0.5"],
        ] {
            for json in [&[][..], &["--json"]] {
                if !json.is_empty() && args == ["--failed"] {
                    continue;
                }
                let of = |csv: &str, conditions: &[&str]| {
                    let conditions = conditions.iter().flat_map(|c| ["--where", c]);
                    let all: Vec<&str> = (["--summary", csv].into_iter())
                        .chain(conditions)
                        .chain(args.iter().copied())
                        .chain(json.iter().copied())
                        .collect();
                    let out = volar(&dir, &all);
                    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
                    (out.status.code(), text(out.stdout), text(out.stderr))
                };
                let kept = of("all.csv", conditions);
                let mut alone = of("part.csv", &[]);
                alone.2 = in_words(&alone.2, &rows).replace("part.csv", "all.csv");
                if json.is_empty() {
                    if args.is_empty() {
                        alone.1 = in_words(&alone.1.replace("rows: ", "row "), &rows);
                        alone.1 = alone.1.replace(
                            &format!(": {count} points"),
                            &format!(": {count} of 15 points"),
                        );
                        alone.1 = alone.1.replace("failed row ", "failed rows: ");
                    }
                } else if alone.0 == Some(0) {
                    let mut v: Value = serde_json::from_str(&alone.1).unwrap();
                    renumbered(&mut v, &rows, false);
                    let kept: Value = serde_json::from_str(&kept.1).unwrap();
                    assert_eq!(kept, v, "{conditions:?} {args:?}");
                    alone.1 = String::new();
                }
                let own = if json.is_empty() || alone.0 != Some(0) {
                    kept.1
                } else {
                    String::new()
                };
                assert_eq!((kept.0, own, kept.2), alone, "{conditions:?} {args:?}");
                answered += usize::from(kept.0 == Some(0));
            }
        }
    }
    assert_eq!(answered, 74); // The others are refused, both in the same words.
    let said = |args: &[&str]| {
        let out = volar(&dir, args);
        assert!(out.stdout.is_empty(), "{args:?}");
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    };
    let none = said(&["--summary=all.csv", "--where=Mach=0.5", "--best=CD"]);
    let want = "volar sweep: all.csv: no row has `Mach = 0.5` (it goes from 0 to 0.6)\n";
    assert_eq!(none, (Some(1), want.to_string()));
    let (code, unknown) = said(&["--summary=all.csv", "--where=mach=0.6"]);
    assert_eq!(code, Some(1));
    assert!(unknown.ends_with("(Mach, alpha, CL, CD, row); did you mean `Mach`?\n"));
    let (code, shape) = said(&["--summary=all.csv", "--where=Mach"]);
    assert_eq!(code, Some(2));
    assert!(shape.contains("one of < <= = >= > and a number"), "{shape}");
    assert_eq!(said(&["s.toml", "--where=Mach=0.6"]).0, Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2689: `--summary CSV --first COLUMN=VALUE` prints the header and the
/// first line that reaches the value as it is in the file, names the
/// parameter values that never do, and fails when none does.
#[test]
fn first_prints_the_line_that_reaches_a_value() {
    let dir = folder(&sweep_text());
    let csv = "flap,target(CL),past_mcr,error\r\n0,1,4.0,\r\n0,2,0e0,\r\n5,1,8,\r\n5,2,3,\r\n\
               7,1,2,\r\n9,1,,singular\r\n";
    std::fs::write(dir.join("b.csv"), csv).unwrap();
    let line = |k: usize| csv.split_inclusive('\n').nth(k).unwrap();
    let notes = "volar sweep: note: `past_mcr` never reaches 0 at flap = 5 (it goes from 3 to 8)\n\
                 volar sweep: note: `past_mcr` never reaches 0 at flap = 7 (it stays 2)\n\
                 volar sweep: note: `past_mcr` never reaches 0 at flap = 9 (no solved row has a value)\n";
    let at_two = "volar sweep: note: `past_mcr` never reaches 3.5 at target(CL) = 2 \
                  (it goes from 0 to 3)\n";
    for (args, rows, err) in [
        (&["--first", "past_mcr=0"][..], &[2][..], ""),
        (&["--first= past_mcr = 5 "], &[3], ""),
        (&["--first=past_mcr=0", "--per=flap"], &[2], notes),
        (&["--first=past_mcr=3.5", "--per=CL"], &[5], at_two),
    ] {
        let out = volar(&dir, &[&["--summary", "b.csv"], args].concat());
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), err, "{args:?}");
        let want: String = std::iter::once(&0).chain(rows).map(|&k| line(k)).collect();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), want, "{args:?}");
    }
    for (args, code, want) in [
        (
            &["--first=past_mcr=-1"][..],
            1,
            "volar sweep: b.csv: `past_mcr` never reaches -1 (it goes from 0 to 8)\n",
        ),
        (
            &["--first=past_mcr=-1", "--json"],
            1,
            "volar sweep: b.csv: `past_mcr` never reaches -1 (it goes from 0 to 8)\n",
        ),
        (
            &["--first=CL=0"],
            1,
            "volar sweep: b.csv: `CL` is not an output column (past_mcr)\n",
        ),
        (
            &["--first=past_mcr=0", "--per=past_mcr"],
            1,
            "volar sweep: b.csv: `past_mcr` is not a parameter column (flap, target(CL))\n",
        ),
        (
            &["--first=past_mcr"],
            2,
            "error: invalid value 'past_mcr' for '--first <COLUMN=VALUE>': \
             expected COLUMN=VALUE, such as past_mcr=0\n",
        ),
        (
            &["--first==0"],
            2,
            "error: invalid value '=0' for '--first <COLUMN=VALUE>': \
             expected COLUMN=VALUE, such as past_mcr=0\n",
        ),
        (
            &["--first=past_mcr=inf"],
            2,
            "error: invalid value 'past_mcr=inf' for '--first <COLUMN=VALUE>': \
             `inf` is not a finite number\n",
        ),
        (&["--first=past_mcr=0", "--best=past_mcr"], 2, "error: "),
        (&["--first=past_mcr=0", "--greatest"], 2, "error: "),
        (&["--first=past_mcr=0", "--failed"], 2, "error: "),
        (&["--per=flap"], 2, "error: "),
    ] {
        let out = volar(&dir, &[&["--summary", "b.csv"], args].concat());
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.starts_with(want), "{args:?}: {err}");
        assert!(code == 2 || err == want, "{args:?}: {err}");
    }
    let out = volar(&dir, &["s.toml", "--first=CL=0"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2692: `--first COLUMN=VALUE --between` prints the varying parameter's
/// value on the straight line from the row before, one line for each `--per`
/// value; the notes stay, and two varying parameters are refused.
#[test]
fn first_between_prints_the_parameter_there() {
    let dir = folder(&sweep_text());
    let csv = "flap,target(CL),CD,error\r\n0,1,4,\r\n0,2,0,\r\n5,1,8,\r\n5,1.5,,no trim\r\n5,2,3,\r\n7,1,2,\r\n";
    std::fs::write(dir.join("b.csv"), csv).unwrap();
    std::fs::write(
        dir.join("one.csv"),
        "alpha,CL,error\n-2,0.25,\n0,0.5,\n4,1.5,\n",
    )
    .unwrap();
    let stays = "volar sweep: note: `CD` never reaches 3.5 at flap = 7 (it stays 2)\n";
    let two = "volar sweep: b.csv: flap, target(CL) vary together: a value between two rows needs \
               one varying parameter (--per takes one)\n";
    let both = "volar sweep: b.csv: no parameter varies, so there is nothing between two rows\n";
    for (args, code, want, err) in [
        (&["one.csv", "--first=CL=1"][..], 0, "alpha,CL\n2,1\n", ""),
        (
            &["one.csv", "--first=CL=0.375"],
            0,
            "alpha,CL\n-1,0.375\n",
            "",
        ),
        // A row with the value itself.
        (&["one.csv", "--first=CL=0.5"], 0, "alpha,CL\n0,0.5\n", ""),
        (
            &["b.csv", "--first=CD=3.5", "--per=flap"],
            0,
            "flap,target(CL),CD\n0,1.125,3.5\n5,1.9,3.5\n",
            stays,
        ),
        (&["b.csv", "--first=CD=3.5"], 1, "", two),
        (
            &["one.csv", "--first=CL=2"],
            1,
            "",
            "volar sweep: one.csv: `CL` never reaches 2 (it goes from 0.25 to 1.5)\n",
        ),
        (&["one.csv"], 2, "", "error: "),
    ] {
        let out = volar(&dir, &[&["--between", "--summary"], args].concat());
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), want, "{args:?}");
        let e = String::from_utf8_lossy(&out.stderr);
        assert!(
            e.starts_with(err) && (code == 2 || e == err),
            "{args:?}: {e}"
        );
    }
    // Every group one row: nothing varies besides `--per`.
    std::fs::write(dir.join("b.csv"), "a,CD,error\n1,4,\n2,3,\n").unwrap();
    let args = ["--summary", "b.csv", "--first=CD=4", "--per=a", "--between"];
    let out = volar(&dir, &args);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stderr), both);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3283: `--best COLUMN --between` prints the top of the parabola through the
/// best row and the two beside it, one line for each `--per` value; a row
/// without one is printed itself with a note.
#[test]
fn best_between_prints_the_top_of_the_parabola() {
    let dir = folder(&sweep_text());
    // CD = 1 + (CL - 0.5)^2 at flap 0 (from uneven steps, out of order), an end
    // at flap 5, a failed row beside the best at 7 and a flat top at 9.
    let csv = "flap,target(CL),CD,error\r\n\
               0,1,1.25,\r\n0,0,1.25,\r\n0,0.25,1.0625,\r\n0,2,3.25,\r\n\
               5,1,4,\r\n5,2,3,\r\n5,3,2,\r\n\
               7,1,4,\r\n7,2,1,\r\n7,3,,no trim\r\n7,4,5,\r\n\
               9,1,2,\r\n9,2,2,\r\n9,3,2,\r\n9,0,2.5,\r\n";
    std::fs::write(dir.join("b.csv"), csv).unwrap();
    std::fs::write(
        dir.join("one.csv"),
        "alpha,CL,error\n-2,0.25,\n0,0.5,\n4,1.5,\n",
    )
    .unwrap();
    let end = "volar sweep: note: `CD` is least in row 7, at an end of `target(CL)`: a wider range \
               may have a lower value\n";
    let greatest = "volar sweep: note: `CL` is greatest in row 3, at an end of `alpha`: a wider range \
                    may have a greater value\n";
    let gap = "volar sweep: note: row 9 or a row beside it has no finite `CD`\n";
    let last = "volar sweep: note: `CD` is least in row 12, at an end of `target(CL)`: a wider range \
                may have a lower value\n";
    let flat = "volar sweep: note: the rows on both sides of row 2 have the same `CD`\n";
    let two = "volar sweep: b.csv: flap, target(CL) vary together: a value between two rows needs \
               one varying parameter (--per takes one)\n";
    std::fs::write(
        dir.join("level.csv"),
        "x,CL,error\n4,2,\n2,2,\n1,2,\n3,2,\n0,2,\n",
    )
    .unwrap();
    let table = csv.replace("9,1,2,\r\n9,2,2,", "9,2,2,\r\n9,1,2,");
    std::fs::write(dir.join("c.csv"), table).unwrap();
    let per = "flap,target(CL),CD\n0,0.5,1\n5,3,2\n7,2,1\n9,";
    for (args, code, want, err) in [
        (
            &["b.csv", "--best=CD", "--per=flap"][..],
            0,
            // Row 12 (CL 1) has CL 0 with 2.5 and CL 2 with 2 beside it: half way to the latter.
            format!("{per}1.5,1.9375\n"),
            format!("{end}{gap}"),
        ),
        (
            &["c.csv", "--best=CD", "--per=flap"],
            0,
            // Row 12 is CL 2 now, between two of the same value.
            format!("{per}2,2\n"),
            format!("{end}{gap}{}", flat.replace("row 2", "row 12")),
        ),
        (
            &["level.csv", "--best=CL"],
            0,
            "x,CL\n4,2\n".into(),
            last.replace("`CD`", "`CL`")
                .replace("row 12", "row 1")
                .replace("target(CL)", "x"),
        ),
        (
            &["one.csv", "--best=CL", "--greatest"],
            0,
            "alpha,CL\n4,1.5\n".into(),
            greatest.into(),
        ),
        (&["b.csv", "--best=CD"], 1, String::new(), two.into()),
    ] {
        let out = volar(&dir, &[&["--between", "--summary"], args].concat());
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), want, "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), err, "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3283: what docs/sweep.md says of `--best e --greatest --between` on b737:
/// the coarser the sweep, the further from the angle that a fine one gives.
#[test]
fn a_parabola_is_as_good_as_the_step() {
    let dir = folder(&sweep_text());
    let runs = volar_testdata::runs_dir();
    for e in std::fs::read_dir(&runs).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        if name.starts_with("b737") || name.ends_with(".dat") {
            std::fs::copy(runs.join(&name), dir.join(&name)).unwrap();
        }
    }
    let page = volar_testdata::doc_text("docs/sweep.md").replace('\n', " ");
    let at = |start: f64, stop: f64, step: f64| -> f64 {
        let text = format!(
            "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"alpha\"\nstart = {start}\n\
             stop = {stop}\nstep = {step}\n\n[output]\ncolumns = [\"e\"]\n"
        );
        std::fs::write(dir.join("e.toml"), text).unwrap();
        let out = volar(&dir, &["e.toml", "-o", "e.csv", "--force", "--no-summary"]);
        assert!(out.status.success(), "{out:?}");
        let args = ["--summary", "e.csv", "--best=e", "--greatest", "--between"];
        let out = volar(&dir, &args);
        let text = String::from_utf8(out.stdout).unwrap();
        let row = text.lines().nth(1).unwrap();
        row.split_once(',').unwrap().0.parse().unwrap()
    };
    let (coarse, half, fine) = (at(-2.0, 10.0, 2.0), at(0.0, 4.0, 0.5), at(1.5, 2.5, 0.1));
    let said = format!(
        "gives {coarse:.2} degrees with steps of 2, {half:.2} with steps of 0.5 and {fine:.2} with steps of 0.1"
    );
    assert!(page.contains(&said), "{said}");
    let truth = at(1.98, 1.995, 0.002);
    assert!((fine - truth).abs() < 0.005, "{fine} {truth}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1787: `--rerun-failed CSV` solves the failed rows again and writes the
/// whole table: for the sweepfile sweep, a CSV whose rows 2 and 5 failed
/// becomes the fresh sweep's CSV byte for byte (also through the csv key
/// with --force); a CSV that is not this sweep's is refused.
#[test]
fn rerun_failed_completes_the_csv() {
    let dir = folder(&sweep_text());
    let fresh = volar(&dir, &["s.toml"]);
    assert_eq!(fresh.status.code(), Some(0));
    let fresh = String::from_utf8(fresh.stdout).unwrap();
    let lines: Vec<&str> = fresh.lines().collect();
    let width = lines[0].split(',').count();
    let failed = |line: &str| {
        let cells: Vec<&str> = line.split(',').collect();
        format!(
            "{},{},{}singular, said the test",
            cells[0],
            cells[1],
            ",".repeat(width - 3)
        )
    };
    let mut broken: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    broken[2] = failed(lines[2]);
    broken[5] = failed(lines[5]);
    let broken = broken.join("\n") + "\n";
    std::fs::write(dir.join("f.csv"), &broken).unwrap();
    let summary = volar(&dir, &["--summary", "f.csv"]);
    assert!(
        String::from_utf8(summary.stdout)
            .unwrap()
            .starts_with("volar sweep: 6 points: 4 solved, 2 failed\n  failed rows: 2, 5\n")
    );
    let out = volar(&dir, &["s.toml", "--rerun-failed", "f.csv"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), fresh);
    // T1790: the rerun's counts, then the summary of the merged table.
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.starts_with(&format!(
            "volar sweep: 2 failed points run again: 2 solved, 0 still failed\n{SUMMARY}"
        )),
        "{err}"
    );
    // One failed row: "point", singular.
    let mut one: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    one[3] = failed(lines[3]);
    std::fs::write(dir.join("one.csv"), one.join("\n") + "\n").unwrap();
    let out = volar(&dir, &["s.toml", "--rerun-failed", "one.csv"]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), fresh);
    assert_eq!(
        String::from_utf8(out.stderr).unwrap().lines().next(),
        Some("volar sweep: 1 failed point run again: 1 solved, 0 still failed")
    );
    // CRLF line ends stay; a CSV without failed rows comes back unchanged.
    std::fs::write(dir.join("crlf.csv"), broken.replace('\n', "\r\n")).unwrap();
    let out = volar(
        &dir,
        &["s.toml", "--rerun-failed", "crlf.csv", "--no-summary"],
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        fresh.replace('\n', "\r\n")
    );
    std::fs::write(dir.join("ok.csv"), &fresh).unwrap();
    let out = volar(
        &dir,
        &["s.toml", "--rerun-failed", "ok.csv", "--no-summary"],
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), fresh);
    // In place, through the csv key.
    let keyed = folder(&sweep_text().replace("[output]\n", "[output]\ncsv = \"f.csv\"\n"));
    std::fs::write(keyed.join("f.csv"), &broken).unwrap();
    let out = volar(&keyed, &["s.toml", "--rerun-failed", "f.csv"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: f.csv exists; add --force to replace it\n"
    );
    let out = volar(&keyed, &["s.toml", "--rerun-failed", "f.csv", "--force"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(keyed.join("f.csv")).unwrap(), fresh);
    // Refusals.
    let refused = |name: &str, text: &str| {
        std::fs::write(dir.join(name), text).unwrap();
        let out = volar(&dir, &["s.toml", "--rerun-failed", name]);
        assert_eq!(out.status.code(), Some(1), "{name}");
        assert!(out.stdout.is_empty());
        String::from_utf8(out.stderr).unwrap()
    };
    let renamed = broken.replacen("rudder", "elevator", 1);
    assert_eq!(
        refused("names.csv", &renamed),
        "volar sweep: names.csv: its parameter columns (alpha, elevator) are not the sweep file's (alpha, rudder)\n"
    );
    let short: String = broken.lines().take(4).map(|l| format!("{l}\n")).collect();
    assert_eq!(
        refused("short.csv", &short),
        "volar sweep: short.csv: 3 rows, but the sweep file has 6 points\n"
    );
    let moved = broken.replacen("\n0,", "\n0.5,", 1);
    assert_ne!(moved, broken);
    assert!(refused("moved.csv", &moved).starts_with("volar sweep: moved.csv: row "));
    let out = volar(&dir, &["s.toml", "--rerun-failed", "f.csv", "--dry-run"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&keyed);
}

/// T1790: rerun rows that fail again are counted as still failed.
#[test]
fn rerun_counts_rows_that_fail_again() {
    let sweep = sweep_text().replace(
        "[[parameter]]\npath = \"rudder\"",
        "[[parameter]]\npath = \"Mach\"\nvalues = [0, 1.5]\n\n[[parameter]]\npath = \"rudder\"",
    );
    let dir = folder(&sweep);
    let out = volar(&dir, &["s.toml", "--output", "f.csv"]);
    assert_eq!(out.status.code(), Some(0));
    let written = std::fs::read_to_string(dir.join("f.csv")).unwrap();
    let out = volar(&dir, &["s.toml", "--rerun-failed", "f.csv"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), written);
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        err.lines().take(2).collect::<Vec<_>>(),
        [
            "volar sweep: 6 failed points run again: 0 solved, 6 still failed",
            "volar sweep: 12 points: 6 solved, 6 failed",
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1792: `--rerun-failed --json` writes the CSV to a file and the counts
/// and summary as JSON on stdout; refused when the CSV would go to stdout.
#[test]
fn rerun_json_needs_a_file() {
    let dir = folder(&sweep_text());
    let fresh = String::from_utf8(volar(&dir, &["s.toml"]).stdout).unwrap();
    std::fs::write(dir.join("ok.csv"), &fresh).unwrap();
    let out = volar(&dir, &["s.toml", "--rerun-failed", "ok.csv", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: --json with --rerun-failed needs --output or the sweep file's csv key\n"
    );
    let out = volar(
        &dir,
        &[
            "s.toml",
            "--rerun-failed",
            "ok.csv",
            "--json",
            "--output",
            "new.csv",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert_eq!(std::fs::read_to_string(dir.join("new.csv")).unwrap(), fresh);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["rerun"], serde_json::json!({"before": 0, "after": 0}));
    assert_eq!(v["summary"]["failed_rows"], serde_json::json!([]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1803: `--failed-parameters CSV` prints the failed points as
/// `[[parameter]]` tables (rows 2 and 5 of the sweepfile sweep), nothing
/// for a CSV without failed rows, and the `--rerun-failed` refusals; it
/// solves nothing and takes none of the run options.
#[test]
fn failed_parameters_prints_the_tables() {
    let dir = folder(&sweep_text());
    let fresh = volar(&dir, &["s.toml"]);
    let fresh = String::from_utf8(fresh.stdout).unwrap();
    let lines: Vec<&str> = fresh.lines().collect();
    let width = lines[0].split(',').count();
    let mut broken: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    for k in [2, 5] {
        let cells: Vec<&str> = lines[k].split(',').collect();
        broken[k] = format!(
            "{},{},{}singular",
            cells[0],
            cells[1],
            ",".repeat(width - 3)
        );
    }
    std::fs::write(dir.join("f.csv"), broken.join("\n") + "\n").unwrap();
    let out = volar(&dir, &["s.toml", "--failed-parameters", "f.csv"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        volar_testdata::sweep_doc_failed_rows()
    );
    assert!(out.stderr.is_empty());
    std::fs::write(dir.join("ok.csv"), &fresh).unwrap();
    let out = volar(&dir, &["s.toml", "--failed-parameters", "ok.csv"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());
    // The refusals --rerun-failed gives.
    std::fs::write(
        dir.join("other.csv"),
        fresh.replacen("rudder", "elevator", 1),
    )
    .unwrap();
    for csv in ["other.csv", "missing.csv"] {
        let rerun = volar(&dir, &["s.toml", "--rerun-failed", csv]);
        let out = volar(&dir, &["s.toml", "--failed-parameters", csv]);
        assert_eq!(out.status.code(), Some(1), "{csv}");
        assert_eq!(out.stderr, rerun.stderr, "{csv}");
        assert!(out.stdout.is_empty());
    }
    for extra in ["--fast", "--json", "--no-summary", "--force"] {
        let out = volar(&dir, &["s.toml", "--failed-parameters", "f.csv", extra]);
        assert_eq!(out.status.code(), Some(2), "{extra}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1804: docs/sweep.md's `--failed-parameters` example: the documented
/// command prints the documented tables, and the documented copy of the
/// sweep file (those tables in place of its own, `sampling = "zip"`)
/// solves rows equal to rows 2 and 5 of a fresh sweep byte for byte.
#[test]
fn the_failed_parameters_example_runs() {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let at = page
        .find("volar sweep sweep.toml --failed-parameters out.csv")
        .expect("the example");
    let start = page[at..].find("```toml\n").unwrap() + at + "```toml\n".len();
    let tables = &page[start..start + page[start..].find("```").unwrap()];
    let sweep = sweep_text();
    let dir = folder(&sweep);
    std::fs::write(dir.join("sweep.toml"), &sweep).unwrap();
    let fresh = String::from_utf8(volar(&dir, &["sweep.toml"]).stdout).unwrap();
    let lines: Vec<&str> = fresh.lines().collect();
    let width = lines[0].split(',').count();
    let mut broken: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    for k in [2, 5] {
        let cells: Vec<&str> = lines[k].split(',').collect();
        broken[k] = format!(
            "{},{},{}singular",
            cells[0],
            cells[1],
            ",".repeat(width - 3)
        );
    }
    std::fs::write(dir.join("out.csv"), broken.join("\n") + "\n").unwrap();
    let out = volar(&dir, &["sweep.toml", "--failed-parameters", "out.csv"]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), tables);
    // The copy: the tables in place of the file's own, zip sampling.
    let first = sweep.find("[[parameter]]").unwrap();
    let end = sweep.find("[output]").unwrap();
    let copy = format!("{}{tables}\n{}", &sweep[..first], &sweep[end..]).replacen(
        "case = 1\n",
        "case = 1\nsampling = \"zip\"\n",
        1,
    );
    std::fs::write(dir.join("copy.toml"), &copy).unwrap();
    let run = volar(&dir, &["copy.toml", "--no-summary"]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let got = String::from_utf8(run.stdout).unwrap();
    assert_eq!(
        got.lines().collect::<Vec<_>>(),
        vec![lines[0], lines[2], lines[5]]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1555: `volar sweep` prints the model's `.avl` warnings and its run
/// file's warnings on stderr, the same lines `volar solve` prints for the
/// model, before the summary; `-q` leaves them out; the CSV on stdout is
/// the same either way.
#[test]
fn sweep_prints_the_models_warnings_unless_quiet() {
    let d = folder("");
    let runs = volar_testdata::runs_dir();
    std::fs::copy(runs.join("sample.avl"), d.join("sample.avl")).unwrap();
    // vanilla's run file with one unknown parameter (check_run.rs's line).
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs.join(f), d.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(runs.join("vanilla.run"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(run.matches(" alpha     =   8.24035").count(), 1);
    std::fs::write(
        d.join("vanilla.run"),
        run.replace(" alpha     =   8.24035", " zzzz      =   1.0"),
    )
    .unwrap();
    for (model, want) in [
        ("sample.avl", "sample.avl:52: warning: line ignored: END\n"),
        (
            "vanilla.avl",
            "vanilla.run:15: warning: Ignoring unrecognized parameter: zzzz\n",
        ),
    ] {
        std::fs::write(
            d.join("w.toml"),
            format!(
                "[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\npath = \"beta\"\nvalues = [0, 2]\n"
            ),
        )
        .unwrap();
        let solve = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&d)
            .args(["solve", model])
            .output()
            .unwrap();
        let loud = volar(&d, &["w.toml"]);
        assert_eq!(
            loud.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&loud.stderr)
        );
        let err = String::from_utf8(loud.stderr).unwrap();
        assert!(err.starts_with(want), "{err}");
        assert!(
            err[want.len()..].starts_with("volar sweep: 2 points: 2 solved"),
            "{err}"
        );
        // The same warning lines as `volar solve` (which may add its own
        // notes after them).
        assert!(String::from_utf8(solve.stderr).unwrap().starts_with(want));
        let quiet = volar(&d, &["w.toml", "-q"]);
        assert_eq!(quiet.status.code(), Some(0));
        let qerr = String::from_utf8(quiet.stderr).unwrap();
        assert!(
            qerr.starts_with("volar sweep: 2 points: 2 solved"),
            "{qerr}"
        );
        assert_eq!(quiet.stdout, loud.stdout);
    }
    // --quiet goes with a sweep only.
    let refused = volar(&d, &["--summary", "x.csv", "-q"]);
    assert_eq!(refused.status.code(), Some(2));
    std::fs::remove_dir_all(&d).unwrap();
}

/// T2206: `--dry-run` warns of each point whose Mach the solve refuses,
/// still listing every point (exit 0).
#[test]
fn dry_run_warns_of_supersonic_mach_points() {
    let text = sweep_text().replace(
        "path = \"rudder\"\nvalues = [0, 3]",
        "path = \"Mach\"\nvalues = [0, 1.2, -0.1]",
    );
    assert!(text.contains("\"Mach\""), "{text}");
    let dir = folder(&text);
    let out = volar(&dir, &["s.toml", "--dry-run"]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1 + 9, "{stdout}");
    let err = String::from_utf8(out.stderr).unwrap();
    let warnings: Vec<&str> = err.lines().filter(|l| l.contains("warning")).collect();
    let tail =
        "is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs";
    let want: Vec<String> = (0..3)
        .flat_map(|a| [(3 * a + 2, "1.2"), (3 * a + 3, "-0.1")])
        .map(|(n, m)| format!("volar sweep: warning: point {n}: Mach {m} {tail}"))
        .collect();
    assert_eq!(warnings, want);
    // Without a Mach parameter: no warning.
    let plain = folder(&sweep_text());
    let out = volar(&plain, &["s.toml", "--dry-run"]);
    assert!(!String::from_utf8(out.stderr).unwrap().contains("warning"));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&plain);
}

/// T2213: a real run warns of the refused Mach points once each, as the
/// dry run does, and still writes them as failed rows; `--quiet` hides it.
#[test]
fn run_warns_of_supersonic_mach_points() {
    let text = sweep_text().replace(
        "path = \"rudder\"\nvalues = [0, 3]",
        "path = \"Mach\"\nvalues = [0.5, 1.2]",
    );
    assert!(text.contains("\"Mach\""), "{text}");
    let dir = folder(&text);
    let out = volar(&dir, &["s.toml"]);
    assert_eq!(out.status.code(), Some(0));
    let err = String::from_utf8(out.stderr).unwrap();
    let warnings: Vec<&str> = err.lines().filter(|l| l.contains("warning")).collect();
    let tail =
        "is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs";
    let want: Vec<String> = [2, 4, 6]
        .iter()
        .map(|n| format!("volar sweep: warning: point {n}: Mach 1.2 {tail}"))
        .collect();
    assert_eq!(warnings, want, "{err}");
    let csv = String::from_utf8(out.stdout).unwrap();
    let rows: Vec<&str> = csv.lines().skip(1).collect();
    assert_eq!(rows.len(), 6, "{csv}");
    for (k, row) in rows.iter().enumerate() {
        assert_eq!(row.contains(tail), k % 2 == 1, "row {}: {row}", k + 1);
    }
    let quiet = volar(&dir, &["s.toml", "--quiet"]);
    assert!(!String::from_utf8(quiet.stderr).unwrap().contains("warning"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2218: past ten refused points the text outputs print the first ten
/// and a count line, in the dry run and the real run alike.
#[test]
fn many_mach_warnings_are_capped() {
    // 15 Mach values (5 refused) x 3 alpha values: 15 refused points.
    let values = "[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4]";
    let text = sweep_text().replace(
        "path = \"rudder\"\nvalues = [0, 3]",
        &format!("path = \"Mach\"\nvalues = {values}"),
    );
    assert!(text.contains("\"Mach\""), "{text}");
    let dir = folder(&text);
    let points: Vec<usize> = (0..3)
        .flat_map(|a| (11..=15).map(move |m| 15 * a + m))
        .collect();
    assert_eq!(points.len(), 15);
    let tail =
        "is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs";
    let mut want: Vec<String> = points[..10]
        .iter()
        .map(|&n| {
            let m = ["1", "1.1", "1.2", "1.3", "1.4"][(n - 1) % 15 - 10];
            format!("volar sweep: warning: point {n}: Mach {m} {tail}")
        })
        .collect();
    want.push(
        "volar sweep: warning: 15 of 45 points are outside the subsonic range 0 <= Mach < 1 \
         (the first 10 shown)"
            .to_string(),
    );
    for args in [
        &["s.toml", "--dry-run"][..],
        &["s.toml", "--no-summary"][..],
    ] {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        let warnings: Vec<&str> = err.lines().filter(|l| l.contains("warning")).collect();
        assert_eq!(warnings, want, "{args:?}");
    }
    // The JSON still lists every point.
    let out = volar(&dir, &["s.toml", "--dry-run", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let listed: Vec<u64> = v["mach_warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["point"].as_u64().unwrap())
        .collect();
    assert_eq!(listed, points.iter().map(|&n| n as u64).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3397: the editor says that `fast` is for the sensitivities alone of just
/// the sweeps whose points the program trims, by the Newton steps it writes,
/// also where the sweep sets every value that the case trims.
#[test]
fn the_editor_knows_which_points_are_trimmed() {
    let text = sweep_text().replace("\r\n", "\n");
    for (case, other) in [(1, "rudder"), (2, "rudder"), (2, "elevator")] {
        let text = text.replace("case = 1", &format!("case = {case}"));
        let text = text.replace("path = \"rudder\"", &format!("path = \"{other}\""));
        let dir = folder(&text);
        let out = volar(&dir, &["s.toml", "--fast", "--quiet"]);
        let csv = String::from_utf8(out.stdout).unwrap();
        let header: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
        assert!(header.contains(&other), "{csv}");
        let form = volar_lsp::sweep::sweep_form_at(&text, Some(&dir.join("s.toml")));
        let said = &form["exact_points"];
        let what = format!("case {case}, {other}: {said} {header:?}");
        assert_eq!(said.is_string(), header.contains(&"iterations"), "{what}");
        assert_eq!(said.is_string(), case == 2, "{what}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// T3421: so it does for each output column, one at a time, where the case
/// trims nothing: the program writes its Newton steps for a mode column and
/// the others that need the trim loop, and for no more.
#[test]
fn the_editor_knows_which_columns_are_exact() {
    use volar_aero::sweep::{
        DERIVATIVES, MODE_COLUMNS, OUTPUTS, PRINTED_MOMENTS, exact_column, run_sweep_file,
    };
    let dir = folder("");
    let from = volar_testdata::runs_dir();
    std::fs::copy(from.join("plane.avl"), dir.join("plane.avl")).unwrap();
    std::fs::copy(from.join("plane.mass"), dir.join("plane.mass")).unwrap();
    // Every variable at the value 0 of its own.
    let run = std::fs::read_to_string(from.join("plane.run")).unwrap();
    let direct: String = run
        .lines()
        .map(|l| match l.split_once("->") {
            Some((name, _)) => format!("{name}->  {} =   0.00000\n", name.trim()),
            None => format!("{l}\n"),
        })
        .collect();
    assert_ne!(run.replace("\r\n", "\n"), direct);
    std::fs::write(dir.join("plane.run"), direct).unwrap();
    let model = volar_io::avl::parse_avl(
        &std::fs::read_to_string(dir.join("plane.avl"))
            .unwrap()
            .replace("\r\n", "\n"),
    )
    .unwrap();
    let fast = [&OUTPUTS[..], &DERIVATIVES, &PRINTED_MOMENTS].concat();
    let whole = [
        &volar_io::sweep::MORE_DERIVATIVES[..],
        &volar_io::sweep::BALANCE_COLUMNS,
    ];
    let others = [
        &volar_io::sweep::MESH_ERRORS[..],
        &[volar_io::sweep::PAST_MCR],
    ];
    let exact = [whole.concat(), others.concat(), MODE_COLUMNS.to_vec()].concat();
    let parts = volar_io::sweep::part_columns(&model);
    assert!(fast.len() + exact.len() == 91 && parts.len() > 10);
    let all = (fast.iter().map(|c| (c.to_string(), false)))
        .chain(exact.iter().map(|c| (c.to_string(), true)))
        .chain(parts.into_iter().map(|c| (c, true)));
    for (column, want) in all {
        let levels = if column.ends_with("_level") {
            "hq_category = \"B\"\nhq_class = \"I\"\n"
        } else {
            ""
        };
        let text = format!(
            "[sweep]\nmodel = \"plane.avl\"\nfast = true\n[[parameter]]\npath = \"alpha\"\n\
             values = [2]\n[output]\n{levels}columns = [\"{column}\"]\n"
        );
        let file = dir.join("s.toml");
        std::fs::write(&file, &text).unwrap();
        let csv = run_sweep_file(&file, volar_aero::AxisOptions::default(), None).unwrap();
        let sweep = volar_io::sweep::parse_sweep(&text).unwrap();
        let header: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
        assert_eq!(header.contains(&"iterations"), want, "{column}: {csv}");
        assert_eq!(exact_column(&sweep), want.then_some(&*column));
        let form = volar_lsp::sweep::sweep_form_at(&text, Some(&file));
        let said = want.then(|| {
            format!(
                "The column {column} has every point solved exactly: only the sensitivities take \
                 the fast path here."
            )
        });
        assert_eq!(form["exact_points"], serde_json::json!(said), "{column}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2363: the VS Code editor's `volar/sweep` answer lists the same
/// `dropped_trims` as `--dry-run --json`, for every run case of
/// tests/data/sweepfile's run file and a case it does not have.
#[test]
fn dry_run_dropped_trims_equal_the_editor_s() {
    let text = sweep_text().replace("\r\n", "\n");
    let mut seen = 0;
    for case in 1..=3 {
        let dir = folder(&text.replace("case = 1", &format!("case = {case}")));
        let out = volar(&dir, &["s.toml", "--dry-run", "--json"]);
        let here = dir.join("s.toml");
        let body = std::fs::read_to_string(&here).unwrap();
        let form = volar_lsp::sweep::sweep_form_at(&body, Some(&here));
        if out.status.code() == Some(0) {
            let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(v["dropped_trims"], form["dropped_trims"], "case {case}");
            seen += v["dropped_trims"].as_array().unwrap().len();
        } else {
            // The run refuses a case that does not exist; the editor lists none.
            assert_eq!(form["dropped_trims"], serde_json::json!([]), "case {case}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert_eq!(seen, 1, "case 2's alpha");
}

/// T2368: a real run notes the base case's dropped trim on stderr once,
/// before the summary; --quiet leaves it out; case 1 (no trim) has none.
#[test]
fn run_notes_dropped_trims_once() {
    let note = "volar sweep: note: Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped.";
    let text = sweep_text()
        .replace("\r\n", "\n")
        .replace("case = 1", "case = 2");
    let dir = folder(&text);
    let out = volar(&dir, &["s.toml"]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.iter().filter(|l| **l == note).count(), 1, "{stderr}");
    let at = lines.iter().position(|l| *l == note).unwrap();
    let summary = lines
        .iter()
        .position(|l| l.starts_with("volar sweep: 6 points:"))
        .unwrap();
    assert!(at < summary, "{stderr}");
    let quiet = volar(&dir, &["s.toml", "--quiet"]);
    assert!(!String::from_utf8(quiet.stderr).unwrap().contains("note:"));
    let _ = std::fs::remove_dir_all(&dir);
    let dir = folder(&sweep_text());
    let out = volar(&dir, &["s.toml"]);
    assert!(!String::from_utf8(out.stderr).unwrap().contains("note:"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2369: `--rerun-failed` notes the dropped trim once as well.
#[test]
fn rerun_notes_dropped_trims_once() {
    let note = "volar sweep: note: Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped.";
    let text = sweep_text()
        .replace("\r\n", "\n")
        .replace("case = 1", "case = 2");
    let dir = folder(&text);
    let fresh = volar(&dir, &["s.toml"]);
    assert_eq!(fresh.status.code(), Some(0));
    let csv = String::from_utf8(fresh.stdout).unwrap();
    let mut lines: Vec<String> = csv.lines().map(str::to_string).collect();
    let width = lines[0].split(',').count();
    let cells: Vec<String> = lines[2].split(',').map(str::to_string).collect();
    lines[2] = format!("{},{},{}bad", cells[0], cells[1], ",".repeat(width - 3));
    std::fs::write(dir.join("f.csv"), lines.join("\n") + "\n").unwrap();
    let out = volar(&dir, &["s.toml", "--rerun-failed", "f.csv", "-o", "g.csv"]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(stderr.lines().filter(|l| *l == note).count(), 1, "{stderr}");
    let quiet = volar(
        &dir,
        &["s.toml", "--rerun-failed", "f.csv", "-o", "h.csv", "-q"],
    );
    assert!(!String::from_utf8(quiet.stderr).unwrap().contains("note:"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2947: a parameter that the model doesn't have, though an expression names
/// the one that was meant, is refused at its own line; without the model the
/// expression is.
#[test]
fn a_wrong_parameter_is_told_before_the_expression_that_names_the_right_one() {
    let text = |path: &str, expr: &str| {
        format!(
            "[sweep]\nmodel = \"supra.avl\"\n[[parameter]]\npath = \"{path}\"\nvalues = [1]\n\
             [[derived]]\npath = \"Sref\"\nexpr = \"{expr}\"\n"
        )
    };
    let dir = folder("");
    let told = |sweep: &str, want: &str| {
        std::fs::write(dir.join("s.sweep.toml"), sweep).unwrap();
        for args in [
            &["sweep", "s.sweep.toml"][..],
            &["sweep", "s.sweep.toml", "--dry-run"],
            &["check", "s.sweep.toml"],
        ] {
            let out = Command::cargo_bin("volar")
                .unwrap()
                .current_dir(&dir)
                .args(args)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1), "{args:?}");
            assert!(out.stdout.is_empty(), "{args:?}");
            assert_eq!(
                String::from_utf8(out.stderr).unwrap(),
                format!("volar {}: {want}\n", args[0])
            );
        }
    };
    let at_expr = |start: char, column: usize, meant: &str| {
        format!(
            "line 8: `expr`: `{start}` at column {column} starts no number, parameter path or \
             `(`; did you mean `{meant}`?"
        )
    };
    let wrong = text("Outer Wnig.section1.chord", "3 * Outer Wing.section1.chord");
    let expression = at_expr('O', 5, "Outer Wnig.section1.chord");
    told(&wrong, &expression);
    let model = runs_dir().join("supra.avl");
    std::fs::copy(model, dir.join("supra.avl")).unwrap();
    let names = "names no header value (Mach, Sref, Cref, Bref, Xref, Yref, Zref, Zsym, CDp), \
                 SURFACE or BODY";
    told(
        &wrong,
        &format!("line 3: `Outer Wnig.section1.chord` {names}; did you mean `Outer Wing`?"),
    );
    // A header value.
    told(
        &text("Creff", "2 * Cref"),
        "line 3: `Creff` is not a run-case variable, control or design variable; did you mean \
         `Cref`?",
    );
    // The model has the parameter: the expression is wrong.
    told(
        &text("Outer Wing.section1.chord", "3 * Outer Wnig.section1.chord"),
        &at_expr('O', 5, "Outer Wing.section1.chord"),
    );
    // A model that can't be read says nothing about the parameter.
    std::fs::write(dir.join("supra.avl"), "title\nnot a number\n").unwrap();
    told(&wrong, &expression);
    std::fs::remove_dir_all(&dir).unwrap();
}
