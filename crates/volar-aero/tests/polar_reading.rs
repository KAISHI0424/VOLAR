//! T3621: what a solution's strips read from their section polars
//! (`PolarSetup::reading`, `polar_reading`, `PolarSession::reading`) without
//! another solve, against the solves that `solve_with_span_polars_clamps` and
//! `wave_drag_share` make for it, bit for bit: test.avl with
//! tests/data/polars' test.polars below and above the strips' critical Mach
//! numbers, past the tables' edges, with sideslip and rotation, swept or not,
//! with the Karman-Tsien rule, and with each strip's own Mach number; a trim's
//! last solve; no profile drag; lists of the wrong length.

use volar_aero::polar::{
    PolarSession, PolarSetup, PolarSolveError, SpanPolars, StripConditions, WaveDrag,
    polar_reading, read_side_file, solve_with_span_polars_clamps, trim_case_with_polars_clamps,
    wave_drag_share,
};
use volar_aero::{ForceOptions, OperatingPoint, Prepared};
use volar_geom::{Vec3, mesh::Mesh};
use volar_io::avl::AvlFile;
use volar_testdata::{runs_dir, workspace_root};

fn test_avl() -> (AvlFile, Mesh, SpanPolars) {
    let dir = runs_dir();
    let bytes = std::fs::read(dir.join("test.avl")).unwrap();
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let data = workspace_root().join("tests/data/polars");
    let text = std::fs::read_to_string(data.join("test.polars")).unwrap();
    let polars = read_side_file(&text, &file, &data).unwrap();
    (file, mesh, polars)
}

/// States from inside the tables to past their edges, with and without
/// sideslip and rotation.
fn points(mesh: &Mesh, mach: f64) -> Vec<OperatingPoint> {
    [-17.0f64, 0.0, 4.0, 9.0, 21.0]
        .iter()
        .flat_map(|a| [(a, 0.0f64, 0.0), (a, 6.0, 0.04)])
        .map(|(alpha, beta, rate)| OperatingPoint {
            alpha: alpha.to_radians(),
            beta: beta.to_radians(),
            wrot: Vec3::new(rate, -0.5 * rate, 0.25 * rate),
            delcon: vec![25.0 * rate; mesh.n_controls],
            mach,
            xyz_ref: [0.5, 0.0, 0.1],
            cdref: 0.01,
        })
        .collect()
}

#[test]
fn reading_is_what_the_solves_give() {
    let (file, mesh, plain) = test_avl();
    let n = mesh.strips.len();
    // Inside the tables' 5e5 to 2e6.
    let reynolds: Vec<f64> = (0..n)
        .map(|j| 6.0e5 + 1.3e6 * j as f64 / n as f64)
        .collect();
    let deldes = vec![0.0; file.design_names().len()];
    let mut waved = plain.clone();
    waved.wave_drag = Some(WaveDrag::new(&file, &mesh, &runs_dir(), 0.87).unwrap());
    let mut ruled = waved.clone();
    ruled.karman_tsien = true;
    let kinds = [
        plain.clone(),
        plain.swept(&mesh),
        waved.clone(),
        waved.swept(&mesh),
        ruled,
    ];
    // Strips past an edge and not, states with a share and with a zero one.
    let mut seen = [0; 4];
    for mach in [0.0, 0.3, 0.78] {
        let points = points(&mesh, mach);
        let r = points[0].xyz_ref;
        let prep = Prepared::new(&file, &mesh, mach, r, r).unwrap();
        for polars in &kinds {
            for p in &points {
                let (s, clamps) = solve_with_span_polars_clamps(
                    &prep,
                    &file,
                    &mesh,
                    p,
                    &deldes,
                    Some(polars),
                    &reynolds,
                )
                .unwrap();
                let share =
                    wave_drag_share(&prep, &file, &mesh, p, &deldes, Some(polars), &reynolds)
                        .unwrap();
                let forces = prep.force_options();
                let got = polar_reading(forces, &file, &mesh, p, &s, polars, &reynolds).unwrap();
                assert_eq!(got.clamps, clamps);
                assert_eq!(got.wave_share.is_some(), polars.wave_drag.is_some());
                let wave = got.wave_share.unwrap_or(0.0);
                assert_eq!(wave.to_bits(), share.to_bits(), "{wave} {share}");
                seen[0] += clamps.len();
                seen[1] += n - clamps.len();
                if got.wave_share.is_some() {
                    seen[2 + usize::from(wave == 0.0)] += 1;
                }
            }
        }
    }
    assert!(seen.iter().all(|&n| n >= 30), "{seen:?}");
}

