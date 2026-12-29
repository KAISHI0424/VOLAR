//! T3622: an alpha of `volar polars` (and of Python's `strip_polars`) costs
//! one solve: the clamp warnings and the wave drag's share come from the
//! states that the table is made of. One test in its own binary, as the count
//! is per process.

use volar_aero::exec::velocity_sums;
use volar_aero::polar::{PolarSession, WaveDrag, solve_batch_with_polars_clamps};
use volar_cli::strip_polars::{clamp_warnings, file_case_csv, readings};
use volar_testdata::{runs_dir, workspace_root};

#[test]
fn an_alpha_costs_one_solve() {
    let dir =
        std::env::temp_dir().join(format!("volar-polars-count-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("w.avl");
    std::fs::copy(runs_dir().join("testcdcl-section.avl"), &path).unwrap();
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("section.run"), dir.join("w.run")).unwrap();
    std::fs::copy(data.join("section.polars"), dir.join("w.polars")).unwrap();
    for name in ["root.csv", "tip.csv"] {
        std::fs::copy(data.join(name), dir.join(name)).unwrap();
    }
    // The run case's own trim is in both counts.
    let alphas = [-20.0, 1.0, 4.0, 9.0, 30.0];
    let solves = |alphas: &[f64]| {
        let before = velocity_sums();
        let how = (true, Some(0.87), Some(0.87));
        let (_, warnings) = file_case_csv(&path, alphas, 1, None, how, &[], false).unwrap();
        (velocity_sums() - before, warnings.len())
    };
    let ((one, few), (all, warnings)) = (solves(&alphas[..1]), solves(&alphas));
    assert_eq!(all - one, alphas.len() - 1);
    assert_eq!((few, warnings), (1, 2), "the two alphas past the tables");

    // What the states are read for, against solves of their own.
    let case = volar_io::case::load(&path).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, false).unwrap();
    let point = volar_aero::exec::OperatingPoint {
        alpha: 0.0,
        beta: 0.05,
        wrot: volar_geom::Vec3::ZERO,
        delcon: Vec::new(),
        mach: 0.8,
        xyz_ref: case.avl.header.xyz_ref,
        cdref: 0.0,
    };
    let points: Vec<_> = (alphas.iter())
        .map(|a| volar_aero::OperatingPoint {
            alpha: a.to_radians(),
            ..point.clone()
        })
        .collect();
    let r = point.xyz_ref;
    let prep = volar_aero::Prepared::new(&case.avl, &mesh, 0.8, r, r).unwrap();
    let mut session = PolarSession::for_case(&case, &mesh, 0).unwrap().unwrap();
    session.polars.wave_drag = Some(WaveDrag::new(&case.avl, &mesh, &dir, 0.87).unwrap());
    session.conditions.mach.fill(0.8);
    for session in [session.clone(), session.swept(&mesh)] {
        let solutions = session
            .solutions(&prep, &case.avl, &mesh, &points, &[])
            .unwrap();
        let before = velocity_sums();
        let csv = session
            .strip_polars_csv_of(&mesh, &points, &solutions)
            .unwrap();
        let read = readings(&session, &prep, (&case.avl, &mesh), &points, &solutions);
        assert_eq!(velocity_sums(), before);
        let want = session
            .strip_polars_csv_for(&prep, &case.avl, &mesh, &points)
            .unwrap();
        assert_eq!(csv, want);
        let polars = match &session.sweep_cos {
            Some(_) => session.polars.clone().swept(&mesh),
            None => session.polars.clone(),
        };
        let re = &session.conditions.reynolds;
        let some = Some(&polars);
        let clamps: Vec<_> =
            solve_batch_with_polars_clamps(&prep, &case.avl, &mesh, &points, &[], some, re)
                .into_iter()
                .map(|r| r.unwrap().1)
                .collect();
        for ((r, c), p) in read.iter().zip(&clamps).zip(&points) {
            assert_eq!(&r.clamps, c);
            let share = session
                .wave_drag_share(&prep, &case.avl, &mesh, p, &[])
                .unwrap();
            assert_eq!(r.wave_share.unwrap().to_bits(), share.to_bits());
        }
        let some = read.iter().filter(|r| r.wave_share > Some(0.0)).count();
        assert!(some > 1, "{some} states with a wave drag");
        // At Mach 0.8 every alpha is past the tables' Mach 0.
        assert_eq!(clamp_warnings(&path, 1, &alphas, &clamps).len(), 5);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
