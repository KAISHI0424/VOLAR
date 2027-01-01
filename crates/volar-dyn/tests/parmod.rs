//! T893/T894: MODE's `M` menu (`PARMOD`) replayed on recorded AVL 3.52
//! sessions (`tests/data/parmod`, see its README): VOLAR's text equals
//! AVL's byte for byte from the first parameter list to the prompt that
//! got the blank line, and MODE's run-case table printed right after it
//! (`run_list`) equals AVL's, so every value the commands set is checked.

use volar_dyn::listing::run_list;
use volar_dyn::parmod::{ParmodState, ParmodStop, parameter_listing, parmod};
use volar_io::case::{RunFile, load};
use volar_io::run::read::RunTables;
use volar_io::run::tables::{Parameter, UnitNames};
use volar_io::userio::askc_split;
use volar_testdata::{runs_dir, workspace_root};

fn sample(name: &str) -> (RunTables, UnitNames) {
    let case = load(&runs_dir().join(format!("{name}.avl"))).unwrap();
    let RunFile::Read { tables, .. } = case.run else {
        panic!("{name} has a .run file");
    };
    let units = case
        .mass
        .as_ref()
        .map_or_else(UnitNames::default, UnitNames::from_mass);
    (tables, units)
}

/// The lines MODE's `M` read: those after `mode` and `m`, up to and with
/// the blank line that ends it.
fn parmod_input(keys: &str) -> Vec<&str> {
    let lines: Vec<&str> = keys.lines().collect();
    assert_eq!(&lines[..2], ["mode", "m"]);
    let end = lines[2..].iter().position(|l| l.is_empty()).unwrap();
    lines[2..2 + end + 1].to_vec()
}

