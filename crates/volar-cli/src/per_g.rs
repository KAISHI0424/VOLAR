//! `volar derivs --per-g` (T3943): how far each control turns for one g more
//! in a pull-up, and the maneuver point, from the derivatives of one state.

use serde_json::{Value, json};
use volar_aero::exec::{OperatingPoint, Solution};
use volar_io::avl::AvlFile;
use volar_io::run::mass::MassValues;
use volar_io::run::read::RunTables;
use volar_io::run::tables::Parameter;

use crate::derivs_json::{Derivs, stability_parts};
use crate::modes_json::number;

/// What one g more in a steady pull-up asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pull {
    /// The lift coefficient that carries the weight once more.
    pub cl: f64,
    /// The pitch rate `qc/2V` of one g more.
    pub rate: f64,
}

/// The [`Pull`] of run case `case` (from 1) of `tables`: its own speed, and its
/// mass, gravity and density, else the mass file's
/// ([`crate::trim_edit::load_factor_lacks`] says which of them is missing).
#[must_use]
pub fn pull(file: &AvlFile, tables: &RunTables, case: usize, mass: &MassValues) -> Pull {
    let of = |p: Parameter| tables.parval[case - 1][p as usize];
    let or = |p: Parameter, file: f64| if of(p) > 0.0 { of(p) } else { file };
    let refs = volar_aero::references(&file.header);
    let unit = mass.length_unit;
    let speed = of(Parameter::Velocity);
    let gravity = or(Parameter::Gravity, mass.gravity);
    let density = or(Parameter::Density, mass.density);
    let weight = or(Parameter::Mass, mass.mass) * gravity;
    Pull {
        cl: 2.0 * weight / (density * speed * speed * refs.sref * unit * unit),
        rate: gravity * refs.cref * unit / (2.0 * speed * speed),
    }
}

/// How a control and the angle of attack change for one g more, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub deflection: f64,
    pub alpha: f64,
}

/// What [`per_g`] finds.
#[derive(Debug, Clone, PartialEq)]
pub struct PerG {
    pub pull: Pull,
    /// Each control's, in the `.avl` file's order; `None` for one that turns no
    /// pitching moment.
    pub controls: Vec<Option<Turn>>,
    /// The x of the center of gravity at which a pull-up needs no deflection, in
    /// the `.avl` file's lengths, and how far the case's own is ahead of it, over
    /// `Cref`; `None` without a lift slope.
    pub maneuver: Option<(f64, f64)>,
}

/// What is left of a slope and counts as none: round-off.
const NO_SLOPE: f64 = 1e-9;

/// One g more by the derivatives of the case solved at `point`: the lift gives
/// `pull.cl` more and the pitching moment stays, at the pitch rate `pull.rate`,
/// `CLa da + CLd dd = cl - CLq rate` and `Cma da + Cmd dd = -Cmq rate`.
///
/// The center of gravity a part `D` of `Cref` farther aft has `Cma + D CLa`,
/// `CLq - 2 D CLa` and `Cmq - 2 D Cma + D (CLq - 2 D CLa)`; where the deflection
/// is zero all other terms with `D` cancel. This takes the lift for the force
/// across the airplane's x axis, as AVL's `Xnp` does.
#[must_use]
pub fn per_g(file: &AvlFile, point: &OperatingPoint, solution: &Solution, pull: Pull) -> PerG {
    let header = &file.header;
    let d = stability_parts(header, Derivs::Stability, point, &solution.totals);
    let (cl, cm) = (&d.forces.cl, &d.moments.cm);
    let lift = pull.cl - cl.q * pull.rate;
    let moment = -cm.q * pull.rate;
    let needed = cl.alpha * moment - cm.alpha * lift;
    let controls = (d.controls.iter())
        .map(|c| {
            let power = cl.alpha * c.pitch - cm.alpha * c.cl;
            (power.abs() > NO_SLOPE).then(|| Turn {
                deflection: needed / power,
                alpha: ((c.pitch * lift - c.cl * moment) / power).to_degrees(),
            })
        })
        .collect();
    let maneuver = (cl.alpha.abs() > NO_SLOPE).then(|| {
        let margin = needed / (cl.alpha * pull.cl);
        let cref = volar_aero::references(header).cref;
        (point.xyz_ref[0] + margin * cref, margin)
    });
    PerG {
        pull,
        controls,
        maneuver,
    }
}

/// [`per_g`] as the case's `per_g`.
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

/// [`per_g`] as text, under the listing of run case `case`.
#[must_use]
pub fn text(case: usize, file: &AvlFile, found: &PerG) -> String {
    let mut out = format!(
        " {}\n One g more in a pull-up from run case {case}: CL {:.6} and qc/2V {:.7} more, by the\n \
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
