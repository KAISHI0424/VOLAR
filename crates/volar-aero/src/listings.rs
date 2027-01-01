//! Every listing of a solved state in one place (T723): the text and the
//! machine-readable (MRF) file of AVL's `FT`, `ST`, `SM`, `SB`, `FN`, `FS`,
//! `FSB` (text only, T744), `FE`, `FB`, `HM`, `CN` and `VM` commands,
//! built from the case, its lattice, the operating point and its solution,
//! so a caller does not repeat the setup of each writer.

use volar_geom::mesh::Mesh;
use volar_io::case::{Case, RunFile};
use volar_io::run::read::title_or_nul;
use volar_io::run::tables::{Parameter, UNNAMED};

use crate::aic::image_planes;
use crate::dermatb::body_axis_derivatives;
use crate::dermatm::body_moment_derivatives;
use crate::dermats::{
    force_derivatives, moment_derivatives, stability_rates, stability_summary, variable_derivatives,
};
use crate::exec::references;
use crate::exec::{AxisOptions, OperatingPoint, Solution};
use crate::freestream::vinfab;
use crate::getvm::{ShearHeader, shear_bending, shear_bending_text, shear_torsion_text, torsion};
use crate::mrf::{
    body_axis_derivatives_mrf, body_forces_mrf, body_moment_derivatives_mrf, element_forces_mrf,
    hinge_moments_mrf, shear_bending_mrf, spanload_mrf, stability_derivatives_mrf,
    strip_forces_mrf, surface_forces_mrf, total_forces_mrf,
};
use crate::outbody::{BodyForceHeader, body_force_row, body_forces_text};
use crate::outele::{element_blocks, element_forces_text};
use crate::outhinge::{HingeRow, hinge_table};
use crate::outsb::body_axis_derivatives_text;
use crate::outst::{VariableColumn, body_moment_derivatives_text, stability_derivatives_text};
use crate::outstrpb::{body_strip_blocks, strip_forces_body_text};
use crate::outsurf::{
    spanload_rows, spanload_text, strip_force_blocks, strip_forces_text, surface_force_rows,
    surface_forces_text,
};
use crate::outtot::{TotalForceHeader, total_force_values, total_forces_text};
use crate::sfforc::References;
use crate::tpforc::FarFieldValues;

/// Values by name (controls or design variables).
type Named<'a> = Vec<(&'a str, f64)>;

/// One of AVL's listings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    /// Total forces (`FT`).
    Ft,
    /// Stability-axis derivatives (`ST`).
    St,
    /// Stability-axis forces, body-axis moments (`SM`).
    Sm,
    /// Body-axis derivatives (`SB`).
    Sb,
    /// Surface forces (`FN`).
    Fn,
    /// Strip forces (`FS`).
    Fs,
    /// Strip forces in body axes (`FSB`): text only.
    Fsb,
    /// Element forces (`FE`).
    Fe,
    /// Body forces (`FB`).
    Fb,
    /// Hinge moments (`HM`).
    Hm,
    /// Spanloading (`CN`).
    Cn,
    /// Shear and bending moment (`VM`).
    Vm,
}

impl Listing {
    /// All twelve, in AVL's menu order.
    pub const ALL: [Listing; 12] = [
        Listing::Ft,
        Listing::St,
        Listing::Sm,
        Listing::Sb,
        Listing::Fn,
        Listing::Fs,
        Listing::Fsb,
        Listing::Fe,
        Listing::Fb,
        Listing::Hm,
        Listing::Cn,
        Listing::Vm,
    ];

    /// The command's name in lower case, as the reference files name it.
    #[must_use]
    pub fn command(self) -> &'static str {
        match self {
            Listing::Ft => "ft",
            Listing::St => "st",
            Listing::Sm => "sm",
            Listing::Sb => "sb",
            Listing::Fn => "fn",
            Listing::Fs => "fs",
            Listing::Fsb => "fsb",
            Listing::Fe => "fe",
            Listing::Fb => "fb",
            Listing::Hm => "hm",
            Listing::Cn => "cn",
            Listing::Vm => "vm",
        }
    }

    /// Whether AVL writes the listing in MRF too (all but `FSB`).
    #[must_use]
    pub fn has_mrf(self) -> bool {
        self != Listing::Fsb
    }
}

/// An MRF file asked of a listing AVL writes only as text (`FSB`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoMrfFile(pub Listing);

impl std::fmt::Display for NoMrfFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "AVL writes no machine-readable file for {}",
            self.0.command().to_uppercase()
        )
    }
}

