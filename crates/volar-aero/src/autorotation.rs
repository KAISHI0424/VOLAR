//! Autorotation (T3381): the steady roll rate that a stalled wing settles at
//! once something has dropped one side. Past stall the side that goes down
//! sees a larger angle of attack and can lose lift by it, so that the strips'
//! rolling moment drives the roll on instead of stopping it, until the rate
//! is large enough that the moment is zero again.
//!
//! The rolling states are followed from rate zero in small steps, each one
//! decambered from the last ([`crate::decamber::decamber`]). It is quasi-steady: each rate is a
//! steady roll about the stability axis at a constant angle of attack, without
//! the lag of a real section's stall, the strips' drag or the wake's own twist.

use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;

use crate::decamber::{
    DecamberError, DecamberOptions, Decambered, StateVariable, StripCamber, StripSection,
    decamber_tightly, state_derivative,
};
use crate::exec::{OperatingPoint, Prepared};

/// The step of p'b/2V from one state to the next.
pub const RATE_STEP: f64 = 0.01;
/// The largest p'b/2V looked at: the tips then move at half the flight speed.
pub const RATE_LIMIT: f64 = 0.5;
/// A roll that drives itself from rate zero and settles below this p'b/2V,
/// which turns the flow at the tips by 0.14 deg, counts as none: right where
/// `Clp` changes its sign it settles anywhere above zero.
pub const SMALLEST_RATE: f64 = 0.25 * RATE_STEP;
/// A rolling moment coefficient this small is zero.
const NO_MOMENT: f64 = 1e-11;
/// Two rates this close are one: a moment that changes sign between them
/// jumps.
const SAME_RATE: f64 = 1e-13;
/// The strips' residuals are solved to this where they can be.
const TIGHT: f64 = 1e-13;

/// The rolling moment coefficient of the strips' lift coefficients `cl` about
/// the stability axis at the angle of attack `alpha` (radians) through
/// `reference`: each strip's lift at its quarter chord, at a right angle to
/// the freestream along its normal in the Trefftz plane, on the file's `Sref`
/// and `Bref`; positive for the right wing down, as AVL's `Cl'`. The drag is
/// left out.
#[must_use]
pub fn stability_roll(
    (file, mesh): (&AvlFile, &Mesh),
    cl: &[f64],
    alpha: f64,
    reference: [f64; 3],
) -> f64 {
    let wind = crate::vinfab(alpha, 0.0).v;
    let moment: f64 = cl
        .iter()
        .zip(&mesh.strips)
        .map(|(c, s)| {
            let x = s.le.x + 0.25 * s.chord - reference[0];
            let (y, z) = (s.le.y - reference[1], s.le.z - reference[2]);
            let up = z * wind.x - x * wind.z;
            c * s.chord * s.width * (y * s.trefftz_normal_z - up * s.trefftz_normal_y)
        })
        .sum();
    -moment / (file.header.sref_used() * file.header.bref_used())
}

/// `point` with the roll rate `rate` (p'b/2V about the stability axis,
/// positive for the right wing down) added to its rotation.
#[must_use]
pub fn rolling(point: &OperatingPoint, rate: f64, bref: f64) -> OperatingPoint {
    let wind = crate::vinfab(point.alpha, 0.0).v;
    // AVL's x axis points aft, so a positive roll turns the other way.
    let turn = -2.0 * rate / bref;
    let w = point.wrot;
    OperatingPoint {
        wrot: Vec3::new(w.x + turn * wind.x, w.y, w.z + turn * wind.z),
        ..point.clone()
    }
}

/// The derivative of [`stability_roll`] with p'b/2V about the stability axis
/// at the decambered state `solution` of `point`.
///
/// # Errors
/// As [`state_derivative`].
pub fn roll_damping(
    prepared: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    camber: &StripCamber,
    point: &OperatingPoint,
    sections: &[Option<StripSection>],
    solution: &Decambered,
) -> Result<f64, DecamberError> {
    let along = |variable| {
        let d = state_derivative(prepared, mesh, camber, point, sections, solution, variable)?;
        let r = point.xyz_ref;
        Ok(stability_roll((file, mesh), &d.cl, point.alpha, r))
    };
    let wind = crate::vinfab(point.alpha, 0.0).v;
    let (x, z) = (
        along(StateVariable::RotationX)?,
        along(StateVariable::RotationZ)?,
    );
    Ok(-2.0 / file.header.bref_used() * (wind.x * x + wind.z * z))
}

