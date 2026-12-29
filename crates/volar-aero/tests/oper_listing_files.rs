//! T963: OPER's listing commands written to files in `oper_session`
//! (`tests/data/operlistfile`, see its README): `FT` to a new file, `FT`
//! appended, `HM` overwriting, `FN` cancelled twice ("* Data not
//! written"), `FS` to a file named at the prompt, `FT` into a missing
//! folder ("* Filename error *"). AVL's text and files apart from
//! round-off numbers.

mod common;

use std::path::PathBuf;

use volar_aero::oper::{OperContext, OperStop, RunFiles, oper_session};
use volar_aero::operx::OperSolver;
use volar_io::case::RunFile;
use volar_io::run::mass::MassValues;
use volar_io::run::tables::UnitNames;
use volar_testdata::workspace_root;

fn data(name: &str) -> Vec<u8> {
    std::fs::read(workspace_root().join("tests/data/operlistfile").join(name)).unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("volar-oper-lf-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Replays `keys` (after its `oper` line) on plane with files in `dir`.
fn replay(keys: &str, dir: PathBuf) -> (Vec<u8>, Result<(), OperStop>, Vec<String>) {
    let (case, mesh) = common::load_case("plane");
    let RunFile::Read { mut tables, .. } = case.run.clone() else {
        panic!("plane has a .run file");
    };
    let units = case
        .mass
        .as_ref()
        .map_or_else(UnitNames::default, UnitNames::from_mass);
    let mass = MassValues::from_file(case.mass.as_ref());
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
            options: None,
            references: None,
            solver: Some(&mut solver),
        };
        oper_session(&mut cx, lines.by_ref())
    };
    (text, end, lines.map(str::to_string).collect())
}

#[test]
fn plane_listing_files() {
    let keys = String::from_utf8(data("plane-file.keys")).unwrap();
    let dir = scratch("plane");
    let (text, end, rest) = replay(&keys, dir.clone());
    assert_eq!(end, Ok(()));
    assert_eq!(rest, ["quit"]);
    let noise = common::compare_replay(&data("plane-file.log"), &text);
    let text = String::from_utf8(text).unwrap();
    assert_eq!(
        text.matches("\n File exists.  Append/Overwrite/Cancel  (A/O/C)?  C\n")
            .count(),
        4
    );
    assert_eq!(text.matches(" * Data not written\n").count(), 2);
    assert_eq!(text.matches("c>   * Filename error *\n").count(), 1);
    // FT appended to FT, then overwritten by HM; FS asked at the prompt.
    let n1 = common::compare_file(
        &data("hm-overwritten.txt"),
        &std::fs::read(dir.join("out1.txt")).unwrap(),
    );
    let n2 = common::compare_file(
        &data("fs.txt"),
        &std::fs::read(dir.join("out2.txt")).unwrap(),
    );
    eprintln!("{noise} + {n1} + {n2} round-off numbers differ");
    assert!(!dir.join("nodir").exists());
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["out1.txt", "out2.txt"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Appending adds the listing after the file's old bytes; overwriting
/// replaces them; any answer but A or O leaves the file alone.
#[test]
fn append_overwrite_cancel_bytes() {
    let dir = scratch("answers");
    let old = b"old line\n";
    let (screen, ..) = replay("oper\nx\nhm\n\n\nquit\n", scratch("screen"));
    let screen = String::from_utf8(screen).unwrap();
    let start = screen.rfind("s>  ").unwrap() + 4;
    let end = start + screen[start..].find("\n\n Operation").unwrap() + 1;
    let hm = &screen[start..end];
    assert!(hm.starts_with(" ----") && hm.contains("Control Hinge Moments"));
    for (answer, expect) in [
        ("a", [&old[..], hm.as_bytes()].concat()),
        ("A rest", [&old[..], hm.as_bytes()].concat()),
        ("o", hm.as_bytes().to_vec()),
        ("Overwrite", hm.as_bytes().to_vec()),
        ("c", old.to_vec()),
        ("", old.to_vec()),
        (" a", old.to_vec()),
        ("y", old.to_vec()),
    ] {
        std::fs::write(dir.join("f.txt"), old).unwrap();
        let keys = format!("oper\nx\nhm f.txt\n{answer}\n\nquit\n");
        let (text, end, _) = replay(&keys, dir.clone());
        assert_eq!(end, Ok(()), "{answer:?}");
        assert_eq!(
            std::fs::read(dir.join("f.txt")).unwrap(),
            expect,
            "{answer:?}"
        );
        let text = String::from_utf8(text).unwrap();
        assert_eq!(
            text.contains(" * Data not written\n"),
            expect == old,
            "{answer:?}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
