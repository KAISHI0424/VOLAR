//! Every surface and body of a `.avl` file as named closed solids for STL
//! export (task T641), with their `YDUPLICATE` images, in AVL's order:
//! the surfaces in file order, each followed by its image, then the bodies
//! in file order, each followed by its image.
//!
//! A surface is lofted with [`crate::loft::wing_mesh`] (real airfoil
//! thickness), a body meshed around its source line with
//! [`crate::body_mesh::body_mesh`]. An image is its parent's mesh mirrored
//! ([`crate::loft::IndexedMesh::mirrored_y`], [`crate::loft::mirror_triangles_y`]),
//! named as AVL names it (`<name> (YDUP)`, cut at 40 bytes). A surface or
//! body that can't be meshed (a flat section, a body without a shape) is
//! listed in [`CaseSolids::skipped`] with the reason, its image with it.

use std::path::Path;

use volar_io::avl::AvlFile;
use volar_io::stl::Triangle;

use crate::body_mesh::body_mesh;
use crate::input::body_layout_or_words;
use crate::loft::{mirror_triangles_y, wing_mesh};
use crate::strips::image_surface_name;

/// What a solid is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolidKind {
    /// Surface `index` (0-based, in file order).
    Surface { index: usize },
    /// The `YDUPLICATE` image of surface `index`.
    SurfaceImage { index: usize },
    /// Body `index` (0-based, in file order).
    Body { index: usize },
    /// The `YDUPLICATE` image of body `index`.
    BodyImage { index: usize },
}

/// One closed solid.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedSolid {
    /// The name, as AVL names the surface or body (images included).
    pub name: String,
    /// Which surface or body it is.
    pub kind: SolidKind,
    /// Its closed, outward-facing triangles.
    pub triangles: Vec<Triangle>,
}

/// A solid's size (task T646): the library side of `volar stl --info`.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidInfo {
    /// Number of triangles.
    pub triangles: usize,
    /// Total area of the triangles.
    pub area: f64,
    /// Enclosed volume (divergence theorem), positive for a closed,
    /// outward-facing solid.
    pub volume: f64,
    /// The smallest and largest x, y and z of the corners; `None` with no
    /// triangles.
    pub bounds: Option<[[f64; 3]; 2]>,
    /// The shortest and longest edge of the triangles (T2983); `None` with
    /// no triangles.
    pub edges: Option<[f64; 2]>,
}

/// [`SolidInfo`] of a list of triangles. The volume is the sum over the
/// triangles of `a . (b x c) / 6`, the area the sum of `|(b - a) x (c - a)| / 2`.
pub fn solid_info(triangles: &[Triangle]) -> SolidInfo {
    let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let cross = |p: [f64; 3], q: [f64; 3]| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let (mut area, mut volume) = (0.0, 0.0);
    let mut bounds: Option<[[f64; 3]; 2]> = None;
    let mut edges: Option<[f64; 2]> = None;
    for t in triangles {
        let [a, b, c] = t.vertices;
        volume += dot(a, cross(b, c));
        let n = cross(sub(b, a), sub(c, a));
        area += 0.5 * dot(n, n).sqrt();
        for side in [sub(b, a), sub(c, b), sub(a, c)] {
            let length = dot(side, side).sqrt();
            let [short, long] = edges.get_or_insert([length, length]);
            *short = short.min(length);
            *long = long.max(length);
        }
        for p in [a, b, c] {
            let [lo, hi] = bounds.get_or_insert([p, p]);
            for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
                *l = l.min(v);
                *h = h.max(v);
            }
        }
    }
    SolidInfo {
        triangles: triangles.len(),
        area,
        volume: volume / 6.0,
        bounds,
        edges,
    }
}

impl NamedSolid {
    /// The solid's [`SolidInfo`].
    pub fn info(&self) -> SolidInfo {
        solid_info(&self.triangles)
    }
}

/// A solid name as an STL and OpenFOAM patch name (task T642): ASCII
/// letters, digits, `_`, `-` and `.` kept, every other character (blanks,
/// brackets, non-ASCII) made `_`, runs of `_` joined and `_` trimmed at
/// both ends; `solid` when nothing is left. `Wing (YDUP)` becomes
/// `Wing_YDUP`.
pub fn stl_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
            c
        } else {
            '_'
        };
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    let out = out.trim_matches('_');
    if out.is_empty() {
        "solid".to_string()
    } else {
        out.to_string()
    }
}

