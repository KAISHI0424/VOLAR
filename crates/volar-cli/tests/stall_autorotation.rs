//! T3382: `volar stall --autorotation`, the roll rate that a dropped wing
//! settles at, on a rectangular wing whose polar stalls at 14 deg and is flat
//! past 30 (tests/data/dropped-wing): the table's and the JSON's numbers are
//! `volar_aero::autorotation::autorotation`'s bit for bit, worked out here
//! with the library's own calls; states without a solution and rolls without
//! an end; the lines on stderr; the refusals; the page's table.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use rayon::prelude::*;
use serde_json::{Value, json};
use volar_aero::autorotation::{AutorotationSearch, autorotation};
use volar_aero::decamber::{DecamberOptions, stall_sweep};
use volar_aero::polar::{SpanPolars, strip_weights};
use volar_aero::strip_sections::strip_sections;
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::mesh::Mesh;
use volar_testdata::workspace_root;

const COLUMNS: [&str; 4] = ["p'b/2V_right", "from_right", "p'b/2V_left", "from_left"];

fn wing() -> PathBuf {
    workspace_root().join("tests/data/dropped-wing")
}

/// A new folder with these files of [`wing`].
fn scratch(tag: &str, files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-spin-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(wing().join(f), dir.join(f)).unwrap();
    }
    dir
}

fn stall(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("stall")
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// [`stall`] with `--json`: the output and stderr.
fn json_and_lines(dir: &Path, args: &[&str]) -> (Value, String) {
    let (_, text, err) = stall(dir, &[args, &["--json"]].concat());
    let v = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {err}"));
    (v, err)
}

fn json_of(dir: &Path, args: &[&str]) -> Value {
    json_and_lines(dir, args).0
}

/// The searches at `alphas` (degrees), right and left, with the aileron at
/// `aileron` degrees; `None` for a state without a solution.
fn library(alphas: &[f64], aileron: f64) -> Vec<Option<[AutorotationSearch; 2]>> {
    let dir = wing();
    let case = volar_io::case::load(&dir.join("wing.avl")).unwrap();
    let file = &case.avl;
    let mesh = Mesh::from_avl(file, &dir, false).unwrap();
    let csv = std::fs::read_to_string(dir.join("polar.csv")).unwrap();
    let polars = SpanPolars {
        tables: vec![volar_io::polar::read_polar_csv(&csv).unwrap()],
        sections: vec![vec![Some(0); 2]],
        karman_tsien: false,
        wave_drag: None,
        sweep_cos: None,
    };
    let re = vec![1e6; mesh.strips.len()];
    let weights = strip_weights(file).unwrap();
    let sections = strip_sections(&polars, &weights, &re, 0.0)
        .unwrap()
        .sections;
    let xyz = file.header.xyz_ref;
    let base = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: volar_geom::Vec3::ZERO,
        delcon: vec![aileron],
        mach: 0.0,
        xyz_ref: xyz,
        cdref: 0.0,
    };
    let prep = Prepared::new(file, &mesh, 0.0, xyz, xyz).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let radians: Vec<f64> = alphas.iter().map(|a| a.to_radians()).collect();
    let options = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let sweep = stall_sweep(&prep, &mesh, &camber, &base, &radians, &sections, options);
    let search = |p: &volar_aero::decamber::StallPoint| {
        let solution = p.solution.as_ref().ok()?;
        let at = OperatingPoint {
            alpha: p.alpha,
            ..base.clone()
        };
        let model = (file, &mesh);
        Some([true, false].map(|right| {
            autorotation(
                &prep, model, &camber, &at, &sections, solution, options, right,
            )
        }))
    };
    sweep.points.par_iter().map(search).collect()
}

/// The cells of `columns` in every row, by the header's names.
fn cells<'a>(csv: &'a str, columns: &[&str]) -> Vec<Vec<&'a str>> {
    let mut lines = csv.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = |c: &&str| header.iter().position(|h| h == c).unwrap();
    let at: Vec<usize> = columns.iter().map(at).collect();
    lines
        .map(|l| {
            let row: Vec<&str> = l.splitn(header.len(), ',').collect();
            at.iter().map(|&i| row[i]).collect()
        })
        .collect()
}

