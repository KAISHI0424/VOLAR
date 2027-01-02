//! Decambering's strip sensitivity matrix (T1034, improvement plan D1;
//! VOLAR's own, not in AVL): how each strip's lattice lift coefficient
//! moves when another strip's camber changes, for the strip-size Newton
//! system of the decambering method (Mukherjee and Gopalarathnam).
//!
//! A strip's *camber change* `delta_j` (radians) turns the control-point
//! normals of strip `j`'s vortices about the strip's spanwise axis, to
//! first order: `dn = delta_j (s_j x n)`, as a design variable's incidence
//! gain turns them (`normal_control_g`). Each strip gets six unit
//! right-hand sides (GUCALC's freestream and rotation units, the bodies'
//! velocities included), all solved once per geometry with the setup's
//! stored LU factors ([`StripCamber::new`]). At a flight state the unit
//! circulations combine with the state's velocity as GAMSUM combines them,
//! and the strip lift coefficient from circulation, `cl_i = 2 sum(Gamma) /
//! chord_i` over strip `i`'s vortices (unit speed), is linear in the
//! circulation, so the matrix `d cl_i / d delta_j` gives any camber
//! vector's lift change exactly ([`StripCamber::matrix`]).

use std::borrow::Cow;

use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_math::Portable as _;

use crate::aic::Aic;
use crate::linsolve::{Lu, LuError, solve_positive};
use crate::unit::UNITS;

/// The change of strip `j`'s control-point normals per radian of camber
/// change: `s_j x n` for each of its vortices (`s_j` the strip's spanwise
/// unit vector, `n` the vortex's control-point normal), in vortex order.
#[must_use]
pub fn camber_normal(mesh: &Mesh, j: usize) -> Vec<Vec3> {
    let s = mesh.strips[j].spanwise;
    mesh.strip_vortices(j)
        .map(|i| {
            let n = mesh.vortices[i].normal_control;
            Vec3::new(
                s.y * n.z - s.z * n.y,
                s.z * n.x - s.x * n.z,
                s.x * n.y - s.y * n.x,
            )
        })
        .collect()
}

/// Each strip's lift coefficient from the circulation `gam` (one per
/// vortex): `2 sum(gam) / chord` over the strip's vortices, at unit
/// speed, in strip order.
#[must_use]
pub fn strip_cl_gamma(mesh: &Mesh, gam: &[f64]) -> Vec<f64> {
    assert_eq!(gam.len(), mesh.vortices.len(), "one circulation per vortex");
    mesh.strips
        .iter()
        .enumerate()
        .map(|(j, s)| {
            let sum: f64 = mesh.strip_vortices(j).map(|i| gam[i]).sum();
            2.0 * sum / s.chord
        })
        .collect()
}

/// The moment of the strips' lift coefficients `cl` about `reference`
/// (T2722), in the geometry's axes (x aft, y right, z up): each strip's lift
/// `cl` times its area acts at its quarter chord along its normal in the
/// Trefftz plane (`ENSY`, `ENSZ`). It is referred to the freestream's
/// dynamic pressure and the area of all the strips, as the lift of
/// [`stall_sweep`] is, so it is a length: divided by the chord its `y`
/// is a pitching moment coefficient (nose up), and divided by the span its
/// `x` and `z`, the signs turned, are the rolling and yawing moments of
/// AVL's body axes. The tilt of the lift with the angle of attack, the
/// sideways part of a skewed freestream and all drag are left out.
///
/// # Panics
/// If `cl` does not hold one value per strip of `mesh`.
#[must_use]
pub fn strip_lift_moment(mesh: &Mesh, cl: &[f64], reference: [f64; 3]) -> Vec3 {
    assert_eq!(cl.len(), mesh.strips.len(), "one lift coefficient a strip");
    let mut sum = Vec3::ZERO;
    let mut total = 0.0;
    for (c, s) in cl.iter().zip(&mesh.strips) {
        let area = s.chord * s.width;
        total += area;
        let lift = c * area;
        let (fy, fz) = (lift * s.trefftz_normal_y, lift * s.trefftz_normal_z);
        let x = s.le.x + 0.25 * s.chord - reference[0];
        let (y, z) = (s.le.y - reference[1], s.le.z - reference[2]);
        sum.x += y * fz - z * fy;
        sum.y -= x * fz;
        sum.z += x * fy;
    }
    Vec3::new(sum.x / total, sum.y / total, sum.z / total)
}

/// Right-hand sides substituted at once by [`StripCamber::new`] (T1591).
const BLOCK: usize = 48;

/// Solve `aic x = b` for every `b` of `rhs` with the factors `lu`, all in
/// one blocked substitution (T1591).
fn solve_block(lu: &Lu, rhs: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, LuError> {
    let n = rhs.first().map_or(0, Vec::len);
    let mut x = faer::Mat::from_fn(n, rhs.len(), |i, c| rhs[c][i]);
    lu.solve_block_in_place(x.as_mut())?;
    Ok((0..rhs.len())
        .map(|c| (0..n).map(|i| x[(i, c)]).collect())
        .collect())
}

/// The unit circulations of every strip's camber change (T1034): for strip
/// `j` and unit `u` (freestream x, y, z, rotation x, y, z), each vortex's
/// circulation per radian of strip `j`'s camber.
#[derive(Debug, Clone, PartialEq)]
pub struct StripCamber {
    units: Vec<[Vec<f64>; UNITS]>,
}

/// The most strips times vortices of a lattice whose
/// [`StripCamber::matrix`] one thread works out (plane has 56 times 56,
/// b737 137 times 1505).
const MATRIX_ALONE: usize = 50_000;

impl StripCamber {
    /// Solve the six unit right-hand sides of every strip's camber change
    /// with the factors `lu` of `aic`, in blocks solved in parallel. The
    /// unit solutions' step of iterative refinement is left out (T1585): the
    /// solutions differ from refined ones by round-off only.
    /// `xyzref` and `bodies` (the bodies' velocities at the control
    /// points, six per vortex) as for the unit solutions.
    ///
    /// # Errors
    /// [`LuError`] when `lu` is not `aic`'s size.
    pub fn new(
        mesh: &Mesh,
        aic: &Aic,
        lu: &Lu,
        xyzref: [f64; 3],
        bodies: Option<&[Vec3]>,
    ) -> Result<Self, LuError> {
        use rayon::prelude::*;
        let rhs = Self::rhs(mesh, aic, xyzref, bodies);
        let solved: Vec<Vec<Vec<f64>>> = rhs
            .par_chunks(BLOCK)
            .map(|b| solve_block(lu, b))
            .collect::<Result<_, _>>()?;
        let mut it = solved.into_iter().flatten();
        let units = (0..mesh.strips.len())
            .map(|_| std::array::from_fn(|_| it.next().expect("six solutions per strip")))
            .collect();
        Ok(Self { units })
    }

    /// The six unit right-hand sides of every strip's camber change, strip
    /// by strip.
    fn rhs(mesh: &Mesh, aic: &Aic, xyzref: [f64; 3], bodies: Option<&[Vec3]>) -> Vec<Vec<f64>> {
        let n = mesh.vortices.len();
        (0..mesh.strips.len())
            .flat_map(|j| {
                let dn = camber_normal(mesh, j);
                let first = mesh.strips[j].first_vortex;
                (0..UNITS)
                    .map(move |u| {
                        let mut b = vec![0.0; n];
                        for (k, d) in dn.iter().enumerate() {
                            let i = first + k;
                            if !aic.lvnc[i] {
                                continue;
                            }
                            let v = crate::unit::unit_velocity(mesh, i, u, xyzref, bodies);
                            b[i] = -(d.x * v.x + d.y * v.y + d.z * v.z);
                        }
                        b
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Strip `j`'s unit circulations (`[u][i]`).
    #[must_use]
    pub fn unit_gamma(&self, j: usize) -> &[Vec<f64>; UNITS] {
        &self.units[j]
    }

    /// Each vortex's circulation per radian of strip `j`'s camber at the
    /// state with freestream `vinf` and rotation `wrot` (GAMSUM's sum over
    /// the units, left to right).
    #[must_use]
    pub fn gamma(&self, j: usize, vinf: Vec3, wrot: Vec3) -> Vec<f64> {
        let w = [vinf.x, vinf.y, vinf.z, wrot.x, wrot.y, wrot.z];
        let (first, rest) = self.units[j].split_first().expect("six units");
        let mut sum: Vec<f64> = first.iter().map(|g| g * w[0]).collect();
        // Unit by unit, so many vortices' sums go on at once, and none for a
        // unit the state has nothing of, as most have no sideslip or rates
        // (T3410).
        for (g, w) in rest.iter().zip(&w[1..]).filter(|(_, w)| **w != 0.0) {
            for (s, g) in sum.iter_mut().zip(g) {
                *s += g * w;
            }
        }
        sum
    }

    /// The sensitivity matrix at the state (`vinf`, `wrot`): entry
    /// `[i][j]` is `d cl_i / d delta_j` ([`strip_cl_gamma`] of
    /// [`StripCamber::gamma`]), strips by strips.
    #[must_use]
    pub fn matrix(&self, mesh: &Mesh, vinf: Vec3, wrot: Vec3) -> Vec<Vec<f64>> {
        use rayon::prelude::*;
        let strips = 0..self.units.len();
        let column = |j: usize| strip_cl_gamma(mesh, &self.gamma(j, vinf, wrot));
        // A small lattice's is done before another thread wakes (T3410).
        let cols: Vec<Vec<f64>> = if strips.len() * mesh.vortices.len() <= MATRIX_ALONE {
            strips.map(column).collect()
        } else {
            strips.into_par_iter().map(column).collect()
        };
        (0..cols.len())
            .map(|i| cols.iter().map(|c| c[i]).collect())
            .collect()
    }
}

/// The lift slope per radian, at Mach 0, that a very long unswept wing of strip
/// `j`'s chordwise vortices has (T3828): the lift of the strip's bound legs
/// and control points as a flat plate's in two dimensions. `2 pi` times the
/// strip's `CLAF` whatever the number of vortices and their spacing, but for a
/// percent or two with a few of them, a cosine spacing and a `CLAF` other than
/// 1. Only the places of the points along the chord count, not the camber.
///
/// `2 pi` for a strip without vortices, which has no lift.
#[must_use]
pub fn lattice_slope(mesh: &Mesh, j: usize) -> f64 {
    let strip = &mesh.strips[j];
    let points = &mesh.vortices[strip.first_vortex..strip.first_vortex + strip.n_vortices];
    let n = points.len();
    if n == 0 {
        return std::f64::consts::TAU;
    }
    // A plate at one radian in a stream of speed one: the vortices `gam` have
    // the downwash `sum(gam / (2 pi (x_control - x_vortex)))` of one.
    let rows: Vec<f64> = (points.iter())
        .flat_map(|c| points.iter().map(move |v| (c, v)))
        .map(|(c, v)| 1.0 / (std::f64::consts::TAU * (c.control_point.x - v.center.x)))
        .collect();
    // No places to tell the vortices by (a chord of zero): the thin plate's.
    let Ok(gam) = Lu::solve_once(&rows, &vec![1.0; n]) else {
        return std::f64::consts::TAU;
    };
    let sum: f64 = gam.iter().sum();
    2.0 * sum / strip.chord
}

/// A section's lift curve in its linear range (T1035): the slope per
/// radian and the zero-lift angle (radians), as the decambering residual
/// turns a lattice lift coefficient into an effective angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiftCurve {
    /// `dcl/dalpha`, per radian: the lattice's where the curve turns its lift
    /// into an angle ([`StripSection::on_lattice`]).
    pub slope: f64,
    /// The angle of zero lift, radians.
    pub zero_lift: f64,
}

/// Why a polar gives no lift curve or a strip no residual.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DecamberError {
    /// The polar's lift never changes sign between two rows (or has fewer
    /// than two rows): no zero-lift angle.
    NoZeroLift,
    /// The two rows around zero lift have the same lift (no slope).
    FlatLiftCurve,
    /// The lift crosses zero only while it falls with the angle.
    FallingLiftCurve,
    /// The lift rises past `alpha` (degrees) so steeply that the method's
    /// angles don't grow with the polar's ([`StripSection::new`], T3464).
    SteepLift {
        /// The row before the rise.
        alpha: f64,
    },
    /// The Newton iteration did not bring the largest residual below the
    /// tolerance within the iteration limit (T1036).
    NotConverged {
        /// Newton steps taken.
        iterations: usize,
        /// The largest residual left.
        residual: f64,
        /// With [`DecamberOptions::follow`], where the nearest solution found
        /// has a strip past its polar's end (T4018).
        past: Option<PastEnd>,
    },
    /// The Newton system's matrix is singular at `iteration` (from 1).
    SingularJacobian {
        /// The step that failed, from 1.
        iteration: usize,
    },
    /// Strip `strip`'s effective angle (degrees) lies outside its polar's
    /// alpha range.
    OutsidePolar {
        /// The strip, from 0.
        strip: usize,
        /// The effective angle, degrees.
        alpha: f64,
        /// The polar's first and last alpha, degrees.
        range: (f64, f64),
    },
    /// A flap table that cannot be used (T1040): the reason.
    BadFlapTable(FlapTableProblem),
    /// Strip `strip`'s flap deflection (degrees) lies outside its flap
    /// table's deflections (T1040).
    FlapOutside {
        /// The strip, from 0.
        strip: usize,
        /// The strip's deflection, degrees.
        deflection: f64,
        /// The table's first and last deflection, degrees.
        range: (f64, f64),
    },
    /// No deflection within [`TRIM_LIMIT`], or its flap table, holds the
    /// pitching moment at zero ([`stall_sweep_held`], T3448).
    MomentLeft {
        /// The least moment found.
        moment: f64,
        /// Its deflection, degrees.
        deflection: f64,
        /// The deflections looked at, from the control's flap table (T3452);
        /// `None` for those within the limit.
        table: Option<(f64, f64)>,
        /// Where the moment jumps over zero (T3527): the deflection, degrees,
        /// and the moment just below and just above it. `None` where it keeps
        /// its sign.
        jump: Option<(f64, [f64; 2])>,
    },
    /// The speed that the strips' polars are read at does not settle
    /// ([`stall_sweep_flown`], T4004): the last one tried and the one that its
    /// state flies at, over that of the sweep's own sections.
    SpeedLeft {
        /// The speed of the polars.
        read: f64,
        /// The speed of the state solved with them.
        flown: f64,
    },
    /// The strips have no sections at a speed ([`OwnSpeed::sections`], T4005),
    /// for a reason that only the one who reads them knows.
    NoSections,
}

/// A strip that a state's nearest solution has past the end of its polar
/// ([`DecamberError::NotConverged`]): its angle there is unknown, as the lift
/// that it goes with is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PastEnd {
    /// The strip, from 0.
    pub strip: usize,
    /// Whether it is past the polar's last angle, not before its first.
    pub above: bool,
    /// The polar's first and last alpha, degrees.
    pub range: (f64, f64),
}

/// `x`, outside `range`, for a message (T3470): to four decimals without the
/// zeros at their end, or to as many more as it takes to tell it from the end
/// that it is past.
fn outside(x: f64, (first, last): (f64, f64)) -> String {
    let words = (4..18).map(|digits| format!("{x:.digits$}"));
    let told = |s: &String| s.parse().is_ok_and(|y: f64| y < first || y > last);
    let text = words
        .into_iter()
        .find(told)
        .unwrap_or_else(|| x.to_string());
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => text,
    }
}

impl DecamberError {
    /// The message, which names its strip as [`strip_name`] does where `mesh`
    /// has it, not by its number alone (T4023).
    #[must_use]
    pub fn on_mesh(&self, mesh: &Mesh) -> String {
        self.with_strips(&|i| strip_name(mesh, i))
    }

    /// The message with the strip (from 0) as `name` gives it.
    #[must_use]
    pub fn with_strips(&self, name: &dyn Fn(usize) -> String) -> String {
        Words { error: self, name }.to_string()
    }
}

/// Strip `i`'s (from 0) name for a reader: its number, its surface and where
/// it is.
#[must_use]
pub fn strip_name(mesh: &Mesh, i: usize) -> String {
    let s = &mesh.strips[i];
    let surface = mesh.surfaces[s.surface].name.trim();
    format!("strip {} ({surface}, y {:.4})", i + 1, s.le.y)
}

impl std::fmt::Display for DecamberError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = &|i| format!("strip {}", i + 1);
        Words { error: self, name }.fmt(f)
    }
}

/// An error's message with what its strip is called.
struct Words<'a> {
    error: &'a DecamberError,
    name: &'a dyn Fn(usize) -> String,
}

