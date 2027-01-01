//! `volar polars FILE.avl --alpha A,B,...` (task T1138, a VOLAR addition):
//! each strip's polar over an alpha sweep about a run case's state, solved
//! with the section polars beside the `.avl` file
//! (`volar_aero::polar::PolarSession::strip_polars_csv_of`).

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use volar_io::case::{Case, RunFile, companion_path};
use volar_io::run::tables::Parameter;

use volar_cli::cli::CaseArg;
use volar_cli::names::no_control;
use volar_cli::strip_polars::{StripTables, no_side_file};
use volar_geom::mesh::Mesh;

use crate::modes::{load_with_run, wanted_cases};
use crate::solve::{SETUP_STAGE, SHARED_SETUP_STAGE, SHARED_TRIM_STAGE, TRIM_STAGE};

/// What `volar polars` sweeps: the alphas (degrees), and the options that
/// change the points or the rows.
pub struct State<'a> {
    /// `--alpha`.
    pub alphas: &'a [f64],
    /// `--strips` (T1177): only these strips' rows.
    pub strips: Option<&'a [usize]>,
    /// `--mach` (T1179): every run case's Mach number.
    pub mach: Option<f64>,
    /// `--beta` (T1202): every point's sideslip (degrees).
    pub beta: Option<f64>,
    /// `--control NAME=DEG` (T1203): deflections set on every point.
    pub controls: &'a [(String, f64)],
    /// `--design NAME=VAL` (T1206): design variables (DELDES) set on every
    /// point and in the trim.
    pub designs: &'a [(String, f64)],
    /// `--timing` (T1207): each case's stages on stderr.
    pub timing: bool,
    /// `--trim-with-polars` (T2629): a case that needs trim is trimmed with
    /// the section polars.
    pub trim_with_polars: bool,
    /// `--karman-tsien` (T1342): the tables read with the Karman-Tsien
    /// rule at each strip's Mach number.
    pub karman_tsien: bool,
    /// `--critical-mach` (T1348): a last column `mcr`, each row's Korn
    /// critical Mach number.
    pub critical_mach: bool,
    /// `--wave-drag KAPPA` (T1355): Lock's wave drag added to the strips'
    /// profile drag.
    pub wave_drag: Option<f64>,
    /// `--kappa KAPPA` (T1378): the mcr column's technology factor without
    /// `--wave-drag`.
    pub kappa: Option<f64>,
}

/// `volar polars --timing` (T1207): the stage of the sweep's solves (and
/// the strips' polars and table lookups).
pub const SWEEP_STAGE: &str = "sweep (the polar solves of every alpha, the strips' polars)";

