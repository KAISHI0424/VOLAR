//! `volar derivs --per-g` (T3943): how far each control turns for one g more
//! in a pull-up, and the maneuver point ([`volar_aero::pull_up`]), as JSON and as
//! text.

use serde_json::{Value, json};
use volar_aero::pull_up::PerG;
use volar_io::avl::AvlFile;

use crate::modes_json::number;

/// `found` as the case's `per_g`.
#[must_use]
pub fn json(file: &AvlFile, found: &PerG) -> Value {
    let opt = |x: Option<f64>| x.map_or(Value::Null, number);
    let controls: Vec<Value> = (file.control_names().iter().zip(&found.controls))
        .map(|(name, t)| {
            json!({
                "name": name,
                "deflection": opt(t.map(|t| t.deflection)),
                "alpha": opt(t.map(|t| t.alpha)),
            })
        })
        .collect();
    json!({
        "CL": number(found.pull.cl),
        "pitch_rate": number(found.pull.rate),
        "controls": controls,
        "maneuver_point": opt(found.maneuver.map(|(x, _)| x)),
        "maneuver_margin": opt(found.maneuver.map(|(_, m)| m)),
    })
}

/// `found` as text, under the listing of run case `case`, for the `speed` of
/// `--per-g=V`, if given.
#[must_use]
pub fn text(case: usize, file: &AvlFile, found: &PerG, speed: Option<f64>) -> String {
    let at = speed.map_or(String::new(), |v| format!(" at a speed of {v}"));
    let mut out = format!(
        " {}\n One g more in a pull-up from run case {case}{at}: CL {:.6} and qc/2V {:.7} more, by the\n \
         derivatives of this state (VOLAR's own)\n\n",
        "-".repeat(63),
        found.pull.cl,
        found.pull.rate,
    );
    let names = file.control_names();
    let turning: Vec<_> = (names.iter().zip(&found.controls))
        .filter_map(|(name, t)| t.map(|t| (name, t)))
        .collect();
    if turning.is_empty() {
        out += "  No control turns the airplane in pitch.\n";
    } else {
        let longest = names.iter().map(|n| n.chars().count()).max();
        let width = longest.unwrap_or(0).max("one control".len());
        out += &format!(
            "  {:<width$}{:>14}{:>14}\n",
            "one control", "degrees per g", "alpha per g"
        );
        for (name, t) in turning {
            out += &format!("  {name:<width$}{:>14.4}{:>14.4}\n", t.deflection, t.alpha);
        }
    }
    if let Some((x, margin)) = found.maneuver {
        let side = if margin < 0.0 { "ahead of" } else { "behind" };
        out += &format!(
            "\n  Maneuver point {x:.6}, {:.2} % of Cref {side} the center of gravity: there a pull-up\n  \
             needs no deflection\n",
            100.0 * margin.abs()
        );
    }
    out
}
