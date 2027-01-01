//! VOLAR aerodynamics: vortex-lattice influence, solution and forces.
//!
//! The solver chain of AVL's `EXEC` lives in [`mod@exec`]: [`solve`] runs it
//! from scratch at one [`OperatingPoint`], and [`Prepared`] keeps its
//! state-independent part (influence matrices, their LU factors, the unit
//! solutions) so that many states cost little each.
//!
//! # Solve one state
//!
//! Load a sample, build its setup at the file's Mach number and reference
//! point, and solve at 4 degrees angle of attack:
//!
//! ```
//! use volar_aero::{OperatingPoint, Prepared, solve};
//! use volar_geom::{Vec3, mesh::Mesh};
//!
//! let dir = volar_testdata::runs_dir();
//! let path = dir.join("plane.avl");
//! let case = volar_io::case::load(&path).unwrap();
//! let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
//! let mesh = Mesh::from_avl(&case.avl, &dir, latin1).unwrap();
//! let h = &case.avl.header;
//!
//! let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
//! let point = OperatingPoint {
//!     alpha: 4f64.to_radians(),
//!     beta: 0.0,
//!     wrot: Vec3::new(0.0, 0.0, 0.0),
//!     delcon: vec![0.0; mesh.n_controls],
//!     mach: h.mach,
//!     xyz_ref: h.xyz_ref,
//!     cdref: h.cdp_used(),
//! };
//! let deldes = vec![0.0; mesh.n_designs];
//! let sol = prep.solve(&case.avl, &mesh, &point, &deldes).unwrap();
//! let (cl, cd) = (sol.totals.loads.cl, sol.totals.loads.cd);
//! println!("CL = {cl:.5}  CD = {cd:.5}");
//!
//! // The prepared setup gives the fresh chain's numbers bit for bit.
//! let fresh = solve(&case.avl, &mesh, &point, &deldes).unwrap();
//! assert_eq!(cl.to_bits(), fresh.totals.loads.cl.to_bits());
//! assert_eq!(cd.to_bits(), fresh.totals.loads.cd.to_bits());
//! assert!(cl > 0.0 && cd > 0.0);
//! ```
//!
//! # Trim a run case
//!
//! [`Session::exec`] trims a run case of the `.run` file with AVL's
//! Newton iteration, as OPER's `X` does:
//!
//! ```
//! use volar_aero::{AxisOptions, Session, TRIM_ITERATIONS, case_constraints};
//! use volar_geom::mesh::Mesh;
//!
//! let dir = volar_testdata::runs_dir();
//! let path = dir.join("plane.avl");
//! let case = volar_io::case::load(&path).unwrap();
//! let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
//! let mesh = Mesh::from_avl(&case.avl, &dir, latin1).unwrap();
//!
//! // Run case 1 asks for CL = 0.39051 and Cm = 0 (elevator).
//! let run = case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
//! let deldes = vec![0.0; mesh.n_designs];
//! let mut session = Session::new();
//! let trim = session
//!     .exec(&case.avl, &mesh, &run, &deldes, TRIM_ITERATIONS, AxisOptions::default())
//!     .unwrap();
//! let alpha = trim.point.alpha.to_degrees();
//! let elevator = trim.point.delcon[1];
//! println!("alpha = {alpha:.4} deg  elevator = {elevator:.4} deg");
//!
//! // AVL's own output of this run case (its FT listing as MRF).
//! let ft = std::fs::read_to_string(volar_testdata::outputs_dir().join("plane/ft-1.txt")).unwrap();
//! let ft = volar_testdata::parse_mrf(&ft).unwrap();
//! let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * b.abs().max(1.0);
//! assert!(near(alpha, ft.scalar("Alpha").unwrap()));
//! assert_eq!(ft.controls[1].0, "elevator");
//! assert!(near(elevator, ft.controls[1].1));
//! assert!(near(trim.solution.totals.loads.cl, ft.scalar("CLtot").unwrap()));
//! ```
//!
//! # From the files to the eigenvalues
//!
//! The trimmed run case feeds `volar_dyn`'s state-space system (SYSMAT,
//! with the mass file and the apparent mass), whose eigenvalues are the
//! ones AVL's MODE menu lists:
//!
//! ```
//! use volar_aero::{AxisOptions, Session, TRIM_ITERATIONS, case_constraints, sys_inputs};
//! use volar_dyn::{eigenvalues, sysmat};
//! use volar_geom::mesh::Mesh;
//! use volar_io::case::RunFile;
//!
//! let dir = volar_testdata::runs_dir();
//! let path = dir.join("plane.avl");
//! let case = volar_io::case::load(&path).unwrap();
//! let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
//! let mesh = Mesh::from_avl(&case.avl, &dir, latin1).unwrap();
//! let RunFile::Read { tables, .. } = &case.run else { panic!("plane has a .run file") };
//!
//! let run = case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
//! let deldes = vec![0.0; mesh.n_designs];
//! let trim = Session::new()
//!     .exec(&case.avl, &mesh, &run, &deldes, TRIM_ITERATIONS, AxisOptions::default())
//!     .unwrap();
//!
//! let mass = volar_io::mass::read_mass_file(&dir.join("plane.mass")).unwrap();
//! let inp = sys_inputs(&case.avl, &mesh, tables.parval[0], mass.length_unit.value, &trim.solution);
//! let a = sysmat(&inp).unwrap().a;
//! let vee = inp.parval[volar_dyn::sysmat::ip::VEE];
//! let values = eigenvalues(&a, vee, inp.bref, inp.unitl).unwrap();
//! for e in &values {
//!     println!("{:14.6} {:14.6}", e.re, e.im);
//! }
//!
//! // AVL's eigenvalues of this run case (MODE's W file).
//! let eig = std::fs::read_to_string(volar_testdata::outputs_dir().join("plane/eig.txt")).unwrap();
//! let avl = volar_testdata::parse_eig(&eig).unwrap();
//! let avl: Vec<_> = avl.iter().filter(|e| e.run_case == 1).collect();
//! assert_eq!(values.len(), avl.len());
//! for w in avl {
//!     let nearest = values
//!         .iter()
//!         .map(|e| (e.re - w.re).hypot(e.im - w.im))
//!         .fold(f64::INFINITY, f64::min);
//!     assert!(nearest <= 1e-6 * w.re.hypot(w.im), "AVL {w:?}");
//! }
//! ```
//!
//! # Sweep alpha
//!
//! [`Prepared::solve_batch`] solves many states in parallel with the fast
//! velocity sum: equal to [`solve`] to round-off, not bit for bit.
//!
//! ```
//! use volar_aero::{OperatingPoint, Prepared, solve};
//! use volar_geom::{Vec3, mesh::Mesh};
//!
//! let dir = volar_testdata::runs_dir();
//! let path = dir.join("plane.avl");
//! let case = volar_io::case::load(&path).unwrap();
//! let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
//! let mesh = Mesh::from_avl(&case.avl, &dir, latin1).unwrap();
//! let h = &case.avl.header;
//! let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
//! let deldes = vec![0.0; mesh.n_designs];
//!
//! let points: Vec<OperatingPoint> = (-4..=10)
//!     .map(|deg| OperatingPoint {
//!         alpha: f64::from(deg).to_radians(),
//!         beta: 0.0,
//!         wrot: Vec3::new(0.0, 0.0, 0.0),
//!         delcon: vec![0.0; mesh.n_controls],
//!         mach: h.mach,
//!         xyz_ref: h.xyz_ref,
//!         cdref: h.cdp_used(),
//!     })
//!     .collect();
//! let sweep = prep.solve_batch(&case.avl, &mesh, &points, &deldes);
//!
//! let mut last_cl = f64::NEG_INFINITY;
//! for (point, sol) in points.iter().zip(&sweep) {
//!     let sol = sol.as_ref().unwrap();
//!     let (cl, cd) = (sol.totals.loads.cl, sol.totals.loads.cd);
//!     println!("alpha {:5.1}  CL {cl:8.5}  CD {cd:8.5}", point.alpha.to_degrees());
//!     let fresh = solve(&case.avl, &mesh, point, &deldes).unwrap();
//!     assert!((cl - fresh.totals.loads.cl).abs() <= 1e-12 * fresh.totals.loads.cl.abs().max(1.0));
//!     assert!((cd - fresh.totals.loads.cd).abs() <= 1e-12 * fresh.totals.loads.cd.abs().max(1.0));
//!     // Below stall the lift grows with alpha.
//!     assert!(cl > last_cl);
//!     last_cl = cl;
//! }
//! ```

