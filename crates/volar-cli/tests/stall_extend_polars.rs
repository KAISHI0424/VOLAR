//! T3461: `volar stall --extend-polars`, the polars carried on to 90 deg.
//!
//! test.avl with a polar that stalls at 14 deg and ends at 20
//! (tests/data/polars/deep.polars): the wing goes on where the table alone
//! ends, the states before are the same numbers, and the output is, byte for
//! byte, that of the polar carried on by the library and given as a CSV. What
//! is made up is named on stderr and in the JSON; a flap table goes on with
//! all of its polars or with none. T3655: `volar solve` and `volar trim` with
//! `--decamber --extend-polars` give the sweep's states.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_io::polar::{PolarSet, read_polar_csv, write_polar_csv};
use volar_testdata::{GLIBC_MATH, runs_dir, workspace_root};

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-extend-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for from in ["polars", "flap-tables"] {
        for e in std::fs::read_dir(workspace_root().join("tests/data").join(from)).unwrap() {
            let p = e.unwrap().path();
            std::fs::copy(&p, d.join(p.file_name().unwrap())).unwrap();
        }
    }
    // After the polars' folder, which has a test.run of its own.
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if ["test.avl", "test.run"].contains(&name.as_str()) || name.ends_with(".dat") {
            std::fs::copy(&p, d.join(name)).unwrap();
        }
    }
    d
}

/// [`scratch`] with the glider of the recipes.
fn glider(tag: &str) -> PathBuf {
    let d = scratch(tag);
    let recipes = workspace_root().join("tests/data/recipes");
    for name in ["glider.run", "glider.polars", "glider.csv"] {
        std::fs::copy(recipes.join(name), d.join(name)).unwrap();
    }
    std::fs::copy(d.join("test.avl"), d.join("glider.avl")).unwrap();
    d
}

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("stall")
        .args(args)
        .arg("-q")
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// The cells of a table's rows.
fn cells(csv: &str) -> Vec<Vec<&str>> {
    csv.lines()
        .skip(1)
        .map(|l| l.splitn(8, ',').collect())
        .collect()
}

