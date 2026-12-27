//! T2812: AVL's slope of the circulation with a control (`GAM_U_D`, GUCALC)
//! counts the freestream along the turned normals, not the vortices' own
//! velocity along them, as with the design variables (T1259,
//! exact_designs.rs). docs/trim.md's table is how far AVL's control
//! derivatives are from the tangents of solves whose normals are turned.
//! T3116: `Mesh::set_deflections` turns them by whole angles; docs/trim.md's
//! second table is how far apart the two are at 1, 5 and 10 degrees.

mod common;

use common::load_case;
use volar_aero::aic::{Aic, core_size, image_planes, normalwash_aic};
use volar_aero::linsolve::Lu;
use volar_aero::{OperatingPoint, Prepared, Totals};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::case::Case;

const SAMPLES: [&str; 3] = ["plane", "supra", "b737"];

fn point(case: &Case) -> OperatingPoint {
    let h = &case.avl.header;
    OperatingPoint {
        alpha: 4.0_f64.to_radians(),
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; case.avl.control_names().len()],
        mach: h.mach,
        xyz_ref: h.xyz_ref,
        cdref: h.cdp_used(),
    }
}

/// `mesh` with the normals at the control points turned by `x` degrees of
/// control `n`, to first order (their slope is `ENC_D`).
fn turned(mesh: &Mesh, n: usize, x: f64) -> Mesh {
    let mut out = mesh.clone();
    for v in &mut out.vortices {
        v.normal_control += v.normal_control_d[n] * x;
    }
    out
}

fn aic(case: &Case, mesh: &Mesh) -> Aic {
    let h = &case.avl.header;
    let beta = (1.0 - h.mach * h.mach).sqrt();
    normalwash_aic(mesh, beta, &image_planes(h), &core_size(h))
}

/// The full slope (AVL's plus the vortices' own velocity along the turned
/// normals) is the tangent of the exact circulation; AVL's alone is off by
/// a share of its peak (0.05 % to 7 % on these samples).
#[test]
fn the_full_slope_is_the_tangent() {
    for name in SAMPLES {
        let (case, mesh) = load_case(name);
        let p = point(&case);
        let vinf = Vec3::new(p.alpha.cos(), 0.0, p.alpha.sin());
        let a = aic(&case, &mesh);
        let lu = Lu::from_rows(a.n, &a.matrix).unwrap();
        let rhs = |n: &dyn Fn(usize) -> Vec3| -> Vec<f64> {
            (0..a.n)
                .map(|i| if a.lvnc[i] { -vinf.dot(n(i)) } else { 0.0 })
                .collect()
        };
        let base = lu
            .solve(&rhs(&|i| mesh.vortices[i].normal_control))
            .unwrap();
        for (n, control) in case.avl.control_names().iter().enumerate() {
            let slope = lu
                .solve(&rhs(&|i| mesh.vortices[i].normal_control_d[n]))
                .unwrap();
            // The matrix of the normals' slope, times the circulation.
            let mut turning = mesh.clone();
            for v in &mut turning.vortices {
                v.normal_control = v.normal_control_d[n];
            }
            let d = aic(&case, &turning);
            let own: Vec<f64> = (0..a.n)
                .map(|i| {
                    let w: f64 = d.row(i).iter().zip(&base).map(|(x, g)| x * g).sum();
                    if a.lvnc[i] { -w } else { 0.0 }
                })
                .collect();
            let own = lu.solve(&own).unwrap();
            let x = 1e-4;
            let at = turned(&mesh, n, x);
            let at_aic = aic(&case, &at);
            let exact = Lu::from_rows(at_aic.n, &at_aic.matrix)
                .unwrap()
                .solve(&rhs(&|i| at.vortices[i].normal_control))
                .unwrap();
            let max = |v: &[f64]| v.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
            let peak = max(&slope);
            let gap = |full: bool| {
                (0..a.n).fold(0.0_f64, |m, i| {
                    let own = if full { own[i] } else { 0.0 };
                    m.max((exact[i] - base[i] - x * (slope[i] + own)).abs())
                }) / peak
            };
            let share = max(&own) / peak;
            let what = format!("{name} {control}: {share}");
            assert!((5e-4..0.07).contains(&share), "{what}");
            assert!(gap(true) < 1e-10, "{what}: {}", gap(true));
            assert!((gap(false) / x / share - 1.0).abs() < 1e-3, "{what}");
        }
    }
}

