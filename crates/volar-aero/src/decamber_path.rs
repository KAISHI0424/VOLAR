//! Decambering where Newton's iteration stops (T1587, T1590): the strips'
//! equations solved along paths from states with one solution, and the
//! solution nearest the start.
//!
//! A polar is straight between its rows, so with each strip's effective
//! angle `e` as the unknown the equations
//! `F(e) = P(e) - cl0 - S (P(e)/slope + zero_lift - e) = 0` (`P` the polars'
//! lift, `S` the strips' camber sensitivities) are linear as long as no
//! strip passes a row. A path `F(e) = (1 - t) F(a)` starts with every strip
//! at an angle `a` (`t = 0`) and passes a solution wherever `t = 1`; `t`
//! works like the angle of attack. It runs in straight pieces: each ends
//! where a strip reaches a row, and the next leaves that row on its other
//! side. It needs no step size and does not stop at a peak or in a stall
//! jump, where `t` runs backwards for a while: there it can pass `t = 1`
//! more than once, at attached, partly and fully stalled solutions. The
//! first path starts at the start itself. Where it has no solution near the
//! start, others start from those angles moved together by a degree or more,
//! and where there is still none, from the strips' zero-lift angles and from
//! their polars' two ends, fully stalled. Of the solutions passed the one
//! counts whose decambering differs least from the start's, summed over the
//! strips (T2735): its strips mostly stay where they were, while one whose
//! strips all jump a little, or far, has another lift than the states
//! around it. One where only one of two mirror-image strips stalls comes
//! after those that stay symmetric. A strip alone takes the first solution on
//! its way along its lift curve.

use crate::decamber::StripSection;
use crate::linsolve::Lu;

/// The most pieces of a path from zero lift or full stall with `strips`
/// strips: two dozen strips' paths end by themselves after a few thousand,
/// but more strips have more partly stalled solutions than are worth
/// passing, and a piece costs the strips' square.
fn most_pieces(strips: usize) -> usize {
    (40_000_000 / (strips * strips).max(1)).clamp(BRANCH_PIECES, 20_000)
}

/// A path from zero lift or full stall goes on past its first solution until
/// it has this many pieces, for one nearer the start.
const ENOUGH: usize = 2000;

/// The most pieces of a path from near the start, where a solution comes
/// within a few hundred.
const BRANCH_PIECES: usize = 2000;

/// A solution this near the start (radians, the mean over the strips) needs
/// no more paths.
const NEAR: f64 = 0.02;

/// How far a solution is from the start; the lesser is the nearer.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Apart {
    /// The pairs of mirror-image strips, alike at the start, that it parts.
    broken: usize,
    /// The change of decambering summed over the strips (radians).
    change: f64,
}

impl Apart {
    /// Whether the solution keeps the start's symmetry and the strips'
    /// decambering changes by `mean` (radians) at most on average. One strip
    /// alone has nothing to weigh: the first solution on its way is its own.
    pub fn within(&self, mean: f64, sections: &[Option<StripSection>]) -> bool {
        let strips = sections.iter().flatten().count() as f64;
        strips <= 1.0 || self.broken == 0 && self.change <= mean * strips
    }
}

/// The decambering `delta` against `start`, where the lattice's lift without
/// either is `cl0`: two strips with the same lift and the same start are
/// mirror images.
pub fn apart(delta: &[f64], start: &[f64], cl0: &[f64]) -> Apart {
    let same = |v: &[f64], i: usize, j: usize| (v[i] - v[j]).abs() <= ALIKE;
    let n = delta.len();
    let pairs = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j)));
    let broken = pairs
        .filter(|&(i, j)| same(cl0, i, j) && same(start, i, j) && !same(delta, i, j))
        .count();
    let change = delta.iter().zip(start).map(|(a, b)| (a - b).abs()).sum();
    Apart { broken, change }
}

