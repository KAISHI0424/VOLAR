//! T3448: `volar stall --cm-zero CONTROL`, the stall curve with the pitching
//! moment held at zero.
//!
//! test.avl with a polar that stalls at 19 deg on its wing and stabilizer
//! (tests/data/polars/stall.polars): every solved row has no moment left, and
//! before stall it is the row that the command gives with the control set to
//! that deflection; with polars of the lattice's own slope the deflections are
//! those `volar derivs --cm-zero` trims to; an angle where the control holds
//! nothing has a message; the JSON and the table over several deflections
//! have the same numbers; a control with a flap table takes its polars along
//! (T3452); `--cg` moves the point that the moment is about;
//! every refusal's message.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{runs_dir, workspace_root};

/// A folder with test.avl, its run file and airfoils, and the side files
/// `stall.polars` and `line.polars`, whose sections have the slope 2 pi and
/// neither drag nor moment.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-cm0-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if ["test.avl", "test.run"].contains(&name.as_str()) || name.ends_with(".dat") {
            std::fs::copy(&p, d.join(name)).unwrap();
        }
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["stall.csv", "stall.polars"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    let mut line = "re,mach,alpha,cl,cd,cm\n".to_string();
    for deg in -30..=60_i32 {
        let a = f64::from(if deg > 50 { 100 - deg } else { deg });
        let cl = 2.0 * std::f64::consts::PI * a.to_radians().sin();
        line += &format!("1e6,0,{deg},{cl},0,0\n");
    }
    std::fs::write(d.join("line.csv"), line).unwrap();
    let side = std::fs::read_to_string(d.join("stall.polars")).unwrap();
    let side = side.replace("stall.csv", "line.csv");
    std::fs::write(d.join("line.polars"), side).unwrap();
    d
}

