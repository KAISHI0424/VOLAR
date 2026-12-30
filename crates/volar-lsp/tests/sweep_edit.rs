//! T1615: `volar/sweepEdit`: each form change gives exactly the text a
//! hand edit would (comments, order and untouched lines byte for byte),
//! sent as the smallest single `TextEdit`; a result the parser refuses is
//! refused with its message; random edit sequences always parse to the
//! changed form.

use lsp_server::{Notification, Request, RequestId};
use lsp_types::notification::{DidOpenTextDocument, Notification as _};
use lsp_types::{DidOpenTextDocumentParams, TextDocumentItem, WorkspaceEdit};
use proptest::prelude::*;
use serde_json::json;
use volar_lsp::sweep::sweep_form;
use volar_lsp::sweep_edit::{Change, ValuesForm, apply, minimal_edit};
use volar_lsp::{SWEEP_LANGUAGE, Server};

const BASE: &str = r#"# Plane, alpha and chord (a comment that must stay)
[sweep]
model = "plane.avl"   # the model
case = 1

# first parameter
[[parameter]]
path = "alpha"
values = [0, 2, 4]

[[parameter]]
path = "WING.section2.chord"
start = 0.5
stop = 0.7
count = 3

[output]
columns = ["CL", "Cm"]
"#;

fn ch(v: serde_json::Value) -> Change {
    serde_json::from_value(v).unwrap()
}

/// `BASE` with `from` replaced by `to` (once).
fn hand(from: &str, to: &str) -> String {
    assert_eq!(BASE.matches(from).count(), 1, "{from}");
    BASE.replacen(from, to, 1)
}

#[test]
fn each_change_is_the_hand_edit() {
    let cases: Vec<(serde_json::Value, String)> = vec![
        (
            json!({"op": "set", "table": "sweep", "key": "model", "value": "b737.avl"}),
            hand("\"plane.avl\"   # the model", "\"b737.avl\"   # the model"),
        ),
        (
            json!({"op": "set", "table": "sweep", "key": "case", "value": 3}),
            hand("case = 1\n", "case = 3\n"),
        ),
        (
            json!({"op": "set", "table": "sweep", "key": "case", "value": null}),
            hand("case = 1\n", ""),
        ),
        (
            json!({"op": "set", "table": "sweep", "key": "fast", "value": true}),
            hand("case = 1\n", "case = 1\nfast = true\n"),
        ),
        (
            json!({"op": "set", "table": "output", "key": "columns", "value": ["CL", "CD"]}),
            hand("[\"CL\", \"Cm\"]", "[\"CL\", \"CD\"]"),
        ),
        (
            json!({"op": "set", "table": "output", "key": "csv", "value": "out.csv"}),
            format!("{BASE}csv = \"out.csv\"\n"),
        ),
        (
            json!({"op": "setParameterPath", "index": 0, "path": "beta"}),
            hand("path = \"alpha\"", "path = \"beta\""),
        ),
        (
            json!({"op": "setParameterValues", "index": 0,
                   "values": {"kind": "list", "values": [-2, 0.5, 4]}}),
            hand("values = [0, 2, 4]", "values = [-2, 0.5, 4]"),
        ),
        (
            json!({"op": "setParameterValues", "index": 1,
                   "values": {"kind": "list", "values": [0.5, 0.6]}}),
            hand(
                "start = 0.5\nstop = 0.7\ncount = 3\n",
                "values = [0.5, 0.6]\n",
            ),
        ),
        (
            json!({"op": "addParameter", "path": "Mach",
                   "values": {"kind": "step", "start": 0, "stop": 0.3, "step": 0.1}}),
            hand(
                "count = 3\n",
                "count = 3\n\n[[parameter]]\npath = \"Mach\"\nstart = 0\nstop = 0.3\nstep = 0.1\n",
            ),
        ),
        (
            json!({"op": "removeParameter", "index": 0}),
            hand(
                "# first parameter\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2, 4]\n\n",
                "",
            ),
        ),
        (
            json!({"op": "addDerived", "path": "Sref", "expr": "2 * alpha"}),
            format!("{BASE}\n[[derived]]\npath = \"Sref\"\nexpr = \"2 * alpha\"\n").replacen(
                "[[derived]]",
                "[[derived]]",
                1,
            ),
        ),
    ];
    for (c, want) in cases {
        let got = apply(BASE, &ch(c.clone())).unwrap_or_else(|e| panic!("{c}: {e}"));
        assert_eq!(got, want, "{c}");
        // The edit replaces only the changed span.
        let e = minimal_edit(BASE, &got).unwrap();
        assert!(e.new_text.len() <= got.len());
    }
}