impl std::fmt::Display for Words<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.name;
        match self.error {
            DecamberError::FallingLiftCurve => {
                write!(f, "the polar's lift falls where it crosses zero")
            }
            DecamberError::SteepLift { alpha } => write!(
                f,
                "the polar's lift rises too steeply past alpha {alpha} deg"
            ),
            DecamberError::NoZeroLift => {
                write!(f, "the polar's lift does not cross zero between two rows")
            }
            DecamberError::FlatLiftCurve => {
                write!(f, "the polar's lift curve is flat at zero lift")
            }
            DecamberError::NotConverged {
                iterations,
                residual,
                past,
            } => {
                write!(
                    f,
                    "decambering did not converge in {iterations} steps (largest residual \
                     {residual:.3e})"
                )?;
                let Some(PastEnd {
                    strip,
                    above,
                    range,
                }) = past
                else {
                    return Ok(());
                };
                write!(
                    f,
                    ": the nearest solution has {} {} its polar's range {} to {} deg",
                    name(*strip),
                    if *above { "above" } else { "below" },
                    range.0,
                    range.1
                )
            }
            DecamberError::SingularJacobian { iteration } => {
                write!(
                    f,
                    "decambering's Newton matrix is singular at step {iteration}"
                )
            }
            DecamberError::OutsidePolar {
                strip,
                alpha,
                range,
            } => write!(
                f,
                "{}: effective alpha {} deg is outside its polar's range {} to {} deg",
                name(*strip),
                outside(*alpha, *range),
                range.0,
                range.1
            ),
            DecamberError::BadFlapTable(p) => p.fmt(f),
            DecamberError::FlapOutside {
                strip,
                deflection,
                range,
            } => write!(
                f,
                "{}: flap deflection {} deg is outside its flap table's {} to {} deg",
                name(*strip),
                outside(*deflection, *range),
                range.0,
                range.1
            ),
            DecamberError::MomentLeft {
                moment,
                deflection,
                table,
                jump,
            } => {
                match table {
                    None => write!(f, "no deflection up to {TRIM_LIMIT} deg"),
                    Some((from, to)) => {
                        write!(f, "no deflection of its flap table, {from} to {to} deg,")
                    }
                }?;
                write!(f, " holds the pitching moment at zero: Cm ")?;
                match jump {
                    None => write!(f, "{moment:.4} is left at {deflection:.2} deg"),
                    Some((at, [below, above])) => {
                        write!(f, "jumps from {below:.4} to {above:.4} at {at:.2} deg")
                    }
                }
            }
            DecamberError::SpeedLeft { read, flown } => write!(
                f,
                "the speed does not settle: with the polars read at {read:.4} times the run \
                 case's it is {flown:.4} times that"
            ),
            DecamberError::NoSections => f.write_str("the strips have no polars at its speed"),
        }
    }
}

impl std::error::Error for DecamberError {}

pub use volar_io::polar_side::FlapTableProblem;

impl LiftCurve {
    /// The lift curve of a polar set (alpha in degrees, as polar files
    /// hold it): the slope of a pair of neighbouring rows whose lift rises
    /// through zero (or touches it), per radian, and the angle where the
    /// straight line between them gives zero lift. A polar far past stall
    /// has more than one such pair, as the lift is zero again near 90 and
    /// 180 degrees: the one nearest to 0 degrees is taken (T3458).
    ///
    /// # Errors
    /// [`DecamberError::NoZeroLift`] when the lift never reaches zero
    /// between two rows. Where it does without a rise:
    /// [`DecamberError::FlatLiftCurve`] when the first such pair's lifts are
    /// equal, else [`DecamberError::FallingLiftCurve`].
    pub fn from_set(set: &volar_io::polar::PolarSet) -> Result<Self, DecamberError> {
        let mut nearest: Option<Self> = None;
        let mut other = None;
        for (cl, alpha) in set.cl.windows(2).zip(set.alpha.windows(2)) {
            let (c0, c1) = (cl[0], cl[1]);
            if c0 * c1 > 0.0 {
                continue;
            }
            if c1 <= c0 {
                other.get_or_insert(if c1 < c0 {
                    DecamberError::FallingLiftCurve
                } else {
                    DecamberError::FlatLiftCurve
                });
                continue;
            }
            let (a0, a1) = (alpha[0].to_radians(), alpha[1].to_radians());
            let slope = (c1 - c0) / (a1 - a0);
            let zero_lift = a0 - c0 / slope;
            // A row at zero lift ends one pair and starts the next, which
            // has the same angle but for its rounding: the first stays.
            let same = |n: &Self| c0 == 0.0 && (n.zero_lift - a0).abs() < 1e-9;
            if nearest.is_none_or(|n| !same(&n) && zero_lift.abs() < n.zero_lift.abs()) {
                nearest = Some(Self { slope, zero_lift });
            }
        }
        nearest.ok_or_else(|| other.unwrap_or(DecamberError::NoZeroLift))
    }

    /// The effective angle (radians) of a strip whose lattice lift
    /// coefficient is `cl_lattice` with decambering `delta` (radians):
    /// `cl_lattice / slope + zero_lift - delta` (Mukherjee and
    /// Gopalarathnam: the angle the section sees once the decambering is
    /// taken off the lattice's camber). It is the flow's own for small angles
    /// only; [`StripSection::sees`] has that (T3464).
    #[must_use]
    pub fn effective_alpha(&self, cl_lattice: f64, delta: f64) -> f64 {
        cl_lattice / self.slope + self.zero_lift - delta
    }
}

/// How far (degrees) from its zero-lift angle a section's polar is used: the
/// method's angle grows as the tangent and has no end at 90 degrees (T3464).
pub const ANGLE_LIMIT: f64 = 86.0;
/// Past this angle (degrees) from zero lift, where the method's angle runs off
/// ever faster, a polar's rows stand a degree apart or less.
const FINE_PAST: f64 = 60.0;

/// One strip's decambering data (T1035): its lift curve and its polar.
///
/// The method's angle ([`LiftCurve::effective_alpha`]) is not the flow's at
/// the section (T3463). The lattice's lift is `a0 (sin e + delta cos e)` with
/// the flow's angle `e` from zero lift, not `a0 (e + delta)`, so that a section
/// that meets the flow at `e` has the method's angle
/// `tan e + cl / a0 (1 - 1 / cos e)`. The polar's rows are turned to that
/// angle once, in `turned`, which the equations are solved on, and
/// [`Self::sees`] turns a solution's back (T3464).
#[derive(Debug, Clone, PartialEq)]
pub struct StripSection {
    /// The linear range's lift curve.
    pub curve: LiftCurve,
    /// The section's polar (alpha in degrees), to [`ANGLE_LIMIT`] from its
    /// zero-lift angle; past 60 degrees from there it has a row at least every
    /// degree, on the straight lines between its own.
    pub polar: volar_io::polar::PolarSet,
    /// The same rows at the method's angles (degrees).
    turned: volar_io::polar::PolarSet,
}

impl StripSection {
    /// A strip section with the polar's own lift curve
    /// ([`LiftCurve::from_set`]), for a lattice as steep as that. On any other
    /// the strip's lift isn't quite the polar's: [`Self::on_lattice`].
    ///
    /// # Errors
    /// As [`LiftCurve::from_set`], and [`DecamberError::SteepLift`] for a jump
    /// of the lift that leaves no order to the method's angles.
    pub fn new(polar: volar_io::polar::PolarSet) -> Result<Self, DecamberError> {
        let curve = LiftCurve::from_set(&polar)?;
        Self::with_curve(polar, curve)
    }

    /// A strip section of a lattice whose lift slope is `slope` per radian at
    /// Mach 0 (T3828; [`lattice_slope`]). The angle that the section sees comes
    /// from the lattice's lift, so it takes the lattice's slope; only the angle
    /// of zero lift is the polar's.
    ///
    /// The slope is the lattice's at the polar's own Mach number, by the
    /// Prandtl-Glauert rule. A polar that was measured at another one than the
    /// strip flies at then takes nothing off the lift that the lattice has for
    /// the difference. At Mach 1 and above, where there is no such slope, it is
    /// the polar's own.
    ///
    /// # Errors
    /// As [`Self::new`].
    pub fn on_lattice(polar: volar_io::polar::PolarSet, slope: f64) -> Result<Self, DecamberError> {
        let own = LiftCurve::from_set(&polar)?;
        let slope = crate::prandtl_glauert(polar.mach).map_or(own.slope, |beta| slope / beta);
        Self::with_curve(polar, LiftCurve { slope, ..own })
    }

    /// As [`Self::new`], with `curve` instead of the polar's own.
    ///
    /// # Errors
    /// [`DecamberError::SteepLift`], as [`Self::new`].
    pub fn with_curve(
        polar: volar_io::polar::PolarSet,
        curve: LiftCurve,
    ) -> Result<Self, DecamberError> {
        let zero = curve.zero_lift.to_degrees();
        let polar = finer(within(polar, zero - ANGLE_LIMIT, zero + ANGLE_LIMIT), zero);
        let mut turned = polar.clone();
        for (alpha, cl) in turned.alpha.iter_mut().zip(&polar.cl) {
            let e = alpha.to_radians() - curve.zero_lift;
            let method = e.ptan() + cl / curve.slope * (1.0 - 1.0 / e.pcos());
            *alpha = (curve.zero_lift + method).to_degrees();
        }
        if let Some(k) = turned.alpha.windows(2).position(|w| w[1] <= w[0]) {
            let alpha = polar.alpha[k];
            return Err(DecamberError::SteepLift { alpha });
        }
        Ok(Self {
            curve,
            polar,
            turned,
        })
    }

    /// The polar at the method's angles (degrees), row by row that of
    /// [`Self::polar`].
    #[must_use]
    pub fn turned(&self) -> &volar_io::polar::PolarSet {
        &self.turned
    }

    /// The angle (radians) at which the section meets the flow, on a strip
    /// whose lattice lift coefficient is `cl_lattice` with decambering `delta`
    /// (radians). Between two rows of the polar it goes with the method's
    /// angle, so that the polar read there has the turned one's lift.
    #[must_use]
    pub fn sees(&self, cl_lattice: f64, delta: f64) -> f64 {
        self.flow_angle(self.curve.effective_alpha(cl_lattice, delta))
    }

    /// The flow's angle of the method's angle `method` (radians both).
    fn flow_angle(&self, method: f64) -> f64 {
        let (of, to) = (&self.turned.alpha, &self.polar.alpha);
        let at = method.to_degrees();
        let last = of.len() - 1;
        if (of[0]..=of[last]).contains(&at) {
            let k = of.partition_point(|a| *a < at);
            if of[k] == at {
                return to[k].to_radians();
            }
            let t = (at - of[k - 1]) / (of[k] - of[k - 1]);
            return (to[k - 1] + t * (to[k] - to[k - 1])).to_radians();
        }
        // Past the polar with the lift of its end: `sin e - c cos e = k`.
        let k = self.polar.cl[if at > of[last] { last } else { 0 }] / self.curve.slope;
        let c = method - self.curve.zero_lift - k;
        let sine = (k / (1.0 + c * c).sqrt()).clamp(-1.0, 1.0);
        let e = c.patan() + std::f64::consts::FRAC_PI_2 - sine.pacos();
        self.curve.zero_lift + e
    }
}

/// `set` from `low` to `high` degrees: rows past them give way to one at the
/// limit, on the line between its neighbours.
fn within(mut set: volar_io::polar::PolarSet, low: f64, high: f64) -> volar_io::polar::PolarSet {
    let (first, last) = (set.alpha[0], set.alpha[set.alpha.len() - 1]);
    if first >= low && last <= high {
        return set;
    }
    let ends = [(first < low).then_some(low), (last > high).then_some(high)];
    let [start, end] = ends.map(|at| at.and_then(|a| Some((a, set.at_alpha(a).ok()?))));
    let kept = |a: f64| start.is_none_or(|(at, _)| a > at) && end.is_none_or(|(at, _)| a < at);
    let keep: Vec<bool> = set.alpha.iter().map(|&a| kept(a)).collect();
    let cut = |rows: &mut Vec<f64>, value: &dyn Fn((f64, volar_io::polar::PolarPoint)) -> f64| {
        let inner = rows.iter().zip(&keep).filter(|(_, keep)| **keep);
        let inner: Vec<f64> = inner.map(|(v, _)| *v).collect();
        *rows = (start.map(value).into_iter().chain(inner))
            .chain(end.map(value))
            .collect();
    };
    cut(&mut set.alpha, &|(a, _)| a);
    cut(&mut set.cl, &|(_, p)| p.cl);
    cut(&mut set.cd, &|(_, p)| p.cd);
    cut(&mut set.cm, &|(_, p)| p.cm);
    set
}

/// `set` with rows between those that reach past [`FINE_PAST`] degrees from
/// `zero`, a degree apart at most.
fn finer(set: volar_io::polar::PolarSet, zero: f64) -> volar_io::polar::PolarSet {
    let far = |a: f64| (a - zero).abs() > FINE_PAST;
    let mut alpha = vec![set.alpha[0]];
    for ends in set.alpha.windows(2) {
        let (a, b) = (ends[0], ends[1]);
        if far(a) || far(b) {
            let parts = (b - a).ceil();
            let between = (1..parts as usize).map(|k| a + (b - a) * k as f64 / parts);
            alpha.extend(between);
        }
        alpha.push(b);
    }
    if alpha.len() == set.alpha.len() {
        return set;
    }
    let rows: Vec<_> = alpha.iter().filter_map(|&a| set.at_alpha(a).ok()).collect();
    volar_io::polar::PolarSet {
        cl: rows.iter().map(|p| p.cl).collect(),
        cd: rows.iter().map(|p| p.cd).collect(),
        cm: rows.iter().map(|p| p.cm).collect(),
        alpha,
        ..set
    }
}

/// The decambering residual of every strip (T1035, plan D2): lattice lift
/// coefficient minus the polar's lift at the strip's effective angle,
/// `cl_lattice[i] - cl_polar(effective_alpha(cl_lattice[i], delta[i]))`.
/// A strip without a section (`None`) is not decambered: its residual is
/// zero.
///
/// # Errors
/// [`DecamberError::OutsidePolar`] for the first strip whose effective
/// angle lies outside its polar.
///
/// # Panics
/// If the three slices differ in length.
pub fn residuals(
    cl_lattice: &[f64],
    delta: &[f64],
    sections: &[Option<StripSection>],
) -> Result<Vec<f64>, DecamberError> {
    assert_eq!(cl_lattice.len(), delta.len(), "one delta per strip");
    assert_eq!(cl_lattice.len(), sections.len(), "one section per strip");
    cl_lattice
        .iter()
        .zip(delta)
        .zip(sections)
        .enumerate()
        .map(|(strip, ((&cl, &d), s))| {
            let Some(s) = s else { return Ok(0.0) };
            let alpha = s.curve.effective_alpha(cl, d).to_degrees();
            let rows = &s.polar.alpha;
            let p = s
                .turned
                .at_alpha(alpha)
                .map_err(|_| DecamberError::OutsidePolar {
                    strip,
                    alpha: s.sees(cl, d).to_degrees(),
                    range: (rows[0], rows[rows.len() - 1]),
                })?;
            Ok(cl - p.cl)
        })
        .collect()
}

/// The lift slope (per radian) of a polar set at `alpha` (degrees): the
/// slope of the rows' interval holding it (the interval above a row's own
/// alpha, the last interval at the last row).
fn polar_slope(set: &volar_io::polar::PolarSet, alpha: f64) -> f64 {
    let n = set.alpha.len();
    if n < 2 {
        return 0.0;
    }
    let i = set.alpha.partition_point(|&a| a <= alpha).clamp(1, n - 1);
    (set.cl[i] - set.cl[i - 1]) / (set.alpha[i] - set.alpha[i - 1]).to_radians()
}

/// A Newton trial point: decambering, lattice lift, residuals and the
/// largest residual.
type Trial = (Vec<f64>, Vec<f64>, Vec<f64>, f64);

/// Past stall [`stall_sweep_held`] solves a deflection this close (degrees) to
/// the one tried just before from that one's solution (T3499), if no strip's
/// decambering changes by more than [`BESIDE`] (radians): it is the solution
/// that the paths from the last state find. 96 sweeps of test.avl take 38 %
/// less time so, and all their 1725 solved states stay; with 0.3 degrees two
/// were another solution.
const BESIDE_DEGREES: f64 = 0.1;
const BESIDE: f64 = 2e-3;

/// Settings of [`decamber`] (T1036).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecamberOptions {
    /// Converged once the largest residual is at most this.
    pub tolerance: f64,
    /// The most Newton steps.
    pub max_iterations: usize,
    /// The largest change of any strip's decambering in one step,
    /// radians (a longer Newton step is scaled down to it).
    pub max_step: f64,
    /// Where Newton's steps stop short of a solution, look for one along
    /// paths through the polars' rows, from zero lift and from full stall,
    /// and take the one nearest the start (T1587, T1590). States that
    /// Newton's steps solve stay the same. `false`, the default, gives
    /// Newton's error.
    pub follow: bool,
}

