//! T917: `--design NAME=VAL` sets a design variable (AVL's `DELDES`) for
//! `volar solve`, `derivs`, `hinge`, `shear` and `trim`.
//!
//! - supra's case 1 (trimmed by EXEC from a fresh session) and testdes's
//!   default case (direct), each design variable at 1 and -1: `volar
//!   solve`'s FT and `--listing st` equal `SolvedState::text_with_designs`
//!   of the same solve with that `DELDES`, built in this process, byte for
//!   byte, and differ from the solve at zero.
//! - derivs, hinge, shear and trim print what `solve --listing st|hm|vm`
//!   and `solve` print with the same `--design`; JSON gives the value.
//! - An unknown name lists the design variables (exit code 1); a
//!   malformed value is clap's error (exit code 2).

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;
use volar_aero::{
    AxisOptions, Listing, Session, SolvedState, TRIM_ITERATIONS, case_constraints, exec,
    operating_point, solve,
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

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `volar` with `args`: exit code 0, no warning on stderr, stdout.
fn stdout(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        text(&out.stderr)
    );
    // T3963: and the note about supra's wing in two panels with its shear.
    let err = text(&out.stderr);
    let joints = (err.lines())
        .filter(|l| l.contains(": Outer Wing goes on from the tip of Inner Wing at "))
        .count();
    let want = usize::from(args[..2] == ["shear", "supra.avl"]);
    assert_eq!(
        (joints, err.lines().count()),
        (want, want),
        "{args:?}: {err}"
    );
    text(&out.stdout)
}

/// FT and ST of run case 1 of `name` with `DELDES` = `deldes`, from a
/// fresh solve (or EXEC's trim) in this process; and the design names.
fn in_process(dir: &Path, name: &str, deldes: &[f64]) -> (String, String) {
    let path = dir.join(format!("{name}.avl"));
    let case = volar_io::case::load(&path).unwrap();
    let file = &case.avl;
    let bytes = std::fs::read(&path).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let mesh = Mesh::from_avl(file, dir, latin1).unwrap();
    assert_eq!(mesh.n_designs, deldes.len());
    let axes = AxisOptions::default();
    let n = file.control_names().len();
    let (point, solution) = match operating_point(&case.run, &file.header, n, 0, axes) {
        Ok(point) => {
            let solution = solve(file, &mesh, &point, deldes).unwrap();
            (point, solution)
        }
        Err(volar_aero::DirectError::Trimmed { .. }) => {
            let rc = case_constraints(&case.run, &file.header, n, 0).unwrap();
            let start = Session::new().start(&rc, n);
            let t = exec(
                file,
                &mesh,
                &rc.icon,
                &rc.conval,
                &start,
                deldes,
                TRIM_ITERATIONS,
                axes,
                rc.xyz_ref,
            )
            .unwrap();
            (t.point, t.solution)
        }
        Err(e) => panic!("{name}: {e}"),
    };
    let state = SolvedState {
        case: &case,
        mesh: &mesh,
        point: &point,
        solution: &solution,
        run_case: 0,
        axes,
    };
    (
        state.text_with_designs(Listing::Ft, deldes),
        state.text_with_designs(Listing::St, deldes),
    )
}

