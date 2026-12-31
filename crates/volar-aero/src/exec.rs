//! One run case from files to totals, for run cases that need no trim
//! (`EXEC` in aoper.f with every variable set directly).
//!
//! AVL's `EXEC` takes the reference point, the baseline drag and the Mach
//! number from the run case, sets up the influence matrices, and runs a
//! Newton loop on the operating variables. When every variable is
//! constrained by its own value (alpha by alpha, each rate by that rate,
//! each control by its deflection), the loop's answer is known in advance:
//! [`operating_point`] gives it, and [`solve`] runs the solver chain there
//! (`SETUP`, `GUCALC`, `GDCALC`, `GAMSUM`, `VELSUM`, `AERO`, `TPFORC`).
//! Run cases that trim (a variable driven by `CL`, a moment, ...) go
//! through [`exec`], AVL's Newton loop on [`newton_system`].

use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::{AvlFile, Header};
use volar_io::case::RunFile;
use volar_io::run::tables::{Constraint, ICTOT, IPTOT, IVTOT, Parameter, Variable};
use volar_math::Portable;

use crate::aic::{core_size, image_planes, normalwash_aic};
use crate::bdforc::{BodyForce, body_force};
use crate::body_setup::{body_lines, body_velocities, source_core};
use crate::cdcl::PolarOrderError;
use crate::freestream::vinfab;
use crate::gamsum::{Flow, body_strengths, gamsum};
use crate::hinge::{HingeMoment, hinge_moments};
use crate::linsolve::{Lu, LuError};
use crate::mach::{MachError, prandtl_glauert};
use crate::sfforc::{
    Loads, References, StabilityForce, StripForce, stability_force, strip_forces, strips_derivs,
    strips_viscous, surfaces_derivs, surfaces_loads, vortex_forces_with,
};
use crate::totals::{Totals, aero_totals, surface_viscous_drag};
use crate::tpforc::{FarField, Slopes, WakePairs, far_field, strip_circulations, trefftz_trace};
use crate::unit::all_unit_solutions_with_lu;
use crate::velsum::velocity_matrices;

/// The two axis options of AVL's OPER menu that change what a run case's
/// rates mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AxisOptions {
    /// `LNASA_SA`: the standard (NASA) stability axes, x forward and z
    /// down, so roll and yaw rates change sign against the geometry axes.
    pub standard_axes: bool,
    /// `LSA_RATES`: the roll and yaw rates of a run case are given in
    /// stability axes (turned by alpha), not body axes.
    pub stability_axis_rates: bool,
}

impl Default for AxisOptions {
    /// AVL's start-up values (`DEFINI`): both on.
    // Ported from AVL 3.52 avl.f: DEFINI (LNASA_SA, LSA_RATES)
    fn default() -> Self {
        Self {
            standard_axes: true,
            stability_axis_rates: true,
        }
    }
}

impl AxisOptions {
    /// `DIR`: -1 for the standard axes, 1 for the geometry axes.
    #[must_use]
    pub fn dir(self) -> f64 {
        if self.standard_axes { -1.0 } else { 1.0 }
    }
}

/// The state `EXEC` solves at.
#[derive(Debug, Clone, PartialEq)]
pub struct OperatingPoint {
    /// `ALFA`, radians.
    pub alpha: f64,
    /// `BETA`, radians.
    pub beta: f64,
    /// `WROT`: the rotation rate in geometry axes, per unit speed and
    /// length.
    pub wrot: Vec3,
    /// `DELCON`: the control deflections, as the run case gives them.
    pub delcon: Vec<f64>,
    /// `MACH`, from the run case.
    pub mach: f64,
    /// `XYZREF`: the run case's CG.
    pub xyz_ref: [f64; 3],
    /// `CDREF`: the run case's `CDo`.
    pub cdref: f64,
}

/// Why a run case has no directly known operating point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectError {
    /// The run file has no such case (`case` from 0, `nrun` cases).
    NoSuchCase { case: usize, nrun: usize },
    /// The file was read for another number of controls.
    Controls { expected: usize, found: usize },
    /// The run file never gave this variable a constraint (`ICON` is 0;
    /// AVL prints "? Illegal constraint index"). Variables count from 0,
    /// the five fixed ones first, then the controls.
    Unset { variable: usize },
    /// This variable is driven by something other than its own value, so
    /// the case needs trim. `constraint` is AVL's 1-based index.
    Trimmed { variable: usize, constraint: usize },
}

/// What a run file calls `variable` (from 0): `pb/2V`, or `control 3` for the
/// third control of the `.avl` file, whose name is not known here.
fn variable_name(variable: usize) -> String {
    match Variable::ALL.get(variable) {
        Some(v) => String::from_utf8_lossy(&v.name()).trim_end().to_owned(),
        None => format!("control {}", variable + 1 - IVTOT),
    }
}

impl std::fmt::Display for DirectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::NoSuchCase { case, nrun } => {
                write!(f, "run case {} does not exist ({nrun} read)", case + 1)
            }
            Self::Controls { expected, found } => write!(
                f,
                "the run cases hold {found} controls, the configuration {expected}"
            ),
            Self::Unset { variable } => {
                write!(f, "{} has no constraint", variable_name(variable))
            }
            Self::Trimmed {
                variable,
                constraint,
            } => write!(
                f,
                "{} is driven by constraint {constraint}: the case needs trim",
                variable_name(variable)
            ),
        }
    }
}

impl std::error::Error for DirectError {}

/// Body-axis roll and yaw rates from the values a run case gives (`px`,
/// `rz`, already per unit speed and length): the solution of `EXEC`'s two
/// rate residuals. A zero rate stays `+0.0`, as in AVL, whose Newton
/// update adds a zero step to a zero start.
// Ported from AVL 3.52 aoper.f: EXEC (ICROTX, ICROTZ residuals)
fn body_rates(px: f64, rz: f64, alpha: f64, axes: AxisOptions) -> (f64, f64) {
    let (ca, sa) = if axes.stability_axis_rates {
        (alpha.pcos(), alpha.psin())
    } else {
        (1.0, 0.0)
    };
    let dir = axes.dir();
    (
        dir * (px * ca - rz * sa) + 0.0,
        dir * (rz * ca + px * sa) + 0.0,
    )
}

/// A run case's constraints and flight condition as `EXEC` reads them.
#[derive(Debug, Clone, PartialEq)]
pub struct RunConstraints {
    /// `ICON`: each variable's constraint (from 1), the five flight
    /// variables then the controls.
    pub icon: Vec<usize>,
    /// `CONVAL`: each constraint's value, the ten fixed ones then the
    /// controls'.
    pub conval: Vec<f64>,
    /// The run case's Mach number, reference point (CG) and `CDo`.
    pub mach: f64,
    pub xyz_ref: [f64; 3],
    pub cdref: f64,
}

/// Run case `case` (from 0) of a run file: its constraints, Mach number,
/// reference point and `CDo`. Without a run file (or with one AVL gave up
/// on) there is the one default case of `RUNINI`: every variable on its
/// own constraint, all values zero, and the `.avl` file's Mach number,
/// reference point and `CDp`.
///
/// # Errors
/// [`DirectError::NoSuchCase`] past the cases read, and
/// [`DirectError::Controls`] when the run file holds another number of
/// controls.
// Ported from AVL 3.52 aoper.f: EXEC (PARVAL reads), avl.f: RUNINI
pub fn case_constraints(
    run: &RunFile,
    header: &Header,
    n_controls: usize,
    case: usize,
) -> Result<RunConstraints, DirectError> {
    match run {
        RunFile::Read { tables, .. } => {
            if case >= tables.nrun {
                return Err(DirectError::NoSuchCase {
                    case,
                    nrun: tables.nrun,
                });
            }
            table_constraints(tables, n_controls, case)
        }
        RunFile::Missing | RunFile::ReadError { .. } => {
            if case >= 1 {
                return Err(DirectError::NoSuchCase { case, nrun: 1 });
            }
            let mut icon: Vec<usize> = Variable::ALL
                .iter()
                .map(|v| v.default_constraint().index())
                .collect();
            icon.extend((1..=n_controls).map(|n| ICTOT + n));
            Ok(RunConstraints {
                icon,
                conval: vec![0.0; ICTOT + n_controls],
                mach: header.mach,
                xyz_ref: header.xyz_ref,
                cdref: header.cdp_used(),
            })
        }
    }
}

/// What run case `case` (from 0) of `tables` gives the solver, whether or
/// not it is one of the `NRUN` cases: OPER's `X` solves its current case
/// also when a `CASE` file AVL could not read left none (T3219).
pub(crate) fn table_constraints(
    tables: &volar_io::run::read::RunTables,
    n_controls: usize,
    case: usize,
) -> Result<RunConstraints, DirectError> {
    let nv = IVTOT + n_controls;
    let (icon, conval, p) = (
        &tables.icon[case],
        &tables.conval[case],
        &tables.parval[case],
    );
    if icon.len() != nv || conval.len() != ICTOT + n_controls {
        return Err(DirectError::Controls {
            expected: n_controls,
            found: icon.len().saturating_sub(IVTOT),
        });
    }
    let par = |k: Parameter| p[k as usize];
    Ok(RunConstraints {
        icon: icon.clone(),
        conval: conval.clone(),
        mach: par(Parameter::Mach),
        xyz_ref: [
            par(Parameter::XCg),
            par(Parameter::YCg),
            par(Parameter::ZCg),
        ],
        cdref: par(Parameter::Cd0),
    })
}

/// The operating point of run case `case` (from 0) when each of its
/// variables is set directly; a case that needs trim is an error.
///
/// Without a run file (or with one AVL gave up on), there is the one
/// default case of `RUNINI`: everything zero, the Mach number, reference
/// point and `CDp` of the `.avl` file.
// Ported from AVL 3.52 aoper.f: EXEC (the direct constraints), avl.f: RUNINI
pub fn operating_point(
    run: &RunFile,
    header: &Header,
    n_controls: usize,
    case: usize,
    axes: AxisOptions,
) -> Result<OperatingPoint, DirectError> {
    Ok(case_values(run, header, n_controls, case)?.point(header, axes))
}

/// The values of run case `case` (from 0) when each of its variables is
/// set directly, in the run file's units ([`CaseValues`]);
/// [`operating_point`] is their [`CaseValues::point`].
///
/// # Errors
/// As [`operating_point`]: [`DirectError::Trimmed`] for a case that needs
/// trim, and the errors of [`case_constraints`].
pub fn case_values(
    run: &RunFile,
    header: &Header,
    n_controls: usize,
    case: usize,
) -> Result<CaseValues, DirectError> {
    let RunConstraints {
        icon,
        conval,
        mach,
        xyz_ref,
        cdref,
    } = case_constraints(run, header, n_controls, case)?;
    for (variable, &ic) in icon.iter().enumerate() {
        let own = if variable < IVTOT {
            Variable::ALL[variable].default_constraint().index()
        } else {
            ICTOT + (variable - IVTOT + 1)
        };
        if ic == 0 {
            return Err(DirectError::Unset { variable });
        }
        if ic != own {
            return Err(DirectError::Trimmed {
                variable,
                constraint: ic,
            });
        }
    }
    let value = |c: Constraint| conval[c.index() - 1];
    Ok(CaseValues {
        alpha: value(Constraint::Alpha),
        beta: value(Constraint::Beta),
        pb2v: value(Constraint::RollRate),
        qc2v: value(Constraint::PitchRate),
        rb2v: value(Constraint::YawRate),
        controls: conval[ICTOT..].to_vec(),
        mach,
        xyz_ref,
        cdo: cdref,
    })
}

/// A directly set run case's values in the run file's units: angles in
/// degrees, rates as `pb/2V`, `qc/2V`, `rb/2V` (stability or body axes as
/// the session's [`AxisOptions`] say), control deflections, Mach number,
/// reference point and `CDo`. [`CaseValues::point`] turns them into the
/// [`OperatingPoint`] [`operating_point`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseValues {
    /// Angle of attack, degrees.
    pub alpha: f64,
    /// Sideslip, degrees.
    pub beta: f64,
    /// Roll rate `pb/2V`.
    pub pb2v: f64,
    /// Pitch rate `qc/2V`.
    pub qc2v: f64,
    /// Yaw rate `rb/2V`.
    pub rb2v: f64,
    /// Control deflections, as the run case gives them.
    pub controls: Vec<f64>,
    /// Mach number.
    pub mach: f64,
    /// Reference point (CG).
    pub xyz_ref: [f64; 3],
    /// Baseline drag `CDo`.
    pub cdo: f64,
}

impl CaseValues {
    /// The operating point, as `EXEC` sets the directly constrained
    /// variables (the rates through the reference lengths and, with
    /// stability-axis rates, turned by alpha).
    // Ported from AVL 3.52 aoper.f: EXEC (the direct constraints)
    #[must_use]
    pub fn point(&self, header: &Header, axes: AxisOptions) -> OperatingPoint {
        let dtr = std::f64::consts::PI / 180.0;
        let alpha = self.alpha * dtr;
        let (bref, cref) = (header.bref_used(), header.cref_used());
        let (px, rz) = (self.pb2v * 2.0 / bref, self.rb2v * 2.0 / bref);
        let (wx, wz) = body_rates(px, rz, alpha, axes);
        OperatingPoint {
            alpha,
            beta: self.beta * dtr,
            wrot: Vec3::new(wx, self.qc2v * 2.0 / cref, wz),
            delcon: self.controls.clone(),
            mach: self.mach,
            xyz_ref: self.xyz_ref,
            cdref: self.cdo,
        }
    }
}

/// `EXEC`'s residual `VRES` of each variable of a run case at a solved
/// state: how far the state (`p`) and its totals (`loads`, AERO's `CLTOT`,
/// `CYTOT` and `CMTOT` about `p.xyz_ref`) are from the constraint the
/// variable is driven by. `icon` and `conval` are the run case's `ICON`
/// and `CONVAL` (fixed constraints first, then one per control), as
/// [`operating_point`] reads them. Angles are in radians and rates per unit
/// speed and length, as AVL's Newton system holds them; moments use AVL's
/// axes (`DIR`) and, with stability-axis rates, are turned by alpha.
///
/// # Errors
/// [`DirectError::Unset`] for a variable whose `ICON` is 0 or past the
/// last control (AVL prints "? Illegal constraint index" and keeps a stale
/// residual), [`DirectError::Controls`] when `icon`, `conval` and the
/// deflections do not agree on the number of controls.
// Ported from AVL 3.52 aoper.f: EXEC (VRES)
pub fn constraint_residuals(
    icon: &[usize],
    conval: &[f64],
    p: &OperatingPoint,
    loads: &Loads,
    refs: &References,
    axes: AxisOptions,
) -> Result<Vec<f64>, DirectError> {
    let n = p.delcon.len();
    if icon.len() != IVTOT + n || conval.len() != ICTOT + n {
        return Err(DirectError::Controls {
            expected: n,
            found: icon.len().saturating_sub(IVTOT),
        });
    }
    let (ca, sa) = if axes.stability_axis_rates {
        (p.alpha.pcos(), p.alpha.psin())
    } else {
        (1.0, 0.0)
    };
    let dir = axes.dir();
    let dtr = std::f64::consts::PI / 180.0;
    let (w, cm) = (p.wrot, loads.cm);
    icon.iter()
        .enumerate()
        .map(|(variable, &ic)| {
            if ic == 0 || ic > ICTOT + n {
                return Err(DirectError::Unset { variable });
            }
            let v = conval[ic - 1];
            Ok(match Constraint::ALL.get(ic - 1) {
                Some(Constraint::Alpha) => p.alpha - v * dtr,
                Some(Constraint::Beta) => p.beta - v * dtr,
                Some(Constraint::RollRate) => (w.x * ca + w.z * sa) * dir - v * 2.0 / refs.bref,
                Some(Constraint::PitchRate) => w.y - v * 2.0 / refs.cref,
                Some(Constraint::YawRate) => (w.z * ca - w.x * sa) * dir - v * 2.0 / refs.bref,
                Some(Constraint::Cl) => loads.cl - v,
                Some(Constraint::Cy) => loads.cy - v,
                Some(Constraint::RollMoment) => (cm.x * ca + cm.z * sa) * dir - v,
                Some(Constraint::PitchMoment) => cm.y - v,
                Some(Constraint::YawMoment) => (cm.z * ca - cm.x * sa) * dir - v,
                None => p.delcon[ic - ICTOT - 1] - v,
            })
        })
        .collect()
}

/// `EXEC`'s Newton system at a solved state, before `LUDCMP`: the
/// residual `VRES` of each variable (as [`constraint_residuals`]) and its
/// row of the Jacobian `VSYS` (one column per variable: alpha, beta, the
/// three body rates, then the controls). The force and moment rows use
/// AERO's sensitivities (`CLTOT_U`, `CLTOT_A`, `CYTOT_U`, `CMTOT_U`, the
/// control derivatives) and `VINFAB`'s `VINF_A` and `VINF_B`, in AVL's
/// order of operations.
///
/// AVL quirk kept: `CYTOT_U` has no `CDREF` term while `CYTOT` has one
/// (`CDREF*VINF(2)*VMAG`), so the CY row's beta column misses
/// `CDREF*VINF_B(2)`; and `CLTOT_A` has no body term (AERO adds only the
/// surfaces' `CLS_A`), so the CL row's alpha column misses minus the
/// bodies' drag. AVL's trim still converges, just more slowly.
///
/// # Errors
/// As [`constraint_residuals`].
// Ported from AVL 3.52 aoper.f: EXEC (VRES, VSYS)
pub fn newton_system(
    icon: &[usize],
    conval: &[f64],
    p: &OperatingPoint,
    totals: &Totals,
    refs: &References,
    axes: AxisOptions,
) -> Result<(Vec<f64>, Vec<Vec<f64>>), DirectError> {
    newton_system_with(icon, conval, p, totals, refs, axes, None)
}

/// [`newton_system`] with AVL's two missing Jacobian terms added when
/// `bodies_cd` is `Some` (VOLAR's exact-Jacobian option, T812; not in
/// AVL): the CY row's beta column gets `CDREF*VINF_B(2)` and the CL row's
/// alpha column minus the bodies' drag (`bodies_cd`, the sum of the
/// bodies' [`BodyForce`] `cd`). The residuals are the same.
///
/// # Errors
/// As [`constraint_residuals`].
pub fn newton_system_with(
    icon: &[usize],
    conval: &[f64],
    p: &OperatingPoint,
    totals: &Totals,
    refs: &References,
    axes: AxisOptions,
    bodies_cd: Option<f64>,
) -> Result<(Vec<f64>, Vec<Vec<f64>>), DirectError> {
    let vres = constraint_residuals(icon, conval, p, &totals.loads, refs, axes)?;
    let nv = icon.len();
    let (ca, sa, ca_a, sa_a) = if axes.stability_axis_rates {
        let (ca, sa) = (p.alpha.pcos(), p.alpha.psin());
        (ca, sa, -sa, ca)
    } else {
        (1.0, 0.0, 0.0, 0.0)
    };
    let dir = axes.dir();
    let fs = vinfab(p.alpha, p.beta);
    let (va, vb) = (fs.v_alpha, fs.v_beta);
    let (w, cm) = (p.wrot, totals.loads.cm);
    let u = &totals.derivs.u;
    let d = &totals.derivs.d;
    // A derivative's dot product with VINF_A or VINF_B, left to right.
    let dot = |f: &dyn Fn(usize) -> f64, v: Vec3| f(0) * v.x + f(1) * v.y + f(2) * v.z;
    let (ia, ib, ix, iy, iz) = (0, 1, 2, 3, 4);
    let vsys = icon
        .iter()
        .map(|&ic| {
            let mut row = vec![0.0; nv];
            match Constraint::ALL.get(ic - 1) {
                Some(Constraint::Alpha) => row[ia] = 1.0,
                Some(Constraint::Beta) => row[ib] = 1.0,
                Some(Constraint::RollRate) => {
                    row[ix] = ca * dir;
                    row[iz] = sa * dir;
                    row[ia] = (w.x * ca_a + w.z * sa_a) * dir;
                }
                Some(Constraint::PitchRate) => row[iy] = 1.0,
                Some(Constraint::YawRate) => {
                    row[ix] = -sa * dir;
                    row[iz] = ca * dir;
                    row[ia] = (w.z * ca_a - w.x * sa_a) * dir;
                }
                Some(Constraint::Cl) => {
                    let f = |k: usize| u[k].cl;
                    row[ia] = dot(&f, va) + totals.loads.cl_a;
                    if let Some(cd) = bodies_cd {
                        row[ia] -= cd;
                    }
                    row[ib] = dot(&f, vb);
                    row[ix] = u[3].cl;
                    row[iy] = u[4].cl;
                    row[iz] = u[5].cl;
                    for (n, dn) in d.iter().enumerate() {
                        row[IVTOT + n] = dn.cl;
                    }
                }
                Some(Constraint::Cy) => {
                    let f = |k: usize| u[k].cy;
                    row[ia] = dot(&f, va);
                    row[ib] = dot(&f, vb);
                    if bodies_cd.is_some() {
                        row[ib] += p.cdref * vb.y;
                    }
                    row[ix] = u[3].cy;
                    row[iy] = u[4].cy;
                    row[iz] = u[5].cy;
                    for (n, dn) in d.iter().enumerate() {
                        row[IVTOT + n] = dn.cy;
                    }
                }
                Some(Constraint::RollMoment) => {
                    let fx = |k: usize| u[k].cm.x;
                    let fz = |k: usize| u[k].cm.z;
                    row[ia] = dot(&fx, va) * ca * dir
                        + dot(&fz, va) * sa * dir
                        + (cm.x * ca_a + cm.z * sa_a) * dir;
                    row[ib] = dot(&fx, vb) * ca * dir + dot(&fz, vb) * sa * dir;
                    for (k, i) in [(3, ix), (4, iy), (5, iz)] {
                        row[i] = (u[k].cm.x * ca + u[k].cm.z * sa) * dir;
                    }
                    for (n, dn) in d.iter().enumerate() {
                        row[IVTOT + n] = (dn.cm.x * ca + dn.cm.z * sa) * dir;
                    }
                }
                Some(Constraint::PitchMoment) => {
                    let f = |k: usize| u[k].cm.y;
                    row[ia] = dot(&f, va);
                    row[ib] = dot(&f, vb);
                    row[ix] = u[3].cm.y;
                    row[iy] = u[4].cm.y;
                    row[iz] = u[5].cm.y;
                    for (n, dn) in d.iter().enumerate() {
                        row[IVTOT + n] = dn.cm.y;
                    }
                }
                Some(Constraint::YawMoment) => {
                    let fx = |k: usize| u[k].cm.x;
                    let fz = |k: usize| u[k].cm.z;
                    row[ia] = dot(&fz, va) * ca * dir - dot(&fx, va) * sa * dir
                        + (cm.z * ca_a - cm.x * sa_a) * dir;
                    row[ib] = dot(&fz, vb) * ca * dir - dot(&fx, vb) * sa * dir;
                    for (k, i) in [(3, ix), (4, iy), (5, iz)] {
                        row[i] = (u[k].cm.z * ca - u[k].cm.x * sa) * dir;
                    }
                    for (n, dn) in d.iter().enumerate() {
                        row[IVTOT + n] = (dn.cm.z * ca - dn.cm.x * sa) * dir;
                    }
                }
                None => row[IVTOT + ic - ICTOT - 1] = 1.0,
            }
            row
        })
        .collect();
    Ok((vres, vsys))
}

