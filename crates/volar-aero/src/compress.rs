//! Compressibility estimates for the strips (VOLAR's own, not in AVL;
//! improvement plan C2): the critical Mach number from Korn's equation
//! with simple sweep theory, as Mason gives it (W. H. Mason, *Analytic
//! Models for Technology Integration in Aircraft Design*, AIAA 90-3262,
//! 1990, after D. Korn, 1975):
//!
//! ```text
//! M_dd = kappa / cos L - (t/c) / cos^2 L - cl / (10 cos^3 L)
//! M_cr = M_dd - (0.1 / 80)^(1/3)
//! ```
//!
//! with `L` the sweep of the quarter-chord line, `t/c` and `cl` normal to
//! the freestream as the strip has them, and `kappa` the airfoil
//! technology factor (0.87 for a conventional section, 0.95 for a
//! supercritical one). The second line is Lock's empirical drag rise
//! `cd = 20 (M - M_cr)^4` solved for the point where `d cd / dM = 0.1`.
//!
//! And the Karman-Tsien rule (plan C1, an option for the polar lookup):
//! an incompressible coefficient `c0` becomes
//! `c = c0 / (beta + M^2 / (1 + beta) * c0 / 2)` at Mach `M`, with
//! `beta = sqrt(1 - M^2)`. [`lookup_karman_tsien`] reads section polars
//! measured at Mach 0: it takes the solve's (compressible) cl back to the
//! table's cl0, looks cd and cm up there, and gives cm at Mach `M`.

use volar_geom::mesh::{Mesh, Strip};
use volar_io::polar::PolarSet;
use volar_math::Portable;

use crate::polar::SectionPolar;

/// Korn's technology factor of a conventional (NACA 6-series) section.
pub const KAPPA_CONVENTIONAL: f64 = 0.87;

/// Korn's technology factor of a supercritical section.
pub const KAPPA_SUPERCRITICAL: f64 = 0.95;

/// `M_dd - M_cr`: `(0.1 / 80)^(1/3)` from Lock's drag rise.
#[must_use]
pub fn drag_rise_offset() -> f64 {
    (0.1f64 / 80.0).pcbrt()
}

/// Korn's drag-divergence Mach number with sweep `sweep` (radians) for a
/// section of thickness ratio `t_over_c` at lift coefficient `cl` and
/// technology factor `kappa`.
#[must_use]
pub fn drag_divergence_mach(cl: f64, t_over_c: f64, sweep: f64, kappa: f64) -> f64 {
    let c = sweep.pcos();
    kappa / c - t_over_c / (c * c) - cl / (10.0 * c * c * c)
}

/// The critical Mach number: [`drag_divergence_mach`] less
/// [`drag_rise_offset`].
#[must_use]
pub fn critical_mach(cl: f64, t_over_c: f64, sweep: f64, kappa: f64) -> f64 {
    drag_divergence_mach(cl, t_over_c, sweep, kappa) - drag_rise_offset()
}

/// Lock's drag-rise factor: `cd = LOCK_FACTOR (M - M_cr)^4` above the
/// critical Mach number.
pub const LOCK_FACTOR: f64 = 20.0;

/// Lock's wave drag (plan C4, an estimate): `20 (M - M_cr)^4` per unit
/// chord when `mach` is above `mcr`, exactly 0 at and below it.
#[must_use]
pub fn lock_wave_drag(mach: f64, mcr: f64) -> f64 {
    if mach > mcr {
        LOCK_FACTOR * (mach - mcr).powi(4)
    } else {
        0.0
    }
}

/// [`lock_wave_drag`] of every strip of `mesh` at the freestream Mach
/// number `mach`, its critical Mach number from [`strip_critical_machs`]
/// (`cl[j]`, `t_over_c[j]`, one `kappa`).
///
/// # Panics
/// If `cl` or `t_over_c` does not hold one value per strip.
#[must_use]
pub fn strip_wave_drags(
    mesh: &Mesh,
    cl: &[f64],
    t_over_c: &[f64],
    kappa: f64,
    mach: f64,
) -> Vec<f64> {
    strip_critical_machs(mesh, cl, t_over_c, kappa)
        .into_iter()
        .map(|mcr| lock_wave_drag(mach, mcr))
        .collect()
}

