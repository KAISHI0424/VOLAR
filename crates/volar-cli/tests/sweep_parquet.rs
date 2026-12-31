//! T800: `volar sweep --parquet FILE` writes the sweep's table as Parquet
//! (`volar_cli::sweep_parquet`). Read back, every column holds the CSV's
//! values bit for bit, failed rows hold nulls and their message, and the
//! CSV itself is unchanged.

use assert_cmd::Command;
use parquet::basic::{LogicalType, Repetition, Type as PhysicalType};
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::record::Field;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use volar_aero::exec::AxisOptions;
use volar_aero::sweep::{SweepFileRow, SweepFileTable, read_sweep_file_csv, run_sweep_file};
use volar_cli::sweep_parquet::{ERROR_COLUMN, to_parquet};
use volar_testdata::workspace_root;

fn data() -> PathBuf {
    workspace_root().join("tests/data/sweepfile")
}

/// A fresh folder with copies of tests/data/sweepfile and `sweep` as
/// `s.toml`.
fn folder(sweep: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-parquet-{}-{}",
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

/// The sweep with a Mach parameter whose 1.5 fails every state.
fn failing_sweep() -> String {
    sweep_text().replace(
        "[[parameter]]\npath = \"rudder\"",
        "[[parameter]]\npath = \"Mach\"\nvalues = [0, 1.5]\n\n[[parameter]]\npath = \"rudder\"",
    )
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

/// The Parquet file at `path` read back as a table: column names, then
/// per row each cell (`None` for null; numbers as bits, the error as text).
#[allow(clippy::type_complexity)]
fn read_back(path: &Path) -> (Vec<String>, Vec<Vec<Option<Result<u64, String>>>>) {
    let reader = SerializedFileReader::new(std::fs::File::open(path).unwrap()).unwrap();
    let schema = reader.metadata().file_metadata().schema_descr();
    let names = schema
        .columns()
        .iter()
        .map(|c| c.name().to_string())
        .collect();
    let rows = reader
        .get_row_iter(None)
        .unwrap()
        .map(|r| {
            r.unwrap()
                .get_column_iter()
                .map(|(_, f)| match f {
                    Field::Null => None,
                    Field::Double(x) => Some(Ok(x.to_bits())),
                    Field::Str(s) => Some(Err(s.clone())),
                    other => panic!("unexpected field {other:?}"),
                })
                .collect()
        })
        .collect();
    (names, rows)
}

/// The cells `read_back` must give for `table`.
#[allow(clippy::type_complexity)]
fn expected(table: &SweepFileTable) -> (Vec<String>, Vec<Vec<Option<Result<u64, String>>>>) {
    let mut names: Vec<String> = table.parameters.clone();
    names.extend(table.outputs.iter().cloned());
    names.push(ERROR_COLUMN.to_string());
    let rows = table
        .rows
        .iter()
        .map(|r: &SweepFileRow| {
            let mut cells: Vec<_> = r.values.iter().map(|v| Some(Ok(v.to_bits()))).collect();
            match &r.result {
                Ok(v) => {
                    cells.extend(v.iter().map(|x| Some(Ok(x.to_bits()))));
                    cells.push(None);
                }
                Err(m) => {
                    cells.extend(table.outputs.iter().map(|_| None));
                    cells.push(Some(Err(m.clone())));
                }
            }
            cells
        })
        .collect();
    (names, rows)
}

#[test]
fn read_back_equals_the_csv_bit_for_bit() {
    for (sweep, failed) in [(sweep_text(), 0), (failing_sweep(), 6)] {
        let dir = folder(&sweep);
        let out = volar(&dir, &["s.toml", "--parquet", "s.parquet", "-o", "s.csv"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let csv = std::fs::read_to_string(dir.join("s.csv")).unwrap();
        // The CSV is the one the sweep writes without --parquet.
        let want = run_sweep_file(&dir.join("s.toml"), AxisOptions::default(), None).unwrap();
        assert_eq!(csv, want);
        let table = read_sweep_file_csv(&csv).unwrap();
        assert_eq!(
            table.rows.iter().filter(|r| r.result.is_err()).count(),
            failed
        );
        assert!(table.rows.len() >= 6);
        let got = read_back(&dir.join("s.parquet"));
        assert_eq!(got, expected(&table));
        // The file is what to_parquet gives.
        assert_eq!(
            std::fs::read(dir.join("s.parquet")).unwrap(),
            to_parquet(&table).unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn the_schema_types_each_column() {
    let dir = folder(&failing_sweep());
    let out = volar(&dir, &["s.toml", "--parquet", "s.parquet", "--no-summary"]);
    assert_eq!(out.status.code(), Some(0));
    // The CSV still goes to standard output.
    let csv = String::from_utf8(out.stdout).unwrap();
    let table = read_sweep_file_csv(&csv).unwrap();
    let reader =
        SerializedFileReader::new(std::fs::File::open(dir.join("s.parquet")).unwrap()).unwrap();
    let meta = reader.metadata();
    assert_eq!(meta.num_row_groups(), 1);
    assert_eq!(
        meta.file_metadata().num_rows(),
        i64::try_from(table.rows.len()).unwrap()
    );
    let schema = meta.file_metadata().schema_descr();
    let n = table.parameters.len();
    assert_eq!(schema.num_columns(), n + table.outputs.len() + 1);
    for (k, c) in schema.columns().iter().enumerate() {
        let t = c.self_type();
        let info = t.get_basic_info();
        if k + 1 == schema.num_columns() {
            assert_eq!(c.physical_type(), PhysicalType::BYTE_ARRAY);
            assert_eq!(info.logical_type_ref(), Some(&LogicalType::String));
            assert_eq!(info.repetition(), Repetition::OPTIONAL);
        } else {
            assert_eq!(c.physical_type(), PhysicalType::DOUBLE, "{}", c.name());
            let rep = if k < n {
                Repetition::REQUIRED
            } else {
                Repetition::OPTIONAL
            };
            assert_eq!(info.repetition(), rep, "{}", c.name());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_existing_file_is_refused_without_force() {
    let dir = folder(&sweep_text());
    std::fs::write(dir.join("old.parquet"), "old").unwrap();
    let out = volar(&dir, &["s.toml", "--parquet", "old.parquet"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: old.parquet exists; add --force to replace it\n"
    );
    assert!(out.stdout.is_empty());
    assert_eq!(std::fs::read(dir.join("old.parquet")).unwrap(), b"old");
    let out = volar(&dir, &["s.toml", "--parquet", "old.parquet", "--force"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        &std::fs::read(dir.join("old.parquet")).unwrap()[..4],
        b"PAR1"
    );
    // A refused sweep writes no Parquet file.
    std::fs::write(
        dir.join("bad.toml"),
        "[sweep]\nmodel = \"sub.avl\"\n[[parameter]]\npath = \"flap\"\nvalues = [1]\n",
    )
    .unwrap();
    let out = volar(&dir, &["bad.toml", "--parquet", "x.parquet"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!dir.join("x.parquet").exists());
    // --parquet does not go with --summary.
    let out = volar(&dir, &["--summary", "x.csv", "--parquet", "y.parquet"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_table_and_odd_names_round_trip() {
    // No rows, and names with dots and parentheses (sensitivity columns).
    let table = SweepFileTable {
        parameters: vec!["WING.section1.chord".into()],
        outputs: vec!["CL".into(), "d(CL)/d(Sref)".into()],
        rows: vec![],
    };
    let dir = folder("");
    let p = dir.join("e.parquet");
    std::fs::write(&p, to_parquet(&table).unwrap()).unwrap();
    assert_eq!(read_back(&p), expected(&table));
    // Extreme values keep their bits: -0, subnormals, the largest.
    let table = SweepFileTable {
        rows: vec![
            SweepFileRow {
                number: 0,
                values: vec![-0.0],
                result: Ok(vec![f64::MIN_POSITIVE / 4.0, f64::MAX]),
            },
            SweepFileRow {
                number: 0,
                values: vec![1e-300],
                result: Err("geometry: line 3: ä \"quoted\", text".into()),
            },
        ],
        ..table
    };
    std::fs::write(&p, to_parquet(&table).unwrap()).unwrap();
    assert_eq!(read_back(&p), expected(&table));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2606: a sweep with a path whose side has no geometry still runs, and
/// writes its summary and its Parquet file; those cells hold NaN.
#[test]
fn a_sensitivity_without_a_value_does_not_stop_the_run() {
    let d = folder(
        "[sweep]\nmodel = \"w.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [2]\n\
         [output]\ncolumns = [\"CL\"]\nsensitivities = [\"W.section2.yle\", \"Sref\"]\n\
         sensitivity_steps = [0.99, 1e-4]\n",
    );
    let model = "Three sections\n0.0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nW\n2 1.0 4 0.0\n\
                 SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\nSECTION\n0 2 0 1 0\n";
    std::fs::write(d.join("w.avl"), model).unwrap();
    let out = volar(&d, &["s.toml", "--parquet", "s.parquet"]);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(err.contains("1 solved, 0 failed"), "{err}");
    let line = err
        .lines()
        .find(|l| l.contains("d(CL)/d(W.section2.yle)"))
        .unwrap();
    assert!(line.contains("no values"), "{line}");
    let (names, rows) = read_back(&d.join("s.parquet"));
    let at = |n: &str| names.iter().position(|m| m == n).unwrap();
    let number = |n: &str| {
        let bits = rows[0][at(n)].clone().unwrap().unwrap();
        f64::from_bits(bits)
    };
    assert!(number("d(CL)/d(W.section2.yle)").is_nan());
    assert!(number("d(CL)/d(Sref)") < 0.0);
    assert_eq!(rows[0][at("error")], None);
    let _ = std::fs::remove_dir_all(&d);
}

/// T3380: the columns of the design variables that a grid varies, by the same
/// rules.
#[test]
fn a_grid_of_design_variables() {
    let d = folder("");
    let avl = volar_testdata::runs_dir().join("testdes.avl");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&d)
        .args([
            "grid",
            avl.to_str().unwrap(),
            "-q",
            "--parquet",
            "g.parquet",
        ])
        .args(["--vary=Des4=-1:1:3", "--vary=Des2=0:3:2"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let csv = String::from_utf8(out.stdout).unwrap();
    let (names, rows) = read_back(&d.join("g.parquet"));
    assert_eq!(
        names,
        csv.lines().next().unwrap().split(',').collect::<Vec<_>>()
    );
    assert_eq!(names[5..8], ["g2", "g4", "CL"]);
    assert_eq!(rows.len(), 6);
    for (row, line) in rows.iter().zip(csv.lines().skip(1)) {
        for (cell, value) in line.split(',').zip(row) {
            match value {
                Some(Ok(bits)) => assert_eq!(cell.parse::<f64>().unwrap().to_bits(), *bits),
                Some(Err(text)) => panic!("{text}"),
                None => assert!(cell.is_empty()),
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T1580: `volar grid --parquet FILE` writes the grid's table by the same
/// rules: every column of the CSV bit for bit (with the derivatives, the
/// printed moments and a Mach column), a failed state's outputs null with
/// its message; the CSV on stdout is byte for byte the one without it.
#[test]
fn a_grid_reads_back_as_its_csv() {
    let d = folder("");
    for f in ["b737.avl", "b737.run", "b737.mass"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), d.join(f)).unwrap();
    }
    for e in std::fs::read_dir(volar_testdata::runs_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "dat") {
            std::fs::copy(&p, d.join(p.file_name().unwrap())).unwrap();
        }
    }
    let grid = |args: &[&str]| {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&d)
            .args([
                "grid",
                "b737.avl",
                "-q",
                "--fast",
                "--vary=alpha=0:4:3",
                "--vary=mach=0:1.2:2",
                "--derivatives",
                "--printed-moments",
            ])
            .args(args)
            .output()
            .unwrap()
    };
    let plain = grid(&[]);
    let out = grid(&["--parquet", "g.parquet"]);
    assert_eq!(out.status.code(), plain.status.code());
    assert_eq!(out.stdout, plain.stdout);
    assert_eq!(out.stderr, plain.stderr);
    let csv = String::from_utf8(out.stdout).unwrap();
    let header: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    let (names, rows) = read_back(&d.join("g.parquet"));
    assert_eq!(names, header);
    assert_eq!(rows.len(), 6);
    let first_output = names.iter().position(|n| n == "CL").unwrap();
    let mut failed = 0;
    for (row, line) in rows.iter().zip(csv.lines().skip(1)) {
        let cells: Vec<&str> = line.split(',').collect();
        assert_eq!(cells.len(), row.len());
        let bad = !cells.last().unwrap().is_empty();
        failed += usize::from(bad);
        for (k, (cell, value)) in cells.iter().zip(row).enumerate() {
            match value {
                Some(Ok(bits)) => {
                    assert_eq!(cell.parse::<f64>().unwrap().to_bits(), *bits);
                    assert!(!bad || k < first_output, "{line}");
                }
                Some(Err(text)) => assert_eq!((text.as_str(), k), (*cell, cells.len() - 1)),
                None => assert!(cell.is_empty() && k >= first_output, "{k}: {cell}"),
            }
        }
    }
    assert_eq!(failed, 3, "the states at Mach 1.2 fail");
    // An existing file needs --force, before any solve; --force needs a file.
    let again = grid(&["--parquet", "g.parquet"]);
    assert_eq!(again.status.code(), Some(1));
    assert!(again.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&again.stderr),
        "volar grid: g.parquet exists; add --force to replace it\n"
    );
    // With --json too, and beside --output.
    let json = grid(&[
        "--parquet",
        "g.parquet",
        "--force",
        "--json",
        "-o",
        "g.json",
    ]);
    assert_eq!(json.status.code(), plain.status.code());
    assert_eq!(read_back(&d.join("g.parquet")).1, rows);
    assert!(d.join("g.json").is_file());
    assert_eq!(grid(&["--force"]).status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&d);
}
