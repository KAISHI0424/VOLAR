//! T1244: `sweep::bind_points` sets each run-case, control and design name
//! of a sweep file on the base values (and nothing else), refuses unknown
//! names with their lines, and sub's points equal hand-built operating
//! points bit for bit; `CaseValues::point` is `operating_point`'s.

mod common;

use common::load_case;
use volar_aero::exec::{AxisOptions, CaseValues, OperatingPoint, operating_point};
use volar_aero::sweep::{BindError, RUN_CASE_NAMES, bind_points};
use volar_geom::Vec3;
use volar_io::sweep::parse_sweep;

fn base(n_controls: usize) -> CaseValues {
    CaseValues {
        alpha: 1.25,
        beta: -0.5,
        pb2v: 0.01,
        qc2v: -0.02,
        rb2v: 0.03,
        controls: (0..n_controls).map(|i| 0.5 + i as f64).collect(),
        mach: 0.1,
        xyz_ref: [0.3, 0.0, 0.1],
        cdo: 0.02,
    }
}

fn one(path: &str, value: f64) -> volar_io::sweep::SweepFile {
    parse_sweep(&format!(
        "[sweep]\nmodel='m'\n[[parameter]]\npath='{path}'\nvalues=[{value}]\n"
    ))
    .unwrap()
}

#[test]
fn each_name_sets_its_field() {
    let (case, _) = load_case("testdes");
    let controls = case.avl.control_names();
    let designs = case.avl.design_names();
    assert_eq!(designs.len(), 5);
    let b = base(controls.len());
    let bd = vec![0.25; designs.len()];
    let x = 123.5;
    for name in RUN_CASE_NAMES.iter().chain(&controls).chain(&designs) {
        let got = bind_points(&one(name, x), &b, &bd, &controls, &designs).unwrap();
        assert_eq!(got.len(), 1);
        let (v, d) = &got[0];
        let mut want = b.clone();
        let mut wd = bd.clone();
        match *name {
            "alpha" => want.alpha = x,
            "beta" => want.beta = x,
            "pb2V" => want.pb2v = x,
            "qc2V" => want.qc2v = x,
            "rb2V" => want.rb2v = x,
            "Mach" => want.mach = x,
            "CDo" => want.cdo = x,
            "X_cg" => want.xyz_ref[0] = x,
            "Y_cg" => want.xyz_ref[1] = x,
            "Z_cg" => want.xyz_ref[2] = x,
            n => match controls.iter().position(|c| *c == n) {
                Some(k) => want.controls[k] = x,
                None => wd[designs.iter().position(|c| *c == n).unwrap()] = x,
            },
        }
        assert_eq!(v, &want, "{name}");
        assert_eq!(d, &wd, "{name}");
    }
}

#[test]
fn unknown_names_are_refused() {
    let (case, _) = load_case("b737");
    let controls = case.avl.control_names();
    let f = parse_sweep(
        "[sweep]\nmodel='m'\n[[parameter]]\npath='alpha'\nvalues=[1]\n\
         [[parameter]]\npath='Alpha'\nvalues=[2]\n",
    )
    .unwrap();
    let e = bind_points(&f, &base(controls.len()), &[], &controls, &[]).unwrap_err();
    assert_eq!(
        e,
        BindError {
            line: 6,
            message: "`Alpha` is not a run-case variable, control or design variable; did you mean `alpha`?".into()
        }
    );
    assert_eq!(
        e.to_string(),
        "line 6: `Alpha` is not a run-case variable, control or design variable; did you mean `alpha`?"
    );
}

#[test]
fn sub_points_are_hand_built() {
    // b737's run cases are trimmed; sub's first is set directly and has
    // an elevator.
    let (case, _) = load_case("sub");
    let controls = case.avl.control_names();
    let header = &case.avl.header;
    let axes = AxisOptions::default();
    let start = operating_point(&case.run, header, controls.len(), 0, axes).unwrap();
    let dtr = std::f64::consts::PI / 180.0;
    // The base values that give run case 1's point.
    let b = CaseValues {
        alpha: start.alpha / dtr,
        beta: start.beta / dtr,
        pb2v: 0.0,
        qc2v: 0.0,
        rb2v: 0.0,
        controls: start.delcon.clone(),
        mach: start.mach,
        xyz_ref: start.xyz_ref,
        cdo: start.cdref,
    };
    assert_eq!(start.wrot, Vec3::new(0.0, 0.0, 0.0));
    assert_eq!(b.point(header, axes), start);
    let elevator = controls[controls.len() - 1];
    let f = parse_sweep(&format!(
        "[sweep]\nmodel='sub.avl'\n[[parameter]]\npath='alpha'\nstart=-2\nstop=6\nstep=2\n\
         [[parameter]]\npath='{elevator}'\nvalues=[-5, 0, 5]\n\
         [[parameter]]\npath='Mach'\nvalues=[0.3, 0.6]\n"
    ))
    .unwrap();
    let got = bind_points(&f, &b, &[], &controls, &[]).unwrap();
    assert_eq!(got.len(), 5 * 3 * 2);
    let mut k = 0;
    for a in [-2.0, 0.0, 2.0, 4.0, 6.0] {
        for e in [-5.0, 0.0, 5.0] {
            for m in [0.3, 0.6] {
                let mut want: OperatingPoint = start.clone();
                want.alpha = a * dtr;
                *want.delcon.last_mut().unwrap() = e;
                want.mach = m;
                let (v, d) = &got[k];
                assert!(d.is_empty());
                assert_eq!(v.point(header, axes), want, "point {k}");
                k += 1;
            }
        }
    }
}
