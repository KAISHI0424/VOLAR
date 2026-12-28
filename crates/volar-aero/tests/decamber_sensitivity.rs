//! T1034: decambering's strip sensitivity matrix
//! (`volar_aero::decamber::StripCamber`, `Prepared::strip_camber`).
//!
//! On plane, bd (a fuselage body: the bodies' velocities enter the
//! right-hand sides) and b737, at a state with alpha, beta and rotation:
//! the matrix times a camber vector equals the lift change of a full
//! re-solve to 1e-12 of the largest change. The full re-solve gives each
//! strip its own design variable whose control-point normal derivative is
//! the strip's camber normal (`camber_normal`), builds a fresh setup on
//! that mesh (the solver's own design path: GUCALC's design right-hand
//! sides, its own factorization) and sums the circulation at the camber
//! vector as GAMSUM does. Linearity: twice the vector gives twice the
//! change; a vector on one strip gives that strip's column.

use std::path::Path;

use volar_aero::decamber::{camber_normal, strip_cl_gamma};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_testdata::runs_dir;

fn load(name: &str) -> (volar_io::avl::AvlFile, Mesh) {
    let path = runs_dir().join(name);
    let case = volar_io::case::load(&path).unwrap();
    let mesh = Mesh::from_avl(&case.avl, path.parent().unwrap_or(Path::new(".")), false).unwrap();
    (case.avl, mesh)
}

fn point(file: &volar_io::avl::AvlFile, mesh: &Mesh) -> OperatingPoint {
    OperatingPoint {
        alpha: 4f64.to_radians(),
        beta: 2f64.to_radians(),
        wrot: Vec3::new(0.01, -0.02, 0.015),
        delcon: vec![0.0; mesh.n_controls],
        mach: file.header.mach,
        xyz_ref: file.header.xyz_ref,
        cdref: 0.0,
    }
}

/// The state's circulation from unit circulations, as GAMSUM sums them.
fn gamma(units: &[Vec<f64>; 6], p: &OperatingPoint) -> Vec<f64> {
    let v = volar_aero::vinfab(p.alpha, p.beta).v;
    let w = [v.x, v.y, v.z, p.wrot.x, p.wrot.y, p.wrot.z];
    (0..units[0].len())
        .map(|i| {
            let mut s = units[0][i] * w[0];
            for u in 1..6 {
                s += units[u][i] * w[u];
            }
            s
        })
        .collect()
}

/// A camber vector with every strip's own value (radians).
fn camber(n: usize, scale: f64) -> Vec<f64> {
    (0..n)
        .map(|j| {
            #[allow(clippy::cast_precision_loss)]
            let x = j as f64;
            scale * 0.01 * (0.7 * x).sin()
        })
        .collect()
}

fn times(m: &[Vec<f64>], d: &[f64]) -> Vec<f64> {
    m.iter()
        .map(|row| row.iter().zip(d).map(|(a, b)| a * b).sum())
        .collect()
}

