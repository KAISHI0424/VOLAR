//! T998: the sweep table. A 48-state b737 batch (one state failing)
//! round-trips bit for bit; the header is exact; each row's values are
//! the solution's; the failed state has empty outputs and the error text;
//! malformed tables give the exact error; a property test round-trips
//! random rows.

mod common;

use common::load_case;
use proptest::prelude::*;
use volar_aero::sweep::{OUTPUTS, SweepRow, TableError, header, read_table_csv, row, table_csv};
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::Vec3;

/// A row's inputs and outputs (or error) as bits.
type RowBits = (Vec<u64>, Result<Vec<u64>, String>);

fn bits(rows: &[SweepRow]) -> Vec<RowBits> {
    rows.iter()
        .map(|r| {
            let mut inputs = vec![r.alpha, r.beta, r.wrot[0], r.wrot[1], r.wrot[2]];
            // T1367: the Mach number, when the rows carry one.
            inputs.extend(&r.mach);
            inputs.extend(&r.delcon);
            (
                inputs.iter().map(|x| x.to_bits()).collect(),
                r.result
                    .as_ref()
                    .map(|v| v.iter().map(|x| x.to_bits()).collect())
                    .map_err(Clone::clone),
            )
        })
        .collect()
}

#[test]
fn b737_batch_round_trips() {
    let (case, mesh) = load_case("b737");
    let h = &case.avl.header;
    let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
    let mut points = Vec::new();
    for i in 0..4u32 {
        for j in 0..3u32 {
            for k in 0..4u32 {
                points.push(OperatingPoint {
                    alpha: (f64::from(i) * 3.0 - 3.0).to_radians(),
                    beta: (f64::from(j) * 4.0 - 4.0).to_radians(),
                    wrot: Vec3::new(0.01 * f64::from(k), 0.0, -0.002),
                    delcon: (0..mesh.n_controls)
                        .map(|n| f64::from(k) + n as f64)
                        .collect(),
                    mach: h.mach,
                    xyz_ref: h.xyz_ref,
                    cdref: h.cdp_used(),
                });
            }
        }
    }
    points[5].delcon.push(2.0);
    let sols = prep.solve_batch(&case.avl, &mesh, &points, &[]);
    let rows: Vec<SweepRow> = points.iter().zip(&sols).map(|(p, s)| row(p, s)).collect();
    // The failed state's row keeps the controls of the others for the table.
    let mut rows = rows;
    rows[5].delcon.pop();
    let text = table_csv(&rows).unwrap();
    let first = text.lines().next().unwrap();
    assert_eq!(first, header(mesh.n_controls));
    assert!(first.starts_with("alpha,beta,wx,wy,wz,d1,"));
    assert!(first.ends_with(",CL,CD,CY,Cl,Cm,Cn,CLff,CDff,CYff,e,error"));
    assert_eq!(text.lines().count(), 49);
    let back = read_table_csv(&text).unwrap();
    assert_eq!(bits(&back), bits(&rows));
    // Values are the solution's.
    let s = sols[0].as_ref().unwrap();
    let v = back[0].result.as_ref().unwrap();
    assert_eq!(v[0].to_bits(), s.totals.loads.cl.to_bits());
    assert_eq!(v[4].to_bits(), s.totals.loads.cm.y.to_bits());
    assert_eq!(v[9].to_bits(), s.far_field.value.spanef.to_bits());
    // The failed state.
    let err = back[5].result.as_ref().unwrap_err();
    assert!(!err.is_empty() && !err.contains(','), "{err}");
    let line = text.lines().nth(6).unwrap();
    assert!(
        line.contains(&format!("{},{err}", ",".repeat(OUTPUTS.len() - 1))),
        "{line}"
    );
}

