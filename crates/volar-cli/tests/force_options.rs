//! T2782: OPER's force options `T`, `V` and `N` from the program:
//! `--trailing-legs`, `--no-profile-drag` and `--body-velocity`.
//!
//! - `volar solve --listing` and `volar derivs` print what AVL's sessions
//!   wrote with the options switched (tests/data/force-options), to the
//!   printed digits (`--mrf`: to 1e-12), for vanilla, plane, supra, bd and
//!   testcdcl_surface.
//! - The JSON holds the options as `force_options`, only when one is
//!   switched; stderr names them, unless `--quiet`.
//! - `volar loads --resultant` with the options sums to the solve's
//!   coefficients to 1e-12.
//! - A run case that needs trim is trimmed with them (recorded plane-trim),
//!   by `volar trim` and `volar run` too (T3101).

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{GLIBC_MATH, runs_dir, split_touching, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// The program's standard output and error, exit code 0.
fn texts(dir: &Path, args: &[&str]) -> (String, String) {
    let out = volar(dir, args);
    let [o, e] = [out.stdout, out.stderr].map(|b| String::from_utf8(b).unwrap());
    assert_eq!(out.status.code(), Some(0), "{args:?}: {e}");
    (o, e)
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    serde_json::from_str(&texts(dir, args).0).unwrap()
}

/// A folder with a sample's `.avl`, `.mass` and airfoils, without a `.run`.
fn folder(name: &str, sample: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-cli-force-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let from = entry.unwrap().path();
        let name = from.file_name().unwrap().to_str().unwrap();
        if name == format!("{sample}.avl") || name.ends_with(".dat") {
            std::fs::copy(&from, dir.join(name)).unwrap();
        }
    }
    dir
}

/// One unit of the last digit of a printed number.
fn last_digit(x: &str) -> f64 {
    let (mantissa, exp) = x.split_once('E').unwrap_or((x, "0"));
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len());
    10f64.powi(exp.parse::<i32>().unwrap() - decimals as i32)
}

/// A listing against AVL's: the same text but for numbers that are
/// round-off on both sides (and off glibc the last printed digit). The
/// machine-readable format's to 1e-12, or 1e-14 for the round-off a small
/// number keeps of the terms of order 1 it is the difference of.
fn compare(avl: &str, ours: &str, at: &str) {
    let full = avl.lines().nth(1) == Some("VERSION 1.0");
    assert_eq!(avl.lines().count(), ours.lines().count(), "{at}");
    for (a, o) in avl.lines().zip(ours.lines()).filter(|(a, o)| a != o) {
        let words = |l: &str| -> Vec<String> {
            let l = l.replace('=', "= ");
            let w: Vec<&str> = l.split_whitespace().collect();
            split_touching(&w).iter().map(|s| s.to_string()).collect()
        };
        let (wa, wo) = (words(a), words(o));
        assert_eq!(wa.len(), wo.len(), "{at}\nAVL:   {a}\nVOLAR: {o}");
        for (x, y) in wa.iter().zip(&wo).filter(|(x, y)| x != y) {
            let near = match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(p), Ok(q)) => {
                    (p.abs() < 1e-9 && q.abs() < 1e-9)
                        || (full && (p - q).abs() <= (1e-12 * p.abs()).max(1e-14))
                        || (!GLIBC_MATH && (p - q).abs() <= 1.01 * last_digit(x))
                }
                _ => false,
            };
            assert!(near, "{at}: {x} vs {y}\nAVL:   {a}\nVOLAR: {o}");
        }
    }
}

