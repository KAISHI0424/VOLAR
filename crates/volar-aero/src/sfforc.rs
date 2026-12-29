//! Forces on the vortex lattice (AVL's `SFFORC`, aero.f), part 1 (T318):
//! each vortex's bound-leg force from Kutta-Joukowski and its loading
//! `DCP`, with their unit, control and design sensitivities.
//!
//! The effective velocity at the bound-leg midpoint `RV` is
//! `VEFF = VINF + (RV - XYZREF) x WROT + VV`, where `VV` is the horseshoes'
//! induced velocity there (bodies left out, AVL's default far-field option;
//! `LNFLD_WV` off). The force coefficient on the bound leg
//! `G = RV2 - RV1` is `FGAM = 2 GAM (VEFF x G)`, and the loading is its
//! normal part over the element area, `DCP = ENV . FGAM / (DXV WSTRIP)`.
//! OPER's force options ([`ForceOptions`], T991) change what counts: the
//! bodies' velocity too (`N`), no profile drag (`V`), and the forces on the
//! trailing legs' parts on the surface ([`trailing_leg_force`], `T`).

use volar_geom::Vec3;
use volar_geom::mesh::{Mesh, VortexElement};
use volar_math::Portable;

use crate::gamsum::{Circulation, Flow};
use crate::unit::{UNITS, cross};
use crate::velsum::Velocities;

/// One vortex's circulation and the induced velocity at its bound-leg
/// midpoint, with their sensitivities.
#[derive(Debug, Clone, Copy)]
pub struct VortexState<'a> {
    /// `GAM(I)`.
    pub gam: f64,
    /// `GAM_U(I, 1..6)`.
    pub gam_u: [f64; UNITS],
    /// `GAM_D(I, n)` per control variable.
    pub gam_d: &'a [f64],
    /// `GAM_G(I, n)` per design variable.
    pub gam_g: &'a [f64],
    /// `VV(:, I)`.
    pub induced: Vec3,
    /// `VV_U(:, I, 1..6)`.
    pub induced_u: [Vec3; UNITS],
    /// `VV_D(:, I, n)` (equal to `WV_D`: controls move no body source).
    pub induced_d: &'a [Vec3],
    /// `VV_G(:, I, n)`.
    pub induced_g: &'a [Vec3],
}

/// SFFORC's per-vortex results.
#[derive(Debug, Clone, PartialEq)]
pub struct VortexForce {
    /// `FGAM`: the bound-leg force coefficient `2 GAM (VEFF x G)`.
    pub force: Vec3,
    /// `FGAM_U` per unit.
    pub force_u: [Vec3; UNITS],
    /// `FGAM_D` per control variable.
    pub force_d: Vec<Vec3>,
    /// `FGAM_G` per design variable.
    pub force_g: Vec<Vec3>,
    /// `DCP`: the loading across the surface.
    pub dcp: f64,
    /// `DCP_U` per unit.
    pub dcp_u: [f64; UNITS],
    /// `DCP_D` per control variable (with the normal's own change `ENV_D`).
    pub dcp_d: Vec<f64>,
    /// `DCP_G` per design variable (with `ENV_G`).
    pub dcp_g: Vec<f64>,
    /// The forces on the parts of the vortex's left and right trailing legs
    /// that lie on the surface (T991), when AVL's `LTRFORCE` is on
    /// ([`add_trailing_legs`]); `None` with it off, AVL's default. They add
    /// to the strip's forces and moments, not to `dcp` or the hinge moments.
    pub legs: Option<Box<[LegForce; 2]>>,
}

/// The force on the part of a vortex's trailing leg that lies on the surface
/// (SFFORC's `LTRFORCE` block), from [`trailing_leg_force`].
#[derive(Debug, Clone, PartialEq)]
pub struct LegForce {
    /// The leg's midpoint, where the force acts.
    pub point: Vec3,
    /// `FGAM`: the force coefficient `2 GAM (VEFF x G)`.
    pub force: Vec3,
    /// `FGAM_U` per unit.
    pub force_u: [Vec3; UNITS],
    /// `FGAM_D` per control variable.
    pub force_d: Vec<Vec3>,
    /// `FGAM_G` per design variable.
    pub force_g: Vec<Vec3>,
}

/// AVL's `DOT`, left to right.
fn dot(a: Vec3, b: Vec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x + b.x, a.y + b.y, a.z + b.z)
}

/// `2.0*GAM_Q*F(k) + 2.0*GAM*F_Q(k)`, component by component.
fn force_q(gam_q: f64, f: Vec3, gam: f64, f_q: Vec3) -> Vec3 {
    let (a, b) = (2.0 * gam_q, 2.0 * gam);
    Vec3::new(
        a * f.x + b * f_q.x,
        a * f.y + b * f_q.y,
        a * f.z + b * f_q.z,
    )
}

/// SFFORC's force and loading on one vortex `v` of a strip of width
/// `width` (`WSTRIP`).
///
/// # Panics
/// If `s` holds fewer control or design entries than `v`'s normals.
// Ported from AVL 3.52 aero.f: SFFORC (per-vortex force FGAM and DCP)
pub fn vortex_force(
    v: &VortexElement,
    width: f64,
    flow: &Flow,
    xyzref: [f64; 3],
    s: &VortexState,
) -> VortexForce {
    let rrot = Vec3::new(
        v.center.x - xyzref[0],
        v.center.y - xyzref[1],
        v.center.z - xyzref[2],
    );
    let vrot = cross(rrot, flow.wrot);
    let veff = add(add(flow.vinf, vrot), s.induced);
    let veff_u: [Vec3; UNITS] = std::array::from_fn(|k| {
        let w = s.induced_u[k];
        match k {
            0 => Vec3::new(1.0 + w.x, w.y, w.z),
            1 => Vec3::new(w.x, 1.0 + w.y, w.z),
            2 => Vec3::new(w.x, w.y, 1.0 + w.z),
            _ => {
                let mut e = [0.0; 3];
                e[k - 3] = 1.0;
                add(cross(rrot, Vec3::new(e[0], e[1], e[2])), w)
            }
        }
    });
    let g = Vec3::new(
        v.right.x - v.left.x,
        v.right.y - v.left.y,
        v.right.z - v.left.z,
    );
    let f = cross(veff, g);
    let two_gam = 2.0 * s.gam;
    let force = Vec3::new(two_gam * f.x, two_gam * f.y, two_gam * f.z);
    let force_u: [Vec3; UNITS] =
        std::array::from_fn(|n| force_q(s.gam_u[n], f, s.gam, cross(veff_u[n], g)));
    let force_d: Vec<Vec3> = s
        .gam_d
        .iter()
        .zip(s.induced_d)
        .map(|(&gd, &vd)| force_q(gd, f, s.gam, cross(vd, g)))
        .collect();
    let force_g: Vec<Vec3> = s
        .gam_g
        .iter()
        .zip(s.induced_g)
        .map(|(&gg, &vg)| force_q(gg, f, s.gam, cross(vg, g)))
        .collect();
    let area = v.dx * width;
    let env = v.normal_vortex;
    let dcp = dot(env, force) / area;
    let dcp_u = std::array::from_fn(|n| dot(env, force_u[n]) / area);
    let dcp_d = force_d
        .iter()
        .zip(&v.normal_vortex_d)
        .map(|(&fd, &ed)| (dot(env, fd) + dot(ed, force)) / area)
        .collect();
    let dcp_g = force_g
        .iter()
        .zip(&v.normal_vortex_g)
        .map(|(&fg, &eg)| (dot(env, fg) + dot(eg, force)) / area)
        .collect();
    VortexForce {
        force,
        force_u,
        force_d,
        force_g,
        dcp,
        dcp_u,
        dcp_d,
        dcp_g,
        legs: None,
    }
}

/// The force on the part of a trailing leg that lies on the surface: from
/// the bound leg's end `end` (`RV1` or `RV2`) straight aft to the trailing
/// edge at `xte`; `left` for the leg at `RV1`, whose circulation runs
/// forwards. The onset is the freestream and the rotation at the leg's
/// midpoint: AVL leaves the induced velocity out, which changes along the
/// leg. `gam`, `gam_u`, `gam_d` and `gam_g` are the vortex's circulation and
/// its sensitivities.
// Ported from AVL 3.52 aero.f: SFFORC (IF(LTRFORCE): one leg's FGAM)
#[must_use]
pub fn trailing_leg_force(
    end: Vec3,
    xte: f64,
    left: bool,
    flow: &Flow,
    xyzref: [f64; 3],
    s: &VortexState,
) -> LegForce {
    let point = Vec3::new(0.5 * (end.x + xte), end.y, end.z);
    let rrot = Vec3::new(
        point.x - xyzref[0],
        point.y - xyzref[1],
        point.z - xyzref[2],
    );
    let g = Vec3::new(if left { end.x - xte } else { xte - end.x }, 0.0, 0.0);
    let veff = add(flow.vinf, cross(rrot, flow.wrot));
    let f = cross(veff, g);
    let scaled = |gam: f64| {
        let two = 2.0 * gam;
        Vec3::new(two * f.x, two * f.y, two * f.z)
    };
    LegForce {
        point,
        force: scaled(s.gam),
        force_u: std::array::from_fn(|n| {
            let mut e = [0.0; 3];
            e[n % 3] = 1.0;
            let e = Vec3::new(e[0], e[1], e[2]);
            let veff_u = if n < 3 { e } else { cross(rrot, e) };
            force_q(s.gam_u[n], f, s.gam, cross(veff_u, g))
        }),
        force_d: s.gam_d.iter().map(|&g| scaled(g)).collect(),
        force_g: s.gam_g.iter().map(|&g| scaled(g)).collect(),
    }
}

