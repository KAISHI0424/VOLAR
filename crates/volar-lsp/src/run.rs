//! Running a case from the editor (T118, Phase 7 milestone M3): the
//! `volar/run` request solves run case N of an open `.avl` file by running
//! the `volar` program (`volar solve FILE --case N --json --quiet`) on the
//! file as saved, so the answer is exactly what `volar solve --json` prints
//! (schema in `docs/cli-json.md`), with its companion `.run` and `.mass`
//! files and `AFILE`/`BFILE` names resolved as the command resolves them.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::diagnostics::file_text;

/// The request that runs a case.
pub const METHOD: &str = "volar/run";

/// The answer's error when no `volar` program is found.
pub const NO_CLI: &str =
    "can't find the volar program: set VOLAR_CLI, put volar beside volar-lsp, or add it to PATH";

/// The `volar` program the server runs: `VOLAR_CLI` when set, else `volar`
/// beside the server's own executable (the extension bundles both), else
/// the first `volar` on `PATH`.
pub fn cli_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VOLAR_CLI").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let exe = format!("volar{}", std::env::consts::EXE_SUFFIX);
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        let p = dir.join(&exe);
        if p.is_file() {
            return Some(p);
        }
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|d| d.join(&exe))
        .find(|p| p.is_file())
}

/// The `volar/run` answer for run case `case` (from 1) of the `.avl` file
/// at `avl`, run with the program `cli`: `{"schema": 1, "ok", "result",
/// "error", "stale"}`. `ok` is true when `volar solve` succeeds; `result`
/// is its JSON (also when it fails after printing some, as a trim that
/// fails does), `error` its error output (null when empty), and `stale`
/// whether the editor's text differs from the file on disk (`text`), which
/// is what was solved.
pub fn run_case(cli: Option<&Path>, avl: &Path, case: usize, text: &str) -> Value {
    run_case_with(cli, avl, case, text, false)
}

/// [`run_case`], and with `derivatives` (T120) also `volar derivs FILE --case
/// N --json --quiet` once the solve succeeds: its JSON under
/// `"derivatives"` (null when it fails; its error output is then added to
/// `error`), for the results panel's stability-derivative tables.
pub fn run_case_with(
    cli: Option<&Path>,
    avl: &Path,
    case: usize,
    text: &str,
    derivatives: bool,
) -> Value {
    run_case_extra(cli, avl, case, text, derivatives, false)
}

/// [`run_case_with`], and with `modes` (T1629) also `volar modes FILE --case
/// N --json --quiet` once the solve succeeds: its JSON under `"modes"`
/// (null when it fails; its error output is then added to `error`), for
/// the results panel's eigenvalue table. Like the command, it trims every
/// run case before N in order, as AVL's session does before its MODE menu.
pub fn run_case_extra(
    cli: Option<&Path>,
    avl: &Path,
    case: usize,
    text: &str,
    derivatives: bool,
    modes: bool,
) -> Value {
    run_case_opts(
        cli,
        avl,
        case,
        text,
        RunOptions {
            derivatives,
            modes,
            ..RunOptions::default()
        },
    )
}

/// What a `volar/run` request asks for besides the solve.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunOptions {
    /// Also `volar derivs --json` (T120).
    pub derivatives: bool,
    /// Also `volar modes --json` (T1629); with a trim, `volar modes` takes
    /// the same targets (T1663).
    pub modes: bool,
    /// T3298: the modes with `--fresh`, each case from a session of its own,
    /// where another case has spoiled the session (T3297); of no use with
    /// `section_polars`, whose modes are always found so.
    pub fresh: bool,
    /// T1691: the solve (or trim) with `--elements`, so each strip of the
    /// answer has its vortices' Delta Cp under `"dcp"`.
    pub elements: bool,
    /// T2694: with `elements`, each vortex's force too (`--elements=force`),
    /// under each strip's `"force"`; it solves for them again, so only when
    /// the 3D view shows them.
    pub forces: bool,
    /// T3250: with `elements`, also where the flow through each vortex's
    /// control point comes from (`--elements=normalwash`), under each
    /// strip's `"normalwash"`; only when asked for, since it is a number per
    /// surface for each vortex.
    pub downwash: bool,
    /// T3647: with `elements`, also the pressure on both sides of each
    /// vortex's panel (`--elements=pressure`), under each strip's `"pressure"`.
    pub pressures: bool,
    /// T1630: trim alpha to this CL instead of the run case's alpha
    /// constraint: `volar trim FILE --case N --json --quiet --cl X` takes the
    /// solve's place (the same JSON, with the Newton steps under `trim`), and
    /// the derivatives are `volar derivs` at the trimmed state (`--alpha` and
    /// every `--control` the trim gave, so the same state bit for bit).
    pub trim_cl: Option<f64>,
    /// T1648: trim for level flight at this velocity instead (`volar trim
    /// --velocity V`, the CL from the run case's mass, gravity and density);
    /// not with `trim_cl`.
    pub trim_velocity: Option<f64>,
    /// T3895: trim for a pull-up from level flight with the lift at this many
    /// times the weight (`volar trim --load-factor N`), at `trim_velocity` or
    /// the run case's speed; not with `trim_cl`, nor with `modes`: a pull-up
    /// is no steady flight, which the modes are about.
    pub trim_load_factor: Option<f64>,
    /// T1648: controls to trim to zero moment (`--cm-zero`, `--roll-zero`,
    /// `--yaw-zero`), with or without a CL or velocity target.
    pub zero_moments: ZeroMoments,
    /// T3316: the center of gravity's x, in the `.avl` file's lengths,
    /// instead of the run case's (`volar trim --cg X`), with or without the
    /// targets above; the derivatives, modes and shear curves are there too.
    pub trim_cg: Option<f64>,
    /// T3914: the static margin in percent of Cref to put the center of
    /// gravity at instead (`volar trim --static-margin PERCENT`); all else
    /// the run is asked for takes the place that trim found. Not with
    /// `trim_cg`.
    pub trim_static_margin: Option<f64>,
    /// T1907: a MIL-F-8785C category and class such as `A,IIL` (see
    /// [`levels_ok`]), passed to `volar modes` as `--levels`, so each mode
    /// has its `level` and the short period its `cap`.
    pub levels: Option<String>,
    /// T1890: `--conditions` to `volar modes`, so each mode has its
    /// eigenvalue's `condition` number.
    pub conditions: bool,
    /// T3271: with `modes`, a file for AVL's eigenvalue file of them (`volar
    /// modes --eig FILE --force`: the editor has asked).
    pub eig: Option<String>,
    /// T2827: also `volar solve --convergence`, a second solve with twice
    /// the vortex counts: its estimate of CL's and CDind's mesh error; with
    /// a trim, `volar trim --convergence`, at the trimmed state (T3205); and
    /// `volar trim --trim-convergence`, the case trimmed again there (T3791).
    pub convergence: bool,
    /// T3245: also `volar trim --whole-angles` (with a trim's targets): the
    /// case trimmed again with the controls turned by their whole angles.
    /// It takes no section polars.
    pub whole_angles: bool,
    /// T2671: also `volar shear --torsion --json`, the shear force and the
    /// bending and torsional moments along each surface (AVL's VM listing),
    /// with a trim's targets (T3201).
    pub shear: bool,
    /// T2676: the solve (or trim) with `--critical-mach`, so each strip of
    /// the answer has its critical Mach number under `"mcr"`.
    pub critical_mach: bool,
    /// T2944: with `critical_mach`, Korn's technology factor for those
    /// numbers (`--kappa`), positive and finite; `None`: the command's own.
    pub technology_factor: Option<f64>,
    /// T3002: with the section polars of NAME.polars beside the `.avl` file,
    /// if there is one: every command gets `--polars`, the file as saved.
    pub section_polars: bool,
    /// T3643: with `section_polars` and their file, also `volar solve
    /// --decamber` (or `trim`, with a trim's targets): the state with its
    /// strips decambered onto the polars, and which of them stall. Where a
    /// strip's polar ends too early for its angle, with the polars carried on
    /// to 90 degrees (`--extend-polars` too, T3658), and `madeUpPolars` says
    /// from which angles they are made up.
    pub decamber: bool,
    /// T3179: AVL's force options of OPER's `O` menu, names of
    /// [`FORCE_OPTIONS`]: `--NAME` to every command but the `--convergence`
    /// solve, which takes none.
    pub force_options: Vec<String>,
    /// T1639: the text of the companion `.run` file's open editor. When it
    /// differs from the file on disk, every command reads it from a
    /// temporary copy beside the files (`--run`, removed after the run) and
    /// the answer is stale.
    pub run_text: Option<String>,
    /// T1671: the text of the companion `.mass` file's open editor, read as
    /// `run_text` is (`--mass COPY`, the answer stale when it differs).
    pub mass_text: Option<String>,
    /// T2961: the `.run` file of another `.avl` file whose run cases this
    /// one flies, having none of its own (`--run FILE`); `run_text` is then
    /// that file's editor.
    pub run_file: Option<PathBuf>,
    /// T2961: that other file's `.mass` file, for the same (`--mass FILE`).
    pub mass_file: Option<PathBuf>,
}

/// T1907: whether `s` is a category and class `volar modes --levels` takes:
/// `A`, `B` or `C`, a comma, then `I`, `IIL`, `IIC`, `III` or `IV` (upper
/// case, no spaces).
pub fn levels_ok(s: &str) -> bool {
    matches!(
        s.split_once(','),
        Some(("A" | "B" | "C", "I" | "IIL" | "IIC" | "III" | "IV"))
    )
}

/// The `levels` of a request's `params`: `Some(None)` without them, `None` for
/// what [`levels_ok`] refuses.
pub fn levels_param(params: &Value) -> Option<Option<String>> {
    match params.get("levels") {
        None => Some(None),
        Some(v) => (v.as_str().filter(|s| levels_ok(s))).map(|s| Some(s.to_string())),
    }
}

/// The controls a trim drives to zero pitching, rolling and yawing moment
/// (T1648), by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZeroMoments {
    /// Controls trimmed to zero Cm (`--cm-zero`).
    pub cm: Vec<String>,
    /// Controls trimmed to zero Cl (`--roll-zero`).
    pub roll: Vec<String>,
    /// Controls trimmed to zero Cn (`--yaw-zero`).
    pub yaw: Vec<String>,
}

impl RunOptions {
    /// T3316: `--cg=X`, when the center of gravity is asked for.
    fn cg_arg(&self) -> Option<String> {
        self.trim_cg.map(|x| format!("--cg={x}"))
    }

    /// The `volar trim` arguments these options ask for, or `None` when the
    /// run is a plain solve.
    pub fn trim_args(&self) -> Option<Vec<String>> {
        let mut args = Vec::new();
        if let Some(cl) = self.trim_cl {
            args.extend(["--cl".to_string(), format!("{cl}")]);
        }
        if let Some(v) = self.trim_velocity {
            args.extend(["--velocity".to_string(), format!("{v}")]);
        }
        // A negative number needs the `=`.
        args.extend(self.trim_load_factor.map(|n| format!("--load-factor={n}")));
        let z = &self.zero_moments;
        for (flag, names) in [
            ("--cm-zero", &z.cm),
            ("--roll-zero", &z.roll),
            ("--yaw-zero", &z.yaw),
        ] {
            for n in names {
                args.extend([flag.to_string(), n.clone()]);
            }
        }
        args.extend(self.cg_arg());
        args.extend((self.trim_static_margin).map(|m| format!("--static-margin={m}")));
        (!args.is_empty()).then_some(args)
    }
}

/// T3778: whether the listed slopes of `CDff` and `e` of the saved file `avl`
/// are off (both symmetry planes are on, T3129), so that `volar derivs` takes
/// `--trefftz-slopes`.
fn slopes_are_off(avl: &Path) -> bool {
    let bytes = std::fs::read(avl).unwrap_or_default();
    volar_io::avl::parse_avl(&file_text(&bytes))
        .is_ok_and(|file| volar_geom::input::BothPlanes::of(&file).is_some())
}

/// T3945: whether run case `case` of the run file that `args` name with `--run`
/// (else the companion of the saved file `avl`) has the speed and the weight, its
/// own or the mass file's, that `volar derivs --per-g` takes; a `speed` stands in
/// for the case's own (T3946).
fn has_pull_up(avl: &Path, args: &[String], case: usize, speed: Option<f64>) -> bool {
    let of = |ext: &str| {
        let flag = args.iter().position(|a| *a == format!("--{ext}"));
        let named = flag.and_then(|k| args.get(k + 1)).map(PathBuf::from);
        named.unwrap_or_else(|| volar_io::case::companion_path(avl, ext))
    };
    let Ok(files) = volar_io::case::load_with(avl, &of("mass"), &of("run")) else {
        return false;
    };
    let volar_io::case::RunFile::Read { tables, .. } = &files.run else {
        return false;
    };
    let mass = volar_io::run::mass::MassValues::from_file(files.mass.as_ref());
    (1..=tables.nrun).contains(&case) && {
        let mut own = volar_io::run::pull_up::PullUp::of(tables, case, &mass);
        own.velocity = speed.unwrap_or(own.velocity);
        own.lacks().is_none()
    }
}

/// [`run_case_extra`] with a CL target (T1630): see [`RunOptions`].
pub fn run_case_opts(
    cli: Option<&Path>,
    avl: &Path,
    case: usize,
    text: &str,
    mut opts: RunOptions,
) -> Value {
    let mut trim = opts.trim_args();
    let mut errors = Vec::new();
    // T1639: an unsaved `.run` editor, read from a temporary copy (T1671:
    // and an unsaved `.mass` editor the same way).
    let mut unsaved = Vec::new();
    let mut run_args = Vec::new();
    let mut from = Vec::new();
    for (text, file, ext) in [
        (&opts.run_text, &opts.run_file, "run"),
        (&opts.mass_text, &opts.mass_file, "mass"),
    ] {
        let saved = file
            .clone()
            .unwrap_or_else(|| volar_io::case::companion_path(avl, ext));
        let copy = match text.as_deref().map(|t| Unsaved::of(avl, &saved, t, ext)) {
            Some(Ok(copy)) => copy,
            Some(Err(e)) => {
                errors.push(format!("can't copy the unsaved .{ext} file: {e}"));
                None
            }
            None => None,
        };
        // T2961: another file's is named even as saved.
        if let Some(f) = file {
            from.push(f.file_name().unwrap_or_default().to_string_lossy());
            if copy.is_none() {
                run_args.extend([format!("--{ext}"), f.to_string_lossy().into_owned()]);
            }
        }
        if let Some(u) = copy {
            run_args.extend(u.args());
            unsaved.push(u);
        }
    }
    // T3179: `volar solve --convergence` refuses the force options.
    let mut mesh_args = run_args.clone();
    let polars = opts.section_polars.then(|| polars_args(avl)).flatten();
    // T3617: the mesh check takes the polars too.
    mesh_args.extend(polars.clone());
    let decamber = opts.decamber && polars.is_some();
    run_args.extend(polars);
    run_args.extend(force_args(&opts.force_options));
    let mut solve_args = run_args.clone();
    if opts.elements {
        let names: Vec<&str> = [
            (opts.forces, "force"),
            (opts.downwash, "normalwash"),
            (opts.pressures, "pressure"),
        ]
        .into_iter()
        .filter_map(|(asked, name)| asked.then_some(name))
        .collect();
        let values = if names.is_empty() { "" } else { "=" };
        solve_args.push(format!("--elements{values}{}", names.join(",")));
    }
    if opts.critical_mach {
        solve_args.push("--critical-mach".to_string());
        if let Some(k) = opts.technology_factor {
            solve_args.push(format!("--kappa={k}"));
        }
    }
    // T3596: not the saved file in the place of an editor that can't be copied.
    let mut answer = if errors.is_empty() {
        solve_case(cli, avl, case, text, trim.as_deref(), &solve_args)
    } else {
        failure(std::mem::take(&mut errors).join("\n"), false)
    };
    if solve_args.iter().any(|a| a.starts_with("--polars")) && answer["result"].is_object() {
        let command = if trim.is_some() { "trim" } else { "solve" };
        let said = with_polar_warnings(command, avl, answer["error"].as_str().unwrap_or(""));
        answer["error"] = if said.is_empty() {
            Value::Null
        } else {
            json!(said)
        };
    }
    // T3914: the rest at the place the trim put the center of gravity at.
    let found = answer["result"]["cases"][0]["reference"]["xyz"][0].as_f64();
    if let (Some(_), Some(x)) = (opts.trim_static_margin, found) {
        opts.trim_cg = Some(x);
        opts.trim_static_margin = None;
        trim = opts.trim_args();
    }
    // T3245, T3618: the whole angles take the polars and the force options.
    let mut whole_args = run_args.clone();
    whole_args.extend(trim.clone().unwrap_or_default());
    whole_args.push("--whole-angles".to_string());
    // T3201: the curves of the trimmed state, from the trim's targets.
    let mut shear_args = run_args.clone();
    shear_args.extend(trim.clone().unwrap_or_default());
    shear_args.push("--torsion".to_string());
    // T3643: the same state with its strips on their polars.
    let mut decamber_args = run_args.clone();
    decamber_args.extend(trim.clone().unwrap_or_default());
    decamber_args.push("--decamber".to_string());
    // T3205: and the mesh error at that state.
    let mesh_command = if trim.is_some() { "trim" } else { "solve" };
    mesh_args.extend(trim.clone().unwrap_or_default());
    mesh_args.push("--convergence".to_string());
    // T3791: and what the targets move, trimmed again on the finer mesh.
    let again_args = [&mesh_args[..], &["--trim-convergence".to_string()]].concat();
    if opts.pressures {
        leave_out_pressure_notes(&mut answer);
    }
    if !unsaved.is_empty() {
        answer["stale"] = json!(true);
    }
    if !from.is_empty() {
        answer["casesFrom"] = json!(from.join(" and "));
    }
    // The state the trim reached, for the derivatives (T1662: the trim's
    // JSON in a file of its own for `volar derivs --state-from`, removed
    // when this function returns).
    let mut derivatives = opts.derivatives;
    let state = match trim {
        Some(_) if opts.derivatives && answer["ok"] == json!(true) => {
            match StateFile::new(&answer["result"]) {
                Ok(f) => Some(f),
                Err(e) => {
                    errors.push(format!("volar derivs: can't write the trimmed state: {e}"));
                    // T3596: not those of the state before the trim.
                    derivatives = false;
                    None
                }
            }
        }
        _ => None,
    };
    let mut at_state = run_args.clone();
    at_state.extend(state.as_ref().map(StateFile::args).unwrap_or_default());
    // T3316: the state file holds no center of gravity.
    at_state.extend(opts.cg_arg());
    // T1663: `volar modes` takes the trim's targets itself.
    let mut modes_args = run_args.clone();
    modes_args.extend(trim.clone().unwrap_or_default());
    // T3153: the editor's folded table of how far each derivative can change.
    let mut margin_args = modes_args.clone();
    margin_args.extend(fresh_arg(opts.fresh, &margin_args));
    // T2821: the line under the editor's modes table.
    modes_args.push("--cg-margin".to_string());
    // T3781: the editor's folded table of the textbook's formulas.
    modes_args.push("--closed-forms".to_string());
    if let Some(l) = &opts.levels {
        modes_args.push(format!("--levels={l}"));
    }
    if opts.conditions {
        modes_args.push("--conditions".to_string());
    }
    modes_args.extend(fresh_arg(opts.fresh, &modes_args));
    modes_args.extend(eig_args(opts.eig.as_deref()));
    // T3274: the editor's table of what each surface and body adds.
    let mut derivs_args = [&at_state[..], &["--by-surface".to_string()]].concat();
    // T3778: the right slopes of CDff and e, where the listed ones are off.
    if opts.derivatives && slopes_are_off(avl) {
        derivs_args.push("--trefftz-slopes".to_string());
    }
    // T3945: one g more in a pull-up, at the speed of a trim for one (T3946), which
    // the state file does not hold.
    let speed = opts.trim_velocity;
    if opts.derivatives && has_pull_up(avl, &run_args, case, speed) {
        derivs_args.push(speed.map_or("--per-g".to_string(), |v| format!("--per-g={v}")));
    }
    for (asked, command, key, extra) in [
        (opts.derivatives, "derivs", "derivatives", &derivs_args[..]),
        (opts.modes, "modes", "modes", &modes_args[..]),
        (opts.shear, "shear", "shear", &shear_args[..]),
    ] {
        if !asked {
            continue;
        }
        let mut v = Value::Null;
        if answer["ok"] == json!(true)
            && (command != "derivs" || derivatives)
            && let Some(cli) = cli
        {
            match volar_json(cli, command, avl, case, extra) {
                Ok((true, got, _)) => v = got,
                // T3298: `volar modes` says in its JSON why a case has none.
                Ok((false, got, e)) => {
                    errors.push(format!("volar {command}: {}", with_skipped(&e, &got)));
                }
                Err(e) => errors.push(format!("volar {command}: {e}")),
            }
        }
        answer[key] = v;
    }
    if opts.modes {
        answer["margins"] = match cli {
            Some(cli) if answer["modes"]["cases"][0].is_object() => {
                margins(cli, avl, case, &margin_args).unwrap_or_else(|e| {
                    errors.push(e);
                    Value::Null
                })
            }
            _ => Value::Null,
        };
    }
    if opts.convergence {
        let (mut v, mut again) = (Value::Null, Value::Null);
        if answer["ok"] == json!(true)
            && let Some(cli) = cli
        {
            // `volar trim` without a target trims the case to its own.
            let refused = match volar_json(cli, "trim", avl, case, &again_args) {
                Ok((true, got, _)) => {
                    let case = &got["cases"][0];
                    v = case["convergence"].clone();
                    again = case["trim_convergence"].clone();
                    None
                }
                Ok((false, got, e)) => Some(with_skipped(&e, &got)),
                Err(e) => Some(e),
            };
            // A case that has no trim there still has the state's own error.
            if let Some(refused) = refused {
                match volar_json(cli, mesh_command, avl, case, &mesh_args) {
                    Ok((true, got, _)) => {
                        v = got["cases"][0]["convergence"].clone();
                        errors.push(format!("volar trim --trim-convergence: {refused}"));
                    }
                    Ok((false, got, e)) => {
                        let e = with_skipped(&e, &got);
                        errors.push(format!("volar {mesh_command} --convergence: {e}"));
                    }
                    Err(e) => errors.push(format!("volar {mesh_command} --convergence: {e}")),
                }
            }
        }
        answer["convergence"] = v;
        answer["trimConvergence"] = again;
    }
    if opts.whole_angles {
        let mut v = Value::Null;
        if answer["ok"] == json!(true)
            && let Some(cli) = cli
        {
            match volar_json(cli, "trim", avl, case, &whole_args) {
                Ok((true, got, e)) => {
                    v = got["cases"][0]["whole_angle_trim"].clone();
                    // T3625: the strips that leave their polars' tables in
                    // this trim alone. Its other warnings are the solve's.
                    let own = " only with the controls turned by their whole angles";
                    let own = e.lines().filter(|l| l.ends_with(own));
                    errors.extend(own.map(String::from));
                }
                Ok((false, _, e)) | Err(e) => {
                    errors.push(format!("volar trim --whole-angles: {e}"));
                }
            }
        }
        answer["wholeAngles"] = v;
    }
    if opts.decamber {
        let said = answer["error"].as_str().unwrap_or("").to_string();
        let own = |e: &str| -> Vec<String> {
            let new = e.lines().filter(|l| !said.lines().any(|s| s == *l));
            new.map(String::from).collect()
        };
        let mut v = Value::Null;
        if decamber
            && answer["ok"] == json!(true)
            && let Some(cli) = cli
        {
            // T3651: a polar often ends too early for it: a note of its own,
            // as the run is whole without it.
            let why_of = |e: &str| -> String {
                let lines = own(e);
                let why = lines
                    .iter()
                    .find_map(|l| l.split_once(": --decamber: ").map(|(_, why)| why))
                    .or(lines.first().map(String::as_str));
                why.unwrap_or("it failed").to_string()
            };
            let mut got = volar_json(cli, mesh_command, avl, case, &decamber_args);
            // T3658: then with the polars carried on, unless all of them end
            // before stall. Near a polar's end the steps can also go to and
            // fro over it without settling (T3828).
            let ends = [" is outside its polar's range ", " did not converge in "];
            if let Ok((false, _, e)) = &got
                && ends.iter().any(|end| why_of(e).contains(end))
            {
                decamber_args.push("--extend-polars".to_string());
                if let Ok((true, on, e)) = volar_json(cli, mesh_command, avl, case, &decamber_args)
                {
                    let (note, rest) = e.split_once('\n').unwrap_or((&e, ""));
                    let note = note.split_once(": ").map_or(note, |(_, n)| n);
                    answer["madeUpPolars"] = json!(note);
                    got = Ok((true, on, rest.to_string()));
                }
            }
            match got {
                Ok((true, got, e)) => {
                    v = got["cases"][0]["decambered"].clone();
                    // What the solve hasn't said: the strips past their polars.
                    errors.extend(own(&e));
                }
                Ok((false, _, e)) | Err(e) => answer["notDecambered"] = json!(why_of(&e)),
            }
        }
        answer["decambered"] = v;
    }
    if !errors.is_empty() {
        // The solve's own warnings (T3245: the section polars' clamped
        // strips) stay above what the other commands say.
        if let Some(e) = answer["error"].as_str() {
            errors.insert(0, e.trim_end().to_string());
        }
        answer["error"] = json!(errors.join("\n"));
    }
    answer
}

