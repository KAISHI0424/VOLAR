//! T1311: `Mesh::from_avl` on a file parsed without the loader's checks
//! refuses an airfoil or body shape AVL stops or hangs on (`SEGSPL`: the
//! first or last point repeated; `AKIMA` on a camber line that isn't a
//! number) with the loader's message word for word, and builds the rest.
//! T2811: the STL solids and the plates say the same. T3110: and so do
//! `section_shape`, `solid_shape` and `file_shape`, which give no shape with
//! numbers that aren't.

use proptest::prelude::*;
use volar_geom::input::load_avl_bytes;
use volar_geom::mesh::Mesh;
use volar_geom::plate::plate_mesh;
use volar_geom::section::{file_shape, section_shape, solid_shape};
use volar_geom::solids::{LayoutFailed, case_solids};
use volar_io::avl::{Airfoil, AvlFile, parse_avl_in};
use volar_testdata::workspace_root;

/// What refuses the shapes of `parsed` on the way to the solids: the skipped
/// surfaces' reasons, or the bodies' layout, each without the place it names;
/// and the plates' of every surface.
fn solid_words(parsed: &AvlFile, dir: &std::path::Path) -> Vec<String> {
    let after = |text: &str| {
        let at = text.strip_prefix("section at line ").unwrap_or("0: ");
        let rest = at.split_once(": ").map(|(_, rest)| rest.to_string());
        rest.filter(|r| !r.is_empty())
    };
    let shape = |kept: &String| kept.starts_with("airfoil") || kept.starts_with("body shape");
    let solids = match case_solids(parsed, dir, false, 8) {
        Ok(s) => s.skipped.iter().filter_map(|s| after(&s.reason)).collect(),
        Err(LayoutFailed(words)) => vec![words],
    };
    let plates = (parsed.surfaces.iter())
        .filter_map(|s| plate_mesh(s, dir, 0.02, 5).err())
        .filter_map(|e| after(&e.to_string()));
    let mut all: Vec<String> = solids.into_iter().chain(plates).filter(shape).collect();
    all.dedup();
    all
}

/// What `section_shape`, `solid_shape` and, for an `AFILE`, `file_shape` say
/// against the sections of `parsed` (T3110), who say the same; the shapes
/// they do give hold no number that isn't one.
fn section_words(parsed: &AvlFile, dir: &std::path::Path) -> Vec<String> {
    let mut all = Vec::new();
    for sec in parsed.surfaces.iter().flat_map(|s| &s.sections) {
        let mut shapes = vec![section_shape(sec, dir), solid_shape(sec, dir)];
        if let Some(spec) = &sec.airfoil
            && let Airfoil::File(name) = &spec.shape
        {
            shapes.extend(file_shape(&dir.join(name), spec.x_range_used()));
        }
        for shape in &shapes {
            assert_eq!(shape, &shapes[0], "line {}", sec.line);
            if let Ok(s) = shape {
                let lines = [&s.x, &s.slope, &s.thickness, &s.x_upper, &s.x_lower];
                let more = [&s.z_upper, &s.z_lower];
                let mut numbers = lines.into_iter().chain(more).flatten();
                assert!(numbers.all(|v| v.is_finite()), "line {}", sec.line);
            }
        }
        all.extend(shapes.swap_remove(0).err());
    }
    all
}

/// Whether the loader refuses `text`; the mesh must agree, in its words, and
/// so must the solids and the plates (T2811) and, for an airfoil, the
/// functions that shape a section (T3110).
fn refused(name: &str, text: &str, dir: &std::path::Path) -> bool {
    let loaded = load_avl_bytes(text.as_bytes(), dir);
    let parsed = parse_avl_in(text, dir).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mesh = Mesh::from_avl(&parsed, dir, false);
    match loaded {
        Err(l) => {
            assert_eq!(mesh.expect_err(name).0, l.message, "{name}");
            let own = Some(&l.message).filter(|m| m.starts_with("airfoil"));
            assert_eq!(section_words(&parsed, dir).first(), own, "{name}");
            assert_eq!(solid_words(&parsed, dir), [l.message], "{name}");
            true
        }
        Ok(_) => {
            mesh.unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(section_words(&parsed, dir), [""; 0], "{name}");
            assert_eq!(solid_words(&parsed, dir), [""; 0], "{name}");
            false
        }
    }
}

