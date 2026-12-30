//! Lofting a wing surface into a closed triangle mesh, for STL export
//! (tasks T601-T604, split from T125).
//!
//! Each section's airfoil ([`SectionShape`], chord fractions in the
//! section's `(x, z)` plane) is placed in space as AVL places the section
//! ([`PlacedSection`]: leading edge, chord, incidence) into a [`Ring`] of
//! 3D points.
//!
//! The section plane stays parallel to AVL's x-z plane, as AVL's own
//! sections do (dihedral moves the leading edges, not the section planes),
//! unless the surface is steep somewhere (task T2562): in a fin, sections
//! parallel to the x-z plane would leave no volume between them. Every
//! section of such a surface stands across the surface instead
//! ([`steep_normals`]).

use crate::Vec3;
use crate::placement::PlacedSection;
use crate::section::SectionShape;
use volar_math::Portable;

/// A section's surface points in space, station by station from the
/// leading edge to the trailing edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Ring {
    /// Upper-surface points.
    pub upper: Vec<Vec3>,
    /// Lower-surface points.
    pub lower: Vec<Vec3>,
}

/// The point at chord fraction `x` and height `z` (in chords) of the
/// section `at`, turned by its incidence about the leading edge as AVL
/// turns the chord line (`CHCOS`, `CHSIN`: a positive incidence raises the
/// leading edge, so the trailing edge goes down):
///
/// `X = Xle + x CHCOS + z CHSIN`, `Y = Yle`, `Z = Zle - x CHSIN + z CHCOS`.
///
/// That is the section turned by its incidence and scaled by its chord. At
/// zero incidence it is AVL's thickness-node placement (`amake.f`:
/// `ZUPN1 = Zle + ZU*CHORD1`); AVL leaves those nodes unturned at other
/// incidences, which only its pressure output uses. A negative chord (a
/// negative x `SCALE`) turns the section half a turn, z included, as in AVL.
pub fn place_point(at: &PlacedSection, x: f64, z: f64) -> Vec3 {
    Vec3::new(
        at.le.x + x * at.chcos + z * at.chsin,
        at.le.y,
        at.le.z - x * at.chsin + z * at.chcos,
    )
}

/// [`place_point`] with the section standing in the plane of the x axis and
/// the unit vector `n` (square to x) instead of the x-z plane: the height
/// goes along `n`, and the incidence turns the section in that plane, about
/// the surface's own span line, as AVL's flow condition takes it.
/// `n = (0, 0, 1)` is [`place_point`].
pub fn place_point_across(at: &PlacedSection, x: f64, z: f64, n: Vec3) -> Vec3 {
    let up = z * at.chcos - x * at.chsin;
    Vec3::new(
        at.le.x + x * at.chcos + z * at.chsin,
        at.le.y + up * n.y,
        at.le.z + up * n.z,
    )
}

/// The smallest `|n_z|` of a surface normal `n` that is not steep: cos 45
/// degrees.
const STEEP: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// For a surface that is steep somewhere, the unit normal each section
/// stands along ([`place_point_across`]); `None` for any other surface, whose
/// sections stay parallel to the x-z plane (task T2562).
///
/// The normal is AVL's (`amake.f`: `ENSY = -DZ`, `ENSZ = DY` over their
/// length), from the leading edges of the section's neighbours in the y-z
/// plane. The surface is steep when a normal is more than 45 degrees from
/// vertical at some section. Then every section uses its normal, so that
/// both sides of a winglet or a duct join up. With `mirror` (`YDUPLICATE`),
/// a section on the mirror plane stays in it, so that it meets its image,
/// unless the surface itself stands on that plane. A section whose neighbours
/// share its y and z has no normal, and the surface counts as not steep.
pub fn steep_normals(placed: &[PlacedSection], mirror: Option<f64>) -> Option<Vec<Vec3>> {
    let last = placed.len().checked_sub(1)?;
    let mut normals = (0..=last)
        .map(|k| {
            let d = placed[(k + 1).min(last)].le - placed[k.saturating_sub(1)].le;
            let n = Vec3::new(0.0, -d.z, d.y).normalize_or_zero();
            (n != Vec3::ZERO).then_some(n)
        })
        .collect::<Option<Vec<_>>>()?;
    if normals.iter().all(|n| n.z.abs() >= STEEP) {
        return None;
    }
    for (n, at) in normals.iter_mut().zip(placed) {
        if mirror == Some(at.le.y) && n.z != 0.0 {
            *n = Vec3::new(0.0, 0.0, n.z.signum());
        }
    }
    Some(normals)
}