/// The run case of a recorded session: its angles and rates set directly,
/// the reference point and drag the `.avl` file's.
fn run_file(dir: &Path, sample: &str, values: [f64; 5], controls: &[(&str, f64)]) {
    let names = ["alpha", "beta", "pb/2V", "qc/2V", "rb/2V"];
    let mut text = String::from(
        "\n ---------------------------------------------\n Run case  1:   -unnamed-\n\n",
    );
    for (n, v) in names.iter().zip(values) {
        text += &format!(" {n:12} ->  {n:11} = {v}\n");
    }
    for (n, v) in controls {
        text += &format!(" {n:12} ->  {n:11} = {v}\n");
    }
    let bytes = std::fs::read(dir.join(format!("{sample}.avl"))).unwrap();
    let avl = volar_geom::input::load_avl_bytes(&bytes, dir).unwrap();
    let [x, y, z] = avl.header.xyz_ref;
    text += &format!("\n X_cg = {x}\n Y_cg = {y}\n Z_cg = {z}\n");
    text += &format!(" CDo = {}\n", avl.header.cdp_used());
    std::fs::write(dir.join(format!("{sample}.run")), text).unwrap();
}

const LEGS: &str = "--trailing-legs";
const NO_DRAG: &str = "--no-profile-drag";
const BODY: &str = "--body-velocity";

