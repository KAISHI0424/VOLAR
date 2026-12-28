//! T3244: the sensitivities to the header values a state holds its own of
//! (`Mach`, `Xref`, `Yref`, `Zref`, `CDp`). Without a run file each is the
//! central difference of the `.avl` file edited by hand; beside a run case,
//! which has its own values, they are refused by name.

use std::path::{Path, PathBuf};

use volar_aero::exec::{CaseValues, RunConstraints, case_constraints, case_values};
use volar_aero::geomsens::{
    COLUMNS, estimated_sensitivities, outputs, sensitivities, trimmed_columns, trimmed_outputs,
    trimmed_sensitivities,
};
use volar_aero::sweep::{ALL_PATHS, OUTPUTS, base_sensitivities, run_sweep_file};
use volar_aero::{AxisOptions, sweep::sweep_file_refusal};
use volar_io::avl::{AvlFile, model_paths, set_model_value};
use volar_io::case::RunFile;
use volar_testdata::runs_dir;

const HEADER: [&str; 5] = ["Mach", "Xref", "Yref", "Zref", "CDp"];

/// vanilla with a CDp line, at Mach 0.3 about (0.5, 0.1, -0.2).
fn vanilla() -> AvlFile {
    let text = std::fs::read_to_string(runs_dir().join("vanilla.avl")).unwrap();
    let mut file = volar_io::avl::parse_avl(&text).unwrap();
    file.header.mach = 0.3;
    file.header.xyz_ref = [0.5, 0.1, -0.2];
    file.header.cdp = Some(0.01);
    file
}

fn at(file: &AvlFile, path: &str, v: f64) -> AvlFile {
    let mut f = file.clone();
    set_model_value(&mut f, path, v).unwrap();
    f
}

/// The state AVL sets up for `file` without a run file, at alpha 4, beta 2.
fn state(file: &AvlFile) -> CaseValues {
    let n = file.control_names().len();
    let mut s = case_values(&RunFile::Missing, &file.header, n, 0).unwrap();
    (s.alpha, s.beta) = (4.0, 2.0);
    s
}

fn close(got: &[f64], want: &[f64], tol: f64, what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        let gap = (g - w).abs();
        assert!(gap <= tol * w.abs().max(1.0), "{what} column {k}: {g} {w}");
    }
}

#[test]
fn each_is_the_difference_of_two_edited_files() {
    let (dir, axes) = (runs_dir(), AxisOptions::default());
    let file = vanilla();
    let base = state(&file);
    let none = vec![0.0; file.design_names().len()];
    let h = 0.01;
    let paths = HEADER.map(|p| (p.to_string(), Some(h)));
    let got = sensitivities(&file, &dir, false, &base, &none, &paths, axes, false).unwrap();
    for (s, path) in got.iter().zip(HEADER) {
        let hand = |v: f64| {
            let f = at(&file, path, v);
            outputs(&f, &dir, false, &state(&f), &none, axes, false).unwrap()
        };
        let (up, down) = (s.value + h, s.value - h);
        let (p, m) = (hand(up), hand(down));
        let want: [f64; COLUMNS] = std::array::from_fn(|k| (p[k] - m[k]) / (up - down));
        assert_eq!(s.derivatives.as_ref().unwrap(), &want, "{path}");
        assert!(want.iter().any(|x| x.abs() > 0.05), "{path}: {want:?}");
    }
    // What is known without a solve: the moments are linear in the
    // reference point, CD holds CDp as it is.
    let of = |path: usize, column: &str| {
        let k = OUTPUTS.iter().position(|c| *c == column).unwrap();
        got[path].derivatives.as_ref().unwrap()[k]
    };
    let row = outputs(&file, &dir, false, &base, &none, axes, false).unwrap();
    let value = |column: &str| row[OUTPUTS.iter().position(|c| *c == column).unwrap()];
    close(&[of(4, "CD"), of(4, "CL")], &[1.0, 0.0], 1e-12, "CDp");
    let cz =
        -value("CL") * base.alpha.to_radians().cos() - value("CD") * base.alpha.to_radians().sin();
    let cz = cz + file.header.cdp_used() * base.alpha.to_radians().sin();
    close(
        &[of(1, "Cm")],
        &[-cz / file.header.cref_used()],
        2e-3,
        "Xref",
    );

    // With an error bound, and on the fast path.
    let tight =
        estimated_sensitivities(&file, &dir, false, &base, &none, &paths, 1e-6, axes, false)
            .unwrap();
    let fast = sensitivities(&file, &dir, false, &base, &none, &paths, axes, true).unwrap();
    for ((t, f), s) in tight.iter().zip(&fast).zip(&got) {
        let [t, f, s] = [&t.sensitivity, f, s].map(|x| x.derivatives.as_ref().unwrap());
        close(t, s, 1e-3, "estimated");
        close(f, s, 1e-9, "fast");
    }
}

