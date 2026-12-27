//! T3095: `volar modes --shapes`: the display shape of each mode.
//!
//! - In the JSON each state's amplitude and phase are those of the mode's own
//!   `vector`, scaled by hand and divided by the angle's, on plane, b737 and
//!   bd's cases; every other key is as without the option.
//! - Below the table a column per mode with the JSON's numbers rounded, a
//!   state that only rounding moves standing still; all else unchanged.
//! - A mode whose angle does not move has only dashes and a line saying so.

use assert_cmd::Command;
use serde_json::Value;
use volar_cli::modes_json::{STATE_NAMES, shapes_text};
use volar_dyn::eigen::{Complex, Eigenvalue, Mode};
use volar_dyn::names::mode_infos;
use volar_testdata::runs_dir;

fn volar(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(args)
        .output()
        .unwrap()
}

fn stdout(args: &[&str]) -> String {
    let out = volar(args);
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn json(args: &[&str]) -> Value {
    serde_json::from_str(&stdout(args)).unwrap()
}

const SAMPLES: [&str; 4] = ["plane.avl", "b737.avl", "supra.avl", "bd.avl"];

/// The scaled vector of a mode of the JSON, worked out here: its components
/// over the angle's as `(amplitude, phase in degrees)`.
fn by_hand(mode: &Value, over: usize, speed: f64) -> Vec<(f64, f64)> {
    let w = mode["re"]
        .as_f64()
        .unwrap()
        .hypot(mode["im"].as_f64().unwrap());
    let scaled: Vec<(f64, f64)> = mode["vector"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let f = match c["state"].as_str().unwrap() {
                "u" | "v" | "w" => 1.0 / speed,
                "p" | "q" | "r" => 1.0 / w,
                "x" | "y" | "z" => w / speed,
                _ => 1.0,
            };
            (c["re"].as_f64().unwrap() * f, c["im"].as_f64().unwrap() * f)
        })
        .collect();
    let (size, angle) = (
        scaled[over].0.hypot(scaled[over].1),
        scaled[over].1.atan2(scaled[over].0),
    );
    let one = |(re, im): &(f64, f64)| (re.hypot(*im) / size, im.atan2(*re) - angle);
    let of = |c| (one(c).0, one(c).1.to_degrees());
    scaled.iter().map(of).collect()
}

#[test]
fn the_json_has_the_vectors_own_shape() {
    let mut checked = 0;
    for file in SAMPLES {
        let plain = json(&["modes", file, "--json", "-q"]);
        let mut with = json(&["modes", file, "--json", "--shapes", "-q"]);
        for case in with["cases"].as_array_mut().unwrap() {
            let speed = case["state"]["velocity"].as_f64();
            let speed = speed.or(case["parameters"]["velocity"].as_f64()).unwrap();
            for mode in case["modes"].as_array_mut().unwrap() {
                let shape = mode.as_object_mut().unwrap().remove("shape").unwrap();
                let name = mode["name"].as_str().unwrap();
                let over = match name {
                    "short_period" | "phugoid" => "the",
                    _ => "phi",
                };
                assert_eq!(shape["over"], over, "{file} {name}");
                let at = STATE_NAMES.iter().position(|(n, _)| *n == over).unwrap();
                let hand = by_hand(mode, at, speed);
                let most = hand.iter().map(|h| h.0).fold(0.0, f64::max);
                let states = shape["states"].as_array().unwrap();
                assert_eq!(states.len(), 12);
                let mut still = Vec::new();
                for (j, (s, (amplitude, phase))) in states.iter().zip(hand).enumerate() {
                    let what = format!("{file} {name} {s} {amplitude} {phase}");
                    assert_eq!(s["state"], STATE_NAMES[j].0, "{what}");
                    let a = s["amplitude"].as_f64().unwrap();
                    assert!((a - amplitude).abs() <= 1e-12 * amplitude, "{what}");
                    // T3225: rounding has no phase.
                    if amplitude <= 1e-10 * most {
                        assert_eq!(s["phase"], Value::Null, "{what}");
                        still.push(STATE_NAMES[j].0);
                        checked += 1;
                        continue;
                    }
                    let p = s["phase"].as_f64().unwrap();
                    assert!(p > -180.0 && p <= 180.0, "{what}");
                    let apart = (p - phase) / 360.0;
                    let apart = 360.0 * (apart - apart.round());
                    assert!(apart.abs() <= 1e-9, "{what}");
                    if j == at {
                        assert_eq!((a, p), (1.0, 0.0), "{what}");
                    }
                    checked += 1;
                }
                // A symmetric airplane in level flight: its longitudinal
                // modes move no lateral state, nor these a longitudinal one.
                // (supra's `Ixy` of 7e-10 couples them by 1e-8, no rounding.)
                if ["plane.avl", "b737.avl"].contains(&file) {
                    let lateral = ["v", "p", "r", "phi", "y", "psi"];
                    still.retain(|s| lateral.contains(s) == (over == "the"));
                    assert_eq!(still.len(), 6, "{file} {name}: {still:?}");
                }
            }
        }
        assert_eq!(with, plain, "{file}: the rest is unchanged");
    }
    assert!(checked >= 12 * 8 * 3, "{checked}");
}

