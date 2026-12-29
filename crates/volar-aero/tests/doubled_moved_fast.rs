//! T3609: `convergence::Doubled::into_moved_fast`, the doubled mesh's setup
//! moved from one geometry to the next without factoring its matrix again,
//! gives the exact move's estimates to rounding while less than half of the
//! vortices move, and its very bits where none or more than half of them do
//! or the counts change; and `fast` in a sweep over geometries changes the
//! mesh error columns alone.

use volar_aero::convergence::{Convergence, Doubled};
use volar_aero::exec::{AxisOptions, OperatingPoint, solve};
use volar_aero::sweep::run_sweep_file;
use volar_geom::mesh::Mesh;
use volar_io::avl::{AvlFile, model_value, parse_avl, set_model_value};
use volar_testdata::{runs_dir, test_id, with_chordwise};

fn numbers(c: Convergence) -> [[f64; 4]; 2] {
    [c.cl, c.cdi].map(|e| [e.coarse, e.fine, e.extrapolated, e.error])
}

/// Three states of `file` from `doubled`.
fn estimates(doubled: &Doubled, file: &AvlFile) -> Vec<[f64; 4]> {
    let mesh = Mesh::from_avl(file, &runs_dir(), false).unwrap();
    (0..3)
        .flat_map(|k| {
            let k = f64::from(k);
            let point = OperatingPoint {
                alpha: 0.04 * k + 0.03,
                beta: 0.02 * k,
                wrot: [0.002 * k, -0.001, 0.003].into(),
                delcon: vec![2.0 * k; mesh.n_controls],
                mach: 0.2,
                xyz_ref: file.header.xyz_ref,
                cdref: 0.0,
            };
            let deldes = vec![0.5 * k; mesh.n_designs];
            let totals = solve(file, &mesh, &point, &deldes).unwrap().totals;
            numbers(doubled.check(&point, &deldes, &totals).unwrap())
        })
        .collect()
}

fn bits(all: &[[f64; 4]]) -> Vec<[u64; 4]> {
    all.iter().map(|e| e.map(f64::to_bits)).collect()
}

/// The largest difference of the two, over the largest lift and the largest
/// induced drag of the states (b737's drag passes through zero).
fn apart(got: &[[f64; 4]], want: &[[f64; 4]]) -> f64 {
    assert_eq!(got.len(), want.len());
    let mut most = 0.0_f64;
    for coefficient in 0..2 {
        let of = |all: &[[f64; 4]]| -> Vec<[f64; 4]> {
            all.iter().skip(coefficient).step_by(2).copied().collect()
        };
        let (got, want) = (of(got), of(want));
        let peak = want.iter().flatten().fold(0.0, |m: f64, x| m.max(x.abs()));
        for (g, w) in got.iter().zip(&want) {
            // The file's own mesh is solved exactly either way.
            assert_eq!(g[0].to_bits(), w[0].to_bits());
            for k in 1..4 {
                most = most.max((g[k] - w[k]).abs() / peak);
            }
        }
    }
    most
}

