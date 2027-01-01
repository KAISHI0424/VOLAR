//! Geometry from a loaded `.avl` file (`volar_io::avl::AvlFile`), as AVL's
//! `INPUT` builds it when it reads the file.

use volar_io::Warning;
use volar_io::avl::{
    AvlFile, BodyShape, CHORD_VORTEX_LIMIT, ShapeKind, ShapePoints, Surface,
    parse_avl_bytes_printing,
};
use volar_io::lexer::LexError;
use volar_math::Portable;

use crate::Vec3;
use crate::airfoil::{AIRFOIL_STATIONS, BODY_STATIONS, Camber, body_thread_line, getcam};
use crate::body::{BodyLayout, BodySpec, build_bodies};
use crate::interp::akima_hangs;
use crate::span::{SpanSpacingStop, section_arc_lengths, span_nodes_uniform};
use crate::spline::SplineError;

/// Why the bodies of a file couldn't be built.
#[derive(Debug, Clone, PartialEq)]
pub enum BodyLayoutError {
    /// `shapes` doesn't have one entry per body of the file.
    ShapeCount {
        /// Bodies in the file.
        bodies: usize,
        /// Shapes given.
        shapes: usize,
    },
    /// The thread line of body `body` (index into the file's bodies, named
    /// `name`) couldn't be made from its `BFILE` points.
    Thread {
        /// Index into the file's bodies.
        body: usize,
        /// The body's name.
        name: String,
        /// What the spline said.
        error: SplineError,
    },
}

impl std::fmt::Display for BodyLayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BodyLayoutError::ShapeCount { bodies, shapes } => {
                write!(f, "{shapes} body shapes for {bodies} bodies")
            }
            BodyLayoutError::Thread { name, error, .. } => {
                write!(
                    f,
                    "body '{name}': no thread line from its BFILE ({error:?})"
                )
            }
        }
    }
}

impl std::error::Error for BodyLayoutError {}

/// The bodies of `file` laid out as AVL's `INPUT` lays them out
/// ([`build_bodies`]), with `shapes` the file's body shapes, one per body
/// (from `volar_io::avl::read_body_shapes` or `body_shapes`).
///
/// - [`BodyShape::Shape`]: the thread line from its points
///   ([`body_thread_line`]).
/// - [`BodyShape::Missing`] (no usable `BFILE`): AVL still builds the body;
///   VOLAR puts its nodes at the `TRANSLATE` point (see [`build_bodies`]).
/// - [`BodyShape::Dropped`]: AVL drops the body, so it is left out. (A file
///   read with `parse_avl_in` has its dropped bodies removed already.)
///
/// A negative `Nbody` gives no nodes, like 0. (AVL then sets the body's node
/// count negative and moves the next body's first node back over earlier
/// slots; the forces it prints are those of an empty body.)
pub fn body_layout(file: &AvlFile, shapes: &[BodyShape]) -> Result<BodyLayout, BodyLayoutError> {
    if shapes.len() != file.bodies.len() {
        return Err(BodyLayoutError::ShapeCount {
            bodies: file.bodies.len(),
            shapes: shapes.len(),
        });
    }
    let mut threads: Vec<Option<Camber>> = Vec::with_capacity(shapes.len());
    for (i, (body, shape)) in file.bodies.iter().zip(shapes).enumerate() {
        threads.push(match shape {
            BodyShape::Shape(c) => {
                let (x, y): (Vec<f64>, Vec<f64>) = c.points.iter().map(|p| (p[0], p[1])).unzip();
                Some(
                    body_thread_line(&x, &y).map_err(|error| BodyLayoutError::Thread {
                        body: i,
                        name: body.name.clone(),
                        error,
                    })?,
                )
            }
            BodyShape::Missing | BodyShape::Dropped(_) => None,
        });
    }
    let specs: Vec<BodySpec> = file
        .bodies
        .iter()
        .zip(shapes)
        .zip(&threads)
        .filter(|((_, s), _)| s.is_kept())
        .map(|((b, _), t)| BodySpec {
            name: &b.name,
            n_body: b.n_body,
            b_space: b.b_space,
            scale: b.scale,
            translate: b.translate,
            y_duplicate: b.y_duplicate,
            thread: t.as_ref(),
        })
        .collect();
    Ok(build_bodies(&specs))
}

/// A surface AVL stops on while placing its spanwise strips: its
/// `Nspanwise` is too small for its sections ([`span_nodes_uniform`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SpanwiseError {
    /// The surface's `Nchordwise Cspace Nspanwise Sspace` line.
    pub line: usize,
    /// The surface's name.
    pub surface: String,
    /// Its `Nspanwise`.
    pub n_span: i32,
    /// Where AVL stops.
    pub stop: SpanSpacingStop,
}

impl std::fmt::Display for SpanwiseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let avl = self.stop.avl_message(&self.surface).replace('\n', " ");
        write!(
            f,
            "surface '{}': Nspanwise {} is too few for its sections; AVL 3.52 prints \"{avl}\" \
             and stops",
            self.surface, self.n_span
        )
    }
}

impl std::error::Error for SpanwiseError {}

/// Check one surface as AVL's MAKESURF places its strips: with a
/// surface-level `Nspanwise` (not 0), the error AVL stops with if two
/// neighbouring sections land on the same spanwise node. (A surface without
/// one is checked by the parser: its sections' `Nspan` can't make AVL stop
/// here.) For [`volar_io::avl::parse_avl_in_checking`], which runs it when
/// AVL would, convert the error with `LexError::from`.
pub fn check_surface_spanwise(s: &Surface) -> Result<(), SpanwiseError> {
    let Some(span) = s.span.as_ref().filter(|p| p.n_span != 0) else {
        return Ok(());
    };
    let xyzles: Vec<Vec3> = s
        .sections
        .iter()
        .map(|c| Vec3::new(c.xle[0], c.xle[1], c.xle[2]))
        .collect();
    let yzlen = section_arc_lengths(&xyzles);
    span_nodes_uniform(&yzlen, span.n_span, span.s_space).map_err(|stop| SpanwiseError {
        line: s.line,
        surface: s.name.clone(),
        n_span: span.n_span,
        stop,
    })?;
    Ok(())
}

impl From<SpanwiseError> for LexError {
    fn from(e: SpanwiseError) -> Self {
        LexError {
            line: e.line,
            column: 1,
            message: e.to_string(),
        }
    }
}

/// [`check_surface_spanwise`] on every surface of `file`, in file order: the
/// first one AVL stops on.
///
/// This runs after the whole file is parsed, so an error the parser finds
/// on a later line comes first; [`volar_io::avl::parse_avl_in_checking`] with
/// [`check_surface_spanwise`] reports them in AVL's order.
pub fn check_spanwise(file: &AvlFile) -> Result<(), SpanwiseError> {
    file.surfaces.iter().try_for_each(check_surface_spanwise)
}

/// Why AVL stops on a body's `BFILE` points, in the loader's words
/// ([`check_shape`]).
fn body_refusal(shape: &BodyShape) -> Option<String> {
    let BodyShape::Shape(c) = shape else {
        return None;
    };
    let shape = ShapePoints {
        kind: ShapeKind::Body,
        line: 0,
        points: &c.points,
        x_range: None,
    };
    check_shape(&shape).err().map(|e| e.message)
}

/// [`body_layout`], or why AVL stops on a body's shape in the loader's words
/// (T1311, T2811).
pub(crate) fn body_layout_or_words(
    file: &AvlFile,
    shapes: &[BodyShape],
) -> Result<BodyLayout, String> {
    body_layout(file, shapes).map_err(|e| {
        let refused = match &e {
            BodyLayoutError::Thread { body, .. } => body_refusal(&shapes[*body]),
            BodyLayoutError::ShapeCount { .. } => None,
        };
        refused.unwrap_or_else(|| e.to_string())
    })
}

/// AVL's `LEFIND` message, printed when it can't find a shape's leading edge.
pub const LEFIND_MESSAGE: &str = "** LEFIND: Leading edge not found.  Continuing...";

/// AVL's `SINVRT` message, printed for each camber-line station it can't
/// place on the outline.
pub const SINVRT_MESSAGE: &str = "SINVRT: spline inversion failed.  Continuing...";

/// Check a shape as AVL's `INPUT` samples it when its line comes: `GETCAM`
/// (normalized for an airfoil, not for a body), then for an airfoil the
/// `AKIMA` interpolation of its camber line at the section's stations.
///
/// Returns AVL's messages as warnings on the shape's line: one for a
/// `LEFIND` failure (AVL then uses its first guess: the point before x
/// first increases, or the last point) and one giving how many times `SINVRT` failed. It is
/// an error where AVL stops (`SEGSPL`: the first or last point repeated)
/// or hangs (an airfoil whose camber line is NaN where `AKIMA` searches it;
/// see [`crate::interp::akima_hangs`]).
// Ported from AVL 3.52 ainput.f: INPUT (GETCAM and AKIMA at AFILE, AIRFOIL and BFILE)
pub fn check_shape(shape: &ShapePoints<'_>) -> Result<Vec<Warning>, LexError> {
    let (what, airfoil) = match shape.kind {
        ShapeKind::Airfoil => ("airfoil", true),
        ShapeKind::Body => ("body shape", false),
    };
    let x: Vec<f64> = shape.points.iter().map(|p| p[0]).collect();
    let y: Vec<f64> = shape.points.iter().map(|p| p[1]).collect();
    let stop = |message: String| LexError {
        line: shape.line,
        column: 1,
        message,
    };
    let c = getcam(&x, &y, stations(shape.kind), airfoil).map_err(|e| {
        stop(match e {
            SplineError::FirstPointDuplicated | SplineError::LastPointDuplicated => {
                let avl = if e == SplineError::FirstPointDuplicated {
                    "SEGSPL:  First input point duplicated"
                } else {
                    "SEGSPL:  Last  input point duplicated"
                };
                format!("{what}: {e}; AVL 3.52 prints \"{avl}\" and stops")
            }
            _ => format!("{what}: {e}"),
        })
    })?;
    if airfoil {
        // INPUT: XASEC(I) = XIN(1) + XF*(XIN(NIN)-XIN(1)), then AKIMA(XIN, ...).
        let [xfmin, xfmax] = shape.x_range_used();
        let n = c.x.len();
        let hangs = (0..n).any(|i| {
            let xf = xfmin + (xfmax - xfmin) * (i as f64) / ((n - 1) as f64);
            akima_hangs(&c.x, c.x[0] + xf * (c.x[n - 1] - c.x[0]))
        });
        if hangs {
            return Err(stop(format!(
                "{what}: its camber line is not a number where AVL interpolates it \
                 (no usable leading edge); AVL 3.52 hangs on it (AKIMA loops for ever)"
            )));
        }
    }
    let mut warnings = Vec::new();
    if !c.le_found {
        warnings.push(Warning {
            line: shape.line,
            message: format!(
                "{what}: AVL 3.52 prints \"{LEFIND_MESSAGE}\" and uses the end of the outline's first \
                 stretch of falling x as the leading edge"
            ),
        });
    }
    if c.failed_inversions > 0 {
        let n = c.failed_inversions;
        warnings.push(Warning {
            line: shape.line,
            message: format!(
                "{what}: AVL 3.52 prints \"{SINVRT_MESSAGE}\" {n} time{} while it samples the \
                 camber line",
                if n == 1 { "" } else { "s" }
            ),
        });
    }
    Ok(warnings)
}

/// The number of camber-line points AVL's `INPUT` asks `GETCAM` for.
fn stations(kind: ShapeKind) -> usize {
    match kind {
        ShapeKind::Airfoil => AIRFOIL_STATIONS,
        ShapeKind::Body => BODY_STATIONS,
    }
}

