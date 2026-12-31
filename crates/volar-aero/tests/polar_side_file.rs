//! T1075: the section-polar side file. A valid file gives the same
//! `SpanPolars` as built by hand (a CSV named twice is read once);
//! invalid files are refused with the exact message.

use volar_aero::polar::{SpanPolars, read_side_file};
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::polar::read_polar_csv;

const ROOT: &str = "re,mach,alpha,cl,cd,cm\n1e6,0,-4,-0.3,0.009,-0.01\n1e6,0,8,0.9,0.012,-0.03\n";
const TIP: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.28,0.011,-0.01\n5e5,0,8,0.85,0.015,-0.03\n";

fn avl() -> AvlFile {
    parse_avl(
        "Side\n0.0\n0 0 0.0\n6.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
         SURFACE\nWing\n4 1.0 13 -2.0\nYDUPLICATE\n0.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0.2 1.5 0 0.8 0\nSECTION\n0.5 4 0 0.4 0\n\
         SURFACE\nFin\n3 1.0 5 1.0\nSECTION\n4 0 0 0.6 0\nSECTION\n4.3 0 1.2 0.4 0\n",
    )
    .unwrap()
}

/// A folder of its own per test (tests run in parallel and rewrite the
/// files).
fn dir(test: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("volar-side-{}-{test}", volar_testdata::test_id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("root.csv"), ROOT).unwrap();
    std::fs::write(d.join("tip.csv"), TIP).unwrap();
    std::fs::write(d.join("bad.csv"), "re,mach,alpha,cl,cd\n").unwrap();
    d
}

#[test]
fn a_valid_side_file_equals_the_hand_built_polars() {
    let d = dir("valid");
    let got = read_side_file(
        "# section polars\nWing, 1, root.csv\n\n Wing ,2, root.csv\nWing, 3, tip.csv\nFin, 2, tip.csv\n",
        &avl(),
        &d,
    )
    .unwrap();
    let want = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![read_polar_csv(ROOT).unwrap(), read_polar_csv(TIP).unwrap()],
        sections: vec![vec![Some(0), Some(0), Some(1)], vec![None, Some(1)]],
    };
    assert_eq!(got, want);
    // An empty file: no polars anywhere.
    let none = read_side_file("", &avl(), &d).unwrap();
    assert!(none.tables.is_empty());
    assert_eq!(none.sections, [vec![None; 3], vec![None; 2]]);
}

#[test]
fn exact_errors() {
    let d = dir("errors");
    let e = |text: &str| read_side_file(text, &avl(), &d).unwrap_err().to_string();
    let syntax = "line 1: expected `surface, section, polar file`";
    assert_eq!(e("Wing, 1\n"), syntax);
    assert_eq!(e("Wing, 1, a.csv, b.csv\n"), syntax);
    assert_eq!(e(", 1, a.csv\n"), syntax);
    assert_eq!(e("Wing, 1, \n"), syntax);
    assert_eq!(
        e("# c\nTail, 1, root.csv\n"),
        "line 2: no surface is named Tail"
    );
    assert_eq!(
        e("wing, 1, root.csv\n"),
        "line 1: no surface is named wing; did you mean `Wing`?"
    );
    assert_eq!(
        e("Wing, 0, root.csv\n"),
        "line 1: section 0 is not a number from 1 to 3"
    );
    assert_eq!(
        e("Fin, 3, root.csv\n"),
        "line 1: section 3 is not a number from 1 to 2"
    );
    assert_eq!(
        e("Fin, x, root.csv\n"),
        "line 1: section x is not a number from 1 to 2"
    );
    assert_eq!(
        e("Wing, 2, root.csv\nFin, 1, tip.csv\nWing, 2, tip.csv\n"),
        "line 3: this section already has a polar (line 1)"
    );
    let missing = d.join("none.csv");
    let got = e("Wing, 1, none.csv\n");
    assert!(
        got.starts_with(&format!("line 1: {}: ", missing.display())),
        "{got}"
    );
    assert_eq!(
        e("Wing, 1, root.csv\nFin, 1, bad.csv\n"),
        format!(
            "line 2: {}: line 1: the header has no cm column",
            d.join("bad.csv").display()
        )
    );
}

