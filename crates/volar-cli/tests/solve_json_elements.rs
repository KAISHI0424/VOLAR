//! T2655, T3647: `--elements=gamma,force` adds each vortex's circulation and
//! force to the strips of `volar solve --json` and `volar trim --json`.
//!
//! - plane, bd, b737 and testdes, every run case: the values equal
//!   `Prepared::circulations` and `Prepared::vortex_forces` at the solved
//!   state bit for bit after the JSON, strip by strip, front to back.
//! - `volar loads --json`'s surface loads (q 1) are the same forces.
//! - With the two keys taken out the JSON is `--elements`' own, either
//!   name alone gives its key only, and `--elements=dcp` is `--elements`.
//! - `normalwash` (T3237) sums to zero over its sources, and comes with
//!   the case's `downwash` (T3258).
//! - Other names, and the two without `--json`, are refused.

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_aero::{
    AxisOptions, OperatingPoint, Prepared, Session, TRIM_ITERATIONS, case_constraints, exec,
    operating_point,
};
use volar_geom::mesh::Mesh;
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let out = volar(dir, args);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Each vortex's circulation and force at every run case of `name`, solved
/// directly or trimmed by EXEC from a fresh session, in this process.
fn in_process(dir: &Path, name: &str) -> Vec<(Vec<f64>, Vec<[f64; 3]>)> {
    let path = dir.join(format!("{name}.avl"));
    let c = volar_io::case::load(&path).unwrap();
    let file = &c.avl;
    let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
    let mesh = Mesh::from_avl(file, dir, latin1).unwrap();
    let deldes = vec![0.0; mesh.n_designs];
    let axes = AxisOptions::default();
    let n = file.control_names().len();
    let cases = match &c.run {
        volar_io::case::RunFile::Read { tables, .. } => tables.nrun,
        _ => 1,
    };
    (0..cases)
        .map(|case| {
            let point: OperatingPoint = match operating_point(&c.run, &file.header, n, case, axes) {
                Ok(point) => point,
                Err(volar_aero::DirectError::Trimmed { .. }) => {
                    let rc = case_constraints(&c.run, &file.header, n, case).unwrap();
                    let start = Session::new().start(&rc, n);
                    let (icon, conval) = (&rc.icon, &rc.conval);
                    let steps = TRIM_ITERATIONS;
                    exec(
                        file, &mesh, icon, conval, &start, &deldes, steps, axes, rc.xyz_ref,
                    )
                    .unwrap()
                    .point
                }
                Err(e) => panic!("{name}: {e}"),
            };
            let prep = Prepared::new(file, &mesh, point.mach, point.xyz_ref, point.xyz_ref);
            let prep = prep.unwrap();
            let forces = prep.vortex_forces(&mesh, &point, &deldes).unwrap();
            let gamma = prep.circulations(&mesh, &point, &deldes).unwrap();
            let forces = forces.iter().map(|f| [f.force.x, f.force.y, f.force.z]);
            (gamma, forces.collect())
        })
        .collect()
}

/// Every strip of a case, in surface order.
fn strips(case: &Value) -> impl Iterator<Item = &Value> {
    let surfaces = case["surfaces"].as_array().unwrap();
    surfaces
        .iter()
        .flat_map(|s| s["strips"].as_array().unwrap())
}

fn bits(v: &Value) -> Vec<u64> {
    let list = v.as_array().unwrap();
    list.iter().map(|x| x.as_f64().unwrap().to_bits()).collect()
}

/// `v` without the strips' `keys`.
fn without(mut v: Value, keys: &[&str]) -> Value {
    for c in v["cases"].as_array_mut().unwrap() {
        for s in c["surfaces"].as_array_mut().unwrap() {
            for t in s["strips"].as_array_mut().unwrap() {
                for k in keys {
                    assert!(t.as_object_mut().unwrap().remove(*k).is_some(), "{k}");
                }
            }
        }
    }
    v
}

