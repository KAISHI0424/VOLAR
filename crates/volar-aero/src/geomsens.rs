//! Geometry sensitivities (T802, improvement plan B6a): the derivative of
//! every sweep output column ([`crate::sweep::OUTPUTS`] and
//! [`crate::sweep::DERIVATIVES`]) with respect to a model path
//! ([`volar_io::avl::set_model_value`], such as `WING.section2.chord`), by
//! central differences: the `.avl` file edited to `x + h` and `x - h`,
//! each meshed and solved at the same state, `(f(x + h) - f(x - h)) / 2h`.
//! The paths are done in parallel, each edited model's matrices taken from
//! the unedited one's where the edit leaves them
//! ([`crate::Prepared::with_moved`], T3039), and with `fast` its factors
//! too ([`crate::Prepared::with_moved_fast`], T3386). A VOLAR addition; the
//! adjoint is left for later (plan B6).

use crate::Prepared;
use crate::exec::{AxisOptions, CaseValues, RunConstraints, SolveError};
use crate::linsolve::BorderedLu;
use crate::sweep::{DERIVATIVES, OUTPUTS, PRINTED_MOMENTS, row_with_derivatives, solve_grid};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use volar_geom::mesh::Mesh;

/// The number of values a sensitivity holds: [`OUTPUTS`] then
/// [`DERIVATIVES`].
pub const COLUMNS: usize = OUTPUTS.len() + DERIVATIVES.len();

/// The default step of a path whose value is `x`: `1e-4 max(|x|, 1)`.
#[must_use]
pub fn default_step(x: f64) -> f64 {
    1e-4 * x.abs().max(1.0)
}

/// What one model path does to the outputs.
#[derive(Debug, Clone, PartialEq)]
pub struct Sensitivity {
    /// The model path.
    pub path: String,
    /// Its value in the file.
    pub value: f64,
    /// The step `h` used.
    pub step: f64,
    /// `d(column)/d(value)` for [`OUTPUTS`] then [`DERIVATIVES`], or why
    /// a side could not be built or solved.
    pub derivatives: Result<[f64; COLUMNS], String>,
}

/// Moves a state's Mach number, reference point and baseline drag with the
/// header of `edited`, as `file` was before one of its values changed
/// (T3244). A state set up from the header has the edited file's own; any
/// other moves by as much. A step from Mach 0 to below it goes above it
/// instead (T3262): the loads depend on the square of the Mach number, so
/// both sides are the same and the derivative there is 0.
fn follow(
    file: &volar_io::avl::AvlFile,
    edited: &volar_io::avl::AvlFile,
    mach: &mut f64,
    xyz_ref: &mut [f64; 3],
    cdref: &mut f64,
) {
    let (a, b) = (&file.header, &edited.header);
    let to = |x: &mut f64, from: f64, to: f64| {
        *x = if *x == from { to } else { *x + (to - from) };
    };
    let below = *mach < 0.0;
    to(mach, a.mach, b.mach);
    if !below {
        *mach = mach.abs();
    }
    for (x, (a, b)) in xyz_ref.iter_mut().zip(a.xyz_ref.iter().zip(&b.xyz_ref)) {
        to(x, *a, *b);
    }
    to(cdref, a.cdp_used(), b.cdp_used());
}

/// The outputs and derivatives of `file` (meshed in `model_dir`) at the
/// state `base` with design changes `deldes`, solved as a sweep row is
/// ([`solve_grid`]; `fast` as it takes it).
///
/// # Errors
/// The geometry's or the solve's message.
pub fn outputs(
    file: &volar_io::avl::AvlFile,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &CaseValues,
    deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
) -> Result<[f64; COLUMNS], String> {
    outputs_near(
        None,
        &mut None,
        file,
        Meshing::new(model_dir, latin1),
        base,
        deldes,
        axes,
        fast,
    )
}

/// How the models are meshed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Meshing<'a> {
    /// The folder airfoil files are read from.
    pub dir: &'a std::path::Path,
    /// Whether the file's names are Latin-1.
    pub latin1: bool,
    /// Also a model AVL's arrays are too small for (T3398:
    /// [`Mesh::from_avl_past_limits`]).
    pub past_limits: bool,
}

