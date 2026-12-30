//! `volar stl <file.avl> -o out.stl`: the case's surfaces (lofted with their
//! airfoil thickness) and bodies as one STL file (task T633; options T634),
//! or as OBJ or VTK (`--format`, task T669).
//!
//! The file is loaded as `volar check` loads it. Every surface and body
//! becomes a closed solid (`volar_geom::solids::case_solids`), with its
//! `YDUPLICATE` image; a surface and its image that touch on the symmetry
//! plane are merged into one solid, so no wall is left between them. The
//! binary header lists the solids' names. Surfaces with no thickness (flat
//! default sections; unless `--flat-thickness` gives them one, task T2552)
//! and bodies that can't be meshed are skipped with a note.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use volar_cli::cli::{Format, Scale};
use volar_geom::loft::{MeshOptions, coarsest_nose, thinnest_section};
use volar_geom::overlap::{Contact, solid_contacts};
use volar_geom::solids::{CaseSolids, SolidKind, case_solids, mass_file_metres};

use crate::check::{error_text, warning_lines};

/// Points around each body ring unless `--body-points` says otherwise.
pub const BODY_POINTS: usize = 24;

/// How `volar stl` builds and writes the solids (task T634).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The file format (task T669).
    pub format: Format,
    /// ASCII STL instead of binary.
    pub ascii: bool,
    /// Resample every wing section to this many chordwise points
    /// (`volar_geom::loft::MeshOptions::chord_points`); `None` keeps each
    /// airfoil's own points.
    pub chord_points: Option<usize>,
    /// Close blunt trailing edges up to this fraction of the chord
    /// (`volar_geom::loft::MeshOptions::sharp_te`, task T668).
    pub sharp_te: Option<f64>,
    /// Give sections with no thickness a NACA 4-digit one of this fraction
    /// of the chord (`volar_geom::loft::MeshOptions::flat_thickness`, task
    /// T2552); `None` leaves their surfaces out.
    pub flat_thickness: Option<f64>,
    /// Surfaces and bodies to leave out, by name (task T2568).
    pub skip: Vec<String>,
    /// Points around each body ring.
    pub body_points: usize,
    /// Scale every coordinate (task T636).
    pub scale: Option<Scale>,
    /// Print [`info_lines`], [`airfoil_lines`] and [`overlap_lines`] after the summary (tasks
    /// T637, T2563).
    pub info: bool,
    /// With `info`: one JSON object on stdout ([`json_info`]) instead of
    /// all the lines on stderr (task T2698).
    pub json: bool,
    /// `--quiet` (T1515): no `.avl` warnings on stderr.
    pub quiet: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            format: Format::Stl,
            ascii: false,
            chord_points: None,
            sharp_te: None,
            flat_thickness: None,
            skip: Vec::new(),
            body_points: BODY_POINTS,
            scale: None,
            info: false,
            json: false,
            quiet: false,
        }
    }
}

/// The output path: `output` if given, else `<file>` with the format's
/// extension.
pub fn output_path(file: &Path, output: Option<&Path>, format: Format) -> PathBuf {
    output.map_or_else(
        || file.with_extension(format.extension()),
        Path::to_path_buf,
    )
}

/// "surface" or "body" for a skipped item.
fn kind_word(k: SolidKind) -> &'static str {
    match k {
        SolidKind::Surface { .. } | SolidKind::SurfaceImage { .. } => "surface",
        SolidKind::Body { .. } | SolidKind::BodyImage { .. } => "body",
    }
}

/// The solids `volar stl` writes for a loaded file: [`case_solids`] with
/// `options`' body points and without the surfaces and bodies it skips, the
/// wings meshed again at its chord points and
/// with its sharp trailing edges when it gives them
/// ([`CaseSolids::with_wing_options`]), then touching pairs merged.
///
/// # Errors
/// The text of [`volar_geom::solids::LayoutFailed`], or of the
/// [`volar_geom::solids::WingOptionsError`] of a surface that can't be meshed
/// at the chord points asked for.
pub fn solids(
    file: &volar_io::avl::AvlFile,
    dir: &Path,
    latin1: bool,
    options: &Options,
) -> Result<CaseSolids, String> {
    let c = case_solids(file, dir, latin1, options.body_points).map_err(|e| e.to_string())?;
    let mut c = without_named(c, file, &options.skip);
    let wing = mesh_options(options);
    if options.chord_points.is_some() || options.sharp_te.is_some() {
        c = c
            .with_wing_options(file, dir, &wing)
            .map_err(|e| e.to_string())?;
    }
    c = c
        .with_flat_thickness(file, dir, latin1, &wing)
        .map_err(|e| e.to_string())?;
    Ok(c.with_touching_pairs_merged(file))
}

