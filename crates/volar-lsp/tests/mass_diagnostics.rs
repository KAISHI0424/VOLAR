//! T514: error checks for `.mass` files.

use lsp_server::Notification;
use lsp_types::notification::{DidCloseTextDocument, DidOpenTextDocument, Notification as _};
use lsp_types::{
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, PublishDiagnosticsParams,
    TextDocumentIdentifier, TextDocumentItem,
};
use volar_lsp::Server;
use volar_lsp::diagnostics::{SOURCE, mass_diagnostics, path_to_uri};
use volar_testdata::{runs_dir, workspace_root};

/// Every `.mass` file under `dir`, recursively, sorted.
fn mass_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(mass_files(&p));
        } else if p.extension().and_then(|x| x.to_str()) == Some("mass") {
            out.push(p);
        }
    }
    out.sort();
    out
}

fn open(s: &mut Server, uri: &str, language: &str, text: &str) -> Vec<Notification> {
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.parse().unwrap(),
                language_id: language.into(),
                version: 1,
                text: text.into(),
            },
        },
    ));
    s.take_outbox()
}

#[test]
fn every_sample_and_quirk_file_gets_exactly_the_parsers_warnings() {
    let samples = mass_files(&runs_dir());
    let quirks = mass_files(&workspace_root().join("tests/data/avl-quirks"));
    assert_eq!(samples.len(), 10);
    assert!(quirks.len() >= 10, "{}", quirks.len());
    let mut warned = 0;
    let (mut quirk_warnings, mut noted) = (0, 0);
    for p in samples.iter().chain(&quirks) {
        let in_runs = p.starts_with(runs_dir());
        let bytes = std::fs::read(p).unwrap();
        let text = volar_io::text::decode(&bytes).text.into_owned();
        let file = volar_io::mass::parse_mass_bytes(&bytes);
        let want: Vec<(u32, String)> = (file.warnings.iter())
            .map(|w| (w.line.saturating_sub(1) as u32, w.message.clone()))
            .collect();
        // T3858: then a `g` or `rho` that it doesn't set, as information.
        let first = volar_lsp::mass::first_parameter(&text).saturating_sub(1) as u32;
        // T3935: and before those a row with the inertias of no body.
        let odd = file.odd_inertias().into_iter();
        let odd = odd.map(|(line, message)| (line as u32 - 1, message));
        let notes: Vec<(u32, String)> = odd
            .chain((file.not_set().into_iter()).map(|(_, message)| (first, message)))
            .collect();
        noted += usize::from(!notes.is_empty());
        assert!(notes.is_empty() || !in_runs, "{p:?}");
        if in_runs {
            warned += usize::from(!want.is_empty());
        } else {
            quirk_warnings += want.len();
        }
        // Through the server, as the editor opens it.
        let uri = path_to_uri(p).unwrap();
        let mut s = Server::new();
        let out = open(&mut s, uri.as_str(), "avl-mass", &text);
        assert_eq!(out.len(), 1, "{p:?}");
        let got: PublishDiagnosticsParams = serde_json::from_value(out[0].params.clone()).unwrap();
        let mut got: Vec<(u32, String)> = got
            .diagnostics
            .iter()
            .enumerate()
            .map(|(k, d)| {
                assert_eq!(d.source.as_deref(), Some(SOURCE));
                let severity = if k < want.len() {
                    lsp_types::DiagnosticSeverity::WARNING
                } else {
                    lsp_types::DiagnosticSeverity::INFORMATION
                };
                assert_eq!(d.severity, Some(severity));
                assert_eq!(d.range.start.character, 0);
                (d.range.start.line, d.message.clone())
            })
            .collect();
        assert_eq!(got.split_off(want.len()), notes, "{p:?}");
        assert_eq!(got, want, "{p:?}");
    }
    assert!(noted >= 5, "{noted}");
    // AVL's own samples are all clean; the quirk files are not.
    assert_eq!(warned, 0);
    assert!(quirk_warnings >= 5, "{quirk_warnings}");
}

