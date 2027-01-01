//! T734: `volar shear --mrf FILE` also writes AVL's machine-readable VM
//! file (MRFVM).
//!
//! - vanilla's case 1 (trimmed by VOLAR from a fresh session, T759) and
//!   test's case 1 (direct): the file equals `SolvedState::mrf(Vm)` built
//!   in this process from the same solve, byte for byte (volar-aero's
//!   `shear_bending_mrf`); stdout is the plain `volar shear` listing.
//! - vanilla, plane, bd, b737 and supra at AVL's state (the T381
//!   overrides from AVL's `ft-1.txt`): the file has the layout and text of
//!   AVL's `mrf/vm-1.txt`, each number within 1e-10 of its line's
//!   largest, except data lines where AVL's shear and moment are both
//!   rounding noise (below 1e-10 of the file's largest; the fins in
//!   symmetric flight), where only `2Y/Bref` must agree.
//! - `--case all` writes every case's file in order; a path that can't be
//!   written gives the exact message and exit code 1.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::{
    AxisOptions, Listing, Session, SolvedState, TRIM_ITERATIONS, case_constraints, exec,
    operating_point, solve,
};
use volar_geom::mesh::Mesh;
use volar_testdata::{outputs_dir, reference_case, runs_dir};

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

/// A scratch file path for this test, removed first.
fn scratch(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "volar-shear-mrf-{}-{tag}.txt",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_file(&p);
    p
}

/// `volar shear` with `args` and `--mrf` into a scratch file: (stdout,
/// the file).
fn shear_mrf(dir: &Path, tag: &str, args: &[&str]) -> (String, String) {
    let out_file = scratch(tag);
    let mrf = format!("--mrf={}", out_file.display());
    let mut all = vec!["shear"];
    all.extend_from_slice(args);
    all.push(&mrf);
    let out = volar(dir, &all);
    assert_eq!(out.status.code(), Some(0), "{all:?}: {}", text(&out.stderr));
    // T3963: where a wing goes on from another surface, and nothing else.
    let err = text(&out.stderr);
    let joints = (err.lines()).filter(|l| l.contains(" goes on from the tip of "));
    assert_eq!(joints.count(), err.lines().count(), "{all:?}: {err}");
    let file = std::fs::read_to_string(&out_file).unwrap();
    std::fs::remove_file(&out_file).unwrap();
    (text(&out.stdout), file)
}

/// Run case 1 of `name`'s VM MRF file as `SolvedState` builds it from a
/// fresh solve (or EXEC's trim) in this process.
fn in_process(dir: &Path, name: &str) -> String {
    let path = dir.join(format!("{name}.avl"));
    let case = volar_io::case::load(&path).unwrap();
    let file = &case.avl;
    let bytes = std::fs::read(&path).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let mesh = Mesh::from_avl(file, dir, latin1).unwrap();
    let axes = AxisOptions::default();
    let n = file.control_names().len();
    let deldes = vec![0.0; mesh.n_designs];
    let (point, solution) = match operating_point(&case.run, &file.header, n, 0, axes) {
        Ok(point) => {
            let solution = solve(file, &mesh, &point, &deldes).unwrap();
            (point, solution)
        }
        Err(volar_aero::DirectError::Trimmed { .. }) => {
            let rc = case_constraints(&case.run, &file.header, n, 0).unwrap();
            let start = Session::new().start(&rc, n);
            let t = exec(
                file,
                &mesh,
                &rc.icon,
                &rc.conval,
                &start,
                &deldes,
                TRIM_ITERATIONS,
                axes,
                rc.xyz_ref,
            )
            .unwrap();
            (t.point, t.solution)
        }
        Err(e) => panic!("{name}: {e}"),
    };
    let state = SolvedState {
        case: &case,
        mesh: &mesh,
        point: &point,
        solution: &solution,
        run_case: 0,
        axes,
    };
    state.mrf(Listing::Vm).unwrap()
}

#[test]
fn files_equal_the_writers() {
    let dir = runs_dir();
    for name in ["vanilla", "test"] {
        let file = format!("{name}.avl");
        let (stdout, mrf) = shear_mrf(&dir, &format!("own-{name}"), &[&file]);
        assert!(mrf.starts_with("VM\nVERSION 1.0\n"), "{name}");
        assert_eq!(mrf, in_process(&dir, name), "{name}");
        let plain = volar(&dir, &["shear", &file]);
        assert_eq!(stdout, text(&plain.stdout), "{name}");
    }
}

/// The numbers of a line before its `|` label, and the label.
fn numbers(line: &str) -> Option<(Vec<f64>, &str)> {
    let (values, label) = line.split_once('|')?;
    let v: Vec<f64> = values
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    Some((v, label))
}