/// A steady autorotation ([`autorotation`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Autorotation {
    /// The p'b/2V from which the moment drives the roll on, to one
    /// [`RATE_STEP`]: the last one that does not. 0 when a roll below one step
    /// does, otherwise what a gust or a wing drop has to give first.
    pub from: f64,
    /// The p'b/2V the wing settles at, of the sign of the side asked for.
    pub rate: f64,
    /// The rolling moment coefficient there ([`stability_roll`]): zero to
    /// 1e-11, or where it jumps through zero, its value just before.
    pub moment: f64,
    /// The moment's derivative with p'b/2V there, negative; `None` where the
    /// moment jumps through zero, because a strip stalls or recovers at that
    /// very rate: the wing then hangs at the jump.
    pub damping: Option<f64>,
    /// The strips there.
    pub solution: Decambered,
}

/// What [`autorotation`] found.
#[derive(Debug, Clone, PartialEq)]
pub struct AutorotationSearch {
    /// The first steady rate that the roll is driven to, `None` when no rate
    /// up to `to` drives it, or it is still driven there.
    pub found: Option<Autorotation>,
    /// As [`Autorotation::from`], also when the roll is still driven at `to`.
    pub driven_from: Option<f64>,
    /// The largest p'b/2V whose state was solved.
    pub to: f64,
    /// Why the search ended before [`RATE_LIMIT`]: the next state has no
    /// solution, or a strip leaves its polar.
    pub stopped: Option<DecamberError>,
}

/// A rolling state: its rate, the moment on the side asked for (positive
/// drives the roll on) and the strips.
#[derive(Clone)]
struct Rolling {
    rate: f64,
    push: f64,
    strips: Decambered,
}

/// How a step ends that starts with the roll driven on.
enum Crossing {
    /// The state without a moment.
    Zero(Rolling),
    /// The last state before the moment jumps through zero.
    Jump(Rolling),
    /// The state at the step's end, which still drives the roll.
    DrivenOn(Rolling),
}

/// The steady rate of roll that the wing at `point`, whose strips without the
/// roll are `solution`, settles at when its right wing drops (`right`) or its
/// left: from rate zero in steps of [`RATE_STEP`], each state decambered from
/// the last one, to the first rate where the strips' rolling moment
/// ([`stability_roll`]) goes from driving the roll on to stopping it. A moment
/// that is there without a roll (sideslip, ailerons) counts, so for a wing
/// that is not stalled this is the rate its ailerons hold. A roll that drives
/// itself from rate zero but settles within the first step is found where no
/// step drives it on, from a rate of [`SMALLEST_RATE`] (T3498); any other
/// driving moment that begins and ends within one step is not seen.
///
/// Past stall a state has more than one solution, so the rate belongs to the
/// states that lead to it, as a stall curve's lift does.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn autorotation(
    prepared: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    camber: &StripCamber,
    point: &OperatingPoint,
    sections: &[Option<StripSection>],
    solution: &Decambered,
    options: DecamberOptions,
    right: bool,
) -> AutorotationSearch {
    search(
        prepared,
        (file, mesh),
        camber,
        point,
        sections,
        (solution, None),
        options,
        right,
    )
}

/// The next steady rate past `found`, which [`autorotation`] or this function
/// gave with the same model, state and side (T3511): a push that takes the
/// wing past the first rate, at least to [`Autorotation::from`] of the next
/// one, makes it settle there. The states go on from `found`'s own.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn autorotation_beyond(
    prepared: &Prepared,
    model: (&AvlFile, &Mesh),
    camber: &StripCamber,
    point: &OperatingPoint,
    sections: &[Option<StripSection>],
    found: &Autorotation,
    options: DecamberOptions,
    right: bool,
) -> AutorotationSearch {
    let start = (&found.solution, Some(found));
    search(
        prepared, model, camber, point, sections, start, options, right,
    )
}

