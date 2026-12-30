//! T3171: a section polar's measured `cm` replaces the moment the lattice
//! gives the airfoil's camber line, so the camber counts once.
//!
//! - On a wing 1000 chords wide `camber_moment` is the lattice's own strip
//!   moment (camber less flat section) at sweeps, incidences, Mach numbers
//!   and alphas, to 5e-6; it is exactly 0 without camber and on a `NOALBE`
//!   surface.
//! - With a constant polar `cm` such a wing's strips have that `cm`, once.
//! - What a solve gains by a polar `cm` is the `cm` less the camber's
//!   moment, by hand to 1e-12, and the same with the flap deflected: the
//!   flap's own moment and the pitch rate's stay.
//! - A deflected flap's `control_moment` (T3184) is the lattice's own on such
//!   a wing, linear in the deflection, and near thin airfoil theory's; its
//!   `turned_moment` (T3746) is the lattice's own on the mesh with the flap
//!   turned by its whole angle.
//! - The totals' derivatives equal central differences (1e-6) on a swept
//!   cambered wing with dihedral, in sideslip and rotation.

use proptest::prelude::*;
use volar_aero::camber::{camber_moment, control_moment, turned_moment};
use volar_aero::exec::{OperatingPoint, Prepared, Solution};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::{AvlFile, parse_avl};
use volar_testdata::runs_dir;

const XREF: [f64; 3] = [0.25, 0.0, 0.0];

/// A wing of half span `half` with a quarter-chord sweep slope `tan`, a tip
/// `rise` up, chords `root` and `tip`, one incidence, one NACA airfoil and a
/// plain flap over its last quarter.
struct Wing {
    half: f64,
    tan: f64,
    rise: f64,
    chords: [f64; 2],
    incidence: f64,
    more: &'static str,
    strips: usize,
}

const LONG: Wing = Wing {
    half: 500.0,
    tan: 0.0,
    rise: 0.0,
    chords: [1.0, 1.0],
    incidence: 0.0,
    more: "",
    strips: 40,
};

impl Wing {
    fn build(&self, naca: &str) -> (AvlFile, Mesh) {
        let [root, tip] = self.chords;
        let (half, rise, ainc) = (self.half, self.rise, self.incidence);
        let x = half * self.tan + 0.25 * (root - tip);
        let (more, strips) = (self.more, self.strips);
        let end = format!("NACA\n{naca}\nCONTROL\nflap 1.0 0.75 0 0 0 1\n");
        let avl = parse_avl(&format!(
            "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
             SURFACE\nWing\n8 1.0 {strips} 1.0\nYDUPLICATE\n0.0\n{more}\
             SECTION\n0 0 0 {root} {ainc}\n{end}SECTION\n{x} {half} {rise} {tip} {ainc}\n{end}"
        ))
        .unwrap();
        let mesh = Mesh::from_avl(&avl, &runs_dir(), false).unwrap();
        (avl, mesh)
    }
}

fn at(alpha: f64, mach: f64) -> OperatingPoint {
    OperatingPoint {
        alpha,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0],
        mach,
        xyz_ref: XREF,
        cdref: 0.0,
    }
}

/// The solve at `p`, with every strip's polar `cm` and slope `(cm, dcm/dcl)`
/// about cl 0 when given.
fn solve(avl: &AvlFile, mesh: &Mesh, p: &OperatingPoint, polar: Option<(f64, f64)>) -> Solution {
    let prep = Prepared::new(avl, mesh, p.mach, XREF, XREF).unwrap();
    match polar {
        None => prep.solve(avl, mesh, p, &[]).unwrap(),
        Some((c0, c1)) => {
            let moment = move |_: usize, cl: f64| Some((c0 + c1 * cl, c1));
            prep.solve_with_polar_moments(avl, mesh, p, &[], &|_, _| None, &moment)
                .unwrap()
        }
    }
}