/// [`stl_name`] of each name, made unique in order: a name already used
/// gets `_2`, `_3`, ... (the first suffix not used yet).
pub fn unique_stl_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    names
        .into_iter()
        .map(|n| {
            let base = stl_name(n);
            let mut name = base.clone();
            let mut k = 2;
            while used.contains(&name) {
                name = format!("{base}_{k}");
                k += 1;
            }
            used.insert(name.clone());
            name
        })
        .collect()
}

impl CaseSolids {
    /// The solids as named STL solids ([`unique_stl_names`]), in order.
    pub fn stl_solids(&self) -> Vec<volar_io::stl::Solid> {
        unique_stl_names(self.solids.iter().map(|s| s.name.as_str()))
            .into_iter()
            .zip(&self.solids)
            .map(|(name, s)| volar_io::stl::Solid::new(name, s.triangles.clone()))
            .collect()
    }

    /// The whole case as one ASCII STL file, a named `solid` per surface,
    /// body and image ([`volar_io::stl::write_ascii`]; its numbers read back
    /// bit for bit).
    ///
    /// # Errors
    /// [`volar_io::stl::StlError::NotFinite`] for a NaN or infinite corner.
    pub fn ascii_stl(&self) -> Result<String, volar_io::stl::StlError> {
        volar_io::stl::write_ascii(&self.stl_solids())
    }

    /// The whole case as one Wavefront OBJ file (task T663): a group per
    /// solid, named as in [`CaseSolids::stl_solids`], with corners shared
    /// across the file ([`volar_io::obj::write_obj`]; its numbers read back
    /// bit for bit).
    ///
    /// # Errors
    /// [`volar_io::stl::StlError::NotFinite`] for a NaN or infinite corner.
    pub fn obj(&self) -> Result<String, volar_io::stl::StlError> {
        volar_io::obj::write_obj(&self.stl_solids())
    }

    /// The whole case as one VTK legacy PolyData file for ParaView (task
    /// T664): shared points and a per-cell `solid_id` in solid order, the
    /// STL names ([`CaseSolids::stl_solids`]) listed in the title line
    /// ([`volar_io::vtk::write_vtk`]; its numbers read back bit for bit).
    ///
    /// # Errors
    /// [`volar_io::stl::StlError::NotFinite`] for a NaN or infinite corner.
    pub fn vtk(&self) -> Result<String, volar_io::stl::StlError> {
        volar_io::vtk::write_vtk(&self.stl_solids())
    }
}

impl CaseSolids {
    /// The solids with every surface skipped for having no thickness
    /// replaced by its thin plate ([`crate::plate::plate_mesh`], task T661)
    /// and the plate's `YDUPLICATE` image, in AVL's order. Other skips stay;
    /// a surface whose plate fails stays skipped with the plate's reason.
    ///
    /// # Errors
    /// [`crate::plate::PlateError::Ratio`] or
    /// [`crate::plate::PlateError::ChordPoints`] for bad settings.
    pub fn with_plates(
        &self,
        file: &AvlFile,
        dir: &Path,
        latin1: bool,
        ratio: f64,
        chord_points: usize,
    ) -> Result<CaseSolids, crate::plate::PlateError> {
        use crate::plate::PlateError;
        if !(ratio.is_finite() && ratio > 0.0) {
            return Err(PlateError::Ratio(ratio));
        }
        if chord_points < 2 {
            return Err(PlateError::ChordPoints(chord_points));
        }
        Ok(self.with_flat_surfaces(file, dir, latin1, |s| {
            crate::plate::plate_mesh(s, dir, ratio, chord_points)
                .map_err(|e| format!("no plate: {e}"))
        }))
    }

    /// The solids with every surface skipped for having no thickness lofted
    /// with a NACA 4-digit thickness of `options.flat_thickness` of the
    /// chord on its flat sections
    /// ([`crate::section::SectionShape::with_flat_thickness`], task T2552)
    /// and the other `options`, with its `YDUPLICATE` image, in AVL's order.
    /// Solids already there and other skips stay; a surface that still can't
    /// be meshed stays skipped with the new reason. Without a
    /// `flat_thickness` nothing changes.
    ///
    /// # Errors
    /// [`crate::loft::MeshOptions::check`]'s errors.
    pub fn with_flat_thickness(
        &self,
        file: &AvlFile,
        dir: &Path,
        latin1: bool,
        options: &crate::loft::MeshOptions,
    ) -> Result<CaseSolids, crate::loft::WingMeshError> {
        options.check()?;
        if options.flat_thickness.is_none() {
            return Ok(self.clone());
        }
        Ok(self.with_flat_surfaces(file, dir, latin1, |s| {
            crate::loft::wing_mesh_opts(s, dir, options).map_err(|e| e.to_string())
        }))
    }

