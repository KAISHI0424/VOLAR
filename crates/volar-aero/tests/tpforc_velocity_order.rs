//! T3436: a setup keeps what the wakes' geometry decides of TPFORC's crossflow
//! velocities, and `trace_velocities` sums it over the wakes at four trace
//! centres at a time, one sensitivity after another. AVL takes one centre at a
//! time, with the geometry and every sensitivity inside. Every number is the
//! same, bit for bit, on every system: AVL's loop is kept here and compared
//!
//! - on every solver sample's own trace and circulation, for each mix of
//!   image planes, with cores from none to several strips wide;
//! - for random traces and circulations, with equal, huge and tiny
//!   coordinates, zero circulations and a wake through a centre (NaN).

use std::f64::consts::PI;

use proptest::prelude::*;
use volar_aero::{
    Circulation, CoreSize, ImagePlanes, StripCirculation, TraceStrip, TraceVelocity,
    strip_circulations, trace_velocities, trefftz_trace,
};
use volar_geom::Vec3;
use volar_geom::input::load_avl_bytes;
use volar_geom::mesh::Mesh;
use volar_testdata::{SOLVER_CASES, reference_solver, runs_dir};

fn load(case: &str) -> Mesh {
    let dir = runs_dir();
    let bytes = std::fs::read(dir.join(format!("{case}.avl"))).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = load_avl_bytes(&bytes, &dir).unwrap_or_else(|e| panic!("{case}: {e}"));
    Mesh::from_avl(&file, &dir, latin1).unwrap_or_else(|e| panic!("{case}: {e}"))
}

/// TPFORC's own order: every wake at one centre, then the next centre.
fn trace_velocities_reference(
    mesh: &Mesh,
    trace: &[TraceStrip],
    gams: &[StripCirculation],
    planes: ImagePlanes,
    core: CoreSize,
) -> Vec<TraceVelocity> {
    let ns = mesh.strips.len();
    assert_eq!(trace.len(), ns, "one trace per strip");
    assert_eq!(gams.len(), ns, "one circulation per strip");
    let hpi = 1.0 / (2.0 * PI);
    let yoff = 2.0 * planes.ysym;
    let zoff = 2.0 * planes.zsym;
    let (iy, iz) = (f64::from(planes.iysym), f64::from(planes.izsym));
    let comp = |j: usize| mesh.surfaces[mesh.strips[j].surface].component;
    (0..ns)
        .map(|jc| {
            let (yc, zc) = (trace[jc].rtc.y, trace[jc].rtc.z);
            let nd = gams[jc].gams_d.len();
            let ng = gams[jc].gams_g.len();
            let mut v = Sum(TraceVelocity {
                vy: 0.0,
                vz: 0.0,
                dwwake: 0.0,
                vy_u: [0.0; 6],
                vz_u: [0.0; 6],
                vy_d: vec![0.0; nd],
                vz_d: vec![0.0; nd],
                vy_g: vec![0.0; ng],
                vz_g: vec![0.0; ng],
            });
            for (jv, (t, g)) in trace.iter().zip(gams).enumerate() {
                let (r1, r2) = (t.rt1, t.rt2);
                let dsyz = ((r2.y - r1.y) * (r2.y - r1.y) + (r2.z - r1.z) * (r2.z - r1.z)).sqrt();
                let rcore = if comp(jc) == comp(jv) {
                    0.0
                } else {
                    (core.chord_fraction * mesh.strips[jv].chord).max(core.width_fraction * dsyz)
                };
                let rc2 = rcore * rcore;
                let rc4 = rc2 * rc2;
                // The real wake, with the core.
                let (dy1, dy2, dz1, dz2) = (yc - r1.y, yc - r2.y, zc - r1.z, zc - r2.z);
                let s1 = dy1 * dy1 + dz1 * dz1;
                let s2 = dy2 * dy2 + dz2 * dz2;
                let rsq1 = (s1 * s1 + rc4).sqrt();
                let rsq2 = (s2 * s2 + rc4).sqrt();
                let ay = dz1 / rsq1 - dz2 / rsq2;
                let az = -dy1 / rsq1 + dy2 / rsq2;
                v.add(g, hpi, ay, az, None, None);
                // An image pair: plain 2D vortices, no core.
                let image = |y1: f64, y2: f64, z1: f64, z2: f64| {
                    let (dy1, dy2, dz1, dz2) = (yc - y1, yc - y2, zc - z1, zc - z2);
                    let rsq1 = dy1 * dy1 + dz1 * dz1;
                    let rsq2 = dy2 * dy2 + dz2 * dz2;
                    (dz1 / rsq1 - dz2 / rsq2, -dy1 / rsq1 + dy2 / rsq2)
                };
                if planes.izsym != 0 {
                    let (ay, az) = image(r1.y, r2.y, zoff - r1.z, zoff - r2.z);
                    v.sub(g, hpi, ay, az, iz);
                }
                if planes.iysym != 0 {
                    let (ay, az) = image(yoff - r1.y, yoff - r2.y, r1.z, r2.z);
                    v.sub(g, hpi, ay, az, iy);
                    if planes.izsym != 0 {
                        let (ay, az) = image(yoff - r1.y, yoff - r2.y, zoff - r1.z, zoff - r2.z);
                        v.add(g, hpi, ay, az, Some(iy), Some(iz));
                    }
                }
            }
            let mut v = v.0;
            v.dwwake = -(trace[jc].ny * v.vy + trace[jc].nz * v.vz);
            v
        })
        .collect()
}

