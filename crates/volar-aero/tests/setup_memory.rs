//! T1062: the bytes a setup (`Prepared`) holds, as `Prepared::memory` gives
//! them and as Linux counts the program's memory, and the peak of a grid
//! sweep (docs/performance.md). One test, since Linux counts the whole
//! program.

use volar_aero::sweep::solve_grid;
use volar_aero::{OperatingPoint, Prepared};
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
fn a_setup_holds_64_bytes_per_pair_of_vortices() {
    let path = runs_dir().join("b737.avl");
    let case = volar_io::case::load(&path).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let pairs = mesh.vortices.len().pow(2);
    let xyz = case.avl.header.xyz_ref;
    // T3399: each thread keeps about 1 MB for the matrix products it takes
    // part in; those are no setup's.
    let n = 700_usize;
    let rows: Vec<f64> = (0..n * n)
        .map(|k| 1.0 / (1 + (k / n).abs_diff(k % n)) as f64)
        .collect();
    volar_aero::linsolve::Lu::from_rows(n, &rows).unwrap();
    let (held, setup) = measured(|| Prepared::new(&case.avl, &mesh, 0.0, xyz, xyz).unwrap());
    let memory = setup.memory();
    assert_eq!(memory.velocities, 48 * pairs);
    assert_eq!(memory.aic, 8 * pairs);
    assert_eq!(memory.lu, 8 * pairs);
    assert_eq!(memory.total(), 64 * pairs);
    assert_eq!(memory.total() / 1_000_000, 144);
    eprintln!("a setup: {held:?}");
    if let Some([held, _]) = held {
        let part = held as f64 / memory.total() as f64;
        assert!((0.98..1.06).contains(&part), "{held} {memory:?}");
    }

    // A setup at another reference point shares the matrices.
    let (more, moved) = measured(|| {
        setup
            .moved_to(&case.avl, &mesh, [xyz[0] + 1.0, xyz[1], xyz[2]])
            .unwrap()
    });
    assert_eq!(moved.memory(), memory);
    eprintln!("moved: {more:?}");
    assert!(
        more.is_none_or(|[m, _]| m < memory.total() / 50),
        "{more:?}"
    );
    drop((moved, setup));

    // The grid's peak: a fast grid over eight reference points stays below
    // one and a half setups (5.6 when each point had its own velocities).
    let base = OperatingPoint {
        alpha: 0.05,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: 0.0,
        xyz_ref: xyz,
        cdref: 0.0,
    };
    let points: Vec<_> = (0..8)
        .map(|k| {
            let mut p = base.clone();
            p.xyz_ref[0] += f64::from(k);
            p
        })
        .collect();
    let deldes = vec![0.0; mesh.n_designs];
    let (peak, (results, setups)) =
        measured(|| solve_grid(&case.avl, &mesh, &points, &deldes, true));
    assert!(results.iter().all(Result::is_ok));
    assert_eq!(setups, 1);
    eprintln!("the grid: {peak:?}");
    assert!(
        peak.is_none_or(|[_, p]| 2 * p < 3 * memory.total()),
        "{peak:?}"
    );
    drop(results);

    // T2814: over eight Mach numbers each thread builds a setup of its own,
    // which holds only the AIC and its factors (a quarter of a setup) while it is
    // built, and none of the matrices after. The rest of the peak is the
    // results, too much beside the setups of a few threads.
    let points: Vec<_> = (0..8)
        .map(|k| {
            let mut p = base.clone();
            p.mach = 0.1 * f64::from(k);
            p
        })
        .collect();
    let (peak, (results, setups)) =
        measured(|| solve_grid(&case.avl, &mesh, &points, &deldes, true));
    assert!(results.iter().all(Result::is_ok));
    assert_eq!(setups, 8);
    eprintln!("eight Mach numbers: {peak:?}");
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let all = threads.min(8) * memory.total();
    assert!(
        threads < 4 || peak.is_none_or(|[_, p]| 4 * p < 3 * all),
        "{peak:?} {threads}"
    );
}