/// Every number of the table and the JSON is the function's, for both sides,
/// with the aileron up, down and at zero.
#[test]
fn the_rates_are_the_functions() {
    let [mut settled, mut none, mut jumps] = [0; 3];
    for aileron in ["0", "3", "-3"] {
        // At 22 deg, reached in steps of a degree, the moment jumps.
        let alphas = match aileron {
            "0" => (14..=28).map(f64::from).collect(),
            _ => vec![0.0, 8.0, 14.0, 17.0, 20.0, 23.0, 25.0, 28.0, 40.0],
        };
        let list: Vec<String> = alphas.iter().map(f64::to_string).collect();
        let list = list.join(",");
        let control = format!("--control=aileron={aileron}");
        let args = ["wing.avl", "--alpha", &list, &control, "--autorotation"];
        let (code, csv, err) = stall(&wing(), &args);
        assert_eq!(code, Some(0), "{err}");
        let (v, lines) = json_and_lines(&wing(), &args);
        assert_eq!(lines, err);
        let want = library(&alphas, aileron.parse().unwrap());
        let mut fastest = (0.0, 0.0);
        for (k, row) in cells(&csv, &COLUMNS).iter().enumerate() {
            let sides = want[k].as_ref().unwrap();
            let got = &v["points"][k]["autorotation"];
            assert_eq!(got.as_object().unwrap().len(), 2);
            for (i, side) in ["right", "left"].iter().enumerate() {
                let s = &sides[i];
                let found = s.found.as_ref();
                let rate = found.map(|a| a.rate);
                let what = format!("aileron {aileron}, {} deg, {side}", alphas[k]);
                let cell = |j: usize| row[2 * i + j].parse::<f64>().ok();
                assert_eq!([cell(0), cell(1)], [rate, s.driven_from], "{what}");
                let empty = row[2 * i].is_empty();
                assert!(empty == rate.is_none() && row[2 * i + 1] != "-0", "{what}");
                let message = s.stopped.as_ref().map(ToString::to_string);
                let want = json!({
                    "rate": rate,
                    "from": s.driven_from,
                    "moment": found.map(|a| a.moment + 0.0),
                    "Clp": found.and_then(|a| a.damping),
                    "to": s.to,
                    "message": message,
                });
                assert_eq!(got[side], want, "{what}");
                if let Some(a) = found {
                    settled += 1;
                    jumps += usize::from(a.damping.is_none());
                    assert_eq!(a.rate > 0.0, i == 0, "{what}");
                    if a.rate.abs() > fastest.0 {
                        fastest = (a.rate.abs(), alphas[k]);
                    }
                } else {
                    none += 1;
                }
            }
        }
        // T3417: the least angle from which on every row has a rate.
        let calm = (0..alphas.len())
            .filter(|&k| {
                want[k]
                    .as_ref()
                    .is_none_or(|s| s.iter().all(|s| s.found.is_none()))
            })
            .map(|k| alphas[k])
            .fold(f64::MIN, f64::max);
        // The aileron alone rolls the wing at any angle.
        let from = alphas.iter().copied().find(|a| *a > calm);
        let least = if aileron == "0" {
            14.0..=20.0
        } else {
            0.0..=0.0
        };
        assert!(from.is_some());
        assert_eq!(v["autorotation_from"], json!(from));
        let on = from.map_or(String::new(), |a| {
            assert!(least.contains(&a), "{a}");
            format!(", and at every angle given from alpha {a:.4} deg on")
        });
        let line = format!(
            "volar stall: a dropped wing keeps rolling at a p'b/2V of up to {:.4}, at alpha \
             {:.4} deg{on}\n",
            fastest.0, fastest.1
        );
        assert!(err.ends_with(&line), "{line}{err}");
    }
    assert!(
        settled >= 20 && none >= 10 && jumps >= 1,
        "{settled} {none} {jumps}"
    );
}

