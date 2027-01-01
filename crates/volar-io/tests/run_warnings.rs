//! T621: warnings with line numbers for `.run` lines that AVL's `RUNGET`
//! skips (printed or silently) or reads only in part, while the values
//! read stay AVL's.
//!
//! - Exact warning text on scenario `w01_silent` of the `runget` probe
//!   (whose values `runget_probe.rs` compares with AVL's own RUNGET).
//! - On every probe section (all 16 samples and the scenarios), each of
//!   AVL's printed messages has exactly one warning, in the same order, on
//!   the line that caused it.
//! - The warnings tell the truth: deleting every line warned as skipped
//!   (unknown name, out-of-range header's lines, value line before the
//!   first header) and cutting every line warned as too long to 80 columns
//!   gives the same run-case tables, and then no warnings of those kinds;
//!   checked on every section and on random files (proptest).

use proptest::prelude::*;
use volar_io::run::mass::OtherMass;
use volar_io::run::names::RunNames;
use volar_io::run::read::{
    RunGetReport, RunTables, RunWarningKind, left_out, not_for_modes, read_run, read_run_bytes,
};
use volar_testdata::{AVL_VERSION, workspace_root};

fn read(path: &str) -> String {
    std::fs::read_to_string(workspace_root().join(path))
        .unwrap()
        .replace("\r\n", "\n")
}

/// The probe's input sections: name, control names, the file's lines.
fn sections() -> Vec<(String, Vec<String>, Vec<String>)> {
    let text = read("tools/probes/data/runget_files.txt");
    let runs = workspace_root().join(format!("reference/avl-{AVL_VERSION}/runs"));
    let mut out: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("=== ") {
            let (name, controls) = head
                .split_once(" | ")
                .unwrap_or((head.trim_end_matches(" |"), ""));
            let name = name.trim().to_string();
            let controls = controls.split_whitespace().map(str::to_string).collect();
            let lines = match name.strip_prefix('@') {
                Some(file) => {
                    let bytes = std::fs::read(runs.join(file)).unwrap();
                    String::from_utf8_lossy(&bytes)
                        .replace("\r\n", "\n")
                        .lines()
                        .map(str::to_string)
                        .collect()
                }
                None => Vec::new(),
            };
            out.push((name, controls, lines));
        } else {
            let l = line.trim_end_matches(' ').to_string();
            out.last_mut().unwrap().2.push(l);
        }
    }
    out
}

fn run(lines: &[String], controls: &[String]) -> (RunGetReport, RunTables) {
    let names = RunNames::new(&controls.iter().map(|c| c.as_bytes()).collect::<Vec<_>>());
    let mut t = RunTables::zeroed(controls.len());
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let r = read_run(&text, &names, &mut t);
    (r, t)
}

fn texts(r: &RunGetReport) -> Vec<String> {
    r.warnings.iter().map(|w| w.text()).collect()
}

#[test]
fn silent_scenario_exact_warnings() {
    let s = sections();
    let (_, controls, lines) = s.iter().find(|s| s.0 == "w01_silent").unwrap();
    let (r, t) = run(lines, controls);
    assert_eq!(r.error, None);
    assert_eq!(
        texts(&r),
        [
            "line 1: value line before the first run case header is ignored",
            "line 2: value line before the first run case header is ignored",
            "line 4: text past column 80 is ignored (AVL reads 80 columns)",
            "line 6: text past column 80 is ignored (AVL reads 80 columns)",
            "line 7: text past column 80 is ignored (AVL reads 80 columns)",
            "line 8: Ignoring unrecognized parameter: bogus",
            "line 9: Ignoring unrecognized constraint: bogus",
            "line 10: Ignoring unrecognized variable: nothing",
            "line 11: run case index 26 is outside 1..25; the lines up to the next run case are ignored",
            "line 12: value line in run case 26 (outside 1..25) is ignored",
            "line 13: value line in run case 26 (outside 1..25) is ignored",
            "line 17: run case index 0 is outside 1..25; the lines up to the next run case are ignored",
            "line 18: value line in run case 0 (outside 1..25) is ignored",
            "line 19: run case index 99 is outside 1..25; the lines up to the next run case are ignored",
            "line 20: value line in run case 99 (outside 1..25) is ignored",
        ]
    );
    // Display is the same text.
    assert_eq!(r.warnings[0].to_string(), texts(&r)[0]);
    // AVL's values (runget_probe.rs checks them against the probe): the
    // cut Mach line's value is the first 80 columns' number.
    assert_eq!(t.nrun, 2);
    let cut: f64 = format!("0.{}", "1".repeat(69)).parse().unwrap();
    assert_eq!(t.parval[0][10], cut);
    assert_eq!(t.conval[1][10], 0.75);
}