/// The ring of `shape` placed as `at`: every upper and lower point of the
/// shape through [`place_point`].
pub fn section_ring(shape: &SectionShape, at: &PlacedSection) -> Ring {
    let n = shape.stations();
    Ring {
        upper: (0..n)
            .map(|i| place_point(at, shape.x_upper[i], shape.z_upper[i]))
            .collect(),
        lower: (0..n)
            .map(|i| place_point(at, shape.x_lower[i], shape.z_lower[i]))
            .collect(),
    }
}

/// [`section_ring`] with the section standing along `n`
/// ([`place_point_across`]).
pub fn section_ring_across(shape: &SectionShape, at: &PlacedSection, n: Vec3) -> Ring {
    let side = |x: &[f64], z: &[f64]| -> Vec<Vec3> {
        x.iter()
            .zip(z)
            .map(|(&x, &z)| place_point_across(at, x, z, n))
            .collect()
    };
    Ring {
        upper: side(&shape.x_upper, &shape.z_upper),
        lower: side(&shape.x_lower, &shape.z_lower),
    }
}

/// The ring of a section whose thickness is not the file's but was added
/// (`shape` from [`SectionShape::with_flat_thickness`], task T2552). The
/// camber line, midway between the two surfaces, is placed as AVL places
/// the section ([`place_point`]); the thickness goes along the surface's
/// unit normal `n`, not along z, so that a fin is thick in y.
fn thickened_ring(shape: &SectionShape, at: &PlacedSection, n: Vec3) -> Ring {
    let e = crate::plate::chord_direction(at);
    let c = at.chord.abs();
    let side = |x: &[f64], z: &[f64]| -> Vec<Vec3> {
        (0..shape.stations())
            .map(|i| {
                let xc = 0.5 * (shape.x_upper[i] + shape.x_lower[i]);
                let zc = 0.5 * (shape.z_upper[i] + shape.z_lower[i]);
                place_point(at, xc, zc) + c * (x[i] - xc) * e + c * (z[i] - zc) * n
            })
            .collect()
    };
    Ring {
        upper: side(&shape.x_upper, &shape.z_upper),
        lower: side(&shape.x_lower, &shape.z_lower),
    }
}

/// Leading- and trailing-edge gaps up to this fraction of a ring's chord
/// are closed into one vertex by [`loft_rings`]. Sample airfoils (`d81.avl`)
/// end with gaps of about 1e-17 chords, rounding noise of the camber-line
/// extraction.
pub const EDGE_TOLERANCE: f64 = 1e-12;

/// A triangle mesh with shared vertices. Each triangle lists three vertex
/// indices, counter-clockwise seen from outside (its normal, by the
/// right-hand rule, points out).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IndexedMesh {
    /// The vertices.
    pub vertices: Vec<Vec3>,
    /// The triangles, as indices into `vertices`.
    pub triangles: Vec<[usize; 3]>,
}

impl IndexedMesh {
    /// Enclosed volume (divergence theorem), positive when the triangles
    /// face outward.
    pub fn volume(&self) -> f64 {
        self.triangles
            .iter()
            .map(|&[a, b, c]| {
                let (a, b, c) = (self.vertices[a], self.vertices[b], self.vertices[c]);
                a.dot(b.cross(c))
            })
            .sum::<f64>()
            / 6.0
    }

    /// The triangles as STL triangles (corners in order, so the STL
    /// normal points out), for [`volar_io::stl`] and
    /// [`crate::watertight::check`].
    pub fn stl_triangles(&self) -> Vec<volar_io::stl::Triangle> {
        self.triangles
            .iter()
            .map(|&[a, b, c]| {
                volar_io::stl::Triangle::new(
                    self.vertices[a].to_array(),
                    self.vertices[b].to_array(),
                    self.vertices[c].to_array(),
                )
            })
            .collect()
    }

    /// The `YDUPLICATE` image of this mesh about the plane y = `ydup`,
    /// placed as AVL places image surfaces and bodies (`SDUPL`, `BDUPL`:
    /// `-y + YOFF` with `YOFF = 2 Ydup`): x and z kept, y mirrored, and each
    /// triangle's last two corners swapped so it still faces outward.
    /// Vertex `i` of the image is the image of vertex `i`.
    // Ported from AVL 3.52 amake.f: SDUPL, BDUPL (YOFF = 2.0*YDUPL; -Y + YOFF)
    pub fn mirrored_y(&self, ydup: f64) -> IndexedMesh {
        IndexedMesh {
            vertices: self
                .vertices
                .iter()
                .map(|&v| crate::vec::mirror_y(v, ydup))
                .collect(),
            triangles: self.triangles.iter().map(|&[a, b, c]| [a, c, b]).collect(),
        }
    }

