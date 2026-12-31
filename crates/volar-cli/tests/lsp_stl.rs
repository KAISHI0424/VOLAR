//! T2970: the language server's `volar/stlFacts` with this crate's `volar`
//! program: for every sample, with and without a thickness for its flat
//! surfaces, the answer has the `skipped` and `overlaps` lists of `volar stl
//! --info --json` and the thinnest of its solids' sections (T2982), or is null where no mesh can be written. No file appears
//! beside the model, and the temporary mesh is gone.

use std::path::Path;

use lsp_server::{ErrorCode, Request, RequestId};
use serde_json::{Value, json};
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_lsp::run::StateFile;
use volar_lsp::stl::METHOD;
use volar_testdata::runs_dir;

fn volar(args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(runs_dir())
        .args(args)
        .output()
        .unwrap()
}

fn ask(cli: Option<&str>, params: Value) -> Result<Value, i32> {
    let mut s = Server::new();
    s.set_cli(cli.map(Into::into));
    s.handle_request(Request::new(RequestId::from(1), METHOD.to_string(), params))
        .response_result
        .map_err(|e| e.code)
}

fn uri(path: &Path) -> Value {
    json!({ "uri": path_to_uri(path).unwrap().as_str() })
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// This process's temporary files of the server, named as a new one is but for its number.
fn left_over() -> Vec<String> {
    let new = StateFile::new(&json!({})).unwrap();
    let name = new.path().file_name().unwrap().to_string_lossy();
    let mine = name[..=name.rfind('_').unwrap()].to_string();
    assert!(files(&std::env::temp_dir()).contains(&name.into_owned()));
    drop(new);
    let mut all = files(&std::env::temp_dir());
    all.retain(|n| n.starts_with(&mine));
    all
}

#[test]
fn the_facts_are_the_programs() {
    let cli = Some(env!("CARGO_BIN_EXE_volar"));
    let before = files(&runs_dir());
    let tmp = std::env::temp_dir().join(format!("volar-lsp-stl-{}.stl", volar_testdata::test_id()));
    let out = tmp.display().to_string();
    let (mut meshes, mut none, mut skipped, mut overlaps, mut wings) = (0, 0, 0, 0, 0);
    for name in before.iter().filter(|n| n.ends_with(".avl")) {
        for flat in [0.0, 0.12] {
            let mut args = vec!["stl", name, "--info", "--json", "-o", &out];
            if flat > 0.0 {
                args.extend(["--flat-thickness", "0.12"]);
            }
            let printed = volar(&args);
            let doc = uri(&runs_dir().join(name));
            let got = ask(cli, json!({ "textDocument": doc, "flatThickness": flat })).unwrap();
            if !printed.status.success() {
                none += 1;
                assert_eq!(got, Value::Null, "{name} {flat}");
                continue;
            }
            let v: Value = serde_json::from_slice(&printed.stdout).unwrap();
            let mut thinnest = Value::Null;
            for s in v["solids"].as_array().unwrap() {
                let t = &s["thinnest"]["thickness"];
                if t.is_number()
                    && (thinnest.is_null() || t.as_f64() < thinnest["thickness"].as_f64())
                {
                    let section = &s["thinnest"]["section"];
                    thinnest = json!({ "name": s["name"], "section": section, "thickness": t });
                }
            }
            wings += usize::from(!thinnest.is_null());
            let want = json!({
                "skipped": v["skipped"], "overlaps": v["overlaps"], "thinnest": thinnest
            });
            assert_eq!(got, want, "{name} {flat}");
            if flat == 0.0 {
                // Without the key: flat surfaces are left out.
                assert_eq!(ask(cli, json!({ "textDocument": doc })), Ok(want));
            }
            meshes += 1;
            skipped += v["skipped"].as_array().unwrap().len();
            overlaps += v["overlaps"].as_array().unwrap().len();
        }
    }
    assert_eq!(
        (meshes, none, skipped, overlaps, wings),
        (79, 31, 48, 27, 76)
    );
    let doc = uri(&runs_dir().join("plane.avl"));
    let plane = ask(cli, json!({ "textDocument": doc, "flatThickness": 0.12 }));
    let plane = plane.unwrap();
    assert_eq!(plane["skipped"], json!([]));
    assert_eq!(plane["overlaps"], json!([["STAB", "FIN"]]));
    // The tail's tip: a chord of 0.3 with 12 %.
    let thin = &plane["thinnest"];
    assert_eq!(
        (&thin["name"], &thin["section"]),
        (&json!("STAB"), &json!(2))
    );
    assert!((thin["thickness"].as_f64().unwrap() - 0.036).abs() < 1e-15);
    assert_eq!(files(&runs_dir()), before);
    assert_eq!(left_over(), Vec::<String>::new());
    std::fs::remove_file(&tmp).unwrap();
}

#[test]
fn no_program_no_file_and_bad_parameters() {
    let avl = runs_dir().join("bd.avl");
    let cli = Some(env!("CARGO_BIN_EXE_volar"));
    let missing = uri(&runs_dir().join("none.avl"));
    assert_eq!(
        ask(cli, json!({ "textDocument": missing })),
        Ok(Value::Null)
    );
    for program in [None, Some("no-such-volar-program")] {
        assert_eq!(
            ask(program, json!({ "textDocument": uri(&avl) })),
            Ok(Value::Null)
        );
    }
    let refused = Err(ErrorCode::InvalidParams as i32);
    for bad in [
        json!({}),
        json!({ "textDocument": 1 }),
        json!({ "textDocument": uri(&avl), "flatThickness": "0.12" }),
    ] {
        assert_eq!(ask(cli, bad.clone()), refused, "{bad}");
    }
}
