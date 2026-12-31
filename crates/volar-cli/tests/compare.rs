//! T2960: `volar compare FIRST SECOND [--case N] [--strips]` prints the
//! differences of two `volar solve --json` files.
//!
//! - vanilla against itself: every number of the file's cases, both columns
//!   equal, no change;
//! - vanilla against a version with another wing: every line is read back and
//!   checked against the two JSON files' numbers and their subtraction, and
//!   every number of the state, totals, controls, surfaces and strips has
//!   its line;
//! - a renamed surface and another strip count are named, with no numbers
//!   compared across them;
//! - which run cases go together: by number, one case of each file whatever
//!   its number, `--case`;
//! - numbers that only one file has, NaN written as text, and two surfaces
//!   of the same name (made by hand);
//! - files that can't be compared: the exact message, exit 1;
//! - T2967: `--changed` prints the same without the lines whose two numbers
//!   have the same digits, and without the tables that this leaves empty;
//! - T2964: `--json` holds each number of the two files bit for bit, their
//!   subtraction, and nothing the files don't have;
//! - T3269: two cases solved with `--elements=normalwash`: each source of a
//!   tail's flow in both, matched by surface and source, and no table when
//!   either file lacks it;
//! - T3032: two tables of `volar grid` or `volar sweep`: each output's
//!   largest change is the two columns' largest difference, in its row;
//!   failed rows, outputs of one table only and rows without a number; the
//!   whole text of two small tables; tables at other inputs are refused with
//!   the first input that differs;
//! - T3541: `--output` writes the table of their differences.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_aero::sweep::read_sweep_file_csv;
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// What `volar compare ARGS` prints; it must exit 0 with nothing on stderr.
fn compared(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, &[&["compare"], args].concat());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {err}");
    assert_eq!(err, "", "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// A folder with vanilla, its airfoil and run cases.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-compare-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["vanilla.avl", "vanilla.run", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    dir
}

/// Writes `name`.avl, vanilla with `edits` (each found once), and its run cases.
fn version(dir: &Path, name: &str, edits: &[(&str, &str)]) {
    let mut text = std::fs::read_to_string(dir.join("vanilla.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    for (old, new) in edits {
        assert_eq!(text.matches(old).count(), 1, "{old:?}");
        text = text.replace(old, new);
    }
    std::fs::write(dir.join(format!("{name}.avl")), text).unwrap();
    std::fs::copy(dir.join("vanilla.run"), dir.join(format!("{name}.run"))).unwrap();
}

/// Solves `cases` of `name`.avl into `name`.json, and reads it.
fn solved(dir: &Path, name: &str, cases: &str) -> Value {
    let (avl, json) = (format!("{name}.avl"), format!("{name}.json"));
    let out = volar(
        dir,
        &[
            "solve", &avl, "--json", "--case", cases, "--output", &json, "-q",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&std::fs::read(dir.join(json)).unwrap()).unwrap()
}

const TIP: &str = "0.2     5.0    1.0     0.6     0.0   0          0";

/// The change that a line shows (0 when blank) is `a - b` to 5 decimals.
#[track_caller]
fn check(line: &str, shown: [&str; 2], change: Option<&str>, a: f64, b: f64) {
    for (s, x) in shown.iter().zip([a, b]) {
        assert!((s.parse::<f64>().unwrap() - x).abs() <= 5.1e-6, "{line}");
        assert_ne!(*s, "-0.00000", "{line}");
    }
    if let Some(c) = change {
        assert!(c.starts_with(['+', '-']), "{line}");
        assert_ne!(c.trim_start_matches(['+', '-']), "0.00000", "{line}");
    }
    let c = change.map_or(0.0, |c| c.parse().unwrap());
    assert!((c - (a - b)).abs() <= 5.1e-6, "{line}: {}", a - b);
}

/// Reads `text`, the comparison of case `a` with `b`, back against them;
/// the number of lines of numbers.
fn read_back(text: &str, a: &Value, b: &Value) -> usize {
    let mut table = String::new();
    let mut lines = 0;
    let mut names: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with("first: ") || line.starts_with("second: ") || line.is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            table = line.split("  ").next().unwrap().trim().to_string();
            continue;
        }
        let cells: Vec<&str> = line.split_whitespace().collect();
        let surface = |c: &Value| {
            let all = c["surfaces"].as_array().unwrap();
            all.iter().find(|s| s["name"] == table.as_str()).cloned()
        };
        let number = |v: &Value| v.as_f64().unwrap_or_else(|| panic!("{line}: {v}"));
        if cells[0] == "strip" {
            assert_eq!(
                line,
                "  strip       Yle        cl    change      c_cl    change        cd    change     cm_c4    change"
            );
            names.clear();
            continue;
        }
        lines += 1;
        if let Ok(n) = cells[0].parse::<usize>() {
            // A strip: the columns by their places, for a blank change.
            let (p, q) = (surface(a).unwrap(), surface(b).unwrap());
            let (p, q) = (&p["strips"][n - 1], &q["strips"][n - 1]);
            let at = |i: usize| line.get(i..(i + 10).min(line.len())).unwrap_or("").trim();
            assert!((at(7).parse::<f64>().unwrap() - number(&p["Yle"])).abs() <= 5.1e-6);
            for (k, key) in ["cl", "c_cl", "cd", "cm_c4"].iter().enumerate() {
                let (u, v) = (number(&p[*key]), number(&q[*key]));
                let change = Some(at(27 + 20 * k)).filter(|c| !c.is_empty());
                let first = at(17 + 20 * k);
                check(line, [first, &format!("{v}")], change, u, v);
            }
            continue;
        }
        let name = cells[0];
        let of = |c: &Value| match table.as_str() {
            "State" => number(&c["state"][name]),
            "Totals" => number(&c["totals"][name]),
            "Controls (deg)" => {
                let all = c["controls"].as_array().unwrap();
                let one = all.iter().find(|x| x["name"] == name).unwrap();
                number(&one["deflection"])
            }
            _ => number(&surface(c).unwrap_or_else(|| panic!("table {table}"))[name]),
        };
        check(
            line,
            [cells[1], cells[2]],
            cells.get(3).copied(),
            of(a),
            of(b),
        );
    }
    lines
}

/// The lines of numbers that a comparison of `a` with a case of the same
/// surfaces has.
fn expected_lines(a: &Value, strips: bool) -> usize {
    let len = |k: &str| a[k].as_object().unwrap().len();
    let surfaces = a["surfaces"].as_array().unwrap();
    let of_strips: usize = surfaces
        .iter()
        .map(|s| s["strips"].as_array().unwrap().len())
        .sum();
    len("state")
        + len("totals")
        + a["controls"].as_array().unwrap().len()
        + 8 * surfaces.len()
        + if strips { of_strips } else { 0 }
}

