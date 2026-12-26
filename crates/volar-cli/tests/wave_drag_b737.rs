//! T1364: Lock's wave drag on a swept sample. b737 (the wing's 7 sections
//! each with tests/data/polars' root.csv, side file
//! tests/data/polars-b737/b737.polars) at Mach 0.78 with the
//! Karman-Tsien rule, at a fixed state (alpha 2, elevator 0), with and
//! without `--wave-drag 0.95`:
//!
//! - each wing strip's cdv rises by `WaveDrag::at` of its cl (kappa 0.95,
//!   the strip's own thickness ratio and quarter-chord sweep) to 1e-12;
//!   every other strip (no section polar) keeps its cdv bit for bit;
//! - the strips that rose are the wing strips the solve names past Korn's
//!   critical Mach (JSON `critical_mach_strips`), and there are some on
//!   both wing halves;
//! - CDvis rises by the strips' rises weighted with their areas over Sref
//!   to 1e-12, and (T1412) the case's JSON `cdw` is that rise to 1e-12 of
//!   it.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_aero::polar::WaveDrag;
use volar_geom::mesh::Mesh;
use volar_testdata::{runs_dir, workspace_root};

/// [`whole`]'s folder with two vortices along each chord (T2725), for the
/// tests that compare commands with each other or with the library.
fn folder(name: &str) -> PathBuf {
    let dir = whole(name);
    let text = std::fs::read_to_string(dir.join("b737.avl")).unwrap();
    let coarse = volar_testdata::with_chordwise(&text, 2);
    std::fs::write(dir.join("b737.avl"), coarse).unwrap();
    dir
}

