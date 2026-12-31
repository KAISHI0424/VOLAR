//! T2842: the numbers the VS Code extension's plots are drawn from, for the
//! samples whose plots AVL itself drew (`tests/data/plots/*/*.ps`,
//! `tools/run_avl_plots.sh`): `tests/data/plots/vanilla/case-1.json` holds the
//! `volar/geometry` and (T2847) `volar/geometryItems` answers and run case 1 of `volar solve --json
//! --elements`, rounded to 9 decimals, for the extension's unit tests
//! (editors/vscode/src/unit-test), which compare the plots with AVL's. This
//! test keeps those files what VOLAR gives.
//!
//! `VOLAR_UPDATE_SNAPSHOTS=1` writes them again.

use std::process::Command;

use serde_json::{Value, json};
use volar_testdata::{GLIBC_MATH, runs_dir};

/// The largest difference allowed: half a unit of the ninth decimal each
/// way (the numbers are lengths up to 120 and coefficients).
const TOL: f64 = 2e-9;

fn rounded(v: Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => {
            // `+ 0.0`: no "-0.0" for a rounded-off negative.
            json!((n.as_f64().unwrap() * 1e9).round() / 1e9 + 0.0)
        }
        Value::Array(a) => a.into_iter().map(rounded).collect(),
        Value::Object(o) => o.into_iter().map(|(k, v)| (k, rounded(v))).collect(),
        v => v,
    }
}

/// Whether number `key` of objects `(got, want)` can't be told to [`TOL`]
/// with another math library than the one the files were written with
/// (glibc's), though what it is worked out from agrees that well: the centre
/// of pressure of a strip without lift is noise over noise, and a mode's time
/// to double or halve is one over its eigenvalue's real part, so that a slow
/// mode's time (plane's spiral, 40.7 s) is a thousand times as sensitive: its
/// reciprocal is compared here instead.
fn noise(key: &str, (got, want): (&Value, &Value)) -> bool {
    match key {
        "xcp" => got["cl"] == 0.0 && want["cl"] == 0.0,
        "time_to_double" | "time_to_half" | "period" => {
            match (got[key].as_f64(), want[key].as_f64()) {
                (Some(a), Some(b)) => {
                    let (a, b) = (1.0 / a, 1.0 / b);
                    assert!((a - b).abs() <= TOL, "1/{key}: {a} now, {b} in the file");
                    true
                }
                _ => false,
            }
        }
        _ => false,
    }
}

fn same(at: &str, got: &Value, want: &Value) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            assert!((a - b).abs() <= TOL, "{at}: {a} now, {b} in the file");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}");
            for (k, (a, b)) in a.iter().zip(b).enumerate() {
                same(&format!("{at}[{k}]"), a, b);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert!(a.keys().eq(b.keys()), "{at}: {:?}", a.keys());
            for (k, a) in a {
                if GLIBC_MATH || !noise(k, (got, want)) {
                    same(&format!("{at}.{k}"), a, &b[k]);
                }
            }
        }
        _ => assert_eq!(got, want, "{at}"),
    }
}

#[test]
fn the_plots_inputs_are_what_volar_gives() {
    for name in ["vanilla", "plane", "bd"] {
        let avl = runs_dir().join(format!("{name}.avl"));
        let bytes = std::fs::read(&avl).unwrap();
        let text = volar_io::text::decode(&bytes).text.into_owned();
        let geometry = volar_lsp::geometry::avl_geometry(&text, Some(&avl));
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(runs_dir())
            .args(["solve", &format!("{name}.avl"), "--json", "--elements"])
            .arg("--quiet")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut solve: Value = serde_json::from_slice(&out.stdout).unwrap();
        let items = volar_lsp::geometry::avl_geometry_items(&text, Some(&avl));
        let got = rounded(
            json!({"geometry": geometry, "items": items, "case": solve["cases"][0].take()}),
        );
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/data/plots/{name}/case-1.json"));
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&file, format!("{got}\n")).unwrap();
        }
        let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        same(name, &got, &want);
        assert_eq!(got["geometry"]["status"], "loaded");
        assert_eq!(got["case"]["case"], 1);
    }
}

