//! Velocities at the control points and bound-vortex midpoints at a flight
//! state (AVL's `VELSUM`, T082).
//!
//! `SETUP` keeps two velocity matrices: `WC_GAM`, the velocity each unit
//! horseshoe induces at each control point `RC` (the matrix the normalwash
//! AIC is dotted from), and `WV_GAM`, the same at each bound-leg midpoint
//! `RV` (the second `VVOR` call, which skips a horseshoe's own bound leg).
//! `VELSUM` sums them against the circulation of [`crate::gamsum()`]:
//!
//! - `VC = WC_GAM . GAM`, `VV = WV_GAM . GAM` (horseshoe velocities), and
//!   the same sums over `GAM_U`, `GAM_D`, `GAM_G`;
//! - `WCSRD`, `WVSRD`: the bodies' velocities at the state, from their unit
//!   velocities `WCSRD_U`, `WVSRD_U` ([`crate::body_setup::body_velocities`]);
//! - `WC = VC + WCSRD`, `WV = VV + WVSRD`; the unit sensitivities add the
//!   bodies' unit velocities, the control and design ones do not.
//!
//! Every sum runs over `j` in order from zero, as AVL's loops do.

use rayon::prelude::*;
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;

use crate::body_setup::BodyVelocities;
use crate::gamsum::{Circulation, Flow};
use crate::influence::{CoreSize, ImagePlanes, vvor_par};
use crate::lattice::{bound_points, control_points, horseshoes};
use crate::unit::{UNITS, UnitSolutions};

/// `SETUP`'s velocity matrices: entry `i * n + j` is the velocity unit
/// horseshoe `j` induces at field point `i`.
#[derive(Debug, Clone, PartialEq)]
pub struct VelocityMatrices {
    /// The number of vortex elements (`NVOR`).
    pub n: usize,
    /// `WC_GAM`: at the control points `RC`.
    pub at_control: Vec<Vec3>,
    /// `WV_GAM`: at the bound-leg midpoints `RV`.
    pub at_bound: Vec<Vec3>,
}

/// The [`VelocityMatrices`] of `mesh` at Prandtl-Glauert factor `beta`
/// (rows in parallel, bit-identical to a serial run).
// Ported from AVL 3.52 asetup.f: SETUP (the VVOR calls for WC_GAM and WV_GAM)
pub fn velocity_matrices(
    mesh: &Mesh,
    beta: f64,
    planes: &ImagePlanes,
    core: &CoreSize,
) -> VelocityMatrices {
    let hs = horseshoes(mesh);
    VelocityMatrices {
        n: hs.len(),
        at_control: vvor_par(beta, planes, core, &hs, &control_points(mesh), false),
        at_bound: vvor_par(beta, planes, core, &hs, &bound_points(mesh), true),
    }
}

/// `mats`, the velocity matrices of another mesh with the layout of
/// `mesh`, brought up to `mesh` by recomputing only the rows and columns
/// of the vortices `changed` (T1608, as [`crate::aic::update_aic`] does
/// for the AIC matrix): bit for bit [`velocity_matrices`] of `mesh`.
///
/// # Panics
/// When `mats` is not `mesh`'s size or an index is out of range.
pub fn update_velocity_matrices(
    mats: &mut VelocityMatrices,
    mesh: &Mesh,
    beta: f64,
    planes: &ImagePlanes,
    core: &CoreSize,
    changed: &[usize],
) {
    let n = mats.n;
    assert_eq!(n, mesh.vortices.len(), "update_velocity_matrices: size");
    if changed.is_empty() {
        return;
    }
    let hs = horseshoes(mesh);
    let mut whole = vec![false; n];
    for &i in changed {
        whole[i] = true;
    }
    for (points, self_test, out) in [
        (control_points(mesh), false, &mut mats.at_control),
        (bound_points(mesh), true, &mut mats.at_bound),
    ] {
        let parts = crate::influence::vvor_rows_cols(
            beta, planes, core, &hs, &points, self_test, changed, changed,
        );
        for (i, part) in parts.into_iter().enumerate() {
            let row = &mut out[i * n..(i + 1) * n];
            if whole[i] {
                row.copy_from_slice(&part);
            } else {
                for (&j, w) in changed.iter().zip(part) {
                    row[j] = w;
                }
            }
        }
    }
}

