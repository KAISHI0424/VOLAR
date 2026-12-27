//! T3272: `volar derivs --by-surface`: each derivative as the parts that the
//! surfaces and bodies add.
//!
//! - bd, b737, testdes (a design variable) and vanilla, ST and SM: the JSON's
//!   parts are named after the `.avl` file's surfaces and then its bodies, and
//!   add up to the case's own derivatives, controls and designs;
//! - the text is the listing without the option, then a table per coefficient
//!   whose every cell is the JSON's number, and the table in the recipe;
//! - T3275: the neutral point without each part, from the parts' `CLa` and
//!   `Cma`, and how far the part moves it; none is left without testdes's wing;
//! - without the option neither changes; `--body` is refused with it.

use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{doc_text, runs_dir};

fn volar(args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(args)
        .output()
        .unwrap()
}

fn text(args: &[&str]) -> String {
    let out = volar(args);
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn case(args: &[&str]) -> Value {
    let args = [args, &["--json"]].concat();
    serde_json::from_str::<Value>(&text(&args)).unwrap()["cases"][0].take()
}

/// The numbers of an object of derivatives, `name` left out.
fn numbers(o: &Value) -> Vec<(String, f64)> {
    let o = o.as_object().unwrap().iter();
    o.filter_map(|(k, v)| Some((k.clone(), v.as_f64()?)))
        .collect()
}

const SAMPLES: [(&str, &[&str]); 4] = [
    (
        "bd.avl",
        &["WING", "Horizontal tail", "Vertical tail", "Fuse pod"],
    ),
    (
        "b737.avl",
        &[
            "Wing",
            "Stab",
            "Fin",
            "Fuselage H",
            "Fuselage V Bottom",
            "Fuselage V Top",
            "Nacelle",
        ],
    ),
    ("testdes.avl", &["WING"]),
    ("vanilla.avl", &["Wing", "H-stab", "V-stab"]),
];

#[test]
fn the_parts_add_up_to_the_case() {
    for (file, names) in SAMPLES {
        for flags in [&["--by-surface"][..], &["--by-surface", "--mixed"]] {
            let c = case(&[&["derivs", file, "-q"], flags].concat());
            let parts = c["by_surface"].as_array().unwrap();
            let got: Vec<&str> = parts.iter().map(|p| p["name"].as_str().unwrap()).collect();
            assert_eq!(got, names, "{file}");
            let bodies = parts.iter().filter(|p| p["kind"] == "body").count();
            assert_eq!(bodies, usize::from(file == "bd.avl"), "{file}");
            let check = |own: &Value, of: &dyn Fn(&Value) -> Value, skip: &[&str]| {
                for (key, want) in numbers(own) {
                    if skip.contains(&key.as_str()) {
                        continue;
                    }
                    let each = parts.iter().map(|p| of(p)[&key].as_f64().unwrap());
                    let (sum, size) = each.fold((0.0, 1.0), |(s, a), v| (s + v, a + v.abs()));
                    let off: f64 = sum - want;
                    assert!(off.abs() < 1e-12 * size, "{file} {key}: {sum} {want}");
                }
            };
            check(&c["derivatives"], &|p| p["derivatives"].clone(), &[]);
            for list in ["controls", "designs"] {
                let own = c[list].as_array().unwrap();
                for (k, one) in own.iter().enumerate() {
                    assert!(parts.iter().all(|p| p[list][k]["name"] == one["name"]));
                    check(one, &|p| p[list][k].clone(), &["CDff", "e"]);
                }
                assert!(
                    parts
                        .iter()
                        .all(|p| p[list].as_array().unwrap().len() == own.len())
                );
            }
        }
    }
}

/// The number as a cell of the tables shows it.
fn cell(v: &Value) -> String {
    let v = v.as_f64().unwrap();
    format!("{:.6}", if v.abs() < 5e-7 { 0.0 } else { v })
}

#[test]
fn the_tables_show_the_jsons_numbers() {
    for (file, _) in SAMPLES {
        for (mixed, titles) in [
            (&[][..], ["CL", "CY", "CD", "Cl'", "Cm", "Cn'"]),
            (&["--mixed"][..], ["CL", "CY", "CD", "Cl", "Cm", "Cn"]),
        ] {
            let plain = [&["derivs", file, "-q"], mixed].concat();
            let with = [&plain[..], &["--by-surface"]].concat();
            let (listing, long, c) = (text(&plain), text(&with), case(&with));
            assert!(!listing.contains("by surface"));
            let mut without = c.clone();
            without
                .as_object_mut()
                .unwrap()
                .remove("by_surface")
                .unwrap();
            assert_eq!(without, case(&plain), "{file}");

            let added = long.strip_prefix(&listing).unwrap();
            let mut tables = added.split("\n\n");
            let head = tables.next().unwrap();
            assert!(head.contains(" Derivatives by surface of run case 1 (per radian"));
            let variables: Vec<&Value> = (c["controls"].as_array().unwrap().iter())
                .chain(c["designs"].as_array().unwrap())
                .collect();
            for title in titles {
                let table = tables.next().unwrap_or_else(|| panic!("{file} {title}"));
                let mut lines = table.lines();
                let first = lines.next().unwrap();
                let names = variables.iter().map(|v| v["name"].as_str().unwrap());
                let angles = [title, "alpha", "beta", "pb/2V", "qc/2V", "rb/2V"];
                let want: Vec<&str> = angles.into_iter().chain(names).collect();
                assert_eq!(first.split_whitespace().collect::<Vec<_>>(), want);
                let key = title.trim_end_matches('\'');
                let row = |of: &Value, name: &str| -> String {
                    let slopes = ["a", "b", "p", "q", "r"];
                    let mut cells: Vec<String> = slopes
                        .iter()
                        .map(|s| cell(&of["derivatives"][format!("{key}{s}")]))
                        .collect();
                    for list in ["controls", "designs"] {
                        cells.extend(of[list].as_array().unwrap().iter().map(|v| cell(&v[key])));
                    }
                    format!("{name} {}", cells.join(" "))
                };
                let mut want: Vec<String> = (c["by_surface"].as_array().unwrap().iter())
                    .map(|p| row(p, p["name"].as_str().unwrap()))
                    .collect();
                want.push(row(&c, "all of them"));
                let got: Vec<String> = lines
                    .map(|l| {
                        assert_eq!(l.len(), first.len(), "{file} {title}");
                        l.split_whitespace().collect::<Vec<_>>().join(" ")
                    })
                    .collect();
                assert_eq!(got, want, "{file} {title}");
            }
            let shifts = tables.next().unwrap();
            assert_eq!(tables.next(), None);
            check_shifts(file, shifts, &c);
            if file == "b737.avl" && mixed.is_empty() {
                let page = doc_text("docs/cli-recipes.md");
                let yaw = added.split("\n\n").nth(6).unwrap();
                assert!(yaw.starts_with("  Cn'"));
                assert!(page.contains(&format!("```text\n{yaw}\n```\n")));
                assert!(page.contains(&format!("```text\n{shifts}```\n")));
            }
        }
    }
}

/// The block of the neutral point: each part's row from the case's `CLa` and
/// `Cma` without the part's, and the JSON's number.
fn check_shifts(file: &str, block: &str, c: &Value) {
    let header = volar_io::case::load(&runs_dir().join(file))
        .unwrap()
        .avl
        .header;
    let cref = header.cref_used();
    let of = |v: &Value, key: &str| v["derivatives"][key].as_f64().unwrap();
    let whole = c["neutral_point"].as_f64().unwrap();
    let xref = whole + cref * of(c, "Cma") / of(c, "CLa");
    let mut lines = block.lines();
    let first = lines.next().unwrap();
    assert!(
        first.starts_with(&format!("  Neutral point {whole:.6}: ")),
        "{first}"
    );
    lines.next().unwrap();
    for part in c["by_surface"].as_array().unwrap() {
        let row = lines.next().unwrap();
        let name = part["name"].as_str().unwrap();
        let cells = row.trim_start().strip_prefix(name).unwrap();
        let lift = of(c, "CLa") - of(part, "CLa");
        let Some(got) = part["neutral_point_without"].as_f64() else {
            assert!(part["neutral_point_without"].is_null() && file == "testdes.avl");
            assert!(lift.abs() < 1e-9, "{lift}");
            assert_eq!(cells.trim(), "no lift slope is left without it");
            continue;
        };
        let want = xref - cref * (of(c, "Cma") - of(part, "Cma")) / lift;
        assert!(
            (got - want).abs() < 1e-9 * want.abs().max(1.0),
            "{file} {name}: {got} {want}"
        );
        let cells: Vec<f64> = cells
            .split_whitespace()
            .map(|x| x.parse().unwrap())
            .collect();
        let moved = whole - got;
        for (cell, (value, digit)) in
            cells
                .iter()
                .zip([(got, 1e-6), (moved, 1e-6), (100.0 * moved / cref, 1e-2)])
        {
            assert!(
                (cell - value).abs() < 0.51 * digit,
                "{file} {name}: {cell} {value}"
            );
        }
        assert_eq!(cells.len(), 3);
    }
    assert_eq!(lines.next(), None);
}

#[test]
fn it_does_not_go_with_the_body_axes() {
    let out = volar(&["derivs", "bd.avl", "--by-surface", "--body"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.contains("'--by-surface' cannot be used with '--body'"),
        "{err}"
    );
}