    /// Total surface area.
    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .map(|&[a, b, c]| {
                let (a, b, c) = (self.vertices[a], self.vertices[b], self.vertices[c]);
                0.5 * (b - a).cross(c - a).length()
            })
            .sum()
    }
}

/// A point's `YDUPLICATE` image about y = `ydup` ([`crate::vec::mirror_y`],
/// AVL's `-y + 2 Ydup`), as an array.
pub fn mirror_point_y(p: [f64; 3], ydup: f64) -> [f64; 3] {
    crate::vec::mirror_y(p.into(), ydup).to_array()
}

/// [`IndexedMesh::mirrored_y`] for STL triangles (a body mesh,
/// [`crate::body_mesh::body_mesh`]): every corner mirrored, the last two
/// corners swapped.
pub fn mirror_triangles_y(
    triangles: &[volar_io::stl::Triangle],
    ydup: f64,
) -> Vec<volar_io::stl::Triangle> {
    triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.vertices;
            volar_io::stl::Triangle::new(
                mirror_point_y(a, ydup),
                mirror_point_y(c, ydup),
                mirror_point_y(b, ydup),
            )
        })
        .collect()
}

/// Why rings can't be lofted.
#[derive(Debug, Clone, PartialEq)]
pub enum LoftError {
    /// Fewer than 2 rings.
    TooFewRings(usize),
    /// A ring with fewer than 2 stations, or upper and lower lists of
    /// different lengths.
    BadRing { ring: usize },
    /// Ring `ring` has a different number of stations than the first.
    StationMismatch {
        ring: usize,
        stations: usize,
        expected: usize,
    },
    /// The surfaces of ring `ring` touch at an interior station (or the
    /// ring is flat): the solid would pinch there.
    Pinched { ring: usize, station: usize },
}

impl std::fmt::Display for LoftError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoftError::TooFewRings(n) => write!(f, "{n} sections: lofting needs at least 2"),
            LoftError::BadRing { ring } => {
                write!(f, "section {} has a malformed outline", ring + 1)
            }
            LoftError::StationMismatch {
                ring,
                stations,
                expected,
            } => write!(
                f,
                "section {} has {stations} stations, the first has {expected}",
                ring + 1
            ),
            LoftError::Pinched { ring, station } => write!(
                f,
                "section {}: upper and lower surfaces touch at station {}",
                ring + 1,
                station + 1
            ),
        }
    }
}

impl std::error::Error for LoftError {}

/// The closed, outward-facing triangle mesh lofted through `rings` in
/// order: straight (ruled) between neighbouring rings, which is the
/// station-by-station linear blend of their shapes
/// ([`crate::blend::blend_sections`]), closed at both ends by a tip cap
/// that joins each station's upper and lower points.
///
/// Where a ring's upper and lower points coincide at the leading or
/// trailing edge, within [`EDGE_TOLERANCE`] of its chord (a sharp edge),
/// they are one vertex (the upper point); a blunt edge gets a
/// strip of its own. The tip caps are split at the stations, which keeps
/// them inside the outline for sections whose surfaces don't fold over
/// ([`crate::outline::closed_outline`] checks that). Triangles are turned
/// so the volume is positive, whatever the order of the rings.
///
/// # Errors
/// [`LoftError`] for fewer than 2 rings, malformed or mismatched rings and
/// rings whose surfaces touch between the edges.
pub fn loft_rings(rings: &[Ring]) -> Result<IndexedMesh, LoftError> {
    if rings.len() < 2 {
        return Err(LoftError::TooFewRings(rings.len()));
    }
    let n = rings[0].upper.len();
    let mut mesh = IndexedMesh::default();
    // ids[k] = (upper ids, lower ids) of ring k.
    let mut ids: Vec<(Vec<usize>, Vec<usize>)> = Vec::with_capacity(rings.len());
    for (k, r) in rings.iter().enumerate() {
        if r.upper.len() < 2 || r.lower.len() != r.upper.len() {
            return Err(LoftError::BadRing { ring: k });
        }
        if r.upper.len() != n {
            return Err(LoftError::StationMismatch {
                ring: k,
                stations: r.upper.len(),
                expected: n,
            });
        }
        if let Some(station) = (1..n - 1).find(|&i| r.upper[i] == r.lower[i]) {
            return Err(LoftError::Pinched { ring: k, station });
        }
        if n == 2 && r.upper[0] == r.lower[0] && r.upper[1] == r.lower[1] {
            return Err(LoftError::Pinched {
                ring: k,
                station: 0,
            });
        }
        let mut up = Vec::with_capacity(n);
        let mut lo = Vec::with_capacity(n);
        for &p in &r.upper {
            up.push(mesh.vertices.len());
            mesh.vertices.push(p);
        }
        // Edge points closer than EDGE_TOLERANCE of the chord are one
        // vertex (a sharp edge): a gap of rounding noise would leave a
        // sliver strip that single-precision STL flattens to zero area.
        let tol = EDGE_TOLERANCE * (r.upper[n - 1] - r.upper[0]).length();
        for (i, (&low, &upper_id)) in r.lower.iter().zip(&up).enumerate() {
            if (i == 0 || i == n - 1) && (low - r.upper[i]).length() <= tol {
                lo.push(upper_id);
            } else {
                lo.push(mesh.vertices.len());
                mesh.vertices.push(low);
            }
        }
        ids.push((up, lo));
    }
    let mut quad = |a: usize, b: usize, c: usize, d: usize| {
        for t in [[a, b, c], [a, c, d]] {
            if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                mesh.triangles.push(t);
            }
        }
    };
    for w in ids.windows(2) {
        let ((u0, l0), (u1, l1)) = (&w[0], &w[1]);
        for i in 0..n - 1 {
            quad(u0[i], u0[i + 1], u1[i + 1], u1[i]);
            quad(l0[i], l1[i], l1[i + 1], l0[i + 1]);
        }
        // Trailing and leading edges (dropped where both rings are sharp).
        quad(u1[n - 1], u0[n - 1], l0[n - 1], l1[n - 1]);
        quad(u0[0], u1[0], l1[0], l0[0]);
    }
    let (first, last) = (&ids[0], &ids[ids.len() - 1]);
    for i in 0..n - 1 {
        quad(first.0[i + 1], first.0[i], first.1[i], first.1[i + 1]);
        quad(last.0[i], last.0[i + 1], last.1[i + 1], last.1[i]);
    }
    if mesh.volume() < 0.0 {
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
    }
    Ok(mesh)
}