/// One velocity at the control point (`WC...`) and one at the bound-leg
/// midpoint (`WV...`) per vortex element. What the solver sums for the
/// forces has none at the control points (T3396): they take none there.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PointVelocities {
    /// At the control points `RC`; empty where only the forces want them.
    pub control: Vec<Vec3>,
    /// At the bound-leg midpoints `RV`.
    pub bound: Vec<Vec3>,
}

/// `VELSUM`'s results.
#[derive(Debug, Clone, PartialEq)]
pub struct Velocities {
    /// `WC`, `WV`: the total velocity, horseshoes plus bodies.
    pub total: PointVelocities,
    /// `WCSRD`, `WVSRD`: the bodies' part (zero without bodies).
    pub bodies: PointVelocities,
    /// `WC_U`, `WV_U` per unit (freestream x, y, z, rotation x, y, z).
    pub unit: [PointVelocities; UNITS],
    /// `WC_D`, `WV_D` per control variable.
    pub control: Vec<PointVelocities>,
    /// `WC_G`, `WV_G` per design variable.
    pub design: Vec<PointVelocities>,
    /// `VC`, `VV`: the horseshoes' part alone (SFFORC's far-field forces
    /// use `VV`).
    pub horseshoes: PointVelocities,
    /// `VC_U`, `VV_U`: the horseshoes' part per unit.
    pub horseshoes_unit: [PointVelocities; UNITS],
}

/// `sum_j W(i, j) * g(j)` per field point `i`, component by component from
/// zero in `j` order.
pub(crate) fn sum_rows(w: &[Vec3], n: usize, g: &[f64]) -> Vec<Vec3> {
    assert_eq!(g.len(), n, "one circulation per vortex");
    if n == 0 {
        return Vec::new();
    }
    w.par_chunks(n).map(|row| sum_row(row, g)).collect()
}

/// One row of [`sum_rows`].
fn sum_row(row: &[Vec3], g: &[f64]) -> Vec3 {
    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
    for (a, c) in row.iter().zip(g) {
        x += a.x * c;
        y += a.y * c;
        z += a.z * c;
    }
    Vec3::new(x, y, z)
}

/// Right-hand sides (or circulations) summed side by side: their additions
/// don't wait for each other, and the matrix is read once for all.
pub(crate) const LANES: usize = 8;

/// `cols`, [`LANES`] vectors of length `n` at most, as one array per entry
/// (the unused lanes zero).
pub(crate) fn lanes(cols: &[&[f64]], n: usize) -> Vec<[f64; LANES]> {
    let mut out = vec![[0.0; LANES]; n];
    for (k, col) in cols.iter().enumerate() {
        assert_eq!(col.len(), n, "one circulation per vortex");
        for (l, v) in out.iter_mut().zip(*col) {
            l[k] = *v;
        }
    }
    out
}

/// [`sum_rows`] of each of `gs`, bit for bit (T3039).
fn sum_rows_many(w: &[Vec3], n: usize, gs: &[&[f64]]) -> Vec<Vec<Vec3>> {
    let blocks = lane_blocks(gs, n);
    let rows: Vec<Vec<Vec3>> = w
        .par_chunks(n.max(1))
        .map(|row| sum_row_blocks(row, &blocks, gs.len()))
        .collect();
    per_vector(&rows, gs.len())
}

/// How many rows of [`sum_rows_blocked`] one product takes: their numbers
/// fit the second-level cache on b737.
const BLOCK_ROWS: usize = 8;

/// [`sum_rows_many`] through the matrix library's products (T3387), which
/// use the machine's widest arithmetic: a third of the time for b737's 36
/// unit solutions, equal to rounding, not bit for bit. The blocks are the
/// same whatever the number of threads, and so are the numbers.
fn sum_rows_blocked(w: &[Vec3], n: usize, gs: &[&[f64]]) -> Vec<Vec<Vec3>> {
    let g = faer::Mat::<f64>::from_fn(n, gs.len(), |j, k| gs[k][j]);
    let rows: Vec<Vec<Vec3>> = w
        .par_chunks((n * BLOCK_ROWS).max(1))
        .flat_map_iter(|block| {
            // Each vortex row's x, y and z as rows of their own.
            let mut xyz = Vec::with_capacity(3 * block.len());
            for row in block.chunks(n) {
                xyz.extend(row.iter().map(|v| v.x));
                xyz.extend(row.iter().map(|v| v.y));
                xyz.extend(row.iter().map(|v| v.z));
            }
            let sums = product(&xyz, n, g.as_ref());
            (0..block.len() / n).map(move |i| {
                (0..sums.ncols())
                    .map(|k| {
                        Vec3::new(sums[(3 * i, k)], sums[(3 * i + 1, k)], sums[(3 * i + 2, k)])
                    })
                    .collect()
            })
        })
        .collect();
    per_vector(&rows, gs.len())
}