#[test]
fn a_long_wings_strips_have_the_camber_moment() {
    let mut seen = Vec::new();
    for (tan, incidence, mach) in [
        (0.0, 0.0, 0.0),
        (0.0, 0.0, 0.6),
        (0.0, 5.0, 0.0),
        (0.6, 0.0, 0.0),
        (0.6, -3.0, 0.6),
    ] {
        let w = Wing {
            tan,
            incidence,
            ..LONG
        };
        let ((avl, bent), (_, flat)) = (w.build("4412"), w.build("0012"));
        let j = 15;
        let camber = camber_moment(&bent, j, (1.0f64 - mach * mach).sqrt());
        assert_eq!(camber_moment(&flat, j, 1.0), 0.0);
        for alpha in [0.0f64, 0.1, -0.2] {
            let p = at(alpha, mach);
            let cm = |m: &Mesh, polar| solve(&avl, m, &p, polar).strips[j].cm_c4.y;
            let along = alpha.cos() * alpha.cos();
            let want = camber * along;
            let got = cm(&bent, None) - cm(&flat, None);
            let what = format!("{tan} {incidence} {mach} {alpha}: {got} {want}");
            assert!((got - want).abs() < 5e-6 * want.abs(), "{what}");
            // The measured moment once, as a flat section's strip has it.
            let (once, alone) = (cm(&bent, Some((-0.09, 0.0))), cm(&flat, Some((-0.09, 0.0))));
            assert!((once - alone).abs() < 5e-7, "{what}: {once} {alone}");
            assert!(
                (alone / bent.strips[j].spanwise.y + 0.09).abs() < 5e-5,
                "{what}: {alone}"
            );
        }
        seen.push(camber);
    }
    // NACA 4412 in thin airfoil theory: -0.1062 about the quarter chord.
    assert!((seen[0] + 0.106).abs() < 2e-3, "{seen:?}");
    assert!((seen[1] / seen[0] - 1.25).abs() < 1e-12);
    let cos = 1.0 / (1.0f64 + 0.36).sqrt();
    assert!((seen[3] / seen[0] - cos).abs() < 1e-12);
}

/// T3184: what a flap deflected by 10 and -4 degrees adds to the strip
/// moment of a wing 1000 chords wide, at two sweeps and Mach numbers.
#[test]
fn a_long_wings_strips_have_the_flaps_moment() {
    let mut seen = Vec::new();
    for (tan, incidence, mach) in [
        (0.0, 0.0, 0.0),
        (0.0, 0.0, 0.6),
        (0.0, 5.0, 0.0),
        (0.6, 0.0, 0.0),
    ] {
        let w = Wing {
            tan,
            incidence,
            ..LONG
        };
        let (avl, mesh) = w.build("4412");
        let j = 15;
        let beta = (1.0f64 - mach * mach).sqrt();
        let ten = control_moment(&mesh, j, beta, &[10.0]);
        for flap in [10.0, -4.0] {
            let mut p = at(0.0, mach);
            let clean = solve(&avl, &mesh, &p, None).strips[j].cm_c4.y;
            p.delcon = vec![flap];
            let got = solve(&avl, &mesh, &p, None).strips[j].cm_c4.y - clean;
            let want = control_moment(&mesh, j, beta, &p.delcon);
            assert!((want - ten * flap / 10.0).abs() < 1e-15);
            let what = format!("{tan} {incidence} {mach} {flap}: {got} {want}");
            assert!((got - want).abs() < 5e-6 * want.abs(), "{what}");
        }
        assert_eq!(control_moment(&mesh, j, beta, &[0.0]), 0.0);
        seen.push(ten / 10.0f64.to_radians());
        // T3746: turned by its whole angle, the lattice's own on that mesh too.
        let by = |flap: f64| {
            let mut mesh = mesh.clone();
            mesh.set_deflections(&[], &[flap]);
            mesh
        };
        let still = by(0.0);
        assert_eq!(turned_moment((&still, &still), j, beta), 0.0);
        let p = at(0.0, mach);
        let clean = solve(&avl, &still, &p, None).strips[j].cm_c4.y;
        for flap in [40.0, 10.0, -25.0, 1e-4] {
            let turned = by(flap);
            let want = turned_moment((&still, &turned), j, beta);
            let got = solve(&avl, &turned, &p, None).strips[j].cm_c4.y - clean;
            let what = format!("{tan} {incidence} {mach} {flap}: {got} {want}");
            assert!((got - want).abs() < 5e-6 * want.abs() + 1e-13, "{what}");
            // The straight-line change is short of it by a third at 40 deg.
            let ratio = want / control_moment(&mesh, j, beta, &[flap]);
            let most = if flap == 40.0 {
                (1.35, 1.52)
            } else {
                (1.0, 1.1)
            };
            assert!((most.0..most.1).contains(&ratio), "{what}: {ratio}");
        }
    }
    // Hinge at 0.75 of the chord: -sin(120)(1 - cos(120)) / 2 per radian,
    // which eight vortices give 3.4 % less of.
    let thin = -0.5 * 0.75f64.sqrt() * 1.5;
    assert!((seen[0] / thin - 1.0).abs() < 0.035, "{seen:?} {thin}");
    assert!((seen[1] / seen[0] - 1.25).abs() < 1e-12);
}

#[test]
fn surfaces_that_miss_the_freestream_have_none() {
    let w = Wing {
        more: "NOALBE\n",
        ..LONG
    };
    let (_, mesh) = w.build("4412");
    assert_eq!(camber_moment(&mesh, 0, 1.0), 0.0);
    assert_eq!(control_moment(&mesh, 0, 1.0, &[5.0]), 0.0);
    let mut mesh = LONG.build("4412").1;
    let whole = camber_moment(&mesh, 0, 1.0);
    assert!(whole < -0.1);
    let first = mesh.strips[0].first_vortex;
    mesh.vortices[first].enforce_flow_tangency = false;
    assert_eq!(camber_moment(&mesh, 0, 1.0), 0.0);
}

