//! `volar check <file.avl>`: load a configuration as AVL does and report it.

use std::path::Path;
use std::process::ExitCode;

use volar_geom::bare_sections::BareSections;
use volar_geom::input::{BothPlanes, EmptySurfaces, IdleControl, MisreadControl};
use volar_geom::lone_halves::LoneHalf;
use volar_geom::mesh::NoWakeLag;
use volar_geom::reference_size::ReferenceDoubt;
use volar_geom::turned_fins::TurnedFin;
use volar_io::avl::AvlFile;
use volar_io::polar_side::{FlapLines, refused_lines};

/// The note `volar check` prints for a file it read as Latin-1.
pub const LATIN1_NOTE: &str = "read as Latin-1: the file is not UTF-8";

/// The formatted text of `file` as bytes: Latin-1 bytes for a file read as
/// Latin-1 (names keep the file's bytes), UTF-8 otherwise.
///
/// # Errors
/// A model that no `.avl` file can hold.
pub fn formatted(file: &volar_io::avl::AvlFile, latin1: bool) -> Result<Vec<u8>, String> {
    let text = volar_io::avl::write_avl(file).map_err(|e| e.to_string())?;
    Ok(file_text(&text, latin1))
}

/// Whether the file at `path` is read as Latin-1 (`false` when it can't be
/// read: the command says so itself).
pub fn is_latin1(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|b| volar_io::text::decode(&b).latin1)
}

/// Text that came from the file, in the bytes `volar check` prints: for a
/// file read as Latin-1, each character as its Latin-1 byte, as AVL prints
/// the bytes it read (T236); otherwise UTF-8. A message with a character
/// past U+00FF (VOLAR's own text) stays UTF-8.
pub fn file_text(text: &str, latin1: bool) -> Vec<u8> {
    volar_io::text::latin1_bytes(text)
        .filter(|_| latin1)
        .unwrap_or_else(|| text.as_bytes().to_vec())
}

/// What `volar check` prints after its notes on a model (T4066): the page on
/// them (T4061).
pub const NOTES_LINE: &str =
    "What these notes mean: https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md";

/// What `volar check` prints for a file that loads: one line per warning, in
/// the order AVL meets them, a note if the file was read as Latin-1 (it is
/// not UTF-8; see `volar_io::text`), AVL's own summary after `LOAD` (Mach,
/// bodies, surfaces, strips, vortices, control and design variables,
/// symmetry planes; `volar_geom::input::LoadSummary`), then VOLAR's one-line
/// summary. `name` is the file name as the user gave it, written as UTF-8;
/// the warnings quote the file's text, written as the file's own bytes
/// ([`file_text`]).
pub fn report(name: &str, file: &AvlFile, latin1: bool) -> Vec<u8> {
    let mut out = warning_lines(name, file, latin1);
    let mut tail = String::new();
    if latin1 {
        tail.push_str(&format!("{name}: note: {LATIN1_NOTE}\n"));
    }
    // AVL's own summary after LOAD, as it prints it.
    if let Ok(summary) = volar_geom::input::LoadSummary::of(file) {
        tail.push_str(&summary.avl_text());
    }
    let (surfaces, bodies) = counts(file);
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    tail.push_str(&format!(
        "{name}: loaded, {} and {} (images included), {}\n",
        plural(surfaces, "surface", "surfaces"),
        plural(bodies, "body", "bodies"),
        plural(file.warnings.len(), "warning", "warnings"),
    ));
    if let Some(note) = likely_files_note(file) {
        tail.push_str(&format!("{name}: note: {note}\n"));
    }
    out.extend_from_slice(tail.as_bytes());
    out
}

/// What to do about two or more missing airfoil and body files that are in
/// other folders, as the warnings say of each (`; there is foils/a.dat`,
/// T3520), once for all of them (T3528).
fn likely_files_note(file: &AvlFile) -> Option<String> {
    let mut files = std::collections::BTreeSet::new();
    let mut folders = std::collections::BTreeSet::new();
    for warning in &file.warnings {
        let Some(name) = volar_io::text::likely_in(&warning.message) else {
            continue;
        };
        if let Some((folder, _)) = name.rsplit_once('/') {
            files.insert(name);
            folders.insert(format!("{folder}/"));
        }
    }
    (files.len() > 1).then(|| {
        format!(
            "{} missing files are in {}: copy them beside the .avl file, or write their names \
             as the warnings do",
            files.len(),
            folders.into_iter().collect::<Vec<_>>().join(" and ")
        )
    })
}

/// The lines AVL's `LOAD` prints for each surface and body it starts
/// building, and for each `YDUPLICATE` image, in the order it prints them
/// (`volar check --names`, task T609):
///
/// ```text
///   Building surface: <name>
///   Building duplicate image-surface: <name> (YDUP)
///   Building body: <name>
///   Building duplicate image-body: <name> (YDUP)
/// ```
///
/// Names are AVL's 40-byte titles (an image's ` (YDUP)` is cut there too),
/// as the file's bytes (Latin-1 bytes for a file read as Latin-1), with
/// AVL's padding blanks removed. A body AVL dropped for an unusable
/// `BFILE` still has its line, but no image.
// Ported from AVL 3.52 ainput.f: INPUT ('Building surface: ', 'Building body: ')
// and amake.f: SDUPL, BDUPL ('Building duplicate image-...')
pub fn building_lines(file: &AvlFile, latin1: bool) -> Vec<u8> {
    // (file line, what, name, image): surfaces, bodies and dropped bodies
    // in file order.
    let mut blocks: Vec<(usize, &str, &str, bool)> = Vec::new();
    for s in &file.surfaces {
        blocks.push((s.line, "surface", &s.name, s.y_duplicate.is_some()));
    }
    for b in &file.bodies {
        blocks.push((b.line, "body", &b.name, b.y_duplicate.is_some()));
    }
    for b in &file.dropped_bodies {
        blocks.push((b.line, "body", &b.name, false));
    }
    blocks.sort_by_key(|b| b.0);
    let bytes = |text: &str| match volar_io::text::latin1_bytes(text).filter(|_| latin1) {
        Some(b) => b,
        None => text.as_bytes().to_vec(),
    };
    let mut out = Vec::new();
    for (_, what, name, image) in blocks {
        out.extend_from_slice(format!("  Building {what}: ").as_bytes());
        out.extend(bytes(name.trim_end_matches(' ')));
        out.push(b'\n');
        if image {
            // SDUPL and BDUPL name the image alike (STITLE, BTITLE: 40 bytes).
            let image_name = volar_geom::strips::image_surface_name(name, latin1);
            out.extend_from_slice(format!("  Building duplicate image-{what}: ").as_bytes());
            out.extend(bytes(&image_name));
            out.push(b'\n');
        }
    }
    out
}

/// What the wakes of `file`'s surfaces do to the ones behind them.
#[derive(Debug, Default)]
pub struct WakeNotes {
    /// The [`NoWakeLag`] (T2761), if any.
    lag: Option<NoWakeLag>,
    /// The wakes whose vortex cores reach another surface (T2675).
    cores: Vec<volar_geom::wake_cores::WakeCore>,
    /// The surfaces that meet but have different components (T3964).
    splits: Vec<volar_geom::split_wings::SplitWing>,
    /// Those that meet with strips of very different width (T3968).
    uneven: Vec<volar_geom::split_wings::UnevenJoint>,
}

/// `file`'s [`WakeNotes`]; none for a model that can't be meshed.
pub fn wake_notes(file: &AvlFile, dir: &Path, latin1: bool) -> WakeNotes {
    let Ok(mesh) = volar_geom::mesh::Mesh::from_avl(file, dir, latin1) else {
        return WakeNotes::default();
    };
    WakeNotes {
        lag: mesh.no_wake_lag(),
        cores: mesh.wake_cores(file.header.core_used()),
        splits: mesh.split_wings(file.header.core_used()),
        uneven: mesh.uneven_joints(file, dir),
    }
}

/// The surfaces and bodies AVL builds: the file's own plus the images
/// `YDUPLICATE` adds.
fn counts(file: &AvlFile) -> (usize, usize) {
    let surfaces = file
        .surfaces
        .iter()
        .map(|s| 1 + usize::from(s.y_duplicate.is_some()))
        .sum();
    let bodies = file
        .bodies
        .iter()
        .map(|b| 1 + usize::from(b.y_duplicate.is_some()))
        .sum();
    (surfaces, bodies)
}

/// How `volar check` ended for a file.
#[derive(Debug)]
pub enum Outcome<'a> {
    /// The file loads; `latin1` when it was read as Latin-1; `controls` to
    /// add AVL's control variable list (`--controls`).
    Loaded {
        file: &'a AvlFile,
        latin1: bool,
        controls: bool,
        /// With `--designs` (T1269): add [`json_designs`]' list.
        designs: bool,
        /// With `--airfoils` (T2582): [`json_airfoils`]' list.
        airfoils: Option<serde_json::Value>,
        /// With `--limits`: the file's counts against AVL's array limits.
        limits: Option<Vec<volar_geom::input::LimitUse>>,
        /// `<name>.mass` beside the file, if any (T298): `volar mass --json`'s
        /// object for it.
        mass: Option<serde_json::Value>,
        /// `<name>.run` beside the file, if any (T3321): what the text report says of it.
        run: Option<serde_json::Value>,
        /// With `--polars FILE` (T1161): [`polars_json`]'s object.
        polars: Option<serde_json::Value>,
        /// T2761, T2675.
        wakes: Box<WakeNotes>,
        /// The sections without an airfoil among cambered ones (T3631).
        bare: Box<[BareSections]>,
        /// The fins that are cambered or set at an angle (T4046).
        turned: Box<[TurnedFin]>,
        /// The reference values of another size or place (T4049, T4051).
        sizes: Box<[ReferenceDoubt]>,
    },
    /// AVL would refuse the file, or stop while building it.
    Refused(&'a volar_io::lexer::LexError),
    /// The file can't be read (the message says why).
    Unreadable(String),
}