impl std::error::Error for NoMrfFile {}

/// The MRF file `which` of every state of a batch (sweep output, plan
/// B5): `solutions[k]` solved at `points[k]` (as
/// [`crate::Prepared::solve_batch`] returns them), each written as
/// [`SolvedState::mrf`] writes it, in parallel over the states. A state
/// whose solve failed gives `None`.
///
/// # Errors
/// [`NoMrfFile`] for `FSB`.
///
/// # Panics
/// If `points` and `solutions` differ in length.
pub fn batch_mrf(
    case: &Case,
    mesh: &Mesh,
    points: &[OperatingPoint],
    solutions: &[Result<Solution, crate::exec::SolveError>],
    run_case: usize,
    axes: AxisOptions,
    which: Listing,
) -> Result<Vec<Option<String>>, NoMrfFile> {
    use rayon::prelude::*;
    assert_eq!(points.len(), solutions.len(), "one solution per state");
    if !which.has_mrf() {
        return Err(NoMrfFile(which));
    }
    let latin1 = volar_io::text::latin1_widths();
    Ok(points
        .par_iter()
        .zip(solutions)
        .map(|(point, sol)| {
            sol.as_ref().ok().map(|solution| {
                let state = SolvedState {
                    case,
                    mesh,
                    point,
                    solution,
                    run_case,
                    axes,
                };
                volar_io::text::with_latin1_widths(latin1, || {
                    state.build(which, true, &[], point.xyz_ref)
                })
            })
        })
        .collect())
}

/// A solved state of a case and what its listings need.
///
/// AVL pads the names and titles to a number of bytes. For a file read as
/// Latin-1 (`volar_io::text::decode`), print inside
/// [`volar_io::text::with_latin1_widths`], which counts a byte per
/// character, as AVL then does.
#[derive(Debug, Clone, Copy)]
pub struct SolvedState<'a> {
    pub case: &'a Case,
    pub mesh: &'a Mesh,
    pub point: &'a OperatingPoint,
    pub solution: &'a Solution,
    /// The run case (from 0): its title, density and velocity print.
    pub run_case: usize,
    pub axes: AxisOptions,
}

