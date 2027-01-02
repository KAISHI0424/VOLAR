//! T4005: `volar stall --own-speed`: every state is the one of a run case
//! flown at the state's own speed, which is that of its steady glide; with
//! polars at one Reynolds number nothing but the new column changes.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::workspace_root;

/// The velocity of vanilla.run.
const VELOCITY: f64 = 30.8633;

/// vanilla.avl with its run cases (mass 100, gravity 10, density 0.2) and a
/// polar that stalls at 14 deg on its wing: with `two` at two Reynolds
/// numbers, less lift and more drag at the lower one.
fn folder(tag: &str, two: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-stall-own-speed-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let runs = workspace_root().join("reference/avl-3.52/runs");
    for f in ["vanilla.avl", "vanilla.run", "sd7037.dat"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    let one = std::fs::read_to_string(polar).unwrap();
    let mut text = String::from("re,mach,alpha,cl,cd,cm\n");
    let sets = [("1.5e5", 0.9, 1.5), ("6e5", 1.1, 1.0)];
    for (re, lift, drag) in &sets[usize::from(!two)..] {
        for row in one.lines().skip(1) {
            let of: Vec<&str> = row.split(',').collect();
            let times = |k: usize, by: f64| of[k].parse::<f64>().unwrap() * by;
            let (cl, cd) = (times(3, *lift), times(4, *drag));
            text += &format!("{re},0,{},{cl},{cd},{}\n", of[2], of[5]);
        }
    }
    std::fs::write(dir.join("stall.csv"), text).unwrap();
    let side = "Wing, 1, stall.csv\nWing, 2, stall.csv\n";
    std::fs::write(dir.join("vanilla.polars"), side).unwrap();
    dir
}

/// vanilla.run as `name` with the value of `parameter` in every case `value`.
fn edited(dir: &Path, name: &str, parameter: &str, value: &str) {
    let text = std::fs::read_to_string(dir.join("vanilla.run")).unwrap();
    let gives = |line: &str| {
        line.trim_start().starts_with(parameter) && line.contains('=') && !line.contains("->")
    };
    let of = |line: &str| match gives(line) {
        true => format!(" {parameter} = {value}"),
        false => line.to_string(),
    };
    let lines: Vec<String> = text.lines().map(of).collect();
    std::fs::write(dir.join(name), lines.join("\n") + "\n").unwrap();
}

fn output(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["stall", "vanilla.avl"])
        .args(args)
        .output()
        .unwrap()
}

/// The JSON and stderr.
fn stall(dir: &Path, args: &[&str]) -> (Value, String) {
    let out = output(dir, &[args, &["--json"]].concat());
    let err = String::from_utf8(out.stderr).unwrap();
    let json = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {err}"));
    (json, err)
}

/// That two answers are the same, numbers to `within`.
fn same(got: &Value, want: &Value, within: f64, at: &str) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            assert!((a - b).abs() <= within, "{at}: {a} {b}");
        }
        (Value::Object(a), Value::Object(b)) => {
            assert!(a.keys().eq(b.keys()), "{at}: {a:?} {b:?}");
            for (key, a) in a {
                same(a, &b[key], within, &format!("{at} {key}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}");
            for (k, (a, b)) in a.iter().zip(b).enumerate() {
                same(a, b, within, &format!("{at} {k}"));
            }
        }
        _ => assert_eq!(got, want, "{at}"),
    }
}

fn points(v: &Value) -> &Vec<Value> {
    v["points"].as_array().unwrap()
}