#[test]
fn a_file_with_itself_has_no_change() {
    let dir = folder("itself");
    let v = solved(&dir, "vanilla", "all");
    let cases = v["cases"].as_array().unwrap();
    assert!(cases.len() > 1);
    let text = compared(&dir, &["vanilla.json", "vanilla.json", "--strips"]);
    let parts: Vec<String> = text
        .split("\nfirst: ")
        .map(|p| format!("first: {}", p.trim_start_matches("first: ")))
        .collect();
    assert_eq!(parts.len(), cases.len());
    for (part, c) in parts.iter().zip(cases) {
        assert_eq!(read_back(part, c, c), expected_lines(c, true));
        assert!(!part.contains('+'), "{part}");
        let heading = format!(
            "Plane Vanilla, run case {}: {}",
            c["case"],
            c["title"].as_str().unwrap()
        );
        assert!(
            part.starts_with(&format!("first:  {heading}\nsecond: {heading}\n\nState ")),
            "{part}"
        );
    }
}

#[test]
fn every_number_of_two_versions_is_compared() {
    let dir = folder("versions");
    version(&dir, "v2", &[(TIP, &TIP.replace("0.6 ", "0.75"))]);
    let a = solved(&dir, "v2", "all");
    let b = solved(&dir, "vanilla", "all");
    for n in 1..=a["cases"].as_array().unwrap().len() {
        let (x, y) = (&a["cases"][n - 1], &b["cases"][n - 1]);
        let case = n.to_string();
        for strips in [false, true] {
            let mut args = vec!["v2.json", "vanilla.json", "--case", &case];
            if strips {
                args.push("--strips");
            }
            let text = compared(&dir, &args);
            assert_eq!(read_back(&text, x, y), expected_lines(x, strips), "{text}");
            // The wing's area grew, so there is a change to see.
            assert!(text.contains('+'), "{text}");
            assert!(!text.contains("Only in"), "{text}");
        }
        // The other way round, the same changes with the other sign.
        let back = compared(&dir, &["vanilla.json", "v2.json", "--case", &case]);
        assert_eq!(read_back(&back, y, x), expected_lines(y, false));
    }
}

#[test]
fn surfaces_and_strips_of_one_file_only_are_named() {
    let dir = folder("surfaces");
    version(
        &dir,
        "v2",
        &[
            ("SURFACE\nV-stab\n", "SURFACE\nFin\n"),
            ("6           1.0      6 ", "6           1.0      8 "),
        ],
    );
    let a = solved(&dir, "v2", "1")["cases"][0].clone();
    let b = solved(&dir, "vanilla", "1")["cases"][0].clone();
    let text = compared(&dir, &["v2.json", "vanilla.json", "--strips"]);
    assert!(
        text.ends_with("\nOnly in the first: Fin\n\nOnly in the second: V-stab\n"),
        "{text}"
    );
    let note = "  strips not compared: 8 in the first, 6 in the second\n";
    // H-stab and its mirror image; the wing's strips are still compared.
    assert_eq!(text.matches(note).count(), 2, "{text}");
    let numbers: String = text
        .lines()
        .take_while(|l| !l.starts_with("Only in"))
        .filter(|l| !l.contains("strips not compared"))
        .map(|l| format!("{l}\n"))
        .collect();
    let fixed = a["state"].as_object().unwrap().len() + a["totals"].as_object().unwrap().len();
    let wing = a["surfaces"][0]["strips"].as_array().unwrap().len();
    assert_eq!(read_back(&numbers, &a, &b), fixed + 4 + 4 * 8 + 2 * wing);
}

#[test]
fn cases_go_together_by_number() {
    let dir = folder("cases");
    let all = solved(&dir, "vanilla", "all");
    let write = |name: &str, cases: &[usize]| {
        let cases: Vec<Value> = cases.iter().map(|&n| all["cases"][n - 1].clone()).collect();
        let text = json!({ "cases": cases }).to_string();
        std::fs::write(dir.join(name), text).unwrap();
    };
    write("a.json", &[1, 3, 2]);
    write("b.json", &[2, 4, 3]);
    write("one.json", &[1]);
    write("four.json", &[4]);
    let numbers = |args: &[&str]| -> Vec<(String, String)> {
        let text = compared(&dir, args);
        let of = |start: &str| -> Vec<String> {
            text.lines()
                .filter_map(|l| l.strip_prefix(start))
                .map(|l| l.split("run case ").nth(1).unwrap()[..1].to_string())
                .collect()
        };
        of("first: ").into_iter().zip(of("second: ")).collect()
    };
    let same = |n: &[&str]| -> Vec<(String, String)> {
        n.iter().map(|n| (n.to_string(), n.to_string())).collect()
    };
    assert_eq!(numbers(&["a.json", "b.json"]), same(&["3", "2"]));
    assert_eq!(numbers(&["b.json", "a.json"]), same(&["2", "3"]));
    assert_eq!(numbers(&["a.json", "b.json", "--case", "2"]), same(&["2"]));
    assert_eq!(numbers(&["a.json", "one.json"]), same(&["1"]));
    // One case each: compared, whatever the numbers.
    assert_eq!(
        numbers(&["one.json", "four.json"]),
        [("1".to_string(), "4".to_string())]
    );
    refused(
        &dir,
        &["a.json", "four.json"],
        "the two files have no run case of the same number",
    );
    refused(
        &dir,
        &["a.json", "b.json", "--case", "4"],
        "the first file has no run case 4",
    );
    refused(
        &dir,
        &["a.json", "b.json", "--case", "1"],
        "the second file has no run case 1",
    );
    // With --case the numbers must be equal, for one case each too.
    refused(
        &dir,
        &["one.json", "four.json", "--case", "1"],
        "the second file has no run case 1",
    );
}

#[track_caller]
fn refused(dir: &Path, args: &[&str], message: &str) {
    let out = volar(dir, &[&["compare"], args].concat());
    assert_eq!(out.status.code(), Some(1), "{args:?}");
    assert!(out.stdout.is_empty(), "{args:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("volar compare: {message}\n")
    );
}

