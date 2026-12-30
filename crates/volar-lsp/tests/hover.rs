//! T507: hover help on `.avl` keywords and numbers.

use std::collections::BTreeSet;
use std::path::Path;

use lsp_types::{Hover, HoverContents, Position};
use proptest::prelude::*;
use volar_lsp::hover::{avl_hover, column_markdown, keyword_doc, keyword_markdown};
use volar_lsp::layout::{Data, KEYWORDS, Role, data_fields, fields, roles};
use volar_testdata::{runs_dir, workspace_root};

fn read(path: &Path) -> String {
    volar_io::text::decode(&std::fs::read(path).unwrap())
        .text
        .into_owned()
}

fn vanilla() -> String {
    read(&runs_dir().join("vanilla.avl"))
}

fn text_of(h: &Hover) -> &str {
    match &h.contents {
        HoverContents::Markup(m) => &m.value,
        other => panic!("not markup: {other:?}"),
    }
}

/// `line:character -> start-end | text`, or `none`.
fn show(text: &str, line: u32, ch: u32) -> String {
    match avl_hover(text, Position::new(line, ch)) {
        None => format!("{line}:{ch} none"),
        Some(h) => {
            let r = h.range.unwrap();
            assert_eq!((r.start.line, r.end.line), (line, line));
            format!(
                "{line}:{ch} {}-{} | {}",
                r.start.character,
                r.end.character,
                text_of(&h).replace('\n', "\\n")
            )
        }
    }
}

/// The 4-letter keys the parser matches on (`volar-io` `avl/parse.rs`).
fn parser_keys() -> BTreeSet<String> {
    let src =
        std::fs::read_to_string(workspace_root().join("crates/volar-io/src/avl/parse.rs")).unwrap();
    let start = src.find("\"EOF \" => {").expect("keyword match");
    let mut keys = BTreeSet::new();
    for line in src[start..].lines() {
        let t = line.trim_start();
        let t = t.strip_prefix("k @ (").unwrap_or(t);
        if !t.starts_with('"') || !t.trim_end().ends_with("=> {") {
            continue;
        }
        for part in t.split('|') {
            let p = part
                .trim()
                .trim_end_matches("=> {")
                .trim()
                .trim_end_matches(')');
            let p = p.trim().trim_matches('"');
            if p.len() == 4 {
                keys.insert(p.to_string());
            }
        }
    }
    keys
}

#[test]
fn every_parser_keyword_has_a_hover() {
    let keys = parser_keys();
    assert!(keys.len() >= 24, "found only {keys:?}");
    let listed: BTreeSet<String> = KEYWORDS.iter().map(|k| k.to_string()).collect();
    assert_eq!(listed, keys, "layout::KEYWORDS differs from the parser");
    let missing: Vec<_> = keys.iter().filter(|k| keyword_doc(k).is_none()).collect();
    assert!(missing.is_empty(), "keywords without hover: {missing:?}");
    // Each doc names the keyword with its 4-letter key and has text.
    for k in &keys {
        let d = keyword_doc(k).unwrap();
        assert_eq!(&format!("{:<4}", &d.name[..d.name.len().min(4)]), k);
        assert!(d.text.ends_with('.'), "{k}");
    }
    assert_eq!(keyword_doc("XXXX"), None);
}

#[test]
fn every_column_has_a_name_and_meaning() {
    use Data::*;
    let all = [
        Mach,
        Symmetry,
        RefDims,
        RefPoint,
        Cdp,
        Core,
        SurfaceSpacing,
        BodySpacing,
        Component,
        YDuplicate,
        Scale,
        Translate,
        Angle,
        Cdcl,
        Section,
        Naca,
        AirfoilPoint,
        Claf,
        Control,
        Design,
        BodySection,
        XRange,
    ];
    let counts: Vec<usize> = all.iter().map(|d| d.columns().len()).collect();
    // As many columns as AVL reads on each line.
    assert_eq!(
        counts,
        [
            1, 3, 3, 3, 1, 3, 4, 2, 1, 1, 3, 3, 1, 6, 7, 1, 2, 1, 7, 2, 5, 2
        ]
    );
    for d in all {
        for (i, c) in d.columns().iter().enumerate() {
            assert!(!c.name.is_empty() && !c.meaning.is_empty(), "{d:?} {i}");
            assert!(column_markdown(d, i).is_some());
        }
        assert_eq!(column_markdown(d, d.columns().len()), None);
    }
}

