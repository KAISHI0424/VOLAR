//! T2223: `volar check FILE.toml` makes a sweep file's checks, as `volar
//! sweep --dry-run` does, without printing the points.

use assert_cmd::Command;
use std::path::{Path, PathBuf};
use volar_testdata::workspace_root;

const BASE: &str = "[sweep]\nmodel = \"sub.avl\"\nrun = \"sub.run\"\ncase = 1\n\n\
                    [[parameter]]\npath = \"alpha\"\nvalues = [-2, 0, 4]\n\n\
                    [output]\ncolumns = [\"CL\"]\n";

/// What it uses (T2758).
const FILES: &str = "  model sub.avl, mass none, run sub.run, run case 1\n";

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-check-sweep-{}-{tag}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(
            workspace_root().join("tests/data/sweepfile").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    dir
}

fn volar(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// The dry run's refusal message for the same file, after `volar sweep: `.
fn dry_run_refusal(dir: &Path) -> String {
    let (code, _, err) = volar(dir, &["sweep", "s.toml", "--dry-run"]);
    assert_eq!(code, Some(1), "{err}");
    err.strip_prefix("volar sweep: ").unwrap().to_string()
}

#[test]
fn a_clean_sweep_file_passes() {
    let dir = folder("clean");
    std::fs::write(dir.join("s.toml"), BASE).unwrap();
    assert_eq!(
        volar(&dir, &["check", "s.toml"]),
        (
            Some(0),
            format!("s.toml: sweep file OK, 3 points\n{FILES}"),
            String::new()
        )
    );
    let one = BASE.replace("[-2, 0, 4]", "[0]");
    std::fs::write(dir.join("s.toml"), one).unwrap();
    assert_eq!(
        volar(&dir, &["check", "s.toml"]).1,
        format!("s.toml: sweep file OK, 1 point\n{FILES}")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refusals_are_the_dry_runs() {
    let case = "case = 1\n";
    let cases = [
        ("parse", BASE.replace(case, "case = 1\nnope = 2\n")),
        ("max", BASE.replace(case, "case = 1\nmax_points = 2\n")),
        ("model", BASE.replace("sub.avl", "gone.avl")),
        (
            "mass",
            BASE.replace(case, "case = 1\nmass = \"gone.mass\"\n"),
        ),
        ("run", BASE.replace("sub.run", "gone.run")),
        (
            "derived",
            format!("{BASE}\n[[derived]]\npath = \"Cref\"\nexpr = \"1 / alpha\"\n"),
        ),
    ];
    for (tag, text) in cases {
        let dir = folder(tag);
        std::fs::write(dir.join("s.toml"), &text).unwrap();
        let want = dry_run_refusal(&dir);
        let (code, out, err) = volar(&dir, &["check", "s.toml"]);
        assert_eq!(code, Some(1), "{tag}");
        assert!(out.is_empty(), "{tag}: {out}");
        assert_eq!(err, format!("volar check: {want}"), "{tag}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn mach_values_warn_but_pass() {
    let dir = folder("mach");
    let text = BASE.replace(
        "[output]",
        "[[parameter]]\npath = \"Mach\"\nvalues = [0.5, 1.2]\n\n[output]",
    );
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let (code, out, err) = volar(&dir, &["check", "s.toml"]);
    assert_eq!(code, Some(0));
    assert_eq!(out, format!("s.toml: sweep file OK, 6 points\n{FILES}"));
    let tail =
        "is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs";
    let want: String = [2, 4, 6]
        .iter()
        .map(|n| format!("volar check: warning: point {n}: Mach 1.2 {tail}\n"))
        .collect();
    assert_eq!(err, want);
    // The same lines as the dry run's, but for the prefix.
    let (_, _, dry) = volar(&dir, &["sweep", "s.toml", "--dry-run"]);
    let dry: String = dry
        .lines()
        .filter(|l| l.contains("warning"))
        .map(|l| format!("{}\n", l.replace("volar sweep:", "volar check:")))
        .collect();
    assert_eq!(err, dry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sweep_file_takes_only_json() {
    let dir = folder("options");
    std::fs::write(dir.join("s.toml"), BASE).unwrap();
    for opt in [
        "--controls",
        "--designs",
        "--airfoils",
        "--limits",
        "--names",
        "--solve",
    ] {
        let (code, out, err) = volar(&dir, &["check", "s.toml", opt]);
        assert_eq!(code, Some(1), "{opt}");
        assert!(out.is_empty(), "{opt}");
        assert_eq!(
            err, "volar check: s.toml is a sweep file: its check takes only --json\n",
            "{opt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2780: whatever `volar sweep` refuses before its first point, the check
/// refuses with the same words (in text and as JSON), and so does the dry run
/// (T2781), whose JSON names the refusal beside the points.
#[test]
fn refusals_are_the_sweeps() {
    let dir = folder("sweeps");
    let path = |p: &str| BASE.replace("\"alpha\"", &format!("\"{p}\""));
    let columns = |c: &str| BASE.replace("[\"CL\"]", c);
    let derived = "\n[[derived]]\npath = \"Nope.chord\"\nexpr = \"alpha + 1\"\n";
    let cases = [
        (
            "Sreff",
            path("Sreff"),
            "`Sreff` is not a run-case variable, control or design variable; did you mean `Sref`?",
        ),
        (
            "Nope",
            path("Nope.chord"),
            "`Nope.chord` names no header value",
        ),
        ("Zsym", path("Zsym"), "`Zsym`: the file has no ground plane"),
        (
            "derived",
            format!("{BASE}{derived}"),
            "`Nope.chord` names no header",
        ),
        ("column", columns("[\"CLx\"]"), "CLx"),
        ("mode", columns("[\"spiral.re\"]"), "mass"),
        ("case", BASE.replace("case = 1", "case = 99"), "99"),
        ("model", BASE.replace("sub.avl", "broken.avl"), "broken.avl"),
    ];
    std::fs::write(
        dir.join("broken.avl"),
        "T\n0.0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n",
    )
    .unwrap();
    for (tag, text, part) in cases {
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let (code, out, err) = volar(&dir, &["sweep", "s.toml"]);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{tag}: {err}");
        let want = err.strip_prefix("volar sweep: ").unwrap().to_string();
        assert!(want.contains(part), "{tag}: {want}");
        assert_eq!(
            volar(&dir, &["check", "s.toml"]),
            (Some(1), String::new(), format!("volar check: {want}")),
            "{tag}"
        );
        let (code, out, err) = volar(&dir, &["check", "--json", "s.toml"]);
        assert_eq!((code, err.as_str()), (Some(1), ""), "{tag}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["status"], "error", "{tag}");
        let error = &v["error"];
        let message = error["message"].as_str().unwrap();
        let line = error["line"].as_u64();
        let whole = line.map_or(message.to_string(), |n| format!("line {n}: {message}"));
        assert_eq!(whole, want.trim_end_matches('\n'), "{tag}");
        assert_eq!(
            volar(&dir, &["sweep", "s.toml", "--dry-run"]),
            (Some(1), String::new(), format!("volar sweep: {want}")),
            "{tag}"
        );
        let (code, out, err) = volar(&dir, &["sweep", "s.toml", "--dry-run", "--json"]);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{tag}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(&v["refusal"], error, "{tag}");
        assert_eq!(
            v["points"],
            serde_json::json!([[-2.0], [0.0], [4.0]]),
            "{tag}"
        );
    }
    std::fs::write(dir.join("s.toml"), BASE).unwrap();
    let (_, out, _) = volar(&dir, &["sweep", "s.toml", "--dry-run", "--json"]);
    assert!(!out.contains("refusal"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2780: a point that fails alone is a row of the sweep, not a refusal.
#[test]
fn a_failing_point_passes_the_check() {
    let dir = folder("row");
    let text = BASE
        .replace("\"alpha\"", "\"Sref\"")
        .replace("[-2, 0, 4]", "[1, 0]");
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let (_, out, _) = volar(&dir, &["sweep", "s.toml"]);
    assert_eq!(out.lines().count(), 3, "{out}");
    let (code, out, err) = volar(&dir, &["check", "s.toml"]);
    assert_eq!(
        (code, out),
        (Some(0), format!("s.toml: sweep file OK, 2 points\n{FILES}")),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3078: the check tells every refused table, `volar sweep`'s refusal first,
/// a line each; the JSON has them all in `errors`.
#[test]
fn every_refused_table_has_a_line() {
    let dir = folder("every");
    let text = BASE.replace(
        "[output]",
        "[[parameter]]\npath = \"beta\"\nvalues = [1,]\nstep = 2\n\n\
         [[parameter]]\npath = \"ruder\"\nvalues = [1]\n\n\
         [[derived]]\npath = \"Cref\"\nexpr = \"alpha +\"\n\n[output]",
    );
    std::fs::write(dir.join("s.toml"), &text).unwrap();
    let want = [
        (13, "give `values` or `start`/`stop`, not both"),
        (
            15,
            "`ruder` is not a run-case variable, control or design variable; did you mean `rudder`?",
        ),
        (21, "`expr`: expression ends early at column 8"),
    ];
    let line = |(n, m): &(i32, &str)| format!("volar check: line {n}: {m}\n");
    let lines: String = want.iter().map(line).collect();
    assert_eq!(
        volar(&dir, &["check", "s.toml"]),
        (Some(1), String::new(), lines.clone())
    );
    // T3251: the dry run tells the same, the run itself the first alone.
    let told = lines.replace("volar check: ", "volar sweep: ");
    for (args, told) in [
        (&["sweep", "s.toml", "--dry-run"][..], told.as_str()),
        (&["sweep", "s.toml", "--dry-run", "--json"], &told),
        (
            &["sweep", "s.toml"],
            told.split_inclusive('\n').next().unwrap(),
        ),
    ] {
        assert_eq!(
            volar(&dir, args),
            (Some(1), String::new(), told.to_string()),
            "{args:?}"
        );
    }
    let (code, out, err) = volar(&dir, &["check", "s.toml", "--json"]);
    assert_eq!((code, err), (Some(1), String::new()));
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let errors = want.map(|(n, m)| serde_json::json!({"line": n, "message": m}));
    assert_eq!(v["errors"], serde_json::json!(errors));
    assert_eq!(v["error"], errors[0]);
    // A refusal that only the run finds comes first, and the others follow.
    let text = BASE
        .replace("[\"CL\"]", "[\"CLL\"]")
        .replace("alpha", "alhpa");
    std::fs::write(dir.join("s.toml"), &text).unwrap();
    let (_, _, err) = volar(&dir, &["check", "s.toml"]);
    let numbers: Vec<&str> = (err.lines())
        .map(|l| l.split(": ").nth(1).unwrap())
        .collect();
    assert_eq!(numbers, ["line 11", "line 6"], "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3256: each output column that no sweep has gets its line, in the words
/// the run stops with at the first, among the other refusals. T3264: the text
/// names the columns there are once, the JSON in each message.
#[test]
fn every_unknown_column_has_a_line() {
    let dir = folder("columns");
    let more = "columns = [\n  \"CL\",\n  \"foo\",\n  \"CLa\",\n  \"cdff\",\n]\nsensitivities = [\"Srf\"]\n";
    let text = BASE.replace("columns = [\"CL\"]\n", more);
    std::fs::write(dir.join("s.toml"), &text).unwrap();
    let line_of = |s: &str| 1 + text.lines().position(|l| l.contains(s)).unwrap();
    let column = |name: &str| {
        let line = line_of(&format!("\"{name}\""));
        let name = name.to_string();
        volar_aero::sweep::SweepFileError::Column { name, line }.to_string()
    };
    let (foo, cmm) = (column("foo"), column("cdff"));
    assert!(
        foo.starts_with(&format!("line {}: ", line_of("foo"))),
        "{foo}"
    );
    let again = format!(
        "line {}: [output] column `cdff` is none of these either; did you mean `CDff`?",
        line_of("cdff")
    );
    let lines = |who: &str, dry: &[&str]| -> Vec<String> {
        let (code, out, err) = volar(&dir, &[&[who, "s.toml"], dry].concat());
        assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
        let start = format!("volar {who}: ");
        (err.lines())
            .map(|l| l.strip_prefix(&start).unwrap().to_string())
            .collect()
    };
    let srf = format!("line {}: ", line_of("Srf"));
    for (who, dry) in [("check", &[][..]), ("sweep", &["--dry-run"])] {
        let all = lines(who, dry);
        assert_eq!(all[..2], [&*foo, &again], "{who}");
        assert!(all[2].starts_with(&srf) && all[2].contains("`Srf`"));
        assert_eq!(all.len(), 3, "{all:?}");
    }
    assert_eq!(lines("sweep", &[]), [&*foo]);
    let (code, out, _) = volar(&dir, &["check", "s.toml", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(code, Some(1));
    let whole = |k: usize| {
        let e = &v["errors"][k];
        format!("line {}: {}", e["line"], e["message"].as_str().unwrap())
    };
    assert_eq!([whole(0), whole(1)], [foo.clone(), cmm]);

    // Three of them, the last with no name near it.
    let three = text.replace("CLa", "zzzzzzzz").replace("Srf", "Sref");
    std::fs::write(dir.join("s.toml"), three).unwrap();
    let line = line_of("CLa");
    let far = format!("line {line}: [output] column `zzzzzzzz` is none of these either");
    assert_eq!(lines("check", &[]), [foo, far, again]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3251: header values that the run case holds its own of, sensitivities
/// and lag pairs to nothing are all told too, by the check and the dry run,
/// after what the run stops with; a file with one of them has that one line.
#[test]
fn every_held_or_unknown_path_has_a_line() {
    let dir = folder("held");
    let held = |path: &str, own: &str| {
        format!("`{path}` changes nothing here: run case 1 of sub.run has its own, `{own}`")
    };
    let values = "path = \"alpha\"\nvalues = [-2, 0, 4]\n";
    let more = format!(
        "{values}\n[[parameter]]\npath = \"Xref\"\nvalues = [0, 1]\n\n\
         [[parameter]]\npath = \"rate\"\nvalues = [1]\n\n\
         [[derived]]\npath = \"CDp\"\nexpr = \"alpha / 100\"\n"
    );
    let output = "columns = [\"CL\"]\nsensitivities = [\"Sref\", \"Mach\", \"Srf\"]\n";
    let text = (BASE.replace(values, &more)).replace("columns = [\"CL\"]\n", output);
    std::fs::write(dir.join("s.toml"), &text).unwrap();
    let line_of = |s: &str| 1 + text.lines().position(|l| l.contains(s)).unwrap();
    let want = [
        // What the run stops with: the sensitivities come before the paths.
        (
            line_of("sensitivities"),
            format!("{}; leave it out", held("Mach", "Mach")),
        ),
        (
            line_of("\"Xref\"") - 1,
            format!("{}; sweep `X_cg` instead", held("Xref", "X_cg")),
        ),
        (
            line_of("\"rate\"") - 1,
            "`rate` is not a run-case variable, control or design variable".to_string(),
        ),
        (
            line_of("\"CDp\"") - 1,
            format!("{}; sweep `CDo` instead", held("CDp", "CDo")),
        ),
        (
            line_of("sensitivities"),
            volar_io::avl::model_value(
                &volar_io::avl::parse_avl(&std::fs::read_to_string(dir.join("sub.avl")).unwrap())
                    .unwrap(),
                "Srf",
            )
            .unwrap_err(),
        ),
    ];
    let lines = |who: &str| -> String {
        let line = |(n, m): &(usize, String)| format!("volar {who}: line {n}: {m}\n");
        want.iter().map(line).collect()
    };
    let failed = |err: String| (Some(1), String::new(), err);
    assert_eq!(volar(&dir, &["check", "s.toml"]), failed(lines("check")));
    let dry = ["sweep", "s.toml", "--dry-run"];
    assert_eq!(volar(&dir, &dry), failed(lines("sweep")));
    let first = lines("sweep")
        .split_inclusive('\n')
        .next()
        .map(String::from);
    assert_eq!(volar(&dir, &["sweep", "s.toml"]), failed(first.unwrap()));
    // The JSON of both: the points of the dry run are there all the same.
    let errors = want.map(|(n, m)| serde_json::json!({"line": n, "message": m}));
    let json = |args: &[&str]| -> (Option<i32>, serde_json::Value) {
        let (code, out, err) = volar(&dir, &[args, &["--json"]].concat());
        assert_eq!(err, "", "{args:?}");
        (code, serde_json::from_str(&out).unwrap())
    };
    let (code, v) = json(&["check", "s.toml"]);
    assert_eq!((code, &v["error"]), (Some(1), &errors[0]));
    assert_eq!(v["errors"], serde_json::json!(errors));
    let (code, v) = json(&dry);
    assert_eq!((code, &v["refusal"]), (Some(0), &errors[0]));
    assert_eq!(v["refusals"], serde_json::json!(errors));
    assert_eq!(v["points"].as_array().unwrap().len(), 6);
    // Without the run file the header's own values are swept: two are left.
    let alone = text.replace("run = \"sub.run\"\ncase = 1\n", "");
    std::fs::write(dir.join("s.toml"), &alone).unwrap();
    std::fs::rename(dir.join("sub.run"), dir.join("other.run")).unwrap();
    let (_, v) = json(&["check", "s.toml"]);
    let told: Vec<&serde_json::Value> = (v["errors"].as_array().unwrap().iter())
        .map(|e| &e["message"])
        .collect();
    assert_eq!(told, [&errors[4]["message"], &errors[2]["message"]]);
    // One such path: one line, which the run says too.
    std::fs::rename(dir.join("other.run"), dir.join("sub.run")).unwrap();
    let one = BASE.replace("\"alpha\"", "\"Yref\"");
    std::fs::write(dir.join("s.toml"), &one).unwrap();
    let line = format!("line 6: {}; sweep `Y_cg` instead\n", held("Yref", "Y_cg"));
    assert_eq!(dry_run_refusal(&dir), line);
    let (code, _, err) = volar(&dir, &["sweep", "s.toml"]);
    assert_eq!((code, err), (Some(1), format!("volar sweep: {line}")));
    let (_, _, err) = volar(&dir, &["check", "s.toml"]);
    assert_eq!(err, format!("volar check: {line}"));
    // A lag pair with a surface that is not there, beside another refusal.
    let pair = BASE.replace("\"alpha\"", "\"alhpa\"").replace(
        "columns = [\"CL\"]",
        "rate_terms = true\nlag_pairs = [\"Wng:Tail\"]\ncolumns = [\"CL\"]",
    );
    std::fs::write(dir.join("s.toml"), &pair).unwrap();
    let (_, _, err) = volar(&dir, &["check", "s.toml"]);
    let numbers: Vec<&str> = (err.lines())
        .map(|l| l.split(": ").nth(1).unwrap())
        .collect();
    assert_eq!(numbers, ["line 12", "line 6"], "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The text's lines about what a sweep uses, from the JSON (T3084).
fn lines_of(v: &serde_json::Value) -> Vec<String> {
    let u = &v["uses"];
    let file = |k: &str| u[k].as_str().unwrap_or("none").to_string();
    let (model, mass, run) = (file("model"), file("mass"), file("run"));
    let mut lines = vec![format!(
        "model {model}, mass {mass}, run {run}, run case {}",
        u["case"]
    )];
    if let Some(n) = u["load_factor"].as_f64() {
        lines[0] += &format!(", load factor {n}");
    }
    if let Some(p) = u["polars"].as_object() {
        let mut line = format!("polars {}", p["file"].as_str().unwrap());
        if p["karman_tsien"] == true {
            line += ", Karman-Tsien";
        }
        if let Some(k) = p["wave_drag"].as_f64() {
            line += &format!(", wave drag {k}");
        }
        if p["extend_polars"] == true {
            line += ", carried on past stall";
        }
        lines.push(line);
    }
    if let Some(l) = v.get("levels") {
        let [a, b] = ["category", "class"].map(|k| l[k].as_str().unwrap());
        lines.push(format!("levels: category {a}, class {b}"));
    }
    let m = &u["mode_system"];
    let mut built = Vec::new();
    for (key, words) in [("approximate", "approximate"), ("rate_terms", "rate terms")] {
        if m[key].as_bool().unwrap() {
            built.push(words.to_string());
        }
    }
    if let Some(lag) = m["lag"].as_str() {
        built.push(format!("lag {lag}"));
    }
    let pairs = m["lag_pairs"].as_array().unwrap().iter();
    let pairs = pairs.map(|p| [0, 1].map(|k| p[k].as_str().unwrap()).join(":"));
    let pairs: Vec<String> = pairs.collect();
    if !pairs.is_empty() {
        built.push(format!("lag pairs {}", pairs.join(" ")));
    }
    if !built.is_empty() {
        lines.push(format!("mode system: {}", built.join(", ")));
    }
    lines
}

/// T2758: under its OK line the check names what the sweep uses: the files
/// and the run case, the section polars, the levels and how the mode columns'
/// system is built, each only when the file has it.
#[test]
fn what_a_sweep_uses() {
    let dir = folder("uses");
    let runs = volar_testdata::runs_dir();
    let polars = workspace_root().join("tests/data/polars");
    for (from, name) in [
        (&runs, "b737.avl"),
        (&runs, "b737.mass"),
        (&runs, "b737.run"),
        (&runs, "bd.avl"),
        (&runs, "bd.mass"),
        (&runs, "bd.run"),
        (&polars, "test.run"),
        (&polars, "test.polars"),
        (&polars, "root.csv"),
        (&polars, "tip.csv"),
        (&runs, "test.avl"),
    ] {
        std::fs::copy(from.join(name), dir.join(name)).unwrap();
    }
    for entry in std::fs::read_dir(&runs).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "dat") {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let sweep = |head: &str, output: &str| {
        format!(
            "[sweep]\n{head}\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 1]\n\n[output]\n{output}\n"
        )
    };
    let b737 = "model = \"b737.avl\"\ncase = 1";
    let files = "model b737.avl, mass b737.mass, run b737.run";
    for (text, uses) in [
        (
            sweep("model = \"b737.avl\"", "columns = [\"CL\"]"),
            vec![format!("{files}, run case 1")],
        ),
        (
            sweep(
                b737,
                "hq_category = \"B\"\nhq_class = \"III\"\nrate_terms = true\nlag = \"along\"\n\
                 columns = [\"sp_level\"]",
            ),
            vec![
                format!("{files}, run case 1"),
                "levels: category B, class III".to_string(),
                "mode system: rate terms, lag along".to_string(),
            ],
        ),
        (
            sweep(
                b737,
                "rate_terms = true\nlag_pairs = [\"Wing:Stab\", \"Wing:Fin\"]\ncolumns = [\"CL\"]",
            ),
            vec![
                format!("{files}, run case 1"),
                "mode system: rate terms, lag pairs Wing:Stab Wing:Fin".to_string(),
            ],
        ),
        (
            sweep(
                "model = \"bd.avl\"\ncase = 3",
                "approximate = true\nrate_terms = false",
            ),
            vec![
                "model bd.avl, mass bd.mass, run bd.run, run case 3".to_string(),
                "mode system: approximate".to_string(),
            ],
        ),
        (
            sweep(
                "model = \"test.avl\"\npolars = \"test.polars\"\nkarman_tsien = true\nwave_drag = 0.87",
                "columns = [\"CL\"]",
            ),
            vec![
                "model test.avl, mass none, run test.run, run case 1".to_string(),
                "polars test.polars, Karman-Tsien, wave drag 0.87".to_string(),
            ],
        ),
    ] {
        std::fs::write(dir.join("s.toml"), &text).unwrap();
        let (code, out, err) = volar(&dir, &["check", "s.toml"]);
        assert_eq!(code, Some(0), "{text}{err}");
        // T3084: the JSON's `uses` says the same.
        let (code, json, _) = volar(&dir, &["check", "s.toml", "--json"]);
        assert_eq!(code, Some(0), "{text}");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(lines_of(&v), uses, "{v}");
        // T3089: and the dry run's JSON the same as the check's; T3094: from
        // another folder each path opens there.
        for at in [dir.as_path(), dir.parent().unwrap()] {
            let file = dir.join("s.toml");
            let file = file.strip_prefix(at).unwrap().to_str().unwrap();
            let json_of = |args: &[&str]| -> serde_json::Value {
                let (code, json, err) = volar(at, args);
                assert_eq!(code, Some(0), "{text}{err}");
                serde_json::from_str(&json).unwrap()
            };
            let check = json_of(&["check", file, "--json"]);
            let dry = json_of(&["sweep", file, "--dry-run", "--json"]);
            assert_eq!(check["uses"], dry["uses"], "{text}");
            let u = &check["uses"];
            let paths = [&u["model"], &u["mass"], &u["run"], &u["polars"]["path"]];
            let paths = paths.map(|p| p.as_str().map(|p| at.join(p)));
            assert_eq!(paths[3].is_some(), text.contains("polars = "), "{u}");
            for p in paths.iter().flatten() {
                assert_eq!(p.parent().unwrap(), dir, "{p:?}");
                assert!(p.is_file(), "{p:?}");
            }
        }
        let uses: String = uses.iter().map(|u| format!("  {u}\n")).collect();
        assert_eq!(out, format!("s.toml: sweep file OK, 2 points\n{uses}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
