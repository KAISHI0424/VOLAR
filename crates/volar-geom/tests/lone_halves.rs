//! T4047: surfaces on one side only, which AVL takes without a word.

use volar_geom::input::load_avl_bytes;
use volar_geom::lone_halves::LoneHalf;
use volar_testdata::runs_dir;

fn of(text: &str) -> Vec<LoneHalf> {
    LoneHalf::of(&load_avl_bytes(text.as_bytes(), &runs_dir()).unwrap())
}

/// No sample of AVL has one: those with half a wing have AVL's own plane of
/// symmetry, and without it they are found.
#[test]
fn every_sample() {
    let mut halves = Vec::new();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "avl") {
            continue;
        }
        let Ok(mut file) = load_avl_bytes(&std::fs::read(&path).unwrap(), &runs_dir()) else {
            continue;
        };
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        assert_eq!(LoneHalf::of(&file), [], "{name}");
        if file.header.iysym == 1 {
            file.header.iysym = 0;
            for h in LoneHalf::of(&file) {
                assert!(h.right() && h.name == file.surfaces[h.surface].name);
                halves.push((name.clone(), h.name));
            }
        }
    }
    halves.sort();
    let want = [
        ("circle.avl", "Wing"),
        ("ellip.avl", "WING"),
        ("ellip2.avl", "Rear WING"),
        ("ellip2.avl", "WING 1a"),
        ("ellip2.avl", "WING 1b"),
        ("ellipg.avl", "WING"),
        ("gap.avl", "WING"),
        ("greff.avl", "WING"),
        ("square.avl", "Wing"),
        ("sweeptest.avl", "WING"),
        ("testcdcl-section.avl", "WING"),
        ("testcdcl_surface.avl", "WING"),
        ("testdes.avl", "WING"),
    ];
    assert_eq!(halves, want.map(|(f, s)| (f.to_string(), s.to_string())));
}

/// A model of surfaces with these keywords and places (y) of their sections.
fn model(iysym: &str, surfaces: &[(&str, &[&str])]) -> String {
    let mut text = format!("T\n0\n{iysym} 0 0\n1 1 1\n0 0 0\n");
    for (k, (keys, places)) in surfaces.iter().enumerate() {
        text += &format!("SURFACE\nS{k}\n4 1 8 1\n{keys}");
        for (j, y) in places.iter().enumerate() {
            text += &format!("SECTION\n{k} {y} {j} 1 0\n");
        }
    }
    text
}

#[test]
fn halves_without_the_other() {
    type Case<'a> = (&'a [(&'a str, &'a [&'a str])], &'a [(usize, [f64; 2])]);
    let cases: [Case; 9] = [
        (&[("", &["0", "4"])], &[(0, [0.0, 4.0])]),
        (&[("", &["-4", "0"])], &[(0, [-4.0, 0.0])]),
        // A tip plate, and one that only its TRANSLATE puts there.
        (&[("", &["4", "4"])], &[(0, [4.0, 4.0])]),
        (
            &[("TRANSLATE\n0 -3 0\n", &["0", "1"])],
            &[(0, [-3.0, -2.0])],
        ),
        (&[("SCALE\n1 -2 1\n", &["0", "1"])], &[(0, [-2.0, 0.0])]),
        // Beside a whole wing, a whole tail and a mirrored one.
        (
            &[
                ("", &["-4", "0", "4"]),
                ("", &["0", "1"]),
                ("YDUPLICATE\n0\n", &["0", "1"]),
            ],
            &[(1, [0.0, 1.0])],
        ),
        // Two panels of one side, and one of them across.
        (
            &[("", &["0", "2"]), ("", &["2", "4"])],
            &[(0, [0.0, 2.0]), (1, [2.0, 4.0])],
        ),
        (
            &[("", &["0", "2"]), ("", &["2", "4"]), ("", &["-2", "0"])],
            &[(1, [2.0, 4.0])],
        ),
        // Tip plates at two places.
        (
            &[("", &["4", "4"]), ("", &["-3", "-3"])],
            &[(0, [4.0, 4.0]), (1, [-3.0, -3.0])],
        ),
    ];
    for (surfaces, want) in cases {
        let got = of(&model("0", surfaces));
        let found: Vec<_> = got.iter().map(|h| (h.surface, h.y)).collect();
        assert_eq!(found, want, "{surfaces:?}");
        for h in &got {
            assert_eq!(h.name, format!("S{}", h.surface));
            let side = if h.y[0] >= 0.0 { "right" } else { "left" };
            let place = if h.y[0] == h.y[1] {
                format!("y {}", h.y[0])
            } else {
                format!("y {} to {}", h.y[0], h.y[1])
            };
            assert_eq!(
                h.to_string(),
                format!(
                    "surface `{}` is on the {side} side only ({place}), with no surface across \
                     from it (is a YDUPLICATE missing, or iYsym 1?)",
                    h.name
                )
            );
        }
        // AVL's own plane of symmetry mirrors them all.
        if surfaces.iter().all(|(keys, _)| !keys.contains("YDUP")) {
            assert_eq!(of(&model("1", surfaces)), []);
        }
    }
}

#[test]
fn nothing_to_say() {
    for surfaces in [
        // Mirrored, whole, a fin, and two halves written out.
        &[("YDUPLICATE\n0\n", &["0", "4"][..])][..],
        &[("", &["-4", "0", "4"])],
        &[("", &["-1", "4"])],
        &[("", &["0", "0"])],
        &[("", &["0", "4"]), ("", &["-4", "0"])],
        // Of unlike spans (an oblique or a damaged wing), or of other panels.
        &[("", &["0", "4"]), ("", &["-3", "0"])],
        &[("", &["0", "4"]), ("", &["-2", "0"]), ("", &["-4", "-2"])],
        // Tip plates on both sides, and one across from a panel.
        &[("", &["4", "4"]), ("", &["-4", "-4"])],
        &[("", &["4", "4"]), ("", &["-4", "0"])],
    ] {
        assert_eq!(of(&model("0", surfaces)), [], "{surfaces:?}");
    }
}
