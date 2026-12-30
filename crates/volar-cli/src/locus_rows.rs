//! The rows of `volar locus` (T882, moved from the binary's locus.rs so that
//! the Python module gives the same, T3036): the eigenvalues of a run case's
//! system over a sweep of the flight speed, the mass or a damper's gain.

use volar_dyn::hq::{Level, mode_level};
use volar_dyn::lagterms::with_rate_terms;
use volar_dyn::locus::{
    LocusCrossing, LocusError, LocusRow, gain_locus, inputs_locus, inputs_locus_with,
    lagged_gain_locus, level_speed_inputs, locus_crossings, mass_inputs, sweep_inputs,
    systems_locus, washed_gain_locus,
};
use volar_dyn::locus_levels::{LevelChange, level_changes};
use volar_dyn::meetings::{LocusMeeting, locus_meetings};
use volar_dyn::names::{ModeInfo, ModeName};
use volar_dyn::response::{
    ANGLE_STATES, CSV_HEADER, CSV_HEADER_DEG, bode_summary, closed_loop, log_frequencies,
};
use volar_dyn::sysmat::{Missing, StateSpace, SysInputs, appmat, ip, sysmat};
use volar_dyn::washout::{LaggedLoop, RowSystem, WashedLoop};

use crate::cli::Levels;
use crate::dynamics::{CaseSystem, LagModel, Loaded, cg_row_systems, polar_row_systems};
use crate::modes_json::{level_meaning, levels_json};

/// The system and the inputs of the system at a value, as the searches between
/// the rows take them.
type SystemAt<'a> = dyn Fn(f64) -> Result<(RowSystem, SysInputs), LocusError> + 'a;

/// What the locus sweeps, and its values.
#[derive(Debug, Clone)]
pub enum Swept {
    /// The flight speed at the case's density.
    Speed(Vec<f64>),
    /// The flight speed in level flight.
    LevelSpeed(Vec<f64>),
    /// The mass, with the inertias scaled.
    Mass(Vec<f64>),
    /// The gain of a damper (T3174).
    Gain(GainSweep),
}

/// A sweep of the gain of the loop in which a control moves by minus the gain
/// times a state, as `volar bode --loop` has it.
#[derive(Debug, Clone, PartialEq)]
pub struct GainSweep {
    /// The control's column.
    pub control: usize,
    /// The state's row.
    pub state: usize,
    /// The gains, the control's degrees per unit of the state.
    pub gains: Vec<f64>,
    /// The state, if it is an angle or a rate, is in degrees, not radians.
    pub degrees: bool,
    /// The time constant of a washout filter in the loop, in seconds (T3344).
    pub washout: Option<f64>,
    /// The time constant of the control's lag behind the damper, in seconds
    /// (T3362).
    pub servo: Option<f64>,
}

impl GainSweep {
    /// The state's name, as `volar bode` has it.
    #[must_use]
    pub fn state_name(&self) -> &'static str {
        let names = if self.degrees {
            &CSV_HEADER_DEG
        } else {
            &CSV_HEADER
        };
        names[1 + self.state]
    }

    /// The control's degrees per unit of the system's state, radians for an
    /// angle or a rate, at the gain `gain`.
    #[must_use]
    pub fn per_unit(&self, gain: f64) -> f64 {
        if self.degrees && ANGLE_STATES.contains(&self.state) {
            gain.to_degrees()
        } else {
            gain
        }
    }

    /// The time constants of the washout filter, endless for none, and of the
    /// servo, where there is one.
    fn lags(&self) -> Option<(f64, f64)> {
        Some((self.washout.unwrap_or(f64::INFINITY), self.servo?))
    }

    /// The system `open` with the loop closed at the gain `gain`.
    fn close(&self, open: &StateSpace, gain: f64) -> RowSystem {
        let (at, gain) = ((self.state, self.control), self.per_unit(gain));
        match (self.washout, self.lags()) {
            (_, Some(lags)) => LaggedLoop::new(open, at, gain, lags).into(),
            (Some(time), None) => WashedLoop::new(open, at, gain, time).into(),
            (None, None) => closed_loop(&open.a, &open.b, at, gain).into(),
        }
    }

    /// Whether the control moves the state in `system`, more than by rounding
    /// (as `volar bode --loop` looks at it over 0.01 to 100 rad/s).
    #[must_use]
    pub fn is_loop(&self, system: &StateSpace) -> bool {
        let over = log_frequencies(0.01, 100.0, 41);
        bode_summary(&system.a, &system.b, self.control, &over)[self.state]
            .peak_frequency
            .is_some()
    }
}