#[test]
fn three_bad_lines_get_three_exact_diagnostics() {
    let text = "Lunit = 0.0254 m\nMunit = 0.4536 kg\n#  mass x y z\n  1.0  2.0  3.0  4.0\n  1.0  2.0  x  4.0\n  oops\n  2.0  1.0  0.0  0.0  1 2 3 abc\n";
    let got: Vec<String> = mass_diagnostics(text, None)
        .iter()
        .map(|d| {
            format!(
                "{}:{}-{}:{} {}",
                d.range.start.line,
                d.range.start.character,
                d.range.end.line,
                d.range.end.character,
                d.message
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            "4:0-4:18 bad data line ignored: expected a number, found 'x'",
            "5:0-5:6 bad data line ignored: expected a number, found 'oops'",
            "6:0-6:31 bad data line ignored: expected a number, found 'abc'",
            "0:0-0:16 no `g` line: AVL takes a gravity of 1 m/Tunit^2, and `MSET` writes it into the run cases",
            "0:0-0:16 no `rho` line: AVL takes an air density of 1 kg/m^3, and `MSET` writes it into the run cases",
        ]
    );
}

#[test]
fn closing_a_mass_file_clears_its_diagnostics_and_other_files_get_none() {
    let mut s = Server::new();
    let out = open(
        &mut s,
        "file:///nowhere/x.mass",
        "avl-mass",
        "1 2 3 4\nbad\n",
    );
    let p: PublishDiagnosticsParams = serde_json::from_value(out[0].params.clone()).unwrap();
    assert_eq!(p.diagnostics.len(), 1);
    s.handle_notification(Notification::new(
        DidCloseTextDocument::METHOD.to_string(),
        DidCloseTextDocumentParams {
            text_document: TextDocumentIdentifier {
                uri: "file:///nowhere/x.mass".parse().unwrap(),
            },
        },
    ));
    let out = s.take_outbox();
    let p: PublishDiagnosticsParams = serde_json::from_value(out[0].params.clone()).unwrap();
    assert!(p.diagnostics.is_empty());
    // T2424: a .run file now publishes, but with no model beside it, nothing.
    let out = open(&mut s, "file:///nowhere/x.run", "avl-run", "bad\n");
    assert_eq!(out.len(), 1);
    let p: PublishDiagnosticsParams = serde_json::from_value(out[0].params.clone()).unwrap();
    assert!(p.diagnostics.is_empty());
    assert!(open(&mut s, "file:///nowhere/x.txt", "plaintext", "bad\n").is_empty());
}

/// T2446: a row giving only 1 to 3 of mass, x, y, z gets a quick fix that
/// writes AVL's zeros before the label; after it the file reads the same
/// items with no such warning.
#[test]
fn short_rows_get_a_zero_padding_fix() {
    use volar_lsp::mass::mass_pad_fixes;
    let uri: lsp_types::Uri = "file:///m.mass".parse().unwrap();
    let text = "Lunit = 1 m\n 5 1 ! nose\n 2 1 1  ! three\n 1 2 3 4\n 7\t\n";
    let apply = |text: &str, fixes: &[lsp_types::CodeAction]| -> String {
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        for f in fixes {
            let e = &f.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
            assert_eq!(e.range.start, e.range.end);
            let l = &mut lines[e.range.start.line as usize];
            l.insert_str(e.range.start.character as usize, &e.new_text);
        }
        lines.join("\n") + "\n"
    };
    let fixes = mass_pad_fixes(text, &uri, (0, 10));
    let titles: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Write the 2 zero(s) AVL reads here",
            "Write the 1 zero(s) AVL reads here",
            "Write the 3 zero(s) AVL reads here"
        ]
    );
    assert!(
        fixes
            .iter()
            .all(|f| f.kind == Some(lsp_types::CodeActionKind::QUICKFIX))
    );
    let fixed = apply(text, &fixes);
    assert_eq!(
        fixed,
        "Lunit = 1 m\n 5 1 0 0 ! nose\n 2 1 1 0  ! three\n 1 2 3 4\n 7 0 0 0\t\n"
    );
    let before = volar_io::mass::parse_mass(text);
    let after = volar_io::mass::parse_mass(&fixed);
    assert!(after.warnings.is_empty(), "{:?}", after.warnings);
    assert_eq!(before.items.len(), after.items.len());
    for (a, b) in before.items.iter().zip(&after.items) {
        assert_eq!(
            (a.mass, a.xyz, a.inertia, &a.label),
            (b.mass, b.xyz, b.inertia, &b.label)
        );
    }
    // Only rows inside the asked range.
    assert_eq!(mass_pad_fixes(text, &uri, (2, 2)).len(), 1);
    assert!(mass_pad_fixes(text, &uri, (3, 3)).is_empty());
    // No sample row needs one.
    for p in mass_files(&runs_dir()) {
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(mass_pad_fixes(&t, &uri, (0, u32::MAX)).is_empty(), "{p:?}");
    }
}

