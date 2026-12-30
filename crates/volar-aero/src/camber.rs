//! The section moment the lattice gives an airfoil's camber line (VOLAR's
//! own, T3171; not in AVL), which a section polar's measured `cm` replaces.
//!
//! The lattice carries a cambered airfoil through the slopes of its camber
//! line at the control points, so the strip's loads already hold the moment
//! of that camber. A polar measured on the airfoil holds it too.
//! [`camber_moment`] is the part to take out for the camber to count once;
//! What the lattice gives a flat section of the same strip (the planform's
//! own chordwise loading, deflected controls, the pitch rate) stays, since
//! a polar of the undeflected section in steady flow knows none of it;
//! [`control_moment`] is the deflected controls' part.

use volar_geom::mesh::{Mesh, VortexElement};
use volar_math::Portable;

/// The pitching moment coefficient about the quarter chord (nose up, on the
/// strip's streamwise chord) that the slopes of strip `j`'s camber line
/// give the lattice in an unbounded wing of the strip's quarter-chord sweep
/// `tan L`, at the Prandtl-Glauert factor `beta = sqrt(1 - M^2)`: the
/// strip's own vortices and control points in plane flow, times
/// `1 / sqrt(beta^2 + tan^2 L)` (`cos L` at Mach 0). 0 for a strip without
/// camber, one outside the fluid and one that doesn't see the freestream
/// (`NOALBE`).
///
/// # Panics
/// If `mesh` has no strip `j`.
#[must_use]
pub fn camber_moment(mesh: &Mesh, j: usize, beta: f64) -> f64 {
    let strip = &mesh.strips[j];
    // A control point's normal leans by the incidence less the camber's
    // angle; the flow through it is the tangent of that lean.
    let flat = strip.incidence.ptan();
    let lean = |slope: f64| (strip.incidence - slope.patan()).ptan() - flat;
    plane_moment(mesh, j, beta, |v| lean(v.slope_control))
}

/// The same moment coefficient (T3184) of the control deflections `delcon`
/// (degrees, one per control variable) on strip `j`: of the control points'
/// normals turned about their hinge axes, linear in the deflections as the
/// lattice has them. A control whose deflection is 0 or that doesn't move
/// the strip adds nothing.
///
/// # Panics
/// If `mesh` has no strip `j`, or `delcon` fewer values than the mesh has
/// control variables.
#[must_use]
pub fn control_moment(mesh: &Mesh, j: usize, beta: f64, delcon: &[f64]) -> f64 {
    let strip = &mesh.strips[j];
    let (up_y, up_z) = (strip.trefftz_normal_y, strip.trefftz_normal_z);
    plane_moment(mesh, j, beta, |v| {
        let turned = v.normal_control_d.iter().enumerate();
        let x: f64 = turned.map(|(n, d)| delcon[n] * d.x).sum();
        let n = v.normal_control;
        x / (n.y * up_y + n.z * up_z)
    })
}

/// [`control_moment`] of controls turned by their whole angles (T3746): of
/// the control points' normals of `turned` beside those of `still`, the same
/// mesh without the deflections (`Mesh::set_deflections` gives both). The
/// flow through a control point is the tangent of its normal's lean, as in
/// [`camber_moment`]. Equal normals give 0.
///
/// # Panics
/// If either mesh has no strip `j`.
#[must_use]
pub fn turned_moment((still, turned): (&Mesh, &Mesh), j: usize, beta: f64) -> f64 {
    let strip = &still.strips[j];
    let (up_y, up_z) = (strip.trefftz_normal_y, strip.trefftz_normal_z);
    let lean = |v: &VortexElement| {
        let n = v.normal_control;
        n.x / (n.y * up_y + n.z * up_z)
    };
    let first = strip.first_vortex;
    let vortices = still.vortices[first..]
        .iter()
        .zip(&turned.vortices[first..]);
    let through = vortices.take(strip.n_vortices);
    let through: Vec<f64> = through.map(|(a, b)| lean(b) - lean(a)).collect();
    held_moment(still, j, beta, &through)
}

/// The moment coefficient of strip `j`'s vortices in plane flow that hold
/// the flow `through` at their control points; 0 when there is none, and
/// for a strip without flow tangency or freestream.
fn plane_moment(mesh: &Mesh, j: usize, beta: f64, through: impl Fn(&VortexElement) -> f64) -> f64 {
    let strip = &mesh.strips[j];
    let vortices = &mesh.vortices[strip.first_vortex..][..strip.n_vortices];
    let through: Vec<f64> = vortices.iter().map(through).collect();
    held_moment(mesh, j, beta, &through)
}

/// [`plane_moment`] with the flow at each control point at hand.
fn held_moment(mesh: &Mesh, j: usize, beta: f64, through: &[f64]) -> f64 {
    let strip = &mesh.strips[j];
    let vortices = &mesh.vortices[strip.first_vortex..][..strip.n_vortices];
    if through.iter().all(|t| *t == 0.0)
        || !vortices
            .iter()
            .all(|v| v.enforce_flow_tangency && v.sees_freestream)
    {
        return 0.0;
    }
    let at = |x: f64| (x - strip.le.x) / strip.chord;
    let rows: Vec<f64> = vortices
        .iter()
        .flat_map(|c| {
            vortices.iter().map(move |v| {
                let dx = at(c.control_point.x) - at(v.center.x);
                1.0 / (2.0 * std::f64::consts::PI * dx)
            })
        })
        .collect();
    let Ok(gamma) = crate::linsolve::Lu::solve_once(&rows, through) else {
        return 0.0;
    };
    let sweep = crate::compress::quarter_chord_sweep(strip).ptan();
    let cm: f64 = vortices
        .iter()
        .zip(&gamma)
        .map(|(v, g)| -2.0 * g * (at(v.center.x) - 0.25))
        .sum();
    cm / (beta * beta + sweep * sweep).sqrt()
}
