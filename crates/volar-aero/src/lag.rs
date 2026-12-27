//! Wake-lag derivatives (improvement plan Wave A, feature A): the pieces
//! that split the lattice's normalwash by the surface that induced it, so
//! a downstream surface can see an upstream surface's downwash one
//! convection time late. VOLAR's own model, not in AVL; every result here
//! is an option on top of AVL's quasi-steady derivatives.

use crate::aic::Aic;
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_math::Portable;

/// The normalwash `aic` and the circulation `gam` give at every control
/// point: row `i` of `AICN` times `gam`, summed in vortex order.
#[must_use]
pub fn normalwash(aic: &Aic, gam: &[f64]) -> Vec<f64> {
    assert_eq!(gam.len(), aic.n, "one circulation per vortex");
    (0..aic.n)
        .map(|i| aic.row(i).iter().zip(gam).map(|(a, g)| a * g).sum())
        .collect()
}

/// [`normalwash`] split by the surface that induced it: entry `[s][i]` is
/// the normalwash at control point `i` from the vortices of surface `s`
/// (`mesh.surfaces[s]`, images and `YDUPLICATE` copies as the mesh holds
/// them). Summed over the surfaces it gives [`normalwash`] to round-off;
/// a mesh of one surface gives it bit for bit.
#[must_use]
pub fn surface_normalwash(mesh: &Mesh, aic: &Aic, gam: &[f64]) -> Vec<Vec<f64>> {
    assert_eq!(gam.len(), aic.n, "one circulation per vortex");
    mesh.surfaces
        .iter()
        .map(|s| {
            let cols = s.first_vortex..s.first_vortex + s.n_span * s.n_chord;
            (0..aic.n)
                .map(|i| {
                    aic.row(i)[cols.clone()]
                        .iter()
                        .zip(&gam[cols.clone()])
                        .map(|(a, g)| a * g)
                        .sum()
                })
                .collect()
        })
        .collect()
}

/// The bodies' part beside [`surface_normalwash`]'s surfaces: the normalwash
/// that the bodies' sources and doublets give at every control point in unit
/// solution `unit` ([`crate::unit::UNITS`]: the freestream along x, y, z,
/// then the rotation about them), from their unit velocities there
/// ([`crate::body_setup::BodyVelocities::at_control`]). With the unit
/// circulation's parts and the onset's own normalwash it sums to zero on
/// every row that holds V.n.
///
/// # Panics
/// If `at_control` does not hold six entries per vortex, or `unit` is not
/// below 6.
#[must_use]
pub fn body_normalwash(mesh: &Mesh, at_control: &[Vec3], unit: usize) -> Vec<f64> {
    let units = crate::unit::UNITS;
    assert!(unit < units, "unit {unit} of {units}");
    assert_eq!(
        at_control.len(),
        mesh.vortices.len() * units,
        "six velocities per vortex"
    );
    let rows = mesh.vortices.iter().zip(at_control.chunks_exact(units));
    rows.map(|(v, w)| w[unit].dot(v.normal_control)).collect()
}

/// The flow through the lattice at a solved state by its source (T3237,
/// [`crate::Prepared::normalwash_parts`]): over the flight speed, per
/// control point along its own normal, so a downwash on a wing is negative.
/// On every row that holds `V.n` the parts sum to zero.
#[derive(Debug, Clone, PartialEq)]
pub struct NormalwashParts {
    /// From the vortices of each surface, as [`surface_normalwash`].
    pub surfaces: Vec<Vec<f64>>,
    /// From the bodies' sources and doublets; zeros without a body.
    pub bodies: Vec<f64>,
    /// From the flight speed and the turn rates.
    pub onset: Vec<f64>,
    /// What the controls and design variables add by turning the normals in
    /// the onset and the bodies' flow (as AVL has it: a straight line in the
    /// deflection, the vortices' own flow along the turned normals left out).
    pub controls: Vec<f64>,
}

