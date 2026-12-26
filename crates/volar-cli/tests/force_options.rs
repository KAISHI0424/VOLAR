//! T2782: OPER's force options `T`, `V` and `N` from the program:
//! `--trailing-legs`, `--no-profile-drag` and `--body-velocity`.
//!
//! - `volar solve --listing` and `volar derivs` print what AVL's sessions
//!   wrote with the options switched (tests/data/force-options), to the
//!   printed digits (`--mrf`: to 1e-12), for vanilla, plane, supra, bd and
//!   testcdcl_surface; `volar hinge` and `volar shear` print the same
//!   sessions' HM and VM (T3189), and the JSON of both is the solve's.
//! - The JSON holds the options as `force_options`, only when one is
//!   switched; stderr names them, unless `--quiet`.
//! - `volar loads --resultant` with the options sums to the solve's
//!   coefficients to 1e-12.
//! - A run case that needs trim is trimmed with them (recorded plane-trim),
//!   by `volar trim` and `volar run` too (T3101).
//! - Each row of `volar grid` with the options, `--fast` or not, with section
//!   polars or not, is `volar solve`'s and `volar derivs`' state with them to
//!   1e-12 (T3178).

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
    let mut own = [0; 3];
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
                    // T3189.
                    "hm" => &["hinge"],
                    "vm" => &["shear"],
                    _ => continue,
                };
                let mut args = command.to_vec();
                args.extend([avl.as_str(), "-q"]);
                args.extend(design);
                args.extend(*options);
                compare(&want, &texts(&dir, &args).0, &at);
                own[usize::from(listing == "vm") + 2 * usize::from(listing.starts_with('s'))] += 1;
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    assert_eq!(files, 8 + 8 + 8 + 1 + 8 + 5);
    // Of them `volar hinge`'s, `volar shear`'s and `volar derivs`'.
    assert_eq!(own, [4, 5, 13]);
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
            &["hinge"],
            &["shear"],
            // T3190.
            &["survey", "--line=40,0,2:60,0,2:2"],
            &["pressures"],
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
        &["trim", "--convergence", LEGS],
        &["trim", "--convergence", NO_DRAG],
        &["trim", "--convergence", BODY],
        &["solve", "--polars", "bd.polars", "--decamber", LEGS],
        &["solve", "--polars", "bd.polars", "--decamber", BODY],
        &["solve", "--polars", "bd.polars", NO_DRAG],
        &["trim", "--polars", "bd.polars", NO_DRAG],
        &["run", "--polars", "bd.polars", NO_DRAG],
        &["derivs", "--polars", "bd.polars", NO_DRAG],
        &["loads", "--q", "1", "--polars", "bd.polars", NO_DRAG],
        &["hinge", "--polars", "bd.polars", NO_DRAG],
        &["shear", "--polars", "bd.polars", NO_DRAG],
        &["check", LEGS],
    ] {
        let mut args = args.to_vec();
        args.insert(1, "bd.avl");
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3189: `volar hinge --json`'s deflections are `volar solve`'s
/// with the same options, and so is the shear's `CL`; both change with the trailing legs or the
/// bodies' velocity as far as AVL's do: a hinge moment knows no trailing
/// leg, as AVL has that part commented out.
#[test]
fn the_hinges_and_the_shear_take_them() {
    let dir = folder("hinge", "bd");
    run_file(
        &dir,
        "bd",
        [4.0, 3.0, 0.04, 0.01, -0.02],
        &[("elevator", 3.0), ("rudder", -2.0)],
    );
    let mut seen = Vec::new();
    for options in [&[][..], &[LEGS], &[BODY], &[LEGS, BODY]] {
        let of = |command: &str| {
            json(
                &dir,
                &[&[command, "bd.avl", "--json", "-q"], options].concat(),
            )["cases"][0]
                .clone()
        };
        let (solve, hinge, shear) = (of("solve"), of("hinge"), of("shear"));
        let hinges = |v: &serde_json::Value| v["hinges"].to_string();
        for (h, c) in hinge["hinges"]
            .as_array()
            .unwrap()
            .iter()
            .zip(solve["controls"].as_array().unwrap())
        {
            assert_eq!(h["name"], c["name"]);
            assert_eq!(h["deflection"], c["deflection"]);
        }
        assert_eq!(shear["CL"], solve["totals"]["CL"]);
        seen.push((hinges(&hinge), shear["surfaces"].to_string()));
    }
    let same = |i: usize, j: usize| (seen[i].0 == seen[j].0, seen[i].1 == seen[j].1);
    assert_eq!(same(0, 1), (true, false));
    assert_eq!(same(0, 2), (false, false));
    assert_eq!(same(2, 3), (true, false));
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3190: at angles set directly the options change no number of the flow, and
/// only `N` the pressures; trimmed to a lift, both are at the state `volar trim` finds
/// with the same options, which the trailing legs and the bodies move and
/// the drag of the `CDCL` lines does not.
#[test]
fn the_flow_and_the_pressures_take_them() {
    let dir = folder("survey", "bd");
    let of = |command: &[&str], options: &[&str]| {
        let mut args = command.to_vec();
        args.insert(1, "bd.avl");
        args.extend(["--json", "-q"]);
        args.extend(options);
        let mut v = json(&dir, &args);
        let known = v.as_object_mut().unwrap().remove("force_options");
        assert_eq!(known.is_some(), !options.is_empty(), "{args:?}");
        v
    };
    let survey = &["survey", "--line=40,0,2:60,0,2:2"][..];
    for command in [survey, &["pressures"]] {
        let direct = [command, &["--alpha=4", "--beta=2"]].concat();
        // In a sideslip: without one the trailing legs' forces only push
        // the two wings sideways against each other.
        let trimmed = [command, &["--cl=0.5", "--beta=5"]].concat();
        let (still, moved) = (of(&direct, &[]), of(&trimmed, &[]));
        for (options, moves) in [
            (&[LEGS][..], true),
            (&[NO_DRAG], false),
            (&[BODY], true),
            (&[LEGS, NO_DRAG, BODY], true),
        ] {
            // `Delta Cp` is the force of the velocity at the bound leg, so
            // the bodies' part of it (N) moves the pressures at any state.
            let same = command == survey || !options.contains(&BODY);
            assert_eq!(
                of(&direct, options) == still,
                same,
                "{direct:?} {options:?}"
            );
            let got = of(&trimmed, options);
            assert_eq!(got != moved, moves, "{trimmed:?} {options:?}");
            let trim = of(&["trim", "--cl=0.5", "--beta=5"], options);
            assert_eq!(
                got["state"]["alpha"], trim["cases"][0]["state"]["alpha"],
                "{options:?}"
            );
        }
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

/// T3178: `volar grid` solves every state of its table with the options: on
/// bd (bodies, `CDCL` polars added) and on test.avl with section polars, each
/// row's outputs are `volar solve`'s at that state and its derivatives `volar
/// derivs`', to 1e-12 of the largest. The base state is trimmed with them
/// too, `--fast` gives the same rows, and the JSON and stderr name them.
#[test]
fn grid_rows_are_solves_with_the_options() {
    let dir = folder("grid", "bd");
    for name in ["bd.run", "bd.mass"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    // bd has no profile drag of its own: every section gets a polar.
    let bytes = std::fs::read(dir.join("bd.avl")).unwrap();
    let text = volar_io::text::decode(&bytes).text.replace("\r\n", "\n");
    let with = text.replace("AFIL\n", "CDCL\n-0.8 0.02 0.3 0.008 1.4 0.03\nAFIL\n");
    assert_ne!(with, text);
    std::fs::write(dir.join("bd.avl"), with).unwrap();
    // test.avl's airfoil file is there; its polars' run case trims it.
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    for name in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        let from = workspace_root().join("tests/data/polars").join(name);
        std::fs::copy(from, dir.join(name)).unwrap();
    }
    let polars = ["--polars", "test.polars"];
    let mut plain: Vec<(&str, serde_json::Value)> = Vec::new();
    let sets: [(&str, &[&str], &[&str]); 7] = [
        ("bd.avl", &[], &[]),
        ("bd.avl", &[LEGS], &[]),
        ("bd.avl", &[NO_DRAG], &[]),
        ("bd.avl", &[BODY], &[]),
        ("bd.avl", &[LEGS, NO_DRAG, BODY], &[]),
        ("test.avl", &[], &polars),
        ("test.avl", &[LEGS], &polars),
    ];
    for (model, options, side) in sets {
        let vary = ["--vary", "alpha=-2:6:3", "--vary", "mach=0.1:0.4:2"];
        let start = ["grid", model, "--derivatives", "--json"];
        let args = [&start[..], &vary, options, side].concat();
        let (text, err) = texts(&dir, &args);
        assert_eq!(
            err.contains("volar grid: note: with "),
            !options.is_empty(),
            "{err}"
        );
        let grid: serde_json::Value = serde_json::from_str(&text).unwrap();
        let named = |o: &str| options.contains(&o);
        let want = serde_json::json!({
            "trailing_legs": named(LEGS),
            "profile_drag": !named(NO_DRAG),
            "body_velocity": named(BODY),
        });
        assert_eq!(
            grid.get("force_options"),
            (!options.is_empty()).then_some(&want)
        );
        let rows = grid["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 6);
        let near = |a: &serde_json::Value, b: &serde_json::Value, size: f64, at: &str| {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            assert!(
                (a - b).abs() <= 1e-12 * size,
                "{model} {options:?} {at}: {a} vs {b}"
            );
        };
        for row in rows {
            let degrees = |k: &str| row[k].as_f64().unwrap().to_degrees();
            let mut args: Vec<String> = [model, "--json", "-q"].map(String::from).to_vec();
            args.extend(options.iter().chain(side).map(|s| s.to_string()));
            args.push(format!("--alpha={}", degrees("alpha")));
            args.push(format!("--beta={}", degrees("beta")));
            args.push(format!("--mach={}", row["mach"]));
            let names = grid["controls"].as_array().unwrap();
            for (name, d) in names.iter().zip(row["delcon"].as_array().unwrap()) {
                args.push(format!("--control={}={d}", name.as_str().unwrap()));
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let solve = json(&dir, &[&["solve"], &args[..]].concat());
            let totals = &solve["cases"][0]["totals"];
            for key in ["CL", "CD", "CY", "Cm", "CLff", "CDff", "CYff", "e"] {
                near(&row["outputs"][key], &totals[key], 1.0, key);
            }
            let derivs = json(&dir, &[&["derivs"], &args[..]].concat());
            let derivs = &derivs["cases"][0]["derivatives"];
            for key in ["CLa", "CYb", "Clp", "Cmq", "Cnr", "Cma"] {
                near(&row["derivatives"][key], &derivs[key], 40.0, key);
            }
        }
        // Without the option the rows are others.
        let outputs = serde_json::json!(rows.iter().map(|r| &r["outputs"]).collect::<Vec<_>>());
        let before = plain.iter().filter(|(m, _)| *m == model);
        for (_, other) in before {
            assert_ne!(*other, outputs, "{model} {options:?}");
        }
        plain.push((model, outputs));
        // The fast path includes the same.
        if side.is_empty() {
            let fast = json(&dir, &[&args[..], &["--fast", "-q"]].concat());
            for (a, b) in rows.iter().zip(fast["rows"].as_array().unwrap()) {
                for key in ["CL", "CD", "CY", "Cm", "CLff", "CDff", "e"] {
                    near(&a["outputs"][key], &b["outputs"][key], 1.0, key);
                }
                for key in ["CLa", "CYb", "Clp", "Cmq", "Cnr", "Cma"] {
                    near(&a["derivatives"][key], &b["derivatives"][key], 40.0, key);
                }
            }
        }
    }
    // A polar's drag is not the .avl file's: `solve` refuses it too.
    let both = [
        &["grid", "test.avl", "--vary", "alpha=0:2:2", NO_DRAG],
        &polars[..],
    ]
    .concat();
    assert_eq!(volar(&dir, &both).status.code(), Some(2));
    std::fs::remove_dir_all(dir).unwrap();
}
