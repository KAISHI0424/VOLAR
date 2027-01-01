//! The linear state-space system of AVL's eigenmode analysis (`SYSMAT`):
//! the matrices A and B and the residual vector R of the 12 rigid-body
//! states about a trimmed run case, from its mass, inertia, flight
//! condition and the aerodynamic derivatives of the solve.
//!
//! The states are ordered as AVL orders them (`AINDEX.INC`): u, w, q,
//! theta, v, p, r, phi, x, y, z, psi. Velocities and rates are in AVL's
//! geometry axes (x aft, y right, z up), as AVL keeps them; `SYSSHO` flips
//! the signs of u, w, p, r, x and z only when it prints them.

use crate::autil::{Mat3, m3inv, rateki3, rotens3};
use volar_math::Portable;

/// Number of states (`NSYS`, `JETOT`).
pub const NSYS: usize = 12;

/// State indices (0-based) in AVL's order (`JEU` ... `JEPS`).
pub mod je {
    /// Forward speed perturbation (`JEU`).
    pub const U: usize = 0;
    /// Vertical speed (`JEW`).
    pub const W: usize = 1;
    /// Pitch rate (`JEQ`).
    pub const Q: usize = 2;
    /// Pitch angle (`JETH`).
    pub const TH: usize = 3;
    /// Side speed (`JEV`).
    pub const V: usize = 4;
    /// Roll rate (`JEP`).
    pub const P: usize = 5;
    /// Yaw rate (`JER`).
    pub const R: usize = 6;
    /// Bank angle (`JEPH`).
    pub const PH: usize = 7;
    /// Earth x position (`JEX`).
    pub const X: usize = 8;
    /// Earth y position (`JEY`).
    pub const Y: usize = 9;
    /// Earth z position (`JEZ`).
    pub const Z: usize = 10;
    /// Heading angle (`JEPS`).
    pub const PS: usize = 11;
}

/// Run-case parameter indices (0-based) of AVL's `PARVAL` (`IPALFA` ...).
pub mod ip {
    /// `IPALFA`: angle of attack, degrees.
    pub const ALFA: usize = 0;
    /// `IPBETA`: sideslip angle, degrees.
    pub const BETA: usize = 1;
    /// `IPROTX`: first of the rates `pb/2V`, `qc/2V`, `rb/2V`.
    pub const ROTX: usize = 2;
    /// `IPCL`: lift coefficient (EXEC stores the trimmed CL here).
    pub const CL: usize = 5;
    /// `IPCD0`: the drag coefficient added to the solve's (`CDREF`).
    pub const CD0: usize = 6;
    /// `IPPHI`: bank angle, degrees.
    pub const PHI: usize = 7;
    /// `IPTHE`: elevation angle, degrees.
    pub const THE: usize = 8;
    /// `IPPSI`: heading angle, degrees.
    pub const PSI: usize = 9;
    /// `IPVEE`: speed.
    pub const VEE: usize = 11;
    /// `IPRHO`: air density.
    pub const RHO: usize = 12;
    /// `IPGEE`: gravity.
    pub const GEE: usize = 13;
    /// Turn radius (`IPRAD`).
    pub const RAD: usize = 14;
    /// `IPXCG`: first of the CG's (and reference point's) `X`, `Y`, `Z`.
    pub const XCG: usize = 16;
    /// CG z (`IPZCG`).
    pub const ZCG: usize = 18;
    /// `IPMASS`: mass.
    pub const MASS: usize = 19;
    /// `IPIXX`: first of `Ixx`, `Iyy`, `Izz`, `Ixy`, `Iyz`, `Izx`.
    pub const IXX: usize = 20;
    /// `IPCLA`: extra `dCL/dalpha`.
    pub const CLA: usize = 26;
    /// `IPCLU`: extra `dCL/du`.
    pub const CLU: usize = 27;
    /// `IPCMA`: extra `dCm/dalpha`.
    pub const CMA: usize = 28;
    /// `IPCMU`: extra `dCm/du`.
    pub const CMU: usize = 29;
    /// `IPTOT`: number of parameters.
    pub const TOT: usize = 30;
}

