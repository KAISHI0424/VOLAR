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
