//! T512: the `volar/geometry` JSON for the extension's 3D view.
//!
//! - `vanilla` is snapshot-tested (`tests/geometry/vanilla.avl.json`,
//!   rewrite with `VOLAR_UPDATE_SNAPSHOTS=1`): exact text on Linux; elsewhere
//!   every number within 1e-10 of the geometry size (libm differs there).
//! - For every sample, the corner points match AVL's own arrays in
//!   `reference/outputs/<case>/geom.txt` (bit for bit on Linux, 1e-10 of
//!   the geometry size elsewhere): strip corners from `RLE1`, `RLE2`,
//!   `CHORD1`, `CHORD2`; bound legs `RV1`-`RV2`; control points `RC`; body
//!   nodes `RL`, `RADL`. Panel corners are at the chord fractions `XPT`
//!   summed from `DXV / CHORDV` (to 1e-10 of the size, since the sum rounds),
//!   and each bound leg lies inside its panel, ahead of its control point.
//! - The panels of each strip tile it exactly: the first starts at the
//!   strip's leading edge, each starts where the one before ends, and the
//!   last ends at the trailing edge.
//! - Surface and body sources point at the file's `SURFACE` and `BODY`
//!   blocks, images right after their originals.

use std::path::{Path, PathBuf};

use lsp_server::{Notification, Request, RequestId};
use lsp_types::notification::{DidOpenTextDocument, Notification as _};
use lsp_types::{DidOpenTextDocumentParams, TextDocumentItem};
use serde_json::{Value, json};
use volar_lsp::Server;
use volar_lsp::geometry::{avl_geometry, avl_geometry_items};
use volar_testdata::{GeomDump, outputs_dir, reference_geom, runs_dir};

fn read(path: &Path) -> String {
    volar_io::text::decode(&std::fs::read(path).unwrap())
        .text
        .into_owned()
}

fn geometry_of(case: &str) -> Value {
    let path = runs_dir().join(format!("{case}.avl"));
    avl_geometry(&read(&path), Some(&path))
}

/// Every sample with a geometry dump that AVL loads.
fn cases() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(outputs_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|d| d.join("geom.txt").is_file())
        .map(|d| d.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    out.sort();
    assert_eq!(out.len(), 55);
    out
}

/// The largest coordinate of the file's strip leading edges (and 1).
fn size(d: &GeomDump) -> f64 {
    d.strips
        .iter()
        .flat_map(|s| s.rle1.iter().chain(&s.rle2))
        .fold(1.0f64, |m, x| m.max(x.abs()))
}

struct Cmp<'a> {
    case: &'a str,
    tol: f64,
    values: usize,
}

impl Cmp<'_> {
    fn num(&mut self, what: &str, got: &Value, want: f64) {
        let g = got
            .as_f64()
            .unwrap_or_else(|| panic!("{}: {what}: not a number: {got}", self.case));
        let ok = if volar_testdata::GLIBC_MATH {
            g.to_bits() == want.to_bits()
        } else {
            (g - want).abs() <= self.tol
        };
        assert!(ok, "{}: {what}: JSON {g:e}, AVL {want:e}", self.case);
        self.values += 1;
    }
    /// Within the tolerance on every system (for sums the JSON and the test
    /// may round differently).
    fn close(&mut self, what: &str, got: &Value, want: f64) {
        let g = got.as_f64().unwrap();
        assert!(
            (g - want).abs() <= self.tol,
            "{}: {what}: JSON {g:e}, want {want:e}",
            self.case
        );
        self.values += 1;
    }
    fn pt(&mut self, what: &str, got: &Value, want: [f64; 3]) {
        let a = got.as_array().unwrap();
        assert_eq!(a.len(), 3, "{}: {what}", self.case);
        for k in 0..3 {
            self.num(&format!("{what}[{k}]"), &a[k], want[k]);
        }
    }
    fn pt_close(&mut self, what: &str, got: &Value, want: [f64; 3]) {
        let a = got.as_array().unwrap();
        assert_eq!(a.len(), 3, "{}: {what}", self.case);
        for k in 0..3 {
            self.close(&format!("{what}[{k}]"), &a[k], want[k]);
        }
    }
}

fn arr(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("not an array: {v}"))
}

fn xyz(v: &Value) -> [f64; 3] {
    let a = arr(v);
    [0, 1, 2].map(|k| a[k].as_f64().unwrap())
}

