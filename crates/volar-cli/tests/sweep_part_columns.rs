//! T3277: the `Cma(Stab)` columns of a sweep file, what one surface or body
//! adds to a derivative.
//!
//! - b737 over its fin's height and alpha, trimmed, and bd, which has a
//!   body: every one of the 30 derivatives of every part is `volar derivs
//!   --by-surface --json`'s at that point, bit for bit (bd to 1e-12: its
//!   trimmed sideslip, some 1e-15 degrees, goes through the command line),
//!   and a derivative's parts add up to its own column;
//! - so is every derivative of the whole airplane (T3280), of which six have
//!   a column of their own since before, with sensitivities, and the others
//!   none;
//! - the columns stand in the file's order with the downwash's, after
//!   `past_mcr`;
//! - a name that is not there, a surface and a body of one name and a
//!   `NOLOAD` surface are refused on their line.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_io::sweep::{MORE_DERIVATIVES, PART_DERIVATIVES};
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
        "volar-sweep-part-{tag}-{}",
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

/// A table by column name, one map per row.
fn rows(csv: &str) -> Vec<std::collections::HashMap<String, String>> {
    let mut lines = csv.lines().map(|l| l.split(',').map(str::to_string));
    let head: Vec<String> = lines.next().unwrap().collect();
    lines
        .map(|l| head.iter().cloned().zip(l).collect())
        .collect()
}

/// The case of `volar derivs --by-surface --json` of `model` at the row's state.
fn by_surface(dir: &Path, model: &str, row: &std::collections::HashMap<String, String>) -> Value {
    let mut args = vec![format!("--alpha={}", row["alpha"])];
    for (name, x) in row {
        match name.strip_prefix("trim(").and_then(|n| n.strip_suffix(')')) {
            None | Some("alpha") => {}
            Some("beta") => args.push(format!("--beta={x}")),
            Some(control) => args.push(format!("--control={control}={x}")),
        }
    }
    let mut all = vec!["derivs", model, "--by-surface", "--json", "-q"];
    all.extend(args.iter().map(String::as_str));
    let v: Value = serde_json::from_str(&volar(dir, &all, 0).0).unwrap();
    v["cases"][0].clone()
}

/// Checks a table with every derivative of every part, whose rows' models
/// are `models`, to `tol` of each value (or of 0.001): how many cells are
/// not 0.
fn check(dir: &Path, csv: &str, names: &[&str], models: &[&str], tol: f64) -> usize {
    let rows = rows(csv);
    assert_eq!(rows.len(), models.len());
    let mut some = 0;
    for (row, model) in rows.iter().zip(models) {
        assert_eq!(row["error"], "");
        let case = by_surface(dir, model, row);
        let parts = case["by_surface"].as_array().unwrap();
        let found: Vec<&str> = parts.iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(found, names);
        for d in PART_DERIVATIVES {
            let mut sum = 0.0;
            for p in parts {
                let name = p["name"].as_str().unwrap();
                let cell: f64 = row[&format!("{d}({name})")].parse().unwrap();
                let want = p["derivatives"][d].as_f64().unwrap();
                assert!(
                    (cell - want).abs() <= tol * want.abs().max(1e-3),
                    "{model} {d}({name}): {cell} {want}"
                );
                some += usize::from(cell != 0.0);
                sum += cell;
            }
            // T3280: the whole airplane's.
            let want = case["derivatives"][d].as_f64().unwrap();
            let whole: f64 = row[d].parse().unwrap();
            assert!(
                (whole - want).abs() <= tol * want.abs().max(1e-3),
                "{model} {d}"
            );
            assert!(
                (sum - whole).abs() <= 1e-12 * whole.abs().max(1.0),
                "{d}: {sum} {whole}"
            );
        }
    }
    some
}

/// The `columns` value with every derivative of `names`.
fn columns(names: &[&str]) -> String {
    let whole = PART_DERIVATIVES.map(|d| format!("\"{d}\""));
    let all = (names.iter()).flat_map(|n| PART_DERIVATIVES.map(|d| format!("\"{d}({n})\"")));
    all.chain(whole).collect::<Vec<_>>().join(", ")
}

