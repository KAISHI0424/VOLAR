//! T874: time histories as CSV: written and read back bit for bit, the
//! header names the twelve states in AVL's order, plane's step response
//! survives the trip, and broken files give their line and column.

use proptest::prelude::*;
use volar_dyn::response::{
    CSV_HEADER, CsvError, read_response_csv, response_csv, response_csv_degrees, step_response,
};
use volar_dyn::sysmat::{NSYS, SysInputs, je, sysmat};
use volar_testdata::{SysState, sys_dump};

fn inputs_of(st: &SysState) -> SysInputs {
    let half = |v: &[f64; 6], m: usize| [v[3 * m], v[3 * m + 1], v[3 * m + 2]];
    SysInputs {
        parval: st.parval.clone().try_into().unwrap(),
        unitl: st.refs[0],
        sref: st.refs[1],
        cref: st.refs[2],
        bref: st.refs[3],
        amass: st.amass,
        ainer: st.ainer,
        vinf: st.vinf,
        wrot: st.wrot,
        cftot: half(&st.ftot, 0),
        cmtot: half(&st.ftot, 1),
        cftot_u: st.ftot_u.map(|r| half(&r, 0)),
        cmtot_u: st.ftot_u.map(|r| half(&r, 1)),
        cftot_d: st.ftot_d.iter().map(|r| half(r, 0)).collect(),
        cmtot_d: st.ftot_d.iter().map(|r| half(r, 1)).collect(),
    }
}

#[test]
fn header_follows_avls_state_order() {
    let order = [
        (je::U, "u"),
        (je::W, "w"),
        (je::Q, "q"),
        (je::TH, "theta"),
        (je::V, "v"),
        (je::P, "p"),
        (je::R, "r"),
        (je::PH, "phi"),
        (je::X, "x"),
        (je::Y, "y"),
        (je::Z, "z"),
        (je::PS, "psi"),
    ];
    assert_eq!(CSV_HEADER[0], "t");
    for (i, name) in order {
        assert_eq!(CSV_HEADER[i + 1], name);
    }
    assert_eq!(
        response_csv(&[], &[]),
        format!("{}\n", CSV_HEADER.join(","))
    );
}

#[test]
fn plane_step_response_round_trips() {
    let ss = sysmat(&inputs_of(&sys_dump("plane").unwrap()[0].state)).unwrap();
    let nc = ss.b[0].len();
    let u: Vec<f64> = (0..nc).map(|n| 0.01 * (n as f64 + 1.0)).collect();
    let times: Vec<f64> = (0..=50).map(|k| 0.1 * f64::from(k)).collect();
    let x = step_response(&ss.a, &ss.b, &u, &times);
    let text = response_csv(&times, &x);
    assert_eq!(text.lines().count(), 52);
    let (t2, x2) = read_response_csv(&text).unwrap();
    assert_eq!(
        t2.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        times.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );
    for (a, b) in x.iter().zip(&x2) {
        assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
    }
    // CRLF line ends read the same.
    assert_eq!(
        read_response_csv(&text.replace('\n', "\r\n")).unwrap(),
        (t2, x2)
    );
}

#[test]
fn broken_files_name_the_place() {
    let good = response_csv(&[0.0, 1.0], &[[0.0; NSYS], [1.0; NSYS]]);
    let e = read_response_csv("time,u\n").unwrap_err();
    assert_eq!(e, CsvError::Header("time,u".into()));
    assert_eq!(
        e.to_string(),
        "line 1: expected the header \"t,u,w,q,theta,v,p,r,phi,x,y,z,psi\", found \"time,u\""
    );
    assert_eq!(
        read_response_csv("").unwrap_err(),
        CsvError::Header(String::new())
    );
    let short = good.replacen("1,1,1,1,1,1,1,1,1,1,1,1,1", "1,1,1", 1);
    let e = read_response_csv(&short).unwrap_err();
    assert_eq!(e, CsvError::Fields { line: 3, found: 3 });
    assert_eq!(e.to_string(), "line 3: 3 fields, expected 13");
    let bad = good.replacen("0,0,0,0", "0,0,x,0", 1);
    let e = read_response_csv(&bad).unwrap_err();
    assert_eq!(
        e,
        CsvError::Number {
            line: 2,
            column: 3,
            text: "x".into()
        }
    );
    assert_eq!(e.to_string(), "line 2, column 3: \"x\" is not a number");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Any finite or infinite numbers (every bit pattern but NaN) round-trip
    /// bit for bit.
    #[test]
    fn any_numbers_round_trip(
        bits in prop::collection::vec(any::<u64>(), 0..(5 * (NSYS + 1))),
    ) {
        let vals: Vec<f64> = bits.iter().map(|&b| f64::from_bits(b)).map(|v| if v.is_nan() { -0.0 } else { v }).collect();
        let rows = vals.len() / (NSYS + 1);
        let times: Vec<f64> = (0..rows).map(|r| vals[r * (NSYS + 1)]).collect();
        let states: Vec<[f64; NSYS]> = (0..rows).map(|r| std::array::from_fn(|i| vals[r * (NSYS + 1) + 1 + i])).collect();
        let (t2, x2) = read_response_csv(&response_csv(&times, &states)).unwrap();
        prop_assert_eq!(t2.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), times.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
        for (a, b) in states.iter().zip(&x2) {
            prop_assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
        }
    }
}

/// T3576: a state that is zero but for the round-off is written with an
/// exponent, in degrees too, and reads back to the same bits.
#[test]
fn tiny_states_have_an_exponent() {
    let mut x = [0.0; NSYS];
    x[0] = -4.468918975865069e-17;
    x[1] = 1e-5;
    x[2] = 9.5e-6;
    let text = response_csv(&[0.0], &[x]);
    let row = text.lines().nth(1).unwrap();
    assert!(
        row.starts_with("0,-4.468918975865069e-17,0.00001,9.5e-6,0,"),
        "{row}"
    );
    let deg = response_csv_degrees(&[0.0], &[x]);
    let row = deg.lines().nth(1).unwrap();
    let q = 9.5e-6_f64.to_degrees();
    assert!(
        row.starts_with(&format!("0,-4.468918975865069e-17,0.00001,{q},0,")),
        "{row}"
    );
    let (t, back) = read_response_csv(&text).unwrap();
    assert_eq!((t, back), (vec![0.0], vec![x]));
}