fn plus_x(p: [f64; 3], dx: f64) -> [f64; 3] {
    [p[0] + dx, p[1], p[2]]
}

/// The airfoil of a section as its label names it.
fn named(s: &volar_io::avl::Section) -> Option<String> {
    use volar_io::avl::Airfoil;
    Some(match &s.airfoil.as_ref()?.shape {
        Airfoil::Naca(d) => format!("NACA {d:04}"),
        Airfoil::Coordinates(_) => "AIRFOIL points".into(),
        // AVL's samples keep their airfoils beside the model.
        Airfoil::File(name) => name.clone(),
    })
}

/// Compare one sample with AVL's dump; returns the number of values checked.
fn check(case: &str) -> usize {
    let d = reference_geom(case).unwrap();
    let g = geometry_of(case);
    assert_eq!(g["schema"], json!(1), "{case}");
    assert_eq!(g["status"], json!("loaded"), "{case}: {}", g["error"]);
    assert_eq!(g["error"], Value::Null, "{case}");
    let mut c = Cmp {
        case,
        tol: 1e-10 * size(&d),
        values: 0,
    };
    let surfaces = arr(&g["surfaces"]);
    assert_eq!(surfaces.len(), d.surfaces.len(), "{case}: surfaces");
    let bytes = std::fs::read(runs_dir().join(format!("{case}.avl"))).unwrap();
    let file_surfaces = volar_geom::input::load_avl_bytes(&bytes, &runs_dir())
        .unwrap()
        .surfaces;
    let mut last_source: Option<u64> = None;
    for (n, (s, w)) in surfaces.iter().zip(&d.surfaces).enumerate() {
        let at = format!("surface {}", n + 1);
        assert_eq!(s["image"], json!(w.imags == -1), "{case}: {at}");
        assert_eq!(
            (s["spanwise"].as_u64(), s["chordwise"].as_u64()),
            (Some(w.strips as u64), Some(w.chordwise as u64)),
            "{case}: {at}"
        );
        if !w.name.contains('\u{fffd}') {
            assert_eq!(s["name"].as_str().unwrap(), w.name, "{case}: {at}");
        }
        // Sources count up through the file's surfaces; an image shares its
        // original's.
        let src = s["source"].as_u64().unwrap();
        match (w.imags == -1, last_source) {
            (true, Some(prev)) => assert_eq!(src, prev, "{case}: {at}"),
            (false, prev) => assert_eq!(src, prev.map_or(0, |p| p + 1), "{case}: {at}"),
            (true, None) => panic!("{case}: {at}: image first"),
        }
        last_source = Some(src);
        let strips = arr(&s["strips"]);
        let panels = arr(&s["panels"]);
        let legs = arr(&s["boundLegs"]);
        let cps = arr(&s["controlPoints"]);
        assert_eq!(strips.len(), w.strips, "{case}: {at}");
        // T2881: each section's chord line is the side of a strip, and the
        // first and the last one are the surface's ends.
        let sections = arr(&s["sections"]);
        assert!(sections.len() >= 2, "{case}: {at}");
        let side = |q: &Value, le: usize, te: usize| [xyz(&q[le]), xyz(&q[te])];
        let near = |a: [[f64; 3]; 2], b: [[f64; 3]; 2]| {
            let apart = |k: usize, i: usize| (a[k][i] - b[k][i]).abs();
            (0..2).all(|k| (0..3).all(|i| apart(k, i) <= 1e-10 * size(&d)))
        };
        // T3206: each has its airfoil's name.
        let own = &file_surfaces[usize::try_from(src).unwrap()].sections;
        let names: Vec<Value> = own.iter().map(|s| json!(named(s))).collect();
        assert_eq!(s["airfoils"], json!(names), "{case}: {at}");
        assert_eq!(names.len(), sections.len(), "{case}: {at}");
        for (k, sec) in sections.iter().enumerate() {
            let line = [xyz(&sec[0]), xyz(&sec[1])];
            let at_side = |q: &Value| near(line, side(q, 0, 3)) || near(line, side(q, 1, 2));
            assert!(
                strips.iter().any(at_side),
                "{case}: {at} section {}: {line:?}",
                k + 1
            );
        }
        let ends = [strips.first(), strips.last()].map(Option::unwrap);
        for sec in [sections.first(), sections.last()].map(Option::unwrap) {
            let line = [xyz(&sec[0]), xyz(&sec[1])];
            let at_end = |q: &&Value| near(line, side(q, 0, 3)) || near(line, side(q, 1, 2));
            assert!(ends.iter().any(at_end), "{case}: {at}: {line:?}");
        }
        let mut k = 0;
        for (j, q) in strips.iter().enumerate() {
            let mut f0 = 0.0;
            let js = w.first_strip - 1 + j;
            let ws = &d.strips[js];
            let at = format!("{at} strip {}", js + 1);
            let q = arr(q);
            assert_eq!(q.len(), 4, "{case}: {at}");
            c.pt(&format!("{at} LE left"), &q[0], ws.rle1);
            c.pt(&format!("{at} LE right"), &q[1], ws.rle2);
            c.pt(&format!("{at} TE right"), &q[2], plus_x(ws.rle2, ws.chord2));
            c.pt(&format!("{at} TE left"), &q[3], plus_x(ws.rle1, ws.chord1));
            for i in 0..ws.vortices {
                let iv = ws.first_vortex - 1 + i;
                let wv = &d.vortices[iv];
                let at = format!("{at} vortex {}", iv + 1);
                let leg = arr(&legs[k]);
                c.pt(&format!("{at} RV1"), &leg[0], wv.rv1);
                c.pt(&format!("{at} RV2"), &leg[1], wv.rv2);
                c.pt(&format!("{at} RC"), &cps[k], wv.rc);
                let pan = arr(&panels[k]);
                assert_eq!(pan.len(), 4, "{case}: {at}");
                let f1 = if i + 1 == ws.vortices {
                    1.0
                } else {
                    f0 + wv.dxv / wv.chordv
                };
                c.pt_close(
                    &format!("{at} P1"),
                    &pan[0],
                    plus_x(ws.rle1, f0 * ws.chord1),
                );
                c.pt_close(
                    &format!("{at} P2"),
                    &pan[1],
                    plus_x(ws.rle2, f0 * ws.chord2),
                );
                c.pt_close(
                    &format!("{at} P3"),
                    &pan[2],
                    plus_x(ws.rle2, f1 * ws.chord2),
                );
                c.pt_close(
                    &format!("{at} P4"),
                    &pan[3],
                    plus_x(ws.rle1, f1 * ws.chord1),
                );
                // The bound leg's ends lie inside the panel's edges in x,
                // and the control point aft of the leg (both on chord lines).
                let inside = |lo: &Value, hi: &Value, x: f64| {
                    let (a, b) = (xyz(lo)[0], xyz(hi)[0]);
                    a.min(b) - c.tol <= x && x <= a.max(b) + c.tol
                };
                assert!(
                    inside(&pan[0], &pan[3], wv.rv1[0]),
                    "{case}: {at}: RV1 outside"
                );
                assert!(
                    inside(&pan[1], &pan[2], wv.rv2[0]),
                    "{case}: {at}: RV2 outside"
                );
                // Tiling: exactly the previous panel's aft edge (or the
                // leading edge), and the trailing edge at the end.
                let (start1, start2) = if i == 0 {
                    (&q[0], &q[1])
                } else {
                    let prev = arr(&panels[k - 1]);
                    (&prev[3], &prev[2])
                };
                assert_eq!((&pan[0], &pan[1]), (start1, start2), "{case}: {at}: start");
                if i + 1 == ws.vortices {
                    assert_eq!((&pan[3], &pan[2]), (&q[3], &q[2]), "{case}: {at}: end");
                }
                f0 = f1;
                c.values += 12 + 4;
                k += 1;
            }
        }
        assert_eq!(
            (panels.len(), legs.len(), cps.len()),
            (k, k, k),
            "{case}: {at}"
        );
    }
    if let Some(prev) = last_source {
        assert_eq!(prev + 1, file_surfaces.len() as u64, "{case}: last source");
    }
    let bodies = arr(&g["bodies"]);
    assert_eq!(bodies.len(), d.bodies.len(), "{case}: bodies");
    for (b, (gb, wb)) in bodies.iter().zip(&d.bodies).enumerate() {
        let at = format!("body {}", b + 1);
        assert_eq!(
            gb["name"].as_str().unwrap(),
            wb.name.trim_end(),
            "{case}: {at}"
        );
        assert!(gb["source"].is_u64(), "{case}: {at}: no source");
        let nodes = arr(&gb["nodes"]);
        assert_eq!(nodes.len(), wb.nodes, "{case}: {at}");
        for (l, nd) in nodes.iter().enumerate() {
            let w = d.nodes[wb.first_node - 1 + l];
            let nd = arr(nd);
            assert_eq!(nd.len(), 4);
            for kk in 0..4 {
                if w[kk].is_nan() {
                    assert!(nd[kk].is_null(), "{case}: {at} node {l}");
                    c.values += 1;
                } else {
                    c.num(&format!("{at} node {l}[{kk}]"), &nd[kk], w[kk]);
                }
            }
        }
    }
    // Bounds hold every strip corner and body node.
    if let Some(b) = g["bounds"].as_object() {
        let (lo, hi) = (xyz(&b["min"]), xyz(&b["max"]));
        for s in surfaces {
            for q in arr(&s["strips"]) {
                for corner in arr(q) {
                    let p = xyz(corner);
                    for k in 0..3 {
                        assert!(lo[k] <= p[k] && p[k] <= hi[k], "{case}: bounds");
                    }
                }
            }
        }
    } else {
        assert!(
            surfaces.is_empty() && bodies.is_empty(),
            "{case}: no bounds"
        );
    }
    c.values
}

