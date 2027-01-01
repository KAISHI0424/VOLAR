//! T3259: the `downwash(SURFACE)` columns of a sweep file, the flow that a
//! surface gets from the other surfaces and the bodies.
//!
//! - bd over alpha and b737 over its tail's incidence and alpha, trimmed:
//!   every cell is the average that `volar solve --elements=normalwash
//!   --json`'s strips give at that point (1e-12), and the sum of its
//!   `downwash` rows to what the rows leave out (sources under 0.0005 deg);
//! - they stand after the mesh errors and before the mode columns, in the
//!   file's order, and leave every other column as it was, byte for byte;
//! - a surface that the model does not have, two of one name and a name with
//!   a comma are refused on their line, by `volar sweep`, `--dry-run`'s
//!   check and `volar check`;
//! - `--summary` and `--first` read such a table.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::runs_dir;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-downwash-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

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

/// The sample `name`'s files in a folder of their own.
fn sample(tag: &str, name: &str) -> PathBuf {
    let d = scratch(tag);
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let file = p.file_name().unwrap().to_str().unwrap().to_string();
        if file.starts_with(name) || file.ends_with(".dat") {
            std::fs::copy(&p, d.join(file)).unwrap();
        }
    }
    d
}

/// The case of `volar solve --elements=normalwash --json` on `model` with
/// the state that row `r` of `csv` trims to and the alpha `alpha`.
fn solved(dir: &Path, model: &str, csv: &str, r: usize, alpha: &str) -> Value {
    let mut args = vec!["solve".to_string(), model.to_string()];
    args.push(format!("--alpha={alpha}"));
    for name in csv.lines().next().unwrap().split(',') {
        let Some(v) = name
            .strip_prefix("trim(")
            .and_then(|n| n.strip_suffix(')'))
            .filter(|v| *v != "alpha")
        else {
            continue;
        };
        let x = &column(csv, name)[r];
        args.push(if v == "beta" {
            format!("--beta={x}")
        } else {
            format!("--control={v}={x}")
        });
    }
    args.extend(["--elements=normalwash", "--json", "-q"].map(String::from));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let v: Value = serde_json::from_str(&volar(dir, &args, 0).0).unwrap();
    v["cases"][0].clone()
}

/// The average angle at the surface `name` of `case` from its strips'
/// `normalwash`, over the chord and by strip area, and the sum of its
/// `downwash` rows, both of the other surfaces and the bodies.
fn from_others(case: &Value, name: &str) -> (f64, f64) {
    let surfaces = case["surfaces"].as_array().unwrap();
    let plain = |s: &Value| {
        let n = s["name"].as_str().unwrap().trim_end();
        n.strip_suffix(" (YDUP)")
            .unwrap_or(n)
            .trim_end()
            .to_string()
    };
    let at = surfaces.iter().find(|s| plain(s) == name).unwrap();
    let (mut sum, mut area) = (0.0, 0.0);
    for strip in at["strips"].as_array().unwrap() {
        let wash = &strip["normalwash"];
        let mean = |v: &Value| {
            let v = v.as_array().unwrap();
            v.iter().map(|x| x.as_f64().unwrap()).sum::<f64>() / v.len() as f64
        };
        let mut flow = mean(&wash["bodies"]);
        for (s, list) in surfaces.iter().zip(wash["surfaces"].as_array().unwrap()) {
            if plain(s) != name {
                flow += mean(list);
            }
        }
        let a = strip["area"].as_f64().unwrap();
        sum += a * flow;
        area += a;
    }
    let own = ["the flight speed", "the controls", "itself"];
    let rows = case["downwash"].as_array().unwrap();
    let rows = (rows.iter())
        .filter(|r| r["surface"].as_str().unwrap().trim_end() == name)
        .filter(|r| !own.contains(&r["from"].as_str().unwrap()));
    let rows: f64 = rows.map(|r| r["average"].as_f64().unwrap()).sum();
    ((sum / area).to_degrees(), rows)
}

/// 1e-12 of `want`, or of a thousandth of a degree when a fin in a flow that
/// is the same on both sides has only round-off left.
fn close(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-12 * want.abs().max(1e-3)
}

fn check(cell: &str, case: &Value, name: &str, sources: f64) -> f64 {
    let cell: f64 = cell.parse().unwrap();
    let (want, rows) = from_others(case, name);
    assert!(close(cell, want), "{name}: {cell} {want}");
    assert!(
        (cell - rows).abs() < 5e-4 * sources,
        "{name}: {cell} {rows}"
    );
    cell
}

