//! A damper's loop with a washout filter as a system of its own to look for
//! modes in (T3343, a VOLAR addition): which of its modes is the filter's, and
//! what the others are called.

use crate::eigen::{EigenError, Eigenvalue, eigenvalues};
use crate::response::{NWASHED, washed_loop};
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
    /// one oscillation, both halves of which are the filter's (this gives the
    /// one with the positive frequency); where that ends in two real roots, the
    /// faster is the filter's, so that the slower keeps its airplane's name.
    /// `None` for an endless time constant, whose filter stands still.
    ///
    /// # Errors
    /// When the eigensolver fails.
    pub fn filter_root(&self) -> Result<Option<Eigenvalue>, EigenError> {
        let roots = |part: f64| -> Result<Vec<Eigenvalue>, EigenError> {
            let mut found = eigenvalues(&self.at(part), 0.0, 1.0, 1.0)?;
            found.retain(|e| e.re != 0.0 || e.im != 0.0);
            Ok(found)
        };
        let own = Eigenvalue {
            re: -1.0 / self.time,
            im: 0.0,
        };
        if own.re == 0.0 {
            return Ok(None);
        }
        let far = |a: &Eigenvalue, b: &Eigenvalue| (a.re - b.re).phypot(a.im - b.im);
        let nearest = |to: &Eigenvalue, of: &[Eigenvalue]| {
            let far = of.iter().map(|e| far(to, e));
            far.fold(f64::INFINITY, f64::min)
        };
        let mut before = roots(0.0)?;
        // The filter's own number, not one a rounding away from it.
        let near = |a: &&Eigenvalue, b: &&Eigenvalue| far(a, &own).total_cmp(&far(b, &own));
        let Some(mut root) = before.iter().min_by(near).copied() else {
            return Ok(None);
        };
        let (mut part, mut step) = (0.0, WIDEST);
        while part < 1.0 {
            // The last step ends at the whole gain itself.
            let to = if part + step >= 1.0 { 1.0 } else { part + step };
            let after = roots(to)?;
            let mut beside = before.clone();
            if let Some(i) = beside.iter().position(|e| *e == root) {
                beside.remove(i);
            }
            let room = nearest(&root, &beside) / 3.0;
            let moved = nearest(&root, &after);
            let within = |by: f64| after.iter().filter(move |e| far(&root, e) <= by);
            // Followed: one root, and no other, is where only it can be.
            let sure = moved <= room && within(room).count() == 1;
            if !sure && step > NARROWEST {
                step /= 2.0;
                continue;
            }
            let of = |e: &&Eigenvalue| (e.re.phypot(e.im), e.im);
            let pick = within(if sure { moved } else { 1.5 * moved });
            let Some(next) = pick.max_by(|a, b| {
                of(a)
                    .partial_cmp(&of(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            }) else {
                return Ok(None);
            };
            root = *next;
            before = after;
            part = to;
            step = (2.0 * step).min(WIDEST);
        }
        Ok(Some(root))
    }
}

/// The system of one row of a root locus.
#[derive(Debug, Clone, PartialEq)]
pub enum RowSystem {
    /// The airplane's own states, with a loop closed or not.
    Plain([[f64; NSYS]; NSYS]),
    /// A damper's loop with a washout filter in it.
    Washed(WashedLoop),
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
