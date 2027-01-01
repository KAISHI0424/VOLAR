//! The strip polars behind `volar polars` (T1138; T2617 moved these parts
//! from the binary): a `--polars` side file read for a configuration, the
//! polar session and the state of a run case, and the CSV of an alpha
//! sweep about it, so the Python module's `strip_polars` gives the same
//! numbers.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use volar_aero::exec::{exec_with_polars, exec_with_setup};
use volar_aero::polar::{
    DragSource, PolarSession, PolarSolveError, SideFileError, SpanPolars, StripClamps, StripWeight,
    UnitScales, polar_drag, polar_moment, read_side_file, strip_weights,
};
use volar_aero::side_flaps::{SideFlap, read_side_file_with_flaps};
use volar_aero::{
    AxisOptions, DirectError, ForceOptions, OperatingPoint, Prepared, RunConstraints, Session,
    TRIM_ITERATIONS, TrimError, TrimOptions, Trimmed, case_constraints, operating_point,
};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::case::{Case, RunFile, companion_path};
use volar_io::run::tables::Parameter;

use crate::last_setup::LastSetup;
use crate::modes_json::number;

/// `--polars` (T1032): the section polars and the units of the run
/// case's velocity and density and of the geometry (T1125:
/// `volar_aero::polar::unit_scales` of the `.mass` file, SI without one)
/// for the strips' Reynolds numbers.
#[derive(Debug, Clone)]
pub struct Polars {
    /// The tables and which section reads which.
    pub span: volar_aero::polar::SpanPolars,
    /// The units of the run case's velocity and density and of the
    /// geometry.
    pub scales: UnitScales,
    /// The side file's `swept` line (T1456): simple sweep theory on, set
    /// on `span` by [`Polars::with_mesh`] once the mesh is built.
    pub swept: bool,
    /// The side file's flap tables (T1594), for the stall model; empty from
    /// [`read_polars`], which refuses them.
    pub flaps: Vec<SideFlap>,
    /// The polar files whose lift or drag can't be a section's (T3932), which
    /// the commands name as `volar check` does.
    pub doubts: Vec<volar_aero::polar_doubt::SidePolarDoubt>,
}

impl Polars {
    /// These polars on `mesh`: swept (`SpanPolars::swept`) when the side
    /// file has the `swept` line (T1456, Kaishi's choice of 2026-12-20:
    /// every `--polars` read honours it), unchanged otherwise.
    pub fn with_mesh(mut self, mesh: &Mesh) -> Self {
        if self.swept && self.span.sweep_cos.is_none() {
            self.span = self.span.swept(mesh);
        }
        self
    }

    /// The warnings about these polars, read for `file` from `side`, in the
    /// words of `volar check --polars`: T1509: those that would roll and yaw a
    /// symmetric airplane (`volar_aero::polar::symmetry_plane_warnings`), one
    /// per table and surface; T3932: the files that can't be a section's, at
    /// the side file's lines.
    #[must_use]
    pub fn warnings(&self, side: &Path, file: &AvlFile) -> Vec<String> {
        let side = side.display().to_string();
        volar_aero::polar_doubt::polar_warnings(&side, &self.span, &self.doubts, file)
    }

    /// These polars, read for `file`, on another `mesh` of the same surfaces
    /// (T3212): what is per strip, the sweep and Lock's wave drag, anew.
    ///
    /// # Errors
    /// [`volar_aero::polar::WaveDrag::new`]'s, of the airfoils in `dir`.
    pub fn on_mesh(&self, file: &AvlFile, mesh: &Mesh, dir: &Path) -> Result<Self, String> {
        let mut on = self.clone();
        on.span.sweep_cos = None;
        if let Some(w) = &self.span.wave_drag {
            on.span.wave_drag = Some(volar_aero::polar::WaveDrag::new(file, mesh, dir, w.kappa)?);
        }
        Ok(on.with_mesh(mesh))
    }

    /// These polars for other meshes of the model at run case `case` of `run`
    /// (from 1), whose velocity and density give the strips' Reynolds numbers:
    /// what [`volar_aero::convergence::check_solved_with_polars`] takes
    /// (T3616).
    ///
    /// # Errors
    /// As [`case_reynolds`].
    pub fn base(&self, run: &RunFile, case: usize) -> Result<volar_aero::sweep::PolarBase, String> {
        Ok(volar_aero::sweep::PolarBase {
            // What belongs to one mesh's strips is made anew on another.
            span: SpanPolars {
                sweep_cos: None,
                wave_drag: None,
                ..self.span.clone()
            },
            swept: self.swept,
            flaps: self.flaps.clone(),
            carried: None,
            wave_drag: self.span.wave_drag.as_ref().map(|w| w.kappa),
            parval: case_parval(run, case)?,
            scales: self.scales,
        })
    }
}

