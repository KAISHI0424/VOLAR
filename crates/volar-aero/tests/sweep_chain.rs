//! T1606/T1609 (plan B8b): a geometry sweep whose rows share one Mach
//! number and reference point chains its setups, each moved from the
//! previous one (`Prepared::into_moved`, or with `fast`
//! `Prepared::into_moved_fast` through the first setup's bordered
//! factors). On b737 with the fin moved: the exact chain's rows equal each
//! edited file's own sweep byte for byte; the fast chain's rows equal each
//! edited file's own fast sweep to 1e-10 of each column's peak, both with
//! design-change sets solved exactly (fewer than `CHAIN_BATCH_MIN` states)
//! and on the fast path. A long fast chain goes on in several strands side by
//! side (T3438): its rows are the same bytes on one thread and on more, and
//! the progress counts them up in order.

use volar_aero::exec::{AxisOptions, CaseValues, case_values};
use volar_aero::sweep::{CHAIN_BATCH_MIN, sweep_file_csv, sweep_file_csv_models_with};
use volar_geom::mesh::Mesh;
use volar_io::avl::{AvlFile, model_value, set_model_value};
use volar_io::sweep::parse_sweep;
use volar_testdata::runs_dir;

struct Case {
    avl: AvlFile,
    mesh: Mesh,
    base: CaseValues,
}

