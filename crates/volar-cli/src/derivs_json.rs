//! The per-case JSON of `volar derivs --json` (T735; T2624 moved it from
//! the binary's solve.rs): the stability or body axis derivatives of a
//! solved run case under AVL's names, so the Python module's
//! `derivatives` gives the same JSON.

use serde_json::{Value, json};
use volar_aero::exec::{AxisOptions, OperatingPoint, Solution};
use volar_aero::tpforc::FarFieldValues;
use volar_aero::{
    BodyAxisDeriv, BodyMomentDerivatives, Totals, VariableDerivative, body_axis_derivatives,
    body_moment_derivatives, force_derivatives, moment_derivatives, references, stability_rates,
    stability_summary, variable_derivatives, vinfab,
};
use volar_io::avl::{AvlFile, Header};

use crate::modes_json::number;

/// The derivative listing `volar derivs` prints after the total forces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Derivs {
    /// AVL's ST: the stability-axis derivatives, neutral point and
    /// spiral parameter.
    Stability,
    /// AVL's SB: the geometry-axis (body-axis) derivatives.
    Body,
    /// AVL's SM (T703): stability-axis forces with body-axis moments.
    Mixed,
}

/// The ST (or, for `Derivs::Mixed`, SM) derivatives of a case solved at
/// `point`, from its totals `t` or a share of them (T3272).
pub fn stability_parts(
    header: &Header,
    kind: Derivs,
    point: &OperatingPoint,
    t: &Totals,
) -> BodyMomentDerivatives {
    let refs = references(header);
    let dir = AxisOptions::default().dir();
    let fs = vinfab(point.alpha, point.beta);
    let rates = stability_rates(point.wrot, point.alpha, dir);
    let xref = point.xyz_ref[0];
    if kind == Derivs::Mixed {
        return body_moment_derivatives(t, &fs, &rates, dir, xref, refs);
    }
    let (controls, designs) = variable_derivatives(t, point.alpha, dir);
    BodyMomentDerivatives {
        forces: force_derivatives(t, &fs, &rates, refs),
        moments: moment_derivatives(t, &fs, &rates, point.alpha, dir, refs),
        controls,
        designs,
        summary: stability_summary(t, &fs, &rates, point.alpha, xref, refs),
    }
}

/// The six coefficients by one control or design variable, under AVL's names.
pub(crate) fn six(c: &VariableDerivative) -> [(&'static str, f64); 6] {
    [
        ("CL", c.cl),
        ("CY", c.cy),
        ("CD", c.cd),
        ("Cl", c.roll),
        ("Cm", c.pitch),
        ("Cn", c.yaw),
    ]
}

/// `CLa` ... `Cnr`: each coefficient by the two angles and the three rates.
pub(crate) fn by_angles_and_rates(p: &BodyMomentDerivatives) -> serde_json::Map<String, Value> {
    let mut d = serde_json::Map::new();
    for (q, x) in [
        ("CL", &p.forces.cl),
        ("CY", &p.forces.cy),
        ("CD", &p.forces.cd),
        ("Cl", &p.moments.cl),
        ("Cm", &p.moments.cm),
        ("Cn", &p.moments.cn),
    ] {
        for (var, v) in [
            ("a", x.alpha),
            ("b", x.beta),
            ("p", x.p),
            ("q", x.q),
            ("r", x.r),
        ] {
            d.insert(format!("{q}{var}"), number(v));
        }
    }
    d
}

/// `volar derivs --json` (T735): one case's ST, SM or SB derivatives at
/// full precision, keyed by AVL's names.
pub fn derivs_json(
    file: &AvlFile,
    kind: Derivs,
    case: usize,
    point: &OperatingPoint,
    solution: &Solution,
) -> Value {
    let refs = references(&file.header);
    let dir = AxisOptions::default().dir();
    let named = |names: &[&str], rows: Vec<Vec<(String, f64)>>| -> Value {
        names
            .iter()
            .zip(rows)
            .map(|(n, row)| {
                let mut o = serde_json::Map::new();
                o.insert("name".into(), json!(n));
                for (k, v) in row {
                    o.insert(k, number(v));
                }
                Value::Object(o)
            })
            .collect()
    };
    let (controls, designs) = (file.control_names(), file.design_names());
    if kind == Derivs::Body {
        let m = body_axis_derivatives(&solution.totals, dir, refs);
        let six = |c: &BodyAxisDeriv| {
            ["CX", "CY", "CZ", "Cl", "Cm", "Cn"]
                .iter()
                .map(|q| (*q).to_string())
                .zip(c.rows())
                .collect::<Vec<_>>()
        };
        let mut d = serde_json::Map::new();
        for (vars, cols) in [(["u", "v", "w"], &m.velocity), (["p", "q", "r"], &m.rate)] {
            for (var, c) in vars.iter().zip(cols) {
                for (q, v) in six(c) {
                    d.insert(format!("{q}{var}"), number(v));
                }
            }
        }
        return json!({
            "case": case,
            "listing": "SB",
            "derivatives": d,
            "controls": named(&controls, m.controls.iter().map(six).collect()),
            "designs": named(&designs, m.designs.iter().map(six).collect()),
        });
    }
    let p = stability_parts(&file.header, kind, point, &solution.totals);
    let d = by_angles_and_rates(&p);
    let eight = |c: &VariableDerivative, f: &FarFieldValues| {
        let far = [("CDff", f.cd), ("e", f.spanef)];
        (six(c).into_iter().chain(far))
            .map(|(k, v)| (k.to_string(), v))
            .collect::<Vec<_>>()
    };
    let ff = &solution.far_field;
    let opt = |v: Option<f64>| v.map_or(Value::Null, number);
    // T3310: how far the reference point is ahead of the neutral point.
    let margin = (p.summary.neutral_point).map(|xnp| (xnp - point.xyz_ref[0]) / refs.cref);
    json!({
        "case": case,
        "listing": if kind == Derivs::Mixed { "SM" } else { "ST" },
        "derivatives": d,
        "controls": named(&controls, p.controls.iter().zip(&ff.d).map(|(c, f)| eight(c, f)).collect()),
        "designs": named(&designs, p.designs.iter().zip(&ff.g).map(|(c, f)| eight(c, f)).collect()),
        "neutral_point": opt(p.summary.neutral_point),
        "static_margin": opt(margin),
        "spiral": opt(p.summary.spiral),
    })
}
