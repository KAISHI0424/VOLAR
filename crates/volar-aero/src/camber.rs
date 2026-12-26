//! The section moment the lattice gives an airfoil's camber line (VOLAR's
//! own, T3171; not in AVL), which a section polar's measured `cm` replaces.
//!
//! The lattice carries a cambered airfoil through the slopes of its camber
//! line at the control points, so the strip's loads already hold the moment
//! of that camber. A polar measured on the airfoil holds it too.
//! [`camber_moment`] is the part to take out for the camber to count once;
//! what the lattice gives a flat section of the same strip (the planform's
//! own chordwise loading, deflected controls, the pitch rate) stays, since
//! a polar of the undeflected section in steady flow knows none of it.

use volar_geom::mesh::Mesh;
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
    let vortices = &mesh.vortices[strip.first_vortex..][..strip.n_vortices];
    if vortices.iter().all(|v| v.slope_control == 0.0)
        || !vortices
            .iter()
            .all(|v| v.enforce_flow_tangency && v.sees_freestream)
    {
        return 0.0;
    }
    let at = |x: f64| (x - strip.le.x) / strip.chord;
    // A control point's normal leans by the incidence less the camber's
    // angle; the flow through it is the tangent of that lean.
    let flat = strip.incidence.ptan();
    let lean = |slope: f64| (strip.incidence - slope.patan()).ptan() - flat;
    let rows: Vec<f64> = vortices
        .iter()
        .flat_map(|c| {
            vortices.iter().map(move |v| {
                let dx = at(c.control_point.x) - at(v.center.x);
                1.0 / (2.0 * std::f64::consts::PI * dx)
            })
        })
        .collect();
    let through: Vec<f64> = vortices.iter().map(|c| lean(c.slope_control)).collect();
    let Ok(gamma) = crate::linsolve::Lu::solve_once(&rows, &through) else {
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