/// A mark: its line, message and related (line, message) pairs.
type Mark = (u32, String, Vec<(u32, String)>);

/// T2451: a parameter set again points at the line whose value it replaces.
#[test]
fn a_parameter_set_again_points_at_the_earlier_line() {
    let dir = std::env::temp_dir().join(format!("volar-t2451-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("twice.mass");
    let text = "Lunit = 0.3048 m\ng = 9.81\n 1 0 0 0\nLunit = 1 m\ng = 1\nLunit = 2 ft\n";
    std::fs::write(&path, text).unwrap();
    let marks = mass_diagnostics(text, Some(&path));
    let uri = path_to_uri(&path).unwrap();
    let got: Vec<Mark> = marks
        .iter()
        .map(|d| {
            (
                d.range.start.line,
                d.message.clone(),
                d.related_information
                    .iter()
                    .flatten()
                    .map(|r| {
                        assert_eq!(r.location.uri, uri);
                        assert_eq!(r.location.range.start.character, 0);
                        (r.location.range.start.line, r.message.clone())
                    })
                    .collect(),
            )
        })
        .collect();
    let rel = |l: u32, n: &str| vec![(l, format!("{n} set before here; AVL drops this value"))];
    assert_eq!(
        got,
        [
            (
                3,
                "Lunit is set again (before on line 1); AVL keeps this value".to_string(),
                rel(0, "Lunit")
            ),
            (
                4,
                "g is set again (before on line 2); AVL keeps this value".to_string(),
                rel(1, "g")
            ),
            (
                5,
                "Lunit is set again (before on line 4); AVL keeps this value".to_string(),
                rel(3, "Lunit")
            ),
            // T3858: the file has no `rho`.
            (
                0,
                "no `rho` line: AVL takes an air density of 1 Munit/ft^3, and `MSET` writes it into the run cases"
                    .to_string(),
                vec![]
            ),
        ]
    );
    // Without a path there is nowhere to point: the same marks, no links.
    let bare = mass_diagnostics(text, None);
    assert_eq!(bare.len(), 4);
    assert!(bare.iter().all(|d| d.related_information.is_none()));
    // Other warnings carry none.
    let other = mass_diagnostics(" 5 1\n", Some(&path));
    assert!(other.iter().all(|d| d.related_information.is_none()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2452: a parameter set again gets a fix that removes the earlier line;
/// after all of them the file reads the same units, with no repeats.
#[test]
fn a_parameter_set_again_gets_a_removal_fix() {
    use volar_lsp::mass::mass_repeat_fixes;
    let uri: lsp_types::Uri = "file:///m.mass".parse().unwrap();
    let text = "Lunit = 0.3048 m\ng = 9.81\n 1 0 0 0\nLunit = 1 m\ng = 1\nLunit = 2 ft";
    let fixes = mass_repeat_fixes(text, &uri, (0, 10));
    let titles: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Remove line 1, whose Lunit AVL drops",
            "Remove line 2, whose g AVL drops",
            "Remove line 4, whose Lunit AVL drops"
        ]
    );
    let mut edits: Vec<lsp_types::TextEdit> = fixes
        .iter()
        .map(|f| f.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0].clone())
        .collect();
    // Each removes one whole line with its line break.
    for e in &edits {
        assert_eq!((e.range.start.character, e.range.end.character), (0, 0));
        assert_eq!(e.range.end.line, e.range.start.line + 1);
        assert_eq!(e.new_text, "");
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.range.start.line));
    let mut lines: Vec<&str> = text.lines().collect();
    for e in &edits {
        lines.remove(e.range.start.line as usize);
    }
    let fixed = lines.join("\n");
    assert_eq!(fixed, " 1 0 0 0\ng = 1\nLunit = 2 ft");
    let (a, b) = (
        volar_io::mass::parse_mass(text),
        volar_io::mass::parse_mass(&fixed),
    );
    assert_eq!((a.length_unit, a.gravity), (b.length_unit, b.gravity));
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    // Only lines inside the asked range; none on the samples.
    assert_eq!(mass_repeat_fixes(text, &uri, (4, 4)).len(), 1);
    assert!(mass_repeat_fixes(text, &uri, (0, 2)).is_empty());
    for p in mass_files(&runs_dir()) {
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            mass_repeat_fixes(&t, &uri, (0, u32::MAX)).is_empty(),
            "{p:?}"
        );
    }
}

