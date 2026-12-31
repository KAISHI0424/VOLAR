//! T3070, T3071: in a section polars file (`NAME.polars`) the quick fixes of
//! a nearly right name and of deflections out of order, the outline, and Go
//! to Definition into the model.

use std::path::{Path, PathBuf};

use lsp_server::{Notification, Request};
use lsp_types::{CodeAction, DocumentSymbol, Location, Position, Range, SymbolKind};
use serde_json::{Value, json};
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::polar_side::{FlapLines, refused_lines};
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::side_file::{side_definition, side_diagnostics, side_fixes, side_symbols};
use volar_testdata::{runs_dir, workspace_root};

const POLAR: &str = "re,mach,alpha,cl,cd,cm\n5e5,0,-4,-0.3,0.011,-0.02\n5e5,0,8,0.9,0.016,-0.05\n";

/// A folder with AVL's sample `test.avl` (surfaces `Wing`, `H-stab` and
/// `V-stab` of two sections each, a control on each) and a polar.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-polars-edits-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::write(dir.join("a.csv"), POLAR).unwrap();
    dir
}

fn sample(name: &str) -> String {
    let bytes = std::fs::read(runs_dir().join(name)).unwrap();
    // Windows checks AVL's samples out with CR LF.
    volar_io::text::decode(&bytes).text.replace("\r\n", "\n")
}

/// The byte of `line` that `units` UTF-16 units come before.
fn byte(line: &str, units: u32) -> usize {
    let mut left = units as usize;
    let chars = line.chars().take_while(|c| {
        let take = left > 0;
        left = left.saturating_sub(c.len_utf16());
        take
    });
    chars.map(char::len_utf8).sum()
}

/// `text` with the one edit of `fix` made.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn made(text: &str, fix: &CodeAction) -> String {
    let changes = fix.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let edits: Vec<_> = changes.values().flatten().collect();
    let [edit] = edits[..] else {
        panic!("{edits:?}")
    };
    let Range { start, end } = edit.range;
    assert_eq!(start.line, end.line);
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let line = &mut lines[start.line as usize];
    let span = byte(line, start.character)..byte(line, end.character);
    line.replace_range(span, &edit.new_text);
    lines.join("\n")
}

/// Every fix of `text`, as (line, title).
fn fixes(text: &str, dir: &Path, model: &AvlFile, lines: (u32, u32)) -> Vec<CodeAction> {
    let uri = path_to_uri(&dir.join("test.polars")).unwrap();
    side_fixes(text, &uri, dir, Some(model), lines)
}

fn refused(text: &str, dir: &Path, model: &AvlFile) -> Vec<usize> {
    let refused = refused_lines(text, model, dir, FlapLines::Read);
    refused.iter().map(|e| e.line()).collect()
}

