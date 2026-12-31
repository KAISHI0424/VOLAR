//! T2200: `volar_cli::modes_json` gives `volar modes --json`'s case objects
//! bit for bit, so a library caller (the Python module) gets the CLI's
//! JSON.

use assert_cmd::Command;
use volar_cli::modes_json::{CaseOptions, file_cases_json};
use volar_dyn::hq::{AircraftClass, Category};
use volar_testdata::runs_dir;

fn cli_case(path: &str, case: usize, extra: &[&str]) -> serde_json::Value {
    let k = case.to_string();
    let mut args = vec!["modes", path, "--json", "-q", "--case", &k];
    args.extend_from_slice(extra);
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(&args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    v["cases"][0].clone()
}

#[test]
fn cases_equal_the_cli() {
    let plain = CaseOptions::default();
    let all = CaseOptions {
        eispack: false,
        conditions: true,
        levels: Some((Category::A, AircraftClass::I)),
        mass_sensitivities: true,
        cg_margin: true,
        margins: Some((1.0, 0.0)),
        shapes: true,
        closed_forms: true,
    };
    let rg = CaseOptions {
        eispack: true,
        ..CaseOptions::default()
    };
    for (sample, cases) in [("plane", vec![1]), ("bd", vec![1, 2]), ("b737", vec![1])] {
        let path = runs_dir().join(format!("{sample}.avl"));
        let p = path.to_str().unwrap();
        for (o, extra) in [
            (plain, &[][..]),
            (
                all,
                &[
                    "--conditions",
                    "--levels",
                    "A,I",
                    "--mass-sensitivities",
                    "--cg-margin",
                    "--margins",
                    "1,0",
                    "--shapes",
                    "--closed-forms",
                ][..],
            ),
            (rg, &["--order", "eispack"][..]),
        ] {
            let got = file_cases_json(&path, &cases, &o).unwrap();
            assert_eq!(got.len(), cases.len());
            for (g, &k) in got.iter().zip(&cases) {
                let want = cli_case(p, k, extra);
                assert_eq!(g.as_ref().unwrap(), &want, "{sample} case {k} {extra:?}");
            }
        }
    }
}

#[test]
fn a_missing_file_is_refused() {
    let e =
        file_cases_json(&runs_dir().join("gone.avl"), &[1], &CaseOptions::default()).unwrap_err();
    assert!(e.starts_with("can't read "), "{e}");
}

/// T2239: a case past the run file's is refused with `volar modes`' own
/// message, and case 0 with the reason; nothing is trimmed.
#[test]
fn cases_out_of_range_are_refused() {
    let path = runs_dir().join("plane.avl");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args([
            "modes",
            path.to_str().unwrap(),
            "--json",
            "-q",
            "--case",
            "9",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let cli = String::from_utf8(out.stderr).unwrap();
    let e = file_cases_json(&path, &[9], &CaseOptions::default()).unwrap_err();
    assert_eq!(format!("volar modes: {e}\n"), cli);
    let e = file_cases_json(&path, &[1, 0], &CaseOptions::default()).unwrap_err();
    assert_eq!(
        e,
        "\"0\" is not a run case number: must be a whole number from 1 up"
    );
}

/// T2244: docs/dynamics.md names the library functions and the Python
/// function, each of which exists.
#[test]
fn the_dynamics_page_names_them() {
    let page = volar_testdata::doc_text("docs/dynamics.md");
    let lib = std::fs::read_to_string(
        volar_testdata::workspace_root().join("crates/volar-cli/src/modes_json.rs"),
    )
    .unwrap();
    for f in ["case_json", "file_cases_json"] {
        assert!(
            page.contains(&format!("`volar_cli::modes_json::{f}`")),
            "{f}"
        );
        assert!(lib.contains(&format!("pub fn {f}(")), "{f}");
    }
    let py =
        std::fs::read_to_string(volar_testdata::workspace_root().join("python/volar-py/volar.pyi"))
            .unwrap();
    assert!(page.contains("`volar.modes(path,"));
    assert!(py.contains("def modes("));
}