/// T3648: the editor asks for the pressures with every run, so its answer's
/// `error` goes without the warnings on strips that have none: their `"NaN"`
/// or `null` says it to whoever draws them.
fn leave_out_pressure_notes(answer: &mut Value) {
    let ours = |l: &str| {
        l.contains(": warning: run case ")
            && (l.contains(": no pressures (NaN, ") || l.contains(" has no surface pressures: "))
    };
    let Some(error) = answer["error"].as_str().filter(|e| e.lines().any(ours)) else {
        return;
    };
    let rest: Vec<&str> = error.lines().filter(|l| !ours(l)).collect();
    answer["error"] = match rest.is_empty() {
        true => Value::Null,
        false => json!(rest.join("\n")),
    };
}

/// T3179: the force options `volar solve`, `trim`, `derivs`, `modes` and
/// `shear` take, without their dashes.
pub const FORCE_OPTIONS: [&str; 3] = ["trailing-legs", "no-profile-drag", "body-velocity"];

/// T3179: a request's `forceOptions`, an array of [`FORCE_OPTIONS`]' names,
/// each at most once; empty without it, `None` for anything else.
pub fn force_options(v: Option<&Value>) -> Option<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    for name in v.map_or(Some(&Vec::new()), Value::as_array)? {
        let name = name.as_str().filter(|n| FORCE_OPTIONS.contains(n))?;
        if names.iter().any(|n| n == name) {
            return None;
        }
        names.push(name.to_string());
    }
    Some(names)
}

/// The options themselves, `--trailing-legs` and so on.
fn force_args(names: &[String]) -> impl Iterator<Item = String> + '_ {
    names.iter().map(|n| format!("--{n}"))
}

/// T4042, T4043: what `--quiet` leaves out about the side file beside `avl`, in
/// the words of `volar COMMAND`, before the other lines of its `stderr`: no mark
/// of the `.avl` file says it.
fn with_polar_warnings(command: &str, avl: &Path, stderr: &str) -> String {
    let side = volar_io::case::companion_path(avl, "polars");
    let name = side.file_name().unwrap_or_default().to_string_lossy();
    let doubts = volar_aero::polar_doubt::side_file_warnings(avl, &side, &name);
    let doubts = doubts
        .iter()
        .map(|w| format!("volar {command}: warning: {w}"));
    let lines: Vec<String> = doubts.chain(stderr.lines().map(str::to_string)).collect();
    lines.join("\n")
}

/// T3002: `--polars=NAME.polars` for the side file beside NAME.avl, named
/// as in the folder the commands run in; `None` without one.
fn polars_args(avl: &Path) -> Option<String> {
    let side = volar_io::case::companion_path(avl, "polars");
    let name = side.file_name().filter(|_| side.is_file())?;
    Some(format!("--polars={}", name.to_string_lossy()))
}

/// T1639: an open `.run` editor's unsaved text, copied beside the `.avl`
/// file (so the airfoil and body files it names resolve as from the saved
/// one) for `volar ... --run COPY`; T1671: or a `.mass` editor's, for
/// `--mass COPY`. Dropping it removes the copy.
#[derive(Debug)]
pub struct Unsaved {
    path: PathBuf,
    ext: &'static str,
}

impl Unsaved {
    /// A copy of `text` when it differs from the file with extension `ext`
    /// ("run" or "mass") beside `avl` on disk (decoded as `volar` reads
    /// it); `None` when they are the same.
    pub fn new(avl: &Path, text: &str, ext: &'static str) -> std::io::Result<Option<Unsaved>> {
        Unsaved::of(avl, &volar_io::case::companion_path(avl, ext), text, ext)
    }

    /// [`Unsaved::new`] for the editor of the file `saved`, wherever it is (T2961).
    pub fn of(
        avl: &Path,
        saved: &Path,
        text: &str,
        ext: &'static str,
    ) -> std::io::Result<Option<Unsaved>> {
        let bytes = crate::diagnostics::load_bytes(text, Some(saved));
        if std::fs::read(saved).is_ok_and(|disk| disk == bytes) {
            return Ok(None);
        }
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = avl.parent().unwrap_or(Path::new("."));
        let path = dir.join(format!(".volar-unsaved-{}-{n}.{ext}", std::process::id()));
        // Dropped, and so removed, when it can't be written whole (T3596).
        let copy = Unsaved { path, ext };
        std::fs::write(&copy.path, bytes)?;
        Ok(Some(copy))
    }

    /// The copy's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `--run COPY` (or `--mass COPY`), the arguments that make a command
    /// read it.
    pub fn args(&self) -> Vec<String> {
        vec![
            format!("--{}", self.ext),
            self.path.to_string_lossy().into_owned(),
        ]
    }
}

impl Drop for Unsaved {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// T1662: a `volar trim --json` answer written to a file of its own in the
/// temporary folder for `volar derivs --state-from`; dropping it removes
/// the file.
#[derive(Debug)]
pub struct StateFile {
    path: PathBuf,
}

impl StateFile {
    /// Writes `result` (`volar trim --json`'s object) to a new file.
    pub fn new(result: &Value) -> std::io::Result<StateFile> {
        StateFile::with_text(&result.to_string())
    }

    /// Writes `text` (T2855: a survey's points) to a new file.
    pub(crate) fn with_text(text: &str) -> std::io::Result<StateFile> {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // T3860: not `PID-N`, which names the files of the tests' thread N.
        let path =
            std::env::temp_dir().join(format!("volar-lsp-trim-{}_{n}.json", std::process::id()));
        // As in [`Unsaved::of`].
        let file = StateFile { path };
        std::fs::write(&file.path, text)?;
        Ok(file)
    }

