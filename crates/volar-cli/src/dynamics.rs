//! The linear dynamics of run cases as `volar modes` and `volar response`
//! build them (tasks T847, T881): the run cases trimmed as AVL's session
//! does before its MODE menu (OPER's `X` for every case in order, then
//! MODE's `N`: EXEC with 10 iterations per case, each case starting from
//! the state the previous one left), then SYSMAT's state-space system of
//! each case from the trimmed solution, the run case's parameters, the
//! mass file's `Lunit` and the apparent mass.

use std::path::Path;

use volar_aero::{
    AxisOptions, Session, TRIM_ITERATIONS, case_constraints, references, store_converged,
};
use volar_dyn::sysmat::appmat;
use volar_dyn::sysmat::ip;
use volar_dyn::{StateSpace, SysInputs, run_check, sysmat};
use volar_geom::apparent::{ApparentMass, apparent_mass_about};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::case::RunFile;

use crate::derivs_json::{Derivs, stability_parts};
use crate::last_setup::LastSetup;
use crate::wake_cores::{Neutral, Shift};

/// MODE's `EXEC` iterations (`NITER = 10` in MODE's `N` command).
pub const MODE_ITERATIONS: usize = 10;

/// A configuration with its run cases, ready for [`session_systems`].
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The `.avl` file.
    pub file: AvlFile,
    /// Its vortex lattice.
    pub mesh: Mesh,
    /// The run cases (read from the `.run` file).
    pub run: RunFile,
    /// The `.run` file's name as messages print it.
    pub run_name: String,
    /// The mass file's `Lunit`, `None` without a mass file: AVL's `UNITL`
    /// is 1 then and there is no apparent mass (T3130).
    pub unitl: Option<f64>,
    /// The design variables' values (AVL's `DELDES`, which OPER's `DE`
    /// sets and MODE keeps, T2986), zero past the end.
    pub designs: Vec<f64>,
    /// OPER's force options (T3177), which MODE's trims and derivatives
    /// keep: AVL's defaults, or as `--trailing-legs`, `--no-profile-drag`
    /// and `--body-velocity` switch them.
    pub forces: volar_aero::ForceOptions,
}

impl Loaded {
    /// `DELDES`: a value per design variable of the mesh.
    fn deldes(&self) -> Vec<f64> {
        let mut values = self.designs.clone();
        values.resize(self.mesh.n_designs, 0.0);
        values
    }

    /// The design variables by name with their values, as the JSON's
    /// `designs`.
    #[must_use]
    pub fn designs_json(&self) -> serde_json::Value {
        let names = self.file.design_names().into_iter().map(str::to_string);
        let values = self.deldes().into_iter().map(crate::modes_json::number);
        serde_json::Value::Object(names.zip(values).collect())
    }

    /// The `Lunit` of the `.mass` file beside the configuration at
    /// `avl_path`; `None` when there is none to read.
    #[must_use]
    pub fn unitl_for(avl_path: &Path) -> Option<f64> {
        volar_io::mass::read_mass_file(&crate::mass_file::path_for(avl_path))
            .map(|m| m.length_unit.value)
            .ok()
    }

    /// Whether the systems leave out the air's apparent mass (T3131): AVL's
    /// start-up sets it only after it has read a mass file. `APPMAT`'s
    /// system (`approximate`) never holds it, so there is nothing to say.
    #[must_use]
    pub fn no_apparent_mass(&self, approximate: bool) -> bool {
        self.unitl.is_none() && !approximate
    }

    /// AVL's `UNITL`: [`Loaded::unitl`], 1 without a mass file.
    #[must_use]
    pub fn length_unit(&self) -> f64 {
        self.unitl.unwrap_or(1.0)
    }
}

/// What `volar modes`, `response`, `bode` and `locus` say on stderr where
/// [`Loaded::no_apparent_mass`] (T3131, T3138). The extension's
/// `NO_APPARENT_MASS` holds the same words.
pub const NO_APPARENT_MASS: &str = "no .mass file was read, so the air's apparent mass is left out, as in AVL (any mass file adds it: see docs/dynamics.md)";

