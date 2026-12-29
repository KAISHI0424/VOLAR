//! T3621: a state of `volar grid --polars` (`polar_grid`, Python's grids too)
//! costs one solve, with the wave drag's share as without: the share comes
//! from the state's own solution. One test in its own binary, as the count is
//! per process.

use volar_aero::exec::velocity_sums;
use volar_aero::polar::{WaveDrag, read_side_file, wave_drag_share};
use volar_aero::{ForceOptions, OperatingPoint, Prepared};
use volar_testdata::{runs_dir, workspace_root};

#[test]
fn a_grids_state_costs_one_solve() {
    let dir = runs_dir();
    let bytes = std::fs::read(dir.join("test.avl")).unwrap();
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, &dir, false).unwrap();
    let data = workspace_root().join("tests/data/polars");
    let text = std::fs::read_to_string(data.join("test.polars")).unwrap();
    let mut polars = read_side_file(&text, &file, &data).unwrap();
    polars.wave_drag = Some(WaveDrag::new(&file, &mesh, &dir, 0.87).unwrap());
    let reynolds = vec![1.0e6; mesh.strips.len()];
    let points: Vec<OperatingPoint> = [0.3, 0.78]
        .iter()
        .flat_map(|&mach| [-4.0f64, 2.0, 8.0].map(|a| (mach, a)))
        .map(|(mach, alpha)| OperatingPoint {
            alpha: alpha.to_radians(),
            beta: 0.02,
            wrot: volar_geom::Vec3::ZERO,
            delcon: vec![0.0; mesh.n_controls],
            mach,
            xyz_ref: file.header.xyz_ref,
            cdref: 0.0,
        })
        .collect();
    let deldes = vec![vec![0.0; file.design_names().len()]; points.len()];
    let forces = ForceOptions::default();
    for cdw in [false, true] {
        let before = velocity_sums();
        let (results, setups, _, _, shares) = volar_cli::grid_table::polar_grid(
            &file,
            &mesh,
            (&points, &deldes),
            &polars,
            &reynolds,
            (cdw, forces),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(velocity_sums() - before, points.len());
        assert_eq!(setups, 2);
        assert!(results.iter().all(Result::is_ok));
        for (k, share) in shares.iter().enumerate() {
            assert_eq!(share.is_some(), cdw);
            let Some(share) = share else { continue };
            let p = &points[k];
            let prep = Prepared::new(&file, &mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
            let some = Some(&polars);
            let want =
                wave_drag_share(&prep, &file, &mesh, p, &deldes[k], some, &reynolds).unwrap();
            assert_eq!(share.to_bits(), want.to_bits());
            assert_eq!(want > 0.0, p.mach > 0.5, "{want} at Mach {}", p.mach);
        }
    }
}
