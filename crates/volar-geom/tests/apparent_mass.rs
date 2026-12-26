//! T293: apparent mass and inertia (`APPGET`) against AVL's own. Probe
//! `appget_input` runs AVL 3.52's INPUT, ENCALC and APPGET, one process per
//! file, on the files of probe `encalc_input`, the `sym-images` and
//! `ydup-iysym` scenario files and the `degenerate-solve` files, with
//! `UNITL` 1, 0.3048 and 1.609344, and prints `AMASS` and `AINER`.
//!
//! VOLAR's `apparent_mass` of `Mesh::from_avl` must match every entry: bit
//! for bit with glibc's math library, elsewhere to 1e-10 of the tensor's
//! largest entry (the tolerance T261's test uses for the strip points that
//! the sums are built from).

use std::collections::BTreeMap;
use std::path::PathBuf;

use volar_geom::apparent::{ApparentMass, apparent_mass, apparent_mass_by_surface};
use volar_geom::mesh::Mesh;
use volar_testdata::{probe_text, workspace_root};

/// One probe run: (label, name) -> UNITL text -> (AMASS, AINER).
type Runs = BTreeMap<(String, String), BTreeMap<String, ApparentMass>>;

fn num(s: &str) -> f64 {
    s.parse().unwrap_or_else(|_| panic!("bad number {s}"))
}

/// The probe's runs of the files AVL loaded, and the number of files tried.
fn runs() -> (usize, Runs) {
    let text = probe_text("appget_input").unwrap();
    let (mut tried, mut out) = (0, Runs::new());
    let mut cur: Option<(String, String)> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        match f.first() {
            Some(&"TRY") => {
                tried += 1;
                cur = None;
            }
            Some(&"FILE") => {
                let (label, name) = f[1].split_once('/').unwrap();
                if f[2] == "0" {
                    let key = (label.to_string(), name.to_string());
                    assert!(out.insert(key.clone(), BTreeMap::new()).is_none());
                    cur = Some(key);
                }
            }
            Some(&k @ ("AM" | "AI")) => {
                assert_eq!(f.len(), 6, "{line}");
                let key = cur.as_ref().expect(line);
                let row: usize = f[2].parse().unwrap();
                let a = out
                    .get_mut(key)
                    .unwrap()
                    .entry(f[1].to_string())
                    .or_insert(ApparentMass {
                        mass: [[f64::NAN; 3]; 3],
                        inertia: [[f64::NAN; 3]; 3],
                    });
                let t = if k == "AM" {
                    &mut a.mass
                } else {
                    &mut a.inertia
                };
                for l in 0..3 {
                    t[row - 1][l] = num(f[3 + l]);
                }
            }
            _ => {}
        }
    }
    (tried, out)
}

fn dir_of(label: &str) -> PathBuf {
    match label {
        "runs" => workspace_root().join("reference/avl-3.52/runs"),
        "degenerate-solve" => workspace_root().join("tests/data/degenerate-solve"),
        l => workspace_root().join("tests/data/avl-quirks").join(l),
    }
}

fn mesh_of(label: &str, name: &str) -> Mesh {
    let dir = dir_of(label);
    let bytes = std::fs::read(dir.join(name)).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir)
        .unwrap_or_else(|e| panic!("{label}/{name}: {e}"));
    Mesh::from_avl(&file, &dir, latin1).unwrap_or_else(|e| panic!("{label}/{name}: {e}"))
}

fn peak(t: &[[f64; 3]; 3]) -> f64 {
    t.iter().flatten().fold(0.0f64, |m, x| m.max(x.abs()))
}