    /// The solids with every surface skipped for having no thickness
    /// replaced by its `mesh` and that mesh's `YDUPLICATE` image, in AVL's
    /// order; where `mesh` fails the surface stays skipped with its reason.
    fn with_flat_surfaces(
        &self,
        file: &AvlFile,
        dir: &Path,
        latin1: bool,
        mesh: impl Fn(&volar_io::avl::Surface) -> Result<crate::loft::IndexedMesh, String>,
    ) -> CaseSolids {
        let mut out = self.clone();
        out.skipped.clear();
        for sk in &self.skipped {
            let SolidKind::Surface { index } = sk.kind else {
                out.skipped.push(sk.clone());
                continue;
            };
            let s = &file.surfaces[index];
            let flat = matches!(
                wing_mesh(s, dir),
                Err(crate::loft::WingMeshError::Outline {
                    error: crate::outline::OutlineError::NoThickness,
                    ..
                })
            );
            if !flat {
                out.skipped.push(sk.clone());
                continue;
            }
            match mesh(s) {
                Ok(m) => {
                    // After every solid of an earlier surface.
                    let at = out
                        .solids
                        .iter()
                        .position(|n| match n.kind {
                            SolidKind::Surface { index: i }
                            | SolidKind::SurfaceImage { index: i } => i > index,
                            _ => true,
                        })
                        .unwrap_or(out.solids.len());
                    let mut new = vec![NamedSolid {
                        name: s.name.clone(),
                        kind: SolidKind::Surface { index },
                        triangles: m.stl_triangles(),
                    }];
                    if let Some(yd) = s.y_duplicate {
                        new.push(NamedSolid {
                            name: image_surface_name(&s.name, latin1),
                            kind: SolidKind::SurfaceImage { index },
                            triangles: m.mirrored_y(yd).stl_triangles(),
                        });
                    }
                    out.solids.splice(at..at, new);
                }
                Err(reason) => out.skipped.push(Skipped {
                    reason,
                    ..sk.clone()
                }),
            }
        }
        out
    }
}

/// Why [`CaseSolids::with_wing_options`] can't mesh the surfaces again
/// (task T2569).
#[derive(Debug, Clone, PartialEq)]
pub enum WingOptionsError {
    /// The options themselves are bad ([`crate::loft::MeshOptions::check`]).
    Options(crate::loft::WingMeshError),
    /// A surface's new mesh fails.
    Surface {
        /// The surface (0-based, in file order).
        index: usize,
        /// Its name in the `.avl` file.
        name: String,
        /// Why.
        error: crate::loft::WingMeshError,
    },
}

impl std::fmt::Display for WingOptionsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WingOptionsError::Options(e) => write!(f, "{e}"),
            WingOptionsError::Surface { name, error, .. } => {
                write!(f, "surface {}: {error}", name.trim())
            }
        }
    }
}

impl std::error::Error for WingOptionsError {}

impl CaseSolids {
    /// The solids with every surface (and its `YDUPLICATE` image) meshed
    /// again with blunt trailing edges of at most `fraction` chords closed
    /// ([`crate::loft::wing_mesh_sharp_te`], task T666). Bodies, skips and
    /// the order stay as they are, and so do plates
    /// ([`CaseSolids::with_plates`]).
    ///
    /// # Errors
    /// [`crate::loft::WingMeshError::SharpTe`] (as
    /// [`WingOptionsError::Options`]) for a bad fraction; a surface
    /// that meshed before always meshes again (the closed edge is checked).
    pub fn with_sharp_trailing_edges(
        &self,
        file: &AvlFile,
        dir: &Path,
        fraction: f64,
    ) -> Result<CaseSolids, WingOptionsError> {
        let options = crate::loft::MeshOptions {
            sharp_te: Some(fraction),
            ..Default::default()
        };
        self.with_wing_options(file, dir, &options)
    }

