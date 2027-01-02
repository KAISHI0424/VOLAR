//! T630: the JSON Schemas in `docs/schema/` describe VOLAR's JSON output.
//!
//! A small validator below (the JSON Schema 2020-12 keywords the schemas
//! use: `type`, `const`, `enum`, `properties`, `required`,
//! `additionalProperties` (`false` or a schema), `items`, `minItems`, `maxItems`,
//! `minimum`, `exclusiveMinimum`, `maximum`, `oneOf`, local `$ref`) is tested on its own, then:
//!
//! - `volar check --json` (plain, and with `--controls --limits`) of every
//!   sample and scenario `.avl` file, and of a missing file, validates
//!   against `check.schema.json`;
//! - `volar mass --json` of every sample and scenario `.mass` file, and of a
//!   missing one, against `mass.schema.json`;
//! - `volar runcases --json` of every sample and run-bytes scenario `.run`
//!   file, and of a missing one, against `runcases.schema.json` (T627);
//! - `volar solve --json --case all` of every sample `.avl` file with a
//!   `.run` file, and of testdes (AVL's default case), against
//!   `solve.schema.json` (T351);
//! - `volar run --json` of plane, bd and test against `solve.schema.json`
//!   too (T115);
//! - `volar derivs --json` (ST, `--body` SB, `--mixed` SM) of vanilla
//!   (`--case all`) and test against `derivs.schema.json` (T735);
//! - `volar trim --json` of plane, bd (`--case all`) and test against
//!   `solve.schema.json` too (T739);
//! - `volar shear --json` of vanilla (`--case all`), bd and testdes
//!   against `shear.schema.json` (T737);
//! - `volar compare --json` of two versions of vanilla, with and without
//!   `--strips`, against `compare.schema.json` (T2964), and of two tables
//!   against `compare-tables.schema.json` (T3032);
//! - `volar stl --info --json` of b737, bd and suprabad against
//!   `stl.schema.json` (T2698);
//! - `volar survey --json` of vanilla, supra and a geometry with a design
//!   variable against `survey.schema.json` (T2793);
//! - `volar pressures --json` of vanilla, supra and d81 against
//!   `pressures.schema.json` (T2802);
//! - `volar hinge --json` of vanilla (`--case all`), b737 and testdes
//!   against `hinge.schema.json` (T736);
//! - `volar modes --json` of the nine SYS_CASES samples against
//!   `modes.schema.json` (T912);
//! - `volar grid --json` on plane (with derivatives), test and a failed
//!   Mach row against `grid.schema.json`, its numbers the CSV's bit for
//!   bit (T952);
//! - `volar solve --json --polars` of testcdcl-section with
//!   `tests/data/polars` against `solve.schema.json`, its `polars` key a
//!   non-empty string (T1101);
//! - `volar modes --json --rate-terms` of plane against
//!   `modes.schema.json`, its `rate_terms` only `true` (T1107);
//! - T1336: `volar derivs --json --alpha-dot` and `volar modes --json
//!   --rate-terms` with `--lag along` and `--lag-pairs` against their
//!   schemas: `lag` only `"along"` or `"pairs"`, `lag_pairs` only pairs of
//!   non-empty names;
//! - the geometry JSON (`volar_geom::json`) of every sample that meshes
//!   against `geometry.schema.json`;
//! - T1537: `volar replay --check LOG --json` (a match, a differing line,
//!   a log that ends early, a log with no prompt) against
//!   `replay.schema.json`, the JSON matching standard error's verdict;
//! - T1908: `volar modes --json --conditions --levels A,IIL
//!   --mass-sensitivities` of plane and supra against `modes.schema.json`;
//! - T3121: every command's `--json` on models no sample has (surfaces without
//!   vortex elements, a body alone, one strip, a Latin-1 name) against its
//!   schema;
//! - outputs with a required key removed, an unknown key added, or a value
//!   of the wrong type fail, with the path of the problem.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::{runs_dir, test_id, workspace_root};

/// Why `v` does not satisfy `schema`, with the JSON path, or `None`.
fn invalid(v: &Value, schema: &Value, root: &Value, path: &str) -> Option<String> {
    // `true` (not an object): anything goes.
    let s = schema.as_object()?;
    if let Some(r) = s.get("$ref").and_then(Value::as_str) {
        let name = r
            .strip_prefix("#/$defs/")
            .unwrap_or_else(|| panic!("ref {r}"));
        return invalid(v, &root["$defs"][name], root, path);
    }
    if let Some(t) = s.get("type") {
        let types: Vec<&str> = match t {
            Value::String(t) => vec![t.as_str()],
            Value::Array(a) => a.iter().map(|x| x.as_str().unwrap()).collect(),
            _ => panic!("bad type {t}"),
        };
        let ok = types.iter().any(|t| match *t {
            "null" => v.is_null(),
            "boolean" => v.is_boolean(),
            "string" => v.is_string(),
            "number" => v.is_number(),
            "integer" => v.is_i64() || v.is_u64(),
            "array" => v.is_array(),
            "object" => v.is_object(),
            _ => panic!("bad type {t}"),
        });
        if !ok {
            return Some(format!("{path}: {v} is not {t}"));
        }
    }
    if let Some(c) = s.get("const")
        && !same(v, c)
    {
        return Some(format!("{path}: {v} is not {c}"));
    }
    if let Some(e) = s.get("enum")
        && !e.as_array().unwrap().iter().any(|c| same(v, c))
    {
        return Some(format!("{path}: {v} is not one of {e}"));
    }
    if let Some(n) = v.as_f64() {
        if let Some(m) = s.get("minimum").and_then(Value::as_f64)
            && n < m
        {
            return Some(format!("{path}: {v} is below {m}"));
        }
        if let Some(m) = s.get("exclusiveMinimum").and_then(Value::as_f64)
            && n <= m
        {
            return Some(format!("{path}: {v} is not above {m}"));
        }
        if let Some(m) = s.get("maximum").and_then(Value::as_f64)
            && n > m
        {
            return Some(format!("{path}: {v} is above {m}"));
        }
    }
    if let Some(text) = v.as_str()
        && let Some(n) = s.get("minLength").and_then(Value::as_u64)
        && (text.chars().count() as u64) < n
    {
        return Some(format!("{path}: {v} is shorter than {n}"));
    }
    if let Some(a) = v.as_array() {
        if let Some(n) = s.get("minItems").and_then(Value::as_u64)
            && (a.len() as u64) < n
        {
            return Some(format!("{path}: {} items, fewer than {n}", a.len()));
        }
        if let Some(n) = s.get("maxItems").and_then(Value::as_u64)
            && (a.len() as u64) > n
        {
            return Some(format!("{path}: {} items, more than {n}", a.len()));
        }
        if let Some(items) = s.get("items") {
            for (i, x) in a.iter().enumerate() {
                if let Some(e) = invalid(x, items, root, &format!("{path}[{i}]")) {
                    return Some(e);
                }
            }
        }
    }
    if let Some(o) = v.as_object() {
        let props = s.get("properties").and_then(Value::as_object);
        for k in s
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let k = k.as_str().unwrap();
            if !o.contains_key(k) {
                return Some(format!("{path}: no key {k}"));
            }
        }
        for (k, x) in o {
            match props.and_then(|p| p.get(k)) {
                Some(ps) => {
                    if let Some(e) = invalid(x, ps, root, &format!("{path}.{k}")) {
                        return Some(e);
                    }
                }
                None if s.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    return Some(format!("{path}: unknown key {k}"));
                }
                // T1218: a schema for every key the properties don't name.
                None => {
                    if let Some(ap) = s.get("additionalProperties").filter(|a| a.is_object())
                        && let Some(e) = invalid(x, ap, root, &format!("{path}.{k}"))
                    {
                        return Some(e);
                    }
                }
            }
        }
    }
    if let Some(alts) = s.get("oneOf").and_then(Value::as_array) {
        let errs: Vec<Option<String>> = alts.iter().map(|a| invalid(v, a, root, path)).collect();
        let fits = errs.iter().filter(|e| e.is_none()).count();
        if fits != 1 {
            let why: Vec<String> = errs.into_iter().flatten().collect();
            return Some(format!("{path}: fits {fits} of oneOf ({})", why.join("; ")));
        }
    }
    None
}

/// JSON Schema equality: numbers by value (`0` equals `0.0`).
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

fn schema(name: &str) -> Value {
    let path = workspace_root().join("docs/schema").join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    let s: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        s["$schema"], "https://json-schema.org/draft/2020-12/schema",
        "{name}"
    );
    s
}

fn check_against(v: &Value, s: &Value) -> Option<String> {
    invalid(v, s, s, "$")
}

#[test]
fn validator() {
    let s = json!({
        "$defs": {"f": {"oneOf": [{"type": "number"}, {"enum": ["NaN"]}]}},
        "type": "object",
        "properties": {
            "a": {"type": "integer", "minimum": 1, "maximum": 3},
            "b": {"type": "array", "items": {"$ref": "#/$defs/f"}, "minItems": 2, "maxItems": 2},
            "c": {"type": ["string", "null"], "minLength": 2},
            "d": {"const": 0.0},
        },
        "required": ["a", "b"],
        "additionalProperties": false
    });
    let ok = |v: Value| check_against(&v, &s);
    assert_eq!(ok(json!({"a": 1, "b": [1.5, "NaN"]})), None);
    let above = json!({"type": "number", "exclusiveMinimum": 0});
    assert_eq!(check_against(&json!(1e-300), &above), None);
    for low in [json!(0), json!(-0.0), json!(-1)] {
        assert!(
            check_against(&low, &above)
                .unwrap()
                .ends_with("is not above 0")
        );
    }
    // T1218: `additionalProperties` as a schema checks every other key.
    let map = json!({"type": "object", "properties": {"k": {"type": "string"}},
        "additionalProperties": {"type": "number"}});
    assert_eq!(
        check_against(&json!({"k": "x", "a": 1, "b": 2.5}), &map),
        None
    );
    assert_eq!(
        check_against(&json!({"k": "x", "a": "1"}), &map).unwrap(),
        "$.a: \"1\" is not \"number\""
    );
    assert_eq!(ok(json!({"a": 3, "b": [0, 0], "c": null, "d": 0})), None);
    assert_eq!(ok(json!({"b": [0, 0]})).unwrap(), "$: no key a");
    assert_eq!(ok(json!({"a": 1, "b": [0, 0], "c": "ab"})), None);
    assert_eq!(
        ok(json!({"a": 1, "b": [0, 0], "c": "a"})).unwrap(),
        "$.c: \"a\" is shorter than 2"
    );
    assert_eq!(
        ok(json!({"a": 1.5, "b": [0, 0]})).unwrap(),
        "$.a: 1.5 is not \"integer\""
    );
    assert_eq!(
        ok(json!({"a": 0, "b": [0, 0]})).unwrap(),
        "$.a: 0 is below 1"
    );
    assert_eq!(
        ok(json!({"a": 4, "b": [0, 0]})).unwrap(),
        "$.a: 4 is above 3"
    );
    assert_eq!(
        ok(json!({"a": 1, "b": [0]})).unwrap(),
        "$.b: 1 items, fewer than 2"
    );
    assert_eq!(
        ok(json!({"a": 1, "b": [0, 0, 0]})).unwrap(),
        "$.b: 3 items, more than 2"
    );
    assert!(
        ok(json!({"a": 1, "b": [0, "nan"]}))
            .unwrap()
            .starts_with("$.b[1]: fits 0 of oneOf")
    );
    assert_eq!(
        ok(json!({"a": 1, "b": [0, 0], "c": 1})).unwrap(),
        "$.c: 1 is not [\"string\",\"null\"]"
    );
    assert_eq!(
        ok(json!({"a": 1, "b": [0, 0], "d": 1})).unwrap(),
        "$.d: 1 is not 0.0"
    );
    assert_eq!(
        ok(json!({"a": 1, "b": [0, 0], "e": 1})).unwrap(),
        "$: unknown key e"
    );
    assert_eq!(ok(json!([1])).unwrap(), "$: [1] is not \"object\"");
    // oneOf needs exactly one fit.
    let both = json!({"oneOf": [{"type": "number"}, {"type": "integer"}]});
    assert!(
        check_against(&json!(1), &both)
            .unwrap()
            .contains("fits 2 of oneOf")
    );
    assert_eq!(check_against(&json!(1.5), &both), None);
}

fn volar(dir: &Path, args: &[&str]) -> Value {
    let (v, said) = volar_said(dir, args);
    assert!(said.is_empty(), "{args:?}: {said}");
    v
}

/// The JSON and what stands on stderr.
fn volar_said(dir: &Path, args: &[&str]) -> (Value, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let v = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}"));
    (v, String::from_utf8(out.stderr).unwrap())
}

fn files(ext: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, ext, out);
            } else if p.extension().is_some_and(|x| x == ext) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(&runs_dir(), ext, &mut out);
    walk(&workspace_root().join("tests/data"), ext, &mut out);
    out.sort();
    out
}

/// Mutations of a valid object that must fail: each required key removed,
/// an unknown key added, a string value replaced by a number and a number
/// by a string.
fn assert_mutations_fail(v: &Value, s: &Value, what: &str) {
    let o = v.as_object().unwrap();
    for k in o.keys() {
        let mut m = o.clone();
        m.remove(k);
        let e = check_against(&Value::Object(m), s);
        // Optional keys may go.
        let optional = [
            "controls",
            "limits",
            "wake_cores",
            "split_wings",
            "uneven_joints",
            "turned_fins",
            "lone_halves",
            "reference_doubts",
            "trefftz_slopes",
            "uses",
            "apparent",
            "no_apparent_mass",
            "moved_by_cores",
            "force_options",
            "mesh_decides",
            "idle_fast",
            "extended_polars",
            "no_flap_table",
            "polar_warnings",
            "case_notes",
            "split_wings",
        ];
        if !optional.contains(&k.as_str()) {
            assert!(e.is_some(), "{what}: without {k} still valid");
        }
    }
    let mut m = o.clone();
    m.insert("extra".into(), json!(1));
    assert!(
        check_against(&Value::Object(m), s).is_some(),
        "{what}: extra key"
    );
    for (k, x) in o {
        let wrong = match x {
            Value::String(_) => json!(1),
            Value::Number(_) | Value::Bool(_) => json!("1"),
            Value::Array(_) | Value::Object(_) => json!(true),
            Value::Null => json!([]),
        };
        let mut m = o.clone();
        m.insert(k.clone(), wrong);
        assert!(
            check_against(&Value::Object(m), s).is_some(),
            "{what}: wrong type at {k}"
        );
    }
}