/// How `options` have a wing meshed.
fn mesh_options(options: &Options) -> MeshOptions {
    MeshOptions {
        chord_points: options.chord_points,
        sharp_te: options.sharp_te,
        flat_thickness: options.flat_thickness,
        ..MeshOptions::default()
    }
}

/// Whether `--skip NAME` means the surface or body named `name`: the same
/// text in any case, without the blanks around it (task T2568).
fn skip_means(skip: &str, name: &str) -> bool {
    skip.trim().to_lowercase() == name.trim().to_lowercase()
}

/// The error for a `--skip` name that `file` does not have, with the names
/// it has; `None` when it has them all.
pub fn unknown_skip(file: &volar_io::avl::AvlFile, skip: &[String]) -> Option<String> {
    let surfaces = file.surfaces.iter().map(|s| s.name.as_str());
    let names: Vec<&str> = surfaces
        .chain(file.bodies.iter().map(|b| b.name.as_str()))
        .collect();
    let unknown = skip
        .iter()
        .find(|s| !names.iter().any(|n| skip_means(s, n)))?;
    let list: Vec<&str> = names.iter().map(|n| n.trim()).collect();
    Some(format!(
        "no surface or body is named {unknown:?}; the file has: {}",
        list.join(", ")
    ))
}

/// `c` without the surfaces and bodies `skip` names, their images and the
/// notes about them. A name several of them share leaves them all out.
fn without_named(mut c: CaseSolids, file: &volar_io::avl::AvlFile, skip: &[String]) -> CaseSolids {
    let stays = |k: SolidKind| {
        let name = match k {
            SolidKind::Surface { index } | SolidKind::SurfaceImage { index } => {
                &file.surfaces[index].name
            }
            SolidKind::Body { index } | SolidKind::BodyImage { index } => &file.bodies[index].name,
        };
        !skip.iter().any(|s| skip_means(s, name))
    };
    c.solids.retain(|s| stays(s.kind));
    c.skipped.retain(|s| stays(s.kind));
    c
}

/// The `.mass` file `--scale m` reads: `file` with the extension `.mass`.
pub fn mass_path(file: &Path) -> PathBuf {
    file.with_extension("mass")
}

/// `c` scaled as `scale` says, the factor (1 without a scale) and the note
/// `volar stl` prints for `--scale m` (empty for a plain factor or no scale).
///
/// # Errors
/// The text of the [`volar_geom::solids::ScaleError`]: a `.mass` file that
/// can't be read, or whose `Lunit` gives no known unit.
pub fn apply_scale(
    c: CaseSolids,
    file: &Path,
    scale: Option<Scale>,
) -> Result<(CaseSolids, f64, String), String> {
    let (k, note) = match scale {
        None => return Ok((c, 1.0, String::new())),
        Some(Scale::Factor(k)) => (k, String::new()),
        Some(Scale::Metres) => {
            let mass = mass_path(file);
            let k = mass_file_metres(&mass).map_err(|e| e.to_string())?;
            (
                k,
                format!(
                    "volar stl: scaling by {k} to metres (Lunit of {})\n",
                    mass.display()
                ),
            )
        }
    };
    let c = c.scaled(k).map_err(|e| e.to_string())?;
    Ok((c, k, note))
}

/// The notes `volar stl` prints before writing: one per skipped surface or
/// body, then, for STL output (`stl`), one per solid with triangles that
/// collapse in the STL's `f32` coordinates. OBJ and VTK keep every `f64`.
pub fn notes(c: &CaseSolids, stl: bool) -> String {
    let mut text = String::new();
    for s in &c.skipped {
        // T3333: some of the surface's sections have a thickness, some none.
        let gives = match s.reason.contains("no thickness, unlike ") {
            true if s.reason.starts_with("sections ") => "; --flat-thickness gives them one",
            true => "; --flat-thickness gives it one",
            false => "",
        };
        text.push_str(&format!(
            "volar stl: skipped {} {}: {}{gives}\n",
            kind_word(s.kind),
            s.name,
            s.reason
        ));
    }
    if !stl {
        return text;
    }
    let collapsed = c.f32_collapsed();
    for (i, s) in c.solids.iter().enumerate() {
        let n = collapsed.iter().filter(|(k, _)| *k == i).count();
        if n > 0 {
            text.push_str(&format!(
                "volar stl: warning: {n} triangles of {} collapse in the STL's f32 coordinates\n",
                s.name
            ));
        }
    }
    text
}