/// T2903: run case 2 of vanilla (beta 5), which the extension's unit tests
/// compare with case 1 in the Trefftz plane plot: its state and its strips.
#[test]
fn the_compared_plots_inputs_are_what_volar_gives() {
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(runs_dir())
        .args(["solve", "vanilla.avl", "--case", "2", "--json", "--quiet"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let mut solve: Value = serde_json::from_slice(&out.stdout).unwrap();
    let got = rounded(json!({"case": solve["cases"][0].take()}));
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/data/plots/vanilla/case-2.json");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&file, format!("{got}\n")).unwrap();
    }
    let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    same("vanilla 2", &got, &want);
    assert_eq!(got["case"]["case"], 2);
    let strips = |s: &Value| s["strips"].as_array().unwrap().len();
    let surfaces = got["case"]["surfaces"].as_array().unwrap();
    assert!(surfaces.len() == 5 && surfaces.iter().all(|s| strips(s) > 0));
}

/// T2855: the off-body flow's arrows: `volar/survey`'s result for the points
/// of the survey AVL plotted for bd (`geometry-flow.ps`, `whole-flow.ps`).
#[test]
fn the_flow_plots_inputs_are_what_volar_gives() {
    let avl = runs_dir().join("bd.avl");
    let bytes = std::fs::read(&avl).unwrap();
    let text = volar_io::text::decode(&bytes).text.into_owned();
    let cli = std::path::Path::new(env!("CARGO_BIN_EXE_volar"));
    let points = "60,-20,-5:60,20,-5:60,20,10:60,-20,10:5:4";
    let answer = volar_lsp::run::survey(
        Some(cli),
        &avl,
        (1, points, &Value::Null),
        &text,
        None,
        None,
    );
    assert_eq!(answer["ok"], true, "{answer}");
    let mut result = answer["result"].clone();
    result["file"] = json!("bd.avl");
    result["run"] = json!("bd.run");
    let got = rounded(result);
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/data/plots/bd/survey.json");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&file, format!("{got}\n")).unwrap();
    }
    let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    same("survey", &got, &want);
    assert_eq!(got["points"].as_array().unwrap().len(), 20);
}

/// T2845: the root locus plot's numbers: `volar/roots`' result for the
/// samples whose MODE plot AVL drew, without the eigenvectors.
#[test]
fn the_root_plots_inputs_are_what_volar_gives() {
    for (name, cases) in [("plane", 1), ("bd", 7)] {
        let avl = runs_dir().join(format!("{name}.avl"));
        let bytes = std::fs::read(&avl).unwrap();
        let text = volar_io::text::decode(&bytes).text.into_owned();
        let cli = std::path::Path::new(env!("CARGO_BIN_EXE_volar"));
        let answer = volar_lsp::run::roots(
            Some(cli),
            &avl,
            &text,
            None,
            None,
            (false, &[], false),
            None,
        );
        assert_eq!(answer["ok"], true, "{answer}");
        let mut result = answer["result"].clone();
        result["file"] = json!(format!("{name}.avl"));
        result["run"] = json!(format!("{name}.run"));
        for c in result["cases"].as_array_mut().unwrap() {
            for m in c["modes"].as_array_mut().unwrap() {
                m.as_object_mut().unwrap().remove("vector");
            }
        }
        let got = rounded(result);
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/data/plots/{name}/roots.json"));
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&file, format!("{got}\n")).unwrap();
        }
        let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        same(name, &got, &want);
        assert_eq!(got["cases"].as_array().unwrap().len(), cases);
    }
}