#[test]
fn keyword_markdown_shows_the_lines_it_takes() {
    assert_eq!(
        keyword_markdown(&keyword_doc("SURF").unwrap()),
        "**SURFACE**\n\nStarts a lifting surface, defined until the next SURFACE or BODY keyword or the end of the file.\n\n```avl\nSURFACE\nsurface name\nNchord  Cspace  [ Nspan  Sspace ]\n```"
    );
    assert_eq!(
        keyword_markdown(&keyword_doc("EOF ").unwrap()),
        "**EOF**\n\nEnd of the configuration: AVL stops reading here."
    );
}

#[test]
fn vanilla_roles() {
    let t = vanilla();
    let got: Vec<String> = roles(&t)
        .iter()
        .take(16)
        .map(|r| format!("{} {:?}", r.line.number, r.role))
        .collect();
    assert_eq!(
        got,
        [
            "1 Title",
            "3 Data(Mach)",
            "5 Data(Symmetry)",
            "7 Data(RefDims)",
            "9 Data(RefPoint)",
            "13 Keyword(\"SURF\")",
            "14 Name",
            "16 Data(SurfaceSpacing)",
            "18 Keyword(\"YDUP\")",
            "19 Data(YDuplicate)",
            "21 Keyword(\"ANGL\")",
            "22 Data(Angle)",
            "24 Keyword(\"SECT\")",
            "26 Data(Section)",
            "28 Keyword(\"AFIL\")",
            "29 FileName",
        ]
    );
}

#[test]
fn exact_hover_text_on_vanilla() {
    let t = vanilla();
    let got: Vec<String> = [
        (0, 3),
        (1, 0),
        (2, 1),
        (12, 0),
        (13, 1),
        (15, 0),
        (15, 23),
        (25, 24),
        (26, 0),
        (27, 4),
        (28, 3),
        (32, 0),
        (32, 16),
        (32, 31),
        (37, 0),
        (38, 1),
    ]
    .iter()
    .map(|&(l, c)| show(&t, l, c))
    .collect();
    let want =
        std::fs::read_to_string(workspace_root().join("crates/volar-lsp/tests/hover/vanilla.txt"));
    let got = got.join("\n") + "\n";
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::write(
            workspace_root().join("crates/volar-lsp/tests/hover/vanilla.txt"),
            &got,
        )
        .unwrap();
        return;
    }
    assert_eq!(got, want.unwrap().replace("\r\n", "\n"));
}

#[test]
fn notes_after_the_numbers_get_no_column_hover() {
    // "Mach" after the number and "twist ..." after dAinc are notes.
    let t = "T\n0.0  Mach\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n8 1.0 Nchord Cspace\nANGLE\n 1.0 twist bias\n";
    assert_eq!(
        show(t, 1, 0),
        "1:0 0-3 | **Mach** - default freestream Mach number for the Prandtl-Glauert correction\\n\\nheader line 2: Mach, column 1"
    );
    assert_eq!(show(t, 1, 6), "1:6 none");
    assert!(show(t, 7, 2).starts_with("7:2 2-5 | **Cspace**"));
    assert_eq!(show(t, 7, 7), "7:7 none");
    assert!(show(t, 9, 1).starts_with("9:1 1-4 | **dAinc** (degrees)"));
    assert_eq!(show(t, 9, 6), "9:6 none");
}

#[test]
fn xrange_control_and_body_hovers() {
    let t = "T\n0\n0 0 0\n1 1 1\n0 0 0\nBODY\nFuse\n15 1.0\nBFILE 0.0 0.8\nfuse.dat\nSURFACE\nW\n8 1\nSECTION\n0 0 0 1 0\nNACA 0.8 1.0\n2412\nCONTROL\nflap 1 0.75 0 0 0 1\nDESIGN\ntw -0.5\n";
    assert_eq!(show(t, 6, 0), "6:0 0-4 | **Body name**");
    assert!(show(t, 7, 3).starts_with("7:3 3-6 | **Bspace**"));
    assert!(show(t, 8, 0).starts_with("8:0 0-5 | **BFILE**"));
    assert!(show(t, 8, 10).starts_with("8:10 10-13 | **X2** - end of the x/c range"));
    assert!(show(t, 9, 2).starts_with("9:2 0-8 | **Body shape file**"));
    assert_eq!(show(t, 11, 0), "11:0 0-1 | **Surface name**");
    assert!(show(t, 15, 6).starts_with("15:6 5-8 | **X1**"));
    assert!(show(t, 16, 0).ends_with("NACA line, column 1"));
    assert!(show(t, 18, 0).starts_with("18:0 0-4 | **name** - name of the control variable"));
    assert!(show(t, 18, 5).starts_with("18:5 5-6 | **gain** (degrees per control unit)"));
    assert!(show(t, 18, 18).starts_with("18:18 18-19 | **SgnDup**"));
    assert!(show(t, 20, 4).starts_with("20:4 3-7 | **Wdes**"));
    // Past the last line and past EOF.
    assert_eq!(show(t, 40, 0), "40:0 none");
    assert_eq!(
        show("T\n0\n0 0 0\n1 1 1\n0 0 0\nEOF\nSURFACE\n", 6, 0),
        "6:0 none"
    );
}