/// Reads `--polars FILE` (T1032) for the configuration `file` at
/// `avl_path`: the side file (its CSVs relative to it) and the `.mass`
/// file's units (a unit name VOLAR doesn't know is refused). `Err` holds
/// the message.
pub fn read_polars(side: &Path, file: &AvlFile, avl_path: &Path) -> Result<Polars, String> {
    read_with(side, file, avl_path, |text, dir| {
        read_side_file(text, file, dir).map(|span| (span, Vec::new()))
    })
}

/// [`read_polars`] of a side file that may hold flap tables too (T2727).
///
/// # Errors
/// As [`read_polars`].
pub fn read_polars_with_flaps(
    side: &Path,
    file: &AvlFile,
    avl_path: &Path,
) -> Result<Polars, String> {
    read_with(side, file, avl_path, |text, dir| {
        read_side_file_with_flaps(text, file, dir)
    })
}

/// [`Polars::warnings`] of the side file `side` for the configuration at
/// `avl_path` (T3933), for what answers without its polars; none for files
/// that can't be read.
#[must_use]
pub fn side_file_warnings(avl_path: &Path, side: &Path) -> Vec<String> {
    volar_aero::polar_doubt::side_file_warnings(avl_path, side, &side.display().to_string())
}

/// [`side_file_warnings`] of the section polars of the sweep file at `path`
/// with the model `model` (T3934); none without polars.
#[must_use]
pub fn sweep_file_warnings(
    path: &Path,
    sweep: &volar_io::sweep::SweepFile,
    model: &Path,
) -> Vec<String> {
    let side = sweep.polars.as_ref().map(|p| path.with_file_name(&p.file));
    side.map(|side| side_file_warnings(model, &side))
        .unwrap_or_default()
}

/// [`read_polars`] with `read` for the side file's text and folder.
fn read_with(
    side: &Path,
    file: &AvlFile,
    avl_path: &Path,
    read: impl Fn(&str, &Path) -> Result<(SpanPolars, Vec<SideFlap>), SideFileError>,
) -> Result<Polars, String> {
    let shown = side.display();
    let text =
        volar_io::text::read_polar_text(side).map_err(|e| format!("can't read {shown}: {e}"))?;
    let dir = side.parent().unwrap_or(Path::new(""));
    let (span, flaps) = read(&text, dir).map_err(|e| format!("{shown}: {e}"))?;
    let doubts = volar_aero::polar_doubt::side_polar_doubts(&text, file, dir);
    // T1456: the `swept` line switches on simple sweep theory
    // (`Polars::with_mesh` applies it).
    let swept = volar_aero::polar::side_file_swept(&text);
    let mass_path = crate::mass_file::path_for(avl_path);
    let mass = volar_io::mass::read_mass_file(&mass_path).ok();
    let scales = volar_aero::polar::unit_scales(mass.as_ref())
        .map_err(|e| format!("{}: {e}", mass_path.display()))?;
    Ok(Polars {
        span,
        scales,
        swept,
        flaps,
        doubts,
    })
}

/// Each strip's Reynolds number at run case `case`'s (from 1) velocity,
/// the viscosity at its density's ISA altitude, the velocity, density and
/// chords turned into SI with `scales` first (T1032, T1125;
/// `volar_aero::polar::strip_conditions_in_units`). T2630 moved it from
/// the binary.
///
/// # Errors
/// What the section polars need that the run case doesn't give, to follow
/// `run case N of FILE: --polars needs `.
///
/// # Panics
/// When the file read holds fewer than `case` run cases.
pub fn case_reynolds(
    mesh: &Mesh,
    run: &RunFile,
    case: usize,
    scales: UnitScales,
) -> Result<Vec<f64>, String> {
    volar_aero::polar::strip_conditions_in_units(mesh, &case_parval(run, case)?, scales)
        .map(|c| c.reynolds)
        .map_err(|e| format!("an ISA density: {e}"))
}

/// Run case `case`'s `PARVAL`, which must have a positive velocity.
fn case_parval(run: &RunFile, case: usize) -> Result<[f64; volar_dyn::sysmat::ip::TOT], String> {
    // Without a run file, RUNINI's velocity 0.
    let parval = match run {
        RunFile::Read { tables, .. } => Some(tables.parval[case - 1]),
        _ => None,
    };
    let velocity = parval.map_or(0.0, |p| p[Parameter::Velocity as usize]);
    match parval {
        Some(p) if velocity.is_finite() && velocity > 0.0 => Ok(p),
        _ => Err(format!(
            "a positive velocity for the strips' Reynolds numbers (it is {velocity})"
        )),
    }
}