/// `EXEC`'s convergence limit on the Newton step (`EPS`) and its largest
/// angle (`DMAX`, 90 degrees as AVL rounds it).
pub const TRIM_EPS: f64 = 0.00002;
#[allow(clippy::approx_constant)] // AVL's rounded value, not pi/2
pub const TRIM_DMAX: f64 = 1.5708;
/// `NITMAX`: the iterations `X` allows.
// Ported from AVL 3.52 avl.f: DEFINI (NITMAX)
pub const TRIM_ITERATIONS: usize = 20;

/// One Newton iteration of [`exec`]: the state its system was built at
/// (alpha and beta in radians, the body rates per unit length, the
/// deflections) and the step `EXEC` took, in the units it prints them
/// (FORMAT 1905): alpha and beta in degrees, the rates as `pb/2V`,
/// `qc/2V` and `rb/2V` (body axes), then each deflection.
///
/// `residuals` are the constraint residuals the step started from
/// ([`constraint_residuals`] at this state, the Newton system's `VRES`) and
/// `largest_residual` their largest magnitude (NaN if any is NaN), so a
/// convergence history needs no new solve.
#[derive(Debug, Clone, PartialEq)]
pub struct TrimStep {
    pub alpha: f64,
    pub beta: f64,
    pub wrot: Vec3,
    pub delcon: Vec<f64>,
    pub step: Vec<f64>,
    pub residuals: Vec<f64>,
    pub largest_residual: f64,
}

/// The largest magnitude of `values`, NaN if any is NaN, 0 for none.
fn largest_magnitude(values: &[f64]) -> f64 {
    values.iter().fold(0.0f64, |m, v| {
        if v.is_nan() || m.is_nan() {
            f64::NAN
        } else {
            m.max(v.abs())
        }
    })
}

/// A converged [`exec`]: the operating point it stopped at (with the run
/// case's Mach number, reference point and `CDo`), the solution there and
/// every step taken.
#[derive(Debug, Clone, PartialEq)]
pub struct Trimmed {
    pub point: OperatingPoint,
    pub solution: Solution,
    pub steps: Vec<TrimStep>,
}

/// Which limit a Newton step broke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimLimit {
    Alpha,
    Beta,
    RollRate,
    PitchRate,
    YawRate,
    /// VOLAR's own (T3247): control `n` (from 0) would turn a surface to a
    /// right angle, in a trim with the normals turned by the whole
    /// deflections. AVL's trims have no such limit.
    Control(usize),
}

/// Why [`exec`] stopped without a solution.
#[derive(Debug, Clone, PartialEq)]
pub enum TrimError {
    /// A variable has no constraint (see [`constraint_residuals`]).
    Constraint(DirectError),
    /// The solver chain failed at a state.
    Solve(SolveError),
    /// The Newton system is singular (AVL divides by zero and carries on).
    Singular {
        steps: Vec<TrimStep>,
        error: LuError,
        point: Box<OperatingPoint>,
    },
    /// A step went past `DMAX` (angles) or `5 DMAX / Bref` (rates):
    /// "Cannot trim". `value` is what AVL prints: the angle in degrees or
    /// the rate as `pb/2V`, `qc/2V` or `rb/2V`.
    TooLarge {
        steps: Vec<TrimStep>,
        limit: TrimLimit,
        value: f64,
        point: Box<OperatingPoint>,
    },
    /// No step fell below [`TRIM_EPS`] in the iterations allowed: "Trim
    /// convergence failed".
    NotConverged {
        steps: Vec<TrimStep>,
        point: Box<OperatingPoint>,
    },
}

impl TrimError {
    /// The state `EXEC` left when it stopped: the last state it solved at
    /// (a failing step is not taken), or `None` before the first solve.
    #[must_use]
    pub fn point(&self) -> Option<&OperatingPoint> {
        match self {
            Self::Singular { point, .. }
            | Self::TooLarge { point, .. }
            | Self::NotConverged { point, .. } => Some(point),
            Self::Constraint(_) | Self::Solve(_) => None,
        }
    }

    /// The Newton steps `EXEC` printed before it stopped (none for an
    /// error before the first solve).
    #[must_use]
    pub fn steps(&self) -> &[TrimStep] {
        match self {
            Self::Singular { steps, .. }
            | Self::TooLarge { steps, .. }
            | Self::NotConverged { steps, .. } => steps,
            Self::Constraint(_) | Self::Solve(_) => &[],
        }
    }

    /// The line AVL prints (list-directed, so it starts with a blank).
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::TooLarge { limit, value, .. } => {
                let what = match limit {
                    TrimLimit::Alpha => "Alpha too large.  a =",
                    TrimLimit::Beta => "Beta too large.  b =",
                    TrimLimit::RollRate => "Roll rate too large.  pb/2V =",
                    TrimLimit::PitchRate => "Pitch rate too large.  qc/2V =",
                    TrimLimit::YawRate => "Yaw rate too large.  rb/2V =",
                    TrimLimit::Control(n) => &format!("Control {} too large.  d =", n + 1),
                };
                format!(
                    " Cannot trim.  {what}{}",
                    volar_io::fortran_fmt::fortran_list_real(*value)
                )
            }
            Self::NotConverged { .. } => " Trim convergence failed".to_string(),
            Self::Constraint(e) => format!(" ? {e}"),
            Self::Solve(e) => format!(" {e}"),
            Self::Singular { error, .. } => format!(" {error}"),
        }
    }
}

impl std::fmt::Display for TrimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message().trim_start())
    }
}

impl std::error::Error for TrimError {}

/// What `XX` did with one run case ([`Session::execute_all`]).
#[derive(Debug, Clone, PartialEq)]
pub enum CaseOutcome {
    /// Two variables share a constraint: skipped, nothing executed.
    SharedConstraint,
    /// Converged.
    Trimmed(Box<Trimmed>),
    /// `EXEC` stopped (see [`TrimError`]).
    Failed(TrimError),
}

/// `EXEC` with `niter` Newton iterations: from the state in `start` (the
/// session's current alpha, beta, body rates and deflections, with the
/// run case's Mach number, reference point and `CDo`), first set the
/// variables the run case gives directly (alpha by alpha, and so on), then
/// solve, build the Newton system ([`newton_system`]), step, and repeat
/// until every step is below [`TRIM_EPS`] (radians, `pb/2V`-style rates,
/// degrees). A step that would take an angle past [`TRIM_DMAX`] or a rate
/// past `5 DMAX / Bref` stops as AVL does. `body_ref` is the point the
/// bodies' setup is built about (see [`Session`]).
///
/// With `niter` 0 the state is solved as it is (AVL's `NITER = 0`).
///
/// # Errors
/// [`TrimError`]; each failure carries the steps taken so far.
// Ported from AVL 3.52 aoper.f: EXEC (the Newton loop)
#[allow(clippy::too_many_arguments)]
pub fn exec(
    file: &AvlFile,
    mesh: &Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: AxisOptions,
    body_ref: [f64; 3],
) -> Result<Trimmed, TrimError> {
    let p = exec_start(file, icon, conval, start, niter)?;
    // AVL keeps the influence matrices, unit solutions and body setup
    // across the Newton iterations: build them once.
    let prepared =
        Prepared::new(file, mesh, p.mach, p.xyz_ref, body_ref).map_err(TrimError::Solve)?;
    newton_loop(
        file,
        mesh,
        &prepared,
        icon,
        conval,
        p,
        deldes,
        niter,
        axes,
        TrimOptions::default(),
        None,
    )
}

/// [`exec`] on a setup built beforehand, as AVL's `EXEC` runs when
/// `LAIC`, `LSRD` and `LVEL` are still true: many trims of one mesh at one
/// Mach number and reference point share the influence matrices, their
/// factorization and the unit solutions. The result equals [`exec`]'s
/// with the setup's body point bit for bit.
///
/// # Errors
/// As [`exec`].
///
/// # Panics
/// If the start (after its direct settings) has another Mach number or
/// reference point than the setup ([`Prepared::serves`]). The setup must
/// have been built for `file` and `mesh`.
// Ported from AVL 3.52 aoper.f: EXEC (the Newton loop, setup kept)
#[allow(clippy::too_many_arguments)]
pub fn exec_with_setup(
    prepared: &Prepared,
    file: &AvlFile,
    mesh: &Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: AxisOptions,
) -> Result<Trimmed, TrimError> {
    let p = exec_start(file, icon, conval, start, niter)?;
    assert!(
        prepared.serves(&p),
        "the setup is for another Mach number or reference point"
    );
    newton_loop(
        file,
        mesh,
        prepared,
        icon,
        conval,
        p,
        deldes,
        niter,
        axes,
        TrimOptions::default(),
        None,
    )
}

/// [`exec_with_setup`] with each Newton iteration's solve from
/// [`Prepared::solve_fast`] (the velocities from the unit solutions'
/// velocities; improvement plan B3c). The system, limits and stopping
/// test are `EXEC`'s; the solves agree with [`Prepared::solve`] to
/// round-off, so the trimmed state agrees with [`exec_with_setup`]'s to
/// round-off and may take another number of iterations at the edge of
/// the stopping test. For sweeps, not for AVL's numbers.
///
/// # Errors
/// As [`exec`].
///
/// # Panics
/// As [`exec_with_setup`].
#[allow(clippy::too_many_arguments)]
pub fn exec_fast_with_setup(
    prepared: &Prepared,
    file: &AvlFile,
    mesh: &Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: AxisOptions,
) -> Result<Trimmed, TrimError> {
    let p = exec_start(file, icon, conval, start, niter)?;
    assert!(
        prepared.serves(&p),
        "the setup is for another Mach number or reference point"
    );
    newton_loop(
        file,
        mesh,
        prepared,
        icon,
        conval,
        p,
        deldes,
        niter,
        axes,
        TrimOptions {
            fast_solve: true,
            ..TrimOptions::default()
        },
        None,
    )
}

/// VOLAR's own trim options (not in AVL); the default is AVL's trim.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrimOptions {
    /// Solve each iteration with [`Prepared::solve_fast`].
    pub fast_solve: bool,
    /// Add AVL's two missing Jacobian terms ([`newton_system_with`]):
    /// the Newton system is then the exact derivative of the residuals.
    pub exact_jacobian: bool,
}

/// [`exec_with_setup`] with VOLAR's [`TrimOptions`]. With the default
/// options it is [`exec_with_setup`], bit for bit.
///
/// # Errors
/// As [`exec`].
///
/// # Panics
/// As [`exec_with_setup`].
#[allow(clippy::too_many_arguments)]
pub fn exec_with_options(
    prepared: &Prepared,
    file: &AvlFile,
    mesh: &Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: AxisOptions,
    opts: TrimOptions,
) -> Result<Trimmed, TrimError> {
    let p = exec_start(file, icon, conval, start, niter)?;
    assert!(
        prepared.serves(&p),
        "the setup is for another Mach number or reference point"
    );
    newton_loop(
        file, mesh, prepared, icon, conval, p, deldes, niter, axes, opts, None,
    )
}

/// [`exec_with_options`] with each strip's profile drag from `polar` and
/// its section moment from `moment` (VOLAR's own, improvement plan P6/P7),
/// as [`Prepared::solve_with_polar_moments`] solves them, in every Newton
/// iteration: the Newton system comes from the same solution's totals and
/// derivatives, so the polar's drag and moment take part in the trim.
/// `polar` and `moment` that give `None` for every strip trim as
/// [`exec_with_options`], bit for bit.
///
/// # Errors
/// As [`exec`].
///
/// # Panics
/// As [`exec_with_setup`].
#[allow(clippy::too_many_arguments)]
pub fn exec_with_polars(
    prepared: &Prepared,
    file: &AvlFile,
    mesh: &Mesh,
    icon: &[usize],
    conval: &[f64],
    start: &OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: AxisOptions,
    opts: TrimOptions,
    polar: &StripPolarFn<'_>,
    moment: &StripPolarFn<'_>,
) -> Result<Trimmed, TrimError> {
    let p = exec_start(file, icon, conval, start, niter)?;
    assert!(
        prepared.serves(&p),
        "the setup is for another Mach number or reference point"
    );
    newton_loop(
        file,
        mesh,
        prepared,
        icon,
        conval,
        p,
        deldes,
        niter,
        axes,
        opts,
        Some((polar, Some(moment))),
    )
}

/// `EXEC`'s start: the constraint tables checked against the number of
/// controls, then (with `niter` > 0) the flight variables the run case
/// gives directly set from `start`.
pub(crate) fn exec_start(
    file: &AvlFile,
    icon: &[usize],
    conval: &[f64],
    start: &OperatingPoint,
    niter: usize,
) -> Result<OperatingPoint, TrimError> {
    let refs = references(&file.header);
    let dtr = std::f64::consts::PI / 180.0;
    let mut p = start.clone();
    let n = p.delcon.len();
    if icon.len() != IVTOT + n || conval.len() != ICTOT + n {
        return Err(TrimError::Constraint(DirectError::Controls {
            expected: n,
            found: icon.len().saturating_sub(IVTOT),
        }));
    }
    if niter > 0 {
        let own = |iv: usize, c: Constraint| icon[iv] == c.index();
        let v = |c: Constraint| conval[c.index() - 1];
        if own(0, Constraint::Alpha) {
            p.alpha = v(Constraint::Alpha) * dtr;
        }
        if own(1, Constraint::Beta) {
            p.beta = v(Constraint::Beta) * dtr;
        }
        if own(2, Constraint::RollRate) {
            p.wrot.x = v(Constraint::RollRate) * 2.0 / refs.bref;
        }
        if own(3, Constraint::PitchRate) {
            p.wrot.y = v(Constraint::PitchRate) * 2.0 / refs.cref;
        }
        if own(4, Constraint::YawRate) {
            p.wrot.z = v(Constraint::YawRate) * 2.0 / refs.bref;
        }
    }
    Ok(p)
}

/// [`exec`] with a setup built already (a [`Session`] keeps one between
/// run cases, as AVL keeps `LAIC`, `LSRD` and `LVEL`). `start` must carry
/// the run case's direct settings and `prepared` must serve it.
#[allow(clippy::too_many_arguments)]
fn newton_loop(
    file: &AvlFile,
    mesh: &Mesh,
    prepared: &Prepared,
    icon: &[usize],
    conval: &[f64],
    start: OperatingPoint,
    deldes: &[f64],
    niter: usize,
    axes: AxisOptions,
    opts: TrimOptions,
    polar: Option<(&StripPolarFn<'_>, Option<&StripPolarFn<'_>>)>,
) -> Result<Trimmed, TrimError> {
    let solve_at =
        |p: &OperatingPoint| prepared.solve_with(file, mesh, p, deldes, opts.fast_solve, polar);
    newton_loop_with(
        &references(&file.header),
        icon,
        conval,
        start,
        niter,
        axes,
        opts.exact_jacobian,
        None,
        &solve_at,
    )
}

/// What a trim's steps show of the controls' columns of its Newton system
/// (T3247, VOLAR's own). Those columns are AVL's, a control's effect as a
/// straight line with the vortices' own flow along the turned normals left
/// out, which is up to a quarter off for a surface that turns as a whole and
/// more at large deflections. After each step the change of the residuals
/// that the system did not foresee is put on the controls in proportion to
/// how far each moved (Broyden's update, on these columns alone).
#[derive(Default)]
struct Correction {
    /// The last step's residuals and AVL's system there, by rows.
    last: Option<(Vec<f64>, Vec<f64>)>,
    /// The last step's solution: the state changed by its negative.
    delta: Vec<f64>,
    /// What is added to AVL's system, by rows; empty before the first step.
    added: Vec<f64>,
}

impl Correction {
    /// Learns from the last step, now that the residuals are `residuals`
    /// and AVL's system is `rows`, and corrects `rows`.
    fn correct(&mut self, residuals: &[f64], rows: &mut [f64]) {
        let nv = residuals.len();
        if self.added.is_empty() {
            self.added = vec![0.0; nv * nv];
        }
        let here = (residuals.to_vec(), rows.to_vec());
        if let Some((before, system)) = self.last.replace(here) {
            let moved: f64 = self.delta[IVTOT..].iter().map(|d| d * d).sum();
            // No control moved (or a state that is not a number): nothing to
            // learn.
            if moved > 0.0 && moved.is_finite() {
                for k in 0..nv {
                    // The mean of the systems at both ends follows the bends
                    // that AVL's own columns know.
                    let foreseen: f64 = (0..nv)
                        .map(|j| {
                            let i = k * nv + j;
                            (0.5 * (system[i] + rows[i]) + self.added[i]) * self.delta[j]
                        })
                        .sum();
                    let missed = (before[k] - residuals[k]) - foreseen;
                    for j in IVTOT..nv {
                        self.added[k * nv + j] += missed * self.delta[j] / moved;
                    }
                }
            }
        }
        for (r, a) in rows.iter_mut().zip(&self.added) {
            *r += a;
        }
    }
}

/// How [`newton_loop_with`] trims with the normals turned (VOLAR's own).
pub(crate) struct WholeAngles {
    /// The largest constraint residual to stop at.
    pub tol: f64,
    /// Per control the degrees that its surfaces turn by per degree of
    /// deflection, the largest of them.
    pub gains: Vec<f64>,
}

/// The largest turn of a surface in one step of a trim with the normals
/// turned, degrees: a longer step is shortened, since the straight lines it
/// follows say little about a surface turned that far.
const WHOLE_ANGLE_STEP: f64 = 30.0;

/// Whether control `n` (from 0) is on another constraint than its own.
fn trims(icon: &[usize], n: usize) -> bool {
    icon[IVTOT + n] != ICTOT + 1 + n
}

impl WholeAngles {
    /// The part of a step to take: the controls at `delcon` that trim would
    /// change by `-delta`. No surface may turn by more than
    /// [`WHOLE_ANGLE_STEP`], nor by more than half of what it has left to a
    /// right angle.
    fn part_of(&self, icon: &[usize], delcon: &[f64], delta: &[f64]) -> f64 {
        let mut part = 1.0_f64;
        for (n, ((at, d), gain)) in delcon.iter().zip(delta).zip(&self.gains).enumerate() {
            let turn = (d * gain).abs();
            if !trims(icon, n) || turn == 0.0 {
                continue;
            }
            part = part.min(WHOLE_ANGLE_STEP / turn);
            if at * d <= 0.0 {
                part = part.min(0.5 * (90.0 - (at * gain).abs()) / turn);
            }
        }
        part
    }
}

