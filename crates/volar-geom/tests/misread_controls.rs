//! T3573: a control whose name AVL finds inside another of its names can't be
//! set in a run file. What the reference AVL took each line for is recorded
//! in tests/data/names-in-names.

use proptest::prelude::*;
use volar_geom::input::{MisreadControl, missing_lines};
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_io::run::tables::{Constraint, ICTOT, IVTOT, Variable};
use volar_testdata::workspace_root;

fn model(controls: &[&str]) -> AvlFile {
    let lines: String = (controls.iter())
        .map(|c| format!("CONTROL\n{c} 1 0.7 0 0 0 1\n"))
        .collect();
    let text = format!(
        "t\n0\n0 0 0\n6 1 6\n0 0 0\nSURFACE\nW\n1 1 1 1\nSECTION\n0 0 0 1 0\n{lines}SECTION\n0 1 0 1 0\n"
    );
    parse_avl(&text).unwrap()
}

fn data(name: &str) -> Vec<u8> {
    std::fs::read(
        workspace_root()
            .join("tests/data/names-in-names")
            .join(name),
    )
    .unwrap()
}

/// The table AVL shows of the case: control, constraint, value.
fn avls_table() -> Vec<(String, String, f64)> {
    let log = String::from_utf8_lossy(&data("wing.log")).into_owned();
    // AVL writes 12 zero bytes for the name of no constraint (T059).
    let row = |l: &str| {
        let l = l.strip_prefix("  D")?;
        let (name, rest) = l.split_once("->")?;
        let (held, value) = rest.split_once('=')?;
        let name = name.split_whitespace().nth(1)?.to_string();
        Some((
            name,
            held.trim_matches(['\0', ' ']).to_string(),
            value.trim().parse().unwrap(),
        ))
    };
    log.lines().filter_map(row).collect()
}

/// The names of the control and of the constraint `ic` (from 1).
fn constraint(file: &AvlFile, ic: usize) -> String {
    match ic {
        0 => String::new(),
        _ if ic <= ICTOT => {
            let name = Constraint::ALL[ic - 1].name();
            String::from_utf8_lossy(&name).trim_end().to_string()
        }
        _ => file.control_names()[ic - ICTOT - 1].to_string(),
    }
}

#[test]
fn the_recorded_case_reads_as_avl_reads_it() {
    let file = parse_avl(std::str::from_utf8(&data("wing.avl")).unwrap()).unwrap();
    let names = RunNames::new(&file.control_name_bytes());
    let mut t = RunTables::zeroed(3);
    let report = read_run_bytes(&data("wing.run"), &names, &mut t);
    let table: Vec<(String, String, f64)> = (0..3)
        .map(|n| {
            let ic = t.icon[0][IVTOT + n];
            let value = if ic == 0 { 0.0 } else { t.conval[0][ic - 1] };
            let name = file.control_names()[n].to_string();
            (name, constraint(&file, ic), value)
        })
        .collect();
    let avls = avls_table();
    assert_eq!(table, avls);
    assert_eq!(
        avls,
        [
            ("yawflap", "yawflap", 3.0),
            ("flap", "", 0.0),
            ("roll", "Cl roll mom", 0.01)
        ]
        .map(|(a, b, v)| (a.to_string(), b.to_string(), v))
    );

    // AVL says nothing of it; VOLAR names the two lines.
    assert_eq!(report.messages, Vec::<String>::new());
    let warnings: Vec<String> = report.warnings.iter().map(|w| w.text()).collect();
    let why = "AVL 3.52 takes the first of its names that has the text in it";
    assert_eq!(
        warnings,
        [
            format!("line 10: `flap -> flap` is read as `yawflap -> yawflap`: {why}"),
            format!("line 11: `roll -> roll` is read as `roll -> Cl roll mom`: {why}"),
        ]
    );
    let notes: Vec<String> = (MisreadControl::of(&file).iter())
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        notes,
        [
            "control `flap` can't be set in a run file: AVL 3.52 takes its line for that of \
             `yawflap`, which has `flap` in it; another name avoids it",
            "control `roll` can't be given a value in a run file: AVL 3.52 takes `roll -> roll` \
             for one that holds `Cl roll mom`, which has `roll` in it; another name avoids it",
        ]
    );
    // The line to add for a variable without a constraint is of no use here.
    let missing = |iv: &[usize]| {
        let mut icon = vec![1; IVTOT + 3];
        iv.iter().for_each(|&iv| icon[iv] = 0);
        missing_lines(&file, &icon)
    };
    assert_eq!(missing(&[]), None);
    let flap = "give control `flap` another name, as AVL takes its line for that of `yawflap`";
    let roll = "give control `roll` another name, as AVL takes a value for it for `Cl roll mom`";
    assert_eq!(missing(&[6]).as_deref(), Some(flap));
    assert_eq!(missing(&[7]).as_deref(), Some(roll));
    let all =
        format!("add `beta -> beta = 0`, `yawflap -> yawflap = 0` to the run case; {flap}; {roll}");
    assert_eq!(missing(&[1, 5, 6, 7]), Some(all));
}