/// T3285: the curves of the root locus plot: `volar/locus`' results for bd's
/// first run case, over the speed from half to one and a half times its own
/// (the middle row is the case itself) and over a pitch damper's gain; T3335:
/// and over a few speeds with each mode's level; T3347: and over the gain of a
/// yaw damper with a washout filter and with a servo (T3365) too.
#[test]
fn the_locus_curves_inputs_are_what_volar_gives() {
    let avl = runs_dir().join("bd.avl");
    let text = volar_io::text::decode(&std::fs::read(&avl).unwrap())
        .text
        .into_owned();
    let cli = std::path::Path::new(env!("CARGO_BIN_EXE_volar"));
    let damper = json!({"parameter": "loop", "control": "elevator", "state": "q",
        "degrees": true, "range": "-1:1:21", "crossings": true});
    let washed = json!({"parameter": "loop", "control": "rudder", "state": "r",
        "degrees": true, "range": "0:-1:11", "washout": "2", "crossings": true});
    let lagged = json!({"parameter": "loop", "control": "rudder", "state": "r",
        "degrees": true, "range": "0:-3:11", "washout": "2", "servo": "0.1", "crossings": true});
    let few = json!({"parameter": "speed", "range": "3:6:7", "crossings": true});
    for (kind, sweep, levels) in [
        (
            "speed",
            json!({"parameter": "speed", "range": "2.82403:8.47209:21", "crossings": true}),
            None,
        ),
        ("gain", damper, None),
        ("levels", few, Some("B,I")),
        ("washout", washed, Some("A,I")),
        ("servo", lagged, Some("A,I")),
    ] {
        let args = volar_lsp::run::locus_args(&sweep).unwrap();
        let of = (1, &args[..], None);
        let how = (false, &[][..], levels);
        let answer = volar_lsp::run::locus(Some(cli), &avl, of, &text, None, None, how);
        assert_eq!(answer["ok"], true, "{answer}");
        let mut result = answer["result"].clone();
        result["file"] = json!("bd.avl");
        result["run"] = json!("bd.run");
        let got = rounded(result);
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/data/plots/bd/locus-{kind}.json"));
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&file, format!("{got}\n")).unwrap();
        }
        let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        same(kind, &got, &want);
    }
}

/// T3391: what the picture of the guide's yaw damper walk is drawn from: the
/// b737's roots, and the curves over the damper's gain without a servo and with
/// one of 0.5 s, with the gains where the Dutch roll reaches Level 1.
#[test]
fn the_yaw_damper_picture_s_inputs_are_what_volar_gives() {
    let avl = runs_dir().join("b737.avl");
    let text = volar_io::text::decode(&std::fs::read(&avl).unwrap())
        .text
        .into_owned();
    let cli = std::path::Path::new(env!("CARGO_BIN_EXE_volar"));
    let kept = |kind: &str, answer: Value| {
        assert_eq!(answer["ok"], true, "{answer}");
        let mut result = answer["result"].clone();
        result["file"] = json!("b737.avl");
        result["run"] = json!("b737.run");
        for c in result["cases"].as_array_mut().into_iter().flatten() {
            for m in c["modes"].as_array_mut().unwrap() {
                m.as_object_mut().unwrap().remove("vector");
            }
        }
        let got = rounded(result);
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/data/plots/b737/{kind}.json"));
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&file, format!("{got}\n")).unwrap();
        }
        let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        same(kind, &got, &want);
        got
    };
    kept(
        "roots",
        volar_lsp::run::roots(
            Some(cli),
            &avl,
            &text,
            None,
            None,
            (false, &[], false),
            None,
        ),
    );
    for (kind, servo, gain) in [
        ("damper", None, -0.0444),
        ("damper-servo", Some("0.5"), -0.0934),
    ] {
        let mut sweep = json!({"parameter": "loop", "control": "rudder", "state": "r",
            "degrees": true, "range": "0:-0.5:26", "crossings": true});
        if let Some(servo) = servo {
            sweep["servo"] = json!(servo);
        }
        let args = volar_lsp::run::locus_args(&sweep).unwrap();
        let (of, how) = ((1, &args[..], None), (false, &[][..], Some("A,III")));
        let answer = volar_lsp::run::locus(Some(cli), &avl, of, &text, None, None, how);
        let changes = kept(kind, answer)["level_changes"].clone();
        let [change] = &changes.as_array().unwrap()[..] else {
            panic!("{kind}: {changes}");
        };
        assert_eq!(
            (&change["name"], &change["to"]),
            (&json!("dutch_roll"), &json!("one"))
        );
        // The guide's number, to its digits.
        let value = change["value"].as_f64().unwrap();
        assert!((value - gain).abs() <= 5e-5, "{kind}: {value}");
    }
}