/// The lines `volar stl --info` prints after the summary (task T637): per
/// solid, by its name in the STL, its [`volar_geom::solids::SolidInfo`]:
/// triangle count, area, enclosed volume and the x, y and z ranges of its
/// corners, its triangles' shortest and longest edge (T2983), and for a wing
/// its thinnest section and the one with the coarsest nose (`wings`, one per
/// solid, from [`wings`]). Numbers print in Rust's shortest form that reads
/// back exactly.
pub fn info_lines(c: &CaseSolids, wings: &[Wing]) -> String {
    let names = c.stl_solids();
    let mut text = String::new();
    for ((s, stl), wing) in c.solids.iter().zip(&names).zip(wings) {
        let i = s.info();
        let plural = if i.triangles == 1 { "" } else { "s" };
        text.push_str(&format!(
            "volar stl: {}: {} triangle{plural}, area {}, volume {}",
            stl.name, i.triangles, i.area, i.volume
        ));
        if let Some([lo, hi]) = i.bounds {
            for (k, axis) in ["x", "y", "z"].iter().enumerate() {
                text.push_str(&format!(", {axis} {} to {}", lo[k], hi[k]));
            }
        }
        if let Some([short, long]) = i.edges {
            text.push_str(&format!(", edges {short} to {long}"));
        }
        if let Some((section, t)) = wing.thinnest {
            text.push_str(&format!(", thinnest section {section}: {t}"));
        }
        if let Some((section, edge)) = wing.nose {
            text.push_str(&format!(", coarsest nose section {section}: {edge}"));
        }
        text.push('\n');
    }
    text
}

/// What `--info` says about the sections of a solid that is a surface, each
/// with its number (from 1) and a length in the units of the file written.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Wing {
    /// The thinnest section and its largest thickness (T2976,
    /// [`thinnest_section`]).
    pub thinnest: Option<(usize, f64)>,
    /// The section with the coarsest nose and its longest edge there (T3120,
    /// [`coarsest_nose`]).
    pub nose: Option<(usize, f64)>,
}

/// [`Wing`] of each solid of `c` that is a surface (or its image, or both
/// merged); `factor` is the scale. A body has none: it ends in points.
fn wings(
    c: &CaseSolids,
    file: &volar_io::avl::AvlFile,
    dir: &Path,
    options: &Options,
    factor: f64,
) -> Vec<Wing> {
    let mesh = mesh_options(options);
    let scaled = |(k, length)| (k + 1, factor * length);
    c.solids
        .iter()
        .map(|s| match s.kind {
            SolidKind::Surface { index } | SolidKind::SurfaceImage { index } => {
                let surface = &file.surfaces[index];
                Wing {
                    thinnest: thinnest_section(surface, dir, options.flat_thickness).map(scaled),
                    nose: coarsest_nose(surface, dir, &mesh).map(scaled),
                }
            }
            SolidKind::Body { .. } | SolidKind::BodyImage { .. } => Wing::default(),
        })
        .collect()
}

/// The airfoil lines of `volar stl --info` (task T2585): every section of
/// the surfaces `skip` does not leave out, as `volar check --airfoils` words
/// it, so also those of a surface with no thickness to mesh.
pub fn airfoil_lines(file: &volar_io::avl::AvlFile, dir: &Path, skip: &[String]) -> String {
    crate::check::airfoils_text("volar stl", &written_airfoils(file, dir, skip))
}

/// The sections of the surfaces `skip` does not leave out.
fn written_airfoils<'a>(
    file: &'a volar_io::avl::AvlFile,
    dir: &Path,
    skip: &[String],
) -> Vec<crate::check::AirfoilUse<'a>> {
    let mut uses = crate::check::airfoil_uses(file, dir);
    uses.retain(|u| !skip.iter().any(|s| skip_means(s, u.surface_name)));
    uses
}