/// The nearest of the solutions past a polar's end that the paths passed
/// (T4018): the one with the fewest strips there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Past {
    /// How many strips are past their polar's end.
    count: usize,
    far: Apart,
    /// The first of them, from 0.
    pub strip: usize,
    /// Whether it is past its polar's last angle, not before its first.
    pub above: bool,
}

/// What the paths of [`nearest`] passed.
#[derive(Default)]
struct Passed {
    /// The solution nearest the start with every strip on its polar.
    best: Option<(Apart, Vec<f64>)>,
    /// Without one, the nearest of the others.
    past: Option<Past>,
}

impl Passed {
    /// Takes what another path passed after this one's: of solutions as near
    /// the first counts.
    fn keep(&mut self, other: Passed) {
        if let Some((far, delta)) = other.best
            && self.best.as_ref().is_none_or(|(least, _)| far < *least)
        {
            self.best = Some((far, delta));
        }
        if let Some(past) = other.past {
            self.keep_past(past);
        }
    }

    fn keep_past(&mut self, past: Past) {
        let order = |p: &Past| (p.count, p.far);
        if self.past.as_ref().is_none_or(|p| order(&past) < order(p)) {
            self.past = Some(past);
        }
    }
}

/// Lift coefficients and angles (radians) this close are the same but for
/// round-off.
const ALIKE: f64 = 1e-7;

/// How far (degrees) the start's angles are moved for the paths near it.
const SHIFTS: [f64; 6] = [1.0, -1.0, 2.0, -2.0, 4.0, -4.0];

/// Strips this close to a row (radians) when another reaches its own pass
/// together: a symmetric wing's two sides, but for round-off.
const TOGETHER: f64 = 1e-9;

/// A path this close (radians) to where it started is back there: its other
/// points at the same `t` are other combinations of the polars' intervals.
const CLOSED: f64 = 1e-8;

/// Where a path starts: the angle (radians) of a strip, by its number.
type From<'a> = dyn Fn(usize, &StripSection) -> f64 + 'a;

/// One decambered strip on the path.
#[derive(Clone, Copy)]
struct Strip<'a> {
    section: &'a StripSection,
    /// The strip's number (from 0).
    index: usize,
    /// Its effective angle, radians.
    angle: f64,
    /// The polar's interval it is in: from row `piece` to `piece + 1`.
    piece: usize,
}

impl Strip<'_> {
    /// Row `k`'s angle, radians.
    fn row(&self, k: usize) -> f64 {
        self.section.turned().alpha[k].to_radians()
    }

    /// The polar's lift slope in the strip's interval, per radian.
    fn slope(&self) -> f64 {
        let (cl, k) = (&self.section.turned().cl, self.piece);
        (cl[k + 1] - cl[k]) / (self.row(k + 1) - self.row(k))
    }

    /// The polar's lift at the strip's angle.
    fn lift(&self) -> f64 {
        let k = self.piece;
        self.section.turned().cl[k] + self.slope() * (self.angle - self.row(k))
    }

    /// Whether the angle is one of the polar's (to round-off at its ends).
    fn inside(&self) -> bool {
        let last = self.section.turned().alpha.len() - 1;
        (self.row(0) - 1e-12..=self.row(last) + 1e-12).contains(&self.angle)
    }

    /// The decambering that belongs to the angle and that lift.
    fn decambering(&self) -> f64 {
        let c = &self.section.curve;
        self.lift() / c.slope + c.zero_lift - self.angle
    }
}

/// The solution nearest the decambering `start` ([`apart`]) on the paths from
/// there, or else on those from zero lift and full stall; `delta` per strip
/// and how many pieces the paths had.
///
/// # Errors
/// Where they pass no solution inside the polars: the nearest one past a
/// polar's end, `None` without one either.
pub fn nearest(
    cl0: &[f64],
    s: &[Vec<f64>],
    sections: &[Option<StripSection>],
    start: &[f64],
) -> Result<(Vec<f64>, usize), Option<Past>> {
    let mut passed = Passed::default();
    let pieces = paths((cl0, s, sections), start, &mut passed).ok_or(None)?;
    let (_, delta) = passed.best.ok_or(passed.past)?;
    Ok((delta, pieces))
}

