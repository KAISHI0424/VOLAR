//! The 3D geometry (T512): the `volar/geometry` request's answer, the points
//! the extension's 3D view draws for an `.avl` file.
//!
//! It is built from the vortex-lattice mesh (`volar_geom::mesh::Mesh`, the
//! same data as the geometry JSON of `volar_geom::json`), and draws what
//! AVL's own geometry plot draws (`aplotvl.f`):
//!
//! - each strip as a flat quad from its leading edge back along x by its
//!   chord, at both edges: `RLE1`, `RLE2`, `RLE2 + CHORD2 x`, `RLE1 + CHORD1 x`
//!   (AVL's chord lines);
//! - each vortex element as a quad between its chordwise edges, at the
//!   chord fractions `XPT` that `MAKESURF` places them at (recovered from
//!   `DXV` and `CHORDV`), across the strip like the chord lines;
//! - the bound legs and control points (`RC`);
//! - each body's source line with its radii (`RL`, `RADL`).
//!
//! Surfaces and bodies carry `source`, the 0-based index of the `SURFACE` or
//! `BODY` in the file (the model tree's order), and `image` for a
//! `YDUPLICATE` copy, so a tree selection can be shown on both. The shape is
//! documented in `docs/vscode-model.md`.

use std::path::Path;

use serde_json::{Value, json};
use volar_geom::Vec3;
use volar_geom::mesh::{Mesh, Strip, VortexElement};

/// The method name of the request.
pub const METHOD: &str = "volar/geometry";

/// The request for the numbers of AVL's other geometry plot items (T2847).
pub const ITEMS_METHOD: &str = "volar/geometryItems";

/// The version of the JSON shape; bumped on any incompatible change.
pub const SCHEMA_VERSION: u32 = 1;

fn p(v: Vec3) -> Value {
    json!([v.x, v.y, v.z])
}

fn ahead(v: Vec3, dx: f64) -> Vec3 {
    Vec3::new(v.x + dx, v.y, v.z)
}

/// A strip's corners: leading edge left and right, trailing edge right and
/// left (AVL's flat chord lines).
pub fn strip_corners(s: &Strip) -> [Vec3; 4] {
    [
        s.le_left,
        s.le_right,
        ahead(s.le_right, s.chord_right),
        ahead(s.le_left, s.chord_left),
    ]
}

/// The corners of a strip's vortex elements, in the order of
/// [`strip_corners`]. AVL's element edges sit at chord fractions `XPT`
/// (0 at the leading edge, 1 at the trailing edge, `aplotvl.f` and
/// `MAKESURF`), and each element's chord is `DXV = (XPT(k+1) - XPT(k)) *
/// CHORDV`; the fractions are summed back from `DXV / CHORDV`, with the last
/// edge at exactly 1. Each edge runs straight across the strip at that
/// fraction of the left and right chords.
pub fn panel_corners(s: &Strip, vortices: &[VortexElement]) -> Vec<[Vec3; 4]> {
    let mut out = Vec::with_capacity(vortices.len());
    let mut f0 = 0.0;
    for (k, v) in vortices.iter().enumerate() {
        let f1 = if k + 1 == vortices.len() {
            1.0
        } else if v.strip_chord == 0.0 {
            f0
        } else {
            f0 + v.dx / v.strip_chord
        };
        out.push([
            ahead(s.le_left, f0 * s.chord_left),
            ahead(s.le_right, f0 * s.chord_right),
            ahead(s.le_right, f1 * s.chord_right),
            ahead(s.le_left, f1 * s.chord_left),
        ]);
        f0 = f1;
    }
    out
}

/// For each mesh body, the file body it comes from and whether it is a
/// `YDUPLICATE` image (images follow their body); `None` when the mesh and
/// the file disagree.
fn body_sources(mesh: &Mesh, file: &volar_io::avl::AvlFile) -> Option<Vec<(usize, bool)>> {
    let mut out = Vec::with_capacity(mesh.bodies.len());
    let mut next = 0;
    for b in &mesh.bodies {
        let image = match out.last() {
            Some(&(k, false)) => {
                let f: &volar_io::avl::Body = &file.bodies[k];
                f.y_duplicate.is_some()
            }
            _ => false,
        };
        if image {
            let &(k, _) = out.last()?;
            out.push((k, true));
        } else {
            if next >= file.bodies.len() || file.bodies[next].name.trim_end() != b.name.trim_end() {
                return None;
            }
            out.push((next, false));
            next += 1;
        }
    }
    (next == file.bodies.len()).then_some(out)
}

/// The file and its mesh, or why they don't load.
fn loaded(text: &str, path: Option<&Path>) -> Result<(volar_io::avl::AvlFile, Mesh), String> {
    let dir = path.and_then(Path::parent).unwrap_or(Path::new(""));
    let bytes = crate::diagnostics::load_bytes(text, path);
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).map_err(|e| e.to_string())?;
    let mesh = Mesh::from_avl(&file, dir, latin1).map_err(|e| e.to_string())?;
    Ok((file, mesh))
}

