//! T3963: `volar shear` says where a surface goes on from the tip of another,
//! and what the inner surface's curve leaves out there.
//!
//! - supra.avl (an inner and an outer panel, 2.5 degrees of dihedral): the
//!   loads at the inner root are both panels' own and the outer shear times the
//!   inner panel's length, worked out of the stations of `--json` to 1e-12.
//! - The note has the JSON's numbers, for the image in a sideslip only; `-q`
//!   and `--json` print none. AVL's listing itself stays as it is.
//! - Three panels: the joints hand over all that is outside them, and the root
//!   loads come to those of the same wing in one surface as the strips get finer.
//! - None at a winglet, where three surfaces meet, at a gap, on a ring of
//!   surfaces and on AVL's samples without such a wing.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_io::text::six_digits;
use volar_testdata::runs_dir;

/// What `volar shear` prints with `args`.
fn shear(dir: &Path, args: &[&str]) -> (String, String) {
    let mut c = Command::cargo_bin("volar").unwrap();
    let out = (c.current_dir(dir).arg("shear").args(args))
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
    (String::from_utf8(out.stdout).unwrap(), err)
}

/// The first case of `volar shear --json`.
fn case(dir: &Path, args: &[&str]) -> Value {
    let (out, err) = shear(dir, &[&["--json"], args].concat());
    assert_eq!(err, "", "{args:?}");
    let v: Value = serde_json::from_str(&out).unwrap();
    v["cases"][0].clone()
}

/// The numbers `key` of the joints.
fn of(case: &Value, key: &str) -> Vec<f64> {
    let joints = case["joints"].as_array().unwrap();
    joints.iter().map(|j| j[key].as_f64().unwrap()).collect()
}

/// The shear and the moment at the root of the surface `name`.
fn root(case: &Value, name: &str) -> (f64, f64) {
    let all = case["surfaces"].as_array().unwrap();
    let s = all.iter().find(|s| s["name"] == *name).unwrap();
    let root = &s["stations"][0];
    (
        root["shear"].as_f64().unwrap(),
        root["moment"].as_f64().unwrap(),
    )
}

fn near(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs(), "{what}: {a}, {b}");
}

/// A folder of this test's own.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-shear-joints-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const SUPRA: [&str; 3] = ["supra.avl", "--case=5", "--load-factor=7"];

#[test]
fn the_inner_root_gets_what_the_outer_panel_hands_over() {
    let runs = runs_dir();
    let v = case(&runs, &[&SUPRA[..], &["--beta=3"]].concat());
    // The inner panel: 31.5 inches of span, its z scaled by 0.0437.
    let along = 31.5_f64.hypot(31.5 * 0.0437) / 133.86;
    assert_eq!(v["joints"].as_array().unwrap().len(), 2);
    for (k, half) in ["", " (YDUP)"].into_iter().enumerate() {
        let (inner, outer) = (format!("Inner Wing{half}"), format!("Outer Wing{half}"));
        let j = &v["joints"][k];
        assert_eq!(
            (&j["inner"], &j["outer"]),
            (&inner.as_str().into(), &outer.as_str().into())
        );
        let (own, over) = (root(&v, &inner), root(&v, &outer));
        let side = if k == 0 { 1.0 } else { -1.0 };
        near(of(&v, "y")[k], side * 2.0 * 31.5 / 133.86, 1e-12, "y");
        assert_eq!((of(&v, "shear")[k], of(&v, "moment")[k]), over);
        assert!(side * over.1 > 0.0);
        near(of(&v, "root_shear")[k], own.0 + over.0, 1e-12, "shear");
        let want = own.1 + over.1 + side * over.0 * along;
        near(of(&v, "root_moment")[k], want, 1e-12, "moment");
    }
}

