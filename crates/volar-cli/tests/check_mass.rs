//! T298: `volar check NAME.avl` also reads `NAME.mass` beside it, as AVL's
//! `LOAD` does: its warnings (`NAME.mass:<line>: warning: ...`, as `volar
//! mass` prints them) and one summary line, after the `.avl` report and
//! before the `.run` file's lines; `--json` gets a `mass` object (checked
//! in check_json.rs and json_schema.rs).
//!
//! - Every sample with a mass file: the summary line is exact (the mass and
//!   C.G. of `MassFile::properties` to six significant digits, in the named
//!   units) and agrees with `volar mass`'s G-format numbers.
//! - Scenario folders: a short row gives its warning; zero total mass is
//!   named; no `.mass` file, no lines.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_io::mass::read_mass_file;
use volar_testdata::{runs_dir, sample_cases};

fn check(dir: &Path, file: &str) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["check", file])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{file}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// `v` to six significant digits, written short.
fn six(v: f64) -> String {
    let r: f64 = format!("{v:.5e}").parse().unwrap();
    if r == 0.0 { "0".into() } else { format!("{r}") }
}

#[test]
fn every_sample_with_a_mass_file() {
    let dir = runs_dir();
    let mut checked = Vec::new();
    for case in sample_cases() {
        let avl = format!("{case}.avl");
        let mass = format!("{case}.mass");
        let out = check(&dir, &avl);
        let lines: Vec<&str> = out.lines().collect();
        let mine: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| l.starts_with(&format!("{mass}:")))
            .collect();
        if !dir.join(&mass).is_file() {
            assert!(mine.is_empty(), "{case}");
            continue;
        }
        let m = read_mass_file(&dir.join(&mass)).unwrap();
        assert!(m.warnings.is_empty(), "{case}");
        let p = m.properties().unwrap();
        let n = m.items.len();
        let want = format!(
            "{mass}: mass {} {}, C.G. {} {} {} {}, {n} item{}, 0 warnings",
            six(p.mass),
            m.mass_unit.unit,
            six(p.cg[0]),
            six(p.cg[1]),
            six(p.cg[2]),
            m.length_unit.unit,
            if n == 1 { "" } else { "s" }
        );
        assert_eq!(mine, [want.as_str()], "{case}");
        // Right after the .avl report (its `loaded` line), before the run
        // file's lines.
        let at = lines.iter().position(|l| *l == want).unwrap();
        // Between the two a note: b737's and d81's on their COMPONENT
        // (T2761), the others' on the wing's wake near the tail (T2675).
        assert_eq!(lines[at - 1], volar_cli::check::NOTES_LINE, "{case}");
        let one = ["b737", "d81"].contains(&&*case);
        let note = if one { "all " } else { "the wake of " };
        assert!(
            lines[at - 2].starts_with(&format!("{avl}: note: {note}")),
            "{case}"
        );
        assert!(
            lines[at - 3].starts_with(&format!("{avl}: loaded, ")),
            "{case}"
        );
        if let Some(next) = lines.get(at + 1) {
            assert!(next.starts_with(&format!("{case}.run: ")), "{case}: {next}");
        }
        // `volar mass` prints the same mass and C.G. (G12.4).
        let report = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["mass", &mass])
            .output()
            .unwrap();
        let report = String::from_utf8(report.stdout).unwrap();
        let unit_line = |label: &str| -> Vec<f64> {
            let l = report.lines().rfind(|l| l.starts_with(label)).unwrap();
            l.split('=')
                .nth(1)
                .unwrap()
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect()
        };
        let close = |a: f64, b: f64| (a - b).abs() <= 5e-4 * a.abs().max(b.abs()) + 1e-12;
        assert!(close(unit_line(" Mass")[0], p.mass), "{case}");
        for (g, c) in unit_line(" C.G.").iter().zip(p.cg) {
            assert!(close(*g, c), "{case}: {g} {c}");
        }
        checked.push(case);
    }
    assert_eq!(
        checked,
        [
            "allegro", "b737", "bd", "bd2", "bdc", "plane", "supergee", "supra", "supra0", "suprad"
        ]
    );
}

fn scenario(mass: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-check-mass-{}-{}",
        volar_testdata::test_id(),
        mass.len()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("plane.avl"), dir.join("plane.avl")).unwrap();
    std::fs::write(dir.join("plane.mass"), mass).unwrap();
    dir
}