/// Every recorded scenario of AVL's shape messages.
#[test]
fn the_recorded_shape_scenarios() {
    let dir = workspace_root().join("tests/data/avl-quirks/shape-warn");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "avl"))
        .collect();
    paths.sort();
    let mut stops = Vec::new();
    for p in &paths {
        let name = p.file_name().unwrap().to_str().unwrap();
        if refused(name, &std::fs::read_to_string(p).unwrap(), &dir) {
            stops.push(name.to_string());
        }
    }
    let want = [
        "s09_vertical.avl",
        "s10_first_dup.avl",
        "s19_last_dup.avl",
        "s20_afile_first_dup.avl",
        "s21_afile_last_dup.avl",
        "s22_body_first_dup.avl",
        "s23_body_last_dup.avl",
        "s24_two_same.avl",
        "s25_clockwise_first_dup.avl",
    ];
    assert_eq!(stops, want);
    assert_eq!(paths.len(), 25);
}

/// How the shape reaches the file.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    Airfoil,
    Afile,
    Bfile,
}

fn text(way: Way, points: &[[f64; 2]], dir: &std::path::Path) -> String {
    let lines: String = points.iter().map(|[x, y]| format!("{x} {y}\n")).collect();
    std::fs::write(dir.join("shape.dat"), format!("shape\n{lines}")).unwrap();
    let foil = match way {
        Way::Airfoil => format!("AIRFOIL\n{lines}"),
        Way::Afile => "AFILE\nshape.dat\n".to_string(),
        Way::Bfile => String::new(),
    };
    let body = if way == Way::Bfile {
        "BODY\nPod\n8 1\nBFILE\nshape.dat\n"
    } else {
        ""
    };
    format!(
        "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1 6 1\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n{foil}{body}"
    )
}

/// An outline from the trailing edge over the top and back, `n` points a
/// side.
fn outline(n: usize, t: f64, camber: f64) -> Vec<[f64; 2]> {
    let side = |k: usize, sign: f64| {
        let x = (k as f64 / n as f64).powi(2);
        let y = sign * t * (x.sqrt() - x) + camber * x * (1.0 - x);
        [x, y]
    };
    let top = (0..=n).rev().map(|k| side(k, 1.0));
    let bottom = (1..=n).map(|k| side(k, -1.0));
    top.chain(bottom).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn repeated_end_points(
        n in 3usize..20,
        t in 0.01f64..0.3,
        camber in -0.1f64..0.1,
        way in prop_oneof![Just(Way::Airfoil), Just(Way::Afile), Just(Way::Bfile)],
    ) {
        let dir = std::env::temp_dir().join(format!(
            "volar-shape-stops-{}", volar_testdata::test_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let good = outline(n, t, camber);
        let what = format!("{way:?} n {n} t {t} camber {camber}");
        prop_assert!(!refused(&what, &text(way, &good, &dir), &dir));
        let mut first = good.clone();
        first.insert(0, good[0]);
        prop_assert!(refused(&what, &text(way, &first, &dir), &dir));
        let mut last = good.clone();
        last.push(good[good.len() - 1]);
        prop_assert!(refused(&what, &text(way, &last, &dir), &dir));
        // A point repeated inside the outline is a corner, not a stop.
        let mut inside = good.clone();
        inside.insert(n, good[n]);
        prop_assert!(!refused(&what, &text(way, &inside, &dir), &dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The exact words, and the shape AVL hangs on.
#[test]
fn the_words() {
    let dir = std::env::temp_dir().join(format!("volar-shape-words-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let says = |way, points: &[[f64; 2]]| {
        let text = text(way, points, &dir);
        assert!(refused("words", &text, &dir));
        let file = parse_avl_in(&text, &dir).unwrap();
        Mesh::from_avl(&file, &dir, false).unwrap_err().to_string()
    };
    let first = [[1.0, 0.0], [1.0, 0.0], [0.0, 0.0], [1.0, 0.1]];
    let last = [[1.0, 0.0], [0.0, 0.0], [1.0, 0.1], [1.0, 0.1]];
    let upright = [[0.0, 0.0], [0.0, 1.0], [0.0, 2.0]];
    assert_eq!(
        says(Way::Bfile, &first),
        "body shape: first input point duplicated; AVL 3.52 prints \"SEGSPL:  First input \
         point duplicated\" and stops"
    );
    for way in [Way::Airfoil, Way::Afile] {
        assert_eq!(
            says(way, &last),
            "airfoil: last input point duplicated; AVL 3.52 prints \"SEGSPL:  Last  input \
             point duplicated\" and stops"
        );
        assert_eq!(
            says(way, &upright),
            "airfoil: its camber line is not a number where AVL interpolates it (no usable \
             leading edge); AVL 3.52 hangs on it (AKIMA loops for ever)"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