fn design_names(dir: &Path, name: &str) -> Vec<String> {
    let case = volar_io::case::load(&dir.join(format!("{name}.avl"))).unwrap();
    case.avl
        .design_names()
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

#[test]
fn each_design_variable_at_plus_and_minus_one() {
    let dir = runs_dir();
    let mut checked = 0;
    for name in ["supra", "testdes"] {
        let file = format!("{name}.avl");
        let names = design_names(&dir, name);
        assert!(!names.is_empty(), "{name}");
        let (ft0, st0) = in_process(&dir, name, &vec![0.0; names.len()]);
        assert_eq!(stdout(&dir, &["solve", &file]), ft0, "{name}");
        for (i, d) in names.iter().enumerate() {
            for value in [1.0, -1.0] {
                let mut deldes = vec![0.0; names.len()];
                deldes[i] = value;
                let (ft, st) = in_process(&dir, name, &deldes);
                let arg = format!("{d}={value}");
                assert_eq!(
                    stdout(&dir, &["solve", &file, "--design", &arg]),
                    ft,
                    "{name} {arg}"
                );
                assert_eq!(
                    stdout(&dir, &["solve", &file, "--design", &arg, "--listing", "st"]),
                    st,
                    "{name} {arg}"
                );
                // The design moves the solution and prints its value.
                assert_ne!(ft, ft0, "{name} {arg}");
                assert_ne!(st, st0, "{name} {arg}");
                let line = format!("   {d:<16}= {:>9.5}", value);
                assert!(
                    ft.lines().any(|l| l.starts_with(&line)),
                    "{name} {arg}: {line:?} not in\n{ft}"
                );
                checked += 1;
            }
        }
    }
    // supra's one (twist) and testdes's five, each at 1 and -1.
    assert_eq!(checked, 12);
}

#[test]
fn every_command_takes_it() {
    let dir = runs_dir();
    for (file, arg) in [("supra.avl", "twist=-2.5"), ("testdes.avl", "Des3=0.5")] {
        let listing = |l: &str| stdout(&dir, &["solve", file, "--design", arg, "--listing", l]);
        assert_eq!(
            stdout(&dir, &["derivs", file, "--design", arg]),
            listing("st"),
            "{file}"
        );
        assert_eq!(
            stdout(&dir, &["hinge", file, "--design", arg]),
            listing("hm"),
            "{file}"
        );
        assert_eq!(
            stdout(&dir, &["shear", file, "--design", arg]),
            listing("vm"),
            "{file}"
        );
        let ft = stdout(&dir, &["solve", file, "--design", arg]);
        let trim = stdout(&dir, &["trim", file, "--design", arg]);
        assert!(trim.ends_with(&ft), "{file}:\n{trim}");
        // JSON carries the value.
        let json: serde_json::Value =
            serde_json::from_str(&stdout(&dir, &["solve", file, "--design", arg, "--json"]))
                .unwrap();
        let (name, value) = arg.split_once('=').unwrap();
        let designs = json["cases"][0]["designs"].as_array().unwrap();
        let d = designs.iter().find(|d| d["name"] == name).unwrap();
        assert_eq!(
            d["deflection"].as_f64(),
            Some(value.parse().unwrap()),
            "{file}"
        );
        assert!(
            designs
                .iter()
                .filter(|d| d["name"] != name)
                .all(|d| d["deflection"].as_f64() == Some(0.0)),
            "{file}"
        );
    }
}

#[test]
fn later_values_win_and_others_stay_zero() {
    let dir = runs_dir();
    assert_eq!(
        stdout(
            &dir,
            &[
                "solve",
                "testdes.avl",
                "--design",
                "Des2=3",
                "--design",
                "Des2=1"
            ]
        ),
        stdout(&dir, &["solve", "testdes.avl", "--design", "Des2=1"])
    );
    assert_eq!(
        stdout(&dir, &["solve", "testdes.avl", "--design", "Des2=0"]),
        stdout(&dir, &["solve", "testdes.avl"])
    );
}

#[test]
fn bad_designs_get_exact_messages() {
    let dir = runs_dir();
    for (args, want) in [
        (
            vec!["solve", "supra.avl", "--design", "twst=1"],
            "volar solve: --design twst=1: supra.avl has no design variable named \"twst\" \
             (its design variables: twist); did you mean `twist`?\n",
        ),
        (
            vec!["derivs", "testdes.avl", "--design", "des1=1"],
            "volar derivs: --design des1=1: testdes.avl has no design variable named \"des1\" \
             (its design variables: Des1, Des2, Des3, Des4, Des5); did you mean `Des1`?\n",
        ),
        (
            vec!["hinge", "vanilla.avl", "--design", "twist=1"],
            "volar hinge: --design twist=1: vanilla.avl has no design variable named \"twist\" \
             (it has none)\n",
        ),
    ] {
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(text(&out.stderr), want, "{args:?}");
    }
    for (value, msg) in [
        (
            "twist",
            "must be NAME=VAL (a design variable name and its value)",
        ),
        (
            "=1",
            "must be NAME=VAL: the design variable name is missing",
        ),
        ("twist=x", "must be NAME=VAL: \"x\" is not a finite number"),
        (
            "twist=nan",
            "must be NAME=VAL: \"nan\" is not a finite number",
        ),
    ] {
        for sub in ["solve", "derivs", "hinge", "shear", "trim"] {
            let arg = format!("--design={value}");
            let out = volar(&dir, &[sub, "supra.avl", &arg]);
            assert_eq!(out.status.code(), Some(2), "{sub} {value}");
            let err = text(&out.stderr);
            assert!(
                err.contains(&format!(
                    "invalid value '{value}' for '--design <NAME=VAL>': {msg}"
                )),
                "{sub} {value}: {err}"
            );
        }
    }
}
