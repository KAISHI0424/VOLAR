//! One g more in a steady pull-up (T3943, T3944): how far each control turns for
//! it, and the maneuver point, from the derivatives of one solved state.
//! `volar derivs --per-g` and a sweep's `per_g(CONTROL)`, `maneuver_point` and
//! `maneuver_margin` columns have both.

use volar_io::avl::Header;
use volar_io::run::pull_up::PullUp;

use crate::dermats::{
    force_derivatives, moment_derivatives, stability_rates, variable_derivatives,
};
use crate::exec::{AxisOptions, OperatingPoint, Solution};

/// What one g more in a steady pull-up asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pull {
    /// The lift coefficient that carries the weight once more.
    pub cl: f64,
    /// The pitch rate `qc/2V` of one g more.
    pub rate: f64,
}

impl Pull {
    /// The pull-up `of` an airplane with the reference area and chord of
    /// `header`.
    #[must_use]
    pub fn new(of: &PullUp, header: &Header) -> Self {
        let refs = crate::exec::references(header);
        let (unit, speed) = (of.length_unit, of.velocity);
        let weight = of.mass * of.gravity;
        Self {
            cl: 2.0 * weight / (of.density * speed * speed * refs.sref * unit * unit),
            rate: of.gravity * refs.cref * unit / (2.0 * speed * speed),
        }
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
    /// Each control's, in the `.avl` file's order; `None` for one that turns
    /// no pitching moment, or next to none.
    pub controls: Vec<Option<Turn>>,
    /// The x of the center of gravity at which a pull-up needs no deflection, in
    /// the `.avl` file's lengths, and how far the state's own is ahead of it, over
    /// `Cref`; `None` without a lift slope.
    pub maneuver: Option<(f64, f64)>,
}

/// What is left of a slope and counts as none: round-off.
const NO_SLOPE: f64 = 1e-9;

/// The most degrees that a control turns for a maneuver margin of a whole `Cref`.
/// One that would need more turns next to no pitching moment, such as the rudder
/// of an airplane in a banked turn.
const MOST_TURN: f64 = 1000.0;

/// One g more by the derivatives of the `solution` at `point`: the lift gives
/// `pull.cl` more and the pitching moment stays, at the pitch rate `pull.rate`,
/// `CLa da + CLd dd = cl - CLq rate` and `Cma da + Cmd dd = -Cmq rate`.
///
/// The center of gravity a part `D` of `Cref` farther aft has `Cma + D CLa`,
/// `CLq - 2 D CLa` and `Cmq - 2 D Cma + D (CLq - 2 D CLa)`; where the deflection
/// is zero all other terms with `D` cancel. This takes the lift for the force
/// across the airplane's x axis, as AVL's `Xnp` does.
#[must_use]
pub fn per_g(header: &Header, point: &OperatingPoint, solution: &Solution, pull: Pull) -> PerG {
    let refs = crate::exec::references(header);
    // Nothing of a pull-up depends on which way x and z point.
    let dir = AxisOptions::default().dir();
    let (totals, alpha) = (&solution.totals, point.alpha);
    let fs = crate::vinfab(alpha, point.beta);
    let rates = stability_rates(point.wrot, alpha, dir);
    let cl = force_derivatives(totals, &fs, &rates, refs).cl;
    let cm = moment_derivatives(totals, &fs, &rates, alpha, dir, refs).cm;
    let lift = pull.cl - cl.q * pull.rate;
    let moment = -cm.q * pull.rate;
    let needed = cl.alpha * moment - cm.alpha * lift;
    let controls = (variable_derivatives(totals, alpha, dir).0.iter())
        .map(|c| {
            let power = cl.alpha * c.pitch - cm.alpha * c.cl;
            let enough = (cl.alpha * pull.cl).abs() <= MOST_TURN * power.abs();
            (power.abs() > NO_SLOPE && enough).then(|| Turn {
                deflection: needed / power,
                alpha: ((c.pitch * lift - c.cl * moment) / power).to_degrees(),
            })
        })
        .collect();
    let maneuver = (cl.alpha.abs() > NO_SLOPE).then(|| {
        let margin = needed / (cl.alpha * pull.cl);
        (point.xyz_ref[0] + margin * refs.cref, margin)
    });
    PerG {
        pull,
        controls,
        maneuver,
    }
}
