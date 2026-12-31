//! T627: `volar runcases --json`.
//!
//! - On all 16 samples and the run-bytes scenarios AVL reads, every value
//!   reads back bit for bit as the library's tables hold it (`CONVAL`,
//!   `PARVAL`), the titles and case count are the library's, and every
//!   name and unit is the text output's (AVL's own `RUNSAV` layout), field
//!   for field; the warnings are the library's.
//! - Values JSON can't hold come out as "NaN", "Infinity", "-Infinity".
//! - Errors are one JSON object on stdout (exit 1, nothing on stderr), with
//!   the `.run` line where there is one.
//!
//! The object's shape is checked against `docs/schema/runcases.schema.json`
//! in `json_schema.rs`.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_io::case::{RunFile, load};
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A JSON number, or one of the strings for a non-finite value.
fn f(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(s) => match s.as_str() {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => panic!("{s}"),
        },
        _ => panic!("{v}"),
    }
}

fn run_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter_map(|n| n.strip_suffix(".run").map(str::to_string))
        .filter(|n| dir.join(format!("{n}.avl")).is_file())
        .collect();
    names.sort();
    names
}

/// Checks `name`'s JSON against the library and the text output; returns
/// the number of cases.
fn check_one(dir: &Path, name: &str) -> usize {
    let run = format!("{name}.run");
    let out = volar(dir, &["runcases", "--json", &run]);
    assert_eq!(out.status.code(), Some(0), "{name}");
    assert!(out.stderr.is_empty(), "{name}");
    let v = json(&out);
    let case = load(&dir.join(format!("{name}.avl"))).unwrap();
    let RunFile::Read { tables, report } = case.run else {
        panic!("{name}")
    };
    // The same bytes read over a mark in every parameter: what is still the
    // mark, no line gives.
    const MARK: f64 = -98765.4375;
    let avl = std::fs::read(dir.join(format!("{name}.avl"))).unwrap();
    let file = volar_geom::input::load_avl_bytes(&avl, dir).unwrap();
    let controls = file.control_name_bytes();
    let mut marked = volar_io::run::read::RunTables::zeroed(controls.len());
    marked.parval.iter_mut().for_each(|p| p.fill(MARK));
    let bytes = std::fs::read(dir.join(&run)).unwrap();
    let names = volar_io::run::names::RunNames::new(&controls);
    volar_io::run::read::read_run_bytes(&bytes, &names, &mut marked);
    assert_eq!(v["status"], "read");
    assert_eq!(v["file"], run.as_str());
    assert_eq!(v["avl"], format!("{name}.avl").as_str());
    assert_eq!(v["latin1"], report.latin1);
    let all: Vec<(u64, String)> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            (
                w["line"].as_u64().unwrap(),
                w["message"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let want: Vec<(u64, String)> = report
        .warnings
        .iter()
        .map(|w| (w.line as u64, w.message()))
        .collect();
    // T3571: and, where a case lacks a constraint or has one twice, VOLAR's
    // own on its header: as many as the tables have such cases.
    let (trims, warnings): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|(_, m)| m.starts_with("run case ") && m.contains(" can't be trimmed: "));
    assert_eq!(warnings, want, "{name}");
    let ill = tables.icon[..tables.nrun].iter().filter(|icon| {
        icon.contains(&0) || !volar_geom::input::shared_constraints(icon).is_empty()
    });
    assert_eq!(trims.len(), ill.count(), "{name}");

    // The text output, split into cases of lines; fields are byte columns
    // (RUNSAV writes fixed-width byte fields).
    let text_out = volar(dir, &["runcases", &run]).stdout;
    let lines_all: Vec<&[u8]> = text_out.split(|&b| b == b'\n').collect();
    let mut blocks: Vec<Vec<&[u8]>> = Vec::new();
    for l in lines_all {
        if l == b" ---------------------------------------------" {
            blocks.push(Vec::new());
        } else if let Some(b) = blocks.last_mut() {
            b.push(l);
        }
    }
    let field = |l: &[u8], a: usize, b: usize| -> String {
        let s = &l[a.min(l.len())..b.min(l.len())];
        let end = s.iter().rposition(|&c| c != b' ').map_or(0, |e| e + 1);
        let start = s[..end].iter().position(|&c| c != b' ').unwrap_or(end);
        volar_io::run::lines::text_of(&s[start..end], report.latin1)
    };
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), tables.nrun, "{name}");
    assert_eq!(blocks.len(), tables.nrun, "{name}");
    for (ir, (c, block)) in cases.iter().zip(&blocks).enumerate() {
        assert_eq!(c["number"], ir + 1);
        match &tables.titles[ir] {
            Some(t) => assert_eq!(c["title"], t.as_str(), "{name}"),
            None => assert!(c["title"].is_null(), "{name}"),
        }
        let is_var = |l: &&&[u8]| l.windows(5).any(|w| w == b" ->  ");
        let var_lines: Vec<&[u8]> = block
            .iter()
            .filter(|l| l.len() > 18 && &l[13..18] == b" ->  ")
            .copied()
            .collect();
        let par_lines: Vec<&[u8]> = block
            .iter()
            .filter(|l| !is_var(l) && l.len() > 11 && l[11] == b'=')
            .copied()
            .collect();
        let vars = c["variables"].as_array().unwrap();
        assert_eq!(vars.len(), tables.icon[ir].len(), "{name}");
        assert_eq!(var_lines.len(), vars.len(), "{name}");
        for ((jv, &ic), &line) in vars.iter().zip(&tables.icon[ir]).zip(&var_lines) {
            let shown = String::from_utf8_lossy(line);
            assert_eq!(
                jv["variable"],
                field(line, 1, 13).as_str(),
                "{name}: {shown}"
            );
            if ic == 0 {
                assert!(
                    jv["constraint"].is_null() && jv["value"].is_null(),
                    "{name}"
                );
            } else {
                assert_eq!(
                    jv["constraint"],
                    field(line, 18, 30).as_str(),
                    "{name}: {shown}"
                );
                let want = tables.conval[ir][ic - 1];
                assert_eq!(f(&jv["value"]).to_bits(), want.to_bits(), "{name}: {shown}");
            }
        }
        let pars = c["parameters"].as_array().unwrap();
        assert_eq!(pars.len(), volar_io::run::tables::IPTOT);
        assert_eq!(par_lines.len(), pars.len(), "{name}");
        for ((jp, &want), &line) in pars.iter().zip(&tables.parval[ir]).zip(&par_lines) {
            let shown = String::from_utf8_lossy(line);
            assert_eq!(f(&jp["value"]).to_bits(), want.to_bits(), "{name}: {shown}");
            assert_eq!(jp["name"], field(line, 1, 11).as_str(), "{name}: {shown}");
            assert_eq!(jp["unit"], field(line, 27, 59).as_str(), "{name}: {shown}");
        }
        // T3839: `given` where reading the file changes what stood there.
        for (jp, now) in pars.iter().zip(&marked.parval[ir]) {
            let given = now.to_bits() != MARK.to_bits();
            assert_eq!(jp["given"], given, "{name}: {jp}");
            assert!(given || f(&jp["value"]) == 0.0, "{name}: {jp}");
        }
    }
    tables.nrun
}

