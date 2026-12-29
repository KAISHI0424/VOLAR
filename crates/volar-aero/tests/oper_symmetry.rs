//! T969: `OUTTOT`'s symmetry lines in `oper_session`
//! (`tests/data/opersym`, see its README): testdes (Y wall plane) with
//! `X`, `FT` to the screen, `FT` to a file and `W` (the lines alone on
//! the screen, none in the files). AVL's text and files apart from
//! round-off numbers. The Z forms are checked by hand.
//! T1293: every listing command to a file (`ST`, `SB`, `SM`, `FT`, `FN`,
//! `FS`, `FB`, `VM`, `HM`) on testdes and on hers-zsym05 (Z ground plane):
//! the lines go to the screen only, for the commands AVL prints them for.

mod common;

use std::path::PathBuf;

use volar_aero::oper::{OperContext, RunFiles, oper_session};
use volar_aero::operx::{OperSolver, symmetry_lines, with_symmetry};
use volar_aero::options::OperOptions;
use volar_geom::mesh::Mesh;
use volar_io::case::Case;
use volar_io::run::tables::UnitNames;
use volar_testdata::workspace_root;

fn data(name: &str) -> Vec<u8> {
    std::fs::read(workspace_root().join("tests/data/opersym").join(name)).unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-oper-sym-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Replays `keys` on `sample` with its files in `dir`; the terminal text.
fn replay(sample: &str, keys: &str, dir: PathBuf) -> Vec<u8> {
    let (case, mesh) = common::load_case(sample);
    replay_case(sample, case, mesh, keys, dir)
}

/// [`replay`] on a loaded case.
fn replay_case(sample: &str, case: Case, mesh: Mesh, keys: &str, dir: PathBuf) -> Vec<u8> {
    let mut tables = common::runini_tables(&case.avl, mesh.n_controls);
    let units = UnitNames::default();
    let mut options = OperOptions::new(&case.avl);
    let mut files = RunFiles {
        misread: Vec::new(),
        dir,
        default_name: format!("{sample}.run"),
    };
    let (mut irun, mut irune) = (1, 0);
    let mut solver = OperSolver::new(case.clone(), mesh);
    let mut lines = keys.lines();
    assert_eq!(lines.next(), Some("oper"));
    let (text, end) = {
        let mut cx = OperContext {
            file: &case.avl,
            tables: &mut tables,
            irun: &mut irun,
            irune: &mut irune,
            units: &units,
            latin1: false,
            files: Some(&mut files),
            mass: None,
            options: Some(&mut options),
            references: None,
            solver: Some(&mut solver),
        };
        oper_session(&mut cx, lines.by_ref())
    };
    assert_eq!(end, Ok(()));
    assert_eq!(lines.collect::<Vec<_>>(), ["quit"]);
    text
}

#[test]
fn testdes_symmetry_lines() {
    let keys = String::from_utf8(data("testdes-sym.keys")).unwrap();
    let dir = scratch("testdes");
    let text = replay("testdes", &keys, dir.clone());
    let noise = common::compare_replay(&data("testdes-sym.log"), &text);
    let file = std::fs::read(dir.join("f.txt")).unwrap();
    let n = common::compare_file(&data("ft.txt"), &file);
    let w = std::fs::read(dir.join("w.txt")).unwrap();
    let nw = common::compare_file(&data("w.txt"), &w);
    eprintln!("{noise} + {n} + {nw} round-off numbers differ");
    assert!(!String::from_utf8(w).unwrap().contains("Symmetry"));
    let text = String::from_utf8(text).unwrap();
    let y = " Y Symmetry: Wall plane   at Ysym =    0.0000\n";
    assert_eq!(text.matches(y).count(), 4);
    assert_eq!(text.matches(&format!("c>  {y}")).count(), 1);
    assert_eq!(
        text.matches(&format!("     # Vortices = 128\n{y}")).count(),
        2
    );
    assert!(!String::from_utf8(file).unwrap().contains("Symmetry"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2776: the same nine listings with free surfaces (a symmetry flag of -1),
/// at alpha 4 degrees: every value and line as AVL's, and the image of the
/// other sign changes the lift.
#[test]
fn free_surfaces() {
    for (sample, line, wall) in [
        (
            "testdes",
            " Y Symmetry: Free surface at Ysym =    0.0000\n",
            (1, 0),
        ),
        (
            "hers-zsym05",
            " Z Symmetry: Free surface at Zsym =   -0.2500\n",
            (0, 1),
        ),
    ] {
        let name = format!("{sample}-free");
        let read = |f: &str| data(&format!("{name}/{f}"));
        let keys = String::from_utf8(read(&format!("{name}.keys"))).unwrap();
        let lift = |text: &str| -> f64 {
            let at = text.find("CLtot =").unwrap() + 7;
            text[at..]
                .split_whitespace()
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let mut lifts = Vec::new();
        for free in [true, false] {
            let (mut case, mut mesh) = common::load_case(sample);
            let h = &mut case.avl.header;
            assert_eq!((h.iysym, h.izsym), wall, "{sample}");
            if free {
                (h.iysym, h.izsym) = (-wall.0, -wall.1);
                mesh = Mesh::from_avl(&case.avl, &volar_testdata::runs_dir(), false).unwrap();
            }
            let dir = scratch(&format!("{name}-{free}"));
            let text = replay_case(sample, case, mesh, &keys, dir.clone());
            let ft = std::fs::read_to_string(dir.join("ft.lst")).unwrap();
            lifts.push(lift(&ft));
            if free {
                let mut noise = common::compare_replay(&read(&format!("{name}.log")), &text);
                for command in ["st", "sb", "sm", "ft", "fn", "fs", "fb", "vm", "hm"] {
                    let file = format!("{command}.lst");
                    let ours = std::fs::read(dir.join(&file)).unwrap();
                    noise += common::compare_file(&read(&file), &ours);
                    let ours = String::from_utf8(ours).unwrap();
                    assert!(!ours.contains("Symmetry"), "{name} {file}");
                }
                eprintln!("{name}: {noise} round-off numbers differ");
                let text = String::from_utf8(text).unwrap();
                assert_eq!(text.matches(line).count(), 5, "{name}");
                assert_eq!(text.matches("Symmetry").count(), 5, "{name}");
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
        // A ground adds lift, a free surface takes it away.
        assert!(lifts[0] < 0.95 * lifts[1], "{name}: {lifts:?}");
    }
}

/// T2779: a half wing at a wall plane above a ground plane or below a free
/// surface (both symmetry flags on): the nine listings and three `ST` MRF
/// files (design variable 2 at 0, 0.1 and -0.1) as AVL's. AVL's image in
/// both planes adds to the Trefftz plane's velocities and subtracts from
/// their sensitivities, so the listed `CDffg02` misses the slope of the
/// listed `CDff`: 24% low above the ground, 9% high at the free surface.
/// With one plane (the header's own flags) it is that slope.
#[test]
fn both_symmetry_planes() {
    // Value `k` of the last line that ends with `label`.
    let value = |file: &str, label: &str, k: usize| -> f64 {
        let line = file.lines().rfind(|l| l.ends_with(label)).expect(label);
        line.split_whitespace().nth(k).unwrap().parse().unwrap()
    };
    // The slope of CDff with design variable 2 by a central difference,
    // and the listed one.
    let slopes = |dir: &std::path::Path| -> (f64, f64) {
        let [st0, st1, st2] = ["st0.mrf", "st1.mrf", "st2.mrf"]
            .map(|f| std::fs::read_to_string(dir.join(f)).unwrap());
        let cdff = |f: &str| value(f, "| Trefftz Plane: CLff, CDff, CYff, e", 1);
        (
            (cdff(&st1) - cdff(&st2)) / 0.2,
            value(&st0, "| Trefftz drag : CDffg*", 1),
        )
    };
    for (name, izsym, line, ratio) in [
        (
            "testdes-wall-ground",
            1,
            " Z Symmetry: Ground plane at Zsym =   -0.5000\n",
            0.758,
        ),
        (
            "testdes-wall-free",
            -1,
            " Z Symmetry: Free surface at Zsym =   -0.5000\n",
            1.086,
        ),
    ] {
        let read = |f: &str| data(&format!("{name}/{f}"));
        let keys = String::from_utf8(read(&format!("{name}.keys"))).unwrap();
        for ground in [true, false] {
            let (mut case, _) = common::load_case("testdes");
            let h = &mut case.avl.header;
            assert_eq!((h.iysym, h.izsym), (1, 0));
            if ground {
                (h.izsym, h.zsym) = (izsym, -0.5);
            } else {
                // One plane: the wall alone, then the ground alone.
                (h.iysym, h.izsym, h.zsym) = if izsym == 1 {
                    (1, 0, 0.0)
                } else {
                    (0, 1, -0.5)
                };
            }
            let mesh = Mesh::from_avl(&case.avl, &volar_testdata::runs_dir(), false).unwrap();
            let dir = scratch(&format!("{name}-{ground}"));
            let text = replay_case("testdes", case, mesh, &keys, dir.clone());
            let (by_difference, listed) = slopes(&dir);
            if !ground {
                assert!(
                    (listed / by_difference - 1.0).abs() < 1e-6,
                    "{name}, one plane: {listed} {by_difference}"
                );
                std::fs::remove_dir_all(&dir).unwrap();
                continue;
            }
            let mut noise = common::compare_replay(&read(&format!("{name}.log")), &text);
            for command in ["st", "sb", "sm", "ft", "fn", "fs", "fb", "vm", "hm"] {
                let file = format!("{command}.lst");
                noise +=
                    common::compare_file(&read(&file), &std::fs::read(dir.join(&file)).unwrap());
            }
            for file in ["st0.mrf", "st1.mrf", "st2.mrf"] {
                noise += common::compare_file(&read(file), &std::fs::read(dir.join(file)).unwrap());
            }
            eprintln!("{name}: {noise} round-off numbers differ");
            let text = String::from_utf8(text).unwrap();
            let y = " Y Symmetry: Wall plane   at Ysym =    0.0000\n";
            assert!(text.contains(&format!("{y}{line}")), "{name}");
            eprintln!("{name}: {listed} listed, {by_difference} by difference");
            assert!((listed / by_difference - ratio).abs() < 1e-3, "{name}");
            // AVL's own files show the same.
            let avl = slopes(&workspace_root().join("tests/data/opersym").join(name));
            assert!((avl.0 / by_difference - 1.0).abs() < 1e-9, "{name}");
            assert!((avl.1 / listed - 1.0).abs() < 1e-9, "{name}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}

/// T1293: nine listings to files, on a Y wall plane and a Z ground plane.
#[test]
fn every_listing_file_leaves_the_lines_on_the_screen() {
    for (sample, line) in [
        ("testdes", " Y Symmetry: Wall plane   at Ysym =    0.0000\n"),
        (
            "hers-zsym05",
            " Z Symmetry: Ground plane at Zsym =   -0.2500\n",
        ),
    ] {
        let read = |f: &str| data(&format!("{sample}/{f}"));
        let keys = String::from_utf8(read(&format!("{sample}.keys"))).unwrap();
        let dir = scratch(sample);
        let text = replay(sample, &keys, dir.clone());
        let mut noise = common::compare_replay(&read(&format!("{sample}.log")), &text);
        let text = String::from_utf8(text).unwrap();
        for command in ["st", "sb", "sm", "ft", "fn", "fs", "fb", "vm", "hm"] {
            let name = format!("{command}.lst");
            let ours = std::fs::read(dir.join(&name)).unwrap();
            noise += common::compare_file(&read(&name), &ours);
            let ours = String::from_utf8(ours).unwrap();
            assert!(!ours.contains("Symmetry"), "{sample} {name}");
        }
        eprintln!("{sample}: {noise} round-off numbers differ");
        // With X's listing, and alone on the prompt's line of the four
        // commands that head their listing with the totals.
        assert_eq!(text.matches(line).count(), 5, "{sample}");
        assert_eq!(text.matches("Symmetry").count(), 5, "{sample}");
        let alone: Vec<&str> = keys
            .lines()
            .filter(|k| k.ends_with(".lst"))
            .zip(text.split(".OPER (case 1/1)   c>  ").skip(2))
            .filter(|(_, answer)| answer.starts_with(line))
            .map(|(k, _)| &k[..2])
            .collect();
        assert_eq!(alone, ["st", "sb", "sm", "ft"], "{sample}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Every sign of the two symmetry flags, and no lines without symmetry
/// (where the FT text stays as it is).
#[test]
fn symmetry_line_forms() {
    let (case, _) = common::load_case("testdes");
    let mut file = case.avl.clone();
    let mut o = OperOptions::new(&file);
    let mut lines = |iy: i32, iz: i32, z: f64| {
        file.header.iysym = iy;
        o.izsym = iz;
        o.zsym = z;
        symmetry_lines(&file, Some(&o))
    };
    assert_eq!(lines(0, 0, 1.0), "");
    assert_eq!(
        lines(1, 0, 1.0),
        " Y Symmetry: Wall plane   at Ysym =    0.0000\n"
    );
    assert_eq!(
        lines(-1, 0, 1.0),
        " Y Symmetry: Free surface at Ysym =    0.0000\n"
    );
    assert_eq!(
        lines(0, 1, 1.25),
        " Z Symmetry: Ground plane at Zsym =    1.2500\n"
    );
    assert_eq!(
        lines(-1, -1, -0.5),
        " Y Symmetry: Free surface at Ysym =    0.0000\n Z Symmetry: Free surface at Zsym =   -0.5000\n"
    );
    let ft = " ---\n Vortex Lattice Output -- Total Forces\n     # Vortices = 128\n\n  Sref\n";
    assert_eq!(with_symmetry(ft, ""), ft);
    assert_eq!(
        with_symmetry(ft, "S\n"),
        " ---\n Vortex Lattice Output -- Total Forces\n     # Vortices = 128\nS\n\n  Sref\n"
    );
}