impl Default for DecamberOptions {
    fn default() -> Self {
        Self {
            tolerance: 1e-10,
            // Past stall the steps stay short (about a degree) and many:
            // with 0.1 rad and 50 steps the rectangular wing of T1036's
            // test stops 2 degrees past CLmax.
            max_iterations: 200,
            max_step: 0.02,
            follow: false,
        }
    }
}

/// [`decamber`]'s result: each strip's decambering (radians, zero for a
/// strip without a section), its lattice lift coefficient with it, the
/// Newton steps taken and the largest residual left.
#[derive(Debug, Clone, PartialEq)]
pub struct Decambered {
    /// `delta`, per strip.
    pub delta: Vec<f64>,
    /// `cl0 + S delta`, per strip.
    pub cl: Vec<f64>,
    /// Newton steps taken (0 when the start already converged).
    pub iterations: usize,
    /// The largest residual left.
    pub residual: f64,
}

/// Decambering's damped Newton iteration at one flight state (T1036, plan
/// D3): the strips' decambering `delta` (radians) that brings every
/// sectioned strip's [`residuals`] to zero, with the lattice lift
/// `cl0 + S delta` (`cl0` the strips' lift without decambering, `S` the
/// [`StripCamber::matrix`] at the same state), from `start`. Strips
/// without a section keep zero decambering and are left out of the
/// system. The Jacobian is `S - diag(cl_p') (S diag(1/slope) - I)` with
/// `cl_p'` each polar's slope at the strip's effective angle; a step is
/// scaled down to `max_step` and then halved (up to 30 times) until the
/// largest residual drops (or the effective angles stay inside the
/// polars). Where that stops short, at a sharp peak, inside a stall jump or
/// far past stall, [`DecamberOptions::follow`] finds the solution nearest
/// `start` on paths that pass the polars' rows one by one, or by way of
/// states with a little more or less lift; `iterations` then counts Newton's
/// steps and those paths' pieces.
///
/// # Errors
/// [`DecamberError::NotConverged`] after `max_iterations` steps, or sooner
/// once they get nowhere (T3046), when no solution is found from `start`, and [`residuals`]' error for an
/// effective angle outside a polar at the start.
///
/// # Panics
/// If the lengths of `cl0`, `s`, `sections` and `start` differ.
pub fn decamber(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    start: &[f64],
    opts: DecamberOptions,
) -> Result<Decambered, DecamberError> {
    newton_or_nearest(cl0, s, sections, start, opts).map(|(found, _)| found)
}

/// [`decamber`], and whether the solution is off the paths of
/// [`DecamberOptions::follow`].
fn newton_or_nearest(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    start: &[f64],
    opts: DecamberOptions,
) -> Result<(Decambered, bool), DecamberError> {
    match newton(cl0, s, sections, start, opts) {
        Err(e @ DecamberError::NotConverged { .. }) if opts.follow => {
            let path = crate::decamber_path::nearest(cl0, s, sections, start);
            let found = beyond_newton(cl0, s, sections, start, opts, &path, e)?;
            Ok((found, true))
        }
        found => found.map(|d| (d, false)),
    }
}

/// [`decamber`] to `tight` or, where that has no solution, to the looser
/// `opts.tolerance`: `decamber` with the first, then with the second, each to
/// the last bit, but the paths of [`DecamberOptions::follow`], which are the
/// same for both, are followed once.
pub(crate) fn decamber_tightly(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    start: &[f64],
    tight: f64,
    opts: DecamberOptions,
) -> Result<Decambered, DecamberError> {
    let mut path = None;
    let mut last = None;
    for tolerance in [tight.min(opts.tolerance), opts.tolerance] {
        let opts = DecamberOptions { tolerance, ..opts };
        let error = match newton(cl0, s, sections, start, opts) {
            Err(e @ DecamberError::NotConverged { .. }) => e,
            found => return found,
        };
        if !opts.follow {
            last = Some(error);
            continue;
        }
        let path =
            path.get_or_insert_with(|| crate::decamber_path::nearest(cl0, s, sections, start));
        match beyond_newton(cl0, s, sections, start, opts, path, error) {
            Err(e) => last = Some(e),
            found => return found,
        }
    }
    Err(last.expect("two tolerances"))
}

/// [`decamber`] where Newton's steps stopped with `error` and `path` is what
/// [`crate::decamber_path::nearest`] found from `start`.
fn beyond_newton(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    start: &[f64],
    opts: DecamberOptions,
    path: &Result<(Vec<f64>, usize), Option<crate::decamber_path::Past>>,
    error: DecamberError,
) -> Result<Decambered, DecamberError> {
    let DecamberError::NotConverged {
        iterations,
        residual,
        ..
    } = error
    else {
        return Err(error);
    };
    let far = |d: &Decambered| crate::decamber_path::apart(&d.delta, start, cl0);
    let on_path = path.as_ref().ok();
    let mut found = on_path.and_then(|path| end_of(cl0, s, sections, path, opts));
    if (found.as_ref()).is_none_or(|d| !far(d).within(FAR, sections))
        && let Some(beside) = around(cl0, s, sections, start, opts)
        && found.as_ref().is_none_or(|d| far(&beside) < far(d))
    {
        found = Some(beside);
    }
    let mut found = found.ok_or_else(|| DecamberError::NotConverged {
        iterations,
        residual,
        past: (path.as_ref().err().copied().flatten()).and_then(|p| {
            let rows = &sections[p.strip].as_ref()?.polar.alpha;
            Some(PastEnd {
                strip: p.strip,
                above: p.above,
                range: (rows[0], rows[rows.len() - 1]),
            })
        }),
    })?;
    found.iterations += iterations;
    Ok(found)
}

/// The solution nearest the decambering `from` on the paths from it
/// ([`crate::decamber_path::nearest`]), with their pieces among its
/// iterations.
fn on_path(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    from: &[f64],
    opts: DecamberOptions,
) -> Option<Decambered> {
    let path = crate::decamber_path::nearest(cl0, s, sections, from).ok()?;
    end_of(cl0, s, sections, &path, opts)
}

/// The solution that a path's `delta`, after its `pieces`, is but for
/// round-off.
fn end_of(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    (delta, pieces): &(Vec<f64>, usize),
    opts: DecamberOptions,
) -> Option<Decambered> {
    let mut found = newton(cl0, s, sections, delta, opts).ok()?;
    found.iterations += pieces;
    Some(found)
}

/// A solution on the paths this far from the start (radians, the mean over
/// the strips) is compared with those that the states beside lead to
/// ([`around`]): most strips jumped.
const FAR: f64 = 0.05;

/// How much [`around`] scales the lattice's lift: about 0.3 to 2 degrees at
/// 16 degrees.
const AROUND: [f64; 4] = [0.02, 0.04, 0.08, 0.12];

/// The solution nearest `start` ([`crate::decamber_path::apart`]) that
/// Newton's steps reach by way of a state beside this one (T2729): the
/// lattice's lift scaled up or down a few percent, as an angle of attack a
/// little higher or lower does, solved from `start`, and from there back in
/// quarters of the way; and from each of those states' solutions along the
/// polars' rows ([`on_path`], T2735). Between two neighbouring strips' stalls
/// the state itself can have no solution that Newton's steps or a path from
/// `start` reach, with one that the states around it lead to. `None` where
/// they do not either.
fn around(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    start: &[f64],
    opts: DecamberOptions,
) -> Option<Decambered> {
    use rayon::prelude::*;
    let by_way_of = |part: f64| -> Vec<Decambered> {
        let mut found = Vec::new();
        let mut steps = 0;
        let mut from = start.to_vec();
        let mut last = None;
        for left in [1.0, 0.75, 0.5, 0.25, 0.0] {
            let scaled: Vec<f64> = cl0.iter().map(|c| c * (1.0 + part * left)).collect();
            last = newton(&scaled, s, sections, &from, opts).ok();
            if let Some(d) = &last {
                steps += d.iterations;
                from.clone_from(&d.delta);
                if left > 0.0
                    && let Some(mut d) = on_path(cl0, s, sections, &from, opts)
                {
                    d.iterations += steps;
                    found.push(d);
                }
            } else if steps == 0 {
                break; // No state beside this one to come back from.
            }
        }
        // The last one is this state's own.
        if let Some(mut d) = last {
            d.iterations = steps;
            found.push(d);
        }
        found
    };
    // Each way side by side (T3044); of solutions as near, the first counts.
    let parts: Vec<f64> = AROUND.into_iter().flat_map(|p| [p, -p]).collect();
    let found: Vec<Vec<Decambered>> = parts.into_par_iter().map(by_way_of).collect();
    let mut best: Option<(crate::decamber_path::Apart, Decambered)> = None;
    for d in found.into_iter().flatten() {
        let far = crate::decamber_path::apart(&d.delta, start, cl0);
        if best.as_ref().is_none_or(|(least, _)| far < *least) {
            best = Some((far, d));
        }
    }
    best.map(|(_, d)| d)
}

/// [`newton`] gives up where the residuals' sum of squares has fallen by less
/// than the share [`STUCK_FALL`] in this many steps (T3046): it creeps towards
/// a corner of the polars' rows that is no solution. In about 8000 solves of
/// the decambering tests and sweeps the least fall of one that got to its
/// solution was 0.33%, and the next 5.8%.
const STUCK_STEPS: usize = 25;
const STUCK_FALL: f64 = 1e-3;

/// [`decamber`]'s Newton iteration.
fn newton(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    start: &[f64],
    opts: DecamberOptions,
) -> Result<Decambered, DecamberError> {
    let n = cl0.len();
    assert!(
        s.len() == n && sections.len() == n && start.len() == n,
        "one row per strip"
    );
    let active: Vec<usize> = (0..n).filter(|&i| sections[i].is_some()).collect();
    // `S` by column, so every strip's sum goes on at once (T2721).
    let columns: Vec<Vec<f64>> = active
        .iter()
        .map(|&j| s.iter().map(|row| row[j]).collect())
        .collect();
    let lift = |delta: &[f64]| -> Vec<f64> {
        let mut cl = cl0.to_vec();
        for (column, &j) in columns.iter().zip(&active) {
            for (c, s) in cl.iter_mut().zip(column) {
                *c += s * delta[j];
            }
        }
        cl
    };
    let largest = |r: &[f64]| r.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    let squares = |r: &[f64]| r.iter().map(|x| x * x).sum::<f64>();
    let mut delta: Vec<f64> = (0..n)
        .map(|i| if sections[i].is_some() { start[i] } else { 0.0 })
        .collect();
    let mut cl = lift(&delta);
    let mut r = residuals(&cl, &delta, sections)?;
    let mut norm = largest(&r);
    let m = active.len();
    let mut history = Vec::new();
    for iteration in 1..=opts.max_iterations {
        if norm <= opts.tolerance {
            return Ok(Decambered {
                delta,
                cl,
                iterations: iteration - 1,
                residual: norm,
            });
        }
        history.push(squares(&r));
        if let Some(before) = iteration.checked_sub(STUCK_STEPS + 1)
            && history[iteration - 1] > (1.0 - STUCK_FALL) * history[before]
        {
            return Err(DecamberError::NotConverged {
                iterations: iteration - 1,
                residual: norm,
                past: None,
            });
        }
        // J[a][b] = dR_i/d delta_j for active strips i = active[a], j = active[b].
        let mut jac = vec![0.0; m * m];
        for (a, &i) in active.iter().enumerate() {
            let sec = sections[i].as_ref().expect("active strips have a section");
            let alpha = sec.curve.effective_alpha(cl[i], delta[i]).to_degrees();
            let dp = polar_slope(&sec.turned, alpha);
            let row = &mut jac[a * m..(a + 1) * m];
            for (x, &j) in row.iter_mut().zip(&active) {
                *x = s[i][j];
            }
            let own = row[a] - dp * (row[a] / sec.curve.slope - 1.0);
            for x in row.iter_mut() {
                *x -= dp * (*x / sec.curve.slope);
            }
            row[a] = own;
        }
        // Newton's step first (scaled to `max_step`, then halved while it
        // does not lower the residuals' sum of squares); when halving
        // fails, Levenberg-Marquardt steps (J'J + mu diag(J'J)) step =
        // -J'R with growing mu, which turn towards steepest descent.
        let rr: Vec<f64> = active.iter().map(|&i| r[i]).collect();
        let try_step = |step: &[f64]| -> Option<Trial> {
            let mut trial = delta.clone();
            for (a, &j) in active.iter().enumerate() {
                trial[j] += step[a];
            }
            let tcl = lift(&trial);
            let tr = residuals(&tcl, &trial, sections).ok()?;
            (squares(&tr) < squares(&r)).then(|| {
                let tn = largest(&tr);
                (trial, tcl, tr, tn)
            })
        };
        let clip = |mut step: Vec<f64>| {
            let big = largest(&step);
            if big > opts.max_step {
                for x in &mut step {
                    *x *= opts.max_step / big;
                }
            }
            step
        };
        let mut accepted = None;
        let back: Vec<f64> = rr.iter().map(|x| -x).collect();
        if let Ok(newton) = Lu::solve_once(&jac, &back) {
            let mut step = clip(newton);
            for _ in 0..=8 {
                if let Some(a) = try_step(&step) {
                    accepted = Some(a);
                    break;
                }
                for x in &mut step {
                    *x *= 0.5;
                }
            }
        }
        if accepted.is_none() {
            let j = faer::MatRef::from_row_major_slice(&jac, m, m);
            let jtj = j.transpose() * j;
            let mut down = vec![0.0; m];
            for (row, r) in jac.chunks(m).zip(&rr) {
                for (sum, x) in down.iter_mut().zip(row) {
                    *sum -= x * r;
                }
            }
            let mut mu = 1e-4;
            for _ in 0..=40 {
                let mut a = jtj.clone();
                for d in 0..m {
                    a[(d, d)] += mu * jtj[(d, d)].max(1e-12);
                }
                // Positive definite: Cholesky's factors take a quarter of the
                // time of LU's (T3041).
                if let Some(step) = solve_positive(a.as_ref(), &down)
                    && let Some(a) = try_step(&clip(step))
                {
                    accepted = Some(a);
                    break;
                }
                mu *= 4.0;
            }
        }
        let Some((d, c, rr, nn)) = accepted else {
            return Err(DecamberError::NotConverged {
                iterations: iteration,
                residual: norm,
                past: None,
            });
        };
        delta = d;
        cl = c;
        r = rr;
        norm = nn;
    }
    if norm <= opts.tolerance {
        return Ok(Decambered {
            delta,
            cl,
            iterations: opts.max_iterations,
            residual: norm,
        });
    }
    Err(DecamberError::NotConverged {
        iterations: opts.max_iterations,
        residual: norm,
        past: None,
    })
}

/// A section has stalled once its lift is this much of the largest so far
/// below it (T3459). Less is a wiggle on the way up.
pub const STALL_DROP: f64 = 0.05;

/// The angle (degrees) of a polar set's largest lift: where the section
/// stalls (T1037). The first such row when several share the largest. In a
/// polar that goes on far past stall the lift rises again to 45 degrees, as
/// a flat plate's, and may pass the section's own peak: the largest lift is
/// the one before the first fall of a twentieth above the zero-lift angle
/// (T3459).
///
/// # Panics
/// If the set has no rows.
#[must_use]
pub fn stall_alpha(set: &volar_io::polar::PolarSet) -> f64 {
    let from = LiftCurve::from_set(set).map_or(0, |c| {
        let zero = c.zero_lift.to_degrees();
        // No row above the zero: the whole table.
        set.alpha.iter().position(|&a| a > zero).unwrap_or(0)
    });
    let mut k = from;
    for (i, &cl) in set.cl.iter().enumerate().skip(from) {
        if cl > set.cl[k] {
            k = i;
        } else if cl < set.cl[k] * (1.0 - STALL_DROP) && set.cl[k] > 0.0 {
            break;
        }
    }
    set.alpha[k]
}

/// The angle (degrees) of a polar set's least lift, where the section stalls
/// upside down (T3552): [`stall_alpha`] going down from the zero-lift angle, to
/// the first rise of a twentieth. `None` when that is the first row, or the
/// table has none below the zero: it ends before the stall.
///
/// # Panics
/// If the set has no rows.
#[must_use]
pub fn stall_alpha_down(set: &volar_io::polar::PolarSet) -> Option<f64> {
    let from = match LiftCurve::from_set(set) {
        Ok(curve) => {
            let zero = curve.zero_lift.to_degrees();
            set.alpha.iter().rposition(|&a| a < zero)?
        }
        // No slope to tell the zero from: the whole table.
        Err(_) => set.alpha.len() - 1,
    };
    let mut k = from;
    for i in (0..=from).rev() {
        let cl = set.cl[i];
        if cl < set.cl[k] {
            k = i;
        } else if cl > set.cl[k] * (1.0 - STALL_DROP) && set.cl[k] < 0.0 {
            break;
        }
    }
    (k > 0).then(|| set.alpha[k])
}