struct Sum(TraceVelocity);

impl Sum {
    /// `V = V + HPI*G*A` (no image), or, for the image in both planes,
    /// `V = V + HPI*G*A*IYSYM*IZSYM` with the sensitivities SUBTRACTED, as
    /// AVL writes them.
    fn add(
        &mut self,
        g: &StripCirculation,
        hpi: f64,
        ay: f64,
        az: f64,
        iy: Option<f64>,
        iz: Option<f64>,
    ) {
        match (iy, iz) {
            (Some(iy), Some(iz)) => {
                self.0.vy += hpi * g.gams * ay * iy * iz;
                self.0.vz += hpi * g.gams * az * iy * iz;
                let pairs = [
                    (&mut self.0.vy_u[..], &mut self.0.vz_u[..], &g.gams_u[..]),
                    (&mut self.0.vy_d[..], &mut self.0.vz_d[..], &g.gams_d[..]),
                    (&mut self.0.vy_g[..], &mut self.0.vz_g[..], &g.gams_g[..]),
                ];
                for (vy, vz, gs) in pairs {
                    for ((y, z), &s) in vy.iter_mut().zip(vz.iter_mut()).zip(gs) {
                        *y -= hpi * s * ay * iy * iz;
                        *z -= hpi * s * az * iy * iz;
                    }
                }
            }
            _ => {
                self.0.vy += hpi * g.gams * ay;
                self.0.vz += hpi * g.gams * az;
                let pairs = [
                    (&mut self.0.vy_u[..], &mut self.0.vz_u[..], &g.gams_u[..]),
                    (&mut self.0.vy_d[..], &mut self.0.vz_d[..], &g.gams_d[..]),
                    (&mut self.0.vy_g[..], &mut self.0.vz_g[..], &g.gams_g[..]),
                ];
                for (vy, vz, gs) in pairs {
                    for ((y, z), &s) in vy.iter_mut().zip(vz.iter_mut()).zip(gs) {
                        *y += hpi * s * ay;
                        *z += hpi * s * az;
                    }
                }
            }
        }
    }

    /// `V = V - HPI*G*A*ISYM`, sensitivities alike.
    fn sub(&mut self, g: &StripCirculation, hpi: f64, ay: f64, az: f64, sym: f64) {
        self.0.vy -= hpi * g.gams * ay * sym;
        self.0.vz -= hpi * g.gams * az * sym;
        let pairs = [
            (&mut self.0.vy_u[..], &mut self.0.vz_u[..], &g.gams_u[..]),
            (&mut self.0.vy_d[..], &mut self.0.vz_d[..], &g.gams_d[..]),
            (&mut self.0.vy_g[..], &mut self.0.vz_g[..], &g.gams_g[..]),
        ];
        for (vy, vz, gs) in pairs {
            for ((y, z), &s) in vy.iter_mut().zip(vz.iter_mut()).zip(gs) {
                *y -= hpi * s * ay * sym;
                *z -= hpi * s * az * sym;
            }
        }
    }
}

fn values(v: &TraceVelocity) -> Vec<f64> {
    let mut all = vec![v.vy, v.vz, v.dwwake];
    all.extend(v.vy_u.iter().chain(&v.vz_u));
    all.extend(v.vy_d.iter().chain(&v.vz_d));
    all.extend(v.vy_g.iter().chain(&v.vz_g));
    all
}

/// Equal bits (any two NaN count as equal: their sign is the processor's).
fn assert_same(got: &[TraceVelocity], want: &[TraceVelocity], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (j, (a, b)) in got.iter().zip(want).enumerate() {
        let (a, b) = (values(a), values(b));
        assert_eq!(a.len(), b.len(), "{what}: strip {}", j + 1);
        for (k, (x, y)) in a.iter().zip(&b).enumerate() {
            assert!(
                x.to_bits() == y.to_bits() || x.is_nan() && y.is_nan(),
                "{what}: strip {} value {k}: {x:e}, not {y:e}",
                j + 1
            );
        }
    }
}