/// [`trailing_leg_force`] on the left and the right leg of vortex `v` of
/// `strip`, down to the strip's trailing edge at each side.
// Ported from AVL 3.52 aero.f: SFFORC (XTE1, XTE2; IF(LTRFORCE), one vortex)
#[must_use]
pub fn trailing_leg_forces(
    v: &VortexElement,
    strip: &volar_geom::mesh::Strip,
    flow: &Flow,
    xyzref: [f64; 3],
    s: &VortexState,
) -> [LegForce; 2] {
    let (l, r) = (
        strip.le_left.x + strip.chord_left,
        strip.le_right.x + strip.chord_right,
    );
    [
        trailing_leg_force(v.left, l, true, flow, xyzref, s),
        trailing_leg_force(v.right, r, false, flow, xyzref, s),
    ]
}

/// Adds the trailing legs' forces ([`VortexForce::legs`]) to `forces`, the
/// result of [`vortex_forces`] at the same circulation and flow: OPER's
/// option `T` (`LTRFORCE`). Everything summed from `forces` afterwards
/// ([`strip_forces`], [`strips_derivs`] and on) includes them.
///
/// # Panics
/// If `forces` or `circ` does not hold one entry per vortex.
// Ported from AVL 3.52 aero.f: SFFORC (IF(LTRFORCE), the leg loop)
pub fn add_trailing_legs(
    mesh: &Mesh,
    forces: &mut [VortexForce],
    circ: &Circulation,
    flow: &Flow,
    xyzref: [f64; 3],
) {
    let n = mesh.vortices.len();
    assert_eq!(forces.len(), n, "one force per vortex");
    assert_eq!(circ.gam.len(), n, "one circulation per vortex");
    let zero = Vec3::new(0.0, 0.0, 0.0);
    for strip in &mesh.strips {
        for i in strip.first_vortex..strip.first_vortex + strip.n_vortices {
            let gam_d: Vec<f64> = circ.gam_d.iter().map(|g| g[i]).collect();
            let gam_g: Vec<f64> = circ.gam_g.iter().map(|g| g[i]).collect();
            // The legs see no induced velocity.
            let s = VortexState {
                gam: circ.gam[i],
                gam_u: std::array::from_fn(|u| circ.gam_u[u][i]),
                gam_d: &gam_d,
                gam_g: &gam_g,
                induced: zero,
                induced_u: [zero; UNITS],
                induced_d: &[],
                induced_g: &[],
            };
            let v = &mesh.vortices[i];
            forces[i].legs = Some(Box::new(trailing_leg_forces(v, strip, flow, xyzref, &s)));
        }
    }
}

/// The options of AVL's `OPER` option menu that change what the forces
/// include, for [`crate::Prepared::with_force_options`] and
/// [`crate::exec::Session::set_force_options`]. The default is AVL's at
/// start-up. The menu's fourth switch, `B ody forces`, is not here: AVL 3.52
/// toggles its `LBFORCE` and never reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForceOptions {
    /// `T` (`LTRFORCE`): the forces on the trailing legs' parts on the
    /// surface count too. Off by default.
    pub trailing_legs: bool,
    /// `V` (`LVISC`): the strips' profile drag from their polars counts. On
    /// by default.
    pub viscous: bool,
    /// `N` (`LNFLD_WV`): which induced velocity the bound legs see.
    pub near_field: NearField,
}

impl Default for ForceOptions {
    fn default() -> Self {
        Self {
            trailing_legs: false,
            viscous: true,
            near_field: NearField::Horseshoes,
        }
    }
}

/// Which induced velocity SFFORC's bound-leg forces use (AVL's `OPER`
/// option menu, `N`: the flag `LNFLD_WV`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NearField {
    /// The horseshoe vortices' velocity `VV` alone (AVL's default,
    /// `LNFLD_WV` false).
    #[default]
    Horseshoes,
    /// The total velocity `WV`, the bodies' sources and doublets included
    /// (`LNFLD_WV` true). Without bodies it gives the same numbers.
    Total,
}

/// [`vortex_force`] on every vortex of `mesh` at the circulation `circ`
/// and the velocities `vel` ([`crate::velsum::velsum`]) of the flight state
/// `flow`, strip by strip, with AVL's default near-field velocity
/// ([`NearField::Horseshoes`]).
///
/// # Panics
/// If `circ` or `vel` does not match the mesh.
// Ported from AVL 3.52 aero.f: SFFORC (vortex loop, LNFLD_WV off)
pub fn vortex_forces(
    mesh: &Mesh,
    circ: &Circulation,
    vel: &Velocities,
    flow: &Flow,
    xyzref: [f64; 3],
) -> Vec<VortexForce> {
    vortex_forces_with(mesh, circ, vel, flow, xyzref, NearField::Horseshoes)
}

/// [`vortex_forces`] with the near-field velocity `near` (T356).
///
/// # Panics
/// If `circ` or `vel` does not match the mesh.
// Ported from AVL 3.52 aero.f: SFFORC (vortex loop, both LNFLD_WV branches)
pub fn vortex_forces_with(
    mesh: &Mesh,
    circ: &Circulation,
    vel: &Velocities,
    flow: &Flow,
    xyzref: [f64; 3],
    near: NearField,
) -> Vec<VortexForce> {
    let (at, at_u) = match near {
        NearField::Horseshoes => (&vel.horseshoes, &vel.horseshoes_unit),
        NearField::Total => (&vel.total, &vel.unit),
    };
    let n = mesh.vortices.len();
    assert_eq!(circ.gam.len(), n, "one circulation per vortex");
    assert_eq!(vel.horseshoes.bound.len(), n, "one velocity per vortex");
    let mut out = Vec::with_capacity(n);
    for strip in &mesh.strips {
        for i in strip.first_vortex..strip.first_vortex + strip.n_vortices {
            let gam_d: Vec<f64> = circ.gam_d.iter().map(|g| g[i]).collect();
            let gam_g: Vec<f64> = circ.gam_g.iter().map(|g| g[i]).collect();
            let induced_d: Vec<Vec3> = vel.control.iter().map(|p| p.bound[i]).collect();
            let induced_g: Vec<Vec3> = vel.design.iter().map(|p| p.bound[i]).collect();
            let s = VortexState {
                gam: circ.gam[i],
                gam_u: std::array::from_fn(|u| circ.gam_u[u][i]),
                gam_d: &gam_d,
                gam_g: &gam_g,
                induced: at.bound[i],
                induced_u: std::array::from_fn(|u| at_u[u].bound[i]),
                induced_d: &induced_d,
                induced_g: &induced_g,
            };
            assert_eq!(i, out.len(), "strips hold the vortices in order");
            out.push(vortex_force(
                &mesh.vortices[i],
                strip.width,
                flow,
                xyzref,
                &s,
            ));
        }
    }
    assert_eq!(out.len(), n, "every vortex in one strip");
    out
}

/// SFFORC's sums over one strip (T319): body-axis force and moment
/// coefficients normalized by the strip area `CHORD * WSTRIP` and chord.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripForce {
    /// `CFSTRP` (`CFX`, `CFY`, `CFZ`): the force.
    pub cf: Vec3,
    /// `CM_LSTRP`: the moment about the strip's quarter-chord point `RC4`.
    pub cm_c4: Vec3,
    /// `CMSTRP`: the moment about `XYZREF`.
    pub cm: Vec3,
    /// `CNC`: the spanloading, chord times the force normal to the strip
    /// in the Trefftz plane (`ENSY`, `ENSZ`), from the bound legs.
    pub cnc: f64,
}

/// Where each of a strip's forces acts and what `bound` and `leg` pick of
/// it, in SFFORC's order: every bound leg, then each vortex's two trailing
/// legs where `forces` has them ([`VortexForce::legs`]).
fn strip_terms<'a>(
    vortices: &'a [VortexElement],
    forces: &'a [VortexForce],
    bound: impl Fn(&VortexForce) -> Vec3 + 'a,
    leg: impl Fn(&LegForce) -> Vec3 + 'a,
) -> impl Iterator<Item = (Vec3, Vec3)> + 'a {
    let legs = forces.iter().filter_map(|f| f.legs.as_deref()).flatten();
    vortices
        .iter()
        .zip(forces)
        .map(move |(v, f)| (v.center, bound(f)))
        .chain(legs.map(move |l| (l.point, leg(l))))
}