#[test]
fn moving_a_parameter_keeps_its_text() {
    let got = apply(
        BASE,
        &ch(json!({"op": "moveParameter", "from": 1, "to": 0})),
    )
    .unwrap();
    let f = sweep_form(&got);
    assert_eq!(f["sweep"]["parameters"][0]["path"], "WING.section2.chord");
    assert_eq!(f["sweep"]["parameters"][1]["path"], "alpha");
    assert!(got.starts_with("# Plane, alpha and chord"));
    assert!(
        got.contains("# first parameter\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2, 4]\n")
    );
    assert!(got.contains(
        "[[parameter]]\npath = \"WING.section2.chord\"\nstart = 0.5\nstop = 0.7\ncount = 3\n"
    ));
    assert!(got.ends_with("[output]\ncolumns = [\"CL\", \"Cm\"]\n"));
    // And back again: the original text.
    let back = apply(
        &got,
        &ch(json!({"op": "moveParameter", "from": 1, "to": 0})),
    )
    .unwrap();
    assert_eq!(back, BASE);
}

#[test]
fn refused_changes_name_why() {
    let cases = [
        (
            json!({"op": "setParameterValues", "index": 0, "values": {"kind": "list", "values": []}}),
            volar_io::sweep::parse_sweep(&hand("values = [0, 2, 4]", "values = []"))
                .unwrap_err()
                .to_string(),
        ),
        (
            json!({"op": "removeParameter", "index": 5}),
            "no parameter 5".to_string(),
        ),
        (
            json!({"op": "set", "table": "units", "key": "x", "value": 1}),
            "no table `units` in a sweep file".to_string(),
        ),
        (
            json!({"op": "set", "table": "sweep", "key": "model", "value": {"a": 1}}),
            "a value must be a string, number, boolean or array".to_string(),
        ),
        (
            json!({"op": "set", "table": "sweep", "key": "bogus", "value": 1}),
            volar_io::sweep::parse_sweep(&hand("case = 1\n", "case = 1\nbogus = 1\n"))
                .unwrap_err()
                .to_string(),
        ),
    ];
    for (c, want) in cases {
        assert_eq!(apply(BASE, &ch(c.clone())).unwrap_err(), want, "{c}");
    }
    assert_eq!(
        apply(
            "not = = toml",
            &ch(json!({"op": "removeParameter", "index": 0}))
        )
        .unwrap_err(),
        "the file is not valid TOML; fix it in the text first"
    );
}

#[test]
fn the_edit_is_the_smallest_span_in_utf16() {
    let old = "a = \"\u{e9}\u{1f600}x\"\nb = 1\n";
    let new = "a = \"\u{e9}\u{1f600}y\"\nb = 1\n";
    let e = minimal_edit(old, new).unwrap();
    // e-acute is 1 UTF-16 unit, the emoji 2.
    assert_eq!(e.range.start, lsp_types::Position::new(0, 8));
    assert_eq!(e.range.end, lsp_types::Position::new(0, 9));
    assert_eq!(e.new_text, "y");
    assert_eq!(minimal_edit(old, old), None);
    let e = minimal_edit("x\n", "x\ny\n").unwrap();
    assert_eq!(e.range.start, lsp_types::Position::new(1, 0));
    assert_eq!(e.new_text, "y\n");
}