impl Swept {
    /// The parameter's name in the table.
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Speed(_) | Self::LevelSpeed(_) => "velocity",
            Self::Mass(_) => "mass",
            Self::Gain(_) => "gain",
        }
    }

    /// The swept values.
    #[must_use]
    pub fn values(&self) -> &[f64] {
        match self {
            Self::Speed(v) | Self::LevelSpeed(v) | Self::Mass(v) => v,
            Self::Gain(s) => &s.gains,
        }
    }

    /// The same sweep at the one value `x`.
    fn only(&self, x: f64) -> Self {
        match self {
            Self::Speed(_) => Self::Speed(vec![x]),
            Self::LevelSpeed(_) => Self::LevelSpeed(vec![x]),
            Self::Mass(_) => Self::Mass(vec![x]),
            Self::Gain(s) => Self::Gain(GainSweep {
                gains: vec![x],
                ..s.clone()
            }),
        }
    }
}

/// The inputs of each row of a locus of the case `cs` over `swept`: its own
/// with the row's speed (and density) or mass, and unchanged over a gain.
fn row_inputs(cs: &CaseSystem, swept: &Swept) -> Result<Vec<(f64, SysInputs)>, LocusError> {
    match swept {
        Swept::Speed(s) => Ok(sweep_inputs(&cs.inputs, ip::VEE, s)),
        Swept::LevelSpeed(s) => level_speed_inputs(&cs.inputs, s),
        Swept::Mass(s) => Ok(mass_inputs(&cs.inputs, s)),
        Swept::Gain(s) => Ok(s.gains.iter().map(|k| (*k, cs.inputs.clone())).collect()),
    }
}

/// The locus of the case `cs` of `l`, trimmed with `polars`, over the speeds
/// of `swept`, each row trimmed again with them at its own speed and density
/// (T1297, [`polar_row_systems`]), and those rows' cases.
///
/// # Errors
/// [`polar_row_systems`]' message, or as [`locus_rows`].
pub fn trimmed_locus_rows(
    l: &Loaded,
    cs: &CaseSystem,
    swept: &Swept,
    polars: (
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    ),
) -> Result<(Vec<LocusRow>, Vec<CaseSystem>), String> {
    let head = |e: LocusError| format!("run case {} of {}: {e}", cs.case, l.run_name);
    let rows = row_inputs(cs, swept).map_err(head)?;
    let trimmed = polar_row_systems(l, cs.case, &rows, polars)?;
    let inputs: Vec<(f64, SysInputs)> = trimmed
        .iter()
        .map(|(v, t)| (*v, t.inputs.clone()))
        .collect();
    let rows = inputs_locus(&inputs).map_err(head)?;
    Ok((rows, trimmed.into_iter().map(|(_, t)| *t).collect()))
}

/// The locus of run case `case` of `l` over the places `places` of the center of
/// gravity, each row trimmed again there, and those rows' cases (T3287,
/// [`cg_row_systems`] with the same arguments).
///
/// # Errors
/// [`cg_row_systems`]' message, or when the eigensolver fails at a place.
pub fn cg_locus_rows(
    l: &Loaded,
    case: usize,
    places: &[f64],
    system: (bool, bool, &LagModel),
    polars: Option<(
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    )>,
) -> Result<(Vec<LocusRow>, Vec<CaseSystem>), String> {
    let trimmed = cg_row_systems(l, case, places, system, polars)?;
    let systems: Vec<(f64, &StateSpace, &SysInputs)> = trimmed
        .iter()
        .map(|(x, cs)| (*x, &cs.system, &cs.inputs))
        .collect();
    let rows =
        systems_locus(&systems).map_err(|e| format!("run case {case} of {}: {e}", l.run_name))?;
    Ok((rows, trimmed.into_iter().map(|(_, cs)| *cs).collect()))
}