#[test]
fn samples_and_scenarios() {
    let mut cases = 0;
    let runs = runs_dir();
    let names = run_names(&runs);
    assert_eq!(names.len(), 16);
    for name in &names {
        cases += check_one(&runs, name);
    }
    let bytes = workspace_root().join("tests/data/run-bytes");
    let mut scenarios = 0;
    for name in run_names(&bytes) {
        if name.starts_with("r07") {
            continue;
        }
        cases += check_one(&bytes, &name);
        scenarios += 1;
    }
    assert_eq!(scenarios, 11);
    assert!(cases > 60, "{cases}");
}

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("volar-rcjson-{}-{tag}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn non_finite_values() {
    let dir = scratch("nan");
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    std::fs::write(
        dir.join("vanilla.run"),
        "\n ---------------------------------------------\n Run case  1:  odd\n\n\
         alpha -> alpha = NaN\n beta -> beta = Inf\n\n Mach = -Infinity\n velocity = 1e-310\n CL = -0\n",
    )
    .unwrap();
    let out = volar(&dir, &["runcases", "--json", "vanilla.run"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let v = json(&out);
    let c = &v["cases"][0];
    assert_eq!(c["title"], "odd");
    assert_eq!(c["variables"][0]["value"], "NaN");
    assert_eq!(c["variables"][1]["value"], "Infinity");
    let p = |n: &str| {
        c["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == n)
            .unwrap()["value"]
            .clone()
    };
    assert_eq!(p("Mach"), "-Infinity");
    assert_eq!(f(&p("velocity")).to_bits(), 1e-310f64.to_bits());
    assert_eq!(f(&p("CL")).to_bits(), (-0.0f64).to_bits());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn errors_are_json() {
    let dir = scratch("err");
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let os = std::fs::read(dir.join("vanilla.run"))
        .unwrap_err()
        .to_string();
    let cases: Vec<(&str, Option<&str>, Value)> = vec![
        (
            "vanilla.run",
            None,
            serde_json::json!({"error": {"line": null, "message": format!("can't read vanilla.run: {os}")}, "file": "vanilla.run", "status": "error"}),
        ),
        (
            "vanilla.run",
            Some(
                "\n ---------------------------------------------\n Run case  1:  cruise\n\n alpha        ->  alpha       =\n",
            ),
            serde_json::json!({"error": {"line": 5, "message": "a blank value or run-case index; AVL 3.52 stops with \"Fortran runtime error: End of file\""}, "file": "vanilla.run", "status": "error"}),
        ),
        (
            "vanilla.run",
            Some(
                "\n ---------------------------------------------\n Run case  1:  cruise\n\n alpha        ->  alpha       = x1\n",
            ),
            serde_json::json!({"error": {"line": 5, "message": "not a number: alpha        ->  alpha       = x1; AVL 3.52 reads no run cases from the file and uses its default ones"}, "file": "vanilla.run", "status": "error"}),
        ),
    ];
    for (run, body, want) in cases {
        if let Some(b) = body {
            std::fs::write(dir.join(run), b).unwrap();
        }
        let out = volar(&dir, &["runcases", "--json", run]);
        assert_eq!(out.status.code(), Some(1), "{want}");
        assert!(out.stderr.is_empty());
        assert_eq!(json(&out), want);
        // The text form says the same.
        let text = volar(&dir, &["runcases", run]);
        assert_eq!(text.status.code(), Some(1));
        let msg = want["error"]["message"].as_str().unwrap();
        assert!(String::from_utf8_lossy(&text.stderr).contains(msg), "{msg}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The page's error example is the program's output (the OS message is
/// the one of this system), and its shortened example starts and ends as
/// b737's output does.
#[test]
fn page_examples() {
    let page = volar_testdata::doc_text("docs/cli-json.md");
    let section = &page[page.find("## `volar runcases --json").unwrap()..];
    let os = std::fs::read(runs_dir().join("missing.avl"))
        .unwrap_err()
        .to_string();
    let example = section
        .split("```json\n")
        .nth(1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap()
        .replace("No such file or directory (os error 2)", &os);
    let out = volar(&runs_dir(), &["runcases", "--json", "missing.run"]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), example + "\n");
    let short = section
        .split("```text\n")
        .nth(1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap();
    let out =
        String::from_utf8(volar(&runs_dir(), &["runcases", "--json", "b737.run"]).stdout).unwrap();
    let mut rest = out.trim_end();
    for part in short.split("...") {
        let at = rest.find(part).unwrap_or_else(|| panic!("{part}"));
        rest = &rest[at + part.len()..];
    }
    assert!(rest.is_empty(), "{rest}");
    assert!(out.starts_with(short.split("...").next().unwrap()));
}