impl CaseSystem {
    /// Which of the run case's `density` and `gravity` are zero, the key
    /// `zero` of the JSON (T3568).
    #[must_use]
    pub fn zero(&self) -> Vec<&'static str> {
        [(ip::RHO, "density"), (ip::GEE, "gravity")]
            .into_iter()
            .filter(|&(p, _)| self.parval[p] == 0.0)
            .map(|(_, name)| name)
            .collect()
    }

    /// What `volar modes`, `response`, `bode` and `locus` say on stderr after
    /// the run case's name where it has no density or no gravity, which AVL
    /// takes as zero without a word (T3565); `None` where it has both.
    #[must_use]
    pub fn zero_note(&self) -> Option<String> {
        let what = match self.zero()[..] {
            [] => return None,
            [one] => format!("{one} is"),
            [one, other, ..] => format!("{one} and its {other} are"),
        };
        let page = crate::modes_json::RUN_PAGE;
        Some(format!(
            "its {what} zero, so this is not how the airplane flies; see {page}"
        ))
    }

    /// T3936: why no solid body has the run case's `Ixx`, `Iyy` and `Izz`
    /// ([`volar_io::mass::no_solid_body`]), so that its modes are no
    /// airplane's; `volar check` says it of the run file.
    #[must_use]
    pub fn inertia_note(&self) -> Option<String> {
        volar_io::mass::no_solid_body(std::array::from_fn(|k| self.parval[ip::IXX + k]))
    }

    /// What the commands say on stderr of the run case's own numbers, after
    /// its name: [`CaseSystem::zero_note`] and [`CaseSystem::inertia_note`].
    #[must_use]
    pub fn notes(&self) -> Vec<String> {
        let notes = [self.zero_note(), self.inertia_note()];
        notes.into_iter().flatten().collect()
    }
}

/// The last line of a run case without modes: what the lines before it name
/// must be in the run file (T3553).
fn not_computed(k: usize) -> String {
    format!(
        "eigenmodes not computed for run case {k}; what it needs: {}",
        crate::modes_json::RUN_PAGE
    )
}

/// What the commands say of a run case that MODE skips (`RUNCHK`).
fn ill_posed(k: usize, run_name: &str, file: &AvlFile, icon: &[usize]) -> String {
    let why = volar_geom::input::ill_posed_reason(file, icon).unwrap_or_default();
    format!(
        "skipped ill-posed run case {k} of {run_name}: {why}; see {}",
        crate::modes_json::RUN_PAGE
    )
}

/// One run case's system: the trimmed state and SYSMAT's matrices.
#[derive(Debug, Clone)]
pub struct CaseSystem {
    /// The run case, from 1.
    pub case: usize,
    /// Trimmed alpha and beta, degrees.
    pub alpha: f64,
    /// See `alpha`.
    pub beta: f64,
    /// The run case's parameters (`PARVAL`), with what `EXEC` stores
    /// after converging (alpha, beta, the rates and CL; SYSMAT reads none
    /// of them).
    pub parval: [f64; ip::TOT],
    /// SYSMAT's inputs (for a root locus about the case).
    pub inputs: SysInputs,
    /// SYSMAT's `ASYS`, `BSYS` (one column per control) and `RSYS`.
    pub system: StateSpace,
    /// With rate terms (T1107), the alpha-dot and beta-dot terms at the
    /// trimmed state that `system` holds (T1109: a root locus adds them
    /// to each row's system).
    pub rate_terms: Option<volar_dyn::lagterms::RateTerms>,
    /// With rate terms (T2753), the system before they went in.
    pub without_rate_terms: Option<StateSpace>,
    /// With section polars (T1274), the strips whose lookups went past a
    /// table's edge at the trimmed state.
    pub clamped: Option<volar_aero::polar::StripClamps>,
    /// With section polars (T1383), each strip's cl at the trimmed state
    /// (`spanload_rows`' `cl`, AVL's `CL_LSTRP`), and the state's Mach
    /// number, for the critical Mach checks.
    pub strip_cl: Option<(Vec<f64>, f64)>,
    /// With section polars and Lock's wave drag (T1418), the wave drag's
    /// share of CD at the trimmed state
    /// (`volar_aero::polar::polar_reading`); `None` otherwise.
    pub cdw: Option<f64>,
    /// With section polars (T1485, T2660), the Reynolds number range of
    /// the strips that have a polar, as `volar solve --json`'s `re_range`
    /// and `re_range_at` (empty without polars).
    pub re_range: crate::strip_polars::ReRange,
    /// The neutral point at the trimmed state, as `volar derivs` lists it
    /// (T3755).
    pub neutral: Neutral,
}

/// What a run case asked for got.
#[derive(Debug, Clone)]
pub enum Outcome {
    /// Its system.
    System(Box<CaseSystem>),
    /// None: why, as the lines `volar modes` prints after `volar modes: `
    /// (an ill-posed case, a failed trim, a zero mass, speed or inertia).
    Skipped(Vec<String>),
}

