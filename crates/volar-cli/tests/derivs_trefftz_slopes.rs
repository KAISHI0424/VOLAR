//! T3151: `volar derivs --trefftz-slopes`: the slopes of `CDff` and `e` with
//! both symmetry planes on.
//!
//! - greff (controls) and testdes (design variables), above a ground plane and
//!   below a free surface, at several angles, trimmed to a lift and in SM:
//!   every slope equals the central difference of `volar solve`'s `CDff` and
//!   `e` to 1e-6, and most listed ones do not.
//! - The same model with both halves above the plane, which has one plane
//!   only, lists the same slopes.
//! - The listing and the JSON's other keys stay as without the option; the
//!   text holds the JSON's numbers.
//! - Refused, before any solve and by the file's name, with one plane, none,
//!   or without controls and design variables, and with `--body`.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{runs_dir, test_id};

const GREFF: &str = " 1       1       -0.05";
const TESTDES: &str = " 1       0       0.0";

fn volar(dir: &Path, args: &[&str]) -> Output {
    let mut c = Command::cargo_bin("volar").unwrap();
    c.current_dir(dir).args(args).output().unwrap()
}

fn text(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{args:?}: {said}");
    String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
}

fn case(dir: &Path, args: &[&str]) -> Value {
    let v: Value = serde_json::from_str(&text(dir, &[args, &["--json"]].concat())).unwrap();
    v["cases"][0].clone()
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-trefftz-slopes-{}-{tag}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The sample `name` with the flags and `Zsym` of its line `old` as `new`.
fn sample(name: &str, old: &str, new: &str) -> String {
    let text = std::fs::read_to_string(runs_dir().join(name)).unwrap();
    let text = text.replace("\r\n", "\n");
    assert_eq!(text.matches(old).count(), 1, "{name}");
    text.replace(old, new)
}

fn slopes(v: &Value, of: &str) -> Vec<(String, [f64; 2])> {
    let each = v[of].as_array().unwrap().iter();
    each.map(|s| {
        let number = |k: &str| s[k].as_f64().unwrap();
        let name = s["name"].as_str().unwrap().to_string();
        (name, [number("CDff"), number("e")])
    })
    .collect()
}

#[test]
fn they_are_the_central_differences() {
    let dir = folder("differences");
    let (mut most, mut wrong, mut all) = (0.0_f64, 0, 0);
    for (name, old, planes, option, of) in [
        (
            "greff.avl",
            GREFF,
            [" 1 1 -0.05", " 1 -1 -0.05"],
            "--control",
            "controls",
        ),
        (
            "testdes.avl",
            TESTDES,
            [" 1 1 -0.5", " 1 -1 -0.5"],
            "--design",
            "designs",
        ),
    ] {
        for flags in planes {
            std::fs::write(dir.join("m.avl"), sample(name, old, flags)).unwrap();
            for more in [
                &["--alpha=2"][..],
                &["--alpha=-3", "--mixed"],
                &["--alpha=8"],
            ] {
                let own = case(
                    &dir,
                    &[&["derivs", "m.avl", "-q", "--trefftz-slopes"], more].concat(),
                );
                let got = slopes(&own["trefftz_slopes"], of);
                let listed = slopes(&own, of);
                assert_eq!(got.len(), if name == "greff.avl" { 3 } else { 5 });
                assert_eq!(got.len(), listed.len());
                for ((variable, own), (listed_name, listed)) in got.iter().zip(&listed) {
                    assert_eq!(variable, listed_name);
                    let at = |step: &str| {
                        let set = format!("{option}={variable}={step}");
                        let v = case(&dir, &["solve", "m.avl", "-q", more[0], &set]);
                        ["CDff", "e"].map(|k| v["totals"][k].as_f64().unwrap())
                    };
                    // Two steps, whose errors of second order go out.
                    let half = |step: &str| {
                        let (up, down) = (at(step), at(&format!("-{step}")));
                        [0, 1].map(|k| (up[k] - down[k]) / (2.0 * step.parse::<f64>().unwrap()))
                    };
                    let (near, far, size) = (half("0.002"), half("0.004"), at("0"));
                    for k in 0..2 {
                        let want = (4.0 * near[k] - far[k]) / 3.0;
                        let scale = want.abs().max(size[k].abs() * 1e-2);
                        let off = (own[k] - want).abs() / scale;
                        most = most.max(off);
                        assert!(
                            off < 1e-6,
                            "{name}{flags} {more:?} {variable} {k}: {} {want}",
                            own[k]
                        );
                        wrong += usize::from((listed[k] - want).abs() > 1e-2 * scale);
                        all += 1;
                    }
                }
            }
        }
    }
    eprintln!("largest difference {most:e}; listed ones off by over 1 %: {wrong} of {all}");
    assert_eq!(all, 96);
    assert!(wrong > 80, "{wrong}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A trim to a lift: the slopes are those of the state it ends in, with the
/// angle held.
#[test]
fn a_trimmed_case_has_those_of_its_state() {
    let dir = folder("trimmed");
    std::fs::write(dir.join("m.avl"), sample("greff.avl", GREFF, GREFF)).unwrap();
    let trimmed = ["derivs", "m.avl", "-q", "--trefftz-slopes", "--cl=0.4"];
    let got = case(&dir, &trimmed);
    let trim = case(&dir, &["trim", "m.avl", "-q", "--cl=0.4"]);
    let alpha = format!("--alpha={}", trim["state"]["alpha"].as_f64().unwrap());
    let want = case(&dir, &["derivs", "m.avl", "-q", "--trefftz-slopes", &alpha]);
    let pairs = (slopes(&got["trefftz_slopes"], "controls").into_iter())
        .zip(slopes(&want["trefftz_slopes"], "controls"));
    for ((name, got), (_, want)) in pairs {
        for (a, b) in got.iter().zip(want) {
            assert!((a - b).abs() <= 1e-10 * b.abs(), "{name}: {a} {b}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Both halves of the wing above the plane (`iYsym = 0`): the listed slopes
/// of that file, which has one plane, are the option's.
#[test]
fn both_halves_above_the_plane_list_them() {
    let dir = folder("halves");
    let half = sample("greff.avl", GREFF, GREFF);
    std::fs::write(dir.join("half.avl"), &half).unwrap();
    let line = half.lines().position(|l| l.starts_with("SURFACE")).unwrap();
    let mut lines: Vec<&str> = half.lines().collect();
    // After the name and the line of the vortex counts.
    let counts = (line + 2..lines.len()).find(|&i| {
        let first = lines[i].split_whitespace().next().unwrap_or("#");
        first.parse::<f64>().is_ok()
    });
    lines.insert(counts.unwrap() + 1, "YDUPLICATE\n0.0");
    let whole = lines.join("\n") + "\n";
    std::fs::write(dir.join("whole.avl"), whole.replace(GREFF, " 0 1 -0.05")).unwrap();
    for alpha in ["--alpha=2", "--alpha=7"] {
        let args = ["derivs", "half.avl", "-q", "--trefftz-slopes", alpha];
        let own = slopes(&case(&dir, &args)["trefftz_slopes"], "controls");
        let whole = slopes(
            &case(&dir, &["derivs", "whole.avl", "-q", alpha]),
            "controls",
        );
        assert_eq!(own.len(), 3);
        for ((name, own), (_, whole)) in own.iter().zip(&whole) {
            for (a, b) in own.iter().zip(whole) {
                assert!((a - b).abs() <= 1e-9 * b.abs(), "{alpha} {name}: {a} {b}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_listing_stays_and_the_block_holds_the_numbers() {
    let dir = folder("listing");
    // Controls and design variables in one file, a long name among them.
    let both = sample("testdes.avl", TESTDES, " 1 1 -0.5").replace("Des1", "a_long_twist_name");
    let at = both.find("SECTION").unwrap();
    let end = at + both[at..].find("DESIGN").unwrap();
    let both = format!(
        "{}CONTROL\nflap 1. 0.7 0. 0. 0. 1.\n{}",
        &both[..end],
        &both[end..]
    );
    std::fs::write(dir.join("m.avl"), both).unwrap();
    for more in [&["--alpha=4"][..], &["--alpha=4", "--mixed"]] {
        let base = [&["derivs", "m.avl", "-q"], more].concat();
        let with = [&base[..], &["--trefftz-slopes"]].concat();
        let (plain, listing) = (text(&dir, &base), text(&dir, &with));
        let block = listing.strip_prefix(&plain[..]).expect("the listing first");
        let mut v = case(&dir, &with);
        let own = v.as_object_mut().unwrap().remove("trefftz_slopes").unwrap();
        assert_eq!(v, case(&dir, &base));
        let lines: Vec<&str> = block.lines().collect();
        assert_eq!(lines[0], format!(" {}", "-".repeat(63)));
        assert_eq!(
            lines[1],
            " Slopes of CDff and e with both symmetry planes of run case 1 (VOLAR's own)"
        );
        assert_eq!(
            lines[3].split_whitespace().collect::<Vec<_>>(),
            ["CDff", "as", "listed", "e", "as", "listed"]
        );
        let mut rows = lines[4..].iter();
        for (of, what, n) in [
            ("controls", "  per degree", 1),
            ("designs", "  per unit", 5),
        ] {
            assert_eq!(rows.next(), Some(&what));
            let (own, listed) = (slopes(&own, of), slopes(&v, of));
            assert_eq!((own.len(), listed.len()), (n, n));
            for ((name, own), (_, listed)) in own.iter().zip(&listed) {
                let row = rows.next().unwrap();
                assert_eq!(row.len(), lines[3].len(), "{row}");
                let want = format!(
                    "{name} {:.7} {:.7} {:.6} {:.6}",
                    own[0], listed[0], own[1], listed[1]
                );
                assert_eq!(row.split_whitespace().collect::<Vec<_>>().join(" "), want);
            }
        }
        assert_eq!(rows.next(), None);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn refused_where_the_listed_slopes_are_right() {
    let dir = folder("refused");
    let said = |file: &str, more: &[&str]| {
        let args = [&["derivs", file, "--trefftz-slopes"], more].concat();
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty());
        String::from_utf8(out.stderr).unwrap()
    };
    let right = "volar derivs: --trefftz-slopes: one.avl: iYsym and iZsym are not both on, \
                 so the listed slopes of CDff and e are right as they are\n";
    for flags in [" 1 0 0.0", " 0 1 -0.05", " 0 -1 -0.05", " 0 0 0.0"] {
        std::fs::write(dir.join("one.avl"), sample("greff.avl", GREFF, flags)).unwrap();
        for more in [&[][..], &["--json"], &["--mixed", "--case=all"]] {
            assert_eq!(said("one.avl", more), right, "{flags} {more:?}");
        }
    }
    let bare = "Half\n0.0\n1 1 -1.0\n10. 1. 10.\n0. 0. 0.\n0.\nSURFACE\nWing\n4 1. 6 1.\n\
                SECTION\n0. 0. 0. 1. 0.\nSECTION\n0. 5. 0. 1. 0.\n";
    std::fs::write(dir.join("bare.avl"), bare).unwrap();
    assert_eq!(
        said("bare.avl", &[]),
        "volar derivs: --trefftz-slopes: bare.avl: the file has no controls and no design \
         variables, so no such slopes are listed\n"
    );
    std::fs::write(dir.join("m.avl"), sample("greff.avl", GREFF, GREFF)).unwrap();
    let out = volar(&dir, &["derivs", "m.avl", "--trefftz-slopes", "--body"]);
    assert_eq!(out.status.code(), Some(2));
    let out = String::from_utf8(out.stderr).unwrap();
    assert!(
        out.contains("'--trefftz-slopes' cannot be used with '--body'"),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The block of docs/ground-effect.md is what its command prints.
#[test]
fn the_pages_block_is_printed() {
    let page = volar_testdata::doc_text("docs/ground-effect.md");
    let (_, block) = page.split_once("```console\n$ volar ").unwrap();
    let (command, rest) = block.split_once('\n').unwrap();
    let want = rest.split_once("```").unwrap().0;
    let want = want.strip_prefix("...\n").unwrap();
    let args: Vec<&str> = command.split_whitespace().collect();
    let out = text(&runs_dir(), &args);
    assert!(out.ends_with(want), "{out}");
}