/// Why a surface has no closed wing mesh.
#[derive(Debug, Clone, PartialEq)]
pub enum WingMeshError {
    /// A section's airfoil could not be read into a shape.
    Shape {
        /// Section index in the surface (from 0).
        section: usize,
        /// The section's line in the `.avl` file.
        line: usize,
        /// Why, in the words of the `.avl` loader (T2811).
        message: String,
    },
    /// A section's shape has no closed outline (flat, crossed, pinched or
    /// folded).
    Outline {
        /// Section index in the surface (from 0).
        section: usize,
        /// The section's line in the `.avl` file.
        line: usize,
        /// Why.
        error: crate::outline::OutlineError,
    },
    /// A section to be given a thickness ([`MeshOptions::flat_thickness`])
    /// has no direction for it: every leading edge lies on its chord line.
    NoSpan {
        /// Section index in the surface (from 0).
        section: usize,
        /// The section's line in the `.avl` file.
        line: usize,
    },
    /// The rings could not be lofted.
    Loft(LoftError),
    /// [`wing_mesh_with`] was asked for fewer than 2 chordwise points.
    ChordPoints(usize),
    /// [`wing_mesh_sharp_te`] was given a fraction that is not a finite
    /// number from 0 up.
    SharpTe(f64),
    /// [`MeshOptions::max_aspect`] is not a positive finite number.
    MaxAspect(f64),
    /// [`MeshOptions::flat_thickness`] is not a number above 0 and at most 1.
    FlatThickness(f64),
}

impl std::fmt::Display for WingMeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WingMeshError::Shape { line, message, .. } => {
                write!(f, "section at line {line}: {message}")
            }
            WingMeshError::Outline { line, error, .. } => {
                write!(f, "section at line {line}: {error}")
            }
            WingMeshError::NoSpan { line, .. } => write!(
                f,
                "section at line {line}: the leading edges have no span direction off the chord"
            ),
            WingMeshError::Loft(e) => write!(f, "{e}"),
            WingMeshError::ChordPoints(n) => {
                write!(f, "{n} chordwise points: a wing mesh needs at least 2")
            }
            WingMeshError::MaxAspect(x) => {
                write!(f, "panel aspect limit {x} must be a positive finite number")
            }
            WingMeshError::FlatThickness(x) => write!(
                f,
                "flat section thickness {x} must be a number above 0 and at most 1"
            ),
            WingMeshError::SharpTe(x) => write!(
                f,
                "sharp trailing edge fraction {x} must be a finite number from 0 up"
            ),
        }
    }
}

impl std::error::Error for WingMeshError {}