/// Where the modes of run case `case` of `l` turn unstable or stable along the
/// sweep of [`cg_locus_rows`] with the same arguments, whose rows' cases are
/// `trimmed` (T3304, [`locus_crossings`]): each step of the search is trimmed
/// again at its own place.
///
/// # Errors
/// As [`cg_locus_rows`], also of a place between two rows.
pub fn cg_crossings(
    l: &Loaded,
    case: usize,
    rows: (&[f64], &[CaseSystem]),
    system: (bool, bool, &LagModel),
    polars: Option<(
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    )>,
) -> Result<Vec<LocusCrossing>, String> {
    cg_search(l, case, rows, system, polars, |places, at| {
        locus_crossings(places, at)
    })
}

/// Where an oscillation parts or two real modes join along that sweep, as
/// [`cg_crossings`] with the same arguments (T3164, [`locus_meetings`]).
///
/// # Errors
/// As [`cg_crossings`].
pub fn cg_meetings(
    l: &Loaded,
    case: usize,
    rows: (&[f64], &[CaseSystem]),
    system: (bool, bool, &LagModel),
    polars: Option<(
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    )>,
) -> Result<Vec<LocusMeeting>, String> {
    cg_search(l, case, rows, system, polars, |places, at| {
        locus_meetings(places, at)
    })
}

/// Where the modes change their level for `levels` along that sweep, as
/// [`cg_crossings`] with the same arguments (T3338, [`level_changes`]).
///
/// # Errors
/// As [`cg_crossings`].
pub fn cg_level_changes(
    l: &Loaded,
    case: usize,
    rows: (&[f64], &[CaseSystem]),
    system: (bool, bool, &LagModel),
    polars: Option<(
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    )>,
    levels: Levels,
) -> Result<Vec<LevelChange>, String> {
    cg_search(l, case, rows, system, polars, |places, at| {
        level_changes(places, levels, at)
    })
}

/// What `search` finds between the rows of [`cg_locus_rows`], each of its
/// systems the case trimmed again at its own place.
fn cg_search<T>(
    l: &Loaded,
    case: usize,
    (places, trimmed): (&[f64], &[CaseSystem]),
    system: (bool, bool, &LagModel),
    polars: Option<(
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    )>,
    search: impl FnOnce(&[f64], &SystemAt) -> Result<T, LocusError>,
) -> Result<T, String> {
    let refusal = std::cell::RefCell::new(None);
    let at = |x: f64| {
        let of = |cs: &CaseSystem| (cs.system.a.into(), cs.inputs.clone());
        if let Some(k) = places.iter().position(|p| p.to_bits() == x.to_bits()) {
            return Ok(of(&trimmed[k]));
        }
        let found = cg_row_systems(l, case, &[x], system, polars);
        found.map(|rows| of(&rows[0].1)).map_err(|message| {
            *refusal.borrow_mut() = Some(message);
            LocusError::Refused(x, Vec::new())
        })
    };
    search(places, &at).map_err(|e| {
        let message = refusal.take();
        message.unwrap_or_else(|| format!("run case {case} of {}: {e}", l.run_name))
    })
}

/// What each row's own trim of [`trimmed_locus_rows`] or [`cg_locus_rows`] read
/// of the polars: `volar locus --json`'s `trims`, an object per row with
/// `clamped` and `re_range`, and `cdw` with wave drag.
#[must_use]
pub fn trims_json(trims: &[CaseSystem]) -> serde_json::Value {
    let of = |cs: &CaseSystem| {
        let mut row = serde_json::json!({});
        if let Some(c) = &cs.clamped {
            crate::strip_polars::add_state_json(&mut row, c, &cs.re_range);
        }
        if let Some(cdw) = cs.cdw {
            row["cdw"] = crate::modes_json::number(cdw);
        }
        row
    };
    trims.iter().map(of).collect()
}

