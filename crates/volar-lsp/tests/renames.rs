//! T3507: `volar/renamedNames`, what an `.avl` or `.polars` file says once
//! the files that it names, or it itself, have other names or places. Every
//! answer is checked on files: with the edits made and the files renamed, the
//! document's names lead to the same bytes as before.

use std::path::{Path, PathBuf};

use lsp_server::{Request, RequestId};
use serde_json::{Value, json};
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::document::offset;
use volar_lsp::links::avl_names;
use volar_lsp::side_file::side_names;
use volar_testdata::runs_dir;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-renames-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn uri(path: &Path) -> Value {
    json!(path_to_uri(path).unwrap().as_str())
}

fn request(params: Value) -> Result<Value, (i32, String)> {
    let request = Request::new(RequestId::from(1), "volar/renamedNames".into(), params);
    let answer = Server::new().handle_request(request).response_result;
    answer.map_err(|e| (e.code, e.message))
}

/// The answer for the document `file` of `text` and the renames `files`.
fn ask(file: &Path, text: &str, files: &[(PathBuf, PathBuf)]) -> Value {
    let pair = |(from, to): &(PathBuf, PathBuf)| json!({"from": uri(from), "to": uri(to)});
    let files: Vec<Value> = files.iter().map(pair).collect();
    request(json!({"textDocument": {"uri": uri(file)}, "text": text, "files": files})).unwrap()
}

/// `text` with the answer's edits, the last one first.
fn edited(text: &str, answer: &Value) -> String {
    let mut out = text.to_string();
    for e in answer["edits"].as_array().unwrap().iter().rev() {
        let at = |key: &str| {
            let [line, character] = [&e["line"], &e[key]].map(|v| v.as_u64().unwrap() as u32);
            offset(text, lsp_types::Position::new(line, character)).unwrap()
        };
        out.replace_range(at("from")..at("to"), e["text"].as_str().unwrap());
    }
    out
}

fn names(file: &Path, text: &str) -> Vec<String> {
    let all = match file.extension().unwrap().to_str().unwrap() {
        "avl" => avl_names(text),
        _ => side_names(text, None),
    };
    all.into_iter().map(|(name, _)| name).collect()
}