#[test]
fn the_table_has_a_column_per_mode() {
    for file in SAMPLES {
        let plain = stdout(&["modes", file, "--table", "-q"]);
        let with = stdout(&["modes", file, "--table", "--shapes", "-q"]);
        let v = json(&["modes", file, "--json", "--shapes", "-q"]);
        let mut rest = String::new();
        let mut blocks: Vec<Vec<&str>> = Vec::new();
        let mut inside = false;
        for line in with.lines() {
            if line.starts_with("   mode shapes: ") {
                inside = true;
                blocks.push(Vec::new());
            }
            // The block ends with the last state's row.
            if inside {
                blocks.last_mut().unwrap().push(line);
                inside = !line.starts_with("   psi ");
            } else {
                rest += line;
                rest.push('\n');
            }
        }
        assert_eq!(rest, plain, "{file}");
        let cases = v["cases"].as_array().unwrap();
        assert_eq!(blocks.len(), cases.len(), "{file}");
        for (block, case) in blocks.iter().zip(cases) {
            let modes: Vec<&Value> = case["modes"].as_array().unwrap().iter().collect();
            let once = |m: &&&Value| m["im"].as_f64().unwrap() >= 0.0;
            let modes: Vec<&Value> = modes.iter().filter(once).copied().collect();
            assert_eq!(block.len(), 2 + 2 + 12, "{file}");
            let names = block[2].to_lowercase().replace(' ', "");
            let want = modes.iter().map(|m| m["name"].as_str().unwrap());
            assert_eq!(names, want.collect::<String>().replace('_', ""), "{file}");
            for (j, line) in block[4..].iter().enumerate() {
                let mut want = vec![STATE_NAMES[j].0.to_owned()];
                for m in &modes {
                    let states = m["shape"]["states"].as_array().unwrap();
                    let size = |s: &Value| s["amplitude"].as_f64().unwrap();
                    let most = states.iter().map(size).fold(0.0, f64::max);
                    let a = size(&states[j]);
                    if a <= 1e-10 * most {
                        want.extend(["0".to_owned(), "-".to_owned()]);
                    } else {
                        let p = states[j]["phase"].as_f64().unwrap();
                        let p = format!("{p:.1}");
                        let p = p.replace("-180.0", "180.0");
                        let p = if p == "-0.0" { "0.0".into() } else { p };
                        want.extend([format!("{a:.4e}"), p]);
                    }
                }
                let got: Vec<&str> = line.split_whitespace().collect();
                assert_eq!(got, want, "{file}");
            }
        }
        // Plane's lateral states stand still in its phugoid.
        if file == "plane.avl" {
            let v = blocks[0].iter().find(|l| l.starts_with("   v ")).unwrap();
            let cells: Vec<&str> = v.split_whitespace().collect();
            assert_eq!(cells[7..9], ["0", "-"], "{v}");
        }
    }
}

/// A bank with no pitch in a mode named by its frequency, and the other way
/// round: the angle a mode is taken over may stand still.
#[test]
fn a_mode_whose_angle_stands_still() {
    let zero = Complex { re: 0.0, im: 0.0 };
    let mut vector = [zero; 12];
    // Only the speeds move, u and w alike: a mode of the longitudinal kind.
    vector[STATE_NAMES[0].1] = Complex { re: 0.6, im: 0.0 };
    vector[STATE_NAMES[1].1] = Complex { re: 0.8, im: 0.0 };
    let value = Eigenvalue { re: -1.0, im: 0.0 };
    let modes = [Mode { value, vector }];
    let infos = mode_infos(&modes, 30.0);
    let text = shapes_text(&modes, &infos, 30.0);
    let label = infos[0].name.label();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2 + 2 + 12 + 1, "{text}");
    assert_eq!(lines[3].split_whitespace().last(), Some("-"));
    for (line, (name, _)) in lines[4..].iter().zip(STATE_NAMES) {
        let cells: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(cells, [name, "-", "-"]);
    }
    assert_eq!(
        lines[16],
        format!("   {label}: its pitch angle does not move, so it has no shape")
    );
}

#[test]
fn it_needs_the_table_or_the_json() {
    let out = volar(&["modes", "plane.avl", "--shapes"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("<--json|--table>"), "{err}");
}