/// What `SYSMAT` reads: the run case's parameters, the reference values,
/// the apparent mass and inertia for unit density (`AMASS`, `AINER`), the
/// flow and the body-axis force and moment totals with their derivatives
/// with respect to `VINF(1:3)`, `WROT(1:3)` (`_U`) and the controls (`_D`).
#[derive(Debug, Clone, PartialEq)]
pub struct SysInputs {
    /// `PARVAL(1..IPTOT, IR)`.
    pub parval: [f64; ip::TOT],
    /// `UNITL`.
    pub unitl: f64,
    /// `SREF`, `CREF`, `BREF`.
    pub sref: f64,
    /// `CREF`.
    pub cref: f64,
    /// `BREF`.
    pub bref: f64,
    /// `AMASS(k, l)`.
    pub amass: Mat3,
    /// `AINER(k, l)`.
    pub ainer: Mat3,
    /// `VINF(1:3)`.
    pub vinf: [f64; 3],
    /// `WROT(1:3)`.
    pub wrot: [f64; 3],
    /// `CFTOT(1:3)`.
    pub cftot: [f64; 3],
    /// `CMTOT(1:3)`.
    pub cmtot: [f64; 3],
    /// `CFTOT_U(1:3, iu)` as `cftot_u[iu]`.
    pub cftot_u: [[f64; 3]; 6],
    /// `CMTOT_U(1:3, iu)` as `cmtot_u[iu]`.
    pub cmtot_u: [[f64; 3]; 6],
    /// `CFTOT_D(1:3, n)` as `cftot_d[n]`.
    pub cftot_d: Vec<[f64; 3]>,
    /// `CMTOT_D(1:3, n)` as `cmtot_d[n]`.
    pub cmtot_d: Vec<[f64; 3]>,
}

impl SysInputs {
    /// The inputs of the same airplane in the same motion with its CG, and
    /// so AVL's reference point, moved by `d` (T1242; the length unit of
    /// the `.avl` file). A VOLAR addition: what a new solve about the moved
    /// point gives, to rounding, without one.
    ///
    /// - The air meets the new CG at `VINF + d x WROT`; with no rotation
    ///   that is `VINF` itself.
    /// - The forces and their derivatives by `VINF` are the same; those by
    ///   `WROT` change by the velocity the rotation gives the old point.
    ///   The run case's `CDo` pushes at the CG, wherever it is.
    /// - The moments and their derivatives change by `-d x` the forces
    ///   without `CDo`.
    /// - The mass and the inertias (about the CG) are the same, and so are
    ///   `AMASS` and `AINER`: AVL takes the apparent inertia about the
    ///   `.avl` file's origin, not about the CG.
    #[must_use]
    #[allow(clippy::needless_range_loop)]
    pub fn with_cg_moved(&self, d: [f64; 3]) -> Self {
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let refs = [self.bref, self.cref, self.bref];
        let cd0 = self.parval[ip::CD0];
        // `CDREF`'s force and its derivatives by `VINF` (AERO).
        let drag = |v: [f64; 3]| {
            let vmag = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let f = v.map(|x| cd0 * x * vmag);
            let f_v: [[f64; 3]; 3] = std::array::from_fn(|u| {
                std::array::from_fn(|l| {
                    let diagonal = if l == u { cd0 * vmag } else { 0.0 };
                    diagonal + cd0 * v[l] * v[u] / vmag
                })
            });
            (f, f_v)
        };
        let shift = d.iter().any(|x| *x != 0.0);
        let mut out = self.clone();
        if !shift {
            return out;
        }
        for (k, x) in d.iter().enumerate() {
            out.parval[ip::XCG + k] += x;
            out.vinf[k] += cross(d, self.wrot)[k];
        }
        let (f, f_v) = drag(self.vinf);
        let (new_f, new_f_v) = drag(out.vinf);
        let moment = |cm: [f64; 3], cf: [f64; 3]| {
            let c = cross(d, cf);
            std::array::from_fn(|k| cm[k] - c[k] / refs[k])
        };
        // Without `CDREF`, about the old point.
        let cf: [f64; 3] = std::array::from_fn(|k| self.cftot[k] - f[k]);
        let mut cf_u = self.cftot_u;
        for u in 0..3 {
            for k in 0..3 {
                cf_u[u][k] -= f_v[u][k];
            }
        }
        let mut cm_u = self.cmtot_u;
        for u in 0..3 {
            let mut e = [0.0; 3];
            e[u] = 1.0;
            let v = cross(d, e);
            for j in 0..3 {
                for k in 0..3 {
                    cf_u[3 + u][k] -= cf_u[j][k] * v[j];
                    cm_u[3 + u][k] -= self.cmtot_u[j][k] * v[j];
                }
            }
        }
        out.cftot = std::array::from_fn(|k| cf[k] + new_f[k]);
        out.cmtot = moment(self.cmtot, cf);
        for u in 0..6 {
            out.cmtot_u[u] = moment(cm_u[u], cf_u[u]);
            out.cftot_u[u] = cf_u[u];
        }
        for u in 0..3 {
            for k in 0..3 {
                out.cftot_u[u][k] += new_f_v[u][k];
            }
        }
        for (cm, cf) in out.cmtot_d.iter_mut().zip(&self.cftot_d) {
            *cm = moment(*cm, *cf);
        }
        out
    }

