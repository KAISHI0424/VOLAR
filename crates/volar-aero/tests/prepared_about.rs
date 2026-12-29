//! T3628: `Prepared::about` gives the setup of the same mesh and Mach number
//! about other points with the first one's matrices and factors, bit for bit
//! `Prepared::new`: unit solutions, the bodies' velocities and solved states,
//! also with the bodies set up about a point of their own (a session's). A
//! `Session` whose cases move the point and come back assembles one matrix. One
//! test in its own binary, as the count of assemblies is per process.

use volar_aero::exec::{Session, TRIM_ITERATIONS, case_constraints, exec_with_setup};
use volar_aero::{
    AxisOptions, ForceOptions, OperatingPoint, Prepared, full_assemblies, normalwash_aic,
};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_testdata::runs_dir;

/// What `f` gives, and how many matrices it assembled.
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = full_assemblies();
    let got = f();
    (got, full_assemblies() - before)
}

fn check(name: &str, mach: f64) {
    let file = volar_io::case::load(&runs_dir().join(format!("{name}.avl")))
        .unwrap()
        .avl;
    let mesh = Mesh::from_avl(&file, &runs_dir(), false).unwrap();
    let at = file.header.xyz_ref;
    let near = |d: [f64; 3]| std::array::from_fn(|i| at[i] + d[i]);
    let base = Prepared::new(&file, &mesh, mach, at, at).unwrap();
    assert_eq!(base.mach().to_bits(), mach.to_bits());
    let deldes = vec![0.0; mesh.n_designs];
    let (one, two) = (near([0.3, 0.0, 0.0]), near([-1.7, 0.1, 0.4]));
    for (xyz_ref, body_ref) in [(one, one), (one, at), (two, one), (at, two), (at, at)] {
        let (got, built) = counted(|| base.about(&file, &mesh, xyz_ref, body_ref).unwrap());
        assert_eq!(built, 0, "{name}");
        assert!(std::ptr::eq(got.aic(), base.aic()) && std::ptr::eq(got.lu(), base.lu()));
        let new = Prepared::new(&file, &mesh, mach, xyz_ref, body_ref).unwrap();
        for u in 0..6 {
            assert_eq!(got.unit_gamma(u), new.unit_gamma(u), "{name} unit {u}");
        }
        for k in 0..mesh.n_controls {
            assert_eq!(got.control_gammas(k), new.control_gammas(k), "{name} {k}");
        }
        assert_eq!(got.body_velocities(), new.body_velocities(), "{name}");
        assert_eq!(got.warning(), new.warning(), "{name}");
        for k in 0..3 {
            let p = OperatingPoint {
                alpha: f64::from(k * 4 - 1).to_radians(),
                beta: f64::from(k).to_radians(),
                wrot: Vec3::new(0.01 * f64::from(k), -0.02, 0.005),
                delcon: (0..mesh.n_controls).map(|n| n as f64 - 1.0).collect(),
                mach,
                xyz_ref,
                cdref: 0.01,
            };
            assert_eq!(
                got.solve(&file, &mesh, &p, &deldes).unwrap(),
                new.solve(&file, &mesh, &p, &deldes).unwrap(),
                "{name}"
            );
        }
    }
    // The force options go along; other image planes, cores or meshes take a new setup.
    let forces = ForceOptions {
        trailing_legs: true,
        ..Default::default()
    };
    let with = base.clone().with_force_options(forces);
    let got = with.about(&file, &mesh, one, one).unwrap();
    assert_eq!(got.force_options(), forces);
    let mut other = file.clone();
    // The ground far below: at a symmetry plane the fins, which lie in it,
    // make the matrix singular.
    (other.header.izsym, other.header.zsym) = (1, -100.0);
    let (got, built) = counted(|| with.about(&other, &mesh, one, one).unwrap());
    assert_eq!((built, got.force_options()), (1, forces));
    assert_ne!(got.aic(), base.aic());
    let mut shifted = file.clone();
    shifted.surfaces[0].sections[0].xle[0] += 0.01;
    let moved = Mesh::from_avl(&shifted, &runs_dir(), false).unwrap();
    let (got, built) = counted(|| base.about(&shifted, &moved, one, one).unwrap());
    assert_eq!(built, 1);
    let beta = volar_aero::prandtl_glauert(mach).unwrap();
    let (planes, core) = (
        volar_aero::image_planes(&file.header),
        volar_aero::core_size(&file.header),
    );
    assert_eq!(got.aic(), &normalwash_aic(&moved, beta, &planes, &core));
}

/// The cases of bd.run in one session, twice, with the third about another
/// point: as with a setup of its own for each, from one matrix.
fn session() {
    let case = volar_io::case::load(&runs_dir().join("bd.avl")).unwrap();
    let file = &case.avl;
    let mesh = Mesh::from_avl(file, &runs_dir(), false).unwrap();
    let mut cases: Vec<_> = (0..4)
        .map(|k| case_constraints(&case.run, &file.header, mesh.n_controls, k).unwrap())
        .collect();
    cases[2].xyz_ref[0] += 0.2;
    let deldes = vec![0.0; mesh.n_designs];
    let (axes, first) = (AxisOptions::default(), cases[0].xyz_ref);
    let (mut session, mut assembled) = (Session::new(), 0);
    for (k, c) in cases.iter().chain(&cases).enumerate() {
        let start = session.start(c, mesh.n_controls);
        let (got, built) = counted(|| session.exec(file, &mesh, c, &deldes, TRIM_ITERATIONS, axes));
        assembled += built;
        // The bodies stay about the first case's point, as in AVL.
        let new = Prepared::new(file, &mesh, c.mach, c.xyz_ref, first).unwrap();
        let want = exec_with_setup(
            &new,
            file,
            &mesh,
            &c.icon,
            &c.conval,
            &start,
            &deldes,
            TRIM_ITERATIONS,
            axes,
        );
        assert_eq!(format!("{got:?}"), format!("{want:?}"), "{k}");
        assert!(got.is_ok(), "{k}: {got:?}");
    }
    assert_eq!(assembled, 1);
}

#[test]
fn a_setup_about_other_points() {
    check("bd", 0.0);
    check("vanilla", 0.3);
    check("b737", 0.0);
    session();
}