/// The names after the renames, which are made in the folder too: every one
/// must lead to the bytes that it led to before.
fn renamed(file: &Path, text: &str, files: &[(PathBuf, PathBuf)]) -> Vec<String> {
    let bytes = |file: &Path, name: &String| {
        let path = file.parent().unwrap().join(name);
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let before: Vec<_> = names(file, text).iter().map(|n| bytes(file, n)).collect();
    let answer = ask(file, text, files);
    assert_eq!(answer["kept"], json!([]));
    let mut later = file.to_path_buf();
    for (from, to) in files {
        if let Ok(rest) = file.strip_prefix(from) {
            later = if rest == Path::new("") {
                to.clone()
            } else {
                to.join(rest)
            };
        }
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::rename(from, to).unwrap();
    }
    let text = edited(text, &answer);
    let after = names(file, &text);
    let read: Vec<_> = after.iter().map(|n| bytes(&later, n)).collect();
    assert!(read == before, "{after:?}");
    // Nothing is left to do.
    let done = ask(&later, &text, files);
    assert_eq!(done, json!({"edits": [], "kept": []}));
    after
}

const HEAD: &str = "w\n0\n0 0 0\n1 1 1\n0 0 0\n";

/// Every sample of AVL's that names files: with each file under another name,
/// one with blanks in it, with the model in another folder, and with both.
#[test]
fn every_sample() {
    let mut named = 0;
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "avl") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let text = volar_io::text::decode(&bytes).text.into_owned();
        let mut files = names(&path, &text);
        files.sort();
        files.dedup();
        files.retain(|f| runs_dir().join(f).is_file());
        // A sample may name a file that AVL's folder has not.
        let all = names(&path, &text).iter().all(|n| files.contains(n));
        if files.is_empty() || !all {
            continue;
        }
        named += 1;
        for round in 0..3 {
            let dir = scratch("sample");
            let model = dir.join(path.file_name().unwrap());
            std::fs::write(&model, &bytes).unwrap();
            for f in &files {
                std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
            }
            let new = |k: usize| format!("foils/a new {k}.dat");
            let mut renames = Vec::new();
            if round != 1 {
                let each = files.iter().enumerate();
                renames.extend(each.map(|(k, f)| (dir.join(f), dir.join(new(k)))));
            }
            if round != 0 {
                let to = dir.join("models/other.avl");
                renames.push((model.clone(), to));
            }
            let after = renamed(&model, &text, &renames);
            let up = if round == 0 { "" } else { "../" };
            for (was, is) in names(&path, &text).iter().zip(&after) {
                let k = files.iter().position(|f| f == was).unwrap();
                let name = if round == 1 { was.clone() } else { new(k) };
                assert_eq!(*is, format!("{up}{name}"));
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
    assert!(named >= 5, "{named}");
}

/// The lines as they are written: quotes, comments, blanks, tabs in front,
/// letters of two UTF-16 units, Windows' line ends, whole paths and `./`.
#[test]
fn each_way_to_write_a_name() {
    let dir = scratch("ways");
    let model = dir.join("w.avl");
    let whole = dir.join("f.dat").to_string_lossy().replace('\\', "/");
    let to = dir.join("g.dat").to_string_lossy().replace('\\', "/");
    let line = |line: &str, new: &str| {
        let from = [dir.join("f.dat"), dir.join("sub/g.dat")];
        std::fs::write(&from[0], "f").unwrap();
        for end in ["\n", "\r\n"] {
            let text = format!("{HEAD}SURFACE\nWing\n1 1\nSECTION\n0 0 0 1 0\nAFILE\n{line}\n");
            let text = text.replace('\n', end);
            let answer = ask(&model, &text, &[(from[0].clone(), dir.join("g.dat"))]);
            let got = edited(&text, &answer);
            assert_eq!(got, text.replace(line, new), "{line}: {answer}");
            assert_eq!(answer["edits"].as_array().unwrap().len(), 1);
        }
    };
    line("f.dat", "g.dat");
    line("  f.dat  ! f.dat", "  g.dat  ! f.dat");
    line("\"f.dat\" f.dat", "\"g.dat\" f.dat");
    line("\u{1F6E9} \"f.dat\"", "\u{1F6E9} \"g.dat\"");
    line("./f.dat", "./g.dat");
    line("sub/../f.dat", "g.dat");
    line(&whole, &to);

    // In quotes where the bare name would be a comment.
    let from = (dir.join("f.dat"), dir.join("#1.dat"));
    let section = |name: &str| {
        format!(
            "{HEAD}SURFACE\nWing\n1 1\nSECTION\n0 0 0 1 0\nAFILE 0 1\n{name}\nBODY\nb\n1 1\nBFILE\nf.dat\n"
        )
    };
    let answer = ask(&model, &section("f.dat"), std::slice::from_ref(&from));
    let quoted = section("\"#1.dat\"").replace("\nf.dat\n", "\n\"#1.dat\"\n");
    assert_eq!(edited(&section("f.dat"), &answer), quoted);

    // No way to write these: AVL ends the line at a `!`, the name at a quote.
    for bad in ["a!b.dat", "a\"b.dat"] {
        let answer = ask(
            &model,
            &section("f.dat"),
            &[(from.0.clone(), dir.join(bad))],
        );
        let kept = |line: u32| json!({"line": line, "name": "f.dat", "now": bad});
        assert_eq!(answer, json!({"edits": [], "kept": [kept(11), kept(16)]}));
    }

    // Not there, and a name that is another file's.
    let calm = json!({"edits": [], "kept": []});
    let none = (dir.join("none.dat"), dir.join("g.dat"));
    assert_eq!(ask(&model, &section("none.dat"), &[none]), calm);
    let other = (dir.join("f.data"), dir.join("g.dat"));
    std::fs::write(&other.0, "x").unwrap();
    assert_eq!(ask(&model, &section("f.dat"), &[other]), calm);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A folder renamed: with the files in it, with the model in it, and with
/// both, where the names stay.
#[test]
fn folders() {
    let text = |a: &str, b: &str| {
        format!(
            "{HEAD}SURFACE\nWing\n1 1\nSECTION\n0 0 0 1 0\nAFILE\n{a}\nSECTION\n0 1 0 1 0\nAFILE\n{b}\n"
        )
    };
    let case = |model: &str, given: [&str; 2], from: &str, to: &str, want: [&str; 2]| {
        let dir = scratch("folders");
        for folder in ["m/foils", "foils"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::write(dir.join("foils/a.dat"), "a").unwrap();
        std::fs::write(dir.join("m/foils/b.dat"), "b").unwrap();
        let model = dir.join(model);
        let text = text(given[0], given[1]);
        std::fs::write(&model, &text).unwrap();
        assert_eq!(
            renamed(&model, &text, &[(dir.join(from), dir.join(to))]),
            want
        );
        std::fs::remove_dir_all(&dir).unwrap();
    };
    let top = ["foils/a.dat", "m/foils/b.dat"];
    let low = ["../foils/a.dat", "foils/b.dat"];
    case(
        "w.avl",
        top,
        "foils",
        "shapes",
        ["shapes/a.dat", "m/foils/b.dat"],
    );
    case("w.avl", top, "m", "n", ["foils/a.dat", "n/foils/b.dat"]);
    case("m/w.avl", low, "m", "n", low);
    case(
        "m/w.avl",
        low,
        "m",
        "deep/n",
        ["../../foils/a.dat", "foils/b.dat"],
    );
    case("m/w.avl", low, "foils", "m/a", ["a/a.dat", "foils/b.dat"]);
    case(
        "m/w.avl",
        low,
        "m/foils",
        "m/f",
        ["../foils/a.dat", "f/b.dat"],
    );
}

/// The polar files of a `.polars` file: several on a line, a flap's, one with
/// a comma that the line has no room for, and the file in another folder.
#[test]
fn polars_files() {
    let dir = scratch("polars");
    let side = dir.join("w.polars");
    for f in ["a.csv", "b.csv", "c.csv"] {
        std::fs::write(dir.join(f), f).unwrap();
    }
    let text = "# a.csv\nWing, 1, a.csv; b.csv\nWing, 2, b.csv\nflap, 10 = c.csv; 20=a.csv\n";
    let [a, b, c] = ["a.csv", "b.csv", "c.csv"].map(|f| dir.join(f));
    let comma = ask(&side, text, &[(c.clone(), dir.join("c,1.csv"))]);
    assert_eq!(comma["edits"], json!([]));
    assert_eq!(
        comma["kept"],
        json!([{"line": 3, "name": "c.csv", "now": "c,1.csv"}])
    );
    let before = names(&side, text);
    assert_eq!(before.len(), 5);
    let after = renamed(
        &side,
        text,
        &[(a, dir.join("p/a 1.csv")), (b, dir.join("bb.csv"))],
    );
    let new = |n: &String| n.replace("a.csv", "p/a 1.csv").replace("b.csv", "bb.csv");
    assert_eq!(after, before.iter().map(new).collect::<Vec<_>>());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3516: the first line that "New Section Polars File" wrote has the model's
/// name, and gets the new one with it; no other line does, and no other file.
#[test]
fn the_title_of_a_started_polars_file() {
    let dir = scratch("title");
    let file = volar_io::avl::parse_avl(&format!(
        "{HEAD}SURFACE\nWing\n1 1\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n"
    ));
    let start = |model: &str| volar_lsp::side_file::start_text(file.as_ref().unwrap(), model);
    let more = "# made for \u{1F6E9} w.avl, mine\n";
    let text = start("w.avl") + more;
    let side = dir.join("w.polars");
    let rename = |from: &str, to: &str| [(dir.join(from), dir.join(to))];
    for to in ["\u{1F6E9}w.avl", "sub/new.wing.avl"] {
        let answer = ask(&side, &text, &rename("w.avl", to));
        let name = to.trim_start_matches("sub/");
        assert_eq!(edited(&text, &answer), start(name) + more);
        assert_eq!(answer["edits"].as_array().unwrap().len(), 1);
    }
    let calm = json!({"edits": [], "kept": []});
    let other = "# Section polars of old.avl, a line per section\n";
    for (file, text, renames) in [
        (&side, &*text, rename("w.avl", "sub/w.avl")),
        (&side, &*text, rename("v.avl", "u.avl")),
        (&side, &*text, rename("w.polars", "u.polars")),
        (&side, other, rename("w.avl", "u.avl")),
        (&side, more, rename("w.avl", "u.avl")),
        (&side, "", rename("w.avl", "u.avl")),
        (&dir.join("v.polars"), &*text, rename("w.avl", "u.avl")),
    ] {
        assert_eq!(ask(file, text, &renames), calm, "{text} {renames:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_is_no_question() {
    let file = json!({"uri": uri(&runs_dir().join("w.avl"))});
    let good = json!({"textDocument": file, "text": "", "files": []});
    assert_eq!(
        request(good.clone()).unwrap(),
        json!({"edits": [], "kept": []})
    );
    let bad = "bad volar/renamedNames parameters".to_string();
    for (key, value) in [
        (
            "textDocument",
            json!({"uri": uri(&runs_dir().join("w.run"))}),
        ),
        ("textDocument", json!({"uri": "untitled:w.avl"})),
        ("textDocument", Value::Null),
        ("text", Value::Null),
        ("files", Value::Null),
        ("files", json!([{"from": file["uri"]}])),
    ] {
        let mut asked = good.clone();
        asked[key] = value;
        assert_eq!(request(asked), Err((-32602, bad.clone())), "{key}");
    }
}
