//! T3292: `volar locus --crossings` says where along the sweep a mode turns
//! unstable or stable: at each value a mode of that name and frequency is on
//! the imaginary axis, it is on either side of it just before and after, and
//! the crossings are all that the rows' counts of unstable modes ask for.

use std::cell::Cell;
use std::path::PathBuf;

use assert_cmd::Command;
use serde_json::Value;
use volar_cli::modes_json::{CaseSetup, file_case_system};
use volar_dyn::locus::{LocusCrossing, LocusError, crossings_text, locus_crossings};
use volar_dyn::sysmat::{NSYS, ip};
use volar_testdata::runs_dir;

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

fn volar(args: &[&str]) -> std::process::Output {
    let mut cmd = Command::cargo_bin("volar").unwrap();
    cmd.args(args).output().unwrap()
}

fn text(args: &[&str]) -> String {
    let out = volar(args);
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
    String::from_utf8(out.stdout).unwrap()
}

/// The sweeps: the file, the option that sweeps and the others, its range, and
/// how many crossings it has.
type Case<'a> = (&'a str, &'a str, &'a [&'a str], (f64, f64, usize), usize);

const CASES: [Case; 13] = [
    ("bd.avl", "--speed=", &[], (2.82, 8.47, 21), 1),
    ("bd.avl", "--speed=", &["--case=5"], (3.0, 12.0, 7), 1),
    // From the other end.
    ("bd.avl", "--speed=", &["--approximate"], (8.0, 2.0, 7), 1),
    ("bd.avl", "--speed=", &["--rate-terms"], (2.0, 8.0, 7), 1),
    ("bd.avl", "--speed=", &["--level"], (2.0, 8.0, 7), 0),
    ("supra.avl", "--speed=", &[], (2.0, 80.0, 7), 1),
    ("supra.avl", "--mass=", &[], (0.1, 5.0, 8), 1),
    ("b737.avl", "--mass=", &[], (50000.0, 110_000.0, 4), 0),
    (
        "bd.avl",
        "--loop=q=",
        &["--control=elevator", "--degrees"],
        (-0.5, 0.5, 41),
        1,
    ),
    (
        "plane.avl",
        "--loop=q=",
        &["--control=elevator", "--degrees"],
        (-1.0, 1.0, 3),
        1,
    ),
    // A real root crosses.
    (
        "plane.avl",
        "--loop=w=",
        &["--control=elevator", "--degrees"],
        (-1.0, 1.0, 9),
        1,
    ),
    (
        "b737.avl",
        "--loop=u=",
        &["--control=elevator"],
        (-1.0, 1.0, 3),
        1,
    ),
    (
        "b737.avl",
        "--loop=r=",
        &["--control=rudder", "--approximate"],
        (-5.0, 5.0, 9),
        0,
    ),
];

/// The eigenvalues and names of row `row` of a locus' JSON.
fn row_of(v: &Value, row: usize) -> Vec<(f64, f64, Value)> {
    let names = v["names"].as_array().unwrap();
    (0..names.len())
        .filter_map(|k| {
            let at = |c: &str| v["series"][format!("{c}{}", k + 1)][row].as_f64();
            Some((at("re")?, at("im")?, names[k][row].clone()))
        })
        .collect()
}

#[test]
fn a_mode_is_on_the_axis_at_every_crossing() {
    for (file, flag, extra, (from, to, count), found) in CASES {
        let path = sample(file);
        let what = format!("{file} {flag}{from}:{to}:{count} {extra:?}");
        let json = |from: f64, to: f64, count: usize, more: &[&str]| -> Value {
            let sweep = format!("{flag}{from}:{to}:{count}");
            let base = ["locus", path.to_str().unwrap(), &sweep, "--json", "-q"];
            serde_json::from_str(&text(&[&base[..], extra, more].concat())).unwrap()
        };
        let v = json(from, to, count, &["--crossings"]);
        let crossings = v["crossings"].as_array().unwrap();
        assert_eq!(crossings.len(), found, "{what}: {crossings:?}");
        // The option adds its two keys and changes nothing else.
        let mut plain = v.clone();
        let keys = plain.as_object_mut().unwrap();
        assert!(keys.remove("crossings").is_some() && keys.remove("meetings").is_some());
        assert_eq!(plain, json(from, to, count, &[]), "{what}");

        // The rows' counts of unstable modes change by the crossings between
        // them, a pair counting twice.
        let values: Vec<f64> = v["series"][v["parameter"].as_str().unwrap()]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect();
        let unstable = |row: usize| {
            let row = row_of(&v, row);
            i64::try_from(row.iter().filter(|e| e.0 > 0.0).count()).unwrap()
        };
        let mut seen = 0;
        for (k, w) in values.windows(2).enumerate() {
            let mut change = 0;
            for c in crossings {
                let x = c["value"].as_f64().unwrap();
                if (x - w[0]) * (x - w[1]) <= 0.0 {
                    let roots = if c["frequency"] == 0.0 { 1 } else { 2 };
                    change += if c["turns"] == "unstable" {
                        roots
                    } else {
                        -roots
                    };
                    seen += 1;
                }
            }
            assert_eq!(unstable(k + 1) - unstable(k), change, "{what}, row {k}");
        }
        assert_eq!(seen, found, "{what}");

        // There, and just before and after it, the program's own rows.
        for c in crossings {
            let x = c["value"].as_f64().unwrap();
            let w = c["frequency"].as_f64().unwrap();
            let step = 1e-5 * (to - from);
            let near = json(x - step, x + step, 3, &[]);
            let sign = if c["turns"] == "unstable" { 1.0 } else { -1.0 };
            if w == 0.0 {
                // AVL's size limit drops a real root from the row at zero, and
                // the pair that it comes from can be as near as the row before.
                let grows = |row: usize| {
                    let row = row_of(&near, row).into_iter();
                    let named = |e: &(f64, f64, Value)| e.0 > 0.0 && e.2 == c["name"];
                    row.filter(named).map(|e| (e.0, e.1)).collect::<Vec<_>>()
                };
                let sides = if sign > 0.0 { [0, 2] } else { [2, 0] };
                let [stable, unstable] = sides.map(grows);
                assert!(stable.is_empty(), "{what}: {stable:?}");
                assert_eq!(unstable.len(), 1, "{what}: {unstable:?}");
                assert!(
                    unstable[0].0 < 0.1 && unstable[0].1 == 0.0,
                    "{what}: {unstable:?}"
                );
                continue;
            }
            let mode = |row: usize| {
                let row = row_of(&near, row);
                let far = |e: &(f64, f64, Value)| e.0.hypot(e.1 - w);
                row.into_iter()
                    .min_by(|a, b| far(a).total_cmp(&far(b)))
                    .unwrap()
            };
            let (before, there, after) = (mode(0), mode(1), mode(2));
            assert!(
                there.0.abs() < 1e-3 * (after.0 - before.0).abs(),
                "{what}: {there:?}"
            );
            assert!(
                (there.1 - w).abs() <= 1e-9 * w.max(1.0),
                "{what}: {there:?} {w}"
            );
            assert_eq!(there.2, c["name"], "{what}");
            assert!(
                sign * before.0 < 0.0 && sign * after.0 > 0.0,
                "{what}: {before:?} {after:?}"
            );
        }
    }
}

/// The value is that of the mode, not of the rows about it.
#[test]
fn the_place_does_not_depend_on_the_rows() {
    let path = sample("bd.avl");
    let at = |range: &str| {
        let args = [
            "locus",
            path.to_str().unwrap(),
            range,
            "--crossings",
            "--json",
            "-q",
        ];
        let v: Value = serde_json::from_str(&text(&args)).unwrap();
        let c = v["crossings"].as_array().unwrap().clone();
        assert_eq!(c.len(), 1, "{range}");
        assert_eq!(c[0]["name"], "phugoid", "{range}");
        (c[0]["value"].as_f64().unwrap(), c[0]["turns"].clone())
    };
    let (first, turns) = at("--speed=2.82:8.47:21");
    assert_eq!(turns, "stable");
    for (range, turns) in [
        ("--speed=2:9:2", "stable"),
        ("--speed=9:2:2", "unstable"),
        ("--speed=3.6:3.7:5", "stable"),
    ] {
        let (x, said) = at(range);
        assert!((x - first).abs() < 1e-10, "{range}: {x} not {first}");
        assert_eq!(said, turns, "{range}");
    }
    // A real root's name does not come from the round-off at zero.
    let path = sample("plane.avl");
    for range in ["-1:1:9", "-0.72:-0.66:13", "-0.6908:-0.6907:2"] {
        let sweep = format!("--loop=w={range}");
        let args = [
            "locus",
            path.to_str().unwrap(),
            "--control=elevator",
            "--degrees",
        ];
        let said = text(&[&args[..], &[&sweep, "--crossings", "-q"]].concat());
        let want = "# the phugoid turns stable at gain -6.907473e-1, omega 0.000000e0";
        let turns: Vec<&str> = said.lines().filter(|l| l.contains(" turns ")).collect();
        assert_eq!(turns, [want], "{range}: {said}");
    }
}

/// T3296: docs/dynamics.md's table of bd's phugoid by the three ways to go over
/// the speed, the two limits, and what the page says of the lift and the air.
#[test]
fn the_page_says_which_speed_limit_to_believe() {
    let path = sample("bd.avl");
    let p = path.to_str().unwrap();
    let json = |args: &[&str]| -> Value {
        serde_json::from_str(&text(&[args, &["--json", "-q"]].concat())).unwrap()
    };
    let page = volar_testdata::doc_text("docs/dynamics.md");
    let (_, section) = page
        .split_once("### Which speed limit to believe\n")
        .unwrap();
    let section = section.split("\n### ").next().unwrap();
    let rows: Vec<Vec<&str>> = section
        .lines()
        .filter(|l| l.starts_with("| ") && !l.contains("m/s"))
        .map(|l| l.trim_matches(['|', ' ']).split(" | ").collect())
        .collect();
    assert_eq!(rows.len(), 5);
    for row in &rows {
        let sweep = format!("--speed={0}:{0}1:2", row[0]);
        let locus = |more: &[&str]| {
            let v = json(&[&["locus", p, &sweep], more].concat());
            let found = row_of(&v, 0).into_iter().find(|e| e.2 == "phugoid");
            found.unwrap().0
        };
        let v = json(&["modes", p, "--case=1", "--velocity", row[0]]);
        let modes = v["cases"][0]["modes"].as_array().unwrap();
        let trimmed = modes.iter().find(|m| m["name"] == "phugoid").unwrap();
        let trimmed = trimmed["re"].as_f64().unwrap();
        let want = [locus(&[]), locus(&["--level"]), trimmed].map(|x| format!("{x:.3}"));
        assert_eq!(row[1..], want, "{}", row[0]);
    }
    let words = section.split_whitespace().collect::<Vec<_>>().join(" ");
    let limit = |args: &[&str], name: &str| {
        let v = json(&[&["locus", p, "--crossings"], args].concat());
        let all = v["crossings"].as_array().unwrap();
        assert_eq!((all.len(), &all[0]["name"]), (1, &Value::from(name)));
        all[0]["value"].as_f64().unwrap()
    };
    let (slow, high) = (
        limit(&["--speed=2:8:4"], "phugoid"),
        limit(&["--speed=4:40:10", "--level"], "dutch_roll"),
    );
    assert!(
        words.contains(&format!("Its limit, {slow:.2} m/s,")),
        "{slow}"
    );
    assert!(
        words.contains(&format!("the Dutch roll at {high:.1} m/s,")),
        "{high}"
    );
    // The density that holds the weight at the same state: as 1 / V^2.
    let built = file_case_system(&path, 1, &CaseSetup::default());
    let inputs = built.unwrap_or_else(|e| panic!("{e}")).case.inputs;
    let (v, rho) = (inputs.parval[ip::VEE], inputs.parval[ip::RHO]);
    assert!(words.contains(&format!("trimmed at {v:.3} m/s")), "{v}");
    let thin = volar_dyn::locus::level_density(&inputs, high, inputs.parval[ip::CL]);
    assert!(
        (thin / (rho * (v / high).powi(2)) - 1.0).abs() < 0.03,
        "{thin} {rho}"
    );
    assert!(
        words.contains(&format!("density of {thin:.3} kg/m^3")),
        "{thin}"
    );
    let quarter = (3.0 / v).powi(2);
    assert!((quarter - 0.25).abs() < 0.04, "{quarter}");
}

/// The limit that docs/cli-recipes.md reads off its own command.
#[test]
fn the_recipe_has_the_programs_number() {
    let path = sample("plane.avl");
    let line = "volar locus plane.avl --control elevator --loop q=0:0.1:2 --degrees --crossings -q";
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    assert!(page.contains(&format!("$ {line}\n")));
    let args: Vec<&str> = line.split(' ').skip(1).collect();
    let args: Vec<&str> = args
        .iter()
        .map(|a| {
            if *a == "plane.avl" {
                path.to_str().unwrap()
            } else {
                *a
            }
        })
        .collect();
    let said = text(&args);
    let last = said.lines().last().unwrap();
    let gain = last
        .strip_prefix("# the phugoid turns unstable at gain ")
        .and_then(|s| s.split(',').next())
        .unwrap_or_else(|| panic!("{last}"));
    let gain = format!("{:.4}", gain.parse::<f64>().unwrap());
    let words = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let told =
        format!("the phugoid turns unstable at {gain} degrees of elevator per degree per second");
    assert!(words.contains(&told), "{gain}");
}

/// The lines under the table are the JSON's crossings, and `volar locus`
/// without the option prints none.
#[test]
fn the_text_says_the_same() {
    for (file, flag, extra, (from, to, count), found) in CASES {
        let path = sample(file);
        let sweep = format!("{flag}{from}:{to}:{count}");
        let base = [&["locus", path.to_str().unwrap(), &sweep, "-q"][..], extra].concat();
        let table = text(&base);
        let all = text(&[&base[..], &["--crossings"]].concat());
        let under = all.strip_prefix(&table).expect("the same table first");
        // Then where two modes are one (T3164): tests/locus_meetings.rs.
        let (under, met): (Vec<&str>, Vec<&str>) =
            (under.split_inclusive('\n')).partition(|l| !l.contains("two real modes"));
        let under = under.concat();
        assert!(all.ends_with(&met.concat()));
        let v = text(&[&base[..], &["--crossings", "--json"]].concat());
        let v: Value = serde_json::from_str(&v).unwrap();
        if found == 0 {
            assert_eq!(under, "# no mode turns unstable or stable\n");
            continue;
        }
        let lines: Vec<String> = v["crossings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let name = c["name"].as_str().unwrap().replace('_', " ");
                let name = name
                    .replace("dutch", "Dutch")
                    .replace("roll spiral", "roll-spiral");
                format!(
                    "# the {name} turns {} at {} {:.6e}, omega {:.6e}\n",
                    c["turns"].as_str().unwrap(),
                    v["parameter"].as_str().unwrap(),
                    c["value"].as_f64().unwrap(),
                    c["frequency"].as_f64().unwrap()
                )
            })
            .collect();
        assert_eq!(under, lines.concat());
    }
}

