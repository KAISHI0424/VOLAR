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

use crate::exec::{AxisOptions, CaseValues, RunConstraints, SolveError};
use crate::linsolve::BorderedLu;
use crate::sweep::{DERIVATIVES, OUTPUTS, PRINTED_MOMENTS, row_with_derivatives, solve_grid};
use crate::{OperatingPoint, Prepared};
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
    let meshing = Meshing::new(model_dir, latin1);
    let mut at = outputs_near(
        None,
        &mut None,
        file,
        meshing,
        std::slice::from_ref(base),
        deldes,
        axes,
        fast,
    );
    at.pop().expect("one state").map(|v| array(&v))
}

/// How the models are meshed, and what their strips' drag comes from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Meshing<'a> {
    /// The folder airfoil files are read from.
    pub dir: &'a std::path::Path,
    /// Whether the file's names are Latin-1.
    pub latin1: bool,
    /// Also a model AVL's arrays are too small for (T3398:
    /// [`Mesh::from_avl_past_limits`]).
    pub past_limits: bool,
    /// T3413: section polars, which every state is trimmed with, each side's
    /// strips by its own mesh. Only the trimmed sensitivities take them. With
    /// a wave drag its share of CD comes after [`trimmed_columns`]' values
    /// (T3615).
    pub polars: Option<&'a crate::sweep::PolarBase>,
}

impl<'a> Meshing<'a> {
    /// As AVL does, within its limits.
    pub(crate) fn new(dir: &'a std::path::Path, latin1: bool) -> Self {
        Self {
            dir,
            latin1,
            past_limits: false,
            polars: None,
        }
    }

