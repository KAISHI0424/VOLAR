//! T3338: `volar locus --levels` with `--crossings` says at which swept value a
//! mode changes its MIL-F-8785C level: a mode of that name has the one level
//! just before the value and the other just after it, the changes lead from the
//! level of each row to that of the next, and they do not depend on the rows.

use std::cell::Cell;

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_cli::locus_rows::{level_changes_json, level_changes_text};
use volar_cli::modes_json::{CaseSetup, file_case_system};
use volar_dyn::ModeName;
use volar_dyn::hq::{AircraftClass, Category, Level};
use volar_dyn::locus::LocusError;
use volar_dyn::locus_levels::{LevelChange, level_changes};
use volar_dyn::sysmat::NSYS;
use volar_testdata::runs_dir;

fn text(args: &[&str]) -> String {
    let mut cmd = Command::cargo_bin("volar").unwrap();
    let out = cmd.current_dir(runs_dir()).args(args).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
    String::from_utf8(out.stdout).unwrap()
}

/// The sweeps: the file, the option that sweeps and the others, its range, the
/// category and class, and how many changes it has.
type Case<'a> = (
    &'a str,
    &'a str,
    &'a [&'a str],
    (f64, f64, usize),
    &'a str,
    usize,
);

const CASES: [Case; 12] = [
    // Worse, 3, 2 and 1 again between two rows; and backwards, over more rows.
    ("bd.avl", "--speed=", &[], (3.0, 6.0, 2), "B,I", 3),
    ("bd.avl", "--speed=", &[], (6.0, 3.0, 7), "B,I", 3),
    (
        "bd.avl",
        "--speed=",
        &["--case=5", "--rate-terms"],
        (3.0, 12.0, 7),
        "A,IV",
        3,
    ),
    ("bd.avl", "--speed=", &["--level"], (3.0, 9.0, 5), "C,I", 0),
    ("supra.avl", "--mass=", &[], (0.1, 5.0, 8), "A,I", 4),
    ("supra.avl", "--speed=", &[], (2.0, 80.0, 7), "A,I", 4),
    (
        "bd.avl",
        "--loop=q=",
        &["--control=elevator", "--degrees"],
        (-0.5, 0.5, 5),
        "A,I",
        4,
    ),
    (
        "b737.avl",
        "--loop=r=",
        &["--control=rudder", "--approximate"],
        (-5.0, 5.0, 9),
        "C,III",
        1,
    ),
    // From level 3 to 1 at once, where a real root is zero.
    (
        "plane.avl",
        "--loop=w=",
        &["--control=elevator", "--degrees"],
        (-1.0, 1.0, 9),
        "B,I",
        3,
    ),
    // Past -0.8 the Dutch roll is two real roots, which keep its name (T3364).
    (
        "plane.avl",
        "--loop=r=",
        &["--control=rudder", "--degrees"],
        (0.0, -1.0, 5),
        "A,IV",
        2,
    ),
    // Between two changes the roll is gone: one oscillation with the spiral,
    // whose own change is between the two rows (T3393).
    (
        "b737.avl",
        "--loop=p=",
        &["--control=aileron", "--degrees"],
        (0.0, 1.0, 2),
        "C,III",
        10,
    ),
    // Each place is a trim of its own.
    ("plane.avl", "--cg=", &[], (0.0, 0.5, 3), "B,I", 3),
];

/// The worst level of the modes named `name` in row `row` of a locus' JSON.
fn level_of(v: &Value, name: &Value, row: usize) -> Option<String> {
    let order = ["one", "two", "three", "worse"];
    let names = v["names"].as_array().unwrap();
    (0..names.len())
        .filter(|&k| &names[k][row] == name)
        .map(|k| v["mode_levels"][k][row].as_str().unwrap().to_string())
        .max_by_key(|l| order.iter().position(|o| o == l))
}

