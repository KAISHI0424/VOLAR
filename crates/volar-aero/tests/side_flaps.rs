//! T1594: flap lines of a section-polar side file
//! (`volar_aero::side_flaps`): what is read, every refusal with its line and
//! message, the first of several faults, and lines written and read back.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use volar_aero::decamber::FlapTableProblem;
use volar_aero::polar::{SideFileError, read_side_file};
use volar_aero::side_flaps::{
    FlapLineProblem, SideFlap, read_side_file_with_flaps, write_flap_line,
};
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::polar::{PolarSet, write_polar_csv};

/// A wing with a flap and an aileron, and a surface named like a flap line.
fn plane() -> AvlFile {
    parse_avl(
        "Plane\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
         SURFACE\nWing\n4 1.0 8 1.0\nYDUPLICATE\n0.0\n\
         SECTION\n0 0 0 1 0\nCONTROL\nflap 1.0 0.75 0 0 0 1\n\
         SECTION\n0 4 0 1 0\nCONTROL\nflap 1.0 0.75 0 0 0 1\n\
         CONTROL\naileron 1.0 0.75 0 0 0 -1\n\
         SURFACE\nflap fence\n4 1.0 4 1.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 0 1 1 0\n",
    )
    .unwrap()
}

/// A polar shifted up by `shift`, on `rows` rows.
fn polar(shift: f64, rows: i32) -> PolarSet {
    let alpha: Vec<f64> = (0..rows).map(f64::from).collect();
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        cl: alpha.iter().map(|a| 0.1 * a + shift).collect(),
        cd: vec![0.01; alpha.len()],
        cm: vec![0.0; alpha.len()],
        alpha,
    }
}

/// A folder with polars `a`, `b` and `c`, `short` with fewer rows, `two`
/// with two Mach numbers and `bad`, not a polar.
fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-flaps-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let write = |name: &str, sets: &[PolarSet]| {
        std::fs::write(d.join(name), write_polar_csv(sets)).unwrap();
    };
    write("a.csv", &[polar(0.0, 5)]);
    write("b.csv", &[polar(0.4, 5)]);
    write("c.csv", &[polar(0.7, 5)]);
    write("short.csv", &[polar(0.4, 4)]);
    let fast = PolarSet {
        mach: 0.5,
        ..polar(0.0, 5)
    };
    write("two.csv", &[polar(0.0, 5), fast]);
    std::fs::write(d.join("bad.csv"), "re,mach\n1,2\n").unwrap();
    d
}

fn read(text: &str, dir: &Path) -> Result<Vec<SideFlap>, SideFileError> {
    read_side_file_with_flaps(text, &plane(), dir).map(|r| r.1)
}

