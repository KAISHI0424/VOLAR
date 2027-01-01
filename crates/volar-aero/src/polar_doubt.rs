//! Section polars whose numbers can't be a section's (T3899, T3931): a table
//! with its angles in radians, with the drag in the lift's column or with the
//! drag in counts reads like any other and only shows in the strips' stall or
//! the airplane's drag. A thin airfoil's lift rises by 2 pi per radian, over
//! the Prandtl-Glauert factor, and a measured one's by little less below
//! stall; its drag is over that of a flat plate with laminar flow.

use volar_io::polar::PolarSet;

/// How many times more, or less, than a thin airfoil's a lift slope has to be
/// for a doubt. Measured slopes are within a third of it; thin sections below
/// Reynolds numbers of some 50,000 can be off by more near zero lift.
pub const DOUBT: f64 = 3.0;

/// How far from the angle of zero lift, in degrees on each side, the slope is
/// looked at, where the table goes as far.
const REACH: f64 = 2.0;

/// The lift slope of a polar set that is too far from a thin airfoil's
/// ([`slope_doubt`]), as a message.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlopeDoubt {
    /// The set's Reynolds and Mach numbers.
    pub reynolds: f64,
    /// See `reynolds`.
    pub mach: f64,
    /// The set's lift slope around zero lift, per degree as the table has them.
    pub slope: f64,
    /// A thin airfoil's at that Mach number, per degree.
    pub thin: f64,
    /// Whether every angle of the set is one of half a turn in radians.
    pub radians: bool,
}

impl std::fmt::Display for SlopeDoubt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            reynolds,
            mach,
            slope,
            thin,
            radians,
        } = self;
        write!(
            f,
            "cl changes by {} a degree at Re {reynolds}, Mach {mach}, a thin airfoil's by {}: ",
            volar_io::text::six_digits(three(*slope)),
            volar_io::text::six_digits(three(*thin)),
        )?;
        f.write_str(match (slope > thin, radians) {
            (true, true) => "is alpha in radians? It has to be in degrees",
            (true, false) => "do its alpha and cl columns hold the angle and the lift?",
            (false, _) => "does its cl column hold the lift?",
        })
    }
}

/// `x` rounded to three significant digits.
fn three(x: f64) -> f64 {
    format!("{x:.2e}").parse().unwrap_or(x)
}

/// The doubt about `set`'s lift below stall: its slope over the 2 degrees on
/// each side of zero lift ([`crate::decamber::LiftCurve::from_set`]) is over
/// [`DOUBT`] times a thin airfoil's at the set's Mach number, or less than one
/// part in [`DOUBT`] of a thin airfoil's without compressibility. A table
/// whose lift never is zero is looked at around 0 degrees, and not at all
/// where it doesn't hold that angle. `None` without a doubt, and at Mach 1 and
/// above.
#[must_use]
pub fn slope_doubt(set: &PolarSet) -> Option<SlopeDoubt> {
    let beta = crate::prandtl_glauert(set.mach).ok()?;
    let (first, last) = (*set.alpha.first()?, *set.alpha.last()?);
    let zero = crate::decamber::LiftCurve::from_set(set).map_or(0.0, |c| c.zero_lift.to_degrees());
    let (from, to) = ((zero - REACH).max(first), (zero + REACH).min(last));
    if from >= to || !(first..=last).contains(&zero) {
        return None;
    }
    let slope = (set.at_alpha(to).ok()?.cl - set.at_alpha(from).ok()?.cl) / (to - from);
    let thin = std::f64::consts::TAU.to_radians();
    let doubt = slope > DOUBT * thin / beta || slope < thin / DOUBT;
    doubt.then_some(SlopeDoubt {
        reynolds: set.reynolds,
        mach: set.mach,
        slope,
        thin: thin / beta,
        radians: set.alpha.iter().all(|a| a.abs() <= std::f64::consts::PI),
    })
}

/// The least drag coefficient, near zero lift, of a polar set for a doubt: a
/// section's with a thick or separated boundary layer stays well below it.
/// At Reynolds numbers where a laminar plate's own drag is not far from it,
/// three times that.
pub const MOST_DRAG: f64 = 0.1;

/// The least drag coefficient of a polar set that can't be a section's
/// ([`drag_doubt`]), as a message.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DragDoubt {
    /// The set's Reynolds and Mach numbers.
    pub reynolds: f64,
    /// See `reynolds`.
    pub mach: f64,
    /// The set's least drag coefficient.
    pub least: f64,
    /// A flat plate's with laminar flow on both sides at that Reynolds number.
    pub plate: f64,
}

impl std::fmt::Display for DragDoubt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            reynolds,
            mach,
            least,
            plate,
        } = *self;
        write!(
            f,
            "cd is {} at its least at Re {reynolds}, Mach {mach}, a laminar flat plate's {}: ",
            volar_io::text::six_digits(three(least)),
            volar_io::text::six_digits(three(plate)),
        )?;
        let fits = |cd: f64| cd >= plate && cd <= most_drag(plate);
        f.write_str(if fits(least / 1e4) {
            "is cd in drag counts? It has to be a coefficient, 0.0001 per count"
        } else if fits(least / 100.0) {
            "is cd in percent? It has to be a coefficient"
        } else {
            "does its cd column hold the drag?"
        })
    }
}

