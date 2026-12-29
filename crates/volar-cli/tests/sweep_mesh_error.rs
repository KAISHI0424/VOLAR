//! T2828: the `CL_mesh_error` and `CDind_mesh_error` columns of a sweep
//! file, how far each point's coefficients are from an endlessly fine
//! mesh's.
//!
//! - a wing over its tip's place and alpha, and bd over the CL its run case
//!   trims alpha to: each number is `volar solve --convergence --json`'s
//!   `error` at that point, bit for bit;
//! - they stand after `past_mcr` and before the mode columns, in the file's
//!   order, one alone too, and leave every other column as it was, byte for
//!   byte;
//! - d81, whose doubled fuselage AVL can't take, fails by name at each point;
//! - `--dry-run`, `--summary` and `--first` read such a file.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_testdata::runs_dir;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-mesh-error-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn volar(dir: &Path, args: &[&str], code: i32) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(code), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// A table's column by name.
fn column(csv: &str, name: &str) -> Vec<String> {
    let mut lines = csv.lines();
    let k = lines
        .next()
        .unwrap()
        .split(',')
        .position(|c| c == name)
        .unwrap_or_else(|| panic!("{name}"));
    lines
        .map(|l| l.split(',').nth(k).unwrap().to_string())
        .collect()
}

/// `volar solve`'s mesh errors of CL and CDind with `args`, as text.
fn solved(dir: &Path, args: &[&str]) -> [f64; 2] {
    let mut all = vec!["solve"];
    all.extend(args);
    all.extend(["--convergence", "--json", "-q"]);
    let v: serde_json::Value = serde_json::from_str(&volar(dir, &all, 0)).unwrap();
    ["CL", "CDind"].map(|k| v["cases"][0]["convergence"][k]["error"].as_f64().unwrap())
}

/// The two columns' numbers, row by row.
fn errors(csv: &str) -> Vec<[f64; 2]> {
    let [a, b] = ["CL_mesh_error", "CDind_mesh_error"].map(|c| column(csv, c));
    a.iter()
        .zip(&b)
        .map(|(a, b)| [a.parse().unwrap(), b.parse().unwrap()])
        .collect()
}

fn wing(xle: f64) -> String {
    format!(
        "Swept wing\n0.3\n0 0 0\n10 1 10\n0.25 0 0\n\
         SURFACE\nWING\n4 1.0 10 1.0\nYDUPLICATE\n0\n\
         SECTION\n0 0 0 1 0\nNACA\n2412\n\
         SECTION\n{xle} 5 0 0.6 -2\nNACA\n2412\n"
    )
}

#[test]
fn every_point_is_volar_solves_estimate() {
    let d = scratch("wing");
    std::fs::write(d.join("w.avl"), wing(0.0)).unwrap();
    std::fs::write(
        d.join("s.toml"),
        "[sweep]\nmodel = \"w.avl\"\nsampling = \"factorial\"\n\n[[parameter]]\n\
         path = \"WING.section2.xle\"\nvalues = [0.0, 1.5, 4.0]\n\n[[parameter]]\npath = \"alpha\"\n\
         values = [-3.0, 0.0, 5.0]\n\n[output]\ncolumns = [\"CL\", \"CL_mesh_error\", \"CDind_mesh_error\"]\n",
    )
    .unwrap();
    let csv = volar(&d, &["sweep", "s.toml"], 0);
    assert_eq!(
        csv.lines().next().unwrap(),
        "WING.section2.xle,alpha,CL,iterations,CL_mesh_error,CDind_mesh_error,error"
    );
    let got = errors(&csv);
    assert_eq!(got.len(), 9);
    for (k, xle) in [0.0, 1.5, 4.0].iter().enumerate() {
        let file = format!("w{k}.avl");
        std::fs::write(d.join(&file), wing(*xle)).unwrap();
        for (j, alpha) in ["-3", "0", "5"].iter().enumerate() {
            let want = solved(&d, &[&file, &format!("--alpha={alpha}")]);
            let got = got[3 * k + j];
            assert_eq!(
                got.map(f64::to_bits),
                want.map(f64::to_bits),
                "{xle} {alpha}: {got:?} {want:?}"
            );
            assert!(got[0] != 0.0 && got[1] != 0.0);
        }
    }
}

fn copy_runs(d: &Path) {
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, d.join(p.file_name().unwrap())).unwrap();
        }
    }
}

