//! Sections without an airfoil on a surface that has cambered ones (task
//! T3631). AVL takes a flat plate there without a word, and the camber between
//! it and the next section fades away towards it, which is seldom meant.

use std::fmt;
use std::path::Path;

use volar_io::avl::{AvlFile, Section};

/// The least camber, a fraction of the chord, that counts: the coordinates of
/// a symmetric airfoil round to less.
pub const LEAST_CAMBER: f64 = 1e-3;

/// How the loader's warnings of an `AFILE` it could not read start; AVL then
/// takes the plate too, and says so.
const UNREAD: [&str; 2] = ["airfoil file not found: ", "bad quotes in file name: "];

/// The sections of one surface without `NACA`, `AIRFOIL` or `AFILE`, where
/// others of it have an airfoil with camber. Its text is the note of
/// `volar check` and the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BareSections {
    /// The surface, from 0 in the file's order.
    pub surface: usize,
    /// Its name.
    pub name: String,
    /// The line of each section's numbers, from 1 (at least one).
    pub lines: Vec<usize>,
}

impl BareSections {
    /// Those of a file that loads, whose airfoil files are in `dir`. A
    /// section whose airfoil can't be read is none of these: the loader
    /// warns of it.
    #[must_use]
    pub fn of(file: &AvlFile, dir: &Path) -> Vec<Self> {
        let unread = |section: &Section| {
            (file.warnings.iter()).any(|w| {
                let of_airfoil = UNREAD.iter().any(|words| w.message.starts_with(words));
                let sections = file.surfaces.iter().flat_map(|s| &s.sections);
                let before = sections.filter(|c| c.line < w.line).map(|c| c.line).max();
                of_airfoil && before == Some(section.line)
            })
        };
        let mut all = Vec::new();
        for (surface, s) in file.surfaces.iter().enumerate() {
            let bare = s
                .sections
                .iter()
                .filter(|c| c.airfoil.is_none() && !unread(c));
            let lines: Vec<usize> = bare.map(|c| c.line).collect();
            if lines.is_empty() {
                continue;
            }
            let mut given = s.sections.iter().filter(|c| c.airfoil.is_some());
            let cambered = given.any(|c| {
                let shape = crate::section::section_shape_or_words(c, dir);
                let camber = shape.ok().and_then(|s| s.largest_camber());
                camber.is_some_and(|[_, camber]| camber.abs() >= LEAST_CAMBER)
            });
            if cambered {
                all.push(Self {
                    surface,
                    name: s.name.clone(),
                    lines,
                });
            }
        }
        all
    }
}

impl fmt::Display for BareSections {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (sections, have) = match self.lines.len() {
            1 => ("the section at line", "has"),
            _ => ("the sections at lines", "have"),
        };
        let lines = volar_io::run::read::listed(self.lines.iter().map(ToString::to_string));
        write!(
            f,
            "surface `{}`: {sections} {lines} {have} no airfoil, though the surface has \
             cambered ones: AVL takes a flat plate there, and the camber fades away towards \
             it (is an AFILE or NACA line missing?)",
            self.name
        )
    }
}