/// [`MOST_DRAG`] where a laminar flat plate's drag coefficient is `plate`.
fn most_drag(plate: f64) -> f64 {
    MOST_DRAG.max(3.0 * plate)
}

/// The doubt about `set`'s drag: its least is over [`MOST_DRAG`] in a table
/// that holds the angle of zero lift, or below a flat plate's with laminar
/// flow on both sides, 2 x 1.328 / sqrt(Re) (Blasius), from Re 10,000 on, where
/// that holds well. Below it a Reynolds number may stand for none, such as 1,
/// and only a drag below zero is in doubt. `None` without a doubt, and for a
/// table whose drag is 0 throughout: it was left out.
#[must_use]
pub fn drag_doubt(set: &PolarSet) -> Option<DragDoubt> {
    if set.cd.iter().all(|cd| *cd == 0.0) {
        return None;
    }
    let least = set.cd.iter().copied().fold(f64::INFINITY, f64::min);
    let plate = 2.656 / set.reynolds.sqrt();
    let floor = if set.reynolds >= 1e4 { plate } else { 0.0 };
    let high = least > most_drag(plate) && crate::decamber::LiftCurve::from_set(set).is_ok();
    (high || least < floor).then_some(DragDoubt {
        reynolds: set.reynolds,
        mach: set.mach,
        least,
        plate,
    })
}

/// What is in doubt about a polar set ([`slope_doubt`], [`drag_doubt`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PolarDoubt {
    /// Its lift slope.
    Slope(SlopeDoubt),
    /// Its drag.
    Drag(DragDoubt),
}

impl std::fmt::Display for PolarDoubt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Slope(d) => d.fmt(f),
            Self::Drag(d) => d.fmt(f),
        }
    }
}

/// A doubt about a polar file that a side file names ([`side_polar_doubts`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SidePolarDoubt {
    /// The side file's line, from 1, and the file's name in it, in bytes.
    pub line: usize,
    /// See `line`.
    pub span: std::ops::Range<usize>,
    /// The name as the line has it.
    pub name: String,
    /// The doubt about the first of its polars that has one of the kind.
    pub doubt: PolarDoubt,
}

impl std::fmt::Display for SidePolarDoubt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.name, self.doubt)
    }
}

/// The polar files that the side file `text` in `dir` names and whose lift
/// slope or drag is in doubt ([`slope_doubt`], [`drag_doubt`]), each at the
/// first line that names it, once for each of the two. A file that can't be
/// read has an error of its own.
#[must_use]
pub fn side_polar_doubts(
    text: &str,
    file: &volar_io::avl::AvlFile,
    dir: &std::path::Path,
) -> Vec<SidePolarDoubt> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        for span in volar_io::polar_side::polar_file_spans(line, Some(file)) {
            let name = &line[span.clone()];
            if seen.contains(&name) {
                continue;
            }
            seen.push(name);
            let sets = volar_io::text::read_polar_text(&dir.join(name))
                .ok()
                .and_then(|t| volar_io::polar_side::read_table_text(&t).ok());
            let slope = sets.iter().flatten().find_map(slope_doubt);
            let drag = sets.iter().flatten().find_map(drag_doubt);
            let doubts = [slope.map(PolarDoubt::Slope), drag.map(PolarDoubt::Drag)];
            out.extend(doubts.into_iter().flatten().map(|doubt| SidePolarDoubt {
                line: i + 1,
                span: span.clone(),
                name: name.to_string(),
                doubt,
            }));
        }
    }
    out
}

/// The warnings about the section polars `span` with the `doubts` of their
/// side file, named `side` in them, for `file`: those that would roll and yaw a
/// symmetric airplane ([`crate::polar::symmetry_plane_warnings`]), one per
/// table and surface, then the doubts at the side file's lines.
#[must_use]
pub fn polar_warnings(
    side: &str,
    span: &crate::polar::SpanPolars,
    doubts: &[SidePolarDoubt],
    file: &volar_io::avl::AvlFile,
) -> Vec<String> {
    let planes = crate::polar::symmetry_plane_warnings(span, file);
    let planes = planes.iter().map(|w| format!("{side}: {w}"));
    let doubts = doubts.iter().map(|d| format!("{side}:{}: {d}", d.line));
    planes.chain(doubts).collect()
}

/// [`polar_warnings`] of the side file at `side` for the model at `model`,
/// named `name` in them (T3934); none for files that can't be read.
#[must_use]
pub fn side_file_warnings(
    model: &std::path::Path,
    side: &std::path::Path,
    name: &str,
) -> Vec<String> {
    let folder = |p: &std::path::Path| p.parent().unwrap_or(std::path::Path::new("")).to_path_buf();
    let read = || {
        let avl = std::fs::read(model).ok()?;
        let avl = volar_geom::input::load_avl_bytes(&avl, &folder(model)).ok()?;
        let text = volar_io::text::read_polar_text(side).ok()?;
        let dir = folder(side);
        let span = crate::side_flaps::read_side_file_with_flaps(&text, &avl, &dir)
            .ok()?
            .0;
        let doubts = side_polar_doubts(&text, &avl, &dir);
        Some(polar_warnings(name, &span, &doubts, &avl))
    };
    read().unwrap_or_default()
}
