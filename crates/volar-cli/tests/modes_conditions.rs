//! T1191: `volar modes --conditions` adds each mode's eigenvalue condition
//! number (`volar_dyn::eigen::condition_numbers`) to `--table` (a column)
//! and `--json` (a `condition` field).
//!
//! - plane and b737: the table equals `mode_summary_with_conditions` of the
//!   library's modes and condition numbers, byte for byte; the JSON values
//!   are the library's numbers exactly, mode by mode.
//! - Without the flag the table has no column and the JSON no field.
//! - T1887: `--conditions` alone (no `--table`, no `--json`) is refused.
//! - Every condition number is finite and at least 1 (the left and right
//!   vectors are normalised, so |l|·|r| / |l·r| >= 1).

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::dynamics::{CaseSystem, Loaded, Outcome, session_systems};
use volar_dyn::eigen::{Mode, condition_numbers, eigenmodes};
use volar_dyn::listing::mode_summary_with_conditions;
use volar_dyn::names::mode_infos;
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

/// Case 1's modes in the text order and their condition numbers.
fn library(path: &Path) -> (CaseSystem, Vec<Mode>, Vec<f64>) {
    let cs = case_system(path, 1);
    let vee = cs.inputs.parval[ip::VEE];
    let mut modes = eigenmodes(&cs.system.a, vee, cs.inputs.bref, cs.inputs.unitl).unwrap();
    modes.sort_by(|a, b| {
        a.value
            .re
            .total_cmp(&b.value.re)
            .then(b.value.im.total_cmp(&a.value.im))
    });
    let kappas = condition_numbers(&cs.system.a, &modes).unwrap();
    (cs, modes, kappas)
}

#[test]
fn table_and_json_carry_the_librarys_condition_numbers() {
    for name in ["plane", "b737"] {
        let path = sample(&format!("{name}.avl"));
        let p = path.to_str().unwrap();
        let (cs, modes, kappas) = library(&path);
        assert_eq!(kappas.len(), modes.len(), "{name}");
        for k in &kappas {
            assert!(k.is_finite() && *k >= 1.0 - 1e-12, "{name}: {k}");
        }
        let vee = cs.inputs.parval[ip::VEE];
        let infos = mode_infos(&modes, vee);

        let out = volar(&["modes", p, "--table", "--conditions", "--case", "1"]);
        assert_eq!(out.status.code(), Some(0), "{name}");
        let got = String::from_utf8(out.stdout).unwrap();
        let want = mode_summary_with_conditions(1, "-unnamed-", &modes, &infos, &kappas);
        assert_eq!(got, want, "{name}");
        assert!(got.lines().nth(1).unwrap().ends_with("condition"), "{got}");

        let out = volar(&["modes", p, "--table", "--case", "1"]);
        let plain = String::from_utf8(out.stdout).unwrap();
        assert!(!plain.contains("condition"), "{plain}");

        let out = volar(&["modes", p, "--json", "--conditions", "--case", "1"]);
        assert_eq!(out.status.code(), Some(0), "{name}");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let js = v["cases"][0]["modes"].as_array().unwrap();
        assert_eq!(js.len(), modes.len(), "{name}");
        for ((m, mode), k) in js.iter().zip(&modes).zip(&kappas) {
            assert_eq!(m["re"].as_f64().unwrap(), mode.value.re, "{name}");
            assert_eq!(m["im"].as_f64().unwrap(), mode.value.im, "{name}");
            assert_eq!(m["condition"].as_f64().unwrap(), *k, "{name}");
        }

        let out = volar(&["modes", p, "--json", "--case", "1"]);
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        for m in v["cases"][0]["modes"].as_array().unwrap() {
            assert!(m.get("condition").is_none(), "{name}");
        }
    }
}

/// T1887: `--conditions` needs `--table` or `--json` (it would change
/// nothing in the text listing).
#[test]
fn conditions_needs_table_or_json() {
    let path = sample("plane.avl");
    let out = volar(&["modes", path.to_str().unwrap(), "--conditions"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.contains("the following required arguments were not provided")
            && err.contains("<--json|--table>"),
        "{err}"
    );
}