#[test]
fn vanilla_corners_match_avls_arrays() {
    // 41 strips x 12 + 294 vortices x (6 legs + 3 RC + 12 panel corners
    // + 12 more counted with the tiling and position checks + 4).
    let n = check("vanilla");
    assert_eq!(n, 41 * 12 + 294 * (6 + 3 + 12 + 12 + 4));
}

#[test]
fn every_samples_corners_match_avls_arrays() {
    let mut values = 0;
    let mut images = 0;
    for case in cases() {
        values += check(&case);
        let g = geometry_of(&case);
        images += arr(&g["surfaces"])
            .iter()
            .filter(|s| s["image"] == json!(true))
            .count();
    }
    assert!(values > 500_000, "{values}");
    assert!(images > 50, "{images}");
}

/// T2847: the geometry items' numbers against AVL's own arrays; returns the
/// number of values checked and of deflected elements.
fn check_items(case: &str) -> (usize, usize) {
    let d = reference_geom(case).unwrap();
    let path = runs_dir().join(format!("{case}.avl"));
    let text = read(&path);
    let g = avl_geometry_items(&text, Some(&path));
    assert_eq!(
        (&g["schema"], &g["error"]),
        (&json!(1), &Value::Null),
        "{case}"
    );
    assert_eq!(g["status"], json!("loaded"), "{case}");
    let mut c = Cmp {
        case,
        tol: 1e-10 * size(&d),
        values: 0,
    };
    assert_eq!(g["controls"], json!(d.controls), "{case}");
    let surfaces = arr(&g["surfaces"]);
    assert_eq!(surfaces.len(), d.surfaces.len(), "{case}");
    let mut deflected = 0;
    for (n, (s, want)) in surfaces.iter().zip(&d.surfaces).enumerate() {
        let what = |name: &str, k: usize| format!("surface {} {name} {}", n + 1, k + 1);
        assert_eq!(s["wake"], json!(want.flags[0]), "{case}");
        let first = want.first_strip - 1;
        let strips = &d.strips[first..first + want.strips];
        for key in ["leadingEdges", "chords", "stripNormals"] {
            assert_eq!(arr(&s[key]).len(), strips.len(), "{case} {key}");
        }
        for (k, st) in strips.iter().enumerate() {
            c.pt(&what("RLE", k), &s["leadingEdges"][k], st.rle);
            c.num(&what("CHORD", k), &s["chords"][k], st.chord);
            c.num(&what("ENSY", k), &s["stripNormals"][k][0], st.ens[0]);
            c.num(&what("ENSZ", k), &s["stripNormals"][k][1], st.ens[1]);
        }
        let from = want.first_vortex - 1;
        let count: usize = strips.iter().map(|st| st.vortices).sum();
        let vs = &d.vortices[from..from + count];
        for key in ["legCentres", "normals", "lengths", "slopes"] {
            assert_eq!(arr(&s[key]).len(), count, "{case} {key}");
        }
        for (k, v) in vs.iter().enumerate() {
            c.pt(&what("RV", k), &s["legCentres"][k], v.rv);
            c.pt(&what("ENC", k), &s["normals"][k], v.enc);
            c.num(&what("DXV", k), &s["lengths"][k], v.dxv);
            c.num(
                &what("slope", k),
                &s["slopes"][k],
                0.5 * (v.enc[0] + v.env[0]),
            );
        }
        // A control is listed when, and only when, it turns a normal here.
        let zero = [0.0; 3];
        let gain = |v: usize, k: usize| {
            d.gain(from + v + 1, k + 1)
                .map_or((zero, zero), |g| (g.enc_d, g.env_d))
        };
        let moved: Vec<usize> = (0..d.controls.len())
            .filter(|&k| (0..count).any(|v| gain(v, k) != (zero, zero)))
            .collect();
        let listed = arr(&s["deflected"]);
        assert_eq!(
            listed
                .iter()
                .map(|e| e["control"].as_u64().unwrap() as usize)
                .collect::<Vec<_>>(),
            moved,
            "{case}"
        );
        for (e, &k) in listed.iter().zip(&moved) {
            assert_eq!(
                (arr(&e["normals"]).len(), arr(&e["slopes"]).len()),
                (count, count)
            );
            for v in 0..count {
                let (enc_d, env_d) = gain(v, k);
                c.pt(&what("ENC_D", v), &e["normals"][v], enc_d);
                c.num(
                    &what("slope_d", v),
                    &e["slopes"][v],
                    0.5 * (enc_d[0] + env_d[0]),
                );
                deflected += usize::from(enc_d != zero);
            }
        }
    }
    // GLIMS: every strip's left edge and the bodies' ends.
    let ends = d.bodies.iter().flat_map(|b| {
        [b.first_node - 1, b.first_node + b.nodes - 2]
            .map(|k| [d.nodes[k][0], d.nodes[k][1], d.nodes[k][2]])
    });
    let points: Vec<[f64; 3]> = d
        .strips
        .iter()
        .flat_map(|s| [s.rle1, plus_x(s.rle1, s.chord1)])
        .chain(ends)
        .collect();
    for k in 0..3 {
        let of = |f: fn(f64, f64) -> f64, from: f64| points.iter().map(|p| p[k]).fold(from, f);
        c.num("GMIN", &g["limits"]["min"][k], of(f64::min, f64::INFINITY));
        c.num(
            "GMAX",
            &g["limits"]["max"][k],
            of(f64::max, f64::NEG_INFINITY),
        );
    }
    // The heading's reference values, as `volar solve` starts from them.
    let bytes = std::fs::read(&path).unwrap();
    let h = volar_geom::input::load_avl_bytes(&bytes, &runs_dir())
        .unwrap()
        .header;
    assert_eq!(
        g["reference"],
        json!({"Sref": h.sref_used(), "Cref": h.cref_used(), "Bref": h.bref_used(), "xyz": h.xyz_ref})
    );
    (c.values, deflected)
}