/// The paths of [`nearest`], how many pieces they had.
fn paths(
    (cl0, s, sections): (&[f64], &[Vec<f64>], &[Option<StripSection>]),
    start: &[f64],
    passed: &mut Passed,
) -> Option<usize> {
    use rayon::prelude::*;
    let problem = (cl0, s, sections);
    let from_start = |i: usize, s: &StripSection| {
        let cl = (0..cl0.len()).filter(|&j| sections[j].is_some());
        let cl = cl.fold(cl0[i], |c, j| c + problem.1[i][j] * start[j]);
        s.curve.effective_alpha(cl, start[i])
    };
    let alone = sections.iter().flatten().count() == 1;
    let branch = (if alone { 1 } else { BRANCH_PIECES }, BRANCH_PIECES);
    let mut pieces = walk(problem, start, &from_start, branch, passed)?;
    // That path can close on itself: from the start's angles moved together.
    // They run side by side (T3441), and count as if one after the other.
    let near =
        |passed: &Passed| (passed.best.as_ref()).is_some_and(|(far, _)| far.within(NEAR, sections));
    if !near(passed) {
        let beside = |shift: f64| {
            let from = |i: usize, s: &StripSection| from_start(i, s) + shift.to_radians();
            let mut own = Passed::default();
            let pieces = walk(problem, start, &from, branch, &mut own)?;
            Some((pieces, own))
        };
        let walks: Vec<_> = SHIFTS.into_par_iter().map(beside).collect();
        for walk in walks {
            if near(passed) {
                break;
            }
            let (more, own) = walk?;
            pieces += more;
            passed.keep(own);
        }
    }
    if passed.best.is_none() {
        let ends: [&From; 3] = [
            &|_, s| s.curve.zero_lift,
            &|_, s| s.turned().alpha[s.turned().alpha.len() - 1].to_radians(),
            &|_, s| s.turned().alpha[0].to_radians(),
        ];
        for from in ends {
            pieces += walk(
                problem,
                start,
                from,
                (ENOUGH, most_pieces(start.len())),
                passed,
            )?;
        }
    }
    Some(pieces)
}