/// The closed triangle mesh of one surface of an `.avl` file read from
/// folder `dir` (for `AFILE`s): every section's airfoil
/// ([`crate::section::section_shape`]) placed as AVL places it
/// ([`crate::placement::surface_intervals`]: `SCALE`, `TRANSLATE`, `ANGLE`,
/// leading edge, chord and incidence) and lofted with [`loft_rings`]. The
/// surface itself only: a `YDUPLICATE` image is not included.
///
/// # Errors
/// [`WingMeshError`] when a section has no shape or no closed outline (for
/// example AVL's default flat section), or the rings can't be lofted.
pub fn wing_mesh(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
) -> Result<IndexedMesh, WingMeshError> {
    wing_mesh_stations(surface, dir, None)
}

/// [`wing_mesh`] with every section's outline resampled to `chord_points`
/// stations ([`resample_shape`], cosine spacing), so every ring has the same
/// chordwise resolution whatever the airfoils' own station counts (task
/// T643, the library side of `volar stl --chord-points`).
///
/// # Errors
/// [`WingMeshError::ChordPoints`] for fewer than 2 points, else as
/// [`wing_mesh`] (the resampled outline is checked too).
pub fn wing_mesh_with(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    chord_points: usize,
) -> Result<IndexedMesh, WingMeshError> {
    if chord_points < 2 {
        return Err(WingMeshError::ChordPoints(chord_points));
    }
    wing_mesh_stations(surface, dir, Some(chord_points))
}

/// `shape` with a blunt trailing edge closed (task T666): when the gap
/// between its last upper and last lower outline points is at most
/// `fraction` of the chord (the outline's chord fractions), both become
/// their midpoint, so [`loft_rings`] makes a sharp edge there. A wider gap,
/// or an already sharp edge, is left as it is (the same shape, bit for bit).
pub fn sharpen_trailing_edge(shape: &SectionShape, fraction: f64) -> SectionShape {
    let mut out = shape.clone();
    let n = shape.stations();
    if n == 0 {
        return out;
    }
    let (xu, zu) = (shape.x_upper[n - 1], shape.z_upper[n - 1]);
    let (xl, zl) = (shape.x_lower[n - 1], shape.z_lower[n - 1]);
    let gap = (xu - xl).phypot(zu - zl);
    if gap > 0.0 && gap <= fraction {
        let (xm, zm) = (0.5 * (xu + xl), 0.5 * (zu + zl));
        out.x_upper[n - 1] = xm;
        out.x_lower[n - 1] = xm;
        out.z_upper[n - 1] = zm;
        out.z_lower[n - 1] = zm;
    }
    out
}

/// [`wing_mesh`] (or [`wing_mesh_with`] when `chord_points` is given) with
/// every section's blunt trailing edge of at most `sharp_te` chords closed
/// ([`sharpen_trailing_edge`], task T666): the thin trailing-edge strip,
/// whose triangles are slivers on thin airfoils, goes away.
///
/// # Errors
/// As [`wing_mesh_with`], and [`WingMeshError::SharpTe`] for a fraction
/// that is not a finite number from 0 up.
pub fn wing_mesh_sharp_te(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    chord_points: Option<usize>,
    sharp_te: f64,
) -> Result<IndexedMesh, WingMeshError> {
    if !(sharp_te.is_finite() && sharp_te >= 0.0) {
        return Err(WingMeshError::SharpTe(sharp_te));
    }
    if let Some(n) = chord_points
        && n < 2
    {
        return Err(WingMeshError::ChordPoints(n));
    }
    let options = MeshOptions {
        chord_points,
        sharp_te: Some(sharp_te),
        ..MeshOptions::default()
    };
    wing_mesh_options(surface, dir, &options)
}

fn wing_mesh_stations(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    chord_points: Option<usize>,
) -> Result<IndexedMesh, WingMeshError> {
    let options = MeshOptions {
        chord_points,
        ..MeshOptions::default()
    };
    wing_mesh_options(surface, dir, &options)
}

/// The most rings [`refine_rings`] inserts in one interval.
pub const MAX_INSERTED_RINGS: usize = 1000;