/// Every mix of a symmetry plane and a ground, of either sign.
fn all_planes(ysym: f64, zsym: f64) -> impl Iterator<Item = ImagePlanes> {
    (-1..=1).flat_map(move |iysym| {
        (-1..=1).map(move |izsym| ImagePlanes {
            iysym,
            ysym,
            izsym,
            zsym,
        })
    })
}

#[test]
fn the_samples_velocities_are_those_of_avls_order() {
    let mut multiple_components = 0;
    let mut controls = 0;
    for case in SOLVER_CASES {
        let d = reference_solver(case).unwrap();
        let mesh = load(case);
        let gams = strip_circulations(
            &mesh,
            &Circulation {
                gam: d.gam_state.iter().map(|g| g.0).collect(),
                gam_u: std::array::from_fn(|u| d.gam_state.iter().map(|g| g.1[u]).collect()),
                gam_d: d.gam_d_state.clone(),
                gam_g: d.gam_g_state.clone(),
            },
        );
        let trace = trefftz_trace(&mesh, 0.0);
        let first = mesh.surfaces[0].component;
        multiple_components += usize::from(mesh.surfaces.iter().any(|s| s.component != first));
        controls += gams[0].gams_d.len();
        for planes in all_planes(-0.37, -1.9) {
            for (chord_fraction, width_fraction) in [(0.0, 0.0), (0.0, 2.0), (0.5, 0.1)] {
                let core = CoreSize {
                    chord_fraction,
                    width_fraction,
                };
                assert_same(
                    &trace_velocities(&mesh, &trace, &gams, planes, core),
                    &trace_velocities_reference(&mesh, &trace, &gams, planes, core),
                    &format!("{case}, {planes:?}, {core:?}"),
                );
            }
        }
    }
    // The samples do exercise the cores and the control rows.
    assert!(multiple_components >= 3, "{multiple_components}");
    assert!(controls >= 3, "{controls}");
}

#[test]
fn no_strips_give_no_velocities() {
    let mut mesh = load("plane");
    mesh.strips.clear();
    let core = CoreSize {
        chord_fraction: 0.0,
        width_fraction: 2.0,
    };
    for planes in all_planes(0.0, 0.0) {
        assert_eq!(trace_velocities(&mesh, &[], &[], planes, core), []);
    }
}

fn coordinate() -> impl Strategy<Value = f64> {
    prop_oneof![
        6 => -10.0..10.0f64,
        3 => prop::sample::select(vec![0.0, -0.0, 1.0, -1.0, 0.5]),
        1 => prop::sample::select(vec![1e80, -1e80, 1e-90, -1e-170]),
    ]
}

fn strength() -> impl Strategy<Value = f64> {
    prop_oneof![4 => -3.0..3.0f64, 1 => Just(0.0), 1 => Just(-0.0)]
}

type Strip = ([f64; 6], f64, [f64; 6], [f64; 2], [f64; 3]);

fn strip() -> impl Strategy<Value = Strip> {
    (
        prop::array::uniform6(coordinate()),
        strength(),
        prop::array::uniform6(strength()),
        prop::array::uniform2(strength()),
        prop::array::uniform3(strength()),
    )
}

proptest! {
    #[test]
    fn any_velocities_are_those_of_avls_order(
        strips in prop::collection::vec(strip(), 1..12),
        ysym in coordinate(),
        zsym in coordinate(),
        chord_fraction in prop::sample::select(vec![0.0, 0.3]),
        width_fraction in 0.0..3.0f64,
    ) {
        // Strips of plane's own surfaces in turn, so that some share a
        // component and some do not.
        let mut mesh = load("plane");
        let every = mesh.strips.len() / strips.len();
        mesh.strips = mesh.strips.iter().step_by(every).take(strips.len()).cloned().collect();
        let point = |y, z| Vec3::new(0.0, y, z);
        let trace: Vec<TraceStrip> = strips
            .iter()
            .map(|(p, ..)| {
                TraceStrip::from_points(point(p[0], p[1]), point(p[2], p[3]), point(p[4], p[5]))
            })
            .collect();
        let gams: Vec<StripCirculation> = strips
            .iter()
            .map(|(_, gams, u, d, g)| StripCirculation {
                gams: *gams,
                gams_u: *u,
                gams_d: d.to_vec(),
                gams_g: g.to_vec(),
            })
            .collect();
        let core = CoreSize { chord_fraction, width_fraction };
        for planes in all_planes(ysym, zsym) {
            assert_same(
                &trace_velocities(&mesh, &trace, &gams, planes, core),
                &trace_velocities_reference(&mesh, &trace, &gams, planes, core),
                &format!("{planes:?}, {core:?}"),
            );
        }
    }
}