/// T1093: a side file may name XFOIL polar files. The polars equal those
/// of the CSV written from the XFOIL file (`write_polar_csv` of
/// `to_set`) bit for bit; an XFOIL header without the Reynolds number is
/// refused with `ToSetError`'s message on the side file's line.
#[test]
fn xfoil_polar_files() {
    use volar_io::polar::{read_xfoil_polar, write_polar_csv};
    const XFOIL: &str = "
       XFOIL         Version 6.99

 Calculated polar for: NACA 0012

 Mach =   0.000     Re =     1.000 e 6     Ncrit =   9.000

   alpha    CL        CD       CDp       CM     Top_Xtr  Bot_Xtr
  ------ -------- --------- --------- -------- -------- --------
  -2.000  -0.2142   0.00563   0.00103  -0.0026   0.7914   0.2961
   0.000   0.0000   0.00540   0.00091   0.0000   0.5381   0.5381
   2.000   0.2142   0.00563   0.00103   0.0026   0.2961   0.7914
";
    let d = dir("xfoil");
    std::fs::write(d.join("n0012.pol"), XFOIL).unwrap();
    let set = read_xfoil_polar(XFOIL).unwrap().to_set().unwrap();
    std::fs::write(
        d.join("n0012.csv"),
        write_polar_csv(std::slice::from_ref(&set)),
    )
    .unwrap();
    let side = |f: &str| format!("Wing, 1, {f}\nWing, 3, {f}\n");
    let from_xfoil = read_side_file(&side("n0012.pol"), &avl(), &d).unwrap();
    let from_csv = read_side_file(&side("n0012.csv"), &avl(), &d).unwrap();
    assert_eq!(from_xfoil, from_csv);
    assert_eq!(from_xfoil.tables, vec![vec![set]]);
    // No Reynolds number in the header.
    std::fs::write(
        d.join("nore.pol"),
        XFOIL.replace("     Re =     1.000 e 6", ""),
    )
    .unwrap();
    let e = read_side_file("# x\nWing, 2, nore.pol\n", &avl(), &d).unwrap_err();
    let msg = read_xfoil_polar(&XFOIL.replace("     Re =     1.000 e 6", ""))
        .unwrap()
        .to_set()
        .unwrap_err()
        .to_string();
    assert_eq!(
        e.to_string(),
        format!("line 2: {}: {msg}", d.join("nore.pol").display())
    );
}

/// T1122: several polar files per section, separated by `;`: their sets
/// make one table, equal to `read_polar_csv` of the sets written together
/// bit for bit (an XFOIL file and a CSV may mix); two sets of the same
/// Reynolds and Mach number, or an empty list entry, are refused exactly.
#[test]
fn polar_file_lists() {
    use volar_io::polar::{read_xfoil_polar, write_polar_csv};
    let xfoil = |re: &str| {
        format!(
            "\n Calculated polar for: NACA 0012\n\n Mach =   0.000     Re =     {re} e 6     Ncrit =   9.000\n\n\
             \x20  alpha    CL        CD       CDp       CM\n  ------ -------- --------- --------- --------\n\
             \x20 -2.000  -0.2142   0.00563   0.00103  -0.0026\n   2.000   0.2142   0.00563   0.00103   0.0026\n"
        )
    };
    let d = dir("lists");
    std::fs::write(d.join("a.pol"), xfoil("0.300")).unwrap();
    std::fs::write(d.join("b.pol"), xfoil("3.000")).unwrap();
    let got = read_side_file(
        "Wing, 1, a.pol; b.pol ;root.csv\nFin, 1, a.pol;b.pol;root.csv\n",
        &avl(),
        &d,
    )
    .unwrap();
    let mut sets = vec![
        read_xfoil_polar(&xfoil("0.300")).unwrap().to_set().unwrap(),
        read_xfoil_polar(&xfoil("3.000")).unwrap().to_set().unwrap(),
    ];
    sets.extend(read_polar_csv(ROOT).unwrap());
    let want = read_polar_csv(&write_polar_csv(&sets)).unwrap();
    assert_eq!(got.tables, vec![want], "one table, shared by both lines");
    assert_eq!(got.sections[0][0], Some(0));
    assert_eq!(got.sections[1][0], Some(0));
    // The same Re and Mach twice.
    let e = read_side_file("Wing, 2, a.pol; a.pol\n", &avl(), &d).unwrap_err();
    assert_eq!(
        e.to_string(),
        format!(
            "line 1: {}: a second polar at Re 300000 and Mach 0 for this section",
            d.join("a.pol").display()
        )
    );
    assert_eq!(
        read_side_file("Wing, 2, a.pol;\n", &avl(), &d)
            .unwrap_err()
            .to_string(),
        read_side_file("Wing, 2\n", &avl(), &d)
            .unwrap_err()
            .to_string(),
        "an empty entry is a syntax error"
    );
}