impl<'a> Meshing<'a> {
    /// As AVL does, within its limits.
    fn new(dir: &'a std::path::Path, latin1: bool) -> Self {
        Self {
            dir,
            latin1,
            past_limits: false,
        }
    }

    fn mesh(self, file: &volar_io::avl::AvlFile) -> Result<Mesh, String> {
        let build = if self.past_limits {
            Mesh::from_avl_past_limits
        } else {
            Mesh::from_avl
        };
        build(file, self.dir, self.latin1).map_err(|e| format!("geometry: {e}"))
    }
}

/// The unedited model's mesh and setup, which the edited ones take what
/// they leave unchanged from (T3039).
struct Near {
    mesh: Mesh,
    setup: Prepared,
    /// `Some` with the fast setups (T3386): the unedited matrix's factors
    /// without the vortices that a path moves, the last used first.
    borders: Option<Mutex<VecDeque<Arc<BorderedLu>>>>,
}

/// The mesh and the setup of a path's last side. The next one moves the
/// same vortices and takes over the matrices (T3386): the copies of a large
/// airplane's cost as much as the changes.
type Work = Option<(Mesh, Prepared)>;

impl Near {
    /// `file`'s setup at the Mach number and reference point of the state
    /// to solve, for `paths` paths: `None` for one path without `fast`,
    /// whose two solves would not pay for it, or when `file` can't be
    /// meshed or set up.
    fn new(
        file: &volar_io::avl::AvlFile,
        meshing: Meshing<'_>,
        (mach, xyz_ref): (f64, [f64; 3]),
        paths: usize,
        fast: bool,
    ) -> Option<Self> {
        if paths == 0 || (paths == 1 && !fast) {
            return None;
        }
        let mesh = meshing.mesh(file).ok()?;
        let setup = Prepared::new(file, &mesh, mach, xyz_ref, xyz_ref).ok()?;
        let borders = fast.then(Mutex::default);
        Some(Self {
            mesh,
            setup,
            borders,
        })
    }

    /// The setup of `mesh`, meshed from an edited `file`: bit for bit a new
    /// one's, or with the fast setups equal to rounding. `last` is the path's last side,
    /// if any.
    fn setup(
        &self,
        last: Work,
        file: &volar_io::avl::AvlFile,
        mesh: &Mesh,
    ) -> Result<Prepared, SolveError> {
        let border = self.border(mesh, last.as_ref().map(|(old, _)| old));
        match (border, last) {
            (Some(b), Some((old, s))) => s.into_moved_fast(&b, &old, file, mesh),
            (Some(b), None) => self.setup.with_moved_fast(&b, &self.mesh, file, mesh),
            (None, Some((old, s))) => s.into_moved(&old, file, mesh),
            (None, None) => self.setup.with_moved(&self.mesh, file, mesh),
        }
    }

    /// The unedited matrix's factors without the vortices of `mesh` that
    /// moved, and those of `last` (T3386: a section's shift rounds a few
    /// vortices beside it in one side and not in the next): `None` without
    /// the fast setups. When nothing moved they are the whole matrix's
    /// factors; when more than half did there are none, and each side
    /// factors its own matrix for no more time.
    fn border(&self, mesh: &Mesh, last: Option<&Mesh>) -> Option<Arc<BorderedLu>> {
        let borders = self.borders.as_ref()?;
        let mut moved = crate::aic::changed_vortices(&self.mesh, mesh)?;
        if let Some(last) = last {
            moved.extend(crate::aic::changed_vortices(&self.mesh, last)?);
            moved.sort_unstable();
            moved.dedup();
        }
        if 2 * moved.len() > mesh.vortices.len() {
            moved = (0..mesh.vortices.len()).collect();
        }
        let recent = |b: &mut VecDeque<Arc<BorderedLu>>| {
            let k = b.iter().position(|b| b.moving() == moved)?;
            let hit = b.remove(k)?;
            b.push_front(Arc::clone(&hit));
            Some(hit)
        };
        if let Some(hit) = recent(&mut borders.lock().expect("no panic with the lock")) {
            return Some(hit);
        }
        // Not under the lock: a thread that waits for this one's factors may
        // take up another path, which asks for the lock again.
        let new = Arc::new(self.setup.bordered(&moved).ok()?);
        let mut borders = borders.lock().expect("no panic with the lock");
        if let Some(hit) = recent(&mut borders) {
            return Some(hit);
        }
        borders.push_front(Arc::clone(&new));
        // Neighbouring paths move the same vortices: one for each thread.
        borders.truncate(rayon::current_num_threads() + 1);
        Some(new)
    }
}

