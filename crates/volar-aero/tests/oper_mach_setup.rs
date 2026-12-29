//! T976: setup messages across run cases with different Mach numbers
//! (`tests/data/opermach`, see its README): plane with the scenario run
//! file `machs.run` fetched (cases at Mach 0, 0.3, 0), `XX` (all five
//! lines for each case, as `EXEC` resets every setup flag when the Mach
//! number changes), then `X` on case 2 twice (all five, then none). AVL's
//! text apart from round-off numbers.

mod common;

use volar_aero::oper::{OperContext, RunFiles, oper_session};
use volar_aero::operx::{OperSolver, SETUP_MESSAGES};
use volar_aero::options::OperOptions;
use volar_io::case::RunFile;
use volar_io::run::mass::MassValues;
use volar_io::run::tables::UnitNames;
use volar_testdata::workspace_root;

#[test]
fn plane_mach_changes() {
    let data = workspace_root().join("tests/data/opermach");
    let keys = std::fs::read_to_string(data.join("plane-machs.keys")).unwrap();
    let log = std::fs::read(data.join("plane-machs.log")).unwrap();
    let dir = std::env::temp_dir().join(format!("volar-oper-mach-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(data.join("machs.run"), dir.join("machs.run")).unwrap();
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
        dir: dir.clone(),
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
            solver: Some(&mut solver),
        };
        oper_session(&mut cx, lines.by_ref())
    };
    assert_eq!(end, Ok(()));
    assert_eq!(lines.collect::<Vec<_>>(), ["quit"]);
    let noise = common::compare_replay(&log, &text);
    eprintln!("{noise} round-off numbers differ");
    let text = String::from_utf8(text).unwrap();
    assert_eq!(text.matches(SETUP_MESSAGES).count(), 4);
    assert_eq!(text.matches(" iter d(alpha)").count(), 5);
    std::fs::remove_dir_all(&dir).unwrap();
}
