//! T1104: `volar grid --polars FILE` solves each sweep state with the
//! section polars' drag and moments, as `volar solve --polars` solves one.
//!
//! - testcdcl-section with `tests/data/polars`, alpha -2:6:3 by Mach
//!   0:0.3:2: every row's numbers equal `volar solve --polars --alpha A
//!   --mach M --json` at that state (each coefficient as an `f64`, bit
//!   for bit), and differ from the grid without the polars (the drag).
//! - Two Mach numbers: two factorized setups (`--timing`).
//! - The Mach 0.3 states read past the tables' Mach range: one warning on
//!   stderr, the same line `volar solve --polars` prints there.
//! - T3379: a design variable that the grid varies, on that sample with one
//!   added: each row equals the state's with `--design`, bit for bit.
//! - `--fast` with `--polars` is refused (exit code 2, nothing on
//!   stdout).

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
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

/// A folder with testcdcl-section.avl, tests/data/polars' run file (as
/// testcdcl-section.run), side file and CSVs.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-grid-polars-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::copy(
        runs_dir().join("testcdcl-section.avl"),
        d.join("testcdcl-section.avl"),
    )
    .unwrap();
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("section.run"), d.join("testcdcl-section.run")).unwrap();
    for f in ["section.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

const MACH_WARNING: &str = "warning: run case 1 of testcdcl-section.avl: section polars \
read past their tables' edges (Mach number on strips 1-10)\n";

const SWEEP: [&str; 5] = [
    "testcdcl-section.avl",
    "--vary",
    "mach=0:0.3:2",
    "--vary",
    "alpha=-2:6:3",
];

/// The CSV's header and rows, split at the commas.
fn table(csv: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let mut lines = csv.lines();
    let head = lines.next().unwrap().split(',').map(String::from).collect();
    let rows = lines
        .map(|l| l.split(',').map(String::from).collect())
        .collect();
    (head, rows)
}

#[test]
fn each_row_is_the_solve_with_the_polars() {
    let d = scratch("rows");
    let mut args = vec!["grid"];
    args.extend(SWEEP);
    args.extend(["--polars", "section.polars", "--timing"]);
    let out = volar(&d, &args);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let err = text(&out.stderr);
    assert_eq!(
        err.lines()
            .filter(|l| l.starts_with("volar grid: warning"))
            .collect::<Vec<_>>(),
        vec![format!("volar grid: {}", MACH_WARNING.trim_end())],
        "{err}"
    );
    assert!(
        err.contains("volar grid: case 1: 6 states, 2 factorized setups\n"),
        "{err}"
    );
    let (head, rows) = table(&text(&out.stdout));
    assert_eq!(rows.len(), 6);

    let mut plain_args = vec!["grid"];
    plain_args.extend(SWEEP);
    let plain = volar(&d, &plain_args);
    assert_eq!(plain.status.code(), Some(0));
    let (plain_head, plain_rows) = table(&text(&plain.stdout));
    assert_eq!(plain_head, head);

    let col = |name: &str| head.iter().position(|h| h == name).unwrap();
    let dtr = std::f64::consts::PI / 180.0;
    let mut warned = 0;
    for (k, row) in rows.iter().enumerate() {
        let mach = [0.0, 0.3][k / 3];
        let alpha = [-2.0, 2.0, 6.0][k % 3];
        assert_eq!(row[col("alpha")].parse::<f64>().unwrap(), alpha * dtr);
        let (a, m) = (format!("{alpha}"), format!("{mach}"));
        let solve = volar(
            &d,
            &[
                "solve",
                "testcdcl-section.avl",
                "--polars",
                "section.polars",
                "--alpha",
                &a,
                "--mach",
                &m,
                "--json",
            ],
        );
        assert_eq!(solve.status.code(), Some(0));
        let solve_err = text(&solve.stderr);
        if mach > 0.0 {
            assert_eq!(solve_err, format!("volar solve: {MACH_WARNING}"));
            warned += 1;
        } else {
            assert_eq!(solve_err, "");
        }
        let json: serde_json::Value = serde_json::from_slice(&solve.stdout).unwrap();
        let totals = &json["cases"][0]["totals"];
        for name in [
            "CL", "CD", "CY", "Cl", "Cm", "Cn", "CLff", "CDff", "CYff", "e",
        ] {
            let grid: f64 = row[col(name)].parse().unwrap();
            let want = totals[name].as_f64().unwrap();
            assert!(grid == want, "state {k} {name}: grid {grid} solve {want}");
        }
        assert_eq!(row[col("error")], "");
        // The polars change the drag of every state.
        let plain_cd: f64 = plain_rows[k][col("CD")].parse().unwrap();
        let cd: f64 = row[col("CD")].parse().unwrap();
        assert!(cd != plain_cd, "state {k}: CD {cd}");
    }
    assert_eq!(warned, 3);
}

#[test]
fn polars_are_refused_with_fast() {
    let d = scratch("fast");
    let mut args = vec!["grid"];
    args.extend(SWEEP);
    args.extend(["--polars", "section.polars", "--fast"]);
    let out = volar(&d, &args);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(text(&out.stdout), "");
    assert!(
        text(&out.stderr)
            .starts_with("error: the argument '--polars <FILE>' cannot be used with '--fast'\n"),
        "{}",
        text(&out.stderr)
    ); // T1424: the --fast help says so, in docs/cli.md's grid table too.
    let help = volar(&d, &["grid", "--help"]);
    assert!(text(&help.stdout).contains("not with --polars"));
    let cli = volar_testdata::doc_text("docs/cli.md");
    let grid = &cli[cli.find("## `volar grid`").unwrap()..];
    let row = grid
        .lines()
        .find(|l| l.starts_with("| `--fast` |"))
        .unwrap();
    assert!(row.contains("not with --polars"), "{row}");
}

#[test]
fn a_bad_side_file_stops_the_grid() {
    let d = scratch("bad");
    std::fs::write(d.join("bad.polars"), "NOSUCH, 1, root.csv\n").unwrap();
    let mut args = vec!["grid"];
    args.extend(SWEEP);
    args.extend(["--polars", "bad.polars"]);
    let out = volar(&d, &args);
    let solve = volar(
        &d,
        &["solve", "testcdcl-section.avl", "--polars", "bad.polars"],
    );
    assert_eq!(out.status.code(), solve.status.code());
    assert_ne!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(
        text(&out.stderr).replace("volar grid", "volar solve"),
        text(&solve.stderr)
    );
}

/// T1163: `--states TABLE` with `--polars`: a table written by `volar grid
/// --polars` read back gives the same CSV byte for byte, and each of its
/// rows is `volar solve --polars` at that state, bit for bit (a zero may
/// differ in sign).
#[test]
fn a_table_read_back_solves_the_same_states() {
    let d = scratch("states");
    let vary = [
        "grid",
        "testcdcl-section.avl",
        "--polars",
        "section.polars",
        "--vary",
        "beta=0:4:2",
        "--vary",
        "alpha=-2:6:3",
        "-o",
        "table.csv",
    ];
    let out = volar(&d, &vary);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let written = std::fs::read_to_string(d.join("table.csv")).unwrap();
    let out = volar(
        &d,
        &[
            "grid",
            "testcdcl-section.avl",
            "--polars",
            "section.polars",
            "--states",
            "table.csv",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), written);
    // Without the polars the same states give other drag.
    let plain = volar(
        &d,
        &["grid", "testcdcl-section.avl", "--states", "table.csv"],
    );
    assert_eq!(plain.status.code(), Some(0));
    assert_ne!(text(&plain.stdout), written);

    let (head, rows) = table(&written);
    assert_eq!(rows.len(), 6);
    let col = |name: &str| head.iter().position(|h| h == name).unwrap();
    for (k, row) in rows.iter().enumerate() {
        let (beta, alpha) = ([0.0, 4.0][k / 3], [-2.0, 2.0, 6.0][k % 3]);
        let (a, b) = (format!("{alpha}"), format!("{beta}"));
        let solve = volar(
            &d,
            &[
                "solve",
                "testcdcl-section.avl",
                "--polars",
                "section.polars",
                "--alpha",
                &a,
                "--beta",
                &b,
                "--json",
            ],
        );
        assert_eq!(solve.status.code(), Some(0), "{}", text(&solve.stderr));
        let json: serde_json::Value = serde_json::from_slice(&solve.stdout).unwrap();
        let totals = &json["cases"][0]["totals"];
        for name in [
            "CL", "CD", "CY", "Cl", "Cm", "Cn", "CLff", "CDff", "CYff", "e",
        ] {
            let grid: f64 = row[col(name)].parse().unwrap();
            let want = totals[name].as_f64().unwrap();
            // As T1104 compares: equal as f64s (bit for bit, except that
            // the symmetric state's zero rolling moment is +0 in the grid
            // and -0 in the solve).
            assert!(grid == want, "state {k} {name}: grid {grid} solve {want}");
            if grid != 0.0 {
                assert_eq!(grid.to_bits(), want.to_bits(), "state {k} {name}");
            }
        }
    }
}

/// T1431: the `--polars` row of docs/cli.md's grid table (the option's
/// help) names every per-row key grid.schema.json gives only with
/// `--polars` (or `--polars` and `--wave-drag`).
#[test]
fn polars_help_names_the_row_keys() {
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(workspace_root().join("docs/schema/grid.schema.json")).unwrap(),
    )
    .unwrap();
    let props = schema["$defs"]["row"]["properties"].as_object().unwrap();
    let keys: Vec<&String> = props
        .iter()
        .filter(|(_, p)| {
            p["description"]
                .as_str()
                .is_some_and(|d| d.starts_with("Only with --polars"))
        })
        .map(|(k, _)| k)
        .collect();
    assert_eq!(keys.len(), 4, "{keys:?}");
    let cli = volar_testdata::doc_text("docs/cli.md");
    let grid = &cli[cli.find("## `volar grid`").unwrap()..];
    let row = grid
        .lines()
        .find(|l| l.starts_with("| `--polars` |"))
        .unwrap();
    for k in keys {
        assert!(
            row.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|w| w == k),
            "{k}: {row}"
        );
    }
}