/// [`outputs`], from `near`'s setup when given; `work` is the path's last
/// side, replaced by this one.
#[allow(clippy::too_many_arguments)]
fn outputs_near(
    near: Option<&Near>,
    work: &mut Work,
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    base: &CaseValues,
    deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
) -> Result<[f64; COLUMNS], String> {
    let mesh = meshing.mesh(file)?;
    let p = base.point(&file.header, axes);
    let r = match near {
        // One state: the unit velocities of `solve_fast` don't pay.
        Some(n) if n.setup.serves(&p) => n.setup(work.take(), file, &mesh).and_then(|s| {
            let r = s.solve(file, &mesh, &p, deldes);
            *work = Some((mesh, s));
            r
        }),
        _ => {
            let (mut r, _) = solve_grid(file, &mesh, std::slice::from_ref(&p), deldes, fast);
            r.pop().expect("one state")
        }
    };
    let refs = crate::exec::references(&file.header);
    let row = row_with_derivatives(&p, &r, refs, axes);
    let v = row.result?;
    let d = row.derivatives.unwrap_or([f64::NAN; 6]);
    let mut out = [0.0; COLUMNS];
    out[..OUTPUTS.len()].copy_from_slice(&v);
    out[OUTPUTS.len()..].copy_from_slice(&d);
    Ok(out)
}

/// One path's central differences of any outputs: [`Sensitivity`] and
/// [`Estimated`] for as many columns as the evaluation gives.
struct Differences {
    path: String,
    value: f64,
    step: f64,
    derivatives: Result<Vec<f64>, String>,
    error: Vec<f64>,
    relative_error: f64,
    halvings: u32,
}

/// Each path's value in `file` and its starting step.
fn starts(
    file: &volar_io::avl::AvlFile,
    paths: &[(String, Option<f64>)],
) -> Result<Vec<(f64, f64)>, String> {
    let mut starts = Vec::with_capacity(paths.len());
    for (path, step) in paths {
        let x = volar_io::avl::model_value(file, path)?;
        let h = step.unwrap_or_else(|| default_step(x));
        if !(h.is_finite() && h > 0.0) {
            return Err(format!("`{path}`: the step must be positive, not {h}"));
        }
        starts.push((x, h));
    }
    Ok(starts)
}

/// Evaluates an edited `.avl` file: its outputs or why there are none. One
/// path's sides share the [`Work`].
type Evaluate<'a> =
    &'a (dyn Fn(&volar_io::avl::AvlFile, &mut Work) -> Result<Vec<f64>, String> + Sync);

/// `eval` of `file` with `path` at `v`.
fn side(
    file: &volar_io::avl::AvlFile,
    path: &str,
    v: f64,
    eval: Evaluate<'_>,
    work: &mut Work,
) -> Result<Vec<f64>, String> {
    let mut f = file.clone();
    volar_io::avl::set_model_value(&mut f, path, v).expect("checked by starts");
    eval(&f, work)
}

/// The fewest vortices with which the paths are solved one after another
/// (T3398): setting up such a lattice keeps every thread busy by itself, and
/// a setup for each thread would take many gigabytes (b737 at twice its
/// counts, 6020 vortices: 2 GB each).
pub const PATH_ALONE_MIN: usize = 4000;

/// How many of `paths` paths a thread takes at least: all of them from
/// [`PATH_ALONE_MIN`] vortices on, else one.
fn per_thread(near: Option<&Near>, paths: usize) -> usize {
    match near {
        Some(n) if n.mesh.vortices.len() >= PATH_ALONE_MIN => paths,
        _ => 1,
    }
}

