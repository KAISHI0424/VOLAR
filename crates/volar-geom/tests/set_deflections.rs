//! T3116: `Mesh::set_deflections` turns the normals about the hinge axes.

use volar_geom::Vec3;
use volar_geom::mesh::{Mesh, VortexElement};

/// Samples with controls: `supra` has two on the same strips, it and `d81`
/// design variables too.
const SAMPLES: [&str; 5] = ["plane", "supra", "b737", "bd", "d81"];

fn mesh(name: &str) -> Mesh {
    let runs = volar_testdata::workspace_root().join("reference/avl-3.52/runs");
    let bytes = std::fs::read(runs.join(format!("{name}.avl"))).unwrap();
    let file = volar_geom::input::load_avl_bytes(&bytes, &runs).unwrap();
    Mesh::from_avl(&file, &runs, false).unwrap()
}

/// Every vector the call sets: the two normals, then their slopes with the
/// controls and with the designs.
fn vectors(v: &VortexElement) -> Vec<Vec3> {
    let slopes = [
        &v.normal_control_d,
        &v.normal_vortex_d,
        &v.normal_control_g,
        &v.normal_vortex_g,
    ];
    let slopes = slopes.into_iter().flatten().copied();
    [v.normal_control, v.normal_vortex]
        .into_iter()
        .chain(slopes)
        .collect()
}

fn bits(m: &Mesh) -> Vec<[u64; 3]> {
    let all = m.vortices.iter().flat_map(vectors);
    all.map(|x| [x.x.to_bits(), x.y.to_bits(), x.z.to_bits()])
        .collect()
}

fn turned(m: &Mesh, deldes: &[f64], delcon: &[f64]) -> Mesh {
    let mut out = m.clone();
    out.set_deflections(deldes, delcon);
    out
}

/// Some deflection of each variable, a different one for each.
fn some(n: usize, scale: f64) -> Vec<f64> {
    (0..n)
        .map(|k| scale * (1.0 + 0.5 * k as f64) * [1.0, -1.0][k % 2])
        .collect()
}

/// Zero is the built mesh and the designs' alone, bit for bit, and nothing
/// of an earlier call stays.
#[test]
fn zero_and_repeated_calls() {
    for name in SAMPLES {
        let m = mesh(name);
        assert!(m.n_controls > 0, "{name}");
        let (g0, d0) = (vec![0.0; m.n_designs], vec![0.0; m.n_controls]);
        assert_eq!(bits(&turned(&m, &g0, &d0)), bits(&m), "{name}");
        let g = some(m.n_designs, 2.0);
        let mut designs = m.clone();
        designs.set_design_deflections(&g);
        assert_eq!(bits(&turned(&m, &g, &d0)), bits(&designs), "{name}");
        let d = some(m.n_controls, 7.0);
        let there = turned(&m, &g, &d);
        assert_ne!(bits(&there), bits(&designs), "{name}");
        let mut again = turned(&m, &some(m.n_designs, -1.0), &some(m.n_controls, 40.0));
        again.set_deflections(&g, &d);
        assert_eq!(bits(&again), bits(&there), "{name}");
        again.set_deflections(&g0, &d0);
        assert_eq!(bits(&again), bits(&m), "{name}: back to zero");
        // Only the normals: the panels stay.
        let still = |m: &Mesh| -> Vec<_> {
            let v = m.vortices.iter();
            v.map(|v| (v.left, v.right, v.control_point, v.control_gain.clone()))
                .collect()
        };
        assert_eq!(still(&there), still(&m), "{name}");
        assert_eq!(there.strips, m.strips, "{name}");
    }
}