#[test]
fn the_request_answers_a_workspace_edit() {
    let uri = "file:///tmp/e.sweep.toml";
    let mut s = Server::new();
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.parse().unwrap(),
                language_id: SWEEP_LANGUAGE.into(),
                version: 1,
                text: BASE.into(),
            },
        },
    ));
    let ask = |s: &mut Server, change: serde_json::Value| {
        s.handle_request(Request::new(
            RequestId::from(1),
            volar_lsp::sweep_edit::METHOD.to_string(),
            json!({"textDocument": {"uri": uri}, "change": change}),
        ))
        .response_result
    };
    let r = ask(
        &mut s,
        json!({"op": "set", "table": "sweep", "key": "case", "value": 2}),
    )
    .unwrap();
    let w: WorkspaceEdit = serde_json::from_value(r).unwrap();
    let edits = &w.changes.unwrap()[&uri.parse().unwrap()];
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].range.start, lsp_types::Position::new(3, 7));
    assert_eq!(edits[0].range.end, lsp_types::Position::new(3, 8));
    assert_eq!(edits[0].new_text, "2");
    // No change: no edits.
    let r = ask(
        &mut s,
        json!({"op": "set", "table": "sweep", "key": "case", "value": 1}),
    )
    .unwrap();
    let w: WorkspaceEdit = serde_json::from_value(r).unwrap();
    assert!(w.changes.unwrap()[&uri.parse().unwrap()].is_empty());
    let e = ask(&mut s, json!({"op": "removeParameter", "index": 9})).unwrap_err();
    assert_eq!(e.message, "no parameter 9");
    let e = ask(&mut s, json!({"op": "explode"})).unwrap_err();
    assert_eq!(e.message, "bad volar/sweepEdit parameters");
}

