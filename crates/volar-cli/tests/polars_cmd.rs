//! T1138: `volar polars FILE.avl --alpha A,B,...` writes
//! `PolarSession::strip_polars_csv_for` of the side file beside the .avl
//! file over the alpha sweep about a run case's state.
//!
//! - testcdcl-section (direct run case, tests/data/polars): the CSV
//!   equals the library call at the run case's operating point with each
//!   alpha, byte for byte; `--output` writes the same bytes and refuses an
//!   existing file without `--force`.
//! - test.avl (tests/data/polars/test.run, elevator trimmed for Cm 0):
//!   the sweep is about the fresh-session trim's state.
//! - A case without NAME.polars: one error line naming it, exit 1,
//!   nothing on stdout; no `--alpha`: exit 2.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::polar::{Clamped, PolarSession, StripClamps, solve_with_span_polars_clamps};
use volar_aero::{AxisOptions, OperatingPoint, Prepared, Session, TRIM_ITERATIONS};
use volar_geom::mesh::Mesh;
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-polars-cmd-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in [
        "testcdcl-section.avl",
        "test.avl",
        "sd7037.dat",
        "vanilla.avl",
    ] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("section.run", "testcdcl-section.run"),
        ("section.polars", "testcdcl-section.polars"),
        ("test.run", "test.run"),
        ("test.polars", "test.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
    ] {
        std::fs::copy(data.join(from), d.join(to)).unwrap();
    }
    d
}

/// The library's CSV for `name` in `dir` about the run case's state (as
/// given, else trimmed from a fresh session).
fn library(dir: &Path, name: &str, alphas: &[f64]) -> String {
    library_with_clamps(dir, name, alphas).0
}

/// [`library`] and each state's clamped strips
/// (`solve_with_span_polars_clamps` with the session's polars and
/// Reynolds numbers at that state).
fn library_with_clamps(dir: &Path, name: &str, alphas: &[f64]) -> (String, Vec<StripClamps>) {
    library_at(dir, name, alphas, &|_| {})
}

/// [`library_with_clamps`] with each point changed by `edit` after its
/// alpha is set.
fn library_at(
    dir: &Path,
    name: &str,
    alphas: &[f64],
    edit: &dyn Fn(&mut OperatingPoint),
) -> (String, Vec<StripClamps>) {
    let case = volar_io::case::load(&dir.join(format!("{name}.avl"))).unwrap();
    let mesh = Mesh::from_avl(&case.avl, dir, false).unwrap();
    let session = PolarSession::for_case(&case, &mesh, 0).unwrap().unwrap();
    let axes = AxisOptions::default();
    let base: OperatingPoint =
        match volar_aero::operating_point(&case.run, &case.avl.header, mesh.n_controls, 0, axes) {
            Ok(p) => p,
            Err(_) => {
                let c =
                    volar_aero::case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0)
                        .unwrap();
                let deldes = vec![0.0; mesh.n_designs];
                Session::new()
                    .exec(&case.avl, &mesh, &c, &deldes, TRIM_ITERATIONS, axes)
                    .unwrap()
                    .point
            }
        };
    let points: Vec<OperatingPoint> = alphas
        .iter()
        .map(|a| {
            let mut p = OperatingPoint {
                alpha: a.to_radians(),
                ..base.clone()
            };
            edit(&mut p);
            p
        })
        .collect();
    let prep = Prepared::new(&case.avl, &mesh, base.mach, base.xyz_ref, base.xyz_ref).unwrap();
    let clamps = points
        .iter()
        .map(|p| {
            solve_with_span_polars_clamps(
                &prep,
                &case.avl,
                &mesh,
                p,
                &[],
                Some(&session.polars),
                &session.conditions.reynolds,
            )
            .unwrap()
            .1
        })
        .collect();
    let csv = session
        .strip_polars_csv_for(&prep, &case.avl, &mesh, &points)
        .unwrap();
    (csv, clamps)
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stderr), "", "{args:?}");
    text(&out.stdout)
}

#[test]
fn direct_case_equals_the_library() {
    let d = scratch("direct");
    let want = library(&d, "testcdcl-section", &[-2.0, 0.0, 4.0]);
    let got = ok(&d, &["polars", "testcdcl-section.avl", "--alpha=-2,0,4"]);
    assert_eq!(got, want);
    // 10 strips, 3 states each, after the header.
    assert_eq!(got.lines().count(), 1 + 10 * 3);
    assert!(got.starts_with("strip,re,mach,alpha,cl,cd,cm,table_cd,table_cm\n"));
    assert_eq!(
        ok(
            &d,
            &[
                "polars",
                "testcdcl-section.avl",
                "--alpha=-2,0,4",
                "-o",
                "p.csv"
            ]
        ),
        ""
    );
    assert_eq!(std::fs::read_to_string(d.join("p.csv")).unwrap(), want);
    let again = volar(
        &d,
        &[
            "polars",
            "testcdcl-section.avl",
            "--alpha",
            "1",
            "-o",
            "p.csv",
        ],
    );
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(
        text(&again.stderr),
        "volar polars: p.csv exists; add --force to replace it\n"
    );
    ok(
        &d,
        &[
            "polars",
            "testcdcl-section.avl",
            "--alpha",
            "1",
            "-o",
            "p.csv",
            "--force",
        ],
    );
    assert_eq!(
        std::fs::read_to_string(d.join("p.csv")).unwrap(),
        library(&d, "testcdcl-section", &[1.0])
    );
}

