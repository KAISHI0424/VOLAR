//! T1598: the validation case files of `reference/theory/validation/`
//! (`volar_io::validation::parse_case`): every file parses, names a source,
//! and points at a model that loads; and the parser's refusals, each with
//! its exact line and message.

use volar_io::validation::{CaseError, Improvement, Kind, QUANTITIES, parse_case};
use volar_testdata::workspace_root;

#[test]
fn every_case_file_reads_and_names_its_source() {
    let dir = workspace_root().join("reference/theory/validation");
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    for path in &names {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let c = parse_case(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(c.source.len() > 40, "{}: a real source", path.display());
        let model = std::fs::read_to_string(dir.join(&c.model)).unwrap();
        volar_io::avl::parse_avl(&model).unwrap_or_else(|e| panic!("{}: {e:?}", c.model));
        for e in &c.expect {
            assert!(QUANTITIES.contains(&e.quantity.as_str()));
            assert!(e.band > 0.0 && e.band <= 0.1, "{}: {}", c.name, e.quantity);
        }
    }
    // The elliptic wing, as written.
    let text = std::fs::read_to_string(dir.join("elliptic-ar8.toml")).unwrap();
    let c = parse_case(&text.replace("\r\n", "\n")).unwrap();
    assert_eq!(c.kind, Kind::Analytic);
    assert_eq!(c.alpha, [0.0, 2.0]);
    let q: Vec<(&str, f64, f64)> = c
        .expect
        .iter()
        .map(|e| (e.quantity.as_str(), e.value, e.band))
        .collect();
    assert_eq!(q, [("e", 1.0, 0.005), ("CLa", 4.9058, 0.03)]);
    assert!(c.expect[0].source.is_none());
    assert!(c.expect[1].source.as_ref().unwrap().contains("Helmbold"));
    // Helmbold's value at A = 8, to the digits written.
    let a: f64 = 8.0;
    let helmbold = 2.0 * std::f64::consts::PI * a / (2.0 + (a * a + 4.0).sqrt());
    assert!((helmbold - 4.9058).abs() < 5e-5);
}

/// T1599: the Warren-12 wing's file holds the report's numbers: its edges at
/// the tip, and the areas, moment slope and span efficiency that follow.
#[test]
fn the_warren_wing_is_the_reports() {
    let dir = workspace_root().join("reference/theory/validation");
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let c = parse_case(&read("warren-12.toml")).unwrap();
    assert_eq!(
        (c.kind, c.model.as_str()),
        (Kind::Computed, "warren-12.avl")
    );
    let avl = volar_io::avl::parse_avl(&read("warren-12.avl")).unwrap();
    let [root, tip] = &avl.surfaces[0].sections[..] else {
        panic!("two sections")
    };
    let (lead, trail, y) = (1.27614, 1.60947, 0.94281);
    assert_eq!((root.xle, root.chord), ([0.0; 3], 1.0));
    assert_eq!(tip.xle, [lead, y, 0.0]);
    assert!((tip.chord - (trail - lead)).abs() < 1e-12);
    let mean = (1.0 + tip.chord) / 2.0;
    let h = &avl.header;
    assert!((h.sref - 2.0 * y * mean).abs() < 1e-6 && (h.cref - mean).abs() < 1e-6);
    assert_eq!((h.bref, h.xyz_ref), (2.0 * y, [0.0; 3]));
    // "This gives a taper ratio of 1/3 and an aspect ratio of 2.8284."
    assert!((h.bref * h.bref / h.sref - 2.8284).abs() < 5e-5);
    let value = |q: &str| c.expect.iter().find(|e| e.quantity == q).unwrap().value;
    assert_eq!((value("CLa"), value("Xnp")), (2.743, 0.751));
    // T3434: the two sources agree to the digits that each prints.
    assert_eq!(value("Cma"), -3.10);
    assert!((value("Cma") + value("CLa") * value("Xnp") / mean).abs() < 0.011);
    assert!((value("e") - 1.0 / 1.008).abs() < 5e-4);
}

/// T3420: the rectangular wing's file holds the report's numbers, and the
/// moment slope and span efficiency that follow.
#[test]
fn the_rectangular_wing_is_the_reports() {
    let dir = workspace_root().join("reference/theory/validation");
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let c = parse_case(&read("rectangular-ar2.toml")).unwrap();
    assert_eq!(
        (c.kind, c.model.as_str()),
        (Kind::Computed, "rectangular-ar2.avl")
    );
    let avl = volar_io::avl::parse_avl(&read("rectangular-ar2.avl")).unwrap();
    let [root, tip] = &avl.surfaces[0].sections[..] else {
        panic!("two sections")
    };
    // In chords, from the root's leading edge.
    assert_eq!((root.xle, root.chord), ([0.0; 3], 1.0));
    assert_eq!((tip.xle, tip.chord), ([0.0, 1.0, 0.0], 1.0));
    let h = &avl.header;
    assert_eq!((h.sref, h.cref, h.bref), (2.0, 1.0, 2.0));
    assert_eq!((h.bref * h.bref / h.sref, h.xyz_ref), (2.0, [0.0; 3]));
    let value = |q: &str| c.expect.iter().find(|e| e.quantity == q).unwrap().value;
    assert_eq!((value("CLa"), value("Xnp")), (2.4744, 0.20939));
    assert!((value("Cma") + 2.4744 * 0.20939).abs() < 5e-6);
    assert!((value("e") - 1.0 / 1.001).abs() < 5e-4);
    // Both numbers of a report whose scan is hard to read hold together: the
    // lattice's xcp, printed to four digits, is the kernel function's.
    assert_eq!(format!("{:.4}", value("Xnp")), "0.2094");
}

/// T1049: the swept wing's file is the report's wing (area 2.25 square feet,
/// span 3, chords 0.938 and 0.563, quarter-chord sweep 46.7 degrees), and its
/// two expected numbers are the printed 0.054 per degree and 27.0 percent of
/// the mean chord.
#[test]
fn the_swept_wing_is_the_reports() {
    let dir = workspace_root().join("reference/theory/validation");
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let c = parse_case(&read("swept-46.toml")).unwrap();
    assert_eq!((c.kind, c.model.as_str()), (Kind::Measured, "swept-46.avl"));
    let avl = volar_io::avl::parse_avl(&read("swept-46.avl")).unwrap();
    let [root, tip] = &avl.surfaces[0].sections[..] else {
        panic!("two sections")
    };
    let h = &avl.header;
    assert_eq!((h.sref, h.bref, h.mach), (2.25, 3.0, 0.13));
    assert_eq!(h.bref * h.bref / h.sref, 4.0);
    assert!((root.chord - 0.938).abs() < 6e-4 && (tip.chord - 0.563).abs() < 6e-4);
    assert_eq!(tip.chord / root.chord, 0.6);
    let quarter = |s: &volar_io::avl::Section| s.xle[0] + 0.25 * s.chord;
    let sweep = ((quarter(tip) - quarter(root)) / tip.xle[1]).atan();
    assert!((sweep.to_degrees() - 46.7).abs() < 1e-4, "{sweep}");
    // The mean chord and its leading edge, of a straight taper of 0.6.
    let mean = root.chord * 2.0 / 3.0 * (1.0 + 0.6 + 0.36) / 1.6;
    assert!((h.cref - mean).abs() < 1e-12 && (mean - 0.765).abs() < 1e-3);
    let y = h.bref / 6.0 * 2.2 / 1.6;
    let lead = tip.xle[0] * y / tip.xle[1];
    assert!((h.xyz_ref[0] - lead - 0.25 * mean).abs() < 1e-6);
    let expect = |q: &str| c.expect.iter().find(|e| e.quantity == q).unwrap();
    assert!((expect("CLa").value - f64::to_degrees(0.054)).abs() < 5e-4);
    let xnp = expect("Xnp");
    assert!((xnp.value - lead - 0.270 * mean).abs() < 1e-4);
    assert!((xnp.band * xnp.value - 0.01 * mean).abs() < 1e-4);
}

const GOOD: &str = "[case]\nname = \"W\"\nmodel = \"w.avl\"\nkind = \"measured\"\n\
                    source = \"S\"\nalpha = [0, 4]\n\n[[expect]]\nquantity = \"Cma\"\n\
                    value = -1\nband = 0.1\n";

fn err(text: &str) -> CaseError {
    parse_case(text).unwrap_err()
}

fn e(line: usize, message: &str) -> CaseError {
    CaseError {
        line,
        message: message.to_string(),
    }
}

#[test]
fn a_small_file() {
    let c = parse_case(GOOD).unwrap();
    assert_eq!(c.kind, Kind::Measured);
    assert_eq!(c.expect[0].line, 8);
    assert_eq!(c.expect[0].value, -1.0);
    assert_eq!(c.options, []);
}

/// T1600: the improved models a case asks for, in its order, and each
/// refusal at the line of the name, here in a list over several lines.
#[test]
fn options() {
    let with = |list: &str| {
        GOOD.replace(
            "alpha = [0, 4]\n",
            &format!("options = {list}\nalpha = [0, 4]\n"),
        )
    };
    let names = |list: &str| parse_case(&with(list)).unwrap().options;
    assert_eq!(names("[]"), []);
    assert_eq!(
        names("[\"body_velocity\", \"alpha_dot\"]"),
        [Improvement::BodyVelocity, Improvement::AlphaDot]
    );
    let known = "(known: alpha_dot, body_velocity)";
    assert_eq!(
        err(&with("[\n  \"alpha_dot\",\n  \"alpha-dot\"]")),
        e(8, &format!("unknown option \"alpha-dot\" {known}"))
    );
    assert_eq!(
        err(&with("[\"alpha_dot\", \"alpha_dot\"]")),
        e(6, "option \"alpha_dot\" given twice")
    );
    assert_eq!(
        err(&with("\"alpha_dot\"")),
        e(6, "`options` must be a list of names")
    );
    assert_eq!(
        err(&with("[1]")),
        e(6, "`options` must be a non-empty string")
    );
    assert_eq!(
        err(&GOOD.replace("value = -1", "options = []\nvalue = -1")),
        e(10, "unknown key `options` in [[expect]]")
    );
}

/// T3435: the counts of vortices along the chord, and each refusal.
#[test]
fn chordwise() {
    let with = |list: &str| {
        GOOD.replace(
            "alpha = [0, 4]\n",
            &format!("chordwise = {list}\nalpha = [0, 4]\n"),
        )
    };
    assert_eq!(parse_case(GOOD).unwrap().chordwise, []);
    for (list, counts) in [
        ("[]", vec![]),
        ("[3]", vec![3]),
        ("[1, 2, 40]", vec![1, 2, 40]),
    ] {
        assert_eq!(parse_case(&with(list)).unwrap().chordwise, counts, "{list}");
    }
    let whole = "`chordwise` must be whole numbers from 1 to 50";
    for (list, line, message) in [
        ("4", 6, "`chordwise` must be a list of numbers"),
        ("[1, \"a\"]", 6, "`chordwise` must be a finite number"),
        ("[0, 1]", 6, whole),
        ("[-2]", 6, whole),
        ("[1.5]", 6, whole),
        ("[1,\n  51]", 7, whole),
        ("[1,\n  4,\n  4]", 8, "`chordwise` must rise"),
        ("[4, 2]", 6, "`chordwise` must rise"),
    ] {
        assert_eq!(err(&with(list)), e(line, message), "{list}");
    }
}

#[test]
fn refusals() {
    assert_eq!(err("x = 1\n"), e(1, "unknown key `x` in the file"));
    assert_eq!(
        err("[[expect]]\nquantity = \"e\"\nvalue = 1\nband = 0.1\n"),
        e(0, "missing [case] table")
    );
    assert_eq!(
        err(&GOOD.replace("model = \"w.avl\"\n", "")),
        e(1, "[case] needs `model`")
    );
    assert_eq!(
        err(&GOOD.replace("\"measured\"", "\"guess\"")),
        e(
            4,
            "`kind` must be \"analytic\", \"computed\" or \"measured\", not \"guess\""
        )
    );
    assert_eq!(
        err(&GOOD.replace("source = \"S\"", "source = \" \"")),
        e(5, "`source` must be a non-empty string")
    );
    assert_eq!(
        err(&GOOD.replace("[0, 4]", "[3]")),
        e(6, "`alpha` needs at least two angles")
    );
    assert_eq!(
        err(&GOOD.replace("[0, 4]", "[0, \"a\"]")),
        e(6, "`alpha` must be a finite number")
    );
    assert_eq!(
        err(&GOOD.replace("\"Cma\"", "\"CDo\"")),
        e(
            9,
            "unknown quantity \"CDo\" (known: CLa, Cma, e, Xnp, Cmq+Cmad)"
        )
    );
    assert_eq!(
        err(&GOOD.replace("band = 0.1", "band = 0")),
        e(11, "`band` must be above 0")
    );
    assert_eq!(
        err(&GOOD.replace("band = 0.1\n", "")),
        e(8, "[[expect]] needs `band`")
    );
    assert_eq!(
        err(&GOOD.replace("value = -1", "value = -1\nunit = 1")),
        e(11, "unknown key `unit` in [[expect]]")
    );
    let head = &GOOD[..GOOD.find("[[expect]]").unwrap()];
    assert_eq!(err(head), e(0, "no [[expect]] table"));
    assert_eq!(err("[case\n").line, 1);
}