/// Each name with what is said of it; `None` for one that can be set.
#[test]
fn the_names_that_can_not_be_set() {
    let of = |controls: &[&str]| -> Vec<(usize, Option<String>, Option<String>)> {
        let all = MisreadControl::of(&model(controls));
        all.into_iter()
            .map(|c| (c.number, c.variable, c.constraint))
            .collect()
    };
    let some = |s: &str| Some(s.to_string());
    // The order counts, and capitals do.
    assert_eq!(of(&["flap", "yawflap"]), []);
    assert_eq!(of(&["yawFlap", "flap"]), []);
    assert_eq!(of(&["flap", "aileron", "elevator", "rudder"]), []);
    // Inside AVL's own names: of a constraint alone, or of a variable too.
    assert_eq!(of(&["pitch"]), [(1, None, some("Cm pitchmom"))]);
    assert_eq!(of(&["yaw"]), [(1, None, some("Cn yaw  mom"))]);
    assert_eq!(of(&["CL"]), [(1, None, some("CL"))]);
    assert_eq!(of(&["beta"]), [(1, some("beta"), some("beta"))]);
    assert_eq!(of(&["V"]), [(1, some("pb/2V"), some("pb/2V"))]);
    // The first of several that have it.
    assert_eq!(
        of(&["rflap2", "lflap", "flap", "lf"]),
        [
            (3, some("rflap2"), some("rflap2")),
            (4, some("lflap"), some("lflap"))
        ]
    );
    // Names that are the same in the 12 characters that a run file has.
    let long = of(&["aileron-left-1", "aileron-left-2"]);
    assert_eq!(long, [(2, some("aileron-left-1"), some("aileron-left-1"))]);
    let text = |controls: &[&str]| MisreadControl::of(&model(controls))[0].to_string();
    assert_eq!(
        text(&["aileron-left-1", "aileron-left-2"]),
        "control `aileron-left-2` can't be set in a run file: AVL 3.52 takes its line for that \
         of `aileron-left-1`, the first with `aileron-left` in its name; another name avoids it"
    );
    assert_eq!(
        text(&["beta"]),
        "control `beta` can't be set in a run file: AVL 3.52 takes its line for that of its \
         own `beta`, which has the same name; another name avoids it"
    );
    assert_eq!(
        text(&["CL"]),
        "control `CL` can't be given a value in a run file: AVL 3.52 takes `CL -> CL` for one \
         that holds its own `CL`, which has the same name; another name avoids it"
    );
    // AVL cuts a longer name into two controls, here twice into the same.
    assert_eq!(
        text(&["abcdefghijklmnopq", "abcdefghijklmnopz"]),
        "control `abcdefghijklmnop` can't be set in a run file: AVL 3.52 takes its line for that \
         of the first control `abcdefghijklmnop`; another name avoids it"
    );
    // Part of a name is an abbreviation, as AVL has it, not a misreading.
    let warned = |controls: &[&str], line: &str| {
        let controls: Vec<&[u8]> = controls.iter().map(|c| c.as_bytes()).collect();
        let text = format!("\n Run case  1:  a\n {line} = 1\n");
        let mut t = RunTables::zeroed(controls.len());
        let r = read_run_bytes(text.as_bytes(), &RunNames::new(&controls), &mut t);
        r.warnings.len()
    };
    assert_eq!(warned(&["yawflap", "flap"], "fla -> CL"), 0);
    assert_eq!(warned(&["yawflap", "flap"], "flap -> CL"), 1);
    assert_eq!(warned(&["flap", "yawflap"], "flap -> flap"), 0);
    assert_eq!(warned(&["elevator"], "elev -> pitch"), 0);
    assert_eq!(warned(&["elevator", "pitch"], "elev -> pitch"), 1);
    assert_eq!(warned(&["elevator", "pitch"], "pitch -> CL"), 0);
    assert_eq!(warned(&["roll"], "roll -> Cl roll mom"), 0);
}

