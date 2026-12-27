//! T3242: a sweep over the header values a run case may hold its own of
//! (`Xref`, `Yref`, `Zref`, `CDp`). Without a run file each row is, digit for
//! digit, that of the `.avl` file edited by hand; with one, whose run case AVL
//! takes instead, the sweep is refused with the name to sweep.

use std::path::{Path, PathBuf};
use volar_aero::AxisOptions;
use volar_aero::sweep::{run_sweep_file, sweep_file_refusal, sweep_models};
use volar_testdata::runs_dir;

fn folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("volar-header-{name}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn param(path: &str, values: &[f64]) -> String {
    format!("[[parameter]]\npath = \"{path}\"\nvalues = {values:?}\n")
}

/// The sweep's rows after its first `skip` cells.
fn rows(dir: &Path, model: &str, tables: &str, columns: &str, skip: usize) -> Vec<String> {
    let path = dir.join("s.toml");
    std::fs::write(
        &path,
        format!(
            "[sweep]\nmodel = \"{model}\"\nsampling = \"zip\"\n{tables}\n\
             [output]\ncolumns = [{columns}]\n"
        ),
    )
    .unwrap();
    let csv = [None, Some(true)].map(|fast| run_sweep_file(&path, AxisOptions::default(), fast));
    let [exact, fast] = csv.map(|c| c.unwrap());
    // One state a setup: the fast path has nothing to round differently but
    // its velocities, checked elsewhere; the header must follow there too.
    let numbers = |t: &str| -> Vec<f64> {
        let cells = t.lines().skip(1).flat_map(|l| l.split(','));
        cells.filter_map(|c| c.parse().ok()).collect()
    };
    let (a, b) = (numbers(&exact), numbers(&fast));
    assert_eq!(a.len(), b.len());
    let size = a.iter().fold(1.0f64, |m, x| m.max(x.abs()));
    for (x, y) in a.iter().zip(&b) {
        assert!((x - y).abs() <= 1e-12 * size, "{x} vs {y}");
    }
    let tail = |l: &str| l.splitn(skip + 1, ',').last().unwrap().to_string();
    let out: Vec<String> = exact.lines().skip(1).map(tail).collect();
    assert!(out.iter().all(|r| r.ends_with(',')), "{exact}");
    out
}

/// vanilla without a run file, with a CDp line.
fn vanilla(at: [f64; 4]) -> String {
    let text = std::fs::read_to_string(runs_dir().join("vanilla.avl")).unwrap();
    let mut file = volar_io::avl::parse_avl(&text).unwrap();
    file.header.xyz_ref = [at[0], at[1], at[2]];
    file.header.cdp = Some(at[3]);
    volar_io::avl::write_avl(&file).unwrap()
}

#[test]
fn without_a_run_file_each_row_is_the_edited_files() {
    let dir = folder("follows");
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let own = [0.5, 0.0, 0.0, 0.01];
    std::fs::write(dir.join("m.avl"), vanilla(own)).unwrap();
    let places = [
        [0.5, 0.0, 0.0, 0.01],
        [0.2, 0.0, 0.0, 0.01],
        [0.5, 0.1, 0.0, 0.02],
        [0.7, -0.1, 0.3, 0.0],
    ];
    let of = |k: usize| places.map(|p| p[k]);
    // The second list goes through the trimmed sweep's code.
    for columns in [
        "\"CL\", \"CD\", \"Cl\", \"Cm\", \"Cn\", \"Cma\", \"Cmq\"",
        "\"CL\", \"CD\", \"Cm\", \"Cma\", \"past_mcr\"",
    ] {
        let state = param("alpha", &[4.0; 4]) + &param("beta", &[2.0; 4]);
        let one = param("alpha", &[4.0]) + &param("beta", &[2.0]);
        let hand: Vec<String> = places
            .iter()
            .map(|p| {
                std::fs::write(dir.join("hand.avl"), vanilla(*p)).unwrap();
                rows(&dir, "hand.avl", &one, columns, 2).remove(0)
            })
            .collect();
        let mut unlike = hand.clone();
        unlike.sort();
        unlike.dedup();
        assert_eq!(unlike.len(), 4, "every place its own row");

        let swept = param("Xref", &of(0))
            + &param("Yref", &of(1))
            + &param("Zref", &of(2))
            + &param("CDp", &of(3));
        let got = rows(&dir, "m.avl", &(state.clone() + &swept), columns, 6);
        assert_eq!(got, hand, "{columns}");

        // The same places as derived values of another one.
        let derived = param("Xref", &of(0))
            + &param("Yref", &of(1))
            + &param("CDp", &of(3))
            + "[[derived]]\npath = \"Zref\"\nexpr = \"(Xref - 0.5) * 1.5\"\n";
        let got = rows(&dir, "m.avl", &(state + &derived), columns, 6);
        for k in [0, 2] {
            assert_eq!(got[k], hand[k], "{columns}: derived row {k}");
        }
        std::fs::write(
            dir.join("hand.avl"),
            vanilla([0.7, -0.1, (0.7 - 0.5) * 1.5, 0.0]),
        )
        .unwrap();
        assert_eq!(
            got[3],
            rows(&dir, "hand.avl", &one, columns, 2)[0],
            "{columns}"
        );
    }

    // The run case's own name wins over the header's.
    let both = param("Xref", &[0.2, 0.7]) + &param("X_cg", &[0.5, 0.5]);
    let got = rows(&dir, "m.avl", &both, "\"CL\", \"Cm\"", 2);
    assert_eq!(got[0], got[1]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn beside_a_run_case_the_name_to_sweep_is_told() {
    let dir = folder("held");
    let model = runs_dir().join("plane.avl").display().to_string();
    let path = dir.join("s.toml");
    let said = |tables: &str| {
        let text = format!("[sweep]\nmodel = {model:?}\n{tables}");
        std::fs::write(&path, text).unwrap();
        let run = run_sweep_file(&path, AxisOptions::default(), None).unwrap_err();
        let check = sweep_file_refusal(&path).unwrap_err();
        assert_eq!(run.to_string(), check.to_string());
        let models = sweep_models(&path).map(|_| ()).map_err(|e| e.to_string());
        (run.to_string(), models)
    };
    for (header, own) in [("Xref", "X_cg"), ("Yref", "Y_cg"), ("Zref", "Z_cg")] {
        let want = format!(
            "line 3: `{header}` changes nothing here: run case 1 of plane.run has its own, `{own}`; \
             sweep `{own}` instead"
        );
        let (run, models) = said(&param(header, &[0.0, 0.1]));
        assert_eq!(run, want);
        assert_eq!(models, Err(want));
    }
    let derived =
        param("Sref", &[1.0, 2.0]) + "[[derived]]\npath = \"Xref\"\nexpr = \"Sref / 10\"\n";
    let (run, _) = said(&derived);
    assert!(
        run.starts_with("line 6: `Xref` changes nothing here: "),
        "{run}"
    );
    // A run case that is not there is what is wrong first.
    let (run, _) = said(&("case = 99\n".to_string() + &param("Xref", &[0.1])));
    assert!(run.contains("99") && !run.contains("nothing"), "{run}");

    assert_eq!(
        volar_io::sweep::held_refusal("CDp", 2, Path::new("a/b.run")).unwrap(),
        "`CDp` changes nothing here: run case 2 of b.run has its own, `CDo`; sweep `CDo` instead"
    );
    for other in ["Sref", "Mach", "X_cg", "CDo", "Zsym", "WING.angle"] {
        assert_eq!(volar_io::sweep::held_refusal(other, 1, &path), None);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
