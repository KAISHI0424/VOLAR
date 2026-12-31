//! T3083: "Make all N sure fixes" (`source.fixAll`) of a sweep file and of a
//! section polars file: every mark with one right answer, in one edit.

use std::path::{Path, PathBuf};

use lsp_server::{Notification, Request};
use lsp_types::{CodeAction, CodeActionKind, Uri};
use proptest::prelude::*;
use serde_json::{Value, json};
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::document::offset;
use volar_testdata::runs_dir;

const POLAR: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n5e5,0,8,0.9,0.016,-0.05\n";

/// A folder with `test.avl` (surfaces `Wing`, `H-stab` and `V-stab`; controls
/// `flap`, `aileron`, `elevator` and `rudder`) and a polar.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-fix-all-{tag}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    std::fs::write(dir.join("a.csv"), POLAR).unwrap();
    dir
}

/// A server with `text` open as `name` in `dir`.
fn open(dir: &Path, name: &str, language: &str, text: &str) -> (Server, Uri) {
    let mut server = Server::default();
    let uri = path_to_uri(&dir.join(name)).unwrap();
    let params = json!({"textDocument":
        {"uri": uri, "languageId": language, "version": 1, "text": text}});
    server.handle_notification(Notification::new("textDocument/didOpen".into(), params));
    (server, uri)
}

/// The actions on `line` (from 0), asked for `only` these kinds.
fn actions(server: &mut Server, uri: &Uri, line: u32, only: Option<&str>) -> Vec<CodeAction> {
    let at = json!({"line": line, "character": 0});
    let mut context = json!({"diagnostics": []});
    if let Some(only) = only {
        context["only"] = json!([only]);
    }
    let params = json!({"textDocument": {"uri": uri}, "range": {"start": at, "end": at},
        "context": context});
    let answer = server.handle_request(Request::new(
        1.into(),
        "textDocument/codeAction".into(),
        params,
    ));
    let answer: Value = answer.response_result.unwrap();
    serde_json::from_value(answer).unwrap()
}

/// The actions of `kind` that make every fix.
fn all_of(actions: &[CodeAction], kind: &CodeActionKind) -> Vec<CodeAction> {
    let own = actions.iter().filter(|a| a.title.starts_with("Make "));
    own.filter(|a| a.kind.as_ref() == Some(kind))
        .cloned()
        .collect()
}

/// `text` with the one edit of `action` made.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn made(text: &str, action: &CodeAction) -> String {
    let changes = action.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let edits: Vec<_> = changes.values().flatten().collect();
    let [edit] = edits[..] else {
        panic!("{edits:?}")
    };
    let [from, to] = [edit.range.start, edit.range.end].map(|p| offset(text, p).unwrap());
    format!("{}{}{}", &text[..from], edit.new_text, &text[to..])
}

/// The title and the text of the only `source.fixAll` action of `text`.
fn fixed(dir: &Path, name: &str, language: &str, text: &str) -> Option<(String, String)> {
    let (mut server, uri) = open(dir, name, language, text);
    let got = actions(&mut server, &uri, 0, Some("source.fixAll"));
    let found = all_of(&got, &CodeActionKind::SOURCE_FIX_ALL);
    // The same whichever way it is asked for, and none without asking.
    let source = actions(&mut server, &uri, 0, Some("source"));
    assert_eq!(all_of(&source, &CodeActionKind::SOURCE_FIX_ALL), found);
    for other in [None, Some("quickfix"), Some("source.organizeImports")] {
        let got = actions(&mut server, &uri, 0, other);
        assert_eq!(all_of(&got, &CodeActionKind::SOURCE_FIX_ALL), []);
    }
    assert!(found.len() < 2);
    found.first().map(|a| (a.title.clone(), made(text, a)))
}

fn sweep(dir: &Path, text: &str) -> Option<(String, String)> {
    fixed(dir, "t.sweep.toml", "volar-sweep", text)
}

/// A sweep file with five names a letter or two off, one of which (`modle`)
/// hides the others until it is put right.
const WRONG: &str = r#"# five
[sweep]
modle = "test.avl" # α₀ 𝛼

[[parameter]]
path = "alhpa"
values = [0, 2]

[[parameter]]
path = "elevatr"
values = [0, 1]

[output]
columns = ["CL", "stall_margn", "neutral_poin"]
"#;