/// T2536: a unit line whose value is its own unit's SI size gets a note
/// and two quick fixes; no sample has one.
#[test]
fn unit_value_mixups() {
    use volar_lsp::mass::{unit_mixup_fixes, unit_mixups};
    let uri: lsp_types::Uri = "file:///m.mass".parse().unwrap();
    let t = "Lunit = 0.3048 ft\nMunit = 14.59 slug\nTunit = 60 min\nLunit = 1 ft\nMunit = 0.4536 lb ! x\n";
    let found: Vec<(u32, &str, &str)> = unit_mixups(t)
        .iter()
        .map(|m| (m.row, m.name, m.unit))
        .collect();
    // 14.59 is 3e-4 off 14.5939 (within 1e-3); "lb ! x" is no known name.
    assert_eq!(
        found,
        [
            (0, "Lunit", "ft"),
            (1, "Munit", "slug"),
            (2, "Tunit", "min")
        ]
    );
    let d = volar_lsp::diagnostics::mass_diagnostics(t, None);
    let notes: Vec<(u32, String)> = d
        .iter()
        .filter(|d| d.severity == Some(lsp_types::DiagnosticSeverity::INFORMATION))
        .map(|d| (d.range.start.line, d.message.clone()))
        .collect();
    assert_eq!(
        notes[0],
        (
            0,
            "Lunit = 0.3048 ft makes one unit 0.3048 ft (0.092903 m); if the file is in ft, write 1 ft or 0.3048 m."
                .to_string()
        )
    );
    // And (T3858) the two for `g` and `rho`, which the file doesn't set.
    assert_eq!(notes.len(), 5);
    assert!(notes[3].1.starts_with("no `g` line: "));
    assert!(notes[4].1.starts_with("no `rho` line: "));
    // The fixes on line 0: value and unit replaced, nothing else.
    let fixes = unit_mixup_fixes(t, &uri, (0, 0));
    let titles: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles, ["Write Lunit = 1 ft", "Write Lunit = 0.3048 m"]);
    let edit = &fixes[1].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
    assert_eq!(
        edit.range,
        lsp_types::Range::new(
            lsp_types::Position::new(0, 8),
            lsp_types::Position::new(0, 17)
        )
    );
    assert_eq!(edit.new_text, "0.3048 m");
    // Only lines inside the asked range.
    assert_eq!(unit_mixup_fixes(t, &uri, (3, 4)).len(), 0);
    assert_eq!(unit_mixup_fixes(t, &uri, (0, 2)).len(), 6);
    // Every sample: none.
    for entry in std::fs::read_dir(volar_testdata::runs_dir()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) == Some("mass") {
            let text = std::fs::read_to_string(&p).unwrap();
            assert!(unit_mixups(&text).is_empty(), "{p:?}");
        }
    }
}

/// T3858: a file that names its units and leaves `g` or `rho` out is told so,
/// at its first line that sets anything; one without unit names is not.
#[test]
fn a_missing_gravity_or_density_is_told() {
    let rows = "#  mass x y z\n  1.0  2.0  3.0  4.0\n";
    let marks = |head: &str| -> Vec<(u32, Option<lsp_types::DiagnosticSeverity>, String)> {
        mass_diagnostics(&format!("# units\n\n{head}{rows}"), None)
            .into_iter()
            .map(|d| (d.range.start.line, d.severity, d.message))
            .collect()
    };
    let g = "no `g` line: AVL takes a gravity of 1 m/s^2, and `MSET` writes it into the run cases";
    let rho = "no `rho` line: AVL takes an air density of 1 kg/m^3, and `MSET` writes it into the run cases";
    let units = "Lunit = 1 m\nMunit = 1 kg\nTunit = 1 s\n";
    let info = Some(lsp_types::DiagnosticSeverity::INFORMATION);
    for (set, want) in [
        ("", vec![g, rho]),
        ("g = 9.81\n", vec![rho]),
        ("rho = 1.225\n", vec![g]),
        ("g = 9.81\nrho = 1.225\n", vec![]),
    ] {
        let want: Vec<_> = (want.iter()).map(|m| (2, info, (*m).to_string())).collect();
        assert_eq!(marks(&format!("{units}{set}")), want, "{set:?}");
        assert_eq!(marks(set), [], "{set:?}, no units");
        let sizes = "Lunit = 0.0254\nMunit = 2\n";
        assert_eq!(marks(&format!("{sizes}{set}")), [], "{set:?}, no names");
    }
}

