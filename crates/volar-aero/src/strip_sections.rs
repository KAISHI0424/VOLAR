//! Decambering's strip sections from a `--polars` side file (T1586; plan
//! D2, VOLAR's own): each strip's lift, drag and moment polar at its own
//! Reynolds and Mach numbers, blended across the span from the two sections
//! beside it.

use std::fmt;
use volar_math::Portable;

use volar_io::polar::PolarSet;

use crate::decamber::{DecamberError, StripSection};
use crate::polar::{SpanPolars, StripWeight, bracket};

/// Every strip's section, from [`strip_sections`].
#[derive(Debug, Clone, PartialEq)]
pub struct StripSections {
    /// One per strip; `None` when neither section beside it has a polar.
    pub sections: Vec<Option<StripSection>>,
    /// The strips (from 0) whose Reynolds or Mach number lies outside a
    /// table: the table's nearest set stands in, as in the lookups of
    /// [`crate::polar::lookup`].
    pub clamped: Vec<usize>,
}

/// Why a strip has no section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StripSectionsProblem {
    /// The sets its polar is blended from share fewer than two angles of
    /// attack between them.
    NoCommonAlphas,
    /// With [`SpanPolars::karman_tsien`]: a table's lift or moment is too
    /// negative for the rule at the strip's Mach number
    /// ([`crate::compress::karman_tsien_polar`]).
    KarmanTsien,
    /// The blended polar has no lift curve.
    Polar(DecamberError),
}

/// Why the strips have no sections.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StripSectionsError {
    /// A strip (from 0) and what is wrong with its polar.
    Strip {
        /// The strip, from 0.
        strip: usize,
        /// What is wrong.
        problem: StripSectionsProblem,
    },
}

impl fmt::Display for StripSectionsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Strip { strip, problem } => {
                write!(f, "strip {}: ", strip + 1)?;
                match problem {
                    StripSectionsProblem::NoCommonAlphas => {
                        f.write_str("its section polars share no range of alpha")
                    }
                    StripSectionsProblem::KarmanTsien => f.write_str(
                        "its section polar's lift or moment is too negative for the Karman-Tsien rule at its Mach number",
                    ),
                    StripSectionsProblem::Polar(e) => e.fmt(f),
                }
            }
        }
    }
}

impl std::error::Error for StripSectionsError {}

/// The set whose values at every angle both `a` and `b` cover are
/// `mix(a's, b's)`, on the rows of the two; `None` with fewer than two such
/// rows.
fn mixed(a: &PolarSet, b: &PolarSet, mix: impl Fn(f64, f64) -> f64) -> Option<PolarSet> {
    let ends = |s: &PolarSet| (s.alpha[0], s.alpha[s.alpha.len() - 1]);
    let ((a0, a1), (b0, b1)) = (ends(a), ends(b));
    let (first, last) = (a0.max(b0), a1.min(b1));
    let mut alpha: Vec<f64> = (a.alpha.iter().chain(&b.alpha).copied())
        .filter(|x| (first..=last).contains(x))
        .collect();
    alpha.sort_by(f64::total_cmp);
    alpha.dedup();
    if alpha.len() < 2 {
        return None;
    }
    let mut out = PolarSet {
        reynolds: mix(a.reynolds, b.reynolds),
        mach: mix(a.mach, b.mach),
        cl: Vec::with_capacity(alpha.len()),
        cd: Vec::with_capacity(alpha.len()),
        cm: Vec::with_capacity(alpha.len()),
        alpha: Vec::new(),
    };
    for &x in &alpha {
        let (p, q) = (a.at_alpha(x).ok()?, b.at_alpha(x).ok()?);
        out.cl.push(mix(p.cl, q.cl));
        out.cd.push(mix(p.cd, q.cd));
        out.cm.push(mix(p.cm, q.cm));
    }
    out.alpha = alpha;
    Some(out)
}

/// `table`'s polar against alpha at `reynolds` and `mach`: linear in
/// log(Re) and in Mach between the sets around them at every angle, the
/// nearest set's past an end (`true` beside it), as
/// [`crate::polar::lookup`] picks and weighs them. A set's own numbers give
/// that set. `None` when the sets share fewer than two angles.
///
/// # Panics
/// If `table` is empty or holds a set without rows.
#[must_use]
pub fn table_polar(table: &[PolarSet], reynolds: f64, mach: f64) -> Option<(PolarSet, bool)> {
    let linear = |t: f64| move |a: f64, b: f64| a + t * (b - a);
    let mut machs: Vec<f64> = table.iter().map(|s| s.mach).collect();
    machs.sort_by(f64::total_cmp);
    machs.dedup();
    let at_mach = |m: f64| {
        let mut sets: Vec<&PolarSet> = table.iter().filter(|s| s.mach == m).collect();
        sets.sort_by(|a, b| a.reynolds.total_cmp(&b.reynolds));
        let res: Vec<f64> = sets.iter().map(|s| s.reynolds).collect();
        let (i, j, t, clamped) = bracket(&res, reynolds, Portable::pln);
        if i == j {
            return Some((sets[i].clone(), clamped));
        }
        let set = mixed(sets[i], sets[j], linear(t))?;
        Some((PolarSet { reynolds, ..set }, clamped))
    };
    let (i, j, t, clamped) = bracket(&machs, mach, |x| x);
    let (a, past) = at_mach(machs[i])?;
    if i == j {
        return Some((a, past || clamped));
    }
    let (b, other) = at_mach(machs[j])?;
    let set = mixed(&a, &b, linear(t))?;
    Some((PolarSet { mach, ..set }, past || other))
}