/// The matrix `a`, rows of `n` numbers, times `x`, on this thread alone.
pub(crate) fn product(a: &[f64], n: usize, x: faer::MatRef<'_, f64>) -> faer::Mat<f64> {
    use faer::linalg::matmul::matmul;
    let a = faer::MatRef::from_row_major_slice(a, a.len() / n, n);
    let mut out = faer::Mat::zeros(a.nrows(), x.ncols());
    matmul(&mut out, faer::Accum::Replace, a, x, 1.0, faer::Par::Seq);
    out
}

/// [`lanes`] of `gs`, [`LANES`] at a time.
fn lane_blocks(gs: &[&[f64]], n: usize) -> Vec<Vec<[f64; LANES]>> {
    gs.chunks(LANES).map(|b| lanes(b, n)).collect()
}

/// [`sum_row`] of each of the `count` vectors in `blocks`.
fn sum_row_blocks(row: &[Vec3], blocks: &[Vec<[f64; LANES]>], count: usize) -> Vec<Vec3> {
    let sums = blocks.iter().flat_map(|g| sum_row_lanes(row, g));
    sums.take(count).collect()
}

/// `rows[i][k]` as `[k][i]`, for `count` values of `k`.
fn per_vector(rows: &[Vec<Vec3>], count: usize) -> Vec<Vec<Vec3>> {
    (0..count)
        .map(|k| rows.iter().map(|r| r[k]).collect())
        .collect()
}

/// [`sum_row`] of every lane of `g`.
fn sum_row_lanes(row: &[Vec3], g: &[[f64; LANES]]) -> [Vec3; LANES] {
    let (mut x, mut y, mut z) = ([0.0; LANES], [0.0; LANES], [0.0; LANES]);
    for (a, c) in row.iter().zip(g) {
        for k in 0..LANES {
            x[k] += a.x * c[k];
            y[k] += a.y * c[k];
            z[k] += a.z * c[k];
        }
    }
    std::array::from_fn(|k| Vec3::new(x[k], y[k], z[k]))
}

/// `WCSRD_U(K,I,1)*VINF(1) + ... + WCSRD_U(K,I,6)*WROT(3)`, left to right.
pub(crate) fn at_state(units: &[Vec3], flow: &Flow) -> Vec3 {
    let w = [
        flow.vinf.x,
        flow.vinf.y,
        flow.vinf.z,
        flow.wrot.x,
        flow.wrot.y,
        flow.wrot.z,
    ];
    let comp = |f: fn(&Vec3) -> f64| {
        let mut s = f(&units[0]) * w[0];
        for u in 1..UNITS {
            s += f(&units[u]) * w[u];
        }
        s
    };
    Vec3::new(comp(|v| v.x), comp(|v| v.y), comp(|v| v.z))
}

fn add(a: &[Vec3], b: &[Vec3]) -> Vec<Vec3> {
    a.iter()
        .zip(b)
        .map(|(p, q)| Vec3::new(p.x + q.x, p.y + q.y, p.z + q.z))
        .collect()
}

/// AVL's `VELSUM`: the velocities at the circulation `circ` and flow `flow`
/// (the state [`crate::gamsum::gamsum`] was summed at). `bodies` holds the
/// bodies' unit velocities, or `None` without bodies (AVL's are then zero,
/// and are added all the same).
///
/// # Panics
/// If the matrices and the circulation disagree on the vortex count, or
/// `bodies` does not hold six entries per vortex.
// Ported from AVL 3.52 asetup.f: VELSUM
pub fn velsum(
    m: &VelocityMatrices,
    circ: &Circulation,
    bodies: Option<&BodyVelocities>,
    flow: &Flow,
) -> Velocities {
    let gs = circulations(circ);
    let all = at_points(
        sum_rows_many(&m.at_control, m.n, &gs),
        sum_rows_many(&m.at_bound, m.n, &gs),
    );
    of_state(m.n, all, circ, bodies, flow)
}

