//! T116: `volar modes --table` prints each case's modes as a table for
//! people (`volar_dyn::listing::mode_summary`), in the eigenvalue order of
//! the text output.
//!
//! - plane, b737 and supra (every case): the table equals `mode_summary`
//!   of `eigenmodes` and `mode_infos` of the system `session_systems`
//!   builds, byte for byte, with the run case's title.
//! - With glibc's math library each case's rows are, in some order, the
//!   rows of volar-dyn's snapshot `tests/data/mode-summary/<name>.txt` (made
//!   from AVL's own trimmed states): VOLAR's session trim gives AVL's modes
//!   to the printed digits.
//! - `--table` can't go with `--json`; a skipped case is on stderr.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::dynamics::{CaseSystem, Loaded, Outcome, session_systems};
use volar_dyn::eigen::eigenmodes;
use volar_dyn::listing::mode_summary;
use volar_dyn::names::mode_infos;
use volar_dyn::sysmat::ip;
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::{GLIBC_MATH, runs_dir, workspace_root};

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

/// The configuration as `volar response` reads it, built here from the
/// library's own readers.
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
    assert_eq!(out.len(), 1);
    match out.remove(0) {
        (c, Outcome::System(cs)) => {
            assert_eq!(c, case);
            *cs
        }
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

/// The table `volar modes --table` should print for case `k` of `path`.
fn want_table(path: &Path, k: usize, title: &str) -> String {
    let cs = case_system(path, k);
    let vee = cs.inputs.parval[ip::VEE];
    let mut modes = eigenmodes(&cs.system.a, vee, cs.inputs.bref, cs.inputs.unitl).unwrap();
    modes.sort_by(|a, b| {
        a.value
            .re
            .total_cmp(&b.value.re)
            .then(b.value.im.total_cmp(&a.value.im))
    });
    let infos = mode_infos(&modes, vee);
    mode_summary(k, title, &modes, &infos)
}

#[test]
fn tables_equal_the_library_and_avls_modes() {
    let mut rows_checked = 0;
    for (name, titles) in [
        ("plane", vec!["-unnamed-"]),
        ("b737", vec!["-unnamed-"]),
        ("supra", vec!["0 deg bank"; 5]),
    ] {
        let path = sample(&format!("{name}.avl"));
        let out = volar(&["modes", path.to_str().unwrap(), "--table"]);
        assert_eq!(out.status.code(), Some(0), "{name}");
        let got = String::from_utf8(out.stdout).unwrap();
        let want: Vec<String> = titles
            .iter()
            .enumerate()
            .map(|(i, t)| want_table(&path, i + 1, t))
            .collect();
        assert_eq!(got, want.join("\n"), "{name}");
        // AVL's modes (volar-dyn's snapshot from AVL's trimmed states).
        let snap = std::fs::read_to_string(
            workspace_root().join(format!("tests/data/mode-summary/{name}.txt")),
        )
        .unwrap()
        .replace("\r\n", "\n");
        let blocks = |t: &str| -> Vec<Vec<String>> {
            let mut out: Vec<Vec<String>> = Vec::new();
            for l in t.lines().filter(|l| !l.is_empty()) {
                if l.starts_with(" Run case ") {
                    out.push(Vec::new());
                } else {
                    out.last_mut().unwrap().push(l.to_string());
                }
            }
            for b in &mut out {
                b.sort();
            }
            out
        };
        let (ours, avls) = (blocks(&got), blocks(&snap));
        assert_eq!(ours.len(), titles.len(), "{name}");
        assert_eq!(avls.len(), titles.len(), "{name}");
        for (o, a) in ours.iter().zip(&avls) {
            assert_eq!(o.len(), a.len(), "{name}");
            if GLIBC_MATH {
                assert_eq!(o, a, "{name}");
            }
            rows_checked += o.len();
        }
    }
    // plane 8 + 1 header, b737 and supra's five cases alike.
    assert!(rows_checked >= 7 * 9, "{rows_checked}");
}

#[test]
fn table_with_case_and_conflicts() {
    let path = sample("supra.avl");
    let p = path.to_str().unwrap();
    let out = volar(&["modes", p, "--table", "--case", "3"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        want_table(&path, 3, "0 deg bank")
    );
    let out = volar(&["modes", p, "--table", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("the argument '--table' cannot be used with '--json'")
    );
    // --eig still writes AVL's eigenvalue file.
    let dir = std::env::temp_dir().join(format!("volar-modes-table-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let eig = dir.join("eig.txt");
    let out = volar(&["modes", p, "--table", "--eig", eig.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let text = volar(&["modes", p]);
    assert_eq!(std::fs::read(&eig).unwrap(), text.stdout);
    std::fs::remove_dir_all(&dir).unwrap();
}