/// Every strip's [`StripSection`] from the side file's tables (T1586): at
/// the strip's Reynolds number `reynolds[j]` and the Mach number `mach`,
/// [`table_polar`] of the two sections beside it, blended angle by angle
/// with AVL's `CDCL` weights as [`crate::polar::strip_lookup`] blends their
/// drag. A strip with a polar on one side only takes that one whole: half a
/// lift curve would be no section's.
///
/// With [`SpanPolars::sweep_cos`] (simple sweep theory) strip `j`, whose
/// cosine of sweep is `c`, reads its tables at Mach `c` times `mach`; its
/// polar's angles are the tables' times `c` and its lift, drag and moment
/// theirs times `c^2`. With [`SpanPolars::karman_tsien`] the tables are
/// measured at Mach 0: each is read there, its Reynolds number alone
/// clamped, and taken to the strip's Mach number row by row
/// ([`crate::compress::karman_tsien_polar`]) before the blend (T2711), as
/// the lookups do ([`crate::compress::lookup_karman_tsien`]). [`SpanPolars::wave_drag`] adds no lift and is left
/// out.
///
/// Each strip has the lattice's lift slope (T3828, [`StripSection::on_lattice`]):
/// `slopes[j]`, that at Mach 0 ([`crate::decamber::lattice_slope`]), and with
/// simple sweep theory `c` times it. Without that the polar is taken as the
/// streamwise strip's of an unswept wing, and so is the slope: what the sweep
/// takes off the lattice's lift stays off.
///
/// # Errors
/// [`StripSectionsError`], for the first strip whose polar can't be used.
///
/// # Panics
/// If `weights`, `reynolds` and `slopes` differ in length, or `weights` name a
/// surface or section that `polars` lacks.
pub fn strip_sections(
    polars: &SpanPolars,
    weights: &[StripWeight],
    reynolds: &[f64],
    mach: f64,
    slopes: &[f64],
) -> Result<StripSections, StripSectionsError> {
    assert_eq!(weights.len(), reynolds.len(), "one Reynolds number a strip");
    assert_eq!(weights.len(), slopes.len(), "one lift slope a strip");
    let mut out = StripSections {
        sections: Vec::with_capacity(weights.len()),
        clamped: Vec::new(),
    };
    for (strip, (w, &re)) in weights.iter().zip(reynolds).enumerate() {
        let refuse = |problem| StripSectionsError::Strip { strip, problem };
        let none = StripSectionsProblem::NoCommonAlphas;
        let cos = polars.sweep_cos.as_ref().map(|c| c[strip]);
        let secs = &polars.sections[w.surface];
        let here = mach * cos.unwrap_or(1.0);
        let read = |k: usize| {
            let table = &polars.tables[k];
            if !polars.karman_tsien {
                return table_polar(table, re, here).ok_or(refuse(none));
            }
            let (set, past) = table_polar(table, re, 0.0).ok_or(refuse(none))?;
            let set = crate::compress::karman_tsien_polar(&set, here);
            let set = set.ok_or(refuse(StripSectionsProblem::KarmanTsien))?;
            Ok((set, past))
        };
        let at = |table: Option<usize>| table.map(read).transpose();
        let (l, r) = (secs[w.section], secs[w.section + 1]);
        let (mut set, past) = match (at(l)?, at(r.filter(|_| l != r))?) {
            (None, None) => {
                out.sections.push(None);
                continue;
            }
            (Some(one), None) | (None, Some(one)) => one,
            (Some((a, pa)), Some((b, pb))) => {
                let mix = |x: f64, y: f64| (1.0 - w.frac) * x + w.frac * y;
                (mixed(&a, &b, mix).ok_or(refuse(none))?, pa || pb)
            }
        };
        if past {
            out.clamped.push(strip);
        }
        if let Some(c) = cos {
            set.alpha.iter_mut().for_each(|a| *a *= c);
            for v in [&mut set.cl, &mut set.cd, &mut set.cm] {
                v.iter_mut().for_each(|x| *x *= c * c);
            }
        }
        let slope = slopes[strip] * cos.unwrap_or(1.0);
        let section = StripSection::on_lattice(set, slope)
            .map_err(|e| refuse(StripSectionsProblem::Polar(e)))?;
        out.sections.push(Some(section));
    }
    Ok(out)
}