    /// These inputs with the moments `cm` (T1242), as if trimmed back to
    /// them by a couple with no force, growing with the speed squared as a
    /// control's does. A VOLAR addition.
    #[must_use]
    pub fn with_moments_held(&self, cm: [f64; 3]) -> Self {
        let mut out = self.clone();
        let v = self.vinf;
        let vsq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
        out.cmtot = cm;
        for (k, (held, own)) in cm.iter().zip(&self.cmtot).enumerate() {
            let couple = held - own;
            for (cm_u, v) in out.cmtot_u.iter_mut().zip(v) {
                cm_u[k] += 2.0 * couple * v / vsq;
            }
        }
        out
    }
}

/// The state-space system: `a[i][j]` is `ASYS(i+1, j+1)`, `b[i][n]` is
/// `BSYS(i+1, n+1)`, `r[i]` is `RSYS(i+1)`.
#[derive(Debug, Clone, PartialEq)]
pub struct StateSpace {
    /// `ASYS`.
    pub a: [[f64; NSYS]; NSYS],
    /// `BSYS`, one row per state.
    pub b: Vec<Vec<f64>>,
    /// `RSYS`.
    pub r: [f64; NSYS],
}

/// A parameter `SYSMAT` refuses to work without, in the order AVL checks
/// (and prints) them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// "** Zero Velocity.  Specify with run file or M menu"
    Velocity,
    /// "** Zero Mass.  Specify with mass file or M menu"
    Mass,
    /// "** Zero Ixx.  Specify with mass file or M menu"
    Ixx,
    /// "** Zero Iyy.  Specify with mass file or M menu"
    Iyy,
    /// "** Zero Izz.  Specify with mass file or M menu"
    Izz,
}

impl Missing {
    /// The line AVL prints for it.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::Velocity => "** Zero Velocity.  Specify with run file or M menu",
            Self::Mass => "** Zero Mass.  Specify with mass file or M menu",
            Self::Ixx => "** Zero Ixx.  Specify with mass file or M menu",
            Self::Iyy => "** Zero Iyy.  Specify with mass file or M menu",
            Self::Izz => "** Zero Izz.  Specify with mass file or M menu",
        }
    }
}

/// The parameters of `missing` in a sentence: "the mass, Ixx and Iyy must be
/// above 0".
pub(crate) fn not_positive(missing: &[Missing]) -> String {
    let names: Vec<&str> = missing
        .iter()
        .map(|m| match m {
            Missing::Velocity => "velocity",
            Missing::Mass => "mass",
            Missing::Ixx => "Ixx",
            Missing::Iyy => "Iyy",
            Missing::Izz => "Izz",
        })
        .collect();
    match names.split_last() {
        Some((last, first)) if !first.is_empty() => {
            format!("the {} and {last} must be above 0", first.join(", "))
        }
        _ => format!("the {} must be above 0", names.concat()),
    }
}

/// What `SYSMAT` and `APPMAT` print when they refuse run case `ir` (from
/// 1): a blank line and the message of each missing parameter, then a
/// blank line and "Eigenmodes not computed for run case" with the number
/// 12 wide (list-directed). AVL's MODE menu then goes on with the matrices
/// it already held (`S` prints them, `N` takes their eigenvalues).
// Ported from AVL 3.52 amode.f: SYSMAT (LTERR messages)
pub fn refusal_text(ir: usize, missing: &[Missing]) -> String {
    let mut out = String::new();
    for m in missing {
        out.push_str("\n ");
        out.push_str(m.message());
        out.push('\n');
    }
    out.push_str(&format!(
        "\n Eigenmodes not computed for run case{ir:>12}\n"
    ));
    out
}

/// SYSMAT's scales and mass terms: the refusals, `QS`, `ROT`, the
/// dimensional references and the real plus apparent mass and inertia
/// tensors with their inverses.
struct Inertia {
    brefd: f64,
    crefd: f64,
    qs: f64,
    rot: f64,
    mamat: Mat3,
    rimat: Mat3,
    mainv: Mat3,
    riinv: Mat3,
}