/// [`newton_loop`] with the solve at a state from `solve_at`. `whole`
/// stops at its residual, corrects the controls' columns by what each step
/// did ([`Correction`]), and holds the controls' turns
/// ([`WholeAngles::part_of`]) until one is within a degree of a right angle;
/// `None` is AVL's loop:
/// its test, every step below [`TRIM_EPS`], and its system as it is.
#[allow(clippy::too_many_arguments)]
pub(crate) fn newton_loop_with(
    refs: &References,
    icon: &[usize],
    conval: &[f64],
    start: OperatingPoint,
    niter: usize,
    axes: AxisOptions,
    exact_jacobian: bool,
    whole: Option<&WholeAngles>,
    solve_at: &dyn Fn(&OperatingPoint) -> Result<Solution, SolveError>,
) -> Result<Trimmed, TrimError> {
    let dtr = std::f64::consts::PI / 180.0;
    let mut p = start;
    let mut solution = solve_at(&p).map_err(TrimError::Solve)?;
    let mut steps: Vec<TrimStep> = Vec::new();
    let dmaxa = TRIM_DMAX;
    let dmaxr = 5.0 * TRIM_DMAX / refs.bref;
    let mut correction = whole.map(|_| Correction::default());
    for _ in 0..niter {
        let bodies_cd = exact_jacobian.then(|| solution.bodies.iter().map(|b| b.cd).sum::<f64>());
        let (vres, vsys) =
            newton_system_with(icon, conval, &p, &solution.totals, refs, axes, bodies_cd)
                .map_err(TrimError::Constraint)?;
        let nv = vres.len();
        let residuals = vres.clone();
        let largest_residual = largest_magnitude(&residuals);
        let mut rows: Vec<f64> = vsys.into_iter().flatten().collect();
        if let Some(c) = &mut correction {
            c.correct(&residuals, &mut rows);
        }
        let solved = Lu::from_rows(nv, &rows).and_then(|lu| lu.solve(&vres));
        let mut delta = match solved {
            Ok(x) => x,
            // A system holding a NaN (the state went NaN on a NaN or
            // infinite target): AVL's LUDCMP and BAKSUB carry the NaN into
            // every part of the step and the loop runs on (T760).
            Err(LuError::NonFinite { .. }) => vec![f64::NAN; nv],
            Err(error) => {
                return Err(TrimError::Singular {
                    steps,
                    error,
                    point: Box::new(p),
                });
            }
        };
        if let (Some(c), Some(w)) = (&mut correction, whole) {
            let part = w.part_of(icon, &p.delcon, &delta[IVTOT..]);
            if part < 1.0 {
                delta.iter_mut().for_each(|d| *d *= part);
            }
            c.delta.clone_from(&delta);
        }
        let (dal, dbe) = (-delta[0], -delta[1]);
        let (dwx, dwy, dwz) = (-delta[2], -delta[3], -delta[4]);
        let ddc: Vec<f64> = delta[IVTOT..].iter().map(|d| -d).collect();
        let mut step = vec![
            dal / dtr,
            dbe / dtr,
            dwx * refs.bref / 2.0,
            dwy * refs.cref / 2.0,
            dwz * refs.bref / 2.0,
        ];
        step.extend(&ddc);
        steps.push(TrimStep {
            alpha: p.alpha,
            beta: p.beta,
            wrot: p.wrot,
            delcon: p.delcon.clone(),
            step,
            residuals,
            largest_residual,
        });
        let too_large = if (p.alpha + dal).abs() > dmaxa {
            Some((TrimLimit::Alpha, (p.alpha + dal) / dtr))
        } else if (p.beta + dbe).abs() > dmaxa {
            Some((TrimLimit::Beta, (p.beta + dbe) / dtr))
        } else if (p.wrot.x + dwx).abs() > dmaxr {
            Some((TrimLimit::RollRate, (p.wrot.x + dwx) * refs.bref * 0.5))
        } else if (p.wrot.y + dwy).abs() > dmaxr {
            Some((TrimLimit::PitchRate, (p.wrot.y + dwy) * refs.cref * 0.5))
        } else if (p.wrot.z + dwz).abs() > dmaxr {
            Some((TrimLimit::YawRate, (p.wrot.z + dwz) * refs.bref * 0.5))
        } else {
            whole.and_then(|w| {
                (0..ddc.len())
                    .map(|n| (n, p.delcon[n] + ddc[n]))
                    .find(|&(n, d)| trims(icon, n) && (d * w.gains[n]).abs() > 89.0)
                    .map(|(n, d)| (TrimLimit::Control(n), d))
            })
        };
        if let Some((limit, value)) = too_large {
            return Err(TrimError::TooLarge {
                steps,
                limit,
                value,
                point: Box::new(p),
            });
        }
        p.alpha += dal;
        p.beta += dbe;
        p.wrot = Vec3::new(p.wrot.x + dwx, p.wrot.y + dwy, p.wrot.z + dwz);
        for (d, dd) in p.delcon.iter_mut().zip(&ddc) {
            *d += dd;
        }
        solution = solve_at(&p).map_err(TrimError::Solve)?;
        // AVL's DELMAX. A NaN step never converges (AVL 3.52 runs all
        // NITMAX iterations on a NaN target, T760), so the largest
        // magnitude keeps a NaN instead of `f64::max`'s dropping it.
        let mut parts = vec![
            dal,
            dbe,
            dwx * refs.bref / 2.0,
            dwy * refs.cref / 2.0,
            dwz * refs.bref / 2.0,
        ];
        parts.extend(&ddc);
        let done = match whole {
            None => largest_magnitude(&parts) < TRIM_EPS,
            Some(w) => {
                let loads = &solution.totals.loads;
                let left = constraint_residuals(icon, conval, &p, loads, refs, axes)
                    .map_err(TrimError::Constraint)?;
                largest_magnitude(&left) < w.tol
            }
        };
        if done {
            return Ok(Trimmed {
                point: p,
                solution,
                steps,
            });
        }
    }
    if niter > 0 {
        return Err(TrimError::NotConverged {
            steps,
            point: Box::new(p),
        });
    }
    Ok(Trimmed {
        point: p,
        solution,
        steps,
    })
}

/// What a converged `EXEC` stores in the run case's parameters
/// (`PARVAL`): alpha and beta in degrees, the body rates as `pb/2V`,
/// `qc/2V` and `rb/2V` (not turned into stability axes, and without the
/// standard axes' signs), and the total CL. The other parameters are left
/// as they are. (`EXEC` also marks a trim setup's case as converged,
/// `ITRIM(IR) = IABS(ITRIM(IR))`; VOLAR has no trim setups yet, T094.)
// Ported from AVL 3.52 aoper.f: EXEC (label 191)
pub fn store_converged(t: &Trimmed, refs: &References, parval: &mut [f64; IPTOT]) {
    let dtr = std::f64::consts::PI / 180.0;
    let p = &t.point;
    parval[Parameter::Alpha as usize] = p.alpha / dtr;
    parval[Parameter::Beta as usize] = p.beta / dtr;
    parval[Parameter::RollRate as usize] = p.wrot.x * 0.5 * refs.bref;
    parval[Parameter::PitchRate as usize] = p.wrot.y * 0.5 * refs.cref;
    parval[Parameter::YawRate as usize] = p.wrot.z * 0.5 * refs.bref;
    parval[Parameter::Cl as usize] = t.solution.totals.loads.cl;
}

/// The lines `EXEC` prints for its steps (`INFO >= 1`): a header naming
/// the variables (FORMAT 1902; `names` are the controls' `DNAME`, written
/// with `A11`: cut or blank-padded to 11 bytes) and one line per step
/// (FORMAT 1905: `I3`, then `E11.3` for each value).
// Ported from AVL 3.52 aoper.f: EXEC (FORMAT 1902, 1905)
pub fn trim_listing(names: &[&[u8]], steps: &[TrimStep]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b" iter d(alpha)   d(beta)    d(pb/2V)   d(qc/2V)   d(rb/2V)  ");
    // The 1X before the names is not written when there are none (the
    // format stops at the first edit descriptor without an item).
    if !names.is_empty() {
        out.push(b' ');
    }
    for name in names {
        let mut a = name.to_vec();
        a.resize(11, b' ');
        out.extend_from_slice(&a[..11]);
    }
    out.push(b'\n');
    for (i, s) in steps.iter().enumerate() {
        out.push(b' ');
        out.extend_from_slice(volar_io::fortran_fmt::fortran_i(i as i64 + 1, 3).as_bytes());
        for v in &s.step {
            out.extend_from_slice(volar_io::fortran_fmt::fortran_e(*v, 11, 3).as_bytes());
        }
        out.push(b'\n');
    }
    out
}

/// Why the solver chain stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum SolveError {
    /// The Mach number is not below 1.
    Mach(MachError),
    /// The influence matrix is singular.
    Singular(LuError),
    /// A strip without area, which makes entries of the influence matrix NaN
    /// (T3819).
    NoArea {
        /// The strip's surface.
        surface: String,
        /// The strip's number on it, from 1.
        strip: usize,
        /// What it is without: `"chord"` or `"width"`.
        without: &'static str,
        /// What the factoring said.
        error: LuError,
    },
    /// Two strips of one component at one place, which make the influence
    /// matrix singular (T3820).
    SamePlace {
        /// The surface and the strip on it (from 1) of the zero pivot.
        strip: (String, usize),
        /// Those of the strip that it lies on.
        on: (String, usize),
        /// What the factoring said.
        error: LuError,
    },
    /// A strip's drag polar is out of order.
    Polar(PolarOrderError),
    /// The numbers of deflections do not fit the mesh.
    Deflections {
        controls: (usize, usize),
        designs: (usize, usize),
    },
    /// A reference area or length of the `.avl` header (`Sref`, `Cref`,
    /// `Bref`) is NaN or infinite. AVL replaces only values of zero or
    /// less (by 1) and goes on: a NaN gives NaN coefficients, an infinite
    /// span NaN trim steps (`tests/data/refvalues`). VOLAR refuses instead.
    Reference {
        /// `"Sref"`, `"Cref"` or `"Bref"`.
        name: &'static str,
        /// The value as read.
        value: f64,
    },
}

impl std::fmt::Display for SolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mach(e) => write!(f, "{e}"),
            Self::Singular(e) => write!(f, "{e}"),
            Self::NoArea {
                surface,
                strip,
                without,
                error,
            } => write!(
                f,
                "strip {strip} of surface `{surface}` has no {without}: {error}"
            ),
            Self::SamePlace { strip, on, error } => write!(
                f,
                "strip {} of surface `{}` lies on strip {} of surface `{}` in the same COMPONENT: \
                 {error}",
                strip.1, strip.0, on.1, on.0
            ),
            Self::Polar(e) => write!(f, "{e}"),
            Self::Deflections { controls, designs } => write!(
                f,
                "{} control deflections for {} controls, {} design values for {} design variables",
                controls.0, controls.1, designs.0, designs.1
            ),
            Self::Reference { name, value } => write!(
                f,
                "the reference value {name} in the .avl header is {value}; it must be a finite number (0 or less means 1)"
            ),
        }
    }
}

impl std::error::Error for SolveError {}

impl SolveError {
    /// The error of factoring or solving with `mesh`'s influence matrix, with
    /// the strips that cause it where they are known: [`SolveError::NoArea`]
    /// for a NaN in the row of a strip without chord or width,
    /// [`SolveError::SamePlace`] for a zero pivot in the column of a strip on
    /// top of another one, else [`SolveError::Singular`].
    fn of_matrix(error: LuError, mesh: &Mesh) -> Self {
        let named = match error {
            LuError::NonFinite { row, .. } => Self::no_area(error, mesh, row),
            LuError::Singular { column } => Self::on_another(error, mesh, column),
            _ => None,
        };
        named.unwrap_or(Self::Singular(error))
    }

    fn no_area(error: LuError, mesh: &Mesh, row: usize) -> Option<Self> {
        let j = strip_of(mesh, row)?;
        let t = &mesh.strips[j];
        let without = if t.chord == 0.0 {
            "chord"
        } else if t.width > 0.0 {
            return None;
        } else {
            "width"
        };
        let (surface, strip) = named_strip(mesh, j);
        Some(Self::NoArea {
            surface,
            strip,
            without,
            error,
        })
    }

    fn on_another(error: LuError, mesh: &Mesh, column: usize) -> Option<Self> {
        let j = strip_of(mesh, column)?;
        let edges =
            |t: &volar_geom::mesh::Strip| [(t.le_left, t.chord_left), (t.le_right, t.chord_right)];
        let component = |t: &volar_geom::mesh::Strip| mesh.surfaces[t.surface].component;
        let t = &mesh.strips[j];
        let tol = 1e-9 * (t.chord.abs() + t.width);
        let on = mesh.strips.iter().enumerate().position(|(k, u)| {
            k != j
                && component(u) == component(t)
                && u.n_vortices == t.n_vortices
                && volar_geom::strips::same_place(edges(u), edges(t), tol)
        })?;
        Some(Self::SamePlace {
            strip: named_strip(mesh, j),
            on: named_strip(mesh, on),
            error,
        })
    }
}

/// The strip that holds vortex `i` of `mesh`.
fn strip_of(mesh: &Mesh, i: usize) -> Option<usize> {
    let holds =
        |s: &volar_geom::mesh::Strip| (s.first_vortex..s.first_vortex + s.n_vortices).contains(&i);
    mesh.strips.iter().position(holds)
}

/// Strip `j`'s surface and its number on it, from 1.
fn named_strip(mesh: &Mesh, j: usize) -> (String, usize) {
    let s = &mesh.surfaces[mesh.strips[j].surface];
    (s.name.clone(), j - s.first_strip + 1)
}

/// What `EXEC` leaves for the `FT` output.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    /// `VINF` and `WROT`.
    pub flow: Flow,
    /// AERO's totals, about the operating point's reference point.
    pub totals: Totals,
    /// Each body's forces (BDFORC), in body order.
    pub bodies: Vec<BodyForce>,
    /// The Trefftz-plane forces (TPFORC).
    pub far_field: FarField,
    /// Each control's hinge moment (SFFORC's `CHINGE`), in control order.
    pub hinges: Vec<HingeMoment>,
    /// Each strip's forces and spanloading (SFFORC), in strip order.
    pub strips: Vec<StripForce>,
    /// Each surface's loads (SFFORC's `CFSURF`, `CMSURF`, `CLSURF`,
    /// `CDSURF`, `CYSURF`), in surface order, images included.
    pub surfaces: Vec<Loads>,
    /// The sensitivities of `surfaces` to the six unit components, the
    /// controls and the design variables (`CLSURF_U`, ...), in surface order.
    pub surface_derivs: Vec<crate::sfforc::Derivs<crate::sfforc::LoadsDeriv>>,
    /// Each surface's viscous drag (`CDVSURF`), in surface order.
    pub surface_cdv: Vec<f64>,
    /// Each strip's viscous drag in wind axes (`CDV_LSTRP`, 0 without a
    /// polar), in strip order.
    pub strip_cdv: Vec<f64>,
    /// The lift coefficient that each strip's polar is read at (SFFORC's
    /// `CLV`, before the viscous drag), in strip order: what the strips read
    /// can be asked again without another solve
    /// ([`crate::polar::PolarSetup::reading`]).
    pub strip_clv: Vec<f64>,
    /// Each strip's wake downwash at its Trefftz-plane trace (TPFORC's
    /// `DWWAKE`), in strip order.
    pub dwwake: Vec<f64>,
    /// Each vortex's loading across the surface (SFFORC's `DCP`), in
    /// vortex order.
    pub dcp: Vec<f64>,
    /// VOLAR's warnings about the solve (AVL prints none): the AIC matrix's
    /// condition warning when it is nearly singular.
    pub warnings: Vec<crate::linsolve::ConditionWarning>,
}

impl Solution {
    /// The totals by what adds to them: each surface with its image, then
    /// each body ([`crate::totals::totals_shares`]); all but the header's
    /// `CDp`. DERMATS's functions ([`crate::dermats::force_derivatives`], ...)
    /// give each share's derivatives, which add up to the totals' own.
    /// `header` and `mesh` are those of the solve.
    #[must_use]
    pub fn shares(
        &self,
        header: &Header,
        mesh: &Mesh,
    ) -> Vec<(crate::totals::Share, crate::totals::Totals)> {
        crate::totals::totals_shares(
            mesh,
            &self.surfaces,
            &self.surface_derivs,
            &self.surface_cdv,
            &self.bodies,
            image_planes(header).iysym,
            self.flow.vinf,
        )
    }
}

/// [`SolveError::Reference`] for the first of `Sref`, `Cref` and `Bref`
/// that is NaN or infinite.
fn check_references(refs: References) -> Result<(), SolveError> {
    for (name, value) in [
        ("Sref", refs.sref),
        ("Cref", refs.cref),
        ("Bref", refs.bref),
    ] {
        if !value.is_finite() {
            return Err(SolveError::Reference { name, value });
        }
    }
    Ok(())
}

/// The reference area and lengths AVL uses for a file.
#[must_use]
pub fn references(header: &Header) -> References {
    References {
        sref: header.sref_used(),
        cref: header.cref_used(),
        bref: header.bref_used(),
    }
}

/// The solver chain at one operating point: the influence matrices at the
/// point's Mach number, the unit solutions, their sum at the state, the
/// velocities, the surface and body forces, the totals and the
/// Trefftz-plane forces. `deldes` holds the design-variable values (AVL
/// keeps them outside the run cases; zero unless the user set them).
// Ported from AVL 3.52 aoper.f: EXEC (the calls after the operating point is known)
pub fn solve(
    file: &AvlFile,
    mesh: &Mesh,
    point: &OperatingPoint,
    deldes: &[f64],
) -> Result<Solution, SolveError> {
    solve_with_body_setup(file, mesh, point, deldes, point.xyz_ref)
}

/// The reference point AVL's body setup holds when the last of `executed`
/// runs. `executed` lists the Mach number and the reference point of the
/// run cases one AVL session executed, in order.
///
/// AVL builds the bodies' source and doublet strengths and their
/// velocities (`SRDSET`, `VSRD`) about the reference point of the run case
/// that is executed first, and `EXEC` rebuilds them only when the Mach
/// number changes (`LSRD`). A later run case that moves the centre of
/// gravity at the same Mach number therefore keeps the old point in the
/// body terms of its rate derivatives (the `M` menu's `X`, `Y` and `Z`
/// commands do rebuild them, so this looks like an oversight in AVL).
/// Forces without rotation are not touched. `None` when nothing was
/// executed.
// Ported from AVL 3.52 aoper.f: EXEC (the LSRD flag)
pub fn body_setup_reference(
    executed: impl IntoIterator<Item = (f64, [f64; 3])>,
) -> Option<[f64; 3]> {
    let mut session = Session::new();
    for (mach, xyz_ref) in executed {
        session.enter(mach, xyz_ref);
    }
    session.body_reference()
}

/// One AVL session: run cases executed in order, with the bodies' setup
/// kept between them as AVL keeps it (see [`body_setup_reference`]). A
/// new session has no setup; the first case it solves builds one about
/// its own reference point, and a later case rebuilds it only when its
/// Mach number differs from the one the setup was built at (compared as
/// AVL compares them, so a NaN always rebuilds), or after
/// [`Session::reset_body_setup`].
///
/// A session also keeps the solver's setup (influence matrices, unit
/// solutions, velocity matrices) from one case to the next while the Mach
/// number, the reference point and the bodies' setup point stay the same,
/// as AVL keeps `LAIC`, `LVEL` and `LSRD`; results are bit for bit those of
/// a fresh setup. A file with other image planes or core sizes than the
/// last case's resets the setup, as the `O` menu's `Z`, `CC`, `CW` and
/// `CS` items do (T780). A session serves one geometry: after changing it,
/// start a new one (or call [`Session::reset_setup`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    /// The Mach number and reference point of the current setup (AVL's
    /// `AMACH` and `XYZREF` when `LSRD` was last set).
    held: Option<(f64, [f64; 3])>,
    /// The image planes and core sizes of the last case executed
    /// ([`setup_options`]): a case with others resets the setup, as the
    /// `O` menu's `Z`, `CC`, `CW` and `CS` do (T780).
    options: Option<[u64; 7]>,
    /// The solver setup of the last case executed, reused by the next one
    /// at the same Mach number and points (T768).
    kept: KeptSetup,
    /// The point the bodies' strengths are set about when an off-body
    /// survey set them again ([`Session::survey_bodies`]).
    sources_ref: Option<[f64; 3]>,
    /// AVL's operating state between run cases (`ALFA`, `BETA`, `WROT`,
    /// `DELCON`): where the next [`Session::exec`] starts. Zero at
    /// start-up; an empty `delcon` means every deflection is zero.
    alpha: f64,
    beta: f64,
    wrot: [f64; 3],
    delcon: Vec<f64>,
    /// The `O` menu's `T`, `V` and `N` (AVL's globals `LTRFORCE`, `LVISC`,
    /// `LNFLD_WV`).
    forces: crate::sfforc::ForceOptions,
}