/// Load a `.avl` file's bytes as AVL's `LOAD` does, with every check that
/// needs the geometry: [`check_shape`] on each airfoil and body shape when
/// its line comes, and [`check_surface_spanwise`] when each surface is
/// built (see [`volar_io::avl::parse_avl_bytes_with`]). Files are read
/// relative to `dir`. This is what `volar check` runs.
///
/// Then the bodies are built as AVL builds them ([`body_layout`]), and each
/// body with a `BFILE` shape that comes out with zero volume or a negative
/// surface area gets [`zero_volume_warnings`]' or [`negative_area_warnings`]'
/// warning; each section interval left without strips gets
/// [`empty_interval_warnings`]' warning, each with strips without area
/// [`no_area_warnings`]', surfaces of one component at one place
/// [`same_place_warnings`]', and each body without a shape
/// [`shapeless_body_warnings`]', and each section whose thickness nodes
/// take an earlier surface's leftover outline
/// [`thickness_leftover_warnings`]'. AVL's 500-strip arrays are checked as
/// each surface is built ([`NSMAX`]).
pub fn load_avl_bytes(bytes: &[u8], dir: &std::path::Path) -> Result<AvlFile, LexError> {
    load_printing(bytes, dir).map(|(file, ..)| file)
}

/// The text AVL's INPUT prints for the file `name` (as typed) with these
/// `bytes` (T1056): ` Reading file:`, the configuration's title, each
/// surface, body, image, shape file and polar in file order with AVL's own
/// complaints, then the counts ([`LoadSummary::avl_text`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LoadText {
    /// The text, as AVL's bytes.
    pub bytes: Vec<u8>,
    /// The first warning of a file on which AVL stops at an array limit
    /// VOLAR does not have, writes or reads past its arrays (so it may print
    /// anything), or keeps a body VOLAR drops. `None` when `bytes` is the whole text.
    pub more: Option<Warning>,
}

/// What the warnings say where [`LoadText::bytes`] is not all AVL prints.
const NOT_ALL: [&str; 3] = ["AVL 3.52 stops", "past its arrays", "can't be trusted"];

/// [`load_avl_bytes`] with the text AVL prints ([`LoadText`]).
///
/// # Errors
/// As [`load_avl_bytes`].
// Ported from AVL 3.52 ainput.f: INPUT (its WRITE statements)
pub fn load_avl_text(
    bytes: &[u8],
    dir: &std::path::Path,
    name: &str,
) -> Result<(AvlFile, LoadText), LexError> {
    let (file, printed, differs) = load_printing(bytes, dir)?;
    let summary = LoadSummary::of(&file).map_err(|e| LexError {
        // Not reached: load_printing refuses such a file.
        line: 0,
        column: 1,
        message: format!("{e:?}"),
    })?;
    let mut text = b"\n Reading file: ".to_vec();
    text.extend(volar_io::text::text_bytes(name.trim_matches(' ')));
    text.extend_from_slice(b"  ...\n");
    text.extend(printed);
    text.push(b'\n');
    text.extend(summary.avl_text().into_bytes());
    let more = file
        .warnings
        .iter()
        .filter(|w| NOT_ALL.iter().any(|t| w.message.contains(t)))
        .chain(&differs)
        .min_by_key(|w| w.line)
        .cloned();
    Ok((file, LoadText { bytes: text, more }))
}

fn load_printing(
    bytes: &[u8],
    dir: &std::path::Path,
) -> Result<(AvlFile, Vec<u8>, Option<Warning>), LexError> {
    let mut strips = StripCount::default();
    let mut variables = Variables::default();
    let (mut file, printed, differs) = parse_avl_bytes_printing(
        bytes,
        dir,
        |s| {
            check_surface_spanwise(s)?;
            variables.add(s)?;
            strips.add(s)
        },
        check_shape,
    )?;
    let shapes = volar_io::avl::read_body_shapes(&file, dir);
    let layout = body_layout(&file, &shapes).map_err(|e| LexError {
        // Not reached: check_shape refuses what body_layout can't build.
        line: 0,
        column: 1,
        message: e.to_string(),
    })?;
    let mut body_warnings = zero_volume_warnings(&file, &shapes, &layout);
    body_warnings.extend(negative_area_warnings(&file, &shapes, &layout));
    body_warnings.extend(empty_interval_warnings(&file));
    body_warnings.extend(no_area_warnings(&file));
    body_warnings.extend(same_place_warnings(&file));
    body_warnings.extend(shapeless_body_warnings(&file, &shapes));
    body_warnings.extend(empty_body_warnings(&file));
    body_warnings.extend(thickness_leftover_warnings(&file, dir));
    body_warnings.extend(naca_warnings(&file));
    body_warnings.extend(symmetry_warnings(&file, &shapes, &layout));
    body_warnings.extend(iconx_warnings(&file));
    body_warnings.extend(strips.warning);
    body_warnings.extend(strips.vortex_warning);
    body_warnings.extend(strips.surface_warning);
    for w in body_warnings {
        let at = file.warnings.partition_point(|v| v.line <= w.line);
        file.warnings.insert(at, w);
    }
    Ok((file, printed, differs))
}

/// The counts AVL prints when `LOAD` has read a file (INPUT's summary):
/// Mach number, bodies and solid surfaces (`YDUPLICATE` images included),
/// strips, vortices, control variables, design parameters, and the symmetry
/// planes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadSummary {
    /// `MACH`.
    pub mach: f64,
    /// `NBODY`: the bodies AVL keeps, and their images.
    pub bodies: usize,
    /// `NSURF`: the surfaces and their images.
    pub surfaces: usize,
    /// `NSTRIP`: every surface's strips, images included.
    pub strips: usize,
    /// `NVOR`: every strip's vortices, images included.
    pub vortices: usize,
    /// `NCONTROL`.
    pub controls: usize,
    /// `NDESIGN`.
    pub designs: usize,
    /// `IYSYM` (-1, 0 or 1).
    pub iysym: i32,
    /// `IZSYM` (-1, 0 or 1).
    pub izsym: i32,
    /// `ZSYM` (`YSYM` is always 0 in AVL 3.52).
    pub zsym: f64,
}

/// What a model with surfaces but without a single vortex element is called
/// (T2777).
pub const NO_VORTICES: &str = "no surface has vortex elements (Nchordwise is 0)";

/// What `volar check` and the editor say of the surfaces that carry no load
/// for want of a vortex element, which AVL takes without a word (T2777,
/// T3085).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmptySurfaces {
    /// The surfaces with an `Nchordwise` below 1, from 0 in the file's order.
    pub surfaces: Vec<usize>,
    /// The text when no surface of the file has a vortex element.
    pub all: Option<String>,
}

impl EmptySurfaces {
    /// Those of a file that loads.
    #[must_use]
    pub fn of(file: &AvlFile) -> Self {
        let numbers = file.surfaces.iter().enumerate();
        let empty = numbers.filter(|(_, s)| s.n_chord < 1).map(|(k, _)| k);
        let sums = LoadSummary::of(file).ok();
        let none = sums.filter(|s| s.vortices == 0 && !file.surfaces.is_empty());
        // The far field is 0 without strips, 0 / 0 with empty ones.
        let all = none.map(|s| match s.strips {
            0 => "no surface has strips: the surfaces carry no load, as in AVL".into(),
            _ => format!(
                "{NO_VORTICES}: the surfaces carry no load and the far field is NaN, as in AVL"
            ),
        });
        EmptySurfaces {
            surfaces: empty.collect(),
            all,
        }
    }

    /// The text for one of the [`EmptySurfaces::surfaces`], named `name`,
    /// when others have vortex elements.
    #[must_use]
    pub fn text_of(name: &str) -> String {
        format!(
            "surface `{name}` has no vortex elements (Nchordwise is below 1): it carries no \
             load, as in AVL"
        )
    }

    /// The text for surface `k` of `file` (from 0), named as in the file:
    /// the one for all, or [`EmptySurfaces::text_of`]; none for a surface
    /// with vortex elements.
    #[must_use]
    pub fn note(&self, file: &AvlFile, k: usize) -> Option<String> {
        self.surfaces.contains(&k).then(|| {
            let one = || Self::text_of(&file.surfaces[k].name);
            self.all.clone().unwrap_or_else(one)
        })
    }

    /// The notes on `file`, one line each: the one for all, or one for each
    /// empty surface.
    #[must_use]
    pub fn notes(&self, file: &AvlFile) -> Vec<String> {
        match &self.all {
            Some(text) => vec![text.clone()],
            None => {
                let names = self.surfaces.iter().map(|&k| &file.surfaces[k].name);
                names.map(|n| Self::text_of(n)).collect()
            }
        }
    }
}

/// A control variable that moves nothing (T3215): each of its `CONTROL`
/// lines stands on a surface without vortex elements ([`EmptySurfaces`]),
/// while other surfaces have some.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdleControl {
    /// Its number, from 1 in AVL's order.
    pub number: usize,
    /// Its name.
    pub name: String,
    /// The names of the surfaces it is on, in the file's order.
    pub surfaces: Vec<String>,
}

impl IdleControl {
    /// Those of a file that loads.
    #[must_use]
    pub fn of(file: &AvlFile) -> Vec<Self> {
        let empty = EmptySurfaces::of(file);
        if empty.all.is_some() || empty.surfaces.is_empty() {
            return Vec::new();
        }
        // The first line of each control, as AVL numbers them.
        let mut known: Vec<(&volar_io::avl::Control, Vec<usize>)> = Vec::new();
        for (k, s) in file.surfaces.iter().enumerate() {
            for c in s.sections.iter().flat_map(|s| &s.controls) {
                match known.iter_mut().find(|(first, _)| first.matches(c)) {
                    Some((_, on)) if on.last() == Some(&k) => {}
                    Some((_, on)) => on.push(k),
                    None => known.push((c, vec![k])),
                }
            }
        }
        let idle = |on: &[usize]| on.iter().all(|k| empty.surfaces.contains(k));
        let numbered = known.into_iter().enumerate();
        numbered
            .filter(|(_, (_, on))| idle(on))
            .map(|(k, (c, on))| Self {
                number: k + 1,
                name: c.name.clone(),
                surfaces: on.iter().map(|&k| file.surfaces[k].name.clone()).collect(),
            })
            .collect()
    }

    /// Why a run case with the constraints `icon` (AVL's `ICON`) has no
    /// solution when it sets such a control by a force or a moment, or has
    /// no constraint for a variable ([`missing_lines`]): the text that goes
    /// after the solver's own message, from its blank on. Empty for any
    /// other run case.
    #[must_use]
    pub fn trim_reason(file: &AvlFile, icon: &[usize]) -> String {
        use volar_io::run::tables::{Constraint, IVTOT};
        let mut out = missing_lines(file, icon).map_or_else(String::new, |why| format!(" ({why})"));
        for c in Self::of(file) {
            let constraint = icon.get(IVTOT + c.number - 1);
            if let Some(held) = constraint.and_then(|&ic| Constraint::ALL.get(ic.wrapping_sub(1))) {
                let name = held.name();
                let name = String::from_utf8_lossy(&name);
                out += &format!(" ({c}, so it can't hold {})", name.trim_end());
            }
        }
        out
    }
}

impl std::fmt::Display for IdleControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<String> = self.surfaces.iter().map(|n| format!("`{n}`")).collect();
        let (s, has) = if names.len() == 1 {
            ("", "has")
        } else {
            ("s", "have")
        };
        write!(
            f,
            "control `{}` moves nothing: its surface{s} {} {has} no vortex elements",
            self.name,
            names.join(", ")
        )
    }
}

/// A control that a `.run` file can't name: AVL looks a name up as a part of
/// each of its names in turn, and finds this one's in an earlier one (T3573),
/// or it splits the line inside the name (T3574).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MisreadControl {
    /// Its number, from 1 in AVL's order.
    pub number: usize,
    /// Its name.
    pub name: String,
    /// The variable that AVL takes its lines for, when not its own.
    pub variable: Option<String>,
    /// The constraint that AVL takes its value for, when not its own.
    pub constraint: Option<String>,
    /// What in the name splits its line: `:` (a run case's header), `=` (a
    /// value) or `->`. The two names above are `None` then.
    pub splits_at: Option<&'static str>,
}

