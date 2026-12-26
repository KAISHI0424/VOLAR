//! T842: `volar mass FILE.mass --apparent` ends the summary with the
//! "Apparent mass, inertia" block of the `.avl` file's configuration (the
//! one beside the mass file, or `--avl FILE`), after AVL's dashed line, as
//! AVL's start-up prints them (avl.f `LOAD`: `MASSHO`, `APPGET`,
//! `APPSHO`).
//!
//! - All 10 samples with a mass file: the output is the plain summary, the
//!   dashed line and `MassFile::apparent_report` of `apparent_mass` built
//!   in this process, byte for byte; with glibc's math library the dashed
//!   line and block equal AVL's log, byte for byte.
//! - `--avl` picks the configuration; mass files with long unit names
//!   print as `tests/data/appsho` holds AVL's blocks.
//! - Without `--apparent` no block; the errors are exact.

use std::path::Path;

use assert_cmd::Command;
use volar_geom::apparent::apparent_mass;
use volar_geom::mesh::Mesh;
use volar_io::mass::read_mass_file;
use volar_testdata::{GLIBC_MATH, outputs_dir, runs_dir, sample_cases, workspace_root};

const RULE: &str = " - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - -\n";

fn volar(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn stdout(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// VOLAR's block for the configuration `avl` in `dir` with the mass file
/// `mass` there.
fn block(dir: &Path, avl: &str, mass: &Path) -> String {
    let bytes = std::fs::read(dir.join(avl)).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).unwrap();
    let mesh = Mesh::from_avl(&file, dir, latin1).unwrap();
    let m = read_mass_file(mass).unwrap();
    let a = apparent_mass(&mesh, m.length_unit.value);
    m.apparent_report(&a.mass, &a.inertia)
}

/// AVL's start-up log of `case` from the dashed line after the mass
/// summary to the apparent inertia's Izz line.
fn avl_tail(case: &str) -> Option<String> {
    let log = std::fs::read_to_string(outputs_dir().join(case).join("avl.log"))
        .unwrap()
        .replace("\r\n", "\n");
    let start = log.find(RULE)?;
    let rest = &log[start..];
    let izz = rest.find(" Apparent mass, inertia\n").unwrap();
    let izz = izz + rest[izz..].find("\n           Izz ").unwrap() + 1;
    let end = izz + rest[izz..].find('\n').unwrap() + 1;
    Some(rest[..end].to_string())
}

#[test]
fn every_sample_with_a_mass_file() {
    let dir = runs_dir();
    let mut checked = Vec::new();
    for case in sample_cases() {
        let mass = format!("{case}.mass");
        if !dir.join(&mass).is_file() {
            continue;
        }
        let summary = stdout(&dir, &["mass", &mass]);
        assert!(!summary.contains("Apparent"), "{case}");
        let got = stdout(&dir, &["mass", &mass, "--apparent"]);
        let want_block = block(&dir, &format!("{case}.avl"), &dir.join(&mass));
        assert_eq!(got, format!("{summary}{RULE}{want_block}"), "{case}");
        // The same with --avl naming the file beside it.
        assert_eq!(
            stdout(
                &dir,
                &["mass", &mass, "--avl", &format!("{case}.avl"), "--apparent"]
            ),
            got,
            "{case}"
        );
        let avl = avl_tail(&case).unwrap();
        assert_eq!(avl.lines().count(), 10, "{case}");
        if GLIBC_MATH {
            assert!(got.ends_with(&avl), "{case}:\n{got}\nAVL:\n{avl}");
        } else {
            // Off glibc the round-off entries may print other noise
            // (volar-geom's apparent_report test); the labels and units
            // stay AVL's.
            let label = |t: &str| -> Vec<String> {
                t.lines()
                    .map(|l| l.split('|').next().unwrap().to_string())
                    .collect()
            };
            let tail: String = got[got.len() - avl.len().min(got.len())..].to_string();
            assert_eq!(label(&tail), label(&avl), "{case}");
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

#[test]
fn avl_picks_the_configuration_and_long_units_print_as_avl() {
    let dir = runs_dir();
    // supra's mass file around b737's configuration.
    let got = stdout(
        &dir,
        &["mass", "supra.mass", "--avl", "b737.avl", "--apparent"],
    );
    let summary = stdout(&dir, &["mass", "supra.mass", "--avl", "b737.avl"]);
    let want = format!(
        "{summary}{RULE}{}",
        block(&dir, "b737.avl", &dir.join("supra.mass"))
    );
    assert_eq!(got, want);
    assert_ne!(
        got,
        stdout(&dir, &["mass", "supra.mass", "--apparent"]),
        "the configuration matters"
    );

    let data = workspace_root().join("tests/data");
    let units = data.join("avl-quirks/mass-units");
    for m in ["n33_inertia_33_bytes", "n36_long_mass_unit"] {
        let mass = format!("{m}.mass");
        let got = stdout(
            &units,
            &[
                "mass",
                &mass,
                "--avl",
                "../latin1-mass/c02_ascii.avl",
                "--apparent",
            ],
        );
        let avl = std::fs::read_to_string(data.join(format!("appsho/c02_ascii-{m}.txt")))
            .unwrap()
            .replace("\r\n", "\n");
        let want = block(
            &data.join("avl-quirks/latin1-mass"),
            "c02_ascii.avl",
            &units.join(&mass),
        );
        assert!(got.ends_with(&format!("{RULE}{want}")), "{m}");
        if GLIBC_MATH {
            assert!(
                got.ends_with(&format!("{RULE}{avl}")),
                "{m}:\n{got}\nAVL:\n{avl}"
            );
        }
    }
}

#[test]
fn errors_are_exact() {
    let units = workspace_root().join("tests/data/avl-quirks/mass-units");
    let out = volar(&units, &["mass", "n30_inertia_30_bytes.mass", "--apparent"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar mass: --apparent needs the configuration: no n30_inertia_30_bytes.avl beside \
         n30_inertia_30_bytes.mass; give --avl FILE\n"
    );

    let bytes = std::fs::read(runs_dir().join("plane.mass")).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(["mass", "-", "--apparent"])
        .write_stdin(bytes.clone())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar mass: --apparent needs the configuration: give --avl FILE (the mass file comes \
         from standard input)\n"
    );
    // From stdin with --avl: as from the file.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(["mass", "-", "--avl", "plane.avl", "--apparent"])
        .write_stdin(bytes)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let from_file = stdout(&runs_dir(), &["mass", "plane.mass", "--apparent"]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), from_file);

    let out = volar(
        &runs_dir(),
        &["mass", "plane.mass", "--avl", "no-such.avl", "--apparent"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("volar mass: can't read no-such.avl: ")
    );

    let out = volar(&runs_dir(), &["mass", "plane.mass", "--by-surface"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("required arguments were not provided:\n  --apparent\n")
    );
    // The same reasons in the JSON.
    let out = volar(
        &runs_dir(),
        &[
            "mass",
            "plane.mass",
            "--avl",
            "no-such.avl",
            "--apparent",
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let message = v["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("can't read no-such.avl: "), "{v}");
}

/// T3117: `--by-surface` adds each surface's share after AVL's block, which
/// stays as it is; the b737's fuselage strips, and bd, whose surfaces have
/// images. The last line's pitch and yaw are docs/dynamics.md's 13.8 % and
/// 13.0 %.
#[test]
fn the_share_of_each_surface() {
    let head = "
 Share of each surface (VOLAR's own; an image counts with its surface)

                                              myy      mzz      Ixx      Iyy      Izz
";
    let dir = runs_dir();
    for (name, table) in [
        (
            "b737",
            " Wing                                        0.1 %   10.3 %   37.2 %   11.0 %    0.1 %
 Stab                                        0.1 %    3.2 %    2.5 %   11.2 %    0.3 %
 Fin                                         2.7 %    0.0 %    3.5 %    0.0 %    8.9 %
 Fuselage H                                  0.0 %   83.2 %   25.4 %   75.6 %    0.0 %
 Fuselage V Bottom                          35.4 %    0.0 %    9.2 %    0.0 %   28.6 %
 Fuselage V Top                             58.8 %    0.0 %   16.4 %    0.0 %   60.2 %
 Nacelle                                     3.0 %    3.3 %    5.8 %    2.2 %    1.9 %

 all, over the airplane's own                1.2 %    1.3 %    2.1 %   13.8 %   10.6 %
",
        ),
        (
            "bd",
            " WING                                       42.6 %   95.2 %   99.7 %   24.3 %    0.8 %
 Horizontal tail                             0.0 %    4.8 %    0.2 %   75.7 %    0.0 %
 Vertical tail                              57.4 %    0.0 %    0.1 %    0.0 %   99.2 %

 all, over the airplane's own                1.2 %   16.0 %   36.4 %   13.0 %    3.3 %
",
        ),
    ] {
        let mass = format!("{name}.mass");
        let plain = stdout(&dir, &["mass", &mass, "--apparent"]);
        let got = stdout(&dir, &["mass", &mass, "--apparent", "--by-surface"]);
        assert_eq!(got, format!("{plain}{head}{table}"), "{name}");
    }
    // Strips that all lie in y = 0 have no `mzz`, and massless items no
    // share of the airplane's: dashes, not NaN.
    let own = std::env::temp_dir().join(format!("volar-mass-shares-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&own).unwrap();
    let fin = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nFin\n2 1 2 1\n\
               SECTION\n1 0 0 1 0\nSECTION\n1 0 1 1 0\n";
    std::fs::write(own.join("fin.avl"), fin).unwrap();
    std::fs::write(own.join("fin.mass"), "0 0 0 0 1 1 1\n").unwrap();
    let got = stdout(&own, &["mass", "fin.mass", "--apparent", "--by-surface"]);
    let table = got.split(head).nth(1).unwrap();
    assert_eq!(
        table,
        " Fin                                       100.0 %        -  100.0 %        -  100.0 %\n"
    );
    let _ = std::fs::remove_dir_all(&own);
}

/// `--json --apparent`: the block's numbers in full, each surface's own,
/// which add up to them, and nothing else changed.
#[test]
fn the_json_has_the_shares() {
    let dir = runs_dir();
    for case in ["b737", "bd", "plane", "supra"] {
        let mass = format!("{case}.mass");
        let json = |more: &[&str]| -> serde_json::Value {
            let text = stdout(&dir, &[&["mass", &mass, "--json"], more].concat());
            serde_json::from_str(&text).unwrap()
        };
        let mut got = json(&["--apparent"]);
        assert_eq!(got, json(&["--apparent", "--by-surface"]));
        let apparent = got.as_object_mut().unwrap().remove("apparent").unwrap();
        assert_eq!(got, json(&[]), "{case}");

        let bytes = std::fs::read(dir.join(format!("{case}.avl"))).unwrap();
        let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
        let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
        let m = read_mass_file(&dir.join(&mass)).unwrap();
        let a = apparent_mass(&mesh, m.length_unit.value);
        let rho = m.density.value;
        let surfaces = apparent["surfaces"].as_array().unwrap();
        let names: Vec<_> = surfaces
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        let want: Vec<_> = file.surfaces.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, want, "{case}");
        for (group, key, k, l, sign) in [
            ("mass", "mxx", 0, 0, 1.0),
            ("mass", "myy", 1, 1, 1.0),
            ("mass", "mzz", 2, 2, 1.0),
            ("mass", "mxy", 0, 1, 1.0),
            ("mass", "mxz", 0, 2, 1.0),
            ("mass", "myz", 1, 2, 1.0),
            ("inertia", "ixx", 0, 0, 1.0),
            ("inertia", "iyy", 1, 1, 1.0),
            ("inertia", "izz", 2, 2, 1.0),
            ("inertia", "ixy", 0, 1, -1.0),
            ("inertia", "ixz", 0, 2, -1.0),
            ("inertia", "iyz", 1, 2, -1.0),
        ] {
            let of = |v: &serde_json::Value| v[group][key].as_f64().unwrap();
            let tensor = if group == "mass" { a.mass } else { a.inertia };
            assert_eq!(of(&apparent), sign * tensor[k][l] * rho, "{case} {key}");
            let sum: f64 = surfaces.iter().map(of).sum();
            let peak = (0..3).fold(0.0, |p: f64, i| p.max(tensor[i][i])) * rho;
            assert!((sum - of(&apparent)).abs() <= 1e-12 * peak, "{case} {key}");
        }
    }
}
