//! T2552: a NACA 4-digit thickness for sections that have none
//! (`SectionShape::with_flat_thickness`, `MeshOptions::flat_thickness`,
//! `CaseSolids::with_flat_thickness`).

use std::path::Path;

use proptest::prelude::*;
use volar_geom::input::load_avl_bytes;
use volar_geom::loft::{MeshOptions, WingMeshError, wing_mesh, wing_mesh_opts};
use volar_geom::naca::{naca_symmetric, naca4};
use volar_geom::outline::closed_outline;
use volar_geom::section::{SectionKind, SectionShape};
use volar_geom::solids::{SolidKind, case_solids};
use volar_geom::watertight::check;
use volar_io::avl::parse_avl_in;
use volar_testdata::runs_dir;

fn flat(t: f64) -> MeshOptions {
    MeshOptions {
        flat_thickness: Some(t),
        ..MeshOptions::default()
    }
}

fn bits(s: &SectionShape) -> Vec<Vec<u64>> {
    [
        &s.x,
        &s.slope,
        &s.thickness,
        &s.x_lower,
        &s.z_lower,
        &s.x_upper,
        &s.z_upper,
    ]
    .iter()
    .map(|v| v.iter().map(|x| x.to_bits()).collect())
    .collect()
}

/// Whole percents are AVL's own NACA sections, bit for bit: AVL's flat
/// section becomes `NACA 00tt`, and a camber line `NACA mp00` becomes
/// `NACA mptt`.
#[test]
fn whole_percents_are_naca_sections() {
    let full = [0.0, 1.0];
    for tt in 1..=99 {
        let t = f64::from(tt) / 100.0;
        assert_eq!(naca_symmetric(t), naca4(tt, full), "{tt}");
        for f in [SectionShape::flat(), SectionShape::zero_camber()] {
            let s = f.with_flat_thickness(t);
            assert_eq!(s.kind, SectionKind::Flat);
            assert_eq!(bits(&s), bits(&naca4(tt, full).into()), "{tt}");
        }
    }
    for camber in [0, 1200, 2400, 4400, 6300, 9900] {
        for tt in [1, 6, 12, 21] {
            let line = SectionShape::from(naca4(camber, full));
            assert!(line.has_no_thickness());
            let s = line.with_flat_thickness(f64::from(tt) / 100.0);
            assert_eq!(s, naca4(camber + tt, full).into(), "{camber} {tt}");
        }
    }
    // A section with a thickness stays as it is.
    let thick = SectionShape::from(naca4(2412, full));
    assert!(!thick.has_no_thickness());
    assert_eq!(thick.with_flat_thickness(0.3), thick);
}

/// The volume of a surface through `sections` (`x y z chord`), and the
/// area of the unit-chord outline of thickness `t`.
fn volume(sections: &[[f64; 4]], ydup: bool, t: f64) -> f64 {
    let mut text =
        String::from("Test\n0.0\n0 0 0.0\n10.0 2.0 5.0\n0.0 0.0 0.0\nSURFACE\nS\n8 1.0\n");
    if ydup {
        text.push_str("YDUPLICATE\n0.0\n");
    }
    for [x, y, z, c] in sections {
        text.push_str(&format!("SECTION\n{x} {y} {z} {c} 0 6 1.0\n"));
    }
    let file = parse_avl_in(&text, Path::new(".")).unwrap();
    let m = wing_mesh_opts(&file.surfaces[0], Path::new("."), &flat(t)).unwrap();
    check(&m.stl_triangles()).unwrap().volume
}

fn unit_area(t: f64) -> f64 {
    let shape = SectionShape::flat().with_flat_thickness(t);
    closed_outline(&shape).unwrap().signed_area()
}

proptest! {
    /// A planar, untwisted surface at any roll angle (a wing, a fin, a
    /// V-tail) encloses `A L (c0^2 + c0 c1 + c1^2) / 3`: `A` the outline's
    /// area at unit chord, `L` the span across the chord direction. So the
    /// thickness is measured off the surface, not along z.
    #[test]
    fn volume_at_any_roll_angle(
        roll in 0.0..360.0_f64,
        span in 0.5..20.0_f64,
        sweep in -3.0..3.0_f64,
        c0 in 0.3..4.0_f64,
        c1 in 0.3..4.0_f64,
        t in 0.01..0.4_f64,
    ) {
        let (s, c) = roll.to_radians().sin_cos();
        // Away from y = 0, where nothing is mirrored.
        let v = volume(&[[1.0, 30.0, 5.0, c0], [1.0 + sweep, 30.0 + span * c, 5.0 + span * s, c1]], false, t);
        let want = unit_area(t) * span * (c0 * c0 + c0 * c1 + c1 * c1) / 3.0;
        prop_assert!((v - want).abs() <= 1e-10 * want, "{v} {want}");
    }
}

