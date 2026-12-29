//! Mesh convergence on request (T1051, improvement plan R1): solve a
//! model at its own vortex counts and at twice them, and estimate the
//! discretization error by Richardson extrapolation. A VOLAR addition, not
//! in AVL; it costs a second setup, so nothing runs it unless asked.
//!
//! A vortex lattice's lift converges about like `1/N` (first order in the
//! vortex spacing, see docs/theory/tunnel-corrections.md), so with `CL1`
//! at the file's counts and `CL2` at twice them
//!
//! ```text
//! CL_ext = CL2 + (CL2 - CL1) / (2^p - 1),   p = 1
//! error  = |CL_ext - CL2|
//! ```

use std::path::Path;

use volar_io::avl::AvlFile;

use crate::exec::{OperatingPoint, SolveError, solve};

/// The model with `factor` times its vortex counts: every surface's
/// `Nchordwise`, its `Nspanwise` (or each section's), and every body's
/// node count. Spacing parameters are kept.
#[must_use]
pub fn refined(file: &AvlFile, factor: i32) -> AvlFile {
    let mut f = file.clone();
    for s in &mut f.surfaces {
        s.n_chord *= factor;
        if let Some(sp) = &mut s.span {
            sp.n_span *= factor;
        }
        for sec in &mut s.sections {
            if let Some(sp) = &mut sec.span {
                sp.n_span *= factor;
            }
        }
    }
    for b in &mut f.bodies {
        b.n_body *= factor;
    }
    f
}

/// The model at twice its vortex counts ([`refined`]); a body's nodes stop at
/// AVL's 101.
///
/// # Errors
/// A surface, by name, that AVL would not build at twice its counts: it cuts
/// `Nchordwise` to 50 without a word, which would leave the chord as it is,
/// and it cuts the strips to 500, with which it misplaces the first one's
/// control point (its arrays overlap there; T3398).
pub fn doubled(file: &AvlFile) -> Result<AvlFile, String> {
    use volar_io::avl::{CHORD_VORTEX_LIMIT, SPAN_VORTEX_LIMIT};
    let file = refined(file, 2);
    for s in &file.surfaces {
        let refuse = |what: &str, n: i64, limit: i32| {
            let name = &s.name;
            Err(format!(
                "surface '{name}': twice its {what} is {n}, over AVL's {limit}"
            ))
        };
        if s.n_chord > CHORD_VORTEX_LIMIT {
            return refuse("Nchordwise", s.n_chord.into(), CHORD_VORTEX_LIMIT);
        }
        let strips = volar_io::avl::asked_strips(s);
        if strips >= SPAN_VORTEX_LIMIT.into() {
            return refuse("Nspanwise", strips, SPAN_VORTEX_LIMIT - 1);
        }
    }
    Ok(file)
}

/// A Richardson estimate of one coefficient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    /// At the file's vortex counts.
    pub coarse: f64,
    /// At twice them.
    pub fine: f64,
    /// `fine + (fine - coarse)` (first order).
    pub extrapolated: f64,
    /// `|extrapolated - fine|`: the fine mesh's estimated error.
    pub error: f64,
}

impl Estimate {
    /// The estimate of a coefficient from its coarse and fine values.
    #[must_use]
    pub fn new(coarse: f64, fine: f64) -> Self {
        let extrapolated = fine + (fine - coarse);
        Self {
            coarse,
            fine,
            extrapolated,
            error: (extrapolated - fine).abs(),
        }
    }

    /// How far the coarse value, the one at the file's own counts, is from
    /// the extrapolated one: `coarse - extrapolated` (T1601).
    #[must_use]
    pub fn coarse_error(&self) -> f64 {
        self.coarse - self.extrapolated
    }
}

/// The lift and induced-drag estimates of a state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Convergence {
    /// `CLtot`.
    pub cl: Estimate,
    /// `CDind` (total drag less viscous drag).
    pub cdi: Estimate,
}

/// Solves `point` on the file's mesh and on the mesh at twice the vortex
/// counts ([`refined`]; `dir` is the folder airfoil files are read from)
/// and gives the Richardson estimates. Two setups, so call it only when
/// asked.
///
/// # Errors
/// A mesh that cannot be built, and [`solve`]'s errors.
pub fn check(
    file: &AvlFile,
    dir: &Path,
    point: &OperatingPoint,
) -> Result<Convergence, ConvergenceError> {
    let mesh = volar_geom::mesh::Mesh::from_avl(file, dir, false)
        .map_err(|e| ConvergenceError::Mesh(e.to_string()))?;
    let deldes = vec![0.0; mesh.n_designs];
    let s = solve(file, &mesh, point, &deldes).map_err(ConvergenceError::Solve)?;
    check_solved(file, (dir, false), point, &deldes, &s.totals)
}