/// SFFORC's force and moment sums of one strip from its vortices' forces
/// (`forces[k]` and `vortices[k]` for the strip's `k`-th vortex), in AVL's
/// order, the trailing legs' included where `forces` has them
/// ([`add_trailing_legs`]). Viscous drag is not included.
///
/// # Panics
/// If `forces` and `vortices` differ in length.
// Ported from AVL 3.52 aero.f: SFFORC (strip sums CFSTRP, CM_LSTRP, CMSTRP)
pub fn strip_force(
    strip: &volar_geom::mesh::Strip,
    vortices: &[VortexElement],
    forces: &[VortexForce],
    xyzref: [f64; 3],
) -> StripForce {
    assert_eq!(vortices.len(), forces.len(), "one force per vortex");
    let cr = strip.chord;
    let sr = strip.chord * strip.width;
    let rc4 = Vec3::new(strip.le.x + 0.25 * cr, strip.le.y, strip.le.z);
    let (mut cfx, mut cfy, mut cfz) = (0.0, 0.0, 0.0);
    let (mut cmx, mut cmy, mut cmz) = (0.0, 0.0, 0.0);
    let mut cnc = 0.0;
    let (ensy, ensz) = (strip.trefftz_normal_y, strip.trefftz_normal_z);
    for (p, f) in strip_terms(vortices, forces, |f| f.force, |l| l.force) {
        let r = Vec3::new(p.x - rc4.x, p.y - rc4.y, p.z - rc4.z);
        let dcfx = f.x / sr;
        let dcfy = f.y / sr;
        let dcfz = f.z / sr;
        cfx += dcfx;
        cfy += dcfy;
        cfz += dcfz;
        cmx += (dcfz * r.y - dcfy * r.z) / cr;
        cmy += (dcfx * r.z - dcfz * r.x) / cr;
        cmz += (dcfy * r.x - dcfx * r.y) / cr;
        cnc += cr * (ensy * dcfy + ensz * dcfz);
    }
    let r = Vec3::new(rc4.x - xyzref[0], rc4.y - xyzref[1], rc4.z - xyzref[2]);
    StripForce {
        cf: Vec3::new(cfx, cfy, cfz),
        cm_c4: Vec3::new(cmx, cmy, cmz),
        cm: Vec3::new(
            cmx + (cfz * r.y - cfy * r.z) / cr,
            cmy + (cfx * r.z - cfz * r.x) / cr,
            cmz + (cfy * r.x - cfx * r.y) / cr,
        ),
        cnc,
    }
}

/// [`strip_force`] for every strip of `mesh`, from
/// [`vortex_forces`]' result.
///
/// # Panics
/// If `forces` does not hold one entry per vortex.
// Ported from AVL 3.52 aero.f: SFFORC (strip loop)
pub fn strip_forces(mesh: &Mesh, forces: &[VortexForce], xyzref: [f64; 3]) -> Vec<StripForce> {
    assert_eq!(forces.len(), mesh.vortices.len(), "one force per vortex");
    mesh.strips
        .iter()
        .map(|s| {
            let k = s.first_vortex..s.first_vortex + s.n_vortices;
            strip_force(s, &mesh.vortices[k.clone()], &forces[k], xyzref)
        })
        .collect()
}

/// A strip's force in stability axes at angle of attack `ALFA`, referred
/// to the strip's area (`CDSTRP`, `CYSTRP`, `CLSTRP`), with the alpha
/// derivatives at fixed body-axis force (`CDST_A`, `CYST_A`, `CLST_A`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StabilityForce {
    /// `CDSTRP`: drag, along the freestream projected on the x-z plane.
    pub cd: f64,
    /// `CYSTRP`: side force (the body-axis y force).
    pub cy: f64,
    /// `CLSTRP`: lift, normal to the drag in the x-z plane.
    pub cl: f64,
    /// `CDST_A`.
    pub cd_a: f64,
    /// `CYST_A` (always zero).
    pub cy_a: f64,
    /// `CLST_A`.
    pub cl_a: f64,
}

/// Rotates a body-axis force coefficient `cf` into stability axes at
/// angle of attack `alpha` (radians), as SFFORC does for each strip.
// Ported from AVL 3.52 aero.f: SFFORC (CDSTRP, CYSTRP, CLSTRP)
#[must_use]
pub fn stability_force(cf: Vec3, alpha: f64) -> StabilityForce {
    let sina = alpha.psin();
    let cosa = alpha.pcos();
    StabilityForce {
        cd: cf.x * cosa + cf.z * sina,
        cy: cf.y,
        cl: -cf.x * sina + cf.z * cosa,
        cd_a: -cf.x * sina + cf.z * cosa,
        cy_a: 0.0,
        cl_a: -cf.x * cosa - cf.z * sina,
    }
}

/// The case reference quantities AVL normalizes totals with (`SREF`,
/// `CREF`, `BREF`, after INPUT replaces values `<= 0` by 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct References {
    /// `SREF`.
    pub sref: f64,
    /// `CREF`.
    pub cref: f64,
    /// `BREF`.
    pub bref: f64,
}

/// One surface's (or the configuration's) loads, referred to `SREF`,
/// `CREF`, `BREF`: body-axis force and moment about `XYZREF`, and the
/// stability-axis lift, drag and side force with their alpha derivatives
/// at fixed body-axis force.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loads {
    /// `CFSURF` / `CFTOT`.
    pub cf: Vec3,
    /// `CMSURF` / `CMTOT`: roll and yaw over `BREF`, pitch over `CREF`.
    pub cm: Vec3,
    /// `CLSURF` / `CLTOT`.
    pub cl: f64,
    /// `CDSURF` / `CDTOT`.
    pub cd: f64,
    /// `CYSURF` / `CYTOT`.
    pub cy: f64,
    /// `CLS_A` / `CLTOT_A`.
    pub cl_a: f64,
    /// `CDS_A` / `CDTOT_A`.
    pub cd_a: f64,
    /// `CYS_A` / `CYTOT_A`.
    pub cy_a: f64,
}

impl Loads {
    /// All zero.
    pub const ZERO: Loads = Loads {
        cf: Vec3::ZERO,
        cm: Vec3::ZERO,
        cl: 0.0,
        cd: 0.0,
        cy: 0.0,
        cl_a: 0.0,
        cd_a: 0.0,
        cy_a: 0.0,
    };
}

/// Sums one surface's strips into surface loads, in AVL's order and
/// grouping (`X*SR/SREF` is `(X*SR)/SREF`; moments are
/// `CMSTRP*(SR/SREF)*(CR/BREF)` and `(CR/CREF)` for pitch).
///
/// # Panics
/// If `strips`, `forces` and `stability` differ in length.
// Ported from AVL 3.52 aero.f: SFFORC (surface sums, loop 120)
#[must_use]
pub fn surface_loads(
    strips: &[volar_geom::mesh::Strip],
    forces: &[StripForce],
    stability: &[StabilityForce],
    refs: References,
) -> Loads {
    assert_eq!(strips.len(), forces.len(), "one force per strip");
    assert_eq!(
        strips.len(),
        stability.len(),
        "one stability force per strip"
    );
    let (sref, cref, bref) = (refs.sref, refs.cref, refs.bref);
    let mut l = Loads::ZERO;
    for ((s, f), st) in strips.iter().zip(forces).zip(stability) {
        let sr = s.chord * s.width;
        let cr = s.chord;
        l.cd += st.cd * sr / sref;
        l.cy += st.cy * sr / sref;
        l.cl += st.cl * sr / sref;
        l.cf.x += f.cf.x * sr / sref;
        l.cf.y += f.cf.y * sr / sref;
        l.cf.z += f.cf.z * sr / sref;
        l.cm.x += f.cm.x * (sr / sref) * (cr / bref);
        l.cm.y += f.cm.y * (sr / sref) * (cr / cref);
        l.cm.z += f.cm.z * (sr / sref) * (cr / bref);
        l.cd_a += st.cd_a * sr / sref;
        l.cy_a += st.cy_a * sr / sref;
        l.cl_a += st.cl_a * sr / sref;
    }
    l
}

/// [`surface_loads`] for every surface of `mesh` (images included).
///
/// # Panics
/// If `forces` or `stability` does not hold one entry per strip.
// Ported from AVL 3.52 aero.f: SFFORC (surface loop 150)
#[must_use]
pub fn surfaces_loads(
    mesh: &Mesh,
    forces: &[StripForce],
    stability: &[StabilityForce],
    refs: References,
) -> Vec<Loads> {
    assert_eq!(forces.len(), mesh.strips.len(), "one force per strip");
    assert_eq!(
        stability.len(),
        mesh.strips.len(),
        "one stability force per strip"
    );
    mesh.surfaces
        .iter()
        .map(|sf| {
            let k = sf.first_strip..sf.first_strip + sf.n_span;
            surface_loads(
                &mesh.strips[k.clone()],
                &forces[k.clone()],
                &stability[k],
                refs,
            )
        })
        .collect()
}