/// A data line's numbers (`2Y/Bref`, shear, moment) and label.
fn data(line: &str) -> Option<(Vec<f64>, &str)> {
    numbers(line).filter(|(v, label)| v.len() == 3 && label.contains("2Y/Bref"))
}

/// Lines within 1e-10 of AVL's, and noise lines, over the five samples
/// at AVL's state (with glibc).
const LINES: (usize, usize) = (374, 97);

#[test]
fn samples_at_avls_state() {
    let dir = runs_dir();
    let (mut close, mut noisy) = (0, 0);
    for name in ["vanilla", "plane", "bd", "b737", "supra"] {
        let ft = &reference_case(name).unwrap().forces[0];
        let mut state = vec![
            format!("--alpha={:e}", ft.scalar("Alpha").unwrap()),
            format!("--beta={:e}", ft.scalar("Beta").unwrap()),
        ];
        for (c, v) in &ft.controls {
            state.push(format!("--control={c}={v:e}"));
        }
        let file = format!("{name}.avl");
        let mut args = vec![file.as_str()];
        args.extend(state.iter().map(String::as_str));
        // Its own scratch name: the tests run in parallel in one process.
        let (_, got) = shear_mrf(&dir, &format!("ref-{name}"), &args);
        let want = std::fs::read_to_string(outputs_dir().join(format!("{name}/mrf/vm-1.txt")))
            .unwrap()
            .replace("\r\n", "\n");
        let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
        assert_eq!(g.len(), w.len(), "{name}");
        let peak = |k: usize| {
            w.iter()
                .filter_map(|l| data(l))
                .fold(0.0f64, |m, (v, _)| m.max(v[k].abs()))
        };
        let (shear, moment) = (peak(1), peak(2));
        assert!(shear > 0.0 && moment > 0.0, "{name}");
        for (k, (a, b)) in g.iter().zip(&w).enumerate() {
            let at = format!("{name} line {}", k + 1);
            match (numbers(a), numbers(b)) {
                (Some((x, la)), Some((y, lb))) => {
                    assert_eq!(la, lb, "{at}");
                    assert_eq!(x.len(), y.len(), "{at}");
                    let is_data = data(b).is_some();
                    let noise = is_data
                        && y[1].abs() < 1e-10 * shear
                        && y[2].abs() < 1e-10 * moment
                        && x[1].abs() < 1e-10 * shear
                        && x[2].abs() < 1e-10 * moment;
                    let scale = y.iter().fold(1.0f64, |m, v| m.max(v.abs()));
                    let checked = if noise { &x[..1] } else { &x[..] };
                    for (i, (p, q)) in checked.iter().zip(&y).enumerate() {
                        assert!(
                            (p - q).abs() <= 1e-10 * scale,
                            "{at} value {i}: {p:e} vs {q:e}"
                        );
                    }
                    if noise {
                        noisy += 1;
                    } else if is_data {
                        close += 1;
                    }
                }
                _ => assert_eq!(a, b, "{at}"),
            }
        }
    }
    eprintln!("{close} data lines within 1e-10, {noisy} noise lines");
    assert_eq!(close + noisy, LINES.0 + LINES.1);
    if volar_testdata::GLIBC_MATH {
        assert_eq!((close, noisy), LINES);
    }
}

#[test]
fn every_case_and_unwritable_paths() {
    let dir = runs_dir();
    let (all_out, all) = shear_mrf(&dir, "case-all", &["vanilla.avl", "--case", "all"]);
    let (mut each_out, mut each) = (String::new(), String::new());
    for k in ["1", "2", "3", "4", "5"] {
        let (o, f) = shear_mrf(&dir, &format!("case-{k}"), &["vanilla.avl", "--case", k]);
        each_out += &o;
        each += &f;
    }
    assert_eq!(all, each);
    assert_eq!(all_out, each_out);
    assert_eq!(all.matches("VM\nVERSION 1.0\n").count(), 5);
    let missing = std::env::temp_dir()
        .join(format!(
            "volar-shear-mrf-{}-no-such-folder",
            volar_testdata::test_id()
        ))
        .join("vm.txt");
    let mrf = format!("--mrf={}", missing.display());
    let out = volar(&dir, &["shear", "test.avl", &mrf]);
    assert_eq!(out.status.code(), Some(1));
    let err = text(&out.stderr);
    assert!(
        err.starts_with(&format!("volar shear: can't write {}: ", missing.display())),
        "{err}"
    );
    assert_eq!(err.lines().count(), 1, "{err}");
}