/// Runs `volar polars`: the CSV (or JSON) on stdout (or into `output`),
/// notes and errors on stderr. With several run cases (`--case all` or a
/// list, task T1168) `output` is a folder, made if missing, that gets
/// `NAME_caseK.csv` (`.json` with `json`) for each case K, each path
/// listed on stdout. Exit code 1 when the files can't be read, the case
/// has no side file, a run case doesn't exist or can't be trimmed, a
/// state doesn't solve, or a file can't be written. `parquet` (T2614, one
/// run case only) gets the CSV as a Parquet file too.
pub fn run(
    path: &Path,
    (case, run, given): (CaseArg, Option<&Path>, Option<&Path>),
    state: State<'_>,
    (output, parquet, force): (Option<&Path>, Option<&Path>, bool),
    (json, quiet): (bool, bool),
) -> ExitCode {
    let State {
        alphas,
        strips,
        mach,
        beta,
        controls,
        designs,
        timing,
        trim_with_polars,
        karman_tsien,
        critical_mach,
        wave_drag,
        kappa,
    } = state;
    let fail = |msg: String| {
        volar_cli::tell_line!("volar polars: {msg}");
        ExitCode::FAILURE
    };
    let several = !matches!(case, CaseArg::One(_));
    if several && output.is_none() {
        return fail(
            "several run cases need --output DIR: each case's polars go into DIR/NAME_case<k>.csv"
                .to_string(),
        );
    }
    if several && parquet.is_some() {
        return fail("--parquet takes one run case (--case N)".to_string());
    }
    for out in [output.filter(|_| !several), parquet].into_iter().flatten() {
        if !force && std::fs::symlink_metadata(out).is_ok() {
            return fail(format!(
                "{} exists; add --force to replace it",
                out.display()
            ));
        }
    }
    // T1178: `--polars FILE`, or NAME.polars beside the .avl file.
    let side = given.map_or_else(|| companion_path(path, "polars"), Path::to_path_buf);
    if given.is_none() && !side.is_file() {
        return fail(no_side_file(path));
    }
    let loaded = match load_with_run(path, run, quiet, "polars") {
        Ok(l) => l,
        Err(code) => return code,
    };
    let n = match &loaded.run {
        RunFile::Read { tables, .. } => tables.nrun,
        _ => 0,
    };
    let cases = match wanted_cases(case, n, &loaded.run_name) {
        Ok(c) => c,
        Err(msg) => return fail(msg),
    };
    // T1203: each control named must be the configuration's.
    let control_names = loaded.file.control_names();
    let mut deflections = Vec::new();
    for (wanted, deg) in controls {
        match control_names.iter().position(|c| c == wanted) {
            Some(i) => deflections.push((i, *deg)),
            None => {
                let file = path.display().to_string();
                let why = no_control(&file, wanted, &control_names);
                return fail(format!("--control {wanted}={deg}: {why}"));
            }
        }
    }
    // T1206: each design variable named must be the configuration's, as
    // `volar solve --design` checks them.
    let deldes = match design_values(&loaded.file, path, designs) {
        Ok(d) => d,
        Err(message) => return fail(message),
    };
    // T1177: the strips asked for must be the lattice's.
    let count = loaded.mesh.strips.len();
    if let Some(k) = strips.and_then(|s| s.iter().find(|&&k| k > count)) {
        return fail(format!(
            "{} has {count} strip{}, not {k}",
            path.display(),
            if count == 1 { "" } else { "s" }
        ));
    }
    // T1179: `--mach M` for every run case, as its run-file line would set
    // it (the strips' Mach numbers, the lookups and any trim then use it).
    let mut loaded = loaded;
    if let (Some(m), RunFile::Read { tables, .. }) = (mach, &mut loaded.run) {
        for ir in 0..tables.nrun {
            tables.parval[ir][Parameter::Mach as usize] = m;
        }
    }
    let mass_path = volar_cli::mass_file::path_for(path);
    let case_files = Case {
        avl_path: path.to_path_buf(),
        avl: loaded.file,
        mass: volar_io::mass::read_mass_file(&mass_path).ok(),
        mass_path,
        run_path: run.map_or_else(|| companion_path(path, "run"), Path::to_path_buf),
        run: loaded.run,
    };
    let explicit = match given {
        None => None,
        Some(g) => match crate::solve::read_polars(g, &case_files.avl, path) {
            Ok(p) => Some(p),
            Err(msg) => return fail(msg),
        },
    };
    // T3933: as the commands that solve with them.
    if !quiet {
        for w in volar_cli::strip_polars::side_file_warnings(path, &side) {
            volar_cli::tell_line!("volar polars: warning: {w}");
        }
    }
    // T1355: Lock's wave drag for the mesh's strips.
    let wave = match wave_drag {
        None => None,
        Some(kappa) => {
            let dir = path.parent().unwrap_or(Path::new(""));
            match volar_aero::polar::WaveDrag::new(&case_files.avl, &loaded.mesh, dir, kappa) {
                Ok(w) => Some(w),
                Err(e) => return fail(format!("--wave-drag: {e}")),
            }
        }
    };
    let sweep = Sweep {
        path,
        case: &case_files,
        mesh: &loaded.mesh,
        run_name: &loaded.run_name,
        side: &side,
        alphas,
        strips,
        beta,
        deflections: &deflections,
        deldes: &deldes,
        timing,
        trim_with_polars,
        karman_tsien,
        critical_mach,
        kappa: wave.as_ref().map_or(
            kappa.unwrap_or(volar_aero::compress::KAPPA_CONVENTIONAL),
            |w| w.kappa,
        ),
        wave,
        json,
        explicit: explicit.as_ref(),
        last: volar_cli::last_setup::LastSetup::default(),
    };
    if !several {
        let (csv, json) = match sweep.run(cases[0]) {
            Ok(t) => t,
            Err(msg) => return fail(msg),
        };
        if let Some(p) = parquet
            && let Err(e) =
                volar_cli::sweep_parquet::strip_polars_to_parquet(&csv).and_then(|bytes| {
                    volar_cli::output::write_file(p, bytes, true).map_err(|e| e.to_string())
                })
        {
            return fail(format!("can't write {}: {e}", p.display()));
        }
        return match write(output, force, &json.unwrap_or(csv)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(msg) => fail(msg),
        };
    }
    let dir = output.expect("checked above");
    if let Err(e) = std::fs::create_dir_all(dir) {
        return fail(format!("can't make {}: {e}", dir.display()));
    }
    let stem = path
        .file_stem()
        .map_or_else(|| "polars".into(), |s| s.to_string_lossy().into_owned());
    let ext = if json { "json" } else { "csv" };
    for k in cases {
        let file = dir.join(format!("{stem}_case{k}.{ext}"));
        let text = match sweep.run(k) {
            Ok((csv, json)) => json.unwrap_or(csv),
            Err(msg) => return fail(msg),
        };
        if let Err(msg) = write(Some(&file), force, &text) {
            return fail(msg);
        }
        volar_cli::say_line!("{}", file.display());
    }
    ExitCode::SUCCESS
}