/// SFFORC's totals over the surfaces that count in the total loads
/// (`LFLOAD`, cleared by `NOLOAD`), summed in surface order. Bodies
/// (BDFORC) come on top of these.
///
/// # Panics
/// If `surfaces` does not hold one entry per surface of `mesh`.
// Ported from AVL 3.52 aero.f: SFFORC (IF(LFLOAD(IS)) totals)
#[must_use]
pub fn surface_totals(mesh: &Mesh, surfaces: &[Loads]) -> Loads {
    assert_eq!(surfaces.len(), mesh.surfaces.len(), "one load per surface");
    let mut t = Loads::ZERO;
    for (sf, l) in mesh.surfaces.iter().zip(surfaces) {
        if !sf.in_total_loads {
            continue;
        }
        t.cf.x += l.cf.x;
        t.cf.y += l.cf.y;
        t.cf.z += l.cf.z;
        t.cd += l.cd;
        t.cy += l.cy;
        t.cl += l.cl;
        t.cm.x += l.cm.x;
        t.cm.y += l.cm.y;
        t.cm.z += l.cm.z;
        t.cd_a += l.cd_a;
        t.cy_a += l.cy_a;
        t.cl_a += l.cl_a;
    }
    t
}

/// A strip's loading in its own axes, as the strip force print (`FS`) and
/// the spanloading plots show it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripLocal {
    /// `CL_LSTRP`: force along the strip's lift direction, normal to the
    /// freestream and to the strip's spanwise vector.
    pub cl: f64,
    /// `CD_LSTRP`: force along `VINF` (not normalized, as in AVL).
    pub cd: f64,
    /// `CMC4_LSTRP`: pitching moment about the quarter chord, about the
    /// strip's spanwise axis.
    pub cm_c4: f64,
    /// `CA_LSTRP`: axial force, rotated by the strip's incidence.
    pub ca: f64,
    /// `CN_LSTRP`: normal force, rotated by the strip's incidence.
    pub cn: f64,
    /// `CLT_LSTRP`: `CL_LSTRP` referred to the velocity perpendicular to
    /// the strip's spanwise vector.
    pub cl_perp: f64,
    /// `CLA_LSTRP`: `CL_LSTRP` referred to the total local velocity.
    pub cl_local: f64,
    /// `CMLE_LSTRP`: moment about the leading edge segment (its direction
    /// reversed on a `YDUPLICATE` image).
    pub cm_le: f64,
}

/// SFFORC's strip-local loading of `strip` from its sums `f`
/// ([`strip_force`]), at the flight state `flow` with rotation about
/// `xyzref`. `reflected` is the strip's surface's
/// [`Surface::reflected`](volar_geom::mesh::Surface::reflected).
// Ported from AVL 3.52 aero.f: SFFORC (ULIFT, CL_LSTRP ... CMLE_LSTRP)
#[must_use]
pub fn strip_local(
    strip: &volar_geom::mesh::Strip,
    reflected: bool,
    f: &StripForce,
    flow: &Flow,
    xyzref: [f64; 3],
) -> StripLocal {
    let (ensy, ensz) = (strip.trefftz_normal_y, strip.trefftz_normal_z);
    let cr = strip.chord;
    let (cfx, cfy, cfz) = (f.cf.x, f.cf.y, f.cf.z);
    let (cmx, cmy, cmz) = (f.cm_c4.x, f.cm_c4.y, f.cm_c4.z);
    // Lift and drag directions: drag along VINF, lift = VINF x SPN.
    let spn = Vec3::new(0.0, ensz, -ensy);
    let udrag = flow.vinf;
    let mut ulift = cross(udrag, spn);
    let ulmag = (ulift.x * ulift.x + ulift.y * ulift.y + ulift.z * ulift.z).sqrt();
    if ulmag == 0.0 {
        ulift = Vec3::new(0.0, 0.0, 1.0);
    } else {
        ulift = Vec3::new(ulift.x / ulmag, ulift.y / ulmag, ulift.z / ulmag);
    }
    let cl = ulift.x * cfx + ulift.y * cfy + ulift.z * cfz;
    let cd = udrag.x * cfx + udrag.y * cfy + udrag.z * cfz;
    let cm_c4 = ensz * cmy - ensy * cmz;
    // Axial and normal force, rotated by the incidence.
    let caxl0 = cfx;
    let cnrm0 = ensy * cfy + ensz * cfz;
    let sinainc = strip.incidence.psin();
    let cosainc = strip.incidence.pcos();
    let ca = caxl0 * cosainc - cnrm0 * sinainc;
    let cn = cnrm0 * cosainc + caxl0 * sinainc;
    // Local velocity at the strip reference point.
    let p = strip.reference_point;
    let rrot = Vec3::new(p.x - xyzref[0], p.y - xyzref[1], p.z - xyzref[2]);
    let vrot = cross(rrot, flow.wrot);
    let veff = Vec3::new(
        flow.vinf.x + vrot.x,
        flow.vinf.y + vrot.y,
        flow.vinf.z + vrot.z,
    );
    let vsq = veff.x * veff.x + veff.y * veff.y + veff.z * veff.z;
    let vsqi = if vsq == 0.0 { 1.0 } else { 1.0 / vsq };
    let ess = strip.spanwise;
    let vspan = veff.x * ess.x + veff.y * ess.y + veff.z * ess.z;
    let vperp = Vec3::new(
        veff.x - ess.x * vspan,
        veff.y - ess.y * vspan,
        veff.z - ess.z * vspan,
    );
    let vpsq = vperp.x * vperp.x + vperp.y * vperp.y + vperp.z * vperp.z;
    let vpsqi = if vpsq == 0.0 { 1.0 } else { 1.0 / vpsq };
    // Moment about the leading edge segment, through the strip's LE.
    let rc4 = Vec3::new(strip.le.x + 0.25 * cr, strip.le.y, strip.le.z);
    let r = Vec3::new(rc4.x - strip.le.x, rc4.y - strip.le.y, rc4.z - strip.le.z);
    let (l1, l2) = (strip.le_left, strip.le_right);
    let mut del = Vec3::new(l2.x - l1.x, l2.y - l1.y, l2.z - l1.z);
    if reflected {
        del = Vec3::new(-del.x, -del.y, -del.z);
    }
    let dmag = (del.x * del.x + del.y * del.y + del.z * del.z).sqrt();
    let cm_le = if dmag == 0.0 {
        0.0
    } else {
        del.x / dmag * (cmx + (cfz * r.y - cfy * r.z) / cr)
            + del.y / dmag * (cmy + (cfx * r.z - cfz * r.x) / cr)
            + del.z / dmag * (cmz + (cfy * r.x - cfx * r.y) / cr)
    };
    StripLocal {
        cl,
        cd,
        cm_c4,
        ca,
        cn,
        cl_perp: cl * vpsqi,
        cl_local: cl * vsqi,
        cm_le,
    }
}

/// [`strip_local`] for every strip of `mesh`.
///
/// # Panics
/// If `forces` does not hold one entry per strip.
// Ported from AVL 3.52 aero.f: SFFORC (strip loop 100)
#[must_use]
pub fn strips_local(
    mesh: &Mesh,
    forces: &[StripForce],
    flow: &Flow,
    xyzref: [f64; 3],
) -> Vec<StripLocal> {
    assert_eq!(forces.len(), mesh.strips.len(), "one force per strip");
    mesh.strips
        .iter()
        .zip(forces)
        .map(|(s, f)| strip_local(s, mesh.surfaces[s.surface].reflected, f, flow, xyzref))
        .collect()
}

/// One strip's force sensitivity to one variable (a unit component, a
/// control or a design variable), as SFFORC sums it from `FGAM_U`,
/// `FGAM_D` or `FGAM_G`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripDeriv {
    /// `CFST_*`: the body-axis force.
    pub cf: Vec3,
    /// `CMX_*`, `CMY_*`, `CMZ_*`: the moment about the quarter chord.
    pub cm_c4: Vec3,
    /// `CMST_*`: the moment about `XYZREF`.
    pub cm: Vec3,
    /// `CNC_*`: the spanloading.
    pub cnc: f64,
    /// `CLST_*`: stability-axis lift.
    pub cl: f64,
    /// `CDST_*`: stability-axis drag.
    pub cd: f64,
    /// `CYST_*`: side force.
    pub cy: f64,
}

/// A strip's (or surface's, or the totals') sensitivities to every
/// variable: the six unit components (`_U`), each control (`_D`) and each
/// design variable (`_G`).
#[derive(Debug, Clone, PartialEq)]
pub struct Derivs<T> {
    /// Per unit component.
    pub u: [T; UNITS],
    /// Per control variable.
    pub d: Vec<T>,
    /// Per design variable.
    pub g: Vec<T>,
}

impl<T> Derivs<T> {
    /// Applies `f` to every variable's entry, unit components first.
    pub(crate) fn map<S>(&self, mut f: impl FnMut(&T) -> S) -> Derivs<S> {
        Derivs {
            u: std::array::from_fn(|n| f(&self.u[n])),
            d: self.d.iter().map(&mut f).collect(),
            g: self.g.iter().map(&mut f).collect(),
        }
    }
}