/// A kept [`Prepared`]. It only saves work: a setup is rebuilt exactly
/// as it was, so two sessions are equal whatever setups they keep.
#[derive(Debug, Clone, Default)]
struct KeptSetup(Option<std::sync::Arc<Prepared>>);

impl PartialEq for KeptSetup {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Session {
    /// A session with nothing executed yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The reference point the bodies' setup is built about, if any case
    /// was executed since the last reset.
    #[must_use]
    pub fn body_reference(&self) -> Option<[f64; 3]> {
        self.held.map(|(_, r)| r)
    }

    /// What OPER's `RE` menu's `X`, `Y` and `Z` items do to the setup
    /// (`LSRD = .FALSE.`): the next case builds the bodies' part again about
    /// its own reference point, with the influence matrices as they are
    /// (`LAIC` stands, T3628). (The `M` menu's `X`, `Y` and `Z` change only
    /// the run case: the bodies' setup is kept too, T777.)
    pub fn reset_body_setup(&mut self) {
        self.held = None;
        self.sources_ref = None;
    }

    /// What the `O` menu's symmetry and core-size options do to the setup
    /// (`LAIC`, `LSRD`, `LVEL = .FALSE.`), also when they leave the value as it
    /// is: the next case builds all of it again. [`Session::exec`] sees by
    /// itself that the file has other ones.
    pub fn reset_setup(&mut self) {
        self.reset_body_setup();
        self.kept = KeptSetup::default();
    }

    /// What building an off-body survey's matrices does to the session:
    /// `OBAIC` calls `SRDSET` again, about the reference point `xyz_ref` of
    /// that moment, and `BDFORC` uses those strengths from then on, while
    /// the velocities the bodies induce on the vortices keep the setup's
    /// point until the setup is built again.
    // Ported from AVL 3.52 obsetup.f: OBAIC (the SRDSET call)
    pub fn survey_bodies(&mut self, header: &Header, mesh: &Mesh, xyz_ref: [f64; 3]) {
        self.sources_ref = Some(xyz_ref);
        if let Some(kept) = self.kept.0.as_mut() {
            kept.set_sources_about(header, mesh, xyz_ref);
        }
    }

    /// OPER's `RE` menu's `X`, `Y` and `Z` items: move the run case's
    /// reference point (AVL's `PARVAL(IPXCG..IPZCG)`) to `xyz_ref` and
    /// reset the bodies' setup ([`Session::reset_body_setup`]), so the next
    /// case builds it about the new point. AVL resets it even when the
    /// point does not change. To move the point as the `M` menu does
    /// (setup kept), set `run.xyz_ref` alone.
    ///
    /// AVL slip not copied: the `Y` item given with its value on the same
    /// line (`y 0.1`) reads the value into `ZREF` and stores the routine's
    /// unset local `YREF` as the run case's Y (a denormal such as
    /// 0.68995-309 in tests/data/refreset/bd-re-y.log); Z is unchanged.
    // Ported from AVL 3.52 aoper.f: OPER (RE: X, Y, Z)
    pub fn set_reference(&mut self, run: &mut RunConstraints, xyz_ref: [f64; 3]) {
        run.xyz_ref = xyz_ref;
        self.reset_body_setup();
    }

    /// OPER's `RE` menu's `CD` item: set the run case's baseline drag
    /// `CDo` (AVL's `PARVAL(IPCD0)`, read into `CDREF` by the next
    /// `EXEC`). Unlike the `X`, `Y` and `Z` items, AVL resets nothing:
    /// the influence matrix and the bodies' setup are kept, so this only
    /// sets `run.cdref`. It exists so a replayed session names the item.
    // Ported from AVL 3.52 aoper.f: OPER (RE: CD)
    pub fn set_cdref(&self, run: &mut RunConstraints, cdref: f64) {
        run.cdref = cdref;
    }

    /// The `O` menu's `Z`, `CC`, `CW` and `CS` items: a file whose image
    /// planes or core sizes differ from the last case's resets the setup
    /// ([`Session::reset_setup`]), so it is built again about the
    /// case's own reference point.
    // Ported from AVL 3.52 aoper.f: OPTGET (LAIC, LSRD, LVEL = .FALSE.)
    fn check_options(&mut self, header: &Header) {
        let now = setup_options(header);
        if self.options.is_some_and(|o| o != now) {
            self.reset_setup();
        }
        self.options = Some(now);
    }

    /// The `O` menu's `T`, `V` and `N` items (T991): what the forces of the
    /// next cases include. They reset nothing, so the setup is kept, and a
    /// solution found before stays as it is until the next `X`, as in AVL.
    // Ported from AVL 3.52 aoper.f: OPTGET (T, V, N)
    pub fn set_force_options(&mut self, forces: crate::sfforc::ForceOptions) {
        self.forces = forces;
        if let Some(kept) = self.kept.0.as_mut()
            && kept.forces != forces
        {
            std::sync::Arc::make_mut(kept).forces = forces;
        }
    }

    /// The force options of [`Session::set_force_options`].
    #[must_use]
    pub fn force_options(&self) -> crate::sfforc::ForceOptions {
        self.forces
    }

    /// The solver setup kept for the next case, if any. The next
    /// [`Session::exec`] uses it when its Mach number, reference point and
    /// bodies' setup point are the setup's, and builds (and keeps) a new
    /// one otherwise; [`std::sync::Arc::ptr_eq`] tells which happened.
    /// `None` after [`Session::reset_body_setup`], though its matrices serve
    /// the next one.
    #[must_use]
    pub fn kept_setup(&self) -> Option<std::sync::Arc<Prepared>> {
        self.held.and(self.kept.0.clone())
    }

    /// OPER's `O` menu `S` item: AVL moves the strips' spanwise axis and
    /// runs `ENCALC` again (VOLAR: a mesh from
    /// [`volar_geom::mesh::Mesh::from_avl_with_span_axis`]) but resets none
    /// of `LAIC`, `LVEL`, `LSRD`, so its next `X` goes on with the
    /// influence matrices built for the old normals and solves the unit
    /// right-hand sides of the new ones with them (`GUCALC` runs at every
    /// `X`). This keeps the session's setup for `mesh` likewise; the
    /// setup's results then follow AVL's, not a fresh setup's (they differ
    /// where a strip's bound legs are not parallel, or with design changes
    /// in the normals, T3132).
    ///
    /// # Panics
    /// If `mesh` has other counts than the mesh the setup was built for
    /// (the `S` item moves no vortex).
    // Ported from AVL 3.52 aoper.f: OPTGET (S: ENCALC, flags kept)
    // Ported from AVL 3.52 asetup.f: GUCALC (the kept factors)
    pub fn keep_setup_for(&mut self, mesh: &Mesh) {
        if let Some(kept) = self.kept.0.as_mut() {
            assert!(
                kept.shape == mesh_shape(mesh),
                "the span axis moves no vortex: the mesh has other counts"
            );
            std::sync::Arc::make_mut(kept).follow_normals(mesh);
        }
    }

    /// Sets the angles (radians) and body rates (per unit length, AVL's
    /// `WROT`) the next [`Session::exec`] starts from, leaving the
    /// deflections, as MODE's `S` and `SC` do before `EXEC`.
    pub fn set_flight_state(&mut self, alpha: f64, beta: f64, wrot: [f64; 3]) {
        self.alpha = alpha;
        self.beta = beta;
        self.wrot = wrot;
    }

    /// `ALFA`, `BETA` (radians) and `WROT` (per unit length) as the last
    /// case left them, or [`Session::set_flight_state`]: zero in a new
    /// session, as AVL's `VARINI` sets them.
    // Ported from AVL 3.52 avl.f: VARINI
    #[must_use]
    pub fn flight_state(&self) -> (f64, f64, [f64; 3]) {
        (self.alpha, self.beta, self.wrot)
    }

    /// `DELCON`: the deflections (the file's units) as the last case left
    /// them; empty in a new session, where every one is zero.
    #[must_use]
    pub fn deflections(&self) -> &[f64] {
        &self.delcon
    }

    /// OPER's `I` command: clear the operating state (alpha, beta, the body
    /// rates and the deflections) to zero, so the next case starts as a new
    /// session does. The solver setup is kept. (AVL also zeroes `DELDES`,
    /// which VOLAR passes to each call.)
    // Ported from AVL 3.52 aoper.f: OPER (I)
    pub fn clear_state(&mut self) {
        self.alpha = 0.0;
        self.beta = 0.0;
        self.wrot = [0.0; 3];
        self.delcon.clear();
    }

    /// Executes a case at `mach` and `xyz_ref` as far as the body setup
    /// goes, and returns the point the setup is built about.
    // Ported from AVL 3.52 aoper.f: EXEC (the LSRD flag)
    pub fn enter(&mut self, mach: f64, xyz_ref: [f64; 3]) -> [f64; 3] {
        match self.held {
            // AVL compares the two Mach numbers as they are (`MACH.NE.AMACH`).
            Some((at, r)) if at == mach => r,
            _ => {
                self.held = Some((mach, xyz_ref));
                self.sources_ref = None;
                xyz_ref
            }
        }
    }

    /// The operating state the next [`Session::exec`] starts from (alpha
    /// and beta in radians, the body rates per unit length, the
    /// deflections, all zero at start-up), with the case's flight
    /// condition.
    #[must_use]
    pub fn start(&self, case: &RunConstraints, n_controls: usize) -> OperatingPoint {
        let mut delcon = self.delcon.clone();
        delcon.resize(n_controls, 0.0);
        OperatingPoint {
            alpha: self.alpha,
            beta: self.beta,
            wrot: Vec3::new(self.wrot[0], self.wrot[1], self.wrot[2]),
            delcon,
            mach: case.mach,
            xyz_ref: case.xyz_ref,
            cdref: case.cdref,
        }
    }

    /// `X` on a run case as the next step of this session: [`exec`] from
    /// the state the previous case left (see [`Session::start`]), with the
    /// bodies' setup the session holds. Afterwards the session holds the
    /// state `EXEC` left, also when it failed (AVL keeps its globals).
    ///
    /// # Errors
    /// As [`exec`].
    pub fn exec(
        &mut self,
        file: &AvlFile,
        mesh: &Mesh,
        case: &RunConstraints,
        deldes: &[f64],
        niter: usize,
        axes: AxisOptions,
    ) -> Result<Trimmed, TrimError> {
        self.exec_with_sections(file, mesh, case, deldes, niter, axes, None)
    }

    /// [`Session::exec`] with the strips' profile drag and pitching moment
    /// from `sections` where they give one, as [`exec_with_polars`] (T1120).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exec_with_sections(
        &mut self,
        file: &AvlFile,
        mesh: &Mesh,
        case: &RunConstraints,
        deldes: &[f64],
        niter: usize,
        axes: AxisOptions,
        sections: Option<(&StripPolarFn<'_>, Option<&StripPolarFn<'_>>)>,
    ) -> Result<Trimmed, TrimError> {
        let start = self.start(case, mesh.n_controls);
        self.check_options(&file.header);
        // After `RE` the bodies' part is built again, also about the same point.
        let reset = self.held.is_none();
        let body_ref = self.enter(case.mach, case.xyz_ref);
        let r = exec_start(file, &case.icon, &case.conval, &start, niter).and_then(|p| {
            let kept = self
                .kept
                .0
                .as_ref()
                .filter(|k| !reset && k.is_for(file, mesh, p.mach, p.xyz_ref, body_ref));
            let mut prepared = match (kept, &self.kept.0) {
                (Some(k), _) => std::sync::Arc::clone(k),
                // `LAIC` and `LVEL` still stand (T3628).
                (None, Some(k)) if k.mach.to_bits() == p.mach.to_bits() => std::sync::Arc::new(
                    k.about(file, mesh, p.xyz_ref, body_ref)
                        .map_err(TrimError::Solve)?,
                ),
                _ => std::sync::Arc::new(
                    Prepared::new(file, mesh, p.mach, p.xyz_ref, body_ref)
                        .map_err(TrimError::Solve)?
                        .with_force_options(self.forces),
                ),
            };
            if let Some(r) = self.sources_ref {
                prepared.set_sources_about(&file.header, mesh, r);
            }
            self.kept = KeptSetup(Some(std::sync::Arc::clone(&prepared)));
            newton_loop(
                file,
                mesh,
                &prepared,
                &case.icon,
                &case.conval,
                p,
                deldes,
                niter,
                axes,
                TrimOptions::default(),
                sections,
            )
        });
        let left = match &r {
            Ok(t) => Some(&t.point),
            Err(e) => e.point(),
        };
        if let Some(p) = left {
            self.alpha = p.alpha;
            self.beta = p.beta;
            self.wrot = [p.wrot.x, p.wrot.y, p.wrot.z];
            self.delcon.clone_from(&p.delcon);
        }
        r
    }

    /// `XX`: every run case of `run` in order, each as the next case of
    /// this session. A case whose variables share a constraint is skipped
    /// (AVL prints `volar_geom::input::shared_constraint_message`); the
    /// others go through [`Session::exec`] with `TRIM_ITERATIONS`, a
    /// failure moving on to the next case as AVL does. One outcome per
    /// case read (without a run file, `RUNINI`'s one case).
    ///
    /// # Errors
    /// The run cases themselves cannot be read (another number of
    /// controls).
    // Ported from AVL 3.52 aoper.f: OPER (XX)
    pub fn execute_all(
        &mut self,
        file: &AvlFile,
        mesh: &Mesh,
        run: &RunFile,
        deldes: &[f64],
        axes: AxisOptions,
    ) -> Result<Vec<CaseOutcome>, DirectError> {
        let nrun = match run {
            RunFile::Read { tables, .. } => tables.nrun,
            _ => 1,
        };
        let mut out = Vec::with_capacity(nrun);
        for ir in 0..nrun {
            let case = case_constraints(run, &file.header, mesh.n_controls, ir)?;
            let shared = !volar_geom::input::shared_constraints(&case.icon).is_empty();
            out.push(if shared {
                CaseOutcome::SharedConstraint
            } else {
                match self.exec(file, mesh, &case, deldes, TRIM_ITERATIONS, axes) {
                    Ok(t) => CaseOutcome::Trimmed(Box::new(t)),
                    Err(e) => CaseOutcome::Failed(e),
                }
            });
        }
        Ok(out)
    }

    /// [`solve`] as the next case of this session: the bodies keep the
    /// setup of an earlier case where AVL keeps it.
    pub fn solve(
        &mut self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<Solution, SolveError> {
        self.check_options(&file.header);
        let body_ref = self.enter(point.mach, point.xyz_ref);
        check_deflections(mesh, point, deldes)?;
        Prepared::for_one_state(file, mesh, point.mach, point.xyz_ref, body_ref)?
            .with_force_options(self.forces)
            .solve(file, mesh, point, deldes)
    }
}

/// [`body_setup_reference`] for run case `case` (from 0) when the cases
/// of the run file up to it were executed in order, as the reference
/// outputs were made. Trimmed cases count too: only their Mach number and
/// centre of gravity matter. Without a run file there is the one default
/// case at the `.avl` file's point. `None` when the case does not exist.
pub fn session_body_reference(run: &RunFile, header: &Header, case: usize) -> Option<[f64; 3]> {
    match run {
        RunFile::Read { tables, .. } if case < tables.nrun => {
            body_setup_reference(tables.parval[..=case].iter().map(|p| {
                let par = |k: Parameter| p[k as usize];
                (
                    par(Parameter::Mach),
                    [
                        par(Parameter::XCg),
                        par(Parameter::YCg),
                        par(Parameter::ZCg),
                    ],
                )
            }))
        }
        RunFile::Read { .. } => None,
        RunFile::Missing | RunFile::ReadError { .. } => (case == 0).then_some(header.xyz_ref),
    }
}

/// Refuses deflections that don't fit the mesh.
fn check_deflections(
    mesh: &Mesh,
    point: &OperatingPoint,
    deldes: &[f64],
) -> Result<(), SolveError> {
    if point.delcon.len() != mesh.n_controls || deldes.len() != mesh.n_designs {
        return Err(SolveError::Deflections {
            controls: (point.delcon.len(), mesh.n_controls),
            designs: (deldes.len(), mesh.n_designs),
        });
    }
    Ok(())
}

/// [`solve`] with the body setup built about `body_ref` instead of the
/// point's own reference point: what AVL computes for a run case executed
/// after others in one session (see [`body_setup_reference`]).
// Ported from AVL 3.52 aoper.f: EXEC (the calls after the operating point is known)
pub fn solve_with_body_setup(
    file: &AvlFile,
    mesh: &Mesh,
    point: &OperatingPoint,
    deldes: &[f64],
    body_ref: [f64; 3],
) -> Result<Solution, SolveError> {
    check_deflections(mesh, point, deldes)?;
    Prepared::for_one_state(file, mesh, point.mach, point.xyz_ref, body_ref)?
        .solve(file, mesh, point, deldes)
}

/// Which of the `O` menu's core sizes a typed value is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoreItem {
    /// `CC`: vortex core radius over strip chord (`VRCOREC`).
    Chord,
    /// `CW`: vortex core radius over strip width (`VRCOREW`).
    Width,
    /// `CS`: source core over body radius (`SRCORE`; a negative value
    /// uses the source line spacing instead).
    Source,
}

/// The value the `O` menu stores for a typed core size: `CC` is clamped
/// to [0, 5], `CW` to [0, 10], and `CS` keeps its sign with its size at
/// most 5. As gfortran's `MIN` and `MAX` give it, a NaN becomes the upper
/// limit (5 or 10) and `CS` takes the NaN's sign (`cs -nan` stores -5),
/// pinned against a recorded session (`tests/data/coreclamp/`).
// Ported from AVL 3.52 aoper.f: OPTGET (CC, CW, CS)
pub fn clamp_core(item: CoreItem, value: f64) -> f64 {
    match item {
        // VRCOREC = MAX( 0.0 , MIN(5.0,RINPUT(1)) )
        CoreItem::Chord => 0.0_f64.max(5.0_f64.min(value)),
        // VRCOREW = MAX( 0.0 , MIN(10.0,RINPUT(1)) )
        CoreItem::Width => 0.0_f64.max(10.0_f64.min(value)),
        // SRCORE = SIGN( MIN(5.0,ABS(SRCORE)), SRCORE )
        CoreItem::Source => 5.0_f64.min(value.abs()).copysign(value),
    }
}

/// The `O` menu's options a setup is built with, as bits: the image
/// planes (`IYSYM`, `YSYM`, `IZSYM`, `ZSYM`) and the core sizes
/// (`VRCOREC`, `VRCOREW`, `SRCORE`). Changing any of them makes AVL
/// rebuild everything (`LAIC`, `LSRD`, `LVEL` false, `OPTGET`).
// Ported from AVL 3.52 aoper.f: OPTGET (Z, CC, CW, CS)
fn setup_options(header: &Header) -> [u64; 7] {
    let planes = image_planes(header);
    let core = core_size(header);
    [
        u64::from(planes.iysym.cast_unsigned()),
        planes.ysym.to_bits(),
        u64::from(planes.izsym.cast_unsigned()),
        planes.zsym.to_bits(),
        core.chord_fraction.to_bits(),
        core.width_fraction.to_bits(),
        source_core(header).to_bits(),
    ]
}

/// The counts [`Prepared`] checks a kept setup against.
fn mesh_shape(mesh: &Mesh) -> [usize; 6] {
    [
        mesh.vortices.len(),
        mesh.strips.len(),
        mesh.surfaces.len(),
        mesh.bodies.len(),
        mesh.n_controls,
        mesh.n_designs,
    ]
}