/// `rings` with rings inserted between neighbours (task T667) so that no
/// panel is much longer spanwise than it is wide: an interval whose longest
/// point-to-point distance is `L`, and whose shortest chordwise segment (on
/// either ring) is `w`, is cut into `m = ceil(L / (max_aspect w))` equal
/// steps (at most [`MAX_INSERTED_RINGS`] + 1). Each inserted point is
/// `p0 + (j / m) (p1 - p0)`, on the straight line [`loft_rings`] already
/// runs between the two rings' points, so the surface stays the same
/// except for the split of non-planar quads into triangles. The original
/// rings are kept bit for bit.
pub fn refine_rings(rings: &[Ring], max_aspect: f64) -> Vec<Ring> {
    let mut out = Vec::with_capacity(rings.len());
    let shortest = |r: &Ring| -> f64 {
        [&r.upper, &r.lower]
            .iter()
            .flat_map(|side| side.windows(2).map(|w| (w[1] - w[0]).length()))
            .filter(|&d| d > 0.0)
            .fold(f64::INFINITY, f64::min)
    };
    for (k, r) in rings.iter().enumerate() {
        out.push(r.clone());
        let Some(next) = rings.get(k + 1) else {
            break;
        };
        if r.upper.len() != next.upper.len() || r.lower.len() != next.lower.len() {
            continue; // loft_rings reports the mismatch.
        }
        let long = r
            .upper
            .iter()
            .zip(&next.upper)
            .chain(r.lower.iter().zip(&next.lower))
            .map(|(a, b)| (*b - *a).length())
            .fold(0.0, f64::max);
        let w = shortest(r).min(shortest(next));
        if !(w.is_finite() && w > 0.0) {
            continue;
        }
        let steps = (long / (max_aspect * w)).ceil();
        let m = if steps.is_finite() && steps > 1.0 {
            (steps as usize).min(MAX_INSERTED_RINGS + 1)
        } else {
            1
        };
        for j in 1..m {
            let t = j as f64 / m as f64;
            let lerp = |a: &[Vec3], b: &[Vec3]| -> Vec<Vec3> {
                a.iter().zip(b).map(|(&p, &q)| p + t * (q - p)).collect()
            };
            out.push(Ring {
                upper: lerp(&r.upper, &next.upper),
                lower: lerp(&r.lower, &next.lower),
            });
        }
    }
    out
}

/// How [`wing_mesh_opts`] builds a wing mesh. The default is
/// [`wing_mesh`]'s.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MeshOptions {
    /// Resample every section to this many chordwise points
    /// ([`wing_mesh_with`]).
    pub chord_points: Option<usize>,
    /// Close blunt trailing edges up to this fraction of the chord
    /// ([`wing_mesh_sharp_te`]).
    pub sharp_te: Option<f64>,
    /// Insert rings so panels are at most about this many times longer
    /// spanwise than wide ([`refine_rings`]).
    pub max_aspect: Option<f64>,
    /// Give sections with no thickness a NACA 4-digit one of this fraction
    /// of the chord ([`SectionShape::with_flat_thickness`], task T2552).
    /// `None`: a surface with such a section has no mesh.
    pub flat_thickness: Option<f64>,
}

impl MeshOptions {
    /// Whether the options can be used.
    ///
    /// # Errors
    /// [`WingMeshError::ChordPoints`] for fewer than 2 points,
    /// [`WingMeshError::SharpTe`] for a fraction that is not a finite number
    /// from 0 up, [`WingMeshError::MaxAspect`] for an aspect limit that is
    /// not a positive finite number, [`WingMeshError::FlatThickness`] for a
    /// thickness that is not above 0 and at most 1 (checked in that order).
    pub fn check(&self) -> Result<(), WingMeshError> {
        if let Some(n) = self.chord_points
            && n < 2
        {
            return Err(WingMeshError::ChordPoints(n));
        }
        if let Some(f) = self.sharp_te
            && !(f.is_finite() && f >= 0.0)
        {
            return Err(WingMeshError::SharpTe(f));
        }
        if let Some(k) = self.max_aspect
            && !(k.is_finite() && k > 0.0)
        {
            return Err(WingMeshError::MaxAspect(k));
        }
        if let Some(t) = self.flat_thickness
            && !(t > 0.0 && t <= 1.0)
        {
            return Err(WingMeshError::FlatThickness(t));
        }
        Ok(())
    }
}

/// The default `max_aspect` for refined meshes: with 1 % sharp trailing
/// edges, every sample solid's smallest angle is then above 0.5 degrees.
pub const DEFAULT_MAX_ASPECT: f64 = 50.0;

/// The wing mesh of `surface` built as `options` say (tasks T643, T666,
/// T667, T2552).
///
/// # Errors
/// [`WingMeshError::ChordPoints`], [`WingMeshError::SharpTe`],
/// [`WingMeshError::MaxAspect`] or [`WingMeshError::FlatThickness`] for bad
/// options, else as [`wing_mesh`].
pub fn wing_mesh_opts(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    options: &MeshOptions,
) -> Result<IndexedMesh, WingMeshError> {
    options.check()?;
    wing_mesh_options(surface, dir, options)
}

