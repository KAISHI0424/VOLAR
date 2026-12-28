//! Where along a root locus a mode changes its MIL-F-8785C level (T3338): the
//! places between the rows that `volar locus --levels` lists, found as those at
//! which a mode turns unstable are ([`crate::locus::locus_crossings`]).

use crate::eigen::Eigenvalue;
use crate::hq::{AircraftClass, Category, Level, mode_level};
use crate::locus::{LocusError, MOST_CROSSINGS, named, next_look, only_modes};
use crate::names::{ModeInfo, ModeName};
use crate::sysmat::SysInputs;
use crate::washout::RowSystem;

/// A change of a mode's level along a locus ([`level_changes`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LevelChange {
    /// The swept value from which it has the new level.
    pub value: f64,
    /// The mode.
    pub name: ModeName,
    /// Its level before the value, in the sweep's direction.
    pub from: Level,
    /// Its level from the value on.
    pub to: Level,
}

/// The modes of the system at one value.
#[derive(Clone)]
struct Probe {
    x: f64,
    modes: Vec<(ModeInfo, Level)>,
}

impl Probe {
    /// The mode of a name, of several (an overdamped short period's two real
    /// roots) the one of the worst level, which counts.
    fn mode(&self, name: ModeName) -> Option<&(ModeInfo, Level)> {
        let its = self.modes.iter().filter(|m| m.0.name == name);
        its.max_by_key(|m| m.1)
    }

    fn level(&self, name: ModeName) -> Option<Level> {
        self.mode(name).map(|m| m.1)
    }
}

/// Two neighbouring values of the sweep and those looked at between them.
struct Interval {
    /// In the sweep's order.
    probes: Vec<Probe>,
    /// The places between two of them that are not narrowed down any more, by
    /// the value before.
    narrowed: Vec<f64>,
}

impl Interval {
    fn of(first: &Probe, last: &Probe) -> Self {
        Self {
            probes: vec![first.clone(), last.clone()],
            narrowed: Vec::new(),
        }
    }

    /// The modes' names, in the order they come in.
    fn names(&self) -> Vec<ModeName> {
        let mut names = Vec::new();
        for (info, _) in self.probes.iter().flat_map(|p| &p.modes) {
            if !names.contains(&info.name) {
                names.push(info.name);
            }
        }
        names
    }

    fn whole(&self) -> f64 {
        self.probes[self.probes.len() - 1].x - self.probes[0].x
    }

    /// Whether the place between probe `k` and the next is narrow enough.
    fn settled(&self, k: usize) -> bool {
        let (a, b) = (self.probes[k].x, self.probes[k + 1].x);
        (b - a).abs() <= 1e-12 * self.whole().abs() || self.narrowed.contains(&a)
    }

    /// The first probe after which the mode `name` has another level at the
    /// next one, with a place between them still to be narrowed down. Where it
    /// is gone at one of the two the place counts if it came with another level
    /// than it left with (`had` before the interval), or if the interval's
    /// two ends differ.
    fn unsettled(&self, name: ModeName, had: Option<Level>) -> Option<usize> {
        let level: Vec<Option<Level>> = self.probes.iter().map(|p| p.level(name)).collect();
        let ends = level[0] != level[level.len() - 1];
        let other = |a: Option<Level>, b: Option<Level>| a.is_some() && a != b;
        let differ = |k: usize| match (level[k], level[k + 1]) {
            (a, b) if a == b => false,
            (Some(_), Some(_)) => true,
            (None, to) => ends || other(level[..k].iter().rev().find_map(|l| *l).or(had), to),
            (from, None) => ends || other(level[k + 1..].iter().find_map(|l| *l), from),
        };
        (0..level.len() - 1).find(|&k| differ(k) && !self.settled(k))
    }

    /// Narrows the place after probe `k` down to where the mode `name` leaves
    /// the level it has there; every system looked at joins the probes.
    fn narrow(
        &mut self,
        name: ModeName,
        mut k: usize,
        judge: impl Fn(&ModeInfo) -> Level,
        look: impl Fn(f64) -> Result<Probe, LocusError>,
    ) -> Result<(), LocusError> {
        let (whole, start) = (self.whole(), self.probes[k].level(name));
        for step in 0.. {
            let (a, b) = (&self.probes[k], &self.probes[k + 1]);
            let width = b.x - a.x;
            if self.settled(k) {
                break;
            }
            let both = a.mode(name).zip(b.mode(name));
            let meets = both.and_then(|(a, b)| expected(&a.0, &b.0, &judge));
            let least = 0.5e-12 * (whole / width).abs();
            let x = a.x + next_look(meets, step, least) * width;
            if x == a.x || x == b.x {
                self.narrowed.push(a.x);
                break;
            }
            let probe = look(x)?;
            let same = probe.level(name) == start;
            self.probes.insert(k + 1, probe);
            k += usize::from(same);
        }
        Ok(())
    }
}

/// The mode a share `s` of the way from `a` to `b`, with each number that a
/// level is judged by on the line between theirs: for a time to double or half
/// it is the rate.
fn between(a: &ModeInfo, b: &ModeInfo, s: f64) -> ModeInfo {
    let on = |a: f64, b: f64| a + s * (b - a);
    let rate = |m: &ModeInfo| {
        let of = |t: Option<f64>| t.map_or(0.0, f64::recip);
        of(m.time_to_double) - of(m.time_to_half)
    };
    let rate = on(rate(a), rate(b));
    ModeInfo {
        natural_frequency: on(a.natural_frequency, b.natural_frequency),
        damping_ratio: on(a.damping_ratio, b.damping_ratio),
        time_to_double: (rate > 0.0).then(|| rate.recip()),
        time_to_half: (rate < 0.0).then(|| -rate.recip()),
        roll_sideslip: a.roll_sideslip.zip(b.roll_sideslip).map(|(a, b)| on(a, b)),
        ..*a
    }
}