/// One path of [`nearest`], from every strip at the angle `from` gives (in
/// radians): the nearest solution into `into`, with its distance; how many
/// pieces it had. `None` for a polar of a single row.
fn walk(
    (cl0, s, sections): (&[f64], &[Vec<f64>], &[Option<StripSection>]),
    start: &[f64],
    from: &From,
    (enough, most): (usize, usize),
    into: &mut Passed,
) -> Option<usize> {
    let mut strips: Vec<Strip> = Vec::new();
    for (index, section) in sections.iter().enumerate() {
        let Some(section) = section else { continue };
        let rows = &section.turned().alpha;
        if rows.len() < 2 || rows.len() != section.turned().cl.len() {
            return None;
        }
        let angle = from(index, section);
        let above = rows.partition_point(|a| a.to_radians() <= angle);
        strips.push(Strip {
            section,
            index,
            angle,
            piece: above.clamp(1, rows.len() - 1) - 1,
        });
    }
    let m = strips.len();
    let away: Vec<f64> = strips
        .iter()
        .map(|a| {
            let camber: f64 = strips
                .iter()
                .map(|b| s[a.index][b.index] * b.decambering())
                .sum();
            a.lift() - cl0[a.index] - camber
        })
        .collect();
    let camber = strips
        .iter()
        .flat_map(|a| strips.iter().map(|b| s[a.index][b.index]))
        .collect();
    let first = strips.clone();
    let mut system = System {
        strips,
        camber,
        inverse: None,
        changes: 0,
    };
    system.refresh();
    let mut t = 0.0;
    // The strips that just passed a row and the way each moves on.
    let mut passed: Vec<(usize, f64)> = Vec::new();
    let mut found = false;
    for pieces in 1..=most {
        if found && pieces > enough {
            return Some(pieces - 1);
        }
        let Some((way, dt)) = system.direction(&away, &passed) else {
            return Some(pieces);
        };
        // How far (in the direction's length) each strip's row is.
        let reach = |a: &Strip, v: f64| {
            if v == 0.0 {
                return f64::INFINITY;
            }
            // Past the polar's ends its first and last pieces go on.
            let end = if v > 0.0 {
                a.piece + 2 == a.section.turned().alpha.len()
            } else {
                a.piece == 0
            };
            if end {
                return f64::INFINITY;
            }
            let row = a.row(if v > 0.0 { a.piece + 1 } else { a.piece });
            ((row - a.angle) / v).max(0.0)
        };
        let reaches: Vec<f64> = system
            .strips
            .iter()
            .zip(&way)
            .map(|(a, &v)| reach(a, v))
            .collect();
        let step = reaches.iter().copied().fold(f64::INFINITY, f64::min);
        // Back at the start, in its intervals and on the way it left, the
        // path is closed: it goes round again (T3044).
        let to_start = -t / dt;
        if pieces > 1 && dt > 0.0 && (0.0..=step).contains(&to_start) {
            let at_start = |((a, v), first): ((&Strip, &f64), &Strip)| {
                let angle = a.angle + v * to_start;
                a.piece == first.piece && (angle - first.angle).abs() < CLOSED
            };
            if (system.strips.iter().zip(&way).zip(&first)).all(at_start) {
                return Some(pieces);
            }
        }
        let to_solution = (1.0 - t) / dt;
        if to_solution >= 0.0 && to_solution <= step {
            let mut delta = vec![0.0; cl0.len()];
            let mut past: Option<(usize, usize, bool)> = None;
            for (a, v) in system.strips.iter().zip(&way) {
                let end = Strip {
                    angle: a.angle + v * to_solution,
                    ..*a
                };
                if !end.inside() {
                    let (count, strip, above) =
                        past.unwrap_or((0, a.index, end.angle > end.row(0)));
                    past = Some((count + 1, strip, above));
                }
                delta[a.index] = end.decambering();
            }
            found |= past.is_none();
            if let Some((count, strip, above)) = past {
                if into.best.is_none() && into.past.is_none_or(|p| count <= p.count) {
                    let far = apart(&delta, start, cl0);
                    into.keep_past(Past {
                        count,
                        far,
                        strip,
                        above,
                    });
                }
            } else {
                let far = apart(&delta, start, cl0);
                if into.best.as_ref().is_none_or(|(d, _)| far < *d) {
                    into.best = Some((far, delta));
                }
            }
        }
        if !step.is_finite() {
            return Some(pieces);
        }
        t += dt * step;
        passed.clear();
        for k in 0..m {
            let (a, v) = (&mut system.strips[k], way[k]);
            if (reaches[k] - step) * v.abs() <= TOGETHER {
                let up = v > 0.0;
                a.angle = a.row(a.piece + usize::from(up));
                passed.push((k, v.signum()));
            } else {
                a.angle += v * step;
            }
        }
        for &(k, sign) in &passed {
            system.shift(k, sign > 0.0);
        }
    }
    Some(most)
}

/// The strips' linear system in their present intervals: `J`'s inverse,
/// kept up to date as strips change interval (one column of `J` each).
struct System<'a> {
    strips: Vec<Strip<'a>>,
    /// The camber sensitivities between the strips, by row.
    camber: Vec<f64>,
    /// `J`'s inverse, by column (T2721: its products with a vector are then
    /// added up for all strips at once); `None` when `J` is singular.
    inverse: Option<Vec<f64>>,
    /// Interval changes since the inverse was made anew.
    changes: usize,
}

/// A strip's share of the path's direction, none for one that only moves by
/// round-off (a fin without sideslip stays on its zero-lift row).
fn still(share: f64) -> f64 {
    if share.abs() < 1e-12 { 0.0 } else { share }
}

