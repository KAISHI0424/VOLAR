//! T094: the level and banked flight setup (AVL's `C1`, `TRMSET`).
//!
//! - Against the TRMSET probe (T370): on all 60 states (bank angles from 0
//!   to 89.5 degrees, CL and velocity zero or set, zero and negative mass,
//!   zero density and gravity, two length units, CL from a CL constraint)
//!   the run case after the setup (`ICON`, `CONVAL`, `PARVAL`) equals
//!   AVL's, and the messages equal AVL's text for text.
//! - Against AVL sessions (`tests/data/level-flight/run.sh`): for plane
//!   and b737, `C1` on their run case, and `C1` followed by the menu's
//!   `B 30` and `C 0.6`, then `S`: VOLAR's saved run file equals AVL's byte
//!   for byte, and AVL's log prints the same messages.
//!
//! Parameters are compared bit for bit with glibc's libm (sin, cos) and to
//! 1e-12 of the array's peak elsewhere (`exact_match_tol`).

use volar_io::case::{RunFile, load};
use volar_io::run::flight::{
    FlightReferences, LEVEL_FLIGHT_UNCONVERGED, level_flight, level_flight_recompute,
};
use volar_io::run::mass::MassValues;
use volar_io::run::tables::{Constraint, IPTOT, Parameter, UnitNames, Variable};
use volar_io::run::write::write_run;
use volar_testdata::{exact_match_tol, trim_setup_states, workspace_root};

fn same(what: &str, got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{what}");
    match exact_match_tol() {
        None => {
            let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(got), bits(want), "{what}: {got:?} vs {want:?}");
        }
        Some(tol) => {
            let peak = want.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            for (k, (a, b)) in got.iter().zip(want).enumerate() {
                assert!(
                    (a - b).abs() <= tol * peak,
                    "{what} {}: {a:e} vs {b:e}",
                    k + 1
                );
            }
        }
    }
}

#[test]
fn every_probe_state_is_set_up_as_avl_does() {
    let states = trim_setup_states().unwrap();
    assert_eq!(states.len(), 60);
    let (mut velocity, mut cl) = (0, 0);
    for s in &states {
        let what = format!("state {}", s.k);
        let mut icon = s.icon_before.clone();
        let mut conval = s.conval_before.clone();
        let mut p = [0.0; IPTOT];
        for &(ip, v) in &s.before {
            p[ip - 1] = v;
        }
        let mut m = MassValues::from_file(None);
        m.length_unit = s.refs[0];
        [m.density, m.gravity, m.mass] = s.defaults;
        let refs = FlightReferences {
            sref: s.refs[1],
            cref: s.refs[2],
            bref: s.refs[3],
        };
        let messages = level_flight(&mut icon, &mut conval, &mut p, 1, refs, &m);
        assert_eq!(messages, s.messages, "{what}");
        assert_eq!(icon, s.icon, "{what}: ICON");
        same(&format!("{what}: CONVAL"), &conval, &s.conval);
        same(&format!("{what}: PARVAL"), &p, &s.parval);
        assert_eq!(i64::from(LEVEL_FLIGHT_UNCONVERGED), s.itrim, "{what}");
        velocity += messages
            .iter()
            .filter(|l| l.contains("new velocity"))
            .count();
        cl += messages.iter().filter(|l| l.contains("new CL")).count();
    }
    assert_eq!((velocity, cl), (29, 10));
}

/// AVL's `C1` menu commands as `TRMSET` runs them: the new value, the
/// parameters it clears, then the recompute (label 5).
#[allow(clippy::too_many_arguments)]
fn menu(
    t: &mut volar_io::run::read::RunTables,
    ir: usize,
    refs: FlightReferences,
    unitl: f64,
    set: Parameter,
    value: f64,
    clear: &[Parameter],
    out: &mut Vec<String>,
) {
    let k = ir - 1;
    t.parval[k][set as usize] = value;
    for c in clear {
        t.parval[k][*c as usize] = 0.0;
    }
    level_flight_recompute(
        &mut t.icon[k],
        &mut t.conval[k],
        &mut t.parval[k],
        ir,
        refs,
        unitl,
        out,
    );
}

