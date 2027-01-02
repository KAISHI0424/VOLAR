//! Surfaces on one side of the airplane only, without a mirror image (task
//! T4047). A forgotten `YDUPLICATE` leaves half a wing, and AVL says nothing.

use std::fmt;

use volar_io::avl::{AvlFile, Surface};

/// A surface whose sections are all on one side of the plane y = 0 (or in it,
/// not all), without `YDUPLICATE` and without a surface across from it. Its
/// text is the note of `volar check` and the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct LoneHalf {
    /// The surface, from 0 in the file's order.
    pub surface: usize,
    /// Its name.
    pub name: String,
    /// The least and the largest y of its sections, as the surface's `SCALE`
    /// and `TRANSLATE` place them.
    pub y: [f64; 2],
}

impl LoneHalf {
    /// Those of a file. None with AVL's own plane of symmetry in y (`iYsym`),
    /// which mirrors every surface.
    #[must_use]
    pub fn of(file: &AvlFile) -> Vec<Self> {
        if file.header.iysym != 0 {
            return Vec::new();
        }
        let halves: Vec<(usize, [f64; 2])> = (file.surfaces.iter().enumerate())
            .filter_map(|(k, s)| Some((k, one_side(s)?)))
            .collect();
        let alone = |&&(_, [from, to]): &&(usize, [f64; 2])| {
            // A surface across from it, also one of several panels: one whose
            // mirror image shares a part of its span, or its one place.
            !halves.iter().any(|&(_, [a, b])| {
                let (low, high) = (from.max(-b), to.min(-a));
                low < high || (low == high && (from == to || a == b))
            })
        };
        (halves.iter().filter(alone))
            .map(|&(surface, y)| Self {
                surface,
                name: file.surfaces[surface].name.clone(),
                y,
            })
            .collect()
    }

    /// Whether it is the right half (y above 0).
    #[must_use]
    pub fn right(&self) -> bool {
        self.y[1] > 0.0
    }
}

/// The least and the largest y of a surface without an image that is on one
/// side only.
fn one_side(s: &Surface) -> Option<[f64; 2]> {
    if s.y_duplicate.is_some() || s.sections.is_empty() {
        return None;
    }
    let places = (s.sections.iter()).map(|c| c.xle[1] * s.scale[1] + s.translate[1]);
    let [from, to] = places.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], y| {
        [a.min(y), b.max(y)]
    });
    let one = (from >= 0.0 && to > 0.0) || (to <= 0.0 && from < 0.0);
    one.then_some([from, to])
}

impl fmt::Display for LoneHalf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [from, to] = self.y.map(volar_io::text::six_digits);
        let place = if from == to {
            format!("y {from}")
        } else {
            format!("y {from} to {to}")
        };
        write!(
            f,
            "surface `{}` is on the {} side only ({place}), with no surface across from it (is a \
             YDUPLICATE missing, or iYsym 1?)",
            self.name,
            if self.right() { "right" } else { "left" },
        )
    }
}