impl MisreadControl {
    /// Those of a file that loads.
    #[must_use]
    pub fn of(file: &AvlFile) -> Vec<Self> {
        let names = volar_io::run::names::RunNames::new(&file.control_name_bytes());
        let controls = file.control_names().into_iter().enumerate();
        controls
            .filter_map(|(n, name)| {
                // RUNGET looks for the three in this order, and a name has 12
                // characters there.
                let written: String = name.chars().take(12).collect();
                let splits_at = [":", "=", "->"].into_iter().find(|s| written.contains(s));
                let (variable, constraint) = match splits_at {
                    Some(_) => (None, None),
                    None => names.control_read_as(n),
                };
                let misread = splits_at.is_some() || variable.is_some() || constraint.is_some();
                misread.then(|| Self {
                    number: n + 1,
                    name: name.to_owned(),
                    variable: variable.map(|iv| variable_name(file, iv)),
                    constraint: constraint.map(|ic| constraint_name(file, ic + 1)),
                    splits_at,
                })
            })
            .collect()
    }
}

impl std::fmt::Display for MisreadControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = &self.name;
        let own: String = name.chars().take(12).collect();
        // The same name is one of AVL's own, or a long name that AVL cuts
        // into a second control (T1163).
        let avls = |other: &str| {
            use volar_io::run::tables::{Constraint, Variable};
            let is = |n: [u8; 12]| String::from_utf8_lossy(&n).trim_end() == other;
            Variable::ALL.iter().any(|v| is(v.name()))
                || Constraint::ALL.iter().any(|c| is(c.name()))
        };
        let why = |other: &str| {
            if other == name && avls(other) {
                format!("its own `{other}`, which has the same name")
            } else if other == name {
                format!("the first control `{other}`")
            } else if other.contains(name.as_str()) {
                format!("`{other}`, which has `{name}` in it")
            } else {
                format!("`{other}`, the first with `{own}` in its name")
            }
        };
        if let Some(at) = self.splits_at {
            return write!(
                f,
                "control `{name}` can't be set in a run file: AVL 3.52 splits its line at the \
                 `{at}`; another name avoids it"
            );
        }
        match (&self.variable, &self.constraint) {
            (Some(v), _) => write!(
                f,
                "control `{name}` can't be set in a run file: AVL 3.52 takes its line for that of \
                 {}; another name avoids it",
                why(v)
            ),
            (None, Some(c)) => write!(
                f,
                "control `{name}` can't be given a value in a run file: AVL 3.52 takes `{own} -> \
                 {own}` for one that holds {}; another name avoids it",
                why(c)
            ),
            (None, None) => Ok(()),
        }
    }
}

/// What `volar check` and the editor say of a file with both symmetry planes
/// on (T3129): AVL subtracts the image in both planes from the Trefftz
/// plane's sensitivities (T2779), so the slopes it lists of `CDff` and `e`
/// with controls and design variables are not those of the listed numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BothPlanes {
    /// The file has control variables (`CDffd*`, `ed*`).
    pub controls: bool,
    /// The file has design variables (`CDffg*`, `eg*`).
    pub designs: bool,
}

impl BothPlanes {
    /// `None` with at most one plane, or without controls and design
    /// variables.
    #[must_use]
    pub fn of(file: &AvlFile) -> Option<Self> {
        let h = &file.header;
        let both = BothPlanes {
            controls: !file.control_names().is_empty(),
            designs: !file.design_names().is_empty(),
        };
        (h.iysym != 0 && h.izsym != 0 && (both.controls || both.designs)).then_some(both)
    }

    /// AVL's names of the slopes, without their `*`.
    #[must_use]
    pub fn slopes(&self) -> Vec<&'static str> {
        let controls = ["CDffd", "ed"].iter().filter(|_| self.controls);
        let designs = ["CDffg", "eg"].iter().filter(|_| self.designs);
        controls.chain(designs).copied().collect()
    }
}

impl std::fmt::Display for BothPlanes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let whose = match (self.controls, self.designs) {
            (true, true) => "controls and design variables",
            (true, false) => "controls",
            _ => "design variables",
        };
        let names: Vec<String> = self.slopes().iter().map(|s| format!("{s}*")).collect();
        write!(
            f,
            "iYsym and iZsym are both on: the slopes of CDff and e with {whose} ({}) are off, \
             as in AVL; every other number holds (docs/ground-effect.md)",
            names.join(", ")
        )
    }
}

impl LoadSummary {
    /// The summary of a file that loads ([`load_avl_bytes`]).
    ///
    /// # Errors
    /// AVL's stop on a surface's spanwise spacing (not met by a file that
    /// loads).
    pub fn of(file: &AvlFile) -> Result<Self, SpanSpacingStop> {
        let images = |y: Option<f64>| 1 + usize::from(y.is_some());
        // The parser already drops the bodies AVL drops (a BFILE it can't use).
        let bodies = file.bodies.iter().map(|b| images(b.y_duplicate)).sum();
        let (mut strips, mut vortices) = (0, 0);
        for s in &file.surfaces {
            let n = crate::strips::surface_strips(s)?.len() * images(s.y_duplicate);
            strips += n;
            vortices += n * s.n_chord.clamp(0, volar_io::avl::CHORD_VORTEX_LIMIT) as usize;
        }
        Ok(LoadSummary {
            mach: file.header.mach,
            bodies,
            surfaces: file.surfaces.iter().map(|s| images(s.y_duplicate)).sum(),
            strips,
            vortices,
            controls: control_counts(file).last().copied().unwrap_or(0),
            designs: file.design_names().len().min(NGMAX),
            iysym: file.header.iysym.signum(),
            izsym: file.header.izsym.signum(),
            zsym: file.header.zsym,
        })
    }

    /// The summary as AVL prints it (its FORMATs 2018, 2019 and 2024-2027),
    /// one line per entry, blank lines included.
    // Ported from AVL 3.52 ainput.f: INPUT (lines 1222-1241: WRITE 2018, 2019, 2024-2027)
    pub fn avl_text(&self) -> String {
        use volar_io::fortran_fmt::{fortran_f, fortran_i};
        let i4 = |n: usize| fortran_i(i64::try_from(n).unwrap_or(i64::MAX), 4);
        let mut out = format!(" Mach ={}\n\n", fortran_f(self.mach, 10, 4));
        out += &format!(" {} Bodies\n", i4(self.bodies));
        out += &format!(" {} Solid surfaces\n", i4(self.surfaces));
        out += &format!(" {} Strips\n", i4(self.strips));
        out += &format!(" {} Vortices\n\n", i4(self.vortices));
        out += &format!(" {} Control variables\n", i4(self.controls));
        out += &format!(" {} Design parameters\n", i4(self.designs));
        let ysym = fortran_f(0.0, 10, 4);
        let zsym = fortran_f(self.zsym, 10, 4);
        match self.iysym {
            1 => out += &format!("\n Y Symmetry: Wall plane   at Ysym ={ysym}\n"),
            -1 => out += &format!("\n Y Symmetry: Free surface at Ysym ={ysym}\n"),
            _ => {}
        }
        match self.izsym {
            1 => out += &format!("\n Z Symmetry: Ground plane at Zsym ={zsym}\n"),
            -1 => out += &format!("\n Z Symmetry: Free surface at Zsym ={zsym}\n"),
            _ => {}
        }
        out
    }
}

/// Each `CONTROL` line's control-variable number (from 0), per surface,
/// section and line, as AVL's INPUT assigns them (`ICONTD`): a name already
/// declared gets its number, a new one the next (capped at the last of
/// [`NDMAX`] slots, as AVL's `MIN(NCONTROL, NDMAX)`). A name that fills
/// AVL's 16 bytes never matches (see [`volar_io::avl::Control::matches`]).
// Ported from AVL 3.52 ainput.f: INPUT (CONTROL name lookup: ICONTD)
pub fn control_numbers(file: &volar_io::avl::AvlFile) -> Vec<Vec<Vec<usize>>> {
    let mut names: Vec<&volar_io::avl::Control> = Vec::new();
    let mut n_controls = 0usize;
    let mut out = Vec::new();
    for s in &file.surfaces {
        let mut secs = Vec::new();
        for sec in &s.sections {
            let mut nums = Vec::new();
            for c in &sec.controls {
                let known = names.iter().take(n_controls).position(|k| k.matches(c));
                let n = known.unwrap_or_else(|| {
                    n_controls += 1;
                    let slot = n_controls.min(NDMAX);
                    if slot > names.len() {
                        names.push(c);
                    } else {
                        names[slot - 1] = c;
                    }
                    slot - 1
                });
                nums.push(n);
            }
            secs.push(nums);
        }
        out.push(secs);
    }
    out
}

/// Most `CONTROL` lines, and most `DESIGN` lines, AVL keeps for one
/// section (`ICONX` in `ainput.f`).
pub const ICONX: usize = 20;

/// One `CONTROL` or `DESIGN` line as MAKESURF reads it from INPUT's section
/// slots: the variable number (from 0) and the line's data.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclSlot<T> {
    /// The control or design variable number (`ICONTD`, `IDESTD`), from 0.
    pub number: usize,
    /// The line whose data the slot holds (`GAIND`, `XHINGED`, `VHINGED`,
    /// `REFLD`; or `GAING`).
    pub line: T,
}

/// The `CONTROL` lines of each section as MAKESURF reads them, per surface
/// and section: one entry per line of the section (`ISCON = 1..NSCON`),
/// `None` for a slot AVL never wrote (its `ICONTD` is 0, which matches no
/// variable).
///
/// INPUT keeps [`ICONX`] (20) slots per section place, shared by all
/// surfaces of the file (they start at zero; a `SECTION` resets only the
/// line count). Lines past the 20th of a section all go to slot 20, so the
/// last of them is the one kept there (`ISCON = MIN(NSCON, ICONX)`).
/// MAKESURF still loops over all `NSCON` lines, so with more than 20 it
/// reads `ICONTD(21, ISEC)` and on, which is the next section place's slot
/// 1 and on (Fortran's column order): that section's own lines, or what an
/// earlier surface left there. VOLAR copies this (T255).
// Ported from AVL 3.52 ainput.f: INPUT (CONTROL: NSCON, ISCON = MIN(NSCON, ICONX), ICONTD) and amake.f: MAKESURF (lines 300-310: DO ISCON = 1, NSCON(ISEC))
pub fn control_slots(
    file: &volar_io::avl::AvlFile,
) -> Vec<Vec<Vec<Option<DeclSlot<volar_io::avl::Control>>>>> {
    section_slots(file, &control_numbers(file), |s| &s.controls)
}

/// The `DESIGN` lines of each section as MAKESURF reads them, per surface
/// and section, with AVL's [`ICONX`] slots as for [`control_slots`]
/// (`NSDES`, `ISDES = MIN(NSDES, ICONX)`, `IDESTD`, `GAING`).
// Ported from AVL 3.52 ainput.f: INPUT (DESIGN: NSDES, ISDES = MIN(NSDES, ICONX), IDESTD) and amake.f: MAKESURF (lines 319-331: DO ISDES = 1, NSDES(ISEC))
pub fn design_slots(
    file: &volar_io::avl::AvlFile,
) -> Vec<Vec<Vec<Option<DeclSlot<volar_io::avl::Design>>>>> {
    section_slots(file, &design_numbers(file), |s| &s.designs)
}

/// A warning for each section with more than [`ICONX`] `CONTROL` lines,
/// or more than [`ICONX`] `DESIGN` lines (at the section's line). AVL 3.52
/// keeps the 21st and later lines in slot 20, each overwriting the one
/// before, and MAKESURF reads the slots past 20 from the next section
/// place ([`control_slots`]); VOLAR does the same, so such a file gives
/// AVL's numbers, but not what it says.
// Ported from AVL 3.52 ainput.f: INPUT (ISCON = MIN(NSCON, ICONX), ISDES = MIN(NSDES, ICONX))
pub fn iconx_warnings(file: &volar_io::avl::AvlFile) -> Vec<Warning> {
    let mut out = Vec::new();
    for s in &file.surfaces {
        for (isec, sec) in s.sections.iter().enumerate() {
            for (n, what) in [
                (sec.controls.len(), "CONTROL"),
                (sec.designs.len(), "DESIGN"),
            ] {
                if n > ICONX {
                    out.push(Warning {
                        line: sec.line,
                        message: format!(
                            "surface '{}', section {}: {n} {what} lines, over AVL's {ICONX} per \
                             section (ICONX); AVL 3.52 keeps only the last of lines {ICONX} to \
                             {n} (in slot {ICONX}) and reads the data of its lines past {ICONX} \
                             from the next section's slots, as VOLAR does",
                            s.name.trim_end(),
                            isec + 1
                        ),
                    });
                }
            }
        }
    }
    out
}

