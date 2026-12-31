//! T3820: surfaces of one COMPONENT at one place. Their vortices coincide, so
//! the influence matrix has the same column twice: AVL 3.52 prints
//! `**********` (`tests/data/degenerate-solve/dup`), VOLAR's check warns of
//! the pair and its solve names the two strips. As separate components
//! (`dup2`) they get the finite core, are solved and get no warning.
//!
//! On every `.avl` file of the samples and of `tests/data` that loads, the
//! warnings stand exactly for the surfaces that hold a vortex on one of an
//! earlier surface of the same component.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use volar_aero::exec::{OperatingPoint, Solution, SolveError, solve};
use volar_aero::linsolve::LuError;
use volar_geom::Vec3;
use volar_geom::input::{load_avl_bytes, same_place_warnings};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_testdata::workspace_root;

const DIR: &str = "tests/data/degenerate-solve";

fn parse(text: &str) -> (AvlFile, Mesh) {
    let dir = workspace_root().join(DIR);
    let file = load_avl_bytes(text.as_bytes(), &dir).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    (file, mesh)
}

fn said(file: &AvlFile) -> Vec<(usize, String)> {
    let all = same_place_warnings(file);
    // The load carries them.
    assert!(all.iter().all(|w| file.warnings.contains(w)));
    all.into_iter().map(|w| (w.line, w.message)).collect()
}

fn solved(file: &AvlFile, mesh: &Mesh) -> Result<Solution, SolveError> {
    let point = OperatingPoint {
        alpha: 5f64.to_radians(),
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: 0.0,
        xyz_ref: file.header.xyz_ref,
        cdref: 0.0,
    };
    solve(file, mesh, &point, &[])
}

const END: &str = "the influence matrix is singular, so AVL 3.52's forces are uncertain or print as \
                   **********";

#[test]
fn the_warning_and_the_solve_name_the_strips() {
    let text = std::fs::read_to_string(workspace_root().join(DIR).join("dup.avl")).unwrap();
    let (file, mesh) = parse(&text);
    let message = format!(
        "8 strips of surface 'Wing copy' lie at the place of strips of surface 'Wing', in the \
         same COMPONENT 1 (strip 1 on strip 1): {END} (a COMPONENT of its own makes it \
         solvable)"
    );
    assert_eq!(said(&file), [(17, message)]);
    let SolveError::SamePlace { strip, on, error } = solved(&file, &mesh).unwrap_err() else {
        panic!("not named");
    };
    // The column depends on the LU's rounding: one of the copy's.
    let LuError::Singular { column } = error else {
        panic!("{error}");
    };
    assert!((32..64).contains(&column), "{column}");
    let k = (column - 32) / 4 + 1;
    assert_eq!(
        (&strip, &on),
        (&("Wing copy".into(), k), &("Wing".into(), k))
    );
    let e = SolveError::SamePlace { strip, on, error };
    assert_eq!(
        e.to_string(),
        format!(
            "strip {k} of surface `Wing copy` lies on strip {k} of surface `Wing` in the same \
             COMPONENT: matrix is singular: zero pivot in column {}",
            column + 1
        )
    );

    // As its own component: solved, with AVL's CL.
    let (file, mesh) =
        parse(&std::fs::read_to_string(workspace_root().join(DIR).join("dup2.avl")).unwrap());
    assert_eq!(said(&file), []);
    assert!((solved(&file, &mesh).unwrap().totals.loads.cl - 0.15715).abs() < 5e-6);
}

/// Two copies of `dup`'s wing with the second one's `SURFACE` lines and
/// sections changed.
fn second(numbers: &str, more: &str, sections: [&str; 2]) -> String {
    let wing = |name: &str, numbers: &str, more: &str, [a, b]: [&str; 2]| {
        format!("SURFACE\n{name}\n{numbers}\nCOMPONENT\n1\n{more}SECTION\n{a}\nSECTION\n{b}\n")
    };
    let at = ["0 0 0 1 0", "0 2 0 1 0"];
    let first = wing("Wing", "4 1.0 8 1.0", "", at);
    format!(
        "two\n0\n0 0 0\n4 1 4\n0.25 0 0\n{first}{}",
        wing("Other", numbers, more, sections)
    )
}

#[test]
fn the_places_count_not_the_angles_or_the_order() {
    let at = ["0 0 0 1 0", "0 2 0 1 0"];
    let same = "4 1.0 8 1.0";
    // (file, the strips it has on the first wing's; whether VOLAR's LU stops)
    let count = |text: &str| {
        let (file, _) = parse(text);
        let said = said(&file);
        assert!(said.len() <= 1, "{said:?}");
        said.first().map_or(0, |(line, m)| {
            assert_eq!(*line, 17, "{m}");
            m.split(' ').next().unwrap().parse::<usize>().unwrap()
        })
    };
    assert_eq!(count(&second(same, "", at)), 8);
    // The angle turns the normals alone.
    assert_eq!(
        count(&second(same, "ANGLE\n3\n", ["0 0 0 1 2", "0 2 0 1 -1"])),
        8
    );
    // From tip to root.
    assert_eq!(count(&second(same, "", [at[1], at[0]])), 8);
    // Another spacing along the chord, another chord, another place.
    assert_eq!(count(&second("5 1.0 8 1.0", "", at)), 0);
    assert_eq!(count(&second("4 0.0 8 1.0", "", at)), 0);
    assert_eq!(count(&second(same, "", ["0 0 0 1.1 0", "0 2 0 1.1 0"])), 0);
    assert_eq!(count(&second(same, "TRANSLATE\n0 0 0.001\n", at)), 0);
    // Placed there by SCALE and TRANSLATE.
    let moved = "SCALE\n2 2 1\nTRANSLATE\n1 0 0\n";
    assert_eq!(
        count(&second(same, moved, ["-0.5 0 0 0.5 0", "-0.5 1 0 0.5 0"])),
        8
    );
}