#[test]
fn a_change_separates_two_levels() {
    let (mut zeros, mut gone, mut between) = (0, 0, 0);
    for (file, flag, extra, (from, to, count), levels, found) in CASES {
        let what = format!("{file} {flag}{from}:{to}:{count} {extra:?} {levels}");
        let json = |from: f64, to: f64, count: usize, more: &[&str]| -> Value {
            let sweep = format!("{flag}{from}:{to}:{count}");
            let base = ["locus", file, &sweep, "--json", "-q", "--levels", levels];
            serde_json::from_str(&text(&[&base[..], extra, more].concat())).unwrap()
        };
        let v = json(from, to, count, &["--crossings"]);
        let changes = v["level_changes"].as_array().unwrap();
        assert_eq!(changes.len(), found, "{what}: {changes:?}");
        // It comes with the two options only, and changes nothing else.
        let mut plain = v.clone();
        plain.as_object_mut().unwrap().remove("level_changes");
        plain.as_object_mut().unwrap().remove("crossings");
        plain.as_object_mut().unwrap().remove("meetings");
        assert_eq!(plain, json(from, to, count, &[]), "{what}");

        // Just before and just after each value. Where a real root is zero, AVL's
        // size limit leaves it out of the rows close by.
        let crossings = v["crossings"].as_array().unwrap();
        for c in changes {
            let x = c["value"].as_f64().unwrap();
            let zero = crossings.iter().any(|z| {
                let far = (z["value"].as_f64().unwrap() - x).abs();
                z["frequency"] == 0.0 && z["name"] == c["name"] && far <= 1e-9 * (to - from).abs()
            });
            let step = if zero { 5e-4 } else { 1e-6 } * (to - from);
            zeros += usize::from(zero);
            let near = json(x - step, x + step, 2, &[]);
            let of = |row| level_of(&near, &c["name"], row);
            let [before, after] = [of(0), of(1)].map(|l| l.map(Value::String));
            assert_eq!(after, Some(c["to"].clone()), "{what}: {c}");
            match before {
                Some(level) => assert_eq!(level, c["from"], "{what}: {c}"),
                None => gone += 1,
            }
        }

        // From row to row, of each mode that is in both, and in the sweep's order.
        let values = v["series"][v["parameter"].as_str().unwrap()].clone();
        let values: Vec<f64> = serde_json::from_value(values).unwrap();
        let at = |c: &Value| (c["value"].as_f64().unwrap() - from) / (to - from);
        assert!(changes.windows(2).all(|w| at(&w[0]) <= at(&w[1])), "{what}");
        let mut led = 0;
        // A mode between two rows that is in neither.
        let hidden = |c: &&Value| (0..count).all(|row| level_of(&v, &c["name"], row).is_none());
        let hidden = changes.iter().filter(hidden).count();
        for (k, w) in values.windows(2).enumerate() {
            for name in [
                "short_period",
                "phugoid",
                "dutch_roll",
                "roll",
                "spiral",
                "roll_spiral",
            ] {
                let name = json!(name);
                let (Some(mut level), Some(end)) =
                    (level_of(&v, &name, k), level_of(&v, &name, k + 1))
                else {
                    continue;
                };
                for c in changes {
                    let x = c["value"].as_f64().unwrap();
                    if c["name"] == name && (x - w[0]) * (x - w[1]) <= 0.0 {
                        assert_eq!(c["from"], json!(level), "{what}, row {k}: {c}");
                        level = c["to"].as_str().unwrap().to_string();
                        led += 1;
                    }
                }
                assert_eq!(level, end, "{what}, row {k}: {name}");
            }
        }
        assert_eq!(led + hidden, found, "{what}");
        between += hidden;
    }
    // The roll and the spiral of the b737 come back worse from being one motion.
    assert_eq!((zeros, gone, between), (2, 2, 1));
}