/// T1485: the smallest and largest of `reynolds` (each strip's) over the
/// strips one of whose two sections has a polar in `span` (`weights`
/// name them); `None` when none has one.
pub fn covered_re_range(
    span: &SpanPolars,
    weights: &[StripWeight],
    reynolds: &[f64],
) -> Option<(f64, f64)> {
    weights
        .iter()
        .zip(reynolds)
        .filter(|(w, _)| {
            let secs = &span.sections[w.surface];
            secs[w.section].is_some() || secs[w.section + 1].is_some()
        })
        .map(|(_, &re)| re)
        .fold(None, |r: Option<(f64, f64)>, x| {
            Some(r.map_or((x, x), |(lo, hi)| (lo.min(x), hi.max(x))))
        })
}

/// Whose tables a strip reads (T1574): its surface's name in the `.avl`
/// file and the sections (from 1) beside it that have one, the ones to
/// extend when its lookup clamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripTables {
    /// The strip, from 1.
    pub strip: usize,
    /// Its surface's name.
    pub surface: String,
    /// The one or two sections with a table, from 1.
    pub sections: Vec<usize>,
}

impl StripTables {
    /// Strip `strip`'s (from 1), `None` when there is no such strip.
    pub fn of(
        file: &AvlFile,
        span: &SpanPolars,
        weights: &[StripWeight],
        strip: usize,
    ) -> Option<Self> {
        let w = weights.get(strip.checked_sub(1)?)?;
        let sections = [w.section, w.section + 1]
            .into_iter()
            .filter(|&i| span.sections[w.surface][i].is_some())
            .map(|i| i + 1)
            .collect();
        Some(Self {
            strip,
            surface: file.surfaces[w.surface].name.clone(),
            sections,
        })
    }

    /// The first strip at each end of [`covered_re_range`]; `None` when no
    /// strip has a polar (T2656).
    pub fn at_range_ends(
        file: &AvlFile,
        span: &SpanPolars,
        weights: &[StripWeight],
        reynolds: &[f64],
    ) -> Option<[Self; 2]> {
        let (lo, hi) = covered_re_range(span, weights, reynolds)?;
        let end = |re: f64| {
            (1..=weights.len())
                .filter(|&j| reynolds[j - 1] == re)
                .filter_map(|j| Self::of(file, span, weights, j))
                .find(|t| !t.sections.is_empty())
        };
        Some([end(lo)?, end(hi)?])
    }

    /// `re_range_at` (T1574, T2659): `low` and `high`, each its `strip`,
    /// `surface` and `sections`, or null without them.
    pub fn ends_json(ends: Option<[Self; 2]>) -> Value {
        let end = |t: Self| json!({"strip": t.strip, "surface": t.surface, "sections": t.sections});
        ends.map_or(Value::Null, |[l, h]| json!({"low": end(l), "high": end(h)}))
    }

    /// The end of a `re_range` note naming both ends:
    /// ` (lowest: ...; highest: ...)`, or nothing without them.
    pub fn ends_text(ends: Option<[Self; 2]>) -> String {
        ends.map(|[l, h]| format!(" (lowest: {l}; highest: {h})"))
            .unwrap_or_default()
    }
}

impl std::fmt::Display for StripTables {
    /// `strip 30, V-stab section 2`, or `sections 1 and 2`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "strip {}, {} section", self.strip, self.surface)?;
        match self.sections[..] {
            [a, b] => write!(f, "s {a} and {b}"),
            [a] => write!(f, " {a}"),
            _ => write!(f, "s without a table"),
        }
    }
}

/// Why [`exec_with_side_polars`] gives no trim.
#[derive(Debug, Clone, PartialEq)]
pub enum PolarTrimError {
    /// The strips' spacing (a lattice built from the same file stops on it
    /// first).
    Spacing(String),
    /// EXEC's own stop.
    Trim(TrimError),
}

/// EXEC with a side file's section polars (T1101; T2630 moved it from the
/// binary): `volar_aero::exec::exec_with_polars` of the constraints `run`
/// from `start`, with the drag and moment of the polars at each strip's
/// Reynolds number and `start`'s Mach number.
///
/// # Errors
/// [`PolarTrimError`].
///
/// # Panics
/// When `prep` is for another Mach number or reference point.
#[allow(clippy::too_many_arguments)]
pub fn exec_with_side_polars(
    prep: &Prepared,
    file: &AvlFile,
    mesh: &Mesh,
    run: &RunConstraints,
    start: &OperatingPoint,
    deldes: &[f64],
    niter: usize,
    (span, reynolds): (&SpanPolars, &[f64]),
) -> Result<Trimmed, PolarTrimError> {
    let weights = strip_weights(file)
        .map_err(|e| PolarTrimError::Spacing(format!("spanwise spacing: {e}")))?;
    let drag = polar_drag(span, &weights, reynolds, start.mach);
    let moment = polar_moment(span, &weights, reynolds, start.mach);
    exec_with_polars(
        prep,
        file,
        mesh,
        &run.icon,
        &run.conval,
        start,
        deldes,
        niter,
        AxisOptions::default(),
        TrimOptions::default(),
        &drag,
        &moment,
    )
    .map_err(PolarTrimError::Trim)
}

