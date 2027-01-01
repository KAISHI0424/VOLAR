//! T3749: `volar stall --at-cl`: the state found is the one that `volar stall`
//! has at that angle, on a plain wing, with a control that holds the moment,
//! below zero and over deflections; a lift out of reach is told.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::workspace_root;

/// test.avl with its run case and the polar that stalls at 14 deg.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-stall-at-cl-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let runs = workspace_root().join("reference/avl-3.52/runs");
    let polars = workspace_root().join("tests/data/polars");
    for (from, names) in [
        (&runs, &["test.avl", "sd7037.dat"][..]),
        (&polars, &["test.run", "stall.polars", "stall.csv"]),
    ] {
        for f in names {
            std::fs::copy(from.join(f), dir.join(f)).unwrap();
        }
    }
    dir
}

fn stall(dir: &Path, args: &[&str]) -> (Value, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["stall", "test.avl", "--polars=stall.polars", "--json"])
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    let json = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {err}"));
    (json, err)
}

/// What the option adds to stderr.
fn line(err: &str, cl: &str) -> String {
    let start = format!("volar stall: CL {cl}");
    let own = err.lines().find(|l| l.starts_with(&start));
    own.unwrap_or_else(|| panic!("{err}"))["volar stall: ".len()..].to_string()
}

