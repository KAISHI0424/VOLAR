//! `volar derivs --by-surface` (T3272): each stability derivative as the parts
//! that the surfaces and bodies add to it, as text and as the JSON's
//! `by_surface`.

use serde_json::{Value, json};
use volar_aero::exec::{OperatingPoint, Solution};
use volar_aero::{BodyMomentDerivatives, Share, StabilityDeriv, VariableDerivative};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::derivs_json::{Derivs, by_angles_and_rates, six, stability_parts};
use crate::modes_json::number;

/// What one surface (with its `YDUPLICATE` image) or body adds to the
/// derivatives.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The surface's or the body's name.
    pub name: String,
    /// `true` for a body.
    pub body: bool,
    /// Its share of every derivative (the `summary` of a share means nothing).
    pub derivs: BodyMomentDerivatives,
}

/// The parts of the ST (or, for `Derivs::Mixed`, SM) derivatives of a solved
/// case, the surfaces in the file's order and then the bodies. They add up to
/// the listing's derivatives; a `NOLOAD` surface has no part.
#[must_use]
pub fn parts(
    file: &AvlFile,
    mesh: &Mesh,
    kind: Derivs,
    point: &OperatingPoint,
    solution: &Solution,
) -> Vec<Part> {
    (solution.shares(&file.header, mesh).into_iter())
        .map(|(share, totals)| {
            let (name, body) = match share {
                Share::Surface(k) => (&mesh.surfaces[k].name, false),
                Share::Body(k) => (&mesh.bodies[k].name, true),
            };
            Part {
                name: name.trim().to_string(),
                body,
                derivs: stability_parts(&file.header, kind, point, &totals),
            }
        })
        .collect()
}

/// [`parts`] as the case's `by_surface`: an object each with its `name`, the
/// `kind` `surface` or `body`, `derivatives`, `controls` and `designs` under
/// the names of the case's own.
#[must_use]
pub fn json(file: &AvlFile, parts: &[Part]) -> Value {
    let named = |names: &[&str], list: &[VariableDerivative]| -> Value {
        (names.iter().zip(list))
            .map(|(name, c)| {
                let mut row = json!({ "name": name });
                for (key, value) in six(c) {
                    row[key] = number(value);
                }
                row
            })
            .collect()
    };
    let part = |p: &Part| {
        json!({
            "name": p.name,
            "kind": if p.body { "body" } else { "surface" },
            "derivatives": by_angles_and_rates(&p.derivs),
            "controls": named(&file.control_names(), &p.derivs.controls),
            "designs": named(&file.design_names(), &p.derivs.designs),
        })
    };
    let mut all = parts.iter().map(part).collect();
    drop_zero_signs(&mut all);
    all
}

/// Writes `0.0` for each `-0.0`: a part that adds nothing, turned to AVL's
/// axis sign.
fn drop_zero_signs(v: &mut Value) {
    match v {
        Value::Array(list) => list.iter_mut().for_each(drop_zero_signs),
        Value::Object(o) => o.values_mut().for_each(drop_zero_signs),
        Value::Number(n) if n.as_f64() == Some(0.0) => *v = json!(0.0),
        _ => {}
    }
}

/// [`parts`] as text, under the listing of run case `case` whose derivatives
/// `total` are: a table per coefficient with a row per part and their sum.
#[must_use]
pub fn text(
    case: usize,
    file: &AvlFile,
    kind: Derivs,
    parts: &[Part],
    total: &BodyMomentDerivatives,
) -> String {
    let stability = if kind == Derivs::Mixed { "" } else { "'" };
    let mut out = format!(
        " {}\n Derivatives by surface of run case {case} (per radian, per pb/2V, qc/2V and rb/2V, and per\n \
         degree of a control or unit of a design variable; VOLAR's own)\n",
        "-".repeat(63)
    );
    type Angles = fn(&BodyMomentDerivatives) -> &StabilityDeriv;
    let coefficients: [(String, Angles); 6] = [
        ("CL".to_string(), |d| &d.forces.cl),
        ("CY".to_string(), |d| &d.forces.cy),
        ("CD".to_string(), |d| &d.forces.cd),
        (format!("Cl{stability}"), |d| &d.moments.cl),
        ("Cm".to_string(), |d| &d.moments.cm),
        (format!("Cn{stability}"), |d| &d.moments.cn),
    ];
    let columns = ["alpha", "beta", "pb/2V", "qc/2V", "rb/2V"];
    let variables: Vec<&str> = [file.control_names(), file.design_names()].concat();
    let columns: Vec<&str> = [&columns[..], &variables].concat();
    let names = parts.iter().map(|p| p.name.chars().count());
    let width = names.max().unwrap_or(0).max("all of them".len());
    for (k, (title, angles)) in coefficients.iter().enumerate() {
        out.push('\n');
        let mut line = |name: &str, cells: &[String]| {
            out += &format!("  {name:<width$}");
            for (cell, column) in cells.iter().zip(&columns) {
                let w = column.chars().count().max(10) + 1;
                out += &format!("{cell:>w$}");
            }
            out.push('\n');
        };
        let row = |d: &BodyMomentDerivatives| -> Vec<String> {
            let a = angles(d);
            let of_variables = d.controls.iter().chain(&d.designs).map(|c| six(c)[k].1);
            ([a.alpha, a.beta, a.p, a.q, a.r]
                .into_iter()
                .chain(of_variables))
            .map(|v| format!("{:.6}", if v.abs() < 5e-7 { 0.0 } else { v }))
            .collect()
        };
        line(
            title,
            &columns.iter().map(ToString::to_string).collect::<Vec<_>>(),
        );
        for p in parts {
            line(&p.name, &row(&p.derivs));
        }
        line("all of them", &row(total));
    }
    out
}