/// Systems whose crossings are known: roots on the diagonal and a pair.
#[test]
fn known_crossings_are_found() {
    let path = sample("bd.avl");
    let built = file_case_system(&path, 1, &CaseSetup::default());
    let inputs = built.unwrap_or_else(|e| panic!("{e}")).case.inputs;
    let solves = Cell::new(0);
    // Each real root and pair (its frequency) with its real part at x.
    let search =
        |values: &[f64], reals: &[&dyn Fn(f64) -> f64], pairs: &[(f64, &dyn Fn(f64) -> f64)]| {
            solves.set(0);
            locus_crossings(values, |x| {
                solves.set(solves.get() + 1);
                let mut a = [[0.0; NSYS]; NSYS];
                for (k, re) in reals.iter().enumerate() {
                    a[k][k] = re(x);
                }
                for (k, (w, re)) in pairs.iter().enumerate() {
                    let i = reals.len() + 2 * k;
                    (a[i][i], a[i + 1][i + 1]) = (re(x), re(x));
                    (a[i][i + 1], a[i + 1][i]) = (*w, -*w);
                }
                Ok((a, inputs.clone()))
            })
            .unwrap()
        };
    let near = |got: &[LocusCrossing], want: &[(f64, f64, bool)]| {
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (g, (value, w, turns)) in got.iter().zip(want) {
            assert!((g.value - value).abs() <= 2e-11, "{g:?} {value}");
            assert!((g.frequency - w).abs() <= 1e-9, "{g:?} {w}");
            assert_eq!(g.destabilizing, *turns, "{g:?}");
        }
    };
    // Three in one interval, one of them a pair, found in the sweep's order,
    // and one that comes back in the next one.
    let reals: [&dyn Fn(f64) -> f64; 2] = [&|x| x - 0.3, &|x| (x - 0.55) * (12.5 - x)];
    let pairs: [(f64, &dyn Fn(f64) -> f64); 1] = [(2.0, &|x| x - 0.7)];
    let got = search(&[0.0, 10.0, 20.0], &reals, &pairs);
    let up = [(0.3, 0.0, true), (0.55, 0.0, true), (0.7, 2.0, true)];
    near(&got, &[&up[..], &[(12.5, 0.0, false)]].concat());
    assert!(solves.get() < 120, "{} systems", solves.get());
    let got = search(&[20.0, 10.0, 0.0], &reals, &pairs);
    let down: Vec<_> = up.iter().rev().map(|c| (c.0, c.1, false)).collect();
    near(&got, &[&[(12.5, 0.0, true)][..], &down].concat());
    // Two that undo each other between two values are not looked for, and a
    // value between them shows both.
    let reals: [&dyn Fn(f64) -> f64; 1] = [&|x| (x - 1.0) * (2.0 - x)];
    near(&search(&[0.0, 3.0], &reals, &[]), &[]);
    let both = [(1.0, 0.0, true), (2.0, 0.0, false)];
    near(&search(&[0.0, 1.5, 3.0], &reals, &[]), &both);
    // T3446: beside a third one whose search falls between the two they are seen,
    // the other way about too.
    for third in [0.2, 0.4] {
        let reals: [&dyn Fn(f64) -> f64; 2] = [reals[0], &|x| x - third];
        let mut all = [&both[..], &[(third, 0.0, true)]].concat();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        near(&search(&[0.0, 3.0], &reals, &[]), &all);
        // Three times the halvings to 1e-12, and the names.
        assert!(solves.get() < 150, "{} systems", solves.get());
        let back: Vec<_> = all.iter().rev().map(|c| (c.0, c.1, !c.2)).collect();
        near(&search(&[3.0, 0.0], &reals, &[]), &back);
    }
    // A mode that only touches the axis, one value, and none at all.
    near(
        &search(&[0.0, 1.0, 3.0], &[&|x| -(x - 1.0) * (x - 1.0)], &[]),
        &[],
    );
    near(&search(&[1.0], &reals, &[]), &[]);
    near(&search(&[], &reals, &[]), &[]);
    // A refusal between the rows is the search's.
    let refused = locus_crossings(&[0.0, 1.0], |x| {
        let mut a = [[0.0; NSYS]; NSYS];
        a[0][0] = x - 0.5;
        match x {
            0.5 => Err(LocusError::NoLift(x)),
            _ => Ok((a, inputs.clone())),
        }
    });
    assert_eq!(refused, Err(LocusError::NoLift(0.5)));
}

