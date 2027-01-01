//! T3964: surfaces that meet at their ends but stand in different components
//! (`Mesh::split_wings`).
//!
//! - A wing in three panels: one note with the three, whether the components
//!   come from `COMPONENT` lines or from the surfaces' places in the file, an
//!   image counted as AVL counts it; none with one component or without cores.
//! - Any order and either way of writing the sections gives the same groups.
//! - A winglet, a T-tail and a wing's two halves count; a fin on a wing's root,
//!   a fin beside the tail, surfaces on each other, a gap and a tail behind the
//!   wing do not.
//! - Chords that only touch or miss each other do not meet.
//! - None of AVL's samples has one.

use std::path::Path;

use proptest::prelude::*;
use volar_geom::mesh::Mesh;
use volar_geom::split_wings::SplitWing;
use volar_io::avl::parse_avl;
use volar_testdata::runs_dir;

/// A surface: its name, the lines before its sections and its sections as
/// leading edge and chord.
type Part<'a> = (&'a str, &'a str, &'a [[f64; 4]]);

fn model(core: &str, parts: &[Part]) -> String {
    let mut s = format!("M\n0.0\n0 0 0.0\n8. 1. 8.\n0. 0. 0.\n{core}");
    for (name, lines, sections) in parts {
        s += &format!("SURFACE\n{name}\n4 1. 5 1.\n{lines}");
        for [x, y, z, chord] in *sections {
            s += &format!("SECTION\n{x} {y} {z} {chord} 0\n");
        }
    }
    s
}

fn splits(text: &str) -> Vec<SplitWing> {
    let avl = parse_avl(text).unwrap();
    let mesh = Mesh::from_avl(&avl, Path::new(""), false).unwrap();
    mesh.split_wings(avl.header.core_used())
}

/// The names and components of each group.
fn groups(parts: &[Part]) -> Vec<(String, Vec<i32>)> {
    let found = splits(&model("", parts));
    let of = |s: &SplitWing| (s.names.join("+"), s.components.clone());
    found.iter().map(of).collect()
}

const YDUP: &str = "YDUPLICATE\n0.\n";
const INNER: &[[f64; 4]] = &[[0., 0., 0., 1.], [0.1, 2., 0.1, 0.9]];
const MIDDLE: &[[f64; 4]] = &[[0.1, 2., 0.1, 0.9], [0.2, 3., 0.15, 0.8]];
const OUTER: &[[f64; 4]] = &[[0.2, 3., 0.15, 0.8], [0.4, 4., 0.5, 0.5]];

#[test]
fn a_wing_in_three_panels() {
    let parts = |lines: [&'static str; 3]| {
        [
            ("Inner", lines[0], INNER),
            ("Middle", lines[1], MIDDLE),
            ("Outer", lines[2], OUTER),
        ]
    };
    // By their places in the file: an image takes a number too.
    let found = splits(&model("", &parts([YDUP; 3])));
    let [s] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(s.surfaces, [0, 2, 4]);
    assert_eq!(s.components, [1, 3, 5]);
    assert_eq!(
        s.to_string(),
        "Inner, Middle and Outer meet at their ends but stand in components 1, 3 and 5, so \
         AVL's vortex cores weaken what they do to each other there; `COMPONENT` 1 in each joins \
         them"
    );
    assert_eq!(s.listed(), "Inner, Middle and Outer");
    // By `COMPONENT`, of two: the third goes on from one that has it right.
    let of = |lines| groups(&parts(lines));
    let (one, two) = ("COMPONENT\n7\n", "COMPONENT\n2\n");
    let all = "Inner+Middle+Outer".to_string();
    assert_eq!(of([one, one, two]), [(all.clone(), vec![7, 7, 2])]);
    assert_eq!(of([one, two, one]), [(all, vec![7, 2, 7])]);
    assert_eq!(of([one; 3]), []);
    // The advised component in each ends it.
    assert_eq!(of(["COMPONENT\n1\n"; 3]), []);
    // Vortices without cores, and with a core of either part.
    let with = |core| splits(&model(core, &parts([""; 3]))).len();
    assert_eq!(with("CORE\n0 0 1\n"), 0);
    assert_eq!(with("CORE\n0.1 0 0\n"), 1);
    assert_eq!(with("CORE\n0 0.1 0\n"), 1);
    // Each of two wings is a group of its own.
    let back = [[9., 0., 0., 1.], [9., 1., 0., 1.]];
    let end = [[9., 1., 0., 1.], [9., 2., 0., 1.]];
    let mut six = parts([""; 3]).to_vec();
    six.extend([("Stab", "", &back[..]), ("Stab tip", "", &end[..])]);
    assert_eq!(
        groups(&six),
        [
            ("Inner+Middle+Outer".into(), vec![1, 2, 3]),
            ("Stab+Stab tip".into(), vec![4, 5])
        ]
    );
}