/// A fingerprint of the whole mesh (every vortex, strip, surface, body
/// and body node, numbers by their exact values, `-0` apart from `0`), so
/// a kept setup is not used for a moved surface of the same size. It
/// hashes the bits of the vortices' numbers, and of everything else the
/// `Debug` text, which prints every `f64` so that it reads back to the same
/// bits (the vortices' text took 8 ms on b737, T3387).
fn mesh_fingerprint(mesh: &Mesh) -> u64 {
    use std::fmt::Write as _;
    use std::hash::Hasher as _;
    struct Feed(std::hash::DefaultHasher);
    impl std::fmt::Write for Feed {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    // The names are left out: the solver reads none, and a replayed session
    // may hold them in other characters than when the setup was made (T3208).
    let Mesh {
        n_controls,
        n_designs,
        surfaces,
        strips,
        vortices,
        bodies,
        body_nodes,
    } = mesh;
    let mut feed = Feed(std::hash::DefaultHasher::new());
    let counts = (n_controls, n_designs);
    write!(feed, "{counts:?} {strips:?} {body_nodes:?}").expect("hashing never fails");
    for vortex in vortices {
        hash_vortex(vortex, &mut feed.0);
    }
    for surface in surfaces {
        let mut s = surface.clone();
        s.name.clear();
        write!(feed, "{s:?}").expect("hashing never fails");
    }
    for body in bodies {
        let mut b = body.clone();
        b.name.clear();
        write!(feed, "{b:?}").expect("hashing never fails");
    }
    feed.0.finish()
}

/// Every number of `v`, for [`mesh_fingerprint`].
fn hash_vortex(v: &volar_geom::mesh::VortexElement, to: &mut std::hash::DefaultHasher) {
    use std::hash::Hash as _;
    // Without `..`: a new field must be hashed too.
    let volar_geom::mesh::VortexElement {
        left,
        right,
        center,
        control_point,
        source_point,
        dx,
        strip_chord,
        slope_vortex,
        slope_control,
        normal_control,
        normal_vortex,
        control_gain,
        normal_control_d,
        normal_vortex_d,
        normal_control_g,
        normal_vortex_g,
        component,
        enforce_flow_tangency,
        sees_freestream,
        aft_nodes,
    } = v;
    let bits = |p: &Vec3| [p.x, p.y, p.z].map(f64::to_bits);
    [
        left,
        right,
        center,
        control_point,
        source_point,
        normal_control,
        normal_vortex,
    ]
    .map(bits)
    .hash(to);
    [dx, strip_chord, slope_vortex, slope_control]
        .map(|x| x.to_bits())
        .hash(to);
    // A list's length first, so that no two lists run together.
    control_gain.len().hash(to);
    control_gain.iter().for_each(|x| x.to_bits().hash(to));
    for list in [
        normal_control_d,
        normal_vortex_d,
        normal_control_g,
        normal_vortex_g,
    ] {
        list.len().hash(to);
        list.iter().for_each(|p| bits(p).hash(to));
    }
    (component, enforce_flow_tangency, sees_freestream).hash(to);
    for volar_geom::mesh::AftNode {
        xy: [x, y],
        z_lower,
        z_upper,
    } in aft_nodes
    {
        [x, y, z_lower, z_upper].map(|x| x.to_bits()).hash(to);
    }
}

/// What the solver chain builds before it knows the state: the influence
/// matrices at one Mach number, their unit solutions about one reference
/// point, the velocity matrices, the bodies' setup and the Trefftz-plane
/// trace. `EXEC` keeps these across its Newton iterations (they change
/// only with the Mach number, the reference point or the bodies' setup
/// point), so a trim builds them once ([`exec`]); each
/// [`Prepared::solve`] is then the state-dependent part alone, with
/// results bit for bit equal to [`solve_with_body_setup`].
#[derive(Debug, Clone)]
pub struct Prepared {
    mach: f64,
    xyz_ref: [f64; 3],
    body_ref: [f64; 3],
    /// The mesh's vortex, strip, surface, body, control and design
    /// counts: a cheap guard against a setup kept for another mesh.
    shape: [usize; 6],
    /// [`mesh_fingerprint`] of the mesh it was built for: the same counts
    /// with a moved surface are another mesh.
    fingerprint: u64,
    /// The image planes and core sizes it was built with
    /// ([`setup_options`]).
    options: [u64; 7],
    pub(crate) beta: f64,
    planes: crate::influence::ImagePlanes,
    core: crate::influence::CoreSize,
    body_v: Option<crate::body_setup::BodyVelocities>,
    g0: [Vec<f64>; crate::unit::UNITS],
    gd: Vec<[Vec<f64>; crate::unit::UNITS]>,
    gg: Vec<[Vec<f64>; crate::unit::UNITS]>,
    /// The AIC factorization's condition warning (`None` when well
    /// conditioned).
    warning: Option<crate::linsolve::ConditionWarning>,
    /// Shared by the setups moved to other reference points (T1062).
    mats: std::sync::Arc<crate::velsum::VelocityMatrices>,
    /// The unit solutions' velocities ([`crate::velsum::unit_velocities`]),
    /// built on the first [`Prepared::solve_fast`]: the AVL-compatible
    /// path never pays for them.
    unit_v: std::sync::OnceLock<crate::velsum::UnitVelocities>,
    /// The normalwash AIC matrix and its LU factors, kept for VOLAR's own
    /// extra right-hand sides (wake-lag derivatives).
    aic: std::sync::Arc<crate::aic::Aic>,
    /// Built with the setup, or on the first [`Prepared::lu`] for a fast
    /// moved setup ([`Prepared::with_moved_fast`]), which has none.
    lu: std::sync::Arc<std::sync::OnceLock<crate::linsolve::Lu>>,
    lines: Vec<crate::body::BodyLine>,
    /// The point `lines`' strengths are set about: `body_ref`, or an
    /// off-body survey's ([`Session::survey_bodies`]).
    lines_ref: [f64; 3],
    trace: Vec<crate::tpforc::TraceStrip>,
    /// What the wakes of `trace` do to one another at unit circulation.
    wake_pairs: std::sync::Arc<WakePairs>,
    /// What the forces include ([`Prepared::with_force_options`]).
    forces: crate::sfforc::ForceOptions,
}

/// The bytes a [`Prepared`] holds in its matrices, which grow with the
/// square of the vortex count ([`Prepared::memory`], T1062); everything else
/// in it is small beside them (it grows with the count itself, or with the
/// square of the strip count). Setups moved to another reference
/// point ([`Prepared::moved_to`]) share all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupMemory {
    /// `WC_GAM` and `WV_GAM`: three numbers per pair of vortices, twice.
    pub velocities: usize,
    /// `AICN`: one number per pair.
    pub aic: usize,
    /// The factors, L and U each stored in full: two numbers per pair (0
    /// for a fast moved setup that has not needed them).
    pub lu: usize,
}

impl SetupMemory {
    /// All of them.
    #[must_use]
    pub fn total(&self) -> usize {
        self.velocities + self.aic + self.lu
    }
}

/// What [`Prepared::build`] solves the unit solutions with.
enum Factors<'a> {
    /// A new factorization of the AIC matrix.
    New,
    /// Another setup's factorization of the same matrix (T3039).
    Kept(std::sync::Arc<std::sync::OnceLock<crate::linsolve::Lu>>),
    /// The Schur complement of the moved vortices (T1608).
    Bordered(&'a crate::linsolve::BorderedSolve<'a>),
}

/// A setup's matrices brought up to a moved mesh.
struct Moved<'a> {
    aic: std::sync::Arc<crate::aic::Aic>,
    mats: std::sync::Arc<crate::velsum::VelocityMatrices>,
    /// [`crate::aic::changed_vortices`].
    changed: Vec<usize>,
    /// [`Factors::Kept`] when none changed.
    factors: Factors<'a>,
}

impl<'a> Moved<'a> {
    /// `aic` and `mats` of `old` with the vortices `changed` recomputed for
    /// `mesh`, copied first only when they change and are shared.
    #[allow(clippy::too_many_arguments)]
    fn new(
        mut aic: std::sync::Arc<crate::aic::Aic>,
        mut mats: std::sync::Arc<crate::velsum::VelocityMatrices>,
        old: &Mesh,
        mesh: &Mesh,
        beta: f64,
        planes: &crate::ImagePlanes,
        core: &crate::CoreSize,
        changed: Vec<usize>,
        factors: Factors<'a>,
    ) -> Self {
        use std::sync::Arc;
        // The velocities have no normal in them: a twist leaves them.
        let displaced = crate::aic::displaced_vortices(old, mesh, &changed);
        // T3389: a setup of `Prepared::for_one_state` holds none.
        let held = mats.n == mesh.vortices.len();
        if held && !displaced.is_empty() {
            let mats = Arc::make_mut(&mut mats);
            crate::velsum::update_velocity_matrices(mats, mesh, beta, planes, core, &displaced);
        }
        if !changed.is_empty() {
            let aic = Arc::make_mut(&mut aic);
            if held {
                crate::aic::update_aic_from(aic, mesh, &mats.at_control, &changed);
            } else {
                crate::aic::update_aic(aic, mesh, beta, planes, core, &changed);
            }
        }
        Self {
            aic,
            mats,
            changed,
            factors,
        }
    }
}

impl Prepared {
    /// The state-independent part of the chain at Mach number `mach`,
    /// reference point `xyz_ref` and the bodies' setup point `body_ref`.
    ///
    /// # Errors
    /// [`SolveError::Mach`] at Mach 1 or above, [`SolveError::Singular`]
    /// for a singular influence matrix.
    // Ported from AVL 3.52 aoper.f: EXEC (SETUP, GUCALC, GDCALC; what LAIC, LSRD and LVEL keep)
    pub fn new(
        file: &AvlFile,
        mesh: &Mesh,
        mach: f64,
        xyz_ref: [f64; 3],
        body_ref: [f64; 3],
    ) -> Result<Self, SolveError> {
        let beta = prandtl_glauert(mach).map_err(SolveError::Mach)?;
        let planes = image_planes(&file.header);
        let core = core_size(&file.header);
        let mats = velocity_matrices(mesh, beta, &planes, &core);
        let aic = crate::aic::normalwash_aic_from(mesh, &mats.at_control);
        Self::build(file, mesh, mach, xyz_ref, body_ref, aic, mats, Factors::New)
    }

    /// [`Prepared::new`] without the velocity matrices, two thirds of its
    /// memory (T2826): for [`Prepared::solve`] of one state, which then sums
    /// them row by row ([`crate::velsum::velsum_once`]) with the same bits.
    /// Nothing else may be asked of it, so it stays in this crate (T2829:
    /// [`crate::convergence::Doubled`] solves several states from one), but
    /// [`Prepared::into_moved`], which gives one of the same kind (T3389).
    pub(crate) fn for_one_state(
        file: &AvlFile,
        mesh: &Mesh,
        mach: f64,
        xyz_ref: [f64; 3],
        body_ref: [f64; 3],
    ) -> Result<Self, SolveError> {
        let beta = prandtl_glauert(mach).map_err(SolveError::Mach)?;
        let (planes, core) = (image_planes(&file.header), core_size(&file.header));
        let aic = normalwash_aic(mesh, beta, &planes, &core);
        let none = crate::velsum::VelocityMatrices {
            n: 0,
            at_control: Vec::new(),
            at_bound: Vec::new(),
        };
        Self::build(file, mesh, mach, xyz_ref, body_ref, aic, none, Factors::New)
    }

    /// [`Prepared::new`] for [`Prepared::solve_fast`] alone (T2814): the unit
    /// velocities are built with it, the same bits, and none of the matrices
    /// is kept (nor the velocity ones ever held), so that a grid of many Mach
    /// numbers holds next to nothing per setup. Nothing else may be asked of
    /// it, as of [`Prepared::for_one_state`].
    pub(crate) fn for_fast_states(
        file: &AvlFile,
        mesh: &Mesh,
        mach: f64,
        xyz_ref: [f64; 3],
        body_ref: [f64; 3],
    ) -> Result<Self, SolveError> {
        let mut p = Self::for_one_state(file, mesh, mach, xyz_ref, body_ref)?;
        p.aic = std::sync::Arc::new(crate::aic::Aic {
            n: 0,
            matrix: Vec::new(),
            lvnc: Vec::new(),
        });
        p.lu = std::sync::Arc::default();
        let options = (p.beta, &p.planes, &p.core);
        let v = crate::velsum::unit_velocities_once_bound(mesh, options, &p.unit_solutions());
        p.unit_v = std::sync::OnceLock::from(v);
        Ok(p)
    }

    /// This setup with OPER's force options `forces` (its menu's `T`, `V` and
    /// `N`, T991): every solve, load and trim from it includes what they
    /// say, and so do the setups moved from it. [`Prepared::new`] starts
    /// with AVL's defaults. No matrix depends on them.
    #[must_use]
    pub fn with_force_options(mut self, forces: crate::sfforc::ForceOptions) -> Self {
        self.forces = forces;
        self
    }

    /// This setup with the moment reference point renamed to `xyz_ref`:
    /// the circulations and the bodies' velocities stay those about the old
    /// one, only the forces and moments made of them are about the new one,
    /// as AVL's `AERO` sums them when `XYZREF` moved without a new `EXEC`
    /// (T2785). [`Prepared::moved_to`] is the setup of a real move.
    // Ported from AVL 3.52 aoper.f: OPTGET (S: ENCALC, AERO)
    pub(crate) fn summed_about(mut self, xyz_ref: [f64; 3]) -> Self {
        self.xyz_ref = xyz_ref;
        self
    }

    /// The Mach number it is for.
    #[must_use]
    pub fn mach(&self) -> f64 {
        self.mach
    }

    /// The force options of [`Prepared::with_force_options`].
    #[must_use]
    pub fn force_options(&self) -> crate::sfforc::ForceOptions {
        self.forces
    }

    /// [`Prepared::new`] for `mesh`, a moved copy of `old` (the mesh this
    /// setup was built for), at this setup's Mach number and points (T1605,
    /// plan B8a): the AIC matrix and (T1608) the velocity matrices come
    /// from this setup's through [`crate::aic::update_aic`] and
    /// [`crate::velsum::update_velocity_matrices`], recomputing only the
    /// rows and columns of the vortices that moved
    /// ([`crate::aic::changed_vortices`]); the factorization, unit
    /// solutions and the rest are built as `new` builds them. When no
    /// vortex moved (a hinge line, a section polar), the matrices and the
    /// factorization are this setup's own, shared (T3039). Bit for bit
    /// [`Prepared::new`]`(file, mesh, ...)`. When the meshes differ in
    /// layout or `file`'s image planes or cores differ from this setup's,
    /// it is `new` itself.
    ///
    /// # Errors
    /// As [`Prepared::new`].
    pub fn with_moved(&self, old: &Mesh, file: &AvlFile, mesh: &Mesh) -> Result<Self, SolveError> {
        match self.moved_matrices(old, file, mesh) {
            Some(m) => Self::build(
                file,
                mesh,
                self.mach,
                self.xyz_ref,
                self.body_ref,
                m.aic,
                m.mats,
                m.factors,
            ),
            None => Self::new(file, mesh, self.mach, self.xyz_ref, self.body_ref),
        }
        .map(|p| p.with_force_options(self.forces))
    }

    /// The factors of this setup's AIC matrix with the vortices `moving`
    /// left out of the fixed block (T1608): what
    /// [`Prepared::with_moved_fast`] solves moved setups with. Build it
    /// once per base setup with every vortex the moves will touch.
    ///
    /// # Errors
    /// As [`crate::linsolve::BorderedLu::new`].
    pub fn bordered(
        &self,
        moving: &[usize],
    ) -> Result<crate::linsolve::BorderedLu, crate::linsolve::BorderError> {
        crate::linsolve::BorderedLu::new(self.aic.n, &self.aic.matrix, moving)
    }

    /// [`Prepared::with_moved`] for the fast path (T1608, plan B8b): the
    /// unit, control and design solutions come through `bordered` (this
    /// setup's [`Prepared::bordered`]) and the Schur complement of the
    /// moved vortices, with one step of iterative refinement each, instead
    /// of a new factorization. Equal to a fresh setup to rounding, not bit
    /// for bit, so the AVL-compatible path never uses it; no condition
    /// warning; [`Prepared::lu`] factors in full on first use. When a
    /// vortex outside `bordered`'s moving set moved, or the Schur
    /// complement can't be factored, it is [`Prepared::with_moved`].
    ///
    /// # Errors
    /// As [`Prepared::new`].
    pub fn with_moved_fast(
        &self,
        bordered: &crate::linsolve::BorderedLu,
        old: &Mesh,
        file: &AvlFile,
        mesh: &Mesh,
    ) -> Result<Self, SolveError> {
        let Some(Moved {
            aic, mats, changed, ..
        }) = self.moved_matrices(old, file, mesh)
        else {
            return Self::new(file, mesh, self.mach, self.xyz_ref, self.body_ref)
                .map(|p| p.with_force_options(self.forces));
        };
        if bordered.dim() != aic.n {
            return self.with_moved(old, file, mesh);
        }
        let mut is_moving = vec![false; aic.n];
        for &k in bordered.moving() {
            is_moving[k] = true;
        }
        if !changed.iter().all(|&k| is_moving[k]) {
            return self.with_moved(old, file, mesh);
        }
        let Ok(solver) = bordered.update(&aic.matrix) else {
            return self.with_moved(old, file, mesh);
        };
        Self::build(
            file,
            mesh,
            self.mach,
            self.xyz_ref,
            self.body_ref,
            aic,
            mats,
            Factors::Bordered(&solver),
        )
        .map(|p| p.with_force_options(self.forces))
    }

    /// [`Prepared::with_moved`] taking this setup by value (T1606): its AIC
    /// and velocity matrices are updated in place instead of copied, so a
    /// chain of moves (a geometry sweep) copies nothing. Bit for bit
    /// [`Prepared::new`] of the moved mesh.
    ///
    /// # Errors
    /// As [`Prepared::new`].
    pub fn into_moved(self, old: &Mesh, file: &AvlFile, mesh: &Mesh) -> Result<Self, SolveError> {
        let (mach, xyz_ref, body_ref) = (self.mach, self.xyz_ref, self.body_ref);
        let forces = self.forces;
        let one_state = self.mats.n != self.aic.n;
        match self.into_moved_matrices(old, file, mesh) {
            Some(m) => Self::build(
                file, mesh, mach, xyz_ref, body_ref, m.aic, m.mats, m.factors,
            ),
            None if one_state => Self::for_one_state(file, mesh, mach, xyz_ref, body_ref),
            None => Self::new(file, mesh, mach, xyz_ref, body_ref),
        }
        .map(|p| p.with_force_options(forces))
    }

    /// [`Prepared::with_moved_fast`] taking this setup by value (T1609),
    /// its matrices updated in place. `bordered` must come from a setup
    /// whose AIC matrix has this one's fixed block (the chain's first
    /// setup); otherwise, or when a vortex outside its moving set moved,
    /// it is [`Prepared::into_moved`].
    ///
    /// # Errors
    /// As [`Prepared::new`].
    pub fn into_moved_fast(
        self,
        bordered: &crate::linsolve::BorderedLu,
        old: &Mesh,
        file: &AvlFile,
        mesh: &Mesh,
    ) -> Result<Self, SolveError> {
        let (mach, xyz_ref, body_ref) = (self.mach, self.xyz_ref, self.body_ref);
        let forces = self.forces;
        let one_state = self.mats.n != self.aic.n;
        let kept = move |p: Self| p.with_force_options(forces);
        let Some(Moved {
            aic,
            mats,
            changed,
            factors,
        }) = self.into_moved_matrices(old, file, mesh)
        else {
            if one_state {
                return Self::for_one_state(file, mesh, mach, xyz_ref, body_ref).map(kept);
            }
            return Self::new(file, mesh, mach, xyz_ref, body_ref).map(kept);
        };
        let exact = |aic, mats| {
            Self::build(file, mesh, mach, xyz_ref, body_ref, aic, mats, factors).map(kept)
        };
        if bordered.dim() != mesh.vortices.len() {
            return exact(aic, mats);
        }
        let mut is_moving = vec![false; mesh.vortices.len()];
        for &k in bordered.moving() {
            is_moving[k] = true;
        }
        if !changed.iter().all(|&k| is_moving[k]) {
            return exact(aic, mats);
        }
        match bordered.update(&aic.matrix) {
            Ok(solver) => Self::build(
                file,
                mesh,
                mach,
                xyz_ref,
                body_ref,
                aic,
                mats,
                Factors::Bordered(&solver),
            )
            .map(kept),
            Err(_) => exact(aic, mats),
        }
    }