/// One variable's strip sum: `pick` gives each bound leg's `FGAM_*`,
/// `pick_leg` each trailing leg's.
fn strip_deriv(
    strip: &volar_geom::mesh::Strip,
    vortices: &[VortexElement],
    forces: &[VortexForce],
    pick: impl Fn(&VortexForce) -> Vec3,
    pick_leg: impl Fn(&LegForce) -> Vec3,
    xyzref: [f64; 3],
    (sina, cosa): (f64, f64),
) -> StripDeriv {
    let cr = strip.chord;
    let sr = strip.chord * strip.width;
    let rc4 = Vec3::new(strip.le.x + 0.25 * cr, strip.le.y, strip.le.z);
    let (ensy, ensz) = (strip.trefftz_normal_y, strip.trefftz_normal_z);
    let (mut cfx, mut cfy, mut cfz) = (0.0, 0.0, 0.0);
    let (mut cmx, mut cmy, mut cmz) = (0.0, 0.0, 0.0);
    let mut cnc = 0.0;
    for (p, fg) in strip_terms(vortices, forces, pick, pick_leg) {
        let r = Vec3::new(p.x - rc4.x, p.y - rc4.y, p.z - rc4.z);
        let dcfx = fg.x / sr;
        let dcfy = fg.y / sr;
        let dcfz = fg.z / sr;
        cfx += dcfx;
        cfy += dcfy;
        cfz += dcfz;
        cmx += (dcfz * r.y - dcfy * r.z) / cr;
        cmy += (dcfx * r.z - dcfz * r.x) / cr;
        cmz += (dcfy * r.x - dcfx * r.y) / cr;
        cnc += cr * (ensy * dcfy + ensz * dcfz);
    }
    let r = Vec3::new(rc4.x - xyzref[0], rc4.y - xyzref[1], rc4.z - xyzref[2]);
    StripDeriv {
        cf: Vec3::new(cfx, cfy, cfz),
        cm_c4: Vec3::new(cmx, cmy, cmz),
        cm: Vec3::new(
            cmx + (cfz * r.y - cfy * r.z) / cr,
            cmy + (cfx * r.z - cfz * r.x) / cr,
            cmz + (cfy * r.x - cfx * r.y) / cr,
        ),
        cnc,
        cl: -cfx * sina + cfz * cosa,
        cd: cfx * cosa + cfz * sina,
        cy: cfy,
    }
}

/// SFFORC's strip sensitivities (`CFST_U`, `CMST_U`, `CLST_U`, `CDST_U`,
/// `CYST_U`, `CNC_U` and their `_D`, `_G` versions) of one strip from its
/// vortices' forces, at angle of attack `alpha`, the trailing legs' included
/// as in [`strip_force`]. Viscous drag is not.
///
/// # Panics
/// If `vortices` and `forces` differ in length.
// Ported from AVL 3.52 aero.f: SFFORC (_U, _D, _G strip sums)
#[must_use]
pub fn strip_derivs(
    strip: &volar_geom::mesh::Strip,
    vortices: &[VortexElement],
    forces: &[VortexForce],
    xyzref: [f64; 3],
    alpha: f64,
) -> Derivs<StripDeriv> {
    strip_derivs_of(strip, vortices, forces, variables(forces), xyzref, alpha)
}

/// The number of control and design variables `forces` has sensitivities to.
fn variables(forces: &[VortexForce]) -> (usize, usize) {
    forces
        .first()
        .map_or((0, 0), |f| (f.force_d.len(), f.force_g.len()))
}

/// [`strip_derivs`] for `nd` control and `ng` design variables, which a
/// strip without vortices (`Nchordwise` 0) can't tell: its sensitivities are
/// zero, one for each variable, as AVL's are.
fn strip_derivs_of(
    strip: &volar_geom::mesh::Strip,
    vortices: &[VortexElement],
    forces: &[VortexForce],
    (nd, ng): (usize, usize),
    xyzref: [f64; 3],
    alpha: f64,
) -> Derivs<StripDeriv> {
    assert_eq!(vortices.len(), forces.len(), "one force per vortex");
    let sc = (alpha.psin(), alpha.pcos());
    Derivs {
        u: std::array::from_fn(|n| {
            strip_deriv(
                strip,
                vortices,
                forces,
                |f| f.force_u[n],
                |l| l.force_u[n],
                xyzref,
                sc,
            )
        }),
        d: (0..nd)
            .map(|n| {
                strip_deriv(
                    strip,
                    vortices,
                    forces,
                    |f| f.force_d[n],
                    |l| l.force_d[n],
                    xyzref,
                    sc,
                )
            })
            .collect(),
        g: (0..ng)
            .map(|n| {
                strip_deriv(
                    strip,
                    vortices,
                    forces,
                    |f| f.force_g[n],
                    |l| l.force_g[n],
                    xyzref,
                    sc,
                )
            })
            .collect(),
    }
}

/// [`strip_derivs`] for every strip of `mesh`.
///
/// # Panics
/// If `forces` does not hold one entry per vortex.
#[must_use]
pub fn strips_derivs(
    mesh: &Mesh,
    forces: &[VortexForce],
    xyzref: [f64; 3],
    alpha: f64,
) -> Vec<Derivs<StripDeriv>> {
    assert_eq!(forces.len(), mesh.vortices.len(), "one force per vortex");
    let counts = match forces {
        // Nothing to count without any vortex (T2777).
        [] => (mesh.n_controls, mesh.n_designs),
        _ => variables(forces),
    };
    mesh.strips
        .iter()
        .map(|s| {
            let k = s.first_vortex..s.first_vortex + s.n_vortices;
            let (vortices, forces) = (&mesh.vortices[k.clone()], &forces[k]);
            strip_derivs_of(s, vortices, forces, counts, xyzref, alpha)
        })
        .collect()
}

/// One surface's (or the totals') sensitivity to one variable, referred
/// to `SREF`, `CREF`, `BREF`: `CFS_*`, `CMS_*`, `CLS_*`, `CDS_*`, `CYS_*`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadsDeriv {
    /// `CFS_*`.
    pub cf: Vec3,
    /// `CMS_*`.
    pub cm: Vec3,
    /// `CLS_*`.
    pub cl: f64,
    /// `CDS_*`.
    pub cd: f64,
    /// `CYS_*`.
    pub cy: f64,
}

impl LoadsDeriv {
    /// All zero.
    pub const ZERO: LoadsDeriv = LoadsDeriv {
        cf: Vec3::ZERO,
        cm: Vec3::ZERO,
        cl: 0.0,
        cd: 0.0,
        cy: 0.0,
    };
}

/// Sums one surface's strip sensitivities as [`surface_loads`] sums the
/// values.
///
/// # Panics
/// If `strips` and `derivs` differ in length, or the strips' variable
/// counts differ.
// Ported from AVL 3.52 aero.f: SFFORC (surface _U, _D, _G sums)
#[must_use]
pub fn surface_derivs(
    strips: &[volar_geom::mesh::Strip],
    derivs: &[Derivs<StripDeriv>],
    refs: References,
) -> Derivs<LoadsDeriv> {
    assert_eq!(
        strips.len(),
        derivs.len(),
        "one strip sensitivity per strip"
    );
    let (sref, cref, bref) = (refs.sref, refs.cref, refs.bref);
    let mut out = match derivs.first() {
        Some(d) => d.map(|_| LoadsDeriv::ZERO),
        None => Derivs {
            u: [LoadsDeriv::ZERO; UNITS],
            d: Vec::new(),
            g: Vec::new(),
        },
    };
    for (s, d) in strips.iter().zip(derivs) {
        assert_eq!((d.d.len(), d.g.len()), (out.d.len(), out.g.len()));
        let sr = s.chord * s.width;
        let cr = s.chord;
        let all = out.u.iter_mut().chain(&mut out.d).chain(&mut out.g);
        for (l, x) in all.zip(d.u.iter().chain(&d.d).chain(&d.g)) {
            l.cd += x.cd * sr / sref;
            l.cy += x.cy * sr / sref;
            l.cl += x.cl * sr / sref;
            l.cf.x += x.cf.x * sr / sref;
            l.cf.y += x.cf.y * sr / sref;
            l.cf.z += x.cf.z * sr / sref;
            l.cm.x += x.cm.x * (sr / sref) * (cr / bref);
            l.cm.y += x.cm.y * (sr / sref) * (cr / cref);
            l.cm.z += x.cm.z * (sr / sref) * (cr / bref);
        }
    }
    out
}

/// [`surface_derivs`] for every surface of `mesh` (images included).
///
/// # Panics
/// If `derivs` does not hold one entry per strip.
#[must_use]
pub fn surfaces_derivs(
    mesh: &Mesh,
    derivs: &[Derivs<StripDeriv>],
    refs: References,
) -> Vec<Derivs<LoadsDeriv>> {
    assert_eq!(
        derivs.len(),
        mesh.strips.len(),
        "one strip sensitivity per strip"
    );
    mesh.surfaces
        .iter()
        .map(|sf| {
            let k = sf.first_strip..sf.first_strip + sf.n_span;
            surface_derivs(&mesh.strips[k.clone()], &derivs[k], refs)
        })
        .collect()
}