/// One state of a [`stall_sweep`]: its angle of attack (radians), the
/// decambered solution or why there is none, and the wing's lift
/// coefficient from the strips (area-weighted, `None` without a
/// solution).
#[derive(Debug, Clone, PartialEq)]
pub struct StallPoint {
    /// Angle of attack, radians.
    pub alpha: f64,
    /// The decambered strips, or the error.
    pub solution: Result<Decambered, DecamberError>,
    /// `sum(cl_i area_i) / sum(area_i)` over every strip.
    pub cl: Option<f64>,
    /// The branch followed (T1039): the angle (radians) of the solved
    /// state whose decambering started this one's Newton iteration, or
    /// `None` when it started from zero decambering (no earlier solved
    /// state).
    pub from: Option<f64>,
    /// Set when the state is solved and some strip is past its section's
    /// CLmax ([`stall_alpha`]): post-stall decambering can have several
    /// solutions, so the text says which branch this one is
    /// ([`branch_warning`], or for a state that is not `on_branch` that it
    /// is the nearest one to the branch).
    pub warning: Option<String>,
    /// `false` for a solved state that Newton's steps from the branch do not
    /// reach, found by [`DecamberOptions::follow`] or from the next solved
    /// angle of the sweep ([`stall_sweep`]), which then is
    /// [`StallPoint::from`]: a sweep's next states go on from the branch, not
    /// from it.
    pub on_branch: bool,
}

/// The warning of a solved post-stall state (T1039, plan D6): `past`
/// strips of `total` past their section's CLmax at angle `alpha`
/// (radians), continued from the state at `from` (radians; `None`: from
/// zero decambering). Angles print in degrees with 3 decimals, e.g.
/// `alpha 17.000 deg: 4 of 24 strips past their section's CLmax;
/// post-stall solutions are not unique, this one continues the branch
/// from alpha 16.500 deg`.
#[must_use]
pub fn branch_warning(alpha: f64, past: usize, total: usize, from: Option<f64>) -> String {
    stall_warning(alpha, past, total, from, "continues the branch from")
}

/// [`branch_warning`] with `how` this solution goes with the state at
/// `from`.
fn stall_warning(alpha: f64, past: usize, total: usize, from: Option<f64>, how: &str) -> String {
    let start = from.map_or_else(
        || "zero decambering".to_owned(),
        |a| format!("alpha {:.3} deg", a.to_degrees()),
    );
    format!(
        "alpha {:.3} deg: {past} of {total} strips past their section's CLmax; \
         post-stall solutions are not unique, this one {how} {start}",
        alpha.to_degrees()
    )
}

/// [`stall_sweep`]'s result (T1037, plan D4).
#[derive(Debug, Clone, PartialEq)]
pub struct StallSweep {
    /// Every state, in the order swept.
    pub points: Vec<StallPoint>,
    /// The largest wing lift coefficient and its angle (radians), over the
    /// solved states.
    pub clmax: Option<(f64, f64)>,
    /// The first solved state with a strip past its section's stall angle
    /// ([`stall_alpha`]): its angle (radians) and the strip (from 0)
    /// furthest past it, the first of two sides that are as far. [`stall_onset`] finds the angle between two states.
    pub onset: Option<(f64, usize)>,
}

/// The two ways a section stalls.
#[derive(Clone, Copy)]
enum Way {
    /// Past its largest lift ([`stall_alpha`]).
    Up,
    /// Past its least one ([`stall_alpha_down`]).
    Down,
}

/// Which strips of a solved state are past their section's CLmax, or the
/// other way its least lift.
struct PastStall {
    /// How many.
    count: usize,
    /// The one furthest past, from 0; of several within [`AS_FAR`], the
    /// first.
    worst: Option<usize>,
}

/// Strips this close (degrees) are as far past their CLmax as each other:
/// the two sides of a symmetric wing differ by round-off only (T2712).
const AS_FAR: f64 = 1e-7;

impl PastStall {
    /// The strips of `d` whose effective angle passes [`stall_alpha`], or
    /// [`stall_alpha_down`].
    fn of(sections: &[Option<StripSection>], d: &Decambered, way: Way) -> Self {
        let mut worst: Option<(f64, usize)> = None;
        let mut count = 0;
        for (i, sec) in sections.iter().enumerate() {
            let Some(sec) = sec else { continue };
            let sees = sec.sees(d.cl[i], d.delta[i]).to_degrees();
            let past = match way {
                Way::Up => sees - stall_alpha(&sec.polar),
                Way::Down => stall_alpha_down(&sec.polar).map_or(f64::NEG_INFINITY, |a| a - sees),
            };
            if past > 0.0 {
                count += 1;
                if worst.is_none_or(|(w, _)| past > w + AS_FAR) {
                    worst = Some((past, i));
                }
            }
        }
        Self {
            count,
            worst: worst.map(|(_, i)| i),
        }
    }
}

/// The decambered state of `base` at angle `alpha` (radians), started from
/// the decambering `start`, and whether it is off the paths of
/// [`DecamberOptions::follow`].
fn state_at(
    prepared: &crate::exec::Prepared,
    (mesh, camber): (&Mesh, &StripCamber),
    base: &crate::exec::OperatingPoint,
    alpha: f64,
    sections: &[Option<StripSection>],
    start: &[f64],
    opts: DecamberOptions,
) -> Result<(Decambered, bool), DecamberError> {
    let p = crate::exec::OperatingPoint {
        alpha,
        ..base.clone()
    };
    let cl0 = prepared.strip_cl0(mesh, &p, &vec![0.0; mesh.n_designs]);
    let s = camber.matrix(mesh, crate::vinfab(p.alpha, p.beta).v, p.wrot);
    newton_or_nearest(&cl0, &s, sections, start, opts)
}

/// Where stall starts, between the angles of a sweep ([`stall_onset`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StallOnset {
    /// The angle (radians) of the state found with a strip past its
    /// section's CLmax, `tolerance` or less from [`StallOnset::below`].
    pub alpha: f64,
    /// The angle (radians) of the nearest state found with none; `None`
    /// when the sweep's first solved state is stalled already, whose angle
    /// is then `alpha`.
    pub below: Option<f64>,
    /// The strip (from 0) furthest past its CLmax at `alpha`.
    pub strip: usize,
}

/// Where [`stall_onset`] tries to split its interval, in order: a state with
/// a strip right at its polar's peak, where the lift slope jumps, may not
/// solve while one beside it does.
const SPLITS: [f64; 5] = [0.5, 0.375, 0.625, 0.25, 0.75];

/// The angle where stall starts in `sweep` ([`stall_sweep`] with the same
/// arguments), found between its states (T1588): the interval from the last
/// state before [`StallSweep::onset`] to that one is halved (or split a
/// little off the middle where that state does not solve), each middle state
/// started from the decambering of the interval's unstalled end, until
/// it is `tolerance` (radians) wide or less, so the angle does not depend on
/// the sweep's step. `None` when no state of the sweep is stalled.
///
/// # Errors
/// [`decamber`]'s error when no state tried inside an interval solves: right
/// where a strip reaches a sharp peak there is a gap without solutions
/// (0.003 deg wide on a rectangular wing of aspect ratio 8), so a
/// `tolerance` below about 0.005 deg may not be reached. With
/// [`DecamberOptions::follow`] there is no such gap, and 1e-6 deg is reached
/// at rounded and sharp peaks (T2718).
///
/// # Panics
/// If `tolerance` is not above zero, or `sweep` has another strip count.
#[allow(clippy::too_many_arguments)]
pub fn stall_onset(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    base: &crate::exec::OperatingPoint,
    sections: &[Option<StripSection>],
    opts: DecamberOptions,
    sweep: &StallSweep,
    tolerance: f64,
) -> Result<Option<StallOnset>, DecamberError> {
    let mut state = |alpha: f64, start: &[f64]| {
        let from = (mesh, camber);
        state_at(prepared, from, base, alpha, sections, start, opts)
            .map(|(solution, off)| Found::new(solution, off, sections))
    };
    onset_between(&mut state, sweep, &|_| sections, Way::Up, tolerance)
}

/// [`stall_onset`] for a stall upside down (T3552): where the first strip
/// passes its section's least lift ([`stall_alpha_down`]), in a sweep that goes
/// down, or on a tail that carries a download.
///
/// # Errors
/// As [`stall_onset`].
///
/// # Panics
/// As [`stall_onset`].
#[allow(clippy::too_many_arguments)]
pub fn stall_onset_down(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    base: &crate::exec::OperatingPoint,
    sections: &[Option<StripSection>],
    opts: DecamberOptions,
    sweep: &StallSweep,
    tolerance: f64,
) -> Result<Option<StallOnset>, DecamberError> {
    let mut state = |alpha: f64, start: &[f64]| {
        let from = (mesh, camber);
        state_at(prepared, from, base, alpha, sections, start, opts)
            .map(|(solution, off)| Found::new(solution, off, sections))
    };
    onset_between(&mut state, sweep, &|_| sections, Way::Down, tolerance)
}

/// A state that [`StateFinder`] found.
struct Found<'s> {
    solution: Decambered,
    /// Whether it is off the branch of the decambering it started with.
    off: bool,
    /// The strips' sections there: a control's flap table changes them with
    /// its deflection (T3452).
    sections: Cow<'s, [Option<StripSection>]>,
}

impl<'s> Found<'s> {
    fn new(solution: Decambered, off: bool, sections: &'s [Option<StripSection>]) -> Self {
        Self {
            solution,
            off,
            sections: Cow::Borrowed(sections),
        }
    }
}

/// The state at an angle (radians) from a decambering to start with.
type StateFinder<'a, 's> = &'a mut dyn FnMut(f64, &[f64]) -> Result<Found<'s>, DecamberError>;

/// [`stall_onset`] over the states that `state_at` finds; `sections_at` are the
/// strips' sections at a state of the sweep.
fn onset_between<'s>(
    state_at: StateFinder<'_, '_>,
    sweep: &StallSweep,
    sections_at: &dyn Fn(usize) -> &'s [Option<StripSection>],
    way: Way,
    tolerance: f64,
) -> Result<Option<StallOnset>, DecamberError> {
    assert!(tolerance > 0.0, "a tolerance above zero");
    // The first stalled state, and the last solved one before it.
    let mut before = None;
    let mut first = None;
    for (k, p) in sweep.points.iter().enumerate() {
        let Ok(d) = &p.solution else { continue };
        if let Some(worst) = PastStall::of(sections_at(k), d, way).worst {
            first = Some((p.alpha, worst));
            break;
        }
        before = Some((p.alpha, d));
    }
    let Some((mut alpha, mut strip)) = first else {
        return Ok(None);
    };
    let Some((mut below, d)) = before else {
        return Ok(Some(StallOnset {
            alpha,
            below: None,
            strip,
        }));
    };
    let mut start = d.delta.clone();
    while (alpha - below).abs() > tolerance {
        let mut state = |t: f64| {
            let mid = below + t * (alpha - below);
            state_at(mid, &start).map(|found| (mid, found))
        };
        let (mid, found) = SPLITS[1..]
            .iter()
            .fold(state(SPLITS[0]), |found, &t| found.or_else(|_| state(t)))?;
        if mid == below || mid == alpha {
            break;
        }
        if let Some(worst) = PastStall::of(&found.sections, &found.solution, way).worst {
            (alpha, strip) = (mid, worst);
        } else {
            below = mid;
            start = found.solution.delta;
        }
    }
    Ok(Some(StallOnset {
        alpha,
        below: Some(below),
        strip,
    }))
}

/// An alpha sweep with decambering (T1037): at each angle of `alphas`
/// (radians, the other state values from `base`), the strips' lattice lift
/// ([`crate::exec::Prepared::strip_cl0`]) and sensitivity matrix
/// ([`StripCamber::matrix`] at that state), then [`decamber`] started from
/// the previous solved state's decambering. Reports each state, the
/// largest wing lift with its angle, and where stall starts: the first
/// state with a strip whose effective angle passes its section's stall
/// angle, and that strip. Each state records the branch it followed
/// ([`StallPoint::from`]) and, past a section's CLmax, a warning (T1039):
/// with [`DecamberOptions::follow`] a state Newton's steps don't reach is
/// the nearest solution found, and the sweep goes on from the state before;
/// a sweep that goes up past stall and back down follows the stalled
/// branch on the way down, so a sharp stall polar gives a hysteresis loop.
///
/// With [`DecamberOptions::follow`] an angle without a solution from the
/// states before it is tried from the next solved one too, and from there on back to the first that has none that
/// way either (T4033): with a tail's strip past its polar's end on the way up,
/// the stalled wing's weaker downwash can leave it inside on the way back.
/// Every other state is the one without that.
#[must_use]
pub fn stall_sweep(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    base: &crate::exec::OperatingPoint,
    alphas: &[f64],
    sections: &[Option<StripSection>],
    opts: DecamberOptions,
) -> StallSweep {
    let mut state = |at: At, start: &[f64]| {
        let from = (mesh, camber);
        state_at(prepared, from, base, at.alpha, sections, start, opts)
            .map(|(solution, off)| Found::new(solution, off, sections))
    };
    sweep_both_ways(&mut state, mesh, alphas, opts)
}

/// [`stall_sweep`] that ends after the first state `go_on` says no to
/// (T2717): with `|p| p.solution.is_ok()`, the first one that does not
/// solve, whose search is the slow part of a sweep. The angles after it have
/// no point, and none is tried from the one after it.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn stall_sweep_while(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    base: &crate::exec::OperatingPoint,
    alphas: &[f64],
    sections: &[Option<StripSection>],
    opts: DecamberOptions,
    go_on: impl FnMut(&StallPoint) -> bool,
) -> StallSweep {
    let mut state = |at: At, start: &[f64]| {
        let from = (mesh, camber);
        state_at(prepared, from, base, at.alpha, sections, start, opts)
            .map(|(solution, off)| Found::new(solution, off, sections))
    };
    sweep_over(&mut state, mesh, alphas, go_on).0
}

/// A state that a sweep wants ([`SweepFinder`]).
#[derive(Clone, Copy)]
struct At {
    /// Its angle, radians.
    alpha: f64,
    /// For one that did not solve from the states before it, its place in the
    /// sweep and that of the solved one after it to try from.
    again: Option<(usize, usize)>,
}

/// The states of a sweep, in order, and then those to try again, each from a
/// decambering to start with.
type SweepFinder<'a, 's> = &'a mut dyn FnMut(At, &[f64]) -> Result<Found<'s>, DecamberError>;

/// [`sweep_over`], and then the states without a solution from the next one
/// that has it, with [`DecamberOptions::follow`] ([`stall_sweep`], T4033).
fn sweep_both_ways(
    state_at: SweepFinder<'_, '_>,
    mesh: &Mesh,
    alphas: &[f64],
    opts: DecamberOptions,
) -> StallSweep {
    let (mut sweep, mut worst) = sweep_over(state_at, mesh, alphas, |_| true);
    if !opts.follow {
        return sweep;
    }
    let mut next: Option<usize> = None;
    for k in (0..sweep.points.len()).rev() {
        if sweep.points[k].solution.is_ok() {
            next = Some(k);
            continue;
        }
        let Some(from) = next.take() else { continue };
        // States that are there without one that holds the moment: another way
        // to them leads to another branch's deflection, far from those beside.
        if let Err(DecamberError::MomentLeft { .. }) = sweep.points[k].solution {
            continue;
        }
        let Ok(start) = &sweep.points[from].solution else {
            continue;
        };
        let alpha = sweep.points[k].alpha;
        let at = At {
            alpha,
            again: Some((k, from)),
        };
        // Back to the first angle that has none from here either.
        if let Ok(found) = state_at(at, &start.delta) {
            let from = Some(sweep.points[from].alpha);
            (sweep.points[k], worst[k]) =
                solved_point(alpha, found, mesh, from, "comes back along the branch from");
            sweep.points[k].on_branch = false;
            next = Some(k);
        }
    }
    (sweep.clmax, sweep.onset) = of_points(&sweep.points, &worst);
    sweep
}

/// The point of a sweep for the state `found` at `alpha`, which goes `how`
/// with the one at `from`, and its strip furthest past stall.
fn solved_point(
    alpha: f64,
    found: Found<'_>,
    mesh: &Mesh,
    from: Option<f64>,
    how: &str,
) -> (StallPoint, Option<usize>) {
    let past = PastStall::of(&found.sections, &found.solution, Way::Up);
    let (mut lift, mut total) = (0.0, 0.0);
    for (strip, cl) in mesh.strips.iter().zip(&found.solution.cl) {
        let area = strip.chord * strip.width;
        lift += cl * area;
        total += area;
    }
    let point = StallPoint {
        alpha,
        cl: Some(lift / total),
        from,
        warning: (past.count > 0)
            .then(|| stall_warning(alpha, past.count, mesh.strips.len(), from, how)),
        on_branch: !found.off,
        solution: Ok(found.solution),
    };
    (point, past.worst)
}