#[test]
fn check_outputs() {
    let s = schema("check.schema.json");
    let (mut loaded, mut errors) = (0, 0);
    for p in files("avl") {
        let dir = p.parent().unwrap();
        let name = p.file_name().unwrap().to_str().unwrap();
        for args in [
            vec!["check", "--json", name],
            vec!["check", "--json", "--controls", "--limits", name],
        ] {
            let v = volar(dir, &args);
            if let Some(e) = check_against(&v, &s) {
                panic!("{}: {args:?}: {e}", p.display());
            }
            match v["status"].as_str() {
                Some("loaded") => loaded += 1,
                _ => errors += 1,
            }
            if loaded == 1 || errors == 1 {
                assert_mutations_fail(&v, &s, name);
            }
        }
    }
    let v = volar(&runs_dir(), &["check", "--json", "missing.avl"]);
    assert_eq!(check_against(&v, &s), None);
    assert!(v["error"]["line"].is_null());
    assert_mutations_fail(&v, &s, "missing.avl");
    // Every summary shape the samples have: a file with a control list.
    let v = volar(
        &runs_dir(),
        &["check", "--json", "--controls", "--limits", "b737.avl"],
    );
    assert!(!v["controls"].as_array().unwrap().is_empty());
    let mut bad = v.clone();
    bad["controls"][0]["bytes"][0] = json!(256);
    assert!(check_against(&bad, &s).unwrap().contains("above 255"));
    let mut bad = v.clone();
    bad["limits"][0]["avl"] = json!("NXMAX");
    assert!(check_against(&bad, &s).is_some());
    let mut bad = v.clone();
    bad["summary"]["iysym"] = json!(2);
    assert!(check_against(&bad, &s).is_some());
    assert!(loaded > 500 && errors > 100, "{loaded} {errors}");
    // T3964: surfaces that meet, in different components.
    let dir =
        std::env::temp_dir().join(format!("volar-schema-split-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    // T3968: and with strips of very different width, one against 1/8.
    let panel = |a: u8, b: u8| {
        let strips = 1 + 7 * a;
        format!("SURFACE\nP{a}\n2 1 {strips} 0\nSECTION\n0 {a} 0 1 0\nSECTION\n0 {b} 0 1 0\n")
    };
    let text = format!("M\n0\n0 0 0\n8 1 8\n0 0 0\n{}{}", panel(0, 1), panel(1, 2));
    std::fs::write(dir.join("split.avl"), text).unwrap();
    let v = volar(&dir, &["check", "--json", "split.avl"]);
    assert_eq!(check_against(&v, &s), None);
    assert_mutations_fail(&v, &s, "split.avl");
    for (at, wrong) in [
        ("/split_wings", json!([])),
        ("/split_wings/0/surfaces", json!(["P0"])),
        ("/split_wings/0/components/1", json!(1.5)),
        ("/split_wings/0/component", json!("1")),
        ("/uneven_joints", json!([])),
        ("/uneven_joints/0/surfaces", json!(["P0"])),
        ("/uneven_joints/0/surfaces", json!(["P0", "P1", "P2"])),
        ("/uneven_joints/0/widths", json!([0.1])),
        ("/uneven_joints/0/strips", json!(0)),
        ("/uneven_joints/0/strips", json!(2.5)),
        ("/uneven_joints/0/widths/0", json!(0)),
        ("/uneven_joints/0/widths/1", json!("1")),
    ] {
        let mut m = v.clone();
        *m.pointer_mut(at).unwrap() = wrong;
        assert!(check_against(&m, &s).is_some(), "{at}");
    }
    // T3967: and the commands that solve say it the same way.
    let want = v["split_wings"].clone();
    std::fs::copy(runs_dir().join("vanilla.run"), dir.join("split.run")).unwrap();
    for (command, name) in [
        ("solve", "solve"),
        ("run", "solve"),
        ("trim", "solve"),
        ("derivs", "derivs"),
        ("shear", "shear"),
        ("modes", "modes"),
    ] {
        let s = schema(&format!("{name}.schema.json"));
        let file = ["split.avl", "split.run"][usize::from(command == "run")];
        let args = [command, "--json", "--quiet", file];
        let v = volar(&dir, &args);
        assert_eq!(v["split_wings"], want, "{command}");
        assert_eq!(check_against(&v, &s), None, "{command}");
        assert_mutations_fail(&v, &s, command);
        let mut m = v.clone();
        m["split_wings"] = json!([]);
        assert!(check_against(&m, &s).is_some(), "{command}");
    }
}

/// T4059: the commands that solve have `reference_doubts` as `volar check` has
/// it, but for the reference point's, and none with the model's own size.
#[test]
fn reference_doubts_of_the_commands_that_solve() {
    let dir = std::env::temp_dir().join(format!("volar-json-size-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = std::fs::read_to_string(runs_dir().join("vanilla.avl")).unwrap();
    std::fs::copy(runs_dir().join("vanilla.run"), dir.join("v.run")).unwrap();
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let own = " 9.0     0.9     10.0";
    assert_eq!(text.matches(own).count(), 1);
    for (size, count) in [(own, 0), ("4 0.9 10", 1), ("4 0.9 5", 2), ("900 9 100", 1)] {
        std::fs::write(dir.join("v.avl"), text.replace(own, size)).unwrap();
        let want = volar(&dir, &["check", "--json", "v.avl"]);
        let want = want.get("reference_doubts");
        let counted = want.and_then(Value::as_array).map_or(0, Vec::len);
        assert_eq!(counted, count, "{size}");
        for (command, name) in [
            ("solve", "solve"),
            ("run", "solve"),
            ("trim", "solve"),
            ("derivs", "derivs"),
            ("shear", "shear"),
            ("modes", "modes"),
        ] {
            let s = schema(&format!("{name}.schema.json"));
            let file = ["v.avl", "v.run"][usize::from(command == "run")];
            let v = volar(&dir, &[command, "--json", "--quiet", file]);
            assert_eq!(v.get("reference_doubts"), want, "{command}, {size}");
            assert_eq!(check_against(&v, &s), None, "{command}");
            if count == 0 {
                continue;
            }
            for (at, wrong) in [
                ("/reference_doubts", json!([])),
                ("/reference_doubts/0/values", json!([])),
                ("/reference_doubts/0/values/0", json!("Xref")),
                ("/reference_doubts/0/message", json!(1)),
                ("/reference_doubts/0", json!({"values": ["Sref"]})),
            ] {
                let mut m = v.clone();
                *m.pointer_mut(at).unwrap() = wrong;
                assert!(check_against(&m, &s).is_some(), "{command}: {at}");
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mass_outputs() {
    let s = schema("mass.schema.json");
    let mut n = 0;
    for p in files("mass") {
        let dir = p.parent().unwrap();
        let name = p.file_name().unwrap().to_str().unwrap();
        let v = volar(dir, &["mass", "--json", name]);
        if let Some(e) = check_against(&v, &s) {
            panic!("{}: {e}", p.display());
        }
        if n == 0 {
            assert_mutations_fail(&v, &s, name);
        }
        n += 1;
    }
    assert!(n >= 50, "{n}");
    // T3117: with the apparent mass.
    let v = volar(&runs_dir(), &["mass", "--json", "--apparent", "bd.mass"]);
    assert_eq!(check_against(&v, &s), None);
    assert_mutations_fail(&v, &s, "bd.mass --apparent");
    let v = volar(&runs_dir(), &["mass", "--json", "missing.mass"]);
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["status"], "error");
    assert_mutations_fail(&v, &s, "missing.mass");
    let v = volar(&runs_dir(), &["mass", "--json", "plane.mass"]);
    let mut bad = v.clone();
    bad["cg"] = json!([0.0, 0.0]);
    assert!(check_against(&bad, &s).unwrap().contains("fewer than 3"));
    let mut bad = v.clone();
    bad["units"]["length"]["name_bytes"] = json!(["f"]);
    assert!(check_against(&bad, &s).is_some());
    // T3935: a row with the inertias of no body, and such a run case.
    assert!(v.get("odd_inertias").is_none());
    let dir = std::env::temp_dir().join(format!("volar-json-odd-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("plane.avl"), dir.join("plane.avl")).unwrap();
    std::fs::write(dir.join("plane.mass"), "1 -999 0 0 1 9 1\n").unwrap();
    let run = std::fs::read_to_string(runs_dir().join("plane.run")).unwrap();
    let run = run.replace("2.09500", "9.00000");
    // T3938: and a center of gravity far outside the airplane.
    let run = run.replacen(" X_cg ", " X_cg = 999 ! ", 1);
    std::fs::write(dir.join("plane.run"), run).unwrap();
    let odd = volar(&dir, &["mass", "--json", "plane.mass"]);
    assert_eq!(odd["odd_inertias"][0]["line"], 1);
    let all = volar(&dir, &["check", "--json", "plane.avl"]);
    assert_eq!(all["run"]["odd_inertias"][0]["case"], 1);
    assert_eq!(all["mass"]["odd_inertias"], odd["odd_inertias"]);
    let of_check = schema("check.schema.json");
    for (v, s, at) in [
        (&odd, &s, "/odd_inertias"),
        (&all, &of_check, "/mass/odd_inertias"),
        (&all, &of_check, "/run/odd_inertias"),
        (&all, &of_check, "/run/far_centers"),
    ] {
        assert_eq!(check_against(v, s), None, "{at}");
        for wrong in [json!([]), json!(["a"]), json!([{"line": 1}]), json!(null)] {
            let mut m = v.clone();
            *m.pointer_mut(at).unwrap() = wrong.clone();
            assert!(check_against(&m, s).is_some(), "{at} {wrong}");
        }
    }
    assert!(all["mass"]["far_center"].is_string());
    for wrong in [json!(""), json!(null), json!([])] {
        let mut m = all.clone();
        m["mass"]["far_center"] = wrong.clone();
        assert!(check_against(&m, &of_check).is_some(), "{wrong}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
    let mut bad = v.clone();
    bad["units"]["length"]["name_bytes"] = json!([1.5]);
    assert!(check_against(&bad, &s).is_some());
    let mut bad = v.clone();
    bad["derived_units"]
        .as_object_mut()
        .unwrap()
        .remove("force");
    assert!(check_against(&bad, &s).unwrap().contains("no key force"));
}

#[test]
fn runcases_outputs() {
    let s = schema("runcases.schema.json");
    let mut n = 0;
    for dir in [runs_dir(), workspace_root().join("tests/data/run-bytes")] {
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|f| f.ends_with(".run"))
            .filter(|f| dir.join(f.replace(".run", ".avl")).is_file())
            .collect();
        names.sort();
        for name in names {
            let v = volar(&dir, &["runcases", "--json", &name]);
            if let Some(e) = check_against(&v, &s) {
                panic!("{name}: {e}");
            }
            if n == 0 {
                assert_mutations_fail(&v, &s, &name);
            }
            n += 1;
        }
    }
    assert_eq!(n, 28);
    let v = volar(&runs_dir(), &["runcases", "--json", "missing.run"]);
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["status"], "error");
    assert_mutations_fail(&v, &s, "missing.run");
    let v = volar(&runs_dir(), &["runcases", "--json", "b737.run"]);
    for (ptr, wrong) in [
        ("/cases/0/number", json!(0)),
        ("/cases/0/number", json!(26)),
        ("/cases/0/parameters/0/value", json!("nan")),
        ("/cases/0/parameters/0/value", json!(null)),
        ("/cases/0/variables/0/value", json!("x")),
        ("/cases/0/variables/0/constraint", json!(3)),
        ("/cases/0/title", json!(1)),
        ("/status", json!("loaded")),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap() = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    let mut bad = v.clone();
    bad["cases"][0]["parameters"].as_array_mut().unwrap().pop();
    assert!(check_against(&bad, &s).unwrap().contains("fewer than 30"));
    let mut ok = v.clone();
    ok["cases"][0]["variables"][0]["value"] = json!(null);
    ok["cases"][0]["variables"][0]["constraint"] = json!(null);
    ok["cases"][0]["parameters"][0]["value"] = json!("-Infinity");
    assert_eq!(check_against(&ok, &s), None);
}

#[test]
fn geometry_outputs() {
    let s = schema("geometry.schema.json");
    let dir = runs_dir();
    let mut n = 0;
    for p in files("avl")
        .into_iter()
        .filter(|p| p.parent() == Some(dir.as_path()))
    {
        let bytes = std::fs::read(&p).unwrap();
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, &dir) else {
            continue;
        };
        let Ok(mesh) = volar_geom::mesh::Mesh::from_avl(&file, &dir, latin1) else {
            continue;
        };
        let v = volar_geom::json::to_value(&mesh);
        if let Some(e) = check_against(&v, &s) {
            panic!("{}: {e}", p.display());
        }
        n += 1;
    }
    assert_eq!(n, 55);
    // Mutations deep in the document.
    let bytes = std::fs::read(dir.join("vanilla.avl")).unwrap();
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, &dir, false).unwrap();
    let v = volar_geom::json::to_value(&mesh);
    assert_mutations_fail(&v, &s, "vanilla geometry");
    for (ptr, wrong) in [
        ("/mesh/vortices/0/center", json!([0.0, 0.0])),
        ("/mesh/vortices/0/center/0", json!("nan")),
        ("/mesh/vortices/0/component", json!(1.5)),
        ("/mesh/strips/0/polar", json!([0.0, 0.0, 0.0, 0.0, 0.0])),
        ("/mesh/strips/0/surface", json!(-1)),
        ("/mesh/surfaces/0/name", json!(null)),
        ("/mesh/surfaces/0/name", json!(1.0)),
        ("/schema", json!(2)),
        ("/axes", json!("x fwd")),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap() = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    let mut ok = v.clone();
    *ok.pointer_mut("/mesh/vortices/0/center/0").unwrap() = json!("-Infinity");
    *ok.pointer_mut("/mesh/surfaces/0/name").unwrap() = json!("NaN");
    assert_eq!(check_against(&ok, &s), None);
    let mut bad = v.clone();
    bad["mesh"]["vortices"][0]
        .as_object_mut()
        .unwrap()
        .remove("dx");
    assert!(check_against(&bad, &s).unwrap().ends_with("no key dx"));
}

/// Every property of `s`, with its path, that has no `description`.
fn undescribed(s: &Value, path: &str, out: &mut Vec<String>) {
    let Some(o) = s.as_object() else { return };
    for (k, v) in o {
        if k == "properties" {
            for (name, p) in v.as_object().unwrap() {
                if p["description"].as_str().is_none_or(str::is_empty) {
                    out.push(format!("{path}/{name}"));
                }
            }
        }
        undescribed(v, &format!("{path}/{k}"), out);
    }
}

/// T3113: a surface without vortex elements has `chordwise` 0, and an image
/// the place of its surface.
#[test]
fn a_surface_without_vortex_elements_fits() {
    let s = schema("solve.schema.json");
    let avl = workspace_root().join("tests/data/empty-strips/tail-last.avl");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(["solve", "--json"])
        .arg(avl)
        .output()
        .unwrap();
    let mut v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(invalid(&v, &s, &s, ""), None);
    let list = v["cases"][0]["surfaces"].as_array().unwrap().iter();
    let seen: Vec<_> = list.map(|s| (&s["chordwise"], &s["image_of"])).collect();
    let null = &Value::Null;
    let want = [(&json!(4), null), (&json!(4), &json!(0)), (&json!(0), null)];
    assert_eq!(seen, want);
    for bad in [json!(-1), json!("Wing"), json!(0.5)] {
        v["cases"][0]["surfaces"][1]["image_of"] = bad;
        assert!(invalid(&v, &s, &s, "").is_some());
    }
}

/// T2878: VS Code shows a field's `description` when the mouse is on it in
/// a saved answer: every field of `solve.schema.json` has one.
#[test]
fn solve_fields_are_described() {
    let mut s = schema("solve.schema.json");
    let mut out = Vec::new();
    undescribed(&s, "", &mut out);
    assert_eq!(out, Vec::<String>::new());
    // The check finds one that is gone, however deep.
    s["$defs"]["totals"]["properties"]["CX"]
        .as_object_mut()
        .unwrap()
        .remove("description");
    undescribed(&s, "", &mut out);
    assert_eq!(out, ["/$defs/totals/CX"]);
}

/// T2879: every field of `derivs.schema.json` and `modes.schema.json` has a
/// description too.
#[test]
fn derivs_and_modes_fields_are_described() {
    for (file, gone) in [
        ("derivs.schema.json", ["st_derivatives", "Cnr"]),
        ("modes.schema.json", ["mode", "damping_ratio"]),
    ] {
        let mut s = schema(file);
        let mut out = Vec::new();
        undescribed(&s, "", &mut out);
        assert_eq!(out, Vec::<String>::new(), "{file}");
        let [def, key] = gone;
        s["$defs"][def]["properties"][key]
            .as_object_mut()
            .unwrap()
            .remove("description");
        undescribed(&s, "", &mut out);
        assert_eq!(out, [format!("/$defs/{def}/{key}")], "{file}");
    }
}

/// Every property anywhere in `s`, in lists of alternatives too, that no
/// `description` tells of: neither its own nor that of the `$defs` entry it is.
/// A top-level alternative may narrow a property that the file itself describes.
fn unexplained(s: &Value) -> Vec<String> {
    fn told(root: &Value, p: &Value) -> bool {
        let own = p["description"].as_str().is_some_and(|d| !d.is_empty());
        let entry = p["$ref"].as_str().and_then(|r| r.strip_prefix('#'));
        own || entry.is_some_and(|r| told(root, root.pointer(r).unwrap()))
    }
    fn walk(root: &Value, s: &Value, path: &str, out: &mut Vec<String>) {
        if let Some(list) = s.as_array() {
            for (i, v) in list.iter().enumerate() {
                walk(root, v, &format!("{path}/{i}"), out);
            }
        }
        let Some(o) = s.as_object() else { return };
        for (k, v) in o {
            if k == "properties" {
                let narrows = path.starts_with("/oneOf/") && path.matches('/').count() == 2;
                for (name, p) in v.as_object().unwrap() {
                    let main = &root["properties"][name];
                    if !(told(root, p) || narrows && told(root, main)) {
                        out.push(format!("{path}/{name}"));
                    }
                }
            }
            walk(root, v, &format!("{path}/{k}"), out);
        }
    }
    let mut out = Vec::new();
    walk(s, s, "", &mut out);
    out
}

/// T3142, T3836, T3837: so has every field of every file.
#[test]
fn the_answers_fields_are_described() {
    let mut seen = 0;
    for f in std::fs::read_dir(workspace_root().join("docs/schema")).unwrap() {
        let name = f.unwrap().file_name().into_string().unwrap();
        let s = schema(&name);
        let out = unexplained(&s);
        assert_eq!(out, Vec::<String>::new(), "{name}");
        seen += 1;
    }
    assert!(seen >= 29, "{seen}");
    // The check finds one that is gone: in an alternative, and in an entry that
    // others point to.
    let mut s = schema("stall.schema.json");
    let peak = &mut s["$defs"]["CLmax"]["oneOf"][0]["properties"]["CL"];
    peak.as_object_mut().unwrap().remove("description");
    assert_eq!(unexplained(&s), ["/$defs/CLmax/oneOf/0/CL"]);
    let mut s = schema("bode.schema.json");
    let entry = s["$defs"]["decibels"].as_object_mut().unwrap();
    entry.remove("description");
    let out = unexplained(&s);
    assert!(out.iter().any(|p| p.ends_with("/peak_db")), "{out:?}");
}

/// T3836: what the descriptions say of the masses' units and signs, against the
/// lines of a mass file, and of a run case that gives no parameter.
#[test]
fn the_files_descriptions_hold() {
    let f = |v: &Value| v.as_f64().unwrap();
    let near = |a: &Value, b: f64, what: &str| {
        assert!(
            (f(a) - b).abs() < 1e-12 * (1.0 + b.abs()),
            "{what}: {a} {b}"
        );
    };
    let dir = std::env::temp_dir().join(format!("volar-told-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let avl = "a\n0\n0 0 0\n1 1 1\n0.25 0 -3\nSURFACE\nWing\n2 1 2 1\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";
    std::fs::write(dir.join("a.avl"), avl).unwrap();
    let head = "Lunit = 0.5 m\nMunit = 2.0 kg\nTunit = 4.0 s\ng = 9.5 m/s^2\n";
    let items = [[3.0, 1.0, 2.0, -1.0], [1.0, -3.0, 0.5, 4.0]];
    let lines: String = (items.iter())
        .map(|m| format!("{} {} {} {} 0 0 0\n", m[0], m[1], m[2], m[3]))
        .collect();
    std::fs::write(dir.join("a.mass"), format!("{head}{lines}")).unwrap();
    let mass = volar(&dir, &["mass", "a.mass", "--json"]);
    let units = &mass["units"];
    assert_eq!(units["length"]["name"], "m");
    near(&units["gravity"]["value"], 9.5, "g");
    assert_eq!(
        (f(&units["density"]["value"]), &units["density"]["name"]),
        (1.0, &json!("Munit/Lunit^3"))
    );
    let (l, m, t) = (0.5, 2.0, 4.0_f64);
    let derived = [
        ("acceleration", l / (t * t)),
        ("area", l * l),
        ("density", m / (l * l * l)),
        ("force", m * l / (t * t)),
        ("inertia", m * l * l),
        ("velocity", l / t),
    ];
    let said = &schema("mass.schema.json")["$defs"]["loaded"]["properties"];
    let told = &said["derived_units"]["properties"];
    for (key, value) in derived {
        near(&mass["derived_units"][key]["value"], value, key);
        assert!(told[key]["description"].as_str().unwrap().contains("Lunit"));
    }
    let total: f64 = items.iter().map(|m| m[0]).sum();
    near(&mass["mass"], m * total, "mass");
    let mean = |k: usize| items.iter().map(|m| m[0] * m[k]).sum::<f64>() / total;
    let sum = |i: usize, j: usize| -> f64 {
        items
            .iter()
            .map(|m| m[0] * (m[i] - mean(i)) * (m[j] - mean(j)))
            .sum::<f64>()
    };
    let i = m * l * l;
    let inertia = &mass["inertia"];
    for (k, key) in ["ixx", "iyy", "izz"].iter().enumerate() {
        near(&mass["cg"][k], l * mean(k + 1), "cg");
        let others: f64 = (1..=3).filter(|&n| n != k + 1).map(|n| sum(n, n)).sum();
        near(&inertia[key], i * others, key);
    }
    // The products as in the file, not AVL's tensor.
    for (key, a, b) in [("ixy", 1, 2), ("ixz", 1, 3), ("iyz", 2, 3)] {
        assert!(sum(a, b).abs() > 1.0);
        near(&inertia[key], i * sum(a, b), key);
    }
    // The reference point stays in the .avl file's own unit.
    assert_eq!(mass["reference_point"], json!([0.25, 0.0, -3.0]));

    // A case of a header alone: no constraint, and every parameter 0.
    let text = " ---------------------------------------------\n Run case  1:  bare\n\n alpha -> CL = 0.5\n";
    std::fs::write(dir.join("a.run"), text).unwrap();
    let case = &volar(&dir, &["runcases", "a.run", "--json"])["cases"][0];
    let bare = |v: &Value| (v["constraint"].clone(), v["value"].clone());
    assert_eq!(bare(&case["variables"][0]), (json!("CL"), json!(0.5)));
    assert_eq!(
        bare(&case["variables"][1]),
        (Value::Null, Value::Null),
        "{case}"
    );
    let parameters = case["parameters"].as_array().unwrap();
    assert_eq!(parameters.len(), 30);
    assert!(
        parameters
            .iter()
            .all(|p| f(&p["value"]) == 0.0 && p["given"] == false),
        "{parameters:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3837: what the descriptions of `geometry.schema.json` say of images, edges,
/// slopes, areas and angles, on the mesh of every sample that loads.
#[test]
fn the_geometrys_descriptions_hold() {
    let dir = runs_dir();
    let (mut images, mut no_wake, mut hinged) = (0, 0, 0);
    for p in files("avl") {
        if p.parent() != Some(dir.as_path()) {
            continue;
        }
        let bytes = std::fs::read(&p).unwrap();
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, &dir) else {
            continue;
        };
        let Ok(m) = volar_geom::mesh::Mesh::from_avl(&file, &dir, latin1) else {
            continue;
        };
        let at = p.display();
        let near = |a: f64, b: f64, what: &str| {
            assert!(
                (a - b).abs() <= 1e-12 * (1.0 + b.abs()),
                "{at} {what}: {a} {b}"
            );
        };
        for (i, s) in m.surfaces.iter().enumerate() {
            let strips = &m.strips[s.first_strip..s.first_strip + s.n_span];
            let area: f64 = strips.iter().map(|t| t.width * t.chord).sum();
            let width: f64 = strips.iter().map(|t| t.width).sum();
            near(s.area, area, "area");
            near(s.mean_chord * width, area, "mean chord");
            assert_eq!(s.reflected, s.name.ends_with("(YDUP)"), "{at} {}", s.name);
            for t in strips {
                assert_eq!((t.surface, t.n_vortices), (i, s.n_chord));
                assert_eq!(t.viscous, t.polar[3] != 0.0);
                // The leading edge's slope from the left edge to the right one.
                near(t.tan_le * t.width, t.le_right.x - t.le_left.x, "tan_le");
                let dx = t.le_right.x + t.chord_right - t.le_left.x - t.chord_left;
                near(
                    t.tan_te * t.width,
                    if s.reflected { 0.0 } else { dx },
                    "tan_te",
                );
                assert!(t.incidence.abs() < 1.0, "radians");
                let elements = &m.vortices[t.first_vortex..t.first_vortex + t.n_vortices];
                let (Some(first), Some(last)) = (elements.first(), elements.last()) else {
                    continue;
                };
                near(elements.iter().map(|v| v.dx).sum(), t.chord, "dx");
                let q = t.reference_point;
                near(
                    q.x,
                    0.75 * first.center.x + 0.25 * last.center.x,
                    "quarter chord",
                );
                near(q.y, t.le.y, "its middle");
                // From left to right, and the normal square to it.
                let (y, z) = (t.le_right.y - t.le_left.y, t.le_right.z - t.le_left.z);
                assert!(t.spanwise.y * y + t.spanwise.z * z > 0.0, "{at}");
                let square = t.trefftz_normal_y * y + t.trefftz_normal_z * z;
                near(square, 0.0, "strip normal");
                for v in elements {
                    assert_eq!(v.component, s.component);
                    assert_eq!(v.enforce_flow_tangency, s.sheds_wake);
                }
                no_wake += usize::from(!s.sheds_wake);
                for (n, h) in t.hinges.iter().enumerate() {
                    let turns = elements.iter().any(|v| v.control_gain[n] != 0.0);
                    let a = h.axis;
                    let length = (a.x * a.x + a.y * a.y + a.z * a.z).sqrt();
                    if turns {
                        near(length, 1.0, "hinge axis");
                        near(h.point.y, t.le.y, "hinge point");
                        hinged += 1;
                    } else if length == 0.0 {
                        assert_eq!(h.duplicate_sign, 0.0);
                    }
                }
            }
            if !s.reflected {
                continue;
            }
            // The image stands right after its original.
            images += 1;
            let o = &m.surfaces[i - 1];
            assert_eq!(s.component, o.component);
            let plane = strips[0].le.y + m.strips[o.first_strip].le.y;
            for (t, u) in strips.iter().zip(&m.strips[o.first_strip..]) {
                near(t.le_left.y, plane - u.le_right.y, "left is right");
                near(t.le_right.y, plane - u.le_left.y, "right is left");
                near(t.chord_left, u.chord_right, "chord");
                for (h, k) in t.hinges.iter().zip(&u.hinges) {
                    assert_eq!(h.duplicate_sign, k.duplicate_sign);
                }
            }
        }
        let nodes: usize = m
            .bodies
            .iter()
            .map(|b| b.n_nodes + usize::from(b.stray_after))
            .sum();
        assert_eq!(nodes, m.body_nodes.len(), "{at}");
        for b in &m.bodies {
            let line = &m.body_nodes[b.first_node..b.first_node + b.n_nodes];
            near(
                b.length,
                line[line.len() - 1].point.x - line[0].point.x,
                "length",
            );
        }
    }
    assert_eq!((images, no_wake, hinged), (82, 5, 2885));
}

/// T3142: what the descriptions say of signs, units and sums, against solved
/// states of vanilla (at sideslip) and b737.
#[test]
fn the_answers_descriptions_hold() {
    let runs = runs_dir();
    let get = |args: &[&str]| -> Value {
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c
            .current_dir(&runs)
            .args(args)
            .args(["--json", "-q"])
            .output();
        serde_json::from_slice(&out.unwrap().stdout).unwrap()
    };
    let near = |a: &Value, b: f64, what: &str| {
        let a = a.as_f64().unwrap();
        assert!((a - b).abs() < 1e-12 * (1.0 + b.abs()), "{what}: {a} {b}");
    };
    let f = |v: &Value| v.as_f64().unwrap();
    // The grid's own signs, the other way round from the listings', and radians.
    let grid = get(&[
        "grid",
        "vanilla.avl",
        "--vary",
        "beta=2:4:2",
        "--printed-moments",
    ]);
    let row = &grid["rows"][1];
    near(&row["beta"], 4.0_f64.to_radians(), "beta");
    let (out, printed) = (&row["outputs"], &row["printed_moments"]);
    for (own, avl) in [("Cl", "Cl_std"), ("Cn", "Cn_std")] {
        assert!(f(&out[own]).abs() > 1e-4);
        near(&out[own], -f(&printed[avl]), own);
    }
    // A wind from the right pushes to the left and lifts the right wing.
    assert!(f(&out["CY"]) < 0.0 && f(&out["Cl"]) > 0.0, "{out}");
    let said = &schema("grid.schema.json")["$defs"]["outputs"]["properties"];
    for (key, words) in [
        ("Cl", "right wing up"),
        ("Cn", "nose left"),
        ("CY", "to the right"),
    ] {
        assert!(said[key]["description"].as_str().unwrap().contains(words));
    }
    // The hinge moment, and the loads' sums.
    let hinge = &get(&["hinge", "b737.avl"])["cases"][0];
    let q = 0.5 * f(&hinge["density"]) * f(&hinge["velocity"]).powi(2);
    for h in hinge["hinges"].as_array().unwrap() {
        let m = f(&h["chinge"]) * q * f(&hinge["Sref"]) * f(&hinge["Cref"]);
        near(&h["moment"], m, "hinge moment");
    }
    let loads = get(&["loads", "vanilla.avl", "--resultant", "--q", "3"]);
    near(&loads["q"], 3.0, "q");
    for k in 0..3 {
        let sum: f64 = loads["loads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| f(&l["force"][k]))
            .sum();
        near(&loads["resultant"]["total"]["force"][k], sum, "force");
    }
    // The shear's station y and its ends, and the survey's speeds.
    let shear = &get(&["shear", "vanilla.avl"])["cases"][0];
    let wing = &shear["surfaces"][0];
    let y: Vec<f64> = wing["stations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| f(&s["y"]))
        .collect();
    assert_eq!(
        (y[0], y[y.len() - 1]),
        (f(&wing["y_min"]), f(&wing["y_max"]))
    );
    assert!((y[y.len() - 1] - 1.0).abs() < 1e-6, "{y:?}");
    let survey = get(&[
        "survey",
        "vanilla.avl",
        "--line=2,0,0.5:6,0,0.5:2",
        "--mach",
        "0.3",
    ]);
    for p in survey["points"].as_array().unwrap() {
        let v: Vec<f64> = p["velocity"].as_array().unwrap().iter().map(f).collect();
        let speed = v.iter().map(|x| x * x).sum::<f64>().sqrt();
        near(&p["speed"], speed, "speed");
        near(&p["Mach"], 0.3 * speed, "Mach");
        near(&p["cp0"], 1.0 - speed * speed, "cp0");
        near(&p["alpha"], v[2].atan2(v[0]).to_degrees(), "alpha");
    }
}

/// A folder of its own with `files` of the samples in it.
fn samples(tag: &str, files: &[&str]) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("volar-schema-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    dir
}

/// T2879: what the descriptions of `derivs.schema.json` say each derivative
/// is of, about which axes and per which unit, against the differences of
/// solved states beside vanilla's at 5 degrees of angle of attack and 3 of
/// sideslip, with every control set directly.
#[test]
fn derivs_descriptions_hold() {
    let s = schema("derivs.schema.json");
    let text = |def: &str, key: &str| {
        let d = &s["$defs"][def]["properties"][key]["description"];
        d.as_str().unwrap().to_string()
    };
    let dir = samples("derivs", &["vanilla.avl"]);
    let run = std::fs::read_to_string(runs_dir().join("vanilla.run"))
        .unwrap()
        .replace("\r\n", "\n");
    // The first run case, `direct` its constraints: alpha, beta, the rates
    // about the stability axes (as OPER takes them) and the controls.
    let write = |file: &str, state: [f64; 5], flap: f64, aileron: f64| {
        let mut set = 0;
        let values = ["alpha", "beta", "pb/2V", "qc/2V", "rb/2V"]
            .iter()
            .zip(state);
        let lines: Vec<String> = run
            .lines()
            .scan(0, |cases, l| {
                *cases += usize::from(l.contains("Run case"));
                (*cases < 2).then(|| {
                    let Some((name, _)) = l.split_once("->") else {
                        return l.to_string();
                    };
                    let name = name.trim();
                    let value = values.clone().find(|(n, _)| **n == name);
                    set += 1;
                    let value = value.map_or(0.5, |(_, v)| v)
                        + match name {
                            "flap" => flap,
                            "aileron" => aileron,
                            _ => 0.0,
                        };
                    format!(" {name:<12} ->  {name:<11} = {value:?}")
                })
            })
            .collect();
        assert!(set >= 8, "{set}");
        std::fs::write(dir.join(file), lines.join("\n") + "\n").unwrap();
    };
    let (alpha, beta) = (5.0_f64, 3.0_f64);
    let totals = |state: [f64; 5], flap: f64, aileron: f64| {
        write("beside.run", state, flap, aileron);
        let v = volar(
            &dir,
            &[
                "solve",
                "vanilla.avl",
                "--json",
                "--run",
                "beside.run",
                "-q",
            ],
        );
        let c = &v["cases"][0];
        let f = |k: &str| c["state"][k].as_f64().unwrap();
        for (k, want) in ["alpha", "beta", "p'b/2V", "qc/2V", "r'b/2V"]
            .iter()
            .zip(state)
        {
            assert!((f(k) - want).abs() < 1e-9, "{k}: {} {want}", f(k));
        }
        c["totals"].clone()
    };
    write("at.run", [alpha, beta, 0.0, 0.0, 0.0], 0.0, 0.0);
    let derivs = |more: &[&str]| {
        let args = ["derivs", "vanilla.avl", "--json", "--run", "at.run", "-q"];
        let v = volar(&dir, &[&args[..], more].concat());
        assert_eq!(check_against(&v, &s), None);
        v["cases"][0].clone()
    };
    let near = |a: &Value, b: f64, what: &str| {
        let a = a.as_f64().unwrap();
        assert!((a - b).abs() < 1e-7 * (1.0 + a.abs()), "{what}: {a} {b}");
    };
    let h = 1e-4;
    // The central difference of a total, by its key, between the states `at`
    // the steps `h` and `-h`.
    let slope = |at: &dyn Fn(f64) -> Value| {
        let (up, down) = (at(h), at(-h));
        move |key: &str| {
            let f = |t: &Value| t[key].as_f64().unwrap_or_else(|| panic!("{key}"));
            (f(&up) - f(&down)) / (2.0 * h)
        }
    };
    let (sa, ca) = alpha.to_radians().sin_cos();
    let rates = |p: f64, q: f64, r: f64| totals([alpha, beta, p, q, r], 0.0, 0.0);

    let (st, sm) = (derivs(&[]), derivs(&["--mixed"]));
    for (letter, unit, at) in [
        (
            "a",
            "per radian of angle of attack",
            &(|e: f64| totals([alpha + e.to_degrees(), beta, 0.0, 0.0, 0.0], 0.0, 0.0))
                as &dyn Fn(f64) -> Value,
        ),
        ("b", "per radian of sideslip", &|e| {
            totals([alpha, beta + e.to_degrees(), 0.0, 0.0, 0.0], 0.0, 0.0)
        }),
        ("p", "per unit of p'b/2V", &|e| rates(e, 0.0, 0.0)),
        ("q", "per unit of qc/2V", &|e| rates(0.0, e, 0.0)),
        ("r", "per unit of r'b/2V", &|e| rates(0.0, 0.0, e)),
    ] {
        let d = slope(at);
        for c in ["CL", "CY", "CD", "Cl", "Cm", "Cn"] {
            let key = format!("{c}{letter}");
            let words = text("st_derivatives", &key);
            assert!(words.contains(unit), "{key}: {words}");
            let turned = c == "Cl" || c == "Cn";
            assert_eq!(words.contains("SM: the body"), turned, "{key}");
            let of = if turned { format!("{c}'") } else { c.into() };
            near(&st["derivatives"][&key], d(&of), &format!("ST {key}"));
            near(&sm["derivatives"][&key], d(c), &format!("SM {key}"));
        }
    }

    // Velocities along the body axes with the dynamic pressure held: the
    // coefficients of the new direction times the new speed squared.
    let sb = derivs(&["--body"]);
    let wind = [
        ca * beta.to_radians().cos(),
        beta.to_radians().sin(),
        sa * beta.to_radians().cos(),
    ];
    let moving = |i: usize, e: f64| {
        let mut v = wind;
        v[i] += e;
        let square = v.iter().map(|x| x * x).sum::<f64>();
        let a = v[2].atan2(v[0]).to_degrees();
        let b = (v[1] / square.sqrt()).asin().to_degrees();
        let mut t = totals([a, b, 0.0, 0.0, 0.0], 0.0, 0.0);
        for (_, x) in t.as_object_mut().unwrap() {
            *x = json!(x.as_f64().unwrap() * square);
        }
        t
    };
    for (letter, unit, at) in [
        (
            "u",
            "the airplane's velocity forward, the dynamic pressure of the coefficient held",
            &(|e: f64| moving(0, e)) as &dyn Fn(f64) -> Value,
        ),
        ("v", "the airplane's velocity to the right", &|e| {
            moving(1, e)
        }),
        ("w", "the airplane's velocity down", &|e| moving(2, e)),
        ("p", "the roll rate about the body x axis", &|e| {
            rates(e * ca, 0.0, -e * sa)
        }),
        ("q", "the pitch rate", &|e| rates(0.0, e, 0.0)),
        ("r", "the yaw rate about the body z axis", &|e| {
            rates(e * sa, 0.0, e * ca)
        }),
    ] {
        let d = slope(at);
        for c in ["CX", "CY", "CZ", "Cl", "Cm", "Cn"] {
            let key = format!("{c}{letter}");
            let words = text("sb_derivatives", &key);
            assert!(words.contains(unit), "{key}: {words}");
            near(&sb["derivatives"][&key], d(c), &format!("SB {key}"));
        }
    }

    // The controls, per degree.
    let still = [alpha, beta, 0.0, 0.0, 0.0];
    for (name, at) in [
        (
            "flap",
            &(|e: f64| totals(still, e, 0.0)) as &dyn Fn(f64) -> Value,
        ),
        ("aileron", &|e| totals(still, 0.0, e)),
    ] {
        let d = slope(at);
        for (case, def, keys) in [
            (&st, "st_variable", "CL CY CD Cl' Cm Cn' CDff e"),
            (&sm, "st_variable", "CL CY CD Cl Cm Cn CDff e"),
            (&sb, "sb_variable", "CX CY CZ Cl Cm Cn"),
        ] {
            let list = case["controls"].as_array().unwrap();
            let x = list.iter().find(|x| x["name"] == name).unwrap();
            for of in keys.split_whitespace() {
                let key = of.trim_end_matches('\'');
                let words = text(def, key);
                assert!(words.contains("per degree of a control"), "{key}: {words}");
                near(&x[key], d(of), &format!("{name} {def} {of}"));
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2879: what the descriptions of `modes.schema.json` say of the states'
/// directions and units holds for plane's matrices and modes. Without its
/// mass file, so that the side force's row has no apparent mass.
#[test]
fn modes_descriptions_hold() {
    let s = schema("modes.schema.json");
    let text = |def: &str, key: &str| {
        let d = &s["$defs"][def]["properties"][key]["description"];
        d.as_str().unwrap().to_string()
    };
    let dir = samples("modes", &["plane.avl", "plane.run"]);
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let path = f.unwrap().path();
        if path.extension().is_some_and(|e| e == "dat") {
            std::fs::copy(&path, dir.join(path.file_name().unwrap())).unwrap();
        }
    }
    let v = volar(
        &dir,
        &[
            "modes",
            "plane.avl",
            "--json",
            "-q",
            "--system",
            "plane.sys",
        ],
    );
    assert_eq!(check_against(&v, &s), None);
    let c = &v["cases"][0];
    let m = &c["matrices"];
    let at = |list: &Value, name: &str| {
        let list = list.as_array().unwrap();
        list.iter().position(|x| x == name).unwrap()
    };
    let a = |row: &str, column: &str| {
        m["a"][at(&m["states"], row)][at(&m["states"], column)]
            .as_f64()
            .unwrap()
    };
    let near = |a: f64, b: f64, what: &str| {
        assert!((a - b).abs() < 1e-9 * (1.0 + a.abs()), "{what}: {a} {b}");
    };
    let words = text("component", "state");
    for part in [
        "u (aft)",
        "v (right)",
        "w (up)",
        "p (about the aft axis: right wing up)",
        "q (nose up)",
        "r (about the axis up: nose left)",
        "phi (right wing down)",
        "the (nose up)",
        "psi (nose right)",
        "x (aft)",
        "y (right)",
        "z (up)",
    ] {
        assert!(words.contains(part), "{part}: {words}");
    }
    // Level flight: the positions move with the velocities, right wing up
    // takes bank off, nose up climbs and nose right goes right at V.
    let speed = c["state"]["velocity"].as_f64().unwrap();
    for (row, column, want) in [
        ("x", "u", 1.0),
        ("y", "v", 1.0),
        ("z", "w", 1.0),
        ("the", "q", 1.0),
        ("phi", "p", -1.0),
        ("psi", "r", -1.0),
    ] {
        near(a(row, column), want, &format!("{row} by {column}"));
    }
    let forward = speed * c["state"]["alpha"].as_f64().unwrap().to_radians().cos();
    near(a("z", "the"), forward, "z by the");
    near(a("y", "psi"), forward, "y by psi");
    // Nose up slows it (aft), right wing down slides it right.
    assert!(a("u", "the") > 1.0 && a("v", "phi") > 1.0);
    // B's side force row: the force per degree over the mass.
    let sb = volar(
        &dir,
        &[
            "derivs",
            "plane.avl",
            "--body",
            "--json",
            "--case",
            "1",
            "-q",
        ],
    );
    let f = |v: &Value| v.as_f64().unwrap();
    let sref =
        f(&volar(&dir, &["solve", "plane.avl", "--json", "-q"])["cases"][0]["reference"]["Sref"]);
    let force = 0.5 * f(&c["parameters"]["density"]) * speed * speed * sref;
    let mut moved = 0;
    for x in sb["cases"][0]["controls"].as_array().unwrap() {
        let name = x["name"].as_str().unwrap();
        let b = f(&m["b"][at(&m["states"], "v")][at(&m["controls"], name)]);
        let want = f(&x["CY"]) * force / f(&c["state"]["mass"]);
        near(b, want, name);
        moved += usize::from(want.abs() > 0.01);
    }
    assert_eq!(moved, 2, "the aileron and the rudder");
    assert!(text("motion", "attitude").contains("degrees"));
    // The modes' numbers from their eigenvalues, and the shape's rule.
    for mode in c["modes"].as_array().unwrap() {
        let (re, im) = (f(&mode["re"]), f(&mode["im"]));
        let size = re.hypot(im);
        near(f(&mode["natural_frequency"]), size, "natural_frequency");
        near(f(&mode["damping_ratio"]), -re / size, "damping_ratio");
        let two = std::f64::consts::LN_2;
        for (key, want) in [
            (
                "period",
                (im != 0.0).then(|| std::f64::consts::TAU / im.abs()),
            ),
            ("time_to_half", (re < 0.0).then(|| two / -re)),
            ("time_to_double", (re > 0.0).then(|| two / re)),
        ] {
            assert_eq!(mode[key].is_null(), want.is_none(), "{key}");
            if let Some(want) = want {
                near(f(&mode[key]) / want, 1.0, key);
            }
        }
        let vector = mode["vector"].as_array().unwrap();
        let norm: f64 = vector
            .iter()
            .map(|x| f(&x["re"]).powi(2) + f(&x["im"]).powi(2))
            .sum();
        near(norm, 1.0, "unit 2-norm");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2878: what the descriptions say of signs, axes and sums holds for
/// AVL's samples.
#[test]
fn solve_descriptions_hold() {
    let s = schema("solve.schema.json");
    let text = |o: &str, k: &str| s["$defs"][o]["properties"][k]["description"].to_string();
    assert!(text("strip", "xcp").contains("0.25 - cm_c4/cl"));
    assert!(text("strip", "ai").contains("positive down"));
    let mut strips = 0;
    let cases = ["vanilla", "bd", "test", "allegro", "supra"];
    for (name, beta) in cases.iter().flat_map(|n| [(n, "0"), (n, "3")]) {
        let v = volar(
            &runs_dir(),
            &[
                "solve",
                "--json",
                "--alpha",
                "4",
                "--beta",
                beta,
                &format!("{name}.avl"),
            ],
        );
        let c = &v["cases"][0];
        let f = |o: &Value, k: &str| o[k].as_f64().unwrap_or_else(|| panic!("{name}: {k}"));
        let near = |a: f64, b: f64, what: &str| {
            assert!(
                (a - b).abs() < 1e-12 * (1.0 + a.abs()),
                "{name}: {what}: {a} {b}"
            );
        };
        let (t, r) = (&c["totals"], &c["reference"]);
        near(f(t, "CD"), f(t, "CDvis") + f(t, "CDind"), "CD");
        // Forward and down: lift turns by alpha; the stability axes too.
        let (sa, ca) = f(&c["state"], "alpha").to_radians().sin_cos();
        near(f(t, "CL"), f(t, "CX") * sa - f(t, "CZ") * ca, "CL");
        // The run case's CDo turns with beta too.
        if beta == "0" {
            near(f(t, "CD"), -f(t, "CX") * ca - f(t, "CZ") * sa, "CD in axes");
        }
        near(f(t, "Cl'"), f(t, "Cl") * ca + f(t, "Cn") * sa, "Cl'");
        near(f(t, "Cn'"), f(t, "Cn") * ca - f(t, "Cl") * sa, "Cn'");
        let ar = f(r, "Bref").powi(2) / f(r, "Sref");
        let far = f(t, "CLff").powi(2) + f(t, "CYff").powi(2);
        near(
            f(t, "e"),
            far / (std::f64::consts::PI * ar * f(t, "CDff")),
            "e",
        );
        assert!(f(t, "CL") > 0.0 && f(t, "CZ") < 0.0);
        for u in c["surfaces"].as_array().unwrap() {
            let list = u["strips"].as_array().unwrap();
            // The surface's numbers are its strips' over other areas.
            let sum = |k: &str| list.iter().map(|x| f(x, k) * f(x, "area")).sum::<f64>();
            // A surface's CD turns with alpha only, a strip's with beta too.
            if beta == "0" {
                near(f(u, "CD") * f(r, "Sref"), sum("cd"), "CD of a surface");
            }
            near(f(u, "CDv") * f(r, "Sref"), sum("cdv"), "CDv of a surface");
            near(f(u, "CD_surface") * f(u, "area"), sum("cd"), "CD_surface");
            for x in list {
                near(f(x, "xcp"), 0.25 - f(x, "cm_c4") / f(x, "cl"), "xcp");
                strips += 1;
            }
        }
        // The wing carries lift: the wake behind it goes down.
        let wing = c["surfaces"][0]["strips"].as_array().unwrap();
        assert!(
            wing.iter().map(|x| f(x, "ai")).sum::<f64>() > 0.0,
            "{name}: ai"
        );
    }
    assert!(strips > 100, "{strips}");
}

/// T115: `volar run FILE.run --json` against `solve.schema.json`.
#[test]
fn run_outputs() {
    let s = schema("solve.schema.json");
    let dir = runs_dir();
    let mut cases = 0;
    for name in ["plane", "bd", "test"] {
        let v = volar(&dir, &["run", "--json", &format!("{name}.run")]);
        if let Some(e) = check_against(&v, &s) {
            panic!("{name}: {e}");
        }
        cases += v["cases"].as_array().unwrap().len();
    }
    assert_eq!(cases, 1 + 7 + 1);
    let v = volar(&dir, &["run", "--json", "test.run"]);
    assert_mutations_fail(&v, &s, "test.run");
}

#[test]
fn solve_outputs() {
    let s = schema("solve.schema.json");
    let dir = runs_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter_map(|f| f.strip_suffix(".run").map(str::to_string))
        .filter(|n| dir.join(format!("{n}.avl")).is_file())
        .collect();
    names.sort();
    names.push("testdes".into());
    let (mut solved, mut skipped) = (0, 0);
    for name in &names {
        let v = volar(
            &dir,
            &["solve", "--json", "--case", "all", &format!("{name}.avl")],
        );
        if let Some(e) = check_against(&v, &s) {
            panic!("{name}: {e}");
        }
        solved += v["cases"].as_array().unwrap().len();
        skipped += v["skipped"].as_array().unwrap().len();
    }
    assert_eq!((names.len(), solved, skipped), (17, 51, 0));
    let v = volar(&dir, &["solve", "--json", "test.avl"]);
    assert_mutations_fail(&v, &s, "test.avl");
    let v = volar(&dir, &["solve", "--json", "vanilla.avl"]);
    assert_mutations_fail(&v, &s, "vanilla.avl");
    // T1690: --elements adds each strip's "dcp".
    let v = volar(&dir, &["solve", "--json", "--elements", "vanilla.avl"]);
    if let Some(e) = check_against(&v, &s) {
        panic!("vanilla --elements: {e}");
    }
    assert_mutations_fail(&v, &s, "vanilla.avl --elements");
    for key in ["dcp", "x_c"] {
        for wrong in [json!(1.0), json!(["x"]), json!([null])] {
            let mut bad = v.clone();
            *bad.pointer_mut(&format!("/cases/0/surfaces/0/strips/0/{key}"))
                .unwrap() = wrong.clone();
            assert!(check_against(&bad, &s).is_some(), "{key} {wrong}");
        }
    }
    // T2854: and the bodies' loading, for a model with bodies.
    let v = volar(&dir, &["solve", "--json", "--elements", "bd.avl"]);
    if let Some(e) = check_against(&v, &s) {
        panic!("bd --elements: {e}");
    }
    for (at, wrong) in [
        ("", json!([])),
        ("", json!([{"name": "pod"}])),
        ("/0/name", json!(1)),
        ("/0/dcp", json!([1.0, 2.0, 3.0])),
        ("/0/dcp/0", json!([1.0, 2.0])),
        ("/0/dcp/0/2", json!(null)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(&format!("/cases/0/bodies{at}")).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "bodies{at} {wrong}");
    }
    // T3237: --elements=normalwash adds the flow by its source.
    let v = volar(
        &dir,
        &["solve", "--json", "--elements=normalwash", "bd.avl"],
    );
    if let Some(e) = check_against(&v, &s) {
        panic!("bd --elements=normalwash: {e}");
    }
    for (at, wrong) in [
        ("", json!([])),
        ("/surfaces/0", json!(1.0)),
        ("/bodies", json!(null)),
        ("/onset/0", json!([1.0])),
        ("/controls", json!(0.0)),
    ] {
        let mut bad = v.clone();
        let at = format!("/cases/0/surfaces/0/strips/0/normalwash{at}");
        *bad.pointer_mut(&at).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{at} {wrong}");
    }
    // T3258: and the sources' averages at the surfaces behind another one.
    for (at, wrong) in [
        ("", json!({})),
        ("/0", json!([])),
        ("/0/surface", json!(1)),
        ("/0/from", json!(null)),
        ("/0/average", json!("1")),
        ("/0/lowest", json!(null)),
        ("/0/highest", json!([1.0])),
    ] {
        let mut bad = v.clone();
        let at = format!("/cases/0/downwash{at}");
        *bad.pointer_mut(&at).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{at} {wrong}");
    }
    let mut none = v.clone();
    none["cases"][0]["downwash"] = json!(null);
    assert_eq!(check_against(&none, &s), None);
    assert!(v["cases"][0]["downwash"].as_array().unwrap().len() > 3);
    // T2655: --elements=gamma,force adds the circulations and forces.
    let v = volar(
        &dir,
        &["solve", "--json", "--elements=gamma,force", "vanilla.avl"],
    );
    if let Some(e) = check_against(&v, &s) {
        panic!("vanilla --elements=gamma,force: {e}");
    }
    for (key, wrong) in [
        ("gamma", json!(1.0)),
        ("gamma", json!([null])),
        ("force", json!([1.0, 2.0, 3.0])),
        ("force", json!([[1.0, 2.0]])),
        ("force", json!([[1.0, 2.0, "x"]])),
    ] {
        let mut bad = v.clone();
        let strip = "/cases/0/surfaces/0/strips/0";
        *bad.pointer_mut(&format!("{strip}/{key}")).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{key} {wrong}");
    }
    // T3647: --elements=pressure adds the pressures on both sides.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["solve", "--json", "--elements=pressure", "d81.avl"])
        .output()
        .unwrap();
    // The strips without a pressure are named on stderr.
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("no pressures (NaN"));
    if let Some(e) = check_against(&v, &s) {
        panic!("d81 --elements=pressure: {e}");
    }
    let strip = "/cases/0/surfaces/0/strips/0/pressure";
    for (at, wrong) in [
        ("", json!([0.1])),
        ("", json!({"lower": [0.1]})),
        ("", json!({"lower": [0.1], "upper": [0.1], "middle": [0.1]})),
        ("/lower", json!(0.1)),
        ("/upper/0", json!(null)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(&format!("{strip}{at}")).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{at} {wrong}");
    }
    let mut none = v.clone();
    *none.pointer_mut(strip).unwrap() = json!(null);
    assert_eq!(check_against(&none, &s), None);
    // T1338: --critical-mach adds each strip's critical Mach number, the
    // two lists and the kappa.
    let v = volar(&dir, &["solve", "--json", "--critical-mach", "vanilla.avl"]);
    if let Some(e) = check_against(&v, &s) {
        panic!("vanilla --critical-mach: {e}");
    }
    for (ptr, wrong) in [
        ("/kappa", json!("0.87")),
        ("/cases/0/critical_mach_strips", json!([0])),
        ("/cases/0/surfaces/0/strips/0/mcr", json!("high")),
        ("/cases/0/surfaces/0/strips/0/t_c", json!(null)),
        ("/cases/0/surfaces/0/strips/0/sweep", json!([0.0])),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{ptr} {wrong}");
    }
    for (ptr, wrong) in [
        ("/cases/0/case", json!(0)),
        ("/cases/0/state/alpha", json!("nan")),
        ("/cases/0/totals/CL", json!(null)),
        ("/cases/0/surfaces/0/strips/0/number", json!(0)),
        ("/cases/0/surfaces/0/strips/0/cl", json!("x")),
        ("/cases/0/reference/xyz", json!([0, 0])),
        ("/cases/0/axes", json!("body")),
        ("/cases/0/controls/0/deflection", json!(true)),
        ("/run", json!(1)),
        ("/cases/0/trim", json!([])),
        ("/cases/0/trim/0/wrot", json!([0, 0])),
        ("/cases/0/trim/0/step/0", json!(null)),
        ("/cases/0/warnings", json!(null)),
        ("/cases/0/warnings", json!([1])),
        ("/cases/0/warnings", json!([""])),
    ] {
        let mut bad = volar(&dir, &["solve", "--json", "test.avl"]);
        *bad.pointer_mut(ptr).unwrap_or_else(|| panic!("{ptr}")) = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    let mut ok = volar(&dir, &["solve", "--json", "test.avl"]);
    ok["cases"][0]["totals"]["e"] = json!("NaN");
    assert_eq!(check_against(&ok, &s), None);
}

#[test]
fn hinge_outputs() {
    let s = schema("hinge.schema.json");
    let dir = runs_dir();
    let mut hinges = 0;
    for args in [
        &["hinge", "--json", "--case", "all", "vanilla.avl"][..],
        &["hinge", "--json", "b737.avl"],
        &["hinge", "--json", "testdes.avl"],
    ] {
        let v = volar(&dir, args);
        if let Some(e) = check_against(&v, &s) {
            panic!("{args:?}: {e}");
        }
        assert_mutations_fail(&v, &s, args[args.len() - 1]);
        for c in v["cases"].as_array().unwrap() {
            hinges += c["hinges"].as_array().unwrap().len();
        }
    }
    assert_eq!(hinges, 25);
    let v = volar(&dir, &["hinge", "--json", "b737.avl"]);
    for (ptr, wrong) in [
        ("/cases/0/case", json!(0)),
        ("/cases/0/Sref", json!(null)),
        ("/cases/0/hinges/0/name", json!(1)),
        ("/cases/0/hinges/0/chinge", json!("x")),
        ("/cases/0/hinges/0/moment", json!(true)),
        ("/cases/0/hinges/0", json!([])),
        ("/run", json!(1)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap_or_else(|| panic!("{ptr}")) = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    let mut ok = v.clone();
    ok["cases"][0]["hinges"][0]["moment"] = Value::Null;
    ok["cases"][0]["hinges"][1]["chinge"] = json!("NaN");
    assert_eq!(check_against(&ok, &s), None);
    let mut extra = v;
    extra["cases"][0]["hinges"][0]["extra"] = json!(1);
    assert!(check_against(&extra, &s).is_some());
}

#[test]
fn derivs_outputs() {
    let s = schema("derivs.schema.json");
    let dir = runs_dir();
    let mut cases = 0;
    for flag in ["--json", "--body", "--mixed"] {
        for file in ["vanilla.avl", "test.avl"] {
            let mut args = vec!["derivs", "--json", "--case", "all", file];
            if flag != "--json" {
                args.push(flag);
            }
            let v = volar(&dir, &args);
            if let Some(e) = check_against(&v, &s) {
                panic!("{args:?}: {e}");
            }
            assert_mutations_fail(&v, &s, &format!("{args:?}"));
            cases += v["cases"].as_array().unwrap().len();
        }
    }
    assert_eq!(cases, 18);
    for flag in [None, Some("--body"), Some("--mixed")] {
        let mut args = vec!["derivs", "--json", "test.avl"];
        args.extend(flag);
        let v = volar(&dir, &args);
        let c = v["cases"][0].as_object().unwrap().clone();
        // Every key of a case is required; an unknown one is refused.
        for k in c.keys() {
            let mut bad = v.clone();
            bad["cases"][0].as_object_mut().unwrap().remove(k);
            assert!(check_against(&bad, &s).is_some(), "{flag:?} without {k}");
        }
        let mut bad = v.clone();
        bad["cases"][0]["extra"] = json!(1);
        assert!(check_against(&bad, &s).is_some(), "{flag:?} extra");
        for key in ["derivatives", "controls/0"] {
            let o = v
                .pointer(&format!("/cases/0/{key}"))
                .unwrap()
                .as_object()
                .unwrap();
            for k in o.keys() {
                let mut bad = v.clone();
                let at = bad.pointer_mut(&format!("/cases/0/{key}")).unwrap();
                at.as_object_mut().unwrap().remove(k);
                assert!(
                    check_against(&bad, &s).is_some(),
                    "{flag:?} {key} without {k}"
                );
                let mut bad = v.clone();
                *bad.pointer_mut(&format!("/cases/0/{key}/{k}")).unwrap() = json!(true);
                assert!(
                    check_against(&bad, &s).is_some(),
                    "{flag:?} {key} {k} wrong"
                );
            }
        }
        // A listing name that doesn't fit the keys.
        let mut bad = v.clone();
        bad["cases"][0]["listing"] = json!(if flag == Some("--body") { "ST" } else { "SB" });
        assert!(check_against(&bad, &s).is_some(), "{flag:?} listing");
    }
    let mut ok = volar(&dir, &["derivs", "--json", "test.avl"]);
    ok["cases"][0]["spiral"] = Value::Null;
    ok["cases"][0]["derivatives"]["CLa"] = json!("Infinity");
    assert_eq!(check_against(&ok, &s), None);
    let mut bad = ok;
    bad["cases"][0]["case"] = json!(0);
    assert!(check_against(&bad, &s).is_some());
}

/// T2698: solids that overlap, a skipped surface, and a file with warnings.
#[test]
fn stl_outputs() {
    let s = schema("stl.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-stl-json-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("a.stl").display().to_string();
    let stl = |args: &[&str]| {
        let all = [&["stl", "--info", "--json", "-o", &out], args].concat();
        let v = volar(&runs_dir(), &all);
        assert_eq!(check_against(&v, &s), None, "{args:?}");
        assert_mutations_fail(&v, &s, "stl");
        v
    };
    let bd = stl(&["bd.avl"]);
    let bad = stl(&["suprabad.avl", "--format", "vtk"]);
    let b737 = stl(&["b737.avl", "--flat-thickness", "0.12", "--scale", "m"]);
    for (v, ptr, wrong) in [
        (&bd, "/skipped/0/kind", json!("wing")),
        (&bd, "/skipped/0/reason", json!("")),
        (&bd, "/format", json!("ply")),
        (&bad, "/warnings/0/line", json!(0)),
        (&b737, "/scale", json!(0)),
        (&b737, "/solids", json!([])),
        (&b737, "/solids/0/triangles", json!(0)),
        (&b737, "/solids/0/area", json!(0)),
        (&b737, "/solids/0/bounds/z", json!([1.0])),
        (&b737, "/overlaps/0", json!(["Wing"])),
        (&b737, "/airfoils/0/section", json!(0)),
    ] {
        let mut v = v.clone();
        *v.pointer_mut(ptr).unwrap_or_else(|| panic!("{ptr}")) = wrong;
        assert!(check_against(&v, &s).is_some(), "{ptr}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3032: two tables, with failed rows, an output without a number in both
/// and a derived input that is none.
#[test]
fn compare_table_outputs() {
    let s = schema("compare-tables.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-tables-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let head = "alpha,chord,CL,CD,CYb,error\n";
    let rows = "0,1,0.1,0.01,NaN,\n2,NaN,0.2,0.02,NaN,\n4,1,,,,no\n6,1,,,,no\n";
    std::fs::write(dir.join("a.csv"), format!("{head}{rows}")).unwrap();
    let other = "0,1,0.1,0.01,\n2,NaN,0.3,0.02,\n4,1,0.4,0.04,\n6,1,,,no\n";
    let head = "alpha,chord,CL,Cm,error\n";
    std::fs::write(dir.join("b.csv"), format!("{head}{other}")).unwrap();
    let rows = rows.replacen("0.1,", "0.4,", 1);
    let head = "alpha,chord,CL,CD,CYb,error\n";
    std::fs::write(dir.join("c.csv"), format!("{head}{rows}")).unwrap();
    for (first, second) in [("a.csv", "b.csv"), ("b.csv", "a.csv"), ("a.csv", "c.csv")] {
        let v = volar(&dir, &["compare", first, second, "--json"]);
        assert_eq!(check_against(&v, &s), None, "{first} {second}: {v}");
        assert_mutations_fail(&v, &s, "compare tables");
    }
    let v = volar(&dir, &["compare", "a.csv", "b.csv", "--json"]);
    for (ptr, wrong) in [
        ("/rows", json!(-1)),
        ("/inputs/0", json!(1)),
        ("/outputs/0/largest", json!(0.1)),
        ("/outputs/0/largest/row", json!(0)),
        ("/outputs/0/largest/change", json!("NaN")),
        ("/outputs/0/largest/at/1/value", json!("nan")),
        ("/failed_in_second", json!([0])),
        ("/failed_in_both/0", json!("4")),
        ("/only_first/0", json!(null)),
    ] {
        let mut v = v.clone();
        *v.pointer_mut(ptr).unwrap_or_else(|| panic!("no {ptr}")) = wrong;
        assert!(check_against(&v, &s).is_some(), "{ptr}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2964: vanilla compared with a version that lacks a surface and has a
/// number that isn't finite.
#[test]
fn compare_outputs() {
    let s = schema("compare.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-compare-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = volar(&runs_dir(), &["solve", "vanilla.avl", "--json", "-q"]);
    let mut second = first.clone();
    let case = &mut second["cases"][0];
    case["surfaces"].as_array_mut().unwrap().pop();
    case["totals"]["CL"] = json!("NaN");
    case["designs"] = json!([{ "name": "twist", "deflection": 1.5 }]);
    std::fs::write(dir.join("a.json"), first.to_string()).unwrap();
    std::fs::write(dir.join("b.json"), second.to_string()).unwrap();
    // T3269: the sources of a tail's flow, one of them in one file only.
    let args = ["solve", "bd.avl", "--json", "-q", "--elements=normalwash"];
    let mut tail = volar(&runs_dir(), &args);
    std::fs::write(dir.join("c.json"), tail.to_string()).unwrap();
    let sources = tail["cases"][0]["downwash"].as_array_mut().unwrap();
    sources.pop();
    let last = sources.len();
    std::fs::write(dir.join("d.json"), tail.to_string()).unwrap();
    let v = volar(&dir, &["compare", "c.json", "d.json", "--json"]);
    assert_eq!(v["cases"][0]["downwash"][last]["second"], Value::Null);
    let row = "/cases/0/downwash/0";
    for (ptr, wrong) in [
        ("/cases/0/downwash", json!(null)),
        ("/cases/0/downwash/0/surface", json!(1)),
        ("/cases/0/downwash/0/from", json!(null)),
        ("/cases/0/downwash/0/change", json!("NaN")),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap_or_else(|| panic!("{ptr}")) = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    for k in ["surface", "from", "first", "second", "change"] {
        let mut bad = v.clone();
        let row = bad.pointer_mut(row).unwrap().as_object_mut().unwrap();
        row.remove(k).unwrap();
        assert!(check_against(&bad, &s).is_some(), "without {k}");
    }
    for args in [
        &["compare", "a.json", "b.json", "--json"][..],
        &["compare", "b.json", "a.json", "--json", "--strips"],
        &["compare", "c.json", "d.json", "--json"],
    ] {
        let v = volar(&dir, args);
        assert_eq!(check_against(&v, &s), None, "{args:?}");
        assert_mutations_fail(&v, &s, "compare");
    }
    let v = volar(&dir, &["compare", "a.json", "b.json", "--json", "--strips"]);
    for (ptr, wrong) in [
        ("/cases", json!([])),
        ("/cases/0/first/case", json!(0)),
        ("/cases/0/state/alpha/change", json!("NaN")),
        ("/cases/0/state/alpha", json!(1.0)),
        ("/cases/0/totals/CL/second", json!("nan")),
        ("/cases/0/designs/0/first", json!(true)),
        ("/cases/0/surfaces/0/CL", json!(null)),
        ("/cases/0/surfaces/0/strip_counts/first", json!(-1)),
        ("/cases/0/surfaces/0/strips/0/Yle", json!(null)),
        ("/cases/0/only_first/0", json!(1)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap_or_else(|| panic!("{ptr}")) = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    for ptr in [
        "/cases/0",
        "/cases/0/first",
        "/cases/0/state/alpha",
        "/cases/0/controls/0",
        "/cases/0/surfaces/0/strip_counts",
        "/cases/0/surfaces/0/strips/0",
    ] {
        let keys: Vec<String> = v
            .pointer(ptr)
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        for k in keys {
            let mut bad = v.clone();
            bad.pointer_mut(ptr)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(&k);
            assert!(check_against(&bad, &s).is_some(), "{ptr} without {k}");
        }
        let mut bad = v.clone();
        bad.pointer_mut(ptr).unwrap()["extra"] = json!(1);
        assert!(check_against(&bad, &s).is_some(), "{ptr} extra");
    }
}

#[test]
fn shear_outputs() {
    let s = schema("shear.schema.json");
    let dir = runs_dir();
    let mut cases = 0;
    for args in [
        &["shear", "--json", "--case", "all", "vanilla.avl"][..],
        &["shear", "--json", "bd.avl"],
        &["shear", "--json", "testdes.avl"],
        // T3963: a wing in two surfaces.
        &["shear", "--json", "supra.avl"],
        // T2668: with the torsion.
        &["shear", "--json", "--torsion", "bd.avl"],
    ] {
        let v = volar(&dir, args);
        if let Some(e) = check_against(&v, &s) {
            panic!("{args:?}: {e}");
        }
        assert_mutations_fail(&v, &s, args[args.len() - 1]);
        cases += v["cases"].as_array().unwrap().len();
    }
    assert_eq!(cases, 9);
    let v = volar(&dir, &["shear", "--json", "supra.avl"]);
    let joints = v["cases"][0]["joints"].as_array().unwrap();
    assert_eq!(joints.len(), 2);
    for key in joints[0].as_object().unwrap().keys() {
        let mut bad = v.clone();
        bad["cases"][0]["joints"][1]
            .as_object_mut()
            .unwrap()
            .remove(key);
        assert!(check_against(&bad, &s).is_some(), "a joint without {key}");
    }
    let v = volar(&dir, &["shear", "--json", "test.avl"]);
    for (ptr, wrong) in [
        ("/cases/0/case", json!(0)),
        ("/cases/0/title", json!(1)),
        ("/cases/0/CL", json!(null)),
        ("/cases/0/surfaces/0/name", json!(1)),
        ("/cases/0/surfaces/0/y_min", json!("x")),
        ("/cases/0/surfaces/0/stations", json!([])),
        ("/cases/0/surfaces/0/stations/0/shear", json!(true)),
        ("/cases/0/surfaces/0/stations/0", json!([0, 0, 0])),
        ("/run", json!(1)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap_or_else(|| panic!("{ptr}")) = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    for ptr in [
        "/cases/0",
        "/cases/0/surfaces/0",
        "/cases/0/surfaces/0/stations/0",
    ] {
        let keys: Vec<String> = v
            .pointer(ptr)
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        for k in keys {
            let mut bad = v.clone();
            bad.pointer_mut(ptr)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(&k);
            assert!(check_against(&bad, &s).is_some(), "{ptr} without {k}");
        }
        let mut bad = v.clone();
        bad.pointer_mut(ptr).unwrap()["extra"] = json!(1);
        assert!(check_against(&bad, &s).is_some(), "{ptr} extra");
    }
    let mut ok = v;
    ok["cases"][0]["surfaces"][0]["stations"][0]["moment"] = json!("-Infinity");
    assert_eq!(check_against(&ok, &s), None);
}

#[test]
fn trim_outputs() {
    let s = schema("solve.schema.json");
    let dir = runs_dir();
    let mut cases = 0;
    for args in [
        &["trim", "--json", "plane.avl"][..],
        &["trim", "--json", "--case", "all", "bd.avl"],
        &["trim", "--json", "test.avl"],
    ] {
        let v = volar(&dir, args);
        if let Some(e) = check_against(&v, &s) {
            panic!("{args:?}: {e}");
        }
        assert_mutations_fail(&v, &s, args[args.len() - 1]);
        cases += v["cases"].as_array().unwrap().len();
    }
    assert_eq!(cases, 1 + 7 + 1);
}

/// T1908: `volar modes --json` with `--conditions`, `--levels` (T1613) and
/// `--mass-sensitivities` (T1906) on plane and supra against
/// `modes.schema.json`; a misspelled level, or a sensitivity key the
/// schema doesn't name, is refused.
#[test]
fn modes_option_outputs() {
    let s = schema("modes.schema.json");
    let dir = runs_dir();
    for name in ["plane", "supra"] {
        let file = format!("{name}.avl");
        let v = volar(
            &dir,
            &[
                "modes",
                "--json",
                &file,
                "--conditions",
                "--levels",
                "A,IIL",
                "--mass-sensitivities",
                "--cg-margin",
                "--shapes",
                "--closed-forms",
                "--margins",
                "1,0",
                "-q",
            ],
        );
        assert!(v["cases"][0]["cg_margin"]["destabilizing"].is_boolean());
        assert_eq!(v["cases"][0]["margins"].as_array().unwrap().len(), 40);
        let about = volar(
            &dir,
            &["modes", "--json", &file, "--apparent-about-cg", "-q"],
        );
        assert_eq!(about["apparent_about_cg"], json!(true));
        assert_eq!(check_against(&about, &s), None, "{name}");
        let mut fresh = volar(&dir, &["modes", "--json", &file, "--fresh", "-q"]);
        assert_eq!(check_against(&fresh, &s), None, "{name}");
        assert_eq!(fresh["fresh"], json!(true));
        fresh["fresh"] = json!(false);
        assert!(check_against(&fresh, &s).is_some());
        if name == "supra" {
            // T3177: OPER's force options.
            let forces =
                json!({"trailing_legs": true, "profile_drag": true, "body_velocity": false});
            let mut legs = volar(&dir, &["modes", "--json", &file, "--trailing-legs", "-q"]);
            assert_eq!(legs["cases"][0]["force_options"], forces);
            assert_eq!(check_against(&legs, &s), None);
            legs["cases"][0]["force_options"]["trailing_legs"] = json!(1);
            assert!(check_against(&legs, &s).is_some());
            let design = ["modes", "--json", &file, "--design", "twist=1", "-q"];
            let mut design = volar(&dir, &design);
            assert_eq!(design["cases"][0]["designs"], json!({"twist": 1.0}));
            assert_eq!(check_against(&design, &s), None);
            design["cases"][0]["designs"]["twist"] = json!("1");
            assert!(check_against(&design, &s).is_some());
            // T3030: and `volar response` and `volar locus`.
            for (command, more) in [
                ("response", &["--gust", "w", "--step", "1"][..]),
                ("bode", &["--gust", "w"]),
                ("locus", &["--speed", "20:30:2"]),
            ] {
                let args = [command, "--json", &file, "--design", "twist=1", "-q"];
                let args = [&args[..], &["--trailing-legs"], more].concat();
                let mut v = volar(&dir, &args);
                let s = schema(&format!("{command}.schema.json"));
                assert_eq!(v["designs"], json!({"twist": 1.0}), "{command}");
                assert_eq!(check_against(&v, &s), None, "{command}");
                v["designs"]["twist"] = json!("1");
                assert!(check_against(&v, &s).is_some(), "{command}");
                v["designs"]["twist"] = json!(1);
                assert_eq!(v["force_options"], forces, "{command}");
                v["force_options"]
                    .as_object_mut()
                    .unwrap()
                    .remove("profile_drag");
                assert!(check_against(&v, &s).is_some(), "{command}");
            }
        }
        if let Some(e) = check_against(&v, &s) {
            panic!("{name}: {e}");
        }
        let m = &v["cases"][0]["modes"];
        assert!(m[0]["level"].is_string() && m[0]["mass_sensitivities"]["izx"]["re"].is_number());
        let mut bad = v.clone();
        bad["cases"][0]["modes"][0]["level"] = json!("1");
        assert!(check_against(&bad, &s).is_some());
        let mut bad = v.clone();
        bad["cases"][0]["modes"][0]["mass_sensitivities"]["ixz"] = json!({"re": 0.0, "im": 0.0});
        assert!(check_against(&bad, &s).is_some());
    }
}

#[test]
fn cores_that_move_the_neutral_point() {
    // T3759: `moved_by_cores` of the commands on one case's dynamics.
    let dir = runs_dir();
    for (command, name) in [
        (&["response", "--gust=w", "--step=1"][..], "response"),
        (&["bode", "--gust=w"], "bode"),
        (&["locus", "--speed=20:40:3"], "locus"),
    ] {
        let s = schema(&format!("{name}.schema.json"));
        let (v, said) = volar_said(&dir, &[command, &["--json", "vanilla.avl"]].concat());
        assert!(said.contains("the vortex cores of"), "{name}: {said}");
        assert_eq!(check_against(&v, &s), None, "{name}");
        assert_eq!(v["moved_by_cores"]["case"], json!(1), "{name}");
        for key in ["case", "pairs", "neutral_point", "without_cores", "shift"] {
            let mut bad = v.clone();
            bad["moved_by_cores"].as_object_mut().unwrap().remove(key);
            assert!(check_against(&bad, &s).is_some(), "{name} {key}");
        }
    }
}

#[test]
fn modes_outputs() {
    let s = schema("modes.schema.json");
    let dir = runs_dir();
    let mut values = 0;
    for name in volar_testdata::SYS_CASES {
        let file = format!("{name}.avl");
        let (v, said) = volar_said(&dir, &["modes", "--json", &file]);
        // T3755: the one sample here whose wake cores move the neutral point.
        let cores = said.lines().filter(|l| l.contains("the vortex cores of"));
        assert_eq!(cores.count(), usize::from(name == "supergee"), "{said}");
        assert_eq!(said.lines().count(), usize::from(name == "supergee"));
        assert_eq!(v.get("moved_by_cores").is_some(), name == "supergee");
        if name == "supergee" {
            // T3758: its keys, each needed and of its kind.
            for (key, wrong) in [
                ("case", json!(0)),
                ("pairs", json!([])),
                ("neutral_point", json!(null)),
                ("without_cores", json!("1")),
                ("shift", json!(null)),
                ("other", json!(1)),
            ] {
                let mut bad = v.clone();
                bad["moved_by_cores"][key] = wrong;
                assert!(check_against(&bad, &s).is_some(), "{key}");
            }
        }
        if let Some(e) = check_against(&v, &s) {
            panic!("{name}: {e}");
        }
        assert_mutations_fail(&v, &s, &file);
        for c in v["cases"].as_array().unwrap() {
            values += c["eigenvalues"].as_array().unwrap().len();
        }
    }
    assert_eq!(values, 312);
    let v = volar(&dir, &["modes", "--json", "--case", "1", "supra.avl"]);
    for (ptr, wrong) in [
        ("/cases/0/case", json!(0)),
        ("/cases/0/state/alpha", json!(null)),
        ("/cases/0/eigenvalues/0/re", json!("x")),
        ("/cases/0/eigenvalues/0", json!([])),
        ("/cases/0/modes/0/vector/0/state", json!("theta")),
        (
            "/cases/0/modes/0/vector/11",
            json!({"state": "psi", "re": 0.0}),
        ),
        ("/cases/0/modes/0/vector", json!([])),
        ("/cases/0/modes/0/re", json!(null)),
        ("/cases/0/modes", json!({})),
        ("/cases/0/modes/0/name", json!("roll mode")),
        ("/cases/0/modes/0/damping_ratio", json!(null)),
        ("/cases/0/modes/0/period", json!("1")),
        ("/run", json!(null)),
        ("/system", json!("etkin")),
        ("/system", json!(null)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap_or_else(|| panic!("{ptr}")) = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    let mut ok = v.clone();
    ok["skipped"] = json!([{"case": 2, "message": "m"}]);
    ok["cases"][0]["eigenvalues"][0]["im"] = json!("NaN");
    ok["cases"][0]["modes"][0]["vector"][3]["re"] = json!("-Infinity");
    ok["cases"][0]["modes"][0]["period"] = json!(2.5);
    ok["cases"][0]["modes"][0]["time_to_half"] = json!(null);
    assert_eq!(check_against(&ok, &s), None);
    // T3131: only true, and only without a mass file (modes_no_mass.rs).
    ok["no_apparent_mass"] = json!(true);
    assert_eq!(check_against(&ok, &s), None);
    ok["no_apparent_mass"] = json!(false);
    assert!(check_against(&ok, &s).is_some());
    // T946: the system the eigenvalues come from.
    assert_eq!(v["system"], json!("full"));
    let a = volar(
        &dir,
        &[
            "modes",
            "--json",
            "--approximate",
            "--case",
            "1",
            "supra.avl",
        ],
    );
    assert_eq!(check_against(&a, &s), None);
    assert_eq!(a["system"], json!("approximate"));
    let mut no_system = v.clone();
    no_system.as_object_mut().unwrap().remove("system");
    assert!(check_against(&no_system, &s).is_some());
}

/// T2678: `volar grid --json --critical-mach` against `grid.schema.json`,
/// a failed state (Mach 1.2) included, and wrong values of its keys.
#[test]
fn grid_critical_mach_output() {
    let s = schema("grid.schema.json");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(["grid", "b737.avl", "--vary", "mach=0.7:1.2:2", "-q"])
        .args(["--critical-mach", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["rows"][1]["past_mcr"], Value::Null);
    for (ptr, wrong) in [
        ("/kappa", json!("0.87")),
        ("/rows/0/past_mcr", json!(-1)),
        ("/rows/0/past_mcr", json!(1.5)),
        ("/rows/1/past_mcr", json!("none")),
        ("/rows/0/critical_mach_strips", json!([0])),
        ("/rows/0/near_critical_strips", json!(null)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{ptr} {wrong}");
    }
}

/// T952: `volar grid --json` against `grid.schema.json`, its numbers equal
/// to the CSV's bit for bit, and mutations that must fail.
#[test]
fn grid_outputs() {
    use volar_aero::sweep::{DERIVATIVES, OUTPUTS, read_table_csv};
    let s = schema("grid.schema.json");
    let dir = runs_dir();
    let csv = |args: &[&str]| {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .arg("grid")
            .args(args)
            .output()
            .unwrap();
        read_table_csv(&String::from_utf8(out.stdout).unwrap()).unwrap()
    };
    let bits = |v: &Value| -> u64 {
        match v {
            Value::String(t) if t == "NaN" => f64::NAN.to_bits(),
            _ => v.as_f64().unwrap().to_bits(),
        }
    };
    let cases: [&[&str]; 5] = [
        &[
            "plane.avl",
            "--vary",
            "alpha=0:4:3",
            "--vary",
            "elevator=-2:2:2",
            "--derivatives",
        ],
        // T3379.
        &["testdes.avl", "--vary", "Des2=-1:1:3"],
        // T2596.
        &["plane.avl", "--vary", "mach=0.5:1.2:2", "--printed-moments"],
        &["test.avl", "--vary", "beta=0:4:3", "-q"],
        // T3178.
        &["plane.avl", "--vary", "mach=0.5:1.2:2", "--trailing-legs"],
    ];
    let mut failed = 0;
    for args in cases {
        let mut j = vec!["grid"];
        j.extend_from_slice(args);
        j.push("--json");
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(&j)
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        if let Some(e) = check_against(&v, &s) {
            panic!("{args:?}: {e}");
        }
        // T3379: `designs` is there with a design variable only.
        let mut always = v.clone();
        let designs = always.as_object_mut().unwrap().remove("designs");
        assert_eq!(designs.is_some(), args[0] == "testdes.avl");
        assert_mutations_fail(&always, &s, &format!("{args:?}"));
        if designs.is_some() {
            for bad in [json!([]), json!("Des2"), json!([2])] {
                let mut v = v.clone();
                v["designs"] = bad;
                assert!(check_against(&v, &s).is_some());
            }
            let mut v = v.clone();
            v["rows"][0]["deldes"] = json!([]);
            assert!(check_against(&v, &s).is_some());
        }
        if args.contains(&"--trailing-legs") {
            let mut v = v.clone();
            v["force_options"]["trailing_legs"] = json!(1);
            assert!(check_against(&v, &s).is_some());
        } else {
            assert!(v.get("force_options").is_none());
        }
        let rows = csv(args);
        let jr = v["rows"].as_array().unwrap();
        assert_eq!(jr.len(), rows.len());
        for (r, o) in rows.iter().zip(jr) {
            assert_eq!(bits(&o["alpha"]), r.alpha.to_bits());
            assert_eq!(bits(&o["beta"]), r.beta.to_bits());
            // T1368: the Mach number with --vary mach, else no key.
            assert_eq!(o.get("mach").map(bits), r.mach.map(f64::to_bits));
            // T3379: the design variables' values with one that varies.
            let deldes = o
                .get("deldes")
                .map(|v| v.as_array().unwrap().iter().map(bits).collect());
            let want: Vec<u64> = r.designs.iter().map(|(_, v)| v.to_bits()).collect();
            assert_eq!(deldes, (!want.is_empty()).then_some(want));
            assert_eq!(r.mach.is_some(), args.contains(&"mach=0.5:1.2:2"));
            for k in 0..3 {
                assert_eq!(bits(&o["wrot"][k]), r.wrot[k].to_bits());
            }
            for (k, d) in r.delcon.iter().enumerate() {
                assert_eq!(bits(&o["delcon"][k]), d.to_bits());
            }
            match &r.result {
                Ok(vals) => {
                    for (n, x) in OUTPUTS.iter().zip(vals) {
                        assert_eq!(bits(&o["outputs"][n]), x.to_bits(), "{n}");
                    }
                    assert_eq!(o["error"], Value::Null);
                }
                Err(e) => {
                    assert_eq!(o["outputs"], Value::Null);
                    assert_eq!(o["error"], json!(e));
                    failed += 1;
                }
            }
            match &r.derivatives {
                Some(d) => {
                    for (n, x) in DERIVATIVES.iter().zip(d) {
                        assert_eq!(bits(&o["derivatives"][n]), x.to_bits(), "{n}");
                    }
                }
                None => assert_eq!(o["derivatives"], Value::Null),
            }
            // T2596: with the option each row's key, null when it failed.
            match (&r.printed_moments, o.get("printed_moments")) {
                (Some(m), Some(j)) => {
                    for (n, x) in volar_aero::sweep::PRINTED_MOMENTS.iter().zip(m) {
                        assert_eq!(bits(&j[n]), x.to_bits(), "{n}");
                    }
                }
                (None, Some(j)) => assert!(j.is_null() && r.result.is_err()),
                (m, j) => assert!(m.is_none() && j.is_none()),
            }
            // T2678: with the option each row's count, null when it failed.
            assert_eq!(
                o.get("past_mcr").is_some(),
                args.contains(&"--critical-mach")
            );
            if let Some(n) = o.get("past_mcr") {
                assert_eq!(n.as_u64(), r.past_mcr.map(|n| n as u64));
            }
            assert_eq!(
                o.get("printed_moments").is_some(),
                args.contains(&"--printed-moments")
            );
        }
    }
    assert_eq!(failed, 2);
    let v = {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args([
                "grid",
                "plane.avl",
                "--vary",
                "alpha=0:4:2",
                "--derivatives",
                "--json",
            ])
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    for (ptr, wrong) in [
        ("/case", json!(0)),
        ("/rows/0/wrot", json!([0.0, 0.0])),
        ("/rows/0/outputs/CL", json!("x")),
        ("/rows/0/outputs", json!({"CL": 1.0})),
        ("/rows/0/derivatives/CLa", json!(null)),
        ("/rows/0/error", json!("")),
        ("/rows/0/delcon/0", json!(null)),
        ("/derivatives", json!(1)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap_or_else(|| panic!("{ptr}")) = wrong;
        assert!(check_against(&bad, &s).is_some(), "{ptr}");
    }
    let mut ok = v.clone();
    ok["rows"][0]["outputs"] = Value::Null;
    ok["rows"][0]["derivatives"] = Value::Null;
    ok["rows"][0]["error"] = json!("Mach 1.2 is outside");
    ok["rows"][1]["outputs"]["e"] = json!("NaN");
    ok["run"] = Value::Null;
    assert_eq!(check_against(&ok, &s), None);
}

/// T1101: `volar solve --json --polars` names the side file.
#[test]
fn solve_polars_output() {
    let s = schema("solve.schema.json");
    let data = workspace_root().join("tests/data/polars");
    let (run, side) = (data.join("section.run"), data.join("section.polars"));
    let v = volar(
        &runs_dir(),
        &[
            "solve",
            "--json",
            "testcdcl-section.avl",
            "--run",
            run.to_str().unwrap(),
            "--polars",
            side.to_str().unwrap(),
        ],
    );
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["polars"], side.to_str().unwrap());
    for wrong in [json!(1), json!(""), json!(null)] {
        let mut m = v.clone();
        m["polars"] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "polars {wrong}");
    }
}

/// T2727: `volar check --json` of a side file with flap tables has `flaps`.
#[test]
fn check_flap_tables_output() {
    let s = schema("check.schema.json");
    let dir = workspace_root().join("tests/data/flap-tables");
    let v = volar(
        &dir,
        &["check", "--json", "wing.avl", "--polars", "wing.polars"],
    );
    assert_eq!(check_against(&v, &s), None);
    let flaps = json!([{"control": "flap", "deflections": [0.0, 10.0, 20.0]}]);
    assert_eq!(v["polars"]["flaps"], flaps);
    for wrong in [
        json!([]),
        json!(null),
        json!([{"control": "flap"}]),
        json!([{"control": "", "deflections": [0.0]}]),
        json!([{"control": "flap", "deflections": []}]),
        json!([{"control": "flap", "deflections": ["0"]}]),
    ] {
        let mut m = v.clone();
        m["polars"]["flaps"] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "flaps {wrong}");
    }
}

/// T3899: a polar file whose lift can't be a section's is in `slope_warnings`,
/// as the text's warning has it; T3931: one whose drag can't in `drag_warnings`.
#[test]
fn check_slope_warnings_output() {
    let s = schema("check.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-slope-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data");
    std::fs::copy(data.join("flap-tables/wing.avl"), dir.join("wing.avl")).unwrap();
    let rows = |re: f64, rise: f64| {
        let row = |a: f64| format!("{re},0,{a},{},0.01,0\n", rise * a);
        format!(
            "re,mach,alpha,cl,cd,cm\n{}{}{}",
            row(-2.0),
            row(0.0),
            row(2.0)
        )
    };
    std::fs::write(dir.join("good.csv"), rows(5e5, 0.1)).unwrap();
    std::fs::write(dir.join("steep.csv"), rows(6e5, 6.25)).unwrap();
    std::fs::write(dir.join("flat.csv"), rows(5e5, 0.0)).unwrap();
    let counts = rows(5e5, 0.1).replace(",0.01,0\n", ",80,0\n");
    std::fs::write(dir.join("counts.csv"), counts).unwrap();
    let model = std::fs::read_to_string(dir.join("wing.avl")).unwrap();
    let name = volar_io::avl::parse_avl(&model).unwrap().surfaces[0]
        .name
        .clone();
    let side = format!(
        "# A wing\n{name}, 1, good.csv; steep.csv\n{name}, 2, steep.csv\n{name}, 3, counts.csv\n\
         flap flap, 0 = good.csv; 10 = flat.csv\n"
    );
    std::fs::write(dir.join("wing.polars"), side).unwrap();
    let v = volar(&dir, &["check", "--json", "wing.avl"]);
    assert_eq!(check_against(&v, &s), None);
    let thin = std::f64::consts::PI.powi(2) / 90.0;
    let got = v["polars"]["slope_warnings"].as_array().unwrap();
    let want = [
        (
            2,
            "steep.csv",
            6.25,
            "is alpha in radians? It has to be in degrees",
        ),
        (5, "flat.csv", 0.0, "does its cl column hold the lift?"),
    ];
    assert_eq!(got.len(), want.len(), "{got:?}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .args(["check", "wing.avl"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    for (got, (line, file, slope, end)) in got.iter().zip(want) {
        let re = if file == "steep.csv" { 6e5 } else { 5e5 };
        assert_eq!((&got["line"], &got["file"]), (&json!(line), &json!(file)));
        assert!((got["slope"].as_f64().unwrap() - slope).abs() < 1e-12);
        assert!((got["thin_airfoil_slope"].as_f64().unwrap() / thin - 1.0).abs() < 1e-12);
        assert_eq!((&got["reynolds"], &got["mach"]), (&json!(re), &json!(0.0)));
        let message = format!(
            "{file}: cl changes by {slope} a degree at Re {re}, Mach 0, a thin airfoil's by 0.11: {end}"
        );
        assert_eq!(got["message"], message.as_str());
        let told = format!("wing.polars:{line}: warning: {message}\n");
        assert_eq!(text.matches(&told).count(), 1, "{text}");
    }
    let message = "counts.csv: cd is 80 at its least at Re 500000, Mach 0, a laminar flat plate's \
                   0.00376: is cd in drag counts? It has to be a coefficient, 0.0001 per count";
    let drag = v["polars"]["drag_warnings"].as_array().unwrap();
    let [drag] = &drag[..] else {
        panic!("{drag:?}");
    };
    assert_eq!(
        (&drag["line"], &drag["file"], &drag["message"]),
        (&json!(4), &json!("counts.csv"), &json!(message))
    );
    assert_eq!(
        (&drag["least_cd"], &drag["reynolds"]),
        (&json!(80.0), &json!(5e5))
    );
    let plate = 2.656 / 5e5_f64.sqrt();
    assert!((drag["flat_plate_cd"].as_f64().unwrap() / plate - 1.0).abs() < 1e-12);
    let told = format!("wing.polars:4: warning: {message}\n");
    assert_eq!(text.matches(&told).count(), 1, "{text}");
    assert_eq!(text.matches(": warning: ").count(), 3, "{text}");
    for wrong in [json!([]), json!(null), json!([{"line": 2}])] {
        let mut m = v.clone();
        for key in ["slope_warnings", "drag_warnings"] {
            m["polars"] = v["polars"].clone();
            m["polars"][key] = wrong.clone();
            assert!(check_against(&m, &s).is_some(), "{key} {wrong}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3068: a side file with refused lines has them all in `errors`.
#[test]
fn check_refused_lines_output() {
    let s = schema("check.schema.json");
    let dir =
        std::env::temp_dir().join(format!("volar-json-refused-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let side = dir.join("side.polars");
    std::fs::write(&side, "Fin, 1, a.csv\nWing\n").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .args([
            "check",
            "--json",
            "test.avl",
            "--polars",
            side.to_str().unwrap(),
        ])
        .current_dir(volar_testdata::runs_dir())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["polars"]["errors"].as_array().unwrap().len(), 2);
    for wrong in [
        json!([]),
        json!(null),
        json!([{"line": 1}]),
        json!([{"line": null, "message": "a"}]),
        json!([{"line": 0, "message": "a"}]),
        json!([{"line": 1, "message": ""}]),
    ] {
        let mut m = v.clone();
        m["polars"]["errors"] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "errors {wrong}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T1111: `volar derivs`, `hinge` and `shear` with `--json --polars`
/// name the side file, as their schemas allow.
#[test]
fn listing_polars_output() {
    let data = workspace_root().join("tests/data/polars");
    let (run, side) = (data.join("section.run"), data.join("section.polars"));
    for cmd in ["derivs", "hinge", "shear"] {
        let s = schema(&format!("{cmd}.schema.json"));
        let v = volar(
            &runs_dir(),
            &[
                cmd,
                "--json",
                "testcdcl-section.avl",
                "--run",
                run.to_str().unwrap(),
                "--polars",
                side.to_str().unwrap(),
            ],
        );
        assert_eq!(check_against(&v, &s), None, "{cmd}");
        assert_eq!(v["polars"], side.to_str().unwrap(), "{cmd}");
        for wrong in [json!(1), json!(""), json!(null)] {
            let mut m = v.clone();
            m["polars"] = wrong.clone();
            assert!(check_against(&m, &s).is_some(), "{cmd} polars {wrong}");
        }
    }
}

/// T1113: `volar grid --json --polars` names the side file; its rows are
/// the polar CSV's bit for bit, and the plain JSON has no `polars` key.
#[test]
fn grid_polars_output() {
    use volar_aero::sweep::{OUTPUTS, read_table_csv};
    let s = schema("grid.schema.json");
    let data = workspace_root().join("tests/data/polars");
    let (run, side) = (data.join("section.run"), data.join("section.polars"));
    let base = [
        "grid",
        "testcdcl-section.avl",
        "--run",
        run.to_str().unwrap(),
        "--vary",
        "alpha=-2:6:3",
    ];
    let polar = [&base[..], &["--polars", side.to_str().unwrap()]].concat();
    let v = volar(&runs_dir(), &[&polar[..], &["--json"]].concat());
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["polars"], side.to_str().unwrap());
    for wrong in [json!(1), json!(""), json!(null)] {
        let mut m = v.clone();
        m["polars"] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "polars {wrong}");
    }
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(&polar)
        .output()
        .unwrap();
    let table = read_table_csv(&String::from_utf8(out.stdout).unwrap()).unwrap();
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (row, r) in rows.iter().zip(&table) {
        let got = r.result.as_ref().unwrap();
        for (k, name) in OUTPUTS.iter().enumerate() {
            assert_eq!(
                row["outputs"][name].as_f64().unwrap().to_bits(),
                got[k].to_bits(),
                "{name}"
            );
        }
    }
    let plain = volar(&runs_dir(), &[&base[..], &["--json"]].concat());
    assert_eq!(check_against(&plain, &s), None);
    assert!(plain.get("polars").is_none());
    assert_ne!(plain["rows"], v["rows"]);
}

/// T1115: `volar derivs --json --alpha-dot` holds the block's numbers.
#[test]
fn derivs_alpha_dot_output() {
    let s = schema("derivs.schema.json");
    let v = volar(
        &runs_dir(),
        &["derivs", "--json", "--alpha-dot", "plane.avl"],
    );
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["cases"][0]["alpha_dot"].as_object().unwrap().len(), 12);
    let mut m = v.clone();
    m["cases"][0]["alpha_dot"]["CLad"] = json!("1");
    assert!(check_against(&m, &s).is_some());
    let mut m = v.clone();
    m["cases"][0]["alpha_dot"]["CLxd"] = json!(1.0);
    assert!(check_against(&m, &s).is_some());
    let mut m = v.clone();
    m["cases"][0]["alpha_dot"]
        .as_object_mut()
        .unwrap()
        .remove("Cnbd");
    assert!(check_against(&m, &s).is_some());
}

/// T3151: `volar derivs --json --trefftz-slopes` holds two lists of slopes.
#[test]
fn derivs_trefftz_slopes_output() {
    let s = schema("derivs.schema.json");
    for flag in [&[][..], &["--mixed"]] {
        let base = ["derivs", "--json", "--trefftz-slopes", "greff.avl"];
        let v = volar(&runs_dir(), &[&base[..], flag].concat());
        assert_eq!(check_against(&v, &s), None);
        let of = |at: &str| format!("/cases/0/trefftz_slopes{at}");
        assert_eq!(
            v.pointer(&of("/controls"))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(v.pointer(&of("/designs")), Some(&json!([])));
        for (at, key) in [
            ("", "controls"),
            ("", "designs"),
            ("/controls/0", "name"),
            ("/controls/1", "CDff"),
            ("/controls/2", "e"),
        ] {
            let mut m = v.clone();
            let object = m.pointer_mut(&of(at)).unwrap().as_object_mut().unwrap();
            assert!(object.remove(key).is_some());
            assert!(check_against(&m, &s).is_some(), "without {at}/{key}");
            let object = m.pointer_mut(&of(at)).unwrap().as_object_mut().unwrap();
            object.insert(key.into(), json!(true));
            assert!(check_against(&m, &s).is_some(), "wrong {at}/{key}");
        }
    }
}

/// T3016: `volar derivs --json --wake-cores` holds an object.
#[test]
fn derivs_wake_cores_output() {
    let s = schema("derivs.schema.json");
    for (file, pairs) in [("vanilla.avl", 1), ("b737.avl", 0)] {
        for flag in [&[][..], &["--mixed"]] {
            let base = ["derivs", "--json", "--wake-cores", file];
            let v = volar(&runs_dir(), &[&base[..], flag].concat());
            assert_eq!(check_against(&v, &s), None);
            let of = &v["cases"][0]["wake_cores"];
            assert_eq!(of["pairs"].as_array().unwrap().len(), pairs, "{file}");
            for key in ["pairs", "neutral_point", "static_margin"] {
                let mut m = v.clone();
                let cores = m["cases"][0]["wake_cores"].as_object_mut().unwrap();
                cores.remove(key);
                assert!(check_against(&m, &s).is_some(), "without {key}");
            }
            for (at, wrong) in [
                ("", json!([])),
                ("/pairs", json!([{"upstream": "Wing"}])),
                ("/neutral_point", json!("none")),
                ("/static_margin", json!(true)),
            ] {
                let mut m = v.clone();
                *m.pointer_mut(&format!("/cases/0/wake_cores{at}")).unwrap() = wrong;
                assert!(check_against(&m, &s).is_some(), "{at}");
            }
        }
    }
}

/// T3272: `volar derivs --json --by-surface` holds a list of parts.
#[test]
fn derivs_by_surface_output() {
    let s = schema("derivs.schema.json");
    for flag in [&[][..], &["--mixed"]] {
        let base = ["derivs", "--json", "--by-surface", "bd.avl"];
        let v = volar(&runs_dir(), &[&base[..], flag].concat());
        assert_eq!(check_against(&v, &s), None);
        let parts = v["cases"][0]["by_surface"].as_array().unwrap();
        assert_eq!(parts.len(), 4);
        let keys: Vec<&String> = parts[0].as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 6);
        for k in keys {
            let mut m = v.clone();
            let part = m["cases"][0]["by_surface"][0].as_object_mut().unwrap();
            part.remove(k);
            assert!(check_against(&m, &s).is_some(), "without {k}");
        }
        for (at, wrong) in [
            ("", json!({})),
            ("/3/kind", json!("fuselage")),
            ("/1/neutral_point_without", json!("none")),
            ("/0/name", json!(1)),
            ("/0/derivatives/CLa", json!("1")),
            ("/0/controls/0/CD", json!(null)),
            ("/0/controls/0", json!({ "name": "elevator" })),
            ("/0/controls/0/CDff", json!(1.0)),
        ] {
            let mut m = v.clone();
            let (parent, key) = at.rsplit_once('/').unwrap_or(("", ""));
            let list = &mut m["cases"][0]["by_surface"];
            if at.is_empty() {
                *list = wrong;
            } else {
                let o = list.pointer_mut(parent).unwrap();
                match key.parse::<usize>() {
                    Ok(k) => o[k] = wrong,
                    Err(_) => o[key] = wrong,
                }
            }
            assert!(check_against(&m, &s).is_some(), "{at}");
        }
    }
}

/// T3943: `volar derivs --json --per-g` holds what one g more asks for.
#[test]
fn derivs_per_g_output() {
    let s = schema("derivs.schema.json");
    for flag in [&[][..], &["--mixed"]] {
        let base = ["derivs", "--json", "--per-g", "b737.avl"];
        let v = volar(&runs_dir(), &[&base[..], flag].concat());
        assert_eq!(check_against(&v, &s), None);
        // The aileron turns no pitching moment.
        let controls = v["cases"][0]["per_g"]["controls"].as_array().unwrap();
        assert_eq!(controls.len(), 5);
        assert!(controls[2]["deflection"].is_null(), "{}", controls[2]);
        for at in ["", "/controls/0"] {
            let here = format!("/cases/0/per_g{at}");
            let keys: Vec<String> = (v.pointer(&here).unwrap().as_object().unwrap().keys())
                .cloned()
                .collect();
            assert_eq!(keys.len(), if at.is_empty() { 5 } else { 3 });
            for k in keys {
                let mut m = v.clone();
                let object = m.pointer_mut(&here).unwrap().as_object_mut().unwrap();
                let own = object.remove(&k);
                assert!(check_against(&m, &s).is_some(), "without {k}");
                let object = m.pointer_mut(&here).unwrap().as_object_mut().unwrap();
                object.insert(k.clone(), own.unwrap());
                object.insert("other".into(), json!(1));
                assert!(check_against(&m, &s).is_some(), "other beside {k}");
                let object = m.pointer_mut(&here).unwrap().as_object_mut().unwrap();
                object.remove("other");
                object.insert(k.clone(), json!(true));
                assert!(check_against(&m, &s).is_some(), "{k} is true");
            }
        }
    }
}

/// T1161: `volar check --json --polars` against check.schema.json.
#[test]
fn check_polars_output() {
    let s = schema("check.schema.json");
    let data = workspace_root().join("tests/data/polars");
    let side = data.join("section.polars");
    let v = volar(
        &runs_dir(),
        &[
            "check",
            "--json",
            "testcdcl-section.avl",
            "--polars",
            side.to_str().unwrap(),
        ],
    );
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["polars"]["sections"], json!(2));
    for (key, wrong) in [
        ("sections", json!(-1)),
        ("tables", json!("2")),
        ("file", json!("")),
        ("extra", json!(1)),
    ] {
        let mut m = v.clone();
        m["polars"][key] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{key} {wrong}");
    }
    let mut m = v.clone();
    m["polars"] = json!({"file": "x.polars", "error": {"line": null, "message": "can't read"}});
    assert_eq!(check_against(&m, &s), None);
    m["polars"]["error"]["line"] = json!(0);
    assert!(check_against(&m, &s).is_some());
}

/// T1107: `volar modes --json --rate-terms` says so.
#[test]
fn modes_rate_terms_output() {
    let s = schema("modes.schema.json");
    let v = volar(
        &runs_dir(),
        &["modes", "--json", "--rate-terms", "plane.avl"],
    );
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["rate_terms"], json!(true));
    for wrong in [json!(false), json!("true"), json!(1)] {
        let mut m = v.clone();
        m["rate_terms"] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "rate_terms {wrong}");
    }
}

/// T1166: `volar polars --json` against `polars.schema.json`: every number
/// is the CSV's bit for bit, grouped by alpha in the order given; the
/// schema refuses a strip without `cl`, an extra key and an empty sweep,
/// and accepts a strip without a section table (null `table_cd`).
#[test]
fn polars_output() {
    let s = schema("polars.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-polars-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("polar.avl")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("test.run", "polar.run"),
        ("test.polars", "polar.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
    ] {
        std::fs::copy(data.join(from), dir.join(to)).unwrap();
    }
    let args = ["polars", "polar.avl", "--alpha=-2,0,6", "-q"];
    // T1169: the clamp notes are its only stderr lines.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args([&args[..], &["--json"]].concat())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    for line in String::from_utf8(out.stderr).unwrap().lines() {
        assert!(line.starts_with("volar polars: warning: "), "{line}");
    }
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["file"], "polar.avl");
    assert_eq!(v["run"], "polar.run");
    assert_eq!(v["polars"], "polar.polars");
    assert_eq!(v["case"], 1);
    // T1218: polar.avl has no design variables.
    assert_eq!(v["designs"], json!({}));
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(args)
        .output()
        .unwrap();
    let csv = String::from_utf8(out.stdout).unwrap();
    let rows: Vec<Vec<&str>> = csv
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect())
        .collect();
    let alphas = v["alphas"].as_array().unwrap();
    assert_eq!(alphas.len(), 3);
    let strips = rows.len() / 3;
    assert_eq!(rows.len(), 3 * strips);
    let mut nulls = 0;
    for (k, a) in alphas.iter().enumerate() {
        assert_eq!(a["alpha"].as_f64().unwrap(), [-2.0, 0.0, 6.0][k]);
        let list = a["strips"].as_array().unwrap();
        assert_eq!(list.len(), strips);
        for (j, strip) in list.iter().enumerate() {
            let row = &rows[3 * j + k];
            assert_eq!(strip["strip"].as_u64().unwrap().to_string(), row[0]);
            // The CSV's alpha is the given one back from radians.
            let back: f64 = row[3].parse().unwrap();
            assert!((back - [-2.0, 0.0, 6.0][k]).abs() < 1e-14, "{back}");
            for (i, key) in [
                (1, "re"),
                (2, "mach"),
                (4, "cl"),
                (5, "cd"),
                (6, "cm"),
                (7, "table_cd"),
                (8, "table_cm"),
            ] {
                if row[i].is_empty() {
                    // A strip without a section table (the fin's).
                    assert!(key.starts_with("table_"), "{key}");
                    assert!(strip[key].is_null(), "alpha {k} strip {j} {key}");
                    nulls += 1;
                    continue;
                }
                assert_eq!(
                    strip[key].as_f64().unwrap().to_bits(),
                    row[i].parse::<f64>().unwrap().to_bits(),
                    "alpha {k} strip {j} {key}"
                );
            }
        }
    }
    // test.polars names no fin sections: those strips have no table.
    assert!(nulls > 0);
    let mut m = v.clone();
    m["alphas"][0]["strips"][0]
        .as_object_mut()
        .unwrap()
        .remove("cl");
    assert!(check_against(&m, &s).is_some());
    let mut m = v.clone();
    m["alphas"][1]["strips"][2]["lift"] = json!(1.0);
    assert!(check_against(&m, &s).is_some());
    let mut m = v.clone();
    m["alphas"] = json!([]);
    assert!(check_against(&m, &s).is_some());
    let mut m = v.clone();
    m["alphas"][0]["strips"][0]["table_cd"] = Value::Null;
    m["alphas"][0]["strips"][0]["table_cm"] = Value::Null;
    assert_eq!(check_against(&m, &s), None);
    m["alphas"][0]["strips"][0]["cd"] = Value::Null;
    assert!(check_against(&m, &s).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1171: `volar solve --json --polars` lists each case's clamped strips
/// (`clamped`): at alpha 30 exactly `solve_with_span_polars_clamps`' strips
/// and kinds at that state, at the run file's alpha none; the plain JSON
/// has no `clamped` key; the schema refuses a strip number 0 and a
/// missing kind.
#[test]
fn solve_polars_clamped() {
    use volar_aero::polar::{PolarSession, solve_with_span_polars_clamps};
    let s = schema("solve.schema.json");
    let dir =
        std::env::temp_dir().join(format!("volar-json-clamped-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        runs_dir().join("testcdcl-section.avl"),
        dir.join("testcdcl-section.avl"),
    )
    .unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["section.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(data.join("section.run")).unwrap();
    let steep = run.replacen(
        " alpha        ->  alpha       =   5.72958",
        " alpha        ->  alpha       =   30.0000",
        1,
    );
    assert_ne!(run, steep);
    std::fs::write(dir.join("testcdcl-section.run"), &run).unwrap();
    std::fs::write(dir.join("steep.run"), &steep).unwrap();
    let solve = |run: &str, polars: bool| -> Value {
        let mut args = vec![
            "solve",
            "testcdcl-section.avl",
            "--run",
            run,
            "--json",
            "-q",
        ];
        if polars {
            args.extend(["--polars", "section.polars"]);
        }
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    // The library's clamps at the steep run file's state.
    std::fs::copy(dir.join("steep.run"), dir.join("lib.run")).unwrap();
    std::fs::copy(dir.join("testcdcl-section.avl"), dir.join("lib.avl")).unwrap();
    std::fs::copy(dir.join("section.polars"), dir.join("lib.polars")).unwrap();
    let case = volar_io::case::load(&dir.join("lib.avl")).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, false).unwrap();
    let session = PolarSession::for_case(&case, &mesh, 0).unwrap().unwrap();
    let point = volar_aero::operating_point(
        &case.run,
        &case.avl.header,
        mesh.n_controls,
        0,
        volar_aero::AxisOptions::default(),
    )
    .unwrap();
    let prep =
        volar_aero::Prepared::new(&case.avl, &mesh, point.mach, point.xyz_ref, point.xyz_ref)
            .unwrap();
    let (_, clamps) = solve_with_span_polars_clamps(
        &prep,
        &case.avl,
        &mesh,
        &point,
        &[],
        Some(&session.polars),
        &session.conditions.reynolds,
    )
    .unwrap();
    assert!(!clamps.is_empty());
    let want: Vec<Value> = clamps
        .iter()
        .map(|&(j, c)| json!({"strip": j + 1, "cl": c.cl, "reynolds": c.reynolds, "mach": c.mach}))
        .collect();
    let v = solve("steep.run", true);
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["cases"][0]["clamped"], Value::Array(want));
    let v0 = solve("testcdcl-section.run", true);
    assert_eq!(check_against(&v0, &s), None);
    assert_eq!(v0["cases"][0]["clamped"], json!([]));
    let plain = solve("steep.run", false);
    assert_eq!(check_against(&plain, &s), None);
    assert!(plain["cases"][0].get("clamped").is_none());
    let mut m = v.clone();
    m["cases"][0]["clamped"][0]["strip"] = json!(0);
    assert!(check_against(&m, &s).is_some());
    let mut m = v.clone();
    m["cases"][0]["clamped"][0]
        .as_object_mut()
        .unwrap()
        .remove("mach");
    assert!(check_against(&m, &s).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3212: `volar trim --json --trim-convergence`'s object, whose every key is
/// needed and no other allowed.
#[test]
fn trim_convergence() {
    let s = schema("solve.schema.json");
    let args = ["trim", "--json", "-q", "plane.avl", "--trim-convergence"];
    let v = volar(&volar_testdata::runs_dir(), &args);
    assert_eq!(check_against(&v, &s), None);
    let at = "/cases/0/trim_convergence";
    let four = ["mesh", "twice", "extrapolated", "error"];
    for (place, keys) in [
        (at.to_string(), &["moved", "CL", "CDind"][..]),
        (format!("{at}/moved/0"), &["name"]),
        (format!("{at}/moved/0"), &four),
        (format!("{at}/CL"), &four),
        (format!("{at}/CDind"), &four),
    ] {
        for key in keys {
            let mut bad = v.clone();
            let d = bad.pointer_mut(&place).unwrap().as_object_mut().unwrap();
            d.remove(*key).unwrap();
            assert!(check_against(&bad, &s).is_some(), "without {place}/{key}");
        }
        let mut bad = v.clone();
        bad.pointer_mut(&place).unwrap()["more"] = json!(1);
        assert!(check_against(&bad, &s).is_some(), "an extra key in {place}");
    }
}

/// T1601: `volar solve --json --convergence` (T3205: and `volar trim`'s)
/// gives each case `convergence`, whose every key is needed and no other allowed.
#[test]
fn solve_convergence() {
    let s = schema("solve.schema.json");
    let runs = volar_testdata::runs_dir();
    let of = |command| [command, "--json", "-q", "plane.avl", "--convergence"];
    let trimmed = volar(&runs, &of("trim"));
    assert!(trimmed["cases"][0]["convergence"].is_object());
    assert_eq!(check_against(&trimmed, &s), None);
    let v = volar(&runs, &of("solve"));
    assert_eq!(check_against(&v, &s), None);
    let at = "/cases/0/convergence";
    for (place, keys) in [
        (at.to_string(), &["CL", "CDind"][..]),
        (
            format!("{at}/CDind"),
            &["mesh", "twice", "extrapolated", "error"][..],
        ),
    ] {
        for key in keys {
            let mut bad = v.clone();
            let d = bad.pointer_mut(&place).unwrap().as_object_mut().unwrap();
            d.remove(*key).unwrap();
            assert!(check_against(&bad, &s).is_some(), "without {key}");
        }
        let mut bad = v.clone();
        bad.pointer_mut(&place).unwrap()["more"] = json!(1);
        assert!(check_against(&bad, &s).is_some(), "an extra key");
    }
}

/// T3234: `volar solve --json --whole-angles` gives each case `whole_angles`,
/// whose keys are those of `totals`, every one needed.
#[test]
fn solve_whole_angles() {
    let s = schema("solve.schema.json");
    let runs = volar_testdata::runs_dir();
    let v = volar(
        &runs,
        &["solve", "--json", "-q", "plane.avl", "--whole-angles"],
    );
    assert_eq!(check_against(&v, &s), None);
    let c = &v["cases"][0];
    let keys = |k: &str| {
        c[k].as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(keys("whole_angles"), keys("totals"));
    for key in keys("totals") {
        let mut bad = v.clone();
        let of = bad["cases"][0]["whole_angles"].as_object_mut().unwrap();
        of.remove(&key).unwrap();
        assert!(check_against(&bad, &s).is_some(), "without {key}");
    }
    let mut bad = v.clone();
    bad["cases"][0]["whole_angles"]["more"] = json!(1);
    assert!(check_against(&bad, &s).is_some());
}

/// T3246: `volar trim --json --whole-angles` gives each case
/// `whole_angle_trim`: its `state`, `controls` and `totals` in the shapes of
/// the case's own, every key needed.
#[test]
fn trim_whole_angles() {
    let s = schema("solve.schema.json");
    let runs = volar_testdata::runs_dir();
    let v = volar(
        &runs,
        &["trim", "--json", "-q", "plane.avl", "--whole-angles"],
    );
    assert_eq!(check_against(&v, &s), None);
    let c = &v["cases"][0];
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    let whole = &c["whole_angle_trim"];
    assert_eq!(keys(whole), ["controls", "state", "totals"]);
    for part in ["state", "totals"] {
        assert_eq!(keys(&whole[part]), keys(&c[part]));
        for key in keys(&whole[part]) {
            let mut bad = v.clone();
            let of = bad["cases"][0]["whole_angle_trim"][part].as_object_mut();
            of.unwrap().remove(&key).unwrap();
            assert!(check_against(&bad, &s).is_some(), "without {part}'s {key}");
        }
    }
    for part in keys(whole) {
        let mut bad = v.clone();
        let of = bad["cases"][0]["whole_angle_trim"].as_object_mut();
        of.unwrap().remove(&part).unwrap();
        assert!(check_against(&bad, &s).is_some(), "without {part}");
    }
    let mut bad = v.clone();
    bad["cases"][0]["whole_angle_trim"]["controls"][0]["name"] = json!(1);
    assert!(check_against(&bad, &s).is_some());
}

/// T2714: `volar solve --json --polars --decamber` gives each case
/// `decambered`, with a polar on every section of plane.avl but its
/// first surface's: before stall and past it (alpha 22) against the schema,
/// which refuses each number, key and strip that is wrong. T3627: with
/// `--whole-angles` also `whole_angles_decambered`, of the same shape. T3655:
/// with `--extend-polars` `made_up` in both, and `extended_polars`.
#[test]
fn solve_decambered() {
    let s = schema("solve.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-decambered-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in ["avl", "run", "mass"] {
        let name = format!("plane.{e}");
        std::fs::copy(runs_dir().join(&name), dir.join(&name)).unwrap();
    }
    let mut csv = String::from("re,mach,alpha,cl,cd,cm\n");
    for a in -40..=60 {
        let r = f64::from(a).to_radians();
        csv += &format!("1e6,0,{a},{},0.01,0\n", (4.0 * r).sin() * 1.5);
    }
    std::fs::write(dir.join("stall.csv"), csv).unwrap();
    let case = volar_io::case::load(&dir.join("plane.avl")).unwrap();
    let (mut side, mut named) = (String::new(), Vec::new());
    for f in &case.avl.surfaces {
        if named.contains(&f.name) {
            continue;
        }
        named.push(f.name.clone());
        for k in 1..=f.sections.len() {
            if named.len() > 1 {
                side += &format!("{}, {k}, stall.csv\n", f.name.trim());
            }
        }
    }
    assert!(named.len() > 1);
    std::fs::write(dir.join("some.polars"), &side).unwrap();
    let first = case.avl.surfaces[0].name.trim();
    for k in 1..=case.avl.surfaces[0].sections.len() {
        side += &format!("{first}, {k}, stall.csv\n");
    }
    std::fs::write(dir.join("all.polars"), side).unwrap();
    let solve_with = |more: &[&str], polars: &str, alpha: &str| -> Value {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args([
                "solve",
                "--json",
                "plane.avl",
                "--decamber",
                "--whole-angles",
                "--control=elevator=0",
            ])
            .args(more)
            .args(["--polars", polars, "--alpha", alpha])
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(0), "{err}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let solve = |polars: &str, alpha: &str| solve_with(&[], polars, alpha);
    let on = solve_with(&["--extend-polars"], "all.polars", "22");
    assert_eq!(check_against(&on, &s), None);
    for (at, wrong) in [
        ("/extended_polars/above", json!("60")),
        ("/extended_polars/left", json!(-1)),
        ("/cases/0/decambered/made_up", json!([0])),
        ("/cases/0/whole_angles_decambered/made_up", json!(null)),
    ] {
        let mut bad = on.clone();
        *bad.pointer_mut(at).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{at} {wrong}");
    }
    let calm = solve("some.polars", "2");
    let past = solve("all.polars", "22");
    for v in [&calm, &past] {
        assert_eq!(check_against(v, &s), None);
        for of in ["decambered", "whole_angles_decambered"] {
            for key in ["CL", "CDvis", "stalled", "warning", "strips"] {
                let mut bad = v.clone();
                let d = bad["cases"][0][of].as_object_mut().unwrap();
                d.remove(key).unwrap();
                assert!(check_against(&bad, &s).is_some(), "{of} without {key}");
            }
            let mut bad = v.clone();
            bad["cases"][0][of]["more"] = json!(1);
            assert!(check_against(&bad, &s).is_some(), "{of} with an extra key");
        }
    }
    let strips = |v: &Value| {
        v["cases"][0]["decambered"]["strips"]
            .as_array()
            .unwrap()
            .clone()
    };
    let bare = |v: &Value| strips(v).iter().filter(|r| r["margin"].is_null()).count();
    assert!(bare(&calm) > 0 && bare(&calm) < strips(&calm).len());
    assert_eq!(bare(&past), 0);
    assert_eq!(calm["cases"][0]["decambered"]["stalled"], json!([]));
    assert!(calm["cases"][0]["decambered"]["warning"].is_null());
    assert!(past["cases"][0]["decambered"]["warning"].is_string());
    for (at, wrong) in [
        ("CL", json!(null)),
        ("CDvis", json!(null)),
        ("stalled", json!([0])),
        ("warning", json!("")),
        ("strips/0/strip", json!(0)),
        ("strips/0/cl", json!(null)),
        ("strips/0/cd", json!("0.01")),
        ("strips/0/margin", json!("small")),
        ("strips/0/alpha_eff", json!([1.0])),
    ] {
        let mut bad = past.clone();
        *bad.pointer_mut(&format!("/cases/0/decambered/{at}"))
            .unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{at} {wrong}");
    }
    for key in [
        "strip",
        "cl",
        "cd",
        "decambering",
        "alpha_eff",
        "alpha_stall",
        "margin",
    ] {
        let mut bad = past.clone();
        let row = bad.pointer_mut("/cases/0/decambered/strips/0").unwrap();
        row.as_object_mut().unwrap().remove(key).unwrap();
        assert!(check_against(&bad, &s).is_some(), "without {key}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2712: `volar stall --json` against `stall.schema.json`: a sweep past
/// stall with an unsolved state, one with no state solved and one stalled
/// from the start pass; a missing or extra key and wrong values don't.
#[test]
fn stall_output() {
    let s = schema("stall.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-stall-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "test.run", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["stall.polars", "stall.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let stall = |alpha: &str, code: i32| -> Value {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["stall", "test.avl", "--polars", "stall.polars", "--json"])
            .args(["--alpha", alpha])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{alpha}");
        let v = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None, "{alpha}");
        v
    };
    let v = stall("0:20:11,26", 1);
    let points = v["points"].as_array().unwrap();
    assert_eq!(points.len(), 12);
    assert!(points[0]["warning"].is_null() && points[10]["warning"].is_string());
    // T4060: with half the wing's area; lsp_stall.rs compares it with `volar check`'s.
    let doubt = |values: Value, message: Value| {
        let mut m = v.clone();
        m["reference_doubts"] = json!([{"values": values, "message": message}]);
        check_against(&m, &s)
    };
    assert_eq!(doubt(json!(["Sref"]), json!("half")), None);
    assert!(doubt(json!(["Xref"]), json!("far")).is_some());
    assert!(doubt(json!([]), json!("half")).is_some());
    assert!(doubt(json!(["Bref"]), json!(5)).is_some());
    assert!(points[11]["CL"].is_null() && points[11]["message"].is_string());
    let nearest = points.iter().any(|p| p["on_branch"] == false);
    assert!(nearest, "a state off the branch");
    assert!(stall("60", 1)["CLmax"].is_null());
    assert!(stall("0,4", 0)["onset"].is_null());
    assert!(stall("14", 0)["onset"]["below"].is_null());
    // T3010, T3703: T3706: the six keys of --damping.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["stall", "test.avl", "--polars", "stall.polars", "--json"])
        .args(["--alpha", "0,26", "--damping"])
        .output()
        .unwrap();
    let rolling: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&rolling, &s), None);
    assert!(rolling["points"][0]["Clp"].is_number() && rolling["points"][1]["Clp"].is_null());
    for (key, wrong) in [
        ("Clp", json!("-0.5")),
        ("Cl_d", json!({"flap": "0"})),
        ("Cnp", json!("0")),
        ("Clr", json!("0")),
        ("Cnr", json!([0])),
        ("Cn_d", json!({"flap": "0"})),
    ] {
        assert!(!rolling["points"][0][key].is_null(), "{key}");
        let mut bad = rolling.clone();
        bad["points"][0][key] = wrong;
        assert!(check_against(&bad, &s).is_some(), "{key}");
    }
    // T3708: and where the rolls turn round.
    let none = json!({"Clp": null, "Cl_d": {}});
    assert_eq!(rolling.get("roll_reversals"), Some(&none));
    let one = json!({"alpha": 11.0, "except": 1});
    for (value, valid) in [
        (json!({"Clp": one, "Cl_d": {"aileron": one}}), true),
        (json!({"Clp": one}), false),
        (json!({"Clp": null, "Cl_d": {"aileron": null}}), false),
        (json!({"Clp": {"alpha": 11.0}, "Cl_d": {}}), false),
        (
            json!({"Clp": {"alpha": 11.0, "except": -1}, "Cl_d": {}}),
            false,
        ),
    ] {
        let mut other = rolling.clone();
        other["roll_reversals"] = value;
        assert_eq!(check_against(&other, &s).is_none(), valid, "{other}");
        // T3712: that of a stall upside down is there with something in it alone.
        let mut down = rolling.clone();
        down["roll_reversals_down"] = other["roll_reversals"].take();
        assert_eq!(check_against(&down, &s).is_none(), valid, "{down}");
    }
    // T3382: the steady rolls of --autorotation.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(workspace_root().join("tests/data/dropped-wing"))
        .args(["stall", "wing.avl", "--json"])
        .args(["--alpha", "0,20,80", "--autorotation"])
        .output()
        .unwrap();
    let rolls: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&rolls, &s), None);
    let side = rolls["points"][1]["autorotation"]["left"].as_object();
    assert!(side.is_some_and(|s| s["rate"].is_number() && s.len() == 9));
    assert!(rolls["points"][2]["autorotation"].is_null());
    for key in side.unwrap().keys() {
        let mut bad = rolls.clone();
        let left = &mut bad["points"][1]["autorotation"]["left"];
        left.as_object_mut().unwrap().remove(key).unwrap();
        assert!(check_against(&bad, &s).is_some(), "{key}");
        let mut bad = rolls.clone();
        bad["points"][1]["autorotation"]["left"][key] = json!(true);
        assert!(check_against(&bad, &s).is_some(), "{key}");
    }
    // T3417: 80 degrees have no solution there.
    assert_eq!(rolls.get("autorotation_from"), Some(&Value::Null));
    for (from, valid) in [
        (json!(17.5), true),
        (json!("17"), false),
        (json!([1]), false),
    ] {
        let mut other = rolls.clone();
        other["autorotation_from"] = from;
        assert_eq!(check_against(&other, &s).is_none(), valid);
    }
    let mut bad = rolls.clone();
    let sides = bad["points"][1]["autorotation"].as_object_mut().unwrap();
    sides.remove("right").unwrap();
    assert!(check_against(&bad, &s).is_some());
    // T3448: the two keys of --cm-zero, also with several deflections.
    let trimmed = |more: &[&str]| {
        let own = more.iter().any(|m| m.starts_with("--cm-zero"));
        let held = ["--cm-zero=elevator"];
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["stall", "test.avl", "--polars", "stall.polars", "--json"])
            .args(&["--alpha=0,60"][usize::from(more.iter().any(|m| m.starts_with("--alpha")))..])
            .args(&held[usize::from(own)..])
            .args(more)
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None);
        assert_eq!(v["cm_zero"], "elevator");
        v
    };
    let held = trimmed(&[]);
    assert!(held["points"][0]["trim"].is_number());
    assert!(held["points"][1]["trim"].is_null() && held["points"][1]["CL"].is_null());
    let mut bad = held.clone();
    bad["points"][0]["trim"] = json!("1");
    assert!(check_against(&bad, &s).is_some());
    let mut bad = held.clone();
    bad["cm_zero"] = json!(3);
    assert!(check_against(&bad, &s).is_some());
    let held = trimmed(&["--control=flap=0,5"]);
    assert!(held["deflections"][1]["points"][0]["trim"].is_number());
    // T3538: where it holds the moment and why not further, in both.
    for (at, v) in [("/held", trimmed(&[])), ("/deflections/1/held", held)] {
        let keys = v.pointer(at).and_then(Value::as_object).unwrap();
        assert_eq!(keys.len(), 4, "{at}");
        assert_eq!((&keys["from"], &keys["next"]), (&json!(0.0), &json!(60.0)));
        for key in keys.keys() {
            let mut bad = v.clone();
            bad.pointer_mut(at).unwrap()[key] = json!(true);
            assert!(check_against(&bad, &s).is_some(), "{at} {key}");
            let mut bad = v.clone();
            let of = bad.pointer_mut(at).unwrap().as_object_mut().unwrap();
            of.remove(key).unwrap();
            assert!(check_against(&bad, &s).is_some(), "{at} without {key}");
        }
    }
    // T3453: --cg's key is in the heading of both.
    for more in [&["--cg=0.3"][..], &["--cg=0.3", "--control=flap=0,5"]] {
        let mut held = trimmed(more);
        assert_eq!(held["X_cg"], json!(0.3));
        held["X_cg"] = json!("0.3");
        assert!(check_against(&held, &s).is_some());
    }
    // T3455: several places of it.
    let mut places = trimmed(&["--cg=0.2,0.3"]);
    assert_eq!(places["places"][1]["X_cg"], json!(0.3));
    assert!(places["places"][0]["points"][0]["trim"].is_number());
    for (key, bad) in [("X_cg", json!("0.3")), ("deflection", json!(1))] {
        let mut wrong = places.clone();
        wrong["places"][1][key] = bad;
        assert!(check_against(&wrong, &s).is_some(), "{key}");
    }
    places["points"] = json!([]);
    assert!(check_against(&places, &s).is_some());
    // T3461: so is --extend-polars'.
    for more in [
        &["--extend-polars"][..],
        &["--extend-polars", "--control=flap=0,5"],
    ] {
        let held = trimmed(more);
        assert!(held["extended_polars"]["above"].is_number(), "{held}");
        for (key, bad) in [
            ("above", json!("20")),
            ("below", json!("20")),
            ("left", json!(-1)),
            ("more", json!(1)),
        ] {
            let mut wrong = held.clone();
            wrong["extended_polars"][key] = bad;
            assert!(check_against(&wrong, &s).is_some(), "{key}");
        }
        // T3469: the strips on a made-up part.
        for at in ["/points/0/made_up", "/deflections/1/points/0/made_up"] {
            let mut wrong = held.clone();
            if let Some(strips) = wrong.pointer_mut(at) {
                assert!(strips.is_array(), "{strips}");
                *strips = json!([0]);
                assert!(check_against(&wrong, &s).is_some(), "{at}");
            }
        }
    }
    // T3480: the stops of the control that holds the moment, one that it never
    // stays within, and each place its own.
    for more in [&[][..], &["--cg=0.2,0.3"]] {
        for stops in ["--cm-zero=elevator=-5:15", "--cm-zero=elevator=40:50"] {
            let v = trimmed(&[&[stops], more].concat());
            let of = v.pointer("/places/1").unwrap_or(&v);
            assert_eq!(of["stops"]["CLmax"].is_null(), stops.ends_with("40:50"));
            assert_eq!(check_against(&v, &s), None, "{stops}");
        }
    }
    // T3473: the peak at the stall, in each kind of table.
    for mut v in [
        trimmed(&[]),
        trimmed(&["--control=flap=0,5"]),
        trimmed(&["--cg=0.2,0.3"]),
    ] {
        let at = ["/deflections/0", "/places/0", ""];
        let at = at.into_iter().find(|at| v.pointer(at).is_some()).unwrap();
        v.pointer_mut(at).unwrap()["first_peak"] = json!({"CL": 1.2, "alpha": 6.0});
        assert_eq!(check_against(&v, &s), None, "{at}");
        v.pointer_mut(at).unwrap()["first_peak"] = json!({"CL": 1.2});
        assert!(check_against(&v, &s).is_some(), "{at}");
    }
    // T3485: the largest lift at an end of the angles, in each kind of table.
    for more in [&[][..], &["--control=flap=0,5"], &["--cg=0.2,0.3"]] {
        for (alphas, end) in [("2,4", "largest"), ("12,16", "least"), ("4", "only")] {
            let alphas = format!("--alpha={alphas}");
            let mut v = trimmed(&[&[&*alphas], more].concat());
            let at = ["/deflections/1", "/places/1", ""];
            let at = at.into_iter().find(|at| v.pointer(at).is_some()).unwrap();
            assert_eq!(v.pointer(at).unwrap()["CLmax_at_end"], end, "{at}");
            assert_eq!(check_against(&v, &s), None, "{at}");
            v.pointer_mut(at).unwrap()["CLmax_at_end"] = json!("last");
            assert!(check_against(&v, &s).is_some(), "{at}");
        }
    }
    // T3487: the largest lift in fine steps, in each kind of table.
    for more in [&[][..], &["--control=flap=0,5"], &["--cg=0.2,0.3"]] {
        let mut v = trimmed(&[&["--refine"], more].concat());
        let at = ["/deflections/1", "/places/1", ""];
        let at = at.into_iter().find(|at| v.pointer(at).is_some()).unwrap();
        assert_eq!(v.pointer(at).unwrap()["refined"]["of"], "CLmax", "{at}");
        assert_eq!(check_against(&v, &s), None, "{at}");
        // T3490: only ever true.
        for (given, ok) in [(true, true), (false, false)] {
            let mut v = v.clone();
            v.pointer_mut(at).unwrap()["refined"]["from_stalled"] = json!(given);
            assert_eq!(check_against(&v, &s).is_none(), ok, "{at}");
        }
        // T3560, T3561: the least one has the same keys, in each kind too.
        let mut least = v.clone();
        let of = least.pointer_mut(at).unwrap();
        of["refined_least"] = of["refined"].clone();
        of["refined_least"]["of"] = json!("CLmin");
        assert_eq!(check_against(&least, &s), None, "{at}");
        least.pointer_mut(at).unwrap()["refined_least"] = json!(-1.2);
        assert!(check_against(&least, &s).is_some(), "{at}");
        v.pointer_mut(at).unwrap()["refined"]["of"] = json!("onset");
        assert!(check_against(&v, &s).is_some(), "{at}");
    }
    // T3749: the angle of a lift, one that no angle has, and one per deflection.
    for (cl, more, has) in [
        ("0.8", &["--induced-drag"][..], true),
        ("9", &[], false),
        ("0.8", &["--control=flap=0,10"], true),
    ] {
        let asked = format!("--at-cl={cl}");
        let v = trimmed(&[&["--alpha=-6:8:8", &asked[..]], more].concat());
        assert_eq!(check_against(&v, &s), None);
        let list = v.get("deflections").is_some();
        let of = |v: &mut Value| match list {
            true => v["deflections"][0]["at_CL"].take(),
            false => v["at_CL"].take(),
        };
        let at = of(&mut v.clone());
        assert_eq!(at["alpha"].is_number(), has, "{v}");
        for (key, value) in [
            ("message", if has { json!("x") } else { Value::Null }),
            ("stalled", json!(-1)),
            ("other", json!(1)),
            ("CL", Value::Null),
        ] {
            let mut bad = v.clone();
            let side = if list {
                &mut bad["deflections"][0]
            } else {
                &mut bad
            };
            side["at_CL"][key] = value;
            assert!(check_against(&bad, &s).is_some(), "{key}");
        }
    }
    // T3753: a list for several lifts, each entry as for one.
    for more in [&[][..], &["--control=flap=0,10"], &["--cg=0.4,0.5"]] {
        let v = trimmed(&[&["--alpha=-6:8:8", "--at-cl=0.8,9"], more].concat());
        assert_eq!(check_against(&v, &s), None);
        let at = match more {
            [] => "/at_CL",
            [one] if one.contains("cg") => "/places/0/at_CL",
            _ => "/deflections/0/at_CL",
        };
        assert_eq!(v.pointer(at).unwrap().as_array().unwrap().len(), 2, "{at}");
        for (path, value) in [
            ("/0/stalled", json!(-1)),
            ("/1/message", Value::Null),
            ("", json!(1)),
        ] {
            let mut bad = v.clone();
            *bad.pointer_mut(&format!("{at}{path}")).unwrap() = value;
            assert!(check_against(&bad, &s).is_some(), "{at}{path}");
        }
        let mut one = v.clone();
        one.pointer_mut(at).unwrap().as_array_mut().unwrap().pop();
        assert!(check_against(&one, &s).is_some(), "one lift is no list");
    }
    // T3788: the same for the speeds of level flight, each with its speed.
    for more in [&[][..], &["--control=flap=0,10"], &["--cg=0.4,0.5"]] {
        let own = match more {
            [] => "",
            [one] if one.contains("cg") => "/places/0",
            _ => "/deflections/0",
        };
        let at = format!("{own}/at_speed");
        let v = trimmed(&[&["--alpha=-6:8:8", "--at-speed=0.5,0.1"], more].concat());
        assert_eq!(check_against(&v, &s), None);
        let alphas = [0, 1].map(|k| v.pointer(&at).unwrap()[k]["alpha"].is_number());
        assert_eq!(alphas, [true, false], "{v}");
        let one = trimmed(&[&["--alpha=-6:8:8", "--at-speed=0.5"], more].concat());
        assert_eq!(check_against(&one, &s), None);
        for k in ["/0", "/1", ""] {
            let from = if k.is_empty() { &one } else { &v };
            for key in ["speed", "CL", "message"] {
                let mut bad = from.clone();
                let entry = bad.pointer_mut(&format!("{at}{k}")).unwrap();
                entry.as_object_mut().unwrap().remove(key).unwrap();
                assert!(check_against(&bad, &s).is_some(), "{at}{k} {key}");
            }
            let mut bad = from.clone();
            bad.pointer_mut(&format!("{at}{k}")).unwrap()["speed"] = json!("30");
            assert!(check_against(&bad, &s).is_some(), "{at}{k}");
        }
        let mut short = v.clone();
        let list = short.pointer_mut(&at).unwrap().as_array_mut().unwrap();
        list.pop();
        assert!(check_against(&short, &s).is_some(), "one speed is no list");
    }
    // T3734, T3735: the best glide, and that between the angles.
    let glide = |more: &[&str]| trimmed(&[&["--alpha=-7:8:6", "--induced-drag"], more].concat());
    let fine = glide(&["--refine"]);
    assert!(fine["best_glide"]["refined"]["CL/CD"].is_number(), "{fine}");
    assert_eq!(check_against(&fine, &s), None);
    assert_eq!(check_against(&glide(&[]), &s), None);
    for (key, value, ok) in [
        ("from_stalled", json!(true), true),
        ("from_stalled", json!(false), false),
        ("trim", json!(2.5), true),
        ("alpha", json!("4"), false),
        ("of", json!("CLmax"), false),
    ] {
        let mut bad = fine.clone();
        bad["best_glide"]["refined"][key] = value;
        assert_eq!(check_against(&bad, &s).is_none(), ok, "{key}");
    }
    // T3972: the drag of what has no strips.
    let other = glide(&["--refine", "--other-drag=0.02"]);
    assert_eq!(other["best_glide"]["other_drag"], json!(0.02));
    assert_eq!(check_against(&other, &s), None);
    for value in [json!(-0.02), json!("0.02"), Value::Null] {
        let mut bad = other.clone();
        bad["best_glide"]["other_drag"] = value;
        assert!(check_against(&bad, &s).is_some());
    }
    // T3999: each state's speed and sink rate, of one curve and of several, and
    // with the sample's velocity of zero replaced the speed of its polars.
    std::fs::copy(data.join("test.run"), dir.join("flown.run")).unwrap();
    for (more, points) in [
        (&[][..], "/points/3"),
        (&["--control=flap=0,10"], "/deflections/1/points/3"),
        (&["--cg=0.4,0.5"], "/places/1/points/3"),
    ] {
        let flown = glide(&[&["--run=flown.run", "--speed-polar", "--own-speed"], more].concat());
        for key in ["speed", "sink", "own_speed"] {
            let at = format!("{points}/{key}");
            assert!(flown.pointer(&at).unwrap().is_number(), "{at}");
            for (value, ok) in [(json!(null), true), (json!("3"), false)] {
                let mut other = flown.clone();
                *other.pointer_mut(&at).unwrap() = value;
                assert_eq!(check_against(&other, &s).is_none(), ok, "{at}");
            }
        }
    }
    // T4001: and each one's rolls, with the angles where they turn round.
    for (more, row) in [
        (&["--control=flap=0,10"][..], "/deflections/1"),
        (&["--cg=0.4,0.5"], "/places/1"),
    ] {
        let rolls = trimmed(&[&["--alpha=0,16", "--damping", "--autorotation"], more].concat());
        for (key, wrong) in [
            ("roll_reversals", json!({"Clp": null})),
            ("autorotation_from", json!("16")),
        ] {
            let at = format!("{row}/{key}");
            assert!(rolls.pointer(&at).is_some(), "{at}");
            let mut bad = rolls.clone();
            *bad.pointer_mut(&at).unwrap() = wrong;
            assert!(check_against(&bad, &s).is_some(), "{at}");
        }
    }
    let mut bad = fine;
    bad["best_glide"]["refined"] = Value::Null;
    assert!(check_against(&bad, &s).is_some());
    // T3049: several deflections of a control, one of them outside its flap
    // table.
    let wing = workspace_root().join("tests/data/flap-tables");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&wing)
        .args(["stall", "wing.avl", "--alpha=0,40", "--control=flap=10,25"])
        .arg("--json")
        .output()
        .unwrap();
    let many: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&many, &s), None);
    assert!(many["deflections"][1]["message"].is_string());
    for key in ["control", "deflections", "file", "designs"] {
        let mut bad = many.clone();
        bad.as_object_mut().unwrap().remove(key).unwrap();
        assert!(check_against(&bad, &s).is_some(), "{key}");
    }
    let row = many["deflections"][0].as_object().unwrap();
    // T3485: with the one that is there only at an end of the angles.
    assert_eq!((row.len(), &row["CLmax_at_end"]), (6, &json!("least")));
    for key in row.keys().filter(|key| *key != "CLmax_at_end") {
        let mut bad = many.clone();
        let row = bad["deflections"][0].as_object_mut().unwrap();
        row.remove(key).unwrap();
        assert!(check_against(&bad, &s).is_some(), "{key}");
    }
    for (at, wrong) in [
        ("/control", json!("")),
        ("/deflections", json!([many["deflections"][0]])),
        ("/deflections/0/deflection", json!(null)),
        ("/deflections/0/message", json!("")),
        ("/deflections/0/points", json!(null)),
        ("/deflections/0/points/0/CL_lattice", json!(null)),
    ] {
        let mut bad = many.clone();
        *bad.pointer_mut(at).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{at} {wrong}");
    }
    // Not both kinds of table at once.
    let mut both = v.clone();
    both["control"] = json!("flap");
    both["deflections"] = many["deflections"].clone();
    assert!(check_against(&both, &s).is_some());
    // T2734: the rule's three keys.
    let mut rule = v.clone();
    rule["trim_with_polars"] = json!(true);
    rule["karman_tsien"] = json!(true);
    rule["critical_mach_strips"] = json!([1, 2]);
    rule["near_critical_strips"] = json!([]);
    assert_eq!(check_against(&rule, &s), None);
    for (key, wrong) in [
        ("swept", json!("no")),
        ("trim_with_polars", json!(false)),
        ("karman_tsien", json!(false)),
        ("critical_mach_strips", json!([0])),
        ("near_critical_strips", json!(null)),
    ] {
        let mut bad = rule.clone();
        bad[key] = wrong;
        assert!(check_against(&bad, &s).is_some(), "{key}");
    }
    // Each object needs every one of its keys, and no other.
    let mut checked = 0;
    for at in ["", "/points/0", "/CLmax", "/onset", "/onset/at"] {
        let object = v.pointer(at).unwrap().as_object().unwrap();
        for key in object.keys() {
            let mut bad = v.clone();
            let o = bad.pointer_mut(at).unwrap().as_object_mut().unwrap();
            o.remove(key).unwrap();
            assert!(check_against(&bad, &s).is_some(), "{at} without {key}");
            checked += 1;
        }
        let mut bad = v.clone();
        bad.pointer_mut(at).unwrap()["more"] = json!(1);
        assert!(check_against(&bad, &s).is_some(), "{at} with an extra key");
    }
    assert_eq!(checked, 11 + 10 + 2 + 4 + 3);
    for (at, wrong) in [
        ("/file", json!("")),
        ("/case", json!(0)),
        ("/Mach", json!(null)),
        ("/designs", json!(null)),
        ("/designs", json!({"twist": "1"})),
        ("/points", json!([])),
        ("/points/0/alpha", json!("0")),
        ("/points/0/CL_lattice", json!(null)),
        ("/points/0/CDvis", json!("0.01")),
        ("/points/0/stalled", json!([0])),
        ("/points/0/on_branch", json!("yes")),
        ("/points/0/from", json!("zero decambering")),
        ("/points/11/message", json!("")),
        ("/CLmax/CL", json!(null)),
        ("/onset/alpha", json!(null)),
        ("/onset/at", json!(null)),
        ("/onset/at/strip", json!(0)),
        ("/onset/message", json!(1)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(at).unwrap() = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{at} {wrong}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3001: with `--polars` each strip of `volar solve --json` and of `volar
/// trim --json` says where its profile drag comes from (`drag_source`): on
/// test.avl with a `CDCL` line on its fin, the wing's and tail's strips a
/// section polar, the fin's their line, and without the lines nowhere;
/// each word is `StripWeight::drag_source`'s of that strip. Without
/// `--polars` no strip has the key; the schema refuses another word.
#[test]
fn solve_polars_drag_source() {
    use volar_aero::polar::{DragSource, read_side_file, strip_weights};
    let s = schema("solve.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-source-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.polars", "test.run", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let model = std::fs::read_to_string(runs_dir().join("test.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut fin = model.clone();
    for line in [
        "0.0     0.     0.0     0.7     0.    0          0\n",
        "0.14    0.     1.0     0.42    0.    0          0\n",
    ] {
        assert_eq!(fin.matches(line).count(), 1, "{line}");
        fin = fin.replace(line, &format!("{line}CDCL\n-1.0 0.02 0.0 0.009 1.0 0.03\n"));
    }
    std::fs::write(dir.join("test.avl"), &model).unwrap();
    std::fs::write(dir.join("fin.avl"), &fin).unwrap();
    let json_of = |args: &[&str]| -> Value {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .args(["--run", "test.run", "--json", "-q"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let sources = |case: &Value| -> Vec<Option<Value>> {
        let surfaces = case["surfaces"].as_array().unwrap();
        let strips = surfaces
            .iter()
            .flat_map(|s| s["strips"].as_array().unwrap());
        strips.map(|s| s.get("drag_source").cloned()).collect()
    };
    for (model, counts) in [("test.avl", [36, 0, 5]), ("fin.avl", [36, 5, 0])] {
        let case = volar_io::case::load(&dir.join(model)).unwrap();
        let text = std::fs::read_to_string(dir.join("test.polars")).unwrap();
        let side = read_side_file(&text, &case.avl, &dir).unwrap();
        let mut n = [0; 3];
        let want: Vec<Option<Value>> = strip_weights(&case.avl)
            .unwrap()
            .iter()
            .map(|w| {
                let k = w.drag_source(&side);
                n[k as usize] += 1;
                Some(match k {
                    DragSource::Polar => json!("polar"),
                    DragSource::Cdcl => json!("cdcl"),
                    DragSource::None => Value::Null,
                })
            })
            .collect();
        assert_eq!(n, counts, "{model}");
        let polars = ["--polars", "test.polars"];
        for command in [&["solve", model][..], &["trim", model, "--cl", "0.3"]] {
            let v = json_of(&[command, &polars].concat());
            assert_eq!(check_against(&v, &s), None, "{command:?}");
            assert_eq!(sources(&v["cases"][0]), want, "{command:?}");
            let plain = json_of(command);
            assert_eq!(check_against(&plain, &s), None, "{command:?}");
            assert_eq!(
                sources(&plain["cases"][0]),
                vec![None; want.len()],
                "{command:?}"
            );
        }
        let mut wrong = json_of(&[&["solve", model][..], &polars].concat());
        wrong["cases"][0]["surfaces"][0]["strips"][0]["drag_source"] = json!("none");
        assert!(check_against(&wrong, &s).is_some());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1172: `volar grid --json --polars` gives each row its clamped strips
/// (`clamped`), exactly `solve_with_span_polars_clamps`' strips and kinds
/// at that state; the low-alpha rows have none; the plain grid's rows
/// have no `clamped` key.
#[test]
fn grid_polars_clamped() {
    use volar_aero::polar::{PolarSession, solve_with_span_polars_clamps};
    let s = schema("grid.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-grid-clamped-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        runs_dir().join("testcdcl-section.avl"),
        dir.join("testcdcl-section.avl"),
    )
    .unwrap();
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("section.run"), dir.join("testcdcl-section.run")).unwrap();
    std::fs::copy(
        data.join("section.polars"),
        dir.join("testcdcl-section.polars"),
    )
    .unwrap();
    for f in ["root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let base = [
        "grid",
        "testcdcl-section.avl",
        "--vary",
        "alpha=-2:30:5",
        "--json",
    ];
    let run = |args: &[&str]| -> Value {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let v = run(&[&base[..], &["--polars", "testcdcl-section.polars"]].concat());
    assert_eq!(check_against(&v, &s), None);
    // T1370, T1375: the critical strips' lists (empty without the rule);
    // a strip 0 fails the schema.
    assert_eq!(v["rows"][0]["near_critical_strips"], json!([]));
    assert_eq!(v["rows"][0]["critical_mach_strips"], json!([]));
    for key in ["near_critical_strips", "critical_mach_strips"] {
        let mut bad = v.clone();
        bad["rows"][0][key] = json!([0]);
        assert!(check_against(&bad, &s).is_some(), "{key}");
    }
    let plain = run(&base);
    assert_eq!(check_against(&plain, &s), None);
    for r in plain["rows"].as_array().unwrap() {
        assert!(r.get("clamped").is_none());
    }

    let case = volar_io::case::load(&dir.join("testcdcl-section.avl")).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, false).unwrap();
    let session = PolarSession::for_case(&case, &mesh, 0).unwrap().unwrap();
    let point = volar_aero::operating_point(
        &case.run,
        &case.avl.header,
        mesh.n_controls,
        0,
        volar_aero::AxisOptions::default(),
    )
    .unwrap();
    let prep =
        volar_aero::Prepared::new(&case.avl, &mesh, point.mach, point.xyz_ref, point.xyz_ref)
            .unwrap();
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 5);
    let mut empty = 0;
    for (k, r) in rows.iter().enumerate() {
        let mut p = point.clone();
        p.alpha = r["alpha"].as_f64().unwrap();
        let (_, clamps) = solve_with_span_polars_clamps(
            &prep,
            &case.avl,
            &mesh,
            &p,
            &[],
            Some(&session.polars),
            &session.conditions.reynolds,
        )
        .unwrap();
        let want: Vec<Value> = clamps
            .iter()
            .map(|&(j, c)| json!({"strip": j + 1, "cl": c.cl, "reynolds": c.reynolds, "mach": c.mach}))
            .collect();
        assert_eq!(r["clamped"], Value::Array(want), "row {k}");
        if clamps.is_empty() {
            empty += 1;
        }
    }
    // -2 and 6 degrees stay inside the tables; 30 degrees does not.
    assert!(rows[0]["clamped"] == json!([]) && rows[1]["clamped"] == json!([]));
    assert!(!rows[4]["clamped"].as_array().unwrap().is_empty());
    assert!(empty < 5);
    let mut m = v.clone();
    m["rows"][4]["clamped"][0]["strip"] = json!(0);
    assert!(check_against(&m, &s).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1174: `volar derivs`, `hinge` and `shear` with `--json --polars` give
/// each case the `clamped` strips `volar solve --polars --json` gives it
/// (byte for byte); without `--polars` the key is absent; the schemas
/// refuse a strip number 0.
#[test]
fn listing_polars_clamped() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-listing-clamped-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let run = |args: &[&str]| -> Value {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let polars = ["--polars", "test.polars", "--json", "-q"];
    let solve = run(&[&["solve", "test.avl"][..], &polars].concat());
    let want = solve["cases"][0]["clamped"].to_string();
    assert!(want.len() > 2, "{want}");
    for cmd in ["derivs", "hinge", "shear"] {
        let s = schema(&format!("{cmd}.schema.json"));
        let v = run(&[&[cmd, "test.avl"][..], &polars].concat());
        assert_eq!(check_against(&v, &s), None, "{cmd}");
        assert_eq!(v["cases"][0]["clamped"].to_string(), want, "{cmd}");
        let mut m = v.clone();
        m["cases"][0]["clamped"][0]["strip"] = json!(0);
        assert!(check_against(&m, &s).is_some(), "{cmd}");
        let plain = run(&[cmd, "test.avl", "--json", "-q"]);
        assert_eq!(check_against(&plain, &s), None, "{cmd}");
        assert!(plain["cases"][0].get("clamped").is_none(), "{cmd}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1176: `volar check --json` with a side file lists the strips no section
/// polar covers (`uncovered_strips`), the strips the text's note names;
/// testcdcl-section's list is empty; the schema refuses strip 0.
#[test]
fn check_uncovered_strips_output() {
    let s = schema("check.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-uncovered-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let v = volar(&dir, &["check", "--json", "test.avl"]);
    assert_eq!(check_against(&v, &s), None);
    let list: Vec<u64> = v["polars"]["uncovered_strips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap())
        .collect();
    assert!(!list.is_empty());
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["check", "test.avl"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let note = text
        .lines()
        .find_map(|l| l.strip_prefix("test.polars: note: no section polar covers strips "))
        .unwrap_or_else(|| panic!("{text}"));
    let note = note
        .split_once(" (profile drag: 36 strips from section polars, ")
        .unwrap()
        .0;
    let mut named = Vec::new();
    for part in note.split(", ") {
        match part.split_once('-') {
            Some((a, b)) => named.extend(a.parse::<u64>().unwrap()..=b.parse().unwrap()),
            None => named.push(part.parse().unwrap()),
        }
    }
    assert_eq!(list, named);
    let mut m = v.clone();
    m["polars"]["uncovered_strips"][0] = json!(0);
    assert!(check_against(&m, &s).is_some());
    let mut m = v.clone();
    m["polars"]
        .as_object_mut()
        .unwrap()
        .remove("uncovered_strips");
    assert!(check_against(&m, &s).is_some());
    // T2669: the counts, whole and never negative.
    for bad in [json!(-1), json!(0.5), json!(null)] {
        let mut m = v.clone();
        m["polars"]["profile_drag_strips"]["cdcl"] = bad;
        assert!(check_against(&m, &s).is_some());
    }

    let side = data.join("section.polars");
    let v = volar(
        &runs_dir(),
        &[
            "check",
            "--json",
            "testcdcl-section.avl",
            "--polars",
            side.to_str().unwrap(),
        ],
    );
    assert_eq!(v["polars"]["uncovered_strips"], json!([]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1210: `volar loads --json` against `loads.schema.json`: vanilla run
/// case 5's numbers equal the CSV's bit for bit, in its order; mutations
/// fail the schema; with `--polars` the viscous loads are the polar CSV's.
#[test]
fn loads_output() {
    let s = schema("loads.schema.json");
    let csv_of = |dir: &Path, args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let compare = |v: &Value, csv: &str| {
        let loads = v["loads"].as_array().unwrap();
        let rows: Vec<&str> = csv.lines().skip(1).collect();
        assert_eq!(loads.len(), rows.len());
        for (l, row) in loads.iter().zip(rows) {
            let f: Vec<&str> = row.split(',').collect();
            assert_eq!(l["kind"], f[0]);
            for (key, i) in [
                ("surface_or_body", 1),
                ("strip_or_segment", 2),
                ("vortex", 3),
            ] {
                if f[i].is_empty() {
                    assert!(l[key].is_null(), "{row}");
                } else {
                    assert_eq!(l[key].as_u64().unwrap().to_string(), f[i], "{row}");
                }
            }
            for k in 0..3 {
                let p: f64 = f[4 + k].parse().unwrap();
                let w: f64 = f[7 + k].parse().unwrap();
                assert_eq!(
                    l["point"][k].as_f64().unwrap().to_bits(),
                    p.to_bits(),
                    "{row}"
                );
                assert_eq!(
                    l["force"][k].as_f64().unwrap().to_bits(),
                    w.to_bits(),
                    "{row}"
                );
            }
        }
    };
    let v = volar(
        &runs_dir(),
        &["loads", "vanilla.avl", "--case", "5", "--json"],
    );
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["case"], 5);
    assert_eq!(v["q"], 1.0);
    assert!(v.get("polars").is_none());
    // T1219: vanilla has no design variables.
    assert_eq!(v["designs"], json!({}));
    compare(
        &v,
        &csv_of(&runs_dir(), &["loads", "vanilla.avl", "--case", "5"]),
    );
    for (path, wrong) in [
        ("kind", json!("wing")),
        ("vortex", json!(-1)),
        ("point", json!([0.0, 1.0])),
        ("extra", json!(1)),
    ] {
        let mut m = v.clone();
        m["loads"][0][path] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{path} {wrong}");
    }
    // --q scales the forces and is reported.
    let v2 = volar(
        &runs_dir(),
        &["loads", "vanilla.avl", "--case", "5", "--json", "--q", "2"],
    );
    assert_eq!(v2["q"], 2.0);

    let dir = std::env::temp_dir().join(format!("volar-json-loads-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let args = ["loads", "test.avl", "--polars", "test.polars"];
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args([&args[..], &["--json"]].concat())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["polars"], "test.polars");
    let csv = csv_of(&dir, &args);
    assert!(csv.lines().any(|l| l.starts_with("viscous,")));
    compare(&v, &csv);

    // T2664: `--per-strip`'s rows have a moment and no vortex; the schema
    // takes them with couples too and refuses a mix of the two shapes.
    for more in [&[][..], &["--couples"]] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args([&args[..], &["--json", "--per-strip"], more].concat())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        let mut v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None);
        assert_eq!(v["loads"][0]["kind"], "strip");
        v["loads"][0]["vortex"] = Value::from(0);
        assert!(check_against(&v, &s).is_some());
        v["loads"][0].as_object_mut().unwrap().remove("vortex");
        v["loads"][0].as_object_mut().unwrap().remove("moment");
        assert!(check_against(&v, &s).is_some());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1218: `volar polars --json` lists every design variable with its value
/// (`--design`, zero otherwise); the schema refuses a mistyped `designs`.
#[test]
fn polars_designs_output() {
    let s = schema("polars.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-polars-designs-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Windows checks text files out with CRLF line ends.
    let avl = std::fs::read_to_string(runs_dir().join("test.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let tip = "0.2     5.0    1.0     0.6     0.0   0          0\n";
    assert_eq!(avl.matches(tip).count(), 1);
    std::fs::write(
        dir.join("design.avl"),
        avl.replace(tip, &format!("{tip}DESIGN\ntwist 1.0\n")),
    )
    .unwrap();
    let data = workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("test.run", "design.run"),
        ("test.polars", "design.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
    ] {
        std::fs::copy(data.join(from), dir.join(to)).unwrap();
    }
    let run = |extra: &[&str]| -> Value {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(
                [
                    &["polars", "design.avl", "--alpha", "0", "-q", "--json"][..],
                    extra,
                ]
                .concat(),
            )
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let v = run(&["--design", "twist=-2.5"]);
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["designs"], json!({"twist": -2.5}));
    let zero = run(&[]);
    assert_eq!(check_against(&zero, &s), None);
    assert_eq!(zero["designs"], json!({"twist": 0.0}));
    for wrong in [
        json!([]),
        json!({"twist": "2"}),
        json!(null),
        json!({"twist": null}),
    ] {
        let mut m = v.clone();
        m["designs"] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "designs {wrong}");
    }
    let mut m = v.clone();
    m.as_object_mut().unwrap().remove("designs");
    assert!(check_against(&m, &s).is_some(), "no designs");
}

/// T1219: `volar loads --json` lists every design variable with its value
/// (`--design`, zero otherwise); the schema refuses a mistyped `designs`.
#[test]
fn loads_designs_output() {
    let s = schema("loads.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-loads-designs-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Windows checks text files out with CRLF line ends.
    let avl = std::fs::read_to_string(runs_dir().join("testcdcl-section.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let tip = "1.000   2.75   0.000   0.708    0.     0         0.0\n";
    assert_eq!(avl.matches(tip).count(), 1);
    std::fs::write(
        dir.join("twist.avl"),
        avl.replace(tip, &format!("{tip}DESIGN\ntwist 1.0\n")),
    )
    .unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/section.run"),
        dir.join("twist.run"),
    )
    .unwrap();
    let v = volar(
        &dir,
        &["loads", "twist.avl", "--json", "--design", "twist=2"],
    );
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["designs"], json!({"twist": 2.0}));
    let zero = volar(&dir, &["loads", "twist.avl", "--json"]);
    assert_eq!(check_against(&zero, &s), None);
    assert_eq!(zero["designs"], json!({"twist": 0.0}));
    for wrong in [json!([]), json!({"twist": "2"}), json!(null)] {
        let mut m = v.clone();
        m["designs"] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "designs {wrong}");
    }
    let mut m = v.clone();
    m.as_object_mut().unwrap().remove("designs");
    assert!(check_against(&m, &s).is_some(), "no designs");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1214: `volar loads --json --polars` names the `clamped` strips `volar
/// solve --polars --json` gives the case (byte for byte); without
/// `--polars` the key is absent; the schema refuses a strip number 0 and
/// a mistyped entry.
#[test]
fn loads_polars_clamped() {
    let s = schema("loads.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-loads-clamped-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let run = |args: &[&str]| -> Value {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let solve = run(&[
        "solve",
        "test.avl",
        "--polars",
        "test.polars",
        "--json",
        "-q",
    ]);
    let want = solve["cases"][0]["clamped"].to_string();
    assert!(want.len() > 2, "{want}");
    let v = run(&["loads", "test.avl", "--polars", "test.polars", "--json"]);
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["clamped"].to_string(), want);
    for (key, wrong) in [("strip", json!(0)), ("cl", json!("yes"))] {
        let mut m = v.clone();
        m["clamped"][0][key] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{key} {wrong}");
    }
    let plain = run(&["loads", "test.avl", "--json"]);
    assert_eq!(check_against(&plain, &s), None);
    assert!(plain.get("clamped").is_none());
    // T1267: `--resultant` adds the summed loads; a short vector, an
    // unknown kind or a missing total fails the schema.
    let r = run(&[
        "loads",
        "test.avl",
        "--polars",
        "test.polars",
        "--json",
        "--resultant",
    ]);
    assert_eq!(check_against(&r, &s), None);
    let mut m = r.clone();
    m["resultant"]["total"]["force"] = json!([1.0, 2.0]);
    assert!(check_against(&m, &s).is_some(), "short vector");
    let mut m = r.clone();
    m["resultant"]["wing"] = m["resultant"]["total"].clone();
    assert!(check_against(&m, &s).is_some(), "unknown kind");
    let mut m = r.clone();
    m["resultant"].as_object_mut().unwrap().remove("total");
    assert!(check_against(&m, &s).is_some(), "no total");
    // T1503: the coefficients need all six names, and no other.
    for name in ["CX", "CY", "CZ", "Cl", "Cm", "Cn"] {
        let mut m = r.clone();
        m["coefficients"].as_object_mut().unwrap().remove(name);
        assert!(check_against(&m, &s).is_some(), "no {name}");
    }
    let mut m = r.clone();
    m["coefficients"]["CD"] = json!(0.1);
    assert!(check_against(&m, &s).is_some(), "unknown coefficient");
    assert!(plain.get("coefficients").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1269: `volar check --designs --json` validates; a section 0 or a text
/// weight fails the schema.
#[test]
fn check_designs_output() {
    let s = schema("check.schema.json");
    let v = volar(&runs_dir(), &["check", "--json", "--designs", "supra.avl"]);
    assert_eq!(check_against(&v, &s), None);
    assert!(!v["designs_used"].as_array().unwrap().is_empty());
    for (key, wrong) in [("section", json!(0)), ("weight", json!("1"))] {
        let mut m = v.clone();
        m["designs_used"][0][key] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{key} {wrong}");
    }
}

/// T2761: `volar check --json` of a model whose surfaces share one
/// COMPONENT validates with its `no_wake_lag`; each wrong value fails.
#[test]
fn check_no_wake_lag_output() {
    let s = schema("check.schema.json");
    let v = volar(&runs_dir(), &["check", "--json", "ellip2.avl"]);
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(
        v["no_wake_lag"],
        json!({"component": 1, "surfaces": 3, "lag_pairs": [["WING 1a", "Rear WING"]]})
    );
    for (key, wrong) in [
        ("component", json!("1")),
        ("surfaces", json!(1)),
        ("lag_pairs", json!([])),
        ("lag_pairs", json!([["Wing"]])),
        ("lag_pairs", json!([["Wing", 2]])),
        ("other", json!(true)),
    ] {
        let mut m = v.clone();
        m["no_wake_lag"][key] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{key} {wrong}");
        if key != "other" {
            m["no_wake_lag"].as_object_mut().unwrap().remove(key);
            assert!(check_against(&m, &s).is_some(), "without {key}");
        }
    }
}

/// T2766: the sweep outputs' `no_wake_lag` (a check's, a dry run's and a
/// rerun's) validates; each wrong value fails.
#[test]
fn sweep_no_wake_lag_output() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-sweep-lag-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let model = runs_dir().join("b737.avl").display().to_string();
    std::fs::write(
        dir.join("s.toml"),
        format!(
            "[sweep]\nmodel = '{model}'\n[[parameter]]\npath = \"alpha\"\nvalues = [1]\n\
             [output]\ncolumns = [\"short_period.zeta\"]\nrate_terms = true\n"
        ),
    )
    .unwrap();
    let csv = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["sweep", "s.toml", "-q"])
        .output()
        .unwrap();
    std::fs::write(dir.join("old.csv"), csv.stdout).unwrap();
    for (name, args) in [
        ("check-sweep", &["check", "s.toml", "--json"][..]),
        ("sweep-dry-run", &["sweep", "s.toml", "--dry-run", "--json"]),
        (
            "sweep-rerun",
            &[
                "sweep",
                "s.toml",
                "--rerun-failed",
                "old.csv",
                "--json",
                "-o",
                "new.csv",
            ],
        ),
    ] {
        let s = schema(&format!("{name}.schema.json"));
        let v = volar(&dir, args);
        assert_eq!(check_against(&v, &s), None, "{name}");
        assert!(v["no_wake_lag"].is_object(), "{name}");
        for (key, wrong) in [
            ("component", json!("1")),
            ("surfaces", json!(1)),
            ("lag_pairs", json!([["Wing"]])),
            ("message", json!("")),
            ("other", json!(true)),
        ] {
            let mut m = v.clone();
            m["no_wake_lag"][key] = wrong.clone();
            assert!(check_against(&m, &s).is_some(), "{name} {key} {wrong}");
            if key != "other" {
                m["no_wake_lag"].as_object_mut().unwrap().remove(key);
                assert!(check_against(&m, &s).is_some(), "{name} without {key}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// T3679: so does the `extended_polars` of a check and a dry run with
/// `extend_polars = true`, deep.polars' ends; none without the key.
#[test]
fn sweep_extended_polars_output() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-sweep-extended-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let polars = workspace_root().join("tests/data/polars");
    for f in ["test.run", "deep.polars", "deep.csv"] {
        std::fs::copy(polars.join(f), dir.join(f)).unwrap();
    }
    let on = "[sweep]\nmodel = \"test.avl\"\npolars = \"deep.polars\"\nextend_polars = true\n\
              [[parameter]]\npath = \"alpha\"\nvalues = [0]\n\
              [output]\ncolumns = [\"stall_margin\"]\n";
    for (name, args) in [
        ("check-sweep", &["check", "s.toml", "--json"][..]),
        ("sweep-dry-run", &["sweep", "s.toml", "--dry-run", "--json"]),
    ] {
        let s = schema(&format!("{name}.schema.json"));
        std::fs::write(dir.join("s.toml"), on).unwrap();
        let v = volar(&dir, args);
        assert_eq!(check_against(&v, &s), None, "{name}");
        let want = json!({"above": 20.0, "below": -20.0, "left": 0});
        assert_eq!(v["extended_polars"], want, "{name}");
        for (key, wrong) in [
            ("above", json!("20")),
            ("below", json!(true)),
            ("left", json!(-1)),
            ("other", json!(1)),
        ] {
            let mut m = v.clone();
            m["extended_polars"][key] = wrong.clone();
            assert!(check_against(&m, &s).is_some(), "{name} {key} {wrong}");
            if key != "other" {
                m["extended_polars"].as_object_mut().unwrap().remove(key);
                assert!(check_against(&m, &s).is_some(), "{name} without {key}");
            }
        }
        for off in ["", "extend_polars = false\n"] {
            let text = on.replace("extend_polars = true\n", off);
            std::fs::write(dir.join("s.toml"), text).unwrap();
            let v = volar(&dir, args);
            assert_eq!(check_against(&v, &s), None, "{name}");
            assert!(v.get("extended_polars").is_none(), "{name} {off}");
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// T3784: `volar modes --json` of a case with two oscillations of one name.
#[test]
fn modes_same_name_output() {
    let s = schema("modes.schema.json");
    let args = ["modes", "vanilla.avl", "--case", "1,3", "--json", "-q"];
    let v = volar(&runs_dir(), &args);
    assert_eq!(check_against(&v, &s), None);
    assert!(v["cases"][0].get("same_name").is_none());
    for (key, wrong) in [
        ("name", json!("servo")),
        ("frequencies", json!([0.24])),
        ("off_by", json!(["4.5", 0.2])),
        ("nearest", json!(0)),
        ("note", json!("")),
        ("other", json!(1)),
    ] {
        let mut m = v.clone();
        let same = &mut m["cases"][1]["same_name"][0];
        same[key] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{key} {wrong}");
        if key != "other" {
            let same = &mut m["cases"][1]["same_name"][0];
            same.as_object_mut().unwrap().remove(key);
            assert!(check_against(&m, &s).is_some(), "without {key}");
        }
    }
    let mut m = v.clone();
    m["cases"][1]["same_name"] = json!([]);
    assert!(check_against(&m, &s).is_some());
}

/// T3792: `volar modes --json --closed-forms` of a banked turn.
#[test]
fn modes_closed_form_limits_output() {
    let s = schema("modes.schema.json");
    let args = [
        "modes",
        "bd.avl",
        "--case",
        "1,2",
        "--json",
        "--closed-forms",
    ];
    let v = volar(&runs_dir(), &[&args[..], &["-q"]].concat());
    assert_eq!(check_against(&v, &s), None);
    assert!(v["cases"][0].get("closed_form_limits").is_none());
    assert_eq!(
        v["cases"][1]["closed_form_limits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for wrong in [
        json!([]),
        json!([""]),
        json!([1]),
        json!("banked"),
        json!(null),
    ] {
        let mut m = v.clone();
        m["cases"][1]["closed_form_limits"] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{wrong}");
    }
}

/// T3770: so does their `no_flap_table`, for a stall column and a flap that
/// the side file has no table for; none with its table.
#[test]
fn sweep_no_flap_table_output() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-sweep-flap-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(workspace_root().join("tests/data/flap-tables")).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
    }
    let side = std::fs::read_to_string(dir.join("wing.polars")).unwrap();
    std::fs::write(dir.join("bare.polars"), side.split("flap ").next().unwrap()).unwrap();
    let bare = "[sweep]\nmodel = \"wing.avl\"\npolars = \"bare.polars\"\n\
                [[parameter]]\npath = \"flap\"\nvalues = [10]\n\
                [output]\ncolumns = [\"stall_margin\"]\n";
    for (name, args) in [
        ("check-sweep", &["check", "s.toml", "--json"][..]),
        ("sweep-dry-run", &["sweep", "s.toml", "--dry-run", "--json"]),
    ] {
        let s = schema(&format!("{name}.schema.json"));
        std::fs::write(dir.join("s.toml"), bare).unwrap();
        let v = volar(&dir, args);
        assert_eq!(check_against(&v, &s), None, "{name}");
        assert_eq!(v["no_flap_table"]["controls"], json!(["flap"]), "{name}");
        for (key, wrong) in [
            ("controls", json!("flap")),
            ("controls", json!([1])),
            ("note", json!("")),
            ("other", json!(1)),
        ] {
            let mut m = v.clone();
            m["no_flap_table"][key] = wrong.clone();
            assert!(check_against(&m, &s).is_some(), "{name} {key} {wrong}");
            if key != "other" {
                m["no_flap_table"].as_object_mut().unwrap().remove(key);
                assert!(check_against(&m, &s).is_some(), "{name} without {key}");
            }
        }
        std::fs::write(dir.join("s.toml"), bare.replace("bare.", "wing.")).unwrap();
        let v = volar(&dir, args);
        assert_eq!(check_against(&v, &s), None, "{name}");
        assert!(v.get("no_flap_table").is_none(), "{name}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// T3937: `odd_inertia` of the four commands that build a run case's modes, a
/// text and only for a case with the inertias of no solid body.
#[test]
fn odd_inertia_outputs() {
    let dir = std::env::temp_dir().join(format!("volar-json-inert-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(runs_dir().join("plane.run")).unwrap();
    for (command, more, at) in [
        ("modes", &[][..], "/cases/0"),
        ("locus", &["--speed=20:30:3"], ""),
        ("response", &["--control=elevator", "--step=1"], ""),
        ("bode", &["--control=elevator"], ""),
    ] {
        let s = schema(&format!("{command}.schema.json"));
        let args = [&[command, "plane.avl", "--json", "-q"], more].concat();
        std::fs::write(dir.join("plane.run"), &run).unwrap();
        let fine = volar(&dir, &args);
        assert_eq!(check_against(&fine, &s), None, "{command}");
        assert!(fine.pointer(at).unwrap().get("odd_inertia").is_none());
        let odd = run.replace("2.09500", "9.00000");
        std::fs::write(dir.join("plane.run"), odd).unwrap();
        let mut v = volar(&dir, &args);
        assert_eq!(check_against(&v, &s), None, "{command}");
        let said = &v.pointer(at).unwrap()["odd_inertia"];
        assert!(
            said.as_str().unwrap().starts_with("Izz 9 is over "),
            "{command}"
        );
        for wrong in [json!(""), json!(true), json!(null), json!([])] {
            v.pointer_mut(at).unwrap()["odd_inertia"] = wrong.clone();
            assert!(check_against(&v, &s).is_some(), "{command} {wrong}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3934: and so do their `polar_warnings` and those of `--rerun-failed`, for a
/// section polar with its drag in percent, as the text outputs warn of it; none
/// for the sample's own.
#[test]
fn sweep_polar_warnings_output() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-sweep-polar-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(workspace_root().join("tests/data/flap-tables")).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
    }
    let up = std::fs::read_to_string(dir.join("up.csv")).unwrap();
    let percent = up
        .lines()
        .map(|l| match &l.split(',').collect::<Vec<_>>()[..] {
            [re, mach, alpha, cl, cd, cm] if *cd != "cd" => {
                let cd = 100.0 * cd.parse::<f64>().unwrap();
                format!("{re},{mach},{alpha},{cl},{cd},{cm}\n")
            }
            _ => format!("{l}\n"),
        });
    std::fs::write(dir.join("percent.csv"), percent.collect::<String>()).unwrap();
    // A sweep reads no flap table without a stall column.
    let side = std::fs::read_to_string(dir.join("wing.polars")).unwrap();
    let side = side.split("flap ").next().unwrap();
    std::fs::write(dir.join("wing.polars"), side).unwrap();
    std::fs::write(
        dir.join("percent.polars"),
        side.replace("up.csv", "percent.csv"),
    )
    .unwrap();
    let text = "[sweep]\nmodel = \"wing.avl\"\npolars = \"percent.polars\"\n\
                [[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n[output]\ncolumns = [\"CL\"]\n";
    let said = |args: &[&str]| {
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(&dir).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        let said = String::from_utf8(out.stderr).unwrap();
        let lines = said.lines().filter(|l| l.contains(": warning: "));
        lines.map(str::to_string).collect::<Vec<_>>()
    };
    let rerun = [
        "sweep",
        "s.toml",
        "--rerun-failed",
        "f.csv",
        "-o",
        "g.csv",
        "--force",
    ];
    for (name, args, command) in [
        ("check-sweep", &["check", "s.toml"][..], "check"),
        ("sweep-dry-run", &["sweep", "s.toml", "--dry-run"], "sweep"),
        ("sweep-rerun", &rerun, "sweep"),
    ] {
        let s = schema(&format!("{name}.schema.json"));
        let json = [args, &["--json"]].concat();
        std::fs::write(dir.join("s.toml"), text).unwrap();
        said(&["sweep", "s.toml", "-o", "f.csv", "--force", "-q"]);
        let v = volar(&dir, &json);
        assert_eq!(check_against(&v, &s), None, "{name}");
        let told = v["polar_warnings"].as_array().unwrap();
        assert_eq!(told.len(), 1, "{name} {told:?}");
        let told = told[0].as_str().unwrap();
        assert!(
            told.starts_with("percent.polars:1: percent.csv: cd is "),
            "{told}"
        );
        assert!(
            told.ends_with("is cd in percent? It has to be a coefficient"),
            "{told}"
        );
        assert_eq!(
            said(args),
            [format!("volar {command}: warning: {told}")],
            "{name}"
        );
        for wrong in [json!([]), json!([""]), json!([1]), json!(told), json!(null)] {
            let mut m = v.clone();
            m["polar_warnings"] = wrong.clone();
            assert!(check_against(&m, &s).is_some(), "{name} {wrong}");
        }
        std::fs::write(dir.join("s.toml"), text.replace("percent.", "wing.")).unwrap();
        let v = volar(&dir, &json);
        assert_eq!(check_against(&v, &s), None, "{name}");
        assert!(v.get("polar_warnings").is_none(), "{name}");
        assert_eq!(said(args), [""; 0], "{name}");
    }
    std::fs::write(dir.join("s.toml"), text).unwrap();
    assert_eq!(said(&["sweep", "s.toml"]).len(), 1);
    assert_eq!(said(&["sweep", "s.toml", "-q"]), [""; 0]);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3940: so does their `case_notes`, for a base run case with its center of
/// gravity far outside the airplane; none for the sample's own.
#[test]
fn sweep_case_notes_output() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-sweep-notes-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    std::fs::write(
        dir.join("s.toml"),
        "[sweep]\nmodel = \"vanilla.avl\"\n[[parameter]]\npath = \"beta\"\nvalues = [0.1]\n",
    )
    .unwrap();
    let whole = std::fs::read_to_string(runs_dir().join("vanilla.run")).unwrap();
    let far: String = whole
        .lines()
        .map(|l| {
            if l.starts_with(" X_cg") {
                " X_cg = 650"
            } else {
                l
            }
        })
        .map(|l| format!("{l}\n"))
        .collect();
    let rerun = ["sweep", "s.toml", "--rerun-failed", "old.csv", "--force"];
    let commands = [
        ("check-sweep", vec!["check", "s.toml", "--json"]),
        (
            "sweep-dry-run",
            vec!["sweep", "s.toml", "--dry-run", "--json"],
        ),
        (
            "sweep-rerun",
            [&rerun[..], &["-o", "new.csv", "--json", "-q"]].concat(),
        ),
    ];
    for (run, count) in [(&whole, 0), (&far, 1)] {
        std::fs::write(dir.join("vanilla.run"), run).unwrap();
        let csv = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["sweep", "s.toml", "-q"])
            .output()
            .unwrap();
        std::fs::write(dir.join("old.csv"), csv.stdout).unwrap();
        for (name, args) in &commands {
            let s = schema(&format!("{name}.schema.json"));
            let v = volar(&dir, args);
            assert_eq!(check_against(&v, &s), None, "{name}");
            let notes = v
                .get("case_notes")
                .map_or(0, |n| n.as_array().unwrap().len());
            assert_eq!(notes, count, "{name}");
            if count == 0 {
                assert!(v.get("case_notes").is_none(), "{name}");
                continue;
            }
            let wrong = |change: &dyn Fn(&mut Value)| {
                let mut m = v.clone();
                change(&mut m["case_notes"]);
                assert!(
                    check_against(&m, &s).is_some(),
                    "{name}: {}",
                    m["case_notes"]
                );
            };
            wrong(&|n| *n = json!([]));
            wrong(&|n| *n = n[0].clone());
            wrong(&|n| n[0]["line"] = json!(0));
            wrong(&|n| n[0]["message"] = json!(""));
            wrong(&|n| n[0]["other"] = json!(1));
            for key in ["line", "message"] {
                wrong(&|n| drop(n[0].as_object_mut().unwrap().remove(key)));
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3969: so does their `split_wings`, the one of `volar check` of the model;
/// none where the panels share a component.
#[test]
fn sweep_split_wings_output() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-sweep-split-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("s.toml"),
        "[sweep]\nmodel = \"w.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [1]\n",
    )
    .unwrap();
    let wing = |own: &str| {
        let panel = |name: &str, a: u8, b: u8| {
            format!(
                "SURFACE\n{name}\n4 1 10 0\n{own}YDUPLICATE\n0\nSECTION\n0 {a} 0 1 2\nSECTION\n0 {b} 0 1 2\n"
            )
        };
        let panels = [panel("In", 0, 2), panel("Out", 2, 4)].concat();
        format!("W\n0\n0 0 0\n8 1 8\n0.1 0 0\n{panels}")
    };
    let rerun = ["sweep", "s.toml", "--rerun-failed", "old.csv", "--force"];
    let commands = [
        ("check-sweep", vec!["check", "s.toml", "--json"]),
        (
            "sweep-dry-run",
            vec!["sweep", "s.toml", "--dry-run", "--json"],
        ),
        (
            "sweep-rerun",
            [&rerun[..], &["-o", "new.csv", "--json", "-q"]].concat(),
        ),
    ];
    for (own, count) in [("", 1), ("COMPONENT\n1\n", 0)] {
        std::fs::write(dir.join("w.avl"), wing(own)).unwrap();
        let csv = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["sweep", "s.toml", "-q"])
            .output()
            .unwrap();
        std::fs::write(dir.join("old.csv"), csv.stdout).unwrap();
        let model = volar(&dir, &["check", "w.avl", "--json"]);
        let of_model = model
            .get("split_wings")
            .or(model["files"][0].get("split_wings"));
        assert_eq!(of_model.is_some(), count == 1, "{model}");
        for (name, args) in &commands {
            let s = schema(&format!("{name}.schema.json"));
            let v = volar(&dir, args);
            assert_eq!(check_against(&v, &s), None, "{name}");
            assert_eq!(v.get("split_wings"), of_model, "{name}");
            if count == 0 {
                continue;
            }
            let want = json!([{"surfaces": ["In", "Out"], "components": [1, 3], "component": 1}]);
            assert_eq!(v["split_wings"], want, "{name}");
            let wrong = |change: &dyn Fn(&mut Value)| {
                let mut m = v.clone();
                change(&mut m["split_wings"]);
                assert!(
                    check_against(&m, &s).is_some(),
                    "{name}: {}",
                    m["split_wings"]
                );
            };
            wrong(&|n| *n = json!([]));
            wrong(&|n| n[0]["surfaces"] = json!(["In"]));
            wrong(&|n| n[0]["components"] = json!(["1", "3"]));
            wrong(&|n| n[0]["component"] = json!(1.5));
            wrong(&|n| n[0]["other"] = json!(1));
            for key in ["surfaces", "components", "component"] {
                wrong(&|n| drop(n[0].as_object_mut().unwrap().remove(key)));
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T4058: so does their `reference_doubts`, the one of `volar check` of the model
/// without the reference point's, which a run case sets; and the text of the
/// first two says the same notes as the run does.
#[test]
fn sweep_reference_doubts_output() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-sweep-size-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("s.toml"),
        "[sweep]\nmodel = \"w.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [1]\n",
    )
    .unwrap();
    let rerun = ["sweep", "s.toml", "--rerun-failed", "old.csv", "--force"];
    let commands = [
        ("check-sweep", vec!["check", "s.toml", "--json"]),
        (
            "sweep-dry-run",
            vec!["sweep", "s.toml", "--dry-run", "--json"],
        ),
        (
            "sweep-rerun",
            [&rerun[..], &["-o", "new.csv", "--json", "-q"]].concat(),
        ),
    ];
    let notes = |args: &[&str]| -> (String, Vec<String>) {
        let mut volar = Command::cargo_bin("volar").unwrap();
        let out = volar.current_dir(&dir).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let said = String::from_utf8(out.stderr).unwrap();
        let notes = (said.lines()).filter_map(|l| l.strip_prefix("w.avl: note: "));
        let notes = notes.map(String::from).collect();
        (String::from_utf8(out.stdout).unwrap(), notes)
    };
    for (size, values) in [
        ("8 1 8", json!([])),
        ("4 1 8", json!([["Sref"]])),
        ("8 1 4", json!([["Bref"]])),
        ("4 1 4", json!([["Sref"], ["Bref"]])),
        ("800 10 80", json!([["Sref", "Bref"]])),
    ] {
        let model = format!(
            "W\n0\n0 0 0\n{size}\n500 0 0\nSURFACE\nW\n4 1 10 0\nYDUPLICATE\n0\n\
             SECTION\n0 0 0 1 2\nSECTION\n0 4 0 1 2\n"
        );
        std::fs::write(dir.join("w.avl"), model).unwrap();
        let (csv, run) = notes(&["sweep", "s.toml"]);
        std::fs::write(dir.join("old.csv"), csv).unwrap();
        assert_eq!(notes(&["check", "s.toml"]).1, run, "{size}");
        assert_eq!(notes(&["sweep", "s.toml", "--dry-run"]).1, run, "{size}");
        let of_model = volar(&dir, &["check", "w.avl", "--json"]);
        let of_model = of_model["reference_doubts"].as_array().unwrap();
        let want: Vec<&Value> = (of_model.iter())
            .filter(|d| d["values"] != json!(["Xref"]))
            .collect();
        assert_eq!(want.len() + 1, of_model.len(), "the point is far too");
        let words: Vec<&str> = want
            .iter()
            .map(|d| d["message"].as_str().unwrap())
            .collect();
        assert_eq!(run, words, "{size}");
        let of: Vec<&Value> = want.iter().map(|d| &d["values"]).collect();
        assert_eq!(json!(of), values, "{size}");
        for (name, args) in &commands {
            let s = schema(&format!("{name}.schema.json"));
            let v = volar(&dir, args);
            assert_eq!(check_against(&v, &s), None, "{name}");
            let listed = (!want.is_empty()).then(|| json!(want));
            assert_eq!(v.get("reference_doubts"), listed.as_ref(), "{name}");
            if want.is_empty() {
                continue;
            }
            let wrong = |change: &dyn Fn(&mut Value)| {
                let mut m = v.clone();
                change(&mut m["reference_doubts"]);
                let doubts = &m["reference_doubts"];
                assert!(check_against(&m, &s).is_some(), "{name}: {doubts}");
            };
            wrong(&|d| *d = json!([]));
            wrong(&|d| d[0]["values"] = json!([]));
            wrong(&|d| d[0]["values"] = json!(["Cref"]));
            wrong(&|d| d[0]["message"] = json!(1));
            wrong(&|d| d[0]["other"] = json!(1));
            for key in ["values", "message"] {
                wrong(&|d| drop(d[0].as_object_mut().unwrap().remove(key)));
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3324: so does their `left_out`, for a base run case without its `X_cg`
/// line; none with that line's file, and none in a sweep of `X_cg`.
#[test]
fn sweep_left_out_output() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-sweep-left-out-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let whole = std::fs::read_to_string(runs_dir().join("vanilla.run")).unwrap();
    let cut: String = whole
        .lines()
        .filter(|l| !l.starts_with(" X_cg"))
        .map(|l| format!("{l}\n"))
        .collect();
    let sweep = |path: &str| {
        format!(
            "[sweep]\nmodel = \"vanilla.avl\"\n[[parameter]]\npath = \"{path}\"\nvalues = [0.1]\n\
             [output]\ncolumns = [\"CL\"]\n"
        )
    };
    let commands = [
        ("check-sweep", &["check", "s.toml", "--json"][..]),
        ("sweep-dry-run", &["sweep", "s.toml", "--dry-run", "--json"]),
        (
            "sweep-rerun",
            &[
                "sweep",
                "s.toml",
                "--rerun-failed",
                "old.csv",
                "--json",
                "-q",
                "--force",
                "-o",
                "new.csv",
            ],
        ),
    ];
    let mut noted = Vec::new();
    for (run, path) in [(&cut, "beta"), (&whole, "beta"), (&cut, "X_cg")] {
        std::fs::write(dir.join("vanilla.run"), run).unwrap();
        std::fs::write(dir.join("s.toml"), sweep(path)).unwrap();
        let csv = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["sweep", "s.toml", "-q"])
            .output()
            .unwrap();
        std::fs::write(dir.join("old.csv"), csv.stdout).unwrap();
        for (name, args) in commands {
            let s = schema(&format!("{name}.schema.json"));
            let v = volar(&dir, args);
            assert_eq!(check_against(&v, &s), None, "{name}");
            let Some(note) = v.get("left_out") else {
                continue;
            };
            noted.push((name, note.clone()));
            for (key, wrong) in [
                ("line", json!(0)),
                ("message", json!("")),
                ("other", json!(true)),
            ] {
                let mut m = v.clone();
                m["left_out"][key] = wrong;
                assert!(check_against(&m, &s).is_some(), "{name} {key}");
                if key != "other" {
                    m["left_out"].as_object_mut().unwrap().remove(key);
                    assert!(check_against(&m, &s).is_some(), "{name} without {key}");
                }
            }
        }
    }
    // The three outputs of the first folder, with one note.
    let start = 1 + cut
        .lines()
        .position(|l| l.starts_with(" Run case"))
        .unwrap();
    let want = json!({"line": start, "message": "run case 1 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 0.5"});
    assert_eq!(noted, commands.map(|(name, _)| (name, want.clone())));
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2582: `volar check --airfoils --json` validates, flat sections and
/// cambered ones; wrong types, places and extra keys fail the schema.
#[test]
fn check_airfoils_output() {
    let s = schema("check.schema.json");
    let v = volar(
        &runs_dir(),
        &["check", "--json", "--airfoils", "asondnaca.avl"],
    );
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["airfoils"][3]["keyword"], "NACA");
    let flat = volar(
        &runs_dir(),
        &["check", "--json", "--airfoils", "vanilla.avl"],
    );
    assert_eq!(check_against(&flat, &s), None);
    assert_eq!(flat["airfoils"][2]["thickness"], json!(null));
    for (key, wrong) in [
        ("section", json!(0)),
        ("keyword", json!("NAC")),
        ("name", json!(2412)),
        ("x_range", json!([0.0])),
        ("thickness", json!({"value": 0.1})),
        ("camber", json!({"value": 0.1, "x": 1.5})),
        ("read", json!(true)),
    ] {
        let mut m = v.clone();
        m["airfoils"][0][key] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{key} {wrong}");
    }
}

/// T1274: `volar modes --polars --json` names the side file and each
/// case's clamped strips at its trimmed state, the same as `volar trim
/// --polars --json`'s for the case; without `--polars` neither key; the
/// schema refuses a strip number 0.
#[test]
fn modes_polars_clamped() {
    let s = schema("modes.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-modes-clamped-{}",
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
    let modes = volar(
        &dir,
        &[
            "modes",
            "test.avl",
            "--polars",
            "test.polars",
            "--json",
            "-q",
        ],
    );
    assert_eq!(check_against(&modes, &s), None);
    assert_eq!(modes["polars"], json!("test.polars"));
    // The trim warns about the clamps on stderr; its JSON names them.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args([
            "trim",
            "test.avl",
            "--polars",
            "test.polars",
            "--json",
            "-q",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let trim: Value = serde_json::from_slice(&out.stdout).unwrap();
    let clamped = &modes["cases"][0]["clamped"];
    assert!(
        clamped.as_array().is_some_and(|a| !a.is_empty()),
        "{clamped}"
    );
    assert_eq!(clamped, &trim["cases"][0]["clamped"]);
    let plain = volar(&dir, &["modes", "test.avl", "--json", "-q"]);
    assert_eq!(check_against(&plain, &s), None);
    assert!(plain.get("polars").is_none());
    assert!(plain["cases"][0].get("clamped").is_none());
    let mut m = modes.clone();
    m["cases"][0]["clamped"][0]["strip"] = json!(0);
    assert!(check_against(&m, &s).is_some());
    let mut m = modes.clone();
    m["polars"] = json!("");
    assert!(check_against(&m, &s).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1336: the lag keys of `volar derivs --alpha-dot` and `volar modes
/// --rate-terms`.
#[test]
fn lag_keys() {
    let dir = runs_dir();
    for (schema_name, base) in [
        (
            "derivs.schema.json",
            ["derivs", "--json", "--alpha-dot", "b737.avl"],
        ),
        (
            "modes.schema.json",
            ["modes", "--json", "--rate-terms", "b737.avl"],
        ),
    ] {
        let s = schema(schema_name);
        let plain = volar(&dir, &base);
        assert_eq!(check_against(&plain, &s), None);
        assert!(plain.get("lag").is_none() && plain.get("lag_pairs").is_none());
        let along = volar(&dir, &[&base[..], &["--lag", "along"]].concat());
        assert_eq!(check_against(&along, &s), None);
        assert_eq!(along["lag"], json!("along"));
        assert!(along.get("lag_pairs").is_none());
        let pairs = volar(
            &dir,
            &[&base[..], &["--lag-pairs", "Wing:Stab,Wing:Fin"]].concat(),
        );
        assert_eq!(check_against(&pairs, &s), None, "{schema_name}");
        assert_eq!(pairs["lag"], json!("pairs"));
        assert_eq!(
            pairs["lag_pairs"],
            json!([["Wing", "Stab"], ["Wing", "Fin"]])
        );
        for (key, wrong) in [
            ("lag", json!("x")),
            ("lag", json!(true)),
            ("lag_pairs", json!([])),
            ("lag_pairs", json!([["Wing"]])),
            ("lag_pairs", json!([["Wing", "Stab", "Fin"]])),
            ("lag_pairs", json!([["Wing", ""]])),
            ("lag_pairs", json!("Wing:Stab")),
        ] {
            let mut m = pairs.clone();
            m[key] = wrong.clone();
            assert!(
                check_against(&m, &s).is_some(),
                "{schema_name} {key} {wrong}"
            );
        }
    }
}

/// T1347: `volar solve --json --karman-tsien` lists the strips past Korn's
/// critical Mach in each case (`critical_mach_strips`): test.avl's trimmed
/// case with test.polars at Mach 0.8 holds the strips the stderr warning
/// names (solve_karman_tsien.rs pins them: 1-24, 26-30, 32-41), at Mach 0.5
/// none; the key is absent without the switch; the schema takes both and
/// refuses a strip 0 or a string.
#[test]
fn solve_critical_mach_strips_output() {
    let s = schema("solve.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-mcr-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    let base = ["solve", "--json", "test.avl", "--polars", "test.polars"];
    let at = |mach: &str, kt: bool| {
        let mut args = [&base[..], &["--mach", mach]].concat();
        if kt {
            args.push("--karman-tsien");
        }
        // The clamp and critical-Mach warnings go to stderr.
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None, "{args:?}");
        v
    };
    let want: Vec<usize> = (1..=24).chain(26..=30).chain(32..=41).collect();
    let high = at("0.8", true);
    assert_eq!(high["cases"][0]["critical_mach_strips"], json!(want));
    assert_eq!(
        at("0.5", true)["cases"][0]["critical_mach_strips"],
        json!([])
    );
    assert!(
        at("0.8", false)["cases"][0]
            .get("critical_mach_strips")
            .is_none()
    );
    for wrong in [json!([0]), json!(["1"]), json!(1)] {
        let mut bad = high.clone();
        bad["cases"][0]["critical_mach_strips"] = wrong.clone();
        assert!(check_against(&bad, &s).is_some(), "{wrong}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1348: `volar polars --json --critical-mach` (test.avl with test.polars
/// beside it) passes polars.schema.json with each strip's `mcr`; a string
/// `mcr` fails it. With `--wave-drag` too (T1360) each strip's `cdw`; a
/// string `cdw` fails it.
#[test]
fn polars_critical_mach_output() {
    let s = schema("polars.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-polars-mcr-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args([
            "polars",
            "test.avl",
            "--alpha",
            "0,4",
            "--json",
            "--critical-mach",
            "--trim-with-polars",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["alphas"][1]["strips"][0]["mcr"].is_number());
    assert_eq!(check_against(&v, &s), None);
    // T2629: `trim_with_polars` is there as true or not at all.
    assert_eq!(v["trim_with_polars"], true);
    let mut bad = v.clone();
    bad["trim_with_polars"] = json!(false);
    assert!(check_against(&bad, &s).is_some());
    let mut bad = v.clone();
    bad["alphas"][1]["strips"][0]["mcr"] = json!("0.6");
    assert!(check_against(&bad, &s).is_some());
    // T1360: with --wave-drag as well, each strip's `cdw`.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args([
            "polars",
            "test.avl",
            "--alpha",
            "0,4",
            "--json",
            "--critical-mach",
            "--wave-drag",
            "0.87",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["alphas"][1]["strips"][0]["cdw"].is_number());
    assert_eq!(check_against(&v, &s), None);
    let mut bad = v.clone();
    bad["alphas"][1]["strips"][0]["cdw"] = json!("0");
    assert!(check_against(&bad, &s).is_some());
    // T1377: the kappa of the mcr values.
    assert_eq!(v["kappa"], json!(0.87));
    let mut bad = v.clone();
    bad["kappa"] = json!("0.87");
    assert!(check_against(&bad, &s).is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1350: with `--karman-tsien`, the JSON of solve, trim, run, derivs,
/// hinge, shear, loads, grid and modes holds `"karman_tsien": true` at the
/// top; at Mach 0 (test.avl's run file with test.polars) it is otherwise
/// the plain JSON (but for the listings' empty `critical_mach_strips`,
/// T1347), and both pass the command's schema; `false` fails it.
#[test]
fn karman_tsien_key() {
    let dir = std::env::temp_dir().join(format!("volar-json-kt-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    let p = ["--polars", "test.polars"];
    let runs: Vec<(&str, Vec<&str>)> = vec![
        ("solve", [&["solve", "--json", "test.avl"][..], &p].concat()),
        ("solve", [&["trim", "--json", "test.avl"][..], &p].concat()),
        ("solve", [&["run", "--json", "test.run"][..], &p].concat()),
        (
            "derivs",
            [&["derivs", "--json", "test.avl"][..], &p].concat(),
        ),
        ("hinge", [&["hinge", "--json", "test.avl"][..], &p].concat()),
        ("shear", [&["shear", "--json", "test.avl"][..], &p].concat()),
        ("loads", [&["loads", "--json", "test.avl"][..], &p].concat()),
        (
            "grid",
            [
                &["grid", "--json", "test.avl", "--vary", "alpha=0:4:2"][..],
                &p,
            ]
            .concat(),
        ),
        ("modes", [&["modes", "--json", "test.avl"][..], &p].concat()),
        (
            "bode",
            [
                &["bode", "--json", "test.avl", "--control", "elevator"][..],
                &p,
            ]
            .concat(),
        ),
        (
            "locus",
            [
                &["locus", "--json", "test.avl", "--speed", "20:30:2"][..],
                &p,
            ]
            .concat(),
        ),
        (
            "response",
            [
                &[
                    "response",
                    "--json",
                    "test.avl",
                    "--control",
                    "elevator",
                    "--step",
                    "1",
                    "--time",
                    "0.5",
                ][..],
                &p,
            ]
            .concat(),
        ),
    ];
    let get = |args: &[&str]| -> Value {
        // The clamp warnings go to stderr.
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}"))
    };
    for (name, args) in &runs {
        let s = schema(&format!("{name}.schema.json"));
        let plain = get(args);
        assert!(plain.get("karman_tsien").is_none(), "{args:?}");
        assert_eq!(check_against(&plain, &s), None, "{args:?}");
        let kt = get(&[&args[..], &["--karman-tsien"]].concat());
        assert_eq!(kt["karman_tsien"], json!(true), "{args:?}");
        assert_eq!(check_against(&kt, &s), None, "{args:?}");
        let mut rest = kt.clone();
        rest.as_object_mut().unwrap().remove("karman_tsien");
        // T1387, T1391, T1393: loads, response and locus name them at the
        // top.
        for key in ["critical_mach_strips", "near_critical_strips"] {
            if ["loads", "response", "bode", "locus"].contains(name) {
                let list = rest.as_object_mut().unwrap().remove(key);
                assert_eq!(list, Some(json!([])), "{args:?} {key}");
            }
        }
        // T1347, T1376: the listings' cases also name the strips past the
        // critical Mach and near it (none at Mach 0).
        if let Some(cases) = rest.get_mut("cases").and_then(Value::as_array_mut) {
            for case in cases {
                for key in ["critical_mach_strips", "near_critical_strips"] {
                    if let Some(o) = case.as_object_mut()
                        && let Some(list) = o.remove(key)
                    {
                        assert_eq!(list, json!([]), "{args:?} {key}");
                    }
                }
            }
        }
        assert!(rest == plain, "{args:?}: only the key differs");
        let mut bad = kt.clone();
        bad["karman_tsien"] = json!(false);
        assert!(check_against(&bad, &s).is_some(), "{args:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1355: with `--wave-drag KAPPA`, the JSON of solve, trim, run, derivs,
/// hinge, shear, loads, grid, modes and polars holds `"wave_drag": KAPPA`
/// at the top; at Mach 0 (test.avl's run file with test.polars, below
/// every critical Mach) it is otherwise the plain JSON, and both pass the
/// command's schema; a string fails it.
#[test]
fn wave_drag_key() {
    let dir = std::env::temp_dir().join(format!("volar-json-wave-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    let p = ["--polars", "test.polars"];
    let runs: Vec<(&str, Vec<&str>)> = vec![
        ("solve", [&["solve", "--json", "test.avl"][..], &p].concat()),
        ("solve", [&["trim", "--json", "test.avl"][..], &p].concat()),
        ("solve", [&["run", "--json", "test.run"][..], &p].concat()),
        (
            "derivs",
            [&["derivs", "--json", "test.avl"][..], &p].concat(),
        ),
        ("hinge", [&["hinge", "--json", "test.avl"][..], &p].concat()),
        ("shear", [&["shear", "--json", "test.avl"][..], &p].concat()),
        ("loads", [&["loads", "--json", "test.avl"][..], &p].concat()),
        (
            "grid",
            [
                &["grid", "--json", "test.avl", "--vary", "alpha=0:4:2"][..],
                &p,
            ]
            .concat(),
        ),
        ("modes", [&["modes", "--json", "test.avl"][..], &p].concat()),
        (
            "bode",
            [
                &["bode", "--json", "test.avl", "--control", "elevator"][..],
                &p,
            ]
            .concat(),
        ),
        (
            "locus",
            [
                &["locus", "--json", "test.avl", "--speed", "20:30:2"][..],
                &p,
            ]
            .concat(),
        ),
        (
            "response",
            [
                &[
                    "response",
                    "--json",
                    "test.avl",
                    "--control",
                    "elevator",
                    "--step",
                    "1",
                    "--time",
                    "0.5",
                ][..],
                &p,
            ]
            .concat(),
        ),
        (
            "polars",
            vec!["polars", "--json", "test.avl", "--alpha", "0,4"],
        ),
    ];
    let get = |args: &[&str]| -> Value {
        // The clamp warnings go to stderr.
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}"))
    };
    for (name, args) in &runs {
        let s = schema(&format!("{name}.schema.json"));
        let plain = get(args);
        assert!(plain.get("wave_drag").is_none(), "{args:?}");
        let waved = get(&[&args[..], &["--wave-drag", "0.87"]].concat());
        assert_eq!(waved["wave_drag"], json!(0.87), "{args:?}");
        assert_eq!(check_against(&waved, &s), None, "{args:?}");
        let mut rest = waved.clone();
        rest.as_object_mut().unwrap().remove("wave_drag");
        // T1371: grid rows carry the wave drag's share of CD too; at
        // test.avl's Mach 0 no strip passes its critical Mach, so it is 0.
        // T1412, T1415: so do the cases of solve and the listings.
        let rows = match *name {
            "grid" => "rows",
            "solve" | "derivs" | "hinge" | "shear" | "modes" => "cases",
            _ => "",
        };
        // T1417, T1419: loads, response and locus hold it at the top.
        if ["loads", "response", "bode", "locus"].contains(name) {
            let cdw = rest.as_object_mut().unwrap().remove("cdw");
            assert_eq!(cdw, Some(json!(0.0)), "{args:?}");
        }
        // T1428: and each alpha of volar polars.
        if *name == "polars" {
            for a in rest["alphas"].as_array_mut().unwrap() {
                let cdw = a.as_object_mut().unwrap().remove("cdw");
                assert_eq!(cdw, Some(json!(0.0)), "{args:?}");
            }
        }
        if !rows.is_empty() {
            for row in rest[rows].as_array_mut().unwrap() {
                let cdw = row.as_object_mut().unwrap().remove("cdw");
                assert_eq!(cdw, Some(json!(0.0)), "{args:?}");
            }
        }
        assert!(rest == plain, "{args:?}: only the key differs");
        let mut bad = waved.clone();
        bad["wave_drag"] = json!("0.87");
        assert!(check_against(&bad, &s).is_some(), "{args:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1296: `volar response --json` matches response.schema.json, in
/// radians and in degrees, with and without `--polars`; its series are
/// the CSV's numbers bit for bit, and with `--polars` its `clamped`
/// equals `volar trim --polars --json`'s for the same case.
#[test]
fn response_outputs() {
    let dir =
        std::env::temp_dir().join(format!("volar-json-response-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    let run = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let s = schema("response.schema.json");
    let base = [
        "response",
        "test.avl",
        "--control",
        "elevator",
        "--step",
        "1",
        "--time",
        "0.5",
        "-q",
    ];
    for extra in [
        &[][..],
        &["--degrees"][..],
        &["--polars", "test.polars"][..],
        &["--damper", "elevator:q=-0.5"][..],
        &[
            "--damper",
            "elevator:theta=0.25",
            "--washout",
            "2",
            "--servo",
            "0.05",
            "--degrees",
        ][..],
    ] {
        let args = [&base[..], extra].concat();
        let csv = run(&args);
        let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
        assert_eq!(check_against(&v, &s), None, "{extra:?}");
        // T3355: the damper as given.
        let damper = match extra {
            ["--damper", "elevator:q=-0.5"] => {
                json!({ "control": "elevator", "state": "q", "gain": -0.5 })
            }
            ["--damper", ..] => json!({
                "control": "elevator", "state": "theta_deg", "gain": 0.25, "washout": 2.0,
                "servo": 0.05,
            }),
            _ => Value::Null,
        };
        assert_eq!(v["damper"], damper, "{extra:?}");
        assert_eq!(v["file"], json!("test.avl"));
        assert_eq!(v["case"], json!(1));
        let mut lines = csv.lines();
        let names: Vec<&str> = lines.next().unwrap().split(',').collect();
        assert_eq!(v["columns"], json!(names), "{extra:?}");
        // T3359: and its own column, the last.
        assert_eq!(names.last() == Some(&"damper"), damper != Value::Null);
        let rows: Vec<Vec<f64>> = lines
            .map(|l| l.split(',').map(|x| x.parse().unwrap()).collect())
            .collect();
        assert_eq!(rows.len(), 6);
        for (j, name) in names.iter().enumerate() {
            let col = v["series"][*name].as_array().unwrap();
            assert_eq!(col.len(), rows.len(), "{name}");
            for (x, row) in col.iter().zip(&rows) {
                assert_eq!(x.as_f64().unwrap().to_bits(), row[j].to_bits(), "{name}");
            }
        }
        if extra.is_empty() {
            assert_mutations_fail(&v, &s, "response");
            let mut bad = v.clone();
            bad["columns"][1] = json!("w");
            assert!(check_against(&bad, &s).is_some());
            assert!(v.get("polars").is_none() && v.get("clamped").is_none());
        }
        if extra.contains(&"--polars") {
            assert_eq!(v["polars"], json!("test.polars"));
            let trim: Value = serde_json::from_str(&run(&[
                "trim",
                "test.avl",
                "--polars",
                "test.polars",
                "--json",
                "-q",
            ]))
            .unwrap();
            let clamped = &trim["cases"][0]["clamped"];
            assert!(!clamped.as_array().unwrap().is_empty());
            assert_eq!(&v["clamped"], clamped);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1392: `volar locus --json` matches locus.schema.json for a speed and a
/// mass sweep, with and without `--polars`; its series print as the
/// table's numbers (`{:.6e}` for the parameter, `{:.7e}` for the
/// eigenvalues, null for `-`), and with `--polars` its `clamped` equals
/// `volar trim --polars --json`'s for the same case.
#[test]
fn locus_outputs() {
    let dir = std::env::temp_dir().join(format!("volar-json-locus-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    let run = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let s = schema("locus.schema.json");
    let mut changed = 0;
    for (sweep, parameter) in [
        (&["--speed", "20:30:3"][..], "velocity"),
        (&["--mass", "1:2:2"][..], "mass"),
        // T1400: the level-flight speed sweep.
        (&["--speed", "20:30:3", "--level"][..], "velocity"),
        // T3287: the center of gravity.
        (&["--cg=0:0.5:3"][..], "X_cg"),
        // T3174: a pitch damper's gain.
        (
            &["--loop=q=-1:0:3", "--control=elevator", "--degrees"][..],
            "gain",
        ),
    ] {
        // T1297: a trim a row, whose Reynolds numbers need a real density.
        let each = [
            "--polars",
            "test.polars",
            "--trim-each",
            "--wave-drag",
            "0.8",
        ];
        let again = parameter == "velocity" && sweep.len() == 2;
        let mut extras = vec![&[][..], &["--polars", "test.polars"][..]];
        extras.extend(again.then_some(&each[..]));
        for extra in extras {
            let args = [&["locus", "test.avl", "-q"][..], sweep, extra].concat();
            let table = run(&args);
            let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
            assert_eq!(check_against(&v, &s), None, "{args:?}");
            assert_eq!(v["parameter"], json!(parameter));
            let damper = json!({"control": "elevator", "state": "q_deg"});
            assert_eq!(v.get("loop"), (parameter == "gain").then_some(&damper));
            let mut lines = table.lines().skip(1);
            let names: Vec<&str> = lines
                .next()
                .unwrap()
                .trim_start_matches('#')
                .split_whitespace()
                .collect();
            assert_eq!(v["columns"], json!(names), "{args:?}");
            let rows: Vec<Vec<&str>> = lines.map(|l| l.split_whitespace().collect()).collect();
            assert!(rows.len() >= 2);
            for (j, name) in names.iter().enumerate() {
                let col = v["series"][*name].as_array().unwrap();
                assert_eq!(col.len(), rows.len(), "{name}");
                for (x, row) in col.iter().zip(&rows) {
                    let printed = match x.as_f64() {
                        None => {
                            assert!(x.is_null(), "{name}: {x}");
                            "-".to_string()
                        }
                        Some(x) if j == 0 => format!("{x:.6e}"),
                        Some(x) => format!("{x:.7e}"),
                    };
                    assert_eq!(printed, row[j], "{args:?} {name}");
                }
            }
            if extra.is_empty() {
                assert_mutations_fail(&v, &s, "locus");
                // T3299: with the modes' levels.
                let v: Value =
                    serde_json::from_str(&run(
                        &[&args[..], &["--json", "--levels", "A,IIL"]].concat()
                    ))
                    .unwrap();
                assert_eq!(check_against(&v, &s), None, "{args:?}");
                assert_eq!(v["levels"], json!({"category": "A", "class": "IIL"}));
                for (at, wrong) in [
                    ("/levels/class", json!("II-L")),
                    ("/levels/category", json!("D")),
                    ("/mode_levels/0/0", json!(1)),
                    ("/mode_levels/0", json!([])),
                ] {
                    let mut bad = v.clone();
                    *bad.pointer_mut(at).unwrap() = wrong;
                    assert!(check_against(&bad, &s).is_some(), "{at}");
                }
                assert!(v.get("level_changes").is_none());
                // T3338: with the places at which they change them.
                let both = ["--json", "--levels", "A,IIL", "--crossings"];
                let v: Value = serde_json::from_str(&run(&[&args[..], &both].concat())).unwrap();
                assert_eq!(check_against(&v, &s), None, "{args:?}");
                changed += v["level_changes"].as_array().unwrap().len();
                for (at, wrong) in [
                    ("/value", json!("1")),
                    ("/name", Value::Null),
                    ("/from", json!("level 1")),
                    ("/to", json!(2)),
                ] {
                    let mut bad = v.clone();
                    bad["level_changes"] = json!([
                        {"value": 1.0, "name": "phugoid", "from": "one", "to": "worse"}
                    ]);
                    assert_eq!(check_against(&bad, &s), None);
                    *bad["level_changes"][0].pointer_mut(at).unwrap() = wrong;
                    assert!(check_against(&bad, &s).is_some(), "{at}");
                }
                // T3164: and where an oscillation parts or two modes join.
                assert!(v["meetings"].is_array());
                for (at, wrong) in [
                    ("/value", json!("1")),
                    ("/re", Value::Null),
                    ("/oscillation", json!("wave")),
                    ("/reals", json!(["roll"])),
                    ("/reals/1", json!(2)),
                    ("/does", json!("part")),
                ] {
                    let mut bad = v.clone();
                    bad["meetings"] = json!([
                        {"value": 1.0, "re": -2.0, "oscillation": "roll_spiral",
                         "reals": ["roll", null], "does": "joins"}
                    ]);
                    assert_eq!(check_against(&bad, &s), None);
                    *bad["meetings"][0].pointer_mut(at).unwrap() = wrong;
                    assert!(check_against(&bad, &s).is_some(), "{at}");
                }
                assert!(v.get("polars").is_none() && v.get("clamped").is_none());
            } else {
                assert_eq!(v["polars"], json!("test.polars"));
                let trim: Value = serde_json::from_str(&run(&[
                    "trim",
                    "test.avl",
                    "--polars",
                    "test.polars",
                    "--json",
                    "-q",
                ]))
                .unwrap();
                let clamped = &trim["cases"][0]["clamped"];
                assert!(!clamped.as_array().unwrap().is_empty());
                assert_eq!(&v["clamped"], clamped);
                if extra.len() > 2 {
                    let trims = v["trims"].as_array().unwrap();
                    assert_eq!(trims.len(), rows.len());
                    assert!(trims.iter().all(|t| t["cdw"].is_number()), "{trims:?}");
                    // Each row's keys are needed, and no other is known.
                    for key in ["clamped", "re_range", "re_range_at", "other"] {
                        let mut bad = v.clone();
                        let row = bad["trims"][1].as_object_mut().unwrap();
                        if row.remove(key).is_none() {
                            row.insert(key.into(), json!(1));
                        }
                        assert!(check_against(&bad, &s).is_some(), "{key}");
                    }
                }
            }
        }
    }
    assert!(changed > 0);
    // T3362: a damper with a washout filter and a servo.
    let damper = ["--loop=q=-1:0:3", "--control=elevator", "--json"];
    let lags = ["--washout=2", "--servo=0.1"];
    let v = run(&[&["locus", "test.avl", "-q"][..], &damper, &lags].concat());
    let v: Value = serde_json::from_str(&v).unwrap();
    assert_eq!(check_against(&v, &s), None);
    let its = json!({"control": "elevator", "state": "q", "washout": 2.0, "servo": 0.1});
    assert_eq!(v["loop"], its);
    assert_mutations_fail(&v, &s, "locus --servo");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1394: a speed sweep of test.avl from 1 to 200 loses modes in some
/// rows (the table's `-`); `volar locus --json` has null exactly there,
/// and some.
#[test]
fn locus_nulls_are_the_dashes() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-locus-null-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test.run"),
    )
    .unwrap();
    let run = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let args = ["locus", "test.avl", "--speed", "1:200:5", "-q"];
    let table = run(&args);
    let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
    assert_eq!(check_against(&v, &schema("locus.schema.json")), None);
    let columns: Vec<&str> = v["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    let mut nulls = 0;
    for (i, line) in table.lines().skip(2).enumerate() {
        for (j, cell) in line.split_whitespace().enumerate() {
            let x = &v["series"][columns[j]][i];
            assert_eq!(x.is_null(), cell == "-", "row {i} {}: {x}", columns[j]);
            nulls += usize::from(x.is_null());
        }
    }
    assert!(nulls > 0);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1397: `volar response --help` says what `--json` holds.
#[test]
fn response_help_names_the_json() {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(["response", "--help"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let help = String::from_utf8(out.stdout).unwrap();
    assert!(
        help.contains(
            "With --json the series are the CSV's numbers bit for bit, and with --degrees the \
             angle and rate columns carry _deg in columns too"
        ),
        "{help}"
    );
}

/// T1398: `volar response --json` for a step gust: the series equal the
/// CSV's numbers bit for bit, in radians and degrees, and the schema
/// check passes.
#[test]
fn response_gust_outputs() {
    let dir = std::env::temp_dir().join(format!("volar-json-gust-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test.run"),
    )
    .unwrap();
    let run = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let s = schema("response.schema.json");
    let base = [
        "response", "test.avl", "--gust", "w", "--step", "1", "--time", "0.5", "-q",
    ];
    for extra in [&[][..], &["--degrees"][..]] {
        let args = [&base[..], extra].concat();
        let csv = run(&args);
        let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
        assert_eq!(check_against(&v, &s), None, "{extra:?}");
        let mut lines = csv.lines();
        let names: Vec<&str> = lines.next().unwrap().split(',').collect();
        assert_eq!(v["columns"], json!(names));
        let rows: Vec<Vec<f64>> = lines
            .map(|l| l.split(',').map(|x| x.parse().unwrap()).collect())
            .collect();
        assert_eq!(rows.len(), 6);
        let mut moved = false;
        for (j, name) in names.iter().enumerate() {
            let col = v["series"][*name].as_array().unwrap();
            assert_eq!(col.len(), rows.len(), "{name}");
            for (x, row) in col.iter().zip(&rows) {
                assert_eq!(x.as_f64().unwrap().to_bits(), row[j].to_bits(), "{name}");
                moved |= j > 0 && row[j] != 0.0;
            }
        }
        assert!(moved, "the gust moves the aircraft");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1399: `volar response --json --doublet`: the series equal the CSV's
/// numbers bit for bit, and up to the half period the rows equal the
/// step response's (the doublet is the step until then) to 1e-12 of each
/// column's peak.
#[test]
fn response_doublet_outputs() {
    let dir =
        std::env::temp_dir().join(format!("volar-json-doublet-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test.run"),
    )
    .unwrap();
    let run = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let s = schema("response.schema.json");
    let step = [
        "response",
        "test.avl",
        "--control",
        "elevator",
        "--step",
        "1",
        "--time",
        "0.6",
        "-q",
    ];
    let doublet = [&step[..], &["--doublet", "0.2"]].concat();
    let csv = run(&doublet);
    let v: Value = serde_json::from_str(&run(&[&doublet[..], &["--json"]].concat())).unwrap();
    assert_eq!(check_against(&v, &s), None);
    let w: Value = serde_json::from_str(&run(&[&step[..], &["--json"]].concat())).unwrap();
    let mut lines = csv.lines();
    let names: Vec<&str> = lines.next().unwrap().split(',').collect();
    let rows: Vec<Vec<f64>> = lines
        .map(|l| l.split(',').map(|x| x.parse().unwrap()).collect())
        .collect();
    assert_eq!(rows.len(), 7);
    let t: Vec<f64> = v["series"]["t"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect();
    let mut differs = false;
    for (j, name) in names.iter().enumerate() {
        let col = v["series"][*name].as_array().unwrap();
        let other = w["series"][*name].as_array().unwrap();
        let peak = col
            .iter()
            .chain(other)
            .map(|x| x.as_f64().unwrap().abs())
            .fold(0.0, f64::max);
        for (i, (x, row)) in col.iter().zip(&rows).enumerate() {
            let x = x.as_f64().unwrap();
            assert_eq!(x.to_bits(), row[j].to_bits(), "{name}");
            let y = other[i].as_f64().unwrap();
            if t[i] <= 0.2 + 1e-12 {
                assert!((x - y).abs() <= 1e-12 * peak, "{name} t {}: {x} {y}", t[i]);
            } else {
                differs |= x != y;
            }
        }
    }
    assert!(differs, "the doublet turns after its half period");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1401: `volar locus --json` with `--rate-terms` and with
/// `--approximate` prints as each table does, and differs from the plain
/// sweep's JSON (the options reach the JSON path).
#[test]
fn locus_options_reach_the_json() {
    let dir = std::env::temp_dir().join(format!(
        "volar-json-locus-opt-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test.run"),
    )
    .unwrap();
    let run = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let base = ["locus", "test.avl", "--speed", "20:30:3", "-q"];
    let plain: Value = serde_json::from_str(&run(&[&base[..], &["--json"]].concat())).unwrap();
    for option in ["--rate-terms", "--approximate"] {
        let args = [&base[..], &[option]].concat();
        let table = run(&args);
        let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
        assert_eq!(
            check_against(&v, &schema("locus.schema.json")),
            None,
            "{option}"
        );
        let columns: Vec<&str> = v["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        for (i, line) in table.lines().skip(2).enumerate() {
            for (j, cell) in line.split_whitespace().enumerate() {
                let printed = match v["series"][columns[j]][i].as_f64() {
                    None => "-".to_string(),
                    Some(x) if j == 0 => format!("{x:.6e}"),
                    Some(x) => format!("{x:.7e}"),
                };
                assert_eq!(printed, cell, "{option} row {i} {}", columns[j]);
            }
        }
        assert_ne!(v["series"], plain["series"], "{option}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1402: `volar response --json` with `--rate-terms` and with
/// `--approximate`: the series equal each CSV bit for bit and differ from
/// the plain run's (the options reach the JSON path).
#[test]
fn response_options_reach_the_json() {
    let dir =
        std::env::temp_dir().join(format!("volar-json-resp-opt-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test.run"),
    )
    .unwrap();
    let run = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let base = [
        "response",
        "test.avl",
        "--control",
        "elevator",
        "--step",
        "1",
        "--time",
        "0.5",
        "-q",
    ];
    let plain: Value = serde_json::from_str(&run(&[&base[..], &["--json"]].concat())).unwrap();
    for option in ["--rate-terms", "--approximate"] {
        let args = [&base[..], &[option]].concat();
        let csv = run(&args);
        let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
        assert_eq!(
            check_against(&v, &schema("response.schema.json")),
            None,
            "{option}"
        );
        let mut lines = csv.lines();
        let names: Vec<&str> = lines.next().unwrap().split(',').collect();
        for (i, line) in lines.enumerate() {
            for (j, cell) in line.split(',').enumerate() {
                let x: f64 = cell.parse().unwrap();
                let y = v["series"][names[j]][i].as_f64().unwrap();
                assert_eq!(x.to_bits(), y.to_bits(), "{option} row {i} {}", names[j]);
            }
        }
        assert_ne!(v["series"], plain["series"], "{option}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3054: `volar bode --json` matches bode.schema.json with gains and with
/// decibels, in radians and in degrees; its series are the CSV's numbers
/// bit for bit, a state that does not move being `-inf` dB there and
/// `"-Infinity"` here.
#[test]
fn bode_outputs() {
    let run = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(runs_dir())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let s = schema("bode.schema.json");
    // Etkin's approximate equations are decoupled: a vertical gust moves
    // no lateral state at all.
    let base = [
        "bode",
        "plane.avl",
        "--gust",
        "w",
        "--approximate",
        "--frequency",
        "0.1:10:4,3",
        "-q",
    ];
    for (extra, still) in [
        (&[][..], false),
        (&["--degrees"][..], false),
        (&["--db"][..], true),
        (&["--db", "--degrees"][..], true),
    ] {
        let args = [&base[..], extra].concat();
        let csv = run(&args);
        let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
        assert_eq!(check_against(&v, &s), None, "{extra:?}");
        assert_eq!(v["file"], json!("plane.avl"));
        assert_eq!(v["case"], json!(1));
        let mut lines = csv.lines();
        let names: Vec<&str> = lines.next().unwrap().split(',').collect();
        assert_eq!(v["columns"], json!(names), "{extra:?}");
        // An empty cell, a phase beside a gain of zero (T3223), as NaN.
        let cell = |x: &str| match x {
            "" => f64::NAN,
            x => x.parse().unwrap(),
        };
        let rows: Vec<Vec<f64>> = lines.map(|l| l.split(',').map(cell).collect()).collect();
        assert_eq!(rows.len(), 5);
        let (mut infinite, mut empty) = (0, 0);
        for (j, name) in names.iter().enumerate() {
            let col = v["series"][*name].as_array().unwrap();
            assert_eq!(col.len(), rows.len(), "{name}");
            for (x, row) in col.iter().zip(&rows) {
                if row[j] == f64::NEG_INFINITY {
                    assert_eq!(x, "-Infinity", "{name}");
                    assert!(name.ends_with("_db"), "{name}");
                    infinite += 1;
                } else if row[j].is_nan() {
                    assert_eq!(x, &Value::Null, "{name}");
                    assert!(name.ends_with("_phase"), "{name}");
                    empty += 1;
                } else {
                    assert_eq!(x.as_f64().unwrap().to_bits(), row[j].to_bits(), "{name}");
                }
            }
        }
        // Six lateral states at five frequencies.
        assert_eq!(infinite, if still { 30 } else { 0 }, "{extra:?}");
        assert_eq!(empty, 30, "{extra:?}");
        if extra.is_empty() {
            assert_mutations_fail(&v, &s, "bode");
            let mut bad = v.clone();
            bad["series"]["w_gain"][0] = json!("Infinity");
            assert!(check_against(&bad, &s).is_some());
            let mut bad = v.clone();
            bad["columns"].as_array_mut().unwrap().pop();
            assert!(check_against(&bad, &s).is_some());
        }
    }
    // T3075: a row per state, the CSV's numbers bit for bit.
    for (extra, unit) in [
        (&["--summary"][..], "gain"),
        (&["--summary", "--degrees"][..], "gain"),
        (&["--summary", "--db"][..], "db"),
    ] {
        let args = [&base[..], extra].concat();
        let csv = run(&args);
        let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
        assert_eq!(check_against(&v, &s), None, "{extra:?}");
        assert_eq!(v["frequencies"], json!([0.1, 10.0]));
        let mut lines = csv.lines();
        let names: Vec<&str> = lines.next().unwrap().split(',').collect();
        let (slowest, peak) = (format!("slowest_{unit}"), format!("peak_{unit}"));
        assert_eq!(
            names,
            ["state", &slowest, &peak, "peak_frequency", "bandwidth"]
        );
        let rows = v["summary"].as_array().unwrap();
        assert_eq!(rows.len(), 12);
        let mut empty = 0;
        for (row, line) in rows.iter().zip(lines) {
            for (name, cell) in names.iter().zip(line.split(',')) {
                match (&row[*name], cell) {
                    (Value::Null, "") => empty += 1,
                    (Value::String(s), "-inf") => assert_eq!(s, "-Infinity"),
                    (Value::String(s), _) => assert_eq!(s, cell),
                    (x, _) => assert_eq!(
                        x.as_f64().unwrap().to_bits(),
                        cell.parse::<f64>().unwrap().to_bits(),
                        "{name}"
                    ),
                }
            }
        }
        // The six lateral states have neither a peak nor a bandwidth.
        assert!(empty >= 12, "{empty}");
        if extra.len() == 1 {
            assert_mutations_fail(&v, &s, "bode --summary");
            let mut both = v.clone();
            both["columns"] = json!([]);
            both["series"] = json!({});
            assert!(check_against(&both, &s).is_some());
        }
    }
    // T3345: with a washout filter in the loop.
    let washed = ["bode", "b737.avl", "--control=rudder", "--loop=r=20", "-q"];
    let v = run(&[&washed[..], &["--washout=4", "--json"]].concat());
    let v: Value = serde_json::from_str(&v).unwrap();
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(
        v["loop"],
        json!({"state": "r", "gain": 20.0, "washout": 4.0})
    );
    assert_mutations_fail(&v, &s, "bode --washout");
    // T3361: and a servo.
    let v = run(&[&washed[..], &["--servo=0.1", "--json"]].concat());
    let v: Value = serde_json::from_str(&v).unwrap();
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["loop"], json!({"state": "r", "gain": 20.0, "servo": 0.1}));
    assert_mutations_fail(&v, &s, "bode --servo");
    // T3169: a damper's margins, the CSV's numbers bit for bit.
    for (extra, unit, state) in [
        (&[][..], "factor", "r"),
        (&["--degrees"], "factor", "r_deg"),
        (&["--db"], "db", "r"),
    ] {
        let base = ["bode", "b737.avl", "--control=rudder", "--loop=r=20", "-q"];
        let args = [&base[..], extra].concat();
        let csv = run(&args);
        let v: Value = serde_json::from_str(&run(&[&args[..], &["--json"]].concat())).unwrap();
        assert_eq!(check_against(&v, &s), None, "{extra:?}");
        assert_eq!(v["loop"], json!({"state": state, "gain": 20.0}));
        assert_eq!(v["frequencies"], json!([0.01, 100.0]));
        let mut rows = vec!["margin,frequency,value".to_owned()];
        for (key, value, name) in [
            ("gain_margins", unit, format!("gain_{unit}")),
            ("phase_margins", "degrees", "phase".into()),
        ] {
            let margins = v[key].as_array().unwrap();
            assert!(!margins.is_empty(), "{extra:?} {key}");
            for m in margins {
                let number = |k: &str| m[k].as_f64().unwrap();
                rows.push(format!("{name},{},{}", number("frequency"), number(value)));
            }
        }
        // T3170: the closed loop's least damped mode.
        let (re, im) = (&v["closed_loop"]["re"], &v["closed_loop"]["im"]);
        let (re, im) = (re.as_f64().unwrap(), im.as_f64().unwrap());
        assert_eq!(v["closed_loop"]["stable"], json!(re < 0.0));
        rows.push(format!("closed_loop,{im},{re}"));
        assert_eq!(csv.lines().collect::<Vec<_>>(), rows, "{extra:?}");
        assert_mutations_fail(&v, &s, "bode --loop");
        let mut both = v.clone();
        both["summary"] = json!([]);
        assert!(check_against(&both, &s).is_some());
    }
}

/// T1403: with `--json`, `volar response`, `volar bode` and `volar locus` fail as they do
/// without it: a missing run case, an unknown control and an unreadable
/// side file give exit code 1, empty stdout and the same stderr.
#[test]
fn response_and_locus_json_errors() {
    let dir = std::env::temp_dir().join(format!("volar-json-errors-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test.run"),
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    let step = ["--control", "elevator", "--step", "1", "-q"];
    let cases: Vec<Vec<&str>> = vec![
        [&["response", "test.avl", "--case", "9"][..], &step].concat(),
        vec![
            "response",
            "test.avl",
            "--control",
            "nope",
            "--step",
            "1",
            "-q",
        ],
        [
            &["response", "test.avl", "--polars", "missing.polars"][..],
            &step,
        ]
        .concat(),
        vec!["bode", "test.avl", "--gust", "w", "--case", "9", "-q"],
        vec!["bode", "test.avl", "--control", "nope", "-q"],
        vec![
            "locus", "test.avl", "--speed", "20:30:2", "--case", "9", "-q",
        ],
        vec![
            "locus",
            "test.avl",
            "--speed",
            "20:30:2",
            "--polars",
            "missing.polars",
            "-q",
        ],
    ];
    for args in &cases {
        let plain = run(args);
        let json = run(&[&args[..], &["--json"]].concat());
        assert_eq!(plain.status.code(), Some(1), "{args:?}");
        assert_eq!(json.status.code(), Some(1), "{args:?}");
        assert!(json.stdout.is_empty(), "{args:?}");
        assert!(!plain.stderr.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8_lossy(&json.stderr),
            String::from_utf8_lossy(&plain.stderr),
            "{args:?}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1404: docs/cli-json.md has a `## \`volar <sub> --json` section for
/// every subcommand docs/cli.md lists with a `--json` option, and names
/// every schema file in docs/schema/ by its path.
#[test]
fn cli_json_page_covers_every_json_output() {
    let read = |rel: &str| {
        std::fs::read_to_string(workspace_root().join(rel))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let cli = read("docs/cli.md");
    let page = read("docs/cli-json.md");
    let mut current = String::new();
    let mut with = Vec::new();
    for line in cli.lines() {
        if let Some(h) = line.strip_prefix("## `volar ") {
            current = h.trim_end_matches('`').to_string();
        } else if line.starts_with("| `--json` |") {
            with.push(current.clone());
        }
    }
    assert!(with.len() >= 15, "{with:?}");
    for sub in &with {
        assert!(
            page.contains(&format!("\n## `volar {sub} --json")),
            "no section for volar {sub} --json"
        );
    }
    let mut n = 0;
    for e in std::fs::read_dir(workspace_root().join("docs/schema")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        if name.ends_with(".schema.json") {
            n += 1;
            assert!(
                page.contains(&format!("schema/{name}")),
                "{name} is not named"
            );
        }
    }
    assert!(n >= 14, "{n} schemas");
}

/// T1405: every schema file in docs/schema/ is checked by some test of
/// this file (`schema("<name>")`), so a schema nobody validates is caught.
#[test]
fn every_schema_is_checked() {
    let me =
        std::fs::read_to_string(workspace_root().join("crates/volar-cli/tests/json_schema.rs"))
            .unwrap();
    let mut n = 0;
    for e in std::fs::read_dir(workspace_root().join("docs/schema")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        if name.ends_with(".schema.json") {
            n += 1;
            assert!(
                me.contains(&format!("schema(\"{name}\")")),
                "{name} is not checked"
            );
        }
    }
    assert!(n >= 14, "{n} schemas");
}

/// The schema keywords [`invalid`] checks, and the annotations it may
/// skip (T1406).
const KNOWN_KEYWORDS: [&str; 20] = [
    "$ref",
    "additionalProperties",
    "const",
    "enum",
    "items",
    "maxItems",
    "maximum",
    "minItems",
    "minLength",
    "minimum",
    "exclusiveMinimum",
    "oneOf",
    "properties",
    "required",
    "type",
    "description",
    "title",
    "$schema",
    "$id",
    "$defs",
];

/// The keywords of schema `s` that [`KNOWN_KEYWORDS`] lacks, with their
/// paths (names under `properties` and `$defs` are not keywords, nor is
/// anything inside `const` or `enum`).
fn unknown_keywords(s: &Value, path: &str, out: &mut Vec<String>) {
    match s {
        Value::Object(o) => {
            for (k, v) in o {
                if !KNOWN_KEYWORDS.contains(&k.as_str()) {
                    out.push(format!("{path}/{k}"));
                }
                match k.as_str() {
                    "properties" | "$defs" => {
                        for (name, sub) in v.as_object().unwrap() {
                            unknown_keywords(sub, &format!("{path}/{k}/{name}"), out);
                        }
                    }
                    "const" | "enum" => {}
                    _ => unknown_keywords(v, &format!("{path}/{k}"), out),
                }
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                unknown_keywords(v, &format!("{path}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// T1406: every schema in docs/schema/ uses only keywords this file's
/// validator checks (or annotations), so no schema claims a check nobody
/// runs; a schema with `pattern` or `format` is caught.
#[test]
fn schemas_use_only_checked_keywords() {
    let mut bad = Vec::new();
    unknown_keywords(
        &json!({"type": "object", "properties": {"pattern": {"type": "string", "pattern": "^a", "format": "date"}}}),
        "$",
        &mut bad,
    );
    assert_eq!(
        bad,
        vec![
            "$/properties/pattern/format".to_string(),
            "$/properties/pattern/pattern".to_string()
        ]
    );
    let mut n = 0;
    for e in std::fs::read_dir(workspace_root().join("docs/schema")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        if name.ends_with(".schema.json") {
            n += 1;
            let mut bad = Vec::new();
            unknown_keywords(&schema(&name), "$", &mut bad);
            assert!(bad.is_empty(), "{name}: {bad:?}");
        }
    }
    assert!(n >= 14, "{n} schemas");
}

/// Schema `s`'s required keys missing from their `properties` and its
/// `$ref`s that name no `$defs` entry of `root`, with their paths (T1407).
fn dangling(s: &Value, root: &Value, path: &str, out: &mut Vec<String>) {
    match s {
        Value::Object(o) => {
            if let Some(req) = o.get("required").and_then(Value::as_array) {
                for r in req {
                    let r = r.as_str().unwrap();
                    if o.get("properties").and_then(|p| p.get(r)).is_none() {
                        out.push(format!("{path}: required {r}"));
                    }
                }
            }
            if let Some(r) = o.get("$ref").and_then(Value::as_str) {
                let found = r
                    .strip_prefix("#/$defs/")
                    .is_some_and(|name| root["$defs"].get(name).is_some());
                if !found {
                    out.push(format!("{path}: $ref {r}"));
                }
            }
            for (k, v) in o {
                match k.as_str() {
                    "const" | "enum" => {}
                    "properties" | "$defs" => {
                        for (name, sub) in v.as_object().unwrap() {
                            dangling(sub, root, &format!("{path}/{k}/{name}"), out);
                        }
                    }
                    _ => dangling(v, root, &format!("{path}/{k}"), out),
                }
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                dangling(v, root, &format!("{path}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// T1407: in every schema of docs/schema/, each `required` key has a
/// property and each `$ref` names a `$defs` entry; a typo of either is
/// caught.
#[test]
fn schemas_have_no_dangling_names() {
    let bad_schema = json!({
        "$defs": {"a": {"type": "number"}},
        "type": "object",
        "properties": {"x": {"$ref": "#/$defs/b"}, "y": {"$ref": "#/$defs/a"}},
        "required": ["x", "z"]
    });
    let mut bad = Vec::new();
    dangling(&bad_schema, &bad_schema, "$", &mut bad);
    assert_eq!(
        bad,
        vec![
            "$: required z".to_string(),
            "$/properties/x: $ref #/$defs/b".to_string()
        ]
    );
    let mut n = 0;
    for e in std::fs::read_dir(workspace_root().join("docs/schema")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        if name.ends_with(".schema.json") {
            n += 1;
            let s = schema(&name);
            let mut bad = Vec::new();
            dangling(&s, &s, "$", &mut bad);
            assert!(bad.is_empty(), "{name}: {bad:?}");
        }
    }
    assert!(n >= 14, "{n} schemas");
}

/// The `$ref` targets in `s` (T1408).
fn refs(s: &Value, out: &mut Vec<String>) {
    match s {
        Value::Object(o) => {
            if let Some(r) = o.get("$ref").and_then(Value::as_str) {
                out.push(r.to_string());
            }
            o.values().for_each(|v| refs(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| refs(v, out)),
        _ => {}
    }
}

/// T1408: every `$defs` entry of each schema in docs/schema/ is used by a
/// `$ref` of that schema.
#[test]
fn schemas_have_no_unused_defs() {
    let mut n = 0;
    for e in std::fs::read_dir(workspace_root().join("docs/schema")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        if name.ends_with(".schema.json") {
            n += 1;
            let s = schema(&name);
            let mut used = Vec::new();
            refs(&s, &mut used);
            if let Some(defs) = s.get("$defs").and_then(Value::as_object) {
                for d in defs.keys() {
                    assert!(
                        used.contains(&format!("#/$defs/{d}")),
                        "{name}: $defs/{d} is unused"
                    );
                }
            }
        }
    }
    assert!(n >= 14, "{n} schemas");
}

/// T1410: tools/plot/plot_json.py reads only keys that response.schema.json
/// or locus.schema.json define (each `v["..."]` or `v['...']`).
#[test]
fn plot_script_uses_schema_keys() {
    let script = std::fs::read_to_string(workspace_root().join("tools/plot/plot_json.py"))
        .unwrap()
        .replace("\r\n", "\n");
    let (r, l) = (schema("response.schema.json"), schema("locus.schema.json"));
    let mut keys = Vec::new();
    for quote in ['"', '\''] {
        let open = format!("v[{quote}");
        let mut rest = script.as_str();
        while let Some(i) = rest.find(&open) {
            rest = &rest[i + open.len()..];
            let key = &rest[..rest.find(quote).unwrap()];
            keys.push(key.to_string());
        }
    }
    keys.sort();
    keys.dedup();
    assert_eq!(keys, ["case", "columns", "file", "parameter", "series"]);
    for k in &keys {
        assert!(
            r["properties"].get(k).is_some() || l["properties"].get(k).is_some(),
            "{k}"
        );
    }
    // `parameter` is what tells a locus file from a response file.
    assert!(r["properties"].get("parameter").is_none());
    assert!(
        l["required"]
            .as_array()
            .unwrap()
            .contains(&json!("parameter"))
    );
}

/// T1537: `volar replay --check LOG --json`'s verdicts.
#[test]
fn replay_check_outputs() {
    let s = schema("replay.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-replay-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let modew = workspace_root().join("tests/data/modew");
    let operw = workspace_root().join("tests/data/operw");
    std::fs::write(dir.join("short.log"), " AVL   c>  ").unwrap();
    std::fs::write(dir.join("none.log"), "no prompt here\n").unwrap();
    // Each replay saves into a folder of its own: MODE's W asks before
    // it overwrites a file an earlier replay left.
    let runs = std::cell::Cell::new(0);
    let run = |keys: &Path, log: &Path, extra: &[&str]| {
        runs.set(runs.get() + 1);
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .arg("replay")
            .arg(runs_dir().join("plane.avl"))
            .arg(keys)
            .arg("--dir")
            .arg(format!("files{}", runs.get()))
            .arg("--check")
            .arg(log)
            .arg("--json")
            .args(extra)
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code(), v, String::from_utf8(out.stderr).unwrap())
    };
    let w_keys = modew.join("plane-w.keys");
    let cases = [
        run(
            &w_keys,
            &modew.join("plane-w.log"),
            &["--round-off", "--skip-mode-shapes"],
        ),
        run(&operw.join("plane-w.keys"), &operw.join("plane-w.log"), &[]),
        run(&w_keys, &dir.join("short.log"), &[]),
        run(&w_keys, &dir.join("none.log"), &["--round-off"]),
    ];
    let reasons: Vec<&str> = cases
        .iter()
        .map(|(_, v, _)| v.get("reason").and_then(Value::as_str).unwrap_or("match"))
        .collect();
    assert_eq!(reasons, ["match", "differs", "log_ends", "no_prompt"]);
    for (code, v, err) in &cases {
        assert_eq!(check_against(v, &s), None, "{v}");
        assert_mutations_fail(v, &s, "replay");
        let matched = v["matched"].as_bool().unwrap();
        assert_eq!(*code, Some(if matched { 0 } else { 1 }), "{v}");
        if let Some(m) = v.get("message").and_then(Value::as_str) {
            assert!(err.ends_with(&format!(": {m}\n")), "{err}");
        } else {
            assert!(err.contains("the text matches AVL's log"), "{err}");
        }
    }
    // How many numbers differ only in their last digit depends on the
    // math library (pinned with glibc's, as the recordings were made).
    let let_through = cases[0].1["numbers_let_through"].as_u64().unwrap();
    if volar_testdata::GLIBC_MATH {
        assert_eq!(let_through, 150);
    } else {
        assert!(let_through > 0, "{let_through}");
    }
    assert_eq!(cases[0].1["commands"], 1);
    assert_eq!(cases[1].1["command"], 1);
    assert!(cases[1].1["avl"].as_str().unwrap().contains("-0.782E-34"));
    assert_eq!(cases[2].1["command"], 1);
    // Without --json the stdout is the menus' text, not JSON.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(&w_keys)
        .args(["--dir", "files-text", "--check"])
        .arg(modew.join("plane-w.log"))
        .args(["--round-off", "--skip-mode-shapes"])
        .output()
        .unwrap();
    assert!(serde_json::from_slice::<Value>(&out.stdout).is_err());
    assert!(String::from_utf8_lossy(&out.stdout).contains("  mode 1:"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1309: `volar sweep --summary CSV --json` against its schema, with a
/// failed row (null ranges come from a column without values).
#[test]
fn sweep_summary_outputs() {
    let s = schema("sweep-summary.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-sweep-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let csv = "alpha,CL,CD,error\n0,0.1,0.01,\n2,0.3,0.02,\n4,,,singular\n";
    std::fs::write(dir.join("a.csv"), csv).unwrap();
    std::fs::write(dir.join("b.csv"), "alpha,CL,error\n0,,bad\n").unwrap();
    for (name, solved, failed, rows) in [("a.csv", 2, 1, [3]), ("b.csv", 0, 1, [1])] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["sweep", "--summary", name, "--json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{name}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None, "{v}");
        assert_mutations_fail(&v, &s, "sweep summary");
        assert_eq!(v["solved"], solved);
        assert_eq!(v["failed"], failed);
        // T1775: which rows failed, from 1.
        assert_eq!(v["failed_rows"], serde_json::json!(rows));
        let c = &v["columns"][0];
        assert_eq!(check_against(&c.clone(), &s["$defs"]["column"]), None);
    }
    let v: Value = serde_json::from_slice(
        &Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["sweep", "--summary", "b.csv", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(v["columns"][0]["least"], Value::Null);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1769: `volar sweep --dry-run --json` against its schema.
#[test]
fn sweep_dry_run_output() {
    let s = schema("sweep-dry-run.schema.json");
    let data = workspace_root().join("tests/data/sweepfile");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&data)
        .args(["sweep", "sweep.toml", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None, "{v}");
    assert_mutations_fail(&v, &s, "sweep dry run");
    assert_eq!(v["points"].as_array().unwrap().len(), 6);
    assert_eq!(v["mass"], Value::Null);
    // T2231: always there, empty without a refused Mach value.
    assert_eq!(v["mach_warnings"], serde_json::json!([]));
    // T2354: always there, empty when the base case (1) trims nothing.
    assert_eq!(v["dropped_trims"], serde_json::json!([]));
    let mut bad = v.clone();
    bad.as_object_mut().unwrap().remove("mach_warnings");
    assert!(check_against(&bad, &s).is_some(), "a missing key refused");
    // T2207: a Mach parameter past 1 fills `mach_warnings`.
    let dir =
        std::env::temp_dir().join(format!("volar-json-dry-mach-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    // T2593: `derived` with its table.
    let text = std::fs::read_to_string(data.join("sweep.toml")).unwrap()
        + "\n[[derived]]\npath = \"Sref\"\nexpr = \"1 + rudder\"\n";
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["sweep", "sweep.toml", "--dry-run", "--json"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None, "{v}");
    for key in ["paths", "points"] {
        let mut bad = v.clone();
        bad["derived"].as_object_mut().unwrap().remove(key);
        assert!(check_against(&bad, &s).is_some(), "{key} missing");
        let mut bad = v.clone();
        bad["derived"][key] = serde_json::json!([]);
        assert!(check_against(&bad, &s).is_some(), "{key} empty");
        let mut bad = v.clone();
        bad["derived"][key][0] = serde_json::json!(1);
        assert!(check_against(&bad, &s).is_some(), "{key} of a wrong type");
    }
    let mut bad = v.clone();
    bad["derived"]["extra"] = serde_json::json!(1);
    assert!(check_against(&bad, &s).is_some(), "an unknown key refused");
    assert_eq!(v["derived"]["points"].as_array().unwrap().len(), 6);
    assert_eq!(v["geometries"], 2);
    // T2781: `refusal`, what the run would say before its first point.
    let base = std::fs::read_to_string(data.join("sweep.toml")).unwrap();
    for (from, to, line) in [
        ("\"alpha\"", "\"Sreff\"", serde_json::json!(7)),
        ("sub.avl", "broken.avl", Value::Null),
    ] {
        std::fs::write(dir.join("broken.avl"), "T\n0.0\n0 0 0\n1 1\n").unwrap();
        let text = base.replacen(from, to, 1);
        assert_ne!(text, base);
        std::fs::write(dir.join("sweep.toml"), text).unwrap();
        let v = volar(&dir, &["sweep", "sweep.toml", "--dry-run", "--json"]);
        assert_eq!(check_against(&v, &s), None, "{v}");
        assert_eq!(v["refusal"]["line"], line, "{v}");
        // T3251: `refusals` has it first.
        assert_eq!(v["refusals"], serde_json::json!([v["refusal"]]), "{v}");
        for wrong in [serde_json::json!([]), v["refusal"].clone(), Value::Null] {
            let mut bad = v.clone();
            bad["refusals"] = wrong;
            assert!(check_against(&bad, &s).is_some(), "refusals");
        }
        let mut bad = v.clone();
        bad["refusals"][0].as_object_mut().unwrap().remove("line");
        assert!(check_against(&bad, &s).is_some(), "refusals without a line");
        for (key, wrong) in [("line", serde_json::json!(0)), ("message", Value::Null)] {
            let mut bad = v.clone();
            bad["refusal"][key] = wrong;
            assert!(check_against(&bad, &s).is_some(), "{key}");
            bad["refusal"].as_object_mut().unwrap().remove(key);
            assert!(check_against(&bad, &s).is_some(), "no {key}");
        }
    }
    let text = std::fs::read_to_string(data.join("sweep.toml"))
        .unwrap()
        .replace(
            "path = \"rudder\"\nvalues = [0, 3]",
            "path = \"Mach\"\nvalues = [0, 1.2]",
        );
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["sweep", "sweep.toml", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None, "{v}");
    // Its items are checked.
    let mut bad = v.clone();
    bad["mach_warnings"][0]["point"] = serde_json::json!(0);
    assert!(check_against(&bad, &s).is_some(), "point 0 refused");
    let mut bad = v.clone();
    bad["mach_warnings"][0]["extra"] = serde_json::json!(1);
    assert!(check_against(&bad, &s).is_some(), "an unknown key refused");
    let tail =
        "is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs";
    assert_eq!(
        v["mach_warnings"],
        serde_json::json!(
            [2, 4, 6]
                .map(|n| serde_json::json!({"point": n, "message": format!("Mach 1.2 {tail}")}))
        )
    );
    // T2354: base case 2 trims alpha and elevator: the swept alpha's trim
    // is dropped, in the JSON and as a note in the text dry run.
    let text = std::fs::read_to_string(data.join("sweep.toml"))
        .unwrap()
        .replace("\r\n", "\n")
        .replace("case = 1", "case = 2");
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let dry = |json: bool| {
        let mut args = vec!["sweep", "sweep.toml", "--dry-run"];
        if json {
            args.push("--json");
        }
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    let note = "Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped.";
    let out = dry(true);
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None, "{v}");
    assert_eq!(
        v["dropped_trims"],
        serde_json::json!([{"path": "alpha", "message": note}])
    );
    let mut bad = v.clone();
    bad["dropped_trims"][0]["extra"] = serde_json::json!(1);
    assert!(check_against(&bad, &s).is_some(), "an unknown key refused");
    let mut bad = v.clone();
    bad.as_object_mut().unwrap().remove("dropped_trims");
    assert!(check_against(&bad, &s).is_some(), "a missing key refused");
    let out = dry(false);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr
            .lines()
            .any(|l| l == format!("volar sweep: note: {note}")),
        "{stderr}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3794: a rerun's JSON has the notes that the run has on stderr, and those of
/// the dry run are the dry run's own; stderr stays empty.
#[test]
fn sweep_rerun_output_has_the_notes() {
    let s = schema("sweep-rerun.schema.json");
    // The merged table's summary is the summary, with all of its keys.
    let own = schema("sweep-summary.schema.json");
    assert_eq!(s["properties"]["summary"]["properties"], own["properties"]);
    assert_eq!(s["$defs"], own["$defs"]);
    let dir = std::env::temp_dir().join(format!("volar-json-notes-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(workspace_root().join("tests/data/flap-tables")).unwrap() {
        let f = f.unwrap().path();
        std::fs::copy(&f, dir.join(f.file_name().unwrap())).unwrap();
    }
    for f in ["vanilla.avl", "vanilla.run", "sd7037.dat"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    let deep = workspace_root().join("tests/data/polars/deep.csv");
    std::fs::copy(deep, dir.join("deep.csv")).unwrap();
    std::fs::write(
        dir.join("bare.polars"),
        "Wing, 1, deep.csv\nWing, 2, deep.csv\n",
    )
    .unwrap();
    let mass = "Lunit = 1.0 m\nMunit = 1.0 kg\nTunit = 1.0 s\ng = 9.81\nrho = 1.225\n\
                10.0 0.65 0.0 0.0 4.0 3.0 6.0\n";
    std::fs::write(dir.join("vanilla.mass"), mass).unwrap();
    let volar = |args: &[&str]| {
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(&dir).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let notes = [
        "idle_fast",
        "extended_polars",
        "no_flap_table",
        "moved_by_cores",
    ];
    for (file, text, there) in [
        (
            "wing.toml",
            "[sweep]\nmodel = \"wing.avl\"\npolars = \"bare.polars\"\nextend_polars = true\n\
             fast = true\n[[parameter]]\npath = \"flap\"\nvalues = [0, 5]\n\
             [output]\ncolumns = [\"stall_margin\"]\n",
            &notes[..3],
        ),
        (
            "vanilla.toml",
            "[sweep]\nmodel = \"vanilla.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [1, 3]\n\
             [output]\ncolumns = [\"short_period.wn\"]\n",
            &notes[3..],
        ),
    ] {
        std::fs::write(dir.join(file), text).unwrap();
        let (csv, said) = volar(&["sweep", file, "--no-summary"]);
        std::fs::write(dir.join("f.csv"), csv).unwrap();
        let rerun = [
            "sweep",
            file,
            "--rerun-failed",
            "f.csv",
            "-o",
            "g.csv",
            "--force",
        ];
        let (json, quiet) = volar(&[&rerun[..], &["--json"]].concat());
        assert_eq!(quiet, "", "{file}");
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(check_against(&v, &s), None, "{v}");
        assert_mutations_fail(&v, &s, file);
        let dry: Value =
            serde_json::from_str(&volar(&["sweep", file, "--dry-run", "--json"]).0).unwrap();
        for key in notes {
            assert_eq!(
                v.get(key).is_some(),
                there.contains(&key),
                "{file} {key}: {v}"
            );
            // The dry run solves nothing, so it has none of the cores.
            if key != "moved_by_cores" {
                assert_eq!(v.get(key), dry.get(key), "{file} {key}");
            } else {
                assert_eq!(dry.get(key), None);
            }
        }
        // As many as the text output notes.
        let lines = said
            .lines()
            .filter(|l| l.starts_with("volar sweep: note: "));
        let trims = v["dropped_trims"].as_array().unwrap().len();
        assert_eq!(lines.count(), there.len() + trims, "{said}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1792: `volar sweep FILE --rerun-failed CSV --json` against its schema.
#[test]
fn sweep_rerun_output() {
    let s = schema("sweep-rerun.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-rerun-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/sweepfile");
    for f in ["sub.avl", "sub.dat", "sub.run", "sweep.toml"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let volar = |args: &[&str]| {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    let fresh = String::from_utf8(volar(&["sweep", "sweep.toml"]).stdout).unwrap();
    let mut lines: Vec<String> = fresh.lines().map(str::to_string).collect();
    let width = lines[0].split(',').count();
    let cells: Vec<String> = lines[2].split(',').map(str::to_string).collect();
    lines[2] = format!("{},{},{}bad", cells[0], cells[1], ",".repeat(width - 3));
    std::fs::write(dir.join("f.csv"), lines.join("\n") + "\n").unwrap();
    let out = volar(&[
        "sweep",
        "sweep.toml",
        "--rerun-failed",
        "f.csv",
        "--json",
        "-o",
        "g.csv",
    ]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None, "{v}");
    assert_mutations_fail(&v, &s, "sweep rerun");
    assert_eq!(v["rerun"], serde_json::json!({"before": 1, "after": 0}));
    assert_eq!(v["summary"]["solved"], 6);
    // T2370: always there, empty when the base case trims nothing.
    assert_eq!(v["dropped_trims"], serde_json::json!([]));
    // Base case 2 trims alpha: listed in the JSON, nothing on stderr.
    let text = std::fs::read_to_string(dir.join("sweep.toml"))
        .unwrap()
        .replace("\r\n", "\n")
        .replace("case = 1", "case = 2");
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let fresh = String::from_utf8(volar(&["sweep", "sweep.toml"]).stdout).unwrap();
    let mut lines: Vec<String> = fresh.lines().map(str::to_string).collect();
    let width = lines[0].split(',').count();
    let cells: Vec<String> = lines[2].split(',').map(str::to_string).collect();
    lines[2] = format!("{},{},{}bad", cells[0], cells[1], ",".repeat(width - 3));
    std::fs::write(dir.join("f2.csv"), lines.join("\n") + "\n").unwrap();
    let out = volar(&[
        "sweep",
        "sweep.toml",
        "--rerun-failed",
        "f2.csv",
        "--json",
        "-o",
        "g2.csv",
    ]);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(check_against(&v, &s), None, "{v}");
    assert_eq!(
        v["dropped_trims"],
        serde_json::json!([{"path": "alpha", "message": "Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped."}])
    );
    let mut bad = v.clone();
    bad["dropped_trims"][0]["extra"] = serde_json::json!(1);
    assert!(check_against(&bad, &s).is_some(), "an unknown key refused");
    let mut bad = v.clone();
    bad.as_object_mut().unwrap().remove("dropped_trims");
    assert!(check_against(&bad, &s).is_some(), "a missing key refused");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2225: `volar check --json FILE.toml` against its schema: a clean sweep,
/// one with refused Mach values, and refused ones.
#[test]
fn check_sweep_output() {
    let s = schema("check-sweep.schema.json");
    let data = workspace_root().join("tests/data/sweepfile");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-check-sweep-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run", "sweep.toml"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let base = std::fs::read_to_string(data.join("sweep.toml")).unwrap();
    let run = |name: &str, text: &str| {
        std::fs::write(dir.join(name), text).unwrap();
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["check", "--json", name])
            .output()
            .unwrap();
        assert!(out.stderr.is_empty(), "{name}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None, "{v}");
        (out.status.code(), v)
    };
    let (code, ok) = run("sweep.toml", &base);
    assert_eq!(code, Some(0));
    assert_eq!(
        ok,
        serde_json::json!({"file": "sweep.toml", "status": "ok", "points": 6, "error": null, "errors": [], "mach_warnings": [], "dropped_trims": [], "uses": {
            "model": "sub.avl", "mass": null, "run": "sub.run", "case": 1, "load_factor": null,
            "polars": null,
            "mode_system": {"approximate": false, "rate_terms": false, "lag": null, "lag_pairs": []},
        }})
    );
    assert_mutations_fail(&ok, &s, "check sweep");
    let (code, mach) = run(
        "m.toml",
        &base.replace(
            "path = \"rudder\"\nvalues = [0, 3]",
            "path = \"Mach\"\nvalues = [0, 1.2]",
        ),
    );
    assert_eq!(code, Some(0));
    let points: Vec<u64> = mach["mach_warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["point"].as_u64().unwrap())
        .collect();
    assert_eq!(points, [2, 4, 6]);
    let mut bad = mach.clone();
    bad["mach_warnings"][0]["point"] = serde_json::json!(0);
    assert!(check_against(&bad, &s).is_some(), "point 0 refused");
    let (code, gone) = run("g.toml", &base.replace("sub.avl", "gone.avl"));
    assert_eq!(code, Some(1));
    assert_eq!(gone["status"], "error");
    assert_eq!(gone["points"], Value::Null);
    assert!(gone.get("uses").is_none());
    assert_eq!(gone["error"]["line"], 3); // sweep.toml's model line
    assert!(
        gone["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("model file gone.avl: ")
    );
    let mut bad = gone.clone();
    bad["error"]["line"] = serde_json::json!(0);
    assert!(check_against(&bad, &s).is_some(), "line 0 refused");
    let (code, parse) = run("p.toml", "[sweep]\nnope = 1\n");
    assert_eq!(code, Some(1));
    assert_eq!(parse["error"]["line"], 2);
    // T2437: the levels, only when the sweep has them and passes.
    let levels = "\nhq_category = \"C\"\nhq_class = \"IIC\"\n";
    assert_eq!(base.matches("[output]\n").count(), 1);
    let with = base.replace("[output]\n", &format!("[output]{levels}"));
    let (code, hq) = run("hq.toml", &with);
    assert_eq!(code, Some(0));
    let want = serde_json::json!({"category": "C", "class": "IIC"});
    assert_eq!(hq["levels"], want);
    for (bad, why) in [
        (
            serde_json::json!({"category": "D", "class": "IIC"}),
            "no category D",
        ),
        (
            serde_json::json!({"category": "C", "class": "II-C"}),
            "the file's class names",
        ),
        (serde_json::json!({"category": "C"}), "both keys"),
        (
            serde_json::json!({"category": "C", "class": "IIC", "x": 1}),
            "no other key",
        ),
        (Value::Null, "left out, not null"),
    ] {
        let mut v = hq.clone();
        v["levels"] = bad;
        assert!(check_against(&v, &s).is_some(), "{why}");
    }
    let mut same = hq.clone();
    same.as_object_mut().unwrap().remove("levels");
    same["file"] = serde_json::json!("sweep.toml");
    assert_eq!(same, ok);
    let (code, gone) = run("hqg.toml", &with.replace("sub.avl", "gone.avl"));
    assert_eq!(code, Some(1));
    assert!(gone.get("levels").is_none());
    // T2364: a refused sweep lists no dropped trim; base case 2 lists alpha.
    assert_eq!(parse["dropped_trims"], serde_json::json!([]));
    let (code, trim) = run("t.toml", &base.replace("case = 1", "case = 2"));
    assert_eq!(code, Some(0));
    assert_eq!(
        trim["dropped_trims"],
        serde_json::json!([{"path": "alpha", "message": "Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped."}])
    );
    let mut bad = trim.clone();
    bad["dropped_trims"][0]["extra"] = serde_json::json!(1);
    assert!(check_against(&bad, &s).is_some(), "an unknown key refused");
    let text = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["check", "t.toml"])
        .output()
        .unwrap();
    assert_eq!(text.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(text.stderr).unwrap(),
        "volar check: note: Run case 2 trims alpha; at each point the sweep sets alpha directly instead, so that trim is dropped.\n"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2250: docs/cli-json.md's `volar modes --json` section names the Python
/// `volar.modes`, which returns the same case objects.
#[test]
fn cli_json_modes_section_names_python() {
    let page = volar_testdata::doc_text("docs/cli-json.md");
    let start = page.find("## `volar modes --json").expect("modes section");
    let rest = &page[start + 3..];
    let section = &rest[..rest.find("\n## ").unwrap_or(rest.len())];
    let text = section.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        text.contains("Python module's `volar.modes(path, case)` returns the same case objects"),
        "{text}"
    );
}

/// T2604: `volar sweep FILE --sensitivities PATH,... --json` against its
/// schema: a direct base case, one that trims and a path that fails; its
/// numbers are the CSV's bit for bit.
#[test]
fn sweep_sensitivities_output() {
    let s = schema("sweep-sensitivities.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-sens-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/sweepfile");
    for f in ["sub.avl", "sub.dat", "sub.run", "sweep.toml"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    for f in ["plane.avl", "plane.run", "plane.mass"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    let sweep = |model: &str| {
        format!(
            "[sweep]\nmodel = \"{model}\"\ncase = 1\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n"
        )
    };
    std::fs::write(dir.join("plane.toml"), sweep("plane.avl")).unwrap();
    std::fs::write(
        dir.join("w.avl"),
        "Three sections\n0.0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nW\n2 1.0 4 0.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\nSECTION\n0 2 0 1 0\n",
    )
    .unwrap();
    // The first path's step moves its section onto the next one.
    std::fs::write(
        dir.join("w.toml"),
        sweep("w.avl")
            + "[output]\nsensitivities = [\"W.section2.yle\"]\nsensitivity_steps = [0.99]\n",
    )
    .unwrap();
    let volar = |args: &[&str]| {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["sweep"])
            .args(args)
            .output()
            .unwrap()
    };
    for (file, paths, code) in [
        ("sweep.toml", "Sref,Cref", 0),
        ("plane.toml", "STAB.angle", 0),
        ("w.toml", "W.section2.yle,Sref", 1),
    ] {
        let out = volar(&[file, "--sensitivities", paths, "--json"]);
        assert_eq!(out.status.code(), Some(code), "{file}");
        assert!(out.stderr.is_empty(), "{file}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None, "{file}");
        assert_mutations_fail(&v, &s, file);
        let item = &s["properties"]["paths"]["items"];
        assert_eq!(v["case"], 1);
        let csv = String::from_utf8(volar(&[file, "-q", "--sensitivities", paths]).stdout).unwrap();
        let mut lines = csv.lines();
        let header: Vec<&str> = lines.next().unwrap().split(',').collect();
        let columns: Vec<&str> = v["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        assert_eq!(header.len(), 4 + 2 * columns.len());
        let trims = columns.iter().filter(|c| c.starts_with("trim(")).count();
        assert_eq!(trims > 0, file == "plane.toml");
        let rows = v["paths"].as_array().unwrap();
        assert_eq!(rows.len(), paths.split(',').count());
        for (r, line) in rows.iter().zip(lines.by_ref()) {
            assert_mutations_fail(r, item, file);
            let cells: Vec<&str> = line.split(',').collect();
            let same = |j: &Value, cell: &str| {
                let x: f64 = cell.parse().unwrap();
                match j.as_f64() {
                    Some(y) => assert_eq!(x.to_bits(), y.to_bits(), "{cell}"),
                    None => assert!(x.is_nan() && j.is_null(), "{cell} {j}"),
                }
            };
            assert_eq!(r["path"], cells[0]);
            same(&r["value"], cells[1]);
            same(&r["step"], cells[2]);
            let failed = r["path"] == "W.section2.yle";
            assert_eq!(r["error"].is_string(), failed);
            if failed {
                let e = r["error"].as_str().unwrap();
                assert!(e.starts_with("geometry: surface 'W'"), "{e}");
                assert!(r["derivatives"].is_null() && r["bounds"].is_null());
                assert!(r["relative_error"].is_null());
                continue;
            }
            for (k, c) in columns.iter().enumerate() {
                assert_eq!(header[3 + 2 * k], format!("d({c})"));
                same(&r["derivatives"][c], cells[3 + 2 * k]);
                same(&r["bounds"][c], cells[4 + 2 * k]);
            }
            for key in ["derivatives", "bounds"] {
                assert_eq!(r[key].as_object().unwrap().len(), columns.len());
            }
            let e = r["relative_error"].as_f64().unwrap();
            assert!(e > 0.0 && e < 1e-3, "{e}");
        }
        assert_eq!(lines.next(), None);
    }
    // T3398: `doubled` in each path, its numbers the CSV's; a path that fails
    // at both counts.
    for (file, paths, code) in [
        ("sweep.toml", "Sref,Horizontal tail.angle", 0),
        ("w.toml", "W.section2.yle,Sref", 1),
    ] {
        let args = [file, "-q", "--sensitivities", paths, "--doubled"];
        let out = volar(&[&args[..], &["--json"]].concat());
        assert_eq!(out.status.code(), Some(code), "{file}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None, "{file}");
        assert_mutations_fail(&v, &s, file);
        let decides = &s["properties"]["mesh_decides"];
        assert_mutations_fail(&v["mesh_decides"], decides, file);
        let part = &s["properties"]["paths"]["items"]["properties"]["doubled"];
        let csv = String::from_utf8(volar(&args).stdout).unwrap();
        let rows = v["paths"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for (r, line) in rows.iter().zip(csv.lines().skip(1)) {
            let twice = &r["doubled"];
            assert_mutations_fail(twice, part, file);
            let cells: Vec<&str> = line.split(',').collect();
            if r["path"] == "W.section2.yle" {
                assert!(twice["error"].is_string() && twice["bounds"].is_null());
                assert!(twice["derivatives"].is_null() && twice["relative_error"].is_null());
                assert!(
                    cells[3..cells.len() - 1].iter().all(|c| c.is_empty()),
                    "{line}"
                );
                continue;
            }
            assert!(twice["error"].is_null() && twice["step"].as_f64().unwrap() > 0.0);
            for (k, c) in v["columns"].as_array().unwrap().iter().enumerate() {
                let c = c.as_str().unwrap();
                let at = 3 + 4 * k;
                for (j, cell) in [
                    (&r["derivatives"], cells[at]),
                    (&r["bounds"], cells[at + 1]),
                    (&twice["derivatives"], cells[at + 2]),
                    (&twice["bounds"], cells[at + 3]),
                ] {
                    let x: f64 = cell.parse().unwrap();
                    match j[c].as_f64() {
                        Some(y) => assert_eq!(x.to_bits(), y.to_bits(), "{c}"),
                        None => assert!(x.is_nan() && j[c].is_null(), "{c}"),
                    }
                }
            }
        }
    }
    // Refusals print on stderr, nothing on stdout.
    let out = volar(&["sweep.toml", "--sensitivities", "Lift", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Each picked row of `got` fits the schema `s` and is `table`'s, bit for
/// bit.
fn assert_csv_rows(
    got: &[Value],
    table: &volar_aero::sweep::SweepFileTable,
    s: &Value,
    file: &str,
) {
    for r in got {
        assert_mutations_fail(r, &s["properties"]["rows"]["items"], file);
        let row = &table.rows[usize::try_from(r["row"].as_u64().unwrap()).unwrap() - 1];
        let same = |j: &Value, names: &[String], values: &[f64]| {
            assert_eq!(j.as_object().unwrap().len(), names.len());
            for (n, x) in names.iter().zip(values) {
                match j[n].as_f64() {
                    Some(y) => assert_eq!(x.to_bits(), y.to_bits(), "{n}"),
                    None => assert!(x.is_nan() && j[n].is_null(), "{n}"),
                }
            }
        };
        same(&r["parameters"], &table.parameters, &row.values);
        same(&r["outputs"], &table.outputs, row.result.as_ref().unwrap());
    }
}

/// T2689: `volar sweep --summary CSV --first COLUMN=VALUE --json` against
/// its schema: the rows found are the CSV's bit for bit, and a parameter
/// value whose rows never reach the value has its range.
#[test]
fn sweep_first_output() {
    let s = schema("sweep-first.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-first-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let text = "a,CL,e,error\n1,0.5,NaN,\n2,,,singular\n1,0.25,-0.1,\n3,0.7,2,\n";
    std::fs::write(dir.join("f.csv"), text).unwrap();
    let table = volar_aero::sweep::read_sweep_file_csv(text).unwrap();
    let never = |at: Value, range: Value| json!({"at": at, "least": range, "greatest": range});
    for (args, value, per, rows, unreached) in [
        (
            &["--first=CL=0.3"][..],
            0.3,
            Value::Null,
            vec![3],
            json!([]),
        ),
        (
            &["--first", "e=-0.1"],
            -0.1,
            Value::Null,
            vec![3],
            json!([]),
        ),
        (
            &["--first=CL=0.3", "--per=a"],
            0.3,
            json!("a"),
            vec![3],
            json!([
                never(json!(2.0), Value::Null),
                never(json!(3.0), json!(0.7))
            ]),
        ),
        (
            &["--first=CL=0.7", "--per=a"],
            0.7,
            json!("a"),
            vec![4],
            json!([
                {"at": 1.0, "least": 0.25, "greatest": 0.5},
                never(json!(2.0), Value::Null),
            ]),
        ),
    ] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["sweep", "--summary", "f.csv", "--json"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(check_against(&v, &s), None, "{args:?}");
        assert_mutations_fail(&v, &s, "f.csv");
        for u in v["unreached"].as_array().unwrap() {
            assert_mutations_fail(u, &s["properties"]["unreached"]["items"], "f.csv");
        }
        assert_eq!(v["value"], value);
        assert_eq!(v["per"], per);
        assert_eq!(v["unreached"], unreached, "{args:?}");
        let got = v["rows"].as_array().unwrap();
        let numbers: Vec<u64> = got.iter().map(|r| r["row"].as_u64().unwrap()).collect();
        assert_eq!(numbers, rows, "{args:?}");
        assert_csv_rows(got, &table, &s, "f.csv");
    }
    // T2692: `--between` adds where the line from the row before meets the value.
    let text = "a,CL,error\n1,0.5,\n2,,singular\n5,1.5,\n6,inf,\n";
    std::fs::write(dir.join("g.csv"), text).unwrap();
    for (first, row, at, before) in [
        ("--first=CL=0.75", 3, json!(2.0), json!(1)),
        ("--first=CL=1.5", 3, json!(5.0), Value::Null),
        ("--first=CL=2", 4, Value::Null, json!(3)),
    ] {
        let run = |more: &[&str]| -> Value {
            let out = Command::cargo_bin("volar")
                .unwrap()
                .current_dir(&dir)
                .args(["sweep", "--summary", "g.csv", "--json", first])
                .args(more)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(0), "{first}");
            serde_json::from_slice(&out.stdout).unwrap()
        };
        let mut v = run(&["--between"]);
        assert_eq!(check_against(&v, &s), None, "{first}");
        let rows = &s["properties"]["rows"]["items"];
        let between = v["rows"][0]["between"].clone();
        assert_mutations_fail(&between, &rows["properties"]["between"], "g.csv");
        assert_eq!(
            between,
            json!({"parameter": "a", "at": at, "before": before})
        );
        assert_eq!(v["rows"][0]["row"], row);
        // Nothing else changes.
        v["rows"][0].as_object_mut().unwrap().remove("between");
        assert_eq!(v, run(&[]));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2601: `volar sweep --summary CSV --best COLUMN --json` against its
/// schema, its numbers the CSV's bit for bit; the page's example.
#[test]
fn sweep_best_output() {
    let s = schema("sweep-best.schema.json");
    let dir = std::env::temp_dir().join(format!("volar-json-best-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/sweepfile");
    for f in ["sub.avl", "sub.dat", "sub.run", "sweep.toml"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let volar = |args: &[&str]| {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .arg("sweep")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        out.stdout
    };
    volar(&["sweep.toml", "-o", "s.csv", "-q", "--no-summary"]);
    std::fs::write(
        dir.join("nan.csv"),
        "a,CL,e,error\n1,0.5,NaN,\n2,,,singular\n1,0.25,-0,\n",
    )
    .unwrap();
    for (file, args, rows) in [
        ("s.csv", &["--best=CL", "--greatest"][..], &[5][..]),
        ("s.csv", &["--best=Cn"], &[4]),
        ("nan.csv", &["--best=CL", "--greatest", "--per=a"], &[1]),
        ("nan.csv", &["--best=e"], &[3]),
    ] {
        let out = volar(&[&["--summary", file, "--json"], args].concat());
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(check_against(&v, &s), None, "{file}");
        assert_mutations_fail(&v, &s, file);
        assert_eq!(v["greatest"], args.contains(&"--greatest"));
        assert_eq!(v["per"], args.get(2).map_or(Value::Null, |_| "a".into()));
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        let table = volar_aero::sweep::read_sweep_file_csv(&text).unwrap();
        let got = v["rows"].as_array().unwrap();
        let numbers: Vec<u64> = got.iter().map(|r| r["row"].as_u64().unwrap()).collect();
        assert_eq!(numbers, rows, "{file} {args:?}");
        assert_csv_rows(got, &table, &s, file);
    }
    // T3283: `--between` adds the top of the parabola, or why there is none.
    std::fs::write(
        dir.join("turn.csv"),
        "a,x,CL,error\n1,0,2,\n1,4,2,\n1,1,-1,\n2,0,5,\n2,1,3,\n",
    )
    .unwrap();
    let args = ["--summary", "turn.csv", "--best=CL", "--per=a", "--json"];
    let plain: Value = serde_json::from_slice(&volar(&args)).unwrap();
    let mut v: Value =
        serde_json::from_slice(&volar(&[&args[..], &["--between"]].concat())).unwrap();
    assert_eq!(check_against(&v, &s), None);
    assert_mutations_fail(&v, &s, "turn.csv");
    let taken: Vec<Value> = (v["rows"].as_array_mut().unwrap().iter_mut())
        .map(|r| r.as_object_mut().unwrap().remove("between").unwrap())
        .collect();
    assert_eq!(v, plain);
    // CL = 2 - 4 x + x^2 there: -2 at x = 2.
    assert_eq!(
        taken,
        [
            json!({"parameter": "x", "at": 2.0, "value": -2.0, "beside": [1, 2], "why": null}),
            json!({"parameter": "x", "at": 1.0, "value": 3.0, "beside": null,
                "why": "`CL` is least in row 5, at an end of `x`: a wider range may have a lower value"}),
        ]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2793: `volar survey --json` has the CSV's numbers bit for bit, and the
/// state, the reference values and the title of `volar solve --json`.
fn survey_text(dir: &Path, args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// A number of the survey's JSON: a string where it isn't finite.
fn real(v: &Value) -> f64 {
    v.as_f64()
        .unwrap_or_else(|| v.as_str().unwrap().parse().unwrap())
}

/// The point's numbers in the CSV's order.
fn survey_row(p: &Value) -> Vec<f64> {
    let ends = ["point", "velocity"].map(|k| p[k].as_array().unwrap().clone());
    let rest = ["speed", "Mach", "alpha", "beta", "cp0"].map(|k| p[k].clone());
    ends.concat().iter().chain(&rest).map(real).collect()
}

#[test]
fn survey_outputs() {
    let s = schema("survey.schema.json");
    let mut points = 0;
    for (file, more) in [
        (
            "vanilla.avl",
            &["--case", "5", "--line=2,0,0.5:6,0,0.5:5"][..],
        ),
        (
            "supra.avl",
            &[
                "--alpha=3",
                "--beta=-4",
                "--mach=0.4",
                "--control=flap=5",
                "--line=-9,-60,2:60,60,9:9",
                "--grid=60,-60,-9:60,60,-9:60,60,20:60,-60,20:7:4",
            ],
        ),
    ] {
        let args = [&["survey", file, "-q"], more].concat();
        let text = survey_text(&runs_dir(), &[&args[..], &["--json"]].concat());
        assert!(text.ends_with("}\n") && text.lines().count() == 1);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(check_against(&v, &s).is_none(), "{file}");
        let csv = survey_text(&runs_dir(), &[&args[..], &["--csv"]].concat());
        let want: Vec<Vec<u64>> = csv
            .lines()
            .skip(1)
            .map(|l| l.split(',').map(|x| x.parse::<f64>().unwrap().to_bits()))
            .map(Iterator::collect)
            .collect();
        let got = v["points"].as_array().unwrap();
        let bits = |p: &Value| {
            survey_row(p)
                .iter()
                .map(|x| x.to_bits())
                .collect::<Vec<_>>()
        };
        assert_eq!(got.iter().map(bits).collect::<Vec<_>>(), want, "{file}");
        points += got.len();
        // The state, the reference values and the title are those of
        // `volar solve --json`.
        let state = more
            .iter()
            .filter(|a| !a.starts_with("--line") && !a.starts_with("--grid"));
        let state: Vec<&str> = state.copied().collect();
        let solve = survey_text(
            &runs_dir(),
            &[&["solve", file, "-q", "--json"], &state[..]].concat(),
        );
        let solve: Value = serde_json::from_str(&solve).unwrap();
        let case = &solve["cases"][0];
        for k in ["alpha", "beta", "Mach"] {
            assert_eq!(v["state"][k], case["state"][k], "{file} {k}");
        }
        for k in ["reference", "case", "title"] {
            assert_eq!(v[k], case[k], "{file} {k}");
        }
        for k in ["file", "run"] {
            assert_eq!(v[k], solve[k], "{file} {k}");
        }
        let designs = if file == "supra.avl" {
            json!({"twist": 0.0})
        } else {
            json!({})
        };
        assert_eq!(v["designs"], designs);
    }
    assert_eq!(points, 42);
}

/// T2793: without a run file, with a design variable, and into a file; and
/// what the schema refuses.
#[test]
fn survey_designs_and_files() {
    let s = schema("survey.schema.json");
    let dir = std::env::temp_dir().join(format!(
        "volar-json-survey-designs-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Windows checks text files out with CRLF line ends.
    let avl = std::fs::read_to_string(runs_dir().join("testcdcl-section.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let tip = "1.000   2.75   0.000   0.708    0.     0         0.0\n";
    assert_eq!(avl.matches(tip).count(), 1);
    std::fs::write(
        dir.join("twist.avl"),
        avl.replace(tip, &format!("{tip}DESIGN\ntwist 1.0\n")),
    )
    .unwrap();
    let args = [
        "survey",
        "twist.avl",
        "-q",
        "--line=0,0,3:1,0,3:2",
        "--json",
    ];
    let zero = volar(&dir, &args);
    assert_eq!(check_against(&zero, &s), None);
    assert_eq!(zero["designs"], json!({"twist": 0.0}));
    assert_eq!(zero["run"], Value::Null);
    let v = volar(&dir, &[&args[..], &["--design", "twist=2"]].concat());
    assert_eq!(check_against(&v, &s), None);
    assert_eq!(v["designs"], json!({"twist": 2.0}));
    assert_ne!(v["points"], zero["points"]);
    // Into a file: nothing on stdout.
    let text = survey_text(&dir, &[&args[..], &["-o", "s.json"]].concat());
    assert_eq!(text, "");
    let file = std::fs::read_to_string(dir.join("s.json")).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&file).unwrap(), zero);
    for (path, wrong) in [
        ("/points/0/speed", json!(null)),
        ("/points/0/point", json!([1.0, 2.0])),
        ("/points/1/extra", json!(1)),
        ("/points", json!([])),
        ("/state/alpha", json!("4")),
        ("/reference/xyz", json!([0.0, 0.0, 0.0, 0.0])),
        ("/case", json!(0)),
    ] {
        let mut m = v.clone();
        let (at, key) = path.rsplit_once('/').unwrap();
        m.pointer_mut(at).unwrap()[key] = wrong.clone();
        assert!(check_against(&m, &s).is_some(), "{path} {wrong}");
    }
    // One output at a time.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args([&args[..], &["--csv"]].concat())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2802: `volar pressures --json` has the CSV's numbers bit for bit, in
/// its order, and the state of `volar survey --json`; the missing
/// numbers of d81's fuselage are strings.
#[test]
fn pressures_outputs() {
    let s = schema("pressures.schema.json");
    let (mut elements, mut strings) = (0, 0);
    for (file, more) in [
        ("vanilla.avl", &["--case", "5"][..]),
        (
            "supra.avl",
            &["--alpha=3", "--mach=0.4", "--design=twist=1"],
        ),
        ("d81.avl", &["--alpha", "2"]),
    ] {
        let args = [&["pressures", file, "-q"], more].concat();
        let text = survey_text(&runs_dir(), &[&args[..], &["--json"]].concat());
        assert!(text.ends_with("}\n") && text.lines().count() == 1);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(check_against(&v, &s), None, "{file}");
        let csv = survey_text(&runs_dir(), &args);
        let rows = csv.lines().skip(1);
        let list = v["elements"].as_array().unwrap();
        assert_eq!(list.len(), rows.clone().count(), "{file}");
        for (e, row) in list.iter().zip(rows) {
            let f: Vec<&str> = row.split(',').collect();
            for (k, key) in ["surface", "strip", "vortex"].iter().enumerate() {
                assert_eq!(e[key].to_string(), f[k], "{file}: {row}");
            }
            let sides = ["lower", "upper"].map(|k| &e[k]);
            let points = sides.iter().flat_map(|s| s["point"].as_array().unwrap());
            let numbers = points.chain(sides.iter().map(|s| &s["cp"]));
            for (g, w) in numbers.zip(&f[3..]) {
                strings += usize::from(g.is_string());
                let w: f64 = w.parse().unwrap();
                let same = real(g).to_bits() == w.to_bits() || (real(g).is_nan() && w.is_nan());
                assert!(same, "{file}: {g} in {row}");
            }
        }
        elements += list.len();
        let line = ["--line=0,0,50:1,0,50:2", "--json"];
        let survey = [&["survey", file, "-q"], more, &line].concat();
        let survey: Value = serde_json::from_str(&survey_text(&runs_dir(), &survey)).unwrap();
        for k in [
            "file",
            "run",
            "case",
            "title",
            "designs",
            "state",
            "reference",
        ] {
            assert_eq!(v[k], survey[k], "{file} {k}");
        }
        let names = v["surfaces"].as_array().unwrap();
        let last = list.last().unwrap()["surface"].as_u64().unwrap();
        assert!(names.len() as u64 > last && names.iter().all(|n| n != ""));
    }
    // 64 elements without two pressures, 8 without two points.
    assert_eq!((elements, strings), (1936, 64 * 2 + 8 * 6));
    let args = ["pressures", "vanilla.avl", "--case", "5", "-q", "--json"];
    let v = volar(&runs_dir(), &args);
    let names = ["Wing", "Wing (YDUP)", "H-stab", "H-stab (YDUP)", "V-stab"];
    assert_eq!(v["surfaces"], json!(names));
    for (path, wrong) in [
        ("/elements/0/strip", json!(-1)),
        ("/elements/0/lower", json!(null)),
        ("/elements/1/upper/point", json!([1.0, 2.0])),
        ("/elements/1/cp", json!(1.0)),
        ("/surfaces/0", json!(0)),
    ] {
        let mut m = v.clone();
        let (at, key) = path.rsplit_once('/').unwrap();
        match m.pointer_mut(at).unwrap() {
            Value::Array(a) => a[key.parse::<usize>().unwrap()] = wrong.clone(),
            o => o[key] = wrong.clone(),
        }
        assert!(check_against(&m, &s).is_some(), "{path} {wrong}");
    }
    // The JSON is a format of its own.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args([&args[..], &["--format", "vtk"]].concat())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

/// T3121: models no sample has: surfaces without vortex elements (a tail
/// beside a wing, and alone), a body alone, a surface of one strip with one
/// vortex element, and a name in Latin-1. What every command answers with
/// `--json` fits its schema.
#[test]
fn odd_models_fit() {
    let data = workspace_root().join("tests/data");
    let dir = std::env::temp_dir().join(format!("volar-odd-schemas-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let copy = |from: &str, to: &str| {
        std::fs::copy(data.join(from), dir.join(to)).unwrap();
    };
    copy("empty-strips/tail-last.avl", "tail.avl");
    copy("empty-strips/all-empty.avl", "empty.avl");
    copy("avl-quirks/image-names/n08_latin1.avl", "latin.avl");
    copy("avl-quirks/empty-bodies/pod.dat", "pod.dat");
    let head = "T\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0.25 0.0 0.0\n";
    let pod = "BODY\nPod\n10 1.0\nBFILE\npod.dat\n";
    let one = "SURFACE\nPlate\n1 0.0 1 0.0\nSECTION\n0 0 0 1 0\nSECTION\n0 5 0 1 0\n";
    std::fs::write(dir.join("body.avl"), format!("{head}{pod}")).unwrap();
    std::fs::write(dir.join("one.avl"), format!("{head}{one}")).unwrap();
    let mass = "Lunit = 1.0 m\nMunit = 1.0 kg\nTunit = 1.0 s\ng = 9.81\nrho = 1.225\n\
                10 0.25 0 0 1 2 3\n";
    let run = " Run case  1:  a\n\n alpha  -> alpha = 4.0\n beta -> beta = 1.0\n pb/2V -> pb/2V = 0.0\n \
               qc/2V -> qc/2V = 0.0\n rb/2V -> rb/2V = 0.0\n elevator -> elevator = 1.0\n\n \
               velocity = 10.0 m/s\n density = 1.225 kg/m^3\n grav.acc. = 9.81 m/s^2\n \
               X_cg = 0.25\n mass = 10.0\n Ixx = 1.0\n Iyy = 2.0\n Izz = 3.0\n";
    let (mut bad, mut none) = (Vec::new(), Vec::new());
    for name in ["tail", "empty", "body", "one", "latin"] {
        std::fs::write(dir.join(format!("{name}.mass")), mass).unwrap();
        std::fs::write(dir.join(format!("{name}.run")), run).unwrap();
        let file = format!("{name}.avl");
        for (schema_name, args) in [
            ("solve", vec!["solve", "--elements", "--critical-mach"]),
            ("solve", vec!["trim", "--velocity", "10"]),
            ("derivs", vec!["derivs"]),
            ("derivs", vec!["derivs", "--body"]),
            ("derivs", vec!["derivs", "--mixed"]),
            ("hinge", vec!["hinge"]),
            ("shear", vec!["shear", "--torsion"]),
            ("loads", vec!["loads", "--resultant"]),
            ("loads", vec!["loads", "--per-strip"]),
            (
                "grid",
                vec!["grid", "--vary", "alpha=0:2:2", "--derivatives"],
            ),
            ("survey", vec!["survey", "--line=2,0,0.5:6,0,0.5:2"]),
            ("pressures", vec!["pressures"]),
            ("modes", vec!["modes", "--case", "1", "--conditions"]),
            ("locus", vec!["locus", "--speed", "8:12:3"]),
            ("response", vec!["response", "--gust", "w", "--step", "1"]),
        ] {
            let out = Command::cargo_bin("volar")
                .unwrap()
                .current_dir(&dir)
                .args(&args)
                .args([&file, "--json", "-q"])
                .output()
                .unwrap();
            if out.stdout.is_empty() {
                none.push(format!("{name} {}", args[0]));
                continue;
            }
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            if let Some(e) = check_against(&v, &schema(&format!("{schema_name}.schema.json"))) {
                bad.push(format!("{name} {args:?}: {e}"));
            }
        }
        let bytes = std::fs::read(dir.join(&file)).unwrap();
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let avl = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
        let mesh = volar_geom::mesh::Mesh::from_avl(&avl, &dir, latin1).unwrap();
        let v = serde_json::from_str(&volar_geom::json::to_json(&mesh)).unwrap();
        if let Some(e) = check_against(&v, &schema("geometry.schema.json")) {
            bad.push(format!("{name}: {e}"));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(bad, Vec::<String>::new());
    // A model that has no modes says so instead.
    assert_eq!(none, ["empty modes", "empty locus", "empty response"]);
}
