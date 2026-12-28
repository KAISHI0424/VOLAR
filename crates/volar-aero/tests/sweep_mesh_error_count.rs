//! T2829: the mesh error columns set up the doubled mesh once for the points
//! that share a geometry, Mach number and reference point, and each point's
//! numbers are still a fresh `check_solved`'s, bit for bit; a chain of
//! geometries moves it from one to the next (T3390). One test in its own
//! binary, as the count of assemblies is per process.

use volar_aero::convergence::{Doubled, check_solved};
use volar_aero::exec::{AxisOptions, OperatingPoint, solve};
use volar_aero::full_assemblies;
use volar_aero::sweep::run_sweep_file;
use volar_geom::mesh::Mesh;
use volar_testdata::{runs_dir, test_id};

#[test]
fn the_doubled_mesh_is_set_up_once() {
    let dir = std::env::temp_dir().join(format!("volar-mesh-error-count-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let count = |parameters: &str, columns: &str| {
        let text = format!(
            "[sweep]\nmodel = \"bd.avl\"\nsampling = \"factorial\"\n{parameters}\
             [output]\ncolumns = [{columns}]\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let before = full_assemblies();
        let csv = run_sweep_file(&dir.join("s.toml"), AxisOptions::default(), None).unwrap();
        assert!(csv.lines().skip(1).all(|r| r.ends_with(',')), "{csv}");
        (full_assemblies() - before, csv.lines().count() - 1)
    };
    let alphas = "[[parameter]]\npath = \"alpha\"\nvalues = [-3, -2, -1, 0, 1, 2, 3, 4]\n";
    let machs = "[[parameter]]\npath = \"Mach\"\nvalues = [0.1, 0.3]\n";
    let fins = "[[parameter]]\npath = \"WING.translate_x\"\nvalues = [0.0, 0.1, 0.2]\n";
    // The mesh's own setup, and the doubled one with either column or both.
    assert_eq!(count(alphas, "\"CL\", \"past_mcr\""), (1, 8));
    assert_eq!(count(alphas, "\"CL\", \"CL_mesh_error\""), (2, 8));
    let both = "\"CDind_mesh_error\", \"CL_mesh_error\"";
    assert_eq!(count(alphas, both), (2, 8));
    // Two for each Mach number.
    assert_eq!(count(&format!("{machs}{alphas}"), both), (4, 16));
    // Two for each geometry set up apart (a small lattice's three geometries
    // on more than one thread); on one thread they are a chain, both its
    // setups moved from one geometry to the next (T3390).
    for (threads, setups) in [(1, 2), (2, 6), (4, 6)] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let got = pool
            .build()
            .unwrap()
            .install(|| count(&format!("{fins}{alphas}"), both));
        assert_eq!(got, (setups, 24), "{threads} threads");
    }

    // One `Doubled` for many states gives each fresh estimate's bits.
    let case = volar_io::case::load(&dir.join("bd.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &dir, false).unwrap();
    let xyz = case.avl.header.xyz_ref;
    let deldes = vec![0.0; mesh.n_designs];
    let doubled = Doubled::new(&case.avl, (&dir, false), 0.2, xyz).unwrap();
    for k in 0..6 {
        let point = OperatingPoint {
            alpha: 0.03 * f64::from(k) - 0.05,
            beta: 0.01 * f64::from(k),
            wrot: [0.001 * f64::from(k), -0.002, 0.0].into(),
            delcon: vec![f64::from(k); mesh.n_controls],
            mach: 0.2,
            xyz_ref: xyz,
            cdref: 0.0,
        };
        let totals = solve(&case.avl, &mesh, &point, &deldes).unwrap().totals;
        let fresh = check_solved(&case.avl, (&dir, false), &point, &deldes, &totals).unwrap();
        let got = doubled.check(&point, &deldes, &totals).unwrap();
        let bits = |c: volar_aero::convergence::Convergence| {
            [c.cl, c.cdi].map(|e| [e.coarse, e.fine, e.extrapolated, e.error].map(f64::to_bits))
        };
        assert_eq!(bits(got), bits(fresh), "{k}");
    }
}