// Ported from AVL 3.52 amode.f: SYSMAT (refusals, scales, mass tensors)
#[allow(clippy::needless_range_loop)]
fn inertia(inp: &SysInputs) -> Result<Inertia, Vec<Missing>> {
    let pv = &inp.parval;
    let rho = pv[ip::RHO];
    let vee = pv[ip::VEE];
    let rmass = pv[ip::MASS];
    let (ixx, iyy, izz) = (pv[ip::IXX], pv[ip::IXX + 1], pv[ip::IXX + 2]);
    let (ixy, iyz, izx) = (pv[ip::IXX + 3], pv[ip::IXX + 4], pv[ip::IXX + 5]);
    let riner = [[ixx, ixy, izx], [ixy, iyy, iyz], [izx, iyz, izz]];

    let mut missing = Vec::new();
    if vee <= 0.0 {
        missing.push(Missing::Velocity);
    }
    if rmass <= 0.0 {
        missing.push(Missing::Mass);
    }
    for (v, m) in [
        (ixx, Missing::Ixx),
        (iyy, Missing::Iyy),
        (izz, Missing::Izz),
    ] {
        if v <= 0.0 {
            missing.push(m);
        }
    }
    if !missing.is_empty() {
        return Err(missing);
    }

    let unitl = inp.unitl;
    let srefd = inp.sref * (unitl * unitl);
    let brefd = inp.bref * unitl;
    let crefd = inp.cref * unitl;
    let qs = 0.5 * rho * (vee * vee) * srefd;
    let rot = vee / unitl;

    // Mass and inertia tensors, real plus apparent.
    let mut mamat = [[0.0; 3]; 3];
    let mut rimat = [[0.0; 3]; 3];
    for k in 0..3 {
        for l in 0..3 {
            mamat[k][l] = inp.amass[k][l] * rho;
        }
        mamat[k][k] += rmass;
        for l in 0..3 {
            rimat[k][l] = riner[k][l] + inp.ainer[k][l] * rho;
        }
    }
    let mainv = m3inv(&mamat);
    let riinv = m3inv(&rimat);
    Ok(Inertia {
        brefd,
        crefd,
        qs,
        rot,
        mamat,
        rimat,
        mainv,
        riinv,
    })
}

/// The change of SYSMAT's A per unit change of one force or moment
/// derivative (`CFTOT_U(axis, component)` or `CMTOT_U`), built directly:
/// A is linear in each, through `m^-1 QS` (forces) or `I^-1 QS Lref`
/// (moments), divided by `V` for the velocity components and by `V/Lunit`
/// for the rates.
///
/// # Errors
/// As [`sysmat`].
pub fn derivative_pattern(
    inp: &SysInputs,
    moment: bool,
    axis: usize,
    component: usize,
) -> Result<[[f64; NSYS]; NSYS], Vec<Missing>> {
    let t = inertia(inp)?;
    let mut a = [[0.0; NSYS]; NSYS];
    for (i, j, x) in pattern_entries(&t, inp.parval[ip::VEE], moment, axis, component) {
        a[i][j] = x;
    }
    Ok(a)
}

/// The three entries `(row, column, value)` of one [`derivative_pattern`]
/// that can be nonzero (one column, three rows; an off-diagonal one is
/// zero when the mass or inertia tensor is diagonal).
pub type PatternEntries = [(usize, usize, f64); 3];

/// The three entries `(row, column, value)` of [`derivative_pattern`] for
/// each `(moment, axis, component)` of `derivatives`, from one set of mass
/// and inertia tensors: the rest of each pattern is zero.
///
/// # Errors
/// As [`sysmat`].
pub fn derivative_entries(
    inp: &SysInputs,
    derivatives: &[(bool, usize, usize)],
) -> Result<Vec<PatternEntries>, Vec<Missing>> {
    let t = inertia(inp)?;
    let vee = inp.parval[ip::VEE];
    Ok(derivatives
        .iter()
        .map(|&(moment, axis, component)| pattern_entries(&t, vee, moment, axis, component))
        .collect())
}

/// The change of a column of SYSMAT's B per unit of that control's
/// force or moment derivative (`CFTOT_D(axis, n)` or `CMTOT_D`): three
/// `(row, value)` entries, the same for every control `n` (B is linear in
/// them, through `m^-1 QS` or `I^-1 QS Lref`).
///
/// # Errors
/// As [`sysmat`].
pub fn control_entries(
    inp: &SysInputs,
    moment: bool,
    axis: usize,
) -> Result<[(usize, f64); 3], Vec<Missing>> {
    let t = inertia(inp)?;
    let rows = if moment {
        [je::P, je::Q, je::R]
    } else {
        [je::U, je::V, je::W]
    };
    Ok(std::array::from_fn(|k| {
        let per_unit = if moment {
            let lref = if axis == 1 { t.crefd } else { t.brefd };
            t.riinv[k][axis] * t.qs * lref
        } else {
            t.mainv[k][axis] * t.qs
        };
        (rows[k], per_unit)
    }))
}

