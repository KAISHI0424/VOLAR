//! T1312: AVL's listings of models with strips that carry no vortex
//! elements (T608, T1258): `nvmax/b16_zero_chord_ydup`, a wing plus a
//! `Nchordwise` 0 tail and its `YDUPLICATE` image, and `tail-last`, a small
//! wing with its image and such a tail with a deflected control. The
//! recorded OPER sessions (`tests/data/empty-strips`, see its README)
//! replayed with `oper_session`: the terminal text and the files equal AVL's
//! apart from round-off numbers; the empty strips' rows are the same byte
//! for byte with glibc. The two smallest models of `tests/data/smallest-models`
//! (T3122) are replayed the same way. Only what AVL reads from vortices that the empty
//! strips don't have differs: `VM`'s `2Ymin` and `2Ymax`, and `CN`'s midpoints.

mod common;

use std::path::Path;

use volar_aero::oper::{OperContext, RunFiles, oper_session};
use volar_aero::operx::OperSolver;
use volar_aero::options::OperOptions;
use volar_geom::mesh::Mesh;
use volar_io::run::tables::UnitNames;
use volar_testdata::{GLIBC_MATH, workspace_root};

/// A recorded file: `NAME` of `tests/data/empty-strips`, or
/// `smallest-models/NAME` of `tests/data`.
fn data(name: &str) -> String {
    let folder = if name.starts_with("smallest-models/") {
        "tests/data"
    } else {
        "tests/data/empty-strips"
    };
    let path = workspace_root().join(folder).join(name);
    String::from_utf8(std::fs::read(path).unwrap()).unwrap()
}

/// The rows of the strips numbered `strips` in an `FS` listing.
fn strip_rows(listing: &str, strips: std::ops::RangeInclusive<usize>) -> Vec<&str> {
    listing
        .lines()
        .filter(|l| {
            let mut words = l.split_whitespace();
            let strip = words.next().and_then(|w| w.parse::<usize>().ok());
            strip.is_some_and(|j| strips.contains(&j)) && words.count() == 14
        })
        .collect()
}

/// A `VM` listing without the `2Ymin` and `2Ymax` lines of the surfaces from
/// number `first` on, and those lines' values.
fn without_limits(listing: &str, first: usize) -> (String, Vec<f64>) {
    let (mut text, mut values, mut surface) = (String::new(), Vec::new(), 0);
    for line in listing.lines() {
        if line.starts_with(" Surface:") {
            surface += 1;
        }
        if surface >= first && line.contains("/Bref = ") {
            let value = line.split_whitespace().last().unwrap();
            values.push(value.parse().unwrap());
        } else {
            text += line;
            text += "\n";
        }
    }
    (text, values)
}

/// `2Ymin/Bref` and `2Ymax/Bref` from the edges of `surface`'s strips.
fn edges(mesh: &Mesh, surface: usize, bref: f64) -> [f64; 2] {
    let s = &mesh.surfaces[surface];
    let ys = mesh.strips[s.first_strip..s.first_strip + s.n_span]
        .iter()
        .flat_map(|s| [s.le_left.y, s.le_right.y]);
    let (low, high) = ys.fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y), h.max(y)));
    [low, high].map(|y| 2.0 * y / bref)
}