#[test]
fn malformed_tables() {
    let h = header(1);
    assert_eq!(
        h,
        "alpha,beta,wx,wy,wz,d1,CL,CD,CY,Cl,Cm,Cn,CLff,CDff,CYff,e,error"
    );
    assert_eq!(read_table_csv(""), Err(TableError::Header));
    assert_eq!(read_table_csv("alpha,beta\n"), Err(TableError::Header));
    assert_eq!(
        read_table_csv(&h.replace("d1", "x1")),
        Err(TableError::Header)
    );
    let good = "0.1,0.0,0.0,0.0,0.0,2.0,1,2,3,4,5,6,7,8,9,10,";
    assert_eq!(read_table_csv(&format!("{h}\n{good}\n")).unwrap().len(), 1);
    for (body, line) in [
        ("0.1,0.0,0.0,0.0,0.0,2.0,1,2,3,4,5,6,7,8,9,10\n", 2),
        (&format!("{good}\n0.1,x,0,0,0,2,1,2,3,4,5,6,7,8,9,10,\n"), 3),
        ("0.1,0.0,0.0,0.0,0.0,2.0,1,,3,4,5,6,7,8,9,10,\n", 2),
        ("0.1,0.0,0.0,0.0,0.0,2.0,1,,,,,,,,,,boom\n", 2),
    ] {
        assert_eq!(
            read_table_csv(&format!("{h}\n{body}")),
            Err(TableError::Line { line }),
            "{body}"
        );
    }
    let r = |n: usize| SweepRow {
        alpha: 0.0,
        beta: 0.0,
        wrot: [0.0; 3],
        delcon: vec![0.0; n],
        designs: Vec::new(),
        mach: None,
        result: Err("x".into()),
        derivatives: None,
        printed_moments: None,
        past_mcr: None,
    };
    assert_eq!(
        table_csv(&[r(1), r(2)]),
        Err(TableError::Controls { row: 1 })
    );
    // T3379: the same design variables in every row.
    let g = |k: usize| SweepRow {
        designs: vec![(k, 1.0)],
        ..r(1)
    };
    let mixed = table_csv(&[g(2), g(2), g(1)]);
    assert_eq!(mixed, Err(TableError::Designs { row: 2 }));
    assert_eq!(
        mixed.unwrap_err().to_string(),
        "state 2 has other design variables than state 0"
    );
    assert_eq!(
        table_csv(&[g(2), r(1)]),
        Err(TableError::Designs { row: 1 })
    );
    let text = table_csv(&[g(2)]).unwrap();
    assert!(text.starts_with("alpha,beta,wx,wy,wz,d1,g2,CL,"), "{text}");
    for bad in ["g0", "g02", "g-2", "h2"] {
        let text = text.replacen(",g2,", &format!(",{bad},"), 1);
        assert_eq!(read_table_csv(&text), Err(TableError::Header), "{bad}");
    }
    for (old, new) in [("d1,g2", "g2,g2"), ("d1,g2", "g2,d1")] {
        let text = text.replacen(old, new, 1);
        assert_eq!(read_table_csv(&text), Err(TableError::Header), "{new}");
    }
    assert_eq!(table_csv(&[]).unwrap(), format!("{}\n", header(0)));
    assert_eq!(
        TableError::Controls { row: 1 }.to_string(),
        "state 1 has another number of controls than state 0"
    );
    assert_eq!(
        TableError::Line { line: 3 }.to_string(),
        "line 3 does not fit the header"
    );
    assert_eq!(
        TableError::Header.to_string(),
        "the first line is not a sweep table header"
    );
}

fn number() -> impl Strategy<Value = f64> {
    prop_oneof![
        any::<f64>().prop_filter("finite", |x| x.is_finite()),
        Just(-0.0),
        Just(5e-324),
    ]
}

proptest! {
    #[test]
    fn random_rows_round_trip(
        nc in 0usize..4,
        ng in 0usize..3,
        with_mach in any::<bool>(),
        rows in proptest::collection::vec(
            (
                proptest::collection::vec(number(), 10),
                proptest::collection::vec(number(), 10),
                proptest::option::of("[a-z ;:.()]{1,20}"),
            ),
            0..12,
        ),
    ) {
        let rows: Vec<SweepRow> = rows
            .into_iter()
            .map(|(i, o, e)| SweepRow {
                alpha: i[0],
                beta: i[1],
                wrot: [i[2], i[3], i[4]],
                delcon: i[5..5 + nc].to_vec(),
                // T3379: in the order given, whatever the numbers are.
                designs: [7, 1][..ng].iter().copied().zip(o[3..].iter().copied()).collect(),
                mach: with_mach.then(|| i[9]),
                result: match e {
                    Some(e) => Err(e),
                    None => Ok(o.try_into().unwrap()),
                },
                derivatives: None,
                printed_moments: None,
                past_mcr: None,
            })
            .collect();
        let text = table_csv(&rows).unwrap();
        // T1367: the `mach` column is there exactly when the rows carry it.
        prop_assert_eq!(
            text.starts_with("alpha,beta,wx,wy,wz,mach,"),
            with_mach && !rows.is_empty()
        );
        let back = read_table_csv(&text).unwrap();
        prop_assert_eq!(bits(&back), bits(&rows));
        let designs = |rows: &[SweepRow]| -> Vec<(usize, u64)> {
            rows.iter().flat_map(|r| &r.designs).map(|&(k, v)| (k, v.to_bits())).collect()
        };
        prop_assert_eq!(designs(&back), designs(&rows));
        prop_assert_eq!(text.lines().next().unwrap().contains(",g7"), ng > 0 && !rows.is_empty());
        prop_assert!(back.iter().all(|r| r.mach.is_some() == with_mach));
    }
}
