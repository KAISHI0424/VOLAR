//! T3234: `volar solve --whole-angles`, each case's totals with its controls
//! turned by their whole angles beside AVL's: docs/trim.md's table on plane,
//! supra and b737 from the command alone, the block's text, and the JSON.
//! T3246: `volar trim --whole-angles`, the case trimmed that way: the page's
//! table of trims, the block and the JSON.

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use volar_testdata::{runs_dir, test_id};

const SAMPLES: [&str; 3] = ["plane", "supra", "b737"];

/// The samples' models and airfoils, without run files, so that each solves
/// AVL's default case about the header's reference point.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-whole-{tag}-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let p = f.unwrap().path();
        let (stem, ext) = (p.file_stem().unwrap(), p.extension().unwrap_or_default());
        if ext == "dat" || ext == "avl" && SAMPLES.iter().any(|s| stem == *s) {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    dir
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    run(dir, "solve", args)
}

fn run(dir: &Path, command: &str, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .arg(command)
        .args(args)
        .arg("-q")
        .output()
        .unwrap()
}

fn text(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success() && err.is_empty(), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

fn case(dir: &Path, args: &[&str]) -> Value {
    let mut all = args.to_vec();
    all.push("--json");
    let mut v: Value = serde_json::from_str(&text(dir, &all)).unwrap();
    v["cases"][0].take()
}

/// Every row of the page's second table.
#[test]
fn the_pages_table_comes_out() {
    let dir = folder("table");
    let page = volar_testdata::doc_text("docs/trim.md");
    let (_, table) = page
        .split_once("| Sample | Control | Coefficient | Degrees | AVL | Normals turned |")
        .unwrap();
    let mut n = 0;
    let mut zeros = std::collections::BTreeMap::new();
    for row in table.lines().skip(2).take_while(|l| l.starts_with('|')) {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let [_, sample, control, name, degrees, avl, whole, ..] = cells[..] else {
            panic!("{row}");
        };
        let at = |d: &str| {
            let set = format!("{control}={d}");
            let model = format!("{sample}.avl");
            case(
                &dir,
                &[&model, "--alpha", "4", "--control", &set, "--whole-angles"],
            )
        };
        let zero = zeros.entry((sample, control)).or_insert_with(|| at("0"));
        let turned = at(degrees);
        // The page's moments are about the model file's axes, x aft.
        let sign = if name == "Cl" || name == "Cn" {
            -1.0
        } else {
            1.0
        };
        for (key, want) in [("totals", avl), ("whole_angles", whole)] {
            let x = |c: &Value| c[key][name].as_f64().unwrap();
            let got = sign * (x(&turned) - x(zero));
            assert_eq!(format!("{got:.4e}"), want, "{row}: {key}");
        }
        // Nothing turned: the same numbers.
        assert_eq!(zero["totals"], zero["whole_angles"], "{row}");
        n += 1;
    }
    assert_eq!(n, 30);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The block follows the listings, which stay as they are without it.
#[test]
fn the_block_of_plane() {
    let dir = folder("text");
    for more in [&[][..], &["--strips"], &["--listing", "st"]] {
        let mut args = vec!["plane.avl", "--alpha", "4", "--control", "aileron=10"];
        args.extend(["--control", "elevator=-5"]);
        args.extend(more);
        let plain = text(&dir, &args);
        assert!(!plain.contains("whole angles"));
        args.push("--whole-angles");
        let out = text(&dir, &args);
        let block = out.strip_prefix(&plain).expect("the listings first");
        assert_eq!(block, BLOCK);
        // The numbers are the JSON's.
        let c = case(&dir, &[&args[..7], &["--whole-angles"]].concat());
        let lines = block.lines().skip(4);
        let names = ["CL", "CY", "CD", "CDind", "Cl", "Cm", "Cn"];
        assert_eq!(lines.clone().count(), names.len());
        for (line, name) in lines.zip(names) {
            let cells: Vec<f64> = line
                .split_whitespace()
                .skip(1)
                .take(3)
                .map(|x| x.parse().unwrap())
                .collect();
            let [a, b] = ["totals", "whole_angles"].map(|k| c[k][name].as_f64().unwrap());
            for (x, want) in cells.iter().zip([a, b, b - a]) {
                assert!((x - want).abs() <= 5.1e-8, "{line}: {want}");
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

const BLOCK: &str = " ---------------------------------------------------------------
 Controls turned by their whole angles, run case 1 (VOLAR's own)

               AVL's   whole angles     difference
  CLtot    0.7766706      0.7881731      0.0115025 (+1.48 %)
  CYtot   -0.0509381     -0.0520123     -0.0010742 (-2.11 %)
  CDtot    0.0398717      0.0414416      0.0015699 (+3.94 %)
  CDind    0.0398717      0.0414416      0.0015699 (+3.94 %)
  Cltot   -0.2015848     -0.2057834     -0.0041986 (-2.08 %)
  Cmtot    0.1396628      0.1418836      0.0022209 (+1.59 %)
  Cntot   -0.0061974     -0.0061826      0.0000149 (+0.24 %)
";

/// A trimmed case keeps its state: what the turned controls leave of its
/// moment. The force options hold for both solves.
#[test]
fn the_state_and_the_force_options_are_kept() {
    let runs = runs_dir();
    let trimmed = case(
        &runs,
        &[
            "b737.avl",
            "--alpha",
            "4",
            "--control",
            "flap=10",
            "--whole-angles",
        ],
    );
    let of = |c: &Value, k: &str, n: &str| c[k][n].as_f64().unwrap();
    assert!(of(&trimmed, "totals", "Cm").abs() < 1e-9);
    let left = of(&trimmed, "whole_angles", "Cm");
    assert!((0.007..0.009).contains(&left), "{left}");

    let args = [
        "plane.avl",
        "--whole-angles",
        "--beta",
        "3",
        "--trailing-legs",
    ];
    let (with, without) = (case(&runs, &args), case(&runs, &args[..4]));
    for key in ["totals", "whole_angles"] {
        let moved = of(&with, key, "CY") - of(&without, key, "CY");
        assert!(moved.abs() > 1e-6, "{key}: {moved}");
    }
}

/// T3618: with `--polars` both solves and both trims take the strips' drag and
/// moments. Without a deflection the turned solve is the plain one bit for
/// bit; a trim's state solved again has the lift asked for and no moment; and
/// what isn't asked for is what the command says without `--whole-angles`.
#[test]
fn section_polars_go_with_the_whole_angles() {
    let dir = folder("whole-polars");
    let data = volar_testdata::workspace_root().join("tests/data/polars");
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(data.join("test.run"), dir.join("test.run")).unwrap();
    let ask = |command: &str, more: &[&str]| -> Value {
        let args = [&["test.avl", "--json"], more].concat();
        let out = run(&dir, command, &args);
        assert!(out.status.success(), "{args:?}");
        let mut v: Value = serde_json::from_slice(&out.stdout).unwrap();
        v["cases"][0].take()
    };
    let polars = "--polars=test.polars";
    let level = ["--alpha=3", "--beta=2", "--control=elevator=0", polars];
    let mut still = ask("solve", &[&level[..], &["--whole-angles"]].concat());
    assert_eq!(still["whole_angles"], still["totals"]);
    still.as_object_mut().unwrap().remove("whole_angles");
    assert_eq!(still, ask("solve", &level));

    let targets = ["--cl=0.5", "--cm-zero=elevator"];
    let mut got = ask(
        "trim",
        &[&targets[..], &[polars, "--whole-angles"]].concat(),
    );
    let whole = got["whole_angle_trim"].take();
    got.as_object_mut().unwrap().remove("whole_angle_trim");
    assert_eq!(got, ask("trim", &[&targets[..], &[polars]].concat()));
    let without = ask("trim", &[&targets[..], &["--whole-angles"]].concat());
    let number = |v: &Value| v.as_f64().unwrap();
    let elevator = |v: &Value| {
        let c = v["controls"].as_array().unwrap();
        number(&c.iter().find(|c| c["name"] == "elevator").unwrap()["deflection"])
    };
    let plain = &without["whole_angle_trim"];
    assert!((elevator(&whole) - elevator(plain)).abs() > 1e-3);
    assert!(number(&whole["totals"]["CDvis"]) > number(&plain["totals"]["CDvis"]) + 1e-3);
    // The state found, solved again.
    let state = [
        format!("--alpha={}", whole["state"]["alpha"]),
        format!("--control=elevator={}", elevator(&whole)),
    ];
    let again = [&state[0], &state[1], polars, "--whole-angles"];
    let again = ask("solve", &again);
    let near = |k: &str, want: f64| {
        let got = number(&again["whole_angles"][k]);
        assert!((got - want).abs() < 1e-9, "{k} {got}");
    };
    near("CL", 0.5);
    near("Cm", 0.0);
    near("CDvis", number(&whole["totals"]["CDvis"]));

    // T3625: the strips that leave their tables only when turned.
    let warned = |command: &str, more: &[&str]| -> Vec<String> {
        let args = [&["test.avl", polars, "--whole-angles"], more].concat();
        let out = run(&dir, command, &args);
        assert!(out.status.success(), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        err.lines().map(String::from).collect()
    };
    let note = "section polars read past their tables' edges";
    let turned = "only with the controls turned by their whole angles";
    let flap = ["--alpha=-2", "--control=elevator=0", "--control=flap=12"];
    for json in [&["--json"][..], &[]] {
        for command in ["solve", "trim"] {
            let got = warned(command, &[&flap[..], json].concat());
            let want = [
                "(lift coefficient on strips 1-10, 13-22, 25-28, 31-34; Reynolds number on \
                 strips 1-2, 13-14)"
                    .to_string(),
                format!("(lift coefficient on strips 11, 23) {turned}"),
            ];
            let got: Vec<&String> = got.iter().filter(|l| l.contains(note)).collect();
            let head = format!("volar {command}: warning: run case 1 of test.avl: {note}");
            assert_eq!(got, want.map(|w| format!("{head} {w}")).each_ref());
        }
    }
    let still = warned("solve", &level[..3]);
    assert_eq!(still.iter().filter(|l| l.contains(note)).count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

/// `volar trim`'s text, and the case of its JSON.
fn trimmed(dir: &Path, args: &[&str]) -> (String, Value) {
    let printed = |args: &[&str]| {
        let out = run(dir, "trim", args);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.success() && err.is_empty(), "{args:?}: {err}");
        String::from_utf8(out.stdout).unwrap()
    };
    let mut v: Value = serde_json::from_str(&printed(&[args, &["--json"]].concat())).unwrap();
    (printed(args), v["cases"][0].take())
}

/// `sample`'s run file of one case, everything 0 but its roll rate `pb/2V`
/// and what the model's header gives: the options that trim a moment need
/// one.
fn run_file(dir: &Path, sample: &str, roll: f64) {
    let controls: &[&str] = match sample {
        "plane" => &["aileron", "elevator", "rudder"],
        "supra" => &["flap", "aileron", "elevator", "rudder"],
        _ => &["slat", "flap", "aileron", "elevator", "rudder"],
    };
    let mut text = String::from(" Run case  1:  t\n\n");
    let flight = ["alpha", "beta", "pb/2V", "qc/2V", "rb/2V"];
    for name in flight.iter().chain(controls) {
        let value = if *name == "pb/2V" { roll } else { 0.0 };
        text += &format!(" {name:<12} ->  {name:<12} = {value}\n");
    }
    let model = std::fs::read(dir.join(format!("{sample}.avl"))).unwrap();
    let model = volar_io::text::decode(&model).text;
    let header = volar_io::avl::parse_avl(&model).unwrap().header;
    let [x, y, z] = header.xyz_ref;
    for (name, value) in [
        ("Mach", header.mach),
        ("X_cg", x),
        ("Y_cg", y),
        ("Z_cg", z),
        ("CDo", header.cdp_used()),
    ] {
        text += &format!(" {name:<9} = {value}\n");
    }
    std::fs::write(dir.join(format!("{sample}.run")), text).unwrap();
}

/// Every row of docs/trim.md's table of trims, from the command alone.
#[test]
fn the_pages_trims_come_out() {
    let dir = folder("trims");
    let page = volar_testdata::doc_text("docs/trim.md");
    let (_, table) = page
        .split_once("| Sample | Trimmed to | Variable | AVL | Normals turned |")
        .unwrap();
    let mut cases = std::collections::BTreeMap::new();
    let mut n = 0;
    for row in table.lines().skip(2).take_while(|l| l.starts_with('|')) {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let [_, sample, words, name, avl, whole, ..] = cells[..] else {
            panic!("{row}");
        };
        let (_, case) = cases.entry((sample, words)).or_insert_with(|| {
            let model = format!("{sample}.avl");
            let cl = words.strip_prefix("`CL` ").unwrap();
            let cl = cl.split(',').next().unwrap();
            let mut args = vec![&*model, "--whole-angles", "--cl", cl];
            args.extend(["--cm-zero", "elevator"]);
            let roll = words.contains("`pb/2V` 0.05");
            run_file(&dir, sample, if roll { 0.05 } else { 0.0 });
            if words.contains("beta 5") {
                args.extend(["--beta", "5", "--roll-zero", "aileron"]);
                args.extend(["--yaw-zero", "rudder"]);
            }
            if roll {
                args.extend(["--roll-zero", "aileron"]);
            }
            if words.contains("flap 10") {
                args.extend(["--control", "flap=10"]);
            }
            trimmed(&dir, &args)
        });
        let of = |v: &Value| {
            if name == "alpha" {
                return v["state"]["alpha"].as_f64().unwrap();
            }
            let list = v["controls"].as_array().unwrap();
            let c = list.iter().find(|c| c["name"] == name).unwrap();
            c["deflection"].as_f64().unwrap()
        };
        assert_eq!(format!("{:.3}", of(case)), avl, "{row}");
        assert_eq!(
            format!("{:.3}", of(&case["whole_angle_trim"])),
            whole,
            "{row}"
        );
        n += 1;
    }
    assert_eq!((cases.len(), n), (9, 25));
    std::fs::remove_dir_all(dir).unwrap();
}

/// The block follows the listings, which stay as they are without it, and
/// its numbers are the JSON's; a run case without a trim keeps its state.
#[test]
fn the_block_of_trims() {
    let dir = folder("trim-text");
    let args = [
        "b737.avl",
        "--cl",
        "0.6",
        "--beta",
        "5",
        "--cm-zero",
        "elevator",
        "--roll-zero",
        "aileron",
        "--yaw-zero",
        "rudder",
    ];
    run_file(&dir, "b737", 0.0);
    let (plain, _) = trimmed(&dir, &args);
    let (text, case) = trimmed(&dir, &[&args[..], &["--whole-angles"]].concat());
    let block = text.strip_prefix(&plain).expect("the listings first");
    assert_eq!(block, TRIM_BLOCK);
    let whole = &case["whole_angle_trim"];
    for line in block.lines().skip(4) {
        let mut words = line.split_whitespace();
        let name = words.next().unwrap();
        let cells: Vec<f64> = words.take(3).map(|x| x.parse().unwrap()).collect();
        let of = |v: &Value| {
            let listed = v["controls"].as_array().unwrap();
            if let Some(c) = listed.iter().find(|c| c["name"] == name) {
                return c["deflection"].as_f64().unwrap();
            }
            let part = if name == "alpha" || name == "beta" {
                &v["state"][name]
            } else {
                &v["totals"][name.trim_end_matches("tot")]
            };
            part.as_f64().unwrap()
        };
        let (a, b) = (of(&case), of(whole));
        for (x, want) in cells.iter().zip([a, b, b - a]) {
            assert!((x - want).abs() <= 5.1e-8, "{line}: {want}");
        }
    }

    // Nothing to trim, nothing turned: the same state and totals.
    let (_, case) = trimmed(&dir, &["plane.avl", "--alpha", "3", "--whole-angles"]);
    for part in ["state", "controls", "totals"] {
        assert_eq!(case["whole_angle_trim"][part], case[part], "{part}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// What AVL trims and the turned controls can't is skipped with the reason,
/// as a case that AVL can't trim.
#[test]
fn a_trim_that_fails_says_so() {
    let runs = runs_dir();
    // AVL's trim itself fails first, with its own words.
    let args = ["plane.avl", "--cl", "50", "--whole-angles"];
    let [with, without] = [&args[..], &args[..3]].map(|a| run(&runs, "trim", a));
    assert_eq!(with.status.code(), Some(1));
    assert_eq!(with.stderr, without.stderr);
    assert_eq!(with.stdout, without.stdout);

    // The elevator can hardly hold the roll of a sideslip: AVL's goes to
    // hundreds of degrees, and a turned one stands upright before that.
    let dir = folder("trim-fails");
    run_file(&dir, "plane", 0.0);
    let path = dir.join("plane.run");
    let level = std::fs::read_to_string(&path).unwrap();
    let mut slipping = level.replace("case  1", "case  2");
    for (from, to) in [
        ("alpha        = 0\n", "alpha        = 4\n"),
        ("beta         = 0\n", "beta         = 5\n"),
        (
            "elevator     ->  elevator     = 0\n",
            "elevator     ->  Cl roll mom  = 0\n",
        ),
    ] {
        assert_eq!(slipping.matches(from).count(), 1, "{from}");
        slipping = slipping.replace(from, to);
    }
    std::fs::write(&path, level + &slipping).unwrap();
    let args = ["plane.avl", "--case", "all", "--json"];
    let cases = |out: &Output| -> Value { serde_json::from_slice(&out.stdout).unwrap() };
    let avl = run(&dir, "trim", &args);
    assert_eq!(avl.status.code(), Some(0));
    assert_eq!(cases(&avl)["cases"].as_array().unwrap().len(), 2);
    let whole = run(&dir, "trim", &[&args[..], &["--whole-angles"]].concat());
    assert_eq!(whole.status.code(), Some(1));
    let whole = cases(&whole);
    assert_eq!(whole["cases"].as_array().unwrap().len(), 1);
    // From 45 degrees each step takes half of what is left to a right
    // angle, up to 89.
    let skipped = whole["skipped"].as_array().unwrap();
    assert_eq!((skipped.len(), &skipped[0]["case"]), (1, &Value::from(2)));
    let why = "run case 2 of plane.run: --whole-angles: Cannot trim.  Control 2 too large.  d =   ";
    let message = skipped[0]["message"].as_str().unwrap();
    let degrees = message.strip_prefix(why).expect(message);
    let degrees: f64 = degrees.trim().parse().unwrap();
    assert!((degrees - 89.296875).abs() < 1e-9, "{message}");
    std::fs::remove_dir_all(dir).unwrap();
}

const TRIM_BLOCK: &str = " ---------------------------------------------------------------
 Trimmed with the controls turned by their whole angles, run case 1 (VOLAR's own)

                  AVL's   whole angles     difference
  alpha       2.5646323      2.5604251     -0.0042072 (-0.16 %)
  beta        5.0000000      5.0000000      0.0000000
  slat        0.0000000      0.0000000      0.0000000
  flap        0.0000000      0.0000000      0.0000000
  aileron     6.1092549      6.0069970     -0.1022578 (-1.67 %)
  elevator   -3.3660157     -3.3524001      0.0136155 (+0.40 %)
  rudder     -5.5841289     -5.5965076     -0.0123787 (-0.22 %)
  CLtot       0.6000000      0.6000000      0.0000000
  CYtot      -0.0622149     -0.0622311     -0.0000162 (-0.03 %)
  CDtot       0.0108560      0.0108700      0.0000140 (+0.13 %)
  CDind       0.0108560      0.0108700      0.0000140 (+0.13 %)
  Cltot       0.0000000      0.0000000      0.0000000
  Cmtot       0.0000000      0.0000000      0.0000000
  Cntot       0.0000000      0.0000000      0.0000000
";
