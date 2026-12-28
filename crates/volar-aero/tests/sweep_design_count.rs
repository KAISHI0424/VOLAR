//! T1280: the points of a sweep over design variables share the setups of
//! their Mach numbers and reference points, as AVL's linear design changes
//! need no other matrix: every row is the one of a sweep of that point alone,
//! bit for bit, with one full assembly for each Mach number. T3238: trimmed
//! sweeps do so too. One test in its own binary, as the count is per process.

use volar_aero::exec::{AxisOptions, case_constraints, case_values};
use volar_aero::full_assemblies;
use volar_aero::sweep::{sweep_file_csv, sweep_file_csv_trimmed};
use volar_geom::mesh::Mesh;
use volar_io::sweep::parse_sweep;
use volar_testdata::runs_dir;

#[test]
fn a_design_sweep_shares_its_setup() {
    untrimmed();
    trimmed();
}

/// supra's run case 1 (aileron to Cl, elevator to Cm) at five twists and two
/// Mach numbers: each row the one of its own sweep, a setup for each Mach
/// number.
fn trimmed() {
    let case = volar_io::case::load(&runs_dir().join("supra.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let base = case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
    let (design, deldes) = (case.avl.design_names()[0], [0.0]);
    let sweep = |of: &str, machs: &str| {
        let s = parse_sweep(&format!(
            "[sweep]\nmodel = \"x\"\nsampling = \"factorial\"\n\
             [[parameter]]\npath = \"{design}\"\nvalues = [{of}]\n\
             [[parameter]]\npath = \"Mach\"\nvalues = [{machs}]\n\
             [output]\ncolumns = [\"CL\", \"CD\", \"Cma\"]\n"
        ))
        .unwrap();
        let before = full_assemblies();
        let csv = sweep_file_csv_trimmed(
            &s,
            &case.avl,
            &mesh,
            &runs_dir(),
            false,
            &base,
            &deldes,
            AxisOptions::default(),
            false,
            None,
            None,
            &mut |_, _| {},
        )
        .unwrap();
        let rows: Vec<String> = csv.lines().skip(1).map(str::to_owned).collect();
        assert!(rows.iter().all(|r| r.ends_with(',')), "{csv}");
        (rows, full_assemblies() - before)
    };
    let values = ["-2", "-1", "0", "1.5", "3"];
    let (rows, setups) = sweep(&values.join(", "), "0.0, 0.2");
    assert_eq!((rows.len(), setups), (10, 2));
    let alone: Vec<String> = (values.iter())
        .flat_map(|v| ["0.0", "0.2"].map(|m| sweep(v, m).0.remove(0)))
        .collect();
    assert_eq!(rows, alone);
    // Each twist has its own trim.
    let mut unlike = rows.clone();
    unlike.sort();
    unlike.dedup();
    assert_eq!(unlike.len(), 10, "{rows:?}");
}

fn untrimmed() {
    for (name, more) in [
        (
            "testdes",
            "[[parameter]]\npath = \"alpha\"\nvalues = [2, 5]\n",
        ),
        ("supra", ""),
    ] {
        // Without its run file: AVL's default case, which trims nothing.
        let file = format!("{name}.avl");
        let dir = std::env::temp_dir().join(format!("volar-designs-{}", volar_testdata::test_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(runs_dir().join(&file), dir.join(&file)).unwrap();
        let case = volar_io::case::load(&dir.join(&file)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
        let (controls, designs) = (case.avl.control_names(), case.avl.design_names());
        let base = case_values(&case.run, &case.avl.header, controls.len(), 0).unwrap();
        // A second variable (testdes has five) keeps a change of its own.
        let mut deldes = vec![0.0; designs.len()];
        if let Some(second) = deldes.get_mut(1) {
            *second = 0.75;
        }
        let sweep = |of: &str, machs: &str, more: &str, fast: bool| {
            let s = parse_sweep(&format!(
                "[sweep]\nmodel = \"x\"\nsampling = \"factorial\"\n\
                 [[parameter]]\npath = \"{}\"\nvalues = [{of}]\n\
                 [[parameter]]\npath = \"Mach\"\nvalues = [{machs}]\n{more}\
                 [output]\ncolumns = [\"CL\", \"CD\", \"Cm\", \"CLa\", \"Cma\"]\n",
                designs[0]
            ))
            .unwrap();
            let axes = AxisOptions::default();
            let before = full_assemblies();
            let csv = sweep_file_csv(&s, &case.avl, &mesh, &base, &deldes, axes, fast).unwrap();
            let rows: Vec<String> = csv.lines().skip(1).map(str::to_owned).collect();
            assert!(rows.iter().all(|r| r.ends_with(',')), "{csv}");
            (rows, full_assemblies() - before)
        };
        let values = ["-2", "-1", "0", "1.5", "3"];
        let all = values.join(", ");
        let (rows, setups) = sweep(&all, "0.1", more, false);
        assert_eq!(setups, 1, "{name}");
        let alone: Vec<String> = values
            .iter()
            .flat_map(|v| sweep(v, "0.1", more, false).0)
            .collect();
        assert_eq!(rows, alone, "{name}");
        // Five different designs: five different lifts.
        let lift = |r: &String| r.split(',').rev().nth(5).unwrap().to_owned();
        let step = rows.len() / values.len();
        let mut lifts: Vec<String> = rows.iter().step_by(step).map(lift).collect();
        lifts.sort();
        lifts.dedup();
        assert_eq!(lifts.len(), 5, "{name}: {rows:?}");
        // The fast path too, and a setup for each Mach number.
        assert_eq!(sweep(&all, "0.1", more, true).1, 1, "{name}");
        let (both, setups) = sweep(&all, "0.1, 0.4", more, false);
        assert_eq!((both.len(), setups), (2 * rows.len(), 2), "{name}");
    }
}