#[test]
fn the_note_has_the_numbers_of_the_json() {
    let runs = runs_dir();
    let note = |v: &Value, k: usize| {
        let j = &v["joints"][k];
        let [inner, outer] = ["inner", "outer"].map(|key| j[key].as_str().unwrap());
        let n = |key: &str| six_digits(j[key].as_f64().unwrap());
        format!(
            "volar shear: note: run case 5 of supra.avl: {outer} goes on from the tip of {inner} at \
             2Y/Bref = {}, and the curve of {inner} leaves out what it hands over there; with it \
             the root of {inner} has Vz/(q*Sref) = {} and Mx/(q*Bref*Sref) = {}\n",
            n("y"),
            n("root_shear"),
            n("root_moment")
        )
    };
    let level = case(&runs, &SUPRA);
    let (listing, err) = shear(&runs, &SUPRA);
    assert_eq!(err, note(&level, 0));
    let quiet = shear(&runs, &[&SUPRA[..], &["-q"]].concat());
    assert_eq!(quiet, (listing.clone(), String::new()));
    assert!(!listing.contains("goes on"));
    let slip = [&SUPRA[..], &["--beta=3"]].concat();
    let v = case(&runs, &slip);
    assert_eq!(shear(&runs, &slip).1, note(&v, 0) + &note(&v, 1));
}

/// A `SURFACE` of the one component (else AVL's vortex cores weaken what the
/// panels do to each other) with its sections at `ends` (y and z) and the chords there.
fn surface(name: &str, strips: usize, ends: [[f64; 2]; 2], chords: [f64; 2]) -> String {
    let mut s = format!("SURFACE\n{name}\n4 1.0 {strips} 0.0\nCOMPONENT\n1\n");
    for ([y, z], chord) in ends.into_iter().zip(chords) {
        write!(s, "SECTION\n0.0 {y:.12} {z:.12} {chord:.12} 2.0\n").unwrap();
    }
    s
}

/// A model of half a wing and its mirror image in the flow (`iYsym` 1).
fn half(surfaces: &[String]) -> String {
    format!(
        "half\n0.0\n1 0 0.0\n10.0 1.0 10.0\n0 0 0\n{}",
        surfaces.concat()
    )
}

#[test]
fn three_panels_are_one_wing() {
    let d = folder("three");
    // The order of the surfaces in the file doesn't matter.
    let panels = [
        surface("Tip", 20, [[4.0, 0.0], [5.0, 0.0]], [1.0, 1.0]),
        surface("Root", 40, [[0.0, 0.0], [2.0, 0.0]], [1.0, 1.0]),
        surface("Mid", 40, [[2.0, 0.0], [4.0, 0.0]], [1.0, 1.0]),
    ];
    std::fs::write(d.join("three.avl"), half(&panels)).unwrap();
    let v = case(&d, &["three.avl", "--alpha=4"]);
    let names: Vec<[&str; 2]> = (v["joints"].as_array().unwrap().iter())
        .map(|j| ["inner", "outer"].map(|k| j[k].as_str().unwrap()))
        .collect();
    assert_eq!(names, [["Root", "Mid"], ["Mid", "Tip"]]);
    // Each from the one outside it, by hand.
    let [tip, mid, inner] = ["Tip", "Mid", "Root"].map(|n| root(&v, n));
    let at_mid = (mid.0 + tip.0, mid.1 + tip.1 + tip.0 * 0.2);
    let at_root = (inner.0 + at_mid.0, inner.1 + at_mid.1 + at_mid.0 * 0.2);
    for (key, want) in [
        ("shear", [at_mid.0, tip.0]),
        ("moment", [at_mid.1, tip.1]),
        ("root_shear", [at_root.0, at_mid.0]),
        ("root_moment", [at_root.1, at_mid.1]),
    ] {
        for (got, want) in of(&v, key).into_iter().zip(want) {
            near(got, want, 1e-12, key);
        }
    }
    // The same strips in one surface. AVL starts every curve with no load at
    // the tip, so each joint misses a quarter of a strip's load: half as much
    // with twice the strips.
    let short = |strips: usize| {
        let panels = [
            surface("Root", 2 * strips, [[0.0, 0.0], [2.0, 0.0]], [1.0, 1.0]),
            surface("Mid", 2 * strips, [[2.0, 0.0], [4.0, 0.0]], [1.0, 1.0]),
            surface("Tip", strips, [[4.0, 0.0], [5.0, 0.0]], [1.0, 1.0]),
        ];
        let wing = [[0.0, 0.0], [5.0, 0.0]];
        let one = [surface("Wing", 5 * strips, wing, [1.0, 1.0])];
        std::fs::write(d.join("three.avl"), half(&panels)).unwrap();
        std::fs::write(d.join("one.avl"), half(&one)).unwrap();
        let v = case(&d, &["three.avl", "--alpha=4"]);
        let whole = case(&d, &["one.avl", "--alpha=4"]);
        assert!(whole["joints"].is_null());
        let whole = root(&whole, "Wing");
        let (shear, moment) = (of(&v, "root_shear")[0], of(&v, "root_moment")[0]);
        // The inner curve alone has less than half of the moment.
        assert!(root(&v, "Root").1 < 0.5 * whole.1);
        [1.0 - shear / whole.0, 1.0 - moment / whole.1]
    };
    for (coarse, fine) in short(10).into_iter().zip(short(20)) {
        assert!(coarse > 0.0 && coarse < 0.015, "{coarse}");
        assert!((coarse / fine - 2.0).abs() < 0.1, "{coarse}, {fine}");
    }
}