// T2578: the hover on a NACA number names the section, and for one that is
// no 4-digit section what AVL makes of it (T2572).
#[test]
fn naca_numbers_name_their_section() {
    let on = |number: &str| {
        let t = format!(
            "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n8 1\nSECTION\n0 0 0 1 0\nNACA\n{number}\n"
        );
        let s = show(&t, 11, 1);
        let head = format!(
            "11:1 0-{} | **NACA** - NACA 4-digit section whose camber line is used\\n\\n",
            number.len()
        );
        s.strip_prefix(&head)
            .unwrap_or_else(|| panic!("{number}: {s}"))
            .strip_suffix("NACA line, column 1")
            .unwrap_or_else(|| panic!("{number}: {s}"))
            .to_string()
    };
    let file =
        |n| format!("Use the real section's file with AFILE (`volar airfoil {n}` writes it)");
    for (number, text) in [
        ("0012", "NACA 0012: symmetric (no camber), 12 % thickness".to_string()),
        ("12", "NACA 0012: symmetric (no camber), 12 % thickness".into()),
        ("0000", "NACA 0000: symmetric (no camber), 0 % thickness".into()),
        ("2412", "NACA 2412: 2 % camber at 40 % of the chord, 12 % thickness".into()),
        ("9999", "NACA 9999: 9 % camber at 90 % of the chord, 99 % thickness".into()),
        ("4012", "NACA 4012 is not a 4-digit section: AVL 3.52 and VOLAR read it as 4 % camber at 0 % of the chord, 12 % thickness".into()),
        ("23012", format!("NACA 23012: design lift coefficient 0.30, highest camber near 15 % of the chord, 12 % thickness\\n\\nNot a 4-digit section: AVL 3.52 and VOLAR read it as 23 % camber at 0 % of the chord, 12 % thickness. {}", file(23012))),
        ("23112", format!("NACA 23112: design lift coefficient 0.30, highest camber near 15 % of the chord, reflexed at the rear, 12 % thickness\\n\\nNot a 4-digit section: AVL 3.52 and VOLAR read it as 23 % camber at 10 % of the chord, 12 % thickness. {}", file(23112))),
        ("91015", String::new()),
        ("44021", format!("NACA 44021: design lift coefficient 0.60, highest camber near 20 % of the chord, 21 % thickness\\n\\nNot a 4-digit section: AVL 3.52 and VOLAR read it as 44 % camber at 0 % of the chord, 21 % thickness. {}", file(44021))),
        ("64212", "NACA 64212 is not a 4-digit section: AVL 3.52 and VOLAR read it as 64 % camber at 20 % of the chord, 12 % thickness".into()),
        ("651212", "NACA 651212 is not a 4-digit section: AVL 3.52 and VOLAR read it as 651 % camber at 20 % of the chord, 12 % thickness".into()),
    ] {
        if text.is_empty() {
            // The largest design lift: 9 x 0.15.
            assert!(on(number).starts_with("NACA 91015: design lift coefficient 1.35, highest camber near 5 % of"));
            continue;
        }
        assert_eq!(on(number), format!("{text}\\n\\n"));
    }
    // No plain digits, or more than AVL's integer holds: the column alone.
    for number in ["-2412", "2412.0", "99999999999"] {
        assert_eq!(on(number), "", "{number}");
    }
}

