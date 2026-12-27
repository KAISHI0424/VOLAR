//! T1573: a wing whose sections go from a plate (no airfoil, given a
//! thickness by [`MeshOptions::flat_thickness`]) to a NACA section and back
//! is lofted as [`blend_sections`] blends them: at each strip's place along
//! the span the mesh's thickness is the blend's, and the mesh is closed.

use std::collections::HashSet;
use std::path::Path;

use volar_geom::Vec3;
use volar_geom::blend::blend_sections;
use volar_geom::loft::{IndexedMesh, MeshOptions, WingMeshError, wing_mesh, wing_mesh_opts};
use volar_geom::outline::OutlineError;
use volar_geom::section::{SectionShape, solid_shape};
use volar_geom::watertight::check;
use volar_io::avl::{AvlFile, parse_avl_in};

/// A wing of sections `(y, chord, airfoil lines)`, their quarter chords on
/// x = 0.
fn wing(sections: &[(f64, f64, &str)]) -> AvlFile {
    let mut text = "t\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n8 1 10 1\n".to_string();
    for (y, chord, airfoil) in sections {
        text += &format!("SECTION\n{} {y} 0.1 {chord} 0\n{airfoil}", -0.25 * chord);
    }
    parse_avl_in(&text, Path::new(".")).unwrap()
}

/// Whether two of `m`'s triangles meet along the straight line from `a` to
/// `b`, two of its vertices.
fn has_edge(m: &IndexedMesh, edges: &HashSet<(usize, usize)>, a: Vec3, b: Vec3) -> bool {
    let all = |p: Vec3| {
        (0..m.vertices.len())
            .filter(|&k| (m.vertices[k] - p).length() <= 1e-15)
            .collect::<Vec<_>>()
    };
    let to = all(b);
    all(a)
        .iter()
        .any(|&i| (to.iter()).any(|&j| edges.contains(&(i, j)) && edges.contains(&(j, i))))
}

#[test]
fn a_plate_to_a_naca_section_thickens_as_the_blend_does() {
    const FRACTION: f64 = 0.06;
    let options = MeshOptions {
        flat_thickness: Some(FRACTION),
        ..MeshOptions::default()
    };
    let naca = "NACA\n2412\n";
    for sections in [
        [(0.0, 1.0, ""), (2.0, 1.0, naca), (3.0, 1.0, "")],
        [(0.0, 1.6, naca), (2.0, 1.1, ""), (5.0, 0.4, "NACA\n0021\n")],
        [(0.0, 0.8, ""), (1.5, 1.3, ""), (4.0, 0.5, "NACA\n4408\n")],
    ] {
        let file = wing(&sections);
        let surface = &file.surfaces[0];
        // Without the option a plate stops the solid, as it did.
        let line = (surface.sections.iter().zip(&sections))
            .find(|(_, (_, _, airfoil))| airfoil.is_empty())
            .map(|(s, _)| s.line);
        assert!(matches!(
            wing_mesh(surface, Path::new(".")),
            Err(WingMeshError::Outline { line: l, error: OutlineError::NoThickness, .. })
                if Some(l) == line
        ));
        let mesh = wing_mesh_opts(surface, Path::new("."), &options).unwrap();
        check(&mesh.stl_triangles()).unwrap();
        assert!(mesh.volume() > 0.0);
        let edges: HashSet<(usize, usize)> = (mesh.triangles.iter())
            .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)])
            .collect();
        let shapes: Vec<SectionShape> = (surface.sections.iter())
            .map(|s| {
                let shape = solid_shape(s, Path::new(".")).unwrap();
                shape.with_flat_thickness(FRACTION)
            })
            .collect();
        let mut thickest: Vec<f64> = Vec::new();
        for k in 0..sections.len() - 1 {
            let ((y0, c0, _), (y1, c1, _)) = (sections[k], sections[k + 1]);
            let (left, right) = (&shapes[k], &shapes[k + 1]);
            // Station `i` of a section in space, on its upper or lower side.
            let place = |s: &SectionShape, y: f64, c: f64, i: usize, up: bool| {
                let (x, z) = if up {
                    (s.x_upper[i], s.z_upper[i])
                } else {
                    (s.x_lower[i], s.z_lower[i])
                };
                Vec3::new(-0.25 * c + c * x, y, 0.1 + c * z)
            };
            // The middles of ten strips spaced by the cosine, and both ends.
            let strips = (0..10)
                .map(|j| 0.5 * (1.0 - ((f64::from(j) + 0.5) * std::f64::consts::PI / 10.0).cos()));
            for t in strips.chain([0.0, 1.0]) {
                // The chord there, and the blend with each section's share of it.
                let c = (1.0 - t) * c0 + t * c1;
                let mid = blend_sections(left, right, (t * c1 / c).min(1.0)).unwrap();
                let mut largest = 0.0f64;
                for i in 0..left.stations() {
                    let [upper, lower] = [true, false].map(|up| {
                        let (a, b) = (place(left, y0, c0, i, up), place(right, y1, c1, i, up));
                        assert!(has_edge(&mesh, &edges, a, b), "station {i}");
                        let p = a + t * (b - a);
                        let want = place(&mid, y0 + t * (y1 - y0), c, i, up);
                        assert!((p - want).length() <= 1e-12 * c, "{p:?} {want:?}");
                        p
                    });
                    // The thickness, square to the chord line.
                    let got = upper.z - lower.z;
                    let want = c * (mid.z_upper[i] - mid.z_lower[i]);
                    assert!((got - want).abs() <= 1e-12 * c, "{got} {want}");
                    largest = largest.max(got / c);
                }
                thickest.push(largest);
            }
        }
        // It does change along the span, from the plate's to the airfoil's.
        let least = thickest.iter().copied().fold(f64::INFINITY, f64::min);
        assert!((least - FRACTION).abs() <= 2e-3, "{least}");
        assert!(thickest.iter().any(|t| *t > 0.078), "{thickest:?}");
    }
}