/// Writes `text` into `out` (an existing file refused unless `force`), or
/// onto stdout.
fn write(out: Option<&Path>, force: bool, text: &str) -> Result<(), String> {
    match out {
        Some(out) => volar_cli::output::write_file(out, text.as_bytes(), force).map_err(|e| {
            let why = if e.kind() == std::io::ErrorKind::AlreadyExists {
                "it exists; add --force to replace it".to_string()
            } else {
                e.to_string()
            };
            format!("can't write {}: {why}", out.display())
        }),
        None => volar_cli::output::out()
            .write_all(text.as_bytes())
            .map_err(|e| format!("can't write the output: {e}")),
    }
}

/// One `volar polars` run: the case, its lattice and the sweep asked for.
struct Sweep<'a> {
    path: &'a Path,
    case: &'a Case,
    mesh: &'a Mesh,
    run_name: &'a str,
    side: &'a Path,
    alphas: &'a [f64],
    strips: Option<&'a [usize]>,
    /// `--beta DEG` (T1202): every point's sideslip instead of the case's.
    beta: Option<f64>,
    /// `--control` (T1203): (control index, degrees) set on every point.
    deflections: &'a [(usize, f64)],
    /// `--design` (T1206): DELDES, one per design variable.
    deldes: &'a [f64],
    /// `--timing` (T1207).
    timing: bool,
    /// `--trim-with-polars` (T2629).
    trim_with_polars: bool,
    /// `--karman-tsien` (T1342).
    karman_tsien: bool,
    /// `--critical-mach` (T1348).
    critical_mach: bool,
    /// The mcr column's technology factor: `--wave-drag`'s (T1362), else
    /// `--kappa`'s (T1378), else the conventional 0.87.
    kappa: f64,
    /// `--wave-drag KAPPA` (T1355), built for the mesh.
    wave: Option<volar_aero::polar::WaveDrag>,
    json: bool,
    /// `--polars FILE` (T1178), read; `None` for NAME.polars beside the
    /// .avl file.
    explicit: Option<&'a crate::solve::Polars>,
    /// The last case's setup, for the next one (T3624).
    last: volar_cli::last_setup::LastSetup,
}