#[test]
fn scenarios() {
    // A row with too few numbers: AVL takes the rest as 0.
    let dir = scenario(
        "Lunit = 1.0 ft\nMunit = 1.0 slug\nTunit = 1.0 s\n 0.1773 0.02463 0.  0.2239   1.350   \
         0.7509  2.095\n 0.5 1.0\n",
    );
    let out = check(&dir, "plane.avl");
    let tail: Vec<&str> = out.lines().rev().take(7).collect();
    assert_eq!(
        tail,
        [
            "plane.mass: note: no `rho` line: AVL takes an air density of 1 slug/ft^3, and `MSET` \
             writes it into the run cases",
            "plane.mass: note: no `g` line: AVL takes a gravity of 1 ft/s^2, and `MSET` writes it \
             into the run cases",
            "plane.mass: mass 0.6773 slug, C.G. 0.744673 0 0.0586114 ft, 2 items, 1 warning",
            "plane.mass:5: warning: only 2 of mass, x, y, z given: the rest are 0, as in AVL",
            volar_cli::check::NOTES_LINE,
            "plane.avl: note: the wake of WING passes 0.367 from STAB, inside its vortex cores \
             (radius up to 1.47), so the downwash there depends on the mesh; strips of WING no \
             wider than 0.18 or `CORE` 0 0.51 1 keep them apart",
            "plane.avl: loaded, 5 surfaces and 0 bodies (images included), 0 warnings",
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();

    // Zero total mass: no C.G.
    let dir = scenario("Lunit = 1.0 ft\nMunit = 1.0 slug\n 0 1 0 0\n");
    let out = check(&dir, "plane.avl");
    assert_eq!(
        out.lines().nth_back(2).unwrap(),
        "plane.mass: mass 0, so AVL gets no C.G. (1 item, 0 warnings)"
    );
    std::fs::remove_dir_all(&dir).unwrap();

    // No unit lines: AVL's default unit names.
    let dir = scenario(" 2 1 0 0\n 2 3 0 0\n");
    let out = check(&dir, "plane.avl");
    assert_eq!(
        out.lines().last().unwrap(),
        "plane.mass: mass 4 Munit, C.G. 2 0 0 Lunit, 2 items, 0 warnings"
    );
    std::fs::remove_dir_all(&dir).unwrap();

    // No mass file: no lines (vanilla has none beside it).
    assert!(!runs_dir().join("vanilla.mass").exists());
    let out = check(&runs_dir(), "vanilla.avl");
    assert!(!out.contains("vanilla.mass"), "{out}");
}

/// T3858: a file that names its units and leaves `g`, `rho` or both out gets
/// a note for each, in the text and in the JSON's `mass.not_set`.
#[test]
fn a_missing_gravity_or_density_is_noted() {
    let units = "Lunit = 1 m\nMunit = 1 kg\nTunit = 1 s\n";
    let row = " 2 1 0 0\n";
    let note = |name: &str| match name {
        "g" => {
            "no `g` line: AVL takes a gravity of 1 m/s^2, and `MSET` writes it into the run cases"
        }
        _ => {
            "no `rho` line: AVL takes an air density of 1 kg/m^3, and `MSET` writes it into the run cases"
        }
    };
    for (set, missing) in [
        ("", &["g", "rho"][..]),
        ("g = 9.81\n", &["rho"]),
        ("rho = 1.225\n", &["g"]),
        ("g = 9.81\nrho = 1.225\n", &[]),
    ] {
        for (head, missing) in [(units, missing), ("", &[])] {
            let dir = scenario(&format!("{head}{set}{row}"));
            let out = check(&dir, "plane.avl");
            let notes: Vec<&str> = (out.lines())
                .filter_map(|l| l.strip_prefix("plane.mass: note: "))
                .collect();
            let want: Vec<&str> = missing.iter().map(|n| note(n)).collect();
            assert_eq!(notes, want, "{head:?} {set:?}");
            let json = Command::cargo_bin("volar")
                .unwrap()
                .current_dir(&dir)
                .args(["check", "--json", "plane.avl"])
                .output()
                .unwrap();
            let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
            let got = json["mass"].get("not_set");
            let want: Vec<serde_json::Value> = (missing.iter())
                .map(|n| serde_json::json!({"name": n, "message": note(n)}))
                .collect();
            if want.is_empty() {
                assert_eq!(got, None, "{head:?} {set:?}");
            } else {
                assert_eq!(got, Some(&want.into()), "{head:?} {set:?}");
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}

/// T3935: a row with a mass whose inertias no solid body has gets a note on its
/// line, in the text and in the JSON's `mass.odd_inertias` and `volar mass
/// --json`'s; the numbers are those after the `*` and `+` lines. None for a row
/// at the limit, or one without a mass or with a negative one.
#[test]
fn a_row_with_the_inertias_of_no_body_is_noted() {
    let dir = scenario(
        "# mass x y z Ixx Iyy Izz\n 2 1 0 0 1 2 3\n 2 1 0 0 3 1 1\n 0 0 0 0 9 0 0\n -1 0 0 0 0 9 0\n\
         * 1 1 1 1 1 1 10\n 2 1 0 0 1 2 0.3\n 2 1 0 0 1 2 3\n+ 0 0 0 0 -5\n 1 1 0 0 1 2 0.3\n",
    );
    let why =
        ", which no body's is: are two of them exchanged, or is one missing or in other units?";
    let want = [
        (3, format!("Ixx 3 is over Iyy + Izz = 2{why}")),
        (8, format!("Izz 30 is over Ixx + Iyy = 3{why}")),
        (
            10,
            "Ixx is -4, but no body has a negative moment of inertia".into(),
        ),
    ];
    let out = check(&dir, "plane.avl");
    let notes: Vec<&str> = (out.lines())
        .filter(|l| l.starts_with("plane.mass:") && l.contains(": note: "))
        .collect();
    let lines = want
        .iter()
        .map(|(n, m)| format!("plane.mass:{n}: note: {m}"));
    assert_eq!(notes, lines.collect::<Vec<_>>());
    let want: serde_json::Value = (want.iter())
        .map(|(n, m)| serde_json::json!({"line": n, "message": m}))
        .collect();
    let json = |args: &[&str]| -> serde_json::Value {
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(&dir).args(args).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    };
    assert_eq!(
        json(&["check", "--json", "plane.avl"])["mass"]["odd_inertias"],
        want
    );
    assert_eq!(
        json(&["mass", "--json", "plane.mass"])["odd_inertias"],
        want
    );
    std::fs::remove_dir_all(&dir).unwrap();
    // AVL's own samples have none: bd's largest is 1.9 % over.
    for name in ["bd", "b737", "plane", "supra"] {
        let out = check(&runs_dir(), &format!("{name}.avl"));
        assert!(!out.contains("no body"), "{name}: {out}");
    }
}