/// What the overlap notes end with (T2977). snappyHexMesh v1912 meshed the
/// crossing tail and fin of `plane.avl` so (docs/stl-export.md).
pub const OVERLAP_ADVICE: &str = "volar stl: note: OpenFOAM's snappyHexMesh joins solids that \
     overlap; for a mesher that wants one closed surface join them in CAD first\n";

/// The notes `volar stl --info` ends with (task T2563): a line per pair of
/// solids that overlap ([`overlaps`]), and after any [`OVERLAP_ADVICE`].
pub fn overlap_lines(c: &CaseSolids) -> String {
    let pairs = overlaps(c);
    let mut text: String = (pairs.iter())
        .map(|[a, b]| format!("volar stl: note: {a} and {b} overlap\n"))
        .collect();
    if !pairs.is_empty() {
        text.push_str(OVERLAP_ADVICE);
    }
    text
}

/// The pairs of solids whose insides overlap
/// ([`volar_geom::overlap::solid_contacts`]), by their names in the STL.
/// Solids that only touch are none. The corners are compared as a binary STL
/// holds them, in `f32`: two surfaces that share a section (supra's inner and
/// outer wing) differ there by `f64` rounding only, which is no overlap.
fn overlaps(c: &CaseSolids) -> Vec<[String; 2]> {
    let names = c.stl_solids();
    let mut solids = c.solids.clone();
    for x in solids
        .iter_mut()
        .flat_map(|s| &mut s.triangles)
        .flat_map(|t| &mut t.vertices)
        .flatten()
    {
        *x = f64::from(*x as f32);
    }
    solid_contacts(&solids)
        .iter()
        .filter(|p| p.contact == Contact::Overlap)
        .map(|p| [p.first, p.second].map(|k| names[k].name.clone()))
        .collect()
}

/// What `volar stl --info --json` prints (task T2698, schema
/// `docs/schema/stl.schema.json`): `about` (the `.avl` file, the file
/// written, its format, whether it replaced one and the scale) with the
/// numbers and names of [`info_lines`], [`notes`], [`airfoil_lines`],
/// [`overlap_lines`] and the file's warnings.
fn json_info(
    mut about: serde_json::Value,
    c: &CaseSolids,
    wings: &[Wing],
    file: &volar_io::avl::AvlFile,
    dir: &Path,
    options: &Options,
) -> serde_json::Value {
    use serde_json::json;
    let collapsed = if options.format == Format::Stl {
        c.f32_collapsed()
    } else {
        Vec::new()
    };
    let solid = |(k, (s, stl)): (
        usize,
        (&volar_geom::solids::NamedSolid, &volar_io::stl::Solid),
    )| {
        let i = s.info();
        let bounds = i.bounds.map(|[lo, hi]| {
            let axis = |k: usize| [lo[k], hi[k]];
            json!({ "x": axis(0), "y": axis(1), "z": axis(2) })
        });
        json!({
            "name": stl.name,
            "triangles": i.triangles,
            "collapsed": collapsed.iter().filter(|(n, _)| *n == k).count(),
            "area": i.area,
            "volume": i.volume,
            "bounds": bounds,
            "edges": i.edges,
            "thinnest": wings[k].thinnest.map(|(n, t)| json!({ "section": n, "thickness": t })),
            "nose": wings[k].nose.map(|(n, e)| json!({ "section": n, "edge": e })),
        })
    };
    let names = c.stl_solids();
    about["solids"] = c.solids.iter().zip(&names).enumerate().map(solid).collect();
    about["skipped"] = c
        .skipped
        .iter()
        .map(|s| json!({ "kind": kind_word(s.kind), "name": s.name, "reason": s.reason }))
        .collect();
    about["airfoils"] = crate::check::json_airfoils(&written_airfoils(file, dir, &options.skip));
    about["overlaps"] = json!(overlaps(c));
    about["warnings"] = crate::check::json_warnings(file);
    about
}

/// The line `volar stl` prints after writing `out_name`.
pub fn summary(out_name: &str, c: &CaseSolids, replaced: bool) -> String {
    let triangles: usize = c.solids.iter().map(|s| s.triangles.len()).sum();
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    format!(
        "volar stl: {} {out_name}: {}, {}\n",
        if replaced { "replaced" } else { "wrote" },
        plural(c.solids.len(), "solid", "solids"),
        plural(triangles, "triangle", "triangles")
    )
}

