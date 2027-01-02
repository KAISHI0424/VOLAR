//! Reference values that belong to half the wing or to a wing of another size
//! (task T4049), and a reference point far from the model (T4051). AVL divides
//! every coefficient by the first, takes every moment about the second and
//! says nothing.

use std::fmt;
use std::path::Path;

use volar_io::avl::{AvlFile, BodyShape};

use crate::far_center::{surfaces_box, take};

/// How near a ratio must be to one half.
const HALF: f64 = 0.02;

/// How near the areas' ratio must be to the square of the spans' where both
/// values belong to another size: a wing's own Sref may leave out a part.
const SCALE: f64 = 0.25;

/// The ratios of the spans from which on it is another size. A foot, the
/// unit nearest to another one, is 3.28 to the meter.
const OTHER_SIZE: f64 = 2.5;

/// How far outside the model the reference point may be, in lengths of the
/// model's longest side: a wing alone may have its airplane's point.
const OUTSIDE: f64 = 0.25;

/// What may be wrong with `Sref`, `Bref` and `Xref Yref Zref`. Its text is the note of `volar
/// check` and the editor.
#[derive(Debug, Clone, PartialEq)]
pub enum ReferenceDoubt {
    /// `Bref` is half the whole span of the surfaces.
    HalfSpan { bref: f64, span: f64 },
    /// `Sref` is half the area of the largest surface, its image included.
    HalfArea {
        sref: f64,
        area: f64,
        surface: String,
    },
    /// Both belong to a wing `factor` times as large: in other units, perhaps.
    Scaled {
        given: [f64; 2],
        model: [f64; 2],
        factor: f64,
    },
    /// The reference point's coordinate `axis` (0 to 2) is `at`, not 0 and far outside
    /// the `model`'s own from its least to its largest.
    Far {
        axis: usize,
        at: f64,
        model: [f64; 2],
    },
}

impl ReferenceDoubt {
    /// Those of a file, whose body shapes are in `dir`, in the file's order.
    #[must_use]
    pub fn of(file: &AvlFile, dir: &Path) -> Vec<Self> {
        let mut all = Self::of_size(file);
        all.extend(Self::of_point(file, dir));
        all
    }

    /// Those of the point, for what takes it from the file and not from a run
    /// case.
    #[must_use]
    pub fn of_point(file: &AvlFile, dir: &Path) -> Vec<Self> {
        let Some(model) = sides(file, dir) else {
            return Vec::new();
        };
        let long = (model.iter().map(|[low, high]| high - low)).fold(0.0, f64::max);
        let far = |(axis, model): (usize, [f64; 2])| {
            let at = file.header.xyz_ref[axis];
            let out = (model[0] - at).max(at - model[1]);
            // The file's origin is no slip of the pen.
            let given = at != 0.0 && at.is_finite();
            (long > 0.0 && given && out > OUTSIDE * long).then_some(Self::Far { axis, at, model })
        };
        model.into_iter().enumerate().filter_map(far).collect()
    }

    /// Those of the area and the span of the `.avl` file at `path`, for a
    /// sweep's model (T4055); none for a file that can't be read.
    #[must_use]
    pub fn read_size(path: &Path) -> Vec<Self> {
        let dir = path.parent().unwrap_or(Path::new(""));
        let file = std::fs::read(path).ok();
        let file = file.and_then(|bytes| crate::input::load_avl_bytes(&bytes, dir).ok());
        file.map_or(Vec::new(), |f| Self::of_size(&f))
    }

    /// Those of the area and the span: none, one, or both halves.
    #[must_use]
    pub fn of_size(file: &AvlFile) -> Vec<Self> {
        let h = &file.header;
        let Some(Size {
            span,
            area,
            surface,
            joined,
        }) = size(file)
        else {
            return Vec::new();
        };
        let (wide, large) = (h.bref / span, h.sref / area);
        let near = |ratio: f64, want: f64, by: f64| (ratio / want - 1.0).abs() <= by;
        let usual = 1.0 / OTHER_SIZE..=OTHER_SIZE;
        // A ratio that is not a positive number is near nothing.
        let scaled = |area: f64| near(h.sref / area, wide * wide, SCALE);
        let other = wide > 0.0 && !usual.contains(&wide);
        // A wing of one surface, or of several in one component.
        let sizes = [area, joined].into_iter().filter(|&a| other && scaled(a));
        if let Some(area) = sizes.reduce(|a, b| {
            let off = |area: f64| {
                let r = h.sref / area / (wide * wide);
                r.max(1.0 / r)
            };
            if off(b) < off(a) { b } else { a }
        }) {
            return vec![Self::Scaled {
                given: [h.sref, h.bref],
                model: [area, span],
                factor: wide,
            }];
        }
        let span = near(wide, 0.5, HALF).then_some(Self::HalfSpan { bref: h.bref, span });
        let area = near(large, 0.5, HALF).then_some(Self::HalfArea {
            sref: h.sref,
            area,
            surface,
        });
        area.into_iter().chain(span).collect()
    }

    /// The values it is about, in the file's order.
    #[must_use]
    pub fn values(&self) -> &'static [&'static str] {
        match self {
            Self::HalfSpan { .. } => &["Bref"],
            Self::HalfArea { .. } => &["Sref"],
            Self::Scaled { .. } => &["Sref", "Bref"],
            Self::Far { axis: 0, .. } => &["Xref"],
            Self::Far { axis: 1, .. } => &["Yref"],
            Self::Far { .. } => &["Zref"],
        }
    }
}