/// `volar loads --polars` (T1112): `Prepared::loads` with each strip's
/// viscous load from the section polars' drag instead of its `CDCL`
/// (`volar_aero::sfforc::strip_viscous_with` with `polar_drag`, every
/// strip asked, as `solve_with_span_polars` adds the drag), in the same
/// order: the element loads, the strips' viscous loads (as
/// `volar_aero::loads::viscous_loads` places them), the body loads. The
/// section moments are couples, not forces: with `couples` (T1118) each
/// strip with a section moment adds a `couple` load at the end. T2641
/// moved it from the binary.
///
/// # Errors
/// The strips' spacing, or a state the solve refuses.
#[allow(clippy::too_many_arguments)]
pub fn polar_loads(
    prep: &Prepared,
    file: &AvlFile,
    mesh: &Mesh,
    point: &OperatingPoint,
    deldes: &[f64],
    span: &SpanPolars,
    reynolds: &[f64],
    couples: bool,
) -> Result<Vec<volar_aero::loads::Load>, PolarSolveError> {
    let weights = strip_weights(file).map_err(PolarSolveError::Spacing)?;
    let drag = polar_drag(span, &weights, reynolds, point.mach);
    // T1300: the library's loops (T1118's couples after every other load).
    if couples {
        let moment = polar_moment(span, &weights, reynolds, point.mach);
        prep.loads_with_polar_moments(mesh, point, deldes, &drag, &moment)
    } else {
        prep.loads_with_polars(mesh, point, deldes, &drag)
    }
    .map_err(PolarSolveError::Solve)
}

/// The Reynolds numbers of the strips that have a section polar, as every
/// `--polars` JSON output and Python dict gives them (T2663).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReRange {
    /// `re_range`: the smallest and largest ([`covered_re_range`]).
    pub range: Option<(f64, f64)>,
    /// `re_range_at`: the first strip at each end
    /// ([`StripTables::at_range_ends`]).
    pub ends: Option<[StripTables; 2]>,
}

impl ReRange {
    /// The range of `reynolds`, each strip's (`weights`).
    pub fn new(
        file: &AvlFile,
        span: &SpanPolars,
        weights: &[StripWeight],
        reynolds: &[f64],
    ) -> Self {
        Self {
            range: covered_re_range(span, weights, reynolds),
            ends: StripTables::at_range_ends(file, span, weights, reynolds),
        }
    }

    /// Sets `v`'s `re_range` (`[lo, hi]`) and `re_range_at`, null when no
    /// strip has a polar.
    pub fn add_json(&self, v: &mut Value) {
        v["re_range"] = self
            .range
            .map_or(Value::Null, |(lo, hi)| json!([number(lo), number(hi)]));
        v["re_range_at"] = StripTables::ends_json(self.ends.clone());
    }
}

/// `--polars --json` (T2663): `v`'s `polars`, the side file `side` as
/// given, and `swept` (T1459), whether it has the `swept` line (simple
/// sweep theory on; false when it can't be read).
pub fn add_side_json(v: &mut Value, side: &Path) {
    v["polars"] = Value::String(side.display().to_string());
    v["swept"] = Value::Bool(side_swept(side));
}

/// Whether the side file at `side` has the `swept` line; false when it
/// can't be read.
#[must_use]
pub fn side_swept(side: &Path) -> bool {
    volar_io::text::read_polar_text(side)
        .is_ok_and(|text| volar_aero::polar::side_file_swept(&text))
}

/// T1461: the line before a text listing solved with swept polars read
/// from `side`.
#[must_use]
pub fn swept_header(side: &Path) -> String {
    format!("Section polars: {} (simple sweep theory)\n", side.display())
}

/// `--polars --json` (T2663): what the polars add to a solved state's
/// object `v`: `clamped` ([`clamped_json`]) and `re`'s two keys.
pub fn add_state_json(v: &mut Value, clamps: &StripClamps, re: &ReRange) {
    v["clamped"] = clamped_json(clamps);
    re.add_json(v);
}

/// `volar solve --polars --json` (T3001): `drag_source` in each strip of
/// `case`, an object of [`crate::solve_json::solve_json`] for `file`: where
/// its profile drag comes from with the section polars `span`
/// ([`StripWeight::drag_source`]), `"polar"`, `"cdcl"` or null.
///
/// # Errors
/// AVL's stop on the spanwise spacing, as building the mesh gives it.
pub fn add_drag_sources_json(
    case: &mut Value,
    file: &AvlFile,
    span: &SpanPolars,
) -> Result<(), PolarSolveError> {
    let weights = strip_weights(file).map_err(PolarSolveError::Spacing)?;
    crate::solve_json::for_each_strip(case, &weights, |strip, w| {
        strip["drag_source"] = match w.drag_source(span) {
            DragSource::Polar => "polar".into(),
            DragSource::Cdcl => "cdcl".into(),
            DragSource::None => Value::Null,
        };
    });
    Ok(())
}

