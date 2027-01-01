//! T1257: docs/sweep.md's documented example runs end to end. The page's
//! first TOML block (b737 with its mass and run files, alpha and beta as
//! run-case parameters, `Wing.section2.chord` as a model path) is written
//! beside copies of b737's files and goes through `run_sweep_file`, so the
//! page cannot drift from what the runner accepts. b737's run case 1
//! trims the elevator to Cm = 0 (`elevator -> Cm pitchmom`) and alpha is
//! a parameter, so every point is trimmed in the elevator alone (T1553).

use volar_aero::AxisOptions;
use volar_aero::sweep::{read_sweep_file_csv, run_sweep_file};
use volar_testdata::{runs_dir, workspace_root};

/// The first ```toml block of docs/sweep.md, without its `samples` and
/// `seed` lines (they go with `sampling = "lhs"`, which the example
/// names only in a comment; volar-io's sweep_write.rs drops them the same
/// way).
fn example() -> String {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let start = page.find("```toml\n").expect("a TOML block") + "```toml\n".len();
    let len = page[start..].find("```").expect("its end");
    page[start..start + len]
        .lines()
        .filter(|l| !l.starts_with("samples") && !l.starts_with("seed"))
        .map(|l| format!("{l}\n"))
        .collect()
}

#[test]
fn the_documented_example_solves() {
    let text = example();
    let sweep = volar_io::sweep::parse_sweep(&text).unwrap();
    let count = sweep.point_count().unwrap();
    assert_eq!(count, 3 * 5 * 5);
    let dir = std::env::temp_dir().join(format!("volar-sweep-doc-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let p = f.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        // b737's own files and its airfoils.
        if name.starts_with("b737") || name.ends_with(".dat") {
            std::fs::copy(&p, dir.join(&name)).unwrap();
        }
    }
    std::fs::write(dir.join("sweep.toml"), &text).unwrap();
    let csv = run_sweep_file(&dir.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    // T1847: the header the page states under the block.
    let page = page();
    assert_eq!(
        csv.lines().next(),
        Some(stated_header(&page, page.find("```toml\n").unwrap() + "```toml\n".len()).as_str())
    );
    let table = read_sweep_file_csv(&csv).unwrap();
    assert_eq!(table.parameters, ["alpha", "beta", "Wing.section2.chord"]);
    assert_eq!(
        table.outputs,
        ["CL", "CD", "Cm", "iterations", "trim(elevator)"]
    );
    assert_eq!(table.rows.len(), count);
    for r in &table.rows {
        // Every point trims (even at chord 0, a pointed section), and the
        // elevator holds Cm at zero.
        let v = r
            .result
            .as_ref()
            .unwrap_or_else(|e| panic!("{:?}: {e}", r.values));
        assert!(v[2].abs() < 1e-9, "{r:?}");
    }
    // The chord moves the geometry: at alpha 4, beta 0 each of the five
    // chords gives its own CL.
    let mut cl: Vec<u64> = table
        .rows
        .iter()
        .filter(|r| r.values[0] == 4.0 && r.values[1] == 0.0)
        .map(|r| r.result.as_ref().unwrap()[0].to_bits())
        .collect();
    cl.sort_unstable();
    cl.dedup();
    assert_eq!(cl.len(), 5);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1566: docs/sweep.md's ```toml block that holds `sampling = "NAME"`.
fn sampling_example(name: &str) -> String {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let key = format!("sampling = \"{name}\"\n");
    let mut at = 0;
    while let Some(k) = page[at..].find("```toml\n") {
        let start = at + k + "```toml\n".len();
        let end = start + page[start..].find("```").expect("its end");
        if page[start..end].contains(&key) && page[start..end].contains("model = \"sub.avl\"") {
            return page[start..end].to_string();
        }
        at = end;
    }
    panic!("no {name} example");
}

/// T1566: each sampling example runs on a copy of the sub sample: its
/// rows are its points, in order, and every point solves.
fn run_example(
    name: &str,
) -> (
    volar_io::sweep::SweepFile,
    volar_aero::sweep::SweepFileTable,
) {
    let text = sampling_example(name);
    let sweep = volar_io::sweep::parse_sweep(&text).unwrap();
    let dir =
        std::env::temp_dir().join(format!("volar-sweep-{name}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/sweepfile");
    for f in ["sub.avl", "sub.run", "sub.dat"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    std::fs::write(dir.join("sweep.toml"), &text).unwrap();
    let csv = run_sweep_file(&dir.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    let page = page();
    assert_eq!(
        csv.lines().next(),
        Some(stated_header(&page, page.find(&text).unwrap()).as_str()),
        "{name}"
    );
    let table = read_sweep_file_csv(&csv).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(table.parameters, ["alpha", "rudder"]);
    assert_eq!(table.rows.len(), sweep.point_count().unwrap());
    let points = sweep.points();
    for (r, p) in table.rows.iter().zip(&points) {
        assert_eq!(
            r.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            p.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        assert!(r.result.is_ok(), "{name} {r:?}");
    }
    (sweep, table)
}

#[test]
fn the_zip_example_takes_the_values_together() {
    let (_, table) = run_example("zip");
    let values: Vec<Vec<f64>> = table.rows.iter().map(|r| r.values.clone()).collect();
    assert_eq!(values, [[-2.0, 0.0], [0.0, 3.0], [4.0, 6.0]]);
}

#[test]
fn the_lhs_example_starts_where_the_page_says() {
    let (sweep, table) = run_example("lhs");
    assert_eq!(table.rows.len(), 4);
    // "Its first point is alpha = A, rudder = R" on the page, bit for bit.
    let page = volar_testdata::doc_text("docs/sweep.md").replace('\n', " ");
    let at = page
        .find("Its first point is alpha = ")
        .expect("the stated point")
        + "Its first point is alpha = ".len();
    let rest = &page[at..];
    let alpha: f64 = rest[..rest.find(',').unwrap()].parse().unwrap();
    let r = &rest[rest.find("rudder = ").unwrap() + "rudder = ".len()..];
    let rudder: f64 = r[..r.find(' ').unwrap()].parse().unwrap();
    assert_eq!(sweep.points()[0], [alpha, rudder]);
    assert_eq!(table.rows[0].values, [alpha, rudder]);
    // Each parameter: one point per stratum of its range.
    for (k, (lo, hi)) in [(-2.0, 4.0), (0.0, 6.0)].into_iter().enumerate() {
        let mut strata: Vec<usize> = table
            .rows
            .iter()
            .map(|row| ((row.values[k] - lo) / (hi - lo) * 4.0) as usize)
            .collect();
        strata.sort_unstable();
        assert_eq!(strata, [0, 1, 2, 3]);
    }
}

#[test]
fn the_factorial_example_takes_every_combination() {
    let (sweep, table) = run_example("factorial");
    assert_eq!(table.rows.len(), 12);
    let page = volar_testdata::doc_text("docs/sweep.md").replace('\n', " ");
    assert!(page.contains("so the sweep has 4 x 3 = 12 points"));
    // The step range's last value: past stop by rounding only, kept.
    let alphas: Vec<f64> = sweep.points().iter().map(|p| p[0]).step_by(3).collect();
    assert_eq!(alphas, [0.0, 0.1, 0.2, 0.1 + 0.1 + 0.1]);
    assert_eq!(alphas[3], 0.30000000000000004);
    assert!(page.contains("add up to 0.30000000000000004, past 0.3 only by rounding"));
    let rudders: Vec<f64> = sweep.points()[..3].iter().map(|p| p[1]).collect();
    assert_eq!(rudders, [0.0, 2.5, 5.0]);
}

/// T1845: docs/sweep.md's `[[derived]]` example on the sub sample.
fn derived_example() -> String {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let mut at = 0;
    while let Some(k) = page[at..].find("```toml\n") {
        let start = at + k + "```toml\n".len();
        let end = start + page[start..].find("```").expect("its end");
        if page[start..end].contains("[[derived]]")
            && page[start..end].contains("model = \"sub.avl\"")
        {
            return page[start..end].to_string();
        }
        at = end;
    }
    panic!("no derived example on sub.avl");
}

fn sub_rows(text: &str, tag: &str) -> volar_aero::sweep::SweepFileTable {
    let dir = std::env::temp_dir().join(format!("volar-sweep-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/sweepfile");
    for f in ["sub.avl", "sub.run", "sub.dat"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let csv = run_sweep_file(&dir.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    // T1847: a block of the page states its header under it.
    let page = page();
    if let Some(at) = page.find(text) {
        assert_eq!(
            csv.lines().next(),
            Some(stated_header(&page, at).as_str()),
            "{tag}"
        );
    }
    read_sweep_file_csv(&csv).unwrap()
}

#[test]
fn the_derived_example_equals_a_zip_sweep_by_hand() {
    let text = derived_example();
    let derived = sub_rows(&text, "derived");
    assert_eq!(derived.parameters, ["Bref", "Sref"]);
    assert_eq!(derived.rows.len(), 3);
    // The same points by hand: Sref = 0.05 * Bref as a second parameter.
    let srefs: Vec<String> = [4.0f64, 5.0, 6.0]
        .iter()
        .map(|b| format!("{:?}", 0.05 * b))
        .collect();
    let by_hand = text
        .replace("case = 1\n", "case = 1\nsampling = \"zip\"\n")
        .replace(
            "[[derived]]\npath = \"Sref\"\nexpr = \"0.05 * Bref\"\n",
            &format!(
                "[[parameter]]\npath = \"Sref\"\nvalues = [{}]\n",
                srefs.join(", ")
            ),
        );
    assert_ne!(by_hand, text);
    let zip = sub_rows(&by_hand, "derived-zip");
    assert_eq!(zip.parameters, ["Bref", "Sref"]);
    for (d, z) in derived.rows.iter().zip(&zip.rows) {
        assert_eq!(d.values, z.values);
        let (d, z) = (d.result.as_ref().unwrap(), z.result.as_ref().unwrap());
        assert_eq!(
            d.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            z.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
    }
    // The reference area changes the coefficients: three different CLs.
    let mut cl: Vec<u64> = derived
        .rows
        .iter()
        .map(|r| r.result.as_ref().unwrap()[0].to_bits())
        .collect();
    cl.dedup();
    assert_eq!(cl.len(), 3);
}

/// T1846: docs/sweep.md's sensitivities example on the sub sample.
fn sensitivity_example() -> String {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let mut at = 0;
    while let Some(k) = page[at..].find("```toml\n") {
        let start = at + k + "```toml\n".len();
        let end = start + page[start..].find("```").expect("its end");
        if page[start..end].contains("sensitivities = ")
            && page[start..end].contains("model = \"sub.avl\"")
        {
            return page[start..end].to_string();
        }
        at = end;
    }
    panic!("no sensitivities example on sub.avl");
}

#[test]
fn the_sensitivity_example_gives_minus_the_coefficient_over_sref() {
    let table = sub_rows(&sensitivity_example(), "sens");
    assert_eq!(table.parameters, ["alpha"]);
    assert_eq!(
        table.outputs,
        ["CL", "Cn", "d(CL)/d(Sref)", "d(Cn)/d(Sref)"]
    );
    assert_eq!(table.rows.len(), 2);
    let sref = 0.25;
    for r in &table.rows {
        let v = r.result.as_ref().unwrap();
        for (c, d) in [(v[0], v[2]), (v[1], v[3])] {
            assert!(
                (d - (-c / sref)).abs() <= 1e-6 * (c / sref).abs().max(1e-12),
                "{r:?}"
            );
        }
    }
    let first = table.rows[0].result.as_ref().unwrap()[2];
    let page = volar_testdata::doc_text("docs/sweep.md").replace('\n', " ");
    let at = page.find("d(CL)/d(Sref) = ").expect("the stated value") + "d(CL)/d(Sref) = ".len();
    let stated = &page[at..at + page[at..].find(' ').unwrap()];
    assert_eq!(stated, format!("{first:.6}"), "the page's row-1 value");
}

/// docs/sweep.md with LF line ends.
fn page() -> String {
    volar_testdata::doc_text("docs/sweep.md")
}

/// T1847: the "CSV header: `...`" line the page states after the ```toml
/// block whose text starts at `at` (before the next block).
fn stated_header(page: &str, at: usize) -> String {
    let close = at + page[at..].find("```").expect("its end") + 3;
    let next = page[close..]
        .find("```toml\n")
        .map_or(page.len(), |k| close + k);
    let rest = &page[close..next];
    let k = rest
        .find("CSV header: `")
        .unwrap_or_else(|| panic!("no CSV header stated after the block at {at}"))
        + "CSV header: `".len();
    rest[k..k + rest[k..].find('`').unwrap()].to_string()
}

#[test]
fn the_trimmed_example_trims_every_point() {
    let page = page();
    let marker = "case = 2\n\n[[parameter]]\npath = \"rudder\"";
    let at = page.find(marker).expect("the trimmed example");
    let start = page[..at].rfind("```toml\n").unwrap() + "```toml\n".len();
    let text = &page[start..start + page[start..].find("```").unwrap()];
    let table = sub_rows(text, "trimmed");
    assert_eq!(table.parameters, ["rudder"]);
    assert_eq!(
        table.outputs,
        ["CL", "Cm", "iterations", "trim(alpha)", "trim(elevator)"]
    );
    assert_eq!(table.rows.len(), 2);
    for r in &table.rows {
        let v = r.result.as_ref().unwrap_or_else(|e| panic!("{r:?}: {e}"));
        assert!((v[0] - 0.2).abs() < 1e-9, "{r:?}");
        assert!(v[1].abs() < 1e-9, "{r:?}");
        assert!(v[2] >= 1.0, "{r:?}");
    }
    // The rudder moves the trim: the two points' elevators differ.
    let e: Vec<f64> = table
        .rows
        .iter()
        .map(|r| r.result.as_ref().unwrap()[4])
        .collect();
    assert_ne!(e[0].to_bits(), e[1].to_bits());
}

#[test]
fn the_mode_columns_example_names_the_modes() {
    let page = page();
    let marker =
        "columns = [\"CL\", \"short_period.zeta\", \"short_period.wn\", \"dutch_roll.zeta\"]\n```";
    let at = page.rfind(marker).expect("the mode example");
    let start = page[..at].rfind("```toml\n").unwrap() + "```toml\n".len();
    let text = &page[start..start + page[start..].find("```").unwrap()];
    assert!(text.contains("model = \"b737.avl\""));
    let dir = std::env::temp_dir().join(format!(
        "volar-sweep-modes-doc-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let p = f.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if name.starts_with("b737") || name.ends_with(".dat") {
            std::fs::copy(&p, dir.join(&name)).unwrap();
        }
    }
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let csv = run_sweep_file(&dir.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        csv.lines().next(),
        Some(stated_header(&page, start).as_str())
    );
    let table = read_sweep_file_csv(&csv).unwrap();
    assert_eq!(table.rows.len(), 2);
    let k = |name: &str| table.outputs.iter().position(|o| o == name).unwrap();
    for r in &table.rows {
        let v = r.result.as_ref().unwrap_or_else(|e| panic!("{r:?}: {e}"));
        // b737's short period and Dutch roll are damped oscillations.
        for c in ["short_period.zeta", "dutch_roll.zeta"] {
            assert!(v[k(c)] > 0.0 && v[k(c)] < 1.0, "{c}: {r:?}");
        }
        assert!(v[k("short_period.wn")] > 0.0, "{r:?}");
    }
}

/// T1901: the page's example of a mode the points lack (bd case 4, no
/// spiral mode) runs, has the stated header, `NaN` spiral cells beside a
/// numeric roll column, and a summary that counts the two `NaN` rows.
#[test]
fn the_missing_mode_example_gives_nan() {
    let page = page();
    let marker = "columns = [\"CL\", \"spiral.re\", \"roll.re\"]\n```";
    let at = page.find(marker).expect("the missing-mode example");
    let start = page[..at].rfind("```toml\n").unwrap() + "```toml\n".len();
    let text = &page[start..start + page[start..].find("```").unwrap()];
    assert!(text.contains("model = \"bd.avl\"\ncase = 4\n"));
    assert!(page.contains("its `spiral.re` line reads `no values; 2 rows NaN`"));
    let dir =
        std::env::temp_dir().join(format!("volar-sweep-nan-doc-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let p = f.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if name.starts_with("bd.") || name.ends_with(".dat") {
            std::fs::copy(&p, dir.join(&name)).unwrap();
        }
    }
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let csv = run_sweep_file(&dir.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        csv.lines().next(),
        Some(stated_header(&page, start).as_str())
    );
    let table = read_sweep_file_csv(&csv).unwrap();
    assert_eq!(table.rows.len(), 2);
    let k = |name: &str| table.outputs.iter().position(|o| o == name).unwrap();
    for r in &table.rows {
        let v = r.result.as_ref().unwrap_or_else(|e| panic!("{r:?}: {e}"));
        assert!(v[k("roll.re")] < 0.0, "{r:?}");
        if volar_testdata::GLIBC_MATH {
            assert!(v[k("spiral.re")].is_nan(), "{r:?}");
        }
    }
    let s = volar_aero::sweep::sweep_summary(&csv).unwrap();
    let spiral = s.columns.iter().find(|c| c.name == "spiral.re").unwrap();
    if volar_testdata::GLIBC_MATH {
        assert_eq!((spiral.least, spiral.missing), (None, 2));
    }
}

/// T2992: the page's trimmed drag rise: every point at `CL` 0.5 with the
/// header the page states, the drag and the wave drag's share growing with
/// the Mach number.
#[test]
fn the_polars_example_is_a_drag_rise() {
    let page = page();
    let at = page.find("polars = \"b737-wing.polars\"").unwrap();
    let start = page[..at].rfind("```toml\n").unwrap() + "```toml\n".len();
    let text = &page[start..start + page[start..].find("```").unwrap()];
    let dir = std::env::temp_dir().join(format!(
        "volar-sweep-polars-doc-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["b737.avl", "b737.run", "b737.mass", "a1.dat"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    let data = workspace_root().join("tests/data");
    for (from, to) in [
        ("polars-b737/b737.polars", "b737-wing.polars"),
        ("polars/root.csv", "root.csv"),
    ] {
        std::fs::copy(data.join(from), dir.join(to)).unwrap();
    }
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let csv = run_sweep_file(&dir.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        csv.lines().next(),
        Some(stated_header(&page, start).as_str())
    );
    let table = read_sweep_file_csv(&csv).unwrap();
    assert_eq!(table.parameters, ["Mach", "target(CL)"]);
    let column = |name: &str| -> Vec<f64> {
        let k = table.outputs.iter().position(|o| o == name).unwrap();
        let rows = table.rows.iter();
        rows.map(|r| r.result.as_ref().unwrap()[k]).collect()
    };
    assert_eq!(table.rows.len(), 4);
    assert!(column("CL").iter().all(|cl| (cl - 0.5).abs() < 1e-9));
    for name in ["CD", "cdw"] {
        let c = column(name);
        assert!(c.windows(2).all(|w| w[0] < w[1]), "{name}: {c:?}");
    }
}

/// T3959: the pull-up: the lift of every row is 2.5 times b737's weight, at one
/// angle of attack.
#[test]
fn the_pull_up_example_holds_the_load() {
    let page = page();
    let at = page.find("load_factor = 2.5\n\n").unwrap();
    let start = page[..at].rfind("```toml\n").unwrap() + "```toml\n".len();
    let text = &page[start..start + page[start..].find("```").unwrap()];
    let dir = std::env::temp_dir().join(format!(
        "volar-sweep-pull-up-doc-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["b737.avl", "b737.run", "b737.mass", "a1.dat"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    std::fs::write(dir.join("sweep.toml"), text).unwrap();
    let csv = run_sweep_file(&dir.join("sweep.toml"), AxisOptions::default(), None).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        csv.lines().next(),
        Some(stated_header(&page, start).as_str())
    );
    let table = read_sweep_file_csv(&csv).unwrap();
    assert_eq!(table.rows.len(), 3);
    let alpha = (table.outputs.iter()).position(|o| o == "trim(alpha)");
    let (q, unit) = (0.5 * 0.38 * 250.0 * 250.0, 0.3048);
    let angles: Vec<f64> = (table.rows.iter())
        .map(|r| {
            let v = r.result.as_ref().unwrap_or_else(|e| panic!("{r:?}: {e}"));
            let n = v[0] * r.values[0] * unit * unit * q / (77146.0 * 9.81);
            assert!((n - 2.5).abs() < 1e-12 * 2.5, "{n}");
            v[alpha.unwrap()]
        })
        .collect();
    assert!(
        angles.iter().all(|a| (a - angles[0]).abs() < 1e-9),
        "{angles:?}"
    );
}

/// T3667: the stall example: the wing stalls between the two angles and flap
/// settings where the margin passes zero.
#[test]
fn the_stall_example_finds_where_the_stall_starts() {
    let page = page();
    let at = page.find("polars = \"stall.polars\"").unwrap();
    let start = page[..at].rfind("```toml\n").unwrap() + "```toml\n".len();
    let text = &page[start..start + page[start..].find("```").unwrap()];
    let dir = std::env::temp_dir().join(format!(
        "volar-sweep-stall-doc-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    let polars = workspace_root().join("tests/data/polars");
    for name in ["test.run", "stall.polars", "stall.csv"] {
        std::fs::copy(polars.join(name), dir.join(name)).unwrap();
    }
    std::fs::write(dir.join("doc.toml"), text).unwrap();
    let csv = run_sweep_file(&dir.join("doc.toml"), AxisOptions::default(), None).unwrap();
    assert_eq!(
        csv.lines().next(),
        Some(stated_header(&page, start).as_str())
    );
    let table = read_sweep_file_csv(&csv).unwrap();
    let column = |name: &str| -> Vec<f64> {
        let k = table.outputs.iter().position(|o| o == name).unwrap();
        let rows = table.rows.iter();
        rows.map(|r| r.result.as_ref().unwrap()[k]).collect()
    };
    let (margin, stalled) = (column("stall_margin"), column("stalled_strips"));
    let past: Vec<bool> = margin.iter().map(|m| *m < 0.0).collect();
    // alpha 0, 6, 9, 10 and 12, each with the flap at 0 and at 3 deg.
    let (no, yes) = (false, true);
    assert_eq!(past, [no, no, no, no, no, no, no, yes, yes, yes]);
    for (m, n) in margin.iter().zip(&stalled) {
        assert_eq!(*m < 0.0, *n > 0.0, "{m} {n}");
    }
}

/// The start (just past the opening fence) of every ```toml block of the page.
fn block_starts(page: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut at = 0;
    while let Some(k) = page[at..].find("```toml\n") {
        let start = at + k + "```toml\n".len();
        starts.push(start);
        at = start + page[start..].find("```").expect("its end") + 3;
    }
    starts
}

/// T1850: every complete sweep file on the page (a block with a `[sweep]`
/// table) is one the tests above run; the others are fragments (tables
/// of a file, or `volar sweep` output that crates/volar-cli's sweep_cmd.rs
/// compares), which can't run alone.
#[test]
fn every_complete_example_is_run() {
    let page = page();
    let mut run: Vec<usize> = Vec::new();
    // The first block (the_documented_example_solves).
    run.push(page.find("```toml\n").unwrap() + "```toml\n".len());
    // The sub examples, found by their text as their tests find them.
    for text in [
        sampling_example("zip"),
        sampling_example("factorial"),
        sampling_example("lhs"),
        derived_example(),
        sensitivity_example(),
    ] {
        run.push(page.find(&text).unwrap());
    }
    // The trimmed and mode examples, by their markers.
    for (marker, last) in [
        ("case = 2\n\n[[parameter]]\npath = \"rudder\"", false),
        (
            "columns = [\"CL\", \"short_period.zeta\", \"short_period.wn\", \"dutch_roll.zeta\"]\n```",
            true,
        ),
        ("columns = [\"CL\", \"spiral.re\", \"roll.re\"]\n```", false),
        ("polars = \"b737-wing.polars\"\nwave_drag", false),
        ("polars = \"stall.polars\"", false),
        ("load_factor = 2.5\n\n", false),
    ] {
        let at = if last {
            page.rfind(marker)
        } else {
            page.find(marker)
        }
        .unwrap();
        run.push(page[..at].rfind("```toml\n").unwrap() + "```toml\n".len());
    }
    run.sort_unstable();
    run.dedup();
    let complete: Vec<usize> = block_starts(&page)
        .into_iter()
        .filter(|&s| page[s..s + page[s..].find("```").unwrap()].contains("[sweep]\n"))
        .collect();
    assert_eq!(
        run, complete,
        "a [sweep] example no test runs (or a test runs a fragment)"
    );
    assert_eq!(complete.len(), 12);
}

/// The fragment blocks of the page (no `[sweep]` table), in page order.
fn fragments(page: &str) -> Vec<String> {
    block_starts(page)
        .into_iter()
        .map(|s| page[s..s + page[s..].find("```").unwrap()].to_string())
        .filter(|b| !b.contains("[sweep]\n"))
        .collect()
}

/// A fragment made into a whole file: the first example's `[sweep]` table,
/// then the fragment, then one parameter when the fragment has none.
fn with_sweep_table(fragment: &str) -> String {
    let first = example();
    let table = &first[..first.find("\n[[parameter]]").expect("the first parameter")];
    let mut text = format!("{table}\n\n{fragment}");
    if !fragment.contains("[[parameter]]") {
        text.push_str("\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n");
    }
    text
}

/// T1851: every fragment parses as part of a sweep file, and a misspelled
/// key in it is refused, so a typo on the page can't go unnoticed.
#[test]
fn every_fragment_parses_and_a_misspelled_key_fails() {
    let page = page();
    let frags = fragments(&page);
    assert_eq!(frags.len(), 8, "{frags:#?}");
    let mut keys_checked = 0;
    for frag in &frags {
        let text = with_sweep_table(frag);
        let file = volar_io::sweep::parse_sweep(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        if frag.contains("[[derived]]") {
            assert_eq!(file.derived.len(), 1, "{text}");
        }
        if frag.contains("hq_category") {
            assert_eq!(
                file.hq,
                Some(("A".to_string(), "IIL".to_string())),
                "{text}"
            );
        }
        if frag.contains("lag_pairs") {
            let pair = |b: &str| ("Wing".to_string(), b.to_string());
            assert_eq!(file.mode_system.lag_pairs, [pair("Stab"), pair("Fin")]);
        }
        for key in [
            "path",
            "values",
            "columns",
            "expr",
            "hq_category",
            "hq_class",
            "rate_terms",
            "lag",
            "lag_pairs",
            "sensitivities",
            "sensitivity_steps",
            "sensitivity_tol",
        ] {
            let line = format!("\n{key} =");
            if !frag.contains(&line) {
                continue;
            }
            let bad = with_sweep_table(&frag.replacen(&line, &format!("\n{key}x ="), 1));
            let err = volar_io::sweep::parse_sweep(&bad)
                .expect_err(&format!("a misspelled `{key}` must fail:\n{bad}"));
            assert!(format!("{err:?}").contains(&format!("{key}x")), "{err:?}");
            keys_checked += 1;
        }
    }
    // path and values three times (T1560: the trim target's too), columns
    // five times, expr, (T1905) hq_category and hq_class, (T1603) rate_terms
    // twice and lag, (T2764) lag_pairs, and (T1559) sensitivities with their
    // steps and tolerance.
    assert_eq!(keys_checked, 21);
}