/// The warnings of each kind, by line.
fn lines_of(r: &RunGetReport, pick: impl Fn(&RunWarningKind) -> bool) -> Vec<usize> {
    r.warnings
        .iter()
        .filter(|w| pick(&w.kind))
        .map(|w| w.line)
        .collect()
}

/// The file with every line warned as skipped deleted and every line warned
/// as too long cut to 80 columns.
fn cleaned(lines: &[String], r: &RunGetReport) -> Vec<String> {
    let skipped = lines_of(r, |k| {
        matches!(
            k,
            RunWarningKind::Unrecognized(_)
                | RunWarningKind::OutOfRange(_)
                | RunWarningKind::AfterOutOfRange(_)
                | RunWarningKind::BeforeFirstCase
        )
    });
    let long = lines_of(r, |k| *k == RunWarningKind::PastColumn80);
    lines
        .iter()
        .enumerate()
        .filter(|(i, _)| !skipped.contains(&(i + 1)))
        .map(|(i, l)| {
            if long.contains(&(i + 1)) {
                String::from_utf8_lossy(&l.as_bytes()[..80]).into_owned()
            } else {
                l.clone()
            }
        })
        .collect()
}

/// Lines of the file up to its error (RUNGET stops there).
fn read_part(lines: &[String], r: &RunGetReport) -> usize {
    match &r.error {
        None => lines.len(),
        Some(volar_io::run::read::RunGetError::ReadError { line, .. })
        | Some(volar_io::run::read::RunGetError::AvlCrash { line }) => *line - 1,
    }
}

/// The checks every file must pass; returns the number of warnings.
fn check(name: &str, lines: &[String], controls: &[String]) -> usize {
    let (r, t) = run(lines, controls);
    // One warning per AVL message, same order, same text.
    let printed: Vec<String> = r
        .warnings
        .iter()
        .filter_map(|w| match &w.kind {
            RunWarningKind::Unrecognized(m) => Some(format!(" {m}")),
            RunWarningKind::OutOfRange(i) => Some(format!(
                " RUNGET:  Run case array limit NRMAX exceeded:{i:>12}"
            )),
            _ => None,
        })
        .collect();
    assert_eq!(printed, r.messages, "{name}");
    // In line order, inside the part RUNGET read (the line with the error
    // included: it can be too long, which may be what broke its value).
    let n = read_part(lines, &r);
    let last = if r.error.is_some() { n + 1 } else { n };
    assert!(
        r.warnings.windows(2).all(|w| w[0].line <= w[1].line),
        "{name}"
    );
    assert!(
        r.warnings.iter().all(|w| w.line >= 1 && w.line <= last),
        "{name}"
    );
    if r.error.is_some() {
        assert!(
            r.warnings
                .iter()
                .all(|w| w.line < last || w.kind == RunWarningKind::PastColumn80),
            "{name}"
        );
    }
    for w in &r.warnings {
        let l = &lines[w.line - 1];
        match &w.kind {
            RunWarningKind::Unrecognized(_)
            | RunWarningKind::ReadAs(_)
            | RunWarningKind::BeforeFirstCase
            | RunWarningKind::AfterOutOfRange(_) => {
                assert!(
                    l.as_bytes()[..l.len().min(80)].contains(&b'='),
                    "{name}: {l}"
                )
            }
            RunWarningKind::OutOfRange(_) => assert!(l.contains(':'), "{name}: {l}"),
            RunWarningKind::PastColumn80 => assert!(l.len() > 80, "{name}: {l}"),
            RunWarningKind::Mark(_) => panic!("{name}: no probe has a mark"),
            RunWarningKind::OtherEncoding { .. } => panic!("{name}: no probe has one"),
            RunWarningKind::TitleCut { .. } => {
                assert!(l.contains(':') && !l.is_ascii(), "{name}: {l}")
            }
        }
    }
    // Only for the part RUNGET read (after an error the rest is unread).
    let head = &lines[..n];
    let (rh, th) = run(head, controls);
    let before: Vec<_> = r.warnings.iter().filter(|w| w.line <= n).cloned().collect();
    assert_eq!(rh.warnings, before, "{name}");
    let c = cleaned(head, &rh);
    let (rc, tc) = run(&c, controls);
    assert_eq!(rc.error, None, "{name}");
    assert!(rc.messages.is_empty(), "{name}: {:?}", rc.messages);
    assert!(rc.warnings.is_empty(), "{name}: {:?}", texts(&rc));
    // Debug text compares NaN values too (and tells -0 from 0).
    let dbg = |t: &RunTables| format!("{t:?}");
    assert_eq!(
        dbg(&tc),
        dbg(&th),
        "{name}: the warned lines changed the tables"
    );
    if r.error.is_none() {
        assert_eq!(dbg(&th), dbg(&t), "{name}");
    }
    r.warnings.len()
}

