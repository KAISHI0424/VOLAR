//! T3049: `volar stall --control NAME=LIST` with several deflections: the
//! table's row of each is what `volar stall --control NAME=DEG` finds, bit
//! for bit, on tests/data/flap-tables (a flap with a polar per deflection)
//! and on `test.avl` with tests/data/polars' stall polar.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::{runs_dir, workspace_root};

fn wing() -> PathBuf {
    workspace_root().join("tests/data/flap-tables")
}

/// `test.avl` with its files and a side file whose polar stalls.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-stall-deflections-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["test.avl", "test.run", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["stall.polars", "stall.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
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

fn parsed(out: &str) -> Value {
    serde_json::from_str(out).unwrap()
}

/// The largest lift, its angle, the angle where stall starts and the strip,
/// as the CSV writes them, from the JSON of one deflection.
fn cells(v: &Value) -> [String; 4] {
    let text = |at: &str| match v.pointer(at) {
        Some(Value::Number(n)) if n.is_u64() => n.to_string(),
        Some(x) if x.is_number() => x.as_f64().unwrap().to_string(),
        _ => String::new(),
    };
    [
        "/CLmax/CL",
        "/CLmax/alpha",
        "/onset/alpha",
        "/onset/at/strip",
    ]
    .map(text)
}

/// Checks `args` with `NAME=LIST` against one run for each of `list`:
/// the JSON's rows, the CSV's and the lines on stderr. Returns the JSON.
fn check(dir: &Path, args: &[&str], name: &str, list: &[f64]) -> Value {
    let words: Vec<String> = list.iter().map(f64::to_string).collect();
    let many = format!("--control={name}={}", words.join(","));
    let args = [args, &["-q", "--json"]].concat();
    let (code, out, err) = stall(dir, &[&args[..], &[&many]].concat());
    let all = parsed(&out);
    assert_eq!(all["control"], json!(name));
    let plain = &args[..args.len() - 1];
    let (csv_code, csv, csv_err) = stall(dir, &[plain, &[&many]].concat());
    assert_eq!((csv_code, &csv_err), (code, &err), "{many}");
    let lines: Vec<&str> = csv.lines().collect();
    let rows = all["deflections"].as_array().unwrap();
    // T3474: with the first peaks where a row has one.
    let peaks = rows.iter().any(|r| r.get("first_peak").is_some());
    let first = if peaks {
        "first_peak,alpha_first_peak,"
    } else {
        ""
    };
    let head = format!("{name},CLmax,alpha_CLmax,{first}alpha_stall,strip,failed,message");
    assert_eq!(lines[0], head);
    assert_eq!((rows.len(), lines.len()), (list.len(), list.len() + 1));
    let mut worst = 0;
    for ((row, line), deg) in rows.iter().zip(&lines[1..]).zip(&words) {
        let at = format!("{name}={deg}");
        let one = format!("--control={at}");
        let (one_code, one_out, one_err) = stall(dir, &[&args[..], &[&one]].concat());
        worst = worst.max(one_code.unwrap());
        assert_eq!(row["deflection"].as_f64(), deg.parse().ok(), "{at}");
        let label = format!("volar stall: {name} {deg} deg: ");
        let said: Vec<&str> = err.lines().filter_map(|l| l.strip_prefix(&label)).collect();
        if one_out.is_empty() {
            // Refused alone: the same reason in the row.
            let reason = row["message"].as_str().unwrap();
            assert!(
                one_err.ends_with(&format!(": {reason}\n")),
                "{at}: {one_err}"
            );
            assert_eq!(said, [reason], "{at}");
            let empty = if peaks { ",,,,,,,," } else { ",,,,,," };
            // A strip's name holds a comma (T4023).
            let cell = match reason.contains(',') {
                true => format!("\"{reason}\""),
                false => reason.to_string(),
            };
            assert_eq!(*line, format!("{deg}{empty}{cell}"));
            assert_eq!(row["points"], json!([]), "{at}");
            assert!(row["CLmax"].is_null() && row["onset"].is_null(), "{at}");
            continue;
        }
        let v = parsed(&one_out);
        assert_eq!(row["message"], Value::Null, "{at}");
        for key in [
            "points",
            "CLmax",
            "first_peak",
            "onset",
            "critical_mach_strips",
            "near_critical_strips",
        ] {
            assert_eq!(row.get(key), v.get(key), "{at}: {key}");
        }
        for key in [
            "file", "run", "case", "polars", "swept", "Mach", "beta", "designs",
        ] {
            assert_eq!(all[key], v[key], "{at}: {key}");
        }
        let points = v["points"].as_array().unwrap();
        let failed: Vec<&Value> = points.iter().filter(|p| p["CL"].is_null()).collect();
        let mut own = cells(&v).to_vec();
        if peaks {
            let first = |key: &str| match &v["first_peak"][key] {
                Value::Null => String::new(),
                x => x.as_f64().unwrap().to_string(),
            };
            own.splice(2..2, ["CL", "alpha"].map(first));
        }
        let start = format!("{deg},{},{},", own.join(","), failed.len());
        let message = line
            .strip_prefix(&start)
            .unwrap_or_else(|| panic!("{at}: {line}"));
        // One line of the deflection holds the two of its own run.
        let own: Vec<&str> = one_err
            .lines()
            .filter(|l| !l.contains("warning: ") && !l.contains("did not solve"))
            .map(|l| l.strip_prefix("volar stall: ").unwrap())
            .collect();
        assert_eq!(said[0], own.join("; "), "{at}");
        if failed.is_empty() {
            assert_eq!((message, said.len()), ("", 1), "{at}");
        } else {
            let whole = |p: &&Value| p["alpha"].as_f64().unwrap();
            let angles: Vec<f64> = failed.iter().map(whole).collect();
            // Every angle here is a whole one, a degree from the next.
            let angles = match angles[..] {
                [first, _, _, .., last] if last - first + 1.0 == angles.len() as f64 => {
                    format!("{first} to {last}")
                }
                _ => angles
                    .iter()
                    .map(f64::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            let why = failed[0]["message"].as_str().unwrap();
            let why = format!("no solution at alpha {angles}: {why}");
            // T4031: that deflection's own run says so too, before the count.
            let told = [&plain[..plain.len() - 1], &[&one]].concat();
            let (_, _, told) = stall(dir, &told);
            let told: Vec<&str> = told.lines().rev().take(2).collect();
            assert_eq!(told[1], format!("volar stall: {why}"), "{at}");
            assert!(told[0].contains(" did not solve"), "{at}: {told:?}");
            assert!(!one_err.contains(": no solution at "), "{at}: {one_err}");
            assert_eq!(said[1..], [&why[..]], "{at}");
            assert_eq!(message.trim_matches('"'), why, "{at}");
        }
    }
    assert_eq!(code, Some(worst), "{many}: {err}");
    all
}

#[test]
fn each_row_is_the_run_at_that_deflection() {
    let args = ["wing.avl", "--alpha=0:20:21"];
    let all = check(&wing(), &args, "flap", &[0.0, 5.0, 10.0, 17.5]);
    // The flap adds lift and brings the start of stall down.
    let rows = all["deflections"].as_array().unwrap();
    let of = |at: &str| -> Vec<f64> {
        let value = |r: &Value| r.pointer(at).unwrap().as_f64().unwrap();
        rows.iter().map(value).collect()
    };
    assert!(of("/CLmax/CL").windows(2).all(|w| w[1] > w[0] + 0.02));
    assert!(of("/onset/alpha").windows(2).all(|w| w[1] < w[0] - 0.2));
}

/// Two angles outside every polar, a deflection outside the flap table, and
/// angles that never stall.
#[test]
fn what_does_not_solve_is_named() {
    let flaps = [20.0, 25.0, 0.0];
    let all = check(&wing(), &["wing.avl", "--alpha=0,8,40,50"], "flap", &flaps);
    let message = all["deflections"][1]["message"].as_str().unwrap();
    assert!(message.contains("25 deg is outside its flap table's 0 to 20 deg"));
    assert_eq!(all["deflections"][0]["points"][3]["CL"], Value::Null);
    let all = check(&wing(), &["wing.avl", "--alpha=0,4"], "flap", &[0.0, 10.0]);
    assert!(all["deflections"][0]["onset"].is_null());
    // No state at all.
    check(&wing(), &["wing.avl", "--alpha=60"], "flap", &[0.0, 10.0]);
}

/// A control without a flap table moves the lattice's lift alone; the other
/// controls, the Mach number, the sideslip and `--karman-tsien`'s strips stay
/// as given.
#[test]
fn a_control_without_a_table_beside_another() {
    let d = scratch("plain");
    let base = ["test.avl", "--polars=stall.polars", "--alpha=0:18:7"];
    let more = [
        "--control=elevator=-2",
        "--mach=0.5",
        "--beta=3",
        "--karman-tsien",
    ];
    let args = [&base[..], &more].concat();
    let all = check(&d, &args, "flap", &[-7.5, 0.0, 7.5]);
    let near = |k: usize| all["deflections"][k]["near_critical_strips"].clone();
    assert_ne!(
        near(0),
        near(2),
        "the strips near their critical Mach number"
    );
    let list = "--control=flap=-5,0,7.5";
    let (_, _, err) = stall(&d, &[&args[..], &["-q", list]].concat());
    for deg in ["-5", "0", "7.5"] {
        let one = format!("--control=flap={deg}");
        let (_, _, own) = stall(&d, &[&args[..], &["-q", &one]].concat());
        let mark = "volar stall: warning: at the largest CL, ";
        for note in own.lines().filter_map(|l| l.strip_prefix(mark)) {
            let line = format!("volar stall: warning: flap {deg} deg: at the largest CL, {note}\n");
            assert!(err.contains(&line), "{line}{err}");
        }
    }
    // Twice the same warning is one.
    assert_eq!(err.matches("read past their tables' edges").count(), 1);
    std::fs::remove_dir_all(&d).unwrap();
}

/// `FROM:TO:COUNT` is its values, and ranges and numbers mix.
#[test]
fn ranges() {
    let base = ["wing.avl", "--alpha=0,16", "-q"];
    let of = |list: &str| stall(&wing(), &[&base[..], &["--control", list]].concat());
    assert_eq!(of("flap=0:10:3"), of("flap=0,5,10"));
    assert_eq!(of("flap=15,0:10:2"), of("flap=15,0,10"));
}

#[test]
fn refusals() {
    let base = ["wing.avl", "--alpha=0"];
    for (more, want) in [
        (
            &["--control=slat=0,1"][..],
            "--control slat=0,1: wing.avl has no control named \"slat\" (its controls: flap)",
        ),
        (
            &["--control=flap=0,1", "--control=flap=0:3:2"],
            "--control flap=0,3: only one control may have several deflections, and flap has them",
        ),
        (
            &["--control=flap=3", "--control=flap=0,1"],
            "--control flap is given with one deflection and with 2",
        ),
        (
            &["--control=flap=0,1", "--control=flap=3"],
            "--control flap is given with one deflection and with 2",
        ),
        (
            &["--control=flap=0,1", "--damping"],
            "--damping needs one deflection of flap: the table over 2 has no column for it, \
             but --json does",
        ),
    ] {
        let (code, out, err) = stall(&wing(), &[&base[..], more].concat());
        let want = format!("volar stall: {want}\n");
        assert_eq!((code, &*out, &*err), (Some(1), "", &*want), "{more:?}");
    }
    let list = "must be NAME=DEG or NAME=LIST: ";
    for (given, want) in [
        (
            "flap=0,x",
            format!("{list}\"x\" is neither a finite number"),
        ),
        ("flap=0:3", format!("{list}must be FROM:TO:COUNT")),
        ("flap=0:3:1", format!("{list}must be FROM:TO:COUNT: ")),
        ("flap=,", format!("{list}\"\" is neither a finite number")),
        (
            "flap=x",
            "must be NAME=DEG: \"x\" is not a finite number".into(),
        ),
        (
            "=0,1",
            "must be NAME=DEG: the control name is missing".into(),
        ),
        ("flap", "must be NAME=DEG (a control name".into()),
    ] {
        let (code, out, err) = stall(&wing(), &[&base[..], &["--control", given]].concat());
        assert_eq!((code, &*out), (Some(2), ""), "{given}");
        assert!(err.contains(&want), "{given}: {err}");
    }
}

/// docs/stall.md's table of the largest lift by the angles' step, and
/// what it says of it: within 0.015 in steps of 1 deg and 0.1 in steps of 2
/// deg, and stall starts at the same angle whatever the step.
#[test]
fn the_page_shows_the_largest_lift_by_the_step() {
    let page = volar_testdata::doc_text("docs/stall.md");
    let table = page.split("| Flap, degrees |").nth(1).unwrap();
    let shown: Vec<&str> = table.lines().skip(2).take(5).collect();
    let of = |alpha: &str| -> Vec<(f64, f64)> {
        let args = ["wing.avl", "--alpha", alpha, "--control", "flap=0:20:5"];
        let (code, out, err) = stall(&wing(), &args);
        assert_eq!(code, Some(0), "{alpha}: {err}");
        let row = |l: &str| {
            let cells: Vec<&str> = l.split(',').collect();
            (cells[1].parse().unwrap(), cells[3].parse().unwrap())
        };
        out.lines().skip(1).map(row).collect()
    };
    let steps = ["0:20:11", "0:20:21", "0:20:101", "0:20:401"].map(of);
    for (k, line) in shown.iter().enumerate() {
        let mut row = format!("| {} |", 5 * k);
        for step in &steps {
            row += &format!(" {:.4} |", step[k].0);
        }
        assert_eq!(*line, row);
        let finest = steps[3][k];
        for (step, within) in steps.iter().zip([0.1, 0.015, 0.015, 0.0]) {
            assert!(finest.0 - step[k].0 <= within, "{line}");
            assert!((finest.1 - step[k].1).abs() <= 0.02, "{line}");
        }
    }
}

/// docs/stall.md's table is what the program prints.
#[test]
fn the_page_shows_the_table() {
    let page = volar_testdata::doc_text("docs/stall.md");
    let at = page.find("--control flap=0:20:5` ").unwrap();
    let block = page[at..].split("```text\n").nth(1).unwrap();
    let block = block.split("```").next().unwrap();
    let args = ["wing.avl", "--alpha", "0:20:11", "--control", "flap=0:20:5"];
    let (code, out, _) = stall(&wing(), &args);
    assert_eq!(code, Some(0));
    let short = |c: &str| {
        let x: Option<f64> = c.parse().ok().filter(|_| c.contains('.'));
        x.map_or_else(|| c.to_string(), |x| format!("{x:.4}"))
    };
    let row = |l: &str| l.split(',').map(short).collect::<Vec<_>>().join(",");
    let shown: Vec<String> = out.lines().map(row).collect();
    assert_eq!(block, format!("{}\n", shown.join("\n")));
}