/// SFFORC's sensitivity totals (`CFTOT_U`, ..., `CLTOT_G`) over the
/// surfaces that count in the total loads (`LFLOAD`), in surface order.
///
/// # Panics
/// If `surfaces` does not hold one entry per surface of `mesh`, or their
/// variable counts differ.
// Ported from AVL 3.52 aero.f: SFFORC (IF(LFLOAD(IS)) _U, _D, _G totals)
#[must_use]
pub fn derivs_totals(mesh: &Mesh, surfaces: &[Derivs<LoadsDeriv>]) -> Derivs<LoadsDeriv> {
    assert_eq!(surfaces.len(), mesh.surfaces.len(), "one entry per surface");
    let mut t = match surfaces.first() {
        Some(d) => d.map(|_| LoadsDeriv::ZERO),
        None => Derivs {
            u: [LoadsDeriv::ZERO; UNITS],
            d: Vec::new(),
            g: Vec::new(),
        },
    };
    for (sf, s) in mesh.surfaces.iter().zip(surfaces) {
        if !sf.in_total_loads {
            continue;
        }
        assert_eq!((s.d.len(), s.g.len()), (t.d.len(), t.g.len()));
        let all = t.u.iter_mut().chain(&mut t.d).chain(&mut t.g);
        for (a, x) in all.zip(s.u.iter().chain(&s.d).chain(&s.g)) {
            a.cd += x.cd;
            a.cy += x.cy;
            a.cl += x.cl;
            a.cf.x += x.cf.x;
            a.cf.y += x.cf.y;
            a.cf.z += x.cf.z;
            a.cm.x += x.cm.x;
            a.cm.y += x.cm.y;
            a.cm.z += x.cm.z;
        }
    }
    t
}

/// One surface's loads in its own reference: force and moment referred to
/// the surface's area (`SSURF`) and mean chord (`CAVESURF`), the moment
/// about the root strip's leading edge, and lift and drag along the
/// surface's own directions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceLocal {
    /// `CF_LSRF`.
    pub cf: Vec3,
    /// `CM_LSRF`: about the first strip's LE point (`RLE1`, or `RLE2` on a
    /// `YDUPLICATE` image).
    pub cm: Vec3,
    /// `CL_LSRF`: along `lift`.
    pub cl: f64,
    /// `CD_LSRF`: along `VINF` (not normalized, as in AVL).
    pub cd: f64,
    /// `ENAVE`: the area-weighted average strip normal in the Trefftz
    /// plane, normalized (`(0, 0, 1)` if it vanishes).
    pub normal: Vec3,
    /// `ULIFT`: `VINF` x (spanwise vector of `normal`), normalized
    /// (`(0, 0, 1)` if it vanishes).
    pub lift: Vec3,
}

/// SFFORC's surface-local loads of one surface from its strips' sums
/// ([`strip_force`]) at the flight state `flow`.
///
/// # Panics
/// If `strips` is empty or `strips` and `forces` differ in length.
// Ported from AVL 3.52 aero.f: SFFORC (CF_LSRF, CM_LSRF, ENAVE, CL_LSRF)
#[must_use]
pub fn surface_local(
    surface: &volar_geom::mesh::Surface,
    strips: &[volar_geom::mesh::Strip],
    forces: &[StripForce],
    flow: &Flow,
) -> SurfaceLocal {
    assert_eq!(strips.len(), forces.len(), "one force per strip");
    assert!(!strips.is_empty(), "a surface has strips");
    let ssurf = surface.area;
    let cave = surface.mean_chord;
    let root = if surface.reflected {
        strips[0].le_right
    } else {
        strips[0].le_left
    };
    let mut cf = [0.0f64; 3];
    let mut cm = [0.0f64; 3];
    let (mut en2, mut en3) = (0.0f64, 0.0f64);
    for (s, f) in strips.iter().zip(forces) {
        let sr = s.chord * s.width;
        let cr = s.chord;
        let rc4 = [s.le.x + 0.25 * cr, s.le.y, s.le.z];
        en2 += sr * s.trefftz_normal_y;
        en3 += sr * s.trefftz_normal_z;
        let r = [rc4[0] - root.x, rc4[1] - root.y, rc4[2] - root.z];
        let cfl = [f.cf.x, f.cf.y, f.cf.z];
        let cml = [f.cm_c4.x, f.cm_c4.y, f.cm_c4.z];
        // ICRS = (2, 3, 1), JCRS = (3, 1, 2), 0-based here.
        for k in 0..3 {
            let (ic, jc) = ((k + 1) % 3, (k + 2) % 3);
            cf[k] += cfl[k] * sr / ssurf;
            let dcm = sr / ssurf * cr / cave * (cml[k] + cfl[jc] * r[ic] - cfl[ic] * r[jc]) / cr;
            cm[k] += dcm;
        }
    }
    let mut en = [0.0, en2 / ssurf, en3 / ssurf];
    let enmag = (en[0] * en[0] + en[1] * en[1] + en[2] * en[2]).sqrt();
    if enmag == 0.0 {
        en[2] = 1.0;
    } else {
        en = [en[0] / enmag, en[1] / enmag, en[2] / enmag];
    }
    let spn = Vec3::new(0.0, en[2], -en[1]);
    let udrag = flow.vinf;
    let mut ulift = cross(udrag, spn);
    let ulmag = (ulift.x * ulift.x + ulift.y * ulift.y + ulift.z * ulift.z).sqrt();
    if ulmag == 0.0 {
        ulift.z = 1.0;
    } else {
        ulift = Vec3::new(ulift.x / ulmag, ulift.y / ulmag, ulift.z / ulmag);
    }
    let cf = Vec3::new(cf[0], cf[1], cf[2]);
    SurfaceLocal {
        cf,
        cm: Vec3::new(cm[0], cm[1], cm[2]),
        cl: dot(ulift, cf),
        cd: dot(udrag, cf),
        normal: Vec3::new(en[0], en[1], en[2]),
        lift: ulift,
    }
}

/// [`surface_local`] for every surface of `mesh` (images included).
///
/// # Panics
/// If `forces` does not hold one entry per strip.
#[must_use]
pub fn surfaces_local(mesh: &Mesh, forces: &[StripForce], flow: &Flow) -> Vec<SurfaceLocal> {
    assert_eq!(forces.len(), mesh.strips.len(), "one force per strip");
    mesh.surfaces
        .iter()
        .map(|sf| {
            let k = sf.first_strip..sf.first_strip + sf.n_span;
            surface_local(sf, &mesh.strips[k.clone()], &forces[k], flow)
        })
        .collect()
}

/// SFFORC's lift direction `ULIFT` of a strip (unit `VINF x SPN`, or z
/// when that vanishes) and its sensitivities `ULIFT_U` to the six unit
/// components (zero for the rotations).
fn lift_direction(strip: &volar_geom::mesh::Strip, vinf: Vec3) -> (Vec3, [Vec3; UNITS]) {
    let (ensy, ensz) = (strip.trefftz_normal_y, strip.trefftz_normal_z);
    let spn = [0.0, ensz, -ensy];
    let udrag = [vinf.x, vinf.y, vinf.z];
    let first = cross(vinf, Vec3::new(spn[0], spn[1], spn[2]));
    let ulmag = (first.x * first.x + first.y * first.y + first.z * first.z).sqrt();
    if ulmag == 0.0 {
        return (Vec3::new(0.0, 0.0, 1.0), [Vec3::ZERO; UNITS]);
    }
    // ICRS = (2, 3, 1), JCRS = (3, 1, 2), 0-based here.
    const IC: [usize; 3] = [1, 2, 0];
    const JC: [usize; 3] = [2, 0, 1];
    let udrag_u = |k: usize, n: usize| if k == n { 1.0 } else { 0.0 };
    let mut ul = [0.0f64; 3];
    let mut ul_u = [[0.0f64; UNITS]; 3];
    for k in 0..3 {
        let (ic, jc) = (IC[k], JC[k]);
        ul[k] = udrag[ic] * spn[jc] - udrag[jc] * spn[ic];
        for (n, x) in ul_u[k].iter_mut().enumerate() {
            *x = udrag_u(ic, n) * spn[jc] - udrag_u(jc, n) * spn[ic];
        }
    }
    let ulmag = (ul[0] * ul[0] + ul[1] * ul[1] + ul[2] * ul[2]).sqrt();
    let ulmag_u: [f64; UNITS] = std::array::from_fn(|n| {
        (ul[0] * ul_u[0][n] + ul[1] * ul_u[1][n] + ul[2] * ul_u[2][n]) / ulmag
    });
    for k in 0..3 {
        ul[k] /= ulmag;
        for (x, mu) in ul_u[k].iter_mut().zip(ulmag_u) {
            *x = (*x - ul[k] * mu) / ulmag;
        }
    }
    (
        Vec3::new(ul[0], ul[1], ul[2]),
        std::array::from_fn(|n| Vec3::new(ul_u[0][n], ul_u[1][n], ul_u[2][n])),
    )
}

