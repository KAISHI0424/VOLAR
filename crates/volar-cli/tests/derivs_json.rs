//! T735: `volar derivs --json FILE.avl` prints the derivatives of each run
//! case asked for (AVL's ST; SB with `--body`; SM with `--mixed`) as one
//! JSON object keyed by AVL's names (schema
//! `docs/schema/derivs.schema.json`, checked in json_schema.rs).
//!
//! - The five direct sample cases (circle, square, test, ttest, testdes's
//!   default case): every number reads back bit for bit to what
//!   `volar_aero` computes in this process for the same fresh solve.
//! - vanilla (`--case all`, trimmed by VOLAR), bd's case 1 and the direct
//!   cases: each case's numbers, put back into volar-aero's structs and
//!   through its text writers, give the end of `volar derivs --case N`'s
//!   text byte for byte, for all three listings.
//! - A run case that doesn't exist: the text's message, no JSON, exit 1.

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;
use serde_json::Value;
use volar_aero::tpforc::FarFieldValues;
use volar_aero::{
    AxisOptions, BodyAxisDeriv, BodyAxisDerivatives, ForceDerivatives, MomentDerivatives,
    StabilityDeriv, StabilitySummary, VariableColumn, VariableDerivative, body_axis_derivatives,
    body_axis_derivatives_text, body_moment_derivatives, body_moment_derivatives_text,
    force_derivatives, moment_derivatives, operating_point, references, solve,
    stability_derivatives_text, stability_rates, stability_summary, variable_derivatives, vinfab,
};
use volar_geom::mesh::Mesh;
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        _ => panic!("not a number: {v}"),
    }
}

/// The three listings: the flag and the JSON's `listing`.
const KINDS: [(&str, &str); 3] = [("", "ST"), ("--body", "SB"), ("--mixed", "SM")];

