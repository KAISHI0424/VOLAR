//! T3063: completion in a section polars file (`NAME.polars`): the model's
//! surfaces, their sections without a line, the controls and the folder's
//! polar files; what is offered is what the program's reader takes.

use std::path::{Path, PathBuf};

use lsp_types::{CompletionItem, CompletionTextEdit, Position};
use serde_json::json;
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::polar_side::{FlapLines, refused_lines};
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::side_file::side_completion;
use volar_testdata::runs_dir;

const POLAR: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n5e5,0,8,0.9,0.016,-0.05\n";

/// A folder of polar files and others.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-polars-items-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("more")).unwrap();
    for name in [
        "b.csv",
        "a.csv",
        "c.pol",
        "more/d.csv",
        "x,y.csv",
        "p;q.csv",
    ] {
        std::fs::write(dir.join(name), POLAR).unwrap();
    }
    // Neither a polar CSV nor XFOIL's.
    std::fs::write(dir.join("results.csv"), "alpha,CL\n0,0.1\n").unwrap();
    std::fs::write(dir.join("notes.txt"), "Polars of the wing\n").unwrap();
    std::fs::write(dir.join("a.dat"), POLAR).unwrap();
    dir
}

fn model(name: &str) -> AvlFile {
    let bytes = std::fs::read(runs_dir().join(name)).unwrap();
    parse_avl(&volar_io::text::decode(&bytes).text).unwrap()
}

/// `text`'s `|` taken away, and where it was.
fn cursor(text: &str) -> (String, Position) {
    let (before, after) = text.split_once('|').unwrap();
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map_or(0, |k| k + 1);
    let units = before[start..].encode_utf16().count() as u32;
    (format!("{before}{after}"), Position::new(line, units))
}

fn items(text: &str, dir: &Path, model: Option<&AvlFile>) -> Vec<CompletionItem> {
    let (text, at) = cursor(text);
    let items = side_completion(&text, dir, model, at);
    let keys: Vec<&String> = items
        .iter()
        .map(|i| i.sort_text.as_ref().unwrap())
        .collect();
    assert!(keys.is_sorted(), "{keys:?}");
    items
}

fn labels(text: &str, dir: &Path, model: Option<&AvlFile>) -> Vec<String> {
    let items = items(text, dir, model).into_iter();
    items.map(|i| i.label).collect()
}

/// The line of the cursor with the item called `label` picked.
fn picked(text: &str, dir: &Path, model: &AvlFile, label: &str) -> String {
    let items = items(text, dir, Some(model));
    let item = items.iter().find(|i| i.label == label);
    let item = item.unwrap_or_else(|| panic!("{text}: {items:?}"));
    let Some(CompletionTextEdit::Edit(edit)) = &item.text_edit else {
        panic!("{item:?}")
    };
    let (text, at) = cursor(text);
    let (start, end) = (edit.range.start, edit.range.end);
    assert!(
        start <= at && at <= end && start.line == end.line,
        "{edit:?}"
    );
    let line = text.lines().nth(at.line as usize).unwrap_or("");
    let units: Vec<u16> = line.encode_utf16().collect();
    let part = |u: &[u16]| String::from_utf16(u).unwrap();
    let head = part(&units[..start.character as usize]);
    head + &edit.new_text + &part(&units[end.character as usize..])
}

