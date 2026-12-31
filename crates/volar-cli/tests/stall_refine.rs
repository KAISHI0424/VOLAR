//! T3487: `volar stall --refine`, the largest lift (or the first peak) in
//! steps of 0.05 deg: the same whatever the step of the angles, bit for bit
//! what a sweep over the fine angles finds, and nothing else moves. With a
//! control's stops the largest lift that it holds between them too, to 0.01 deg
//! where a stop is what ends it (T3491), also where the angles step over the
//! stops (T3497).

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

/// The flapped wing of docs/stall.md: steps of 5, 2, 1, 0.5, 0.2 and
/// 0.05 deg find one largest lift, at one angle, for each deflection; it is
/// the page's in the finest steps.
#[test]
fn the_step_of_the_angles_no_longer_counts() {
    let d = scratch("steps");
    let page = volar_testdata::doc_text("docs/stall.md");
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
    assert_eq!(angles, ["17.15", "17.00", "16.25", "15.95", "15.80"]);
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
    let held = [&polars[..], &["--cm-zero=elevator", "--cg=0.3"]].concat();
    let climbs = [&polars[..], &["--control=flap=5"]].concat();
    // The model and its options, the angles, those of the fine ones' ends, and
    // the peak's name.
    let cases: [(&[&str], &str, [f64; 2], &str); 5] = [
        (&["wing.avl"], "0:20:21", [16.0, 18.0], "CLmax"),
        (&["wing.avl"], "0:20:5", [10.0, 20.0], "CLmax"),
        (&held, "0:20:11", [4.0, 8.0], "CLmax"),
        (&climbs, "0:30:31", [3.0, 5.0], "first_peak"),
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
    let peaks = [(1.228849, 6.85), (1.197928, 4.05), (1.166348, 1.25)];
    for count in [16, 31, 61] {
        let alphas = format!("--alpha=0:30:{count}");
        let table = rows(&[&alphas, "--control=flap=0,5,10"]);
        let of = |name: &str| table[0].iter().position(|c| c == name).unwrap();
        assert_eq!(of("refined"), of("first_peak") + 2);
        for (row, (cl, at)) in table[1..].iter().zip(peaks) {
            if count == 16 && row[0] == "10" {
                assert_eq!(row[of("first_peak")], "");
                near(&row[of("alpha_refined")], 26.65, 1e-9);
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
        for (row, cl) in table[1..].iter().zip([1.189075, 1.218267]) {
            near(&row[3], cl, 5e-7);
            near(&row[4], 6.1, 1e-9);
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// T3490: with strips stalled at every angle given the search starts from such
/// a state, and the line, the JSON and nothing else say so: the flap at 10 deg
/// from 2 deg on finds the lift far past the stall, and from -6 deg on the peak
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
        ("--alpha=2:30:15", 22.3, true),
        ("--alpha=-6:18:13", 1.25, false),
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
            let page = volar_testdata::doc_text("docs/stall.md");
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

/// T3491: with the stops of the control that holds the moment, the largest
/// lift between them is found to a hundredth of a degree whatever the step of
/// the angles: it is the largest of the states of a sweep in steps of 0.01 deg
/// whose deflection is between them. The rest of the JSON is the one without
/// the option, but for `refined`, which the stops leave as it is.
#[test]
fn the_largest_lift_within_the_stops() {
    let d = scratch("stops");
    let base = ["test.avl", "-q", "--polars=stall.polars", "--json"];
    let json = |more: &[&str]| -> Value {
        let (out, _) = stall(&d, &[&base[..], more].concat());
        serde_json::from_str(&out).unwrap()
    };
    // The lift and the deflection every 0.01 deg from 7 to 12.5.
    let hundredths = |cg: &[&str]| -> Vec<[f64; 3]> {
        let v = json(&[&["--alpha=7:12.5:551", "--cm-zero=elevator"], cg].concat());
        let points = v["points"].as_array().unwrap();
        let of = |p: &Value| ["/alpha", "/CL", "/trim"].map(|at| number(p, at));
        points.iter().map(of).collect()
    };
    let (home, moved): (&[&str], &[&str]) = (&[], &["--cg=0.2"]);
    let rows = [(home, hundredths(home)), (moved, hundredths(moved))];
    // The place, the stops, whether they take the peak of all states, and the
    // angle.
    let cases = [
        (moved, [-10.0, 15.0], true),
        (home, [3.0, 15.0], true),
        (home, [-25.0, -3.0], true),
        (home, [-25.0, 15.0], false),
    ];
    for (cg, [least, most], cut) in cases {
        let held = format!("--cm-zero=elevator={least}:{most}");
        let (_, rows) = rows.iter().find(|r| r.0 == cg).unwrap();
        let within = rows.iter().filter(|r| least <= r[2] && r[2] <= most);
        let top = within.max_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
        for steps in ["0:20:11", "0:20:41", "0,4,8.5,13,14,15.5"] {
            let steps = format!("--alpha={steps}");
            let args = [&[&*steps, &*held], cg].concat();
            let (was, mut v) = (json(&args), json(&[&args[..], &["--refine"]].concat()));
            let whole = v.as_object_mut().unwrap().remove("refined").unwrap();
            let stops = v["stops"].as_object_mut().unwrap();
            let r = stops.remove("refined").unwrap();
            assert_eq!(v, was, "{args:?}");
            let [at, cl, trim] = ["/alpha", "/CL", "/trim"].map(|key| number(&r, key));
            assert!(least <= trim && trim <= most, "{args:?}: {r}");
            assert_eq!(r["of"], "CLmax");
            assert!(number(&r, "/from") < at && at < number(&r, "/to"), "{r}");
            assert!(cl >= number(&was, "/stops/CLmax/CL") - 1e-9, "{r}");
            if cut {
                // A stop ends it, and the state is that of the sweep.
                for (found, own) in [at, cl, trim].iter().zip(top) {
                    assert!((found - own).abs() < 1e-7, "{args:?}: {r}, {top:?}");
                }
                assert!((trim - least).min(most - trim) < 0.04, "{args:?}: {r}");
                assert!(cl < number(&whole, "/CL") - 1e-3, "{r}, {whole}");
            } else {
                assert_eq!(r, whole, "{args:?}");
                // The largest of every fifth of the hundredths.
                let fives = rows.iter().step_by(5);
                let fifth = fives.max_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
                for (found, own) in [at, cl, trim].iter().zip(fifth) {
                    assert!((found - own).abs() < 1e-7, "{args:?}: {r}, {fifth:?}");
                }
                assert!(cl <= top[1] + 1e-9, "{args:?}: {r}, {top:?}");
            }
        }
    }
    // The line on stderr, after the stops' own.
    let args = [
        "test.avl",
        "--polars=stall.polars",
        "--alpha=0:20:11",
        moved[0],
    ];
    let held = "--cm-zero=elevator=-10:15";
    let (_, err) = stall(&d, &[&args[..], &[held, "--refine"]].concat());
    let lines: Vec<&str> = err.lines().collect();
    let k = lines
        .iter()
        .position(|l| l.contains(" stays within its stops "));
    assert_eq!(
        lines[k.unwrap() + 1],
        "volar stall: in steps of 0.05 deg from alpha 6.0000 to 10.0000 deg, and of 0.01 to a \
         stop, the largest CL that elevator holds within its stops is 1.10809 at 8.7200 deg, \
         held by elevator -9.9852 deg"
    );
    // Stops that the control is between at no angle given.
    let none = ["--alpha=0:20:5", "--cm-zero=elevator=20:30", "--refine"];
    let v = json(&none);
    assert!(v["stops"]["CLmax"].is_null() && v["stops"].get("refined").is_none());
    let (_, err) = stall(
        &d,
        &[&["test.avl", "--polars=stall.polars"], &none[..]].concat(),
    );
    assert!(!err.contains("holds within its stops"), "{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// T3497: stops that the control passes between two of the angles, held at
/// neither of them, get the lift that finer angles find; `CLmax`, `from` and
/// `to` stay null. Also where the angles go down again, and in the table over
/// places.
#[test]
fn stops_passed_between_the_angles() {
    let d = scratch("passed");
    let base = ["test.avl", "-q", "--polars=stall.polars", "--refine"];
    let run = |alphas: &str, stops: &str, more: &[&str]| -> (String, String) {
        let held = format!("--cm-zero=elevator={stops}");
        let alphas = format!("--alpha={alphas}");
        stall(&d, &[&base[..], &[&*alphas, &*held], more].concat())
    };
    let json = |alphas: &str, stops: &str| -> Value {
        serde_json::from_str(&run(alphas, stops, &["--json"]).0).unwrap()
    };
    for (stops, least, most) in [("-2:0", -2.0, 0.0), ("4:7", 4.0, 7.0), ("8:11", 8.0, 11.0)] {
        let fine = json("0:12:25", stops);
        let want = &fine["stops"]["refined"];
        assert!(!fine["stops"]["CLmax"].is_null());
        for coarse in ["0:15:4", "15,10,5,0"] {
            let v = json(coarse, stops);
            let got = &v["stops"];
            for key in ["CLmax", "from", "to"] {
                assert!(got[key].is_null(), "{stops}: {got}");
            }
            for key in ["/CL", "/alpha", "/trim"] {
                let (a, b) = (number(&got["refined"], key), number(want, key));
                assert!(
                    (a - b).abs() < 1e-7,
                    "{coarse} {stops} {key}: {got}, {want}"
                );
            }
            let trim = number(got, "/refined/trim");
            assert!(least <= trim && trim <= most, "{got}");
        }
    }
    // The words say both; a row over places has the refined lift alone.
    let words = ["test.avl", "--polars=stall.polars", "--refine"];
    let given = ["--alpha=0:10:3", "--cm-zero=elevator=8:11"];
    let (_, err) = stall(&d, &[&words[..], &given].concat());
    let none = "at no angle given does elevator hold the moment within its stops at 8 and 11 deg";
    assert!(err.contains(none), "{err}");
    assert!(err.contains(" the largest CL that elevator holds within its stops is "));
    let (csv, _) = run("0:10:3", "8:11", &["--cg=0.45,0.5"]);
    let mut rows = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
    let head = rows.next().unwrap();
    let cells = |row: &[&str]| {
        ["CLmax_stops", "refined_stops"].map(|name| {
            let k = head.iter().position(|h| *h == name).unwrap();
            row[k].parse::<f64>().ok()
        })
    };
    let rows: Vec<_> = rows.map(|row| cells(&row)).collect();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .any(|[own, fine]| own.is_none() && fine.is_some()),
        "{csv}"
    );
    // Stops beyond every deflection, and none passed.
    for stops in ["20:30", "-60:-40"] {
        let v = json("0:15:4", stops);
        assert!(v["stops"].get("refined").is_none(), "{v}");
    }
    let _ = std::fs::remove_dir_all(d);
}