/// The places are the same whatever rows they are between.
#[test]
fn the_rows_do_not_matter() {
    let changes = |range: &str| -> Vec<(String, f64)> {
        let sweep = format!("--speed={range}");
        let args = ["locus", "bd.avl", &sweep, "--levels=B,I", "--crossings"];
        let v: Value =
            serde_json::from_str(&text(&[&args[..], &["--json", "-q"]].concat())).unwrap();
        let of = |c: &Value| {
            let levels = [&c["from"], &c["to"]].map(|l| l.as_str().unwrap().to_string());
            (levels.join(" "), c["value"].as_f64().unwrap())
        };
        v["level_changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(of)
            .collect()
    };
    let few = changes("3:6:2");
    assert_eq!(few.len(), 3);
    for other in ["2.9:9:8", "3:6:41", "3.4:4.3:3"] {
        let other = changes(other);
        assert_eq!(other.len(), few.len());
        for (a, b) in few.iter().zip(&other) {
            assert_eq!(a.0, b.0);
            assert!((a.1 - b.1).abs() <= 1e-9, "{a:?} {b:?}");
        }
    }
}

/// T3392: the roll of the b737 is one oscillation with the spiral from a gain
/// of 0.24 to 0.32 and comes back worse. Its changes are the same whether rows
/// fall in between, and lead from level to level past such a row. T3393: so are
/// those of the other modes, which leave their level there and come back to it.
#[test]
fn a_mode_may_be_gone_in_a_row() {
    let names = ["roll", "spiral", "dutch_roll", "roll_spiral"];
    let (mut few, mut gone, mut all) = (Vec::new(), 0, None);
    for count in 2..=21 {
        let sweep = format!("--loop=p=0:1:{count}");
        let control = "--control=aileron";
        let args = ["locus", "b737.avl", &sweep, control, "--degrees"];
        let more = ["--levels=C,III", "--crossings", "--json", "-q"];
        let v: Value = serde_json::from_str(&text(&[&args[..], &more].concat())).unwrap();
        let changes = v["level_changes"].as_array().unwrap();
        for name in names {
            let name = json!(name);
            let mut its = changes.iter().filter(|c| c["name"] == name).peekable();
            let mut level: Option<String> = None;
            for row in 0..count {
                let gain = row as f64 / (count - 1) as f64;
                while let Some(c) = its.next_if(|c| c["value"].as_f64().unwrap() <= gain) {
                    if let Some(level) = &level {
                        assert_eq!(c["from"], json!(level), "{count} rows: {c}");
                    }
                    level = Some(c["to"].as_str().unwrap().to_string());
                }
                let here = level_of(&v, &name, row);
                gone += usize::from(here.is_none() && name == "roll");
                if here.is_some() {
                    assert!(
                        level.is_none() || level == here,
                        "{count} rows, {row}: {name}"
                    );
                    level = here;
                }
            }
            assert!(its.next().is_none());
        }
        let mut every: Vec<(String, f64)> = changes
            .iter()
            .map(|c| {
                let of = ["name", "from", "to"].map(|key| c[key].as_str().unwrap());
                (of.join(" "), c["value"].as_f64().unwrap())
            })
            .collect();
        every.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(every.len(), 10, "{count} rows: {every:?}");
        let first = all.get_or_insert_with(|| every.clone());
        for (a, b) in first.iter().zip(&every) {
            assert_eq!(a.0, b.0, "{count} rows");
            assert!((a.1 - b.1).abs() <= 1e-9, "{count} rows: {a:?} {b:?}");
        }
        let roll = changes.iter().filter(|c| c["name"] == "roll");
        let roll: Vec<(&Value, &Value, f64)> = roll
            .map(|c| (&c["from"], &c["to"], c["value"].as_f64().unwrap()))
            .collect();
        let levels: Vec<[&str; 2]> = roll
            .iter()
            .map(|c| [c.0, c.1].map(|l| l.as_str().unwrap()))
            .collect();
        let want = [["one", "two"], ["two", "three"], ["three", "worse"]];
        assert_eq!(levels, want, "{count} rows");
        let places: Vec<f64> = roll.iter().map(|c| c.2).collect();
        if few.is_empty() {
            few.clone_from(&places);
        }
        for (a, b) in few.iter().zip(&places) {
            assert!((a - b).abs() <= 1e-9, "{count} rows: {a} {b}");
        }
    }
    // Most of the sweeps have such a row, or the test shows nothing.
    assert!(gone >= 15, "{gone}");
}

/// The lines under the levels are the JSON's changes.
#[test]
fn the_text_says_the_same() {
    for (file, flag, extra, (from, to, count), levels, _) in CASES {
        let sweep = format!("{flag}{from}:{to}:{count}");
        let base = ["locus", file, &sweep, "-q", "--levels", levels];
        let base = [&base[..], extra].concat();
        let both = [&base[..], &["--crossings"]].concat();
        let (spans, all) = (text(&base), text(&both));
        let v: Value = serde_json::from_str(&text(&[&both[..], &["--json"]].concat())).unwrap();
        let word = |v: &Value| serde_json::from_value(v.clone()).unwrap();
        let changes: Vec<LevelChange> = v["level_changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(word)
            .collect();
        assert_eq!(level_changes_json(&changes), v["level_changes"]);
        let under = level_changes_text(v["parameter"].as_str().unwrap(), &changes);
        let (rest, crossings) = (all.strip_suffix(&under).expect("last"), "# the ");
        // Before them the text of `--levels` alone, with the crossings in it.
        let kept: Vec<&str> = rest
            .lines()
            .filter(|l| !l.contains(" turns ") && !l.contains("no mode turns"))
            .filter(|l| !l.contains("two real modes"))
            .collect();
        assert_eq!(kept, spans.lines().collect::<Vec<_>>(), "{file}");
        assert!(rest.contains(crossings));
    }
    let change = |value, name, from, to| LevelChange {
        value,
        name,
        from,
        to,
    };
    assert_eq!(
        level_changes_text(
            "mass",
            &[
                change(1.5, ModeName::DutchRoll, Level::One, Level::Two),
                change(-2e-3, ModeName::Spiral, Level::Worse, Level::Three),
            ]
        ),
        "# the Dutch roll goes from level 1 (satisfactory) to level 2 (acceptable) at mass 1.500000e0\n\
         # the spiral goes from worse than Level 3 to level 3 (controllable) at mass -2.000000e-3\n"
    );
    assert_eq!(
        level_changes_text("mass", &[]),
        "# no mode changes its level\n"
    );
}

/// Systems whose changes are known by hand: a phugoid and a short period, each a
/// pair with a frequency and a damping ratio at x.
#[test]
fn known_changes_are_found() {
    let path = runs_dir().join("bd.avl");
    let built = file_case_system(&path, 1, &CaseSetup::default());
    let inputs = built.unwrap_or_else(|e| panic!("{e}")).case.inputs;
    let solves = Cell::new(0);
    let system = |pairs: [(f64, f64); 2]| {
        let mut a = [[0.0; NSYS]; NSYS];
        // The phugoid is a motion of u and theta, the short period one of w and q.
        for ((w, zeta), (i, j)) in pairs.into_iter().zip([(0, 3), (1, 2)]) {
            let im = w * (1.0 - zeta * zeta).sqrt();
            (a[i][i], a[j][j]) = (-zeta * w, -zeta * w);
            (a[i][j], a[j][i]) = (im, -im);
        }
        a
    };
    let search = |values: &[f64], phugoid: &dyn Fn(f64) -> f64, short: &dyn Fn(f64) -> f64| {
        solves.set(0);
        level_changes(values, (Category::B, AircraftClass::I), |x| {
            solves.set(solves.get() + 1);
            Ok((system([(0.5, phugoid(x)), (6.0, short(x))]), inputs.clone()))
        })
        .unwrap()
    };
    let near = |got: &[LevelChange], want: &[(f64, ModeName, Level, Level)]| {
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (g, (value, name, from, to)) in got.iter().zip(want) {
            assert!((g.value - value).abs() <= 1e-9, "{g:?} {value}");
            assert_eq!((g.name, g.from, g.to), (*name, *from, *to), "{g:?}");
        }
    };
    use Level::{One, Three, Two, Worse};
    use ModeName::{Phugoid, ShortPeriod};
    // 3.2.1.2: 0.04 and 0, and a time to double of 55 s, which is a real part of
    // ln 2 / 55 = 0.5 times the damping ratio; Table IV: 0.30, 0.20 and 0.15.
    let doubled = 2.0 * std::f64::consts::LN_2 / 55.0;
    let up = [
        (0.1 - doubled, Phugoid, Worse, Three),
        (0.1, Phugoid, Three, Two),
        (0.14, Phugoid, Two, One),
        (0.35, ShortPeriod, Worse, Three),
        (0.4, ShortPeriod, Three, Two),
        (0.5, ShortPeriod, Two, One),
    ];
    let of = (&|x: f64| x - 0.1, &|x: f64| x - 0.2);
    near(&search(&[0.0, 0.9], of.0, of.1), &up);
    assert!(solves.get() < 150, "{} systems", solves.get());
    near(&search(&[0.0, 0.12, 0.13, 0.45, 0.9], of.0, of.1), &up);
    let down: Vec<_> = up.iter().rev().map(|c| (c.0, c.1, c.3, c.2)).collect();
    near(&search(&[0.9, 0.0], of.0, of.1), &down);
    // Not a straight line: down through 0.04 and up again, which is seen with a
    // value in between only.
    let dip = |x: f64| 0.03 + 0.2 * (x - 1.0) * (x - 1.0);
    near(&search(&[0.0, 3.0], &dip, &|_| 0.5), &[]);
    let off = 0.05_f64.sqrt();
    let both = [
        (1.0 - off, Phugoid, One, Two),
        (1.0 + off, Phugoid, Two, One),
    ];
    near(&search(&[0.0, 1.0, 3.0], &dip, &|_| 0.5), &both);
    // T3393: or where the short period's changes are looked for there. Whichever
    // of the two is searched first.
    let among = [
        (0.65, ShortPeriod, Worse, Three),
        (0.7, ShortPeriod, Three, Two),
        (1.0 - off, Phugoid, One, Two),
        (0.8, ShortPeriod, Two, One),
        (1.0 + off, Phugoid, Two, One),
    ];
    near(&search(&[0.0, 1.4], &dip, &|x| x - 0.5), &among);
    assert!(solves.get() < 150, "{} systems", solves.get());
    // Its other way about: the short period dips, the phugoid changes.
    let short = |x: f64| 0.27 + (x - 1.0) * (x - 1.0);
    let off = 0.03_f64.sqrt();
    let among = [
        (0.94, Phugoid, Two, One),
        (1.0 - off, ShortPeriod, One, Two),
        (1.0 + off, ShortPeriod, Two, One),
    ];
    let got = search(&[0.3, 1.7], &|x| 0.04 + 0.05 * (x - 0.94), &short);
    let mut among = among.to_vec();
    among.sort_by(|a, b| a.0.total_cmp(&b.0));
    near(&got, &among);
    // One value, and none.
    near(&search(&[1.0], &dip, &|_| 0.5), &[]);
    near(&search(&[], &dip, &|_| 0.5), &[]);
    // A refusal between the rows is the search's.
    let refused = level_changes(&[0.0, 0.2], (Category::B, AircraftClass::I), |x| {
        if x == 0.0 || x == 0.2 {
            Ok((system([(0.5, x), (6.0, 0.5)]), inputs.clone()))
        } else {
            Err(LocusError::NoLift(x))
        }
    });
    assert!(matches!(refused, Err(LocusError::NoLift(x)) if x > 0.0 && x < 0.2));
}