fn solve(case: &Case, mesh: &Mesh) -> Totals {
    let p = point(case);
    let none = vec![0.0; mesh.n_designs];
    let ready = Prepared::new(&case.avl, mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
    ready.solve(&case.avl, mesh, &p, &none).unwrap().totals
}

/// docs/trim.md's table: AVL's derivative per degree, the slope of the
/// solves with the normals turned either way, and how far AVL's is below.
#[test]
fn the_page_has_the_table() {
    let mut table = String::new();
    for name in SAMPLES {
        let (case, mesh) = load_case(name);
        let base = solve(&case, &mesh);
        for (n, control) in case.avl.control_names().iter().enumerate() {
            let avl = &base.derivs.d[n];
            let full = |h: f64| {
                let [up, down] = [h, -h].map(|x| solve(&case, &turned(&mesh, n, x)).loads);
                [
                    up.cl - down.cl,
                    up.cm.x - down.cm.x,
                    up.cm.y - down.cm.y,
                    up.cm.z - down.cm.z,
                ]
                .map(|d| d / (2.0 * h))
            };
            let [full, half] = [full(0.1), full(0.05)];
            let names = ["CL", "Cl", "Cm", "Cn"];
            for (k, avl) in [avl.cl, avl.cm.x, avl.cm.y, avl.cm.z].iter().enumerate() {
                let what = format!("{name} {control} {}: {avl} {}", names[k], full[k]);
                // The step of the difference doesn't matter.
                assert!((full[k] - half[k]).abs() < 2e-9, "{what} {}", half[k]);
                // 0 by symmetry.
                if avl.abs() < 1e-10 {
                    assert!(full[k].abs() < 1e-10, "{what}");
                    continue;
                }
                table += &format!(
                    "| {name} | {control} | {} | {avl:.3e} | {:.3e} | {:.1} % |\n",
                    names[k],
                    full[k],
                    100.0 * (1.0 - avl / full[k])
                );
            }
        }
    }
    let page = volar_testdata::doc_text("docs/trim.md");
    assert!(page.contains(&table), "docs/trim.md should have:\n{table}");
}

/// `mesh` solved with control `n` at `delta` degrees: AVL's way, and with
/// the normals turned.
fn both(case: &Case, mesh: &Mesh, n: usize, delta: f64) -> [Totals; 2] {
    let mut p = point(case);
    let mut delcon = p.delcon.clone();
    delcon[n] = delta;
    let none = vec![0.0; mesh.n_designs];
    let mut turned = mesh.clone();
    turned.set_deflections(&none, &delcon);
    let at = |mesh: &Mesh, p: &OperatingPoint| {
        let ready = Prepared::new(&case.avl, mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
        ready.solve(&case.avl, mesh, p, &none).unwrap().totals
    };
    let exact = at(&turned, &p);
    p.delcon = delcon;
    // T3234: the library's own.
    let whole = volar_aero::whole_angles::solve_whole_angles(
        &case.avl,
        mesh,
        &p,
        &none,
        volar_aero::ForceOptions::default(),
    );
    assert_eq!(whole.unwrap().totals, exact);
    [at(mesh, &p), exact]
}

fn coefficients(t: &Totals) -> [f64; 4] {
    let l = &t.loads;
    [l.cl, l.cm.x, l.cm.y, l.cm.z]
}

/// At zero the same solve bit for bit; for small angles the slope is the
/// tangent of the table above.
#[test]
fn whole_angles_start_as_the_tangent() {
    for name in SAMPLES {
        let (case, mesh) = load_case(name);
        for (n, control) in case.avl.control_names().iter().enumerate() {
            let [linear, exact] = both(&case, &mesh, n, 0.0);
            assert_eq!(linear, exact, "{name} {control}");
            let (h, x) = (0.1, 0.01);
            let slope = |up: Totals, down: Totals, h: f64| {
                let (up, down) = (coefficients(&up), coefficients(&down));
                std::array::from_fn::<f64, 4, _>(|k| (up[k] - down[k]) / (2.0 * h))
            };
            let [up, down] = [h, -h].map(|x| solve(&case, &turned(&mesh, n, x)));
            let tangent = slope(up, down, h);
            let [up, down] = [x, -x].map(|x| both(&case, &mesh, n, x)[1].clone());
            let whole = slope(up, down, x);
            for (a, b) in whole.iter().zip(&tangent) {
                assert!(
                    (a - b).abs() < 2e-9,
                    "{name} {control}: {whole:?} {tangent:?}"
                );
            }
        }
    }
}

/// A rectangular tail that turns as a whole: as many degrees on its control
/// give the totals of the same angle in its `Ainc`, to round-off. AVL's
/// own solve of the control doesn't.
#[test]
fn an_all_moving_tail_is_its_incidence() {
    let text = |ainc: f64| {
        let control = "CONTROL\nstab 1.0 0.0 0. 1. 0. 1.0\n";
        format!(
            "t\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0.25 0.0 0.0\n\
             SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\nANGLE\n2.0\n\
             SECTION\n0.0 0.0 0.0 1.2 0.0\nSECTION\n0.2 5.0 0.4 0.8 0.0\n\
             SURFACE\nTail\n6 1.0 8 1.0\nYDUPLICATE\n0.0\n\
             SECTION\n5.0 0.0 0.5 0.7 {ainc}\n{control}SECTION\n5.0 1.5 0.5 0.7 {ainc}\n{control}"
        )
    };
    let solved = |ainc: f64, delta: f64, whole: bool| {
        let file = volar_io::avl::parse_avl(&text(ainc)).unwrap();
        let mut mesh = Mesh::from_avl(&file, std::path::Path::new(""), false).unwrap();
        let mut p = OperatingPoint {
            alpha: 4.0_f64.to_radians(),
            beta: 0.0,
            wrot: Vec3::ZERO,
            delcon: vec![delta],
            mach: 0.0,
            xyz_ref: file.header.xyz_ref,
            cdref: 0.0,
        };
        if whole {
            mesh.set_deflections(&[], &[delta]);
            p.delcon = vec![0.0];
        }
        let ready = Prepared::new(&file, &mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
        let t = ready.solve(&file, &mesh, &p, &[]).unwrap().totals;
        let l = &t.loads;
        [l.cl, l.cd, l.cm.y]
    };
    let mut worst = 0.0_f64;
    for (ainc, delta) in [
        (0.0, 1.0),
        (0.0, -5.0),
        (0.0, 10.0),
        (3.0, -8.0),
        (-2.0, 25.0),
    ] {
        let want = solved(ainc + delta, 0.0, false);
        let got = solved(ainc, delta, true);
        let linear = solved(ainc, delta, false);
        for k in 0..3 {
            let what = format!("{ainc} + {delta}: {got:?} {want:?}");
            assert!((got[k] - want[k]).abs() < 1e-12, "{what}");
            worst = worst.max((linear[k] - want[k]).abs());
        }
    }
    assert!(worst > 1e-3, "{worst}");
}

/// docs/trim.md's second table: what each control's main coefficient gains
/// at 1, 5 and 10 degrees, AVL's way and with the normals turned.
#[test]
fn the_page_has_the_table_of_whole_angles() {
    let mut table = String::new();
    for (name, control, k) in [
        ("plane", "aileron", 1),
        ("plane", "elevator", 2),
        ("plane", "rudder", 3),
        ("supra", "flap", 0),
        ("supra", "aileron", 1),
        ("supra", "elevator", 2),
        ("b737", "flap", 0),
        ("b737", "aileron", 1),
        ("b737", "elevator", 2),
        ("b737", "rudder", 3),
    ] {
        let (case, mesh) = load_case(name);
        let names = case.avl.control_names();
        let n = names.iter().position(|c| *c == control).unwrap();
        let zero = coefficients(&solve(&case, &mesh))[k];
        for delta in [1.0, 5.0, 10.0] {
            let [linear, exact] = both(&case, &mesh, n, delta).map(|t| coefficients(&t)[k] - zero);
            table += &format!(
                "| {name} | {control} | {} | {delta} | {linear:.4e} | {exact:.4e} | {:.1} % |\n",
                ["CL", "Cl", "Cm", "Cn"][k],
                100.0 * (1.0 - linear / exact)
            );
        }
    }
    let page = volar_testdata::doc_text("docs/trim.md");
    assert!(page.contains(&table), "docs/trim.md should have:\n{table}");
}
