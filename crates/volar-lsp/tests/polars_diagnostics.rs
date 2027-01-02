//! T3066: the marks on a section polars file (`NAME.polars`) open in the
//! editor: every line that the program's reader refuses, in its words, with
//! the model as it is on disk or in its own editor.

use std::path::{Path, PathBuf};

use lsp_server::Notification;
use lsp_types::{DiagnosticSeverity, Position, PublishDiagnosticsParams, Range};
use serde_json::json;
use volar_aero::side_flaps::read_side_file_with_flaps;
use volar_io::avl::parse_avl;
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_testdata::{runs_dir, workspace_root};

const POLAR: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n5e5,0,8,0.9,0.016,-0.05\n";

/// A folder with AVL's sample `test.avl` (surfaces `Wing`, `H-stab` and
/// `V-stab` of two sections each) and a polar.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-polars-marks-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::write(dir.join("a.csv"), POLAR).unwrap();
    dir
}

fn send(server: &mut Server, method: &str, params: serde_json::Value) {
    server.handle_notification(Notification::new(method.to_string(), params));
}

fn open(server: &mut Server, path: &Path, language: &str, text: &str) {
    let document = json!({"uri": path_to_uri(path).unwrap(), "languageId": language, "version": 1, "text": text});
    send(
        server,
        "textDocument/didOpen",
        json!({"textDocument": document}),
    );
}

fn change(server: &mut Server, path: &Path, text: &str) {
    let document = json!({"uri": path_to_uri(path).unwrap(), "version": 2});
    let change = json!({"textDocument": document, "contentChanges": [{"text": text}]});
    send(server, "textDocument/didChange", change);
}

/// The last marks published for `path`, or `None` when there were none.
fn marks(server: &mut Server, path: &Path) -> Option<Vec<(u32, String)>> {
    let uri = path_to_uri(path).unwrap();
    let sent = server.take_outbox().into_iter();
    let mut sent = sent
        .filter(|n| n.method == "textDocument/publishDiagnostics")
        .map(|n| serde_json::from_value::<PublishDiagnosticsParams>(n.params).unwrap())
        .filter(|p| p.uri == uri);
    let last = sent.next_back()?;
    for d in &last.diagnostics {
        assert_eq!(d.severity, Some(DiagnosticSeverity::ERROR), "{d:?}");
    }
    let words = last.diagnostics.into_iter();
    Some(words.map(|d| (d.range.start.line, d.message)).collect())
}