/// [`velsum`] at the bound legs only, for the forces (T3396): bit for bit
/// its numbers there, in half the time.
///
/// # Panics
/// As [`velsum`].
pub(crate) fn velsum_bound(
    m: &VelocityMatrices,
    circ: &Circulation,
    bodies: Option<&BodyVelocities>,
    flow: &Flow,
) -> Velocities {
    let all = at_bound(sum_rows_many(&m.at_bound, m.n, &circulations(circ)));
    of_state(m.n, all, circ, bodies, flow)
}

/// The state's circulation and its change per unit, control and design
/// variable: `VELSUM`'s right-hand sides, in the order [`of_state`] takes
/// their velocities.
fn circulations(circ: &Circulation) -> Vec<&[f64]> {
    std::iter::once(&circ.gam)
        .chain(&circ.gam_u)
        .chain(&circ.gam_d)
        .chain(&circ.gam_g)
        .map(|g| &g[..])
        .collect()
}

/// Each circulation's velocities at both kinds of points.
fn at_points(
    control: Vec<Vec<Vec3>>,
    bound: Vec<Vec<Vec3>>,
) -> impl Iterator<Item = PointVelocities> {
    let both = control.into_iter().zip(bound);
    both.map(|(control, bound)| PointVelocities { control, bound })
}

/// Each circulation's velocities at the bound legs, none elsewhere.
fn at_bound(bound: Vec<Vec<Vec3>>) -> impl Iterator<Item = PointVelocities> {
    bound.into_iter().map(|bound| PointVelocities {
        control: Vec::new(),
        bound,
    })
}

/// `VELSUM`'s results from the velocities of [`circulations`].
fn of_state(
    n: usize,
    mut all: impl Iterator<Item = PointVelocities>,
    circ: &Circulation,
    bodies: Option<&BodyVelocities>,
    flow: &Flow,
) -> Velocities {
    let v = all.next().expect("the state's circulation");
    let hv_unit = std::array::from_fn(|_| all.next().expect("one per unit"));
    let control = all.by_ref().take(circ.gam_d.len()).collect();
    let design = all.collect();
    with_bodies(n, v, hv_unit, control, design, bodies, flow)
}

/// [`velsum`] without holding the velocity matrices (T2826): each of their
/// rows is computed, summed against every circulation and dropped, so the
/// result is `velsum`'s of [`velocity_matrices`]`(mesh, beta, planes, core)`
/// bit for bit, for one state in a fraction of the memory.
///
/// # Panics
/// As [`velsum`].
pub fn velsum_once(
    mesh: &Mesh,
    options: (f64, &ImagePlanes, &CoreSize),
    circ: &Circulation,
    bodies: Option<&BodyVelocities>,
    flow: &Flow,
) -> Velocities {
    let mut all = velsum_once_states(mesh, options, &[(circ, flow)], bodies);
    all.pop().expect("one state")
}

/// [`velsum_once`] of several states of one setup, each a circulation and
/// its flow (T3581): every pair of vortices is computed once for all of
/// them, and each result is [`velsum_once`]'s bit for bit.
///
/// # Panics
/// As [`velsum`].
pub fn velsum_once_states(
    mesh: &Mesh,
    options: (f64, &ImagePlanes, &CoreSize),
    states: &[(&Circulation, &Flow)],
    bodies: Option<&BodyVelocities>,
) -> Vec<Velocities> {
    let gs: Vec<&[f64]> = states.iter().flat_map(|(c, _)| circulations(c)).collect();
    let mut all = at_points(
        sums_once(mesh, options, &gs, false),
        sums_once(mesh, options, &gs, true),
    );
    let states: Vec<StateOf> = states.iter().map(|&(c, f)| (c, f, bodies)).collect();
    of_states(mesh.vortices.len(), &mut all, &states)
}