#[test]
fn the_lines_among_the_others() {
    let dir = folder("lines");
    let text = "# polars\nWing, 1, a.csv\n  flap aileron ,-5=b.csv;0 = a.csv ; 5.5 = c.csv\n\
                flap fence, 2, b.csv\n\nflap\tflap, 0 = a.csv\nWing, 2, c.csv\n";
    let file = plane();
    let (polars, flaps) = read_side_file_with_flaps(text, &file, &dir).unwrap();
    // The surface lines as without the flap lines.
    let plain = "Wing, 1, a.csv\nflap fence, 2, b.csv\nWing, 2, c.csv\n";
    assert_eq!(polars, read_side_file(plain, &file, &dir).unwrap());
    let names = file.control_names();
    assert_eq!(flaps.len(), 2);
    assert_eq!(names[flaps[0].control], "aileron");
    assert_eq!(flaps[0].table.deflections(), [-5.0, 0.0, 5.5]);
    assert_eq!(flaps[0].table.polar_at(-5.0), Some(polar(0.4, 5)));
    assert_eq!(flaps[0].table.polar_at(5.5), Some(polar(0.7, 5)));
    assert_eq!(names[flaps[1].control], "flap");
    assert_eq!(flaps[1].table.deflections(), [0.0]);
    // Without flap lines, none.
    assert_eq!(read(plain, &dir), Ok(vec![]));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn refusals() {
    let dir = folder("refused");
    let syntax = "expected `flap control, degrees = polar file; degrees = polar file; ...`";
    let twice = "flap flap, 0 = a.csv\n\nflap flap, 0 = b.csv";
    let at = |name: &str| dir.join(name).display().to_string();
    let bad = std::fs::read_to_string(dir.join("bad.csv")).unwrap();
    let bad = volar_io::polar::read_polar_csv(&bad).unwrap_err();
    let missing = std::fs::read_to_string(dir.join("none.csv")).unwrap_err();
    for (text, line, message) in [
        ("flap", 1, syntax.to_string()),
        ("flap flap", 1, syntax.to_string()),
        ("flap, 0 = a.csv", 1, syntax.to_string()),
        ("\nflap flap,", 2, syntax.to_string()),
        ("flap flap, a.csv", 1, syntax.to_string()),
        ("flap flap, 0 = a.csv;", 1, syntax.to_string()),
        ("flap flap, 0 = ; 5 = b.csv", 1, syntax.to_string()),
        ("flap flap, = a.csv", 1, syntax.to_string()),
        ("flap flap, 0 = a.csv, 5 = b.csv", 1, syntax.to_string()),
        (
            "#\nflap slat, 0 = a.csv",
            2,
            "no control is named slat".into(),
        ),
        (
            "flap flap, 0 = a.csv\nswept",
            1,
            "flap tables don't go with the `swept` line".into(),
        ),
        (
            twice,
            3,
            "this control already has a flap table (line 1)".into(),
        ),
        (
            "flap flap, zero = a.csv",
            1,
            "\"zero\" is not a deflection in degrees".into(),
        ),
        (
            "flap flap, 0 = a.csv; inf = b.csv",
            1,
            "\"inf\" is not a deflection in degrees".into(),
        ),
        (
            "flap flap, 0 = two.csv",
            1,
            format!(
                "{}: 2 polars; a flap table takes one per deflection",
                at("two.csv")
            ),
        ),
        (
            "flap flap, 0 = bad.csv",
            1,
            format!("{}: {bad}", at("bad.csv")),
        ),
        (
            "flap flap, 0 = none.csv",
            1,
            format!("{}: {missing}", at("none.csv")),
        ),
        (
            "flap flap, 5 = a.csv; 0 = b.csv",
            1,
            "flap table: deflections must increase: 0 after 5".into(),
        ),
        (
            "Wing, 1, a.csv\nflap flap, 0 = a.csv; 10 = short.csv",
            2,
            "flap table: the polar at 10 deg has other alpha rows than the one at 0 deg".into(),
        ),
    ] {
        let e = read(text, &dir).unwrap_err();
        assert_eq!(e.line(), line, "{text}");
        assert_eq!(e.to_string(), format!("line {line}: {message}"), "{text}");
    }
    assert_eq!(
        read("flap flap, 5 = a.csv; 5 = b.csv", &dir),
        Err(SideFileError::Flap {
            line: 1,
            problem: FlapLineProblem::Table(FlapTableProblem::NotIncreasing {
                previous: 5.0,
                next: 5.0
            }),
        })
    );
    // The first of two faults, whichever kind it is.
    let (surface, flap) = ("Tail, 1, a.csv", "flap slat, 0 = a.csv");
    let e = read(&format!("{surface}\n{flap}\n"), &dir).unwrap_err();
    assert_eq!(e.to_string(), "line 1: no surface is named Tail");
    let e = read(&format!("{flap}\n{surface}\n"), &dir).unwrap_err();
    assert_eq!(e.to_string(), "line 1: no control is named slat");
    // T2981: the one meant by a name in another case.
    let e = read("flap Flap, 0 = a.csv", &dir).unwrap_err();
    assert_eq!(
        e.to_string(),
        "line 1: no control is named Flap; did you mean `flap`?"
    );
    // The plain reader has no use for them.
    let e = read_side_file("Wing, 1, a.csv\nflap flap, 0 = a.csv\n", &plane(), &dir);
    let e = e.unwrap_err();
    assert_eq!(
        e.to_string(),
        "line 2: flap tables are only read by `volar stall`, `volar solve --decamber` and \
         `volar check`"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3852: a control's name may hold commas, as a surface's may.
#[test]
fn a_control_name_with_commas() {
    let file = |names: &[&str]| {
        let mut file = volar_io::avl::parse_avl(&volar_testdata::doc_text(
            "reference/avl-3.52/runs/test.avl",
        ))
        .unwrap();
        let mut sections = file.surfaces.iter_mut().flat_map(|s| &mut s.sections);
        let mut control = sections.find_map(|s| s.controls.pop()).unwrap();
        for section in file.surfaces.iter_mut().flat_map(|s| &mut s.sections) {
            section.controls.clear();
        }
        for name in names {
            control.name = (*name).to_string();
            control.name_bytes = name.as_bytes().to_vec();
            file.surfaces[0].sections[0].controls.push(control.clone());
        }
        file
    };
    let other = file(&["flap", "a", "a,b"]);
    let dir = folder("comma-controls");
    for name in ["a.csv", "b.csv"] {
        std::fs::write(
            dir.join(name),
            "re,mach,alpha,cl,cd,cm\n1e5,0,0,0,0.01,0\n1e5,0,5,0.5,0.01,0\n",
        )
        .unwrap();
    }
    let model = file(&["flap", "flap,l", "a,b,c"]);
    for name in ["flap", "flap,l", "a,b,c"] {
        let line = write_flap_line(name, &[(0.0, "a.csv"), (10.0, "b.csv")]).unwrap();
        assert_eq!(line, format!("flap {name}, 0 = a.csv; 10 = b.csv\n"));
        let read = read_side_file_with_flaps(&line, &model, &dir);
        let (_, flaps) = read.unwrap_or_else(|e| panic!("{line}{e}"));
        assert_eq!(flaps.len(), 1);
        assert_eq!(model.control_names()[flaps[0].control], name);
    }
    let refused = |line: &str, model| {
        let read = read_side_file_with_flaps(line, model, &dir);
        read.err().unwrap().to_string()
    };
    assert_eq!(
        refused("flap flpa,l, 0 = a.csv; 10 = b.csv", &model),
        "line 1: no control is named flpa,l; did you mean `flap,l`?"
    );
    // T3853: also where the part before the comma is a control.
    for (wrong, meant) in [("flap,r", "flap,l"), ("a,b,d", "a,b,c")] {
        let line = format!("flap {wrong}, 0 = a.csv; 10 = b.csv");
        let want = format!("line 1: no control is named {wrong}; did you mean `{meant}`?");
        assert_eq!(refused(&line, &model), want);
    }
    // Without a control like it, the line's shape is what is wrong.
    let line = "flap flap,r, 0 = a.csv";
    assert_eq!(refused(line, &other), refused("flap flap", &other));
    // A comma for a semicolon says the same with and without such names.
    let line = "flap flap, 0 = a.csv, 10 = b.csv";
    assert_eq!(refused(line, &model), refused(line, &file(&["flap"])));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn lines_that_would_not_read_back_are_not_written() {
    for (control, polars) in [
        ("flap", &[][..]),
        ("", &[(0.0, "a.csv")]),
        (" flap", &[(0.0, "a.csv")]),
        ("flap", &[(f64::NAN, "a.csv")]),
        ("flap", &[(0.0, "a.csv"), (1.0, "")]),
        ("flap", &[(0.0, "a;b.csv")]),
        ("flap", &[(0.0, "a,b.csv")]),
        ("flap", &[(0.0, "a.csv ")]),
        ("flap", &[(0.0, "a\n.csv")]),
    ] {
        assert_eq!(
            write_flap_line(control, polars),
            None,
            "{control:?} {polars:?}"
        );
    }
}

proptest! {
    /// Any increasing deflections and polars come back bit for bit.
    #[test]
    fn written_lines_read_back(
        mut degrees in proptest::collection::vec(-60.0f64..60.0, 1..6),
        shifts in proptest::collection::vec(-1.0f64..1.0, 6),
        rows in 2i32..8,
        aileron: bool,
    ) {
        degrees.sort_by(f64::total_cmp);
        degrees.dedup();
        let dir = folder(&format!("round-{rows}-{}-{}", degrees.len(), degrees[0].to_bits()));
        let names: Vec<String> = (0..degrees.len()).map(|k| format!("p = {k}.csv")).collect();
        for (name, &shift) in names.iter().zip(&shifts) {
            std::fs::write(dir.join(name), write_polar_csv(&[polar(shift, rows)])).unwrap();
        }
        let list: Vec<(f64, &str)> =
            degrees.iter().zip(&names).map(|(&d, n)| (d, n.as_str())).collect();
        let control = if aileron { "aileron" } else { "flap" };
        let flaps = read(&write_flap_line(control, &list).unwrap(), &dir).unwrap();
        prop_assert_eq!(flaps.len(), 1);
        let file = plane();
        prop_assert_eq!(file.control_names()[flaps[0].control], control);
        prop_assert_eq!(flaps[0].table.deflections(), &degrees[..]);
        for (&d, &shift) in degrees.iter().zip(&shifts) {
            prop_assert_eq!(flaps[0].table.polar_at(d), Some(polar(shift, rows)));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