#[test]
fn every_probe_section_warns_truthfully() {
    let s = sections();
    assert_eq!(s.len(), 43);
    let mut total = 0;
    let mut samples_with_warnings = Vec::new();
    for (name, controls, lines) in &s {
        let k = check(name, lines, controls);
        if name.starts_with('@') && k > 0 {
            samples_with_warnings.push(name.clone());
        }
        total += k;
    }
    assert!(total >= 40, "{total}");
    // AVL's samples are clean.
    assert_eq!(samples_with_warnings, Vec::<String>::new());
}

#[test]
fn bytes_reader_warns_the_same() {
    let s = sections();
    for (name, controls, lines) in &s {
        let names = RunNames::new(&controls.iter().map(|c| c.as_bytes()).collect::<Vec<_>>());
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let mut t = RunTables::zeroed(controls.len());
        let a = read_run_bytes(text.as_bytes(), &names, &mut t);
        let (b, _) = run(lines, controls);
        assert_eq!(a.warnings, b.warnings, "{name}");
    }
}

fn line_strategy() -> impl Strategy<Value = String> {
    let pieces = prop_oneof![
        Just(" Run case  1:  a".to_string()),
        Just(" Run case  2:  b".to_string()),
        Just(" Run case 26:  c".to_string()),
        Just(" Run case  0:  d".to_string()),
        Just(" alpha -> CL = 1.5".to_string()),
        Just(" beta -> beta = 2".to_string()),
        Just(" flap -> flap = 0.5".to_string()),
        Just(" bogus -> CL = 1".to_string()),
        Just(" alpha -> bogus = 1".to_string()),
        Just(" Mach = 0.25".to_string()),
        Just(" CL = 0.75".to_string()),
        Just(" bogus = 3".to_string()),
        Just(" Mach = ,".to_string()),
        Just(" ----------".to_string()),
        Just(String::new()),
    ];
    // Optionally push the line past column 80, or pad it with text there.
    (pieces, 0usize..4, 0usize..90).prop_map(|(l, how, k)| match how {
        0 => format!("{}{l}", " ".repeat(k)),
        1 => format!("{l:<80}{}", "z".repeat(k % 7)),
        _ => l,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]
    #[test]
    fn random_files_warn_truthfully(lines in prop::collection::vec(line_strategy(), 0..30)) {
        check("random", &lines, &["flap".to_string()]);
    }
}

/// T3213: a marked file's warning comes first, and it changes nothing that
/// is read; of UTF-16 it is the only one, and AVL's read error stays.
#[test]
fn a_byte_order_mark_is_named() {
    use volar_io::text::Mark;
    let run = |bytes: &[u8]| {
        let names = RunNames::new(&[]);
        let mut t = RunTables::zeroed(0);
        let r = volar_io::run::read::read_run_bytes(bytes, &names, &mut t);
        (r, format!("{t:?}"))
    };
    let text = "\n Run case  1: a\n alpha -> CL = 0.5\n Mach = 0.3\n Bogus = 1\n";
    let marked = [b"\xef\xbb\xbf", text.as_bytes()].concat();
    let ((plain, t), (r, tm)) = (run(text.as_bytes()), run(&marked));
    assert_eq!(
        (&r.messages, &r.error, tm),
        (&plain.messages, &plain.error, t)
    );
    assert_eq!(plain.warnings.len(), 1);
    assert_eq!(r.warnings[1..], plain.warnings[..]);
    assert_eq!(r.warnings[0].line, 1);
    assert_eq!(r.warnings[0].kind, RunWarningKind::Mark(Mark::Utf8));
    for order in [u16::to_le_bytes, u16::to_be_bytes] {
        let wide: Vec<u8> = format!("\u{feff}{text}")
            .encode_utf16()
            .flat_map(order)
            .collect();
        let (r, _) = run(&wide);
        let kinds: Vec<_> = r.warnings.iter().map(|w| (w.line, &w.kind)).collect();
        assert_eq!(kinds, [(1, &RunWarningKind::Mark(Mark::Utf16))]);
        assert!(matches!(
            r.error,
            Some(volar_io::run::read::RunGetError::ReadError { line: 2, .. })
        ));
    }
}

/// T3846: a run case file and an `.avl` file in two encodings: AVL knows none
/// of the control names past ASCII, and one warning, at the first line it
/// ignores for them, says why. A name the model has in no encoding, or a file
/// in the model's own, gets none.
#[test]
fn a_file_in_the_other_encoding_is_named() {
    let bytes = |t: &str, latin1: bool| {
        if latin1 {
            volar_io::text::latin1_bytes(t).unwrap()
        } else {
            t.as_bytes().to_vec()
        }
    };
    // The 12 bytes AVL reads of the third name end inside a letter in UTF-8.
    let controls = ["Kl\u{f6}ppe", "flap", "Quer_ru_de\u{f6}x"];
    let run = |text: &str, run_latin1: bool, avl_latin1: bool| {
        let names: Vec<Vec<u8>> = controls.iter().map(|c| bytes(c, avl_latin1)).collect();
        let names: Vec<&[u8]> = names.iter().map(Vec::as_slice).collect();
        let mut t = RunTables::zeroed(controls.len());
        let text = bytes(text, run_latin1);
        volar_io::run::read::read_run_bytes(&text, &RunNames::new(&names), &mut t)
    };
    let text = "\n Run case  1: gr\u{f6}\u{df}er\n alpha -> alpha = 1\n flap -> flap = 0\n \
                H\u{f6}he -> H\u{f6}he = 0\n Kl\u{f6}ppe -> Kl\u{f6}ppe = 0\n Kl\u{f6}ppe -> Cm pitchmom = 0\n \
                alpha -> Kl\u{f6}ppe = 2\n Mach = 0.3\n";
    for (run_latin1, this, other) in [(true, "Latin-1", "UTF-8"), (false, "UTF-8", "Latin-1")] {
        let r = run(text, run_latin1, !run_latin1);
        // AVL's own messages, one per line.
        let ignored = |what: &str, name: &str| format!(" Ignoring unrecognized {what}: {name}");
        assert_eq!(
            r.messages,
            [
                ignored("variable", "H\u{f6}he"),
                ignored("variable", "Kl\u{f6}ppe"),
                ignored("variable", "Kl\u{f6}ppe"),
                ignored("constraint", "Kl\u{f6}ppe"),
            ]
        );
        assert_eq!(r.warnings.len(), 5);
        let said = format!(
            "this file is saved as {this} text and the .avl file as {other}, so 'Kl\u{f6}ppe' has \
             other bytes in the two and AVL ignores its lines: save both as UTF-8"
        );
        // After AVL's message on line 6; the unknown name of line 5 has none.
        assert_eq!(
            (r.warnings[2].line, r.warnings[2].message()),
            (6, said.clone())
        );
        assert_eq!(r.warnings[1].line, 6);
        if run_latin1 {
            assert!(volar_testdata::doc_text("docs/non-ascii.md").contains(&said));
        }
        // By the constraint alone, too, and by a name that 12 bytes cut.
        let r = run(
            " Run case  1: a\n alpha -> Kl\u{f6}ppe = 2\n",
            run_latin1,
            !run_latin1,
        );
        assert_eq!(r.warnings[1].message(), said);
        let r = run(
            " Run case  1: a\n Quer_ru_de\u{f6} -> alpha = 2\n",
            run_latin1,
            !run_latin1,
        );
        assert!(
            r.warnings[1]
                .message()
                .contains("so 'Quer_ru_de\u{f6}' has")
        );
        // The model's own encoding: only the unknown name.
        let r = run(text, run_latin1, run_latin1);
        assert_eq!(
            texts(&r),
            ["line 5: Ignoring unrecognized variable: H\u{f6}he"]
        );
    }
}

/// The [`left_out`] notes of run-file `text` for an `.avl` header line
/// `reference` (Xref Yref Zref), Mach number and `CDp`: line and message.
fn notes(text: &str, mach: &str, reference: &str, cdp: &str) -> Vec<(usize, String)> {
    let avl = format!(
        "t\n{mach}\n0 0 0\n1 1 1\n{reference}\n{cdp}\nSURFACE\nW\n1 1 1 1\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n"
    );
    let file = volar_io::avl::parse_avl(&avl).unwrap();
    let names = RunNames::new(&[]);
    let report = read_run_bytes(text.as_bytes(), &names, &mut RunTables::zeroed(0));
    left_out(text.as_bytes(), &names, &report, &file.header)
        .into_iter()
        .map(|c| (c.line, c.message()))
        .collect()
}

/// T3319: a run case without a line for what the `.avl` file gives takes 0
/// (the real AVL's too: a glider with Xref 0.05, Mach 0.3 and CDp 0.02 flew
/// about 0 at Mach 0 without drag): the header's line and the words.
#[test]
fn what_a_case_leaves_out_is_named() {
    let whole = "\n Run case  1:  a\n\n alpha -> alpha = 1\n CDo = 0.1\n Mach = 0.2\n X_cg = 1\n Y_cg = 0\n Z_cg = 2\n";
    let given = |t: &str| notes(t, "0.3", "0.05 -1 0.01", "0.02");
    assert_eq!(given(whole), []);
    let without = |names: &[&str]| -> String {
        whole
            .lines()
            .filter(|l| !names.iter().any(|n| l.trim().starts_with(n)))
            .map(|l| format!("{l}\n"))
            .collect()
    };
    let one = |m: &str| vec![(2, format!("run case 1 has no {m}"))];
    assert_eq!(
        given(&without(&["X_cg"])),
        one("X_cg line; AVL 3.52 takes 0 there, not the .avl file's 0.05")
    );
    assert_eq!(
        given(&without(&["Mach", "Y_cg"])),
        one("Mach and Y_cg lines; AVL 3.52 takes 0 there, not the .avl file's 0.3 and -1")
    );
    let all = without(&["CDo", "Mach", "X_cg", "Y_cg", "Z_cg"]);
    assert_eq!(
        given(&all),
        one(
            "CDo, Mach, X_cg, Y_cg and Z_cg lines; AVL 3.52 takes 0 there, not the .avl file's \
             0.02, 0.3, 0.05, -1 and 0.01"
        )
    );
    // What the .avl file gives as 0, or not at all, is no loss.
    assert_eq!(notes(&all, "0", "0 0 0", ""), []);
    assert_eq!(
        notes(&all, "0", "0 0 -0.5", ""),
        one("Z_cg line; AVL 3.52 takes 0 there, not the .avl file's -0.5")
    );
    // A line of 0 is a line; one AVL matches by a part of its name too, and
    // one it does not know is none.
    let x = |line: &str| notes(&format!("{}{line}\n", without(&["X_cg"])), "0", "4 0 0", "").len();
    assert_eq!(
        [x(" X_cg = 0"), x(" X_c = 1"), x(" Xcg = 1"), x(" X_cg 1")],
        [0, 0, 1, 1]
    );
    // Each case for itself, a case in two parts as one, and no lines of a
    // case out of range or before the first.
    let two = " X_cg = 1\n Run case  1: a\n Mach = 1\n Run case  3: c\n X_cg = 2\n Run case  2: b\n\
               Run case  1: a\n Y_cg = 1\n Run case 99: d\n X_cg = 3\n";
    assert_eq!(
        notes(two, "0", "4 5 0", ""),
        [
            (2, "run case 1 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 4"),
            (4, "run case 3 has no Y_cg line; AVL 3.52 takes 0 there, not the .avl file's 5"),
            (6, "run case 2 has no X_cg and Y_cg lines; AVL 3.52 takes 0 there, not the .avl file's 4 and 5"),
        ]
        .map(|(l, m)| (l, m.to_string()))
    );
    // AVL's default case, which has the .avl file's values, or a stop: none.
    for bad in [" Mach = abc", " Mach ="] {
        assert_eq!(given(&format!("{all}{bad}\n")), [], "{bad}");
    }
}

/// T3319: none of AVL's samples leaves one out.
#[test]
fn the_samples_leave_nothing_out() {
    let runs = workspace_root().join(format!("reference/avl-{AVL_VERSION}/runs"));
    let mut seen = 0;
    for entry in std::fs::read_dir(&runs).unwrap() {
        let run = entry.unwrap().path();
        let avl = run.with_extension("avl");
        if run.extension().is_none_or(|e| e != "run") || !avl.exists() {
            continue;
        }
        let file =
            volar_io::avl::parse_avl(&String::from_utf8_lossy(&std::fs::read(&avl).unwrap()))
                .unwrap();
        let bytes = std::fs::read(&run).unwrap();
        let controls = file.control_name_bytes();
        let names = RunNames::new(&controls);
        let report = read_run_bytes(&bytes, &names, &mut RunTables::zeroed(controls.len()));
        assert_eq!(
            left_out(&bytes, &names, &report, &file.header),
            [],
            "{}",
            run.display()
        );
        seen += 1;
    }
    assert!(seen >= 14, "{seen} samples");
}

/// What the cases of a `.run` file lack for `volar modes`: each one's header
/// line, number and message.
fn lacking(bytes: &[u8]) -> Vec<(usize, usize, String)> {
    let names = RunNames::new(&[]);
    let report = read_run_bytes(bytes, &names, &mut RunTables::zeroed(0));
    not_for_modes(bytes, &names, &report, None)
        .into_iter()
        .map(|c| (c.line, c.case, c.message(None)))
        .collect()
}

/// T3842: a run case that gives a mass or an inertia has a note that names
/// every other value the modes need and no line gives; one that gives neither
/// is not meant for them, and has none.
#[test]
fn a_case_with_a_mass_needs_the_rest_for_its_modes() {
    let all = [
        "velocity",
        "density",
        "grav.acc.",
        "mass",
        "Ixx",
        "Iyy",
        "Izz",
    ];
    let heavy = ["mass", "Ixx", "Iyy", "Izz"];
    let said = |case: usize, names: &[&str]| {
        let (last, first) = names.split_last().unwrap();
        let listed = if first.is_empty() {
            format!("{last} line")
        } else {
            format!("{} and {last} lines", first.join(", "))
        };
        format!(
            "run case {case} has a mass or an inertia, but no {listed}, which `volar modes` needs \
             too; AVL 3.52 takes 0 there"
        )
    };
    // Every set of the seven.
    let mut noted = 0;
    for set in 0..1 << all.len() {
        let has = |k: usize| set >> k & 1 == 1;
        let (given, missing): (Vec<_>, Vec<_>) = (0..all.len()).partition(|&k| has(k));
        let [given, missing] =
            [given, missing].map(|v| v.iter().map(|&k| all[k]).collect::<Vec<_>>());
        let mut text = "\n Run case  1:  a\n\n alpha -> alpha = 1\n".to_string();
        for name in &given {
            text += &format!(" {name} = 1.5 unit\n");
        }
        let none = missing.is_empty() || !given.iter().any(|n| heavy.contains(n));
        let want = if none {
            vec![]
        } else {
            vec![(2, 1, said(1, &missing))]
        };
        noted += want.len();
        assert_eq!(lacking(text.as_bytes()), want, "{given:?}");
        assert_eq!(
            lacking(text.replace('\n', "\r\n").as_bytes()),
            want,
            "{given:?}"
        );
    }
    assert_eq!(noted, 15 * 8 - 1);
    // A line of 0 is a line, and so is one AVL matches by a part of its name;
    // one it does not know, or before the first header, is none.
    let but = |line: &str| {
        let text = format!(
            " density = 1\n Run case  1:  a\n velocity = 1\n grav.acc. = 9.8\n mass = 1\n \
             Ixx = 1\n Iyy = 1\n Izz = 1\n{line}\n"
        );
        lacking(text.as_bytes())
    };
    let one = vec![(2, 1, said(1, &["density"]))];
    assert_eq!(but(" density = 0"), []);
    assert_eq!(but(" dens = 1"), []);
    assert_eq!(but(" rho = 1"), one);
    assert_eq!(but(" density 1"), one);
    // A Latin-1 case name.
    let mut latin1 = b" Run case  1:  Kl\xf6ppe\n mass = 1\n Iyy = 1\n".to_vec();
    let want = said(1, &["velocity", "density", "grav.acc.", "Ixx", "Izz"]);
    assert_eq!(lacking(&latin1), [(1, 1, want)]);
    // Each case for itself, in the order of the headers; a case in two parts
    // is one, and one out of AVL's range none.
    let two = " Run case  3: c\n mass = 1\n velocity = 2\n Run case  2: b\n velocity = 1\n \
               Run case  1: a\n Ixx = 1\n Iyy = 1\n Izz = 1\n Run case  3: c\n Ixx = 1\n Iyy = 1\n \
               Izz = 1\n density = 1\n Run case 99: d\n mass = 3\n";
    assert_eq!(
        lacking(two.as_bytes()),
        [
            (1, 3, said(3, &["grav.acc."])),
            (6, 1, said(1, &["velocity", "density", "grav.acc.", "mass"])),
        ]
    );
    // AVL's default case, or a stop: none.
    for bad in [" Mach = abc\n", " Mach =\n"] {
        latin1.extend_from_slice(bad.as_bytes());
        assert_eq!(lacking(&latin1), [], "{bad}");
    }
}

/// T3854: the note also names what the `.mass` file gives of them: for every
/// set of missing lines, and for files that give only a part.
#[test]
fn the_note_says_what_the_mass_file_gives() {
    let all = [
        "velocity",
        "density",
        "grav.acc.",
        "mass",
        "Ixx",
        "Iyy",
        "Izz",
    ];
    let row = "2 0 0 0 0.5 0.25 0.75\n";
    let files = [
        (format!("g = 9.81\nrho = 1.2\n{row}"), &all[1..]),
        (row.to_string(), &all[3..]),
        (
            format!("rho = 1\n{row}"),
            &["density", "mass", "Ixx", "Iyy", "Izz"][..],
        ),
        ("g = 32\n".to_string(), &["grav.acc."]),
        ("Lunit = 1 m\n".to_string(), &[]),
    ];
    for (mass, gives) in &files {
        let mass = volar_io::mass::parse_mass(mass);
        for set in 1..(1 << all.len()) - 1 {
            let (kept, missing): (Vec<_>, Vec<_>) = (0..all.len()).partition(|k| set >> k & 1 == 1);
            let mut text = " Run case  1:  a\n".to_string();
            for k in &kept {
                text += &format!(" {} = 1.5\n", all[*k]);
            }
            let names = RunNames::new(&[]);
            let report = read_run_bytes(text.as_bytes(), &names, &mut RunTables::zeroed(0));
            let notes = not_for_modes(text.as_bytes(), &names, &report, None);
            let Some(note) = notes.first() else {
                assert!(kept.iter().all(|k| *k < 3), "{text}");
                continue;
            };
            let there: Vec<&str> = missing.iter().map(|k| all[*k]).collect();
            let there: Vec<&str> = there.into_iter().filter(|n| gives.contains(n)).collect();
            let more = match there.split_last() {
                None => String::new(),
                Some((last, [])) => last.to_string(),
                Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
            };
            let mut want = note.message(None);
            assert!(want.ends_with("; AVL 3.52 takes 0 there"));
            if !more.is_empty() {
                want += &format!(
                    "; m.mass gives {more}, which AVL's `MSET 0` writes into the run cases"
                );
            }
            assert_eq!(note.message(Some(("m.mass", &mass))), want);
        }
    }
}

/// T3949: a case without a mass or an inertia is noted only beside a `.mass` file
/// that has masses, with the missing lines and what that file gives of them.
#[test]
fn a_case_without_masses_is_noted_beside_a_mass_file() {
    let light = ["velocity", "density", "grav.acc."];
    let heavy = ["mass", "Ixx", "Iyy", "Izz"];
    let names = RunNames::new(&[]);
    let row = "2 0 0 0 0.5 0.25 0.75\n";
    for set in 0..1 << light.len() {
        let (kept, missing): (Vec<_>, Vec<_>) = (0..light.len()).partition(|&k| set >> k & 1 == 1);
        let mut text = "\n Run case  1:  a\n\n Run case  2:  b\n mass = 1\n".to_string();
        text += " velocity = 1\n density = 1\n grav.acc. = 1\n Ixx = 1\n Iyy = 1\n Izz = 1\n";
        let lines: String = kept
            .iter()
            .map(|&k| format!(" {} = 1.5\n", light[k]))
            .collect();
        text = text.replacen("  a\n", &format!("  a\n{lines}"), 1);
        let report = read_run_bytes(text.as_bytes(), &names, &mut RunTables::zeroed(0));
        let notes = |mass: Option<&str>| {
            let mass = mass.map(volar_io::mass::parse_mass);
            not_for_modes(text.as_bytes(), &names, &report, mass.as_ref())
        };
        // No file, one without masses, and an empty one.
        for none in [None, Some("g = 9.81\nrho = 1.2\n"), Some("")] {
            assert_eq!(notes(none), [], "{none:?}");
        }
        for (mass, gives) in [
            (row.to_string(), vec![]),
            (format!("rho = 1.2\n{row}"), vec!["density"]),
            (
                format!("rho = 1.2\ng = 9.81\n{row}"),
                vec!["density", "grav.acc."],
            ),
        ] {
            let all = |of: &dyn Fn(&str) -> bool| {
                let some = missing.iter().map(|&k| light[k]).filter(|n| of(n));
                let some: Vec<&str> = some.chain(heavy).collect();
                let (last, first) = some.split_last().unwrap();
                format!("{} and {last}", first.join(", "))
            };
            let [note] = &notes(Some(&mass))[..] else {
                panic!("one note, of case 1: {text}");
            };
            assert_eq!((note.line, note.case, note.bare), (2, 1, true));
            let file = volar_io::mass::parse_mass(&mass);
            assert_eq!(
                note.message(Some(("m.mass", &file))),
                format!(
                    "run case 1 has no {} lines, which `volar modes` needs; AVL 3.52 takes 0 \
                     there; m.mass gives {}, which AVL's `MSET 0` writes into the run cases",
                    all(&|_| true),
                    all(&|n| gives.contains(&n))
                )
            );
        }
    }
}

/// T3842: none of AVL's samples lacks one.
#[test]
fn the_samples_give_all_that_the_modes_need() {
    let runs = workspace_root().join(format!("reference/avl-{AVL_VERSION}/runs"));
    let mut seen = 0;
    for entry in std::fs::read_dir(&runs).unwrap() {
        let run = entry.unwrap().path();
        if run.extension().is_some_and(|e| e == "run") {
            assert_eq!(
                lacking(&std::fs::read(&run).unwrap()),
                [],
                "{}",
                run.display()
            );
            seen += 1;
        }
    }
    assert!(seen >= 14, "{seen} samples");
}

/// T3855: what [`OtherMass`] says of a run file and a mass file.
fn other(run: &[u8], mass: &str) -> Option<(usize, usize, String)> {
    let names = RunNames::new(&[]);
    let mut tables = RunTables::zeroed(0);
    let report = read_run_bytes(run, &names, &mut tables);
    let mass = volar_io::mass::parse_mass(mass);
    OtherMass::of(run, &names, &report, &tables, &mass)
        .map(|c| (c.line, c.case, c.message("m.mass")))
}

/// T3855: a run file none of whose cases has the mass file's masses is named,
/// with the values that differ by more than a thousandth.
#[test]
fn a_run_file_with_other_masses_than_the_mass_file() {
    let mass = "2 0 0 0 0.5 0.25 0.75\n";
    let case = |k: usize, lines: &str| format!(" Run case  {k}:  a\n velocity = 1\n{lines}");
    let of = |lines: &str| other(case(1, lines).as_bytes(), mass);
    let end = "; AVL 3.52 uses the run case's until `MSET 0`";
    let same = " mass = 2\n Ixx = 0.5\n Iyy = 0.25\n Izz = 0.75\n";
    assert_eq!(of(same), None);
    assert_eq!(
        of(" mass = 2.123456789\n Ixx = 0.5\n Iyy = 0\n Izz = -0.75\n"),
        Some((
            1,
            1,
            format!(
                "run case 1 has mass 2.12346, Iyy 0 and Izz -0.75, not m.mass's 2, 0.25 and 0.75{end}"
            )
        ))
    );
    // On both sides of a thousandth of the larger value.
    for (x, differs) in [
        ("2.00199", false),
        ("2.00201", true),
        ("1.99801", false),
        ("1.99799", true),
    ] {
        assert_eq!(of(&format!(" mass = {x}\n")).is_some(), differs, "{x}");
    }
    // A value without a line is `NotForModes`' matter; the other values that
    // `MSET` writes are often a case's own.
    assert_eq!(of(" mass = 2\n X_cg = 7\n density = 3\n Ixy = 5\n"), None);
    assert_eq!(of(" X_cg = 7\n"), None);
    // One case with the file's values is enough; else the first that has any,
    // on its header's line.
    let two = |a: &str, b: &str| case(1, a) + &case(2, b);
    let heavy = " mass = 3\n";
    assert_eq!(other(two(heavy, same).as_bytes(), mass), None);
    assert_eq!(other(two(same, heavy).as_bytes(), mass), None);
    let both = two(" Mach = 0\n", heavy);
    let want = Some((4, 2, format!("run case 2 has mass 3, not m.mass's 2{end}")));
    assert_eq!(other(both.as_bytes(), mass), want);
    assert_eq!(other(both.replace('\n', "\r\n").as_bytes(), mass), want);
    // The mass file's units count, as AVL takes them.
    let units = format!("Munit = 0.5 kg\n{mass}");
    let got = other(case(1, " mass = 2\n").as_bytes(), &units).unwrap();
    assert_eq!(got.2, format!("run case 1 has mass 2, not m.mass's 1{end}"));
    // No masses, no run case.
    assert_eq!(other(case(1, heavy).as_bytes(), "Munit = 1 kg\n"), None);
    assert_eq!(other(case(1, " mass = x\n").as_bytes(), mass), None);
}

/// T3855: of AVL's samples the three `supra` ones were saved before their
/// mass file had its last change (8 percent of the mass).
#[test]
fn the_samples_with_other_masses() {
    let runs = workspace_root().join(format!("reference/avl-{AVL_VERSION}/runs"));
    let mut found = std::collections::BTreeMap::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(&runs).unwrap() {
        let mass = entry.unwrap().path();
        let run = mass.with_extension("run");
        if mass.extension().is_none_or(|e| e != "mass") || !run.exists() {
            continue;
        }
        seen += 1;
        let text = String::from_utf8_lossy(&std::fs::read(&mass).unwrap()).into_owned();
        if let Some(c) = other(&std::fs::read(&run).unwrap(), &text) {
            let name = mass.file_stem().unwrap().to_string_lossy().into_owned();
            found.insert(name, (c.1, c.2));
        }
    }
    assert!(seen >= 9, "{seen}");
    let names: Vec<&String> = found.keys().collect();
    assert_eq!(names, ["supra", "supra0", "suprad"]);
    for (case, message) in found.values() {
        assert_eq!(*case, 1);
        assert_eq!(
            message,
            "run case 1 has mass 1.2502, Ixx 0.474178, Iyy 0.0957865 and Izz 0.566328, not \
             m.mass's 1.35785, 0.485764, 0.10082 and 0.582879; AVL 3.52 uses the run case's until \
             `MSET 0`"
        );
    }
}
