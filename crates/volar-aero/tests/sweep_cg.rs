//! T3241: a sweep over the center of gravity (`X_cg`, `Y_cg`, `Z_cg`). Each
//! row is, digit for digit, the row of a sweep whose run file has that place
//! in its `X_cg`, `Y_cg` and `Z_cg` lines, for a case set directly and a
//! trimmed one, with bodies and with mode columns; without a run file too.

use std::path::{Path, PathBuf};
use volar_aero::AxisOptions;
use volar_aero::sweep::{read_sweep_file_csv, run_sweep_file};
use volar_testdata::runs_dir;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-cg-{name}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|e| e == "dat") {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    dir
}

/// `text` with the values of the run file's `X_cg`, `Y_cg`, `Z_cg` lines.
fn with_cg(text: &str, cg: [f64; 3]) -> String {
    let mut n = 0;
    let lines = text.lines().map(|l| {
        let name = l.trim_start().get(..4).unwrap_or("");
        match ["X_cg", "Y_cg", "Z_cg"].iter().position(|c| *c == name) {
            Some(k) => {
                n += 1;
                format!(" {name}      =   {:?}     Lunit", cg[k])
            }
            None => l.to_string(),
        }
    });
    let out = lines.collect::<Vec<_>>().join("\n") + "\n";
    assert!(n >= 3 && n % 3 == 0, "{n} lines");
    out
}

/// The rows' cells after the first `skip` of a sweep of `model` in `dir`.
fn rows(dir: &Path, model: &str, case: usize, params: &str, columns: &str) -> Vec<Vec<String>> {
    let path = dir.join(format!("{model}.toml"));
    let text = format!(
        "[sweep]\nmodel = \"{model}.avl\"\ncase = {case}\nsampling = \"zip\"\n{params}\n\
         [output]\ncolumns = [{columns}]\n"
    );
    std::fs::write(&path, text).unwrap();
    let csv = run_sweep_file(&path, AxisOptions::default(), None).unwrap();
    let table = read_sweep_file_csv(&csv).unwrap();
    assert!(table.rows.iter().all(|r| r.result.is_ok()), "{csv}");
    let skip = table.parameters.len();
    let cells = |l: &str| l.split(',').skip(skip).map(str::to_string).collect();
    csv.lines().skip(1).map(cells).collect()
}

fn param(path: &str, values: &[f64]) -> String {
    format!("[[parameter]]\npath = \"{path}\"\nvalues = {values:?}\n")
}

/// Forward, at the file's own place, aft and off to the side and up.
fn places(own: [f64; 3], cref: f64) -> Vec<[f64; 3]> {
    [
        [0.0, 0.0, 0.0],
        [-0.1, 0.0, 0.0],
        [0.07, 0.03, 0.0],
        [0.2, -0.01, 0.15],
    ]
    .iter()
    .map(|d| std::array::from_fn(|k| own[k] + d[k] * cref))
    .collect()
}

#[test]
fn each_row_is_the_edited_run_files() {
    // bd: bodies. supra 1 trims aileron, elevator and rudder; plane's modes.
    for (model, case, columns) in [
        (
            "bd",
            2,
            "\"CL\", \"CD\", \"Cm\", \"Cma\", \"Cmq\", \"Clp\", \"Cnr\"",
        ),
        ("supra", 1, "\"CL\", \"Cm\", \"Cma\", \"Cnr\""),
        (
            "plane",
            1,
            "\"CL\", \"Cma\", \"short_period.re\", \"dutch_roll.im\", \"spiral.re\"",
        ),
    ] {
        let dir = folder(model);
        let copy = |ext: &str| {
            let name = format!("{model}.{ext}");
            let _ = std::fs::copy(runs_dir().join(&name), dir.join(&name));
        };
        ["avl", "run", "mass"].into_iter().for_each(copy);
        let run = std::fs::read_to_string(dir.join(format!("{model}.run"))).unwrap();
        let file = volar_io::case::load(&dir.join(format!("{model}.avl"))).unwrap();
        let own = volar_aero::case_constraints(
            &file.run,
            &file.avl.header,
            file.avl.control_names().len(),
            case - 1,
        )
        .unwrap()
        .xyz_ref;
        let at = places(own, file.avl.header.cref);
        let of = |k: usize| at.iter().map(|p| p[k]).collect::<Vec<f64>>();
        let params = param("X_cg", &of(0)) + &param("Y_cg", &of(1)) + &param("Z_cg", &of(2));
        let got = rows(&dir, model, case, &params, columns);
        assert_eq!(got.len(), at.len());
        let mut unlike = got.clone();
        unlike.sort();
        unlike.dedup();
        assert_eq!(unlike.len(), at.len(), "{model}: every place its own row");
        // The file's own drag, as a parameter that changes nothing.
        let cdo = volar_aero::case_constraints(
            &file.run,
            &file.avl.header,
            file.avl.control_names().len(),
            case - 1,
        )
        .unwrap()
        .cdref;
        for (p, row) in at.iter().zip(&got) {
            std::fs::write(dir.join(format!("{model}.run")), with_cg(&run, *p)).unwrap();
            let want = rows(&dir, model, case, &param("CDo", &[cdo]), columns);
            assert_eq!(&want[0], row, "{model} at {p:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Without a run file the place starts at `Xref`: the lift and the drag stay,
/// and the pitching moment moves by the lift's and the drag's arms.
#[test]
fn without_a_run_file_the_moment_moves_with_it() {
    let dir = folder("norun");
    std::fs::copy(runs_dir().join("vanilla.avl"), dir.join("vanilla.avl")).unwrap();
    let file = volar_io::case::load(&dir.join("vanilla.avl")).unwrap();
    let (own, cref) = (file.avl.header.xyz_ref, file.avl.header.cref);
    let d = 0.3 * cref;
    let alpha: f64 = 3.0;
    let params = param("alpha", &[alpha; 3])
        + &param("X_cg", &[own[0], own[0] + d, own[0]])
        + &param("Z_cg", &[own[2], own[2], own[2] + d]);
    let got = rows(
        &dir,
        "vanilla",
        1,
        &params,
        "\"CL\", \"CD\", \"Cm\", \"Cma\", \"CLa\"",
    );
    let x = |r: usize, c: usize| got[r][c].parse::<f64>().unwrap();
    let (s, c) = alpha.to_radians().sin_cos();
    for r in 1..3 {
        assert!((x(r, 0) - x(0, 0)).abs() < 1e-12 && (x(r, 1) - x(0, 1)).abs() < 1e-12);
    }
    let (cl, cd) = (x(0, 0), x(0, 1));
    let (normal, axial) = (cl * c + cd * s, cd * c - cl * s);
    let aft = x(1, 2) - x(0, 2);
    assert!(
        (aft - 0.3 * normal).abs() < 1e-12,
        "{aft} vs {}",
        0.3 * normal
    );
    let up = x(2, 2) - x(0, 2);
    // A drag below the center of gravity pitches the nose down.
    assert!((up + 0.3 * axial).abs() < 1e-12, "{up} vs {}", -0.3 * axial);
    let _ = std::fs::remove_dir_all(&dir);
}