fn assert_same(what: &str, got: &[[f64; 3]; 3], want: &[[f64; 3]; 3]) {
    let tol = 1e-10 * peak(want);
    for k in 0..3 {
        for l in 0..3 {
            let (x, y) = (got[k][l], want[k][l]);
            let ok = if x.is_nan() || y.is_nan() {
                x.is_nan() && y.is_nan()
            } else if volar_testdata::GLIBC_MATH {
                x.to_bits() == y.to_bits()
            } else {
                (x - y).abs() <= tol
            };
            assert!(ok, "{what} ({},{}): {x:e} vs AVL {y:e}", k + 1, l + 1);
        }
    }
}

/// Every entry of `AMASS` and `AINER` on every file AVL loads, at three
/// length units; images, vertical fins, bodies-only files and zero-width
/// strips included.
#[test]
fn apparent_mass_equals_avls_appget() {
    let (tried, runs) = runs();
    assert_eq!(tried, 182);
    assert_eq!(runs.len(), 157);
    let (mut fins, mut images, mut empty) = (0, 0, 0);
    for ((label, name), by_unit) in &runs {
        let mesh = mesh_of(label, name);
        assert_eq!(by_unit.len(), 3, "{label}/{name}");
        for (unit, want) in by_unit {
            let got = apparent_mass(&mesh, num(unit));
            let what = format!("{label}/{name} UNITL {unit}");
            assert_same(&format!("{what} AMASS"), &got.mass, &want.mass);
            assert_same(&format!("{what} AINER"), &got.inertia, &want.inertia);
        }
        if mesh
            .strips
            .iter()
            .any(|s| s.trefftz_normal_z == 0.0 && s.trefftz_normal_y.abs() == 1.0)
        {
            fins += 1;
        }
        if mesh.surfaces.iter().any(|s| s.reflected) {
            images += 1;
        }
        if mesh.strips.is_empty() {
            empty += 1;
            assert_eq!(by_unit["1.000000"].mass, [[0.0; 3]; 3]);
        }
    }
    // 24 files with a vertical fin, 69 with YDUPLICATE images, 2 that
    // hold no strips.
    assert_eq!((fins, images, empty), (24, 69, 2));
}

/// The zero-width strips of `degenerate-solve/zw.avl` (two sections at the
/// same span station) have NaN width and chord, as in AVL, so every sum is
/// NaN (AVL's probe prints NaN too); without them the sums are finite.
#[test]
fn zero_width_strips_make_the_sums_nan() {
    let mut mesh = mesh_of("degenerate-solve", "zw.avl");
    let nan = mesh.strips.iter().filter(|s| s.width.is_nan()).count();
    assert_eq!(nan, 2);
    let all = apparent_mass(&mesh, 1.0);
    assert!(
        all.mass
            .iter()
            .chain(&all.inertia)
            .flatten()
            .all(|x| x.is_nan())
    );
    mesh.strips.retain(|s| !s.width.is_nan());
    let rest = apparent_mass(&mesh, 1.0);
    assert!(
        rest.mass
            .iter()
            .chain(&rest.inertia)
            .flatten()
            .all(|x| x.is_finite())
    );
    assert!(rest.mass[2][2] > 0.0);
}