/// The system whose loop `s` closes: the case's own, or Etkin's of it.
fn open_system(cs: &CaseSystem, s: &GainSweep, etkin: bool) -> Result<StateSpace, LocusError> {
    if etkin {
        appmat(&cs.inputs, cs.system.r).map_err(|m| LocusError::Refused(s.gains[0], m))
    } else {
        Ok(cs.system.clone())
    }
}

/// The locus of the case `cs` over a damper's gain: the eigenvalues of its own
/// system with the loop closed at each gain.
fn gain_rows(
    cs: &CaseSystem,
    s: &GainSweep,
    approximate: bool,
) -> Result<Vec<LocusRow>, LocusError> {
    let system = open_system(cs, s, approximate)?;
    let gains: Vec<f64> = s.gains.iter().map(|k| s.per_unit(*k)).collect();
    let at = (s.state, s.control);
    let mut rows = match (s.washout, s.lags()) {
        (_, Some(lags)) => lagged_gain_locus(&system, &cs.inputs, at, lags, &gains)?,
        (Some(time), None) => washed_gain_locus(&system, &cs.inputs, at, time, &gains)?,
        (None, None) => gain_locus(&system, &cs.inputs, at, &gains)?,
    };
    for (row, gain) in rows.iter_mut().zip(&s.gains) {
        row.value = *gain;
    }
    Ok(rows)
}

/// The lines under the table of the `rows` of the damper `s` that say which
/// columns hold the own mode of its washout filter (T3344) and of its servo
/// (T3362) at which gains: none where AVL's size limit drops it. Nothing for a damper without either.
#[must_use]
pub fn own_modes_text(s: &GainSweep, rows: &[LocusRow]) -> String {
    let filter = s.washout.map(|_| (ModeName::Filter, "washout filter"));
    let servo = s.servo.map(|_| (ModeName::Servo, "servo"));
    let line = |(name, words)| own_mode_text(name, words, rows);
    filter.into_iter().chain(servo).map(line).collect()
}

/// The line of [`own_modes_text`] of the mode `name`, that of `whose`.
fn own_mode_text(name: ModeName, whose: &str, rows: &[LocusRow]) -> String {
    let columns = |r: &LocusRow| {
        let its = r.names.iter().zip(1..);
        let its = its.filter(|(n, _)| **n == Some(name));
        let mut its = its.map(|(_, c)| format!("re{c} im{c}"));
        its.next().unwrap_or_else(|| "none".to_string())
    };
    // The spans of the same columns: the first and the last gain.
    let mut spans: Vec<(String, f64, f64)> = Vec::new();
    for r in rows {
        let now = columns(r);
        match spans.last_mut() {
            Some(last) if last.0 == now => last.2 = r.value,
            _ => spans.push((now, r.value, r.value)),
        }
    }
    let spans: Vec<String> = (spans.iter())
        .map(|(its, from, to)| format!("{its} {}", span_words(*from, *to)))
        .collect();
    format!("# the {whose}'s own mode: {}\n", spans.join(", "))
}

/// A span of a sweep's values in words.
fn span_words(from: f64, to: f64) -> String {
    if from == to {
        format!("at {from:.6e}")
    } else {
        format!("from {from:.6e} to {to:.6e}")
    }
}

/// The MIL-F-8785C level of each mode at each value of a locus (T3299), as
/// `volar modes --levels` judges it: `volar locus --json`'s `levels` (the
/// category and class) and `mode_levels` (an array per followed mode, null
/// where `names` is and for the own mode of a washout filter or a servo).
pub fn add_levels_json(v: &mut serde_json::Value, rows: &[LocusRow], levels: Levels) {
    let width = rows.first().map_or(0, |r| r.infos.len());
    let by_row = row_levels(rows, levels);
    v["levels"] = levels_json(levels);
    v["mode_levels"] = (0..width)
        .map(|c| (0..rows.len()).map(|k| by_row[k][c].clone()).collect())
        .collect::<Vec<serde_json::Value>>()
        .into();
}