/// T1123: `write_side_file` writes polars that read back bit for bit
/// (tables written as CSVs under the given names), for the two-surface
/// case and a one-surface case; sections without a polar get no line, and
/// what could not read back is refused with the exact message.
#[test]
fn written_side_files_read_back() {
    use volar_aero::polar::write_side_file;
    use volar_io::polar::write_polar_csv;
    let d = dir("write");
    // Two tables of two sets each (one written from two files).
    let mut root = read_polar_csv(ROOT).unwrap();
    root.extend(read_polar_csv(TIP).unwrap());
    let tip = read_polar_csv(TIP).unwrap();
    let wing_only = parse_avl(
        "One\n0.0\n0 0 0.0\n6.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
         SURFACE\nPanel\n4 1.0 9 -2.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0.1 2 0 0.9 0\nSECTION\n0.3 4 0 0.5 0\nSECTION\n0.4 5 0 0.3 0\n",
    )
    .unwrap();
    let cases = [
        (
            avl(),
            SpanPolars {
                sweep_cos: None,
                karman_tsien: false,
                wave_drag: None,
                tables: vec![root.clone(), tip.clone()],
                sections: vec![vec![Some(0), None, Some(1)], vec![Some(1), Some(0)]],
            },
            "Wing, 1, t0.csv\nWing, 3, t1.csv\nFin, 1, t1.csv\nFin, 2, t0.csv\n",
        ),
        (
            wing_only,
            SpanPolars {
                sweep_cos: None,
                karman_tsien: false,
                wave_drag: None,
                tables: vec![tip.clone(), root.clone()],
                sections: vec![vec![None, Some(0), Some(0), Some(1)]],
            },
            "Panel, 2, t0.csv\nPanel, 3, t0.csv\nPanel, 4, t1.csv\n",
        ),
    ];
    for (file, polars, want) in &cases {
        let names = ["t0.csv", "t1.csv"];
        for (t, n) in names.iter().enumerate() {
            std::fs::write(d.join(n), write_polar_csv(&polars.tables[t])).unwrap();
        }
        let text = write_side_file(polars, file, &names).unwrap();
        assert_eq!(text, *want);
        let back = read_side_file(&text, file, &d).unwrap();
        assert_eq!(back, *polars);
        for (b, p) in back.tables.iter().zip(&polars.tables) {
            for (sb, sp) in b.iter().zip(p) {
                let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
                for (vb, vp) in [
                    (&sb.alpha, &sp.alpha),
                    (&sb.cl, &sp.cl),
                    (&sb.cd, &sp.cd),
                    (&sb.cm, &sp.cm),
                ] {
                    assert_eq!(bits(vb), bits(vp));
                }
                assert_eq!(sb.reynolds.to_bits(), sp.reynolds.to_bits());
                assert_eq!(sb.mach.to_bits(), sp.mach.to_bits());
            }
        }
    }
    // No polars: an empty file.
    let none = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![],
        sections: vec![vec![None; 3], vec![None; 2]],
    };
    assert_eq!(write_side_file(&none, &avl(), &[]).unwrap(), "");
    // Refusals.
    let (file, polars, _) = &cases[0];
    let e = |names: &[&str]| {
        write_side_file(polars, file, names)
            .unwrap_err()
            .to_string()
    };
    assert_eq!(e(&["a.csv"]), "1 file names for 2 polar tables");
    assert_eq!(
        e(&["a.csv", "a.csv"]),
        "polar table 2: the file name cannot be written in a side file"
    );
    for bad in ["", " a.csv", "#a.csv", "a,b.csv", "a;b.csv"] {
        assert_eq!(
            e(&[bad, "b.csv"]),
            "polar table 1: the file name cannot be written in a side file"
        );
    }
    let mut missing = polars.clone();
    missing.sections[1][1] = Some(2);
    assert_eq!(
        write_side_file(&missing, file, &["a", "b"])
            .unwrap_err()
            .to_string(),
        "surface 2 section 2: no such polar table"
    );
    let mut short = polars.clone();
    short.sections[1].pop();
    assert_eq!(
        write_side_file(&short, file, &["a", "b"])
            .unwrap_err()
            .to_string(),
        "the sections do not match the .avl file's"
    );
    let mut twins = avl();
    twins.surfaces[1].name = "Wing".into();
    assert_eq!(
        write_side_file(polars, &twins, &["a", "b"])
            .unwrap_err()
            .to_string(),
        "surface 2: its name cannot be found again in a side file"
    );
    // T3851: a comma in the name is no hindrance.
    let mut comma = avl();
    comma.surfaces[1].name = "Wing, 1".into();
    let text = write_side_file(polars, &comma, &["t0.csv", "t1.csv"]).unwrap();
    assert_eq!(
        text,
        "Wing, 1, t0.csv\nWing, 3, t1.csv\nWing, 1, 1, t1.csv\nWing, 1, 2, t0.csv\n"
    );
    for (t, n) in ["t0.csv", "t1.csv"].iter().enumerate() {
        std::fs::write(d.join(n), write_polar_csv(&polars.tables[t])).unwrap();
    }
    assert_eq!(read_side_file(&text, &comma, &d).unwrap(), *polars);
    // A twin without a polar is fine.
    let mut first_only = polars.clone();
    first_only.sections[1] = vec![None, None];
    assert_eq!(
        write_side_file(&first_only, &twins, &["a", "b"]).unwrap(),
        "Wing, 1, a\nWing, 3, b\n"
    );
}