/// A state's circulation and flow, and the bodies' velocities of its setup.
pub(crate) type StateOf<'a> = (&'a Circulation, &'a Flow, Option<&'a BodyVelocities>);

/// [`velsum_once_states`] at the bound legs only, as [`velsum_bound`]; the
/// states may be of setups about several reference points (T3632).
///
/// # Panics
/// As [`velsum`].
pub(crate) fn velsum_once_bound_states(
    mesh: &Mesh,
    options: (f64, &ImagePlanes, &CoreSize),
    states: &[StateOf],
) -> Vec<Velocities> {
    let gs: Vec<&[f64]> = states.iter().flat_map(|(c, ..)| circulations(c)).collect();
    let mut all = at_bound(sums_once(mesh, options, &gs, true));
    of_states(mesh.vortices.len(), &mut all, states)
}

/// [`of_state`] of each of `states` in turn, from the velocities of all
/// their [`circulations`].
fn of_states(
    n: usize,
    all: &mut impl Iterator<Item = PointVelocities>,
    states: &[StateOf],
) -> Vec<Velocities> {
    let each = states.iter().map(|(circ, flow, bodies)| {
        let own = all.by_ref().take(circulations(circ).len());
        of_state(n, own, circ, *bodies, flow)
    });
    each.collect()
}

/// [`velsum_once`] at the bound legs only, as [`velsum_bound`].
///
/// # Panics
/// As [`velsum`].
pub(crate) fn velsum_once_bound(
    mesh: &Mesh,
    options: (f64, &ImagePlanes, &CoreSize),
    circ: &Circulation,
    bodies: Option<&BodyVelocities>,
    flow: &Flow,
) -> Velocities {
    let mut all = velsum_once_bound_states(mesh, options, &[(circ, flow, bodies)]);
    all.pop().expect("one state")
}

/// The velocities each circulation of `gs` induces at the control points, or
/// with `bound` at the bound legs, from rows of the velocity matrix that are
/// computed, summed against all of `gs` and dropped.
fn sums_once(
    mesh: &Mesh,
    (beta, planes, core): (f64, &ImagePlanes, &CoreSize),
    gs: &[&[f64]],
    bound: bool,
) -> Vec<Vec<Vec3>> {
    let hs = horseshoes(mesh);
    let blocks = lane_blocks(gs, hs.len());
    let points = if bound {
        bound_points(mesh)
    } else {
        control_points(mesh)
    };
    let rows = crate::influence::vvor_map_rows(beta, planes, core, &hs, &points, bound, |row| {
        sum_row_blocks(row, &blocks, gs.len())
    });
    per_vector(&rows, gs.len())
}

/// `VELSUM`'s results from the horseshoe velocities: the bodies' part at
/// the state, the totals and the unit sensitivities with the bodies' unit
/// velocities added.
fn with_bodies(
    n: usize,
    v: PointVelocities,
    hv_unit: [PointVelocities; UNITS],
    control: Vec<PointVelocities>,
    design: Vec<PointVelocities>,
    bodies: Option<&BodyVelocities>,
    flow: &Flow,
) -> Velocities {
    let zeros = BodyVelocities {
        at_control: vec![Vec3::ZERO; n * UNITS],
        at_bound: vec![Vec3::ZERO; n * UNITS],
    };
    let b = bodies.unwrap_or(&zeros);
    assert_eq!(b.at_control.len(), n * UNITS, "six WCSRD_U per vortex");
    assert_eq!(b.at_bound.len(), n * UNITS, "six WVSRD_U per vortex");
    // As many control points as the horseshoes' velocities have.
    let at_control = &b.at_control[..v.control.len() * UNITS];
    let srd = PointVelocities {
        control: at_control
            .chunks(UNITS)
            .map(|u| at_state(u, flow))
            .collect(),
        bound: b
            .at_bound
            .chunks(UNITS)
            .map(|u| at_state(u, flow))
            .collect(),
    };
    let total = PointVelocities {
        control: add(&v.control, &srd.control),
        bound: add(&v.bound, &srd.bound),
    };
    let unit = std::array::from_fn(|u| {
        let vu = &hv_unit[u];
        let pick =
            |all: &[Vec3]| -> Vec<Vec3> { all.chunks(UNITS).map(|units| units[u]).collect() };
        PointVelocities {
            control: add(&vu.control, &pick(at_control)),
            bound: add(&vu.bound, &pick(&b.at_bound)),
        }
    });
    Velocities {
        total,
        bodies: srd,
        unit,
        control,
        design,
        horseshoes: v,
        horseshoes_unit: hv_unit,
    }
}