#[test]
fn what_meets_and_what_does_not() {
    let wing: &[[f64; 4]] = &[[0., 0., 0., 1.], [0., 4., 0., 1.]];
    let pair = |lines: &str, b: &[[f64; 4]]| {
        groups(&[("Wing", lines, wing), ("B", lines, b)])
            .iter()
            .map(|(_, c)| c.len())
            .sum::<usize>()
    };
    // A winglet, blended or upright, written from either end.
    let winglet = [[0.5, 4., 0., 0.5], [0.8, 4., 1., 0.3]];
    assert_eq!(pair(YDUP, &winglet), 2);
    assert_eq!(pair(YDUP, &[winglet[1], winglet[0]]), 2);
    assert_eq!(pair(YDUP, &[winglet[0], [0.8, 4.5, 1., 0.3]]), 2);
    // A T-tail: the fin's tip under the tail's root.
    let (fin, stab) = (
        [[0., 0., -2., 1.], [0., 0., 0., 1.]],
        [[0.1, 0., 0., 0.8], [0.1, 3., 0., 0.8]],
    );
    let tee = [("Fin", "", &fin[..]), ("Stab", YDUP, &stab[..])];
    assert_eq!(groups(&tee), [("Fin+Stab".into(), vec![1, 2])]);
    // The left half beside the right one, from its root or from its tip.
    let left = [[0., 0., 0., 1.], [0., -4., 0., 1.]];
    assert_eq!(pair("", &left), 2);
    assert_eq!(pair("", &[left[1], left[0]]), 2);
    // A fin on the wing's root, and a second surface on the wing.
    assert_eq!(pair("", &[[0., 0., 0., 1.], [0., 0., 2., 1.]]), 0);
    assert_eq!(pair("", wing), 0);
    assert_eq!(pair("", &[wing[1], wing[0]]), 0);
    // One that leaves the wing's tip inwards, over the wing.
    assert_eq!(pair("", &[wing[1], [0., 1., 0.5, 1.]]), 0);
    // A gap of a strip's hundredth, and one of its ten-thousandth. The
    // wing's five cosine strips end in one of width 2 (1 - cos 36 deg).
    let strip = 2. * (1. - 36f64.to_radians().cos());
    let at = |y: f64| [[0., y, 0., 1.], [0., y + 4., 0., 1.]];
    assert_eq!(pair("", &at(4. + 0.01 * strip)), 0);
    assert_eq!(pair("", &at(4. + 1e-4 * strip)), 2);
    assert_eq!(pair("", &at(4. - 1e-4 * strip)), 2);
    // Behind the wing: the chords miss each other, or touch in a point.
    let aft = |x: f64| [[x, 4., 0., 1.], [x, 6., 0., 1.]];
    assert_eq!(pair("", &aft(1.5)), 0);
    assert_eq!(pair("", &aft(1.0)), 0);
    assert_eq!(pair("", &aft(-1.0)), 0);
    assert_eq!(pair("", &aft(0.9)), 2);
    assert_eq!(pair("", &aft(-0.9)), 2);
}

#[test]
fn none_of_avls_samples_has_one() {
    let mut files = 0;
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|x| x != "avl") {
            continue;
        }
        let case = volar_io::case::load(&path).unwrap();
        let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
        let found = mesh.split_wings(case.avl.header.core_used());
        assert_eq!(found, [], "{}", path.display());
        files += 1;
    }
    assert_eq!(files, 55);
}