/// The whole text of two small cases made by hand.
#[test]
fn numbers_of_one_file_only_stand_alone() {
    let dir = folder("alone");
    let strip = |cl: f64| json!({ "Yle": 0.5, "cl": cl, "c_cl": 1.0, "cd": 0.0, "cm_c4": -0.1 });
    let surface = |name: &str, area: f64, strips: Value| {
        json!({ "name": name, "area": area, "CL": 0.5, "CD": 0.0, "CY": 0.0, "Cl": 0.0, "Cm": 0.0,
                "Cn": 0.0, "CL_surface": 0.5, "strips": strips })
    };
    let a = json!({ "cases": [{
        "case": 1, "configuration": "A", "title": "cruise",
        "state": { "alpha": 1.0, "Mach": -0.000001 },
        "totals": { "CL": 0.123456, "e": "NaN" },
        "controls": [{ "name": "flap", "deflection": 5.0 }],
        "designs": [{ "name": "twist", "deflection": 1.0 }],
        "surfaces": [surface("Tail", 1.0, json!([strip(0.25)])), surface("Tail", 2.0, json!([]))],
    }]});
    let b = json!({ "cases": [{
        "case": 7, "configuration": "B", "title": "climb",
        "state": { "alpha": 2.5, "beta": 1.0, "Mach": 0.0 },
        "totals": { "CL": 0.123459, "e": 0.9 },
        "controls": [{ "name": "rudder", "deflection": -2.0 }],
        "designs": [],
        "surfaces": [surface("Tail", 1.5, json!([strip(0.5)])), surface("Tail", 1.75, json!([]))],
    }]});
    std::fs::write(dir.join("a.json"), a.to_string()).unwrap();
    std::fs::write(dir.join("b.json"), b.to_string()).unwrap();
    let head = |title: &str| format!("{title:<18}       first      second      change\n");
    let same = "  CL                   0.50000     0.50000
  CD                   0.00000     0.00000
  CY                   0.00000     0.00000
  Cl                   0.00000     0.00000
  Cm                   0.00000     0.00000
  Cn                   0.00000     0.00000
  CL_surface           0.50000     0.50000
";
    let want = [
        "first:  A, run case 1: cruise\nsecond: B, run case 7: climb\n\n",
        &head("State"),
        "  Mach                 0.00000     0.00000\n",
        "  alpha                1.00000     2.50000    -1.50000\n",
        "  beta                       -     1.00000\n\n",
        &head("Totals"),
        "  CL                   0.12346     0.12346\n",
        "  e                        NaN     0.90000\n\n",
        &head("Controls (deg)"),
        "  flap                 5.00000           -\n",
        "  rudder                     -    -2.00000\n\n",
        &head("Design variables"),
        "  twist                1.00000           -\n\n",
        &head("Tail"),
        "  area                 1.00000     1.50000    -0.50000\n",
        same,
        "\n",
        &head("Tail"),
        "  area                 2.00000     1.75000    +0.25000\n",
        same,
    ]
    .concat();
    assert_eq!(compared(&dir, &["a.json", "b.json"]), want);
    // T2967: a change too small to print keeps its line when it shows in a
    // number's last digit; numbers of one file only stay.
    let mut c = b.clone();
    c["cases"][0]["totals"]["CL"] = json!(0.1234649);
    std::fs::write(dir.join("c.json"), c.to_string()).unwrap();
    let changed = [
        "first:  A, run case 1: cruise\nsecond: B, run case 7: climb\n\n",
        &head("State"),
        "  alpha                1.00000     2.50000    -1.50000\n",
        "  beta                       -     1.00000\n\n",
        &head("Totals"),
        "  e                        NaN     0.90000\n\n",
        &head("Controls (deg)"),
        "  flap                 5.00000           -\n",
        "  rudder                     -    -2.00000\n\n",
        &head("Design variables"),
        "  twist                1.00000           -\n\n",
        &head("Tail"),
        "  area                 1.00000     1.50000    -0.50000\n\n",
        "  strip       Yle        cl    change      c_cl    change        cd    change     cm_c4    change\n",
        "      1   0.50000   0.25000  -0.25000   1.00000             0.00000            -0.10000\n\n",
        &head("Tail"),
        "  area                 2.00000     1.75000    +0.25000\n",
    ]
    .concat();
    let args = ["a.json", "b.json", "--strips", "--changed"];
    assert_eq!(compared(&dir, &args), changed);
    let last_digit = "  CL                   0.12346     0.12346\n";
    assert!(!compared(&dir, &["a.json", "c.json", "--changed"]).contains(last_digit));
    c["cases"][0]["totals"]["CL"] = json!(0.123454);
    std::fs::write(dir.join("c.json"), c.to_string()).unwrap();
    assert!(
        compared(&dir, &["a.json", "c.json", "--changed"])
            .contains("  CL                   0.12346     0.12345\n")
    );
    let strips = compared(&dir, &["a.json", "b.json", "--strips"]);
    assert!(
        strips.contains(
            "      1   0.50000   0.25000  -0.25000   1.00000             0.00000            -0.10000\n"
        ),
        "{strips}"
    );
}

