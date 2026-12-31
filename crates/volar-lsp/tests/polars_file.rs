//! T3059: the `volar/polarsFile` request behind "New Section Polars File":
//! the lines it starts name every section as the program's own reader of the
//! side file (`volar_aero::polar::read_side_file`) does.

use std::path::{Path, PathBuf};

use lsp_server::{Notification, Request, RequestId};
use serde_json::{Value, json};
use volar_aero::polar::read_side_file;
use volar_io::avl::parse_avl;
use volar_lsp::Server;
use volar_lsp::diagnostics::{path_to_uri, uri_to_path};
use volar_lsp::side_file::{polars_file, start_text};
use volar_testdata::runs_dir;

const POLAR: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n5e5,0,8,0.9,0.016,-0.05\n";

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-polars-file-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The commented lines that name a section: those after the head's.
fn lines(text: &str) -> Vec<&str> {
    let (_, body) = text.split_once("\n\n").unwrap();
    body.lines().filter(|l| !l.is_empty()).collect()
}

/// Every sample of AVL's: as started the file holds no polar, and with
/// the `#`s away and its polars there, one for every section.
#[test]
fn each_section_of_each_sample_has_its_line() {
    let dir = scratch("samples");
    let mut samples = 0;
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "avl") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let avl = parse_avl(&volar_io::text::decode(&bytes).text);
        // A model of bodies only has no line, and gets no file.
        let Some(avl) = avl.ok().filter(|a| !a.surfaces.is_empty()) else {
            continue;
        };
        let name = path.file_name().unwrap().to_str().unwrap();
        let text = start_text(&avl, name);
        assert!(text.starts_with(&format!("# Section polars of {name}, ")));
        assert!(text.lines().all(|l| l.is_empty() || l.starts_with('#')));
        let empty = read_side_file(&text, &avl, &dir).unwrap();
        assert!(empty.sections.iter().flatten().all(Option::is_none));

        let (named, unnamed): (Vec<&str>, Vec<&str>) =
            lines(&text).into_iter().partition(|l| l.ends_with(".csv"));
        let filled: String = named
            .iter()
            .map(|l| {
                let line = l.strip_prefix("# ").unwrap();
                let file = line.rsplit(", ").next().unwrap();
                std::fs::write(dir.join(file), POLAR).unwrap();
                format!("{line}\n")
            })
            .collect();
        let span = read_side_file(&filled, &avl, &dir).unwrap_or_else(|e| panic!("{name}: {e}"));
        // A surface that no line can name is told so, in one line.
        let without = span.sections.iter().filter(|s| s.contains(&None)).count();
        assert_eq!(without, unnamed.len(), "{name}: {unnamed:?}");
        for (s, sections) in span.sections.iter().enumerate() {
            let all = sections.iter().all(Option::is_some);
            assert!(all || sections.iter().all(Option::is_none), "{name}: {s}");
        }
        assert_eq!(
            named.len(),
            span.sections.iter().flatten().flatten().count(),
            "{name}"
        );
        samples += 1;
        // The two samples of the task, in full.
        if name == "test.avl" || name == "b737.avl" {
            assert_eq!(without, 0, "{name}");
        }
        if name == "test.avl" {
            assert_eq!(
                lines(&text),
                [
                    "# Wing, 1, sd7037.csv",
                    "# Wing, 2, sd7037.csv",
                    "# H-stab, 1, flat.csv",
                    "# H-stab, 2, flat.csv",
                    "# V-stab, 1, flat.csv",
                    "# V-stab, 2, flat.csv",
                ]
            );
        }
    }
    assert!(samples > 20, "{samples}");
    std::fs::remove_dir_all(&dir).unwrap();
}

const HEAD: &str = "w\n0\n0 0 0\n1 1 1\n0 0 0\n";

fn surface(name: &str, airfoils: &[&str]) -> String {
    let sections: String = airfoils
        .iter()
        .enumerate()
        .map(|(k, a)| format!("SECTION\n0 {k} 0 1 0\n{a}"))
        .collect();
    format!("SURFACE\n{name}\n4 1\n{sections}")
}

