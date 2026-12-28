//! T3389: `convergence::Doubled::into_moved`, the doubled mesh's setup moved
//! from one geometry to the next, gives a fresh setup's estimates bit for bit
//! and assembles nothing in full, along a chain of places, twists and chords
//! of the wing (bd with its bodies, vanilla without); a geometry with other
//! counts, cores or image planes is set up anew, and one past AVL's chordwise
//! limit is refused as a fresh setup is. One test in its own binary, as the
//! count of assemblies is per process.

use volar_aero::convergence::{Convergence, Doubled};
use volar_aero::exec::{OperatingPoint, solve};
use volar_aero::full_assemblies;
use volar_geom::mesh::Mesh;
use volar_io::avl::{AvlFile, model_value, set_model_value};
use volar_testdata::runs_dir;

fn bits(c: Convergence) -> [[u64; 4]; 2] {
    [c.cl, c.cdi].map(|e| [e.coarse, e.fine, e.extrapolated, e.error].map(f64::to_bits))
}

/// Three states of `file` from `doubled`.
fn estimates(doubled: &Doubled, file: &AvlFile) -> Vec<[[u64; 4]; 2]> {
    let mesh = Mesh::from_avl(file, &runs_dir(), false).unwrap();
    (0..3)
        .map(|k| {
            let k = f64::from(k);
            let point = OperatingPoint {
                alpha: 0.04 * k - 0.02,
                beta: 0.02 * k,
                wrot: [0.002 * k, -0.001, 0.003].into(),
                delcon: vec![2.0 * k; mesh.n_controls],
                mach: 0.2,
                xyz_ref: file.header.xyz_ref,
                cdref: 0.0,
            };
            let deldes = vec![0.5 * k; mesh.n_designs];
            let totals = solve(file, &mesh, &point, &deldes).unwrap().totals;
            bits(doubled.check(&point, &deldes, &totals).unwrap())
        })
        .collect()
}

#[test]
fn a_moved_doubled_setup_is_a_fresh_one() {
    let runs = runs_dir();
    let dir = (runs.as_path(), false);
    for (sample, edits) in [
        (
            "bd",
            [
                ("translate_x", 0.3),
                ("section2.ainc", 1.5),
                ("section2.chord", 0.7),
                ("angle", -1.0),
                ("section1.xle", 0.2),
            ],
        ),
        (
            "vanilla",
            [
                ("translate_z", 0.2),
                ("section1.ainc", -2.0),
                ("section2.chord", 0.4),
                ("section2.zle", 0.5),
                ("angle", 2.0),
            ],
        ),
    ] {
        let mut file = volar_io::case::load(&runs.join(format!("{sample}.avl")))
            .unwrap()
            .avl;
        let wing = file.surfaces[0].name.trim().to_string();
        let xyz = file.header.xyz_ref;
        let fresh = |f: &AvlFile| Doubled::new(f, dir, 0.2, xyz).unwrap();
        // The setup moved to `f`, how many full assemblies that took, and
        // whether its estimates are a fresh one's.
        let moved = |doubled: Doubled, f: &AvlFile, what: &str| {
            let before = full_assemblies();
            let doubled = doubled.into_moved(f, dir).unwrap();
            let full = full_assemblies() - before;
            let (got, want) = (estimates(&doubled, f), estimates(&fresh(f), f));
            assert_eq!(got, want, "{sample} {what}");
            (doubled, got, full)
        };
        let mut doubled = fresh(&file);
        let mut last = estimates(&doubled, &file);
        for (path, step) in edits {
            let path = format!("{wing}.{path}");
            let value = model_value(&file, &path).unwrap();
            set_model_value(&mut file, &path, value + step).unwrap();
            let (d, got, full) = moved(doubled, &file, &path);
            assert_eq!(full, 0, "{sample} {path}");
            // The step did something.
            assert_ne!(got, last, "{sample} {path}");
            (doubled, last) = (d, got);
        }
        // Nothing moved.
        let (d, got, full) = moved(doubled, &file, "again");
        assert_eq!((full, &got), (0, &last), "{sample}");
        // Another count, then back.
        let mut other = file.clone();
        other.surfaces[0].n_chord -= 1;
        let (d, got, full) = moved(d, &other, "Nchordwise");
        assert_eq!(full, 1, "{sample}");
        assert_ne!(got, last, "{sample}");
        // A setup made anew moves on.
        let path = format!("{wing}.translate_x");
        let value = model_value(&other, &path).unwrap();
        set_model_value(&mut other, &path, value + 0.1).unwrap();
        let (d, _, full) = moved(d, &other, "after Nchordwise");
        assert_eq!(full, 0, "{sample}");
        // Another image plane: the same vortices, another matrix.
        let mut ground = other.clone();
        ground.header.izsym = 1;
        ground.header.zsym = -50.0;
        let (d, _, full) = moved(d, &ground, "Zsym");
        assert_eq!(full, 1, "{sample}");
        // Past AVL's limit of 50 chordwise vortices.
        ground.surfaces[0].n_chord = 26;
        let refused = d.into_moved(&ground, dir).unwrap_err().to_string();
        let want = Doubled::new(&ground, dir, 0.2, xyz).unwrap_err();
        assert_eq!(refused, want.to_string());
        assert!(refused.contains("twice its Nchordwise is 52"), "{refused}");
    }
}