#[test]
fn trimmed_case_sweeps_about_the_trim() {
    let d = scratch("trim");
    let out = volar(&d, &["polars", "test.avl", "--alpha", "0,2,4"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), library(&d, "test", &[0.0, 2.0, 4.0]));
}

/// T2629: with `--trim-with-polars` the sweep is about the state `volar trim
/// --polars` reaches: at the trimmed angle every strip's cl, cd and cm are
/// `volar solve --polars`'s bit for bit (test.avl's run case, whose angle is
/// given; with a swept side file and the Karman-Tsien rule too), and with
/// alpha trimmed to a CL, where the angle goes through degrees, to 1e-12.
/// Without it the elevator is trimmed with the file's own drag, so the cl
/// differ. A case that needs no trim gives the same bytes either way; one
/// that can't be trimmed stops with `volar trim --polars`'s words.
#[test]
fn trim_with_polars_is_the_solves_state() {
    let d = scratch("polar-trim");
    let side = std::fs::read_to_string(d.join("test.polars")).unwrap();
    std::fs::write(d.join("swept.polars"), format!("swept\n{side}")).unwrap();
    let run = std::fs::read_to_string(d.join("test.run")).unwrap();
    let edited = |from: &str, to: &str, name: &str| {
        assert_eq!(run.matches(from).count(), 1, "{from}");
        std::fs::write(d.join(name), run.replace(from, to)).unwrap();
    };
    let alpha = " alpha        ->  alpha       =   4.00000";
    edited(alpha, " alpha        ->  CL          =   0.50000", "cl.run");
    edited(
        alpha,
        " alpha        ->  CL          =   30.0000",
        "far.run",
    );
    let rows = |csv: &str| -> Vec<[f64; 3]> {
        csv.lines()
            .skip(1)
            .map(|l| {
                let f: Vec<&str> = l.split(',').collect();
                [4, 5, 6].map(|k| f[k].parse().unwrap())
            })
            .collect()
    };
    for (run, extra, bits) in [
        ("test.run", &["--polars", "test.polars"][..], true),
        (
            "test.run",
            &["--polars", "swept.polars", "--karman-tsien"],
            true,
        ),
        ("cl.run", &["--polars", "test.polars"], false),
    ] {
        let at = format!("{run} {extra:?}");
        let common = [&["test.avl", "--run", run, "-q"], extra].concat();
        let solved = volar(&d, &[&["solve", "--json"], &common[..]].concat());
        assert_eq!(solved.status.code(), Some(0), "{at}");
        let v: serde_json::Value = serde_json::from_slice(&solved.stdout).unwrap();
        let case = &v["cases"][0];
        let want: Vec<[f64; 3]> = case["surfaces"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["strips"].as_array().unwrap())
            .map(|s| ["cl", "cd", "cm_c4"].map(|k| s[k].as_f64().unwrap()))
            .collect();
        let angle = format!("--alpha={}", case["state"]["alpha"]);
        let sweep = |more: &[&str]| -> String {
            let out = volar(&d, &[&["polars", &angle], &common[..], more].concat());
            assert_eq!(out.status.code(), Some(0), "{at}: {}", text(&out.stderr));
            text(&out.stdout)
        };
        let got = rows(&sweep(&["--trim-with-polars"]));
        assert_eq!(got.len(), 41, "{at}");
        if bits {
            assert_eq!(got, want, "{at}");
        }
        let largest = |a: &[[f64; 3]], b: &[[f64; 3]]| -> f64 {
            assert_eq!(a.len(), b.len());
            let differ = |(x, y): (&f64, &f64)| (x - y).abs();
            let all = a.as_flattened().iter().zip(b.as_flattened());
            all.map(differ).fold(0.0, f64::max)
        };
        assert!(largest(&got, &want) < 1e-12, "{at}");
        let own = largest(&rows(&sweep(&[])), &want);
        assert!(own > 1e-5, "{at}: {own}");
        // The JSON says so.
        let json: serde_json::Value =
            serde_json::from_str(&sweep(&["--trim-with-polars", "--json"])).unwrap();
        assert_eq!(json["trim_with_polars"], true, "{at}");
        let strips = json["alphas"][0]["strips"].as_array().unwrap();
        let cl: Vec<f64> = strips.iter().map(|s| s["cl"].as_f64().unwrap()).collect();
        assert_eq!(cl, got.iter().map(|r| r[0]).collect::<Vec<_>>(), "{at}");
        let plain: serde_json::Value = serde_json::from_str(&sweep(&["--json"])).unwrap();
        assert_eq!(plain.get("trim_with_polars"), None, "{at}");
    }
    let direct = ["polars", "testcdcl-section.avl", "--alpha=-2,4"];
    let with = [&direct[..], &["--trim-with-polars"]].concat();
    assert_eq!(ok(&d, &direct), ok(&d, &with));
    let far = ["test.avl", "--run", "far.run", "-q"];
    let more = ["polars", "--alpha=0", "--trim-with-polars"];
    let got = volar(&d, &[&more[..], &far].concat());
    let trim = [&["trim"][..], &far, &["--polars", "test.polars"]].concat();
    let want = volar(&d, &trim);
    assert_eq!(
        (got.status.code(), text(&got.stdout)),
        (Some(1), String::new())
    );
    let why = text(&want.stderr).replace("volar trim: ", "volar polars: ");
    assert!(why.contains("Cannot trim."), "{why}");
    assert_eq!(text(&got.stderr), why);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn refusals() {
    let d = scratch("refusals");
    let out = volar(&d, &["polars", "vanilla.avl", "--alpha", "1"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(
        text(&out.stderr),
        "volar polars: vanilla.avl has no side file vanilla.polars beside it; how to write one: \
         https://github.com/KAISHI0424/VOLAR/blob/main/docs/polars.md\n"
    );
    let out = volar(&d, &["polars", "testcdcl-section.avl"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(text(&out.stdout), "");
    let out = volar(
        &d,
        &[
            "polars",
            "testcdcl-section.avl",
            "--alpha",
            "1",
            "--case",
            "2",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "volar polars: testcdcl-section.run has 1 run case, not 2\n"
    );
}

/// What a clamp note names, and whether a strip clamped it.
type ClampKind = fn(&Clamped) -> bool;

/// The strips (from 1) a clamp note names for one kind (`lift
/// coefficient`, `Reynolds number`, `Mach number`), runs `a-b` expanded.
fn noted(note: &str, kind: &str) -> Vec<usize> {
    let Some(at) = note.find(&format!("{kind} on strip")) else {
        return Vec::new();
    };
    let rest = &note[at..];
    let rest = &rest[rest.find(' ').unwrap()..];
    let list = rest
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .split([';', ')'])
        .next()
        .unwrap();
    let mut out = Vec::new();
    for part in list.split(", ") {
        match part.split_once('-') {
            Some((a, b)) => out.extend(a.parse::<usize>().unwrap()..=b.parse().unwrap()),
            None => out.push(part.parse().unwrap()),
        }
    }
    out
}

/// T1169: one note per alpha whose solve clamped a lookup, naming exactly
/// the library's clamped strips at that state, by kind; nothing for an
/// alpha without clamps.
#[test]
fn clamp_notes_name_the_library_clamps() {
    let d = scratch("clamps");
    for (name, alphas, arg) in [
        (
            "testcdcl-section",
            &[-2.0, 0.0, 4.0, 30.0][..],
            "--alpha=-2,0,4,30",
        ),
        ("test", &[0.0, 10.0, 20.0][..], "--alpha=0,10,20"),
    ] {
        let (csv, clamps) = library_with_clamps(&d, name, alphas);
        let out = volar(&d, &["polars", &format!("{name}.avl"), arg, "-q"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), csv, "{name}");
        let err = text(&out.stderr);
        let mut lines = err.lines();
        for (a, c) in alphas.iter().zip(&clamps) {
            if c.is_empty() {
                continue;
            }
            let line = lines.next().unwrap_or_else(|| panic!("{name} {a}: {err}"));
            let head = format!(
                "volar polars: warning: run case 1 of {name}.avl at alpha {a}: \
                 section polars read past their tables' edges ("
            );
            assert!(line.starts_with(&head), "{line}");
            let kinds: [(&str, ClampKind); 3] = [
                ("lift coefficient", |k| k.cl),
                ("Reynolds number", |k| k.reynolds),
                ("Mach number", |k| k.mach),
            ];
            for (kind, on) in kinds {
                let want: Vec<usize> = c
                    .iter()
                    .filter(|(_, k)| on(k))
                    .map(|(j, _)| j + 1)
                    .collect();
                assert_eq!(noted(line, kind), want, "{name} {a} {kind}");
            }
        }
        // T1454: a Reynolds number clamp adds the strips' range.
        if clamps.iter().flatten().any(|(_, k)| k.reynolds) {
            assert_eq!(lines.next(), Some(re_note(&csv, name).as_str()), "{err}");
        }
        assert_eq!(lines.next(), None, "{name}: {err}");
    }
    // The cases the page's acceptance names: section clamps only at 30
    // degrees (its first nine strips' cl); more of test.avl's wing and
    // tail strips clamp cl at 20 degrees than at 0.
    let (_, c) = library_with_clamps(&d, "testcdcl-section", &[-2.0, 0.0, 4.0, 30.0]);
    assert!(c[..3].iter().all(Vec::is_empty));
    assert_eq!(
        c[3].iter().map(|&(j, k)| (j, k.cl)).collect::<Vec<_>>(),
        (0..9).map(|j| (j, true)).collect::<Vec<_>>()
    );
    let (_, c) = library_with_clamps(&d, "test", &[0.0, 20.0]);
    let cl = |c: &StripClamps| c.iter().filter(|(_, k)| k.cl).count();
    assert!(cl(&c[0]) < cl(&c[1]) && cl(&c[1]) > 10, "{c:?}");
}

/// T1454's note for run case 1 of `name`: the smallest and largest `re`
/// of the CSV's rows with a `table_cd`, as the CSV writes them, each with
/// its first strip and that strip's tables (T2658).
fn re_note(csv: &str, name: &str) -> String {
    let rows: Vec<Vec<&str>> = csv
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect::<Vec<_>>())
        .filter(|f| !f[7].is_empty())
        .collect();
    let re = |f: &Vec<&str>| f[1].parse::<f64>().unwrap();
    let lo = rows.iter().min_by(|a, b| re(a).total_cmp(&re(b))).unwrap()[1];
    let hi = rows.iter().max_by(|a, b| re(a).total_cmp(&re(b))).unwrap()[1];
    let first = |end: &str| rows.iter().find(|f| f[1] == end).unwrap()[0];
    // Strips 1-24 are the wing's and its image's, 25-36 the tail's.
    let at = |end: &str| {
        let strip = first(end);
        let surface = match strip.parse::<usize>().unwrap() {
            1..=24 => "Wing",
            25..=36 => "H-stab",
            other => panic!("strip {other} has no table"),
        };
        format!("strip {strip}, {surface} sections 1 and 2")
    };
    let (low, high) = (at(lo), at(hi));
    format!(
        "volar polars: note: run case 1 of {name}.avl: re_range: Re {lo} to Re {hi} \
         over the strips with a polar (lowest: {low}; highest: {high})"
    )
}

/// T1454: test.avl clamps Reynolds numbers on strips 1-2 and 13-14 at
/// every alpha, so its CSV run gets the range note last on stderr (the
/// JSON's `re_range` is that range, and `--json` prints no note); the
/// section case clamps only cl and gets none.
#[test]
fn re_range_note_on_reynolds_clamps() {
    let d = scratch("re-note");
    let out = volar(&d, &["polars", "test.avl", "--alpha=0,10,20", "-q"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let err = text(&out.stderr);
    let note = re_note(&text(&out.stdout), "test");
    assert_eq!(err.lines().last(), Some(note.as_str()), "{err}");
    assert_eq!(err.matches("re_range").count(), 1, "{err}");
    assert_eq!(
        note,
        "volar polars: note: run case 1 of test.avl: re_range: Re 872386.4824748174 to \
         Re 2050269.5977858643 over the strips with a polar (lowest: strip 30, H-stab \
         sections 1 and 2; highest: strip 1, Wing sections 1 and 2)"
    );
    let json = volar(
        &d,
        &["polars", "test.avl", "--alpha=0,10,20", "-q", "--json"],
    );
    assert_eq!(json.status.code(), Some(0));
    assert!(!text(&json.stderr).contains("re_range"));
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(
        v["re_range"],
        serde_json::json!([872_386.482_474_817_4, 2_050_269.597_785_864_3])
    );
    let out = volar(&d, &["polars", "testcdcl-section.avl", "--alpha=30", "-q"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!text(&out.stderr).contains("re_range"));
}

/// T1168: `--case all -o DIR` writes `NAME_caseK.csv` per run case, each
/// equal to `--case K`'s output byte for byte (`.json` with `--json`); an
/// existing file is refused without `--force`; several cases need
/// `--output`.
#[test]
fn every_case_into_a_folder() {
    let d = scratch("cases");
    // test.run with a second run case trimmed at alpha 2 instead of 4.
    let one = std::fs::read_to_string(d.join("test.run")).unwrap();
    let two = one.replace("Run case  1:", "Run case  2:").replace(
        " alpha        ->  alpha       =   4.00000",
        " alpha        ->  alpha       =   2.00000",
    );
    assert_ne!(one, two);
    std::fs::write(d.join("two.run"), format!("{one}{two}")).unwrap();
    std::fs::copy(d.join("test.avl"), d.join("two.avl")).unwrap();
    std::fs::copy(d.join("test.polars"), d.join("two.polars")).unwrap();
    let sep = std::path::MAIN_SEPARATOR;
    for (json, ext) in [(false, "csv"), (true, "json")] {
        let mut args = vec!["polars", "two.avl", "--alpha", "0,2", "-q"];
        if json {
            args.push("--json");
        }
        let all = [&args[..], &["--case", "all", "-o", "out"]].concat();
        let out = volar(&d, &all);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            format!("out{sep}two_case1.{ext}\nout{sep}two_case2.{ext}\n")
        );
        let mut files = Vec::new();
        for k in ["1", "2"] {
            let single = volar(&d, &[&args[..], &["--case", k]].concat());
            assert_eq!(single.status.code(), Some(0));
            let file = std::fs::read_to_string(d.join(format!("out/two_case{k}.{ext}"))).unwrap();
            assert_eq!(file, text(&single.stdout), "case {k} {ext}");
            files.push(file);
        }
        assert_ne!(files[0], files[1]);
        // Again: refused without --force, written with it.
        let again = volar(&d, &all);
        assert_eq!(again.status.code(), Some(1));
        assert_eq!(text(&again.stdout), "");
        assert_eq!(
            text(&again.stderr).lines().last(),
            Some(
                format!(
                    "volar polars: can't write out{sep}two_case1.{ext}: it exists; add --force to replace it"
                )
                .as_str()
            )
        );
        let forced = volar(&d, &[&all[..], &["--force"]].concat());
        assert_eq!(forced.status.code(), Some(0));
        assert_eq!(
            std::fs::read_to_string(d.join(format!("out/two_case2.{ext}"))).unwrap(),
            files[1]
        );
    }
    // A list names its cases in order; several cases need --output.
    let out = volar(
        &d,
        &[
            "polars", "two.avl", "--alpha", "0", "-q", "--case", "2,1", "-o", "list",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stdout),
        format!("list{sep}two_case2.csv\nlist{sep}two_case1.csv\n")
    );
    let out = volar(&d, &["polars", "two.avl", "--alpha", "0", "--case", "all"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(
        text(&out.stderr),
        "volar polars: several run cases need --output DIR: each case's polars go into DIR/NAME_case<k>.csv\n"
    );
    let out = volar(
        &d,
        &["polars", "two.avl", "--alpha", "0", "--case", "3", "-q"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "volar polars: two.run has 2 run cases, not 3\n"
    );
}

/// T1170: `--run FILE` reads the run cases from another file: the output
/// equals the one with that file beside the .avl file byte for byte; a
/// missing file is one error line naming it.
#[test]
fn run_file_from_elsewhere() {
    let d = scratch("run");
    std::fs::copy(d.join("test.run"), d.join("elsewhere.run")).unwrap();
    std::fs::copy(d.join("test.avl"), d.join("bare.avl")).unwrap();
    std::fs::copy(d.join("test.polars"), d.join("bare.polars")).unwrap();
    let beside = volar(&d, &["polars", "test.avl", "--alpha", "0,3", "-q"]);
    assert_eq!(beside.status.code(), Some(0));
    for json in [false, true] {
        let mut args = vec![
            "polars",
            "bare.avl",
            "--run",
            "elsewhere.run",
            "--alpha",
            "0,3",
            "-q",
        ];
        let mut want = volar(
            &d,
            &["polars", "test.avl", "--alpha", "0,3", "-q", "--json"],
        )
        .stdout;
        if json {
            args.push("--json");
            // The JSON names the run file read.
            want = text(&want)
                .replace("\"file\":\"test.avl\"", "\"file\":\"bare.avl\"")
                .replace("\"polars\":\"test.polars\"", "\"polars\":\"bare.polars\"")
                .replace("\"run\":\"test.run\"", "\"run\":\"elsewhere.run\"")
                .into_bytes();
        } else {
            want.clone_from(&beside.stdout);
        }
        let out = volar(&d, &args);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), text(&want), "json {json}");
    }
    // Without --run, bare.avl has no run cases beside it.
    let out = volar(&d, &["polars", "bare.avl", "--alpha", "0", "-q"]);
    assert_eq!(out.status.code(), Some(1));
    let out = volar(
        &d,
        &["polars", "bare.avl", "--run", "missing.run", "--alpha", "0"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    let os = std::fs::read(d.join("missing.run")).unwrap_err();
    assert_eq!(
        text(&out.stderr).lines().last(),
        Some(format!("volar polars: can't read missing.run: {os}").as_str())
    );
}

/// T1173: `volar check` with a side file names the strips no section polar
/// covers: exactly the strips whose `table_cd` is blank in `volar
/// polars`; testcdcl-section's polars cover every strip and print no note.
#[test]
fn check_names_the_uncovered_strips() {
    let d = scratch("uncovered");
    // (Its clamp notes go to stderr, T1169.)
    let out = volar(&d, &["polars", "test.avl", "--alpha", "0", "-q"]);
    assert_eq!(out.status.code(), Some(0));
    let csv = text(&out.stdout);
    let mut blank: Vec<usize> = csv
        .lines()
        .skip(1)
        .filter(|l| l.split(',').nth(7) == Some(""))
        .map(|l| l.split(',').next().unwrap().parse().unwrap())
        .collect();
    blank.dedup();
    assert!(!blank.is_empty());
    let out = volar(&d, &["check", "test.avl"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let report = text(&out.stdout);
    let notes: Vec<&str> = report
        .lines()
        .filter(|l| l.starts_with("test.polars: note: "))
        .collect();
    assert_eq!(notes.len(), 1, "{report}");
    let line = notes[0];
    let list = line
        .strip_prefix("test.polars: note: no section polar covers strips ")
        .and_then(|r| {
            r.strip_suffix(
                " (profile drag: 36 strips from section polars, 0 from CDCL lines, 5 without)",
            )
        })
        .unwrap_or_else(|| panic!("{line}"));
    let mut named = Vec::new();
    for part in list.split(", ") {
        match part.split_once('-') {
            Some((a, b)) => named.extend(a.parse::<usize>().unwrap()..=b.parse().unwrap()),
            None => named.push(part.parse().unwrap()),
        }
    }
    assert_eq!(named, blank);
    let out = volar(&d, &["check", "testcdcl-section.avl"]);
    assert_eq!(out.status.code(), Some(0));
    let report = text(&out.stdout);
    assert!(report.contains("testcdcl-section.polars: 2 of 2 sections have a polar"));
    assert!(!report.contains("note: no section polar"), "{report}");
}

/// T2669: the note's three counts, and `--json`'s, on test.avl as it is and
/// with a `CDCL` on its fin's sections (whose five strips then keep it), on
/// hershey with its root section alone covered and on testcdcl-section,
/// which has a `CDCL` everywhere and polars over it; they always add up to
/// the strips.
#[test]
fn check_counts_the_profile_drag_sources() {
    let d = scratch("sources");
    let counts = |model: &str, extra: &[&str]| -> (Vec<u64>, String) {
        let out = volar(&d, &[&["check", model, "--json"], extra].concat());
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let of = &v["polars"]["profile_drag_strips"];
        let got = ["polar", "cdcl", "none"].map(|k| of[k].as_u64().unwrap());
        assert_eq!(v["summary"]["strips"], got.iter().sum::<u64>(), "{model}");
        let uncovered = v["polars"]["uncovered_strips"].as_array().unwrap().len();
        assert_eq!(uncovered as u64, got[1] + got[2], "{model}");
        let out = volar(&d, &[&["check", model], extra].concat());
        let report = text(&out.stdout);
        let note = report.lines().find(|l| l.contains(": note: no section"));
        let note = note.map_or(String::new(), |l| {
            l.split_once(" (").unwrap().1.trim_end_matches(')').into()
        });
        (got.to_vec(), note)
    };
    assert_eq!(
        counts("test.avl", &[]),
        (
            vec![36, 0, 5],
            "profile drag: 36 strips from section polars, 0 from CDCL lines, 5 without".into()
        )
    );
    let model = std::fs::read_to_string(d.join("test.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut fin = model.clone();
    for line in [
        "0.0     0.     0.0     0.7     0.    0          0\n",
        "0.14    0.     1.0     0.42    0.    0          0\n",
    ] {
        assert_eq!(fin.matches(line).count(), 1, "{line}");
        fin = fin.replace(line, &format!("{line}CDCL\n-1.0 0.02 0.0 0.009 1.0 0.03\n"));
    }
    std::fs::write(d.join("fin.avl"), fin).unwrap();
    assert_eq!(
        counts("fin.avl", &["--polars", "test.polars"]),
        (
            vec![36, 5, 0],
            "profile drag: 36 strips from section polars, 5 from CDCL lines, 0 without".into()
        )
    );
    assert_eq!(counts("testcdcl-section.avl", &[]).1, "");
    // hershey: one surface and its image; only the root section covered.
    std::fs::copy(runs_dir().join("hershey.avl"), d.join("hershey.avl")).unwrap();
    std::fs::write(d.join("root.polars"), "Wing, 1, root.csv\n").unwrap();
    assert_eq!(counts("hershey.avl", &["--polars", "root.polars"]).1, "");
    let _ = std::fs::remove_dir_all(&d);
}

/// T1177: `--strips LIST` keeps those strips' rows, in the order given,
/// byte for byte as the full output has them (CSV and JSON); a strip past
/// the lattice's count is one error line (exit code 1); a malformed list
/// is a usage error (exit code 2).
#[test]
fn strips_pick_rows() {
    let d = scratch("strips");
    let all = volar(&d, &["polars", "test.avl", "--alpha", "0,4", "-q"]);
    assert_eq!(all.status.code(), Some(0));
    let all = text(&all.stdout);
    let rows_of = |j: usize| -> Vec<&str> {
        all.lines()
            .skip(1)
            .filter(|l| l.split(',').next() == Some(&j.to_string()))
            .collect()
    };
    let some = volar(
        &d,
        &[
            "polars", "test.avl", "--alpha", "0,4", "-q", "--strips", "13-14,2",
        ],
    );
    assert_eq!(some.status.code(), Some(0), "{}", text(&some.stderr));
    let mut want = String::from("strip,re,mach,alpha,cl,cd,cm,table_cd,table_cm\n");
    for j in [13, 14, 2] {
        let rows = rows_of(j);
        assert_eq!(rows.len(), 2);
        for r in rows {
            want.push_str(r);
            want.push('\n');
        }
    }
    assert_eq!(text(&some.stdout), want);
    // The JSON holds the same strips, per alpha.
    let json = volar(
        &d,
        &[
            "polars", "test.avl", "--alpha", "0,4", "-q", "--strips", "13-14,2", "--json",
        ],
    );
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    for a in v["alphas"].as_array().unwrap() {
        let strips: Vec<u64> = a["strips"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["strip"].as_u64().unwrap())
            .collect();
        assert_eq!(strips, [13, 14, 2]);
    }
    // Two alphas: two rows per strip.
    let count = all.lines().skip(1).count() / 2;
    let past = (count + 1).to_string();
    let out = volar(
        &d,
        &[
            "polars", "test.avl", "--alpha", "0", "-q", "--strips", &past,
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(
        text(&out.stderr),
        format!("volar polars: test.avl has {count} strips, not {past}\n")
    );
    for bad in ["0", "3-1", "all", "1,,2", "x"] {
        let out = volar(&d, &["polars", "test.avl", "--alpha", "0", "--strips", bad]);
        assert_eq!(out.status.code(), Some(2), "{bad}");
        assert_eq!(text(&out.stdout), "", "{bad}");
    }
}

/// T1178: `--polars FILE` reads that side file instead of NAME.polars:
/// the output equals the one with NAME.polars beside the .avl file byte
/// for byte, the JSON names the file as given; a missing file is one
/// error line naming it.
#[test]
fn side_file_from_elsewhere() {
    let d = scratch("side");
    std::fs::copy(d.join("test.avl"), d.join("bare.avl")).unwrap();
    std::fs::copy(d.join("test.run"), d.join("bare.run")).unwrap();
    std::fs::copy(d.join("test.polars"), d.join("other.polars")).unwrap();
    let args = ["--alpha", "0,3", "-q"];
    let beside = volar(&d, &[&["polars", "test.avl"][..], &args].concat());
    assert_eq!(beside.status.code(), Some(0));
    let given = volar(
        &d,
        &[
            &["polars", "bare.avl", "--polars", "other.polars"][..],
            &args,
        ]
        .concat(),
    );
    assert_eq!(given.status.code(), Some(0), "{}", text(&given.stderr));
    assert_eq!(text(&given.stdout), text(&beside.stdout));
    assert_eq!(
        text(&given.stderr),
        text(&beside.stderr).replace("test.avl", "bare.avl")
    );
    let json = volar(
        &d,
        &[
            &["polars", "bare.avl", "--polars", "other.polars", "--json"][..],
            &args,
        ]
        .concat(),
    );
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(v["polars"], "other.polars");
    let beside_json = volar(&d, &[&["polars", "test.avl", "--json"][..], &args].concat());
    let w: serde_json::Value = serde_json::from_slice(&beside_json.stdout).unwrap();
    assert_eq!(v["alphas"], w["alphas"]);
    // A given file wins over NAME.polars beside the .avl file.
    std::fs::write(d.join("bare.polars"), "# nothing\n").unwrap();
    let again = volar(
        &d,
        &[
            &["polars", "bare.avl", "--polars", "other.polars"][..],
            &args,
        ]
        .concat(),
    );
    assert_eq!(text(&again.stdout), text(&beside.stdout));
    let out = volar(
        &d,
        &[
            "polars",
            "bare.avl",
            "--polars",
            "missing.polars",
            "--alpha",
            "0",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    let os = std::fs::read(d.join("missing.polars")).unwrap_err();
    assert_eq!(
        text(&out.stderr).lines().last(),
        Some(format!("volar polars: can't read missing.polars: {os}").as_str())
    );
}

/// T1179: `--mach M` sweeps at Mach M: testcdcl-section at 0.3 equals the
/// library's CSV for its run file with Mach 0.3 byte for byte, every row's
/// mach is 0.3, and each alpha's note names every strip's Mach number
/// (the tables stop at Mach 0).
#[test]
fn mach_replaces_the_run_cases() {
    let d = scratch("mach");
    let run = std::fs::read_to_string(d.join("testcdcl-section.run")).unwrap();
    let edited = run.replacen(" Mach      =   0.00000", " Mach      =   0.30000", 1);
    assert_ne!(run, edited);
    std::fs::write(d.join("fast.run"), &edited).unwrap();
    std::fs::copy(d.join("testcdcl-section.avl"), d.join("fast.avl")).unwrap();
    std::fs::copy(d.join("testcdcl-section.polars"), d.join("fast.polars")).unwrap();
    let want = library(&d, "fast", &[0.0, 4.0]);
    let out = volar(
        &d,
        &[
            "polars",
            "testcdcl-section.avl",
            "--alpha",
            "0,4",
            "--mach",
            "0.3",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let csv = text(&out.stdout);
    assert_eq!(csv, want);
    assert!(
        csv.lines()
            .skip(1)
            .all(|l| l.split(',').nth(2) == Some("0.3"))
    );
    assert_eq!(
        text(&out.stderr),
        [0, 4]
            .map(|a| format!(
                "volar polars: warning: run case 1 of testcdcl-section.avl at alpha {a}: \
                 section polars read past their tables' edges (Mach number on strips 1-10)\n"
            ))
            .concat()
    );
    // Without --mach the sweep is the run case's (Mach 0).
    let plain = volar(&d, &["polars", "testcdcl-section.avl", "--alpha", "0,4"]);
    assert_ne!(text(&plain.stdout), csv);
}

/// T1202: `--beta DEG` sweeps at that sideslip: testcdcl-section at beta
/// 5 equals the library's CSV at points with that beta byte for byte, and
/// every strip's cl differs from the level sweep's.
#[test]
fn beta_replaces_the_run_cases() {
    let d = scratch("beta");
    let (want, _) = library_at(&d, "testcdcl-section", &[0.0, 4.0], &|p| {
        p.beta = 5f64.to_radians();
    });
    let out = volar(
        &d,
        &[
            "polars",
            "testcdcl-section.avl",
            "--alpha",
            "0,4",
            "--beta",
            "5",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), want);
    // The cl column of strip j at alpha 4.
    let cl = |csv: &str, j: usize| -> f64 {
        csv.lines()
            .skip(1)
            .find(|l| {
                let f: Vec<&str> = l.split(',').collect();
                f[0] == j.to_string() && f[3] == "4"
            })
            .unwrap()
            .split(',')
            .nth(4)
            .unwrap()
            .parse()
            .unwrap()
    };
    let level = ok(&d, &["polars", "testcdcl-section.avl", "--alpha", "0,4"]);
    let yawed = text(&out.stdout);
    // testcdcl-section is a half wing on a symmetry plane: the sideslip
    // changes every strip's cl at alpha 4 (cos beta in the flow).
    for j in 1..=10 {
        assert!((cl(&level, j) - cl(&yawed, j)).abs() > 1e-6, "{j}");
    }
}

/// T1203: `--control NAME=DEG` sets the deflection on every point:
/// test.avl with flap 10 equals the library's CSV at points with that
/// deflection (after the trim) byte for byte; an unknown name is one error
/// line listing the case's controls, exit code 1.
#[test]
fn control_deflection_on_every_point() {
    let d = scratch("control");
    let (want, _) = library_at(&d, "test", &[0.0, 4.0], &|p| p.delcon[0] = 10.0);
    let out = volar(
        &d,
        &[
            "polars",
            "test.avl",
            "--alpha",
            "0,4",
            "--control",
            "flap=10",
            "-q",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), want);
    let plain = volar(&d, &["polars", "test.avl", "--alpha", "0,4", "-q"]);
    assert_ne!(text(&plain.stdout), want);
    for (given, hint) in [("slat=10", ""), ("flpa=10", "; did you mean `flap`?")] {
        let name = given.split_once('=').unwrap().0;
        let out = volar(
            &d,
            &[
                "polars",
                "test.avl",
                "--alpha",
                "0",
                "--control",
                given,
                "-q",
            ],
        );
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(text(&out.stdout), "");
        assert_eq!(
            text(&out.stderr),
            format!(
                "volar polars: --control {given}: test.avl has no control named {name:?} \
             (its controls: flap, aileron, elevator, rudder){hint}\n"
            )
        );
    }
}

/// T1207: `--timing` prints each case's stages on stderr, in the order
/// they run (the trim when the case needs one, else the setup, which a trim
/// leaves to the sweep (T3624); the sweep), then the total; stdout is unchanged byte for byte.
#[test]
fn timing_names_the_stages() {
    let d = scratch("timing");
    for (name, trim) in [("test", true), ("testcdcl-section", false)] {
        let file = format!("{name}.avl");
        let plain = volar(&d, &["polars", &file, "--alpha", "0,4", "-q"]);
        let timed = volar(&d, &["polars", &file, "--alpha", "0,4", "-q", "--timing"]);
        assert_eq!(timed.status.code(), Some(0));
        assert_eq!(text(&timed.stdout), text(&plain.stdout), "{name}");
        let err = text(&timed.stderr);
        let stages: Vec<&str> = err
            .lines()
            .filter_map(|l| l.strip_prefix("volar polars: case 1: "))
            .map(|l| {
                let (stage, ms) = l.rsplit_once(' ').unwrap();
                assert_eq!(ms, "ms", "{l}");
                let (stage, value) = stage.rsplit_once(' ').unwrap();
                assert!(value.parse::<f64>().unwrap() >= 0.0, "{l}");
                stage
            })
            .collect();
        let first = match trim {
            true => "trim (EXEC: setup and Newton steps)",
            false => "setup (AIC, LU, unit solutions, velocity matrices)",
        };
        let want = [
            first,
            "sweep (the polar solves of every alpha, the strips' polars)",
            "total",
        ];
        assert_eq!(stages, want, "{name}");
    }
    // A second case at the first one's Mach number and reference point.
    for (name, own) in [
        (
            "test",
            "trim (EXEC: Newton steps on an earlier run case's setup)",
        ),
        ("testcdcl-section", "setup (an earlier run case's)"),
    ] {
        let run = std::fs::read_to_string(d.join(format!("{name}.run"))).unwrap();
        let two = format!("{run}\n{}", run.replace("Run case  1:", "Run case  2:"));
        std::fs::write(d.join(format!("{name}.run")), two).unwrap();
        let file = format!("{name}.avl");
        let args = [
            "polars",
            &file,
            "--alpha",
            "0,4",
            "-q",
            "--timing",
            "--case=all",
        ];
        let timed = volar(&d, &[&args[..], &["-o", name]].concat());
        let err = text(&timed.stderr);
        assert_eq!(timed.status.code(), Some(0), "{err}");
        let shared: Vec<&str> = (err.lines()).filter(|l| l.contains("an earlier")).collect();
        assert_eq!(shared.len(), 1, "{err}");
        let head = format!("volar polars: case 2: {own} ");
        assert!(shared[0].starts_with(&head), "{}", shared[0]);
        let csv = |k: usize| std::fs::read(d.join(name).join(format!("{name}_case{k}.csv")));
        assert_eq!(csv(1).unwrap(), csv(2).unwrap());
    }
}