/// The other columns are those without the option, `--damping`'s come first,
/// and without it neither the table nor the JSON has a trace of it.
#[test]
fn the_other_columns_stay() {
    let args = ["wing.avl", "--alpha", "0,20", "--damping"];
    let (_, plain, _) = stall(&wing(), &args);
    let (_, csv, _) = stall(&wing(), &[&args[..], &["--autorotation"]].concat());
    let start = "alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,Clp,Cl_d(aileron),";
    let header = format!("{start}{},message", COLUMNS.join(","));
    assert_eq!(csv.lines().next(), Some(&*header));
    for (with, without) in csv.lines().zip(plain.lines()) {
        let with: Vec<&str> = with.split(',').collect();
        assert_eq!([&with[..9], &with[13..]].concat().join(","), without);
    }
    let v = json_of(&wing(), &[&args[..], &["--autorotation"]].concat());
    let mut bare = v.clone();
    let from = bare.as_object_mut().unwrap().remove("autorotation_from");
    assert_eq!(from, Some(json!(20.0)));
    for p in bare["points"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("autorotation").unwrap();
    }
    assert_eq!(bare, json_of(&wing(), &args));
}

/// Below stall every roll dies out: empty cells, null, and a line. A state
/// without a solution has empty cells and one null. A polar that ends too
/// early leaves the rate out but not the one the roll starts at, and a warning
/// says where the search ended.
#[test]
fn the_empty_cells() {
    let args = ["wing.avl", "--alpha", "0,8", "--autorotation"];
    let (code, csv, err) = stall(&wing(), &args);
    assert_eq!(code, Some(0));
    assert_eq!(cells(&csv, &COLUMNS), [[""; 4]; 2]);
    let line = "volar stall: a dropped wing's roll dies out at the angles given\n";
    assert!(
        err.ends_with(line) && !err.contains("no steady roll"),
        "{err}"
    );
    let v = json_of(&wing(), &args);
    let left = &v["points"][1]["autorotation"]["left"];
    assert_eq!((&left["rate"], &left["from"]), (&Value::Null, &Value::Null));
    assert_eq!(v.get("autorotation_from"), Some(&Value::Null));

    let dir = scratch("spin", &["wing.avl", "wing.run", "wing.polars"]);
    // The polar's rows to 30 deg only.
    let csv = std::fs::read_to_string(wing().join("polar.csv")).unwrap();
    let kept: Vec<&str> = csv.lines().filter(|l| !l.contains(",0,60,")).collect();
    assert_eq!(kept.len() + 1, csv.lines().count());
    std::fs::write(dir.join("polar.csv"), kept.join("\n") + "\n").unwrap();
    let args = ["wing.avl", "--alpha", "22,60,22", "--autorotation"];
    let (code, csv, err) = stall(&dir, &args);
    assert_eq!(code, Some(1));
    let rows = cells(&csv, &COLUMNS);
    assert_eq!(rows[1], [""; 4], "{csv}");
    assert_eq!(
        [rows[0][0], rows[0][1], rows[2][2]],
        ["", "0.06", ""],
        "{csv}"
    );
    let v = json_of(&dir, &args);
    let points = &v["points"];
    assert_eq!(points[1]["autorotation"], Value::Null);
    let right = &points[0]["autorotation"]["right"];
    assert!(right["rate"].is_null() && right["Clp"].is_null() && right["moment"].is_null());
    assert_eq!(right["from"], json!(0.06));
    let (to, why) = (
        right["to"].as_f64().unwrap(),
        right["message"].as_str().unwrap(),
    );
    assert!(
        to > 0.06 && why.contains("outside its polar's range"),
        "{why}"
    );
    let note = format!(
        "volar stall: warning: no steady roll found at alpha 22 deg and at 1 more angle, where \
         the roll still drives itself at the search's end: past p'b/2V {to:.2}, {why}\n"
    );
    assert!(err.contains(&note), "{note}{err}");
    let line = "volar stall: a dropped wing drives its roll on, but no rate where it settles was \
                found\nvolar stall: 1 of 3 states did not solve\n";
    assert!(err.ends_with(line), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3417: the angle from which on every state has a rate, whatever the order of
/// the angles: a state without a rate, or without a solution, moves it past
/// its own, and with none after it there is no such angle.
#[test]
fn the_angle_from_which_every_state_rolls() {
    let of = |alphas: &str| {
        let args = ["wing.avl", "--alpha", alphas, "--autorotation"];
        let (v, err) = json_and_lines(&wing(), &args);
        let said = err
            .lines()
            .find_map(|l| l.split_once(", and at every angle given from alpha "))
            .map(|(_, a)| a.strip_suffix(" deg on").unwrap().parse::<f64>().unwrap());
        assert_eq!(v["autorotation_from"].as_f64(), said, "{alphas}");
        said
    };
    assert_eq!(of("0,8,20,25,28"), Some(20.0));
    assert_eq!(of("28,25,8,0"), Some(25.0));
    // From the first one on, and twice at one angle.
    assert_eq!(of("25"), Some(25.0));
    assert_eq!(of("0,25,28,25"), Some(25.0));
    // The last angle has none: 88 degrees are past the search's reach.
    assert_eq!(of("0,8"), None);
    let args = ["wing.avl", "--alpha", "0,25,88", "--autorotation"];
    let (last, err) = json_and_lines(&wing(), &args);
    let end = &last["points"][2]["autorotation"];
    let rate = |side: &str| end[side]["rate"].is_number();
    assert!(!rate("right") && !rate("left"), "{end}");
    assert_eq!(last["autorotation_from"], Value::Null);
    assert!(err.contains("keeps rolling") && !err.contains("every angle"));
}

/// Half an airplane and a table over several deflections are refused.
#[test]
fn the_refusals() {
    let args = [
        "wing.avl",
        "--alpha=20",
        "--control=aileron=0,1",
        "--autorotation",
    ];
    let (code, out, err) = stall(&wing(), &args);
    let want = "volar stall: --autorotation needs one deflection of aileron: the table over 2 has \
                no column for it\n";
    assert_eq!((code, &*out, &*err), (Some(1), "", want));

    let dir = scratch("half", &["wing.run", "wing.polars", "polar.csv"]);
    let text = std::fs::read_to_string(wing().join("wing.avl")).unwrap();
    let half = text
        .replace("\n0 0 0.0\n", "\n1 0 0.0\n")
        .replace("YDUPLICATE\n0.0\n", "");
    assert_eq!(half.len() + 15, text.len());
    std::fs::write(dir.join("wing.avl"), half).unwrap();
    let (code, out, err) = stall(&dir, &["wing.avl", "--alpha=20", "--autorotation", "-q"]);
    let want = "volar stall: run case 1 of wing.avl: autorotation needs both halves of the \
                airplane, and the file has one and its image (iYsym 1)\n";
    assert_eq!((code, &*out, &*err), (Some(1), "", want));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The page's table is the command's.
#[test]
fn the_page() {
    let args = ["wing.avl", "--alpha", "12:28:9", "--autorotation"];
    let v = json_of(&wing(), &args);
    let mut table = String::new();
    for p in v["points"].as_array().unwrap() {
        let right = &p["autorotation"]["right"];
        let cell = |key: &str| {
            let x = right[key].as_f64();
            x.map_or("none".to_string(), |x| format!("{x:.2}"))
        };
        let (alpha, rate) = (p["alpha"].as_f64().unwrap(), cell("rate"));
        table += &format!("| {alpha:.0} | {rate} | {} |\n", cell("from"));
    }
    let page = volar_testdata::doc_text("docs/decambering.md");
    assert!(page.contains(&table), "{table}");
    assert!(page.contains("quasi-steady"));
}