#[test]
fn five_names_are_right_after_one_action() {
    let dir = folder("sweep");
    let right = WRONG
        .replace("modle", "model")
        .replace("alhpa", "alpha")
        .replace("elevatr", "elevator")
        .replace("stall_margn", "stall_margin")
        .replace("neutral_poin", "neutral_point");
    for (from, to) in [("\n", "\n"), ("\n", "\r\n")] {
        let [text, want] = [WRONG, &right].map(|t| t.replace(from, to));
        let (title, got) = sweep(&dir, &text).unwrap();
        assert_eq!(got, want);
        assert_eq!(title, "Make all 5 sure fixes");
        // Nothing is left to do.
        assert_eq!(sweep(&dir, &got), None);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_mark_offers_it_beside_its_own_fix() {
    let dir = folder("beside");
    let text = WRONG.replace("modle", "model");
    let (mut server, uri) = open(&dir, "t.sweep.toml", "volar-sweep", &text);
    let of = |server: &mut Server, line, only| {
        let got = actions(server, &uri, line, only);
        let titles: Vec<String> = got.into_iter().map(|a| a.title).collect();
        titles
    };
    let all = "Make all 4 sure fixes";
    for only in [None, Some("quickfix")] {
        assert_eq!(of(&mut server, 5, only), ["Change to `alpha`", all]);
        assert_eq!(of(&mut server, 9, only), ["Change to `elevator`", all]);
        // Lines without a mark.
        assert_eq!(of(&mut server, 0, only), [""; 0]);
        assert_eq!(of(&mut server, 6, only), [""; 0]);
    }
    let quick = actions(&mut server, &uri, 5, None);
    let quick = &all_of(&quick, &CodeActionKind::QUICKFIX)[0];
    let source = actions(&mut server, &uri, 0, Some("source.fixAll"));
    let source = all_of(&source, &CodeActionKind::SOURCE_FIX_ALL);
    assert_eq!(quick.edit, source[0].edit);
    // One mark alone has its own fix, which the source action makes too.
    let one = text
        .replace("elevatr", "elevator")
        .replace("margn", "margin")
        .replace("poin\"", "point\"");
    let (mut server, _) = open(&dir, "t.sweep.toml", "volar-sweep", &one);
    assert_eq!(of(&mut server, 5, None), ["Change to `alpha`"]);
    let right = one.replace("alhpa", "alpha");
    let title = "Make the one sure fix".to_string();
    assert_eq!(sweep(&dir, &one), Some((title, right)));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn choices_and_fixes_that_clash_are_left() {
    let dir = folder("choices");
    let file = |columns: &str| {
        format!(
            "[sweep]\nmodel = \"test.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n\
             [output]\ncolumns = [{columns}]\n"
        )
    };
    // `Cmm` may be Cm, Cmq or Cma.
    let choice = file("\"CL\", \"Cmm\"");
    let (mut server, uri) = open(&dir, "t.sweep.toml", "volar-sweep", &choice);
    assert_eq!(actions(&mut server, &uri, 8, None).len(), 3);
    assert_eq!(sweep(&dir, &choice), None);
    // Beside a sure one it stays as it is.
    let one = |columns: &str| {
        (
            sweep(&dir, &file(columns)),
            "Make the one sure fix".to_string(),
        )
    };
    let (got, title) = one("\"Cmm\", \"stall_margn\"");
    assert_eq!(got, Some((title, file("\"Cmm\", \"stall_margin\""))));
    // A column that is there already would be there twice, which no sweep takes.
    let twice = file("\"stall_margin\", \"stall_margn\"");
    assert!(volar_io::sweep::parse_sweep(&twice).is_ok());
    let made = file("\"stall_margin\", \"stall_margin\"");
    assert!(volar_io::sweep::parse_sweep(&made).is_err());
    assert_eq!(sweep(&dir, &twice), None);
    let (got, title) = one("\"stall_margin\", \"stall_margn\", \"neutral_poin\"");
    let want = file("\"stall_margin\", \"stall_margn\", \"neutral_point\"");
    assert_eq!(got, Some((title, want)));
    // Another run case is another flight condition, though its fix is preferred.
    std::fs::copy(
        volar_testdata::workspace_root().join("tests/data/polars/test.run"),
        dir.join("test.run"),
    )
    .unwrap();
    let case = file("\"CL\"").replace("\n\n[[", "\ncase = 7\n\n[[");
    let (mut server, uri) = open(&dir, "t.sweep.toml", "volar-sweep", &case);
    let own = actions(&mut server, &uri, 2, None);
    assert_eq!(own.len(), 1);
    assert_eq!(
        (&*own[0].title, own[0].is_preferred),
        ("Change to run case 1", Some(true))
    );
    assert_eq!(sweep(&dir, &case), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_side_files_names_and_missing_files() {
    let dir = folder("side");
    let side = |text: &str| fixed(&dir, "test.polars", "avl-polars", text);
    let wrong = "# α\nwing, 1, a.csv\nWingg, 2, b.csv\nH-stb, 1, A.cvs\nH-stab, 2, a.csv\n";
    let (title, got) = side(wrong).unwrap();
    let (mut server, uri) = open(&dir, "test.polars", "avl-polars", wrong);
    // What the lines' own fixes make one after the other.
    let mut each = wrong.to_string();
    let mut count = 0;
    for line in 0..5 {
        for _ in 0..3 {
            let (mut server, uri) = open(&dir, "test.polars", "avl-polars", &each);
            let own = actions(&mut server, &uri, line, None);
            let Some(fix) = own.iter().find(|a| a.is_preferred == Some(true)) else {
                break;
            };
            each = made(&each, fix);
            count += 1;
        }
    }
    assert!(count > 2, "{each}");
    assert_eq!(got, each);
    assert_eq!(title, format!("Make all {count} sure fixes"));
    assert_eq!(side(&got), None, "{got}");
    let quick = actions(&mut server, &uri, 3, None);
    assert_eq!(all_of(&quick, &CodeActionKind::QUICKFIX).len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, ..ProptestConfig::default() })]

    /// Whatever names are wrong, only they change.
    #[test]
    fn the_right_file_comes_back(wrong in proptest::collection::vec(any::<bool>(), 5)) {
        let dir = folder("random");
        let names = [
            ("modle", "model"),
            ("alhpa", "alpha"),
            ("elevatr", "elevator"),
            ("stall_margn", "stall_margin"),
            ("neutral_poin", "neutral_point"),
        ];
        let (mut text, mut right) = (WRONG.to_string(), WRONG.to_string());
        for ((from, to), wrong) in names.iter().zip(&wrong) {
            right = right.replace(from, to);
            if !wrong {
                text = text.replace(from, to);
            }
        }
        let n = wrong.iter().filter(|w| **w).count();
        let title = match n {
            1 => "Make the one sure fix".to_string(),
            n => format!("Make all {n} sure fixes"),
        };
        prop_assert_eq!(sweep(&dir, &text), (n > 0).then_some((title, right)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
