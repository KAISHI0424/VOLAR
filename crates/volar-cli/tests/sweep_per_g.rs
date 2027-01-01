//! T3944: the `per_g(CONTROL)`, `maneuver_point` and `maneuver_margin` columns of
//! a sweep file.
//!
//! - b737 over the place of its center of gravity and its `Cref`: each cell is
//!   the number of `volar derivs --per-g --json` for a model and a run file with
//!   those values, and NaN where that has null;
//! - the mass file's mass, gravity and density stand in for a run case without;
//! - a run case without a speed and a model without a run file are refused on the
//!   columns' lines, by the run before it writes anything, by `--dry-run` and by
//!   `volar check`; so is a control that the model doesn't have.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::runs_dir;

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

/// What it says when it refuses `args` with exit code 1.
fn refused(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(1), "{args:?}: {err}");
    assert!(out.stdout.is_empty(), "{args:?}");
    err
}

/// b737's files, and every airfoil, in a folder of their own.
fn b737(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-per-g-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let file = p.file_name().unwrap().to_str().unwrap().to_string();
        if file.starts_with("b737.") || file.ends_with(".dat") {
            std::fs::copy(&p, d.join(file)).unwrap();
        }
    }
    d
}

/// Writes `to` as `from` with the value of the run-case line `name` at `x`.
fn with_value(dir: &Path, from: &str, to: &str, name: &str, x: f64) {
    let own = std::fs::read_to_string(dir.join(from)).unwrap();
    let mut hits = 0;
    let text: String = (own.lines())
        .map(|l| {
            let is = l.split_once('=').is_some_and(|(n, _)| n.trim() == name);
            hits += usize::from(is);
            match is {
                true => format!(" {name:<10}=   {x:?}\n"),
                false => format!("{l}\n"),
            }
        })
        .collect();
    assert_eq!(hits, 1, "{name}");
    std::fs::write(dir.join(to), text).unwrap();
}

const COLUMNS: &str = "[output]\ncolumns = [\"maneuver_margin\", \"per_g(elevator)\", \"CL\", \
                       \"maneuver_point\", \"per_g(flap)\", \"per_g(rudder)\"]\n";

/// The cells of [`COLUMNS`] by `volar derivs --per-g` with `args`.
fn per_g(dir: &Path, args: &[&str]) -> [f64; 5] {
    let args = [&["derivs", "--per-g", "--json", "-q"], args].concat();
    let v: Value = serde_json::from_str(&good(dir, &args)).unwrap();
    let found = &v["cases"][0]["per_g"];
    let controls = found["controls"].as_array().unwrap();
    let turn = |name: &str| &controls.iter().find(|c| c["name"] == name).unwrap()["deflection"];
    [
        &found["maneuver_margin"],
        turn("elevator"),
        &found["maneuver_point"],
        turn("flap"),
        turn("rudder"),
    ]
    .map(|x| x.as_f64().unwrap_or(f64::NAN))
}

/// The table's cells of [`COLUMNS`] but for `CL`; no row failed.
fn cells(csv: &str) -> Vec<[f64; 5]> {
    let mut lines = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
    let head = lines.next().unwrap();
    // `CL` has sensitivities and comes before; the others stand in the file's order.
    let at = head.iter().position(|c| *c == "maneuver_margin").unwrap();
    assert_eq!(
        head[at..],
        [
            "maneuver_margin",
            "per_g(elevator)",
            "maneuver_point",
            "per_g(flap)",
            "per_g(rudder)",
            "error"
        ]
    );
    assert!(head[..at].contains(&"CL"));
    let row = |r: Vec<&str>| {
        assert_eq!(r[at + 5], "", "{r:?}");
        std::array::from_fn(|k| r[at + k].parse().unwrap())
    };
    lines.map(row).collect()
}

/// Bit for bit, or both NaN.
fn same(got: &[f64; 5], want: &[f64; 5], what: &str) {
    for (g, w) in got.iter().zip(want) {
        assert!(
            g.to_bits() == w.to_bits() || (g.is_nan() && w.is_nan()),
            "{what}: {got:?} {want:?}"
        );
    }
}

