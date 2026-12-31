//! T3164: `volar locus --crossings` also says where along the sweep an
//! oscillation parts into two real modes, or two real modes join into one: at
//! each value the pair on one side and the two real roots on the other are the
//! same distance from the double root, the square of it going through zero
//! there, and the places are all that the rows' counts of oscillations ask for.

use std::cell::Cell;

use serde_json::Value;
use volar_cli::modes_json::{CaseSetup, file_case_system};
use volar_dyn::locus::LocusError;
use volar_dyn::meetings::{LocusMeeting, locus_meetings, meetings_text};
use volar_dyn::names::ModeName;
use volar_dyn::sysmat::{NSYS, SysInputs};
use volar_testdata::runs_dir;

fn volar(args: &[&str]) -> String {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .args(args)
        .current_dir(runs_dir())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
    String::from_utf8(out.stdout).unwrap()
}

/// The sweeps: the file and the options, the option that sweeps, its range, and
/// what happens along it, in its order.
type Case<'a> = (&'a [&'a str], &'a str, (f64, f64, usize), &'a [&'a str]);

const ELEVATOR: [&str; 4] = ["plane.avl", "--control", "elevator", "--degrees"];

const CASES: [Case; 9] = [
    (
        &["plane.avl"],
        "--cg=",
        (0.0, 0.6, 7),
        &["parts short_period", "parts phugoid"],
    ),
    // From the other end the same places the other way round.
    (
        &["plane.avl"],
        "--cg=",
        (0.6, 0.0, 7),
        &["joins phugoid", "joins short_period"],
    ),
    // Three between two rows.
    (
        &["plane.avl"],
        "--cg=",
        (0.4, 1.2, 2),
        &["parts short_period", "parts phugoid", "joins phugoid"],
    ),
    (&["plane.avl"], "--speed=", (5.0, 60.0, 7), &[]),
    (
        &["supra.avl"],
        "--speed=",
        (2.0, 80.0, 7),
        &["parts phugoid"],
    ),
    (
        &["supra.avl", "--approximate"],
        "--speed=",
        (2.0, 80.0, 7),
        &["parts phugoid"],
    ),
    (
        &ELEVATOR,
        "--loop=q=",
        (-1.0, 1.0, 5),
        &["joins short_period", "parts phugoid", "parts phugoid"],
    ),
    // A washout filter's own mode takes part.
    (
        &["plane.avl", "--control=rudder", "--degrees", "--washout=1"],
        "--loop=r=",
        (0.0, -5.0, 6),
        &["joins filter", "parts filter"],
    ),
    (
        &["bd.avl"],
        "--mass=",
        (0.05, 4.0, 5),
        &["joins phugoid", "joins dutch_roll", "joins short_period"],
    ),
];

fn locus(case: &Case, (from, to, count): (f64, f64, usize), more: &[&str]) -> Value {
    let sweep = format!("{}{from}:{to}:{count}", case.1);
    let base = [&["locus"], case.0, &[&sweep, "--json", "-q"]].concat();
    serde_json::from_str(&volar(&[&base[..], more].concat())).unwrap()
}

/// The roots of row `row` of a locus' JSON, (re, im).
fn roots(v: &Value, row: usize) -> Vec<(f64, f64)> {
    let count = v["names"].as_array().unwrap().len();
    let at = |c: &str, k: usize| v["series"][format!("{c}{k}")][row].as_f64();
    (1..=count)
        .filter_map(|k| Some((at("re", k)?, at("im", k)?)))
        .collect()
}

fn pairs(roots: &[(f64, f64)]) -> i64 {
    i64::try_from(roots.iter().filter(|e| e.1 > 0.0).count()).unwrap()
}

