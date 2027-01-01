//! T1232: `sensitivity_sweep` over the 39 reference run cases as one list
//! equals the single-state chain bit for bit; a refused state is named by
//! its index and stops the sweep, as does a system the eigensolver
//! cannot solve.

mod common;

use common::inputs_of;
use volar_dyn::eigen::{
    SensitivitySweepError, eigenmodes, left_modes, sensitivity_sweep, sparse_sensitivity_table,
};
use volar_dyn::sysmat::{Missing, SysInputs, ip, sysmat};
use volar_testdata::{SYS_CASES, sys_dump};

fn all_inputs() -> Vec<SysInputs> {
    SYS_CASES
        .iter()
        .flat_map(|name| sys_dump(name).unwrap())
        .map(|s| inputs_of(&s.state))
        .collect()
}

#[test]
fn sweep_equals_single_states() {
    let inputs = all_inputs();
    assert_eq!(inputs.len(), 39);
    let sweep = sensitivity_sweep(&inputs).unwrap();
    assert_eq!(sweep.len(), 39);
    for (inp, got) in inputs.iter().zip(&sweep) {
        let a = sysmat(inp).unwrap().a;
        let modes = eigenmodes(&a, inp.parval[ip::VEE], inp.bref, inp.unitl).unwrap();
        let left = left_modes(&a, &modes).unwrap();
        let table = sparse_sensitivity_table(inp, &modes, &left).unwrap();
        assert_eq!(got.modes, modes);
        assert_eq!(got.left, left);
        assert_eq!(got.table, table);
    }
    assert_eq!(sensitivity_sweep(&[]).unwrap(), vec![]);
}

#[test]
fn a_refused_state_stops_the_sweep() {
    let mut inputs = all_inputs();
    inputs[5].parval[ip::MASS] = 0.0;
    inputs[9].parval[ip::VEE] = 0.0;
    let e = sensitivity_sweep(&inputs).unwrap_err();
    assert_eq!(
        e,
        SensitivitySweepError::Refused {
            index: 5,
            missing: vec![Missing::Mass]
        }
    );
    assert_eq!(
        e.to_string(),
        "state 6: SYSMAT refused it: the mass must be above 0"
    );
}

#[test]
fn a_nan_derivative_gives_the_eigen_error() {
    let mut inputs = all_inputs();
    inputs.truncate(3);
    inputs[1].cmtot_u[1][1] = f64::NAN;
    let e = sensitivity_sweep(&inputs).unwrap_err();
    assert!(
        matches!(e, SensitivitySweepError::Eigen { index: 1, .. }),
        "{e:?}"
    );
    assert!(
        e.to_string()
            .starts_with("state 2: the eigenvectors did not converge"),
        "{e}"
    );
}
