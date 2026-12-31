//! The strips' rolling and yawing moment at a decambered state and their
//! derivatives (T3703, T3706), for `volar stall --damping`: past stall the wing's drag, not its
//! lift, says which way ailerons and a roll turn the nose.

use volar_aero::autorotation::{Autorotation, rolling};
use volar_aero::decamber::{
    Decambered, StateDerivative, StateVariable, StripCamber, StripSection, windy_derivative,
};
use volar_aero::polar::StripWeight;
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::{Mesh, Strip};
use volar_io::avl::AvlFile;

use crate::decambered::{strip_drag, strip_induced_drag};
use crate::stall_table::SectionsAround;

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

/// A strip's quarter chord from `reference`.
fn arm(s: &Strip, reference: [f64; 3]) -> Vec3 {
    Vec3::new(
        s.le.x + 0.25 * s.chord - reference[0],
        s.le.y - reference[1],
        s.le.z - reference[2],
    )
}

/// The rolling and the yawing moment coefficient about the stability axes
/// (right wing down and nose right positive, as AVL's `Cl'` and `Cn'`, on the
/// file's `Sref` and `Bref`) of the strips' lift `cl` and drag `cd` (profile
/// and induced) in the flow that `flow` gives at a strip's arm from the
/// reference point, `alpha` (radians) setting the axes: each strip's lift
/// stands at a right angle to its own flow and to its span in the Trefftz
/// plane, and its drag goes along its own flow, both at its quarter chord. So
/// the lift of a wing going down in a roll leans forward. The rolling moment
/// leaves the drag out, as [`volar_aero::autorotation::stability_roll`] does;
/// both leave out the sideslip and the bodies.
fn moments(
    (file, mesh): (&AvlFile, &Mesh),
    (cl, cd): (&[f64], &[f64]),
    alpha: f64,
    reference: [f64; 3],
    flow: impl Fn(Vec3) -> Vec3,
) -> [f64; 2] {
    let wind = volar_aero::vinfab(alpha, 0.0).v;
    let of = |(i, s): (usize, &Strip)| {
        let arm = arm(s, reference);
        let flow = flow(arm);
        // Along the span, at a right angle to the freestream.
        let (ny, nz) = (s.trefftz_normal_y, s.trefftz_normal_z);
        let span = Vec3::new(ny * wind.z, nz, -ny * wind.x);
        let (up, along) = (cross(arm, cross(flow, span)), cross(arm, flow));
        let area = s.chord * s.width;
        // The stability axes' z in the file's axes, up.
        let yaw = |m: Vec3| m.z * wind.x - m.x * wind.z;
        let roll = up.x * wind.x + up.z * wind.z;
        [
            cl[i] * roll * area,
            (cl[i] * yaw(up) + cd[i] * yaw(along)) * area,
        ]
    };
    let all = mesh.strips.iter().enumerate().map(of);
    let sum = all.fold([0.0; 2], |s, m| [s[0] + m[0], s[1] + m[1]]);
    sum.map(|m| -m / (file.header.sref_used() * file.header.bref_used()))
}

/// The rolling moment coefficient of the state `point`'s strips from their
/// lift `cl` and the yawing moment coefficient from it and their drag `cd`
/// (profile and induced), in the flow each strip meets at the state's rotation.
#[must_use]
pub fn stability_moments(
    model: (&AvlFile, &Mesh),
    of: (&[f64], &[f64]),
    point: &OperatingPoint,
) -> [f64; 2] {
    let wind = volar_aero::vinfab(point.alpha, 0.0).v;
    let flow = |arm| {
        let turn = cross(arm, point.wrot);
        Vec3::new(wind.x + turn.x, wind.y + turn.y, wind.z + turn.z)
    };
    moments(model, of, point.alpha, point.xyz_ref, flow)
}

/// The yawing moment in a steady roll ([`rolling_yaw`]) and how it goes with a
/// yaw rate that comes to the roll.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpinYaw {
    /// The yawing moment coefficient.
    pub cn: f64,
    /// `Cnr` there (T3724): its change per unit `r'b/2V` with the roll rate
    /// held, so that `-cn / cnr` is the first estimate of the yaw rate that the
    /// roll turns into; `None` where the strips' equations have no slope.
    pub cnr: Option<f64>,
}

