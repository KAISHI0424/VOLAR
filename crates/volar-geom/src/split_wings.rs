//! Surfaces that meet at their ends but have different components (T3964, a
//! VOLAR addition).
//!
//! AVL smooths a vortex seen from another `COMPONENT` over a core of twice its
//! strip's width by default (`CORE`), so that a wing's wake does no harm where
//! it passes near a tail's control points. Between the panels of one wing, a
//! wing and its winglet or the two parts of a T-tail that takes away much of
//! the flow they give each other: AVL's manual has them share a component. A
//! `SURFACE` without a `COMPONENT` line gets one of its own.

use crate::Vec3;
use crate::mesh::Mesh;
use std::path::Path;
use volar_io::avl::{AvlFile, VortexCore};

/// How near two ends must lie, over the narrower strip there.
const APART: f64 = 1e-3;

/// Surfaces that meet at their ends but stand in different components
/// ([`Mesh::split_wings`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitWing {
    /// The surfaces, by their index in [`Mesh::surfaces`].
    pub surfaces: Vec<usize>,
    /// Their names.
    pub names: Vec<String>,
    /// Their components.
    pub components: Vec<i32>,
}

impl SplitWing {
    /// The component that joins them: the first one's.
    #[must_use]
    pub fn advised(&self) -> i32 {
        self.components[0]
    }

    /// Those of `file`, read from the folder `dir` ([`Mesh::split_wings`]);
    /// none for a model that can't be meshed.
    #[must_use]
    pub fn of(file: &AvlFile, dir: &Path, latin1: bool) -> Vec<Self> {
        let all = crate::strips::avl_surfaces(file);
        if all.iter().all(|s| s.component == all[0].component) {
            return Vec::new();
        }
        let mesh = Mesh::from_avl(file, dir, latin1);
        mesh.map_or(Vec::new(), |m| m.split_wings(file.header.core_used()))
    }

    /// Those of the `.avl` file at `path`, for a sweep's model (T3969); none
    /// for a file that can't be read.
    #[must_use]
    pub fn read(path: &Path) -> Vec<Self> {
        let dir = path.parent().unwrap_or(Path::new(""));
        let Ok(bytes) = std::fs::read(path) else {
            return Vec::new();
        };
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let file = crate::input::load_avl_bytes(&bytes, dir);
        file.map_or(Vec::new(), |f| Self::of(&f, dir, latin1))
    }

    /// Their names as `a, b and c`.
    #[must_use]
    pub fn listed(&self) -> String {
        list(self.names.iter().cloned())
    }
}

/// `a, b and c`.
fn list(of: impl Iterator<Item = String>) -> String {
    let all: Vec<String> = of.collect();
    match all.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => all.concat(),
    }
}

impl std::fmt::Display for SplitWing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} meet at their ends but stand in components {}, so AVL's vortex cores weaken what \
             they do to each other there; `COMPONENT` {} in each joins them",
            self.listed(),
            list(self.components.iter().map(ToString::to_string)),
            self.advised()
        )
    }
}

/// Strips that differ by more than this in width where two surfaces meet are
/// told of (T3968): cosine spacing, the closest to even of AVL's that narrow the
/// strips towards an end, already has neighbours three times as wide as each
/// other.
const UNEVEN: f64 = 3.0 * (1.0 + 1e-9);

/// An end of a surface.
struct End {
    /// Its leading edge.
    edge: Vec3,
    chord: f64,
    /// Width of the strip there.
    width: f64,
    /// Unit vector in the y-z plane from the end into the surface.
    inward: [f64; 2],
}

impl End {
    /// Whether the two ends touch: one place in y and z, chords that overlap.
    fn touches(&self, b: &End) -> bool {
        let near = APART * self.width.min(b.width);
        (self.edge.y - b.edge.y).abs() <= near
            && (self.edge.z - b.edge.z).abs() <= near
            && self.edge.x < b.edge.x + b.chord
            && b.edge.x < self.edge.x + self.chord
    }

