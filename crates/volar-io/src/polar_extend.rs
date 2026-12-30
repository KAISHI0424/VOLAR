//! Section polars carried on to 90 degrees past stall (T3460), VOLAR's own.
//!
//! Measured and computed polars end a few degrees past stall. Viterna and
//! Corrigan (NASA Lewis, 1982, "Fixed Pitch Rotor Performance of Large
//! Horizontal Axis Wind Turbines") carry the lift and drag on from there to
//! a flat plate's across the wind:
//!
//! ```text
//! cl = cd_max / 2 sin 2a + A cos^2 a / sin a
//! cd = cd_max sin^2 a    + B cos a
//! ```
//!
//! with `A` and `B` such that both meet the table's last row. The moment is
//! VOLAR's own: the force across the chord, `cl cos a + cd sin a`, acts at a
//! point that moves evenly with the angle from where the last row has it to
//! half chord at 90 degrees, a flat plate's.

use std::fmt;

use volar_math::Portable;

use crate::polar::PolarSet;
use crate::polar_side::{FlapLines, SideFileError, SideLine, SideReader};

/// The drag coefficient at 90 degrees of a long flat plate: what a wing
/// strip, whose finite span the lattice already counts, takes
/// ([`PolarSet::extended`]).
pub const PLATE_CD: f64 = 2.0;

/// Rows are added at every whole number of degrees that this divides.
const STEP: f64 = 2.0;

/// The first added row is at least this far (degrees) past the table's end.
const GAP: f64 = 1.0;

/// A polar carried on to 90 degrees ([`PolarSet::extended`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtendedPolar {
    /// The table: its own rows as they were, with rows after them, before
    /// them or both.
    pub set: PolarSet,
    /// Rows added before the first one, down to -90 degrees. 0 when that end
    /// of the table is not past the largest downward lift.
    pub below: usize,
    /// Rows added after the last one, up to 90 degrees. 0 when the table
    /// ends before its section stalls.
    pub above: usize,
}

/// Why a side file without a polar that goes on is refused.
pub const NONE_PAST_STALL: &str =
    "no polar ends past its section's stall and before 90 deg, so none can be carried on";

/// Which parts of the polars are made up.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Extended {
    /// The lowest angle (degrees) above which a polar is made up; `None` when
    /// none was carried on upwards.
    pub above: Option<f64>,
    /// The highest angle below which one is, downwards.
    pub below: Option<f64>,
    /// The polars that end before their section stalls, either way, and stay
    /// as they are.
    pub left: usize,
    /// All of them.
    pub count: usize,
}

impl Extended {
    /// Counts `set`, and gives it carried on where it ends past stall.
    pub fn take(&mut self, set: &PolarSet) -> PolarSet {
        self.count += 1;
        let Ok(e) = set.extended(PLATE_CD) else {
            self.left += 1;
            return set.clone();
        };
        self.carried((e.below, e.above), set);
        e.set
    }

    /// `set` was carried on by so many rows below and above.
    fn carried(&mut self, (below, above): (usize, usize), set: &PolarSet) {
        let (first, last) = (set.alpha[0], set.alpha[set.alpha.len() - 1]);
        if above > 0 {
            self.above = Some(self.above.map_or(last, |a| a.min(last)));
        }
        if below > 0 {
            self.below = Some(self.below.map_or(first, |a| a.max(first)));
        }
    }

    /// Counts the polars `own` of a flap table, and gives them all carried
    /// on; `None` when they don't all go on the same way, for their rows must
    /// stay at the same angles.
    ///
    /// # Panics
    /// When `own` is empty.
    pub fn take_table(&mut self, own: &[PolarSet]) -> Option<Vec<PolarSet>> {
        self.count += own.len();
        let on: Option<Vec<_>> = own.iter().map(|p| p.extended(PLATE_CD).ok()).collect();
        let on = on.filter(|on| {
            let ends = (on[0].below, on[0].above);
            on.iter().all(|e| (e.below, e.above) == ends)
        });
        let Some(on) = on else {
            self.left += own.len();
            return None;
        };
        self.carried((on[0].below, on[0].above), &own[0]);
        Some(on.into_iter().map(|e| e.set).collect())
    }

    /// What is made up of the polars and flap tables of a side file (its
    /// `text`, for the model `file`, its tables beside it in `dir`), as
    /// `volar stall --extend-polars` tells it (T3682). Neither end is `Some`
    /// when none can be carried on ([`NONE_PAST_STALL`]).
    ///
    /// # Errors
    /// [`SideFileError`], with the line it stopped on.
    pub fn of_side_file(
        text: &str,
        file: &crate::avl::AvlFile,
        dir: &std::path::Path,
    ) -> Result<Self, SideFileError> {
        let mut found = Self::default();
        let mut reader = SideReader::new(text, file, dir, FlapLines::Read);
        for (i, line) in text.lines().enumerate() {
            if let Some(SideLine::Flap { polars, .. }) = reader.read(i + 1, line)? {
                found.take_table(&polars);
            }
        }
        for set in reader.into_tables().iter().flatten() {
            found.take(set);
        }
        Ok(found)
    }