/// T1129: the polar summary of the two-surface case: the struct pinned,
/// its text exactly, sections without a polar listed as `none`.
#[test]
fn polar_summary_lists_every_section() {
    use volar_aero::polar::{SectionPolarSummary, polar_summary, polar_summary_text};
    let mut root = read_polar_csv(ROOT).unwrap();
    root.extend(read_polar_csv(TIP).unwrap());
    let polars = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![root, read_polar_csv(TIP).unwrap()],
        sections: vec![vec![Some(0), None, Some(1)], vec![None, Some(0)]],
    };
    let got = polar_summary(&polars, &avl());
    let line = |surface: &str, section, table, re, cl| SectionPolarSummary {
        surface: surface.to_string(),
        section,
        table,
        reynolds: re,
        mach: (0.0, 0.0),
        cl,
    };
    assert_eq!(
        got,
        [
            line("Wing", 1, Some(0), (5e5, 1e6), (-0.3, 0.9)),
            line("Wing", 2, None, (0.0, 0.0), (0.0, 0.0)),
            line("Wing", 3, Some(1), (5e5, 5e5), (-0.28, 0.85)),
            line("Fin", 1, None, (0.0, 0.0), (0.0, 0.0)),
            line("Fin", 2, Some(0), (5e5, 1e6), (-0.3, 0.9)),
        ]
    );
    assert_eq!(
        polar_summary_text(&got),
        "Wing  section 1: table 1, Re 5.000e5 to 1.000e6, Mach 0.00 to 0.00, cl -0.300 to 0.900\n\
         Wing  section 2: none\n\
         Wing  section 3: table 2, Re 5.000e5 to 5.000e5, Mach 0.00 to 0.00, cl -0.280 to 0.850\n\
         Fin   section 1: none\n\
         Fin   section 2: table 1, Re 5.000e5 to 1.000e6, Mach 0.00 to 0.00, cl -0.300 to 0.900\n"
    );
    assert_eq!(polar_summary_text(&[]), "");
}

/// T1129: the summary goes through JSON and back unchanged (for the CLI's
/// `--json`).
#[test]
fn polar_summary_json_round_trip() {
    use volar_aero::polar::{SectionPolarSummary, polar_summary};
    let polars = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![read_polar_csv(ROOT).unwrap()],
        sections: vec![vec![Some(0), None, Some(0)], vec![None, None]],
    };
    let summary = polar_summary(&polars, &avl());
    let json = serde_json::to_string(&summary).unwrap();
    let back: Vec<SectionPolarSummary> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, summary);
}