impl NormalwashParts {
    /// T3259: the flow that the surface `mesh.surfaces[surface]` gets from the
    /// other surfaces (their `YDUPLICATE` images with them) and the bodies, as
    /// an angle in degrees along its own normal: the average over the chord,
    /// then over the span by strip area. Negative for a downwash. Its own
    /// vortices and image, the flight speed and the turned controls are left
    /// out. `NaN` for a surface without strips.
    ///
    /// # Panics
    /// If the parts are not `mesh`'s.
    #[must_use]
    pub fn from_others(&self, mesh: &Mesh, surface: usize) -> f64 {
        let original = |k: usize| mesh.image_of(k).unwrap_or(k);
        let others = (0..mesh.surfaces.len())
            .filter(|&k| original(k) != original(surface))
            .map(|k| &self.surfaces[k]);
        let lists: Vec<&Vec<f64>> = std::iter::once(&self.bodies).chain(others).collect();
        let (mut sum, mut area) = (0.0, 0.0);
        for strip in &mesh.strips[mesh.surface_strips(surface)] {
            let range = strip.first_vortex..strip.first_vortex + strip.n_vortices;
            let flow = lists.iter().flat_map(|l| &l[range.clone()]);
            let mean = flow.fold(0.0, |s, v| s + v) / strip.n_vortices as f64;
            sum += strip.width * strip.chord * mean;
            area += strip.width * strip.chord;
        }
        (sum / area).to_degrees()
    }
}

/// One upstream-downstream surface pair and its lag distances.
#[derive(Debug, Clone, PartialEq)]
pub struct LagPair {
    /// The upstream surface (index into `mesh.surfaces`).
    pub upstream: usize,
    /// The downstream surface.
    pub downstream: usize,
    /// Row-major, one row per control point of `downstream` and one
    /// column per vortex of `upstream`: how far the control point lies
    /// behind the vortex's bound-leg midpoint in x (`RC(1) - RV(1)`), 0
    /// where it does not lie behind.
    pub distance: Vec<f64>,
}

impl LagPair {
    /// The largest lag of the pair.
    #[must_use]
    pub fn max(&self) -> f64 {
        self.distance.iter().fold(0.0, |m: f64, d| m.max(*d))
    }
}

fn vortices(s: &volar_geom::mesh::Surface) -> std::ops::Range<usize> {
    s.first_vortex..s.first_vortex + s.n_span * s.n_chord
}

/// The lag distances of every surface pair whose downwash arrives late:
/// surfaces `i != j` of different components (`COMPONENT`; a surface and
/// its `YDUPLICATE` image share one, and the lattice already couples the
/// parts of one component), with at least one control point of `j`
/// behind a bound vortex of `i`. A wing alone gives no pair; a wing and a
/// tail give the wing-to-tail pairs (each tail half from each wing half),
/// and a tail is never upstream of the wing ahead of it.
#[must_use]
pub fn lag_distances(mesh: &Mesh) -> Vec<LagPair> {
    let mut out = Vec::new();
    for (i, si) in mesh.surfaces.iter().enumerate() {
        for (j, sj) in mesh.surfaces.iter().enumerate() {
            if i == j || si.component == sj.component {
                continue;
            }
            let distance: Vec<f64> = vortices(sj)
                .flat_map(|k| {
                    let xc = mesh.vortices[k].control_point.x;
                    vortices(si).map(move |m| (xc, m))
                })
                .map(|(xc, m)| (xc - mesh.vortices[m].center.x).max(0.0))
                .collect();
            if distance.iter().any(|d| *d > 0.0) {
                out.push(LagPair {
                    upstream: i,
                    downstream: j,
                    distance,
                });
            }
        }
    }
    out
}

/// The surfaces named `name` and their `YDUPLICATE` images (AVL names an
/// image `name (YDUP)`), in surface order; trailing blanks of the file's
/// names are ignored, case is not. Empty when no surface has that name.
#[must_use]
pub fn surfaces_named(mesh: &Mesh, name: &str) -> Vec<usize> {
    let image = format!("{name} (YDUP)");
    mesh.surfaces
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let n = s.name.trim_end_matches(' ');
            n == name || n == image
        })
        .map(|(i, _)| i)
        .collect()
}

