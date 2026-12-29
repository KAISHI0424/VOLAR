//! T505: the `volar/model` JSON for the extension's model tree.

use std::path::{Path, PathBuf};

use lsp_server::{Notification, Request, RequestId};
use lsp_types::notification::{DidOpenTextDocument, Notification as _};
use lsp_types::{DidOpenTextDocumentParams, TextDocumentItem};
use serde_json::{Value, json};
use volar_lsp::Server;
use volar_lsp::model::avl_model;
use volar_testdata::{runs_dir, workspace_root};

fn read(path: &Path) -> String {
    volar_io::text::decode(&std::fs::read(path).unwrap())
        .text
        .into_owned()
}

fn avl_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            avl_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "avl") {
            out.push(p);
        }
    }
}

/// Snapshots in `tests/model/` (vanilla checked by hand against the file).
/// Set `VOLAR_UPDATE_SNAPSHOTS=1` to rewrite them.
#[test]
fn sample_models_exact() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/model");
    for name in ["vanilla.avl", "bd.avl", "testdes.avl"] {
        let path = runs_dir().join(name);
        let got =
            serde_json::to_string_pretty(&avl_model(&read(&path), Some(&path))).unwrap() + "\n";
        let snap = dir.join(format!("{name}.json"));
        if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
            std::fs::write(&snap, &got).unwrap();
        }
        let want = std::fs::read_to_string(&snap)
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(got, want, "{name}");
    }
}

/// For every sample, the model's counts are AVL's load summary, and every
/// control and design use of the parser is in the tree once.
#[test]
fn every_sample_model_agrees_with_the_load_summary() {
    let mut files = Vec::new();
    avl_files(&runs_dir(), &mut files);
    assert_eq!(files.len(), 55);
    for path in &files {
        let what = path.display().to_string();
        let m = avl_model(&read(path), Some(path));
        let f = volar_geom::input::load_avl_bytes(
            &std::fs::read(path).unwrap(),
            path.parent().unwrap(),
        )
        .unwrap();
        let s = volar_geom::input::LoadSummary::of(&f).unwrap();
        assert_eq!(m["schema"], json!(1), "{what}");
        assert_eq!(m["status"], json!("loaded"), "{what}");
        assert_eq!(m["error"], Value::Null, "{what}");
        assert_eq!(m["warnings"], json!(f.warnings.len()), "{what}");
        assert_eq!(
            m["summary"],
            json!({"bodies": s.bodies, "surfaces": s.surfaces, "strips": s.strips,
                   "vortices": s.vortices, "controls": s.controls, "designs": s.designs}),
            "{what}"
        );
        assert_eq!(m["header"]["title"], json!(f.header.title), "{what}");
        assert_eq!(m["header"]["mach"], json!(f.header.mach), "{what}");
        assert_eq!(m["header"]["sref"], json!(f.header.sref), "{what}");
        assert_eq!(m["header"]["xyzRef"], json!(f.header.xyz_ref), "{what}");
        let surfaces = m["surfaces"].as_array().unwrap();
        assert_eq!(surfaces.len(), f.surfaces.len(), "{what}");
        // AVL's own variable counts (capped at its limits, which no sample reaches).
        assert_eq!(
            m["controls"].as_array().unwrap().len(),
            s.controls,
            "{what}"
        );
        assert_eq!(m["designs"].as_array().unwrap().len(), s.designs, "{what}");
        let uses = |key: &str| -> usize {
            m[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| g["uses"].as_array().unwrap().len())
                .sum()
        };
        let parsed_controls: usize = f
            .surfaces
            .iter()
            .flat_map(|s| &s.sections)
            .map(|s| s.controls.len())
            .sum();
        let parsed_designs: usize = f
            .surfaces
            .iter()
            .flat_map(|s| &s.sections)
            .map(|s| s.designs.len())
            .sum();
        assert_eq!(uses("controls"), parsed_controls, "{what}");
        assert_eq!(uses("designs"), parsed_designs, "{what}");
        // Each section lists its own uses, and every line is inside its surface.
        for surf in surfaces {
            let (l0, l1) = (
                surf["line"].as_u64().unwrap(),
                surf["endLine"].as_u64().unwrap(),
            );
            for sec in surf["sections"].as_array().unwrap() {
                let l = sec["line"].as_u64().unwrap();
                assert!(l0 < l && l <= l1, "{what}");
            }
        }
    }
}

