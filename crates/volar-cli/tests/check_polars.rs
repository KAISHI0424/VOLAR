//! T1102: `volar check --polars FILE` checks a section-polar side file
//! against the `.avl` file, as `volar solve --polars` reads it.
//!
//! - testcdcl-section with `tests/data/polars`: the plain report, then
//!   `section.polars: 2 of 2 sections have a polar (2 polar tables)`
//!   (exit code 0); a side file naming one section counts 1 of 2.
//! - Each `SideFileError` kind is one exact diagnostic line
//!   `FILE:LINE: error: ...` (exit code 1), after the plain report.
//! - An unreadable side file: `volar check: can't read ...` on stderr
//!   (exit code 1).
//! - `--solve --polars` solves the run case with the polars; `--polars`
//!   with `--json` gives a `polars` object (T1161).
//! - T1181: b737 with one cambered polar (cm -0.05 at cl 0) on every
//!   section warns exactly three times, for Fin, Fuselage V Bottom and
//!   Fuselage V Top (exit code 0), and the JSON's
//!   `symmetry_plane_warnings` holds the same three; with a symmetric
//!   polar on those surfaces, as docs/polars.md's example has it, there
//!   is no warning and the list is empty.
//! - T1509: `volar solve --polars cambered.polars` prints the same three
//!   warnings on stderr (prefixed `volar solve: warning: `) once, also with
//!   `--case all`; the example file and `-q` give none, and stdout is the
//!   same byte for byte.
//! - T1510: `volar trim` and `volar modes` with `--polars` print the same
//!   lines (prefixed with their own command); the example file and `-q`
//!   give none, and stdout is the same byte for byte.
//! - T1511: so do `volar derivs`, `volar run`, `volar response` and `volar
//!   locus`; T1512: `volar hinge`, `volar shear`, `volar loads` and `volar
//!   grid`. T1513: `volar loads -q` (new) leaves them out too.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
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