type SlotTable<T> = Vec<Vec<Vec<Option<DeclSlot<T>>>>>;

fn section_slots<T: Clone>(
    file: &volar_io::avl::AvlFile,
    numbers: &[Vec<Vec<usize>>],
    lines: impl Fn(&volar_io::avl::Section) -> &Vec<T>,
) -> SlotTable<T> {
    let mut memory: Vec<Option<DeclSlot<T>>> = Vec::new();
    file.surfaces
        .iter()
        .zip(numbers)
        .map(|(s, nums)| {
            for (isec, (sec, n)) in s.sections.iter().zip(nums).enumerate() {
                for (j, (line, &number)) in lines(sec).iter().zip(n).enumerate() {
                    let at = isec * ICONX + (j + 1).min(ICONX) - 1;
                    if memory.len() <= at {
                        memory.resize(at + 1, None);
                    }
                    memory[at] = Some(DeclSlot {
                        number,
                        line: line.clone(),
                    });
                }
            }
            s.sections
                .iter()
                .enumerate()
                .map(|(isec, sec)| {
                    (0..lines(sec).len())
                        .map(|i| memory.get(isec * ICONX + i).cloned().flatten())
                        .collect()
                })
                .collect()
        })
        .collect()
}

/// AVL's `NCONTROL` when MAKESURF and SDUPL build each surface: the control
/// variables declared up to and including that surface (MAKESURF runs when
/// the next `SURFACE` or `BODY` keyword, or the end of the file, closes
/// it). The two routines set the control data of those variables only;
/// later ones keep the zeros AVL's arrays start with.
// Ported from AVL 3.52 amake.f: MAKESURF (DO N = 1, NCONTROL: the count so far)
pub fn control_counts(file: &volar_io::avl::AvlFile) -> Vec<usize> {
    let mut n = 0;
    control_numbers(file)
        .iter()
        .map(|surface| {
            for k in surface.iter().flatten() {
                n = n.max(k + 1);
            }
            n
        })
        .collect()
}

/// The control variables INPUT declares, in slot order (`DNAME(1..NCONTROL)`,
/// see [`control_numbers`]): for each slot, the `CONTROL` line that filled
/// it last.
pub fn declared_controls(file: &volar_io::avl::AvlFile) -> Vec<&volar_io::avl::Control> {
    let mut slots: Vec<&volar_io::avl::Control> = Vec::new();
    let mut n_controls = 0usize;
    for c in file
        .surfaces
        .iter()
        .flat_map(|s| &s.sections)
        .flat_map(|s| &s.controls)
    {
        if slots.iter().take(n_controls).any(|k| k.matches(c)) {
            continue;
        }
        n_controls += 1;
        let slot = n_controls.min(NDMAX);
        if slot > slots.len() {
            slots.push(c);
        } else {
            slots[slot - 1] = c;
        }
    }
    slots
}

/// One control variable's line in AVL's variable/constraint table
/// ([`variable_table`]), as AVL's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRow {
    /// The variable's number `n` (`D<n>`, from 1).
    pub number: usize,
    /// `VARKEY` (CHARACTER*12): `D<n>`, one blank (two below 10), then the
    /// first 8 bytes of `DNAME`; blank-padded.
    pub key: [u8; 12],
    /// `CONNAM` (CHARACTER*12): the first 12 bytes of `DNAME`; blank-padded.
    pub constraint: [u8; 12],
    /// `DNAME` (CHARACTER*16): the name as AVL stored it, without its
    /// padding blanks (names never hold a blank).
    pub dname: Vec<u8>,
}

/// The control lines of AVL's variable/constraint table, `D1` first
/// (see [`variable_table`]).
// Ported from AVL 3.52 avl.f: PARSET (VARKEY, CONNAM for controls)
pub fn control_rows(file: &volar_io::avl::AvlFile) -> Vec<ControlRow> {
    fn c12(b: &[u8]) -> [u8; 12] {
        let mut v = [b' '; 12];
        let n = b.len().min(12);
        v[..n].copy_from_slice(&b[..n]);
        v
    }
    declared_controls(file)
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let number = i + 1;
            // DNAME: CHARACTER*16 (a name holds no blank).
            let dname = c.name_bytes[..c.name_bytes.len().min(16)].to_vec();
            let mut padded = dname.clone();
            padded.resize(16, b' ');
            let mut key = format!("D{number}").into_bytes();
            key.push(b' ');
            if number < 10 {
                key.push(b' ');
            }
            key.extend_from_slice(&padded[..8]);
            ControlRow {
                number,
                key: c12(&key),
                constraint: c12(&padded),
                dname,
            }
        })
        .collect()
}

/// AVL's variable/constraint table as `OPER` first prints it after `LOAD`
/// (the default run case: each variable constrained by its own constraint,
/// all values zero), as the bytes AVL writes: the five flight variables,
/// then one line per control variable ([`control_rows`]). Names are AVL's
/// bytes (`Control::name_bytes`), so a UTF-8 character cut at byte 8, 12
/// or 16 is cut here too, as AVL prints it.
// Ported from AVL 3.52 aoper.f: CONLST (FORMAT 1010, 1020, 1030)
pub fn variable_table(file: &volar_io::avl::AvlFile) -> Vec<u8> {
    // RUNINI: variable k (from 1) on constraint k for the five flight
    // variables, control n on constraint ICTOT + n.
    let n = control_rows(file).len();
    let icon: Vec<usize> = (1..=IVTOT).chain(ICTOT + 1..=ICTOT + n).collect();
    constraint_table(file, &icon, &vec![0.0; ICTOT + n])
        .expect("each variable on its own constraint")
}

/// The five flight variables' `VARKEY` and the ten fixed constraints'
/// `CONNAM` (avl.f PARSET).
const FIXED_KEYS: [&str; IVTOT] = [
    "A lpha",
    "B eta",
    "R oll  rate",
    "P itch rate",
    "Y aw   rate",
];
const FIXED_NAMES: [&str; ICTOT] = [
    "alpha ",
    "beta  ",
    "pb/2V ",
    "qc/2V ",
    "rb/2V ",
    "CL    ",
    "CY    ",
    "Cl roll mom",
    "Cm pitchmom",
    "Cn yaw  mom",
];
/// `IVTOT` and `ICTOT` (AINDEX.INC).
const IVTOT: usize = 5;
const ICTOT: usize = 10;

/// A constraint index that names no constraint of the file (`ICON` past the
/// controls).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoConstraint {
    /// The variable (from 1) and its `ICON`.
    pub variable: usize,
    pub icon: usize,
}

impl std::fmt::Display for NoConstraint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "variable {} of the run case is on constraint {}, which the model does not have",
            self.variable, self.icon
        )
    }
}

impl std::error::Error for NoConstraint {}

/// CONLST's table for one run case: each variable (`VARKEY`, the five
/// flight variables then the controls), the constraint it is driven by
/// (`CONNAM(ICON)`), that constraint's value `CONVAL` in G12.4, and `**`
/// where two variables share a constraint. `icon` holds `ICON(IV)` (from
/// 1) for every variable, `conval` every constraint's `CONVAL`.
///
/// AVL quirk: a variable that no line of the run file reached has `ICON` 0,
/// so AVL prints what lies before its names and values: twelve NUL bytes and
/// `0.000` (recorded in tests/data/names-in-names, T3573).
///
/// # Errors
/// [`NoConstraint`] for an `ICON` past `ICTOT + NCONTROL` (AVL would read
/// past its names).
///
/// # Panics
/// If `icon` does not hold one entry per variable or `conval` one per
/// constraint.
// Ported from AVL 3.52 aoper.f: CONLST (FORMAT 1010, 1020, 1030)
pub fn constraint_table(
    file: &volar_io::avl::AvlFile,
    icon: &[usize],
    conval: &[f64],
) -> Result<Vec<u8>, NoConstraint> {
    let rows = control_rows(file);
    assert_eq!(icon.len(), IVTOT + rows.len(), "one ICON per variable");
    assert_eq!(
        conval.len(),
        ICTOT + rows.len(),
        "one CONVAL per constraint"
    );
    let pad = |b: &[u8]| {
        let mut v = b.to_vec();
        v.resize(12, b' ');
        v
    };
    let keys: Vec<Vec<u8>> = FIXED_KEYS
        .iter()
        .map(|k| pad(k.as_bytes()))
        .chain(rows.iter().map(|r| pad(&r.key)))
        .collect();
    let names: Vec<Vec<u8>> = FIXED_NAMES
        .iter()
        .map(|k| pad(k.as_bytes()))
        .chain(rows.iter().map(|r| pad(&r.constraint)))
        .collect();
    let none = vec![0; 12];
    let mut out = Vec::new();
    out.extend_from_slice(b"  variable          constraint              \n");
    out.extend_from_slice(b"  ------------      ------------------------\n");
    for (iv, (&ic, key)) in icon.iter().zip(&keys).enumerate() {
        if ic > names.len() {
            return Err(NoConstraint {
                variable: iv + 1,
                icon: ic,
            });
        }
        let shared = icon
            .iter()
            .enumerate()
            .any(|(jv, &jc)| jv != iv && jc == ic);
        // WRITE(*,1020) VARKEY(IV), CONNAM(IC), CONVAL(IC,IR), CHSS
        // ('  ',A,'  ->  ',A,'=',G12.4,1X,A; CHSS is CHARACTER*4).
        out.extend_from_slice(b"  ");
        out.extend_from_slice(key);
        out.extend_from_slice(b"  ->  ");
        let (name, value) = match ic {
            0 => (&none, 0.0),
            _ => (&names[ic - 1], conval[ic - 1]),
        };
        out.extend_from_slice(name);
        out.push(b'=');
        out.extend_from_slice(volar_io::fortran_fmt::fortran_g(value, 12, 4).as_bytes());
        out.push(b' ');
        out.extend_from_slice(if shared { b"**  " } else { b"    " });
        out.push(b'\n');
    }
    out.extend_from_slice(b"  ------------      ------------------------\n");
    Ok(out)
}

/// The variables (from 1) whose constraint another variable also uses:
/// AVL's well-posedness check before `XX` executes a run case (`LCERRI`).
/// A run case with any such variable cannot be solved; `XX` prints
/// [`shared_constraint_message`] and skips it. `icon` holds `ICON(IV)` for
/// every variable, as for [`constraint_table`].
///
/// AVL quirk: only `XX` checks. `X` tests a flag (`LCERR`) that nothing
/// ever sets, so it runs `EXEC` on a shared constraint anyway (whose Newton
/// system is then singular).
// Ported from AVL 3.52 aoper.f: OPER (XX: LCERRI check)
pub fn shared_constraints(icon: &[usize]) -> Vec<usize> {
    icon.iter()
        .enumerate()
        .filter(|&(iv, &ic)| {
            icon.iter()
                .enumerate()
                .any(|(jv, &jc)| jv != iv && jc == ic)
        })
        .map(|(iv, _)| iv + 1)
        .collect()
}

/// What the run file calls variable `iv` (from 0) of `file`: `pb/2V`, or a
/// control's name in the `.avl` file.
fn variable_name(file: &AvlFile, iv: usize) -> String {
    use volar_io::run::tables::{IVTOT, Variable};
    match Variable::ALL.get(iv) {
        Some(v) => String::from_utf8_lossy(&v.name()).trim_end().to_owned(),
        None => match file.control_names().get(iv - IVTOT) {
            Some(name) => (*name).to_owned(),
            None => format!("control {}", iv + 1 - IVTOT),
        },
    }
}