/// [`check`] when the file's own mesh is solved already (T1601): `totals`
/// at `point` with the design deflections `deldes`, so only the mesh at
/// twice the counts is set up and solved. `latin1` is whether the file's
/// names are Latin-1 (as `Mesh::from_avl` takes it).
///
/// # Errors
/// As [`check`].
pub fn check_solved(
    file: &AvlFile,
    (dir, latin1): (&Path, bool),
    point: &OperatingPoint,
    deldes: &[f64],
    totals: &crate::totals::Totals,
) -> Result<Convergence, ConvergenceError> {
    Doubled::new(file, (dir, latin1), point.mach, point.xyz_ref)?.check(point, deldes, totals)
}

/// [`check_solved`] of a state solved with section polars (T3616): the mesh at
/// twice the counts is solved with them too, each of its strips with the polar
/// of its own place, chord and sweep, as a sweep's mesh error columns are.
///
/// # Errors
/// As [`check`], and [`ConvergenceError::Mesh`] when the polars can't be used
/// on that mesh.
pub fn check_solved_with_polars(
    file: &AvlFile,
    (dir, latin1): (&Path, bool),
    point: &OperatingPoint,
    deldes: &[f64],
    totals: &crate::totals::Totals,
    polars: &crate::sweep::PolarBase,
) -> Result<Convergence, ConvergenceError> {
    Doubled::new(file, (dir, latin1), point.mach, point.xyz_ref)?
        .with_polars(polars, dir)?
        .check(point, deldes, totals)
}

/// A model at twice its vortex counts ([`refined`]), set up for one Mach
/// number and reference point (T2829): each state there then costs a solve
/// and no setup. It holds no velocity matrices, as [`solve`]'s setup doesn't,
/// so it is small and gives the same bits.
#[derive(Debug, Clone)]
pub struct Doubled {
    file: AvlFile,
    mesh: volar_geom::mesh::Mesh,
    prepared: crate::Prepared,
    /// The factors of the matrix without the vortices that move
    /// ([`Doubled::into_moved_fast`]).
    border: Option<crate::linsolve::BorderedLu>,
    /// The section polars its strips' drag comes from
    /// ([`Doubled::with_polars`]).
    polars: Option<crate::sweep::GeometryPolars>,
}

impl Doubled {
    /// The setup of `file` at twice its counts, its airfoil files read from
    /// `dir`; `latin1` as in [`check_solved`].
    ///
    /// # Errors
    /// As [`check`].
    pub fn new(
        file: &AvlFile,
        (dir, latin1): (&Path, bool),
        mach: f64,
        xyz_ref: [f64; 3],
    ) -> Result<Self, ConvergenceError> {
        let (file, mesh) = Self::geometry(file, (dir, latin1))?;
        let prepared = crate::Prepared::for_one_state(&file, &mesh, mach, xyz_ref, xyz_ref)
            .map_err(ConvergenceError::Solve)?;
        Ok(Self {
            file,
            mesh,
            prepared,
            border: None,
            polars: None,
        })
    }

    /// The same with section polars (T3414): the states are solved with them,
    /// each strip of the doubled mesh with the polar of its own place, chord
    /// and sweep. A setup of another geometry made from this one has none
    /// until it is given them.
    ///
    /// # Errors
    /// Why the polars can't be used on the doubled mesh.
    pub(crate) fn with_polars(
        mut self,
        polars: &crate::sweep::PolarBase,
        dir: &Path,
    ) -> Result<Self, ConvergenceError> {
        let on = polars.on(&self.file, &self.mesh, dir);
        self.polars = Some(on.map_err(ConvergenceError::Mesh)?);
        Ok(self)
    }

    /// The setup of the same geometry about another reference point, with its
    /// section polars (T3632): bit for bit [`Doubled::new`]'s, but the matrix
    /// and its factors are this one's ([`crate::Prepared::about`]). One that
    /// [`Doubled::into_moved_fast`] made has no factors of its own and is
    /// moved ([`crate::Prepared::moved_to`]), equal to rounding.
    ///
    /// # Errors
    /// As [`check`].
    pub fn about(&self, xyz_ref: [f64; 3]) -> Result<Self, ConvergenceError> {
        let prepared = match self.border {
            Some(_) => self.prepared.moved_to(&self.file, &self.mesh, xyz_ref),
            None => (self.prepared).about(&self.file, &self.mesh, xyz_ref, xyz_ref),
        }
        .map_err(ConvergenceError::Solve)?;
        Ok(Self {
            file: self.file.clone(),
            mesh: self.mesh.clone(),
            prepared,
            border: None,
            polars: self.polars.clone(),
        })
    }

    /// The setup of another geometry, `file`, from this one, at its Mach
    /// number and reference point (T3389): bit for bit [`Doubled::new`]'s,
    /// but only what the vortices that moved touch is assembled again, as
    /// [`crate::Prepared::into_moved`] does. A file with other counts is set
    /// up anew.
    ///
    /// # Errors
    /// As [`check`].
    pub fn into_moved(
        self,
        file: &AvlFile,
        (dir, latin1): (&Path, bool),
    ) -> Result<Self, ConvergenceError> {
        let (file, mesh) = Self::geometry(file, (dir, latin1))?;
        let prepared = (self.prepared.into_moved(&self.mesh, &file, &mesh))
            .map_err(ConvergenceError::Solve)?;
        Ok(Self {
            file,
            mesh,
            prepared,
            border: None,
            polars: None,
        })
    }