/// b737.avl alone (its run file's cases are trimmed).
fn b737() -> Case {
    let dir = std::env::temp_dir().join(format!(
        "volar-sweep-chain-{}-{:?}",
        volar_testdata::test_id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("b737.avl"), dir.join("b737.avl")).unwrap();
    let case = volar_io::case::load(&dir.join("b737.avl")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let n = case.avl.control_names().len();
    let base = case_values(&case.run, &case.avl.header, n, 0).unwrap();
    Case {
        avl: case.avl,
        mesh,
        base,
    }
}

const OUTPUTS: &str = "[output]\ncolumns = [\"CL\", \"CD\", \"CY\", \"Cl\", \"Cm\", \"Cn\", \
                       \"CLa\", \"Cma\", \"CYb\", \"Clp\", \"Cnr\"]\n";

fn alphas(n: usize) -> String {
    let v: Vec<String> = (0..n).map(|k| format!("{}", k * 2)).collect();
    format!(
        "[[parameter]]\npath = \"alpha\"\nvalues = [{}]\n\
         [[parameter]]\npath = \"beta\"\nvalues = [2]\n",
        v.join(", ")
    )
}

fn fins(c: &Case, n: u32) -> Vec<String> {
    let x0 = model_value(&c.avl, "Fin.translate_x").unwrap();
    (0..n)
        .map(|k| format!("{}", x0 + 0.4 * f64::from(k)))
        .collect()
}

/// The chained sweep: the fin's x outermost, then the alphas.
fn chained(c: &Case, n_alpha: usize, fast: bool) -> Vec<String> {
    chained_along(c, 3, n_alpha, fast, &mut |_, _| {})
}

/// [`chained`] at `n_fin` places of the fin, telling its `progress`.
fn chained_along(
    c: &Case,
    n_fin: u32,
    n_alpha: usize,
    fast: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Vec<String> {
    let fins = fins(c, n_fin);
    swept(c, ("Fin.translate_x", &fins), n_alpha, fast, progress)
}

/// The sweep over the `values` of `path`, then over the alphas.
fn swept(
    c: &Case,
    (path, values): (&str, &[String]),
    n_alpha: usize,
    fast: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Vec<String> {
    let text = format!(
        "[sweep]\nmodel = \"b737.avl\"\n[[parameter]]\npath = \"{path}\"\n\
         values = [{}]\n{}{OUTPUTS}",
        values.join(", "),
        alphas(n_alpha)
    );
    let s = parse_sweep(&text).unwrap();
    let deldes = vec![0.0; c.avl.design_names().len()];
    let csv = sweep_file_csv_models_with(
        &s,
        &c.avl,
        &c.mesh,
        &runs_dir(),
        false,
        &c.base,
        &deldes,
        AxisOptions::default(),
        fast,
        progress,
    )
    .unwrap();
    csv.lines().skip(1).map(str::to_string).collect()
}

/// Each fin position's own sweep of the alphas, on a fresh setup, with
/// the fin's x put in front as the chained sweep writes it.
fn fresh(c: &Case, n_alpha: usize, fast: bool) -> Vec<String> {
    fresh_at(c, ("Fin.translate_x", &fins(c, 3)), n_alpha, fast)
}

/// [`fresh`] for the `values` of `path`.
fn fresh_at(
    c: &Case,
    (path, values): (&str, &[String]),
    n_alpha: usize,
    fast: bool,
) -> Vec<String> {
    let mut rows = Vec::new();
    for x in values {
        let mut avl = c.avl.clone();
        set_model_value(&mut avl, path, x.parse().unwrap()).unwrap();
        let mesh = Mesh::from_avl(&avl, &runs_dir(), false).unwrap();
        let s = parse_sweep(&format!(
            "[sweep]\nmodel = \"b737.avl\"\n{}{OUTPUTS}",
            alphas(n_alpha)
        ))
        .unwrap();
        let deldes = vec![0.0; avl.design_names().len()];
        let csv = sweep_file_csv(
            &s,
            &avl,
            &mesh,
            &c.base,
            &deldes,
            AxisOptions::default(),
            fast,
        )
        .unwrap();
        rows.extend(csv.lines().skip(1).map(|r| format!("{x},{r}")));
    }
    rows
}

fn cells(row: &str) -> Vec<f64> {
    let cells: Vec<&str> = row.split(',').collect();
    assert_eq!(cells.last(), Some(&""), "error cell: {row}");
    cells[..cells.len() - 1]
        .iter()
        .map(|c| c.parse().unwrap())
        .collect()
}

#[test]
fn the_exact_chain_is_each_files_own_sweep() {
    let c = b737();
    for n in [2, CHAIN_BATCH_MIN] {
        let got = chained(&c, n, false);
        let want = fresh(&c, n, false);
        assert_eq!(got.len(), 3 * n);
        assert_eq!(got, want, "{n} alphas");
    }
}

/// T3585: the whole wing scaled, two fifths of the lattice: setups of its own
/// up to 16 states to a geometry (sweep_chain_count.rs), a chain past them.
/// Each time the rows are the edited file's own, byte for byte, on any count
/// of threads, and the progress tells every row once.
#[test]
fn a_scaled_wing_is_each_files_own_sweep() {
    let c = b737();
    let scales = ["1", "1.05", "1.1"].map(str::to_string);
    let wing = ("Wing.scale_x", &scales[..]);
    for (n_alpha, all_told) in [(2, vec![6]), (17, vec![17, 34, 51])] {
        let want = fresh_at(&c, wing, n_alpha, false);
        for threads in [1, 4] {
            let mut told = Vec::new();
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
            let rows = pool.build().unwrap().install(|| {
                let mut tell = |done: usize, total: usize| told.push((done, total));
                swept(&c, wing, n_alpha, false, &mut tell)
            });
            assert!(rows == want, "{n_alpha} alphas on {threads} threads");
            let total = 3 * n_alpha;
            if (n_alpha, threads) == (2, 1) {
                assert_eq!(told, [(2, total), (4, total), (6, total)]);
            } else {
                let all: Vec<_> = all_told.iter().map(|&k| (k, total)).collect();
                assert_eq!(told, all, "{n_alpha} alphas on {threads} threads");
            }
        }
    }
}

#[test]
fn the_fast_chain_is_each_files_own_fast_sweep_to_round_off() {
    let c = b737();
    // Fewer states than CHAIN_BATCH_MIN: solved exactly on the moved
    // setup; at least CHAIN_BATCH_MIN: on the fast path.
    for n in [CHAIN_BATCH_MIN - 1, CHAIN_BATCH_MIN + 1] {
        let got: Vec<Vec<f64>> = chained(&c, n, true).iter().map(|r| cells(r)).collect();
        let want: Vec<Vec<f64>> = fresh(&c, n, true).iter().map(|r| cells(r)).collect();
        assert_eq!(got.len(), 3 * n);
        assert_eq!(got.len(), want.len());
        let width = want[0].len();
        for col in 0..width {
            let peak = want.iter().fold(0.0f64, |m, r| m.max(r[col].abs()));
            for (g, w) in got.iter().zip(&want) {
                assert_eq!(g.len(), width);
                let gap = (g[col] - w[col]).abs();
                assert!(
                    gap <= 1e-10 * peak,
                    "{n} alphas, column {col}: {} vs {} (peak {peak})",
                    g[col],
                    w[col]
                );
            }
        }
        // The fin's position really changes the yaw damping (Cnr).
        let cnr: Vec<f64> = got.iter().step_by(n).map(|r| r[13]).collect();
        assert!(
            cnr.windows(2).all(|w| (w[0] - w[1]).abs() > 1e-4),
            "{cnr:?}"
        );
    }
}

/// T1610: with the Mach number swept too, the rows of each Mach number are a
/// chain of their own: the sweep's rows at a Mach number are the sweep of
/// that Mach number alone's, byte for byte (exact) or to 1e-10 of each
/// column's peak (fast), whichever parameter is outermost. The progress
/// goes up to every row.
#[test]
fn each_mach_number_has_a_chain_of_its_own() {
    let c = b737();
    let deldes = vec![0.0; c.avl.design_names().len()];
    let parameter =
        |path: &str, v: &str| format!("[[parameter]]\npath = \"{path}\"\nvalues = [{v}]\n");
    let run = |parameters: &str, fast: bool| -> Vec<String> {
        let s = parse_sweep(&format!(
            "[sweep]\nmodel = \"b737.avl\"\nsampling = \"factorial\"\n{parameters}{OUTPUTS}"
        ))
        .unwrap();
        let mut seen = Vec::new();
        let csv = sweep_file_csv_models_with(
            &s,
            &c.avl,
            &c.mesh,
            &runs_dir(),
            false,
            &c.base,
            &deldes,
            AxisOptions::default(),
            fast,
            &mut |n, of| seen.push((n, of)),
        )
        .unwrap();
        let rows: Vec<String> = csv.lines().skip(1).map(str::to_string).collect();
        assert!(seen.is_sorted() && seen.last() == Some(&(rows.len(), rows.len())));
        rows
    };
    let fin = parameter("Fin.translate_x", &fins(&c, 3).join(", "));
    let machs = ["0.2", "0.3"];
    let mach = parameter("Mach", &machs.join(", "));
    for (n, fast) in [(2, false), (2, true), (CHAIN_BATCH_MIN, true)] {
        let alpha = alphas(n);
        // Fin outermost, Mach innermost; and Mach outermost.
        let inner = run(&format!("{fin}{alpha}{mach}"), fast);
        let outer = run(&format!("{mach}{fin}{alpha}"), fast);
        assert_eq!((inner.len(), outer.len()), (6 * n, 6 * n));
        for (k, m) in machs.iter().enumerate() {
            let one = parameter("Mach", m);
            let want_inner = run(&format!("{fin}{alpha}{one}"), fast);
            let want_outer = run(&format!("{one}{fin}{alpha}"), fast);
            let got_inner: Vec<String> = inner.iter().skip(k).step_by(2).cloned().collect();
            let got_outer = outer[3 * n * k..][..3 * n].to_vec();
            for (got, want) in [(got_inner, want_inner), (got_outer, want_outer)] {
                if !fast {
                    assert_eq!(got, want, "Mach {m}");
                    continue;
                }
                let got: Vec<Vec<f64>> = got.iter().map(|r| cells(r)).collect();
                let want: Vec<Vec<f64>> = want.iter().map(|r| cells(r)).collect();
                for col in 0..want[0].len() {
                    let peak = want.iter().fold(0.0f64, |m, r| m.max(r[col].abs()));
                    for (g, w) in got.iter().zip(&want) {
                        let gap = (g[col] - w[col]).abs();
                        assert!(gap <= 1e-10 * peak, "Mach {m}, column {col}: {g:?} {w:?}");
                    }
                }
            }
        }
        // The Mach number changes the rows.
        assert_ne!(cells(&outer[0])[4], cells(&outer[3 * n])[4]);
    }
}

/// T3438: ten places of the fin make a strand for each of up to three
/// threads; with one alpha at each (an exact state) and with a batch on the
/// fast path. In a pool of one thread there is one strand.
#[test]
fn a_fast_chains_rows_do_not_depend_on_the_threads() {
    let c = b737();
    for n_alpha in [1, CHAIN_BATCH_MIN] {
        let run = |threads: usize| {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .unwrap();
            let mut told = Vec::new();
            let rows = pool
                .install(|| chained_along(&c, 10, n_alpha, true, &mut |n, of| told.push((n, of))));
            let all = 10 * n_alpha;
            let want: Vec<_> = (1..=10).map(|k| (k * n_alpha, all)).collect();
            assert_eq!(told, want, "{threads} threads");
            rows
        };
        let one = run(1);
        assert_eq!(one.len(), 10 * n_alpha);
        for threads in [2, 3, 8] {
            assert_eq!(run(threads), one, "{threads} threads");
        }
    }
}