fn check(name: &str) {
    let (file, mesh) = load(name);
    let p = point(&file, &mesh);
    let prep = Prepared::new(&file, &mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
    let sens = prep.strip_camber(&mesh).unwrap();
    let v = volar_aero::vinfab(p.alpha, p.beta).v;
    let s = sens.matrix(&mesh, v, p.wrot);
    let ns = mesh.strips.len();
    assert_eq!(s.len(), ns);
    assert!(s.iter().all(|r| r.len() == ns));

    // The full re-solve through the design path: one design per strip.
    let mut m2 = mesh.clone();
    let nd = mesh.n_designs;
    for j in 0..ns {
        let dn = camber_normal(&mesh, j);
        let first = mesh.strips[j].first_vortex;
        for (i, v) in m2.vortices.iter_mut().enumerate() {
            let own = i >= first && i < first + dn.len();
            v.normal_control_g
                .push(if own { dn[i - first] } else { Vec3::ZERO });
            v.normal_vortex_g.push(Vec3::ZERO);
        }
    }
    m2.n_designs = nd + ns;
    let prep2 = Prepared::new(&file, &m2, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
    let cl_at = |delta: &[f64]| {
        let mut deldes = vec![0.0; nd];
        deldes.extend_from_slice(delta);
        strip_cl_gamma(&m2, &gamma(&prep2.unit_gammas_at(&p, &deldes), &p))
    };
    let base = cl_at(&vec![0.0; ns]);
    for scale in [1.0, 2.0] {
        let d = camber(ns, scale);
        let full: Vec<f64> = cl_at(&d).iter().zip(&base).map(|(a, b)| a - b).collect();
        let lin = times(&s, &d);
        let peak = full.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        assert!(peak > 1e-4, "{name}: a real change ({peak})");
        for (i, (a, b)) in lin.iter().zip(&full).enumerate() {
            assert!(
                (a - b).abs() <= 1e-12 * peak,
                "{name} strip {i}: {a} vs {b} (peak {peak})"
            );
        }
    }
    // One strip's camber: that strip's column.
    let j = ns / 3;
    let mut d = vec![0.0; ns];
    d[j] = 0.02;
    let full: Vec<f64> = cl_at(&d).iter().zip(&base).map(|(a, b)| a - b).collect();
    let peak = full.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    for (i, row) in s.iter().enumerate() {
        assert!(
            (row[j] * 0.02 - full[i]).abs() <= 1e-12 * peak,
            "{name} strip {i}"
        );
    }
}

/// T3410: the circulations summed unit by unit, without the units the state
/// has nothing of, are GAMSUM's sums bit for bit (but for the sign of a
/// zero), and the matrix is their strips' lift, on one thread (plane) and on
/// several (bd).
#[test]
fn the_unit_sums_are_gamsums() {
    for name in ["plane.avl", "bd.avl"] {
        let (file, mesh) = load(name);
        let skewed = point(&file, &mesh);
        let level = OperatingPoint {
            beta: 0.0,
            wrot: Vec3::ZERO,
            ..skewed.clone()
        };
        let rolling = OperatingPoint {
            wrot: Vec3::new(0.02, 0.0, 0.0),
            ..level.clone()
        };
        let xyz = skewed.xyz_ref;
        let prep = Prepared::new(&file, &mesh, skewed.mach, xyz, xyz).unwrap();
        let camber = prep.strip_camber(&mesh).unwrap();
        // Adding 0.0 makes -0.0 a plain zero.
        let bits = |v: &[f64]| -> Vec<u64> { v.iter().map(|x| (x + 0.0).to_bits()).collect() };
        for p in [&skewed, &level, &rolling] {
            let vinf = volar_aero::vinfab(p.alpha, p.beta).v;
            let matrix = camber.matrix(&mesh, vinf, p.wrot);
            assert_eq!(matrix.len(), mesh.strips.len());
            for j in 0..mesh.strips.len() {
                let want = gamma(camber.unit_gamma(j), p);
                assert_eq!(
                    bits(&camber.gamma(j, vinf, p.wrot)),
                    bits(&want),
                    "{name} {j}"
                );
                let column: Vec<f64> = matrix.iter().map(|row| row[j]).collect();
                assert_eq!(
                    bits(&column),
                    bits(&strip_cl_gamma(&mesh, &want)),
                    "{name} {j}"
                );
            }
        }
    }
}

#[test]
fn plane_matrix_equals_a_full_resolve() {
    check("plane.avl");
}

#[test]
fn bd_with_a_body_equals_a_full_resolve() {
    check("bd.avl");
}

#[test]
fn b737_matrix_equals_a_full_resolve() {
    let t = std::time::Instant::now();
    check("b737.avl");
    eprintln!("b737 check took {:?}", t.elapsed());
}

/// The cost recorded in docs/performance.md (T1034): building the strip
/// solutions on b737 once per geometry.
#[test]
fn b737_cost() {
    let (file, mesh) = load("b737.avl");
    let p = point(&file, &mesh);
    let prep = Prepared::new(&file, &mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
    let t = std::time::Instant::now();
    let sens = prep.strip_camber(&mesh).unwrap();
    let build = t.elapsed();
    let t = std::time::Instant::now();
    let v = volar_aero::vinfab(p.alpha, p.beta).v;
    let m = sens.matrix(&mesh, v, p.wrot);
    let matrix = t.elapsed();
    eprintln!(
        "b737: {} strips, {} vortices: strip camber solutions {build:?}, matrix at a state {matrix:?}",
        mesh.strips.len(),
        mesh.vortices.len()
    );
    assert_eq!(m.len(), mesh.strips.len());
}