fn values() -> impl Strategy<Value = ValuesForm> {
    prop_oneof![
        prop::collection::vec(-50i32..50, 1..5).prop_map(|v| ValuesForm::List {
            values: v.into_iter().map(|x| f64::from(x) / 4.0).collect()
        }),
        (-20i32..0, 1i32..20, 2i64..6).prop_map(|(a, b, n)| ValuesForm::Count {
            start: f64::from(a),
            stop: f64::from(b),
            count: n
        }),
        (-20i32..0, 1i32..20, 1i32..4).prop_map(|(a, b, k)| ValuesForm::Step {
            start: f64::from(a),
            stop: f64::from(b),
            step: f64::from(k)
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]
    #[test]
    fn random_edits_parse_to_the_changed_form(
        ops in prop::collection::vec((0u8..4, 0usize..4, values(), 0usize..3), 1..8)
    ) {
        let mut text = BASE.to_string();
        for (step, (op, k, v, to)) in ops.into_iter().enumerate() {
            let n = sweep_form(&text)["sweep"]["parameters"].as_array().unwrap().len();
            let change = match op {
                // A path no parameter has yet.
                0 => Change::AddParameter { path: format!("P{step}"), values: v.clone() },
                1 if n > 1 => Change::RemoveParameter { index: k % n },
                2 => Change::SetParameterValues { index: k % n, values: v.clone() },
                _ => Change::MoveParameter { from: k % n, to: to % n },
            };
            let before = sweep_form(&text)["sweep"]["parameters"].clone();
            let new = apply(&text, &change).unwrap_or_else(|e| panic!("{change:?}: {e}\n{text}"));
            let after = sweep_form(&new);
            prop_assert!(after["error"].is_null());
            let ps = after["sweep"]["parameters"].as_array().unwrap();
            let strip = |p: &serde_json::Value| (p["path"].clone(), p["values"].clone());
            let mut want: Vec<_> = before.as_array().unwrap().iter().map(strip).collect();
            match &change {
                Change::AddParameter { path, values } => {
                    want.push((json!(path), serde_json::to_value(form(values)).unwrap()));
                }
                Change::RemoveParameter { index } => {
                    want.remove(*index);
                }
                Change::SetParameterValues { index, values } => {
                    want[*index].1 = serde_json::to_value(form(values)).unwrap();
                }
                Change::MoveParameter { from, to } => {
                    let p = want.remove(*from);
                    want.insert(*to, p);
                }
                _ => unreachable!(),
            }
            let got: Vec<_> = ps.iter().map(strip).collect();
            prop_assert_eq!(got, want);
            // The comments and the other tables stay.
            prop_assert!(new.starts_with("# Plane, alpha and chord (a comment that must stay)\n[sweep]\nmodel = \"plane.avl\"   # the model\ncase = 1\n"));
            prop_assert!(new.contains("[output]\ncolumns = [\"CL\", \"Cm\"]\n"));
            text = new;
        }
    }
}

/// The form's `values` object of `v`.
fn form(v: &ValuesForm) -> serde_json::Value {
    match v {
        ValuesForm::List { values } => json!({"kind": "list", "values": values}),
        ValuesForm::Count { start, stop, count } => {
            json!({"kind": "count", "start": start, "stop": stop, "count": count})
        }
        ValuesForm::Step { start, stop, step } => {
            json!({"kind": "step", "start": start, "stop": stop, "step": step})
        }
        ValuesForm::Bounds { start, stop } => {
            json!({"kind": "bounds", "start": start, "stop": stop})
        }
    }
}

/// T1801: pasted `[[parameter]]` tables replace the parameters where the
/// first stood (its comment kept), the sampling becomes zip (an lhs
/// sweep's samples and seed go); no parameters is refused.
#[test]
fn pasted_parameters_replace_the_parameters() {
    let paste = ch(json!({"op": "replaceParameters", "parameters": [
        {"path": "alpha", "values": {"kind": "list", "values": [1, -2.5]}},
        {"path": "WING.section2.chord", "values": {"kind": "list", "values": [0.55, 0.6]}},
    ]}));
    let got = apply(BASE, &paste).unwrap();
    let want = hand(
        "case = 1\n",
        "case = 1\nsampling = \"zip\"\n",
    )
    .replacen(
        "path = \"alpha\"\nvalues = [0, 2, 4]\n\n[[parameter]]\npath = \"WING.section2.chord\"\nstart = 0.5\nstop = 0.7\ncount = 3\n",
        "path = \"alpha\"\nvalues = [1, -2.5]\n\n[[parameter]]\npath = \"WING.section2.chord\"\nvalues = [0.55, 0.6]\n",
        1,
    );
    assert_eq!(got, want);
    let f = sweep_form(&got);
    assert_eq!(f["sweep"]["sampling"], json!({"kind": "zip"}), "{f}");
    // An lhs sweep: samples and seed go.
    let lhs = BASE.replacen(
        "case = 1\n",
        "case = 1\nsampling = \"lhs\"\nsamples = 5\nseed = 7\n",
        1,
    );
    let lhs = lhs
        .replacen("values = [0, 2, 4]", "start = 0\nstop = 4", 1)
        .replacen("count = 3\n", "", 1);
    let got = apply(&lhs, &paste).unwrap();
    assert!(
        got.contains("case = 1\nsampling = \"zip\"\n\n# first parameter\n"),
        "{got}"
    );
    assert!(!got.contains("samples") && !got.contains("seed"), "{got}");
    // No parameters, or one the parser refuses.
    let none = ch(json!({"op": "replaceParameters", "parameters": []}));
    assert_eq!(apply(BASE, &none), Err("no parameters to paste".into()));
    let uneven = ch(json!({"op": "replaceParameters", "parameters": [
        {"path": "alpha", "values": {"kind": "list", "values": [1, 2]}},
        {"path": "beta", "values": {"kind": "list", "values": [1]}},
    ]}));
    assert!(apply(BASE, &uneven).is_err());
    // A file without parameters gets them at the end.
    let bare = "[sweep]\nmodel = \"plane.avl\"\n";
    let one = ch(json!({"op": "replaceParameters", "parameters": [
        {"path": "alpha", "values": {"kind": "list", "values": [1, 2]}},
    ]}));
    {
        let got = apply(bare, &one).unwrap();
        assert_eq!(
            got,
            "[sweep]\nmodel = \"plane.avl\"\nsampling = \"zip\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [1, 2]\n"
        );
    }
}

/// T1913: `setLevels` writes `hq_category` and `hq_class` together at the
/// end of `[output]` (a hand edit), changes them in place, and removes
/// both with null; the parser reads them back. One key alone, which the
/// parser refuses, can't be written this way.
#[test]
fn set_levels_writes_both_keys() {
    let set = |text: &str, levels: serde_json::Value| {
        apply(text, &ch(json!({"op": "setLevels", "levels": levels}))).unwrap()
    };
    let with = set(BASE, json!(["A", "IIL"]));
    assert_eq!(
        with,
        hand(
            "columns = [\"CL\", \"Cm\"]\n",
            "columns = [\"CL\", \"Cm\"]\nhq_category = \"A\"\nhq_class = \"IIL\"\n"
        )
    );
    assert_eq!(
        volar_io::sweep::parse_sweep(&with).unwrap().hq,
        Some(("A".to_string(), "IIL".to_string()))
    );
    let changed = set(&with, json!(["C", "IV"]));
    assert_eq!(
        changed,
        with.replace("\"A\"", "\"C\"").replace("\"IIL\"", "\"IV\"")
    );
    assert_eq!(set(&with, serde_json::Value::Null), BASE);
    assert_eq!(set(BASE, serde_json::Value::Null), BASE);
    // Without [output], the table is added.
    let bare = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    assert_eq!(
        set(bare, json!(["B", "I"])),
        format!("{bare}\n[output]\nhq_category = \"B\"\nhq_class = \"I\"\n")
    );
    // A name the parser refuses is refused with its message.
    assert_eq!(
        apply(
            BASE,
            &ch(json!({"op": "setLevels", "levels": ["D", "IIL"]}))
        )
        .unwrap_err(),
        volar_io::sweep::parse_sweep(&with.replace("\"A\"", "\"D\""))
            .unwrap_err()
            .to_string()
    );
    // The form answer names them.
    assert_eq!(
        sweep_form(&with)["sweep"]["hq"],
        json!({"category": "A", "class": "IIL"})
    );
    assert_eq!(sweep_form(BASE)["sweep"]["hq"], serde_json::Value::Null);
}

/// T2608: changing the sensitivities keeps each path's own step, gives a new
/// path the default one, and drops both step keys with the last path; the
/// steps and the tolerance are plain `set` edits, refused as the parser
/// refuses them.
#[test]
fn sensitivity_steps_follow_their_paths() {
    let file = |output: &str| {
        format!(
            "[sweep]\nmodel = \"m.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [1]\n\n\
             [output]\n{output}csv = \"o.csv\"\n"
        )
    };
    let set = |key: &str, value: serde_json::Value| {
        ch(json!({"op": "set", "table": "output", "key": key, "value": value}))
    };
    let text = file(
        "sensitivities = [\"Sref\", \"Cref\"]\nsensitivity_steps = [0.5, 2] # mine\nsensitivity_tol = 1e-5\n",
    );
    for (paths, want) in [
        // Removed, reordered, added, the same.
        (json!(["Cref"]), Some("[2]")),
        (json!(["Cref", "Sref"]), Some("[2, 0.5]")),
        (json!(["Sref", "Bref", "Cref"]), Some("[0.5, 0.0001, 2]")),
        (json!(["Sref", "Cref"]), Some("[0.5, 2]")),
        (json!(null), None),
    ] {
        let got = apply(&text, &set("sensitivities", paths.clone())).unwrap();
        let hand = match want {
            Some(steps) => {
                let list: Vec<&str> = paths
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p.as_str().unwrap())
                    .collect();
                file(&format!(
                    "sensitivities = {list:?}\nsensitivity_steps = {steps} # mine\nsensitivity_tol = 1e-5\n"
                ))
            }
            None => file(""),
        };
        assert_eq!(got, hand, "{paths}");
    }
    // Without steps nothing else changes, and the tolerance stays.
    let tol = file("sensitivities = [\"Sref\"]\nsensitivity_tol = 1e-5\n");
    assert_eq!(
        apply(&tol, &set("sensitivities", json!(["Sref", "Bref"]))).unwrap(),
        file("sensitivities = [\"Sref\", \"Bref\"]\nsensitivity_tol = 1e-5\n")
    );
    // The two keys themselves.
    let steps = apply(&text, &set("sensitivity_steps", json!([0.25, 1e-7]))).unwrap();
    let c = volar_io::sweep::parse_sweep(&steps)
        .unwrap()
        .sensitivity_control;
    assert_eq!((c.steps, c.tol), (vec![0.25, 1e-7], Some(1e-5)));
    let none = apply(&text, &set("sensitivity_steps", json!(null))).unwrap();
    assert_eq!(
        none,
        file("sensitivities = [\"Sref\", \"Cref\"]\nsensitivity_tol = 1e-5\n")
    );
    for (key, value, want) in [
        (
            "sensitivity_steps",
            json!([0.25]),
            "line 10: `sensitivity_steps` has 1 step for 2 sensitivity paths",
        ),
        (
            "sensitivity_steps",
            json!([0.25, 0]),
            "line 10: `sensitivity_steps` must be positive, not 0",
        ),
        (
            "sensitivity_tol",
            json!(-1),
            "line 11: `sensitivity_tol` must be positive, not -1",
        ),
    ] {
        assert_eq!(apply(&text, &set(key, value)).unwrap_err(), want);
    }
    assert_eq!(
        apply(&file(""), &set("sensitivity_tol", json!(1e-5))).unwrap_err(),
        "line 10: `sensitivity_tol` needs `sensitivities`"
    );
}

/// T2687: the form's technology factor sets, changes and removes `[output]`
/// `kappa`, every other byte kept, and a refused value changes nothing.
#[test]
fn the_technology_factor_is_an_output_key() {
    let head = "# drag rise\n[sweep]\nmodel = \"a.avl\"\n\n[[parameter]]\npath = \"Mach\" # cruise\n\
                values = [0.7]\n\n[output]\ncolumns = [\"past_mcr\"] # strips\n";
    let set = |value| Change::Set {
        table: "output".into(),
        key: "kappa".into(),
        value,
    };
    let with = apply(head, &set(json!(0.95))).unwrap();
    assert_eq!(with, format!("{head}kappa = 0.95\n"));
    let noted = format!("{head}kappa = 0.95 # supercritical\n");
    assert_eq!(
        apply(&noted, &set(json!(0.9))).unwrap(),
        format!("{head}kappa = 0.9 # supercritical\n")
    );
    assert_eq!(apply(&with, &set(json!(null))).unwrap(), head);
    assert_eq!(
        apply(head, &set(json!(-1))).unwrap_err(),
        "line 11: `kappa` must be positive, not -1"
    );
    assert_eq!(
        apply(head, &set(json!("x"))).unwrap_err(),
        "line 11: `kappa` must be a finite number"
    );
}

/// T2994: `setPolars` writes exactly the asked section polars and options,
/// from every state to every other, each other line byte for byte; without
/// a file the options go too.
#[test]
fn set_polars_writes_the_file_and_its_options() {
    type Asked<'a> = (Option<&'a str>, Option<bool>, Option<f64>, Option<bool>);
    let set = |(f, k, w, e): Asked<'_>| {
        ch(json!({
            "op": "setPolars", "file": f, "karman_tsien": k, "wave_drag": w, "extend_polars": e
        }))
    };
    let mut all = Vec::new();
    for f in [None, Some("w.polars"), Some("p/x y.polars")] {
        for k in [None, Some(true), Some(false)] {
            for w in [None, Some(0.87), Some(1.0)] {
                // T3674
                for e in [None, Some(true)] {
                    all.push((f, k, w, e));
                }
            }
        }
    }
    let base = "# drag rise\n[sweep]\nmodel = \"a.avl\"  # the model\nfast = false\n\n\
                [[parameter]]\npath = \"Mach\"\nvalues = [0.5, 0.70]\n";
    let ours = |l: &str| {
        let keys = [
            "polars = ",
            "karman_tsien = ",
            "wave_drag = ",
            "extend_polars = ",
        ];
        keys.iter().any(|k| l.starts_with(k))
    };
    for from in &all {
        let start = apply(base, &set(*from)).unwrap();
        for to in &all {
            let text = apply(&start, &set(*to)).unwrap();
            let read = volar_io::sweep::parse_sweep(&text).unwrap().polars;
            let got = read.map(|p| (p.file, p.karman_tsien, p.wave_drag, p.extend));
            let want =
                to.0.map(|f| (f.to_string(), to.1 == Some(true), to.2, to.3.is_some()));
            assert_eq!(got, want, "{text}");
            let rest: String = text.split_inclusive('\n').filter(|l| !ours(l)).collect();
            assert_eq!(rest, base, "{from:?} to {to:?}");
        }
    }
    let noted = base.replace(
        "fast = false\n",
        "polars  =  \"w.polars\"   # the wing\nwave_drag = 0.87 # Korn\n",
    );
    assert_eq!(
        apply(&noted, &set((Some("w.polars"), None, Some(0.95), None))).unwrap(),
        noted.replace("0.87 # Korn", "0.95 # Korn")
    );
    // The parser's refusals, and a key that is no part of the change.
    assert_eq!(
        apply(base, &set((Some("w.polars"), None, Some(-1.0), None))).unwrap_err(),
        "line 6: `wave_drag` must be positive, not -1"
    );
    let kappa = format!("{base}\n[output]\nkappa = 0.9\n");
    let e = apply(&kappa, &set((Some("w.polars"), None, Some(0.87), None))).unwrap_err();
    assert!(e.ends_with("`kappa` can't go with `wave_drag`, whose factor `past_mcr` takes"));
    assert!(serde_json::from_value::<Change>(json!({"op": "setPolars", "kappa": 1})).is_err());
}

