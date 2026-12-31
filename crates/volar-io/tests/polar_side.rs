//! T3065: a section-polar side file read line by line
//! (`volar_io::polar_side::SideReader`): each refused line has its own words
//! and the lines after it are still read. What the tables hold and the
//! refusals' order are tested on the solver's readers
//! (volar-aero's polar_side_file.rs and side_flaps.rs).

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::polar_side::{
    FlapLines, SideFileError, SideLine, SideReader, polar_file_spans, refused_lines, side_words,
};

const A: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n5e5,0,8,0.9,0.016,-0.05\n";
const OTHER_ROWS: &str =
    "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n5e5,0,9,0.9,0.016,-0.05\n";
const TWO: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n1e6,0,-4,-0.3,0.011,-0.02\n";

/// A wing of three sections and a fin of two, with a flap and an aileron.
fn model() -> AvlFile {
    let section = |y: u32, more: &str| format!("SECTION\n0 {y} 0 1 0\n{more}");
    let text = [
        "m\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1\n",
        &section(0, "CONTROL\nflap 1 0.7\n"),
        &section(1, "CONTROL\nflap 1 0.7\nCONTROL\naileron 1 0.7\n"),
        &section(2, "CONTROL\naileron 1 0.7\n"),
        "SURFACE\nFin\n4 1\n",
        &section(0, ""),
        &section(1, ""),
    ]
    .concat();
    parse_avl(&text).unwrap()
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-io-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in [("a.csv", A), ("b.csv", OTHER_ROWS), ("two.csv", TWO)] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

type Read = Vec<Result<Option<SideLine>, SideFileError>>;

fn read(text: &str, dir: &Path, flaps: FlapLines) -> (Read, usize) {
    let file = model();
    let mut reader = SideReader::new(text, &file, dir, flaps);
    let lines = text.lines().enumerate();
    let read = lines.map(|(k, l)| reader.read(k + 1, l)).collect();
    let tables = reader.tables().len();
    assert_eq!(reader.into_tables().len(), tables);
    (read, tables)
}

/// The refusals of `text`, a line each, in the words `volar check` prints.
fn refusals(text: &str, dir: &Path, flaps: FlapLines) -> Vec<String> {
    let (read, _) = read(text, dir, flaps);
    let refused = read.iter().enumerate().filter_map(|(k, r)| {
        let e = r.as_ref().err()?;
        assert_eq!(e.line(), k + 1, "{e}");
        Some(
            e.to_string()
                .replace(&format!("{}", dir.join("").display()), "DIR/"),
        )
    });
    refused.collect()
}

#[test]
fn every_refused_line_is_told_and_the_others_read() {
    let dir = folder("side-lines");
    let text = "\
# a comment

Wing, 1, a.csv
Wnig, 2, a.csv
Wing, 4, a.csv
Wing, 2
Wing, 1, b.csv
Wing, 2, none.csv
Wing, 3, a.csv ;b.csv
Wing, 3, a.csv
Fin, 1, a.csv
Fin, 2, a.csv; two.csv
flap flap, 0 = a.csv; 10 = a.csv
flap flap, 0 = a.csv
flap flpa, 0 = a.csv
flap aileron, 0 = a.csv; ten = a.csv
";
    let (all, tables) = read(text, &dir, FlapLines::Read);
    let got: Vec<&SideLine> = all
        .iter()
        .filter_map(|r| r.as_ref().ok()?.as_ref())
        .collect();
    let section = |surface, section| SideLine::Section {
        surface,
        section,
        table: 0,
    };
    // The one file that several sections name is one table.
    assert_eq!((got.len(), tables), (4, 1), "{got:?}");
    // T3069: line 10 is read though line 9 named its section before.
    assert_eq!(got[..3], [&section(0, 0), &section(0, 2), &section(1, 0)]);
    let SideLine::Flap {
        control,
        deflections,
        polars,
    } = got[3]
    else {
        panic!("{got:?}")
    };
    assert_eq!((*control, &deflections[..]), (0, &[0.0, 10.0][..]));
    assert_eq!((polars.len(), &polars[1].alpha[..]), (2, &[-4.0, 8.0][..]));
    let missing = std::fs::read(dir.join("none.csv")).unwrap_err();
    assert_eq!(
        refusals(text, &dir, FlapLines::Read),
        [
            "line 4: no surface is named Wnig; did you mean `Wing`?",
            "line 5: section 4 is not a number from 1 to 3",
            "line 6: expected `surface, section, polar file`",
            "line 7: this section already has a polar (line 3)",
            &format!("line 8: DIR/none.csv: {missing}"),
            "line 9: DIR/b.csv: a second polar at Re 500000 and Mach 0 for this section",
            "line 12: DIR/two.csv: a second polar at Re 500000 and Mach 0 for this section",
            "line 14: this control already has a flap table (line 13)",
            "line 15: no control is named flpa; did you mean `flap`?",
            "line 16: \"ten\" is not a deflection in degrees",
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Flap lines where they are of no use, beside `swept`, and tables that
/// don't fit together.
#[test]
fn flap_lines() {
    let dir = folder("side-flaps");
    let line = "flap flap, 0 = a.csv; 10 = a.csv\n";
    let no_use = "line 1: flap tables are only read by `volar stall`, `volar solve --decamber` and `volar check`";
    assert_eq!(refusals(line, &dir, FlapLines::Refused), [no_use]);
    let swept = format!("{line}swept\nWing, 1, a.csv\n");
    let (read, tables) = read(&swept, &dir, FlapLines::Read);
    assert_eq!((&read[1], tables), (&Ok(None), 1));
    assert_eq!(
        refusals(&swept, &dir, FlapLines::Read),
        ["line 1: flap tables don't go with the `swept` line"]
    );
    for (line, why) in [
        (
            "flap flap",
            "expected `flap control, degrees = polar file; degrees = polar file; ...`",
        ),
        (
            "flap flap, 10 = a.csv; 0 = a.csv",
            "flap table: deflections must increase: 0 after 10",
        ),
        (
            "flap flap, 0 = a.csv; 10 = b.csv",
            "flap table: the polar at 10 deg has other alpha rows than the one at 0 deg",
        ),
        (
            "flap flap, 0 = two.csv",
            "DIR/two.csv: 2 polars; a flap table takes one per deflection",
        ),
    ] {
        let got = refusals(line, &dir, FlapLines::Read);
        assert_eq!(got, [format!("line 1: {why}")]);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3067: where a line names its polar files, which are the ones the reader
/// opens.
#[test]
fn the_files_that_a_line_names() {
    let model = model();
    let names = |line: &'static str, with: Option<&AvlFile>| -> Vec<&'static str> {
        let spans = polar_file_spans(line, with);
        spans.into_iter().map(|s| &line[s]).collect()
    };
    for (line, want) in [
        ("Wing, 1, a.csv", vec!["a.csv"]),
        (
            "  Wing ,2,  sub/a b.csv ;two.csv  ",
            vec!["sub/a b.csv", "two.csv"],
        ),
        (
            "Fl\u{fc}gel, 1, \u{e9}t\u{e9}.csv",
            vec!["\u{e9}t\u{e9}.csv"],
        ),
        (
            "flap flap, -10 = up.csv; 0=0 deg.csv",
            vec!["up.csv", "0 deg.csv"],
        ),
        ("flap, 1, a.csv", vec![]),
        ("# Wing, 1, a.csv", vec![]),
        ("swept", vec![]),
        ("", vec![]),
        ("Wing, 1", vec![]),
        ("Wing, 1,", vec![]),
        ("Wing, 1, a.csv, b.csv", vec![]),
        ("Wing, 1, a.csv;; b.csv", vec!["a.csv", "b.csv"]),
        ("flap flap", vec![]),
        ("flap flap, 10; 20 = b.csv", vec!["b.csv"]),
    ] {
        assert_eq!(names(line, Some(&model)), want, "{line:?}");
        assert_eq!(names(line, None), want, "{line:?} without the model");
    }
    // A surface of the keyword's name has sections.
    let mut named = model.clone();
    named.surfaces[1].name = "flap".to_string();
    assert_eq!(names("flap, 1, a.csv", Some(&named)), ["a.csv"]);
    // The reader opens the same ones: each good alone, the next one missing.
    let dir = folder("side-names");
    for line in [
        "Wing, 1, a.csv ; two.csv; gone.csv",
        "flap flap, 0 = a.csv; 5 = a.csv; 10 = gone.csv",
    ] {
        let mut reader = SideReader::new(line, &model, &dir, FlapLines::Read);
        let error = match reader.read(1, line).unwrap_err() {
            // The first one's polar again.
            SideFileError::Csv { path, message, .. } if message.starts_with("a second") => {
                assert_eq!(path, dir.join(names(line, Some(&model))[1]));
                continue;
            }
            e => e.to_string(),
        };
        let last = dir.join(names(line, Some(&model))[2]);
        assert!(
            error.starts_with(&format!("line 1: {}: ", last.display())),
            "{error}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// [`model`] with the surfaces `names`, of two sections each.
fn named(names: &[&str]) -> AvlFile {
    let mut file = model();
    let surface = file.surfaces[1].clone();
    file.surfaces = names
        .iter()
        .map(|n| {
            let mut s = surface.clone();
            s.name = n.to_string();
            s
        })
        .collect();
    file
}

/// T3851: a surface's name may hold commas: what a line reads as, the words
/// and the files it names, and the refusals.
#[test]
fn a_surface_name_with_commas() {
    let dir = folder("comma-names");
    let file = named(&["Fin", "Fin, large", "Fin, 1", "flap a, b", "A,b;c"]);
    let read = |line: &str| {
        let read = SideReader::new(line, &file, &dir, FlapLines::Read).read(1, line);
        read.map(|l| match l {
            Some(SideLine::Section {
                surface, section, ..
            }) => (file.surfaces[surface].name.clone(), section + 1),
            other => panic!("{line}: {other:?}"),
        })
        .map_err(|e| e.to_string())
    };
    for (line, name, section) in [
        ("Fin, 1, a.csv", "Fin", "1"),
        ("  Fin, large , 2, a.csv ", "Fin, large", "2"),
        ("Fin, 1, 2, a.csv", "Fin, 1", "2"),
        ("flap a, b, 1, a.csv", "flap a, b", "1"),
        ("A,b;c, 1, a.csv", "A,b;c", "1"),
    ] {
        let k: usize = section.parse().unwrap();
        assert_eq!(read(line), Ok((name.to_string(), k)), "{line}");
        let words = side_words(line, Some(&file)).unwrap();
        assert!(!words.flap);
        assert_eq!(&line[words.name], name);
        assert_eq!(&line[words.section.unwrap()], section);
        let files = polar_file_spans(line, Some(&file));
        assert_eq!(files.len(), 1, "{line}");
        assert_eq!(&line[files[0].clone()], "a.csv");
    }
    let shape = "line 1: expected `surface, section, polar file`";
    for (line, why) in [
        ("Fin, large", shape),
        ("Fin, large, 1", shape),
        ("Fin, large, 1, a.csv, a.csv", shape),
        ("Fin, 1, 2, a.csv, a.csv", shape),
        ("Nose, 1, a.csv, a.csv", shape),
        (
            "Fin, 3, a.csv",
            "line 1: section 3 is not a number from 1 to 2",
        ),
        (
            "Fin, large, 3, a.csv",
            "line 1: section 3 is not a number from 1 to 2",
        ),
        (
            "Fni, large, 1, a.csv",
            "line 1: no surface is named Fni, large; did you mean `Fin, large`?",
        ),
        ("Nose, 1, a.csv", "line 1: no surface is named Nose"),
    ] {
        assert_eq!(read(line), Err(why.to_string()), "{line}");
    }
    // Without such names a line with a comma too many reads as before.
    let plain = named(&["Wing"]);
    for line in ["Wing, 1, a.csv, b.csv", "Wnig, 1, a.csv, b.csv"] {
        let read = SideReader::new(line, &plain, &dir, FlapLines::Read).read(1, line);
        assert_eq!(read.unwrap_err().to_string(), shape, "{line}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

proptest! {
    /// T3851: whatever the surfaces' names, as long as they differ, a line of
    /// each section is read as that section's.
    #[test]
    fn a_line_of_any_name_finds_its_section(
        names in prop::collection::btree_set("[Ab1 ,;=]{0,6}[Ab1,;=]|flap( [ab,]{0,4}[ab])?", 1..6)
    ) {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let plain = names.iter().all(|n| n.trim() == *n);
        prop_assume!(plain);
        let dir = folder("any-names");
        let file = named(&names);
        for (s, name) in names.iter().enumerate() {
            for k in 1..=2 {
                let line = format!("{name}, {k}, a.csv");
                let read = SideReader::new(&line, &file, &dir, FlapLines::Read).read(1, &line);
                let want = SideLine::Section { surface: s, section: k - 1, table: 0 };
                prop_assert_eq!(read, Ok(Some(want)), "{:?} of {:?}", line, names);
                let words = side_words(&line, Some(&file)).unwrap();
                prop_assert_eq!(&line[words.name], *name);
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// T3069: a refused line leaves its section or control to the lines after
/// it, and the solving commands' reader stops at the first one as before.
#[test]
fn a_refused_line_claims_nothing() {
    let (model, dir) = (model(), folder("side-claims"));
    let missing = std::fs::read(dir.join("none.csv")).unwrap_err();
    let refused = |text: &str| -> Vec<String> {
        let refused = refused_lines(text, &model, &dir, FlapLines::Read);
        let place = dir.join("").display().to_string();
        let words = refused.iter().map(|e| e.to_string().replace(&place, ""));
        words.collect()
    };
    let no_file = |line: usize| format!("line {line}: none.csv: {missing}");
    // The good line between is the one that a third repeats.
    let text = "Wing, 1, none.csv\nWing, 1, a.csv\nWing, 1, none.csv\nWing, 1, a.csv\n";
    let again = |line: usize| format!("line {line}: this section already has a polar (line 2)");
    assert_eq!(refused(text), [no_file(1), again(3), again(4)]);
    let text = "flap flap, 0 = none.csv\nflap flap, ten = a.csv\nflap flap, 5 = a.csv; 0 = a.csv\n\
                flap flap, 0 = a.csv\nflap flap, 0 = a.csv\n";
    assert_eq!(
        refused(text),
        [
            no_file(1),
            "line 2: \"ten\" is not a deflection in degrees".to_string(),
            "line 3: flap table: deflections must increase: 0 after 5".to_string(),
            "line 5: this control already has a flap table (line 4)".to_string(),
        ]
    );
    // Two missing files of one section: each says its own.
    assert_eq!(
        refused("Fin, 2, none.csv\nFin, 2, none.csv\n"),
        [no_file(1), no_file(2)]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