impl Sweep<'_> {
    /// Run case `k`'s (from 1) sweep as CSV and with `--json` as JSON, its
    /// clamp notes printed on stderr (T1169), or the error message.
    fn run(&self, k: usize) -> Result<(String, Option<String>), String> {
        let (path, file, mesh) = (self.path, &self.case.avl, self.mesh);
        let mut session =
            volar_cli::strip_polars::session(self.case, mesh, k, self.run_name, self.explicit)?;
        session.polars.karman_tsien = self.karman_tsien;
        session.polars.wave_drag.clone_from(&self.wave);
        // The run case's state: as given, or trimmed from a fresh session.
        let deldes = self.deldes;
        let mut stages: Vec<(&str, std::time::Duration)> = Vec::new();
        let begun = std::time::Instant::now();
        // T2629: with the section polars when asked.
        let with = self.trim_with_polars.then_some(&session);
        let (base, trim) = volar_cli::strip_polars::trimmed_state(
            self.case,
            mesh,
            k,
            self.run_name,
            deldes,
            with,
            &self.last,
        )?;
        let trimmed = trim.is_some();
        stages.extend(trim.map(|(t, shared)| match shared {
            true => (SHARED_TRIM_STAGE, t),
            false => (TRIM_STAGE, t),
        }));
        let points: Vec<_> = self
            .alphas
            .iter()
            .map(|a| {
                let mut p = base.clone();
                p.alpha = a.to_radians();
                if let Some(b) = self.beta {
                    p.beta = b.to_radians();
                }
                for &(i, deg) in self.deflections {
                    p.delcon[i] = deg;
                }
                p
            })
            .collect();
        let start = std::time::Instant::now();
        let of = (file, mesh, volar_aero::ForceOptions::default());
        let (prep, shared) = (self.last.at(of, base.mach, base.xyz_ref))
            .map_err(|e| format!("can't solve run case {k}: {e}"))?;
        // T3624: a trim's setup is the sweep's.
        if !trimmed {
            let name = if shared {
                SHARED_SETUP_STAGE
            } else {
                SETUP_STAGE
            };
            stages.push((name, start.elapsed()));
        }
        let start = std::time::Instant::now();
        let solved = session.solutions(&prep, file, mesh, &points, deldes);
        let (csv, solutions) = solved
            .and_then(|s| Ok((session.strip_polars_csv_of(mesh, &points, &s)?, s)))
            .map_err(|e| format!("run case {k} of {}: {e}", path.display()))?;
        stages.push((SWEEP_STAGE, start.elapsed()));
        if self.timing {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
            for (name, d) in &stages {
                volar_cli::tell_line!("volar polars: case {k}: {name} {:.3} ms", ms(*d));
            }
            volar_cli::tell_line!(
                "volar polars: case {k}: total {:.3} ms",
                ms(begun.elapsed())
            );
        }
        // T1169: the strips whose lookups went past a table's edge at each
        // alpha.
        use volar_cli::strip_polars::{clamp_warnings, readings};
        let read = readings(&session, &prep, (file, mesh), &points, &solutions);
        let shares: Vec<_> = read.iter().map(|r| r.wave_share).collect();
        let clamps: Vec<_> = read.into_iter().map(|r| r.clamps).collect();
        for w in clamp_warnings(path, k, self.alphas, &clamps) {
            volar_cli::tell_line!("volar polars: warning: {w}");
        }
        // T1348: each row's Korn critical Mach number.
        let csv = if self.critical_mach {
            volar_cli::strip_polars::with_critical_mach(
                &csv,
                file,
                mesh,
                path,
                self.kappa,
                self.wave.as_ref(),
            )?
        } else {
            csv
        };
        // T1177: only the strips asked for, in their order.
        let csv = match self.strips {
            None => csv,
            Some(list) => {
                let mut lines = csv.lines();
                let mut out = String::from(lines.next().unwrap_or_default());
                out.push('\n');
                let rows: Vec<&str> = lines.collect();
                for &j in list {
                    let head = format!("{j},");
                    for row in rows.iter().filter(|r| r.starts_with(&head)) {
                        out.push_str(row);
                        out.push('\n');
                    }
                }
                out
            }
        };
        // T1454: in CSV, a Reynolds number clamp gets the strips' range
        // (those with a polar, every alpha, the rows printed), as the
        // JSON's `re_range` has it, to choose the tables' runs by.
        let re_clamped = clamps.iter().flatten().any(|(_, k)| k.reynolds);
        if !self.json
            && re_clamped
            && let Some((lo, hi)) = re_range(&csv)
        {
            // T2658: whose tables to extend.
            let end = |re: &str| {
                let strip = csv.lines().skip(1).find_map(|l| {
                    let f: Vec<&str> = l.split(',').collect();
                    (f[1] == re && !f[7].is_empty()).then(|| f[0].parse().ok())?
                })?;
                StripTables::of(file, &session.polars, &session.weights, strip)
            };
            let at = StripTables::ends_text(end(lo).zip(end(hi)).map(|(l, h)| [l, h]));
            volar_cli::tell_line!(
                "volar polars: note: run case {k} of {}: re_range: Re {lo} to Re {hi} \
                 over the strips with a polar{at}",
                path.display()
            );
        }
        // T1218: every design variable of the case with its value.
        let designs: Vec<(String, f64)> = file
            .design_names()
            .into_iter()
            .map(str::to_string)
            .zip(self.deldes.iter().copied())
            .collect();
        let json = if self.json {
            let mut v = polars_json(
                &csv,
                self.alphas,
                (path, self.run_name, self.side),
                k,
                &designs,
            );
            // T1574: whose tables the ends of `re_range` read.
            v["re_range_at"] = re_range_at(&v, file, &session.polars, &session.weights);
            if self.trim_with_polars {
                v["trim_with_polars"] = serde_json::Value::Bool(true);
            }
            if self.karman_tsien {
                v["karman_tsien"] = serde_json::Value::Bool(true);
            }
            // T1355: Lock's wave drag's kappa.
            if let Some(w) = &self.wave {
                v["wave_drag"] = crate::solve::number(w.kappa);
            }
            // T1377: the kappa the `mcr` values use (T1362).
            if self.critical_mach {
                v["kappa"] = crate::solve::number(self.kappa);
            }
            // T1428: with --wave-drag, each alpha's wave drag share of CD
            // (the session's own lookups and projection).
            if self.wave.is_some() {
                let entries = v["alphas"].as_array_mut().expect("alphas");
                for (entry, cdw) in entries.iter_mut().zip(shares.into_iter().flatten()) {
                    entry["cdw"] = crate::solve::number(cdw);
                }
            }
            let mut t = v.to_string();
            t.push('\n');
            Some(t)
        } else {
            None
        };
        Ok((csv, json))
    }
}