#[test]
fn a_fix_leaves_no_mark_on_its_line() {
    let dir = folder("fix");
    let source = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let model = parse_avl(&source).unwrap();
    for (line, title, fixed) in [
        ("Wnig, 1, a.csv", "Change to `Wing`", "Wing, 1, a.csv"),
        ("\t wing ,1,a.csv ", "Change to `Wing`", "\t Wing ,1,a.csv "),
        ("H-stb, 2, a.csv", "Change to `H-stab`", "H-stab, 2, a.csv"),
        (
            "flap elevatr, 0 = a.csv; 5 = a.csv",
            "Change to `elevator`",
            "flap elevator, 0 = a.csv; 5 = a.csv",
        ),
        (
            "  flap   Elevator , 0=a.csv",
            "Change to `elevator`",
            "  flap   elevator , 0=a.csv",
        ),
        (
            "flap elevator, 10 = a.csv; 0 = a.csv",
            "Put the deflections in order",
            "flap elevator, 0 = a.csv; 10 = a.csv",
        ),
        // What is between the parts stays.
        (
            "flap elevator,20=a.csv ;  -5e0 = a.csv;3 =  a.csv  ",
            "Put the deflections in order",
            "flap elevator,-5e0 = a.csv ;  3 =  a.csv;20=a.csv  ",
        ),
    ] {
        // After a comment with other letters, and with Windows' line ends.
        let text = format!("# \u{e9}\u{1d11e}\r\n{line}\r\nWing, 2, a.csv\r\n");
        assert_eq!(refused(&text, &dir, &model), [2], "{line:?}");
        let got = fixes(&text, &dir, &model, (0, 9));
        let [fix] = &got[..] else {
            panic!("{line:?}: {got:?}")
        };
        assert_eq!(fix.title, title);
        assert_eq!(fix.is_preferred, Some(true));
        let marks = side_diagnostics(
            &text,
            &dir.join("test.polars"),
            Some((&dir.join("test.avl"), &source)),
        );
        assert_eq!(fix.diagnostics.as_ref(), Some(&marks));
        assert_eq!(marks.len(), 1);
        let after = made(&text, fix);
        assert_eq!(after, text.replace(line, fixed));
        assert!(refused(&after, &dir, &model).is_empty(), "{after}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every order of four deflections is put right; the one in order has none.
#[test]
fn any_order_of_deflections_is_sorted() {
    let dir = folder("orders");
    let model = parse_avl(&sample("test.avl")).unwrap();
    let degrees = ["-10", "0", "2.5", "1e1"];
    let line = |order: &[usize]| {
        let parts: Vec<String> = order
            .iter()
            .map(|&k| {
                std::fs::write(dir.join(format!("p{k}.csv")), POLAR).unwrap();
                format!("{} = p{k}.csv", degrees[k])
            })
            .collect();
        format!("flap elevator, {}", parts.join("; "))
    };
    let mut seen = 0;
    for code in 0..256 {
        let order = [code % 4, code / 4 % 4, code / 16 % 4, code / 64];
        if (0..4).any(|k| !order.contains(&k)) {
            continue;
        }
        seen += 1;
        let text = line(&order);
        let got = fixes(&text, &dir, &model, (0, 0));
        if order == [0, 1, 2, 3] {
            assert!(got.is_empty());
        } else {
            assert_eq!(made(&text, &got[0]), line(&[0, 1, 2, 3]), "{order:?}");
        }
    }
    assert_eq!(seen, 24);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn no_fix_without_an_answer() {
    let dir = folder("none");
    let model = parse_avl(&sample("test.avl")).unwrap();
    for line in [
        // Read.
        "Wing, 1, a.csv",
        "# Wnig, 1, a.csv",
        // Nothing near it.
        "Nose, 1, a.csv",
        "flap spoiler, 0 = a.csv",
        // Two deflections alike: one of them is a mistake.
        "flap elevator, 10 = a.csv; 0 = a.csv; 10 = a.csv",
        // Other mistakes.
        "Wing, 3, a.csv",
        "Wing, 1, none.csv",
        "Wing, 1",
        "flap elevator, ten = a.csv",
    ] {
        let got = fixes(line, &dir, &model, (0, 0));
        assert!(got.is_empty(), "{line:?}: {got:?}");
    }
    // Only the lines asked for.
    let text = "Wnig, 1, a.csv\nWnig, 2, a.csv\nWnig, 2, a.csv\n";
    let count = |lines| fixes(text, &dir, &model, lines).len();
    assert_eq!(
        [count((0, 0)), count((1, 2)), count((0, 2)), count((3, 3))],
        [1, 2, 3, 0]
    );
    // And none without the model.
    let uri = path_to_uri(&dir.join("test.polars")).unwrap();
    assert!(side_fixes(text, &uri, &dir, None, (0, 2)).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3851: a surface's name with a comma, where it is nearly right, where it
/// leads, and a control's.
#[test]
fn names_with_a_comma() {
    let dir = folder("commas");
    let comma = parse_avl(&sample("test.avl").replacen("Wing \n", "Wing,1\n", 1)).unwrap();
    assert_eq!(comma.surfaces[0].name, "Wing,1");
    for (line, want) in [
        ("Wing1, 1, a.csv", "Wing,1, 1, a.csv"),
        (" Wnig,1 , 2, a.csv", " Wing,1 , 2, a.csv"),
    ] {
        let got = fixes(line, &dir, &comma, (0, 0));
        assert_eq!(got.len(), 1, "{line}");
        assert_eq!(got[0].title, "Change to `Wing,1`");
        assert_eq!(made(line, &got[0]), want);
        assert!(refused(want, &dir, &comma).is_empty(), "{want}");
    }
    let text = sample("test.avl").replace("elevator", "ele,vator");
    let control = parse_avl(&text).unwrap();
    assert!(control.control_names().contains(&"ele,vator"));
    // T3852: a control's too; the flap line sorts by its deflections as before.
    let line = "flap elevator, 0 = a.csv";
    let got = fixes(line, &dir, &control, (0, 0));
    assert_eq!(got.len(), 1);
    assert_eq!(made(line, &got[0]), "flap ele,vator, 0 = a.csv");
    let line = "flap ele,vator, 10 = a.csv; 0 = a.csv";
    let got = fixes(line, &dir, &control, (0, 0));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(made(line, &got[0]), "flap ele,vator, 0 = a.csv; 10 = a.csv");
    // T3853: a name that another control's starts.
    let text = sample("test.avl").replace("elevator", "rudder,l");
    let control = parse_avl(&text).unwrap();
    assert!(control.control_names().contains(&"rudder"));
    let line = "flap rudder,r, 0 = a.csv";
    let got = fixes(line, &dir, &control, (0, 0));
    assert_eq!(got.len(), 1);
    assert_eq!(made(line, &got[0]), "flap rudder,l, 0 = a.csv");
    let model = sample("test.avl").replacen("Wing \n", "Wing,1\n", 1);
    let got = side_definition(
        "Wing,1, 2, a.csv\n",
        (&dir.join("test.avl"), &model),
        Position::new(0, 5),
    );
    let at = got[0].range.start.line as usize;
    assert_eq!(model.lines().nth(at), Some("Wing,1"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The outline as lines: name, detail, the lines from and to, and the text
/// that the name stands at.
fn shown(text: &str, symbols: &[DocumentSymbol]) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for s in symbols {
        let detail = s.detail.as_deref().unwrap_or("-");
        let (r, at) = (s.range, s.selection_range);
        assert!(r.start <= at.start && at.end <= r.end, "{s:?}");
        let line = lines[at.start.line as usize];
        let word = &line[byte(line, at.start.character)..byte(line, at.end.character)];
        let (from, to) = (r.start.line + 1, r.end.line + 1);
        out.push(format!("{} | {detail} | {from}-{to} | {word}", s.name));
        for child in shown(text, s.children.as_deref().unwrap_or_default()) {
            out.push(format!("  {child}"));
        }
    }
    out
}

#[test]
fn the_outline_of_the_samples_side_files() {
    let model = parse_avl(&sample("test.avl")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    let mut files = 0;
    for entry in std::fs::read_dir(&data).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "polars") {
            continue;
        }
        files += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        let got = shown(&text, &side_symbols(&text, Some(&model)));
        // Line for line what the reader takes.
        let sections = got.iter().filter(|l| l.starts_with("  Section "));
        let lines = text.lines().map(str::trim);
        let lines = lines.filter(|l| !l.is_empty() && !l.starts_with('#'));
        assert_eq!(sections.count(), lines.count(), "{}", path.display());
    }
    assert_eq!(files, 4);
    let text = std::fs::read_to_string(data.join("test.polars")).unwrap();
    assert_eq!(
        shown(&text, &side_symbols(&text, Some(&model))),
        [
            "Wing | - | 2-3 | Wing",
            "  Section 1 | root.csv | 2-2 | 1",
            "  Section 2 | tip.csv | 3-3 | 2",
            "H-stab | - | 4-5 | H-stab",
            "  Section 1 | root.csv | 4-4 | 1",
            "  Section 2 | root.csv | 5-5 | 2",
        ]
    );
}

#[test]
fn the_outline_of_every_kind_of_line() {
    let model = parse_avl(&sample("test.avl")).unwrap();
    let text = "\u{1d11e}, 1, a.csv\r\n\r\n# H-stab, 1, a.csv\r\n \u{1d11e} , 2 , a.csv ; b.pol\r\n\
                Wing, 1, a.csv\r\n\u{1d11e}, 3\r\nflap elevator, -5=a.csv; 0 = b.csv\r\nswept\r\n\
                Wing\r\nWing,\r\nflap aileron\r\n, 1, a.csv\r\nflap, 1, a.csv\r\nflap";
    let want = [
        "\u{1d11e} | - | 1-4 | \u{1d11e}",
        "  Section 1 | a.csv | 1-1 | 1",
        "  Section 2 | a.csv; b.pol | 4-4 | 2",
        "Wing | - | 5-5 | Wing",
        "  Section 1 | a.csv | 5-5 | 1",
        "\u{1d11e} | - | 6-6 | \u{1d11e}",
        "  Section 3 | - | 6-6 | 3",
        "elevator | flap table at -5, 0 deg | 7-7 | elevator",
        "swept | simple sweep theory | 8-8 | swept",
        "Wing | - | 9-9 | Wing",
        "aileron | flap table | 11-11 | aileron",
    ];
    let symbols = side_symbols(text, Some(&model));
    assert_eq!(shown(text, &symbols), want);
    // Without the model too.
    assert_eq!(side_symbols(text, None), symbols);
    let kinds: Vec<SymbolKind> = symbols.iter().map(|s| s.kind).collect();
    assert_eq!(kinds[3..5], [SymbolKind::EVENT, SymbolKind::CONSTANT]);
    // A surface called "flap" is one.
    let named = parse_avl(&sample("test.avl").replacen("Wing \n", "flap\n", 1)).unwrap();
    assert_eq!(named.surfaces[0].name, "flap");
    let text = "flap, 1, a.csv\n";
    assert_eq!(
        shown(text, &side_symbols(text, Some(&named))),
        ["flap | - | 1-1 | flap", "  Section 1 | a.csv | 1-1 | 1"]
    );
    assert!(side_symbols("", None).is_empty());
}

/// Where each name of `text` (its columns `from..to` of line 0) leads.
fn places(text: &str, model: &str) -> Vec<Option<Vec<Location>>> {
    let path = Path::new("/w/test.avl");
    let units = text.encode_utf16().count() as u32;
    (0..=units)
        .map(|c| {
            let found = side_definition(text, (path, model), Position::new(0, c));
            (!found.is_empty()).then_some(found)
        })
        .collect()
}

#[test]
fn a_name_leads_to_its_place_in_the_model() {
    for name in ["test.avl", "vanilla.avl", "b737.avl", "supra.avl"] {
        let source = sample(name);
        let model = parse_avl(&source).unwrap();
        let lines: Vec<&str> = source.lines().collect();
        let mut names = 0;
        for (k, s) in model.surfaces.iter().enumerate() {
            let first = model.surfaces.iter().position(|o| o.name == s.name);
            if s.name.contains(',') || first != Some(k) {
                continue;
            }
            for (n, section) in s.sections.iter().enumerate() {
                names += 1;
                let text = format!(" {}, {} , a.csv", s.name, n + 1);
                let got = places(&text, &source);
                let width = s.name.encode_utf16().count();
                let digits = (n + 1).to_string().len();
                for (column, place) in got.iter().enumerate() {
                    let line = if (1..=width).contains(&column) {
                        // The name is between the keyword and the numbers.
                        let line = place.as_ref().unwrap()[0].range.start.line as usize;
                        let before = lines[..line].iter().rev();
                        let mut before = before.filter(|l| !l.starts_with(['#', '!']));
                        let keyword = before.next().unwrap().to_ascii_uppercase();
                        assert!(keyword.starts_with("SURF"), "{keyword}");
                        assert!(line < s.line - 1);
                        assert_eq!(lines[line].trim(), s.name);
                        line
                    } else if (width + 3..width + 3 + digits).contains(&column) {
                        let numbers = lines[section.line - 1].split_whitespace();
                        let read: Vec<f64> = numbers.take(4).map(|x| x.parse().unwrap()).collect();
                        assert_eq!(read[..3], section.xle);
                        assert_eq!(read[3], section.chord);
                        section.line - 1
                    } else {
                        assert_eq!(place, &None, "{text:?} at {column}");
                        continue;
                    };
                    let range = place.as_ref().unwrap()[0].range;
                    let blanks = lines[line].len() - lines[line].trim_start().len();
                    let (start, end) = (blanks as u32, lines[line].trim_end().len() as u32);
                    assert_eq!(range.start, Position::new(line as u32, start));
                    assert_eq!(range.end, Position::new(line as u32, end));
                }
            }
        }
        assert!(names >= 2, "{name}");
        for control in model.control_names() {
            let text = format!("flap {control}, 0 = a.csv");
            let got = places(&text, &source);
            let found = got[5].as_ref().unwrap();
            // A line for each section that has it.
            let sections = model.surfaces.iter().flat_map(|s| &s.sections);
            let having = sections.flat_map(|s| &s.controls);
            assert_eq!(found.len(), having.filter(|c| c.name == control).count());
            for place in found {
                let line = lines[place.range.start.line as usize];
                assert_eq!(line.split_whitespace().next(), Some(control));
            }
            assert!((5..5 + control.len()).all(|c| got[c] == got[5]));
            assert!((0..5).all(|c| got[c].is_none()));
            assert!(got[5 + control.len()..].iter().all(Option::is_none));
        }
    }
    let source = sample("test.avl");
    for text in [
        "Nose, 1, a.csv",
        "flap spoiler, 0 = a.csv",
        "# Wing, 1, a.csv",
        "swept",
        "",
    ] {
        assert!(places(text, &source).iter().all(Option::is_none), "{text}");
    }
    // The surface alone is there.
    for text in ["Wing, 0, a.csv", "Wing, 3, a.csv", "Wing, x", "Wing"] {
        let got = places(text, &source);
        assert!(got[..4].iter().all(Option::is_some), "{text}");
        assert!(got[4..].iter().all(Option::is_none), "{text}");
    }
    assert!(places("Wing, 1, a.csv", "test").iter().all(Option::is_none));
}

/// Through the server: with the model as its own editor has it.
#[test]
fn the_server_answers_with_the_models_editor() {
    let dir = folder("server");
    let (side, avl) = (dir.join("test.polars"), dir.join("test.avl"));
    let mut server = Server::new();
    let open = |server: &mut Server, path: &Path, language: &str, text: &str| {
        let document = json!({"uri": path_to_uri(path).unwrap(), "languageId": language, "version": 1, "text": text});
        let params = json!({"textDocument": document});
        server.handle_notification(Notification::new("textDocument/didOpen".into(), params));
    };
    open(&mut server, &side, "avl-polars", "Wnig, 1, a.csv\n");
    let ask = |server: &mut Server, method: &str, more: Value| -> Value {
        let mut params = json!({"textDocument": {"uri": path_to_uri(&side).unwrap()}});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        let request = Request::new(1.into(), format!("textDocument/{method}"), params);
        server.handle_request(request).response_result.unwrap()
    };
    let at = json!({"position": {"line": 0, "character": 1}});
    let range = json!({"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}}, "context": {"diagnostics": []}});
    let fixes = ask(&mut server, "codeAction", range.clone());
    assert_eq!(fixes[0]["title"], "Change to `Wing`");
    assert_eq!(fixes.as_array().unwrap().len(), 1);
    assert_eq!(ask(&mut server, "definition", at.clone()), Value::Null);
    let outline = ask(&mut server, "documentSymbol", json!({}));
    assert_eq!(outline[0]["name"], "Wnig");
    assert_eq!(outline[0]["children"][0]["name"], "Section 1");
    // The model's surface takes the name, not saved, two lines further down.
    let text = std::fs::read_to_string(&avl).unwrap();
    let renamed = format!("\n\n{}", text.replacen("Wing ", "Wnig ", 1));
    let line = text.lines().position(|l| l.trim() == "Wing").unwrap();
    open(&mut server, &avl, "avl", &renamed);
    assert_eq!(ask(&mut server, "codeAction", range), json!([]));
    let place = ask(&mut server, "definition", at);
    assert_eq!(place[0]["range"]["start"]["line"], json!(line + 2));
    let uri = serde_json::to_value(path_to_uri(&avl).unwrap()).unwrap();
    assert_eq!(place[0]["uri"], uri);
    std::fs::remove_dir_all(&dir).unwrap();
}