/// The reference point in the units of a model whose `Sref` and `Bref` are in
/// units `factor` times as large ([`ReferenceDoubt::Scaled`]), if it belongs
/// to those too (T4052): it lies outside the model by more than the model's
/// length in x as given, and has no doubt of its own once divided.
#[must_use]
pub fn point_in_units(file: &AvlFile, dir: &Path, factor: f64) -> Option<[f64; 3]> {
    let model = sides(file, dir)?;
    let length = model[0][1] - model[0][0];
    let point = file.header.xyz_ref;
    let out = |(x, [low, high]): (&f64, [f64; 2])| (low - x).max(x - high) > length;
    if !point.iter().zip(model).any(out) {
        return None;
    }
    let mut own = file.clone();
    own.header.xyz_ref = point.map(|x| x / factor);
    (ReferenceDoubt::of_point(&own, dir).is_empty()).then_some(own.header.xyz_ref)
}

/// From where to where a model goes in x, y and z: its surfaces
/// ([`surfaces_box`]) and its bodies, whose line is enough, images too.
fn sides(file: &AvlFile, dir: &Path) -> Option<[[f64; 2]; 3]> {
    let mut sides = surfaces_box(file)?;
    if file.bodies.is_empty() {
        return Some(sides);
    }
    let half = (file.header.iysym != 0).then_some(0.0);
    let shapes = volar_io::avl::read_body_shapes(file, dir);
    for (b, shape) in file.bodies.iter().zip(&shapes) {
        let BodyShape::Shape(c) = shape else {
            continue;
        };
        let [_, y, z] = b.translate;
        let image = b.y_duplicate.or(half).map_or(y, |plane| 2.0 * plane - y);
        for [x, _] in &c.points {
            let x = x * b.scale[0] + b.translate[0];
            take(&mut sides, [x, y, z]);
            take(&mut sides, [x, image, z]);
        }
    }
    Some(sides)
}

/// What [`size`] measures.
struct Size {
    /// From the surfaces' left end to the right one.
    span: f64,
    /// The largest surface's area seen from above, and its name.
    area: f64,
    surface: String,
    /// The area of all surfaces in that one's `COMPONENT`.
    joined: f64,
}

/// The size of a model's surfaces; images count, those of AVL's own plane of
/// symmetry in y too. `None` for a model without a span or an area.
fn size(file: &AvlFile) -> Option<Size> {
    let half = file.header.iysym != 0;
    let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut areas = Vec::with_capacity(file.surfaces.len());
    for s in &file.surfaces {
        let y = |k: usize| s.sections[k].xle[1] * s.scale[1] + s.translate[1];
        let mirror = s.y_duplicate.or(half.then_some(0.0));
        for k in 0..s.sections.len() {
            let places = [Some(y(k)), mirror.map(|at| 2.0 * at - y(k))];
            for y in places.into_iter().flatten() {
                (left, right) = (left.min(y), right.max(y));
            }
        }
        let panel = |k: usize| {
            let chords = s.sections[k - 1].chord + s.sections[k].chord;
            0.5 * chords * s.scale[0].abs() * (y(k) - y(k - 1)).abs()
        };
        let one: f64 = (1..s.sections.len()).map(panel).sum();
        areas.push(if mirror.is_some() { 2.0 * one } else { one });
    }
    let largest = (0..areas.len())
        .rev()
        .max_by(|&a, &b| areas[a].total_cmp(&areas[b]))?;
    let (span, area) = (right - left, areas[largest]);
    let component = file.surfaces[largest].component;
    let with = |k: &usize| file.surfaces[*k].component == component;
    let joined = match component {
        Some(_) => (0..areas.len()).filter(with).map(|k| areas[k]).sum(),
        None => area,
    };
    (span > 0.0 && area > 0.0).then(|| Size {
        span,
        area,
        surface: file.surfaces[largest].name.trim().to_string(),
        joined,
    })
}

impl fmt::Display for ReferenceDoubt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = volar_io::text::six_digits;
        match self {
            Self::HalfSpan { bref, span } => write!(
                f,
                "Bref is {}, half the span of the surfaces ({}): with half the span, every \
                 rolling and yawing moment coefficient comes out twice as large",
                n(*bref),
                n(*span)
            ),
            Self::HalfArea {
                sref,
                area,
                surface,
            } => write!(
                f,
                "Sref is {}, half the area of surface `{surface}` ({}, both sides): with half the \
                 area, every coefficient comes out twice as large",
                n(*sref),
                n(*area)
            ),
            Self::Scaled {
                given: [sref, bref],
                model: [area, span],
                factor,
            } => {
                let (size, than) = if *factor > 1.0 {
                    (*factor, "larger")
                } else {
                    (1.0 / factor, "smaller")
                };
                write!(
                    f,
                    "Sref {} and Bref {} belong to a wing {:.4} times {than} than the model's \
                     (area {}, span {}): are they in other units?",
                    n(*sref),
                    n(*bref),
                    size,
                    n(*area),
                    n(*span)
                )
            }
            Self::Far {
                axis,
                at,
                model: [low, high],
            } => {
                let (axis, sides) = [
                    ('X', ["ahead of", "behind"]),
                    ('Y', ["to the left of", "to the right of"]),
                    ('Z', ["below", "above"]),
                ][*axis];
                let (out, side) = if at < low {
                    (low - at, sides[0])
                } else {
                    (at - high, sides[1])
                };
                write!(
                    f,
                    "{axis}ref is {}, {} {side} the model ({} {} to {}), and every moment is \
                     about that point: is it in other units?",
                    n(*at),
                    n(out),
                    axis.to_ascii_lowercase(),
                    n(*low),
                    n(*high)
                )
            }
        }
    }
}
