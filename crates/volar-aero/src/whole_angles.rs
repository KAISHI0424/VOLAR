//! A solve with the controls turned by their whole angles (T3234). AVL
//! counts a deflection as a straight-line change of the freestream along the
//! normals; here the normals themselves are turned
//! ([`volar_geom::mesh::Mesh::set_deflections`], T3116), so the vortices' own
//! velocity along them counts too. A VOLAR addition; docs/trim.md has a table
//! of the two on three samples.

use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::exec::{OperatingPoint, Solution, SolveError};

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
