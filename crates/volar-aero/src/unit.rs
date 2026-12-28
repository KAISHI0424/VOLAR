//! Unit solutions: the vortex circulations for a unit freestream along x, y,
//! z and a unit rotation rate about x, y, z (AVL's `GUCALC`, T313).
//!
//! For each unit `u` the right-hand side at a control point with a V.n
//! equation is `-ENC . V`, where `V` is the unit freestream `e_u` (u = 0, 1,
//! 2) or `(RC - XYZREF) x e_(u-3)` for a unit rotation (u = 3, 4, 5); a
//! control point whose surface ignores the freestream (`NOALBE`, `LVALBE`
//! false) gets `V = 0`. The `sum(Gamma) = 0` rows of no-wake surfaces get 0.
//! With bodies, their unit velocities at the control points (`WCSRD_U`,
//! [`crate::body_setup::body_velocities`]) are added to `V` (T314). The
//! control and design derivatives use the same `V` with the normals'
//! derivatives `ENC_D` (T080) and `ENC_G` (T315).

use volar_geom::Vec3;
use volar_geom::mesh::{Mesh, VortexElement};

use crate::aic::Aic;
use crate::linsolve::{Lu, LuError};

/// Number of unit solutions: freestream u, v, w and rotations p, q, r.
pub const UNITS: usize = 6;

