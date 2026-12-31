//! Where along a root locus an oscillation parts into two real modes, or two
//! real modes join into one (T3164, VOLAR's own): between two rows of a locus
//! the pair of one and the real roots of the other have a double root, found as
//! the places at which a mode turns unstable are
//! ([`crate::locus::locus_crossings`]).

use crate::eigen::Eigenvalue;
use crate::locus::{LocusError, MOST_CROSSINGS, Named, named, next_look};
use crate::names::ModeName;
use crate::sysmat::SysInputs;
use crate::washout::RowSystem;
use volar_math::Portable;

/// A place at which an oscillation and two real modes are one double root
/// ([`locus_meetings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LocusMeeting {
    /// The swept value there.
    pub value: f64,
    /// The double root, 1/s.
    pub re: f64,
    /// The oscillation's name next to it; `None` without an eigenvector.
    pub oscillation: Option<ModeName>,
    /// The two real modes' names next to it, the one of the lesser root first.
    pub reals: [Option<ModeName>; 2],
    /// Whether the oscillation parts there along the sweep, not two real modes
    /// that join.
    pub parts: bool,
}

/// The eigenvalues of the system at one value, by real part, with their names.
#[derive(Clone)]
struct Probe {
    x: f64,
    roots: Vec<Named>,
}

impl Probe {
    /// How many oscillations there are.
    fn pairs(&self) -> usize {
        self.roots.iter().filter(|(e, _)| e.im > 0.0).count()
    }

    /// The oscillation with the least frequency for its size.
    fn slowest(&self) -> Option<Eigenvalue> {
        let turns = |e: &Eigenvalue| e.im / e.re.phypot(e.im);
        let pairs = self.roots.iter().map(|(e, _)| e).filter(|e| e.im > 0.0);
        pairs.min_by(|a, b| turns(a).total_cmp(&turns(b))).copied()
    }

    /// The two neighbouring real roots that are nearest to `re`.
    fn reals(&self, re: f64) -> Option<[f64; 2]> {
        let reals: Vec<f64> = (self.roots.iter())
            .filter(|(e, _)| e.im == 0.0)
            .map(|(e, _)| e.re)
            .collect();
        let far = |w: &[f64]| (0.5 * (w[0] + w[1]) - re).abs() + (w[1] - w[0]);
        let two = reals.windows(2).min_by(|a, b| far(a).total_cmp(&far(b)))?;
        Some([two[0], two[1]])
    }
}

/// The share of the interval between two swept values that the search leaves.
const NARROW: f64 = 1e-7;

/// How far, as a share of an oscillation's size, it and the two real modes on
/// the other side of so small an interval can be from one double root: an
/// oscillation that AVL's size limit drops ([`crate::eigen::ETOL`]) is gone
/// without two such modes.
const ABOUT_TO_PART: f64 = 0.05;

