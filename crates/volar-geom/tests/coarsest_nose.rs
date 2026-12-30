//! T3120: `loft::coarsest_nose`, the longest edge along a wing's sections
//! that begins within the first percent of the chord.
//!
//! - NACA sections drawn by hand: the edge is the formula's between the
//!   stations, times the chord; which section, with and without `chord_points`.
//! - Every surface of every sample, as it is and with each option: the longest
//!   of its sections' own outlines times the chord, and an edge of the mesh.
//! - A surface that has no mesh has none.

use std::path::Path;

use volar_geom::input::load_avl_bytes;
use volar_geom::loft::{
    MeshOptions, NOSE, coarsest_nose, cosine_stations, resample_shape, wing_mesh_opts,
};
use volar_geom::section::solid_shape;
use volar_io::avl::AvlFile;
use volar_testdata::runs_dir;

/// A wing with a section per `(y, chord, airfoil keyword lines)`.
fn wing(sections: &[(f64, f64, &str)]) -> AvlFile {
    let mut text =
        String::from("Wing\n0.0\n0 0 0.0\n1.0 1.0 1.0\n0.0 0.0 0.0\nSURFACE\nWing\n4 1.0 8 1.0\n");
    for (y, chord, airfoil) in sections {
        text += &format!("SECTION\n0.0 {y} 0.0 {chord} 0.0\n{airfoil}");
    }
    load_avl_bytes(text.as_bytes(), Path::new("")).unwrap()
}

/// Half the thickness of a NACA 00xx section, `t` thick, at `x`.
fn naca(t: f64, x: f64) -> f64 {
    let p = 0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x.powi(2) + 0.2843 * x.powi(3);
    t / 0.2 * (p - 0.1015 * x.powi(4))
}

/// The longest of the edges between `stations` that begin in the nose, on a
/// section that is straight between its `own`.
fn by_formula(t: f64, own: &[f64], stations: &[f64]) -> f64 {
    let z = |x: f64| {
        let k = own.partition_point(|o| *o <= x).clamp(1, own.len() - 1);
        let (a, b) = (own[k - 1], own[k]);
        let share = (x - a) / (b - a);
        naca(t, a) * (1.0 - share) + naca(t, b) * share
    };
    let edges = stations.windows(2).filter(|e| e[0] < NOSE);
    let length = |e: &[f64]| (e[1] - e[0]).hypot(z(e[1]) - z(e[0]));
    edges.map(length).fold(0.0, f64::max)
}

#[test]
fn a_naca_section_by_its_formula() {
    let here = Path::new("");
    let f = wing(&[(0.0, 2.0, "NACA\n0012\n"), (4.0, 1.0, "NACA\n0021\n")]);
    let s = &f.surfaces[0];
    let own = solid_shape(&s.sections[0], here).unwrap().x;
    let (k, edge) = coarsest_nose(s, here, &MeshOptions::default()).unwrap();
    let want = 2.0 * by_formula(0.12, &own, &own);
    assert_eq!(k, 0);
    assert!((edge - want).abs() <= 1e-6 * want, "{edge} {want}");

    // Fewer points: the first facet of all, a seventh of the chord with 5.
    for n in [3, 5, 9, 20] {
        let options = MeshOptions {
            chord_points: Some(n),
            ..MeshOptions::default()
        };
        let (k, edge) = coarsest_nose(s, here, &options).unwrap();
        let want = 2.0 * by_formula(0.12, &own, &cosine_stations(n));
        assert_eq!(k, 0);
        assert!((edge - want).abs() <= 1e-6 * want, "{n}: {edge} {want}");
        if n == 5 {
            assert!((edge / 2.0 - 0.146_446_6_f64.hypot(naca(0.12, 0.146_446_6))).abs() < 1e-4);
        }
    }

    // A thicker section has the longer edge where the chords are equal, and of
    // equal ones the first counts.
    let of = |sections: &[(f64, f64, &str)]| {
        coarsest_nose(&wing(sections).surfaces[0], here, &MeshOptions::default()).unwrap()
    };
    let (thin, thick) = ("NACA\n0012\n", "NACA\n0021\n");
    assert_eq!(of(&[(0.0, 1.0, thin), (2.0, 1.0, thick)]).0, 1);
    assert_eq!(of(&[(0.0, 1.0, thin), (2.0, 1.0, thin)]).0, 0);
}