/// The size of the sweep (radians, 0 to pi/2; Korn's equation takes
/// only its cosine, so aft and forward sweep are alike) of `strip`'s
/// quarter-chord line, from its two edges: the angle between the line
/// from one edge's quarter chord to the other's and the y-z plane. A
/// YDUPLICATE image has the sweep of its original. 0 for a strip of zero
/// width.
#[must_use]
pub fn quarter_chord_sweep(strip: &Strip) -> f64 {
    let x1 = strip.le_left.x + 0.25 * strip.chord_left;
    let x2 = strip.le_right.x + 0.25 * strip.chord_right;
    let dy = strip.le_right.y - strip.le_left.y;
    let dz = strip.le_right.z - strip.le_left.z;
    let span = dy.phypot(dz);
    if span == 0.0 {
        return 0.0;
    }
    (x2 - x1).abs().patan2(span)
}

/// [`critical_mach`] of every strip of `mesh` at its lift coefficient
/// `cl[j]` and thickness ratio `t_over_c[j]`, with the strip's
/// [`quarter_chord_sweep`] and one `kappa`.
///
/// # Panics
/// If `cl` or `t_over_c` does not hold one value per strip.
#[must_use]
pub fn strip_critical_machs(mesh: &Mesh, cl: &[f64], t_over_c: &[f64], kappa: f64) -> Vec<f64> {
    assert_eq!(cl.len(), mesh.strips.len(), "one cl per strip");
    assert_eq!(t_over_c.len(), mesh.strips.len(), "one t/c per strip");
    mesh.strips
        .iter()
        .zip(cl.iter().zip(t_over_c))
        .map(|(s, (&c, &t))| critical_mach(c, t, quarter_chord_sweep(s), kappa))
        .collect()
}

/// One strip's critical Mach number and what it comes from
/// ([`strip_critical_rows`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripCritical {
    /// The lift coefficient given for the strip.
    pub cl: f64,
    /// Its thickness ratio.
    pub thickness_ratio: f64,
    /// Its [`quarter_chord_sweep`], radians.
    pub sweep: f64,
    /// Its [`critical_mach`].
    pub mach: f64,
}

/// [`strip_critical_machs`] with each strip's inputs beside its value, for
/// a table.
///
/// # Panics
/// If `cl` or `t_over_c` does not hold one value per strip.
#[must_use]
pub fn strip_critical_rows(
    mesh: &Mesh,
    cl: &[f64],
    t_over_c: &[f64],
    kappa: f64,
) -> Vec<StripCritical> {
    strip_critical_machs(mesh, cl, t_over_c, kappa)
        .into_iter()
        .enumerate()
        .map(|(j, mach)| StripCritical {
            cl: cl[j],
            thickness_ratio: t_over_c[j],
            sweep: quarter_chord_sweep(&mesh.strips[j]),
            mach,
        })
        .collect()
}

/// [`strip_critical_rows`] at a solved state: each strip's cl from the
/// spanloading (FS's `cl`).
///
/// # Panics
/// If `t_over_c` does not hold one value per strip.
#[must_use]
pub fn state_critical_rows(
    mesh: &Mesh,
    point: &crate::OperatingPoint,
    solution: &crate::Solution,
    t_over_c: &[f64],
    kappa: f64,
) -> Vec<StripCritical> {
    let cl: Vec<f64> = crate::outsurf::spanload_rows(mesh, solution, point.xyz_ref)
        .iter()
        .map(|r| r.cl)
        .collect();
    strip_critical_rows(mesh, &cl, t_over_c, kappa)
}

/// A section's thickness ratio for [`critical_mach`]: the largest of its
/// shape's full thicknesses (`TASEC`, as a fraction of chord); 0 for a
/// flat section.
#[must_use]
pub fn section_thickness_ratio(shape: &volar_geom::section::SectionShape) -> f64 {
    shape.thickness.iter().copied().fold(0.0, f64::max)
}

/// Every strip's thickness ratio, in the mesh's strip order (an image
/// strip has its surface's): its two sections'
/// [`section_thickness_ratio`]s blended with AVL's `CDCL` weights,
/// `(1 - frac) left + frac right` ([`crate::polar::strip_weights`]), the
/// shapes read from the file's folder `dir` as AVL reads them
/// ([`volar_geom::section::section_shape`]).
///
/// # Errors
/// The first section whose shape AVL does not take, in the loader's words, or
/// AVL's stop on the spanwise spacing, as a message.
pub fn strip_thickness_ratios(
    file: &volar_io::avl::AvlFile,
    dir: &std::path::Path,
) -> Result<Vec<f64>, String> {
    let mut ratios: Vec<Vec<f64>> = Vec::with_capacity(file.surfaces.len());
    for surface in &file.surfaces {
        let mut r = Vec::with_capacity(surface.sections.len());
        for (k, section) in surface.sections.iter().enumerate() {
            let shape = volar_geom::section::section_shape(section, dir)
                .map_err(|e| format!("surface {} section {}: {e}", surface.name.trim(), k + 1))?;
            r.push(section_thickness_ratio(&shape));
        }
        ratios.push(r);
    }
    let weights = crate::polar::strip_weights(file)
        .map_err(|e| format!("spanwise spacing stops at section {}", e.section))?;
    Ok(weights
        .iter()
        .map(|w| {
            let r = &ratios[w.surface];
            (1.0 - w.frac) * r[w.section] + w.frac * r[w.section + 1]
        })
        .collect())
}

