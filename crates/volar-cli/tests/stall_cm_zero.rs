//! T3448: `volar stall --cm-zero CONTROL`, the stall curve with the pitching
//! moment held at zero.
//!
//! test.avl with a polar that stalls at 19 deg on its wing and stabilizer
//! (tests/data/polars/stall.polars): every solved row has no moment left, and
//! before stall it is the row that the command gives with the control set to
//! that deflection; with polars of the lattice's own slope the deflections are
//! those `volar derivs --cm-zero` trims to; an angle where the control holds
//! nothing has a message; the JSON and the table over several deflections
//! have the same numbers; `--cg` moves the point that the moment is about;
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
        let cl = 2.0 * std::f64::consts::PI * a.to_radians();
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
    assert_eq!(before, 5);
    let unsolved = rows[11];
    let cells: Vec<&str> = unsolved.splitn(9, ',').collect();
    assert_eq!(
        [&cells[..2], &cells[3..8]].concat(),
        ["26", "", "", "", "", "", ""]
    );
    let why = "\"strip 5: effective alpha 38.06";
    assert!(cells[8].starts_with(why), "{unsolved}");
    // The lines on stderr: the largest lift with its deflection, and where
    // stall starts.
    let largest = |err: &str| -> (f64, String) {
        let line = err.lines().find(|l| l.contains("largest CL")).unwrap();
        let cl = line.split(' ').nth(4).unwrap().parse().unwrap();
        (cl, line.to_string())
    };
    let (held, line) = largest(&err);
    let at_10 = numbers(rows[5]);
    assert_eq!(
        line,
        format!(
            "volar stall: largest CL {:.5} at alpha 10.0000 deg, held by elevator {:.4} deg",
            at_10[1], at_10[7]
        )
    );
    assert!(
        err.contains("volar stall: stall starts at alpha 9.77"),
        "{err}"
    );
    let (_, untrimmed, free) = volar(&dir, &[&STALL[..], &angles].concat());
    assert!(largest(&free).0 > held + 0.005, "{free}");
    let free = untrimmed.lines().last().unwrap();
    assert_eq!(free.split(',').nth(2), Some(cells[2]));

    // The page's table of both curves.
    let page = volar_testdata::doc_text("docs/decambering.md");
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
    let (coarse, fine) = (onset("0,7,14"), onset("9.5:10:3"));
    let at = |v: &Value, key: &str| v["onset"][key].as_f64().unwrap();
    let (found, below) = (at(&coarse, "alpha"), at(&coarse, "below"));
    assert!(below < found && found - below <= 0.01, "{below} {found}");
    assert!((found - at(&fine, "alpha")).abs() <= 0.01);
    let stalled = |k: usize| fine["points"][k]["stalled"].as_array().unwrap().len();
    assert_eq!((stalled(1), stalled(2)), (0, 6), "{fine}");
    assert!((9.75..=10.0).contains(&found), "{found}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// With polars of the lattice's own slope the strips have the lattice's lift,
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
        let largest = one
            .lines()
            .find(|l| l.contains("held by elevator"))
            .unwrap();
        let largest = largest.strip_prefix("volar stall: ").unwrap();
        assert!(
            err.contains(&format!("flap {flap} deg: {largest}; stall")),
            "{err}"
        );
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
        row.contains(",,,,,,\"no deflection up to 60 deg holds the pitching moment at zero: Cm 0.1826 is left at "),
        "{row}"
    );
    assert!(
        err.ends_with("no state solved\nvolar stall: 1 of 1 states did not solve\n"),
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
            &["--cm-zero=flap", "--control=flap=0,5"],
            "--cm-zero flap: --control sets the deflection of flap",
        ),
    ] {
        let (code, out, err) = volar(&dir, &[&STALL[..], &["--alpha=0"], more].concat());
        assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
        assert_eq!(err, format!("volar stall: {want}\n"));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    let wing = workspace_root().join("tests/data/flap-tables");
    let args = ["stall", "wing.avl", "-q", "--alpha=0", "--cm-zero=flap"];
    let (code, out, err) = volar(&wing, &args);
    assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
    assert_eq!(
        err,
        "volar stall: run case 1 of wing.avl: flap has a flap table in the side file, whose \
         polars change with the deflection: it can't hold the pitching moment at zero\n"
    );
}
