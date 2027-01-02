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
//!
//! The mirror-image strips of a symmetric wing at a symmetric state move
//! together, so one half's path is the whole wing's at a quarter of the
//! products' size (T4056). A fin in the plane of symmetry has no lift then,
//! and what both halves do to it cancels: its strips stay as they are and are
//! not followed (T4064).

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
#[derive(Debug, Default, PartialEq)]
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

/// Mirror-image strips' lift, decambering and camber sensitivities (for the
/// largest of 1) differ by round-off only.
const MIRRORED: f64 = 1e-12;

/// The strips of a path (T4056): all with a section or, where the wing and its
/// state are symmetric, one of each pair of mirror images, whose mate moves
/// with it.
#[derive(Debug, Clone, PartialEq)]
struct Followed {
    /// The strips (from 0) in their order, each with its mate, if any, which
    /// comes after it.
    strips: Vec<(usize, Option<usize>)>,
}

impl Followed {
    /// Every strip for itself.
    fn all(sections: &[Option<StripSection>]) -> Self {
        let strips = (0..sections.len()).filter(|&i| sections[i].is_some());
        Self {
            strips: strips.map(|i| (i, None)).collect(),
        }
    }

    /// One strip of each pair; `None` without a pair, or where the strips are
    /// not each other's mirror images in every number. A fin's strips, in the
    /// plane of symmetry, are left out where they rest (T4064).
    fn half(
        (cl0, s, sections): (&[f64], &[Vec<f64>], &[Option<StripSection>]),
        start: &[f64],
    ) -> Option<Self> {
        let own = |i: usize| sections[i].as_ref();
        let near = |a: f64, b: f64| (a - b).abs() <= MIRRORED * a.abs().max(1.0);
        // A strip's mate has its lift, decambering, effect on itself and polar.
        let alike = |i: usize, j: usize| {
            near(cl0[i], cl0[j])
                && near(start[i], start[j])
                && near(s[i][i], s[j][j])
                && own(i) == own(j)
        };
        let n = cl0.len();
        let mut mate: Vec<usize> = (0..n).collect();
        let pair = |of: &[usize], mate: &mut [usize]| {
            for (k, &i) in of.iter().enumerate() {
                if mate[i] == i
                    && let Some(&j) = (of[k + 1..].iter()).find(|&&j| mate[j] == j && alike(i, j))
                {
                    (mate[i], mate[j]) = (j, i);
                }
            }
        };
        // Without lift or decambering, and its polar has none there either.
        let idle = |i: usize| {
            let lift = |s| Some(Strip::at(s, (i, None), s.curve.zero_lift)?.lift());
            near(0.0, cl0[i]) && near(0.0, start[i]) && {
                let lift = own(i).and_then(lift);
                lift.is_some_and(|cl| near(0.0, cl))
            }
        };
        let (idle, moving): (Vec<usize>, Vec<usize>) =
            (0..n).filter(|&i| own(i).is_some()).partition(|&i| idle(i));
        pair(&moving, &mut mate);
        // What two mirror images do to a fin's strip cancels, so it stays so
        // while they move together, and does nothing to them.
        let cancel = |k: usize, mate: &[usize], of: &[usize]| {
            of.iter().all(|&i| near(s[k][i], -s[k][mate[i]]))
        };
        let (rest, idle): (Vec<usize>, Vec<usize>) =
            idle.into_iter().partition(|&k| cancel(k, &mate, &moving));
        pair(&idle, &mut mate);
        let mut all = [moving, idle].concat();
        all.sort_unstable();
        let mirrored = |i: usize, j: usize| near(s[i][j], s[mate[i]][mate[j]]);
        let same = all.iter().all(|&i| all.iter().all(|&j| mirrored(i, j)))
            && rest.iter().all(|&k| cancel(k, &mate, &all));
        if !same || all.iter().all(|&i| mate[i] == i) {
            return None;
        }
        let first = all.into_iter().filter(|&i| mate[i] >= i);
        Some(Self {
            strips: (first.map(|i| (i, (mate[i] > i).then_some(mate[i])))).collect(),
        })
    }
}