pub mod aic;
pub mod autorotation;
pub mod bdforc;
pub mod body;
pub mod body_setup;
pub mod camber;
pub mod cdcl;
pub mod compress;
pub mod convergence;
pub mod decamber;
mod decamber_path;
pub mod dermatb;
pub mod dermatm;
pub mod dermats;
pub mod exec;
pub mod extend_polars;
pub mod freestream;
pub mod gamsum;
pub mod gdcalc;
pub mod geomsens;
pub mod getvm;
pub mod hinge;
pub mod influence;
pub mod joints;
pub mod lag;
pub mod lattice;
pub mod linsolve;
pub mod listings;
pub mod loads;
mod lu_factor;
pub mod mach;
pub mod modeanim;
pub mod modeinputs;
pub mod modesolve;
pub mod mrf;
pub mod obmenu;
pub mod offbody;
pub mod oml;
pub mod oper;
pub mod operx;
pub mod options;
pub mod outbody;
pub mod outele;
pub mod outhinge;
pub mod outsb;
pub mod outst;
pub mod outstrpb;
pub mod outsurf;
pub mod outtot;
pub mod plotmenu;
pub mod polar;
pub mod polar_doubt;
pub mod pull_up;
pub mod refmenu;
pub mod sfforc;
pub mod side_flaps;
pub mod strip_sections;
pub mod strip_stall;
pub mod sweep;
pub mod sweep_where;
pub mod totals;
pub mod tpforc;
pub mod trimmenu;
pub mod unit;
pub mod validation;
pub mod velsum;
pub mod vortex;
pub mod whole_angles;