    /// The solids with every surface (and its `YDUPLICATE` image) meshed
    /// again as `options` say ([`crate::loft::wing_mesh_opts`]: chord
    /// points, sharp trailing edges, spanwise refinement; tasks T666, T667).
    /// Bodies, skips, the order and plates ([`CaseSolids::with_plates`])
    /// stay as they are.
    ///
    /// # Errors
    /// [`WingOptionsError::Options`] for bad options; the first surface
    /// whose new mesh fails (a resampled or closed outline that folds) as
    /// [`WingOptionsError::Surface`].
    pub fn with_wing_options(
        &self,
        file: &AvlFile,
        dir: &Path,
        options: &crate::loft::MeshOptions,
    ) -> Result<CaseSolids, WingOptionsError> {
        options.check().map_err(WingOptionsError::Options)?;
        let mut out = self.clone();
        let mut meshes = std::collections::HashMap::new();
        for s in &mut out.solids {
            let (index, image) = match s.kind {
                SolidKind::Surface { index } => (index, false),
                SolidKind::SurfaceImage { index } => (index, true),
                _ => continue,
            };
            let surface = &file.surfaces[index];
            let m = match meshes.get(&index) {
                Some(m) => m,
                None => {
                    let m = match crate::loft::wing_mesh_opts(surface, dir, options) {
                        Ok(m) => Some(m),
                        // A plate ([`CaseSolids::with_plates`]) is not a
                        // wing mesh: it stays.
                        Err(crate::loft::WingMeshError::Outline {
                            error: crate::outline::OutlineError::NoThickness,
                            ..
                        }) => None,
                        Err(error) => {
                            return Err(WingOptionsError::Surface {
                                index,
                                name: surface.name.clone(),
                                error,
                            });
                        }
                    };
                    meshes.entry(index).or_insert(m)
                }
            };
            let Some(m) = m else {
                continue;
            };
            s.triangles = match (image, surface.y_duplicate) {
                (true, Some(yd)) => m.mirrored_y(yd).stl_triangles(),
                _ => m.stl_triangles(),
            };
        }
        Ok(out)
    }
}

/// A surface solid and its image that touch on the `YDUPLICATE` plane
/// (task T644): the surface's root section lies on y = Ydup, so its tip cap
/// there and the image's coincide.
#[derive(Debug, Clone, PartialEq)]
pub struct TouchingPair {
    /// The surface (0-based, in file order).
    pub surface: usize,
    /// Index of the surface's solid in [`CaseSolids::solids`].
    pub parent: usize,
    /// Index of its image's solid.
    pub image: usize,
    /// The distinct corners both share on the plane.
    pub shared: usize,
    /// The parent's cap triangles on the plane (every corner on it).
    pub cap_triangles: usize,
}

/// Corners of `t` that lie on the plane y = `y` (bit for bit), as bits.
fn on_plane(t: &[Triangle], y: f64) -> std::collections::BTreeSet<[u64; 3]> {
    t.iter()
        .flat_map(|t| t.vertices)
        .filter(|p| p[1] == y)
        .map(|p| p.map(f64::to_bits))
        .collect()
}

/// The surface solids of `c` (from `file`) that touch their image: those
/// with a cap triangle on y = Ydup (all three corners on it) whose corners
/// on the plane are, bit for bit, the image's corners on the plane. A
/// corner at y = Ydup mirrors onto itself exactly (`-Ydup + 2 Ydup`).
pub fn touching_pairs(c: &CaseSolids, file: &AvlFile) -> Vec<TouchingPair> {
    let mut out = Vec::new();
    for (parent, s) in c.solids.iter().enumerate() {
        let SolidKind::Surface { index } = s.kind else {
            continue;
        };
        let Some(yd) = file.surfaces[index].y_duplicate else {
            continue;
        };
        let Some(image) = c
            .solids
            .iter()
            .position(|t| t.kind == SolidKind::SurfaceImage { index })
        else {
            continue;
        };
        let cap_triangles = s
            .triangles
            .iter()
            .filter(|t| t.vertices.iter().all(|p| p[1] == yd))
            .count();
        if cap_triangles == 0 {
            continue;
        }
        let shared = on_plane(&s.triangles, yd);
        if shared == on_plane(&c.solids[image].triangles, yd) {
            out.push(TouchingPair {
                surface: index,
                parent,
                image,
                shared: shared.len(),
                cap_triangles,
            });
        }
    }
    out
}

/// The touching pair `p` of `c` as one closed solid (task T645): the
/// parent's and the image's triangles without their caps on the plane
/// y = `y_dup`, so the root ring is shared and no internal wall is left
/// (which OpenFOAM's `snappyHexMesh` could not mesh). Named and kinded as
/// the parent.
pub fn merge_pair(c: &CaseSolids, p: &TouchingPair, y_dup: f64) -> NamedSolid {
    let off_cap = |t: &&Triangle| !t.vertices.iter().all(|q| q[1] == y_dup);
    let (s, im) = (&c.solids[p.parent], &c.solids[p.image]);
    NamedSolid {
        name: s.name.clone(),
        kind: s.kind,
        triangles: s
            .triangles
            .iter()
            .filter(off_cap)
            .chain(im.triangles.iter().filter(off_cap))
            .copied()
            .collect(),
    }
}