/// [`StallSweep::clmax`] and [`StallSweep::onset`] of `points`, with the strip
/// of each that is furthest past stall.
#[allow(clippy::type_complexity)]
fn of_points(
    points: &[StallPoint],
    worst: &[Option<usize>],
) -> (Option<(f64, f64)>, Option<(f64, usize)>) {
    let mut clmax: Option<(f64, f64)> = None;
    for p in points {
        if let Some(c) = p.cl.filter(|c| clmax.is_none_or(|(m, _)| *c > m)) {
            clmax = Some((c, p.alpha));
        }
    }
    let mut stalled = points.iter().zip(worst);
    let onset = stalled.find_map(|(p, worst)| worst.map(|i| (p.alpha, i)));
    (clmax, onset)
}

/// [`stall_sweep_while`] over the states that `state_at` finds, with the strip
/// of each that is furthest past stall.
fn sweep_over(
    state_at: SweepFinder<'_, '_>,
    mesh: &Mesh,
    alphas: &[f64],
    mut go_on: impl FnMut(&StallPoint) -> bool,
) -> (StallSweep, Vec<Option<usize>>) {
    let mut start = vec![0.0; mesh.strips.len()];
    let mut from: Option<f64> = None;
    let mut points = Vec::with_capacity(alphas.len());
    let mut worst = Vec::with_capacity(alphas.len());
    for &alpha in alphas {
        let (point, past) = match state_at(At { alpha, again: None }, &start) {
            Ok(found) => {
                let how = match found.off {
                    false => "continues the branch from",
                    true => "is the nearest found to the branch from",
                };
                solved_point(alpha, found, mesh, from, how)
            }
            Err(e) => {
                let point = StallPoint {
                    alpha,
                    solution: Err(e),
                    cl: None,
                    from,
                    warning: None,
                    on_branch: true,
                };
                (point, None)
            }
        };
        if let Some(d) = point.solution.as_ref().ok().filter(|_| point.on_branch) {
            start.clone_from(&d.delta);
            from = Some(alpha);
        }
        points.push(point);
        worst.push(past);
        if !points.last().is_some_and(&mut go_on) {
            break;
        }
    }
    let (clmax, onset) = of_points(&points, &worst);
    let sweep = StallSweep {
        points,
        clmax,
        onset,
    };
    (sweep, worst)
}

/// The largest deflection (degrees, to either side) that
/// [`stall_sweep_held`] looks at.
pub const TRIM_LIMIT: f64 = 60.0;

/// A moment this small counts as zero in [`stall_sweep_held`]: well above what
/// [`DecamberOptions::tolerance`] leaves in the strips' lift.
const HELD: f64 = 1e-9;

/// How often in all [`zero_moment`] halves the way to a deflection that has no
/// solution. Each try costs a walk along the paths, and beside a stretch of
/// deflections without a solution there is no end to them.
const NEARER: usize = 3;

/// Where the moment jumps over zero, [`zero_moment`] comes back to the jump
/// from this many steps of this size (degrees) on either side, and as far past
/// it: a state so near the last one is found from it ([`BESIDE_DEGREES`]), so
/// that the steps stay on their branch, which may go through zero. Of 574
/// states of test.avl held by its flap 11 end at a jump, and this solves 3 of
/// them; 8 steps solve no other.
const OTHER_STEPS: u32 = 3;
const OTHER_STEP: f64 = 0.09;

/// A moment coefficient of a state from its decambered strips and their
/// sections.
pub type StripsMoment<'a> =
    dyn Fn(&crate::exec::OperatingPoint, &Decambered, &[Option<StripSection>]) -> f64 + 'a;

/// The control that holds the pitching moment at zero over a sweep
/// ([`stall_sweep_held`], T3448).
#[derive(Clone, Copy)]
pub struct HeldMoment<'a> {
    /// The control, from 0.
    pub control: usize,
    /// The pitching moment coefficient of a state and its strips with their
    /// sections.
    pub moment: &'a StripsMoment<'a>,
    /// The control's flap table, whose polar at each deflection the strips it
    /// moves then have ([`flapped_sections`], T3452).
    pub table: Option<&'a FlapTable>,
}

impl std::fmt::Debug for HeldMoment<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeldMoment")
            .field("control", &self.control)
            .field("table", &self.table)
            .finish_non_exhaustive()
    }
}

/// [`stall_sweep_held`]'s answer.
#[derive(Debug, Clone)]
pub struct HeldSweep {
    /// The sweep, each state at its own deflection.
    pub sweep: StallSweep,
    /// The control's deflection (degrees) at each state; `None` for a state
    /// that did not solve.
    pub deflections: Vec<Option<f64>>,
    /// The strips' sections at each state, with [`HeldMoment::table`]; empty
    /// for a state that did not solve, and without a table, when they are the
    /// sweep's own.
    pub sections: Vec<Vec<Option<StripSection>>>,
    /// [`stall_onset`]'s answer, the states between trimmed as well.
    pub onset: Result<Option<StallOnset>, DecamberError>,
    /// [`stall_onset_down`]'s, in the same way.
    pub onset_down: Result<Option<StallOnset>, DecamberError>,
}

/// [`stall_sweep`] and [`stall_onset`] with the pitching moment held at zero
/// (T3448): at each angle the control of `held` takes the deflection at which
/// the strips' moment is zero, so that the lift is one the airplane can
/// hold. The first deflection tried is the last state's (`base`'s at the
/// first angle), and every one of an angle starts from the decambering of the
/// state before, as the states of [`stall_sweep`] do. From a deflection
/// without a solution the search steps back towards the last one that has it,
/// three times an angle at most (T3502). The strips' polars are
/// those of `sections`, and with [`HeldMoment::table`] that table's at each
/// deflection tried, none outside it.
///
/// An angle where no deflection up to [`TRIM_LIMIT`] gives a zero moment has
/// [`DecamberError::MomentLeft`], and the sweep goes on from the state before;
/// it is not tried from the next solved one, as those of other errors are.
///
/// # Panics
/// As [`stall_onset`].
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn stall_sweep_held(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    base: &crate::exec::OperatingPoint,
    alphas: &[f64],
    sections: &[Option<StripSection>],
    opts: DecamberOptions,
    held: &HeldMoment<'_>,
    tolerance: f64,
) -> HeldSweep {
    let range = held.table.map(|t| held_range(mesh, held.control, t));
    // The state at `alpha` and its deflection, looked for from `guess` on.
    let trimmed = |alpha: f64, start: &[f64], guess: f64| {
        let model = (prepared, mesh, camber);
        let from = (alpha, start, guess);
        held_at(model, base, sections, opts, (held, range), from)
    };
    let mut last = base.delcon[held.control];
    let mut deflections = Vec::with_capacity(alphas.len());
    let mut own = Vec::new();
    let mut state = |At { alpha, again }: At, start: &[f64]| {
        // From a later state its deflection is the first guess (T4033).
        let guess = again.and_then(|(_, from)| deflections[from]);
        let found = trimmed(alpha, start, guess.unwrap_or(last));
        let deflection = found.as_ref().ok().map(|(deflection, _)| *deflection);
        keep(&mut deflections, again, deflection);
        if held.table.is_some() {
            let sections = found.as_ref().map(|(_, found)| found.sections.to_vec());
            keep(&mut own, again, sections.unwrap_or_default());
        }
        found.map(|(deflection, found)| {
            last = deflection;
            found
        })
    };
    let sweep = sweep_both_ways(&mut state, mesh, alphas, opts);
    // Between the states, from the first deflection that any of them has.
    let first = (deflections.iter().flatten().next()).map_or(last, |first| *first);
    let sections_at = |k: usize| match own.get(k) {
        Some(of) => &of[..],
        None => sections,
    };
    let between = |way: Way| {
        let mut last = first;
        let mut state = |alpha: f64, start: &[f64]| {
            trimmed(alpha, start, last).map(|(deflection, found)| {
                last = deflection;
                found
            })
        };
        onset_between(&mut state, &sweep, &sections_at, way, tolerance)
    };
    let (onset, onset_down) = (between(Way::Up), between(Way::Down));
    HeldSweep {
        sweep,
        deflections,
        sections: own,
        onset,
        onset_down,
    }
}

/// Keeps what belongs to a state of a sweep: the next one's, or in place of
/// that of the one tried `again` ([`At::again`]).
fn keep<T>(all: &mut Vec<T>, again: Option<(usize, usize)>, one: T) {
    match again {
        Some((k, _)) => all[k] = one,
        None => all.push(one),
    }
}

/// The state of `base` at `alpha` (radians) and the deflection (degrees) at
/// which the control of `held` holds its moment at zero, looked for from
/// `guess` on and inside `range`, each from the decambering `start`.
fn held_at<'s>(
    (prepared, mesh, camber): (&crate::exec::Prepared, &Mesh, &StripCamber),
    base: &crate::exec::OperatingPoint,
    sections: &'s [Option<StripSection>],
    opts: DecamberOptions,
    (held, range): (&HeldMoment<'_>, Option<(f64, f64)>),
    (alpha, start, guess): (f64, &[f64], f64),
) -> Result<(f64, Found<'s>), DecamberError> {
    let zero = vec![0.0; mesh.n_designs];
    let mut p = crate::exec::OperatingPoint {
        alpha,
        ..base.clone()
    };
    let s = camber.matrix(mesh, crate::vinfab(p.alpha, p.beta).v, p.wrot);
    let mut beside: Option<(f64, Vec<f64>)> = None;
    let at = |deflection: f64| {
        p.delcon[held.control] = deflection;
        let sections = match held.table {
            None => Cow::Borrowed(sections),
            Some(t) => flapped_sections(mesh, sections, held.control, t, &p.delcon)?.into(),
        };
        let cl0 = prepared.strip_cl0(mesh, &p, &zero);
        let near = beside
            .as_ref()
            .filter(|(at, _)| (at - deflection).abs() < BESIDE_DEGREES)
            .and_then(|(_, from)| {
                let found = newton(&cl0, &s, &sections, from, opts).ok()?;
                let change = found.delta.iter().zip(from).map(|(a, b)| (a - b).abs());
                (change.fold(0.0, f64::max) < BESIDE).then_some((found, true))
            });
        let (solution, off) = match near {
            Some(found) => found,
            None => newton_or_nearest(&cl0, &s, &sections, start, opts)?,
        };
        beside = off.then(|| (deflection, solution.delta.clone()));
        let moment = (held.moment)(&p, &solution, &sections);
        let found = Found {
            solution,
            off,
            sections,
        };
        Ok((moment, found))
    };
    zero_moment(at, guess, range)
}

/// How the strips' sections go with the speed of a state
/// ([`stall_sweep_flown`], T4004). Every speed is over the one of the sweep's
/// own sections, so those are `sections(1.0)`.
pub struct OwnSpeed<'a> {
    /// The strips' sections at a speed.
    pub sections: &'a SectionsAt<'a>,
    /// The speed that a state flies at, from its decambered strips and their
    /// sections; `None` for one that does not lift.
    pub speed: &'a StateSpeed<'a>,
}

/// The strips' sections at a speed ([`OwnSpeed::sections`]).
pub type SectionsAt<'a> = dyn Fn(f64) -> Result<Vec<Option<StripSection>>, DecamberError> + 'a;

/// The speed of a state ([`OwnSpeed::speed`]).
pub type StateSpeed<'a> =
    dyn Fn(&crate::exec::OperatingPoint, &Decambered, &[Option<StripSection>]) -> Option<f64> + 'a;

impl std::fmt::Debug for OwnSpeed<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnSpeed").finish_non_exhaustive()
    }
}

/// A speed counts as settled once its state flies within this much of it.
const SETTLED: f64 = 1e-10;

/// The most speeds tried at an angle, and after how many the next one is the
/// geometric mean of the last and its state's, solved from the last state's own
/// decambering: a lift that jumps with the speed can throw it to and fro.
const SPEEDS: usize = 60;
const SPEEDS_WHOLE: usize = 12;

/// [`stall_sweep_held`], or without `held` [`stall_sweep`] with
/// [`stall_onset`], where every state has the strips' sections at the speed
/// that it flies at itself (T4004): the sections change with the Reynolds
/// number, the speed with the lift and the drag that they give. At each angle
/// the speed starts from the last state's and is solved again with its
/// sections until it settles, each time from the decambering of the state
/// before, so the state is the one that a sweep at that speed has where there
/// is only one solution. Past stall, where there are many, a speed that does not
/// settle that way goes on from the last solution found. An angle that does not
/// lift keeps the sections of the sweep's own speed.
///
/// The answer has the sections of every solved state, and no deflections
/// without `held`. Beside it are the speeds that the sections were read at,
/// `None` for a state that did not solve or does not lift. An angle whose speed does not settle has
/// [`DecamberError::SpeedLeft`], and the sweep goes on from the state before.
///
/// # Panics
/// As [`stall_onset`].
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn stall_sweep_flown(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    base: &crate::exec::OperatingPoint,
    alphas: &[f64],
    opts: DecamberOptions,
    held: Option<&HeldMoment<'_>>,
    own: &OwnSpeed<'_>,
    tolerance: f64,
) -> (HeldSweep, Vec<Option<f64>>) {
    let held = held.map(|held| (held, held.table.map(|t| held_range(mesh, held.control, t))));
    // The state at `alpha` with its deflection and its speed, from the
    // deflection `guess` and the speed `read` on.
    let flown = |alpha: f64, start: &[f64], guess: f64, mut read: f64| {
        let mut p = crate::exec::OperatingPoint {
            alpha,
            ..base.clone()
        };
        let (mut lifts, mut off) = (true, false);
        let (mut start, mut guess) = (Cow::Borrowed(start), guess);
        let mut left = (read, read);
        for n in 0..SPEEDS {
            let sections = (own.sections)(read)?;
            let (deflection, found) = match held {
                Some(held) => {
                    let model = (prepared, mesh, camber);
                    let from = (alpha, &start[..], guess);
                    let (deflection, found) = held_at(model, base, &sections, opts, held, from)?;
                    p.delcon[held.0.control] = deflection;
                    (Some(deflection), found)
                }
                None => {
                    let from = (mesh, camber);
                    let (solution, off) =
                        state_at(prepared, from, base, alpha, &sections, &start, opts)?;
                    (None, Found::new(solution, off, &sections))
                }
            };
            off |= found.off;
            let speed = (own.speed)(&p, &found.solution, &found.sections).filter(|_| lifts);
            let settled = match speed {
                Some(v) => (v - read).abs() <= SETTLED * read,
                None => read == 1.0,
            };
            if settled {
                let found = Found {
                    solution: found.solution,
                    off,
                    sections: Cow::Owned(found.sections.into_owned()),
                };
                // The speed of the sections, which the state's own is now.
                return Ok((found, deflection, speed.map(|_| read)));
            }
            left = (read, speed.unwrap_or(1.0));
            if n + 1 >= SPEEDS_WHOLE {
                // Past stall a start can lead to one solution at a speed and to
                // another at the next: stay with the last.
                (start, guess) = (found.solution.delta.into(), deflection.unwrap_or(guess));
            }
            read = match speed {
                // No lift to fly on: the sweep's own speed.
                None => {
                    lifts = false;
                    1.0
                }
                Some(v) if n < SPEEDS_WHOLE => v,
                Some(v) => (v * read).sqrt(),
            };
        }
        let (read, flown) = left;
        Err(DecamberError::SpeedLeft { read, flown })
    };
    let guess = held.map_or(0.0, |(held, _)| base.delcon[held.control]);
    let (mut last, mut at) = (guess, 1.0);
    let (mut deflections, mut speeds, mut sections) = (Vec::new(), Vec::new(), Vec::new());
    let mut state = |wanted: At, start: &[f64]| {
        let again = wanted.again;
        // From a later state its deflection and speed come first (T4033).
        let (guess, read) = again.map_or((None, None), |(_, k)| (deflections[k], speeds[k]));
        let (guess, read) = (guess.unwrap_or(last), read.unwrap_or(at));
        let found = flown(wanted.alpha, start, guess, read);
        let (of, deflection, speed) = match &found {
            Ok((found, deflection, speed)) => (found.sections.to_vec(), *deflection, *speed),
            Err(_) => (Vec::new(), None, None),
        };
        (last, at) = (deflection.unwrap_or(last), speed.unwrap_or(at));
        keep(&mut sections, again, of);
        keep(&mut deflections, again, deflection);
        keep(&mut speeds, again, speed);
        found.map(|(found, ..)| found)
    };
    let sweep = sweep_both_ways(&mut state, mesh, alphas, opts);
    // Between the states, from the first deflection and speed of any of them.
    let first = (
        deflections.iter().flatten().next().map_or(last, |d| *d),
        speeds.iter().flatten().next().map_or(1.0, |v| *v),
    );
    let sections_at = |k: usize| &sections[k][..];
    let between = |way: Way| {
        let (mut last, mut at) = first;
        let mut state = |alpha: f64, start: &[f64]| {
            flown(alpha, start, last, at).map(|(found, deflection, speed)| {
                (last, at) = (deflection.unwrap_or(last), speed.unwrap_or(at));
                found
            })
        };
        onset_between(&mut state, &sweep, &sections_at, way, tolerance)
    };
    let (onset, onset_down) = (between(Way::Up), between(Way::Down));
    let answer = HeldSweep {
        sweep,
        deflections,
        sections,
        onset,
        onset_down,
    };
    (answer, speeds)
}

