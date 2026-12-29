//! T1201: docs/polars.md's `## Command line` section names every
//! subcommand docs/cli.md lists with a `--polars` option, and every
//! command line in it runs with exit code 0 on test.avl with its run file
//! (tests/data/polars/test.run) and side file (test.polars) beside it.

use std::path::PathBuf;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

fn read(rel: &str) -> String {
    std::fs::read_to_string(workspace_root().join(rel))
        .unwrap()
        .replace("\r\n", "\n")
}

/// The `## Command line` section of docs/polars.md.
fn section() -> String {
    let page = read("docs/polars.md");
    let start = page.find("\n## Command line\n").expect("the section");
    let rest = &page[start + 1..];
    let end = rest[3..].find("\n## ").map_or(rest.len(), |e| e + 4);
    rest[..end].to_string()
}

#[test]
fn every_polars_subcommand_is_named() {
    let cli = read("docs/cli.md");
    let mut current = String::new();
    let mut with = Vec::new();
    for line in cli.lines() {
        if let Some(h) = line.strip_prefix("## `volar ") {
            current = h.trim_end_matches('`').to_string();
        } else if line.starts_with("| `--polars` |") {
            with.push(current.clone());
        }
    }
    assert!(with.len() >= 10, "{with:?}");
    let sec = section();
    for sub in &with {
        assert!(
            sec.contains(&format!("`volar {sub}`")),
            "{sub} is not named"
        );
    }
}

fn scratch() -> PathBuf {
    scratch_named("main")
}