impl CaseSolids {
    /// The case with every touching pair ([`touching_pairs`]) merged into
    /// one solid ([`merge_pair`]) at the parent's place; the image's solid
    /// is dropped. Other solids and `skipped` are kept as they are.
    pub fn with_touching_pairs_merged(&self, file: &AvlFile) -> CaseSolids {
        let pairs = touching_pairs(self, file);
        let mut solids = Vec::with_capacity(self.solids.len());
        for (k, s) in self.solids.iter().enumerate() {
            if let Some(p) = pairs.iter().find(|p| p.parent == k) {
                let yd = file.surfaces[p.surface].y_duplicate.unwrap_or(0.0);
                solids.push(merge_pair(self, p, yd));
            } else if !pairs.iter().any(|p| p.image == k) {
                solids.push(s.clone());
            }
        }
        CaseSolids {
            solids,
            skipped: self.skipped.clone(),
        }
    }
}

/// What to say of a `surface` that can't be meshed (`error`) because some of
/// its sections, but not all, have no thickness (task T3333): the line of each,
/// and that an airfoil may be missing there. `None` when it is another error,
/// when none has a thickness, or when a section has no shape at all.
fn some_flat_sections(
    surface: &volar_io::avl::Surface,
    dir: &Path,
    error: &crate::loft::WingMeshError,
) -> Option<String> {
    let crate::loft::WingMeshError::Outline {
        error: crate::outline::OutlineError::NoThickness,
        ..
    } = error
    else {
        return None;
    };
    let mut flat = Vec::new();
    for section in &surface.sections {
        let shape = crate::section::solid_shape_or_words(section, dir).ok()?;
        if shape.has_no_thickness() {
            flat.push(section.line.to_string());
        }
    }
    let others = surface.sections.len() - flat.len();
    if others == 0 {
        return None;
    }
    let (sections, have) = match flat.len() {
        1 => ("section at line", "has"),
        _ => ("sections at lines", "have"),
    };
    let unlike = match others {
        1 => "other section",
        _ => "other sections",
    };
    let lines = volar_io::run::read::listed(flat.into_iter());
    Some(format!(
        "{sections} {lines} {have} no thickness, unlike the surface's {unlike} \
         (is an AFILE or NACA line missing?)"
    ))
}

/// A surface or body (with its image, if it has one) that could not be
/// meshed.
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    /// The surface or body, as in [`NamedSolid::kind`] (never an image).
    pub kind: SolidKind,
    /// Its name.
    pub name: String,
    /// Why.
    pub reason: String,
}

/// The solids of a file and what was skipped.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CaseSolids {
    /// The solids, in AVL's order.
    pub solids: Vec<NamedSolid>,
    /// The surfaces and bodies that could not be meshed, in the same order.
    pub skipped: Vec<Skipped>,
}

/// Why the bodies of a file could not be laid out at all.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutFailed(pub String);

impl std::fmt::Display for LayoutFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the bodies could not be laid out: {}", self.0)
    }
}

impl std::error::Error for LayoutFailed {}

/// Every surface and body of `file` (read from folder `dir`, which its
/// `AFILE` and `BFILE` names are relative to) as named solids, with
/// `body_points` points around each body ring. `latin1` says whether the
/// file was read as Latin-1 ([`volar_io::text::decode`]), which decides
/// where AVL cuts a long image name.
///
/// # Errors
/// [`LayoutFailed`] when the bodies can't be laid out as AVL lays them
/// out ([`crate::input::body_layout`]).
pub fn case_solids(
    file: &AvlFile,
    dir: &Path,
    latin1: bool,
    body_points: usize,
) -> Result<CaseSolids, LayoutFailed> {
    case_solids_with(file, dir, latin1, body_points, None)
}