#[test]
fn crossings_as_text() {
    use volar_dyn::ModeName::{DutchRoll, RollSpiral};
    assert_eq!(
        crossings_text("mass", &[]),
        "# no mode turns unstable or stable\n"
    );
    let c = |value, frequency, name, destabilizing| LocusCrossing {
        value,
        frequency,
        name,
        destabilizing,
    };
    let all = [
        c(1.5, 2.0, Some(DutchRoll), true),
        c(-2.25, 0.0, None, false),
        c(3.0, 0.5, Some(RollSpiral), false),
    ];
    assert_eq!(
        crossings_text("gain", &all),
        "# the Dutch roll turns unstable at gain 1.500000e0, omega 2.000000e0\n\
         # the mode turns stable at gain -2.250000e0, omega 0.000000e0\n\
         # the roll-spiral turns stable at gain 3.000000e0, omega 5.000000e-1\n"
    );
}

#[test]
fn trim_each_has_no_crossings() {
    let p = sample("bd.avl");
    let out = volar(&[
        "locus",
        p.to_str().unwrap(),
        "--speed=3:8:3",
        "--polars=a.polars",
        "--trim-each",
        "--crossings",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let said = String::from_utf8(out.stderr).unwrap();
    let want = "error: the argument '--trim-each' cannot be used with '--crossings'\n";
    assert!(said.starts_with(want), "{said}");
}