/// SFFORC's viscous drag on one strip (T085), from its `CDCL` polar.
#[derive(Debug, Clone, PartialEq)]
pub struct StripViscous {
    /// `CLV`: the strip's inviscid lift coefficient along `ULIFT`.
    pub clv: f64,
    /// `CDV`: the polar's drag at `CLV`.
    pub cdv: f64,
    /// `CDV_CLV`: the polar's slope there.
    pub cdv_clv: f64,
    /// `DCVFX`, `DCVFY`, `DCVFZ`: the viscous force per unit strip area,
    /// body axes, along the onset velocity at the quarter chord.
    pub dcvf: Vec3,
    /// `CDV_LSTRP`: that force along `VINF` (wind-axis viscous drag).
    pub cdv_lstrp: f64,
    /// `DCVF*_U`, `_D`, `_G`.
    pub dcvf_d: Derivs<Vec3>,
}

/// SFFORC's viscous drag of a strip with a `CDCL` polar: the polar's drag
/// at the strip's inviscid lift `CLV` (from `force`, `derivs`, before any
/// viscous term), as a force along the onset velocity at the quarter
/// chord (freestream plus rotation about `xyzref`).
///
/// AVL quirk: the control and design sensitivities of `CLV` use AVL's
/// `ULIFT_D` and `ULIFT_G`, which SFFORC never sets; VOLAR takes them as
/// zero (static storage), the value a lift direction independent of the
/// deflections has.
///
/// # Errors
/// If the strip's polar is out of order ([`crate::cdcl()`]).
// Ported from AVL 3.52 aero.f: SFFORC (viscous drag, IF(LVISC.AND.LVISCSTRP(J)))
pub fn strip_viscous(
    strip: &volar_geom::mesh::Strip,
    force: &StripForce,
    derivs: &Derivs<StripDeriv>,
    flow: &Flow,
    xyzref: [f64; 3],
) -> Result<StripViscous, crate::cdcl::PolarOrderError> {
    strip_viscous_with(strip, force, derivs, flow, xyzref, |cl| {
        crate::cdcl::cdcl(&strip.polar, cl)
    })
}

/// `CLV` of [`strip_viscous`]: the lift coefficient that a strip's polar is
/// read at, from its force before any viscous drag.
pub(crate) fn polar_lift(strip: &volar_geom::mesh::Strip, force: &StripForce, vinf: Vec3) -> f64 {
    let (ul, cf) = (lift_direction(strip, vinf).0, force.cf);
    ul.x * cf.x + ul.y * cf.y + ul.z * cf.z
}

/// A strip's arm from the reference point to its quarter chord, the flight
/// speed it sees with the rotation (`VEFF`) and that speed's size.
fn effective_velocity(
    strip: &volar_geom::mesh::Strip,
    flow: &Flow,
    xyzref: [f64; 3],
) -> (Vec3, Vec3, f64) {
    let cr = strip.chord;
    let rc4 = Vec3::new(strip.le.x + 0.25 * cr, strip.le.y, strip.le.z);
    let rrot = Vec3::new(rc4.x - xyzref[0], rc4.y - xyzref[1], rc4.z - xyzref[2]);
    let vrot = cross(rrot, flow.wrot);
    let veff = add(flow.vinf, vrot);
    let veffmag = (veff.x * veff.x + veff.y * veff.y + veff.z * veff.z).sqrt();
    (rrot, veff, veffmag)
}

/// The force of a strip's profile drag `cdv` along the speed it sees (`DCVF`)
/// and its part along the flight path (`CDV_LSTRP`).
fn viscous_force(flow: &Flow, (veff, veffmag): (Vec3, f64), cdv: f64) -> (Vec3, f64) {
    let dcvf = Vec3::new(
        veff.x * veffmag * cdv,
        veff.y * veffmag * cdv,
        veff.z * veffmag * cdv,
    );
    let u = flow.vinf;
    (dcvf, u.x * dcvf.x + u.y * dcvf.y + u.z * dcvf.z)
}

/// The [`StripViscous::cdv_lstrp`] of a profile drag `cd` alone (T3620).
pub(crate) fn drag_along_flight(
    strip: &volar_geom::mesh::Strip,
    flow: &Flow,
    xyzref: [f64; 3],
    cd: f64,
) -> f64 {
    let (_, veff, veffmag) = effective_velocity(strip, flow, xyzref);
    viscous_force(flow, (veff, veffmag), cd).1
}

/// [`strip_viscous`] with the profile drag `cd` and its slope `dcd/dcl`
/// from `polar` at the strip's lift coefficient (VOLAR's polar tables,
/// improvement plan P6) instead of the strip's `CDCL`.
///
/// # Errors
/// What `polar` returns.
pub fn strip_viscous_with<E>(
    strip: &volar_geom::mesh::Strip,
    force: &StripForce,
    derivs: &Derivs<StripDeriv>,
    flow: &Flow,
    xyzref: [f64; 3],
    polar: impl FnOnce(f64) -> Result<(f64, f64), E>,
) -> Result<StripViscous, E> {
    let (rrot, veff, veffmag) = effective_velocity(strip, flow, xyzref);
    let veff_u: [Vec3; UNITS] = std::array::from_fn(|n| match n {
        0 => Vec3::new(1.0, 0.0, 0.0),
        1 => Vec3::new(0.0, 1.0, 0.0),
        2 => Vec3::new(0.0, 0.0, 1.0),
        3 => cross(rrot, Vec3::new(1.0, 0.0, 0.0)),
        4 => cross(rrot, Vec3::new(0.0, 1.0, 0.0)),
        _ => cross(rrot, Vec3::new(0.0, 0.0, 1.0)),
    });
    let veffmag_u: [f64; UNITS] = std::array::from_fn(|n| {
        (veff.x * veff_u[n].x + veff.y * veff_u[n].y + veff.z * veff_u[n].z) / veffmag
    });
    let (ul, ul_u) = lift_direction(strip, flow.vinf);
    let cf = force.cf;
    let clv = ul.x * cf.x + ul.y * cf.y + ul.z * cf.z;
    let clv_u: [f64; UNITS] = std::array::from_fn(|n| {
        let c = derivs.u[n].cf;
        ul.x * c.x
            + ul_u[n].x * cf.x
            + ul.y * c.y
            + ul_u[n].y * cf.y
            + ul.z * c.z
            + ul_u[n].z * cf.z
    });
    // ULIFT_D and ULIFT_G: never set in AVL, zero here.
    let clv_q =
        |c: Vec3| ul.x * c.x + 0.0 * cf.x + ul.y * c.y + 0.0 * cf.y + ul.z * c.z + 0.0 * cf.z;
    let (cdv, cdv_clv) = polar(clv)?;
    let (dcvf, cdv_lstrp) = viscous_force(flow, (veff, veffmag), cdv);
    let dcvf_u: [Vec3; UNITS] = std::array::from_fn(|n| {
        let (vu, mu, cu) = (veff_u[n], veffmag_u[n], clv_u[n]);
        Vec3::new(
            (vu.x * veffmag + veff.x * mu) * cdv + veff.x * veffmag * cdv_clv * cu,
            (vu.y * veffmag + veff.y * mu) * cdv + veff.y * veffmag * cdv_clv * cu,
            (vu.z * veffmag + veff.z * mu) * cdv + veff.z * veffmag * cdv_clv * cu,
        )
    });
    let q = |d: &StripDeriv| {
        let c = clv_q(d.cf);
        Vec3::new(
            veff.x * veffmag * cdv_clv * c,
            veff.y * veffmag * cdv_clv * c,
            veff.z * veffmag * cdv_clv * c,
        )
    };
    Ok(StripViscous {
        clv,
        cdv,
        cdv_clv,
        dcvf,
        cdv_lstrp,
        dcvf_d: Derivs {
            u: dcvf_u,
            d: derivs.d.iter().map(q).collect(),
            g: derivs.g.iter().map(q).collect(),
        },
    })
}

