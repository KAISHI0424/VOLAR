//! T4046: surfaces in the plane of symmetry with cambered sections or ones set
//! at an angle, of which AVL says nothing.

use volar_geom::input::load_avl_bytes;
use volar_geom::turned_fins::{TurnedFin, TurnedSection};
use volar_testdata::runs_dir;

#[test]
fn every_sample() {
    let mut noted = Vec::new();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "avl") {
            continue;
        }
        let Ok(file) = load_avl_bytes(&std::fs::read(&path).unwrap(), &runs_dir()) else {
            continue;
        };
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        for b in TurnedFin::of(&file, &runs_dir()) {
            assert_eq!(file.surfaces[b.surface].name, b.name);
            noted.push((name.clone(), b.to_string()));
        }
    }
    noted.sort();
    assert_eq!(noted, []);
}

/// A wing and a fin of two sections, whose first numbers are on line 23 (without
/// `keys`, which go after the fin's name); `head` is the line with the symmetry
/// flags.
fn plane(head: &str, keys: &str, sections: [(&str, &str); 2]) -> String {
    let wing = format!(
        "T\n0\n{head}\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1 8 1\nYDUPLICATE\n0\n\
         SECTION\n0 0 0 1 2\nNACA\n4412\nSECTION\n0 4 0 1 2\nNACA\n4412\n"
    );
    let mut text = wing + &format!("SURFACE\nFin\n4 1 4 1\n{keys}");
    for (z, (ainc, airfoil)) in sections.iter().enumerate() {
        text += &format!("SECTION\n5 0 {z} 1 {ainc}\n{airfoil}");
    }
    text
}

fn of(text: &str) -> Vec<TurnedFin> {
    let file = load_avl_bytes(text.as_bytes(), &runs_dir()).unwrap();
    TurnedFin::of(&file, &runs_dir())
}

const FREE: &str = "0 0 0";
const CAMBERED: &str = "NACA\n4412\n";
const SYMMETRIC: &str = "NACA\n0012\n";

/// An airfoil whose camber line is a parabola with -0.02 at the middle.
fn bent_down() -> String {
    let mut text = String::from("AIRFOIL\n");
    for k in -30..=30_i32 {
        // From the trailing edge over the upper side and back below.
        let root = f64::from(k) / 30.0;
        let x = root * root;
        let half = -0.15 * root * (1.0 - x);
        text += &format!("{x} {}\n", half - 0.08 * x * (1.0 - x));
    }
    text
}

#[test]
fn what_is_turned() {
    // (keys, sections, sections with (line, camber, angle), what the note says)
    type Case<'a> = (
        &'a str,
        [(&'a str, &'a str); 2],
        &'a [(usize, f64, f64)],
        &'a str,
    );
    let down = bent_down();
    let cases: [Case; 7] = [
        (
            "",
            [("0", CAMBERED), ("0", CAMBERED)],
            &[(23, 0.04, 0.0), (27, 0.04, 0.0)],
            "cambered (lines 23 and 27: up to 4.00 % of the chord)",
        ),
        (
            "",
            [("0", SYMMETRIC), ("0", CAMBERED)],
            &[(27, 0.04, 0.0)],
            "cambered (line 27: 4.00 % of the chord)",
        ),
        (
            "",
            [("0", ""), ("-1.5", SYMMETRIC)],
            &[(25, 0.0, -1.5)],
            "set at an angle (line 25: 1.5 deg)",
        ),
        // The surface's own angle counts for each, and may undo a section's.
        (
            "ANGLE\n2\n",
            [("-2", ""), ("1", "")],
            &[(27, 0.0, 3.0)],
            "set at an angle (line 27: 3 deg)",
        ),
        (
            "ANGLE\n2\n",
            [("-2", CAMBERED), ("0.25", "")],
            &[(25, 0.04, 0.0), (29, 0.0, 2.25)],
            "cambered (line 25: 4.00 % of the chord) and set at an angle (line 29: 2.25 deg)",
        ),
        // Off the plane by its own numbers, in it by the surface's.
        (
            "SCALE\n1 0 1\n",
            [("1", ""), ("0", "")],
            &[(25, 0.0, 1.0)],
            "set at an angle (line 25: 1 deg)",
        ),
        // A camber line of -0.02 at the middle: to the other side.
        (
            "",
            [("0", &down), ("0", "")],
            &[(23, -0.02, 0.0)],
            "cambered (line 23: 2.00 % of the chord)",
        ),
    ];
    for (keys, sections, want, words) in cases {
        let text = plane(FREE, keys, sections);
        let [fin] = &of(&text)[..] else {
            panic!("one note on {text}")
        };
        assert_eq!((fin.surface, fin.name.as_str()), (1, "Fin"));
        assert_eq!(fin.sections.len(), want.len(), "{fin:?}");
        for (got, &(line, camber, angle)) in fin.sections.iter().zip(want) {
            let TurnedSection { line: l, .. } = *got;
            assert_eq!((l, got.angle), (line, angle));
            assert!((got.camber - camber).abs() < 1e-4, "{got:?}");
            let numbers = text.lines().nth(line - 1).unwrap();
            assert!(numbers.starts_with("5 0 "), "{numbers}");
        }
        assert_eq!(
            fin.to_string(),
            format!(
                "surface `Fin` lies in the plane of symmetry, but it is {words}: it pushes the \
                 airplane sideways and yaws it without sideslip"
            )
        );
    }
}

#[test]
fn nothing_to_say() {
    let turned = [("1", CAMBERED), ("0", "")];
    assert_eq!(of(&plane(FREE, "", turned)).len(), 1);
    for (head, keys, sections) in [
        // Straight, also with the points of a symmetric airfoil rounded.
        (FREE, "", [("0", SYMMETRIC), ("0", "")]),
        (
            FREE,
            "",
            [
                ("0", "AIRFOIL\n1 0\n0.5 0.06\n0 0\n0.5 -0.0601\n1 0\n"),
                ("0", ""),
            ],
        ),
        // Twin fins turn against one another, and a fin beside the plane is
        // one half of something else.
        (FREE, "YDUPLICATE\n0\n", turned),
        (FREE, "TRANSLATE\n0 0.5 0\n", turned),
        // Half an airplane, and a surface whose loads don't count.
        ("1 0 0", "", turned),
        (FREE, "NOLOAD\n", turned),
        // An airfoil file that is missing is a flat plate.
        (FREE, "", [("0", "AFILE\nnofile.dat\n"), ("0", "")]),
    ] {
        let mut text = plane(head, keys, sections);
        if head != FREE {
            // Its wing has no mirror image of its own.
            text = text.replacen("YDUPLICATE\n0\n", "", 1);
        }
        assert_eq!(of(&text), [], "{head} {keys}");
    }
    // A wing on its side alone is no fin.
    let text = plane(FREE, "", turned);
    let (start, fin) = text.split_at(text.rfind("SURFACE").unwrap());
    let head = &start[..start.find("SURFACE").unwrap()];
    assert_eq!(of(&format!("{head}{fin}")), []);
}
