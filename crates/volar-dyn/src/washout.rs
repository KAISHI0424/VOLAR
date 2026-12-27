//! A damper's loop with a washout filter (T3343) or a servo's lag (T3362) as a
//! system of its own to look for modes in (a VOLAR addition): which of its
//! modes are the filter's and the servo's, and what the others are called.

use crate::eigen::{EigenError, Eigenvalue, eigenvalues};
use crate::response::{NLAGGED, NWASHED, lagged_loop, washed_loop};
use crate::sysmat::{NSYS, StateSpace};
use volar_math::Portable;

/// The loop of [`washed_loop`]: a control moves by minus a gain times a state
/// that has passed the filter `T s / (T s + 1)`.
#[derive(Debug, Clone, PartialEq)]
pub struct WashedLoop {
    /// The airplane's own system.
    a: [[f64; NSYS]; NSYS],
    /// What the control moves, a row per state.
    b: Vec<Vec<f64>>,
    state: usize,
    gain: f64,
    time: f64,
}

/// The largest part of the gain that [`WashedLoop::filter_root`] adds at once.
const WIDEST: f64 = 1.0 / 16.0;

/// The smallest part: nearer than this to where two modes meet, neither can be
/// told from the other.
const NARROWEST: f64 = 1.0 / (1u64 << 32) as f64;

impl WashedLoop {
    /// The loop from `state` to `control` of the airplane `system` with this
    /// `gain` and the filter's time constant `time` in seconds.
    ///
    /// # Panics
    /// As [`washed_loop`].
    #[must_use]
    pub fn new(
        system: &StateSpace,
        (state, control): (usize, usize),
        gain: f64,
        time: f64,
    ) -> Self {
        assert!(time > 0.0, "a washout filter's time constant of {time} s");
        assert!(state < NSYS, "state {state}");
        Self {
            a: system.a,
            b: system.b.iter().map(|row| vec![row[control]]).collect(),
            state,
            gain,
            time,
        }
    }

    /// Its system ([`washed_loop`]), the filter's state the last.
    #[must_use]
    pub fn system(&self) -> [[f64; NWASHED]; NWASHED] {
        self.at(1.0)
    }

    /// The system with this part of the gain.
    fn at(&self, part: f64) -> [[f64; NWASHED]; NWASHED] {
        let gain = part * self.gain;
        washed_loop(&self.a, &self.b, (self.state, 0), gain, self.time)
    }

    /// The eigenvalue of [`WashedLoop::system`] that is the filter's own: the
    /// one that `-1/T`, the filter's without a loop, turns into as the gain
    /// grows from zero. Which mode holds most of the filter's state does not
    /// tell it: with a slow filter and a strong yaw damper the spiral does.
    ///
    /// Where the filter's mode meets a real mode of the airplane the two are
    /// one oscillation, of which this is the half with the positive frequency;
    /// where that ends in two real roots, the
    /// faster is the filter's, so that the slower keeps its airplane's name.
    /// `None` for an endless time constant, whose filter stands still.
    ///
    /// # Errors
    /// When the eigensolver fails.
    pub fn filter_root(&self) -> Result<Option<Eigenvalue>, EigenError> {
        let own = -1.0 / self.time;
        if own == 0.0 {
            return Ok(None);
        }
        Ok(own_roots(|part| self.at(part), [own])?.map(|[root]| root))
    }
}

/// The loop of [`lagged_loop`] (T3362): that of [`WashedLoop`], or one
/// without a filter, whose control follows the damper with a servo's lag.
#[derive(Debug, Clone, PartialEq)]
pub struct LaggedLoop {
    /// The loop without the servo; an endless time for no filter.
    washed: WashedLoop,
    servo: f64,
}

/// The modes of a [`LaggedLoop`] that are not the airplane's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnRoots {
    /// The washout filter's, `None` without one.
    pub filter: Option<Eigenvalue>,
    /// The servo's.
    pub servo: Option<Eigenvalue>,
}

impl LaggedLoop {
    /// The loop from `state` to `control` of the airplane `system` with this
    /// `gain`, the time constant `time` of a washout filter (endless for none)
    /// and `servo`, that of the control's lag, both in seconds.
    ///
    /// # Panics
    /// As [`lagged_loop`].
    #[must_use]
    pub fn new(
        system: &StateSpace,
        at: (usize, usize),
        gain: f64,
        (time, servo): (f64, f64),
    ) -> Self {
        assert!(
            servo > 0.0 && servo.is_finite(),
            "a servo's time constant of {servo} s"
        );
        Self {
            washed: WashedLoop::new(system, at, gain, time),
            servo,
        }
    }

    /// Its system ([`lagged_loop`]): the airplane's states, the filter's and
    /// the servo's.
    #[must_use]
    pub fn system(&self) -> [[f64; NLAGGED]; NLAGGED] {
        self.at(1.0)
    }

