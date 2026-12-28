//! T1558: `volar sweep FILE --sensitivities PATH,...` prints the base run
//! case's sensitivities with their error bounds as CSV: bit for bit
//! `geomsens::estimated_sensitivities` when the case sets every variable
//! (the sweepfile sample), `geomsens::trimmed_sensitivities` when it trims
//! (plane); refusals with their exact messages.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::AxisOptions;
use volar_aero::exec::{case_constraints, case_values};
use volar_aero::geomsens::{estimated_sensitivities, trimmed_columns, trimmed_sensitivities};
use volar_aero::sweep::{DERIVATIVES, OUTPUTS};
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// A folder with the sweepfile sample, and plane with a trimmed sweep.
fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-sens-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["sub.avl", "sub.run", "sub.dat", "sweep.toml"] {
        let from = workspace_root().join("tests/data/sweepfile").join(f);
        std::fs::copy(from, d.join(f)).unwrap();
    }
    for f in ["plane.avl", "plane.run", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    std::fs::write(
        d.join("plane.toml"),
        "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"CL\"\nvalues = [0.1]\n",
    )
    .unwrap();
    d
}

/// The CSV's header names, and its rows' cells.
fn table(out: &Output) -> (Vec<String>, Vec<Vec<String>>) {
    let text = String::from_utf8(out.stdout.clone()).unwrap();
    assert!(text.ends_with('\n') && !text.contains('\r'));
    let split = |l: &str| -> Vec<String> { l.split(',').map(str::to_string).collect() };
    let mut lines = text.lines();
    let header = split(lines.next().unwrap());
    let rows: Vec<_> = lines.map(split).collect();
    assert!(rows.iter().all(|r| r.len() == header.len()));
    (header, rows)
}

/// The header for `columns`.
fn header(columns: &[String]) -> Vec<String> {
    let mut h: Vec<String> = ["path", "value", "step"].map(str::to_string).to_vec();
    for c in columns {
        h.extend([format!("d({c})"), format!("bound({c})")]);
    }
    h.push("error".to_string());
    h
}

/// A row's cells against the library's numbers, bit for bit.
fn check(row: &[String], path: &str, value: f64, step: f64, d: &[f64], bounds: &[f64]) {
    assert_eq!(row[0], path);
    let x: Vec<f64> = row[1..row.len() - 1]
        .iter()
        .map(|c| c.parse().unwrap())
        .collect();
    let mut want = vec![value, step];
    want.extend(d.iter().zip(bounds).flat_map(|(d, b)| [*d, *b]));
    assert_eq!(d.len(), bounds.len());
    let bits = |v: &[f64]| -> Vec<u64> { v.iter().map(|x| x.to_bits()).collect() };
    assert_eq!(bits(&x), bits(&want), "{path}");
    assert_eq!(row.last().unwrap(), "", "{path}");
}