/// The neutral point of a trimmed case, as `volar derivs` lists it.
fn neutral(l: &Loaded, trimmed: &volar_aero::Trimmed) -> Neutral {
    let header = &l.file.header;
    let (point, totals) = (&trimmed.point, &trimmed.solution.totals);
    let d = stability_parts(header, Derivs::Stability, point, totals);
    Neutral::of(&d.summary, point.xyz_ref[0], references(header).cref)
}

/// Where the vortex cores of a surface's wake reach another one and move the
/// neutral point (T3755), for `volar modes` and `locus`: of the first case of
/// `outcomes` with a system, solved again for the model without cores and, as
/// the outcomes are, with the section polars `span`.
pub fn moved_by_cores(
    l: &Loaded,
    outcomes: &[(usize, Outcome)],
    span: Option<(
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    )>,
) -> Option<Shift> {
    let system = |o: &[(usize, Outcome)]| {
        o.iter().find_map(|(k, o)| match o {
            Outcome::System(cs) => Some((*k, cs.neutral)),
            Outcome::Skipped(_) => None,
        })
    };
    let (k, listed) = system(outcomes)?;
    let cores = l.mesh.wake_cores(l.file.header.core_used());
    if cores.is_empty() {
        return None;
    }
    let bare = Loaded {
        file: crate::wake_cores::without_cores(&l.file),
        ..l.clone()
    };
    let again = match span {
        Some(span) => polar_systems(&bare, &[k], span),
        None => fresh_systems_model(&bare, &[k], false, false, &LagModel::X),
    };
    let (_, bare) = system(&again.ok()?)?;
    Shift::of(k, cores, listed, bare)
}

/// SYSMAT's inputs for a case trimmed to `trimmed` from its parameters
/// `parval` (with what EXEC stores after converging) and the apparent
/// mass `app`; the parameters as stored.
fn case_inputs(
    l: &Loaded,
    trimmed: &volar_aero::Trimmed,
    parval: &[f64; ip::TOT],
    app: &ApparentMass,
) -> ([f64; ip::TOT], SysInputs) {
    let refs = references(&l.file.header);
    let t = &trimmed.solution.totals;
    let f = &trimmed.solution.flow;
    let v = |x: volar_geom::Vec3| [x.x, x.y, x.z];
    // EXEC stores the converged state in the case's PARVAL.
    let mut parval = *parval;
    store_converged(trimmed, &refs, &mut parval);
    let inputs = SysInputs {
        parval,
        unitl: l.length_unit(),
        sref: refs.sref,
        cref: refs.cref,
        bref: refs.bref,
        amass: app.mass,
        ainer: app.inertia,
        vinf: v(f.vinf),
        wrot: v(f.wrot),
        cftot: v(t.loads.cf),
        cmtot: v(t.loads.cm),
        cftot_u: std::array::from_fn(|u| v(t.derivs.u[u].cf)),
        cmtot_u: std::array::from_fn(|u| v(t.derivs.u[u].cm)),
        cftot_d: t.derivs.d.iter().map(|d| v(d.cf)).collect(),
        cmtot_d: t.derivs.d.iter().map(|d| v(d.cm)).collect(),
    };
    (parval, inputs)
}

/// `outcomes` with the air's apparent inertia about each case's CG (T2822,
/// `volar modes --apparent-about-cg`; not in AVL) instead of the .avl file's
/// origin, where AVL's `APPGET` takes it: each system built again from the
/// same trimmed state, with its rate terms if it has them. Not for the
/// approximate systems, which have no apparent mass.
#[must_use]
pub fn apparent_about_cg(l: &Loaded, outcomes: Vec<(usize, Outcome)>) -> Vec<(usize, Outcome)> {
    let about = |cs: &mut CaseSystem| {
        let [x, y, z] = std::array::from_fn(|k| cs.parval[ip::XCG + k]);
        let cg = volar_geom::Vec3::new(x, y, z);
        if let Some(unitl) = l.unitl {
            cs.inputs.ainer = apparent_mass_about(&l.mesh, unitl, cg).inertia;
        }
        cs.system = sysmat(&cs.inputs).map_err(|missing| {
            let lines: Vec<&str> = missing.iter().map(|m| m.message().trim()).collect();
            lines.join(" ")
        })?;
        if let Some(t) = &cs.rate_terms {
            cs.without_rate_terms = Some(cs.system.clone());
            cs.system = volar_dyn::lagterms::with_rate_terms(&cs.system, &cs.inputs, t)
                .map_err(|e| format!("no rate terms: {e}"))?;
        }
        Ok(())
    };
    outcomes
        .into_iter()
        .map(|(k, outcome)| match outcome {
            Outcome::System(mut cs) => match about(&mut cs) {
                Ok(()) => (k, Outcome::System(cs)),
                Err::<(), String>(e) => {
                    let why = format!("run case {k} of {}: {e}", l.run_name);
                    (k, Outcome::Skipped(vec![why]))
                }
            },
            skipped => (k, skipped),
        })
        .collect()
}