proptest! {
    /// A wing cut into panels is one group, whatever the cuts, the dihedral,
    /// the panels' order and the end each is written from.
    #[test]
    fn panels_are_one_group(
        steps in proptest::collection::vec((0.5f64..3.0, -0.3f64..0.3, -0.2f64..0.4), 2..6),
        order in Just((0..5usize).collect::<Vec<_>>()).prop_shuffle(),
        turned in proptest::collection::vec(any::<bool>(), 5),
    ) {
        let mut at = [[0., 0., 0., 1.]].to_vec();
        for (span, rise, back) in &steps {
            let p: [f64; 4] = at[at.len() - 1];
            at.push([p[0] + back, p[1] + span, p[2] + rise * span, 1.]);
        }
        let n = steps.len();
        let cut: Vec<Vec<[f64; 4]>> = (order.iter().filter(|k| **k < n))
            .map(|&k| match turned[k] {
                true => vec![at[k + 1], at[k]],
                false => vec![at[k], at[k + 1]],
            })
            .collect();
        let parts: Vec<Part> = cut.iter().map(|s| ("P", "", &s[..])).collect();
        let found = splits(&model("", &parts));
        prop_assert_eq!(found.len(), 1);
        let (want, numbers): (Vec<usize>, Vec<i32>) = ((0..n).collect(), (1..=n as i32).collect());
        prop_assert_eq!(&found[0].surfaces, &want);
        prop_assert_eq!(&found[0].components, &numbers);
    }
}

/// T3968: two panels of a wing with `strips` strips each, by spacing.
fn two_panels(strips: [(u32, f64); 2], lines: &str) -> String {
    let panel = |name: &str, (n, space): (u32, f64), a: f64, b: f64| {
        format!(
            "SURFACE\n{name}\n4 1. {n} {space}\n{lines}SECTION\n0 {a} 0 1 0\nSECTION\n0 {b} 0 1 0\n"
        )
    };
    let panels = [
        panel("In", strips[0], 0., 3.),
        panel("Out", strips[1], 3., 5.),
    ]
    .concat();
    format!("M\n0.0\n0 0 0.0\n8. 1. 8.\n0. 0. 0.\n{panels}")
}

fn uneven(text: &str) -> Vec<volar_geom::split_wings::UnevenJoint> {
    let avl = parse_avl(text).unwrap();
    let mesh = Mesh::from_avl(&avl, Path::new(""), false).unwrap();
    mesh.uneven_joints(&avl, Path::new(""))
}

#[test]
fn strips_of_very_different_width_where_two_surfaces_meet() {
    // Even strips of 0.1 and 0.5, in one component or not, with an image or not.
    for lines in ["", "COMPONENT\n1\n", YDUP] {
        let found = uneven(&two_panels([(30, 0.), (4, 0.)], lines));
        let [j] = &found[..] else {
            panic!("{lines:?}: {found:?}");
        };
        let wide = if lines == YDUP { 2 } else { 1 };
        assert_eq!(
            (j.surfaces, &j.names),
            ([0, wide], &["In".into(), "Out".into()])
        );
        assert!((j.widths[0] - 0.1).abs() < 1e-12 && (j.widths[1] - 0.5).abs() < 1e-12);
        assert_eq!(
            j.to_string(),
            "the strips of Out are 5.0 times as wide as those of In where the two meet (0.5 and \
             0.1), which puts the load beside the joint off; `Nspan` 20 on Out, or a spacing \
             that narrows them there, evens them"
        );
    }
    // The other way round: the narrow ones come first.
    let found = uneven(&two_panels([(6, 0.), (20, 0.)], ""));
    assert_eq!((found[0].surfaces, found.len()), ([1, 0], 1));
    // Three times is the most that is said nothing of: 0.1 and 0.3, 0.1 and 2/6.
    let count = |strips| uneven(&two_panels(strips, "")).len();
    assert_eq!(count([(10, 0.), (20, 0.)]), 0);
    assert_eq!(count([(30, 0.), (7, 0.)]), 0);
    assert_eq!(count([(30, 0.), (6, 0.)]), 1);
    // By the strips at the joint, not by how many there are: cosine spacing
    // narrows them at both ends.
    assert_eq!(count([(30, 0.), (4, 1.)]), 0);
    assert_eq!(count([(30, 1.), (20, 0.)]), 1);
}

