//! T3784: two oscillations of a run case that go by one name.
//!
//! - vanilla's run cases 3 to 5, steady sideslips of 10 to 20 degrees: two
//!   Dutch rolls, said under `volar modes --table` and as `same_name` with
//!   `--json`; the closed form with the roll is nearest to the faster one, the
//!   one that goes on from the Dutch roll of cases 1 and 2, while the slower
//!   goes on from their phugoid;
//! - its numbers are those of the modes and of `--closed-forms`;
//! - none in any other run case of AVL's samples with modes.

use std::process::Command;

use serde_json::Value;
use volar_testdata::runs_dir;

/// Stdout of `volar modes` in AVL's folder of samples.
fn modes(args: &[&str]) -> String {
    let mut c = Command::new(env!("CARGO_BIN_EXE_volar"));
    let out = c.current_dir(runs_dir()).arg("modes").args(args).output();
    String::from_utf8(out.unwrap().stdout).unwrap()
}

/// The run cases of `volar modes FILE --case all --json --closed-forms`.
fn cases(file: &str) -> Vec<Value> {
    let out = modes(&[file, "--case", "all", "--json", "--closed-forms", "-q"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    v["cases"].as_array().unwrap().clone()
}

/// The frequencies of a case's oscillations named `name`, in their order.
fn frequencies(case: &Value, name: &str) -> Vec<f64> {
    let modes = case["modes"].as_array().unwrap().iter();
    let own = modes.filter(|m| m["name"] == name && m["im"].as_f64().unwrap() > 0.0);
    own.map(|m| m["natural_frequency"].as_f64().unwrap())
        .collect()
}

#[test]
fn two_dutch_rolls_in_a_sideslip() {
    let all = cases("vanilla.avl");
    assert_eq!(all.len(), 5);
    let level = &all[1];
    let (dutch, phugoid) = (
        frequencies(level, "dutch_roll")[0],
        frequencies(level, "phugoid")[0],
    );
    for (k, case) in all.iter().enumerate() {
        let number = (k + 1).to_string();
        let table = modes(&["vanilla.avl", "--case", &number, "--table", "-q"]);
        let said: Vec<&str> = table.lines().filter(|l| l.contains(" named ")).collect();
        let Some(same) = case.get("same_name") else {
            assert!(k < 2, "case {number}");
            assert!(said.is_empty(), "{said:?}");
            continue;
        };
        assert!(k >= 2, "case {number}: {same}");
        let same = same.as_array().unwrap();
        assert_eq!(same.len(), 1);
        let same = &same[0];
        assert_eq!(same["name"], "dutch_roll");
        assert_eq!(same["nearest"], 2);
        let listed = |key: &str| -> Vec<f64> {
            let of = same[key].as_array().unwrap().iter();
            of.map(|x| x.as_f64().unwrap()).collect()
        };
        let rates = listed("frequencies");
        assert_eq!(rates, frequencies(case, "dutch_roll"));
        // They go on from the two oscillations of the case before the turn.
        assert!((rates[1] / dutch - 1.0).abs() < 0.1, "{rates:?} {dutch}");
        assert!(
            (rates[0] / phugoid - 1.0).abs() < 0.05,
            "{rates:?} {phugoid}"
        );
        let own = case["modes"].as_array().unwrap().iter();
        let own = own.filter(|m| m["name"] == "dutch_roll" && m["im"].as_f64().unwrap() > 0.0);
        let with_roll = own.map(|m| {
            let form = &m["closed_form"]["with_roll"];
            form["off_by"].as_f64().unwrap()
        });
        let off = listed("off_by");
        assert_eq!(off, with_roll.collect::<Vec<_>>());
        assert!(off[1] < 0.4 && off[0] > 4.0, "{off:?}");
        let note = same["note"].as_str().unwrap();
        assert_eq!(
            said,
            [
                "   no mode named phugoid (see docs/dynamics.md, \"Names in a banked turn\")",
                &format!("   {note}")
            ]
        );
    }
    let case = &all[2]["same_name"][0];
    assert_eq!(
        case["note"],
        "2 oscillations named Dutch roll, at 0.24 and 1.07 rad/s (see docs/dynamics.md, \"Names \
         in a banked turn\"): the closed form with the roll is 449 % and 23 % off, nearest to \
         the one at 1.07"
    );
}

#[test]
fn no_other_sample_has_two_of_a_name() {
    let mut checked = 0;
    for file in [
        "b737", "bd", "bd2", "bdc", "plane", "supergee", "supra", "supra0", "suprad",
    ] {
        for case in cases(&format!("{file}.avl")) {
            assert!(case.get("same_name").is_none(), "{file}: {case}");
            for name in ["short_period", "phugoid", "dutch_roll", "roll_spiral"] {
                assert!(frequencies(&case, name).len() < 2, "{file} {name}");
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 39);
}