/// AVL's summary after `LOAD` as a JSON object (`summary` in
/// `docs/cli-json.md`): the numbers of [`volar_geom::input::LoadSummary`],
/// with AVL's names. A number that is not finite (a `NaN` Mach) is `null`.
pub fn json_summary(s: &volar_geom::input::LoadSummary) -> serde_json::Value {
    serde_json::json!({
        "mach": s.mach,
        "bodies": s.bodies,
        "surfaces": s.surfaces,
        "strips": s.strips,
        "vortices": s.vortices,
        "controls": s.controls,
        "designs": s.designs,
        "iysym": s.iysym,
        "izsym": s.izsym,
        // AVL 3.52 always prints Ysym = 0.
        "ysym": 0.0,
        "zsym": s.zsym,
    })
}

/// AVL's control variables as `volar check --controls --json` lists them
/// (`controls` in `docs/cli-json.md`): per `D<n>` line of the table
/// ([`volar_geom::input::control_rows`]), its number, key and constraint
/// name as text (trailing blanks dropped; a file read as Latin-1 decoded
/// as Latin-1; a UTF-8 character AVL cut dropped, as VOLAR drops it from
/// names), and the name's bytes as AVL stored them.
pub fn json_controls(file: &AvlFile, latin1: bool) -> serde_json::Value {
    let text = |b: &[u8]| -> String {
        let s = if latin1 {
            b.iter().map(|&c| char::from(c)).collect()
        } else {
            match std::str::from_utf8(b) {
                Ok(t) => t.to_string(),
                // Cut inside its last character: drop it, as VOLAR's names do.
                Err(e) if e.error_len().is_none() => {
                    String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned()
                }
                Err(_) => String::from_utf8_lossy(b).into_owned(),
            }
        };
        s.trim_end_matches(' ').to_string()
    };
    volar_geom::input::control_rows(file)
        .iter()
        .map(|r| {
            serde_json::json!({
                "number": r.number,
                "key": text(&r.key),
                "constraint": text(&r.constraint),
                "name": text(&r.dname),
                "bytes": r.dname,
            })
        })
        .collect()
}

/// Each DESIGN line of `file` in file order (T1269): the design
/// variable's name, the surface's number (from 1, in the file, images not
/// counted) and name, the section's number in its surface (from 1) and the
/// line's weight.
pub fn design_uses(file: &AvlFile) -> Vec<(&str, usize, &str, usize, f64)> {
    let mut out = Vec::new();
    for (i, surface) in file.surfaces.iter().enumerate() {
        for (j, section) in surface.sections.iter().enumerate() {
            for d in &section.designs {
                out.push((
                    d.name.as_str(),
                    i + 1,
                    surface.name.as_str(),
                    j + 1,
                    d.weight,
                ));
            }
        }
    }
    out
}

/// `volar check --designs --json`'s `designs_used` list (T1269): one
/// object per DESIGN line ([`design_uses`]).
pub fn json_designs(file: &AvlFile) -> serde_json::Value {
    design_uses(file)
        .into_iter()
        .map(|(name, surface, surface_name, section, weight)| {
            serde_json::json!({
                "name": name,
                "surface": surface,
                "surface_name": surface_name,
                "section": section,
                "weight": weight,
            })
        })
        .collect()
}

/// `volar check --designs`' text (T1269): one line per DESIGN line
/// ([`design_uses`]), nothing for a file without design variables.
pub fn designs_text(name: &str, file: &AvlFile) -> String {
    design_uses(file)
        .into_iter()
        .map(|(d, surface, surface_name, section, weight)| {
            format!(
                "{name}: design {d}: surface {surface} ({surface_name}), section {section}, weight {weight}\n"
            )
        })
        .collect()
}

/// A section's airfoil, for `volar check --airfoils` (T2582).
#[derive(Debug, Clone, PartialEq)]
pub struct AirfoilUse<'a> {
    /// The surface's number (from 1, images not counted) and name, and the
    /// section's number in it.
    pub surface: usize,
    pub surface_name: &'a str,
    pub section: usize,
    /// The keyword the airfoil comes from; `None` for AVL's flat section,
    /// also where an `AFILE` can't be read (a warning says so).
    pub keyword: Option<&'static str>,
    /// The `NACA` number or the `AFILE` name.
    pub name: Option<String>,
    /// The part of the airfoil that is used.
    pub x_range: [f64; 2],
    /// The airfoil in words ([`volar_geom::section::airfoil_words`]), and
    /// its largest thickness and camber as `[x, value]` in chords.
    pub words: String,
    pub thickness: Option<[f64; 2]>,
    pub camber: Option<[f64; 2]>,
}

/// The airfoil of every section of `file`, in file order (T2582), with the
/// files of folder `dir`.
pub fn airfoil_uses<'a>(file: &'a AvlFile, dir: &Path) -> Vec<AirfoilUse<'a>> {
    use volar_io::avl::Airfoil;
    let mut out = Vec::new();
    for (i, surface) in file.surfaces.iter().enumerate() {
        for (j, section) in surface.sections.iter().enumerate() {
            // A file that loads has no section without a shape.
            let Ok(shape) = volar_geom::section::solid_shape(section, dir) else {
                continue;
            };
            let spec = section.airfoil.as_ref();
            let (keyword, name) = match spec.map(|a| &a.shape) {
                None => (None, None),
                Some(Airfoil::Naca(d)) => (Some("NACA"), Some(format!("{d:04}"))),
                Some(Airfoil::Coordinates(_)) => (Some("AIRFOIL"), None),
                Some(Airfoil::File(f)) => (Some("AFILE"), Some(f.clone())),
            };
            out.push(AirfoilUse {
                surface: i + 1,
                surface_name: surface.name.as_str(),
                section: j + 1,
                keyword,
                name,
                x_range: spec.map_or([0.0, 1.0], |a| a.x_range_used()),
                words: volar_geom::section::airfoil_words(section, &shape),
                thickness: shape.largest_thickness(),
                camber: shape.largest_camber(),
            });
        }
    }
    out
}