/// T3349: the frequency response plot's: `volar/bode`'s results for bd: level
/// (case 1) to the elevator, where only the longitudinal states move, and
/// banked 20 degrees (case 3) to a gust along z, where all twelve do.
#[test]
fn the_frequency_response_s_inputs_are_what_volar_gives() {
    let avl = runs_dir().join("bd.avl");
    let text = volar_io::text::decode(&std::fs::read(&avl).unwrap())
        .text
        .into_owned();
    let cli = std::path::Path::new(env!("CARGO_BIN_EXE_volar"));
    for (kind, case, input) in [
        (
            "elevator",
            1,
            json!({"control": "elevator", "degrees": true, "frequency": "0.01:100:41"}),
        ),
        ("gust", 3, json!({"gust": "w", "frequency": "0.1:10:21"})),
    ] {
        let args = volar_lsp::run::bode_args(&input).unwrap();
        let of = (case, &args[..]);
        let answer = volar_lsp::run::bode(Some(cli), &avl, of, &text, None, None, (false, &[]));
        assert_eq!(answer["ok"], true, "{answer}");
        let mut result = answer["result"].clone();
        result["file"] = json!("bd.avl");
        result["run"] = json!("bd.run");
        let got = rounded(result);
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/data/plots/bd/bode-{kind}.json"));
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&file, format!("{got}\n")).unwrap();
        }
        let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        same(kind, &got, &want);
    }
}

