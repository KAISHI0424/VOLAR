//! T3788: `volar stall --at-speed`: the state is the one that `--at-cl` finds
//! at the lift coefficient of level flight worked out by hand, in the units of
//! the run case and in those of a mass file; what is missing for it is told.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::workspace_root;

/// vanilla.avl with its run cases (mass 100, gravity 10, density 0.2) and a
/// polar that stalls at 14 deg on its wing.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-stall-at-speed-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let runs = workspace_root().join("reference/avl-3.52/runs");
    for f in ["vanilla.avl", "vanilla.run", "sd7037.dat"] {
        std::fs::copy(runs.join(f), dir.join(f)).unwrap();
    }
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    std::fs::copy(polar, dir.join("stall.csv")).unwrap();
    let side = "Wing, 1, stall.csv\nWing, 2, stall.csv\n";
    std::fs::write(dir.join("vanilla.polars"), side).unwrap();
    dir
}

/// vanilla.run as `name` with `edit` on every line, which leaves it out where
/// it gives none.
fn edited(dir: &Path, name: &str, edit: impl Fn(&str) -> Option<String>) {
    let text = std::fs::read(dir.join("vanilla.run")).unwrap();
    let text = String::from_utf8(text).unwrap();
    let lines: Vec<String> = text.lines().filter_map(edit).collect();
    std::fs::write(dir.join(name), lines.join("\n") + "\n").unwrap();
}