/// Refuses a model whose surfaces have strips but no vortex element at all
/// (every `Nchordwise` 0): its trimmed state is NaN in AVL too, whose MODE
/// stops with a segmentation fault there (T2777). Bodies alone are fine.
fn refuse_empty(mesh: &volar_geom::mesh::Mesh) -> Result<(), String> {
    if mesh.vortices.is_empty() && !mesh.strips.is_empty() {
        return Err(format!("{NO_VORTICES}, so there are no modes"));
    }
    Ok(())
}

/// What a model without vortex elements is called (T2777).
pub const NO_VORTICES: &str = volar_geom::input::NO_VORTICES;

/// `volar locus --polars FILE --trim-each` (T1297): run case `case` trimmed
/// again with the polars ([`polar_systems`]) at each of `rows`' speeds and
/// densities (the inputs a speed sweep gives), since the strips' Reynolds
/// numbers change with them: what `volar modes --polars` gives for a run
/// file with that row's velocity and density.
///
/// # Errors
/// The first row whose trim fails, by its speed and why, and
/// [`polar_systems`]' own.
pub fn polar_row_systems(
    l: &Loaded,
    case: usize,
    rows: &[(f64, SysInputs)],
    polars: (
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    ),
) -> Result<Vec<(f64, Box<CaseSystem>)>, String> {
    let mut run = l.run.clone();
    // Every row is at the case's Mach number and reference point (T3624).
    let last = LastSetup::default();
    rows.iter()
        .map(|(value, row)| {
            if let RunFile::Read { tables, .. } = &mut run {
                for k in [ip::VEE, ip::RHO] {
                    tables.parval[case - 1][k] = row.parval[k];
                }
            }
            let outcomes = polar_systems_of(l, &run, &[case], polars, &last)?;
            row_system(case, ("velocity", *value), outcomes)
        })
        .collect()
}

/// The system of the one case `case` in the `outcomes` of the row of a sweep at
/// a parameter's value.
fn row_system(
    case: usize,
    (parameter, value): (&str, f64),
    mut outcomes: Vec<(usize, Outcome)>,
) -> Result<(f64, Box<CaseSystem>), String> {
    match outcomes.pop() {
        Some((_, Outcome::System(cs))) => Ok((value, cs)),
        Some((_, Outcome::Skipped(lines))) => {
            Err(format!("at {parameter} {value}: {}", lines.join("; ")))
        }
        None => Err(format!("run case {case} got no system")),
    }
}

/// The name of `volar locus --cg`'s parameter: the run file's.
pub const X_CG: &str = "X_cg";

/// `volar locus --cg` (T3287): run case `case` (from 1) with its `X_cg` at each
/// of `places` in turn, the other cases as they are: what `volar modes` gives
/// for a run file with that `X_cg`, trimmed again there, of the kind `system`
/// ([`session_systems_model`]'s last three arguments), or with `polars`
/// ([`polar_systems`]). The mass, the inertia about the center of gravity and
/// the constraints stay the run case's.
///
/// # Errors
/// The first place that gets no system, by its value and why, and
/// [`session_systems_model`]'s and [`polar_systems`]' own.
pub fn cg_row_systems(
    l: &Loaded,
    case: usize,
    places: &[f64],
    system: (bool, bool, &LagModel),
    polars: Option<(
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    )>,
) -> Result<Vec<(f64, Box<CaseSystem>)>, String> {
    use rayon::prelude::*;
    let rows: Vec<Result<_, String>> = places
        .par_iter()
        .map(|&x| {
            let mut run = l.run.clone();
            if let RunFile::Read { tables, .. } = &mut run {
                tables.parval[case - 1][ip::XCG] = x;
            }
            let outcomes = match polars {
                Some(p) => polar_systems_of(l, &run, &[case], p, &LastSetup::default())?,
                None => one_session(l, &run, None, &[case], system, &mut Session::new())?,
            };
            row_system(case, (X_CG, x), outcomes)
        })
        .collect();
    // The first refusal in the sweep's order, whichever row was done first.
    rows.into_iter().collect()
}

