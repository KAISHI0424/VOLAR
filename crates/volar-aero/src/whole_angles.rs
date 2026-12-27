//! A solve with the controls turned by their whole angles (T3234). AVL
//! counts a deflection as a straight-line change of the freestream along the
//! normals; here the normals themselves are turned
//! ([`volar_geom::mesh::Mesh::set_deflections`], T3116), so the vortices' own
//! velocity along them counts too. A VOLAR addition; docs/trim.md has a table
//! of the two on three samples.

use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::exec::{
    AxisOptions, OperatingPoint, Solution, SolveError, TrimError, Trimmed, exec_start,
    newton_loop_with,
};

/// The largest constraint residual [`trim_whole_angles`] leaves.
pub const WHOLE_ANGLE_TRIM_TOL: f64 = 1e-10;
/// The Newton iterations it may take, each a setup and a solve.
pub const WHOLE_ANGLE_TRIM_ITERATIONS: usize = 40;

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
    crate::Prepared::for_one_state(file, &turned, at.mach, at.xyz_ref, at.xyz_ref)?
        .with_force_options(forces)
        .solve(file, &turned, &at, &none)
}

/// The state that meets a run case's constraints with the normals turned by
/// the whole deflections (T3235): [`crate::exec::exec`]'s Newton loop with
/// [`solve_whole_angles`] at every state, until no constraint is off by
/// [`WHOLE_ANGLE_TRIM_TOL`]. `icon`, `conval`, `start` and the limits are
/// `exec`'s; a start at AVL's own trimmed state saves a few iterations. The
/// Newton system's control columns leave out the vortices' own velocity along
/// the turned normals, as AVL's do, so each iteration gains one to two
/// digits. The solution is [`solve_whole_angles`]'s at the state found.
///
/// # Errors
/// As [`crate::exec::exec`]; [`TrimError::NotConverged`] after
/// [`WHOLE_ANGLE_TRIM_ITERATIONS`].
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
    let niter = WHOLE_ANGLE_TRIM_ITERATIONS;
    newton_loop_with(
        &crate::exec::references(&file.header),
        icon,
        conval,
        exec_start(file, icon, conval, start, niter)?,
        niter,
        axes,
        true,
        Some(WHOLE_ANGLE_TRIM_TOL),
        &|p| solve_whole_angles(file, mesh, p, deldes, forces),
    )
}