#[test]
fn the_values_are_the_librarys() {
    let dir = runs_dir();
    let (mut cases, mut vortices) = (0, 0);
    for name in ["plane", "bd", "b737", "testdes"] {
        let file = format!("{name}.avl");
        let want = in_process(&dir, name);
        for command in ["solve", "trim"] {
            let run = |elements: &str| {
                json(
                    &dir,
                    &[command, &file, "--json", "-q", "--case=all", elements],
                )
            };
            let v = run("--elements=gamma,force");
            let got = v["cases"].as_array().unwrap();
            assert_eq!(got.len(), want.len(), "{command} {name}");
            for (c, (gamma, force)) in got.iter().zip(&want) {
                let mut at = 0;
                for t in strips(c) {
                    let (g, f) = (bits(&t["gamma"]), t["force"].as_array().unwrap());
                    let n = t["dcp"].as_array().unwrap().len();
                    assert_eq!((g.len(), f.len()), (n, n));
                    for (k, f) in f.iter().enumerate() {
                        let what = format!("{command} {name} {} vortex {}", c["case"], at + k + 1);
                        assert_eq!(g[k], gamma[at + k].to_bits(), "{what}");
                        assert_eq!(bits(f), force[at + k].map(f64::to_bits), "{what}");
                    }
                    at += n;
                }
                assert_eq!(at, gamma.len());
                vortices += at;
                cases += 1;
            }
            let plain = run("--elements");
            assert_eq!(without(v, &["gamma", "force"]), plain, "{command} {name}");
            assert_eq!(run("--elements=dcp"), plain);
            assert_eq!(without(run("--elements=gamma"), &["gamma"]), plain);
            assert_eq!(without(run("--elements=force,dcp"), &["force"]), plain);
        }
    }
    // plane 1, bd 7, b737 1 and testdes 1, through both commands.
    assert_eq!((cases, vortices), (20, 10154));
}

/// T3237: `--elements=normalwash` gives the flow through each control point
/// by its source: the library's numbers, which sum to zero (every row of
/// these four samples holds `V.n`), one list per surface of the case; without
/// it the JSON is `--elements`' own.
#[test]
fn the_normalwash_by_its_source() {
    let dir = runs_dir();
    let (mut points, mut turned, mut of_bodies) = (0, 0, 0);
    for name in ["bd", "supra", "b737", "plane"] {
        let c = volar_io::case::load(&dir.join(format!("{name}.avl"))).unwrap();
        let mesh = Mesh::from_avl(&c.avl, &dir, false).unwrap();
        let file = format!("{name}.avl");
        for command in ["solve", "trim"] {
            let run = |e: &str| json(&dir, &[command, &file, "--json", "-q", "--case=all", e]);
            let v = run("--elements=normalwash");
            for c in v["cases"].as_array().unwrap() {
                let surfaces = c["surfaces"].as_array().unwrap().len();
                let mut rows: Vec<Vec<f64>> = Vec::new();
                for t in strips(c) {
                    let w = &t["normalwash"];
                    let n = t["dcp"].as_array().unwrap().len();
                    let per = w["surfaces"].as_array().unwrap();
                    assert_eq!(per.len(), surfaces, "{name}");
                    let list = |v: &Value| -> Vec<f64> {
                        let v = v.as_array().unwrap();
                        assert_eq!(v.len(), n, "{name}");
                        v.iter().map(|x| x.as_f64().unwrap()).collect()
                    };
                    let mut lists: Vec<Vec<f64>> = per.iter().map(list).collect();
                    lists.extend(["bodies", "onset", "controls"].map(|k| list(&w[k])));
                    rows.extend((0..n).map(|i| lists.iter().map(|l| l[i]).collect()));
                }
                assert_eq!(rows.len(), mesh.vortices.len());
                let peak = rows.iter().flatten().fold(0.0f64, |m, w| m.max(w.abs()));
                assert!(peak > 0.01, "{name}: {peak}");
                for (i, r) in rows.iter().enumerate() {
                    let left: f64 = r.iter().sum();
                    assert!(left.abs() <= 1e-12 * peak, "{name} {i}: {left} of {peak}");
                }
                points += rows.len();
                turned += rows.iter().filter(|r| r[surfaces + 2] != 0.0).count();
                of_bodies += rows.iter().filter(|r| r[surfaces] != 0.0).count();
            }
            // T3258: the case's own `downwash` comes with it (downwash_text.rs).
            let mut v = v;
            for c in v["cases"].as_array_mut().unwrap() {
                assert!(c.as_object_mut().unwrap().remove("downwash").is_some());
            }
            assert_eq!(without(v, &["normalwash"]), run("--elements"), "{name}");
        }
    }
    assert!(points > 10_000, "{points}");
    assert!(turned > 100 && of_bodies > 1000, "{turned} {of_bodies}");
}