/// [`case_solids`] with every body that has a shape (`BFILE`) meshed at
/// `body_stations` rings instead of AVL's `Nbody` nodes (task T662): the
/// rings sit at cosine-spaced fractions of the thread line's x range
/// ([`crate::loft::cosine_stations`]), dense at nose and tail, each placed
/// as AVL places a node ([`crate::body::body_nodes_at`]), and without
/// AVL's node limit. `None` gives [`case_solids`] exactly. A body with no
/// shape keeps AVL's nodes; fewer than 2 stations skip the body.
///
/// # Errors
/// As [`case_solids`].
pub fn case_solids_with(
    file: &AvlFile,
    dir: &Path,
    latin1: bool,
    body_points: usize,
    body_stations: Option<usize>,
) -> Result<CaseSolids, LayoutFailed> {
    let mut out = CaseSolids::default();
    for (index, s) in file.surfaces.iter().enumerate() {
        match wing_mesh(s, dir) {
            Ok(m) => {
                out.solids.push(NamedSolid {
                    name: s.name.clone(),
                    kind: SolidKind::Surface { index },
                    triangles: m.stl_triangles(),
                });
                if let Some(yd) = s.y_duplicate {
                    out.solids.push(NamedSolid {
                        name: image_surface_name(&s.name, latin1),
                        kind: SolidKind::SurfaceImage { index },
                        triangles: m.mirrored_y(yd).stl_triangles(),
                    });
                }
            }
            Err(e) => out.skipped.push(Skipped {
                kind: SolidKind::Surface { index },
                name: s.name.clone(),
                reason: some_flat_sections(s, dir, &e).unwrap_or_else(|| e.to_string()),
            }),
        }
    }
    let shapes = volar_io::avl::read_body_shapes(file, dir);
    let layout = body_layout_or_words(file, &shapes).map_err(LayoutFailed)?;
    // AVL's order: each body, then its image.
    let mut at = 0;
    for (index, b) in file.bodies.iter().enumerate() {
        let laid = &layout.bodies[at];
        let image = b.y_duplicate.map(|yd| (yd, &layout.bodies[at + 1]));
        at += 1 + usize::from(image.is_some());
        let mut nodes = &layout.nodes[laid.first_node..laid.first_node + laid.n_nodes];
        let resampled;
        if let Some(n) = body_stations
            && let volar_io::avl::BodyShape::Shape(c) = &shapes[index]
        {
            let (x, y): (Vec<f64>, Vec<f64>) = c.points.iter().map(|p| (p[0], p[1])).unzip();
            if let Ok(thread) = crate::airfoil::body_thread_line(&x, &y) {
                let fractions = if n >= 2 {
                    crate::loft::cosine_stations(n)
                } else {
                    vec![1.0; n]
                };
                resampled = crate::body::body_nodes_at(&thread, &fractions, b.scale, b.translate);
                nodes = &resampled;
            }
        }
        match body_mesh(nodes, body_points) {
            Ok(t) => {
                if let Some((yd, img)) = image {
                    let mirrored = mirror_triangles_y(&t, yd);
                    out.solids.push(NamedSolid {
                        name: laid.name.clone(),
                        kind: SolidKind::Body { index },
                        triangles: t,
                    });
                    out.solids.push(NamedSolid {
                        name: img.name.clone(),
                        kind: SolidKind::BodyImage { index },
                        triangles: mirrored,
                    });
                } else {
                    out.solids.push(NamedSolid {
                        name: laid.name.clone(),
                        kind: SolidKind::Body { index },
                        triangles: t,
                    });
                }
            }
            Err(e) => out.skipped.push(Skipped {
                kind: SolidKind::Body { index },
                name: laid.name.clone(),
                reason: e.to_string(),
            }),
        }
    }
    Ok(out)
}

/// Why a case's solids could not be scaled (task T647).
#[derive(Debug, Clone, PartialEq)]
pub enum ScaleError {
    /// The factor is zero, negative, infinite or NaN.
    BadFactor(f64),
    /// The `.mass` file could not be read: its path and the system's message.
    MassUnreadable {
        /// The path as given.
        path: String,
        /// The system's message.
        message: String,
    },
    /// The `.mass` file has no `Lunit` line, or its `Lunit` line names no unit.
    NoUnit {
        /// The path as given.
        path: String,
    },
    /// The `Lunit` unit is not one of m, cm, mm, ft, in.
    UnknownUnit {
        /// The path as given.
        path: String,
        /// The unit as written.
        unit: String,
    },
    /// A shift with a coordinate that is NaN or infinite (task T658).
    BadShift([f64; 3]),
    /// The `.mass` file's masses add up to zero, so it has no CG (T658).
    ZeroMass {
        /// The path as given.
        path: String,
    },
}

impl std::fmt::Display for ScaleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadFactor(k) => {
                write!(f, "the scale factor must be a positive number, not {k}")
            }
            Self::MassUnreadable { path, message } => {
                write!(f, "cannot read the mass file {path}: {message}")
            }
            Self::NoUnit { path } => write!(
                f,
                "{path}: Lunit names no length unit (write it like `Lunit = 0.0254 m`)"
            ),
            Self::UnknownUnit { path, unit } => write!(
                f,
                "{path}: unknown Lunit unit \"{unit}\" (known units: m, cm, mm, ft, in)"
            ),
            Self::BadShift(d) => write!(
                f,
                "the shift must be three finite numbers, not {} {} {}",
                d[0], d[1], d[2]
            ),
            Self::ZeroMass { path } => {
                write!(f, "{path}: the masses add up to zero, so there is no CG")
            }
        }
    }
}

impl std::error::Error for ScaleError {}

