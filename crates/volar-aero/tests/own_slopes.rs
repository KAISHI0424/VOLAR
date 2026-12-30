//! T3151: `Prepared::far_field_with_own_slopes`.
//!
//! - With one symmetry plane or none it is [`Solution::far_field`], bit for
//!   bit, on a wing with controls, a wing with design variables and an
//!   airplane with bodies.
//! - With both planes on, the values stay bit for bit and the slopes are
//!   those of the values: by the rotation rates, in which `CDFF` is a
//!   quadratic, to 1e-9 of the central difference; AVL's are not. (By the
//!   controls and design variables: volar-cli's derivs_trefftz_slopes.rs.)

use volar_aero::exec::{OperatingPoint, Prepared, Solution};
use volar_aero::tpforc::{FarField, FarFieldValues};
use volar_geom::mesh::Mesh;
use volar_testdata::runs_dir;

struct Setup {
    file: volar_io::avl::AvlFile,
    mesh: Mesh,
    prep: Prepared,
    at: [f64; 3],
}

impl Setup {
    /// The sample `name` with these flags and its plane `zsym` below.
    fn new(name: &str, (iysym, izsym, zsym): (i32, i32, f64)) -> Self {
        let bytes = std::fs::read(runs_dir().join(name)).unwrap();
        let mut file = volar_geom::input::load_avl_bytes(&bytes, &runs_dir()).unwrap();
        file.header.iysym = iysym;
        file.header.izsym = izsym;
        file.header.zsym = zsym;
        let mesh = Mesh::from_avl(&file, &runs_dir(), false).unwrap();
        let at = file.header.xyz_ref;
        let prep = Prepared::new(&file, &mesh, 0.0, at, at).unwrap();
        Self {
            file,
            mesh,
            prep,
            at,
        }
    }

    fn both(&self, wrot: [f64; 3]) -> (Solution, FarField) {
        let point = OperatingPoint {
            alpha: 0.07,
            wrot: volar_geom::Vec3::new(wrot[0], wrot[1], wrot[2]),
            xyz_ref: self.at,
            delcon: (0..self.mesh.n_controls).map(|k| k as f64 - 1.5).collect(),
            ..at_rest()
        };
        let designs: Vec<f64> = (0..self.mesh.n_designs).map(|k| 0.5 - k as f64).collect();
        let (file, mesh) = (&self.file, &self.mesh);
        let solved = self.prep.solve(file, mesh, &point, &designs).unwrap();
        let own = (self.prep).far_field_with_own_slopes(file, mesh, &point, &designs);
        (solved, own.unwrap())
    }
}

fn at_rest() -> OperatingPoint {
    OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: volar_geom::Vec3::new(0.0, 0.0, 0.0),
        delcon: Vec::new(),
        mach: 0.0,
        xyz_ref: [0.0; 3],
        cdref: 0.0,
    }
}

fn bits(f: &FarFieldValues) -> [u64; 4] {
    [f.cl, f.cy, f.cd, f.spanef].map(f64::to_bits)
}

fn all_bits(f: &FarField) -> Vec<[u64; 4]> {
    let slopes = f.u.iter().chain(&f.d).chain(&f.g);
    std::iter::once(&f.value).chain(slopes).map(bits).collect()
}

const RATES: [f64; 3] = [0.01, 0.02, -0.015];

#[test]
fn with_one_plane_or_none_they_are_the_listed_ones() {
    for (name, zsym) in [
        ("greff.avl", -0.05),
        ("testdes.avl", -0.5),
        ("bd.avl", -30.0),
    ] {
        for (iysym, izsym) in [(0, 0), (1, 0), (0, 1), (0, -1)] {
            let setup = Setup::new(name, (iysym, izsym, zsym));
            for rates in [[0.0; 3], RATES] {
                let (solved, own) = setup.both(rates);
                assert!(own.value.cd != 0.0);
                assert_eq!(
                    all_bits(&solved.far_field),
                    all_bits(&own),
                    "{name} {iysym} {izsym}"
                );
            }
        }
    }
}

#[test]
fn with_both_planes_they_are_the_values_slopes() {
    let mut most = 0.0_f64;
    for (name, zsym) in [("greff.avl", -0.05), ("testdes.avl", -0.5)] {
        for izsym in [1, -1] {
            let setup = Setup::new(name, (1, izsym, zsym));
            let (solved, own) = setup.both(RATES);
            assert_eq!(bits(&solved.far_field.value), bits(&own.value));
            for k in 0..3 {
                let at = |step: f64| {
                    let mut rates = RATES;
                    rates[k] += step;
                    setup.both(rates).1.value.cd
                };
                let want = (at(0.01) - at(-0.01)) / 0.02;
                let own = own.u[3 + k].cd;
                let off = (own - want).abs() / want.abs();
                most = most.max(off);
                assert!(off < 1e-9, "{name} {izsym} rate {k}: {own} {want}");
                let avl = solved.far_field.u[3 + k].cd;
                assert!((avl - want).abs() > 1e-3 * want.abs(), "{name} {izsym} {k}");
            }
        }
    }
    eprintln!("largest difference {most:e}");
}

#[test]
fn a_state_that_does_not_fit_is_refused() {
    let setup = Setup::new("greff.avl", (1, 1, -0.05));
    let point = OperatingPoint {
        xyz_ref: setup.at,
        ..at_rest()
    };
    let (file, mesh) = (&setup.file, &setup.mesh);
    let own = setup
        .prep
        .far_field_with_own_slopes(file, mesh, &point, &[]);
    let solve = setup.prep.solve(file, mesh, &point, &[]);
    assert_eq!(own.unwrap_err().to_string(), solve.unwrap_err().to_string());
}