/// The share of the way from `a` to `b` at which the modes [`between`] them
/// leave the level `start` of `a`, for the next look only; `None` where `b` has
/// it too.
fn expected(a: &ModeInfo, b: &ModeInfo, level: impl Fn(&ModeInfo) -> Level) -> Option<f64> {
    let start = level(a);
    if level(b) == start {
        return None;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if level(&between(a, b, mid)) == start {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(hi)
}

/// Where the level of a mode changes along the sweep of `values`, in that
/// order, for the category and class `levels`: each place found by narrowing
/// the interval of two neighbouring values until it is `1e-12` of it, in about a
/// dozen systems. `system_at` gives the system at a value, its matrix and its
/// inputs. A mode is judged by its name, as in `volar locus --levels`; of
/// several of one name the worst level counts. Between two values at which a
/// mode has one level only the systems of the other modes' searches show whether
/// it leaves it and comes back (T3393), and whether there is a
/// mode in between that neither value has: what none of those systems falls on
/// stays unseen, and needs a finer sweep. A mode that is gone for a while (a roll that is one oscillation
/// with the spiral) and comes back with another level changes it where it comes
/// back, whether or not one of `values` falls where it is gone (T3392).
///
/// AVL's size limit of an eigenvalue, under which it drops a slow mode, is left
/// out as [`crate::locus::locus_crossings`] does: a phugoid's real root that
/// turns unstable changes its level where it is zero, not where it is dropped.
///
/// # Errors
/// What `system_at` refuses, or when the eigensolver fails.
pub fn level_changes<S: Into<RowSystem>>(
    values: &[f64],
    levels: (Category, AircraftClass),
    system_at: impl Fn(f64) -> Result<(S, SysInputs), LocusError>,
) -> Result<Vec<LevelChange>, LocusError> {
    let judge = |info: &ModeInfo| mode_level(info, levels.0, levels.1);
    let probe = |x: f64, system: &RowSystem, p: &SysInputs, all: bool| {
        let found = named(system, p, all).map_err(|e| LocusError::Eigen(x, e))?;
        // Whether they are all modes, and none the round-off of a zero.
        let values: Vec<Eigenvalue> = found.iter().map(|n| n.0).collect();
        let sound = only_modes(&values, p);
        let modes = found.into_iter().filter_map(|(_, info)| info);
        let modes = modes.map(|info| (info, judge(&info))).collect();
        Ok((Probe { x, modes }, sound))
    };
    let mut out = Vec::new();
    // Each row with every mode, if they are sound, and with those that AVL keeps.
    let rows = values.iter().map(|&x| {
        let (system, p) = system_at(x)?;
        let a = system.into();
        let (all, sound) = probe(x, &a, &p, true)?;
        Ok((sound.then_some(all), probe(x, &a, &p, false)?.0))
    });
    let rows: Vec<(Option<Probe>, Probe)> = rows.collect::<Result<_, LocusError>>()?;
    // The level that each mode had last.
    let mut last_had: Vec<(ModeName, Level)> = Vec::new();
    for ends in rows.windows(2) {
        let every = ends[0].0.as_ref().zip(ends[1].0.as_ref());
        let (first, last) = every.unwrap_or((&ends[0].1, &ends[1].1));
        let look = |x: f64| -> Result<Probe, LocusError> {
            let (system, p) = system_at(x)?;
            Ok(probe(x, &system.into(), &p, every.is_some())?.0)
        };
        let mut between = Interval::of(first, last);
        let had = |name| last_had.iter().find(|l| l.0 == name).map(|l| l.1);
        // The systems of each mode's search serve the others, so that a mode is
        // looked at again until none has a change left to narrow down (T3393).
        let mut searched = Vec::new();
        while let Some((name, at)) = (between.names().into_iter())
            .filter(|name| searched.iter().filter(|n| *n == name).count() < MOST_CROSSINGS)
            .find_map(|name| Some((name, between.unsettled(name, had(name))?)))
        {
            searched.push(name);
            between.narrow(name, at, judge, look)?;
        }
        let mut here = Vec::new();
        for name in between.names() {
            let at = last_had.iter().position(|l| l.0 == name);
            let mut level = at.map(|k| last_had[k].1);
            for (k, probe) in between.probes.iter().enumerate() {
                let Some(to) = probe.level(name) else {
                    continue;
                };
                if let Some(from) = level.filter(|from| *from != to)
                    && k > 0
                    && between.settled(k - 1)
                {
                    here.push(LevelChange {
                        value: probe.x,
                        name,
                        from,
                        to,
                    });
                }
                level = Some(to);
            }
            let Some(level) = level else { continue };
            match at {
                Some(k) => last_had[k].1 = level,
                None => last_had.push((name, level)),
            }
        }
        here.sort_by(|a: &LevelChange, b| {
            let along = |c: &LevelChange| (c.value - first.x).abs();
            along(a).total_cmp(&along(b))
        });
        out.extend(here);
    }
    Ok(out)
}
