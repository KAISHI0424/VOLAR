//! T3603: a sweep with sensitivity columns holds the setup of one Mach number
//! at a time. In a file of its own, as solve_memory.rs is.

use volar_aero::exec::AxisOptions;
use volar_aero::sweep::run_sweep_file;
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
    std::fs::remove_dir_all(&dir).unwrap();
}