/// `--polars --json` (T1171, T1172): one object per clamped strip (from
/// 1) with what was outside its table.
pub fn clamped_json(clamps: &StripClamps) -> Value {
    clamps
        .iter()
        .map(|&(j, c)| {
            json!({
                "strip": j + 1,
                "cl": c.cl,
                "reynolds": c.reynolds,
                "mach": c.mach,
            })
        })
        .collect()
}

/// The polar session of run case `k` (from 1) of `case`: with the side
/// file `explicit` (`--polars FILE`), or NAME.polars beside the .avl file.
///
/// # Errors
/// The message: the side file, no run file or none beside the .avl file,
/// the run case or its density.
pub fn session(
    case: &Case,
    mesh: &Mesh,
    k: usize,
    run_name: &str,
    explicit: Option<&Polars>,
) -> Result<PolarSession, String> {
    let path = case.avl_path.display();
    let Some(p) = explicit else {
        return match PolarSession::for_case(case, mesh, k - 1) {
            Ok(Some(s)) => Ok(s),
            Ok(None) => Err(no_side_file(&case.avl_path)),
            Err(e) => Err(format!("run case {k} of {path}: {e}")),
        };
    };
    // The given side file with the run case's strip conditions, as
    // `PolarSession::for_case` builds them for NAME.polars.
    let RunFile::Read { tables, .. } = &case.run else {
        return Err(crate::modes_json::no_run_cases(run_name));
    };
    let conditions =
        volar_aero::polar::strip_conditions_in_units(mesh, &tables.parval[k - 1], p.scales)
            .map_err(|e| format!("run case {k} of {run_name}: {e}"))?;
    let session = PolarSession::new(p.span.clone(), &case.avl, mesh, conditions)
        .map_err(|e| format!("run case {k} of {path}: {e}"))?;
    // T1457: the given file's `swept` line, as for NAME.polars.
    Ok(if p.swept {
        session.swept(mesh)
    } else {
        session
    })
}

/// The page on polar files and side files, for the messages that a first model
/// meets (T3550).
pub const POLARS_PAGE: &str = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/polars.md";

/// What `volar polars` and `volar stall` say of a configuration without a side
/// file, with the page that tells how to write one.
pub fn no_side_file(avl: &Path) -> String {
    format!(
        "{} has no side file {} beside it; how to write one: {POLARS_PAGE}",
        avl.display(),
        companion_path(avl, "polars").display()
    )
}

/// Run case `k`'s (from 1) state: as given, or trimmed from a fresh
/// session (without the polars), with how long the trim took.
///
/// # Errors
/// The message of a case that is not there or can't be trimmed.
pub fn base_state(
    case: &Case,
    mesh: &Mesh,
    k: usize,
    run_name: &str,
    deldes: &[f64],
) -> Result<(OperatingPoint, Option<Duration>), String> {
    let last = LastSetup::default();
    trimmed_state(case, mesh, k, run_name, deldes, None, &last).map(|(p, t)| (p, t.map(|t| t.0)))
}

