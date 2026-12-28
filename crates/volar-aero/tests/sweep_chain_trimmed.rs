//! T2831: a trimmed geometry sweep moves each geometry's setup from the
//! previous one, at each Mach number and reference point: its rows are each
//! geometry's own sweep, byte for byte, on a large lattice (b737, one setup
//! through all geometries) and on a small one (three sections, a setup per thread),
//! whatever the number of threads and with a geometry that can't be built
//! among them; with the mesh error columns the setup of the doubled mesh
//! moves along with it (T3390). The full assemblies are counted in this binary's one test, as
//! the count is per process.

use std::path::Path;
use volar_aero::exec::AxisOptions;
use volar_aero::full_assemblies;
use volar_aero::sweep::{CHAIN_ALONE_MIN, run_sweep_file_with};
use volar_testdata::{runs_dir, test_id};

fn parameter(path: &str, values: &[f64]) -> String {
    let v: Vec<String> = values.iter().map(f64::to_string).collect();
    format!(
        "[[parameter]]\npath = \"{path}\"\nvalues = [{}]\n",
        v.join(", ")
    )
}

/// The rows of the sweep of `model` over `parameters` on `threads` threads,
/// and how many matrices it assembled in full; the progress goes up to
/// every row.
fn run(
    dir: &Path,
    model: &str,
    parameters: &str,
    columns: &str,
    threads: usize,
) -> (Vec<String>, usize) {
    let file = dir.join("s.toml");
    let text = format!(
        "[sweep]\nmodel = \"{model}.avl\"\nsampling = \"factorial\"\n{parameters}\
         [output]\ncolumns = [{columns}]\n"
    );
    std::fs::write(&file, text).unwrap();
    let before = full_assemblies();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
    let csv = pool.build().unwrap().install(|| {
        let mut seen = Vec::new();
        let axes = AxisOptions::default();
        let csv = run_sweep_file_with(&file, axes, None, &mut |d, of| seen.push((d, of))).unwrap();
        let n = csv.lines().count() - 1;
        assert!(seen.is_sorted() && seen.last() == Some(&(n, n)), "{seen:?}");
        csv
    });
    let rows = csv.lines().skip(1).map(str::to_string).collect();
    (rows, full_assemblies() - before)
}

#[test]
fn each_geometrys_rows_are_its_own_sweeps() {
    let dir = std::env::temp_dir().join(format!("volar-sweep-chain-trimmed-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let vortices = |model: &str| {
        let case = volar_io::case::load(&dir.join(format!("{model}.avl"))).unwrap();
        volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, false)
            .unwrap()
            .vortices
            .len()
    };
    // `path` over `values` with `rest` inside, as one sweep and value by value.
    let check =
        |model: &str, path: &str, values: &[f64], rest: &str, columns: &str, threads: usize| {
            let all = format!("{}{rest}", parameter(path, values));
            let (got, assembled) = run(&dir, model, &all, columns, threads);
            let mut want = Vec::new();
            for &v in values {
                let one = format!("{}{rest}", parameter(path, &[v]));
                want.extend(run(&dir, model, &one, columns, 4).0);
            }
            assert_eq!(got, want, "{model} {path}");
            (got, assembled)
        };

    // b737: the fin's place, two lifts and two Mach numbers, with the
    // columns that use the setup again (modes) or the geometry (past_mcr).
    assert!(vortices("b737") >= CHAIN_ALONE_MIN);
    let rest = |machs: &[f64]| {
        let cl = parameter("CL", &[0.3, 0.5]);
        format!("{cl}{}", parameter("Mach", machs))
    };
    let columns = "\"CL\", \"CD\", \"Cm\", \"CYb\", \"Cnr\", \"dutch_roll.wn\", \"past_mcr\"";
    let fins = [0.0, 0.4, 0.8];
    let (rows, assembled) = check(
        "b737",
        "Fin.translate_x",
        &fins,
        &rest(&[0.2, 0.3]),
        columns,
        4,
    );
    assert_eq!(rows.len(), 12);
    assert!(rows.iter().all(|r| r.ends_with(',')), "{rows:#?}");
    // Each Mach number's setup is assembled once, for the first geometry.
    assert_eq!(assembled, 2);
    // The fin's place changes the yaw damping.
    let cnr = |row: &str| row.split(',').nth(7).unwrap().parse::<f64>().unwrap();
    assert!((cnr(&rows[0]) - cnr(&rows[4])).abs() > 1e-4);

    // A small wing: ten places of its middle section, the fourth too close
    // to the first for its strips, on one thread and on three.
    std::fs::write(
        dir.join("w.avl"),
        "Three sections\n0.0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nW\n2 1.0 4 0.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\nSECTION\n0 2 0 1 0\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("w.run"),
        "\n ---------------------------------------------\n Run case  1:  a\n\n \
         alpha        ->  CL          =   0.30000\n beta         ->  beta        =   0.00000\n \
         pb/2V        ->  pb/2V       =   0.00000\n qc/2V        ->  qc/2V       =   0.00000\n \
         rb/2V        ->  rb/2V       =   0.00000\n",
    )
    .unwrap();
    assert!(vortices("w") < CHAIN_ALONE_MIN);
    let places: Vec<f64> = (0..10)
        .map(|k| {
            if k == 3 {
                0.01
            } else {
                0.9 + 0.02 * f64::from(k)
            }
        })
        .collect();
    let beta = parameter("beta", &[0.0, 1.0, 2.0]);
    // On three threads four, four and two geometries, each part from a full
    // setup; on eight, too few geometries for two each: all set up apart.
    for (threads, full) in [(1, 1), (3, 3), (8, 9)] {
        let (rows, assembled) = check(
            "w",
            "W.section2.yle",
            &places,
            &beta,
            "\"CL\", \"CD\", \"CYb\"",
            threads,
        );
        assert_eq!(rows.len(), 30);
        for (k, row) in rows.iter().enumerate() {
            if (9..12).contains(&k) {
                assert!(row.contains(",geometry: surface 'W': Nspanwise 4"), "{row}");
            } else {
                assert!(row.ends_with(','), "{row}");
            }
        }
        assert_eq!(assembled, full, "{threads} threads");
    }

    // T3390: bd's wing at three places and two Mach numbers with the mesh
    // errors: on one thread a chain for each Mach number, of the mesh and of
    // the doubled one; on four, too few places for two each, all apart.
    let columns = "\"CL\", \"CD\", \"CL_mesh_error\", \"CDind_mesh_error\"";
    let rest = format!(
        "{}{}",
        parameter("Mach", &[0.1, 0.3]),
        parameter("CL", &[0.4, 0.8])
    );
    for (threads, full) in [(1, 4), (4, 12)] {
        let places = [0.0, 0.1, 0.25];
        let (rows, assembled) = check("bd", "WING.translate_x", &places, &rest, columns, threads);
        assert_eq!((rows.len(), assembled), (12, full), "{threads} threads");
        assert!(rows.iter().all(|r| r.ends_with(',')), "{rows:#?}");
    }
    // A place that can't be built between four that can: both chains go on
    // after it.
    let places = [0.9, 0.95, 0.01, 1.05, 1.1];
    let (rows, assembled) = check("w", "W.section2.yle", &places, &beta, columns, 1);
    assert_eq!((rows.len(), assembled), (15, 2));
    let failed = rows.iter().filter(|r| !r.ends_with(',')).count();
    assert_eq!(failed, 3, "{rows:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}