/// What the run file calls constraint `ic` (from 1) of `file`: `Cl roll mom`,
/// or a control's name in the `.avl` file.
fn constraint_name(file: &AvlFile, ic: usize) -> String {
    use volar_io::run::tables::{Constraint, ICTOT, IVTOT};
    match Constraint::ALL.get(ic - 1) {
        Some(c) => String::from_utf8_lossy(&c.name()).trim_end().to_owned(),
        None => variable_name(file, IVTOT + ic - ICTOT - 1),
    }
}

/// The lines that a run case needs for its variables without a constraint
/// (`icon` 0, as [`constraint_table`] has it), as a message says them:
/// ``add `pb/2V -> pb/2V = 0` to the run case``; `None` when each has one
/// (T3564). A control that no line can name ([`MisreadControl`], T3573) needs
/// another name.
#[must_use]
pub fn missing_lines(file: &AvlFile, icon: &[usize]) -> Option<String> {
    use volar_io::run::tables::IVTOT;
    if !icon.contains(&0) {
        return None;
    }
    let misread = MisreadControl::of(file);
    let (mut lines, mut renamed) = (Vec::new(), Vec::new());
    for iv in (0..icon.len()).filter(|&iv| icon[iv] == 0) {
        let name = variable_name(file, iv);
        let own = misread.iter().find(|c| c.number + IVTOT == iv + 1);
        if let Some(at) = own.and_then(|c| c.splits_at) {
            renamed.push(format!(
                "give control `{name}` another name, as AVL splits its line at the `{at}`"
            ));
            continue;
        }
        match own.map(|c| (&c.variable, &c.constraint)) {
            Some((Some(other), _)) => renamed.push(format!(
                "give control `{name}` another name, as AVL takes its line for that of `{other}`"
            )),
            Some((None, Some(other))) => renamed.push(format!(
                "give control `{name}` another name, as AVL takes a value for it for `{other}`"
            )),
            _ => lines.push(format!("`{name} -> {name} = 0`")),
        }
    }
    let lines = (!lines.is_empty()).then(|| format!("add {} to the run case", lines.join(", ")));
    Some(
        lines
            .into_iter()
            .chain(renamed)
            .collect::<Vec<_>>()
            .join("; "),
    )
}

/// Why MODE skips a run case with the constraints `icon` as ill-posed
/// (`RUNCHK`): its [`missing_lines`], or the first two variables that hold
/// the same thing; `None` for one that it runs (T3564).
#[must_use]
pub fn ill_posed_reason(file: &AvlFile, icon: &[usize]) -> Option<String> {
    let shared = shared_constraints(icon);
    let first = shared.first()? - 1;
    missing_lines(file, icon).or_else(|| {
        let ic = icon[first];
        let other = first + 1 + icon[first + 1..].iter().position(|&j| j == ic)?;
        let held = constraint_name(file, ic);
        let name = |iv| variable_name(file, iv);
        Some(format!(
            "`{}` and `{}` both hold `{held}`",
            name(first),
            name(other)
        ))
    })
}

/// The first two variables that hold the same thing in a run case with the
/// constraints `icon` that lacks none, as [`ill_posed_reason`] says them
/// (T3570). AVL's `XX` refuses such a case; its `X`
/// divides by a pivot that is zero but for round-off, which leaves NaN or a
/// state that means nothing.
#[must_use]
pub fn held_twice(file: &AvlFile, icon: &[usize]) -> Option<String> {
    if icon.contains(&0) {
        return None;
    }
    ill_posed_reason(file, icon)
}

/// A run case of a `.run` file that no command can trim (T3566).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IllPosedCase {
    /// The line of the case's (first) header, from 1; for a case without one
    /// (the file jumps from case 1 to case 3), of the first header past it.
    pub line: usize,
    /// The run case, from 1.
    pub case: usize,
    /// [`missing_lines`]' or [`ill_posed_reason`]'s; or, where AVL ignores a constraint line of the
    /// case for a name that it does not know, what those lines leave without
    /// a constraint.
    pub reason: String,
    /// The variables (from 0) that lack a line, where that is the reason:
    /// none where AVL ignores one, or two hold the same thing (T3572).
    pub missing: Vec<usize>,
}

impl IllPosedCase {
    /// The warning, without its line number: ``run case 1 can't be trimmed:
    /// add `pb/2V -> pb/2V = 0` to the run case``.
    #[must_use]
    pub fn message(&self) -> String {
        format!("run case {} can't be trimmed: {}", self.case, self.reason)
    }

    /// Those of the `.run` file `bytes`, in the order of their headers;
    /// `report` and `tables` are what
    /// [`read_run_bytes`](volar_io::run::read::read_run_bytes) gives for it
    /// with the controls of `file`. None when AVL stops on the file or takes
    /// its default case instead.
    #[must_use]
    pub fn all(
        file: &AvlFile,
        bytes: &[u8],
        report: &volar_io::run::read::RunGetReport,
        tables: &volar_io::run::read::RunTables,
    ) -> Vec<Self> {
        if report.error.is_some() {
            return Vec::new();
        }
        let headers = volar_io::run::read::case_headers(bytes, report.latin1);
        // The constraint lines that AVL ignores for a name it does not know.
        let ignored: Vec<usize> = report
            .warnings
            .iter()
            .filter(|w| {
                matches!(&w.kind, volar_io::run::read::RunWarningKind::Unrecognized(m)
                    if !m.starts_with("Ignoring unrecognized parameter"))
            })
            .map(|w| w.line)
            .collect();
        let mut out: Vec<Self> = Vec::new();
        for &(case, line) in &headers {
            if out.iter().any(|c| c.case == case) {
                continue;
            }
            let icon = &tables.icon[case - 1];
            let why = missing_lines(file, icon).or_else(|| ill_posed_reason(file, icon));
            let Some(mut reason) = why else {
                continue;
            };
            let lines: Vec<String> = ignored
                .iter()
                .filter(|&&n| headers.iter().rfind(|(_, h)| *h < n).map(|(c, _)| *c) == Some(case))
                .map(ToString::to_string)
                .collect();
            let mut missing: Vec<usize> = (0..icon.len()).filter(|&iv| icon[iv] == 0).collect();
            if !lines.is_empty() && !missing.is_empty() {
                let bare: Vec<String> = std::mem::take(&mut missing)
                    .into_iter()
                    .map(|iv| format!("`{}`", variable_name(file, iv)))
                    .collect();
                let several = |n: usize| if n == 1 { "" } else { "s" };
                reason = format!(
                    "without the ignored line{} {}, {} {} no constraint",
                    several(lines.len()),
                    volar_io::run::read::listed(lines.iter().cloned()),
                    volar_io::run::read::listed(bare.iter().cloned()),
                    if bare.len() == 1 { "has" } else { "have" },
                );
            }
            out.push(Self {
                line,
                case,
                reason,
                missing,
            });
        }
        // AVL's NRUN is the largest number read: those it jumps over are all zeros.
        for case in 1..tables.nrun {
            let next = headers.iter().find(|(c, _)| *c > case);
            if let Some(&(_, line)) = next.filter(|_| headers.iter().all(|(c, _)| *c != case)) {
                let reason = "the file has no header for it".to_string();
                out.push(Self {
                    line,
                    case,
                    reason,
                    missing: Vec::new(),
                });
            }
        }
        out.sort_by_key(|c| (c.line, c.case));
        out
    }
}

/// What `XX` prints for run case `ir` (from 1) when
/// [`shared_constraints`] is not empty: three list-directed lines (each
/// starting with a blank; the run-case number is 12 wide, then a blank
/// separator before `' ...'`).
// Ported from AVL 3.52 aoper.f: OPER (XX: LCERRI messages)
pub fn shared_constraint_message(ir: usize) -> String {
    format!(
        " ** Run case{ir:>12}  ...\n \
         ** Flow solution is not possible.\n \
         ** Cannot impose a constraint more than once.\n"
    )
}

/// Each `DESIGN` line's design-variable number (from 0), per surface,
/// section and line, as AVL's INPUT assigns them (`IDESTD`): a name whose
/// n bytes match a declared name's first n bytes gets that variable's
/// number (see [`volar_io::avl::Design::find_in`]), a new
/// one the next (capped at the last of [`NGMAX`] slots, as AVL's
/// `MIN(NDESIGN, NGMAX)`; MAKESURF refuses such files).
// Ported from AVL 3.52 ainput.f: INPUT (DESIGN name lookup: IDESTD)
pub fn design_numbers(file: &volar_io::avl::AvlFile) -> Vec<Vec<Vec<usize>>> {
    let mut names: Vec<&volar_io::avl::Design> = Vec::new();
    let mut n_designs = 0usize;
    let mut out = Vec::new();
    for s in &file.surfaces {
        let mut secs = Vec::new();
        for sec in &s.sections {
            let mut nums = Vec::new();
            for d in &sec.designs {
                let known = d.find_in(&names[..n_designs.min(names.len())]);
                let k = known.unwrap_or_else(|| {
                    n_designs += 1;
                    let slot = n_designs.min(NGMAX);
                    if slot > names.len() {
                        names.push(d);
                    } else {
                        names[slot - 1] = d;
                    }
                    slot - 1
                });
                nums.push(k);
            }
            secs.push(nums);
        }
        out.push(secs);
    }
    out
}

/// AVL's `NDESIGN` when MAKESURF builds each surface: the design variables
/// declared up to and including that surface. MAKESURF sets the
/// sensitivities (`AINC_G`) of those variables only; later ones keep the
/// zeros AVL's arrays start with.
// Ported from AVL 3.52 amake.f: MAKESURF (DO N = 1, NDESIGN: the count so far)
pub fn design_counts(file: &volar_io::avl::AvlFile) -> Vec<usize> {
    let mut n = 0;
    design_numbers(file)
        .iter()
        .map(|surface| {
            for k in surface.iter().flatten() {
                n = n.max(k + 1);
            }
            n
        })
        .collect()
}

/// Most control variables AVL's arrays hold (`NDMAX` in `ADIMEN.INC`).
pub const NDMAX: usize = 30;

/// Most design variables AVL's arrays hold (`NGMAX` in `ADIMEN.INC`).
pub const NGMAX: usize = 20;

/// AVL's `MAKESURF` message when the file has declared `n` control
/// variables, more than [`NDMAX`], as AVL prints it.
pub fn too_many_controls_message(n: usize) -> String {
    format!("*** Too many control variables.  Increase NDMAX to{n:>12}")
}

/// AVL's `MAKESURF` message when the file has declared `n` design
/// variables, more than [`NGMAX`], as AVL prints it.
pub fn too_many_designs_message(n: usize) -> String {
    format!("*** Too many design variables.  Increase NGMAX to{n:>12}")
}

/// AVL's control and design variable counts (`NCONTROL`, `NDESIGN`) as
/// INPUT declares them in file order, and MAKESURF's stop when either is
/// over its limit as it builds a surface (control variables first).
///
/// INPUT keeps the names in slots capped at the limit (`ICONTROL =
/// MIN(NCONTROL, NDMAX)`): once over it, each new name overwrites the last
/// slot, so the name that slot held before is no longer found and counts
/// again. A slot past the limit is never matched here.
#[derive(Debug, Default)]
struct Variables {
    controls: Vec<volar_io::avl::Control>,
    n_controls: usize,
    designs: Vec<volar_io::avl::Design>,
    n_designs: usize,
}