/// The yawing moment coefficient of the wing in its steady roll `found`
/// (T3705): [`stability_moments`] of the strips there, with `sections` for
/// their profile drag and the state `point` without the roll. Positive for the
/// nose to the right, so of the sign of the roll where it turns a dropped wing
/// into a spin. As in the search, a strip's own speed is the freestream's: the
/// roll adds to it only by its square. With `prep` and `camber`, the setup and its
/// strips' camber solutions, its slope with a yaw rate.
#[must_use]
pub fn rolling_yaw(
    (model, prep, camber): ((&AvlFile, &Mesh), &Prepared, &StripCamber),
    weights: &[StripWeight],
    point: &OperatingPoint,
    sections: &[Option<StripSection>],
    found: &Autorotation,
) -> SpinYaw {
    let at = rolling(point, found.rate, model.0.header.bref_used());
    let strips = &found.solution;
    let induced = strip_induced_drag(model, &strips.cl, point.mach);
    let profile = strip_drag(sections, weights, strips);
    let cd = induced.iter().zip(profile);
    let cd: Vec<f64> = cd.map(|(i, p)| i + p.unwrap_or(0.0)).collect();
    let state = YawState {
        model,
        prep,
        camber,
        weights,
        point: &at,
        sections,
        solution: strips,
    };
    SpinYaw {
        cn: stability_moments(model, (&strips.cl, &cd), &at)[1],
        cnr: state.yaw_rate().map(|[_, yaw]| yaw),
    }
}

/// How each strip's profile drag ([`strip_drag`]) goes with the lift and the
/// decambering that change by `cl` and
/// `delta`: along the line between the two rows of
/// its polar (as its lift's slope is taken), or its `CDCL`'s.
fn drag_change(
    sections: &[Option<StripSection>],
    weights: &[StripWeight],
    solution: &Decambered,
    (cl, delta): (&[f64], &[f64]),
) -> Vec<f64> {
    let strip = |(i, s): (usize, &Option<StripSection>)| {
        let Some(s) = s else {
            let slope = weights[i].cdcl_drag(solution.cl[i]);
            return slope.map_or(0.0, |(_, slope)| slope * cl[i]);
        };
        let set = s.turned();
        let last = set.alpha.len() - 1;
        if last == 0 {
            return 0.0;
        }
        let at = s.curve.effective_alpha(solution.cl[i], solution.delta[i]);
        let at = at.to_degrees();
        let k = set.alpha.partition_point(|a| *a <= at).clamp(1, last);
        let apart = (set.alpha[k] - set.alpha[k - 1]).to_radians();
        let slope = (set.cd[k] - set.cd[k - 1]) / apart;
        slope * (cl[i] / s.curve.slope - delta[i])
    };
    sections.iter().enumerate().map(strip).collect()
}

/// What the derivatives of [`stability_moments`] at a decambered state need.
#[derive(Debug)]
pub struct YawState<'a> {
    /// The model's file and lattice.
    pub model: (&'a AvlFile, &'a Mesh),
    /// Its setup.
    pub prep: &'a Prepared,
    /// Its strips' camber solutions.
    pub camber: &'a StripCamber,
    /// Its strips' `CDCL`s.
    pub weights: &'a [StripWeight],
    /// The state.
    pub point: &'a OperatingPoint,
    /// The strips' sections there.
    pub sections: &'a [Option<StripSection>],
    /// The strips' lift and decambering there.
    pub solution: &'a Decambered,
}