/// The level of each mode in each row: an array per row, as `volar.locus` in
/// Python has it (T3334); null for the own mode of a washout filter or a
/// servo, which no requirement is about.
#[must_use]
pub fn row_levels(rows: &[LocusRow], levels: Levels) -> serde_json::Value {
    let level = |info: &Option<ModeInfo>| {
        let its = info.filter(|i| i.name.is_airplanes())?;
        Some(mode_level(&its, levels.0, levels.1))
    };
    let row = |r: &LocusRow| serde_json::json!(r.infos.iter().map(level).collect::<Vec<_>>());
    rows.iter().map(row).collect()
}

/// The lines under the table of [`LocusRow`]s that say each mode's level over
/// the swept `parameter` (T3299), in the order in which the modes first come:
/// the values from which and to which it keeps one, so that it changes
/// between the end of one and the start of the next. Of several modes of one
/// name at a value (an overdamped short period's two real roots), the worst
/// level counts.
#[must_use]
pub fn levels_text(parameter: &str, rows: &[LocusRow], levels: Levels) -> String {
    let class = serde_json::to_value(levels.1).expect("a class serializes");
    let mut out = format!(
        "# MIL-F-8785C levels over {parameter}, category {:?}, class {}\n",
        levels.0,
        class.as_str().unwrap_or("?")
    );
    let mut names: Vec<ModeName> = Vec::new();
    for name in rows.iter().flat_map(|r| r.names.iter().flatten()) {
        if name.is_airplanes() && !names.contains(name) {
            names.push(*name);
        }
    }
    for name in names {
        // The spans of one level: its first and last value.
        let mut spans: Vec<(Level, f64, f64)> = Vec::new();
        let mut before = None;
        for r in rows {
            let its = r.infos.iter().flatten().filter(|i| i.name == name);
            let now = its.map(|i| mode_level(i, levels.0, levels.1)).max();
            match (now, spans.last_mut()) {
                (Some(level), Some(last)) if before == now => {
                    debug_assert_eq!(last.0, level);
                    last.2 = r.value;
                }
                (Some(level), _) => spans.push((level, r.value, r.value)),
                (None, _) => {}
            }
            before = now;
        }
        let spans: Vec<String> = (spans.iter())
            .map(|(level, from, to)| {
                let level = level_words(*level);
                format!("{level} {}", span_words(*from, *to))
            })
            .collect();
        out.push_str(&format!("# the {}: {}\n", name.label(), spans.join(", ")));
    }
    out
}

/// A level in words: "level 2 (acceptable)", "worse than Level 3".
fn level_words(level: Level) -> String {
    let words = level_meaning(level);
    match level {
        Level::One => format!("level 1 ({words})"),
        Level::Two => format!("level 2 ({words})"),
        Level::Three => format!("level 3 ({words})"),
        Level::Worse => words.to_string(),
    }
}

/// The lines under [`levels_text`]'s that say where along the sweep of
/// `parameter` a mode changes its level (T3338).
#[must_use]
pub fn level_changes_text(parameter: &str, changes: &[LevelChange]) -> String {
    if changes.is_empty() {
        return "# no mode changes its level\n".into();
    }
    let line = |c: &LevelChange| {
        let [from, to] = [c.from, c.to].map(level_words);
        let (name, value) = (c.name.label(), c.value);
        format!("# the {name} goes from {from} to {to} at {parameter} {value:.6e}\n")
    };
    changes.iter().map(line).collect()
}

/// `volar locus --json`'s `level_changes`: an object per change with the
/// `value`, the mode's `name` and the levels it goes `from` and `to`.
#[must_use]
pub fn level_changes_json(changes: &[LevelChange]) -> serde_json::Value {
    let of = |c: &LevelChange| {
        serde_json::json!({
            "value": crate::modes_json::number(c.value),
            "name": c.name,
            "from": c.from,
            "to": c.to,
        })
    };
    changes.iter().map(of).collect()
}