/// b737's files and its polars in a fresh folder, for the tests of its
/// numbers.
fn whole(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-wave-b737-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["b737.avl", "b737.mass", "b737.run", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(
        workspace_root().join("tests/data/polars/root.csv"),
        dir.join("root.csv"),
    )
    .unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars-b737/b737.polars"),
        dir.join("b737.polars"),
    )
    .unwrap();
    dir
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Every strip of the first case in number order, with its surface's name.
fn strips(v: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
    let mut out = Vec::new();
    for s in v["cases"][0]["surfaces"].as_array().unwrap() {
        let name = s["name"].as_str().unwrap().to_string();
        for x in s["strips"].as_array().unwrap() {
            out.push((name.clone(), x.clone()));
        }
    }
    out
}

#[test]
fn b737_wing_rises_by_the_law() {
    let dir = folder("law");
    let base = [
        "solve",
        "b737.avl",
        "--polars",
        "b737.polars",
        "--karman-tsien",
        "--mach",
        "0.78",
        "--alpha",
        "2",
        "--control",
        "elevator=0",
        "--json",
    ];
    let plain = json(&dir, &base);
    let waved = json(&dir, &[&base[..], &["--wave-drag", "0.95"]].concat());
    let bytes = std::fs::read(dir.join("b737.avl")).unwrap();
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let w = WaveDrag::new(&file, &mesh, &dir, 0.95).unwrap();
    let (a, b) = (strips(&plain), strips(&waved));
    assert_eq!(a.len(), mesh.strips.len());
    let sref = plain["cases"][0]["reference"]["Sref"].as_f64().unwrap();
    let (mut raised, mut sum, mut wing) = (Vec::new(), 0.0, 0);
    for (j, ((name, x), (_, y))) in a.iter().zip(&b).enumerate() {
        assert_eq!(x["number"].as_u64().unwrap() as usize, j + 1);
        let rise = y["cdv"].as_f64().unwrap() - x["cdv"].as_f64().unwrap();
        if name.starts_with("Wing") {
            wing += 1;
            let cl = x["cl"].as_f64().unwrap();
            let (law, _) = w.at(j, cl, 0.78);
            assert!((rise - law).abs() <= 1e-12, "strip {}: {rise} {law}", j + 1);
            if law > 0.0 {
                raised.push(j as u64 + 1);
            }
        } else {
            assert_eq!(x["cdv"], y["cdv"], "strip {} ({name})", j + 1);
        }
        sum += rise * x["area"].as_f64().unwrap() / sref;
    }
    assert_eq!(wing, 52);
    assert!(raised.iter().any(|&j| j <= 26) && raised.iter().any(|&j| j > 26));
    assert!(raised.len() < wing, "{raised:?}");
    let named: Vec<u64> = waved["cases"][0]["critical_mach_strips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_u64().unwrap())
        .filter(|&j| j <= 52)
        .collect();
    assert_eq!(named, raised);
    let cdvis = |v: &serde_json::Value| v["cases"][0]["totals"]["CDvis"].as_f64().unwrap();
    let change = cdvis(&waved) - cdvis(&plain);
    assert!(change > 0.0);
    assert!((change - sum).abs() <= 1e-12, "{change} {sum}");
    // T1412: the case's cdw is that rise to 1e-12 of it, and only with
    // the rule.
    assert!(plain["cases"][0].get("cdw").is_none());
    let cdw = waved["cases"][0]["cdw"].as_f64().unwrap();
    assert!((cdw - change).abs() <= 1e-12 * change, "{cdw} {change}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1365: the numbers docs/cli-recipes.md quotes for the b737 drag-rise
/// recipe (`volar grid --karman-tsien --vary mach=0.70:0.82:7`, with and
/// without `--wave-drag 0.95`): CD is the same bit for bit at Mach 0.70
/// and 0.72, rises by 5e-8 (to one digit) at 0.74, and by 0.00078 at 0.82,
/// 4 % of the CD without it; the rise grows with every step.
#[test]
fn recipe_numbers() {
    let dir = whole("recipe");
    let grid = |extra: &[&str]| -> Vec<f64> {
        let base = [
            "grid",
            "b737.avl",
            "--polars",
            "b737.polars",
            "--karman-tsien",
            "--vary",
            "mach=0.70:0.82:7",
            "-q",
        ];
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args([&base[..], extra].concat())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        let text = String::from_utf8(out.stdout).unwrap();
        let mut lines = text.lines();
        let head: Vec<&str> = lines.next().unwrap().split(',').collect();
        let k = head.iter().position(|h| *h == "CD").unwrap();
        lines
            .map(|l| l.split(',').nth(k).unwrap().parse().unwrap())
            .collect()
    };
    let (plain, waved) = (grid(&[]), grid(&["--wave-drag", "0.95"]));
    assert_eq!(plain.len(), 7);
    let rise: Vec<f64> = waved.iter().zip(&plain).map(|(w, p)| w - p).collect();
    assert_eq!(waved[0].to_bits(), plain[0].to_bits());
    assert_eq!(waved[1].to_bits(), plain[1].to_bits());
    assert_eq!(format!("{:.0e}", rise[2]), "5e-8");
    assert!(rise[2] > 3e-8 && rise[2] < 9e-8, "{}", rise[2]);
    assert!(rise.windows(2).skip(1).all(|r| r[1] > r[0]), "{rise:?}");
    assert_eq!(format!("{:.5}", rise[6]), "0.00078");
    assert_eq!(format!("{:.0}", 100.0 * rise[6] / plain[6]), "4");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1369: the polar Mach grid (`--karman-tsien --wave-drag 0.95 --vary
/// mach=0.70:0.82:7`) written as a table and solved again through
/// `--states` with the same switches gives the same CSV byte for byte, and
/// each row solved alone (a one-row `--states` table) gives that row byte
/// for byte; (T1422) with `--json` the rows read back hold the same `cdw`
/// bit for bit.
#[test]
fn polar_mach_grid_reads_back() {
    let dir = folder("states");
    let run = |extra: &[&str]| -> String {
        let base = [
            "grid",
            "b737.avl",
            "--polars",
            "b737.polars",
            "--karman-tsien",
            "--wave-drag",
            "0.95",
            "-q",
        ];
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args([&base[..], extra].concat())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{extra:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let csv = run(&["--vary", "mach=0.70:0.82:7"]);
    assert!(csv.starts_with("alpha,beta,wx,wy,wz,mach,"));
    std::fs::write(dir.join("states.csv"), &csv).unwrap();
    assert_eq!(run(&["--states", "states.csv"]), csv);
    let mut lines = csv.lines();
    let head = lines.next().unwrap();
    let rows: Vec<&str> = lines.collect();
    assert_eq!(rows.len(), 7);
    for row in rows {
        let one = format!("{head}\n{row}\n");
        std::fs::write(dir.join("one.csv"), &one).unwrap();
        assert_eq!(run(&["--states", "one.csv"]), one);
    }
    // T1422: the rows read back with --states hold the --vary grid's cdw
    // bit for bit.
    let cdw = |text: String| -> Vec<u64> {
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["cdw"].as_f64().unwrap().to_bits())
            .collect()
    };
    let want = cdw(run(&["--vary", "mach=0.70:0.82:7", "--json"]));
    assert_eq!(want.len(), 7);
    assert!(want.iter().any(|&b| f64::from_bits(b) > 0.0));
    assert_eq!(cdw(run(&["--states", "states.csv", "--json"])), want);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1370: `volar grid --json --polars --karman-tsien` rows hold
/// `critical_mach_strips`: on the b737 Mach grid each row's list equals
/// `volar solve --json`'s at that state (its alpha, elevator and Mach
/// number), their union is the grid warning's list, and without
/// `--karman-tsien` every row's list is empty.
#[test]
fn grid_rows_name_their_critical_strips() {
    let dir = folder("critical");
    let volar = |args: &[&str]| -> (String, String) {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let grid = [
        "grid",
        "b737.avl",
        "--polars",
        "b737.polars",
        "--karman-tsien",
        "--vary",
        "mach=0.70:0.82:7",
        "--json",
    ];
    let (text, err) = volar(&grid);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let controls: Vec<String> = v["controls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_string())
        .collect();
    let list = |x: &serde_json::Value| -> Vec<u64> {
        x.as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_u64().unwrap())
            .collect()
    };
    let mut union = Vec::new();
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    for row in rows {
        let named = list(&row["critical_mach_strips"]);
        let alpha = row["alpha"].as_f64().unwrap().to_degrees().to_string();
        let mach = row["mach"].as_f64().unwrap().to_string();
        let mut args: Vec<String> = [
            "solve",
            "b737.avl",
            "--polars",
            "b737.polars",
            "--karman-tsien",
            "--json",
            "--mach",
            &mach,
            "--alpha",
            &alpha,
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        for (name, d) in controls.iter().zip(row["delcon"].as_array().unwrap()) {
            args.push("--control".into());
            args.push(format!("{name}={}", d.as_f64().unwrap()));
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (solved, _) = volar(&args);
        let s: serde_json::Value = serde_json::from_str(&solved).unwrap();
        assert_eq!(
            named,
            list(&s["cases"][0]["critical_mach_strips"]),
            "Mach {mach}"
        );
        union.extend(named);
    }
    union.sort_unstable();
    union.dedup();
    assert!(!union.is_empty());
    let line = err
        .lines()
        .find(|l| l.contains("states of the grid pass Korn's critical Mach"))
        .unwrap();
    let runs = line
        .split(" on ")
        .last()
        .unwrap()
        .split(" (")
        .next()
        .unwrap();
    let mut listed = Vec::new();
    for part in runs
        .trim_start_matches("strips ")
        .trim_start_matches("strip ")
        .split(", ")
    {
        match part.split_once('-') {
            Some((a, b)) => listed.extend(a.parse::<u64>().unwrap()..=b.parse::<u64>().unwrap()),
            None => listed.push(part.parse::<u64>().unwrap()),
        }
    }
    assert_eq!(listed, union, "{line}");
    let plain: Vec<&str> = grid
        .iter()
        .copied()
        .filter(|a| *a != "--karman-tsien")
        .collect();
    let (text, _) = volar(&plain);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    for row in v["rows"].as_array().unwrap() {
        assert_eq!(row["critical_mach_strips"], serde_json::json!([]));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1372: the numbers docs/cli-recipes.md quotes for the grid JSON
/// drag-rise recipe: no strip past its critical Mach number at Mach 0.70
/// and 0.72, strips 11-20 and 37-46 at 0.74, and 48 strips at 0.82; each
/// row's `mach` is the grid's step; (T1421) each row's `cdw` to the
/// digits the recipe quotes.
#[test]
fn grid_json_recipe_numbers() {
    let dir = whole("json-recipe");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args([
            "grid",
            "b737.avl",
            "--polars",
            "b737.polars",
            "--karman-tsien",
            "--wave-drag",
            "0.95",
            "--vary",
            "mach=0.70:0.82:7",
            "--json",
            "-q",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = v["rows"].as_array().unwrap();
    let list = |k: usize| -> Vec<u64> {
        rows[k]["critical_mach_strips"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_u64().unwrap())
            .collect()
    };
    for (k, row) in rows.iter().enumerate() {
        let want = 0.7 + k as f64 * ((0.82 - 0.7) / 6.0);
        assert!((row["mach"].as_f64().unwrap() - want).abs() <= 1e-15);
    }
    assert!(list(0).is_empty() && list(1).is_empty());
    let mid: Vec<u64> = (11..=20).chain(37..=46).collect();
    assert_eq!(list(2), mid);
    assert_eq!(list(6).len(), 48);
    // T1421: each row's cdw, to the recipe's digits (the CD rise
    // `recipe_numbers` checks, which `grid_rows_hold_the_wave_drag_share`
    // matches to 1e-12).
    let cdw: Vec<f64> = rows.iter().map(|r| r["cdw"].as_f64().unwrap()).collect();
    assert_eq!((cdw[0], cdw[1]), (0.0, 0.0));
    assert_eq!(format!("{:.0e}", cdw[2]), "5e-8");
    assert_eq!(format!("{:.5}", cdw[6]), "0.00078");
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    assert!(page.contains("0 at Mach 0.70 and 0.72, 5e-8 at 0.74 and 0.00078 at 0.82"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1373: the b737 Mach grid's stderr, exactly: the base state's clamp
/// and band lines (its trim at the run case's Mach 0.7, kappa 0.95), the
/// grid's clamp line, one line naming the union of the rows'
/// `critical_mach_strips`, and (T1374) the grid's band line.
#[test]
fn grid_warning_lines() {
    let dir = whole("lines");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args([
            "grid",
            "b737.avl",
            "--polars",
            "b737.polars",
            "--karman-tsien",
            "--wave-drag",
            "0.95",
            "--vary",
            "mach=0.70:0.82:7",
            "--json",
            "-q",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let w = "volar grid: warning: run case 1 of b737.avl";
    let clamp = format!(
        "{w}: section polars read past their tables' edges (Reynolds number on strips 1-52)"
    );
    let want = [
        clamp.clone(),
        format!(
            "{w}: Mach 0.7 is within 0.05 of Korn's critical Mach on strips 9-21, 35-47 (drag rise is near)"
        ),
        clamp,
        format!(
            "{w}: states of the grid pass Korn's critical Mach on strips 1-22, 27-48, 114-115, 126-127 (the Karman-Tsien rule no longer holds there)"
        ),
        // T1374: the strips in the band below theirs at any state.
        format!(
            "{w}: states of the grid are within 0.05 of Korn's critical Mach on strips 1-25, 27-51, 106, 114-137 (drag rise is near)"
        ),
    ];
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(err.lines().collect::<Vec<_>>(), want);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut union: Vec<u64> = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| {
            r["critical_mach_strips"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    union.sort_unstable();
    union.dedup();
    let listed: Vec<u64> = (1..=22)
        .chain(27..=48)
        .chain([114, 115, 126, 127])
        .collect();
    assert_eq!(union, listed);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1374: the grid's band line names the union of the strips each state's
/// own `volar solve` (at that state's alpha, controls and Mach number, the
/// same switches) names in its band line; T1375: each JSON row's
/// `near_critical_strips` is its state's list.
#[test]
fn grid_band_is_the_states_union() {
    let dir = folder("band");
    let volar = |args: &[&str]| -> (String, String) {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let strips_of = |line: &str| -> Vec<u64> {
        let runs = line
            .split(" on ")
            .last()
            .unwrap()
            .split(" (")
            .next()
            .unwrap();
        let mut out = Vec::new();
        for part in runs
            .trim_start_matches("strips ")
            .trim_start_matches("strip ")
            .split(", ")
        {
            match part.split_once('-') {
                Some((a, b)) => out.extend(a.parse::<u64>().unwrap()..=b.parse::<u64>().unwrap()),
                None => out.push(part.parse::<u64>().unwrap()),
            }
        }
        out
    };
    let switches = [
        "--polars",
        "b737.polars",
        "--karman-tsien",
        "--wave-drag",
        "0.95",
    ];
    let grid = [
        &["grid", "b737.avl", "--vary", "mach=0.70:0.82:7", "--json"][..],
        &switches,
    ]
    .concat();
    let (text, err) = volar(&grid);
    let band = err
        .lines()
        .find(|l| l.contains("states of the grid are within 0.05"))
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let controls: Vec<String> = v["controls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_string())
        .collect();
    let mut union = Vec::new();
    for row in v["rows"].as_array().unwrap() {
        let alpha = row["alpha"].as_f64().unwrap().to_degrees().to_string();
        let mach = row["mach"].as_f64().unwrap().to_string();
        let mut args: Vec<String> = ["solve", "b737.avl", "--mach", &mach, "--alpha", &alpha]
            .iter()
            .chain(&switches)
            .map(|s| (*s).to_string())
            .collect();
        for (name, d) in controls.iter().zip(row["delcon"].as_array().unwrap()) {
            args.push("--control".into());
            args.push(format!("{name}={}", d.as_f64().unwrap()));
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (_, e) = volar(&args);
        let near = e
            .lines()
            .find(|l| l.contains("(drag rise is near)"))
            .map_or_else(Vec::new, strips_of);
        // T1375: the row's own list is its state's band line.
        let row_near: Vec<u64> = row["near_critical_strips"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_u64().unwrap())
            .collect();
        assert_eq!(row_near, near, "Mach {mach}");
        union.extend(near);
    }
    union.sort_unstable();
    union.dedup();
    assert!(!union.is_empty());
    assert_eq!(strips_of(band), union, "{band}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1388: with `--wave-drag 0.95`, the critical-Mach lists of
/// `volar derivs`, `hinge`, `shear` (each case) and `loads --json` (at the
/// top) use the wave drag's kappa, as `volar solve --json` does (T1363):
/// b737's run case at Mach 0.78, each command's lists equal solve's, and
/// solve's differ from the default kappa's.
#[test]
fn listings_use_the_wave_kappa() {
    let dir = folder("listings");
    let run = std::fs::read_to_string(dir.join("b737.run")).unwrap();
    let old = " Mach      =  0.700000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("b737.run"),
        run.replace(old, " Mach      =  0.780000"),
    )
    .unwrap();
    let base = [
        "b737.avl",
        "--polars",
        "b737.polars",
        "--karman-tsien",
        "--json",
    ];
    let lists = |command: &str, extra: &[&str]| -> (serde_json::Value, serde_json::Value) {
        let v = json(&dir, &[&[command][..], &base, extra].concat());
        let x = if command == "loads" {
            v
        } else {
            v["cases"][0].clone()
        };
        (
            x["critical_mach_strips"].clone(),
            x["near_critical_strips"].clone(),
        )
    };
    let plain = lists("solve", &[]);
    let waved = lists("solve", &["--wave-drag", "0.95"]);
    assert!(!waved.0.as_array().unwrap().is_empty());
    assert!(!waved.1.as_array().unwrap().is_empty());
    assert_ne!(plain, waved);
    for command in ["derivs", "hinge", "shear", "loads"] {
        assert_eq!(lists(command, &["--wave-drag", "0.95"]), waved, "{command}");
        assert_eq!(lists(command, &[]), plain, "{command}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1390: `volar grid --kappa 0.95` rows name the strips `volar solve
/// --kappa 0.95` names at each row's state (both lists), and the kappa
/// changes the lists of some row.
#[test]
fn grid_kappa_matches_solve() {
    let dir = folder("grid-kappa");
    let volar = |args: &[&str]| -> serde_json::Value { json(&dir, args) };
    let grid = |extra: &[&str]| {
        volar(
            &[
                &[
                    "grid",
                    "b737.avl",
                    "--polars",
                    "b737.polars",
                    "--karman-tsien",
                    "--vary",
                    "mach=0.70:0.82:7",
                    "--json",
                ][..],
                extra,
            ]
            .concat(),
        )
    };
    let keys = ["critical_mach_strips", "near_critical_strips"];
    let v = grid(&["--kappa", "0.95"]);
    let plain = grid(&[]);
    let controls: Vec<String> = v["controls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_string())
        .collect();
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    let mut changed = 0;
    for (row, p) in rows.iter().zip(plain["rows"].as_array().unwrap()) {
        let alpha = row["alpha"].as_f64().unwrap().to_degrees().to_string();
        let mach = row["mach"].as_f64().unwrap().to_string();
        let mut args: Vec<String> = [
            "solve",
            "b737.avl",
            "--polars",
            "b737.polars",
            "--karman-tsien",
            "--kappa",
            "0.95",
            "--json",
            "--mach",
            &mach,
            "--alpha",
            &alpha,
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        for (name, d) in controls.iter().zip(row["delcon"].as_array().unwrap()) {
            args.push("--control".into());
            args.push(format!("{name}={}", d.as_f64().unwrap()));
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let s = volar(&args);
        for key in keys {
            assert_eq!(row[key], s["cases"][0][key], "Mach {mach} {key}");
        }
        if keys.iter().any(|k| row[*k] != p[*k]) {
            changed += 1;
        }
    }
    assert!(changed > 0);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1371: `volar grid --json --polars --wave-drag` rows hold `cdw`, the
/// wave drag's share of CD: on the b737 Mach grid 0.70-0.82 each row's
/// cdw equals the CD rise over the same grid without `--wave-drag` to
/// 1e-12 of the rise (plus 1e-15 of CD for the rows that don't rise: zero
/// there, bit for bit), it grows with every step past 0.72, and the key is
/// absent without the rule.
#[test]
fn grid_rows_hold_the_wave_drag_share() {
    let dir = whole("cdw");
    let grid = |extra: &[&str]| -> serde_json::Value {
        let base = [
            "grid",
            "b737.avl",
            "--polars",
            "b737.polars",
            "--karman-tsien",
            "--vary",
            "mach=0.70:0.82:7",
            "--json",
            "-q",
        ];
        json(&dir, &[&base[..], extra].concat())
    };
    let (plain, waved) = (grid(&[]), grid(&["--wave-drag", "0.95"]));
    let (plain, waved) = (
        plain["rows"].as_array().unwrap(),
        waved["rows"].as_array().unwrap(),
    );
    assert_eq!(plain.len(), 7);
    assert!(plain.iter().all(|r| r.get("cdw").is_none()));
    let mut cdws = Vec::new();
    for (p, w) in plain.iter().zip(waved) {
        let cd = |r: &serde_json::Value| r["outputs"]["CD"].as_f64().unwrap();
        let rise = cd(w) - cd(p);
        let cdw = w["cdw"].as_f64().unwrap();
        let tol = 1e-12 * rise.abs() + 1e-15 * cd(p);
        assert!((cdw - rise).abs() <= tol, "{cdw} {rise}");
        cdws.push(cdw);
    }
    assert_eq!(cdws[0], 0.0);
    assert_eq!(cdws[1], 0.0);
    assert!(cdws.windows(2).skip(1).all(|r| r[1] > r[0]), "{cdws:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1415: `volar derivs`, `hinge` and `shear --json --polars --wave-drag`
/// cases (and, T1417, `volar loads --json`'s top; T1418, `volar modes`'
/// cases, against `volar trim`'s; T1419, `volar response` and `locus`' top)
/// hold `cdw`, bit for bit `volar solve`'s at the same case (b737's
/// run case at Mach 0.78, where the wave drag is not zero), and none
/// without the rule.
#[test]
fn listings_hold_the_wave_drag_share() {
    let dir = folder("listings-cdw");
    let run = std::fs::read_to_string(dir.join("b737.run")).unwrap();
    let old = " Mach      =  0.700000";
    assert!(run.contains(old));
    std::fs::write(
        dir.join("b737.run"),
        run.replace(old, " Mach      =  0.780000"),
    )
    .unwrap();
    let base = [
        "b737.avl",
        "--polars",
        "b737.polars",
        "--karman-tsien",
        "--json",
    ];
    let case = |command: &str, extra: &[&str]| -> serde_json::Value {
        json(&dir, &[&[command][..], &base, extra].concat())["cases"][0].clone()
    };
    let w = ["--wave-drag", "0.95"];
    let want = case("solve", &w)["cdw"].as_f64().unwrap();
    assert!(want > 0.0);
    for command in ["derivs", "hinge", "shear"] {
        let got = case(command, &w)["cdw"].as_f64().unwrap();
        assert_eq!(got.to_bits(), want.to_bits(), "{command}");
        assert!(case(command, &[]).get("cdw").is_none(), "{command}");
    }
    // T1417: `volar loads --json` at its top.
    let loads = |extra: &[&str]| json(&dir, &[&["loads"][..], &base, extra].concat());
    let got = loads(&w)["cdw"].as_f64().unwrap();
    assert_eq!(got.to_bits(), want.to_bits(), "loads");
    assert!(loads(&[]).get("cdw").is_none(), "loads");
    // T1418: `volar modes --json` cases, bit for bit `volar trim`'s.
    let want = case("trim", &w)["cdw"].as_f64().unwrap();
    assert!(want > 0.0);
    let got = case("modes", &w)["cdw"].as_f64().unwrap();
    assert_eq!(got.to_bits(), want.to_bits(), "modes");
    assert!(case("modes", &[]).get("cdw").is_none(), "modes");
    // T1419: `volar response` and `volar locus --json` at their top, bit
    // for bit `volar modes`'.
    let top = |command: &str, extra: &[&str]| {
        let args: &[&str] = match command {
            "response" => &["--control", "elevator", "--step", "1", "--time", "0.5"],
            "bode" => &["--control", "elevator", "--frequency", "1"],
            _ => &["--speed", "200:260:3"],
        };
        json(&dir, &[&[command][..], &base, args, extra].concat())
    };
    for command in ["response", "bode", "locus"] {
        let got = top(command, &w)["cdw"].as_f64().unwrap();
        assert_eq!(got.to_bits(), want.to_bits(), "{command}");
        assert!(top(command, &[]).get("cdw").is_none(), "{command}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1416: on the b737 grid with `--polars --karman-tsien --wave-drag`,
/// `--derivatives` leaves every row's `cdw` bit for bit the same, and a
/// state that fails to solve (Mach 1.2, past Prandtl-Glauert) has no
/// `cdw` while the solved one keeps its own.
#[test]
fn grid_cdw_with_derivatives_and_failed_states() {
    let dir = folder("cdw-edges");
    let run = |vary: &str, extra: &[&str]| -> (Option<i32>, serde_json::Value) {
        let base = [
            "grid",
            "b737.avl",
            "--polars",
            "b737.polars",
            "--karman-tsien",
            "--wave-drag",
            "0.95",
            "--vary",
            vary,
            "--json",
            "-q",
        ];
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args([&base[..], extra].concat())
            .output()
            .unwrap();
        (
            out.status.code(),
            serde_json::from_slice(&out.stdout).unwrap(),
        )
    };
    let cdw = |v: &serde_json::Value| -> Vec<Option<u64>> {
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.get("cdw").map(|c| c.as_f64().unwrap().to_bits()))
            .collect()
    };
    let (code, plain) = run("mach=0.74:0.82:3", &[]);
    assert_eq!(code, Some(0));
    let (code, with) = run("mach=0.74:0.82:3", &["--derivatives"]);
    assert_eq!(code, Some(0));
    assert!(with["rows"][0]["derivatives"].is_object());
    let want = cdw(&plain);
    assert_eq!(want.len(), 3);
    assert!(want.iter().all(Option::is_some));
    assert_eq!(cdw(&with), want);
    let (code, failed) = run("mach=0.78:1.2:2", &[]);
    assert_eq!(code, Some(1));
    let rows = failed["rows"].as_array().unwrap();
    assert!(rows[0]["error"].is_null() && rows[1]["error"].is_string());
    assert!(rows[0]["cdw"].as_f64().unwrap() > 0.0);
    assert!(rows[1].get("cdw").is_none());
    std::fs::remove_dir_all(dir).unwrap();
}
