//! T272: symmetry planes (`iYsym`, `iZsym`, `Zsym`) together with
//! `YDUPLICATE` images. The 15 `sym-images` scenario files were loaded by
//! the reference AVL 3.52 (its summaries are in `tests/data/load-summary.txt`,
//! compared in full by `load_summary.rs`; their strips, images included, are
//! in probe `strips_input`, compared by `strips_port.rs`). This test pins
//! what AVL does with each combination:
//!
//! - AVL never checks a surface image against a symmetry plane: a ground
//!   plane or Z free surface with `YDUPLICATE 0` (z01, z02), a wall plane
//!   with an image plane at y = 2 (z03), both free surfaces (z07), a wing
//!   below its ground plane (z08) and a fin on its own image plane, which
//!   gets a coincident image (z04), all load.
//! - A body on its own `YDUPLICATE` plane is refused only when that plane is
//!   y = 0 and the body's TRANSLATE y is 0 (`-0.0` too, z14: AVL's
//!   "Cannot duplicate body on symmetry plane", read error at line 21); off
//!   y = 0 (z09) or 1e-30 away (z15) it loads with a coincident image.
//! - The summary prints `-0.0000` for a negative zero or a tiny negative
//!   Zsym or Mach (z05, z06, z10), and `**********` for a Zsym that needs
//!   more than 10 columns (z11, z12, z13).

use volar_geom::input::{LoadSummary, load_avl_bytes};
use volar_testdata::workspace_root;

fn load(name: &str) -> Result<LoadSummary, volar_io::lexer::LexError> {
    let dir = workspace_root().join("tests/data/avl-quirks/sym-images");
    let bytes = std::fs::read(dir.join(name)).unwrap();
    load_avl_bytes(&bytes, &dir).map(|f| LoadSummary::of(&f).unwrap())
}

/// (file, surfaces, bodies, iysym, izsym, the symmetry lines AVL printed).
type Expected = (
    &'static str,
    usize,
    usize,
    i32,
    i32,
    &'static [&'static str],
);

const LOADED: &[Expected] = &[
    (
        "z01_izsym1_ydup0.avl",
        2,
        0,
        0,
        1,
        &[" Z Symmetry: Ground plane at Zsym =   -0.1000"],
    ),
    (
        "z02_izsym_m1_ydup0_body.avl",
        2,
        2,
        0,
        -1,
        &[" Z Symmetry: Free surface at Zsym =    0.5000"],
    ),
    (
        "z03_iysym1_ydup2.avl",
        2,
        0,
        1,
        0,
        &[" Y Symmetry: Wall plane   at Ysym =    0.0000"],
    ),
    ("z04_fin_on_ydup_plane.avl", 3, 0, 0, 0, &[]),
    (
        "z05_zsym_minus_zero.avl",
        2,
        0,
        0,
        1,
        &[" Z Symmetry: Ground plane at Zsym =   -0.0000"],
    ),
    (
        "z06_mach_minus_zero.avl",
        2,
        0,
        0,
        1,
        &[" Z Symmetry: Ground plane at Zsym =   -0.2500"],
    ),
    (
        "z07_both_free_surface_ydup1.avl",
        2,
        0,
        -1,
        -1,
        &[
            " Y Symmetry: Free surface at Ysym =    0.0000",
            " Z Symmetry: Free surface at Zsym =    0.7500",
        ],
    ),
    (
        "z08_wing_below_ground.avl",
        2,
        0,
        0,
        1,
        &[" Z Symmetry: Ground plane at Zsym =    0.5000"],
    ),
    (
        "z09_body_on_ydup_plane.avl",
        1,
        2,
        -1,
        0,
        &[" Y Symmetry: Free surface at Ysym =    0.0000"],
    ),
    (
        "z10_zsym_tiny_negative.avl",
        2,
        0,
        0,
        1,
        &[" Z Symmetry: Ground plane at Zsym =   -0.0000"],
    ),
    (
        "z11_zsym_huge.avl",
        2,
        0,
        0,
        -1,
        &[" Z Symmetry: Free surface at Zsym =**********"],
    ),
    (
        "z12_zsym_minus_huge.avl",
        2,
        0,
        0,
        1,
        &[" Z Symmetry: Ground plane at Zsym =**********"],
    ),
    (
        "z13_mach_huge.avl",
        1,
        0,
        1,
        1,
        &[
            " Y Symmetry: Wall plane   at Ysym =    0.0000",
            " Z Symmetry: Ground plane at Zsym =**********",
        ],
    ),
    (
        "z15_body_ydup0_translate_tiny.avl",
        1,
        2,
        0,
        1,
        &[" Z Symmetry: Ground plane at Zsym =   -0.2000"],
    ),
];

