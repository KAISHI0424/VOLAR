//! T3819: strips without area. AVL 3.52 loads such a model without a word
//! and gives NaN for every force; VOLAR's check warns of the section interval
//! and its solve names the strip. `tests/data/no-area/run.sh` ran AVL on
//! `nochord` (the last interval's sections have chord 0) and `taper` (the
//! same wing tapering to a point, which it solves), `degenerate-solve/run.sh`
//! on `zw` (two sections at one place, with strips between them).
//!
//! On every `.avl` file of the samples and of `tests/data` that loads, the
//! warnings stand exactly where a strip with vortices has no chord or width.

use std::path::{Path, PathBuf};

use volar_aero::exec::{OperatingPoint, SolveError, solve};
use volar_aero::linsolve::LuError;
use volar_geom::input::{load_avl_bytes, no_area_warnings};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_testdata::workspace_root;

fn data(name: &str) -> PathBuf {
    workspace_root().join("tests/data").join(name)
}

fn load(path: &Path) -> Option<AvlFile> {
    load_avl_bytes(&std::fs::read(path).unwrap(), path.parent().unwrap()).ok()
}

/// The value after `label` in AVL's recorded FT block, as printed.
fn avl(name: &str, label: &str) -> String {
    let text = std::fs::read_to_string(data(&format!("{name}.ft.txt"))).unwrap();
    let mut words = text.split_whitespace();
    words
        .find(|w| *w == label)
        .unwrap_or_else(|| panic!("{label}"));
    assert_eq!(words.next(), Some("="));
    words.next().unwrap().to_string()
}

fn at(file: &AvlFile, mesh: &Mesh) -> OperatingPoint {
    OperatingPoint {
        alpha: 5f64.to_radians(),
        beta: 0.0,
        wrot: volar_geom::Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: file.header.mach,
        xyz_ref: file.header.xyz_ref,
        cdref: 0.0,
    }
}

#[test]
fn the_warning_and_the_solve_name_the_strips() {
    let end = "AVL 3.52 gives NaN for every force of the model, and VOLAR can't solve it";
    let scenarios = [
        (
            "no-area/nochord",
            14,
            "surface 'Wing': sections 3 and 4 have no chord, so the strips between them have none \
             either",
            ("chord", 4, 12),
        ),
        (
            "degenerate-solve/zw",
            12,
            "surface 'Wing': sections 2 and 3 lie at one place in y and z, so the strips between \
             them have no width",
            ("width", 4, 12),
        ),
    ];
    for (name, line, message, (without, strip, row)) in scenarios {
        for label in ["CLtot", "CDind", "CLff", "CYtot", "Cmtot"] {
            assert_eq!(avl(name, label), "NaN", "{name}: AVL's {label}");
        }
        let path = data(&format!("{name}.avl"));
        let file = load(&path).unwrap();
        let said: Vec<_> = file
            .warnings
            .iter()
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        assert_eq!(
            said,
            [(line, format!("{message}: {end}").as_str())],
            "{name}"
        );
        let mesh = Mesh::from_avl(&file, path.parent().unwrap(), false).unwrap();
        let error = solve(&file, &mesh, &at(&file, &mesh), &[]).unwrap_err();
        let matrix = LuError::NonFinite { row, col: 0 };
        let want = SolveError::NoArea {
            surface: "Wing".into(),
            strip,
            without,
            error: matrix,
        };
        assert_eq!(error, want, "{name}");
        let text = format!("strip {strip} of surface `Wing` has no {without}: {matrix}");
        assert_eq!(error.to_string(), text);
    }
}

/// The wing that tapers to a point is AVL's, and gets no warning.
#[test]
fn a_surface_may_taper_to_a_point() {
    let path = data("no-area/taper.avl");
    let file = load(&path).unwrap();
    assert_eq!(file.warnings, []);
    let mesh = Mesh::from_avl(&file, path.parent().unwrap(), false).unwrap();
    assert_eq!(mesh.strips.last().unwrap().chord_right, 0.0);
    let s = solve(&file, &mesh, &at(&file, &mesh), &[]).unwrap();
    let printed = |x: f64, decimals: usize| format!("{x:.decimals$}");
    let (cl, cdi) = (avl("no-area/taper", "CLtot"), avl("no-area/taper", "CDind"));
    assert_eq!(
        (
            printed(s.totals.loads.cl, 5),
            printed(s.far_field.value.cl, 5)
        ),
        (cl, avl("no-area/taper", "CLff"))
    );
    assert_eq!(printed(s.totals.loads.cd, 7), cdi);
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

#[test]
fn on_every_file_the_warned_intervals_hold_the_strips_without_area() {
    let mut paths = Vec::new();
    models(
        &workspace_root().join("reference/avl-3.52/runs"),
        &mut paths,
    );
    assert_eq!(paths.len(), 55);
    models(&workspace_root().join("tests/data"), &mut paths);
    let (mut checked, mut warned) = (0, Vec::new());
    for path in &paths {
        let Some(file) = load(path) else { continue };
        let Ok(mesh) = Mesh::from_avl(&file, path.parent().unwrap(), false) else {
            continue;
        };
        let mut want = Vec::new();
        let own = mesh.surfaces.iter().filter(|s| !s.reflected);
        for (s, f) in own.zip(&file.surfaces) {
            assert_eq!(s.name.trim(), f.name.trim(), "{}", path.display());
            for (k, ends) in s.section_edges.windows(2).enumerate() {
                let strips = &mesh.strips[s.first_strip + ends[0]..s.first_strip + ends[1]];
                let bare = |t: &volar_geom::mesh::Strip| {
                    t.n_vortices > 0 && (t.chord == 0.0 || t.width.is_nan() || t.width <= 0.0)
                };
                if strips.iter().any(bare) {
                    want.push(f.sections[k].line);
                }
            }
        }
        want.sort_unstable();
        let mut got: Vec<usize> = no_area_warnings(&file).iter().map(|w| w.line).collect();
        got.sort_unstable();
        assert_eq!(got, want, "{}", path.display());
        checked += 1;
        if !want.is_empty() {
            let name = path.strip_prefix(workspace_root()).unwrap();
            warned.push(name.display().to_string().replace('\\', "/"));
        }
    }
    warned.sort_unstable();
    assert!(checked >= 532, "{checked}");
    let quirks = "tests/data/avl-quirks";
    let want = [
        format!("{quirks}/controls-geom/c15_zero_hinge.avl"),
        format!("{quirks}/controls-geom/c17_zero_chords.avl"),
        format!("{quirks}/controls-geom/c18_chord_sign_change.avl"),
        format!("{quirks}/nspan-zero/z13_scale_zero.avl"),
        "tests/data/degenerate-solve/zw.avl".into(),
        "tests/data/no-area/nochord.avl".into(),
    ];
    assert_eq!(warned, want);
}
