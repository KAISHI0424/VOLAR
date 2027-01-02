//! T3455: `volar stall --cg LIST`, a row for each place of the center of
//! gravity.
//!
//! Every row is, number for number, what the run at that place alone prints
//! (its table, its lines on stderr and its JSON), with a held moment, a trimmed
//! run case, carried-on polars and the Karman-Tsien rule too. A place where the
//! run case does not trim has its message and the others their numbers. Several
//! deflections beside it, and the options without a column, are refused.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{runs_dir, workspace_root};

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-cg-list-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let copy = |from: PathBuf, names: &dyn Fn(&str) -> bool| {
        for e in std::fs::read_dir(from).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_str().unwrap().to_string();
            if names(&name) {
                std::fs::copy(&p, d.join(name)).unwrap();
            }
        }
    };
    copy(workspace_root().join("tests/data/polars"), &|n| {
        n.ends_with(".csv") || n.ends_with(".polars")
    });
    copy(runs_dir(), &|n| {
        ["test.avl", "test.run"].contains(&n) || n.ends_with(".dat")
    });
    // A run case with the elevator at zero pitching moment, with a velocity.
    copy(workspace_root().join("tests/data/polars"), &|n| {
        n == "test.run"
    });
    std::fs::rename(d.join("test.run"), d.join("trimmed.run")).unwrap();
    std::fs::copy(runs_dir().join("test.run"), d.join("test.run")).unwrap();
    d
}

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["stall", "test.avl", "-q"])
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

const PLACES: [&str; 3] = ["0.2", "0.35", "0.5"];

