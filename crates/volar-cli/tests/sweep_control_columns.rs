//! T3300: the `Cnd(rudder)` columns of a sweep file, a derivative by a
//! control's deflection.
//!
//! - b737 (five controls) over its fin's height and alpha, and bd, trimmed:
//!   each of the six by every control is `volar derivs --json`'s of the edited
//!   file at that point, to 1e-12 of the airplane's numbers;
//! - the elevator's power is what a deflection does: `Cm` at two deflections
//!   a hundredth of a degree apart;
//! - the columns stand in the file's order with those about one surface;
//! - a name that is not there is refused on its line, in a model without
//!   controls too.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_io::sweep::CONTROL_DERIVATIVES;
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str], code: i32) -> (String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {err}");
    (String::from_utf8(out.stdout).unwrap(), err)
}

/// The sample `name`'s files in a folder of their own.
fn sample(tag: &str, name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-control-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let file = p.file_name().unwrap().to_str().unwrap().to_string();
        if file.starts_with(name) || file.ends_with(".dat") {
            std::fs::copy(&p, d.join(file)).unwrap();
        }
    }
    d
}

type Row = std::collections::HashMap<String, String>;

/// The header and the rows of the sweep of `model` with these parameters and columns.
fn sweep(
    dir: &Path,
    model: &str,
    parameters: &[(&str, &str)],
    columns: &str,
) -> (String, Vec<Row>) {
    let mut text = format!("[sweep]\nmodel = \"{model}\"\n\n");
    for (path, values) in parameters {
        text += &format!("[[parameter]]\npath = \"{path}\"\nvalues = {values}\n\n");
    }
    text += &format!("[output]\ncolumns = [{columns}]\n");
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let csv = volar(dir, &["sweep", "s.toml"], 0).0;
    let mut lines = csv.lines().map(|l| l.split(',').map(str::to_string));
    let head: Vec<String> = lines.next().unwrap().collect();
    let rows: Vec<Row> = lines
        .map(|l| head.iter().cloned().zip(l).collect())
        .collect();
    assert!(rows.iter().all(|r| r["error"].is_empty()));
    (head.join(","), rows)
}

/// Every derivative by every control, as the `columns` value.
fn columns(controls: &[&str]) -> String {
    let all = (controls.iter()).flat_map(|n| CONTROL_DERIVATIVES.map(|d| format!("\"{d}({n})\"")));
    all.collect::<Vec<_>>().join(", ")
}

/// Checks a row against `volar derivs --json` of `model` at its state.
fn check(dir: &Path, model: &str, row: &Row, controls: &[&str]) {
    let mut args = vec![format!("--alpha={}", row["alpha"])];
    for (name, x) in row {
        match name.strip_prefix("trim(").and_then(|n| n.strip_suffix(')')) {
            None | Some("alpha") => {}
            Some("beta") => args.push(format!("--beta={x}")),
            Some(control) => args.push(format!("--control={control}={x}")),
        }
    }
    let mut all = vec!["derivs", model, "--json", "-q"];
    all.extend(args.iter().map(String::as_str));
    let v: Value = serde_json::from_str(&volar(dir, &all, 0).0).unwrap();
    let listed = v["cases"][0]["controls"].as_array().unwrap();
    let names: Vec<&str> = listed.iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, controls);
    for control in listed {
        let name = control["name"].as_str().unwrap();
        for d in CONTROL_DERIVATIVES {
            let cell: f64 = row[&format!("{d}({name})")].parse().unwrap();
            let want = control[&d[..2]].as_f64().unwrap();
            assert!(
                (cell - want).abs() <= 1e-12 * want.abs().max(1e-3),
                "{model} {d}({name}): {cell} {want}"
            );
        }
    }
    // A control does what its name says.
    let cell = |c: &str| row[c].parse::<f64>().unwrap().abs();
    assert!(cell("Cmd(elevator)") > 1e-3 && cell("Cnd(rudder)") > 1e-4);
    assert!(!controls.contains(&"aileron") || cell("Cld(aileron)") > 1e-4);
}