/// A strip's force and sensitivities with its viscous drag `v` added, as
/// SFFORC continues: the force (`CFSTRP`) and its moment about `xyzref`
/// (`CMSTRP`) include it, the quarter-chord moment does not, and the
/// spanloading `CNC` takes only its sensitivities (`CNC_U`, `_D`, `_G`),
/// not its value.
// Ported from AVL 3.52 aero.f: SFFORC (viscous terms added to CFX, CNC_U; CMSTRP)
#[must_use]
pub fn add_viscous(
    strip: &volar_geom::mesh::Strip,
    force: &StripForce,
    derivs: &Derivs<StripDeriv>,
    v: &StripViscous,
    xyzref: [f64; 3],
    alpha: f64,
) -> (StripForce, Derivs<StripDeriv>) {
    let cr = strip.chord;
    let rc4 = Vec3::new(strip.le.x + 0.25 * cr, strip.le.y, strip.le.z);
    let r = Vec3::new(rc4.x - xyzref[0], rc4.y - xyzref[1], rc4.z - xyzref[2]);
    let (ensy, ensz) = (strip.trefftz_normal_y, strip.trefftz_normal_z);
    let moment = |cm_c4: Vec3, cf: Vec3| {
        Vec3::new(
            cm_c4.x + (cf.z * r.y - cf.y * r.z) / cr,
            cm_c4.y + (cf.x * r.z - cf.z * r.x) / cr,
            cm_c4.z + (cf.y * r.x - cf.x * r.y) / cr,
        )
    };
    let cf = add(force.cf, v.dcvf);
    let f = StripForce {
        cf,
        cm_c4: force.cm_c4,
        cm: moment(force.cm_c4, cf),
        cnc: force.cnc,
    };
    let (sina, cosa) = (alpha.psin(), alpha.pcos());
    let step = |d: &StripDeriv, dv: &Vec3| {
        let cf = add(d.cf, *dv);
        StripDeriv {
            cf,
            cm_c4: d.cm_c4,
            cm: moment(d.cm_c4, cf),
            cnc: d.cnc + cr * (ensy * dv.y + ensz * dv.z),
            cl: -cf.x * sina + cf.z * cosa,
            cd: cf.x * cosa + cf.z * sina,
            cy: cf.y,
        }
    };
    let d = Derivs {
        u: std::array::from_fn(|n| step(&derivs.u[n], &v.dcvf_d.u[n])),
        d: derivs
            .d
            .iter()
            .zip(&v.dcvf_d.d)
            .map(|(a, b)| step(a, b))
            .collect(),
        g: derivs
            .g
            .iter()
            .zip(&v.dcvf_d.g)
            .map(|(a, b)| step(a, b))
            .collect(),
    };
    (f, d)
}

/// [`strip_viscous`] and [`add_viscous`] on every strip of `mesh` with a
/// polar (`LVISCSTRP`), when `lvisc` (AVL's `LVISC`, on whenever the file
/// has a `CDCL`) is set: `forces` and `derivs` are updated in place, and
/// each strip's `CDV_LSTRP` returned (0 without viscous drag).
///
/// # Errors
/// If a strip's polar is out of order.
///
/// # Panics
/// If `forces` or `derivs` does not hold one entry per strip.
pub fn strips_viscous(
    mesh: &Mesh,
    forces: &mut [StripForce],
    derivs: &mut [Derivs<StripDeriv>],
    flow: &Flow,
    xyzref: [f64; 3],
    alpha: f64,
    lvisc: bool,
) -> Result<Vec<f64>, crate::cdcl::PolarOrderError> {
    assert_eq!(forces.len(), mesh.strips.len(), "one force per strip");
    assert_eq!(derivs.len(), mesh.strips.len(), "one entry per strip");
    let mut cdv = vec![0.0; mesh.strips.len()];
    for (j, s) in mesh.strips.iter().enumerate() {
        if !(lvisc && s.viscous) {
            continue;
        }
        let v = strip_viscous(s, &forces[j], &derivs[j], flow, xyzref)?;
        let (f, d) = add_viscous(s, &forces[j], &derivs[j], &v, xyzref, alpha);
        forces[j] = f;
        derivs[j] = d;
        cdv[j] = v.cdv_lstrp;
    }
    Ok(cdv)
}

/// A strip polar for [`strips_viscous_with`] and
/// [`crate::exec::Prepared::solve_with_polars`]: strip `j`'s `cd` and
/// `dcd/dcl` (or `cm` and `dcm/dcl`) at lift coefficient `cl`, `None` for
/// none.
pub type StripPolarFn<'a> = dyn Fn(usize, f64) -> Option<(f64, f64)> + 'a;

/// A strip's force and sensitivities with a section pitching moment
/// added (VOLAR's own, improvement plan P6; not in AVL): `section(cl)`
/// gives the section's `cm` and `dcm/dcl` at the strip's lift coefficient
/// (the one AVL's `CDCL` call sees, from `force` before any viscous drag),
/// and the moment `cm |V_eff|^2` acts about the strip's spanwise axis
/// (`ESS`), in the strip's normalization (strip area times chord), on
/// both the quarter-chord and the reference-point moments. The moment the
/// lattice gives the strip's camber line, `camber |V_eff . x|^2` about its
/// spanwise axis in the Trefftz plane ([`crate::camber::camber_moment`]),
/// is taken out for it: the section's `cm` holds it already (T3171).
/// `None` when `section` gives none.
#[must_use]
pub fn section_moment(
    strip: &volar_geom::mesh::Strip,
    force: &StripForce,
    derivs: &Derivs<StripDeriv>,
    flow: &Flow,
    xyzref: [f64; 3],
    camber: f64,
    section: impl FnOnce(f64) -> Option<(f64, f64)>,
) -> Option<(Vec3, Derivs<Vec3>)> {
    let cr = strip.chord;
    let rc4 = Vec3::new(strip.le.x + 0.25 * cr, strip.le.y, strip.le.z);
    let rrot = Vec3::new(rc4.x - xyzref[0], rc4.y - xyzref[1], rc4.z - xyzref[2]);
    let veff = add(flow.vinf, cross(rrot, flow.wrot));
    let units: [Vec3; 3] = [
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    ];
    let veff_u: [Vec3; UNITS] = std::array::from_fn(|n| {
        if n < 3 {
            units[n]
        } else {
            cross(rrot, units[n - 3])
        }
    });
    let dot = |a: Vec3, b: Vec3| a.x * b.x + a.y * b.y + a.z * b.z;
    let (ul, ul_u) = lift_direction(strip, flow.vinf);
    let cf = force.cf;
    let clv = dot(ul, cf);
    let (cm, dcm) = section(clv)?;
    let v2 = dot(veff, veff);
    let e = strip.spanwise;
    let scale = |k: f64| Vec3::new(e.x * k, e.y * k, e.z * k);
    // The camber's part is through the flow along the chord, both in the
    // vortices' strengths and in their lift.
    let less = |k: f64| {
        let k = -camber * k;
        Vec3::new(0.0, strip.trefftz_normal_z * k, -strip.trefftz_normal_y * k)
    };
    let du: [Vec3; UNITS] = std::array::from_fn(|n| {
        let clv_u = dot(ul, derivs.u[n].cf) + dot(ul_u[n], cf);
        add(
            scale(dcm * clv_u * v2 + cm * 2.0 * dot(veff, veff_u[n])),
            less(2.0 * veff.x * veff_u[n].x),
        )
    });
    let q = |d: &StripDeriv| scale(dcm * dot(ul, d.cf) * v2);
    Some((
        add(scale(cm * v2), less(veff.x * veff.x)),
        Derivs {
            u: du,
            d: derivs.d.iter().map(q).collect(),
            g: derivs.g.iter().map(q).collect(),
        },
    ))
}

/// [`strips_viscous`] with each strip's profile drag from `polar(j, cl)`
/// (`cd` and `dcd/dcl` of strip `j` at its lift coefficient, `None` for
/// no profile drag) instead of the strips' `CDCL` (VOLAR's polar tables,
/// improvement plan P6): every strip is asked, viscous in AVL's sense or
/// not. With `moment`, each strip also gets its [`section_moment`]
/// (`moment(j, cl)` gives `cm` and `dcm/dcl`), at the Prandtl-Glauert
/// factor `beta`.
///
/// # Panics
/// If `forces` or `derivs` does not hold one entry per strip.
pub fn strips_viscous_with(
    mesh: &Mesh,
    forces: &mut [StripForce],
    derivs: &mut [Derivs<StripDeriv>],
    flow: &Flow,
    xyzref: [f64; 3],
    alpha: f64,
    polar: &StripPolarFn<'_>,
    (moment, beta): (Option<&StripPolarFn<'_>>, f64),
) -> Vec<f64> {
    assert_eq!(forces.len(), mesh.strips.len(), "one force per strip");
    assert_eq!(derivs.len(), mesh.strips.len(), "one entry per strip");
    let mut cdv = vec![0.0; mesh.strips.len()];
    for (j, s) in mesh.strips.iter().enumerate() {
        let couple = moment.and_then(|m| {
            let camber = crate::camber::camber_moment(mesh, j, beta);
            section_moment(s, &forces[j], &derivs[j], flow, xyzref, camber, |cl| {
                m(j, cl)
            })
        });
        let v = strip_viscous_with(s, &forces[j], &derivs[j], flow, xyzref, |cl| {
            polar(j, cl).ok_or(())
        });
        if let Ok(v) = v {
            let (f, d) = add_viscous(s, &forces[j], &derivs[j], &v, xyzref, alpha);
            forces[j] = f;
            derivs[j] = d;
            cdv[j] = v.cdv_lstrp;
        }
        if let Some((m, dm)) = couple {
            let f = &mut forces[j];
            f.cm_c4 = add(f.cm_c4, m);
            f.cm = add(f.cm, m);
            let d = &mut derivs[j];
            for (x, y) in d.u.iter_mut().zip(&dm.u) {
                x.cm_c4 = add(x.cm_c4, *y);
                x.cm = add(x.cm, *y);
            }
            for (x, y) in d.d.iter_mut().zip(&dm.d).chain(d.g.iter_mut().zip(&dm.g)) {
                x.cm_c4 = add(x.cm_c4, *y);
                x.cm = add(x.cm, *y);
            }
        }
    }
    cdv
}
