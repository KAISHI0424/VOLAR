//! T1019 (plan A1): the alpha (z freestream) unit solution's normalwash
//! split by the surface that induced it. On plane, b737, supra and bd the
//! parts sum to the whole to 1e-12 of its peak; where the wake-shedding
//! rows hold, the whole cancels the unit onset's normalwash (bodies'
//! sources aside); a one-surface mesh gives the whole bit for bit. T1060:
//! with the bodies' own part they cancel the onset on the samples with
//! bodies too, for every unit solution.

mod common;

use volar_aero::aic::{core_size, image_planes, normalwash_aic};
use volar_aero::exec::Prepared;
use volar_aero::lag::{body_normalwash, normalwash, surface_normalwash};
use volar_aero::prandtl_glauert;
use volar_aero::unit::UNITS;
use volar_geom::Vec3;

/// Unit 2: the z freestream, the alpha unit at alpha 0.
const UNIT_Z: usize = 2;

fn check(name: &str) -> (usize, f64) {
    let (case, mesh) = common::load_case(name);
    let h = &case.avl.header;
    let beta = prandtl_glauert(h.mach).unwrap();
    let aic = normalwash_aic(&mesh, beta, &image_planes(h), &core_size(h));
    let p = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
    let gam = p.unit_gamma(UNIT_Z);
    let whole = normalwash(&aic, gam);
    let parts = surface_normalwash(&mesh, &aic, gam);
    assert_eq!(parts.len(), mesh.surfaces.len(), "{name}");
    // The surfaces' vortex ranges tile the lattice.
    let mut next = 0;
    for s in &mesh.surfaces {
        assert_eq!(s.first_vortex, next, "{name}: {}", s.name);
        next += s.n_span * s.n_chord;
    }
    assert_eq!(next, mesh.vortices.len(), "{name}");
    let peak = whole.iter().fold(0.0f64, |m, w| m.max(w.abs()));
    assert!(peak > 0.1, "{name}: {peak}");
    let mut worst = 0.0f64;
    for (i, w) in whole.iter().enumerate() {
        let sum: f64 = parts.iter().map(|p| p[i]).sum();
        worst = worst.max((sum - w).abs());
    }
    assert!(worst <= 1e-12 * peak, "{name}: {worst} of {peak}");
    // Wake-shedding rows of a body-free mesh: the induced normalwash
    // cancels the unit onset (0, 0, 1) . n.
    if mesh.bodies.is_empty() {
        for (i, v) in mesh.vortices.iter().enumerate() {
            if aic.lvnc[i] {
                let onset = v.normal_control.z;
                assert!(
                    (whole[i] + onset).abs() <= 1e-12 * peak.max(1.0),
                    "{name} row {i}: {} vs {}",
                    whole[i],
                    -onset
                );
            }
        }
    }
    (mesh.surfaces.len(), worst / peak)
}

#[test]
fn parts_sum_to_the_whole_on_four_samples() {
    for name in ["plane", "b737", "supra", "bd"] {
        let (n, rel) = check(name);
        assert!(n >= 2, "{name}: {n} surfaces");
        eprintln!("{name}: {n} surfaces, worst {rel:.1e} of the peak");
    }
}

#[test]
fn one_surface_is_the_whole_bit_for_bit() {
    let (case, mut mesh) = common::load_case("plane");
    // Keep the first surface only (the wing) and its vortices.
    let s0 = mesh.surfaces[0].clone();
    let nv = s0.n_span * s0.n_chord;
    mesh.surfaces.truncate(1);
    mesh.vortices.truncate(nv);
    let h = &case.avl.header;
    let beta = prandtl_glauert(h.mach).unwrap();
    let aic = normalwash_aic(&mesh, beta, &image_planes(h), &core_size(h));
    let gam: Vec<f64> = (0..nv).map(|j| ((j * 7 + 3) % 11) as f64 - 5.0).collect();
    let whole = normalwash(&aic, &gam);
    let parts = surface_normalwash(&mesh, &aic, &gam);
    assert_eq!(parts.len(), 1);
    for (a, b) in parts[0].iter().zip(&whole) {
        assert_eq!(a.to_bits(), b.to_bits());
    }
}

/// T1060: on every row that holds V.n, the surfaces' parts, the bodies' and
/// the unit onset's normalwash sum to zero, for the three freestreams and
/// the three rotations. The bodies' part is what is missing without it.
#[test]
fn surfaces_bodies_and_onset_cancel() {
    for name in ["bd", "bd2", "supra", "b737"] {
        let (case, mesh) = common::load_case(name);
        let h = &case.avl.header;
        let beta = prandtl_glauert(h.mach).unwrap();
        let aic = normalwash_aic(&mesh, beta, &image_planes(h), &core_size(h));
        let p = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
        let bodies = p.body_velocities();
        assert_eq!(bodies.is_some(), !mesh.bodies.is_empty(), "{name}");
        let [x, y, z] = h.xyz_ref;
        let about = Vec3::new(x, y, z);
        let mut largest = 0.0f64;
        for unit in 0..UNITS {
            let parts = surface_normalwash(&mesh, &aic, p.unit_gamma(unit));
            let of_bodies = match bodies {
                Some(b) => body_normalwash(&mesh, b, unit),
                None => vec![0.0; mesh.vortices.len()],
            };
            let axis = [Vec3::X, Vec3::Y, Vec3::Z][unit % 3];
            let onset = mesh.vortices.iter().map(|v| {
                let seen = if v.sees_freestream { axis } else { Vec3::ZERO };
                let v_unit = if unit < 3 {
                    seen
                } else {
                    (v.control_point - about).cross(seen)
                };
                v_unit.dot(v.normal_control)
            });
            let rows: Vec<[f64; 3]> = (onset.enumerate())
                .filter(|(i, _)| aic.lvnc[*i])
                .map(|(i, on)| [parts.iter().map(|p| p[i]).sum(), of_bodies[i], on])
                .collect();
            assert!(rows.len() > 100, "{name}");
            let peak = rows.iter().flatten().fold(0.0f64, |m, w| m.max(w.abs()));
            let left = |r: &[f64; 3]| r.iter().sum::<f64>().abs();
            let worst = rows.iter().map(left).fold(0.0, f64::max);
            assert!(
                worst <= 1e-12 * peak,
                "{name} unit {unit}: {worst} of {peak}"
            );
            let body = rows.iter().fold(0.0f64, |m, r| m.max(r[1].abs()));
            largest = largest.max(body / peak);
        }
        // The bodies' part is no small thing where there are bodies.
        assert_eq!(largest > 0.05, bodies.is_some(), "{name}: {largest}");
    }
}

#[test]
#[should_panic(expected = "six velocities per vortex")]
fn body_velocities_of_another_mesh_are_refused() {
    let (_, mesh) = common::load_case("plane");
    let _ = body_normalwash(&mesh, &[Vec3::ZERO; 12], 0);
}