/// The step (degrees) in which [`other_deflections`] looks for a moment of the
/// other sign.
const APART: f64 = 2.5;

/// The other deflections at which the control of `held` holds the pitching
/// moment at zero (T3539), with their states: `point` is a state of
/// [`stall_sweep_held`] at its own deflection, `sections` the sweep's and
/// `from` its solution. The search goes away from it to either side as far as
/// the sweep's does, or to `ends` (degrees) if they are nearer, each
/// deflection from the solution of the one before, and passes over those
/// without one. Two zeros less than 2.5 degrees apart can be missed, and so
/// can one whose state has no path of small steps to this one.
///
/// # Panics
/// As [`decamber`].
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn other_deflections(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    point: &crate::exec::OperatingPoint,
    sections: &[Option<StripSection>],
    from: &Decambered,
    opts: DecamberOptions,
    held: &HeldMoment<'_>,
    ends: Option<(f64, f64)>,
) -> Vec<(f64, Decambered)> {
    let zero = vec![0.0; mesh.n_designs];
    let (low, high) = (held.table).map_or((-TRIM_LIMIT, TRIM_LIMIT), |t| {
        held_range(mesh, held.control, t)
    });
    let (low, high) = ends.map_or((low, high), |(a, b)| (low.max(a), high.min(b)));
    let own = point.delcon[held.control];
    let mut p = point.clone();
    let s = camber.matrix(mesh, crate::vinfab(p.alpha, p.beta).v, p.wrot);
    let mut at = |deflection: f64, start: &[f64]| {
        p.delcon[held.control] = deflection;
        let sections = match held.table {
            None => Cow::Borrowed(sections),
            Some(t) => flapped_sections(mesh, sections, held.control, t, &p.delcon)?.into(),
        };
        let cl0 = prepared.strip_cl0(mesh, &p, &zero);
        let found = newton(&cl0, &s, &sections, start, opts)?;
        Ok(((held.moment)(&p, &found, &sections), found))
    };
    let mut zeros = Vec::new();
    for side in [-1.0, 1.0] {
        let mut start = from.delta.clone();
        let mut last: Option<(f64, f64)> = None;
        let mut to = own;
        // As far as the end on this side.
        while if side < 0.0 { to > low } else { to < high } {
            to = (to + side * APART).max(low).min(high);
            let Ok((moment, found)) = at(to, &start) else {
                last = None;
                continue;
            };
            if let Some(before) = last.filter(|(_, m)| (*m < 0.0) != (moment < 0.0)) {
                let mut near = |_, x: f64| at(x, &start).map(|found| (x, found));
                let mut least = before;
                let between = (low, high);
                let end = secant(&mut near, before, (to, moment), between, &mut least);
                if let Ok(Secant::Zero(x, state)) = end {
                    zeros.push((x, state));
                }
            }
            start = found.delta;
            last = Some((to, moment));
        }
    }
    zeros
}

/// The values (degrees) of control `control` that keep every strip it moves
/// inside `table`, whose deflections are the strips'.
fn held_range(mesh: &Mesh, control: usize, table: &FlapTable) -> (f64, f64) {
    let mut one = vec![0.0; mesh.n_controls];
    one[control] = 1.0;
    let ends = table.deflections();
    let (low, high) = (ends[0], ends[ends.len() - 1]);
    let gains = (0..mesh.strips.len()).map(|j| strip_deflection(mesh, j, control, &one));
    (gains.filter(|gain| *gain != 0.0)).fold(
        (f64::NEG_INFINITY, f64::INFINITY),
        |(from, to), gain| {
            // An end that the product rounds out of the table is a bit nearer.
            let end = |x: f64| {
                let mut v = x / gain;
                while !(low..=high).contains(&(gain * v)) {
                    v = if v > 0.0 { v.next_down() } else { v.next_up() };
                }
                v
            };
            let (x, y) = (end(low), end(high));
            (from.max(x.min(y)), to.min(x.max(y)))
        },
    )
}

/// The deflection (degrees) where the moment that `at` gives with its state is
/// zero ([`HELD`]), and that state: the secant from `guess` on, kept
/// between two deflections with moments of either sign once it has them, by
/// the Illinois rule. None is outside `table`, or [`TRIM_LIMIT`] without it.
/// Where the moment jumps over zero, the branches on either side of the jump are
/// followed past it ([`OTHER_STEPS`]).
fn zero_moment<T>(
    mut at: impl FnMut(f64) -> Result<(f64, T), DecamberError>,
    guess: f64,
    table: Option<(f64, f64)>,
) -> Result<(f64, T), DecamberError> {
    let (low, high) = table.unwrap_or((-TRIM_LIMIT, TRIM_LIMIT));
    let guess = if table.is_some() {
        guess.max(low).min(high)
    } else {
        guess
    };
    // The last deflection looked at (`b`) and the one before, or the other end
    // of the interval that the zero is in.
    let (a, (fa, state)) = (guess, at(guess)?);
    if fa.abs() <= HELD {
        return Ok((a, state));
    }
    // The state at `to`, or at a deflection nearer to `from` where it has none.
    let mut left = NEARER;
    let mut near = |from: f64, mut to: f64| {
        let mut found = at(to);
        while left > 0 && matches!(found, Err(DecamberError::NotConverged { .. })) {
            left -= 1;
            to = 0.5 * (from + to);
            // Its own error says no more than the first.
            found = at(to).or(found);
        }
        found.map(|f| (to, f))
    };
    let mut least = (fa, a);
    let side = if a < 0.0 { 1.0 } else { -1.0 };
    let mut b = a + side;
    if table.is_some() && !(low..=high).contains(&b) {
        b = (a - side).max(low).min(high);
    }
    let (b, (fb, state)) = near(a, b)?;
    if fb.abs() <= HELD {
        return Ok((b, state));
    }
    let end = secant(&mut near, (a, fa), (b, fb), (low, high), &mut least)?;
    if let Secant::Zero(x, state) = end {
        return Ok((x, state));
    }
    let mut jump = None;
    // Another branch may have the zero that this one jumps over.
    if let Secant::Jump(x, moments) = end {
        jump = Some((x, moments));
        for side in [-1.0, 1.0] {
            let mut last: Option<(f64, f64)> = None;
            for k in 0..=2 * OTHER_STEPS {
                let to = x + side * OTHER_STEP * (f64::from(OTHER_STEPS) - f64::from(k));
                if !(low..=high).contains(&to) {
                    continue;
                }
                let Ok((to, (moment, state))) = near(to, to) else {
                    last = None;
                    continue;
                };
                if moment.abs() <= HELD {
                    return Ok((to, state));
                }
                if let Some(from) = last.filter(|(_, m)| (*m < 0.0) != (moment < 0.0)) {
                    let found = secant(&mut near, from, (to, moment), (low, high), &mut least);
                    if let Ok(Secant::Zero(x, state)) = found {
                        return Ok((x, state));
                    }
                }
                last = Some((to, moment));
            }
        }
    }
    Err(DecamberError::MomentLeft {
        moment: least.0,
        deflection: least.1,
        table,
        jump,
    })
}

/// What [`secant`] comes to.
enum Secant<T> {
    /// The deflection where the moment is zero, and its state.
    Zero(f64, T),
    /// The deflection where the moment jumps over zero, and the moments just
    /// below and just above it.
    Jump(f64, [f64; 2]),
    /// The straight line leads past the limit, or comes to rest at a moment.
    Limit,
}

/// The zero of the moment that `near` gives, by the secant through two
/// deflections with their moments, `a` the first and `b` the last, within the
/// limits; `least` is the least moment so far and its deflection.
fn secant<T>(
    near: &mut impl FnMut(f64, f64) -> Result<(f64, (f64, T)), DecamberError>,
    (mut a, mut fa): (f64, f64),
    (mut b, mut fb): (f64, f64),
    (low, high): (f64, f64),
    least: &mut (f64, f64),
) -> Result<Secant<T>, DecamberError> {
    // The moment at `a`, of which `fa` may be a part.
    let mut far = fa;
    // A moment that jumps over zero leaves an interval this small.
    while (b - a).abs() > 1e-10 {
        // Of equal ones the last, which is beside a jump.
        if fb.abs() <= least.0.abs() {
            *least = (fb, b);
        }
        let between = (fa < 0.0) != (fb < 0.0);
        let mut next = b - fb * (b - a) / (fb - fa);
        if between {
            if !(a.min(b) < next && next < a.max(b)) {
                next = 0.5 * (a + b);
            }
        } else if !(low..=high).contains(&next) {
            // The straight line leads past the limit: is there a zero before it?
            if next.is_nan() || b == low || b == high {
                return Ok(Secant::Limit);
            }
            next = next.max(low).min(high);
        }
        let (next, (moment, state)) = near(b, next)?;
        if moment.abs() <= HELD {
            return Ok(Secant::Zero(next, state));
        }
        if between && (moment < 0.0) == (fb < 0.0) {
            // The far end stays: its moment counts half as much.
            fa *= 0.5;
        } else {
            (a, fa, far) = (b, fb, fb);
        }
        (b, fb) = (next, moment);
    }
    if (far < 0.0) == (fb < 0.0) {
        return Ok(Secant::Limit);
    }
    Ok(Secant::Jump(b, if a < b { [far, fb] } else { [fb, far] }))
}

/// The decambered lift's derivatives with respect to one variable of a
/// solved state (T1038, T1589).
#[derive(Debug, Clone, PartialEq)]
pub struct StateDerivative {
    /// `d delta_i / d x`, per strip (zero for strips without a section).
    pub delta: Vec<f64>,
    /// `d cl_i / d x`, per strip (per radian for the angles, per degree for
    /// a control).
    pub cl: Vec<f64>,
    /// The wing's `d CL / d x` (area-weighted as in [`stall_sweep`]).
    pub wing: f64,
}

impl StateDerivative {
    /// The moment's derivative with respect to the same variable about
    /// `reference` (T2722): [`strip_lift_moment`] of [`Self::cl`]; `x` for
    /// [`StateVariable::RotationX`] is the roll damping, which falls once
    /// strips stall. Without stall the pitching moment's slope with the
    /// angle of attack, the roll damping and the ailerons' roll are the
    /// lattice's to 0.3%; the pitch damping lacks each strip's moment about
    /// its own quarter chord, a quarter of a wing's alone and 3% of a wing's
    /// with a tail.
    ///
    /// # Panics
    /// As [`strip_lift_moment`].
    #[must_use]
    pub fn moment(&self, mesh: &Mesh, reference: [f64; 3]) -> Vec3 {
        strip_lift_moment(mesh, &self.cl, reference)
    }
}

/// A variable of [`state_derivative`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateVariable {
    /// The angle of attack, radians; the rotation (geometry axes) is held.
    Alpha,
    /// The sideslip angle, radians; the rotation is held.
    Beta,
    /// The rotation rate about the geometry's x axis
    /// ([`crate::exec::OperatingPoint::wrot`], per unit speed and length):
    /// roll.
    RotationX,
    /// About its y axis: pitch.
    RotationY,
    /// About its z axis: yaw.
    RotationZ,
    /// Control `k`'s deflection (from 0), degrees (T2713): the lattice's
    /// lift changes, each strip's section polar is held (a flapped
    /// section's own polar is [`flapped_sections`]' matter).
    Control(usize),
}

impl StateVariable {
    /// Every variable of the flow (not the controls, whose number is the
    /// model's).
    pub const ALL: [Self; 5] = [
        Self::Alpha,
        Self::Beta,
        Self::RotationX,
        Self::RotationY,
        Self::RotationZ,
    ];

    /// The change of the freestream and of the rotation at `point` per unit
    /// of the variable ([`crate::vinfab`]'s derivatives).
    fn flow(self, point: &crate::exec::OperatingPoint) -> (Vec3, Vec3) {
        let v = crate::vinfab(point.alpha, point.beta);
        let axis = |x, y, z| (Vec3::ZERO, Vec3::new(x, y, z));
        match self {
            Self::Alpha => (v.v_alpha, Vec3::ZERO),
            Self::Beta => (v.v_beta, Vec3::ZERO),
            Self::RotationX => axis(1.0, 0.0, 0.0),
            Self::RotationY => axis(0.0, 1.0, 0.0),
            Self::RotationZ => axis(0.0, 0.0, 1.0),
            Self::Control(_) => (Vec3::ZERO, Vec3::ZERO),
        }
    }
}

/// Each strip's lift coefficient from unit circulations `units` (`[u][i]`)
/// combined with the velocity components `w` (freestream x, y, z, rotation
/// x, y, z), as GAMSUM sums them.
fn strip_cl_units(mesh: &Mesh, units: &[Vec<f64>; UNITS], w: [f64; UNITS]) -> Vec<f64> {
    let gam: Vec<f64> = (0..units[0].len())
        .map(|i| {
            let mut s = units[0][i] * w[0];
            for u in 1..UNITS {
                s += units[u][i] * w[u];
            }
            s
        })
        .collect();
    strip_cl_gamma(mesh, &gam)
}

/// [`state_derivative`] with respect to the angle of attack (T1038).
///
/// # Errors
/// As [`state_derivative`].
pub fn alpha_derivative(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    point: &crate::exec::OperatingPoint,
    sections: &[Option<StripSection>],
    solution: &Decambered,
) -> Result<StateDerivative, DecamberError> {
    let alpha = StateVariable::Alpha;
    state_derivative(prepared, mesh, camber, point, sections, solution, alpha)
}

/// The derivatives with respect to `variable` (`x` below) at a decambered
/// state (T1038, T1589, plan D5), by the chain rule through the converged
/// system: with `R(delta, x) = 0`, `d delta / d x = -J^-1 dR/d x` (`J` the
/// Newton Jacobian at the solution, `dR/d x` at fixed decambering: the
/// lattice lift's change `dcl0/d x + dS/d x delta` times
/// `1 - cl_p' / slope`), then
/// `d cl / d x = dcl0/d x + dS/d x delta + S d delta / d x`. The lattice's
/// circulations are linear in the freestream and the rotation, so its
/// changes are theirs at the freestream's or rotation's own derivative; a
/// control changes the lattice's unit circulations
/// ([`crate::exec::Prepared::control_gammas`]), not the strips' camber
/// sensitivities.
///
/// # Errors
/// [`DecamberError::SingularJacobian`] (step 0) when `J` is singular, and
/// [`residuals`]' error.
///
/// # Panics
/// For a [`StateVariable::Control`] the model does not have.
#[allow(clippy::too_many_arguments)]
pub fn state_derivative(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    point: &crate::exec::OperatingPoint,
    sections: &[Option<StripSection>],
    solution: &Decambered,
    variable: StateVariable,
) -> Result<StateDerivative, DecamberError> {
    let still = vec![0.0; mesh.strips.len()];
    let state = (point, sections, solution);
    derivative(prepared, mesh, camber, state, variable, &still)
}

/// How much more lift the polar of `above` gives than that of `below`, two
/// sections that are almost the same, at a strip's lattice lift `cl` and
/// decambering `delta`. The rows and angles of the two are subtracted, not the
/// two lifts, so that the round-off goes with the difference, not with the
/// lift; `None` where the strip's angles lie between other rows of the two.
fn lift_between(below: &StripSection, above: &StripSection, cl: f64, delta: f64) -> Option<f64> {
    let row = |s: &StripSection| {
        let at = s.curve.effective_alpha(cl, delta).to_degrees();
        let k = s.turned.alpha.partition_point(|&a| a < at);
        (at, k)
    };
    let ((at, k), (_, other)) = (row(below), row(above));
    let (b, a) = (&below.turned, &above.turned);
    if k != other || k == 0 || k >= b.alpha.len().min(a.alpha.len()) {
        return None;
    }
    let turn = (cl / above.curve.slope - cl / below.curve.slope)
        + (above.curve.zero_lift - below.curve.zero_lift);
    let between = |v: &[f64]| v[k] - v[k - 1];
    let (wide, wider) = (between(&b.alpha), between(&a.alpha));
    // The angle's place between the two rows, 0 to 1, and how much further it is.
    let place = (at - b.alpha[k - 1]) / wide;
    let moved = turn.to_degrees() - (a.alpha[k - 1] - b.alpha[k - 1]);
    let further = (moved - place * (wider - wide)) / wider;
    let steeper = (a.cl[k] - b.cl[k]) - (a.cl[k - 1] - b.cl[k - 1]);
    Some((a.cl[k - 1] - b.cl[k - 1]) + place * steeper + further * between(&a.cl))
}