impl Variables {
    // Ported from AVL 3.52 amake.f: MAKESURF (IF(NCONTROL.GT.NDMAX) ... STOP, IF(NDESIGN.GT.NGMAX) ... STOP)
    fn add(&mut self, s: &Surface) -> Result<(), LexError> {
        for c in s.sections.iter().flat_map(|c| &c.controls) {
            // A name filling DNAME's 16 bytes never matches (see
            // `Control::matches`).
            Self::declare(&mut self.controls, &mut self.n_controls, NDMAX, c, |k| {
                k.matches(c)
            });
        }
        for d in s.sections.iter().flat_map(|c| &c.designs) {
            // A new name matches a known one's first bytes (see
            // `Design::find_in`).
            let known: Vec<&volar_io::avl::Design> =
                self.designs.iter().take(self.n_designs).collect();
            if d.find_in(&known).is_none() {
                self.n_designs += 1;
                let slot = self.n_designs.min(NGMAX);
                if slot > self.designs.len() {
                    self.designs.push(d.clone());
                } else {
                    self.designs[slot - 1] = d.clone();
                }
            }
        }
        let over = if self.n_controls > NDMAX {
            Some(("control", NDMAX, too_many_controls_message(self.n_controls)))
        } else if self.n_designs > NGMAX {
            Some(("design", NGMAX, too_many_designs_message(self.n_designs)))
        } else {
            None
        };
        match over {
            Some((what, limit, message)) => Err(LexError {
                line: s.line,
                column: 1,
                message: format!(
                    "surface '{}': the file has declared {} {what} variables by here, over \
                     AVL's limit of {limit}; AVL 3.52 prints \"{message}\" and stops",
                    s.name,
                    if what == "control" {
                        self.n_controls
                    } else {
                        self.n_designs
                    },
                ),
            }),
            None => Ok(()),
        }
    }

    // Ported from AVL 3.52 ainput.f: INPUT (CONTROL and DESIGN name lookup, slot MIN(N, NDMAX/NGMAX))
    fn declare(
        slots: &mut Vec<volar_io::avl::Control>,
        n: &mut usize,
        limit: usize,
        name: &volar_io::avl::Control,
        same: impl Fn(&volar_io::avl::Control) -> bool,
    ) {
        // DO N = 1, NCONTROL: slots past the limit are outside the array.
        if slots.iter().take(*n).any(same) {
            return;
        }
        *n += 1;
        let slot = (*n).min(limit);
        if slot > slots.len() {
            slots.push(name.clone());
        } else {
            slots[slot - 1] = name.clone();
        }
    }
}

/// AVL's control and design variable limits checked over a parsed file's
/// surfaces in file order, as MAKESURF checks them before it builds each
/// surface (T2045): the first surface past [`NDMAX`] controls or [`NGMAX`]
/// designs gives [`load_avl_bytes`]' error for it.
///
/// # Errors
/// The loader's error, at the surface where AVL stops.
pub fn check_variable_limits(file: &AvlFile) -> Result<(), LexError> {
    let mut variables = Variables::default();
    for s in &file.surfaces {
        variables.add(s)?;
    }
    Ok(())
}

/// All of AVL's array limits that stop [`load_avl_bytes`], checked over a
/// parsed file's surfaces in file order as the loader checks them (T1306):
/// MAKESURF's coinciding sections ([`check_surface_spanwise`], T1310), the
/// control and design variables ([`check_variable_limits`]), then the
/// strips ([`NSMAX`]), vortices ([`NVMAX`]) and surfaces ([`NFMAX`]) a
/// `YDUPLICATE` image would go past, and a surface `NFMAX + 1` that is not
/// the file's last. The first surface where AVL stops gives the loader's
/// error for it; the limits AVL only warns about give nothing here.
///
/// # Errors
/// The loader's error, at the surface where AVL stops.
pub fn check_array_limits(file: &AvlFile) -> Result<(), LexError> {
    let mut variables = Variables::default();
    let mut strips = StripCount::default();
    for s in &file.surfaces {
        check_surface_spanwise(s)?;
        variables.add(s)?;
        strips.add(s)?;
    }
    Ok(())
}

/// Most strips AVL's arrays hold (`NSMAX` in `ADIMEN.INC`).
pub const NSMAX: usize = 500;

/// Most horseshoe vortices AVL's arrays hold (`NVMAX` in `ADIMEN.INC`).
pub const NVMAX: usize = 5000;

/// Most surfaces AVL's arrays hold, images included (`NFMAX` in
/// `ADIMEN.INC`).
pub const NFMAX: usize = 100;

/// How much of one of AVL 3.52's array limits a file uses (`volar check
/// --limits`, T257).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitUse {
    /// What is counted, as `volar check --limits` prints it.
    pub what: &'static str,
    /// The limit's name in AVL's `ADIMEN.INC`.
    pub avl_name: &'static str,
    /// The file's count, as AVL counts it.
    pub used: usize,
    /// The limit.
    pub limit: usize,
}

/// The file's counts against AVL 3.52's array limits, in this order:
/// surfaces (`NSURF`, images included) of [`NFMAX`], strips (`NSTRIP`) of
/// [`NSMAX`], vortices (`NVOR`) of [`NVMAX`], bodies (`NBODY`, images
/// included) of `NBMAX`, body source-line nodes (`NLNODE`, each image's
/// stray node included) of `NLMAX`, control variables (`NCONTROL`) of
/// [`NDMAX`] and design variables (`NDESIGN`) of [`NGMAX`]. `dir` is the
/// file's folder (for its body shape files). A file that loads can be over
/// a limit where AVL 3.52 does not check it (the last surface's strips and
/// vortices, a 101st surface, a 21st body, an image's stray node): AVL then
/// writes past its arrays, and `volar check` warns. `None` for a surface AVL
/// stops on (not met by a file that loads).
pub fn limit_uses(file: &AvlFile, dir: &std::path::Path) -> Option<Vec<LimitUse>> {
    let summary = LoadSummary::of(file).ok()?;
    let shapes = volar_io::avl::read_body_shapes(file, dir);
    let nodes = body_layout(file, &shapes).ok()?.nodes.len();
    let row = |what, avl_name, used, limit| LimitUse {
        what,
        avl_name,
        used,
        limit,
    };
    Some(vec![
        row("surfaces", "NFMAX", summary.surfaces, NFMAX),
        row("strips", "NSMAX", summary.strips, NSMAX),
        row("vortices", "NVMAX", summary.vortices, NVMAX),
        row("bodies", "NBMAX", summary.bodies, volar_io::avl::BODY_LIMIT),
        row(
            "body nodes",
            "NLMAX",
            nodes,
            volar_io::avl::BODY_NODES_TOTAL_LIMIT.unsigned_abs() as usize,
        ),
        row("control variables", "NDMAX", summary.controls, NDMAX),
        row("design variables", "NGMAX", summary.designs, NGMAX),
    ])
}

/// The lines `volar check --limits` prints for `uses` ([`limit_uses`]),
/// after the line `<name>: AVL 3.52 array limits (used of limit):`, one
/// per limit: `  <what>` in 18 columns, the count in 6, ` of `, the limit
/// in 5, then the limit's AVL name in brackets, and `  OVER` for a count
/// over its limit.
pub fn limits_text(name: &str, uses: &[LimitUse]) -> String {
    let mut out = format!("{name}: AVL 3.52 array limits (used of limit):\n");
    for u in uses {
        out += &format!(
            "  {:<18}{:>6} of {:>5}  ({}){}\n",
            u.what,
            u.used,
            u.limit,
            u.avl_name,
            if u.used > u.limit { "  OVER" } else { "" }
        );
    }
    out
}

/// AVL's `SDUPL` message when a `YDUPLICATE` image would be surface
/// [`NFMAX`] + 1, as AVL prints it.
pub fn sdupl_surface_overflow_message() -> String {
    format!("SDUPL: Surface array overflow. Increase NFMAX currently {NFMAX:>12}")
}

/// AVL's `SDUPL` message when a `YDUPLICATE` image needs more than
/// [`NSMAX`] strips, as AVL prints it.
pub fn sdupl_strip_overflow_message() -> String {
    format!("SDUPL: Strip array overflow. Increase NSMAX currently {NSMAX:>12}")
}

/// AVL's `SDUPL` message when a `YDUPLICATE` image needs more than
/// [`NVMAX`] vortices, as AVL prints it.
pub fn sdupl_vortex_overflow_message() -> String {
    format!("SDUPL: Vortex array overflow. Increase NVMAX currently {NVMAX:>12}")
}

/// AVL's strip and vortex counts as it builds the surfaces in file order
/// (`NSTRIP`, `NVOR`), with their two outcomes past [`NSMAX`] or [`NVMAX`]:
/// `SDUPL` stops when a `YDUPLICATE` image would go past either, while
/// `MAKESURF` builds the strips and vortices of a surface from the file past
/// them without a check (writing outside its arrays). The first such surface
/// gets a warning on its `Nchordwise` line, once for strips and once for
/// vortices.
///
/// It counts AVL's surfaces too (`NSURF`). INPUT keeps a surface from the
/// file even past [`NFMAX`] (it caps its index at `NSMAX` instead), but
/// building surface 101 breaks AVL's reading: the keyword after it gives
/// "Read error" on that line, so only a file whose surface 101 is its last
/// loads (with a warning here).
#[derive(Debug, Default)]
struct StripCount {
    surfaces: usize,
    n: usize,
    vortices: usize,
    warning: Option<Warning>,
    vortex_warning: Option<Warning>,
    surface_warning: Option<Warning>,
}

impl StripCount {
    // Ported from AVL 3.52 amake.f: SDUPL (IF(NSTRIP.GT.NSMAX) ... STOP,
    // IF(NVOR.GT.NVMAX) ... STOP)
    fn add(&mut self, s: &Surface) -> Result<(), LexError> {
        // A surface AVL stops on has been refused by the spanwise check.
        let n = crate::strips::surface_strips(s).map_or(0, |v| v.len());
        // MAKESURF: NVC = NVC1, cut to KCMAX; a strip gets NVC vortices.
        let nvc = s.n_chord.clamp(0, CHORD_VORTEX_LIMIT) as usize;
        self.surfaces += 1;
        self.n += n;
        self.vortices += n * nvc;
        if self.n > NSMAX && self.warning.is_none() {
            self.warning = Some(Warning {
                line: s.line,
                message: format!(
                    "surface '{}' brings the strips to {}, over AVL's {NSMAX}-strip arrays: \
                     AVL 3.52 builds them past its arrays without a check, so its results \
                     for this file can't be trusted",
                    s.name, self.n
                ),
            });
        }
        if self.vortices > NVMAX && self.vortex_warning.is_none() {
            self.vortex_warning = Some(Warning {
                line: s.line,
                message: format!(
                    "surface '{}' brings the vortices to {}, over AVL's {NVMAX}-vortex arrays: \
                     AVL 3.52 builds them past its arrays without a check, so its results \
                     for this file can't be trusted",
                    s.name, self.vortices
                ),
            });
        }
        if s.y_duplicate.is_some() && self.surfaces >= NFMAX {
            return Err(LexError {
                line: s.line,
                column: 1,
                message: format!(
                    "surface '{}': its YDUPLICATE image would be surface {}, over AVL's limit of \
                     {NFMAX} surfaces; AVL 3.52 prints \"{}\" and stops",
                    s.name,
                    self.surfaces + 1,
                    sdupl_surface_overflow_message()
                ),
            });
        }
        if s.y_duplicate.is_some() && n > 0 {
            // SDUPL adds the image strips one at a time, checking NSTRIP
            // first and then NVOR after each of the strip's vortices: the
            // image strip (from 1) at which each check would stop AVL.
            let strip_stop = NSMAX.saturating_sub(self.n) + 1;
            let vortex_stop = NVMAX
                .saturating_sub(self.vortices)
                .checked_div(nvc)
                .map_or(usize::MAX, |k| k + 1);
            let (what, total, message) = if strip_stop <= n && strip_stop <= vortex_stop {
                ("strips", self.n + n, sdupl_strip_overflow_message())
            } else if vortex_stop <= n {
                (
                    "vortices",
                    self.vortices + n * nvc,
                    sdupl_vortex_overflow_message(),
                )
            } else {
                self.n += n;
                self.vortices += n * nvc;
                self.surfaces += 1;
                return Ok(());
            };
            let limit = if what == "strips" { NSMAX } else { NVMAX };
            return Err(LexError {
                line: s.line,
                column: 1,
                message: format!(
                    "surface '{}': its YDUPLICATE image would bring the {what} to {total}, over \
                     AVL's limit of {limit}; AVL 3.52 prints \"{message}\" and stops",
                    s.name,
                ),
            });
        }
        if s.y_duplicate.is_some() {
            // An image without strips still takes a surface.
            self.surfaces += 1;
        }
        self.surface_limit(s)
    }