/// [`base_state`], and with `polars` (T2629, `volar polars
/// --trim-with-polars`) a case that needs trim is trimmed with that
/// session's section polars, as `volar trim --polars` trims it
/// ([`exec_with_side_polars`]). The trim takes its setup from `last` and
/// leaves it there (T3624), and beside its time says whether it was there.
///
/// # Errors
/// As [`base_state`].
pub fn trimmed_state(
    case: &Case,
    mesh: &Mesh,
    k: usize,
    run_name: &str,
    deldes: &[f64],
    polars: Option<&PolarSession>,
    last: &LastSetup,
) -> Result<(OperatingPoint, Option<(Duration, bool)>), String> {
    let (file, run) = (&case.avl, &case.run);
    let axes = AxisOptions::default();
    match operating_point(run, &file.header, mesh.n_controls, k - 1, axes) {
        Ok(p) => Ok((p, None)),
        Err(DirectError::Trimmed { .. } | DirectError::Unset { .. }) => {
            let c = case_constraints(run, &file.header, mesh.n_controls, k - 1)
                .map_err(|e| format!("{run_name}: {e}"))?;
            if let Some(why) = crate::modes_json::held_twice(file, &c.icon) {
                return Err(format!("run case {k} of {run_name}: {why}"));
            }
            let start = Instant::now();
            let from = Session::new().start(&c, mesh.n_controls);
            let of = (file, mesh, ForceOptions::default());
            let setup = last.at(of, from.mach, c.xyz_ref);
            let shared = matches!(setup, Ok((_, true)));
            let trimmed = match polars {
                None => setup
                    .map_err(TrimError::Solve)
                    .and_then(|(prep, _)| {
                        let (icon, conval) = (&c.icon, &c.conval);
                        exec_with_setup(
                            &prep,
                            file,
                            mesh,
                            icon,
                            conval,
                            &from,
                            deldes,
                            TRIM_ITERATIONS,
                            axes,
                        )
                    })
                    .map_err(|e| e.to_string()),
                Some(s) => {
                    let (prep, _) = setup.map_err(|e| format!("can't solve run case {k}: {e}"))?;
                    // A swept session holds its strips' cosines itself.
                    let mut span = s.polars.clone();
                    span.sweep_cos.clone_from(&s.sweep_cos);
                    let with = (&span, &s.conditions.reynolds[..]);
                    exec_with_side_polars(
                        &prep,
                        file,
                        mesh,
                        &c,
                        &from,
                        deldes,
                        TRIM_ITERATIONS,
                        with,
                    )
                    .map_err(|e| match e {
                        PolarTrimError::Spacing(m) => m,
                        PolarTrimError::Trim(e) => e.to_string(),
                    })
                }
            };
            let took = start.elapsed();
            let trimmed = trimmed.map_err(|e| {
                let why = crate::modes_json::trim_reason(file, &c.icon);
                format!("run case {k} of {run_name}: {}{why}", e.trim_end())
            })?;
            Ok((trimmed.point, Some((took, shared))))
        }
        Err(e) => Err(format!("{run_name}: {e}")),
    }
}

/// The state a stall curve is about (T3006): [`base_state`], or with `with`,
/// a side file and its session, [`trimmed_state`] with those polars; a trim's
/// setup is left in `last`.
///
/// # Errors
/// As [`base_state`]; with `with`, a side file that has flap tables, which
/// the trim can't read.
pub fn stall_state(
    case: &Case,
    mesh: &Mesh,
    k: usize,
    run_name: &str,
    deldes: &[f64],
    with: Option<(&Polars, &PolarSession)>,
    last: &LastSetup,
) -> Result<OperatingPoint, String> {
    if with.is_some_and(|(p, _)| !p.flaps.is_empty()) {
        return Err("a trim with the polars can't read the side file's flap tables".to_string());
    }
    let session = with.map(|(_, s)| s);
    trimmed_state(case, mesh, k, run_name, deldes, session, last).map(|(point, _)| point)
}

/// What a clamp note names, and whether a strip's lookup clamped it.
type ClampKind = (&'static str, fn(&volar_aero::polar::Clamped) -> bool);

/// `--polars` (T1100): the strips (numbered from 1, runs as `a-b`) whose
/// polar lookups went past a table's edge, by what was outside: the lift
/// coefficient, the Reynolds number, the Mach number.
pub fn clamp_note(clamps: &StripClamps) -> String {
    let kinds: [ClampKind; 3] = [
        ("lift coefficient", |c| c.cl),
        ("Reynolds number", |c| c.reynolds),
        ("Mach number", |c| c.mach),
    ];
    let mut parts = Vec::new();
    for (name, on) in kinds {
        let strips: Vec<usize> = clamps
            .iter()
            .filter(|(_, c)| on(c))
            .map(|(j, _)| j + 1)
            .collect();
        if strips.is_empty() {
            continue;
        }
        parts.push(format!("{name} on {}", strip_runs(&strips)));
    }
    format!(
        "section polars read past their tables' edges ({})",
        parts.join("; ")
    )
}

/// `--whole-angles` with `--polars` (T3625): [`clamp_note`] of the lookups of
/// the `turned` solve that left a table where the `plain` one's did not, or
/// `None` when it reads past no other edge.
pub fn turned_clamp_note(plain: &StripClamps, turned: &StripClamps) -> Option<String> {
    let new: StripClamps = turned
        .iter()
        .map(|&(j, c)| {
            let was = plain.iter().find(|(k, _)| *k == j).map(|(_, c)| *c);
            let was = was.unwrap_or_default();
            let c = volar_aero::polar::Clamped {
                cl: c.cl && !was.cl,
                reynolds: c.reynolds && !was.reynolds,
                mach: c.mach && !was.mach,
            };
            (j, c)
        })
        .filter(|(_, c)| c.cl || c.reynolds || c.mach)
        .collect();
    (!new.is_empty()).then(|| {
        format!(
            "{} only with the controls turned by their whole angles",
            clamp_note(&new)
        )
    })
}

/// `strip 3` or `strips 1-4, 9`: strip numbers (from 1, increasing) with
/// their runs joined as `a-b`.
pub fn strip_runs(strips: &[usize]) -> String {
    let mut runs: Vec<String> = Vec::new();
    let mut k = 0;
    while k < strips.len() {
        let mut e = k;
        while e + 1 < strips.len() && strips[e + 1] == strips[e] + 1 {
            e += 1;
        }
        runs.push(if e == k {
            strips[k].to_string()
        } else {
            format!("{}-{}", strips[k], strips[e])
        });
        k = e + 1;
    }
    let s = if strips.len() == 1 { "" } else { "s" };
    format!("strip{s} {}", runs.join(", "))
}

/// What each of the `solutions` that `prep` has at `points` with the `session`
/// read from its polars, without another solve (T3622): the strips past a
/// table's edge (T1169), as `volar solve --polars` notes them, and the wave
/// drag's share of CD (T1428).
///
/// # Panics
/// If the session is another mesh's.
pub fn readings(
    session: &PolarSession,
    prep: &Prepared,
    (file, mesh): (&AvlFile, &Mesh),
    points: &[OperatingPoint],
    solutions: &[volar_aero::Solution],
) -> Vec<volar_aero::polar::PolarReading> {
    let read = |(p, s)| session.reading(prep.force_options(), file, mesh, p, s);
    (points.iter().zip(solutions).map(read))
        .collect::<Result<_, _>>()
        .expect("one Reynolds and Mach number per strip")
}

/// `volar polars`' warning lines (after `volar polars: warning: `) for the
/// `clamps` of run case `k` at each of the `alphas` (degrees).
pub fn clamp_warnings(
    path: &Path,
    k: usize,
    alphas: &[f64],
    clamps: &[StripClamps],
) -> Vec<String> {
    alphas
        .iter()
        .zip(clamps)
        .filter(|(_, c)| !c.is_empty())
        .map(|(a, c)| {
            format!(
                "run case {k} of {} at alpha {a}: {}",
                path.display(),
                clamp_note(c)
            )
        })
        .collect()
}

/// Why [`file_case_csv`] gives no table: the message `volar polars`
/// prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A file that is missing or can't be read.
    File(String),
    /// Anything else: a file's contents, the run case, a trim, a state.
    Case(String),
}

