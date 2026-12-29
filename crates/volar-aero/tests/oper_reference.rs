//! T973: the OPER part of every reference session
//! (`reference/outputs/<sample>/keys.txt`: `MRF`, each run case, `X`,
//! `FT` and `ST` to files) replayed through `oper_session`: the screen
//! text equals `avl.log`'s OPER part and every file equals AVL's, apart
//! from round-off numbers (full-precision numbers to 1e-10 relative,
//! `common::SESSION_REPLAY_REL`, approved by Kaishi on 2026-12-11).

mod common;

use std::path::PathBuf;

use volar_aero::oper::{OperContext, RunFiles, oper_session};
use volar_aero::operx::OperSolver;
use volar_aero::options::OperOptions;
use volar_io::case::RunFile;
use volar_io::run::mass::MassValues;
use volar_io::run::tables::UnitNames;
use volar_testdata::workspace_root;

fn outputs() -> PathBuf {
    workspace_root().join("reference/outputs")
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-oper-ref-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Replays one sample's session; returns (files compared, numbers that
/// differ by round-off).
fn replay(sample: &str) -> (usize, usize) {
    let dir = outputs().join(sample);
    let keys = std::fs::read_to_string(dir.join("keys.txt")).unwrap();
    // gfortran's note on stderr lands inside the buffered screen text.
    let log: Vec<u8> = String::from_utf8_lossy(&std::fs::read(dir.join("avl.log")).unwrap())
        .split_inclusive('\n')
        .filter(|l| !l.starts_with("Note: The following floating-point exceptions"))
        .collect::<String>()
        .into_bytes();
    let (case, mesh) = common::load_case(sample);
    let path = volar_testdata::runs_dir().join(format!("{sample}.avl"));
    let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
    let mut tables = match case.run.clone() {
        RunFile::Read { tables, .. } if tables.nrun > 0 => tables,
        _ => common::runini_tables(&case.avl, mesh.n_controls),
    };
    let units = case
        .mass
        .as_ref()
        .map_or_else(UnitNames::default, UnitNames::from_mass);
    let mass = MassValues::from_file(case.mass.as_ref());
    let mut options = OperOptions::new(&case.avl);
    let out = scratch(sample);
    let mut files = RunFiles {
        misread: Vec::new(),
        dir: out.clone(),
        default_name: format!("{sample}.run"),
    };
    let (mut irun, mut irune) = (1, 0);
    let mut solver = OperSolver::new(case.clone(), mesh);
    let mut lines = keys.lines();
    assert_eq!(lines.next(), Some("oper"), "{sample}");
    let (text, end) = {
        let mut cx = OperContext {
            file: &case.avl,
            tables: &mut tables,
            irun: &mut irun,
            irune: &mut irune,
            units: &units,
            latin1,
            files: Some(&mut files),
            mass: Some(&mass),
            options: Some(&mut options),
            references: None,
            solver: Some(&mut solver),
        };
        oper_session(&mut cx, lines.by_ref())
    };
    assert_eq!(end, Ok(()), "{sample}");
    let mut noise = common::compare_replay(&log, &text);
    let mut n = 0;
    for entry in std::fs::read_dir(&out).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let ours = std::fs::read(out.join(&name)).unwrap();
        let avl = std::fs::read(dir.join(&name)).unwrap_or_else(|_| panic!("{sample}: {name}"));
        noise += common::compare_file_rel(&avl, &ours, common::SESSION_REPLAY_REL);
        n += 1;
    }
    let expected = keys
        .lines()
        .filter(|l| l.starts_with("ft ") || l.starts_with("st "))
        .count();
    assert_eq!(n, expected, "{sample}");
    std::fs::remove_dir_all(&out).unwrap();
    (n, noise)
}

#[test]
fn every_reference_session() {
    let mut samples: Vec<String> = std::fs::read_dir(outputs())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|s| outputs().join(s).join("keys.txt").is_file())
        .collect();
    samples.sort();
    let mut failed = Vec::new();
    let mut total = (0, 0);
    for s in &samples {
        match std::panic::catch_unwind(|| replay(s)) {
            Ok((n, noise)) => total = (total.0 + n, total.1 + noise),
            Err(_) => failed.push(s.clone()),
        }
    }
    eprintln!(
        "{} samples, {} files, {} round-off numbers",
        samples.len(),
        total.0,
        total.1
    );
    assert!(failed.is_empty(), "failed: {failed:?}");
}
