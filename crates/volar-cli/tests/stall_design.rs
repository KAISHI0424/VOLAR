//! T2724: `volar stall --design NAME=VAL`.
//!
//! tests/data/flap-tables' wing with a design variable at its tip: the table
//! is `stall_sweep`'s on the setup with the twist built in
//! (`Prepared::twisted`) bit for bit, and the lattice's lift is the one with
//! the design variable at every state. The trim has the twist too.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_aero::Prepared;
use volar_aero::decamber::{DecamberOptions, StripSection, stall_sweep};
use volar_geom::mesh::Mesh;
use volar_testdata::workspace_root;

const SIDE: &str = "Wing, 1, up.csv\nWing, 2, up.csv\nWing, 3, up.csv\n";

/// The wing's folder with `DESIGN` lines on its last section: `washout`
/// turns the tip by a degree per unit.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-stall-design-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let data = workspace_root().join("tests/data/flap-tables");
    for f in ["wing.run", "up.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    let avl = std::fs::read_to_string(data.join("wing.avl")).unwrap();
    let avl = format!("{}\nDESIGN\nwashout 1.0\n", avl.trim_end());
    std::fs::write(d.join("wing.avl"), avl).unwrap();
    std::fs::write(d.join("wing.polars"), SIDE).unwrap();
    d
}