#[test]
fn saved_run_files_equal_avls() {
    let dir = workspace_root().join("tests/data/level-flight");
    let runs = workspace_root().join("reference/avl-3.52/runs");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter_map(|n| n.strip_suffix(".run").map(str::to_string))
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["b737__1", "b737__1-bank", "plane__1", "plane__1-bank"]
    );
    for full in &names {
        let (name, rest) = full.split_once("__").unwrap();
        let (ir, bank) = match rest.strip_suffix("-bank") {
            Some(i) => (i.parse::<usize>().unwrap(), true),
            None => (rest.parse::<usize>().unwrap(), false),
        };
        let case = load(&runs.join(format!("{name}.avl"))).unwrap();
        let RunFile::Read { mut tables, report } = case.run else {
            panic!("{full}: {:?}", case.run)
        };
        let m = MassValues::from_file(case.mass.as_ref());
        let h = &case.avl.header;
        let refs = FlightReferences {
            sref: h.sref_used(),
            cref: h.cref_used(),
            bref: h.bref_used(),
        };
        let mut messages = tables.level_flight_setup(ir, refs, &m);
        if bank {
            let u = m.length_unit;
            menu(
                &mut tables,
                ir,
                refs,
                u,
                Parameter::Bank,
                30.0,
                &[Parameter::Velocity],
                &mut messages,
            );
            menu(
                &mut tables,
                ir,
                refs,
                u,
                Parameter::Cl,
                0.6,
                &[Parameter::Velocity, Parameter::TurnRadius],
                &mut messages,
            );
        }
        let units = case
            .mass
            .as_ref()
            .map_or_else(UnitNames::default, UnitNames::from_mass);
        let got = write_run(
            &tables,
            &case.avl.control_name_bytes(),
            &units,
            report.latin1,
        );
        let want: Vec<u8> = std::fs::read(dir.join(format!("{full}.run")))
            .unwrap()
            .into_iter()
            .filter(|&b| b != b'\r')
            .collect();
        if exact_match_tol().is_none() {
            assert!(
                got == want,
                "{full}:\n{}\nAVL:\n{}",
                String::from_utf8_lossy(&got),
                String::from_utf8_lossy(&want)
            );
        }
        // AVL's log shows each message as often as VOLAR gives it.
        let log = std::fs::read_to_string(dir.join(format!("{full}.log"))).unwrap();
        for msg in messages.iter().filter(|l| !l.is_empty()) {
            let ours = messages.iter().filter(|l| *l == msg).count();
            assert_eq!(log.matches(msg.as_str()).count(), ours, "{full}: '{msg}'");
        }
        assert!(messages.iter().any(|l| l.contains("turn radius")), "{full}");
    }
}

/// T3959: `RunTables::fly_level` at a load factor, on every run case of bd (banked
/// up to 60 degrees) and b737's: the lift is that many times the weight, the
/// pitch rate (n - 1) g / V, the wings are level and the speed stays; the same
/// again changes nothing, and 1 g is the level flight that `C1` sets up.
#[test]
fn a_load_factor_is_that_many_weights() {
    let runs = workspace_root().join("reference/avl-3.52/runs");
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-14 * b.abs().max(1e-3);
    let mut seen = 0;
    for (name, speeds) in [("b737", None), ("bd", Some(7.5))] {
        let case = load(&runs.join(format!("{name}.avl"))).unwrap();
        let RunFile::Read { tables, .. } = case.run else {
            panic!("{:?}", case.run)
        };
        let m = MassValues::from_file(case.mass.as_ref());
        let h = &case.avl.header;
        let refs = FlightReferences {
            sref: h.sref_used(),
            cref: h.cref_used(),
            bref: h.bref_used(),
        };
        let unit = m.length_unit;
        for ir in 1..=tables.nrun {
            let of =
                |t: &volar_io::run::read::RunTables, p: Parameter| t.parval[ir - 1][p as usize];
            for n in [-1.0, 0.0, 0.5, 1.0, 2.5, 9.0] {
                for speed in [None, speeds] {
                    let mut t = tables.clone();
                    t.fly_level(ir, (speed, Some(n)), refs, &m);
                    let v = speed.unwrap_or(of(&tables, Parameter::Velocity));
                    assert_eq!(of(&t, Parameter::Velocity).to_bits(), v.to_bits());
                    assert_eq!(of(&t, Parameter::Bank), 0.0);
                    let g = of(&t, Parameter::Gravity);
                    let q = 0.5 * of(&t, Parameter::Density) * v * v;
                    let weight = of(&t, Parameter::Mass) * g;
                    let cl = Constraint::Cl.index() - 1;
                    let lift = t.conval[ir - 1][cl] * q * refs.sref * unit * unit;
                    assert!(near(lift / weight, n), "{name} {ir} {n}: {lift} {weight}");
                    let pitch = t.conval[ir - 1][Constraint::PitchRate.index() - 1];
                    let want = (n - 1.0) * g / v * refs.cref * unit / (2.0 * v);
                    assert!(near(pitch, want), "{name} {ir} {n}: {pitch} {want}");
                    // Everything else of the trim, and no roll or yaw rate.
                    let icon = &t.icon[ir - 1];
                    assert_eq!(icon[Variable::Alpha.index() - 1], Constraint::Cl.index());
                    for c in [Constraint::RollRate, Constraint::YawRate] {
                        assert_eq!(t.conval[ir - 1][c.index() - 1], 0.0);
                    }
                    let mut again = t.clone();
                    again.fly_level(ir, (None, Some(n)), refs, &m);
                    assert_eq!(again, t, "{name} {ir} {n}");
                    if n == 1.0 {
                        let mut level = tables.clone();
                        level.parval[ir - 1][Parameter::Bank as usize] = 0.0;
                        level.fly_level(ir, (speed, None), refs, &m);
                        assert_eq!(level, t, "{name} {ir}");
                    }
                    seen += 1;
                }
            }
        }
    }
    assert_eq!(seen, 2 * 6 * (1 + 7));
}
