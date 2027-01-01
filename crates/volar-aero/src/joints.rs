//! T3963: where one surface goes on along the span of another, and what it
//! hands over there.
//!
//! AVL's `VM` curves ([`crate::shear_bending`]) start at each surface's own
//! tip with nothing, so a wing that a file has in two panels, as AVL's sample
//! supra.avl has, gets two curves: the inner one leaves out what the outer
//! panel hands over at the joint, and its root has too small a bending moment.

use volar_geom::Vec3;
use volar_geom::mesh::{Mesh, Strip, Surface};

use crate::getvm::SurfaceShear;
use crate::sfforc::References;

/// How near the two ends must lie, over `Bref`.
const APART: f64 = 1e-6;

/// The least cosine of the angle between the panels: 10 degrees. Past it, as
/// at a winglet, a moment doesn't go over as it is.
const STRAIGHT: f64 = 0.984_807_753_012_208;

/// One place where a surface goes on from the tip of another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joint {
    /// The inner surface, by its index in [`Mesh::surfaces`].
    pub inner: usize,
    /// The surface whose root lies on that one's tip.
    pub outer: usize,
    /// `2Y/Bref` of the joint.
    pub y: f64,
    /// `Vz/(q*Sref)` that the outer surface hands over, with what it gets at a
    /// joint of its own.
    pub shear: f64,
    /// `Mx/(q*Bref*Sref)` of it, with AVL's sign: negative on the left half
    /// for an upward load.
    pub moment: f64,
    /// The shear at the inner surface's root with what the joint hands over.
    pub root_shear: f64,
    /// The bending moment there: the inner surface's own, the one handed over,
    /// and the shear handed over times the length between.
    pub root_moment: f64,
}

/// The joints of `mesh`'s surfaces, by the inner surface, with the loads of
/// `curves`, [`crate::shear_bending`]'s for the same `refs`.
///
/// A surface goes on from another when its root edge (the leading edge's y and
/// z) lies on the other's tip edge and the two stand within 10 degrees there,
/// and no third surface starts or ends at that place.
///
/// # Panics
/// If `curves` does not hold one curve per surface.
#[must_use]
pub fn joints(mesh: &Mesh, curves: &[SurfaceShear], refs: References) -> Vec<Joint> {
    assert_eq!(curves.len(), mesh.surfaces.len(), "one curve per surface");
    let n = curves.len();
    let on = |a: usize, b: usize| {
        let ((_, tip, last), (root, _, _)) = (ends(mesh, a), ends(mesh, b));
        let first = &mesh.strips[mesh.surfaces[b].first_strip];
        let near = APART * refs.bref.abs();
        a != b
            && (tip.y - root.y).abs() <= near
            && (tip.z - root.z).abs() <= near
            && last.trefftz_normal_y * first.trefftz_normal_y
                + last.trefftz_normal_z * first.trefftz_normal_z
                >= STRAIGHT
    };
    // The one surface that goes on from each, where nothing else meets there.
    let next: Vec<Option<usize>> = (0..n)
        .map(|a| {
            let mut after = (0..n).filter(|&b| on(a, b));
            let b = after.next()?;
            let alone = after.next().is_none() && (0..n).filter(|&c| on(c, b)).count() == 1;
            alone.then_some(b)
        })
        .collect();
    (0..n)
        .filter_map(|inner| {
            // From the tip of the last panel to this one's root. A ring of
            // surfaces has no such tip.
            let mut chain = vec![inner];
            while let Some(b) = next[chain[chain.len() - 1]] {
                if chain.contains(&b) {
                    return None;
                }
                chain.push(b);
            }
            let outer = *chain.get(1)?;
            let (mut shear, mut moment) = (0.0, 0.0);
            let mut handed = (0.0, 0.0);
            for &k in chain.iter().rev() {
                handed = (shear, moment);
                let strips = mesh.surface_strips(k);
                let along: f64 = mesh.strips[strips].iter().map(|s| s.width).sum();
                let root = &curves[k].root;
                moment += curves[k].side() * root.moment + shear * along / refs.bref;
                shear += root.shear;
            }
            let side = curves[inner].side();
            Some(Joint {
                inner,
                outer,
                y: curves[outer].root.y,
                shear: handed.0,
                moment: side * handed.1,
                root_shear: shear,
                root_moment: side * moment,
            })
        })
        .collect()
}

/// The leading edge at the root and at the tip of surface `k`, and its last
/// strip.
fn ends(mesh: &Mesh, k: usize) -> (Vec3, Vec3, &Strip) {
    let surface: &Surface = &mesh.surfaces[k];
    let strips = &mesh.strips[mesh.surface_strips(k)];
    let (first, last) = (&strips[0], &strips[strips.len() - 1]);
    if surface.reflected {
        (first.le_right, last.le_left, last)
    } else {
        (first.le_left, last.le_right, last)
    }
}