/// T3851: surfaces with commas in their names are offered at each part of
/// theirs, and picked in the place of all of it; then their sections and the
/// files.
#[test]
fn a_surface_name_with_commas() {
    let dir = folder("commas");
    let mut file = model("test.avl");
    file.surfaces[1].name = "Fin, large, left".to_string();
    file.surfaces[2].name = "Fin".to_string();
    let avl = &file;
    let file = Some(avl);
    let name = "Fin, large, left";
    for line in [
        "|",
        "Fi|",
        "Fin, la|",
        "Fin, large, le|",
        "Fin, large, left|",
        "Fin, l|arge, left",
    ] {
        assert!(
            labels(line, &dir, file).contains(&name.to_string()),
            "{line}"
        );
        assert_eq!(picked(line, &dir, avl, name), name, "{line}");
    }
    // In a whole line only the name goes.
    let rest = ", 1, a.csv";
    for line in [
        "F|in, large, left",
        "Fin, lar|ge, left",
        "Fin, large, left|",
    ] {
        let line = format!("{line}{rest}");
        let got = picked(&line, &dir, avl, "Wing");
        assert_eq!(got, format!("Wing{rest}"), "{line}");
    }
    let sections = |line: &str| labels(line, &dir, file);
    assert_eq!(sections("Fin, large, left, |"), ["1", "2"]);
    assert_eq!(sections("Fin, |"), ["1", "2"]);
    assert_eq!(
        sections("Fin, large, left, 1, a.csv\nFin, large, left, |"),
        ["2"]
    );
    // Those of `Fin` are its own, and its own name still stands alone.
    assert_eq!(
        sections("Fin, large, left, 1, a.csv\nFin, 1|, a.csv"),
        ["1", "2"]
    );
    assert_eq!(sections("Fin, large, left, 2, |"), sections("Wing, 2, |"),);
    assert!(sections("Wing, 2, |").contains(&"a.csv".to_string()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3852: the same for a control in a flap line.
#[test]
fn a_control_name_with_commas() {
    let dir = folder("comma-controls");
    let text = std::fs::read_to_string(runs_dir().join("test.avl")).unwrap();
    let avl = &parse_avl(&text.replace("elevator", "flap,l")).unwrap();
    for line in [
        "flap |",
        "flap fl|",
        "flap flap,l|",
        " flap f|lap,l",
        "flap flap,l|, 0 = a.csv",
        "flap |flap,l, 0 = a.csv",
    ] {
        let got = picked(line, &dir, avl, "flap,l");
        let rest = line.find(", 0 =").map_or("", |k| &line[k..]);
        assert_eq!(got.trim_start(), format!("flap flap,l{rest}"), "{line}");
    }
    let names = |line: &str| labels(line, &dir, Some(avl));
    assert_eq!(names("flap flap,l, 0 = |"), names("Wing, 1, |"));
    assert!(names("flap flap,l, |").is_empty());
    let left = names("flap flap,l, 0 = a.csv\nflap |");
    assert!(left.contains(&"flap".to_string()) && !left.contains(&"flap,l".to_string()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// On every sample, lines built from what is offered are read, each section
/// of each surface once, and then nothing is left to offer.
#[test]
fn what_is_offered_is_what_the_reader_takes() {
    let dir = folder("samples");
    let (mut samples, mut sections, mut controls) = (0, 0, 0);
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        let file = parse_avl(&volar_io::text::decode(&bytes).text);
        let avl = path.extension().is_some_and(|e| e == "avl");
        let Some(file) = file.ok().filter(|f| avl && !f.surfaces.is_empty()) else {
            continue;
        };
        samples += 1;
        let mut text = String::new();
        loop {
            let names = labels(&format!("{text}|"), &dir, Some(&file));
            let words = names.iter().rev().take(2).map(String::as_str);
            assert_eq!(words.collect::<Vec<_>>(), ["swept", "flap"]);
            if names.len() == 2 {
                break;
            }
            let line = picked(&format!("{text}|"), &dir, &file, &names[0]);
            let open = labels(&format!("{text}{line}, |"), &dir, Some(&file));
            assert!(!open.is_empty(), "{line}");
            let line = picked(&format!("{text}{line}, |"), &dir, &file, &open[0]);
            let line = picked(&format!("{text}{line}, |"), &dir, &file, "more/d.csv");
            text.push_str(&format!("{line}\n"));
            sections += 1;
        }
        loop {
            let names = labels(&format!("{text}flap |"), &dir, Some(&file));
            let Some(name) = names.first() else { break };
            let line = picked(&format!("{text}flap |"), &dir, &file, name);
            let line = picked(&format!("{text}{line}, 0 = |"), &dir, &file, "c.pol");
            text.push_str(&format!("{line}\n"));
            controls += 1;
        }
        let refused = refused_lines(&text, &file, &dir, FlapLines::Read);
        assert_eq!(refused, [], "{}:\n{text}", path.display());
        let count: usize = file.surfaces.iter().map(|s| s.sections.len()).sum();
        let flaps = file.control_names().len();
        assert_eq!(text.lines().count(), count + flaps, "{}", path.display());
    }
    assert!(
        samples > 20 && sections > 200 && controls > 50,
        "{samples} {sections} {controls}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What each place of a line gets, what is taken already, and what the pick
/// takes the place of.
#[test]
fn each_place_of_a_line() {
    let dir = folder("places");
    let model = model("test.avl");
    let of = |text: &str| labels(text, &dir, Some(&model));
    let files = ["a.csv", "b.csv", "c.pol", "more/d.csv"];
    let all = ["Wing", "H-stab", "V-stab", "flap", "swept"];
    assert_eq!(of("|"), all);
    assert_eq!(of("# head\n  W|ing, 1, a.csv\n"), all);
    // A surface whose sections all have a line goes, a comment's don't count.
    assert_eq!(
        of("Wing, 1, a.csv\n# V-stab, 1, a.csv\nWing, 2, a.csv\nswept\n|"),
        ["H-stab", "V-stab", "flap"]
    );
    assert_eq!(of("H-stab, 1, a.csv\nH-stab, |"), ["2"]);
    assert_eq!(of("H-stab, 1|, a.csv\n"), ["1", "2"]);
    assert_eq!(of("Fin, |"), [""; 0]);
    assert_eq!(of("Wing, 1, |"), files);
    assert_eq!(of("Wing, 1, a.csv; |"), files);
    assert_eq!(of("Wing, 1, a.csv, |"), [""; 0]);
    assert_eq!(of("# Wing, 1, |"), [""; 0]);
    assert_eq!(of("flap |"), ["flap", "aileron", "elevator", "rudder"]);
    assert_eq!(
        of("flap flap, 0 = a.csv\nflap e|"),
        ["aileron", "elevator", "rudder"]
    );
    assert_eq!(of("flap elevator, |"), [""; 0]);
    assert_eq!(of("flap elevator, -10 = |"), files);
    assert_eq!(of("flap elevator, -10 = a.csv; 0|"), [""; 0]);
    assert_eq!(of("flap elevator, -10 = a.csv; 0 = b|"), files);
    // Without a model that reads: the files and the words.
    assert_eq!(labels("|", &dir, None), ["flap", "swept"]);
    assert_eq!(labels("Wing, 1, |", &dir, None), files);
    let pick = |text: &str, label: &str| picked(text, &dir, &model, label);
    assert_eq!(pick("  W|ng, 1, a.csv", "Wing"), "  Wing, 1, a.csv");
    assert_eq!(pick("Wing, |9 , a.csv", "2"), "Wing, 2 , a.csv");
    assert_eq!(
        pick("Wing, 1, ol|d one.csv ; b.csv", "a.csv"),
        "Wing, 1, a.csv ; b.csv"
    );
    assert_eq!(
        pick("Wing, 1, a.csv ;  |", "b.csv"),
        "Wing, 1, a.csv ;  b.csv"
    );
    assert_eq!(
        pick("flap  elev|, 0 = a.csv", "elevator"),
        "flap  elevator, 0 = a.csv"
    );
    assert_eq!(
        pick("flap flap, 0 =|z.csv; 5 = b.csv", "a.csv"),
        "flap flap, 0 =a.csv; 5 = b.csv"
    );
    // Characters of two bytes and of two UTF-16 units before the cursor.
    assert_eq!(
        pick("W\u{ef}\u{1f600}, 1, \u{e9}|", "a.csv"),
        "W\u{ef}\u{1f600}, 1, a.csv"
    );
    let detail = |text: &str| items(text, &dir, Some(&model))[0].detail.clone().unwrap();
    assert_eq!(
        detail("Wing, 2, a.csv\n|"),
        "surface: 1 of 2 sections without a polar"
    );
    assert_eq!(detail("Wing, 1, |"), "polar file: 1 polar");
    let tip = &model.surfaces[0].sections[1];
    let want = format!(
        "section at y {}, z {}, chord {}",
        tip.xle[1], tip.xle[2], tip.chord
    );
    assert_eq!(detail("Wing, 1, a.csv\nWing, |"), want);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Over the server, with the model as its own editor has it.
#[test]
fn the_server_offers_them() {
    let dir = folder("server");
    let [side, avl] = ["test.polars", "test.avl"].map(|n| path_to_uri(&dir.join(n)).unwrap());
    let text = std::fs::read_to_string(runs_dir().join("test.avl")).unwrap();
    std::fs::write(dir.join("test.avl"), &text).unwrap();
    let mut server = Server::new();
    let mut open = |uri: &lsp_types::Uri, language: &str, text: &str| {
        let document = json!({"uri": uri, "languageId": language, "version": 1, "text": text});
        server.handle_notification(lsp_server::Notification::new(
            "textDocument/didOpen".to_string(),
            json!({"textDocument": document}),
        ));
    };
    open(&side, "avl-polars", "");
    open(&avl, "avl", &text.replace("V-stab", "Fin"));
    let answer = server.handle_request(lsp_server::Request {
        id: 1.into(),
        method: "textDocument/completion".to_string(),
        params: json!({"textDocument": {"uri": side}, "position": {"line": 0, "character": 0}}),
    });
    let items: Vec<CompletionItem> =
        serde_json::from_value(answer.response_result.unwrap()).unwrap();
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["Wing", "H-stab", "Fin", "flap", "swept"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
