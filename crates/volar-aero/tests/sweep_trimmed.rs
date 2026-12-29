//! T1553: a sweep whose base run case needs trim (plane.run case 1:
//! alpha -> CL, aileron -> Cl, elevator -> Cm, rudder -> Cn) trims every
//! point with EXEC as `volar trim` does (`volar_aero::exec::exec` from a
//! fresh session's state, the bodies about the case's reference point),
//! bit for bit, with the Newton step count and the trimmed variables;
//! a point whose trim fails carries AVL's message.

use std::path::PathBuf;
use volar_aero::exec::{
    AxisOptions, RunConstraints, Session, TRIM_ITERATIONS, case_constraints, exec,
};
use volar_aero::sweep::{read_sweep_file_csv, run_sweep_file};
use volar_testdata::workspace_root;

fn plane() -> PathBuf {
    workspace_root().join("reference/avl-3.52/runs/plane.avl")
}

/// A fresh folder holding `sweep` as sweep.toml (the model named by its
/// absolute path).
fn folder(name: &str, sweep: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-trimmed-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("sweep.toml"), sweep).unwrap();
    d
}

fn head(params: &str, columns: &str) -> String {
    format!(
        "[sweep]\nmodel = {:?}\ncase = 1\n\n{params}\n[output]\ncolumns = [{columns}]\n",
        plane().display().to_string()
    )
}

/// The base constraints of plane.run case 1.
fn base() -> (volar_io::case::Case, RunConstraints) {
    let p = plane();
    let case = volar_io::case::load_with(
        &p,
        &volar_io::case::companion_path(&p, "mass"),
        &volar_io::case::companion_path(&p, "run"),
    )
    .unwrap();
    let n = case.avl.control_names().len();
    let c = case_constraints(&case.run, &case.avl.header, n, 0).unwrap();
    (case, c)
}

fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