fn sets(dir: &Path, name: &str) -> Vec<PolarSet> {
    read_polar_csv(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
}

const NOTE: &str = "above 20 deg and below -20 deg the polars are made up, by Viterna and \
                    Corrigan's formulas to a flat plate's at 90 deg";

#[test]
fn a_wing_past_its_tables_end_solves() {
    let d = scratch("wing");
    let args = ["test.avl", "--polars=deep.polars", "--alpha=0:34:18"];
    let (code, own, err) = run(&d, &args);
    assert_eq!(code, Some(1));
    assert!(!err.contains("made up"), "{err}");
    let more = [&args[..], &["--extend-polars"]].concat();
    let (code, on, err) = run(&d, &more);
    assert_eq!(code, Some(0), "{err}");
    let first = err.lines().next().unwrap();
    assert_eq!(first, format!("volar stall: {NOTE}"));
    let (own, on) = (cells(&own), cells(&on));
    // The table alone ends the sweep after 10 deg. The rows up to 8 deg, where
    // no strip sees a made-up angle, are the same; at 10 deg the table alone
    // has another state, whose strips all stay inside it.
    let (mut same, mut new) = (0, 0);
    let mut outside = 0;
    for (a, b) in own.iter().zip(&on) {
        assert!(b[1].parse::<f64>().unwrap() > 0.0, "{b:?}");
        if a[1].is_empty() {
            outside += usize::from(a[7].contains("is outside its polar's range -20 to 20 deg"));
            new += 1;
            continue;
        }
        assert_eq!(new, 0, "solved states come first");
        if a[0] == "10" {
            let cl = [a, b].map(|r| r[1].parse::<f64>().unwrap());
            for (cl, want) in cl.iter().zip([1.077120, 1.107957]) {
                assert!((cl - want).abs() < 1e-6, "{cl} {want}");
            }
            assert_eq!([a[6], b[6]], ["no", "yes"]);
            continue;
        }
        for k in 0..5 {
            let (x, y): (f64, f64) = (a[k].parse().unwrap(), b[k].parse().unwrap());
            assert!((x - y).abs() < 1e-9, "{a:?} {b:?}");
        }
        assert_eq!(a[5], b[5]);
        same += 1;
    }
    assert_eq!((same, new, outside), (5, 12, 12));
    // With every strip's section on the made-up part, the airplane's drag
    // grows and its lift stays below a flat plate's largest, 1 plus the
    // tail's.
    let of = |k: usize, c: usize| on[k][c].parse::<f64>().unwrap();
    assert!((of(17, 3) - 0.934978).abs() < 1e-6 && of(17, 3) > of(10, 3) && of(17, 1) < 1.4);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn it_is_the_carried_on_table_given_as_a_csv() {
    let d = scratch("csv");
    let on: Vec<PolarSet> = (sets(&d, "deep.csv").iter())
        .map(|s| s.extended(2.0).unwrap().set)
        .collect();
    std::fs::write(d.join("whole.csv"), write_polar_csv(&on)).unwrap();
    let side = std::fs::read_to_string(d.join("deep.polars")).unwrap();
    std::fs::write(
        d.join("whole.polars"),
        side.replace("deep.csv", "whole.csv"),
    )
    .unwrap();
    for more in [&[][..], &["--autorotation"], &["--control=flap=0,5"]] {
        let of = |side: &str, extra: &[&str]| {
            let args = ["test.avl", side, "--alpha=0:24:7"];
            run(&d, &[&args[..], extra, more].concat())
        };
        let own = of("--polars=deep.polars", &["--extend-polars"]);
        let whole = of("--polars=whole.polars", &[]);
        assert_eq!(own.1, whole.1, "{more:?}");
        assert_eq!(own.0, whole.0);
        // What is made up, first and in the summary (T3472), is all that
        // differs on stderr.
        let mut told = 0;
        let rest: String = (own.2.lines())
            .filter_map(|l| match l.find(" states rest on made-up polars") {
                Some(at) => {
                    told += 1;
                    let start = l[..at].rfind([';', ':']).unwrap();
                    (l.as_bytes()[start] == b';').then(|| format!("{}\n", &l[..start]))
                }
                None => Some(format!("{l}\n")),
            })
            .collect();
        assert_eq!(rest, format!("volar stall: {NOTE}\n{}", whole.2));
        assert_eq!(told, if more == ["--control=flap=0,5"] { 2 } else { 1 });
        // A table at 90 deg already does not go on.
        let (code, out, err) = of("--polars=whole.polars", &["--extend-polars"]);
        assert_eq!((code, out.as_str()), (Some(1), ""));
        assert_eq!(err, ALL_SHORT);
    }
    let _ = std::fs::remove_dir_all(d);
}

const ALL_SHORT: &str = "volar stall: --extend-polars: no polar ends past its section's stall and \
                         before 90 deg, so none can be carried on\n";

/// T4018: a glider with its flap down and no flap table. The edge of the flap
/// turns the flow at one strip of the tail past the low end of its polar, so
/// at some angles there is no solution with every strip on its polar: the
/// message names that strip, the last line where to read on, and with the
/// polars carried on all states solve.
#[test]
fn a_state_without_a_solution_names_the_strip_past_its_polar() {
    let d = glider("past-end");
    let held = ["glider.avl", "--alpha=-4:6:6", "--control=elevator=0"];
    let why = ": the nearest solution has strip 26 (H-stab, y 0.1831) below its polar's range -16 to 24 deg\"";
    let low = ["-4", "-2", "0", "2"];
    let wanted: [(&[&str], &[&str]); 5] = [
        (&["--control=flap=0"], &[]),
        (&["--control=flap=5"], &["2"]),
        // T4033: 2 deg has one from the angle above it.
        (&["--control=flap=5", "--own-speed"], &low[..3]),
        (&["--control=flap=10"], &low),
        (&["--control=flap=10", "--own-speed"], &low),
    ];
    for (more, fail) in wanted {
        let (code, csv, err) = run(&d, &[&held[..], more].concat());
        let failed: Vec<&str> = csv.lines().filter(|l| l.ends_with('"')).collect();
        let at: Vec<&str> = failed
            .iter()
            .map(|l| l.split(',').next().unwrap())
            .collect();
        assert_eq!(at, fail, "{more:?}: {csv}");
        for line in &failed {
            assert!(
                line.contains("\"decambering did not converge in "),
                "{line}"
            );
            assert!(line.ends_with(why), "{line}");
        }
        let last = err.lines().last().unwrap_or_default();
        let counted = format!(
            "volar stall: {} of 6 states did not solve; for angles past a polar's end see ",
            fail.len()
        );
        assert_eq!(last.starts_with(&counted), !fail.is_empty(), "{err}");
        assert_eq!(code, Some(i32::from(!fail.is_empty())), "{err}");

        let (code, on, err) = run(&d, &[&held[..], more, &["--extend-polars"]].concat());
        assert_eq!(code, Some(0), "{more:?}: {err}");
        assert_eq!(on.lines().count(), 7, "{on}");
        assert!(!on.contains('"'), "{on}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T4024: at 0 to 3 deg this glider with its flap at 10 deg has no solution,
/// and at 5 none from the angles below it; at 4 and from 6 on it has: `solve --decamber`, `trim --decamber` and a sweep go on past
/// the states without one on their way from 0 deg, to the numbers that `volar
/// stall` has when its angles go the same way.
#[test]
fn states_without_a_solution_on_the_way_are_passed() {
    let d = glider("way");
    let volar = |args: &[&str]| {
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(&d).args(args).output().unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    let held = [
        "--control=flap=10",
        "--control=elevator=0",
        "--polars=glider.polars",
    ];
    let stall = [
        &["stall", "glider.avl", "--alpha=0:8:9", "--json"],
        &held[..],
    ]
    .concat();
    let (code, json, _) = volar(&[&stall[..], &["--induced-drag"]].concat());
    assert_eq!(code, Some(1));
    let all: serde_json::Value = serde_json::from_str(&json).unwrap();
    let way = all["points"].as_array().unwrap();
    let solved: Vec<usize> = (0..9).filter(|k| way[*k]["message"].is_null()).collect();
    // T4033: that at 5 deg comes from the one at 6, a stall deeper than at 4.
    assert_eq!(solved, [4, 5, 6, 7, 8]);
    assert_eq!(way[5]["on_branch"], serde_json::json!(false));
    // T4035: each state's start; none has gone on from 4 deg, which is off the
    // branch itself.
    let started: Vec<_> = way.iter().map(|p| p["from"].as_f64()).collect();
    let six = Some(6.0);
    let (none, seven) = (None, Some(7.0));
    assert_eq!(
        started,
        [none, none, none, none, none, six, none, six, seven]
    );
    let from = "this one comes back along the branch from alpha 6.000 deg";
    assert!(way[5]["warning"].as_str().unwrap().ends_with(from));
    let stalled = |k: usize| way[k]["stalled"].as_array().unwrap().len();
    assert!(stalled(4) < stalled(5) && stalled(5) < stalled(6));

    std::fs::write(
        d.join("way.sweep.toml"),
        "[sweep]\nmodel = \"glider.avl\"\npolars = \"glider.polars\"\n\n[[parameter]]\npath = \
         \"alpha\"\nvalues = [2.0, 4.0, 5.0, 6.0, 8.0]\n\n[[parameter]]\npath = \"flap\"\nvalues = \
         [10.0]\n\n[[parameter]]\npath = \"elevator\"\nvalues = [0.0]\n\n[output]\ncolumns = \
         [\"stall_margin\", \"stalled_strips\"]\n",
    )
    .unwrap();
    let (code, _, err) = volar(&["sweep", "way.sweep.toml", "-o", "way.csv"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(err.contains("note: 1 row has no stall state"), "{err}");
    let first = "; row 1, no solution at alpha 2.000 deg, nor at 0.000 deg on the way from 0: \
                 decambering did not converge in ";
    assert!(err.contains(first), "{err}");
    let csv = std::fs::read_to_string(d.join("way.csv")).unwrap();
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = |name: &str| head.iter().position(|h| *h == name).unwrap();
    let (margin, count) = (at("stall_margin"), at("stalled_strips"));
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0][margin], "NaN", "{csv}");

    for (row, deg) in rows[1..].iter().zip([4, 5, 6, 8]) {
        let alpha = format!("--alpha={deg}");
        let solve = ["solve", "glider.avl", "--decamber", "--json", &alpha];
        let (code, json, err) = volar(&[&solve[..], &held].concat());
        assert_eq!(code, Some(0), "{deg}: {err}");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let (got, want) = (&v["cases"][0]["decambered"], &way[deg]);
        for key in ["CL", "CDvis", "CDind", "Cm", "stalled"] {
            assert!(!want[key].is_null(), "{deg}: {key}");
            assert_eq!(got[key], want[key], "{deg}: {key}");
        }
        // T4025: and over which angles the way went. T4034: 5 deg is tried from
        // 6 and its warning says so.
        let none = if deg <= 5 { "0 to 3" } else { "0 to 3, 5" };
        let words = format!(
            "{}; on the way from 0 there is no solution at {none} deg, so another way may end on \
             another branch",
            want["warning"].as_str().unwrap()
        );
        assert_eq!(got["warning"], serde_json::json!(words), "{deg}");
        let margins = got["strips"].as_array().unwrap().iter();
        let margins = margins.filter_map(|s| s["margin"].as_f64());
        let least = margins.fold(f64::INFINITY, f64::min);
        let printed: f64 = row[margin].parse().unwrap();
        assert!((printed - least).abs() <= 1e-9, "{deg}: {printed} {least}");
        let stalled = want["stalled"].as_array().unwrap().len();
        assert_eq!(row[count].parse::<f64>().unwrap(), stalled as f64, "{deg}");
    }
    // T4028: where the wanted angle has none either, the first one's reason
    // with both angles; 0 deg is on no way.
    let none = |deg: f64| {
        format!("no solution at alpha {deg:.3} deg, nor at 0.000 deg on the way from 0: ")
    };
    for (deg, words) in [
        (2.0, none(2.0)),
        (-0.5, none(-0.5)),
        (0.0, "at alpha 0.000 deg: ".to_string()),
    ] {
        let alpha = format!("--alpha={deg}");
        let solve = ["solve", "glider.avl", "--decamber", "-q", &alpha];
        let (code, _, err) = volar(&[&solve[..], &held].concat());
        assert_eq!(code, Some(1));
        let last = err.lines().last().unwrap();
        let want = format!(
            "volar solve: run case 1 of glider.avl: --decamber: {words}decambering did not converge in "
        );
        assert!(last.starts_with(&want), "{last}");
    }
    // At 17 deg the wing's polar ends, and 17.5 deg was asked for.
    let clean = ["--control=elevator=0", "--polars=glider.polars"];
    for (deg, words) in [
        (
            "17.5",
            "no solution at alpha 17.500 deg, nor at 17.000 deg on the way from 0: ",
        ),
        ("17", "at alpha 17.000 deg: "),
    ] {
        let alpha = format!("--alpha={deg}");
        let solve = ["solve", "glider.avl", "--decamber", "-q", &alpha];
        let (code, _, err) = volar(&[&solve[..], &clean].concat());
        let last = err.lines().last().unwrap();
        assert!(
            code == Some(1) && last.contains(&format!(": --decamber: {words}")),
            "{last}"
        );
    }
    // A trim ends between whole degrees.
    let trim = ["trim", "glider.avl", "--decamber", "--cl=1.9", "--json"];
    let (code, json, err) = volar(&[&trim[..], &held].concat());
    assert_eq!(code, Some(0), "{err}");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let alpha = v["cases"][0]["state"]["alpha"].as_f64().unwrap();
    assert!((6.0..7.0).contains(&alpha), "{alpha}");
    let cl = v["cases"][0]["decambered"]["CL"].as_f64().unwrap();
    let of = |deg: usize| way[deg]["CL"].as_f64().unwrap();
    assert!((of(7)..of(6)).contains(&cl), "{cl}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// T4029: the table of docs/decambering.md has the messages that its commands
/// print, and where it says that `--extend-polars` helps, it does.
#[test]
fn the_pages_messages_are_the_programs() {
    let d = glider("page");
    let page = volar_testdata::doc_text("docs/decambering.md");
    let (_, part) = page.split_once("## Where there is no solution\n").unwrap();
    let (part, _) = part.split_once("\n## ").unwrap();
    let rows = part.lines().filter(|l| l.starts_with("| `"));
    let rows: Vec<Vec<&str>> = rows.map(|l| l.split(" | ").collect()).collect();
    // The first one is the heading.
    assert_eq!(rows.len(), 4);
    for row in &rows[1..] {
        let command = row[0].trim_start_matches("| ").trim_matches('`');
        let model = command.split(' ').next().unwrap();
        let polars = format!("--polars={}", model.replace(".avl", ".polars"));
        let mut args = vec!["solve"];
        args.extend(command.split(' '));
        args.extend(["--decamber", "-q", &polars]);
        if model == "glider.avl" {
            args.push("--control=elevator=0");
        }
        let solve = |more: &[&str]| {
            let mut c = Command::cargo_bin("volar").unwrap();
            let out = c.current_dir(&d).args(&args).args(more).output().unwrap();
            (out.status.code(), String::from_utf8(out.stderr).unwrap())
        };
        let (code, err) = solve(&[]);
        assert_eq!(code, Some(1), "{command}");
        let (_, said) = err.trim_end().rsplit_once(": --decamber: ").unwrap();
        // The size of what is left in a step that fails is noise off glibc.
        let plain = |s: &str| {
            let cut = |(a, b): (&str, &str)| format!("{a}{}", b.split_once(" steps (").unwrap().1);
            let s = s.split_once(" converge in ").map_or(s.to_string(), cut);
            let cut = |(a, b): (&str, &str)| format!("{a}{}", b.split_once(')').unwrap().1);
            s.split_once("largest residual ").map_or(s.clone(), cut)
        };
        match volar_testdata::GLIBC_MATH {
            true => assert_eq!(said, row[1]),
            false => assert_eq!(plain(said), plain(row[1])),
        }
        let carried = solve(&["--extend-polars"]).0;
        let helps = !row[1].contains("flap table's");
        assert_eq!(carried == Some(0), helps, "{command}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T4023: the strip of such a message has the number, the surface and the
/// place that the strips of `volar solve --json` have, on the tail's drawn
/// side and on the side YDUPLICATE makes, in the commands that tell of it.
/// T4032: the best glide and the least sink rate beside an angle without a
/// solution say so, on the side where that is.
#[test]
fn what_is_best_beside_a_gap_says_so() {
    let d = glider("beside-a-gap");
    let of = |alphas: &str| {
        let alphas = format!("--alpha={alphas}");
        let flap = ["--control=flap=5", "--control=elevator=0"];
        let args = ["glider.avl", &alphas, flap[0], flap[1]];
        let args = [&args[..], &["--induced-drag"]].concat();
        let out = (Command::cargo_bin("volar").unwrap().current_dir(&d))
            .arg("stall")
            .args(&args)
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        let (_, json, _) = run(&d, &[&args[..], &["--json"]].concat());
        (err, serde_json::from_str::<Value>(&json).unwrap())
    };
    let starts = [
        "volar stall: largest CL ",
        "volar stall: best glide ",
        "volar stall: it stays up longest ",
    ];
    // The angles, and for each of the three the side without a solution.
    let cases: [(&str, [Option<&str>; 3]); 5] = [
        // 2 and 3 deg have none, 4 deg has the best glide, 6 the largest lift.
        ("2:8:7", [None, Some("below"), Some("below")]),
        // In any order, for the next angle is the nearest one.
        ("3,8,5", [Some("below"); 3]),
        // No smaller angle given: at the end, and nothing beside it.
        ("4:8:5", [None, None, None]),
        // The same angle twice is not beside itself.
        ("3,4,4,8", [None, Some("below"), Some("below")]),
        ("3,5,8", [Some("below"); 3]),
    ];
    for (alphas, want) in cases {
        let (err, v) = of(alphas);
        for (start, side) in starts.iter().zip(want) {
            let lines: Vec<&str> = err.lines().filter(|l| l.starts_with(start)).collect();
            assert_eq!(lines.len(), 1, "{alphas}: {err}");
            let words = side.map(|side| format!(", with no solution at the next angle {side}"));
            let said = lines[0].split_once(", with no solution").map(|l| l.1);
            let wanted = words.as_deref().map(|w| &w[", with no solution".len()..]);
            assert_eq!(said, wanted, "{alphas}: {}", lines[0]);
        }
        for (key, side) in ["best_glide", "least_sink"].iter().zip(&want[1..]) {
            let said = v[key].get("no_solution").and_then(Value::as_str);
            assert_eq!(said, *side, "{alphas}: {}", v[key]);
            // Which end of the angles it is at keeps its meaning.
            let end = (alphas == "4:8:5").then_some("least");
            assert_eq!(v[key]["at_end"].as_str(), end, "{alphas}: {}", v[key]);
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_strip_is_named_as_in_the_list_of_strips() {
    let d = glider("strip-names");
    std::fs::write(
        d.join("flap.sweep.toml"),
        "[sweep]\nmodel = \"glider.avl\"\npolars = \"glider.polars\"\n\n[[parameter]]\npath = \
         \"alpha\"\nvalues = [2.0]\n\n[[parameter]]\npath = \"flap\"\nvalues = [5.0]\n\n\
         [[parameter]]\npath = \"elevator\"\nvalues = [0.0]\n\n[output]\ncolumns = \
         [\"stall_margin\"]\n",
    )
    .unwrap();
    let volar = |args: &[&str]| {
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(&d).args(args).output().unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (text(out.stdout), text(out.stderr))
    };
    let (json, _) = volar(&["solve", "glider.avl", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let mut names = Vec::new();
    for s in v["cases"][0]["surfaces"].as_array().unwrap() {
        for strip in s["strips"].as_array().unwrap() {
            let (surface, y) = (s["name"].as_str().unwrap(), strip["Yle"].as_f64().unwrap());
            names.push(format!("strip {} ({surface}, y {y:.4})", names.len() + 1));
        }
    }
    assert_eq!(names.len(), 41);
    let held = [
        "--alpha=2",
        "--control=elevator=0",
        "--polars=glider.polars",
    ];
    let at = |more: [&str; 2]| {
        let stall = volar(&[&["stall", "glider.avl"][..], &held, &more].concat()).0;
        let solve = ["solve", "glider.avl", "--decamber"];
        let solve = volar(&[&solve[..], &held, &more].concat()).1;
        (stall, solve)
    };
    let (stall, solve) = at(["--beta=0", "--control=flap=5"]);
    let (_, sweep) = volar(&["sweep", "flap.sweep.toml", "-o", "out.csv"]);
    assert!(names[25].starts_with("strip 26 (H-stab, y 0."), "{names:?}");
    let why = format!("has {} below its polar's range -16 to 24 deg", names[25]);
    for text in [&stall, &solve, &sweep] {
        assert!(text.contains(&why), "{text}");
    }
    // The other half of the tail in a sideslip from its side.
    assert!(
        names[31].starts_with("strip 32 (H-stab (YDUP), y -0."),
        "{names:?}"
    );
    let (stall, solve) = at(["--beta=-4", "--control=flap=10"]);
    for text in [&stall, &solve] {
        assert!(text.contains(&format!("has {} below", names[31])), "{text}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn what_is_made_up_is_named() {
    let d = scratch("named");
    // The stabilizer's polar ends before its stall, and the wing's lower end
    // is cut off at -6 deg.
    let cut = |name: &str, from: f64, to: f64| {
        let mut all = sets(&d, "deep.csv");
        for s in &mut all {
            let keep: Vec<bool> = s.alpha.iter().map(|a| (from..=to).contains(a)).collect();
            for v in [&mut s.alpha, &mut s.cl, &mut s.cd, &mut s.cm] {
                let mut k = keep.iter();
                v.retain(|_| *k.next().unwrap());
            }
        }
        std::fs::write(d.join(name), write_polar_csv(&all)).unwrap();
    };
    cut("wing.csv", -6.0, 18.0);
    cut("tail.csv", -20.0, 12.0);
    cut("short.csv", -10.0, 13.0);
    let side = |name: &str, wing: &str, tail: &str| {
        let text =
            format!("Wing, 1, {wing}\nWing, 2, {wing}\nH-stab, 1, {tail}\nH-stab, 2, {tail}\n");
        std::fs::write(d.join(name), text).unwrap();
    };
    side("mixed.polars", "wing.csv", "tail.csv");
    side("short.polars", "short.csv", "short.csv");
    side("wing-short.polars", "wing.csv", "short.csv");
    let of = |side: &str, more: &[&str]| {
        let side = format!("--polars={side}");
        let args = ["test.avl", &side, "--alpha=0,6", "--extend-polars"];
        run(&d, &[&args[..], more].concat())
    };
    let first = |err: &str| err.lines().next().unwrap().to_string();
    // The wing's from 18 deg up, the stabilizer's from -20 deg down.
    let (code, _, err) = of("mixed.polars", &[]);
    assert_eq!(code, Some(0));
    assert_eq!(
        first(&err),
        "volar stall: above 18 deg and below -20 deg the polars are made up, by Viterna and \
         Corrigan's formulas to a flat plate's at 90 deg"
    );
    let (_, _, err) = of("wing-short.polars", &[]);
    assert_eq!(
        first(&err),
        "volar stall: above 18 deg the polars are made up, by Viterna and Corrigan's formulas to a \
         flat plate's at 90 deg; 1 of 2 polars end before their section stalls and stay as they are"
    );
    let extended = |more: &[&str], side: &str| -> Value {
        let out = of(side, &[&["--json"], more].concat()).1;
        serde_json::from_str::<Value>(&out).unwrap()["extended_polars"].clone()
    };
    let want = json!({"above": 18.0, "below": null, "left": 1});
    assert_eq!(extended(&[], "wing-short.polars"), want);
    assert_eq!(extended(&["--control=flap=0,5"], "wing-short.polars"), want);
    let both = json!({"above": 18.0, "below": -20.0, "left": 0});
    assert_eq!(extended(&[], "mixed.polars"), both);
    // None at all: refused, before anything is written.
    let (code, out, err) = of("short.polars", &["--output=new.csv"]);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(1), "", ALL_SHORT));
    assert!(!d.join("new.csv").exists());
    // Without the option the JSON has no such key.
    let args = ["test.avl", "--polars=mixed.polars", "--alpha=0", "--json"];
    let v: Value = serde_json::from_str(&run(&d, &args).1).unwrap();
    assert!(v.get("extended_polars").is_none());
    let _ = std::fs::remove_dir_all(d);
}

/// wing.avl's flap table: three polars that all stall go on together, and
/// with one that does not the table stays, and the section's own goes on.
#[test]
fn a_flap_table_goes_on_whole_or_not_at_all() {
    let d = scratch("flaps");
    let bent = |flap: f64, stalls: bool| {
        let alpha: Vec<f64> = (-10..=18).map(f64::from).collect();
        let cl = |a: &f64| match stalls && *a > 14.0 {
            true => 0.1 * 14.0 + 0.04 * flap - 0.08 * (a - 14.0),
            false => 0.1 * a + 0.04 * flap,
        };
        let n = alpha.len();
        let set = PolarSet {
            reynolds: 1e6,
            mach: 0.0,
            cl: alpha.iter().map(cl).collect(),
            cd: vec![0.02; n],
            cm: vec![-0.01 * flap; n],
            alpha,
        };
        write_polar_csv(&[set])
    };
    let write = |name: &str, text: &str| std::fs::write(d.join(name), text).unwrap();
    write("p0.csv", &bent(0.0, true));
    write("p10.csv", &bent(10.0, true));
    write("l10.csv", &bent(10.0, false));
    let side = |ten: &str| {
        format!(
            "Wing, 1, p0.csv\nWing, 2, p0.csv\nWing, 3, p0.csv\nflap flap, 0 = p0.csv; 10 = {ten}\n"
        )
    };
    write("good.polars", &side("p10.csv"));
    write("half.polars", &side("l10.csv"));
    let of = |side: &str, more: &[&str]| {
        let args = ["wing.avl", side, "--alpha=0:28:15", "--control=flap=10"];
        run(&d, &[&args[..], more].concat())
    };
    // From 20 deg on (rows 10 to 14) the strips are past the tables' 18 deg.
    let solved = |out: &str| -> Vec<bool> {
        let rows = cells(out);
        assert_eq!(rows.len(), 15);
        rows[10..].iter().map(|r| !r[1].is_empty()).collect()
    };
    let (_, out, _) = of("--polars=good.polars", &[]);
    assert_eq!(solved(&out), [false; 5], "{out}");
    let (_, out, err) = of("--polars=good.polars", &["--extend-polars"]);
    assert_eq!(solved(&out), [true; 5], "{out}");
    assert!(
        err.starts_with(
            "volar stall: above 18 deg the polars are made up, by Viterna and Corrigan's formulas \
             to a flat plate's at 90 deg\n"
        ),
        "{err}"
    );
    // The section's own polar and the table's two: the table stays.
    let (_, _, err) = of("--polars=half.polars", &["--extend-polars"]);
    let left = "; 2 of 3 polars end before their section stalls and stay as they are\n";
    assert!(err.contains(left), "{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// T3473: the peak at the stall of a lift that climbs past it again.
#[test]
fn the_first_peak_is_the_stall_s() {
    use volar_cli::stall_table::first_peak;
    let of = |cls: &[f64]| {
        let states = cls.iter().enumerate();
        // NaN stands for a state without a solution.
        let states = states.map(|(k, &cl)| (k as f64, (!cl.is_nan()).then_some(cl)));
        first_peak(&states.collect::<Vec<_>>())
    };
    // Up, a fall over 5 %, and up past the peak: at once or after a second one.
    assert_eq!(of(&[0.5, 1.0, 0.9, 1.1]), Some((1.0, 1.0)));
    assert_eq!(of(&[0.5, 1.0, 0.9, 0.95, 0.7, 1.01, 1.2]), Some((1.0, 1.0)));
    // The first of two equal ones, and a dent under 5 % on the way up to it.
    assert_eq!(of(&[0.5, 0.48, 1.0, 1.0, 0.9, 1.1]), Some((1.0, 2.0)));
    // A state without a solution in the fall.
    assert_eq!(of(&[0.5, 1.0, f64::NAN, 0.9, 1.1]), Some((1.0, 1.0)));
    // No fall, one of just 5 %, a fall that is not made good, no more than the
    // peak again, a lift below zero, and nothing solved.
    for none in [
        &[0.5, 1.0, 1.1][..],
        &[0.5, 1.0, 0.95, 1.1],
        &[0.5, 1.0, 0.9, 0.99],
        &[0.5, 1.0, 0.9, 1.0],
        &[-1.0, -1.2, -0.5],
        // From the first state on (T3474): where its peak is nobody knows.
        &[1.0, 0.9, 0.5, 1.1],
        &[f64::NAN, 1.0, 0.9, 1.1],
        &[f64::NAN, f64::NAN],
        &[],
    ] {
        assert_eq!(of(none), None, "{none:?}");
    }
    // Passed again less than 5 deg further on, the lift only jumps about its
    // stall, and its peak there is the largest of those.
    let of_degrees = |states: &[(f64, f64)]| {
        let states = states.iter().map(|&(a, cl)| (a.to_radians(), Some(cl)));
        first_peak(&states.collect::<Vec<_>>()).map(|(cl, a)| (cl, a.to_degrees().round()))
    };
    let jumps = [
        (8.0, 0.8),
        (10.0, 1.0),
        (11.0, 0.9),
        (14.0, 1.01),
        (15.0, 0.9),
    ];
    assert_eq!(of_degrees(&jumps), None);
    let far = |a: f64| [&jumps[..], &[(a, 1.02)]].concat();
    assert_eq!(of_degrees(&far(18.0)), None);
    assert_eq!(of_degrees(&far(19.0)), Some((1.01, 14.0)));
    assert_eq!(of_degrees(&far(40.0)), Some((1.01, 14.0)));
    // Back down again the lift may be larger than on the way up.
    let (up, down) = ([0.0, 1.0, 2.0], [1.0, 0.0]);
    let there_and_back: Vec<_> = (up.into_iter().chain(down))
        .zip([0.5, 1.0, 0.9, 1.1, 0.5].map(Some))
        .collect();
    assert_eq!(first_peak(&there_and_back), None);

    let d = scratch("peaks");
    let table = |alphas: &str| -> (Value, String) {
        let args = [
            "test.avl",
            "--polars=deep.polars",
            "--json",
            "--extend-polars",
            alphas,
        ];
        let (_, out, err) = run(&d, &args);
        (serde_json::from_str(&out).unwrap(), err)
    };
    let (v, err) = table("--alpha=0:30:16");
    let (cl, alpha) = (&v["first_peak"]["CL"], v["first_peak"]["alpha"].as_f64());
    assert_eq!(cl, &v["points"][3]["CL"]);
    assert!((alpha.unwrap() - 6.0).abs() < 1e-9);
    let (first, most) = (cl.as_f64().unwrap(), v["CLmax"]["CL"].as_f64().unwrap());
    let line = format!(
        "volar stall: largest CL {most:.5} at alpha 30.0000 deg, after a first peak of {first:.5} \
         at 6.0000 deg"
    );
    assert!(first < most && err.lines().any(|l| l == line), "{err}");
    // The angles that end before it climbs again: as before.
    let (v, err) = table("--alpha=0:20:11");
    assert!(
        v.get("first_peak").is_none() && !err.contains("first peak"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(d);
}

/// T3474: the tables of several deflections and places have each row's.
#[test]
fn each_row_has_its_first_peak() {
    let d = scratch("rows");
    let extended = ["test.avl", "--polars=deep.polars", "--extend-polars"];
    let old = "CLmax,alpha_CLmax,alpha_stall,strip,failed,message";
    let new = "CLmax,alpha_CLmax,first_peak,alpha_first_peak,alpha_stall,strip,failed,message";
    let mut peaks = [0, 0];
    for (option, name, values) in [
        ("--control=flap=", "flap", ["-10", "0", "10"]),
        ("--cg=", "X_cg", ["0.2", "0.3", "0.4"]),
    ] {
        let list = format!("{option}{}", values.join(","));
        let of =
            |alphas: &str, more: &[&str]| run(&d, &[&extended[..], &[alphas], more].concat()).1;
        let far = "--alpha=0:30:16";
        let csv = of(far, &[&list]);
        let mut lines = csv.lines();
        assert_eq!(lines.next().unwrap(), format!("{name},{new}"));
        let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
        assert_eq!(rows.len(), 3);
        for (row, value) in rows.iter().zip(values) {
            let one = of(far, &[&format!("{option}{value}"), "--json"]);
            let one: Value = serde_json::from_str(&one).unwrap();
            let cell = |k: usize| row[k].parse::<f64>().ok();
            assert_eq!(cell(1), one["CLmax"]["CL"].as_f64());
            let first = |key: &str| one.pointer(&format!("/first_peak/{key}"))?.as_f64();
            assert_eq!([cell(3), cell(4)], [first("CL"), first("alpha")], "{list}");
            assert_eq!(row[3].is_empty(), row[4].is_empty());
            peaks[usize::from(cell(3).is_some())] += 1;
        }
        // Without such a row the table that it was.
        let csv = of("--alpha=0:20:11", &[&list]);
        assert_eq!(csv.lines().next().unwrap(), format!("{name},{old}"));
        for line in csv.lines() {
            assert_eq!(line.split(',').count(), 7, "{line}");
        }
    }
    // Rows of both kinds: the flap up stalls once, the flap down before 0 deg.
    assert_eq!(peaks, [2, 4]);
    let _ = std::fs::remove_dir_all(d);
}

/// T3478: docs/stall.md's table of the first peak by the step of the
/// angles is the program's, and what the page says of it holds: the peak's CL
/// within 0.004 in steps of 1 deg or less and its angle within the step, and
/// none where the first angle has the most lift.
#[test]
fn the_page_shows_the_first_peak_by_the_step() {
    let page = volar_testdata::doc_text("docs/stall.md");
    let after = page
        .split("The first peak by the step of the angles")
        .nth(1);
    let shown: Vec<&str> = after.unwrap().lines().skip(4).take(3).collect();
    let d = scratch("steps");
    // Per step and flap the peak's CL and angle.
    let of = |count: usize| -> Vec<Option<(f64, f64)>> {
        let alphas = format!("--alpha=0:30:{count}");
        let args = ["test.avl", "--polars=deep.polars", "--extend-polars"];
        let (_, out, err) = run(
            &d,
            &[&args[..], &[&alphas, "--control=flap=0,5,10"]].concat(),
        );
        let head = out.lines().next().unwrap_or(&err);
        assert!(
            head.starts_with("flap,CLmax,alpha_CLmax,first_peak,alpha_first_peak,"),
            "{head}"
        );
        let rows = cells(&out);
        assert_eq!(rows.len(), 3);
        (rows.iter())
            .map(|r| Some((r[3].parse().ok()?, r[4].parse().ok()?)))
            .collect()
    };
    let steps = [2.0, 1.0, 0.5, 0.25];
    let peaks = steps.map(|step| of((30.0 / step) as usize + 1));
    let finest = peaks[3].iter().map(|p| p.unwrap()).collect::<Vec<_>>();
    let mut without = Vec::new();
    for (k, flap) in ["0", "5", "10"].iter().enumerate() {
        let mut row = format!("| {flap} |");
        for (step, peaks) in steps.iter().zip(&peaks) {
            let Some((cl, alpha)) = peaks[k] else {
                row += " none |";
                without.push((*flap, *step));
                continue;
            };
            // To the angles' own digits: 6.000000000000001 is 6.
            let round = (alpha * 1e6).round() / 1e6;
            row += &format!(" {cl:.4} at {round} |");
            assert!(
                *step > 1.0 || (cl - finest[k].0).abs() <= 0.004,
                "{flap} by {step}"
            );
            assert!(
                (alpha - finest[k].1).abs() <= step + 1e-9,
                "{flap} by {step}"
            );
        }
        assert_eq!(shown[k], row);
    }
    assert_eq!(without, [("10", 2.0)]);
    let _ = std::fs::remove_dir_all(d);
}

/// T3472: the summary says which states rest on made-up polars, by the JSON's
/// `made_up`: none, some, up and back down, one, and the largest lift among
/// them; each deflection has its own, and there is none without the option.
#[test]
fn the_summary_tells_the_made_up_states() {
    let d = scratch("summary");
    let of = |alphas: &str, more: &[&str]| -> (Value, String) {
        let args = ["test.avl", "--polars=deep.polars", "--json", alphas];
        let (_, out, err) = run(&d, &[&args[..], more].concat());
        (serde_json::from_str(&out).unwrap(), err)
    };
    let line = |points: &Value, clmax: &Value| -> String {
        let made: Vec<(f64, usize)> = (points.as_array().unwrap().iter())
            .filter_map(|p| Some((p["alpha"].as_f64()?, p["made_up"].as_array()?.len())))
            .filter(|(_, n)| *n > 0)
            .collect();
        let least = made.iter().map(|m| m.0).fold(f64::INFINITY, f64::min);
        let most = made.iter().map(|m| m.0).fold(f64::NEG_INFINITY, f64::max);
        let strips = made.iter().map(|m| m.1).max().unwrap_or(0);
        let most_at = clmax["alpha"].as_f64().unwrap();
        let tail = match made.iter().any(|m| (most_at - m.0).abs() < 1e-9) {
            true => "; the largest CL is one of them",
            false => "",
        };
        match made.len() {
            0 => "no state sees an angle past the polars' own ends".to_string(),
            1 => format!(
                "1 state rests on made-up polars, at alpha {least:.4} deg, on up to {strips} \
                 strips{tail}"
            ),
            n => format!(
                "{n} states rest on made-up polars, between alpha {least:.4} and {most:.4} deg, on \
                 up to {strips} strips{tail}"
            ),
        }
    };
    let mut lines = Vec::new();
    for alphas in ["0:4:3", "0:20:11", "0:24:7,20:0:6", "0:12:3", "30,34"] {
        let alphas = format!("--alpha={alphas}");
        let (v, err) = of(&alphas, &["--extend-polars"]);
        let want = line(&v["points"], &v["CLmax"]);
        assert_eq!(
            err.lines().last(),
            Some(&*format!("volar stall: {want}")),
            "{err}"
        );
        lines.push(want);
        assert!(!of(&alphas, &[]).1.contains("made-up"));
    }
    for (k, start) in ["no state sees", "6 states", "", "1 state rests", "2 states"]
        .iter()
        .enumerate()
    {
        assert!(lines[k].starts_with(start), "{lines:?}");
    }
    assert!(
        lines[4].ends_with("; the largest CL is one of them"),
        "{lines:?}"
    );
    assert!(!lines[1].contains("the largest CL"), "{lines:?}");
    let (v, err) = of("--alpha=0:24:7", &["--extend-polars", "--control=flap=0,5"]);
    for k in 0..2 {
        let table = &v["deflections"][k];
        let want = line(&table["points"], &table["CLmax"]);
        let own = format!("volar stall: flap {} deg: ", [0, 5][k]);
        let said = err.lines().find(|l| l.starts_with(&own)).unwrap();
        assert!(said.ends_with(&format!("; {want}")), "{said}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// T3469: `made_up` names the strips past their own polar's end: against
/// `volar solve --decamber` with the carried-on table, which prints each
/// strip's effective angle, at angles with none, some and most of them; with a
/// table per surface that ends elsewhere.
#[test]
fn the_strips_on_a_made_up_part_are_named() {
    let d = scratch("strips");
    let whole = |from: &str, to: &str, last: f64| {
        let cut = cut(&sets(&d, "deep.csv")[0], last);
        std::fs::write(d.join(from), write_polar_csv(std::slice::from_ref(&cut))).unwrap();
        let on = cut.extended(2.0).unwrap().set;
        std::fs::write(d.join(to), write_polar_csv(&[on])).unwrap();
    };
    // The wing's table ends at 18 deg, the stabilizer's at 20.
    whole("wing.csv", "wing-on.csv", 18.0);
    whole("tail.csv", "tail-on.csv", 20.0);
    let side = std::fs::read_to_string(d.join("deep.polars")).unwrap();
    let side = |wing: &str, tail: &str| -> String {
        let lines = side.lines().map(|l| match l.starts_with("Wing") {
            true => l.replace("deep.csv", wing),
            false => l.replace("deep.csv", tail),
        });
        lines.map(|l| l + "\n").collect()
    };
    std::fs::write(d.join("own.polars"), side("wing.csv", "tail.csv")).unwrap();
    std::fs::write(d.join("on.polars"), side("wing-on.csv", "tail-on.csv")).unwrap();
    // `volar solve` needs a velocity for its polars.
    let run_text = std::fs::read_to_string(d.join("test.run")).unwrap();
    let run_text = run_text.replace(" velocity  =   0.00000 ", " velocity  =   10.0000 ");
    assert!(run_text.contains("velocity  =   10.0000"));
    let mut counts = Vec::new();
    // In steps of a degree from 0, as `volar solve` gets to an angle past stall.
    let args = ["test.avl", "--polars=own.polars", "--alpha=0:24:25"];
    let args = [&args[..], &["--extend-polars", "--json"]].concat();
    let v: Value = serde_json::from_str(&run(&d, &args).1).unwrap();
    for alpha in [4, 8, 10, 12, 16, 24] {
        let point = &v["points"][alpha];
        let text: String = (run_text.lines())
            .map(|l| match l.trim_start().starts_with("alpha        ->") {
                true => format!(" alpha        ->  alpha       =  {alpha}\n"),
                false => format!("{l}\n"),
            })
            .collect();
        assert_ne!(text, run_text);
        std::fs::write(d.join("at.run"), text).unwrap();
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&d)
            .args([
                "solve",
                "test.avl",
                "--run=at.run",
                "--case=1",
                "--json",
                "-q",
            ])
            .args(["--decamber", "--polars=on.polars"])
            .output()
            .unwrap();
        let solved: Value = serde_json::from_slice(&out.stdout).unwrap();
        let state = &solved["cases"][0]["decambered"];
        let (a, b) = (state["CL"].as_f64(), point["CL"].as_f64());
        assert!(
            (a.unwrap() - b.unwrap()).abs() < 1e-9,
            "{alpha}: {a:?} {b:?}"
        );
        let strips = state["strips"].as_array().unwrap();
        // test.avl's first strips are the wing's.
        let wing = |k: u64| k <= 24;
        let want: Vec<u64> = (strips.iter())
            .filter_map(|s| {
                let (k, angle) = (s["strip"].as_u64()?, s["alpha_eff"].as_f64()?);
                let last = if wing(k) { 18.0 } else { 20.0 };
                (angle > last || angle < -20.0).then_some(k)
            })
            .collect();
        assert_eq!(point["made_up"], json!(want), "{alpha}");
        counts.push(want.len());
    }
    assert!(counts[0] == 0 && counts[5] > counts[2], "{counts:?}");
    assert!(counts[2] > 0 && counts[2] < 24, "{counts:?}");
    // Not a word of it without the option, and none for a state without a
    // solution; with a flap table and several deflections each has its own.
    let of = |args: &[&str]| -> Value {
        serde_json::from_str(&run(&d, &[args, &["--json"]].concat()).1).unwrap()
    };
    let plain = ["test.avl", "--polars=own.polars", "--alpha=0,88"];
    assert!(of(&plain)["points"][0].get("made_up").is_none());
    let on = of(&[&plain[..], &["--extend-polars"]].concat());
    assert_eq!(on["points"][0]["made_up"], json!([]));
    assert_eq!(
        (&on["points"][1]["CL"], &on["points"][1]["made_up"]),
        (&Value::Null, &Value::Null)
    );
    let many = of(&[
        "test.avl",
        "--polars=own.polars",
        "--alpha=0,24",
        "--extend-polars",
        "--control=flap=0,5",
    ]);
    for k in 0..2 {
        let points = &many["deflections"][k]["points"];
        assert_eq!(points[0]["made_up"], json!([]), "{many}");
        assert!(
            !points[1]["made_up"].as_array().unwrap().is_empty(),
            "{many}"
        );
    }
    let _ = std::fs::remove_dir_all(d);
}

/// T3655: `volar solve --decamber --extend-polars` is the sweep's state at its
/// angle, bit for bit, with none, some and many strips on the made-up part;
/// the listings above the block are those without it; `--whole-angles`' block
/// and a trimmed state have it too.
#[test]
fn a_single_state_is_the_sweeps() {
    let d = scratch("solve");
    let polars_run = workspace_root().join("tests/data/polars/test.run");
    std::fs::copy(polars_run, d.join("test.run")).unwrap();
    let volar = |args: &[&str]| -> (Option<i32>, String, String) {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&d)
            .args(args)
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    let json = |args: &[&str]| -> Value {
        let (code, out, err) = volar(&[args, &["--json"]].concat());
        assert_eq!(code, Some(0), "{err}");
        serde_json::from_str(&out).unwrap()
    };
    let own = ["test.avl", "--polars=deep.polars"];
    let on = ["test.avl", "--polars=deep.polars", "--extend-polars"];
    let state = ["--control=elevator=0", "--control=flap=3"];
    let sweep = json(&[&["stall"][..], &on, &state, &["--alpha=0:18:19"]].concat());
    let mut counts = Vec::new();
    for alpha in [4, 7, 8, 14, 18] {
        let at = format!("--alpha={alpha}");
        let solve = [&["solve"][..], &on, &state, &[&at, "--decamber"]].concat();
        let v = json(&solve);
        assert_eq!(v["extended_polars"], sweep["extended_polars"]);
        let (got, want) = (&v["cases"][0]["decambered"], &sweep["points"][alpha]);
        for key in ["CL", "CDvis", "stalled", "made_up"] {
            assert_eq!(got[key], want[key], "{alpha} {key}");
        }
        let up = got["made_up"].as_array().unwrap();
        counts.push(up.len());
        // Those whose section sees more than the table's 20 deg.
        for (i, s) in got["strips"].as_array().unwrap().iter().enumerate() {
            let past = s["alpha_eff"].as_f64().is_some_and(|a| a.abs() > 20.0);
            assert_eq!(past, up.contains(&json!(i + 1)), "{alpha}: {s}");
        }
        // The text: AVL's listings are those of the tables as they are.
        let (code, text, err) = volar(&[&solve[..], &["--strips"]].concat());
        assert_eq!(code, Some(0), "{err}");
        assert_eq!(err.lines().next().unwrap(), format!("volar solve: {NOTE}"));
        let last = text.lines().last().unwrap();
        assert_eq!(
            last,
            format!(" VOLAR: {} of 41 strips on made-up polars", up.len())
        );
        let plain = [&["solve"][..], &own, &state, &[&at, "--strips"]].concat();
        let plain = volar(&plain).1;
        assert!(text.starts_with(&plain) && text[plain.len()..].starts_with(" ----"));
    }
    assert_eq!((counts[0], counts[1]), (0, 0));
    assert!(0 < counts[2] && counts[2] < counts[4], "{counts:?}");

    // The controls turned by their whole angles, and a trimmed state.
    let whole = ["solve", "--alpha=14", "--decamber", "--whole-angles"];
    let v = json(&[&whole[..], &on, &state].concat());
    let c = &v["cases"][0];
    assert!(
        !c["whole_angles_decambered"]["made_up"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_ne!(c["whole_angles_decambered"]["CL"], c["decambered"]["CL"]);
    let trim = json(&[&["trim", "--cl=1.9", "--decamber"][..], &on].concat());
    let c = &trim["cases"][0];
    let mut at = vec!["solve".to_string(), "--decamber".to_string()];
    at.push(format!("--alpha={}", c["state"]["alpha"]));
    for x in c["controls"].as_array().unwrap() {
        at.push(format!(
            "--control={}={}",
            x["name"].as_str().unwrap(),
            x["deflection"]
        ));
    }
    let at: Vec<&str> = at.iter().map(String::as_str).collect();
    let again = json(&[&at[..], &on].concat());
    let (got, want) = (&c["decambered"], &again["cases"][0]["decambered"]);
    assert!(!got["made_up"].as_array().unwrap().is_empty());
    assert_eq!(got["made_up"], want["made_up"]);
    let (a, b) = (got["CL"].as_f64().unwrap(), want["CL"].as_f64().unwrap());
    assert!((a - b).abs() < 1e-9, "{a} {b}");

    // Without the option the same state is an error, and it needs --decamber.
    let alone = [
        &["solve", "--alpha=14", "--decamber"][..],
        &own,
        &state[..1],
    ]
    .concat();
    let (code, out, err) = volar(&alone);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    // T3659: and a note says that the option does it; not with -q.
    let last: Vec<&str> = err.lines().rev().take(2).collect();
    let end = " deg is outside its polar's range -20 to 20 deg";
    assert!(last[1].ends_with(end), "{err}");
    let does = "volar solve: note: run case 1 of test.avl: this state solves with --extend-polars, \
                which carries the polars that end past stall on to 90 deg";
    assert_eq!(last[0], does);
    let (code, _, err) = volar(&[&alone[..], &["-q"]].concat());
    assert_eq!(code, Some(1));
    assert!(err.ends_with(&format!("{end}\n")), "{err}");
    let (_, _, err) = volar(&[&["trim", "--cl=1.9", "--decamber"][..], &own].concat());
    // T3828: so does it where the steps go to and fro over the polar's end and
    // don't settle, which the last bits of the numbers decide.
    let (code, _, steep) = volar(&[&["solve", "--alpha=20", "--decamber"][..], &own].concat());
    assert_eq!(code, Some(1));
    let last: Vec<&str> = steep.lines().rev().take(2).collect();
    assert_eq!(last[0], does);
    let settles = !last[1].contains(": decambering did not converge in ");
    assert!(!settles || !GLIBC_MATH && last[1].ends_with(end), "{steep}");
    let does = does.replace("volar solve", "volar trim");
    assert_eq!(err.lines().last(), Some(does.as_str()));
    let (code, out, err) = volar(&[&["solve"][..], &on].concat());
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.contains("--decamber"), "{err}");
    // Polars that end before stall can't be carried on.
    let csv = std::fs::read_to_string(d.join("deep.csv")).unwrap();
    let attached = |l: &&str| {
        let alpha = l.split(',').nth(2).unwrap().parse::<f64>();
        alpha.map_or(true, |a| a.abs() <= 8.0)
    };
    let short: String = csv
        .lines()
        .filter(attached)
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(d.join("deep.csv"), short).unwrap();
    let short = [&["solve", "--alpha=2", "--decamber"][..], &on, &state].concat();
    let (code, out, err) = volar(&short);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    let want = ALL_SHORT.replace("volar stall", "volar solve");
    assert_eq!(err.lines().last().unwrap(), want.trim_end());
    let _ = std::fs::remove_dir_all(d);
}

/// The rows of `set` up to the angle `last`.
fn cut(set: &PolarSet, last: f64) -> PolarSet {
    let n = set.alpha.iter().filter(|a| **a <= last).count();
    PolarSet {
        alpha: set.alpha[..n].to_vec(),
        cl: set.cl[..n].to_vec(),
        cd: set.cd[..n].to_vec(),
        cm: set.cm[..n].to_vec(),
        ..set.clone()
    }
}
