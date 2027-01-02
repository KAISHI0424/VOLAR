//! Surfaces in the airplane's plane of symmetry whose sections are cambered or
//! set at an angle (task T4046). They give a symmetric airplane a side force
//! and a yawing moment without sideslip, and AVL says nothing.

use std::fmt;
use std::path::Path;

use volar_io::avl::{AvlFile, Surface};

use crate::bare_sections::LEAST_CAMBER;

/// A section of a [`TurnedFin`] that is cambered or set at an angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnedSection {
    /// The line of its numbers, from 1.
    pub line: usize,
    /// Its airfoil's largest camber, a fraction of the chord, below 0 to the
    /// other side; 0 under [`LEAST_CAMBER`] and without an airfoil.
    pub camber: f64,
    /// Its angle in degrees, its own and the surface's `ANGLE`.
    pub angle: f64,
}

/// A surface in the plane of symmetry with sections that are cambered or set
/// at an angle, in a file with surfaces off that plane. Its text is the note of
/// `volar check` and the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnedFin {
    /// The surface, from 0 in the file's order.
    pub surface: usize,
    /// Its name.
    pub name: String,
    /// Those sections (at least one).
    pub sections: Vec<TurnedSection>,
}

impl TurnedFin {
    /// Those of a file that loads, whose airfoil files are in `dir`. None
    /// with AVL's own plane of symmetry in y (`iYsym`), where the file is half
    /// an airplane, nor for a surface whose loads don't count (`NOLOAD`).
    #[must_use]
    pub fn of(file: &AvlFile, dir: &Path) -> Vec<Self> {
        if file.header.iysym != 0 || file.surfaces.iter().all(in_plane) {
            return Vec::new();
        }
        let of = |(surface, s): (usize, &Surface)| {
            let sections: Vec<_> = (s.sections.iter())
                .map(|c| {
                    let shape = crate::section::solid_shape(c, dir);
                    let camber = shape.ok().and_then(|s| s.largest_camber());
                    let camber = camber.map_or(0.0, |[_, camber]| camber);
                    TurnedSection {
                        line: c.line,
                        camber: if camber.abs() < LEAST_CAMBER {
                            0.0
                        } else {
                            camber
                        },
                        angle: c.ainc_deg + s.angle_deg,
                    }
                })
                .filter(|c| c.camber != 0.0 || c.angle != 0.0)
                .collect();
            let name = s.name.clone();
            (in_plane(s) && s.load && !sections.is_empty()).then_some(Self {
                surface,
                name,
                sections,
            })
        };
        file.surfaces.iter().enumerate().filter_map(of).collect()
    }
}

/// Whether `s` has no mirror image and every section at y 0.
fn in_plane(s: &Surface) -> bool {
    let flat = |y: f64| y * s.scale[1] + s.translate[1] == 0.0;
    s.y_duplicate.is_none() && s.sections.iter().all(|c| flat(c.xle[1]))
}

impl fmt::Display for TurnedFin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // What is so, on which lines, and the largest.
        let part = |what: &str, value: fn(&TurnedSection) -> f64, size: fn(f64) -> String| {
            let some = self.sections.iter().filter(|c| value(c) != 0.0);
            let lines: Vec<String> = some.map(|c| c.line.to_string()).collect();
            let most = (self.sections.iter()).fold(0.0, |m: f64, c| m.max(value(c).abs()));
            let (word, up_to) = match lines.len() {
                0 => return None,
                1 => ("line", ""),
                _ => ("lines", "up to "),
            };
            let lines = volar_io::run::read::listed(lines.into_iter());
            Some(format!("{what} ({word} {lines}: {up_to}{})", size(most)))
        };
        let camber = part(
            "cambered",
            |c| c.camber,
            |most| format!("{:.2} % of the chord", 100.0 * most),
        );
        let angle = part(
            "set at an angle",
            |c| c.angle,
            |most| format!("{} deg", volar_io::text::six_digits(most)),
        );
        let parts: Vec<String> = [camber, angle].into_iter().flatten().collect();
        write!(
            f,
            "surface `{}` lies in the plane of symmetry, but it is {}: it pushes the airplane \
             sideways and yaws it without sideslip",
            self.name,
            parts.join(" and ")
        )
    }
}