/// Where the number of oscillations changes along the sweep of `values`, in
/// that order, because one of them parts into two real modes or two real modes
/// join: each place found by narrowing the interval of two neighbouring values
/// until it is `1e-7` of it, and there by a line. `system_at` gives the system at a value, its
/// matrix and its inputs. Where one parts and two others join between the same
/// two values nothing is looked for: that needs a finer sweep.
///
/// The square of half the distance of the two roots goes through zero there as
/// a smooth function, negative for the oscillation, so that about ten systems
/// are enough.
///
/// # Errors
/// What `system_at` refuses, or when the eigensolver fails.
pub fn locus_meetings<S: Into<RowSystem>>(
    values: &[f64],
    system_at: impl Fn(f64) -> Result<(S, SysInputs), LocusError>,
) -> Result<Vec<LocusMeeting>, LocusError> {
    let look = |x: f64| -> Result<Probe, LocusError> {
        let (system, p) = system_at(x)?;
        let mut roots = named(&system.into(), &p, false).map_err(|e| LocusError::Eigen(x, e))?;
        roots.sort_by(|a, b| a.0.re.total_cmp(&b.0.re));
        Ok(Probe { x, roots })
    };
    let mut out = Vec::new();
    let Some((first, rest)) = values.split_first().filter(|(_, rest)| !rest.is_empty()) else {
        return Ok(out);
    };
    let mut next = look(*first)?;
    for &to in rest {
        let from = std::mem::replace(&mut next, look(to)?);
        let whole = to - from.x;
        let mut probes = vec![from, next.clone()];
        let mut done = 0;
        for _ in 0..MOST_CROSSINGS {
            let changes = |w: &[Probe]| w[0].pairs() != w[1].pairs();
            let Some(ahead) = probes[done..].windows(2).position(changes) else {
                break;
            };
            let mut k = done + ahead;
            let before = probes[k].pairs();
            // In turn where the line has the double root and twice as far from
            // the closer value, so that it is soon between two near ones; the
            // middle where two such looks have not halved the interval.
            let (mut turn, mut wide) = (0, f64::INFINITY);
            loop {
                let (lo, end) = (&probes[k], &probes[k + 1]);
                let width = end.x - lo.x;
                if width.abs() <= NARROW * whole.abs() {
                    break;
                }
                let step = if turn == 0 && width.abs() > 0.5 * wide {
                    wide = f64::INFINITY;
                    2
                } else {
                    if turn == 0 {
                        wide = width.abs();
                    }
                    turn = 1 - turn;
                    1 - turn
                };
                let least = 0.5 * NARROW * (whole / width).abs();
                let x = lo.x + next_look(double_root(lo, end), step, least) * width;
                if x == lo.x || x == end.x {
                    break;
                }
                let probe = look(x)?;
                let same = probe.pairs() == before;
                probes.insert(k + 1, probe);
                k += usize::from(same);
            }
            done = k + 1;
            let (lo, end) = (&probes[k], &probes[k + 1]);
            let parts = lo.pairs() > end.pairs();
            let (swings, stands) = if parts { (lo, end) } else { (end, lo) };
            let pair = swings.slowest();
            let two = pair.and_then(|e| stands.reals(e.re));
            let (Some(pair), Some([a, b])) = (pair, two) else {
                continue;
            };
            let mean = 0.5 * (a + b);
            let far = pair.im.max(0.5 * (b - a)).max((mean - pair.re).abs());
            if far > ABOUT_TO_PART * pair.re.phypot(pair.im) {
                continue;
            }
            // Between two values this near the line has the place, and the mean
            // of the two roots is on a line too.
            let share = double_root(lo, end).unwrap_or(0.5);
            let value = lo.x + share * (end.x - lo.x);
            let (first, last) = if parts {
                (pair.re, mean)
            } else {
                (mean, pair.re)
            };
            let re = first + share * (last - first);
            // The names are those of the nearest systems a little beside the
            // place, where the modes are apart.
            let beside = |p: &&Probe| (p.x - value).abs() > 1e-6 * whole.abs();
            let near = probes[..=k].iter().rev().find(beside).unwrap_or(lo);
            let far = probes[k + 1..].iter().find(beside).unwrap_or(end);
            let (swinging, standing) = if parts { (near, far) } else { (far, near) };
            let name = |n: &Named| n.1.map(|info| info.name);
            let away = |n: &Named| (n.0.re - re).phypot(n.0.im);
            let oscillation = (swinging.roots.iter())
                .filter(|n| n.0.im > 0.0)
                .min_by(|a, b| away(a).total_cmp(&away(b)))
                .and_then(name);
            let mut two = standing.roots.clone();
            two.retain(|n| n.0.im == 0.0);
            two.sort_by(|a, b| away(a).total_cmp(&away(b)));
            two.truncate(2);
            two.sort_by(|a, b| a.0.re.total_cmp(&b.0.re));
            out.push(LocusMeeting {
                value,
                re,
                oscillation,
                reals: [0, 1].map(|i| two.get(i).and_then(name)),
                parts,
            });
        }
    }
    Ok(out)
}

/// The share of the way from `lo` to `end` at which their oscillation and two
/// real roots would be one, by the line through the squares of half their
/// distances.
fn double_root(lo: &Probe, end: &Probe) -> Option<f64> {
    let parts = lo.pairs() > end.pairs();
    let (swings, stands) = if parts { (lo, end) } else { (end, lo) };
    let pair = swings.slowest()?;
    let [a, b] = stands.reals(pair.re)?;
    let (below, above) = (pair.im * pair.im, 0.25 * (b - a) * (b - a));
    let share = below / (below + above);
    Some(if parts { share } else { 1.0 - share })
}

/// The lines under a root-locus table that say where an oscillation parts or
/// two real modes join ([`locus_meetings`]), none without such a place.
#[must_use]
pub fn meetings_text(parameter: &str, meetings: &[LocusMeeting]) -> String {
    let line = |m: &LocusMeeting| {
        let label = |n: Option<ModeName>| n.map_or("mode", ModeName::label);
        let (one, [a, b]) = (label(m.oscillation), m.reals.map(label));
        let two = if a == b {
            String::new()
        } else {
            format!(", {a} and {b},")
        };
        let what = if m.parts {
            format!("the {one} parts into two real modes{two}")
        } else {
            format!("two real modes{two} join as the {one}")
        };
        format!("# {what} at {parameter} {:.6e}, re {:.6e}\n", m.value, m.re)
    };
    meetings.iter().map(line).collect()
}