#[test]
fn each_cell_is_the_one_of_derivs() {
    let d = b737("cells");
    let places = [(62.0, 11.0), (66.0, 11.0), (66.0, 15.5), (70.0, 9.0)];
    let list = |of: &dyn Fn(&(f64, f64)) -> f64| {
        let all: Vec<String> = places.iter().map(|p| format!("{:?}", of(p))).collect();
        all.join(", ")
    };
    let sweep = format!(
        "[sweep]\nmodel = \"b737.avl\"\nsampling = \"zip\"\n\n\
         [[parameter]]\npath = \"X_cg\"\nvalues = [{}]\n\n\
         [[parameter]]\npath = \"Cref\"\nvalues = [{}]\n\n{COLUMNS}",
        list(&|p| p.0),
        list(&|p| p.1),
    );
    std::fs::write(d.join("cg.toml"), sweep).unwrap();
    let found = cells(&good(&d, &["sweep", "cg.toml"]));
    assert_eq!(found.len(), places.len());
    let avl = std::fs::read_to_string(d.join("b737.avl")).unwrap();
    for (got, (x, chord)) in found.iter().zip(places) {
        // The run case with that center of gravity, the model with that Cref.
        with_value(&d, "b737.run", "moved.run", "X_cg", x);
        let mut hits = 0;
        let text: String = (avl.lines())
            .map(|l| {
                let n: Vec<f64> = l.split_whitespace().map_while(|w| w.parse().ok()).collect();
                if n.starts_with(&[1260.0, 11.0, 113.0]) {
                    hits += 1;
                    return format!("1260.0 {chord:?} 113.0\n");
                }
                format!("{l}\n")
            })
            .collect();
        assert_eq!(hits, 1);
        std::fs::write(d.join("other.avl"), text).unwrap();
        let args = ["other.avl", "--run", "moved.run", "--mass", "b737.mass"];
        let want = per_g(&d, &args);
        same(got, &want, &format!("{x} {chord}"));
        // The rudder turns no pitching moment.
        assert!(got[..4].iter().all(|v| v.is_finite()) && got[4].is_nan());
        // Ahead of its maneuver point the airplane needs elevator up.
        assert_eq!(got[0] > 0.0, got[1] < 0.0, "{got:?}");
        let point = x + got[0] * chord;
        assert!((got[2] - point).abs() <= 1e-12 * point, "{got:?}");
    }
    assert!(found[0][0] > 0.0 && found[3][0] < 0.0);
}

#[test]
fn the_mass_file_stands_in_for_the_run_case() {
    let d = b737("mass");
    let sweep = format!(
        "[sweep]\nmodel = \"b737.avl\"\nrun = \"own.run\"\n\n\
         [[parameter]]\npath = \"X_cg\"\nvalues = [66]\n\n{COLUMNS}"
    );
    std::fs::write(d.join("cg.toml"), sweep).unwrap();
    with_value(&d, "b737.run", "own.run", "X_cg", 66.0);
    let mut all = Vec::new();
    // The run case's mass doubled, and none of its own.
    for mass in [None, Some(154_292.0), Some(0.0)] {
        if let Some(x) = mass {
            with_value(&d, "own.run", "own.run", "mass", x);
        }
        let found = cells(&good(&d, &["sweep", "cg.toml"]));
        let args = ["b737.avl", "--run", "own.run"];
        same(&found[0], &per_g(&d, &args), &format!("{mass:?}"));
        all.push(found[0][1]);
    }
    assert!(all[1] < 1.8 * all[0], "{all:?}");
    assert!((all[2] - all[0]).abs() < 0.01 * all[0].abs(), "{all:?}");
}

#[test]
fn a_case_without_a_speed_is_refused_before_the_sweep_runs() {
    let d = b737("speed");
    let sweep = |columns: &str| {
        let text = format!(
            "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"X_cg\"\nvalues = [62, 66]\n\n\
             [output]\ncolumns = [\n  \"CL\",\n{columns}]\n"
        );
        std::fs::write(d.join("cg.toml"), text).unwrap();
    };
    let all = "  \"per_g(elevator)\",\n  \"maneuver_point\",\n  \"maneuver_margin\",\n";
    let lines = [
        (11, "per_g(elevator)"),
        (12, "maneuver_point"),
        (13, "maneuver_margin"),
    ];
    // The run stops at the first; the others name each.
    let check = |why: &str| {
        let told = |who: &str, n: usize| -> String {
            (lines[..n].iter())
                .map(|(line, c)| format!("volar {who}: line {line}: column `{c}`{why}\n"))
                .collect()
        };
        let run = ["sweep", "cg.toml", "-o", "cg.csv"];
        assert_eq!(refused(&d, &run), told("sweep", 1));
        assert!(!d.join("cg.csv").exists());
        let dry = refused(&d, &["sweep", "cg.toml", "--dry-run"]);
        assert_eq!(dry, told("sweep", 3));
        assert_eq!(refused(&d, &["check", "cg.toml"]), told("check", 3));
    };
    sweep(all);
    std::fs::copy(d.join("b737.run"), d.join("own.run")).unwrap();
    with_value(&d, "own.run", "b737.run", "velocity", 0.0);
    check(": run case 1 of b737.run has no velocity above zero");
    std::fs::remove_file(d.join("b737.run")).unwrap();
    check(
        " takes the speed and the weight of a run case of a .run file, and b737.avl has none \
         (b737.run can't be read)",
    );
    // Without such a column nothing asks for a run case's speed.
    sweep("");
    good(&d, &["sweep", "cg.toml"]);

    // A control that the model doesn't have, with and without a run file.
    sweep("  \"per_g(elevater)\",\n");
    let name = "volar sweep: line 11: column `per_g(elevater)`: no control is named `elevater` \
                (the model has slat, flap, aileron, elevator, rudder); did you mean `elevator`?\n";
    assert_eq!(refused(&d, &["sweep", "cg.toml"]), name);
    assert_eq!(refused(&d, &["sweep", "cg.toml", "--dry-run"]), name);
    std::fs::rename(d.join("own.run"), d.join("b737.run")).unwrap();
    assert_eq!(refused(&d, &["sweep", "cg.toml"]), name);
}
