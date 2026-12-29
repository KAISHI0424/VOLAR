//! A solve with the controls turned by their whole angles (T3234). AVL
//! counts a deflection as a straight-line change of the freestream along the
//! normals; here the normals themselves are turned
//! ([`volar_geom::mesh::Mesh::set_deflections`], T3116), so the vortices' own
//! velocity along them counts too. A VOLAR addition; docs/trim.md has a table
//! of the two on three samples.

use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::run::tables::{ICTOT, IVTOT};

use crate::exec::{
    AxisOptions, OperatingPoint, Solution, SolveError, StripPolarFn, TrimError, Trimmed,
    WholeAngles, exec_start, newton_loop_with,
};

/// The strips' profile drag and section moments from section polars, as
/// [`crate::Prepared::solve_with_polar_moments`] takes them
/// ([`crate::polar::polar_drag`], [`crate::polar::polar_moment`]).
pub type StripPolars<'a> = (&'a StripPolarFn<'a>, &'a StripPolarFn<'a>);

/// `f` with the drag and moments that the strips of `file`'s mesh read from
/// `polars` at their Reynolds numbers `reynolds` and the Mach number `mach`,
/// or with `None` without polars (T3618).
///
/// # Errors
/// If a surface's sections can't be placed on its strips.
///
/// # Panics
/// (When `f` calls them) if `reynolds` lacks a strip.
pub fn with_strip_polars<T>(
    file: &AvlFile,
    polars: Option<(&crate::polar::SpanPolars, &[f64])>,
    mach: f64,
    f: impl FnOnce(Option<StripPolars<'_>>) -> T,
) -> Result<T, volar_geom::span::SpanSpacingStop> {
    let Some((span, reynolds)) = polars else {
        return Ok(f(None));
    };
    let weights = crate::polar::strip_weights(file)?;
    let drag = crate::polar::polar_drag(span, &weights, reynolds, mach);
    let moment = crate::polar::polar_moment(span, &weights, reynolds, mach);
    Ok(f(Some((&drag, &moment))))
}

/// The largest constraint residual [`trim_whole_angles`] leaves.
pub const WHOLE_ANGLE_TRIM_TOL: f64 = 1e-10;
/// The Newton iterations it may take, each a setup and a solve.
pub const WHOLE_ANGLE_TRIM_ITERATIONS: usize = 40;

/// How far a trim's start may turn a surface, degrees, by a control that
/// trims.
const START_TURN: f64 = 45.0;

/// `mesh` solved at `point` and the design changes `deldes` (degrees), with
/// the normals turned by the deflections instead of AVL's linear slopes. It
/// costs a setup. Without deflections it is [`crate::solve`]'s solution bit
/// for bit.
///
/// # Errors
/// As [`crate::solve`].
pub fn solve_whole_angles(
    file: &AvlFile,
    mesh: &Mesh,
    point: &OperatingPoint,
    deldes: &[f64],
    forces: crate::ForceOptions,
) -> Result<Solution, SolveError> {
    solve_whole_angles_with(file, mesh, point, deldes, forces, None)
}

/// [`solve_whole_angles`] with the strips' drag and section moments from
/// `polars` (T3618). Each is read at the lift that the turned strip has, as
/// AVL's straight-line change reads it at that one's; a table of a section
/// with its flap down is no part of either. Without deflections, or with
/// `None`, it is the plain solve's solution with the same polars bit for bit.
///
/// # Errors
/// As [`crate::solve`].
pub fn solve_whole_angles_with(
    file: &AvlFile,
    mesh: &Mesh,
    point: &OperatingPoint,
    deldes: &[f64],
    forces: crate::ForceOptions,
    polars: Option<StripPolars<'_>>,
) -> Result<Solution, SolveError> {
    if point.delcon.len() != mesh.n_controls || deldes.len() != mesh.n_designs {
        return Err(SolveError::Deflections {
            controls: (point.delcon.len(), mesh.n_controls),
            designs: (deldes.len(), mesh.n_designs),
        });
    }
    let mut turned = mesh.clone();
    turned.set_deflections(deldes, &point.delcon);
    // The mesh holds the deflections now.
    let mut at = point.clone();
    at.delcon.fill(0.0);
    let none = vec![0.0; mesh.n_designs];
    let setup = crate::Prepared::for_one_state(file, &turned, at.mach, at.xyz_ref, at.xyz_ref)?
        .with_force_options(forces);
    match polars {
        None => setup.solve(file, &turned, &at, &none),
        Some((drag, moment)) => {
            setup.solve_with_polar_moments(file, &turned, &at, &none, drag, moment)
        }
    }
}

/// The state that meets a run case's constraints with the normals turned by
/// the whole deflections (T3235): [`crate::exec::exec`]'s Newton loop with
/// [`solve_whole_angles`] at every state, until no constraint is off by
/// [`WHOLE_ANGLE_TRIM_TOL`]. `icon`, `conval`, `start` and the limits are
/// `exec`'s; a start at AVL's own trimmed state saves a few iterations. A
/// control on a constraint of its own is there from the start, and no step
/// turns a surface by more than 30 degrees. The
/// Newton system's control columns leave out the vortices' own velocity along
/// the turned normals, as AVL's do, so each step corrects them by what it
/// saw (Broyden's update, T3247). The solution is [`solve_whole_angles`]'s at the state found.
///
/// # Errors
/// As [`crate::exec::exec`]; [`TrimError::NotConverged`] after
/// [`WHOLE_ANGLE_TRIM_ITERATIONS`]; [`TrimError::TooLarge`] too where a
/// control that trims would turn a surface to a right angle
/// ([`crate::exec::TrimLimit::Control`]).
#[allow(clippy::too_many_arguments)]
pub fn trim_whole_angles(
    file: &AvlFile,
    mesh: &Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &OperatingPoint,
    deldes: &[f64],
    axes: AxisOptions,
    forces: crate::ForceOptions,
) -> Result<Trimmed, TrimError> {
    trim_whole_angles_with(file, mesh, icon, conval, start, deldes, axes, forces, None)
}

/// [`trim_whole_angles`] with [`solve_whole_angles_with`]'s `polars` at every
/// state (T3618).
///
/// # Errors
/// As [`trim_whole_angles`].
#[allow(clippy::too_many_arguments)]
pub fn trim_whole_angles_with(
    file: &AvlFile,
    mesh: &Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &OperatingPoint,
    deldes: &[f64],
    axes: AxisOptions,
    forces: crate::ForceOptions,
    polars: Option<StripPolars<'_>>,
) -> Result<Trimmed, TrimError> {
    let niter = WHOLE_ANGLE_TRIM_ITERATIONS;
    let mut start = exec_start(file, icon, conval, start, niter)?;
    let gain = |n: usize| {
        let gains = mesh.vortices.iter().map(|v| v.control_gain[n].abs());
        gains.fold(0.0, f64::max)
    };
    let gains: Vec<f64> = (0..start.delcon.len().min(mesh.n_controls))
        .map(gain)
        .collect();
    for (n, (d, gain)) in start.delcon.iter_mut().zip(&gains).enumerate() {
        if icon[IVTOT + n] == ICTOT + 1 + n {
            *d = conval[ICTOT + n];
        } else if (*d * gain).abs() > START_TURN {
            // AVL's own trim may be anywhere.
            *d = START_TURN.copysign(*d) / gain;
        }
    }
    let whole = WholeAngles {
        tol: WHOLE_ANGLE_TRIM_TOL,
        gains,
    };
    newton_loop_with(
        &crate::exec::references(&file.header),
        icon,
        conval,
        start,
        niter,
        axes,
        true,
        Some(&whole),
        &|p| solve_whole_angles_with(file, mesh, p, deldes, forces, polars),
    )
}