/// T3574: the line of each such control as RUNGET takes it (the reader's own
/// tests hold these against AVL: runget_probe.rs, run_write_warnings.rs).
#[test]
fn a_name_that_splits_its_line() {
    let read = |name: &str| {
        let file = model(&[name]);
        let own = file.control_names()[0].to_string();
        let key: String = own.chars().take(12).collect();
        let text = format!("\n Run case  1:  a\n {key:<12} ->  {key:<12}=   1.50000\n");
        let mut t = RunTables::zeroed(1);
        let r = read_run_bytes(
            text.as_bytes(),
            &RunNames::new(&file.control_name_bytes()),
            &mut t,
        );
        let set = r.error.is_none() && t.icon[0][IVTOT] == ICTOT + 1 && t.conval[0][ICTOT] == 1.5;
        let all = MisreadControl::of(&file);
        assert_eq!(set, all.is_empty(), "{name}");
        all.first().map(|c| {
            assert_eq!((&c.variable, &c.constraint), (&None, &None), "{name}");
            let mut icon = vec![1; IVTOT + 1];
            icon[IVTOT] = 0;
            let at = c.splits_at.unwrap();
            let want =
                format!("give control `{own}` another name, as AVL splits its line at the `{at}`");
            assert_eq!(missing_lines(&file, &icon), Some(want));
            c.to_string()
        })
    };
    let note = |name: &str, at: &str| {
        Some(format!(
            "control `{name}` can't be set in a run file: AVL 3.52 splits its line at the `{at}`; \
             another name avoids it"
        ))
    };
    for (name, at) in [
        (":", ":"),
        ("ab:c", ":"),
        ("a=b", "="),
        ("=", "="),
        ("x->y", "->"),
        ("->", "->"),
        // The colon is looked for first, then the equals sign.
        ("a->b=c:d", ":"),
        ("a->b=c", "="),
        ("long-name->x", "->"),
    ] {
        assert_eq!(read(name), note(name, at));
    }
    // Neither half of an arrow does, nor what is past the 12 characters.
    for name in ["x-", ">y", "a-b>c", "twelve-chars:", "long-names-->"] {
        assert_eq!(read(name), None, "{name}");
    }
}

proptest! {
    /// Setting each control to a value of its own reads back so exactly when
    /// no control is named, and the reader then warns of no line.
    #[test]
    fn a_control_is_named_exactly_when_its_line_fails(
        names in prop::collection::vec("(yaw|flap|tab|b|roll|CL|a){1,3}", 1..6)
    ) {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let file = model(&names);
        // The same name twice is one control.
        let controls = file.control_names();
        let misread = MisreadControl::of(&file);
        for (n, name) in controls.iter().enumerate() {
            let key = &name[..name.len().min(12)];
            let text = format!("\n Run case  1:  a\n {key:<12} ->  {key:<12}=   1.50000\n");
            let mut t = RunTables::zeroed(controls.len());
            let run = RunNames::new(&file.control_name_bytes());
            let r = read_run_bytes(text.as_bytes(), &run, &mut t);
            let set = t.icon[0][IVTOT + n] == ICTOT + n + 1 && t.conval[0][ICTOT + n] == 1.5;
            let named = misread.iter().find(|c| c.number == n + 1);
            prop_assert_eq!(set, named.is_none(), "{} of {:?}", name, controls);
            // `CL -> CL` may well mean AVL's own CL, so no line is named.
            let same = |s: &Option<String>| s.as_ref().is_none_or(|s| s == key);
            let alike = named.is_some_and(|c| same(&c.variable) && same(&c.constraint));
            prop_assert_eq!(r.warnings.is_empty(), set || alike);
            if let Some(c) = named {
                let iv = t.icon[0].iter().position(|&ic| ic != 0).unwrap();
                let ic = t.icon[0][iv];
                let variable = match Variable::ALL.get(iv) {
                    Some(v) => String::from_utf8_lossy(&v.name()).trim_end().to_string(),
                    None => controls[iv - IVTOT].to_string(),
                };
                let other = (iv != IVTOT + n).then_some(variable);
                prop_assert_eq!(&c.variable, &other);
                let held = (ic != ICTOT + n + 1).then(|| constraint(&file, ic));
                prop_assert_eq!(&c.constraint, &held);
            }
        }
    }
}