#[test]
fn every_part_is_the_listings_on_b737s_fins() {
    let d = sample("b737", "b737");
    let names = [
        "Wing",
        "Stab",
        "Fin",
        "Fuselage H",
        "Fuselage V Bottom",
        "Fuselage V Top",
        "Nacelle",
    ];
    std::fs::write(
        d.join("s.toml"),
        format!(
            "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"Fin.angle\"\nvalues = [0, 2]\n\n\
             [[parameter]]\npath = \"alpha\"\nvalues = [-1, 3]\n\n\
             [output]\ncolumns = [\"past_mcr\", {}, \"downwash(Stab)\"]\n",
            columns(&names)
        ),
    )
    .unwrap();
    let (csv, _) = volar(&d, &["sweep", "s.toml"], 0);
    // The file's order, the downwash with them.
    let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    let at = head.iter().position(|c| *c == "past_mcr").unwrap();
    assert_eq!(head[at + 1], "CLa(Wing)");
    assert_eq!(head[at + 30 * names.len()], "Cnr(Nacelle)");
    let rest = &head[at + 30 * names.len() + 1..];
    assert_eq!(rest[..24], MORE_DERIVATIVES);
    assert_eq!(rest[24..], ["downwash(Stab)", "error"]);

    // The fin turned by its own ANGLE, which b737's file does not give.
    let text = std::fs::read_to_string(d.join("b737.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let (before, fin) = text.split_once("\nFin").unwrap();
    let (own, sections) = fin.split_once("SECTION").unwrap();
    assert!(!own.to_ascii_lowercase().contains("angle"));
    std::fs::write(
        d.join("turned.avl"),
        format!("{before}\nFin{own}ANGLE\n2\nSECTION{sections}"),
    )
    .unwrap();
    for ext in ["mass", "run"] {
        std::fs::copy(
            d.join(format!("b737.{ext}")),
            d.join(format!("turned.{ext}")),
        )
        .unwrap();
    }
    let models = ["b737.avl", "b737.avl", "turned.avl", "turned.avl"];
    let some = check(&d, &csv, &names, &models, 0.0);
    assert!(some > 600, "{some} cells of 840 say something");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_body_has_parts_too() {
    let d = sample("bd", "bd");
    let names = ["WING", "Horizontal tail", "Vertical tail", "Fuse pod"];
    std::fs::write(
        d.join("s.toml"),
        format!(
            "[sweep]\nmodel = \"bd.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 4]\n\n\
             [output]\ncolumns = [{}]\n",
            columns(&names)
        ),
    )
    .unwrap();
    let (csv, _) = volar(&d, &["sweep", "s.toml"], 0);
    let some = check(&d, &csv, &names, &["bd.avl", "bd.avl"], 1e-12);
    assert!(some > 150, "{some} cells of 240 say something");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_part_that_is_not_there_is_refused_on_its_line() {
    let d = sample("refused", "no sample");
    let surface = |name: &str, x: f64, more: &str| {
        format!(
            "SURFACE\n{name}\n4 1.0 6 1.0\nYDUPLICATE\n0\n{more}\
             SECTION\n{x} 0 0 1 0\nSECTION\n{x} 4 0 1 0\n"
        )
    };
    std::fs::write(
        d.join("body.dat"),
        "body\n4 0\n2 0.2\n0 0.3\n-1 0\n0 -0.3\n2 -0.2\n4 0\n",
    )
    .unwrap();
    std::fs::write(
        d.join("m.avl"),
        format!(
            "m\n0\n0 0 0\n8 1 8\n0.25 0 0\n{}{}{}BODY\nPod\n8 1\nBFILE\nbody.dat\nBODY\nTail\n8 1\nBFILE\nbody.dat\n",
            surface("Wing", 0.0, ""),
            surface("Tail", 5.0, ""),
            surface("Fence", 8.0, "NOLOAD\n"),
        ),
    )
    .unwrap();
    let sweep = |column: &str| {
        std::fs::write(
            d.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [3]\n\n\
                 [output]\ncolumns = [\"CL\",\n  \"{column}\"]\n"
            ),
        )
        .unwrap();
    };
    for (column, why) in [
        (
            "Cma(Wng)",
            "no surface or body is named `Wng` (the model has Wing, Tail, Fence, Pod, Tail); \
             did you mean `Wing`?",
        ),
        ("Cma(Tail)", "2 surfaces or bodies are named `Tail`"),
        (
            "Cnb(Fence)",
            "`NOLOAD` leaves that surface out of the totals",
        ),
        (
            "downwash(Pod)",
            "no surface is named `Pod` (the model has Wing, Tail, Fence)",
        ),
    ] {
        sweep(column);
        for args in [&["sweep", "s.toml"][..], &["check", "s.toml"]] {
            let (out, err) = volar(&d, args, 1);
            assert_eq!(out, "", "{args:?}");
            let want = format!("volar {}: line 10: column `{column}`: {why}\n", args[0]);
            assert_eq!(err, want);
        }
    }
    // Not of the kind.
    for column in ["Cma()", "Cmx(Wing)", "CL(Wing)", "Cma(Wing"] {
        sweep(column);
        let (_, err) = volar(&d, &["sweep", "s.toml"], 1);
        let start = format!("volar sweep: line 10: [output] column `{column}` is none of CL, ");
        assert!(err.starts_with(&start), "{err}");
        assert!(err.contains(", downwash(SURFACE), shear(SURFACE), bending(SURFACE), CLa(SURFACE) to Cnr(SURFACE), CLd(CONTROL) to Cnd(CONTROL), per_g(CONTROL), margin(CX_u) to margin(Cn_r) and the mode "));
    }
    // The others: a surface of that name has a downwash, the pod a part, and
    // what adds nothing says 0, not -0.
    for column in ["downwash(Tail)", "downwash(Fence)", "Cma(Pod)"] {
        sweep(column);
        let (csv, _) = volar(&d, &["sweep", "s.toml"], 0);
        assert_ne!(
            rows(&csv)[0][column].parse::<f64>().unwrap(),
            0.0,
            "{column}"
        );
    }
    sweep("Cnb(Wing)");
    let (csv, _) = volar(&d, &["sweep", "s.toml"], 0);
    assert_ne!(rows(&csv)[0]["Cnb(Wing)"], "-0");
    let _ = std::fs::remove_dir_all(&d);
}