/// `--critical-mach` (T1348): `csv` with a last column `mcr`, each row's
/// Korn critical Mach number (`volar_aero::compress::critical_mach` of the
/// row's cl, the strip's thickness ratio and quarter-chord sweep,
/// conventional kappa, or `--wave-drag`'s, T1362). With `--wave-drag` (T1360) also a column `cdw`,
/// each row's Lock wave drag (`WaveDrag::at` of the row's cl and Mach
/// number, with the given kappa), the part of `cd` the rule added.
///
/// # Errors
/// The first section whose shape can't be built, as a message.
///
/// # Panics
/// When `csv` is not `volar polars`' table for `mesh`.
pub fn with_critical_mach(
    csv: &str,
    file: &AvlFile,
    mesh: &Mesh,
    path: &Path,
    kappa: f64,
    wave: Option<&volar_aero::polar::WaveDrag>,
) -> Result<String, String> {
    use volar_aero::compress::{critical_mach, quarter_chord_sweep, strip_thickness_ratios};
    let dir = path.parent().unwrap_or(Path::new(""));
    let t = strip_thickness_ratios(file, dir).map_err(|e| format!("{}: {e}", path.display()))?;
    use volar_io::text::csv_number;
    let mut lines = csv.lines();
    let cdw = if wave.is_some() { ",cdw" } else { "" };
    let mut out = format!("{},mcr{cdw}\n", lines.next().unwrap_or_default());
    for row in lines {
        let f: Vec<&str> = row.split(',').collect();
        let j = f[0].parse::<usize>().expect("the CSV's strip") - 1;
        let cl = f[4].parse::<f64>().expect("the CSV's cl");
        let mcr = critical_mach(
            cl,
            t[j],
            quarter_chord_sweep(&mesh.strips[j]),
            // T1362, T1378: the wave drag's kappa, else --kappa's.
            kappa,
        );
        let mcr = csv_number(mcr);
        match wave {
            None => out.push_str(&format!("{row},{mcr}\n")),
            Some(w) => {
                let mach = f[2].parse::<f64>().expect("the CSV's Mach number");
                let cdw = csv_number(w.at(j, cl, mach).0);
                out.push_str(&format!("{row},{mcr},{cdw}\n"));
            }
        }
    }
    Ok(out)
}