/// `volar modes --polars` (T1116): the systems of the run cases in
/// `wanted` (from 1), each trimmed with the section polars `polars` from a
/// fresh session, as `volar trim --polars` trims it (the side file's
/// polars `span`, the mass file's units `scales`) (`exec_with_polars`
/// with EXEC's full iterations, the bodies set up about the case's own
/// reference point), then SYSMAT's system at that state. An ill-posed
/// case is skipped as MODE's `N` skips it.
///
/// # Errors
/// The run cases can't be read.
pub fn polar_systems(
    l: &Loaded,
    wanted: &[usize],
    polars: (
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    ),
) -> Result<Vec<(usize, Outcome)>, String> {
    polar_systems_of(l, &l.run, wanted, polars, &LastSetup::default())
}

/// [`polar_systems`] of the run cases `run` instead of `l`'s own; a case at
/// `last`'s Mach number and reference point takes that setup (T3624).
fn polar_systems_of(
    l: &Loaded,
    run: &RunFile,
    wanted: &[usize],
    (span, scales): (
        &volar_aero::polar::SpanPolars,
        volar_aero::polar::UnitScales,
    ),
    last: &LastSetup,
) -> Result<Vec<(usize, Outcome)>, String> {
    use volar_aero::polar::{polar_drag, polar_moment, strip_conditions_in_units, strip_weights};
    let (file, mesh, run_name) = (&l.file, &l.mesh, &l.run_name);
    let RunFile::Read { tables, .. } = run else {
        return Err(format!("{run_name}: can't be read"));
    };
    refuse_empty(mesh)?;
    let app = ApparentMass::at_start_up(mesh, l.unitl);
    let deldes = l.deldes();
    let n = mesh.n_controls;
    let weights = strip_weights(file).map_err(|e| format!("spanwise spacing: {e}"))?;
    let mut out = Vec::new();
    for &k in wanted {
        let skip = |why: String| (k, Outcome::Skipped(vec![why]));
        let c = case_constraints(run, &file.header, n, k - 1)
            .map_err(|e| format!("{run_name}: {e}"))?;
        if !run_check(&c.icon) {
            out.push(skip(ill_posed(k, run_name, file, &c.icon)));
            continue;
        }
        let parval = &tables.parval[k - 1];
        let velocity = parval[ip::VEE];
        if !(velocity.is_finite() && velocity > 0.0) {
            out.push(skip(format!(
                "run case {k} of {run_name}: --polars needs a positive velocity for the \
                 strips' Reynolds numbers (it is {velocity})"
            )));
            continue;
        }
        let reynolds = match strip_conditions_in_units(mesh, parval, scales) {
            Ok(c) => c.reynolds,
            Err(e) => {
                out.push(skip(format!(
                    "run case {k} of {run_name}: --polars needs an ISA density: {e}"
                )));
                continue;
            }
        };
        let start = Session::new().start(&c, n);
        let drag = polar_drag(span, &weights, &reynolds, start.mach);
        let moment = polar_moment(span, &weights, &reynolds, start.mach);
        let trimmed = (last.at((file, mesh, l.forces), start.mach, c.xyz_ref))
            .map_err(|e| e.to_string())
            .and_then(|(prep, _)| {
                volar_aero::exec::exec_with_polars(
                    &prep,
                    file,
                    mesh,
                    &c.icon,
                    &c.conval,
                    &start,
                    &deldes,
                    TRIM_ITERATIONS,
                    AxisOptions::default(),
                    volar_aero::TrimOptions::default(),
                    &drag,
                    &moment,
                )
                .map_err(|e| {
                    let why = crate::modes_json::trim_reason(file, &c.icon);
                    format!("{}{why}", e.to_string().trim_end())
                })
            });
        let trimmed = match trimmed {
            Ok(t) => t,
            Err(e) => {
                out.push(skip(format!("run case {k} of {run_name}: {e}")));
                continue;
            }
        };
        // T1274: the clamped lookups at the trimmed state, as `volar trim
        // --polars` finds them.
        // T1418: and the wave drag's share of CD there.
        let (point, solution) = (&trimmed.point, &trimmed.solution);
        let reading = match volar_aero::polar::polar_reading(
            l.forces, file, mesh, point, solution, span, &reynolds,
        ) {
            Ok(r) => r,
            Err(e) => {
                out.push(skip(format!("run case {k} of {run_name}: {e}")));
                continue;
            }
        };
        let (clamps, cdw) = (reading.clamps, reading.wave_share);
        let strip_cl: Vec<f64> =
            volar_aero::outsurf::spanload_rows(mesh, solution, trimmed.point.xyz_ref)
                .iter()
                .map(|r| r.cl)
                .collect();
        let (parval, inputs) = case_inputs(l, &trimmed, parval, &app);
        match sysmat(&inputs) {
            Ok(system) => {
                let deg = 180.0 / std::f64::consts::PI;
                out.push((
                    k,
                    Outcome::System(Box::new(CaseSystem {
                        case: k,
                        neutral: neutral(l, &trimmed),
                        alpha: trimmed.point.alpha * deg,
                        beta: trimmed.point.beta * deg,
                        parval,
                        inputs,
                        system,
                        rate_terms: None,
                        without_rate_terms: None,
                        clamped: Some(clamps),
                        strip_cl: Some((strip_cl, trimmed.point.mach)),
                        cdw,
                        re_range: crate::strip_polars::ReRange::new(
                            file, span, &weights, &reynolds,
                        ),
                    })),
                ));
            }
            Err(missing) => {
                let mut lines: Vec<String> = missing
                    .iter()
                    .map(|m| format!("run case {k} of {run_name}: {}", m.message()))
                    .collect();
                lines.push(not_computed(k));
                out.push((k, Outcome::Skipped(lines)));
            }
        }
    }
    Ok(out)
}