/// The proposed names: one per airfoil, without what parts a line's words
/// or a folder, and the surfaces that a side file can't name.
#[test]
fn the_names() {
    let text = [
        HEAD,
        &surface(
            "Main wing",
            &[
                "NACA\n12\n",
                "NACA\n2412\n",
                "AFILE\nfoils/a b;1.v2.dat\n",
                "AFILE\nplain\n",
            ],
        ),
        &surface("Tail", &["AIRFOIL\n1 0\n0.5 0.1\n0 0\n0.5 -0.1\n1 0\n", ""]),
        &surface("Main wing", &["", ""]),
        &surface("Fin, left", &["", ""]),
    ]
    .concat();
    let avl = parse_avl(&text).unwrap();
    assert_eq!(
        lines(&start_text(&avl, "w.avl")),
        [
            "# Main wing, 1, naca0012.csv",
            "# Main wing, 2, naca2412.csv",
            "# Main wing, 3, a-b-1.v2.csv",
            "# Main wing, 4, plain.csv",
            "# Tail, 1, Tail-1.csv",
            "# Tail, 2, flat.csv",
            "# Main wing: a line goes to the first surface of this name: rename it in the .avl file",
            // T3851: a name with a comma has its lines too.
            "# Fin, left, 1, flat.csv",
            "# Fin, left, 2, flat.csv",
        ]
    );
}

#[test]
fn the_request() {
    let dir = scratch("request");
    let model = dir.join("w.avl");
    let uri = path_to_uri(&model).unwrap().as_str().to_string();
    let mut s = Server::new();
    let open = |s: &mut Server, uri: &str, language: &str, text: &str| {
        s.handle_notification(Notification::new(
            "textDocument/didOpen".to_string(),
            json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
        ));
    };
    let ask = |s: &mut Server, params: Value| {
        s.handle_request(Request::new(
            RequestId::from(3),
            "volar/polarsFile".into(),
            params,
        ))
        .response_result
    };
    let of = |uri: &str| json!({"textDocument": {"uri": uri}});
    // Not open.
    assert_eq!(ask(&mut s, of(&uri)).unwrap(), Value::Null);
    // The editor's text counts, saved or not.
    let text = format!("{HEAD}{}", surface("Wing", &["", "NACA\n4412\n"]));
    open(&mut s, &uri, "avl", &text);
    let got = ask(&mut s, of(&uri)).unwrap();
    // The model's folder as its address reads: with `/` on Windows.
    let beside = uri_to_path(&path_to_uri(&model).unwrap()).unwrap();
    let beside = beside.with_file_name("w.polars");
    assert_eq!(
        (&got["file"], &got["path"]),
        (&json!("w.polars"), &json!(beside.to_string_lossy()))
    );
    assert_eq!(got["text"], start_text(&parse_avl(&text).unwrap(), "w.avl"));
    assert!(!dir.join("w.polars").exists(), "the server writes nothing");
    // There already: no text to write over it, even with a broken model.
    std::fs::write(dir.join("w.polars"), "# mine\n").unwrap();
    assert_eq!(ask(&mut s, of(&uri)).unwrap()["text"], Value::Null);
    assert_eq!(polars_file(&model, "w\n")["text"], Value::Null);
    std::fs::remove_file(dir.join("w.polars")).unwrap();
    assert_eq!(
        polars_file(&model, HEAD),
        json!({"error": "w.avl has no surface"})
    );
    let broken = polars_file(&model, "w\n0\n");
    let error = broken["error"].as_str().unwrap();
    assert!(error.starts_with("w.avl can't be read: "), "{error}");

    open(&mut s, "untitled:u.avl", "avl", &text);
    assert_eq!(ask(&mut s, of("untitled:u.avl")).unwrap(), Value::Null);
    let run = path_to_uri(Path::new(&dir.join("w.run"))).unwrap();
    open(&mut s, run.as_str(), "avl-run", "");
    assert_eq!(ask(&mut s, of(run.as_str())).unwrap(), Value::Null);
    let e = ask(&mut s, json!({})).unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (-32602, "bad volar/polarsFile parameters")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