#[test]
fn every_sample_is_its_sections() {
    let mut names: Vec<_> = std::fs::read_dir(runs_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "avl"))
        .collect();
    names.sort();
    let plain = MeshOptions::default();
    let all = [
        plain,
        MeshOptions {
            chord_points: Some(7),
            ..plain
        },
        MeshOptions {
            sharp_te: Some(0.05),
            max_aspect: Some(20.0),
            ..plain
        },
        MeshOptions {
            flat_thickness: Some(0.05),
            ..plain
        },
    ];
    let (mut found, mut none) = (0, 0);
    for path in names {
        let bytes = std::fs::read(&path).unwrap();
        let file = load_avl_bytes(&bytes, &runs_dir()).unwrap();
        for s in &file.surfaces {
            for options in &all {
                let name = format!("{} {} {options:?}", path.display(), s.name);
                let got = coarsest_nose(s, &runs_dir(), options);
                let Ok(mesh) = wing_mesh_opts(s, &runs_dir(), options) else {
                    none += usize::from(got.is_none());
                    continue;
                };
                let (k, edge) = got.unwrap();
                found += 1;
                let size = |k: usize| {
                    let mut shape = solid_shape(&s.sections[k], &runs_dir()).unwrap();
                    if shape.has_no_thickness() {
                        shape = shape.with_flat_thickness(options.flat_thickness.unwrap());
                    }
                    if let Some(n) = options.chord_points {
                        shape = resample_shape(&shape, n);
                    }
                    let chord = (s.scale[0] * s.sections[k].chord).abs();
                    let last = shape.x.len() - 1;
                    let nose = shape.x[0] + NOSE * (shape.x[last] - shape.x[0]);
                    let mut longest = 0.0_f64;
                    let upper = (&shape.x_upper, &shape.z_upper);
                    for (x, z) in [upper, (&shape.x_lower, &shape.z_lower)] {
                        for i in (0..last).filter(|&i| shape.x[i] < nose) {
                            longest = longest.max((x[i + 1] - x[i]).hypot(z[i + 1] - z[i]));
                        }
                    }
                    chord * longest
                };
                let sizes: Vec<f64> = (0..s.sections.len()).map(size).collect();
                let most = sizes.iter().copied().fold(0.0, f64::max);
                assert!((edge - most).abs() <= 1e-12 * most, "{name}: {edge} {most}");
                assert!(sizes[k] >= most * (1.0 - 1e-12), "{name}: section {k}");
                // Among the mesh's edges, which it is not the shortest of.
                let is_it = |t: &[usize; 3]| {
                    let ends = [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
                    ends.iter().any(|&(a, b)| {
                        let length = (mesh.vertices[a] - mesh.vertices[b]).length();
                        (length - edge).abs() <= 1e-12 * edge
                    })
                };
                assert!(
                    mesh.triangles.iter().any(is_it),
                    "{name}: no edge of {edge}"
                );
            }
        }
    }
    assert_eq!((found, none), (208, 276));
}

#[test]
fn no_mesh_no_nose() {
    let here = Path::new("");
    let flat = wing(&[(0.0, 1.0, "NACA\n0012\n"), (2.0, 1.0, "")]);
    let s = &flat.surfaces[0];
    let with = |flat_thickness| MeshOptions {
        flat_thickness,
        ..MeshOptions::default()
    };
    assert_eq!(coarsest_nose(s, here, &with(None)), None);
    assert!(coarsest_nose(s, here, &with(Some(0.1))).is_some());
    // Options that no mesh can have.
    assert_eq!(coarsest_nose(s, here, &with(Some(2.0))), None);
}