    /// Cosine of the angle between the surfaces: -1 for one that goes
    /// straight on, 1 for two that lie on each other.
    fn cosine(&self, b: &End) -> f64 {
        self.inward[0] * b.inward[0] + self.inward[1] * b.inward[1]
    }
}

/// An end of a surface: the surface's place in a list and which end, 0 or 1.
type Place = (usize, usize);

/// The pairs of `own` that meet, each by the two ends where they do.
fn joints(own: &[(usize, [End; 2])]) -> Vec<(Place, Place)> {
    let mut out = Vec::new();
    for (i, (_, a)) in own.iter().enumerate() {
        for (j, (_, b)) in own.iter().enumerate().skip(i + 1) {
            let at = [(0, 0), (0, 1), (1, 0), (1, 1)]
                .into_iter()
                .find(|&(p, q)| {
                    let most = if (p, q) == (0, 0) { -0.5 } else { 0.5 };
                    a[p].touches(&b[q]) && a[p].cosine(&b[q]) < most
                });
            out.extend(at.map(|(p, q)| ((i, p), (j, q))));
        }
    }
    out
}

/// Two surfaces that meet at their ends with strips of very different width
/// there ([`Mesh::uneven_joints`], T3968).
#[derive(Debug, Clone, PartialEq)]
pub struct UnevenJoint {
    /// Their places among the mesh's surfaces, the one with the narrow strips
    /// first.
    pub surfaces: [usize; 2],
    /// Their names.
    pub names: [String; 2],
    /// The width of the strip of each at the joint.
    pub widths: [f64; 2],
    /// How many strips (`Nspan`) the one with the wide strips needs for them to
    /// be no wider at the joint than the other's (T3973), its `Sspace` kept.
    ///
    /// `None` where its `SURFACE` line doesn't set its strips, so that each
    /// section has its own, and where the model would pass one of AVL's limits.
    pub strips: Option<i32>,
}

impl std::fmt::Display for UnevenJoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [fine, wide] = &self.names;
        let [a, b] = self.widths;
        let digits = volar_io::text::six_digits;
        let more = match self.strips {
            Some(n) => format!("`Nspan` {n}"),
            None => "more strips".to_string(),
        };
        write!(
            f,
            "the strips of {wide} are {:.1} times as wide as those of {fine} where the two meet \
             ({} and {}), which puts the load beside the joint off; {more} on {wide}, or a \
             spacing that narrows them there, evens them",
            b / a,
            digits(b),
            digits(a)
        )
    }
}

impl Mesh {
    /// The groups of the file's own surfaces that meet at their ends and have
    /// different components, where the core factors `core` are not zero: a tip
    /// at another's end (a wing in panels, a winglet, a T-tail), or two roots
    /// whose surfaces go on from each other (a wing's halves). Two surfaces
    /// that leave the joint the same way, within 60 degrees, lie beside each
    /// other instead.
    #[must_use]
    pub fn split_wings(&self, core: VortexCore) -> Vec<SplitWing> {
        if core.chord_factor <= 0.0 && core.width_factor <= 0.0 {
            return Vec::new();
        }
        let own = self.own_ends();
        // Which group each belongs to, by the first surface of it.
        let mut group: Vec<usize> = (0..own.len()).collect();
        for ((i, _), (j, _)) in joints(&own) {
            let (to, from) = (group[i].min(group[j]), group[i].max(group[j]));
            group
                .iter_mut()
                .filter(|g| **g == from)
                .for_each(|g| *g = to);
        }
        let of = |first: usize| {
            let surfaces: Vec<usize> = (own.iter().zip(&group))
                .filter(|(_, g)| **g == first)
                .map(|((k, _), _)| *k)
                .collect();
            let at = || surfaces.iter().map(|&k| &self.surfaces[k]);
            let components: Vec<i32> = at().map(|s| s.component).collect();
            components
                .iter()
                .any(|c| *c != components[0])
                .then(|| SplitWing {
                    names: at()
                        .map(|s| s.name.trim_end_matches(' ').to_string())
                        .collect(),
                    components,
                    surfaces: surfaces.clone(),
                })
        };
        (0..own.len())
            .filter(|&i| group[i] == i)
            .filter_map(of)
            .collect()
    }