/// The geometry of an `.avl` file's text at `path` (if it has one on disk).
pub fn avl_geometry(text: &str, path: Option<&Path>) -> Value {
    let error = |message: String| {
        json!({
            "schema": SCHEMA_VERSION,
            "status": "error",
            "error": message,
            "surfaces": [],
            "bodies": [],
            "bounds": null,
        })
    };
    match loaded(text, path) {
        Ok((file, mesh)) => {
            let dir = path.and_then(Path::parent).unwrap_or(Path::new(""));
            let mut drawn = geometry_json(&mesh, &file);
            // T4048: the notes on a surface and its image, as in the tree.
            let doubts = crate::lone_halves::surface_doubts(&file, dir);
            for s in drawn["surfaces"].as_array_mut().into_iter().flatten() {
                let source = s["source"].as_u64().map(|k| k as usize);
                let own = source.and_then(|k| doubts.get(k));
                if let Some(own) = own.filter(|d| !d.is_empty()) {
                    s["doubts"] = own.clone().into();
                }
            }
            drawn
        }
        Err(e) => error(e),
    }
}

/// AVL's geometry limits: the corners of the box around every strip's left
/// edge (leading and trailing end) and each body's first and last node; -1
/// to 1 without either.
// Ported from AVL 3.52 limits.f: GLIMS (without the projection and the survey points)
pub fn limits(mesh: &Mesh) -> (Vec3, Vec3) {
    let edges = mesh
        .strips
        .iter()
        .flat_map(|s| [s.le_left, ahead(s.le_left, s.chord_left)]);
    let ends = mesh.bodies.iter().flat_map(|b| {
        let nodes = &mesh.body_nodes[b.first_node..b.first_node + b.n_nodes];
        [nodes.first(), nodes.last()].into_iter().flatten()
    });
    edges
        .chain(ends.map(|n| n.point))
        .fold(None, |at: Option<(Vec3, Vec3)>, v| {
            Some(at.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))))
        })
        .unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)))
}

/// T2847: what AVL's geometry plot draws besides the panels (`aplotvl.f`
/// PLOTGEOM's switches), as the numbers its lines are made of, for the 3D
/// view's Show menu. The surfaces and vortex elements are in the order of
/// [`avl_geometry`]'s.
pub fn avl_geometry_items(text: &str, path: Option<&Path>) -> Value {
    match loaded(text, path) {
        Ok((file, mesh)) => items_json(&mesh, &file),
        Err(e) => json!({
            "schema": SCHEMA_VERSION,
            "status": "error",
            "error": e,
            "reference": null,
            "limits": null,
            "controls": [],
            "surfaces": [],
        }),
    }
}

/// The geometry items' JSON of a mesh built from `file`.
pub fn items_json(mesh: &Mesh, file: &volar_io::avl::AvlFile) -> Value {
    let (lo, hi) = limits(mesh);
    let surfaces: Vec<Value> = (0..mesh.surfaces.len())
        .map(|n| {
            let strips = &mesh.strips[mesh.surface_strips(n)];
            let vs = &mesh.vortices[mesh.surface_vortices(n)];
            // The camber line's slope: PLOTGEOM's mean of the normals' x
            // components at the control point and the bound leg.
            let slope = |c: Vec3, v: Vec3| 0.5 * (c.x + v.x);
            let deflected: Vec<Value> = (0..mesh.n_controls)
                .filter(|&k| {
                    vs.iter().any(|v| {
                        v.normal_control_d[k] != Vec3::ZERO || v.normal_vortex_d[k] != Vec3::ZERO
                    })
                })
                .map(|k| {
                    json!({
                        "control": k,
                        "normals": vs.iter().map(|v| p(v.normal_control_d[k])).collect::<Vec<_>>(),
                        "slopes": vs.iter()
                            .map(|v| slope(v.normal_control_d[k], v.normal_vortex_d[k]))
                            .collect::<Vec<_>>(),
                    })
                })
                .collect();
            json!({
                "wake": mesh.surfaces[n].sheds_wake,
                "leadingEdges": strips.iter().map(|s| p(s.le)).collect::<Vec<_>>(),
                "chords": strips.iter().map(|s| s.chord).collect::<Vec<_>>(),
                "stripNormals": strips.iter()
                    .map(|s| json!([s.trefftz_normal_y, s.trefftz_normal_z]))
                    .collect::<Vec<_>>(),
                "legCentres": vs.iter().map(|v| p(v.center)).collect::<Vec<_>>(),
                "normals": vs.iter().map(|v| p(v.normal_control)).collect::<Vec<_>>(),
                "lengths": vs.iter().map(|v| v.dx).collect::<Vec<_>>(),
                "slopes": vs.iter()
                    .map(|v| slope(v.normal_control, v.normal_vortex))
                    .collect::<Vec<_>>(),
                "deflected": deflected,
            })
        })
        .collect();
    let h = &file.header;
    json!({
        "schema": SCHEMA_VERSION,
        "status": "loaded",
        "error": null,
        "reference": {
            "Sref": h.sref_used(),
            "Cref": h.cref_used(),
            "Bref": h.bref_used(),
            "xyz": h.xyz_ref,
        },
        "limits": {"min": p(lo), "max": p(hi)},
        "controls": file.control_names(),
        "surfaces": surfaces,
    })
}