/// T3935: a row whose inertias no solid body has is told so on its line, as
/// information, and a run case on its header's.
#[test]
fn the_inertias_of_no_body_are_told() {
    let info = Some(lsp_types::DiagnosticSeverity::INFORMATION);
    let why =
        ", which no body's is: are two of them exchanged, or is one missing or in other units?";
    let marks = |all: Vec<lsp_types::Diagnostic>| -> Vec<_> {
        (all.into_iter())
            .filter(|d| d.message.contains("no body"))
            .map(|d| (d.range.start.line, d.severity, d.message))
            .collect()
    };
    let text = "# mass x y z\n  1 2 3 4  1 2 3\n  1 2 3 4  1 4 2 ! tail\n";
    assert_eq!(
        marks(mass_diagnostics(text, None)),
        [(2, info, format!("Iyy 4 is over Ixx + Izz = 3{why}"))]
    );
    let path = runs_dir().join("plane.run");
    let run = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        marks(volar_lsp::run::run_diagnostics(&run, Some(&path))),
        []
    );
    let changed = run.replace("2.09500", "9.00000");
    assert_ne!(run, changed);
    let header = run.lines().position(|l| l.contains("Run case  1")).unwrap() as u32;
    assert_eq!(
        marks(volar_lsp::run::run_diagnostics(&changed, Some(&path))),
        [(
            header,
            info,
            format!("run case 1: Izz 9 is over Ixx + Iyy = 2.1009{why}")
        )]
    );
}