    /// AVL's outcome for a surface from the file that is its surface
    /// `NFMAX + 1`: a read error at the keyword that ends it, or a warning
    /// when the file ends with it.
    // Ported from AVL 3.52 ainput.f: INPUT (ISURF = MIN(NSURF, NSMAX)), as AVL behaves
    fn surface_limit(&mut self, s: &Surface) -> Result<(), LexError> {
        if self.surfaces - usize::from(s.y_duplicate.is_some()) != NFMAX + 1 {
            return Ok(());
        }
        match s.closed_at {
            Some(line) => Err(LexError {
                line,
                column: 1,
                message: format!(
                    "surface '{}' is surface {}, past AVL's {NFMAX}-surface arrays: AVL 3.52 \
                     builds it outside them and then fails on this line (\"** Read error on \
                     line{line:>5} ...\")",
                    s.name,
                    NFMAX + 1
                ),
            }),
            None => {
                self.surface_warning = Some(Warning {
                    line: s.line,
                    message: format!(
                        "surface '{}' is surface {}, past AVL's {NFMAX}-surface arrays: AVL \
                         3.52 builds it outside them without a check, so its results for this \
                         file can't be trusted",
                        s.name,
                        NFMAX + 1
                    ),
                });
                Ok(())
            }
        }
    }
}

/// A warning for each body of `file` with `Nbody` 1 or less, on its `BODY`
/// line. AVL 3.52's MAKEBODY builds it with one node or none (length, area
/// and volume 0), so it gives no forces, with or without a `BFILE`; for
/// `Nbody` 0 or less it also writes 1.0 into `XPT(Nbody)`, outside its
/// spacing array. Such a body's zero-volume and no-`BFILE` warnings are
/// left out: their reasons (no thickness, zero-length segments) don't apply.
// Ported from AVL 3.52 amake.f: MAKEBODY (NVB = NVB1 <= 1: no segment; DO IVB = 1, NVB runs at most once)
pub fn empty_body_warnings(file: &AvlFile) -> Vec<Warning> {
    file.bodies
        .iter()
        .filter(|b| b.n_body <= 1)
        .map(|b| Warning {
            line: b.line,
            message: if b.n_body == 1 {
                format!(
                    "body '{}' has Nbody 1: AVL 3.52 builds it with one node (length, area and \
                     volume 0), so it gives no forces",
                    b.name
                )
            } else {
                format!(
                    "body '{}' has Nbody {}: AVL 3.52 builds it with no nodes (length, area and \
                     volume 0), so it gives no forces (MAKEBODY also writes outside its spacing \
                     array there)",
                    b.name, b.n_body
                )
            },
        })
        .collect()
}

/// A warning for each body of `file` that AVL keeps without a shape: it has
/// no usable `BFILE` line (none, or only one with bad quotes). AVL 3.52
/// builds it with all its nodes at one point, so every segment has zero
/// length and no core. When the file has strips, those segments give NaN
/// velocities at every control point and AVL's whole solution comes out NaN
/// (`CLtot = NaN`); without strips the body just gives no forces (checked on
/// the `bfile`, `klmax` and `no-bfile` scenarios). The warning is on the
/// body's `Nbody Bspace` line.
pub fn shapeless_body_warnings(file: &AvlFile, shapes: &[BodyShape]) -> Vec<Warning> {
    let strips: usize = file
        .surfaces
        .iter()
        .map(|s| crate::strips::surface_strips(s).map_or(0, |v| v.len()))
        .sum();
    file.bodies
        .iter()
        .zip(shapes)
        .filter(|(b, shape)| matches!(shape, BodyShape::Missing) && b.n_body > 1)
        .map(|(b, _)| Warning {
            line: b.line,
            message: if strips > 0 {
                format!(
                    "body '{}' has no usable BFILE: AVL 3.52 builds it with all its nodes at one point, \
                     and its zero-length segments make AVL's whole solution NaN",
                    b.name
                )
            } else {
                format!(
                    "body '{}' has no usable BFILE: AVL 3.52 builds it with all its nodes at one point, \
                     so it gives no forces",
                    b.name
                )
            },
        })
        .collect()
}

/// A warning for each section interval of `file` that AVL builds no strips
/// for although its two sections are apart: with no surface `Nspanwise`
/// (none, or 0), an interval takes its first section's `Nspan`, 0 when the
/// section gives none, and AVL 3.52 builds no strips for 0. The surface
/// then has a gap of that interval's width (in the y-z plane, after
/// `SCALE` and `TRANSLATE`): no lift there, and trailing legs at both of
/// its sides (checked against AVL's `FS` strips on the `nspan-zero`
/// scenarios). The warning is on the interval's first `SECTION` line.
pub fn empty_interval_warnings(file: &AvlFile) -> Vec<Warning> {
    let mut out = Vec::new();
    for s in &file.surfaces {
        // A surface AVL stops on has been refused before this.
        let Ok(nodes) = crate::strips::surface_span_nodes(s) else {
            continue;
        };
        for (k, iv) in crate::placement::surface_intervals(s).iter().enumerate() {
            if nodes.section_edge[k + 1] == nodes.section_edge[k] && iv.width > 0.0 {
                out.push(Warning {
                    line: s.sections[k].line,
                    message: format!(
                        "surface '{}' has no Nspanwise and section {} has Nspan 0: AVL 3.52 \
                         builds no strips between sections {} and {}, leaving a gap {} wide \
                         in the surface",
                        s.name,
                        k + 1,
                        k + 1,
                        k + 2,
                        iv.width
                    ),
                });
            }
        }
    }
    out
}

/// VOLAR's own notes (T3819; AVL 3.52 loads these files silently) on section
/// intervals with a strip without area: the sections at both ends have no
/// chord, or chords of opposite sign that cancel at the strip's middle, or lie
/// at one place in the y-z plane with strips between them. AVL
/// divides by the area, and one such strip makes every force of the model NaN
/// (`tests/data/degenerate-solve`, `nochord` and `zw`); VOLAR's solve refuses
/// it. A surface that tapers to a point is fine: its last strip has a chord
/// at its middle. The warning is on the interval's first `SECTION` line.
pub fn no_area_warnings(file: &AvlFile) -> Vec<Warning> {
    let mut out = Vec::new();
    for s in file.surfaces.iter().filter(|s| s.n_chord >= 1) {
        // A surface AVL stops on has been refused before this.
        let Ok(nodes) = crate::strips::surface_span_nodes(s) else {
            continue;
        };
        for (k, iv) in crate::placement::surface_intervals(s).iter().enumerate() {
            let strips = crate::strips::interval_strips(iv, &nodes, k);
            let without = if strips.is_empty() {
                continue;
            } else if iv.width == 0.0 {
                "lie at one place in y and z, so the strips between them have no width"
            } else if iv.left.chord == 0.0 && iv.right.chord == 0.0 {
                "have no chord, so the strips between them have none either"
            } else if strips.iter().any(|t| t.chord == 0.0) {
                "have chords of opposite sign, so a strip between them has none"
            } else {
                continue;
            };
            out.push(Warning {
                line: s.sections[k].line,
                message: format!(
                    "surface '{}': sections {} and {} {without}: AVL 3.52 gives NaN for every \
                     force of the model, and VOLAR can't solve it",
                    s.name,
                    k + 1,
                    k + 2
                ),
            });
        }
    }
    out
}

/// VOLAR's own notes (T3820; AVL 3.52 loads these files silently) on two
/// surfaces of one component with strips at one place and the same chordwise
/// spacing: every vortex of such a strip lies on one of the other's, so the
/// influence matrix has the same column twice and no single solution: which
/// one comes out, if any, is up to round-off (AVL prints `**********` for
/// `tests/data/degenerate-solve/dup`). Surfaces of different
/// components get the finite core between them and are solved. An image counts
/// too: of a wing drawn on both sides of its `YDUPLICATE` plane; one that lies
/// wholly on that plane has [`symmetry_warnings`]'. "At one place" allows 1e-9
/// of the surface's size. A note per pair of surfaces, on the second one's
/// `Nchordwise` line.
pub fn same_place_warnings(file: &AvlFile) -> Vec<Warning> {
    struct Placed {
        surface: usize,
        image: bool,
        component: i32,
        strips: Vec<[(crate::Vec3, f64); 2]>,
        tol: f64,
    }
    let mut placed: Vec<Placed> = Vec::new();
    for a in crate::strips::avl_surfaces(file) {
        let s = &file.surfaces[a.surface];
        // A surface AVL stops on has been refused before this.
        let Ok(mut strips) = crate::strips::surface_strips(s) else {
            return Vec::new();
        };
        if let (true, Some(yd)) = (a.image, s.y_duplicate) {
            strips = crate::strips::image_strips(&strips, yd);
        }
        let edges: Vec<_> = strips
            .iter()
            .map(|t| [(t.le1, t.chord1), (t.le2, t.chord2)])
            .collect();
        let points: Vec<_> = edges.iter().flatten().map(|e| e.0).collect();
        let chord = edges.iter().flatten().fold(0.0, |c: f64, e| c.max(e.1));
        placed.push(Placed {
            surface: a.surface,
            image: a.image,
            component: a.component,
            tol: 1e-9 * extent(&points).max(chord),
            strips: edges,
        });
    }
    let mut out = Vec::new();
    for (k, b) in placed.iter().enumerate() {
        for a in &placed[..k] {
            let (sa, sb) = (&file.surfaces[a.surface], &file.surfaces[b.surface]);
            let spacing = (sa.n_chord, sa.c_space) == (sb.n_chord, sb.c_space);
            if a.component != b.component || !spacing || sa.n_chord < 1 {
                continue;
            }
            let tol = a.tol.max(b.tol);
            let on: Vec<(usize, usize)> = (b.strips.iter().enumerate())
                .filter_map(|(j, t)| {
                    let same = |u: &[(Vec3, f64); 2]| crate::strips::same_place(*u, *t, tol);
                    a.strips.iter().position(same).map(|i| (j + 1, i + 1))
                })
                .collect();
            let Some((j, i)) = on.first() else { continue };
            let own = a.surface == b.surface;
            if own
                && let Some(yd) = sb.y_duplicate
                && (b.strips.iter().flatten()).all(|(p, _)| (p.y - yd).abs() <= tol)
            {
                continue;
            }
            let (n, many) = (on.len(), if on.len() == 1 { "lies" } else { "lie" });
            let strips = if n == 1 { "strip" } else { "strips" };
            let name = |p: &Placed, s: &Surface| match p.image {
                true => format!("the YDUPLICATE image of surface '{}'", s.name),
                false => format!("surface '{}'", s.name),
            };
            let (of, advice) = if own {
                let advice = "a surface drawn on both sides of that plane needs no YDUPLICATE";
                ("the surface itself".into(), advice)
            } else {
                (name(a, sa), "a COMPONENT of its own makes it solvable")
            };
            out.push(Warning {
                line: sb.line,
                message: format!(
                    "{n} {strips} of {} {many} at the place of strips of {of}, in the same \
                     COMPONENT {} (strip {j} on strip {i}): the influence matrix is singular, so \
                     AVL 3.52's forces are uncertain or print as ********** ({advice})",
                    name(b, sb),
                    b.component
                ),
            });
        }
    }
    out
}