/// A state with values of its own moves by the header's step from them.
#[test]
fn a_state_of_its_own_moves_from_where_it_is() {
    let (dir, axes) = (runs_dir(), AxisOptions::default());
    let file = vanilla();
    let none = vec![0.0; file.design_names().len()];
    let mut base = state(&file);
    (base.mach, base.xyz_ref, base.cdo) = (0.5, [0.2, 0.0, 0.4], 0.03);
    let paths = HEADER.map(|p| (p.to_string(), Some(0.01)));
    let got = sensitivities(&file, &dir, false, &base, &none, &paths, axes, false).unwrap();
    for (s, path) in got.iter().zip(HEADER) {
        let side = |d: f64| {
            let mut b = base.clone();
            match path {
                "Mach" => b.mach += d,
                "CDp" => b.cdo += d,
                p => {
                    b.xyz_ref[["Xref", "Yref", "Zref"]
                        .iter()
                        .position(|n| *n == p)
                        .unwrap()] += d
                }
            }
            outputs(&file, &dir, false, &b, &none, axes, false).unwrap()
        };
        let (p, m) = (side(0.01), side(-0.01));
        let want: Vec<f64> = p.iter().zip(&m).map(|(p, m)| (p - m) / 0.02).collect();
        close(s.derivatives.as_ref().unwrap(), &want, 1e-10, path);
    }
}

/// T3262: the loads depend on the square of the Mach number, so at Mach 0,
/// where most files are, the derivative is 0, and near it the steps below 0
/// count as those above. Outside 0 to 1 the solve's own words stay.
#[test]
fn at_mach_zero_the_derivative_is_zero() {
    let (dir, axes) = (runs_dir(), AxisOptions::default());
    let mut file = vanilla();
    let none = vec![0.0; file.design_names().len()];
    let mach = |h: Option<f64>| [("Mach".to_string(), h)];
    file.header.mach = 0.0;
    let base = state(&file);
    for h in [None, Some(0.1)] {
        let got = sensitivities(&file, &dir, false, &base, &none, &mach(h), axes, false).unwrap();
        assert_eq!(got[0].derivatives, Ok([0.0; COLUMNS]), "{h:?}");
    }
    let tight = |file: &AvlFile| {
        let base = state(file);
        let mut got = estimated_sensitivities(
            file,
            &dir,
            false,
            &base,
            &none,
            &mach(None),
            1e-6,
            axes,
            false,
        )
        .unwrap();
        got.remove(0).sensitivity.derivatives
    };
    assert_eq!(tight(&file), Ok([0.0; COLUMNS]));

    // At 0.05 with a step of 0.1: the sides are Mach 0.15 and, for -0.05,
    // 0.05 (d(CL)/dM grows as M, so this is far from a fine step's).
    file.header.mach = 0.05;
    let hand = |m: f64| {
        let f = at(&file, "Mach", m);
        outputs(&f, &dir, false, &state(&f), &none, axes, false).unwrap()
    };
    let (p, m) = (hand(0.05 + 0.1), hand(0.1 - 0.05));
    let want: Vec<f64> = p.iter().zip(&m).map(|(p, m)| (p - m) / 0.2).collect();
    let base = state(&file);
    let got = sensitivities(
        &file,
        &dir,
        false,
        &base,
        &none,
        &mach(Some(0.1)),
        axes,
        false,
    );
    let got = got.unwrap()[0].derivatives.clone().unwrap();
    close(&got, &want, 1e-11, "Mach 0.05");
    assert!(want[0] > 0.01, "{want:?}");

    for m in [-0.2, 0.99999] {
        let mut f = file.clone();
        f.header.mach = m;
        let base = state(&f);
        let got = sensitivities(&f, &dir, false, &base, &none, &mach(None), axes, false).unwrap();
        let why = got[0].derivatives.clone().unwrap_err();
        assert!(why.contains("is outside the subsonic range"), "{m}: {why}");
    }
}