    /// The two ends of each of the file's own surfaces that has strips.
    fn own_ends(&self) -> Vec<(usize, [End; 2])> {
        let ends = |k: usize| {
            let strips = &self.strips[self.surface_strips(k)];
            let (a, b) = (&strips[0], &strips[strips.len() - 1]);
            let end = |edge: Vec3, chord: f64, width: f64, other: Vec3| {
                let inward = [(other.y - edge.y) / width, (other.z - edge.z) / width];
                End {
                    edge,
                    chord,
                    width,
                    inward,
                }
            };
            [
                end(a.le_left, a.chord_left, a.width, a.le_right),
                end(b.le_right, b.chord_right, b.width, b.le_left),
            ]
        };
        (0..self.surfaces.len())
            .filter(|&k| !self.surfaces[k].reflected && !self.surface_strips(k).is_empty())
            .map(|k| (k, ends(k)))
            .collect()
    }

    /// Each pair of the file's own surfaces that meet at their ends, as
    /// [`Self::split_wings`] takes them whatever their components are, whose
    /// strips there differ in width by more than three times. The mesh is that
    /// of `file`, from the folder `dir`.
    #[must_use]
    pub fn uneven_joints(&self, file: &AvlFile, dir: &Path) -> Vec<UnevenJoint> {
        let own = self.own_ends();
        let of = |((i, p), (j, q)): (Place, Place)| {
            let (a, b) = (own[i].1[p].width, own[j].1[q].width);
            let (fine, (wide, end)) = if a <= b { (i, (j, q)) } else { (j, (i, p)) };
            (a.max(b) > UNEVEN * a.min(b)).then(|| UnevenJoint {
                surfaces: [own[fine].0, own[wide].0],
                names: [fine, wide].map(|k| {
                    let name = &self.surfaces[own[k].0].name;
                    name.trim_end_matches(' ').to_string()
                }),
                widths: [a.min(b), a.max(b)],
                strips: self.evened(file, dir, own[wide].0, end, a.min(b)),
            })
        };
        joints(&own).into_iter().filter_map(of).collect()
    }

    /// The lowest `Nspan` of surface `k` for which its strip at the end `end`
    /// is no wider than `width` ([`UnevenJoint::strips`]).
    fn evened(&self, file: &AvlFile, dir: &Path, k: usize, end: usize, width: f64) -> Option<i32> {
        let own = crate::strips::avl_surfaces(file).get(k)?.surface;
        let now = file.surfaces[own].span.as_ref()?.n_span;
        let with = |file: &AvlFile, own: usize, n: i32| {
            let mut file = file.clone();
            let span = file.surfaces[own].span.as_mut();
            span.into_iter().for_each(|s| s.n_span = n);
            file
        };
        // The surface alone, bare: what else there is has no say in its strips.
        let mut bare = file.clone();
        bare.bodies.clear();
        bare.surfaces = vec![file.surfaces[own].clone()];
        let s = &mut bare.surfaces[0];
        let sides = if s.y_duplicate.take().is_some() { 2 } else { 1 };
        s.n_chord = 1;
        s.sections.iter_mut().for_each(|c| c.airfoil = None);
        let even = |n: &i32| {
            Mesh::from_avl(&with(&bare, 0, *n), dir, false).is_ok_and(|mesh| {
                let own = mesh.own_ends();
                own[0].1[end].width <= width * (1.0 + 1e-9)
            })
        };
        // As many as AVL has room for.
        let others = self.strips.len() - sides * self.surface_strips(k).len();
        let most = crate::input::NSMAX.saturating_sub(others) / sides;
        let most = i32::try_from(most).unwrap_or(i32::MAX);
        let n = (now > 0).then(|| (now + 1..=most).find(even))??;
        let fixed = with(file, own, n);
        let uses = crate::input::limit_uses(&fixed, dir)?;
        let fits = crate::input::check_array_limits(&fixed).is_ok();
        (fits && uses.iter().all(|u| u.used <= u.limit)).then_some(n)
    }
}
