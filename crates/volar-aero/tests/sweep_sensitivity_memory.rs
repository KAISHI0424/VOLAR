//! T3603: a sweep with sensitivity columns holds the setup of one Mach number
//! at a time, T3604: and those of no more geometries than 4 GB hold. One test
//! in a file of its own, as solve_memory.rs is.

use volar_aero::exec::AxisOptions;
use volar_aero::sweep::{run_sweep_file, run_sweep_file_with};
use volar_testdata::{runs_dir, test_id};

/// The bytes in memory now and the most there were (`VmRSS`, `VmHWM`), or
/// `None` where there is no /proc.
fn in_memory() -> Option<[usize; 2]> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb = |key: &str| {
        let line = text.lines().find_map(|l| l.strip_prefix(key))?;
        line.trim().strip_suffix(" kB")?.parse::<usize>().ok()
    };
    Some([kb("VmRSS:")? * 1024, kb("VmHWM:")? * 1024])
}

/// The most bytes held during `f` beyond those before it (where Linux gives
/// them), and its value.
fn peak<T>(f: impl FnOnce() -> T) -> (Option<usize>, T) {
    // Starts the peak again from what is held now.
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let before = in_memory();
    let out = f();
    let most = before.zip(in_memory());
    (most.map(|([b, _], [_, p])| p.saturating_sub(b)), out)
}

#[test]
fn the_setups_of_several_mach_numbers_are_not_held_together() {
    let dir = std::env::temp_dir().join(format!("volar-sens-memory-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["b737.avl", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let sweep = |machs: &[f64], fast: bool| {
        let text = format!(
            "[sweep]\nmodel = \"b737.avl\"\nfast = {fast}\nsampling = \"factorial\"\n\
             [[parameter]]\npath = \"Mach\"\nvalues = {machs:?}\n\
             [[parameter]]\npath = \"alpha\"\nvalues = [1.0, 3.0]\n\
             [output]\ncolumns = [\"CL\"]\nsensitivities = [\"Stab.angle\"]\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let (peak, csv) =
            peak(|| run_sweep_file(&dir.join("s.toml"), AxisOptions::default(), None));
        let rows: Vec<String> = csv.unwrap().lines().skip(1).map(str::to_string).collect();
        assert_eq!(rows.len(), 2 * machs.len());
        assert!(rows.iter().all(|r| r.ends_with(',')), "{rows:?}");
        (peak, rows)
    };
    // 64 bytes per pair of b737's 1505 vortices.
    let setup = 64 * 1505 * 1505;
    let machs = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5];
    for fast in [false, true] {
        let (one, _) = sweep(&machs[..1], fast);
        let (all, rows) = sweep(&machs, fast);
        eprintln!("fast {fast}: one Mach number {one:?}, six {all:?}, a setup {setup}");
        // Held together, the five others would add five setups.
        assert!(
            one.zip(all)
                .is_none_or(|(one, all)| all < one + 3 * setup / 2),
            "fast {fast}: {one:?} {all:?}"
        );
        // Each Mach number's rows are those of a sweep of it alone.
        assert_eq!(rows[4..6], sweep(&machs[2..3], fast).1);
    }
    a_large_lattice_solves_fewer_geometries_at_a_time(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3604: seen in the progress, which is told after each few geometries. No
/// setup is built at this Mach number, so that costs nothing.
fn a_large_lattice_solves_fewer_geometries_at_a_time(dir: &std::path::Path) {
    let steps = |chordwise: usize, sensitivities: &str| {
        let model = format!(
            "Wing\n1.2\n0 0 0\n10 1 10\n0 0 0\n\
             SURFACE\nWING\n{chordwise} 1.0 50 1.0\nYDUPLICATE\n0\n\
             SECTION\n0 0 0 1 0\nSECTION\n0 5 0 1 0\n"
        );
        std::fs::write(dir.join("wing.avl"), model).unwrap();
        let text = format!(
            "[sweep]\nmodel = \"wing.avl\"\n\
             [[parameter]]\npath = \"WING.section2.chord\"\n\
             values = [0.5, 0.6, 0.7, 0.8, 0.9]\n\
             [output]\ncolumns = [\"CL\"]\n{sensitivities}"
        );
        std::fs::write(dir.join("w.toml"), text).unwrap();
        let mut told = Vec::new();
        let path = dir.join("w.toml");
        let mut progress = |done, _| told.push(done);
        let csv = run_sweep_file_with(&path, AxisOptions::default(), None, &mut progress);
        let csv = csv.unwrap();
        let failed = |r: &str| r.contains("Mach 1.2 is outside the subsonic range");
        assert!(csv.lines().skip(1).all(failed), "{csv}");
        told
    };
    let threads = rayon::current_num_threads();
    let of =
        |n: usize| -> Vec<usize> { (1..=5usize.div_ceil(n)).map(|k| (k * n).min(5)).collect() };
    // 4000 vortices, 2 GB a geometry.
    let with = "sensitivities = [\"WING.section1.chord\"]\n";
    assert_eq!(steps(40, with), of(threads.min(2)));
    // 1000 vortices: 128 MB.
    assert_eq!(steps(10, with), of(threads.min(33)));
}