/// The systems of the run cases in `wanted` (from 1), in run-case order,
/// every case trimmed in AVL's session order. `Err` with the message when
/// the run cases can't be read.
///
/// # Errors
/// A run case's constraints can't be read.
pub fn session_systems(l: &Loaded, wanted: &[usize]) -> Result<Vec<(usize, Outcome)>, String> {
    session_systems_with(l, wanted, false)
}

/// How the rate terms' wake lags are taken (`volar modes --lag`,
/// `--lag-pairs`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LagModel {
    /// In x, between surfaces of different components (T1107).
    #[default]
    X,
    /// Along the freestream (`volar_aero::lag::rate_terms_along`, T1316).
    Along,
    /// In x, between the named surfaces (upstream, downstream), whatever
    /// their components (`volar_aero::lag::lag_distances_named`, T1332).
    Named(Vec<(String, String)>),
}

/// `system` with the rate terms at `point` (T1107), found with `setup`, and the
/// terms;
/// `Err` with the reason.
fn with_rate_terms(
    l: &Loaded,
    point: &volar_aero::OperatingPoint,
    deldes: &[f64],
    inputs: &SysInputs,
    system: &StateSpace,
    lag: &LagModel,
    setup: Result<std::sync::Arc<volar_aero::Prepared>, volar_aero::SolveError>,
) -> Result<(StateSpace, volar_dyn::lagterms::RateTerms), String> {
    let why = |e: String| format!("no rate terms: {e}");
    let (file, mesh) = (&l.file, &l.mesh);
    let prep = setup.map_err(|e| why(e.to_string()))?;
    let terms = match lag {
        LagModel::X => volar_aero::lag::rate_terms(&prep, file, mesh, point, deldes),
        LagModel::Along => volar_aero::lag::rate_terms_along(&prep, file, mesh, point, deldes),
        LagModel::Named(names) => {
            let pairs = named_pairs(mesh, names).map_err(why)?;
            volar_aero::lag::rate_terms_with(&prep, file, mesh, point, deldes, &pairs)
        }
    }
    .map_err(|e| why(e.to_string()))?;
    let system = volar_dyn::lagterms::with_rate_terms(system, inputs, &terms)
        .map_err(|e| why(e.to_string()))?;
    Ok((system, terms))
}

/// [`session_systems`], or with `approximate` (task T1057) each case's
/// system by Etkin's approximate expressions instead, as the MODE menu's
/// `C` command builds it after `N` (`APPMAT` at the trimmed state, the
/// residuals SYSMAT left in the rows APPMAT doesn't set).
///
/// # Errors
/// A run case's constraints can't be read.
pub fn session_systems_with(
    l: &Loaded,
    wanted: &[usize],
    approximate: bool,
) -> Result<Vec<(usize, Outcome)>, String> {
    session_systems_opts(l, wanted, approximate, false)
}

/// [`session_systems_with`], and with `rate_terms` (task T1107) each
/// case's system with the alpha-dot and beta-dot terms of its trimmed
/// state (`volar_aero::lag::rate_terms` on a setup at the state,
/// `volar_dyn::lagterms::with_rate_terms`), as the MODE menu's `N` and `C`
/// build it with the `O` menu's `RT` switch on.
///
/// # Errors
/// A run case's constraints can't be read.
pub fn session_systems_opts(
    l: &Loaded,
    wanted: &[usize],
    approximate: bool,
    rate_terms: bool,
) -> Result<Vec<(usize, Outcome)>, String> {
    session_systems_lag(l, wanted, approximate, rate_terms, false)
}