/// VOLAR's own notes (AVL 3.52 loads these files silently) on geometry that
/// sits badly with its images (T285, found by the `sym-images` scenarios
/// of T272):
///
/// - a surface whose strips all lie on its `YDUPLICATE` plane (a fin on
///   that plane): SDUPL builds the image in the same place, so the file has
///   two coincident surfaces (a fin on a plane needs no `YDUPLICATE`);
/// - a body whose source line lies on its `YDUPLICATE` plane: AVL refuses
///   only a plane at exactly y = 0 with a `TRANSLATE` y of exactly 0, and
///   builds every other such image on top of the body;
/// - with a ground plane (`iZsym` 1), a surface or body that reaches below
///   it (`z < Zsym`): AVL builds it, overlapping its own ground image.
///
/// "On" and "below" allow 1e-9 of the surface's or body's size, so a plane
/// 1e-30 away counts as the same plane. A note per surface (on its
/// `Nchordwise` line) or body (on its `Nbody` line) and kind.
pub fn symmetry_warnings(
    file: &AvlFile,
    shapes: &[BodyShape],
    layout: &BodyLayout,
) -> Vec<Warning> {
    let mut out = Vec::new();
    let ground = (file.header.izsym > 0).then_some(file.header.zsym);
    for s in &file.surfaces {
        let Ok(strips) = crate::strips::surface_strips(s) else {
            continue;
        };
        if strips.is_empty() {
            continue;
        }
        // Leading and trailing edges at every strip edge.
        let mut points = Vec::new();
        for st in &strips {
            for (le, chord, ainc) in [(st.le1, st.chord1, st.ainc1), (st.le2, st.chord2, st.ainc2)]
            {
                points.push(le);
                points.push(crate::Vec3::new(
                    le.x + chord * ainc.pcos(),
                    le.y,
                    le.z - chord * ainc.psin(),
                ));
            }
        }
        let tol = 1e-9 * extent(&points).max(f64::MIN_POSITIVE);
        if let Some(yd) = s.y_duplicate
            && points.iter().all(|p| (p.y - yd).abs() <= tol)
        {
            out.push(Warning {
                line: s.line,
                message: format!(
                    "surface '{}' lies on its YDUPLICATE plane y = {yd}: AVL 3.52 builds its \
                     image in the same place, so the file has two coincident surfaces (a \
                     surface on that plane needs no YDUPLICATE)",
                    s.name
                ),
            });
        }
        if let Some(zg) = ground
            && points.iter().any(|p| p.z < zg - tol)
        {
            out.push(Warning {
                line: s.line,
                message: format!(
                    "surface '{}' reaches below the ground plane z = {zg} (iZsym 1): AVL 3.52 \
                     builds it there, overlapping its own ground image",
                    s.name
                ),
            });
        }
    }
    let mut k = 0; // index into layout.bodies
    for (body, shape) in file.bodies.iter().zip(shapes) {
        if !shape.is_kept() {
            continue;
        }
        let built = &layout.bodies[k];
        k += 1 + usize::from(body.y_duplicate.is_some());
        let nodes = &layout.nodes[built.first_node..built.first_node + built.n_nodes];
        if nodes.is_empty() {
            continue;
        }
        let points: Vec<crate::Vec3> = nodes.iter().map(|n| n.point).collect();
        let tol = 1e-9 * extent(&points).max(built.length).max(f64::MIN_POSITIVE);
        if let Some(yd) = body.y_duplicate
            && points.iter().all(|p| (p.y - yd).abs() <= tol)
        {
            out.push(Warning {
                line: body.line,
                message: format!(
                    "body '{}' lies on its YDUPLICATE plane y = {yd}: AVL 3.52 builds its \
                     image in the same place, so the file has two coincident bodies",
                    body.name
                ),
            });
        }
        if let Some(zg) = ground
            && nodes.iter().any(|n| n.point.z - n.radius.abs() < zg - tol)
        {
            out.push(Warning {
                line: body.line,
                message: format!(
                    "body '{}' reaches below the ground plane z = {zg} (iZsym 1): AVL 3.52 \
                     builds it there, overlapping its own ground image",
                    body.name
                ),
            });
        }
    }
    out
}

/// The largest coordinate range of `points` (0 for none or one point).
fn extent(points: &[crate::Vec3]) -> f64 {
    let range = |f: fn(&crate::Vec3) -> f64| {
        let (lo, hi) = points
            .iter()
            .map(f)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        if hi >= lo { hi - lo } else { 0.0 }
    };
    range(|p| p.x).max(range(|p| p.y)).max(range(|p| p.z))
}

/// A warning for each section whose thickness nodes (MAKESURF's
/// `USE_CPOML` block) use outline points left over from an earlier
/// surface: AVL reads a section's outline with the point count of the
/// section before it (`NSL`), so a flat section (2 points) after a NACA,
/// AIRFOIL or AFILE one reads points past its own, which hold what an
/// earlier surface's section in the same place wrote
/// ([`crate::strips::outline_slots`]). VOLAR copies this; the warning says
/// where, and that the forces don't feel it (T3638): the lattice's slopes
/// come from each section's own shape (`amake.f` with `NASEC` of that
/// section), and `aoml.f` alone reads the outline. A section reading zeros past its own points (no earlier surface
/// wrote there) gets none. The warning is on the section's `SECTION` line.
// Ported from AVL 3.52 amake.f: MAKESURF (lines 569-572: AKIMA on the right section with NSL points)
pub fn thickness_leftover_warnings(file: &AvlFile, dir: &std::path::Path) -> Vec<Warning> {
    let shapes: Option<Vec<Vec<crate::section::SectionShape>>> = file
        .surfaces
        .iter()
        .map(|s| {
            s.sections
                .iter()
                .map(|sec| crate::section::section_shape(sec, dir).ok())
                .collect()
        })
        .collect();
    // A shape that can't be read has been refused before this.
    let Some(shapes) = shapes else {
        return Vec::new();
    };
    let slots = crate::strips::outline_slots(&shapes);
    let mut out = Vec::new();
    for ((s, sh), slot) in file.surfaces.iter().zip(&shapes).zip(&slots) {
        for k in 1..sh.len() {
            let (nsl, nsr) = (sh[k - 1].stations(), sh[k].stations());
            let held = slot[k].x_lower.len().min(nsl);
            if nsl > nsr && held > nsr {
                out.push(Warning {
                    line: s.sections[k].line,
                    message: format!(
                        "surface '{}' section {}: AVL 3.52 reads this section's outline with \
                         section {}'s {nsl} points, so its thickness nodes use points {}-{held} \
                         left over from an earlier surface's section {}; VOLAR does the same. \
                         Only the surface pressures (CPOML) use that outline: the lattice, and \
                         so the forces, take a flat plate here",
                        s.name,
                        k + 1,
                        k,
                        nsr + 1,
                        k + 1
                    ),
                });
            }
        }
    }
    out
}

/// A warning for each section whose `NACA` number is no 4-digit section
/// (task T2572): AVL splits any number into thousands, hundreds and the
/// rest, so `NACA 23012`, a real 5-digit section, becomes 23 % camber at
/// the leading edge. A camber without a position (`NACA 4012`) is no
/// section either. VOLAR copies AVL; the warning is on the line of the
/// section's values (after `SECTION`). AVL says nothing.
pub fn naca_warnings(file: &AvlFile) -> Vec<Warning> {
    let mut out = Vec::new();
    for s in &file.surfaces {
        for (k, sec) in s.sections.iter().enumerate() {
            let Some(volar_io::avl::Airfoil::Naca(d)) = sec.airfoil.as_ref().map(|a| &a.shape)
            else {
                continue;
            };
            let (camber, at) = (d / 1000, d % 1000 / 100);
            if (0..=9999).contains(d) && (camber == 0 || at > 0) {
                continue;
            }
            // T2575: the way out for a section that does exist.
            let instead = if crate::naca_airfoil::Naca::parse(&d.to_string()).is_ok() {
                format!("`volar airfoil {d}` writes the real section for an AFILE line")
            } else {
                "give other airfoils as coordinates, with AFILE".to_string()
            };
            out.push(Warning {
                line: sec.line,
                message: format!(
                    "surface '{}' section {}: NACA {d:04} is not a 4-digit section; AVL 3.52 \
                     reads it as {camber} % camber at {} % of the chord and {} % thickness, and \
                     VOLAR does the same ({instead})",
                    s.name,
                    k + 1,
                    10 * at,
                    d % 100
                ),
            });
        }
    }
    out
}

/// The bodies of `file` built from a `BFILE` shape, with the line of their
/// last `BFILE` file name and their body in `layout` (from [`body_layout`]
/// with `shapes`; an image body follows its body there).
fn bfile_bodies<'a>(
    file: &'a AvlFile,
    shapes: &[BodyShape],
    layout: &'a BodyLayout,
) -> Vec<(&'a str, usize, &'a crate::mesh::Body)> {
    let mut out = Vec::new();
    let mut k = 0; // index into layout.bodies
    for (body, shape) in file.bodies.iter().zip(shapes) {
        if !shape.is_kept() {
            continue;
        }
        let built = &layout.bodies[k];
        k += 1 + usize::from(body.y_duplicate.is_some());
        if let (BodyShape::Shape(_), Some(f)) = (shape, body.files.last()) {
            out.push((body.name.as_str(), f.line, built));
        }
    }
    out
}

/// A warning for each body of `file` with a `BFILE` shape whose body in
/// `layout` (from [`body_layout`] with `shapes`) has zero volume: a shape
/// with no thickness (a straight line) or no leading edge AVL can find. AVL
/// 3.52 builds such a body with zero radius everywhere, so it gives it no
/// forces (checked against AVL's `FB` rows on the `shape-warn` scenarios).
/// The warning is on the line of the body's last `BFILE` file name. (A
/// body without a usable `BFILE` is another case.)
pub fn zero_volume_warnings(
    file: &AvlFile,
    shapes: &[BodyShape],
    layout: &BodyLayout,
) -> Vec<Warning> {
    let empty: Vec<&str> = file
        .bodies
        .iter()
        .filter(|b| b.n_body <= 1)
        .map(|b| b.name.as_str())
        .collect();
    bfile_bodies(file, shapes, layout)
        .into_iter()
        .filter(|(name, _, built)| built.volume == 0.0 && !empty.contains(name))
        .map(|(name, line, built)| Warning {
            line,
            message: format!(
                "body '{name}' has zero volume as AVL builds it (length {}): its shape has no \
                 thickness, so AVL 3.52 gives it no forces",
                built.length
            ),
        })
        .collect()
}

/// A warning for each body of `file` with a `BFILE` shape whose body in
/// `layout` has a negative surface area: the shape's two sides cross, so
/// its thickness, and with it the radius of some nodes, comes out negative.
/// AVL 3.52 prints that area in its body rows and still uses the radii
/// (checked against AVL's `FB` row of `shape-warn/s16_body_hook`). On the
/// line of the body's last `BFILE` file name, with the area as AVL prints
/// it.
pub fn negative_area_warnings(
    file: &AvlFile,
    shapes: &[BodyShape],
    layout: &BodyLayout,
) -> Vec<Warning> {
    bfile_bodies(file, shapes, layout)
        .into_iter()
        .filter(|(_, _, built)| built.surface_area < 0.0)
        .map(|(name, line, built)| Warning {
            line,
            message: format!(
                "body '{name}' has a negative surface area as AVL builds it ({:.6}): its shape's \
                 two sides cross, so some radii come out negative, and AVL 3.52 uses them",
                built.surface_area
            ),
        })
        .collect()
}

/// What the base run case of a sweep (its `case`, default 1, of the run file
/// `run` read with the model `model`) leaves out though the model gives it
/// (T3323, [`volar_io::run::read::left_out`]): the header's line and the note
/// `volar check` has for it, less the parameters that the sweep sets itself.
#[must_use]
pub fn sweep_left_out(
    sweep: &volar_io::sweep::SweepFile,
    model: &std::path::Path,
    run: &std::path::Path,
) -> Option<(usize, String)> {
    use volar_io::run::names::RunNames;
    use volar_io::run::read::{RunTables, left_out, read_run_bytes};
    let (avl, bytes) = (std::fs::read(model).ok()?, std::fs::read(run).ok()?);
    let dir = model.parent().unwrap_or(std::path::Path::new(""));
    let file = load_avl_bytes(&avl, dir).ok()?;
    let controls = file.control_name_bytes();
    let names = RunNames::new(&controls);
    let report = read_run_bytes(&bytes, &names, &mut RunTables::zeroed(controls.len()));
    let mut c = left_out(&bytes, &names, &report, &file.header)
        .into_iter()
        .find(|c| c.case == sweep.case.unwrap_or(1))?;
    c.parameters.retain(|(p, _)| {
        let name = p.name();
        (sweep.parameters.iter()).all(|s| s.path.as_bytes() != name.trim_ascii_end())
    });
    (!c.parameters.is_empty()).then(|| (c.line, c.message()))
}
