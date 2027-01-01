//! T3961: the `shear(SURFACE)` and `bending(SURFACE)` columns of a sweep file.
//!
//! - Each is the number of the largest size among those that `volar shear
//!   --json` has for the surface and its image at that row's state, bit for
//!   bit and with its sign: on b737 in a pull-up over the center of gravity,
//!   on bd (inches) over a wing's twist with a new span, in a sideslip, where
//!   the halves differ, and with `fast`.
//! - A name without a surface is refused as `downwash(...)`'s is.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::runs_dir;

/// What `volar` prints with `args`, which it ends with the exit code `code`.
fn volar(dir: &Path, args: &[&str], code: i32) -> (String, String) {
    let mut c = Command::cargo_bin("volar").unwrap();
    let out = c.current_dir(dir).args(args).output().unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {err}");
    (String::from_utf8(out.stdout).unwrap(), err)
}

/// The sample files of the model `name`, in a folder of their own.
fn model(tag: &str, names: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-sweep-bending-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for n in names {
        std::fs::copy(runs_dir().join(n), dir.join(n)).unwrap();
    }
    dir
}

const B737: [&str; 4] = ["b737.avl", "b737.run", "b737.mass", "a1.dat"];
const BD: [&str; 8] = [
    "bd.avl",
    "bd.run",
    "bd.mass",
    "fuseBD.dat",
    "ag35.dat",
    "ag36.dat",
    "ag37.dat",
    "ag38.dat",
];

/// The CSV's cells of the column `name`.
fn column(csv: &str, name: &str) -> Vec<f64> {
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let k = head.iter().position(|h| *h == name).unwrap();
    (lines)
        .map(|l| {
            let cells: Vec<&str> = l.split(',').collect();
            assert_eq!(*cells.last().unwrap(), "", "{l}");
            cells[k].parse().unwrap()
        })
        .collect()
}

/// The largest in size of the numbers `key` that `volar shear --json ARGS` has
/// for `surface` and its image, and that of each half.
fn largest(dir: &Path, args: &[&str], surface: &str, key: &str) -> (f64, Vec<f64>) {
    let all = [&["shear", "--json"][..], args].concat();
    let v: Value = serde_json::from_str(&volar(dir, &all, 0).0).unwrap();
    let of = |list: &[f64]| {
        (list.iter().copied())
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap()
    };
    let surfaces = v["cases"][0]["surfaces"].as_array().unwrap();
    let image = format!("{surface} (YDUP)");
    let halves: Vec<f64> = (surfaces.iter())
        .filter(|s| s["name"] == *surface || s["name"] == *image)
        .map(|s| {
            let stations = s["stations"].as_array().unwrap();
            assert!(stations.len() > 3);
            let along: Vec<f64> = (stations.iter())
                .map(|x| x[key].as_f64().unwrap())
                .collect();
            // AVL gives the moments of the left half the other sign.
            let y = |key: &str| s[key].as_f64().unwrap();
            let left = y("y_min") + y("y_max") < 0.0;
            assert_eq!(left, !s["image_of"].is_null());
            if left && key == "moment" {
                -of(&along)
            } else {
                of(&along)
            }
        })
        .collect();
    assert!(!halves.is_empty(), "{surface}");
    (of(&halves), halves)
}

#[test]
fn every_row_is_the_shear_commands() {
    let d = model("b737", &B737);
    let surfaces = ["Wing", "Stab", "Fin"];
    let columns = surfaces.map(|s| format!("\"shear({s})\", \"bending({s})\""));
    for fast in [false, true] {
        std::fs::write(
            d.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"b737.avl\"\nload_factor = 2.5\nfast = {fast}\n\n\
                 [[parameter]]\npath = \"X_cg\"\nvalues = [60, 65.2686]\n\n\
                 [output]\ncolumns = [{}]\n",
                columns.join(", ")
            ),
        )
        .unwrap();
        let csv = volar(&d, &["sweep", "s.toml", "-q"], 0).0;
        for (row, cg) in ["--cg=60", "--cg=65.2686"].into_iter().enumerate() {
            let args = [cg, "--load-factor=2.5", "b737.avl"];
            for s in surfaces {
                for (name, key) in [("shear", "shear"), ("bending", "moment")] {
                    let (want, _) = largest(&d, &args, s, key);
                    let got = column(&csv, &format!("{name}({s})"))[row];
                    // The fast way's own rounding, as of every other column.
                    let tol = if fast {
                        1e-9 * want.abs().max(1e-3)
                    } else {
                        0.0
                    };
                    assert!(
                        (got - want).abs() <= tol,
                        "{name}({s}) {cg} {fast}: {got}, {want}"
                    );
                }
            }
        }
        // A pull-up bends the wing up, 2.5 times the weight near enough.
        let wing = column(&csv, "bending(Wing)");
        assert!(wing.iter().all(|m| *m > 0.09), "{wing:?}");
    }
}