/// [`session_systems_opts`], with the rate terms' lags along the
/// freestream when `along` (`volar_aero::lag::rate_terms_along`, task
/// T1316) instead of x.
///
/// # Errors
/// A run case's constraints can't be read.
pub fn session_systems_lag(
    l: &Loaded,
    wanted: &[usize],
    approximate: bool,
    rate_terms: bool,
    along: bool,
) -> Result<Vec<(usize, Outcome)>, String> {
    let lag = if along { LagModel::Along } else { LagModel::X };
    session_systems_model(l, wanted, approximate, rate_terms, &lag)
}

/// The lag pairs of `names` (`volar_aero::lag::lag_distances_named`).
///
/// # Errors
/// The first name no surface of `mesh` has.
pub fn named_pairs(
    mesh: &Mesh,
    names: &[(String, String)],
) -> Result<Vec<volar_aero::lag::LagPair>, String> {
    volar_aero::operx::named_pairs(mesh, names)
}

/// [`session_systems_lag`] with any [`LagModel`] for the rate terms
/// (T1332: named surface pairs). A name no surface has is an `Err`
/// before any case is trimmed, when `rate_terms` is set.
///
/// # Errors
/// A run case's constraints can't be read; with `rate_terms`, a
/// [`LagModel::Named`] name no surface has.
pub fn session_systems_model(
    l: &Loaded,
    wanted: &[usize],
    approximate: bool,
    rate_terms: bool,
    lag: &LagModel,
) -> Result<Vec<(usize, Outcome)>, String> {
    let system = (approximate, rate_terms, lag);
    one_session(l, &l.run, None, wanted, system, &mut Session::new())
}

/// [`session_systems_model`] with each case of `wanted` from a session of
/// its own (T3099, `volar modes --fresh`): the case as AVL gives it when it
/// is the only one of its `.run` file, whose bodies' rate derivatives are
/// about its own reference point and not the file's first case's.
///
/// # Errors
/// As [`session_systems_model`].
pub fn fresh_systems_model(
    l: &Loaded,
    wanted: &[usize],
    approximate: bool,
    rate_terms: bool,
    lag: &LagModel,
) -> Result<Vec<(usize, Outcome)>, String> {
    let mut out = Vec::new();
    let mut session = Session::new();
    for k in wanted {
        let system = (approximate, rate_terms, lag);
        // As a new session but for the setup, kept where it is the one that a
        // new session builds (T3624).
        session.clear_state();
        let c = case_constraints(&l.run, &l.file.header, l.mesh.n_controls, k - 1);
        if session.body_reference() != c.ok().map(|c| c.xyz_ref) {
            session.reset_body_setup();
        }
        out.extend(one_session(
            l,
            &l.run,
            Some(*k),
            &[*k],
            system,
            &mut session,
        )?);
    }
    Ok(out)
}