    /// [`Doubled::into_moved`] for the fast path (T3609): equal to rounding.
    /// The unit solutions come from the factors of the matrix without the
    /// vortices that moved ([`crate::Prepared::into_moved_fast`]), which are
    /// kept for the next geometry; one that moves others makes new ones, and
    /// one that moves none, or more than half of them, is
    /// [`Doubled::into_moved`].
    ///
    /// # Errors
    /// As [`check`].
    pub fn into_moved_fast(
        self,
        file: &AvlFile,
        (dir, latin1): (&Path, bool),
    ) -> Result<Self, ConvergenceError> {
        let (file, mesh) = Self::geometry(file, (dir, latin1))?;
        let moved = crate::aic::changed_vortices(&self.mesh, &mesh)
            .filter(|moved| !moved.is_empty() && 2 * moved.len() <= mesh.vortices.len());
        let border = moved.and_then(|moved| {
            let holds = |b: &crate::linsolve::BorderedLu| {
                moved.iter().all(|k| b.moving().binary_search(k).is_ok())
            };
            // The old one's memory is free before a new one is made.
            match self.border.filter(holds) {
                Some(b) => Some(b),
                None => self.prepared.bordered(&moved).ok(),
            }
        });
        let prepared = match &border {
            Some(b) => (self.prepared).into_moved_fast(b, &self.mesh, &file, &mesh),
            None => self.prepared.into_moved(&self.mesh, &file, &mesh),
        }
        .map_err(ConvergenceError::Solve)?;
        Ok(Self {
            file,
            mesh,
            prepared,
            border,
            polars: None,
        })
    }

    /// `file` at twice its counts and its mesh.
    fn geometry(
        file: &AvlFile,
        (dir, latin1): (&Path, bool),
    ) -> Result<(AvlFile, volar_geom::mesh::Mesh), ConvergenceError> {
        let file = doubled(file).map_err(ConvergenceError::Mesh)?;
        let mesh = volar_geom::mesh::Mesh::from_avl_past_limits(&file, dir, latin1)
            .map_err(|e| ConvergenceError::Mesh(e.to_string()))?;
        Ok((file, mesh))
    }

    /// The estimates at `point` (of this setup's Mach number and reference
    /// point), whose solution at the file's own counts has `totals`, with
    /// the design deflections `deldes`.
    ///
    /// # Errors
    /// [`ConvergenceError::Solve`]: the solve's own.
    ///
    /// # Panics
    /// When `point` has another Mach number or reference point than this
    /// setup, as [`crate::Prepared::solve`] does.
    pub fn check(
        &self,
        point: &OperatingPoint,
        deldes: &[f64],
        totals: &crate::totals::Totals,
    ) -> Result<Convergence, ConvergenceError> {
        let mut all = self.check_states(&[(point, deldes, totals)]);
        all.pop().expect("one state")
    }

    /// [`Doubled::check`] of several states, each a point, its design
    /// deflections and the totals at the file's own counts: the same bits,
    /// but the velocities of all of them are summed in one pass over the
    /// pairs of vortices (T3582), so that a second state costs a fraction
    /// of the first.
    ///
    /// # Panics
    /// As [`Doubled::check`].
    pub fn check_states(
        &self,
        states: &[(&OperatingPoint, &[f64], &crate::totals::Totals)],
    ) -> Vec<Result<Convergence, ConvergenceError>> {
        let points: Vec<(&OperatingPoint, &[f64])> =
            states.iter().map(|&(p, d, _)| (p, d)).collect();
        let solve = |polar| (self.prepared).solve_states(&self.file, &self.mesh, &points, polar);
        let fine = match (&self.polars, points.first()) {
            (Some(p), Some((first, _))) => {
                let (drag, moment) = p.lookups(first.mach);
                solve(Some((&drag, &moment)))
            }
            _ => solve(None),
        };
        let cdi = |t: &crate::totals::Totals| t.loads.cd - t.cdv;
        let both = fine.into_iter().zip(states);
        both.map(|(fine, (_, _, totals))| {
            let fine = fine.map_err(ConvergenceError::Solve)?.totals;
            Ok(Convergence {
                cl: Estimate::new(totals.loads.cl, fine.loads.cl),
                cdi: Estimate::new(cdi(totals), cdi(&fine)),
            })
        })
        .collect()
    }
}

/// Why [`check`] failed.
#[derive(Debug)]
pub enum ConvergenceError {
    /// A mesh could not be built (the message).
    Mesh(String),
    /// A solve failed.
    Solve(SolveError),
}

impl std::fmt::Display for ConvergenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mesh(m) => write!(f, "mesh: {m}"),
            Self::Solve(e) => write!(f, "solve: {e}"),
        }
    }
}

impl std::error::Error for ConvergenceError {}