/// The right-hand sides of the six unit solutions: entry `[u][i]` for unit
/// `u` and control point `i`. `bodies` is `WCSRD_U` (entry `i * 6 + u`,
/// [`crate::body_setup::BodyVelocities::at_control`]), or `None` without
/// bodies.
///
/// # Panics
/// If `bodies` does not hold six entries per vortex.
// Ported from AVL 3.52 asetup.f: GUCALC (the GAM_U_0 right-hand sides)
pub fn unit_rhs(
    mesh: &Mesh,
    lvnc: &[bool],
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> [Vec<f64>; UNITS] {
    rhs_with(mesh, lvnc, xyzref, bodies, |v| v.normal_control)
}

/// The right-hand sides of the six unit solutions' derivatives with respect
/// to control variable `n` (0-based): `-ENC_D(:,i,n) . V` with GUCALC's unit
/// velocity `V`; entry `[u][i]`.
///
/// # Panics
/// If `n` is not below the mesh's control count, or as [`unit_rhs`].
// Ported from AVL 3.52 asetup.f: GUCALC (the GAM_U_D right-hand sides)
pub fn control_unit_rhs(
    mesh: &Mesh,
    lvnc: &[bool],
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
    n: usize,
) -> [Vec<f64>; UNITS] {
    assert!(n < mesh.n_controls, "control {n} of {}", mesh.n_controls);
    rhs_with(mesh, lvnc, xyzref, bodies, |v| v.normal_control_d[n])
}

/// The right-hand sides of the six unit solutions' derivatives with respect
/// to design variable `n` (0-based): `-ENC_G(:,i,n) . V` with GUCALC's unit
/// velocity `V`; entry `[u][i]`.
///
/// # Panics
/// If `n` is not below the mesh's design-variable count, or as
/// [`unit_rhs`].
// Ported from AVL 3.52 asetup.f: GUCALC (the GAM_U_G right-hand sides)
pub fn design_unit_rhs(
    mesh: &Mesh,
    lvnc: &[bool],
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
    n: usize,
) -> [Vec<f64>; UNITS] {
    assert!(n < mesh.n_designs, "design {n} of {}", mesh.n_designs);
    rhs_with(mesh, lvnc, xyzref, bodies, |v| v.normal_control_g[n])
}

/// GUCALC's unit velocity `VUNIT` of unit `u` at vortex `i`'s control
/// point: the unit freestream (when the vortex sees it) or the rotation
/// about `xyzref`, plus the bodies' `WCSRD_U` when given (T1034 uses it
/// for the strips' camber right-hand sides).
pub(crate) fn unit_velocity(
    mesh: &Mesh,
    i: usize,
    u: usize,
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> Vec3 {
    let v = &mesh.vortices[i];
    let mut unit = [0.0; 3];
    if v.sees_freestream {
        unit[u % 3] += 1.0;
    }
    let unit = Vec3::new(unit[0], unit[1], unit[2]);
    let vel = if u < 3 {
        unit
    } else {
        let r = Vec3::new(
            v.control_point.x - xyzref[0],
            v.control_point.y - xyzref[1],
            v.control_point.z - xyzref[2],
        );
        cross(r, unit)
    };
    match bodies {
        Some(b) => {
            let w = b[i * UNITS + u];
            Vec3::new(vel.x + w.x, vel.y + w.y, vel.z + w.z)
        }
        None => vel,
    }
}

/// GUCALC's right-hand sides `-normal(v) . VUNIT` for every unit.
fn rhs_with(
    mesh: &Mesh,
    lvnc: &[bool],
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
    normal: impl Fn(&VortexElement) -> Vec3,
) -> [Vec<f64>; UNITS] {
    if let Some(b) = bodies {
        assert_eq!(
            b.len(),
            mesh.vortices.len() * UNITS,
            "six WCSRD_U per vortex"
        );
    }
    let reference = Vec3::new(xyzref[0], xyzref[1], xyzref[2]);
    std::array::from_fn(|u| {
        mesh.vortices
            .iter()
            .zip(lvnc)
            .enumerate()
            .map(|(i, (v, &eq))| {
                if !eq {
                    return 0.0;
                }
                let mut unit = [0.0; 3];
                if v.sees_freestream {
                    unit[u % 3] += 1.0;
                }
                let unit = Vec3::new(unit[0], unit[1], unit[2]);
                let vel = if u < 3 {
                    unit
                } else {
                    let r = Vec3::new(
                        v.control_point.x - reference.x,
                        v.control_point.y - reference.y,
                        v.control_point.z - reference.z,
                    );
                    cross(r, unit)
                };
                // VUNIT = VUNIT + WCSRD_U(:,I,IU), component by component.
                let vel = match bodies {
                    Some(b) => {
                        let w = b[i * UNITS + u];
                        Vec3::new(vel.x + w.x, vel.y + w.y, vel.z + w.z)
                    }
                    None => vel,
                };
                // -DOT(normal, VUNIT): DOT adds x, y, z in order.
                let e = normal(v);
                -(e.x * vel.x + e.y * vel.y + e.z * vel.z)
            })
            .collect()
    })
}

/// AVL's `CROSS` (autil.f), component by component.
pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

/// The unit-solution circulations `GAM_U_0`: entry `[u][j]` is vortex `j`'s
/// circulation for unit `u`, solving the AIC matrix against [`unit_rhs`]
/// (with the bodies' `WCSRD_U` when given; LU, then one step of iterative
/// refinement).
// Ported from AVL 3.52 asetup.f: GUCALC (BAKSUB of each unit)
pub fn unit_solutions(
    mesh: &Mesh,
    aic: &Aic,
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> Result<[Vec<f64>; UNITS], LuError> {
    let lu = Lu::from_rows(aic.n, &aic.matrix)?;
    solve_all(&lu, aic, unit_rhs(mesh, &aic.lvnc, xyzref, bodies))
}

/// The unit solutions' control derivatives `GAM_U_D`: entry `[n][u][j]` is
/// vortex `j`'s circulation change per unit deflection of control variable
/// `n` for unit `u` (solved as [`unit_solutions`]).
// Ported from AVL 3.52 asetup.f: GUCALC (BAKSUB of each GAM_U_D)
pub fn control_unit_solutions(
    mesh: &Mesh,
    aic: &Aic,
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> Result<Vec<[Vec<f64>; UNITS]>, LuError> {
    let lu = Lu::from_rows(aic.n, &aic.matrix)?;
    (0..mesh.n_controls)
        .map(|n| {
            solve_all(
                &lu,
                aic,
                control_unit_rhs(mesh, &aic.lvnc, xyzref, bodies, n),
            )
        })
        .collect()
}

/// The unit solutions' design derivatives `GAM_U_G`: entry `[n][u][j]` is
/// vortex `j`'s circulation change per unit of design variable `n` for unit
/// `u` (solved as [`unit_solutions`]).
// Ported from AVL 3.52 asetup.f: GUCALC (BAKSUB of each GAM_U_G)
pub fn design_unit_solutions(
    mesh: &Mesh,
    aic: &Aic,
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> Result<Vec<[Vec<f64>; UNITS]>, LuError> {
    let lu = Lu::from_rows(aic.n, &aic.matrix)?;
    (0..mesh.n_designs)
        .map(|n| {
            solve_all(
                &lu,
                aic,
                design_unit_rhs(mesh, &aic.lvnc, xyzref, bodies, n),
            )
        })
        .collect()
}

/// All unit solutions of a setup: [`unit_solutions`],
/// [`control_unit_solutions`] and [`design_unit_solutions`] from one
/// factorization of the AIC matrix (AVL factors it once in `SETUP` and
/// back-substitutes every right-hand side in `GUCALC`). Each result equals
/// the separate function's bit for bit.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitSolutions {
    /// `GAM_U_0` ([`unit_solutions`]).
    pub g0: [Vec<f64>; UNITS],
    /// `GAM_U_D` ([`control_unit_solutions`]).
    pub gd: Vec<[Vec<f64>; UNITS]>,
    /// `GAM_U_G` ([`design_unit_solutions`]).
    pub gg: Vec<[Vec<f64>; UNITS]>,
    /// VOLAR's warning when the AIC matrix is nearly singular
    /// ([`Lu::warning`]; AVL is silent).
    pub warning: Option<crate::linsolve::ConditionWarning>,
}

/// [`UnitSolutions`] of `mesh`: one LU factorization of `aic`, then every
/// unit, control and design right-hand side.
///
/// # Errors
/// [`LuError`] for a singular matrix, as the separate functions.
// Ported from AVL 3.52 asetup.f: GUCALC (one LUDCMP as in SETUP, then BAKSUB of GAM_U_0, GAM_U_D, GAM_U_G)
pub fn all_unit_solutions(
    mesh: &Mesh,
    aic: &Aic,
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> Result<UnitSolutions, LuError> {
    all_unit_solutions_with_lu(mesh, aic, xyzref, bodies).map(|(s, _)| s)
}

/// [`all_unit_solutions`] and the LU factors it solved with, for callers
/// that solve more right-hand sides later (VOLAR's wake-lag derivatives).
///
/// # Errors
/// As [`all_unit_solutions`].
pub fn all_unit_solutions_with_lu(
    mesh: &Mesh,
    aic: &Aic,
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> Result<(UnitSolutions, Lu), LuError> {
    let lu = Lu::from_rows(aic.n, &aic.matrix)?;
    let s = all_unit_solutions_from_lu(mesh, aic, &lu, xyzref, bodies)?;
    Ok((s, lu))
}

/// [`all_unit_solutions`] with the AIC's factors `lu` already built
/// (T1292, plan B1): AVL's `GUCALC`, which back-substitutes every unit,
/// control and design right-hand side with the factors `SETUP` left,
/// without factoring again. The right-hand sides are solved in parallel,
/// each alone as [`Lu::solve`] solves it, so every vector equals the
/// separate functions' bit for bit whatever the number of threads.
///
/// # Errors
/// [`LuError`] when `lu` is not `aic`'s size.
// Ported from AVL 3.52 asetup.f: GUCALC (BAKSUB of GAM_U_0, GAM_U_D, GAM_U_G)
pub fn all_unit_solutions_from_lu(
    mesh: &Mesh,
    aic: &Aic,
    lu: &Lu,
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> Result<UnitSolutions, LuError> {
    use rayon::prelude::*;
    // `solve_refined` of every right-hand side, the residuals together.
    let solve = |b: &Vec<f64>| lu.solve(b);
    let rhs = all_rhs(mesh, aic, xyzref, bodies);
    let mut x: Vec<Vec<f64>> = rhs.par_iter().map(solve).collect::<Result<_, _>>()?;
    let r = residuals(aic, &rhs, &x);
    let dx: Vec<Vec<f64>> = r.par_iter().map(solve).collect::<Result<_, _>>()?;
    for (x, d) in x.iter_mut().flatten().zip(dx.iter().flatten()) {
        *x += d;
    }
    let mut s = split_solutions(mesh, x);
    s.warning = lu.warning();
    Ok(s)
}

/// `rhs[k] - A x[k]` for every `k`, `A` the matrix of `aic`: each number
/// bit for bit the one [`solve_refined`] computes, its terms added in the
/// same order, for [`LANES`] right-hand sides at a time (T3039: one alone
/// waits for every addition to end before the next begins).
fn residuals(aic: &Aic, rhs: &[Vec<f64>], x: &[Vec<f64>]) -> Vec<Vec<f64>> {
    use crate::velsum::{LANES, lanes};
    use rayon::prelude::*;
    let n = aic.n;
    let solved: Vec<Vec<Vec<f64>>> = rhs
        .par_chunks(LANES)
        .zip(x.par_chunks(LANES))
        .map(|(rhs, x)| {
            let lanes = lanes(&x.iter().map(|x| &x[..]).collect::<Vec<_>>(), n);
            let mut out: Vec<Vec<f64>> = rhs.iter().map(|_| Vec::with_capacity(n)).collect();
            for i in 0..n {
                let mut ax = [0.0; LANES];
                for (a, g) in aic.row(i).iter().zip(&lanes) {
                    for k in 0..LANES {
                        ax[k] += a * g[k];
                    }
                }
                for ((out, b), ax) in out.iter_mut().zip(rhs).zip(ax) {
                    out.push(b[i] - ax);
                }
            }
            out
        })
        .collect();
    solved.into_iter().flatten().collect()
}

/// [`residuals`] through the matrix library's products (T3387), equal to
/// rounding: b737's in a third of the time.
fn residuals_blocked(aic: &Aic, rhs: &[Vec<f64>], x: &[Vec<f64>]) -> Vec<Vec<f64>> {
    use rayon::prelude::*;
    let n = aic.n;
    let x = faer::Mat::<f64>::from_fn(n, x.len(), |i, k| x[k][i]);
    let blocks: Vec<faer::Mat<f64>> = (aic.matrix.par_chunks((64 * n).max(1)))
        .map(|rows| crate::velsum::product(rows, n, x.as_ref()))
        .collect();
    let of = |k: usize| {
        let ax = (blocks.iter()).flat_map(move |b| (0..b.nrows()).map(move |i| b[(i, k)]));
        rhs[k].iter().zip(ax).map(|(b, ax)| b - ax).collect()
    };
    (0..rhs.len()).map(of).collect()
}

/// [`all_unit_solutions`] solved through a [`crate::linsolve::BorderedSolve`]
/// of `aic` (T1608, the fast setup of a moved surface), each right-hand
/// side with one step of iterative refinement against `aic` as
/// [`all_unit_solutions_from_lu`] does. Equal to it to rounding, not bit
/// for bit; no condition warning (`warning` is `None`).
///
/// # Errors
/// [`LuError`] when `solver` is not `aic`'s size.
pub fn all_unit_solutions_bordered(
    mesh: &Mesh,
    aic: &Aic,
    solver: &crate::linsolve::BorderedSolve<'_>,
    xyzref: [f64; 3],
    bodies: Option<&[Vec3]>,
) -> Result<UnitSolutions, LuError> {
    let rhs = all_rhs(mesh, aic, xyzref, bodies);
    // All right-hand sides in one blocked solve, then one step of
    // iterative refinement against `aic`, also blocked.
    let mut x = rhs.clone();
    solver.solve_many_in_place(&mut x)?;
    let mut r = residuals_blocked(aic, &rhs, &x);
    solver.solve_many_in_place(&mut r)?;
    for (x, d) in x.iter_mut().zip(&r) {
        for (g, d) in x.iter_mut().zip(d) {
            *g += d;
        }
    }
    Ok(split_solutions(mesh, x))
}

/// Every unit, control and design right-hand side of `mesh`, in the order
/// [`UnitSolutions`] holds them.
fn all_rhs(mesh: &Mesh, aic: &Aic, xyzref: [f64; 3], bodies: Option<&[Vec3]>) -> Vec<Vec<f64>> {
    let mut rhs: Vec<Vec<f64>> = Vec::with_capacity(UNITS * (1 + mesh.n_controls + mesh.n_designs));
    rhs.extend(unit_rhs(mesh, &aic.lvnc, xyzref, bodies));
    for n in 0..mesh.n_controls {
        rhs.extend(control_unit_rhs(mesh, &aic.lvnc, xyzref, bodies, n));
    }
    for n in 0..mesh.n_designs {
        rhs.extend(design_unit_rhs(mesh, &aic.lvnc, xyzref, bodies, n));
    }
    rhs
}

/// [`UnitSolutions`] from the solutions of [`all_rhs`]'s right-hand
/// sides (`warning` left `None`).
fn split_solutions(mesh: &Mesh, solved: Vec<Vec<f64>>) -> UnitSolutions {
    let mut it = solved.into_iter();
    let mut take = || -> [Vec<f64>; UNITS] {
        std::array::from_fn(|_| it.next().expect("one solution per right-hand side"))
    };
    let g0 = take();
    let gd = (0..mesh.n_controls).map(|_| take()).collect();
    let gg = (0..mesh.n_designs).map(|_| take()).collect();
    UnitSolutions {
        g0,
        gd,
        gg,
        warning: None,
    }
}

/// Solve each right-hand side with `lu`, then one step of iterative
/// refinement (not in AVL): the residual b - A x, solved for a correction.
/// It brings every row's residual down to round-off of that row's own
/// terms, also on rows whose right-hand side is round-off (normals nearly
/// perpendicular to the unit vector).
fn solve_all(lu: &Lu, aic: &Aic, rhs: [Vec<f64>; UNITS]) -> Result<[Vec<f64>; UNITS], LuError> {
    let mut out: [Vec<f64>; UNITS] = Default::default();
    for (x, b) in out.iter_mut().zip(&rhs) {
        *x = solve_refined(lu, aic, b)?;
    }
    Ok(out)
}

/// Solve `b` with `lu`, then one step of iterative refinement (see
/// [`solve_all`]).
pub(crate) fn solve_refined(lu: &Lu, aic: &Aic, b: &[f64]) -> Result<Vec<f64>, LuError> {
    let mut x = lu.solve(b)?;
    let r: Vec<f64> = (0..aic.n)
        .map(|i| {
            let ax = aic
                .row(i)
                .iter()
                .zip(x.iter())
                .fold(0.0, |s, (a, g)| s + a * g);
            b[i] - ax
        })
        .collect();
    let dx = lu.solve(&r)?;
    for (g, d) in x.iter_mut().zip(&dx) {
        *g += d;
    }
    Ok(x)
}