/// How a path ended, after how many pieces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Pieces(usize),
    /// Two mirror images would part: both must be followed.
    Parted,
}

/// Where a path starts: the angle (radians) of a strip, by its number.
type From<'a> = dyn Fn(usize, &StripSection) -> f64 + 'a;

/// One decambered strip on the path.
#[derive(Clone, Copy)]
struct Strip<'a> {
    section: &'a StripSection,
    /// The strip's number (from 0) and its mirror image's that moves with it.
    index: usize,
    mate: Option<usize>,
    /// Its effective angle, radians.
    angle: f64,
    /// The polar's interval it is in: from row `piece` to `piece + 1`.
    piece: usize,
}

impl<'a> Strip<'a> {
    /// The strip `index` and its mate at that angle; `None` for a polar of a
    /// single row.
    fn at(
        section: &'a StripSection,
        (index, mate): (usize, Option<usize>),
        angle: f64,
    ) -> Option<Self> {
        let rows = &section.turned().alpha;
        if rows.len() < 2 || rows.len() != section.turned().cl.len() {
            return None;
        }
        let above = rows.partition_point(|a| a.to_radians() <= angle);
        Some(Self {
            section,
            index,
            mate,
            angle,
            piece: above.clamp(1, rows.len() - 1) - 1,
        })
    }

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
    let half = Followed::half(problem, start);
    let half = half.as_ref();
    let mut pieces = walk(problem, half, start, &from_start, branch, passed)?;
    // That path can close on itself: from the start's angles moved together.
    // They run side by side (T3441), and count as if one after the other.
    let near =
        |passed: &Passed| (passed.best.as_ref()).is_some_and(|(far, _)| far.within(NEAR, sections));
    if !near(passed) {
        let beside = |shift: f64| {
            let from = |i: usize, s: &StripSection| from_start(i, s) + shift.to_radians();
            let mut own = Passed::default();
            let pieces = walk(problem, half, start, &from, branch, &mut own)?;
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
                half,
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
/// pieces it had. `None` for a polar of a single row. With `half` the strips
/// move in pairs as long as they do on the whole wing's path.
fn walk(
    problem: (&[f64], &[Vec<f64>], &[Option<StripSection>]),
    half: Option<&Followed>,
    start: &[f64],
    from: &From,
    most: (usize, usize),
    into: &mut Passed,
) -> Option<usize> {
    if let Some(half) = half {
        let mut own = Passed::default();
        if let End::Pieces(pieces) = follow(problem, half, start, from, most, &mut own)? {
            into.keep(own);
            return Some(pieces);
        }
    }
    let all = Followed::all(problem.2);
    match follow(problem, &all, start, from, most, into)? {
        End::Pieces(pieces) => Some(pieces),
        End::Parted => None,
    }
}

/// [`walk`] with the strips of `followed`.
fn follow(
    (cl0, s, sections): (&[f64], &[Vec<f64>], &[Option<StripSection>]),
    followed: &Followed,
    start: &[f64],
    from: &From,
    (enough, most): (usize, usize),
    into: &mut Passed,
) -> Option<End> {
    let mut strips: Vec<Strip> = Vec::new();
    for &(index, mate) in &followed.strips {
        let section = sections[index].as_ref()?;
        strips.push(Strip::at(section, (index, mate), from(index, section))?);
    }
    let m = strips.len();
    // What a strip's decambering, and its mate's, does to another.
    let camber = |a: &Strip, b: &Strip| {
        let own = s[a.index][b.index];
        b.mate.map_or(own, |mate| own + s[a.index][mate])
    };
    let away: Vec<f64> = strips
        .iter()
        .map(|a| {
            let all = strips.iter().map(|b| camber(a, b) * b.decambering());
            a.lift() - cl0[a.index] - all.sum::<f64>()
        })
        .collect();
    let camber = strips
        .iter()
        .flat_map(|a| strips.iter().map(|b| camber(a, b)))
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
            return Some(End::Pieces(pieces - 1));
        }
        let (way, dt) = match system.direction(&away, &passed) {
            Direction::On(way, dt) => (way, dt),
            Direction::Nowhere => return Some(End::Pieces(pieces)),
            Direction::Parted => return Some(End::Parted),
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
                return Some(End::Pieces(pieces));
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
                    let more = 1 + usize::from(a.mate.is_some());
                    past = Some((count + more, strip, above));
                }
                delta[a.index] = end.decambering();
                if let Some(mate) = a.mate {
                    delta[mate] = delta[a.index];
                }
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
            return Some(End::Pieces(pieces));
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
    Some(End::Pieces(most))
}

/// Where a path goes on.
enum Direction {
    /// Each strip's angle and `t` with the largest change 1.
    On(Vec<f64>, f64),
    /// Nowhere: it ends.
    Nowhere,
    /// Two mirror images followed as one may part here.
    Parted,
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
    fn direction(&mut self, away: &[f64], passed: &[(usize, f64)]) -> Direction {
        let v = self.tangent(away);
        let on = |(way, dt)| Direction::On(way, dt);
        if passed.is_empty() {
            return v.map_or(Direction::Nowhere, on);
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
            return on(found);
        }
        if passed.iter().any(|&(k, _)| self.strips[k].mate.is_some()) {
            return Direction::Parted;
        }
        if passed.len() < 2 {
            return Direction::Nowhere;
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
                return on(found);
            }
            self.shift(k, sign < 0.0);
        }
        Direction::Nowhere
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
                mate: None,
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
                pieces += walk(problem, None, &start, &from, branch, &mut passed).unwrap();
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
                let pieces =
                    walk(problem, None, &start, &angle, (most, most), &mut passed).unwrap();
                (pieces, passed.best)
            };
            let (pieces, best) = run(BRANCH_PIECES);
            assert!(pieces < BRANCH_PIECES / 4, "path {n}: {pieces} pieces");
            assert_eq!(run(pieces - 1).0, pieces - 1, "path {n}");
            closed += usize::from(best.is_none());
        }
        assert!(closed > 40, "{closed} paths without a solution");
    }

    /// Two halves of four strips, mirror images of each other, and with `middle`
    /// a strip between them: their sections, lift, camber sensitivities and
    /// decambering to start from, strip `k`'s mate the `k`-th from the end.
    #[allow(clippy::type_complexity)]
    fn mirrored(
        n: usize,
        middle: bool,
    ) -> (Vec<Option<StripSection>>, Vec<f64>, Vec<Vec<f64>>, Vec<f64>) {
        let (cl0, near, start) = small_system(n);
        let across = small_system(n + 31).1;
        let m = 8 + usize::from(middle);
        // A strip's place in its half; 4 in the middle.
        let half = |i: usize| i.min(m - 1 - i);
        let s = |i: usize, j: usize| match (half(i), half(j)) {
            (4, 4) => 4.5,
            (4, k) | (k, 4) => -0.1 * (k + 1) as f64,
            (a, b) if (i < 4) == (j < 4) => near[a][b],
            (a, b) if a == b => -0.3,
            (a, b) => 0.25 * across[a.min(b)][a.max(b)],
        };
        let of = |values: &[f64], between: f64| {
            let value = |i| values.get(half(i)).copied().unwrap_or(between);
            (0..m).map(value).collect::<Vec<f64>>()
        };
        (
            (0..m).map(|i| Some(stalling(half(i)))).collect(),
            of(&cl0, 1.1),
            (0..m).map(|i| (0..m).map(|j| s(i, j)).collect()).collect(),
            of(&start, -0.05),
        )
    }

    /// T4056: the strips of a symmetric wing at a symmetric state are found in
    /// pairs, whichever number is not its mirror image's ends that, and strips
    /// without a section or a mate do not.
    #[test]
    fn mirror_images_are_found() {
        let pairs = |strips: &[(usize, Option<usize>)]| {
            let strips = strips.to_vec();
            Some(Followed { strips })
        };
        let (sections, cl0, s, start) = mirrored(3, false);
        let all = pairs(&[(0, Some(7)), (1, Some(6)), (2, Some(5)), (3, Some(4))]);
        assert_eq!(Followed::half((&cl0, &s, &sections), &start), all);

        // Round-off is no difference, a little more is.
        for (by, want) in [(1e-14, &all), (-1e-14, &all), (1e-10, &None)] {
            let moved = |x: &[f64]| [&[x[0] + by][..], &x[1..]].concat();
            let half = Followed::half((&moved(&cl0), &s, &sections), &start);
            assert_eq!(half, *want, "cl0 {by:e}");
            let half = Followed::half((&cl0, &s, &sections), &moved(&start));
            assert_eq!(half, *want, "start {by:e}");
            for j in 0..8 {
                let mut other = s.clone();
                other[2][j] += by;
                let half = Followed::half((&cl0, &other, &sections), &start);
                assert_eq!(half, *want, "s[2][{j}] {by:e}");
            }
        }

        // Another polar on one strip: it and its mate go alone, which the
        // others' mirror images allow.
        let mut other = sections.clone();
        other[6] = Some(stalling(9));
        let want = None;
        assert_eq!(Followed::half((&cl0, &s, &other), &start), want);

        // A strip in the middle and a pair without sections.
        let (mut sections, cl0, s, start) = mirrored(3, true);
        sections[1] = None;
        sections[7] = None;
        let want = pairs(&[(0, Some(8)), (2, Some(6)), (3, Some(5)), (4, None)]);
        assert_eq!(Followed::half((&cl0, &s, &sections), &start), want);

        // Nothing but strips without a mate is the whole wing.
        let (cl0, s, start) = small_system(5);
        let sections: Vec<Option<StripSection>> = (0..4).map(|k| Some(stalling(k))).collect();
        assert_eq!(Followed::half((&cl0, &s, &sections), &start), None);
        assert_eq!(Followed::half((&[], &[], &[]), &[]), None);
    }

    /// T4064: two strips of a fin between the halves of [`mirrored`]'s wing,
    /// without lift: what the strips `i` and `7 - i` of the wing do to them
    /// and they to the wing has the other sign on the other side.
    #[allow(clippy::type_complexity)]
    fn with_fin(n: usize) -> (Vec<Option<StripSection>>, Vec<f64>, Vec<Vec<f64>>, Vec<f64>) {
        let (mut sections, mut cl0, mut s, mut start) = mirrored(n, false);
        for (i, row) in s.iter_mut().enumerate() {
            let by = 0.1 * (i as f64 - 3.5);
            row.splice(4..4, [by, 2.0 * by]);
        }
        for k in [1.0, 3.0] {
            let to = |i: usize| -0.07 * k * (i as f64 - 3.5);
            let mut row: Vec<f64> = (0..8).map(to).collect();
            let own = if k == 1.0 { [4.0, -0.4] } else { [-0.5, 4.2] };
            row.splice(4..4, own);
            s.insert(if k == 1.0 { 4 } else { 5 }, row);
            sections.insert(4, Some(stalling(2)));
            cl0.insert(4, 0.0);
            start.insert(4, 0.0);
        }
        (sections, cl0, s, start)
    }

    /// T4064: a fin's strips are left out while they rest, and followed with
    /// all the others where anything keeps them from it.
    #[test]
    fn a_fin_at_rest_is_left_out() {
        let (sections, cl0, s, start) = with_fin(3);
        let wing = [(0, Some(9)), (1, Some(8)), (2, Some(7)), (3, Some(6))];
        let strips = wing.to_vec();
        let want = Some(Followed { strips });
        assert_eq!(Followed::half((&cl0, &s, &sections), &start), want);

        for k in [4, 5] {
            for (by, want) in [(1e-14, &want), (-1e-14, &want), (1e-10, &None)] {
                let moved = |x: &[f64]| [&x[..k], &[x[k] + by], &x[k + 1..]].concat();
                let half = Followed::half((&moved(&cl0), &s, &sections), &start);
                assert_eq!(half, *want, "cl0[{k}] {by:e}");
                let half = Followed::half((&cl0, &s, &sections), &moved(&start));
                assert_eq!(half, *want, "start[{k}] {by:e}");
                for i in (0..4).chain(6..10) {
                    let mut other = s.clone();
                    other[k][i] += by;
                    let half = Followed::half((&cl0, &other, &sections), &start);
                    assert_eq!(half, *want, "s[{k}][{i}] {by:e}");
                }
            }
            // What one of its strips does to another, or to the wing, is
            // nothing while it rests.
            let mut other = s.clone();
            other[k][9 - k] += 0.1;
            other[2][k] += 0.1;
            assert_eq!(Followed::half((&cl0, &other, &sections), &start), want);
        }

        // A cambered polar's lift, read on the straight line between its two
        // rows about zero lift, is not quite zero there: no rest.
        let mut cambered = sections.clone();
        let mut polar = stalling(2).polar.clone();
        polar.cl = polar
            .alpha
            .iter()
            .map(|a| (0.1 * a - 0.04).min(1.2))
            .collect();
        cambered[5] = Some(StripSection::new(polar.clone()).unwrap());
        assert_eq!(Followed::half((&cl0, &s, &cambered), &start), None);
        // A symmetric one's is, also where it has no row at zero degrees.
        polar.alpha = (-10..=30).map(|a| f64::from(a) - 0.5).collect();
        polar.cl = polar.alpha.iter().map(|a| (0.1 * a).min(1.2)).collect();
        cambered[5] = Some(StripSection::new(polar).unwrap());
        assert_eq!(Followed::half((&cl0, &s, &cambered), &start), want);

        // A stabilizer without lift is no fin: it moves with the wing. What it
        // does to the fin has to cancel too.
        let (mut sections, mut cl0, mut s, mut start) = with_fin(3);
        for (i, row) in s.iter_mut().enumerate() {
            let fin = i == 4 || i == 5;
            row.extend(if fin { [0.05, -0.05] } else { [-0.03, -0.03] });
        }
        for own in [[4.4, -0.2], [-0.2, 4.4]] {
            s.push([vec![-0.1; 4], vec![0.0; 2], vec![-0.1; 4], own.to_vec()].concat());
            sections.push(Some(stalling(0)));
            cl0.push(0.0);
            start.push(0.0);
        }
        let strips = [&wing[..], &[(10, Some(11))]].concat();
        let all = Some(Followed { strips });
        assert_eq!(Followed::half((&cl0, &s, &sections), &start), all);
        s[4][11] = 0.05;
        assert_eq!(Followed::half((&cl0, &s, &sections), &start), None);

        // A strip across the plane of symmetry pushes the fin, unless it does
        // nothing to it.
        let (mut sections, mut cl0, mut s, mut start) = with_fin(3);
        for (i, row) in s.iter_mut().enumerate() {
            let fin = i == 4 || i == 5;
            row.push(if fin { 0.0 } else { -0.2 });
        }
        s.push([vec![-0.1; 4], vec![0.3; 2], vec![-0.1; 4], vec![4.5]].concat());
        sections.push(Some(stalling(1)));
        cl0.push(1.1);
        start.push(-0.02);
        let strips = [&wing[..], &[(10, None)]].concat();
        let want = Some(Followed { strips });
        assert_eq!(Followed::half((&cl0, &s, &sections), &start), want);
        s[5][10] = 0.01;
        assert_eq!(Followed::half((&cl0, &s, &sections), &start), None);
    }

    /// T4064: a fin at rest changes nothing of what the wing's halves pass,
    /// and the whole wing's path with the fin on it, where it ends at a
    /// solution, has the same one.
    #[test]
    fn a_fin_at_rest_moves_nothing() {
        let (mut solved, mut alike) = (0, 0);
        for n in 0..97 {
            let (sections, cl0, s, start) = with_fin(n);
            let mut bare = sections.clone();
            (bare[4], bare[5]) = (None, None);
            let run = |sections: &[Option<StripSection>], half: bool| {
                let problem = (&cl0[..], &s[..], sections);
                let half = half.then(|| Followed::half(problem, &start).unwrap());
                let from = |i: usize, sec: &StripSection| {
                    let cl = (0..10).filter(|&j| sections[j].is_some());
                    let cl = cl.fold(cl0[i], |c, j| c + s[i][j] * start[j]);
                    sec.curve.effective_alpha(cl, start[i])
                };
                let most = (BRANCH_PIECES, BRANCH_PIECES);
                let mut passed = Passed::default();
                let pieces = walk(problem, half.as_ref(), &start, &from, most, &mut passed);
                (pieces.unwrap(), passed)
            };
            let [with, without] = [&sections, &bare].map(|s| run(s, true));
            let all = run(&sections, false);
            // Where the halves part, the whole wing is followed in both.
            let (Some((far, x)), Some((_, y))) = (&with.1.best, &without.1.best) else {
                continue;
            };
            solved += 1;
            assert_eq!((x[4], x[5], y[4], y[5]), (0.0, 0.0, 0.0, 0.0), "{n}");
            assert_eq!((with.0, x), (without.0, y), "{n}");
            if let Some((other, z)) = &all.1.best
                && other.broken == 0
            {
                assert!((far.change - other.change).abs() < 1e-10, "{n}");
                for (a, b) in x.iter().zip(z) {
                    assert!((a - b).abs() < 1e-11, "{n}: {a} {b}");
                }
                alike += 1;
            }
        }
        println!("{solved} {alike}");
        assert!(solved > 30 && alike > 30, "{solved} {alike}");
    }

    /// T4056: the path of one half is that of the whole wing: as many pieces,
    /// the same solution to round-off and the same strips past a polar's end.
    /// Where two mirror images may part, the whole wing's is followed.
    #[test]
    fn a_symmetric_wing_s_path_is_that_of_one_half() {
        let most = (BRANCH_PIECES, BRANCH_PIECES);
        let [mut solved, mut none, mut past, mut parted] = [0; 4];
        for n in 0..294 {
            let (sections, mut cl0, mut s, mut start) = mirrored(n / 2, n % 2 == 1);
            if n >= 194 {
                // All alike but for their stall, which they come to together
                // from zero lift.
                let beside = -0.02 * (n - 194) as f64;
                cl0.fill(1.6);
                start.fill(0.0);
                for (i, row) in s.iter_mut().enumerate() {
                    row.fill(beside);
                    row[i] = 4.5;
                }
            }
            let problem = (&cl0[..], &s[..], &sections[..]);
            let half = Followed::half(problem, &start).unwrap();
            let from = |i: usize, sec: &StripSection| {
                if n >= 194 {
                    return sec.curve.zero_lift;
                }
                let cl = (0..cl0.len()).fold(cl0[i], |c, j| c + s[i][j] * start[j]);
                sec.curve.effective_alpha(cl, start[i])
            };
            let run = |half: Option<&Followed>| {
                let mut passed = Passed::default();
                let pieces = walk(problem, half, &start, &from, most, &mut passed).unwrap();
                (pieces, passed)
            };
            let (whole, by_half) = (run(None), run(Some(&half)));
            let mut own = Passed::default();
            if follow(problem, &half, &start, &from, most, &mut own) == Some(End::Parted) {
                assert_eq!(by_half, whole, "{n}");
                parted += 1;
                continue;
            }
            assert_eq!(whole.0, by_half.0, "{n}: pieces");
            let near = |a: f64, b: f64| {
                assert!((a - b).abs() < 1e-12 * a.abs().max(1.0), "{n}: {a} {b}");
            };
            match (&whole.1.best, &by_half.1.best) {
                (Some((_, a)), Some((_, b))) => {
                    a.iter().zip(b).for_each(|(&a, &b)| near(a, b));
                    solved += 1;
                }
                (None, None) => none += 1,
                (a, b) => panic!("{n}: {a:?} {b:?}"),
            }
            match (whole.1.past, by_half.1.past) {
                (Some(a), Some(b)) => {
                    assert_eq!((a.strip, a.above), (b.strip, b.above), "{n}");
                    assert_eq!((a.count, a.far.broken), (b.count, b.far.broken), "{n}");
                    near(a.far.change, b.far.change);
                    past += 1;
                }
                (a, b) => assert_eq!(a, b, "{n}"),
            }
        }
        println!("{solved} {none} {past} {parted}");
        let least = solved.min(none).min(past).min(parted);
        assert!(least >= 5, "{solved} {none} {past} {parted}");
    }

    /// T4056: a real lattice's wing is found to be symmetric, at no sideslip
    /// only, and its path past the stall is the whole wing's.
    #[test]
    fn a_wing_is_followed_by_halves() {
        const AVL: &str = "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                           SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
                           SECTION\n0 0 0 1 0\nSECTION\n1 4 0.3 0.7 2\n";
        let file = volar_io::avl::parse_avl(AVL).unwrap();
        let mesh =
            volar_geom::mesh::Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
        let at = [0.25, 0.0, 0.0];
        let wing = crate::exec::Prepared::new(&file, &mesh, 0.0, at, at).unwrap();
        let camber = wing.strip_camber(&mesh).unwrap();
        let sections = vec![Some(stalling(0)); mesh.strips.len()];
        let n = sections.len();
        for (alpha, beta) in [
            (12.0, 0.0),
            (14.0, 0.0),
            (17.0, 0.0),
            (25.0, 0.0),
            (14.0, 1.0),
        ] {
            let p = crate::exec::OperatingPoint {
                alpha: f64::to_radians(alpha),
                beta: f64::to_radians(beta),
                wrot: volar_geom::Vec3::ZERO,
                delcon: Vec::new(),
                mach: 0.0,
                xyz_ref: at,
                cdref: 0.0,
            };
            let cl0 = wing.strip_cl0(&mesh, &p, &[]);
            let s = camber.matrix(&mesh, crate::vinfab(p.alpha, p.beta).v, p.wrot);
            let problem = (&cl0[..], &s[..], &sections[..]);
            let start = vec![0.0; n];
            let half = Followed::half(problem, &start);
            if beta != 0.0 {
                assert_eq!(half, None);
                continue;
            }
            let half = half.unwrap();
            assert_eq!(half.strips.len(), n / 2);
            assert!(half.strips.iter().all(|&(i, mate)| mate == Some(i + n / 2)));
            let from = |_: usize, sec: &StripSection| sec.curve.zero_lift;
            let run = |half: Option<&Followed>| {
                let (mut passed, most) = (Passed::default(), most_pieces(n));
                let pieces = walk(problem, half, &start, &from, (most, most), &mut passed);
                (pieces.unwrap(), passed.best)
            };
            let ((whole, a), (by_half, b)) = (run(None), run(Some(&half)));
            assert_eq!(whole, by_half, "{alpha} deg");
            assert!(whole > 1000, "{alpha} deg: {whole} pieces");
            let ((_, a), (_, b)) = (a.unwrap(), b.unwrap());
            for (i, (a, b)) in a.iter().zip(&b).enumerate() {
                assert!((a - b).abs() < 1e-12, "{alpha} deg, strip {i}: {a} {b}");
            }
        }
    }
}