/// Runs `volar stl`: the file's warnings (as `volar check` prints them;
/// none with `options.quiet`, T1515),
/// [`notes`] and, once written, [`summary`] on stderr; the STL (binary, or
/// ASCII with `options.ascii`) in `output` (default `<file>.stl`). With
/// `options.json` a run that writes the file prints [`json_info`] on stdout
/// and nothing on stderr. Exit code 1, with no file written, when the file can't
/// be read or is refused, or when nothing in it can be meshed.
pub fn run(path: &Path, output: Option<&Path>, options: &Options) -> ExitCode {
    if options.ascii && options.format != Format::Stl {
        volar_cli::tell_line!(
            "error: --ascii is for STL output only, not --format {}\n\n\
             For more information, try '--help'.",
            options.format.extension()
        );
        return ExitCode::from(2);
    }
    let name = path.display().to_string();
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            volar_cli::tell_line!("volar stl: can't read {name}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let dir = path.parent().unwrap_or(Path::new(""));
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = match volar_geom::input::load_avl_bytes(&bytes, dir) {
        Ok(f) => f,
        Err(e) => {
            let _ = std::io::stderr()
                .lock()
                .write_all(&error_text(&name, &bytes, latin1, &e));
            return ExitCode::FAILURE;
        }
    };
    if !options.quiet && !options.json {
        let _ = std::io::stderr()
            .lock()
            .write_all(&warning_lines(&name, &file, latin1));
    }
    if let Some(e) = unknown_skip(&file, &options.skip) {
        volar_cli::tell_line!("volar stl: {name}: {e}");
        return ExitCode::FAILURE;
    }
    let c = match solids(&file, dir, latin1, options) {
        Ok(c) => c,
        Err(e) => {
            volar_cli::tell_line!("volar stl: can't mesh {name}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let (c, factor) = match apply_scale(c, path, options.scale) {
        Ok((c, factor, note)) => {
            if !options.json {
                volar_cli::tell!("{note}");
            }
            (c, factor)
        }
        Err(e) => {
            volar_cli::tell_line!("volar stl: can't scale {name}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let label = options.format.label();
    if !options.json || c.solids.is_empty() {
        volar_cli::tell!("{}", notes(&c, options.format == Format::Stl));
    }
    if c.solids.is_empty() {
        volar_cli::tell_line!("volar stl: nothing in {name} can be meshed; no {label} written");
        return ExitCode::FAILURE;
    }
    let bytes = match options.format {
        Format::Stl if options.ascii => c.ascii_stl().map(String::into_bytes),
        Format::Stl => c.binary_stl(),
        Format::Obj => c.obj().map(String::into_bytes),
        Format::Vtk => c.vtk().map(String::into_bytes),
    };
    let stl = match bytes {
        Ok(b) => b,
        Err(e) => {
            volar_cli::tell_line!("volar stl: can't write the {label} of {name}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let out = output_path(path, output, options.format);
    let out_name = out.display().to_string();
    // T2695: an existing file is replaced without asking; the summary says so.
    let replaced = std::fs::metadata(&out).is_ok_and(|m| m.is_file());
    if let Err(e) = volar_cli::output::write_file(&out, &stl, true) {
        volar_cli::tell_line!("volar stl: can't write {out_name}: {e}");
        return ExitCode::FAILURE;
    }
    let wings = if options.info {
        wings(&c, &file, dir, options, factor)
    } else {
        Vec::new()
    };
    if options.json {
        let about = serde_json::json!({
            "file": name,
            "output": out_name,
            "format": options.format.extension(),
            "replaced": replaced,
            "scale": factor,
        });
        volar_cli::say_line!("{}", json_info(about, &c, &wings, &file, dir, options));
        return ExitCode::SUCCESS;
    }
    volar_cli::tell!("{}", summary(&out_name, &c, replaced));
    if options.info {
        let airfoils = airfoil_lines(&file, dir, &options.skip);
        volar_cli::tell!("{}{airfoils}{}", info_lines(&c, &wings), overlap_lines(&c));
    }
    ExitCode::SUCCESS
}
