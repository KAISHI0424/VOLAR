//! T2986: `volar modes --design NAME=VAL` builds each case's system with
//! the design variables' changes, as MODE does after OPER's `DE` command
//! (`DELDES` stays set).
//!
//! - supra with `--design twist=1.5`, every run case: the trimmed state,
//!   SYSMAT's A and B and, with `--approximate`, APPMAT's equal real AVL's
//!   (`tests/data/modedesign`) to 1e-12 of their peak, and the eigenvalues
//!   those of AVL's A to 1e-8 of the fastest; each differs from the run without the option.
//! - `--design twist=0` prints the plain eigenvalues byte for byte, and the
//!   JSON names every design variable with its value (testdes' five).
//! - With `--polars` the trim is `volar trim --polars --design`'s, bit for
//!   bit.
//! - T3030: `volar response`, `volar locus` and `volar modes --animate` with
//!   the option use the same system.
//! - An unknown name is one error line, exit code 1.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_dyn::eigenvalues;
use volar_testdata::{StateSystem, parse_sys, runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let out = volar(dir, args);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {err}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-modes-design-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The rows of `m`, a matrix of the JSON.
fn rows(m: &Value) -> Vec<Vec<f64>> {
    let row = |r: &Value| {
        let r = r.as_array().unwrap();
        r.iter().map(|x| x.as_f64().unwrap()).collect()
    };
    m.as_array().unwrap().iter().map(row).collect()
}

/// The largest difference of two matrices over the peak of `want`.
fn difference(got: &[Vec<f64>], want: &[Vec<f64>]) -> f64 {
    assert_eq!(got.len(), want.len());
    let peak = want.iter().flatten().fold(0.0f64, |m, x| m.max(x.abs()));
    let mut worst = 0.0f64;
    for (g, w) in got.iter().zip(want) {
        assert_eq!(g.len(), w.len());
        for (g, w) in g.iter().zip(w) {
            worst = worst.max((g - w).abs());
        }
    }
    worst / peak
}

#[test]
fn the_systems_are_avls_after_de() {
    let text =
        std::fs::read_to_string(workspace_root().join("tests/data/modedesign/supra.txt")).unwrap();
    let avl = parse_sys(&text).unwrap();
    assert_eq!(avl.len(), 5);
    let d = folder("avl");
    for approximate in [false, true] {
        let sys = d.join(format!("{approximate}.sys"));
        let sys = sys.to_str().unwrap();
        let mut args = vec!["modes", "supra.avl", "--json", "-q", "--force"];
        args.extend(["--system", sys]);
        if approximate {
            args.push("--approximate");
        }
        let plain = json(&runs_dir(), &args);
        args.extend(["--design", "twist=1.5"]);
        let twisted = json(&runs_dir(), &args);
        let cases = twisted["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 5);
        for ((case, plain), want) in cases
            .iter()
            .zip(plain["cases"].as_array().unwrap())
            .zip(&avl)
        {
            let what = format!("case {} approximate {approximate}", want.run);
            assert_eq!(case["case"], want.run, "{what}");
            assert_eq!(case["designs"], serde_json::json!({"twist": 1.5}));
            assert!(plain.get("designs").is_none());
            let (state, system): (_, &StateSystem) = if approximate {
                (&want.app_state, &want.appmat)
            } else {
                (&want.state, &want.sysmat)
            };
            let alpha = case["state"]["alpha"].as_f64().unwrap().to_radians();
            assert!((alpha - state.alfa).abs() <= 1e-12, "{what}: {alpha}");
            let (a, b) = (rows(&case["matrices"]["a"]), rows(&case["matrices"]["b"]));
            let (da, db) = (difference(&a, &system.a), difference(&b, &system.b));
            assert!(da <= 1e-12 && db <= 1e-12, "{what}: A {da:e}, B {db:e}");
            let without = difference(&rows(&plain["matrices"]["a"]), &system.a);
            assert!(without > 1e-5, "{what}: {without:e} without the twist");
            // The eigenvalues are those of AVL's A.
            let (vee, unitl, bref) = (state.parval[11], state.refs[0], state.refs[3]);
            let speed = case["state"]["velocity"].as_f64().unwrap();
            assert_eq!(speed, vee, "{what}");
            let m: [[f64; 12]; 12] =
                std::array::from_fn(|i| std::array::from_fn(|j| system.a[i][j]));
            let values = eigenvalues(&m, vee, bref, unitl).unwrap();
            let got = case["eigenvalues"].as_array().unwrap();
            assert_eq!(got.len(), values.len(), "{what}");
            // Over the fastest mode's size: the slow spiral's digits hang on
            // A's last ones (the four roots at zero are close to it).
            let size = values
                .iter()
                .fold(0.0f64, |m, v| m.max(v.re.abs() + v.im.abs()));
            for v in &values {
                let near = got
                    .iter()
                    .map(|g| {
                        let part = |k: &str| g[k].as_f64().unwrap();
                        (part("re") - v.re).abs() + (part("im") - v.im).abs()
                    })
                    .fold(f64::INFINITY, f64::min);
                assert!(near <= 1e-8 * size, "{what}: {v:?} off by {near:e}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn zero_is_the_plain_model_and_the_json_names_them_all() {
    let plain = volar(&runs_dir(), &["modes", "supra.avl", "--case", "1"]);
    let zero = volar(
        &runs_dir(),
        &["modes", "supra.avl", "--case", "1", "--design", "twist=0"],
    );
    assert!(plain.status.success() && zero.status.success());
    assert_eq!(plain.stdout, zero.stdout);
    let twisted = volar(
        &runs_dir(),
        &["modes", "supra.avl", "--case", "1", "--design", "twist=1"],
    );
    assert_ne!(plain.stdout, twisted.stdout);
    // The last value of a name given twice holds, as when DE sets it again.
    let twice = ["--design", "twist=9", "--design", "twist=1"];
    let twice = volar(
        &runs_dir(),
        &[&["modes", "supra.avl", "--case", "1"][..], &twice].concat(),
    );
    assert_eq!(twisted.stdout, twice.stdout);
}

/// The section polars' trim of a wing whose tip a design variable twists.
#[test]
fn with_polars_it_is_volar_trims_state() {
    let d = folder("polars");
    let avl = std::fs::read_to_string(runs_dir().join("test.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut lines: Vec<&str> = avl.split('\n').collect();
    let at = lines
        .iter()
        .position(|l| l.split_whitespace().next() == Some("AFILE"));
    lines.splice(at.unwrap()..at.unwrap(), ["DESIGN", "Root 1.0"]);
    std::fs::write(d.join("test.avl"), lines.join("\n")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let f = f.unwrap().path();
        if f.extension().is_some_and(|e| e == "dat") {
            std::fs::copy(&f, d.join(f.file_name().unwrap())).unwrap();
        }
    }
    let common = [
        "test.avl",
        "--case",
        "1",
        "--json",
        "-q",
        "--polars",
        "test.polars",
        "--cl=0.5",
    ];
    let run = |command: &str, more: &[&str]| json(&d, &[&[command][..], &common, more].concat());
    let design = ["--design", "Root=2"];
    let (trim, modes) = (run("trim", &design), run("modes", &design));
    let alpha = |v: &Value| v["cases"][0]["state"]["alpha"].as_f64().unwrap();
    assert_eq!(alpha(&trim), alpha(&modes));
    assert_ne!(alpha(&modes), alpha(&run("modes", &[])));
    assert_eq!(
        modes["cases"][0]["designs"],
        serde_json::json!({"Root": 2.0})
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn refusals() {
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    for (args, message) in [
        (
            ["supra.avl", "--design", "twst=1"],
            "volar modes: --design twst=1: supra.avl has no design variable named \"twst\" \
             (its design variables: twist); did you mean `twist`?\n",
        ),
        (
            ["plane.avl", "--design", "twist=1"],
            "volar modes: --design twist=1: plane.avl has no design variable named \"twist\" \
             (it has none)\n",
        ),
    ] {
        let out = volar(&runs_dir(), &[&["modes", "-q"][..], &args].concat());
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(text(&out.stdout), "");
        assert_eq!(text(&out.stderr), message);
    }
    // T3030: the same words from the commands that build the same system.
    let frames = folder("refused");
    for (command, more) in [
        ("response", &["--control", "flap", "--step", "1"][..]),
        ("bode", &["--control", "flap"]),
        ("locus", &["--speed", "10:20:2"]),
        (
            "modes",
            &["--case", "1", "--animate", frames.to_str().unwrap()],
        ),
    ] {
        let args = [
            &[command, "supra.avl", "-q", "--design", "twst=1"][..],
            more,
        ]
        .concat();
        let out = volar(&runs_dir(), &args);
        assert_eq!(out.status.code(), Some(1), "{command}");
        assert_eq!(text(&out.stdout), "");
        assert_eq!(
            text(&out.stderr),
            format!(
                "volar {command}: --design twst=1: supra.avl has no design variable named \
                 \"twst\" (its design variables: twist); did you mean `twist`?\n"
            )
        );
    }
    assert_eq!(std::fs::read_dir(&frames).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&frames);
}

/// T3030: `volar response --design` is the response of the system `volar
/// modes --design` writes, byte for byte.
#[test]
fn response_is_of_the_modes_system() {
    use volar_dyn::response::{gust_response, response_csv, step_response};
    let d = folder("response");
    let sys = d.join("s.sys");
    let design = ["--design", "twist=1.5"];
    #[allow(clippy::cast_precision_loss)]
    let t: Vec<f64> = (0..=20).map(|k| f64::from(k) * 0.05).collect();
    for approximate in [false, true] {
        for case in ["1", "3"] {
            let mut common = vec!["supra.avl", "-q", "--case", case];
            if approximate {
                common.push("--approximate");
            }
            let system = ["--json", "--force", "--system", sys.to_str().unwrap()];
            let v = json(
                &runs_dir(),
                &[&["modes"][..], &common, &design, &system].concat(),
            );
            let m = &v["cases"][0]["matrices"];
            let (rows_a, b) = (rows(&m["a"]), rows(&m["b"]));
            let a = std::array::from_fn(|i| std::array::from_fn(|j| rows_a[i][j]));
            let b: [Vec<f64>; 12] = std::array::from_fn(|i| b[i].clone());
            let mut u = vec![0.0; b[0].len()];
            u[0] = 2.0;
            for (input, want) in [
                (
                    ["--control", "flap", "--step", "2"],
                    step_response(&a, &b, &u, &t),
                ),
                (
                    ["--gust", "w", "--step", "0.5"],
                    gust_response(&a, [0.0, 0.0, 0.5], &t),
                ),
            ] {
                let time = ["--time", "1", "--dt", "0.05"];
                let plain = [&["response"][..], &common, &input, &time].concat();
                let args = [&plain[..], &design].concat();
                let out = volar(&runs_dir(), &args);
                assert!(out.status.success());
                let got = String::from_utf8(out.stdout.clone()).unwrap();
                assert_eq!(got, response_csv(&t, &want), "{args:?}");
                assert_ne!(volar(&runs_dir(), &plain).stdout, out.stdout, "{args:?}");
                let v = json(&runs_dir(), &[&args[..], &["--json"]].concat());
                assert_eq!(v["designs"], serde_json::json!({"twist": 1.5}));
                let v = json(&runs_dir(), &[&plain[..], &["--json"]].concat());
                assert!(v.get("designs").is_none());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T3030: a row of `volar locus --design` at the run case's own speed has
/// `volar modes --design`'s eigenvalues, bit for bit.
#[test]
fn locus_goes_through_the_modes() {
    let design = ["--design", "twist=1.5"];
    let pairs = |v: &Value, re: &str, im: &str| -> (u64, u64) {
        let bits = |x: &Value| (x.as_f64().unwrap() + 0.0).to_bits();
        (bits(&v[re]), bits(&v[im]))
    };
    for approximate in [false, true] {
        for case in ["1", "4"] {
            let mut common = vec!["supra.avl", "-q", "--json", "--case", case];
            if approximate {
                common.push("--approximate");
            }
            let modes = json(&runs_dir(), &[&["modes"][..], &common, &design].concat());
            let modes = &modes["cases"][0];
            let mut want: Vec<_> = modes["eigenvalues"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| pairs(e, "re", "im"))
                .collect();
            want.sort_unstable();
            let v = modes["state"]["velocity"].as_f64().unwrap();
            let speed = format!("{v}:{}:2", 1.5 * v);
            let plain = [&["locus"][..], &common, &["--speed", &speed]].concat();
            let first = |args: &[&str]| {
                let v = json(&runs_dir(), args);
                let series = v["series"].as_object().unwrap();
                let row: serde_json::Map<_, _> = series
                    .iter()
                    .map(|(k, c)| (k.clone(), c[0].clone()))
                    .collect();
                let row = Value::Object(row);
                let mut got: Vec<_> = (1..=(series.len() - 1) / 2)
                    .filter(|k| !row[format!("re{k}")].is_null())
                    .map(|k| pairs(&row, &format!("re{k}"), &format!("im{k}")))
                    .collect();
                got.sort_unstable();
                (got, v["designs"].clone())
            };
            let what = format!("case {case} approximate {approximate}");
            let (got, designs) = first(&[&plain[..], &design].concat());
            assert_eq!(got, want, "{what}");
            assert_eq!(designs, serde_json::json!({"twist": 1.5}));
            let (without, designs) = first(&plain);
            assert_ne!(without, want, "{what}");
            assert_eq!(designs, Value::Null);
        }
    }
}

/// T3030: `volar modes --animate --design` writes the frames of the twisted
/// model's modes, whose eigenvalues are `volar modes --design`'s.
#[test]
fn animate_moves_the_twisted_models_modes() {
    use volar_dyn::animation::frames_csv;
    let path = runs_dir().join("supra.avl");
    let case = volar_io::case::load(&path).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let unitl = volar_io::mass::read_mass_file(&runs_dir().join("supra.mass"))
        .unwrap()
        .length_unit
        .value;
    let anim = |deldes: &[f64]| {
        volar_aero::mode_animation(
            &mut volar_aero::Session::new(),
            &case.avl,
            &mesh,
            &case.run,
            (0, deldes),
            unitl,
            &volar_dyn::modemenu::ModeSession::default(),
        )
        .unwrap()
    };
    let (plain, twisted) = (anim(&[]), anim(&[1.5]));
    let d = folder("animate");
    let design = ["--design", "twist=1.5"];
    let common = ["modes", "supra.avl", "-q", "--case", "1"];
    let animate = ["--animate", d.to_str().unwrap()];
    let out = volar(&runs_dir(), &[&common[..], &animate, &design].concat());
    assert!(out.status.success());
    assert!(!twisted.frames.is_empty());
    for (k, frames) in twisted.frames.iter().enumerate() {
        let file = d.join(format!("supra_mode{}.csv", k + 1));
        let got = std::fs::read_to_string(file).unwrap();
        assert_eq!(got, frames_csv(frames), "mode {}", k + 1);
        assert_ne!(got, frames_csv(&plain.frames[k]), "mode {}", k + 1);
    }
    let listed = json(&runs_dir(), &[&common[..], &design, &["--json"]].concat());
    let listed = listed["cases"][0]["eigenvalues"].as_array().unwrap();
    assert_eq!(listed.len(), twisted.modes.len());
    let size = twisted
        .modes
        .iter()
        .fold(0.0f64, |m, v| m.max(v.value.re.abs() + v.value.im.abs()));
    // The listing has its own order of a pair.
    for mode in &twisted.modes {
        let near = |got: &Value| {
            let part = |k: &str| got[k].as_f64().unwrap();
            (part("re") - mode.value.re).abs() + (part("im") - mode.value.im).abs()
        };
        let off = listed.iter().map(near).fold(f64::INFINITY, f64::min);
        assert!(off <= 1e-8 * size, "{off:e}");
    }
    let _ = std::fs::remove_dir_all(&d);
}
