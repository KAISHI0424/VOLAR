//! T1906: `volar modes --json --mass-sensitivities` adds each mode's
//! eigenvalue change per unit of the mass, the principal inertias and the
//! products of inertia (`volar_dyn::eigen::mass_sensitivities`, T1228) as
//! `mass_sensitivities` (`mass`, `ixx`, `iyy`, `izz`, `ixy`, `iyz`, `izx`,
//! each `{re, im}`). plane, b737 and supra (a nonzero product) run case
//! 1: bit for bit with the library on the case's own system; the option
//! needs `--json`.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::dynamics::{CaseSystem, Loaded, Outcome, session_systems};
use volar_dyn::eigen::{Mode, eigenmodes};
use volar_dyn::sysmat::ip;
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::runs_dir;

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

fn loaded(path: &Path) -> Loaded {
    let bytes = std::fs::read(path).unwrap();
    let dir = path.parent().unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).unwrap();
    let run_path = companion_path(path, "run");
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(
        &std::fs::read(&run_path).unwrap(),
        &RunNames::new(&controls),
        &mut tables,
    );
    assert!(report.error.is_none());
    let mesh = Mesh::from_avl(&file, dir, latin1).unwrap();
    Loaded {
        file,
        mesh,
        run: RunFile::Read { tables, report },
        run_name: run_path.display().to_string(),
        unitl: Loaded::unitl_for(path),
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    }
}

fn case_system(path: &Path, case: usize) -> CaseSystem {
    let l = loaded(path);
    let mut out = session_systems(&l, &[case]).unwrap();
    match out.remove(0) {
        (_, Outcome::System(cs)) => *cs,
        (_, Outcome::Skipped(lines)) => panic!("{lines:?}"),
    }
}

fn volar(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .args(args)
        .output()
        .unwrap()
}

/// Case 1's modes in the text order.
fn library(path: &Path) -> (CaseSystem, Vec<Mode>) {
    let cs = case_system(path, 1);
    let vee = cs.inputs.parval[ip::VEE];
    let mut modes = eigenmodes(&cs.system.a, vee, cs.inputs.bref, cs.inputs.unitl).unwrap();
    modes.sort_by(|a, b| {
        a.value
            .re
            .total_cmp(&b.value.re)
            .then(b.value.im.total_cmp(&a.value.im))
    });
    (cs, modes)
}

use volar_dyn::eigen::{MassParameter, left_modes, mass_sensitivities};

#[test]
fn json_equals_the_library() {
    for name in ["plane", "b737", "supra"] {
        let path = sample(&format!("{name}.avl"));
        let p = path.to_str().unwrap();
        let (cs, modes) = library(&path);
        let left = left_modes(&cs.system.a, &modes).unwrap();
        let table = mass_sensitivities(&cs.inputs, &modes, &left).unwrap();
        let out = volar(&[
            "modes",
            p,
            "--json",
            "--mass-sensitivities",
            "--case",
            "1",
            "-q",
        ]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let js = v["cases"][0]["modes"].as_array().unwrap();
        assert_eq!(js.len(), modes.len());
        let keys = ["mass", "ixx", "iyy", "izz", "ixy", "iyz", "izx"];
        assert_eq!(table.len(), keys.len());
        for (j, m) in js.iter().enumerate() {
            let s = m["mass_sensitivities"].as_object().unwrap();
            assert_eq!(s.len(), keys.len());
            for ((param, row), key) in table.iter().zip(keys) {
                assert_eq!(
                    *param,
                    MassParameter::all()[keys.iter().position(|k| *k == key).unwrap()]
                );
                assert_eq!(s[key]["re"].as_f64().unwrap(), row[j].re, "{name} {key}");
                assert_eq!(s[key]["im"].as_f64().unwrap(), row[j].im, "{name} {key}");
            }
        }
        // Without the option, no field.
        let out = volar(&["modes", p, "--json", "--case", "1", "-q"]);
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(
            v["cases"][0]["modes"][0]
                .get("mass_sensitivities")
                .is_none()
        );
    }
    let p = sample("plane.avl");
    let out = volar(&["modes", p.to_str().unwrap(), "--mass-sensitivities"]);
    assert_eq!(out.status.code(), Some(2));
    let out = volar(&[
        "modes",
        p.to_str().unwrap(),
        "--table",
        "--mass-sensitivities",
    ]);
    assert_eq!(out.status.code(), Some(2));
}