/// `volar polars FILE --alpha ... --case K [--polars SIDE]`'s CSV
/// (`volar_aero::polar::STRIP_POLARS_HEADER`'s columns) for the
/// configuration at `path`, its run case `k` (from 1) and the `alphas`
/// (degrees), and the warnings it prints for strips read past a table's
/// edge ([`clamp_warnings`]). `karman_tsien` is `--karman-tsien` (T2705),
/// `critical_mach` the factor of `--critical-mach --kappa` (T2706) and
/// `wave_drag` that of `--wave-drag` (T2707), which the critical Mach numbers
/// then use too; `designs` are the design variables `--design` sets (T2984);
/// `trim_with_polars` is `--trim-with-polars` (T2629).
///
/// # Errors
/// [`Refused`], with the message `volar polars` prints.
///
/// # Example
/// ```
/// use volar_cli::strip_polars::{Refused, file_case_csv};
/// let root = volar_testdata::workspace_root();
/// let plane = root.join("reference/avl-3.52/runs/plane.avl");
/// let e = file_case_csv(&plane, &[0.0], 1, None, (false, None, None), &[], false).unwrap_err();
/// assert!(matches!(e, Refused::File(m) if m.contains(" has no side file ")));
/// ```
pub fn file_case_csv(
    path: &Path,
    alphas: &[f64],
    k: usize,
    side: Option<&Path>,
    (karman_tsien, critical_mach, wave_drag): (bool, Option<f64>, Option<f64>),
    designs: &[(String, f64)],
    trim_with_polars: bool,
) -> Result<(String, Vec<String>), Refused> {
    if side.is_none() && !companion_path(path, "polars").is_file() {
        return Err(Refused::File(no_side_file(path)));
    }
    let cant_read = |p: &Path| {
        std::fs::File::open(p)
            .err()
            .map(|e| Refused::File(format!("can't read {}: {e}", p.display())))
    };
    if let Some(e) = [Some(path), side].into_iter().flatten().find_map(cant_read) {
        return Err(e);
    }
    let loaded = crate::modes_json::load_quiet(path, "polars").map_err(Refused::Case)?;
    let RunFile::Read { tables, .. } = &loaded.run else {
        return Err(Refused::Case(crate::modes_json::no_run_cases(
            &loaded.run_name,
        )));
    };
    if k == 0 {
        return Err(Refused::Case(
            "\"0\" is not a run case number: must be a whole number from 1 up".to_string(),
        ));
    }
    let one = crate::cli::CaseArg::One(k);
    crate::modes_json::wanted_cases(one, tables.nrun, &loaded.run_name).map_err(Refused::Case)?;
    let mass_path = crate::mass_file::path_for(path);
    let case = Case {
        avl_path: path.to_path_buf(),
        avl: loaded.file,
        mass: volar_io::mass::read_mass_file(&mass_path).ok(),
        mass_path,
        run_path: companion_path(path, "run"),
        run: loaded.run,
    };
    let (mesh, run_name) = (&loaded.mesh, &loaded.run_name);
    let explicit = side
        .map(|s| read_polars(s, &case.avl, path))
        .transpose()
        .map_err(Refused::Case)?;
    let mut session =
        session(&case, mesh, k, run_name, explicit.as_ref()).map_err(Refused::Case)?;
    session.polars.karman_tsien = karman_tsien;
    let wave = wave_drag
        .map(|kappa| {
            let dir = path.parent().unwrap_or(Path::new(""));
            volar_aero::polar::WaveDrag::new(&case.avl, mesh, dir, kappa)
        })
        .transpose()
        .map_err(|e| Refused::Case(format!("--wave-drag: {e}")))?;
    session.polars.wave_drag.clone_from(&wave);
    let name = path.display().to_string();
    let deldes = crate::names::design_values(&name, &case.avl.design_names(), designs)
        .map_err(|(_, _, why)| Refused::Case(why))?;
    let with = trim_with_polars.then_some(&session);
    let last = LastSetup::default();
    let (base, _) =
        trimmed_state(&case, mesh, k, run_name, &deldes, with, &last).map_err(Refused::Case)?;
    let points: Vec<OperatingPoint> = alphas
        .iter()
        .map(|a| OperatingPoint {
            alpha: a.to_radians(),
            ..base.clone()
        })
        .collect();
    let of = (&case.avl, mesh, ForceOptions::default());
    let (prep, _) = (last.at(of, base.mach, base.xyz_ref))
        .map_err(|e| Refused::Case(format!("can't solve run case {k}: {e}")))?;
    let solved = session.solutions(&prep, &case.avl, mesh, &points, &deldes);
    let (csv, solutions) = solved
        .and_then(|s| Ok((session.strip_polars_csv_of(mesh, &points, &s)?, s)))
        .map_err(|e| Refused::Case(format!("run case {k} of {}: {e}", path.display())))?;
    let csv = match critical_mach {
        Some(kappa) => {
            let kappa = wave_drag.unwrap_or(kappa);
            with_critical_mach(&csv, &case.avl, mesh, path, kappa, wave.as_ref())
                .map_err(Refused::Case)?
        }
        None => csv,
    };
    let read = readings(&session, &prep, (&case.avl, mesh), &points, &solutions);
    let clamps: Vec<_> = read.into_iter().map(|r| r.clamps).collect();
    Ok((csv, clamp_warnings(path, k, alphas, &clamps)))
}