/// T2597: `setModeSystem` writes exactly the asked options of the mode
/// columns' system. Every combination, from every combination, parses to
/// the asked options and leaves each other line byte for byte; `lag`
/// without `rate_terms = true` is refused in the parser's words.
#[test]
fn set_mode_system_writes_exactly_the_asked_options() {
    let bools = [None, Some(true), Some(false)];
    let lags = [None, Some("x"), Some("along")];
    let mut all = Vec::new();
    for a in bools {
        for r in bools {
            for l in lags {
                all.push((a, r, l));
            }
        }
    }
    let set = |(a, r, l): (Option<bool>, Option<bool>, Option<&str>)| {
        ch(json!({"op": "setModeSystem", "approximate": a, "rate_terms": r, "lag": l}))
    };
    let mode_line = |l: &str| {
        ["approximate", "rate_terms", "lag"]
            .iter()
            .any(|k| l.starts_with(&format!("{k} = ")))
    };
    let base = "# modes\n[sweep]\nmodel = \"a.avl\"  # the model\n\n[[parameter]]\npath = \"alpha\"\n\
                values = [0, 1.50]\n\n[output]\ncolumns = [\"cap\"] # strips\ncsv = \"o.csv\"\n";
    let (mut written, mut refused) = (0, 0);
    for from in &all {
        let Ok(start) = apply(base, &set(*from)) else {
            continue;
        };
        for to in &all {
            let got = apply(&start, &set(*to));
            if to.2.is_some() && to.1 != Some(true) {
                let line = 1
                    + base.lines().count()
                    + usize::from(to.0.is_some())
                    + usize::from(to.1.is_some());
                let e = got.unwrap_err();
                assert!(e.ends_with(": `lag` needs `rate_terms = true`"), "{e}");
                // From the plain file the keys come in the parser's order.
                if *from == (None, None, None) {
                    assert_eq!(e, format!("line {line}: `lag` needs `rate_terms = true`"));
                }
                refused += 1;
                continue;
            }
            let text = got.unwrap_or_else(|e| panic!("{from:?} to {to:?}: {e}"));
            let read = volar_io::sweep::parse_sweep(&text).unwrap().mode_system;
            assert_eq!(
                (read.approximate, read.rate_terms, read.lag.as_deref()),
                *to,
                "{text}"
            );
            let rest: String = text
                .split_inclusive('\n')
                .filter(|l| !mode_line(l))
                .collect();
            assert_eq!(rest, base, "{from:?} to {to:?}");
            written += 1;
        }
    }
    // 27 combinations, 12 of them with a lag but no rate_terms = true.
    assert_eq!((written, refused), (15 * 15, 15 * 12));

    // T2764: the lag pairs, in the same way; not with a lag.
    let pairs = |r: Option<bool>, l: Option<&str>, p: &[&str]| {
        ch(
            json!({"op": "setModeSystem", "approximate": null, "rate_terms": r, "lag": l, "lag_pairs": p}),
        )
    };
    let two = apply(
        base,
        &pairs(Some(true), None, &["Wing:Stab", "Main wing:Fin"]),
    )
    .unwrap();
    assert_eq!(
        two,
        format!("{base}rate_terms = true\nlag_pairs = [\"Wing:Stab\", \"Main wing:Fin\"]\n")
    );
    assert_eq!(
        apply(&two, &pairs(Some(true), None, &["Wing:Fin"])).unwrap(),
        format!("{base}rate_terms = true\nlag_pairs = [\"Wing:Fin\"]\n")
    );
    // Empty or missing removes them.
    let rates = format!("{base}rate_terms = true\n");
    assert_eq!(apply(&two, &pairs(Some(true), None, &[])).unwrap(), rates);
    assert_eq!(apply(&two, &set((None, Some(true), None))).unwrap(), rates);
    for (change, why) in [
        (
            pairs(None, None, &["a:b"]),
            "`lag_pairs` needs `rate_terms = true`",
        ),
        (
            pairs(Some(true), Some("x"), &["a:b"]),
            "give `lag` or `lag_pairs`, not both",
        ),
        (
            pairs(Some(true), None, &["ab"]),
            "a lag pair is \"UPSTREAM:DOWNSTREAM\" surface names, not `ab`",
        ),
    ] {
        let e = apply(base, &change).unwrap_err();
        assert!(e.ends_with(&format!(": {why}")), "{e}");
    }

    // In place, with their spacing and comments; the last option goes
    // with its line only, and a missing key is a null.
    let noted = format!("{base}rate_terms  =  true   # with lag\nlag = \"x\" # tail\n");
    let along = apply(&noted, &set((None, Some(true), Some("along")))).unwrap();
    assert_eq!(along, noted.replace("\"x\" # tail", "\"along\" # tail"));
    let only = ch(json!({"op": "setModeSystem", "rate_terms": true}));
    assert_eq!(
        apply(&along, &only).unwrap(),
        format!("{base}rate_terms  =  true   # with lag\n")
    );
    assert_eq!(
        apply(&along, &ch(json!({"op": "setModeSystem"}))).unwrap(),
        base
    );

    // Without [output]: added for an option, left out for none.
    let bare = "[sweep]\nmodel = \"a.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n";
    assert_eq!(apply(bare, &set((None, None, None))).unwrap(), bare);
    assert_eq!(
        apply(bare, &set((Some(true), None, None))).unwrap(),
        format!("{bare}\n[output]\napproximate = true\n")
    );
    // An unknown lag is the parser's refusal; an unknown key is no change.
    assert_eq!(
        apply(base, &set((None, Some(true), Some("y")))).unwrap_err(),
        "line 13: `lag` must be \"x\" or \"along\", not `y`"
    );
    assert!(
        serde_json::from_value::<Change>(json!({"op": "setModeSystem", "order": "x"})).is_err()
    );
}