/// [`lag_distances`] for the caller's surface pairs (T1321, VOLAR's own
/// option): each `(upstream, downstream)` pair of surface indices gets x
/// lags whatever the two surfaces' `COMPONENT`s, so a model that puts
/// every surface in one component (b737) can still lag the tail behind
/// the wing. A pair of one surface with itself, or one without a control
/// point behind an upstream vortex, gives no [`LagPair`]; the pairs keep
/// the given order.
///
/// # Panics
/// If a surface index is out of range.
#[must_use]
pub fn lag_distances_between(mesh: &Mesh, pairs: &[(usize, usize)]) -> Vec<LagPair> {
    let mut out = Vec::new();
    for &(i, j) in pairs {
        let (si, sj) = (&mesh.surfaces[i], &mesh.surfaces[j]);
        if i == j {
            continue;
        }
        let distance: Vec<f64> = vortices(sj)
            .flat_map(|k| {
                let xc = mesh.vortices[k].control_point.x;
                vortices(si).map(move |m| (xc, m))
            })
            .map(|(xc, m)| (xc - mesh.vortices[m].center.x).max(0.0))
            .collect();
        if distance.iter().any(|d| *d > 0.0) {
            out.push(LagPair {
                upstream: i,
                downstream: j,
                distance,
            });
        }
    }
    out
}

