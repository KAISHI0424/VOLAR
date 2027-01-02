//! T4049: reference values of half a wing, or of one in other units, which AVL
//! takes without a word.

use volar_geom::input::load_avl_bytes;
use volar_geom::reference_size::ReferenceDoubt;
use volar_io::avl::AvlFile;
use volar_testdata::runs_dir;

fn sample(name: &str) -> AvlFile {
    load_avl_bytes(&std::fs::read(runs_dir().join(name)).unwrap(), &runs_dir()).unwrap()
}

fn said(file: &AvlFile) -> Vec<String> {
    let all = ReferenceDoubt::of(file);
    all.iter().map(ToString::to_string).collect()
}

/// Each sample with a wing of its own reference size gets each note when its
/// values are changed, and none of them gets one as it is: also not those in a
/// wind tunnel or over a ground plane of surfaces, whose walls are larger than
/// the airplane, and the submarine, whose values are its body's.
#[test]
fn every_sample() {
    let (mut files, mut wings, mut exact) = (0, 0, 0);
    let mut others = Vec::new();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "avl") {
            continue;
        }
        let Ok(mut file) = load_avl_bytes(&std::fs::read(&path).unwrap(), &runs_dir()) else {
            continue;
        };
        files += 1;
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        assert_eq!(said(&file), [""; 0], "{name}");
        let own = (file.header.sref, file.header.bref);
        // Values ten times too large in length tell which are the model's own.
        (file.header.sref, file.header.bref) = (100.0 * own.0, 10.0 * own.1);
        let scaled = ReferenceDoubt::of(&file);
        (file.header.sref, file.header.bref) = (0.5 * own.0, 0.5 * own.1);
        let halves = ReferenceDoubt::of(&file);
        let halves: Vec<_> = halves.iter().flat_map(ReferenceDoubt::values).collect();
        match &scaled[..] {
            [d @ ReferenceDoubt::Scaled { factor, .. }] => {
                assert!((factor - 10.0).abs() < 0.1, "{name}: {factor}");
                assert_eq!(d.values(), ["Sref", "Bref"]);
                assert!(halves.contains(&&"Bref"), "{name}");
                wings += 1;
                exact += usize::from(halves.len() == 2);
            }
            [] => others.push(name),
            _ => panic!("{name}: {scaled:?}"),
        }
    }
    others.sort();
    // Walls or a ground plane, a submarine, and wings of unlike parts.
    let want = [
        "d81t.avl",
        "ellip2.avl",
        "hers-gp10.avl",
        "ow.avl",
        "sub.avl",
        "supraf.avl",
        "ttest.avl",
        "ttest0cam.avl",
    ];
    assert_eq!(others, want);
    assert_eq!((files, wings, exact), (55, 47, 38));
}

#[test]
fn what_the_notes_say() {
    // vanilla.avl's wing has an area of 8 and a span of 10.
    let mut file = sample("vanilla.avl");
    let own = (file.header.sref, file.header.bref);
    assert_eq!(own, (9.0, 10.0));
    let mut with = |sref: f64, bref: f64| {
        (file.header.sref, file.header.bref) = (sref, bref);
        said(&file)
    };
    let span = "Bref is 5, half the span of the surfaces (10): with half the span, every rolling \
                and yawing moment coefficient comes out twice as large";
    let area = "Sref is 4, half the area of surface `Wing` (8, both sides): with half the area, \
                every coefficient comes out twice as large";
    assert_eq!(with(9.0, 5.0), [span]);
    assert_eq!(with(4.0, 10.0), [area]);
    assert_eq!(with(4.0, 5.0), [area, span]);
    // Feet for meters, and centimeters.
    assert_eq!(
        with(86.1113, 32.8084),
        [
            "Sref 86.1113 and Bref 32.8084 belong to a wing 3.2808 times larger than the model's \
             (area 8, span 10): are they in other units?"
        ]
    );
    assert_eq!(
        with(8.0e-4, 0.1),
        [
            "Sref 0.0008 and Bref 0.1 belong to a wing 100.0000 times smaller than the model's \
             (area 8, span 10): are they in other units?"
        ]
    );
    // 2 % to each side, and no further; one value alone in other units may be
    // meant, and so may values near the model's own.
    for (sref, bref, count) in [
        (9.0, 5.09, 1),
        (9.0, 4.91, 1),
        (9.0, 5.11, 0),
        (9.0, 4.89, 0),
        (4.07, 10.0, 1),
        (4.09, 10.0, 0),
        (800.0, 10.0, 0),
        (8.0, 100.0, 0),
        (8.0 * 2.49 * 2.49, 24.9, 0),
        (8.0 * 2.51 * 2.51, 25.1, 1),
        (8.0 * 2.51 * 2.51 * 1.24, 25.1, 1),
        (8.0 * 2.51 * 2.51 * 0.76, 25.1, 1),
        (8.0 * 2.51 * 2.51 * 1.26, 25.1, 0),
        (8.0 * 2.51 * 2.51 * 0.74, 25.1, 0),
        (8.0 * 0.39 * 0.39, 3.9, 1),
        (8.0 * 0.41 * 0.41, 4.1, 0),
        // What AVL takes as 1, and what is no number (`volar check` says so).
        (0.0, 0.0, 0),
        (-4.0, -5.0, 0),
        (f64::NAN, f64::NAN, 0),
        (f64::INFINITY, f64::INFINITY, 0),
    ] {
        assert_eq!(with(sref, bref).len(), count, "{sref} {bref}");
    }
}

/// The size counts SCALE, TRANSLATE, images about any plane, and AVL's own
/// plane of symmetry.
#[test]
fn how_the_model_is_measured() {
    let of = |iysym: &str, keys: &str, sref: f64, bref: f64| {
        let text = format!(
            "T\n0\n{iysym} 0 0\n{sref} 1 {bref}\n0 0 0\nSURFACE\nW\n4 1 8 1\n{keys}\
             SECTION\n0 0 0 2 0\nSECTION\n0 3 1 1 0\n"
        );
        said(&load_avl_bytes(text.as_bytes(), &runs_dir()).unwrap()).len()
    };
    // (what, span, area): half of each gives its note, and the whole none.
    for (iysym, keys, span, area) in [
        ("0", "", 3.0, 4.5),
        ("0", "YDUPLICATE\n0\n", 6.0, 9.0),
        ("1", "", 6.0, 9.0),
        ("0", "YDUPLICATE\n-1\n", 8.0, 9.0),
        ("0", "YDUPLICATE\n0\nSCALE\n2 -3 1\n", 18.0, 54.0),
        ("0", "YDUPLICATE\n0\nTRANSLATE\n1 2 3\n", 10.0, 9.0),
    ] {
        assert_eq!(of(iysym, keys, 0.5 * area, 0.5 * span), 2, "{iysym} {keys}");
        assert_eq!(of(iysym, keys, 0.5 * area, span), 1, "{iysym} {keys}");
        assert_eq!(of(iysym, keys, area, 0.5 * span), 1, "{iysym} {keys}");
        assert_eq!(of(iysym, keys, 144.0 * area, 12.0 * span), 1, "{iysym}");
        assert_eq!(of(iysym, keys, area, span), 0, "{iysym} {keys}");
    }
    // A model without a span: a fin alone.
    let fin =
        "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nF\n4 1 8 1\nSECTION\n0 0 0 2 0\nSECTION\n0 0 2 1 0\n";
    assert_eq!(
        said(&load_avl_bytes(fin.as_bytes(), &runs_dir()).unwrap()),
        [""; 0]
    );
}
