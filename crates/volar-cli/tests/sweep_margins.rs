//! T3155: the `margin(Cm_q)` columns of a sweep file, how many times its value
//! a derivative of the modes' system has left where a mode turns unstable as it
//! shrinks: at each place of the center of gravity the numbers are those of
//! `volar modes --cg X --margins 1,0`, and a column that can't be had is
//! refused on its line.

use std::path::{Path, PathBuf};

use serde_json::Value;
use volar_dyn::eigen::Derivative;
use volar_io::sweep::MARGIN_DERIVATIVES;
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str], code: i32) -> (String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {err}");
    (String::from_utf8(out.stdout).unwrap(), err)
}

/// The sample `name`'s files, but those that end in `not`, in a folder of their own.
fn sample(tag: &str, name: &str, not: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-margins-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let file = p.file_name().unwrap().to_str().unwrap().to_string();
        if (file.starts_with(name) || file.ends_with(".dat")) && !file.ends_with(not) {
            std::fs::copy(&p, d.join(file)).unwrap();
        }
    }
    d
}

fn write(dir: &Path, model: &str, values: &str, output: &str) {
    let text = format!(
        "[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\npath = \"X_cg\"\nvalues = {values}\n\n\
         [output]\n{output}\n"
    );
    std::fs::write(dir.join("s.toml"), text).unwrap();
}

#[test]
fn the_names_are_those_of_the_margins() {
    let names: Vec<String> = Derivative::all().iter().map(|d| d.name()).collect();
    assert_eq!(names, MARGIN_DERIVATIVES);
}