fn wing_mesh_options(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    options: &MeshOptions,
) -> Result<IndexedMesh, WingMeshError> {
    let mut rings: Vec<Ring> = section_rings(surface, dir, options)?
        .into_iter()
        .map(|(ring, _)| ring)
        .collect();
    if let Some(k) = options.max_aspect {
        rings = refine_rings(&rings, k);
    }
    loft_rings(&rings).map_err(WingMeshError::Loft)
}

/// The sections of `surface` as [`wing_mesh_opts`] lofts them, before it adds
/// rings between them: each one's ring with its stations along the chord.
fn section_rings(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    options: &MeshOptions,
) -> Result<Vec<(Ring, Vec<f64>)>, WingMeshError> {
    let &MeshOptions {
        chord_points,
        sharp_te,
        max_aspect: _,
        flat_thickness,
    } = options;
    let intervals = crate::placement::surface_intervals(surface);
    let placed: Vec<_> = intervals
        .iter()
        .map(|i| i.left)
        .chain(intervals.last().map(|i| i.right))
        .collect();
    let steep = steep_normals(&placed, surface.y_duplicate);
    // The normals of the sections, for those given a thickness (T2552).
    let normals = match flat_thickness {
        Some(_) => crate::plate::section_normals(&placed),
        None => Vec::new(),
    };
    let mut rings = Vec::with_capacity(surface.sections.len());
    for (k, sec) in surface.sections.iter().enumerate() {
        let shape = crate::section::solid_shape_or_words(sec, dir).map_err(|message| {
            WingMeshError::Shape {
                section: k,
                line: sec.line,
                message,
            }
        })?;
        let thickened = flat_thickness
            .filter(|_| shape.has_no_thickness())
            .map(|t| shape.with_flat_thickness(t));
        let was_flat = thickened.is_some();
        let shape = thickened.unwrap_or(shape);
        let outline_error = |error| WingMeshError::Outline {
            section: k,
            line: sec.line,
            error,
        };
        crate::outline::closed_outline(&shape).map_err(outline_error)?;
        let shape = match chord_points {
            Some(n) => {
                let r = resample_shape(&shape, n);
                crate::outline::closed_outline(&r).map_err(outline_error)?;
                r
            }
            None => shape,
        };
        let shape = match sharp_te {
            Some(f) => {
                let sharp = sharpen_trailing_edge(&shape, f);
                crate::outline::closed_outline(&sharp).map_err(outline_error)?;
                sharp
            }
            None => shape,
        };
        let Some(&at) = placed.get(k) else {
            return Err(WingMeshError::Loft(LoftError::TooFewRings(1)));
        };
        if let Some(n) = &steep {
            rings.push((section_ring_across(&shape, &at, n[k]), shape.x));
            continue;
        }
        if !was_flat {
            rings.push((section_ring(&shape, &at), shape.x));
            continue;
        }
        let Some(&Some(mut n)) = normals.get(k) else {
            return Err(WingMeshError::NoSpan {
                section: k,
                line: sec.line,
            });
        };
        // A root section on the mirror plane stays on it, so that it still
        // meets its image's, unless the surface stands on that plane.
        if surface.y_duplicate == Some(at.le.y) {
            let on_plane = Vec3::new(n.x, 0.0, n.z).normalize_or_zero();
            if on_plane != Vec3::ZERO {
                n = on_plane;
            }
        }
        rings.push((thickened_ring(&shape, &at, n), shape.x));
    }
    Ok(rings)
}

/// How much of the chord from the leading edge counts as the nose in
/// [`coarsest_nose`].
pub const NOSE: f64 = 0.01;

/// The section of `surface` whose nose the mesh of [`wing_mesh_opts`] draws
/// with the longest edge (T3120), as its number (from 0) and that edge's
/// length in the file's units: of the edges along the section, above and
/// below, those that begin within the first [`NOSE`] of the chord. So a
/// section of a few points counts with its whole first facet. A wing's shortest
/// edge does not show it: that is the one across a blunt trailing edge. The
/// first of equally coarse sections; `None` where the surface has no mesh.
pub fn coarsest_nose(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    options: &MeshOptions,
) -> Option<(usize, f64)> {
    options.check().ok()?;
    let rings = section_rings(surface, dir, options).ok()?;
    let mut coarsest: Option<(usize, f64)> = None;
    for (k, (ring, x)) in rings.iter().enumerate() {
        let (first, last) = (*x.first()?, *x.last()?);
        let nose = first + NOSE * (last - first);
        let edges = x.partition_point(|x| *x < nose).min(x.len() - 1);
        for side in [&ring.upper, &ring.lower] {
            for ends in side.windows(2).take(edges) {
                let length = (ends[1] - ends[0]).length();
                if coarsest.is_none_or(|(_, longest)| length > longest) {
                    coarsest = Some((k, length));
                }
            }
        }
    }
    coarsest
}