/// Central differences of `eval` over `paths`, in parallel, each thread
/// taking at least `per_thread`.
fn differences(
    file: &volar_io::avl::AvlFile,
    paths: &[(String, Option<f64>)],
    per_thread: usize,
    eval: Evaluate<'_>,
) -> Result<Vec<Differences>, String> {
    use rayon::prelude::*;
    let starts = starts(file, paths)?;
    Ok(paths
        .par_iter()
        .zip(starts)
        .with_min_len(per_thread)
        .map(|((path, _), (x, h))| {
            // The values actually set, so the divisor is their exact
            // difference.
            let (up, down) = (x + h, x - h);
            let work = &mut None;
            let derivatives = side(file, path, up, eval, work).and_then(|plus| {
                let minus = side(file, path, down, eval, work)?;
                Ok(plus
                    .iter()
                    .zip(&minus)
                    .map(|(p, m)| (p - m) / (up - down))
                    .collect())
            });
            Differences {
                path: path.clone(),
                value: x,
                step: h,
                derivatives,
                error: Vec::new(),
                relative_error: f64::NAN,
                halvings: 0,
            }
        })
        .collect())
}

/// [`differences`] with [`estimated_sensitivities`]' step control.
fn estimated_differences(
    file: &volar_io::avl::AvlFile,
    paths: &[(String, Option<f64>)],
    tol: f64,
    per_thread: usize,
    eval: Evaluate<'_>,
) -> Result<Vec<Differences>, String> {
    use rayon::prelude::*;
    if !(tol.is_finite() && tol > 0.0) {
        return Err(format!("the tolerance must be positive, not {tol}"));
    }
    let starts = starts(file, paths)?;
    let center = eval(file, &mut None);
    Ok(paths
        .par_iter()
        .zip(starts)
        .with_min_len(per_thread)
        .map(|((path, _), (x, h0))| {
            let mut work = None;
            let mut diff = |h: f64| -> Result<(Vec<f64>, f64), String> {
                let (up, down) = (x + h, x - h);
                let plus = side(file, path, up, eval, &mut work)?;
                let minus = side(file, path, down, eval, &mut work)?;
                let big = plus
                    .iter()
                    .zip(&minus)
                    .fold(0.0f64, |m, (p, q)| m.max(p.abs()).max(q.abs()));
                let d = plus
                    .iter()
                    .zip(&minus)
                    .map(|(p, q)| (p - q) / (up - down))
                    .collect();
                Ok((d, big))
            };
            let fail = |e: String, h: f64| Differences {
                path: path.clone(),
                value: x,
                step: h,
                derivatives: Err(e),
                error: Vec::new(),
                relative_error: f64::NAN,
                halvings: 0,
            };
            let center = match &center {
                Ok(c) => c,
                Err(e) => return fail(e.clone(), h0),
            };
            let mut wide = match diff(2.0 * h0) {
                Ok(d) => d,
                Err(e) => return fail(e, h0),
            };
            let mut best: Option<(f64, Differences)> = None;
            let mut h = h0;
            for halvings in 0..=MAX_HALVINGS {
                let narrow = match diff(h) {
                    Ok(d) => d,
                    Err(e) => return best.map_or_else(|| fail(e, h), |(_, b)| b),
                };
                let big = wide.1.max(narrow.1);
                let error: Vec<f64> = wide
                    .0
                    .iter()
                    .zip(&narrow.0)
                    .map(|(w, n)| (w - n).abs() / 3.0 + 4.0 * f64::EPSILON * big / h)
                    .collect();
                let worst = (0..error.len()).fold(0.0f64, |m, k| {
                    let scale = center[k].abs().max(narrow.0[k].abs()).max(1e-3);
                    m.max(error[k] / scale)
                });
                if best.as_ref().is_none_or(|(w, _)| worst < *w) {
                    let this = Differences {
                        path: path.clone(),
                        value: x,
                        step: h,
                        derivatives: Ok(narrow.0.clone()),
                        error,
                        relative_error: worst,
                        halvings,
                    };
                    best = Some((worst, this));
                }
                if worst <= tol {
                    break;
                }
                wide = narrow;
                h /= 2.0;
            }
            best.expect("one step tried").1
        })
        .collect())
}

