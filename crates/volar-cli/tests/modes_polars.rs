//! T1116: `volar modes --polars FILE` trims each run case with the section
//! polars from a fresh session (as `volar trim --polars`) before building
//! its system.
//!
//! - test.avl with tests/data/polars' test.run and test.polars: the
//!   library's trim (`exec_with_polars` from a fresh session's start, EXEC's
//!   full iterations) gives `volar trim --polars --json`'s elevator bit for
//!   bit, and the eigenvalues of SYSMAT at that state (`sys_inputs`,
//!   `sysmat`, `volar_dyn::eigen::eigenvalues`) equal `volar modes --polars
//!   --json`'s bit for bit (as a set; the command sorts them); they differ
//!   from the plain `volar modes` ones.
//! - `--polars` with `--approximate` or `--rate-terms` is a usage error
//!   (exit 2, nothing on stdout); an unreadable side file is one error
//!   line, exit 1.
//! - T1299: `--table` with `--polars` ends each case's table with a
//!   footer naming the side file and the count of strips clamped at the
//!   trimmed state, equal to the JSON's `clamped` length for every case
//!   (test.run plus a copy at alpha 2, beta 3); the footer is pinned
//!   exactly, and without `--polars` there is none.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::polar::{
    polar_drag, polar_moment, read_side_file, strip_conditions_in_units, strip_weights, unit_scales,
};
use volar_aero::{AxisOptions, Prepared, Session, TRIM_ITERATIONS, TrimOptions, case_constraints};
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

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = volar(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn scratch() -> PathBuf {
    // One folder per call: the tests run in parallel in one process.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let k = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "volar-modes-polars-{}-{k}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

/// Eigenvalues as (re, im) sorted by bits, for comparing as sets.
fn sorted(mut v: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    v
}

fn eigen_json(v: &serde_json::Value) -> Vec<(f64, f64)> {
    sorted(
        v["cases"][0]["eigenvalues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()))
            .collect(),
    )
}

#[test]
fn trimmed_with_polars_then_sysmat() {
    let d = scratch();
    let case = volar_io::case::load(&d.join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &d, false).unwrap();
    let volar_io::case::RunFile::Read { tables, .. } = &case.run else {
        panic!("test.run reads")
    };
    let parval = tables.parval[0];
    let text = std::fs::read_to_string(d.join("test.polars")).unwrap();
    let span = read_side_file(&text, &case.avl, &d).unwrap();
    let scales = unit_scales(None).unwrap();
    let reynolds = strip_conditions_in_units(&mesh, &parval, scales)
        .unwrap()
        .reynolds;
    let weights = strip_weights(&case.avl).unwrap();
    let n = mesh.n_controls;
    let c = case_constraints(&case.run, &case.avl.header, n, 0).unwrap();
    let start = Session::new().start(&c, n);
    let drag = polar_drag(&span, &weights, &reynolds, start.mach);
    let moment = polar_moment(&span, &weights, &reynolds, start.mach);
    let prep = Prepared::new(&case.avl, &mesh, start.mach, c.xyz_ref, c.xyz_ref).unwrap();
    let deldes = vec![0.0; mesh.n_designs];
    let t = volar_aero::exec::exec_with_polars(
        &prep,
        &case.avl,
        &mesh,
        &c.icon,
        &c.conval,
        &start,
        &deldes,
        TRIM_ITERATIONS,
        AxisOptions::default(),
        TrimOptions::default(),
        &drag,
        &moment,
    )
    .unwrap();
    // The same trim as `volar trim --polars`.
    let trim = json(
        &d,
        &[
            "trim",
            "test.avl",
            "--polars",
            "test.polars",
            "--json",
            "-q",
        ],
    );
    let controls = trim["cases"][0]["controls"].as_array().unwrap();
    let elevator = controls.iter().find(|c| c["name"] == "elevator").unwrap();
    assert_eq!(elevator["deflection"].as_f64(), Some(t.point.delcon[2]));
    // SYSMAT at that state.
    let inputs = volar_aero::sys_inputs(&case.avl, &mesh, parval, None, &t.solution);
    let system = volar_dyn::sysmat(&inputs).unwrap();
    let refs = volar_aero::references(&case.avl.header);
    let want = volar_dyn::eigen::eigenvalues(
        &system.a,
        parval[volar_dyn::sysmat::ip::VEE],
        refs.bref,
        1.0,
    )
    .unwrap();
    let want = sorted(want.iter().map(|e| (e.re, e.im)).collect());
    let got = eigen_json(&json(
        &d,
        &[
            "modes",
            "test.avl",
            "--polars",
            "test.polars",
            "--json",
            "-q",
        ],
    ));
    assert_eq!(got, want);
    let plain = eigen_json(&json(&d, &["modes", "test.avl", "--json", "-q"]));
    assert_eq!(plain.len(), got.len());
    assert_ne!(plain, got);
}

#[test]
fn refusals() {
    let d = scratch();
    for extra in ["--approximate", "--rate-terms"] {
        let out = volar(&d, &["modes", "test.avl", "--polars", "test.polars", extra]);
        assert_eq!(out.status.code(), Some(2), "{extra}");
        assert!(out.stdout.is_empty(), "{extra}");
    }
    let out = volar(
        &d,
        &["modes", "test.avl", "--polars", "missing.polars", "-q"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.starts_with("volar modes: can't read missing.polars: ") && err.lines().count() == 1,
        "{err}"
    );
}

/// The Mach numbers of [`table_footer_counts_the_critical_strips`].
const MACHS: [&str; 2] = ["0.52000", "0.54000"];

#[test]
fn table_footer_counts_the_clamped_strips() {
    let d = scratch();
    let one = std::fs::read_to_string(d.join("test.run")).unwrap();
    let two = one
        .replace("Run case  1:", "Run case  2:")
        .replace(
            "alpha        ->  alpha       =   4.00000",
            "alpha        ->  alpha       =   2.00000",
        )
        .replace(
            "beta         ->  beta        =   0.00000",
            "beta         ->  beta        =   3.00000",
        );
    assert_ne!(one, two);
    std::fs::write(d.join("test.run"), one + &two).unwrap();
    let args = [
        "modes",
        "test.avl",
        "--polars",
        "test.polars",
        "--case",
        "all",
    ];
    let v = json(&d, &[&args[..], &["--json"]].concat());
    let counts: Vec<usize> = v["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["clamped"].as_array().unwrap().len())
        .collect();
    assert_eq!(counts.len(), 2);
    assert!(counts.iter().all(|&n| n > 1), "{counts:?}");
    let out = volar(&d, &[&args[..], &["--table"]].concat());
    assert_eq!(out.status.code(), Some(0));
    let table = String::from_utf8(out.stdout).unwrap();
    let footers: Vec<&str> = table
        .lines()
        .filter(|l| l.starts_with("   polars: "))
        .collect();
    let want: Vec<String> = counts
        .iter()
        .map(|n| format!("   polars: test.polars, {n} strips clamped at the trimmed state"))
        .collect();
    assert_eq!(footers, want);
    // Each footer closes its case's table: the next line is blank or the end.
    let lines: Vec<&str> = table.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("   polars: ") {
            assert!(lines.get(i + 1).is_none_or(|n| n.is_empty()), "{table}");
        }
    }
    let plain = volar(&d, &["modes", "test.avl", "--case", "all", "--table"]);
    assert_eq!(plain.status.code(), Some(0));
    assert!(!String::from_utf8(plain.stdout).unwrap().contains("polars"));
    let _ = std::fs::remove_dir_all(&d);
}

/// T1506: with --karman-tsien each footer also counts the strips past
/// Korn's critical Mach at the case's trimmed state, the JSON's
/// `critical_mach_strips`; without it the table is the plain one's, byte
/// for byte. Three cases: Mach 0 (none past), and two whose counts
/// differ.
#[test]
fn table_footer_counts_the_critical_strips() {
    let d = scratch();
    let one = std::fs::read_to_string(d.join("test.run")).unwrap();
    let mach = " Mach      =   0.00000";
    assert_eq!(one.matches(mach).count(), 1);
    let case = |n: usize, m: &str| {
        one.replace("Run case  1:", &format!("Run case  {n}:"))
            .replace(mach, &format!(" Mach      =   {m}"))
    };
    std::fs::write(
        d.join("test.run"),
        case(1, "0.00000") + &case(2, MACHS[0]) + &case(3, MACHS[1]),
    )
    .unwrap();
    let args = [
        "modes",
        "test.avl",
        "--polars",
        "test.polars",
        "--case",
        "all",
    ];
    let kt = [&args[..], &["--karman-tsien"]].concat();
    let v = json(&d, &[&kt[..], &["--json"]].concat());
    let counts = |key: &str| -> Vec<usize> {
        v["cases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c[key].as_array().unwrap().len())
            .collect()
    };
    let (clamped, past) = (counts("clamped"), counts("critical_mach_strips"));
    assert_eq!(past.len(), 3);
    assert!(past[0] == 0 && 0 < past[1] && past[1] < past[2], "{past:?}");
    let text = |args: &[&str]| {
        let out = volar(&d, args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let footers = |table: &str| -> Vec<String> {
        table
            .lines()
            .filter(|l| l.starts_with("   polars: "))
            .map(str::to_string)
            .collect()
    };
    let strips = |n: usize| format!("{n} strip{}", if n == 1 { "" } else { "s" });
    let plain_ending = |n: usize| {
        format!(
            "   polars: test.polars, {} clamped at the trimmed state",
            strips(n)
        )
    };
    let table = text(&[&kt[..], &["--table"]].concat());
    let want: Vec<String> = clamped
        .iter()
        .zip(&past)
        .map(|(&c, &p)| {
            format!(
                "{}, {} past Korn's critical Mach",
                plain_ending(c),
                strips(p)
            )
        })
        .collect();
    assert_eq!(footers(&table), want);
    // Without the rule: no such words.
    let plain = text(&[&args[..], &["--table"]].concat());
    assert!(!plain.contains("critical"), "{plain}");
    assert!(
        footers(&plain)
            .iter()
            .all(|l| l.ends_with(" clamped at the trimmed state")),
        "{plain}"
    );
    // Another kappa moves the counts, in both outputs.
    let v = json(&d, &[&kt[..], &["--kappa", "0.95", "--json"]].concat());
    let table = text(&[&kt[..], &["--kappa", "0.95", "--table"]].concat());
    for (k, l) in footers(&table).iter().enumerate() {
        let n = v["cases"][k]["critical_mach_strips"]
            .as_array()
            .unwrap()
            .len();
        assert!(
            l.ends_with(&format!(", {} past Korn's critical Mach", strips(n))),
            "{l}"
        );
        assert!(n < past[k] || past[k] == 0, "{k}: {n} {past:?}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T2774: polars that add no drag and no moment leave only one difference
/// between `volar modes` with and without `--polars`: the session. On
/// bd2.avl, whose cases move the CG, AVL's bodies keep case 1's reference
/// point; docs/polars.md says how much that is. The sections are flat here:
/// a polar's zero `cm` would take the place of an airfoil's own moment
/// (T3171), a second difference.
#[test]
fn only_the_session_differs_with_polars_of_no_drag() {
    let dir = scratch();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let from = entry.unwrap().path();
        let name = from.file_name().unwrap().to_str().unwrap().to_string();
        if name.starts_with("bd2.") || name.ends_with(".dat") {
            std::fs::copy(&from, dir.join(name)).unwrap();
        }
    }
    let text = |name: &str| {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        volar_io::text::decode(&bytes).text.replace("\r\n", "\n")
    };
    // Flat sections: every AFIL line and the file name after it out.
    let sample = text("bd2.avl");
    let mut avl = String::new();
    let mut lines = sample.lines();
    let mut airfoils = 0;
    while let Some(l) = lines.next() {
        if l.trim().to_ascii_uppercase().starts_with("AFIL") {
            lines.next();
            airfoils += 1;
        } else {
            avl += l;
            avl.push('\n');
        }
    }
    assert!(airfoils > 0);
    std::fs::write(dir.join("bd2.avl"), &avl).unwrap();
    // One table of cd = cm = 0 for every section of every surface.
    let (mut side, mut surface, mut section) = (String::new(), "", 0);
    let mut lines = avl.lines();
    while let Some(l) = lines.next() {
        match l.trim().to_ascii_uppercase().get(..4) {
            Some("SURF") => (surface, section) = (lines.next().unwrap().trim(), 0),
            Some("SECT") => {
                section += 1;
                side += &format!("{surface}, {section}, zero.csv\n");
            }
            _ => {}
        }
    }
    assert_eq!(side.lines().count(), 11);
    std::fs::write(dir.join("zero.polars"), side).unwrap();
    std::fs::write(
        dir.join("zero.csv"),
        "re,mach,alpha,cl,cd,cm\n1e5,0,-50,-9,0,0\n1e5,0,50,9,0,0\n",
    )
    .unwrap();
    // Each case's eigenvalues, and the largest relative difference of two.
    let roots = |args: &[&str]| -> Vec<Vec<(f64, f64)>> {
        let mut all = vec!["modes", "bd2.avl", "--json", "-q"];
        all.extend(args);
        let v = json(&dir, &all);
        let root = |m: &serde_json::Value| {
            let x = |k: &str| m[k].as_f64().unwrap();
            (x("re"), x("im"))
        };
        let cases = v["cases"].as_array().unwrap().iter();
        cases
            .map(|c| {
                c["eigenvalues"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(root)
                    .collect()
            })
            .collect()
    };
    let apart = |a: &[(f64, f64)], b: &[(f64, f64)]| {
        assert_eq!((a.len(), b.len()), (8, 8));
        a.iter()
            .zip(b)
            .map(|(x, y)| (x.0 - y.0).hypot(x.1 - y.1) / x.0.hypot(x.1))
            .fold(0.0, f64::max)
    };
    let session = roots(&["--case", "all"]);
    let polars = roots(&["--case", "all", "--polars", "zero.polars"]);
    assert_eq!((session.len(), polars.len()), (7, 7));
    let d: Vec<f64> = (0..7).map(|k| apart(&session[k], &polars[k])).collect();
    // T3099: `--fresh` is what is left when the session is the only
    // difference.
    let fresh = roots(&["--case", "all", "--fresh"]);
    for k in 0..7 {
        assert!(apart(&fresh[k], &polars[k]) <= 1e-10, "case {}", k + 1);
    }
    // The first case is the session's own (its trim stops a last
    // step of 1e-12 apart); case 7, whose CG is the furthest, has the most.
    assert!(d[0] <= 1e-10, "{d:?}");
    let want = [
        0.0, 6.35e-5, 1.390e-4, 4.985e-4, 4.801e-4, 7.314e-4, 1.5809e-3,
    ];
    for (k, w) in want.iter().enumerate() {
        assert!((d[k] - w).abs() < 1e-7, "case {}: {d:?}", k + 1);
    }
    // Case 7 alone in its run file has a session of its own.
    let run = text("bd2.run");
    let blocks: Vec<&str> = run
        .split(" ---------------------------------------------\n")
        .collect();
    let seven = blocks.iter().find(|b| b.contains("Run case  7:")).unwrap();
    std::fs::write(
        dir.join("seven.run"),
        format!(
            "\n ---------------------------------------------\n{}",
            seven.replace("Run case  7:", "Run case  1:")
        ),
    )
    .unwrap();
    let alone = roots(&["--run", "seven.run"]);
    assert_eq!(alone.len(), 1);
    assert!(apart(&alone[0], &polars[6]) <= 1e-10);
    let page = volar_testdata::doc_text("docs/polars.md");
    let words = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let share = format!("{:.2} %", 100.0 * d[6]);
    assert!(words.contains(&format!(
        "on bd2.avl with flat sections (CG 3.5 in case 1 to 6.5 in case 7) by 0 in case 1 and up to {share} \
         of an eigenvalue in case 7."
    )));
    std::fs::remove_dir_all(dir).unwrap();
}
