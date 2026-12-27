//! T3299: `volar locus --levels` gives each mode's MIL-F-8785C level at each
//! value of the sweep as `volar modes --levels` judges the same system, and
//! says under the table between which values a mode changes it.

use std::path::Path;

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_cli::locus_rows::{Swept, levels_text, locus_rows};
use volar_cli::modes_json::{CaseSetup, file_case_system};
use volar_dyn::ModeName;
use volar_dyn::eigen::eigenmodes;
use volar_dyn::hq::{AircraftClass, Category, Level, mode_level};
use volar_dyn::locus::{LocusRow, sweep_inputs};
use volar_dyn::names::{ModeInfo, mode_infos};
use volar_dyn::sysmat::{ip, sysmat};
use volar_testdata::runs_dir;

fn text(dir: &Path, args: &[&str]) -> String {
    let mut cmd = Command::cargo_bin("volar").unwrap();
    let out = cmd.current_dir(dir).args(args).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
    String::from_utf8(out.stdout).unwrap()
}

fn answer(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&text(dir, args)).unwrap()
}

/// Each mode of row `k` of the locus `v` as its eigenvalue, name and level,
/// sorted.
fn row_of(v: &Value, k: usize) -> Vec<(f64, f64, String, String)> {
    let modes = v["names"].as_array().unwrap();
    assert_eq!(v["mode_levels"].as_array().unwrap().len(), modes.len());
    let mut out = Vec::new();
    for (c, names) in modes.iter().enumerate() {
        let level = &v["mode_levels"][c][k];
        assert_eq!(level.is_null(), names[k].is_null(), "column {c}, row {k}");
        let Some(name) = names[k].as_str() else {
            continue;
        };
        let part = |what: &str| v["series"][format!("{what}{}", c + 1)][k].as_f64().unwrap();
        let level = level.as_str().unwrap().to_string();
        out.push((part("re"), part("im"), name.to_string(), level));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out
}

/// At each place of the center of gravity the names and levels are those of
/// `volar modes --levels` for the case trimmed there.
#[test]
fn a_cg_sweep_has_the_levels_of_volar_modes() {
    let runs = runs_dir();
    let mut seen = Vec::new();
    for (file, case, sweep, levels) in [
        ("b737.avl", "1", "64:72:5", "C,III"),
        ("bd.avl", "3", "3.2:3.8:4", "A,IIC"),
        ("plane.avl", "1", "0:0.5:3", "B,IV"),
    ] {
        let base = ["locus", file, "--case", case, "--cg", sweep, "-q"];
        let v = answer(
            &runs,
            &[&base[..], &["--levels", levels, "--json"]].concat(),
        );
        let (cat, class) = levels.split_once(',').unwrap();
        assert_eq!(v["levels"], json!({"category": cat, "class": class}));
        // Nothing else changes.
        let mut plain = v.clone();
        plain.as_object_mut().unwrap().remove("levels");
        plain.as_object_mut().unwrap().remove("mode_levels");
        assert_eq!(answer(&runs, &[&base[..], &["--json"]].concat()), plain);
        for (k, x) in v["series"]["X_cg"].as_array().unwrap().iter().enumerate() {
            let x = x.to_string();
            let alone = ["modes", file, "--case", case, "--cg", &x, "-q", "--json"];
            let m = answer(&runs, &[&alone[..], &["--levels", levels]].concat());
            let modes = m["cases"][0]["modes"].as_array().unwrap();
            let rows = row_of(&v, k);
            assert_eq!(rows.len(), modes.len(), "{file} at {x}");
            for (re, im, name, level) in rows {
                let far = |m: &&Value| {
                    let part = |p: &str| m[p].as_f64().unwrap();
                    (part("re") - re).abs() + (part("im") - im).abs()
                };
                let same = modes
                    .iter()
                    .min_by(|a, b| far(a).total_cmp(&far(b)))
                    .unwrap();
                assert!(
                    far(&same) <= 1e-6 * (1.0 + re.abs() + im.abs()),
                    "{file} at {x}"
                );
                assert_eq!(same["name"], json!(name), "{file} at {x}");
                assert_eq!(same["level"], json!(level), "{file} at {x}: {name}");
                seen.push(level);
            }
        }
    }
    // Every level but the third is there.
    for level in ["one", "two", "worse"] {
        assert!(seen.iter().any(|l| l == level), "{level}");
    }
}

/// Over speeds, the levels are those of the modes of each row's own system;
/// and the text says them in spans.
#[test]
fn a_speed_sweep_has_each_systems_levels() {
    let path = runs_dir().join("bd.avl");
    let levels = (Category::B, AircraftClass::I);
    let speeds: Vec<f64> = (0..10).map(|k| 3.0 + f64::from(k)).collect();
    let built = file_case_system(&path, 1, &CaseSetup::default()).unwrap();
    let rows = locus_rows(&built.case, "bd.run", &Swept::Speed(speeds.clone()), false).unwrap();
    let v = answer(
        &runs_dir(),
        &[
            "locus", "bd.avl", "--speed", "3:12:10", "--levels", "B,I", "--json", "-q",
        ],
    );
    for (k, (speed, p)) in sweep_inputs(&built.case.inputs, ip::VEE, &speeds)
        .iter()
        .enumerate()
    {
        let modes = eigenmodes(&sysmat(p).unwrap().a, *speed, p.bref, p.unitl).unwrap();
        let mut want: Vec<(ModeName, Level)> = mode_infos(&modes, *speed)
            .iter()
            .map(|i| (i.name, mode_level(i, levels.0, levels.1)))
            .collect();
        let word = |x: Value| x.as_str().unwrap().to_string();
        let mut got: Vec<(String, String)> = (row_of(&v, k).into_iter())
            .map(|(_, _, name, level)| (name, level))
            .collect();
        let mut wanted: Vec<(String, String)> = (want.drain(..))
            .map(|(n, l)| (word(json!(n)), word(json!(l))))
            .collect();
        got.sort();
        wanted.sort();
        assert_eq!(got, wanted, "at {speed}");
    }
    let base = ["locus", "bd.avl", "--speed", "3:12:10", "-q"];
    let table = text(&runs_dir(), &base);
    let all = text(&runs_dir(), &[&base[..], &["--levels", "B,I"]].concat());
    let under = all.strip_prefix(&table).expect("the same table first");
    assert_eq!(under, levels_text("velocity", &rows, levels));
    assert_eq!(
        under.lines().last().unwrap(),
        "# the phugoid: worse than Level 3 at 3.000000e0, level 2 (acceptable) at 4.000000e0, \
         level 1 (satisfactory) from 5.000000e0 to 1.200000e1"
    );
    // After the crossings, when both are asked for, and before the changes of
    // level (T3338).
    let both = text(
        &runs_dir(),
        &[&base[..], &["--levels", "B,I", "--crossings"]].concat(),
    );
    let rest = both.strip_prefix(&table).expect("the same table first");
    let (crossings, changes) = rest.split_once(under).expect("the levels");
    assert_eq!(crossings.lines().count(), 1);
    assert!(crossings.starts_with("# the phugoid turns stable at velocity "));
    assert_eq!(changes.lines().count(), 3);
    assert!(
        changes
            .lines()
            .all(|l| l.starts_with("# the phugoid goes from "))
    );
}

/// The spans: a mode missing at a value ends one, the worst of two modes of a
/// name counts, and modes come in the order in which they first do.
#[test]
fn spans_of_one_level() {
    let info = |name: ModeName, zeta: f64| ModeInfo {
        name,
        natural_frequency: 1.0,
        damping_ratio: zeta,
        period: None,
        time_to_half: None,
        time_to_double: None,
        roll_sideslip: None,
    };
    let row = |value: f64, modes: &[Option<ModeInfo>]| LocusRow {
        value,
        eigenvalues: vec![None; modes.len()],
        names: modes.iter().map(|m| m.map(|i| i.name)).collect(),
        infos: modes.to_vec(),
    };
    let phugoid = |zeta| Some(info(ModeName::Phugoid, zeta));
    let short = |zeta| Some(info(ModeName::ShortPeriod, zeta));
    let rows = [
        row(1.0, &[phugoid(0.1), None, None]),
        row(2.0, &[phugoid(0.1), short(0.5), None]),
        row(3.0, &[None, short(0.5), short(0.28)]),
        row(4.0, &[phugoid(0.1), short(0.16), short(0.5)]),
        row(5.0, &[phugoid(0.01), short(0.16), None]),
    ];
    assert_eq!(
        levels_text("mass", &rows, (Category::A, AircraftClass::IIC)),
        "# MIL-F-8785C levels over mass, category A, class II-C\n\
         # the phugoid: level 1 (satisfactory) from 1.000000e0 to 2.000000e0, \
         level 1 (satisfactory) at 4.000000e0, level 2 (acceptable) at 5.000000e0\n\
         # the short period: level 1 (satisfactory) at 2.000000e0, \
         level 2 (acceptable) at 3.000000e0, \
         level 3 (controllable) from 4.000000e0 to 5.000000e0\n"
    );
    assert_eq!(
        levels_text("gain", &[], (Category::C, AircraftClass::III)),
        "# MIL-F-8785C levels over gain, category C, class III\n"
    );
}