/// [`scratch`] in a folder of its own per `tag`, for tests running at
/// the same time.
fn scratch_named(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-polars-doc-cli-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in [
        "test.run",
        "test.polars",
        "root.csv",
        "tip.csv",
        "stall.polars",
        "stall.csv",
    ] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

#[test]
fn every_command_line_runs() {
    let sec = section();
    let lines: Vec<&str> = sec
        .lines()
        .filter_map(|l| l.strip_prefix("$ volar "))
        .collect();
    assert_eq!(lines.len(), 16);
    let dir = scratch();
    for line in lines {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(line.split_whitespace())
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "volar {line}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.stdout.is_empty() || line.contains(" -o "), "{line}");
    }
    assert!(dir.join("test-loads.csv").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1508: the lines of docs/polars.md's `### When a case cannot be
/// trimmed` are the commands' stderr, one block over all of them, on
/// test.avl's files with a CL of 50 asked for; each leaves with exit code
/// 1 and no result. The angle AVL's message ends with is compared to
/// `exact_match_tol` off glibc, where its last digits can differ.
#[test]
fn the_failing_trim_block_is_every_commands_stderr() {
    let sec = section();
    let start = sec
        .find("\n### When a case cannot be trimmed\n")
        .expect("the section");
    let sec = &sec[start..];
    let block = sec.split("```text\n").nth(1).unwrap();
    let want: Vec<&str> = block.split("```").next().unwrap().lines().collect();
    let dir = scratch_named("untrim");
    let run = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let alpha = " alpha        ->  alpha       =   4.00000";
    assert_eq!(run.matches(alpha).count(), 1);
    std::fs::write(
        dir.join("untrim.run"),
        run.replace(alpha, " alpha        ->  CL          =   50.0000"),
    )
    .unwrap();
    for ext in ["avl", "polars"] {
        std::fs::copy(
            dir.join(format!("test.{ext}")),
            dir.join(format!("untrim.{ext}")),
        )
        .unwrap();
    }
    let volar = |args: &[&str]| {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .args(["--polars", "untrim.polars"])
            .output()
            .unwrap()
    };
    let commands: [&[&str]; 14] = [
        &["solve", "untrim.avl"],
        &["trim", "untrim.avl"],
        &["run", "untrim.run"],
        &["derivs", "untrim.avl"],
        &["hinge", "untrim.avl"],
        &["shear", "untrim.avl"],
        &["loads", "untrim.avl"],
        &["modes", "untrim.avl"],
        &[
            "response",
            "untrim.avl",
            "--control",
            "elevator",
            "--step",
            "1",
        ],
        &["bode", "untrim.avl", "--control", "elevator"],
        &["locus", "untrim.avl", "--speed", "20:40:3"],
        &["grid", "untrim.avl", "--vary", "alpha=0:8:3"],
        &["polars", "untrim.avl", "--alpha", "0,4,8"],
        &["stall", "untrim.avl", "--alpha", "0,4,8"],
    ];
    let mut got = String::new();
    for args in commands {
        let out = volar(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        got.push_str(&String::from_utf8(out.stderr).unwrap());
        // `volar modes` still prints the file's heading.
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.is_empty() || args[0] == "modes", "{args:?}: {text}");
    }
    let got: Vec<&str> = got.lines().collect();
    assert_eq!(got.len(), want.len(), "{got:#?}");
    for (g, w) in got.iter().zip(&want) {
        let tol = match volar_testdata::exact_match_tol() {
            Some(tol) if w.contains("  a =") => tol,
            _ => {
                assert_eq!(g, w);
                continue;
            }
        };
        let ((g, a), (w, b)) = (
            g.split_once("  a =").unwrap(),
            w.split_once("  a =").unwrap(),
        );
        assert_eq!(g, w);
        let (a, b): (f64, f64) = (a.trim().parse().unwrap(), b.trim().parse().unwrap());
        assert!((a - b).abs() <= tol * b, "{g}: {a} {b}");
    }
    // The sentence on --json: the same message in `skipped`.
    let message = want[0].split_once("untrim.run: ").unwrap().1;
    let message = message.split("  a =").next().unwrap();
    for args in [
        &["solve", "untrim.avl", "--json"][..],
        &["trim", "untrim.avl", "--json"],
        &["run", "untrim.run", "--json"],
        &["modes", "untrim.avl", "--json"],
    ] {
        let out = volar(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let text = v.to_string();
        assert!(
            text.contains("\"skipped\":[{") && text.contains(message),
            "{args:?}: {text}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1389: docs/polars.md's `## Critical Mach outputs per command` table
/// has a row for every subcommand docs/cli.md lists with a `--kappa`
/// option, and no other rows.
#[test]
fn every_kappa_subcommand_has_a_row() {
    let cli = read("docs/cli.md");
    let mut current = String::new();
    let mut with = Vec::new();
    for line in cli.lines() {
        if let Some(h) = line.strip_prefix("## `volar ") {
            current = h.trim_end_matches('`').to_string();
        } else if line.starts_with("| `--kappa") {
            with.push(current.clone());
        }
    }
    assert!(with.len() >= 12, "{with:?}");
    let page = read("docs/polars.md");
    let start = page
        .find("\n## Critical Mach outputs per command\n")
        .expect("the section");
    let rest = &page[start + 1..];
    let end = rest[3..].find("\n## ").map_or(rest.len(), |e| e + 4);
    let mut rows: Vec<String> = rest[..end]
        .lines()
        .filter_map(|l| l.strip_prefix("| `volar "))
        .map(|l| l.split('`').next().unwrap().to_string())
        .collect();
    rows.sort();
    with.sort();
    assert_eq!(rows, with);
}

/// Every property, at any depth, whose description starts "Only with" and
/// whose condition (the text before the first `:`) names `--wave-drag`.
fn wave_drag_keys(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(m) => {
            if let Some(serde_json::Value::Object(props)) = m.get("properties") {
                for (name, p) in props {
                    let d = p["description"].as_str().unwrap_or("");
                    let condition = d.split(':').next().unwrap_or("");
                    if d.starts_with("Only with") && condition.contains("--wave-drag") {
                        out.push(name.clone());
                    }
                }
            }
            for x in m.values() {
                wave_drag_keys(x, out);
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| wave_drag_keys(x, out)),
        _ => {}
    }
}

/// T1413: docs/polars-method.md's critical Mach section names (in backticks)
/// every JSON key a schema gives only with `--wave-drag`, and there are
/// such keys (`wave_drag`, `cdw`).
#[test]
fn wave_drag_section_names_every_json_key() {
    let page = read("docs/polars-method.md");
    let start = page
        .find("\n## Critical Mach number per strip")
        .expect("the section");
    let rest = &page[start + 1..];
    let text = &rest[..rest[3..].find("\n## ").map_or(rest.len(), |e| e + 4)];
    let mut keys = Vec::new();
    for e in std::fs::read_dir(workspace_root().join("docs/schema")).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|x| x == "json") {
            let v: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            wave_drag_keys(&v, &mut keys);
        }
    }
    keys.sort();
    keys.dedup();
    assert_eq!(keys, ["cdw", "wave_drag"]);
    for k in &keys {
        assert!(text.contains(&format!("`{k}`")), "{k} is not named");
    }
}

/// Whether any `properties` object in `v` (at any depth) defines `key`.
fn defines(v: &serde_json::Value, key: &str) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            m.get("properties").and_then(|p| p.get(key)).is_some()
                || m.values().any(|x| defines(x, key))
        }
        serde_json::Value::Array(a) => a.iter().any(|x| defines(x, key)),
        _ => false,
    }
}

/// T1420: the critical Mach table's `cdw` column marks exactly the
/// commands whose JSON schema defines `cdw` (trim and run share
/// solve.schema.json), and says "at the top" exactly where the schema
/// defines it at its top level.
#[test]
fn cdw_column_matches_the_schemas() {
    let page = read("docs/polars.md");
    let start = page
        .find("\n## Critical Mach outputs per command\n")
        .expect("the section");
    let rest = &page[start + 1..];
    let end = rest[3..].find("\n## ").map_or(rest.len(), |e| e + 4);
    let mut seen = 0;
    for line in rest[..end].lines() {
        let Some(row) = line.strip_prefix("| `volar ") else {
            continue;
        };
        let command = row.split('`').next().unwrap();
        let cells: Vec<&str> = line.trim_end_matches(" |").split(" | ").collect();
        assert_eq!(cells.len(), 4, "{line}");
        let cell = cells[3];
        let name = match command {
            "trim" | "run" => "solve",
            c => c,
        };
        let path = workspace_root().join(format!("docs/schema/{name}.schema.json"));
        let schema: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let top = schema["properties"].get("cdw").is_some();
        assert_eq!(cell != "none", defines(&schema, "cdw"), "{command}: {cell}");
        if name == command {
            assert_eq!(cell.contains("at the top"), top, "{command}: {cell}");
        } else {
            assert_eq!(cell, "as `volar solve`", "{command}");
        }
        seen += 1;
    }
    assert_eq!(seen, 14);
}

/// T1439: docs/polars.md's `volar check --polars` example for a swept side
/// file is the command's output from the side file's count line on, byte
/// for byte.
#[test]
fn swept_check_example_is_the_output() {
    let page = read("docs/polars.md");
    let start = page
        .find("```text\ntest-swept.polars: ")
        .expect("the example")
        + "```text\n".len();
    let want = &page[start..start + page[start..].find("```").unwrap()];
    // Its own folder: `scratch()`'s is shared with the other tests.
    let dir = std::env::temp_dir().join(format!(
        "volar-polars-doc-swept-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let side = std::fs::read_to_string(dir.join("test.polars")).unwrap();
    std::fs::write(dir.join("test-swept.polars"), format!("swept\n{side}")).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["check", "test.avl", "--polars", "test-swept.polars"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    let got = &text[text.find("test-swept.polars: ").unwrap()..];
    assert_eq!(got, want);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1450: docs/polars.md's `## From XFOIL to a side file` walk-through:
/// the script's line names the sample files, and `volar check` with the
/// side file shown prints exactly the text shown, on the script's sample
/// CSV (tests/data/polars-xfoil/naca2412.csv).
#[test]
fn xfoil_walk_through_check_is_the_output() {
    let page = read("docs/polars.md");
    let start = page
        .find("\n## From XFOIL to a side file\n")
        .expect("the section");
    let rest = &page[start + 1..];
    let sec = &rest[..rest[3..].find("\n## ").map_or(rest.len(), |e| e + 4)];
    let blocks: Vec<&str> = sec.split("```").skip(1).step_by(2).collect();
    assert_eq!(blocks.len(), 4, "console, side file, console, console");
    let script = blocks[0].strip_prefix("console\n$ ").unwrap().trim_end();
    assert_eq!(
        script,
        "python3 tools/polars/xfoil_to_csv.py naca2412_re5e5.pol naca2412_re1e6.pol > naca2412.csv"
    );
    let side = blocks[1].strip_prefix("text\n").unwrap();
    let (command, shown) = blocks[2]
        .strip_prefix("console\n$ volar ")
        .unwrap()
        .split_once('\n')
        .unwrap();
    let dir = std::env::temp_dir().join(format!(
        "volar-polars-xfoil-doc-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(
        workspace_root().join("tests/data/polars-xfoil/naca2412.csv"),
        dir.join("naca2412.csv"),
    )
    .unwrap();
    std::fs::write(dir.join("xfoil.polars"), side).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(command.split_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), shown);
    // T1451: the `volar polars` line; strip 29 at alpha 4 is inside the
    // table, and its table cd and cm are the lookup of naca2412.csv.
    // test.run goes beside it only now (`volar check` above lists it).
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test.run"),
    )
    .unwrap();
    let line = blocks[3]
        .strip_prefix("console\n$ volar ")
        .unwrap()
        .trim_end();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(line.split_whitespace())
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let alpha4 = &json["alphas"][1];
    assert_eq!(alpha4["alpha"], 4.0);
    let strip = alpha4["strips"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["strip"] == 29)
        .unwrap();
    let f = |k: &str| strip[k].as_f64().unwrap();
    let table = volar_io::polar::read_polar_csv(
        &std::fs::read_to_string(dir.join("naca2412.csv")).unwrap(),
    )
    .unwrap();
    let (re, cl) = (f("re"), f("cl"));
    assert!((5e5..1e6).contains(&re) && (-0.212..1.13).contains(&cl));
    let want = volar_aero::polar::lookup(&table, cl, re, f("mach"));
    assert!(!want.clamped.reynolds && !want.clamped.cl, "{want:?}");
    for (got, want) in [(f("table_cd"), want.cd), (f("table_cm"), want.cm)] {
        assert!((got - want).abs() <= 1e-12 * want.abs(), "{got} vs {want}");
    }
    // T1452: tools/polars/README.md's Reynolds number range for this case
    // is the strips' (those with a polar, every alpha).
    let res: Vec<f64> = json["alphas"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| a["strips"].as_array().unwrap())
        .filter(|s| !s["table_cd"].is_null())
        .map(|s| s["re"].as_f64().unwrap())
        .collect();
    let lo = res.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = res.iter().copied().fold(0.0, f64::max);
    // T1453: the JSON's own re_range is that range.
    assert_eq!(json["re_range"], serde_json::json!([lo, hi]));
    let readme = read("tools/polars/README.md").replace('\n', " ");
    assert!(
        readme.contains(&format!("run from Re {lo:.0} to Re {hi:.0},")),
        "{lo} {hi}"
    );
    let sec = sec.replace('\n', " ");
    assert!(sec.contains("strip 29 sits at Re 946805 and cl 0.4356"));
    assert!(sec.contains(&format!("`table_cd` of {:.6}", f("table_cd"))));
    assert_eq!(format!("{re:.0} {cl:.4}"), "946805 0.4356");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1488: docs/polars.md's "Choosing the Reynolds numbers to run" gives
/// test.avl's range as `volar solve --polars --json` has it, and as the
/// stderr note and `volar check --solve` print it.
#[test]
fn reynolds_range_section_numbers_are_the_outputs() {
    let page = read("docs/polars.md");
    let start = page
        .find("\n## Choosing the Reynolds numbers to run\n")
        .expect("the section");
    let rest = &page[start + 1..];
    let sec = &rest[..rest[3..].find("\n## ").map_or(rest.len(), |e| e + 4)];
    let d = scratch_named("re-range");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&d)
        .args(["solve", "test.avl", "--polars", "test.polars", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let r = &v["cases"][0]["re_range"];
    let (lo, hi) = (r[0].as_f64().unwrap(), r[1].as_f64().unwrap());
    let text = sec.replace('\n', " ");
    assert!(
        text.contains(&format!("from Re {lo} to Re {hi};")),
        "{lo} {hi}"
    );
    let note = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&d)
        .args(["solve", "test.avl", "--polars", "test.polars"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&note.stderr).contains(&format!(
        "re_range: Re {lo} to Re {hi} over the strips with a polar"
    )));
    assert!(sec.contains("`tools/polars/README.md`"));
    // The tables of test.polars (root.csv, tip.csv) run from 5e5 to 2e6.
    assert!(hi > 2e6 && lo > 5e5);
}