#[test]
fn every_samples_items_match_avls_arrays() {
    let (values, deflected) = cases()
        .iter()
        .map(|c| check_items(c))
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    assert_eq!(values, 295_782);
    assert!(deflected > 1_000, "{deflected}");
}

#[test]
fn items_of_an_empty_or_a_bad_file() {
    let g = avl_geometry_items("T\n0\n0 0 0\n0 -1 1\n0 0 0\n", None);
    assert_eq!(
        g,
        json!({
            "schema": 1, "status": "loaded", "error": null,
            "reference": {"Sref": 1.0, "Cref": 1.0, "Bref": 1.0, "xyz": [0.0, 0.0, 0.0]},
            "limits": {"min": [-1.0, -1.0, -1.0], "max": [1.0, 1.0, 1.0]},
            "controls": [], "surfaces": [],
        })
    );
    let bad = "T\n0\n0 0 0\n";
    let g = avl_geometry_items(bad, None);
    assert_eq!(g["error"], avl_geometry(bad, None)["error"]);
    assert!(g["error"].is_string());
    assert_eq!(
        (&g["status"], &g["surfaces"]),
        (&json!("error"), &json!([]))
    );
}

/// No sample has a body image; these files do. The image follows its body
/// and shares its source; it is the mirror of the body's nodes in y (AVL's
/// BDUPL, here YDUPLICATE 0, so y changes sign), and the bodies after an
/// image (b28's surface after the pod) keep their own sources.
#[test]
fn body_images_follow_their_body() {
    let dir = volar_testdata::workspace_root().join("tests/data/avl-quirks/bfile");
    for name in ["b26_yduplicate_good.avl", "b28_on_plane_then_surface.avl"] {
        let path = dir.join(name);
        let g = avl_geometry(&read(&path), Some(&path));
        assert_eq!(g["status"], json!("loaded"), "{name}: {}", g["error"]);
        let b = arr(&g["bodies"]);
        assert_eq!(b.len(), 2, "{name}");
        assert_eq!(
            (&b[0]["name"], &b[0]["source"], &b[0]["image"]),
            (&json!("Pod"), &json!(0), &json!(false)),
            "{name}"
        );
        assert_eq!(
            (&b[1]["source"], &b[1]["image"]),
            (&json!(0), &json!(true)),
            "{name}"
        );
        let (n0, n1) = (arr(&b[0]["nodes"]), arr(&b[1]["nodes"]));
        assert_eq!(n0.len(), n1.len(), "{name}");
        assert!(n0.len() > 2, "{name}");
        for (a, m) in n0.iter().zip(n1) {
            let (a, m) = (arr(a), arr(m));
            assert_eq!(a[0], m[0], "{name}: x");
            assert_eq!(a[1].as_f64().unwrap(), -m[1].as_f64().unwrap(), "{name}: y");
            assert_eq!((&a[2], &a[3]), (&m[2], &m[3]), "{name}: z, r");
        }
        let surfaces: Vec<(&Value, &Value)> = arr(&g["surfaces"])
            .iter()
            .map(|s| (&s["name"], &s["source"]))
            .collect();
        let want: &[(Value, Value)] = if name.starts_with("b26") {
            &[(json!("Wing"), json!(0))]
        } else {
            &[(json!("Wing"), json!(0)), (json!("Tail"), json!(1))]
        };
        assert_eq!(
            surfaces,
            want.iter().map(|(a, b)| (a, b)).collect::<Vec<_>>(),
            "{name}"
        );
    }
}