    pub(crate) fn mesh(self, file: &volar_io::avl::AvlFile) -> Result<Mesh, String> {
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
struct Near<'a> {
    mesh: &'a Mesh,
    setup: &'a Prepared,
    /// `Some` with the fast setups (T3386): the unedited matrix's factors
    /// without the vortices that a path moves, the last used first.
    borders: Option<Mutex<VecDeque<Arc<BorderedLu>>>>,
}

/// The mesh and the setup of a path's last side. The next one moves the
/// same vortices and takes over the matrices (T3386): the copies of a large
/// airplane's cost as much as the changes.
type Work = Option<(Mesh, Prepared)>;

/// Setups of the unedited model that the caller has already, each with its
/// mesh (T3602).
pub(crate) type Lent<'a> = &'a [(&'a Mesh, &'a Prepared)];

/// `file`'s mesh and setup at the Mach number and reference point of the
/// states to solve, for `paths` paths, when `lent` holds none: `None` for one
/// path without `fast`, whose two solves would not pay for it, or when `file`
/// can't be meshed or set up.
fn own_setup(
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    (mach, xyz_ref): (f64, [f64; 3]),
    paths: usize,
    fast: bool,
) -> Option<(Mesh, Prepared)> {
    if paths == 0 || (paths == 1 && !fast) {
        return None;
    }
    let mesh = meshing.mesh(file).ok()?;
    let setup = Prepared::new(file, &mesh, mach, xyz_ref, xyz_ref).ok()?;
    Some((mesh, setup))
}

impl<'a> Near<'a> {
    /// From the setup in `lent` for this Mach number and reference point, or
    /// from `own`, which [`own_setup`] fills when there is none.
    fn new(
        lent: Lent<'a>,
        own: &'a mut Option<(Mesh, Prepared)>,
        (file, meshing): (&volar_io::avl::AvlFile, Meshing<'_>),
        flight: (f64, [f64; 3]),
        paths: usize,
        fast: bool,
    ) -> Option<Self> {
        let (mesh, setup) = match lent.iter().find(|(_, s)| s.is_at(flight.0, flight.1)) {
            Some(&hit) => hit,
            None => {
                *own = own_setup(file, meshing, flight, paths, fast);
                own.as_ref().map(|(m, s)| (m, s))?
            }
        };
        Some(Self {
            mesh,
            setup,
            borders: fast.then(Mutex::default),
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
            (Some(b), None) => self.setup.with_moved_fast(&b, self.mesh, file, mesh),
            (None, Some((old, s))) => s.into_moved(&old, file, mesh),
            (None, None) => self.setup.with_moved(self.mesh, file, mesh),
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
        let mut moved = crate::aic::changed_vortices(self.mesh, mesh)?;
        if let Some(last) = last {
            moved.extend(crate::aic::changed_vortices(self.mesh, last)?);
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

/// [`outputs`] at each of the states `bases`, from `near`'s setup when given;
/// `work` is the path's last side, replaced by this one. The file's setup
/// serves every state with the Mach number and reference point of the first
/// (T1611).
#[allow(clippy::too_many_arguments)]
fn outputs_near(
    near: Option<&Near<'_>>,
    work: &mut Work,
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    bases: &[CaseValues],
    deldes: &[f64],
    axes: AxisOptions,
    fast: bool,
) -> Vec<Result<Vec<f64>, String>> {
    use rayon::prelude::*;
    let mesh = match meshing.mesh(file) {
        Ok(m) => m,
        Err(e) => return vec![Err(e); bases.len()],
    };
    let points: Vec<OperatingPoint> = bases.iter().map(|b| b.point(&file.header, axes)).collect();
    let refs = crate::exec::references(&file.header);
    let solved = match near {
        // One state: the unit velocities of `solve_fast` don't pay.
        Some(n) if points.iter().all(|p| n.setup.serves(p)) => {
            match n.setup(work.take(), file, &mesh) {
                Ok(s) => {
                    let r = (points.par_iter())
                        .map(|p| s.solve(file, &mesh, p, deldes))
                        .collect();
                    *work = Some((mesh, s));
                    r
                }
                Err(e) => vec![Err(e); points.len()],
            }
        }
        _ => solve_grid(file, &mesh, &points, deldes, fast).0,
    };
    (points.iter().zip(&solved))
        .map(|(p, r)| {
            let row = row_with_derivatives(p, r, refs, axes);
            let mut out = row.result?.to_vec();
            out.extend(row.derivatives.unwrap_or([f64::NAN; 6]));
            Ok(out)
        })
        .collect()
}

/// One path's central differences of any outputs: [`Sensitivity`] and
/// [`Estimated`] for as many columns as the evaluation gives.
pub(crate) struct Differences {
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

/// Evaluates an edited `.avl` file at the states of these numbers: each
/// one's outputs or why there are none. One path's sides share the [`Work`].
type Evaluate<'a> = &'a (
        dyn Fn(&volar_io::avl::AvlFile, &mut Work, &[usize]) -> Vec<Result<Vec<f64>, String>> + Sync
    );

/// The outputs of a path's two sides.
type Sides = (Vec<f64>, Vec<f64>);

/// `eval` of `file` with `path` at `up` and at `down`, at each of `states`:
/// both sides' outputs, or the first side's message.
fn sides(
    file: &volar_io::avl::AvlFile,
    path: &str,
    (up, down): (f64, f64),
    states: &[usize],
    eval: Evaluate<'_>,
    work: &mut Work,
) -> Vec<Result<Sides, String>> {
    let mut side = |v: f64, states: &[usize]| {
        let mut f = file.clone();
        volar_io::avl::set_model_value(&mut f, path, v).expect("checked by starts");
        eval(&f, work, states)
    };
    let plus = side(up, states);
    let good: Vec<usize> = (states.iter().zip(&plus))
        .filter(|(_, p)| p.is_ok())
        .map(|(&k, _)| k)
        .collect();
    let mut minus = match &good[..] {
        [] => Vec::new(),
        good => side(down, good),
    }
    .into_iter();
    (plus.into_iter())
        .map(|p| p.and_then(|p| Ok((p, minus.next().expect("one per good state")?))))
        .collect()
}

/// The fewest vortices with which the paths are solved one after another
/// (T3398): setting up such a lattice keeps every thread busy by itself, and
/// a setup for each thread would take many gigabytes (b737 at twice its
/// counts, 6020 vortices: 2 GB each).
pub const PATH_ALONE_MIN: usize = 4000;

/// How many of `paths` paths a thread takes at least: all of them from
/// [`PATH_ALONE_MIN`] vortices on, else one.
fn per_thread(near: Option<&Near<'_>>, paths: usize) -> usize {
    match near {
        Some(n) if n.mesh.vortices.len() >= PATH_ALONE_MIN => paths,
        _ => 1,
    }
}

/// Central differences of `eval` over `paths` at each of `states` states, in
/// parallel, each thread taking at least `per_thread` paths: for each path,
/// one [`Differences`] a state.
fn differences(
    file: &volar_io::avl::AvlFile,
    paths: &[(String, Option<f64>)],
    states: usize,
    per_thread: usize,
    eval: Evaluate<'_>,
) -> Result<Vec<Vec<Differences>>, String> {
    use rayon::prelude::*;
    let all: Vec<usize> = (0..states).collect();
    let starts = starts(file, paths)?;
    Ok(paths
        .par_iter()
        .zip(starts)
        .with_min_len(per_thread)
        .map(|((path, _), (x, h))| {
            // The values actually set, so the divisor is their exact
            // difference.
            let (up, down) = (x + h, x - h);
            (sides(file, path, (up, down), &all, eval, &mut None).into_iter())
                .map(|both| Differences {
                    path: path.clone(),
                    value: x,
                    step: h,
                    derivatives: both.map(|(plus, minus)| {
                        (plus.iter().zip(&minus))
                            .map(|(p, m)| (p - m) / (up - down))
                            .collect()
                    }),
                    error: Vec::new(),
                    relative_error: f64::NAN,
                    halvings: 0,
                })
                .collect()
        })
        .collect())
}

/// A state's step control in [`estimated_differences`]: its difference at
/// the last step and the largest output of the two sides, and the best step
/// so far with its largest relative error.
struct Control {
    wide: (Vec<f64>, f64),
    best: Option<(f64, Differences)>,
}

/// [`differences`] with [`estimated_sensitivities`]' step control.
fn estimated_differences(
    file: &volar_io::avl::AvlFile,
    paths: &[(String, Option<f64>)],
    tol: f64,
    states: usize,
    per_thread: usize,
    eval: Evaluate<'_>,
) -> Result<Vec<Vec<Differences>>, String> {
    use rayon::prelude::*;
    if !(tol.is_finite() && tol > 0.0) {
        return Err(format!("the tolerance must be positive, not {tol}"));
    }
    let starts = starts(file, paths)?;
    let all: Vec<usize> = (0..states).collect();
    let centers = eval(file, &mut None, &all);
    Ok(paths
        .par_iter()
        .zip(starts)
        .with_min_len(per_thread)
        .map(|((path, _), (x, h0))| {
            let mut work = None;
            let mut diff = |h: f64, states: &[usize]| -> Vec<Result<(Vec<f64>, f64), String>> {
                let (up, down) = (x + h, x - h);
                (sides(file, path, (up, down), states, eval, &mut work).into_iter())
                    .map(|both| {
                        let (plus, minus) = both?;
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
                    })
                    .collect()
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
            // The states done, and the steps of the others: the same for
            // all of them, so one setup of each side serves them (T1611).
            let mut done: Vec<Option<Differences>> = (centers.iter())
                .map(|c| c.as_ref().err().map(|e| fail(e.clone(), h0)))
                .collect();
            let open = |done: &[Option<Differences>]| -> Vec<usize> {
                (0..done.len()).filter(|&k| done[k].is_none()).collect()
            };
            let mut controls: Vec<Option<Control>> = done.iter().map(|_| None).collect();
            let at = open(&done);
            for (&k, wide) in at.iter().zip(diff(2.0 * h0, &at)) {
                match wide {
                    Ok(wide) => controls[k] = Some(Control { wide, best: None }),
                    Err(e) => done[k] = Some(fail(e, h0)),
                }
            }
            let mut h = h0;
            for halvings in 0..=MAX_HALVINGS {
                let at = open(&done);
                if at.is_empty() {
                    break;
                }
                for (&k, narrow) in at.iter().zip(diff(h, &at)) {
                    let control = controls[k].as_mut().expect("an open state has one");
                    let narrow = match narrow {
                        Ok(d) => d,
                        Err(e) => {
                            let best = control.best.take();
                            done[k] = Some(best.map_or_else(|| fail(e, h), |(_, b)| b));
                            continue;
                        }
                    };
                    let (wide, center) = (&control.wide, centers[k].as_ref().expect("open"));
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
                    if control.best.as_ref().is_none_or(|(w, _)| worst < *w) {
                        let this = Differences {
                            path: path.clone(),
                            value: x,
                            step: h,
                            derivatives: Ok(narrow.0.clone()),
                            error,
                            relative_error: worst,
                            halvings,
                        };
                        control.best = Some((worst, this));
                    }
                    if worst <= tol || halvings == MAX_HALVINGS {
                        done[k] = Some(control.best.take().expect("one step tried").1);
                    }
                    control.wide = narrow;
                }
                h /= 2.0;
            }
            (done.into_iter())
                .map(|d| d.expect("every state done"))
                .collect()
        })
        .collect())
}

/// `by_path[path][state]` as `[state][path]`, each made `T`.
fn by_state<T: From<Differences>>(by_path: Vec<Vec<Differences>>, states: usize) -> Vec<Vec<T>> {
    let mut out: Vec<Vec<T>> = (0..states).map(|_| Vec::new()).collect();
    for path in by_path {
        for (state, d) in out.iter_mut().zip(path) {
            state.push(d.into());
        }
    }
    out
}

/// The states that one setup serves, of those with these Mach numbers and
/// reference points: the numbers of the equal ones, in order.
fn alike(flights: &[(f64, [f64; 3])]) -> Vec<Vec<usize>> {
    let key = |k: usize| (flights[k].0.to_bits(), flights[k].1.map(f64::to_bits));
    let mut sets: Vec<Vec<usize>> = Vec::new();
    for k in 0..flights.len() {
        match sets.iter_mut().find(|s| key(s[0]) == key(k)) {
            Some(set) => set.push(k),
            None => sets.push(vec![k]),
        }
    }
    sets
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
    let one = std::slice::from_ref(base);
    let mut at = sensitivities_at(file, model_dir, latin1, one, deldes, paths, axes, fast)?;
    Ok(at.pop().expect("one state"))
}

/// [`sensitivities`] at each of the states `bases`, bit for bit as state by
/// state (T1611): those with the same Mach number and reference point share
/// the setup of `file` and of each path's sides.
///
/// # Errors
/// As [`sensitivities`].
#[allow(clippy::too_many_arguments)]
pub fn sensitivities_at(
    file: &volar_io::avl::AvlFile,
    model_dir: &std::path::Path,
    latin1: bool,
    bases: &[CaseValues],
    deldes: &[f64],
    paths: &[(String, Option<f64>)],
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<Vec<Sensitivity>>, String> {
    let meshing = Meshing::new(model_dir, latin1);
    at_states(file, meshing, &[], bases, deldes, paths, None, axes, fast)
}

/// [`sensitivities_at`], or with `tol` [`estimated_sensitivities_at`], from
/// the setups `lent` where one serves.
#[allow(clippy::too_many_arguments)]
pub(crate) fn at_states<T: From<Differences>>(
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    lent: Lent<'_>,
    bases: &[CaseValues],
    deldes: &[f64],
    paths: &[(String, Option<f64>)],
    tol: Option<f64>,
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<Vec<T>>, String> {
    let mut out: Vec<Vec<T>> = bases.iter().map(|_| Vec::new()).collect();
    let flights: Vec<_> = bases.iter().map(|b| (b.mach, b.xyz_ref)).collect();
    for set in alike(&flights) {
        let (mut own, model) = (None, (file, meshing));
        let near = Near::new(lent, &mut own, model, flights[set[0]], paths.len(), fast);
        let per_thread = per_thread(near.as_ref(), paths.len());
        let eval = |f: &volar_io::avl::AvlFile, work: &mut Work, states: &[usize]| {
            let moved: Vec<CaseValues> = (states.iter())
                .map(|&k| {
                    let mut b = bases[set[k]].clone();
                    follow(file, f, &mut b.mach, &mut b.xyz_ref, &mut b.cdo);
                    b
                })
                .collect();
            outputs_near(near.as_ref(), work, f, meshing, &moved, deldes, axes, fast)
        };
        let d = match tol {
            Some(tol) => estimated_differences(file, paths, tol, set.len(), per_thread, &eval)?,
            None => differences(file, paths, set.len(), per_thread, &eval)?,
        };
        for (&k, state) in set.iter().zip(by_state(d, set.len())) {
            out[k] = state;
        }
    }
    Ok(out)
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
    let one = std::slice::from_ref(base);
    let mut at = at_states(
        file,
        meshing,
        &[],
        one,
        deldes,
        paths,
        Some(tol),
        axes,
        fast,
    )?;
    Ok(at.pop().expect("one state"))
}

/// [`estimated_sensitivities`] at each of the states `bases`, bit for bit as
/// state by state; the setups are shared as [`sensitivities_at`] says, also
/// at the halved steps.
///
/// # Errors
/// As [`estimated_sensitivities`].
#[allow(clippy::too_many_arguments)]
pub fn estimated_sensitivities_at(
    file: &volar_io::avl::AvlFile,
    model_dir: &std::path::Path,
    latin1: bool,
    bases: &[CaseValues],
    deldes: &[f64],
    paths: &[(String, Option<f64>)],
    tol: f64,
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<Vec<Estimated>>, String> {
    let meshing = Meshing::new(model_dir, latin1);
    let tol = Some(tol);
    at_states(file, meshing, &[], bases, deldes, paths, tol, axes, fast)
}

impl From<Differences> for Estimated {
    fn from(d: Differences) -> Self {
        Self {
            error: if d.error.is_empty() {
                [f64::NAN; COLUMNS]
            } else {
                array(&d.error)
            },
            relative_error: d.relative_error,
            halvings: d.halvings,
            sensitivity: d.into(),
        }
    }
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
    let one = [(base.clone(), deldes)];
    let meshing = Meshing::new(model_dir, latin1);
    let mut out = trimmed_outputs_near(None, &mut None, file, meshing, &one, axes, false);
    out.pop().expect("one state")
}

/// A state to trim: its constraints and its design changes.
pub(crate) type ToTrim<'a> = (RunConstraints, &'a [f64]);

/// [`trimmed_outputs`] of each of the states `bases`, which have the same Mach
/// number and reference point, on one setup of the file (T3601): `near`'s when
/// given (`work` as in [`outputs_near`]); with `fast`, trimmed as
/// [`crate::exec::exec_fast_with_setup`] does.
#[allow(clippy::too_many_arguments)]
fn trimmed_outputs_near(
    near: Option<&Near<'_>>,
    work: &mut Work,
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    bases: &[ToTrim<'_>],
    axes: AxisOptions,
    fast: bool,
) -> Vec<Result<Vec<f64>, String>> {
    use rayon::prelude::*;
    let mesh = match meshing.mesh(file) {
        Ok(m) => m,
        Err(e) => return vec![Err(e); bases.len()],
    };
    let polars = match (meshing.polars.map(|p| p.on(file, &mesh, meshing.dir))).transpose() {
        Ok(p) => p,
        Err(e) => return vec![Err(e); bases.len()],
    };
    let n_controls = file.control_names().len();
    let starts: Vec<OperatingPoint> = (bases.iter())
        .map(|(b, _)| crate::exec::Session::new().start(b, n_controls))
        .collect();
    let niter = crate::exec::TRIM_ITERATIONS;
    // A setup that can't be built is `exec`'s to refuse, in its own order.
    let shared = near
        .filter(|n| starts.iter().all(|s| n.setup.serves(s)))
        .and_then(|n| n.setup(work.take(), file, &mesh).ok());
    // `exec_with_polars` has no fast solves; `near`'s setup can be a fast one.
    let fast = fast && shared.is_some() && polars.is_none();
    // Several states without `near`'s, or one with polars: a setup of the
    // file's own, `exec`'s.
    let own = match (&shared, bases) {
        (None, [(b, _), rest @ ..]) if polars.is_some() || !rest.is_empty() => {
            match Prepared::new(file, &mesh, b.mach, b.xyz_ref, b.xyz_ref) {
                Ok(p) => Some(p),
                Err(e) if polars.is_some() => return vec![Err(e.to_string()); bases.len()],
                Err(_) => None,
            }
        }
        _ => None,
    };
    if let Some(s) = shared.as_ref().filter(|_| fast) {
        s.build_unit_velocities_blocked();
    }
    let setup = shared.as_ref().or(own.as_ref());
    let trim = |(b, deldes): &ToTrim<'_>, start: &OperatingPoint| {
        let (icon, conval) = (&b.icon, &b.conval);
        match (setup, &polars) {
            // T3413: as `volar trim --polars`.
            (Some(s), Some(p)) => {
                p.trim(s, file, &mesh, (icon, conval), start, deldes, niter, axes)
            }
            (Some(s), None) if s.serves(start) => {
                let trim = if fast {
                    crate::exec::exec_fast_with_setup
                } else {
                    crate::exec::exec_with_setup
                };
                trim(s, file, &mesh, icon, conval, start, deldes, niter, axes)
            }
            _ => {
                let at = b.xyz_ref;
                crate::exec::exec(file, &mesh, icon, conval, start, deldes, niter, axes, at)
            }
        }
        .map_err(|e| e.to_string().trim_end().to_string())
        .and_then(|t| {
            let wave = setup.zip(polars.as_ref()).map(|(s, p)| {
                p.wave_drag_share(s, file, &mesh, &t.point, deldes)
                    .map_err(|e| format!("polars: {e}"))
            });
            let wave = wave.transpose()?.flatten();
            let mut values = trimmed_values(file, b, t, axes)?;
            values.extend(wave);
            Ok(values)
        })
    };
    let out = (bases.par_iter().zip(&starts))
        .map(|(b, start)| trim(b, start))
        .collect();
    *work = shared.map(|s| (mesh, s));
    out
}

/// [`trimmed_columns`]' values of a trimmed state.
fn trimmed_values(
    file: &volar_io::avl::AvlFile,
    base: &RunConstraints,
    t: crate::exec::Trimmed,
    axes: AxisOptions,
) -> Result<Vec<f64>, String> {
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

/// [`trimmed_sensitivities`] of each of these states, given by its constraints
/// and its design changes, bit for bit as state by state (T3601): the setups
/// are shared as [`sensitivities_at`] says.
///
/// # Errors
/// As [`trimmed_sensitivities`].
#[allow(clippy::too_many_arguments)]
pub fn trimmed_sensitivities_at(
    file: &volar_io::avl::AvlFile,
    model_dir: &std::path::Path,
    latin1: bool,
    states: &[(RunConstraints, Vec<f64>)],
    paths: &[(String, Option<f64>)],
    tol: Option<f64>,
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<Vec<TrimmedSensitivity>>, String> {
    let meshing = Meshing::new(model_dir, latin1);
    let states: Vec<ToTrim<'_>> = (states.iter()).map(|(b, d)| (b.clone(), &d[..])).collect();
    trimmed_at(file, meshing, &[], &states, paths, tol, axes, fast)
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
    let one = [(base.clone(), deldes)];
    let mut at = trimmed_at(file, meshing, &[], &one, paths, tol, axes, fast)?;
    Ok(at.pop().expect("one state"))
}

/// [`trimmed_sensitivities_at`], meshed as `meshing` says, from the setups
/// `lent` where one serves.
#[allow(clippy::too_many_arguments)]
pub(crate) fn trimmed_at(
    file: &volar_io::avl::AvlFile,
    meshing: Meshing<'_>,
    lent: Lent<'_>,
    states: &[ToTrim<'_>],
    paths: &[(String, Option<f64>)],
    tol: Option<f64>,
    axes: AxisOptions,
    fast: bool,
) -> Result<Vec<Vec<TrimmedSensitivity>>, String> {
    let mut out: Vec<Vec<TrimmedSensitivity>> = states.iter().map(|_| Vec::new()).collect();
    let flights: Vec<_> = states.iter().map(|(b, _)| (b.mach, b.xyz_ref)).collect();
    for set in alike(&flights) {
        let (mut own, model) = (None, (file, meshing));
        let near = Near::new(lent, &mut own, model, flights[set[0]], paths.len(), fast);
        let per_thread = per_thread(near.as_ref(), paths.len());
        let eval = |f: &volar_io::avl::AvlFile, work: &mut Work, some: &[usize]| {
            let moved: Vec<ToTrim<'_>> = (some.iter())
                .map(|&k| {
                    let (mut b, deldes) = states[set[k]].clone();
                    follow(file, f, &mut b.mach, &mut b.xyz_ref, &mut b.cdref);
                    (b, deldes)
                })
                .collect();
            trimmed_outputs_near(near.as_ref(), work, f, meshing, &moved, axes, fast)
        };
        let d = match tol {
            Some(tol) => estimated_differences(file, paths, tol, set.len(), per_thread, &eval)?,
            None => differences(file, paths, set.len(), per_thread, &eval)?,
        };
        for (&k, state) in set.iter().zip(by_state(d, set.len())) {
            out[k] = state;
        }
    }
    Ok(out)
}

impl From<Differences> for TrimmedSensitivity {
    fn from(d: Differences) -> Self {
        Self {
            path: d.path,
            value: d.value,
            step: d.step,
            derivatives: d.derivatives,
            error: d.error,
            relative_error: d.relative_error,
            halvings: d.halvings,
        }
    }
}