/// [`state_derivative`] with respect to control `control` (from 0) where its
/// deflection also changes the strips' polars (T3019, a side file's flap
/// tables): `around` holds the strips' sections at a control value a little
/// below the state's and a little above it, and how far apart the two are
/// (degrees). The lift that each strip's polar gives at the state's own angle
/// goes with their difference. A flap table is a straight line between two of
/// its deflections; at one of them the two sides count half each.
///
/// # Errors
/// As [`state_derivative`], and [`residuals`]' error for a strip's angle
/// outside a polar of `around`.
///
/// # Panics
/// As [`state_derivative`], and if `around` does not hold one entry per strip.
#[allow(clippy::too_many_arguments)]
pub fn flapped_derivative(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    point: &crate::exec::OperatingPoint,
    sections: &[Option<StripSection>],
    solution: &Decambered,
    control: usize,
    (below, above, apart): (&[Option<StripSection>], &[Option<StripSection>], f64),
) -> Result<StateDerivative, DecamberError> {
    let (cl, delta) = (&solution.cl, &solution.delta);
    let left = |sections| residuals(cl, delta, sections);
    let lift = left(below)?.into_iter().zip(left(above)?);
    let lift: Vec<f64> = lift
        .enumerate()
        .map(|(i, (b, a))| {
            let near = below[i].as_ref().zip(above[i].as_ref());
            let more = near.and_then(|(b, a)| lift_between(b, a, cl[i], delta[i]));
            more.unwrap_or(b - a) / apart
        })
        .collect();
    let state = (point, sections, solution);
    let variable = StateVariable::Control(control);
    derivative(prepared, mesh, camber, state, variable, &lift)
}

/// [`state_derivative`] where the variable also changes the speed of the wind
/// that the strips meet (T3706, a yaw rate): `faster` is each strip's change
/// per unit, as a part of the freestream's speed. A strip's lift coefficient
/// here goes with its circulation, the speed times the section's own, so a
/// section held to its polar gives as much more as the wind is faster, and it
/// has the angle of its own coefficient.
///
/// # Errors
/// As [`state_derivative`].
///
/// # Panics
/// As [`state_derivative`], and if `faster` does not hold one entry per strip.
#[allow(clippy::too_many_arguments)]
pub fn windy_derivative(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    point: &crate::exec::OperatingPoint,
    sections: &[Option<StripSection>],
    solution: &Decambered,
    variable: StateVariable,
    faster: &[f64],
) -> Result<StateDerivative, DecamberError> {
    // The equations at the speed u: cl = u p(cl / (u a0) + zero - delta).
    let strip = |(i, sec): (usize, &Option<StripSection>)| {
        let Some(sec) = sec else { return 0.0 };
        let (cl, delta) = (solution.cl[i], solution.delta[i]);
        let at = sec.curve.effective_alpha(cl, delta).to_degrees();
        let slope = polar_slope(&sec.turned, at) / sec.curve.slope;
        cl * (1.0 - slope) * faster[i]
    };
    assert_eq!(faster.len(), mesh.strips.len(), "one entry per strip");
    let lift: Vec<f64> = sections.iter().enumerate().map(strip).collect();
    let state = (point, sections, solution);
    derivative(prepared, mesh, camber, state, variable, &lift)
}

/// [`state_derivative`], with `lift`, how each strip's polar's own lift at its
/// angle changes with the variable.
fn derivative(
    prepared: &crate::exec::Prepared,
    mesh: &Mesh,
    camber: &StripCamber,
    (point, sections, solution): (
        &crate::exec::OperatingPoint,
        &[Option<StripSection>],
        &Decambered,
    ),
    variable: StateVariable,
    lift: &[f64],
) -> Result<StateDerivative, DecamberError> {
    let n = mesh.strips.len();
    let vinf = crate::vinfab(point.alpha, point.beta).v;
    let s = camber.matrix(mesh, vinf, point.wrot);
    let (dv, dw) = variable.flow(point);
    let ds = camber.matrix(mesh, dv, dw);
    let dcl0 = if let StateVariable::Control(k) = variable {
        let (v, w) = (vinf, point.wrot);
        let flow = [v.x, v.y, v.z, w.x, w.y, w.z];
        strip_cl_units(mesh, prepared.control_gammas(k), flow)
    } else {
        let units = prepared.unit_gammas_at(point, &vec![0.0; mesh.n_designs]);
        strip_cl_units(mesh, &units, [dv.x, dv.y, dv.z, dw.x, dw.y, dw.z])
    };
    let active: Vec<usize> = (0..n).filter(|&i| sections[i].is_some()).collect();
    let delta = &solution.delta;
    // The lattice lift's change at fixed decambering.
    let dcl_fixed: Vec<f64> = (0..n)
        .map(|i| {
            let mut c = dcl0[i];
            for &j in &active {
                c += ds[i][j] * delta[j];
            }
            c
        })
        .collect();
    let m = active.len();
    let mut jac = vec![0.0; m * m];
    let mut rhs = vec![0.0; m];
    for (a, &i) in active.iter().enumerate() {
        let sec = sections[i].as_ref().expect("active strips have a section");
        let alpha = sec
            .curve
            .effective_alpha(solution.cl[i], delta[i])
            .to_degrees();
        let dp = polar_slope(&sec.turned, alpha);
        for (b, &j) in active.iter().enumerate() {
            let eye = if i == j { 1.0 } else { 0.0 };
            jac[a * m + b] = s[i][j] - dp * (s[i][j] / sec.curve.slope - eye);
        }
        rhs[a] = lift[i] - dcl_fixed[i] * (1.0 - dp / sec.curve.slope);
    }
    let dd = Lu::from_rows(m, &jac)
        .ok()
        .and_then(|lu| lu.solve(&rhs).ok())
        .ok_or(DecamberError::SingularJacobian { iteration: 0 })?;
    let mut ddelta = vec![0.0; n];
    for (a, &j) in active.iter().enumerate() {
        ddelta[j] = dd[a];
    }
    let cl: Vec<f64> = (0..n)
        .map(|i| {
            let mut c = dcl_fixed[i];
            for &j in &active {
                c += s[i][j] * ddelta[j];
            }
            c
        })
        .collect();
    let area: Vec<f64> = mesh.strips.iter().map(|s| s.chord * s.width).collect();
    let total: f64 = area.iter().sum();
    let wing = cl.iter().zip(&area).map(|(c, a)| c * a).sum::<f64>() / total;
    Ok(StateDerivative {
        delta: ddelta,
        cl,
        wing,
    })
}

/// One strip's stall margin at a decambered state (T1041, plan D8): its
/// section's stall angle ([`stall_alpha`]) minus the strip's effective
/// angle, in degrees. Negative: past the section's CLmax (stalled).
/// `None` for a strip without a section.
#[must_use]
pub fn stall_margins(sections: &[Option<StripSection>], solution: &Decambered) -> Vec<Option<f64>> {
    sections
        .iter()
        .enumerate()
        .map(|(i, sec)| {
            sec.as_ref().map(|sec| {
                stall_alpha(&sec.polar) - sec.sees(solution.cl[i], solution.delta[i]).to_degrees()
            })
        })
        .collect()
}

/// The other way (T3552): the strip's effective angle minus the angle of its
/// section's least lift ([`stall_alpha_down`]), in degrees. Negative: stalled
/// upside down. `None` for a strip without a section, or with one whose table
/// ends before that stall.
#[must_use]
pub fn stall_margins_down(
    sections: &[Option<StripSection>],
    solution: &Decambered,
) -> Vec<Option<f64>> {
    let of = |(i, sec): (usize, &Option<StripSection>)| {
        let sec = sec.as_ref()?;
        let sees = sec.sees(solution.cl[i], solution.delta[i]).to_degrees();
        Some(sees - stall_alpha_down(&sec.polar)?)
    };
    sections.iter().enumerate().map(of).collect()
}

/// VOLAR's spanwise stall block for a strip listing (T1041, plan D8): a
/// header with the state's angle of attack (radians in, degrees out),
/// one line per strip (AVL's strip number from 1, the strip's leading
/// edge `Yle`, its decambered `cl`, effective angle, its section's stall
/// angle and the margin, all angles in degrees, and `stalled` when the
/// margin is negative; a strip without a section shows `no polar`), and
/// a count of stalled strips.
///
/// # Panics
/// If `sections` and the solution do not hold one entry per strip.
#[must_use]
pub fn stall_listing(
    mesh: &Mesh,
    sections: &[Option<StripSection>],
    solution: &Decambered,
    alpha: f64,
) -> String {
    use std::fmt::Write as _;
    assert_eq!(sections.len(), mesh.strips.len(), "one section per strip");
    assert_eq!(solution.cl.len(), mesh.strips.len(), "one cl per strip");
    let margins = stall_margins(sections, solution);
    let mut out = format!(
        " VOLAR decambering: stall margins at alpha {:.4} deg\n\
         \x20    j      Yle        cl    alpha_eff  alpha_stall    margin\n",
        alpha.to_degrees()
    );
    let mut stalled = 0;
    for (i, s) in mesh.strips.iter().enumerate() {
        // A lift that prints as zero has no sign: a fin's is round-off.
        let cl = solution.cl[i];
        let cl = if cl.abs() < 5e-6 { 0.0 } else { cl };
        let _ = write!(out, " {:5} {:9.4} {cl:9.5}", i + 1, s.le.y);
        match (&sections[i], margins[i]) {
            (Some(sec), Some(m)) => {
                let eff = sec.sees(solution.cl[i], solution.delta[i]).to_degrees();
                let _ = write!(
                    out,
                    " {:12.4} {:12.4} {:9.4}",
                    eff,
                    stall_alpha(&sec.polar),
                    m
                );
                if m < 0.0 {
                    stalled += 1;
                    out.push_str("  stalled");
                }
                out.push('\n');
            }
            _ => out.push_str("  no polar\n"),
        }
    }
    let _ = writeln!(
        out,
        " VOLAR: {stalled} of {} strips stalled",
        mesh.strips.len()
    );
    out
}

/// Section polars per flap deflection (T1040, plan D7): one polar set
/// per deflection (degrees, increasing), all on the same alpha rows. A
/// deflection between two entries blends their lift, drag and moment
/// linearly, row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct FlapTable {
    deflections: Vec<f64>,
    polars: Vec<volar_io::polar::PolarSet>,
}

impl FlapTable {
    /// A flap table from its deflections (degrees) and their polars.
    ///
    /// # Errors
    /// [`DecamberError::BadFlapTable`] when the table is empty, the counts
    /// differ, the deflections do not strictly increase (or are not
    /// finite), or a polar's alpha rows differ from the first one's.
    pub fn new(
        deflections: Vec<f64>,
        polars: Vec<volar_io::polar::PolarSet>,
    ) -> Result<Self, DecamberError> {
        FlapTableProblem::check(&deflections, &polars).map_err(DecamberError::BadFlapTable)?;
        Ok(Self {
            deflections,
            polars,
        })
    }

    /// The table's deflections, degrees.
    #[must_use]
    pub fn deflections(&self) -> &[f64] {
        &self.deflections
    }

    /// The polar at `deflection` (degrees): a table entry's own polar when
    /// it is one, else the row-by-row linear blend of the two around it.
    /// `None` outside the table.
    #[must_use]
    pub fn polar_at(&self, deflection: f64) -> Option<volar_io::polar::PolarSet> {
        let d = &self.deflections;
        if !(d[0]..=d[d.len() - 1]).contains(&deflection) {
            return None;
        }
        if let Some(k) = d.iter().position(|&x| x == deflection) {
            return Some(self.polars[k].clone());
        }
        let k = d.partition_point(|&x| x < deflection);
        let t = (deflection - d[k - 1]) / (d[k] - d[k - 1]);
        let (a, b) = (&self.polars[k - 1], &self.polars[k]);
        let mix = |x: &[f64], y: &[f64]| -> Vec<f64> {
            x.iter().zip(y).map(|(p, q)| p + t * (q - p)).collect()
        };
        Some(volar_io::polar::PolarSet {
            reynolds: a.reynolds + t * (b.reynolds - a.reynolds),
            mach: a.mach + t * (b.mach - a.mach),
            alpha: a.alpha.clone(),
            cl: mix(&a.cl, &b.cl),
            cd: mix(&a.cd, &b.cd),
            cm: mix(&a.cm, &b.cm),
        })
    }
}

/// Strip `strip`'s flap deflection (degrees) from control `control` at
/// the control values `delcon` (degrees): the control's gain on the
/// strip's vortex with the largest gain magnitude (a vortex aft of the
/// hinge, `DCONTROL`) times the control's value. Zero on a strip the
/// control does not move. On a `YDUPLICATE` image AVL stores the gain
/// as `-DCONTROL * SgnDup` (amake.f, SDUPL), so an image strip's value is
/// negated back: the deflection in its original side's sense (with
/// `SgnDup` +1 both sides read the same, with -1 opposite, as ailerons).
///
/// # Panics
/// If `strip` or `control` is out of range.
#[must_use]
pub fn strip_deflection(mesh: &Mesh, strip: usize, control: usize, delcon: &[f64]) -> f64 {
    let s = &mesh.strips[strip];
    let gain = mesh.vortices[s.first_vortex..s.first_vortex + s.n_vortices]
        .iter()
        .map(|v| v.control_gain[control])
        .fold(0.0_f64, |m, g| if g.abs() > m.abs() { g } else { m });
    let side = if mesh.surfaces[s.surface].reflected {
        -1.0
    } else {
        1.0
    };
    side * gain * delcon[control]
}

