//! T3631: sections without an airfoil on a surface with cambered ones, which
//! AVL takes as flat plates without a word.

use std::path::Path;
use volar_geom::bare_sections::BareSections;
use volar_geom::input::load_avl_bytes;
use volar_testdata::runs_dir;

/// The name and lines of each surface with a note, and the notes.
fn of(text: &str, dir: &Path) -> (Vec<(String, Vec<usize>)>, Vec<String>) {
    let file = load_avl_bytes(text.as_bytes(), dir).unwrap();
    let all = BareSections::of(&file, dir);
    let notes = all.iter().map(ToString::to_string).collect();
    (all.into_iter().map(|b| (b.name, b.lines)).collect(), notes)
}

/// A wing whose sections hold `airfoils`; the first one's numbers are on line
/// 10.
fn wing(airfoils: &[&str]) -> String {
    let mut text = String::from("T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1 8 1\n");
    for (k, airfoil) in airfoils.iter().enumerate() {
        text += &format!("SECTION\n0 {k} 0 1 0\n{airfoil}");
    }
    text
}

const NACA: &str = "NACA\n2412\n";
const SYMMETRIC: &str = "NACA\n0012\n";
const FILE: &str = "AFILE\nag35.dat\n";
/// A camber line of 0.02 at the middle.
const POINTS: &str = "AIRFOIL\n1 0\n0.5 0.08\n0 0\n0.5 -0.04\n1 0\n";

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
        for b in BareSections::of(&file, &runs_dir()) {
            assert_eq!(file.surfaces[b.surface].name, b.name);
            noted.push((name.clone(), b.name, b.lines));
        }
    }
    noted.sort();
    let want = [
        ("d81.avl", "Fuselage", vec![232]),
        ("d81t.avl", "Fuselage", vec![232]),
        ("h.avl", "Wing", vec![44]),
    ];
    let want = want.map(|(f, s, l)| (f.to_string(), s.to_string(), l));
    assert_eq!(noted, want);
}

#[test]
fn the_notes_words() {
    let (all, notes) = of(&wing(&[NACA, ""]), &runs_dir());
    assert_eq!(all, [("Wing".to_string(), vec![14])]);
    assert_eq!(
        notes,
        [
            "surface `Wing`: the section at line 14 has no airfoil, though the surface has \
          cambered ones: AVL takes a flat plate there, and the camber fades away towards it \
          (is an AFILE or NACA line missing?)"
        ]
    );
    // Two bare ones, between and after airfoils of each kind.
    for given in [NACA, FILE, POINTS] {
        let (all, notes) = of(&wing(&["", given, "", SYMMETRIC]), &runs_dir());
        let lines = vec![10, 13 + given.lines().count() + 1];
        assert_eq!(all, [("Wing".to_string(), lines.clone())], "{given}");
        let want = format!(
            "the sections at lines {} and {} have no airfoil",
            lines[0], lines[1]
        );
        assert!(notes[0].contains(&want), "{}", notes[0]);
    }
}

#[test]
fn nothing_to_say() {
    let points = "AIRFOIL\n1 0\n0.5 0.06\n0 0\n0.5 -0.0601\n1 0\n";
    for airfoils in [
        // No airfoil at all, none missing, and none with camber (a symmetric
        // one whose points were rounded too).
        &["", ""][..],
        &[NACA, FILE],
        &[NACA, SYMMETRIC],
        &[SYMMETRIC, ""],
        &[points, ""],
        // AVL's flat plate with an airfoil file that is missing: the loader
        // warns.
        &["AFILE\nnofile.dat\n", ""],
        &["AFILE\nnofile.dat\n", NACA],
        &[NACA, "AFILE\nnofile.dat\n"],
        &["AFILE\n\"x.dat\n", NACA],
    ] {
        let (all, _) = of(&wing(airfoils), &runs_dir());
        assert_eq!(all, [], "{airfoils:?}");
    }
    // One missing file hides no other section.
    let some = wing(&["", "AFILE\nnofile.dat\n", NACA]);
    assert_eq!(of(&some, &runs_dir()).0, [("Wing".to_string(), vec![10])]);
    // Another surface's airfoils don't count.
    let two =
        wing(&[NACA, NACA]) + "SURFACE\nTail\n4 1 4 1\nSECTION\n5 0 0 1 0\nSECTION\n5 1 0 1 0\n";
    assert_eq!(of(&two, &runs_dir()).0, []);
    // Each surface has its own.
    let two = wing(&[NACA, ""])
        + "SURFACE\nTail\n4 1 4 1\nSECTION\n5 0 0 1 0\nSECTION\n5 1 0 1 0\nNACA\n4412\n";
    let names: Vec<String> = of(&two, &runs_dir()).0.into_iter().map(|b| b.0).collect();
    assert_eq!(names, ["Wing", "Tail"]);
}