fn volar(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

const STALL: [&str; 5] = ["stall", "test.avl", "-q", "--polars", "stall.polars"];

/// The numbers of a row of the CSV; an empty cell and a word are NaN.
fn numbers(row: &str) -> Vec<f64> {
    row.split(',')
        .map(|c| c.parse().unwrap_or(f64::NAN))
        .collect()
}

/// Every solved row has no moment; the deflection takes the lift down once
/// the nose has to be held up, and before stall each row is the one of
/// `--control elevator=` that deflection. The largest lift is less than with
/// the elevator held. The angle without a solution has its message and
/// no deflection, and the lattice's lift is that of the elevator as
/// the run case has it.
#[test]
fn every_row_has_no_moment_left() {
    let dir = scratch("rows");
    let angles = ["--alpha", "0:20:11,26"];
    let trim = ["--cm-zero", "elevator"];
    let (code, csv, err) = volar(&dir, &[&STALL[..], &angles, &trim].concat());
    assert_eq!(code, Some(1), "{err}");
    let mut lines = csv.lines();
    assert_eq!(
        lines.next().unwrap(),
        "alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,trim(elevator),message"
    );
    let rows: Vec<&str> = lines.collect();
    assert_eq!(rows.len(), 12);
    let mut before = 0;
    let mut last = f64::INFINITY;
    for row in &rows[..11] {
        let cells = numbers(row);
        assert!(cells[4].abs() < 1e-8, "{row}");
        // A stable airplane: more angle, more of the tail's download.
        assert!(cells[7] < last, "{row}");
        last = cells[7];
        if cells[5] > 0.0 {
            continue;
        }
        before += 1;
        let (alpha, elevator) = (cells[0].to_string(), format!("elevator={}", cells[7]));
        let set = ["--alpha", &alpha, "--control", &elevator];
        let (code, one, err) = volar(&dir, &[&STALL[..], &set].concat());
        assert_eq!(code, Some(0), "{err}");
        let one = numbers(one.lines().nth(1).unwrap());
        for k in 1..5 {
            let off = (one[k] - cells[k]).abs();
            assert!(off < 1e-8, "column {k}: {} {}", one[k], cells[k]);
        }
    }
    assert_eq!(before, 6);
    let unsolved = rows[11];
    let cells: Vec<&str> = unsolved.splitn(9, ',').collect();
    assert_eq!(
        [&cells[..2], &cells[3..8]].concat(),
        ["26", "", "", "", "", "", ""]
    );
    let why = "\"decambering did not converge in ";
    assert!(cells[8].starts_with(why), "{unsolved}");
    // The lines on stderr: the largest lift with its deflection, and where
    // stall starts.
    let largest = |err: &str| -> (f64, String) {
        let line = err.lines().find(|l| l.contains("largest CL")).unwrap();
        let cl = line.split(' ').nth(4).unwrap().parse().unwrap();
        (cl, line.to_string())
    };
    let (held, line) = largest(&err);
    let at_12 = numbers(rows[6]);
    assert_eq!(
        line,
        format!(
            "volar stall: largest CL {:.5} at alpha 12.0000 deg, held by elevator {:.4} deg",
            at_12[1], at_12[7]
        )
    );
    assert!(
        err.contains("volar stall: stall starts at alpha 10.90"),
        "{err}"
    );
    let (_, untrimmed, free) = volar(&dir, &[&STALL[..], &angles].concat());
    assert!(largest(&free).0 > held + 0.005, "{free}");
    let free = untrimmed.lines().last().unwrap();
    assert_eq!(free.split(',').nth(2), Some(cells[2]));

    // The page's table of both curves.
    let page = volar_testdata::doc_text("docs/stall.md");
    let table = page.split("| `CL`, held | elevator |").nth(1).unwrap();
    let mut seen = 0;
    for line in table.lines().skip(2).take_while(|l| l.starts_with('|')) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let row = |csv: &str| {
            let of = |l: &&str| l.split(',').next() == Some(cells[1]);
            numbers(csv.lines().find(of).unwrap())
        };
        let (free, held) = (row(&untrimmed), row(&csv));
        let want = [free[1], free[4], held[1]].map(|x| format!("{x:.3}"));
        assert_eq!(cells[2..5], want, "{line}");
        assert_eq!(cells[5], format!("{:.2}", held[7]));
        seen += 1;
    }
    assert_eq!(seen, 5);

    // The JSON has the same numbers.
    let (code, json, _) = volar(&dir, &[&STALL[..], &angles, &trim, &["--json"]].concat());
    assert_eq!(code, Some(1));
    let v: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["cm_zero"], "elevator");
    for (row, p) in rows.iter().zip(v["points"].as_array().unwrap()) {
        let cells = numbers(row);
        for (key, k) in [
            ("CL", 1),
            ("CL_lattice", 2),
            ("CDvis", 3),
            ("Cm", 4),
            ("trim", 7),
        ] {
            let cell = Some(cells[k]).filter(|x| !x.is_nan());
            assert_eq!(p[key].as_f64(), cell, "{key} of {row}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Where stall starts is looked for between the angles with the moment held
/// there too: a sweep in steps of 7 degrees gives the angle that one in steps
/// of 0.25 brackets.
#[test]
fn stall_starts_at_the_trimmed_state() {
    let dir = scratch("onset");
    let onset = |alphas: &str| {
        let more = ["--alpha", alphas, "--cm-zero", "elevator", "--json"];
        let (code, json, err) = volar(&dir, &[&STALL[..], &more].concat());
        assert_eq!(code, Some(0), "{err}");
        serde_json::from_str::<Value>(&json).unwrap()
    };
    let (coarse, fine) = (onset("0,7,14"), onset("10.5:11:3"));
    let at = |v: &Value, key: &str| v["onset"][key].as_f64().unwrap();
    let (found, below) = (at(&coarse, "alpha"), at(&coarse, "below"));
    assert!(below < found && found - below <= 0.01, "{below} {found}");
    assert!((found - at(&fine, "alpha")).abs() <= 0.01);
    let stalled = |k: usize| fine["points"][k]["stalled"].as_array().unwrap().len();
    assert_eq!((stalled(1), stalled(2)), (0, 6), "{fine}");
    assert!((10.75..=11.0).contains(&found), "{found}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// With polars of the lattice's own lift the strips have the lattice's lift,
/// and the deflections are those `volar derivs` trims to at the same angle.
/// (AVL's near-field moment has the wake along the x axis: the gap grows with
/// the angle.)
#[test]
fn without_stall_the_deflections_are_the_trim() {
    let dir = scratch("trim");
    // Without the airfoils: the polars have no camber's moment.
    let avl = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let mut flat = String::new();
    let mut lines = avl.lines();
    while let Some(line) = lines.next() {
        if line.starts_with("AFIL") {
            lines.next();
        } else {
            flat += &format!("{line}\n");
        }
    }
    assert!(flat.lines().count() < avl.lines().count());
    std::fs::write(dir.join("test.avl"), flat).unwrap();
    let args = ["stall", "test.avl", "-q", "--polars=line.polars"];
    let more = ["--alpha=-2,0,2,6", "--cm-zero=elevator"];
    let (code, csv, err) = volar(&dir, &[&args[..], &more].concat());
    assert_eq!(code, Some(0), "{err}");
    for (row, bound) in csv.lines().skip(1).zip([0.06, 0.09, 0.13, 0.22]) {
        let cells = numbers(row);
        let alpha = format!("--alpha={}", cells[0]);
        let args = ["derivs", "test.avl", &alpha, "--cm-zero=elevator"];
        let (code, listing, err) = volar(&dir, &args);
        assert_eq!(code, Some(0), "{err}");
        let of = |l: &&str| l.trim_start().starts_with("elevator ");
        let line = listing.lines().find(of).unwrap();
        let want: f64 = line.split('=').nth(1).unwrap().trim().parse().unwrap();
        let off = (cells[7] - want).abs();
        assert!(off < bound, "{row}: {want} {off:.4}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// With several deflections of another control each has its own trimmed curve:
/// the rows and lines of the runs with one deflection.
#[test]
fn each_flap_deflection_has_its_own_trim() {
    let dir = scratch("flaps");
    let common = ["--alpha", "4:16:7", "--cm-zero", "elevator"];
    let (code, csv, err) = volar(
        &dir,
        &[&STALL[..], &common, &["--control=flap=0,10"]].concat(),
    );
    assert_eq!(code, Some(0), "{err}");
    for (k, flap) in ["0", "10"].into_iter().enumerate() {
        let set = format!("--control=flap={flap}");
        let (_, json, one) = volar(&dir, &[&STALL[..], &common, &[&set, "--json"]].concat());
        let v: Value = serde_json::from_str(&json).unwrap();
        let row = numbers(csv.lines().nth(k + 1).unwrap());
        let clmax = &v["CLmax"];
        assert_eq!(clmax["CL"].as_f64(), Some(row[1]));
        assert_eq!(clmax["alpha"].as_f64(), Some(row[2]));
        assert_eq!(v["onset"]["alpha"].as_f64(), Some(row[3]));
        // The lines of the one run, all in the row's.
        let own: Vec<&str> = one
            .lines()
            .filter(|l| !l.contains("warning"))
            .map(|l| l.strip_prefix("volar stall: ").unwrap())
            .collect();
        assert!(own[0].contains("held by elevator") && own.len() >= 2);
        let line = format!("volar stall: flap {flap} deg: {}", own.join("; "));
        assert!(err.lines().any(|l| l == line), "{line}: {err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A control that does not move the moment holds nothing: the row and the exit
/// code say so. The roll columns are those of the state that is trimmed.
#[test]
fn what_no_deflection_holds_and_the_rolls_about_the_trim() {
    let dir = scratch("rudder");
    let (code, csv, err) = volar(
        &dir,
        &[&STALL[..], &["--alpha=6", "--cm-zero=rudder"]].concat(),
    );
    assert_eq!(code, Some(1), "{err}");
    let row = csv.lines().nth(1).unwrap();
    assert!(
        row.contains(",,,,,,\"no deflection up to 60 deg holds the pitching moment at zero: Cm 0.1693 is left at "),
        "{row}"
    );
    assert!(
        err.ends_with(
            "no state solved\nvolar stall: no solution at alpha 6: no deflection up to 60 deg holds \
             the pitching moment at zero: Cm 0.1693 is left at 0.00 deg\nvolar stall: 1 of 1 states \
             did not solve\n"
        ),
        "{err}"
    );

    let rolls = ["--alpha=8", "--damping"];
    let (_, csv, _) = volar(
        &dir,
        &[&STALL[..], &rolls, &["--cm-zero=elevator"]].concat(),
    );
    let header: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    assert_eq!(header[7..10], ["trim(elevator)", "Clp", "Cl_d(flap)"]);
    let trimmed = numbers(csv.lines().nth(1).unwrap());
    let set = format!("--control=elevator={}", trimmed[7]);
    let (_, csv, _) = volar(&dir, &[&STALL[..], &rolls, &[&set]].concat());
    let one = numbers(csv.lines().nth(1).unwrap());
    for (a, b) in trimmed[8..13].iter().zip(&one[7..12]) {
        assert!((a - b).abs() < 1e-8, "{a} {b}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3453: `--cg X` gives the table of a run file with that `X_cg`, trimmed by
/// the elevator or not and for a run case that trims itself, and works without
/// a run file; the JSON says where it is. A foremost center of gravity takes
/// more download of the tail: less lift that the airplane can hold.
#[test]
fn the_center_of_gravity_moves() {
    let dir = scratch("cg");
    let runs = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let line = |x: &str| format!(" X_cg      =  {x}     Lunit");
    let trims = " alpha        ->  CL          =   0.70000    ";
    let direct = " alpha        ->  alpha       =   0.00000    ";
    assert!(runs.contains(&line("0.500000")) && runs.contains(direct));
    for (name, x, alpha) in [
        ("moved.run", "0.300000", direct),
        ("trims.run", "0.500000", trims),
        ("both.run", "0.300000", trims),
    ] {
        let text = runs.replace(&line("0.500000"), &line(x));
        std::fs::write(dir.join(name), text.replace(direct, alpha)).unwrap();
    }
    let angles = ["--alpha", "0,8,12"];
    let held = ["--cm-zero", "elevator"];
    for more in [&held[..], &["--control=elevator=-3"], &[]] {
        for (of, with) in [("test.run", "moved.run"), ("trims.run", "both.run")] {
            let args = [&STALL[..], &angles, more].concat();
            let got = volar(&dir, &[&args[..], &["--run", of, "--cg", "0.3"]].concat());
            let want = volar(&dir, &[&args[..], &["--run", with]].concat());
            assert_eq!(got.0, Some(0), "{}", got.2);
            assert_eq!(got, want, "{of} {more:?}");
            let stays = volar(&dir, &[&args[..], &["--run", of]].concat());
            assert_ne!(got.1, stays.1, "{of} {more:?}");
        }
    }
    let largest = |x: &str| {
        let more = ["--alpha", "4:14:6", "--cg", x, "--json"];
        let (code, json, err) = volar(&dir, &[&STALL[..], &held, &more].concat());
        assert_eq!(code, Some(0), "{err}");
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["X_cg"], x.parse::<f64>().unwrap());
        v["CLmax"]["CL"].as_f64().unwrap()
    };
    let (fore, aft) = (largest("0.1"), largest("0.6"));
    assert!(fore < aft - 0.01, "{fore} {aft}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3480: with its stops the control's angles within them and the largest lift
/// there, worked out here from the rows of the run without stops, whose table
/// it prints; in the table over places each row its own.
#[test]
fn the_stops_of_the_control() {
    let dir = scratch("stops");
    let alphas = "--alpha=0:20:11";
    let of = |cm_zero: &str, more: &[&str]| {
        let held = format!("--cm-zero={cm_zero}");
        volar(&dir, &[&STALL[..], &[alphas, &held], more].concat())
    };
    let (_, plain, plain_err) = of("elevator", &[]);
    let head: Vec<&str> = plain.lines().next().unwrap().split(',').collect();
    let at =
        ["alpha", "CL", "trim(elevator)"].map(|name| head.iter().position(|h| *h == name).unwrap());
    let rows: Vec<[f64; 3]> = (plain.lines().skip(1).map(numbers))
        .map(|r| at.map(|k| r[k]))
        .collect();
    let trims: Vec<f64> = rows.iter().map(|r| r[2]).collect();
    assert!(trims.windows(2).all(|w| w[0] > w[1]), "{trims:?}");
    let mut seen = [0; 4];
    for (least, most) in [
        (-25.0, 15.0),
        (-5.0, 20.0),
        (-60.0, 60.0),
        (-10.0, 0.0),
        (-2.0, 2.0),
        (20.0, 30.0),
        // A stop is still held.
        (trims[7], trims[2]),
    ] {
        let given = format!("elevator={least}:{most}");
        let (code, csv, err) = of(&given, &[]);
        assert_eq!((code, &csv), (Some(0), &plain), "{given}");
        let said: Vec<&str> = err.lines().filter(|l| !plain_err.contains(l)).collect();
        let [said] = said[..] else {
            panic!("{given}: {err}")
        };
        let within: Vec<&[f64; 3]> = (rows.iter())
            .filter(|r| least <= r[2] && r[2] <= most)
            .collect();
        let (_, json, _) = of(&given, &["--json"]);
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["cm_zero"], "elevator");
        let stops = &v["stops"];
        let number = |key: &str| stops.pointer(key).and_then(Value::as_f64);
        assert_eq!([number("/min"), number("/max")], [Some(least), Some(most)]);
        let stated = format!("its stops at {least} and {most} deg");
        let Some(top) = within.iter().max_by(|a, b| a[1].total_cmp(&b[1])) else {
            let words = format!("at no angle given does elevator hold the moment within {stated}");
            assert_eq!(said, format!("volar stall: {words}"));
            for key in ["CLmax", "from", "to"] {
                assert!(stops[key].is_null() && stops.get(key).is_some(), "{key}");
            }
            seen[0] += 1;
            continue;
        };
        let (from, to) = (within[0][0], within[within.len() - 1][0]);
        let angles = match within.len() {
            1 => format!("at alpha {from:.4} deg"),
            11 => "at every angle given".to_string(),
            _ => format!("from alpha {from:.4} to {to:.4} deg"),
        };
        seen[if within.len() == 1 {
            1
        } else {
            2 + usize::from(within.len() == 11)
        }] += 1;
        assert_eq!(
            said,
            format!(
                "volar stall: elevator stays within {stated} {angles}; the largest CL that it \
                 holds there is {:.5} at alpha {:.4} deg",
                top[1], top[0]
            )
        );
        assert_eq!(number("/CLmax/CL"), Some(top[1]));
        assert!((number("/CLmax/alpha").unwrap() - top[0]).abs() < 1e-9);
        assert_eq!([number("/from"), number("/to")], [Some(from), Some(to)]);
    }
    assert!(seen.iter().all(|n| *n > 0), "{seen:?}");
    // Without stops nothing is said of them.
    let v: Value = serde_json::from_str(&of("elevator", &["--json"]).1).unwrap();
    assert!(v.get("stops").is_none() && !plain_err.contains("stops"));

    // Each place its own, as alone.
    let given = "elevator=-10:15";
    let list = of(given, &["--cg=0.2,0.5", "--json"]);
    let all: Value = serde_json::from_str(&list.1).unwrap();
    let words = of(given, &["--cg=0.2,0.5"]).2;
    let mut last = Vec::new();
    for (k, place) in ["0.2", "0.5"].iter().enumerate() {
        let cg = format!("--cg={place}");
        let one: Value = serde_json::from_str(&of(given, &[&cg, "--json"]).1).unwrap();
        assert!(one["stops"].is_object());
        assert_eq!(all["places"][k]["stops"], one["stops"], "{place}");
        last.push(one["stops"]["to"].as_f64().unwrap());
        let line = words
            .lines()
            .find(|l| l.contains(&format!("X_cg {place}: ")));
        assert!(
            line.unwrap()
                .contains("; elevator stays within its stops at -10 and 15 deg")
        );
    }
    // The foremost place runs out of elevator first.
    assert!(last[0] < last[1], "{last:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3483: a table over places or deflections has each row's largest lift
/// within the stops, the JSON's to the last bit, and empty cells where the
/// control holds the moment between them at no angle; every other cell is that
/// of the table without stops, which has no such column.
#[test]
fn the_tables_have_the_lift_within_the_stops() {
    let dir = scratch("stop-columns");
    let angles = ["--alpha", "0:20:11"];
    let (mut full, mut empty) = (0, 0);
    for (list, key, refined) in [
        ("--cg=0.2,0.5", "places", false),
        ("--control=flap=0,10", "deflections", false),
        ("--cg=0.2,0.5", "places", true),
    ] {
        let more: &[&str] = if refined { &["--refine"] } else { &[] };
        let of = |given: &str, more: &[&str]| {
            let trim = ["--cm-zero", given, list];
            volar(&dir, &[&STALL[..], &angles, &trim, more].concat()).1
        };
        let table = |csv: &str| -> Vec<Vec<String>> {
            let row = |l: &str| l.split(',').map(String::from).collect();
            csv.lines().map(row).collect()
        };
        let plain = table(&of("elevator", more));
        assert!(plain[0].iter().all(|c| !c.contains("stops")), "{plain:?}");
        let at = plain[0].iter().position(|c| c == "alpha_stall").unwrap();
        assert_eq!(at, if refined { 5 } else { 3 });
        // The last two leave some of the lift, and none of it.
        for given in ["elevator=-40:40", "elevator=-10:15", "elevator=40:50"] {
            let rows = table(&of(given, more));
            assert_eq!(rows.len(), 3);
            let json = of(given, &[more, &["--json"]].concat());
            let json: Value = serde_json::from_str(&json).unwrap();
            // T3494: in fine steps too, where a row has it.
            let finer = refined && given != "elevator=40:50";
            let names = ["CLmax_stops", "refined_stops"];
            let names = &names[..1 + usize::from(finer)];
            let end = at + 2 * names.len();
            let heads = names
                .iter()
                .flat_map(|n| [n.to_string(), format!("alpha_{n}")]);
            assert_eq!(rows[0][at..end], heads.collect::<Vec<_>>());
            for (k, (row, without)) in rows.iter().zip(&plain).enumerate() {
                assert_eq!([&row[..at], &row[end..]].concat(), *without, "{given}");
                let Some(k) = k.checked_sub(1) else { continue };
                let stops = &json[key][k]["stops"];
                let most = [&stops["CLmax"], &stops["refined"]];
                let most = most.map(|m| [&m["CL"], &m["alpha"]]).concat();
                for (cell, most) in row[at..end].iter().zip(most) {
                    assert_eq!(cell.parse().ok(), most.as_f64(), "{given} {row:?}");
                    *(if cell.is_empty() {
                        &mut empty
                    } else {
                        &mut full
                    }) += 1;
                }
            }
        }
    }
    assert_eq!((full, empty), (32, 12));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_refusals() {
    let dir = scratch("refusals");
    for (more, want) in [
        (
            &["--cm-zero=elevatr"][..],
            "--cm-zero elevatr: test.avl has no control named \"elevatr\" (its controls: flap, \
             aileron, elevator, rudder); did you mean `elevator`?",
        ),
        (
            &["--cm-zero=elevator", "--control=elevator=2"],
            "--cm-zero elevator: --control sets the deflection of elevator",
        ),
        (
            &["--cm-zero=elevatr=-5:5"],
            "--cm-zero elevatr: test.avl has no control named \"elevatr\" (its controls: flap, \
             aileron, elevator, rudder); did you mean `elevator`?",
        ),
        (
            &["--cm-zero=elevator=-25"],
            "--cm-zero elevator=-25: the stops must be MIN:MAX, two deflections in degrees, as in \
             elevator=-25:15",
        ),
        (
            &["--cm-zero=elevator=15:-25"],
            "--cm-zero elevator=15:-25: the stops must be MIN:MAX, two deflections in degrees, as \
             in elevator=-25:15",
        ),
        (
            &["--cm-zero=elevator=-inf:15"],
            "--cm-zero elevator=-inf:15: the stops must be MIN:MAX, two deflections in degrees, as \
             in elevator=-25:15",
        ),
        (
            &["--cm-zero=flap", "--control=flap=0,5"],
            "--cm-zero flap: --control sets the deflection of flap",
        ),
    ] {
        let (code, out, err) = volar(&dir, &[&STALL[..], &["--alpha=0"], more].concat());
        assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
        assert_eq!(err, format!("volar stall: {want}\n"));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3452: an elevator with a flap table, whose strips take the table's polar
/// at each deflection tried. The rows are those of `--control` at the
/// deflections found, stalled ones too, and not those of the table left out;
/// the strips past their peak are counted by the polars of each deflection;
/// an angle that needs more than the table has says so; and the damping goes
/// with it.
#[test]
fn a_flap_table_follows_the_deflection() {
    let dir = std::env::temp_dir().join(format!("volar-cm0-flaps-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/flap-tables");
    let wing = volar_testdata::doc_text("tests/data/flap-tables/wing.avl");
    // The wing keeps its shape and loses its flap; the tail has the control.
    let wing = wing.replace("CONTROL\nflap 1.0 0.75 0 0 0 1\n", "");
    let header = "\n8.0 1.0 8.0\n0.25 0.0 0.0\n";
    assert!(wing.contains(header) && !wing.contains("flap 1.0"));
    let tail = "SURFACE\nTail\n6 1.0 8 1.0\nYDUPLICATE\n0.0\n\
                SECTION\n5 0 0.5 0.7 0\nCONTROL\nelevator 1.0 0.7 0 0 0 1\n\
                SECTION\n5 1.5 0.5 0.7 0\nCONTROL\nelevator 1.0 0.7 0 0 0 1\n";
    let wing = wing.replace(header, "\n8.0 1.0 8.0\n0.45 0.0 0.0\n");
    std::fs::write(dir.join("plane.avl"), wing + tail).unwrap();
    let run = volar_testdata::doc_text("tests/data/flap-tables/wing.run");
    let run: String = (run.lines())
        .map(|l| match l.trim_start().starts_with("flap ") {
            true => " elevator     ->  elevator    =   0.00000\n".to_string(),
            false if l.trim_start().starts_with("X_cg ") => {
                " X_cg      =  0.450000     Lunit\n".to_string()
            }
            false => format!("{l}\n"),
        })
        .collect();
    std::fs::write(dir.join("plane.run"), run).unwrap();
    std::fs::copy(data.join("up.csv"), dir.join("up.csv")).unwrap();
    // The tail's polars: the flap moves the lift, and takes 0.2 degrees of the
    // stall's angle a degree on either side.
    let ends = [-20, -10, 0, 10, 20];
    for d in ends {
        let mut csv = "re,mach,alpha,cl,cd,cm\n".to_string();
        let deg = f64::from(d);
        let (top, low) = (14.0 - 0.2 * deg, -14.0 - 0.2 * deg);
        for alpha in -50..=50_i32 {
            let a = f64::from(alpha);
            let past = (a - top).max(0.0) + (a - low).min(0.0);
            let cl = 0.109 * a + 0.035 * deg - 0.13 * past;
            let cd = 0.01 + 1e-5 * (a * a + deg * deg);
            csv += &format!("1e6,0,{alpha},{cl},{cd},{}\n", -0.008 * deg);
        }
        std::fs::write(dir.join(format!("d{d}.csv")), csv).unwrap();
    }
    let side = |name: &str, ends: &[i32]| {
        let table: Vec<String> = ends.iter().map(|d| format!("{d} = d{d}.csv")).collect();
        let lines = "Wing, 1, up.csv\nWing, 2, up.csv\nWing, 3, up.csv\n\
                     Tail, 1, d0.csv\nTail, 2, d0.csv\n";
        let flap = if ends.is_empty() {
            String::new()
        } else {
            format!("flap elevator, {}\n", table.join("; "))
        };
        std::fs::write(dir.join(name), format!("{lines}{flap}")).unwrap();
    };
    side("plane.polars", &ends);
    side("few.polars", &[-10, 0, 10]);
    side("up.polars", &[0, 10, 20]);
    side("none.polars", &[]);
    let stall = |side: &str, more: &[&str]| {
        let args = ["stall", "plane.avl", "-q", "--polars", side];
        volar(&dir, &[&args[..], more].concat())
    };
    // Past 18.5 deg the wing needs more than the table's 20 deg.
    let trim = ["--alpha", "0:16:9,17,18", "--cm-zero", "elevator"];
    let (code, csv, err) = stall("plane.polars", &trim);
    assert_eq!(code, Some(0), "{err}{csv}");
    let rows: Vec<Vec<f64>> = csv.lines().skip(1).map(numbers).collect();
    assert_eq!(rows.len(), 11);
    let (_, left_out, _) = stall("none.polars", &trim);
    let left_out: Vec<Vec<f64>> = left_out.lines().skip(1).map(numbers).collect();
    let (mut stalled, mut apart, mut last) = (0, 0.0_f64, f64::INFINITY);
    for (row, other) in rows.iter().zip(&left_out) {
        assert!(row[4].abs() < 1e-8, "{row:?}");
        assert!(row[7] < last && row[7].abs() < 20.0, "{row:?}");
        last = row[7];
        apart = apart.max((row[7] - other[7]).abs());
        // The rows before on the way there, for the branch past stall.
        let (alphas, set) = (
            [0, 2, 4, 6, 8, 10, 12, 14, 16, 17, 18]
                .map(f64::from)
                .into_iter()
                .filter(|a| *a <= row[0]),
            format!("elevator={}", row[7]),
        );
        let alphas: Vec<String> = alphas.map(|a| a.to_string()).collect();
        let more = ["--alpha", &alphas.join(","), "--control", &set];
        let (code, one, err) = stall("plane.polars", &more);
        assert_eq!(code, Some(0), "{err}");
        let one = numbers(one.lines().last().unwrap());
        for k in 1..6 {
            let off = (one[k] - row[k]).abs();
            assert!(off < 1e-8, "column {k}: {} {}", one[k], row[k]);
        }
        stalled += usize::from(row[5] > 0.0);
    }
    assert!((2..10).contains(&stalled), "{stalled}");
    // Before stall the lift is the lattice's either way: only the moments differ.
    assert!(apart > 0.2, "{apart}");

    // Too few degrees in the table: the rest of the rows stay.
    let reaches = |k: usize, (from, to): (f64, f64)| (from..=to).contains(&rows[k][7]);
    for (side, range, words) in [
        ("few.polars", (-10.0, 10.0), "-10 to 10"),
        ("up.polars", (0.0, 20.0), "0 to 20"),
    ] {
        let (code, some, err) = stall(side, &trim);
        assert_eq!(code, Some(1), "{err}");
        let mut out = 0;
        for (k, line) in some.lines().skip(1).enumerate() {
            let cells = numbers(line);
            if reaches(k, range) {
                assert!((cells[7] - rows[k][7]).abs() < 1e-6, "{side} {line}");
                assert!((cells[1] - rows[k][1]).abs() < 1e-7, "{side} {line}");
                continue;
            }
            out += 1;
            let end = if rows[k][7] < range.0 {
                range.0
            } else {
                range.1
            };
            let start = format!("\"no deflection of its flap table, {words} deg, holds the");
            let end = format!("is left at {end:.2} deg\"");
            assert!(line.contains(&start) && line.ends_with(&end), "{line}");
        }
        assert!((1..11).contains(&out), "{side} {out}");
    }

    // The damping, about each state's own polars.
    let (code, csv, err) = stall("plane.polars", &[&trim[..], &["--damping"]].concat());
    assert_eq!(code, Some(0), "{err}");
    let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    assert_eq!(head[7..9], ["trim(elevator)", "Clp"]);
    for (row, line) in rows.iter().zip(csv.lines().skip(1)).take(4) {
        let set = format!("elevator={}", row[7]);
        let more = [
            "--alpha",
            &row[0].to_string(),
            "--damping",
            "--control",
            &set,
        ];
        let (_, one, _) = stall("plane.polars", &more);
        let one = numbers(one.lines().last().unwrap());
        assert!((one[7] - numbers(line)[8]).abs() < 1e-8, "{line}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3502: with the flap a degree beside the last deflection has no solution at
/// 9.6 and 10 deg, where nearer ones have. The state at 10 deg is the one that
/// the command finds with the flap set there.
#[test]
fn a_deflection_nearer_the_last_one_solves() {
    let d = scratch("nearer");
    for f in ["deep.polars", "deep.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            d.join(f),
        )
        .unwrap();
    }
    let rows = |args: &[&str]| -> Vec<Vec<Option<f64>>> {
        let mut c = Command::cargo_bin("volar").unwrap();
        c.current_dir(&d)
            .args(["stall", "test.avl", "-q", "--polars=deep.polars"]);
        let out = c.args(args).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let row = |l: &str| l.splitn(9, ',').map(|c| c.parse().ok()).collect();
        text.lines().skip(1).map(row).collect()
    };
    let held = rows(&["--alpha=9:10:6", "--cm-zero=flap"]);
    let flap: Vec<Option<f64>> = held.iter().map(|r| r[7]).collect();
    assert!(flap[3].is_some() && flap[5].is_some(), "{held:?}");
    for r in held.iter().filter(|r| r[7].is_some()) {
        assert!(r[4].unwrap().abs() <= 1e-9, "{r:?}");
    }
    // T3527: at 9.7 deg no branch near the jump does, and the message says so.
    let mut c = Command::cargo_bin("volar").unwrap();
    c.current_dir(&d)
        .args(["stall", "test.avl", "-q", "--polars=deep.polars"])
        .args(["--alpha=9.6:9.7:2", "--cm-zero=flap"]);
    let out = c.output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    let last = text.lines().last().unwrap();
    let message =
        "holds the pitching moment at zero: Cm jumps from 0.0047 to -0.0087 at 0.09 deg\"";
    assert!(
        last.starts_with("9.7,,") && last.ends_with(message),
        "{last}"
    );
    // T3530: and where the flap holds the moment, and why not further.
    const HELD: &str = ": flap holds the pitching ";
    let about = |alphas: &str, what: &str| -> Vec<String> {
        let mut c = Command::cargo_bin("volar").unwrap();
        c.current_dir(&d)
            .args(["stall", "test.avl", "-q", "--polars=deep.polars"])
            .args([alphas, "--cm-zero=flap"]);
        let err = String::from_utf8(c.output().unwrap().stderr).unwrap();
        let lines = err.lines().filter(|l| l.contains(what));
        lines.map(str::to_string).collect()
    };
    let line = |held: &str, why: &str| {
        [format!(
            "volar stall: flap holds the pitching moment at zero {held}: {why}"
        )]
    };
    let jumps = format!(
        "no deflection up to 60 deg {}",
        message.trim_end_matches('"')
    );
    let other = jumps.replace("0.0047 to -0.0087 at 0.09", "0.0014 to -0.0119 at -0.10");
    assert_eq!(
        about("--alpha=9.6:9.7:2", HELD),
        line("at alpha 9.6000 deg; at 9.7000 deg", &jumps)
    );
    // The angles about the largest lift, and the one before them where the
    // sweep ends with them.
    assert_eq!(
        about("--alpha=9.5:10:6", HELD),
        line("from alpha 9.9000 to 10.0000 deg; at 9.8000 deg", &other)
    );
    assert_eq!(about("--alpha=0:6:4", HELD), [""; 0]);
    // T4031: the other angles without a solution are named as well, one that
    // the line above has with its reason not again.
    let none = ": no solution at alpha ";
    assert_eq!(about("--alpha=9.6:9.7:2", none), [""; 0]);
    assert_eq!(
        about("--alpha=9.5:10:6", none),
        [
            "volar stall: no solution at alpha 9.5, 9.7, 9.8: no deflection up to 60 deg holds the \
             pitching moment at zero: Cm jumps from 0.0116 to -0.0016 at 0.45 deg"
        ]
    );
    // T3538: the same in the JSON, and no key with stops or where it holds all.
    let json = |alphas: &str, held: &str| -> Value {
        let mut c = Command::cargo_bin("volar").unwrap();
        c.current_dir(&d)
            .args(["stall", "test.avl", "-q", "--polars=deep.polars", "--json"])
            .args([alphas, held]);
        serde_json::from_slice(&c.output().unwrap().stdout).unwrap()
    };
    let up = json("--alpha=9.5:10:6", "--cm-zero=flap");
    assert_eq!(
        up["held"],
        serde_json::json!({"from": 9.9, "to": 10.0, "next": 9.8, "message": other})
    );
    assert_eq!(up["points"][3]["message"], up["held"]["message"]);
    assert_eq!(up["points"][2]["message"], jumps);
    for (alphas, held) in [
        ("--alpha=9.6:9.7:2", "--cm-zero=flap=-20:20"),
        ("--alpha=0:6:4", "--cm-zero=flap"),
    ] {
        assert_eq!(json(alphas, held).get("held"), None, "{alphas} {held}");
    }
    // T3524: and at 9.6 deg, where a sweep that starts there finds the moment
    // jump over zero at 0.26 deg of flap, the branch below the jump holds it.
    let first = rows(&["--alpha=9.6", "--cm-zero=flap"])[0][7].unwrap();
    assert!((first - 0.159752).abs() < 1e-6, "{first}");
    for (k, alphas) in [(5, "--alpha=0:10:6"), (3, "--alpha=0:9.6:49")] {
        let set = format!("--control=flap={}", flap[k].unwrap());
        let own = rows(&[alphas, &set]);
        let own = own.last().unwrap();
        for column in [0, 1, 2, 3, 5] {
            let (a, b) = (held[k][column].unwrap(), own[column].unwrap());
            assert!((a - b).abs() <= 1e-9 * b.abs(), "{column}: {a} {b}");
        }
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T3539: at the largest lift of the sweep up the flap holds the moment at
/// another deflection too, with more lift: the state there is the command's own
/// with the flap set, and a sweep from there follows it down as the page says.
#[test]
fn the_other_flap_is_told() {
    let dir = scratch("other-flap");
    let with = |alphas: &str, more: &[&str]| -> (Value, String) {
        let args = ["--alpha", alphas, "--json"];
        let (_, out, err) = volar(&dir, &[&STALL[..], &args, more].concat());
        let lines = err.lines().filter(|l| l.contains(" also holds "));
        let line = lines.map(str::to_string).collect::<Vec<_>>().join("\n");
        (serde_json::from_str(&out).expect(&err), line)
    };
    let flap = ["--cm-zero=flap"];
    let near = |a: f64, b: f64| (a - b).abs() < 1e-7 * b.abs().max(1.0);
    for (alphas, last) in [("0:10:11", 10), ("0:11:12", 11)] {
        let (up, line) = with(alphas, &flap);
        let of = |key: &str| up["also_held"][key].as_f64().unwrap();
        let (own, other) = (up["CLmax"]["CL"].as_f64().unwrap(), of("CL"));
        assert!(near(of("alpha"), f64::from(last)) && other > 1.2 * own);
        let want = format!(
            "volar stall: at alpha {last}.0000 deg flap also holds the moment at {:.4} deg, with \
             a CL of {other:.5} instead of {own:.5}: a sweep that begins there, from a run case \
             with that deflection, follows it",
            of("deflection")
        );
        assert_eq!(line, want);

        // The state itself, which the sweep down also finds and which knows no better.
        let set = format!("--control=flap={}", of("deflection"));
        let (state, _) = with(&last.to_string(), &[&set]);
        let state = &state["points"][0];
        assert!(near(state["CL"].as_f64().unwrap(), other), "{state}");
        assert!(state["Cm"].as_f64().unwrap().abs() < 1e-7, "{state}");
        let (down, line) = with("12:0:13", &flap);
        let k = usize::try_from(12 - last).unwrap();
        assert!(near(down["points"][k]["CL"].as_f64().unwrap(), other));
        assert_eq!((down.get("also_held"), &*line), (None, ""));

        // From a run case with that flap, at 10 deg as the page says.
        let page = volar_testdata::doc_text("docs/stall.md");
        let words = format!(
            "{:.4} deg with a `CL` of {other:.5}, and a sweep that begins at {last} deg",
            of("deflection")
        );
        assert_eq!(page.contains(&words), last == 10, "{words}");
        let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
        let line = |l: &str| match l.trim_start().starts_with("flap ") {
            true => format!(" flap  ->  flap  =  {}\n", of("deflection")),
            false => format!("{l}\n"),
        };
        let run: String = run.lines().map(line).collect();
        std::fs::write(dir.join("from.run"), run).unwrap();
        let (from, line) = with(
            &format!("{last}:1:{last}"),
            &["--cm-zero=flap", "--run=from.run"],
        );
        assert_eq!(line, "");
        for (k, p) in from["points"].as_array().unwrap().iter().enumerate() {
            let same = &down["points"][12 - usize::try_from(last).unwrap() + k];
            for key in ["CL", "trim"] {
                let [a, b] = [p, same].map(|p| p[key].as_f64());
                // At 6 deg neither finds a flap, as the page says. T4033: that
                // at 5 deg comes from the state at 4, between its flap and the
                // one at 7 deg.
                let none = near(p["alpha"].as_f64().unwrap(), 6.0);
                if near(p["alpha"].as_f64().unwrap(), 5.0) {
                    let trim = |deg: usize| down["points"][12 - deg]["trim"].as_f64().unwrap();
                    assert!(trim(7) < trim(5) && trim(5) < trim(4), "{down}");
                    assert_eq!(p["on_branch"], serde_json::json!(false));
                }
                assert_eq!((a.is_none(), b.is_none()), (none, none), "{p} {same}");
                if let (Some(a), Some(b)) = (a, b) {
                    assert!((a - b).abs() < 1e-5, "{key} at {}: {a} {b}", p["alpha"]);
                }
            }
        }
    }

    // Between the stops only, and against the largest lift held between them.
    for (stops, told) in [("flap=-30:0", false), ("flap=-30:2.54", true)] {
        let (up, line) = with("0:10:11", &[&format!("--cm-zero={stops}")]);
        assert_eq!(up.get("also_held").is_some(), told, "{stops}");
        assert_eq!(!line.is_empty(), told, "{stops}: {line}");
    }
    // A tail holds it at one deflection, and tables of several curves don't look.
    for args in [
        &["--cm-zero=elevator"][..],
        &["--cm-zero=flap", "--cg=0.2,0.21"],
        &["--cm-zero=flap", "--control=elevator=0,1"],
    ] {
        let (up, line) = with("0:10:11", args);
        assert!(!up.to_string().contains("also_held"), "{args:?}: {up}");
        assert_eq!(line, "", "{args:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3533: the page's table of the two flaps that hold the moment, swept up and
/// down, its `Cm` between them, and the messages where the sweep up ends, with
/// the tail's polar as it is and carried on.
#[test]
fn two_flaps_hold_the_moment() {
    let dir = scratch("two-flaps");
    let held = |alphas: &str, more: &[&str]| {
        let args = ["--alpha", alphas, "--cm-zero", "flap"];
        let (code, csv, err) = volar(&dir, &[&STALL[..], &args, more].concat());
        assert_eq!(code, Some(1), "{err}");
        csv
    };
    let of = |csv: &str, alpha: &str| -> String {
        let row = |l: &&str| l.split(',').next() == Some(alpha);
        csv.lines().find(row).unwrap().to_string()
    };
    let (up, down) = (held("0:12:13", &[]), held("12:1:12", &[]));
    let page = volar_testdata::doc_text("docs/stall.md");
    let part = page.split("holds the moment at two deflections").nth(1);
    let part = part.unwrap().split("\n## ").next().unwrap();
    let mut seen = Vec::new();
    for line in part.lines().filter(|l| l.starts_with("| ")).skip(1) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let (a, b) = (numbers(&of(&up, cells[1])), numbers(&of(&down, cells[1])));
        let want = [
            format!("{:.2}", a[7]),
            format!("{:.3}", a[1]),
            format!("{:.2}", b[7]),
            format!("{:.3}", b[1]),
        ];
        assert_eq!(cells[2..6], want, "{line}");
        assert!(a[4].abs().max(b[4].abs()) < 1e-7, "{line}");
        seen.push(b[7] - a[7]);
    }
    assert_eq!(seen.len(), 5);
    assert!(seen.windows(2).all(|w| w[1] < w[0]), "they meet: {seen:?}");

    // Between the two flaps the nose goes up.
    let (_, free, _) = volar(
        &dir,
        &[&STALL[..], &["--alpha=10", "--control=flap=-10"]].concat(),
    );
    let hump = numbers(free.lines().last().unwrap())[4];
    assert!(
        part.contains(&format!("{hump:.3} at -10 deg between")),
        "{hump}"
    );

    // At 12 deg neither sweep holds it; the longer polars say why.
    let quoted: Vec<&str> = part.split('`').skip(1).step_by(2).collect();
    let end = |csv: &str| {
        let row = of(csv, "12");
        assert!(row.starts_with("12,,"), "{row}");
        row.split('"').nth(1).unwrap().to_string()
    };
    assert!(quoted.contains(&end(&up).as_str()), "{}", end(&up));
    let longer = end(&held("0:12:13", &["--extend-polars"]));
    let why = longer.split(": ").last().unwrap();
    assert!(quoted.contains(&why), "{longer}");
    assert!(longer.starts_with("no deflection up to 60 deg"), "{longer}");
    assert!(
        end(&down).starts_with("strip 1 (Wing, y "),
        "{}",
        end(&down)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3552: a stall upside down with the moment held, and without: at the angle
/// where it starts the strip named is past its polar's least lift, and at the
/// one below none is, in sweeps of their own that go there.
#[test]
fn where_a_stall_upside_down_starts() {
    let dir = scratch("down");
    let data = workspace_root().join("tests/data/polars");
    for f in ["deep.csv", "deep.polars"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    // The first with its elevator at 0: there the tail stalls before the wing.
    std::fs::copy(data.join("test.run"), dir.join("held.run")).unwrap();
    let run = "--run=held.run";
    for (held, range, surface, about) in [
        (&["--run=test.run"][..], "-15.5:-22.5:8", "H-stab", -22.25),
        (&[run], "-16:-27:12", "Wing", -24.83),
        (&[run, "--cm-zero=elevator"], "-16:-27:12", "Wing", -24.84),
    ] {
        let sweep = |alphas: &str| {
            let alphas = format!("--alpha={alphas}");
            let base = ["stall", "test.avl", "-q", "--polars", "deep.polars"];
            let args = [&base[..], &[&*alphas, "--json"], held].concat();
            let (code, json, err) = volar(&dir, &args);
            assert_eq!(code, Some(0), "{err}");
            (serde_json::from_str::<Value>(&json).unwrap(), err)
        };
        let (v, err) = sweep(range);
        let onset = &v["onset_down"];
        let (at, below) = (&onset["alpha"], &onset["below"]);
        let (alpha, clear) = (at.as_f64().unwrap(), below.as_f64().unwrap());
        assert!(alpha < clear && clear - alpha <= 0.0201, "{onset}");
        assert!((alpha - about).abs() < 0.02, "{onset}");
        assert_eq!(onset["at"]["surface"], surface);
        assert!(err.contains(&format!(
            "a stall upside down starts at alpha {alpha:.4} deg, on "
        )));
        assert_eq!(v["onset"], Value::Null);
        // T3557: the CSV counts them.
        let csv = |alphas: &str| {
            let alphas = format!("--alpha={alphas}");
            let base = ["stall", "test.avl", "-q", "--polars", "deep.polars"];
            volar(&dir, &[&base[..], &[&*alphas], held].concat()).1
        };
        let rows = csv(range);
        let start = "alpha,CL,CL_lattice,CDvis,Cm,stalled,stalled_down,on_branch,";
        assert!(rows.starts_with(start), "{rows}");
        let column = rows.lines().skip(1).map(|r| r.split(',').nth(6).unwrap());
        let column: Vec<usize> = column.map(|c| c.parse().unwrap()).collect();
        assert!(csv("-16,-18").starts_with("alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,"));
        let count = |p: &Value| p["stalled_down"].as_array().unwrap().len();
        let counts: Vec<usize> = v["points"].as_array().unwrap().iter().map(count).collect();
        let top: f64 = range.split(':').next().unwrap().parse().unwrap();
        let first = (top - about).ceil() as usize;
        assert_eq!(column, counts);
        assert!(counts[..first].iter().all(|n| *n == 0), "{counts:?}");
        assert!(counts[first..].iter().all(|n| *n > 0), "{counts:?}");

        let (near, _) = sweep(&format!("{},{below},{at}", about.ceil()));
        let strips = |k: usize| near["points"][k]["stalled_down"].as_array().unwrap();
        assert!(strips(0).is_empty() && strips(1).is_empty(), "{held:?}");
        assert!(strips(2).contains(&onset["at"]["strip"]), "{held:?}");
        // One that stays above says nothing of it.
        let (calm, err) = sweep(&format!("-20,{below}"));
        assert!(calm.get("onset_down").is_none() && !err.contains("upside down"));
        assert!(calm["points"][0].get("stalled_down").is_none());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
