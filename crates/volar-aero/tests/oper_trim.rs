//! T934, T935: OPER's `C1` and `C2` menus (`TRMSET`) in `oper_session`
//! (`tests/data/opertrim`, see its README): every value command with its
//! argument, asked, refused and asked again, for all cases, the commands
//! each menu refuses, run-case selection, `+`, `-`, `N`, replayed byte for
//! byte from OPER's entry to the blank line that leaves it, and the run
//! cases afterwards equal to AVL's `L` listing.

use volar_aero::oper::{OperContext, oper_session};
use volar_aero::trimmenu::{TrimKind, trim_listing};
use volar_io::case::{RunFile, load};
use volar_io::run::mass::MassValues;
use volar_io::run::tables::UnitNames;
use volar_io::run::write::write_run;
use volar_testdata::{runs_dir, workspace_root};

#[test]
fn supra_trim_menus() {
    let dir = workspace_root().join("tests/data/opertrim");
    let keys = std::fs::read_to_string(dir.join("supra-trim.keys")).unwrap();
    let log = std::fs::read(dir.join("supra-trim.log")).unwrap();
    let case = load(&runs_dir().join("supra.avl")).unwrap();
    let RunFile::Read { mut tables, report } = case.run.clone() else {
        panic!("supra has a .run file");
    };
    let units = UnitNames::from_mass(case.mass.as_ref().unwrap());
    let mass = MassValues::from_file(case.mass.as_ref());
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
            files: None,
            mass: Some(&mass),
            options: None,
            references: None,
            solver: None,
        };
        oper_session(&mut cx, lines.by_ref())
    };
    assert_eq!(end, Ok(()));
    assert_eq!(lines.collect::<Vec<_>>(), ["quit"]);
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
    assert_eq!((irun, irune, tables.nrun), (3, 0, 5));
    // The text holds the session's own `L` listing; it equals RUNSAV of
    // the tables as they ended.
    let controls = case.avl.control_name_bytes();
    let listing = write_run(&tables, &controls, &units, report.latin1);
    assert!(
        text.windows(listing.len()).any(|w| w == listing.as_slice()),
        "the final run cases differ from AVL's L listing"
    );
    let text = String::from_utf8(text).unwrap();
    for msg in [
        "(level or banked horizontal flight)",
        "(steady pitch rate - looping flight)",
        " Turn radius not specifiable for this trim case\n",
        " Load factor not specifiable for this trim case\n",
        " Bank angle not used for this trim case\n",
        "     * Must have  -90 < bank < +90\n",
        "     * Must have  CL > 0\n",
        "      * Unrecognized parameter\n",
        "\n * Selected new run case is not defined\n",
        "     .. setting new load factor for run case  5\n",
        "     .. setting new x_cg for run case  1\n",
    ] {
        assert!(text.contains(msg), "{msg}");
    }
}

#[test]
fn listing_units_and_titles() {
    let p = [0.0; volar_io::run::tables::IPTOT];
    let units = UnitNames {
        velocity: "   ".into(),
        ..UnitNames::default()
    };
    let text = trim_listing(TrimKind::Looping, 2, 7, Some(&"t".repeat(50)), &p, &units);
    let first = text.lines().nth(1).unwrap();
    assert_eq!(
        first,
        format!("     Setup of trimmed run case 2/7:  {}", "t".repeat(40))
    );
    // Blank unit names print as one blank; the CG is in Lunit.
    assert!(
        text.contains("      V  velocity  =  0.000       \n"),
        "{text}"
    );
    assert!(
        text.contains("      X  X_cg      =  0.000      Lunit\n"),
        "{text}"
    );
    assert_eq!(text.lines().count(), 1 + 3 + 10);
    // An empty title is blanks, one that nothing set AVL's NUL bytes (T3220).
    for (title, printed) in [(Some(""), " "), (None, "\0")] {
        let level = trim_listing(TrimKind::Level, 1, 1, title, &p, &units);
        assert_eq!(level.lines().count(), 1 + 3 + 11);
        assert!(level.contains(&format!("run case 1/1:  {}\n", printed.repeat(40))));
    }
}
