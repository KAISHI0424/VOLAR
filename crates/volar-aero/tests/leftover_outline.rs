//! T3638: a section without an airfoil takes outline points that an earlier
//! surface left (`volar_geom::input::thickness_leftover_warnings`), and the
//! warning says that only the surface pressures use them. On AVL's d81 and
//! d81t with a flat plate's own points written there (`NACA 0000`), the
//! warning goes, the lattice and the forces are the same bit for bit, and only
//! the outline and the pressures on it differ.

use volar_aero::oml::oml_surfaces;
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::input::thickness_leftover_warnings;
use volar_geom::mesh::Mesh;
use volar_io::avl::{Airfoil, AirfoilSpec, AvlFile};

fn mesh(file: &AvlFile) -> Mesh {
    Mesh::from_avl(file, &volar_testdata::runs_dir(), false).unwrap()
}

#[test]
fn the_forces_dont_feel_the_leftover_points() {
    for name in ["d81", "d81t"] {
        let dir = volar_testdata::runs_dir();
        let file = volar_io::case::load(&dir.join(format!("{name}.avl")))
            .unwrap()
            .avl;
        let warnings = thickness_leftover_warnings(&file, &dir);
        assert_eq!(warnings.len(), 1, "{name}");
        let says = "the lattice, and so the forces, take a flat plate here";
        assert!(warnings[0].message.ends_with(says));
        let mut flat = file.clone();
        let mut sections = flat.surfaces.iter_mut().flat_map(|s| &mut s.sections);
        let section = sections.find(|s| s.line == warnings[0].line).unwrap();
        assert!(section.airfoil.is_none(), "{name}");
        section.airfoil = Some(AirfoilSpec {
            shape: Airfoil::Naca(0),
            x_range: None,
        });
        assert!(thickness_leftover_warnings(&flat, &dir).is_empty());

        let (with, without) = (mesh(&file), mesh(&flat));
        let mut same = without.clone();
        let mut moved = 0;
        for (a, b) in same.vortices.iter_mut().zip(&with.vortices) {
            // Some of the outline's points are NaN, as in AVL.
            moved += usize::from(a.aft_nodes != b.aft_nodes);
            a.aft_nodes = b.aft_nodes;
        }
        assert!(moved > 0 && moved < with.vortices.len() / 2, "{moved}");
        // As texts, where NaN is NaN and every digit counts.
        let same = format!("{same:?}") == format!("{with:?}");
        assert!(same, "{name}: the rest of the lattice");

        let h = &file.header;
        let p = OperatingPoint {
            alpha: 0.05,
            beta: 0.02,
            wrot: Vec3::new(0.001, -0.002, 0.003),
            delcon: vec![1.0; with.n_controls],
            mach: h.mach,
            xyz_ref: h.xyz_ref,
            cdref: 0.01,
        };
        let solved = |file: &AvlFile, mesh: &Mesh| {
            let d = vec![0.0; mesh.n_designs];
            let ready = Prepared::new(file, mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
            ready.solve(file, mesh, &p, &d).unwrap()
        };
        let (a, b) = (solved(&file, &with), solved(&flat, &without));
        assert_eq!(a, b, "{name}: the solution");
        // Any loads show the outline.
        let loads = vec![0.1; with.vortices.len()];
        let [a, b] = [&with, &without].map(|m| oml_surfaces(m, &loads).unwrap());
        assert_ne!(format!("{a:?}"), format!("{b:?}"), "{name}: the pressures");
    }
}