/// A flat rectangular wing (chord c, span b, no images) has
/// `AMASS(3,3) = pi/4 c^2 b`, every other mass entry zero, and the pitch
/// inertia `AINER(2,2)` of a strip row at `x = c/2` equals the plate's own
/// `pi/4 c^4 b / 64`; the tensors scale with `UNITL**3` and `UNITL**5`.
#[test]
fn flat_rectangular_wing_matches_the_plate_formula() {
    let dir =
        std::env::temp_dir().join(format!("volar-apparent-mass-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = "Plate\n0.0\n0 0 0\n2.0 0.5 4.0\n0 0 0\nSURFACE\nWing\n\
                4 1.0 8 1.0\nSECTION\n0 0 0 0.5 0\nSECTION\n0 4 0 0.5 0\n";
    let file = volar_geom::input::load_avl_bytes(text.as_bytes(), &dir).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let (c, b) = (0.5, 4.0);
    let a = apparent_mass(&mesh, 1.0);
    let pi = std::f64::consts::PI;
    let m33 = 0.25 * pi * c * c * b;
    assert!((a.mass[2][2] - m33).abs() <= 1e-14 * m33, "{a:?}");
    for (k, row) in a.mass.iter().enumerate() {
        for (l, x) in row.iter().enumerate() {
            if (k, l) != (2, 2) {
                assert_eq!(*x, 0.0, "AMASS({},{})", k + 1, l + 1);
            }
        }
    }
    // About the y axis the half-chord point sits at x = c/2: r x n has
    // y component -x, so AINER(2,2) = m (c/2)^2 + pi/4 c^4 b / 64.
    let i22 = m33 * (0.5 * c) * (0.5 * c) + 0.25 * pi * c.powi(4) * b / 64.0;
    assert!((a.inertia[1][1] - i22).abs() <= 1e-14 * i22, "{a:?}");
    let u = 0.3048;
    let s = apparent_mass(&mesh, u);
    assert!((s.mass[2][2] - m33 * u.powi(3)).abs() <= 1e-14 * m33);
    assert!((s.inertia[1][1] - i22 * u.powi(5)).abs() <= 1e-14 * i22);
}

/// `AMASS` and `AINER` are symmetric on every sample (to rounding: the
/// products are summed in another order).
#[test]
fn tensors_are_symmetric() {
    let (_, runs) = runs();
    for (label, name) in runs.keys().filter(|(l, _)| l == "runs") {
        let a = apparent_mass(&mesh_of(label, name), 1.0);
        for t in [&a.mass, &a.inertia] {
            let tol = 1e-14 * peak(t);
            for k in 0..3 {
                for l in 0..k {
                    assert!((t[k][l] - t[l][k]).abs() <= tol, "{name}: {t:?}");
                }
            }
        }
    }
}

/// T3117: each surface's share is [`apparent_mass`] of its strips and its
/// image's alone, bit for bit, under its name in the file's order, and the
/// shares add up to the whole on every sample.
#[test]
fn the_surfaces_shares_add_up() {
    let (_, runs) = runs();
    let (mut images, mut samples) = (0, 0);
    for (label, name) in runs.keys().filter(|(l, _)| l == "runs") {
        let mesh = mesh_of(label, name);
        let shares = apparent_mass_by_surface(&mesh, 0.3048);
        let own: Vec<usize> = (0..mesh.surfaces.len())
            .filter(|&k| !mesh.surfaces[k].reflected)
            .collect();
        let names: Vec<_> = own.iter().map(|&k| &mesh.surfaces[k].name).collect();
        assert_eq!(shares.iter().map(|s| &s.0).collect::<Vec<_>>(), names);
        images += mesh.surfaces.len() - own.len();
        for (n, (_, share)) in shares.iter().enumerate() {
            let end = own.get(n + 1).copied().unwrap_or(mesh.surfaces.len());
            let mut part = mesh.clone();
            part.strips = (own[n]..end)
                .flat_map(|k| mesh.strips[mesh.surface_strips(k)].to_vec())
                .collect();
            assert_eq!(*share, apparent_mass(&part, 0.3048), "{name}");
        }
        let whole = apparent_mass(&mesh, 0.3048);
        for (all, of) in [
            (
                whole.mass,
                shares.iter().map(|s| s.1.mass).collect::<Vec<_>>(),
            ),
            (whole.inertia, shares.iter().map(|s| s.1.inertia).collect()),
        ] {
            let tol = 1e-12 * peak(&all);
            for k in 0..3 {
                for l in 0..3 {
                    let sum: f64 = of.iter().map(|t| t[k][l]).sum();
                    assert!(
                        (sum - all[k][l]).abs() <= tol,
                        "{name}: {sum} {}",
                        all[k][l]
                    );
                }
            }
        }
        samples += 1;
    }
    assert!(samples > 40 && images > 20, "{samples} {images}");
}