/// T3863: its quick fixes write the earth's gravity and the air's density in
/// the file's units after its last parameter; read back, the file gives both
/// and in SI units they are 9.80665 m/s^2 and 1.225 kg/m^3.
#[test]
fn a_missing_gravity_or_density_is_filled_in() {
    use volar_lsp::mass::not_set_fixes;
    let uri: lsp_types::Uri = "file:///m.mass".parse().unwrap();
    let slug = 0.45359237 * 9.80665 / 0.3048;
    for (units, end, titles, (l, m, t)) in [
        (
            ["1 m", "1 kg", "1 s"],
            "\n",
            ["g = 9.80665 m/s^2", "rho = 1.225 kg/m^3"],
            (1.0, 1.0, 1.0),
        ),
        (
            ["0.0833 ft", "1.0 slug", "1.0 s"],
            "\r\n",
            ["g = 32.174 ft/s^2", "rho = 0.00237689 slug/ft^3"],
            (0.3048, slug, 1.0),
        ),
        (
            ["1 in", "0.1 lb", "1 min"],
            "\n",
            ["g = 1389919 in/min^2", "rho = 4.42559e-5 lb/in^3"],
            (0.0254, 0.45359237, 60.0),
        ),
    ] {
        let [a, b, c] = units;
        // The time unit comes after a row, as AVL allows.
        let text = format!(
            "# a{end}Lunit = {a}{end}Munit = {b}{end} 1 0 0 0{end}Tunit = {c}{end} 2 1 0 0{end}"
        );
        let fixes = not_set_fixes(&text, &uri, (0, 9));
        let got: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
        let want = [
            format!("Write {} (the earth's gravity)", titles[0]),
            format!("Write {} (air at sea level)", titles[1]),
        ];
        assert_eq!(got, want);
        // One after the other, as somebody presses them.
        let mut now = text.clone();
        for k in 0..2 {
            let fix = &not_set_fixes(&now, &uri, (1, 1))[0];
            let edit = &fix.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
            let last = 4 + k;
            assert_eq!(edit.range.start, edit.range.end);
            assert_eq!(edit.range.start.line, last);
            let mut lines: Vec<String> = now.split(end).map(String::from).collect();
            assert_eq!(
                edit.range.start.character as usize,
                lines[last as usize].len()
            );
            lines[last as usize].push_str(&edit.new_text);
            now = lines.join(end);
        }
        assert_eq!(
            now,
            text.replace(
                &format!("Tunit = {c}"),
                &format!("Tunit = {c}{end}{}{end}{}", titles[0], titles[1])
            )
        );
        let file = volar_io::mass::parse_mass(&now);
        assert!(file.warnings.is_empty() && file.not_set().is_empty());
        let near = |got: f64, want: f64| assert!((got / want - 1.0).abs() < 1e-5, "{got} {want}");
        near(file.gravity.value * l / (t * t), 9.80665);
        near(file.density.value * m / f64::powi(l, 3), 1.225);
        assert_eq!(file.items.len(), 2);
        assert!(not_set_fixes(&now, &uri, (0, 9)).is_empty());
    }
    let count = |text: &str, rows| not_set_fixes(text, &uri, rows).len();
    // A unit of unknown size: only what does not need it.
    assert_eq!(
        count("Lunit = 1 cubit\nMunit = 1 kg\nTunit = 1 s\n", (0, 9)),
        0
    );
    assert_eq!(
        count("Lunit = 1 m\nMunit = 1 stone\nTunit = 1 s\n", (0, 9)),
        1
    );
    assert_eq!(count("Lunit = 1 m\nMunit = 1 kg\n", (0, 9)), 1);
    // The last line without an end, other lines asked for, nothing named, nothing at all.
    assert_eq!(count("Lunit = 1 m\nMunit = 1 kg\nTunit = 1 s", (0, 0)), 2);
    assert_eq!(count("Lunit = 1 m\nMunit = 1 kg\nTunit = 1 s", (1, 9)), 0);
    assert_eq!(count(" 1 0 0 0\n", (0, 9)), 0);
    assert_eq!(count("", (0, 9)), 0);
    // Through the server, on the note's line.
    let mut s = Server::new();
    let text = "Lunit = 1 m\nMunit = 1 kg\nTunit = 1 s\ng = 9.81\n";
    open(&mut s, uri.as_str(), "avl-mass", text);
    let at = lsp_types::Position::new(0, 0);
    let r = s.handle_request(lsp_server::Request::new(
        1.into(),
        "textDocument/codeAction".to_string(),
        serde_json::json!({"textDocument": {"uri": uri}, "range": lsp_types::Range::new(at, at),
            "context": {"diagnostics": []}}),
    ));
    let r = r.response_result.unwrap();
    assert_eq!(r.as_array().unwrap().len(), 1, "{r}");
    assert_eq!(r[0]["title"], "Write rho = 1.225 kg/m^3 (air at sea level)");
}

/// T3938: a center of gravity far outside the airplane is told, as
/// information: of a mass file at its first line that sets anything, of a run
/// case at its header; without the model beside it nothing is known.
#[test]
fn a_center_far_outside_the_airplane_is_told() {
    let info = Some(lsp_types::DiagnosticSeverity::INFORMATION);
    let marks = |all: Vec<lsp_types::Diagnostic>| -> Vec<_> {
        (all.into_iter())
            .filter(|d| d.message.contains("far outside the airplane"))
            .map(|d| (d.range.start.line, d.severity, d.message))
            .collect()
    };
    let text = "# units\nLunit = 1 ft\n  1 99 0 0  1 2 3\n";
    let beside = runs_dir().join("plane.mass");
    let got = marks(mass_diagnostics(text, Some(&beside)));
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].0, got[0].1), (1, info));
    assert!(got[0].2.starts_with("C.G. x 99 Lunit is far outside"));
    assert_eq!(marks(mass_diagnostics(text, None)), []);
    let near = text.replace("99", "1");
    assert_eq!(marks(mass_diagnostics(&near, Some(&beside))), []);
    let path = runs_dir().join("plane.run");
    let run = std::fs::read_to_string(&path).unwrap();
    let of = |run: &str| marks(volar_lsp::run::run_diagnostics(run, Some(&path)));
    assert_eq!(of(&run), []);
    let changed: String = (run.lines())
        .map(|l| match l.split('=').next().unwrap().trim() {
            "X_cg" => " X_cg = 99\n".into(),
            _ => format!("{l}\n"),
        })
        .collect();
    let header = run.lines().position(|l| l.contains("Run case  1")).unwrap() as u32;
    let got = of(&changed);
    assert_eq!((got.len(), got[0].0, got[0].1), (1, header, info));
    assert!(got[0].2.starts_with("run case 1: X_cg 99 is far outside"));
}