/// Replays `NAME.keys` on `folder/file.avl`, compares the terminal text with
/// `NAME.log` and the files `same` with the recorded ones, and hands the mesh
/// and a reader of VOLAR's files to `check`.
fn replay(
    name: &str,
    folder: &Path,
    file: &str,
    same: &[&str],
    check: impl FnOnce(&Mesh, f64, &dyn Fn(&str) -> String),
) {
    let case = volar_io::case::load(&folder.join(format!("{file}.avl"))).unwrap();
    let mesh = Mesh::from_avl(&case.avl, folder, false).unwrap();
    let mut tables = common::runini_tables(&case.avl, mesh.n_controls);
    let mut options = OperOptions::new(&case.avl);
    let dir = std::env::temp_dir().join(format!(
        "volar-empty-strips-{}-{}",
        name.replace('/', "-"),
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut files = RunFiles {
        misread: Vec::new(),
        dir: dir.clone(),
        default_name: format!("{file}.run"),
    };
    let keys = data(&format!("{name}.keys"));
    let mut solver = OperSolver::new(case.clone(), mesh.clone());
    let mut lines = keys.lines();
    assert_eq!(lines.next(), Some("oper"));
    let (text, end) = {
        let mut cx = OperContext {
            file: &case.avl,
            tables: &mut tables,
            irun: &mut 1,
            irune: &mut 0,
            units: &UnitNames::default(),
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
    let ours = |listing: &str| {
        String::from_utf8(std::fs::read(dir.join(format!("{listing}.lst"))).unwrap()).unwrap()
    };
    let mut noise = common::compare_replay(data(&format!("{name}.log")).as_bytes(), &text);
    for listing in same {
        let avl = data(&format!("{name}/{listing}.lst"));
        noise += common::compare_file(avl.as_bytes(), ours(listing).as_bytes());
    }
    eprintln!("{name}: {noise} round-off numbers differ");
    check(&mesh, case.avl.header.bref, &ours);
    let _ = std::fs::remove_dir_all(dir);
}

/// The `VM` listing equals AVL's but for the limits of the surfaces from
/// `first` (from 1) on: AVL's are `avl_limits` for each, VOLAR's the edges of
/// the surface's strips.
fn compare_shear(
    mesh: &Mesh,
    bref: f64,
    name: &str,
    ours: &str,
    first: usize,
    avl_limits: [f64; 2],
) {
    let (avl, avls) = without_limits(&data(&format!("{name}/vm.lst")), first);
    let (ours, limits) = without_limits(ours, first);
    common::compare_file(avl.as_bytes(), ours.as_bytes());
    let empty = first - 1..mesh.surfaces.len();
    assert_eq!(
        (avls.len(), limits.len()),
        (2 * empty.len(), 2 * empty.len())
    );
    for (got, want) in avls.iter().zip(avl_limits.iter().cycle()) {
        assert!((got - want).abs() < 1e-15, "{got} {want}");
    }
    let edges = empty.flat_map(|s| edges(mesh, s, bref));
    for (got, want) in limits.iter().zip(edges) {
        assert!((got - want).abs() < 1e-14, "{got} {want}");
    }
}

/// The empty strips' `FS` rows equal AVL's: no loads, but the downwash of the
/// vortex AVL takes for the strip's trace.
fn compare_rows(name: &str, ours: &str, strips: std::ops::RangeInclusive<usize>) {
    let avl = data(&format!("{name}/fs.lst"));
    let n = strips.clone().count();
    let (avl, ours) = (strip_rows(&avl, strips.clone()), strip_rows(ours, strips));
    assert_eq!((avl.len(), ours.len()), (n, n));
    if GLIBC_MATH {
        assert_eq!(ours, avl);
    }
    for row in ours {
        // j, Xle, Yle, Zle, Chord, Area, c_cl, ai, cl_norm, cl, cd, cdv,
        // cm_c/4, cm_LE, C.P.x/c
        let v: Vec<f64> = row.split_whitespace().map(|w| w.parse().unwrap()).collect();
        assert_eq!((v[6], &v[8..14]), (0.0, &[0.0; 6][..]), "{row}");
        assert_eq!(v[14], 999.0, "{row}");
        assert!(v[7] != 0.0, "{row}");
    }
}

/// The wing fills AVL's table of 5000 vortices, so its limits of the two
/// empty surfaces come from past the table's end: the wing's first vortex's
/// midpoint and right end.
#[test]
fn full_vortex_table() {
    let folder = workspace_root().join("tests/data/avl-quirks/nvmax");
    let same = ["ft", "fs", "fn", "st"];
    replay(
        "zero-chord",
        &folder,
        "b16_zero_chord_ydup",
        &same,
        |mesh, bref, ours| {
            assert_eq!((mesh.strips.len(), mesh.vortices.len()), (120, 5000));
            compare_rows("zero-chord", &ours("fs"), 101..=120);
            let past = [0.100_061_683_759_166_16, 0.100_246_719_817_120_1];
            compare_shear(mesh, bref, "zero-chord", &ours("vm"), 2, past);
        },
    );
}

/// A control on the empty tail: its derivatives and hinge moment are zero.
/// AVL's vortex table is zero after the wing's vortices.
#[test]
fn control_on_an_empty_tail() {
    let folder = workspace_root().join("tests/data/empty-strips");
    let same = ["ft", "st", "fs", "hm"];
    replay(
        "tail-last",
        &folder,
        "tail-last",
        &same,
        |mesh, bref, ours| {
            assert_eq!((mesh.strips.len(), mesh.n_controls), (16, 1));
            compare_rows("tail-last", &ours("fs"), 13..=16);
            compare_shear(mesh, bref, "tail-last", &ours("vm"), 3, [0.0; 2]);
            // CN: the wing's twelve lines are AVL's; the tail's have no load, at
            // the middle of the strip's leading edge instead of AVL's zeros.
            let (avl, ours) = (data("tail-last/cn.lst"), ours("cn"));
            let split = |t: &str| -> (String, Vec<Vec<f64>>) {
                let lines: Vec<&str> = t.lines().collect();
                assert_eq!(lines.len(), 16);
                let row = |l: &&str| l.split_whitespace().map(|w| w.parse().unwrap()).collect();
                (
                    lines[..12].join("\n") + "\n",
                    lines[12..].iter().map(row).collect(),
                )
            };
            let ((avl, avl_tail), (ours, tail)) = (split(&avl), split(&ours));
            common::compare_file(avl.as_bytes(), ours.as_bytes());
            for ((a, o), strip) in avl_tail.iter().zip(&tail).zip(&mesh.strips[12..]) {
                assert_eq!(a[..3], [0.0; 3]);
                assert_eq!(a[3..], o[3..]);
                assert_eq!((o[0], o[2]), (3.0, 0.0));
                let y = 0.5 * (strip.le_left.y + strip.le_right.y);
                assert!((o[1] - y).abs() <= 5.1e-7, "{} {y}", o[1]);
            }
        },
    );
}

/// T2777: the tail alone, a model without a single vortex. AVL still prints
/// every listing, with a control's zero rows and NaN in the far field.
#[test]
fn no_vortices_at_all() {
    let folder = workspace_root().join("tests/data/empty-strips");
    let same = ["ft", "st", "fs", "fn", "sb", "hm"];
    replay(
        "all-empty",
        &folder,
        "all-empty",
        &same,
        |mesh, bref, ours| {
            assert_eq!((mesh.strips.len(), mesh.vortices.len()), (4, 0));
            assert_eq!(mesh.n_controls, 1);
            assert!(ours("st").contains("CLd01 =   0.000000"));
            assert!(ours("ft").contains("CLff  =   0.00000     CDff  =       NaN"));
            compare_shear(mesh, bref, "all-empty", &ours("vm"), 1, [0.0; 2]);
        },
    );
}

/// Every listing of the two smallest models (T3122).
const ALL: [&str; 9] = ["ft", "st", "sb", "fs", "fn", "fe", "fb", "hm", "vm"];

/// A body and no surface: AVL's listings have no rows of surfaces, strips
/// and vortices, and the loads are the body's couples alone.
#[test]
fn a_body_alone() {
    let folder = workspace_root().join("tests/data/smallest-models");
    replay(
        "smallest-models/pod",
        &folder,
        "pod",
        &ALL,
        |mesh, _, ours| {
            assert_eq!((mesh.surfaces.len(), mesh.strips.len()), (0, 0));
            assert_eq!((mesh.vortices.len(), mesh.bodies.len()), (0, 1));
            // The total's couples are those of the body's row.
            assert!(ours("ft").contains("Cmtot =   0.01025"));
            assert!(ours("ft").contains("Cntot =  -0.00077"));
            assert!(ours("fb").contains("    0.010253   "));
            assert!(ours("fb").contains("   -0.000770    "));
            assert!(ours("st").contains("Cmq =   1.030280"));
            assert!(!ours("vm").contains("Surface:"));
        },
    );
}

/// A plate of one strip and one vortex element with a flap: the smallest
/// surface AVL solves.
#[test]
fn a_plate_of_one_vortex() {
    let folder = workspace_root().join("tests/data/smallest-models");
    replay(
        "smallest-models/plate",
        &folder,
        "plate",
        &ALL,
        |mesh, bref, ours| {
            assert_eq!((mesh.strips.len(), mesh.vortices.len()), (1, 1));
            assert_eq!((mesh.bodies.len(), mesh.n_controls), (0, 1));
            // One vortex element carries the whole lift, at the quarter chord.
            assert!(ours("ft").contains("CLtot =   0.29058"));
            assert_eq!(strip_rows(&ours("fs"), 1..=1).len(), 1);
            assert!(ours("st").contains("CLd01"));
            // With a vortex on the strip, VM's limits are the strip's edges.
            let (_, limits) = without_limits(&ours("vm"), 1);
            assert_eq!(limits, edges(mesh, 0, bref));
        },
    );
}