/// T2806: `--progress` prints a line per batch of states, as many as there
/// are threads, across the setups (two Mach numbers here) and with polars
/// too; `--quiet` prints none; the table is the same byte for byte.
#[test]
fn progress_lines() {
    let dir = scratch("progress");
    for polars in [false, true] {
        let mut args = vec!["grid", "testcdcl-section.avl"];
        args.extend(["--vary", "mach=0:0.2:2", "--vary", "alpha=0:4:3"]);
        if polars {
            args.extend(["--polars", "section.polars"]);
        }
        let run = |threads: &str, more: &[&str]| {
            let out = Command::cargo_bin("volar")
                .unwrap()
                .current_dir(&dir)
                .env("RAYON_NUM_THREADS", threads)
                .args(&args)
                .args(more)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
            (text(&out.stdout), text(&out.stderr))
        };
        let (table, plain) = run("2", &[]);
        assert!(!plain.contains(" points"), "{plain}");
        for (threads, want) in [
            ("1", vec![1, 2, 3, 4, 5, 6]),
            ("2", vec![2, 4, 6]),
            ("4", vec![4, 6]),
            ("8", vec![6]),
        ] {
            let (csv, err) = run(threads, &["--progress"]);
            assert_eq!(csv, table, "{threads} threads");
            let lines: String = want
                .iter()
                .map(|n| format!("volar grid: {n} of 6 points\n"))
                .collect();
            let rest: String = err
                .lines()
                .filter(|l| !l.ends_with(" of 6 points"))
                .map(|l| format!("{l}\n"))
                .collect();
            assert!(err.contains(&lines), "{threads} threads: {err}");
            assert_eq!(rest, plain);
        }
        let (csv, err) = run("2", &["--progress", "--quiet"]);
        assert_eq!(csv, table);
        assert!(!err.contains(" points"), "{err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3379: each state its own design changes, with the polars.
#[test]
fn a_design_variable_varies() {
    let d = scratch("designs");
    let avl = d.join("testcdcl-section.avl");
    let text = std::fs::read_to_string(&avl).unwrap().replace("\r\n", "\n");
    // A twist of every section: after each SECTION's line of numbers.
    let mut out = Vec::new();
    let mut section = false;
    for line in text.lines() {
        out.push(line.to_string());
        if line.trim_start().to_uppercase().starts_with("SECT") {
            section = true;
        } else if section
            && line
                .trim_start()
                .starts_with(|c: char| "0123456789.-".contains(c))
        {
            out.push("DESIGN\ntwist 1.0".to_string());
            section = false;
        }
    }
    let changed = out.join("\n") + "\n";
    assert!(changed.matches("DESIGN").count() >= 2);
    std::fs::write(&avl, changed).unwrap();
    let polars = ["--polars", "section.polars"];
    let run = |args: &[&str]| {
        let mut all = vec!["grid", "testcdcl-section.avl"];
        all.extend(args);
        all.extend(polars);
        let out = volar(&d, &all);
        assert_eq!(out.status.code(), Some(0), "{}", self::text(&out.stderr));
        self::text(&out.stdout)
    };
    let (head, rows) = table(&run(&["--vary", "twist=-2:2:3", "--vary", "alpha=0:4:2"]));
    let g = head.iter().position(|h| h == "g1").unwrap();
    assert_eq!(rows.len(), 6);
    for (k, value) in ["-2.0", "0.0", "2.0"].iter().enumerate() {
        let design = format!("--design=twist={value}");
        let (one_head, one) = table(&run(&["--vary", "alpha=0:4:2", &design]));
        let mut plain = head.clone();
        plain.remove(g);
        assert_eq!(one_head, plain);
        for (row, want) in rows[2 * k..].iter().zip(&one) {
            let mut row = row.clone();
            assert_eq!(&row.remove(g), value);
            assert_eq!(&row, want);
        }
    }
    assert_ne!(rows[0][g + 1..], rows[2][g + 1..]);
    std::fs::remove_dir_all(&d).unwrap();
}