/// [`lag_distances_between`] for surfaces given by name: every surface
/// named like the first of a pair (its image included) lags every surface
/// named like the second, e.g. `[("Wing", "Stab"), ("Wing", "Fin")]`. The
/// index pairs are taken in surface order (upstream, then downstream),
/// each once, as [`lag_distances`] lists its pairs, so naming the pairs
/// the COMPONENT rule finds gives its result bit for bit.
///
/// # Errors
/// The first name that no surface has.
pub fn lag_distances_named(mesh: &Mesh, names: &[(&str, &str)]) -> Result<Vec<LagPair>, String> {
    let mut pairs = Vec::new();
    for (up, down) in names {
        let ups = surfaces_named(mesh, up);
        let downs = surfaces_named(mesh, down);
        for (n, v) in [(up, &ups), (down, &downs)] {
            if v.is_empty() {
                return Err(format!("no surface named \"{n}\""));
            }
        }
        for &i in &ups {
            pairs.extend(downs.iter().map(|&j| (i, j)));
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    Ok(lag_distances_between(mesh, &pairs))
}

/// [`lag_distances`] measured along the freestream instead of x (T1061,
/// an option): at angle of attack `alpha` (radians) the wake convects
/// along `(cos alpha, 0, sin alpha)` in geometry axes, so each lag is the
/// projection of the control point's offset from the bound-leg midpoint on
/// that direction, 0 where it is not positive. A pair is kept when one of
/// its lags is positive. At alpha 0 it equals [`lag_distances`] bit for bit
/// (the z term is `dz * 0`); x, as in Etkin's tail-lag model, stays the
/// default.
#[must_use]
pub fn lag_distances_along(mesh: &Mesh, alpha: f64) -> Vec<LagPair> {
    let (sa, ca) = (alpha.psin(), alpha.pcos());
    let mut out = Vec::new();
    for (i, si) in mesh.surfaces.iter().enumerate() {
        for (j, sj) in mesh.surfaces.iter().enumerate() {
            if i == j || si.component == sj.component {
                continue;
            }
            let distance: Vec<f64> = vortices(sj)
                .flat_map(|k| {
                    let c = mesh.vortices[k].control_point;
                    vortices(si).map(move |m| (c, m))
                })
                .map(|(c, m)| {
                    let v = mesh.vortices[m].center;
                    ((c.x - v.x) * ca + (c.z - v.z) * sa).max(0.0)
                })
                .collect();
            if distance.iter().any(|d| *d > 0.0) {
                out.push(LagPair {
                    upstream: i,
                    downstream: j,
                    distance,
                });
            }
        }
    }
    out
}

/// [`lag_distances`] measured along a direction `dir` (a unit vector in
/// geometry axes; T1314): each lag is the projection of the control
/// point's offset from the bound-leg midpoint on `dir`, 0 where it is not
/// positive. With the freestream `vinfab(alpha, beta).v` the wake lag
/// follows sideslip too; at alpha = beta = 0 it equals [`lag_distances`]
/// bit for bit.
#[must_use]
pub fn lag_distances_toward(mesh: &Mesh, dir: volar_geom::Vec3) -> Vec<LagPair> {
    let mut out = Vec::new();
    for (i, si) in mesh.surfaces.iter().enumerate() {
        for (j, sj) in mesh.surfaces.iter().enumerate() {
            if i == j || si.component == sj.component {
                continue;
            }
            let distance: Vec<f64> = vortices(sj)
                .flat_map(|k| {
                    let c = mesh.vortices[k].control_point;
                    vortices(si).map(move |m| (c, m))
                })
                .map(|(c, m)| {
                    let v = mesh.vortices[m].center;
                    ((c.x - v.x) * dir.x + (c.y - v.y) * dir.y + (c.z - v.z) * dir.z).max(0.0)
                })
                .collect();
            if distance.iter().any(|d| *d > 0.0) {
                out.push(LagPair {
                    upstream: i,
                    downstream: j,
                    distance,
                });
            }
        }
    }
    out
}

/// The normalwash the wake lag adds per unit rate of change of a flow
/// variable: at control point `k` of each pair's downstream surface,
/// `-(1/vinf) sum_m AIC(k,m) gam(m) lag(k,m)` over the pair's upstream
/// vortices `m` (the upstream normalwash arrives `lag/vinf` late, so a
/// changing `gam` leaves it behind by that much). Zero on the rows that
/// are not V.n equations (`LVNC` false) and on surfaces downstream of
/// nothing.
#[must_use]
pub fn lag_normalwash(
    mesh: &Mesh,
    aic: &Aic,
    gam: &[f64],
    pairs: &[LagPair],
    vinf: f64,
) -> Vec<f64> {
    assert_eq!(gam.len(), aic.n, "one circulation per vortex");
    let mut dw = vec![0.0; aic.n];
    for p in pairs {
        let (si, sj) = (&mesh.surfaces[p.upstream], &mesh.surfaces[p.downstream]);
        let cols = vortices(si);
        let ni = cols.len();
        for (r, k) in vortices(sj).enumerate() {
            if !aic.lvnc[k] {
                continue;
            }
            let row = &aic.row(k)[cols.clone()];
            let lag = &p.distance[r * ni..(r + 1) * ni];
            let s: f64 = row
                .iter()
                .zip(&gam[cols.clone()])
                .zip(lag)
                .map(|((a, g), l)| a * g * l)
                .sum();
            dw[k] -= s / vinf;
        }
    }
    dw
}

/// The circulation that answers [`lag_normalwash`] (the lattice cancels
/// the added normalwash): one back-substitution with the factored `lu`
/// of `aic`. For `gam` the alpha unit solution this is the alpha-dot
/// circulation per unit alpha-dot (radians per second at speed `vinf`).
///
/// # Errors
/// [`LuError`](crate::linsolve::LuError) when `lu` does not fit.
pub fn lag_gamma(
    mesh: &Mesh,
    aic: &Aic,
    lu: &crate::linsolve::Lu,
    gam: &[f64],
    pairs: &[LagPair],
    vinf: f64,
) -> Result<Vec<f64>, crate::linsolve::LuError> {
    let rhs: Vec<f64> = lag_normalwash(mesh, aic, gam, pairs, vinf)
        .into_iter()
        .map(|w| -w)
        .collect();
    lu.solve(&rhs)
}

/// Force and moment coefficients per unit of a nondimensional rate
/// (`alpha_hat = alpha_dot Cref / 2V` or `beta_hat = beta_dot Bref / 2V`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LagDerivatives {
    /// Body-axis force coefficients (AVL's geometry axes), `CFTOT`'s
    /// normalization.
    pub cf: [f64; 3],
    /// Moment coefficients about the reference point, `CMTOT`'s
    /// normalization (geometry axes: x roll, y pitch, z yaw).
    pub cm: [f64; 3],
    /// Stability-axis lift, drag and side force.
    pub cl: f64,
    /// Stability-axis drag.
    pub cd: f64,
    /// Side force.
    pub cy: f64,
}

/// The alpha-dot derivatives at `point` (VOLAR's own, not in AVL): the
/// alpha unit circulation `dGAM/dalpha` (GAM_U times the freestream's
/// alpha derivative), its normalwash on every downstream surface
/// delayed by the lag time ([`lag_gamma`] with `V = 1`, lags in length
/// units), the forces of that circulation
/// ([`Prepared::circulation_coefficients`](crate::exec::Prepared::circulation_coefficients)), per unit `alpha_hat`.
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn alpha_dot_derivatives(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
) -> Result<LagDerivatives, crate::exec::SolveError> {
    let va = crate::freestream::vinfab(point.alpha, point.beta).v_alpha;
    let cref = crate::exec::references(&file.header).cref;
    let pairs = lag_distances(mesh);
    lag_derivatives(prepared, file, mesh, point, deldes, va, cref, &pairs)
}

/// [`alpha_dot_derivatives`] with the lags measured along the freestream
/// at the point's angle of attack ([`lag_distances_along`], T1313): an
/// option; at alpha 0 it equals [`alpha_dot_derivatives`] bit for bit.
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn alpha_dot_derivatives_along(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
) -> Result<LagDerivatives, crate::exec::SolveError> {
    let va = crate::freestream::vinfab(point.alpha, point.beta).v_alpha;
    let cref = crate::exec::references(&file.header).cref;
    let pairs = lag_distances_along(mesh, point.alpha);
    lag_derivatives(prepared, file, mesh, point, deldes, va, cref, &pairs)
}

/// The alpha-dot derivatives at `point` for the lag pairs `pairs`: the
/// chain of [`alpha_dot_derivatives`] with other lag distances, for
/// lag models of the caller's own.
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn alpha_dot_derivatives_with(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    pairs: &[LagPair],
) -> Result<LagDerivatives, crate::exec::SolveError> {
    let va = crate::freestream::vinfab(point.alpha, point.beta).v_alpha;
    let cref = crate::exec::references(&file.header).cref;
    lag_derivatives(prepared, file, mesh, point, deldes, va, cref, pairs)
}

/// The beta-dot derivatives at `point` (VOLAR's own, not in AVL): as
/// [`alpha_dot_derivatives`] with the beta unit circulation
/// `dGAM/dbeta`, so the delayed wash is the sidewash that upstream
/// surfaces put on fins; per unit `beta_hat = beta_dot Bref / 2V`.
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn beta_dot_derivatives(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
) -> Result<LagDerivatives, crate::exec::SolveError> {
    let vb = crate::freestream::vinfab(point.alpha, point.beta).v_beta;
    let bref = crate::exec::references(&file.header).bref;
    let pairs = lag_distances(mesh);
    lag_derivatives(prepared, file, mesh, point, deldes, vb, bref, &pairs)
}

/// [`beta_dot_derivatives`] with the lags measured along the freestream
/// `vinfab(alpha, beta).v` at the point ([`lag_distances_toward`], T1314):
/// an option; at alpha = beta = 0 it equals [`beta_dot_derivatives`] bit
/// for bit.
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn beta_dot_derivatives_along(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
) -> Result<LagDerivatives, crate::exec::SolveError> {
    let fs = crate::freestream::vinfab(point.alpha, point.beta);
    let pairs = lag_distances_toward(mesh, fs.v);
    beta_dot_derivatives_with(prepared, file, mesh, point, deldes, &pairs)
}

/// The beta-dot derivatives at `point` for the lag pairs `pairs` (the
/// chain of [`beta_dot_derivatives`] with other lag distances).
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn beta_dot_derivatives_with(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    pairs: &[LagPair],
) -> Result<LagDerivatives, crate::exec::SolveError> {
    let vb = crate::freestream::vinfab(point.alpha, point.beta).v_beta;
    let bref = crate::exec::references(&file.header).bref;
    lag_derivatives(prepared, file, mesh, point, deldes, vb, bref, pairs)
}

/// The lag derivatives for the freestream direction derivative `dv`
/// (per radian), per unit `rate * length / 2V`, with the lag pairs `pairs`.
#[allow(clippy::too_many_arguments)]
fn lag_derivatives(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    dv: volar_geom::Vec3,
    length: f64,
    pairs: &[LagPair],
) -> Result<LagDerivatives, crate::exec::SolveError> {
    let gu = prepared.unit_gammas_at(point, deldes);
    let n = mesh.vortices.len();
    let gam_d: Vec<f64> = (0..n)
        .map(|i| gu[0][i] * dv.x + gu[1][i] * dv.y + gu[2][i] * dv.z)
        .collect();
    let g = lag_gamma(mesh, prepared.aic(), prepared.lu(), &gam_d, pairs, 1.0)
        .map_err(crate::exec::SolveError::Singular)?;
    let per_hat: Vec<f64> = g.iter().map(|x| x * 2.0 / length).collect();
    let (cf, cm) = prepared.circulation_coefficients(file, mesh, point, deldes, &per_hat)?;
    let st =
        crate::sfforc::stability_force(volar_geom::Vec3::new(cf[0], cf[1], cf[2]), point.alpha);
    Ok(LagDerivatives {
        cf,
        cm,
        cl: st.cl,
        cd: st.cd,
        cy: st.cy,
    })
}

/// Both lag derivatives at `point` as the state-space system takes them
/// ([`volar_dyn::lagterms::with_rate_terms`]).
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn rate_terms(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
) -> Result<volar_dyn::lagterms::RateTerms, crate::exec::SolveError> {
    let a = alpha_dot_derivatives(prepared, file, mesh, point, deldes)?;
    let b = beta_dot_derivatives(prepared, file, mesh, point, deldes)?;
    Ok(terms_of(&a, &b, point))
}

/// [`rate_terms`] from the derivatives with lags along the freestream
/// ([`alpha_dot_derivatives_along`], [`beta_dot_derivatives_along`],
/// T1316): an option; at alpha = beta = 0 equal to [`rate_terms`] bit
/// for bit.
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn rate_terms_along(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
) -> Result<volar_dyn::lagterms::RateTerms, crate::exec::SolveError> {
    let a = alpha_dot_derivatives_along(prepared, file, mesh, point, deldes)?;
    let b = beta_dot_derivatives_along(prepared, file, mesh, point, deldes)?;
    Ok(terms_of(&a, &b, point))
}

/// [`rate_terms`] from the derivatives with the caller's lag pairs
/// ([`alpha_dot_derivatives_with`], [`beta_dot_derivatives_with`], T1332),
/// e.g. from [`lag_distances_named`].
///
/// # Errors
/// As [`Prepared::solve`](crate::exec::Prepared::solve).
pub fn rate_terms_with(
    prepared: &crate::exec::Prepared,
    file: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    point: &crate::exec::OperatingPoint,
    deldes: &[f64],
    pairs: &[LagPair],
) -> Result<volar_dyn::lagterms::RateTerms, crate::exec::SolveError> {
    let a = alpha_dot_derivatives_with(prepared, file, mesh, point, deldes, pairs)?;
    let b = beta_dot_derivatives_with(prepared, file, mesh, point, deldes, pairs)?;
    Ok(terms_of(&a, &b, point))
}

fn terms_of(
    a: &LagDerivatives,
    b: &LagDerivatives,
    point: &crate::exec::OperatingPoint,
) -> volar_dyn::lagterms::RateTerms {
    let fs = crate::freestream::vinfab(point.alpha, point.beta);
    let v = |x: volar_geom::Vec3| [x.x, x.y, x.z];
    volar_dyn::lagterms::RateTerms {
        cf_alpha: a.cf,
        cm_alpha: a.cm,
        cf_beta: b.cf,
        cm_beta: b.cm,
        v_alpha: v(fs.v_alpha),
        v_beta: v(fs.v_beta),
    }
}