fn pattern_entries(
    t: &Inertia,
    vee: f64,
    moment: bool,
    axis: usize,
    component: usize,
) -> PatternEntries {
    let cols = [je::U, je::V, je::W, je::P, je::Q, je::R];
    let rows = if moment {
        [je::P, je::Q, je::R]
    } else {
        [je::U, je::V, je::W]
    };
    let scale = if component < 3 {
        -1.0 / vee
    } else {
        1.0 / t.rot
    };
    std::array::from_fn(|k| {
        let per_unit = if moment {
            let lref = if axis == 1 { t.crefd } else { t.brefd };
            t.riinv[k][axis] * t.qs * lref
        } else {
            t.mainv[k][axis] * t.qs
        };
        (rows[k], cols[component], per_unit * scale)
    })
}

/// The state-space system of a run case, as AVL's `SYSMAT` builds it
/// (apparent mass and inertia added to the real ones, times the density).
///
/// # Errors
/// Every missing parameter (speed, mass or a principal inertia not
/// positive), in AVL's order; AVL then computes no eigenmodes.
// Ported from AVL 3.52 amode.f: SYSMAT
// Index loops kept as in the Fortran, so the port reads line by line.
#[allow(clippy::needless_range_loop, clippy::too_many_lines)]
pub fn sysmat(inp: &SysInputs) -> Result<StateSpace, Vec<Missing>> {
    let pv = &inp.parval;
    let pi = 4.0 * 1.0f64.patan();
    let dtr = pi / 180.0;
    let gee = pv[ip::GEE];
    let vee = pv[ip::VEE];
    let (phi, the, psi) = (pv[ip::PHI], pv[ip::THE], pv[ip::PSI]);
    let dcl_u = pv[ip::CLU];
    let dcm_u = pv[ip::CMU];
    let dcl_a = pv[ip::CLA];
    let dcm_a = pv[ip::CMA];
    let Inertia {
        brefd,
        crefd,
        qs,
        rot,
        mamat,
        rimat,
        mainv,
        riinv,
    } = inertia(inp)?;

    let (vinf, wrot) = (inp.vinf, inp.wrot);
    let mut p = [0.0; 3];
    let mut p_u = [[0.0; 6]; 3];
    let mut h = [0.0; 3];
    let mut h_u = [[0.0; 6]; 3];
    for k in 0..3 {
        p[k] = -(mamat[k][0] * vinf[0] + mamat[k][1] * vinf[1] + mamat[k][2] * vinf[2]) * vee;
        for l in 0..3 {
            p_u[k][l] = -mamat[k][l] * vee;
        }
        h[k] = (rimat[k][0] * wrot[0] + rimat[k][1] * wrot[1] + rimat[k][2] * wrot[2]) * rot;
        for l in 0..3 {
            h_u[k][3 + l] = rimat[k][l] * rot;
        }
    }

    // W x P and W x H with their derivatives (ICRS, JCRS).
    const ICRS: [usize; 3] = [1, 2, 0];
    const JCRS: [usize; 3] = [2, 0, 1];
    let mut wxp = [0.0; 3];
    let mut wxh = [0.0; 3];
    let mut wxp_u = [[0.0; 6]; 3];
    let mut wxh_u = [[0.0; 6]; 3];
    for k in 0..3 {
        let (i, j) = (ICRS[k], JCRS[k]);
        wxp[k] = (wrot[i] * p[j] - wrot[j] * p[i]) * rot;
        wxh[k] = (wrot[i] * h[j] - wrot[j] * h[i]) * rot;
        for iu in 0..3 {
            wxp_u[k][iu] = (wrot[i] * p_u[j][iu] - wrot[j] * p_u[i][iu]) * rot;
        }
        wxp_u[k][i + 3] += p[j] * rot;
        wxp_u[k][j + 3] -= p[i] * rot;
        for iu in 3..6 {
            wxh_u[k][iu] = (wrot[i] * h_u[j][iu] - wrot[j] * h_u[i][iu]) * rot;
        }
        wxh_u[k][i + 3] += h[j] * rot;
        wxh_u[k][j + 3] -= h[i] * rot;
    }

    // m^-1 F, I^-1 M, m^-1 (W x P), I^-1 (W x H).
    let nc = inp.cftot_d.len();
    let mut mif = [0.0; 3];
    let mut rim = [0.0; 3];
    let mut prf = [0.0; 3];
    let mut prm = [0.0; 3];
    let mut mif_u = [[0.0; 6]; 3];
    let mut rim_u = [[0.0; 6]; 3];
    let mut prf_u = [[0.0; 6]; 3];
    let mut prm_u = [[0.0; 6]; 3];
    let mut mif_d = vec![[0.0; 3]; nc];
    let mut rim_d = vec![[0.0; 3]; nc];
    let force = |m: &Mat3, k: usize, c: &[f64; 3]| {
        m[k][0] * c[0] * qs + m[k][1] * c[1] * qs + m[k][2] * c[2] * qs
    };
    let moment = |m: &Mat3, k: usize, c: &[f64; 3]| {
        m[k][0] * c[0] * qs * brefd + m[k][1] * c[1] * qs * crefd + m[k][2] * c[2] * qs * brefd
    };
    for k in 0..3 {
        mif[k] = force(&mainv, k, &inp.cftot);
        rim[k] = moment(&riinv, k, &inp.cmtot);
        prf[k] = mainv[k][0] * wxp[0] + mainv[k][1] * wxp[1] + mainv[k][2] * wxp[2];
        prm[k] = riinv[k][0] * wxh[0] + riinv[k][1] * wxh[1] + riinv[k][2] * wxh[2];
        for iu in 0..6 {
            mif_u[k][iu] = force(&mainv, k, &inp.cftot_u[iu]);
            rim_u[k][iu] = moment(&riinv, k, &inp.cmtot_u[iu]);
            prf_u[k][iu] = mainv[k][0] * wxp_u[0][iu]
                + mainv[k][1] * wxp_u[1][iu]
                + mainv[k][2] * wxp_u[2][iu];
            prm_u[k][iu] = riinv[k][0] * wxh_u[0][iu]
                + riinv[k][1] * wxh_u[1][iu]
                + riinv[k][2] * wxh_u[2][iu];
        }
        for n in 0..nc {
            mif_d[n][k] = force(&mainv, k, &inp.cftot_d[n]);
            rim_d[n][k] = moment(&riinv, k, &inp.cmtot_d[n]);
        }
        // Extra derivatives from the run case (viscous or Mach effects).
        mif_u[k][0] -= mainv[k][2] * dcl_u * qs;
        rim_u[k][0] -= riinv[k][1] * dcm_u * qs * crefd;
        mif_u[k][2] += mainv[k][2] * dcl_a * qs;
        rim_u[k][2] += riinv[k][1] * dcm_a * qs * crefd;
    }

    let ang = [phi * dtr, the * dtr, psi * dtr];
    let (tt, tt_ang) = rotens3(ang);
    let (rt, rt_ang) = rateki3(ang);

    let mut a = [[0.0; NSYS]; NSYS];
    let mut b = vec![vec![0.0; nc]; NSYS];
    let mut r = [0.0; NSYS];

    // Accelerations: x, y, z, then the angular ones about x, y, z.
    let rows = [je::U, je::V, je::W];
    for k in 0..3 {
        let ieq = rows[k];
        r[ieq] = mif[k] - prf[k] - gee * tt[2][k];
        a[ieq][je::U] = -(mif_u[k][0] - prf_u[k][0]) / vee;
        a[ieq][je::V] = -(mif_u[k][1] - prf_u[k][1]) / vee;
        a[ieq][je::W] = -(mif_u[k][2] - prf_u[k][2]) / vee;
        a[ieq][je::P] = (mif_u[k][3] - prf_u[k][3]) / rot;
        a[ieq][je::Q] = (mif_u[k][4] - prf_u[k][4]) / rot;
        a[ieq][je::R] = (mif_u[k][5] - prf_u[k][5]) / rot;
        a[ieq][je::PH] = -gee * tt_ang[2][k][0];
        a[ieq][je::TH] = -gee * tt_ang[2][k][1];
        a[ieq][je::PS] = -gee * tt_ang[2][k][2];
        for n in 0..nc {
            b[ieq][n] = mif_d[n][k];
        }
    }
    let rows = [je::P, je::Q, je::R];
    for k in 0..3 {
        let ieq = rows[k];
        r[ieq] = rim[k] - prm[k];
        a[ieq][je::U] = -(rim_u[k][0] - prm_u[k][0]) / vee;
        a[ieq][je::V] = -(rim_u[k][1] - prm_u[k][1]) / vee;
        a[ieq][je::W] = -(rim_u[k][2] - prm_u[k][2]) / vee;
        a[ieq][je::P] = (rim_u[k][3] - prm_u[k][3]) / rot;
        a[ieq][je::Q] = (rim_u[k][4] - prm_u[k][4]) / rot;
        a[ieq][je::R] = (rim_u[k][5] - prm_u[k][5]) / rot;
        for n in 0..nc {
            b[ieq][n] = rim_d[n][k];
        }
    }

    // Euler-angle rates.
    let rows = [je::PH, je::TH, je::PS];
    let ang_cols = [je::PH, je::TH, je::PS];
    for k in 0..3 {
        let ieq = rows[k];
        r[ieq] = rot * (rt[k][0] * wrot[0] + rt[k][1] * wrot[1] + rt[k][2] * wrot[2]);
        a[ieq][je::P] = rt[k][0];
        a[ieq][je::Q] = rt[k][1];
        a[ieq][je::R] = rt[k][2];
        for (m, &col) in ang_cols.iter().enumerate() {
            a[ieq][col] = rot
                * (rt_ang[k][0][m] * wrot[0]
                    + rt_ang[k][1][m] * wrot[1]
                    + rt_ang[k][2][m] * wrot[2]);
        }
    }

    // Earth-axis velocities.
    let rows = [je::X, je::Y, je::Z];
    for k in 0..3 {
        let ieq = rows[k];
        r[ieq] = -(tt[k][0] * vinf[0] + tt[k][1] * vinf[1] + tt[k][2] * vinf[2]) * vee;
        a[ieq][je::U] = tt[k][0];
        a[ieq][je::V] = tt[k][1];
        a[ieq][je::W] = tt[k][2];
        for (m, &col) in ang_cols.iter().enumerate() {
            a[ieq][col] = -(tt_ang[k][0][m] * vinf[0]
                + tt_ang[k][1][m] * vinf[1]
                + tt_ang[k][2][m] * vinf[2])
                * vee;
        }
    }

    Ok(StateSpace { a, b, r })
}

