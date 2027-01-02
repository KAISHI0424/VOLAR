//! `volar modes FILE.avl [--case N|all]` (task T847): the eigenvalues of
//! each run case's dynamics, as AVL's eigenvalue file (`eig.txt`, the MODE
//! menu's `W` command) holds them.
//!
//! The run cases are trimmed as AVL's session does before it writes that
//! file: OPER's `X` for every case in order, then MODE's `N` (EXEC with 10
//! iterations per case), each case starting from the state the previous
//! one left. SYSMAT takes the trimmed solution, the run case's parameters,
//! the mass file's `Lunit` and the apparent mass; its eigenvalues are
//! printed per run case, sorted by real part (and the positive imaginary
//! part of a pair first), since the order of an eigenvalue solver is its
//! own.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use volar_aero::references;
use volar_cli::cli::{CaseArg, Levels};
use volar_cli::dynamics::{
    LagModel, Loaded, NO_APPARENT_MASS, Outcome, fresh_systems_model, moved_by_cores,
    session_systems_model,
};
use volar_dyn::eigen::{Mode, eigenmodes};
use volar_dyn::listing::{mode_summary, mode_summary_with_conditions};
use volar_dyn::names::mode_infos;
use volar_dyn::sysmat::ip;
use volar_dyn::{Eigenvalue, eig_file, eigenvalues};
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};

use crate::check::{error_text, solve_lines, warning_lines};
use crate::solve::{left_out_notes, number, run_file};
use volar_cli::modes_json::{
    Hq, add_inertia_json, add_zero_json, no_run_cases, no_run_file, order, rg_ordered,
};
use volar_cli::strip_polars::{ReRange, add_side_json, add_state_json, side_swept};

/// Loads the configuration at `path` for `volar <command>` (modes,
/// response): its warnings (unless `quiet`) and errors on stderr, the
/// run cases from `run`, or without it from the `.run` file beside the
/// configuration (which must hold some), the lattice and `UNITL`. `Err`
/// with the exit code after printing why.
pub(crate) fn load_with_run(
    path: &Path,
    run: Option<&Path>,
    quiet: bool,
    command: &str,
) -> Result<Loaded, ExitCode> {
    let name = path.display().to_string();
    let run_path = run.map_or_else(|| companion_path(path, "run"), Path::to_path_buf);
    let fail = |msg: String| {
        volar_cli::tell_line!("volar {command}: {msg}");
        ExitCode::FAILURE
    };
    let bytes = std::fs::read(path).map_err(|e| fail(format!("can't read {name}: {e}")))?;
    let dir = path.parent().unwrap_or(Path::new(""));
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = match volar_geom::input::load_avl_bytes(&bytes, dir) {
        Ok(f) => f,
        Err(e) => {
            let _ = std::io::stderr()
                .lock()
                .write_all(&error_text(&name, &bytes, latin1, &e));
            return Err(ExitCode::FAILURE);
        }
    };
    if !quiet {
        // The commands that need modes refuse a model without any vortex
        // element in those words.
        let refused = !matches!(command, "polars" | "stall")
            && volar_geom::input::EmptySurfaces::of(&file).all.is_some();
        let lines = if refused {
            warning_lines(&name, &file, latin1)
        } else {
            solve_lines(&name, &file, latin1)
        };
        let _ = std::io::stderr().lock().write_all(&lines);
    }
    // `--run FILE`: that file must exist (as `volar solve --run`, T903).
    if let Some(p) = run
        && let Err(e) = std::fs::read(p)
    {
        return Err(fail(format!("can't read {}: {e}", p.display())));
    }
    let run = match run_file(&run_path, &file.control_name_bytes(), quiet) {
        Ok(r) => r,
        Err(msg) => {
            volar_cli::tell_line!("{msg}");
            return Err(ExitCode::FAILURE);
        }
    };
    let run_name = run_path.display().to_string();
    let RunFile::Read { tables, .. } = &run else {
        return Err(fail(no_run_file(&run_name, command)));
    };
    if tables.nrun == 0 {
        return Err(fail(no_run_cases(&run_name)));
    }
    let mesh = Mesh::from_avl(&file, dir, latin1)
        .map_err(|e| fail(format!("can't build the vortex lattice of {name}: {e}")))?;
    Ok(Loaded {
        file,
        mesh,
        run,
        run_name,
        unitl: Loaded::unitl_for(path),
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    })
}

/// Edits the `wanted` run cases (from 1) of `loaded` for `targets`, as
/// `volar trim` edits its case (T1663), or the message for an unknown
/// control.
fn edit_for_targets(
    loaded: &mut Loaded,
    path: &Path,
    wanted: &[usize],
    targets: &Targets,
) -> Result<(), String> {
    let name = path.display().to_string();
    let control_names = loaded.file.control_names();
    let moment_zero = volar_cli::trim_edit::resolve_zero_moments(
        &targets.zero_moments,
        &[],
        &control_names,
        &name,
    )?;
    let t = volar_cli::trim_edit::TrimTargets {
        cl: targets.cl,
        velocity: targets.velocity,
        x_cg: targets.x_cg,
        moment_zero,
        ..Default::default()
    };
    volar_cli::trim_edit::edit_loaded(loaded, path, wanted, &t);
    Ok(())
}

pub(crate) use volar_cli::modes_json::wanted_cases;

/// Runs `volar modes`: the eigenvalue file on stdout, warnings and errors
/// on stderr. Exit code 1 when the files can't be read or are refused,
/// when the run case doesn't exist, or when any run case asked for gets
/// no eigenvalues (its trim fails, it is ill-posed, or its mass or
/// inertia is zero).
///
/// With `json` (task T912) the eigenvalues are one JSON object on stdout
/// instead (see `docs/cli-json.md`), and a run case that gets none is
/// listed under `skipped` with the reason instead of on stderr.
///
/// With `eig` (task T913) the eigenvalue file is also written there, as
/// the MODE menu's `W` command writes it; with `locus` (T1291) the roots
/// its root-locus plot draws, as CSV (`locus_csv`); with `system` (T2767)
/// the matrices its `S` command prints (`system_block`), which the JSON
/// then holds at full precision too (`matrices`).
///
/// With `quiet` (task T916) the `.avl` and `.run` files' warnings are left
/// out.
///
/// `volar modes --polars --table` (T1299): the line under a case's table
/// naming the side file and how many strips' polar lookups were clamped
/// at the case's trimmed state (the JSON's `clamped`, T1274). With
/// --karman-tsien (T1506) also how many strips are `past` Korn's critical
/// Mach there (the JSON's `critical_mach_strips`, T1385).
fn polars_footer(
    side: &Path,
    clamped: Option<&volar_aero::polar::StripClamps>,
    past: Option<usize>,
) -> String {
    let strips = |n: usize| format!("{n} strip{}", if n == 1 { "" } else { "s" });
    let past = past.map_or(String::new(), |n| {
        format!(", {} past Korn's critical Mach", strips(n))
    });
    format!(
        "   polars: {}, {} clamped at the trimmed state{past}\n",
        side.display(),
        strips(clamped.map_or(0, |c| c.len()))
    )
}