fn replay(scenario: &str, name: &str) -> usize {
    let dir = workspace_root().join("tests/data/parmod");
    let keys = std::fs::read_to_string(dir.join(format!("{scenario}.keys"))).unwrap();
    let log = std::fs::read_to_string(dir.join(format!("{scenario}.log"))).unwrap();
    let (mut tables, units) = sample(name);
    let (mut irun, mut irune) = (1, 0);
    let input = parmod_input(&keys);
    let (text, end) = {
        let mut st = ParmodState {
            tables: &mut tables,
            irun: &mut irun,
            irune: &mut irune,
        };
        parmod(&mut st, &units, irune_start(), input.iter().copied())
    };
    assert_eq!(end, Ok(()), "{scenario}");
    let start = log.find("\n     Parameters of run case").unwrap();
    let got = &log[start..(start + text.len()).min(log.len())];
    if got != text {
        let k = got
            .bytes()
            .zip(text.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or(got.len().min(text.len()));
        panic!(
            "{scenario}: differs at byte {k}:\nAVL:  {:?}\nVOLAR: {:?}",
            &got[k.saturating_sub(200)..(k + 80).min(got.len())],
            &text[k.saturating_sub(200)..(k + 80).min(text.len())]
        );
    }
    // MODE's table after the return.
    let rest = &log[start + text.len()..];
    let head = "\n  Run-case parameters for eigenmode analyses ... \n";
    assert!(
        rest.starts_with(head),
        "{scenario}: {:?}",
        &rest[..80.min(rest.len())]
    );
    let table = run_list(&tables.parval[..tables.nrun], &units, irune);
    assert!(
        rest[head.len()..].starts_with(&table),
        "{scenario}:\nAVL:\n{}\nVOLAR:\n{table}",
        &rest[head.len()..(head.len() + table.len()).min(rest.len())]
    );
    text.matches("Parameters of run case").count()
}

/// MODE calls `PARMOD(IRUNE)` with `IRUNE = 0` at start-up.
fn irune_start() -> usize {
    0
}

#[test]
fn listings_of_three_samples() {
    for name in ["plane", "supra", "b737"] {
        assert_eq!(replay(&format!("{name}-listing"), name), 1, "{name}");
    }
}

#[test]
fn every_command_on_plane() {
    assert_eq!(replay("plane-commands", "plane"), 33);
}

#[test]
fn run_case_commands_on_supra() {
    assert_eq!(replay("supra-commands", "supra"), 16);
}

#[test]
fn askc_splits_like_avl() {
    let s = |l: &str| askc_split(l);
    assert_eq!(s("v 70"), ("V   ".into(), "70".into()));
    assert_eq!(s("v70"), ("V   ".into(), "70".into()));
    assert_eq!(s("  ixxixx 2"), ("IXXI".into(), "2".into()));
    assert_eq!(s("+"), ("+   ".into(), "+".into()));
    assert_eq!(s("-95"), ("-95 ".into(), "-95".into()));
    assert_eq!(s("2"), ("2   ".into(), "2".into()));
    assert_eq!(s(""), ("    ".into(), String::new()));
    assert_eq!(s("n other name"), ("N   ".into(), "other name".into()));
    assert_eq!(s("mn.5"), ("MN  ".into(), ".5".into()));
    let long = "x".repeat(130);
    // 128 characters are read; no blank: the first four are the command
    // and the argument is cut to CARG's 80.
    assert_eq!(s(&long), ("XXXX".into(), "x".repeat(80)));
}

#[test]
fn listing_prints_blank_units_and_titles() {
    let mut pv = [0.0; volar_io::run::tables::IPTOT];
    pv[Parameter::Mass as usize] = 1.5;
    pv[Parameter::Izx as usize] = -0.002659;
    let blank = UnitNames {
        length: String::new(),
        mass: String::new(),
        velocity: String::new(),
        density: String::new(),
        acceleration: String::new(),
        inertia: String::new(),
        latin1: false,
    };
    let text = parameter_listing(3, 12, Some(""), &pv, &blank);
    // AVL's own default names (no mass file).
    let named = parameter_listing(3, 12, None, &pv, &UnitNames::default());
    assert!(
        named.contains("      V  velocity  =  0.000      Lunit/Tunit\n"),
        "{named}"
    );
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "");
    assert_eq!(
        lines[1],
        format!("     Parameters of run case 3/12:  {}", " ".repeat(40))
    );
    // A title that nothing set is AVL's NUL bytes (T3220,
    // tests/data/casecmd/plane-unset.log shows OPER's).
    assert_eq!(
        named.lines().nth(1).unwrap(),
        format!("     Parameters of run case 3/12:  {}", "\0".repeat(40))
    );
    assert_eq!(lines[5], "      V  velocity  =  0.000       ");
    assert_eq!(lines[8], "      M  mass      =  1.500       ");
    assert_eq!(lines[14], "      IZX Izx      = -.2659E-02   ");
    assert_eq!(lines.len(), 23);
}

#[test]
fn mach_out_of_range_on_the_line_stops() {
    let (mut tables, units) = sample("plane");
    let (mut irun, mut irune) = (1, 0);
    let mut st = ParmodState {
        tables: &mut tables,
        irun: &mut irun,
        irune: &mut irune,
    };
    let (text, end) = parmod(&mut st, &units, 0, ["mn 1.2", ""]);
    assert_eq!(end, Err(ParmodStop::MachLoop));
    assert!(
        text.ends_with("c>       * Must have 0 < Mach < 0.999\n"),
        "{text}"
    );
    // Asked for, a bad Mach asks again.
    let (text, end) = parmod(&mut st, &units, 0, ["mn", "1.2", "0.5", ""]);
    assert_eq!(end, Ok(()));
    assert!(text.contains("      Enter Mach number   r>       * Must have 0 < Mach < 0.999\n\n      Enter Mach number   r>  "), "{text}");
    assert_eq!(st.tables.parval[0][Parameter::Mach as usize], 0.5);
    // The input ends while AVL waits.
    let (_, end) = parmod(&mut st, &units, 0, ["v"]);
    assert_eq!(end, Err(ParmodStop::InputEnded));
}