/// `beta` and `M^2 / (1 + beta)` of the Karman-Tsien rule.
fn kt_factors(mach: f64) -> (f64, f64) {
    let beta = (1.0 - mach * mach).sqrt();
    (beta, mach * mach / (1.0 + beta))
}

/// The Karman-Tsien rule: the coefficient `c0` at Mach 0 becomes this at
/// Mach `mach` (below 1). At Mach 0 it is `c0` bit for bit.
#[must_use]
pub fn karman_tsien(c0: f64, mach: f64) -> f64 {
    let (beta, k) = kt_factors(mach);
    c0 / (beta + k * c0 / 2.0)
}

/// `d karman_tsien / d c0` at `c0`.
#[must_use]
pub fn karman_tsien_slope(c0: f64, mach: f64) -> f64 {
    let (beta, k) = kt_factors(mach);
    let d = beta + k * c0 / 2.0;
    beta / (d * d)
}

/// The inverse of [`karman_tsien`]: the Mach-0 coefficient whose value at
/// Mach `mach` is `c`, `c beta / (1 - c M^2 / (2 (1 + beta)))`. At Mach 0
/// it is `c` bit for bit.
#[must_use]
pub fn karman_tsien_inverse(c: f64, mach: f64) -> f64 {
    let (beta, k) = kt_factors(mach);
    c * beta / (1.0 - c * k / 2.0)
}

/// A section polar measured at Mach 0 at Mach `mach` by the Karman-Tsien
/// rule, row by row (T2711): lift and moment by [`karman_tsien`], drag and
/// the angles as they are, as [`lookup_karman_tsien`] reads it. At Mach 0
/// its numbers bit for bit. `None` when a row's lift or moment is so
/// negative that the rule turns its sign (`c0 <= -2 beta / k`, about -5.0 at
/// Mach 0.7).
#[must_use]
pub fn karman_tsien_polar(set: &PolarSet, mach: f64) -> Option<PolarSet> {
    let (beta, k) = kt_factors(mach);
    let rule = |v: &[f64]| -> Option<Vec<f64>> {
        let at = |&c: &f64| (beta + k * c / 2.0 > 0.0).then(|| karman_tsien(c, mach));
        v.iter().map(at).collect()
    };
    Some(PolarSet {
        mach,
        cl: rule(&set.cl)?,
        cm: rule(&set.cm)?,
        ..set.clone()
    })
}

/// [`crate::polar::lookup`] of section polars measured at Mach 0, with
/// the Karman-Tsien rule (plan C1, VOLAR's own option): the lookup is at
/// the Mach-0 lift `cl0 = karman_tsien_inverse(cl, mach)` and Mach 0 of
/// `table`; cd is the table's at `cl0` (the rule leaves drag alone), cm
/// is `karman_tsien(cm0, mach)`, and the slopes follow by the chain rule
/// (`dcl0/dcl` is `1 / karman_tsien_slope(cl0)`). At Mach 0 it equals
/// `lookup(table, cl, reynolds, 0.0)` bit for bit.
///
/// # Panics
/// As [`crate::polar::lookup`].
#[must_use]
pub fn lookup_karman_tsien(table: &[PolarSet], cl: f64, reynolds: f64, mach: f64) -> SectionPolar {
    let cl0 = karman_tsien_inverse(cl, mach);
    let p = crate::polar::lookup(table, cl0, reynolds, 0.0);
    if mach == 0.0 {
        return p;
    }
    let dcl0 = 1.0 / karman_tsien_slope(cl0, mach);
    SectionPolar {
        cd: p.cd,
        cm: karman_tsien(p.cm, mach),
        dcd_dcl: p.dcd_dcl * dcl0,
        dcm_dcl: karman_tsien_slope(p.cm, mach) * p.dcm_dcl * dcl0,
        clamped: p.clamped,
    }
}