/// The state-space system of a run case by Etkin's approximate
/// expressions, as AVL's `APPMAT` (the MODE menu's `SC` command) builds
/// it: the longitudinal and lateral equations decoupled, principal
/// inertias only, no apparent mass.
///
/// AVL does not clear `RSYS` here: only the psi, x, y and z rows get a
/// residual, and the other rows keep what the array held before (in AVL's
/// MODE menu, the residuals of the last `S` command). `r_before` is that
/// array.
///
/// # Errors
/// Every missing parameter, in AVL's order (as [`sysmat`]).
// Ported from AVL 3.52 amode.f: APPMAT
// Index loops kept as in the Fortran, so the port reads line by line.
#[allow(clippy::needless_range_loop)]
pub fn appmat(inp: &SysInputs, r_before: [f64; NSYS]) -> Result<StateSpace, Vec<Missing>> {
    let pv = &inp.parval;
    let pi = 4.0 * 1.0f64.patan();
    let dtr = pi / 180.0;
    let gee = pv[ip::GEE];
    let rho = pv[ip::RHO];
    let vee = pv[ip::VEE];
    let (phi, the, psi) = (pv[ip::PHI], pv[ip::THE], pv[ip::PSI]);
    let rmass = pv[ip::MASS];
    let (rinxx, rinyy, rinzz) = (pv[ip::IXX], pv[ip::IXX + 1], pv[ip::IXX + 2]);

    let mut missing = Vec::new();
    if vee <= 0.0 {
        missing.push(Missing::Velocity);
    }
    if rmass <= 0.0 {
        missing.push(Missing::Mass);
    }
    for (v, m) in [
        (rinxx, Missing::Ixx),
        (rinyy, Missing::Iyy),
        (rinzz, Missing::Izz),
    ] {
        if v <= 0.0 {
            missing.push(m);
        }
    }
    if !missing.is_empty() {
        return Err(missing);
    }

    let unitl = inp.unitl;
    let srefd = inp.sref * (unitl * unitl);
    let brefd = inp.bref * unitl;
    let crefd = inp.cref * unitl;
    let qs = 0.5 * rho * (vee * vee) * srefd;
    let qsc = qs * crefd;
    let qsb = qs * brefd;
    let rot = vee / unitl;

    let ang = [phi * dtr, the * dtr, psi * dtr];
    let (tt, tt_ang) = rotens3(ang);
    let (rt, rt_ang) = rateki3(ang);

    let nc = inp.cftot_d.len();
    let mut a = [[0.0; NSYS]; NSYS];
    let mut b = vec![vec![0.0; nc]; NSYS];
    let mut r = r_before;
    let (cf_u, cm_u) = (&inp.cftot_u, &inp.cmtot_u);
    let vinf = inp.vinf;
    let wrot = inp.wrot;

    // x-acceleration
    let ieq = je::U;
    a[ieq][je::U] = -cf_u[0][0] * qs / rmass / vee;
    a[ieq][je::W] = -cf_u[2][0] * qs / rmass / vee;
    a[ieq][je::Q] = cf_u[4][0] * qs / rmass / rot + vinf[2] * vee;
    a[ieq][je::TH] = gee;
    for n in 0..nc {
        b[ieq][n] = inp.cftot_d[n][0] * qs / rmass;
    }
    // z-acceleration
    let ieq = je::W;
    a[ieq][je::U] = -cf_u[0][2] * qs / rmass / vee;
    a[ieq][je::W] = -cf_u[2][2] * qs / rmass / vee;
    a[ieq][je::Q] = cf_u[4][2] * qs / rmass / rot - vinf[0] * vee;
    for n in 0..nc {
        b[ieq][n] = inp.cftot_d[n][2] * qs / rmass;
    }
    // y-angular acceleration
    let ieq = je::Q;
    a[ieq][je::U] = -cm_u[0][1] * qsc / rinyy / vee;
    a[ieq][je::W] = -cm_u[2][1] * qsc / rinyy / vee;
    a[ieq][je::Q] = cm_u[4][1] * qsc / rinyy / rot;
    for n in 0..nc {
        b[ieq][n] = inp.cmtot_d[n][1] * qsc / rinyy;
    }
    // theta rate
    a[je::TH][je::Q] = 1.0;

    // y-acceleration
    let ieq = je::V;
    a[ieq][je::V] = -cf_u[1][1] * qs / rmass / vee;
    a[ieq][je::P] = cf_u[3][1] * qs / rmass / rot - vinf[2] * vee;
    a[ieq][je::R] = cf_u[5][1] * qs / rmass / rot + vinf[0] * vee;
    a[ieq][je::PH] = gee;
    for n in 0..nc {
        b[ieq][n] = inp.cftot_d[n][1] * qs / rmass;
    }
    // x-angular acceleration
    let ieq = je::P;
    a[ieq][je::V] = -cm_u[1][0] * qsb / rinxx / vee;
    a[ieq][je::P] = cm_u[3][0] * qsb / rinxx / rot;
    a[ieq][je::R] = cm_u[5][0] * qsb / rinxx / rot;
    for n in 0..nc {
        b[ieq][n] = inp.cmtot_d[n][0] * qsb / rinxx;
    }
    // z-angular acceleration
    let ieq = je::R;
    a[ieq][je::V] = -cm_u[1][2] * qsb / rinzz / vee;
    a[ieq][je::P] = cm_u[3][2] * qsb / rinzz / rot;
    a[ieq][je::R] = cm_u[5][2] * qsb / rinzz / rot;
    for n in 0..nc {
        b[ieq][n] = inp.cmtot_d[n][2] * qsb / rinzz;
    }
    // phi rate
    a[je::PH][je::P] = -1.0;

    let ang_cols = [je::PH, je::TH, je::PS];
    // psi rate
    let (ieq, k) = (je::PS, 2);
    r[ieq] = rot * (rt[k][0] * wrot[0] + rt[k][1] * wrot[1] + rt[k][2] * wrot[2]);
    a[ieq][je::P] = rt[k][0];
    a[ieq][je::Q] = rt[k][1];
    a[ieq][je::R] = rt[k][2];
    for (m, &col) in ang_cols.iter().enumerate() {
        a[ieq][col] = rot
            * (rt_ang[k][0][m] * wrot[0] + rt_ang[k][1][m] * wrot[1] + rt_ang[k][2][m] * wrot[2]);
    }

    // Earth-axis velocities.
    let rows = [je::X, je::Y, je::Z];
    for k in 0..3 {
        let ieq = rows[k];
        r[ieq] = -(tt[k][0] * vinf[0] + tt[k][1] * vinf[1] + tt[k][2] * vinf[2]) * vee;
        a[ieq][je::U] = tt[k][0];
        a[ieq][je::V] = tt[k][1];
        a[ieq][je::W] = tt[k][2];
        for (m, &col) in ang_cols.iter().enumerate() {
            a[ieq][col] = -(tt_ang[k][0][m] * vinf[0]
                + tt_ang[k][1][m] * vinf[1]
                + tt_ang[k][2][m] * vinf[2])
                * vee;
        }
    }

    Ok(StateSpace { a, b, r })
}