#[test]
fn a_fast_move_agrees_with_the_exact_one() {
    let runs = runs_dir();
    let dir = (runs.as_path(), false);
    for (sample, tail, whole) in [
        ("plane", "STAB", "WING"),
        ("bd", "Horizontal tail", "WING"),
        ("vanilla", "H-stab", "Wing"),
        ("b737", "Stab", "Wing"),
    ] {
        let text = std::fs::read_to_string(runs.join(format!("{sample}.avl"))).unwrap();
        // Three vortices along b737's chord, whose doubled mesh would take
        // seconds a setup.
        let text = match sample {
            "b737" => with_chordwise(&text, 3),
            _ => text,
        };
        let mut file = parse_avl(&text).unwrap();
        let xyz = file.header.xyz_ref;
        let fresh = |f: &AvlFile| Doubled::new(f, dir, 0.2, xyz).unwrap();
        let (mut fast, mut exact) = (fresh(&file), fresh(&file));
        let mut other_bits = 0;
        // A tail's steps, the last of which moves one of its sections alone
        // and keeps the factors made for all of it, then a second surface's.
        for (k, (surface, key, step)) in [
            (tail, "angle", 0.7),
            (tail, "angle", -2.0),
            (tail, "section1.chord", 0.01),
            (tail, "section2.ainc", 1.0),
            (whole, "section2.ainc", 0.5),
            (tail, "translate_x", 0.02),
        ]
        .into_iter()
        .enumerate()
        {
            let path = format!("{surface}.{key}");
            let value = model_value(&file, &path).unwrap();
            set_model_value(&mut file, &path, value + step).unwrap();
            fast = fast.into_moved_fast(&file, dir).unwrap();
            exact = exact.into_moved(&file, dir).unwrap();
            let (got, want) = (estimates(&fast, &file), estimates(&exact, &file));
            let most = apart(&got, &want);
            eprintln!("{sample} {k} {path}: {most:e}");
            assert!(most <= 1e-12, "{sample} {k} {path}: {most:e}");
            other_bits += usize::from(bits(&got) != bits(&want));
        }
        // Other factors round otherwise: else nothing was tested here.
        assert!(other_bits >= 3, "{sample}: {other_bits}");

        // A header key moves no vortex, and all the surfaces' places move
        // every one: the exact setup's bits, from an exact one.
        let mut fast = exact;
        let mut exact = fresh(&file);
        file.header.sref *= 1.25;
        fast = fast.into_moved_fast(&file, dir).unwrap();
        exact = exact.into_moved(&file, dir).unwrap();
        let same = |a: &Doubled, b: &Doubled, f: &AvlFile| {
            assert_eq!(bits(&estimates(a, f)), bits(&estimates(b, f)), "{sample}");
        };
        same(&fast, &exact, &file);
        for s in 0..file.surfaces.len() {
            file.surfaces[s].translate[2] += 0.1;
        }
        fast = fast.into_moved_fast(&file, dir).unwrap();
        exact = exact.into_moved(&file, dir).unwrap();
        same(&fast, &exact, &file);
        // Another count: a setup made anew.
        file.surfaces[0].n_chord += 1;
        fast = fast.into_moved_fast(&file, dir).unwrap();
        same(&fast, &fresh(&file), &file);
        // Past AVL's limit of 50 chordwise vortices.
        file.surfaces[0].n_chord = 26;
        let refused = fast.into_moved_fast(&file, dir).unwrap_err().to_string();
        assert!(refused.contains("twice its Nchordwise is 52"), "{refused}");
    }
}

/// The CSV of plane's `rest` with `keys` in `[sweep]`, on one thread, so that
/// the geometries are a chain.
fn csv(keys: &str, rest: &str) -> Vec<Vec<String>> {
    let dir = std::env::temp_dir().join(format!("volar-fast-mesh-errors-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("plane.avl"), dir.join("plane.avl")).unwrap();
    let columns = "\"CL\", \"CDff\", \"CL_mesh_error\", \"CDind_mesh_error\"";
    let text =
        format!("[sweep]\nmodel = \"plane.avl\"\n{keys}{rest}[output]\ncolumns = [{columns}]\n");
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build();
    let run = || run_sweep_file(&dir.join("s.toml"), AxisOptions::default(), None);
    let csv = pool.unwrap().install(run).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    csv.lines()
        .map(|l| l.split(',').map(String::from).collect())
        .collect()
}

#[test]
fn fast_changes_the_mesh_errors_of_moved_geometries_alone() {
    let at = |path: &str, values: &str| {
        format!("[[parameter]]\npath = \"{path}\"\nvalues = [{values}]\n")
    };
    let tail = at("STAB.angle", "-2, -1, 0, 1, 2") + &at("alpha", "1, 4");
    let (exact, fast) = (csv("", &tail), csv("fast = true\n", &tail));
    assert_eq!(csv("fast = false\n", &tail), exact);
    assert_eq!((exact.len(), fast.len()), (11, 11));
    assert_eq!(exact[0], fast[0]);
    let errors: Vec<usize> = (0..exact[0].len())
        .filter(|&k| exact[0][k].ends_with("_mesh_error"))
        .collect();
    assert_eq!(errors.len(), 2);
    let mut other = 0;
    for (e, f) in exact.iter().zip(&fast).skip(1) {
        for k in 0..e.len() {
            if errors.contains(&k) {
                let (x, y): (f64, f64) = (e[k].parse().unwrap(), f[k].parse().unwrap());
                assert!(x != 0.0 && (x - y).abs() <= 1e-9 * x.abs(), "{e:?} {f:?}");
                other += usize::from(e[k] != f[k]);
            } else {
                assert_eq!(e[k], f[k], "{e:?} {f:?}");
            }
        }
    }
    // The first geometry's two points come from an exact setup.
    assert_eq!(exact[..3], fast[..3]);
    assert!(other > 0, "the fast factors were not used");
    // A sweep that moves nothing has the same bytes.
    let alone = at("alpha", "1, 4");
    assert_eq!(csv("fast = true\n", &alone), csv("", &alone));
}