    /// The system with this part of the gain.
    fn at(&self, part: f64) -> [[f64; NLAGGED]; NLAGGED] {
        let w = &self.washed;
        let lags = (w.time, self.servo);
        lagged_loop(&w.a, &w.b, (w.state, 0), part * w.gain, lags)
    }

    /// The eigenvalues of [`LaggedLoop::system`] that are the filter's and the
    /// servo's own: what `-1/T` and `-1/S` turn into as the gain grows from
    /// zero, each by the rules of [`WashedLoop::filter_root`]. Where the two
    /// meet each other they are one oscillation, which is given for both, and
    /// where that ends in two real roots the faster is the servo's.
    ///
    /// # Errors
    /// When the eigensolver fails.
    pub fn own_roots(&self) -> Result<OwnRoots, EigenError> {
        let (filter, servo) = (-1.0 / self.washed.time, -1.0 / self.servo);
        let found = if filter == 0.0 {
            own_roots(|part| self.at(part), [servo])?.map(|[servo]| (None, Some(servo)))
        } else {
            own_roots(|part| self.at(part), [servo, filter])?
                .map(|[servo, filter]| (Some(filter), Some(servo)))
        };
        let (filter, servo) = found.unwrap_or_default();
        Ok(OwnRoots { filter, servo })
    }
}

/// Two real eigenvalues that come nearer than this part of their size, and are
/// as far apart again without having become an oscillation of that frequency,
/// have passed each other (T3369).
const PASSING: f64 = 0.01;

/// Whether the real eigenvalue `root` passes the real one beside it, `other`,
/// that a loop hardly moves, as the part of the gain grows from `part`, first
/// by `step`: the part where it is past, and what it is there; `every` gives
/// the eigenvalues at a part. `None` where the two meet, and past the whole
/// gain. Where that ends while they are together, `root` is the one that is
/// further from where `other` was.
fn passed(
    every: impl Fn(f64) -> Result<Vec<Eigenvalue>, EigenError>,
    (root, other): (Eigenvalue, Eigenvalue),
    (part, mut step): (f64, f64),
) -> Result<Option<(f64, Eigenvalue)>, EigenError> {
    let far = |e: &Eigenvalue| (e.re - other.re).phypot(e.im);
    let apart = PASSING * other.re.abs();
    loop {
        let to = if part + step >= 1.0 { 1.0 } else { part + step };
        let mut near = every(to)?;
        near.retain(|e| far(e) <= 4.0 * apart);
        near.sort_by(|a, b| a.re.total_cmp(&b.re).then(b.im.total_cmp(&a.im)));
        let &[low, high] = &near[..] else {
            return Ok(None);
        };
        if low.im.abs() >= apart {
            return Ok(None);
        }
        if low.im == 0.0 && high.re - low.re >= apart {
            return Ok(Some((to, if root.re < other.re { high } else { low })));
        }
        if to == 1.0 {
            let last = if low.im != 0.0 || far(&low) > far(&high) {
                low
            } else {
                high
            };
            return Ok(Some((to, last)));
        }
        step *= 1.5;
    }
}

