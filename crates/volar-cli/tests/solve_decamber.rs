//! T1592: `volar solve --polars FILE --decamber`, the strips that stall.
//!
//! On b737 with the section polar of `decamber_stall_listing.rs` (T1041) on
//! every section, read from a side file: at 10 deg the listings before the
//! block are byte for byte those without the option, and the block is the
//! library's (tests/data/decamber-stall/b737.txt), with and without stalled
//! strips, for `--strips` and for `--listing fs`. docs/decambering.md quotes
//! it. A strip without a polar, a state outside a polar and the options that
//! don't go together. T3627: the block of `--whole-angles` below it, of the
//! controls turned by their whole angles. T3641: `volar trim --decamber`.
//! T3660: the block that sums up several run cases.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::{GLIBC_MATH, runs_dir, workspace_root};

const DASHES: &str = " ---------------------------------------------------------------\n";

/// A folder with b737 and side files: `full` with the polar on every
/// section, `wing` on the first surface's only.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-decamber-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if name.starts_with("b737") || name.ends_with(".dat") {
            std::fs::copy(&p, d.join(name)).unwrap();
        }
    }
    let mut csv = String::from("re,mach,alpha,cl,cd,cm\n");
    for a in -15..=25 {
        let r = f64::from(a).to_radians();
        let cl = 0.2 + 5.7 * r - 30.0 * r * r * r;
        let cd = 0.008 + 0.1 * r * r;
        writeln!(csv, "1e6,0,{a},{cl},{cd},0").unwrap();
    }
    std::fs::write(d.join("stall.csv"), csv).unwrap();
    let case = volar_io::case::load(&d.join("b737.avl")).unwrap();
    let (mut full, mut wing) = (String::new(), String::new());
    let mut named = std::collections::BTreeSet::new();
    for (k, s) in case.avl.surfaces.iter().enumerate() {
        let name = s.name.trim().to_string();
        // A side file's line covers every surface of its name.
        if !named.insert(name.clone()) {
            continue;
        }
        for section in 1..=s.sections.len() {
            writeln!(full, "{name}, {section}, stall.csv").unwrap();
            if k == 0 {
                writeln!(wing, "{name}, {section}, stall.csv").unwrap();
            }
        }
    }
    std::fs::write(d.join("full.polars"), full).unwrap();
    std::fs::write(d.join("wing.polars"), wing).unwrap();
    d
}

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["solve", "b737.avl"])
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// The library's block at `deg` degrees.
fn pinned(deg: u32) -> String {
    let path = workspace_root().join("tests/data/decamber-stall/b737.txt");
    let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let head = format!(" VOLAR decambering: stall margins at alpha {deg}.0000 deg\n");
    let start = text.find(&head).unwrap();
    let end = text[start..].find("strips stalled\n").unwrap() + "strips stalled\n".len();
    text[start..start + end].to_string()
}

/// The block's last line (T2997) with the lift and drag of `volar stall`'s
/// row at `deg` degrees, swept a degree at a time.
fn totals_line(dir: &Path, deg: u32) -> String {
    let [cl, cd, wake, cm] = stall_row(dir, "full.polars", deg);
    format!(" VOLAR: CL {cl:.5}, CDvis {cd:.5}, CDind {wake:.5}, Cm {cm:.5} from the strips\n")
}