#[test]
fn a_sessions_reading_is_what_its_solves_give() {
    let (file, mesh, mut polars) = test_avl();
    polars.wave_drag = Some(WaveDrag::new(&file, &mesh, &runs_dir(), 0.87).unwrap());
    let n = mesh.strips.len();
    let conditions = StripConditions {
        reynolds: vec![2.0e6; n],
        mach: (0..n).map(|j| 0.7 + 0.1 * j as f64 / n as f64).collect(),
    };
    let deldes = vec![0.0; file.design_names().len()];
    let plain = PolarSession::new(polars, &file, &mesh, conditions.clone()).unwrap();
    let points = points(&mesh, 0.75);
    let r = points[0].xyz_ref;
    let prep = Prepared::new(&file, &mesh, 0.75, r, r).unwrap();
    let mut shares = Vec::new();
    for session in [plain.clone(), plain.swept(&mesh)] {
        for p in &points {
            let s = session.solve(&prep, &file, &mesh, p, &deldes).unwrap();
            let want = session
                .wave_drag_share(&prep, &file, &mesh, p, &deldes)
                .unwrap();
            let got = session
                .reading(prep.force_options(), &file, &mesh, p, &s)
                .unwrap();
            assert_eq!(got.wave_share.unwrap().to_bits(), want.to_bits());
            assert!(want > 0.0);
            shares.push(want);
            // The tables are at Mach 0: every strip with a polar is past them
            // at its own Mach number, but for strips that are at Mach 0.
            let count = |clamps: &[(usize, volar_aero::polar::Clamped)]| {
                clamps.iter().filter(|(_, c)| c.mach).count()
            };
            let slow: Vec<f64> = (0..n).map(|j| if j < 5 { 0.0 } else { 0.7 }).collect();
            let forces = prep.force_options();
            let at = session
                .setup()
                .reading(
                    forces,
                    &file,
                    &mesh,
                    p,
                    &s,
                    &conditions.reynolds,
                    Some(&slow),
                )
                .unwrap();
            assert!(count(&got.clamps) > 5);
            assert_eq!(count(&at.clamps) + 5, count(&got.clamps));
            // The point's Mach number for every strip reads otherwise.
            let re = &conditions.reynolds;
            let forces = prep.force_options();
            let one = session.setup();
            let one = one.reading(forces, &file, &mesh, p, &s, re, None).unwrap();
            assert_ne!(one.wave_share, got.wave_share);
        }
    }
    // The sweep changes them.
    let (a, b) = shares.split_at(points.len());
    assert!(a.iter().zip(b).all(|(a, b)| a != b));
}

#[test]
fn a_trims_reading_is_its_clamps() {
    let dir =
        std::env::temp_dir().join(format!("volar-polar-reading-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("testcdcl-section.avl"), dir.join("w.avl")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("section.run"), dir.join("w.run")).unwrap();
    std::fs::copy(data.join("section.polars"), dir.join("w.polars")).unwrap();
    for name in ["root.csv", "tip.csv"] {
        std::fs::copy(data.join(name), dir.join(name)).unwrap();
    }
    let case = volar_io::case::load(&dir.join("w.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &dir, false).unwrap();
    let run = volar_aero::exec::case_constraints(&case.run, &case.avl.header, 0, 0).unwrap();
    let prep = Prepared::new(&case.avl, &mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
    let (axes, opts) = Default::default();
    let (t, clamps) =
        trim_case_with_polars_clamps(&prep, &case, &mesh, 0, axes, opts, &[], 20).unwrap();
    let session = PolarSession::for_case(&case, &mesh, 0).unwrap().unwrap();
    let got = session
        .reading(
            prep.force_options(),
            &case.avl,
            &mesh,
            &t.point,
            &t.solution,
        )
        .unwrap();
    assert_eq!(got.clamps, clamps);
    assert_eq!(got.wave_share, None);
    // The solve at the trimmed state is the trim's last one.
    let again = session
        .solve(&prep, &case.avl, &mesh, &t.point, &[])
        .unwrap();
    assert_eq!(again.strip_clv, t.solution.strip_clv);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn without_profile_drag_and_wrong_lengths() {
    let (file, mesh, mut polars) = test_avl();
    let n = mesh.strips.len();
    let reynolds = vec![1.0e5; n];
    let deldes = vec![0.0; file.design_names().len()];
    let p = &points(&mesh, 0.78)[8];
    let r = p.xyz_ref;
    let forces = ForceOptions {
        viscous: false,
        ..ForceOptions::default()
    };
    let prep = Prepared::new(&file, &mesh, 0.78, r, r)
        .unwrap()
        .with_force_options(forces);
    for wave in [false, true] {
        polars.wave_drag = wave.then(|| WaveDrag::new(&file, &mesh, &runs_dir(), 0.87).unwrap());
        let some = Some(&polars);
        let (s, clamps) =
            solve_with_span_polars_clamps(&prep, &file, &mesh, p, &deldes, some, &reynolds)
                .unwrap();
        let share = wave_drag_share(&prep, &file, &mesh, p, &deldes, some, &reynolds).unwrap();
        let got = polar_reading(forces, &file, &mesh, p, &s, &polars, &reynolds).unwrap();
        assert_eq!((got.clamps.len(), clamps.len(), share), (0, 0, 0.0));
        assert_eq!(got.wave_share, wave.then_some(0.0));
        // With it they clamp.
        let on = ForceOptions::default();
        let got = polar_reading(on, &file, &mesh, p, &s, &polars, &reynolds).unwrap();
        assert!(!got.clamps.is_empty());
        let e = polar_reading(on, &file, &mesh, p, &s, &polars, &reynolds[1..]).unwrap_err();
        assert!(matches!(e, PolarSolveError::StripCount { strips, reynolds }
            if (strips, reynolds) == (n, n - 1)));
        let setup = PolarSetup::new(&polars, &file).unwrap();
        let machs = vec![0.7; n + 1];
        let e = setup
            .reading(on, &file, &mesh, p, &s, &reynolds, Some(&machs))
            .unwrap_err();
        assert!(matches!(e, PolarSolveError::MachCount { strips, mach }
            if (strips, mach) == (n, n + 1)));
    }
}