#[test]
fn a_sideslip_takes_the_half_that_bends_more() {
    let d = model("bd", &BD);
    let text = std::fs::read_to_string(d.join("bd.avl")).unwrap();
    for (values, sign) in [("[8]", 1.0), ("[-8]", -1.0)] {
        std::fs::write(
            d.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"bd.avl\"\n\n[[parameter]]\npath = \"beta\"\nvalues = {values}\n\n\
                 [[parameter]]\npath = \"Bref\"\nvalues = [100, 150]\n\n\
                 [output]\ncolumns = [\"bending(WING)\", \"shear(WING)\", \"bending(Vertical tail)\"]\n"
            ),
        )
        .unwrap();
        let csv = volar(&d, &["sweep", "s.toml", "-q"], 0).0;
        for (row, bref) in ["100", "150"].into_iter().enumerate() {
            // The reference lengths stand in the line after the symmetry planes.
            let mut lines: Vec<String> = text.lines().map(String::from).collect();
            let at = (lines.iter())
                .position(|l| l.trim_start().starts_with("Sref") || l.contains("Sref"))
                .unwrap();
            let k = (at..lines.len())
                .find(|&k| {
                    lines[k]
                        .split_whitespace()
                        .next()
                        .is_some_and(|w| w.parse::<f64>().is_ok())
                })
                .unwrap();
            let mut words: Vec<&str> = lines[k].split_whitespace().take(3).collect();
            words[2] = bref;
            lines[k] = words.join(" ");
            std::fs::write(d.join("m.avl"), lines.join("\n") + "\n").unwrap();
            let beta = format!("--beta={}", 8.0 * sign);
            let args = [&beta, "--run=bd.run", "--mass=bd.mass", "m.avl"];
            for (column_, surface, key) in [
                ("bending(WING)", "WING", "moment"),
                ("shear(WING)", "WING", "shear"),
                ("bending(Vertical tail)", "Vertical tail", "moment"),
            ] {
                let (want, halves) = largest(&d, &args, surface, key);
                assert_eq!(column(&csv, column_)[row], want, "{column_} {beta} {bref}");
                if surface == "WING" {
                    assert_eq!(halves.len(), 2);
                    // Both halves of the wing bend up.
                    assert!(halves.iter().all(|h| *h > 0.0), "{halves:?}");
                    assert!((halves[0] / halves[1] - 1.0).abs() > 0.01, "{halves:?}");
                }
            }
        }
    }
}

#[test]
fn a_surface_it_has_not_is_refused() {
    let d = model("no", &B737);
    for column in ["shear(Wng)", "bending(Wng)"] {
        std::fs::write(
            d.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"b737.avl\"\n\n[[parameter]]\npath = \"X_cg\"\nvalues = [65]\n\n\
                 [output]\ncolumns = [\"{column}\"]\n"
            ),
        )
        .unwrap();
        for command in ["sweep", "check"] {
            let (out, err) = volar(&d, &[command, "s.toml"], 1);
            assert_eq!(out, "");
            let want = format!(
                "volar {command}: line 9: column `{column}`: no surface is named `Wng` (the model has Wing, "
            );
            assert!(err.starts_with(&want), "{err}");
            assert!(err.ends_with("; did you mean `Wing`?\n"), "{err}");
        }
    }
}