/// Whether `line` of a run file gives the parameter `name`.
fn gives(line: &str, name: &str) -> bool {
    line.trim_start().starts_with(name) && line.contains('=') && !line.contains("->")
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

/// The lines of `err` with "CL ... at alpha" or why no angle has it.
fn lift_lines(err: &str) -> Vec<&str> {
    let own = |l: &&str| l.contains(" at alpha ") && l.contains("Cm ");
    let none = |l: &&str| l.contains("no angle given carries it");
    err.lines().filter(|l| own(l) || none(l)).collect()
}

/// The sample's reference area, and a foot.
const SREF: f64 = 9.0;
const FOOT: f64 = 0.3048;

#[test]
fn the_angle_is_that_of_the_lift_by_hand_in_both_unit_systems() {
    let dir = folder("units");
    let of_case = |line: &str| {
        let bank = gives(line, "bank").then(|| " bank      =   30.0000".to_string());
        Some(bank.unwrap_or_else(|| line.to_string()))
    };
    edited(&dir, "banked.run", of_case);
    // The polars' Reynolds numbers need the run case's own density.
    let no_mass = |line: &str| {
        let gone = gives(line, "mass") || gives(line, "grav.acc.");
        let density = gives(line, "density").then(|| " density = 1.225".to_string());
        (!gone).then(|| density.unwrap_or_else(|| line.to_string()))
    };
    edited(&dir, "plain.run", no_mass);
    // Ten kilograms of an airplane drawn in feet, in SI units.
    let mass = "Lunit = 0.3048 m\nMunit = 1 kg\nTunit = 1 s\ng = 9.81\nrho = 1.1\n10 0 0 0 1 1 1\n";
    std::fs::write(dir.join("feet.mass"), mass).unwrap();
    let flat = 2.0 * 100.0 * 10.0 / (0.2 * SREF);
    let banked = flat / 30f64.to_radians().cos();
    let feet = 2.0 * 10.0 * 9.81 / (1.225 * SREF * FOOT * FOOT);
    // The run case's own mass, gravity and density come first (T3788), as
    // trim's --velocity takes them; the lengths are the mass file's then.
    let own_in_feet = flat / (FOOT * FOOT);
    for (more, speeds, over) in [
        (&["--control=elevator=0"][..], [35.0, 60.0], flat),
        (
            &["--case=4", "--cm-zero=elevator", "--induced-drag"],
            [36.0, 50.0],
            flat,
        ),
        (&["--run=banked.run"], [38.0, 60.0], banked),
        (&["--run=plain.run", "--mass=feet.mass"], [15.0, 20.0], feet),
        (&["--mass=feet.mass"], [120.0, 150.0], own_in_feet),
        (&["--control=flap=0,10"], [40.0, 50.0], flat),
        (&["--cg=0.5,0.6"], [40.0, 60.0], flat),
    ] {
        let base = [&["--alpha=-6:12:10"][..], more].concat();
        let speeds = speeds.map(|v| v.to_string());
        let [a, b] = &speeds;
        let (mut got, err) = stall(
            &dir,
            &[&base[..], &[&format!("--at-speed={a},{b}")]].concat(),
        );
        // The lifts by hand, near enough for the same line of `--at-cl`.
        let of = |v: &String| over / v.parse::<f64>().unwrap().powi(2);
        let lifts = format!("--at-cl={},{}", of(a), of(b));
        let (mut want, own) = stall(&dir, &[&base[..], &[&lifts]].concat());
        let mut rows = ["deflections", "places"].into_iter();
        let rows = rows.find(|key| got.get(key).is_some());
        let count = rows.map_or(1, |key| got[key].as_array().unwrap().len());
        for table in 0..count {
            let at = |v: &mut Value, key: &str| -> Vec<Value> {
                let v = match rows {
                    Some(rows) => &mut v[rows][table],
                    None => v,
                };
                let all = v.as_object_mut().unwrap().remove(key).unwrap();
                all.as_array().unwrap().clone()
            };
            let (got, want) = (at(&mut got, "at_speed"), at(&mut want, "at_CL"));
            assert_eq!((got.len(), want.len()), (2, 2));
            for ((got, want), speed) in got.iter().zip(&want).zip(&speeds) {
                let mut got = got.as_object().unwrap().clone();
                let own = got.remove("speed").unwrap().as_f64().unwrap();
                assert_eq!(own, speed.parse::<f64>().unwrap());
                assert_eq!(got["message"], Value::Null, "{more:?} {own}");
                let want = want.as_object().unwrap();
                let keys = |v: &serde_json::Map<String, Value>| {
                    v.keys().cloned().collect::<std::collections::BTreeSet<_>>()
                };
                assert_eq!(keys(&got), keys(want));
                for (key, value) in want {
                    let (got, want) = (got[key].as_f64(), value.as_f64());
                    let off = got.unwrap_or(0.0) - want.unwrap_or(0.0);
                    let bound = if key == "CL" { 1e-14 } else { 1e-7 };
                    assert!(off.abs() < bound, "{more:?} {own} {key}: {off:e}");
                }
            }
        }
        assert_eq!(got, want, "{more:?}: the rest unchanged");
        // One line each, that of `--at-cl` with the speed before the lift.
        let (got, want) = (lift_lines(&err), lift_lines(&own));
        assert_eq!(got.len(), 2 * count, "{err}");
        for (k, (got, want)) in got.iter().zip(want).enumerate() {
            let speed = &speeds[k % 2];
            let cl = want.rfind("CL ").unwrap();
            let want = format!("{}at speed {speed}: {}", &want[..cl], &want[cl..]);
            assert_eq!(*got, want);
        }
        let quiet = |err: &str| err.lines().count();
        assert_eq!(quiet(&err), quiet(&own), "{err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The lift coefficient is the one that `volar trim --velocity` trims to.
#[test]
fn the_lift_is_the_trims() {
    let dir = folder("trim");
    let (got, _) = stall(&dir, &["--alpha=0:8:3", "--case=2", "--at-speed=45"]);
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["trim", "vanilla.avl", "--case=2", "--velocity=45", "--json"])
        .output()
        .unwrap();
    let trim: Value = serde_json::from_slice(&out.stdout).unwrap();
    let cl = trim["cases"][0]["totals"]["CL"].as_f64().unwrap();
    let own = got["at_speed"]["CL"].as_f64().unwrap();
    assert!((cl - own).abs() < 1e-9, "{cl} {own}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3808: with polars at two Reynolds numbers the state of a speed is that of
/// the run case flown at it, with the lift of level flight there.
#[test]
fn the_polars_are_those_of_the_speeds_own_reynolds_numbers() {
    let dir = folder("reynolds");
    let one = std::fs::read_to_string(dir.join("stall.csv")).unwrap();
    // Less lift and more drag at the lower Reynolds number.
    let mut two = String::from("re,mach,alpha,cl,cd,cm\n");
    for (re, lift, drag) in [("2e5", 0.9, 1.5), ("8e5", 1.1, 1.0)] {
        for row in one.lines().skip(1) {
            let of: Vec<&str> = row.split(',').collect();
            let times = |k: usize, by: f64| of[k].parse::<f64>().unwrap() * by;
            let (cl, cd) = (times(3, lift), times(4, drag));
            two += &format!("{re},0,{},{cl},{cd},{}\n", of[2], of[5]);
        }
    }
    std::fs::write(dir.join("stall.csv"), two).unwrap();
    let speeds = ["30.8633", "36", "45", "90"];
    // Light enough to fly at the run case's own speed.
    let light = |line: &str| {
        let own = gives(line, "mass").then(|| " mass = 80.0".to_string());
        Some(own.unwrap_or_else(|| line.to_string()))
    };
    edited(&dir, "light.run", light);
    std::fs::rename(dir.join("light.run"), dir.join("vanilla.run")).unwrap();
    let level = |v: &str| 2.0 * 80.0 * 10.0 / (0.2 * SREF) / v.parse::<f64>().unwrap().powi(2);
    for more in [
        &["--control=elevator=0"][..],
        &["--cm-zero=elevator", "--induced-drag"],
        &["--case=3", "--cg=0.5,0.6"],
    ] {
        let base = [&["--alpha=-6:14:11"][..], more].concat();
        let asked = format!("--at-speed={}", speeds.join(","));
        let (mut got, err) = stall(&dir, &[&base[..], &[&asked]].concat());
        // Its own Reynolds numbers read past the tables at the highest speed.
        let past: Vec<&str> = (err.lines())
            .filter(|l| l.contains("tables' Reynolds numbers"))
            .collect();
        assert_eq!(past.len(), 1, "{err}");
        let start = "volar stall: warning: section polars read past their tables' Reynolds \
                     numbers at speed 90 on strips ";
        assert!(past[0].starts_with(start), "{}", past[0]);
        let places = got.get("places").is_some();
        let count = if places { 2 } else { 1 };
        let at = |v: &mut Value, table: usize, key: &str| {
            let v = if places { &mut v["places"][table] } else { v };
            v.as_object_mut().unwrap().remove(key).unwrap()
        };
        let mut found = Vec::new();
        for table in 0..count {
            found.push(at(&mut got, table, "at_speed"));
        }
        let (alone, _) = stall(&dir, &base);
        assert_eq!(got, alone, "{more:?}: the curve stays the run case's");
        for (k, speed) in speeds.iter().enumerate() {
            let flown = |line: &str| {
                let own = gives(line, "velocity").then(|| format!(" velocity = {speed}"));
                Some(own.unwrap_or_else(|| line.to_string()))
            };
            edited(&dir, "flown.run", flown);
            let cl = format!("--at-cl={}", level(speed));
            let (mut want, _) = stall(&dir, &[&base[..], &["--run=flown.run", &cl]].concat());
            let (mut still, _) = stall(&dir, &[&base[..], &[&cl]].concat());
            for (table, found) in found.iter().enumerate() {
                let got = found[k].as_object().unwrap();
                assert_eq!(got["speed"], json!(speed.parse::<f64>().unwrap()));
                let (want, still) = (
                    at(&mut want, table, "at_CL"),
                    at(&mut still, table, "at_CL"),
                );
                assert_eq!(got["message"], Value::Null, "{more:?} {speed}");
                assert_eq!(got.len(), want.as_object().unwrap().len() + 1);
                for (key, value) in want.as_object().unwrap() {
                    let off = got[key].as_f64().unwrap_or(0.0) - value.as_f64().unwrap_or(0.0);
                    assert!(off.abs() < 1e-7, "{more:?} {speed} {key}: {off:e}");
                }
                // The run case's own polars give another angle, but at its own speed
                // (a small one at the light lift of the highest).
                let off = got["alpha"].as_f64().unwrap() - still["alpha"].as_f64().unwrap();
                let same = if k == 0 { 0.0..1e-7 } else { 1e-4..5.0 };
                assert!(same.contains(&off.abs()), "{more:?} {speed}: {off}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4017: with polars at several Mach numbers the state of a speed is that of
/// the run case flown at it whose side file has the one of its Mach number, on
/// the line between the two beside it or the last one past them.
#[test]
fn the_polars_are_those_of_the_speeds_own_mach_number() {
    let dir = folder("mach");
    let one = std::fs::read_to_string(dir.join("stall.csv")).unwrap();
    // The lift and the drag at each Mach number, as parts of the polar's.
    let sets = [(0.1, 1.1, 1.0), (0.3, 1.0, 1.2), (0.6, 0.8, 1.9)];
    let polars = |sets: &[(f64, f64, f64)]| {
        let mut text = String::from("re,mach,alpha,cl,cd,cm\n");
        // The same at every Reynolds number that a strip has.
        for (mach, lift, drag) in sets {
            for re in ["1e4", "1e7"] {
                for row in one.lines().skip(1) {
                    let of: Vec<&str> = row.split(',').collect();
                    let n = |k: usize| of[k].parse::<f64>().unwrap();
                    let (cl, cd) = (n(3) * lift, n(4) * drag);
                    text += &format!("{re},{mach},{},{cl},{cd},{}\n", of[2], of[5]);
                }
            }
        }
        std::fs::write(dir.join("stall.csv"), text).unwrap();
    };
    let case = |line: &str| {
        let light = gives(line, "mass").then(|| " mass = 80.0".to_string());
        let fast = gives(line, "Mach").then(|| " Mach = 0.3".to_string());
        Some(light.or(fast).unwrap_or_else(|| line.to_string()))
    };
    edited(&dir, "fast.run", case);
    std::fs::rename(dir.join("fast.run"), dir.join("vanilla.run")).unwrap();
    let velocity = 30.8633;
    for more in [
        &["--control=elevator=0"][..],
        &["--cm-zero=elevator", "--induced-drag"],
    ] {
        let base = [&["--alpha=-6:14:11"][..], more].concat();
        polars(&sets);
        let asked = [&base[..], &["--at-speed=30.8633,36,45,70"]].concat();
        let (got, err) = stall(&dir, &asked);
        let past = "volar stall: warning: section polars read past their tables' Reynolds or Mach \
                    numbers at speed 70 on strips 1-24";
        let notes = err.lines().filter(|l| l.contains("tables' Reynolds"));
        assert_eq!(notes.collect::<Vec<_>>(), [past]);
        for (k, speed) in [velocity, 36.0, 45.0, 70.0].into_iter().enumerate() {
            let level = 2.0 * 80.0 * 10.0 / (0.2 * SREF) / (speed * speed);
            let cl = format!("--at-cl={level}");
            polars(&sets);
            let (still, _) = stall(&dir, &[&base[..], &[&cl]].concat());
            let mach = (speed / velocity * 0.3).min(0.6);
            let (a, b) = (sets[1], sets[2]);
            let t = (mach - a.0) / (b.0 - a.0);
            let mix = |a: f64, b: f64| (1.0 - t) * a + t * b;
            polars(&[(mach, mix(a.1, b.1), mix(a.2, b.2))]);
            let (want, _) = stall(&dir, &[&base[..], &[&cl]].concat());
            let got = &got["at_speed"][k];
            assert_eq!(got["message"], Value::Null, "{more:?} {speed}");
            for (key, value) in want["at_CL"].as_object().unwrap() {
                let off = got[key].as_f64().unwrap_or(0.0) - value.as_f64().unwrap_or(0.0);
                assert!(off.abs() < 1e-6, "{more:?} {speed} {key}: {off:e}");
            }
            // The drag is not that of the run case's Mach number, but at its own.
            let off = got["CDvis"].as_f64().unwrap() - still["at_CL"]["CDvis"].as_f64().unwrap();
            let same = if k == 0 { 0.0..1e-9 } else { 1e-4..0.1 };
            assert!(same.contains(&off.abs()), "{more:?} {speed}: {off}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn both_options_and_a_speed_below_the_stall() {
    let dir = folder("both");
    let base = ["--alpha=0:16:9", "--control=elevator=0"];
    let (got, err) = stall(
        &dir,
        &[&base[..], &["--at-cl=0.5", "--at-speed=20"]].concat(),
    );
    let most = got["CLmax"].clone();
    let why = format!(
        "no angle given carries it, the largest CL is {:.4} at alpha {:.4} deg; a larger angle may \
         carry it",
        most["CL"].as_f64().unwrap(),
        most["alpha"].as_f64().unwrap()
    );
    let cl = 2.0 * 100.0 * 10.0 / (0.2 * SREF) / 400.0;
    let at = &got["at_speed"];
    assert!((at["CL"].as_f64().unwrap() - cl).abs() < 1e-15);
    let mut want = json!({"speed": 20.0, "CL": 0, "alpha": null, "message": why});
    want["CL"] = at["CL"].clone();
    assert_eq!(*at, want);
    let (alone, own) = stall(&dir, &[&base[..], &["--at-cl=0.5"]].concat());
    assert_eq!(got["at_CL"], alone["at_CL"]);
    let lines = lift_lines(&err);
    assert_eq!(lines[..1], lift_lines(&own));
    assert_eq!(
        lines[1..],
        [format!("volar stall: at speed 20: CL {cl:.4}: {why}")]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_level_flight_needs_and_nothing_gives_is_told() {
    let dir = folder("needs");
    let without = |name: &str, gone: &'static [&'static str]| {
        edited(&dir, name, move |line| {
            let zero = gone.iter().find(|name| gives(line, name));
            Some(zero.map_or_else(|| line.to_string(), |name| format!(" {name} = 0.0")))
        });
    };
    without("weightless.run", &["mass"]);
    without("bare.run", &["mass", "grav.acc."]);
    without("airless.run", &["density"]);
    std::fs::write(dir.join("empty.mass"), "g = 9.81\nrho = 0\n").unwrap();
    let start = "volar stall: --at-speed: the lift of level flight needs the airplane's mass \
                 and gravity:";
    for (args, want) in [
        (
            &["--run=weightless.run", "--case=2"][..],
            "run case 2 of weightless.run has no mass above zero and there is no mass file \
             vanilla.mass",
        ),
        (
            &["--run=bare.run"],
            "run case 1 of bare.run has no mass and no gravity above zero and there is no mass file vanilla.mass",
        ),
        (
            &["--run=bare.run", "--mass=empty.mass"],
            "run case 1 of bare.run has no mass above zero and empty.mass has none either",
        ),
    ] {
        let out = output(
            &dir,
            &[args, &["--alpha=0", "--at-speed=30", "-q"]].concat(),
        );
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(err, format!("{start} {want}\n"));
        // Nothing is missing for the other numbers.
        let out = output(&dir, &[args, &["--alpha=0", "--at-cl=0.4", "-q"]].concat());
        assert_eq!(out.status.code(), Some(0), "{args:?}");
    }
    // No density or no run case leaves the polars without Reynolds numbers.
    let refused = |args: &[&str], want: &str| {
        let out = output(
            &dir,
            &[&["--alpha=0", "--at-speed=30", "-q"], args].concat(),
        );
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(err.starts_with(&format!("volar stall: {want}")), "{err}");
    };
    refused(
        &["--run=airless.run"],
        "run case 1 of airless.run: density 0 kg/m^3 is outside the ISA's 0.08803 to 1.47808 ",
    );
    std::fs::remove_file(dir.join("vanilla.run")).unwrap();
    refused(
        &[],
        "vanilla.run: can't be read; the strips' Reynolds numbers need its run cases",
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_page_quotes_the_lines() {
    let page = volar_testdata::doc_text("docs/stall.md");
    let start = "`volar stall vanilla.avl ";
    let command = &page[page.find(start).unwrap() + start.len()..];
    let args: Vec<&str> = command[..command.find('`').unwrap()].split(' ').collect();
    assert!(args.contains(&"--at-speed"));
    let dir = folder("page");
    let (_, err) = stall(&dir, &args);
    let lines = lift_lines(&err).into_iter();
    let lines: Vec<&str> = lines.map(|l| &l["volar stall: ".len()..]).collect();
    let want = format!("```text\n{}\n```", lines.join("\n"));
    assert!(page.contains(&want), "{want}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_speed_that_is_none_is_refused() {
    let dir = folder("refused");
    let number =
        |item: &str| format!("{item:?} is neither a finite number nor a range FROM:TO:COUNT");
    for (given, why) in [
        ("0", "0: a speed must be above zero".to_string()),
        ("-3", "-3: a speed must be above zero".to_string()),
        ("30,-0.0", "-0: a speed must be above zero".to_string()),
        ("-10:30:5", "-10: a speed must be above zero".to_string()),
        ("nan", number("nan")),
        ("30,", number("")),
    ] {
        let out = output(&dir, &["--alpha=0", &format!("--at-speed={given}")]);
        assert_eq!(out.status.code(), Some(2), "{given}");
        let err = String::from_utf8(out.stderr).unwrap();
        let want = format!("error: invalid value '{given}' for '--at-speed <LIST>': {why}\n");
        assert!(err.starts_with(&want), "{err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