impl YawState<'_> {
    /// Every strip's induced drag, of the lift `cl`.
    fn induced(&self, cl: &[f64]) -> Vec<f64> {
        strip_induced_drag(self.model, cl, self.point.mach)
    }

    /// How the strips' induced drag goes with their lift's `change`: it is
    /// quadratic in the lift, so the difference of two states as far to each
    /// side is its derivative.
    fn induced_change(&self, change: &[f64]) -> Vec<f64> {
        let beside = |sign: f64| -> Vec<f64> {
            let cl = self.solution.cl.iter().zip(change);
            let cl: Vec<f64> = cl.map(|(cl, d)| cl + sign * d).collect();
            self.induced(&cl)
        };
        let both = beside(1.0).into_iter().zip(beside(-1.0));
        both.map(|(more, less)| 0.5 * (more - less)).collect()
    }

    /// The rolling and the yawing moment per unit of the rotation `axis` in
    /// the file's axes; `None` where the strips' equations have no slope.
    fn rotation(&self, axis: Vec3) -> Option<[f64; 2]> {
        let (model, point) = (self.model, self.point);
        let (mesh, solution) = (model.1, self.solution);
        let wind = volar_aero::vinfab(point.alpha, 0.0).v;
        // How much faster each strip's wind is.
        let faster = |axis: Vec3| -> Vec<f64> {
            let of = |s: &Strip| {
                let turn = cross(arm(s, point.xyz_ref), axis);
                turn.x * wind.x + turn.z * wind.z
            };
            mesh.strips.iter().map(of).collect()
        };
        let along = |variable, unit| {
            let of = (self.prep, mesh, self.camber, point);
            let (sections, faster) = (self.sections, faster(unit));
            windy_derivative(
                of.0, of.1, of.2, of.3, sections, solution, variable, &faster,
            )
            .ok()
        };
        let x = along(StateVariable::RotationX, Vec3::new(1.0, 0.0, 0.0))?;
        let z = along(StateVariable::RotationZ, Vec3::new(0.0, 0.0, 1.0))?;
        let both = |x: &[f64], z: &[f64]| -> Vec<f64> {
            let both = x.iter().zip(z);
            both.map(|(x, z)| axis.x * x + axis.z * z).collect()
        };
        let (dcl, ddelta) = (both(&x.cl, &z.cl), both(&x.delta, &z.delta));
        let faster = faster(axis);
        let cl = &solution.cl;
        // The section's own coefficient falls behind the lift by the speed.
        let own: Vec<f64> = (0..cl.len()).map(|i| dcl[i] - cl[i] * faster[i]).collect();
        let profile = drag_change(self.sections, self.weights, solution, (&own, &ddelta));
        let (at_rest, induced) = (self.induced_change(&dcl), self.induced(cl));
        let drag = strip_drag(self.sections, self.weights, solution);
        let drag: Vec<f64> = drag.iter().map(|d| d.unwrap_or(0.0)).collect();
        // The profile drag goes with the square of the speed, once in the
        // flow's own length below; the induced drag with the lift alone.
        let dcd: Vec<f64> = (0..cl.len())
            .map(|i| at_rest[i] + profile[i] + (drag[i] - induced[i]) * faster[i])
            .collect();
        // The strips' own forces, turned with the flow they meet.
        let cd: Vec<f64> = induced.iter().zip(&drag).map(|(i, p)| i + p).collect();
        let (alpha, reference) = (point.alpha, point.xyz_ref);
        let turned = moments(model, (cl, &cd), alpha, reference, |arm| cross(arm, axis));
        let changed = stability_moments(model, (&dcl, &dcd), point);
        Some([0, 1].map(|i| changed[i] + turned[i]))
    }

    /// The rotation of a unit of `p'b/2V` or `r'b/2V`: AVL's x axis points aft
    /// and its z axis up, so that a roll to the right and a yaw to the right
    /// both turn the other way.
    fn per_unit(&self) -> f64 {
        -2.0 / self.model.0.header.bref_used()
    }

    /// `Cnp`: the yawing moment per unit `p'b/2V`, the roll rate about the
    /// stability axis; `None` where the strips' equations have no slope.
    #[must_use]
    pub fn roll_rate(&self) -> Option<f64> {
        let wind = volar_aero::vinfab(self.point.alpha, 0.0).v;
        let turn = self.per_unit();
        let [_, yaw] = self.rotation(Vec3::new(turn * wind.x, 0.0, turn * wind.z))?;
        Some(yaw)
    }

    /// `Clr` and `Cnr` (T3706): the rolling and the yawing moment per unit
    /// `r'b/2V`, the yaw rate about the stability axis, nose right: the left
    /// wing then meets a faster wind and the right one a slower; `None` as for
    /// [`Self::roll_rate`].
    #[must_use]
    pub fn yaw_rate(&self) -> Option<[f64; 2]> {
        let wind = volar_aero::vinfab(self.point.alpha, 0.0).v;
        let turn = self.per_unit();
        self.rotation(Vec3::new(-turn * wind.z, 0.0, turn * wind.x))
    }

    /// `Cn_d`: per degree of control `control` (from 0), whose `change` of the
    /// strips is known; `around` as in
    /// [`crate::stall_table::roll_derivatives`], for the drag of its polars.
    #[must_use]
    pub fn control(&self, change: &StateDerivative, around: Option<&SectionsAround>) -> f64 {
        let of = (&change.cl[..], &change.delta[..]);
        let profile = drag_change(self.sections, self.weights, self.solution, of);
        let mut cd = self.induced_change(&change.cl);
        for (cd, profile) in cd.iter_mut().zip(profile) {
            *cd += profile;
        }
        if let Some((below, above, apart)) = around {
            let at = |s: &[_]| strip_drag(s, self.weights, self.solution);
            for (cd, (b, a)) in cd.iter_mut().zip(at(below).into_iter().zip(at(above))) {
                *cd += (a.unwrap_or(0.0) - b.unwrap_or(0.0)) / apart;
            }
        }
        stability_moments(self.model, (&change.cl, &cd), self.point)[1]
    }
}