/// T3973: the strips that even a joint: the fewest whose width there is no more
/// than the other surface's.
#[test]
fn the_strips_that_even_a_joint() {
    let of = |text: &str| {
        let found = uneven(text);
        assert_eq!(found.len(), 1, "{text}");
        found[0].strips
    };
    // 2 over strips of 0.1, with images and components of any kind.
    for lines in ["", "COMPONENT\n1\n", YDUP] {
        assert_eq!(of(&two_panels([(30, 0.), (4, 0.)], lines)), Some(20));
    }
    assert_eq!(of(&two_panels([(6, 0.), (20, 0.)], "")), Some(30));
    // Cosine and sine spacing: each count that it gives, and no lower one, has
    // the widths in order (a sine's narrow end is Out's tip or its joint).
    for (space, n) in [(1., 4), (2., 4), (-2., 4)] {
        let strips = (if space == -2. { 30 } else { 200 }, 0.);
        let text = two_panels([strips, (n, space)], "");
        let got = of(&text).unwrap();
        let widths = |n: i32| {
            let text = two_panels([strips, (n as u32, space)], "");
            let mesh = Mesh::from_avl(&parse_avl(&text).unwrap(), Path::new(""), false).unwrap();
            let at = |k: usize| mesh.surface_strips(k);
            [
                mesh.strips[at(0).end - 1].width,
                mesh.strips[at(1).start].width,
            ]
        };
        for k in n as i32..=got {
            let [fine, wide] = widths(k);
            assert_eq!(
                wide <= fine * (1. + 1e-9),
                k == got,
                "{space} {k}: {fine} {wide}"
            );
        }
    }
}

/// None where sections have strips of their own, or where AVL's arrays are too
/// small for it.
#[test]
fn no_count_evens_strips_that_the_surface_line_does_not_set_or_past_avls_limits() {
    let evened = |text: &str| uneven(text)[0].strips;
    let own = two_panels([(30, 0.), (4, 0.)], "")
        .replace("4 1. 4 0", "4 1.")
        .replace(
            "0 3 0 1 0\nSECTION\n0 5 0 1 0",
            "0 3 0 1 0 4 0\nSECTION\n0 5 0 1 0",
        );
    assert_eq!(evened(&own), None);
    // Of 500 strips In has 300, so that Out may have 200: 2 over 0.01.
    assert_eq!(evened(&two_panels([(300, 0.), (9, 0.)], "")), Some(200));
    assert_eq!(evened(&two_panels([(301, 0.), (9, 0.)], "")), None);
    // The images count too: 150 and 100 strips twice.
    assert_eq!(evened(&two_panels([(150, 0.), (9, 0.)], YDUP)), Some(100));
    assert_eq!(evened(&two_panels([(151, 0.), (9, 0.)], YDUP)), None);
    // And the vortices, 5000 at most: 10 along the chord of 500 strips, not 11.
    let chord =
        |n: u32| two_panels([(300, 0.), (9, 0.)], "").replace("\n4 1.", &format!("\n{n} 1."));
    assert_eq!(evened(&chord(10)), Some(200));
    assert_eq!(evened(&chord(11)), None);
}

#[test]
fn two_samples_have_uneven_strips_at_a_joint_and_a_gap_has_no_joint() {
    let (mut files, mut found) = (0, Vec::new());
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|x| x == "avl") {
            let bytes = std::fs::read(&path).unwrap();
            let file = volar_geom::input::load_avl_bytes(&bytes, &runs_dir()).unwrap();
            let mesh = Mesh::from_avl(&file, &runs_dir(), false).unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            for j in mesh.uneven_joints(&file, &runs_dir()) {
                assert_eq!(j.names, ["Fin", "Fuselage"], "{name}");
                assert!((j.widths[1] - 1.11).abs() < 1e-12, "{name}");
                // Its sections have strips of their own.
                assert_eq!(j.strips, None, "{name}");
                found.push(name.to_string());
            }
            files += 1;
        }
    }
    assert_eq!(files, 55);
    found.sort();
    assert_eq!(found, ["d81.avl", "d81t.avl"]);
    let apart = two_panels([(30, 0.), (4, 0.)], "")
        .replace("0 3 0 1 0\nSECTION\n0 5", "0 3.2 0 1 0\nSECTION\n0 5");
    assert_eq!(uneven(&apart), []);
}

