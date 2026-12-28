//! T3487: `volar stall --refine`, the largest lift (or the first peak) in
//! steps of 0.05 deg: the same whatever the step of the angles, bit for bit
//! what a sweep over the fine angles finds, and nothing else moves.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{runs_dir, workspace_root};

/// tests/data/flap-tables, and `test.avl` with tests/data/polars' files.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-refine-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for from in ["polars", "flap-tables"] {
        for e in std::fs::read_dir(workspace_root().join("tests/data").join(from)).unwrap() {
            let p = e.unwrap().path();
            std::fs::copy(&p, d.join(p.file_name().unwrap())).unwrap();
        }
    }
    // After the polars' folder, which has a test.run of its own.
    for f in ["test.avl", "test.run", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    d
}

fn stall(dir: &Path, args: &[&str]) -> (String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("stall")
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    let (stdout, err) = (text(out.stdout), text(out.stderr));
    assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
    (stdout, err)
}

fn number(v: &Value, at: &str) -> f64 {
    let x = v.pointer(at).and_then(Value::as_f64);
    x.unwrap_or_else(|| panic!("no number at {at}: {v}"))
}

/// The fine angles between `from` and `to` (degrees) as the page tells them,
/// for `--alpha`.
fn fine(from: f64, to: f64) -> String {
    let (first, last) = ((from * 20.0).round() as i64, (to * 20.0).round() as i64);
    let all = (first..=last).map(|i| (i as f64 / 20.0).to_string());
    all.collect::<Vec<_>>().join(",")
}

/// The flapped wing of docs/decambering.md: steps of 5, 2, 1, 0.5, 0.2 and
/// 0.05 deg find one largest lift, at one angle, for each deflection; it is
/// the page's in the finest steps.
#[test]
fn the_step_of_the_angles_no_longer_counts() {
    let d = scratch("steps");
    let page = volar_testdata::doc_text("docs/decambering.md");
    let table = page.split("| Flap, degrees |").nth(1).unwrap();
    let table: Vec<&str> = table.lines().skip(2).take(5).collect();
    let mut first: Option<Vec<(f64, f64)>> = None;
    for count in [5, 11, 21, 41, 101, 401] {
        let alphas = format!("--alpha=0:20:{count}");
        let args = ["wing.avl", &alphas, "--control=flap=0:20:5"];
        let (plain, _) = stall(&d, &args);
        let (out, err) = stall(&d, &[&args[..], &["--refine"]].concat());
        let mut lines = out.lines();
        assert_eq!(
            lines.next().unwrap(),
            "flap,CLmax,alpha_CLmax,refined,alpha_refined,alpha_stall,strip,failed,message"
        );
        let mut found = Vec::new();
        for ((line, was), shown) in lines.zip(plain.lines().skip(1)).zip(&table) {
            let cells: Vec<&str> = line.split(',').collect();
            // Every other cell is as without the option.
            let rest = [&cells[..3], &cells[5..]].concat().join(",");
            assert_eq!(rest, was, "{count}");
            let (cl, at): (f64, f64) = (cells[3].parse().unwrap(), cells[4].parse().unwrap());
            assert!(shown.ends_with(&format!("| {cl:.4} |")), "{count}: {line}");
            assert!(
                err.contains(&format!("the largest CL is {cl:.5} at {at:.4} deg")),
                "{err}"
            );
            found.push((cl, at));
        }
        assert_eq!(found.len(), 5);
        let first = first.get_or_insert_with(|| found.clone());
        for (a, b) in first.iter().zip(&found) {
            assert!((a.0 - b.0).abs() <= 1e-8, "{count}: {a:?} {b:?}");
            assert!((a.1 - b.1).abs() <= 1e-9, "{count}: {a:?} {b:?}");
        }
    }
    let angles: Vec<String> = first
        .unwrap()
        .iter()
        .map(|r| format!("{:.2}", r.1))
        .collect();
    assert_eq!(angles, ["17.25", "17.15", "16.40", "16.55", "15.50"]);
    let _ = std::fs::remove_dir_all(d);
}