fn volar(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

fn stall(dir: &Path, args: &[&str]) -> Value {
    let base = ["stall", "wing.avl", "--alpha=0:18:10", "--json", "-q"];
    let (code, out, err) = volar(dir, &[&base[..], args].concat());
    assert_eq!(code, Some(0), "{args:?}: {err}");
    serde_json::from_str(&out).unwrap()
}

#[test]
fn the_twist_is_on_every_state() {
    let d = scratch("states");
    let file = volar_io::case::load(&d.join("wing.avl")).unwrap().avl;
    let mesh = Mesh::from_avl(&file, &d, false).unwrap();
    let xyz = file.header.xyz_ref;
    let csv = std::fs::read_to_string(d.join("up.csv")).unwrap();
    let polar = volar_io::polar::read_polar_csv(&csv).unwrap().remove(0);
    let sections: Vec<Option<StripSection>> = (0..mesh.strips.len())
        .map(|j| {
            let slope = volar_aero::decamber::lattice_slope(&mesh, j);
            Some(StripSection::on_lattice(polar.clone(), slope).unwrap())
        })
        .collect();
    let lift = |cl: &[f64]| volar_cli::decambered::airplane_lift((&file, &mesh), cl);
    let degrees: Vec<f64> = (0..10).map(|k| 2.0 * f64::from(k)).collect();
    let alphas: Vec<f64> = degrees.iter().map(|a| a.to_radians()).collect();
    let opts = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let state = volar_aero::OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: volar_geom::Vec3::ZERO,
        delcon: vec![0.0],
        mach: 0.0,
        xyz_ref: xyz,
        cdref: 0.0,
    };
    let plain = stall(&d, &[]);
    assert_eq!(plain["designs"], json!({"washout": 0.0}));
    let mut onsets = Vec::new();
    for washout in [0.0, -3.0, 2.5] {
        let v = stall(&d, &[&format!("--design=washout={washout}")]);
        assert_eq!(v["designs"], json!({"washout": washout}));
        if washout == 0.0 {
            assert_eq!(v, plain);
        }
        let untwisted = Prepared::new(&file, &mesh, 0.0, xyz, xyz).unwrap();
        let camber = untwisted.strip_camber(&mesh).unwrap();
        let prep = untwisted.clone().twisted(&[washout]);
        let sweep = stall_sweep(&prep, &mesh, &camber, &state, &alphas, &sections, opts);
        for (k, p) in v["points"].as_array().unwrap().iter().enumerate() {
            let at = format!("washout {washout}, alpha {}", degrees[k]);
            let strips = &sweep.points[k].solution.as_ref().unwrap().cl;
            assert_eq!(p["CL"], json!(lift(strips)), "{at}");
            let here = volar_aero::OperatingPoint {
                alpha: alphas[k],
                ..state.clone()
            };
            let want = lift(&untwisted.strip_cl0(&mesh, &here, &[washout]));
            let got = p["CL_lattice"].as_f64().unwrap();
            assert!((got - want).abs() <= 1e-13, "{at}: {got} vs {want}");
        }
        onsets.push(v["onset"]["alpha"].as_f64().unwrap());
    }
    // The middle of the wing stalls first: a tip turned down takes some of
    // its upwash away, and stall starts later; turned up, earlier.
    assert!(onsets[1] > onsets[0] + 0.05, "{onsets:?}");
    assert!(onsets[2] < onsets[0] - 0.05, "{onsets:?}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// A run case that trims the flap to a pitching moment gets another
/// deflection with the twist: `volar solve --design`'s, which then gives the
/// same table when named with `--control`.
#[test]
fn the_trim_has_the_twist() {
    let d = scratch("trim");
    let run = std::fs::read_to_string(d.join("wing.run")).unwrap();
    let trimmed = run.replace(
        " flap         ->  flap        =   0.00000",
        " flap         ->  Cm pitchmom =  -0.02000",
    );
    assert_ne!(run, trimmed);
    std::fs::write(d.join("wing.run"), trimmed).unwrap();
    let flap = |args: &[&str]| -> f64 {
        let (code, out, err) = volar(&d, &[&["solve", "wing.avl", "--json"], args].concat());
        assert_eq!(code, Some(0), "{err}");
        let v: Value = serde_json::from_str(&out).unwrap();
        v["cases"][0]["controls"][0]["deflection"].as_f64().unwrap()
    };
    let design = "--design=washout=-3";
    let (plain, twisted) = (flap(&[]), flap(&[design]));
    assert!((plain - twisted).abs() > 0.1, "{plain} and {twisted}");
    let named = format!("--control=flap={twisted}");
    assert_eq!(stall(&d, &[design]), stall(&d, &[design, &named]));
    assert_ne!(
        stall(&d, &[design]),
        stall(&d, &[design, "--control=flap=0"])
    );
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn unknown_design_variables() {
    let d = scratch("unknown");
    let why = "--design twist=1: wing.avl has no design variable named \"twist\" (its design \
               variables: washout)\n";
    for cmd in ["stall", "polars"] {
        let args = [cmd, "wing.avl", "--alpha=0", "--design=twist=1"];
        let (code, out, err) = volar(&d, &args);
        let want = format!("volar {cmd}: {why}");
        assert_eq!((code, out.as_str(), err), (Some(1), "", want));
    }
    let bare = workspace_root().join("tests/data/flap-tables");
    let args = ["stall", "wing.avl", "--alpha=0", "--design=washout=1"];
    let (code, _, err) = volar(&bare, &args);
    let want = "volar stall: --design washout=1: wing.avl has no design variable named \
                \"washout\" (it has none)\n";
    assert_eq!((code, err.as_str()), (Some(1), want));
    let args = ["stall", "wing.avl", "--alpha=0", "--design=washout"];
    let (code, _, err) = volar(&d, &args);
    assert_eq!(code, Some(2), "{err}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// T2730: `volar solve --decamber --design` is the state of `volar stall
/// --design` at its angle: the strips to 1e-9 (the ways there differ), the
/// same stalled strips; a zero twist gives the bytes without the option.
#[test]
fn volar_solve_decamber_has_the_twist() {
    let d = scratch("solve");
    let solve = |args: &[&str]| -> Value {
        let base = ["solve", "wing.avl", "--polars=wing.polars", "--decamber"];
        let (code, out, err) = volar(&d, &[&base[..], &["--json", "-q"], args].concat());
        assert_eq!(code, Some(0), "{args:?}: {err}");
        let mut v: Value = serde_json::from_str(&out).unwrap();
        v["cases"][0].take()
    };
    let near = |a: &Value, b: &Value| (a.as_f64().unwrap() - b.as_f64().unwrap()).abs();
    for washout in [-3.0, 2.5] {
        let design = format!("--design=washout={washout}");
        let table = stall(&d, &[&design]);
        for k in [4, 9] {
            let point = &table["points"][k];
            let alpha = format!("--alpha={}", point["alpha"]);
            let got = solve(&[&alpha, &design]);
            let at = format!("washout {washout}, {alpha}");
            assert!(near(&got["decambered"]["CL"], &point["CL"]) <= 1e-9, "{at}");
            assert_eq!(got["decambered"]["stalled"], point["stalled"], "{at}");
            assert_eq!(point["on_branch"], true, "{at}");
            assert_eq!(point["stalled"] == json!([]), k == 4, "{at}");
            let flat = solve(&[&alpha]);
            let twist = near(&got["decambered"]["CL"], &flat["decambered"]["CL"]);
            assert!(twist > 1e-3, "{at}: {twist}");
        }
    }
    let text = |args: &[&str]| -> String {
        let base = ["solve", "wing.avl", "--polars=wing.polars", "--decamber"];
        let (code, out, _) = volar(&d, &[&base[..], &["--alpha=17"], args].concat());
        assert_eq!(code, Some(0));
        out
    };
    assert_eq!(text(&["--design=washout=0"]), text(&[]));
    std::fs::remove_dir_all(&d).unwrap();
}
