//! Apparent (added) mass and inertia of the lifting surfaces, for unit air
//! density (AVL's `APPGET`).
//!
//! Each strip acts as a flat plate moving along its normal `(0, ENSY, ENSZ)`:
//! its apparent mass is that of the circle on the chord perpendicular to the
//! mid-chord spanwise line, `pi/4 c_perp` per unit span, times the strip
//! area. The inertia sums the mass about the strip's half-chord point
//! (`r x n`) and the plate's own pitching inertia `pi/4 c_perp^3 / 64` about
//! the spanwise axis. Image strips count like any other strip.

use crate::Vec3;
use crate::mesh::{Mesh, Strip};
use volar_math::Portable;

/// Apparent mass and inertia sums for unit air density (`AMASS`, `AINER`),
/// already scaled by `UNITL**3` and `UNITL**5`. Indices are body axes
/// `[k][l]` (x aft, y right, z up), as AVL's `AMASS(K,L)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ApparentMass {
    /// Apparent mass tensor divided by air density (`AMASS`).
    pub mass: [[f64; 3]; 3],
    /// Apparent inertia tensor divided by air density (`AINER`).
    pub inertia: [[f64; 3]; 3],
}

impl ApparentMass {
    /// AVL's `AMASS` and `AINER` without a mass file (`MASINI`): `APPGET`
    /// runs only after a mass file was read, so the apparent mass stays
    /// zero (T3130).
    // Ported from AVL 3.52 amass.f: MASINI
    pub const ZERO: Self = Self {
        mass: [[0.0; 3]; 3],
        inertia: [[0.0; 3]; 3],
    };

    /// The apparent mass AVL's start-up leaves: [`apparent_mass`] with the
    /// mass file's length unit, or [`ApparentMass::ZERO`] for `None` (no
    /// mass file).
    // Ported from AVL 3.52 avl.f: AVL (start-up: MASGET, then APPGET or MASINI)
    #[must_use]
    pub fn at_start_up(mesh: &Mesh, unitl: Option<f64>) -> Self {
        unitl.map_or(Self::ZERO, |u| apparent_mass(mesh, u))
    }
}

/// `x**3` as gfortran evaluates it (`(x*x)*x`).
fn pow3(x: f64) -> f64 {
    x * x * x
}

/// `x**5` as gfortran evaluates it (`((x*x)*x)*(x*x)`).
fn pow5(x: f64) -> f64 {
    (x * x * x) * (x * x)
}

/// The apparent mass and inertia of `mesh`'s strips for unit air density,
/// with the length unit `unitl` (`UNITL`, 1 when no mass file sets it).
/// A strip whose edges have the same leading edge and chord keeps its
/// unnormalised (zero) spanwise vector, as AVL does; zero-width strips
/// (NaN width and chord, see `Mesh`) make every sum NaN, as in AVL.
// Ported from AVL 3.52 amass.f: APPGET
pub fn apparent_mass(mesh: &Mesh, unitl: f64) -> ApparentMass {
    apparent_mass_about(mesh, unitl, Vec3::ZERO)
}

/// [`apparent_mass`] with the inertia about the point `about` (geometry
/// units) instead of the `.avl` file's origin (T2822, not in AVL): about an
/// airplane's CG it goes with the airplane's own inertia, wherever the file
/// puts its origin.
///
/// # Example
/// ```
/// use volar_geom::{Vec3, apparent, input, mesh::Mesh};
/// let text = b"t\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nw\n4 1 4 1\n\
///              SECTION\n9 0 0 1 0\nSECTION\n9 1 0 1 0\n";
/// let dir = std::path::Path::new("");
/// let mesh = Mesh::from_avl(&input::load_avl_bytes(text, dir).unwrap(), dir, false).unwrap();
/// // The plate's half chord is at x = 9.5: about it, only its own inertia.
/// let far = apparent::apparent_mass(&mesh, 1.0);
/// let near = apparent::apparent_mass_about(&mesh, 1.0, Vec3::new(9.5, 0.5, 0.0));
/// assert_eq!(near.mass, far.mass);
/// let arm = 9.5 * 9.5 * far.mass[2][2];
/// assert!((far.inertia[1][1] - near.inertia[1][1] - arm).abs() < 1e-12 * arm);
/// ```
pub fn apparent_mass_about(mesh: &Mesh, unitl: f64, about: Vec3) -> ApparentMass {
    of_strips(&mesh.strips, unitl, about)
}

/// The share of each surface of the `.avl` file in [`apparent_mass`]
/// (T3117, not in AVL): its strips and its `YDUPLICATE` image's, under its
/// name, in the file's order. They add up to the whole.
#[must_use]
pub fn apparent_mass_by_surface(mesh: &Mesh, unitl: f64) -> Vec<(String, ApparentMass)> {
    let mut shares = Vec::new();
    let mut k = 0;
    while k < mesh.surfaces.len() {
        let mut strips = mesh.surface_strips(k);
        let name = mesh.surfaces[k].name.clone();
        k += 1;
        while mesh.surfaces.get(k).is_some_and(|s| s.reflected) {
            strips.end = mesh.surface_strips(k).end;
            k += 1;
        }
        shares.push((name, of_strips(&mesh.strips[strips], unitl, Vec3::ZERO)));
    }
    shares
}

/// The sums of `strips`, with the inertia about `about`.
fn of_strips(strips: &[Strip], unitl: f64, about: Vec3) -> ApparentMass {
    let pi = 4.0 * 1.0f64.patan();
    let (l3, l5) = (pow3(unitl), pow5(unitl));
    let mut mass = [[0.0; 3]; 3];
    let mut inertia = [[0.0; 3]; 3];
    for s in strips {
        let cr = s.chord;
        let sr = s.chord * s.width;
        let un = [0.0, s.trefftz_normal_y, s.trefftz_normal_z];
        let mut us = [
            s.le_right.x - s.le_left.x + 0.5 * (s.chord_right - s.chord_left),
            s.le_right.y - s.le_left.y,
            s.le_right.z - s.le_left.z,
        ];
        let umag = (us[0] * us[0] + us[1] * us[1] + us[2] * us[2]).sqrt();
        if umag > 0.0 {
            for u in &mut us {
                *u /= umag;
            }
        }
        let rm = Vec3::new(s.le.x + 0.5 * cr, s.le.y, s.le.z) - about;
        let rxun = rm.cross(Vec3::new(un[0], un[1], un[2]));
        let rxun = [rxun.x, rxun.y, rxun.z];
        let cperp = cr * (us[1] * un[2] - us[2] * un[1]);
        let appm = sr * 0.25 * pi * cperp;
        let appi = sr * 0.25 * pi * pow3(cperp) / 64.0;
        for k in 0..3 {
            for l in 0..3 {
                mass[k][l] += appm * un[k] * un[l] * l3;
                inertia[k][l] =
                    inertia[k][l] + appm * rxun[k] * rxun[l] * l5 + appi * us[k] * us[l] * l5;
            }
        }
    }
    ApparentMass { mass, inertia }
}