/// T2881: the leading and trailing edge of each section of `surface` in the
/// file, or of its `image`, on the flat chord line the strips are drawn with.
fn section_lines(surface: &volar_io::avl::Surface, image: bool) -> Vec<Value> {
    let intervals = volar_geom::placement::surface_intervals(surface);
    let first = intervals.first().map(|i| i.left);
    let placed = first.into_iter().chain(intervals.iter().map(|i| i.right));
    let y_off = 2.0 * surface.y_duplicate.unwrap_or(0.0);
    placed
        .map(|s| {
            let mut le = s.le;
            if image {
                le.y = -le.y + y_off;
            }
            json!([p(le), p(Vec3::new(le.x + s.chord, le.y, le.z))])
        })
        .collect()
}

/// T3206: the short name of each section's airfoil, `null` for a flat one.
fn section_airfoils(surface: &volar_io::avl::Surface) -> Vec<Option<String>> {
    let name = |s: &volar_io::avl::Section| {
        let spec = s.airfoil.as_ref()?;
        Some(volar_geom::section::airfoil_name(&spec.shape))
    };
    surface.sections.iter().map(name).collect()
}

/// The geometry JSON of a mesh built from `file`.
pub fn geometry_json(mesh: &Mesh, file: &volar_io::avl::AvlFile) -> Value {
    let mut lo = Vec3::splat(f64::INFINITY);
    let mut hi = Vec3::splat(f64::NEG_INFINITY);
    let mut grow = |v: Vec3| {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    };
    let sources = volar_geom::strips::avl_surfaces(file);
    let empty = volar_geom::input::EmptySurfaces::of(file);
    let mut surfaces = Vec::with_capacity(mesh.surfaces.len());
    for (n, s) in mesh.surfaces.iter().enumerate() {
        let strips = &mesh.strips[s.first_strip..s.first_strip + s.n_span];
        let mut quads = Vec::with_capacity(strips.len());
        let mut panels = Vec::new();
        let mut legs = Vec::new();
        let mut controls = Vec::new();
        for st in strips {
            let c = strip_corners(st);
            c.iter().copied().for_each(&mut grow);
            quads.push(Value::Array(c.map(p).to_vec()));
            let vs = &mesh.vortices[st.first_vortex..st.first_vortex + st.n_vortices];
            for q in panel_corners(st, vs) {
                panels.push(Value::Array(q.map(p).to_vec()));
            }
            for v in vs {
                legs.push(json!([p(v.left), p(v.right)]));
                controls.push(p(v.control_point));
            }
        }
        let src = sources.get(n);
        let mut surface = json!({
            "name": s.name.trim_end(),
            "source": src.map(|a| a.surface),
            "image": s.reflected,
            "component": s.component,
            "chordwise": s.n_chord,
            "spanwise": s.n_span,
            "strips": quads,
            "sections": src.map_or_else(Vec::new, |a| section_lines(&file.surfaces[a.surface], a.image)),
            "airfoils": src.map_or_else(Vec::new, |a| section_airfoils(&file.surfaces[a.surface])),
            "panels": panels,
            "boundLegs": legs,
            "controlPoints": controls,
        });
        // T3087: drawn grey, with the note the editor shows (T2778).
        if let Some(note) = src.and_then(|a| empty.note(file, a.surface)) {
            surface["noVortices"] = note.into();
        }
        surfaces.push(surface);
    }
    let body_src = body_sources(mesh, file);
    let mut bodies = Vec::with_capacity(mesh.bodies.len());
    for (b, body) in mesh.bodies.iter().enumerate() {
        let nodes: Vec<Value> = mesh.body_nodes[body.first_node..body.first_node + body.n_nodes]
            .iter()
            .map(|nd| {
                let r = nd.radius;
                if r.is_finite() {
                    grow(nd.point - Vec3::splat(r.abs()));
                    grow(nd.point + Vec3::splat(r.abs()));
                }
                json!([nd.point.x, nd.point.y, nd.point.z, r])
            })
            .collect();
        let src = body_src.as_ref().map(|v| v[b]);
        bodies.push(json!({
            "name": body.name.trim_end(),
            "source": src.map(|s| s.0),
            "image": src.is_some_and(|s| s.1),
            "nodes": nodes,
        }));
    }
    let bounds = (lo.x <= hi.x).then(|| json!({"min": p(lo), "max": p(hi)}));
    json!({
        "schema": SCHEMA_VERSION,
        "status": "loaded",
        "error": null,
        "surfaces": surfaces,
        "bodies": bodies,
        "bounds": bounds,
    })
}