    /// What to tell of them, in a line.
    #[must_use]
    pub fn note(&self) -> String {
        let end = |at: Option<f64>, way: &str| at.map(|a| format!("{way} {a} deg"));
        let ends = [end(self.above, "above"), end(self.below, "below")];
        let ends: Vec<String> = ends.into_iter().flatten().collect();
        let left = match self.left {
            0 => String::new(),
            n => format!(
                "; {n} of {} polars end before their section stalls and stay as they are",
                self.count
            ),
        };
        format!(
            "{} the polars are made up, by Viterna and Corrigan's formulas to a flat plate's at \
             90 deg{left}",
            ends.join(" and ")
        )
    }
}

/// Why a polar cannot be carried on to 90 degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExtendError {
    /// The largest and the smallest lift are at the table's ends: it stalls
    /// neither way.
    NoStall,
    /// The drag at 90 degrees is not a positive number.
    BadDrag(f64),
}

impl fmt::Display for ExtendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStall => f.write_str(
                "the polar ends before its section stalls: its lift has no peak inside the table",
            ),
            Self::BadDrag(cd) => write!(
                f,
                "the drag coefficient at 90 deg must be a positive number, not {cd}"
            ),
        }
    }
}

impl std::error::Error for ExtendError {}

/// One row: alpha (degrees), cl, cd, cm.
type Row = [f64; 4];

/// The rows from `end` (a table's last row, past stall) to 90 degrees.
fn beyond(end: Row, cd_max: f64) -> Vec<Row> {
    let [alpha, cl, cd, cm] = end;
    let (sin, cos) = alpha.to_radians().psin_cos();
    let a = (cl - cd_max * sin * cos) * sin / (cos * cos);
    let b = (cd - cd_max * sin * sin) / cos;
    // Where the last row has the force across the chord, in chords behind
    // the leading edge.
    let across = cl * cos + cd * sin;
    let at = 0.25 - cm / across;
    let mut rows = Vec::new();
    let mut x = ((alpha + GAP) / STEP).ceil() * STEP;
    while x < 90.0 {
        let (s, c) = x.to_radians().psin_cos();
        let l = cd_max * s * c + a * c * c / s;
        let d = cd_max * s * s + b * c;
        let place = at + (0.5 - at) * (x - alpha) / (90.0 - alpha);
        rows.push([x, l, d, (0.25 - place) * (l * c + d * s)]);
        x += STEP;
    }
    rows.push([90.0, 0.0, cd_max, -0.25 * cd_max]);
    rows
}

impl PolarSet {
    /// The polar carried on past its ends to 90 degrees either way
    /// ([module](self)), with the drag coefficient `cd_max` there
    /// ([`PLATE_CD`] for a wing's strips). The rows it has stay as they are.
    /// An end is carried on only where the section has stalled before it: a
    /// row nearer to 0 degrees has more lift that way, and the last row
    /// itself still lifts and drags.
    ///
    /// # Errors
    /// [`ExtendError`] when neither end is past stall, or `cd_max` is no
    /// positive number.
    pub fn extended(&self, cd_max: f64) -> Result<ExtendedPolar, ExtendError> {
        if !(cd_max > 0.0 && cd_max.is_finite()) {
            return Err(ExtendError::BadDrag(cd_max));
        }
        let row = |k: usize| [self.alpha[k], self.cl[k], self.cd[k], self.cm[k]];
        // `up` 1 is the end with the nose up, -1 the other, seen upside down.
        let end = |up: f64| {
            let turned = |k: usize| {
                let [a, l, d, m] = row(k);
                [up * a, up * l, d, up * m]
            };
            let n = self.alpha.len();
            let far = n.checked_sub(1)?;
            let last = turned(if up > 0.0 { far } else { 0 });
            let peak = (0..n)
                .map(turned)
                .filter(|r| r[0] > 0.0)
                .fold(f64::NEG_INFINITY, |m, r| m.max(r[1]));
            let stalled = last[0] > 0.0 && last[0] < 90.0 && last[1] > 0.0 && last[1] < peak;
            (stalled && last[2] > 0.0).then(|| beyond(last, cd_max))
        };
        let above = end(1.0).unwrap_or_default();
        let below = end(-1.0).unwrap_or_default();
        if above.is_empty() && below.is_empty() {
            return Err(ExtendError::NoStall);
        }
        let rows: Vec<Row> = below
            .iter()
            .rev()
            .map(|&[a, l, d, m]| [-a, 0.0 - l, d, 0.0 - m])
            .chain((0..self.alpha.len()).map(row))
            .chain(above.iter().copied())
            .collect();
        let column = |k: usize| rows.iter().map(|r| r[k]).collect();
        Ok(ExtendedPolar {
            set: Self {
                reynolds: self.reynolds,
                mach: self.mach,
                alpha: column(0),
                cl: column(1),
                cd: column(2),
                cm: column(3),
            },
            below: below.len(),
            above: above.len(),
        })
    }
}