#[test]
fn the_polar_takes_the_cambers_place_and_leaves_the_flaps() {
    let w = Wing {
        half: 4.0,
        tan: 0.3,
        rise: 0.0,
        chords: [1.4, 0.8],
        incidence: 2.0,
        more: "",
        strips: 20,
    };
    let (avl, mesh) = w.build("2412");
    let c0 = -0.06;
    let (sref, cref) = (8.0, 1.0);
    // The image half has its parent's.
    let n = mesh.strips.len() / 2;
    for j in 0..n {
        assert_eq!(
            camber_moment(&mesh, j, 0.8).to_bits(),
            camber_moment(&mesh, j + n, 0.8).to_bits()
        );
    }
    let mut flaps = Vec::new();
    for (flap, rate) in [(0.0, 0.0), (15.0, 0.0), (0.0, 0.03)] {
        let mut p = at(0.05, 0.3);
        p.delcon = vec![flap];
        p.wrot.y = rate;
        let (plain, polar) = (
            solve(&avl, &mesh, &p, None),
            solve(&avl, &mesh, &p, Some((c0, 0.0))),
        );
        let v = [p.alpha.cos(), 0.0, p.alpha.sin()];
        let mut want = 0.0;
        for (j, s) in mesh.strips.iter().enumerate() {
            // The flow at the strip's quarter chord, with the pitch rate's.
            let x = s.le.x + 0.25 * s.chord - XREF[0];
            let u = [v[0] - s.le.z * rate, v[2] + x * rate];
            let v2 = u[0] * u[0] + u[1] * u[1];
            let camber = camber_moment(&mesh, j, (1.0f64 - 0.09).sqrt());
            let step = c0 * s.spanwise.y * v2 - camber * u[0] * u[0];
            want += step * s.chord * s.width * s.chord / (sref * cref);
            let got = polar.strips[j].cm_c4.y - plain.strips[j].cm_c4.y;
            assert!((got - step).abs() < 1e-13, "strip {j}: {got} {step}");
        }
        let got = polar.totals.loads.cm.y - plain.totals.loads.cm.y;
        assert!((got - want).abs() < 1e-12, "{flap} {rate}: {got} {want}");
        assert_eq!(
            plain.totals.loads.cl.to_bits(),
            polar.totals.loads.cl.to_bits()
        );
        flaps.push(polar.strips[2].cm_c4.y);
    }
    // Fifteen degrees of flap pitch the section down by far more.
    assert!(flaps[1] < flaps[0] - 0.1, "{flaps:?}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]
    #[test]
    fn derivatives_equal_central_differences(
        alpha in -0.15..0.15f64,
        beta in -0.15..0.15f64,
        rates in prop::array::uniform3(-0.05..0.05f64),
        slope in -0.1..0.1f64,
    ) {
        let w = Wing {
            half: 4.0,
            tan: 0.4,
            rise: 0.8,
            chords: [1.4, 0.8],
            incidence: 1.0,
            more: "",
            strips: 20,
        };
        let (avl, mesh) = w.build("4412");
        let mut p = at(alpha, 0.3);
        p.beta = beta;
        p.wrot = Vec3::new(rates[0], rates[1], rates[2]);
        p.delcon = vec![4.0];
        let polar = Some((-0.05, slope));
        let s = solve(&avl, &mesh, &p, polar);
        let h = 1e-4;
        let step = |set: &dyn Fn(&mut OperatingPoint, f64)| {
            let cm = |d: f64| {
                let mut q = p.clone();
                set(&mut q, d);
                solve(&avl, &mesh, &q, polar).totals.loads.cm
            };
            let (a, b) = (cm(h), cm(-h));
            [a.x - b.x, a.y - b.y, a.z - b.z].map(|x| x / (2.0 * h))
        };
        let near = |got: Vec3, want: [f64; 3], what: &str| {
            for (a, b) in [got.x, got.y, got.z].iter().zip(want) {
                prop_assert!((a - b).abs() < 1e-6 * (1.0 + b.abs()), "{what}: {a} {b}");
            }
            Ok(())
        };
        let u = &s.totals.derivs.u;
        near(u[3].cm, step(&|q, d| q.wrot.x += d), "p")?;
        near(u[4].cm, step(&|q, d| q.wrot.y += d), "q")?;
        near(u[5].cm, step(&|q, d| q.wrot.z += d), "r")?;
        near(s.totals.derivs.d[0].cm, step(&|q, d| q.delcon[0] += d), "flap")?;
    }
}
