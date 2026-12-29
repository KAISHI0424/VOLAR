//! T1606: a geometry sweep whose rows share one Mach number and reference
//! point assembles the AIC matrix in full once (the first group's setup;
//! later groups update it, `Prepared::into_moved` and `into_moved_fast`),
//! exact and fast; with the Mach number swept too, once for each Mach number
//! (T1610); when each geometry has a Mach number of its own, the groups are
//! solved apart and each setup assembles in full. One test in its own binary, as
//! the count is per process.

use volar_aero::exec::{AxisOptions, case_values};
use volar_aero::full_assemblies;
use volar_aero::sweep::sweep_file_csv_models_with;
use volar_geom::mesh::Mesh;
use volar_io::avl::model_value;
use volar_io::sweep::parse_sweep;
use volar_testdata::runs_dir;

#[test]
fn a_chained_sweep_assembles_once() {
    let dir = std::env::temp_dir().join(format!(
        "volar-sweep-chain-count-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("b737.avl"), dir.join("b737.avl")).unwrap();
    let case = volar_io::case::load(&dir.join("b737.avl")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let base = case_values(
        &case.run,
        &case.avl.header,
        case.avl.control_names().len(),
        0,
    )
    .unwrap();
    let deldes = vec![0.0; case.avl.design_names().len()];
    let x0 = model_value(&case.avl, "Fin.translate_x").unwrap();
    let fins: Vec<String> = (0..4)
        .map(|k| format!("{}", x0 + 0.3 * f64::from(k)))
        .collect();
    let run = |s: &volar_io::sweep::SweepFile, fast: bool| {
        sweep_file_csv_models_with(
            s,
            &case.avl,
            &mesh,
            &runs_dir(),
            false,
            &base,
            &deldes,
            AxisOptions::default(),
            fast,
            &mut |_, _| {},
        )
        .unwrap()
    };
    let count = |mach: &str, fast: bool| {
        let s = parse_sweep(&format!(
            "[sweep]\nmodel = \"b737.avl\"\nsampling = \"factorial\"\n[[parameter]]\npath = \"Fin.translate_x\"\n\
             values = [{}]\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2, 4, 6, 8]\n\
             [[parameter]]\npath = \"Mach\"\nvalues = [{mach}]\n",
            fins.join(", ")
        ))
        .unwrap();
        let before = full_assemblies();
        let csv = run(&s, fast);
        assert!(csv.lines().skip(1).all(|r| r.ends_with(',')), "{csv}");
        full_assemblies() - before
    };
    assert_eq!(count("0.3", false), 1);
    assert_eq!(count("0.3", true), 1);
    // Two Mach numbers: a chain of the 4 fin positions for each.
    assert_eq!(count("0.2, 0.3", false), 2);
    assert_eq!(count("0.2, 0.3", true), 2);
    // T3585: the wing is two fifths of the lattice: exact, with up to 16 states
    // to a geometry, it has setups of its own; with more, or fast, a chain.
    let wings = |states: i32, fast: bool| {
        let alphas: Vec<String> = (0..states).map(|k| format!("{}", k - 8)).collect();
        let s = parse_sweep(&format!(
            "[sweep]\nmodel = \"b737.avl\"\n[[parameter]]\npath = \"Wing.scale_x\"\n\
             values = [1, 1.05, 1.1]\n[[parameter]]\npath = \"alpha\"\nvalues = [{}]\n",
            alphas.join(", ")
        ))
        .unwrap();
        let before = full_assemblies();
        let csv = run(&s, fast);
        assert!(csv.lines().skip(1).all(|r| r.ends_with(',')), "{csv}");
        full_assemblies() - before
    };
    assert_eq!(
        [wings(1, false), wings(16, false), wings(17, false)],
        [3, 3, 1]
    );
    assert_eq!([wings(1, true), wings(16, true)], [1, 1]);
    // A Mach number for each fin position: nothing to chain.
    let zip = parse_sweep(&format!(
        "[sweep]\nmodel = \"b737.avl\"\nsampling = \"zip\"\n[[parameter]]\npath = \"Fin.translate_x\"\n\
         values = [{}]\n[[parameter]]\npath = \"Mach\"\nvalues = [0.1, 0.2, 0.3, 0.4]\n",
        fins.join(", ")
    ))
    .unwrap();
    for fast in [false, true] {
        let before = full_assemblies();
        let csv = run(&zip, fast);
        assert_eq!(csv.lines().count(), 5);
        assert_eq!(full_assemblies() - before, 4, "fast {fast}");
    }
}