/// The smallest and largest Reynolds numbers of the CSV's rows with a
/// section table (a `table_cd`), as the CSV writes them (T1454), or
/// `None` when no row has one.
fn re_range(csv: &str) -> Option<(&str, &str)> {
    let res: Vec<(f64, &str)> = csv
        .lines()
        .skip(1)
        .map(|line| line.split(',').collect::<Vec<_>>())
        .filter(|f| !f[7].is_empty())
        .map(|f| (f[1].parse::<f64>().expect("the CSV's own number"), f[1]))
        .collect();
    let lo = res.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
    let hi = res.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some((lo.1, hi.1))
}

/// `volar polars --json`'s `re_range_at` (T1574): for the low and the high
/// end of `v`'s `re_range` the first strip printed with that Reynolds
/// number, its surface's name in the `.avl` file and the sections (from 1)
/// beside it that have a table, the ones to extend when a lookup clamps
/// there; null when `re_range` is.
fn re_range_at(
    v: &serde_json::Value,
    file: &volar_io::avl::AvlFile,
    span: &volar_aero::polar::SpanPolars,
    weights: &[volar_aero::polar::StripWeight],
) -> serde_json::Value {
    let strips = || {
        let alphas = v["alphas"].as_array().into_iter().flatten();
        alphas.flat_map(|a| a["strips"].as_array().into_iter().flatten())
    };
    let end = |k: usize| {
        let re = &v["re_range"][k];
        let strip = strips().find(|s| !s["table_cd"].is_null() && &s["re"] == re)?;
        let strip = usize::try_from(strip["strip"].as_u64()?).ok()?;
        StripTables::of(file, span, weights, strip)
    };
    StripTables::ends_json(end(0).zip(end(1)).map(|(l, h)| [l, h]))
}