/// The strips' sections with control `control`'s flap table (T1040): each
/// strip the control moves gets the table's polar at its deflection
/// ([`strip_deflection`], [`FlapTable::polar_at`]) with the lattice's lift
/// slope ([`StripSection::on_lattice`]); every other strip keeps its entry
/// of `sections`.
///
/// # Errors
/// [`DecamberError::FlapOutside`] for the first moved strip whose
/// deflection lies outside the table, and [`StripSection::on_lattice`]'s
/// errors.
///
/// # Panics
/// If `sections` does not hold one entry per strip.
pub fn flapped_sections(
    mesh: &Mesh,
    sections: &[Option<StripSection>],
    control: usize,
    table: &FlapTable,
    delcon: &[f64],
) -> Result<Vec<Option<StripSection>>, DecamberError> {
    assert_eq!(sections.len(), mesh.strips.len(), "one section per strip");
    let moved = |j: usize| {
        let s = &mesh.strips[j];
        mesh.vortices[s.first_vortex..s.first_vortex + s.n_vortices]
            .iter()
            .any(|v| v.control_gain[control] != 0.0)
    };
    (0..mesh.strips.len())
        .map(|j| {
            if !moved(j) {
                return Ok(sections[j].clone());
            }
            let deflection = strip_deflection(mesh, j, control, delcon);
            let polar = table
                .polar_at(deflection)
                .ok_or(DecamberError::FlapOutside {
                    strip: j,
                    deflection,
                    range: (
                        table.deflections[0],
                        table.deflections[table.deflections.len() - 1],
                    ),
                })?;
            StripSection::on_lattice(polar, lattice_slope(mesh, j)).map(Some)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    /// [`super::lift_between`] is the difference of the two sections' lifts
    /// without its round-off: angles that differ in their last bits, as the
    /// two halves of a wing have them, get the same slope to 1e-13.
    #[test]
    fn the_lift_between_two_flap_deflections() {
        use super::{FlapTable, StripSection, lift_between, residuals};
        let polar = |cl: [f64; 5]| volar_io::polar::PolarSet {
            reynolds: 1e6,
            mach: 0.0,
            alpha: vec![-10.0, 0.0, 8.0, 12.0, 20.0],
            cl: cl.to_vec(),
            cd: vec![0.01; 5],
            cm: vec![0.0; 5],
        };
        let up = polar([-1.0, 0.0, 0.8, 1.1, 0.7]);
        let down = polar([-0.4, 0.61, 1.37, 1.52, 1.21]);
        let table = FlapTable::new(vec![0.0, 10.0], vec![up, down]).unwrap();
        let section =
            |flap: f64| StripSection::on_lattice(table.polar_at(flap).unwrap(), 5.8).unwrap();
        let beside = 1e-6;
        let (below, above) = (section(4.0 - beside), section(4.0 + beside));
        let slope =
            |cl: f64, delta: f64| lift_between(&below, &above, cl, delta).unwrap() / (2.0 * beside);
        for (cl, delta) in [
            (-0.5, 0.0),
            (0.3, 0.01),
            (0.9, -0.02),
            (1.2, 0.1),
            (1.0, -0.15),
        ] {
            let got = slope(cl, delta);
            // The plain difference over a longer way, whose error goes with
            // its square.
            let left = |flap: f64| residuals(&[cl], &[delta], &[Some(section(flap))]).unwrap()[0];
            let plain = |h: f64| (left(4.0 - h) - left(4.0 + h)) / (2.0 * h);
            let want = (4.0 * plain(1e-3) - plain(2e-3)) / 3.0;
            assert!((got - want).abs() < 1e-10, "{cl} {delta}: {got} {want}");
            assert!(got.abs() > 1e-4, "{got}");
            for bits in 1..8 {
                let near = f64::from_bits(cl.to_bits() + bits);
                let off = slope(near, delta) - got;
                assert!(off.abs() < 1e-13, "{cl} {delta} {bits}: {off:e}");
            }
        }
        // Between other rows of the two: a row's angle lies between them.
        let at = |s: &StripSection| (s.turned.alpha[2].to_radians() - s.curve.zero_lift) * 5.8;
        let middle = 0.5 * (at(&below) + at(&above));
        assert_eq!(lift_between(&below, &above, middle, 0.0), None);
        // Below the first row and above the last.
        assert_eq!(lift_between(&below, &above, -9.0, 0.0), None);
        assert_eq!(lift_between(&below, &above, 9.0, 0.0), None);
    }

    /// T3470: the angles of the messages: short, and never one that lies
    /// inside the range that it is said to be outside of.
    #[test]
    fn angles_outside_are_short_and_outside() {
        use super::{DecamberError, outside};
        for (x, range, want) in [
            (36.414_956_361_527_395, (-20.0, 36.0), "36.415"),
            (25.0, (0.0, 20.0), "25"),
            (-25.0, (0.0, 20.0), "-25"),
            (120.0, (0.0, 20.0), "120"),
            (36.000_04, (-20.0, 36.0), "36.00004"),
            (-20.000_000_012_3, (-20.0, 36.0), "-20.00000001"),
            (20.000_06, (0.0, 20.0), "20.0001"),
            (0.1 + 0.2, (0.0, 0.3), "0.30000000000000004"),
            (1e-20, (-1.0, 0.0), "0.00000000000000000001"),
            (f64::NAN, (-1.0, 0.0), "NaN"),
            (f64::INFINITY, (-1.0, 0.0), "inf"),
        ] {
            assert_eq!(outside(x, range), want);
        }
        let words = |alpha| {
            let (strip, range) = (3, (-20.0, 36.0));
            let error = DecamberError::OutsidePolar {
                strip,
                alpha,
                range,
            };
            error.to_string()
        };
        assert_eq!(
            words(36.414_956_361_527_395),
            "strip 4: effective alpha 36.415 deg is outside its polar's range -20 to 36 deg"
        );
        let (iterations, residual) = (200, 1.123_390_459_886_589_6);
        let error = DecamberError::NotConverged {
            iterations,
            residual,
            past: None,
        };
        let words = "decambering did not converge in 200 steps (largest residual 1.123e0)";
        assert_eq!(error.to_string(), words);
        for (above, side) in [(true, "above"), (false, "below")] {
            let error = DecamberError::NotConverged {
                iterations,
                residual,
                past: Some(PastEnd {
                    strip: 24,
                    above,
                    range: (-16.0, 24.5),
                }),
            };
            let more = format!(
                ": the nearest solution has strip 25 {side} its polar's range -16 to 24.5 deg"
            );
            assert_eq!(error.to_string(), format!("{words}{more}"));
        }
    }

    /// T3448: the deflection of a zero moment for a straight line, a curve, a
    /// moment that turns far off, and one that jumps over zero or never gets
    /// there, whose least moment the message names; a state's own error ends
    /// the search.
    #[test]
    fn zero_moments_are_found_or_named() {
        use super::{DecamberError, HELD, zero_moment};
        type Moment = fn(f64) -> f64;
        let solved: [(Moment, f64, f64, usize); 7] = [
            (|x| 0.3 - 0.1 * x, 0.0, 3.0, 3),
            (|x| 0.3 - 0.1 * x, 3.0, 3.0, 1),
            (|x| 0.3 - 0.1 * x, 4.0, 3.0, 2),
            (|x| 0.1 * x + 5.9, 0.0, -59.0, 3),
            (|x| (x - 7.0) / (10.0 + (x - 7.0).abs()), -20.0, 7.0, 20),
            (|x| (x + 11.0).powi(3) * 1e-3, 5.0, -11.0, 60),
            // Flat at the start, so that the line leads past the limit.
            (
                |x| {
                    if x < 20.0 {
                        1.0 - 1e-4 * x
                    } else {
                        2.996 - 0.0999 * x
                    }
                },
                0.0,
                29.99,
                12,
            ),
        ];
        for (k, (moment, guess, want, most)) in solved.into_iter().enumerate() {
            let mut calls = 0;
            let (x, state) = zero_moment(
                |x| {
                    calls += 1;
                    Ok((moment(x), x))
                },
                guess,
                None,
            )
            .unwrap();
            assert!((x - want).abs() < 2e-2, "{k}: {x}");
            assert!(state == x && moment(x).abs() <= HELD, "{k}: {x}");
            assert!(calls <= most, "{k}: {calls}");
        }
        type Left = (Moment, f64, f64, Option<[f64; 2]>);
        let left: [Left; 7] = [
            // A jump over zero at 5, from either side, and one the other way.
            (
                |x| if x < 5.0 { 0.205 } else { -0.095 } - 0.001 * x,
                -0.1,
                5.0,
                Some([0.2, -0.1]),
            ),
            (
                |x| if x < -5.0 { 0.195 } else { -0.105 } - 0.001 * x,
                -0.1,
                -5.0,
                Some([0.2, -0.1]),
            ),
            (
                |x| if x < 5.0 { -0.105 } else { 0.195 } + 0.001 * x,
                -0.1,
                5.0,
                Some([-0.1, 0.2]),
            ),
            // Never zero up to the limit, on one side or the other.
            (|x| 1.0 + 0.001 * x, 0.94, -60.0, None),
            (|x| 1.0 - 0.001 * x, 0.94, 60.0, None),
            // No change at all.
            (|_| 0.5, 0.5, 60.0, None),
            // Least at 0, where it stays above zero.
            (|x| 0.1 + x * x, 0.1, 0.0, None),
        ];
        for (moment, least, at, sides) in left {
            let found = zero_moment(|x| Ok((moment(x), ())), 0.0, None);
            let Err(DecamberError::MomentLeft {
                moment,
                deflection,
                table: None,
                jump,
            }) = found
            else {
                panic!("{found:?}");
            };
            assert!((moment - least).abs() < 1e-12, "{moment} {least}");
            assert!((deflection - at).abs() < 1e-9, "{deflection} {at}");
            assert_eq!(jump.is_some(), sides.is_some(), "{jump:?}");
            if let (Some((x, got)), Some(sides)) = (jump, sides) {
                assert!((x - at).abs() < 1e-9, "{x} {at}");
                for (a, b) in got.into_iter().zip(sides) {
                    assert!((a - b).abs() < 1e-12, "{got:?} {sides:?}");
                }
            }
        }
        let failed = zero_moment(
            |x| {
                if x < 0.0 {
                    Err(DecamberError::FlatLiftCurve)
                } else {
                    Ok((1.0, ()))
                }
            },
            0.5,
            None,
        );
        assert_eq!(failed, Err(DecamberError::FlatLiftCurve));
        let left = DecamberError::MomentLeft {
            moment: -0.1132,
            deflection: 7.0,
            table: None,
            jump: None,
        };
        assert_eq!(
            left.to_string(),
            "no deflection up to 60 deg holds the pitching moment at zero: Cm -0.1132 is left at \
             7.00 deg"
        );
        let jumps = DecamberError::MomentLeft {
            moment: 0.001,
            deflection: 3.0,
            table: Some((-10.0, 20.0)),
            jump: Some((-0.99, [0.0037, -0.0107])),
        };
        assert_eq!(
            jumps.to_string(),
            "no deflection of its flap table, -10 to 20 deg, holds the pitching moment at zero: \
             Cm jumps from 0.0037 to -0.0107 at -0.99 deg"
        );
    }

    /// T3502: a deflection without a solution is stepped back from, to one
    /// nearer the last that has one, three times in all; the error is then the
    /// first one's, and another kind of error ends the search at once.
    #[test]
    fn zero_moments_are_looked_for_nearer() {
        use super::{DecamberError, HELD, NEARER, zero_moment};
        // Without a solution below `edge`; the moment is zero at -0.6.
        let search = |edge: f64, other: bool| {
            let mut tried = Vec::new();
            let found = zero_moment(
                |x| {
                    tried.push(x);
                    match x < edge {
                        true if other => Err(DecamberError::FlatLiftCurve),
                        true => Err(DecamberError::NotConverged {
                            iterations: 1,
                            residual: x,
                            past: None,
                        }),
                        false => Ok((0.1 * (x + 0.6), x)),
                    }
                },
                0.0,
                None,
            );
            (found, tried)
        };
        let (found, tried) = search(-0.8, false);
        let (x, state) = found.unwrap();
        assert!((x + 0.6).abs() < 1e-7 && x == state && 0.1 * (x + 0.6).abs() <= HELD);
        assert_eq!(tried[..3], [0.0, -1.0, -0.5]);
        assert_eq!(tried.len(), 4);
        // The zero itself has no solution: three steps back, then the error of
        // the deflection that the line leads to.
        let (found, tried) = search(-0.55, false);
        let Err(DecamberError::NotConverged { residual, .. }) = found else {
            panic!("{found:?}")
        };
        assert_eq!(tried[..3], [0.0, -1.0, -0.5]);
        assert!((residual + 0.6).abs() < 1e-9, "{residual}");
        let back = tried.windows(2).filter(|w| w[0] < -0.55).count();
        assert_eq!((back, NEARER), (3, 3), "{tried:?}");
        // Nothing solves but the first.
        let (found, tried) = search(-1e-3, false);
        assert_eq!(tried, [0.0, -1.0, -0.5, -0.25, -0.125]);
        assert!(
            matches!(found, Err(DecamberError::NotConverged { residual, .. }) if residual == -1.0)
        );
        let (found, tried) = search(-0.8, true);
        assert_eq!(found, Err(DecamberError::FlatLiftCurve));
        assert_eq!(tried, [0.0, -1.0]);
    }

    /// T3452: inside a flap table's range the zero is found from any guess,
    /// also one outside it, at an end of it and in a range narrower than the
    /// first step; without one the end nearest to it is named; and no
    /// deflection outside the range is ever tried.
    /// T3524: a moment that jumps over zero, while the branch below the jump,
    /// which only a small step stays on, goes through it.
    #[test]
    fn zero_moments_are_followed_past_a_jump() {
        let search = |zero: f64| {
            let (mut last, mut calls) = (None::<f64>, 0);
            let found = zero_moment(
                |x| {
                    calls += 1;
                    let follows = last.is_some_and(|l| (l - x).abs() < 0.1);
                    let low = x < -1.19 || (follows && x < -0.85);
                    last = low.then_some(x);
                    let moment = if low {
                        -0.04 * (x - zero)
                    } else if x < -0.99 {
                        0.004 - 0.01 * (x + 0.99)
                    } else {
                        -0.01 - 0.04 * (x + 0.99)
                    };
                    Ok((moment, x))
                },
                -0.6,
                None,
            );
            (found, calls)
        };
        for zero in [-1.18, -1.15, -1.0, -0.9] {
            let (found, calls) = search(zero);
            let (x, state) = found.unwrap();
            assert!((x - zero).abs() < 1e-7 && x == state, "{zero}: {x}");
            assert!(calls < 100, "{zero}: {calls}");
        }
        // No branch near the jump has it: the least moment is named as before.
        let (found, calls) = search(-0.2);
        let error = found.unwrap_err();
        let DecamberError::MomentLeft {
            moment, deflection, ..
        } = error
        else {
            panic!("{error:?}")
        };
        assert!((moment - 0.004).abs() < 1e-9, "{moment}");
        assert!((deflection + 0.99).abs() < 1e-9, "{deflection}");
        assert!(calls < 100, "{calls}");
    }

    #[test]
    fn zero_moments_stay_in_the_flap_table() {
        let line = |zero: f64| move |x: f64| 0.1 * (zero - x);
        for (range, zero, guess) in [
            ((-20.0, 20.0), 12.0, 0.0),
            ((0.0, 20.0), 12.0, 0.0),
            ((0.0, 20.0), 20.0, 0.0),
            ((0.0, 20.0), 0.0, 30.0),
            ((5.0, 20.0), 7.0, 0.0),
            ((-20.0, -5.0), -19.5, 3.0),
            ((1.0, 1.5), 1.25, 1.2),
            ((0.0, 20.0), 23.0, 0.0),
            ((0.0, 20.0), -4.0, 0.0),
            ((0.0, 20.0), -4.0, 20.0),
        ] {
            let moment = line(zero);
            let at = |x: f64| {
                assert!((range.0..=range.1).contains(&x), "{range:?}: {x}");
                Ok((moment(x), x))
            };
            let found = zero_moment(at, guess, Some(range));
            let near = zero.max(range.0).min(range.1);
            if near == zero {
                let (x, state) = found.unwrap();
                assert!((x - zero).abs() < 1e-7 && x == state, "{range:?}: {x}");
                continue;
            }
            let left = DecamberError::MomentLeft {
                moment: moment(near),
                deflection: near,
                table: Some(range),
                jump: None,
            };
            assert_eq!(found.unwrap_err(), left);
        }
        let left = DecamberError::MomentLeft {
            moment: 0.25,
            deflection: 20.0,
            table: Some((-10.0, 20.0)),
            jump: None,
        };
        assert_eq!(
            left.to_string(),
            "no deflection of its flap table, -10 to 20 deg, holds the pitching moment at zero: \
             Cm 0.2500 is left at 20.00 deg"
        );
    }

    use super::*;
    use crate::exec::Prepared;
    use volar_testdata::runs_dir;

    /// T1585, T1591: on plane, bd (with a body) and b737 every unit
    /// circulation of the blocked substitution is within 1e-12 of its
    /// solution's peak of the one solved alone and refined, and so is the
    /// sensitivity matrix; any number of threads gives the same bits.
    #[test]
    fn blocked_solutions_equal_refined_ones() {
        for name in ["plane.avl", "bd.avl", "b737.avl"] {
            let case = volar_io::case::load(&runs_dir().join(name)).unwrap();
            let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
            let h = &case.avl.header;
            let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
            let got = prep.strip_camber(&mesh).unwrap();
            for threads in 1..=3 {
                let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
                let other = pool.build().unwrap();
                let other = other.install(|| prep.strip_camber(&mesh).unwrap());
                assert!(got == other, "{name}: {threads} threads");
            }

            let bodies = prep.body_velocities();
            let rhs = StripCamber::rhs(&mesh, prep.aic(), h.xyz_ref, bodies);
            assert_eq!(rhs.len(), UNITS * mesh.strips.len());
            let refined: Vec<Vec<f64>> = rhs
                .iter()
                .map(|b| crate::unit::solve_refined(prep.lu(), prep.aic(), b).unwrap())
                .collect();
            for (k, want) in refined.iter().enumerate() {
                let g = &got.unit_gamma(k / UNITS)[k % UNITS];
                let peak = want.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
                for (i, (a, b)) in g.iter().zip(want).enumerate() {
                    assert!(
                        (a - b).abs() <= 1e-12 * peak,
                        "{name} solution {k} vortex {i}: {a} vs {b} (peak {peak})"
                    );
                }
            }
            let mut it = refined.into_iter();
            let refined = StripCamber {
                units: (0..mesh.strips.len())
                    .map(|_| std::array::from_fn(|_| it.next().unwrap()))
                    .collect(),
            };
            let v = crate::vinfab(0.07, 0.03).v;
            let w = Vec3::new(0.01, -0.02, 0.015);
            let (a, b) = (got.matrix(&mesh, v, w), refined.matrix(&mesh, v, w));
            let peak = b.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
            assert!(peak > 1.0, "{name}: {peak}");
            for (a, b) in a.iter().flatten().zip(b.iter().flatten()) {
                assert!((a - b).abs() <= 1e-12 * peak, "{name}: {a} vs {b}");
            }
        }
    }

    /// Factors of another matrix size are refused.
    #[test]
    fn a_factorization_of_another_size_is_refused() {
        let lu = Lu::from_rows(2, &[2.0, 0.0, 0.0, 4.0]).unwrap();
        let solved = solve_block(&lu, &[vec![2.0, 2.0], vec![4.0, -4.0]]).unwrap();
        assert_eq!(solved, [[1.0, 0.5], [2.0, -1.0]]);
        assert_eq!(
            solve_block(&lu, &[]).err(),
            solve_block(&lu, &[vec![]]).err()
        );
        assert!(matches!(
            solve_block(&lu, &[vec![1.0; 3]]),
            Err(LuError::RhsLength {
                expected: 2,
                got: 3
            })
        ));
    }
}