/// Scenario files: the status and the error are those of the library load.
#[test]
fn every_scenario_model_reports_the_load_result() {
    let mut files = Vec::new();
    avl_files(&workspace_root().join("tests/data/avl-quirks"), &mut files);
    let (mut ok, mut bad) = (0, 0);
    for path in &files {
        let what = path.display().to_string();
        let m = avl_model(&read(path), Some(path));
        match volar_geom::input::load_avl_bytes(
            &std::fs::read(path).unwrap(),
            path.parent().unwrap(),
        ) {
            Ok(f) => {
                assert_eq!(m["status"], json!("loaded"), "{what}");
                assert_eq!(m["warnings"], json!(f.warnings.len()), "{what}");
                ok += 1;
            }
            Err(e) => {
                assert_eq!(m["status"], json!("error"), "{what}");
                assert_eq!(
                    m["error"],
                    json!({"line": e.line.saturating_sub(1), "column": e.column, "message": e.message}),
                    "{what}"
                );
                assert_eq!(m["header"], Value::Null, "{what}");
                assert_eq!(m["summary"], Value::Null, "{what}");
                bad += 1;
            }
        }
    }
    assert!(ok > 0 && bad > 0);
}

#[test]
fn broken_file_still_lists_its_surfaces_grouped_by_name() {
    let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1 x\nSECTION\n0 0 0 1 0\n\
               CONTROL\nflap 1 0.7 0 0 0 1\nSECTION\n0 1 0 1 0\nCONTROL\nflap 1 0.7 0 0 0 1\n";
    let m = avl_model(src, None);
    assert_eq!(m["status"], json!("error"));
    assert_eq!(m["surfaces"][0]["name"], json!("Wing"));
    assert_eq!(
        m["controls"],
        json!([{"name": "flap", "uses": [
            {"surface": "Wing", "section": 1, "line": 10},
            {"surface": "Wing", "section": 2, "line": 14}
        ]}])
    );
}

#[test]
fn request_answers_open_documents_only() {
    let mut s = Server::new();
    let uri = "file:///nowhere/w.avl";
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.parse().unwrap(),
                language_id: "avl".into(),
                version: 1,
                text: "T\n0\n0 0 0\n1 1 1\n0 0 0\n".into(),
            },
        },
    ));
    let ask = |s: &mut Server, params: Value| {
        s.handle_request(Request::new(
            RequestId::from(1),
            "volar/model".into(),
            params,
        ))
    };
    let r = ask(&mut s, json!({"textDocument": {"uri": uri}}))
        .response_result
        .unwrap();
    assert_eq!(
        r,
        avl_model(
            "T\n0\n0 0 0\n1 1 1\n0 0 0\n",
            Some(Path::new("/nowhere/w.avl"))
        )
    );
    assert_eq!(r["status"], json!("loaded"));
    assert_eq!(
        ask(
            &mut s,
            json!({"textDocument": {"uri": "file:///other.avl"}})
        )
        .response_result
        .unwrap(),
        Value::Null
    );
    let e = ask(&mut s, json!({"uri": 3})).response_result.unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (-32602, "bad volar/model parameters")
    );
}

