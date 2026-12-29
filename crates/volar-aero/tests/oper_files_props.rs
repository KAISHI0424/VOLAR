//! T936: `oper_session` on random sequences that mix the run-case
//! commands with the variable commands (`A`..`Y`, `D<n>`: key and value on
//! the line, asked values, the constraint menu, bad numbers) and `S`/`F`
//! in a scratch folder: it never panics, a session that ends with its
//! blank line returns `Ok`, `NRUN` stays within 1 to `NRMAX` and `IRUN`
//! within 1 to `NRUN`, and saving the run cases, fetching the file again
//! and saving once more gives the same file.

use std::path::PathBuf;
use std::sync::OnceLock;

use proptest::prelude::*;
use volar_aero::oper::{OperContext, RunFiles, oper_session};
use volar_io::case::{Case, RunFile, load};
use volar_io::run::lines::NRMAX;
use volar_io::run::tables::UnitNames;
use volar_testdata::runs_dir;

fn sample(name: &str) -> &'static Case {
    static SUPRA: OnceLock<Case> = OnceLock::new();
    static PLANE: OnceLock<Case> = OnceLock::new();
    let cell = if name == "supra" { &SUPRA } else { &PLANE };
    cell.get_or_init(|| load(&runs_dir().join(format!("{name}.avl"))).unwrap())
}

/// One command with the answers it asks for. `fixed.run` always exists
/// (overwrite asked), `new.run` never does before the session saves it.
fn command() -> impl Strategy<Value = Vec<&'static str>> {
    prop::sample::select(vec![
        vec!["1"],
        vec!["3"],
        vec!["+"],
        vec!["-"],
        vec!["n a name"],
        vec!["a a 3"],
        vec!["a c 0.4"],
        vec!["b b 1"],
        vec!["r rm 0"],
        vec!["p pm 0.01"],
        vec!["y ym 0"],
        vec!["d1 pm 0"],
        vec!["d2 rm 0.1"],
        vec!["d 3 pm", ""],
        vec!["a", "c 0.5"],
        vec!["a", "zz", ""],
        vec!["b b", "2"],
        vec!["b b", "abc", "-1"],
        vec!["r rm", ""],
        vec!["s", "fixed.run", "y"],
        vec!["s", "fixed.run", "n"],
        vec!["s", "fixed.run", ""],
        vec!["f", "fixed.run"],
        vec!["f", "missing.run"],
        vec!["s", "new.run"],
        vec!["f", ""],
    ])
}

/// A fresh folder for one generated session.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-oper-props-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn check(name: &str, commands: &[Vec<&str>]) -> Result<(), TestCaseError> {
    let case = sample(name);
    let RunFile::Read { tables, report } = &case.run else {
        panic!("{name} has a .run file");
    };
    let mut tables = tables.clone();
    let units = case
        .mass
        .as_ref()
        .map_or_else(UnitNames::default, UnitNames::from_mass);
    let controls = case.avl.control_name_bytes();
    let dir = scratch(name);
    std::fs::write(
        dir.join("fixed.run"),
        volar_io::run::write::write_run(&tables, &controls, &units, report.latin1),
    )
    .unwrap();
    let mut input: Vec<&str> = Vec::new();
    let mut seen_new = false;
    for c in commands {
        if c[..] == ["s", "new.run"] {
            input.extend(c);
            // After the first save the file exists: answer the question.
            if seen_new {
                input.push("y");
            }
            seen_new = true;
        } else {
            input.extend(c);
        }
    }
    input.extend(["s", "round.run", "f", "round.run", "s", "again.run", ""]);
    let mut files = RunFiles {
        misread: Vec::new(),
        dir: dir.clone(),
        default_name: format!("{name}.run"),
    };
    let (mut irun, mut irune) = (1, 0);
    let (text, end) = {
        let mut cx = OperContext {
            file: &case.avl,
            tables: &mut tables,
            irun: &mut irun,
            irune: &mut irune,
            units: &units,
            latin1: report.latin1,
            files: Some(&mut files),
            mass: None,
            options: None,
            references: None,
            solver: None,
        };
        oper_session(&mut cx, input.iter().copied())
    };
    prop_assert_eq!(
        end,
        Ok(()),
        "{}",
        String::from_utf8_lossy(&text[text.len().saturating_sub(1500)..])
    );
    prop_assert!((1..=NRMAX as usize).contains(&tables.nrun));
    prop_assert!((1..=tables.nrun).contains(&irun));
    let round = std::fs::read(dir.join("round.run")).unwrap();
    let again = std::fs::read(dir.join("again.run")).unwrap();
    prop_assert!(round == again, "save, fetch, save changed the file");
    prop_assert_eq!(files.default_name.as_str(), "again.run");
    std::fs::remove_dir_all(&dir).unwrap();
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn random_sessions_on_supra(commands in prop::collection::vec(command(), 0..16)) {
        check("supra", &commands)?;
    }

    #[test]
    fn random_sessions_on_plane(commands in prop::collection::vec(command(), 0..16)) {
        check("plane", &commands)?;
    }
}