/// Every derivative at every place, against `volar modes` there.
#[test]
fn each_place_has_the_margins_of_volar_modes() {
    let all: Vec<String> = MARGIN_DERIVATIVES
        .iter()
        .map(|d| format!("\"margin({d})\""))
        .collect();
    let (mut found, mut turned) = (0, 0);
    for (model, places) in [
        ("plane.avl", &[0.0, 0.4, 0.46, 0.5][..]),
        ("bd.avl", &[3.0, 3.4, 3.9]),
        ("supra.avl", &[3.0, 3.3]),
    ] {
        let d = sample(&model[..2], model.trim_end_matches("avl"), " ");
        // A mode column and one of the airplane between them.
        let columns = format!(
            "columns = [\"CL\", {}, \"phugoid.re\", {}]",
            all[..20].join(", "),
            all[20..].join(", ")
        );
        write(&d, model, &format!("{places:?}"), &columns);
        let csv = volar(&d, &["sweep", "s.toml", "-q"], 0).0;
        let mut lines = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
        let head = lines.next().unwrap();
        // They stand together after the mode columns.
        let first = head.iter().position(|c| *c == "margin(CX_u)").unwrap();
        assert_eq!(head[first - 1], "phugoid.re");
        assert_eq!(head[first + 36], "error");
        for (x, row) in places.iter().zip(lines) {
            assert_eq!(row.last(), Some(&""), "{model} {x}");
            let cg = format!("--cg={x}");
            let args = [
                "modes",
                model,
                "--case=1",
                "--json",
                "-q",
                &cg,
                "--margins=1,0",
            ];
            let v: Value = serde_json::from_str(&volar(&d, &args, 0).0).unwrap();
            let margins = v["cases"][0]["margins"].as_array().unwrap();
            // The columns are those of the derivatives; the mass and the
            // inertias follow them in the program's list (T3834).
            assert_eq!(margins.len(), 40);
            let (margins, masses) = margins.split_at(36);
            assert!(
                masses
                    .iter()
                    .all(|m| !MARGIN_DERIVATIVES.contains(&m["derivative"].as_str().unwrap())),
                "{masses:?}"
            );
            for (k, m) in margins.iter().enumerate() {
                let name = format!("margin({})", m["derivative"].as_str().unwrap());
                assert_eq!(head[first + k], name);
                let got: f64 = row[first + k].parse().unwrap();
                match (m["scale"].as_f64(), m["turns"].as_str()) {
                    (Some(want), Some("unstable")) => {
                        found += 1;
                        assert!(
                            (got - want).abs() <= 1e-9 * want,
                            "{model} {x} {name}: {got} {want}"
                        );
                    }
                    (scale, turns) => {
                        turned += usize::from(turns == Some("stable"));
                        assert!(
                            got.is_nan(),
                            "{model} {x} {name}: {got} {scale:?} {turns:?}"
                        );
                    }
                }
            }
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    assert!(found > 40 && turned > 0, "{found} {turned}");
}

/// What docs/sweep.md says of plane's pitch damping.
#[test]
fn the_page_has_planes_numbers() {
    let d = sample("page", "plane.", " ");
    write(
        &d,
        "plane.avl",
        "[0.0, 0.4, 0.46, 0.5]",
        "columns = [\"margin(Cm_q)\"]",
    );
    let csv = volar(&d, &["sweep", "s.toml", "-q"], 0).0;
    std::fs::remove_dir_all(d).unwrap();
    let left: Vec<String> = (csv.lines().skip(1))
        .map(|l| l.split(',').nth_back(1).unwrap().parse::<f64>().unwrap())
        .map(|m| format!("{m:.2}"))
        .collect();
    let [a, b, c, none] = &left[..] else {
        panic!("{left:?}")
    };
    assert_eq!(none, "NaN");
    let page = volar_testdata::doc_text("docs/sweep.md");
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let words = format!(
        "pitch damping can go to {a} times its value with the center of gravity at 0, to {b} \
         times at 0.4 and to {c} times at 0.46, and behind the neutral point, at 0.5,"
    );
    assert!(page.contains(&words), "{words}");
}

#[test]
fn what_cannot_be_had_is_refused_on_its_line() {
    let d = sample("bad", "plane.", " ");
    let said = |output: &str| {
        write(&d, "plane.avl", "[0.2]", output);
        let (out, err) = volar(&d, &["sweep", "s.toml"], 1);
        assert!(out.is_empty(), "{out}");
        err.lines().last().unwrap().to_string()
    };
    let there = "(there are CX, CY, CZ, Cl, Cm and Cn by u, v, w, p, q and r: CX_u to Cn_r)";
    for name in ["Cm_a", "cm_q", "Cmq", "CZ"] {
        let err = said(&format!("columns = [\"margin({name})\"]"));
        let start = format!(
            "volar sweep: line 9: column `margin({name})`: no derivative is named `{name}` {there}"
        );
        assert!(err.starts_with(&start), "{err}");
    }
    assert!(said("columns = [\"margin(cm_q)\"]").ends_with("; did you mean `Cm_q`?"));
    // The system must be AVL's own, as for `volar modes --margins`.
    for key in ["approximate", "rate_terms"] {
        for output in [
            format!("columns = [\"CL\", \"margin(Cm_q)\"]\n{key} = true"),
            format!("{key} = true\ncolumns = [\"margin(Cm_q)\"]"),
        ] {
            let line = 9 + output.lines().position(|l| l.starts_with(key)).unwrap();
            assert_eq!(
                said(&output),
                format!(
                    "volar sweep: line {line}: `{key} = true` can't go with the column `margin(Cm_q)`"
                )
            );
        }
        // Turned off, or without such a column, it can.
        for output in [
            format!("columns = [\"margin(Cm_q)\"]\n{key} = false"),
            format!("columns = [\"phugoid.re\"]\n{key} = true"),
        ] {
            write(&d, "plane.avl", "[0.2]", &output);
            volar(&d, &["sweep", "s.toml"], 0);
        }
    }
    let empty = said("columns = [\"margin()\"]");
    assert!(
        empty.contains("line 9: [output] column `margin()` is none of CL, "),
        "{empty}"
    );
    assert!(
        empty.contains(", margin(CX_u) to margin(Cn_r) and the mode columns "),
        "{empty}"
    );
    std::fs::remove_dir_all(d).unwrap();

    let d = sample("massless", "plane.", ".mass");
    write(
        &d,
        "plane.avl",
        "[0.2]",
        "columns = [\"CL\", \"margin(Cm_q)\"]",
    );
    let err = volar(&d, &["sweep", "s.toml"], 1).1;
    assert_eq!(
        err.lines().last().unwrap(),
        "volar sweep: line 9: mode column `margin(Cm_q)` needs a mass file (the system's mass and inertia)"
    );
    std::fs::remove_dir_all(d).unwrap();
}
