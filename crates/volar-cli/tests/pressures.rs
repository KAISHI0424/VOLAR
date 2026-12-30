//! T2799: `volar pressures`, the pressures on the real upper and lower
//! surfaces as a command.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-pressures-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn volar(dir: &Path, sub: &str, avl: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg(sub)
        .arg(avl)
        .args(args)
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn numbers(line: &str) -> Option<Vec<f64>> {
    let n = line.len() / 23;
    if 23 * n != line.len() || n < 6 {
        return None;
    }
    (0..n)
        .map(|k| line[23 * k..23 * (k + 1)].trim().parse().ok())
        .collect()
}

/// `--format avl` is the `cpoml.dat` AVL 3.52 wrote after `X` on the
/// same run case.
#[test]
fn it_is_avls_file() {
    let dir = scratch("avl");
    let mut elements = 0;
    for name in ["vanilla", "bd", "plane", "supra", "allegro", "bdc"] {
        let avl = runs_dir().join(format!("{name}.avl"));
        let ours = text(&volar(
            &dir,
            "pressures",
            &avl,
            &["--quiet", "--format", "avl"],
        ));
        let want = workspace_root().join(format!("tests/data/cpoml/{name}.dat"));
        let want = std::fs::read_to_string(want).unwrap();
        assert_eq!(ours.lines().count(), want.lines().count(), "{name}");
        for (k, (g, w)) in ours.lines().zip(want.lines()).enumerate() {
            let at = format!("{name}, line {}", k + 1);
            let Some(w) = numbers(w) else {
                assert_eq!(g, w, "{at}");
                continue;
            };
            let g = numbers(g).expect(&at);
            assert_eq!(g.len(), w.len(), "{at}");
            for (g, w) in g.iter().zip(&w) {
                assert!((g - w).abs() <= 1e-11 * w.abs().max(1.0), "{at}: {g} {w}");
            }
            elements += usize::from(w.len() == 8);
        }
    }
    assert_eq!(elements, 2434);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The CSV has a row per vortex element in the order of `volar loads`, with
/// the numbers of AVL's file (its two pressures the right way round: the
/// higher one is below where the element lifts).
#[test]
fn the_csv_rows_go_with_the_loads() {
    let dir = scratch("csv");
    let avl = runs_dir().join("vanilla.avl");
    let state = ["--quiet", "--alpha", "4", "--beta=-3", "--mach", "0.3"];
    let with = |more: &[&'static str]| [&state[..], more].concat();
    let csv = text(&volar(&dir, "pressures", &avl, &state));
    let rows = |t: &str| -> Vec<Vec<String>> {
        t.lines()
            .map(|l| l.split(',').map(str::to_owned).collect())
            .collect()
    };
    let r = rows(&csv);
    assert_eq!(
        r[0].join(","),
        "surface,strip,vortex,x_lo,y_lo,z_lo,x_up,y_up,z_up,cp_lo,cp_up"
    );
    let file = text(&volar(&dir, "pressures", &avl, &with(&["--format", "avl"])));
    let mut printed: Vec<Vec<f64>> = file
        .lines()
        .filter_map(numbers)
        .filter(|v| v.len() == 8)
        .collect();
    let l = rows(&text(&volar(&dir, "loads", &avl, &state)));
    let l: Vec<_> = l.iter().filter(|l| l[0] == "surface").collect();
    assert_eq!((r.len() - 1, l.len(), printed.len()), (294, 294, 294));
    let mut lift = 0.0;
    for (r, l) in r[1..].iter().zip(&l) {
        assert_eq!(r[..3], l[1..4]);
        let v: Vec<f64> = r[3..].iter().map(|n| n.parse().unwrap()).collect();
        // AVL's file has the two pressures swapped.
        let row = [v[0], v[3], v[1], v[4], v[2], v[5], v[7], v[6]];
        // The file has 16 digits.
        let near = |p: &Vec<f64>| p.iter().zip(&row).all(|(a, b)| (a - b).abs() < 1e-14);
        let at = printed
            .iter()
            .position(near)
            .expect("the element is in the file");
        printed.swap_remove(at);
        // More pressure below than above lifts.
        let fz: f64 = l[9].parse().unwrap();
        if l[1] == "0" {
            assert_eq!(v[6] > v[7], fz > 0.0, "{r:?}");
            lift += fz;
        }
    }
    assert!(printed.is_empty() && lift > 0.0);
    // To a file, and not over an existing one.
    let o = with(&["-o", "cp.csv"]);
    assert_eq!(text(&volar(&dir, "pressures", &avl, &o)), "");
    assert_eq!(std::fs::read_to_string(dir.join("cp.csv")).unwrap(), csv);
    assert_eq!(volar(&dir, "pressures", &avl, &o).status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--format vtk` (T2800): the CSV's pressures, all of the lower surface
/// and then all of the upper one.
#[test]
fn the_vtk_file_has_the_csvs_pressures() {
    let dir = scratch("vtk");
    let avl = runs_dir().join("vanilla.avl");
    let run = |f: &str| {
        let args = ["--quiet", "--alpha", "5", "--format", f];
        text(&volar(&dir, "pressures", &avl, &args))
    };
    let (vtk, csv) = (run("vtk"), run("csv"));
    assert!(vtk.starts_with(
        "# vtk DataFile Version 3.0\nVOLAR pressures: 0 Wing, 1 Wing (YDUP), 2 H-stab, \
         3 H-stab (YDUP), 4 V-stab\nASCII\nDATASET POLYDATA\nPOINTS 1340 double\n"
    ));
    let (_, table) = vtk
        .split_once("SCALARS cp double 1\nLOOKUP_TABLE default\n")
        .unwrap();
    let cp: Vec<f64> = table
        .lines()
        .take(588)
        .map(|x| x.parse().unwrap())
        .collect();
    let rows: Vec<Vec<f64>> = csv
        .lines()
        .skip(1)
        .map(|l| l.split(',').skip(9).map(|x| x.parse().unwrap()).collect())
        .collect();
    let want: Vec<f64> = [0, 1]
        .iter()
        .flat_map(|&side| rows.iter().map(move |r| r[side]))
        .collect();
    assert_eq!(cp, want);
    assert!(cp.iter().all(|x| x.is_finite() && *x != 0.0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_part_of_an_airfoil_is_refused() {
    let dir = scratch("part");
    let avl = workspace_root().join("tests/data/cpoml/files/part-range.avl");
    std::fs::copy(avl, dir.join("part.avl")).unwrap();
    let out = volar(&dir, "pressures", Path::new("part.avl"), &["--quiet"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "volar pressures: part.avl has no surface pressures: only a part of the airfoils' x \
         range is used on Flap only\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The CSV rows of `out` that hold a NaN, as (surface, strip) from 0.
fn without_numbers(out: &str) -> std::collections::BTreeSet<(usize, usize)> {
    out.lines()
        .filter(|l| l.contains("NaN"))
        .map(|l| {
            let mut c = l.split(',').map(|c| c.parse().unwrap());
            (c.next().unwrap(), c.next().unwrap())
        })
        .collect()
}

/// T3645: every sample's strips without a pressure are named, and only
/// they.
#[test]
fn strips_without_pressures_are_named() {
    let dir = scratch("nan");
    let mut named = Vec::new();
    let mut models = 0;
    let mut samples: Vec<PathBuf> = std::fs::read_dir(runs_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "avl"))
        .collect();
    samples.sort();
    for avl in samples {
        let name = avl.file_stem().unwrap().to_str().unwrap().to_owned();
        let out = volar(&dir, "pressures", &avl, &["-q"]);
        if !out.status.success() {
            continue;
        }
        models += 1;
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        let nan = without_numbers(&text(&out));
        assert_eq!(
            err.contains("no pressures (NaN"),
            !nan.is_empty(),
            "{name}: {err}"
        );
        if nan.is_empty() {
            continue;
        }
        assert_eq!(nan, [(6, 105), (7, 109)].into(), "{name}");
        let want = format!(
            "volar pressures: warning: run case 1 of {}: no pressures (NaN, as in AVL's \
             cpoml.dat) on strip 106 of Fuselage and strip 110 of Fuselage (YDUP): the airfoils' \
             outline has no numbers there; give section 5 of Fuselage its own airfoil (NACA 0000 \
             is the flat plate the forces take there)\n",
            avl.display()
        );
        assert_eq!(err, want);
        named.push(name);
    }
    assert_eq!(named, ["d81", "d81t"]);
    assert_eq!(models, 55);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3645: with the airfoil the warning asks for no NaN is left and no
/// warning, and only the fuselage's rows change; every format warns.
#[test]
fn the_named_section_is_the_cure() {
    let dir = scratch("cure");
    for name in ["d81", "d81t"] {
        for e in std::fs::read_dir(runs_dir()).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|e| e == "dat") {
                std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
            }
        }
        let model = std::fs::read_to_string(runs_dir().join(format!("{name}.avl"))).unwrap();
        let model = model.replace("\r\n", "\n");
        let bare = "14.40   5.4    0.0     49.80   0.    1          0.\n";
        assert_eq!(model.matches(bare).count(), 1, "{name}");
        std::fs::write(dir.join("old.avl"), &model).unwrap();
        let cured = model.replace(bare, &format!("{bare}NACA\n0000\n"));
        std::fs::write(dir.join("new.avl"), cured).unwrap();

        let old = volar(&dir, "pressures", Path::new("old.avl"), &["-q"]);
        let new = volar(&dir, "pressures", Path::new("new.avl"), &["-q"]);
        assert_eq!(String::from_utf8_lossy(&new.stderr), "", "{name}");
        let (old, new) = (text(&old), text(&new));
        assert_eq!(old.lines().count(), new.lines().count());
        assert!(!new.contains("NaN"), "{name}");
        let moved: std::collections::BTreeSet<String> = (old.lines().zip(new.lines()))
            .filter(|(a, b)| a != b)
            .map(|(a, _)| a.split(',').take(2).collect::<Vec<_>>().join(","))
            .collect();
        assert!(
            moved.contains("6,105") && moved.contains("7,109"),
            "{moved:?}"
        );
        assert!(
            moved
                .iter()
                .all(|m| m.starts_with("6,") || m.starts_with("7,"))
        );

        for args in [&["--json"][..], &["--format", "avl"], &["--format", "vtk"]] {
            let out = volar(
                &dir,
                "pressures",
                Path::new("old.avl"),
                &[&["-q"], args].concat(),
            );
            let err = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!(
                err.matches("no pressures (NaN").count(),
                1,
                "{args:?}: {err}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