/// The table of docs/cli-json.md's section on a tail's downwash: b737's
/// middle strip of `Stab`, averaged along the chord, by source.
#[test]
fn the_pages_table_of_a_tails_downwash() {
    let args = ["solve", "b737.avl", "--json", "-q", "--elements=normalwash"];
    let v = json(&runs_dir(), &args);
    let surfaces = v["cases"][0]["surfaces"].as_array().unwrap();
    let name = |s: &Value| s["name"].as_str().unwrap().to_string();
    let stab = surfaces.iter().find(|s| name(s) == "Stab").unwrap();
    let strips = stab["strips"].as_array().unwrap();
    let w = &strips[strips.len() / 2]["normalwash"];
    let mean = |v: &Value| {
        let v = v.as_array().unwrap();
        let sum: f64 = v.iter().map(|x| x.as_f64().unwrap()).sum();
        (sum / v.len() as f64).to_degrees()
    };
    let from = |start: &str| -> f64 {
        let lists = w["surfaces"].as_array().unwrap();
        let of = surfaces.iter().zip(lists);
        of.filter(|(s, _)| name(s).starts_with(start))
            .map(|(_, l)| mean(l))
            .sum()
    };
    assert_eq!(mean(&w["bodies"]), 0.0);
    let want = [
        mean(&w["onset"]),
        mean(&w["controls"]),
        from("Wing"),
        from("Fuselage"),
        from("Nacelle"),
        from("Stab"),
    ];
    let page = volar_testdata::doc_text("docs/cli-json.md");
    let (_, table) = page.split_once("| From | Angle |\n|---|---|\n").unwrap();
    let rows = table.lines().take_while(|l| l.starts_with('|'));
    let got: Vec<&str> = rows.map(|l| l.split('|').nth(2).unwrap().trim()).collect();
    assert_eq!(got, want.map(|x| format!("{x:.2}")));
}