/// The square matrix `columns` (by column) times `x`: each sum in the columns'
/// order, four columns at a time (T3442), so that the sums are read and written
/// a quarter as often.
fn times(columns: &[f64], x: &[f64]) -> Vec<f64> {
    let m = x.len();
    let mut out = vec![0.0; m];
    let mut fours = columns.chunks_exact(4 * m.max(1));
    let (xs, left) = x.as_chunks::<4>();
    for (four, x) in fours.by_ref().zip(xs) {
        let (a, rest) = four.split_at(m);
        let (b, rest) = rest.split_at(m);
        let (c, d) = rest.split_at(m);
        for ((((o, a), b), c), d) in out.iter_mut().zip(a).zip(b).zip(c).zip(d) {
            *o = *o + a * x[0] + b * x[1] + c * x[2] + d * x[3];
        }
    }
    for (column, x) in fours.remainder().chunks(m.max(1)).zip(left) {
        for (o, c) in out.iter_mut().zip(column) {
            *o += c * x;
        }
    }
    out
}

/// Interval changes after which [`System`] makes its inverse anew, so
/// round-off does not build up.
const REFRESH: usize = 64;

impl System<'_> {
    /// `J` factored and inverted: `J[a][b] = p_a [a = b] - S[a][b]
    /// (p_b / slope_b - 1)`, `p` the polars' slopes.
    fn refresh(&mut self) {
        let m = self.strips.len();
        let mut jac = vec![0.0; m * m];
        for (b, strip) in self.strips.iter().enumerate() {
            let p = strip.slope();
            let camber = p / strip.section.curve.slope - 1.0;
            for a in 0..m {
                jac[a * m + b] = -self.camber[a * m + b] * camber;
            }
            jac[b * m + b] += p;
        }
        self.changes = 0;
        self.inverse = Lu::from_rows(m, &jac).ok().and_then(|lu| {
            let mut inverse = vec![0.0; m * m];
            for b in 0..m {
                inverse[b * m + b] = 1.0;
            }
            let columns = faer::MatMut::from_column_major_slice_mut(&mut inverse, m, m);
            lu.solve_block_in_place(columns).ok()?;
            Some(inverse)
        });
    }

    /// Moves strip `k` to the next interval up or down.
    fn shift(&mut self, k: usize, up: bool) {
        let m = self.strips.len();
        let strip = &mut self.strips[k];
        let before = strip.slope();
        strip.piece = if up { strip.piece + 1 } else { strip.piece - 1 };
        let change = strip.slope() - before;
        let curve = strip.section.curve.slope;
        self.changes += 1;
        // Column k of J changes by `u`; the inverse by Sherman and Morrison.
        let updated = self.inverse.as_mut().is_some_and(|inverse| {
            let u: Vec<f64> = (0..m)
                .map(|a| {
                    let own = if a == k { 1.0 } else { 0.0 };
                    change * (own - self.camber[a * m + k] / curve)
                })
                .collect();
            let mut w = times(inverse, &u);
            let size = 1.0 + w[k];
            if size.abs() < 1e-6 {
                return false;
            }
            for w in &mut w {
                *w /= size;
            }
            for column in inverse.chunks_mut(m) {
                let own = column[k];
                for (x, f) in column.iter_mut().zip(&w) {
                    *x -= f * own;
                }
            }
            true
        });
        if !updated || self.changes >= REFRESH {
            self.refresh();
        }
    }

    /// The path's tangent with `t` growing, scaled so its largest part is
    /// 1; `None` when `J` is singular.
    fn tangent(&self, away: &[f64]) -> Option<(Vec<f64>, f64)> {
        let mut v = times(self.inverse.as_ref()?, away);
        for x in &mut v {
            *x = -*x;
        }
        let big = v.iter().fold(1.0_f64, |m, x| m.max(x.abs()));
        big.is_finite()
            .then(|| (v.iter().map(|x| still(x / big)).collect(), 1.0 / big))
    }

    /// The path's direction, each strip's angle and `t` with the largest
    /// change 1: `t` growing at the start, then every strip in `passed`
    /// moving on the way it came. Where several strips passed a row together
    /// and cannot all move on, all but one of them turn back into the
    /// interval they came from.
    fn direction(&mut self, away: &[f64], passed: &[(usize, f64)]) -> Option<(Vec<f64>, f64)> {
        let v = self.tangent(away);
        if passed.is_empty() {
            return v;
        }
        // The tangent, either way round, if the strips `on` go on and those
        // `back` turn back.
        let fits = |v: (Vec<f64>, f64), on: &[(usize, f64)], back: &[(usize, f64)]| {
            [1.0, -1.0].into_iter().find_map(|way| {
                let moves = |&(k, sign): &(usize, f64)| way * sign * v.0[k];
                (on.iter().all(|p| moves(p) >= 0.0) && back.iter().all(|p| moves(p) <= 0.0))
                    .then(|| (v.0.iter().map(|x| way * x).collect(), way * v.1))
            })
        };
        if let Some(found) = v.and_then(|v| fits(v, passed, &[])) {
            return Some(found);
        }
        if passed.len() < 2 {
            return None;
        }
        for &(k, sign) in passed {
            self.shift(k, sign < 0.0);
        }
        for (n, &(k, sign)) in passed.iter().enumerate() {
            self.shift(k, sign > 0.0);
            let mut others = passed.to_vec();
            others.remove(n);
            let v = self.tangent(away);
            if let Some(found) = v.and_then(|v| fits(v, &[(k, sign)], &others)) {
                return Some(found);
            }
            self.shift(k, sign < 0.0);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decamber::{DecamberOptions, decamber, decamber_tightly};
    use volar_io::polar::PolarSet;

    /// Lift curves of different peaks, bent at every row.
    fn section(k: usize) -> StripSection {
        let alpha: Vec<f64> = (-10..=20).map(f64::from).collect();
        let peak = 1.1 + 0.05 * k as f64;
        let cl = |a: &f64| peak * a / 10.0 * (1.5 - a.abs() / 25.0);
        StripSection::new(PolarSet {
            reynolds: 1e6,
            mach: 0.0,
            cl: alpha.iter().map(cl).collect(),
            cd: vec![0.01; alpha.len()],
            cm: vec![0.0; alpha.len()],
            alpha,
        })
        .unwrap()
    }

    /// T2721: the inverse carried along as strips change interval, through
    /// making it anew, times `J`'s columns is the unit matrix, and the
    /// tangent solves `J v = -away`. `J` is not symmetric here, so an inverse
    /// by row in place of by column fails.
    #[test]
    fn the_inverse_follows_the_strips_intervals() {
        let m = 9;
        let sections: Vec<StripSection> = (0..m).map(section).collect();
        let strips: Vec<Strip> = sections
            .iter()
            .enumerate()
            .map(|(index, section)| Strip {
                section,
                index,
                angle: 0.0,
                piece: 10 + index,
            })
            .collect();
        let camber: Vec<f64> = (0..m * m)
            .map(|k| {
                let (a, b) = ((k / m) as f64, (k % m) as f64);
                (3.0 + 0.2 * a) / (1.0 + (a - b) * (a - b) + 0.3 * b)
            })
            .collect();
        let away: Vec<f64> = (0..m).map(|a| 0.3 - 0.1 * a as f64).collect();
        let mut system = System {
            strips,
            camber,
            inverse: None,
            changes: 0,
        };
        system.refresh();
        let mut anew = 0;
        for n in 0..2 * REFRESH {
            let k = (n * 5) % m;
            system.shift(k, (n / m) % 2 == 0);
            anew += usize::from(system.changes == 0);
            // J from its definition, by column.
            let j = |a: usize, b: usize| {
                let strip = &system.strips[b];
                let p = strip.slope();
                let own = if a == b { p } else { 0.0 };
                own - system.camber[a * m + b] * (p / strip.section.curve.slope - 1.0)
            };
            let inverse = system.inverse.as_ref().unwrap();
            for b in 0..m {
                let column: Vec<f64> = (0..m).map(|a| j(a, b)).collect();
                for (a, x) in times(inverse, &column).into_iter().enumerate() {
                    let unit = if a == b { 1.0 } else { 0.0 };
                    assert!((x - unit).abs() < 1e-11, "change {n}: ({a}, {b}) {x}");
                }
            }
            let (v, dt) = system.tangent(&away).unwrap();
            for (a, away) in away.iter().enumerate() {
                let sum: f64 = (0..m).map(|b| j(a, b) * v[b]).sum();
                assert!((sum + dt * away).abs() < 1e-11, "change {n}: row {a}");
            }
        }
        assert_eq!(anew, 2, "made anew every {REFRESH} changes");
    }

    /// Lift to 12 deg, then a drop to under half of it.
    fn stalling(k: usize) -> StripSection {
        let alpha: Vec<f64> = (-10..=30).map(f64::from).collect();
        let cl = |a: &f64| match *a {
            a if a <= 12.0 => 0.1 * a,
            a => (1.2 - (0.35 + 0.05 * k as f64) * (a - 12.0)).max(0.5),
        };
        StripSection::new(PolarSet {
            cl: alpha.iter().map(cl).collect(),
            cd: vec![0.01; alpha.len()],
            cm: vec![0.0; alpha.len()],
            alpha,
            ..section(0).polar
        })
        .unwrap()
    }

    /// Four strips near their stall: their lift without decambering, its camber
    /// sensitivities and the decambering to start from.
    fn small_system(n: usize) -> (Vec<f64>, Vec<Vec<f64>>, Vec<f64>) {
        let x = |k: usize| ((n * 37 + k * 101) % 97) as f64 / 97.0;
        let row = |a: usize| {
            let of = |b: usize| if a == b { 4.5 } else { -0.8 * x(a + b + 5) };
            (0..4).map(of).collect()
        };
        (
            (0..4).map(|k| 0.9 + 0.8 * x(k)).collect(),
            (0..4).map(row).collect(),
            (0..4).map(|k| -0.2 * x(k + 9)).collect(),
        )
    }

    /// T3442: four columns at a time give the sums of one after the other bit
    /// for bit, for every number of columns left over.
    #[test]
    fn a_product_is_summed_in_the_columns_order() {
        for m in 0..14 {
            let x = |k: usize| {
                let (sign, size) = (1.0 - 2.0 * (k % 2) as f64, (k * 7 % 11) as i32 - 5);
                sign * (1.0 + (k * 37 % 101) as f64 / 101.0) * 10_f64.powi(size)
            };
            let columns: Vec<f64> = (0..m * m).map(x).collect();
            let by: Vec<f64> = (0..m).map(|k| x(k + 5)).collect();
            let want: Vec<f64> = (0..m)
                .map(|a| (0..m).fold(0.0, |sum, b| sum + columns[b * m + a] * by[b]))
                .collect();
            assert_eq!(times(&columns, &by), want, "{m}");
        }
    }

    /// T3441: the paths from near the start, followed side by side, give the
    /// solution and the pieces of one path after the other, which stops at a
    /// solution near enough.
    #[test]
    fn the_paths_side_by_side_are_those_in_turn() {
        let sections: Vec<Option<StripSection>> = (0..4).map(|k| Some(stalling(k))).collect();
        let branch = (BRANCH_PIECES, BRANCH_PIECES);
        let [mut first, mut later, mut all] = [0; 3];
        for n in 0..4000 {
            let (cl0, s, mut start) = small_system(n / 10);
            if n % 10 > 0 {
                // Near a solution: the strips up to 0.045 from it.
                (start, _) = nearest(&cl0, &s, &sections, &start).unwrap();
                for (k, d) in start.iter_mut().enumerate() {
                    let far = 0.01 * (n % 10) as f64;
                    *d += far * (((n * 13 + k * 29) % 31) as f64 / 31.0 - 0.5);
                }
            }
            let problem = (&cl0[..], &s[..], &sections[..]);
            let mut passed = Passed::default();
            let (mut pieces, mut walks) = (0, 0);
            for shift in [0.0].into_iter().chain(SHIFTS) {
                if (passed.best.as_ref()).is_some_and(|(far, _)| far.within(NEAR, &sections)) {
                    break;
                }
                let from = |i: usize, sec: &StripSection| {
                    let cl = (0..4).fold(cl0[i], |c, j| c + s[i][j] * start[j]);
                    let own = sec.curve.effective_alpha(cl, start[i]);
                    if walks == 0 {
                        own
                    } else {
                        own + shift.to_radians()
                    }
                };
                pieces += walk(problem, &start, &from, branch, &mut passed).unwrap();
                walks += 1;
            }
            let found = nearest(&cl0, &s, &sections, &start);
            let (_, delta) = passed.best.unwrap();
            assert_eq!(found, Ok((delta, pieces)), "system {n}");
            match walks {
                1 => first += 1,
                7 => all += 1,
                _ => later += 1,
            }
        }
        println!("{first} {later} {all}");
        assert!(first > 20 && later > 2 && all > 20, "{first} {later} {all}");
    }

    /// T3441: the paths followed once for both tolerances: the solution, its steps
    /// or the error are those of [`decamber`] with the one, then with the other.
    #[test]
    fn two_tolerances_are_two_solves() {
        let sections: Vec<Option<StripSection>> = (0..4).map(|k| Some(stalling(k))).collect();
        let [mut newton, mut path, mut loose, mut none] = [0; 4];
        for n in 0..400 {
            let (cl0, s, start) = small_system(n);
            for (tight, follow) in [(1e-13, true), (1e-17, true), (1e-13, false)] {
                let of = |tolerance: f64, follow: bool| {
                    let opts = DecamberOptions {
                        tolerance,
                        follow,
                        ..DecamberOptions::default()
                    };
                    decamber(&cl0, &s, &sections, &start, opts)
                };
                let opts = DecamberOptions {
                    follow,
                    ..DecamberOptions::default()
                };
                let got = decamber_tightly(&cl0, &s, &sections, &start, tight, opts);
                let plain = of(tight, false);
                let tightly = of(tight, follow);
                let want = tightly.clone().or_else(|_| of(opts.tolerance, follow));
                assert_eq!(got, want, "system {n}, {tight:e}, {follow}");
                match (plain.is_ok(), tightly.is_ok(), want.is_ok()) {
                    (true, ..) => newton += 1,
                    (_, true, _) => path += 1,
                    (.., true) => loose += 1,
                    _ => none += 1,
                }
            }
        }
        println!("{newton} {path} {loose} {none}");
        let least = newton.min(path).min(loose).min(none);
        assert!(least > 20, "{newton} {path} {loose} {none}");
    }

    /// T3044: a path that closes on itself stops when it is back at its
    /// start: in small systems every path ends, there or past a polar's end,
    /// long before the most pieces, and with one piece fewer it is not at an
    /// end yet.
    #[test]
    fn a_closed_path_stops_at_its_start() {
        let sections: Vec<Option<StripSection>> = (0..4).map(|k| Some(stalling(k))).collect();
        let mut closed = 0;
        for n in 0..400 {
            let (cl0, s, start) = small_system(n);
            let angle = |i: usize, sec: &StripSection| {
                let cl = (0..4).fold(cl0[i], |c, j| c + s[i][j] * start[j]);
                sec.curve.effective_alpha(cl, start[i])
            };
            let run = |most: usize| {
                let problem = (&cl0[..], &s[..], &sections[..]);
                let mut passed = Passed::default();
                let pieces = walk(problem, &start, &angle, (most, most), &mut passed).unwrap();
                (pieces, passed.best)
            };
            let (pieces, best) = run(BRANCH_PIECES);
            assert!(pieces < BRANCH_PIECES / 4, "path {n}: {pieces} pieces");
            assert_eq!(run(pieces - 1).0, pieces - 1, "path {n}");
            closed += usize::from(best.is_none());
        }
        assert!(closed > 40, "{closed} paths without a solution");
    }
}