/// What the real eigenvalues `own` of `at(0.0)`, a loop without its gain, have
/// turned into in `at(1.0)`, with the whole of it. Of two that become one
/// oscillation both have the half with the positive frequency; of the two real
/// roots after it the first has the faster one. The modes that the loop does not
/// move are left out (T3368): in level flight a pitch damper's servo passes the
/// roll mode without the two having met. One that it moves a little, as in a
/// slow turn or for an airplane that is not quite symmetric, is passed too
/// ([`passed`]).
fn own_roots<const N: usize, const M: usize>(
    at: impl Fn(f64) -> [[f64; N]; N],
    own: [f64; M],
) -> Result<Option<[Eigenvalue; M]>, EigenError> {
    let every = |part: f64| -> Result<Vec<Eigenvalue>, EigenError> {
        let mut found = eigenvalues(&at(part), 0.0, 1.0, 1.0)?;
        found.retain(|e| e.re != 0.0 || e.im != 0.0);
        Ok(found)
    };
    let far = |a: &Eigenvalue, b: &Eigenvalue| (a.re - b.re).phypot(a.im - b.im);
    let nearest = |to: &Eigenvalue, of: &[Eigenvalue]| {
        let far = of.iter().map(|e| far(to, e));
        far.fold(f64::INFINITY, f64::min)
    };
    let without = |all: &[Eigenvalue], root: &Eigenvalue| {
        let mut rest = all.to_vec();
        if let Some(i) = rest.iter().position(|e| e == root) {
            rest.remove(i);
        }
        rest
    };
    let mut before = every(0.0)?;
    let mut now = own.map(|re| Eigenvalue { re, im: 0.0 });
    // The part's own number, not one a rounding away from it.
    let mut left = before.clone();
    for root in &mut now {
        let near = |a: &&Eigenvalue, b: &&Eigenvalue| far(a, root).total_cmp(&far(b, root));
        let Some(first) = left.iter().min_by(near).copied() else {
            return Ok(None);
        };
        *root = first;
        left = without(&left, &first);
    }
    // Those of the airplane's modes left that are the same with half the gain
    // and all of it, but for rounding: no loop that moves one gives it back.
    let gained = [every(0.5)?, every(1.0)?];
    let largest = before.iter().map(|e| e.re.phypot(e.im)).fold(0.0, f64::max);
    left.retain(|e| {
        let rounding = 1e-9 * e.re.phypot(e.im) + 1e-13 * largest;
        gained.iter().all(|g| nearest(e, g) <= rounding)
    });
    let still = left;
    let moving = |mut all: Vec<Eigenvalue>| {
        for root in &still {
            let near = |a: &&Eigenvalue, b: &&Eigenvalue| far(a, root).total_cmp(&far(b, root));
            if let Some(it) = all.iter().min_by(near).copied() {
                all = without(&all, &it);
            }
        }
        all
    };
    before = moving(before);
    let (mut part, mut step, mut least) = (0.0, WIDEST, NARROWEST);
    // Where one that is passing another is past it, and what it is there.
    let mut past: [Option<(f64, Eigenvalue)>; M] = [None; M];
    // Whether one is, or has just been, half of an oscillation, or is about to
    // be: real ones that part from one are beside each other without passing.
    let mut joined = [false; M];
    while part < 1.0 {
        for (i, root) in now.into_iter().enumerate() {
            let beside = |e: &&Eigenvalue| {
                let near = far(e, &root) < PASSING * e.re.abs();
                near && e.im == 0.0 && root.im == 0.0 && !now.contains(e)
            };
            let beside = before.iter().find(beside);
            joined[i] = root.im != 0.0 || (joined[i] && beside.is_some());
            if past[i].is_none()
                && !joined[i]
                && let Some(other) = beside
            {
                let all = |part: f64| every(part).map(&moving);
                past[i] = passed(all, (root, *other), (part, step))?;
                joined[i] = past[i].is_none();
            }
        }
        // The last step ends at the whole gain itself.
        let ends = past.iter().flatten().map(|p| p.0).fold(1.0, f64::min);
        let to = if part + step >= ends {
            ends
        } else {
            part + step
        };
        let after = moving(every(to)?);
        let mut i = 0;
        let sure = now.map(|root| {
            i += 1;
            if past[i - 1].is_some() {
                return true;
            }
            let room = nearest(&root, &without(&before, &root)) / 3.0;
            // Followed: one root, and no other, is where only it can be.
            let within = after.iter().filter(|e| far(&root, e) <= room);
            within.count() == 1
        });
        if sure.contains(&false) {
            if step > least {
                step /= 2.0;
                continue;
            }
            // Two that never part, as at no gain, would take steps for ever.
            least *= 1.25;
        } else {
            least = NARROWEST;
        }
        // The real roots that are not another's yet; the halves of an
        // oscillation can be two's.
        let mut left = after.clone();
        for (root, past) in now.iter_mut().zip(&past) {
            if let Some((end, there)) = *past
                && end == to
            {
                *root = there;
                left = without(&left, &there);
            }
        }
        for ((root, sure), past) in now.iter_mut().zip(sure).zip(&mut past) {
            if let Some((end, _)) = *past {
                *past = past.filter(|_| end > to);
                continue;
            }
            let moved = nearest(root, &left);
            let by = if sure { moved } else { 1.5 * moved };
            let of = |e: &&Eigenvalue| (e.re.phypot(e.im), e.im);
            let pick = left.iter().filter(|e| far(root, e) <= by);
            let Some(next) = pick.copied().max_by(|a, b| {
                of(&a)
                    .partial_cmp(&of(&b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            }) else {
                return Ok(None);
            };
            *root = next;
            if next.im == 0.0 {
                left = without(&left, &next);
            }
        }
        before = after;
        part = to;
        step = (2.0 * step).min(WIDEST);
    }
    Ok(Some(now))
}

/// The system of one row of a root locus.
#[derive(Debug, Clone, PartialEq)]
pub enum RowSystem {
    /// The airplane's own states, with a loop closed or not.
    Plain([[f64; NSYS]; NSYS]),
    /// A damper's loop with a washout filter in it.
    Washed(WashedLoop),
    /// A damper's loop whose control has a servo's lag (T3362).
    Lagged(LaggedLoop),
}

impl From<[[f64; NSYS]; NSYS]> for RowSystem {
    fn from(a: [[f64; NSYS]; NSYS]) -> Self {
        Self::Plain(a)
    }
}

impl From<WashedLoop> for RowSystem {
    fn from(washed: WashedLoop) -> Self {
        Self::Washed(washed)
    }
}

impl From<LaggedLoop> for RowSystem {
    fn from(lagged: LaggedLoop) -> Self {
        Self::Lagged(lagged)
    }
}
