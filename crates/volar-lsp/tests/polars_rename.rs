//! T3074: Rename Symbol on a control changes the flap lines of the section
//! polars file (`NAME.polars`) beside the model too, from whichever file the
//! rename starts in.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lsp_server::{Notification, Request};
use lsp_types::{Position, WorkspaceEdit};
use serde_json::{Value, json};
use volar_io::avl::parse_avl;
use volar_lsp::Server;
use volar_lsp::diagnostics::{path_to_uri, uri_to_path};
use volar_lsp::side_file::{flap_edits, flap_name_at, side_diagnostics};
use volar_testdata::runs_dir;

const POLAR: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n5e5,0,8,0.9,0.016,-0.05\n";
const SIDE: &str = "# flap elevator, 0 = a.csv\n\
                    Wing, 1, a.csv\n\
                    H-stab, 1, a.csv\n\
                    H-stab, 2, a.csv\n\
                    \t flap \u{a0}elevator , 0 = a.csv; 10=a.csv\n\
                    flap rudder, 0 = a.csv\n";
const SWEEP: &str = "[sweep]\nmodel = \"test.avl\"\n\n[[parameter]]\npath = \"elevator\"\nvalues = [0, 1]\n\n[output]\ncolumns = [\"CL\"]\n";

fn sample(name: &str) -> String {
    let bytes = std::fs::read(runs_dir().join(name)).unwrap();
    // Windows checks AVL's samples out with CR LF.
    volar_io::text::decode(&bytes).text.replace("\r\n", "\n")
}

/// A folder with AVL's `test.avl` and `test.run`, a polar and, when given, a
/// side file.
fn folder(tag: &str, side: Option<&str>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-polars-rename-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "test.run"] {
        std::fs::write(dir.join(f), sample(f)).unwrap();
    }
    std::fs::write(dir.join("a.csv"), POLAR).unwrap();
    std::fs::write(dir.join("s.toml"), SWEEP).unwrap();
    if let Some(side) = side {
        std::fs::write(dir.join("test.polars"), side).unwrap();
    }
    dir
}

fn open(s: &mut Server, file: &Path, language: &str, text: &str) {
    s.handle_notification(Notification::new(
        "textDocument/didOpen".into(),
        json!({"textDocument": {"uri": path_to_uri(file).unwrap().as_str(),
            "languageId": language, "version": 1, "text": text}}),
    ));
}

fn ask(
    s: &mut Server,
    method: &str,
    file: &Path,
    at: (usize, usize),
    new: &str,
) -> Result<Value, String> {
    let uri = path_to_uri(file).unwrap();
    let mut params = json!({"textDocument": {"uri": uri.as_str()},
        "position": {"line": at.0, "character": at.1}});
    if method == "textDocument/rename" {
        params["newName"] = json!(new);
    }
    let answer = s.handle_request(Request::new(1.into(), method.into(), params));
    answer.response_result.map_err(|e| e.message)
}

/// Each changed file's name with its text after the edits of `answer`.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn made(answer: Value, text_of: impl Fn(&str) -> String) -> BTreeMap<String, String> {
    let edit: WorkspaceEdit = serde_json::from_value(answer).unwrap();
    let mut out = BTreeMap::new();
    for (uri, mut edits) in edit.changes.unwrap() {
        let path = uri_to_path(&uri).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        let text = text_of(&name);
        let mut lines: Vec<Vec<u16>> = text
            .split('\n')
            .map(|l| l.encode_utf16().collect())
            .collect();
        edits.sort_by_key(|e| std::cmp::Reverse((e.range.start.line, e.range.start.character)));
        for e in edits {
            assert_eq!(e.range.start.line, e.range.end.line);
            let span = e.range.start.character as usize..e.range.end.character as usize;
            let line = &mut lines[e.range.start.line as usize];
            line.splice(span, e.new_text.encode_utf16());
        }
        let lines: Vec<String> = lines
            .iter()
            .map(|l| String::from_utf16(l).unwrap())
            .collect();
        assert!(out.insert(name, lines.join("\n")).is_none());
    }
    out
}