/// The velocities of the unit solutions, summed once per geometry: entry
/// `unit[u]` is `WC_GAM . GAM_U_0(u)` at the control points and
/// `WV_GAM . GAM_U_0(u)` at the bound-leg midpoints, and `control[n][u]`,
/// `design[n][u]` the same for `GAM_U_D`, `GAM_U_G`. Velocity is linear
/// in circulation, so `VELSUM`'s horseshoe velocities at any state are
/// sums of these with the deflections and the flow (improvement plan B2a;
/// not in AVL, which sums `WC_GAM` against the state's circulation each
/// time).
#[derive(Debug, Clone, PartialEq)]
pub struct UnitVelocities {
    /// Per unit, from `GAM_U_0`.
    pub unit: [PointVelocities; UNITS],
    /// Per control variable and unit, from `GAM_U_D`.
    pub control: Vec<[PointVelocities; UNITS]>,
    /// Per design variable and unit, from `GAM_U_G`.
    pub design: Vec<[PointVelocities; UNITS]>,
}

/// [`UnitVelocities`] of the velocity matrices `m` and the unit solutions
/// `sol` (each sum as [`velsum`]'s, rows in parallel).
///
/// # Panics
/// If the matrices and the solutions disagree on the vortex count.
#[must_use]
pub fn unit_velocities(m: &VelocityMatrices, sol: &UnitSolutions) -> UnitVelocities {
    let gs = unit_circulations(sol);
    let at = at_points(
        sum_rows_many(&m.at_control, m.n, &gs),
        sum_rows_many(&m.at_bound, m.n, &gs),
    );
    of_units(at, sol)
}

/// [`unit_velocities`] at the bound legs only, as [`velsum_bound`].
///
/// # Panics
/// As [`unit_velocities`].
pub(crate) fn unit_velocities_bound(m: &VelocityMatrices, sol: &UnitSolutions) -> UnitVelocities {
    let gs = unit_circulations(sol);
    of_units(at_bound(sum_rows_many(&m.at_bound, m.n, &gs)), sol)
}

/// [`unit_velocities_bound`] to rounding, in a third of the time (T3387).
///
/// # Panics
/// As [`unit_velocities`].
pub(crate) fn unit_velocities_blocked(m: &VelocityMatrices, sol: &UnitSolutions) -> UnitVelocities {
    let gs = unit_circulations(sol);
    of_units(at_bound(sum_rows_blocked(&m.at_bound, m.n, &gs)), sol)
}

/// [`unit_velocities`] of [`velocity_matrices`]`(mesh, beta, planes, core)`,
/// bit for bit, without holding the matrices (T2814, as [`velsum_once`]).
///
/// # Panics
/// As [`unit_velocities`].
#[must_use]
pub fn unit_velocities_once(
    mesh: &Mesh,
    options: (f64, &ImagePlanes, &CoreSize),
    sol: &UnitSolutions,
) -> UnitVelocities {
    let gs = unit_circulations(sol);
    let at = at_points(
        sums_once(mesh, options, &gs, false),
        sums_once(mesh, options, &gs, true),
    );
    of_units(at, sol)
}

/// [`unit_velocities_once`] at the bound legs only, as [`velsum_bound`].
///
/// # Panics
/// As [`unit_velocities`].
pub(crate) fn unit_velocities_once_bound(
    mesh: &Mesh,
    options: (f64, &ImagePlanes, &CoreSize),
    sol: &UnitSolutions,
) -> UnitVelocities {
    let gs = unit_circulations(sol);
    of_units(at_bound(sums_once(mesh, options, &gs, true)), sol)
}

/// Every unit solution: `GAM_U_0`, then `GAM_U_D` and `GAM_U_G`.
fn unit_circulations(sol: &UnitSolutions) -> Vec<&[f64]> {
    let all = std::iter::once(&sol.g0).chain(&sol.gd).chain(&sol.gg);
    all.flatten().map(|g| &g[..]).collect()
}

