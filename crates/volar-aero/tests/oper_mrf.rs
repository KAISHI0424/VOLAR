//! T967: OPER's `MRF` in `oper_session` (`tests/data/opermrf`, see its
//! README): after `X` and `MRF`, every listing to the screen in
//! machine-readable format (`FSB` stays text), `W` and `FT` to files, then
//! OPER entered again (`USEMRF` reset). AVL's text and files apart from
//! round-off numbers.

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
    std::fs::read(workspace_root().join("tests/data/opermrf").join(name)).unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-oper-mrf-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One OPER entry's text and how it ended.
type Entry = (Vec<u8>, Result<(), OperStop>);

/// Replays `keys` (after its `oper` line) on plane with files in `dir`:
/// the first entry, a second one when the next line is `oper` (empty
/// otherwise), and the lines left.
fn replay(keys: &str, dir: PathBuf) -> (Entry, Entry, Vec<String>) {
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
    let mut session = |lines: &mut std::str::Lines<'_>| {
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
            solver: Some(&mut solver),
        };
        oper_session(&mut cx, lines)
    };
    let (text, end) = session(&mut lines);
    let again = lines.next();
    let (text2, end2) = if again == Some("oper") {
        session(&mut lines)
    } else {
        (Vec::new(), Ok(()))
    };
    (
        (text, end),
        (text2, end2),
        lines.map(str::to_string).collect(),
    )
}

#[test]
fn plane_mrf() {
    let keys = String::from_utf8(data("plane-mrf.keys")).unwrap();
    let log = data("plane-mrf.log");
    let dir = scratch("plane");
    let ((text, end), (text2, end2), rest) = replay(&keys, dir.clone());
    assert_eq!((end, end2), (Ok(()), Ok(())));
    assert_eq!(rest, ["", "quit"]);
    let noise = common::compare_replay(&log, &text);
    // The second entry to OPER, from AVL's second main-menu prompt.
    let mark = b" AVL   c>  ";
    let first = log.windows(mark.len()).position(|w| w == mark).unwrap();
    let second = first
        + 1
        + log[first + 1..]
            .windows(mark.len())
            .position(|w| w == mark)
            .unwrap();
    let noise2 = common::compare_replay(&log[second..], &text2);
    let n1 = common::compare_file(
        &data("out.txt"),
        &std::fs::read(dir.join("out.txt")).unwrap(),
    );
    let n2 = common::compare_file(&data("ft.txt"), &std::fs::read(dir.join("ft.txt")).unwrap());
    eprintln!("{noise} + {noise2} + {n1} + {n2} round-off numbers differ");
    let text = String::from_utf8(text).unwrap();
    assert_eq!(
        text.matches("c>  MRF: all subsequent output in full-precision machine readable format\n")
            .count(),
        1
    );
    // MRFTOT's screen line for FT, ST, SM, SB, W's FT and the file FT;
    // the second entry prints FT as text, after a new X only.
    for id in ["TOT", "DERMATS", "DERMATM", "DERMATB"] {
        let n = text.matches(&format!("mrftot: fileid = {id}\n")).count();
        assert_eq!(n, if id == "TOT" { 3 } else { 1 }, "{id}");
    }
    let text2 = String::from_utf8(text2).unwrap();
    assert!(!text2.contains("mrftot"));
    assert!(text2.contains("c>   * Execute flow calculation first!\n"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `USEMRF` is false again at the next entry to OPER: `FT` after a new
/// `X` prints text.
#[test]
fn mrf_reset_on_entry() {
    let dir = scratch("reset");
    let keys = "oper\nx\nmrf\nft\n\n\noper\nx\nft\n\n\nquit\n";
    let ((text, end), (text2, end2), rest) = replay(keys, dir.clone());
    assert_eq!((end, end2), (Ok(()), Ok(())));
    assert_eq!(rest, ["quit"]);
    let (text, text2) = (
        String::from_utf8(text).unwrap(),
        String::from_utf8(text2).unwrap(),
    );
    assert!(text.contains("s>  mrftot: fileid = TOT\nTOT\nVERSION 1.0\n"));
    assert!(!text2.contains("mrftot"));
    assert!(text2.contains("s>   ---------------------------------------------------------------\n Vortex Lattice Output -- Total Forces"));
    std::fs::remove_dir_all(&dir).unwrap();
}
