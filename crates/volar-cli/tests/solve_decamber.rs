//! T1592: `volar solve --polars FILE --decamber`, the strips that stall.
//!
//! On b737 with the section polar of `decamber_stall_listing.rs` (T1041) on
//! every section, read from a side file: at 8 deg the listings before the
//! block are byte for byte those without the option, and the block is the
//! library's (tests/data/decamber-stall/b737.txt), with and without stalled
//! strips, for `--strips` and for `--listing fs`. docs/decambering.md quotes
//! it. A strip without a polar, a state outside a polar and the options that
//! don't go together.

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
    let (cl, cd) = stall_row(dir, "full.polars", deg);
    format!(" VOLAR: CL {cl:.5}, CDvis {cd:.5} from the strips\n")
}

/// `CL` and `CDvis` of `volar stall`'s row at `deg` degrees.
fn stall_row(dir: &Path, side: &str, deg: u32) -> (f64, f64) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["stall", "b737.avl", "--mach=0.78", "--control=elevator=0"])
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
    (cell("CL"), cell("CDvis"))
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
    for (deg, stalled) in [(4, 0), (8, 6), (9, 12)] {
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
        ("full.polars", 8.0, 6),
        ("wing.polars", 8.0, 6),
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
        // T2997: the lift and the drag of `volar stall`'s row, bit for bit.
        let numbers = (got["CL"].as_f64().unwrap(), got["CDvis"].as_f64().unwrap());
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
    let block = pinned(8);
    let lines: Vec<&str> = block.lines().collect();
    let quoted: Vec<&str> = [&lines[..2], &lines[14..17], &lines[lines.len() - 1..]].concat();
    let dir = scratch("page");
    let quoted = format!("```\n{}\n{}```", quoted.join("\n"), totals_line(&dir, 8));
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
        last.starts_with("volar solve: run case 1 of b737.avl: --decamber: at alpha ")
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