/// A folder with testcdcl-section.avl, tests/data/polars' run file
/// (as testcdcl-section.run), side file and CSVs.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-check-polars-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::copy(
        runs_dir().join("testcdcl-section.avl"),
        d.join("testcdcl-section.avl"),
    )
    .unwrap();
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("section.run"), d.join("testcdcl-section.run")).unwrap();
    for f in ["section.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

/// `volar check` with `args` in `dir`: exit code and stdout, nothing on
/// stderr.
fn check(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = volar(dir, args);
    assert_eq!(text(&out.stderr), "", "{args:?}");
    (out.status.code(), text(&out.stdout))
}

#[test]
fn a_valid_side_file_is_counted() {
    let d = scratch("valid");
    let (code, plain) = check(&d, &["check", "testcdcl-section.avl"]);
    assert_eq!(code, Some(0));
    assert!(
        plain.ends_with("testcdcl-section.run: 1 run case, 0 warnings\n"),
        "{plain}"
    );
    let (code, with) = check(
        &d,
        &[
            "check",
            "testcdcl-section.avl",
            "--polars",
            "section.polars",
        ],
    );
    assert_eq!(code, Some(0));
    assert_eq!(
        with,
        plain.clone() + "section.polars: 2 of 2 sections have a polar (2 polar tables)\n" + SUMMARY
    );
    // T1438: with the `swept` line, one line says so after the count.
    let side = std::fs::read_to_string(d.join("section.polars")).unwrap();
    std::fs::write(d.join("swept.polars"), format!("swept\n{side}")).unwrap();
    let (code, swept) = check(
        &d,
        &["check", "testcdcl-section.avl", "--polars", "swept.polars"],
    );
    assert_eq!(code, Some(0));
    assert_eq!(
        swept,
        plain.clone()
            + "swept.polars: 2 of 2 sections have a polar (2 polar tables)\n"
            + "swept.polars: simple sweep theory on (swept)\n"
            + SUMMARY
    );
    std::fs::write(d.join("one.polars"), "# the root only\nWING, 1, root.csv\n").unwrap();
    let (code, one) = check(
        &d,
        &["check", "testcdcl-section.avl", "--polars", "one.polars"],
    );
    assert_eq!(code, Some(0));
    assert!(
        one.ends_with(
            "\none.polars: 1 of 2 sections have a polar (1 polar table)\n\
             WING  section 1: table 1, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.300 to 0.900\n\
             WING  section 2: none\n"
        ),
        "{one}"
    );
}

/// T1132: tests/data/polars' side file at a glance
/// (`polar_summary_text`).
const SUMMARY: &str = "\
WING  section 1: table 1, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.300 to 0.900
WING  section 2: table 2, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.280 to 0.850
";

/// T1132: a side file NAME.polars beside the .avl file is checked without
/// `--polars`, as the flag would check it; `--polars` names another.
#[test]
fn a_side_file_beside_the_avl_file() {
    let d = scratch("beside");
    let (_, plain) = check(&d, &["check", "testcdcl-section.avl"]);
    std::fs::copy(d.join("section.polars"), d.join("testcdcl-section.polars")).unwrap();
    let (code, beside) = check(&d, &["check", "testcdcl-section.avl"]);
    assert_eq!(code, Some(0));
    assert_eq!(
        beside,
        plain.clone()
            + "testcdcl-section.polars: 2 of 2 sections have a polar (2 polar tables)\n"
            + SUMMARY
    );
    std::fs::write(d.join("one.polars"), "WING, 2, tip.csv\n").unwrap();
    let (_, other) = check(
        &d,
        &["check", "testcdcl-section.avl", "--polars", "one.polars"],
    );
    assert!(
        other.ends_with("one.polars: 1 of 2 sections have a polar (1 polar table)\n\
             WING  section 1: none\n\
             WING  section 2: table 1, Re 5.000e5 to 2.000e6, Mach 0.00 to 0.00, cl -0.280 to 0.850\n"),
        "{other}"
    );
    assert!(!other.contains("testcdcl-section.polars"), "{other}");
}

#[test]
fn each_error_is_one_exact_diagnostic() {
    let d = scratch("errors");
    let (_, plain) = check(&d, &["check", "testcdcl-section.avl"]);
    let missing = std::fs::read_to_string(d.join("nofile.csv"))
        .unwrap_err()
        .to_string();
    std::fs::write(d.join("bad.csv"), "re,mach,alpha,cl,cd\n").unwrap();
    let bad_csv = volar_io::polar::read_polar_csv("re,mach,alpha,cl,cd\n")
        .unwrap_err()
        .to_string();
    for (side, want) in [
        (
            "WING, 1\n",
            "1: error: expected `surface, section, polar file`".to_string(),
        ),
        (
            "# ok\nWING, 1, root.csv\nTAIL, 1, tip.csv\n",
            "3: error: no surface is named TAIL".to_string(),
        ),
        (
            "WING, 3, root.csv\n",
            "1: error: section 3 is not a number from 1 to 2".to_string(),
        ),
        (
            "WING, 1, root.csv\nWING, 1, tip.csv\n",
            "2: error: this section already has a polar (line 1)".to_string(),
        ),
        (
            "WING, 2, nofile.csv\n",
            format!("1: error: nofile.csv: {missing}"),
        ),
        (
            "WING, 2, bad.csv\n",
            format!("1: error: bad.csv: {bad_csv}"),
        ),
    ] {
        std::fs::write(d.join("side.polars"), side).unwrap();
        let (code, out) = check(
            &d,
            &["check", "testcdcl-section.avl", "--polars", "side.polars"],
        );
        assert_eq!(code, Some(1), "{side:?}");
        assert_eq!(out, format!("{plain}side.polars:{want}\n"), "{side:?}");
    }
}

/// T3068: every refused line of a side file has its diagnostic, in the text
/// and in the JSON; `error` is the first of `errors`. The solving commands
/// still stop at the first.
#[test]
fn every_refused_line_is_told() {
    let d = scratch("all-lines");
    let (_, plain) = check(&d, &["check", "testcdcl-section.avl"]);
    let side = "TAIL, 1, root.csv\nWING, 1, root.csv\n# WING, 9, x\nWING, 9, tip.csv\n\nWING, 1, tip.csv\nWING\n";
    std::fs::write(d.join("side.polars"), side).unwrap();
    let args = ["check", "testcdcl-section.avl", "--polars", "side.polars"];
    let (code, out) = check(&d, &args);
    assert_eq!(code, Some(1));
    let want = [
        (1, "no surface is named TAIL"),
        (4, "section 9 is not a number from 1 to 2"),
        (6, "this section already has a polar (line 2)"),
        (7, "expected `surface, section, polar file`"),
    ];
    let lines = want.map(|(line, why)| format!("side.polars:{line}: error: {why}\n"));
    assert_eq!(out, plain + &lines.concat());
    let (code, out) = check(&d, &[&args[..], &["--json"]].concat());
    assert_eq!(code, Some(1));
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    let errors = want.map(|(line, why)| serde_json::json!({"line": line, "message": why}));
    assert_eq!(
        json["polars"],
        serde_json::json!({"file": "side.polars", "error": errors[0], "errors": errors})
    );
    let solve = ["solve", "testcdcl-section.avl", "--polars", "side.polars"];
    let solved = volar(&d, &solve);
    assert_eq!(solved.status.code(), Some(1));
    let said = text(&solved.stderr);
    assert!(said.contains("no surface is named TAIL"), "{said}");
    assert!(!said.contains("section 9"), "{said}");
}

#[test]
fn unreadable_side_file_and_refusals() {
    let d = scratch("unreadable");
    let (_, plain) = check(&d, &["check", "testcdcl-section.avl"]);
    let out = volar(
        &d,
        &["check", "testcdcl-section.avl", "--polars", "none.polars"],
    );
    assert_eq!(out.status.code(), Some(1));
    let missing = std::fs::read_to_string(d.join("none.polars"))
        .unwrap_err()
        .to_string();
    assert_eq!(
        text(&out.stderr),
        format!("volar check: can't read none.polars: {missing}\n")
    );
    assert_eq!(text(&out.stdout), plain);
}

/// T1161: with `--json`, the `polars` object holds the text line's counts
/// or its stop; the rest of the JSON is the plain one.
#[test]
fn json_holds_the_side_file() {
    let d = scratch("json");
    let json = |args: &[&str]| -> (Option<i32>, serde_json::Value) {
        let out = volar(&d, args);
        assert_eq!(text(&out.stderr), "", "{args:?}");
        (
            out.status.code(),
            serde_json::from_slice(&out.stdout).unwrap(),
        )
    };
    let (code, plain) = json(&["check", "testcdcl-section.avl", "--json"]);
    assert_eq!(code, Some(0));
    assert!(plain.get("polars").is_none());
    let (code, mut v) = json(&[
        "check",
        "testcdcl-section.avl",
        "--json",
        "--polars",
        "section.polars",
    ]);
    assert_eq!(code, Some(0));
    let p = v.as_object_mut().unwrap().remove("polars").unwrap();
    assert_eq!(v, plain);
    assert_eq!(
        p,
        serde_json::json!({
            "file": "section.polars",
            "sections_with_polar": 2,
            "sections": 2,
            "tables": 2,
            // T1132: the summary, as serde writes the library's.
            "summary": [
                {"surface": "WING", "section": 1, "table": 0, "reynolds": [5e5, 2e6],
                 "mach": [0.0, 0.0], "cl": [-0.3, 0.9]},
                {"surface": "WING", "section": 2, "table": 1, "reynolds": [5e5, 2e6],
                 "mach": [0.0, 0.0], "cl": [-0.28, 0.85]},
            ],
            // T1176: every strip has a section polar.
            "uncovered_strips": [],
            "profile_drag_strips": {"polar": 10, "cdcl": 0, "none": 0},
            // T1437: no `swept` line.
            "swept": false,
            // T1181: a planar wing off the plane of symmetry.
            "symmetry_plane_warnings": [],
        })
    );
    // T1437: with the `swept` line, `swept` is true and nothing else
    // changes.
    let side = std::fs::read_to_string(d.join("section.polars")).unwrap();
    std::fs::write(d.join("swept.polars"), format!("swept\n{side}")).unwrap();
    let (code, mut s) = json(&[
        "check",
        "testcdcl-section.avl",
        "--json",
        "--polars",
        "swept.polars",
    ]);
    assert_eq!(code, Some(0));
    let mut q = s.as_object_mut().unwrap().remove("polars").unwrap();
    assert_eq!(s, plain);
    assert_eq!(q["swept"], serde_json::json!(true));
    q["swept"] = serde_json::json!(false);
    q["file"] = serde_json::json!("section.polars");
    assert_eq!(q, p);
    std::fs::write(
        d.join("bad.polars"),
        "WING, 1, root.csv\nTAIL, 1, tip.csv\n",
    )
    .unwrap();
    let (code, v) = json(&[
        "check",
        "testcdcl-section.avl",
        "--json",
        "--polars",
        "bad.polars",
    ]);
    assert_eq!(code, Some(1));
    assert_eq!(
        v["polars"],
        serde_json::json!({
            "file": "bad.polars",
            "error": {"line": 2, "message": "no surface is named TAIL"},
            // T3068: every refused line.
            "errors": [{"line": 2, "message": "no surface is named TAIL"}],
        })
    );
    let (code, v) = json(&[
        "check",
        "testcdcl-section.avl",
        "--json",
        "--polars",
        "none.polars",
    ]);
    assert_eq!(code, Some(1));
    assert_eq!(v["polars"]["error"]["line"], serde_json::Value::Null);
    let missing = std::fs::read_to_string(d.join("none.polars"))
        .unwrap_err()
        .to_string();
    assert_eq!(
        v["polars"]["error"]["message"],
        format!("can't read none.polars: {missing}")
    );
}

#[test]
fn solve_with_the_polars() {
    let d = scratch("solve");
    let (code, out) = check(
        &d,
        &[
            "check",
            "testcdcl-section.avl",
            "--polars",
            "section.polars",
            "--solve",
        ],
    );
    assert_eq!(code, Some(0));
    assert!(
        out.ends_with(&format!(
            "section.polars: 2 of 2 sections have a polar (2 polar tables)\n{SUMMARY}\
                 testcdcl-section.avl: solved 1 run case, 0 failed, 0 warnings\n"
        )),
        "{out}"
    );
    // A side file whose run case can't give Reynolds numbers fails the
    // solve (the run file's density is not an ISA one).
    let run = std::fs::read_to_string(d.join("testcdcl-section.run")).unwrap();
    std::fs::write(
        d.join("testcdcl-section.run"),
        run.replace(" density   =   1.22500 ", " density   =   9.00000 "),
    )
    .unwrap();
    let out = volar(
        &d,
        &[
            "check",
            "testcdcl-section.avl",
            "--polars",
            "section.polars",
            "--solve",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stdout).contains("--polars needs an ISA density"),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

/// T1440, T1456, T1458: a side file with the `swept` line given with `--polars`
/// is solved with simple sweep theory (Kaishi's choice, 2026-12-20), so
/// `volar solve` and `volar check --solve` print no note about the line, and
/// a plain side file solves as before.
#[test]
fn swept_line_gets_no_note() {
    let d = scratch("swept-ignored");
    let side = std::fs::read_to_string(d.join("section.polars")).unwrap();
    std::fs::write(d.join("swept.polars"), format!("swept\n{side}")).unwrap();
    let noted = |out: &Output| text(&out.stderr).contains("swept line");
    let solve = |side: &str| {
        volar(
            &d,
            &["solve", "testcdcl-section.avl", "--polars", side, "-q"],
        )
    };
    let (plain, swept) = (solve("section.polars"), solve("swept.polars"));
    assert_eq!(plain.status.code(), Some(0));
    assert_eq!(swept.status.code(), Some(0));
    assert!(!noted(&plain) && !noted(&swept));
    let checked = volar(
        &d,
        &[
            "check",
            "testcdcl-section.avl",
            "--polars",
            "swept.polars",
            "--solve",
        ],
    );
    assert_eq!(checked.status.code(), Some(0));
    assert!(!noted(&checked));
    // T1458: the summary line names the sweep; a plain file's does not.
    assert!(
        text(&checked.stdout).ends_with(
            "testcdcl-section.avl: solved 1 run case, with simple sweep theory, 0 failed, 0 warnings\n"
        ),
        "{}",
        text(&checked.stdout)
    );
    let plain_check = volar(
        &d,
        &[
            "check",
            "testcdcl-section.avl",
            "--polars",
            "section.polars",
            "--solve",
        ],
    );
    assert!(
        text(&plain_check.stdout)
            .ends_with("testcdcl-section.avl: solved 1 run case, 0 failed, 0 warnings\n")
    );
    std::fs::remove_dir_all(d).unwrap();
}

/// T1181: b737's files in a fresh folder with cambered.csv, symmetric.csv,
/// cambered.polars (the cambered table on every section) and
/// example.polars (the symmetric one on the surfaces in the plane of
/// symmetry, as docs/polars.md's worked example).
fn b737_side_files(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-check-polars-b737-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        if n.starts_with("b737") || n == "a1.dat" {
            std::fs::copy(&p, d.join(&n)).unwrap();
        }
    }
    // The polars and the surfaces decide the warnings, not the vortices: two
    // along each chord solve in a tenth of the time (T2725).
    let text = std::fs::read_to_string(d.join("b737.avl")).unwrap();
    let coarse = volar_testdata::with_chordwise(&text, 2);
    std::fs::write(d.join("b737.avl"), coarse).unwrap();
    std::fs::write(
        d.join("cambered.csv"),
        "re,mach,alpha,cl,cd,cm\n1e6,0,-8,-0.6,0.0105,-0.045\n\
         1e6,0,0,0.25,0.0062,-0.05\n1e6,0,8,1.1,0.0105,-0.054\n",
    )
    .unwrap();
    std::fs::write(
        d.join("symmetric.csv"),
        "re,mach,alpha,cl,cd,cm\n1e6,0,-8,-0.8,0.0105,0\n1e6,0,0,0,0.0062,0\n\
         1e6,0,8,0.8,0.0105,0\n",
    )
    .unwrap();
    let case = volar_io::case::load(&d.join("b737.avl")).unwrap();
    let (mut cambered, mut example) = (String::new(), String::new());
    for s in &case.avl.surfaces {
        let name = s.name.trim();
        let fix = IN_PLANE.contains(&name);
        for k in 1..=s.sections.len() {
            cambered.push_str(&format!("{name}, {k}, cambered.csv\n"));
            let t = if fix { "symmetric" } else { "cambered" };
            example.push_str(&format!("{name}, {k}, {t}.csv\n"));
        }
    }
    std::fs::write(d.join("cambered.polars"), cambered).unwrap();
    std::fs::write(d.join("example.polars"), example).unwrap();
    d
}

/// b737's surfaces in the plane of symmetry.
const IN_PLANE: [&str; 3] = ["Fin", "Fuselage V Bottom", "Fuselage V Top"];

#[test]
fn symmetry_plane_warnings_in_text_and_json() {
    let d = b737_side_files("symmetry");
    // cm at cl 0 between the rows at cl -0.6 and 0.25, as the library
    // interpolates it (polar_symmetry_warnings.rs).
    let cm = -0.045 + (0.6 / 0.85) * (-0.05 + 0.045);
    let want: Vec<String> = IN_PLANE
        .iter()
        .map(|s| {
            format!(
                "cambered.polars: warning: surface {s} lies in the plane of symmetry, but polar \
                 table 1 has cm {cm} at cl 0: its section moments roll and yaw the airplane \
                 (give it a symmetric polar)"
            )
        })
        .collect();
    let (code, out) = check(&d, &["check", "b737.avl", "--polars", "cambered.polars"]);
    assert_eq!(code, Some(0), "{out}");
    let found: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with("cambered.polars: warning: "))
        .collect();
    assert_eq!(found, want);
    // The warnings close the side file's report.
    assert!(out.ends_with(&format!("{}\n", want.join("\n"))), "{out}");
    let (code, json) = check(
        &d,
        &["check", "b737.avl", "--polars", "cambered.polars", "--json"],
    );
    assert_eq!(code, Some(0));
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let w = v["polars"]["symmetry_plane_warnings"].as_array().unwrap();
    assert_eq!(w.len(), 3);
    for (x, (s, line)) in w.iter().zip(IN_PLANE.iter().zip(&want)) {
        assert_eq!(x["surface"], *s);
        assert_eq!(x["table"], 1);
        assert_eq!(x["cm"].as_f64(), Some(cm));
        assert_eq!(
            Some(x["message"].as_str().unwrap()),
            line.strip_prefix("cambered.polars: warning: ")
        );
    }
    let (code, out) = check(&d, &["check", "b737.avl", "--polars", "example.polars"]);
    assert_eq!(code, Some(0));
    assert!(!out.contains("example.polars: warning"), "{out}");
    let (_, json) = check(
        &d,
        &["check", "b737.avl", "--polars", "example.polars", "--json"],
    );
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        v["polars"]["symmetry_plane_warnings"],
        serde_json::json!([])
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn solve_names_the_symmetry_plane_warnings() {
    symmetry_plane_warnings_of("solve", "b737.avl", &[], Some(ALL));
}

#[test]
fn trim_and_modes_name_the_symmetry_plane_warnings() {
    symmetry_plane_warnings_of("trim", "b737.avl", &[], Some(ALL));
    symmetry_plane_warnings_of("modes", "b737.avl", &[], Some(ALL));
}

/// T1511: the other commands that read `--polars`.
#[test]
fn derivs_run_response_and_locus_name_the_symmetry_plane_warnings() {
    symmetry_plane_warnings_of("derivs", "b737.avl", &[], Some(ALL));
    // `volar run` runs every case of the run file.
    symmetry_plane_warnings_of("run", "b737.run", &[], Some(&[]));
    let step = ["--control", "elevator", "--step", "1"];
    symmetry_plane_warnings_of("response", "b737.avl", &step, None);
    let elevator = ["--control", "elevator"];
    symmetry_plane_warnings_of("bode", "b737.avl", &elevator, None);
    symmetry_plane_warnings_of("locus", "b737.avl", &["--speed", "200:240:2"], None);
}

/// T1512: and the listings that solve with `--polars`.
#[test]
fn hinge_shear_loads_and_grid_name_the_symmetry_plane_warnings() {
    symmetry_plane_warnings_of("hinge", "b737.avl", &[], Some(ALL));
    symmetry_plane_warnings_of("shear", "b737.avl", &[], Some(ALL));
    symmetry_plane_warnings_of("loads", "b737.avl", &[], None);
    symmetry_plane_warnings_of("grid", "b737.avl", &["--vary", "alpha=0:2:2"], None);
}

/// T3932: every command that solves with `--polars` names a polar file whose
/// drag can't be a section's as `volar check` does, once; not with `-q`, nor
/// any of the worked example's.
#[test]
fn the_commands_name_the_polars_in_doubt() {
    let d = b737_side_files("doubt");
    let percent = "re,mach,alpha,cl,cd,cm\n1e6,0,-8,-0.8,1.05,0\n1e6,0,0,0,0.62,0\n\
                   1e6,0,8,0.8,1.05,0\n";
    std::fs::write(d.join("percent.csv"), percent).unwrap();
    let side = std::fs::read_to_string(d.join("example.polars")).unwrap();
    let fin = side.lines().position(|l| l.starts_with("Fin, 1,")).unwrap();
    let side = side.replace("Fin, 1, symmetric.csv", "Fin, 1, percent.csv");
    let side = side.replace("Fin, 2, symmetric.csv", "Fin, 2, percent.csv");
    std::fs::write(d.join("percent.polars"), side).unwrap();
    let (code, checked) = check(&d, &["check", "b737.avl", "--polars", "percent.polars"]);
    assert_eq!(code, Some(0));
    let told = format!(
        "percent.polars:{}: warning: percent.csv: cd is 0.62 at its least at Re 1000000, Mach 0, \
         a laminar flat plate's 0.00266: is cd in percent? It has to be a coefficient",
        fin + 1
    );
    assert_eq!(checked.matches(&told).count(), 1, "{checked}");
    let want = told.replacen("warning: ", "", 1);
    for (command, file, extra) in [
        ("solve", "b737.avl", &[][..]),
        ("trim", "b737.avl", &[]),
        ("modes", "b737.avl", &[]),
        ("derivs", "b737.avl", &[]),
        ("run", "b737.run", &[]),
        (
            "response",
            "b737.avl",
            &["--control", "elevator", "--step", "1"],
        ),
        ("bode", "b737.avl", &["--control", "elevator"]),
        ("locus", "b737.avl", &["--speed", "200:240:2"]),
        ("hinge", "b737.avl", &[]),
        ("shear", "b737.avl", &[]),
        ("loads", "b737.avl", &[]),
        ("grid", "b737.avl", &["--vary", "alpha=0:2:2"]),
        ("stall", "b737.avl", &["--alpha=0:2:2"]),
    ] {
        let run = |polars: &str, quiet: &[&str]| {
            let out = volar(
                &d,
                &[&[command, file, "--polars", polars][..], extra, quiet].concat(),
            );
            let said = text(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{command}: {said}");
            let lines = said.lines().filter(|l| l.contains("flat plate"));
            lines.map(String::from).collect::<Vec<_>>()
        };
        let line = format!("volar {command}: warning: {want}");
        assert_eq!(run("percent.polars", &[]), [line]);
        assert_eq!(run("percent.polars", &["-q"]), [""; 0], "{command} -q");
        assert_eq!(run("example.polars", &[]), [""; 0], "{command}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// `--case all`.
const ALL: &[&str] = &["--case", "all"];

/// T1509-T1511: `volar COMMAND FILE --polars ... EXTRA` on b737's side
/// files; `all` holds the arguments that solve every run case (`None`
/// for a one-case command).
fn symmetry_plane_warnings_of(command: &str, file: &str, extra: &[&str], all: Option<&[&str]>) {
    let d = b737_side_files(command);
    let warned = |args: &[&str]| -> (Vec<String>, Vec<u8>) {
        let out = volar(&d, args);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        let lines = text(&out.stderr)
            .lines()
            .filter(|l| l.contains("lies in the plane of symmetry"))
            .map(String::from)
            .collect();
        (lines, out.stdout)
    };
    let cm = -0.045 + (0.6 / 0.85) * (-0.05 + 0.045);
    let want: Vec<String> = IN_PLANE
        .iter()
        .map(|s| {
            format!(
                "volar {command}: warning: cambered.polars: surface {s} lies in the plane of \
                 symmetry, but polar table 1 has cm {cm} at cl 0: its section moments roll \
                 and yaw the airplane (give it a symmetric polar)"
            )
        })
        .collect();
    let base = [&[command, file, "--polars", "cambered.polars"][..], extra].concat();
    let (lines, stdout) = warned(&base);
    assert_eq!(lines, want);
    // T1513: `volar loads` has -q too.
    let (quiet, quiet_out) = warned(&[&base[..], &["-q"]].concat());
    assert!(quiet.is_empty(), "{quiet:?}");
    assert_eq!(quiet_out, stdout);
    let (none, _) = warned(&[&[command, file, "--polars", "example.polars"][..], extra].concat());
    assert!(none.is_empty(), "{none:?}");
    // Two run cases (b737.run's, twice): still one set of warnings.
    if let Some(all) = all {
        let run = std::fs::read_to_string(d.join("b737.run")).unwrap();
        assert_eq!(run.matches("Run case  1:").count(), 1);
        let twice = format!("{run}{}", run.replace("Run case  1:", "Run case  2:"));
        std::fs::write(d.join("b737.run"), twice).unwrap();
        let (lines, all_out) = warned(&[&base[..], all].concat());
        assert_eq!(lines, want);
        // Both cases were listed.
        assert!(all_out.len() > stdout.len());
    }
    let _ = std::fs::remove_dir_all(&d);
}
