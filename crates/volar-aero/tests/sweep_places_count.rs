//! T3632: a sweep over places of the center of gravity assembles one influence
//! matrix per Mach number (and geometry), whatever it solves: direct states,
//! trims, derivatives, mesh errors, sensitivities, section polars; each row is
//! the row of a sweep over that place alone, byte for byte. One test in its own
//! binary, as the count of assemblies is per process.

use volar_aero::exec::AxisOptions;
use volar_aero::full_assemblies;
use volar_aero::sweep::run_sweep_file;
use volar_testdata::{runs_dir, test_id, workspace_root};

const PLACES: [&str; 3] = ["3.2", "3.45", "3.7"];

/// Rows in an order of their own: the parameters come first in each.
fn sorted(rows: &[String]) -> Vec<String> {
    let mut rows = rows.to_vec();
    rows.sort();
    rows
}

/// The same rows to 1e-9 of each column's peak, or 1e-12 where that is more: a
/// symmetric airplane's side force is rounding.
fn close(rows: &[String], want: &[String]) {
    let numbers = |rows: &[String]| -> Vec<Vec<f64>> {
        let row = |r: &String| r.split(',').map(|c| c.parse().unwrap_or(0.0)).collect();
        rows.iter().map(row).collect()
    };
    let (rows, want) = (numbers(rows), numbers(want));
    assert_eq!(rows.len(), want.len());
    for k in 0..want[0].len() {
        let peak = want.iter().fold(1e-3, |m: f64, r| m.max(r[k].abs()));
        for (a, b) in rows.iter().zip(&want) {
            assert!(
                (a[k] - b[k]).abs() <= 1e-9 * peak,
                "column {k}: {} {}",
                a[k],
                b[k]
            );
        }
    }
}

#[test]
fn places_share_the_matrix() {
    let dir = std::env::temp_dir().join(format!("volar-sweep-places-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let table = workspace_root().join("tests/data/polars/root.csv");
    std::fs::copy(table, dir.join("root.csv")).unwrap();
    let side: String = (1..=5).map(|i| format!("WING, {i}, root.csv\n")).collect();
    std::fs::write(dir.join("bd.polars"), side).unwrap();
    // Its cases trim the controls: only where a sweep names them.
    std::fs::rename(dir.join("bd.run"), dir.join("trims.run")).unwrap();

    let sweep = |places: &str, (head, machs, output): (&str, &str, &str)| {
        let text = format!(
            "[sweep]\nmodel = \"bd.avl\"\n{head}\n\
             [[parameter]]\npath = \"X_cg\"\nvalues = [{places}]\n\
             [[parameter]]\npath = \"Mach\"\nvalues = [{machs}]\n\
             [[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\
             [output]\n{output}\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let before = full_assemblies();
        let csv = run_sweep_file(&dir.join("s.toml"), AxisOptions::default(), None).unwrap();
        assert!(csv.lines().skip(1).all(|r| r.ends_with(',')), "{csv}");
        let rows: Vec<String> = csv.lines().skip(1).map(str::to_string).collect();
        (rows, full_assemblies() - before)
    };
    let trims = "run = \"trims.run\"";
    let one = "0.1";
    let both = "0.1, 0.2";
    let forces = "columns = [\"CL\", \"Cma\", \"Cm\"]";
    let errors = "columns = [\"CL\", \"CDind_mesh_error\"]";
    let slopes = "columns = [\"CL\", \"Cma\"]\nsensitivities = [\"WING.section2.ainc\"]";
    let polars = "run = \"trims.run\"\npolars = \"bd.polars\"";
    for (what, expected) in [
        (("", one, ""), 1),
        (("", both, forces), 2),
        (("", one, errors), 2),
        (("", one, slopes), 1),
        ((trims, one, ""), 1),
        ((trims, both, forces), 2),
        ((trims, one, errors), 2),
        ((trims, one, slopes), 1),
        ((polars, one, forces), 1),
    ] {
        let (rows, built) = sweep(&PLACES.join(", "), what);
        let apart: Vec<String> = (PLACES.iter()).flat_map(|p| sweep(p, what).0).collect();
        assert_eq!(rows, apart, "{what:?}");
        assert_eq!(built, expected, "{what:?}");
    }

    // T3633: with geometries too: one matrix of the first one per Mach number,
    // moved from geometry to geometry, whatever the threads.
    let fin = |head: &str| {
        let path = "[[parameter]]\npath = \"Vertical tail.translate_x\"\nvalues = [0.0, 0.1, 0.2]";
        format!("{head}\n{path}")
    };
    for (head, machs, output, expected) in [
        ("", one, "", 1),
        ("", both, forces, 2),
        ("", one, errors, 2),
        (trims, one, "", 1),
        (trims, both, forces, 2),
        (trims, one, errors, 2),
        (polars, one, forces, 1),
    ] {
        let what = (&*fin(head), machs, output);
        let apart: Vec<Vec<String>> = PLACES.iter().map(|p| sweep(p, what).0).collect();
        for threads in [1, 4] {
            if threads == 1 && output == errors {
                continue; // Four seconds each.
            }
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
            let pool = pool.build().unwrap();
            let (rows, built) = pool.install(|| sweep(&PLACES.join(", "), what));
            assert_eq!(sorted(&rows), sorted(&apart.concat()), "{what:?}");
            assert_eq!(built, expected, "{what:?}, {threads} threads");
        }
        // The fast path, to rounding.
        let fast = fin(&format!("{head}\nfast = true"));
        let (rows, built) = sweep(&PLACES.join(", "), (&fast, machs, output));
        assert!(built <= expected, "{what:?}: {built}");
        close(&sorted(&rows), &sorted(&apart.concat()));
    }

    // A place of its own for each geometry.
    let zip = |shapes: &str, places: &str| {
        let text = format!(
            "[sweep]\nmodel = \"bd.avl\"\nsampling = \"zip\"\n\
             [[parameter]]\npath = \"WING.translate_x\"\nvalues = [{shapes}]\n\
             [[parameter]]\npath = \"X_cg\"\nvalues = [{places}]\n\
             [output]\n{forces}\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let before = full_assemblies();
        let csv = run_sweep_file(&dir.join("s.toml"), AxisOptions::default(), None).unwrap();
        let rows: Vec<String> = csv.lines().skip(1).map(str::to_string).collect();
        (rows, full_assemblies() - before)
    };
    let shapes = ["0.0", "0.1", "0.2"];
    let (rows, built) = zip(&shapes.join(", "), &PLACES.join(", "));
    let apart: Vec<String> = (shapes.iter().zip(PLACES))
        .flat_map(|(s, p)| zip(s, p).0)
        .collect();
    assert_eq!((rows, built), (apart, 1));
    std::fs::remove_dir_all(dir).unwrap();
}