#[test]
fn every_cell_is_the_solves_average_on_bd() {
    let d = sample("bd", "bd");
    std::fs::write(
        d.join("s.toml"),
        "[sweep]\nmodel = \"bd.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [-3, 0, 2.5, 6]\n\n\
         [output]\ncolumns = [\"CL\", \"downwash(Horizontal tail)\", \"downwash(Vertical tail)\"]\n",
    )
    .unwrap();
    let (csv, _) = volar(&d, &["sweep", "s.toml"], 0);
    let tail = column(&csv, "downwash(Horizontal tail)");
    let fin = column(&csv, "downwash(Vertical tail)");
    let mut last = f64::INFINITY;
    for (r, alpha) in column(&csv, "alpha").iter().enumerate() {
        let case = solved(&d, "bd.avl", &csv, r, alpha);
        let v = check(&tail[r], &case, "Horizontal tail", 2.0);
        // The wing's downwash grows with its lift.
        assert!(v < last && (r == 0 || v < -1.0), "{v} after {last}");
        last = v;
        // The flow is the same on both sides: none along the fin's normal.
        assert!(fin[r].parse::<f64>().unwrap().abs() < 1e-12, "{}", fin[r]);
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn every_cell_is_the_solves_average_on_b737s_geometries() {
    let d = sample("b737", "b737");
    let file = |columns: &str| {
        format!(
            "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"Stab.angle\"\n\
             values = [-2, 1.5]\n\n[[parameter]]\npath = \"alpha\"\nvalues = [1, 4]\n\n\
             [output]\ncolumns = [{columns}]\n"
        )
    };
    let names = ["Wing", "Stab", "Fin", "Nacelle"];
    let asked = names.map(|n| format!("\"downwash({n})\"")).join(", ");
    let with = file(&format!("\"roll.re\", {asked}, \"past_mcr\", \"CL\""));
    std::fs::write(d.join("s.toml"), with).unwrap();
    std::fs::write(d.join("t.toml"), file("\"roll.re\", \"past_mcr\", \"CL\"")).unwrap();
    let (csv, _) = volar(&d, &["sweep", "s.toml"], 0);
    let columns = names.map(|n| column(&csv, &format!("downwash({n})")));

    let text = std::fs::read_to_string(d.join("b737.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let alphas = column(&csv, "alpha");
    for (g, angle) in ["-2", "1.5"].into_iter().enumerate() {
        // The tail's own ANGLE keyword, right after its name.
        let turned: Vec<String> = text.split_inclusive("\nStab").map(str::to_string).collect();
        assert_eq!(turned.len(), 2, "one surface Stab");
        let (rest, body) = turned[1].split_once("SECTION").unwrap();
        let rest = without_angle(rest);
        let model = format!("{}{rest}ANGLE\n{angle}\nSECTION{body}", turned[0]);
        let name = format!("m{g}.avl");
        std::fs::write(d.join(&name), model).unwrap();
        for ext in ["mass", "run"] {
            std::fs::copy(d.join(format!("b737.{ext}")), d.join(format!("m{g}.{ext}"))).unwrap();
        }
        for r in 2 * g..2 * g + 2 {
            let case = solved(&d, &name, &csv, r, &alphas[r]);
            for (n, cells) in names.iter().zip(&columns) {
                // The front surfaces have no rows: only the strips tell.
                if ["Stab", "Fin"].contains(n) {
                    check(&cells[r], &case, n, 8.0);
                } else {
                    let (want, got) = (from_others(&case, n).0, cells[r].parse::<f64>().unwrap());
                    assert!(close(got, want), "{n}: {got} {want}");
                }
            }
        }
    }

    // After `past_mcr`, before the modes, the rest untouched.
    let (without, _) = volar(&d, &["sweep", "t.toml"], 0);
    let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    let at = head.iter().position(|c| *c == "downwash(Wing)").unwrap();
    assert_eq!(head[at - 1], "past_mcr");
    assert_eq!(
        head[at..],
        [
            "downwash(Wing)",
            "downwash(Stab)",
            "downwash(Fin)",
            "downwash(Nacelle)",
            "roll.re",
            "error"
        ]
    );
    let rest: Vec<String> = csv
        .lines()
        .map(|l| {
            let mut f: Vec<&str> = l.split(',').collect();
            f.drain(at..at + 4);
            f.join(",")
        })
        .collect();
    assert_eq!(rest.join("\n") + "\n", without);

    // The table's readers.
    std::fs::write(d.join("out.csv"), &csv).unwrap();
    let (summary, _) = volar(&d, &["sweep", "--summary", "out.csv"], 0);
    assert!(summary.contains("  downwash(Stab)"), "{summary}");
    let stab = &columns[1][0];
    let first = format!("downwash(Stab)={stab}");
    let (row, _) = volar(&d, &["sweep", "--summary", "out.csv", "--first", &first], 0);
    assert_eq!(row.lines().nth(1), csv.lines().nth(1));
    let _ = std::fs::remove_dir_all(&d);
}

/// A surface's keywords before its first section without an `ANGLE`.
fn without_angle(text: &str) -> String {
    let mut out = String::new();
    let mut lines = text.split_inclusive('\n');
    while let Some(l) = lines.next() {
        if l.trim().eq_ignore_ascii_case("angle") {
            // Its number, past any comments.
            lines.by_ref().find(|l| !l.starts_with(['#', '!']));
        } else {
            out.push_str(l);
        }
    }
    out
}

#[test]
fn a_surface_that_is_not_there_is_refused_on_its_line() {
    let d = scratch("refused");
    let surface = |name: &str, x: f64| {
        format!(
            "SURFACE\n{name}\n4 1.0 6 1.0\nYDUPLICATE\n0\n\
             SECTION\n{x} 0 0 1 0\nSECTION\n{x} 4 0 1 0\n"
        )
    };
    let model = |names: [&str; 3]| {
        let all: String = (names.iter().zip([0.0, 4.0, 6.0]))
            .map(|(n, x)| surface(n, x))
            .collect();
        std::fs::write(
            d.join("m.avl"),
            format!("m\n0\n0 0 0\n8 1 8\n0.25 0 0\n{all}"),
        )
        .unwrap();
    };
    let sweep = |columns: &str| {
        std::fs::write(
            d.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [3]\n\n\
                 [output]\ncolumns = [\"CL\",\n  {columns}]\n"
            ),
        )
        .unwrap();
    };
    let cases = [
        (
            ["Wing", "Stab", "Fin"],
            "downwash(Stb)",
            "no surface is named `Stb` (the model has Wing, Stab, Fin); did you mean `Stab`?",
        ),
        (
            ["Wing", "Stab", "Fin"],
            "downwash(Stab (YDUP))",
            "no surface is named `Stab (YDUP)` (the model has Wing, Stab, Fin)",
        ),
        (
            ["Wing", "Tail", "Tail"],
            "downwash(Tail)",
            "2 surfaces are named `Tail`",
        ),
        (
            ["Wing", "Tail, low", "Fin"],
            "downwash(Tail, low)",
            "a name with a comma can't stand in the table's header",
        ),
    ];
    for (names, column, why) in cases {
        model(names);
        sweep(&format!("\"{column}\""));
        let want = format!("line 10: column `{column}`: {why}\n");
        for args in [&["sweep", "s.toml"][..], &["check", "s.toml"]] {
            let (out, err) = volar(&d, args, 1);
            assert_eq!(out, "", "{args:?}");
            assert_eq!(err, format!("volar {}: {want}", args[0]), "{args:?}");
        }
    }
    // Not of the kind: the list of every column names it.
    model(["Wing", "Stab", "Fin"]);
    for column in ["downwash()", "downwash", "downwash(Stab"] {
        sweep(&format!("\"{column}\""));
        let (_, err) = volar(&d, &["sweep", "s.toml"], 1);
        let start = format!("volar sweep: line 10: [output] column `{column}` is none of CL, ");
        assert!(err.starts_with(&start), "{err}");
        assert!(err.contains(
            ", Cnp, Cnq, neutral_point, static_margin, maneuver_point, maneuver_margin, downwash(SURFACE), shear(SURFACE), bending(SURFACE), CLa(SURFACE) to Cnr(SURFACE), CLd(CONTROL) to Cnd(CONTROL), per_g(CONTROL), margin(CX_u) to margin(Cn_r) and the mode columns "
        ));
    }
    // `volar check` tells every wrong one.
    sweep("\"downwash(A)\", \"nope\", \"downwash(B)\"");
    let (_, err) = volar(&d, &["check", "s.toml"], 1);
    for part in [
        "`downwash(A)`: no",
        "`nope` is none of",
        "`downwash(B)`: no",
    ] {
        assert_eq!(err.matches(part).count(), 1, "{part}: {err}");
    }
    // One surface alone gets nothing from others, and says 0.
    std::fs::write(
        d.join("m.avl"),
        format!("m\n0\n0 0 0\n8 1 8\n0.25 0 0\n{}", surface("Wing", 0.0)),
    )
    .unwrap();
    sweep("\"downwash(Wing)\"");
    let (csv, _) = volar(&d, &["sweep", "s.toml"], 0);
    assert_eq!(column(&csv, "downwash(Wing)"), ["0"]);
    let _ = std::fs::remove_dir_all(&d);
}