/// A wing drawn on both sides of its `YDUPLICATE` plane lies on its own image.
#[test]
fn a_whole_wing_with_yduplicate_lies_on_its_image() {
    let wing = |from: f64| {
        format!(
            "whole\n0\n0 0 0\n4 1 4\n0.25 0 0\nSURFACE\nWing\n4 1.0 8 1.0\nYDUPLICATE\n0\n\
             SECTION\n0 {from} 0 1 0\nSECTION\n0 2 0 1 0\n"
        )
    };
    let (file, mesh) = parse(&wing(-2.0));
    let message = format!(
        "8 strips of the YDUPLICATE image of surface 'Wing' lie at the place of strips of the \
         surface itself, in the same COMPONENT 1 (strip 1 on strip 8): {END} (a surface drawn on both sides of \
         that plane needs no YDUPLICATE)"
    );
    assert_eq!(said(&file), [(8, message)]);
    // The pivot is zero, or round-off as with glibc: then the solve warns.
    match solved(&file, &mesh) {
        Err(e) => {
            let e = e.to_string();
            let at = " of surface `Wing (YDUP)` lies on strip ";
            assert!(e.contains(at), "{e}");
        }
        Ok(s) => {
            let said = s.warnings.first().expect("a warning").to_string();
            assert!(said.contains("nearly singular"), "{said}");
        }
    }
    let (file, mesh) = parse(&wing(0.0));
    assert_eq!(said(&file), []);
    assert_eq!(solved(&file, &mesh).unwrap().warnings.len(), 0);
}

/// Every `.avl` file under `dir`.
fn models(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            models(&p, out);
        } else if p.extension().is_some_and(|x| x == "avl") {
            out.push(p);
        }
    }
}

/// The surfaces of `mesh` that hold a vortex at the place of one of an
/// earlier surface of the same component, worked out from the vortices alone.
fn on_another(mesh: &Mesh) -> BTreeSet<usize> {
    let key = |p: Vec3| [p.x, p.y, p.z].map(|x| (x * 1e7).round() as i64);
    let mut seen: std::collections::BTreeMap<_, Vec<(usize, [Vec3; 2])>> = Default::default();
    let mut out = BTreeSet::new();
    for (j, t) in mesh.strips.iter().enumerate() {
        for v in &mesh.vortices[mesh.strip_vortices(j)] {
            if v.left == v.right || !(v.center.x + v.center.y + v.center.z).is_finite() {
                continue; // no width: T3819
            }
            let ends = [v.left, v.right];
            let here = seen
                .entry((mesh.surfaces[t.surface].component, key(v.center)))
                .or_default();
            let near =
                |a: Vec3, b: Vec3| (a.x - b.x).abs() + (a.y - b.y).abs() + (a.z - b.z).abs() < 1e-9;
            let same = |(s, [a, b]): &(usize, [Vec3; 2])| {
                *s != t.surface
                    && ((near(*a, ends[0]) && near(*b, ends[1]))
                        || (near(*a, ends[1]) && near(*b, ends[0])))
            };
            if here.iter().any(same) {
                out.insert(t.surface);
            }
            here.push((t.surface, ends));
        }
    }
    out
}

#[test]
fn on_every_file_the_warned_surfaces_hold_such_vortices() {
    let mut paths = Vec::new();
    models(
        &workspace_root().join("reference/avl-3.52/runs"),
        &mut paths,
    );
    assert_eq!(paths.len(), 55);
    models(&workspace_root().join("tests/data"), &mut paths);
    paths.sort_unstable();
    let (mut checked, mut warned) = (0, Vec::new());
    for path in &paths {
        let dir = path.parent().unwrap();
        let Ok(file) = load_avl_bytes(&std::fs::read(path).unwrap(), dir) else {
            continue;
        };
        let Ok(mesh) = Mesh::from_avl(&file, dir, false) else {
            continue;
        };
        checked += 1;
        // Each surface's line, an image's that of its own surface.
        let own = |s: usize| mesh.surfaces[..=s].iter().filter(|x| !x.reflected).count() - 1;
        let want: BTreeSet<usize> = on_another(&mesh)
            .into_iter()
            .map(|s| file.surfaces[own(s)].line)
            .collect();
        let on_plane = file.warnings.iter().filter(|w| {
            w.message.starts_with("surface") && w.message.contains("lies on its YDUPLICATE plane")
        });
        let got: BTreeSet<usize> = same_place_warnings(&file)
            .iter()
            .chain(on_plane)
            .map(|w| w.line)
            .collect();
        assert_eq!(got, want, "{}", path.display());
        if !same_place_warnings(&file).is_empty() {
            let name = path.strip_prefix(workspace_root()).unwrap();
            warned.push(name.display().to_string().replace('\\', "/"));
        }
    }
    assert!(checked >= 532, "{checked}");
    assert_eq!(warned, ["tests/data/degenerate-solve/dup.avl"]);
}
