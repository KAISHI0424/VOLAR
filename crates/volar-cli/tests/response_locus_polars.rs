//! T1117: `volar response --polars FILE` and `volar locus --polars FILE`
//! build their system as `volar modes --polars` does (T1116): the run case
//! trimmed with the section polars from a fresh session, then SYSMAT.
//!
//! - test.avl with tests/data/polars' test.run and test.polars: the
//!   elevator step response is `step_response` of that system, the CSV
//!   equal byte for byte; the locus's first row (the case's own speed)
//!   holds `volar modes --polars`' eigenvalues to the table's printed
//!   digits, and differs from the locus without `--polars`.
//! - `--trim-each` (T1297): each row of a speed sweep, level or not, holds
//!   the eigenvalues, clamped strips and Reynolds numbers of `volar modes
//!   --polars` on a run file with the row's speed and density.
//! - `--cg` (T3287): each row of a sweep of the center of gravity holds those of
//!   a run file with the row's `X_cg`.
//! - `--polars` with `--approximate` or `--rate-terms` is a usage error;
//!   an unreadable side file is one error line, exit 1.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::polar::{
    polar_drag, polar_moment, read_side_file, strip_conditions_in_units, strip_weights, unit_scales,
};
use volar_aero::{AxisOptions, Prepared, Session, TRIM_ITERATIONS, TrimOptions, case_constraints};
use volar_geom::mesh::Mesh;
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = volar(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-response-locus-polars-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

/// Eigenvalues as (re, im) sorted by bits, for comparing as sets.
fn sorted(mut v: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    v
}

fn eigen_json(v: &serde_json::Value) -> Vec<(f64, f64)> {
    sorted(
        v["cases"][0]["eigenvalues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()))
            .collect(),
    )
}

/// The polar-trimmed SYSMAT system of test.avl's run case 1 and its
/// velocity, built with the library as modes_polars.rs builds it.
fn polar_system(d: &Path) -> (volar_dyn::sysmat::StateSpace, f64) {
    let case = volar_io::case::load(&d.join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, d, false).unwrap();
    let volar_io::case::RunFile::Read { tables, .. } = &case.run else {
        panic!("test.run reads")
    };
    let parval = tables.parval[0];
    let text = std::fs::read_to_string(d.join("test.polars")).unwrap();
    let span = read_side_file(&text, &case.avl, d).unwrap();
    let scales = unit_scales(None).unwrap();
    let reynolds = strip_conditions_in_units(&mesh, &parval, scales)
        .unwrap()
        .reynolds;
    let weights = strip_weights(&case.avl).unwrap();
    let n = mesh.n_controls;
    let c = case_constraints(&case.run, &case.avl.header, n, 0).unwrap();
    let start = Session::new().start(&c, n);
    let drag = polar_drag(&span, &weights, &reynolds, start.mach);
    let moment = polar_moment(&span, &weights, &reynolds, start.mach);
    let prep = Prepared::new(&case.avl, &mesh, start.mach, c.xyz_ref, c.xyz_ref).unwrap();
    let deldes = vec![0.0; mesh.n_designs];
    let t = volar_aero::exec::exec_with_polars(
        &prep,
        &case.avl,
        &mesh,
        &c.icon,
        &c.conval,
        &start,
        &deldes,
        TRIM_ITERATIONS,
        AxisOptions::default(),
        TrimOptions::default(),
        &drag,
        &moment,
    )
    .unwrap();
    let inputs = volar_aero::sys_inputs(&case.avl, &mesh, parval, None, &t.solution);
    let system = volar_dyn::sysmat(&inputs).unwrap();
    (system, parval[volar_dyn::sysmat::ip::VEE])
}

#[test]
fn response_is_the_polar_systems_step_response() {
    let d = scratch("response");
    let (system, _) = polar_system(&d);
    let out = volar(
        &d,
        &[
            "response",
            "test.avl",
            "--polars",
            "test.polars",
            "--control",
            "elevator",
            "--step",
            "1",
            "--time",
            "2",
            "--dt",
            "0.05",
            "-q",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let n = 40;
    let t: Vec<f64> = (0..=n).map(|k| f64::from(k) * 0.05).collect();
    let mut u = vec![0.0; system.b[0].len()];
    u[2] = 1.0; // elevator, test.avl's third control
    let want = volar_dyn::response::response_csv(
        &t,
        &volar_dyn::response::step_response(&system.a, &system.b, &u, &t),
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), want);
    // Without --polars the response is another one.
    let plain = volar(
        &d,
        &[
            "response",
            "test.avl",
            "--control",
            "elevator",
            "--step",
            "1",
            "--time",
            "2",
            "--dt",
            "0.05",
            "-q",
        ],
    );
    assert_eq!(plain.status.code(), Some(0));
    assert_ne!(String::from_utf8(plain.stdout).unwrap(), want);
}

/// The numbers of a locus table's first data row after the swept value.
fn first_row(text: &str) -> Vec<f64> {
    let row = text.lines().find(|l| !l.starts_with('#')).unwrap();
    row.split_whitespace()
        .skip(1)
        .map(|w| w.parse().unwrap())
        .collect()
}

#[test]
fn locus_starts_at_the_polar_modes() {
    let d = scratch("locus");
    let (_, velocity) = polar_system(&d);
    let sweep = format!("{velocity}:{}:2", 2.0 * velocity);
    let out = volar(
        &d,
        &[
            "locus",
            "test.avl",
            "--polars",
            "test.polars",
            "--speed",
            &sweep,
            "-q",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let row = first_row(&text);
    let mut got: Vec<(f64, f64)> = row.chunks(2).map(|c| (c[0], c[1])).collect();
    got.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let modes = eigen_json(&json(
        &d,
        &[
            "modes",
            "test.avl",
            "--polars",
            "test.polars",
            "--json",
            "-q",
        ],
    ));
    assert_eq!(got.len(), modes.len());
    for ((gr, gi), (wr, wi)) in got.iter().zip(&modes) {
        // The table prints 8 significant digits (`%.7e`).
        for (g, w) in [(gr, wr), (gi, wi)] {
            assert!((g - w).abs() <= 6e-8 * w.abs() + 1e-300, "{g} vs {w}");
        }
    }
    let plain = volar(&d, &["locus", "test.avl", "--speed", &sweep, "-q"]);
    assert_eq!(plain.status.code(), Some(0));
    assert_ne!(first_row(&String::from_utf8(plain.stdout).unwrap()), row);
}

#[test]
fn usage_errors_and_an_unreadable_side_file() {
    let d = scratch("errors");
    for args in [
        &[
            "response",
            "test.avl",
            "--polars",
            "test.polars",
            "--control",
            "elevator",
            "--step",
            "1",
            "--approximate",
        ][..],
        &[
            "response",
            "test.avl",
            "--polars",
            "test.polars",
            "--control",
            "elevator",
            "--step",
            "1",
            "--rate-terms",
        ][..],
        &[
            "locus",
            "test.avl",
            "--polars",
            "test.polars",
            "--speed",
            "10:20:2",
            "--approximate",
        ][..],
        &[
            "locus",
            "test.avl",
            "--polars",
            "test.polars",
            "--speed",
            "10:20:2",
            "--rate-terms",
        ][..],
    ] {
        let out = volar(&d, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    for (cmd, rest) in [
        ("response", &["--control", "elevator", "--step", "1"][..]),
        ("bode", &["--control", "elevator"][..]),
        ("locus", &["--speed", "10:20:2"][..]),
    ] {
        let mut args = vec![cmd, "test.avl", "--polars", "missing.polars", "-q"];
        args.extend_from_slice(rest);
        let out = volar(&d, &args);
        assert_eq!(out.status.code(), Some(1), "{cmd}");
        assert!(out.stdout.is_empty(), "{cmd}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(err.starts_with(&format!("volar {cmd}: ")), "{err}");
        assert!(err.contains("missing.polars"), "{err}");
    }
}

/// The run file of the scratch folder with the velocity and density given.
fn with_speed(d: &Path, velocity: f64, density: f64) {
    let run = std::fs::read_to_string(workspace_root().join("tests/data/polars/test.run"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut out = run;
    for (key, value) in [
        ("velocity  =   30.0000 ", velocity),
        ("density   =   1.22500 ", density),
    ] {
        assert_eq!(out.matches(key).count(), 1, "{key}");
        let name = key.split_whitespace().next().unwrap();
        out = out.replace(key, &format!("{name}  = {value} "));
    }
    std::fs::write(d.join("test.run"), out).unwrap();
}

/// T1297: a trim a row.
#[test]
fn each_row_trimmed_again_is_the_polar_modes_at_its_speed() {
    let d = scratch("trim-each");
    let polars = ["--polars", "test.polars", "-q", "--json"];
    let locus = |more: &[&str]| json(&d, &[&["locus", "test.avl"][..], &polars, more].concat());
    let trim = json(&d, &[&["trim", "test.avl"][..], &polars].concat());
    let cl = trim["cases"][0]["totals"]["CL"].as_f64().unwrap();
    // test.run: 1 mass unit, gravity 1; test.avl: Sref 8.
    let level = |v: f64| 2.0 / (v * v * 8.0 * cl);
    let mut furthest = 0.0f64;
    for (sweep, speeds, is_level) in [
        ("5:80:4", [5.0, 30.0, 55.0, 80.0], false),
        ("0.5:1.25:4", [0.5, 0.75, 1.0, 1.25], true),
    ] {
        let mut args = vec!["--speed", sweep];
        args.extend(is_level.then_some("--level"));
        let once = locus(&args);
        args.push("--trim-each");
        let each = locus(&args);
        // The run case's own state is said as without the option.
        let mut same = each.clone();
        let trims = same["trims"].take();
        assert!(once.get("trims").is_none());
        for key in ["clamped", "re_range", "re_range_at", "columns"] {
            assert_eq!(each[key], once[key], "{key}");
        }
        let row = |v: &serde_json::Value, k: usize| -> Vec<(f64, f64)> {
            let n = (v["columns"].as_array().unwrap().len() - 1) / 2;
            let at = |name: String| v["series"][name][k].as_f64();
            let pairs =
                (1..=n).filter_map(|c| Some((at(format!("re{c}"))?, at(format!("im{c}"))?)));
            sorted(pairs.collect())
        };
        assert_eq!(trims.as_array().unwrap().len(), speeds.len());
        for (k, v) in speeds.into_iter().enumerate() {
            assert_eq!(each["series"]["velocity"][k].as_f64(), Some(v));
            with_speed(&d, v, if is_level { level(v) } else { 1.225 });
            let modes = json(&d, &[&["modes", "test.avl"][..], &polars].concat());
            let (got, want) = (row(&each, k), eigen_json(&modes));
            assert_eq!(got.len(), want.len(), "{sweep} {v}");
            for (g, w) in got.iter().zip(&want) {
                let size = w.0.hypot(w.1);
                assert!(
                    (g.0 - w.0).hypot(g.1 - w.1) <= 1e-9 * size,
                    "{sweep} {v}: {g:?} {w:?}"
                );
            }
            for key in ["clamped", "re_range_at"] {
                assert_eq!(trims[k][key], modes["cases"][0][key], "{sweep} {v} {key}");
            }
            for end in 0..2 {
                let of = |x: &serde_json::Value| x["re_range"][end].as_f64().unwrap();
                let (g, w) = (of(&trims[k]), of(&modes["cases"][0]));
                assert!((g / w - 1.0).abs() < 1e-12, "{sweep} {v}: {g} {w}");
            }
            // At the case's own speed nothing changes; elsewhere the polars'
            // Reynolds numbers do.
            if !is_level && v == 30.0 {
                assert_eq!(row(&each, k), row(&once, k));
            }
            let plain = row(&once, k);
            for (g, p) in got.iter().zip(&plain) {
                furthest = furthest.max((g.0 / p.0 - 1.0).abs());
            }
        }
        with_speed(&d, 30.0, 1.225);
    }
    assert!((1e-3..0.2).contains(&furthest), "{furthest}");
}

/// T3287: with polars too, each place of the center of gravity is trimmed anew.
#[test]
fn each_place_of_the_cg_is_the_polar_modes_there() {
    let d = scratch("cg");
    let polars = ["--polars", "test.polars", "-q", "--json"];
    let of = |cmd: &str, more: &[&str]| json(&d, &[&[cmd, "test.avl"][..], &polars, more].concat());
    let plain = json(&d, &["locus", "test.avl", "-q", "--json", "--cg=0:0.5:3"]);
    let locus = of("locus", &["--cg=0:0.5:3"]);
    let run = std::fs::read_to_string(d.join("test.run")).unwrap();
    let line = run.lines().find(|l| l.contains("X_cg")).unwrap();
    assert_eq!(run.matches(line).count(), 1);
    assert_eq!(locus["trims"].as_array().unwrap().len(), 3);
    assert!(plain.get("trims").is_none());
    for (k, x) in [0.0, 0.25, 0.5].into_iter().enumerate() {
        std::fs::write(
            d.join("test.run"),
            run.replace(line, &format!(" X_cg      = {x} ")),
        )
        .unwrap();
        let modes = of("modes", &[]);
        let row = |v: &serde_json::Value| -> Vec<(f64, f64)> {
            let n = (v["columns"].as_array().unwrap().len() - 1) / 2;
            let at = |name: String| v["series"][name][k].as_f64();
            let pairs =
                (1..=n).filter_map(|c| Some((at(format!("re{c}"))?, at(format!("im{c}"))?)));
            sorted(pairs.collect())
        };
        assert_eq!(row(&locus), eigen_json(&modes), "{x}");
        assert_ne!(row(&locus), row(&plain), "{x}");
        for key in ["clamped", "re_range", "re_range_at"] {
            assert_eq!(locus["trims"][k][key], modes["cases"][0][key], "{x} {key}");
        }
    }
}

/// T3304: the steps of the search for a crossing are trimmed with the polars too.
#[test]
fn a_place_at_which_a_mode_turns_unstable_is_found_with_the_polars() {
    let d = scratch("cg-crossing");
    let polars = ["--polars", "test.polars"];
    let of = |more: &[&str]| {
        let base = ["locus", "test.avl", "-q", "--json", "--crossings"];
        let v = json(&d, &[&base[..], more].concat());
        let found = v["crossings"].as_array().unwrap().clone();
        assert_eq!(found.len(), 1, "{more:?}");
        assert_eq!(found[0]["turns"], "unstable");
        found[0]["value"].as_f64().unwrap()
    };
    let plain = of(&["--cg=0:3:2"]);
    let with = of(&[&["--cg=0:3:2"][..], &polars].concat());
    assert!((plain - 0.645_538_4).abs() < 1e-6, "{plain}");
    assert!((with - 0.646_578_0).abs() < 1e-6, "{with}");
    // Close to it AVL's size limit drops the slow mode at a row, which is no
    // reason to find it elsewhere.
    for range in ["--cg=0.6:0.7:3", "--cg=0.64:0.66:41", "--cg=0.646:0.647:4"] {
        let finer = of(&[&[range][..], &polars].concat());
        assert!((finer - with).abs() < 1e-9, "{range}: {finer} {with}");
    }
}

/// T1297: a row whose density has no height in the standard atmosphere has
/// no Reynolds numbers: the first such row is named.
#[test]
fn a_row_that_cannot_be_trimmed_is_named() {
    let d = scratch("trim-each-errors");
    let base = ["locus", "test.avl", "--polars", "test.polars", "-q"];
    let run = |more: &[&str]| volar(&d, &[&base[..], more].concat());
    let args = ["--speed", "0.1:1:3", "--level"];
    assert_eq!(run(&args).status.code(), Some(0));
    let out = run(&[&args[..], &["--trim-each"]].concat());
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    let head = "volar locus: at velocity 0.1: run case 1 of test.run: --polars needs an ISA \
                density: density 19.50";
    assert!(err.starts_with(head) && err.lines().count() == 1, "{err}");
    // Needs the polars, and speeds.
    let out = volar(
        &d,
        &["locus", "test.avl", "--speed", "10:20:2", "--trim-each"],
    );
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        run(&["--mass", "1:2:2", "--trim-each"]).status.code(),
        Some(2)
    );
}