/// Doubling the thickness doubles the outline's area, and so the volume.
#[test]
fn volume_is_linear_in_the_thickness() {
    let fin = [[0.0, 0.0, 0.0, 2.0], [1.0, 0.0, 3.0, 1.0]];
    let v = volume(&fin, false, 0.06);
    assert!(v > 0.0);
    assert!((volume(&fin, false, 0.12) - 2.0 * v).abs() <= 1e-12 * v);
}

#[test]
fn every_sample() {
    let dir = runs_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".avl"))
        .collect();
    names.sort();
    let (mut files, mut given) = (0, 0);
    for name in names {
        let bytes = std::fs::read(dir.join(&name)).unwrap();
        let Ok(file) = load_avl_bytes(&bytes, &dir) else {
            continue;
        };
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let c = case_solids(&file, &dir, latin1, 16).unwrap();
        files += 1;
        // Without the option nothing changes.
        assert_eq!(
            c.with_flat_thickness(&file, &dir, latin1, &MeshOptions::default())
                .unwrap(),
            c
        );
        let options = [
            flat(0.12),
            flat(0.02),
            MeshOptions {
                chord_points: Some(9),
                sharp_te: Some(0.01),
                ..flat(0.12)
            },
        ];
        for (k, o) in options.iter().enumerate() {
            let p = c.with_flat_thickness(&file, &dir, latin1, o).unwrap();
            assert!(
                p.skipped
                    .iter()
                    .all(|s| matches!(s.kind, SolidKind::Body { .. })),
                "{name}: {:?}",
                p.skipped
            );
            // The old solids are there unchanged and in order.
            let mut old = c.solids.iter().peekable();
            for s in &p.solids {
                if old.peek() == Some(&s) {
                    old.next();
                }
            }
            assert!(old.next().is_none(), "{name}");
            // AVL's order.
            let keys: Vec<(usize, usize, usize)> = p
                .solids
                .iter()
                .map(|s| match s.kind {
                    SolidKind::Surface { index } => (0, index, 0),
                    SolidKind::SurfaceImage { index } => (0, index, 1),
                    SolidKind::Body { index } => (1, index, 0),
                    SolidKind::BodyImage { index } => (1, index, 1),
                })
                .collect();
            assert!(keys.windows(2).all(|w| w[0] < w[1]), "{name}: {keys:?}");
            for s in &p.solids {
                let w = check(&s.triangles).unwrap_or_else(|e| panic!("{name} {}: {e}", s.name));
                assert!(w.volume > 0.0, "{name} {}", s.name);
            }
            assert!(p.f32_collapsed().is_empty(), "{name}");
            // Merged with their images, as `volar stl` writes them, they
            // are closed too, read back from the ASCII STL.
            let merged = p.with_touching_pairs_merged(&file);
            let back = volar_io::stl::read_ascii(&merged.ascii_stl().unwrap()).unwrap();
            assert_eq!(back.len(), merged.solids.len());
            for s in &back {
                let read: Vec<_> = s.facets.iter().map(|f| f.triangle).collect();
                let w = check(&read).unwrap_or_else(|e| panic!("{name} {}: {e}", s.name));
                assert!(w.volume > 0.0, "{name} {}", s.name);
            }
            if k == 0 {
                given += c
                    .skipped
                    .iter()
                    .filter(|s| matches!(s.kind, SolidKind::Surface { .. }))
                    .count();
            }
        }
    }
    // The 92 surfaces of `tests/plates.rs`.
    assert_eq!((files, given), (55, 92));
}

/// A wing with dihedral keeps its root on the mirror plane, so it merges
/// with its image; a fin standing on that plane is thick across it.
#[test]
fn roots_stay_on_the_mirror_plane() {
    let text = "Test\n0.0\n0 0 0.0\n10.0 2.0 5.0\n0.0 0.0 0.0\n\
        SURFACE\nWing\n8 1.0\nYDUPLICATE\n0.0\nSECTION\n0 0 0 2 0 6 1.0\nSECTION\n0 5 2 1 0\n\
        SURFACE\nFin\n8 1.0\nSECTION\n5 0 0 1 0 6 1.0\nSECTION\n5 0 2 1 0\n";
    let dir = Path::new(".");
    let file = parse_avl_in(text, dir).unwrap();
    let c = case_solids(&file, dir, false, 16).unwrap();
    assert!(c.solids.is_empty());
    let p = c
        .with_flat_thickness(&file, dir, false, &flat(0.1))
        .unwrap();
    let wing = p.solids[0].info().bounds.unwrap();
    assert_eq!(wing[0][1], 0.0, "root on y = 0");
    let m = p.with_touching_pairs_merged(&file);
    let names: Vec<&str> = m.solids.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Wing", "Fin"]);
    for s in &m.solids {
        assert!(check(&s.triangles).unwrap().volume > 0.0);
    }
    let [lo, hi] = m.solids[1].info().bounds.unwrap();
    // NACA 0010 at 50 stations: just under 10 % thick, and as thick to the
    // left as to the right.
    assert_eq!(lo[1], -hi[1]);
    assert!((0.0999..0.1001).contains(&(hi[1] - lo[1])), "{lo:?} {hi:?}");
    assert_eq!((lo[2], hi[2]), (0.0, 2.0));
}