#[test]
fn files_that_are_no_solve_are_refused() {
    let dir = folder("refused");
    solved(&dir, "vanilla", "1");
    let not = |name: &str| format!("{name} is not a `volar solve --json` file");
    std::fs::write(dir.join("empty.json"), "{\"cases\": []}").unwrap();
    std::fs::write(dir.join("list.json"), "[1, 2]").unwrap();
    std::fs::write(dir.join("other.json"), "{\"cases\": [{\"case\": 1}]}").unwrap();
    // Another command's cases.
    let hinge = volar(&dir, &["hinge", "vanilla.avl", "--json", "-q"]);
    assert!(hinge.status.success());
    std::fs::write(dir.join("hinge.json"), hinge.stdout).unwrap();
    for name in ["list.json", "other.json", "hinge.json"] {
        refused(&dir, &[name, "vanilla.json"], &not(name));
        refused(&dir, &["vanilla.json", name], &not(name));
    }
    refused(
        &dir,
        &["empty.json", "vanilla.json"],
        "empty.json holds no solved run case",
    );
    let out = volar(&dir, &["compare", "vanilla.avl", "vanilla.json"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with("volar compare: vanilla.avl is not a JSON file: "),
        "{err}"
    );
    let out = volar(&dir, &["compare", "vanilla.json", "missing.json"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with("volar compare: can't read missing.json: "),
        "{err}"
    );
    for args in [
        &["vanilla.json"][..],
        &["vanilla.json", "vanilla.json", "--case", "0"],
    ] {
        let out = volar(&dir, &[&["compare"], args].concat());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}

/// Checks `pair` (T2964) against the two numbers it stands for; 1.
#[track_caller]
fn check_pair(pair: &Value, a: &Value, b: &Value) -> usize {
    let change = match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => json!(a - b),
        _ => Value::Null,
    };
    assert_eq!([&pair["first"], &pair["second"]], [a, b]);
    assert_eq!(pair["change"], change);
    1
}

/// Checks one comparison of `volar compare --json` against the two cases of
/// the same surfaces it is of; how many numbers it holds.
fn check_json(c: &Value, a: &Value, b: &Value, strips: bool) -> usize {
    let mut n = 0;
    for (of, case) in [("first", a), ("second", b)] {
        assert_eq!(
            c[of],
            json!({ "case": case["case"], "configuration": case["configuration"],
                    "title": case["title"] })
        );
    }
    for key in ["state", "totals"] {
        for (k, pair) in c[key].as_object().unwrap() {
            n += check_pair(pair, &a[key][k], &b[key][k]);
        }
    }
    for (j, pair) in c["controls"].as_array().unwrap().iter().enumerate() {
        assert_eq!(pair["name"], a["controls"][j]["name"]);
        let of = |x: &Value| x["controls"][j]["deflection"].clone();
        n += check_pair(pair, &of(a), &of(b));
    }
    for (j, s) in c["surfaces"].as_array().unwrap().iter().enumerate() {
        let (p, q) = (&a["surfaces"][j], &b["surfaces"][j]);
        assert_eq!(s["name"], p["name"]);
        for (k, pair) in s.as_object().unwrap() {
            if !["name", "strips", "strip_counts"].contains(&k.as_str()) {
                n += check_pair(pair, &p[k], &q[k]);
            }
        }
        let count = |x: &Value| x["strips"].as_array().unwrap().len();
        let counts = json!({ "first": count(p), "second": count(q) });
        assert_eq!(s["strip_counts"], counts);
        if !strips {
            assert!(s.get("strips").is_none());
            continue;
        }
        assert_eq!(count(s), count(p));
        for (i, row) in s["strips"].as_array().unwrap().iter().enumerate() {
            let (u, v) = (&p["strips"][i], &q["strips"][i]);
            assert_eq!(row["Yle"], u["Yle"]);
            for key in ["cl", "c_cl", "cd", "cm_c4"] {
                check_pair(&row[key], &u[key], &v[key]);
            }
            assert_eq!(row.as_object().unwrap().len(), 5);
            n += 1;
        }
    }
    assert_eq!([&c["only_first"], &c["only_second"]], [&json!([]); 2]);
    n
}

#[test]
fn json_holds_the_files_numbers_bit_for_bit() {
    let dir = folder("json");
    version(&dir, "v2", &[(TIP, &TIP.replace("0.6 ", "0.75"))]);
    let a = solved(&dir, "v2", "all");
    let b = solved(&dir, "vanilla", "all");
    let cases = a["cases"].as_array().unwrap();
    for strips in [false, true] {
        let mut args = vec!["v2.json", "vanilla.json", "--json"];
        if strips {
            args.push("--strips");
        }
        let text = compared(&dir, &args);
        assert_eq!(text.lines().count(), 1);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!([&v["first"], &v["second"]], ["v2.json", "vanilla.json"]);
        assert_eq!(v["cases"].as_array().unwrap().len(), cases.len());
        for (n, c) in cases.iter().enumerate() {
            let found = check_json(&v["cases"][n], c, &b["cases"][n], strips);
            assert_eq!(found, expected_lines(c, strips));
        }
    }
    // A refusal has no JSON.
    refused(
        &dir,
        &["v2.json", "vanilla.json", "--json", "--case", "99"],
        "the first file has no run case 99",
    );
}

/// What only one file has is null in the other, and a surface of one file
/// only is named.
#[test]
fn json_of_different_airplanes() {
    let dir = folder("json-different");
    version(&dir, "v2", &[("SURFACE\nV-stab\n", "SURFACE\nFin\n")]);
    solved(&dir, "v2", "1");
    let mut b = solved(&dir, "vanilla", "1");
    b["cases"][0]["totals"]["CL"] = json!("NaN");
    b["cases"][0]["controls"][3]["name"] = json!("yaw");
    std::fs::write(dir.join("vanilla.json"), b.to_string()).unwrap();
    let text = compared(&dir, &["v2.json", "vanilla.json", "--json"]);
    let v: Value = serde_json::from_str(&text).unwrap();
    let c = &v["cases"][0];
    assert_eq!(c["only_first"], json!(["Fin"]));
    assert_eq!(c["only_second"], json!(["V-stab"]));
    assert_eq!(c["surfaces"].as_array().unwrap().len(), 4);
    assert_eq!(c["totals"]["CL"]["second"], "NaN");
    assert!(c["totals"]["CL"]["first"].is_f64());
    assert!(c["totals"]["CL"]["change"].is_null());
    let controls = c["controls"].as_array().unwrap();
    assert_eq!(controls.len(), 5);
    assert_eq!(controls[3]["name"], "rudder");
    assert!(controls[3]["first"].is_f64() && controls[3]["second"].is_null());
    assert_eq!(controls[4]["name"], "yaw");
    assert!(controls[4]["first"].is_null() && controls[4]["second"].is_f64());
    assert!(controls[3]["change"].is_null() && controls[4]["change"].is_null());
}

/// T2967: the full text without the lines of equal numbers, by the text's
/// own digits and, for the strips' second numbers, the files'.
#[test]
fn changed_is_the_text_without_equal_lines() {
    let dir = folder("changed");
    version(&dir, "v2", &[(TIP, &TIP.replace("0.6 ", "0.75"))]);
    let a = solved(&dir, "v2", "all");
    let b = solved(&dir, "vanilla", "all");
    let digits = |x: &Value| {
        let s = format!("{:.5}", x.as_f64().unwrap());
        if s == "-0.00000" {
            "0.00000".to_string()
        } else {
            s
        }
    };
    let (mut kept, mut left_out) = (0, 0);
    for n in 1..=a["cases"].as_array().unwrap().len() {
        let (x, y) = (&a["cases"][n - 1], &b["cases"][n - 1]);
        let case = n.to_string();
        let args = ["v2.json", "vanilla.json", "--case", &case, "--strips"];
        let full = compared(&dir, &args);
        let mut want: Vec<String> = Vec::new();
        // A table's blank line and heading, until one of its lines is kept.
        let mut heading: Vec<String> = Vec::new();
        let mut surface = String::new();
        for line in full.lines() {
            let cells: Vec<&str> = line.split_whitespace().collect();
            let differs = if line.is_empty() {
                // The strips' table goes with its surface's.
                heading.retain(|h| !h.is_empty() && h.starts_with(&surface) && !surface.is_empty());
                heading.push(String::new());
                continue;
            } else if line.starts_with("first: ") || line.starts_with("second: ") {
                true
            } else if !line.starts_with(' ') || cells[0] == "strip" {
                if cells[0] != "strip" {
                    surface = line.split("  ").next().unwrap().to_string();
                }
                heading.push(line.to_string());
                continue;
            } else if let Ok(j) = cells[0].parse::<usize>() {
                let strip = |c: &Value| {
                    let all = c["surfaces"].as_array().unwrap();
                    let s = all.iter().find(|s| s["name"] == surface.as_str());
                    s.unwrap()["strips"][j - 1].clone()
                };
                let (p, q) = (strip(x), strip(y));
                ["cl", "c_cl", "cd", "cm_c4"].iter().any(|k| {
                    let change = p[*k].as_f64().unwrap() - q[*k].as_f64().unwrap();
                    digits(&p[*k]) != digits(&q[*k]) || digits(&json!(change)) != "0.00000"
                })
            } else {
                cells.len() > 3 || cells[1] != cells[2]
            };
            if differs {
                kept += 1;
                want.append(&mut heading);
                want.push(line.to_string());
            } else {
                left_out += 1;
            }
        }
        let got = compared(&dir, &[&args[..], &["--changed"]].concat());
        assert_eq!(got.lines().collect::<Vec<_>>(), want, "case {n}");
    }
    assert!(kept > 400 && left_out > 50, "{kept} {left_out}");
    // Nothing differs from itself.
    let same = compared(
        &dir,
        &["v2.json", "v2.json", "--case", "2", "--changed", "--strips"],
    );
    let title = a["cases"][1]["title"].as_str().unwrap();
    let heading = format!("Plane Vanilla, run case 2: {title}");
    assert_eq!(
        same,
        format!("first:  {heading}\nsecond: {heading}\n\nNo number differs.\n")
    );
    let out = volar(
        &dir,
        &["compare", "v2.json", "v2.json", "--changed", "--json"],
    );
    assert_eq!(out.status.code(), Some(2));
}

/// The columns of a table's CSV: names, and each row's cells.
fn cells(csv: &str) -> (Vec<&str>, Vec<Vec<&str>>) {
    let mut lines = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
    (lines.next().unwrap(), lines.collect())
}

/// Two tables made by a command: each output's largest change, found again
/// from the two files' columns, in the JSON bit for bit and in the text.
fn check_tables(dir: &Path, first: &str, second: &str, inputs: usize) -> Value {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let (a, b) = (read(first), read(second));
    let ((names, a), (_, b)) = (cells(&a), cells(&b));
    let v: Value = serde_json::from_str(&compared(dir, &[first, second, "--json"])).unwrap();
    assert_eq!(v["first"], json!(first));
    assert_eq!(v["second"], json!(second));
    assert_eq!(v["rows"], json!(a.len()));
    assert_eq!(v["inputs"], json!(names[..inputs]));
    let text = compared(dir, &[first, second]);
    let outputs = v["outputs"].as_array().unwrap();
    assert_eq!(outputs.len(), names.len() - 1 - inputs);
    for (j, o) in outputs.iter().enumerate() {
        let j = j + inputs;
        assert_eq!(o["name"], json!(names[j]));
        let number = |s: &str| s.parse::<f64>().unwrap();
        let mut most = (0, 0.0, 0.0);
        for (row, (r, s)) in a.iter().zip(&b).enumerate() {
            let (x, y) = (number(r[j]), number(s[j]));
            if row == 0 || (x - y).abs() > f64::abs(most.1 - most.2) {
                most = (row, x, y);
            }
        }
        let largest = &o["largest"];
        assert_eq!(o["rows"], json!(a.len()));
        assert_eq!(largest["row"], json!(most.0 + 1), "{}", names[j]);
        assert_eq!(largest["first"].as_f64(), Some(most.1));
        assert_eq!(largest["second"].as_f64(), Some(most.2));
        assert_eq!(largest["change"].as_f64(), Some(most.1 - most.2));
        for at in largest["at"].as_array().unwrap() {
            let j = names.iter().position(|n| at["name"] == json!(n)).unwrap();
            assert_eq!(at["value"].as_f64(), Some(number(a[most.0][j])));
        }
        let start = format!("  {} ", names[j]);
        let line = text.lines().find(|l| l.starts_with(&start)).unwrap();
        let w: Vec<&str> = line.split_whitespace().collect();
        let change = Some(w[3]).filter(|c| c.starts_with(['+', '-']));
        check(line, [w[1], w[2]], change, most.1, most.2);
        assert_eq!(
            w[3 + usize::from(change.is_some())],
            (most.0 + 1).to_string()
        );
    }
    v
}

/// b737's grid before and after a change of the run case's `CDo` and
/// testdes's before and after a section's twist, and a geometry sweep's.
#[test]
fn two_tables_give_each_outputs_largest_change() {
    let dir = std::env::temp_dir().join(format!("volar-tables-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let f = f.unwrap().path();
        if f.is_file() {
            std::fs::copy(&f, dir.join(f.file_name().unwrap())).unwrap();
        }
    }
    let write = |args: &[&str]| {
        let out = volar(&dir, args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    let run = std::fs::read_to_string(dir.join("b737.run")).unwrap();
    let at = run.find(" CDo ").unwrap();
    let end = at + run[at..].find(['\r', '\n']).unwrap();
    let run = format!("{} CDo       =  0.200000E-01{}", &run[..at], &run[end..]);
    std::fs::write(dir.join("more.run"), run).unwrap();
    let grid = [
        "grid",
        "b737.avl",
        "--vary",
        "alpha=0:4:3",
        "--vary",
        "elevator=0:2:2",
    ];
    write(&[&grid[..], &["-o", "a.csv"]].concat());
    write(&[&grid[..], &["--run", "more.run", "-o", "b.csv"]].concat());
    let v = check_tables(&dir, "b.csv", "a.csv", 10);
    // Only the drag has the change: 0.02 of the baseline's at every state.
    for o in v["outputs"].as_array().unwrap() {
        let change = o["largest"]["change"].as_f64().unwrap();
        let want = if o["name"] == json!("CD") { 0.02 } else { 0.0 };
        assert!((change - want).abs() < 1e-15, "{o}");
        let at = o["largest"]["at"].as_array().unwrap();
        let varied: Vec<_> = at.iter().map(|p| p["name"].clone()).collect();
        assert_eq!(varied, ["alpha", "d4"]);
    }
    let changed = compared(&dir, &["b.csv", "a.csv", "--changed"]);
    assert_eq!(changed.lines().count(), 6, "{changed}");
    assert!(changed.contains("\n  CD  "), "{changed}");
    assert_eq!(
        compared(&dir, &["a.csv", "a.csv", "--changed"]),
        "first:  a.csv\nsecond: a.csv\n6 rows at the same inputs\n\nNo number differs.\n"
    );

    let grid = [
        "grid",
        "testdes.avl",
        "--vary",
        "alpha=0:8:5",
        "--derivatives",
    ];
    write(&[&grid[..], &["-o", "c.csv"]].concat());
    write(&[&grid[..], &["--design", "Des2=3", "-o", "d.csv"]].concat());
    let v = check_tables(&dir, "d.csv", "c.csv", 5);
    assert!(v["outputs"][0]["largest"]["change"].as_f64().unwrap() > 0.01);

    // `volar sweep`, whose parameters are paths of the file.
    for (name, model) in [("e", "vanilla"), ("f", "moved")] {
        let toml = format!(
            "[sweep]\nmodel = \"{model}.avl\"\n\n\
             [[parameter]]\npath = \"alpha\"\nvalues = [0, 2, 4]\n\n\
             [[parameter]]\npath = \"beta\"\nvalues = [0, 1]\n"
        );
        std::fs::write(dir.join(format!("{name}.toml")), toml).unwrap();
    }
    version(&dir, "moved", &[(TIP, &TIP.replacen("1.0", "1.4", 1))]);
    write(&["sweep", "e.toml", "-o", "e.csv"]);
    write(&["sweep", "f.toml", "-o", "f.csv"]);
    let v = check_tables(&dir, "f.csv", "e.csv", 2);
    assert_eq!(v["inputs"], json!(["alpha", "beta"]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The whole text of two small tables made by hand: columns in another
/// order, failed rows, an output of one table only and one without numbers.
#[test]
fn two_small_tables_as_text() {
    let dir = folder("small-tables");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    write(
        "a.csv",
        "alpha,flap,CL,CD,CYb,error\n0.0349065850398866,0,0.5,0.01,NaN,\n2,0,0.7,0.02,NaN,\n4,0,,,,stalled, it says\n6,0,,,,no\n",
    );
    write(
        "b.csv",
        "flap,alpha,CD,CL,CYb,Cm,error\n0,0.03490658503988661,0.01,0.5,1,0.1,\n0,2,0.0125,0.80001,1,0.1,\n0,4,0.03,0.9,1,0.1,\n0,6,,,,,no\n",
    );
    assert_eq!(
        compared(&dir, &["a.csv", "b.csv"]),
        "first:  a.csv
second: b.csv
4 rows at the same inputs

Largest change           first      second      change    row
  CL                   0.70000     0.80001    -0.10001      2  alpha 2
  CD                   0.02000     0.01250    +0.00750      2  alpha 2
  CYb               no row with a number in both

Failed in the first only: row 3

Failed in both: row 4

Only in the second: Cm
"
    );
    // The other way round, and with more failed rows than are listed.
    let text = compared(&dir, &["b.csv", "a.csv"]);
    assert!(
        text.contains("\nFailed in the second only: row 3\n"),
        "{text}"
    );
    assert!(text.contains("\nOnly in the first: Cm\n"), "{text}");
    let failed: String = (0..12).map(|k| format!("{k},,no\n")).collect();
    write("c.csv", &format!("alpha,CL,error\n{failed}"));
    let text = compared(&dir, &["c.csv", "c.csv"]);
    assert!(
        text.ends_with("\nFailed in both: rows 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more\n"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3541: `--output` writes every row's differences, the first minus the
/// second, bit for bit the subtraction of the files' numbers, in the first's
/// columns, as a table that `volar sweep`'s readers take; the text and the JSON
/// stay as they are, an existing file needs `--force`, and what can't be
/// written or compared leaves no file.
#[test]
fn the_differences_as_a_table() {
    let dir = folder("differences");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    write(
        "a.csv",
        "alpha,flap,CL,CD,CYb,error\n0.1,0,0.3,0.01,NaN,\n2,0,0.7,0.02,1,\n4,0,,,,stalled, it says\n6,0,1,1,1,\n8,0,,,,no\n",
    );
    write(
        "b.csv",
        "flap,alpha,CD,CL,Cm,CYb,error\n0,0.1000000000001,0.01,0.1,1,2,\n0,2,0.0125,0.9,1,-2,\n0,4,0.03,0.9,1,3,\n0,6,,,,,no, trim\n0,8,,,,,other\n",
    );
    let plain = compared(&dir, &["a.csv", "b.csv"]);
    assert_eq!(
        compared(&dir, &["a.csv", "b.csv", "--output", "d.csv"]),
        plain
    );
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let want = format!(
        "alpha,flap,CL,CD,CYb,error\n0.1,0,{},0,NaN,\n2,0,{},{},3,\n4,0,,,,stalled, it says\n6,0,,,,b.csv: no, trim\n8,0,,,,no\n",
        0.3 - 0.1,
        0.7 - 0.9,
        0.02 - 0.0125
    );
    assert_eq!(read("d.csv"), want);
    // T3866: numbers of any size as `csv_number` has them; the sweep editor
    // writes the same file (sweep-results.test.ts).
    let numbers = workspace_root().join("tests/data/compare-numbers");
    for name in ["a", "b"] {
        let text = std::fs::read_to_string(numbers.join(format!("{name}.csv"))).unwrap();
        write(&format!("{name}-numbers.csv"), &text);
    }
    compared(
        &dir,
        &["a-numbers.csv", "b-numbers.csv", "--output", "numbers.csv"],
    );
    let theirs = std::fs::read_to_string(numbers.join("a-minus-b.csv")).unwrap();
    assert_eq!(read("numbers.csv"), theirs);
    // T3160: and its table of the largest changes has the same numbers.
    let names = ["--json", "a-numbers.csv", "b-numbers.csv"];
    let got: serde_json::Value = serde_json::from_str(&compared(&dir, &names)).unwrap();
    let largest = std::fs::read_to_string(numbers.join("largest.json")).unwrap();
    let largest: serde_json::Value = serde_json::from_str(&largest).unwrap();
    let outputs = got["outputs"].as_array().unwrap();
    assert_eq!(largest.as_array().unwrap().len(), outputs.len());
    for (theirs, ours) in largest.as_array().unwrap().iter().zip(outputs) {
        assert_eq!(theirs["name"], ours["name"]);
        for key in ["row", "first", "second", "change"] {
            let (theirs, ours) = (&theirs["largest"][key], &ours["largest"][key]);
            assert!(ours.is_number(), "{key}");
            assert_eq!(theirs.as_f64(), ours.as_f64(), "{key}");
        }
    }
    // The programs that read such a table read this one.
    let table = read_sweep_file_csv(&read("d.csv")).unwrap();
    assert_eq!((table.parameters.len(), table.outputs.len()), (2, 3));
    assert!(compared(&dir, &["d.csv", "d.csv", "--changed"]).contains("No number differs."));
    // A file that is there stays without --force.
    write("d.csv", "mine");
    let output = ["a.csv", "b.csv", "--output", "d.csv"];
    refused(&dir, &output, "d.csv exists; add --force to replace it");
    assert_eq!(read("d.csv"), "mine");
    let forced: Value = serde_json::from_str(&compared(
        &dir,
        &[&output[..], &["--force", "--json"]].concat(),
    ))
    .unwrap();
    assert_eq!(forced["rows"], 5);
    assert_eq!(read("d.csv"), want);
    // No output in both, other inputs, and solves: no file.
    write(
        "c.csv",
        "alpha,flap,Cm,error\n0.1,0,1,\n2,0,1,\n4,0,1,\n6,0,1,\n8,0,1,\n",
    );
    write("e.csv", "alpha,flap,CL,error\n0.1,0,1,\n");
    solved(&dir, "vanilla", "1");
    for (other, why) in [
        ("c.csv", "the files have no output in both"),
        ("e.csv", "the first file has 5 rows and the second 1"),
    ] {
        refused(&dir, &["a.csv", other, "--output", "n.csv"], why);
    }
    let solves = "--output is for two tables, and these are `volar solve --json` files";
    refused(
        &dir,
        &["vanilla.json", "vanilla.json", "--output", "n.csv"],
        solves,
    );
    assert!(!dir.join("n.csv").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tables_at_other_inputs_are_refused() {
    let dir = folder("other-tables");
    solved(&dir, "vanilla", "1");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    write("a.csv", "alpha,beta,CL,error\n0,0,0.5,\n2,0,0.7,\n");
    for (other, message) in [
        (
            "alpha,beta,CL,error\n0,0,0.5,\n2,0.5,0.7,\n",
            "the rows are not at the same inputs: in row 2 beta is 0 in the first file and 0.5 in the second",
        ),
        (
            "alpha,beta,CL,error\n0,0,0.5,\n2.00000001,0,0.7,\n",
            "the rows are not at the same inputs: in row 2 alpha is 2 in the first file and 2.00000001 in the second",
        ),
        (
            "alpha,beta,CL,error\nNaN,0,0.5,\n2,0,0.7,\n",
            "the rows are not at the same inputs: in row 1 alpha is 0 in the first file and NaN in the second",
        ),
        (
            "alpha,beta,CL,error\n0,0,0.5,\n",
            "the first file has 2 rows and the second 1",
        ),
        (
            "alpha,CL,error\n0,0.5,\n2,0.7,\n",
            "the second file has no input column beta",
        ),
        (
            "alpha,beta,flap,CL,error\n0,0,0,0.5,\n2,0,0,0.7,\n",
            "the first file has no input column flap",
        ),
        (
            "alpha,beta,CL,error\n0,0,0.5,\n2,0,x,\n",
            "b.csv: line 3: not a number: 'x'",
        ),
        (
            "alpha,beta,CL\n0,0,0.5\n2,0,0.7\n",
            "b.csv: line 1: the header's last column is not 'error'",
        ),
    ] {
        write("b.csv", other);
        refused(&dir, &["a.csv", "b.csv"], message);
    }
    // Rounding in the last digits is no other input.
    write(
        "b.csv",
        "alpha,beta,CL,error\n0,1e-13,0.5,\n2.000000001,0,0.7,\n",
    );
    compared(&dir, &["a.csv", "b.csv"]);
    let kinds =
        "a.csv is a table and vanilla.json a `volar solve --json` file: compare two of one kind";
    refused(&dir, &["a.csv", "vanilla.json"], kinds);
    refused(&dir, &["vanilla.json", "a.csv"], kinds);
    for (args, option) in [
        (&["--case", "1"][..], "--case"),
        (&["--strips"], "--strips"),
    ] {
        let message = format!("{option} is for `volar solve --json` files, and these are tables");
        refused(&dir, &[&["a.csv", "a.csv"], args].concat(), &message);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Checks the `downwash` of a comparison against the two cases' own: every
/// surface and source of either once, the first's before the second's others,
/// each average bit for bit. Returns the rows and those of one file only.
fn check_downwash(c: &Value, a: &Value, b: &Value) -> (usize, usize) {
    let none = Vec::new();
    let of = |case: &Value| -> Vec<(String, f64)> {
        (case["downwash"].as_array().unwrap_or(&none).iter())
            .map(|s| {
                let name = format!("{}/{}", s["surface"], s["from"]);
                (name, s["average"].as_f64().unwrap())
            })
            .collect()
    };
    let (a, b) = (of(a), of(b));
    let mut names: Vec<&String> = a.iter().map(|(n, _)| n).collect();
    names.extend(
        b.iter()
            .map(|(n, _)| n)
            .filter(|n| a.iter().all(|(m, _)| m != *n)),
    );
    let rows = c["downwash"].as_array().unwrap();
    assert_eq!(rows.len(), names.len());
    let mut alone = 0;
    for (row, name) in rows.iter().zip(names) {
        assert_eq!(&format!("{}/{}", row["surface"], row["from"]), name);
        let value = |of: &[(String, f64)]| of.iter().find(|(n, _)| n == name).map(|(_, v)| *v);
        let (x, y) = (value(&a), value(&b));
        assert_eq!(row["first"], json!(x), "{name}");
        assert_eq!(row["second"], json!(y), "{name}");
        assert_eq!(row["change"], json!(x.zip(y).map(|(x, y)| x - y)), "{name}");
        alone += usize::from(x.is_none() || y.is_none());
    }
    (rows.len(), alone)
}

/// T3269: bd with its wing 1.5 higher, both trimmed: each source's average in
/// the two files and its change, as JSON and as text.
#[test]
fn a_tails_downwash_is_compared_source_by_source() {
    let dir = folder("downwash");
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "dat") {
            std::fs::copy(&path, dir.join(path.file_name().unwrap())).unwrap();
        }
    }
    let bd = std::fs::read_to_string(runs_dir().join("bd.avl")).unwrap();
    let bd = bd.replace("\r\n", "\n");
    assert_eq!(bd.matches("\n3.41  0.0  0.0\n").count(), 1);
    let up = bd.replace("\n3.41  0.0  0.0\n", "\n3.41  0.0  1.5\n");
    let mut files = Vec::new();
    for (name, model) in [("bd", &bd), ("up", &up)] {
        std::fs::write(dir.join(format!("{name}.avl")), model).unwrap();
        std::fs::copy(runs_dir().join("bd.run"), dir.join(format!("{name}.run"))).unwrap();
        for (suffix, elements) in [("", &["--elements=normalwash"][..]), ("-plain", &[])] {
            let model = format!("{name}.avl");
            let args = [&["solve", &*model, "--json", "-q"], elements].concat();
            let out = volar(&dir, &args);
            assert!(out.status.success(), "{args:?}");
            std::fs::write(dir.join(format!("{name}{suffix}.json")), &out.stdout).unwrap();
            if suffix.is_empty() {
                files.push(serde_json::from_slice::<Value>(&out.stdout).unwrap());
            }
        }
    }
    let case = |args: &[&str]| -> Value {
        let text = compared(&dir, &[args, &["--json"]].concat());
        serde_json::from_str::<Value>(&text).unwrap()["cases"][0].take()
    };
    let (old, new) = (&files[0]["cases"][0], &files[1]["cases"][0]);
    let c = case(&["up.json", "bd.json"]);
    assert_eq!(check_downwash(&c, new, old), (4, 0));
    // The change is there to be read.
    let rows = c["downwash"].as_array().unwrap();
    assert!(
        rows.iter()
            .all(|r| r["change"].as_f64().unwrap().abs() > 0.01)
    );

    // The text: a line per source, wide enough for its name.
    let text = compared(&dir, &["up.json", "bd.json"]);
    let table = text.split("\n\n").last().unwrap();
    let mut lines = table.lines();
    let head = lines.next().unwrap();
    let width = head.len();
    assert_eq!(
        head.split_whitespace().collect::<Vec<_>>(),
        [
            "Downwash", "by", "source", "(deg)", "first", "second", "change"
        ]
    );
    for (line, row) in lines.by_ref().zip(rows) {
        assert_eq!(line.len(), width, "{line}");
        let (name, numbers) = line.split_at(width - 36);
        let (surface, from) = (
            row["surface"].as_str().unwrap(),
            row["from"].as_str().unwrap(),
        );
        assert_eq!(name.trim(), format!("{surface} from {from}"));
        let numbers: Vec<&str> = numbers.split_whitespace().collect();
        let [first, second, change] =
            ["first", "second", "change"].map(|k| row[k].as_f64().unwrap());
        let want = [
            format!("{first:.5}"),
            format!("{second:.5}"),
            format!("{change:+.5}"),
        ];
        assert_eq!(numbers, want);
    }
    assert_eq!(lines.next(), None);

    // The same file twice: every source, no change, and nothing to print.
    let same = case(&["bd.json", "bd.json"]);
    assert_eq!(check_downwash(&same, old, old), (4, 0));
    assert!(!compared(&dir, &["bd.json", "bd.json", "--changed"]).contains("Downwash"));

    // Without it in either file there is no key and no table, and the rest is
    // as before.
    let plain = case(&["up-plain.json", "bd-plain.json"]);
    assert_eq!(plain.get("downwash"), None);
    for pair in [["up.json", "bd-plain.json"], ["up-plain.json", "bd.json"]] {
        assert_eq!(case(&pair), plain, "{pair:?}");
        assert!(!compared(&dir, &pair).contains("Downwash"), "{pair:?}");
    }
    let mut rest = c.clone();
    rest.as_object_mut().unwrap().remove("downwash");
    assert_eq!(rest, plain);

    // Sources of one file only, another order, and a case without a tail.
    let mut fewer = files[0].clone();
    let list = fewer["cases"][0]["downwash"].as_array_mut().unwrap();
    list.reverse();
    list.remove(1);
    list[0]["from"] = json!("Fuselage");
    let mut none = files[0].clone();
    none["cases"][0]["downwash"] = Value::Null;
    std::fs::write(dir.join("fewer.json"), fewer.to_string()).unwrap();
    std::fs::write(dir.join("none.json"), none.to_string()).unwrap();
    let c = case(&["up.json", "fewer.json"]);
    assert_eq!(check_downwash(&c, new, &fewer["cases"][0]), (5, 3));
    let c = case(&["fewer.json", "up.json"]);
    assert_eq!(check_downwash(&c, &fewer["cases"][0], new), (5, 3));
    let c = case(&["none.json", "up.json"]);
    assert_eq!(check_downwash(&c, &none["cases"][0], new), (4, 4));
    let c = case(&["none.json", "none.json"]);
    assert_eq!(c["downwash"], json!([]));
    assert!(!compared(&dir, &["none.json", "none.json"]).contains("Downwash"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3872: numbers too long for their column and pairs that both would read
/// 0.00000, with an exponent; every other one with five decimals as before.
#[test]
fn very_large_and_very_small_numbers_have_an_exponent() {
    let dir = folder("sizes");
    // Each output's two numbers and their texts, with the change's.
    let pairs = [
        (
            "huge",
            ["1e300", "1"],
            ["1.0000e300", "1.00000", "+1.0000e300"],
        ),
        (
            "large",
            ["1", "2e16"],
            ["1.00000", "2.0000e16", "-2.0000e16"],
        ),
        ("seven", ["1e7", "0"], ["1.0000e7", "0.00000", "+1.0000e7"]),
        (
            "last",
            ["99999.5", "-9.5"],
            ["99999.50000", "-9.50000", "+1.0001e5"],
        ),
        (
            "longer",
            ["-12345", "0"],
            ["-1.2345e4", "0.00000", "-1.2345e4"],
        ),
        ("small", ["1e-5", "0"], ["0.00001", "0.00000", "+0.00001"]),
        (
            "tiny",
            ["1e-7", "-3e-7"],
            ["1.0000e-7", "-3.0000e-7", "+4.0000e-7"],
        ),
        (
            "alone",
            ["0", "4e-6"],
            ["0.00000", "4.0000e-6", "-4.0000e-6"],
        ),
        ("beside", ["1", "1e-7"], ["1.00000", "0.00000", "+1.00000"]),
        ("equal", ["2e-7", "2e-7"], ["2.0000e-7", "2.0000e-7", ""]),
        ("round-off", ["3e-9", "-1e-17"], ["0.00000", "0.00000", ""]),
        ("zero", ["0", "-0"], ["0.00000", "0.00000", ""]),
    ];
    let names: Vec<String> = pairs.iter().map(|p| format!("trim({})", p.0)).collect();
    for (k, file) in ["a.csv", "b.csv"].iter().enumerate() {
        let cells: Vec<&str> = pairs.iter().map(|p| p.1[k]).collect();
        let text = format!("alpha,{},error\n0,{},\n", names.join(","), cells.join(","));
        std::fs::write(dir.join(file), text).unwrap();
    }
    let all = compared(&dir, &["a.csv", "b.csv"]);
    let changed = compared(&dir, &["a.csv", "b.csv", "--changed"]);
    for (name, _, [first, second, change]) in pairs {
        let name = format!("trim({name})");
        let line = format!("  {name:<16}{first:>12}{second:>12}{change:>12}      1");
        assert!(all.lines().any(|l| l == line), "{line}\n{all}");
        let differs = !change.is_empty();
        assert_eq!(changed.lines().any(|l| l == line), differs, "{changed}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