/// [`autorotation`] from the state without a roll, or
/// [`autorotation_beyond`] from the one that a search has found.
#[allow(clippy::too_many_arguments)]
fn search(
    prepared: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    camber: &StripCamber,
    point: &OperatingPoint,
    sections: &[Option<StripSection>],
    (solution, beyond): (&Decambered, Option<&Autorotation>),
    options: DecamberOptions,
    right: bool,
) -> AutorotationSearch {
    let side = if right { 1.0 } else { -1.0 };
    let bref = file.header.bref_used();
    let designs = vec![0.0; mesh.n_designs];
    let vinf = crate::vinfab(point.alpha, point.beta).v;
    let push =
        |d: &Decambered| side * stability_roll((file, mesh), &d.cl, point.alpha, point.xyz_ref);
    let state = |rate: f64, start: &[f64]| -> Result<Rolling, DecamberError> {
        let p = rolling(point, side * rate, bref);
        let cl0 = prepared.strip_cl0(mesh, &p, &designs);
        let s = camber.matrix(mesh, vinf, p.wrot);
        // Right where a strip's branch ends the residuals may stay above it.
        let strips = decamber_tightly(&cl0, &s, sections, start, TIGHT, options)?;
        Ok(Rolling {
            rate,
            push: push(&strips),
            strips,
        })
    };
    // Between a state that drives the roll and the next, which does not: where
    // the moment is zero or jumps through it, or that the strips drive the
    // roll as far as the next state after all when they are followed there in
    // smaller steps.
    let crossing = |a: &Rolling, b: &Rolling| -> Result<Crossing, DecamberError> {
        let (mut low, mut high) = (a.clone(), b.clone());
        loop {
            let from = low.rate;
            // Halving the interval in turns with the straight line through its
            // ends, which finds the zero of a moment made of straight pieces.
            let mut halve = false;
            while high.rate - low.rate > SAME_RATE {
                let part = if halve {
                    0.5
                } else {
                    low.push / (low.push - high.push)
                };
                let rate = low.rate + part * (high.rate - low.rate);
                let between = low.rate < rate && rate < high.rate;
                if !between && halve {
                    break;
                }
                halve = !halve;
                if !between {
                    continue;
                }
                let mid = state(rate, &low.strips.delta)?;
                if mid.push.abs() <= NO_MOMENT {
                    return Ok(Crossing::Zero(mid));
                }
                if mid.push > 0.0 {
                    low = mid;
                } else {
                    high = mid;
                }
            }
            high = state(b.rate, &low.strips.delta)?;
            if high.push > NO_MOMENT {
                return Ok(Crossing::DrivenOn(high));
            }
            if low.rate - from <= SAME_RATE {
                return Ok(Crossing::Jump(low));
            }
        }
    };
    let mut search = AutorotationSearch {
        found: None,
        driven_from: None,
        to: beyond.map_or(0.0, |found| found.rate),
        stopped: None,
    };
    let mut last = Rolling {
        rate: beyond.map_or(0.0, |found| side * found.rate),
        push: push(solution),
        strips: solution.clone(),
    };
    if beyond.is_none() && last.push > NO_MOMENT {
        search.driven_from = Some(0.0);
    }
    let settled = |at: Rolling, jumps: bool, from: f64| -> Result<Autorotation, DecamberError> {
        let p = rolling(point, side * at.rate, bref);
        let of = (file, mesh);
        let damping = || roll_damping(prepared, of, camber, &p, sections, &at.strips);
        Ok(Autorotation {
            from,
            rate: side * at.rate,
            moment: side * at.push,
            damping: if jumps { None } else { Some(damping()?) },
            solution: at.strips,
        })
    };
    let steps = (RATE_LIMIT / RATE_STEP).round() as usize;
    let passed = (last.rate / RATE_STEP).floor() as usize;
    for k in passed + 1..=steps {
        let next = state(RATE_STEP * k as f64, &last.strips.delta);
        let ended = next.and_then(|next| {
            search.to = side * next.rate;
            if search.driven_from.is_none() && next.push > NO_MOMENT {
                search.driven_from = Some(side * last.rate + 0.0);
            } else if let Some(from) = search.driven_from
                && next.push <= NO_MOMENT
            {
                let ends = if next.push < -NO_MOMENT {
                    crossing(&last, &next)?
                } else {
                    Crossing::Zero(next)
                };
                let (at, jumps) = match ends {
                    Crossing::Zero(at) => (at, false),
                    Crossing::Jump(at) => (at, true),
                    Crossing::DrivenOn(next) => {
                        last = next;
                        return Ok(false);
                    }
                };
                search.found = Some(settled(at, jumps, from)?);
                return Ok(true);
            }
            last = next;
            Ok(false)
        });
        match ended {
            Ok(false) => {}
            Ok(true) => break,
            Err(e) => {
                search.stopped = Some(e);
                break;
            }
        }
    }
    // T3498: no step drives the roll. Whether it drives itself from rate zero
    // is in its damping there, and it then settles within the first step.
    let slow = || -> Result<Option<Autorotation>, DecamberError> {
        let of = (file, mesh);
        let damping = roll_damping(prepared, of, camber, point, sections, solution)?;
        if damping <= 0.0 {
            return Ok(None);
        }
        let first = state(RATE_STEP, &solution.delta)?;
        let mut rate = first.rate;
        while rate > SMALLEST_RATE {
            rate *= 0.5;
            let small = state(rate, &solution.delta)?;
            if small.push > NO_MOMENT {
                return match crossing(&small, &first)? {
                    Crossing::Zero(at) => settled(at, false, 0.0).map(Some),
                    Crossing::Jump(at) => settled(at, true, 0.0).map(Some),
                    Crossing::DrivenOn(_) => Ok(None),
                };
            }
        }
        Ok(None)
    };
    if beyond.is_none()
        && search.driven_from.is_none()
        && search.to != 0.0
        && push(solution).abs() <= NO_MOMENT
        && let Ok(Some(found)) = slow()
    {
        search.driven_from = Some(0.0);
        search.found = Some(found);
    }
    search
}