/// The section of `surface` with the least largest thickness, as its number
/// (from 0) and that thickness in the file's units: its share of the chord
/// ([`SectionShape::largest_thickness`]) times the placed chord (task T2976).
/// A section without thickness counts with `flat_thickness`, as
/// [`MeshOptions::flat_thickness`] gives it one, else as 0. The first of
/// equally thin sections; `None` for a surface with fewer than two sections
/// or a section without a shape, which has no mesh.
///
/// Only the sections are looked at: between two of them the wing is their
/// straight blend, which can be thinner than both where their airfoils are
/// thickest at different places along the chord.
pub fn thinnest_section(
    surface: &volar_io::avl::Surface,
    dir: &std::path::Path,
    flat_thickness: Option<f64>,
) -> Option<(usize, f64)> {
    let intervals = crate::placement::surface_intervals(surface);
    let placed = (intervals.iter().map(|i| i.left)).chain(intervals.last().map(|i| i.right));
    let mut thinnest: Option<(usize, f64)> = None;
    for (k, (section, at)) in surface.sections.iter().zip(placed).enumerate() {
        let shape = crate::section::solid_shape_or_words(section, dir).ok()?;
        let share = match shape.largest_thickness() {
            Some([_, t]) => t,
            None => flat_thickness.unwrap_or(0.0),
        };
        let t = share * at.chord.abs();
        if thinnest.is_none_or(|(_, least)| t < least) {
            thinnest = Some((k, t));
        }
    }
    thinnest
}

/// Cosine-spaced chord fractions `0.5 (1 - cos(pi j / (n - 1)))`, `j = 0..n`:
/// exactly 0 first and exactly 1 last, dense at both edges. `n >= 2`.
pub fn cosine_stations(n: usize) -> Vec<f64> {
    let last = n - 1;
    (0..n)
        .map(|j| {
            if j == 0 {
                0.0
            } else if j == last {
                1.0
            } else {
                0.5 * (1.0 - (std::f64::consts::PI * j as f64 / last as f64).pcos())
            }
        })
        .collect()
}

/// `shape` at `n` cosine-spaced stations ([`cosine_stations`], `n >= 2`):
/// every per-station value (outline points, slope, thickness) interpolated
/// linearly in the shape's own stations [`SectionShape::x`]. The first and
/// last stations keep the shape's own first and last values bit for bit, so
/// sharp and blunt edges stay as they are. Where the shape repeats a
/// station (a jump), a target before it interpolates towards the first
/// value and a target on or after it starts from the last.
pub fn resample_shape(shape: &SectionShape, n: usize) -> SectionShape {
    let xs = &shape.x;
    let m = xs.len();
    let (x0, x1) = (xs[0], xs[m - 1]);
    let targets: Vec<f64> = cosine_stations(n)
        .iter()
        .enumerate()
        .map(|(j, &t)| {
            if j == 0 {
                x0
            } else if j == n - 1 {
                x1
            } else {
                x0 + t * (x1 - x0)
            }
        })
        .collect();
    // For each target: (segment start i, weight w) with value = v[i] + w (v[i+1] - v[i]).
    let at: Vec<(usize, f64)> = targets
        .iter()
        .enumerate()
        .map(|(j, &t)| {
            if j == 0 {
                (0, 0.0)
            } else if j == n - 1 {
                (m - 1, 0.0)
            } else {
                let i = xs[..m - 1].partition_point(|&x| x <= t).saturating_sub(1);
                let i = i.min(m - 2);
                let h = xs[i + 1] - xs[i];
                (i, if h > 0.0 { (t - xs[i]) / h } else { 0.0 })
            }
        })
        .collect();
    let f = |v: &[f64]| -> Vec<f64> {
        at.iter()
            .map(|&(i, w)| {
                if w == 0.0 {
                    v[i]
                } else {
                    v[i] + w * (v[i + 1] - v[i])
                }
            })
            .collect()
    };
    SectionShape {
        kind: shape.kind,
        x: targets.clone(),
        slope: f(&shape.slope),
        thickness: f(&shape.thickness),
        x_lower: f(&shape.x_lower),
        z_lower: f(&shape.z_lower),
        x_upper: f(&shape.x_upper),
        z_upper: f(&shape.z_upper),
    }
}
