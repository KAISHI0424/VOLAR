//! T931: OPER's `S` and `F` commands (`tests/data/operfile`, see its
//! README): saving to a new file, to an existing one answered `n`, `y` and
//! blank, fetching a good file over more run cases, a missing file, a file
//! with unknown names and one with a read error, replayed with
//! `oper_session` byte for byte, and the saved files equal to AVL's.

use std::path::PathBuf;

use volar_aero::oper::{OperContext, OperStop, RunFiles, oper_session};
use volar_io::case::{RunFile, load};
use volar_io::run::tables::UnitNames;
use volar_testdata::{runs_dir, workspace_root};

/// A fresh folder holding the files the session starts with.
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-oper-files-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/operfile");
    std::fs::copy(runs_dir().join("supra.run"), dir.join("supra.run")).unwrap();
    for f in ["bad.run", "warn.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    dir
}

#[test]
fn supra_save_and_fetch() {
    let data = workspace_root().join("tests/data/operfile");
    let keys = std::fs::read_to_string(data.join("supra-file.keys")).unwrap();
    let log = std::fs::read(data.join("supra-file.log")).unwrap();
    let case = load(&runs_dir().join("supra.avl")).unwrap();
    let RunFile::Read { mut tables, report } = case.run.clone() else {
        panic!("supra has a .run file");
    };
    let units = UnitNames::from_mass(case.mass.as_ref().unwrap());
    let dir = scratch("supra");
    let mut files = RunFiles {
        misread: Vec::new(),
        dir: dir.clone(),
        default_name: "supra.run".into(),
    };
    let mut lines = keys.lines();
    assert_eq!(lines.next(), Some("oper"));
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
        oper_session(&mut cx, lines.by_ref())
    };
    assert_eq!(end, Ok(()));
    assert_eq!(lines.collect::<Vec<_>>(), ["", "quit"]);
    let mark = b" AVL   c>  ";
    let start = log.windows(mark.len()).position(|w| w == mark).unwrap() + mark.len();
    let got = &log[start..(start + text.len()).min(log.len())];
    if got != text.as_slice() {
        let k = got
            .iter()
            .zip(&text)
            .position(|(a, b)| a != b)
            .unwrap_or(got.len().min(text.len()));
        panic!(
            "differs at byte {k}:\nAVL:  {:?}\nVOLAR: {:?}",
            String::from_utf8_lossy(&got[k.saturating_sub(300)..(k + 80).min(got.len())]),
            String::from_utf8_lossy(&text[k.saturating_sub(300)..(k + 80).min(text.len())])
        );
    }
    assert!(log[start + text.len()..].starts_with(b"\n AVL   c>  "));
    // The last fetch (new1.run, five cases) left case 2 of 5.
    assert_eq!((irun, tables.nrun), (2, 5));
    assert_eq!(files.default_name, "new1.run");
    for f in ["new1", "new2"] {
        assert_eq!(
            std::fs::read(dir.join(format!("{f}.run"))).unwrap(),
            std::fs::read(data.join(format!("{f}-avl.run"))).unwrap(),
            "{f}.run"
        );
    }
    let text = String::from_utf8(text).unwrap();
    for msg in [
        " File  new1.run  exists.  Overwrite?  Y\n Run cases not saved\n",
        "\n Run case file  missing.run  open error\n",
        " Ignoring unrecognized variable: zzz\n Ignoring unrecognized constraint: qq\n",
        "\n Run case file  bad.run  read error on line   2:alpha -> alpha = abc\n",
        "    6: 0 deg bank                              \n\n",
    ] {
        assert!(text.contains(msg), "{msg}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn edges() {
    let case = load(&runs_dir().join("plane.avl")).unwrap();
    let RunFile::Read { mut tables, .. } = case.run.clone() else {
        panic!("plane has a .run file");
    };
    let units = UnitNames::default();
    let dir = scratch("edges");
    std::fs::write(
        dir.join("crash.run"),
        " Run case  1:  x\n alpha -> alpha =\n",
    )
    .unwrap();
    let mut files = RunFiles {
        misread: Vec::new(),
        dir: dir.clone(),
        default_name: "  plane.run  ".into(),
    };
    let (mut irun, mut irune) = (1, 0);
    let mut cx = OperContext {
        file: &case.avl,
        tables: &mut tables,
        irun: &mut irun,
        irune: &mut irune,
        units: &units,
        latin1: false,
        files: Some(&mut files),
        mass: None,
        options: None,
        references: None,
        solver: None,
    };
    for (input, want, shows) in [
        // The default is printed STRIPped; the input ends at each question.
        (
            &["s"][..],
            Err(OperStop::InputEnded),
            " Enter run case filename: plane.run\n",
        ),
        (
            &["s", "supra.run"][..],
            Err(OperStop::InputEnded),
            " File  supra.run  exists.",
        ),
        (
            &["f", "crash.run"][..],
            Err(OperStop::RunCrash { line: 2 }),
            " Enter run case",
        ),
        // `N` and `n` refuse; anything else (here `x`) overwrites.
        (
            &["s", "", "Nope", ""][..],
            Ok(()),
            " Run cases not saved\n\n .OPER",
        ),
        (
            &["s", "", "x", ""][..],
            Ok(()),
            " Overwrite?  Y\n\n Operation",
        ),
    ] {
        let (text, end) = oper_session(&mut cx, input.iter().copied());
        assert_eq!(end, want, "{input:?}");
        let text = String::from_utf8(text).unwrap();
        assert!(text.contains(shows), "{input:?}: {text}");
    }
    // A folder that does not exist: AVL stops on the failed OPEN.
    cx.files.as_deref_mut().unwrap().dir = dir.join("none");
    let (_, end) = oper_session(&mut cx, ["s", "a.run"]);
    assert!(matches!(end, Err(OperStop::WriteFailed(_))), "{end:?}");
    // Without files, S and F are not handled.
    cx.files = None;
    for c in ["s", "f"] {
        let (_, end) = oper_session(&mut cx, [c]);
        assert_eq!(
            end,
            Err(OperStop::Unsupported(format!("{:<4}", c.to_uppercase())))
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
