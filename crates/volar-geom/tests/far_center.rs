//! T3938: [`volar_geom::far_center`]: the box of an airplane and the centers of
//! gravity far outside it.

use std::path::Path;

use volar_geom::far_center::{airplane_box, far_center, far_mass_center, surfaces_box};
use volar_geom::input::load_avl_bytes;
use volar_io::avl::AvlFile;

/// A wing of chord 1 from y = 2 to 5 and z = 0 to 0.5 twice as large, moved by
/// 10 in x and mirrored at y = `plane`, about the reference point (3, 0, -1).
fn wing(plane: f64, references: &str) -> AvlFile {
    let text = format!(
        "wing\n0\n0 0 0\n{references}\n3 0 -1\nSURFACE\nWing\n4 1 8 1\nYDUPLICATE\n{plane}\n\
         SCALE\n2 1 1\nTRANSLATE\n10 0 0\nSECTION\n0 2 0 1 0\nSECTION\n0.5 5 0.5 1 0\n"
    );
    load_avl_bytes(text.as_bytes(), Path::new("")).unwrap()
}

#[test]
fn the_box_holds_sections_images_and_the_reference_point() {
    let of = |plane| airplane_box(&wing(plane, "1 1 1")).unwrap();
    assert_eq!(of(0.0), [[3.0, 13.0], [-5.0, 5.0], [-1.0, 0.5]]);
    assert_eq!(of(-1.0), [[3.0, 13.0], [-7.0, 5.0], [-1.0, 0.5]]);
    // T4053: the surfaces alone, and with AVL's own image of a half model. A
    // surface with both is refused by neither, and its own plane counts.
    let mut half = wing(-1.0, "1 1 1");
    let surfaces = |f: &AvlFile| surfaces_box(f).unwrap();
    assert_eq!(surfaces(&half), [[10.0, 13.0], [-7.0, 5.0], [0.0, 0.5]]);
    half.header.iysym = 1;
    assert_eq!(surfaces(&half), [[10.0, 13.0], [-7.0, 5.0], [0.0, 0.5]]);
    half.surfaces[0].y_duplicate = None;
    assert_eq!(surfaces(&half), [[10.0, 13.0], [-5.0, 5.0], [0.0, 0.5]]);
    assert_eq!(airplane_box(&half).unwrap()[1], [-5.0, 5.0]);
    half.header.iysym = 0;
    assert_eq!(surfaces(&half), [[10.0, 13.0], [2.0, 5.0], [0.0, 0.5]]);
    half.header.xyz_ref[0] = f64::NAN;
    assert_eq!(airplane_box(&half), None);
    half.surfaces[0].sections[1].chord = f64::INFINITY;
    assert_eq!(surfaces_box(&half), None);
    let bare = load_avl_bytes(b"none\n0\n0 0 0\n1 1 1\n0 0 0\n", Path::new(""));
    assert_eq!(bare.map(|f| airplane_box(&f)).unwrap_or(None), None);
}

#[test]
fn a_center_is_far_past_one_length_of_the_airplane() {
    // The longest side is 10 (x and y).
    let file = wing(0.0, "1 1 1");
    let x = |x| far_center(&file, [Some(("X_cg", x, "")), None, None]);
    for near in [3.0, 13.0, 23.0, -7.0, f64::NAN, f64::INFINITY] {
        assert_eq!(x(near), None, "{near}");
    }
    let why = "is it in other units than the .avl file's?";
    for far in [23.001, -7.001, 450.0] {
        let want = format!(
            "X_cg {far} is far outside the airplane, which lies between x = 3 and 13: {why}"
        );
        assert_eq!(x(far), Some(want));
    }
    let all = far_center(
        &file,
        [
            Some(("X_cg", 450.0, " in")),
            Some(("Y_cg", 15.0, " in")),
            Some(("Z_cg", -90.0, " in")),
        ],
    );
    assert_eq!(
        all.unwrap(),
        "X_cg 450 in and Z_cg -90 in are far outside the airplane, which lies between x = 3 and \
         13 and z = -1 and 0.5: are they in other units than the .avl file's?"
    );
    // A tail alone, about its airplane's center: the references are longer.
    for references in ["1 1 20", "1 20 1"] {
        let tail = wing(0.0, references);
        let at = |x| far_center(&tail, [Some(("X_cg", x, "")), None, None]);
        assert!(at(33.0).is_none() && at(33.1).is_some(), "{references}");
    }
}

#[test]
fn a_mass_files_center_is_taken_in_lunit() {
    let file = wing(0.0, "1 1 1");
    let of = |text: &str| far_mass_center(&file, &volar_io::mass::parse_mass(text));
    for near in [
        "1 5 0 0\n",
        "Lunit = 0.0254 m\n1 5 0 0\n",
        "1 5 0 0\n-1 5 0 0\n",
        "",
    ] {
        assert_eq!(of(near), None, "{near:?}");
    }
    for far in ["1 127 0 0\n", "Lunit = 0.0254 m\n1 127 0 0\n"] {
        assert_eq!(
            of(far).unwrap(),
            "C.G. x 127 Lunit is far outside the airplane, which lies between x = 3 and 13: is it \
             in other units than the .avl file's?",
            "{far:?}"
        );
    }
}

#[test]
fn no_sample_has_one() {
    let mut seen = 0;
    for e in std::fs::read_dir(volar_testdata::runs_dir()).unwrap() {
        let avl = e.unwrap().path();
        let mass = avl.with_extension("mass");
        if avl.extension().is_none_or(|x| x != "avl") || !mass.is_file() {
            continue;
        }
        let bytes = std::fs::read(&avl).unwrap();
        let file = load_avl_bytes(&bytes, avl.parent().unwrap()).unwrap();
        let mass = volar_io::mass::read_mass_file(&mass).unwrap();
        assert_eq!(far_mass_center(&file, &mass), None, "{avl:?}");
        seen += 1;
    }
    assert_eq!(seen, 10);
}
