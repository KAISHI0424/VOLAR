//! The rows of `volar locus` (T882, moved from the binary's locus.rs so that
//! the Python module gives the same, T3036): the eigenvalues of a run case's
//! system over a sweep of the flight speed, the mass or a damper's gain.

use volar_dyn::lagterms::with_rate_terms;
use volar_dyn::locus::{
    LocusError, LocusRow, gain_locus, inputs_locus, inputs_locus_with, level_speed_inputs,
    mass_inputs, sweep_inputs,
};
use volar_dyn::response::{
    ANGLE_STATES, CSV_HEADER, CSV_HEADER_DEG, bode_summary, log_frequencies,
};
use volar_dyn::sysmat::{StateSpace, SysInputs, appmat, ip, sysmat};

use crate::dynamics::{CaseSystem, Loaded, polar_row_systems};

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

/// What each row's own trim of [`trimmed_locus_rows`] read of the polars:
/// `volar locus --trim-each --json`'s `trims`, an object per row with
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

/// The locus of the case `cs` over a damper's gain: the eigenvalues of its own
/// system with the loop closed at each gain.
fn gain_rows(
    cs: &CaseSystem,
    s: &GainSweep,
    approximate: bool,
) -> Result<Vec<LocusRow>, LocusError> {
    let etkin;
    let system = if approximate {
        etkin = appmat(&cs.inputs, cs.system.r).map_err(|m| LocusError::Refused(s.gains[0], m))?;
        &etkin
    } else {
        &cs.system
    };
    // The control's degrees per degree of the state.
    let turned = s.degrees && ANGLE_STATES.contains(&s.state);
    let k = |gain: &f64| if turned { gain.to_degrees() } else { *gain };
    let gains: Vec<f64> = s.gains.iter().map(k).collect();
    let mut rows = gain_locus(system, &cs.inputs, (s.state, s.control), &gains)?;
    for (row, gain) in rows.iter_mut().zip(&s.gains) {
        row.value = *gain;
    }
    Ok(rows)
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
    let r = cs.system.r;
    if let Swept::Gain(s) = swept {
        return gain_rows(cs, s, approximate)
            .map_err(|e| format!("run case {} of {run_name}: {e}", cs.case));
    }
    let rows = row_inputs(cs, swept);
    let singular = std::cell::Cell::new(None);
    let rows = rows.and_then(|rows| {
        let build = |p: &SysInputs| {
            let system = if approximate { appmat(p, r) } else { sysmat(p) }?;
            match &cs.rate_terms {
                Some(t) => with_rate_terms(&system, p, t).map_err(|e| {
                    singular.set(Some(e));
                    Vec::new()
                }),
                None => Ok(system),
            }
        };
        inputs_locus_with(&rows, build)
    });
    rows.map_err(|e| {
        let head = format!("run case {} of {run_name}", cs.case);
        match (e, singular.get()) {
            (LocusError::Refused(value, _), Some(e)) => {
                format!("{head}: {} {value}: no rate terms: {e}", swept.label())
            }
            (e, _) => format!("{head}: {e}"),
        }
    })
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