/// The refined lift is the largest of a sweep over the fine angles, to the
/// last bit, also with a control that holds the moment; the first angle is the
/// last one given below the peak without a stalled strip and the last one the
/// first a degree past it. The rest of the JSON, the CSV and stderr are those
/// without the option.
#[test]
fn it_is_a_sweep_over_the_fine_angles() {
    let d = scratch("sweep");
    let polars = ["test.avl", "--polars=deep.polars", "--extend-polars"];
    let held = [&polars[..], &["--cm-zero=elevator"]].concat();
    let climbs = [&polars[..], &["--control=flap=5"]].concat();
    // The model and its options, the angles, those of the fine ones' ends, and
    // the peak's name.
    let cases: [(&[&str], &str, [f64; 2], &str); 5] = [
        (&["wing.avl"], "0:20:21", [16.0, 18.0], "CLmax"),
        (&["wing.avl"], "0:20:5", [10.0, 20.0], "CLmax"),
        (&held, "0:20:11", [4.0, 8.0], "CLmax"),
        (&climbs, "0:30:31", [2.0, 4.0], "first_peak"),
        // The largest angle ends the search less than a degree past the peak.
        (&["wing.avl"], "0,10,16.5,17", [16.5, 17.0], "CLmax"),
    ];
    for (model, alphas, [from, to], of) in cases {
        let alphas = format!("--alpha={alphas}");
        let args = [model, &[&*alphas]].concat();
        let refine = [&args[..], &["--refine"]].concat();
        let ((csv, err), (csv2, err2)) = (stall(&d, &args), stall(&d, &refine));
        assert_eq!(csv, csv2, "{args:?}");
        let json = |args: &[&str]| -> Value {
            let (out, _) = stall(&d, &[args, &["--json"]].concat());
            serde_json::from_str(&out).unwrap()
        };
        let (was, mut v) = (json(&args), json(&refine));
        let r = v.as_object_mut().unwrap().remove("refined").unwrap();
        assert_eq!(v, was, "{args:?}");
        assert_eq!(r["of"], of);
        let ends = [number(&r, "/from"), number(&r, "/to")];
        for (a, b) in ends.iter().zip([from, to]) {
            assert!((a - b).abs() < 1e-9, "{args:?}: {ends:?}");
        }
        // One line more on stderr, right after the largest lift's.
        let (cl, at) = (number(&r, "/CL"), number(&r, "/alpha"));
        let what = if of == "CLmax" {
            "largest CL"
        } else {
            "first peak"
        };
        let mut line = format!(
            "volar stall: in steps of 0.05 deg from alpha {from:.4} to {to:.4} deg the {what} \
             is {cl:.5} at {at:.4} deg"
        );
        if let Some(deg) = r.get("trim") {
            line += &format!(", held by elevator {:.4} deg", deg.as_f64().unwrap());
        }
        assert_eq!(
            r.get("trim").is_some(),
            model.contains(&"--cm-zero=elevator")
        );
        let mut lines: Vec<&str> = err2.lines().collect();
        let k = lines.iter().position(|l| *l == line);
        let k = k.unwrap_or_else(|| panic!("no {line}: {err2}"));
        assert!(lines[k - 1].starts_with("volar stall: largest CL "));
        lines.remove(k);
        assert_eq!(lines, err.lines().collect::<Vec<_>>());
        // The sweep over the fine angles themselves.
        let alphas = format!("--alpha={}", fine(from, to));
        let whole = json(&[model, &[&*alphas]].concat());
        assert_eq!(number(&whole, "/CLmax/CL"), cl, "{args:?}");
        assert_eq!(number(&whole, "/CLmax/alpha"), at, "{args:?}");
        if let Some(deg) = r.get("trim") {
            let points = whole["points"].as_array().unwrap();
            let top = points.iter().find(|p| p["CL"] == r["CL"]).unwrap();
            assert_eq!(&top["trim"], deg);
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The first peak too: steps of 1, 0.5 and 0.25 deg over a lift that climbs
/// again find one, and so do places of the center of gravity with the moment
/// held. Steps of 2 deg pass over the peak of the flap at 10 deg, and then the
/// search is about the largest lift, as the page says.
#[test]
fn the_first_peak_and_the_places() {
    let d = scratch("first");
    let base = [
        "test.avl",
        "--polars=deep.polars",
        "--extend-polars",
        "--refine",
    ];
    let rows = |more: &[&str]| -> Vec<Vec<String>> {
        let (out, _) = stall(&d, &[&base[..], more].concat());
        let cells = |l: &str| l.split(',').map(String::from).collect();
        out.lines().map(cells).collect()
    };
    let near = |a: &str, b: f64, within: f64| {
        let a: f64 = a.parse().unwrap();
        assert!((a - b).abs() <= within, "{a} {b}");
    };
    let peaks = [(1.223394, 6.4), (1.191526, 3.6), (1.158989, 0.75)];
    for count in [16, 31, 61] {
        let alphas = format!("--alpha=0:30:{count}");
        let table = rows(&[&alphas, "--control=flap=0,5,10"]);
        let of = |name: &str| table[0].iter().position(|c| c == name).unwrap();
        assert_eq!(of("refined"), of("first_peak") + 2);
        for (row, (cl, at)) in table[1..].iter().zip(peaks) {
            if count == 16 && row[0] == "10" {
                assert_eq!(row[of("first_peak")], "");
                near(&row[of("alpha_refined")], 21.85, 1e-9);
                continue;
            }
            near(&row[of("refined")], cl, 5e-7);
            near(&row[of("alpha_refined")], at, 1e-9);
        }
    }
    for count in [11, 21] {
        let alphas = format!("--alpha=0:20:{count}");
        let table = rows(&[&alphas, "--cg=0.2,0.3", "--cm-zero=elevator"]);
        assert_eq!(table[0][3..5], ["refined", "alpha_refined"]);
        for (row, cl) in table[1..].iter().zip([1.189434, 1.218657]) {
            near(&row[3], cl, 5e-7);
            near(&row[4], 5.65, 1e-9);
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// T3490: with strips stalled at every angle given the search starts from such
/// a state, and the line, the JSON and nothing else say so: the flap at 10 deg
/// from 0 deg on finds the lift far past the stall, and from -6 deg on the peak
/// at the stall, without the note.
#[test]
fn a_search_from_a_stalled_state_says_so() {
    let d = scratch("stalled");
    let base = [
        "test.avl",
        "--polars=deep.polars",
        "--extend-polars",
        "--control=flap=10",
        "--refine",
    ];
    let note = " deg (strips are stalled at the first of these already: give smaller angles too)";
    for (alphas, at, stalled) in [
        ("--alpha=0:30:16", 21.85, true),
        ("--alpha=-6:18:13", 0.75, false),
        // No strip is stalled at the largest lift, the first angle: no note.
        ("--alpha=-8,-9,-10", f64::NAN, false),
    ] {
        let args = [&base[..], &[alphas]].concat();
        let (out, err) = stall(&d, &[&args[..], &["--json"]].concat());
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v.pointer("/refined/from_stalled").is_some(), stalled, "{v}");
        if at.is_finite() {
            let of = number(&v, "/refined/alpha");
            assert!((of - at).abs() < 1e-9, "{alphas}: {of}");
        }
        let first = number(&v, "/refined/from");
        let points = v["points"].as_array().unwrap();
        let start = points.iter().find(|p| p["alpha"] == first).unwrap();
        assert_eq!(start["stalled"] != serde_json::json!([]), stalled);
        assert_eq!(err.contains(note), stalled, "{err}");
        assert_eq!(err.matches("already").count(), usize::from(stalled));
        // The page has both.
        if at.is_finite() {
            let page = volar_testdata::doc_text("docs/decambering.md");
            let cl = number(&v, "/refined/CL");
            let shown = [format!("{cl:.4} at {at} deg"), format!("{cl:.4} at {at}.")];
            assert!(shown.iter().any(|s| page.contains(s)), "{shown:?}");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// One angle: nothing to search between, and no word of a search.
#[test]
fn one_angle_has_nothing_between() {
    let d = scratch("one");
    let args = ["wing.avl", "--alpha=17"];
    let refine = [&args[..], &["--refine"]].concat();
    assert_eq!(stall(&d, &args), stall(&d, &refine));
    let (out, _) = stall(&d, &[&refine[..], &["--json"]].concat());
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v.get("refined").is_none());
    let _ = std::fs::remove_dir_all(d);
}