/// The square of half the distance of the two roots nearest to `re`: negative
/// for a pair; and their mean.
fn apart(mut roots: Vec<(f64, f64)>, re: f64) -> (f64, f64) {
    let far = |e: &(f64, f64)| (e.0 - re).hypot(e.1);
    roots.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let (a, b) = (roots[0], roots[1]);
    if a.1 == 0.0 && b.1 == 0.0 {
        ((0.5 * (a.0 - b.0)).powi(2), 0.5 * (a.0 + b.0))
    } else {
        assert_eq!((a.0, a.1), (b.0, -b.1), "one pair");
        (-(a.1 * a.1), a.0)
    }
}

#[test]
fn the_two_roots_are_one_at_every_meeting() {
    for case in &CASES {
        let (from, to, count) = case.2;
        let what = format!("{:?} {}{from}:{to}:{count}", case.0, case.1);
        let v = locus(case, case.2, &["--crossings"]);
        let meetings = v["meetings"].as_array().unwrap();
        let said: Vec<String> = meetings
            .iter()
            .map(|m| {
                format!(
                    "{} {}",
                    m["does"].as_str().unwrap(),
                    m["oscillation"].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(said, case.3, "{what}");

        // The rows' counts of oscillations change by them, and no other row's.
        let label = v["parameter"].as_str().unwrap();
        let values: Vec<f64> = (v["series"][label].as_array().unwrap().iter())
            .map(|x| x.as_f64().unwrap())
            .collect();
        let mut seen = 0;
        for (k, w) in values.windows(2).enumerate() {
            let mut change = 0;
            for m in meetings {
                let x = m["value"].as_f64().unwrap();
                if (x - w[0]) * (x - w[1]) <= 0.0 {
                    change += if m["does"] == "joins" { 1 } else { -1 };
                    seen += 1;
                }
            }
            let [before, after] = [k, k + 1].map(|row| pairs(&roots(&v, row)));
            assert_eq!(after - before, change, "{what}, row {k}");
        }
        assert_eq!(seen, meetings.len(), "{what}");

        // Just before and after each, by the program's own rows: the square of
        // half the distance goes through zero as a line does.
        for m in meetings {
            let (x, re) = (m["value"].as_f64().unwrap(), m["re"].as_f64().unwrap());
            let h = 1e-6 * (to - from);
            let near = locus(case, (x - h, x + h, 2), &[]);
            let [before, after] = [0, 1].map(|row| apart(roots(&near, row), re));
            let sign = if m["does"] == "joins" { 1.0 } else { -1.0 };
            assert!(
                sign * before.0 > 0.0 && sign * after.0 < 0.0,
                "{what} {m}: {before:?} {after:?}"
            );
            let bent = (before.0 + after.0).abs() / (before.0 - after.0).abs();
            assert!(bent < 2e-3, "{what} {m}: {before:?} {after:?}");
            for (_, mean) in [before, after] {
                assert!((mean - re).abs() < 1e-3 * re.abs(), "{what} {m}: {mean}");
            }
        }
    }
}

/// The value is that of the two modes, not of the rows about it.
#[test]
fn the_place_does_not_depend_on_the_rows() {
    let case = CASES[0];
    let place = |range| {
        let v = locus(&case, range, &["--crossings"]);
        let all = v["meetings"].as_array().unwrap().clone();
        let m = all
            .iter()
            .find(|m| m["re"].as_f64().unwrap() < -1.0)
            .unwrap()
            .clone();
        (
            m["value"].as_f64().unwrap(),
            m["re"].as_f64().unwrap(),
            m["does"].clone(),
        )
    };
    let first = place((0.0, 0.6, 7));
    for (range, does) in [
        ((0.45, 0.46, 2), "parts"),
        ((0.465, 0.1, 3), "joins"),
        ((0.3, 0.46, 9), "parts"),
    ] {
        let (x, re, said) = place(range);
        assert!((x - first.0).abs() < 1e-11, "{range:?}: {x} {}", first.0);
        assert!((re - first.1).abs() < 1e-9, "{range:?}: {re} {}", first.1);
        assert_eq!(said, does, "{range:?}");
    }
}

/// The lines under the table are the JSON's, after those of the crossings.
#[test]
fn the_text_says_the_same() {
    for case in &CASES {
        let (from, to, count) = case.2;
        let sweep = format!("{}{from}:{to}:{count}", case.1);
        let base = [&["locus"], case.0, &[&sweep, "-q", "--crossings"]].concat();
        let v = locus(case, case.2, &["--crossings"]);
        let word = |n: &Value| {
            let name = n.as_str().unwrap().replace('_', " ");
            name.replace("dutch", "Dutch")
                .replace("roll spiral", "roll-spiral")
        };
        let lines: String = (v["meetings"].as_array().unwrap().iter())
            .map(|m| {
                let [a, b] = [0, 1].map(|k| word(&m["reals"][k]));
                let two = if a == b {
                    String::new()
                } else {
                    format!(", {a} and {b},")
                };
                let one = word(&m["oscillation"]);
                let does = if m["does"] == "parts" {
                    format!("the {one} parts into two real modes{two}")
                } else {
                    format!("two real modes{two} join as the {one}")
                };
                let [x, re] = ["value", "re"].map(|k| m[k].as_f64().unwrap());
                format!(
                    "# {does} at {} {x:.6e}, re {re:.6e}\n",
                    v["parameter"].as_str().unwrap()
                )
            })
            .collect();
        let said = volar(&base);
        let under = said
            .strip_suffix(&lines)
            .unwrap_or_else(|| panic!("{said}\n{lines}"));
        assert!(!under.contains("two real modes"), "{under}");
        let last = under.lines().last().unwrap();
        assert!(
            last.contains("turns unstable or stable") || last.contains(", omega "),
            "{last}"
        );
    }
}

/// Without `--crossings` there is no such key.
#[test]
fn only_with_the_option() {
    assert!(locus(&CASES[0], CASES[0].2, &[]).get("meetings").is_none());
}

fn inputs() -> SysInputs {
    let built = file_case_system(&runs_dir().join("bd.avl"), 1, &CaseSetup::default());
    built.unwrap_or_else(|e| panic!("{e}")).case.inputs
}

/// Blocks whose two roots are `re(x)` plus and minus the square root of
/// `square(x)`: the places of [`locus_meetings`] over `values` and how many
/// systems it asked for.
type Block<'a> = (&'a dyn Fn(f64) -> f64, &'a dyn Fn(f64) -> f64);

fn found(values: &[f64], blocks: &[Block]) -> (Vec<LocusMeeting>, usize) {
    let (inputs, solves) = (inputs(), Cell::new(0));
    let got = locus_meetings(values, |x| {
        solves.set(solves.get() + 1);
        let mut a = [[0.0; NSYS]; NSYS];
        for (k, (re, square)) in blocks.iter().enumerate() {
            let i = 2 * k;
            (a[i][i], a[i + 1][i + 1]) = (re(x), re(x));
            (a[i][i + 1], a[i + 1][i]) = (1.0, square(x));
        }
        Ok((a, inputs.clone()))
    });
    (got.unwrap(), solves.get())
}

fn near(got: &[LocusMeeting], want: &[(f64, f64, bool)]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, (value, re, parts)) in got.iter().zip(want) {
        assert!((g.value - value).abs() <= 2e-11, "{g:?} {value}");
        assert!((g.re - re).abs() <= 1e-9, "{g:?} {re}");
        assert_eq!(g.parts, *parts, "{g:?}");
    }
}

/// Systems whose double roots are known.
#[test]
fn known_meetings_are_found() {
    // One, by a line and by curves that are far from one, from both ends.
    for square in [
        &(|x| x - 0.3) as &dyn Fn(f64) -> f64,
        &|x| (x - 0.3) * (1.0 + 50.0 * x * x),
        &|x: f64| (5.0 * (x - 0.3)).exp() - 1.0,
        &|x: f64| (x - 0.3).powi(3) + 1e-3 * (x - 0.3),
    ] {
        let re = |x: f64| -2.0 - x;
        let (got, solves) = found(&[0.0, 1.0], &[(&re, square)]);
        near(&got, &[(0.3, -2.3, true)]);

        assert!(solves <= 20, "{solves}");
        let (got, _) = found(&[1.0, 0.0], &[(&re, square)]);
        near(&got, &[(0.3, -2.3, false)]);
    }
    // Two in one interval, in the sweep's order, and one that comes back in
    // the next one.
    let blocks: [Block; 2] = [
        (&|_| -1.0, &|x| (x - 0.3) * (12.0 - x)),
        (&|_| -5.0, &|x| x - 0.7),
    ];
    let (got, _) = found(&[0.0, 10.0, 20.0], &blocks);
    near(
        &got,
        &[(0.3, -1.0, true), (0.7, -5.0, true), (12.0, -1.0, false)],
    );
    // One parts and one joins between the same two values: the number of
    // oscillations does not change, and a finer sweep finds both.
    let blocks: [Block; 2] = [(&|_| -1.0, &|x| x - 0.3), (&|_| -5.0, &|x| 0.6 - x)];
    assert_eq!(found(&[0.0, 1.0], &blocks).0, []);
    near(
        &found(&[0.0, 0.5, 1.0], &blocks).0,
        &[(0.3, -1.0, true), (0.6, -5.0, false)],
    );
    // Two on one another at the same value.
    let blocks: [Block; 2] = [(&|_| -1.0, &|x| x - 0.5), (&|_| -5.0, &|x| x - 0.5)];
    let (got, _) = found(&[0.0, 1.0], &blocks);
    assert!(
        !got.is_empty() && got.iter().all(|m| (m.value - 0.5).abs() < 1e-11),
        "{got:?}"
    );
    // No row, one row, and nothing that changes.
    for values in [&[][..], &[1.0], &[2.0, 3.0], &[1.0, 1.0]] {
        let blocks: [Block; 1] = [(&|_| -1.0, &|x| x + 1.0)];
        assert_eq!(found(values, &blocks).0, [], "{values:?}");
    }
}

/// A pair that AVL's size limit drops from a row (its root is at zero) does not
/// part: nothing is said of it.
#[test]
fn a_dropped_pair_is_no_meeting() {
    let blocks: [Block; 1] = [(&|x| -x, &|x| -x * x)];
    let (got, solves) = found(&[0.0, 1.0], &blocks);
    assert_eq!(got, []);
    assert!(solves < 120, "{solves}");
}

#[test]
fn a_refused_system_ends_the_search() {
    let inputs = inputs();
    let got = locus_meetings(&[0.0, 1.0], |x| {
        if x > 0.0 && x < 1.0 {
            return Err(LocusError::NoLift(x));
        }
        let mut a = [[0.0; NSYS]; NSYS];
        (a[0][0], a[1][1], a[0][1], a[1][0]) = (-1.0, -1.0, 1.0, x - 0.5);
        Ok((a, inputs.clone()))
    });
    assert!(matches!(got, Err(LocusError::NoLift(_))), "{got:?}");
}

#[test]
fn the_words() {
    let meeting = |oscillation, reals, parts| LocusMeeting {
        value: 1.5,
        re: -0.25,
        oscillation,
        reals,
        parts,
    };
    let (roll, spiral) = (Some(ModeName::Roll), Some(ModeName::Spiral));
    let all = [
        meeting(Some(ModeName::RollSpiral), [roll, spiral], false),
        meeting(
            Some(ModeName::ShortPeriod),
            [Some(ModeName::ShortPeriod); 2],
            true,
        ),
        meeting(None, [None, None], true),
    ];
    assert_eq!(
        meetings_text("gain", &all),
        "# two real modes, roll and spiral, join as the roll-spiral at gain 1.500000e0, re -2.500000e-1\n\
         # the short period parts into two real modes at gain 1.500000e0, re -2.500000e-1\n\
         # the mode parts into two real modes at gain 1.500000e0, re -2.500000e-1\n"
    );
    assert_eq!(meetings_text("gain", &[]), "");
}
