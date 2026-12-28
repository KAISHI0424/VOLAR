//! What the tests of a damper's loops with something in them look at, a washout
//! filter (`washed_loop.rs`) or a servo (`lagged_loop.rs`): the loops of every
//! sample, and how far an eigenvalue is from the closed loop's determinant.

use std::sync::atomic::{AtomicUsize, Ordering};

use faer::linalg::solvers::Solve;
use faer::{Mat, c64};
use volar_dyn::eigen::{Eigenvalue, eigenvalues};
use volar_dyn::sysmat::{NSYS, StateSpace, sysmat};
use volar_testdata::{SYS_CASES, sys_dump};

use super::inputs_of;

/// Every eigenvalue, without AVL's limit on their size.
pub fn every<const N: usize>(a: &[[f64; N]; N]) -> Vec<Eigenvalue> {
    eigenvalues(a, 0.0, 1.0, 1.0).unwrap()
}

/// The washout filter `t s / (t s + 1)` at `s`, and its slope over `s`.
pub fn washout(t: f64, s: c64) -> (c64, c64) {
    let one = c64::new(1.0, 0.0);
    let under = s * t + one;
    (s * t / under, one * t / (under * under))
}

/// The step that Newton's method takes from `s` on the determinant of
/// `M(s) = sI - A + k H(s) b e^T`, `1 / tr(M^-1 dM/ds)`: how far the nearest
/// zero of the determinant is. `filter` is `H` at `s`, what the loop has in it
/// besides the gain, and its slope over `s`.
pub fn newton_step(
    system: &StateSpace,
    at: (usize, usize),
    k: f64,
    (filter, slope): (c64, c64),
    s: c64,
) -> f64 {
    let build = |diagonal: c64, by: c64, a: f64| {
        Mat::<c64>::from_fn(NSYS, NSYS, |i, j| {
            let own = c64::new(-a * system.a[i][j], 0.0);
            let own = if i == j { own + diagonal } else { own };
            if j == at.0 {
                own + by * (k * system.b[i][at.1])
            } else {
                own
            }
        })
    };
    let m = build(s, filter, 1.0).partial_piv_lu();
    let x = m.solve(&build(c64::new(1.0, 0.0), slope, 0.0));
    let trace = (0..NSYS).fold(c64::new(0.0, 0.0), |sum, i| sum + x[(i, i)]);
    1.0 / trace.re.hypot(trace.im)
}

/// The largest distance from one of `of` to the nearest of `to`, relative to
/// its size, or to 1 1/s when that is larger.
pub fn furthest(of: &[Eigenvalue], to: &[Eigenvalue]) -> f64 {
    let far = of.iter().map(|e| {
        let near = to.iter().map(|o| (e.re - o.re).hypot(e.im - o.im));
        near.fold(f64::INFINITY, f64::min) / e.re.hypot(e.im).max(1.0)
    });
    far.fold(0.0, f64::max)
}

/// The sums of the `N` counts that `look` gives for each of `items`, looked at
/// on four threads: each look is a solve or more, as slow as a debug build is.
pub fn side_by_side<T: Sync, const N: usize>(
    items: &[T],
    look: impl Fn(&T) -> [usize; N] + Sync,
) -> [usize; N] {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut sums = [0; N];
        while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
            for (sum, n) in sums.iter_mut().zip(look(item)) {
                *sum += n;
            }
        }
        sums
    };
    std::thread::scope(|scope| {
        let threads = [(); 4].map(|()| scope.spawn(work));
        threads.into_iter().fold([0; N], |mut sums, t| {
            // The thread has said what failed.
            for (sum, n) in sums.iter_mut().zip(t.join().expect("a look failed")) {
                *sum += n;
            }
            sums
        })
    })
}

/// Runs `look` on every sample's first case, control and one of the first
/// eight states with a gain of each sign that is neither tiny nor huge for it,
/// and adds up the `N` counts that it gives. The loops go to four threads
/// (T3440).
pub fn each_loop<const N: usize>(
    look: impl Fn(&str, &StateSpace, (usize, usize), f64) -> [usize; N] + Sync,
) -> [usize; N] {
    let mut systems = Vec::new();
    let mut loops = Vec::new();
    for name in SYS_CASES {
        let system = sysmat(&inputs_of(&sys_dump(name).unwrap()[0].state)).unwrap();
        for control in 0..system.b[0].len() {
            for state in 0..8 {
                // The gain that moves the state's own damping by 0.5 1/s, or
                // the fastest other state's rate where it has none.
                let own = system.b[state][control].abs();
                let most = system.b[..8]
                    .iter()
                    .fold(0.0, |m: f64, b| m.max(b[control].abs()));
                let size = if own > 1e-3 * most { own } else { most };
                if size == 0.0 {
                    continue;
                }
                for k in [0.5 / size, -0.5 / size] {
                    loops.push((systems.len(), (state, control), k));
                }
            }
        }
        systems.push((name, system));
    }
    side_by_side(&loops, |&(i, at, k)| {
        let (name, system) = &systems[i];
        look(name, system, at, k)
    })
}