/// `volar check --airfoils --json`'s `airfoils` list (T2582).
pub fn json_airfoils(uses: &[AirfoilUse<'_>]) -> serde_json::Value {
    let at = |p: Option<[f64; 2]>| p.map(|[x, value]| serde_json::json!({"value": value, "x": x}));
    uses.iter()
        .map(|u| {
            serde_json::json!({
                "surface": u.surface,
                "surface_name": u.surface_name,
                "section": u.section,
                "keyword": u.keyword,
                "name": u.name,
                "x_range": u.x_range,
                "thickness": at(u.thickness),
                "camber": at(u.camber),
            })
        })
        .collect()
}

/// The file's warnings as JSON output lists them.
pub fn json_warnings(file: &AvlFile) -> serde_json::Value {
    let one = |w: &volar_io::avl::Warning| {
        with_likely(serde_json::json!({"line": w.line, "message": w.message}))
    };
    file.warnings.iter().map(one).collect()
}

/// `said`, an object with a `message`, and the likely file that it names for a
/// missing one as `likely` (T3529).
pub fn with_likely(mut said: serde_json::Value) -> serde_json::Value {
    let likely = said["message"].as_str().and_then(volar_io::text::likely_in);
    if let Some(likely) = likely.map(str::to_owned) {
        said["likely"] = likely.into();
    }
    said
}

/// `volar check --airfoils`' text (T2582): one line per section.
pub fn airfoils_text(name: &str, uses: &[AirfoilUse<'_>]) -> String {
    let mut out = String::new();
    for u in uses {
        out.push_str(&format!(
            "{name}: airfoil: surface {} ({}), section {}: {}\n",
            u.surface, u.surface_name, u.section, u.words
        ));
    }
    out
}

/// What `volar check --json` prints: one JSON object on one line, keys in
/// alphabetical order (schema in `docs/cli-json.md`).
pub fn json_report(name: &str, outcome: &Outcome<'_>) -> String {
    use serde_json::json;
    let v = match outcome {
        Outcome::Loaded {
            file,
            latin1,
            controls,
            designs,
            airfoils,
            limits,
            mass,
            run,
            polars,
            wakes,
            bare,
            turned,
            sizes,
        } => {
            let (surfaces, bodies) = counts(file);
            let warnings = json_warnings(file);
            // AVL's summary after LOAD (T271); a file that loads always has one.
            let summary = match volar_geom::input::LoadSummary::of(file) {
                Ok(s) => json_summary(&s),
                Err(_) => serde_json::Value::Null,
            };
            let mut v = json!({
                "file": name,
                "status": "loaded",
                "latin1": latin1,
                "warnings": warnings,
                "surfaces": surfaces,
                "bodies": bodies,
                "summary": summary,
            });
            if *controls {
                v["controls"] = json_controls(file, *latin1);
            }
            if *designs {
                v["designs_used"] = json_designs(file);
            }
            if let Some(a) = airfoils {
                v["airfoils"] = a.clone();
            }
            if let Some(m) = mass {
                v["mass"] = m.clone();
            }
            if let Some(r) = run {
                v["run"] = r.clone();
            }
            let empty = EmptySurfaces::of(file).surfaces;
            if !empty.is_empty() {
                let names = empty.iter().map(|&k| file.surfaces[k].name.as_str());
                v["empty_surfaces"] = names.collect();
            }
            let idle = IdleControl::of(file);
            if !idle.is_empty() {
                v["idle_controls"] = idle.iter().map(|c| c.name.as_str()).collect();
            }
            let misread = MisreadControl::of(file);
            if !misread.is_empty() {
                let of = |c: &MisreadControl| json!({"control": c.name, "variable": c.variable, "constraint": c.constraint, "splits_at": c.splits_at});
                v["misread_controls"] = misread.iter().map(of).collect();
            }
            if !bare.is_empty() {
                let of = |b: &BareSections| json!({"surface": b.name, "lines": b.lines});
                v["bare_sections"] = bare.iter().map(of).collect();
            }
            if !turned.is_empty() {
                let section = |c: &volar_geom::turned_fins::TurnedSection| json!({"line": c.line, "camber": c.camber, "angle": c.angle});
                let of = |t: &TurnedFin| {
                    let sections: Vec<_> = t.sections.iter().map(section).collect();
                    json!({"surface": t.name, "sections": sections})
                };
                v["turned_fins"] = turned.iter().map(of).collect();
            }
            let halves = LoneHalf::of(file);
            if !halves.is_empty() {
                let of = |h: &LoneHalf| {
                    let side = if h.right() { "right" } else { "left" };
                    json!({"surface": h.name, "side": side, "y": h.y})
                };
                v["lone_halves"] = halves.iter().map(of).collect();
            }
            if !sizes.is_empty() {
                v["reference_doubts"] = crate::wake_cores::doubts_json(sizes);
            }
            if let Some(n) = BothPlanes::of(file) {
                v["slopes_off"] = n.slopes().into();
            }
            if let Some(n) = &wakes.lag {
                v["no_wake_lag"] = json!({
                    "component": n.component,
                    "surfaces": n.surfaces,
                    "lag_pairs": n.pairs,
                });
            }
            if !wakes.cores.is_empty() {
                let cores = wakes.cores.iter().map(|w| {
                    json!({
                        "upstream": w.upstream,
                        "downstream": w.downstream,
                        "height": w.height,
                        "radius": w.radius,
                        "strip_width": w.strip_width,
                        "core": [w.clear.chord_factor, w.clear.width_factor, w.clear.source_factor],
                    })
                });
                v["wake_cores"] = cores.collect();
            }
            if !wakes.splits.is_empty() {
                v["split_wings"] = crate::wake_cores::splits_json(&wakes.splits);
            }
            if !wakes.uneven.is_empty() {
                let of = |j: &volar_geom::split_wings::UnevenJoint| {
                    let mut v = json!({"surfaces": j.names, "widths": j.widths});
                    if let Some(n) = j.strips {
                        v["strips"] = n.into();
                    }
                    v
                };
                v["uneven_joints"] = wakes.uneven.iter().map(of).collect();
            }
            if let Some(p) = polars {
                v["polars"] = p.clone();
            }
            if let Some(uses) = limits {
                v["limits"] = uses
                    .iter()
                    .map(|u| json!({"what": u.what, "avl": u.avl_name, "used": u.used, "limit": u.limit}))
                    .collect();
            }
            v
        }
        Outcome::Refused(e) => json!({
            "file": name,
            "status": "error",
            "error": {"line": e.line, "column": e.column, "message": e.message},
        }),
        Outcome::Unreadable(msg) => json!({
            "file": name,
            "status": "error",
            "error": {"line": null, "column": null, "message": msg},
        }),
    };
    format!("{v}\n")
}

/// The lists `volar check --json` adds on request: `--controls`,
/// `--designs`, `--airfoils` and `--limits`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JsonLists {
    pub controls: bool,
    pub designs: bool,
    pub airfoils: bool,
    pub limits: bool,
}

/// T1132: `NAME.polars` beside the `.avl` file `path`, if there is one.
fn beside_polars(path: &Path) -> Option<std::path::PathBuf> {
    let beside = volar_io::case::companion_path(path, "polars");
    (!crate::input::is_stdin(path) && beside.is_file()).then_some(beside)
}

/// `volar check --json`'s line for the `.avl` file `path` ([`json_report`]),
/// and whether its exit code is 0 (T3015: Python's `volar.check` too).
pub fn file_json(path: &Path, lists: JsonLists, polars: Option<&Path>) -> (String, bool) {
    let beside = beside_polars(path);
    let polars = polars.or(beside.as_deref());
    let name = path.display().to_string();
    let bytes = match crate::input::read(path) {
        Ok(b) => b,
        Err(e) => {
            let msg = format!("can't read {name}: {e}");
            return (json_report(&name, &Outcome::Unreadable(msg)), false);
        }
    };
    let dir = path.parent().unwrap_or(Path::new(""));
    let file = match volar_geom::input::load_avl_bytes(&bytes, dir) {
        Ok(f) => f,
        Err(e) => return (json_report(&name, &Outcome::Refused(&e)), false),
    };
    let latin1 = volar_io::text::decode(&bytes).latin1;
    // T1161: the side file's counts, or its stop (exit code 1).
    let side = polars.map(|side| polars_json(side, &file));
    let passed = side.as_ref().is_none_or(|(_, failed)| !failed);
    // T3321: the run-case file, on which AVL may stop (exit code 1).
    let run = RunFile::beside(path, &file);
    let passed = passed && run.as_ref().is_none_or(|r| !r.crashes());
    let outcome = Outcome::Loaded {
        polars: side.map(|(v, _)| v),
        run: run.as_ref().map(json_run),
        wakes: Box::new(wake_notes(&file, dir, latin1)),
        bare: BareSections::of(&file, dir).into(),
        turned: TurnedFin::of(&file, dir).into(),
        sizes: ReferenceDoubt::of(&file, dir).into(),
        file: &file,
        latin1,
        controls: lists.controls,
        designs: lists.designs,
        airfoils: lists
            .airfoils
            .then(|| json_airfoils(&airfoil_uses(&file, dir))),
        mass: if crate::input::is_stdin(path) {
            None
        } else {
            beside_mass(path).map(|(mass_name, m)| {
                let mut v: serde_json::Value = serde_json::from_str(&crate::mass::json_report(
                    &mass_name,
                    &m,
                    Some(&name),
                    file.header.xyz_ref,
                    None,
                ))
                .expect("volar mass --json is JSON");
                // T3938: what only the model tells of it.
                if let Some(far) = volar_geom::far_center::far_mass_center(&file, &m) {
                    v["far_center"] = far.into();
                }
                v
            })
        },
        limits: if lists.limits {
            volar_geom::input::limit_uses(&file, dir)
        } else {
            None
        },
    };
    (json_report(&name, &outcome), passed)
}

/// `volar check --avl-text` (T2789): the text AVL's INPUT prints for the
/// file at `path`, named as given ([`volar_geom::input::load_avl_text`]), as
/// its bytes on standard output. Exit code 1 for a file that can't be read
/// or that AVL refuses, as the plain check reports it; 2, with the reason on
/// standard error, for one whose text VOLAR does not have in full.
pub fn avl_text(path: &Path) -> ExitCode {
    use std::io::Write;
    let name = path.display().to_string();
    let bytes = match crate::input::read(path) {
        Ok(b) => b,
        Err(e) => {
            crate::tell_line!("volar check: can't read {name}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let dir = path.parent().unwrap_or(Path::new(""));
    let latin1 = volar_io::text::decode(&bytes).latin1;
    match volar_geom::input::load_avl_text(&bytes, dir, &name) {
        Ok((_, text)) => match text.more {
            Some(w) => {
                let mut line = format!("volar check: {name}:{}: ", w.line).into_bytes();
                line.extend(file_text(&w.message, latin1));
                line.extend_from_slice(b"; VOLAR does not have all of AVL's text\n");
                let _ = std::io::stderr().lock().write_all(&line);
                ExitCode::from(2)
            }
            None => {
                let mut out = crate::output::out();
                match out.write_all(&text.bytes).and_then(|()| out.flush()) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(_) => ExitCode::FAILURE,
                }
            }
        },
        Err(e) => {
            let _ = std::io::stderr()
                .lock()
                .write_all(&error_text(&name, &bytes, latin1, &e));
            ExitCode::FAILURE
        }
    }
}

/// Why `volar check` can't take these several files (T3097): an option or
/// standard input that is one model's.
pub fn not_for_several(
    files: &[std::path::PathBuf],
    polars: bool,
    avl_text: bool,
) -> Option<&'static str> {
    let stdin = files.iter().filter(|f| crate::input::is_stdin(f)).count();
    if polars {
        Some("--polars names the side file of one .avl file: check the others apart")
    } else if avl_text {
        Some("--avl-text prints the text of one .avl file")
    } else if stdin > 1 {
        Some("standard input (-) can be only one of the files")
    } else {
        None
    }
}

/// Run `volar check` on `path`: exit code 0 when the file loads, 1 when it
/// can't be read or AVL would refuse it (or stop while building it). With
/// `json`, the result goes to standard output as one JSON object
/// ([`json_report`]), errors included. With `controls`, a file that loads
/// is followed by AVL's variable/constraint table
/// ([`volar_geom::input::variable_table`]), written as AVL's bytes, or with
/// `json` gets a `controls` list ([`json_controls`]). With `limits`, the
/// file's counts against AVL's array limits follow the report
/// ([`volar_geom::input::limits_text`]), or with `json` a `limits` list.
/// With `designs` (T1269), each DESIGN line follows ([`designs_text`]), or
/// with `json` a `designs_used` list ([`json_designs`]).
/// With `airfoils` (T2582), each section's airfoil ([`airfoils_text`]), or
/// with `json` an `airfoils` list ([`json_airfoils`]).
/// With `names` (text only), AVL's "Building ..." lines
/// ([`building_lines`]) come before the report.
pub fn run(
    path: &Path,
    json: bool,
    (controls, designs, airfoils): (bool, bool, bool),
    limits: bool,
    names: bool,
    polars: Option<&Path>,
) -> ExitCode {
    // With `json`, `controls` adds the list to the JSON object instead.
    if json {
        let lists = JsonLists {
            controls,
            designs,
            airfoils,
            limits,
        };
        let (text, passed) = file_json(path, lists, polars);
        crate::say!("{text}");
        return if passed {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let beside = beside_polars(path);
    let polars = polars.or(beside.as_deref());
    let name = path.display().to_string();
    let bytes = match crate::input::read(path) {
        Ok(b) => b,
        Err(e) => {
            crate::tell_line!("volar check: can't read {name}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let dir = path.parent().unwrap_or(Path::new(""));
    // AVL reads bytes (text that is not UTF-8 is read as Latin-1), samples
    // each airfoil and body shape at its line, and stops while placing the
    // strips of a surface whose Nspanwise is too few for its sections.
    let result = volar_geom::input::load_avl_bytes(&bytes, dir);
    let latin1 = volar_io::text::decode(&bytes).latin1;
    match result {
        Ok(file) => {
            if names {
                use std::io::Write;
                let mut out = crate::output::out();
                // Names are the file's bytes (Latin-1 stays Latin-1).
                if out
                    .write_all(&building_lines(&file, latin1))
                    .and_then(|()| out.flush())
                    .is_err()
                {
                    return ExitCode::FAILURE;
                }
            }
            {
                use std::io::Write;
                let mut out = crate::output::out();
                if out
                    .write_all(&report(&name, &file, latin1))
                    .and_then(|()| out.flush())
                    .is_err()
                {
                    return ExitCode::FAILURE;
                }
            }
            // T818: reference values AVL changes or keeps silently.
            let (refs_text, refs_error) = reference_lines(&name, &bytes, &file);
            crate::say!("{refs_text}");
            // T2777, T3085: surfaces without a vortex; T2761: surfaces
            // the rate terms can't lag; T2675: wakes whose cores reach a tail.
            // T3129: slopes AVL gets wrong with both symmetry planes.
            let empty = EmptySurfaces::of(&file).notes(&file);
            let idle = IdleControl::of(&file);
            let empty = empty
                .into_iter()
                .chain(idle.iter().map(ToString::to_string));
            // T3573: controls that a run file can't name.
            let misread = MisreadControl::of(&file);
            let empty = empty.chain(misread.iter().map(ToString::to_string));
            // T3631: sections without an airfoil among cambered ones.
            let bare = BareSections::of(&file, dir);
            let empty = empty.chain(bare.iter().map(ToString::to_string));
            let turned = TurnedFin::of(&file, dir);
            let empty = empty.chain(turned.iter().map(ToString::to_string));
            let halves = LoneHalf::of(&file);
            let empty = empty.chain(halves.iter().map(ToString::to_string));
            let sizes = ReferenceDoubt::of(&file, dir);
            let empty = empty.chain(sizes.iter().map(ToString::to_string));
            let planes = BothPlanes::of(&file).map(|n| n.to_string());
            let wakes = wake_notes(&file, dir, latin1);
            let lag = wakes.lag.map(|n| n.to_string());
            let cores = wakes.cores.iter().map(ToString::to_string);
            // T3964: surfaces that meet but have different components.
            let splits = wakes.splits.iter().map(ToString::to_string);
            // T3968: and those whose strips differ much in width there.
            let uneven = wakes.uneven.iter().map(ToString::to_string);
            let joints = splits.chain(uneven);
            let mut noted = false;
            for note in empty.chain(planes).chain(lag).chain(cores).chain(joints) {
                noted = true;
                use std::io::Write;
                let text = file_text(&format!("{name}: note: {note}\n"), latin1);
                let mut out = crate::output::out();
                if out.write_all(&text).and_then(|()| out.flush()).is_err() {
                    return ExitCode::FAILURE;
                }
            }
            // T4066: where they are explained.
            if noted {
                crate::say_line!("{NOTES_LINE}");
            }
            // The .mass file AVL's start-up reads beside the .avl file
            // (T298), before the .run file.
            if !crate::input::is_stdin(path)
                && let Some((mass_name, m)) = beside_mass(path)
            {
                use std::io::Write;
                let text = mass_lines(&mass_name, &m, &file);
                let bytes = match volar_io::text::latin1_bytes(&text).filter(|_| m.latin1) {
                    Some(b) => b,
                    None => text.into_bytes(),
                };
                let mut out = crate::output::out();
                if out.write_all(&bytes).and_then(|()| out.flush()).is_err() {
                    return ExitCode::FAILURE;
                }
            }
            // The .run file AVL's start-up reads beside the .avl file
            // (task T628).
            let (text, run_crashed) = run_file_text(path, &file);
            crate::say!("{text}");
            // T1102: the section-polar side file.
            let polars_failed = match polars {
                Some(side) => match polars_text(side, &file) {
                    Ok((text, failed)) => {
                        crate::say!("{text}");
                        failed
                    }
                    Err(msg) => {
                        crate::tell_line!("volar check: {msg}");
                        true
                    }
                },
                None => false,
            };
            if limits && let Some(uses) = volar_geom::input::limit_uses(&file, dir) {
                crate::say!("{}", volar_geom::input::limits_text(&name, &uses));
            }
            if designs {
                crate::say!("{}", designs_text(&name, &file));
            }
            if airfoils {
                crate::say!("{}", airfoils_text(&name, &airfoil_uses(&file, dir)));
            }
            if controls {
                use std::io::Write;
                let mut out = crate::output::out();
                // Names are AVL's bytes, which may cut a UTF-8 character.
                if out
                    .write_all(&volar_geom::input::variable_table(&file))
                    .and_then(|()| out.flush())
                    .is_err()
                {
                    return ExitCode::FAILURE;
                }
            }
            if run_crashed || refs_error || polars_failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            use std::io::Write;
            let _ = std::io::stderr()
                .lock()
                .write_all(&error_text(&name, &bytes, latin1, &e));
            ExitCode::FAILURE
        }
    }
}

/// The side file `side` of `file` as `volar check --polars` reads it
/// (T1102, T1161).
enum SideReport {
    /// It reads: `with` of `total` sections have a polar, from `tables`
    /// polar tables; `summary` per section (T1132).
    Counts {
        with: usize,
        total: usize,
        tables: usize,
        summary: Vec<volar_aero::polar::SectionPolarSummary>,
        /// The strips (from 1, in the lattice's order) neither of whose
        /// sections has a polar (T1173).
        uncovered: Vec<usize>,
        /// How many strips take their profile drag from the section polars,
        /// from their `CDCL` lines and from neither (T2669).
        drag: [usize; 3],
        /// The polars that would roll and yaw a symmetric airplane
        /// (`volar_aero::polar::symmetry_plane_warnings`, T1181).
        symmetry: Vec<volar_aero::polar::SymmetryPlaneWarning>,
        /// The controls with a flap table and its deflections in degrees
        /// (T2727), in the side file's order.
        flaps: Vec<(String, Vec<f64>)>,
        /// The polar files whose lift slope (T3899) or drag (T3931) can't be a
        /// section's.
        doubts: Vec<volar_aero::polar_doubt::SidePolarDoubt>,
    },
    /// It stops: every line that is refused (T3068), with its message.
    Stop(Vec<(usize, String)>),
}

/// Reads `side` for `file`; `Err` when it can't be read.
fn side_report(side: &Path, file: &AvlFile) -> Result<SideReport, String> {
    let name = side.display().to_string();
    let text =
        volar_io::text::read_polar_text(side).map_err(|e| format!("can't read {name}: {e}"))?;
    let dir = side.parent().unwrap_or(Path::new(""));
    let read = volar_aero::side_flaps::read_side_file_with_flaps(&text, file, dir);
    Ok(match read {
        Ok((p, flaps)) => SideReport::Counts {
            with: p.sections.iter().flatten().filter(|s| s.is_some()).count(),
            total: p.sections.iter().map(Vec::len).sum(),
            tables: p.tables.len(),
            summary: volar_aero::polar::polar_summary(&p, file),
            uncovered: uncovered_strips(&p, file),
            drag: drag_sources(&p, file),
            symmetry: volar_aero::polar::symmetry_plane_warnings(&p, file),
            doubts: volar_aero::polar_doubt::side_polar_doubts(&text, file, dir),
            flaps: {
                let names = file.control_names();
                flaps
                    .iter()
                    .map(|f| {
                        let name = names[f.control].to_string();
                        (name, f.table.deflections().to_vec())
                    })
                    .collect()
            },
        },
        Err(_) => {
            let refused = refused_lines(&text, file, dir, FlapLines::Read);
            SideReport::Stop(refused.iter().map(|e| (e.line(), e.message())).collect())
        }
    })
}

/// The strips (from 1, in the lattice's order: each surface, then its
/// `YDUPLICATE` image) neither of whose sections has a polar in `polars`,
/// so they keep the `CDCL` or zero profile drag (T1173); none when the
/// spanwise spacing stops (the lattice reports that).
pub(crate) fn uncovered_strips(
    polars: &volar_aero::polar::SpanPolars,
    file: &AvlFile,
) -> Vec<usize> {
    let Ok(weights) = volar_aero::polar::strip_weights(file) else {
        return Vec::new();
    };
    weights
        .iter()
        .enumerate()
        .filter(|(_, w)| {
            let secs = &polars.sections[w.surface];
            secs[w.section].is_none() && secs[w.section + 1].is_none()
        })
        .map(|(j, _)| j + 1)
        .collect()
}

/// How many strips of `file` take their profile drag from `polars`, from
/// their own `CDCL` lines and from neither (T2669;
/// [`volar_aero::polar::StripWeight::drag_source`]); zeros when the spanwise
/// spacing stops.
fn drag_sources(polars: &volar_aero::polar::SpanPolars, file: &AvlFile) -> [usize; 3] {
    use volar_aero::polar::DragSource;
    let weights = volar_aero::polar::strip_weights(file).unwrap_or_default();
    let of = |s| {
        weights
            .iter()
            .filter(|w| w.drag_source(polars) == s)
            .count()
    };
    [DragSource::Polar, DragSource::Cdcl, DragSource::None].map(of)
}

/// `strips` (increasing) as runs: `1-3, 7`.
fn strip_runs(strips: &[usize]) -> String {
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
    runs.join(", ")
}

/// What `volar check --polars FILE` (T1102) prints for the side file
/// `side` of `file`: every refused line as `FILE:LINE: error: ...`
/// (T3068; `true`: exit code 1), else `FILE: K of N sections have a polar (T
/// polar tables)`, the line `FILE: simple sweep theory on (swept)` when
/// the side file has the `swept` line (T1438), followed by one line per section
/// (`volar_aero::polar::polar_summary_text`, T1132), one line per flap
/// table (`FILE: flap table: ...`, T2727) and, when some strips
/// have no section polar, a note naming them (T1173) with where every
/// strip's profile drag comes from (T2669), then one
/// `FILE: warning: ...` line per polar that would roll and yaw a
/// symmetric airplane (T1181) and one `FILE:LINE: warning: ...` per polar
/// file whose lift slope can't be a section's (T3899). `Err` when the side file can't be read.
pub fn polars_text(side: &Path, file: &AvlFile) -> Result<(String, bool), String> {
    let name = side.display().to_string();
    Ok(match side_report(side, file)? {
        SideReport::Counts {
            with,
            total,
            tables,
            summary,
            uncovered,
            drag,
            symmetry,
            flaps,
            doubts,
        } => {
            // T1438: a side file with the `swept` line says so.
            let swept = if std::fs::read(side)
                .is_ok_and(|b| volar_aero::polar::side_file_swept(&String::from_utf8_lossy(&b)))
            {
                format!("{name}: simple sweep theory on (swept)\n")
            } else {
                String::new()
            };
            let mut text = format!(
                "{name}: {with} of {total} sections have a polar ({tables} polar table{})\n{swept}{}",
                if tables == 1 { "" } else { "s" },
                volar_aero::polar::polar_summary_text(&summary)
            );
            // T2727: the flap tables of the stall model.
            for (control, at) in &flaps {
                text.push_str(&format!(
                    "{name}: flap table: control {control}, {} deflection{} from {} to {} deg\n",
                    at.len(),
                    if at.len() == 1 { "" } else { "s" },
                    at[0],
                    at[at.len() - 1]
                ));
            }
            // T1173: the strips no section polar covers.
            if !uncovered.is_empty() {
                text.push_str(&format!(
                    "{name}: note: no section polar covers strip{} {} (profile drag: {} strip{} from section polars, {} from CDCL lines, {} without)\n",
                    if uncovered.len() == 1 { "" } else { "s" },
                    strip_runs(&uncovered),
                    drag[0],
                    if drag[0] == 1 { "" } else { "s" },
                    drag[1],
                    drag[2]
                ));
            }
            // T1181: the polars that roll and yaw a symmetric airplane.
            for w in &symmetry {
                text.push_str(&format!("{name}: warning: {w}\n"));
            }
            for s in &doubts {
                text.push_str(&format!("{name}:{}: warning: {s}\n", s.line));
            }
            (text, false)
        }
        SideReport::Stop(refused) => {
            let lines = refused.iter();
            let text = lines.map(|(line, why)| format!("{name}:{line}: error: {why}\n"));
            (text.collect(), true)
        }
    })
}

/// `volar check --polars FILE --json`'s `polars` object (T1161): the file
/// as given and the counts of [`polars_text`]'s line (`sections_with_polar`,
/// `sections`, `tables`) with the per-section `summary` (T1132:
/// `volar_aero::polar::SectionPolarSummary` as serde writes it) and the
/// `uncovered_strips` of the text's note (T1176), the
/// `profile_drag_strips` counts of its bracket (T2669: `polar`, `cdcl` and
/// `none`), its
/// `symmetry_plane_warnings` (T1181: surface, table from 1, cm, message)
/// and whether it has the
/// `swept` line (T1437), its `flaps` when it has flap tables (T2727:
/// `control` and `deflections` in degrees) and its `slope_warnings` when a
/// polar file has one (T3899), or its stop
/// as `error` (`line`, `message`; a file that can't be read has line
/// `null`) with every refused line in `errors` (T3068). `true` when it stops (exit code 1).
pub fn polars_json(side: &Path, file: &AvlFile) -> (serde_json::Value, bool) {
    use serde_json::json;
    let name = side.display().to_string();
    match side_report(side, file) {
        Ok(SideReport::Counts {
            with,
            total,
            tables,
            summary,
            uncovered,
            drag,
            symmetry,
            flaps,
            doubts,
        }) => {
            let mut report = json!({
                "file": name,
                "sections_with_polar": with,
                "sections": total,
                "tables": tables,
                "summary": serde_json::to_value(&summary).expect("the summary serializes"),
                // T1176: the strips no section polar covers (T1173).
                "uncovered_strips": uncovered,
                // T2669: where the strips' profile drag comes from.
                "profile_drag_strips": {"polar": drag[0], "cdcl": drag[1], "none": drag[2]},
                // T1181: the text's warnings, one object each.
                "symmetry_plane_warnings": symmetry
                    .iter()
                    .map(|w| json!({
                        "surface": w.name.trim(),
                        "table": w.table + 1,
                        "cm": w.cm,
                        "message": w.to_string(),
                    }))
                    .collect::<Vec<_>>(),
                // T1437: the side file's `swept` line.
                "swept": crate::strip_polars::side_swept(side),
            });
            // T2727: only a side file with flap lines has the key.
            if !flaps.is_empty() {
                report["flaps"] = flaps
                    .iter()
                    .map(|(control, at)| json!({"control": control, "deflections": at}))
                    .collect();
            }
            // T3899, T3931: only a side file with such a polar has the keys.
            for d in &doubts {
                use volar_aero::polar_doubt::PolarDoubt::{Drag, Slope};
                let (key, reynolds, mach) = match d.doubt {
                    Slope(s) => ("slope_warnings", s.reynolds, s.mach),
                    Drag(c) => ("drag_warnings", c.reynolds, c.mach),
                };
                let mut warning = json!({
                    "line": d.line,
                    "file": d.name,
                    "reynolds": reynolds,
                    "mach": mach,
                    "message": d.to_string(),
                });
                match d.doubt {
                    Slope(s) => {
                        warning["slope"] = s.slope.into();
                        warning["thin_airfoil_slope"] = s.thin.into();
                    }
                    Drag(c) => {
                        warning["least_cd"] = c.least.into();
                        warning["flat_plate_cd"] = c.plate.into();
                    }
                }
                match report[key].as_array_mut() {
                    Some(told) => told.push(warning),
                    None => report[key] = json!([warning]),
                }
            }
            (report, false)
        }
        Ok(SideReport::Stop(refused)) => {
            let lines = refused.iter();
            let errors: Vec<_> = lines
                .map(|(line, why)| with_likely(json!({"line": line, "message": why})))
                .collect();
            (
                json!({"file": name, "error": errors[0], "errors": errors}),
                true,
            )
        }
        Err(message) => (
            json!({"file": name, "error": {"line": null, "message": message}}),
            true,
        ),
    }
}

/// `<name>.mass` beside the `.avl` file at `path`, read as AVL's `LOAD`
/// reads it, with its name as messages print it; `None` when there is no
/// such file (AVL then goes on without one).
pub fn beside_mass(path: &Path) -> Option<(String, volar_io::mass::MassFile)> {
    let p = volar_io::case::companion_path(path, "mass");
    let bytes = std::fs::read(&p).ok()?;
    Some((
        p.display().to_string(),
        volar_io::mass::parse_mass_bytes(&bytes),
    ))
}

/// What `volar check` prints for the mass file beside the `.avl` file
/// (T298): its warnings (`<mass>:<line>: warning: ...`, as `volar mass`
/// prints them), then one summary line: `<mass>: mass M <unit>, C.G. X Y Z
/// <unit>, N items, W warnings` (the numbers in the named units, to six
/// significant digits), or, when the masses sum to zero, `<mass>: mass 0,
/// so AVL gets no C.G. (N items, W warnings)`, then (T3938) a note when that
/// C.G. lies far outside the airplane of `file`, (T3935) a note on the line of
/// each row whose inertias no solid body has and (T3858) a note for each
/// of `g` and `rho` that a file with named units doesn't set.
pub fn mass_lines(mass_name: &str, m: &volar_io::mass::MassFile, file: &AvlFile) -> String {
    let mut out = String::new();
    for w in &m.warnings {
        out.push_str(&format!("{mass_name}:{}: warning: {}\n", w.line, w.message));
    }
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let counts = format!(
        "{}, {}",
        plural(m.items.len(), "item", "items"),
        plural(m.warnings.len(), "warning", "warnings")
    );
    // Six significant digits, in the shortest form that shows them.
    let short = |v: f64| -> String {
        let r = volar_io::text::six_digits(v);
        if r == 0.0 {
            "0".to_string()
        } else if (1e-4..1e15).contains(&r.abs()) {
            format!("{r}")
        } else {
            format!("{r:e}")
        }
    };
    let unit = |u: &str, default: &str| {
        if u.is_empty() {
            default.to_string()
        } else {
            u.to_string()
        }
    };
    match m.properties() {
        Some(p) => out.push_str(&format!(
            "{mass_name}: mass {} {}, C.G. {} {} {} {}, {counts}\n",
            short(p.mass),
            unit(&m.mass_unit.unit, "Munit"),
            short(p.cg[0]),
            short(p.cg[1]),
            short(p.cg[2]),
            unit(&m.length_unit.unit, "Lunit"),
        )),
        None => out.push_str(&format!(
            "{mass_name}: mass 0, so AVL gets no C.G. ({counts})\n"
        )),
    }
    if let Some(far) = volar_geom::far_center::far_mass_center(file, m) {
        out.push_str(&format!("{mass_name}: note: {far}\n"));
    }
    // T3935: rows with the inertias of no body.
    for (line, message) in m.odd_inertias() {
        out.push_str(&format!("{mass_name}:{line}: note: {message}\n"));
    }
    for (_, message) in m.not_set() {
        out.push_str(&format!("{mass_name}: note: {message}\n"));
    }
    out
}

/// What `volar check` says about the reference values `Sref Cref Bref`
/// (the fourth significant line; T818), and whether any is an error:
///
/// - zero or less: `<name>:<line>:<col>: warning: Sref is 0, not positive;
///   AVL uses 1 instead` (AVL's INPUT sets it to 1 without a word);
/// - NaN or infinite: `<name>:<line>:<col>: error: Sref is NaN, not a
///   finite number; AVL keeps it and its results are NaN (VOLAR's solver
///   refuses it)`.
///
/// The column is the value's own on that line.
pub fn reference_lines(name: &str, bytes: &[u8], file: &AvlFile) -> (String, bool) {
    let h = &file.header;
    let values = [("Sref", h.sref), ("Cref", h.cref), ("Bref", h.bref)];
    if values.iter().all(|(_, v)| v.is_finite() && *v > 0.0) {
        return (String::new(), false);
    }
    let decoded = volar_io::text::decode(bytes);
    let line = volar_io::lexer::significant_lines_in(&decoded.text, decoded.latin1).nth(3);
    // The byte offsets in the line of its first three fields (separated by
    // blanks, tabs or commas, as a list-directed READ takes them).
    let starts: Vec<usize> = line.map_or_else(Vec::new, |l| {
        let mut out = Vec::new();
        let mut inside = false;
        for (i, c) in l.full.char_indices() {
            let sep = matches!(c, ' ' | '\t' | ',');
            if !sep && !inside {
                out.push(i);
            }
            inside = !sep;
        }
        out
    });
    let mut text = String::new();
    let mut error = false;
    // Short: 0, -12, 0.5; 1e300, 1e-9 in exponent form.
    let show = |v: f64| {
        if v == 0.0 || !v.is_finite() || (1e-4..1e16).contains(&v.abs()) {
            format!("{v}")
        } else {
            format!("{v:e}")
        }
    };
    for (k, (label, v)) in values.iter().enumerate() {
        let shown = show(*v);
        let at = match (line, starts.get(k)) {
            (Some(l), Some(&b)) => format!("{}:{}", l.number, l.column_at(b + 1)),
            (Some(l), None) => format!("{}:{}", l.number, l.column),
            _ => "0:0".to_string(),
        };
        if !v.is_finite() {
            error = true;
            text.push_str(&format!(
                "{name}:{at}: error: {label} is {shown}, not a finite number; AVL keeps it and its \
                 results are NaN (VOLAR's solver refuses it)\n"
            ));
        } else if *v <= 0.0 {
            text.push_str(&format!(
                "{name}:{at}: warning: {label} is {shown}, not positive; AVL uses 1 instead\n"
            ));
        }
    }
    (text, error)
}

/// The run-case file AVL's start-up reads beside an `.avl` file
/// (`<name>.run`, task T628), read with that file's controls.
struct RunFile {
    /// Its path as `volar check` names it.
    name: String,
    /// How many run cases it has: 0 with an `error`.
    cases: usize,
    report: volar_io::run::read::RunGetReport,
    /// Its warnings, each with its line: `report`'s and (T3566) the cases
    /// that no command can trim.
    warnings: Vec<(usize, String)>,
    /// T3319: the cases that leave out what the `.avl` file gives.
    left_out: Vec<volar_io::run::read::LeftOut>,
    /// T3842: the cases with a mass that lack another value of `volar modes`, and
    /// (T3949) those without any beside a mass file.
    not_for_modes: Vec<volar_io::run::read::NotForModes>,
    /// T3938: the cases with a center of gravity far outside the airplane.
    far_centers: Vec<volar_geom::far_center::FarCase>,
    /// T3935: the cases whose inertias no solid body has.
    odd_inertias: Vec<volar_io::run::mass::OddInertia>,
    /// T3855: the first case, when none has the mass file's masses.
    other_mass: Option<volar_io::run::mass::OtherMass>,
    /// The mass file beside the model, and its name.
    mass: Option<(String, volar_io::mass::MassFile)>,
}

/// The warnings of a `.run` file, each with its line, in the order of those
/// lines: AVL's own and the ones on lines it skips or cuts
/// ([`volar_io::run::read::RunWarning`]), and each run case that no command
/// can trim ([`volar_geom::input::IllPosedCase`], T3566).
pub fn run_warnings(
    file: &AvlFile,
    bytes: &[u8],
    report: &volar_io::run::read::RunGetReport,
    tables: &volar_io::run::read::RunTables,
) -> Vec<(usize, String)> {
    let ill_posed = volar_geom::input::IllPosedCase::all(file, bytes, report, tables);
    let mut warnings: Vec<_> = report
        .warnings
        .iter()
        .map(|w| (w.line, w.message()))
        .chain(ill_posed.iter().map(|c| (c.line, c.message())))
        .collect();
    warnings.sort_by_key(|(line, _)| *line);
    warnings
}

impl RunFile {
    /// The one beside `path`, whose model is `file`; `None` when it can't
    /// be read or `path` is the standard input.
    fn beside(path: &Path, file: &AvlFile) -> Option<Self> {
        if crate::input::is_stdin(path) {
            return None;
        }
        let run = volar_io::case::companion_path(path, "run");
        let bytes = std::fs::read(&run).ok()?;
        let controls = file.control_name_bytes();
        let mut tables = volar_io::run::read::RunTables::zeroed(controls.len());
        let names = volar_io::run::names::RunNames::new(&controls);
        let report = volar_io::run::read::read_run_bytes(&bytes, &names, &mut tables);
        let beside = volar_io::case::companion_path(path, "mass");
        let name = beside.file_name().unwrap_or_default().to_string_lossy();
        let mass = volar_io::mass::read_mass_file(&beside).ok();
        let mass = mass.map(|m| (name.into_owned(), m));
        Some(Self {
            warnings: run_warnings(file, &bytes, &report, &tables),
            name: run.display().to_string(),
            cases: if report.error.is_none() {
                tables.nrun
            } else {
                0
            },
            left_out: volar_io::run::read::left_out(&bytes, &names, &report, &file.header),
            far_centers: volar_geom::far_center::FarCase::all(
                file,
                &bytes,
                &names,
                &report,
                &tables,
                &[],
            ),
            odd_inertias: volar_io::run::mass::OddInertia::all(&bytes, &names, &report, &tables),
            not_for_modes: volar_io::run::read::not_for_modes(
                &bytes,
                &names,
                &report,
                mass.as_ref().map(|(_, m)| m),
            ),
            other_mass: mass.as_ref().and_then(|(_, m)| {
                volar_io::run::mass::OtherMass::of(&bytes, &names, &report, &tables, m)
            }),
            mass,
            report,
        })
    }

    /// The mass file and its name, as the notes take them.
    fn mass(&self) -> Option<(&str, &volar_io::mass::MassFile)> {
        self.mass.as_ref().map(|(name, mass)| (name.as_str(), mass))
    }

    /// Whether AVL stops with a Fortran error on it.
    fn crashes(&self) -> bool {
        use volar_io::run::read::RunGetError;
        matches!(self.report.error, Some(RunGetError::AvlCrash { .. }))
    }

    /// The line and the words of the error that makes AVL use its default
    /// run cases or stop.
    fn error(&self) -> Option<(usize, String)> {
        use volar_io::run::read::RunGetError;
        match self.report.error.as_ref()? {
            RunGetError::ReadError { line, text } => Some((
                *line,
                format!(
                    "not a number: {text}; AVL 3.52 reads no run cases from the file and uses its \
                     default ones"
                ),
            )),
            RunGetError::AvlCrash { line } => Some((
                *line,
                "a blank value or run-case index; AVL 3.52 stops with \"Fortran runtime error: \
                 End of file\""
                    .to_string(),
            )),
        }
    }
}

/// What `volar check` prints after the report about the run-case file AVL's
/// start-up reads beside `path` (`<name>.run`, task T628), and whether AVL
/// would stop on it: nothing when there is no such file; else its
/// warnings (`<run>:<line>: warning: ...`; T3566: also the cases that no
/// command can trim) and one summary line, the run
/// cases read (`<run>: 2 run cases, 1 warning`) with a note under it for
/// each that leaves out what the `.avl` file gives (T3319), or the error
/// that makes AVL use its default run cases or stop.
pub fn run_file_text(path: &Path, file: &AvlFile) -> (String, bool) {
    let Some(run) = RunFile::beside(path, file) else {
        return (String::new(), false);
    };
    let name = &run.name;
    let mut text = String::new();
    for (line, message) in &run.warnings {
        text.push_str(&format!("{name}:{line}: warning: {message}\n"));
    }
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    if let Some((line, message)) = run.error() {
        text.push_str(&format!("{name}:{line}: error: {message}\n"));
    } else {
        text.push_str(&format!(
            "{name}: {}, {}\n",
            plural(run.cases, "run case", "run cases"),
            plural(run.warnings.len(), "warning", "warnings")
        ));
        for c in &run.left_out {
            text.push_str(&format!("{name}:{}: note: {}\n", c.line, c.message()));
        }
        for c in &run.not_for_modes {
            let message = c.message(run.mass());
            text.push_str(&format!("{name}:{}: note: {message}\n", c.line));
        }
        for c in &run.far_centers {
            text.push_str(&format!("{name}:{}: note: {}\n", c.line, c.message));
        }
        for c in &run.odd_inertias {
            text.push_str(&format!("{name}:{}: note: {}\n", c.line, c.message));
        }
        if let (Some(c), Some((mass, _))) = (&run.other_mass, run.mass()) {
            text.push_str(&format!("{name}:{}: note: {}\n", c.line, c.message(mass)));
        }
    }
    (text, run.crashes())
}

/// T3321: the same as `volar check --json`'s `run`: its `file`, `cases`,
/// `warnings`, `left_out` (each case's `line`, `case`, `message` and
/// `parameters`, the `.avl` file's values by name), an `error` when AVL
/// reads no run case from it, and `not_for_modes` (each case's `line`, `case`,
/// `message` and `parameters`, the names; T3842) when there is one,
/// `far_centers` (T3938) and `odd_inertias` (T3935; each case's `line`, `case`
/// and `message`) likewise, and
/// `other_mass` (T3855) when no case has the `.mass` file's masses.
fn json_run(run: &RunFile) -> serde_json::Value {
    use serde_json::json;
    let line = |line: usize, message: String| json!({"line": line, "message": message});
    let left_out = run.left_out.iter().map(|c| {
        let values = c.parameters.iter().map(|(p, x)| {
            let name = String::from_utf8_lossy(&p.name()).trim_end().to_string();
            (name, json!(x))
        });
        json!({
            "line": c.line,
            "case": c.case,
            "message": c.message(),
            "parameters": values.collect::<serde_json::Map<_, _>>(),
        })
    });
    let warnings = run.warnings.iter().cloned();
    let mut v = json!({
        "file": run.name,
        "cases": run.cases,
        "warnings": warnings.map(|(n, w)| line(n, w)).collect::<Vec<_>>(),
        "left_out": left_out.collect::<Vec<_>>(),
    });
    if let Some((n, message)) = run.error() {
        v["error"] = line(n, message);
    }
    if !run.not_for_modes.is_empty() {
        let cases = run.not_for_modes.iter().map(|c| {
            let names = c.parameters.iter().map(|p| {
                let name = p.name();
                String::from_utf8_lossy(&name).trim_end().to_string()
            });
            json!({
                "line": c.line,
                "case": c.case,
                "message": c.message(run.mass()),
                "parameters": names.collect::<Vec<_>>(),
            })
        });
        v["not_for_modes"] = cases.collect::<Vec<_>>().into();
    }
    if !run.far_centers.is_empty() {
        let cases = run.far_centers.iter();
        v["far_centers"] = cases
            .map(|c| json!({"line": c.line, "case": c.case, "message": c.message}))
            .collect();
    }
    if !run.odd_inertias.is_empty() {
        let cases = run.odd_inertias.iter();
        v["odd_inertias"] = cases
            .map(|c| json!({"line": c.line, "case": c.case, "message": c.message}))
            .collect();
    }
    if let (Some(c), Some((mass, _))) = (&run.other_mass, run.mass()) {
        let values = |pick: fn(&(_, f64, f64)) -> f64| {
            let of = c.parameters.iter().map(|p| {
                let name = String::from_utf8_lossy(&p.0.name()).trim_end().to_string();
                (name, json!(pick(p)))
            });
            of.collect::<serde_json::Map<_, _>>()
        };
        v["other_mass"] = json!({
            "line": c.line,
            "case": c.case,
            "message": c.message(mass),
            "parameters": values(|p| p.1),
            "mass_file": values(|p| p.2),
        });
    }
    v
}

/// What `volar check` (and `volar fmt`) print on stderr for a file AVL
/// refuses: `<name>:<line>:<col>: error: <message>`, then the source lines
/// with a marker under the column (T610). The header names the file as the
/// user gave it (UTF-8); the message and lines are the file's own bytes.
pub fn error_text(
    name: &str,
    bytes: &[u8],
    latin1: bool,
    e: &volar_io::lexer::LexError,
) -> Vec<u8> {
    let mut line = format!("{name}:{}:{}: error: ", e.line, e.column).into_bytes();
    line.extend(file_text(&e.message, latin1));
    line.push(b'\n');
    let text = volar_io::text::decode(bytes).text;
    let snippet = crate::diagnostic::snippet(name, &text, e);
    let (header, lines) = snippet.split_once('\n').unwrap_or((&snippet, ""));
    line.extend_from_slice(header.as_bytes());
    line.push(b'\n');
    line.extend(file_text(lines, latin1));
    line
}

/// One `<name>:<line>: warning: <message>` line per warning of `file`, in
/// the order AVL meets them, the message in the file's own bytes.
pub fn warning_lines(name: &str, file: &AvlFile, latin1: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for w in &file.warnings {
        out.extend_from_slice(format!("{name}:{}: warning: ", w.line).as_bytes());
        out.extend(file_text(&w.message, latin1));
        out.push(b'\n');
    }
    out
}

/// [`warning_lines`] of a command that solves `file`, then (T3114) one
/// `<name>: note: ...` line per surface without vortex elements, in `volar
/// check`'s words, as its loads of 0 look like results, (T3215) per control
/// that is on such surfaces only, (T3966) per wing whose panels AVL's vortex
/// cores weaken, and (T4054) per doubt on `Sref` and `Bref`, by which every
/// coefficient is divided. `name` is the file's path.
pub fn solve_lines(name: &str, file: &AvlFile, latin1: bool) -> Vec<u8> {
    let mut out = warning_lines(name, file, latin1);
    let idle = IdleControl::of(file);
    let idle = idle.iter().map(ToString::to_string);
    let dir = Path::new(name).parent().unwrap_or(Path::new(""));
    let splits = volar_geom::split_wings::SplitWing::of(file, dir, latin1);
    let splits = splits.iter().map(ToString::to_string);
    let empty = EmptySurfaces::of(file).notes(file);
    let sizes = ReferenceDoubt::of_size(file);
    let sizes = sizes.iter().map(ToString::to_string);
    for note in empty.into_iter().chain(idle).chain(splits).chain(sizes) {
        out.extend(file_text(&format!("{name}: note: {note}\n"), latin1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use volar_io::avl::parse_avl;

    #[test]
    fn latin1_files_print_their_own_bytes() {
        // A misplaced line quoting a Latin-1 name: the file's byte 0xE9.
        let f = parse_avl("T\n0\n0 0 0\n1 1 1\n0 0 0\nAil\u{e9}ron\n").unwrap();
        let utf8 = report("é.avl", &f, false);
        let latin1 = report("é.avl", &f, true);
        let line = b": warning: line ignored: Ail";
        assert!(utf8.windows(line.len()).any(|w| w == line));
        // The file's text in its own byte; the file name stays UTF-8.
        assert!(latin1.starts_with("é.avl:6: warning: line ignored: Ail".as_bytes()));
        assert!(latin1.windows(6).any(|w| w == b"Ail\xe9ro"));
        assert!(!latin1.windows(2).any(|w| w == "é".as_bytes() && false));
        assert!(utf8.windows(5).any(|w| w == "Ailé".as_bytes()));
        // VOLAR's own text past U+00FF stays UTF-8.
        assert_eq!(file_text("a \u{2264} b", true), "a \u{2264} b".as_bytes());
        assert_eq!(file_text("\u{e9}", true), [0xe9]);
        assert_eq!(file_text("\u{e9}", false), [0xc3, 0xa9]);
    }

    #[test]
    fn report_counts_images_and_warnings() {
        let src = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1\nYDUPLICATE\n0\n\
                   SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\nBSEC\n1 2 3 4\n";
        let f = parse_avl(src).unwrap();
        assert_eq!(
            String::from_utf8(report("w.avl", &f, false)).unwrap(),
            "w.avl:15: warning: misplaced line 'BSEC': no active body for this section\n\
             w.avl:16: warning: line ignored: 1 2 3 4\n \
             Mach =    0.0000\n\n    0 Bodies\n    2 Solid surfaces\n    0 Strips\n    0 Vortices\n\n    \
             0 Control variables\n    0 Design parameters\n\
             w.avl: loaded, 2 surfaces and 0 bodies (images included), 2 warnings\n"
        );
        let f = parse_avl("T\n0\n0 0 0\n1 1 1\n0 0 0\nBODY\nB\n4 1\n").unwrap();
        let avl = format!(
            " Mach ={:>10}\n\n    1 Bodies\n    0 Solid surfaces\n    0 Strips\n    0 Vortices\n\n{}",
            "0.0000", "    0 Control variables\n    0 Design parameters\n"
        );
        assert_eq!(
            String::from_utf8(report("b.avl", &f, false)).unwrap(),
            format!("{avl}b.avl: loaded, 0 surfaces and 1 body (images included), 0 warnings\n")
        );
        assert_eq!(
            String::from_utf8(report("b.avl", &f, true)).unwrap(),
            format!(
                "b.avl: note: read as Latin-1: the file is not UTF-8\n{avl}\
                 b.avl: loaded, 0 surfaces and 1 body (images included), 0 warnings\n"
            )
        );
    }

    #[test]
    fn json_report_exact() {
        let src = "T\n0\n0 0 0\n2 1 2\n0 0 0\nSURFACE\nW\n4 1\nYDUPLICATE\n0\n\
                   SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\nBSEC\n1 2 3 4\n";
        let f = parse_avl(src).unwrap();
        assert_eq!(
            json_report(
                "w.avl",
                &Outcome::Loaded {
                    file: &f,
                    latin1: false,
                    controls: false,
                    designs: false,
                    airfoils: None,
                    limits: None,
                    mass: None,
                    run: None,
                    polars: None,
                    wakes: Box::default(),
                    bare: Box::default(),
                    turned: Box::default(),
                    sizes: Box::default(),
                }
            ),
            "{\"bodies\":0,\"file\":\"w.avl\",\"latin1\":false,\"status\":\"loaded\",\
             \"summary\":{\"bodies\":0,\"controls\":0,\"designs\":0,\"iysym\":0,\"izsym\":0,\
             \"mach\":0.0,\"strips\":0,\"surfaces\":2,\"vortices\":0,\"ysym\":0.0,\"zsym\":0.0},\
             \"surfaces\":2,\"warnings\":[{\"line\":15,\"message\":\"misplaced line 'BSEC': \
             no active body for this section\"},{\"line\":16,\"message\":\"line ignored: 1 2 3 \
             4\"}]}\n"
        );
        let e = volar_io::lexer::LexError {
            line: 3,
            column: 7,
            message: "bad \"number\"\t\u{e9}".into(),
        };
        assert_eq!(
            json_report("a b.avl", &Outcome::Refused(&e)),
            "{\"error\":{\"column\":7,\"line\":3,\"message\":\"bad \\\"number\\\"\\t\u{e9}\"},\
             \"file\":\"a b.avl\",\"status\":\"error\"}\n"
        );
        assert_eq!(
            json_report("x", &Outcome::Unreadable("can't read x".into())),
            "{\"error\":{\"column\":null,\"line\":null,\"message\":\"can't read x\"},\
             \"file\":\"x\",\"status\":\"error\"}\n"
        );
    }

    #[test]
    fn json_summary_exact() {
        let s = volar_geom::input::LoadSummary {
            mach: -0.25,
            bodies: 3,
            surfaces: 101,
            strips: 9999,
            vortices: 10000,
            controls: 30,
            designs: 20,
            iysym: -1,
            izsym: 1,
            zsym: -0.05,
        };
        assert_eq!(
            json_summary(&s).to_string(),
            "{\"bodies\":3,\"controls\":30,\"designs\":20,\"iysym\":-1,\"izsym\":1,\
             \"mach\":-0.25,\"strips\":9999,\"surfaces\":101,\"vortices\":10000,\
             \"ysym\":0.0,\"zsym\":-0.05}"
        );
        let nan = volar_geom::input::LoadSummary {
            mach: f64::NAN,
            zsym: f64::INFINITY,
            ..s
        };
        let v = json_summary(&nan);
        assert!(v["mach"].is_null() && v["zsym"].is_null());
    }

    proptest::proptest! {
        /// The JSON summary holds exactly the numbers of `LoadSummary`.
        #[test]
        fn json_summary_counts_equal_load_summary(
            counts in proptest::array::uniform5(0usize..usize::MAX),
            designs in 0usize..=20,
            iysym in -1i32..=1,
            izsym in -1i32..=1,
            mach in proptest::num::f64::NORMAL | proptest::num::f64::ZERO | proptest::num::f64::SUBNORMAL,
            zsym in proptest::num::f64::NORMAL | proptest::num::f64::ZERO,
        ) {
            let s = volar_geom::input::LoadSummary {
                mach,
                bodies: counts[0],
                surfaces: counts[1],
                strips: counts[2],
                vortices: counts[3],
                controls: counts[4] % 31,
                designs,
                iysym,
                izsym,
                zsym,
            };
            let out = json_summary(&s).to_string();
            let v: serde_json::Value = serde_json::from_str(&out).unwrap();
            let n = |k: &str| v[k].as_u64().map(|x| x as usize);
            proptest::prop_assert_eq!(v.as_object().unwrap().len(), 11);
            proptest::prop_assert_eq!(n("bodies"), Some(s.bodies));
            proptest::prop_assert_eq!(n("surfaces"), Some(s.surfaces));
            proptest::prop_assert_eq!(n("strips"), Some(s.strips));
            proptest::prop_assert_eq!(n("vortices"), Some(s.vortices));
            proptest::prop_assert_eq!(n("controls"), Some(s.controls));
            proptest::prop_assert_eq!(n("designs"), Some(s.designs));
            proptest::prop_assert_eq!(v["iysym"].as_i64(), Some(i64::from(iysym)));
            proptest::prop_assert_eq!(v["izsym"].as_i64(), Some(i64::from(izsym)));
            // Bit for bit: serde_json writes the shortest round-trip decimal.
            proptest::prop_assert_eq!(v["mach"].as_f64().map(f64::to_bits), Some(mach.to_bits()));
            proptest::prop_assert_eq!(v["zsym"].as_f64().map(f64::to_bits), Some(zsym.to_bits()));
            proptest::prop_assert_eq!(v["ysym"].as_f64(), Some(0.0));
        }

        /// Any warnings and file name survive the JSON round trip, on one line.
        #[test]
        fn json_round_trips(
            name in "\\PC{0,20}",
            ws in proptest::collection::vec((0usize..100_000, "\\PC{0,40}|[\\x00-\\x1f\"\\\\]{0,5}"), 0..6),
            latin1: bool,
        ) {
            let f = AvlFile {
                header: parse_avl("T\n0\n0 0 0\n1 1 1\n0 0 0\n").unwrap().header,
                surfaces: Vec::new(),
                bodies: Vec::new(),
                dropped_bodies: Vec::new(),
                warnings: ws.iter().map(|(l, m)| volar_io::Warning::new(*l, m.clone())).collect(),
            };
            let out = json_report(&name, &Outcome::Loaded { file: &f, latin1, controls: false, designs: false, airfoils: None, limits: None, mass: None, run: None, polars: None, wakes: Box::default(), bare: Box::default(), turned: Box::default(), sizes: Box::default() });
            proptest::prop_assert!(out.ends_with('\n'));
            proptest::prop_assert_eq!(out.matches('\n').count(), 1);
            let v: serde_json::Value = serde_json::from_str(&out).unwrap();
            proptest::prop_assert_eq!(v["file"].as_str(), Some(name.as_str()));
            proptest::prop_assert_eq!(v["latin1"].as_bool(), Some(latin1));
            let got: Vec<(usize, String)> = v["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| (w["line"].as_u64().unwrap() as usize, w["message"].as_str().unwrap().to_string()))
                .collect();
            proptest::prop_assert_eq!(got, ws);
        }
    }
}