/// One control alone: the part along the hinge axis stays, the part across
/// it turns by gain times deflection, right-handed; a vortex off the control
/// keeps its normals.
#[test]
fn one_control_turns_by_its_angle() {
    let mut checked = 0;
    for name in SAMPLES {
        let m = mesh(name);
        for n in 0..m.n_controls {
            for delta in [-170.0, -20.0, 1e-3, 5.0, 90.0] {
                let mut d = vec![0.0; m.n_controls];
                d[n] = delta;
                let t = turned(&m, &vec![0.0; m.n_designs], &d);
                for strip in &m.strips {
                    let axis = strip.hinges[n].axis;
                    for i in strip.first_vortex..strip.first_vortex + strip.n_vortices {
                        let (a, b) = (&m.vortices[i], &t.vortices[i]);
                        if a.control_gain[n] == 0.0 {
                            assert_eq!(vectors(a), vectors(b), "{name} {n} vortex {i}");
                            continue;
                        }
                        let angle = (a.control_gain[n] * delta).to_radians();
                        for (x, y) in [
                            (a.normal_control, b.normal_control),
                            (a.normal_vortex, b.normal_vortex),
                        ] {
                            let what = format!("{name} control {n} at {delta}, vortex {i}");
                            assert!((y.dot(y) - 1.0).abs() < 1e-14, "{what}");
                            assert!((x.dot(axis) - y.dot(axis)).abs() < 1e-15, "{what}");
                            let [p, q] = [x, y].map(|v| v - axis * v.dot(axis));
                            // cos and sin of the angle between the parts across.
                            let size = p.dot(p);
                            assert!((p.dot(q) / size - angle.cos()).abs() < 1e-14, "{what}");
                            let sin = p.cross(q).dot(axis) / size;
                            assert!((sin - angle.sin()).abs() < 1e-14, "{what}");
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 10_000, "{checked}");
}

/// The slopes are those of the turned normals: central differences of the
/// normals with every variable, where several controls and designs are set
/// at once.
#[test]
fn the_slopes_are_the_turned_normals_own() {
    let step = 1e-3;
    let mut both = 0;
    for name in SAMPLES {
        let m = mesh(name);
        let (g, d) = (some(m.n_designs, 1.5), some(m.n_controls, 12.0));
        let at = turned(&m, &g, &d);
        let around = |of: &[f64], k: usize| {
            [step, -step].map(|h| {
                let mut x = of.to_vec();
                x[k] += h;
                x
            })
        };
        for n in 0..m.n_controls {
            let [up, down] = around(&d, n).map(|d| turned(&m, &g, &d));
            for (i, v) in at.vortices.iter().enumerate() {
                let (u, w) = (&up.vortices[i], &down.vortices[i]);
                for (got, a, b) in [
                    (v.normal_control_d[n], u.normal_control, w.normal_control),
                    (v.normal_vortex_d[n], u.normal_vortex, w.normal_vortex),
                ] {
                    let gap = (a - b) * (0.5 / step) - got;
                    assert!(gap.dot(gap).sqrt() < 1e-11, "{name} {n} {i}: {gap:?}");
                }
                both += usize::from(v.control_gain.iter().filter(|c| **c != 0.0).count() > 1);
            }
        }
        for n in 0..m.n_designs {
            let [up, down] = around(&g, n).map(|g| turned(&m, &g, &d));
            for (i, v) in at.vortices.iter().enumerate() {
                // ENV_G is not the slope of ENV where the two normals
                // differ (AVL's EMAG_G): ENC_G only.
                let (a, b) = (
                    up.vortices[i].normal_control,
                    down.vortices[i].normal_control,
                );
                let gap = (a - b) * (0.5 / step) - v.normal_control_g[n];
                assert!(
                    gap.dot(gap).sqrt() < 1e-11,
                    "{name} design {n} {i}: {gap:?}"
                );
            }
        }
    }
    assert!(both > 100, "{both} vortices on two controls");
}

#[test]
#[should_panic(expected = "one DELCON per control variable")]
fn too_few_deflections() {
    let mut m = mesh("plane");
    m.set_deflections(&[], &[0.0]);
}
