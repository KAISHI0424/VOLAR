//! Section polars whose lift can't be a section's (T3899): a table with its
//! angles in radians, or with the drag in the lift's column, reads like any
//! other and only shows in the strips' stall. A thin airfoil's lift rises by
//! 2 pi per radian, over the Prandtl-Glauert factor, and a measured one's by
//! little less below stall.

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

/// A doubt about a polar file that a side file names ([`side_slope_doubts`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SideSlopeDoubt {
    /// The side file's line, from 1, and the file's name in it, in bytes.
    pub line: usize,
    /// See `line`.
    pub span: std::ops::Range<usize>,
    /// The name as the line has it.
    pub name: String,
    /// The doubt about the first of its polars that has one.
    pub doubt: SlopeDoubt,
}

impl std::fmt::Display for SideSlopeDoubt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.name, self.doubt)
    }
}

/// The polar files that the side file `text` in `dir` names and whose lift is
/// in doubt ([`slope_doubt`]), each at the first line that names it. A file
/// that can't be read has an error of its own.
#[must_use]
pub fn side_slope_doubts(
    text: &str,
    file: &volar_io::avl::AvlFile,
    dir: &std::path::Path,
) -> Vec<SideSlopeDoubt> {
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
            if let Some(doubt) = sets.iter().flatten().find_map(slope_doubt) {
                out.push(SideSlopeDoubt {
                    line: i + 1,
                    span,
                    name: name.to_string(),
                    doubt,
                });
            }
        }
    }
    out
}