pub use aic::{
    Aic, changed_vortices, core_size, full_assemblies, image_planes, normalwash_aic,
    normalwash_aic_serial, update_aic,
};
pub use bdforc::{BodyForce, bodies_total_u, body_force, body_forces};
pub use body::{
    BodyLine, SegmentStrength, SourceDoubletVelocity, UNIT_COMPONENTS, srdset, srdset_after,
    srdset_layout, srdvelc, vsrd, vsrd_par,
};
pub use body_setup::{BodyVelocities, body_lines, body_velocities, source_core};
pub use cdcl::{PolarOrderError, cdcl};
pub use dermatb::{BodyAxisDeriv, BodyAxisDerivatives, body_axis_derivatives};
pub use dermatm::{BodyMomentDerivatives, body_moment_derivatives};
pub use dermats::{
    ForceDerivatives, MomentDerivatives, StabilityDeriv, StabilityRates, StabilitySummary,
    VariableDerivative, force_derivatives, moment_derivatives, stability_rates, stability_summary,
    variable_derivatives,
};
pub use exec::{
    AxisOptions, CaseOutcome, CoreItem, DirectError, OperatingPoint, Prepared, RunConstraints,
    Session, Solution, SolveError, TRIM_DMAX, TRIM_EPS, TRIM_ITERATIONS, TrimError, TrimLimit,
    TrimOptions, TrimStep, Trimmed, body_setup_reference, case_constraints, clamp_core,
    constraint_residuals, exec, exec_fast_with_setup, exec_with_options, exec_with_setup,
    newton_system, newton_system_with, operating_point, references, session_body_reference, solve,
    solve_with_body_setup, store_converged, trim_listing,
};
pub use freestream::{Freestream, vinfab};
pub use gamsum::{Circulation, Flow, body_strengths, gamsum};
pub use gdcalc::{
    control_state_rhs, control_state_solutions, design_state_rhs, design_state_solutions,
};
pub use getvm::{
    ShearHeader, ShearStation, SurfaceShear, shear_bending, shear_bending_text, shear_torsion_text,
    torsion,
};
pub use hinge::{HingeMoment, hinge_moments};
pub use influence::{CoreSize, FieldPoint, Horseshoe, ImagePlanes, vvor, vvor_par};
pub use joints::{Joint, joints};
pub use lattice::{bound_points, control_points, horseshoes};
pub use linsolve::{
    BorderError, BorderedLu, BorderedSolve, CONDITION_WARNING, ConditionWarning, Lu, LuError,
};
pub use listings::{Listing, NoMrfFile, SolvedState};
pub use mach::{MachError, prandtl_glauert};
pub use modeanim::{AnimationError, MODE_ITERATIONS, ModeAnimation, mode_animation};
pub use modeinputs::{case_parameters, case_sys_inputs, startup_tables, sys_inputs};
pub use mrf::{
    body_axis_derivatives_mrf, body_forces_mrf, body_moment_derivatives_mrf, element_forces_mrf,
    hinge_moments_mrf, shear_bending_mrf, spanload_mrf, stability_derivatives_mrf,
    strip_forces_mrf, surface_forces_mrf, total_forces_mrf,
};
pub use offbody::{
    MAX_POINTS, OffBodyMatrices, OffBodyVelocity, SurveyState, off_body_listing, off_body_matrices,
    off_body_velocities,
};
pub use outbody::{BodyForceHeader, BodyForceRow, body_force_row, body_forces_text};
pub use outele::{ElementRow, ElementStrip, ElementSurface, element_blocks, element_forces_text};
pub use outhinge::{HingeRow, hinge_moment_dimensional, hinge_table};
pub use outsb::body_axis_derivatives_text;
pub use outst::{VariableColumn, body_moment_derivatives_text, stability_derivatives_text};
pub use outstrpb::{BodyStripRow, BodyStripSurface, body_strip_blocks, strip_forces_body_text};
pub use outsurf::{
    SpanloadRow, StripForceRow, SurfaceForceRow, SurfaceStrips, spanload_rows, spanload_text,
    strip_force_blocks, strip_forces_text, surface_force_rows, surface_forces_text,
};
pub use outtot::{
    TotalForceHeader, TotalForceValues, axis_type, total_force_values, total_forces_text,
};
pub use sfforc::{
    Derivs, ForceOptions, LegForce, Loads, LoadsDeriv, NearField, References, StabilityForce,
    StripDeriv, StripForce, StripLocal, StripViscous, SurfaceLocal, VortexForce, VortexState,
    add_trailing_legs, add_viscous, derivs_totals, stability_force, strip_derivs, strip_force,
    strip_forces, strip_local, strip_viscous, strips_derivs, strips_local, strips_viscous,
    surface_derivs, surface_loads, surface_local, surface_totals, surfaces_derivs, surfaces_loads,
    surfaces_local, trailing_leg_force, trailing_leg_forces, vortex_force, vortex_forces,
    vortex_forces_with,
};
pub use totals::{Share, Totals, aero_totals, surface_viscous_drag, totals_shares};
pub use tpforc::{
    FarField, FarFieldValues, PgMatrix, StripCirculation, TraceStrip, TraceVelocity, far_field,
    pg_matrix, strip_circulations, trace_velocities, trefftz_trace,
};
pub use unit::{
    UNITS, UnitSolutions, all_unit_solutions, all_unit_solutions_from_lu, control_unit_rhs,
    control_unit_solutions, design_unit_rhs, design_unit_solutions, unit_rhs, unit_solutions,
};
pub use velsum::{
    PointVelocities, UnitVelocities, Velocities, VelocityMatrices, unit_velocities,
    velocity_matrices, velsum, velsum_fast,
};
pub use vortex::vorvelc;

/// Name of this crate, used to check that the workspace builds.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_is_set() {
        assert_eq!(CRATE_NAME, "volar-aero");
    }
}

/// `docs/loads.md`, so its code block runs as a doc test.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/loads.md")]
pub struct LoadsDoc;

/// `docs/sweeps.md`, so its code block runs as a doc test.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/sweeps.md")]
pub struct SweepsDoc;

/// `docs/polars-method.md`, so its code block runs as a doc test.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/polars-method.md")]
pub struct PolarsDoc;