#[test]
fn volar_loads_lists_the_same_forces() {
    let dir = runs_dir();
    for name in ["plane", "b737"] {
        let file = format!("{name}.avl");
        let v = json(&dir, &["solve", &file, "--json", "-q", "--elements=force"]);
        let got: Vec<Vec<u64>> = strips(&v["cases"][0])
            .flat_map(|t| t["force"].as_array().unwrap())
            .map(bits)
            .collect();
        let loads = json(&dir, &["loads", &file, "--json", "-q"]);
        let loads = loads["loads"].as_array().unwrap();
        let want: Vec<Vec<u64>> = loads
            .iter()
            .filter(|l| l["kind"] == "surface")
            .map(|l| bits(&l["force"]))
            .collect();
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn refusals() {
    let dir = runs_dir();
    for command in ["solve", "trim"] {
        for (args, code, want) in [
            (
                &["--json", "--elements=gamma,lift"][..],
                2,
                "`lift` is not one of dcp, gamma, force, normalwash, pressure",
            ),
            (&["--json", "--elements="], 2, "is not one of dcp"),
            (
                &["--elements=force"],
                1,
                "--elements=gamma,force,pressure adds to the JSON: give --json too\n",
            ),
        ] {
            let out = volar(&dir, &[&[command, "plane.avl"], args].concat());
            assert_eq!(out.status.code(), Some(code), "{command} {args:?}");
            assert!(out.stdout.is_empty());
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(err.contains(want), "{command} {args:?}: {err}");
        }
        // The value needs its `=`: a file after `--elements` stays the file.
        let out = volar(&dir, &[command, "--elements", "plane.avl", "-q"]);
        assert_eq!(out.status.code(), Some(0));
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains("Vortex Strengths (by surface, by strip)"));
    }
}

/// The pressures of `volar pressures --json`, (lower, upper) by vortex.
fn surface_pressures(v: &Value) -> Vec<(Value, Value)> {
    let e = v["elements"].as_array().unwrap().iter().enumerate();
    e.map(|(i, e)| {
        assert_eq!(e["vortex"], i);
        (e["lower"]["cp"].clone(), e["upper"]["cp"].clone())
    })
    .collect()
}

/// T3647: `--elements=pressure` gives the pressures of `volar pressures` at
/// the same state, to the last bit, in every run case, beside the other
/// values, and through `volar trim` with a target.
#[test]
fn the_pressures_on_both_sides() {
    let dir = runs_dir();
    let (mut elements, mut without_number) = (0, 0);
    for name in ["plane", "bd", "b737", "testdes", "vanilla", "d81"] {
        let file = format!("{name}.avl");
        let of = |args: &[&str]| json(&dir, args);
        let v = of(&[
            "solve",
            &file,
            "--json",
            "-q",
            "--case=all",
            "--elements=pressure",
        ]);
        let cases = v["cases"].as_array().unwrap();
        for c in cases {
            let case = format!("--case={}", c["case"]);
            let want = surface_pressures(&of(&["pressures", &file, "--json", "-q", &case]));
            let mut at = 0;
            for t in strips(c) {
                let [lower, upper] =
                    ["lower", "upper"].map(|k| t["pressure"][k].as_array().unwrap());
                let n = t["dcp"].as_array().unwrap().len();
                assert_eq!((lower.len(), upper.len()), (n, n));
                for k in 0..n {
                    let (l, u) = (&lower[k], &upper[k]);
                    assert_eq!(
                        (l, u),
                        (&want[at + k].0, &want[at + k].1),
                        "{name} {case} {at} {k}"
                    );
                    without_number += usize::from(l == "NaN");
                    if let (Some(l), Some(u)) = (l.as_f64(), u.as_f64()) {
                        // Their difference is the vortex's Delta Cp.
                        let d = t["dcp"][k].as_f64().unwrap();
                        assert!((l - u - d).abs() <= 1e-12 * (l.abs() + u.abs()).max(1.0));
                    }
                }
                at += n;
            }
            assert_eq!(at, want.len(), "{name}");
            elements += at;
        }
        let plain = of(&["solve", &file, "--json", "-q", "--case=all", "--elements"]);
        assert_eq!(without(v, &["pressure"]), plain, "{name}");
        let args = |more| [&["trim", &file, "--json", "-q", "--cl=0.4"][..], more].concat();
        let v = of(&args(&["--elements=force,pressure"]));
        let want = surface_pressures(&of(&["pressures", &file, "--json", "-q", "--cl=0.4"]));
        let c = &v["cases"][0];
        let got = strips(c).flat_map(|t| {
            let side = |k: &str| t["pressure"][k].as_array().unwrap().clone();
            side("lower").into_iter().zip(side("upper"))
        });
        assert_eq!(got.collect::<Vec<_>>(), want, "{name} trimmed");
        assert_eq!(
            without(v, &["pressure", "force"]),
            of(&args(&["--elements"]))
        );
    }
    assert!(elements > 7000, "{elements}");
    assert_eq!(without_number, 64);
}

/// T3647: what has no pressures is said once a case, and a model that `volar
/// pressures` refuses still solves.
#[test]
fn pressures_that_are_not_there() {
    let dir = std::env::temp_dir().join(format!("volar-cp-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let part = volar_testdata::workspace_root().join("tests/data/cpoml/files/part-range.avl");
    std::fs::copy(part, dir.join("part.avl")).unwrap();
    for command in ["solve", "trim"] {
        let out = volar(
            &dir,
            &[command, "part.avl", "--json", "-q", "--elements=pressure"],
        );
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(out.status.success());
        assert!(strips(&v["cases"][0]).count() > 1);
        assert!(strips(&v["cases"][0]).all(|t| t["pressure"].is_null() && t["dcp"].is_array()));
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!(
                "volar {command}: warning: run case 1 of part.avl has no surface pressures: only a \
                 part of the airfoils' x range is used on Flap only\n"
            )
        );
        let out = volar(
            &runs_dir(),
            &[command, "d81.avl", "--json", "-q", "--elements=pressure"],
        );
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        let head = format!("volar {command}: warning: run case 1 of d81.avl: no pressures (NaN,");
        assert!(err.starts_with(&head), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        // Not when nobody asks for them.
        let out = volar(
            &runs_dir(),
            &[command, "d81.avl", "--json", "-q", "--elements"],
        );
        assert!(out.stderr.is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