/// T3467: what the picture of the guide's sweep results is drawn from: the CSV
/// of the sweep over the Supra's flap in docs/cli-recipes.md, with the numbers
/// of its inputs and outputs to six decimals.
#[test]
fn the_sweep_picture_s_inputs_are_what_volar_gives() {
    let recipes = volar_testdata::doc_text("docs/cli-recipes.md");
    let sweep = (recipes.split("```toml\n"))
        .find(|b| b.starts_with("# Trimmed drag polars of the Supra"))
        .and_then(|b| b.split("```").next())
        .unwrap();
    let d = std::env::temp_dir().join(format!("volar-flap-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for name in [
        "supra.avl",
        "supra.run",
        "supra.mass",
        "fuseSupra.dat",
        "ag40d.dat",
        "ag41d.dat",
        "ag42d.dat",
        "ag43d.dat",
    ] {
        std::fs::copy(runs_dir().join(name), d.join(name)).unwrap();
    }
    std::fs::write(d.join("flap-polars.toml"), sweep).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(&d)
        .args(["sweep", "flap-polars.toml", "-o", "flap-polars.csv", "-q"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    // Those before `iterations`: the rest is not drawn, or is noise.
    let columns = 6;
    let csv = std::fs::read_to_string(d.join("flap-polars.csv")).unwrap();
    let got: Vec<Vec<String>> = csv
        .lines()
        .map(|line| {
            let cells = line.split(',').collect::<Vec<_>>();
            let short = |c: &&str| match c.parse::<f64>() {
                Ok(v) => ((v * 1e6).round() / 1e6).to_string(),
                Err(_) => (*c).to_string(),
            };
            let kept = cells[..columns].iter().map(short);
            kept.chain([(*cells.last().unwrap()).to_string()]).collect()
        })
        .collect();
    assert_eq!(got.len(), 21);
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/data/plots/supra/flap-polars.csv");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        let text: String = got.iter().map(|row| row.join(",") + "\n").collect();
        std::fs::write(&file, text).unwrap();
    }
    let want = std::fs::read_to_string(&file).unwrap();
    let want: Vec<Vec<&str>> = want.lines().map(|l| l.split(',').collect()).collect();
    assert_eq!(got.len(), want.len());
    for (k, (got, want)) in got.iter().zip(&want).enumerate() {
        assert_eq!(got.len(), want.len(), "line {}", k + 1);
        for (a, b) in got.iter().zip(want) {
            match (a.parse::<f64>(), b.parse::<f64>()) {
                // Half a unit of the sixth decimal each way.
                (Ok(x), Ok(y)) => assert!((x - y).abs() <= 1.001e-6, "line {}: {a}, {b}", k + 1),
                _ => assert_eq!(a, b, "line {}", k + 1),
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T3353: the time response plot's: `volar/response`'s results for bd: level
/// (case 1) after a doublet of the elevator, which leaves the lateral states
/// at rest, and banked 20 degrees (case 3) in a gust along y.
#[test]
fn the_time_response_s_inputs_are_what_volar_gives() {
    let avl = runs_dir().join("bd.avl");
    let text = volar_io::text::decode(&std::fs::read(&avl).unwrap())
        .text
        .into_owned();
    let cli = std::path::Path::new(env!("CARGO_BIN_EXE_volar"));
    for (kind, case, input) in [
        (
            "doublet",
            1,
            json!({"control": "elevator", "step": "2", "doublet": "0.5", "degrees": true,
                "time": "8", "dt": "0.1"}),
        ),
        (
            "gust",
            3,
            json!({"gust": "v", "step": "1", "time": "4", "dt": "0.05"}),
        ),
        // T3357: the same with a yaw damper at work.
        (
            "damped",
            3,
            json!({"gust": "v", "step": "1", "time": "4", "dt": "0.05",
                "damper": {"control": "rudder", "state": "r", "gain": "-20", "washout": "1"}}),
        ),
    ] {
        let args = volar_lsp::run::response_args(&input).unwrap();
        let of = (case, &args[..]);
        let answer = volar_lsp::run::response(Some(cli), &avl, of, &text, None, None, (false, &[]));
        assert_eq!(answer["ok"], true, "{answer}");
        let mut result = answer["result"].clone();
        result["file"] = json!("bd.avl");
        result["run"] = json!("bd.run");
        let got = rounded(result);
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/data/plots/bd/response-{kind}.json"));
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&file, format!("{got}\n")).unwrap();
        }
        let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        same(kind, &got, &want);
    }
}

/// T1640, T2858: the modes whose animation AVL drew (`mode-*.ps`): each with
/// its run case's steady motion from `volar/roots`, its eigenvector turned so
/// that its largest part is real at time 0, as the extension shows it, and
/// the poses `volar_dyn::animation` gives it at AVL's frames in flight.
#[test]
fn the_animated_modes_inputs_are_what_volar_gives() {
    use volar_dyn::animation::{evnorm, moving_mode_frames};
    use volar_dyn::eigen::{Complex, Eigenvalue, Mode};
    use volar_dyn::sysmat::ip;

    // SYSMAT's order, which the vectors are in.
    const STATES: [&str; 12] = [
        "u", "w", "q", "the", "v", "p", "r", "phi", "x", "y", "z", "psi",
    ];
    let f = |v: &Value| v.as_f64().unwrap();
    // The run case, the root, and the frames: how many, how far apart (s) and
    // the mode's scale.
    for (name, plot, case, root, count, step, scale) in [
        ("bd", "mode-dutch", 1, [-1.50921, 3.19667], 9, 0.025, 1.0),
        ("bd", "mode-turn", 2, [-0.151145, 1.21829], 41, 0.025, 1.25),
        (
            "plane",
            "mode-phugoid",
            1,
            [-0.648094e-2, 0.520639],
            21,
            0.03125,
            -1.0,
        ),
    ] {
        let avl = runs_dir().join(format!("{name}.avl"));
        let text = volar_io::text::decode(&std::fs::read(&avl).unwrap())
            .text
            .into_owned();
        let cli = std::path::Path::new(env!("CARGO_BIN_EXE_volar"));
        let answer = volar_lsp::run::roots(
            Some(cli),
            &avl,
            &text,
            None,
            None,
            (false, &[], false),
            None,
        );
        assert_eq!(answer["ok"], true, "{answer}");
        let mut run = answer["result"]["cases"][case - 1].clone();
        let modes = run["modes"].as_array().unwrap();
        let near = |m: &&Value| {
            (f(&m["re"]) - root[0]).abs() <= 1e-5 && (f(&m["im"]) - root[1]).abs() <= 1e-5
        };
        let mut mode = modes.iter().find(near).unwrap().clone();

        let motion = run["motion"].clone();
        let mut parval = [0.0; ip::TOT];
        for (k, at) in [ip::PHI, ip::THE, ip::PSI].into_iter().enumerate() {
            parval[at] = f(&motion["attitude"][k]);
            parval[ip::ROTX + k] = f(&motion["rates"][k]);
        }
        parval[ip::ALFA] = f(&run["state"]["alpha"]);
        parval[ip::BETA] = f(&run["state"]["beta"]);
        parval[ip::VEE] = f(&run["state"]["velocity"]);
        let [bref, cref, unitl] = ["Bref", "Cref", "Lunit"].map(|k| f(&motion[k]));

        let mut vector = [Complex { re: 0.0, im: 0.0 }; 12];
        for (at, part) in mode["vector"].as_array().unwrap().iter().enumerate() {
            assert_eq!(part["state"], STATES[at]);
            vector[at] = Complex {
                re: f(&part["re"]),
                im: f(&part["im"]),
            };
        }
        // The size of a part alone, over what EVNORM divides it by.
        let size = |k: usize| {
            let mut one = [Complex { re: 0.0, im: 0.0 }; 12];
            one[k] = vector[k];
            let factor = evnorm(&one, bref * unitl, parval[ip::VEE]);
            if one[k].re == 0.0 && one[k].im == 0.0 {
                0.0
            } else {
                1.0 / factor
            }
        };
        let largest = (0..12)
            .max_by(|&a, &b| size(a).total_cmp(&size(b)))
            .map(|k| vector[k])
            .unwrap();
        let long = largest.re.hypot(largest.im);
        let (c, s) = (largest.re / long, -largest.im / long);
        for (at, part) in mode["vector"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            let v = vector[at];
            vector[at] = Complex {
                re: v.re * c - v.im * s,
                im: v.re * s + v.im * c,
            };
            part["re"] = json!(vector[at].re);
            part["im"] = json!(vector[at].im);
        }
        let shape = Mode {
            value: Eigenvalue {
                re: f(&mode["re"]),
                im: f(&mode["im"]),
            },
            vector,
        };
        let frames: Vec<Value> =
            moving_mode_frames(&shape, &parval, bref, cref, unitl, scale, step, count)
                .iter()
                .map(|p| json!({"time": p.time, "position": p.position, "angles": p.angles}))
                .collect();
        run["modes"] = json!([mode]);
        run.as_object_mut().unwrap().remove("eigenvalues");
        let got = json!({"run": run, "step": step, "scale": scale, "frames": frames});
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/data/plots/{name}/{plot}.json"));
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&file, format!("{got}\n")).unwrap();
        }
        let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        same(plot, &got, &want);
        assert_eq!(got["frames"].as_array().unwrap().len(), count);
    }
}