    /// The file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `--state-from FILE`, the `volar derivs` arguments for the state.
    pub fn args(&self) -> Vec<String> {
        vec![
            "--state-from".to_string(),
            self.path.to_string_lossy().into_owned(),
        ]
    }
}

impl Drop for StateFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// `--alpha A --beta B [--roll-rate P --pitch-rate Q --yaw-rate R]
/// --control NAME=DEG ...` for the state of the first case of `volar trim
/// --json`'s object `result` (empty when it has none): T1649 adds beta and
/// the stability-axis rates p'b/2V, qc/2V, r'b/2V (a velocity trim turns
/// them; a rate that is zero is left out, so a case without a `.run` file,
/// whose rates are zero, needs none). Rust's shortest round-trip form keeps
/// each number bit for bit.
pub fn trimmed_state(result: &Value) -> Vec<String> {
    let c = &result["cases"][0];
    let mut args = Vec::new();
    for (key, flag, always) in [
        ("alpha", "--alpha", true),
        ("beta", "--beta", true),
        ("p'b/2V", "--roll-rate", false),
        ("qc/2V", "--pitch-rate", false),
        ("r'b/2V", "--yaw-rate", false),
    ] {
        if let Some(x) = c["state"][key].as_f64()
            && (always || x != 0.0)
        {
            args.extend([flag.to_string(), format!("{x}")]);
        }
    }
    for k in c["controls"].as_array().into_iter().flatten() {
        if let (Some(name), Some(d)) = (k["name"].as_str(), k["deflection"].as_f64()) {
            args.extend(["--control".to_string(), format!("{name}={d}")]);
        }
    }
    args
}

/// Runs `volar COMMAND FILE --case N --json --quiet EXTRA...` in the file's
/// folder: whether it succeeded, its JSON (null when stdout isn't JSON) and
/// its error output; `Err` when the program can't start.
fn volar_json(
    cli: &Path,
    command: &str,
    avl: &Path,
    case: usize,
    extra: &[String],
) -> Result<(bool, Value, String), String> {
    volar_json_of(cli, command, avl, &case.to_string(), extra)
}

/// [`volar_json`] with `--case` as text (`all` for every case).
fn volar_json_of(
    cli: &Path,
    command: &str,
    avl: &Path,
    case: &str,
    extra: &[String],
) -> Result<(bool, Value, String), String> {
    let mut run = Command::new(cli);
    run.arg(command)
        .arg(avl)
        .args(["--case", case, "--json", "--quiet"])
        .args(extra)
        .current_dir(avl.parent().unwrap_or(Path::new(".")));
    let out = crate::program::output(&mut run)
        .map_err(|e| format!("can't run {}: {e}", cli.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr).trim_end().to_string();
    let result = serde_json::from_str::<Value>(&stdout).unwrap_or(Value::Null);
    Ok((out.status.success(), result, stderr))
}

fn solve_case(
    cli: Option<&Path>,
    avl: &Path,
    case: usize,
    text: &str,
    trim: Option<&[String]>,
    run_args: &[String],
) -> Value {
    let stale = std::fs::read(avl)
        .map(|disk| volar_io::text::decode(&disk).text != text)
        .unwrap_or(true);
    let Some(cli) = cli else {
        return failure(NO_CLI.to_string(), stale);
    };
    let (command, mut extra) = match trim {
        None => ("solve", Vec::new()),
        Some(args) => ("trim", args.to_vec()),
    };
    extra.extend_from_slice(run_args);
    let (ok, result, stderr) = match volar_json(cli, command, avl, case, &extra) {
        Ok(r) => r,
        Err(e) => return failure(e, stale),
    };
    json!({
        "schema": 1,
        "ok": ok,
        "result": result,
        "error": if stderr.is_empty() { Value::Null } else { Value::String(stderr) },
        "stale": stale,
    })
}

/// `{"down", "up"}` (T3153): the case's `margins` of `volar modes --margins
/// 1,0`, each derivative shrinking to nothing, and of `1,3`, growing to three
/// times its value, side by side; `Err` with the command and its message.
fn margins(cli: &Path, avl: &Path, case: usize, args: &[String]) -> Result<Value, String> {
    let one = |range: &str| {
        let args = [args, &[format!("--margins={range}")]].concat();
        let why = |e: String| format!("volar modes --margins {range}: {e}");
        match volar_json(cli, "modes", avl, case, &args) {
            Ok((true, got, _)) => Ok(got["cases"][0]["margins"].clone()),
            Ok((false, got, e)) => Err(why(with_skipped(&e, &got))),
            Err(e) => Err(why(e)),
        }
    };
    let (down, up) = std::thread::scope(|s| {
        let down = s.spawn(|| one("1,0"));
        let up = one("1,3");
        (down.join().expect("no panic"), up)
    });
    Ok(json!({"down": down?, "up": up?}))
}

/// The copies of the companion files' open editors `run_text` and
/// `mass_text` that differ from the files on disk ([`Unsaved`]).
fn companions(
    avl: &Path,
    run_text: Option<&str>,
    mass_text: Option<&str>,
) -> Result<Vec<Unsaved>, String> {
    let mut unsaved = Vec::new();
    for (text, ext) in [(run_text, "run"), (mass_text, "mass")] {
        if let Some(text) = text {
            unsaved.extend(
                Unsaved::new(avl, text, ext)
                    .map_err(|e| format!("can't copy the unsaved .{ext} file: {e}"))?,
            );
        }
    }
    Ok(unsaved)
}

/// `--eig FILE`, in the place of one that is there (T3271).
fn eig_args(eig: Option<&str>) -> Vec<String> {
    eig.map_or(Vec::new(), |f| {
        vec![format!("--eig={f}"), "--force".to_string()]
    })
}

/// What a command printed to its error output, and below it why its JSON
/// `result` has no answer for the cases that it `skipped`.
fn with_skipped(stderr: &str, result: &Value) -> String {
    let skipped = result["skipped"].as_array().into_iter().flatten();
    let skipped = skipped.filter_map(|s| s["message"].as_str());
    let lines: Vec<&str> = std::iter::once(stderr).chain(skipped).collect();
    let said = lines.into_iter().filter(|s| !s.is_empty());
    said.collect::<Vec<_>>().join("\n")
}

/// `--fresh` (T3298), unless `args` has the section polars, with which
/// `volar modes` takes each case by itself anyway and refuses the option.
fn fresh_arg(fresh: bool, args: &[String]) -> Option<String> {
    let polars = args.iter().any(|a| a.starts_with("--polars"));
    (fresh && !polars).then(|| "--fresh".to_string())
}

/// The request for every run case's eigenvalues (T2845).
pub const ROOTS_METHOD: &str = "volar/roots";

/// T2845: the root locus plot's numbers: `volar modes FILE --json --quiet`,
/// every run case trimmed in order as AVL's `MODE` does with its `N`, as
/// `volar/run`'s answer: `ok` when a case has eigenvalues, `error` the
/// command's message or, for the cases that have none, why (`skipped` in the
/// result). `run_text` and `mass_text` are the companion files' open editors,
/// as in [`RunOptions`], and so are `section_polars` (T3005), `force_options`
/// (T3179), `eig` (T3271) and `fresh` (T3298), of every case.
pub fn roots(
    cli: Option<&Path>,
    avl: &Path,
    text: &str,
    run_text: Option<&str>,
    mass_text: Option<&str>,
    (section_polars, force_options, fresh): (bool, &[String], bool),
    eig: Option<&str>,
) -> Value {
    let mut stale = std::fs::read(avl)
        .map(|disk| volar_io::text::decode(&disk).text != text)
        .unwrap_or(true);
    let Some(cli) = cli else {
        return failure(NO_CLI.to_string(), stale);
    };
    let unsaved = match companions(avl, run_text, mass_text) {
        Ok(u) => u,
        Err(e) => return failure(e, stale),
    };
    stale |= !unsaved.is_empty();
    let mut extra: Vec<String> = unsaved.iter().flat_map(Unsaved::args).collect();
    if section_polars {
        extra.extend(polars_args(avl));
    }
    extra.extend(force_args(force_options));
    extra.extend(fresh_arg(fresh, &extra));
    extra.extend(eig_args(eig));
    let (_, result, stderr) = match volar_json_of(cli, "modes", avl, "all", &extra) {
        Ok(r) => r,
        Err(e) => return failure(e, stale),
    };
    let solved = result["cases"].as_array().is_some_and(|c| !c.is_empty());
    let mut error = with_skipped(&stderr, &result);
    if section_polars && result.is_object() && polars_args(avl).is_some() {
        error = with_polar_warnings("modes", avl, &error);
    }
    json!({
        "schema": 1,
        "ok": solved,
        "result": result,
        "error": if error.is_empty() { Value::Null } else { Value::String(error) },
        "stale": stale,
    })
}

/// The request for the modes of a run case over a swept speed, mass, center of
/// gravity (T3306) or damper gain (T3284).
pub const LOCUS_METHOD: &str = "volar/locus";

/// The options of what is in the loop of a request's `damper` besides its gain:
/// the time constants of a `washout` filter and of the control's `servo`, as
/// texts. `None` for one that is no text.
fn lag_args(damper: &Value) -> Option<Vec<String>> {
    let given = ["washout", "servo"]
        .into_iter()
        .filter(|key| damper.get(key).is_some());
    let option = |key: &str| Some(format!("--{key}={}", damper[key].as_str()?.trim()));
    given.map(option).collect()
}

/// T3284: `volar locus`'s options from a `volar/locus` request's `sweep`:
/// `{"parameter": "speed" | "mass" | "cg" | "loop", "range": "FROM:TO:COUNT"}`,
/// optionally with `level` and `trimEach` (a speed) and with `control`,
/// `state`, `degrees`, `washout` and `servo` (a loop; T3347: the filter's time
/// constant as text, and T3365 the servo's), and with `crossings` (T3294). Spaces in the range are left out; what the
/// command refuses (a range that isn't one, `level` with a mass) is left to
/// it. `None` for anything else.
pub fn locus_args(sweep: &Value) -> Option<Vec<String>> {
    let text = |key: &str| sweep.get(key).and_then(Value::as_str);
    let flag = |key: &str| sweep.get(key).map_or(Some(false), Value::as_bool);
    let range: String = text("range")?.split_whitespace().collect();
    let mut args = match text("parameter")? {
        "speed" => vec![format!("--speed={range}")],
        "mass" => vec![format!("--mass={range}")],
        "cg" => vec![format!("--cg={range}")],
        "loop" => vec![
            format!("--loop={}={range}", text("state")?),
            format!("--control={}", text("control")?),
        ],
        _ => return None,
    };
    args.extend(lag_args(sweep)?);
    for (key, option) in [
        ("level", "--level"),
        ("trimEach", "--trim-each"),
        ("degrees", "--degrees"),
        ("crossings", "--crossings"),
    ] {
        if flag(key)? {
            args.push(option.to_string());
        }
    }
    Some(args)
}

/// T3284: `volar locus FILE --case N --json --quiet` with the options of
/// [`locus_args`], as `volar/run`'s answer: `ok` when it has rows, `error`
/// the command's message. `eig` is a file for `--eig` (replaced: the editor
/// has asked). `levels` (T3335), a category and class such as `A,IIL`, adds
/// each mode's level at each value (`--levels`). The other parameters are as in
/// [`roots`].
pub fn locus(
    cli: Option<&Path>,
    avl: &Path,
    (case, sweep, eig): (usize, &[String], Option<&str>),
    text: &str,
    run_text: Option<&str>,
    mass_text: Option<&str>,
    (section_polars, force_options, levels): (bool, &[String], Option<&str>),
) -> Value {
    let mut args = sweep.to_vec();
    args.extend(levels.map(|l| format!("--levels={l}")));
    args.extend(eig_args(eig));
    // The command's `--mass` is the sweep of the mass.
    case_json(
        (cli, "locus", "mass-file"),
        avl,
        (case, args),
        text,
        (run_text, mass_text),
        (section_polars, force_options),
    )
}

/// `volar COMMAND FILE --case N --json --quiet ARGS`, as `volar/run`'s answer:
/// `ok` when it printed an object, `error` its message. `mass_option` is the
/// command's option for another `.mass` file (`mass` or `mass-file`). The other
/// parameters are as in [`roots`].
fn case_json(
    (cli, command, mass_option): (Option<&Path>, &str, &str),
    avl: &Path,
    (case, mut args): (usize, Vec<String>),
    text: &str,
    (run_text, mass_text): (Option<&str>, Option<&str>),
    (section_polars, force_options): (bool, &[String]),
) -> Value {
    let mut stale = std::fs::read(avl)
        .map(|disk| volar_io::text::decode(&disk).text != text)
        .unwrap_or(true);
    let Some(cli) = cli else {
        return failure(NO_CLI.to_string(), stale);
    };
    let unsaved = match companions(avl, run_text, mass_text) {
        Ok(u) => u,
        Err(e) => return failure(e, stale),
    };
    stale |= !unsaved.is_empty();
    args.extend(unsaved.iter().map(|u| {
        let option = if u.ext == "mass" { mass_option } else { u.ext };
        format!("--{option}={}", u.path.display())
    }));
    if section_polars {
        args.extend(polars_args(avl));
    }
    args.extend(force_args(force_options));
    let (_, result, stderr) = match volar_json(cli, command, avl, case, &args) {
        Ok(r) => r,
        Err(e) => return failure(e, stale),
    };
    let stderr = match section_polars && result.is_object() && polars_args(avl).is_some() {
        true => with_polar_warnings(command, avl, &stderr),
        false => stderr,
    };
    json!({
        "schema": 1,
        "ok": result.is_object(),
        "result": result,
        "error": if stderr.is_empty() { Value::Null } else { Value::String(stderr) },
        "stale": stale,
    })
}

/// The request for a run case's frequency response (T3348).
pub const BODE_METHOD: &str = "volar/bode";

/// `--control=NAME` or `--gust=AXIS` for an `input`'s `control` or `gust`;
/// `None` with both, neither or no text.
fn what_moves(input: &Value) -> Option<String> {
    match (input.get("control"), input.get("gust")) {
        (Some(name), None) => Some(format!("--control={}", name.as_str()?)),
        (None, Some(axis)) => Some(format!("--gust={}", axis.as_str()?)),
        _ => None,
    }
}

/// T3348: `volar bode`'s options from a `volar/bode` request's `input`:
/// `{"control": NAME}` or `{"gust": "u" | "v" | "w"}`, optionally with
/// `frequency` (the option's text; spaces are left out), `degrees` and `db`,
/// and for the margins of a damper's loop instead `loop`, `{"state": ...,
/// "gain": TEXT}` with an optional `washout` and `servo`. What the command refuses is left
/// to it. `None` for anything else.
pub fn bode_args(input: &Value) -> Option<Vec<String>> {
    let text = |of: &Value, key: &str| of.get(key)?.as_str().map(str::to_string);
    let mut args = vec![what_moves(input)?];
    if input.get("frequency").is_some() {
        let list: String = text(input, "frequency")?.split_whitespace().collect();
        args.push(format!("--frequency={list}"));
    }
    if let Some(damper) = input.get("loop") {
        let (state, gain) = (text(damper, "state")?, text(damper, "gain")?);
        args.push(format!("--loop={state}={}", gain.trim()));
        args.extend(lag_args(damper)?);
    }
    for key in ["degrees", "db"] {
        if input.get(key).map_or(Some(false), Value::as_bool)? {
            args.push(format!("--{key}"));
        }
    }
    Some(args)
}

/// T3348: `volar bode FILE --case N --json --quiet` with the options of
/// [`bode_args`], as `volar/run`'s answer. The other parameters are as in
/// [`roots`].
pub fn bode(
    cli: Option<&Path>,
    avl: &Path,
    (case, input): (usize, &[String]),
    text: &str,
    run_text: Option<&str>,
    mass_text: Option<&str>,
    forces: (bool, &[String]),
) -> Value {
    case_json(
        (cli, "bode", "mass"),
        avl,
        (case, input.to_vec()),
        text,
        (run_text, mass_text),
        forces,
    )
}

/// The request for a run case's time response (T3352).
pub const RESPONSE_METHOD: &str = "volar/response";

/// T3352: `volar response`'s options from a `volar/response` request's `input`:
/// `{"control": NAME}` or `{"gust": "u" | "v" | "w"}` and the text `step`,
/// optionally with the texts `doublet`, `time` and `dt`, with `degrees`, and
/// with a `damper` (T3357), `{"control": NAME, "state": ..., "gain": TEXT}` and
/// an optional `washout` and `servo`. What the command refuses is left to it. `None` for
/// anything else.
pub fn response_args(input: &Value) -> Option<Vec<String>> {
    let step = input.get("step")?.as_str()?;
    let mut args = vec![what_moves(input)?, format!("--step={}", step.trim())];
    for key in ["doublet", "time", "dt"] {
        if let Some(number) = input.get(key) {
            args.push(format!("--{key}={}", number.as_str()?.trim()));
        }
    }
    if let Some(damper) = input.get("damper") {
        let text = |key: &str| damper.get(key)?.as_str().map(str::trim);
        let at = [damper.get("control")?.as_str()?, text("state")?];
        args.push(format!("--damper={}={}", at.join(":"), text("gain")?));
        args.extend(lag_args(damper)?);
    }
    if input.get("degrees").map_or(Some(false), Value::as_bool)? {
        args.push("--degrees".to_string());
    }
    Some(args)
}

/// T3352: `volar response FILE --case N --json --quiet` with the options of
/// [`response_args`], as `volar/run`'s answer. The other parameters are as in
/// [`roots`].
pub fn response(
    cli: Option<&Path>,
    avl: &Path,
    (case, input): (usize, &[String]),
    text: &str,
    run_text: Option<&str>,
    mass_text: Option<&str>,
    forces: (bool, &[String]),
) -> Value {
    case_json(
        (cli, "response", "mass"),
        avl,
        (case, input.to_vec()),
        text,
        (run_text, mass_text),
        forces,
    )
}

/// The request for a run case's lift curve past stall (T3009).
pub const STALL_METHOD: &str = "volar/stall";

/// T3009: the stall curve plot's numbers: `volar stall FILE --case N --alpha
/// ALPHAS --json --quiet`, as `volar/run`'s answer. Its section polars are
/// those of NAME.polars beside the file, as the runs take them; without that
/// file `error` says how to add one. `alphas` is the option's text, with
/// spaces allowed around its commas. With `section_polars` (the runs' option, T3002) a case
/// that needs trim is trimmed with the polars too (`--trim-with-polars`), as
/// the runs then are. `ok` when an angle was solved; `error` holds the
/// command's messages, the largest CL and the start of stall among them.
/// `damping` adds the roll damping and each control's rolling moment
/// (`--damping`, T3020), and `autorotation` the roll rates that a dropped wing
/// settles at (`--autorotation`, T3401), `induced` the drag of the wake
/// (`--induced-drag`, T3727), `speeds` with that the speed and the sink rate of
/// each angle's glide (`--speed-polar`, T3987), and `extend` carries the polars on past
/// their last angles (`--extend-polars`, T3466), and `refine` looks for the
/// largest lift between them (`--refine`, T3489), and `own_speed` reads each
/// angle's polars at the speed that the airplane glides at there
/// (`--own-speed`, T4008). `cm_zero` names the control that holds
/// the pitching moment at zero at every angle (`--cm-zero`, T3451); the answer's
/// `controls` are the names there are. `x_cg` is `--cg`'s text (T3456).
/// `control` is `--control`'s, a control's name, `=` and its deflections: the
/// result then has a curve for each of several (T3058). `at_cl` is `--at-cl`'s
/// text, the lift whose angle is looked for (T3751), or several as `alphas`
/// takes them (T3757), and `at_speed` `--at-speed`'s in the same way (T3813).
/// `other_drag` is `--other-drag`'s number (T3980), or `CDo` for the run
/// case's, and counts with `induced` alone.
/// `run_text` and `mass_text` are the companion files'
/// open editors, as in [`RunOptions`].
pub fn stall(
    cli: Option<&Path>,
    avl: &Path,
    (case, alphas, section_polars): (usize, &str, bool),
    ([damping, autorotation, induced, speeds], [extend, refine, own_speed]): ([bool; 4], [bool; 3]),
    [cm_zero, x_cg, control, at_cl, at_speed, other_drag]: [Option<&str>; 6],
    text: &str,
    run_text: Option<&str>,
    mass_text: Option<&str>,
) -> Value {
    let mut stale = std::fs::read(avl)
        .map(|disk| volar_io::text::decode(&disk).text != text)
        .unwrap_or(true);
    let Some(cli) = cli else {
        return failure(NO_CLI.to_string(), stale);
    };
    let Some(polars) = polars_args(avl) else {
        let name = |p: &Path| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let side = name(&volar_io::case::companion_path(avl, "polars"));
        // T3059: the page then offers to start the file.
        let mut answer = failure(
            format!(
                "The stall curve needs the airfoils' polars. Write {side} beside {}, with a line \
                 \"SURFACE, SECTION, POLAR.csv\" for each section, and the polar files it names \
                 (alpha, cl, cd and cm past the largest cl). Both formats: \
                 https://github.com/KAISHI0424/VOLAR/blob/main/docs/polars.md",
                name(avl)
            ),
            stale,
        );
        answer["needsPolars"] = json!(side);
        return answer;
    };
    let unsaved = match companions(avl, run_text, mass_text) {
        Ok(u) => u,
        Err(e) => return failure(e, stale),
    };
    stale |= !unsaved.is_empty();
    let [x_cg, at_cl, at_speed] = [x_cg, at_cl, at_speed].map(|text| text.map(str::trim));
    for (what, text, list) in [
        ("The center of gravity's x", x_cg, false),
        ("The lift coefficient", at_cl, true),
        ("The speed", at_speed, true),
    ] {
        // T3757: the program says what is wrong in a list.
        if let Some(x) = text
            && !(list && x.contains([',', ':']))
            && !x.parse().is_ok_and(f64::is_finite)
        {
            return failure(format!("{what} must be a number, not {x:?}."), stale);
        }
    }
    let other_drag = match other_drag.map(str::trim).filter(|_| induced) {
        Some(cd) if cd.eq_ignore_ascii_case("cdo") => Some("--other-drag".to_string()),
        Some(cd) if cd.parse().is_ok_and(|cd| f64::is_finite(cd) && cd >= 0.0) => {
            Some(format!("--other-drag={cd}"))
        }
        Some(cd) => {
            let what = "a number of zero or more, or CDo for the run case's";
            return failure(format!("The other drag must be {what}, not {cd:?}."), stale);
        }
        None => None,
    };
    let list = |text: &str| text.split(',').map(str::trim).collect::<Vec<_>>().join(",");
    let mut extra = vec![format!("--alpha={}", list(alphas)), polars];
    if section_polars {
        extra.push("--trim-with-polars".to_string());
    }
    if damping {
        extra.push("--damping".to_string());
    }
    if autorotation {
        extra.push("--autorotation".to_string());
    }
    if induced {
        extra.push("--induced-drag".to_string());
        if speeds {
            extra.push("--speed-polar".to_string());
        }
    }
    extra.extend(other_drag);
    if extend {
        extra.push("--extend-polars".to_string());
    }
    if refine {
        extra.push("--refine".to_string());
    }
    if own_speed {
        extra.push("--own-speed".to_string());
    }
    extra.extend(cm_zero.map(|control| format!("--cm-zero={control}")));
    extra.extend(x_cg.map(|x| format!("--cg={x}")));
    extra.extend(at_cl.map(|cl| format!("--at-cl={}", list(cl))));
    extra.extend(at_speed.map(|v| format!("--at-speed={}", list(v))));
    extra.extend(control.map(|text| {
        let (name, to) = text.rsplit_once('=').unwrap_or((text, ""));
        format!("--control={name}={}", list(to))
    }));
    extra.extend(unsaved.iter().flat_map(Unsaved::args));
    let (_, result, stderr) = match volar_json(cli, "stall", avl, case, &extra) {
        Ok(r) => r,
        Err(e) => return failure(e, stale),
    };
    let stderr = with_polar_warnings("stall", avl, &stderr);
    // T4060: and what scales the whole curve, in the words of the program.
    let name = avl.file_name().unwrap_or_default().to_string_lossy();
    let doubts = result["reference_doubts"].as_array().into_iter().flatten();
    let doubts = doubts.filter_map(|d| Some(format!("{name}: note: {}", d["message"].as_str()?)));
    let lines: Vec<String> = doubts.chain(stderr.lines().map(str::to_string)).collect();
    let stderr = lines.join("\n");
    let solves = |curve: &Value| {
        let states = curve["points"].as_array();
        states.is_some_and(|p| p.iter().any(|p| p["CL"].is_number()))
    };
    let several = result["deflections"].as_array();
    let solved = solves(&result) || several.is_some_and(|d| d.iter().any(solves));
    let controls = volar_io::avl::parse_avl(text).map(|f| {
        let names = f.control_names().into_iter();
        names.map(str::to_string).collect::<Vec<_>>()
    });
    json!({
        "schema": 1,
        "ok": solved,
        "result": result,
        "controls": controls.unwrap_or_default(),
        "error": if stderr.is_empty() { Value::Null } else { Value::String(refusal(&stderr)) },
        "stale": stale,
    })
}

/// The request for the flow at points off the model (T2855).
pub const SURVEY_METHOD: &str = "volar/survey";

/// T2855: the `volar survey` options for the points `text` names, apart by
/// `;`: `X,Y,Z` one point, `X,Y,Z:X,Y,Z:COUNT` a line (`--line`),
/// `P1:P2:P3:P4:N:M` a grid (`--grid`), and anything else a file of points
/// (`--points`, relative to the `.avl` file's folder). The points given one
/// by one come back apart, for a file of their own.
///
/// # Errors
/// When `text` names no points.
pub fn survey_points(text: &str) -> Result<(Vec<String>, Vec<[f64; 3]>), String> {
    let (mut args, mut points) = (Vec::new(), Vec::new());
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let numbers: Option<Vec<f64>> = part
            .split(',')
            .map(|n| n.trim().parse().ok().filter(|x: &f64| x.is_finite()))
            .collect();
        match (numbers.as_deref(), part.split(':').count()) {
            (Some(&[x, y, z]), _) => points.push([x, y, z]),
            (_, 3) => args.push(format!("--line={part}")),
            (_, 6) => args.push(format!("--grid={part}")),
            _ => args.push(format!("--points={part}")),
        }
    }
    if args.is_empty() && points.is_empty() {
        return Err("give the points: X,Y,Z, a line, a grid or a file".to_string());
    }
    Ok((args, points))
}

/// T2855: the off-body flow of run case `case`: `volar survey --json` at the
/// points `points` names ([`survey_points`]), as `volar/run`'s answer.
/// `state` is that run's own result, whose state the survey takes
/// (`--state-from`), so that a trimmed run's flow is the trimmed one; null
/// for the run case itself. `run_text` and `mass_text` are the companion
/// files' open editors, as in [`RunOptions`].
pub fn survey(
    cli: Option<&Path>,
    avl: &Path,
    (case, points, state): (usize, &str, &Value),
    text: &str,
    run_text: Option<&str>,
    mass_text: Option<&str>,
) -> Value {
    let mut stale = std::fs::read(avl)
        .map(|disk| volar_io::text::decode(&disk).text != text)
        .unwrap_or(true);
    let Some(cli) = cli else {
        return failure(NO_CLI.to_string(), stale);
    };
    let (mut extra, single) = match survey_points(points) {
        Ok(p) => p,
        Err(e) => return failure(e, stale),
    };
    let unsaved = match companions(avl, run_text, mass_text) {
        Ok(u) => u,
        Err(e) => return failure(e, stale),
    };
    stale |= !unsaved.is_empty();
    extra.extend(unsaved.iter().flat_map(Unsaved::args));
    let at = if state.is_null() {
        None
    } else {
        match StateFile::new(state) {
            Ok(f) => Some(f),
            Err(e) => return failure(format!("can't write the run's state: {e}"), stale),
        }
    };
    extra.extend(at.iter().flat_map(StateFile::args));
    let own = if single.is_empty() {
        None
    } else {
        let lines: Vec<String> = single
            .iter()
            .map(|[x, y, z]| format!("{x} {y} {z}\n"))
            .collect();
        match StateFile::with_text(&lines.concat()) {
            Ok(f) => Some(f),
            Err(e) => return failure(format!("can't write the points: {e}"), stale),
        }
    };
    extra.extend(
        own.iter()
            .map(|f| format!("--points={}", f.path().display())),
    );
    let (ok, result, stderr) = match volar_json(cli, "survey", avl, case, &extra) {
        Ok(r) => r,
        Err(e) => return failure(e, stale),
    };
    json!({
        "schema": 1,
        "ok": ok,
        "result": result,
        "error": if stderr.is_empty() { Value::Null } else { Value::String(refusal(&stderr)) },
        "stale": stale,
    })
}

/// Why a command line value was refused, out of the message `stderr` holds:
/// `error: invalid value 'V' for '--line <...>': WHY` and what follows it;
/// other messages stay as they are.
fn refusal(stderr: &str) -> String {
    let first = stderr.lines().next().unwrap_or_default();
    match first.strip_prefix("error: invalid value ") {
        Some(rest) => rest
            .split_once(">': ")
            .map_or(first, |(_, why)| why)
            .to_string(),
        None => stderr.to_string(),
    }
}

/// The request that reads an eigenvalue file (T2846).
pub const EIGENVALUES_METHOD: &str = "volar/eigenvalues";

/// T2846: the roots of an eigenvalue file's `text` (MODE's `W`, or `volar
/// modes`), read as AVL's `D` overlay reads them
/// ([`volar_dyn::eigen::read_eig_file`]): `{"schema", "roots": [{"case",
/// "re", "im"}], "error"}`. A file AVL would refuse has an `error` and no
/// roots, and so has one without a root; a value that isn't finite has no
/// place in the plot and is left out.
pub fn eigenvalues(text: &str) -> Value {
    use volar_dyn::eigen::{EigFileError, read_eig_file};
    let answer = |roots: Vec<Value>, error: Option<&str>| json!({"schema": 1, "roots": roots, "error": error});
    match read_eig_file(&text.replace("\r\n", "\n")) {
        Err(EigFileError::ShortHeader { .. }) => answer(
            Vec::new(),
            Some("not an eigenvalue file: it has fewer than the three lines of its heading"),
        ),
        Ok(data) if data.read_error => answer(
            Vec::new(),
            Some(
                "not an eigenvalue file: a line under its heading isn't a run case, a sigma and an omega",
            ),
        ),
        Ok(data) => {
            let roots: Vec<Value> = data
                .runs
                .iter()
                .enumerate()
                .flat_map(|(k, run)| run.iter().map(move |e| (k + 1, e)))
                .filter(|(_, e)| e.re.is_finite() && e.im.is_finite())
                .map(|(case, e)| json!({"case": case, "re": e.re, "im": e.im}))
                .collect();
            let none = roots.is_empty();
            answer(roots, none.then_some("the file has no eigenvalues"))
        }
    }
}

fn failure(message: String, stale: bool) -> Value {
    json!({"schema": 1, "ok": false, "result": null, "error": message, "stale": stale})
}

/// The request that lists the run cases (T119).
pub const CASES_METHOD: &str = "volar/runCases";

/// T2413: hover on a `.run` file's `Run case N: title` line: that case's
/// title and, for each variable it trims, the constraint and its target
/// ("alpha -> CL = 0.6"), as [`run_cases`] reads the editor's `text` with
/// the `.avl` file beside it (same name). None off a header line, without a
/// path, or when the model or the case does not read.
pub fn run_case_hover_at(
    text: &str,
    path: Option<&Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    let path = path?;
    let lines = crate::layout::lsp_lines(text);
    let line = *lines.get(pos.line as usize)?;
    let number = header_number(line)?;
    let cases = cases_beside(text, path)?;
    let case = cases
        .iter()
        .find(|c| c["number"].as_u64() == Some(number))?;
    let end = line.encode_utf16().count() as u32;
    let first = (line.len() - line.trim_start().len()) as u32;
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::PlainText,
            value: case_words(case, number),
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(pos.line, first),
            lsp_types::Position::new(pos.line, end),
        )),
    })
}