/// The systems of the cases `wanted` from one session that runs the case
/// `only` (from 1), or every case in order, of the run cases `run`, `l`'s own
/// or a sweep's. `session` is a new one, or one that is as good as new.
fn one_session(
    l: &Loaded,
    run: &RunFile,
    only: Option<usize>,
    wanted: &[usize],
    (approximate, rate_terms, lag): (bool, bool, &LagModel),
    session: &mut Session,
) -> Result<Vec<(usize, Outcome)>, String> {
    if let (true, LagModel::Named(names)) = (rate_terms, lag) {
        named_pairs(&l.mesh, names).map_err(|e| format!("--lag-pairs: {e}"))?;
    }
    let (file, mesh, run_name) = (&l.file, &l.mesh, &l.run_name);
    let RunFile::Read { tables, .. } = run else {
        return Err(format!("{run_name}: can't be read"));
    };
    let n = tables.nrun;
    let runs = only.map_or(0..n, |k| k - 1..k);
    refuse_empty(mesh)?;
    let app = ApparentMass::at_start_up(mesh, l.unitl);
    let deldes = l.deldes();
    let axes = AxisOptions::default();
    let trim = |session: &mut Session, ir: usize, niter: usize| {
        let c = case_constraints(run, &file.header, mesh.n_controls, ir)
            .map_err(|e| format!("{run_name}: {e}"))?;
        session
            .exec(file, mesh, &c, &deldes, niter, axes)
            .map_err(|e| {
                format!(
                    "run case {} of {run_name}: {}{}",
                    ir + 1,
                    e.to_string().trim_end(),
                    crate::modes_json::trim_reason(file, &c.icon)
                )
            })
    };
    let start = || {
        let mut session = Session::new();
        session.set_force_options(l.forces);
        session
    };
    // T3297: a case that this session does not trim but one of its own does
    // says so, with the cases that have no trim at all: the state they leave
    // is the one that the next cases start from.
    let alone = |ir: usize| trim(&mut start(), ir, TRIM_ITERATIONS).is_ok();
    let untrimmed = std::cell::OnceCell::new();
    let spoiled = |ir: usize| {
        if only.is_some() || !alone(ir) {
            return None;
        }
        let others: &Vec<String> = untrimmed.get_or_init(|| {
            let none = (0..n).filter(|&k| !alone(k));
            none.map(|k| (k + 1).to_string()).collect()
        });
        let left = match others.as_slice() {
            [] => "the cases before it in the session leave".to_owned(),
            [k] => format!("run case {k}, which has no trim, leaves"),
            [rest @ .., last] => {
                format!(
                    "run cases {} and {last}, which have no trim, leave",
                    rest.join(", ")
                )
            }
        };
        Some(format!(
            " (it trims by itself, but not from the state that {left}, as in one session of \
             AVL: volar modes --fresh takes every case by itself)"
        ))
    };
    session.set_force_options(l.forces);
    // OPER's X for every case, then MODE's N. A case whose X fails
    // leaves the session where EXEC stopped, as in AVL; only MODE's own
    // EXEC decides whether the case gets a system.
    for ir in runs.clone() {
        let _ = trim(session, ir, TRIM_ITERATIONS);
    }
    let mut out = Vec::new();
    for ir in runs {
        let parval = &tables.parval[ir];
        let c = case_constraints(run, &file.header, mesh.n_controls, ir)
            .map_err(|e| format!("{run_name}: {e}"))?;
        let k = ir + 1;
        let asked = wanted.contains(&k);
        if !run_check(&c.icon) {
            // MODE's N skips an ill-posed case without trimming it.
            if asked {
                out.push((
                    k,
                    Outcome::Skipped(vec![ill_posed(k, run_name, file, &c.icon)]),
                ));
            }
            continue;
        }
        let trimmed = match trim(session, ir, MODE_ITERATIONS) {
            Ok(t) => t,
            Err(e) => {
                if asked {
                    let why = format!("{e}{}", spoiled(ir).unwrap_or_default());
                    out.push((k, Outcome::Skipped(vec![why])));
                }
                continue;
            }
        };
        if !asked {
            continue;
        }
        let (parval, inputs) = case_inputs(l, &trimmed, parval, &app);
        let built = sysmat(&inputs).and_then(|system| {
            if approximate {
                appmat(&inputs, system.r)
            } else {
                Ok(system)
            }
        });
        let (mut terms, mut without) = (None, None);
        let built = match built {
            Ok(system) if rate_terms => {
                // The session's own setup, when its bodies are set up about this
                // case's reference point (T3624), else its matrices (T3628).
                let at = &trimmed.point;
                let kept = session.kept_setup().expect("the case is trimmed");
                let setup = if kept.serves(at) && session.body_reference() == Some(at.xyz_ref) {
                    Ok(kept)
                } else {
                    kept.about(file, mesh, at.xyz_ref, at.xyz_ref)
                        .map(std::sync::Arc::new)
                };
                match with_rate_terms(l, at, &deldes, &inputs, &system, lag, setup) {
                    Ok((s, t)) => {
                        terms = Some(t);
                        without = Some(system);
                        Ok(s)
                    }
                    Err(e) => {
                        out.push((
                            k,
                            Outcome::Skipped(vec![format!("run case {k} of {run_name}: {e}")]),
                        ));
                        continue;
                    }
                }
            }
            b => b,
        };
        match built {
            Ok(system) => {
                let deg = 180.0 / std::f64::consts::PI;
                out.push((
                    k,
                    Outcome::System(Box::new(CaseSystem {
                        case: k,
                        neutral: neutral(l, &trimmed),
                        alpha: trimmed.point.alpha * deg,
                        beta: trimmed.point.beta * deg,
                        parval,
                        inputs,
                        system,
                        rate_terms: terms,
                        without_rate_terms: without,
                        clamped: None,
                        strip_cl: None,
                        cdw: None,
                        re_range: crate::strip_polars::ReRange::default(),
                    })),
                ));
            }
            Err(missing) => {
                let mut lines: Vec<String> = missing
                    .iter()
                    .map(|m| format!("run case {k} of {run_name}: {}", m.message()))
                    .collect();
                lines.push(not_computed(k));
                out.push((k, Outcome::Skipped(lines)));
            }
        }
    }
    Ok(out)
}

/// The time points of a history: `0, dt, 2 dt, ...` up to `end` (rounded to a
/// whole number of steps), both positive and finite.
#[must_use]
pub fn times(end: f64, dt: f64) -> Vec<f64> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (end / dt).round() as usize;
    #[allow(clippy::cast_precision_loss)]
    (0..=n).map(|k| k as f64 * dt).collect()
}