/// The sweep's CSV as `volar polars --json` gives it (T1166,
/// docs/schema/polars.schema.json): one object per alpha, in the order
/// given, its `alpha` the value given, with every strip's numbers as the
/// CSV has them (they read back to the same bits); a strip without a
/// section table has null `table_cd` and `table_cm`.
fn polars_json(
    csv: &str,
    given: &[f64],
    (path, run, side): (&Path, &str, &Path),
    case: usize,
    designs: &[(String, f64)],
) -> serde_json::Value {
    use crate::solve::number;
    use serde_json::{Map, Value, json};
    let n_alpha = given.len();
    let mut alphas: Vec<Vec<Value>> = vec![Vec::new(); n_alpha];
    for (k, line) in csv.lines().skip(1).enumerate() {
        let f: Vec<&str> = line.split(',').collect();
        let num = |i: usize| -> Value {
            if f[i].is_empty() {
                Value::Null
            } else {
                number(f[i].parse::<f64>().expect("the CSV's own number"))
            }
        };
        let mut strip = Map::new();
        strip.insert(
            "strip".into(),
            json!(f[0].parse::<usize>().expect("the CSV's strip")),
        );
        for (i, key) in [
            (1, "re"),
            (2, "mach"),
            (4, "cl"),
            (5, "cd"),
            (6, "cm"),
            (7, "table_cd"),
            (8, "table_cm"),
        ] {
            strip.insert(key.into(), num(i));
        }
        // T1348: with --critical-mach.
        if f.len() > 9 {
            strip.insert("mcr".into(), num(9));
        }
        // T1360: with --critical-mach and --wave-drag.
        if f.len() > 10 {
            strip.insert("cdw".into(), num(10));
        }
        alphas[k % n_alpha].push(Value::Object(strip));
    }
    // T1453: the Reynolds numbers of the strips with a polar, over every
    // alpha (null when no strip has one), to choose the tables' runs by.
    let res = alphas
        .iter()
        .flatten()
        .filter(|s| !s["table_cd"].is_null())
        .filter_map(|s| s["re"].as_f64());
    let re_range = res.fold(None, |r: Option<(f64, f64)>, x| {
        Some(r.map_or((x, x), |(lo, hi)| (lo.min(x), hi.max(x))))
    });
    let mut v = json!({
        "re_range": re_range.map_or(Value::Null, |(lo, hi)| json!([number(lo), number(hi)])),
        "file": path.display().to_string(),
        "run": run,
        "case": case,
        "designs": designs
            .iter()
            .map(|(name, v)| (name.clone(), number(*v)))
            .collect::<Map<String, Value>>(),
        "alphas": given
            .iter()
            .zip(alphas)
            .map(|(&a, strips)| json!({"alpha": number(a), "strips": strips}))
            .collect::<Vec<_>>(),
    });
    volar_cli::strip_polars::add_side_json(&mut v, side);
    v
}

/// The design variables of `file` (AVL's DELDES) with the `--design`
/// values given, zero for the rest; the message of a name it doesn't have.
pub(crate) fn design_values(
    file: &volar_io::avl::AvlFile,
    path: &Path,
    designs: &[(String, f64)],
) -> Result<Vec<f64>, String> {
    let name = path.display().to_string();
    volar_cli::names::design_values(&name, &file.design_names(), designs)
        .map_err(|(wanted, value, why)| format!("--design {wanted}={value}: {why}"))
}