#[test]
fn every_control_is_the_listings_on_b737_with_a_taller_fin() {
    let d = sample("b737", "b737");
    let controls = ["slat", "flap", "aileron", "elevator", "rudder"];
    let parameters = [("Fin.scale_z", "[1, 1.3]"), ("alpha", "[-1, 3]")];
    let (_, rows) = sweep(&d, "b737.avl", &parameters, &columns(&controls));
    let text = std::fs::read_to_string(d.join("b737.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let (before, fin) = text.split_once("\nFin").unwrap();
    let old = "SCALE\n1.0   1.0  1.0\n";
    let fin = fin.replacen(old, "SCALE\n1.0   1.0  1.3\n", 1);
    std::fs::write(d.join("taller.avl"), format!("{before}\nFin{fin}")).unwrap();
    for ext in ["mass", "run"] {
        let to = d.join(format!("taller.{ext}"));
        std::fs::copy(d.join(format!("b737.{ext}")), to).unwrap();
    }
    for (row, model) in rows
        .iter()
        .zip(["b737.avl", "b737.avl", "taller.avl", "taller.avl"])
    {
        check(&d, model, row, &controls);
    }
    assert_eq!(rows.len(), 4);
    // A taller fin has more rudder.
    let rudder = |k: usize| rows[k]["Cnd(rudder)"].parse::<f64>().unwrap();
    assert!(rudder(2) > 1.2 * rudder(0), "{} {}", rudder(0), rudder(2));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_elevators_power_is_what_it_does() {
    let d = sample("bd", "bd");
    let controls = ["elevator", "rudder"];
    let all = columns(&controls);
    let (_, rows) = sweep(&d, "bd.avl", &[("alpha", "[0, 4]")], &all);
    for row in &rows {
        check(&d, "bd.avl", row, &controls);
    }
    let (_, rows) = sweep(
        &d,
        "bd.avl",
        &[("alpha", "[2]"), ("elevator", "[0.99, 1, 1.01]")],
        "\"CL\", \"Cm\", \"CLd(elevator)\", \"Cmd(elevator)\"",
    );
    let cell = |k: usize, c: &str| rows[k][c].parse::<f64>().unwrap();
    for c in ["CL", "Cm"] {
        let slope = (cell(2, c) - cell(0, c)) / 0.02;
        let own = cell(1, &format!("{c}d(elevator)"));
        assert!((slope - own).abs() < 1e-8, "{c}: {slope} {own}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_files_order_and_a_name_that_is_not_there() {
    let d = sample("order", "bd");
    let wanted = "\"Cnd(rudder)\", \"downwash(WING)\", \"Cma(WING)\", \"CLd(elevator)\", \"CL\"";
    let (head, _) = sweep(&d, "bd.avl", &[("alpha", "[1]")], wanted);
    let end = ",Cnd(rudder),downwash(WING),Cma(WING),CLd(elevator),error";
    assert!(
        head.starts_with("alpha,CL,") && head.ends_with(end),
        "{head}"
    );

    std::fs::write(
        d.join("plain.avl"),
        "plain\n0\n0 0 0\n8 1 8\n0.25 0 0\nSURFACE\nWing\n4 1.0 6 1.0\nYDUPLICATE\n0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n",
    )
    .unwrap();
    for (model, column, why) in [
        (
            "bd.avl",
            "Cnd(ruder)",
            "no control is named `ruder` (the model has elevator, rudder); did you mean \
             `rudder`?",
        ),
        (
            "bd.avl",
            "Cnd(WING)",
            "no control is named `WING` (the model has elevator, rudder)",
        ),
        (
            "plain.avl",
            "Cnd(rudder)",
            "no control is named `rudder` (the model has none)",
        ),
    ] {
        let text = format!(
            "[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [3]\n\n\
             [output]\ncolumns = [\"CL\",\n  \"{column}\"]\n"
        );
        std::fs::write(d.join("s.toml"), text).unwrap();
        for args in [&["sweep", "s.toml"][..], &["check", "s.toml"]] {
            let (_, err) = volar(&d, args, 1);
            let want = format!("volar {}: line 10: column `{column}`: {why}\n", args[0]);
            // `sweep` first says which trim it drops.
            assert_eq!(err.lines().last(), Some(want.trim_end()), "{err}");
            assert!(err.lines().count() <= 2, "{err}");
        }
    }
    // Not of the kind: no number, no coefficient of that name.
    for column in ["Cnd", "Cnd01", "Ced(rudder)", "Cnd()"] {
        let text = format!(
            "[sweep]\nmodel = \"bd.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [3]\n\n\
             [output]\ncolumns = [\"{column}\"]\n"
        );
        std::fs::write(d.join("s.toml"), text).unwrap();
        let (_, err) = volar(&d, &["sweep", "s.toml"], 1);
        let start = format!("volar sweep: line 9: [output] column `{column}` is none of CL, ");
        let err = err.lines().last().unwrap();
        assert!(err.starts_with(&start), "{err}");
        assert!(
            err.contains(
                ", CLd(CONTROL) to Cnd(CONTROL), per_g(CONTROL), margin(CX_u) to margin(Cn_r) and the mode columns "
            ),
            "{err}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}