#[test]
fn a_direct_case_gives_the_estimated_sensitivities() {
    let d = folder("direct");
    let case = volar_io::case::load(&d.join("sub.avl")).unwrap();
    let n = case.avl.control_names().len();
    let sweep =
        volar_io::sweep::parse_sweep(&std::fs::read_to_string(d.join("sweep.toml")).unwrap())
            .unwrap();
    let base = case_values(&case.run, &case.avl.header, n, sweep.case.unwrap_or(1) - 1).unwrap();
    let surface = case.avl.surfaces[0].name.trim().to_string();
    let paths = ["Sref".to_string(), format!("{surface}.section2.chord")];
    let columns: Vec<String> = OUTPUTS
        .iter()
        .chain(&DERIVATIVES)
        .map(|c| (*c).to_string())
        .collect();
    // T3387: fast unless `--exact` or the file says otherwise.
    let text = std::fs::read_to_string(d.join("sweep.toml")).unwrap();
    assert!(!text.contains("fast"));
    let slow = text.replacen("[sweep]", "[sweep]\nfast = false", 1);
    std::fs::write(d.join("slow.toml"), slow).unwrap();
    let mut texts = Vec::new();
    for (file, tol, extra, fast) in [
        ("sweep.toml", 1e-6, &[][..], true),
        ("sweep.toml", 1e-2, &["--tol=0.01"], true),
        ("sweep.toml", 1e-6, &["--exact"], false),
        ("slow.toml", 1e-6, &[], false),
        ("slow.toml", 1e-6, &["--fast"], true),
    ] {
        let list = paths.join(",");
        let mut args = vec!["sweep", file, "--sensitivities", &list];
        args.extend(extra);
        let out = volar(&d, &args);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
        let (head, rows) = table(&out);
        assert_eq!(head, header(&columns));
        let want = estimated_sensitivities(
            &case.avl,
            &d,
            false,
            &base,
            &[],
            &paths.clone().map(|p| (p, None)),
            tol,
            AxisOptions::default(),
            fast,
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        for (row, e) in rows.iter().zip(&want) {
            let s = &e.sensitivity;
            let v = s.derivatives.as_ref().unwrap();
            check(row, &s.path, s.value, s.step, v, &e.error);
        }
        texts.push(out.stdout);
        args.push("--json");
        let v: serde_json::Value = serde_json::from_slice(&volar(&d, &args).stdout).unwrap();
        assert_eq!(v["fast"], fast, "{args:?}");
    }
    assert!(texts[0] == texts[4] && texts[2] == texts[3] && texts[0] != texts[2]);
    // Given twice, and into a file, which is not replaced without --force.
    let once = volar(&d, &["sweep", "sweep.toml", "--sensitivities", "Sref,Cref"]);
    let twice = [
        "sweep",
        "sweep.toml",
        "--sensitivities=Sref",
        "--sensitivities=Cref",
        "-o",
        "s.csv",
    ];
    assert_eq!(volar(&d, &twice).status.code(), Some(0));
    assert_eq!(std::fs::read(d.join("s.csv")).unwrap(), once.stdout);
    let again = volar(&d, &twice);
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&again.stderr),
        "volar sweep: s.csv exists; add --force to replace it\n"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_trimmed_case_is_trimmed_again_on_each_side() {
    let d = folder("trimmed");
    let case = volar_io::case::load(&d.join("plane.avl")).unwrap();
    let controls = case.avl.control_names();
    let c = case_constraints(&case.run, &case.avl.header, controls.len(), 0).unwrap();
    let columns = trimmed_columns(&c, &controls);
    for fast in [true, false] {
        let mut args = vec!["sweep", "plane.toml", "--sensitivities", "STAB.angle", "-q"];
        args.extend((!fast).then_some("--exact"));
        let out = volar(&d, &args);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
        let (head, rows) = table(&out);
        assert_eq!(head, header(&columns));
        assert!(head.contains(&"d(trim(elevator))".to_string()));
        let want = trimmed_sensitivities(
            &case.avl,
            &d,
            false,
            &c,
            &[],
            &[("STAB.angle".to_string(), None)],
            Some(1e-6),
            AxisOptions::default(),
            fast,
        )
        .unwrap();
        assert_eq!((rows.len(), want.len()), (1, 1));
        let v = want[0].derivatives.as_ref().unwrap();
        check(
            &rows[0],
            "STAB.angle",
            want[0].value,
            want[0].step,
            v,
            &want[0].error,
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T2607: the file's `sensitivity_steps` and `sensitivity_tol` count for the
/// paths it lists, in any order; `--tol` wins over the file's tolerance.
#[test]
fn the_files_steps_and_tolerance_count() {
    let d = folder("control");
    let text = std::fs::read_to_string(d.join("sweep.toml")).unwrap();
    let text = text.replace("\r\n", "\n");
    assert_eq!(text.matches("[output]\n").count(), 1);
    let steps = text.replace(
        "[output]\n",
        "[output]\nsensitivities = [\"Cref\", \"Sref\"]\nsensitivity_steps = [0.25, 0.5]\n",
    );
    let both = steps.replace("[output]\n", "[output]\nsensitivity_tol = 0.05\n");
    std::fs::write(d.join("steps.toml"), &steps).unwrap();
    std::fs::write(d.join("both.toml"), &both).unwrap();
    let case = volar_io::case::load(&d.join("sub.avl")).unwrap();
    let n = case.avl.control_names().len();
    let sweep = volar_io::sweep::parse_sweep(&both).unwrap();
    let base = case_values(&case.run, &case.avl.header, n, sweep.case.unwrap_or(1) - 1).unwrap();
    // Bref is not in the file: the default step.
    let paths = [
        ("Sref".to_string(), Some(0.5)),
        ("Bref".to_string(), None),
        ("Cref".to_string(), Some(0.25)),
    ];
    let mut texts = Vec::new();
    for (file, flag, tol) in [
        ("steps.toml", None, 1e-6),
        ("both.toml", None, 0.05),
        ("both.toml", Some("--tol=0.001"), 1e-3),
    ] {
        let mut args = vec!["sweep", file, "--sensitivities=Sref,Bref,Cref"];
        args.extend(flag);
        let out = volar(&d, &args);
        assert_eq!(out.status.code(), Some(0), "{file} {flag:?}");
        let (_, rows) = table(&out);
        let axes = AxisOptions::default();
        let want =
            estimated_sensitivities(&case.avl, &d, false, &base, &[], &paths, tol, axes, true)
                .unwrap();
        assert_eq!(rows.len(), 3);
        for (row, e) in rows.iter().zip(&want) {
            let s = &e.sensitivity;
            let v = s.derivatives.as_ref().unwrap();
            check(row, &s.path, s.value, s.step, v, &e.error);
        }
        texts.push(out.stdout);
    }
    assert!(texts[0] != texts[1] && texts[1] != texts[2] && texts[0] != texts[2]);
    let _ = std::fs::remove_dir_all(&d);
}

/// T2609: `all` is every path of the model but the header values its run case
/// holds its own of (T3244), each row as when asked for by name; `--columns` keeps those columns' cells, in its order.
#[test]
fn every_path_and_chosen_columns() {
    let d = folder("all");
    let avl = volar_io::case::load(&d.join("sub.avl")).unwrap().avl;
    let mut paths = volar_io::avl::model_paths(&avl);
    let before = paths.len();
    paths.retain(|p| !["Mach", "Xref", "Yref", "Zref", "CDp"].contains(&&**p));
    assert_eq!(paths.len(), before - 5);
    assert!(paths.len() > 20);
    let all = volar(
        &d,
        &["sweep", "sweep.toml", "--sensitivities=all", "--tol=1e-3"],
    );
    let (head, rows) = table(&all);
    let names: Vec<&String> = rows.iter().map(|r| &r[0]).collect();
    assert_eq!(names, paths.iter().collect::<Vec<_>>());
    // T2642: `shape` is those of them that change the airplane's shape.
    let shape = volar(
        &d,
        &["sweep", "sweep.toml", "--sensitivities=shape", "--tol=1e-3"],
    );
    let (h, few) = table(&shape);
    assert_eq!(h, head);
    let want = volar_io::avl::shape_paths(&avl);
    assert!(want.len() > 10 && want.len() + 9 < paths.len());
    let want: Vec<&Vec<String>> = rows.iter().filter(|r| want.contains(&r[0])).collect();
    assert_eq!(few.iter().collect::<Vec<_>>(), want);
    // Every third path by name.
    let some: Vec<&str> = paths.iter().step_by(3).map(String::as_str).collect();
    let list = format!("--sensitivities={}", some.join(","));
    let (_, by_name) = table(&volar(&d, &["sweep", "sweep.toml", &list, "--tol=1e-3"]));
    assert_eq!(by_name.len(), some.len());
    for (r, k) in by_name.iter().zip((0..rows.len()).step_by(3)) {
        assert_eq!(*r, rows[k]);
    }
    let picked = volar(
        &d,
        &[
            "sweep",
            "sweep.toml",
            &list,
            "--tol=1e-3",
            "--columns",
            "Cma,CL",
        ],
    );
    let (h, few) = table(&picked);
    assert_eq!(
        h,
        [
            "path",
            "value",
            "step",
            "d(Cma)",
            "bound(Cma)",
            "d(CL)",
            "bound(CL)",
            "error"
        ]
    );
    let at: Vec<usize> = h
        .iter()
        .map(|c| head.iter().position(|x| x == c).unwrap())
        .collect();
    for (r, full) in few.iter().zip(&by_name) {
        let want: Vec<&String> = at.iter().map(|&k| &full[k]).collect();
        assert_eq!(r.iter().collect::<Vec<_>>(), want);
    }
    // The JSON keeps them too.
    let json = volar(
        &d,
        &[
            "sweep",
            "sweep.toml",
            "--sensitivities=Sref",
            "--columns=CL",
            "--json",
        ],
    );
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(v["columns"], serde_json::json!(["CL"]));
    assert_eq!(v["paths"][0]["bounds"].as_object().unwrap().len(), 1);
    let known: Vec<&str> = head[3..head.len() - 1]
        .iter()
        .step_by(2)
        .map(|c| &c[2..c.len() - 1])
        .collect();
    for (args, code, want) in [
        (
            &["--sensitivities=Sref", "--columns=CL,Cmtot"][..],
            1,
            format!(
                "volar sweep: --columns: `Cmtot` is not a column ({}); did you mean `Cm`?\n",
                known.join(", ")
            ),
        ),
        (
            &["--sensitivities=Sref", "--columns=CL,Lift"],
            1,
            format!(
                "volar sweep: --columns: `Lift` is not a column ({})\n",
                known.join(", ")
            ),
        ),
        (
            &["--sensitivities=Sref", "--columns=CL,CL"],
            1,
            "volar sweep: --columns: column `CL` is given twice\n".to_string(),
        ),
        // `all` and `shape` stand alone.
        (
            &["--sensitivities=shape,Sref"],
            1,
            format!(
                "volar sweep: --sensitivities: {}\n",
                volar_io::avl::model_value(&avl, "shape").unwrap_err()
            ),
        ),
        (
            &["--sensitivities=Sref,all"],
            1,
            format!(
                "volar sweep: --sensitivities: {}\n",
                volar_io::avl::model_value(&avl, "all").unwrap_err()
            ),
        ),
    ] {
        let out = volar(&d, &[&["sweep", "sweep.toml"], args].concat());
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(out.stdout.is_empty());
        assert_eq!(String::from_utf8_lossy(&out.stderr), want);
    }
    let out = volar(&d, &["sweep", "sweep.toml", "--columns=CL"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&d);
}

/// T2613: `--sort` orders the unsorted table's rows by the size of
/// derivative times value, `--top` keeps the first of them, and the column
/// sorted by need not be printed.
#[test]
fn the_strongest_paths_first() {
    let d = folder("sort");
    let base = ["sweep", "sweep.toml", "--sensitivities=all", "--tol=1e-3"];
    let run = |args: &[&str]| volar(&d, &[&base, args].concat());
    let (head, plain) = table(&run(&[]));
    for column in ["CL", "Cma", "Cn"] {
        let at = head
            .iter()
            .position(|h| *h == format!("d({column})"))
            .unwrap();
        let size = |r: &[String]| {
            let x = |k: usize| r[k].parse::<f64>().unwrap();
            (x(at) * x(1)).abs()
        };
        let mut want = plain.clone();
        want.sort_by(|a, b| size(b).partial_cmp(&size(a)).unwrap());
        assert_ne!(want, plain, "{column}");
        let (h, sorted) = table(&run(&["--sort", column]));
        assert_eq!(h, head);
        assert_eq!(sorted, want, "{column}");
        let (_, few) = table(&run(&["--sort", column, "--top=3"]));
        assert_eq!(few, want[..3], "{column}");
        // The rows of another column's table, in the same order.
        let (h, cd) = table(&run(&["--sort", column, "--top=4", "--columns=CD"]));
        assert_eq!(h, ["path", "value", "step", "d(CD)", "bound(CD)", "error"]);
        let k = head.iter().position(|h| h == "d(CD)").unwrap();
        for (r, w) in cd.iter().zip(&want) {
            assert_eq!((&r[0], &r[3], &r[4]), (&w[0], &w[k], &w[k + 1]));
        }
        assert_eq!(cd.len(), 4);
        let json = run(&["--sort", column, "--top=3", "--json"]);
        let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
        let names: Vec<&str> = v["paths"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["path"].as_str().unwrap())
            .collect();
        assert_eq!(names, want[..3].iter().map(|r| &r[0]).collect::<Vec<_>>());
    }
    // An unknown column, refused before any solve; `--top` needs `--sort`.
    let known: Vec<&str> = OUTPUTS.iter().chain(&DERIVATIVES).copied().collect();
    let out = run(&["--sort=Lift"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "volar sweep: --sort: `Lift` is not a column ({})\n",
            known.join(", ")
        )
    );
    // T2931: AVL's label of a column.
    let out = run(&["--sort=CLtot"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "volar sweep: --sort: `CLtot` is not a column ({}); did you mean `CL`?\n",
            known.join(", ")
        )
    );
    for (args, says) in [
        (&["--top=3"][..], "--sort <NAME>"),
        (
            &["--sort=CL", "--top=0"],
            "invalid value '0' for '--top <N>'",
        ),
        (
            &["--sort=CL", "--top=x"],
            "invalid value 'x' for '--top <N>'",
        ),
    ] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(err.contains(says), "{err}");
    }
    let out = volar(&d, &["sweep", "sweep.toml", "--sort=CL"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn refusals_and_failed_paths() {
    let d = folder("refused");
    let fails = |args: &[&str], code: i32| {
        let out = volar(&d, args);
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        (out.stdout, String::from_utf8(out.stderr).unwrap())
    };
    let (out, err) = fails(&["sweep", "sweep.toml", "--sensitivities", "Sref,Lift"], 1);
    assert!(out.is_empty());
    let lift = volar_io::case::load(&d.join("sub.avl")).unwrap().avl;
    let why = volar_io::avl::model_value(&lift, "Lift").unwrap_err();
    assert_eq!(err, format!("volar sweep: --sensitivities: {why}\n"));
    // T2605: the refusal names the key meant.
    let wing_y = format!("{}.section2.y", lift.surfaces[0].name.trim());
    let (_, err) = fails(&["sweep", "sweep.toml", "--sensitivities", &wing_y], 1);
    assert!(err.ends_with("; did you mean `yle`?\n"), "{err}");
    for tol in ["0", "-1", "nan", "x"] {
        let t = format!("--tol={tol}");
        let (_, err) = fails(&["sweep", "sweep.toml", "--sensitivities=Sref", &t], 2);
        assert!(
            err.starts_with(&format!(
                "error: invalid value '{tol}' for '--tol <TOL>': must be a finite number above zero"
            )),
            "{err}"
        );
    }
    let (_, err) = fails(&["sweep", "sweep.toml", "--tol=0.1"], 2);
    assert!(err.contains("--sensitivities <PATH,...>"), "{err}");
    let (_, err) = fails(
        &["sweep", "sweep.toml", "--sensitivities=Sref", "--dry-run"],
        2,
    );
    assert!(err.contains("cannot be used with"), "{err}");
    // A base case past Mach 1 solves no side: the row says so.
    let run = std::fs::read_to_string(d.join("sub.run")).unwrap();
    let mach = run
        .lines()
        .find(|l| l.trim_start().starts_with("Mach"))
        .unwrap()
        .to_string();
    std::fs::write(
        d.join("sub.run"),
        run.replacen(&mach, " Mach      =   1.2", 1),
    )
    .unwrap();
    let (out, err) = fails(&["sweep", "sweep.toml", "--sensitivities=Sref", "-q"], 1);
    assert_eq!(err, "volar sweep: 1 of 1 paths failed\n");
    let text = String::from_utf8(out).unwrap();
    let row = text.lines().nth(1).unwrap();
    assert!(row.starts_with("Sref,"), "{row}");
    assert!(row.contains(&format!(",{}", ",".repeat(2 * 16))), "{row}");
    assert!(row.contains("Mach"), "{row}");
    // T2613: `--top` leaves rows out, not the count of what failed.
    let two = "--sensitivities=Sref,Cref";
    let (out, err) = fails(
        &["sweep", "sweep.toml", two, "--sort=CL", "--top=1", "-q"],
        1,
    );
    assert_eq!(err, "volar sweep: 2 of 2 paths failed\n");
    assert_eq!(String::from_utf8(out).unwrap().lines().count(), 2);
    let _ = std::fs::remove_dir_all(&d);
}

/// T3398: `--doubled` puts beside each number the one of the same file at
/// twice its vortex counts: bit for bit both files' own tables, for a direct
/// case and one that trims, whichever columns and rows are kept.
#[test]
fn doubled_is_the_refined_files_own_table() {
    let d = folder("doubled");
    for (file, model, paths) in [
        (
            "sweep.toml",
            "sub.avl",
            "Sref,Horizontal tail.section2.chord",
        ),
        ("plane.toml", "plane.avl", "WING.angle,STAB.section2.chord"),
    ] {
        // Read again, the refined file is the refined model.
        let case = volar_io::case::load(&d.join(model)).unwrap();
        let twice = volar_aero::convergence::refined(&case.avl, 2);
        let text = volar_io::avl::write_avl(&twice).unwrap();
        assert_eq!(
            volar_io::avl::parse_avl(&text).unwrap().surfaces.len(),
            twice.surfaces.len()
        );
        std::fs::write(d.join(format!("twice-{model}")), text).unwrap();
        let stem = model.strip_suffix(".avl").unwrap();
        let sweep = std::fs::read_to_string(d.join(file))
            .unwrap()
            .replace("\r\n", "\n");
        let named = format!("model = \"{model}\"\n");
        assert!(sweep.contains(&named));
        let mut to = format!("model = \"twice-{model}\"\n");
        if !sweep.contains("\nrun = ") {
            to += &format!("run = \"{stem}.run\"\n");
        }
        if d.join(format!("{stem}.mass")).exists() && !sweep.contains("\nmass = ") {
            to += &format!("mass = \"{stem}.mass\"\n");
        }
        std::fs::write(
            d.join(format!("twice-{file}")),
            sweep.replacen(&named, &to, 1),
        )
        .unwrap();
        let columns = "--columns=CD,CL,Cma";
        for extra in [
            &[][..],
            &[columns],
            &[columns, "--sort=CD", "--top=1"],
            &["--exact", "--tol=1e-3"],
        ] {
            let run = |file: &str, more: &[&str]| {
                let mut args = vec!["sweep", file, "-q", "--sensitivities", paths];
                args.extend(extra);
                args.extend(more);
                let out = volar(&d, &args);
                assert_eq!(
                    (out.status.code(), &out.stderr[..]),
                    (Some(0), &b""[..]),
                    "{args:?}"
                );
                table(&out)
            };
            let own = run(file, &[]);
            let fine = run(&format!("twice-{file}"), &[]);
            let both = run(file, &["--doubled"]);
            assert_eq!(both.1.len(), own.1.len());
            // `path,value,step`, then four cells for each output.
            let n = (own.0.len() - 4) / 2;
            assert_eq!(both.0.len(), 4 + 4 * n);
            let merged = |own: &[String], fine: &[String]| {
                let mut row = own[..3].to_vec();
                for k in 0..n {
                    let at = 3 + 2 * k..5 + 2 * k;
                    row.extend_from_slice(&own[at.clone()]);
                    row.extend_from_slice(&fine[at]);
                }
                row.push(String::new());
                row
            };
            for row in &both.1 {
                let of = |t: &[Vec<String>]| t.iter().find(|r| r[0] == row[0]).unwrap().clone();
                // The strongest path of the finer model may be another one.
                let fine = if extra.contains(&"--top=1") {
                    let args = [
                        "sweep",
                        &format!("twice-{file}"),
                        "-q",
                        "--sensitivities",
                        paths,
                        columns,
                    ];
                    of(&table(&volar(&d, &args)).1)
                } else {
                    of(&fine.1)
                };
                assert_eq!(*row, merged(&of(&own.1), &fine), "{extra:?}");
                assert_ne!(row[3..5], row[5..7], "{}", row[0]);
            }
            let mut head: Vec<String> = ["path", "value", "step"].map(str::to_string).to_vec();
            for c in own.0[3..own.0.len() - 1].iter().step_by(2) {
                let c = c.strip_prefix("d(").unwrap().strip_suffix(')').unwrap();
                let names = ["d", "bound", "doubled", "doubled_bound"];
                head.extend(names.map(|w| format!("{w}({c})")));
            }
            head.push("error".to_string());
            assert_eq!(both.0, head);
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T3415: the counts of the numbers that the mesh decides, at the edges of the
/// rule, and their words.
#[test]
fn the_mesh_decides_counts() {
    use volar_cli::sensitivities::{MeshDecides, Table, mesh_decides};
    let row = |numbers: &[(f64, f64)], failed: bool| {
        let (d, error): (Vec<f64>, Vec<f64>) = numbers.iter().copied().unzip();
        volar_aero::geomsens::TrimmedSensitivity {
            path: "Sref".to_string(),
            value: 2.0,
            step: 0.5,
            derivatives: if failed { Err("no".to_string()) } else { Ok(d) },
            error,
            relative_error: f64::NAN,
            halvings: 0,
        }
    };
    let of = |rows: Vec<_>, doubled: Option<Vec<_>>| {
        let table = Table {
            columns: vec!["CL".to_string()],
            rows,
            doubled,
            failed: 0,
            total: 1,
            fast: true,
        };
        mesh_decides(&table).map(|m| (m.numbers, m.signs, m.apart))
    };
    let one = |own: (f64, f64), twice: (f64, f64)| {
        of(vec![row(&[own], false)], Some(vec![row(&[twice], false)])).unwrap()
    };
    // A tenth of the larger one, and just over it, either way round.
    assert_eq!(one((1.0, 0.0), (0.9, 0.0)), (1, 0, 0));
    assert_eq!(one((1.0, 0.0), (0.89, 0.0)), (1, 0, 1));
    assert_eq!(one((-0.89, 0.0), (-1.0, 0.0)), (1, 0, 1));
    assert_eq!(one((1.0, 0.0), (-1.0, 0.0)), (1, 1, 0));
    // Within its bound a number is 0: round-off has no sign.
    assert_eq!(one((1e-17, 1e-15), (-3e-17, 1e-15)), (1, 0, 0));
    assert_eq!(one((1e-17, 1e-15), (-3e-17, 1e-18)), (1, 0, 1));
    assert_eq!(one((0.0, 0.0), (0.0, 0.0)), (1, 0, 0));
    assert_eq!(one((1.0, 0.0), (0.0, 0.0)), (1, 0, 1));
    // Not without the doubled counts, nor for what is not there in both.
    assert_eq!(of(vec![row(&[(1.0, 0.0)], false)], None), None);
    let bad = || row(&[(1.0, 0.0)], true);
    assert_eq!(of(vec![bad()], Some(vec![bad()])), None);
    let own = vec![bad(), row(&[(1.0, 0.0), (2.0, 0.0)], false), bad()];
    let twice = vec![
        row(&[(1.0, 0.0), (2.0, 0.0)], false),
        row(&[(f64::NAN, 0.0), (-2.0, 0.0)], false),
        bad(),
    ];
    assert_eq!(of(own, Some(twice)), Some((1, 1, 0)));

    let said = |numbers, signs, apart| {
        let found = MeshDecides {
            numbers,
            signs,
            apart,
        };
        found.to_string()
    };
    let head = "at twice the vortex counts";
    let tail = "those are the mesh's more than the airplane's";
    assert_eq!(
        said(8, 0, 0),
        format!("{head} all 8 numbers keep their sign and stay within a tenth")
    );
    assert_eq!(
        said(1, 0, 0),
        format!("{head} the number keeps its sign and stays within a tenth")
    );
    assert_eq!(
        said(1, 1, 0),
        format!("{head} 1 of 1 number changes sign and 0 more move by over a tenth; {tail}")
    );
    assert_eq!(
        said(9, 2, 1),
        format!("{head} 2 of 9 numbers change sign and 1 more moves by over a tenth; {tail}")
    );
}

/// T3415: the note on stderr has the counts of the table on stdout, and is
/// not there with `-q`, `--json` or without `--doubled`.
#[test]
fn the_mesh_decides_note() {
    let d = folder("decides");
    let args = [
        "sweep",
        "sweep.toml",
        "--sensitivities",
        "Sref,Horizontal tail.section2.chord",
    ];
    let run = |more: &[&str]| {
        let out = volar(&d, &[&args[..], more].concat());
        assert_eq!(out.status.code(), Some(0), "{more:?}");
        let err = String::from_utf8(out.stderr.clone()).unwrap();
        let notes: Vec<String> = (err.lines())
            .filter(|l| l.contains("vortex counts"))
            .map(str::to_string)
            .collect();
        (table(&out).1, notes)
    };
    let (rows, notes) = run(&["--doubled"]);
    let (mut numbers, mut signs, mut apart) = (0, 0, 0);
    for row in &rows {
        for cell in row[3..row.len() - 1].chunks(4) {
            let [a, e, b, f] = [0, 1, 2, 3].map(|k| cell[k].parse::<f64>().unwrap());
            let a = if a.abs() <= e { 0.0 } else { a };
            let b = if b.abs() <= f { 0.0 } else { b };
            numbers += 1;
            signs += usize::from(a * b < 0.0);
            apart += usize::from(a * b >= 0.0 && (a - b).abs() > 0.1 * a.abs().max(b.abs()));
        }
    }
    assert!(numbers > 20 && signs + apart > 0, "{signs} {apart}");
    let found = volar_cli::sensitivities::MeshDecides {
        numbers,
        signs,
        apart,
    };
    assert_eq!(notes, [format!("volar sweep: note: {found}")]);
    assert!(run(&["--doubled", "-q"]).1.is_empty());
    assert!(run(&[]).1.is_empty());
    let out = volar(&d, &[&args[..], &["--doubled", "--json"]].concat());
    assert!(out.status.success() && out.stderr.is_empty());
    // T3423: the JSON has the counts, whose numbers the CSV's are.
    let json = |out: &[u8]| -> serde_json::Value { serde_json::from_slice(out).unwrap() };
    assert_eq!(
        json(&out.stdout)["mesh_decides"],
        serde_json::json!({"numbers": numbers, "signs": signs, "apart": apart})
    );
    let out = volar(&d, &[&args[..], &["--json"]].concat());
    assert!(json(&out.stdout).get("mesh_decides").is_none());
    let _ = std::fs::remove_dir_all(&d);
}

/// T3398: a path that fails at only one of the counts keeps the other's
/// numbers, and says which failed.
#[test]
fn a_path_that_fails_at_one_of_the_counts() {
    let row = |derivatives: Result<Vec<f64>, String>| volar_aero::geomsens::TrimmedSensitivity {
        path: "Sref".to_string(),
        value: 2.0,
        step: 0.5,
        error: derivatives.as_ref().map_or(Vec::new(), |d| d.clone()),
        derivatives,
        relative_error: f64::NAN,
        halvings: 0,
    };
    let columns = ["CL".to_string(), "CD".to_string()];
    let ok = || row(Ok(vec![1.5, -0.25]));
    let bad = || row(Err("geometry: too\nfine, here".to_string()));
    let line = |own, twice| {
        let text = volar_aero::sweep::doubled_sensitivities_csv(&columns, &[own], &[twice]);
        text.lines().nth(1).unwrap().to_string()
    };
    assert_eq!(
        line(ok(), ok()),
        "Sref,2,0.5,1.5,1.5,1.5,1.5,-0.25,-0.25,-0.25,-0.25,"
    );
    let why = "geometry: too fine; here";
    assert_eq!(
        line(ok(), bad()),
        format!("Sref,2,0.5,1.5,1.5,,,-0.25,-0.25,,,doubled: {why}")
    );
    assert_eq!(
        line(bad(), ok()),
        format!("Sref,2,0.5,,,1.5,1.5,,,-0.25,-0.25,{why}")
    );
    assert_eq!(line(bad(), bad()), format!("Sref,2,0.5,,,,,,,,,{why}"));
}

/// T3398: a model AVL would not build at twice its counts is refused before
/// anything is solved; one whose strips are only too many for AVL's arrays
/// is solved.
#[test]
fn doubled_past_avls_limits() {
    let d = folder("doubled-limits");
    std::fs::write(
        d.join("w.toml"),
        "[sweep]\nmodel = \"w.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n",
    )
    .unwrap();
    let run = |counts: &str, args: &[&str]| {
        let wing = |name: &str, x: f64| {
            format!(
                "SURFACE\n{name}\n{counts}\nYDUPLICATE\n0\nSECTION\n{x} 0 0 1 2\nSECTION\n{x} 4 0 1 2\n"
            )
        };
        let text = format!(
            "W\n0.0\n0 0 0\n4 1 4\n0 0 0\n{}{}",
            wing("W", 0.0),
            wing("T", 6.0)
        );
        std::fs::write(d.join("w.avl"), text).unwrap();
        let mut all = vec!["sweep", "w.toml", "--sensitivities=Sref", "--columns=CL"];
        all.extend(args);
        let out = volar(&d, &all);
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    for (counts, why) in [
        ("26 1.0 4 0.0", "twice its Nchordwise is 52, over AVL's 50"),
        (
            "1 1.0 250 0.0",
            "twice its Nspanwise is 500, over AVL's 499",
        ),
    ] {
        for json in [&["--doubled"][..], &["--doubled", "--json"]] {
            let want = format!("volar sweep: w.avl: surface 'W': {why}\n");
            assert_eq!(
                run(counts, json),
                (Some(1), String::new(), want),
                "{counts}"
            );
        }
    }
    // 4 x 130 strips at twice the counts, over AVL's 500.
    let (code, out, err) = run("1 1.0 65 0.0", &["--doubled"]);
    // T3415's note alone: 0.02 apart at most, below.
    let note = "volar sweep: note: at twice the vortex counts the number keeps its sign and stays \
                within a tenth\n";
    assert_eq!((code, err.as_str()), (Some(0), note));
    let cells: Vec<f64> = (out.lines().nth(1).unwrap().split(','))
        .skip(1)
        .take(6)
        .map(|c| c.parse().unwrap())
        .collect();
    let (own, twice) = (cells[2], cells[4]);
    assert!(
        own < 0.0 && own != twice && (own - twice).abs() < 0.02 * own.abs(),
        "{out}"
    );
    let (code, _, err) = {
        let out = volar(&d, &["sweep", "w.toml", "--doubled"]);
        (
            out.status.code(),
            (),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    assert!(
        code == Some(2) && err.contains("--sensitivities <PATH,...>"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&d);
}