#[test]
fn every_point_is_trimmed_as_volar_trim_does() {
    let sweep = head(
        "[[parameter]]\npath = \"Sref\"\nvalues = [12, 1200]\n\n\
         [[parameter]]\npath = \"beta\"\nvalues = [0, 2]\n\n\
         [[parameter]]\npath = \"Mach\"\nvalues = [0, 0.3]\n",
        "\"CL\", \"CD\", \"Cl\", \"Cm\", \"Cn\", \"CLa\"",
    );
    let d = folder("all", &sweep);
    let text = run_sweep_file(&d.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    let table = read_sweep_file_csv(&text).unwrap();
    assert_eq!(table.parameters, ["Sref", "beta", "Mach"]);
    assert_eq!(
        table.outputs,
        [
            "CL",
            "CD",
            "Cl",
            "Cm",
            "Cn",
            "CLa",
            "iterations",
            "trim(alpha)",
            "trim(aileron)",
            "trim(elevator)",
            "trim(rudder)"
        ]
    );
    assert_eq!(table.rows.len(), 8);
    let (case, c0) = base();
    let dir = plane().parent().unwrap().to_path_buf();
    let mut failed = 0;
    for row in &table.rows {
        let [sref, beta, mach] = row.values[..] else {
            panic!()
        };
        let mut file = case.avl.clone();
        volar_io::avl::set_model_value(&mut file, "Sref", sref).unwrap();
        let mesh = volar_geom::mesh::Mesh::from_avl(&file, &dir, false).unwrap();
        let mut c = c0.clone();
        c.conval[1] = beta; // beta's own constraint
        c.mach = mach;
        let start = Session::new().start(&c, mesh.n_controls);
        let want = exec(
            &file,
            &mesh,
            &c.icon,
            &c.conval,
            &start,
            &[],
            TRIM_ITERATIONS,
            AxisOptions::default(),
            c.xyz_ref,
        );
        match (&row.result, want) {
            (Ok(v), Ok(t)) => {
                let l = &t.solution.totals.loads;
                assert_eq!(v[0].to_bits(), l.cl.to_bits());
                assert_eq!(v[1].to_bits(), l.cd.to_bits());
                assert_eq!(v[2].to_bits(), l.cm.x.to_bits());
                assert_eq!(v[3].to_bits(), l.cm.y.to_bits());
                assert_eq!(v[4].to_bits(), l.cm.z.to_bits());
                // Trimmed: CL at the run case's 0.39051, moments zero.
                assert!((v[0] - 0.390_510).abs() < 1e-9, "{}", v[0]);
                assert!(v[2].abs() < 1e-9 && v[3].abs() < 1e-9 && v[4].abs() < 1e-9);
                #[allow(clippy::cast_precision_loss)]
                let steps = t.steps.len() as f64;
                assert_eq!(v[6], steps);
                assert!(
                    close(v[7], t.point.alpha.to_degrees()),
                    "{} {}",
                    v[7],
                    t.point.alpha
                );
                for k in 0..3 {
                    assert_eq!(v[8 + k].to_bits(), t.point.delcon[k].to_bits());
                }
            }
            (Err(e), Err(t)) => {
                assert_eq!(e, &t.to_string());
                failed += 1;
            }
            (got, want) => panic!("{row:?}: {got:?} vs {want:?}"),
        }
    }
    // Sref 1200 needs an alpha past the limit: AVL's message.
    assert_eq!(failed, 4);
    for row in table.rows.iter().filter(|r| r.values[0] == 1200.0) {
        let e = row.result.as_ref().unwrap_err();
        assert!(e.starts_with("Cannot trim.  Alpha too large."), "{e}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_parameter_makes_its_variable_direct() {
    // alpha and elevator set directly: only aileron and rudder are
    // trimmed; CL and Cm are whatever those values give.
    let sweep = head(
        "[[parameter]]\npath = \"alpha\"\nvalues = [1, 3]\n\n\
         [[parameter]]\npath = \"elevator\"\nvalues = [-2]\n",
        "\"CL\", \"Cm\"",
    );
    let d = folder("direct", &sweep);
    let text = run_sweep_file(&d.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    assert_eq!(
        text.lines().next(),
        Some("alpha,elevator,CL,Cm,iterations,trim(aileron),trim(rudder),error")
    );
    let table = read_sweep_file_csv(&text).unwrap();
    let (case, c0) = base();
    let dir = plane().parent().unwrap().to_path_buf();
    let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, false).unwrap();
    for row in &table.rows {
        let mut c = c0.clone();
        c.icon[0] = 1; // alpha -> alpha
        c.conval[0] = row.values[0];
        let elevator = 5 + 1; // the second control
        c.icon[elevator] = 10 + 2;
        c.conval[10 + 1] = row.values[1];
        let start = Session::new().start(&c, mesh.n_controls);
        let t = exec(
            &case.avl,
            &mesh,
            &c.icon,
            &c.conval,
            &start,
            &[],
            TRIM_ITERATIONS,
            AxisOptions::default(),
            c.xyz_ref,
        )
        .unwrap();
        let v = row.result.as_ref().unwrap();
        assert_eq!(v[0].to_bits(), t.solution.totals.loads.cl.to_bits());
        assert_eq!(v[1].to_bits(), t.solution.totals.loads.cm.y.to_bits());
        assert_eq!(t.point.delcon[1], -2.0);
        assert!(close(t.point.alpha.to_degrees(), row.values[0]));
        assert_eq!(v[3].to_bits(), t.point.delcon[0].to_bits());
        assert_eq!(v[4].to_bits(), t.point.delcon[2].to_bits());
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T2602: sensitivity columns of a trimmed sweep are, bit for bit,
/// `trimmed_sensitivities` of each row's edited file and constraints, the
/// trimmed variables' own ones last; without the key the table is the same
/// with those columns gone. A point that can't trim leaves them empty.
#[test]
fn sensitivities_of_a_trimmed_sweep() {
    use volar_aero::geomsens::{trimmed_columns, trimmed_sensitivities};
    let plain = head(
        "[[parameter]]\npath = \"CL\"\nvalues = [0.4, 50]\n\n\
         [[parameter]]\npath = \"Bref\"\nvalues = [15, 14]\n\n\
         [[parameter]]\npath = \"rudder\"\nvalues = [3]\n",
        "\"CL\", \"CDff\", \"Cma\", \"Cl_stab\", \"Cn\"",
    );
    let sweep = plain.replace(
        "columns = [",
        "sensitivities = [\"WING.section2.chord\", \"STAB.angle\"]\ncolumns = [",
    );
    let run = |tag: &str, text: &str| {
        let d = folder(tag, text);
        let csv = run_sweep_file(&d.join("sweep.toml"), AxisOptions::default(), None).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        csv
    };
    let csv = run("sens", &sweep);
    let header = csv.lines().next().unwrap();
    let of = |columns: &str, path: &str| -> String {
        let all = columns.split(',').map(|c| format!("d({c})/d({path})"));
        all.collect::<Vec<_>>().join(",")
    };
    let (outputs, trims) = (
        "CL,CDff,Cma,Cl_stab,Cn",
        "trim(alpha),trim(aileron),trim(elevator)",
    );
    let (w, s) = ("WING.section2.chord", "STAB.angle");
    assert_eq!(
        header,
        format!(
            "target(CL),Bref,rudder,{outputs},{},{},iterations,{trims},{},{},error",
            of(outputs, w),
            of(outputs, s),
            of(trims, w),
            of(trims, s)
        )
    );
    let table = read_sweep_file_csv(&csv).unwrap();
    assert_eq!(table.parameters, ["target(CL)", "Bref", "rudder"]);
    assert_eq!(table.rows.len(), 4);
    let (case, c0) = base();
    let dir = plane().parent().unwrap().to_path_buf();
    let mut moved = 0.0f64;
    for (n, row) in table.rows.iter().enumerate() {
        if n >= 2 {
            let e = row.result.as_ref().unwrap_err();
            assert!(e.contains("Alpha too large"), "{e}");
            let line = csv.lines().nth(n + 1).unwrap();
            let blank = ",".repeat(table.outputs.len() + 1);
            assert!(line.contains(&blank), "{line}");
            continue;
        }
        let v = row.result.as_ref().unwrap();
        let mut c = c0.clone();
        c.conval[5] = row.values[0]; // CL
        c.icon[5 + 2] = 10 + 3; // rudder -> rudder
        c.conval[10 + 2] = row.values[2];
        let mut file = case.avl.clone();
        volar_io::avl::set_model_value(&mut file, "Bref", row.values[1]).unwrap();
        let names = trimmed_columns(&c, &file.control_names());
        let want = trimmed_sensitivities(
            &file,
            &dir,
            false,
            &c,
            &[],
            &[(w.to_string(), None), (s.to_string(), None)],
            None,
            AxisOptions::default(),
            false,
        )
        .unwrap();
        let mut checked = 0;
        for (column, x) in table.outputs.iter().zip(v) {
            for (path, sens) in [w, s].iter().zip(&want) {
                let Some(name) = column
                    .strip_prefix("d(")
                    .and_then(|c| c.strip_suffix(&format!(")/d({path})")))
                else {
                    continue;
                };
                let k = names.iter().position(|m| m == name).unwrap();
                let y = sens.derivatives.as_ref().unwrap()[k];
                assert_eq!(x.to_bits(), y.to_bits(), "row {n} {column}: {x} {y}");
                checked += 1;
                if name == "Cl_stab" || name == "CL" {
                    // Aileron and alpha hold these.
                    assert!(y.abs() < 1e-6, "{column}: {y}");
                } else {
                    moved = moved.max(y.abs());
                }
            }
        }
        assert_eq!(checked, 16);
    }
    assert!(moved > 1e-2, "{moved}");
    // Without the key: the same table less the d(...) columns.
    let keep: Vec<usize> = header
        .split(',')
        .enumerate()
        .filter(|(_, c)| !c.starts_with("d("))
        .map(|(k, _)| k)
        .collect();
    let dropped: String = csv
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.splitn(header.split(',').count(), ',').collect();
            keep.iter().map(|&k| f[k]).collect::<Vec<_>>().join(",") + "\n"
        })
        .collect();
    assert_eq!(run("nosens", &plain), dropped);
}

/// A sensitivity path the model has no value for is refused on its line,
/// as in a sweep that trims nothing.
#[test]
fn an_unknown_sensitivity_path_is_refused() {
    let sweep = head("[[parameter]]\npath = \"beta\"\nvalues = [0]\n", "\"CL\"").replace(
        "columns = [",
        "sensitivities = [\"WING.chord\"]\ncolumns = [",
    );
    let line = 1 + sweep.lines().position(|l| l.starts_with("sens")).unwrap();
    let d = folder("badsens", &sweep);
    let e = run_sweep_file(&d.join("sweep.toml"), AxisOptions::default(), None).unwrap_err();
    let _ = std::fs::remove_dir_all(&d);
    let start = format!("line {line}: `WING.chord`: `chord` is not a SURFACE key (");
    assert!(e.to_string().starts_with(&start), "{e}");
}

/// T1559: a trimmed sweep takes its sensitivities with the file's steps
/// and tolerance too, and says how good they are; T3395: from the fast
/// sides when the sweep is fast.
#[test]
fn chosen_steps_in_a_trimmed_sweep() {
    let exact = chosen_steps(None, false);
    assert_eq!(chosen_steps(Some(false), false), exact);
    assert_ne!(chosen_steps(Some(true), true), exact);
}

/// The sweep's CSV with `asked`, its cells those of the library with `fast`.
fn chosen_steps(asked: Option<bool>, fast: bool) -> String {
    use volar_aero::geomsens::{trimmed_columns, trimmed_sensitivities};
    let sweep = head("[[parameter]]\npath = \"CL\"\nvalues = [0.4]\n", "\"CDff\"").replace(
        "columns = [",
        "sensitivities = [\"WING.section2.chord\", \"STAB.angle\"]\n\
         sensitivity_steps = [0.01, 0.5]\nsensitivity_tol = 1e-5\ncolumns = [",
    );
    let d = folder("steps", &sweep);
    let csv = run_sweep_file(&d.join("sweep.toml"), AxisOptions::default(), asked).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    let table = read_sweep_file_csv(&csv).unwrap();
    let (w, s) = ("WING.section2.chord", "STAB.angle");
    assert_eq!(
        table.outputs[..5],
        [
            "CDff".to_string(),
            format!("d(CDff)/d({w})"),
            format!("error({w})"),
            format!("d(CDff)/d({s})"),
            format!("error({s})"),
        ]
    );
    let row = table.rows[0].result.as_ref().unwrap();
    let (case, mut c) = base();
    c.conval[5] = 0.4;
    let dir = plane().parent().unwrap().to_path_buf();
    let names = trimmed_columns(&c, &case.avl.control_names());
    let want = trimmed_sensitivities(
        &case.avl,
        &dir,
        false,
        &c,
        &[],
        &[(w.to_string(), Some(0.01)), (s.to_string(), Some(0.5))],
        Some(1e-5),
        AxisOptions::default(),
        fast,
    )
    .unwrap();
    let mut checked = 0;
    for (column, x) in table.outputs.iter().zip(row) {
        for sens in &want {
            let y = if *column == format!("error({})", sens.path) {
                assert!(sens.relative_error <= 1e-5 && sens.relative_error > 0.0);
                sens.relative_error
            } else if let Some(name) = column
                .strip_prefix("d(")
                .and_then(|c| c.strip_suffix(&format!(")/d({})", sens.path)))
            {
                let k = names.iter().position(|m| m == name).unwrap();
                sens.derivatives.as_ref().unwrap()[k]
            } else {
                continue;
            };
            assert_eq!(x.to_bits(), y.to_bits(), "{column}: {x} {y}");
            checked += 1;
        }
    }
    // Two paths: CDff, the error and four trims.
    let trims = names.iter().filter(|n| n.starts_with("trim(")).count();
    assert_eq!(checked, 2 * (2 + trims));
    csv
}

/// T3395: on plane and bd (with its bodies), over two lift coefficients: a fast sweep's
/// sensitivities are the exact one's within the bounds that both state, and
/// every other cell is the exact one's bit for bit, because the points
/// themselves are trimmed exactly.
#[test]
fn fast_sensitivities_of_a_trimmed_sweep() {
    for sample in ["plane", "bd"] {
        fast_sensitivities(sample);
    }
}

fn fast_sensitivities(sample: &str) {
    let model = volar_testdata::runs_dir().join(format!("{sample}.avl"));
    let avl = std::fs::read_to_string(&model).unwrap();
    let avl = volar_io::avl::parse_avl(&avl).unwrap();
    let shape = volar_io::avl::shape_paths(&avl);
    let ends = |e: &str| shape.iter().filter(|p| p.ends_with(e)).nth(1).unwrap();
    let paths = [ends(".chord"), ends(".zle"), ends(".ainc")];
    let sweep = format!(
        "[sweep]\nmodel = {:?}\ncase = 1\n[[parameter]]\npath = \"CL\"\nvalues = [0.5, 0.8]\n\
         [output]\nsensitivities = {paths:?}\nsensitivity_tol = 1e-6\n\
         columns = [\"CL\", \"CD\", \"Cma\"]\n",
        model.display().to_string()
    );
    let d = folder(&format!("fast-{sample}"), &sweep);
    let run = |fast| {
        let axes = AxisOptions::default();
        let csv = run_sweep_file(&d.join("sweep.toml"), axes, Some(fast)).unwrap();
        read_sweep_file_csv(&csv).unwrap()
    };
    let (exact, fast) = (run(false), run(true));
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!((exact.rows.len(), &exact.outputs), (2, &fast.outputs));
    let (mut same, mut near, mut other) = (0, 0, 0);
    for (e, f) in exact.rows.iter().zip(&fast.rows) {
        let (e, f) = (e.result.as_ref().unwrap(), f.result.as_ref().unwrap());
        let at =
            |row: &[f64], name: &str| row[exact.outputs.iter().position(|c| c == name).unwrap()];
        for (k, column) in exact.outputs.iter().enumerate() {
            let Some((of, path)) = (column.strip_prefix("d("))
                .and_then(|c| c.strip_suffix(')'))
                .and_then(|c| c.split_once(")/d("))
            else {
                if !column.starts_with("error(") {
                    assert_eq!(e[k].to_bits(), f[k].to_bits(), "{column}");
                    same += 1;
                }
                continue;
            };
            // The error column is relative to the column's scale.
            let error = format!("error({path})");
            let scale = at(e, of).abs().max(e[k].abs()).max(f[k].abs()).max(1e-3);
            let bound = (at(e, &error) + at(f, &error)) * scale;
            let off = (e[k] - f[k]).abs();
            assert!(off <= bound, "{sample} {column}: {off:e} > {bound:e}");
            near += 1;
            other += usize::from(off > 0.0);
        }
    }
    // Three columns, their sensitivities to three paths, and both of each
    // trimmed variable; the iterations.
    let trims = exact
        .outputs
        .iter()
        .filter(|c| c.starts_with("trim("))
        .count();
    assert!(trims >= 2, "{:?}", exact.outputs);
    assert_eq!((same, near), (2 * (3 + 1 + trims), 2 * 3 * (3 + trims)));
    assert!(other > near / 2, "{sample}: {other} of {near}");
}

/// T1583: a trimmed sweep reports its rows a thread's worth at a time, over
/// two geometries of three rows each, the second's after the first's as its
/// setup is moved from there (T3611), and the text doesn't depend on how
/// many threads there are.
#[test]
fn progress_row_by_row() {
    let sweep = head(
        "[[parameter]]\npath = \"WING.section2.chord\"\nvalues = [0.8, 0.9]\n\
         [[parameter]]\npath = \"beta\"\nvalues = [0, 1, 2]\n",
        "\"CL\", \"Cm\"",
    );
    let dir = folder("progress", &sweep);
    let path = dir.join("sweep.toml");
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let mut calls = Vec::new();
        let text = pool.build().unwrap().install(|| {
            // The callback isn't sent between threads.
            let mut own = Vec::new();
            let axes = AxisOptions::default();
            let text = volar_aero::sweep::run_sweep_file_with(&path, axes, None, &mut |d, t| {
                own.push((d, t));
            });
            calls = own;
            text.unwrap()
        });
        (calls, text)
    };
    let (one, text) = run(1);
    assert_eq!(one, (1..=6).map(|k| (k, 6)).collect::<Vec<_>>());
    assert_eq!(text.lines().count(), 7);
    let (four, same) = run(4);
    assert_eq!(four, [(3, 6), (6, 6)]);
    assert_eq!(same, text);
    let (two, same) = run(2);
    assert_eq!(two, [(2, 6), (3, 6), (5, 6), (6, 6)]);
    assert_eq!(same, text);
    let _ = std::fs::remove_dir_all(&dir);
}