/// T2415: at the end of each `Run case N:` line inside `range`, the
/// number of variables the case trims ("2 trims", "no trims"), with the
/// header hover's words ([`run_case_hover_at`]) as tooltip.
pub fn run_case_hints(
    text: &str,
    path: Option<&Path>,
    range: lsp_types::Range,
) -> Vec<lsp_types::InlayHint> {
    let Some(cases) = path.and_then(|p| cases_beside(text, p)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (row, line) in crate::layout::lsp_lines(text).into_iter().enumerate() {
        let Some(number) = header_number(line) else {
            continue;
        };
        let pos = lsp_types::Position::new(row as u32, line.encode_utf16().count() as u32);
        if pos < range.start || pos >= range.end {
            continue;
        }
        let Some(case) = cases.iter().find(|c| c["number"].as_u64() == Some(number)) else {
            continue;
        };
        let label = match case["constraints"].as_array().map_or(0, Vec::len) {
            0 => "no trims".to_string(),
            1 => "1 trim".to_string(),
            n => format!("{n} trims"),
        };
        out.push(lsp_types::InlayHint {
            position: pos,
            label: lsp_types::InlayHintLabel::String(label),
            kind: None,
            text_edits: None,
            tooltip: Some(lsp_types::InlayHintTooltip::String(case_words(
                case, number,
            ))),
            padding_left: Some(true),
            padding_right: None,
            data: None,
        });
    }
    out
}

/// T2432: after the value of each parameter line inside `range` that
/// names no unit where AVL 3.52's run file writer would write one (with
/// the `.mass` file beside it, or `Lunit` for X_cg, Y_cg and Z_cg), that
/// unit.
pub fn run_unit_hints(
    text: &str,
    path: Option<&Path>,
    range: lsp_types::Range,
) -> Vec<lsp_types::InlayHint> {
    use volar_io::run::tables::{Parameter, UnitNames};
    let units = path
        .and_then(|p| {
            volar_io::mass::read_mass_file(&volar_io::case::companion_path(p, "mass")).ok()
        })
        .map_or_else(UnitNames::default, |m| UnitNames::from_mass(&m));
    let mut out = Vec::new();
    for (row, line) in crate::layout::lsp_lines(text).into_iter().enumerate() {
        if line.contains("->") {
            continue;
        }
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let Some(parameter) = Parameter::ALL
            .into_iter()
            .find(|p| String::from_utf8_lossy(&p.name()).trim_end() == name)
        else {
            continue;
        };
        let unit = parameter.unit(&units);
        let mut words = rest.split_whitespace();
        let Some(value) = words.next() else {
            continue;
        };
        // T2548: unprintable bytes where the unit goes count as none.
        if unit.is_empty()
            || words
                .next()
                .is_some_and(|w| !w.chars().all(char::is_control))
        {
            continue;
        }
        let end = name_end(line, rest, value);
        let pos = lsp_types::Position::new(row as u32, line[..end].encode_utf16().count() as u32);
        if pos < range.start || pos >= range.end {
            continue;
        }
        out.push(lsp_types::InlayHint {
            position: pos,
            label: lsp_types::InlayHintLabel::String(unit.to_string()),
            kind: None,
            text_edits: None,
            tooltip: Some(lsp_types::InlayHintTooltip::String(format!(
                "The line names no unit; AVL 3.52 writes `{unit}` here."
            ))),
            padding_left: Some(true),
            padding_right: None,
            data: None,
        });
    }
    out
}

/// T2509: a code action on a parameter line that names no unit where
/// AVL 3.52 writes one ([`run_unit_hints`]): write that unit in the
/// column AVL's run file writer puts it (`=`, 14 value columns, a blank),
/// keeping the line's length when the unit fits in its trailing blanks.
pub fn run_write_unit(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    let lines = crate::layout::lsp_lines(text);
    let l = *lines.get(line as usize)?;
    let range = lsp_types::Range::new(
        lsp_types::Position::new(line, 0),
        lsp_types::Position::new(line + 1, 0),
    );
    let hint = run_unit_hints(text, path, range).into_iter().next()?;
    let lsp_types::InlayHintLabel::String(unit) = hint.label else {
        return None;
    };
    let (name, rest) = l.split_once('=')?;
    let end = name_end(l, rest, rest.split_whitespace().next()?);
    let column = (name.len() + 1 + 14 + 1).max(end + 1);
    let tail = l.len() - end;
    let mut new = format!("{}{unit}", " ".repeat(column - end));
    if new.len() < tail {
        new = format!("{new:<tail$}");
    }
    let col = |b: usize| l[..b].encode_utf16().count() as u32;
    let edit = lsp_types::TextEdit::new(
        lsp_types::Range::new(
            lsp_types::Position::new(line, col(end)),
            lsp_types::Position::new(line, col(l.len())),
        ),
        new,
    );
    Some(lsp_types::CodeAction {
        title: format!("Write the unit {unit} as AVL 3.52 does"),
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// T2539: a quick fix on a parameter line naming a unit other than the
/// one AVL 3.52 writes there with the `.mass` file beside it: write AVL's
/// unit in place of that word (the value stays).
pub fn run_fix_unit(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    use volar_io::run::tables::{Parameter, UnitNames};
    let lines = crate::layout::lsp_lines(text);
    let l = *lines.get(line as usize)?;
    if l.contains("->") {
        return None;
    }
    let (name, rest) = l.split_once('=')?;
    let name = name.trim();
    let parameter = Parameter::ALL
        .into_iter()
        .find(|p| String::from_utf8_lossy(&p.name()).trim_end() == name)?;
    let units = path
        .and_then(|p| {
            volar_io::mass::read_mass_file(&volar_io::case::companion_path(p, "mass")).ok()
        })
        .map_or_else(UnitNames::default, |m| UnitNames::from_mass(&m));
    let unit = parameter.unit(&units);
    let (start, written) = differing_unit(l, rest, &unit)?;
    let col = |b: usize| l[..b].encode_utf16().count() as u32;
    let edit = lsp_types::TextEdit::new(
        lsp_types::Range::new(
            lsp_types::Position::new(line, col(start)),
            lsp_types::Position::new(line, col(start + written.len())),
        ),
        unit.to_string(),
    );
    Some(lsp_types::CodeAction {
        title: format!("Write the unit {unit} in place of {written}, as AVL 3.52 does"),
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// T2542: when some line names a unit AVL writes differently
/// ([`run_fix_unit`]), a source action writing AVL's unit on every
/// parameter line: those rewrites and the missing units
/// ([`run_write_unit`]) in one edit.
pub fn run_write_avl_units(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
) -> Option<lsp_types::CodeAction> {
    let rows = crate::layout::lsp_lines(text).len() as u32;
    let mut rewrites = 0;
    let mut edits = Vec::new();
    for row in 0..rows {
        let action = match run_fix_unit(text, uri, path, row) {
            Some(a) => {
                rewrites += 1;
                Some(a)
            }
            None => run_write_unit(text, uri, path, row),
        };
        if let Some(e) = action.and_then(|a| a.edit?.changes?.remove(uri)) {
            edits.extend(e);
        }
    }
    if rewrites == 0 {
        return None;
    }
    Some(lsp_types::CodeAction {
        title: format!(
            "Write AVL 3.52's units everywhere ({} line{})",
            edits.len(),
            if edits.len() == 1 { "" } else { "s" }
        ),
        kind: Some(lsp_types::CodeActionKind::SOURCE),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), edits)).collect()),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// T2539: the byte where a parameter line `l` (`rest` after its `=`)
/// names a unit other than AVL's `unit`, and that word; `None` when it
/// names none, the same, or more than one word.
fn differing_unit<'a>(l: &str, rest: &'a str, unit: &str) -> Option<(usize, &'a str)> {
    let mut words = rest.split_whitespace();
    let value = words.next()?;
    let written = words.next()?;
    // T2548: unprintable bytes are a missing unit (run_write_unit's).
    if unit.is_empty()
        || written == unit
        || written.chars().all(char::is_control)
        || words.next().is_some()
    {
        return None;
    }
    let after = name_end(l, rest, value);
    Some((after + l[after..].find(written)?, written))
}

/// T2511: a source action writing every unit [`run_unit_hints`] shows
/// ([`run_write_unit`] on each such line) in one edit.
pub fn run_write_all_units(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
) -> Option<lsp_types::CodeAction> {
    let all = lsp_types::Range::new(
        lsp_types::Position::new(0, 0),
        lsp_types::Position::new(u32::MAX, 0),
    );
    let edits: Vec<lsp_types::TextEdit> = run_unit_hints(text, path, all)
        .into_iter()
        .filter_map(|h| run_write_unit(text, uri, path, h.position.line))
        .filter_map(|a| a.edit?.changes?.remove(uri))
        .flatten()
        .collect();
    if edits.is_empty() {
        return None;
    }
    Some(lsp_types::CodeAction {
        title: format!(
            "Write all missing units as AVL 3.52 does ({} line{})",
            edits.len(),
            if edits.len() == 1 { "" } else { "s" }
        ),
        kind: Some(lsp_types::CodeActionKind::SOURCE),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), edits)).collect()),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// The byte just past `value` (a word of `rest`, the text after `=`) in
/// `line`.
fn name_end(line: &str, rest: &str, value: &str) -> usize {
    let start = line.len() - rest.len();
    start + rest.find(value).unwrap_or(0) + value.len()
}

/// T2499: a code action on a constraint line that does not already say
/// AVL's default: constrain the variable to itself at 0
/// (`alpha -> alpha = 0`), the constraint AVL gives every variable before
/// a run file sets one. The constraint name and the value keep their
/// fields' widths.
pub fn run_reset_constraint(
    text: &str,
    uri: &lsp_types::Uri,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    let lines = crate::layout::lsp_lines(text);
    let l = *lines.get(line as usize)?;
    let arrow = l.find("->")?;
    let eq = arrow + l[arrow..].find('=')?;
    let variable = l[..arrow].trim();
    if variable.is_empty() {
        return None;
    }
    let field = &l[arrow + 2..eq];
    let cs = arrow + 2 + (field.len() - field.trim_start().len());
    let value = &l[eq + 1..];
    let ve = eq + 1 + value.trim_end().len();
    let current: Option<f64> = value.trim().parse().ok();
    if field.trim() == variable && current == Some(0.0) {
        return None;
    }
    let name_width = eq - cs;
    let new_name = if variable.len() < name_width {
        format!("{variable:<name_width$}")
    } else {
        format!("{variable} ")
    };
    let value_width = ve - (eq + 1);
    let zero = "0.00000";
    let new_value = if value_width > zero.len() {
        format!("{zero:>value_width$}")
    } else {
        format!(" {zero}")
    };
    let col = |b: usize| l[..b].encode_utf16().count() as u32;
    let edit = lsp_types::TextEdit::new(
        lsp_types::Range::new(
            lsp_types::Position::new(line, col(cs)),
            lsp_types::Position::new(line, col(ve)),
        ),
        format!("{new_name}={new_value}"),
    );
    Some(lsp_types::CodeAction {
        title: format!("Reset to AVL's default: {variable} -> {variable} = 0"),
        kind: Some(lsp_types::CodeActionKind::REFACTOR),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// T2497: code actions on a `Run case N:` header line: move that case up
/// (before the case above) or down (after the case below). The two blocks
/// swap places and each header takes the other's number, so the numbers
/// stay in file order. Only between neighbouring blocks.
pub fn run_move_case(text: &str, uri: &lsp_types::Uri, line: u32) -> Vec<lsp_types::CodeAction> {
    let lines = crate::layout::lsp_lines(text);
    let at = line as usize;
    let Some(number) = lines.get(at).and_then(|l| header_number(l)) else {
        return Vec::new();
    };
    let headers: Vec<usize> = (0..lines.len())
        .filter(|&k| header_number(lines[k]).is_some())
        .collect();
    let Some(me) = headers.iter().position(|&k| k == at) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (other, word) in [(me.checked_sub(1), "up"), (Some(me + 1), "down")] {
        let Some(&o) = other.and_then(|j| headers.get(j)) else {
            continue;
        };
        let (first, second) = if o < at { (o, at) } else { (at, o) };
        let (a, a_end) = case_block(&lines, first);
        let (b, b_end) = case_block(&lines, second);
        if a_end != b {
            continue;
        }
        let (Some(na), Some(nb)) = (header_number(lines[first]), header_number(lines[second]))
        else {
            continue;
        };
        let block = |s: usize, e: usize, h: usize, from: u64, to: u64| -> Option<Vec<String>> {
            let mut v: Vec<String> = lines[s..e].iter().map(|l| (*l).to_string()).collect();
            v[h - s] = renumber_header(lines[h], from, to)?;
            Some(v)
        };
        let (Some(new_first), Some(new_second)) = (
            block(b, b_end, second, nb, na),
            block(a, a_end, first, na, nb),
        ) else {
            continue;
        };
        // Blank lines at the end of the last block stay at the end.
        let trim = |mut v: Vec<String>| {
            let mut tail = 0;
            while v.last().is_some_and(|l| l.trim().is_empty()) {
                v.pop();
                tail += 1;
            }
            (v, tail)
        };
        let (nf, nf_tail) = trim(new_first);
        let (ns, ns_tail) = trim(new_second);
        let gap = nf_tail.max(1);
        let mut joined = nf;
        joined.extend(std::iter::repeat_n(String::new(), gap));
        joined.extend(ns);
        joined.extend(std::iter::repeat_n(String::new(), ns_tail.min(gap)));
        let end_pos = if b_end < lines.len() {
            lsp_types::Position::new(b_end as u32, 0)
        } else {
            let last = lines.len() - 1;
            lsp_types::Position::new(last as u32, lines[last].encode_utf16().count() as u32)
        };
        let mut new_text = joined.join("\n");
        if b_end < lines.len() {
            new_text.push('\n');
        }
        out.push(lsp_types::CodeAction {
            title: format!("Move run case {number} {word}"),
            kind: Some(lsp_types::CodeActionKind::REFACTOR),
            edit: Some(lsp_types::WorkspaceEdit {
                changes: Some(
                    std::iter::once((
                        uri.clone(),
                        vec![lsp_types::TextEdit::new(
                            lsp_types::Range::new(lsp_types::Position::new(a as u32, 0), end_pos),
                            new_text,
                        )],
                    ))
                    .collect(),
                ),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    out
}

/// T2494: a code action on a `Run case N:` header line: remove that
/// case's block (from its dashes line to the next case's dashes line, or
/// the end) and number each later case down by one, so the cases stay
/// 1, 2, 3, ... as AVL reads them. None off a header or for the only case.
pub fn run_remove_case(
    text: &str,
    uri: &lsp_types::Uri,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    let lines = crate::layout::lsp_lines(text);
    let at = line as usize;
    let number = header_number(lines.get(at)?)?;
    let headers: Vec<usize> = (0..lines.len())
        .filter(|&k| header_number(lines[k]).is_some())
        .collect();
    if headers.len() < 2 {
        return None;
    }
    let (start, end) = case_block(&lines, at);
    let end_pos = if end < lines.len() {
        lsp_types::Position::new(end as u32, 0)
    } else {
        let last = lines.len() - 1;
        lsp_types::Position::new(last as u32, lines[last].encode_utf16().count() as u32)
    };
    let mut edits = vec![lsp_types::TextEdit::new(
        lsp_types::Range::new(lsp_types::Position::new(start as u32, 0), end_pos),
        String::new(),
    )];
    for &k in headers.iter().filter(|&&k| k > at) {
        let n = header_number(lines[k])?;
        if n <= number {
            continue;
        }
        let renumbered = renumber_header(lines[k], n, n - 1)?;
        let width = lines[k].encode_utf16().count() as u32;
        edits.push(lsp_types::TextEdit::new(
            lsp_types::Range::new(
                lsp_types::Position::new(k as u32, 0),
                lsp_types::Position::new(k as u32, width),
            ),
            renumbered,
        ));
    }
    Some(lsp_types::CodeAction {
        title: format!("Remove run case {number} (later cases move up one)"),
        kind: Some(lsp_types::CodeActionKind::REFACTOR),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), edits)).collect()),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// The lines `[start, end)` of the case whose header is line `at`: from
/// the dashes line above it (when there is one) to the dashes line of the
/// next case (or the end).
fn case_block(lines: &[&str], at: usize) -> (usize, usize) {
    let is_dashes = |l: &str| {
        let t = l.trim();
        t.len() >= 10 && t.chars().all(|c| c == '-')
    };
    let start = (0..at)
        .rev()
        .take_while(|&k| header_number(lines[k]).is_none())
        .find(|&k| is_dashes(lines[k]))
        .unwrap_or(at);
    let next = (at + 1..lines.len()).find(|&k| header_number(lines[k]).is_some());
    let end = match next {
        Some(n) => (at + 1..n)
            .rev()
            .find(|&k| is_dashes(lines[k]))
            .unwrap_or(n),
        None => lines.len(),
    };
    (start, end)
}

/// A header with its number `from` written as `to`, keeping the width
/// where the blanks before the number allow.
fn renumber_header(header: &str, from: u64, to: u64) -> Option<String> {
    let colon = header.find(':')?;
    let digits = format!("{from}");
    let pos = header[..colon].rfind(&digits)?;
    let new_digits = format!("{to}");
    let mut out = header[..pos].to_string();
    if new_digits.len() > digits.len() {
        let pad = new_digits.len() - digits.len();
        let spaces = out.len() - out.trim_end_matches(' ').len();
        out.truncate(out.len() - spaces.min(pad));
    } else {
        out.push_str(&" ".repeat(digits.len() - new_digits.len()));
    }
    out.push_str(&new_digits);
    out.push_str(&header[pos + digits.len()..]);
    Some(out)
}

/// T2491: a code action on a `Run case N:` header line: copy that case's
/// block (its dashes line through the line before the next case's dashes
/// line, or the end) to the end of the file, numbered one past the
/// highest case number. None off a header.
pub fn run_copy_case(text: &str, uri: &lsp_types::Uri, line: u32) -> Option<lsp_types::CodeAction> {
    let lines = crate::layout::lsp_lines(text);
    let at = line as usize;
    let number = header_number(lines.get(at)?)?;
    let (start, end) = case_block(&lines, at);
    let highest = (0..lines.len())
        .filter_map(|k| header_number(lines[k]))
        .max()
        .unwrap_or(number);
    let new_number = highest + 1;
    let mut block: Vec<String> = lines[start..end].iter().map(|l| (*l).to_string()).collect();
    while block.last().is_some_and(|l| l.is_empty()) {
        block.pop();
    }
    let h = at - start;
    block[h] = renumber_header(&block[h], number, new_number)?;
    let last = lines.len() - 1;
    let tail_empty = lines[last].is_empty();
    let insert_at =
        lsp_types::Position::new(last as u32, lines[last].encode_utf16().count() as u32);
    let mut new_text = String::new();
    if !tail_empty {
        new_text.push('\n');
    }
    new_text.push('\n');
    new_text.push_str(&block.join("\n"));
    new_text.push('\n');
    Some(lsp_types::CodeAction {
        title: format!("Copy run case {number} to a new run case {new_number}"),
        kind: Some(lsp_types::CodeActionKind::REFACTOR),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(
                std::iter::once((
                    uri.clone(),
                    vec![lsp_types::TextEdit::new(
                        lsp_types::Range::new(insert_at, insert_at),
                        new_text,
                    )],
                ))
                .collect(),
            ),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// T2489: the range of the title of a `Run case N:` header at `pos`:
/// from the first non-blank after the colon to the last one, or the empty
/// range after the colon's blanks for an untitled case. None when `pos` is
/// not after the colon of a header.
pub fn run_title_range(text: &str, pos: lsp_types::Position) -> Option<lsp_types::Range> {
    let lines = crate::layout::lsp_lines(text);
    let line = *lines.get(pos.line as usize)?;
    header_number(line)?;
    let colon = line.find(':')?;
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    if pos.character <= col(colon) {
        return None;
    }
    let (s, e) = title_span(line, colon);
    Some(lsp_types::Range::new(
        lsp_types::Position::new(pos.line, col(s)),
        lsp_types::Position::new(pos.line, col(e)),
    ))
}

/// T2489: rename the title of the `Run case N:` header at `pos`. The title
/// and the blanks after it are replaced by the new title padded to the
/// same width (when it fits). Refused (Err) when the new title would pass
/// the 40 bytes after the colon that AVL reads (a byte per letter for a file
/// that is saved in Latin-1, `latin1`). `Ok(None)` off a title.
pub fn run_title_rename(
    text: &str,
    uri: &lsp_types::Uri,
    pos: lsp_types::Position,
    new_title: &str,
    latin1: bool,
) -> Result<Option<lsp_types::WorkspaceEdit>, String> {
    use volar_io::avl::avl_bytes;
    use volar_io::run::lines::TITLE_LEN;
    if run_title_range(text, pos).is_none() {
        return Ok(None);
    }
    let lines = crate::layout::lsp_lines(text);
    let line = lines[pos.line as usize];
    let colon = line.find(':').unwrap_or(0);
    let (s, _) = title_span(line, colon);
    let new_title = new_title.trim();
    let new_width = avl_bytes(new_title, latin1);
    if avl_bytes(&line[colon + 1..s], latin1) + new_width > TITLE_LEN {
        return Err(format!(
            "AVL reads only the {TITLE_LEN} bytes after the colon: `{new_title}` would be cut"
        ));
    }
    let blanks = avl_bytes(&line[s..], latin1).saturating_sub(new_width);
    let new = format!("{new_title}{}", " ".repeat(blanks));
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    let range = lsp_types::Range::new(
        lsp_types::Position::new(pos.line, col(s)),
        lsp_types::Position::new(pos.line, col(line.len())),
    );
    Ok(Some(lsp_types::WorkspaceEdit {
        changes: Some(
            std::iter::once((uri.clone(), vec![lsp_types::TextEdit::new(range, new)])).collect(),
        ),
        ..Default::default()
    }))
}

/// The byte span of a header's title after the colon at byte `colon`.
fn title_span(line: &str, colon: usize) -> (usize, usize) {
    let rest = &line[colon + 1..];
    let s = colon + 1 + (rest.len() - rest.trim_start().len());
    let e = colon + 1 + rest.trim_end().len();
    (s, e.max(s))
}

/// T2473: the range of the CONTROL name at `pos` of an `.avl` file, for
/// prepareRename; None off a control name.
pub fn control_name_range_in_avl(
    avl_text: &str,
    pos: lsp_types::Position,
) -> Option<lsp_types::Range> {
    use crate::variables::{Kind, occurrences};
    occurrences(avl_text)
        .into_iter()
        .find(|o| {
            o.kind == Kind::Control
                && o.range.start.line == pos.line
                && o.range.start.character <= pos.character
                && pos.character <= o.range.end.character
        })
        .map(|o| o.range)
}

/// T2473: the range of the control name at `pos` of a `.run` constraint
/// line, when the `.avl` text has a control of that name; None otherwise.
pub fn control_name_range_in_run(
    avl_text: &str,
    run_text: &str,
    pos: lsp_types::Position,
) -> Option<lsp_types::Range> {
    use crate::variables::{Kind, occurrences};
    let lines = crate::layout::lsp_lines(run_text);
    let line = *lines.get(pos.line as usize)?;
    let (name, s) = constraint_word_at(line, pos.character)?;
    occurrences(avl_text)
        .iter()
        .any(|o| o.kind == Kind::Control && o.name == name)
        .then(|| {
            let col = |b: usize| line[..b].encode_utf16().count() as u32;
            lsp_types::Range::new(
                lsp_types::Position::new(pos.line, col(s)),
                lsp_types::Position::new(pos.line, col(s + name.len())),
            )
        })
}

/// T2471: rename from a `.run` constraint line: when the word at `pos`
/// (either side of the `->`) is a control of the `.avl` file, the edit
/// renaming it in both files ([`control_rename_from_avl`]). `Ok(None)` when
/// the word is not a control.
pub fn control_rename_from_run(
    (avl_text, avl_path): (&str, &Path),
    (run_text, run_path): (&str, &Path),
    polars: Option<(&str, &Path)>,
    pos: lsp_types::Position,
    new_name: &str,
) -> Result<Option<lsp_types::WorkspaceEdit>, String> {
    use crate::variables::{Kind, occurrences};
    let lines = crate::layout::lsp_lines(run_text);
    let Some(line) = lines.get(pos.line as usize) else {
        return Ok(None);
    };
    let Some((name, _)) = constraint_word_at(line, pos.character) else {
        return Ok(None);
    };
    let Some(hit) = occurrences(avl_text)
        .into_iter()
        .find(|o| o.kind == Kind::Control && o.name == name)
    else {
        return Ok(None);
    };
    control_rename_from_avl(
        (avl_text, avl_path),
        Beside {
            run: Some((run_text, run_path)),
            polars,
        },
        hit.range.start,
        new_name,
    )
}

/// The files beside a model that name its controls, each its text and its path.
#[derive(Debug, Clone, Copy, Default)]
pub struct Beside<'a> {
    /// The run cases.
    pub run: Option<(&'a str, &'a Path)>,
    /// The section polars' side file (T3074).
    pub polars: Option<(&'a str, &'a Path)>,
}

/// T2471: rename the CONTROL name at `pos` of the `.avl` file: every
/// occurrence of that control in the `.avl` file, every constraint
/// line of the `.run` file (when given) naming it on either side of the
/// `->`, padded so the `->` and `=` keep their columns where the new name
/// fits, and the flap lines of the side file
/// ([`crate::side_file::flap_edits`], which may refuse the name). Refused (Err) for a name that is empty, holds a blank, has 16
/// or more characters (AVL never groups those) or is another control's name. `Ok(None)` when
/// `pos` is not on a control name.
pub fn control_rename_from_avl(
    (avl_text, avl_path): (&str, &Path),
    beside: Beside<'_>,
    pos: lsp_types::Position,
    new_name: &str,
) -> Result<Option<lsp_types::WorkspaceEdit>, String> {
    use crate::variables::{Kind, occurrences};
    let all = occurrences(avl_text);
    let Some(hit) = all.iter().find(|o| {
        o.kind == Kind::Control
            && o.range.start.line == pos.line
            && o.range.start.character <= pos.character
            && pos.character <= o.range.end.character
    }) else {
        return Ok(None);
    };
    if new_name.is_empty() || new_name.chars().any(char::is_whitespace) {
        return Err(format!(
            "`{new_name}` is not a control name: AVL reads a name up to its first blank"
        ));
    }
    if new_name.chars().count() >= 16 {
        return Err(format!(
            "`{new_name}` has 16 or more characters: AVL keeps 16 and then never matches the name on the control's other CONTROL lines"
        ));
    }
    if all
        .iter()
        .any(|o| o.kind == Kind::Control && o.variable != hit.variable && o.name == new_name)
    {
        return Err(format!("a control named `{new_name}` exists already"));
    }
    let avl_uri =
        crate::diagnostics::path_to_uri(avl_path).ok_or("the .avl file has no address")?;
    let avl_edits: Vec<lsp_types::TextEdit> = all
        .iter()
        .filter(|o| o.kind == Kind::Control && o.variable == hit.variable)
        .map(|o| lsp_types::TextEdit::new(o.range, new_name.to_string()))
        .collect();
    let mut changes = vec![(avl_uri, avl_edits)];
    if let Some((run_text, run_path)) = beside.run
        && let Some(run_uri) = crate::diagnostics::path_to_uri(run_path)
    {
        let mut edits = Vec::new();
        for (k, line) in crate::layout::lsp_lines(run_text).into_iter().enumerate() {
            let Some(arrow) = line.find("->") else {
                continue;
            };
            let Some(eq) = line[arrow..].find('=').map(|e| arrow + e) else {
                continue;
            };
            for (from, to) in [(0, arrow), (arrow + 2, eq)] {
                let part = &line[from..to];
                if part.trim() != hit.name {
                    continue;
                }
                // The field: the name and the blanks after it, up to `->` or `=`.
                let s = from + (part.len() - part.trim_start().len());
                let width = to - s;
                let new = if new_name.len() < width {
                    format!("{new_name:<width$}")
                } else {
                    format!("{new_name} ")
                };
                let col = |b: usize| line[..b].encode_utf16().count() as u32;
                edits.push(lsp_types::TextEdit::new(
                    lsp_types::Range::new(
                        lsp_types::Position::new(k as u32, col(s)),
                        lsp_types::Position::new(k as u32, col(to)),
                    ),
                    new,
                ));
            }
        }
        if !edits.is_empty() {
            changes.push((run_uri, edits));
        }
    }
    if let Some((text, path)) = beside.polars
        && let Some(uri) = crate::diagnostics::path_to_uri(path)
    {
        let edits = crate::side_file::flap_edits((text, path), avl_text, &hit.name, new_name)?;
        if !edits.is_empty() {
            changes.push((uri, edits));
        }
    }
    Ok(Some(lsp_types::WorkspaceEdit {
        changes: Some(changes.into_iter().collect()),
        ..Default::default()
    }))
}

/// The trimmed word of a constraint line under UTF-16 column `ch`: the
/// variable (before `->`) or the constraint name (between `->` and `=`),
/// with its byte start.
fn constraint_word_at(line: &str, ch: u32) -> Option<(&str, usize)> {
    let arrow = line.find("->")?;
    let eq = arrow + line[arrow..].find('=')?;
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    for (from, to) in [(0, arrow), (arrow + 2, eq)] {
        let part = &line[from..to];
        let s = from + (part.len() - part.trim_start().len());
        let e = from + part.trim_end().len();
        if s < e && col(s) <= ch && ch <= col(e) {
            return Some((&line[s..e], s));
        }
    }
    None
}

/// T2481: document highlights for the word of a constraint line at `pos`
/// (the variable or the constraint name): every constraint line of the
/// file naming it on either side of the `->`. Nothing off such a word or
/// on a flight variable or a constraint AVL names itself (`alpha`, `CL`,
/// ...), since those are on every case.
pub fn run_highlights(text: &str, pos: lsp_types::Position) -> Vec<lsp_types::DocumentHighlight> {
    const AVL_NAMES: [&str; 10] = [
        "alpha",
        "beta",
        "pb/2V",
        "qc/2V",
        "rb/2V",
        "CL",
        "CY",
        "Cl roll mom",
        "Cm pitchmom",
        "Cn yaw  mom",
    ];
    let lines = crate::layout::lsp_lines(text);
    let Some(line) = lines.get(pos.line as usize) else {
        return Vec::new();
    };
    let Some((name, _)) = constraint_word_at(line, pos.character) else {
        return Vec::new();
    };
    if AVL_NAMES.contains(&name) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        let Some(arrow) = l.find("->") else {
            continue;
        };
        let Some(eq) = l[arrow..].find('=').map(|e| arrow + e) else {
            continue;
        };
        for (n, (from, to)) in [(0, arrow), (arrow + 2, eq)].into_iter().enumerate() {
            let part = &l[from..to];
            if part.trim() != name {
                continue;
            }
            let s = from + (part.len() - part.trim_start().len());
            let col = |b: usize| l[..b].encode_utf16().count() as u32;
            out.push(lsp_types::DocumentHighlight {
                range: lsp_types::Range::new(
                    lsp_types::Position::new(k as u32, col(s)),
                    lsp_types::Position::new(k as u32, col(s + name.len())),
                ),
                // The variable a case sets is written; a constraint read.
                kind: Some(if n == 0 {
                    lsp_types::DocumentHighlightKind::WRITE
                } else {
                    lsp_types::DocumentHighlightKind::READ
                }),
            });
        }
    }
    out
}

/// T2479: Find All References on a control name of a `.run` constraint
/// line: its CONTROL lines in the `.avl` file beside it (when
/// `include_declaration`), then every constraint line of this `.run` text
/// naming it. Empty when the word is not a control of the `.avl` file.
pub fn run_control_references(
    run_text: &str,
    run_path: &Path,
    pos: lsp_types::Position,
    include_declaration: bool,
) -> Vec<lsp_types::Location> {
    use crate::variables::{Kind, occurrences};
    let lines = crate::layout::lsp_lines(run_text);
    let Some(line) = lines.get(pos.line as usize) else {
        return Vec::new();
    };
    let Some((name, _)) = constraint_word_at(line, pos.character) else {
        return Vec::new();
    };
    let avl_path = volar_io::case::companion_path(run_path, "avl");
    let Some(avl_text) = std::fs::read(&avl_path).ok().map(|b| file_text(&b)) else {
        return Vec::new();
    };
    let (Some(avl_uri), Some(run_uri)) = (
        crate::diagnostics::path_to_uri(&avl_path),
        crate::diagnostics::path_to_uri(run_path),
    ) else {
        return Vec::new();
    };
    let controls: Vec<_> = occurrences(&avl_text)
        .into_iter()
        .filter(|o| o.kind == Kind::Control && o.name == name)
        .collect();
    if controls.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<lsp_types::Location> = if include_declaration {
        controls
            .iter()
            .map(|o| lsp_types::Location::new(avl_uri.clone(), o.range))
            .collect()
    } else {
        Vec::new()
    };
    for (k, l) in lines.iter().enumerate() {
        let Some(arrow) = l.find("->") else {
            continue;
        };
        let Some(eq) = l[arrow..].find('=').map(|e| arrow + e) else {
            continue;
        };
        for (from, to) in [(0, arrow), (arrow + 2, eq)] {
            let part = &l[from..to];
            if part.trim() != name {
                continue;
            }
            let s = from + (part.len() - part.trim_start().len());
            let col = |b: usize| l[..b].encode_utf16().count() as u32;
            out.push(lsp_types::Location::new(
                run_uri.clone(),
                lsp_types::Range::new(
                    lsp_types::Position::new(k as u32, col(s)),
                    lsp_types::Position::new(k as u32, col(s + name.len())),
                ),
            ));
        }
    }
    out
}

/// T2469: for the CONTROL name at `pos` of the `.avl` file at `avl_path`,
/// each constraint line of the `.run` file of the same name beside it that
/// names that control (on either side of the `->`), as the name's range.
pub fn control_uses_in_run(
    avl_text: &str,
    avl_path: &Path,
    pos: lsp_types::Position,
) -> Vec<lsp_types::Location> {
    use crate::variables::{Kind, occurrences};
    let Some(hit) = occurrences(avl_text).into_iter().find(|o| {
        o.kind == Kind::Control
            && o.range.start.line == pos.line
            && o.range.start.character <= pos.character
            && pos.character < o.range.end.character
    }) else {
        return Vec::new();
    };
    let run_path = volar_io::case::companion_path(avl_path, "run");
    let Ok(bytes) = std::fs::read(&run_path) else {
        return Vec::new();
    };
    let Some(uri) = crate::diagnostics::path_to_uri(&run_path) else {
        return Vec::new();
    };
    let text = file_text(&bytes);
    let mut out = Vec::new();
    for (k, line) in crate::layout::lsp_lines(&text).into_iter().enumerate() {
        let Some(arrow) = line.find("->") else {
            continue;
        };
        let Some(eq) = line[arrow..].find('=').map(|e| arrow + e) else {
            continue;
        };
        for (from, to) in [(0, arrow), (arrow + 2, eq)] {
            let part = &line[from..to];
            if part.trim() != hit.name {
                continue;
            }
            let s = from + (part.len() - part.trim_start().len());
            let col = |b: usize| line[..b].encode_utf16().count() as u32;
            out.push(lsp_types::Location::new(
                uri.clone(),
                lsp_types::Range::new(
                    lsp_types::Position::new(k as u32, col(s)),
                    lsp_types::Position::new(k as u32, col(s + hit.name.len())),
                ),
            ));
        }
    }
    out
}

/// T2466: Go to Definition on a control name in a constraint line (on
/// either side of the `->`, before the `=`): the name on each CONTROL
/// line of the `.avl` file of the same name beside `path` that defines it.
pub fn run_definition(
    text: &str,
    path: Option<&Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::GotoDefinitionResponse> {
    let lines = crate::layout::lsp_lines(text);
    let line = *lines.get(pos.line as usize)?;
    let arrow = line.find("->")?;
    let eq = arrow + line[arrow..].find('=')?;
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    // The word under the cursor: the variable, or the constraint name.
    let (start, end) = if pos.character < col(arrow) {
        let s = line.len() - line.trim_start().len();
        (s, line[..arrow].trim_end().len())
    } else if pos.character < col(eq) {
        let rest = &line[arrow + 2..eq];
        let s = arrow + 2 + (rest.len() - rest.trim_start().len());
        (s, arrow + 2 + rest.trim_end().len())
    } else {
        return None;
    };
    if start >= end || pos.character < col(start) || pos.character >= col(end) {
        return None;
    }
    let name = &line[start..end];
    let avl = volar_io::case::companion_path(path?, "avl");
    let model = std::fs::read(&avl).ok()?;
    let uri = crate::diagnostics::path_to_uri(&avl)?;
    let found = control_places(&file_text(&model), &uri, name);
    (!found.is_empty()).then_some(lsp_types::GotoDefinitionResponse::Array(found))
}

/// The name on each of the data lines under a `CONTROL` of the `.avl` text
/// `model` at `uri` that names the control `name`.
pub(crate) fn control_places(
    model: &str,
    uri: &lsp_types::Uri,
    name: &str,
) -> Vec<lsp_types::Location> {
    let model_lines = crate::layout::lsp_lines(model);
    let mut found = Vec::new();
    let mut k = 0;
    while k < model_lines.len() {
        let key = model_lines[k].trim_start();
        if key.len() >= 4 && key[..4].eq_ignore_ascii_case("CONT") {
            // The data line: the next one that is not blank or a comment.
            let Some(d) = (k + 1..model_lines.len()).find(|&j| {
                let l = model_lines[j].trim_start();
                !l.is_empty() && !l.starts_with('#') && !l.starts_with('!')
            }) else {
                break;
            };
            let data = model_lines[d];
            let lead = data.len() - data.trim_start().len();
            let word = data.split_whitespace().next().unwrap_or("");
            if word == name {
                let s = data[..lead].encode_utf16().count() as u32;
                let e = s + word.encode_utf16().count() as u32;
                found.push(lsp_types::Location::new(
                    uri.clone(),
                    lsp_types::Range::new(
                        lsp_types::Position::new(d as u32, s),
                        lsp_types::Position::new(d as u32, e),
                    ),
                ));
            }
            k = d;
        }
        k += 1;
    }
    found
}

/// T2417: hover before the `=` of a `.run` constraint line (`alpha ->
/// CL = 0.5`): what the variable is and how the case fixes it, set
/// directly or driven until the constraint reaches the value, in words
/// for AVL's five flight variables and ten constraints; any other name is
/// a control of the model.
pub fn run_line_hover(text: &str, pos: lsp_types::Position) -> Option<lsp_types::Hover> {
    let lines = crate::layout::lsp_lines(text);
    let line = *lines.get(pos.line as usize)?;
    let (variable, rest) = line.split_once("->")?;
    let (constraint, value) = rest.split_once('=')?;
    let (variable, constraint, value) = (variable.trim(), constraint.trim(), value.trim());
    let eq_byte = line.find("->")? + 2 + rest.find('=')?;
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    if variable.is_empty() || pos.character > col(eq_byte) {
        return None;
    }
    let value_word = value.split_whitespace().next().unwrap_or("");
    let first = line.len() - line.trim_start().len();
    let end =
        eq_byte + 1 + rest[rest.find('=')? + 1..].find(value_word).unwrap_or(0) + value_word.len();
    let what = match variable {
        "alpha" => "the angle of attack, in degrees",
        "beta" => "the sideslip angle, in degrees",
        "pb/2V" => "the nondimensional roll rate p b/2V",
        "qc/2V" => "the nondimensional pitch rate q c/2V",
        "rb/2V" => "the nondimensional yaw rate r b/2V",
        _ => "a control deflection of the model, in degrees",
    };
    let target = match constraint {
        "CL" => Some("the lift coefficient CL"),
        "CY" => Some("the side-force coefficient CY"),
        "Cl roll mom" => Some("the rolling moment coefficient Cl"),
        "Cm pitchmom" => Some("the pitching moment coefficient Cm"),
        "Cn yaw  mom" => Some("the yawing moment coefficient Cn"),
        _ => None,
    };
    let how = if constraint == variable {
        format!("Set directly to {value_word}.")
    } else {
        match target {
            Some(t) => format!("Driven until {t} is {value_word} (a trim)."),
            None => format!("Driven until {constraint} is {value_word} (a trim)."),
        }
    };
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::PlainText,
            value: format!("{variable}: {what}. {how}"),
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(pos.line, col(first)),
            lsp_types::Position::new(pos.line, col(end.min(line.len()))),
        )),
    })
}

/// T2419: hover on the name of a `.run` parameter line (`velocity  =
/// 5.6 m/s`): the parameter in words and its unit as AVL writes it with
/// the `.mass` file beside the `.run` file at `path` (AVL's default names
/// without one), and a note when the line's own unit differs from it.
pub fn run_parameter_hover(
    text: &str,
    path: Option<&Path>,
    pos: lsp_types::Position,
) -> Option<lsp_types::Hover> {
    use volar_io::run::tables::{Parameter, UnitNames};
    let lines = crate::layout::lsp_lines(text);
    let line = *lines.get(pos.line as usize)?;
    if line.contains("->") {
        return None;
    }
    let (name, rest) = line.split_once('=')?;
    let eq = name.len();
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    if pos.character > col(eq) {
        return None;
    }
    let name = name.trim();
    let parameter = Parameter::ALL
        .into_iter()
        .find(|p| String::from_utf8_lossy(&p.name()).trim_end() == name)?;
    let words = parameter_words(parameter);
    let mass_file = path.and_then(|p| {
        volar_io::mass::read_mass_file(&volar_io::case::companion_path(p, "mass")).ok()
    });
    let units = mass_file
        .as_ref()
        .map_or_else(UnitNames::default, UnitNames::from_mass);
    let unit = parameter.unit(&units);
    let written = rest.split_whitespace().nth(1).unwrap_or("");
    let si_words = mass_file
        .as_ref()
        .and_then(|m| si_value_words(parameter, m, rest))
        .unwrap_or_default();
    let mut body = if unit.is_empty() {
        format!("{name}: {words}.")
    } else {
        format!("{name}: {words}, in {unit}.")
    };
    if written != unit {
        let said = if written.is_empty() {
            "no unit".to_string()
        } else if written.chars().any(char::is_control) {
            // T2547: NUL bytes where AVL wrote no unit (vanilla.run).
            "unprintable bytes where the unit goes".to_string()
        } else {
            format!("`{written}`")
        };
        body.push_str(&format!(
            " The line says {said}; AVL 3.52 writes {} with the .mass file beside it.",
            if unit.is_empty() {
                "none".to_string()
            } else {
                format!("`{unit}`")
            }
        ));
    }
    body.push_str(&si_words);
    // T2502: when the value is the one AVL starts a new run case with.
    if let (Some(p), Some(value)) = (
        path,
        rest.split_whitespace()
            .next()
            .and_then(|v| v.parse::<f64>().ok()),
    ) && let Some((default, whence)) = parameter_default(parameter, p)
        && (value - default).abs() <= 1e-6 * default.abs().max(1e-30)
    {
        body.push_str(&format!(
            " This is the value AVL 3.52 starts a new run case with ({whence})."
        ));
    }
    let first = line.len() - line.trim_start().len();
    Some(lsp_types::Hover {
        contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
            kind: lsp_types::MarkupKind::PlainText,
            value: body,
        }),
        range: Some(lsp_types::Range::new(
            lsp_types::Position::new(pos.line, col(first)),
            lsp_types::Position::new(pos.line, col(first + name.len())),
        )),
    })
}

/// T2525: " In SI units: 76.2 m/s." for a parameter whose unit the
/// `.mass` file names in known non-SI units (ft, slug, ...): the value
/// times [`crate::mass::named_si_scale`]; X_cg, Y_cg and Z_cg (in Lunit)
/// also times the Lunit value.
fn si_value_words(
    parameter: volar_io::run::tables::Parameter,
    mass: &volar_io::mass::MassFile,
    rest: &str,
) -> Option<String> {
    let (value, si) = si_value(parameter, mass, rest)?;
    Some(format!(
        " In SI units: {} {si}.",
        crate::mass::short_number(value)
    ))
}

/// T2525: the value of a parameter line (`rest` is the text after `=`)
/// in SI units, and that unit, as [`si_value_words`] says it.
fn si_value(
    parameter: volar_io::run::tables::Parameter,
    mass: &volar_io::mass::MassFile,
    rest: &str,
) -> Option<(f64, &'static str)> {
    use volar_io::run::tables::Parameter::*;
    let value: f64 = rest.split_whitespace().next()?.parse().ok()?;
    let (l, m, t, si, lunit) = match parameter {
        Velocity => (1, 0, -1, "m/s", 1.0),
        Density => (-3, 1, 0, "kg/m^3", 1.0),
        Gravity => (1, 0, -2, "m/s^2", 1.0),
        TurnRadius => (1, 0, 0, "m", 1.0),
        XCg | YCg | ZCg => (1, 0, 0, "m", mass.length_unit.value),
        Mass => (0, 1, 0, "kg", 1.0),
        Ixx | Iyy | Izz | Ixy | Iyz | Izx => (2, 1, 0, "kg-m^2", 1.0),
        _ => return None,
    };
    let scale = crate::mass::named_si_scale(mass, l, m, t)?;
    Some((value * lunit * scale, si))
}

/// T2528: at the end of each parameter line inside `range` whose value the
/// parameter hover gives in SI units (a `.mass` file beside it naming
/// `ft`, `slug`, ...), that value ("= 19.6717 m/s").
pub fn run_si_hints(
    text: &str,
    path: Option<&Path>,
    range: lsp_types::Range,
) -> Vec<lsp_types::InlayHint> {
    use volar_io::run::tables::Parameter;
    let Some(mass) = path.and_then(|p| {
        volar_io::mass::read_mass_file(&volar_io::case::companion_path(p, "mass")).ok()
    }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (row, line) in crate::layout::lsp_lines(text).into_iter().enumerate() {
        if line.contains("->") {
            continue;
        }
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let Some(parameter) = Parameter::ALL
            .into_iter()
            .find(|p| String::from_utf8_lossy(&p.name()).trim_end() == name)
        else {
            continue;
        };
        let Some((value, si)) = si_value(parameter, &mass, rest) else {
            continue;
        };
        let pos =
            lsp_types::Position::new(row as u32, line.trim_end().encode_utf16().count() as u32);
        if pos < range.start || pos >= range.end {
            continue;
        }
        out.push(lsp_types::InlayHint {
            position: pos,
            label: lsp_types::InlayHintLabel::String(format!(
                "= {} {si}",
                crate::mass::short_number(value)
            )),
            kind: None,
            text_edits: None,
            tooltip: Some(lsp_types::InlayHintTooltip::String(
                "In SI units, from the unit names of the .mass file beside it.".to_string(),
            )),
            padding_left: Some(true),
            padding_right: None,
            data: None,
        });
    }
    out
}

/// T2507: at the end of each parameter line inside `range` whose value is
/// not AVL's starting value for a new run case (the one the parameter hover
/// names), that value ("start 0"). The server gives them only with the
/// client's `volar.startValueHints` setting.
pub fn run_start_value_hints(
    text: &str,
    path: &Path,
    range: lsp_types::Range,
) -> Vec<lsp_types::InlayHint> {
    use volar_io::run::tables::Parameter;
    // Each parameter's default once: some read the files beside this one.
    let mut defaults: Vec<Option<Option<(f64, &'static str)>>> = vec![None; Parameter::ALL.len()];
    let mut out = Vec::new();
    for (row, line) in crate::layout::lsp_lines(text).into_iter().enumerate() {
        if line.contains("->") {
            continue;
        }
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let pos =
            lsp_types::Position::new(row as u32, line.trim_end().encode_utf16().count() as u32);
        if pos < range.start || pos >= range.end {
            continue;
        }
        let Some(at) = Parameter::ALL
            .iter()
            .position(|p| String::from_utf8_lossy(&p.name()).trim_end() == name)
        else {
            continue;
        };
        let Some((default, whence)) =
            *defaults[at].get_or_insert_with(|| parameter_default(Parameter::ALL[at], path))
        else {
            continue;
        };
        let Some(Ok(value)) = rest.split_whitespace().next().map(str::parse::<f64>) else {
            continue;
        };
        if is_default(value, default) {
            continue;
        }
        let start = crate::mass::short_number(default);
        out.push(lsp_types::InlayHint {
            position: pos,
            label: lsp_types::InlayHintLabel::String(format!("start {start}")),
            kind: None,
            text_edits: None,
            tooltip: Some(lsp_types::InlayHintTooltip::String(if whence == start {
                format!("AVL starts a new run case's {name} at {start}.")
            } else {
                format!("AVL starts a new run case's {name} at {start} ({whence}).")
            })),
            padding_left: Some(true),
            padding_right: None,
            data: None,
        });
    }
    out
}

/// Whether a parameter's value is AVL's starting value, to the six digits a
/// run file holds.
fn is_default(value: f64, default: f64) -> bool {
    (value - default).abs() <= 1e-6 * default.abs().max(1e-30)
}

/// T2504: a code action on a parameter line whose value is not AVL's
/// starting value (the one the parameter hover names): write that value as AVL's run
/// file writer does (Fortran G14.6), in the value's field.
pub fn run_reset_parameter(
    text: &str,
    uri: &lsp_types::Uri,
    path: &Path,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    use volar_io::run::tables::Parameter;
    let lines = crate::layout::lsp_lines(text);
    let l = *lines.get(line as usize)?;
    if l.contains("->") {
        return None;
    }
    let eq = l.find('=')?;
    let name = l[..eq].trim();
    let parameter = Parameter::ALL
        .into_iter()
        .find(|p| String::from_utf8_lossy(&p.name()).trim_end() == name)?;
    let (default, whence) = parameter_default(parameter, path)?;
    let rest = &l[eq + 1..];
    let token = rest.split_whitespace().next()?;
    let value: Option<f64> = token.parse().ok();
    if value.is_some_and(|v| is_default(v, default)) {
        return None;
    }
    let end = eq + 1 + rest.find(token)? + token.len();
    let width = end - (eq + 1);
    let g = volar_io::fortran_fmt::fortran_g(default, 14, 6);
    let g = g.trim();
    let new = if g.len() < width {
        format!("{g:>width$}")
    } else {
        format!(" {g}")
    };
    let col = |b: usize| l[..b].encode_utf16().count() as u32;
    let edit = lsp_types::TextEdit::new(
        lsp_types::Range::new(
            lsp_types::Position::new(line, col(eq + 1)),
            lsp_types::Position::new(line, col(end)),
        ),
        new,
    );
    Some(lsp_types::CodeAction {
        title: format!("Set {name} to AVL's starting value {g} ({whence})"),
        kind: Some(lsp_types::CodeActionKind::REFACTOR),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), vec![edit])).collect()),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// T2502: the value AVL 3.52 (avl.f, run case initialisation) gives a
/// parameter in a new run case, with where it comes from, for the run file
/// at `path` (its `.avl` and `.mass` files beside it). None for the mass,
/// the inertias and the viscous terms, which come from sums or inputs not
/// checked here, and when a needed file does not read.
fn parameter_default(
    parameter: volar_io::run::tables::Parameter,
    path: &Path,
) -> Option<(f64, &'static str)> {
    use volar_io::run::tables::Parameter as P;
    let header = || {
        let bytes = std::fs::read(volar_io::case::companion_path(path, "avl")).ok()?;
        volar_io::avl::parse_header(&file_text(&bytes)).ok()
    };
    let mass = || {
        let m = volar_io::case::companion_path(path, "mass");
        if m.exists() {
            volar_io::mass::read_mass_file(&m).ok()
        } else {
            Some(volar_io::mass::MassFile::default())
        }
    };
    Some(match parameter {
        P::Alpha
        | P::Beta
        | P::RollRate
        | P::PitchRate
        | P::YawRate
        | P::Cl
        | P::Bank
        | P::Elevation
        | P::Heading
        | P::Velocity
        | P::TurnRadius
        | P::LoadFactor => (0.0, "0"),
        P::Mach => (header()?.mach, "the .avl file's Mach"),
        P::Cd0 => (header()?.cdp.unwrap_or(0.0), "the .avl file's CDp"),
        P::XCg => (header()?.xyz_ref[0], "the .avl file's Xref"),
        P::YCg => (header()?.xyz_ref[1], "the .avl file's Yref"),
        P::ZCg => (header()?.xyz_ref[2], "the .avl file's Zref"),
        P::Gravity => (mass()?.gravity.value, "the .mass file's g, 1 without one"),
        P::Density => (mass()?.density.value, "the .mass file's rho, 1 without one"),
        _ => return None,
    })
}

/// What each run case parameter is (AVL's `PARNAM` order).
fn parameter_words(p: volar_io::run::tables::Parameter) -> &'static str {
    use volar_io::run::tables::Parameter::*;
    match p {
        Alpha => "the angle of attack",
        Beta => "the sideslip angle",
        RollRate => "the nondimensional roll rate p b/2V",
        PitchRate => "the nondimensional pitch rate q c/2V",
        YawRate => "the nondimensional yaw rate r b/2V",
        Cl => "the lift coefficient CL",
        Cd0 => "the baseline drag coefficient added to CD",
        Bank => "the bank angle",
        Elevation => "the elevation (climb) angle",
        Heading => "the heading angle",
        Mach => "the Mach number",
        Velocity => "the flight speed",
        Density => "the air density",
        Gravity => "the gravitational acceleration",
        TurnRadius => "the turn radius",
        LoadFactor => "the load factor",
        XCg => "the CG's x location",
        YCg => "the CG's y location",
        ZCg => "the CG's z location",
        Mass => "the airplane's mass",
        Ixx => "the moment of inertia Ixx about the CG",
        Iyy => "the moment of inertia Iyy about the CG",
        Izz => "the moment of inertia Izz about the CG",
        Ixy => "the product of inertia Ixy about the CG",
        Iyz => "the product of inertia Iyz about the CG",
        Izx => "the product of inertia Izx about the CG",
        ViscClA => "the viscous lift slope added to CL_alpha",
        ViscClU => "the viscous lift change with speed added to CL_u",
        ViscCmA => "the viscous pitching moment slope added to CM_alpha",
        ViscCmU => "the viscous pitching moment change with speed added to CM_u",
    }
}

/// T2422: completion between the `->` and the `=` of a `.run` constraint
/// line: AVL's ten constraint names in its order, then the controls of
/// the `.avl` file beside the `.run` file at `path` (as AVL keeps them, at
/// most 12 bytes). Each replaces the text from after the `->` to the
/// cursor with two blanks and the name, as AVL writes the line.
pub fn run_constraint_completion(
    text: &str,
    path: Option<&Path>,
    pos: lsp_types::Position,
) -> Vec<lsp_types::CompletionItem> {
    use volar_io::run::tables::Constraint;
    let lines = crate::layout::lsp_lines(text);
    let Some(line) = lines.get(pos.line as usize) else {
        return Vec::new();
    };
    let Some(arrow) = line.find("->") else {
        return Vec::new();
    };
    let col = |b: usize| line[..b].encode_utf16().count() as u32;
    let from = arrow + 2;
    let to = line[from..].find('=').map_or(line.len(), |e| from + e);
    if pos.character < col(from) || pos.character > col(to) {
        return Vec::new();
    }
    let mut names: Vec<(String, &str)> = Constraint::ALL
        .into_iter()
        .map(|c| {
            let name = String::from_utf8_lossy(&c.name()).trim_end().to_string();
            let words = match c {
                Constraint::Alpha => "the angle of attack itself",
                Constraint::Beta => "the sideslip angle itself",
                Constraint::RollRate => "the roll rate pb/2V itself",
                Constraint::PitchRate => "the pitch rate qc/2V itself",
                Constraint::YawRate => "the yaw rate rb/2V itself",
                Constraint::Cl => "the lift coefficient CL",
                Constraint::Cy => "the side-force coefficient CY",
                Constraint::RollMoment => "the rolling moment coefficient Cl",
                Constraint::PitchMoment => "the pitching moment coefficient Cm",
                Constraint::YawMoment => "the yawing moment coefficient Cn",
            };
            (name, words)
        })
        .collect();
    if let Some(avl) = path.map(|p| volar_io::case::companion_path(p, "avl")) {
        for name in run_control_names(&avl) {
            if !name.is_empty() && !names.iter().any(|(n, _)| *n == name) {
                names.push((name, "a control deflection of the model, in degrees"));
            }
        }
    }
    let range = lsp_types::Range::new(lsp_types::Position::new(pos.line, col(from)), pos);
    names
        .into_iter()
        .enumerate()
        .map(|(k, (name, words))| {
            let new_text = format!("  {name}");
            lsp_types::CompletionItem {
                label: name,
                kind: Some(lsp_types::CompletionItemKind::ENUM_MEMBER),
                detail: Some(words.to_string()),
                sort_text: Some(format!("{k:03}")),
                filter_text: Some(new_text.clone()),
                text_edit: Some(lsp_types::CompletionTextEdit::Edit(lsp_types::TextEdit {
                    range,
                    new_text,
                })),
                ..Default::default()
            }
        })
        .collect()
}

/// The `.avl` file beside the `.run` file `path`, when it loads.
pub(crate) fn model_beside(path: &Path) -> Option<volar_io::avl::AvlFile> {
    let avl = volar_io::case::companion_path(path, "avl");
    let dir = avl.parent().unwrap_or(Path::new(""));
    volar_geom::input::load_avl_bytes(&std::fs::read(&avl).ok()?, dir).ok()
}

/// T3572: a quick fix on the header of a run case that no command can trim
/// for want of constraint lines (T3566): add each, the variable held at 0
/// (`pb/2V -> pb/2V = 0`), in AVL's columns and after the line of the
/// variable before it in AVL's order. None where the lines are there and
/// AVL ignores one, or where the added ones would not be read as theirs (a
/// control whose name an earlier one contains).
pub fn run_add_constraints(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    use volar_geom::input::{IllPosedCase, MisreadControl};
    use volar_io::run::lines::{RunLine, RunLines};
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunTables, read_run_bytes};
    use volar_io::run::tables::{IVTOT, Slot, Variable};
    let path = path?;
    let file = model_beside(path)?;
    let controls = file.control_name_bytes();
    let names = RunNames::new(&controls);
    let ill_posed = |text: &str| {
        let bytes = crate::diagnostics::load_bytes(text, Some(path));
        let mut tables = RunTables::zeroed(controls.len());
        let report = read_run_bytes(&bytes, &names, &mut tables);
        let cases = IllPosedCase::all(&file, &bytes, &report, &tables);
        (cases, report.latin1)
    };
    let (cases, latin1) = ill_posed(text);
    let header = line as usize;
    let case = cases
        .into_iter()
        .find(|c| c.line == header + 1 && !c.missing.is_empty())?;
    // T3573: a control whose name AVL finds inside another's needs another
    // name, not a line.
    let misread = MisreadControl::of(&file);
    if (misread.iter()).any(|c| case.missing.contains(&(IVTOT + c.number - 1))) {
        return None;
    }
    let name = |iv: usize| {
        let bytes = match Variable::ALL.get(iv) {
            Some(v) => v.name().to_vec(),
            None => controls[iv - IVTOT][..controls[iv - IVTOT].len().min(12)].to_vec(),
        };
        let end = bytes.iter().rposition(|&b| b != b' ').map_or(0, |e| e + 1);
        volar_io::run::lines::text_of(&bytes[..end], latin1)
    };
    // The row of each variable's constraint line, as far as the case has them.
    let lines = crate::layout::lsp_lines(text);
    let names_read = names.clone().with_latin1(latin1);
    let mut state = RunLines::new();
    let mut rows: Vec<(usize, usize)> = Vec::new();
    for (row, l) in lines.iter().enumerate().skip(header) {
        match state.next_line(l) {
            RunLine::Constraint { variable, .. } => {
                let iv = match names_read.variable(&variable) {
                    Ok(Slot::Fixed(v)) => v as usize,
                    Ok(Slot::Control(n)) => IVTOT + n - 1,
                    Err(_) => continue,
                };
                rows.push((iv, row));
            }
            RunLine::Parameter { .. } | RunLine::Other => {}
            _ if row == header => {}
            _ => break,
        }
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let end =
        |row: usize| lsp_types::Position::new(row as u32, lines[row].encode_utf16().count() as u32);
    // The text to put at the end of each row.
    let mut added: Vec<(usize, String)> = Vec::new();
    for &iv in &case.missing {
        let before = rows.iter().filter(|(k, _)| *k < iv).map(|(_, row)| *row);
        let first = rows.iter().map(|(_, row)| *row).min();
        // The first of a case goes before the lines that it has, else under
        // the header, a blank line between.
        let (row, blank) = match (before.max(), first) {
            (Some(row), _) => (row, false),
            (None, Some(first)) => (first - 1, false),
            (None, None) => (header, true),
        };
        let name = name(iv);
        let new = format!("{eol} {name:<12} ->  {name:<12}=   0.00000");
        match added.iter_mut().find(|(at, _)| *at == row) {
            Some((_, text)) => text.push_str(&new),
            None => added.push((row, if blank { format!("{eol}{new}") } else { new })),
        }
    }
    let mut fixed = String::new();
    for (row, l) in lines.iter().enumerate() {
        fixed.push_str(l);
        for (_, new) in added.iter().filter(|(at, _)| *at == row) {
            fixed.push_str(new);
        }
        fixed.push_str(eol);
    }
    if ill_posed(&fixed).0.iter().any(|c| c.case == case.case) {
        return None;
    }
    let several = case.missing.iter().map(|&iv| format!("{} = 0", name(iv)));
    let title = format!("Add {}", volar_io::run::read::listed(several));
    let edits = added
        .into_iter()
        .map(|(row, new)| lsp_types::TextEdit::new(lsp_types::Range::new(end(row), end(row)), new))
        .collect();
    Some(lsp_types::CodeAction {
        title,
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), edits)).collect()),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// T3320: a quick fix on the header of a run case that leaves out what the
/// `.avl` file gives (T3319): write the missing parameter lines after the
/// case's last one (or its last constraint line, a blank line between), in
/// AVL's columns, with the unit AVL writes there and the `.avl` file's value
/// in full.
pub fn run_fill_left_out(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    let path = path?;
    let mass = volar_io::case::companion_path(path, "mass");
    fill_left_out(text, uri, path, (&model_beside(path)?, &mass), line)
}

/// [`run_fill_left_out`] of a run file read with the model `file` and the
/// units of the mass file `mass`, when that one reads.
pub(crate) fn fill_left_out(
    text: &str,
    uri: &lsp_types::Uri,
    path: &Path,
    (file, mass): (&volar_io::avl::AvlFile, &Path),
    line: u32,
) -> Option<lsp_types::CodeAction> {
    fills_left_out(text, path, (file, mass)).one(text, uri, line)
}

/// T3954: a second quick fix at such a header where two or more run cases
/// leave something out: [`run_fill_left_out`] for all of them in one edit.
pub fn run_fill_all_left_out(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    let path = path?;
    let mass = volar_io::case::companion_path(path, "mass");
    fills_left_out(text, path, (&model_beside(path)?, &mass)).every(text, uri, line, "")
}

/// What each run case of `text` leaves out of the model `file`'s values
/// (T3319), with the units of the mass file `mass`, when that one reads.
fn fills_left_out(
    text: &str,
    path: &Path,
    (file, mass): (&volar_io::avl::AvlFile, &Path),
) -> Fills {
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunTables, left_out, read_run_bytes};
    use volar_io::run::tables::UnitNames;
    let controls = file.control_name_bytes();
    let names = RunNames::new(&controls);
    let bytes = crate::diagnostics::load_bytes(text, Some(path));
    let report = read_run_bytes(&bytes, &names, &mut RunTables::zeroed(controls.len()));
    let cases = left_out(&bytes, &names, &report, &file.header).into_iter();
    let cases =
        cases.filter_map(|c| Some((u32::try_from(c.line).ok()?.checked_sub(1)?, c.parameters)));
    Fills {
        cases: cases.collect(),
        units: volar_io::mass::read_mass_file(mass)
            .map_or_else(|_| UnitNames::default(), |m| UnitNames::from_mass(&m)),
        source: "the .avl file".to_string(),
    }
}

/// Parameters of a run case with their values, to write into it.
type Values = Vec<(volar_io::run::tables::Parameter, f64)>;

/// The quick fix "Add ... from `source`" that writes `parameters` into the run
/// case with its header on `line`.
fn add_parameters(
    text: &str,
    uri: &lsp_types::Uri,
    line: u32,
    parameters: &[(volar_io::run::tables::Parameter, f64)],
    units: &volar_io::run::tables::UnitNames,
    source: &str,
) -> lsp_types::CodeAction {
    let title = match parameters {
        [(p, value)] => format!(
            "Add {} = {value} from {source}",
            String::from_utf8_lossy(&p.name()).trim_end()
        ),
        several => format!(
            "Add {} from {source}",
            volar_io::run::read::listed(
                several
                    .iter()
                    .map(|(p, _)| { String::from_utf8_lossy(&p.name()).trim_end().to_string() })
            )
        ),
    };
    quick_fix(
        title,
        uri,
        vec![parameter_lines(text, line, parameters, units)],
    )
}

/// The quick fix `title` that makes `edits` in `uri`.
fn quick_fix(
    title: String,
    uri: &lsp_types::Uri,
    edits: Vec<lsp_types::TextEdit>,
) -> lsp_types::CodeAction {
    lsp_types::CodeAction {
        title,
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        edit: Some(lsp_types::WorkspaceEdit {
            changes: Some(std::iter::once((uri.clone(), edits)).collect()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `parameters` written after the last parameter line of the run case with its
/// header on `line` (or its last constraint line, a blank line between).
fn parameter_lines(
    text: &str,
    line: u32,
    parameters: &[(volar_io::run::tables::Parameter, f64)],
    units: &volar_io::run::tables::UnitNames,
) -> lsp_types::TextEdit {
    use volar_io::run::lines::{RunLine, RunLines};
    // The line to write them after.
    let lines = crate::layout::lsp_lines(text);
    let mut state = RunLines::new();
    let (mut parameter, mut constraint) = (None, None);
    for (row, l) in lines.iter().enumerate().skip(line as usize) {
        match state.next_line(l) {
            RunLine::Parameter { .. } => parameter = Some(row),
            RunLine::Constraint { .. } => constraint = Some(row),
            RunLine::Other => {}
            _ if row == line as usize => {}
            _ => break,
        }
    }
    let after = parameter.or(constraint).unwrap_or(line as usize);
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut new = String::new();
    if parameter.is_none() {
        new.push_str(eol);
    }
    for (p, value) in parameters {
        let name = p.name();
        let l = format!(
            " {}={:>14} {}",
            String::from_utf8_lossy(&name),
            value.to_string(),
            p.unit(units),
        );
        new.push_str(eol);
        new.push_str(l.trim_end());
    }
    let end = lsp_types::Position::new(after as u32, lines[after].encode_utf16().count() as u32);
    lsp_types::TextEdit::new(lsp_types::Range::new(end, end), new)
}

/// Values to write into the run cases of a file.
struct Fills {
    /// The line (from 0) of a case's header and its values, never none.
    cases: Vec<(u32, Values)>,
    units: volar_io::run::tables::UnitNames,
    /// What they come from.
    source: String,
}

impl Fills {
    /// The quick fix for the case with its header on `line`.
    fn one(&self, text: &str, uri: &lsp_types::Uri, line: u32) -> Option<lsp_types::CodeAction> {
        let (_, parameters) = self.cases.iter().find(|c| c.0 == line)?;
        let source = &self.source;
        Some(add_parameters(
            text,
            uri,
            line,
            parameters,
            &self.units,
            source,
        ))
    }

    /// T3951: the quick fix for every case, at the header of one of them,
    /// where there are two or more; `lack` says what they lack.
    fn every(
        &self,
        text: &str,
        uri: &lsp_types::Uri,
        line: u32,
        lack: &str,
    ) -> Option<lsp_types::CodeAction> {
        let (n, source) = (self.cases.len(), &self.source);
        if n < 2 || self.cases.iter().all(|c| c.0 != line) {
            return None;
        }
        let edits = self.cases.iter();
        let edits = edits.map(|(line, values)| parameter_lines(text, *line, values, &self.units));
        let title = format!("Add what {n} run cases lack{lack} from {source}");
        Some(quick_fix(title, uri, edits.collect()))
    }
}

/// What the `.mass` file beside the run file at `path` gives of the values that
/// each of its run cases lacks for its modes (T3848).
fn fills_from_mass(text: &str, path: &Path) -> Option<Fills> {
    use volar_io::run::mass::given_by;
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunTables, not_for_modes, parameters_given, read_run_bytes};
    use volar_io::run::tables::{Parameter as P, UnitNames};
    let model = model_beside(path)?;
    let beside = volar_io::case::companion_path(path, "mass");
    let mass = volar_io::mass::read_mass_file(&beside).ok()?;
    let controls = model.control_name_bytes();
    let names = RunNames::new(&controls);
    let bytes = crate::diagnostics::load_bytes(text, Some(path));
    let report = read_run_bytes(&bytes, &names, &mut RunTables::zeroed(controls.len()));
    let lacking = not_for_modes(&bytes, &names, &report, Some(&mass));
    let most = lacking.iter().map(|c| c.case).max()?;
    let given = parameters_given(&bytes, &names, &report, most);
    let of_case = lacking.into_iter().filter_map(|case| {
        let given = given.get(case.case - 1)?;
        let inertias = [P::Ixx, P::Iyy, P::Izz];
        let mut parameters = given_by(&mass, &case.parameters);
        if case.parameters.iter().any(|p| inertias.contains(p)) {
            let products = given_by(&mass, &[P::Ixy, P::Iyz, P::Izx]).into_iter();
            parameters.extend(products.filter(|(p, v)| !given[p.index() - 1] && *v != 0.0));
        }
        let line = u32::try_from(case.line.checked_sub(1)?).ok()?;
        (!parameters.is_empty()).then_some((line, parameters))
    });
    let source = beside.file_name()?.to_string_lossy().into_owned();
    Some(Fills {
        cases: of_case.collect(),
        units: UnitNames::from_mass(&mass),
        source,
    })
}

/// T3848: a quick fix on the header of a run case that lacks a value its
/// modes need (T3842; T3949: or all of them): write those that the `.mass`
/// file beside it has, with the numbers `MSET` gives a case: the density, the
/// gravity, the mass, the inertias and, with one of these, its products of
/// inertia that aren't zero, each only when that file really gives it. A speed
/// has no source.
pub fn run_fill_from_mass(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    fills_from_mass(text, path?)?.one(text, uri, line)
}

/// T3951: a second quick fix at such a header where two or more run cases lack
/// such values: [`run_fill_from_mass`] for all of them in one edit, as AVL's
/// `MSET 0` fills every case.
pub fn run_fill_all_from_mass(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    fills_from_mass(text, path?)?.every(text, uri, line, " for their modes")
}

/// T3956: the quick fix on the mark of T3855, at the header of the first case
/// of a file none of whose cases has the masses of the `.mass` file beside it:
/// that file's mass, inertias, center of gravity, density and gravity in every
/// case, as AVL's `MSET 0` puts them there, each only when the file really
/// gives it. A line that has the value already stays, as do all others; a
/// value that no line gives gets one, unless it is zero.
pub fn run_take_masses(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    line: u32,
) -> Option<lsp_types::CodeAction> {
    use volar_io::run::lines::{RunLine, RunLines};
    use volar_io::run::mass::{MSET_PARAMETERS, OtherMass, given_by};
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunTables, case_headers, parameters_given, read_run_bytes};
    use volar_io::run::tables::UnitNames;
    let path = path?;
    let model = model_beside(path)?;
    let beside = volar_io::case::companion_path(path, "mass");
    let mass = volar_io::mass::read_mass_file(&beside).ok()?;
    let controls = model.control_name_bytes();
    let names = RunNames::new(&controls);
    let bytes = crate::diagnostics::load_bytes(text, Some(path));
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(&bytes, &names, &mut tables);
    if OtherMass::of(&bytes, &names, &report, &tables, &mass)?.line != line as usize + 1 {
        return None;
    }
    let values = given_by(&mass, &MSET_PARAMETERS);
    let mut edits = Vec::new();
    let mut state = RunLines::new();
    for (row, l) in (0..).zip(crate::layout::lsp_lines(text)) {
        if let RunLine::Parameter { name, .. } = state.next_line(l)
            && let Ok(p) = names.parameter(&name)
            && let Some((_, v)) = values.iter().find(|(q, _)| *q == p)
            && let Some(equals) = l.find('=')
        {
            // The number, with the blanks before it.
            let rest = &l[equals + 1..];
            let start = rest.len() - rest.trim_start().len();
            let ends = |c: char| c.is_whitespace() || c.is_control() || c == ',';
            let end = rest[start..].find(ends).map_or(rest.len(), |n| start + n);
            if rest[start..end].parse() == Ok(*v) {
                continue;
            }
            let at = |b: usize| {
                let column = l[..equals + 1 + b].encode_utf16().count() as u32;
                lsp_types::Position::new(row, column)
            };
            let range = lsp_types::Range::new(at(0), at(end));
            edits.push(lsp_types::TextEdit::new(
                range,
                format!("{:>14}", v.to_string()),
            ));
        }
    }
    let given = parameters_given(&bytes, &names, &report, tables.nrun);
    let headers = case_headers(&bytes, report.latin1);
    let units = UnitNames::from_mass(&mass);
    for (k, given) in given.iter().enumerate() {
        let missing = values
            .iter()
            .filter(|(p, v)| !given[p.index() - 1] && *v != 0.0);
        let missing: Values = missing.copied().collect();
        if let Some((_, header)) = headers.iter().find(|(case, _)| *case == k + 1)
            && !missing.is_empty()
        {
            let row = u32::try_from(header - 1).ok()?;
            edits.push(parameter_lines(text, row, &missing, &units));
        }
    }
    let title = format!(
        "Put the masses of {} in every run case, as MSET 0 does",
        beside.file_name()?.to_string_lossy()
    );
    Some(quick_fix(title, uri, edits))
}

/// T2424: the marks of a `.run` editor `text` at `path`, as `volar check
/// FILE.run` gives them: a warning on each line RUNGET warns about or
/// skips and (T3566) on the header of a case that no command can trim, read
/// with the controls of the `.avl` file beside it, and an error where AVL
/// stops or reads no run case. None without a path, or
/// when that model does not load (its control names are then unknown).
pub fn run_diagnostics(text: &str, path: Option<&Path>) -> Vec<lsp_types::Diagnostic> {
    use lsp_types::DiagnosticSeverity as S;
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunGetError, RunTables, left_out, not_for_modes, read_run_bytes};
    let Some(path) = path else {
        return Vec::new();
    };
    let Some(file) = model_beside(path) else {
        return Vec::new();
    };
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let bytes = crate::diagnostics::load_bytes(text, Some(path));
    let names = RunNames::new(&controls);
    let report = read_run_bytes(&bytes, &names, &mut tables);
    let mut out: Vec<lsp_types::Diagnostic> = report
        .warnings
        .iter()
        .map(|w| crate::diagnostics::line_diagnostic(text, w.line, S::WARNING, &w.message()))
        .collect();
    let ill_posed = volar_geom::input::IllPosedCase::all(&file, &bytes, &report, &tables);
    out.extend(
        ill_posed
            .iter()
            .map(|c| crate::diagnostics::line_diagnostic(text, c.line, S::WARNING, &c.message())),
    );
    match &report.error {
        Some(RunGetError::ReadError { line, text: l }) => out.push(crate::diagnostics::line_diagnostic(
            text,
            *line,
            S::ERROR,
            &format!(
                "not a number: {l}; AVL 3.52 reads no run cases from the file and uses its default ones"
            ),
        )),
        Some(RunGetError::AvlCrash { line }) => out.push(crate::diagnostics::line_diagnostic(
            text,
            *line,
            S::ERROR,
            "a blank value or run-case index; AVL 3.52 stops with \"Fortran runtime error: End of file\"",
        )),
        None => {}
    }
    // T3319: what a case leaves out is 0, not the .avl file's, as information.
    out.extend(
        left_out(&bytes, &names, &report, &file.header)
            .iter()
            .map(|c| {
                crate::diagnostics::line_diagnostic(text, c.line, S::INFORMATION, &c.message())
            }),
    );
    // T3842: what a case with a mass lacks for `volar modes`; T3949: or beside a mass file.
    let beside = volar_io::case::companion_path(path, "mass");
    let mass = volar_io::mass::read_mass_file(&beside).ok();
    let mass_name = beside.file_name().unwrap_or_default().to_string_lossy();
    let mass = mass.as_ref().map(|m| (&*mass_name, m));
    let lacking = not_for_modes(&bytes, &names, &report, mass.map(|(_, m)| m));
    out.extend(lacking.iter().map(|c| {
        crate::diagnostics::line_diagnostic(text, c.line, S::INFORMATION, &c.message(mass))
    }));
    // T3938: that a case's center of gravity lies far outside the airplane.
    let far = volar_geom::far_center::FarCase::all(&file, &bytes, &names, &report, &tables, &[]);
    out.extend(
        far.iter()
            .map(|c| crate::diagnostics::line_diagnostic(text, c.line, S::INFORMATION, &c.message)),
    );
    // T3935: that no body has a case's inertias.
    let odd = volar_io::run::mass::OddInertia::all(&bytes, &names, &report, &tables);
    out.extend(
        odd.iter()
            .map(|c| crate::diagnostics::line_diagnostic(text, c.line, S::INFORMATION, &c.message)),
    );
    // T3855: that no case has the masses of the .mass file.
    if let Some((name, mass)) = mass
        && let Some(c) = volar_io::run::mass::OtherMass::of(&bytes, &names, &report, &tables, mass)
    {
        let message = c.message(name);
        out.push(crate::diagnostics::line_diagnostic(
            text,
            c.line,
            S::INFORMATION,
            &message,
        ));
    }
    // T2544: a unit AVL writes differently, as information.
    out.extend(differing_unit_diagnostics(text, path));
    out
}

/// T2544: an information diagnostic on each parameter line naming a unit
/// other than the one AVL 3.52 writes there with the `.mass` file beside
/// `path` (the lines [`run_fix_unit`] fixes). None without a `.mass` file:
/// AVL's default unit names would mark every unit.
fn differing_unit_diagnostics(text: &str, path: &Path) -> Vec<lsp_types::Diagnostic> {
    use volar_io::run::tables::{Parameter, UnitNames};
    let Ok(mass) = volar_io::mass::read_mass_file(&volar_io::case::companion_path(path, "mass"))
    else {
        return Vec::new();
    };
    let units = UnitNames::from_mass(&mass);
    let mut out = Vec::new();
    for (row, l) in crate::layout::lsp_lines(text).into_iter().enumerate() {
        if l.contains("->") {
            continue;
        }
        let Some((name, rest)) = l.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let Some(parameter) = Parameter::ALL
            .into_iter()
            .find(|p| String::from_utf8_lossy(&p.name()).trim_end() == name)
        else {
            continue;
        };
        let unit = parameter.unit(&units);
        let Some((start, written)) = differing_unit(l, rest, &unit) else {
            continue;
        };
        let col = |b: usize| l[..b].encode_utf16().count() as u32;
        out.push(lsp_types::Diagnostic {
            range: lsp_types::Range::new(
                lsp_types::Position::new(row as u32, col(start)),
                lsp_types::Position::new(row as u32, col(start + written.len())),
            ),
            severity: Some(lsp_types::DiagnosticSeverity::INFORMATION),
            source: Some(crate::diagnostics::SOURCE.to_string()),
            message: format!(
                "{name} is in {unit} with the .mass file beside it; the line says {written}"
            ),
            ..Default::default()
        });
    }
    out
}

/// T3849: the command that has the editor read a file, its one argument the
/// URI, as Latin-1, and its title.
pub const REOPEN_COMMAND: &str = "volar.reopenAsLatin1";
const REOPEN_TITLE: &str = "Reopen as Latin-1";

/// T3847: the command of [`run_save_as_utf8`]'s action, which the editor
/// runs: its one argument is the URI of the file to save as UTF-8.
pub const UTF8_COMMAND: &str = "volar.saveAsUtf8";

/// T3847: the quick fix on the mark of a `.run` editor `text` at `path` whose
/// file and the `.avl` file beside it are saved in different encodings
/// (T3846), on lines `first..=last`: save the Latin-1 one of the two as UTF-8.
pub fn run_save_as_utf8(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    (first, last): (u32, u32),
) -> Option<lsp_types::CodeAction> {
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunTables, RunWarningKind, read_run_bytes};
    let path = path?;
    let model = model_beside(path)?;
    let controls = model.control_name_bytes();
    let bytes = crate::diagnostics::load_bytes(text, Some(path));
    let report = read_run_bytes(
        &bytes,
        &RunNames::new(&controls),
        &mut RunTables::zeroed(controls.len()),
    );
    let latin1 = report.warnings.iter().find_map(|w| match w.kind {
        RunWarningKind::OtherEncoding { latin1, .. }
            if (first..=last).contains(&(w.line as u32 - 1)) =>
        {
            Some(latin1)
        }
        _ => None,
    })?;
    let (file, target) = if latin1 {
        (path.to_path_buf(), uri.clone())
    } else {
        let avl = volar_io::case::companion_path(path, "avl");
        let uri = crate::diagnostics::path_to_uri(&avl)?;
        (avl, uri)
    };
    let title = format!("Save {} as UTF-8", file.file_name()?.to_string_lossy());
    Some(lsp_types::CodeAction {
        title: title.clone(),
        kind: Some(lsp_types::CodeActionKind::QUICKFIX),
        is_preferred: Some(true),
        command: Some(lsp_types::Command {
            title,
            command: UTF8_COMMAND.to_string(),
            arguments: Some(vec![serde_json::json!(target)]),
        }),
        ..Default::default()
    })
}

/// T2425: quick fixes on lines `first..=last` of a `.run` editor `text`
/// at `path` that [`run_diagnostics`] marks "Ignoring unrecognized
/// variable" or "constraint": change the name to the nearest (edit
/// distance at most 2, up to 3 of them) of AVL's variables or constraints
/// and the controls of the `.avl` beside it, padded to the old name's
/// width so the `->` and `=` stay in their columns. Preferred when only
/// one is that near. T3849: a name with letters lost, because the editor
/// shows a Latin-1 file as UTF-8, gets "Reopen as Latin-1" instead.
pub fn run_name_fixes(
    text: &str,
    uri: &lsp_types::Uri,
    path: Option<&Path>,
    (first, last): (u32, u32),
) -> Vec<lsp_types::CodeAction> {
    use volar_io::run::tables::{Constraint, Variable};
    let Some(path) = path else {
        return Vec::new();
    };
    let marks = run_diagnostics(text, Some(path));
    let lost = std::fs::read(path).is_ok_and(|disk| volar_io::text::decode(&disk).latin1);
    let controls = run_control_names(&volar_io::case::companion_path(path, "avl"));
    let lines = crate::layout::lsp_lines(text);
    let mut out = Vec::new();
    for mark in &marks {
        let row = mark.range.start.line;
        if row < first || row > last {
            continue;
        }
        let constraint = mark.message.starts_with("Ignoring unrecognized constraint");
        if !constraint && !mark.message.starts_with("Ignoring unrecognized variable") {
            continue;
        }
        let Some(line) = lines.get(row as usize) else {
            continue;
        };
        let Some(arrow) = line.find("->") else {
            continue;
        };
        let (from, to) = if constraint {
            let from = arrow + 2;
            (
                from,
                line[from..].find('=').map_or(line.len(), |e| from + e),
            )
        } else {
            (0, arrow)
        };
        let segment = &line[from..to];
        let name = segment.trim();
        if name.is_empty() {
            continue;
        }
        // T3849: letters the editor could not read, not a wrong name. A change
        // of one would be saved with the others lost.
        if lost && name.contains('\u{fffd}') {
            out.push(lsp_types::CodeAction {
                title: REOPEN_TITLE.to_string(),
                kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                diagnostics: Some(vec![mark.clone()]),
                is_preferred: Some(true),
                command: Some(lsp_types::Command {
                    title: REOPEN_TITLE.to_string(),
                    command: REOPEN_COMMAND.to_string(),
                    arguments: Some(vec![serde_json::json!(uri)]),
                }),
                ..lsp_types::CodeAction::default()
            });
            continue;
        }
        let start = from + (segment.len() - segment.trim_start().len());
        // The name and its blanks up to the `->` or `=`, less one blank.
        let end = if segment.ends_with(' ') { to - 1 } else { to };
        let width = (end - start).max(name.len());
        let known: Vec<String> = if constraint {
            Constraint::ALL
                .iter()
                .map(|c| String::from_utf8_lossy(&c.name()).trim_end().to_string())
                .chain(controls.iter().cloned())
                .collect()
        } else {
            Variable::ALL
                .iter()
                .map(|v| String::from_utf8_lossy(&v.name()).trim_end().to_string())
                .chain(controls.iter().cloned())
                .collect()
        };
        let mut near: Vec<(usize, usize)> = known
            .iter()
            .enumerate()
            .map(|(k, n)| (crate::sweep::edit_distance(name, n), k))
            .filter(|&(d, _)| d <= 2)
            .collect();
        // T3846: the very name is there, saved in another encoding.
        if near.iter().any(|&(d, _)| d == 0) {
            continue;
        }
        near.sort_unstable();
        near.dedup_by_key(|&mut (_, k)| known[k].clone());
        let col = |b: usize| line[..b].encode_utf16().count() as u32;
        let range = lsp_types::Range::new(
            lsp_types::Position::new(row, col(start)),
            lsp_types::Position::new(row, col(end.max(start + name.len()))),
        );
        let preferred = near.len() == 1;
        for (_, k) in near.into_iter().take(3) {
            let new = format!("{:<width$}", known[k]);
            out.push(lsp_types::CodeAction {
                title: format!("Change to `{}`", known[k]),
                kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                edit: Some(lsp_types::WorkspaceEdit {
                    changes: Some(
                        std::iter::once((uri.clone(), vec![lsp_types::TextEdit::new(range, new)]))
                            .collect(),
                    ),
                    ..lsp_types::WorkspaceEdit::default()
                }),
                diagnostics: Some(vec![mark.clone()]),
                is_preferred: preferred.then_some(true),
                ..lsp_types::CodeAction::default()
            });
        }
    }
    out
}

/// T2429: the Outline of a `.run` file: each `Run case N: title` line,
/// spanning to its last line with text (dashes aside) before the next one, with its
/// constraint lines (`alpha`, detail `-> CL = 0.7`) and its parameter
/// lines (`velocity`, detail `= 5.64806 m/s`) as children, in file order.
#[allow(deprecated)] // DocumentSymbol::deprecated must still be given.
pub fn run_symbols(text: &str) -> Vec<lsp_types::DocumentSymbol> {
    use lsp_types::{DocumentSymbol, Position, Range, SymbolKind};
    let lines = crate::layout::lsp_lines(text);
    let width = |l: &str| l.encode_utf16().count() as u32;
    let heads: Vec<usize> = (0..lines.len())
        .filter(|&k| header_number(lines[k]).is_some())
        .collect();
    let mut out = Vec::new();
    for (n, &k) in heads.iter().enumerate() {
        let end = heads.get(n + 1).copied().unwrap_or(lines.len());
        // The case ends at its last line with text, not the dashes that
        // set off the next case.
        let last = (k..end)
            .rev()
            .find(|&j| !lines[j].trim().trim_start_matches('-').is_empty())
            .unwrap_or(k);
        let mut children = Vec::new();
        for (j, line) in lines.iter().enumerate().take(end).skip(k + 1) {
            let (name, detail, kind) = if let Some((v, rest)) = line.split_once("->") {
                let rest = rest.split_whitespace().collect::<Vec<_>>().join(" ");
                (v.trim(), format!("-> {rest}"), SymbolKind::FIELD)
            } else if let Some((p, rest)) = line.split_once('=') {
                let rest = rest.split_whitespace().collect::<Vec<_>>().join(" ");
                (p.trim(), format!("= {rest}"), SymbolKind::PROPERTY)
            } else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let first = (line.len() - line.trim_start().len()) as u32;
            let whole = Range::new(
                Position::new(j as u32, 0),
                Position::new(j as u32, width(line)),
            );
            children.push(DocumentSymbol {
                name: name.to_string(),
                detail: Some(detail),
                kind,
                tags: None,
                deprecated: None,
                range: whole,
                selection_range: Range::new(
                    Position::new(j as u32, first),
                    Position::new(j as u32, first + width(name)),
                ),
                children: None,
            });
        }
        let head = lines[k].trim();
        let first = (lines[k].len() - lines[k].trim_start().len()) as u32;
        out.push(DocumentSymbol {
            name: head.split_whitespace().collect::<Vec<_>>().join(" "),
            detail: None,
            kind: SymbolKind::NAMESPACE,
            tags: None,
            deprecated: None,
            range: Range::new(
                Position::new(k as u32, 0),
                Position::new(last as u32, width(lines[last])),
            ),
            selection_range: Range::new(
                Position::new(k as u32, first),
                Position::new(k as u32, first + width(head)),
            ),
            children: Some(children),
        });
    }
    out
}

/// T2430: one folding range per run case of a `.run` file, from its
/// header to its last line with text (the Outline's range, [`run_symbols`]);
/// none for a case of one line.
pub fn run_folding(text: &str) -> Vec<lsp_types::FoldingRange> {
    run_symbols(text)
        .into_iter()
        .filter(|s| s.range.end.line > s.range.start.line)
        .map(|s| lsp_types::FoldingRange {
            start_line: s.range.start.line,
            start_character: None,
            end_line: s.range.end.line,
            end_character: None,
            kind: Some(lsp_types::FoldingRangeKind::Region),
            collapsed_text: None,
        })
        .collect()
}

/// The control names of the model file `avl`, as a `.run` file has them:
/// their first 12 bytes. None when the model does not load.
fn run_control_names(avl: &Path) -> Vec<String> {
    let dir = avl.parent().unwrap_or(Path::new(""));
    let Ok(bytes) = std::fs::read(avl) else {
        return Vec::new();
    };
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let Ok(file) = volar_geom::input::load_avl_bytes(&bytes, dir) else {
        return Vec::new();
    };
    let name = |c: &&[u8]| {
        let name = volar_io::run::lines::text_of(&c[..c.len().min(12)], latin1);
        name.trim_end().to_string()
    };
    file.control_name_bytes().iter().map(name).collect()
}

/// The case number of a `Run case N:` line.
fn header_number(line: &str) -> Option<u64> {
    let rest = line.trim_start().strip_prefix("Run case")?;
    let (number, _) = rest.split_once(':')?;
    number.trim().parse().ok()
}

/// The run cases of the `.run` editor `text` at `path`, read with the
/// `.avl` file of the same name beside it ([`run_cases`]).
fn cases_beside(text: &str, path: &Path) -> Option<Vec<Value>> {
    let avl = volar_io::case::companion_path(path, "avl");
    let model = std::fs::read(&avl).ok()?;
    let answer = run_cases(&avl, &file_text(&model), Some(text));
    answer["cases"].as_array().cloned()
}

/// A run case's title and its trims, in the header hover's words.
fn case_words(case: &Value, number: u64) -> String {
    let mut body = format!(
        "Run case {number}: {}",
        case["title"].as_str().unwrap_or("")
    )
    .trim_end()
    .to_string();
    let constraints = case["constraints"].as_array().cloned().unwrap_or_default();
    if constraints.is_empty() {
        body.push_str("\n\nNo trims: every variable is set directly.");
    } else {
        body.push_str("\n\nTrims:");
        for c in constraints {
            body.push_str(&format!(
                "\n- {} -> {} = {}",
                c["variable"].as_str().unwrap_or(""),
                c["constraint"].as_str().unwrap_or(""),
                c["value"]
                    .as_f64()
                    .map_or_else(String::new, |v| v.to_string())
            ));
        }
    }
    body
}

/// The `volar/runCases` answer for the `.avl` file at `avl` with the
/// editor's `text`: `{"schema": 1, "run", "cases", "error"}`. `run` is the
/// companion `.run` file read (null when it can't be opened); `cases`
/// lists `{"number", "title", "trim"}` per run case as `volar runcases
/// --json` reads them (`trim`: the variables a constraint other than
/// their own value drives, named as AVL names them). Without a `.run`
/// file, or when AVL reads no case from it (a value that is not a
/// number), it is AVL's one default case, as `volar solve` uses it.
/// `error` says why there are no cases: the configuration doesn't load,
/// or AVL would stop on the `.run` file. `run_text` is the `.run` file's
/// editor text when it is open (T1619: read in place of the file on disk,
/// so the cases follow unsaved edits).
pub fn run_cases(avl: &Path, text: &str, run_text: Option<&str>) -> Value {
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunGetError, RunTables, read_run_bytes};
    use volar_io::run::tables::{
        Constraint, ICTOT, IVTOT, Parameter, UNNAMED, UnitNames, Variable,
    };

    let run = volar_io::case::companion_path(avl, "run");
    let run_name = run.display().to_string();
    let answer = |run: Value, cases: Vec<Value>, error: Option<String>| json!({"schema": 1, "run": run, "cases": cases, "error": error});
    let default =
        || vec![json!({"number": 1, "title": UNNAMED.trim(), "trim": [], "constraints": []})];
    let dir = avl.parent().unwrap_or(Path::new(""));
    let bytes = crate::diagnostics::load_bytes(text, Some(avl));
    let file = match volar_geom::input::load_avl_bytes(&bytes, dir) {
        Ok(f) => f,
        Err(e) => {
            return answer(
                Value::Null,
                Vec::new(),
                Some(format!("the .avl file doesn't load: {e}")),
            );
        }
    };
    let run_bytes = match run_text {
        Some(t) => crate::diagnostics::load_bytes(t, Some(&run)),
        None => match std::fs::read(&run) {
            Ok(b) => b,
            Err(_) => return answer(Value::Null, default(), None),
        },
    };
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(&run_bytes, &RunNames::new(&controls), &mut tables);
    match &report.error {
        Some(RunGetError::AvlCrash { line }) => {
            return answer(
                run_name.clone().into(),
                Vec::new(),
                Some(format!(
                    "{run_name}:{line}: a blank value or run-case index; AVL 3.52 stops with \
                     \"Fortran runtime error: End of file\""
                )),
            );
        }
        Some(RunGetError::ReadError { .. }) => return answer(run_name.into(), default(), None),
        None => {}
    }
    if tables.nrun == 0 {
        return answer(run_name.into(), default(), None);
    }
    let name = |bytes: &[u8]| {
        let end = bytes.iter().rposition(|&b| b != b' ').map_or(0, |e| e + 1);
        volar_io::run::lines::text_of(&bytes[..end], report.latin1)
    };
    // T1718: the unit names of the `.mass` file beside the `.avl` file.
    let mass = volar_io::mass::read_mass_file(&volar_io::case::companion_path(avl, "mass"));
    let units = mass
        .as_ref()
        .map_or_else(|_| UnitNames::default(), UnitNames::from_mass);
    let time = mass.as_ref().map_or("Tunit", |m| m.time_unit.unit.as_str());
    let variable = |k: usize| {
        if k < IVTOT {
            name(&Variable::ALL[k].name())
        } else {
            let c = controls[k - IVTOT];
            name(&c[..c.len().min(12)])
        }
    };
    let constraint = |ic: usize| {
        if ic <= ICTOT {
            name(&Constraint::ALL[ic - 1].name())
        } else {
            let c = controls[ic - ICTOT - 1];
            name(&c[..c.len().min(12)])
        }
    };
    let title = |ir: usize| {
        tables.titles[ir]
            .as_deref()
            .unwrap_or(UNNAMED)
            .trim()
            .to_string()
    };
    // T2835: run case `ir`'s constraint on variable `k` and its target.
    let target = |ir: usize, k: usize| {
        let ic = tables.icon[ir][k];
        (ic, (ic > 0).then(|| tables.conval[ir][ic - 1]))
    };
    // T3571: why no command can trim a case, where none can.
    let ill_posed = volar_geom::input::IllPosedCase::all(&file, &run_bytes, &report, &tables);
    // The same constraint and value (a NaN is the same as a NaN).
    let same = |a: (usize, Option<f64>), b: (usize, Option<f64>)| {
        let nan = |v: Option<f64>| v.is_some_and(f64::is_nan);
        a.0 == b.0 && (a.1 == b.1 || (nan(a.1) && nan(b.1)))
    };
    let cases = (0..tables.nrun)
        .map(|ir| {
            let trim: Vec<String> = tables
                .trimmed_variables(ir)
                .into_iter()
                .map(variable)
                .collect();
            // T2835: the constraints that tell the case from the others of
            // its title and trimmed variables.
            let alike: Vec<usize> = (0..tables.nrun)
                .filter(|&j| {
                    title(j) == title(ir)
                        && tables.trimmed_variables(j) == tables.trimmed_variables(ir)
                })
                .collect();
            let apart: Vec<Value> = (0..tables.icon[ir].len())
                .filter(|&k| alike.iter().any(|&j| !same(target(j, k), target(ir, k))))
                .filter_map(|k| {
                    let (ic, value) = target(ir, k);
                    let value = value?;
                    Some(json!({"variable": variable(k), "constraint": constraint(ic), "value": value}))
                })
                .collect();
            // T1676: each trimmed variable's constraint and target value.
            let constraints: Vec<Value> = tables
                .trimmed_variables(ir)
                .into_iter()
                .zip(&trim)
                .map(|(k, variable)| {
                    let ic = tables.icon[ir][k];
                    json!({"variable": variable, "constraint": constraint(ic), "value": tables.conval[ir][ic - 1]})
                })
                .collect();
            // T1717: the level-flight CL and velocity the case keeps (AVL's
            // C1 sets each from the other), for Trim's velocity warning.
            // T1718: with the velocity's unit, as `volar runcases` names it.
            let p = &tables.parval[ir];
            // T2858: and the length's and the time's, for a mode's animation.
            let level = json!({"CL": p[Parameter::Cl as usize], "velocity": p[Parameter::Velocity as usize],
                               "velocityUnit": Parameter::Velocity.unit(&units),
                               "lengthUnit": units.length, "timeUnit": time});
            let mut case = json!({"number": ir + 1, "title": title(ir), "trim": trim, "constraints": constraints,
                   "apart": apart, "level": level,
                   // T3316: the center of gravity's x, for Trim's question.
                   "xCg": p[Parameter::XCg as usize]});
            if let Some(c) = ill_posed.iter().find(|c| c.case == ir + 1) {
                case["cantTrim"] = c.reason.clone().into();
            }
            case
        })
        .collect();
    answer(run_name.into(), cases, None)
}