    /// [`Prepared::moved_matrices`] on this setup's own matrices.
    fn into_moved_matrices(
        self,
        old: &Mesh,
        file: &AvlFile,
        mesh: &Mesh,
    ) -> Option<Moved<'static>> {
        let changed = self.moved_vortices(old, file, mesh)?;
        let factors = self.kept_factors(&changed);
        let (beta, planes, core) = (self.beta, self.planes, self.core);
        let (aic, mats) = (self.aic, self.mats);
        Some(Moved::new(
            aic, mats, old, mesh, beta, &planes, &core, changed, factors,
        ))
    }

    /// This setup's AIC and velocity matrices updated to `mesh` and the
    /// vortices that moved, or `None` when only a new setup fits.
    fn moved_matrices(&self, old: &Mesh, file: &AvlFile, mesh: &Mesh) -> Option<Moved<'static>> {
        let changed = self.moved_vortices(old, file, mesh)?;
        let factors = self.kept_factors(&changed);
        Some(Moved::new(
            self.aic.clone(),
            self.mats.clone(),
            old,
            mesh,
            self.beta,
            &self.planes,
            &self.core,
            changed,
            factors,
        ))
    }

    /// The vortices of `mesh` that moved from `old`, `None` when `file`'s
    /// image planes or cores or the layout are others.
    fn moved_vortices(&self, old: &Mesh, file: &AvlFile, mesh: &Mesh) -> Option<Vec<usize>> {
        if setup_options(&file.header) != self.options {
            return None;
        }
        crate::aic::changed_vortices(old, mesh)
    }

    /// This setup's own factorization for a mesh in which the vortices
    /// `changed` moved: the same matrix when none did.
    fn kept_factors(&self, changed: &[usize]) -> Factors<'static> {
        if changed.is_empty() && self.lu.get().is_some() {
            Factors::Kept(self.lu.clone())
        } else {
            Factors::New
        }
    }

    /// [`Prepared::new`] around the AIC matrix `aic` and the velocity
    /// matrices `mats` of `mesh`, the unit solutions through `factors`.
    #[allow(clippy::too_many_arguments)]
    fn build(
        file: &AvlFile,
        mesh: &Mesh,
        mach: f64,
        xyz_ref: [f64; 3],
        body_ref: [f64; 3],
        aic: impl Into<std::sync::Arc<crate::aic::Aic>>,
        mats: impl Into<std::sync::Arc<crate::velsum::VelocityMatrices>>,
        factors: Factors<'_>,
    ) -> Result<Self, SolveError> {
        let aic = aic.into();
        let header = &file.header;
        let r = xyz_ref;
        let rv = Vec3::new(body_ref[0], body_ref[1], body_ref[2]);
        let beta = prandtl_glauert(mach).map_err(SolveError::Mach)?;
        let planes = image_planes(header);
        let core = core_size(header);
        let body_v = (!mesh.bodies.is_empty())
            .then(|| body_velocities(mesh, beta, &planes, source_core(header), rv));
        let at_control = body_v.as_ref().map(|b| b.at_control.as_slice());
        let (
            crate::unit::UnitSolutions {
                g0,
                gd,
                gg,
                warning,
            },
            lu,
        ) = match factors {
            Factors::New => {
                let (s, lu) = all_unit_solutions_with_lu(mesh, &aic, r, at_control)
                    .map_err(|e| SolveError::of_matrix(e, mesh))?;
                (s, std::sync::Arc::new(std::sync::OnceLock::from(lu)))
            }
            Factors::Kept(kept) => {
                let lu = kept.get().expect("factored");
                let s = crate::unit::all_unit_solutions_from_lu(mesh, &aic, lu, r, at_control)
                    .map_err(|e| SolveError::of_matrix(e, mesh))?;
                (s, kept)
            }
            Factors::Bordered(b) => (
                crate::unit::all_unit_solutions_bordered(mesh, &aic, b, r, at_control)
                    .map_err(|e| SolveError::of_matrix(e, mesh))?,
                std::sync::Arc::default(),
            ),
        };
        let lines = body_lines(mesh, beta, rv, planes.iysym);
        let trace = trefftz_trace(mesh, mach);
        let wake_pairs = WakePairs::new(mesh, &trace, planes, core).into();
        Ok(Self {
            mach,
            xyz_ref,
            body_ref,
            shape: mesh_shape(mesh),
            fingerprint: mesh_fingerprint(mesh),
            options: setup_options(header),
            beta,
            planes,
            core,
            body_v,
            g0,
            gd,
            gg,
            warning,
            mats: mats.into(),
            unit_v: std::sync::OnceLock::new(),
            aic,
            lu,
            lines,
            lines_ref: body_ref,
            trace,
            wake_pairs,
            forces: crate::sfforc::ForceOptions::default(),
        })
    }

    /// The unit solutions and the Trefftz plane's trace of `mesh`, this
    /// setup's own but for its normals and strip axes, with the kept
    /// influence matrices and factors.
    fn follow_normals(&mut self, mesh: &Mesh) {
        let fingerprint = mesh_fingerprint(mesh);
        if fingerprint == self.fingerprint {
            return;
        }
        let bodies = self.body_v.as_ref().map(|b| b.at_control.as_slice());
        let s = crate::unit::all_unit_solutions_from_lu(
            mesh,
            &self.aic,
            self.lu(),
            self.xyz_ref,
            bodies,
        )
        .expect("the factors are of this size");
        (self.g0, self.gd, self.gg) = (s.g0, s.gd, s.gg);
        self.unit_v = std::sync::OnceLock::new();
        self.trace = trefftz_trace(mesh, self.mach);
        self.wake_pairs = WakePairs::new(mesh, &self.trace, self.planes, self.core).into();
        self.fingerprint = fingerprint;
    }

    /// This setup with the design variables at `deldes` built in (T2724):
    /// each unit solution takes its change per unit of a design variable
    /// times the variable, as GAMSUM adds it at every state, so states
    /// solved on it with zero design variables have the twist. For what
    /// takes no design variables of its own, such as
    /// [`crate::decamber::stall_sweep`]. A setup made for a moved mesh from
    /// it ([`Prepared::with_moved`]) has no twist again.
    ///
    /// # Panics
    /// If `deldes` is shorter than the mesh's design variables, as
    /// [`gamsum`].
    #[must_use]
    pub fn twisted(mut self, deldes: &[f64]) -> Self {
        assert!(deldes.len() >= self.gg.len(), "one DELDES per design");
        for (change, x) in self.gg.iter().zip(deldes) {
            for (unit, change) in self.g0.iter_mut().zip(change) {
                for (g, d) in unit.iter_mut().zip(change) {
                    *g += d * x;
                }
            }
        }
        // They hold the unit solutions' velocities.
        self.unit_v = std::sync::OnceLock::new();
        self
    }

    /// Decambering's strip camber solutions on this setup (T1034,
    /// [`crate::decamber::StripCamber`]): six unit right-hand sides per
    /// strip solved with the stored LU factors, the bodies' velocities
    /// about the setup's reference point included.
    ///
    /// # Errors
    /// [`SolveError::Singular`] when the stored factors refuse a solve.
    pub fn strip_camber(&self, mesh: &Mesh) -> Result<crate::decamber::StripCamber, SolveError> {
        let bodies = self.body_velocities();
        crate::decamber::StripCamber::new(mesh, &self.aic, self.lu(), self.xyz_ref, bodies)
            .map_err(SolveError::Singular)
    }

    /// The bodies' velocities at the control points (six per vortex), `None`
    /// without a body.
    #[must_use]
    pub fn body_velocities(&self) -> Option<&[volar_geom::Vec3]> {
        self.body_v.as_ref().map(|b| b.at_control.as_slice())
    }

    /// Each strip's lift coefficient from the circulation at `point`
    /// (T1037, [`crate::decamber::strip_cl_gamma`] of GAMSUM's
    /// circulation): decambering's lattice lift before any decambering.
    #[must_use]
    pub fn strip_cl0(&self, mesh: &Mesh, point: &OperatingPoint, deldes: &[f64]) -> Vec<f64> {
        let flow = Flow {
            vinf: vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        let gam = gamsum(&self.g0, &self.gd, &self.gg, &point.delcon, deldes, &flow).gam;
        crate::decamber::strip_cl_gamma(mesh, &gam)
    }

    /// The bytes this setup's matrices hold (T1062).
    #[must_use]
    pub fn memory(&self) -> SetupMemory {
        let vec3 = |v: &[Vec3]| std::mem::size_of_val(v);
        SetupMemory {
            velocities: vec3(&self.mats.at_control) + vec3(&self.mats.at_bound),
            aic: std::mem::size_of_val(&self.aic.matrix[..]),
            lu: self.lu.get().map_or(0, crate::linsolve::Lu::bytes),
        }
    }

    /// The normalwash AIC matrix this setup was factored from.
    #[must_use]
    pub fn aic(&self) -> &crate::aic::Aic {
        &self.aic
    }

    /// The LU factors of [`Prepared::aic`].
    #[must_use]
    ///
    /// # Panics
    /// When a fast moved setup ([`Prepared::with_moved_fast`]) factors in
    /// full on first use and its AIC matrix is singular (its unit
    /// solutions were solved, so this does not happen in practice).
    pub fn lu(&self) -> &crate::linsolve::Lu {
        if self.lu.get().is_none() {
            // Not inside the lock: a thread that waits for the others in the
            // factorization may take up work that asks for this one (T3399).
            let lu = crate::linsolve::Lu::from_rows(self.aic.n, &self.aic.matrix)
                .expect("the moved AIC matrix factors");
            let _ = self.lu.set(lu);
        }
        self.lu.get().expect("just set")
    }

    /// The unit solution of flow unit `u` (`GAM_U`: 0, 1, 2 the
    /// freestream x, y, z; 3, 4, 5 the rotations about x, y, z), one
    /// circulation per vortex.
    #[must_use]
    pub fn unit_gamma(&self, u: usize) -> &[f64] {
        &self.g0[u]
    }

    /// The change of the unit solutions per degree of control `k` (from 0;
    /// AVL's `GAM_U_D`), one circulation per vortex for each flow unit
    /// ([`Prepared::unit_gamma`]'s order).
    ///
    /// # Panics
    /// If the model has no control `k`.
    #[must_use]
    pub fn control_gammas(&self, k: usize) -> &[Vec<f64>; crate::unit::UNITS] {
        &self.gd[k]
    }

    /// The setup of the same `mesh` at the same Mach number about other points
    /// (T3628): bit for bit [`Prepared::new`]`(file, mesh, mach, xyz_ref,
    /// body_ref)`, but with this setup's influence and velocity matrices and
    /// factors, which hold no point; only the unit solutions (and with bodies
    /// their velocities) are found again, as AVL's `EXEC` does while `LAIC`
    /// and `LVEL` stand. A twist of [`Prepared::twisted`] is gone. For another
    /// mesh or other image planes or cores, it is `new` itself.
    ///
    /// # Errors
    /// As [`Prepared::new`].
    // Ported from AVL 3.52 aoper.f: EXEC (SETUP, GUCALC, GDCALC with LAIC and LVEL set)
    pub fn about(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        xyz_ref: [f64; 3],
        body_ref: [f64; 3],
    ) -> Result<Self, SolveError> {
        if self.is_of(file, mesh) && self.lu.get().is_some() {
            let factors = Factors::Kept(self.lu.clone());
            let (aic, mats) = (self.aic.clone(), self.mats.clone());
            Self::build(file, mesh, self.mach, xyz_ref, body_ref, aic, mats, factors)
        } else {
            Self::new(file, mesh, self.mach, xyz_ref, body_ref)
        }
        .map(|p| p.with_force_options(self.forces))
    }

    /// This setup about another reference point `xyz_ref` (the bodies'
    /// setup point moving with it, as [`Prepared::new`]`(file, mesh, mach,
    /// xyz_ref, xyz_ref)` builds it). Without bodies no new factorization
    /// is needed: a rotation about the new point is the old one plus a
    /// uniform onset (`-dr x omega`), so each rotation unit solution (and
    /// its control and design sensitivities) moves by a combination of the
    /// freestream ones. Equal to a fresh setup to round-off, not bit for
    /// bit. With bodies (T1006) the bodies' setup point moves too, and the
    /// same holds for everything the bodies add: their source and doublet
    /// strengths per unit (SRDSET's onset at each node moves by the same
    /// uniform `-dr x omega`), the velocities they induce at the control
    /// points and bound legs (VSRD, linear in the strengths) and through
    /// them the unit solutions, so one AIC and one LU still serve. A setup
    /// whose bodies' point is not its reference point (a session's stale
    /// body setup) builds the fresh setup instead.
    ///
    /// # Errors
    /// As [`Prepared::new`], when it builds a fresh setup.
    pub fn moved_to(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        xyz_ref: [f64; 3],
    ) -> Result<Self, SolveError> {
        let bodies = self.body_v.is_some() || !mesh.bodies.is_empty();
        if bodies
            && (self.body_v.is_none()
                || self.body_ref.map(f64::to_bits) != self.xyz_ref.map(f64::to_bits))
        {
            return Prepared::new(file, mesh, self.mach, xyz_ref, xyz_ref)
                .map(|p| p.with_force_options(self.forces));
        }
        let dr = [
            xyz_ref[0] - self.xyz_ref[0],
            xyz_ref[1] - self.xyz_ref[1],
            xyz_ref[2] - self.xyz_ref[2],
        ];
        // c[k][j]: the freestream unit j's share of rotation unit k,
        // -(dr x e_k)_j.
        let c: [[f64; 3]; 3] = std::array::from_fn(|k| {
            let mut e = [0.0; 3];
            e[k] = 1.0;
            let x = [
                dr[1] * e[2] - dr[2] * e[1],
                dr[2] * e[0] - dr[0] * e[2],
                dr[0] * e[1] - dr[1] * e[0],
            ];
            [-x[0], -x[1], -x[2]]
        });
        let shift = |g: &[Vec<f64>; crate::unit::UNITS]| -> [Vec<f64>; crate::unit::UNITS] {
            std::array::from_fn(|u| {
                if u < 3 {
                    g[u].clone()
                } else {
                    let k = u - 3;
                    (0..g[u].len())
                        .map(|i| {
                            g[u][i] + c[k][0] * g[0][i] + c[k][1] * g[1][i] + c[k][2] * g[2][i]
                        })
                        .collect()
                }
            })
        };
        // The bodies' per-unit quantities, `nu` units per point or segment,
        // move the same way (T1006).
        let shift_vecs = |v: &[Vec3]| -> Vec<Vec3> {
            let nu = crate::unit::UNITS;
            let mut out = v.to_vec();
            for (i, w) in out.chunks_mut(nu).enumerate() {
                let f = &v[i * nu..i * nu + 3];
                for k in 0..3 {
                    let c = c[k];
                    let x = &mut w[3 + k];
                    x.x += c[0] * f[0].x + c[1] * f[1].x + c[2] * f[2].x;
                    x.y += c[0] * f[0].y + c[1] * f[1].y + c[2] * f[2].y;
                    x.z += c[0] * f[0].z + c[1] * f[1].z + c[2] * f[2].z;
                }
            }
            out
        };
        let body_v = self
            .body_v
            .as_ref()
            .map(|b| crate::body_setup::BodyVelocities {
                at_control: shift_vecs(&b.at_control),
                at_bound: shift_vecs(&b.at_bound),
            });
        let lines = self
            .lines
            .iter()
            .map(|l| {
                let mut l = l.clone();
                for seg in &mut l.strengths {
                    let f: [crate::body::SegmentStrength; 3] = [seg[0], seg[1], seg[2]];
                    for k in 0..3 {
                        let c = c[k];
                        let x = &mut seg[3 + k];
                        x.source += c[0] * f[0].source + c[1] * f[1].source + c[2] * f[2].source;
                        for m in 0..3 {
                            x.doublet[m] += c[0] * f[0].doublet[m]
                                + c[1] * f[1].doublet[m]
                                + c[2] * f[2].doublet[m];
                        }
                    }
                }
                l
            })
            .collect();
        Ok(Self {
            mach: self.mach,
            xyz_ref,
            body_ref: xyz_ref,
            shape: self.shape,
            fingerprint: self.fingerprint,
            options: self.options,
            beta: self.beta,
            planes: self.planes,
            core: self.core,
            body_v,
            g0: shift(&self.g0),
            gd: self.gd.iter().map(shift).collect(),
            gg: self.gg.iter().map(shift).collect(),
            warning: self.warning,
            mats: self.mats.clone(),
            unit_v: std::sync::OnceLock::new(),
            // The AIC does not depend on the reference point.
            aic: self.aic.clone(),
            lu: self.lu.clone(),
            lines,
            lines_ref: xyz_ref,
            trace: self.trace.clone(),
            wake_pairs: self.wake_pairs.clone(),
            forces: self.forces,
        })
    }

    /// Set the bodies' strengths about `xyz_ref`, everything else kept
    /// ([`Session::survey_bodies`]); nothing without bodies or when they
    /// are already.
    fn set_sources_about(
        self: &mut std::sync::Arc<Self>,
        header: &Header,
        mesh: &Mesh,
        xyz_ref: [f64; 3],
    ) {
        let bits = |v: [f64; 3]| v.map(f64::to_bits);
        if mesh.bodies.is_empty() || bits(self.lines_ref) == bits(xyz_ref) {
            return;
        }
        let r = Vec3::new(xyz_ref[0], xyz_ref[1], xyz_ref[2]);
        let iysym = image_planes(header).iysym;
        let lines = body_lines(mesh, self.beta, r, iysym);
        let own = std::sync::Arc::make_mut(self);
        own.lines = lines;
        own.lines_ref = xyz_ref;
    }

    /// Whether this setup serves `point` (its Mach number and reference
    /// point, compared bit for bit).
    #[must_use]
    pub fn serves(&self, point: &OperatingPoint) -> bool {
        self.is_at(point.mach, point.xyz_ref)
    }

    /// [`Prepared::serves`] of a state with this Mach number and reference
    /// point.
    #[must_use]
    pub fn is_at(&self, mach: f64, xyz_ref: [f64; 3]) -> bool {
        self.mach.to_bits() == mach.to_bits()
            && self.xyz_ref.map(f64::to_bits) == xyz_ref.map(f64::to_bits)
    }

    /// Which of AVL's setup flags (`LAIC`, `LSRD`, `LVEL`) a session that
    /// used this setup and then `newer` had reset, so `SETUP` built those
    /// parts again: all three after a new Mach number, other setup options
    /// (`Z`, `CC`, `CW`, `CS`) or a mesh with other counts; only `LSRD`
    /// when just the bodies' setup point moved (`RE`'s X, Y, Z); none when
    /// only the moment reference point or the spanwise axis moved (AVL
    /// computes those again at every `EXEC`, or keeps the flags).
    #[must_use]
    pub fn avl_rebuilds(&self, newer: &Prepared) -> [bool; 3] {
        let bits = |v: [f64; 3]| v.map(f64::to_bits);
        if self.mach.to_bits() != newer.mach.to_bits()
            || self.options != newer.options
            || self.shape != newer.shape
        {
            [true; 3]
        } else {
            [false, bits(self.body_ref) != bits(newer.body_ref), false]
        }
    }

    /// Whether it was built for `mesh` (by its counts and its fingerprint) with
    /// `file`'s image planes and core sizes.
    fn is_of(&self, file: &AvlFile, mesh: &Mesh) -> bool {
        self.shape == mesh_shape(mesh)
            && self.options == setup_options(&file.header)
            && self.fingerprint == mesh_fingerprint(mesh)
    }

    /// Whether this setup is the one `Prepared::new(_, mesh, mach,
    /// xyz_ref, body_ref)` would build: the Mach number and the two points
    /// compared bit for bit, the mesh by its counts and its fingerprint.
    fn is_for(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        mach: f64,
        xyz_ref: [f64; 3],
        body_ref: [f64; 3],
    ) -> bool {
        let bits = |v: [f64; 3]| v.map(f64::to_bits);
        self.mach.to_bits() == mach.to_bits()
            && bits(self.xyz_ref) == bits(xyz_ref)
            && bits(self.body_ref) == bits(body_ref)
            && self.is_of(file, mesh)
    }

    /// The solver chain at `point` from this setup.
    ///
    /// # Errors
    /// [`SolveError::Deflections`] when the deflections do not fit the
    /// mesh, [`SolveError::Polar`] for a drag polar out of order.
    ///
    /// # Panics
    /// If `point` has another Mach number or reference point than the
    /// setup ([`Prepared::serves`]).
    // Ported from AVL 3.52 aoper.f: EXEC (GAMSUM, VELSUM, AERO, TPFORC)
    pub fn solve(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<Solution, SolveError> {
        self.solve_with(file, mesh, point, deldes, false, None)
    }

    /// [`Prepared::solve`] with each strip's profile drag from `polar`
    /// instead of AVL's `CDCL` (VOLAR's own, improvement plan P6, off unless
    /// called): `polar(j, cl)` gives strip `j`'s `cd` and `dcd/dcl` at its
    /// lift coefficient `cl` (as AVL's `CDCL` call sees it), or `None` for
    /// a strip without profile drag. The drag enters the strip forces,
    /// their sensitivities and the totals exactly as AVL's does.
    ///
    /// # Errors
    /// As [`Prepared::solve`] (a polar never fails here).
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    pub fn solve_with_polars(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
        polar: &StripPolarFn<'_>,
    ) -> Result<Solution, SolveError> {
        self.solve_with(file, mesh, point, deldes, false, Some((polar, None)))
    }

    /// [`Prepared::solve_with_polars`] with each strip's section pitching
    /// moment too ([`crate::sfforc::section_moment`]): `moment(j, cl)`
    /// gives strip `j`'s `cm` and `dcm/dcl` at its lift coefficient, or
    /// `None` for none (VOLAR's own, improvement plan P6).
    ///
    /// # Errors
    /// As [`Prepared::solve`].
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    pub fn solve_with_polar_moments(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
        polar: &StripPolarFn<'_>,
        moment: &StripPolarFn<'_>,
    ) -> Result<Solution, SolveError> {
        self.solve_with(
            file,
            mesh,
            point,
            deldes,
            false,
            Some((polar, Some(moment))),
        )
    }

    /// [`Prepared::solve`] with the velocities from the unit solutions'
    /// velocities ([`crate::velsum::velsum_fast`], O(N) per state; plan
    /// B3a), built once on the first call. Equal to [`Prepared::solve`]
    /// to round-off, not bit for bit: for sweeps, not for AVL's numbers.
    ///
    /// # Errors
    /// As [`Prepared::solve`].
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    pub fn solve_fast(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<Solution, SolveError> {
        self.solve_with(file, mesh, point, deldes, true, None)
    }

    /// [`Prepared::solve_fast`] at every state of `points` (each with the
    /// design-variable values `deldes`), in parallel over the states
    /// (improvement plan B3b). Each state is solved on its own, so the
    /// results equal a serial loop of [`Prepared::solve_fast`] bit for
    /// bit, in `points` order.
    ///
    /// # Panics
    /// As [`Prepared::solve`], for any state.
    #[must_use]
    pub fn solve_batch(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        points: &[OperatingPoint],
        deldes: &[f64],
    ) -> Vec<Result<Solution, SolveError>> {
        use rayon::prelude::*;
        // Build the unit velocities once, before the states race for them.
        let _ = self.unit_velocities();
        points
            .par_iter()
            .map(|p| self.solve_fast(file, mesh, p, deldes))
            .collect()
    }

    /// VOLAR's warning when this setup's AIC matrix is nearly singular
    /// (estimated condition number above
    /// [`crate::linsolve::CONDITION_WARNING`]); every [`Solution`] of the
    /// setup carries it in [`Solution::warnings`].
    #[must_use]
    pub fn warning(&self) -> Option<crate::linsolve::ConditionWarning> {
        self.warning
    }

    /// The unit solutions' velocities at the bound legs, built on the first
    /// call (none at the control points, T3396).
    #[must_use]
    pub fn unit_velocities(&self) -> &crate::velsum::UnitVelocities {
        self.unit_v.get_or_init(|| {
            crate::velsum::unit_velocities_bound(&self.mats, &self.unit_solutions())
        })
    }

    /// [`Prepared::unit_velocities`] built now, through the matrix library's
    /// products (T3387): the loads are equal to rounding, for the sides of a
    /// sensitivity.
    pub(crate) fn build_unit_velocities_blocked(&self) {
        let build = || crate::velsum::unit_velocities_blocked(&self.mats, &self.unit_solutions());
        self.unit_v.get_or_init(build);
    }

    fn unit_solutions(&self) -> crate::unit::UnitSolutions {
        crate::unit::UnitSolutions {
            g0: self.g0.clone(),
            gd: self.gd.clone(),
            gg: self.gg.clone(),
            warning: self.warning,
        }
    }

    /// Each vortex's force at `point` (SFFORC's `FGAM`, `DCP` and their
    /// unit, control and design sensitivities, with this setup's
    /// [`Prepared::force_options`]), from this setup: what [`Prepared::solve`] sums into its [`Solution`], for
    /// callers that need the per-vortex values. Bit for bit the forces of
    /// a fresh chain at the same state.
    ///
    /// # Errors
    /// [`SolveError::Deflections`] when `point.delcon` or `deldes` does not
    /// fit the mesh.
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    // Ported from AVL 3.52 aoper.f: EXEC (GAMSUM, VELSUM, then AERO's SFFORC)
    pub fn vortex_forces(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<Vec<crate::sfforc::VortexForce>, SolveError> {
        self.check_point(mesh, point, deldes)?;
        Ok(self.forces_at(mesh, point, deldes, false).1)
    }

    /// [`Prepared::vortex_forces`] with the velocities from the unit
    /// solutions' velocities ([`crate::velsum::velsum_fast`], O(N) per
    /// state, as [`Prepared::solve_fast`]): equal to round-off, not bit for
    /// bit. The exact path spends almost all its time in VELSUM's O(N^2)
    /// sum (T837, T984).
    ///
    /// # Errors
    /// As [`Prepared::vortex_forces`].
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    pub fn vortex_forces_fast(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<Vec<crate::sfforc::VortexForce>, SolveError> {
        self.check_point(mesh, point, deldes)?;
        Ok(self.forces_at(mesh, point, deldes, true).1)
    }

    /// Each vortex's circulation at `point` (GAMSUM's `GAM`, over the
    /// freestream speed, in the geometry's length unit), in vortex order:
    /// the one [`Prepared::vortex_forces`]' forces are `2 GAM (VEFF x G)`
    /// of.
    ///
    /// # Errors
    /// As [`Prepared::vortex_forces`].
    // Ported from AVL 3.52 aoper.f: EXEC (GAMSUM)
    pub fn circulations(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<Vec<f64>, SolveError> {
        self.check_point(mesh, point, deldes)?;
        let flow = Flow {
            vinf: vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        Ok(gamsum(&self.g0, &self.gd, &self.gg, &point.delcon, deldes, &flow).gam)
    }

    /// VOLAR's own (T3237): the flow through the lattice at `point` by its
    /// source, each surface's vortices, the bodies, the flight speed with
    /// the turn rates, and the turned controls.
    ///
    /// # Errors
    /// As [`Prepared::vortex_forces`].
    pub fn normalwash_parts(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<crate::lag::NormalwashParts, SolveError> {
        let gam = self.circulations(mesh, point, deldes)?;
        let vinf = vinfab(point.alpha, point.beta).v;
        let w = point.wrot;
        let flow = [vinf.x, vinf.y, vinf.z, w.x, w.y, w.z];
        let units = crate::unit::UNITS;
        let of_bodies = self.body_velocities();
        let n = mesh.vortices.len();
        let mut parts = crate::lag::NormalwashParts {
            surfaces: crate::lag::surface_normalwash(mesh, &self.aic, &gam),
            bodies: Vec::with_capacity(n),
            onset: Vec::with_capacity(n),
            controls: Vec::with_capacity(n),
        };
        for (i, v) in mesh.vortices.iter().enumerate() {
            let mut onset = Vec3::ZERO;
            let mut body = Vec3::ZERO;
            for (u, f) in flow.iter().enumerate() {
                onset += crate::unit::unit_velocity(mesh, i, u, point.xyz_ref, None) * *f;
                if let Some(b) = of_bodies {
                    body += b[i * units + u] * *f;
                }
            }
            let turned = (v.normal_control_d.iter().zip(&point.delcon))
                .chain(v.normal_control_g.iter().zip(deldes))
                .fold(Vec3::ZERO, |sum, (e, d)| sum + *e * *d);
            parts.onset.push(onset.dot(v.normal_control));
            parts.bodies.push(body.dot(v.normal_control));
            parts.controls.push((onset + body).dot(turned));
        }
        Ok(parts)
    }

    /// The influence matrices of an off-body survey at `points`
    /// ([`crate::offbody::off_body_matrices`]) at this setup's Mach number,
    /// image planes and vortex cores. The bodies' rotational part is about
    /// `xyz_ref`, as AVL builds it when the survey is run.
    // Ported from AVL 3.52 obsetup.f: OBAIC
    #[must_use]
    pub fn off_body_matrices(
        &self,
        header: &Header,
        mesh: &Mesh,
        xyz_ref: [f64; 3],
        points: &[Vec3],
    ) -> crate::offbody::OffBodyMatrices {
        let r = Vec3::new(xyz_ref[0], xyz_ref[1], xyz_ref[2]);
        crate::offbody::off_body_matrices(
            mesh,
            self.beta,
            &self.planes,
            &self.core,
            source_core(header),
            &body_lines(mesh, self.beta, r, self.planes.iysym),
            points,
        )
    }

    /// The velocities of the solution at `point` at the points of an
    /// off-body survey ([`crate::offbody::off_body_velocities`]).
    ///
    /// # Errors
    /// As [`Prepared::vortex_forces`].
    pub fn off_body_velocities(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
        matrices: &crate::offbody::OffBodyMatrices,
    ) -> Result<Vec<crate::offbody::OffBodyVelocity>, SolveError> {
        let gam = self.circulations(mesh, point, deldes)?;
        let flow = Flow {
            vinf: vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        Ok(crate::offbody::off_body_velocities(matrices, &gam, &flow))
    }

    /// The far field of a state at `point` with its own slopes (T3151). With
    /// both symmetry planes on, those of `CDFF` and `SPANEF` in
    /// [`Solution::far_field`] are AVL's, which subtracts the image in both
    /// planes from the sensitivities of the velocities it is added to
    /// ([`crate::tpforc::trace_velocities`]); here it is added to both. With
    /// one plane or none the two are the same, bit for bit, and so are the
    /// values with any.
    ///
    /// # Errors
    /// As [`Prepared::solve`] for a `point` or `deldes` that does not fit.
    pub fn far_field_with_own_slopes(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<FarField, SolveError> {
        self.check_point(mesh, point, deldes)?;
        let refs = references(&file.header);
        check_references(refs)?;
        let (_, circ) = self.circulation_at(point, deldes);
        let strips = strip_circulations(mesh, &circ);
        let v = (self.wake_pairs).velocities(&self.trace, &strips, Slopes::Own);
        let iysym = self.planes.iysym;
        Ok(far_field(mesh, &self.trace, &strips, &v, iysym, refs))
    }

    /// Each body segment's force at `point` per unit dynamic pressure,
    /// with its point of application ([`crate::loads::BodyLoad`]), from
    /// this setup: the per-segment terms BDFORC sums into
    /// [`Solution::bodies`]. Empty without bodies.
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    #[must_use]
    pub fn body_loads(&self, point: &OperatingPoint) -> Vec<crate::loads::BodyLoad> {
        assert!(self.serves(point), "a point of another setup");
        let flow = Flow {
            vinf: vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        let mut out = Vec::new();
        for (body, (line, strength)) in self
            .lines
            .iter()
            .zip(body_strengths(&self.lines, &flow))
            .enumerate()
        {
            let src: Vec<f64> = strength.iter().map(|x| x.source).collect();
            let forces =
                crate::bdforc::body_segment_forces(line, &src, self.beta, &flow, point.xyz_ref);
            for (segment, (at, force)) in forces.into_iter().enumerate() {
                out.push(crate::loads::BodyLoad {
                    body,
                    segment,
                    point: at,
                    force,
                });
            }
        }
        out
    }

    /// Every load of the state `point`: the vortices' forces
    /// ([`crate::loads::element_loads`]), the strips' viscous drag
    /// ([`crate::loads::viscous_loads`]) and the bodies' segment forces
    /// ([`Prepared::body_loads`]), in that order, per unit dynamic
    /// pressure. The totals add to them only `CDREF`'s baseline drag and,
    /// with `IYSYM = 1`, the mirror half; surfaces left out of the totals
    /// (`NOLOAD`) still have their loads.
    ///
    /// # Errors
    /// As [`Prepared::vortex_forces`], and [`SolveError::Polar`] for a
    /// drag polar out of order.
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    pub fn loads(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<Vec<crate::loads::Load>, SolveError> {
        use crate::loads::{Load, element_loads, viscous_loads};
        let forces = self.vortex_forces(mesh, point, deldes)?;
        let mut out: Vec<Load> = element_loads(mesh, &forces)
            .into_iter()
            .map(Load::Surface)
            .collect();
        if self.forces.viscous {
            let visc = viscous_loads(mesh, &forces, point).map_err(SolveError::Polar)?;
            out.extend(visc.into_iter().map(Load::Viscous));
        }
        out.extend(self.body_loads(point).into_iter().map(Load::Body));
        Ok(out)
    }

    /// [`Prepared::loads`] with the strips' profile drag from section
    /// polars (`polar(j, cl)`, as [`Prepared::solve_with_polars`] takes
    /// it; [`crate::loads::viscous_loads_with`]) instead of their `CDCL`.
    ///
    /// # Errors
    /// As [`Prepared::vortex_forces`].
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    pub fn loads_with_polars(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
        polar: &crate::sfforc::StripPolarFn<'_>,
    ) -> Result<Vec<crate::loads::Load>, SolveError> {
        use crate::loads::{Load, element_loads, viscous_loads_with};
        let forces = self.vortex_forces(mesh, point, deldes)?;
        let mut out: Vec<Load> = element_loads(mesh, &forces)
            .into_iter()
            .map(Load::Surface)
            .collect();
        if self.forces.viscous {
            let visc = viscous_loads_with(mesh, &forces, point, polar);
            out.extend(visc.into_iter().map(Load::Viscous));
        }
        out.extend(self.body_loads(point).into_iter().map(Load::Body));
        Ok(out)
    }

    /// [`Prepared::loads_with_polars`] followed by every strip's section
    /// couple from the polars' moments (`moment(j, cl)`: the section's `cm`
    /// and `dcm/dcl`, as [`crate::sfforc::section_moment`] takes it) as a
    /// [`crate::loads::Load::Couple`] at the strip's quarter-chord point,
    /// surface by surface, after every other load (T1300): one list whose
    /// forces and moments add to the polar solve's totals (less the run
    /// case's CDo). Strips `moment` does not answer get no couple. The
    /// vortex forces are computed once for both.
    ///
    /// # Errors
    /// As [`Prepared::vortex_forces`].
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    pub fn loads_with_polar_moments(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
        drag: &crate::sfforc::StripPolarFn<'_>,
        moment: &crate::sfforc::StripPolarFn<'_>,
    ) -> Result<Vec<crate::loads::Load>, SolveError> {
        use crate::loads::{CoupleLoad, Load, element_loads, viscous_loads_with};
        let forces = self.vortex_forces(mesh, point, deldes)?;
        let mut out: Vec<Load> = element_loads(mesh, &forces)
            .into_iter()
            .map(Load::Surface)
            .collect();
        if self.forces.viscous {
            let visc = viscous_loads_with(mesh, &forces, point, drag);
            out.extend(visc.into_iter().map(Load::Viscous));
        }
        out.extend(self.body_loads(point).into_iter().map(Load::Body));
        let r = point.xyz_ref;
        let strips = crate::sfforc::strip_forces(mesh, &forces, r);
        let derivs = crate::sfforc::strips_derivs(mesh, &forces, r, point.alpha);
        let flow = crate::Flow {
            vinf: crate::vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        for surface in 0..mesh.surfaces.len() {
            for j in mesh.surface_strips(surface) {
                let s = &mesh.strips[j];
                let camber = crate::camber::camber_moment(mesh, j, self.beta);
                let Some((m, _)) = crate::sfforc::section_moment(
                    s,
                    &strips[j],
                    &derivs[j],
                    &flow,
                    r,
                    camber,
                    |cl| moment(j, cl),
                ) else {
                    continue;
                };
                // The strip area times its chord, in the CLI's order (T1118).
                let k = s.chord * s.width * s.chord;
                out.push(Load::Couple(CoupleLoad {
                    surface,
                    strip: j,
                    point: volar_geom::Vec3::new(s.le.x + 0.25 * s.chord, s.le.y, s.le.z),
                    moment: volar_geom::Vec3::new(m.x * k, m.y * k, m.z * k),
                }));
            }
        }
        Ok(out)
    }

    /// [`Prepared::vortex_forces_fast`] at every state of `points` (each
    /// with the design-variable values `deldes`), in parallel over the
    /// states, as [`Prepared::solve_batch`] does for the totals. Each state
    /// is computed on its own, so the results equal a serial loop of
    /// [`Prepared::vortex_forces_fast`] bit for bit, in `points` order.
    ///
    /// # Panics
    /// As [`Prepared::solve`], for any state.
    #[must_use]
    pub fn vortex_forces_batch(
        &self,
        mesh: &Mesh,
        points: &[OperatingPoint],
        deldes: &[f64],
    ) -> Vec<Result<Vec<crate::sfforc::VortexForce>, SolveError>> {
        use rayon::prelude::*;
        // Build the unit velocities once, before the states race for them.
        let _ = self.unit_velocities();
        points
            .par_iter()
            .map(|p| self.vortex_forces_fast(mesh, p, deldes))
            .collect()
    }

    /// The checks every solve from this setup makes first.
    fn check_point(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> Result<(), SolveError> {
        assert!(
            self.serves(point),
            "the setup is for another Mach number or reference point"
        );
        check_deflections(mesh, point, deldes)
    }

    /// `GAM_U` at `point`'s control and design deflections: the unit
    /// solutions GAMSUM sums the state's circulation from (unit order as
    /// [`Prepared::unit_gamma`]).
    #[must_use]
    pub fn unit_gammas_at(
        &self,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> [Vec<f64>; crate::unit::UNITS] {
        let flow = Flow {
            vinf: vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        gamsum(&self.g0, &self.gd, &self.gg, &point.delcon, deldes, &flow).gam_u
    }

    /// VOLAR's own (wake-lag derivatives): the force and moment
    /// coefficients a circulation change `dgam` adds at `point`, to first
    /// order: per vortex `2 dgam (V x g) + 2 gam (dV x g)`, with `V` the
    /// onset plus the horseshoes' velocity at the bound-leg midpoint
    /// (SFFORC's default near field, or the total one as
    /// [`Prepared::force_options`] say), `gam` the state's circulation, `g`
    /// the bound leg and `dV` what `dgam` induces there; the trailing legs'
    /// `2 dgam (V x g)` too when the options have them. AVL's geometry
    /// axes, moments about `point.xyz_ref`, normalized as `CFTOT` and
    /// `CMTOT` (forces by `Sref`, roll and yaw by `Sref Bref`, pitch by
    /// `Sref Cref`).
    ///
    /// # Errors
    /// As [`Prepared::solve`].
    pub fn circulation_coefficients(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
        dgam: &[f64],
    ) -> Result<([f64; 3], [f64; 3]), SolveError> {
        self.check_point(mesh, point, deldes)?;
        let refs = references(&file.header);
        check_references(refs)?;
        let n = mesh.vortices.len();
        assert_eq!(dgam.len(), n, "one circulation change per vortex");
        let flow = Flow {
            vinf: vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        let circ = gamsum(&self.g0, &self.gd, &self.gg, &point.delcon, deldes, &flow);
        let vel = crate::velsum::velsum_bound(&self.mats, &circ, self.body_v.as_ref(), &flow);
        let near = match self.forces.near_field {
            crate::sfforc::NearField::Horseshoes => &vel.horseshoes.bound,
            crate::sfforc::NearField::Total => &vel.total.bound,
        };
        let r0 = point.xyz_ref;
        let (mut f, mut m) = ([0.0; 3], [0.0; 3]);
        for (i, v) in mesh.vortices.iter().enumerate() {
            let row = &self.mats.at_bound[i * n..(i + 1) * n];
            let mut dv = [0.0; 3];
            for (w, d) in row.iter().zip(dgam) {
                dv[0] += w.x * d;
                dv[1] += w.y * d;
                dv[2] += w.z * d;
            }
            let rr = [v.center.x - r0[0], v.center.y - r0[1], v.center.z - r0[2]];
            let w = point.wrot;
            let vv = near[i];
            let veff = [
                flow.vinf.x + (rr[1] * w.z - rr[2] * w.y) + vv.x,
                flow.vinf.y + (rr[2] * w.x - rr[0] * w.z) + vv.y,
                flow.vinf.z + (rr[0] * w.y - rr[1] * w.x) + vv.z,
            ];
            let g = [
                v.right.x - v.left.x,
                v.right.y - v.left.y,
                v.right.z - v.left.z,
            ];
            let cross = |a: [f64; 3], b: [f64; 3]| {
                [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ]
            };
            let (a, b) = (cross(veff, g), cross(dv, g));
            let df: [f64; 3] =
                std::array::from_fn(|k| 2.0 * dgam[i] * a[k] + 2.0 * circ.gam[i] * b[k]);
            let dm = cross(rr, df);
            for k in 0..3 {
                f[k] += df[k];
                m[k] += dm[k];
            }
        }
        if self.forces.trailing_legs {
            // `dgam`'s own share alone: the legs see no induced velocity.
            let change = crate::sfforc::VortexState {
                gam: 0.0,
                gam_u: [0.0; crate::unit::UNITS],
                gam_d: &[],
                gam_g: &[],
                induced: Vec3::new(0.0, 0.0, 0.0),
                induced_u: [Vec3::new(0.0, 0.0, 0.0); crate::unit::UNITS],
                induced_d: &[],
                induced_g: &[],
            };
            for s in &mesh.strips {
                let k = s.first_vortex..s.first_vortex + s.n_vortices;
                for (v, &gam) in mesh.vortices[k.clone()].iter().zip(&dgam[k]) {
                    let state = crate::sfforc::VortexState { gam, ..change };
                    for l in crate::sfforc::trailing_leg_forces(v, s, &flow, r0, &state) {
                        let rr = [l.point.x - r0[0], l.point.y - r0[1], l.point.z - r0[2]];
                        let df = [l.force.x, l.force.y, l.force.z];
                        let dm = [
                            rr[1] * df[2] - rr[2] * df[1],
                            rr[2] * df[0] - rr[0] * df[2],
                            rr[0] * df[1] - rr[1] * df[0],
                        ];
                        for k in 0..3 {
                            f[k] += df[k];
                            m[k] += dm[k];
                        }
                    }
                }
            }
        }
        let cf = f.map(|x| x / refs.sref);
        let cm = [
            m[0] / (refs.sref * refs.bref),
            m[1] / (refs.sref * refs.cref),
            m[2] / (refs.sref * refs.bref),
        ];
        Ok((cf, cm))
    }

    /// GAMSUM, VELSUM (exact or fast) and the vortex forces at `point`:
    /// the flow, the forces and the circulation.
    fn forces_at(
        &self,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
        fast: bool,
    ) -> (
        Flow,
        Vec<crate::sfforc::VortexForce>,
        crate::gamsum::Circulation,
    ) {
        VELOCITY_SUMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (flow, circ) = self.circulation_at(point, deldes);
        let vel = if fast {
            crate::velsum::velsum_fast(
                self.unit_velocities(),
                self.body_v.as_ref(),
                &point.delcon,
                deldes,
                &flow,
            )
        } else if self.mats.n == mesh.vortices.len() {
            crate::velsum::velsum_bound(&self.mats, &circ, self.body_v.as_ref(), &flow)
        } else {
            // T2826: `for_one_state`.
            crate::velsum::velsum_once_bound(
                mesh,
                (self.beta, &self.planes, &self.core),
                &circ,
                self.body_v.as_ref(),
                &flow,
            )
        };
        let forces = self.forces_from(mesh, point.xyz_ref, &flow, &circ, &vel);
        (flow, forces, circ)
    }

    /// The flow and GAMSUM's circulation at `point`.
    fn circulation_at(
        &self,
        point: &OperatingPoint,
        deldes: &[f64],
    ) -> (Flow, crate::gamsum::Circulation) {
        let flow = Flow {
            vinf: vinfab(point.alpha, point.beta).v,
            wrot: point.wrot,
        };
        let circ = gamsum(&self.g0, &self.gd, &self.gg, &point.delcon, deldes, &flow);
        (flow, circ)
    }

    /// The vortex forces about `r` of a state with the velocities `vel`.
    fn forces_from(
        &self,
        mesh: &Mesh,
        r: [f64; 3],
        flow: &Flow,
        circ: &crate::gamsum::Circulation,
        vel: &crate::velsum::Velocities,
    ) -> Vec<crate::sfforc::VortexForce> {
        let near = self.forces.near_field;
        let mut forces = vortex_forces_with(mesh, circ, vel, flow, r, near);
        if self.forces.trailing_legs {
            crate::sfforc::add_trailing_legs(mesh, &mut forces, circ, flow, r);
        }
        forces
    }

    /// [`Prepared::solve`] at each of `states` (a point and its design
    /// deflections) of a setup without velocity matrices
    /// ([`Prepared::for_one_state`]): each bit for bit as alone, but every
    /// pair of vortices is computed once for all of them (T3582). With
    /// `polar`, the strips' drag and section moments, each is
    /// [`Prepared::solve_with_polar_moments`]'s (T3414).
    ///
    /// # Panics
    /// As [`Prepared::solve`].
    pub(crate) fn solve_states(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        states: &[(&OperatingPoint, &[f64])],
        polar: Option<(&SharedPolarFn<'_>, &SharedPolarFn<'_>)>,
    ) -> Vec<Result<Solution, SolveError>> {
        let states: Vec<_> = states.iter().map(|&(p, d)| (self, p, d)).collect();
        Self::solve_states_of(file, mesh, &states, polar)
    }

    /// [`Prepared::solve_states`] of states that have a setup each, all with
    /// the same matrices ([`Prepared::about`], T3632).
    ///
    /// # Panics
    /// As [`Prepared::solve`], or if two setups have matrices of their own.
    pub(crate) fn solve_states_of(
        file: &AvlFile,
        mesh: &Mesh,
        states: &[(&Self, &OperatingPoint, &[f64])],
        polar: Option<(&SharedPolarFn<'_>, &SharedPolarFn<'_>)>,
    ) -> Vec<Result<Solution, SolveError>> {
        use rayon::prelude::*;
        let Some((first, ..)) = states.first() else {
            return Vec::new();
        };
        assert!(
            (states.iter()).all(|(s, ..)| std::sync::Arc::ptr_eq(&s.aic, &first.aic)),
            "setups with matrices of their own"
        );
        let checked: Vec<Result<(), SolveError>> = states
            .iter()
            .map(|(setup, point, deldes)| {
                setup.check_point(mesh, point, deldes)?;
                check_references(references(&file.header))
            })
            .collect();
        let good = states.iter().zip(&checked).filter(|(_, c)| c.is_ok());
        let at: Vec<_> = good
            .map(|((setup, point, deldes), _)| {
                (*setup, *point, setup.circulation_at(point, deldes))
            })
            .collect();
        let sets: Vec<_> = (at.iter())
            .map(|(setup, _, (flow, circ))| (circ, flow, setup.body_v.as_ref()))
            .collect();
        let options = (first.beta, &first.planes, &first.core);
        let velocities = match &sets[..] {
            [] => Vec::new(),
            _ => crate::velsum::velsum_once_bound_states(mesh, options, &sets),
        };
        let solved: Vec<_> = (at
            .into_iter()
            .zip(velocities)
            .collect::<Vec<_>>()
            .into_par_iter())
        .map(|((setup, point, (flow, circ)), vel)| {
            let forces = setup.forces_from(mesh, point.xyz_ref, &flow, &circ, &vel);
            let polar = polar.map(|(drag, moment)| {
                let (drag, moment): (&StripPolarFn<'_>, &StripPolarFn<'_>) = (drag, moment);
                (drag, Some(moment))
            });
            setup.solve_from(file, mesh, point, (flow, forces, circ), polar)
        })
        .collect();
        let mut solved = solved.into_iter();
        let each = checked.into_iter();
        each.map(|c| c.and_then(|()| solved.next().expect("one per good state")))
            .collect()
    }

    fn solve_with(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        deldes: &[f64],
        fast: bool,
        polar: Option<(&StripPolarFn<'_>, Option<&StripPolarFn<'_>>)>,
    ) -> Result<Solution, SolveError> {
        self.check_point(mesh, point, deldes)?;
        check_references(references(&file.header))?;
        let at = self.forces_at(mesh, point, deldes, fast);
        self.solve_from(file, mesh, point, at, polar)
    }

    /// The rest of [`Prepared::solve_with`], from [`Prepared::forces_at`]'s
    /// flow, forces and circulation.
    fn solve_from(
        &self,
        file: &AvlFile,
        mesh: &Mesh,
        point: &OperatingPoint,
        (flow, forces, circ): (
            Flow,
            Vec<crate::sfforc::VortexForce>,
            crate::gamsum::Circulation,
        ),
        polar: Option<(&StripPolarFn<'_>, Option<&StripPolarFn<'_>>)>,
    ) -> Result<Solution, SolveError> {
        let refs = references(&file.header);
        let r = point.xyz_ref;
        let alpha = point.alpha;
        let (beta, planes) = (self.beta, self.planes);
        let hinges = hinge_moments(mesh, &forces, refs);
        let dcp: Vec<f64> = forces.iter().map(|f| f.dcp).collect();
        let mut strips = strip_forces(mesh, &forces, r);
        let mut strip_d = strips_derivs(mesh, &forces, r, alpha);
        let strip_clv = (mesh.strips.iter().zip(&strips))
            .map(|(s, f)| crate::sfforc::polar_lift(s, f, flow.vinf))
            .collect();
        let lvisc = self.forces.viscous;
        let cdv = match polar {
            None => strips_viscous(mesh, &mut strips, &mut strip_d, &flow, r, alpha, lvisc)
                .map_err(SolveError::Polar)?,
            Some((polar, moment)) => crate::sfforc::strips_viscous_with(
                mesh,
                &mut strips,
                &mut strip_d,
                &flow,
                r,
                alpha,
                // Without profile drag the polars' moments stay.
                if lvisc { polar } else { &|_, _| None },
                (moment, beta),
            ),
        };
        let stab: Vec<StabilityForce> = strips
            .iter()
            .map(|s| stability_force(s.cf, alpha))
            .collect();

        let bodies: Vec<BodyForce> = self
            .lines
            .iter()
            .zip(body_strengths(&self.lines, &flow))
            .map(|(line, strength)| {
                let src: Vec<f64> = strength.iter().map(|x| x.source).collect();
                body_force(line, &src, beta, &flow, alpha, r, refs)
            })
            .collect();

        let surfaces = surfaces_loads(mesh, &strips, &stab, refs);
        let surface_cdv = surface_viscous_drag(mesh, &cdv, refs);
        let strip_cdv = cdv;
        let surface_derivs = surfaces_derivs(mesh, &strip_d, refs);
        let totals = aero_totals(
            mesh,
            &surfaces,
            &surface_derivs,
            &surface_cdv,
            &bodies,
            planes.iysym,
            point.cdref,
            flow.vinf,
        );

        let strip_circ = strip_circulations(mesh, &circ);
        let trace_v = (self.wake_pairs).velocities(&self.trace, &strip_circ, Slopes::Avl);
        let far_field = far_field(mesh, &self.trace, &strip_circ, &trace_v, planes.iysym, refs);

        Ok(Solution {
            flow,
            totals,
            bodies,
            far_field,
            hinges,
            strips,
            surfaces,
            surface_derivs,
            surface_cdv,
            strip_cdv,
            strip_clv,
            dwwake: trace_v.iter().map(|v| v.dwwake).collect(),
            dcp,
            warnings: self.warning.into_iter().collect(),
        })
    }
}

/// The states whose velocities this process has summed one by one so far, for
/// tests that pin how often a state is solved (T3620).
static VELOCITY_SUMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The number of states that this process has solved with a sum of their
/// velocities of their own: a trim's every step has one, states solved in one
/// batch have none.
#[must_use]
pub fn velocity_sums() -> usize {
    VELOCITY_SUMS.load(std::sync::atomic::Ordering::Relaxed)
}

pub use crate::sfforc::StripPolarFn;

/// A [`StripPolarFn`] that several states are solved with side by side.
pub(crate) type SharedPolarFn<'a> = dyn Fn(usize, f64) -> Option<(f64, f64)> + Sync + 'a;

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// T3387: a mesh's fingerprint follows every number of a vortex, to the
    /// last bit, and the names not at all.
    #[test]
    fn the_fingerprint_follows_every_number() {
        use volar_geom::mesh::VortexElement as V;
        let dir = volar_testdata::runs_dir();
        let text = std::fs::read_to_string(dir.join("supra.avl")).unwrap();
        let file = volar_io::avl::parse_avl(&text).unwrap();
        let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
        let own = mesh_fingerprint(&mesh);
        assert_eq!(own, mesh_fingerprint(&mesh.clone()));
        let next = |x: &mut f64| *x = f64::from_bits(x.to_bits() ^ 1);
        let numbers: [fn(&mut V) -> &mut f64; 30] = [
            |v| &mut v.left.x,
            |v| &mut v.left.y,
            |v| &mut v.left.z,
            |v| &mut v.right.y,
            |v| &mut v.center.z,
            |v| &mut v.control_point.x,
            |v| &mut v.source_point.y,
            |v| &mut v.dx,
            |v| &mut v.strip_chord,
            |v| &mut v.slope_vortex,
            |v| &mut v.slope_control,
            |v| &mut v.normal_control.x,
            |v| &mut v.normal_control.y,
            |v| &mut v.normal_control.z,
            |v| &mut v.normal_vortex.x,
            |v| &mut v.control_gain[0],
            |v| &mut v.control_gain[1],
            |v| &mut v.normal_control_d[0].x,
            |v| &mut v.normal_control_d[1].z,
            |v| &mut v.normal_vortex_d[0].y,
            |v| &mut v.normal_control_g[0].x,
            |v| &mut v.normal_vortex_g[0].z,
            |v| &mut v.aft_nodes[0].xy[0],
            |v| &mut v.aft_nodes[0].xy[1],
            |v| &mut v.aft_nodes[0].z_lower,
            |v| &mut v.aft_nodes[0].z_upper,
            |v| &mut v.aft_nodes[1].xy[0],
            |v| &mut v.aft_nodes[1].xy[1],
            |v| &mut v.aft_nodes[1].z_lower,
            |v| &mut v.aft_nodes[1].z_upper,
        ];
        let mut seen = vec![own];
        let mut other = |change: &dyn Fn(&mut Mesh)| {
            let mut m = mesh.clone();
            change(&mut m);
            let f = mesh_fingerprint(&m);
            assert!(!seen.contains(&f), "change {}", seen.len());
            seen.push(f);
        };
        for number in numbers {
            other(&|m| next(number(&mut m.vortices[7])));
        }
        other(&|m| m.vortices[7].component += 1);
        other(&|m| m.vortices[7].enforce_flow_tangency ^= true);
        other(&|m| m.vortices[7].sees_freestream ^= true);
        // The same numbers in other lists or places.
        other(&|m| m.vortices.swap(7, 8));
        other(&|m| {
            let last = m.vortices[7].normal_control_d.pop().unwrap();
            m.vortices[7].normal_vortex_d.insert(0, last);
        });
        other(&|m| next(&mut m.strips[3].chord));
        other(&|m| next(&mut m.body_nodes[2].radius));
        other(&|m| m.surfaces[0].reflected ^= true);
        other(&|m| next(&mut m.bodies[0].length));
        let mut named = mesh.clone();
        named.surfaces[0].name = "another".into();
        named.bodies[0].name = "another".into();
        assert_eq!(own, mesh_fingerprint(&named));
    }

    #[test]
    fn the_largest_residual_keeps_a_nan() {
        assert_eq!(largest_magnitude(&[]), 0.0);
        assert_eq!(largest_magnitude(&[-3.0, 2.0, -0.0]), 3.0);
        assert!(largest_magnitude(&[f64::NAN, 1.0]).is_nan());
        assert!(largest_magnitude(&[1.0, f64::NAN]).is_nan());
        assert!(largest_magnitude(&[5.0, f64::NAN, 9.0]).is_nan());
        assert_eq!(largest_magnitude(&[f64::NEG_INFINITY, 1.0]), f64::INFINITY);
    }

    fn axes(standard_axes: bool, stability_axis_rates: bool) -> AxisOptions {
        AxisOptions {
            standard_axes,
            stability_axis_rates,
        }
    }

    /// EXEC's residuals for the roll and yaw rate constraints.
    fn residuals(w1: f64, w3: f64, px: f64, rz: f64, alpha: f64, a: AxisOptions) -> (f64, f64) {
        let (ca, sa) = if a.stability_axis_rates {
            (alpha.pcos(), alpha.psin())
        } else {
            (1.0, 0.0)
        };
        let dir = a.dir();
        (
            (w1 * ca + w3 * sa) * dir - px,
            (w3 * ca - w1 * sa) * dir - rz,
        )
    }

    #[test]
    fn a_session_keeps_the_setup_until_the_mach_number_changes_or_a_reset() {
        let (a, b, c) = ([3.5, 0.0, 0.5], [3.0, 0.1, 0.5], [2.5, 0.0, 0.25]);
        let mut s = Session::new();
        assert_eq!(s.body_reference(), None);
        assert_eq!(s.enter(0.0, a), a);
        assert_eq!(s.enter(0.0, b), a);
        assert_eq!(s.body_reference(), Some(a));
        // The M menu's X, Y, Z: the next case builds the setup at its point,
        s.reset_body_setup();
        assert_eq!(s.body_reference(), None);
        assert_eq!(s.enter(0.0, b), b);
        // and it stays there for the cases after it.
        assert_eq!(s.enter(0.0, c), b);
        // A new Mach number rebuilds, and so does every case at a NaN one
        // (MACH.NE.AMACH is true for a NaN).
        assert_eq!(s.enter(0.5, c), c);
        assert_eq!(s.enter(f64::NAN, a), a);
        assert_eq!(s.enter(f64::NAN, b), b);
        assert_eq!(s.enter(0.5, c), c);
        // -0 equals 0, the smallest change does not.
        let mut s = Session::new();
        assert_eq!(s.enter(0.0, a), a);
        assert_eq!(s.enter(-0.0, b), a);
        assert_eq!(s.enter(0.0f64.next_up(), c), c);
        // A clone carries the setup on independently.
        let mut t = s.clone();
        t.reset_body_setup();
        assert_eq!(s.body_reference(), Some(c));
        assert_eq!(t, Session::new());
    }

    proptest! {
        /// A session entered case by case holds what body_setup_reference
        /// gives for the cases so far, at every step.
        #[test]
        fn a_session_follows_body_setup_reference(
            cases in prop::collection::vec((0u8..3, -50i32..50), 0..12)
        ) {
            let cases: Vec<(f64, [f64; 3])> = cases
                .iter()
                .map(|&(m, x)| (f64::from(m) * 0.25, [f64::from(x) * 0.1, 0.0, 0.5]))
                .collect();
            let mut s = Session::new();
            for (n, &(mach, at)) in cases.iter().enumerate() {
                let r = s.enter(mach, at);
                prop_assert_eq!(Some(r), body_setup_reference(cases[..=n].iter().copied()));
                prop_assert_eq!(s.body_reference(), Some(r));
            }
        }
    }

    #[test]
    fn the_body_setup_stays_at_the_first_case_until_the_mach_number_changes() {
        let (a, b, c) = ([3.5, 0.0, 0.5], [3.0, 0.1, 0.5], [2.5, 0.0, 0.25]);
        assert_eq!(body_setup_reference([]), None);
        assert_eq!(body_setup_reference([(0.0, a)]), Some(a));
        // Same Mach number: the first case's point stays.
        assert_eq!(body_setup_reference([(0.0, a), (0.0, b)]), Some(a));
        assert_eq!(
            body_setup_reference([(0.0, a), (0.0, b), (0.0, c)]),
            Some(a)
        );
        // A new Mach number rebuilds the setup at the point of that case,
        assert_eq!(body_setup_reference([(0.0, a), (0.3, b)]), Some(b));
        // which then stays in turn,
        assert_eq!(
            body_setup_reference([(0.0, a), (0.3, b), (0.3, c)]),
            Some(b)
        );
        // and going back to an earlier Mach number rebuilds it again.
        assert_eq!(
            body_setup_reference([(0.0, a), (0.3, b), (0.0, c)]),
            Some(c)
        );
        // AVL compares the numbers as they are: the smallest change counts,
        // and -0 equals 0.
        assert_eq!(
            body_setup_reference([(0.3, a), (0.3f64.next_up(), b)]),
            Some(b)
        );
        assert_eq!(body_setup_reference([(0.0, a), (-0.0, b)]), Some(a));
        // A case that keeps the point changes nothing.
        assert_eq!(
            body_setup_reference([(0.0, a), (0.0, a), (0.0, b)]),
            Some(a)
        );
    }

    #[test]
    fn defaults_are_avls() {
        let a = AxisOptions::default();
        assert!(a.standard_axes && a.stability_axis_rates);
        assert_eq!(a.dir().to_bits(), (-1.0f64).to_bits());
        assert_eq!(axes(false, true).dir().to_bits(), 1.0f64.to_bits());
    }

    #[test]
    fn zero_rates_stay_plus_zero() {
        for (s, r) in [(true, true), (true, false), (false, true), (false, false)] {
            let (w1, w3) = body_rates(0.0, 0.0, 0.3, axes(s, r));
            assert_eq!(w1.to_bits(), 0.0f64.to_bits(), "{s} {r}");
            assert_eq!(w3.to_bits(), 0.0f64.to_bits(), "{s} {r}");
        }
    }

    #[test]
    fn body_axis_rates_only_change_sign() {
        let (w1, w3) = body_rates(0.25, -0.5, 0.7, axes(true, false));
        assert_eq!(
            (w1.to_bits(), w3.to_bits()),
            ((-0.25f64).to_bits(), 0.5f64.to_bits())
        );
        let (w1, w3) = body_rates(0.25, -0.5, 0.7, axes(false, false));
        assert_eq!(
            (w1.to_bits(), w3.to_bits()),
            (0.25f64.to_bits(), (-0.5f64).to_bits())
        );
    }

    #[test]
    fn a_roll_rate_at_ninety_degrees_is_a_yaw_rate() {
        let half = std::f64::consts::FRAC_PI_2;
        let (w1, w3) = body_rates(1.0, 0.0, half, axes(false, true));
        assert!(w1.abs() < 1e-16 && (w3 - 1.0).abs() < 1e-16, "{w1} {w3}");
        let (w1, w3) = body_rates(1.0, 0.0, half, axes(true, true));
        assert!(w1.abs() < 1e-16 && (w3 + 1.0).abs() < 1e-16, "{w1} {w3}");
    }

    proptest! {
        /// The rates solve EXEC's residual equations, for all four axis
        /// settings.
        #[test]
        fn rates_zero_execs_residuals(
            px in -2.0f64..2.0,
            rz in -2.0f64..2.0,
            alpha in -1.5f64..1.5,
            s in any::<bool>(),
            r in any::<bool>(),
        ) {
            let a = axes(s, r);
            let (w1, w3) = body_rates(px, rz, alpha, a);
            let (r1, r3) = residuals(w1, w3, px, rz, alpha, a);
            prop_assert!(r1.abs() <= 1e-15 && r3.abs() <= 1e-15, "{r1:e} {r3:e}");
            // The turn keeps the size of the rate.
            let (n0, n1) = (px.phypot(rz), w1.phypot(w3));
            prop_assert!((n0 - n1).abs() <= 1e-15 * (1.0 + n0));
        }
    }
}
