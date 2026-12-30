//! Thin-plate solids for surfaces with no thickness (task T661).
//!
//! AVL's default section, and `NACA`/`AIRFOIL` sections with zero thickness,
//! have no closed outline, so [`crate::loft::wing_mesh`] refuses them (92
//! sample surfaces, most of them fins and tails). For STL export such a
//! surface becomes a plate: each section's camber line, offset by half the
//! plate thickness both ways along the surface normal, lofted as usual.
//!
//! - The camber line of a `NACA` or airfoil section is the midpoint of its
//!   upper and lower outline points ([`crate::loft::resample_shape`] to the
//!   plate's chord points); AVL offsets the two surfaces symmetrically about
//!   the camber line, so the midpoints are on it. The default flat section's
//!   camber line is its chord.
//! - The plate thickness is `ratio` times the section's chord, along the
//!   unit normal `e x d` of the section: `e` its chord direction (incidence
//!   included), `d` the span direction (the leading-edge line through its
//!   neighbours, less its part along `e`). A fin's plate is thick in y, a
//!   wing's in z.
//! - A surface with any section of no thickness becomes a plate as a whole:
//!   its thick sections are flattened to their camber lines too.
//!
//! Both edges are blunt (a strip of the plate's thickness). A flat, untwisted,
//! planar surface's plate between sections of chords `c0` and `c1` a span
//! `L` apart encloses `ratio L (c0^2 + c0 c1 + c1^2) / 3`: thickness times
//! planform area for a constant chord.

use crate::Vec3;
use crate::loft::{IndexedMesh, LoftError, Ring, cosine_stations, loft_rings, place_point};
use crate::placement::PlacedSection;
use crate::section::{SectionKind, SectionShape};

/// Why a surface has no plate.
#[derive(Debug, Clone, PartialEq)]
pub enum PlateError {
    /// The thickness ratio is not a positive finite number.
    Ratio(f64),
    /// Fewer than 2 chordwise points.
    ChordPoints(usize),
    /// A section's airfoil could not be read into a shape.
    Shape {
        /// Section index in the surface (from 0).
        section: usize,
        /// The section's line in the `.avl` file.
        line: usize,
        /// Why, in the words of the `.avl` loader (T2811).
        message: String,
    },
    /// The surface has no span direction at this section: every leading
    /// edge lies on the section's chord line (or all coincide), so there is
    /// no plane to give the plate a thickness in.
    NoSpan {
        /// Section index in the surface (from 0).
        section: usize,
        /// The section's line in the `.avl` file.
        line: usize,
    },
    /// The plate's rings could not be lofted.
    Loft(LoftError),
}

impl std::fmt::Display for PlateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlateError::Ratio(r) => write!(
                f,
                "plate thickness ratio {r} must be a positive finite number"
            ),
            PlateError::ChordPoints(n) => {
                write!(f, "{n} chordwise points: a plate needs at least 2")
            }
            PlateError::Shape { line, message, .. } => {
                write!(f, "section at line {line}: {message}")
            }
            PlateError::NoSpan { line, .. } => write!(
                f,
                "section at line {line}: the leading edges have no span direction off the chord"
            ),
            PlateError::Loft(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for PlateError {}

/// The camber line of `shape` at `n` chord points (`n >= 2`), as chord
/// fractions `(x, z)`: the default flat section's chord at
/// [`cosine_stations`], else the midpoints of the upper and lower outline
/// points of `resample_shape(shape, n)`.
pub fn camber_points(shape: &SectionShape, n: usize) -> (Vec<f64>, Vec<f64>) {
    if shape.kind == SectionKind::Flat {
        return (cosine_stations(n), vec![0.0; n]);
    }
    let r = crate::loft::resample_shape(shape, n);
    let x = (0..n)
        .map(|i| 0.5 * (r.x_upper[i] + r.x_lower[i]))
        .collect();
    let z = (0..n)
        .map(|i| 0.5 * (r.z_upper[i] + r.z_lower[i]))
        .collect();
    (x, z)
}

/// The unit chord direction of a placed section, incidence included.
pub(crate) fn chord_direction(at: &PlacedSection) -> Vec3 {
    (place_point(at, 1.0, 0.0) - place_point(at, 0.0, 0.0)).normalize_or_zero()
}

/// The unit surface normal at each placed section: `e x d`, with `e` its
/// chord direction and `d` the leading-edge line through its neighbours,
/// less its part along `e`. `None` where every leading edge lies on the
/// section's chord line.
pub(crate) fn section_normals(placed: &[PlacedSection]) -> Vec<Option<Vec3>> {
    let last = placed.len().saturating_sub(1);
    placed
        .iter()
        .enumerate()
        .map(|(k, at)| {
            let e = chord_direction(at);
            let d = placed[(k + 1).min(last)].le - placed[k.saturating_sub(1)].le;
            let n = e.cross(d - d.dot(e) * e).normalize_or_zero();
            (n != Vec3::ZERO).then_some(n)
        })
        .collect()
}

/// The plate of `surface` (see the module help): thickness `ratio` times
/// each section's chord, `chord_points` points along each camber line. The
/// surface only, without its `YDUPLICATE` image.
///
/// # Errors
/// [`PlateError`] for a bad ratio or point count, a section with no shape or
/// no span direction, or rings that can't be lofted (fewer than 2).
pub fn plate_mesh(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    ratio: f64,
    chord_points: usize,
) -> Result<IndexedMesh, PlateError> {
    if !(ratio.is_finite() && ratio > 0.0) {
        return Err(PlateError::Ratio(ratio));
    }
    if chord_points < 2 {
        return Err(PlateError::ChordPoints(chord_points));
    }
    let intervals = crate::placement::surface_intervals(surface);
    let placed: Vec<_> = (0..surface.sections.len())
        .map(|k| match intervals.get(k) {
            Some(i) => Some(i.left),
            None => intervals.last().map(|i| i.right),
        })
        .collect();
    let Some(placed) = placed.into_iter().collect::<Option<Vec<_>>>() else {
        return Err(PlateError::Loft(LoftError::TooFewRings(
            surface.sections.len(),
        )));
    };
    let normals = section_normals(&placed);
    let mut rings = Vec::with_capacity(placed.len());
    for (k, sec) in surface.sections.iter().enumerate() {
        let shape = crate::section::solid_shape(sec, dir).map_err(|message| PlateError::Shape {
            section: k,
            line: sec.line,
            message,
        })?;
        let at = placed[k];
        let Some(n) = normals[k] else {
            return Err(PlateError::NoSpan {
                section: k,
                line: sec.line,
            });
        };
        let half = 0.5 * ratio * at.chord.abs() * n;
        let (x, z) = camber_points(&shape, chord_points);
        let camber: Vec<Vec3> = x
            .iter()
            .zip(&z)
            .map(|(&x, &z)| place_point(&at, x, z))
            .collect();
        rings.push(Ring {
            upper: camber.iter().map(|&p| p + half).collect(),
            lower: camber.iter().map(|&p| p - half).collect(),
        });
    }
    loft_rings(&rings).map_err(PlateError::Loft)
}