#[test]
fn each_row_is_the_run_at_its_place() {
    let d = scratch("rows");
    let list = format!("--cg={}", PLACES.join(","));
    let held = "--cm-zero=elevator";
    let mut lifts = Vec::new();
    for (more, moves) in [
        (&["--polars=stall.polars", held][..], true),
        (&["--polars=stall.polars"], false),
        (&["--polars=stall.polars", "--run=trimmed.run"], true),
        (
            &["--polars=deep.polars", "--extend-polars", held, "--beta=2"],
            true,
        ),
        (
            &["--polars=stall.polars", "--karman-tsien", "--mach=0.3"],
            false,
        ),
    ] {
        let of = |cg: &str, extra: &[&str]| {
            run(&d, &[&["--alpha=0:16:9", cg][..], more, extra].concat())
        };
        let (code, csv, err) = of(&list, &[]);
        let mut rows = csv.lines();
        assert_eq!(
            rows.next(),
            Some("X_cg,CLmax,alpha_CLmax,alpha_stall,strip,failed,message")
        );
        let rows: Vec<Vec<&str>> = rows.map(|l| l.split(',').collect()).collect();
        assert_eq!(rows.len(), 3);
        let all: Value = serde_json::from_str(&of(&list, &["--json"]).1).unwrap();
        assert!(all.get("X_cg").is_none() && all.get("control").is_none());
        let mut unsolved = 0;
        for (k, place) in PLACES.iter().enumerate() {
            let one = format!("--cg={place}");
            let mut alone: Value = serde_json::from_str(&of(&one, &["--json"]).1).unwrap();
            // The JSON: its heading beside the places, the rest in its place.
            let mut row = all["places"][k].clone();
            assert_eq!(row["message"], Value::Null);
            row.as_object_mut().unwrap().remove("message");
            for key in ["points", "CLmax", "onset", "X_cg"] {
                assert_eq!(row[key], alone[key], "{more:?} {place} {key}");
                assert!(!row[key].is_null(), "{key}");
            }
            for (key, value) in row.as_object().unwrap() {
                assert_eq!(value, &alone[key], "{key}");
                alone.as_object_mut().unwrap().remove(key);
            }
            for (key, value) in alone.as_object().unwrap() {
                assert_eq!(value, &all[key], "{key}");
            }
            // The table's row.
            let number = |v: &Value| v.as_f64().unwrap();
            let cell = |c: usize| rows[k][c].parse::<f64>().unwrap();
            assert_eq!(rows[k][0], *place);
            assert_eq!(cell(1), number(&row["CLmax"]["CL"]));
            assert_eq!(cell(2), number(&row["CLmax"]["alpha"]));
            assert!((cell(3) - number(&row["onset"]["alpha"])).abs() < 1e-12);
            assert_eq!(cell(4), number(&row["onset"]["at"]["strip"]));
            // An angle without a solution at one place is named in its row.
            let failed = row["points"].as_array().unwrap().iter();
            let failed = failed.filter(|p| !p["message"].is_null()).count();
            assert_eq!(rows[k][5], failed.to_string());
            assert_eq!(rows[k][6].is_empty(), failed == 0);
            unsolved += failed;
            // Its line on stderr holds the run's two.
            let own = of(&one, &[]).2;
            let line = err
                .lines()
                .find(|l| l.starts_with(&format!("volar stall: X_cg {place}: largest")))
                .unwrap();
            let mut rest = line.split_once(": X_cg ").unwrap().1;
            rest = rest.split_once(": ").unwrap().1;
            while !rest.is_empty() {
                let whole = |l: &&str| {
                    rest.strip_prefix(l)
                        .is_some_and(|r| r.is_empty() || r.starts_with("; "))
                };
                let mut lines = own.lines().filter_map(|l| l.strip_prefix("volar stall: "));
                let part = lines.find(whole).unwrap_or_else(|| panic!("{rest}: {own}"));
                rest = rest[part.len()..].trim_start_matches("; ");
            }
        }
        assert_eq!(code, Some(i32::from(unsolved > 0)), "{more:?}: {err}");
        assert!(unsolved < 3, "{more:?}: {err}");
        let first = |k: usize| rows[k][1].parse::<f64>().unwrap();
        assert_eq!(first(0) != first(2), moves, "{more:?}");
        lifts.push([first(0), first(1), first(2)]);
    }
    // With the moment held, the weight further aft lifts more.
    assert!(lifts[0][0] < lifts[0][1] && lifts[0][1] < lifts[0][2]);
    // A range is the list of its numbers, and one number the plain table.
    let of = |cg: &str| run(&d, &["--polars=stall.polars", "--alpha=0:12:4", held, cg]);
    assert_eq!(of("--cg=0.2:0.5:3"), of(&list));
    assert!(of("--cg=0.2").1.starts_with("alpha,CL,"));
    // Below zero too.
    assert!(of("--cg=-0.1,0.1").1.contains("\n-0.1,"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_place_without_a_trim_keeps_its_row() {
    let d = scratch("untrimmed");
    // No finite deflection balances the weight that far away.
    let (far, further) = (1e160_f64.to_string(), 1e161_f64.to_string());
    let args = ["--polars=stall.polars", "--run=trimmed.run", "--alpha=0,4"];
    let of = |cg: &str| run(&d, &[&args[..], &[cg]].concat());
    let (code, alone, why) = of(&format!("--cg={far}"));
    assert_eq!((code, alone.as_str()), (Some(1), ""), "{why}");
    let why = why
        .trim_end()
        .trim_start_matches("volar stall: ")
        .to_string();
    let (code, csv, err) = of(&format!("--cg={far},0.3"));
    assert_eq!(code, Some(1));
    let rows: Vec<&str> = csv.lines().collect();
    // T3579: a CSV has a number of that size with an exponent.
    assert!(rows[1].starts_with("1e160,,,,,,"), "{csv}");
    assert!(rows[1].contains(&why.replace('"', "\"\"")), "{csv}{why}");
    let (_, other, _) = of("--cg=0.3,0.3");
    assert_eq!(rows[2], other.lines().nth(1).unwrap());
    assert!(
        err.contains(&format!("volar stall: X_cg {far}: {why}\n")),
        "{err}"
    );
    // None trims: the first one's message, and no table.
    let (code, csv, err) = of(&format!("--cg={far},{further}"));
    assert_eq!((code, csv.as_str()), (Some(1), ""));
    assert_eq!(err.trim_end(), format!("volar stall: {why}"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn what_has_no_column_is_refused() {
    let d = scratch("refused");
    let of = |more: &[&str]| {
        let args = ["--polars=stall.polars", "--alpha=0,4", "--cg=0.2,0.3"];
        let (code, out, err) = run(&d, &[&args[..], more].concat());
        assert_eq!((code, out.as_str()), (Some(1), ""), "{more:?}");
        err
    };
    assert_eq!(
        of(&["--control=flap=0,5,10"]),
        "volar stall: --cg 0.2,0.3: only one of --cg and --control may have several values, and \
         flap has 3\n"
    );
    for option in ["--damping", "--autorotation"] {
        assert_eq!(
            of(&[option]),
            format!(
                "volar stall: {option} needs one --cg: the table over 2 places has no column for it, \
                 but --json does\n"
            )
        );
    }
    let (code, _, err) = run(&d, &["--alpha=0", "--cg=0.2,aft"]);
    assert_eq!(code, Some(2));
    assert!(
        err.contains("\"aft\" is neither a finite number nor a range FROM:TO:COUNT"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(d);
}
