//! T3959: `load_factor = N` in a sweep file's `[sweep]`: every point is a
//! pull-up at N times the weight.
//!
//! - Each row is `volar trim --load-factor=N` of a model with that row's values
//!   written into it, bit for bit: over `Sref` and `Cref`, which the lift
//!   coefficient and the pitch rate come from (also out of a `[[derived]]`
//!   table), over a surface's place, a control and the center of gravity; on
//!   b737 (feet and m/s), on bd (inches) from a banked run case, above and
//!   below 1, and with section polars.
//! - The sensitivities are the slopes of the rows at the same load factor.
//! - What can't go with it is refused on its line, by the run before it writes
//!   anything, by `--dry-run` and by `volar check`.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    let mut c = Command::cargo_bin("volar").unwrap();
    c.current_dir(dir).args(args).output().unwrap()
}

/// What `volar` prints with `args`, which it ends well.
fn good(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// The sample files in a folder of their own.
fn samples(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-sweep-load-factor-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    dir
}

/// The rows of a CSV, each as its column names with its cells.
fn rows(csv: &str) -> Vec<Vec<(String, String)>> {
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    (lines)
        .map(|l| {
            let cells = l.split(',').map(String::from);
            head.iter().map(|h| (*h).to_string()).zip(cells).collect()
        })
        .collect()
}

fn cell(row: &[(String, String)], name: &str) -> f64 {
    let found = row.iter().find(|(n, _)| n == name);
    let (_, text) = found.unwrap_or_else(|| panic!("no column {name}"));
    text.parse()
        .unwrap_or_else(|_| panic!("{name}: {text:?} in {row:?}"))
}

/// Writes `to` as the model `from` with each of these paths at its value, and
/// run and mass files of its own beside it.
fn model_with(dir: &Path, from: &str, to: &str, values: &[(&str, f64)]) {
    let text = std::fs::read_to_string(dir.join(format!("{from}.avl"))).unwrap();
    let mut avl = volar_io::avl::parse_avl(&text).unwrap();
    for (path, x) in values {
        volar_io::avl::set_model_value(&mut avl, path, *x).unwrap();
    }
    let text = volar_io::avl::write_avl(&avl).unwrap();
    std::fs::write(dir.join(format!("{to}.avl")), text).unwrap();
    for ext in ["run", "mass"] {
        let (a, b) = (format!("{from}.{ext}"), format!("{to}.{ext}"));
        std::fs::copy(dir.join(a), dir.join(b)).unwrap();
    }
}

/// Alpha, CL, CD, Cm, and beta and the controls by name, of `volar trim` with `args`.
fn trim(dir: &Path, args: &[&str]) -> (Vec<f64>, Vec<(String, f64)>) {
    let text = good(dir, &[&["trim"], args, &["--json"]].concat());
    let v: Value = serde_json::from_str(&text).unwrap();
    let case = &v["cases"][0];
    let of = |k: &str| case["totals"][k].as_f64().unwrap();
    let mut state = vec![case["state"]["alpha"].as_f64().unwrap()];
    state.extend(["CL", "CD", "Cm"].map(of));
    let controls = case["controls"].as_array().unwrap().iter().map(|c| {
        let name = c["name"].as_str().unwrap().to_string();
        (name, c["deflection"].as_f64().unwrap())
    });
    let beta = case["state"]["beta"].as_f64().unwrap();
    let all = std::iter::once(("beta".to_string(), beta)).chain(controls);
    (state, all.collect())
}

/// The row is the trim of `args` bit for bit.
fn same_as_trim(dir: &Path, row: &[(String, String)], args: &[&str]) {
    let (state, controls) = trim(dir, args);
    let names = ["trim(alpha)", "CL", "CD", "Cm"];
    for (name, want) in names.iter().zip(&state) {
        let got = cell(row, name);
        assert_eq!(got.to_bits(), want.to_bits(), "{args:?} {name}: {got}");
    }
    let trimmed = row.iter().filter(|(n, _)| n.starts_with("trim("));
    for (name, text) in trimmed.filter(|(n, _)| n != "trim(alpha)") {
        let control = name.trim_start_matches("trim(").trim_end_matches(')');
        let (_, want) = controls.iter().find(|(n, _)| n == control).unwrap();
        assert_eq!(text.parse::<f64>().unwrap().to_bits(), want.to_bits());
    }
}

fn sweep(dir: &Path, text: &str) -> Vec<Vec<(String, String)>> {
    std::fs::write(dir.join("s.toml"), text).unwrap();
    rows(&good(dir, &["sweep", "s.toml", "--no-summary"]))
}

const OUTPUT: &str = "[output]\ncolumns = [\"CL\", \"CD\", \"Cm\"]\n";

#[test]
fn each_row_is_the_trim_of_that_design() {
    let dir = samples("rows");
    let text = format!(
        "[sweep]\nmodel = \"b737.avl\"\nload_factor = 2.5\nsampling = \"zip\"\n\n\
         [[parameter]]\npath = \"Sref\"\nvalues = [1260, 1400, 1100]\n\n\
         [[parameter]]\npath = \"Cref\"\nvalues = [11, 11, 14.5]\n\n\
         [[parameter]]\npath = \"Stab.angle\"\nvalues = [0, -2, 1]\n\n\
         [[parameter]]\npath = \"flap\"\nvalues = [0, 5, 0]\n\n\
         [[parameter]]\npath = \"X_cg\"\nvalues = [60, 62, 65.2686]\n\n{OUTPUT}"
    );
    let all = sweep(&dir, &text);
    assert_eq!(all.len(), 3);
    let mut lifts = Vec::new();
    for row in &all {
        let paths = ["Sref", "Cref", "Stab.angle"];
        let values: Vec<(&str, f64)> = paths.iter().map(|p| (*p, cell(row, p))).collect();
        model_with(&dir, "b737", "edited", &values);
        let (flap, cg) = (cell(row, "flap"), cell(row, "X_cg"));
        let (flap, cg) = (format!("--control=flap={flap}"), format!("--cg={cg}"));
        let args = ["edited.avl", "--load-factor=2.5", &flap, &cg];
        same_as_trim(&dir, row, &args);
        // The lift is 2.5 times the weight, whatever the reference area.
        let q = 0.5 * 0.38 * 250.0 * 250.0;
        let area = cell(row, "Sref") * 0.3048 * 0.3048;
        let n = cell(row, "CL") * q * area / (77146.0 * 9.81);
        assert!((n - 2.5).abs() < 1e-12 * 2.5, "{n}");
        lifts.push(cell(row, "CL"));
    }
    assert!(lifts[2] > lifts[0] && lifts[0] > lifts[1], "{lifts:?}");

    // The same areas out of a derived value.
    let derived = format!(
        "[sweep]\nmodel = \"b737.avl\"\nload_factor = 2.5\n\n\
         [[parameter]]\npath = \"Cref\"\nvalues = [11, 14]\n\n\
         [[derived]]\npath = \"Sref\"\nexpr = \"Cref * 100\"\n\n{OUTPUT}"
    );
    for row in &sweep(&dir, &derived) {
        let c = cell(row, "Cref");
        model_with(&dir, "b737", "edited", &[("Cref", c), ("Sref", c * 100.0)]);
        same_as_trim(&dir, row, &["edited.avl", "--load-factor=2.5"]);
    }
}

/// bd's run case 4 is a banked turn in a model of inches: the pull-up is wings
/// level; and at half the weight the nose goes over.
#[test]
fn from_a_banked_case_and_below_one() {
    let dir = samples("banked");
    for n in ["0.5", "1", "3.25", "-0.5"] {
        let text = format!(
            "[sweep]\nmodel = \"bd.avl\"\ncase = 4\nload_factor = {n}\n\n\
             [[parameter]]\npath = \"Sref\"\nvalues = [1000, 1200]\n\n{OUTPUT}"
        );
        for row in &sweep(&dir, &text) {
            model_with(&dir, "bd", "edited", &[("Sref", cell(row, "Sref"))]);
            let n = format!("--load-factor={n}");
            same_as_trim(&dir, row, &["edited.avl", "--case=4", &n]);
        }
    }
}

#[test]
fn with_section_polars() {
    let dir = samples("polars");
    let from = workspace_root().join("tests/data/polars");
    for e in std::fs::read_dir(&from).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x != "keys") {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let text = format!(
        "[sweep]\nmodel = \"test.avl\"\npolars = \"test.polars\"\nload_factor = 1.5\n\n\
         [[parameter]]\npath = \"Sref\"\nvalues = [1, 2]\n\n{OUTPUT}"
    );
    let out = sweep(&dir, &text);
    assert_eq!(out.len(), 2);
    for row in &out {
        let text = std::fs::read_to_string(dir.join("test.avl")).unwrap();
        let mut avl = volar_io::avl::parse_avl(&text).unwrap();
        volar_io::avl::set_model_value(&mut avl, "Sref", cell(row, "Sref")).unwrap();
        std::fs::write(
            dir.join("edited.avl"),
            volar_io::avl::write_avl(&avl).unwrap(),
        )
        .unwrap();
        let args = [
            "edited.avl",
            "--run=test.run",
            "--load-factor=1.5",
            "--polars=test.polars",
        ];
        same_as_trim(&dir, row, &args);
    }
}

/// The slope of a row by the wing's angle and by a chord is the one through the
/// rows on both sides, each trimmed at the load factor; and `volar sweep
/// --sensitivities` has the base case's.
#[test]
fn the_sensitivities_are_at_the_load_factor() {
    let dir = samples("slopes");
    let text = |extra: &str, values: &str| {
        format!(
            "[sweep]\nmodel = \"b737.avl\"\nload_factor = 2.5\n\n\
             [[parameter]]\npath = \"Stab.angle\"\nvalues = {values}\n\n\
             [output]\ncolumns = [\"CL\", \"CDff\", \"Cmq\"]\n{extra}"
        )
    };
    let sides = sweep(&dir, &text("", "[-0.01, 0, 0.01]"));
    let slopes = sweep(&dir, &text("sensitivities = [\"Stab.angle\"]\n", "[0]"));
    let asked = ["CDff", "trim(alpha)", "trim(elevator)"];
    for name in asked {
        let by_rows = (cell(&sides[2], name) - cell(&sides[0], name)) / 0.02;
        let got = cell(&slopes[0], &format!("d({name})/d(Stab.angle)"));
        let size = by_rows.abs().max(1e-6);
        assert!(
            (got - by_rows).abs() < 1e-4 * size,
            "{name}: {got} {by_rows}"
        );
    }
    let of = |args: &[&str]| {
        let text = good(&dir, &[&["sweep", "s.toml"], args, &["--json"]].concat());
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let v = of(&["--sensitivities=Stab.angle", "--columns=trim(elevator)"]);
    let text = v.to_string();
    let own = cell(&slopes[0], "d(trim(elevator))/d(Stab.angle)");
    let numbers = numbers(&v);
    let hit = |x: &f64| (x - own).abs() < 1e-5 * own.abs();
    assert!(numbers.iter().any(hit), "{own} in {text}");
}

/// Every number of a JSON value.
fn numbers(v: &Value) -> Vec<f64> {
    match v {
        Value::Number(x) => x.as_f64().into_iter().collect(),
        Value::Array(a) => a.iter().flat_map(numbers).collect(),
        Value::Object(o) => o.values().flat_map(numbers).collect(),
        _ => Vec::new(),
    }
}

/// What `volar sweep`, its dry run and `volar check` say of the sweep file
/// `text`, each with exit code 1 and the same first line.
fn refused(dir: &Path, text: &str) -> String {
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let said = |args: &[&str]| {
        let out = volar(dir, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let said = [out.stderr, out.stdout].concat();
        String::from_utf8(said).unwrap()
    };
    let run = said(&["sweep", "s.toml", "-o", "never.csv"]);
    assert!(!dir.join("never.csv").exists());
    let first = run.lines().next().unwrap();
    let why = &first[first.find("line ").unwrap_or_else(|| panic!("{run}"))..];
    for args in [&["sweep", "s.toml", "--dry-run"][..], &["check", "s.toml"]] {
        let said = said(args);
        assert!(said.contains(why), "{args:?}: {said}\n{why}");
    }
    why.to_string()
}

#[test]
fn what_it_sets_can_not_be_set_beside_it() {
    let dir = samples("refused");
    let text = |path: &str, output: &str| {
        format!(
            "[sweep]\nmodel = \"b737.avl\"\nload_factor = 2.5\n\n\
             [[parameter]]\npath = \"{path}\"\nvalues = [0.5]\n\n[output]\n{output}"
        )
    };
    for (path, why) in [
        ("alpha", "trims the angle of attack to"),
        ("CL", "gives the lift coefficient of"),
        ("qc2V", "gives the pitch rate of"),
    ] {
        assert_eq!(
            refused(&dir, &text(path, "")),
            format!("line 5: `{path}`: load_factor = 2.5 {why} every point; leave one out")
        );
    }
    for column in ["short_period.wn", "margin(Cm_q)"] {
        assert_eq!(
            refused(&dir, &text("beta", &format!("columns = [\"{column}\"]\n"))),
            format!(
                "line 10: mode column `{column}`: the modes are those of a steady flight, not of a \
                 pull-up at load_factor = 2.5"
            )
        );
    }
    for (path, what) in [("Sref", "lift coefficient"), ("Cref", "pitch rate")] {
        assert_eq!(
            refused(
                &dir,
                &text("beta", &format!("sensitivities = [\"{path}\"]\n"))
            ),
            format!(
                "line 10: no sensitivity to `{path}`: the {what} at load_factor = 2.5 comes from \
                 it, and a sensitivity holds that; leave it out"
            )
        );
        std::fs::write(dir.join("s.toml"), text("beta", "")).unwrap();
        let by = format!("--sensitivities={path}");
        let out = volar(&dir, &["sweep", "s.toml", &by]);
        assert_eq!(out.status.code(), Some(1));
        let why = String::from_utf8(out.stderr).unwrap();
        assert!(
            why.contains(&format!("no sensitivity to `{path}`")),
            "{why}"
        );
    }
}

#[test]
fn a_case_without_a_speed_or_a_weight_is_refused() {
    let dir = samples("lacks");
    let text = |model: &str, more: &str| {
        format!(
            "[sweep]\nmodel = \"{model}.avl\"\nload_factor = 2\n{more}\n\
             [[parameter]]\npath = \"beta\"\nvalues = [0]\n"
        )
    };
    let name = |file: &str| {
        // The run's own messages name files as the sweep file's folder has them.
        Path::new("").join(file).display().to_string()
    };
    let own = std::fs::read_to_string(dir.join("b737.run")).unwrap();
    let lines: Vec<&str> = own.lines().collect();
    let without = |value: &str| {
        let keep = |l: &&&str| !l.trim_start().starts_with(value);
        lines
            .iter()
            .filter(keep)
            .copied()
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    };
    std::fs::write(dir.join("slow.run"), without("velocity")).unwrap();
    assert_eq!(
        refused(&dir, &text("b737", "run = \"slow.run\"\n")),
        format!(
            "line 3: `load_factor`: run case 1 of {} has no velocity above zero",
            name("slow.run")
        )
    );
    // The mass file stands in for the run case's own mass.
    std::fs::write(dir.join("light.run"), without("mass")).unwrap();
    let filled = format!("{}\n{OUTPUT}", text("b737", "run = \"light.run\"\n"));
    for row in &sweep(&dir, &filled) {
        let args = ["b737.avl", "--run=light.run", "--load-factor=2"];
        same_as_trim(&dir, row, &args);
    }
    std::fs::write(dir.join("empty.mass"), "Lunit = 0.3048 m\n").unwrap();
    assert_eq!(
        refused(
            &dir,
            &text("b737", "run = \"light.run\"\nmass = \"empty.mass\"\n")
        ),
        format!(
            "line 3: `load_factor`: run case 1 of {} has no mass above zero",
            name("light.run")
        )
    );
    // No run file at all.
    assert_eq!(
        refused(&dir, &text("allegro", "")),
        format!(
            "line 3: `load_factor`: it takes the speed and the weight of a run case of a .run file, \
             and allegro.avl has none ({} can't be read)",
            name("allegro.run")
        )
    );
}

/// The dry run and `volar check` name it, and why `fast` has nothing to do.
#[test]
fn the_checks_name_it() {
    let dir = samples("checks");
    let text = "[sweep]\nmodel = \"b737.avl\"\nload_factor = 2.5\nfast = true\n\n\
                [[parameter]]\npath = \"beta\"\nvalues = [0, 1]\n";
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let out = good(&dir, &["check", "s.toml"]);
    assert!(out.contains(", run case 1, load factor 2.5\n"), "{out}");
    let idle = "fast changes nothing here: at load_factor = 2.5 every point is trimmed exactly, \
                and the sweep asks for no sensitivities";
    for args in [
        &["sweep", "s.toml", "--dry-run", "--json"][..],
        &["check", "s.toml", "--json"],
    ] {
        let v: Value = serde_json::from_str(&good(&dir, args)).unwrap();
        let text = v.to_string();
        assert!(text.contains("\"load_factor\":2.5"), "{args:?}: {text}");
        assert!(text.contains(idle), "{args:?}: {text}");
    }
}