/// A file written beside the output: its path and whether --force
/// replaces an existing one.
type Written<'a> = Option<(&'a Path, bool)>;

/// With `table` (task T116) each case's modes print as a table for people
/// instead (`volar_dyn::listing::mode_summary`: name, eigenvalue, natural
/// frequency, damping ratio, period, time to half or double), the cases
/// separated by a blank line.
///
/// With `approximate` (task T1057) every output takes each case's system
/// by Etkin's approximate expressions instead (the MODE menu's `C`
/// command after `N`: `APPMAT` at the trimmed state).
///
/// With `rate_terms` (task T1107) each system has the alpha-dot and
/// beta-dot terms (the `O` menu's `RT` switch); the JSON says so with
/// `"rate_terms": true`. With `LagModel::Along` (task T1316) the rate
/// terms' lags are along the freestream; the JSON then also says
/// `"lag": "along"`. With `LagModel::Named` (task T1332) they come from
/// the named surface pairs; the JSON says `"lag": "pairs"` and lists
/// them under `lag_pairs`.
/// `volar trim`'s targets that `volar modes` takes (T1663): each wanted
/// run case is edited for them, as `volar trim` edits it, before its
/// system is built.
pub struct Targets {
    /// Alpha trimmed to this lift coefficient.
    pub cl: Option<f64>,
    /// Level flight at this velocity.
    pub velocity: Option<f64>,
    /// `--cm-zero`, `--roll-zero` and `--yaw-zero` (constraint, control,
    /// option).
    pub zero_moments: Vec<(volar_io::run::tables::Constraint, String, &'static str)>,
    /// The x of the center of gravity (T3314).
    pub x_cg: Option<f64>,
    /// `--design` (T2986): design variables' values by name.
    pub designs: Vec<(String, f64)>,
    /// OPER's force options (T3177).
    pub forces: volar_aero::ForceOptions,
}

/// `--levels`, `--mass-sensitivities`, `--cg-margin` and `--margins`, then
/// `--shapes` and `--closed-forms`.
type Asked = (
    (Option<Levels>, bool, bool, Option<(f64, f64)>),
    (bool, bool),
);

#[allow(clippy::too_many_arguments)]
pub fn run(
    path: &Path,
    (case, run_path): (CaseArg, Option<&Path>),
    (
        json,
        table,
        eispack,
        conditions,
        ((levels, mass_sens, cg_margin, sweep), (shapes, closed_forms)),
    ): (bool, bool, bool, bool, Asked),
    [eig, locus, system]: [Written<'_>; 3],
    quiet: bool,
    (approximate, rate_terms, lag, about_cg, fresh): (bool, bool, &LagModel, bool, bool),
    (polars, karman_tsien, wave_drag, kappa): (Option<&Path>, bool, Option<f64>, Option<f64>),
    targets: &Targets,
    output: Option<(&Path, bool)>,
) -> ExitCode {
    let name = path.display().to_string();
    let fail = |msg: String| {
        volar_cli::tell_line!("volar modes: {msg}");
        ExitCode::FAILURE
    };
    // T1523: an existing --output file is refused before any work; T1524:
    // so is an existing --eig file (AVL's W command asks first).
    // T1291: and an existing --locus file; T2767: and a --system file.
    if let Some(msg) = crate::solve::refuse_existing(output)
        .or_else(|| crate::solve::refuse_existing(eig))
        .or_else(|| crate::solve::refuse_existing(locus))
        .or_else(|| crate::solve::refuse_existing(system))
    {
        return fail(msg);
    }
    let eig = eig.map(|(p, _)| p);
    let locus = locus.map(|(p, _)| p);
    let system = system.map(|(p, _)| p);
    // T1639: `--run FILE` reads the run cases from that file.
    let mut loaded = match load_with_run(path, run_path, quiet, "modes") {
        Ok(l) => l,
        Err(code) => return code,
    };
    // T3322: what the cases leave out.
    let cg = targets.x_cg.map(|_| volar_io::run::tables::Parameter::XCg);
    left_out_notes(
        Path::new(&loaded.run_name),
        &loaded.file,
        &case,
        cg.as_slice(),
        quiet,
    );
    let run_name = loaded.run_name.clone();
    let n = match &loaded.run {
        RunFile::Read { tables, .. } => tables.nrun,
        _ => 0,
    };
    let wanted = match wanted_cases(case, n, &run_name) {
        Ok(w) => w,
        Err(msg) => return fail(msg),
    };
    // T1663: the wanted cases edited for volar trim's targets.
    if let Err(msg) = edit_for_targets(&mut loaded, path, &wanted, targets) {
        return fail(msg);
    }
    match crate::polars::design_values(&loaded.file, path, &targets.designs) {
        Ok(d) => loaded.designs = d,
        Err(msg) => return fail(msg),
    }
    loaded.forces = targets.forces;
    if !quiet {
        volar_cli::force_options::note("volar modes", loaded.forces);
    }
    // T3131: said below when a case has modes.
    let no_apparent_mass = loaded.no_apparent_mass(approximate);
    if let LagModel::Named(names) = lag
        && let Err(e) = volar_cli::names::lag_pairs(&name, &loaded.mesh, names)
    {
        return fail(format!("--lag-pairs: {e}"));
    }
    // T1116: each case trimmed with the section polars from a fresh
    // session, as `volar trim --polars` trims it.
    let mut used = None;
    let outcomes = match polars {
        Some(side) => match crate::solve::read_polars_kt(side, &loaded.file, path, karman_tsien)
            .and_then(|p| {
                crate::solve::with_wave_drag(p, &loaded.file, &loaded.mesh, path, wave_drag)
            }) {
            Ok(p) => {
                // T1510: the polars that roll and yaw a symmetric airplane,
                // once per run (as `volar solve`, T1509).
                if !quiet {
                    crate::solve::warn_polars("volar modes", side, &p, &loaded.file);
                }
                let o = volar_cli::dynamics::polar_systems(&loaded, &wanted, (&p.span, p.scales));
                // T1384: the trimmed cases' critical Mach lines.
                if let Ok(o) = &o
                    && let Err(msg) = crate::solve::warn_dynamics_critical(
                        "volar modes",
                        (&loaded.file, &loaded.mesh, path),
                        o,
                        &p,
                        kappa,
                    )
                {
                    return fail(msg);
                }
                used = Some(p);
                o
            }
            Err(msg) => return fail(msg),
        },
        // T3099: `--fresh`, each case from a session of its own.
        None if fresh => fresh_systems_model(&loaded, &wanted, approximate, rate_terms, lag),
        None => session_systems_model(&loaded, &wanted, approximate, rate_terms, lag),
    };
    let outcomes = match outcomes {
        // T2822: `--apparent-about-cg`.
        Ok(o) if about_cg => volar_cli::dynamics::apparent_about_cg(&loaded, o),
        Ok(o) => o,
        Err(msg) => return fail(msg),
    };
    let solved = |o: &(usize, Outcome)| matches!(o.1, Outcome::System(_));
    if no_apparent_mass && !quiet && outcomes.iter().any(solved) {
        volar_cli::tell_line!("volar modes: {name}: {NO_APPARENT_MASS}");
    }
    for (k, outcome) in &outcomes {
        if let Outcome::System(cs) = outcome
            && !quiet
        {
            for note in cs.notes() {
                volar_cli::tell_line!("volar modes: run case {k} of {run_name}: {note}");
            }
        }
    }
    // T3755: how far a wake's vortex cores move the neutral point.
    let span = used.as_ref().map(|p| (&p.span, p.scales));
    let told = !quiet || json;
    let moved = told.then(|| moved_by_cores(&loaded, &outcomes, span));
    let moved = moved.flatten();
    if let (Some(m), false) = (&moved, quiet) {
        let (k, note) = (m.case, m.note());
        volar_cli::tell_line!("volar modes: run case {k} of {run_name}: {note}");
    }
    let refs = references(&loaded.file.header);
    let mut runs: Vec<(usize, Vec<Eigenvalue>)> = Vec::new();
    // The state of each case in `runs` (alpha and beta in degrees, the
    // velocity and mass parameters), for `--json`.
    let mut states: Vec<([serde_json::Value; 3], Vec<&str>, Option<String>)> = Vec::new();
    // Each case's modes with their unit-norm eigenvectors (T857), for
    // `--json`.
    // Per case its `modes`, `same_name` and `closed_form_limits`.
    type Said = (Vec<volar_cli::modes_json::SameName>, Vec<String>);
    let mut vectors: Vec<(serde_json::Value, Said)> = Vec::new();
    // With --polars (T1274, T1485), each case's clamped strips and
    // Reynolds number range at its trimmed state, for `--json`.
    let mut clamps: Vec<Option<(volar_aero::polar::StripClamps, ReRange)>> = Vec::new();
    // With --polars --karman-tsien (T1385), each case's strips past Korn's
    // critical Mach and near it, for `--json`.
    let mut critical: Vec<Option<(Vec<usize>, Vec<usize>)>> = Vec::new();
    // With --wave-drag (T1418), each case's wave drag share of CD.
    let mut cdws: Vec<Option<f64>> = Vec::new();
    // T2817, T3126: with --cg-margin and --margins, each case's keys.
    let mut margins: Vec<Vec<(&str, serde_json::Value)>> = Vec::new();
    // T2767: with --system, each case's matrices.
    let mut systems: Vec<volar_dyn::sysmat::StateSpace> = Vec::new();
    let kappa_used = wave_drag.unwrap_or(kappa.unwrap_or(volar_aero::compress::KAPPA_CONVENTIONAL));
    // Each case's mode table (T116), for `--table`.
    let mut tables: Vec<String> = Vec::new();
    // Why a case asked for got no eigenvalues: its stderr lines (after
    // `volar modes: `), in order.
    let mut skipped: Vec<(usize, Vec<String>)> = Vec::new();
    for (k, outcome) in outcomes {
        let cs = match outcome {
            Outcome::System(cs) => cs,
            Outcome::Skipped(lines) => {
                skipped.push((k, lines));
                continue;
            }
        };
        match eigenvalues(
            &cs.system.a,
            cs.parval[ip::VEE],
            refs.bref,
            loaded.length_unit(),
        ) {
            Ok(mut values) => {
                // T1302: --order eispack keeps EISPACK RG's order.
                if eispack {
                    values = rg_ordered(&cs.system.a, values, |v| (v.re, v.im));
                } else {
                    values.sort_by(order);
                }
                let past_near = if karman_tsien {
                    match crate::solve::case_critical_lists(
                        (&loaded.file, &loaded.mesh, path),
                        &cs,
                        kappa_used,
                    ) {
                        Ok(c) => c,
                        Err(msg) => return fail(msg),
                    }
                } else {
                    None
                };
                // T2817: `--cg-margin`; T3126: `--margins`.
                let found = || -> Result<_, String> {
                    use volar_cli::modes_json as of;
                    let margin = cg_margin.then(|| of::cg_margin(&cs)).transpose()?;
                    let mut text = margin.map_or(String::new(), |m| of::cg_margin_text(&cs, m));
                    let mut keys = Vec::new();
                    keys.extend(margin.map(|m| ("cg_margin", of::cg_margin_json(&cs, m))));
                    match sweep {
                        Some(range) if table => text += &of::margins_text(&cs, range)?,
                        Some(range) => keys.push(("margins", of::margins_json(&cs, range)?)),
                        None => {}
                    }
                    Ok((text, keys))
                };
                let (margin_text, margin_keys) = match found() {
                    Ok(m) => m,
                    Err(e) => {
                        skipped.push((k, vec![format!("run case {k} of {run_name}: {e}")]));
                        continue;
                    }
                };
                if json || table {
                    match eigenmodes(
                        &cs.system.a,
                        cs.parval[ip::VEE],
                        refs.bref,
                        loaded.length_unit(),
                    ) {
                        Ok(mut modes) => {
                            if eispack {
                                modes =
                                    rg_ordered(&cs.system.a, modes, |m| (m.value.re, m.value.im));
                            } else {
                                modes.sort_by(|a, b| order(&a.value, &b.value));
                            }
                            // T1191: each eigenvalue's condition number.
                            let kappas = if conditions {
                                match volar_dyn::eigen::condition_numbers(&cs.system.a, &modes) {
                                    Ok(c) => Some(c),
                                    Err(e) => {
                                        skipped.push((
                                            k,
                                            vec![format!("run case {k} of {run_name}: {}", e.0)],
                                        ));
                                        continue;
                                    }
                                }
                            } else {
                                None
                            };
                            if table {
                                let infos = mode_infos(&modes, cs.parval[ip::VEE]);
                                let title = run_title(&loaded.run, k);
                                let mut t = match &kappas {
                                    Some(c) => {
                                        mode_summary_with_conditions(k, &title, &modes, &infos, c)
                                    }
                                    None => mode_summary(k, &title, &modes, &infos),
                                };
                                // T1903: a note when no mode is named spiral or
                                // phugoid (the motions couple, as in a banked turn).
                                let missing: Vec<&str> = [
                                    (volar_dyn::ModeName::Phugoid, "phugoid"),
                                    (volar_dyn::ModeName::Spiral, "spiral"),
                                ]
                                .into_iter()
                                .filter(|(n, _)| {
                                    infos.iter().all(|i| {
                                        // T3048: a spiral joined to the roll mode is named.
                                        i.name != *n
                                            && (*n, i.name)
                                                != (
                                                    volar_dyn::ModeName::Spiral,
                                                    volar_dyn::ModeName::RollSpiral,
                                                )
                                    })
                                })
                                .map(|(_, s)| s)
                                .collect();
                                if !missing.is_empty() {
                                    t.push_str(&format!(
                                        "   no mode named {} (see docs/dynamics.md, \"Names in a banked turn\")\n",
                                        missing.join(" or ")
                                    ));
                                }
                                // T3784: two motions that go by one name.
                                for f in
                                    volar_cli::modes_json::same_names(&modes, &infos, &cs.system.a)
                                {
                                    t.push_str(&format!("   {}\n", f.note()));
                                }
                                // T1613: the modes' handling-qualities levels.
                                if let Some(l) = levels {
                                    t.push_str(&levels_text(&modes, &infos, &cs.inputs, l));
                                }
                                t.push_str(&overdamped_lines(&infos, levels.is_some()));
                                if shapes {
                                    t.push_str(&volar_cli::modes_json::shapes_text(
                                        &modes,
                                        &infos,
                                        cs.parval[ip::VEE],
                                    ));
                                }
                                if closed_forms {
                                    t.push_str(&volar_cli::modes_json::closed_forms_text(
                                        &modes,
                                        &infos,
                                        &cs.system.a,
                                        cs.parval[ip::PHI],
                                    ));
                                }
                                // T2753: what the rate terms moved.
                                if let Some(b) =
                                    volar_cli::modes_json::without_rate_terms(&cs, &modes)
                                {
                                    t.push_str(&volar_cli::modes_json::rate_terms_text(
                                        &modes, &infos, &b,
                                    ));
                                }
                                if about_cg {
                                    t.push_str(
                                        "   the air's apparent inertia is about the CG (AVL's is about the file's origin)\n",
                                    );
                                }
                                t.push_str(&margin_text);
                                // T1299: with --polars, a footer naming the side
                                // file and the strips clamped at the trimmed state
                                // (and, T1506, those past the critical Mach).
                                if let Some(side) = polars {
                                    let past = past_near.as_ref().map(|(past, _)| past.len());
                                    t.push_str(&polars_footer(side, cs.clamped.as_ref(), past));
                                }
                                tables.push(t);
                            } else {
                                let opts = volar_cli::modes_json::CaseOptions {
                                    eispack,
                                    conditions,
                                    levels,
                                    mass_sensitivities: mass_sens,
                                    cg_margin,
                                    margins: sweep,
                                    shapes,
                                    closed_forms,
                                };
                                let v = match volar_cli::modes_json::modes_value(
                                    &cs,
                                    &modes,
                                    kappas.as_deref(),
                                    &opts,
                                ) {
                                    Ok(v) => v,
                                    Err(e) => {
                                        skipped.push((
                                            k,
                                            vec![format!("run case {k} of {run_name}: {e}")],
                                        ));
                                        continue;
                                    }
                                };
                                let infos = mode_infos(&modes, cs.parval[ip::VEE]);
                                let same =
                                    volar_cli::modes_json::same_names(&modes, &infos, &cs.system.a);
                                let limits = match closed_forms {
                                    true => volar_cli::modes_json::closed_form_limits(
                                        &modes,
                                        &infos,
                                        cs.parval[ip::PHI],
                                    ),
                                    false => Vec::new(),
                                };
                                vectors.push((v, (same, limits)));
                            }
                        }
                        Err(e) => {
                            skipped.push((k, vec![format!("run case {k} of {run_name}: {}", e.0)]));
                            continue;
                        }
                    }
                }
                runs.push((k, values));
                margins.push(margin_keys);
                // T1485: with the trimmed case's Reynolds number range.
                clamps.push(cs.clamped.clone().map(|c| (c, cs.re_range.clone())));
                cdws.push(cs.cdw);
                let state = [
                    volar_cli::modes_json::state_json(&cs),
                    volar_cli::modes_json::parameters_json(&cs),
                    volar_cli::modes_json::motion_json(&cs),
                ];
                states.push((state, cs.zero(), cs.inertia_note()));
                systems.push(cs.system);
                critical.push(past_near);
            }
            Err(e) => {
                skipped.push((k, vec![format!("run case {k} of {run_name}: {}", e.0)]));
            }
        }
    }
    let failed = !skipped.is_empty();
    let swept = polars.filter(|p| side_swept(p));
    // The files hold AVL's bytes: a Latin-1 file's names as Latin-1 (T3191).
    let latin1 = crate::check::is_latin1(path);
    let eig_text = volar_io::text::with_latin1_widths(latin1, || {
        swept_eig_text(&eig_file(&loaded.file.header.title, &runs), swept)
    });
    if let Some(eig) = eig
        && let Err(e) =
            volar_cli::output::write_file(eig, crate::check::file_text(&eig_text, latin1), true)
    {
        return fail(format!("can't write {}: {e}", eig.display()));
    }
    if let Some(locus) = locus
        && let Err(e) = volar_cli::output::write_file(
            locus,
            locus_csv(&runs, (approximate, rate_terms, about_cg)),
            true,
        )
    {
        return fail(format!("can't write {}: {e}", locus.display()));
    }
    let controls = loaded.file.control_name_bytes();
    if let Some(system) = system {
        let blocks = runs.iter().zip(&systems);
        let text: Vec<u8> = blocks
            .flat_map(|((k, _), s)| {
                let text = system_block((runs.len() > 1).then_some(*k), s, &controls);
                crate::check::file_text(&text, latin1)
            })
            .collect();
        if let Err(e) = volar_cli::output::write_file(system, text, true) {
            return fail(format!("can't write {}: {e}", system.display()));
        }
    }
    let out = if json {
        let cases: Vec<serde_json::Value> = runs
            .iter()
            .zip(states)
            .zip(vectors)
            .zip(clamps)
            .zip(critical)
            .zip(cdws)
            .zip(margins)
            .zip(&systems)
            .map(
                |(
                    (((((((k, values), ([state, parameters, motion], zero, inertia)), (modes, (same, limits))), clamped), critical), cdw), margin_keys),
                    matrices,
                )| {
                    let eig: Vec<serde_json::Value> = values
                        .iter()
                        .map(|e| serde_json::json!({"re": number(e.re), "im": number(e.im)}))
                        .collect();
                    let mut c = serde_json::json!(
                        {"case": k, "state": state, "parameters": parameters, "motion": motion, "eigenvalues": eig, "modes": modes}
                    );
                    add_zero_json(&mut c, &zero);
                    add_inertia_json(&mut c, inertia);
                    volar_cli::modes_json::add_same_names(&mut c, &same);
                    volar_cli::modes_json::add_closed_form_limits(&mut c, &limits);
                    if let Some((clamps, re_range)) = clamped {
                        add_state_json(&mut c, &clamps, &re_range);
                    }
                    // T1385: with --karman-tsien, the strips past Korn's
                    // critical Mach and near it.
                    if let Some((past, near)) = critical {
                        c["critical_mach_strips"] = serde_json::json!(past);
                        c["near_critical_strips"] = serde_json::json!(near);
                    }
                    // T1418: with --wave-drag, its share of CD.
                    if let Some(cdw) = cdw {
                        c["cdw"] = number(cdw);
                    }
                    // T2817, T3126: with --cg-margin and --margins.
                    for (key, value) in margin_keys {
                        c[key] = value;
                    }
                    // T2986: with --design, every design variable's value.
                    if !targets.designs.is_empty() {
                        c["designs"] = loaded.designs_json();
                    }
                    volar_cli::force_options::add_json(&mut c, loaded.forces);
                    // T2767: with --system, its matrices.
                    if system.is_some() {
                        c["matrices"] = volar_cli::modes_json::matrices_json(
                            matrices,
                            &loaded.file.control_names(),
                        );
                    }
                    c
                },
            )
            .collect();
        let skipped: Vec<serde_json::Value> = skipped
            .iter()
            .map(|(k, lines)| serde_json::json!({"case": k, "message": lines[0]}))
            .collect();
        let mut v = serde_json::json!({
            "file": name,
            "run": run_name,
            "cases": cases,
            "skipped": skipped,
            "system": if approximate { "approximate" } else { "full" },
        });
        if rate_terms {
            v["rate_terms"] = serde_json::Value::Bool(true);
        }
        if about_cg {
            v["apparent_about_cg"] = serde_json::Value::Bool(true);
        }
        if fresh {
            v["fresh"] = serde_json::Value::Bool(true);
        }
        if no_apparent_mass {
            v["no_apparent_mass"] = serde_json::Value::Bool(true);
        }
        // T3758: where wake cores move the neutral point.
        if let Some(m) = &moved {
            v["moved_by_cores"] = m.json();
        }
        // T3967: a wing's panels in different components.
        let splits = (loaded.mesh).split_wings(loaded.file.header.core_used());
        if !splits.is_empty() {
            v["split_wings"] = volar_cli::wake_cores::splits_json(&splits);
        }
        // T4059: an `Sref` or `Bref` of half the wing or of other units.
        let doubts = volar_geom::reference_size::ReferenceDoubt::of_size(&loaded.file);
        if !doubts.is_empty() {
            v["reference_doubts"] = volar_cli::wake_cores::doubts_json(&doubts);
        }
        // T1914: the category and class the levels are for, as the option names them.
        if let Some(l) = levels {
            v["levels"] = volar_cli::modes_json::levels_json(l);
        }
        match lag {
            LagModel::X => {}
            LagModel::Along => v["lag"] = serde_json::Value::String("along".into()),
            LagModel::Named(names) => {
                v["lag"] = serde_json::Value::String("pairs".into());
                v["lag_pairs"] = serde_json::json!(names);
            }
        }
        if let Some(p) = polars {
            add_side_json(&mut v, p);
        }
        // T1350: the tables read with the Karman-Tsien rule.
        if karman_tsien {
            v["karman_tsien"] = serde_json::Value::Bool(true);
        }
        // T1355: Lock's wave drag's kappa.
        if let Some(k) = wave_drag {
            v["wave_drag"] = crate::solve::number(k);
        }
        format!("{v}\n")
    } else if table {
        print_skipped(&skipped, system);
        tables.join("\n")
    } else {
        print_skipped(&skipped, system);
        eig_text
    };
    // T1481: a table solved with swept polars names the sweep first, as
    // the listings of T1461 do (T2631: the eigenvalue text names it in the
    // header line AVL leaves blank).
    let out = match swept {
        Some(p) if table => volar_cli::strip_polars::swept_header(p) + &out,
        _ => out,
    };
    // T1522: or into the --output file.
    match crate::solve::emit(&out, output) {
        Ok(()) if !failed => ExitCode::SUCCESS,
        Ok(()) => ExitCode::FAILURE,
        Err(msg) if msg.is_empty() => ExitCode::FAILURE,
        Err(msg) => fail(msg),
    }
}

/// Why each skipped case got no eigenvalues, on stderr. T2772: with
/// `--system FILE`, a case whose trim fails has no matrices in the file,
/// while AVL's `S` prints and writes the system of the state that `EXEC`
/// left (tests/data/modes/plane-sfail-s.sys): a state the case does not
/// ask for.
fn print_skipped(skipped: &[(usize, Vec<String>)], system: Option<&Path>) {
    for (k, lines) in skipped {
        for l in lines {
            volar_cli::tell_line!("volar modes: {l}");
        }
        if let Some(file) = system
            && lines[0].contains("Trim convergence failed")
        {
            volar_cli::tell_line!(
                "volar modes: {} has no matrices of run case {k} (AVL's S command writes those of the state the failed trim left)",
                file.display()
            );
        }
    }
}

/// The eigenvalue text and `--eig`'s file (T1483, T2631): AVL's, naming the side file in its second
/// line when the system was trimmed with swept polars. AVL's reader
/// (EIGINP) skips exactly three header lines whatever they hold and then
/// reads numbers, so the sweep can stand in the one AVL leaves blank
/// (`# `), but not in a line of its own.
fn swept_eig_text(text: &str, swept: Option<&Path>) -> String {
    match swept {
        Some(p) => {
            let header = volar_cli::strip_polars::swept_header(p);
            text.replacen("\n# \n", &format!("\n# {header}"), 1)
        }
        None => text.to_string(),
    }
}

/// The order `volar modes` prints eigenvalues in: by real part, then the
/// positive imaginary part first.
/// `--locus`'s CSV (T1291): `case,sigma,omega`, then one row per
/// eigenvalue that the MODE menu's root-locus plot draws (PLROOT draws
/// those with an imaginary part of at least -1e-4), case by case in the
/// order given; numbers as Rust's shortest round-trip text. T1578: with
/// `--approximate`, `--rate-terms` or `--apparent-about-cg` (T2822) a fourth
/// column `system` names the system the roots are of (`approximate` or
/// `full`, then `+rate-terms` and `+apparent-about-cg`), so that files of
/// several systems can be put together; without them the file has no such
/// column.
// The roots AVL 3.52 plsubs.f PLROOT draws (the plot itself is not ported).
fn locus_csv(
    runs: &[(usize, Vec<Eigenvalue>)],
    (approximate, rate_terms, about_cg): (bool, bool, bool),
) -> String {
    use volar_io::text::csv_number;
    let (mut head, mut system) = ("", String::new());
    if approximate || rate_terms || about_cg {
        head = ",system";
        system = if approximate { ",approximate" } else { ",full" }.to_string();
        if rate_terms {
            system += "+rate-terms";
        }
        if about_cg {
            system += "+apparent-about-cg";
        }
    }
    let mut s = format!("case,sigma,omega{head}\n");
    for (k, values) in runs {
        for v in values.iter().filter(|v| v.im >= -1.0e-4) {
            s.push_str(&format!(
                "{k},{},{}{system}\n",
                csv_number(v.re),
                csv_number(v.im)
            ));
        }
    }
    s
}

/// One case's block of the `--system` file (T2767): what the MODE menu's
/// `S` command writes to its file (`volar_dyn::listing::sys_text`), and
/// with several cases (`case`, from 1) its ` Run case  N...` line first.
// The case line is AVL 3.52 amode.f MODE's (command S).
fn system_block(
    case: Option<usize>,
    system: &volar_dyn::sysmat::StateSpace,
    controls: &[&[u8]],
) -> String {
    let head = case.map_or(String::new(), |k| format!(" Run case{k:3}...\n"));
    head + &volar_dyn::listing::sys_text(&system.a, &system.b, controls)
}

/// T2746: the number a roll, spiral or phugoid mode's MIL-F-8785C level is
/// judged by: the time constant of a decaying roll mode, a spiral's time to
/// double, a phugoid's damping ratio and, growing, its time to double, and
/// (T3048) a joined roll and spiral's damping ratio times frequency.
fn judged_number(info: &volar_dyn::names::ModeInfo) -> String {
    use volar_dyn::ModeName as M;
    let double = info
        .time_to_double
        .map(|t| format!("time to double {t:.4e} s"));
    match info.name {
        M::Roll => info.time_to_half.map_or_else(
            || "no time constant (it does not decay)".into(),
            |t| format!("time constant {:.4e} s", t / std::f64::consts::LN_2),
        ),
        M::Spiral => double.unwrap_or_else(|| "no time to double (it does not grow)".into()),
        M::RollSpiral => format!(
            "damping times frequency {:.4e} rad/s",
            info.damping_ratio * info.natural_frequency
        ),
        _ => {
            let zeta = format!("damping ratio {:.4e}", info.damping_ratio);
            double.map_or_else(|| zeta.clone(), |d| format!("{zeta}, {d}"))
        }
    }
}

/// The level text `--table --levels` adds under a case's table (T1613):
/// the category and class, then one line per named mode (a conjugate pair
/// once, in the table's order) with its level, the short period's also
/// with its CAP, n/alpha and pair level, the Dutch roll's with its
/// `|phi/beta|` and the limits it raised (T2732).
fn levels_text(
    modes: &[Mode],
    infos: &[volar_dyn::names::ModeInfo],
    inputs: &volar_dyn::sysmat::SysInputs,
    levels: Levels,
) -> String {
    let hq = Hq::of(inputs, levels);
    let class = serde_json::to_value(levels.1).expect("a class serializes");
    let mut out = format!(
        "   MIL-F-8785C levels, category {:?}, class {}:\n",
        levels.0,
        class.as_str().unwrap_or("?")
    );
    for (m, info) in modes.iter().zip(infos) {
        if m.value.im < 0.0 {
            continue;
        }
        let name = info.name.label();
        // T2236: with what the level means, in the sweep summary's words.
        let level = level_words(hq.level(info));
        // T1990: the requirement the level was judged by, at the end.
        let req = volar_dyn::hq::requirement(info.name);
        if info.name == volar_dyn::ModeName::ShortPeriod {
            let (cap, pair) = hq.short_period(infos);
            out.push_str(&format!(
                "   {name:<14}  level {level}; CAP {cap:.4e} (rad/s)^2/g, n/alpha {:.4e} g/rad, pair level {}{} (level by {req})\n",
                hq.n_alpha,
                level_words(pair),
                overdamped_note(infos)
            ));
        } else if let Some(ratio) = info.roll_sideslip {
            // T2732: the footnote's ratio, and what it raised.
            let w = info.natural_frequency;
            let rise = volar_dyn::hq::dutch_roll_product_rise(w, ratio);
            let product = volar_dyn::hq::omega2_phi_beta(w, ratio);
            // T2743: the product on every line, also where it raises nothing.
            let raised = if rise[0] > 0.0 {
                format!(
                    "over 20 raises the damping times frequency limits of Levels 1, 2 and 3 by {:.4e}, {:.4e} and {:.4e} rad/s",
                    rise[0], rise[1], rise[2]
                )
            } else {
                "up to 20 raises no limit".to_string()
            };
            out.push_str(&format!(
                "   {name:<14}  level {level}; |phi/beta| {ratio:.4e}, omega^2 |phi/beta| {product:.4e} (rad/s)^2 {raised} (level by {req})\n"
            ));
        } else {
            let judged = judged_number(info);
            out.push_str(&format!(
                "   {name:<14}  level {level}; {judged} (level by {req})\n"
            ));
        }
    }
    out
}

/// T2756: what the short period's line adds after the pair level when the
/// short period of `infos` is two real roots: that they are judged as one
/// motion and its frequency and damping ratio, or that one of them grows.
/// Empty for an oscillation.
fn overdamped_note(infos: &[volar_dyn::names::ModeInfo]) -> String {
    let name = volar_dyn::ModeName::ShortPeriod;
    match volar_cli::modes_json::overdamped_pair(infos, name) {
        None => String::new(),
        Some(pair) if pair.0.is_nan() => {
            ", one of its two real roots grows (past the maneuver point): no frequency".into()
        }
        Some((0.0, _)) => ", one of its two real roots is zero: no frequency".into(),
        Some(pair) => format!(", its two real roots judged {}", one_motion(pair, name)),
    }
}

/// The lines under the modes table for each mode that is two real roots:
/// T3026: the short period, unless its line in the `levels` block says it
/// ([`overdamped_note`]), and T3370: the Dutch roll.
fn overdamped_lines(infos: &[volar_dyn::names::ModeInfo], levels: bool) -> String {
    use volar_dyn::ModeName::ShortPeriod;
    (volar_cli::modes_json::OVERDAMPED.into_iter())
        .filter(|&name| !(levels && name == ShortPeriod))
        .filter_map(|name| {
            let pair = volar_cli::modes_json::overdamped_pair(infos, name)?;
            let motion = one_motion(pair, name);
            Some(format!("   {}: two real roots, {motion}\n", name.label()))
        })
        .collect()
}

/// T3026: a mode `name` of two real roots as one motion of frequency `w` and
/// damping ratio `zeta`, or that one of them grows or is zero. Only a short
/// period's root grows past the maneuver point.
fn one_motion((w, zeta): (f64, f64), name: volar_dyn::ModeName) -> String {
    if w.is_nan() {
        let why = match name {
            volar_dyn::ModeName::ShortPeriod => " (past the maneuver point)",
            _ => "",
        };
        return format!("one of which grows{why}: no frequency");
    }
    if w == 0.0 {
        return "one of which is zero: no frequency".into();
    }
    format!("as one motion: frequency {w:.4e} rad/s, damping ratio {zeta:.4e}")
}

/// T2236: a level and its meaning, `2 (acceptable)` or `worse (worse than
/// Level 3)`, with [`volar_aero::sweep::LEVEL_WORDS`].
fn level_words(l: volar_dyn::hq::Level) -> String {
    use volar_dyn::hq::Level;
    let k = match l {
        Level::One => 0,
        Level::Two => 1,
        Level::Three => 2,
        Level::Worse => 3,
    };
    format!("{} ({})", level_text(l), volar_aero::sweep::LEVEL_WORDS[k])
}

/// A level as the table writes it: `1`, `2`, `3` or `worse`.
fn level_text(l: volar_dyn::hq::Level) -> &'static str {
    use volar_dyn::hq::Level;
    match l {
        Level::One => "1",
        Level::Two => "2",
        Level::Three => "3",
        Level::Worse => "worse",
    }
}

/// Run case `k`'s (from 1) title, trimmed, or `-unnamed-`.
fn run_title(run: &RunFile, k: usize) -> String {
    match run {
        RunFile::Read { tables, .. } => tables
            .titles
            .get(k - 1)
            .cloned()
            .flatten()
            .map_or_else(|| "-unnamed-".to_string(), |t| t.trim().to_string()),
        _ => "-unnamed-".to_string(),
    }
}

/// `volar modes --animate DIR` (task T1014): the frames of every mode of
/// the one run case in `case` (`volar_aero::mode_animation`: trimmed from a
/// fresh session with MODE's 10 iterations, frames at the MODE menu's
/// default `T` settings), each written as
/// `volar_dyn::animation::frames_csv` into `DIR/NAME_mode<k>.csv` (k from
/// 1, in the eigenmodes' order), `DIR` made if missing; stdout lists each
/// file and its mode's name (`mode_infos`).
///
/// `times` (task T943) are the movie's frame step and length, the MODE
/// menu's `T` values `DTMOVIE` and `TMOVIE`; settings that give no frames
/// are refused before any work with `FrameError`'s text. `designs` (task
/// T3030) are the design variables' values by name.
pub fn animate(
    path: &Path,
    (case, run_path, designs): (CaseArg, Option<&Path>, &[(String, f64)]),
    (dir, force): (&Path, bool),
    quiet: bool,
    (dt_frame, movie_time): (f64, f64),
) -> ExitCode {
    let fail = |msg: String| {
        volar_cli::tell_line!("volar modes: {msg}");
        ExitCode::FAILURE
    };
    let mut session = volar_dyn::modemenu::ModeSession::default();
    session.time.settings.dt_frame = dt_frame;
    session.time.settings.movie_time = movie_time;
    if let Err(e) = volar_dyn::modetime::movie_frames(&session.time.settings) {
        return fail(format!(
            "--dt-frame {dt_frame}, --movie-time {movie_time}: {e}"
        ));
    }
    let loaded = match load_with_run(path, run_path, quiet, "modes") {
        Ok(l) => l,
        Err(code) => return code,
    };
    left_out_notes(Path::new(&loaded.run_name), &loaded.file, &case, &[], quiet);
    let run_name = loaded.run_name.clone();
    let n = match &loaded.run {
        RunFile::Read { tables, .. } => tables.nrun,
        _ => 0,
    };
    let wanted = match wanted_cases(case, n, &run_name) {
        Ok(w) => w,
        Err(msg) => return fail(msg),
    };
    let [k] = wanted[..] else {
        return fail(format!(
            "--animate writes the modes of one run case: give --case N ({run_name} has {n} run case{})",
            if n == 1 { "" } else { "s" }
        ));
    };
    let deldes = match crate::polars::design_values(&loaded.file, path, designs) {
        Ok(d) => d,
        Err(msg) => return fail(msg),
    };
    let (run, header) = (&loaded.run, &loaded.file.header);
    let c = volar_aero::exec::case_constraints(run, header, loaded.mesh.n_controls, k - 1);
    if let Ok(c) = &c
        && let Some(why) = volar_cli::modes_json::held_twice(&loaded.file, &c.icon)
    {
        return fail(format!("run case {k} of {run_name}: {why}"));
    }
    let anim = match volar_aero::mode_animation(
        &mut volar_aero::Session::new(),
        &loaded.file,
        &loaded.mesh,
        &loaded.run,
        (k - 1, &deldes),
        loaded.unitl,
        &session,
    ) {
        Ok(a) => a,
        Err(e) => {
            let why = c.map_or_else(
                |_| String::new(),
                |c| volar_cli::modes_json::trim_reason(&loaded.file, &c.icon),
            );
            let e = e.to_string();
            return fail(format!("run case {k} of {run_name}: {}{why}", e.trim_end()));
        }
    };
    let stem = path
        .file_stem()
        .map_or_else(|| "modes".into(), |s| s.to_string_lossy().into_owned());
    let mut listing = String::new();
    let files: Vec<_> = (1..=anim.frames.len())
        .map(|m| dir.join(format!("{stem}_mode{m}.csv")))
        .collect();
    // T2972: one that exists refuses them all.
    for file in &files {
        if let Some(msg) = crate::solve::refuse_existing(Some((file, force))) {
            return fail(msg);
        }
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        return fail(format!("can't make {}: {e}", dir.display()));
    }
    for ((file, frames), info) in files.iter().zip(&anim.frames).zip(&anim.infos) {
        if let Err(e) =
            volar_cli::output::write_file(file, volar_dyn::animation::frames_csv(frames), true)
        {
            return fail(format!("can't write {}: {e}", file.display()));
        }
        listing.push_str(&format!("{}  {}\n", file.display(), info.name.label()));
    }
    let _ = volar_cli::output::out().write_all(listing.as_bytes());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod judged_tests {
    use super::judged_number;
    use volar_dyn::ModeName as M;
    use volar_dyn::names::ModeInfo;

    /// T2746: the cases no sample has: a growing roll mode and phugoid.
    #[test]
    fn numbers_a_level_is_judged_by() {
        let info = |name, zeta, half, double| ModeInfo {
            name,
            natural_frequency: 0.5,
            damping_ratio: zeta,
            period: None,
            time_to_half: half,
            time_to_double: double,
            roll_sideslip: None,
        };
        let ln2 = std::f64::consts::LN_2;
        for (i, want) in [
            (
                info(M::Roll, 1.0, Some(ln2 * 0.25), None),
                "time constant 2.5000e-1 s",
            ),
            (
                info(M::Roll, -1.0, None, Some(3.0)),
                "no time constant (it does not decay)",
            ),
            (
                info(M::Spiral, -1.0, None, Some(12.0)),
                "time to double 1.2000e1 s",
            ),
            (
                info(M::Spiral, 1.0, Some(9.0), None),
                "no time to double (it does not grow)",
            ),
            (
                info(M::Phugoid, 0.04, Some(9.0), None),
                "damping ratio 4.0000e-2",
            ),
            (
                info(M::Phugoid, -0.02, None, Some(55.0)),
                "damping ratio -2.0000e-2, time to double 5.5000e1 s",
            ),
        ] {
            assert_eq!(judged_number(&i), want);
        }
    }

    /// T3086: the short period's words for two real roots, one of them zero.
    #[test]
    fn real_roots_in_words() {
        use super::{one_motion, overdamped_lines, overdamped_note};
        use volar_cli::modes_json::overdamped_pair;
        use volar_dyn::names::{ModeInfo, ModeName};
        let of_name = |name: ModeName, re: f64| ModeInfo {
            name,
            natural_frequency: re.abs(),
            damping_ratio: -re / re.abs(),
            period: None,
            time_to_half: None,
            time_to_double: None,
            roll_sideslip: None,
        };
        let sp = |re: f64| of_name(ModeName::ShortPeriod, re);
        let both = "as one motion: frequency 4.0000e0 rad/s, damping ratio 1.2500e0";
        let judged = format!(", its two real roots judged {both}");
        let zero = "one of which is zero: no frequency";
        let grows = "one of which grows (past the maneuver point): no frequency";
        let of = "one of its two real roots";
        for (a, b, line, note) in [
            (-2.0, -8.0, both, judged),
            (0.0, -1.0, zero, format!(", {of} is zero: no frequency")),
            (-1.0, 0.0, zero, format!(", {of} is zero: no frequency")),
            (0.0, 0.0, zero, format!(", {of} is zero: no frequency")),
            (
                -8.0,
                0.01,
                grows,
                format!(", {of} grows (past the maneuver point): no frequency"),
            ),
        ] {
            let infos = [sp(a), sp(b)];
            let pair = overdamped_pair(&infos, ModeName::ShortPeriod).unwrap();
            assert_eq!(one_motion(pair, ModeName::ShortPeriod), line, "{a} {b}");
            assert_eq!(overdamped_note(&infos), note, "{a} {b}");
            assert_eq!(overdamped_pair(&infos, ModeName::DutchRoll), None);
            let short = format!("   short period: two real roots, {line}\n");
            assert_eq!(overdamped_lines(&infos, false), short);
            assert_eq!(overdamped_lines(&infos, true), "");
            // T3370: a Dutch roll's, with the levels too; it has no maneuver point.
            let halves = [a, b].map(|re| of_name(ModeName::DutchRoll, re));
            let dutch = short
                .replace("short period", "Dutch roll")
                .replace(" (past the maneuver point)", "");
            assert_eq!(overdamped_lines(&halves, false), dutch, "{a} {b}");
            assert_eq!(overdamped_lines(&halves, true), dutch, "{a} {b}");
            assert_eq!(overdamped_note(&halves), "");
            let all = [infos, halves].concat();
            assert_eq!(overdamped_lines(&all, false), short + &dutch);
        }
        assert_eq!(overdamped_note(&[sp(-1.0)]), "");
        assert_eq!(overdamped_lines(&[sp(-1.0)], false), "");
    }
}