/// T3333: a surface with a thickness on some sections only names the lines of
/// the others; with none anywhere, or another fault, the words are as before.
#[test]
fn some_flat_sections_are_named() {
    let dir = Path::new(".");
    let reason = |airfoils: &[&str]| {
        let mut text = String::from(
            "Test\n0.0\n0 0 0.0\n10.0 2.0 5.0\n0.0 0.0 0.0\nSURFACE\nWing\n8 1.0 10 1.0\n",
        );
        let mut lines = Vec::new();
        for (k, airfoil) in airfoils.iter().enumerate() {
            // A section's line is that of its numbers.
            lines.push(text.lines().count() + 2);
            text.push_str(&format!("SECTION\n0 {k} 0 2 0\n{airfoil}"));
        }
        let file = parse_avl_in(&text, dir).unwrap();
        let c = case_solids(&file, dir, false, 16).unwrap();
        let sections: Vec<_> = file.surfaces[0].sections.iter().map(|s| s.line).collect();
        assert_eq!(sections, lines);
        assert_eq!(c.solids.is_empty(), c.skipped.len() == 1, "{text}");
        // Given a thickness, the whole surface is there.
        let given = c
            .with_flat_thickness(&file, dir, false, &flat(0.1))
            .unwrap();
        let why = c.skipped.first().map(|s| s.reason.clone());
        (why.unwrap_or_default(), lines, given.skipped.len())
    };
    let (thick, camber) = ("NACA\n2412\n", "NACA\n2400\n");
    let missing = "(is an AFILE or NACA line missing?)";
    assert_eq!(reason(&[thick, thick]).0, "");
    let (why, l, left) = reason(&[thick, ""]);
    assert_eq!(
        why,
        format!(
            "section at line {} has no thickness, unlike the surface's other section {missing}",
            l[1]
        )
    );
    assert_eq!(left, 0);
    let (why, l, left) = reason(&["", thick, camber]);
    assert_eq!(
        why,
        format!(
            "sections at lines {} and {} have no thickness, unlike the surface's other section {missing}",
            l[0], l[2]
        )
    );
    assert_eq!(left, 0);
    let (why, l, _) = reason(&["", thick, "", thick, camber]);
    assert_eq!(
        why,
        format!(
            "sections at lines {}, {} and {} have no thickness, unlike the surface's other sections {missing}",
            l[0], l[2], l[4]
        )
    );
    let (why, l, left) = reason(&["", camber, ""]);
    assert_eq!(
        why,
        format!("section at line {}: section has no thickness", l[0])
    );
    assert_eq!(left, 0);
}

#[test]
fn refusals() {
    let text = "Test\n0.0\n0 0 0.0\n10.0 2.0 5.0\n0.0 0.0 0.0\n\
        SURFACE\nInline\n8 1.0 10 1.0\nSECTION\n0 0 5 2 0\nSECTION\n3 0 5 2 0\n";
    let dir = Path::new(".");
    let file = parse_avl_in(text, dir).unwrap();
    let c = case_solids(&file, dir, false, 16).unwrap();
    for t in [0.0, -0.1, 1.5, f64::INFINITY, f64::NAN] {
        let e = c
            .with_flat_thickness(&file, dir, false, &flat(t))
            .unwrap_err();
        assert!(matches!(e, WingMeshError::FlatThickness(_)));
        assert_eq!(
            e.to_string(),
            format!("flat section thickness {t} must be a number above 0 and at most 1")
        );
    }
    assert!(flat(1.0).check().is_ok());
    // No span direction: skipped with the reason.
    let p = c
        .with_flat_thickness(&file, dir, false, &flat(0.1))
        .unwrap();
    assert!(p.solids.is_empty());
    let line = file.surfaces[0].sections[0].line;
    assert_eq!(
        p.skipped[0].reason,
        format!("section at line {line}: the leading edges have no span direction off the chord")
    );
    // A surface with an airfoil everywhere does not change.
    let naca = text
        .replace("3 0 5 2 0\n", "3 4 5 2 0\nNACA\n2412\n")
        .replace("0 0 5 2 0\n", "0 0 5 2 0\nNACA\n0009\n");
    let file = parse_avl_in(&naca, dir).unwrap();
    let s = &file.surfaces[0];
    assert_eq!(
        wing_mesh_opts(s, dir, &flat(0.1)).unwrap(),
        wing_mesh(s, dir).unwrap()
    );
}
