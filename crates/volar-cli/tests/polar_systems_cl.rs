//! T1383: `volar_cli::dynamics::polar_systems` keeps each trimmed case's
//! strip cl (`spanload_rows`' `cl`) and Mach number for the critical Mach
//! checks: test.avl with test.polars (its run file at Mach 0 and at Mach
//! 0.5), each strip's cl equals `volar solve --polars --json`'s for the
//! same case bit for bit (the same trim from a fresh session) and the Mach
//! number is the case's; the session (no polars) systems carry none.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_aero::polar::{read_side_file, unit_scales};
use volar_cli::dynamics::{Loaded, Outcome, polar_systems, session_systems};
use volar_geom::mesh::Mesh;
use volar_testdata::{runs_dir, workspace_root};

fn scratch(tag: &str, mach: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-polar-cl-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(data.join("test.run")).unwrap();
    let old = " Mach      =   0.00000";
    assert!(run.contains(old));
    std::fs::write(
        d.join("test.run"),
        run.replace(old, &format!(" Mach      =   {mach}")),
    )
    .unwrap();
    d
}

fn loaded(d: &Path) -> Loaded {
    let case = volar_io::case::load(&d.join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, d, false).unwrap();
    Loaded {
        file: case.avl,
        mesh,
        run: case.run,
        run_name: "test.run".into(),
        unitl: None,
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    }
}

fn solve_cl(d: &Path) -> Vec<f64> {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(d)
        .args([
            "solve",
            "test.avl",
            "--polars",
            "test.polars",
            "--json",
            "-q",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut cl = Vec::new();
    for s in v["cases"][0]["surfaces"].as_array().unwrap() {
        for strip in s["strips"].as_array().unwrap() {
            cl.push(strip["cl"].as_f64().unwrap());
        }
    }
    cl
}

#[test]
fn polar_systems_keep_the_strip_cl() {
    for (tag, mach) in [("m0", "0.00000"), ("m5", "0.50000")] {
        let d = scratch(tag, mach);
        let l = loaded(&d);
        let text = std::fs::read_to_string(d.join("test.polars")).unwrap();
        let span = read_side_file(&text, &l.file, &d).unwrap();
        let scales = unit_scales(None).unwrap();
        let out = polar_systems(&l, &[1], (&span, scales)).unwrap();
        let Outcome::System(cs) = &out[0].1 else {
            panic!("case 1 trims")
        };
        let (cl, m) = cs.strip_cl.as_ref().unwrap();
        assert_eq!(m.to_bits(), mach.parse::<f64>().unwrap().to_bits());
        assert_eq!(cl.len(), l.mesh.strips.len());
        let want = solve_cl(&d);
        assert_eq!(
            cl.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            want.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            "Mach {mach}"
        );
        let plain = session_systems(&l, &[1]).unwrap();
        let Outcome::System(cs) = &plain[0].1 else {
            panic!("case 1 trims")
        };
        assert!(cs.strip_cl.is_none());
        std::fs::remove_dir_all(d).unwrap();
    }
}
