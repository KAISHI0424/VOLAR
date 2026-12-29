//! T965: OPER's `W` in `oper_session` (`tests/data/operw`, see its README):
//! `W` before any file ("No action taken."), after `X` to a new file,
//! again appending, after `O`'s `P` turned the surface forces on, and to a
//! second file. AVL's text and files apart from round-off numbers.

mod common;

use std::path::PathBuf;

use volar_aero::oper::{OperContext, OperStop, RunFiles, oper_session};
use volar_aero::operx::OperSolver;
use volar_aero::options::OperOptions;
use volar_io::case::RunFile;
use volar_io::run::mass::MassValues;
use volar_io::run::tables::UnitNames;
use volar_testdata::workspace_root;

fn data(name: &str) -> Vec<u8> {
    std::fs::read(workspace_root().join("tests/data/operw").join(name)).unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("volar-oper-w-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Replays `keys` (after its `oper` line) on plane with files in `dir`.
fn replay(keys: &str, dir: PathBuf, solve: bool) -> (Vec<u8>, Result<(), OperStop>, Vec<String>) {
    let (case, mesh) = common::load_case("plane");
    let RunFile::Read { mut tables, .. } = case.run.clone() else {
        panic!("plane has a .run file");
    };
    let units = case
        .mass
        .as_ref()
        .map_or_else(UnitNames::default, UnitNames::from_mass);
    let mass = MassValues::from_file(case.mass.as_ref());
    let mut options = OperOptions::new(&case.avl);
    let mut files = RunFiles {
        misread: Vec::new(),
        dir,
        default_name: "plane.run".into(),
    };
    let (mut irun, mut irune) = (1, 0);
    let mut solver = OperSolver::new(case.clone(), mesh);
    let mut lines = keys.lines();
    assert_eq!(lines.next(), Some("oper"));
    let (text, end) = {
        let mut cx = OperContext {
            file: &case.avl,
            tables: &mut tables,
            irun: &mut irun,
            irune: &mut irune,
            units: &units,
            latin1: false,
            files: Some(&mut files),
            mass: Some(&mass),
            options: Some(&mut options),
            references: None,
            solver: solve.then_some(&mut solver),
        };
        oper_session(&mut cx, lines.by_ref())
    };
    (text, end, lines.map(str::to_string).collect())
}

#[test]
fn plane_forces_file() {
    let keys = String::from_utf8(data("plane-w.keys")).unwrap();
    let dir = scratch("plane");
    let (text, end, rest) = replay(&keys, dir.clone(), true);
    assert_eq!(end, Ok(()));
    assert_eq!(rest, ["quit"]);
    let noise = common::compare_replay(&data("plane-w.log"), &text);
    let text = String::from_utf8(text).unwrap();
    assert_eq!(text.matches("c>  Enter forces output file: \n").count(), 2);
    assert_eq!(
        text.matches("c>  Enter forces output file: out.txt\n")
            .count(),
        3
    );
    assert_eq!(text.matches(" No action taken.\n").count(), 1);
    let out = std::fs::read(dir.join("out.txt")).unwrap();
    let out2 = std::fs::read(dir.join("out2.txt")).unwrap();
    let n1 = common::compare_file(&data("out.txt"), &out);
    let n2 = common::compare_file(&data("out2.txt"), &out2);
    eprintln!("{noise} + {n1} + {n2} round-off numbers differ");
    // FT, FT, then FT and FN; the second file holds the last FT and FN.
    let out = String::from_utf8(out).unwrap();
    let out2 = String::from_utf8(out2).unwrap();
    assert_eq!(
        out.matches("Vortex Lattice Output -- Total Forces").count(),
        3
    );
    assert_eq!(
        out2.matches("Vortex Lattice Output -- Total Forces")
            .count(),
        1
    );
    assert!(out.ends_with(&out2));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A name rewrites an old file; a blank line appends to the open one; a
/// new OPER entry forgets it ("No action taken."); every print flag off
/// writes nothing but still opens (and empties) the file.
#[test]
fn rewrite_append_and_reentry() {
    let dir = scratch("rewrite");
    std::fs::write(dir.join("f.txt"), "old\n").unwrap();
    let (text, end, rest) = replay(
        "oper\nx\nw\nf.txt\nw\n\n\noper\nw\n\n\nquit\n",
        dir.clone(),
        true,
    );
    assert_eq!(end, Ok(()));
    assert_eq!(rest, ["oper", "w", "", "", "quit"]);
    assert!(
        !String::from_utf8(text)
            .unwrap()
            .contains("No action taken.")
    );
    let f = std::fs::read_to_string(dir.join("f.txt")).unwrap();
    assert!(!f.contains("old"));
    let half = f.len() / 2;
    assert_eq!(f[..half], f[half..]);
    assert!(f.starts_with(" ------"));
    // Re-entry: OPER's state starts again.
    let (text, end, _) = replay("oper\nw\n\n\nquit\n", dir.clone(), true);
    assert_eq!(end, Ok(()));
    assert!(
        String::from_utf8(text)
            .unwrap()
            .contains("output file: \n No action taken.\n")
    );
    // All print flags off.
    let (_, end, _) = replay(
        "oper\nx\no\np f f f f\n\nw\nf.txt\n\nquit\n",
        dir.clone(),
        true,
    );
    assert_eq!(end, Ok(()));
    assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Without a solution (or a solver) W with a file name stops: AVL writes
/// whatever its arrays hold.
#[test]
fn no_solution_stops() {
    let dir = scratch("nosol");
    let (_, end, _) = replay("oper\nw\nf.txt\n\nquit\n", dir.clone(), true);
    assert_eq!(end, Err(OperStop::Unsupported("W   ".into())));
    let (_, end, _) = replay("oper\nw\n\n\nquit\n", dir.clone(), false);
    assert_eq!(end, Err(OperStop::Unsupported("W   ".into())));
    std::fs::remove_dir_all(&dir).unwrap();
}