#[test]
fn the_state_is_that_of_a_row_at_its_angle() {
    let dir = folder("row");
    let still = "--control=elevator=0";
    for (alphas, cl, more) in [
        ("--alpha=-6:20:14", 0.8, &[still][..]),
        ("--alpha=-6:20:3", 0.8, &[still, "--induced-drag"]),
        ("--alpha=-6:20:14", 1.2, &[still, "--induced-drag"]),
        ("--alpha=-20:4:13", -0.3, &[still]),
        ("--alpha=-6:12:10", 0.8, &["--cm-zero=elevator"]),
        (
            "--alpha=-6:12:4",
            1.1,
            &["--cm-zero=elevator", "--induced-drag"],
        ),
    ] {
        let what = format!("{alphas} {cl} {more:?}");
        let asked = format!("--at-cl={cl}");
        let (plain, quiet) = stall(&dir, &[&[alphas], more].concat());
        let (mut with, err) = stall(&dir, &[&[alphas, &asked[..]], more].concat());
        let got = with.as_object_mut().unwrap().remove("at_CL").unwrap();
        assert_eq!(with, plain, "{what}: the rest unchanged");
        assert_eq!(err.lines().count(), quiet.lines().count() + 1);
        assert_eq!(got["message"], Value::Null, "{what}");
        let number = |v: &Value| v.as_f64().unwrap();
        assert_eq!(number(&got["CL"]), cl);
        let alpha = number(&got["alpha"]);
        let (own, _) = stall(&dir, &[&[&format!("--alpha={alpha}")[..]], more].concat());
        let row = &own["points"][0];
        assert!((number(&row["CL"]) - cl).abs() < 1e-8, "{what}: {row}");
        for key in ["CDvis", "Cm", "CDind"] {
            assert_eq!(got.get(key).is_some(), row.get(key).is_some(), "{key}");
            if let Some(v) = got.get(key) {
                let off = number(v) - number(&row[key]);
                assert!(off.abs() < 1e-8, "{what} {key}: {got} {row}");
            }
        }
        assert_eq!(got["stalled"], 0, "{what}");
        assert_eq!(row["stalled"], serde_json::json!([]), "{what}");
        let held = more.contains(&"--cm-zero=elevator");
        assert_eq!(got.get("trim").is_some(), held);
        let trim = got.get("trim").map(number);
        if let Some(trim) = trim {
            let off = trim - number(&row["trim"]);
            assert!(off.abs() < 1e-6, "{what}: {got} {row}");
            assert!(number(&got["Cm"]).abs() < 1e-9);
        }
        let held = trim.map_or_else(String::new, |t| format!(", held by elevator {t:.4} deg"));
        let induced = got
            .get("CDind")
            .map_or_else(String::new, |cd| format!(", CDind {:.5}", number(cd)));
        let want = format!(
            "CL {cl:.4} at alpha {alpha:.4} deg{held}: CDvis {:.5}{induced}, Cm {:.5}, no strip stalled",
            number(&got["CDvis"]),
            number(&got["Cm"])
        )
        .replace("Cm -0.00000", "Cm 0.00000");
        assert_eq!(line(&err, &format!("{cl:.4}")), want);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn past_the_first_stalled_strip_and_out_of_reach() {
    let dir = folder("reach");
    let still = "--control=elevator=0";
    // Between the first strip's stall at 10.9 deg and CLmax.
    let (got, err) = stall(&dir, &["--alpha=0:14:15", "--at-cl=1.232", still]);
    let at = &got["at_CL"];
    let n = at["stalled"].as_u64().unwrap();
    assert!((1..20).contains(&n), "{at}");
    assert!(line(&err, "1.2320").ends_with(&format!("{n} strips stalled")));
    for (alphas, cl, want) in [
        (
            "--alpha=0:20:21",
            "1.5",
            "the largest CL is 1.2395 at alpha 13.0000 deg",
        ),
        (
            "--alpha=0,2,4",
            "1.2",
            "the largest CL is 0.9661 at alpha 4.0000 deg; a larger angle may carry it",
        ),
        (
            "--alpha=2,4",
            "0.1",
            "the least CL is 0.8414 at alpha 2.0000 deg; a smaller angle may carry it",
        ),
    ] {
        let (got, err) = stall(&dir, &[alphas, "--at-cl", cl, still]);
        let want = format!("no angle given carries it, {want}");
        let of: f64 = cl.parse().unwrap();
        let json = serde_json::json!({"CL": of, "alpha": null, "message": want});
        assert_eq!(got["at_CL"], json);
        assert_eq!(
            line(&err, &format!("{of:.4}")),
            format!("CL {of:.4}: {want}")
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_table_over_deflections_has_one_each() {
    let dir = folder("list");
    let args = ["--alpha=-6:12:10", "--at-cl=0.8", "--control=elevator=0"];
    let (all, err) = stall(&dir, &[&args[..], &["--control=flap=0,10"]].concat());
    let mut angles = Vec::new();
    for (k, flap) in ["0", "10"].into_iter().enumerate() {
        let one = format!("--control=flap={flap}");
        let (alone, own) = stall(&dir, &[&args[..], &[&one]].concat());
        let got = &all["deflections"][k]["at_CL"];
        assert_eq!(*got, alone["at_CL"], "flap {flap}");
        let want = format!("volar stall: flap {flap} deg: {}\n", line(&own, "0.8000"));
        assert!(err.contains(&want), "{err}");
        angles.push(got["alpha"].as_f64().unwrap());
    }
    assert!(angles[1] < angles[0] - 3.0, "{angles:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3753: each of several lifts has the entry and the line of its own run, in
/// the order asked, also one that no angle carries; one lift alone keeps the
/// object.
#[test]
fn several_lifts_have_the_entry_of_each_alone() {
    let dir = folder("several");
    let lifts = ["0.9", "-0.2", "0.4", "9", "0.9"];
    for more in [
        &["--control=elevator=0"][..],
        &["--cm-zero=elevator", "--induced-drag"],
        &["--control=elevator=0", "--control=flap=0,10"],
        &["--control=elevator=0", "--cg=0.4,0.5"],
    ] {
        let run = |cl: &str| {
            let cl = format!("--at-cl={cl}");
            stall(&dir, &[&["--alpha=-12:12:9", &cl[..]], more].concat())
        };
        // Every `at_CL` of a JSON, taken out of it.
        let take = |v: &mut Value| -> Vec<Value> {
            let rows = match v.get("deflections").is_some() {
                true => Some("deflections"),
                false => v.get("places").map(|_| "places"),
            };
            let of = |v: &mut Value| v.as_object_mut().unwrap().remove("at_CL").unwrap();
            match rows {
                Some(key) => v[key].as_array_mut().unwrap().iter_mut().map(of).collect(),
                None => vec![of(v)],
            }
        };
        let (mut all, err) = run(&lifts.join(","));
        let got = take(&mut all);
        assert_eq!(
            got.len(),
            1 + usize::from(more.len() > 1 && !more[1].contains("drag"))
        );
        let lines = |err: &str| -> Vec<String> {
            let own = err
                .lines()
                .filter(|l| l.contains("CL ") && l.contains(": CL"));
            let own = own.filter(|l| l.contains("strip") || l.contains("no angle given"));
            own.map(str::to_string).collect()
        };
        let mut want = vec![Vec::new(); got.len()];
        for (k, cl) in lifts.iter().enumerate() {
            let (mut one, own) = run(cl);
            for (table, at) in take(&mut one).into_iter().enumerate() {
                assert_eq!(got[table][k], at, "{more:?} {cl}");
                // With the flap down no angle lifts as little as -0.2.
                let none = *cl == "9" || (*cl == "-0.2" && table == 1 && more[1].contains("flap"));
                assert_eq!(at["alpha"].is_null(), none, "{more:?} {at}");
                want[table].push(at);
            }
            assert_eq!(one, all, "{more:?} {cl}: the rest unchanged");
            for line in lines(&own) {
                assert!(lines(&err).contains(&line), "{line}: {err}");
            }
        }
        assert_eq!(got, want.into_iter().map(Value::from).collect::<Vec<_>>());
        assert_eq!(lines(&err).len(), lifts.len() * got.len(), "{err}");
    }
    // In the order asked, not that of the lifts.
    let (_, err) = stall(
        &dir,
        &["--alpha=-6:12:7", "--at-cl=0.9,0.4", "--control=elevator=0"],
    );
    assert!(err.find("CL 0.9000 at") < err.find("CL 0.4000 at"), "{err}");
    assert!(err.contains("CL 0.9000 at"), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_page_quotes_the_line() {
    let page = volar_testdata::doc_text("docs/stall.md");
    let start = "`volar stall test.avl --polars stall.polars ";
    let command = &page[page
        .find(&format!("{start}--alpha=-6:20:14 --cm-zero"))
        .unwrap()..];
    let command = &command[start.len()..];
    let args: Vec<&str> = command[..command.find('`').unwrap()].split(' ').collect();
    let dir = folder("page");
    let (_, err) = stall(&dir, &args);
    let want = format!("```text\n{}\n```", line(&err, "0.8000"));
    assert!(page.contains(&want), "{want}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_option_that_is_no_number_is_refused() {
    let dir = folder("refused");
    for bad in ["nan", "inf", "x", "0.4,", "0.4;0.6", ""] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["stall", "test.avl", "--polars=stall.polars", "--alpha=0"])
            .arg(format!("--at-cl={bad}"))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{bad}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains("--at-cl <LIST>"), "{err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
