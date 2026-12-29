//! T3118, T3583: the peak memory of an exact grid with one state per setup,
//! or a few, whose setups hold no velocity matrices. In a file of its own, as
//! solve_memory.rs is; the fast grid's is in setup_memory.rs.

use volar_aero::OperatingPoint;
use volar_aero::sweep::solve_grid;
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_testdata::runs_dir;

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

/// The bytes still held after `f`, the most held during it beyond those
/// before it (where Linux gives them), and its value.
fn measured<T>(f: impl FnOnce() -> T) -> (Option<[usize; 2]>, T) {
    // Starts the peak again from what is held now.
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let before = in_memory();
    let out = f();
    let held = before.zip(in_memory()).map(|([before, _], [now, peak])| {
        [now.saturating_sub(before), peak.saturating_sub(before)]
    });
    (held, out)
}

#[test]
fn an_exact_grid_holds_no_velocity_matrices() {
    let path = runs_dir().join("b737.avl");
    let case = volar_io::case::load(&path).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let points: Vec<_> = (0..8)
        .map(|k| OperatingPoint {
            alpha: 0.05,
            beta: 0.0,
            wrot: Vec3::ZERO,
            delcon: vec![0.0; mesh.n_controls],
            mach: 0.1 * f64::from(k),
            xyz_ref: case.avl.header.xyz_ref,
            cdref: 0.0,
        })
        .collect();
    let deldes = vec![0.0; mesh.n_designs];
    let (held, (results, setups)) =
        measured(|| solve_grid(&case.avl, &mesh, &points, &deldes, false));
    assert!(results.iter().all(Result::is_ok));
    assert_eq!(setups, 8);
    eprintln!("eight Mach numbers: {held:?}");
    // Each thread builds a setup: the velocity matrices alone would be 48
    // bytes per pair of vortices, the AIC and its factors are 32 at the most.
    // The rest is the results, too much beside the setups of few threads.
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let all = threads.min(8) * 72 * mesh.vortices.len().pow(2);
    assert!(
        threads < 4 || held.is_none_or(|[_, peak]| 4 * peak < 3 * all),
        "{held:?} {threads}"
    );
    drop(results);

    // T3583: three states each.
    let points: Vec<_> = (points.iter())
        .flat_map(|p| {
            let at = |k: i32| OperatingPoint {
                alpha: 0.02 * f64::from(k),
                ..p.clone()
            };
            [at(0), at(1), at(2)]
        })
        .collect();
    let (held, (results, setups)) =
        measured(|| solve_grid(&case.avl, &mesh, &points, &deldes, false));
    assert!(results.iter().all(Result::is_ok));
    assert_eq!((results.len(), setups), (24, 8));
    eprintln!("with three states each: {held:?}");
    assert!(
        threads < 4 || held.is_none_or(|[_, peak]| 4 * peak < 3 * all),
        "{held:?} {threads}"
    );
}