/// `volar derivs --json` with `args`, its exit code 0 and nothing on
/// stderr.
fn derivs_json(dir: &Path, args: &[&str]) -> Value {
    let mut all = vec!["derivs", "--json"];
    all.extend(args.iter().filter(|a| !a.is_empty()));
    let out = volar(dir, &all);
    assert_eq!(out.status.code(), Some(0), "{all:?}: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "", "{all:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn stability(d: &Value, q: &str) -> StabilityDeriv {
    let g = |v: &str| num(&d[format!("{q}{v}")]);
    StabilityDeriv {
        alpha: g("a"),
        beta: g("b"),
        p: g("p"),
        q: g("q"),
        r: g("r"),
    }
}

fn body(c: &Value) -> BodyAxisDeriv {
    BodyAxisDeriv {
        cx: num(&c["CX"]),
        cy: num(&c["CY"]),
        cz: num(&c["CZ"]),
        cl: num(&c["Cl"]),
        cm: num(&c["Cm"]),
        cn: num(&c["Cn"]),
    }
}

fn body_var(d: &Value, var: &str) -> BodyAxisDeriv {
    let g = |q: &str| num(&d[format!("{q}{var}")]);
    BodyAxisDeriv {
        cx: g("CX"),
        cy: g("CY"),
        cz: g("CZ"),
        cl: g("Cl"),
        cm: g("Cm"),
        cn: g("Cn"),
    }
}

fn optional(v: &Value) -> Option<f64> {
    (!v.is_null()).then(|| num(v))
}

/// One case's JSON through volar-aero's text writer.
fn listing(c: &Value) -> String {
    let d = &c["derivatives"];
    let names = |key: &str| -> Vec<String> {
        c[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["name"].as_str().unwrap().to_string())
            .collect()
    };
    let (cn, dn) = (names("controls"), names("designs"));
    let cn: Vec<&str> = cn.iter().map(String::as_str).collect();
    let dn: Vec<&str> = dn.iter().map(String::as_str).collect();
    if c["listing"] == "SB" {
        let m = BodyAxisDerivatives {
            velocity: ["u", "v", "w"].map(|v| body_var(d, v)),
            rate: ["p", "q", "r"].map(|v| body_var(d, v)),
            controls: c["controls"].as_array().unwrap().iter().map(body).collect(),
            designs: c["designs"].as_array().unwrap().iter().map(body).collect(),
        };
        return body_axis_derivatives_text(&m, &cn, &dn);
    }
    let force = ForceDerivatives {
        cl: stability(d, "CL"),
        cy: stability(d, "CY"),
        cd: stability(d, "CD"),
    };
    let moment = MomentDerivatives {
        cl: stability(d, "Cl"),
        cm: stability(d, "Cm"),
        cn: stability(d, "Cn"),
    };
    let columns = |key: &str, names: &[&'static str]| -> Vec<VariableColumn<'static>> {
        c[key]
            .as_array()
            .unwrap()
            .iter()
            .zip(names)
            .map(|(v, n)| VariableColumn {
                name: n,
                derivs: VariableDerivative {
                    cl: num(&v["CL"]),
                    cy: num(&v["CY"]),
                    cd: num(&v["CD"]),
                    roll: num(&v["Cl"]),
                    pitch: num(&v["Cm"]),
                    yaw: num(&v["Cn"]),
                },
                far_field: FarFieldValues {
                    cl: 0.0,
                    cy: 0.0,
                    cd: num(&v["CDff"]),
                    spanef: num(&v["e"]),
                },
            })
            .collect()
    };
    let leak = |v: Vec<&str>| -> Vec<&'static str> {
        v.into_iter()
            .map(|s| &*Box::leak(s.to_string().into_boxed_str()))
            .collect()
    };
    let summary = StabilitySummary {
        neutral_point: optional(&c["neutral_point"]),
        spiral: optional(&c["spiral"]),
    };
    let write = if c["listing"] == "SM" {
        body_moment_derivatives_text
    } else {
        stability_derivatives_text
    };
    write(
        &force,
        &moment,
        &columns("controls", &leak(cn)),
        &columns("designs", &leak(dn)),
        &summary,
    )
}

/// Every case of `v` against `volar derivs --case N [flag]`'s text; the
/// number of cases checked.
fn agrees_with_text(dir: &Path, file: &str, flag: &str, v: &Value) -> usize {
    assert_eq!(v["file"], file);
    assert_eq!(v["skipped"], Value::Array(vec![]));
    let cases = v["cases"].as_array().unwrap();
    for c in cases {
        let k = c["case"].as_u64().unwrap().to_string();
        let mut args = vec!["derivs", file, "--case", &k];
        if !flag.is_empty() {
            args.push(flag);
        }
        let out = volar(dir, &args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let want = listing(c);
        assert!(want.contains("erivatives..."), "{args:?}");
        let got = text(&out.stdout);
        assert!(
            got.ends_with(&want),
            "{args:?}\n--- text ---\n{got}\n--- from JSON ---\n{want}"
        );
    }
    cases.len()
}

const DIRECT: [&str; 5] = ["circle", "square", "test", "ttest", "testdes"];

#[test]
fn listings_from_the_json() {
    let dir = runs_dir();
    let mut cases = 0;
    for (flag, kind) in KINDS {
        let v = derivs_json(&dir, &["--case", "all", "vanilla.avl", flag]);
        assert_eq!(v["run"], "vanilla.run");
        assert!(
            v["cases"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["listing"] == kind)
        );
        cases += agrees_with_text(&dir, "vanilla.avl", flag, &v);
        let v = derivs_json(&dir, &["bd.avl", flag]);
        cases += agrees_with_text(&dir, "bd.avl", flag, &v);
        for name in DIRECT {
            let file = format!("{name}.avl");
            let v = derivs_json(&dir, &[&file, flag]);
            cases += agrees_with_text(&dir, &file, flag, &v);
        }
    }
    // vanilla's five cases, bd's first and the five direct ones, thrice.
    assert_eq!(cases, 33);
}

#[test]
fn direct_cases_bit_for_bit() {
    let dir = runs_dir();
    let mut numbers = 0;
    let mut check = |what: String, got: &Value, want: f64| {
        let g = num(got);
        assert!(
            g.to_bits() == want.to_bits() || (g.is_nan() && want.is_nan()),
            "{what}: {g:e} vs {want:e}"
        );
        numbers += 1;
    };
    for name in DIRECT {
        let path = dir.join(format!("{name}.avl"));
        let bytes = std::fs::read(&path).unwrap();
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
        let mesh = Mesh::from_avl(&file, &dir, latin1).unwrap();
        let run = volar_io::case::load(&path).unwrap().run;
        let axes = AxisOptions::default();
        let n_controls = file.control_names().len();
        let point = operating_point(&run, &file.header, n_controls, 0, axes).unwrap();
        let solution = solve(&file, &mesh, &point, &vec![0.0; mesh.n_designs]).unwrap();
        let (t, refs, dir_) = (&solution.totals, references(&file.header), axes.dir());
        let fs = vinfab(point.alpha, point.beta);
        let rates = stability_rates(point.wrot, point.alpha, dir_);
        let xref = point.xyz_ref[0];
        let ff = &solution.far_field;
        for (flag, kind) in KINDS {
            let v = derivs_json(&dir, &[&format!("{name}.avl"), flag]);
            let c = &v["cases"][0];
            assert_eq!(c["case"], 1);
            assert_eq!(c["listing"], kind);
            let d = &c["derivatives"];
            let what = |k: &str| format!("{name} {kind} {k}");
            if kind == "SB" {
                assert_eq!(c.as_object().unwrap().len(), 5);
                let m = body_axis_derivatives(t, dir_, refs);
                assert_eq!(d.as_object().unwrap().len(), 36);
                for (vars, cols) in [(["u", "v", "w"], &m.velocity), (["p", "q", "r"], &m.rate)] {
                    for (var, col) in vars.iter().zip(cols) {
                        for (q, x) in ["CX", "CY", "CZ", "Cl", "Cm", "Cn"].iter().zip(col.rows()) {
                            let k = format!("{q}{var}");
                            check(what(&k), &d[&k], x);
                        }
                    }
                }
                for (key, cols) in [("controls", &m.controls), ("designs", &m.designs)] {
                    let got = c[key].as_array().unwrap();
                    assert_eq!(got.len(), cols.len());
                    for (g, col) in got.iter().zip(cols) {
                        assert_eq!(g.as_object().unwrap().len(), 7);
                        for (q, x) in ["CX", "CY", "CZ", "Cl", "Cm", "Cn"].iter().zip(col.rows()) {
                            check(what(&format!("{key} {q}")), &g[*q], x);
                        }
                    }
                }
                continue;
            }
            assert_eq!(c.as_object().unwrap().len(), 8);
            let (force, moment, controls, designs, summary) = if kind == "SM" {
                let m = body_moment_derivatives(t, &fs, &rates, dir_, xref, refs);
                (m.forces, m.moments, m.controls, m.designs, m.summary)
            } else {
                let (dc, dg) = variable_derivatives(t, point.alpha, dir_);
                (
                    force_derivatives(t, &fs, &rates, refs),
                    moment_derivatives(t, &fs, &rates, point.alpha, dir_, refs),
                    dc,
                    dg,
                    stability_summary(t, &fs, &rates, point.alpha, xref, refs),
                )
            };
            assert_eq!(d.as_object().unwrap().len(), 30);
            for (q, x) in [
                ("CL", force.cl),
                ("CY", force.cy),
                ("CD", force.cd),
                ("Cl", moment.cl),
                ("Cm", moment.cm),
                ("Cn", moment.cn),
            ] {
                for (var, y) in [
                    ("a", x.alpha),
                    ("b", x.beta),
                    ("p", x.p),
                    ("q", x.q),
                    ("r", x.r),
                ] {
                    let k = format!("{q}{var}");
                    check(what(&k), &d[&k], y);
                }
            }
            for (key, cols, far) in [("controls", &controls, &ff.d), ("designs", &designs, &ff.g)] {
                let got = c[key].as_array().unwrap();
                assert_eq!(got.len(), cols.len());
                for ((g, x), f) in got.iter().zip(cols).zip(far) {
                    assert_eq!(g.as_object().unwrap().len(), 9);
                    for (q, y) in [
                        ("CL", x.cl),
                        ("CY", x.cy),
                        ("CD", x.cd),
                        ("Cl", x.roll),
                        ("Cm", x.pitch),
                        ("Cn", x.yaw),
                        ("CDff", f.cd),
                        ("e", f.spanef),
                    ] {
                        check(what(&format!("{key} {q}")), &g[q], y);
                    }
                }
            }
            // T3310: the distance of the two places, over Cref, which is also
            // the ratio of the two slopes.
            let margin = (summary.neutral_point).map(|xnp| (xnp - xref) / refs.cref);
            if let Some(margin) = margin.filter(|_| kind == "ST") {
                let slopes = -moment.cm.alpha / force.cl.alpha;
                let far = (margin - slopes).abs();
                assert!(far <= 1e-13 * (1.0 + slopes.abs()), "{margin} {slopes}");
            }
            for (k, x) in [
                ("neutral_point", summary.neutral_point),
                ("static_margin", margin),
                ("spiral", summary.spiral),
            ] {
                match x {
                    Some(x) => check(what(k), &c[k], x),
                    None => assert_eq!(c[k], Value::Null, "{}", what(k)),
                }
            }
        }
    }
    eprintln!("{numbers} numbers bit for bit");
    assert_eq!(numbers, 790);
}

#[test]
fn missing_case_prints_no_json() {
    let dir = runs_dir();
    let out = volar(&dir, &["derivs", "--json", "testdes.avl", "--case", "2"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    let plain = volar(&dir, &["derivs", "testdes.avl", "--case", "2"]);
    assert_eq!(text(&out.stderr), text(&plain.stderr));
    assert!(text(&out.stderr).starts_with("volar derivs: "));
}