#[test]
fn symmetry_planes_with_images_like_avl() {
    for &(name, surfaces, bodies, iysym, izsym, sym) in LOADED {
        let s = load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((s.surfaces, s.bodies), (surfaces, bodies), "{name}");
        assert_eq!((s.iysym, s.izsym), (iysym, izsym), "{name}");
        let text = s.avl_text();
        let got: Vec<&str> = text.lines().filter(|l| l.contains("Symmetry")).collect();
        assert_eq!(got, sym, "{name}");
    }
    let mach = |name: &str| {
        load(name)
            .unwrap()
            .avl_text()
            .lines()
            .next()
            .unwrap()
            .to_string()
    };
    assert_eq!(mach("z06_mach_minus_zero.avl"), " Mach =   -0.0000");
    assert_eq!(mach("z13_mach_huge.avl"), " Mach =99999.9000");
    // The coincident fin image is a real surface for AVL: its strips count.
    let fin = load("z04_fin_on_ydup_plane.avl").unwrap();
    assert_eq!((fin.strips, fin.vortices), (28, 192));
    let e = load("z14_body_ydup0_translate_minus_zero.avl").unwrap_err();
    assert_eq!(
        (e.line, e.column, e.message.as_str()),
        (21, 1, "cannot duplicate body 'Pod' on the symmetry plane")
    );
    // Every file in the folder is listed above or refused.
    let n = std::fs::read_dir(workspace_root().join("tests/data/avl-quirks/sym-images"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .path()
                .extension()
                .is_some_and(|x| x == "avl")
        })
        .count();
    assert_eq!(n, LOADED.len() + 1);
}

/// T285: VOLAR's notes on images that coincide with their surface or body,
/// and on geometry below a ground plane (AVL loads these silently): exactly
/// these notes on exactly these files, none on any other sample or
/// scenario file.
#[test]
fn coincident_image_and_ground_notes() {
    let root = workspace_root();
    let mut files = Vec::new();
    for dir in [
        root.join("reference/avl-3.52/runs"),
        root.join("tests/data/avl-quirks"),
    ] {
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "avl") {
                    files.push(p);
                }
            }
        }
    }
    files.sort();
    assert_eq!(files.len(), 661);
    let kinds = [
        "lies on its YDUPLICATE plane",
        "reaches below the ground plane",
    ];
    let mut got = Vec::new();
    for p in &files {
        let dir = p.parent().unwrap();
        let Ok(f) = load_avl_bytes(&std::fs::read(p).unwrap(), dir) else {
            continue;
        };
        for w in &f.warnings {
            if kinds.iter().any(|k| w.message.contains(k)) {
                let name = format!(
                    "{}/{}",
                    dir.file_name().unwrap().to_str().unwrap(),
                    p.file_name().unwrap().to_str().unwrap()
                );
                got.push((name, w.line, w.message.clone()));
            }
        }
    }
    let on = |what: &str, name: &str, y: &str, tail: &str| {
        format!(
            "{what} '{name}' lies on its YDUPLICATE plane y = {y}: AVL 3.52 builds its image in \
             the same place, so the file has two coincident {tail}"
        )
    };
    let below = |what: &str, name: &str, z: &str| {
        format!(
            "{what} '{name}' reaches below the ground plane z = {z} (iZsym 1): AVL 3.52 builds \
             it there, overlapping its own ground image"
        )
    };
    let want = vec![
        (
            "bfile/b28_on_plane_then_surface.avl".to_string(),
            15,
            on("body", "Pod", "0", "bodies"),
        ),
        (
            "sym-images/z04_fin_on_ydup_plane.avl".to_string(),
            15,
            on(
                "surface",
                "Fin",
                "0",
                "surfaces (a surface on that plane needs no YDUPLICATE)",
            ),
        ),
        (
            "sym-images/z08_wing_below_ground.avl".to_string(),
            8,
            below("surface", "Wing", "0.5"),
        ),
        (
            "sym-images/z09_body_on_ydup_plane.avl".to_string(),
            15,
            on("body", "Pod", "0.5", "bodies"),
        ),
        (
            "sym-images/z15_body_ydup0_translate_tiny.avl".to_string(),
            15,
            on("body", "Pod", "0", "bodies"),
        ),
        (
            "sym-images/z15_body_ydup0_translate_tiny.avl".to_string(),
            15,
            below("body", "Pod", "-0.2"),
        ),
    ];
    assert_eq!(got, want);
}