/// The [`UnitVelocities`] from the velocities of [`unit_circulations`].
fn of_units(mut at: impl Iterator<Item = PointVelocities>, sol: &UnitSolutions) -> UnitVelocities {
    let mut per_unit = || -> [PointVelocities; UNITS] {
        std::array::from_fn(|_| at.next().expect("one per unit solution"))
    };
    UnitVelocities {
        unit: per_unit(),
        control: sol.gd.iter().map(|_| per_unit()).collect(),
        design: sol.gg.iter().map(|_| per_unit()).collect(),
    }
}

/// `sum_k parts[k].1 * parts[k].0`, point by point, the terms in order.
fn combine(parts: &[(&PointVelocities, f64)]) -> PointVelocities {
    let sum = |pick: fn(&PointVelocities) -> &[Vec3]| -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; pick(parts[0].0).len()];
        for (p, w) in parts {
            for (o, a) in out.iter_mut().zip(pick(p)) {
                o.x += a.x * w;
                o.y += a.y * w;
                o.z += a.z * w;
            }
        }
        out
    };
    PointVelocities {
        control: sum(|p| &p.control),
        bound: sum(|p| &p.bound),
    }
}

/// [`velsum`]'s results at deflections `delcon`, `deldes` and flow `flow`
/// from the [`UnitVelocities`] of the geometry, in O(N) per state
/// (improvement plan B2b): the horseshoe velocities per unit are
/// `unit[u] + sum_n delcon[n] * control[n][u] + sum_n deldes[n] *
/// design[n][u]` (the [`crate::gamsum()`] sum moved through the linear
/// `WC_GAM`, `WV_GAM`), the state's and the control and design ones their
/// sums with the flow. Equal to [`velsum`] at [`crate::gamsum()`]'s
/// circulation to round-off, not bit for bit (the sums run in another
/// order), so the AVL-compatible solve keeps [`velsum`].
///
/// # Panics
/// If `delcon` / `deldes` are shorter than the control / design parts,
/// or `bodies` does not hold six entries per vortex.
#[must_use]
pub fn velsum_fast(
    uv: &UnitVelocities,
    bodies: Option<&BodyVelocities>,
    delcon: &[f64],
    deldes: &[f64],
    flow: &Flow,
) -> Velocities {
    assert!(delcon.len() >= uv.control.len(), "one DELCON per control");
    assert!(deldes.len() >= uv.design.len(), "one DELDES per design");
    let n = uv.unit[0].bound.len();
    let w = [
        flow.vinf.x,
        flow.vinf.y,
        flow.vinf.z,
        flow.wrot.x,
        flow.wrot.y,
        flow.wrot.z,
    ];
    let hv_unit: [PointVelocities; UNITS] = std::array::from_fn(|u| {
        let mut parts = vec![(&uv.unit[u], 1.0)];
        parts.extend(uv.control.iter().zip(delcon).map(|(c, d)| (&c[u], *d)));
        parts.extend(uv.design.iter().zip(deldes).map(|(g, d)| (&g[u], *d)));
        combine(&parts)
    });
    let with_flow = |p: &[PointVelocities; UNITS]| -> PointVelocities {
        combine(&p.iter().zip(w).collect::<Vec<_>>())
    };
    let v = with_flow(&hv_unit);
    let control = uv.control.iter().map(with_flow).collect();
    let design = uv.design.iter().map(with_flow).collect();
    with_bodies(n, v, hv_unit, control, design, bodies, flow)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T3396: the sums for the forces are `VELSUM`'s at the bound legs bit
    /// for bit, with bodies and without, from the matrices, without them and
    /// from the unit solutions' velocities; none at the control points.
    #[test]
    fn the_sums_for_the_forces_are_velsums() {
        let dir = volar_testdata::runs_dir();
        let text = std::fs::read_to_string(dir.join("supra.avl")).unwrap();
        let text = volar_testdata::with_chordwise(&text, 2);
        let file = volar_io::avl::parse_avl(&text).unwrap();
        let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
        let (n, value) = (mesh.vortices.len(), |k: usize| {
            (k % 101) as f64 / 50.0 - 1.0
        });
        let (planes, core) = (
            crate::aic::image_planes(&file.header),
            crate::aic::core_size(&file.header),
        );
        let options = (0.9, &planes, &core);
        let mats = velocity_matrices(&mesh, 0.9, &planes, &core);
        let gamma = |s: usize| -> Vec<f64> { (0..n).map(|k| value(37 * k + 11 * s)).collect() };
        let units = |s: usize| std::array::from_fn(|u| gamma(s + u));
        let circ = Circulation {
            gam: gamma(1),
            gam_u: units(2),
            gam_d: vec![gamma(9), gamma(10)],
            gam_g: vec![gamma(11)],
        };
        let sol = UnitSolutions {
            g0: units(20),
            gd: vec![units(30), units(40)],
            gg: vec![units(50)],
            warning: None,
        };
        let flow = Flow {
            vinf: Vec3::new(0.99, 0.02, 0.1),
            wrot: Vec3::new(0.01, -0.03, 0.02),
        };
        let v3 = |k: usize| Vec3::new(value(k), value(7 * k + 1), value(3 * k + 2));
        let body = BodyVelocities {
            at_control: (0..n * UNITS).map(v3).collect(),
            at_bound: (n * UNITS..2 * n * UNITS).map(v3).collect(),
        };
        let only_bound = |mut v: Velocities| {
            let all = [&mut v.total, &mut v.bodies, &mut v.horseshoes];
            let all = all
                .into_iter()
                .chain(&mut v.unit)
                .chain(&mut v.horseshoes_unit);
            for p in all.chain(&mut v.control).chain(&mut v.design) {
                assert_eq!((p.control.len(), p.bound.len()), (n, n));
                p.control.clear();
            }
            v
        };
        let uv = unit_velocities(&mats, &sol);
        let uv_bound = unit_velocities_bound(&mats, &sol);
        assert_eq!(unit_velocities_once_bound(&mesh, options, &sol), uv_bound);
        for bodies in [None, Some(&body)] {
            let want = only_bound(velsum(&mats, &circ, bodies, &flow));
            assert_eq!(velsum_bound(&mats, &circ, bodies, &flow), want);
            assert_eq!(
                velsum_once_bound(&mesh, options, &circ, bodies, &flow),
                want
            );
            let (d, g) = ([1.0, -2.0], [0.5]);
            let want = only_bound(velsum_fast(&uv, bodies, &d, &g, &flow));
            assert_eq!(velsum_fast(&uv_bound, bodies, &d, &g, &flow), want);
        }
    }

    /// T3387: the blocked products are the plain sums to rounding, for
    /// sizes on either side of a block, one vector to many; and the same
    /// bits on one thread as on several.
    #[test]
    fn blocked_sums_are_the_plain_ones() {
        let value = |k: usize| ((k * 7919 + 13) % 1009) as f64 / 504.5 - 1.0;
        let one = rayon::ThreadPoolBuilder::new().num_threads(1);
        let one = one.build().unwrap();
        for n in [0, 1, 7, 8, 9, 100] {
            let w: Vec<Vec3> = (0..n * n)
                .map(|k| Vec3::new(value(k), value(3 * k + 1), value(5 * k + 2)))
                .collect();
            for count in [1, 6, 8, 36] {
                let gs: Vec<Vec<f64>> = (0..count)
                    .map(|k| (0..n).map(|j| value(11 * j + 17 * k)).collect())
                    .collect();
                let gs: Vec<&[f64]> = gs.iter().map(|g| &g[..]).collect();
                let plain = sum_rows_many(&w, n, &gs);
                let blocked = sum_rows_blocked(&w, n, &gs);
                assert_eq!((plain.len(), blocked.len()), (count, count));
                let off = |a: f64, b: f64| (a - b).abs();
                for (p, b) in plain.iter().zip(&blocked) {
                    assert_eq!((p.len(), b.len()), (n, n));
                    // n terms of at most 1, n additions.
                    let bound = f64::EPSILON * (n * n) as f64;
                    for (p, b) in p.iter().zip(b) {
                        let worst = off(p.x, b.x).max(off(p.y, b.y)).max(off(p.z, b.z));
                        assert!(worst <= bound, "{n} {count}: {worst:e}");
                    }
                }
                assert_eq!(one.install(|| sum_rows_blocked(&w, n, &gs)), blocked);
            }
        }
    }
}