#[test]
fn positions_are_utf16_and_line_ends_are_lsp_line_ends() {
    // "😀" is two UTF-16 units; the title spans 0..8 in UTF-16.
    let t = "Pl😀ne X\r\n0.5\r0 0 0\n1 1 1\n0 0 0\n";
    assert_eq!(
        show(t, 0, 7),
        "0:7 0-8 | **Title** - the configuration's name"
    );
    assert_eq!(show(t, 0, 8), "0:8 none");
    assert!(show(t, 1, 2).starts_with("1:2 0-3 | **Mach**"));
    assert!(show(t, 2, 4).starts_with("2:4 4-5 | **Zsym**"));
    assert!(show(t, 2, 2).starts_with("2:2 2-3 | **iZsym**"));
    // Columns after an indent and before an inline comment.
    let t = "T\n   0.3 ! mach\n0 0 0\n1 1 1\n0 0 0\n";
    assert!(show(t, 1, 4).starts_with("1:4 3-6 | **Mach**"));
    assert_eq!(show(t, 1, 8), "1:8 none");
}

#[test]
fn every_sample_has_roles_and_column_hovers_on_its_numbers() {
    let mut files = 0;
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("avl") {
            continue;
        }
        files += 1;
        let t = read(&p);
        let rs = roles(&t);
        assert_eq!(rs[0].role, Role::Title, "{p:?}");
        for r in &rs {
            if let Role::Data(d) = r.role {
                let fs = data_fields(d, fields(&r.line));
                assert!(!fs.is_empty(), "{p:?} line {} has no data", r.line.number);
                let f = fs.last().unwrap();
                let h = avl_hover(&t, Position::new(r.line.number as u32 - 1, f.start as u32))
                    .unwrap_or_else(|| panic!("{p:?} line {}", r.line.number));
                assert!(text_of(&h).contains(&format!("column {}", fs.len())));
            }
        }
    }
    assert!(files >= 50, "{files}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Any position gets either no hover or one whose range holds it.
    #[test]
    fn hover_ranges_hold_the_position(line in 0u32..120, ch in 0u32..80) {
        let t = vanilla();
        if let Some(h) = avl_hover(&t, Position::new(line, ch)) {
            let r = h.range.unwrap();
            prop_assert_eq!(r.start.line, line);
            prop_assert!(r.start.character <= ch && ch < r.end.character);
        }
    }
}