/// How the rows of a sweep get their systems, and the rate terms' refusal
/// ([`locus_rows`]).
struct Builder<'a> {
    cs: &'a CaseSystem,
    approximate: bool,
    singular: std::cell::Cell<Option<volar_dyn::lagterms::SingularRateTerms>>,
}

impl<'a> Builder<'a> {
    fn new(cs: &'a CaseSystem, approximate: bool) -> Self {
        let singular = std::cell::Cell::new(None);
        Self {
            cs,
            approximate,
            singular,
        }
    }

    /// The system of the inputs `p`.
    fn build(&self, p: &SysInputs) -> Result<StateSpace, Vec<Missing>> {
        let system = if self.approximate {
            appmat(p, self.cs.system.r)
        } else {
            sysmat(p)
        }?;
        match &self.cs.rate_terms {
            Some(t) => with_rate_terms(&system, p, t).map_err(|e| {
                self.singular.set(Some(e));
                Vec::new()
            }),
            None => Ok(system),
        }
    }

    /// Why the case has no locus over `swept`, as one line.
    fn refusal(&self, run_name: &str, swept: &Swept, e: &LocusError) -> String {
        let head = format!("run case {} of {run_name}", self.cs.case);
        match (e, self.singular.get()) {
            (LocusError::Refused(value, _), Some(e)) => {
                format!("{head}: {} {value}: no rate terms: {e}", swept.label())
            }
            (e, _) => format!("{head}: {e}"),
        }
    }
}

/// Where the modes of the case `cs` turn unstable or stable along the sweep of
/// [`locus_rows`] with the same arguments (T3292, [`locus_crossings`]).
///
/// # Errors
/// As [`locus_rows`], also of a value between two rows.
pub fn sweep_crossings(
    cs: &CaseSystem,
    run_name: &str,
    swept: &Swept,
    approximate: bool,
) -> Result<Vec<LocusCrossing>, String> {
    sweep_search(cs, run_name, swept, approximate, |values, at| {
        locus_crossings(values, at)
    })
}

/// Where an oscillation parts or two real modes join along that sweep (T3164,
/// [`locus_meetings`]).
///
/// # Errors
/// As [`sweep_crossings`].
pub fn sweep_meetings(
    cs: &CaseSystem,
    run_name: &str,
    swept: &Swept,
    approximate: bool,
) -> Result<Vec<LocusMeeting>, String> {
    sweep_search(cs, run_name, swept, approximate, |values, at| {
        locus_meetings(values, at)
    })
}

/// Where the modes change their level for `levels` along that sweep (T3338,
/// [`level_changes`]).
///
/// # Errors
/// As [`sweep_crossings`].
pub fn sweep_level_changes(
    cs: &CaseSystem,
    run_name: &str,
    swept: &Swept,
    approximate: bool,
    levels: Levels,
) -> Result<Vec<LevelChange>, String> {
    sweep_search(cs, run_name, swept, approximate, |values, at| {
        level_changes(values, levels, at)
    })
}

/// What `search` finds between the rows of [`locus_rows`].
fn sweep_search<T>(
    cs: &CaseSystem,
    run_name: &str,
    swept: &Swept,
    approximate: bool,
    search: impl FnOnce(&[f64], &SystemAt) -> Result<T, LocusError>,
) -> Result<T, String> {
    let builder = Builder::new(cs, approximate);
    let open = match swept {
        Swept::Gain(s) => Some((s, open_system(cs, s, approximate))),
        _ => None,
    };
    let at = |x: f64| match &open {
        Some((s, system)) => {
            let system = system.as_ref().map_err(Clone::clone)?;
            Ok((s.close(system, x), cs.inputs.clone()))
        }
        None => {
            let (_, p) = row_inputs(cs, &swept.only(x))?.remove(0);
            let system = builder.build(&p).map_err(|m| LocusError::Refused(x, m))?;
            Ok((system.a.into(), p))
        }
    };
    search(swept.values(), &at).map_err(|e| builder.refusal(run_name, swept, &e))
}