/// Each refused line alone in a file is what `volar check` stops at, word
/// for word; all of them in one file are marked at once.
#[test]
fn every_refused_line_has_the_programs_words() {
    let dir = folder("words");
    std::fs::write(dir.join("bad.csv"), "re,mach,alpha,cl,cd\n").unwrap();
    let model = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let model = parse_avl(&model).unwrap();
    let side = dir.join("test.polars");
    let refused = [
        "Wing, 1",
        "Wnig, 1, a.csv",
        "Wing, 3, a.csv",
        "Wing, 1, none.csv",
        "Wing, 2, bad.csv",
        "flap elevator",
        "flap elevatr, 0 = a.csv",
        "flap elevator, ten = a.csv",
        "flap elevator, 10 = a.csv; 0 = a.csv",
    ];
    let mut want = Vec::new();
    for (k, line) in refused.iter().enumerate() {
        let error = read_side_file_with_flaps(line, &model, &dir).unwrap_err();
        let words = error.to_string();
        let (_, words) = words.split_once("line 1: ").unwrap();
        let folder = dir.join("").display().to_string();
        // A comment before each changes nothing.
        want.push((2 * k as u32 + 1, words.replace(&folder, "")));
    }
    assert!(want[3].1.starts_with("none.csv: "), "{want:?}");
    let comment = "# H-stab, 9, none.csv";
    let text: String = refused
        .iter()
        .map(|l| format!("{comment}\r\n{l}\r\n"))
        .collect();
    let mut server = Server::new();
    open(&mut server, &side, "avl-polars", &text);
    assert_eq!(marks(&mut server, &side).unwrap(), want);
    // Put right, and with nothing at all.
    change(
        &mut server,
        &side,
        "Wing, 1, a.csv\nflap elevator, 0 = a.csv\n",
    );
    assert_eq!(marks(&mut server, &side), Some(vec![]));
    change(&mut server, &side, "");
    assert_eq!(marks(&mut server, &side), Some(vec![]));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The marks follow the model in its own editor, and the files on disk; they
/// go with the document.
#[test]
fn the_marks_follow_the_model_and_the_files() {
    let dir = folder("follow");
    // No moment: a cambered polar on the fin has a mark of its own (T4044).
    let symmetric = POLAR
        .replace(",-0.02\n", ",0\n")
        .replace(",-0.05\n", ",0\n");
    std::fs::write(dir.join("a.csv"), symmetric).unwrap();
    let [side, avl] = ["test.polars", "test.avl"].map(|n| dir.join(n));
    let text = "Fin, 1, a.csv\nWing, 1, late.csv\n";
    let mut server = Server::new();
    open(&mut server, &side, "avl-polars", text);
    let missing = std::fs::read(dir.join("late.csv")).unwrap_err();
    let no_fin = (0, "no surface is named Fin".to_string());
    let no_file = (1, format!("late.csv: {missing}"));
    let both = Some(vec![no_fin.clone(), no_file.clone()]);
    assert_eq!(marks(&mut server, &side), both);
    // The model opened, renamed there without a save, and closed again.
    let model = std::fs::read_to_string(&avl).unwrap();
    open(&mut server, &avl, "avl", &model);
    assert_eq!(marks(&mut server, &side), both);
    change(&mut server, &avl, &model.replace("V-stab", "Fin"));
    assert_eq!(marks(&mut server, &side), Some(vec![no_file]));
    let closed = json!({"textDocument": {"uri": path_to_uri(&avl).unwrap()}});
    send(&mut server, "textDocument/didClose", closed);
    assert_eq!(marks(&mut server, &side), both);
    // The polar file comes, then the model on disk changes.
    let on_disk = |server: &mut Server, name: &str| {
        let uri = path_to_uri(&dir.join(name)).unwrap();
        let changes = json!({"changes": [{"uri": uri, "type": 2}]});
        send(server, "workspace/didChangeWatchedFiles", changes);
    };
    std::fs::write(dir.join("late.csv"), POLAR).unwrap();
    on_disk(&mut server, "late.csv");
    assert_eq!(marks(&mut server, &side), Some(vec![no_fin]));
    std::fs::write(&avl, model.replace("V-stab", "Fin")).unwrap();
    on_disk(&mut server, "test.avl");
    assert_eq!(marks(&mut server, &side), Some(vec![]));
    // Files that it does not read.
    on_disk(&mut server, "test.mass");
    assert_eq!(marks(&mut server, &side), None);
    change(&mut server, &side, "Wing\n");
    assert_eq!(marks(&mut server, &side).unwrap().len(), 1);
    let closed = json!({"textDocument": {"uri": path_to_uri(&side).unwrap()}});
    send(&mut server, "textDocument/didClose", closed);
    assert_eq!(marks(&mut server, &side), Some(vec![]));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A side file without a model that can be read is not checked, and says so;
/// a model with more dots in its name has its first word's side file.
#[test]
fn without_a_model_the_first_line_says_so() {
    let dir = folder("model");
    let notes = |server: &mut Server, name: &str| {
        open(server, &dir.join(name), "avl-polars", "Wing, 9, a.csv\n");
        let sent = server.take_outbox().pop().unwrap();
        let p: PublishDiagnosticsParams = serde_json::from_value(sent.params).unwrap();
        let d = &p.diagnostics[0];
        assert_eq!((p.diagnostics.len(), d.range.start.line), (1, 0));
        (d.severity.unwrap(), d.message.clone())
    };
    let mut server = Server::new();
    let note = |why: &str| {
        (
            DiagnosticSeverity::INFORMATION,
            format!("{why}: the lines of this file are not checked"),
        )
    };
    assert_eq!(
        notes(&mut server, "other.polars"),
        note("there is no other.avl beside it")
    );
    std::fs::write(dir.join("other.avl"), "Other\n0.0\n").unwrap();
    let error = parse_avl("Other\n0.0\n").unwrap_err();
    assert_eq!(
        notes(&mut server, "other.polars"),
        note(&format!("other.avl can't be read ({error})"))
    );
    let bad_section = "section 9 is not a number from 1 to 2".to_string();
    std::fs::rename(dir.join("test.avl"), dir.join("wing.v2.avl")).unwrap();
    assert_eq!(
        notes(&mut server, "wing.polars"),
        (DiagnosticSeverity::ERROR, bad_section)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3899: a polar file whose angles are in radians has a warning under its
/// name, in the program's words, beside the line that is refused.
#[test]
fn a_polar_in_radians_is_marked() {
    let dir = folder("slope");
    std::fs::write(
        dir.join("rad.csv"),
        "re,mach,alpha,cl,cd,cm\n1e6,0,-0.1,-0.6,0.01,0\n1e6,0,0.1,0.6,0.01,0\n",
    )
    .unwrap();
    let side = dir.join("test.polars");
    let text = "Wing, 1, a.csv;  rad.csv\r\nWing, 9, a.csv\r\nWing, 2, rad.csv\r\n";
    let model = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let avl = dir.join("test.avl");
    let got = volar_lsp::side_file::side_diagnostics(text, &side, Some((&avl, &model)));
    let [refused, slope] = &got[..] else {
        panic!("{got:?}");
    };
    assert_eq!(refused.severity, Some(DiagnosticSeverity::ERROR));
    assert_eq!(slope.severity, Some(DiagnosticSeverity::WARNING));
    let (start, end) = (slope.range.start, slope.range.end);
    assert_eq!(
        (start.line, start.character, end.line, end.character),
        (0, 17, 0, 24)
    );
    let file = parse_avl(&model).unwrap();
    let doubt = volar_aero::polar_doubt::side_polar_doubts(text, &file, &dir);
    assert_eq!(doubt.len(), 1);
    assert_eq!(slope.message, doubt[0].doubt.to_string());
    assert!(slope.message.contains("is alpha in radians?"), "{slope:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4044: b737 with one cambered polar on every section: each line of a surface
/// in the plane of symmetry has a warning over its files, in the words of
/// `volar check --polars`; with a symmetric polar there, none.
#[test]
fn a_cambered_polar_on_a_fin_is_marked() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-fin-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let table = |re: &str, cm: f64| {
        let row = |a: f64| format!("{re},0,{a},{},0.01,{cm}\n", 0.1 * a);
        ["re,mach,alpha,cl,cd,cm\n".to_string(), row(-8.0), row(8.0)].concat()
    };
    std::fs::write(dir.join("cambered.csv"), table("1e6", -0.05)).unwrap();
    std::fs::write(dir.join("symmetric.csv"), table("2e6", 0.0)).unwrap();
    let avl = volar_testdata::runs_dir().join("b737.avl");
    let model = std::fs::read_to_string(&avl).unwrap();
    let file = parse_avl(&model).unwrap();
    let in_plane = ["Fin", "Fuselage V Bottom", "Fuselage V Top"];
    let lines = |fin: &str| -> Vec<String> {
        let of = |s: &volar_io::avl::Surface| {
            let name = s.name.trim().to_string();
            let polar = if in_plane.contains(&&*name) {
                fin
            } else {
                "cambered.csv"
            };
            let line = move |k| format!("{name}, {k}, {polar}");
            (1..=s.sections.len()).map(line).collect::<Vec<_>>()
        };
        file.surfaces.iter().flat_map(of).collect()
    };
    let marks = |lines: &[String]| {
        let side = dir.join("b737.polars");
        volar_lsp::side_file::side_diagnostics(&lines.join("\n"), &side, Some((&avl, &model)))
    };
    for fin in ["cambered.csv", "cambered.csv; symmetric.csv"] {
        let given = lines(fin);
        let got = marks(&given);
        let told: Vec<_> = (got.iter())
            .map(|d| (d.range, d.severity, d.message.clone()))
            .collect();
        let of = |(k, line): (usize, &String)| {
            let (name, _) = line.split_once(',').unwrap();
            let at = |c: usize| Position::new(k as u32, c as u32);
            in_plane.contains(&name).then(|| {
                let range = Range::new(at(line.len() - fin.len()), at(line.len()));
                let words = format!(
                    "surface {name} lies in the plane of symmetry, but this polar has cm -0.05 at \
                     cl 0: its section moments roll and yaw the airplane (give it a symmetric polar)"
                );
                (range, Some(DiagnosticSeverity::WARNING), words)
            })
        };
        let want: Vec<_> = given.iter().enumerate().filter_map(of).collect();
        assert!(want.len() > in_plane.len());
        assert_eq!(told, want);
    }
    assert_eq!(marks(&lines("symmetric.csv")), []);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4045: and a symmetric section's polar that the file names takes the marks
/// away, one line at a time or all at once; two of them are a choice.
#[test]
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn a_symmetric_polar_takes_a_fins_mark_away() {
    use volar_lsp::side_file::{side_diagnostics, side_fixes};
    let dir = std::env::temp_dir().join(format!("volar-lsp-even-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    // `re`, the lift at 0 deg and the moment.
    let table = |re: &str, cl: f64, cm: f64| {
        let row = |a: f64| format!("{re},0,{a},{},0.01,{cm}\n", cl + 0.1 * a);
        ["re,mach,alpha,cl,cd,cm\n".to_string(), row(-8.0), row(8.0)].concat()
    };
    for (name, text) in [
        ("cambered.csv", table("1e6", 0.3, -0.05)),
        ("even.csv", table("1e6", 0.0, 0.0)),
        ("even-2.csv", table("2e6", 0.0, 0.0)),
        // Lift at 0 deg without a moment (a reflexed section), and a moment
        // without lift there.
        ("reflexed.csv", table("1e6", 0.1, 0.0)),
        ("moment.csv", table("1e6", 0.0, 0.01)),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let avl = volar_testdata::runs_dir().join("b737.avl");
    let model = std::fs::read_to_string(&avl).unwrap();
    let file = parse_avl(&model).unwrap();
    let side = dir.join("b737.polars");
    let uri = path_to_uri(&side).unwrap();
    let marks = |text: &str| side_diagnostics(text, &side, Some((&avl, &model)));
    let fixes = |text: &str, lines| side_fixes(text, &uri, &dir, Some(&file), lines);
    let fin = "# \u{1d11e}\n Fin ,1,\tcambered.csv ; even-2.csv \nFin, 2, cambered.csv\n";
    let title = |files: &str| format!("Use the symmetric section's polar `{files}`");

    // None without one, and none for a mark on another line.
    for tail in [
        "",
        "Wing, 1, cambered.csv\n",
        "Stab, 1, reflexed.csv\n",
        "Stab, 1, moment.csv\n",
        "Stab, 1, even.csv; missing.csv\n",
        "# Stab, 1, even.csv\n",
        "flap flap, 0 = even.csv\n",
    ] {
        let text = format!("{fin}{tail}");
        let rolls =
            |d: &&lsp_types::Diagnostic| d.message.contains("lies in the plane of symmetry");
        assert_eq!(marks(&text).iter().filter(rolls).count(), 2, "{tail}");
        let symmetric = |a: &lsp_types::CodeAction| a.title.contains("symmetric");
        assert!(!fixes(&text, (0, u32::MAX)).iter().any(symmetric), "{tail}");
    }
    let text = format!("{fin}Stab, 1, even.csv\nStab, 2, even.csv\n");
    assert_eq!(fixes(&text, (3, 9)), []);

    // One polar: the sure fix of each line, as the other line writes it.
    let given = marks(&text);
    assert_eq!(given.len(), 2);
    let mut whole = text.clone();
    for (line, old) in [(1, "cambered.csv ; even-2.csv"), (2, "cambered.csv")] {
        let [fix] = &fixes(&text, (line, line))[..] else {
            panic!("one fix on line {line}")
        };
        assert_eq!(fix.title, title("even.csv"));
        assert_eq!(fix.is_preferred, Some(true));
        let mark = given.iter().find(|d| d.range.start.line == line).unwrap();
        assert_eq!(fix.diagnostics.as_deref(), Some(std::slice::from_ref(mark)));
        let changes = fix.edit.as_ref().unwrap().changes.as_ref().unwrap();
        let [edit] = &changes[&uri][..] else {
            panic!("one edit on line {line}")
        };
        assert_eq!((edit.range, &*edit.new_text), (mark.range, "even.csv"));
        let one = whole.replacen(old, "even.csv", 1);
        assert_eq!(marks(&one).len(), marks(&whole).len() - 1);
        whole = one;
    }
    assert_eq!(
        whole,
        "# \u{1d11e}\n Fin ,1,\teven.csv \nFin, 2, even.csv\nStab, 1, even.csv\nStab, 2, even.csv\n"
    );
    assert_eq!(marks(&whole), []);
    let sure = volar_lsp::fix_all::fixed(
        &text,
        &uri,
        |text| side_fixes(text, &uri, &dir, Some(&file), (0, u32::MAX)),
        |_, _| false,
    );
    assert_eq!(sure.0, whole);
    assert_eq!(sure.1, 2);

    // Two of them, one of two files: a choice, in the file's order.
    let text = format!(
        "{fin}Stab, 1, even.csv;even-2.csv\nWing, 1, even-2.csv\nStab, 2, even.csv;even-2.csv\n"
    );
    let got: Vec<_> = (fixes(&text, (2, 2)).iter())
        .map(|f| (f.title.clone(), f.is_preferred))
        .collect();
    let want = ["even.csv;even-2.csv", "even-2.csv"];
    assert_eq!(got, want.map(|files| (title(files), Some(false))));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3931: one whose drag is in counts, and its angles in radians, has two.
#[test]
fn a_polar_in_counts_is_marked() {
    let dir = folder("counts");
    let row = |re: &str, alpha: f64| format!("{re},0,{alpha},{},80,0\n", 0.1 * alpha);
    let table = |re: &str| {
        [
            "re,mach,alpha,cl,cd,cm\n".to_string(),
            row(re, -2.0),
            row(re, 2.0),
        ]
        .concat()
    };
    std::fs::write(dir.join("counts.csv"), table("1e6")).unwrap();
    let both = "re,mach,alpha,cl,cd,cm\n1e6,0,-0.1,-0.6,80,0\n1e6,0,0.1,0.6,80,0\n";
    std::fs::write(dir.join("both.csv"), both).unwrap();
    let side = dir.join("test.polars");
    let model = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let avl = dir.join("test.avl");
    let text = "Wing, 1, counts.csv\nWing, 2, both.csv\n";
    let got = volar_lsp::side_file::side_diagnostics(text, &side, Some((&avl, &model)));
    let counts = "cd is 80 at its least at Re 1000000, Mach 0, a laminar flat plate's 0.00266: \
                  is cd in drag counts? It has to be a coefficient, 0.0001 per count";
    let radians = "cl changes by 6 a degree at Re 1000000, Mach 0, a thin airfoil's by 0.11: \
                   is alpha in radians? It has to be in degrees";
    let told: Vec<_> = got
        .iter()
        .map(|d| {
            (
                d.range.start.line,
                d.range.end.character,
                d.severity,
                d.message.as_str(),
            )
        })
        .collect();
    let warning = Some(DiagnosticSeverity::WARNING);
    let want = [
        (0, 19, warning, counts),
        (1, 17, warning, radians),
        (1, 17, warning, counts),
    ];
    assert_eq!(told, want);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The tree's own side files have no marks.
#[test]
fn the_test_polars_are_clean() {
    let dir = folder("clean");
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("stall.csv"), dir.join("stall.csv")).unwrap();
    let text = std::fs::read_to_string(data.join("stall.polars")).unwrap();
    let mut server = Server::new();
    open(&mut server, &dir.join("test.polars"), "avl-polars", &text);
    let got = marks(&mut server, &dir.join("test.polars"));
    assert_eq!(got, Some(vec![]));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3067: a polar file's name is a link to it, and its hover lists the
/// file's polars; a missing one has no link and says why it can't be read.
#[test]
fn links_and_hovers_of_the_polar_files() {
    let dir = folder("links");
    let side = dir.join("test.polars");
    let uri = path_to_uri(&side).unwrap();
    let polar =
        |re: usize| format!("{re}e5,0.1,-4,-0.3,0.011,-0.02\n{re}e5,0.1,8.5,0.9,0.016,-0.05\n");
    let many: String = (6..20).map(polar).collect();
    std::fs::write(
        dir.join("many.csv"),
        format!("re,mach,alpha,cl,cd,cm\n{many}"),
    )
    .unwrap();
    std::fs::write(dir.join("bad.csv"), "re,mach\n").unwrap();
    // The first line has characters of one and two UTF-16 units before.
    let text = "Wing, 1, a.csv; many.csv\nWing, 2, none.csv; bad.csv\n\
                flap elevator, 0 = a.csv\n# Wing, 1, a.csv\nW\u{ef}ng\u{1f600}, 1, a.csv\n";
    let mut server = Server::new();
    open(&mut server, &side, "avl-polars", text);
    let mut ask = |method: &str, params: serde_json::Value| {
        let request = lsp_server::Request {
            id: 1.into(),
            method: method.to_string(),
            params,
        };
        server.handle_request(request).response_result.unwrap()
    };
    let links = ask(
        "textDocument/documentLink",
        json!({"textDocument": {"uri": uri}}),
    );
    let links: Vec<lsp_types::DocumentLink> = serde_json::from_value(links).unwrap();
    let got: Vec<_> = links
        .iter()
        .map(|l| {
            let (from, to) = (l.range.start, l.range.end);
            assert_eq!(from.line, to.line);
            let file = volar_lsp::diagnostics::uri_to_path(l.target.as_ref().unwrap()).unwrap();
            let file = file.strip_prefix(&dir).unwrap().display().to_string();
            (
                from.line,
                from.character,
                to.character,
                file,
                l.tooltip.clone().unwrap(),
            )
        })
        .collect();
    let link =
        |line, from, to, file: &str, tip: &str| (line, from, to, file.to_string(), tip.to_string());
    assert_eq!(
        got,
        [
            link(0, 9, 14, "a.csv", "a.csv: 1 polar"),
            link(0, 16, 24, "many.csv", "many.csv: 14 polars"),
            link(1, 19, 26, "bad.csv", "bad.csv"),
            link(2, 19, 24, "a.csv", "a.csv: 1 polar"),
            link(4, 11, 16, "a.csv", "a.csv: 1 polar"),
        ]
    );
    let mut hover = |line: u32, character: u32| -> Option<String> {
        let at = json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}});
        let hover: Option<lsp_types::Hover> =
            serde_json::from_value(ask("textDocument/hover", at)).unwrap();
        hover.map(|h| match h.contents {
            lsp_types::HoverContents::Markup(m) => m.value,
            other => panic!("{other:?}"),
        })
    };
    let one =
        "**a.csv** - 1 polar\n\n- Re 5.000e5, Mach 0.00: alpha -4 to 8 deg, cl -0.300 to 0.900";
    for (line, inside) in [(0, 9), (0, 13), (2, 19), (4, 11)] {
        assert_eq!(hover(line, inside).as_deref(), Some(one), "{line}:{inside}");
    }
    for (line, outside) in [(0, 8), (0, 14), (0, 0), (3, 11), (9, 0)] {
        assert_eq!(hover(line, outside), None, "{line}:{outside}");
    }
    let many = hover(0, 20).unwrap();
    let rows: Vec<&str> = many.lines().collect();
    assert_eq!((rows[0], rows.len()), ("**many.csv** - 14 polars", 15));
    assert_eq!(
        rows[2],
        "- Re 6.000e5, Mach 0.10: alpha -4 to 8.5 deg, cl -0.300 to 0.900"
    );
    assert_eq!(rows[14], "- and 2 more");
    let missing = std::fs::read(dir.join("none.csv")).unwrap_err();
    assert_eq!(
        hover(1, 9).unwrap(),
        format!("**none.csv** can't be read: {missing}")
    );
    let bad = volar_io::polar_side::read_table_text("re,mach\n").unwrap_err();
    assert_eq!(
        hover(1, 19).unwrap(),
        format!("**bad.csv** can't be read: {bad}")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3067: the hover's numbers are `volar check`'s for a side file with that
/// polar file alone.
#[test]
fn the_hovers_ranges_are_volar_checks() {
    let dir = workspace_root().join("tests/data/polars");
    let model = std::fs::read_to_string(runs_dir().join("test.avl")).unwrap();
    let model = parse_avl(&model).unwrap();
    let mut files = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let line = format!("Wing, 1, {name}");
        let Ok((polars, _)) = read_side_file_with_flaps(&line, &model, &dir) else {
            continue;
        };
        let check = &volar_aero::polar::polar_summary(&polars, &model)[0];
        let at = lsp_types::Position::new(0, 10);
        let hover = volar_lsp::side_file::side_hover(&line, &dir, Some(&model), at).unwrap();
        let lsp_types::HoverContents::Markup(m) = hover.contents else {
            panic!("{name}")
        };
        let sets = &polars.tables[0];
        assert!(sets.len() <= 12, "{name}: the hover lists them all");
        assert!(
            m.value
                .starts_with(&format!("**{name}** - {} polar", sets.len()))
        );
        for number in [
            format!("Re {:.3e}, ", check.reynolds.0),
            format!("Re {:.3e}, ", check.reynolds.1),
            format!("Mach {:.2}: ", check.mach.0),
            format!("Mach {:.2}: ", check.mach.1),
            format!("cl {:.3} to ", check.cl.0),
            format!(" to {:.3}", check.cl.1),
        ] {
            assert!(m.value.contains(&number), "{name}: {number} in {}", m.value);
        }
        files += 1;
    }
    assert!(files >= 3, "{files} polar files");
}

/// T3850: a polar table that is Latin-1, or starts with a UTF-8 byte order
/// mark, is read as any other; one that is UTF-16 is marked with why.
#[test]
fn polar_files_in_other_encodings() {
    let dir = folder("encodings");
    let side = dir.join("test.polars");
    let mark = volar_io::text::UTF8_MARK;
    let latin1 = [b"# gr\xf6\xdfte\n", POLAR.as_bytes()].concat();
    let utf16: Vec<u8> = format!("\u{feff}{POLAR}")
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    for (bytes, want) in [
        (latin1, vec![]),
        ([mark, POLAR.as_bytes()].concat(), vec![]),
        (
            utf16,
            vec![(0, "the file is UTF-16 text: save it as UTF-8")],
        ),
    ] {
        std::fs::write(dir.join("a.csv"), bytes).unwrap();
        let mut server = Server::default();
        open(&mut server, &side, "avl-polars", "Wing, 1, a.csv\n");
        let got = marks(&mut server, &side).unwrap();
        assert_eq!(got.len(), want.len(), "{got:?}");
        for ((row, message), (at, words)) in got.iter().zip(want) {
            assert_eq!(*row, at);
            assert!(message.ends_with(words), "{message}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4013: many open files that a polar table marks again are published in the
/// order of their addresses, on every run.
#[test]
fn many_open_side_files_are_marked_in_one_order() {
    let dir = folder("order");
    let mut server = Server::default();
    let names = [
        "k", "c", "h", "a", "m", "e", "b", "l", "f", "d", "j", "g", "i",
    ];
    for name in names {
        let text = "Wing, 1, a.csv\nNose, 1, a.csv\n";
        open(
            &mut server,
            &dir.join(format!("{name}.polars")),
            "avl-polars",
            text,
        );
    }
    server.take_outbox();
    let uri = path_to_uri(&dir.join("a.csv")).unwrap();
    send(
        &mut server,
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": uri, "type": 2}]}),
    );
    let sent = server.take_outbox().into_iter();
    let uris: Vec<String> = sent
        .filter(|n| n.method == "textDocument/publishDiagnostics")
        .map(|n| n.params["uri"].as_str().unwrap().to_string())
        .collect();
    let mut sorted = uris.clone();
    sorted.sort();
    assert_eq!((uris.len(), &uris), (names.len(), &sorted));
    std::fs::remove_dir_all(&dir).unwrap();
}