/// Metres in one `unit`: m, cm, mm, ft (0.3048 m) or in (0.0254 m), as
/// written (case matters: `M` is not metres). `None` for any other name.
pub fn metres_per_unit(unit: &str) -> Option<f64> {
    match unit {
        "m" => Some(1.0),
        "cm" => Some(0.01),
        "mm" => Some(0.001),
        "ft" => Some(0.3048),
        "in" => Some(0.0254),
        _ => None,
    }
}

/// Metres in one `.avl` length unit, from a `.mass` file's `Lunit`
/// (`Lunit = 0.0254 m` gives 0.0254; `Lunit = 2 ft` gives 2 x 0.3048).
/// `path` only names the file in the errors.
///
/// # Errors
/// [`ScaleError::NoUnit`] when the file sets no `Lunit` unit,
/// [`ScaleError::UnknownUnit`] for a unit [`metres_per_unit`] doesn't know,
/// and [`ScaleError::BadFactor`] when the result is not a positive number.
pub fn lunit_metres(mass: &volar_io::mass::MassFile, path: &str) -> Result<f64, ScaleError> {
    let unit = mass.length_unit.unit.as_str();
    // Without a Lunit line the unit is the placeholder "Lunit".
    if unit.is_empty() || unit == "Lunit" {
        return Err(ScaleError::NoUnit {
            path: path.to_string(),
        });
    }
    let per = metres_per_unit(unit).ok_or_else(|| ScaleError::UnknownUnit {
        path: path.to_string(),
        unit: unit.to_string(),
    })?;
    check_factor(mass.length_unit.value * per)
}

/// [`lunit_metres`] of the `.mass` file at `path`.
///
/// # Errors
/// [`ScaleError::MassUnreadable`] when the file can't be read, else as
/// [`lunit_metres`].
pub fn mass_file_metres(path: &Path) -> Result<f64, ScaleError> {
    let shown = path.display().to_string();
    let mass = volar_io::mass::read_mass_file(path).map_err(|e| ScaleError::MassUnreadable {
        path: shown.clone(),
        message: e.to_string(),
    })?;
    lunit_metres(&mass, &shown)
}

fn check_factor(k: f64) -> Result<f64, ScaleError> {
    if k.is_finite() && k > 0.0 {
        Ok(k)
    } else {
        Err(ScaleError::BadFactor(k))
    }
}

impl CaseSolids {
    /// Every solid with each coordinate multiplied by `k` (the skipped list
    /// unchanged). Names, order and triangle winding are kept.
    ///
    /// # Errors
    /// [`ScaleError::BadFactor`] unless `k` is a positive finite number.
    pub fn scaled(&self, k: f64) -> Result<CaseSolids, ScaleError> {
        let k = check_factor(k)?;
        let solids = self
            .solids
            .iter()
            .map(|s| NamedSolid {
                name: s.name.clone(),
                kind: s.kind,
                triangles: s
                    .triangles
                    .iter()
                    .map(|t| Triangle {
                        vertices: t.vertices.map(|p| p.map(|x| x * k)),
                    })
                    .collect(),
            })
            .collect();
        Ok(CaseSolids {
            solids,
            skipped: self.skipped.clone(),
        })
    }
}

/// The CG of a `.mass` file's items in `.avl` length units (task T658):
/// `sum m x / sum m` over the items in file order, the sums starting at
/// +0, as `MASGET` forms `XYZMASS0` before it multiplies by `Lunit`.
/// `path` only names the file in the error.
///
/// # Errors
/// [`ScaleError::ZeroMass`] when the masses add up to zero.
// Ported from AVL 3.52 amass.f: MASGET (CG sums, before the UNITL scaling)
pub fn mass_cg(mass: &volar_io::mass::MassFile, path: &str) -> Result<[f64; 3], ScaleError> {
    let sum_m = mass.items.iter().fold(0.0, |s, i| s + i.mass);
    if sum_m == 0.0 {
        return Err(ScaleError::ZeroMass {
            path: path.to_string(),
        });
    }
    let mut cg = [0.0; 3];
    for (k, c) in cg.iter_mut().enumerate() {
        let sum_mx = mass.items.iter().fold(0.0, |s, i| s + i.mass * i.xyz[k]);
        *c = sum_mx / sum_m;
    }
    Ok(cg)
}

/// [`mass_cg`] of the `.mass` file at `path`.
///
/// # Errors
/// [`ScaleError::MassUnreadable`] when the file can't be read or parsed,
/// else as [`mass_cg`].
pub fn mass_file_cg(path: &Path) -> Result<[f64; 3], ScaleError> {
    let shown = path.display().to_string();
    let mass = volar_io::mass::read_mass_file(path).map_err(|e| ScaleError::MassUnreadable {
        path: shown.clone(),
        message: e.to_string(),
    })?;
    mass_cg(&mass, &shown)
}

