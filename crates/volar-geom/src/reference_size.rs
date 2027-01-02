//! Reference values that belong to half the wing or to a wing of another size
//! (task T4049). AVL divides every coefficient by them and says nothing.

use std::fmt;

use volar_io::avl::AvlFile;

/// How near a ratio must be to one half.
const HALF: f64 = 0.02;

/// How near the areas' ratio must be to the square of the spans' where both
/// values belong to another size: a wing's own Sref may leave out a part.
const SCALE: f64 = 0.25;

/// The ratios of the spans from which on it is another size. A foot, the
/// unit nearest to another one, is 3.28 to the meter.
const OTHER_SIZE: f64 = 2.5;

/// What may be wrong with `Sref` and `Bref`. Its text is the note of `volar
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
}

impl ReferenceDoubt {
    /// Those of a file: none, one, or both halves.
    #[must_use]
    pub fn of(file: &AvlFile) -> Vec<Self> {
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
        }
    }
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
        }
    }
}