#[test]
fn a_trimmed_point_and_the_columns_place() {
    let d = scratch("bd");
    copy_runs(&d);
    let run = |columns: &str| {
        std::fs::write(
            d.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"bd.avl\"\n\n[[parameter]]\npath = \"CL\"\n\
                 values = [0.7, 0.9]\n\n[output]\ncolumns = [{columns}]\ncsv = \"t.csv\"\n"
            ),
        )
        .unwrap();
        volar(&d, &["sweep", "s.toml", "--force"], 0);
        std::fs::read_to_string(d.join("t.csv")).unwrap()
    };
    let without = run("\"CL\", \"past_mcr\", \"roll.re\"");
    // Listed first and the other way round: they keep their place and order.
    let with = run("\"CDind_mesh_error\", \"CL_mesh_error\", \"CL\", \"past_mcr\", \"roll.re\"");
    let head: Vec<&str> = with.lines().next().unwrap().split(',').collect();
    let at = head.iter().position(|c| *c == "past_mcr").unwrap() + 1;
    assert_eq!(
        head[at..],
        ["CDind_mesh_error", "CL_mesh_error", "roll.re", "error"]
    );
    let drop = |csv: &str, n: usize| -> String {
        csv.lines()
            .map(|l| {
                let mut cells: Vec<&str> = l.split(',').collect();
                cells.drain(at..at + n);
                cells.join(",") + "\n"
            })
            .collect()
    };
    assert_eq!(drop(&with, 2), without);
    // Run case 1 of bd.run trims alpha to CL 0.7.
    let want = solved(&d, &["bd.avl", "--case", "1"]);
    let got = errors(&with);
    assert_eq!(got[0].map(f64::to_bits), want.map(f64::to_bits));
    assert!(got[1][0] > got[0][0] && got[0][0] > 0.01, "{got:?}");

    // One alone.
    let one = run("\"CL\", \"past_mcr\", \"CL_mesh_error\", \"roll.re\"");
    assert_eq!(drop(&one, 1), without);
    assert_eq!(
        column(&one, "CL_mesh_error"),
        column(&with, "CL_mesh_error")
    );

    // The other modes of `volar sweep` read the file and its table.
    volar(&d, &["sweep", "s.toml", "--dry-run"], 0);
    let summary = volar(&d, &["sweep", "--summary", "t.csv"], 0);
    assert!(summary.contains("CL_mesh_error"), "{summary}");
    let first = volar(
        &d,
        &[
            "sweep",
            "--summary",
            "t.csv",
            "--first",
            "CL_mesh_error=0.018",
        ],
        0,
    );
    assert_eq!(first.lines().last(), one.lines().nth(2));
}

#[test]
fn a_mesh_that_cant_be_doubled_is_named() {
    let d = scratch("d81");
    copy_runs(&d);
    std::fs::write(
        d.join("s.toml"),
        "[sweep]\nmodel = \"d81.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0.0, 2.0]\n\n\
         [output]\ncolumns = [\"CL\", \"CDind_mesh_error\"]\n",
    )
    .unwrap();
    let csv = volar(&d, &["sweep", "s.toml"], 0);
    let why = "mesh error: surface 'Fuselage': twice its Nchordwise is 64, over AVL's 50";
    assert_eq!(csv.lines().count(), 3);
    for l in csv.lines().skip(1) {
        assert!(l.ends_with(why), "{l}");
    }
    assert!(
        column(&csv, "CDind_mesh_error")
            .iter()
            .all(String::is_empty)
    );
}

/// T3582: the points of a setup get their mesh errors in one pass, more of
/// them than are solved at once here, of several geometries and Mach numbers
/// and with ones that fail between them: each row is the one of a sweep of
/// that point alone, byte for byte.
#[test]
fn every_row_is_its_points_own() {
    let d = scratch("rows");
    copy_runs(&d);
    let run = |name: &str, scale: &[&str], mach: &[&str], cl: &[&str]| -> Vec<String> {
        let file = format!("{name}.toml");
        let value = |path: &str, v: &[&str]| {
            format!(
                "[[parameter]]\npath = \"{path}\"\nvalues = [{}]\n\n",
                v.join(", ")
            )
        };
        std::fs::write(
            d.join(&file),
            format!(
                "[sweep]\nmodel = \"plane.avl\"\nsampling = \"factorial\"\n\n{}{}{}[output]\n\
                 columns = [\"CL\", \"CDind_mesh_error\", \"CL_mesh_error\", \"Cma\"]\n",
                value("WING.scale_x", scale),
                value("Mach", mach),
                value("CL", cl)
            ),
        )
        .unwrap();
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&d)
            .args(["sweep", &file, "-q"])
            .output()
            .unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(
            text.starts_with("WING.scale_x,Mach,target(CL),CL,"),
            "{text}"
        );
        text.lines().skip(1).map(str::to_string).collect()
    };
    let scale = ["0.9", "1.0", "1.1"];
    let mach = ["0.0", "0.4", "1.2"];
    let cl: Vec<String> = (0..20)
        .map(|k| format!("{:.1}", f64::from(k) * 0.1))
        .collect();
    let mut cl: Vec<&str> = cl.iter().map(String::as_str).collect();
    cl.insert(3, "1e9");
    let all = run("all", &scale, &mach, &cl);
    assert_eq!(all.len(), 9 * cl.len());
    let failed = |row: &String| row.ends_with(",\"\"") || !row.ends_with(',');
    // Mach 1.2 has no setup.
    assert!(all.iter().filter(|r| failed(r)).count() >= 3 * cl.len());
    assert!(all.iter().filter(|r| !failed(r)).count() >= 6 * 20);
    for (k, row) in all.iter().enumerate().step_by(5) {
        let (s, rest) = (k / (3 * cl.len()), k % (3 * cl.len()));
        let (m, c) = (rest / cl.len(), rest % cl.len());
        let one = run("one", &scale[s..=s], &mach[m..=m], &cl[c..=c]);
        assert_eq!(one, std::slice::from_ref(row), "{k}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}
