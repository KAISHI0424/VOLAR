//! T3620: a point of a sweep with section polars costs its trim and nothing
//! more: how many strips clamped and the wave drag's share come from the last
//! solve. One test in its own binary, as the count is per process.
//! (`crates/volar-cli/tests/sweep_polars.rs` compares the cells with `volar
//! trim --polars`, whose own come from solves of their own.)

use volar_aero::exec::velocity_sums;
use volar_aero::sweep::run_sweep_file;
use volar_testdata::{runs_dir, test_id, workspace_root};

#[test]
fn a_point_costs_its_trim() {
    let dir = std::env::temp_dir().join(format!("volar-polar-count-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("testcdcl-section.avl"), dir.join("w.avl")).unwrap();
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("section.run"), dir.join("w.run")).unwrap();
    std::fs::copy(data.join("section.polars"), dir.join("w.polars")).unwrap();
    for name in ["root.csv", "tip.csv"] {
        std::fs::copy(data.join(name), dir.join(name)).unwrap();
    }
    for wave in ["", "wave_drag = 0.87\n"] {
        let text = format!(
            "[sweep]\nmodel = \"w.avl\"\npolars = \"w.polars\"\n{wave}\
             [[parameter]]\npath = \"alpha\"\nvalues = [-4, 2, 13]\n\
             [[parameter]]\npath = \"Mach\"\nvalues = [0, 0.8]\n\
             [output]\ncolumns = [\"CD\"]\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let before = velocity_sums();
        let csv = run_sweep_file(&dir.join("s.toml"), Default::default(), None).unwrap();
        let sums = velocity_sums() - before;
        let mut lines = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
        let head = lines.next().unwrap();
        let at = |name: &str| head.iter().position(|c| *c == name).unwrap();
        let rows: Vec<_> = lines.collect();
        assert_eq!(rows.len(), 6);
        assert_eq!(head.contains(&"cdw"), !wave.is_empty());
        // A trim solves its start and each step.
        let solves: usize = (rows.iter())
            .map(|r| 1 + r[at("iterations")].parse::<usize>().unwrap())
            .sum();
        assert!(solves > rows.len(), "{csv}");
        assert_eq!(sums, solves, "{csv}");
        // There was something to count.
        assert!(rows.iter().any(|r| r[at("clamped")] != "0"), "{csv}");
        if !wave.is_empty() {
            let cdw = |r: &Vec<&str>| r[at("cdw")].parse::<f64>().unwrap();
            assert!(rows.iter().any(|r| cdw(r) > 1e-4), "{csv}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