#[test]
fn each_state_is_that_of_a_run_case_at_its_speed() {
    let dir = folder("each", true);
    let (mut past, mut elsewhere) = (0, 0);
    for more in [
        &["--control=elevator=0", "--damping"][..],
        &["--cm-zero=elevator", "--other-drag=0.02"],
        &["--case=3", "--extend-polars"],
    ] {
        let base = [
            &["--alpha=-10:22:9", "--induced-drag", "--speed-polar"][..],
            more,
        ]
        .concat();
        let (got, err) = stall(&dir, &[&base[..], &["--own-speed"]].concat());
        let (still, _) = stall(&dir, &base);
        let (mut flown, mut other) = (0, 0);
        for (k, point) in points(&got).iter().enumerate() {
            let mut point = point.clone();
            let own = point.as_object_mut().unwrap().remove("own_speed").unwrap();
            let Some(own) = own.as_f64() else {
                assert!(point["speed"].is_null(), "{more:?} {k}: {err}");
                assert!(point["CL"].as_f64().unwrap() < 0.0);
                same(&point, &points(&still)[k], 1e-8, &format!("{more:?} {k}"));
                continue;
            };
            let speed = point["speed"].as_f64().unwrap();
            assert!((own / speed - 1.0).abs() <= 2e-10, "{own} {speed}");
            edited(&dir, "flown.run", "velocity", &own.to_string());
            let (want, _) = stall(&dir, &[&base[..], &["--run=flown.run"]].concat());
            let mut want = points(&want)[k].clone();
            // The state before it, past the stall, may be another one.
            for v in [&mut point, &mut want] {
                v.as_object_mut().unwrap().remove("warning");
            }
            flown += 1;
            // Past the stall more than one solution is there, and the states on
            // the way to it were at other speeds.
            let strips = |v: &Value| v["stalled"].as_array().unwrap().len();
            if strips(&point) > 0 {
                assert!(strips(&want) > 0);
                past += 1;
                let of = |v: &Value| v["CDind"].as_f64().unwrap();
                if (of(&point) - of(&want)).abs() > 1e-4 {
                    elsewhere += 1;
                    continue;
                }
            }
            same(&point, &want, 1e-6, &format!("{more:?} {k} at {own}"));
            let off = |key: &str| {
                let of = |v: &Value| v[key].as_f64().unwrap();
                (of(&point) - of(&points(&still)[k])).abs()
            };
            other += usize::from(off("CDvis") > 1e-4);
        }
        assert!(flown >= 5 && other >= 4, "{more:?}: {flown} {other}");
    }
    assert!(past >= 5 && elsewhere <= 1, "{past} {elsewhere}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The best glide, the least sink and the largest lift in fine steps are those
/// of a run case at the speed there too.
#[test]
fn the_fine_steps_are_at_their_own_speeds() {
    let dir = folder("fine", true);
    let more = ["--control=elevator=0", "--induced-drag", "--alpha=-4:20:13"];
    let asked = [&more[..], &["--own-speed", "--refine", "--at-cl=0.7"]].concat();
    let (got, _) = stall(&dir, &asked);
    let refined = |key: &str| {
        let of = &got[key]["refined"];
        let n = |key: &str| of[key].as_f64().unwrap();
        (n("alpha"), n("CL/CD"), n("speed"))
    };
    for key in ["best_glide", "least_sink"] {
        let (alpha, glide, speed) = refined(key);
        edited(&dir, "flown.run", "velocity", &speed.to_string());
        let alpha = format!("--alpha=0,{alpha}");
        let args = ["--control=elevator=0", "--induced-drag", "--speed-polar"];
        let (there, _) = stall(&dir, &[&args[..], &[&alpha, "--run=flown.run"]].concat());
        let p = &points(&there)[1];
        let n = |key: &str| p[key].as_f64().unwrap();
        let own = n("CL") / (n("CDvis") + n("CDind"));
        assert!((own / glide - 1.0).abs() < 1e-7, "{key}: {own} {glide}");
        assert!((n("speed") / speed - 1.0).abs() < 1e-7, "{key}");
        // At the run case's speed it is another glide.
        let (still, _) = stall(&dir, &[&args[..], &[&alpha]].concat());
        let p = &points(&still)[1];
        let n = |key: &str| p[key].as_f64().unwrap();
        let other = n("CL") / (n("CDvis") + n("CDind"));
        assert!((other / glide - 1.0).abs() > 1e-3, "{key}: {other} {glide}");
    }
    // The lift asked for, at the speed that it flies at.
    let at = &got["at_CL"];
    let (alpha, cl) = (at["alpha"].as_f64().unwrap(), at["CL"].as_f64().unwrap());
    let drag = at["CDvis"].as_f64().unwrap() + at["CDind"].as_f64().unwrap();
    let speed = (2.0 * 100.0 * 10.0 / (0.2 * 9.0) / cl.hypot(drag)).sqrt();
    edited(&dir, "flown.run", "velocity", &speed.to_string());
    let alpha = format!("--alpha=0,{alpha}");
    let args = ["--control=elevator=0", "--run=flown.run", &alpha];
    let (there, _) = stall(&dir, &args);
    let there = points(&there)[1]["CL"].as_f64().unwrap();
    assert!(
        (cl - 0.7).abs() < 1e-6 && (there - cl).abs() < 1e-6,
        "{there} {cl}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn polars_at_one_reynolds_number_get_the_column_alone() {
    let dir = folder("one", false);
    for more in [
        &["--damping", "--refine", "--speed-polar"][..],
        &[
            "--cm-zero=elevator=-20:20",
            "--speed-polar",
            "--at-speed=40",
        ],
        &["--control=flap=0,5", "--speed-polar"],
        &["--cg=0.5,0.6", "--speed-polar"],
    ] {
        let base = [&["--alpha=-10:22:9", "--induced-drag"][..], more].concat();
        let (mut got, err) = stall(&dir, &[&base[..], &["--own-speed"]].concat());
        let (want, err_without) = stall(&dir, &base);
        let tables = ["deflections", "places"];
        let tables = tables.into_iter().find(|key| got.get(key).is_some());
        let mut all = match tables {
            Some(key) => got[key].as_array_mut().unwrap().iter_mut().collect(),
            None => vec![&mut got],
        };
        let mut count = 0;
        for table in &mut all {
            for p in table["points"].as_array_mut().unwrap() {
                let own = p.as_object_mut().unwrap().remove("own_speed").unwrap();
                assert_eq!(own.is_null(), p["speed"].is_null());
                if let Some((own, speed)) = own.as_f64().zip(p["speed"].as_f64()) {
                    assert!((own / speed - 1.0).abs() < 1e-15 * 4.0, "{own} {speed}");
                }
                count += usize::from(!own.is_null());
            }
        }
        assert!(count >= 6, "{more:?}");
        assert_eq!(got, want, "{more:?}");
        // One more line says the speeds.
        let own: Vec<&str> = (err.lines())
            .filter(|l| !l.contains("polars read at each state's own speed"))
            .collect();
        assert_eq!(own, err_without.lines().collect::<Vec<_>>());
        assert_eq!(
            err.lines().count() - own.len(),
            usize::from(tables.is_none())
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each deflection of a control, and each place of the center of gravity, has
/// the rows that it has alone.
#[test]
fn several_settings_are_each_at_their_own_speeds() {
    let dir = folder("several", true);
    let base = ["--alpha=-4:20:9", "--induced-drag", "--own-speed"];
    for (list, rows, each) in [
        (
            "--control=flap=0,10",
            "deflections",
            ["--control=flap=0", "--control=flap=10"],
        ),
        ("--cg=0.4,0.7", "places", ["--cg=0.4", "--cg=0.7"]),
    ] {
        let (all, _) = stall(&dir, &[&base[..], &[list]].concat());
        for (k, one) in each.iter().enumerate() {
            let (alone, _) = stall(&dir, &[&base[..], &[*one]].concat());
            assert_eq!(all[rows][k]["points"], alone["points"], "{one}");
            assert_eq!(all[rows][k]["best_glide"], alone["best_glide"], "{one}");
        }
        assert_ne!(all[rows][0]["points"], all[rows][1]["points"]);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_column_the_line_and_the_table_edges() {
    let dir = folder("column", true);
    let base = ["--alpha=-10:14:7", "--control=elevator=0"];
    let own = [&base[..], &["--own-speed"]].concat();
    let out = output(&dir, &own);
    let (csv, err) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    assert_eq!(out.status.code(), Some(0), "{err}");
    let (v, _) = stall(&dir, &own);
    let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
    let at = rows[0].iter().position(|c| *c == "own_speed").unwrap();
    assert_eq!(rows[0][at + 1..], ["message"]);
    let mut speeds = Vec::new();
    for (row, p) in rows[1..].iter().zip(points(&v)) {
        assert_eq!(row[at].parse::<f64>().ok(), p["own_speed"].as_f64());
        speeds.extend(
            p["own_speed"]
                .as_f64()
                .map(|v| (v, p["alpha"].as_f64().unwrap())),
        );
    }
    assert_eq!((rows.len(), speeds.len()), (8, 5), "{csv}");
    // The lift falls with the angle up to the stall.
    let (first, last) = (speeds[0], speeds[speeds.len() - 1]);
    let six = |v: f64| volar_io::text::six_digits(v);
    let line = format!(
        "volar stall: polars read at each state's own speed, from {} at alpha {:.4} deg to {} at \
         alpha {:.4} deg; the 2 states without lift at the run case's {VELOCITY}",
        six(last.0),
        last.1,
        six(first.0),
        first.1
    );
    assert!(err.lines().any(|l| l == line), "{line}\n{err}");
    // The first lifting angle flies fast, past the tables' Reynolds numbers.
    assert!(first.0 > 60.0, "{first:?}");
    let note = "section polars read past their tables' edges (Reynolds or Mach number on strips ";
    assert!(err.contains(note), "{err}");
    let still = String::from_utf8(output(&dir, &base).stderr).unwrap();
    assert!(!still.contains(note), "{still}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_the_speed_needs_and_nothing_gives_is_told() {
    let dir = folder("needs", true);
    edited(&dir, "weightless.run", "mass", "0.0");
    edited(&dir, "still.run", "velocity", "0.0");
    for (args, want) in [
        (
            ["--run=weightless.run", "--case=2"],
            "the speed at each angle needs the airplane's mass and gravity: run case 2 of \
             weightless.run has no mass above zero and there is no mass file vanilla.mass",
        ),
        (
            ["--run=still.run", "--case=1"],
            "the Reynolds numbers go with the speed from the run case's, and run case 1 of \
             still.run has no velocity above zero",
        ),
    ] {
        let out = output(
            &dir,
            &[&["--alpha=0:4:3", "--own-speed"][..], &args].concat(),
        );
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0), "{err}");
        let last = err.lines().last().unwrap();
        assert_eq!(last, format!("volar stall: --own-speed: {want}"));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4009: where the glide is flown at another speed than the polars are read
/// at, by more than half, a warning says so, whatever the table.
#[test]
fn a_glide_far_from_the_run_cases_velocity_is_told_of_the_option() {
    let dir = folder("note", true);
    let base = ["--alpha=-2:14:9", "--control=elevator=0", "--induced-drag"];
    let told = |err: &str| -> Vec<String> {
        let notes = err.lines().filter(|l| l.contains("--own-speed"));
        notes.map(str::to_string).collect()
    };
    let (mut said, mut silent) = (0, 0);
    for velocity in [8.0, 20.0, 27.0, 35.0, 50.0, 58.0, 70.0] {
        edited(&dir, "flown.run", "velocity", &velocity.to_string());
        for more in [
            &["--run=flown.run"][..],
            &["--run=flown.run", "--control=flap=0,5"],
            &["--run=flown.run", "--cg=0.5,0.7"],
        ] {
            let (v, err) = stall(&dir, &[&base[..], more].concat());
            let rows = ["deflections", "places"].map(|key| v[key].as_array());
            let tables: Vec<&Value> = match rows.into_iter().flatten().next() {
                Some(rows) => rows.iter().collect(),
                None => vec![&v],
            };
            let speeds = tables.iter().flat_map(|t| {
                let of = |key: &str| t[key]["speed"].as_f64().unwrap();
                [of("best_glide"), of("least_sink")]
            });
            let speeds: Vec<f64> = speeds.collect();
            assert_eq!(speeds.len(), 2 * tables.len());
            let least = speeds.iter().copied().fold(f64::INFINITY, f64::min);
            let most = speeds.iter().copied().fold(0.0, f64::max);
            let notes = told(&err);
            if velocity > 1.5 * least || most > 1.5 * velocity {
                let six = volar_io::text::six_digits;
                let want = format!(
                    "volar stall: warning: the polars are read at the run case's velocity \
                     {velocity}, but the best glide and the least sink rate are flown at {} to \
                     {}: --own-speed reads them at each angle's own speed",
                    six(least),
                    six(most)
                );
                assert_eq!(notes, [want], "{more:?}");
                said += 1;
                // Not where they are read there, or where no glide is asked for.
                let (_, own) = stall(&dir, &[&base[..], more, &["--own-speed"]].concat());
                assert_eq!(told(&own), [""; 0]);
                let (_, lift) = stall(&dir, &[&base[..2], more].concat());
                assert_eq!(told(&lift), [""; 0]);
            } else {
                assert_eq!(notes, [""; 0], "{more:?} {velocity} {speeds:?}");
                silent += 1;
            }
        }
    }
    assert!(said >= 9 && silent >= 6, "{said} {silent}");
    // No weight, and one Reynolds number: nothing another speed would change.
    edited(&dir, "flown.run", "velocity", "70");
    std::fs::copy(dir.join("flown.run"), dir.join("vanilla.run")).unwrap();
    assert_eq!(told(&stall(&dir, &base).1).len(), 1);
    edited(&dir, "light.run", "mass", "0");
    let (v, err) = stall(&dir, &[&base[..], &["--run=light.run"]].concat());
    assert!(v["best_glide"]["CL/CD"].is_number() && v["best_glide"].get("speed").is_none());
    assert_eq!(told(&err), [""; 0]);
    let one = folder("note-one", false);
    std::fs::copy(dir.join("vanilla.run"), one.join("vanilla.run")).unwrap();
    let (v, err) = stall(&one, &base);
    assert!(v["least_sink"]["speed"].as_f64().unwrap() < 46.0);
    assert_eq!(told(&err), [""; 0]);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&one).unwrap();
}

/// T4007: the Mach number is the run case's at every angle, and a warning
/// says which ones the speeds have where that matters.
#[test]
fn the_mach_number_that_stays_is_told() {
    let dir = folder("mach", true);
    let base = ["--alpha=-2:14:9", "--control=elevator=0", "--run=fast.run"];
    let told = |err: &str| -> Vec<String> {
        let notes = err.lines().filter(|l| l.contains("Mach number"));
        let notes = notes.filter(|l| !l.contains("tables' edges"));
        notes.map(str::to_string).collect()
    };
    let (mut said, mut silent) = (0, 0);
    for mach in [0.0, 0.03, 0.1, 0.15, 0.3, 0.5] {
        edited(&dir, "fast.run", "Mach", &mach.to_string());
        for more in [&[][..], &["--control=flap=0,5"], &["--cg=0.5,0.7"]] {
            let (v, err) = stall(&dir, &[&base[..], &["--own-speed"], more].concat());
            let rows = ["deflections", "places"].map(|key| v[key].as_array());
            let tables: Vec<&Value> = match rows.into_iter().flatten().next() {
                Some(rows) => rows.iter().collect(),
                None => vec![&v],
            };
            let machs: Vec<f64> = (tables.iter().flat_map(|t| points(t)))
                .filter_map(|p| Some(p["own_speed"].as_f64()? / VELOCITY * mach))
                .collect();
            assert!(machs.len() >= 6, "{more:?}");
            let least = machs.iter().copied().fold(f64::INFINITY, f64::min);
            let most = machs.iter().copied().fold(0.0, f64::max);
            let notes = told(&err);
            let off = most - mach > 0.05 || mach - least > 0.05;
            if (most > 0.2 || mach > 0.2) && off {
                let want = format!(
                    "volar stall: warning: every angle keeps the run case's Mach number {mach}, \
                     where the states' own speeds would be at Mach {least:.2} to {most:.2}"
                );
                assert_eq!(notes, [want], "{more:?}");
                said += 1;
                let (_, plain) = stall(&dir, &[&base[..], more].concat());
                assert_eq!(told(&plain), [""; 0]);
            } else {
                assert_eq!(notes, [""; 0], "{more:?} {mach} {machs:?}");
                silent += 1;
            }
        }
    }
    assert!(said >= 6 && silent >= 6, "{said} {silent}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4007: the b737 at Mach 0.7 and 250 m/s, its weight by hand.
#[test]
fn a_b737_is_told_of_its_mach_numbers() {
    let dir = std::env::temp_dir().join(format!(
        "volar-stall-own-speed-b737-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let runs = workspace_root().join("reference/avl-3.52/runs");
    for f in ["b737.avl", "b737.run", "b737.mass", "a1.dat"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data");
    let side = data.join("polars-b737/b737.polars");
    std::fs::copy(side, dir.join("b737.polars")).unwrap();
    for f in ["root.csv", "tip.csv"] {
        std::fs::copy(data.join("polars").join(f), dir.join(f)).unwrap();
    }
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["stall", "b737.avl", "--alpha=0,4", "--own-speed", "--json"])
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {err}"));
    // The speed that carries 77146 kg on 1260 square feet.
    let area = 1260.0 * 0.3048 * 0.3048;
    let machs: Vec<f64> = (points(&v).iter())
        .map(|p| {
            let cl = p["CL"].as_f64().unwrap();
            let level = (2.0 * 77146.0 * 9.81 / (0.38 * area * cl)).sqrt();
            let own = p["own_speed"].as_f64().unwrap();
            // The drag carries a little of the weight.
            assert!(own < level && own > 0.98 * level, "{own} {level}");
            own / 250.0 * 0.7
        })
        .collect();
    assert!(machs[0] > machs[1] + 0.1, "{machs:?}");
    let note = format!(
        "volar stall: warning: every angle keeps the run case's Mach number 0.7, where the states' \
         own speeds would be at Mach {:.2} to {:.2}",
        machs[1], machs[0]
    );
    assert!(err.lines().any(|l| l == note), "{note}\n{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The lift and the drag of the wing's polar at each of these Mach numbers, as
/// parts of the one in tests/data/polars/stall.csv, at Re 1.5e5 and 6e5.
const MACHS: [(f64, [f64; 2], [f64; 2]); 3] = [
    (0.1, [0.95, 1.4], [1.15, 1.0]),
    (0.3, [0.85, 1.5], [1.0, 1.1]),
    (0.6, [0.7, 1.9], [0.8, 1.5]),
];

/// The polars of [`MACHS`] at Mach `mach`: on the line between the two beside
/// it, or those of the last one.
fn mixed(mach: f64) -> [[f64; 2]; 2] {
    let j = (1..MACHS.len() - 1).find(|&j| mach < MACHS[j].0);
    let j = j.unwrap_or(MACHS.len() - 1);
    let (a, b) = (&MACHS[j - 1], &MACHS[j]);
    let t = ((mach - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    let line = |a: [f64; 2], b: [f64; 2]| [0, 1].map(|i| (1.0 - t) * a[i] + t * b[i]);
    [line(a.1, b.1), line(a.2, b.2)]
}

/// The wing's polars as `stall.csv`, one pair of tables for each of `sets`:
/// its Mach number and what it has at the two Reynolds numbers.
fn polars(dir: &Path, sets: &[(f64, [[f64; 2]; 2])]) {
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    let one = std::fs::read_to_string(polar).unwrap();
    let mut text = String::from("re,mach,alpha,cl,cd,cm\n");
    for (mach, of_re) in sets {
        for (re, [lift, drag]) in ["1.5e5", "6e5"].iter().zip(of_re) {
            for row in one.lines().skip(1) {
                let of: Vec<&str> = row.split(',').collect();
                let n = |k: usize| of[k].parse::<f64>().unwrap();
                let (cl, cd) = (n(3) * lift, n(4) * drag);
                text += &format!("{re},{mach},{},{cl},{cd},{}\n", of[2], of[5]);
            }
        }
    }
    std::fs::write(dir.join("stall.csv"), text).unwrap();
}

/// T4011: polars given at several Mach numbers are read at that of each
/// state's own speed: the state is the one of a run case at the speed whose
/// side file has the polars of that Mach number alone.
#[test]
fn each_state_has_the_polars_of_its_mach_number() {
    let dir = folder("machs", true);
    let all = MACHS.map(|(mach, a, b)| (mach, [a, b]));
    edited(&dir, "fast.run", "Mach", "0.3");
    let fast = std::fs::read_to_string(dir.join("fast.run")).unwrap();
    std::fs::write(dir.join("vanilla.run"), fast).unwrap();
    let (mut flown, mut past, mut elsewhere, mut beyond) = (0, 0, 0, 0);
    for more in [
        &["--control=elevator=0", "--damping"][..],
        &["--cm-zero=elevator", "--other-drag=0.02"],
        &["--control=elevator=0", "--extend-polars"],
    ] {
        let base = [
            &["--alpha=-6:18:7", "--induced-drag", "--speed-polar"][..],
            more,
        ]
        .concat();
        polars(&dir, &all);
        let (got, err) = stall(&dir, &[&base[..], &["--own-speed"]].concat());
        let (still, _) = stall(&dir, &base);
        for (k, point) in points(&got).iter().enumerate() {
            let mut point = point.clone();
            let own = point.as_object_mut().unwrap().remove("own_speed").unwrap();
            let Some(own) = own.as_f64() else {
                same(&point, &points(&still)[k], 1e-8, &format!("{more:?} {k}"));
                continue;
            };
            let mach = own / VELOCITY * 0.3;
            beyond += usize::from(mach > 0.6);
            edited(&dir, "flown.run", "velocity", &own.to_string());
            // Past the last table the strips have that one, of its own Mach number.
            polars(&dir, &[(mach.min(0.6), mixed(mach))]);
            let (want, _) = stall(&dir, &[&base[..], &["--run=flown.run"]].concat());
            let mut want = points(&want)[k].clone();
            for v in [&mut point, &mut want] {
                v.as_object_mut().unwrap().remove("warning");
            }
            flown += 1;
            let strips = |v: &Value| v["stalled"].as_array().unwrap().len();
            if strips(&point) > 0 {
                assert!(strips(&want) > 0);
                past += 1;
                let of = |v: &Value| v["CDind"].as_f64().unwrap();
                if (of(&point) - of(&want)).abs() > 1e-4 {
                    elsewhere += 1;
                    continue;
                }
            }
            same(
                &point,
                &want,
                1e-6,
                &format!("{more:?} {k} at {own}: {err}"),
            );
        }
    }
    assert!(
        flown >= 15 && past >= 3 && beyond >= 1,
        "{flown} {past} {beyond}"
    );
    assert!(elsewhere <= 1, "{elsewhere} of {past}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4011: one Mach number, a run case at Mach 0 and the Karman-Tsien rule,
/// whose polars are all of Mach 0, leave the Mach number out of it.
#[test]
fn polars_of_one_mach_number_go_with_the_reynolds_number_alone() {
    let dir = folder("one-mach", true);
    let base = ["--alpha=-6:22:8", "--control=elevator=0", "--induced-drag"];
    let own = [&base[..], &["--own-speed"]].concat();
    let several = MACHS.map(|(mach, a, b)| (mach, [a, b]));
    let first = several[0].1;
    // In air at Mach 0 the polars of the least Mach number are read.
    polars(&dir, &several);
    let (got, err) = stall(&dir, &own);
    polars(&dir, &[(0.1, first)]);
    let (want, _) = stall(&dir, &own);
    assert_eq!(points(&got), points(&want), "{err}");
    // What is said of the Mach number tells the two kinds apart.
    edited(&dir, "fast.run", "Mach", "0.3");
    let fast = [&own[..], &["--run=fast.run"]].concat();
    let said = |err: &str| -> Vec<String> {
        let notes = err
            .lines()
            .filter(|l| l.contains("keeps the run case's Mach"));
        notes.map(str::to_string).collect()
    };
    let (alone, err) = stall(&dir, &fast);
    let keeps = "volar stall: warning: every angle keeps the run case's Mach number 0.3, where ";
    let one = said(&err);
    assert!(one.len() == 1 && one[0].starts_with(keeps), "{err}");
    polars(&dir, &several);
    let (each, err) = stall(&dir, &fast);
    let machs: Vec<f64> = (points(&each).iter())
        .filter_map(|p| Some(p["own_speed"].as_f64()? / VELOCITY * 0.3))
        .collect();
    let least = machs.iter().copied().fold(f64::INFINITY, f64::min);
    let most = machs.iter().copied().fold(0.0, f64::max);
    assert_eq!(
        said(&err),
        [format!(
            "volar stall: warning: the lattice keeps the run case's Mach number 0.3, where the \
             states' own speeds would be at Mach {least:.2} to {most:.2}: only the polars are read \
             at each angle's own"
        )]
    );
    assert_ne!(points(&each), points(&alone));
    // The rule takes the polars from Mach 0 to the lattice's.
    polars(&dir, &[(0.0, first)]);
    let (_, err) = stall(&dir, &[&fast[..], &["--karman-tsien"]].concat());
    assert!(said(&err)[0].starts_with(keeps), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4011: polars at several Mach numbers and one Reynolds number go with the
/// speed too, so the warning of T4009 names the option for them.
#[test]
fn several_mach_numbers_are_told_of_the_option() {
    let dir = folder("note-mach", true);
    let base = ["--alpha=-2:14:9", "--control=elevator=0", "--induced-drag"];
    edited(&dir, "flown.run", "velocity", "70");
    let text = std::fs::read_to_string(dir.join("flown.run")).unwrap();
    std::fs::write(dir.join("vanilla.run"), text).unwrap();
    edited(&dir, "fast.run", "Mach", "0.5");
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    let one = std::fs::read_to_string(polar).unwrap();
    let mut text = String::from("re,mach,alpha,cl,cd,cm\n");
    for mach in ["0.1", "0.5"] {
        for row in one.lines().skip(1) {
            let of: Vec<&str> = row.split(',').collect();
            text += &format!("6e5,{mach},{}\n", of[2..].join(","));
        }
    }
    std::fs::write(dir.join("stall.csv"), text).unwrap();
    let named = |more: &[&str]| {
        let (_, err) = stall(&dir, &[&base[..], more].concat());
        err.contains(": --own-speed reads them at each angle's own speed")
    };
    assert!(named(&["--run=fast.run"]));
    assert!(!named(&["--run=fast.run", "--own-speed"]));
    // In air at Mach 0 no speed changes them.
    assert!(!named(&[]));
    std::fs::remove_dir_all(&dir).unwrap();
}