/// The outputs' array from as many values.
fn array(v: &[f64]) -> [f64; COLUMNS] {
    v.try_into().expect("one value per column")
}

impl From<Differences> for Sensitivity {
    fn from(d: Differences) -> Self {
        Self {
            path: d.path,
            value: d.value,
            step: d.step,
            derivatives: d.derivatives.map(|v| array(&v)),
        }
    }
}

/// The sensitivities of the outputs to each `(path, step)` of `paths` (a
/// `None` step takes [`default_step`] of the path's value), by central
/// differences on `file` at the state `base`, the paths in parallel. The
/// header's `Mach`, `Xref`, `Yref`, `Zref` and `CDp` move the state's own
/// Mach number, reference point and baseline drag (T3244). With `fast`, a
/// path that moves at most half of the vortices takes its sides from the
/// factors of `file`'s own matrix (T3386), and every path's solves are
/// blocked: equal to rounding, not bit for bit.
///
/// # Errors
/// The first path that names no value of `file`
/// ([`volar_io::avl::model_value`]'s message). A side that can't be meshed
/// or solved gives that path's [`Sensitivity::derivatives`] its message.
#[allow(clippy::too_many_arguments)]
pub fn sensitivities(
    file: &volar_io::avl::AvlFile,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &CaseValues,
    deldes: &[f64],
    paths: &[(String, Option<f64>)],
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<Sensitivity>, String> {
    let meshing = Meshing::new(model_dir, latin1);
    let state = (base.mach, base.xyz_ref);
    let near = Near::new(file, meshing, state, paths.len(), fast);
    let per_thread = per_thread(near.as_ref(), paths.len());
    let eval = |f: &volar_io::avl::AvlFile, work: &mut Work| {
        let mut base = base.clone();
        follow(file, f, &mut base.mach, &mut base.xyz_ref, &mut base.cdo);
        outputs_near(near.as_ref(), work, f, meshing, &base, deldes, axes, fast).map(|v| v.to_vec())
    };
    let d = differences(file, paths, per_thread, &eval)?;
    Ok(d.into_iter().map(Sensitivity::from).collect())
}

/// A sensitivity with its error estimate (T803, plan B6b).
#[derive(Debug, Clone, PartialEq)]
pub struct Estimated {
    /// The derivatives at the step finally used ([`Sensitivity::step`]).
    pub sensitivity: Sensitivity,
    /// Each column's error bound: Richardson's estimate of the central
    /// difference's truncation error, `|D(2h) - D(h)| / 3`, plus a
    /// rounding term `4 eps max(|f(x ± 2h)|, |f(x ± h)|) / h`.
    pub error: [f64; COLUMNS],
    /// The largest of [`Self::error`] over its column's scale, which the
    /// step control compares with the tolerance (T1559; NaN for a path
    /// whose sides could not be solved).
    pub relative_error: f64,
    /// How many times the starting step was halved.
    pub halvings: u32,
}

/// The most halvings [`estimated_sensitivities`] tries.
pub const MAX_HALVINGS: u32 = 8;

/// [`sensitivities`] with step-size control: for each path, central
/// differences at `2h` and `h` (starting from `step`, or
/// [`default_step`]) give the derivative `D(h)` and its error bound
/// ([`Estimated::error`]); while some column's bound is above `tol` times
/// that column's scale (`max(|f(x)|, |D(h)|, 1e-3)`), the step is halved,
/// at most [`MAX_HALVINGS`] times, keeping the step whose largest
/// relative bound was smallest. Paths in parallel.
///
/// # Errors
/// As [`sensitivities`]; also a `tol` that is not positive.
#[allow(clippy::too_many_arguments)]
pub fn estimated_sensitivities(
    file: &volar_io::avl::AvlFile,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &CaseValues,
    deldes: &[f64],
    paths: &[(String, Option<f64>)],
    tol: f64,
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<Estimated>, String> {
    let meshing = Meshing::new(model_dir, latin1);
    estimated_with(file, meshing, base, deldes, paths, tol, axes, fast)
}

/// [`estimated_sensitivities`], meshed as `meshing` says.
#[allow(clippy::too_many_arguments)]
pub(crate) fn estimated_with(
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    base: &CaseValues,
    deldes: &[f64],
    paths: &[(String, Option<f64>)],
    tol: f64,
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<Estimated>, String> {
    let state = (base.mach, base.xyz_ref);
    let near = Near::new(file, meshing, state, paths.len(), fast);
    let per_thread = per_thread(near.as_ref(), paths.len());
    let eval = |f: &volar_io::avl::AvlFile, work: &mut Work| {
        let mut base = base.clone();
        follow(file, f, &mut base.mach, &mut base.xyz_ref, &mut base.cdo);
        outputs_near(near.as_ref(), work, f, meshing, &base, deldes, axes, fast).map(|v| v.to_vec())
    };
    let d = estimated_differences(file, paths, tol, per_thread, &eval)?;
    Ok(d.into_iter()
        .map(|d| Estimated {
            error: if d.error.is_empty() {
                [f64::NAN; COLUMNS]
            } else {
                array(&d.error)
            },
            relative_error: d.relative_error,
            halvings: d.halvings,
            sensitivity: d.into(),
        })
        .collect())
}

/// The sensitivity of a trimmed state's columns ([`trimmed_columns`]) to
/// one model path (T1557).
#[derive(Debug, Clone, PartialEq)]
pub struct TrimmedSensitivity {
    /// The model path.
    pub path: String,
    /// Its value in the file.
    pub value: f64,
    /// The step used.
    pub step: f64,
    /// `d(column)/d(value)` for each of [`trimmed_columns`], or why a side
    /// could not be built or trimmed.
    pub derivatives: Result<Vec<f64>, String>,
    /// Each column's error bound as [`Estimated::error`]; empty without a
    /// tolerance or when `derivatives` is an error.
    pub error: Vec<f64>,
    /// As [`Estimated::relative_error`]; NaN where `error` is empty.
    pub relative_error: f64,
    /// How many times the starting step was halved.
    pub halvings: u32,
}

/// The columns of a trimmed state (T1557): [`OUTPUTS`], [`DERIVATIVES`],
/// [`PRINTED_MOMENTS`] (T2602), then [`crate::sweep::trim_column`] of each variable `base` drives by
/// another constraint (`trim(alpha)`, `trim(elevator)`), in run-file order
/// and units. `controls` are the file's control names.
#[must_use]
pub fn trimmed_columns(base: &RunConstraints, controls: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = OUTPUTS
        .iter()
        .chain(&DERIVATIVES)
        .chain(&PRINTED_MOMENTS)
        .map(|c| (*c).to_string())
        .collect();
    out.extend(
        crate::sweep::trimmed_variables(&base.icon)
            .into_iter()
            .map(|v| crate::sweep::trim_column(crate::sweep::variable_name(v, controls))),
    );
    out
}

/// [`trimmed_columns`]' values of `file` (meshed in `model_dir`) trimmed to
/// `base`'s constraints from a fresh session, as `volar trim` trims a run
/// case ([`crate::exec::exec`] with [`crate::exec::TRIM_ITERATIONS`]).
///
/// # Errors
/// The geometry's or the trim's message.
pub fn trimmed_outputs(
    file: &volar_io::avl::AvlFile,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &RunConstraints,
    deldes: &[f64],
    axes: AxisOptions,
) -> Result<Vec<f64>, String> {
    trimmed_outputs_near(
        None,
        &mut None,
        file,
        Meshing::new(model_dir, latin1),
        base,
        deldes,
        axes,
        false,
    )
}

/// [`trimmed_outputs`], from `near`'s setup when given (`work` as in
/// [`outputs_near`]); with `fast`, trimmed as
/// [`crate::exec::exec_fast_with_setup`] does.
#[allow(clippy::too_many_arguments)]
fn trimmed_outputs_near(
    near: Option<&Near>,
    work: &mut Work,
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    base: &RunConstraints,
    deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<f64>, String> {
    let mesh = meshing.mesh(file)?;
    let start = crate::exec::Session::new().start(base, file.control_names().len());
    let (icon, conval, niter) = (&base.icon, &base.conval, crate::exec::TRIM_ITERATIONS);
    // A setup that can't be built is `exec`'s to refuse, in its own order.
    let setup = near
        .filter(|n| n.setup.serves(&start))
        .and_then(|n| n.setup(work.take(), file, &mesh).ok());
    let t = match &setup {
        Some(s) => {
            let trim = if fast {
                s.build_unit_velocities_blocked();
                crate::exec::exec_fast_with_setup
            } else {
                crate::exec::exec_with_setup
            };
            trim(s, file, &mesh, icon, conval, &start, deldes, niter, axes)
        }
        None => crate::exec::exec(
            file,
            &mesh,
            icon,
            conval,
            &start,
            deldes,
            niter,
            axes,
            base.xyz_ref,
        ),
    }
    .map_err(|e| e.to_string().trim_end().to_string());
    *work = setup.map(|s| (mesh, s));
    let t = t?;
    let refs = crate::exec::references(&file.header);
    let moments = crate::sweep::printed_moments(&t.point, &t.solution, refs, axes);
    let row = row_with_derivatives(&t.point, &Ok(t.solution), refs, axes);
    let mut out = row.result?.to_vec();
    out.extend(row.derivatives.unwrap_or([f64::NAN; 6]));
    out.extend(moments);
    let (bref, cref) = (file.header.bref_used(), file.header.cref_used());
    out.extend(
        crate::sweep::trimmed_variables(&base.icon)
            .into_iter()
            .map(|v| crate::sweep::run_file_value(&t.point, v, bref, cref, axes)),
    );
    Ok(out)
}

/// The sensitivities of a trimmed state (T1557): as [`sensitivities`], but
/// each side is trimmed again to `base`'s constraints, so a column's
/// derivative is that of the balanced airplane (CD at the same CL, say) and
/// the trimmed variables have derivatives of their own. With `tol`, the
/// steps and error bounds are [`estimated_sensitivities`]'. `fast` is
/// [`sensitivities`]'.
///
/// # Errors
/// As [`sensitivities`]; also a `tol` that is not positive.
#[allow(clippy::too_many_arguments)]
pub fn trimmed_sensitivities(
    file: &volar_io::avl::AvlFile,
    model_dir: &std::path::Path,
    latin1: bool,
    base: &RunConstraints,
    deldes: &[f64],
    paths: &[(String, Option<f64>)],
    tol: Option<f64>,
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<TrimmedSensitivity>, String> {
    let meshing = Meshing::new(model_dir, latin1);
    trimmed_with(file, meshing, base, deldes, paths, tol, axes, fast)
}

/// [`trimmed_sensitivities`], meshed as `meshing` says.
#[allow(clippy::too_many_arguments)]
pub(crate) fn trimmed_with(
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    base: &RunConstraints,
    deldes: &[f64],
    paths: &[(String, Option<f64>)],
    tol: Option<f64>,
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<TrimmedSensitivity>, String> {
    let state = (base.mach, base.xyz_ref);
    let near = Near::new(file, meshing, state, paths.len(), fast);
    let per_thread = per_thread(near.as_ref(), paths.len());
    let eval = |f: &volar_io::avl::AvlFile, work: &mut Work| {
        let mut base = base.clone();
        follow(file, f, &mut base.mach, &mut base.xyz_ref, &mut base.cdref);
        trimmed_outputs_near(near.as_ref(), work, f, meshing, &base, deldes, axes, fast)
    };
    let d = match tol {
        Some(tol) => estimated_differences(file, paths, tol, per_thread, &eval)?,
        None => differences(file, paths, per_thread, &eval)?,
    };
    Ok(d.into_iter()
        .map(|d| TrimmedSensitivity {
            path: d.path,
            value: d.value,
            step: d.step,
            derivatives: d.derivatives,
            error: d.error,
            relative_error: d.relative_error,
            halvings: d.halvings,
        })
        .collect())
}
