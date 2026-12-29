//! The solver's setup kept from one run case to the next (T3623, T3624). The
//! run cases of a file are often at one Mach number and reference point, and
//! the setup (influence matrices, factors, unit solutions) depends on nothing
//! else of a case: a command that solves them one after the other builds it
//! once, with the same numbers bit for bit. Of cases about different points
//! only the unit solutions are found again (T3628).

use std::cell::RefCell;
use std::sync::Arc;

use volar_aero::{ForceOptions, Prepared, SolveError};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

/// The last setup of one file, its mesh and its force options, whose bodies are
/// set up about the case's reference point.
#[derive(Debug, Default)]
pub struct LastSetup(RefCell<Option<Arc<Prepared>>>);

impl LastSetup {
    /// The setup at `mach` and `xyz_ref`, and whether it is the last one again;
    /// else it is built, from the last one's matrices at the same Mach number
    /// ([`Prepared::about`]) and with those gone first at another.
    ///
    /// # Errors
    /// As [`Prepared::new`]; the last setup is gone then too.
    pub fn at(
        &self,
        (file, mesh, forces): (&AvlFile, &Mesh, ForceOptions),
        mach: f64,
        xyz_ref: [f64; 3],
    ) -> Result<(Arc<Prepared>, bool), SolveError> {
        let mut last = self.0.borrow_mut();
        let there = last.take().filter(|p| p.mach().to_bits() == mach.to_bits());
        let shared = there.as_ref().is_some_and(|p| p.is_at(mach, xyz_ref));
        let p = match there {
            Some(p) if shared => p,
            Some(p) => Arc::new(p.about(file, mesh, xyz_ref, xyz_ref)?),
            None => {
                let new = Prepared::new(file, mesh, mach, xyz_ref, xyz_ref)?;
                Arc::new(new.with_force_options(forces))
            }
        };
        *last = Some(Arc::clone(&p));
        Ok((p, shared))
    }

    /// [`Self::at`], for a caller that goes on with the setup alone.
    ///
    /// # Errors
    /// As [`Self::at`].
    pub fn into_setup(
        self,
        of: (&AvlFile, &Mesh, ForceOptions),
        mach: f64,
        xyz_ref: [f64; 3],
    ) -> Result<Prepared, SolveError> {
        let (setup, _) = self.at(of, mach, xyz_ref)?;
        drop(self);
        Ok(Arc::unwrap_or_clone(setup))
    }
}