/// Compare two JSON values: numbers within `tol`, everything else exact.
fn close(path: &str, got: &Value, want: &Value, tol: f64) {
    match (got, want) {
        (Value::Number(g), Value::Number(w)) if g.is_f64() || w.is_f64() => {
            let (g, w) = (g.as_f64().unwrap(), w.as_f64().unwrap());
            assert!((g - w).abs() <= tol, "{path}: {g:e} vs {w:e}");
        }
        (Value::Array(g), Value::Array(w)) => {
            assert_eq!(g.len(), w.len(), "{path}: length");
            for (k, (a, b)) in g.iter().zip(w).enumerate() {
                close(&format!("{path}[{k}]"), a, b, tol);
            }
        }
        (Value::Object(g), Value::Object(w)) => {
            assert_eq!(
                g.keys().collect::<Vec<_>>(),
                w.keys().collect::<Vec<_>>(),
                "{path}: keys"
            );
            for (k, a) in g {
                close(&format!("{path}.{k}"), a, &w[k], tol);
            }
        }
        _ => assert_eq!(got, want, "{path}"),
    }
}

/// Snapshot of `vanilla` (checked by hand: the wing and the horizontal tail
/// with their images, the fin; no bodies).
#[test]
fn vanilla_geometry_exact() {
    let snap: PathBuf =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/geometry/vanilla.avl.json");
    let g = geometry_of("vanilla");
    let got = serde_json::to_string_pretty(&g).unwrap() + "\n";
    if std::env::var("VOLAR_UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        std::fs::create_dir_all(snap.parent().unwrap()).unwrap();
        std::fs::write(&snap, &got).unwrap();
    }
    let want = std::fs::read_to_string(&snap)
        .unwrap()
        .replace("\r\n", "\n");
    if volar_testdata::GLIBC_MATH {
        assert!(
            got == want,
            "vanilla geometry differs; rerun with VOLAR_UPDATE_SNAPSHOTS=1 and review"
        );
    } else {
        let tol = 1e-10 * size(&reference_geom("vanilla").unwrap());
        close("vanilla", &g, &serde_json::from_str(&want).unwrap(), tol);
    }
    let names: Vec<(&str, bool, u64)> = arr(&g["surfaces"])
        .iter()
        .map(|s| {
            (
                s["name"].as_str().unwrap(),
                s["image"].as_bool().unwrap(),
                s["source"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            ("Wing", false, 0),
            ("Wing (YDUP)", true, 0),
            ("H-stab", false, 1),
            ("H-stab (YDUP)", true, 1),
            ("V-stab", false, 2),
        ]
        .map(|(a, b, c)| (a, b, c))
    );
}

#[test]
fn a_file_that_does_not_load_gives_its_error() {
    let g = avl_geometry("T\n0\n0 0 0\n", None);
    assert_eq!(g["status"], json!("error"));
    assert!(g["error"].as_str().is_some_and(|e| !e.is_empty()), "{g}");
    assert_eq!(
        (&g["surfaces"], &g["bodies"], &g["bounds"]),
        (&json!([]), &json!([]), &Value::Null)
    );
    // A surface without chordwise vortices loads, as AVL loads it (T608):
    // its strips are empty, so there is nothing of it to draw.
    let text = "Test\n0.0\n0 0 0.0\n1.0 1.0 2.0\n0.0 0.0 0.0\n\
                SURFACE\nWing\n0 1.0 4 1.0\n\
                SECTION\n0.0 0.0 0.0 1.0 0.0\n\
                SECTION\n0.0 2.0 0.0 1.0 0.0\n";
    let g = avl_geometry(text, None);
    assert_eq!(g["status"], json!("loaded"), "{g}");
    assert_eq!(g["error"], Value::Null, "{g}");
    // A header-only file loads with nothing to draw.
    let g = avl_geometry("T\n0\n0 0 0\n1 1 1\n0 0 0\n", None);
    assert_eq!(g["status"], json!("loaded"));
    assert_eq!(g["bounds"], Value::Null);
}

#[test]
fn request_answers_open_documents_only() {
    let mut s = Server::new();
    let uri = "file:///nowhere/w.avl";
    let text = "Test\n0.0\n0 0 0.0\n1.0 1.0 2.0\n0.0 0.0 0.0\n\
                SURFACE\nWing\n2 1.0 2 1.0\nYDUPLICATE\n0\n\
                SECTION\n0.0 0.0 0.0 1.0 0.0\n\
                SECTION\n0.0 2.0 0.0 1.0 0.0\n";
    s.handle_notification(Notification::new(
        DidOpenTextDocument::METHOD.to_string(),
        DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.parse().unwrap(),
                language_id: "avl".into(),
                version: 1,
                text: text.into(),
            },
        },
    ));
    let ask = |s: &mut Server, params: Value| {
        s.handle_request(Request::new(
            RequestId::from(1),
            "volar/geometry".into(),
            params,
        ))
    };
    let r = ask(&mut s, json!({"textDocument": {"uri": uri}}))
        .response_result
        .unwrap();
    assert_eq!(r, avl_geometry(text, Some(Path::new("/nowhere/w.avl"))));
    assert_eq!(r["status"], json!("loaded"));
    // Wing and its image, 2 strips of 2 panels each.
    let surf = arr(&r["surfaces"]);
    assert_eq!(surf.len(), 2);
    assert_eq!(arr(&surf[0]["panels"]).len(), 4);
    assert_eq!(surf[1]["image"], json!(true));
    // The flat wing: x from 0 to 1, y from -2 to 2, z 0.
    assert_eq!(
        r["bounds"],
        json!({"min": [0.0, -2.0, 0.0], "max": [1.0, 2.0, 0.0]})
    );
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
        (-32602, "bad volar/geometry parameters")
    );
    // T2847: the items' request answers and refuses alike.
    let items = |s: &mut Server, params: Value| {
        s.handle_request(Request::new(
            RequestId::from(2),
            volar_lsp::geometry::ITEMS_METHOD.into(),
            params,
        ))
        .response_result
    };
    let r = items(&mut s, json!({"textDocument": {"uri": uri}})).unwrap();
    assert_eq!(
        r,
        avl_geometry_items(text, Some(Path::new("/nowhere/w.avl")))
    );
    assert_eq!(arr(&r["surfaces"][1]["normals"]).len(), 4);
    let other = json!({"textDocument": {"uri": "file:///other.avl"}});
    assert_eq!(items(&mut s, other).unwrap(), Value::Null);
    assert_eq!(
        items(&mut s, json!({"uri": 3})).unwrap_err().message,
        "bad volar/geometryItems parameters"
    );
}