#[test]
fn no_joint_where_no_wing_goes_on() {
    let d = folder("none");
    let wing = |to: f64| surface("Wing", 8, [[0.0, 0.0], [to, 0.0]], [1.0, 1.0]);
    let after = |name: &str, degrees: f64, from: f64| {
        let (s, c) = degrees.to_radians().sin_cos();
        surface(name, 4, [[from, 0.0], [from + c, s]], [1.0, 1.0])
    };
    // Surfaces in a ring, 9 degrees apart.
    let ring: Vec<String> = (0..40)
        .map(|k| {
            let at = |k: usize| {
                let (s, c) = (f64::from(k as u32 % 40) * 9.0).to_radians().sin_cos();
                [5.0 * s, -5.0 * c]
            };
            surface(&format!("R{k}"), 1, [at(k), at(k + 1)], [1.0, 1.0])
        })
        .collect();
    let models: [(&str, Vec<String>, usize); 6] = [
        ("flat", vec![wing(4.0), after("Out", 9.9, 4.0)], 1),
        ("bent", vec![wing(4.0), after("Winglet", 10.1, 4.0)], 0),
        ("down", vec![wing(4.0), after("Winglet", -60.0, 4.0)], 0),
        (
            "fork",
            vec![wing(4.0), after("A", 5.0, 4.0), after("B", -5.0, 4.0)],
            0,
        ),
        ("gap", vec![wing(4.0), after("Out", 0.0, 4.001)], 0),
        ("ring", ring, 0),
    ];
    for (name, surfaces, joints) in models {
        let text = half(&surfaces).replace("\n1 0 0.0\n", "\n0 0 0.0\n");
        let file = format!("{name}.avl");
        std::fs::write(d.join(&file), text).unwrap();
        let v = case(&d, &[&file, "--alpha=2"]);
        let found = v["joints"].as_array().map_or(0, Vec::len);
        assert_eq!(found, joints, "{name}");
        let notes = shear(&d, &[&file, "--alpha=2"]).1;
        assert_eq!(
            notes.matches("goes on from the tip of").count(),
            joints,
            "{name}: {notes}"
        );
    }
    for sample in ["vanilla.avl", "bd.avl", "plane.avl", "allegro.avl"] {
        assert!(case(&runs_dir(), &[sample])["joints"].is_null(), "{sample}");
    }
    // b737's wing stands on the fuselage's lifting surface; its fin hands over
    // only round-off without a sideslip, and is noted with one.
    let notes = |beta: &str| {
        let err = shear(&runs_dir(), &["b737.avl", beta]).1;
        let all = err.lines().filter(|l| l.contains(" goes on "));
        all.map(|l| {
            l.split(": ")
                .nth(3)
                .unwrap()
                .split(" at ")
                .next()
                .unwrap()
                .to_owned()
        })
        .collect::<Vec<_>>()
    };
    let wing = "Wing goes on from the tip of Fuselage H".to_owned();
    assert_eq!(notes("--beta=0"), std::slice::from_ref(&wing));
    let with_slip = notes("--beta=2");
    assert!(with_slip.contains(&wing));
    assert!(with_slip.contains(&"Fin goes on from the tip of Fuselage V Top".to_owned()));
}