/// T2395: an AFILE name's hover also says what the file holds (vanilla.avl's
/// sd7037.dat: its first line and 160 points), or why it can't be read;
/// without a path it keeps only the keyword's words.
#[test]
fn afile_name_hover_says_what_the_file_holds() {
    let runs = volar_testdata::runs_dir();
    let avl = runs.join("vanilla.avl");
    let text = String::from_utf8_lossy(&std::fs::read(&avl).unwrap()).into_owned();
    let at = lsp_types::Position::new(28, 3); // line 29: sd7037.dat
    let value = |h: lsp_types::Hover| match h.contents {
        lsp_types::HoverContents::Markup(m) => m.value,
        other => panic!("{other:?}"),
    };
    let base = "**Airfoil file** - XFOIL-type coordinates, relative to the .avl file's folder";
    assert_eq!(
        value(volar_lsp::hover::avl_hover_at(&text, Some(&avl), at).unwrap()),
        format!(
            "{base}\n\n`sd7037.dat`: SD7037, 160 points. Thickness 9.24 % at 28 % of the chord, \
             camber 3.03 % at 42 % of the chord."
        )
    );
    assert_eq!(
        value(volar_lsp::hover::avl_hover_at(&text, None, at).unwrap()),
        base
    );
    assert_eq!(value(volar_lsp::hover::avl_hover(&text, at).unwrap()), base);
    // In a folder without the airfoil file.
    let dir = std::env::temp_dir().join(format!("volar-afile-hover-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let lone = dir.join("vanilla.avl");
    let got = value(volar_lsp::hover::avl_hover_at(&text, Some(&lone), at).unwrap());
    assert!(
        got.starts_with(&format!("{base}\n\n`sd7037.dat`: can't be read (")),
        "{got}"
    );
    // One point, singular; a header-only file has none.
    std::fs::write(dir.join("one.dat"), "ONE\n 1.0 0.0\n").unwrap();
    assert_eq!(
        volar_lsp::hover::shape_file_words(&dir.join("one.dat"), "one.dat"),
        "`one.dat`: ONE, 1 point."
    );
    std::fs::write(dir.join("none.dat"), "NONE\nx y\n").unwrap();
    assert_eq!(
        volar_lsp::hover::shape_file_words(&dir.join("none.dat"), "none.dat"),
        "`none.dat`: NONE, 0 points."
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2583: the size of the airfoil in an AFILE name's hover: ag35 (as
/// `volar check --airfoils` prints it for bd.avl), a symmetric, a flat and
/// a downward cambered one; none for a file without a shape, and none for
/// a BFILE.
#[test]
fn afile_name_hover_gives_thickness_and_camber() {
    let dir = std::env::temp_dir().join(format!("volar-afile-size-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        volar_testdata::runs_dir().join("ag35.dat"),
        dir.join("ag35.dat"),
    )
    .unwrap();
    let naca = |d: &str| {
        volar_geom::naca_airfoil::Naca::parse(d)
            .unwrap()
            .file_text(100, volar_geom::naca_shape::TrailingEdge::Open)
    };
    std::fs::write(dir.join("sym.dat"), naca("0012")).unwrap();
    let down: String = naca("2412")
        .lines()
        .rev()
        .filter_map(|l| {
            let (x, y) = l.trim().split_once(' ')?;
            Some(format!(
                "{} {}\n",
                x.parse::<f64>().ok()?,
                -y.trim().parse::<f64>().ok()?
            ))
        })
        .collect();
    std::fs::write(dir.join("down.dat"), format!("DOWN\n{down}")).unwrap();
    std::fs::write(dir.join("up.dat"), naca("2412")).unwrap();
    std::fs::write(dir.join("none.dat"), "NONE\nx y\n").unwrap();
    // T3110: AVL hangs on this one, whose camber line isn't a number.
    std::fs::write(dir.join("vert.dat"), "VERT\n0 0\n0 1\n0 2\n").unwrap();
    let hover = |keyword: &str, file: &str| {
        let text = format!(
            "T\n0\n0 0 0\n1 1 1\n0 0 0\n{}\n{keyword}\n{file}\n",
            if keyword == "BFILE" {
                "BODY\nB\n9 1"
            } else {
                "SURFACE\nW\n4 1\nSECTION\n0 0 0 1 0"
            }
        );
        let line = text.lines().position(|l| l == file).unwrap() as u32;
        let path = dir.join("m.avl");
        let h = volar_lsp::hover::avl_hover_at(&text, Some(&path), Position::new(line, 1)).unwrap();
        match h.contents {
            lsp_types::HoverContents::Markup(m) => {
                m.value.split_once("\n\n").unwrap().1.to_string()
            }
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        hover("AFILE", "ag35.dat"),
        "`ag35.dat`: AG 35, 180 points. Thickness 8.72 % at 28 % of the chord, camber 2.40 % at 37 % of the chord."
    );
    // T3739: it says why, as the error on the file that uses it does.
    let runs = volar_testdata::runs_dir();
    let refused = |file: &str| {
        let text = format!(
            "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\nSECTION\n0 0 0 1 0\nAFILE\n{file}\nSECTION\n0 1 0 1 0\n"
        );
        let e = volar_geom::input::load_avl_bytes(text.as_bytes(), &dir).unwrap_err();
        let why = e.message.strip_prefix("airfoil: ").unwrap().to_string();
        why[..1].to_ascii_uppercase() + &why[1..]
    };
    let ag35 = std::fs::read_to_string(runs.join("ag35.dat")).unwrap();
    let lines: Vec<&str> = ag35.lines().collect();
    let twice = |k: usize| {
        let mut all = lines.clone();
        all.insert(k, lines[k]);
        all.join("\n") + "\n"
    };
    std::fs::write(dir.join("first.dat"), twice(1)).unwrap();
    std::fs::write(dir.join("last.dat"), twice(lines.len() - 1)).unwrap();
    for (file, start, words) in [
        (
            "vert.dat",
            "`vert.dat`: VERT, 3 points. ",
            "AVL 3.52 hangs on it",
        ),
        (
            "first.dat",
            "`first.dat`: AG 35, 181 points. ",
            "First input point duplicated; AVL 3.52 prints",
        ),
        (
            "last.dat",
            "`last.dat`: AG 35, 181 points. ",
            "Last input point duplicated; AVL 3.52 prints",
        ),
    ] {
        let why = refused(file);
        assert!(why.contains(words), "{why}");
        assert_eq!(hover("AFILE", file), format!("{start}{why}."));
    }
    // A part of the airfoil used does not change the file.
    assert_eq!(
        hover("AFILE 0.0 0.5", "ag35.dat"),
        hover("AFILE", "ag35.dat")
    );
    assert_eq!(
        hover("AFILE", "sym.dat"),
        "`sym.dat`: NACA 0012, 199 points. Thickness 12.00 % at 30 % of the chord, no camber."
    );
    // Upside down only the camber's sign changes. The file's camber is over
    // the line from its foremost point, 0.16 % above the mean line's start.
    let up = "Thickness 12.01 % at 30 % of the chord, camber 1.91 % at 42 % of the chord.";
    assert_eq!(
        hover("AFILE", "up.dat"),
        format!("`up.dat`: NACA 2412, 199 points. {up}")
    );
    assert_eq!(
        hover("AFILE", "down.dat"),
        format!(
            "`down.dat`: DOWN, 199 points. {}",
            up.replace("camber ", "camber -")
        )
    );
    assert_eq!(hover("AFILE", "none.dat"), "`none.dat`: NONE, 0 points.");
    assert_eq!(hover("BFILE", "ag35.dat"), "`ag35.dat`: AG 35, 180 points.");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1337: a surface name's hover says which surfaces its wake lag is with.
#[test]
fn surface_name_hover_lists_its_lag_pairs() {
    let hover = |text: &str, path: Option<&Path>, name: &str| {
        let line = text.lines().position(|l| l.trim() == name).unwrap() as u32;
        let h = volar_lsp::hover::avl_hover_at(text, path, Position::new(line, 0)).unwrap();
        text_of(&h).to_string()
    };
    let name = "**Surface name**";
    let lag =
        |words: &str| format!("{name}\n\nWake lag with other surfaces (`--rate-terms`): {words}.");
    let plane = runs_dir().join("plane.avl");
    let read = |p: &Path| read(p).replace("\r\n", "\n");
    let text = read(&plane);
    let at = Some(plane.as_path());
    assert_eq!(hover(&text, at, "WING"), lag("ahead of `STAB` and `FIN`"));
    let both = lag("behind `WING` and `FIN`, ahead of `FIN`");
    assert_eq!(hover(&text, at, "STAB"), both);
    let both = lag("behind `WING` and `STAB`, ahead of `STAB`");
    assert_eq!(hover(&text, at, "FIN"), both);
    let bd = runs_dir().join("bd.avl");
    let tail = hover(&read(&bd), Some(&bd), "Vertical tail");
    assert_eq!(tail, lag("behind `WING` and `Horizontal tail`"));
    // Every surface of b737 is in component 1.
    let b737 = runs_dir().join("b737.avl");
    let b737_text = read(&b737);
    let shares = |k: i32, others: &str| {
        format!(
            " It shares `COMPONENT` {k} with {others}, and surfaces of one component have no lag \
             between them unless `--lag-pairs` names them."
        )
    };
    let others = "`Stab`, `Fin`, `Fuselage H`, `Fuselage V Bottom`, `Fuselage V Top` and `Nacelle`";
    let wing = hover(&b737_text, Some(&b737), "Wing");
    assert_eq!(wing, lag("none") + &shares(1, others));
    // As typed, not as saved: the wing in component 5 has lags with the
    // others, which share theirs.
    let moved = b737_text.replacen("COMPONENT \n1", "COMPONENT\n5", 1);
    assert_ne!(moved, b737_text);
    let rest = "`Fin`, `Fuselage H`, `Fuselage V Bottom`, `Fuselage V Top` and `Nacelle`";
    let stab = hover(&moved, Some(&b737), "Stab");
    assert_eq!(stab, lag("behind `Wing`") + &shares(1, rest));
    let wing = hover(&moved, Some(&b737), "Wing");
    assert!(wing.contains("ahead of `Stab`, `Fin`, "), "{wing}");
    assert!(!wing.contains("COMPONENT"), "{wing}");
    // Without a path, one surface alone, a file that does not load: the name only.
    assert_eq!(hover(&text, None, "WING"), name);
    let alone = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1 4 1\nYDUP\n0\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";
    assert_eq!(hover(alone, at, "W"), name);
    let broken = text.replacen("12.0     1.0     15.0", "x", 1);
    assert_ne!(broken, text);
    assert_eq!(hover(&broken, at, "WING"), name);
    // A body's name keeps its own words.
    let body = hover(&read(&bd), Some(&bd), "Fuse pod");
    assert_eq!(body, "**Body name**");
}