/// `--crossings`' part of `volar locus --json`: an object per crossing, `value`,
/// `name`, `frequency` (rad/s, 0 for a real root) and what it `turns`.
#[must_use]
pub fn crossings_json(crossings: &[LocusCrossing]) -> serde_json::Value {
    let of = |c: &LocusCrossing| {
        serde_json::json!({
            "value": crate::modes_json::number(c.value),
            "name": c.name,
            "frequency": crate::modes_json::number(c.frequency),
            "turns": if c.destabilizing { "unstable" } else { "stable" },
        })
    };
    crossings.iter().map(of).collect()
}

/// `--crossings`' `meetings` of `volar locus --json` (T3164): an object per
/// place, `value`, the double root `re`, the `oscillation`'s name, the two
/// `reals`' and what it `does`.
#[must_use]
pub fn meetings_json(meetings: &[LocusMeeting]) -> serde_json::Value {
    let of = |m: &LocusMeeting| {
        serde_json::json!({
            "value": crate::modes_json::number(m.value),
            "re": crate::modes_json::number(m.re),
            "oscillation": m.oscillation,
            "reals": m.reals,
            "does": if m.parts { "parts" } else { "joins" },
        })
    };
    meetings.iter().map(of).collect()
}

/// The locus of the case `cs` (built by SYSMAT, with its rate terms if it has
/// any) of the run file `run_name` over `swept`. With `approximate` (T949)
/// each row's system is APPMAT's, Etkin's approximate expressions, with the
/// residuals SYSMAT gives at the case. The rate terms of each row (T1109) are
/// those of the case's trimmed state at the row's speed, density and mass.
///
/// # Errors
/// The first row that gets no eigenvalues, by its value and why.
pub fn locus_rows(
    cs: &CaseSystem,
    run_name: &str,
    swept: &Swept,
    approximate: bool,
) -> Result<Vec<LocusRow>, String> {
    if let Swept::Gain(s) = swept {
        return gain_rows(cs, s, approximate)
            .map_err(|e| format!("run case {} of {run_name}: {e}", cs.case));
    }
    let rows = row_inputs(cs, swept);
    let builder = Builder::new(cs, approximate);
    let rows = rows.and_then(|rows| inputs_locus_with(&rows, |p| builder.build(p)));
    rows.map_err(|e| builder.refusal(run_name, swept, &e))
}

/// The bytes of `volar locus --eig`'s file (T3141) for the `rows` over `label`
/// ([`Swept::label`]) of the configuration at `path` with the `title`: AVL's
/// eigenvalue file ([`volar_dyn::eigen::eig_file`]) with row `k` (from 1) as
/// run case `k`, each row's eigenvalues in the table's columns' order. The
/// second header line, blank in AVL's own files and skipped by its reader,
/// says what the run cases are, and names the `swept` section polars. A file
/// AVL would read as Latin-1 gives its title's own bytes.
#[must_use]
pub fn eig_file(
    path: &std::path::Path,
    title: &str,
    label: &str,
    rows: &[LocusRow],
    swept: Option<&std::path::Path>,
) -> Vec<u8> {
    let runs: Vec<(usize, Vec<volar_dyn::eigen::Eigenvalue>)> = rows
        .iter()
        .enumerate()
        .map(|(k, r)| (k + 1, r.eigenvalues.iter().flatten().copied().collect()))
        .collect();
    let values: Vec<String> = rows.iter().map(|r| r.value.to_string()).collect();
    let mut says = format!("{label} of the run cases: {}", values.join(" "));
    if let Some(p) = swept {
        says += "; ";
        says += crate::strip_polars::swept_header(p).trim_end();
    }
    let latin1 = crate::check::is_latin1(path);
    let text = volar_io::text::with_latin1_widths(latin1, || {
        volar_dyn::eigen::eig_file(title, &runs).replacen("\n# \n", &format!("\n# {says}\n"), 1)
    });
    crate::check::file_text(&text, latin1)
}