#[test]
fn listings_are_avls_with_the_options_switched() {
    let rates = [4.0, 3.0, 0.04, 0.01, -0.02];
    let pitching = [4.0, 0.0, 0.0, 0.1, 0.0];
    let (mut files, mut full) = (0, 0);
    // (session, control deflections, design variable, (file prefix, options))
    type Session<'a> = (
        &'a str,
        [f64; 5],
        &'a [(&'a str, f64)],
        &'a [&'a str],
        &'a [(&'a str, &'a [&'a str])],
    );
    let sessions: [Session; 5] = [
        (
            "vanilla-legs",
            rates,
            &[
                ("flap", 0.0),
                ("aileron", 0.0),
                ("elevator", 0.0),
                ("rudder", 0.0),
            ],
            &[],
            &[("t", &[LEGS])],
        ),
        (
            "plane-legs",
            rates,
            &[("aileron", 3.0), ("elevator", -2.0), ("rudder", 4.0)],
            &[],
            &[("t", &[LEGS])],
        ),
        (
            "supra-design",
            rates,
            &[
                ("flap", 3.0),
                ("aileron", 0.0),
                ("elevator", 0.0),
                ("rudder", 0.0),
            ],
            &["--design", "twist=1.5"],
            &[("t", &[LEGS])],
        ),
        (
            "bd-forces",
            rates,
            &[("elevator", 3.0), ("rudder", -2.0)],
            &[],
            &[
                ("d", &[]),
                ("n", &[BODY]),
                ("nt", &[BODY, LEGS]),
                ("tv", &[LEGS]),
                ("tvb", &[LEGS]),
            ],
        ),
        (
            "testcdcl_surface-drag",
            pitching,
            &[],
            &[],
            &[
                ("off", &[NO_DRAG]),
                ("offt", &[NO_DRAG, LEGS]),
                ("t", &[LEGS]),
            ],
        ),
    ];
    for (session, values, controls, design, sets) in sessions {
        let sample = session.split('-').next().unwrap();
        let data = workspace_root()
            .join("tests/data/force-options")
            .join(session);
        let dir = folder(session, sample);
        run_file(&dir, sample, values, controls);
        let avl = format!("{sample}.avl");
        for (prefix, options) in sets {
            for listing in ["ft", "st", "sm", "sb", "fn", "fs", "hm", "vm"] {
                let file = data.join(format!("{prefix}-{listing}.lst"));
                let Ok(want) = std::fs::read_to_string(&file) else {
                    continue;
                };
                let at = format!("{session} {prefix} {listing}");
                // Some sessions wrote AVL's machine-readable format.
                if want.lines().nth(1) == Some("VERSION 1.0") {
                    let out = dir.join(prefix);
                    if !out.exists() {
                        let out = out.to_str().unwrap();
                        let mut args = vec!["solve", &avl, "-q", "--mrf", out];
                        args.extend(design);
                        args.extend(*options);
                        texts(&dir, &args);
                    }
                    match std::fs::read_to_string(out.join(format!("{listing}-1.txt"))) {
                        Ok(ours) => {
                            compare(&want, &ours, &at);
                            full += 1;
                        }
                        Err(_) => assert!(["hm", "vm"].contains(&listing), "{at}"),
                    }
                    continue;
                }
                let mut args = vec!["solve", &avl, "-q", "--listing", listing];
                args.extend(design);
                args.extend(*options);
                compare(&want, &texts(&dir, &args).0, &at);
                files += 1;
                let command = match listing {
                    "st" => &["derivs"][..],
                    "sb" => &["derivs", "--body"],
                    "sm" => &["derivs", "--mixed"],
                    _ => continue,
                };
                let mut args = command.to_vec();
                args.extend([avl.as_str(), "-q"]);
                args.extend(design);
                args.extend(*options);
                compare(&want, &texts(&dir, &args).0, &at);
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    assert_eq!(files, 8 + 8 + 8 + 1 + 8 + 5);
    assert_eq!(full, 6 + 6 + 1 + 4 + 4);
}

#[test]
fn the_note_and_the_json_name_what_is_switched() {
    let dir = folder("note", "bd");
    let legs = "the trailing legs' forces (OPER's option T)";
    let drag = "no profile drag (V)";
    let body = "the bodies' velocity at the bound legs (N)";
    for (options, words, [t, drag_on, n]) in [
        (&[LEGS][..], vec![legs], [true, true, false]),
        (&[NO_DRAG], vec![drag], [false, false, false]),
        (&[BODY], vec![body], [false, true, true]),
        (
            &[BODY, NO_DRAG, LEGS],
            vec![legs, drag, body],
            [true, false, true],
        ),
        (&[], vec![], [false, true, false]),
    ] {
        let commands = [
            &["solve"][..],
            &["trim"],
            &["derivs"],
            &["loads", "--q", "2"],
        ];
        for command in commands {
            let mut args = command.to_vec();
            args.insert(1, "bd.avl");
            args.extend(options);
            let note = if words.is_empty() {
                String::new()
            } else {
                format!("volar {}: note: with {}\n", command[0], words.join(", "))
            };
            assert_eq!(texts(&dir, &args).1, note, "{args:?}");
            args.push("-q");
            assert_eq!(texts(&dir, &args).1, "", "{args:?}");
            args.push("--json");
            let v = json(&dir, &args);
            let want = serde_json::json!({
                "trailing_legs": t, "profile_drag": drag_on, "body_velocity": n,
            });
            let want = (!options.is_empty()).then_some(&want);
            assert_eq!(v.get("force_options"), want, "{args:?}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// plane's own run case, trimmed with the trailing legs' forces: the state is
/// the one AVL's session reached (its alpha and elevator after `T` and `X`),
/// not the default options'.
#[test]
fn a_case_is_trimmed_with_the_options() {
    let dir = folder("trim", "plane");
    for ext in ["run", "mass"] {
        let name = format!("plane.{ext}");
        std::fs::copy(runs_dir().join(&name), dir.join(&name)).unwrap();
    }
    let log = workspace_root().join("tests/data/force-options/plane-trim.log");
    let log = std::fs::read_to_string(log).unwrap();
    let from = log.find(" Vortex Lattice Output").unwrap();
    let listing = |text: &str| -> Vec<String> {
        let lines = text.lines().skip_while(|l| !l.contains("Run case:"));
        let lines = lines.take_while(|l| !l.starts_with(" ----"));
        lines.map(|l| l.trim_end().to_string() + "\n").collect()
    };
    let want = listing(&log[from..]).concat();
    assert!(want.contains("elevator"), "{want}");
    let ours = texts(&dir, &["solve", "plane.avl", "-q", LEGS]).0;
    compare(&want, &listing(&ours).concat(), "plane-trim");
    let plain = texts(&dir, &["solve", "plane.avl", "-q"]).0;
    assert_ne!(listing(&plain), listing(&ours));
    // T3101: the same trim by the commands named for it.
    let trim = texts(&dir, &["trim", "plane.avl", "-q", LEGS]).0;
    compare(&want, &listing(&trim).concat(), "plane-trim");
    let run = texts(&dir, &["run", "plane.run", "-q", LEGS]).0;
    compare(&want, &listing(&run).concat(), "plane-trim");
    for options in [
        &[LEGS][..],
        &[NO_DRAG],
        &[BODY],
        &[LEGS, NO_DRAG, BODY],
        &[],
    ] {
        let with = |start: &[&str]| json(&dir, &[start, options, &["--json", "-q"]].concat());
        let solved = with(&["solve", "plane.avl"]);
        for other in [with(&["trim", "plane.avl"]), with(&["run", "plane.run"])] {
            assert_eq!(
                other["force_options"], solved["force_options"],
                "{options:?}"
            );
            for key in ["state", "totals", "controls", "surfaces"] {
                assert_eq!(
                    other["cases"][0][key], solved["cases"][0][key],
                    "{options:?} {key}"
                );
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_the_options_do_not_go_with_is_refused() {
    let dir = folder("refused", "bd");
    std::fs::write(dir.join("bd.polars"), "WING, 1, x.csv\n").unwrap();
    for args in [
        &["solve", "--convergence", LEGS][..],
        &["solve", "--convergence", NO_DRAG],
        &["solve", "--convergence", BODY],
        &["solve", "--polars", "bd.polars", "--decamber", LEGS],
        &["solve", "--polars", "bd.polars", "--decamber", BODY],
        &["solve", "--polars", "bd.polars", NO_DRAG],
        &["trim", "--polars", "bd.polars", NO_DRAG],
        &["run", "--polars", "bd.polars", NO_DRAG],
        &["derivs", "--polars", "bd.polars", NO_DRAG],
        &["loads", "--q", "1", "--polars", "bd.polars", NO_DRAG],
        &["hinge", LEGS],
    ] {
        let mut args = args.to_vec();
        args.insert(1, "bd.avl");
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// The loads with the options sum to the solve's coefficients.
#[test]
fn the_loads_sum_to_the_totals() {
    for (sample, options) in [
        ("testcdcl_surface", &[LEGS][..]),
        ("testcdcl_surface", &[NO_DRAG]),
        ("testcdcl_surface", &[NO_DRAG, LEGS]),
        ("bd", &[BODY]),
        ("bd", &[BODY, LEGS]),
        ("bd", &[]),
    ] {
        let dir = folder("loads", sample);
        run_file(
            &dir,
            sample,
            [4.0, 3.0, 0.04, 0.01, -0.02],
            if sample == "bd" {
                &[("elevator", 3.0), ("rudder", -2.0)]
            } else {
                &[]
            },
        );
        let avl = format!("{sample}.avl");
        if sample != "bd" {
            // Without its mirror half, whose loads the program leaves out.
            let text = std::fs::read_to_string(dir.join(&avl)).unwrap();
            let one = text.replacen("\n 1       0       0.0", "\n 0       0       0.0", 1);
            assert_ne!(one, text);
            std::fs::write(dir.join(&avl), one).unwrap();
        }
        let of = |command: &[&str]| {
            let mut args = command.to_vec();
            args.extend([avl.as_str(), "--json", "-q"]);
            args.extend(options);
            json(&dir, &args)
        };
        let loads = of(&["loads", "--q", "1", "--resultant"]);
        let solve = of(&["solve"]);
        let plain = json(&dir, &["solve", &avl, "--json", "-q"]);
        let totals = &solve["cases"][0]["totals"];
        for key in ["CX", "CY", "CZ", "Cl", "Cm", "Cn"] {
            let ours = loads["coefficients"][key].as_f64().unwrap();
            let theirs = totals[key].as_f64().unwrap();
            assert!(
                (ours - theirs).abs() <= 1e-12,
                "{sample} {options:?} {key}: {ours} vs {theirs}"
            );
        }
        // And they are not the default options' totals.
        let same = totals["CX"] == plain["cases"][0]["totals"]["CX"];
        assert_eq!(same, options.is_empty(), "{sample} {options:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