/// T2584: every sample's sections have the airfoil `volar check --airfoils`
/// lists (null for a flat one); a file with an error has none.
#[test]
fn sections_name_their_airfoil() {
    let airfoils = |m: &serde_json::Value| -> Vec<Option<String>> {
        let list = |v: &serde_json::Value, k: &str| v[k].as_array().unwrap().clone();
        list(m, "surfaces")
            .iter()
            .flat_map(|s| list(s, "sections"))
            .map(|s| s["airfoil"].as_str().map(str::to_string))
            .collect()
    };
    let mut files = Vec::new();
    avl_files(&runs_dir(), &mut files);
    let mut named = 0;
    for path in &files {
        let dir = path.parent().unwrap();
        let bytes = std::fs::read(path).unwrap();
        let f = volar_geom::input::load_avl_bytes(&bytes, dir).unwrap();
        let want: Vec<Option<String>> = f
            .surfaces
            .iter()
            .flat_map(|s| &s.sections)
            .map(|s| {
                s.airfoil.as_ref()?;
                let shape = volar_geom::section::solid_shape(s, dir).unwrap();
                Some(volar_geom::section::airfoil_words(s, &shape))
            })
            .collect();
        named += want.iter().flatten().count();
        assert_eq!(
            airfoils(&avl_model(&read(path), Some(path))),
            want,
            "{}",
            path.display()
        );
    }
    assert!(named > 100, "{named}");
    let path = runs_dir().join("asondnaca.avl");
    let text = read(&path);
    let naca =
        "NACA 2412: thickness 12.00 % at 30 % of the chord, camber 2.00 % at 40 % of the chord";
    assert_eq!(
        airfoils(&avl_model(&text, Some(&path)))[3].as_deref(),
        Some(naca)
    );
    let broken = format!("{text}\nSURFACE\nX\nnot a number\n");
    let m = avl_model(&broken, Some(&path));
    assert_eq!(m["status"], "error");
    assert!(airfoils(&m).iter().all(Option::is_none));
}

/// T2971: a surface has sections without a thickness exactly where the STL
/// solids leave it out for that, in every sample; a section with an airfoil
/// of no thickness (a camber line) counts, and a file with an error has none.
#[test]
fn surfaces_without_thickness_are_those_the_stl_leaves_out() {
    use volar_geom::solids::{SolidKind, case_solids};
    let flat = |m: &Value| -> Vec<Vec<u64>> {
        let numbers = |s: &Value| -> Vec<u64> {
            let list = s["noThickness"].as_array().unwrap();
            list.iter().map(|k| k.as_u64().unwrap()).collect()
        };
        let surfaces = m["surfaces"].as_array().unwrap();
        surfaces.iter().map(numbers).collect()
    };
    let mut files = Vec::new();
    avl_files(&runs_dir(), &mut files);
    let (mut out, mut stays) = (0, 0);
    for path in &files {
        let what = path.display();
        let dir = path.parent().unwrap();
        let bytes = std::fs::read(path).unwrap();
        let f = volar_geom::input::load_avl_bytes(&bytes, dir).unwrap();
        let got = flat(&avl_model(&read(path), Some(path)));
        assert_eq!(got.len(), f.surfaces.len(), "{what}");
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let solids = case_solids(&f, dir, latin1, 24).unwrap();
        for (i, sections) in got.iter().enumerate() {
            let skipped = solids.skipped.iter().find(|s| {
                s.kind == SolidKind::Surface { index: i } && s.reason.contains(" no thickness")
            });
            assert_eq!(!sections.is_empty(), skipped.is_some(), "{what} {i}");
            out += usize::from(skipped.is_some());
            stays += usize::from(skipped.is_none());
            // A section without an airfoil has none.
            for (k, sec) in f.surfaces[i].sections.iter().enumerate() {
                let listed = sections.contains(&(k as u64 + 1));
                assert!(listed || sec.airfoil.is_some(), "{what} {i} {k}");
            }
        }
    }
    assert_eq!((out, stays), (92, 29));
    // One section of the wing made flat; the other with a camber line only.
    let path = runs_dir().join("vanilla.avl");
    let text = read(&path);
    assert_eq!(
        flat(&avl_model(&text, Some(&path))),
        [vec![], vec![1, 2], vec![1, 2]]
    );
    let first = text
        .replacen("AFILE", "#", 1)
        .replacen("sd7037.dat", "#", 1);
    assert_eq!(flat(&avl_model(&first, Some(&path)))[0], [1]);
    let line = text
        .replacen("AFILE", "NACA", 1)
        .replacen("sd7037.dat", "2400", 1);
    assert_eq!(flat(&avl_model(&line, Some(&path)))[0], [1]);
    let broken = format!("{text}\nSURFACE\nX\nnot a number\n");
    let m = avl_model(&broken, Some(&path));
    assert_eq!(m["status"], "error");
    assert!(flat(&m).iter().all(Vec::is_empty));
}