/// T3977: a wide surface of `sections` evenly spaced sections at random places,
/// strips by any of AVL's spacings, moved, scaled and mirrored: the count is the
/// lowest whose strip in the mesh is no wider than the other's.
#[test]
fn the_count_is_the_lowest_of_the_mesh() {
    use proptest::prelude::*;
    let some = std::cell::Cell::new(0);
    let of = |n: u32, space: f64, cuts: &[f64], far: bool, dup: bool, fine: u32| {
        let y0 = if far { 7.0 } else { 3.0 };
        let mut at: Vec<f64> = cuts.iter().map(|c| 3.0 + 2.0 * c).collect();
        at.extend([3.0, 5.0]);
        at.sort_by(f64::total_cmp);
        let sections: String = (at.iter())
            .map(|y| format!("SECTION\n0 {} 0 1 0\n", (y - 1.0) / 2.0))
            .collect();
        let dup = if dup { YDUP } else { "" };
        // `Out` is from 3 to 5 once it is scaled and moved; `In` is inside or
        // outside it.
        let (a, b) = if far { (5.0, y0) } else { (0.0, y0) };
        format!(
            "M\n0.0\n0 0 0.0\n8. 1. 8.\n0. 0. 0.\n\
             SURFACE\nIn\n1 1. {fine} 0\n{dup}SECTION\n0 {a} 0 1 0\nSECTION\n0 {b} 0 1 0\n\
             SURFACE\nOut\n1 1. {n} {space}\n{dup}SCALE\n1 2 1\nTRANSLATE\n0 1 0\n{sections}"
        )
    };
    let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig {
        cases: 200,
        ..ProptestConfig::default()
    });
    let any = (
        2u32..6,
        prop_oneof![Just(0.0), Just(1.0), Just(2.0), Just(-2.0), -3.0..3.0],
        proptest::collection::vec(0.1..0.9, 0..4),
        any::<bool>(),
        any::<bool>(),
        20u32..90,
    );
    let run = runner.run(&any, |(n, space, cuts, far, dup, fine)| {
        let text = of(n, space, &cuts, far, dup, fine);
        let Ok(mesh) = Mesh::from_avl(&parse_avl(&text).unwrap(), Path::new(""), false) else {
            return Ok(()); // fewer strips than it has sections
        };
        let found = mesh.uneven_joints(&parse_avl(&text).unwrap(), Path::new(""));
        let Some(j) = found.first() else {
            return Ok(());
        };
        let [narrow, wide] = j.surfaces;
        prop_assert_eq!(j.names.clone(), ["In".to_string(), "Out".to_string()]);
        let even = |k: u32| {
            let text = of(k, space, &cuts, far, dup, fine);
            // A count too low for the sections, where AVL stops.
            let Ok(mesh) = Mesh::from_avl(&parse_avl(&text).unwrap(), Path::new(""), false) else {
                return false;
            };
            let (a, b) = (mesh.surface_strips(narrow), mesh.surface_strips(wide));
            let (a, b) = if far {
                (a.start, b.end - 1)
            } else {
                (a.end - 1, b.start)
            };
            mesh.strips[b].width <= mesh.strips[a].width * (1.0 + 1e-9)
        };
        let most = if dup { 250 - fine } else { 500 - fine };
        let lowest = (n + 1..=most).find(|k| even(*k));
        some.set(some.get() + usize::from(lowest.is_some()));
        prop_assert_eq!(j.strips, lowest.map(|k| k as i32));
        Ok(())
    });
    run.unwrap();
    assert!(some.get() > 50, "{} with a count", some.get());
}