impl SolvedState<'_> {
    fn refs(&self) -> References {
        references(&self.case.avl.header)
    }

    /// The run case's title (`-unnamed-` without a run file, NUL bytes for one
    /// that nothing has set).
    #[must_use]
    pub fn run_title(&self) -> String {
        match &self.case.run {
            RunFile::Read { tables, .. } => tables
                .titles
                .get(self.run_case)
                .map_or(UNNAMED, |t| title_or_nul(t.as_deref()))
                .to_string(),
            _ => UNNAMED.to_string(),
        }
    }

    /// A parameter of the run case, or AVL's default without a run file.
    fn parameter(&self, which: Parameter, default: f64) -> f64 {
        match &self.case.run {
            RunFile::Read { tables, .. } => tables
                .parval
                .get(self.run_case)
                .map_or(default, |p| p[which as usize]),
            _ => default,
        }
    }

    fn head<'b>(&'b self, run_title: &'b str, about: [f64; 3]) -> TotalForceHeader<'b> {
        TotalForceHeader {
            title: &self.case.avl.header.title,
            n_surfaces: self.mesh.surfaces.len(),
            n_strips: self.mesh.strips.len(),
            n_vortices: self.mesh.vortices.len(),
            refs: self.refs(),
            xyz_ref: about,
            axes: self.axes,
            run_title,
        }
    }

    /// The deflections by control name, and the design variables by name
    /// at `deldes` (`DELDES`; zero past its end, so `&[]` is all zero).
    fn variables(&self, deldes: &[f64]) -> (Named<'_>, Named<'_>) {
        let controls = self
            .case
            .avl
            .control_names()
            .into_iter()
            .zip(self.point.delcon.iter().copied())
            .collect();
        let designs = self
            .case
            .avl
            .design_names()
            .into_iter()
            .enumerate()
            .map(|(i, n)| (n, deldes.get(i).copied().unwrap_or(0.0)))
            .collect();
        (controls, designs)
    }

    /// The FT head of a listing (text, or MRF with the file id `id`).
    fn totals(
        &self,
        mrf: Option<&str>,
        run_title: &str,
        deldes: &[f64],
        about: [f64; 3],
    ) -> String {
        let head = self.head(run_title, about);
        let values = total_force_values(self.point, self.solution, self.refs(), self.axes);
        let (controls, designs) = self.variables(deldes);
        match mrf {
            None => total_forces_text(&head, &values, &controls, &designs),
            Some(id) => total_forces_mrf(
                id,
                &head,
                image_planes(&self.case.avl.header),
                &values,
                &controls,
                &designs,
            ),
        }
    }

    /// The listing as AVL's command writes it to a file.
    #[must_use]
    pub fn text(&self, which: Listing) -> String {
        self.build(which, false, &[], self.point.xyz_ref)
    }

    /// [`SolvedState::text`] for a solution at the design variables
    /// `deldes` (`DELDES`, in the `.avl` file's order), which the FT head
    /// prints (`text` prints them at zero).
    #[must_use]
    pub fn text_with_designs(&self, which: Listing, deldes: &[f64]) -> String {
        self.build(which, false, deldes, self.point.xyz_ref)
    }

    /// [`SolvedState::mrf`] at the design variables `deldes`, as
    /// [`SolvedState::text_with_designs`].
    ///
    /// # Errors
    /// [`NoMrfFile`] for `FSB`, which AVL writes only as text.
    pub fn mrf_with_designs(&self, which: Listing, deldes: &[f64]) -> Result<String, NoMrfFile> {
        if which.has_mrf() {
            Ok(self.build(which, true, deldes, self.point.xyz_ref))
        } else {
            Err(NoMrfFile(which))
        }
    }

    /// The listing's machine-readable (MRF) file, as AVL's command writes it
    /// after `MRF`.
    ///
    /// # Errors
    /// [`NoMrfFile`] for `FSB`, which AVL writes only as text.
    pub fn mrf(&self, which: Listing) -> Result<String, NoMrfFile> {
        if which.has_mrf() {
            Ok(self.build(which, true, &[], self.point.xyz_ref))
        } else {
            Err(NoMrfFile(which))
        }
    }

    /// The text (`mrf` false) or MRF file of a listing; `FSB` only as text.
    /// `about` is AVL's `XYZREF` when the listing is asked for, which the
    /// headers and the neutral point take: the solution's reference point,
    /// or another one that OPER's `RE` has set since (T2785).
    pub(crate) fn build(
        &self,
        which: Listing,
        mrf: bool,
        deldes: &[f64],
        about: [f64; 3],
    ) -> String {
        let (p, sol, mesh, axes) = (self.point, self.solution, self.mesh, self.axes);
        let refs = self.refs();
        let dir = axes.dir();
        let run_title = self.run_title();
        let id = |s: &'static str| mrf.then_some(s);
        let control_names = self.case.avl.control_names();
        let design_names = self.case.avl.design_names();
        match which {
            Listing::Ft => self.totals(id("TOT"), &run_title, deldes, about),
            Listing::St => {
                let t = &sol.totals;
                let fs = vinfab(p.alpha, p.beta);
                let rates = stability_rates(p.wrot, p.alpha, dir);
                let (dc, dg) = variable_derivatives(t, p.alpha, dir);
                let controls = variable_columns(&control_names, &dc, &sol.far_field.d);
                let designs = variable_columns(&design_names, &dg, &sol.far_field.g);
                let force = force_derivatives(t, &fs, &rates, refs);
                let moment = moment_derivatives(t, &fs, &rates, p.alpha, dir, refs);
                let summary = stability_summary(t, &fs, &rates, p.alpha, about[0], refs);
                self.totals(id("DERMATS"), &run_title, deldes, about)
                    + &if mrf {
                        stability_derivatives_mrf(&force, &moment, &controls, &designs, &summary)
                    } else {
                        stability_derivatives_text(&force, &moment, &controls, &designs, &summary)
                    }
            }
            Listing::Sm => {
                let m = body_moment_derivatives(
                    &sol.totals,
                    &vinfab(p.alpha, p.beta),
                    &stability_rates(p.wrot, p.alpha, dir),
                    dir,
                    about[0],
                    refs,
                );
                let controls = variable_columns(&control_names, &m.controls, &sol.far_field.d);
                let designs = variable_columns(&design_names, &m.designs, &sol.far_field.g);
                self.totals(id("DERMATM"), &run_title, deldes, about)
                    + &if mrf {
                        body_moment_derivatives_mrf(
                            &m.forces, &m.moments, &controls, &designs, &m.summary,
                        )
                    } else {
                        body_moment_derivatives_text(
                            &m.forces, &m.moments, &controls, &designs, &m.summary,
                        )
                    }
            }
            Listing::Sb => {
                let b = body_axis_derivatives(&sol.totals, dir, refs);
                self.totals(id("DERMATB"), &run_title, deldes, about)
                    + &if mrf {
                        body_axis_derivatives_mrf(&b, &control_names, &design_names)
                    } else {
                        body_axis_derivatives_text(&b, &control_names, &design_names)
                    }
            }
            Listing::Fn => {
                let rows = surface_force_rows(mesh, sol, dir);
                if mrf {
                    surface_forces_mrf(refs, about, axes, &rows)
                } else {
                    surface_forces_text(refs, about, axes, &rows)
                }
            }
            Listing::Fs => {
                let blocks = strip_force_blocks(mesh, sol, p.xyz_ref, dir);
                if mrf {
                    strip_forces_mrf(refs, about, axes, &blocks)
                } else {
                    strip_forces_text(refs, about, axes, &blocks)
                }
            }
            Listing::Fe => {
                let blocks = element_blocks(mesh, sol, p.xyz_ref, dir);
                if mrf {
                    element_forces_mrf(refs, about, axes, &blocks)
                } else {
                    element_forces_text(axes, &blocks)
                }
            }
            Listing::Fb => {
                let rows: Vec<_> = mesh
                    .bodies
                    .iter()
                    .zip(&sol.bodies)
                    .map(|(b, f)| body_force_row(b, f, dir))
                    .collect();
                if mrf {
                    body_forces_mrf(refs, about, axes, &rows)
                } else {
                    let head = BodyForceHeader {
                        refs,
                        xyz_ref: about,
                        axes,
                        run_title: &run_title,
                    };
                    body_forces_text(&head, &total_force_values(p, sol, refs, axes), &rows)
                }
            }
            Listing::Hm => {
                let rows: Vec<HingeRow> = control_names
                    .iter()
                    .zip(&sol.hinges)
                    .zip(&p.delcon)
                    .map(|((name, h), d)| HingeRow {
                        name,
                        chinge: h.value,
                        deflection: *d,
                    })
                    .collect();
                if mrf {
                    hinge_moments_mrf(refs, axes, &rows)
                } else {
                    hinge_table(
                        refs,
                        &rows,
                        self.parameter(Parameter::Density, 1.0),
                        self.parameter(Parameter::Velocity, 0.0),
                    )
                }
            }
            Listing::Cn => {
                let rows = spanload_rows(mesh, sol, p.xyz_ref);
                if mrf {
                    spanload_mrf(&rows)
                } else {
                    spanload_text(&rows)
                }
            }
            Listing::Fsb => {
                debug_assert!(!mrf, "FSB has no MRF file");
                strip_forces_body_text(refs, about, axes, &body_strip_blocks(mesh, sol, p.xyz_ref))
            }
            Listing::Vm => self.shear(mrf, None),
        }
    }

    /// The VM listing with a fourth column (T2668, VOLAR's own): the
    /// [`torsion`] at each station about the elastic axis
    /// at the point `at` of the strips' chords.
    #[must_use]
    pub fn shear_torsion_text(&self, at: f64) -> String {
        self.shear(false, Some(at))
    }

    /// The VM listing, its MRF file, or its text with the torsion's column.
    fn shear(&self, mrf: bool, torsion_at: Option<f64>) -> String {
        let (mesh, p, sol, refs) = (self.mesh, self.point, self.solution, self.refs());
        let cnc: Vec<f64> = sol.strips.iter().map(|s| s.cnc).collect();
        let curves = shear_bending(mesh, &cnc, refs);
        let head = ShearHeader {
            title: &self.case.avl.header.title,
            mach: p.mach,
            alpha: p.alpha.to_degrees(),
            beta: p.beta.to_degrees(),
            cl: total_force_values(p, sol, refs, self.axes).cl,
            refs,
        };
        let named: Vec<_> = mesh
            .surfaces
            .iter()
            .zip(&curves)
            .map(|(s, c)| (s.name.as_str(), c))
            .collect();
        match torsion_at {
            _ if mrf => shear_bending_mrf(&head, &named),
            None => shear_bending_text(&head, &named),
            Some(at) => shear_torsion_text(&head, &named, &torsion(mesh, &sol.strips, refs, at)),
        }
    }
}

/// The per-variable columns of the ST and SM listings.
fn variable_columns<'a>(
    names: &[&'a str],
    derivs: &[crate::VariableDerivative],
    far_field: &[FarFieldValues],
) -> Vec<VariableColumn<'a>> {
    names
        .iter()
        .zip(derivs)
        .zip(far_field)
        .map(|((n, d), f)| VariableColumn {
            name: n,
            derivs: *d,
            far_field: *f,
        })
        .collect()
}
