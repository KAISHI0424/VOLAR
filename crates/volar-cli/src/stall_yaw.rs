//! The strips' yawing moment at a decambered state and its derivatives
//! (T3703), for `volar stall --damping`: past stall the wing's drag, not its
//! lift, says which way ailerons and a roll turn the nose.

use volar_aero::decamber::{Decambered, StateDerivative, StateVariable, StripCamber, StripSection};
use volar_aero::polar::StripWeight;
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::decambered::{strip_drag, strip_induced_drag};
use crate::stall_table::{SectionsAround, derivative_of};

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

/// The yawing moment coefficient about the stability axis (nose right
/// positive, as AVL's `Cn'`, on the file's `Sref` and `Bref`) of the strips'
/// lift `cl` and drag `cd` (profile and induced) in the flow that `flow` gives
/// at a strip's arm from the reference point, `alpha` (radians) setting the
/// axis: each strip's lift stands at a right angle to its own flow and to its
/// span in the Trefftz plane, and its drag goes along its own flow, both at
/// its quarter chord. So the lift of a wing going down in a roll leans
/// forward. The sideslip and the bodies are left out.
fn moment(
    (file, mesh): (&AvlFile, &Mesh),
    (cl, cd): (&[f64], &[f64]),
    alpha: f64,
    reference: [f64; 3],
    flow: impl Fn(Vec3) -> Vec3,
) -> f64 {
    let wind = volar_aero::vinfab(alpha, 0.0).v;
    let strip = |(i, s): (usize, &volar_geom::mesh::Strip)| {
        let arm = Vec3::new(
            s.le.x + 0.25 * s.chord - reference[0],
            s.le.y - reference[1],
            s.le.z - reference[2],
        );
        let flow = flow(arm);
        // Along the span, at a right angle to the freestream.
        let (ny, nz) = (s.trefftz_normal_y, s.trefftz_normal_z);
        let span = Vec3::new(ny * wind.z, nz, -ny * wind.x);
        let up = cross(flow, span);
        let force = |up: f64, along: f64| cl[i] * up + cd[i] * along;
        let force = Vec3::new(
            force(up.x, flow.x),
            force(up.y, flow.y),
            force(up.z, flow.z),
        );
        let m = cross(arm, force);
        // The stability axes' z in the file's axes, up.
        (m.z * wind.x - m.x * wind.z) * s.chord * s.width
    };
    let sum: f64 = mesh.strips.iter().enumerate().map(strip).sum();
    -sum / (file.header.sref_used() * file.header.bref_used())
}

/// The yawing moment coefficient of the state `point`'s strips from their lift
/// `cl` and drag `cd` (profile and induced), in the flow each strip meets at
/// the state's rotation.
#[must_use]
pub fn stability_yaw(
    model: (&AvlFile, &Mesh),
    of: (&[f64], &[f64]),
    point: &OperatingPoint,
) -> f64 {
    let wind = volar_aero::vinfab(point.alpha, 0.0).v;
    moment(model, of, point.alpha, point.xyz_ref, |arm| {
        let turn = cross(arm, point.wrot);
        Vec3::new(wind.x + turn.x, wind.y + turn.y, wind.z + turn.z)
    })
}

/// How each strip's profile drag ([`strip_drag`]) goes with the lift and the
/// decambering that change by `change`: along the line between the two rows of
/// its polar (as its lift's slope is taken), or its `CDCL`'s.
fn drag_change(
    sections: &[Option<StripSection>],
    weights: &[StripWeight],
    solution: &Decambered,
    change: &StateDerivative,
) -> Vec<f64> {
    let strip = |(i, s): (usize, &Option<StripSection>)| {
        let Some(s) = s else {
            let slope = weights[i].cdcl_drag(solution.cl[i]);
            return slope.map_or(0.0, |(_, slope)| slope * change.cl[i]);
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
        slope * (change.cl[i] / s.curve.slope - change.delta[i])
    };
    sections.iter().enumerate().map(strip).collect()
}

/// What the derivatives of [`stability_yaw`] at a decambered state need.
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

    /// The moment's change from the strips' `change`, with `own` more profile
    /// drag, in the state's own flow.
    fn strips(&self, change: &StateDerivative, own: &[f64]) -> f64 {
        // The induced drag is quadratic in the lift, so the difference of two
        // states as far to each side is its derivative.
        let beside = |sign: f64| -> Vec<f64> {
            let cl = self.solution.cl.iter().zip(&change.cl);
            let cl: Vec<f64> = cl.map(|(cl, d)| cl + sign * d).collect();
            self.induced(&cl)
        };
        let (more, less) = (beside(1.0), beside(-1.0));
        let profile = drag_change(self.sections, self.weights, self.solution, change);
        let cd: Vec<f64> = (0..own.len())
            .map(|i| 0.5 * (more[i] - less[i]) + profile[i] + own[i])
            .collect();
        stability_yaw(self.model, (&change.cl, &cd), self.point)
    }

    /// `Cnp`: per unit `p'b/2V`, the roll rate about the stability axis;
    /// `None` where the strips' equations have no slope.
    #[must_use]
    pub fn roll_rate(&self) -> Option<f64> {
        let (file, mesh) = self.model;
        let wind = volar_aero::vinfab(self.point.alpha, 0.0).v;
        let turn = -2.0 / file.header.bref_used();
        let axis = Vec3::new(turn * wind.x, 0.0, turn * wind.z);
        let of = |variable| {
            let (p, d) = (self.point, self.solution);
            derivative_of(
                (self.prep, mesh, self.camber),
                p,
                (self.sections, d),
                variable,
                None,
            )
        };
        let (x, z) = (of(StateVariable::RotationX)?, of(StateVariable::RotationZ)?);
        let both = |x: &[f64], z: &[f64]| -> Vec<f64> {
            let both = x.iter().zip(z);
            both.map(|(x, z)| axis.x * x + axis.z * z).collect()
        };
        let change = StateDerivative {
            delta: both(&x.delta, &z.delta),
            cl: both(&x.cl, &z.cl),
            wing: axis.x * x.wing + axis.z * z.wing,
        };
        // The strips' own forces, turned with the flow they meet.
        let cl = &self.solution.cl;
        let profile = strip_drag(self.sections, self.weights, self.solution);
        let cd = self.induced(cl).into_iter().zip(profile);
        let cd: Vec<f64> = cd.map(|(i, p)| i + p.unwrap_or(0.0)).collect();
        let (alpha, reference) = (self.point.alpha, self.point.xyz_ref);
        let turned = moment(self.model, (cl, &cd), alpha, reference, |arm| {
            cross(arm, axis)
        });
        Some(self.strips(&change, &vec![0.0; cl.len()]) + turned)
    }

    /// `Cn_d`: per degree of control `control` (from 0), whose `change` of the
    /// strips is known; `around` as in
    /// [`crate::stall_table::roll_derivatives`], for the drag of its polars.
    #[must_use]
    pub fn control(&self, change: &StateDerivative, around: Option<&SectionsAround>) -> f64 {
        let own = match around {
            Some((below, above, apart)) => {
                let cd = |s: &[_]| strip_drag(s, self.weights, self.solution);
                let both = cd(below).into_iter().zip(cd(above));
                both.map(|(b, a)| (a.unwrap_or(0.0) - b.unwrap_or(0.0)) / apart)
                    .collect()
            }
            None => vec![0.0; change.cl.len()],
        };
        self.strips(change, &own)
    }
}