/// A trimmed state is trimmed again about the moved reference point.
#[test]
fn a_trim_follows_too() {
    let (dir, axes) = (runs_dir(), AxisOptions::default());
    let file = vanilla();
    let none = vec![0.0; file.design_names().len()];
    let trim = |file: &AvlFile| -> RunConstraints {
        let n = file.control_names().len();
        let mut c = case_constraints(&RunFile::Missing, &file.header, n, 0).unwrap();
        // Alpha to CL 0.5 (AVL's sixth constraint).
        c.icon[0] = 6;
        c.conval[5] = 0.5;
        c
    };
    let base = trim(&file);
    let paths = HEADER.map(|p| (p.to_string(), Some(0.01)));
    let got =
        trimmed_sensitivities(&file, &dir, false, &base, &none, &paths, None, axes, false).unwrap();
    let columns = trimmed_columns(&base, &file.control_names());
    for (s, path) in got.iter().zip(HEADER) {
        let hand = |v: f64| {
            let f = at(&file, path, v);
            trimmed_outputs(&f, &dir, false, &trim(&f), &none, axes).unwrap()
        };
        let (up, down) = (s.value + 0.01, s.value - 0.01);
        let (p, m) = (hand(up), hand(down));
        let want: Vec<f64> = (p.iter().zip(&m))
            .map(|(p, m)| (p - m) / (up - down))
            .collect();
        let d = s.derivatives.as_ref().unwrap();
        assert_eq!((d.len(), d), (columns.len(), &want), "{path}");
        assert!(want.iter().any(|x| x.abs() > 0.05), "{path}: {want:?}");
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-senshead-{name}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let text = volar_io::avl::write_avl(&vanilla()).unwrap();
    std::fs::write(dir.join("m.avl"), text).unwrap();
    dir
}

fn sweep(dir: &Path, sensitivities: &str) -> PathBuf {
    let path = dir.join("s.toml");
    let text = format!(
        "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [4.0]\n\n\
         [output]\ncolumns = [\"CD\", \"Cm\"]\nsensitivities = [{sensitivities}]\n"
    );
    std::fs::write(&path, text).unwrap();
    path
}

/// The sweep file's columns and the report: right without a run file,
/// refused beside one, where `all` leaves them out.
#[test]
fn the_sweep_file_says_it() {
    let axes = AxisOptions::default();
    let dir = folder("file");
    let path = sweep(&dir, "\"Sref\", \"Xref\", \"CDp\"");
    let csv = run_sweep_file(&path, axes, None).unwrap();
    let cells: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
    let cell = |name: &str| -> f64 {
        let k = cells[0].iter().position(|c| *c == name).unwrap();
        cells[1][k].parse().unwrap()
    };
    assert!((cell("d(CD)/d(CDp)") - 1.0).abs() < 1e-10);
    assert!(cell("d(Cm)/d(Xref)") > 0.3, "{csv}");
    let all = [ALL_PATHS.to_string()];
    let named = |rows: &[volar_aero::geomsens::TrimmedSensitivity]| -> Vec<String> {
        rows.iter().map(|r| r.path.clone()).collect()
    };
    let (_, rows) = base_sensitivities(&path, &all, None, axes, false).unwrap();
    assert_eq!(named(&rows), model_paths(&vanilla()));
    for r in rows.iter().filter(|r| HEADER.contains(&&*r.path)) {
        let d = r.derivatives.as_ref().unwrap();
        assert!(d.iter().any(|x| x.abs() > 1e-3), "{}: {d:?}", r.path);
    }

    std::fs::write(
        dir.join("m.run"),
        std::fs::read_to_string(runs_dir().join("vanilla.run")).unwrap(),
    )
    .unwrap();
    let why = "`Xref` changes nothing here: run case 1 of m.run has its own, `X_cg`; leave it out";
    let want = format!("line 10: {why}");
    let run = run_sweep_file(&path, axes, None).unwrap_err();
    assert_eq!(run.to_string(), want);
    assert_eq!(sweep_file_refusal(&path).unwrap_err().to_string(), want);
    let path = sweep(&dir, "\"Sref\"");
    assert!(run_sweep_file(&path, axes, None).is_ok());
    for (p, own) in [
        ("Mach", "Mach"),
        ("Xref", "X_cg"),
        ("Yref", "Y_cg"),
        ("Zref", "Z_cg"),
        ("CDp", "CDo"),
    ] {
        let e =
            base_sensitivities(&path, &["Sref".into(), p.into()], None, axes, false).unwrap_err();
        let want = format!(
            "`{p}` changes nothing here: run case 1 of m.run has its own, `{own}`; leave it out"
        );
        assert_eq!(e.to_string(), want);
    }
    let (_, rows) = base_sensitivities(&path, &all, None, axes, false).unwrap();
    let mut left = model_paths(&vanilla());
    left.retain(|p| !HEADER.contains(&&**p));
    assert_eq!(named(&rows), left);
    assert_eq!(volar_io::sweep::held_sensitivity("Sref", 1, &path), None);
    std::fs::remove_dir_all(&dir).unwrap();
}