impl CaseSolids {
    /// The solids moved by `d`: every corner `p` becomes `p + d`, one
    /// rounding per coordinate (task T658). Use `-cg` from [`mass_cg`] to
    /// put the CG at the origin. Names, kinds, triangle order and the
    /// skipped list are kept.
    ///
    /// # Errors
    /// [`ScaleError::BadShift`] when a coordinate of `d` is NaN or infinite.
    pub fn translated(&self, d: [f64; 3]) -> Result<CaseSolids, ScaleError> {
        if !d.iter().all(|x| x.is_finite()) {
            return Err(ScaleError::BadShift(d));
        }
        let solids = self
            .solids
            .iter()
            .map(|s| NamedSolid {
                name: s.name.clone(),
                kind: s.kind,
                triangles: s
                    .triangles
                    .iter()
                    .map(|t| Triangle {
                        vertices: t.vertices.map(|p| [p[0] + d[0], p[1] + d[1], p[2] + d[2]]),
                    })
                    .collect(),
            })
            .collect();
        Ok(CaseSolids {
            solids,
            skipped: self.skipped.clone(),
        })
    }
}

/// Room for the solid list in a binary STL header: 80 bytes less
/// [`volar_io::stl::BINARY_HEADER_PREFIX`].
pub const BINARY_NAME_ROOM: usize = 80 - volar_io::stl::BINARY_HEADER_PREFIX.len();

/// The name a whole-case binary STL carries in its header (task T648):
/// the STL names joined by `,`, as many whole names as fit in
/// [`BINARY_NAME_ROOM`] bytes. When some don't fit, the list ends with
/// `+K`, the number of names left out (`Wing,Wing_YDUP,+3`); with no room
/// for even one name it is `+K` alone. `none` for an empty list.
pub fn binary_header_name(names: &[String]) -> String {
    if names.is_empty() {
        return "none".to_string();
    }
    let all = names.join(",");
    if all.len() <= BINARY_NAME_ROOM {
        return all;
    }
    // The most whole names that fit with the ",+K" tail.
    let mut best = format!("+{}", names.len());
    let mut text = String::new();
    for (i, n) in names.iter().enumerate() {
        if !text.is_empty() {
            text.push(',');
        }
        text.push_str(n);
        let candidate = format!("{text},+{}", names.len() - i - 1);
        if candidate.len() > BINARY_NAME_ROOM {
            break;
        }
        best = candidate;
    }
    best
}

impl CaseSolids {
    /// The whole case as one binary STL solid (the format holds one), every
    /// solid's triangles in order, with [`binary_header_name`] of the
    /// solids' STL names ([`CaseSolids::stl_solids`]) in the header.
    /// Coordinates are stored as `f32`: see [`CaseSolids::f32_rounded`] and
    /// [`CaseSolids::f32_collapsed`].
    ///
    /// # Errors
    /// [`volar_io::stl::StlError::NotFinite`] for a corner that is not a
    /// finite `f32`.
    pub fn binary_stl(&self) -> Result<Vec<u8>, volar_io::stl::StlError> {
        let solids = self.stl_solids();
        let names: Vec<String> = solids.iter().map(|s| s.name.clone()).collect();
        let triangles = solids.into_iter().flat_map(|s| s.triangles).collect();
        volar_io::stl::write_binary(&volar_io::stl::Solid::new(
            binary_header_name(&names),
            triangles,
        ))
    }

    /// The solids with every coordinate rounded to `f32` (as a binary STL
    /// stores it) and back.
    pub fn f32_rounded(&self) -> CaseSolids {
        let mut out = self.clone();
        for s in &mut out.solids {
            for t in &mut s.triangles {
                t.vertices = t.vertices.map(|p| p.map(|x| f64::from(x as f32)));
            }
        }
        out
    }

    /// The triangles (solid index, triangle index) that `f32` rounding
    /// collapses: two corners round to the same point, or all three to one
    /// line (a zero normal). An STL mesher sees a hole or a sliver there.
    pub fn f32_collapsed(&self) -> Vec<(usize, usize)> {
        let rounded = self.f32_rounded();
        let mut out = Vec::new();
        for (i, s) in rounded.solids.iter().enumerate() {
            for (j, t) in s.triangles.iter().enumerate() {
                let [a, b, c] = t.vertices;
                if a == b || b == c || a == c || t.normal() == [0.0; 3] {
                    out.push((i, j));
                }
            }
        }
        out
    }
}