/// The line that `starts` (after its blanks) and the column of its first letter.
fn place(text: &str, starts: &str) -> (usize, usize) {
    let found = text
        .lines()
        .position(|l| l.trim_start().starts_with(starts));
    let k = found.unwrap_or_else(|| panic!("no line {starts:?}"));
    let line = text.lines().nth(k).unwrap();
    (k, line.len() - line.trim_start().len())
}

/// Where the elevator's name is in each file of [`folder`].
fn starts() -> [(&'static str, &'static str, (usize, usize)); 4] {
    [
        ("test.avl", "avl", place(&sample("test.avl"), "elevator")),
        (
            "test.run",
            "avl-run",
            place(&sample("test.run"), "elevator"),
        ),
        // A tab, a blank, `flap`, a blank and a no-break blank before the name.
        ("test.polars", "avl-polars", (4, 8)),
        ("s.toml", "volar-sweep", (4, 8)),
    ]
}

#[test]
fn every_file_renames_the_flap_lines_too() {
    let dir = folder("every", Some(SIDE));
    let on_disk = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    for (name, language, at) in starts() {
        let mut s = Server::new();
        open(&mut s, &dir.join(name), language, &on_disk(name));
        let answer = ask(&mut s, "textDocument/rename", &dir.join(name), at, "pitch").unwrap();
        let changed = made(answer, on_disk);
        let mut files = vec!["test.avl", "test.polars", "test.run"];
        if name == "s.toml" {
            files.insert(0, "s.toml");
        }
        assert_eq!(changed.keys().collect::<Vec<_>>(), files, "from {name}");

        // Only the name of the elevator's own flap line: not the comment's.
        let side = &changed["test.polars"];
        assert_eq!(
            *side,
            SIDE.replacen(" \u{a0}elevator ,", " \u{a0}pitch ,", 1),
            "from {name}"
        );
        // No mark is left with the renamed model; with the old side file there is one.
        let model = parse_avl(&changed["test.avl"]).unwrap();
        assert_eq!(
            model.control_names(),
            ["flap", "aileron", "pitch", "rudder"]
        );
        let marks = |side: &str| {
            let model = (dir.join("test.avl"), &changed["test.avl"]);
            side_diagnostics(side, &dir.join("test.polars"), Some((&model.0, model.1)))
        };
        assert_eq!(marks(side), []);
        let stale = marks(SIDE);
        assert_eq!(stale.len(), 1, "{stale:?}");
        assert_eq!(stale[0].range.start.line, 4);
        // The run file names the new control and the old one nowhere.
        assert!(changed["test.run"].contains("pitch "), "from {name}");
        assert!(!changed["test.run"].contains("elevator"), "from {name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The side file of an open editor counts, not the one on disk.
#[test]
fn the_open_side_file_is_the_one_renamed() {
    let dir = folder("open", Some("Wing, 1, a.csv\n"));
    let (file, _, at) = starts()[0];
    let mut s = Server::new();
    open(&mut s, &dir.join(file), "avl", &sample(file));
    let rename = |s: &mut Server| ask(s, "textDocument/rename", &dir.join(file), at, "pitch");
    let keys = |answer: Value| -> usize { answer["changes"].as_object().unwrap().len() };
    // The one on disk has no line for the elevator: the two files of before.
    assert_eq!(keys(rename(&mut s).unwrap()), 2);
    open(&mut s, &dir.join("test.polars"), "avl-polars", SIDE);
    assert_eq!(keys(rename(&mut s).unwrap()), 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_model_without_a_side_file_renames_as_before() {
    let with = folder("with", Some(SIDE));
    let without = folder("without", None);
    for (name, language, at) in starts() {
        if name == "test.polars" {
            continue;
        }
        let changes = |dir: &Path| {
            let mut s = Server::new();
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            open(&mut s, &dir.join(name), language, &text);
            let answer = ask(&mut s, "textDocument/rename", &dir.join(name), at, "pitch");
            made(answer.unwrap(), |f| {
                std::fs::read_to_string(dir.join(f)).unwrap()
            })
        };
        let mut more = changes(&with);
        assert!(more.remove("test.polars").is_some());
        assert_eq!(changes(&without), more, "from {name}");
        // A name with a comma, which stays in the one word of the other files.
        let mut s = Server::new();
        let text = std::fs::read_to_string(without.join(name)).unwrap();
        open(&mut s, &without.join(name), language, &text);
        let comma = ask(
            &mut s,
            "textDocument/rename",
            &without.join(name),
            at,
            "a,b",
        );
        assert!(comma.unwrap()["changes"].is_object(), "from {name}");
    }
    std::fs::remove_dir_all(&with).unwrap();
    std::fs::remove_dir_all(&without).unwrap();
}

#[test]
fn a_name_that_exists_is_refused() {
    let dir = folder("refused", Some(SIDE));
    for (name, language, at) in starts() {
        let mut s = Server::new();
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        open(&mut s, &dir.join(name), language, &text);
        let mut refused =
            |new: &str| ask(&mut s, "textDocument/rename", &dir.join(name), at, new).unwrap_err();
        // AVL's own refusals come first.
        assert_eq!(
            refused("rudder"),
            "a control named `rudder` exists already",
            "from {name}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn flap_edits_of_odd_files() {
    let model = sample("test.avl");
    let path = Path::new("x/test.polars");
    let edits = |text: &str, new: &str| flap_edits((text, path), &model, "elevator", new);
    assert_eq!(edits("", "pitch"), Ok(vec![]));
    assert_eq!(edits("Wing, 1, a.csv\nswept\n", "a,b"), Ok(vec![]));
    // T3852: a name with a comma, which the changed model reads back.
    let got = edits("flap elevator, 0 = a.csv; 5 = b.csv\n", "a,b").unwrap();
    assert_eq!((got.len(), got[0].new_text.as_str()), (1, "a,b"));
    // Capitals count, as in the side file itself.
    assert_eq!(edits("flap Elevator, 0 = a.csv\n", "pitch"), Ok(vec![]));
    // Every line of the control, also one that is still being written, and
    // Windows' line ends; columns are UTF-16 units.
    let text = "flap elevator\r\nflap  elevator, 0 = é😀.csv\r\n";
    let found: Vec<_> = (edits(text, "pitch").unwrap().into_iter())
        .map(|e| (e.range.start, e.range.end, e.new_text))
        .collect();
    let at = Position::new;
    let new = || "pitch".to_string();
    assert_eq!(
        found,
        [(at(0, 5), at(0, 13), new()), (at(1, 6), at(1, 14), new())]
    );
    // A flap table that stands there for the new name, of no control yet.
    let twice = "flap elevator, 0 = a.csv\nflap pitch, 0 = a.csv\n";
    assert_eq!(
        edits(twice, "pitch").unwrap_err(),
        "test.polars has a flap table for `pitch` already"
    );
    assert_eq!(edits(twice, "other").unwrap().len(), 1);
    // `flap NAME` that is a surface's name is that surface's line.
    let named = model.replacen("\nH-stab\n", "\nflap pitch\n", 1);
    assert_ne!(named, model);
    assert_eq!(
        flap_edits(
            ("flap elevator, 0 = a.csv\n", path),
            &named,
            "elevator",
            "pitch"
        )
        .unwrap_err(),
        "test.polars can't have a flap table for `pitch`: its line would be read as another name"
    );
    assert!(
        flap_edits(
            ("flap elevator, 0 = a.csv\n", path),
            &named,
            "elevator",
            "roll"
        )
        .is_ok()
    );
}

#[test]
fn only_a_controls_name_can_be_renamed_in_the_side_file() {
    let dir = folder("prepare", Some(SIDE));
    let side = dir.join("test.polars");
    let mut s = Server::new();
    open(&mut s, &side, "avl-polars", SIDE);
    let mut prepare = |at| ask(&mut s, "textDocument/prepareRename", &side, at, "").unwrap();
    // The name's first letter, its last, and right after it.
    let name = json!({"start": {"line": 4, "character": 8}, "end": {"line": 4, "character": 16}});
    for c in [8, 12, 16] {
        assert_eq!(prepare((4, c)), name, "{c}");
    }
    // The word `flap`, a deflection, a comment, a surface, past the end.
    for at in [(4, 3), (4, 19), (0, 8), (2, 2), (6, 0), (99, 0)] {
        assert_eq!(prepare(at), Value::Null, "{at:?}");
    }
    let none = ask(&mut s, "textDocument/rename", &side, (2, 2), "x").unwrap();
    assert_eq!(none, Value::Null);
    // A name that no control has: a quick fix's work, not a rename's.
    let model = sample("test.avl");
    let at = Position::new(0, 6);
    assert_eq!(flap_name_at("flap spoiler, 0 = a.csv", &model, at), None);
    assert!(flap_name_at("flap rudder, 0 = a.csv", &model, at).is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The editors' texts count, not the files', also when the client spells a
/// URI in its own way: VS Code on Windows writes `file:///c%3A/...` where
/// `path_to_uri` leaves the colon, here `%2D` for the folder's hyphens. A
/// second rename before a save then finds the first one's name in every file.
#[test]
fn unsaved_editors_count_however_their_uris_are_spelled() {
    let dir = folder("spelled", Some(SIDE));
    let spelled = |f: &str| {
        let uri = path_to_uri(&dir.join(f)).unwrap().as_str().to_string();
        let other = uri.replace('-', "%2D");
        assert_ne!(uri, other);
        other
    };
    let mut s = Server::new();
    let renamed = |f: &str, text: &str| match f {
        "test.polars" => text.replace("elevator ,", "pitch ,"),
        _ => text
            .replace("elevator", "pitch")
            .replace("Elevator", "pitch"),
    };
    let files = [
        ("test.avl", "avl", "pitch"),
        ("test.run", "avl-run", "pitch"),
        ("test.polars", "avl-polars", "flap \u{a0}pitch"),
    ];
    let mut texts = BTreeMap::new();
    for (f, language, _) in files {
        let disk = std::fs::read_to_string(dir.join(f)).unwrap();
        let text = renamed(f, &disk);
        assert_ne!(text, disk, "{f}");
        s.handle_notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({"textDocument": {"uri": spelled(f), "languageId": language,
                "version": 1, "text": text}}),
        ));
        texts.insert(f.to_string(), text);
    }
    for (f, _, starts) in files {
        let (line, start) = place(&texts[f], starts);
        let column = start + starts.encode_utf16().count() - 1;
        for method in ["textDocument/prepareRename", "textDocument/rename"] {
            let mut params = json!({"textDocument": {"uri": spelled(f)},
                "position": {"line": line, "character": column}});
            if method == "textDocument/rename" {
                params["newName"] = json!("nosey");
            }
            let answer = s.handle_request(Request::new(1.into(), method.into(), params));
            let answer = answer.response_result.map_err(|e| e.message).unwrap();
            if method == "textDocument/prepareRename" {
                assert_eq!(answer["start"]["line"], json!(line), "{f}: {answer}");
                continue;
            }
            let made = made(answer, |name| texts[name].clone());
            let names: Vec<&str> = made.keys().map(String::as_str).collect();
            assert_eq!(names, ["test.avl", "test.polars", "test.run"], "from {f}");
            for (name, text) in made {
                assert!(text.contains("nosey"), "from {f}: {name}");
                assert_eq!(
                    text,
                    texts[&name].replace("pitch", "nosey"),
                    "from {f}: {name}"
                );
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