/// `CL`, `CDvis`, (T3730) `CDind` and (T3746) `Cm` of `volar stall`'s row at `deg` degrees.
fn stall_row(dir: &Path, side: &str, deg: u32) -> [f64; 4] {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["stall", "b737.avl", "--mach=0.78", "--control=elevator=0"])
        .arg("--induced-drag")
        .args([
            format!("--polars={side}"),
            format!("--alpha=0:{deg}:{}", deg + 1),
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let csv = String::from_utf8(out.stdout).unwrap();
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let row: Vec<&str> = lines.last().unwrap().split(',').collect();
    let cell = |name: &str| -> f64 {
        let k = head.iter().position(|h| *h == name).unwrap();
        row[k].parse().unwrap()
    };
    ["CL", "CDvis", "CDind", "Cm"].map(cell)
}

#[test]
fn the_block_follows_unchanged_listings() {
    let dir = scratch("block");
    // The block's state: the header's Mach number, the elevator not trimming.
    let state = [
        "--mach=0.78",
        "--control=elevator=0",
        "--polars=full.polars",
    ];
    for (deg, stalled) in [(4, 0), (10, 12), (11, 14)] {
        let alpha = format!("--alpha={deg}");
        for listing in [&["--strips"][..], &["--listing", "fs"]] {
            let args = [&state[..], &[&alpha], listing].concat();
            let (code, plain, quiet) = run(&dir, &args);
            assert_eq!(code, Some(0), "{quiet}");
            assert!(!plain.contains("decambering") && !quiet.contains("decamber"));
            let (code, with, err) = run(&dir, &[&args[..], &["--decamber"]].concat());
            assert_eq!(code, Some(0), "{err}");
            let block = with.strip_prefix(&plain).expect("the listings unchanged");
            let block = block.strip_prefix(DASHES).expect("a line of dashes");
            let want = pinned(deg);
            // T2997: a line with the airplane's lift and drag ends it.
            let at = block.trim_end().rfind('\n').unwrap() + 1;
            let (block, totals) = block.split_at(at);
            assert_eq!(totals, totals_line(&dir, deg));
            if GLIBC_MATH {
                assert_eq!(block, want, "{deg} deg");
            } else {
                assert_eq!(block.lines().count(), want.lines().count());
                for (a, b) in block.lines().zip(want.lines()) {
                    assert_eq!(a.ends_with("stalled"), b.ends_with("stalled"), "{a}\n{b}");
                }
            }
            // Past stall, the branch on stderr; the other lines the same.
            let said: Vec<&str> = err.lines().filter(|l| l.contains("--decamber")).collect();
            if stalled == 0 {
                assert_eq!(said, [""; 0]);
            } else {
                let want = format!(
                    "volar solve: warning: run case 1 of b737.avl: --decamber: alpha \
                     {deg}.000 deg: {stalled} of 137 strips past their section's CLmax; \
                     post-stall solutions are not unique, this one continues the branch \
                     from alpha {}.000 deg",
                    deg - 1
                );
                assert_eq!(said, [want]);
            }
            let rest: String = err.lines().filter(|l| !l.contains("--decamber")).fold(
                String::new(),
                |mut s, l| {
                    s += l;
                    s.push('\n');
                    s
                },
            );
            assert_eq!(rest, quiet);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2714: `--json` gives each case `decambered`, the numbers of
/// `volar_cli::decambered` bit for bit, before stall and past it, with and
/// without a polar on every strip; the rest of the JSON stays.
#[test]
fn the_json_has_the_librarys_numbers() {
    let dir = scratch("json");
    let case = volar_io::case::load(&dir.join("b737.avl")).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, false).unwrap();
    let h = &case.avl.header;
    let prep = volar_aero::Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
    // One polar at one Reynolds number: any Reynolds numbers read it.
    let reynolds = vec![1e6; mesh.strips.len()];
    for (side, deg, stalled) in [
        ("full.polars", 4.0, 0),
        ("full.polars", 10.0, 12),
        ("wing.polars", 10.0, 12),
    ] {
        let polars = format!("--polars={side}");
        let alpha = format!("--alpha={deg}");
        let args = [
            "--json",
            "--mach=0.78",
            "--control=elevator=0",
            &polars,
            &alpha,
        ];
        let (code, plain, quiet) = run(&dir, &args);
        assert_eq!(code, Some(0), "{quiet}");
        let (code, with, err) = run(&dir, &[&args[..], &["--decamber"]].concat());
        assert_eq!(code, Some(0), "{err}");
        let plain: Value = serde_json::from_str(&plain).unwrap();
        let mut with: Value = serde_json::from_str(&with).unwrap();
        let got = with["cases"][0]
            .as_object_mut()
            .unwrap()
            .remove("decambered")
            .unwrap();
        assert_eq!(with, plain, "the rest unchanged");

        let text = std::fs::read_to_string(dir.join(side)).unwrap();
        let polars = volar_aero::polar::read_side_file(&text, &case.avl, &dir).unwrap();
        let point = volar_aero::OperatingPoint {
            alpha: f64::to_radians(deg),
            beta: 0.0,
            wrot: volar_geom::Vec3::ZERO,
            delcon: vec![0.0; mesh.n_controls],
            mach: h.mach,
            xyz_ref: h.xyz_ref,
            cdref: h.cdp_used(),
        };
        let want = volar_cli::decambered::decambered_state(
            &prep,
            (&case.avl, &mesh),
            (&polars, &[]),
            &reynolds,
            &point,
        )
        .unwrap();
        let margins = volar_aero::decamber::stall_margins(&want.sections, &want.solution);
        assert_eq!(got["CL"].as_f64(), Some(want.cl));
        // T2997, T3730, T3746: the lift, both drags and the moment of `volar stall`'s row, bit for bit.
        let numbers = ["CL", "CDvis", "CDind", "Cm"].map(|key| got[key].as_f64().unwrap());
        assert!(numbers[2] > 0.0, "{numbers:?}");
        assert_eq!(numbers, stall_row(&dir, side, deg as u32));
        assert_eq!(got["warning"].as_str(), want.warning.as_deref());
        assert_eq!(got["warning"].is_null(), stalled == 0);
        let strips = got["strips"].as_array().unwrap();
        assert_eq!(strips.len(), 137);
        let mut past = Vec::new();
        for (i, s) in strips.iter().enumerate() {
            assert_eq!(s["strip"], i + 1);
            assert_eq!(s["cl"].as_f64(), Some(want.solution.cl[i]));
            assert_eq!(s["margin"].as_f64(), margins[i], "strip {}", i + 1);
            if want.sections[i].is_none() {
                for key in ["cd", "decambering", "alpha_eff", "alpha_stall", "margin"] {
                    assert!(s[key].is_null(), "strip {} {key}", i + 1);
                }
                continue;
            }
            let num = |key: &str| s[key].as_f64().unwrap();
            assert_eq!(num("decambering"), want.solution.delta[i].to_degrees());
            // The polar's largest lift is at 14 deg.
            assert_eq!(num("alpha_stall"), 14.0);
            // The polar's cd at the angle, linear between its whole degrees.
            let (lo, t) = (num("alpha_eff").floor(), num("alpha_eff").rem_euclid(1.0));
            let row = |a: f64| 0.008 + 0.1 * a.to_radians().powi(2);
            let cd = row(lo) + t * (row(lo + 1.0) - row(lo));
            assert!((num("cd") - cd).abs() < 1e-12, "{} {cd}", num("cd"));
            assert_eq!(num("margin"), 14.0 - num("alpha_eff"));
            if num("margin") < 0.0 {
                past.push(json!(i + 1));
            }
        }
        assert_eq!(got["stalled"], Value::Array(past));
        assert_eq!(got["stalled"].as_array().unwrap().len(), stalled, "{side}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2716: AVL's plane with a section polar that peaks at 22.5 deg. Newton's
/// steps from one whole degree to the next stop at 23 deg; the states past
/// it now solve, the first with a warning that says how it was found, and
/// the last one, 31 deg, too.
#[test]
fn past_the_jump_of_the_plane() {
    let dir =
        std::env::temp_dir().join(format!("volar-decamber-jump-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in ["avl", "run", "mass"] {
        let name = format!("plane.{e}");
        std::fs::copy(runs_dir().join(&name), dir.join(&name)).unwrap();
    }
    let mut csv = String::from("re,mach,alpha,cl,cd,cm\n");
    for a in -40..=60 {
        let cl = 1.5 * (4.0 * f64::from(a).to_radians()).sin();
        writeln!(csv, "1e6,0,{a},{cl},0.01,0").unwrap();
    }
    std::fs::write(dir.join("sin.csv"), csv).unwrap();
    let case = volar_io::case::load(&dir.join("plane.avl")).unwrap();
    let mut side = String::new();
    for s in &case.avl.surfaces {
        for k in 1..=s.sections.len() {
            writeln!(side, "{}, {k}, sin.csv", s.name.trim()).unwrap();
        }
    }
    std::fs::write(dir.join("sin.polars"), side).unwrap();
    for (deg, found) in [(23, false), (24, true), (31, false)] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["solve", "plane.avl", "--json", "--control=elevator=0"])
            .args([
                "--polars=sin.polars",
                "--decamber",
                &format!("--alpha={deg}"),
            ])
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(0), "{deg} deg: {err}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        let d = &v["cases"][0]["decambered"];
        let stalled = d["stalled"].as_array().unwrap().len();
        assert!((1..56).contains(&stalled), "{deg} deg: {stalled}");
        // Every strip on its polar: the lift there at its effective angle.
        for s in d["strips"].as_array().unwrap() {
            let e = s["alpha_eff"].as_f64().unwrap();
            let row = |a: f64| 1.5 * (4.0 * a.to_radians()).sin();
            let (lo, t) = (e.floor(), e - e.floor());
            let on = row(lo) + t * (row(lo + 1.0) - row(lo));
            let cl = s["cl"].as_f64().unwrap();
            assert!((cl - on).abs() < 1e-9, "{deg} deg: {cl} vs {on}: {s}");
        }
        let warning = d["warning"].as_str().unwrap();
        assert!(err.contains(warning), "{err}");
        let how = if found {
            "this one is the nearest found to the branch from alpha 23.000 deg"
        } else {
            "this one continues the branch from alpha "
        };
        if GLIBC_MATH {
            assert!(warning.contains(how), "{deg} deg: {warning}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// docs/decambering.md's block is the pinned one's first lines, strips 13 to
/// 15 and last line, and the page names every column.
#[test]
fn the_page_quotes_the_block() {
    let page = volar_testdata::doc_text("docs/decambering.md");
    let page = page.replace("\r\n", "\n");
    let block = pinned(10);
    let lines: Vec<&str> = block.lines().collect();
    let quoted: Vec<&str> = [&lines[..2], &lines[14..17], &lines[lines.len() - 1..]].concat();
    let dir = scratch("page");
    let quoted = format!("```\n{}\n{}```", quoted.join("\n"), totals_line(&dir, 10));
    assert!(page.contains(&quoted), "{quoted}");
    std::fs::remove_dir_all(dir).unwrap();
    for column in [
        "cl",
        "alpha_eff",
        "alpha_stall",
        "margin",
        "stalled",
        "no polar",
        "CDvis",
        "CDind",
        "Cm",
    ] {
        assert!(page.contains(&format!("`{column}`")), "{column}");
    }
}

#[test]
fn strips_without_a_polar_and_refusals() {
    let dir = scratch("refused");
    let args = [
        "--control",
        "elevator=0",
        "--polars",
        "wing.polars",
        "--decamber",
    ];
    let (code, out, err) = run(&dir, &[&args[..], &["--alpha=8"]].concat());
    assert_eq!(code, Some(0), "{err}");
    let block = &out[out.find(" VOLAR decambering").unwrap()..];
    let bare = block.lines().filter(|l| l.ends_with("  no polar")).count();
    // Two lines above the strips and two below.
    let strips = block.lines().count() - 4;
    assert_eq!(strips, 137);
    assert_eq!(
        bare,
        137 - 52,
        "the wing's strips and their images have one"
    );
    assert!(
        block
            .lines()
            .nth(2)
            .unwrap()
            .starts_with("     1    6.1404 ")
    );

    // The polar ends before the angle a strip sees.
    let csv = std::fs::read_to_string(dir.join("stall.csv")).unwrap();
    let short: String = csv
        .lines()
        .take(1 + 21)
        .fold(String::new(), |s, l| s + l + "\n");
    std::fs::write(dir.join("stall.csv"), short).unwrap();
    let (code, out, err) = run(&dir, &[&args[..], &["--alpha=9"]].concat());
    assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
    let last = err.lines().last().unwrap();
    assert!(
        last.starts_with("volar solve: run case 1 of b737.avl: --decamber: no solution at alpha 9.000 deg, nor at 3.000 deg on the way from 0: strip ")
            && last.ends_with(" deg is outside its polar's range -15 to 5 deg"),
        "{last}"
    );

    let (code, out, err) = run(&dir, &["--decamber"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(
        err.contains("--polars") && err.contains("--decamber"),
        "{err}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// The JSON's case of `volar solve MODEL ARGS --decamber --whole-angles`.
fn both(dir: &Path, model: &str, args: &[&str]) -> Value {
    let mut all = vec!["solve", model, "--decamber", "--whole-angles", "--json"];
    all.extend(args);
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(&all)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{all:?}: {err}");
    let mut v: Value = serde_json::from_slice(&out.stdout).unwrap();
    v["cases"][0].take()
}

/// T3627: without a deflection the two blocks are one, bit for bit, on b737
/// with 12 stalled strips; with one the plain block stays as it is without
/// `--whole-angles`, and the text has the JSON's second state below that
/// option's totals.
/// T3746: deflected controls, one read from a flap table and one the lattice
/// has the moment of, and those turned by their whole angles.
#[test]
fn the_moment_of_deflected_controls_is_that_of_the_stall_table() {
    let dir = std::env::temp_dir().join(format!("volar-decamber-cm-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data");
    for folder in [data.join("flap-tables"), data.join("polars")] {
        for e in std::fs::read_dir(folder).unwrap() {
            let p = e.unwrap().path();
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let mut seen = Vec::new();
    for (model, side, controls) in [
        ("wing.avl", "wing.polars", vec!["--control=flap=10"]),
        (
            "test.avl",
            "stall.polars",
            vec!["--control=flap=10", "--control=elevator=-3"],
        ),
    ] {
        for alpha in [4, 14] {
            let polars = format!("--polars={side}");
            let args = [&[&polars[..]], &controls[..]].concat();
            let at = format!("--alpha={alpha}");
            let got = both(&dir, model, &[&args[..], &[&at]].concat());
            let out = Command::cargo_bin("volar")
                .unwrap()
                .current_dir(&dir)
                .args(["stall", model, "--json", "--induced-drag"])
                .args(&args)
                .arg(format!("--alpha=0:{alpha}:{}", alpha + 1))
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            let table: Value = serde_json::from_slice(&out.stdout).unwrap();
            let row = table["points"].as_array().unwrap().last().unwrap();
            for key in ["CL", "CDvis", "CDind", "Cm"] {
                assert_eq!(got["decambered"][key], row[key], "{model} {alpha} {key}");
            }
            let whole = got["whole_angles_decambered"]["Cm"].as_f64().unwrap();
            let line = row["Cm"].as_f64().unwrap();
            seen.push((line, whole));
        }
    }
    // The wing turns about its quarter chord: the flap table's cm alone.
    for (line, whole) in &seen[..2] {
        assert!((line + 0.05).abs() < 1e-12, "{line}");
        assert!((whole + 0.05).abs() < 1e-12, "{whole}");
    }
    // The flap's own moment is in the airplane's, a little more of it by the
    // whole angles; past stall the airplane turns nose down in both.
    let (line, whole) = seen[2];
    assert!((1e-3..0.02).contains(&(line - whole)), "{line} {whole}");
    assert!(seen[3].0 < -0.1 && seen[3].1 < -0.1, "{seen:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn whole_angles_have_a_block_of_their_own() {
    let dir = scratch("whole");
    let args = ["--mach=0.78", "--polars=full.polars"];
    let c = both(
        &dir,
        "b737.avl",
        &[&args[..], &["--control=elevator=0", "--alpha=10"]].concat(),
    );
    assert_eq!(c["decambered"]["stalled"].as_array().unwrap().len(), 12);
    assert_eq!(c["decambered"], c["whole_angles_decambered"]);

    let flap = ["--control=elevator=0", "--control=flap=6", "--alpha=9"];
    let args = [&args[..], &flap].concat();
    let c = both(&dir, "b737.avl", &args);
    let (plain, whole) = (&c["decambered"], &c["whole_angles_decambered"]);
    assert_ne!(plain, whole);
    let decamber = [&args[..], &["--decamber"]].concat();
    let (code, alone, err) = run(&dir, &decamber);
    assert_eq!(code, Some(0), "{err}");
    let warned = |err: &str, option: &str| {
        let start = format!("volar solve: warning: run case 1 of b737.avl: {option}: ");
        let mut lines = err.lines().filter_map(|l| l.strip_prefix(&start));
        let found = lines.next().map(str::to_string);
        assert_eq!(lines.next(), None);
        found
    };
    let (code, text, err) = run(&dir, &[&decamber[..], &["--whole-angles"]].concat());
    assert_eq!(code, Some(0), "{err}");
    for (option, state) in [("--decamber", plain), ("--whole-angles --decamber", whole)] {
        assert!(state["warning"].is_string());
        assert_eq!(warned(&err, option).as_deref(), state["warning"].as_str());
    }
    let more = text.strip_prefix(&alone).expect("the listings first");
    let head =
        format!("{DASHES} Controls turned by their whole angles, run case 1 (VOLAR's own)\n");
    assert!(more.starts_with(&head), "{more}");
    let (totals, block) = more
        .split_once("\n\n VOLAR decambering: stall margins at alpha 9.0000 deg\n")
        .expect("a second block");
    assert!(totals.lines().last().unwrap().starts_with("  Cntot "));
    let strips = whole["strips"].as_array().unwrap();
    let rows: Vec<&str> = block.lines().skip(1).take(strips.len()).collect();
    for (row, s) in rows.iter().zip(strips) {
        let cells: Vec<&str> = row.split_whitespace().collect();
        let n = |key: &str| s[key].as_f64().unwrap();
        assert_eq!(cells[0], s["strip"].to_string());
        for (cell, key, off) in [(2, "cl", 5.1e-6), (3, "alpha_eff", 5.1e-5)] {
            let x: f64 = cells[cell].parse().unwrap();
            assert!((x - n(key)).abs() < off, "{row}: {key} {}", n(key));
        }
        let stalled = n("margin") < 0.0;
        assert_eq!(row.ends_with("  stalled"), stalled, "{row}");
    }
    let [cl, cd, wake, cm] = ["CL", "CDvis", "CDind", "Cm"].map(|key| whole[key].as_f64().unwrap());
    let last =
        format!(" VOLAR: CL {cl:.5}, CDvis {cd:.5}, CDind {wake:.5}, Cm {cm:.5} from the strips\n");
    assert!(block.ends_with(&last), "{block}");

    std::fs::remove_dir_all(dir).unwrap();
}

/// T3627: a tail that turns as a whole stalls as the tail built at that
/// incidence, to 1e-10, where AVL's straight-line change does not; its flap
/// table's polar is the one at the deflection in both.
#[test]
fn an_all_moving_tail_stalls_as_its_incidence() {
    let dir = scratch("tail");
    let model = |ainc: f64| {
        let control = "CONTROL\nstab 1.0 0.0 0. 1. 0. 1.0\n";
        format!(
            "t\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0.25 0.0 0.0\n\
             SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\nANGLE\n2.0\n\
             SECTION\n0.0 0.0 0.0 1.2 0.0\nSECTION\n0.2 5.0 0.4 0.8 0.0\n\
             SURFACE\nTail\n6 1.0 8 1.0\nYDUPLICATE\n0.0\n\
             SECTION\n5.0 0.0 0.5 0.7 {ainc}\n{control}SECTION\n5.0 1.5 0.5 0.7 {ainc}\n{control}"
        )
    };
    let sides = "Wing, 1, stall.csv\nWing, 2, stall.csv\nTail, 1, stall.csv\nTail, 2, stall.csv\n";
    std::fs::write(dir.join("t.polars"), sides).unwrap();
    // A flap table whose polars are the section's own at every deflection.
    let table = "flap stab, -30 = stall.csv; 0 = stall.csv; 30 = stall.csv\n";
    std::fs::write(dir.join("f.polars"), format!("{sides}{table}")).unwrap();
    let run = "\n Run case  1:  a\n\n alpha -> alpha = 0.0\n beta -> beta = 0.0\n\
               pb/2V -> pb/2V = 0.0\n qc/2V -> qc/2V = 0.0\n rb/2V -> rb/2V = 0.0\n\
               stab -> stab = 0.0\n\n velocity = 30.0 m/s\n density = 1.225 kg/m^3\n X_cg = 0.25 m\n";
    for model in ["turned", "built"] {
        std::fs::write(dir.join(format!("{model}.run")), run).unwrap();
    }
    let mut worst = 0.0_f64;
    for (ainc, delta, alpha, stalled) in [
        (0.0, 0.0, 4, false),
        (0.0, -5.0, 10, false),
        (1.0, 14.0, 10, true),
        (0.0, 18.0, 4, true),
        (0.0, -9.0, 0, false),
    ] {
        std::fs::write(dir.join("turned.avl"), model(ainc)).unwrap();
        std::fs::write(dir.join("built.avl"), model(ainc + delta)).unwrap();
        let (set, alpha) = (
            format!("--control=stab={delta}"),
            format!("--alpha={alpha}"),
        );
        let want = both(&dir, "built.avl", &["--polars=t.polars", &alpha]);
        let want = &want["decambered"];
        for side in ["--polars=t.polars", "--polars=f.polars"] {
            let c = both(&dir, "turned.avl", &[side, &alpha, &set]);
            let far = |got: &Value| {
                assert_eq!(got["stalled"].is_array(), want["stalled"].is_array());
                let mut far = 0.0_f64;
                for key in ["CL", "CDvis", "CDind", "Cm"] {
                    far = far.max((got[key].as_f64().unwrap() - want[key].as_f64().unwrap()).abs());
                }
                let rows = |v: &Value| v["strips"].as_array().unwrap().clone();
                let (got, want) = (rows(got), rows(want));
                assert_eq!((got.len(), want.len()), (40, 40));
                for (g, w) in got.iter().zip(&want) {
                    for key in ["cl", "cd", "decambering", "alpha_eff", "margin"] {
                        far = far.max((g[key].as_f64().unwrap() - w[key].as_f64().unwrap()).abs());
                    }
                }
                far
            };
            let whole = &c["whole_angles_decambered"];
            assert!(far(whole) < 1e-10, "{ainc} + {delta}: {}", far(whole));
            assert_eq!(whole["stalled"], want["stalled"]);
            // The tail's strips come after the wing's 24.
            let tail = |n: &Value| n.as_u64().unwrap() > 24;
            let past = whole["stalled"].as_array().unwrap();
            assert_eq!(past.iter().any(tail), stalled, "{ainc} + {delta}: {past:?}");
            worst = worst.max(far(&c["decambered"]));
        }
    }
    assert!(worst > 1e-2, "{worst}");

    // At 4 deg with the tail at 12 its strips see up to 8.03 deg AVL's way
    // and 8.21 turned. A polar that ends between them stops the second block
    // only, and the error names both options.
    std::fs::write(dir.join("turned.avl"), model(0.0)).unwrap();
    let csv = std::fs::read_to_string(dir.join("stall.csv")).unwrap();
    let mut short: Vec<&str> = csv.lines().take(1 + 24).collect();
    assert!(short[24].starts_with("1e6,0,8,"));
    let r = 8.12_f64.to_radians();
    let last = format!("1e6,0,8.12,{},0.01,0\n", 0.2 + 5.7 * r - 30.0 * r * r * r);
    short.push(&last);
    std::fs::write(dir.join("stall.csv"), short.join("\n")).unwrap();
    let solve = |more: &[&str]| {
        let args = ["solve", "turned.avl", "--polars=t.polars", "--alpha=4"];
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .args(["--control=stab=12", "--decamber"])
            .args(more)
            .output()
            .unwrap();
        (
            out.status.code(),
            out.stdout,
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let (code, _, err) = solve(&[]);
    assert_eq!(code, Some(0), "{err}");
    let (code, out, err) = solve(&["--whole-angles"]);
    assert_eq!((code, out.len()), (Some(1), 0), "{err}");
    let start =
        "volar solve: run case 1 of turned.avl: --whole-angles --decamber: at alpha 4.000 deg: ";
    assert!(err.lines().last().unwrap().starts_with(start), "{err}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3641: `volar trim --decamber` prints the block and the JSON object of
/// `volar solve --decamber` on a run file that trims to the same constraints,
/// bit for bit, before stall and past it; with `--whole-angles` also those of
/// the state trimmed that way, which `volar solve --whole-angles` gives at its
/// angles.
#[test]
fn a_trimmed_state_has_the_block() {
    let dir =
        std::env::temp_dir().join(format!("volar-decamber-trim-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "stall.polars", "stall.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let volar = |args: &[&str]| {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.success(), "{args:?}: {err}");
        (String::from_utf8(out.stdout).unwrap(), err)
    };
    let case = |args: &[&str]| -> Value {
        let mut v: Value = serde_json::from_str(&volar(&[args, &["--json"]].concat()).0).unwrap();
        v["cases"][0].take()
    };
    let block = |out: &str| out[out.find(" VOLAR decambering").expect("a block")..].to_string();
    let polars = ["--polars=stall.polars", "--decamber"];
    // The run case's elevator trims Cm; its alpha is direct.
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let alpha = run
        .lines()
        .find(|l| l.contains("->") && l.trim().starts_with("alpha"));
    for (cl, stalls) in [("0.5", false), ("2.0", true)] {
        let line = format!(" alpha        ->  CL          =   {cl}");
        std::fs::write(dir.join("cl.run"), run.replace(alpha.unwrap(), &line)).unwrap();
        let cl = format!("--cl={cl}");
        let trim = [&["trim", "test.avl", &cl][..], &polars].concat();
        let solve = [&["solve", "test.avl", "--run=cl.run"][..], &polars].concat();
        let (text, err) = volar(&trim);
        let (want, solve_err) = volar(&solve);
        assert_eq!(block(&text), block(&want));
        let said = |err: &str, start: &str| -> Vec<String> {
            let of = |l: &str| l.strip_prefix(start).map(str::to_string);
            err.lines()
                .filter_map(of)
                .filter(|l| l.contains("--decamber"))
                .collect()
        };
        let warned = said(&err, "volar trim: warning: ");
        assert_eq!(warned, said(&solve_err, "volar solve: warning: "));
        assert_eq!(warned.len(), usize::from(stalls), "{err}");
        let (got, want) = (case(&trim), case(&solve));
        assert_eq!(got["decambered"], want["decambered"]);
        assert_eq!(got["decambered"]["stalled"] != json!([]), stalls);
        // The trim is the one without the option.
        let plain = case(&["trim", "test.avl", &cl, polars[0]]);
        for key in ["state", "controls", "totals"] {
            assert_eq!(got[key], plain[key], "{key}");
        }

        let whole = [&trim[..], &["--whole-angles"]].concat();
        let c = case(&whole);
        assert_eq!(c["decambered"], got["decambered"]);
        let t = &c["whole_angle_trim"];
        assert_ne!(t["decambered"], c["decambered"]);
        let alpha = format!("--alpha={}", t["state"]["alpha"]);
        let mut at = vec!["solve", "test.avl", &alpha, "--whole-angles"];
        at.extend(polars);
        let controls: Vec<String> = (t["controls"].as_array().unwrap().iter())
            .map(|c| {
                format!(
                    "--control={}={}",
                    c["name"].as_str().unwrap(),
                    c["deflection"]
                )
            })
            .collect();
        at.extend(controls.iter().map(String::as_str));
        let direct = case(&at);
        let rows = |v: &Value| v["strips"].as_array().unwrap().clone();
        let (a, b) = (&t["decambered"], &direct["whole_angles_decambered"]);
        assert_eq!(a["stalled"], b["stalled"]);
        for (a, b) in rows(a).iter().zip(&rows(b)) {
            let (a, b) = (a["cl"].as_f64().unwrap(), b["cl"].as_f64().unwrap());
            assert!((a - b).abs() < 1e-10, "{a} {b}");
        }
        // The last block of the text is the JSON's second state.
        let (text, _) = volar(&whole);
        let [cl, cd, wake, cm] = ["CL", "CDvis", "CDind", "Cm"].map(|key| a[key].as_f64().unwrap());
        let last = format!(
            " VOLAR: CL {cl:.5}, CDvis {cd:.5}, CDind {wake:.5}, Cm {cm:.5} from the strips\n"
        );
        assert!(text.ends_with(&last), "{text}");
        assert_eq!(text.matches(" VOLAR decambering").count(), 2);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3660: several run cases end with a block of one line each: the stalled
/// strips and the least margin of each case's JSON, and a case that does not
/// trim; the text before it is the cases' own, one after the other. One case
/// has no such block, nor has JSON.
#[test]
fn several_cases_end_with_a_line_each() {
    let dir = std::env::temp_dir().join(format!(
        "volar-decamber-cases-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["stall.polars", "stall.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(data.join("test.run")).unwrap();
    let start = run.find(" ----").unwrap();
    let alpha = run
        .lines()
        .find(|l| l.contains("->") && l.trim().starts_with("alpha"));
    let case = |k: usize, constraint: &str| {
        let line = format!(" alpha        ->  {constraint}");
        let case = run[start..].replace(alpha.unwrap(), &line);
        case.replace("Run case  1:", &format!("Run case  {k}:"))
    };
    let wanted = [
        "alpha       =   4.0",
        "CL          =   2.0",
        "CL          =   99.0",
    ];
    let cases: String = (wanted.iter().enumerate())
        .map(|(i, c)| case(i + 1, c) + "\n")
        .collect();
    std::fs::write(dir.join("test.run"), cases).unwrap();
    let volar = |command: &str, cases: &str, more: &[&str]| {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args([
                command,
                "test.avl",
                "--polars=stall.polars",
                "--decamber",
                "--case",
                cases,
            ])
            .args(more)
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    let head = " VOLAR decambering: 2 run cases\n   case     alpha        CL        CD        Cm  stalled    margin  least margin at\n";
    let model = volar_io::case::load(&dir.join("test.avl")).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&model.avl, &dir, false).unwrap();
    let line = |k: usize, c: &Value| {
        let d = &c["decambered"];
        let least = (d["strips"].as_array().unwrap().iter())
            .filter_map(|s| Some((s["margin"].as_f64()?, s["strip"].as_u64().unwrap() as usize)))
            .reduce(|a, b| if b.0 < a.0 { b } else { a });
        let (margin, strip) = least.unwrap();
        let s = &mesh.strips[strip - 1];
        let surface = mesh.surfaces[s.surface].name.trim();
        format!(
            " {k:6} {:9.4} {:9.5} {:9.5} {:9.5} {:8} {margin:9.4}  strip {strip} ({surface}, y {:.4})\n",
            c["state"]["alpha"].as_f64().unwrap(),
            d["CL"].as_f64().unwrap(),
            d["CDvis"].as_f64().unwrap() + d["CDind"].as_f64().unwrap(),
            d["Cm"].as_f64().unwrap(),
            d["stalled"].as_array().unwrap().len(),
            s.le.y
        )
    };
    let json: Value = serde_json::from_str(&volar("solve", "1,2", &["--json"]).1).unwrap();
    let cases = json["cases"].as_array().unwrap();
    let lines = [line(1, &cases[0]), line(2, &cases[1])];
    assert!(lines[0].contains("        0  ") && !lines[1].contains("        0  "));
    for command in ["solve", "trim"] {
        let (code, text, err) = volar(command, "1,2", &[]);
        assert_eq!(code, Some(0), "{err}");
        let (own, block) = text.split_at(text.rfind(DASHES).unwrap());
        assert_eq!(block, format!("{DASHES}{head}{}", lines.concat()));
        let each = ["1", "2"].map(|k| volar(command, k, &[]).1);
        assert_eq!(own, each.concat());
    }
    // One that does not trim; and with the controls' whole angles the first block's strips.
    let (code, text, err) = volar("solve", "all", &["--whole-angles"]);
    assert_eq!(code, Some(1), "{err}");
    let block = &text[text.rfind(DASHES).unwrap()..];
    let head = head.replace("2 run", "3 run");
    let last = "      3  not trimmed\n";
    assert_eq!(block, format!("{DASHES}{head}{}{last}", lines.concat()));
    // In a file as on stdout.
    let (code, out, _) = volar("solve", "1,2", &["-o", "cases.txt"]);
    assert_eq!((code, out.as_str()), (Some(0), ""));
    let file = std::fs::read_to_string(dir.join("cases.txt")).unwrap();
    assert_eq!(file, volar("solve", "1,2", &[]).1);
    std::fs::remove_dir_all(dir).unwrap();
}
