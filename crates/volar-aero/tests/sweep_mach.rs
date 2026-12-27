//! T1367: sweep tables with an optional `mach` column after `wz`.
//!
//! - The header with the column is exact, and the one without it is
//!   `header_with`'s byte for byte.
//! - A b737 batch of three states with their Mach numbers writes the
//!   column (each value bit for bit) and reads back to the same table;
//!   without Mach numbers it is the old table byte for byte (sweep_table.rs
//!   pins that table's bits).
//! - Rows that mix a Mach number and none are refused with the row named;
//!   a line with one field too many for its header is refused.

mod common;

use common::load_case;
use volar_aero::sweep::{
    SweepRow, TableError, header_full, header_with, read_table_csv, row, table_csv,
};
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::Vec3;

#[test]
fn headers() {
    assert_eq!(
        header_full(2, false, true),
        "alpha,beta,wx,wy,wz,mach,d1,d2,CL,CD,CY,Cl,Cm,Cn,CLff,CDff,CYff,e,error"
    );
    for nc in 0..4 {
        for d in [false, true] {
            assert_eq!(header_full(nc, d, false), header_with(nc, d));
            let with = header_full(nc, d, true);
            assert_eq!(with.replacen(",mach", "", 1), header_with(nc, d));
        }
    }
}

fn b737_rows() -> Vec<SweepRow> {
    let (case, mesh) = load_case("b737");
    let h = &case.avl.header;
    let mut rows = Vec::new();
    for (k, mach) in [0.3, 0.5, 0.7].into_iter().enumerate() {
        let point = OperatingPoint {
            alpha: (k as f64).to_radians(),
            beta: 0.0,
            wrot: Vec3::new(0.0, 0.0, 0.0),
            delcon: vec![0.0; mesh.n_controls],
            mach,
            xyz_ref: h.xyz_ref,
            cdref: h.cdp_used(),
        };
        let prep = Prepared::new(&case.avl, &mesh, mach, h.xyz_ref, h.xyz_ref).unwrap();
        let sols = prep.solve_batch(&case.avl, &mesh, std::slice::from_ref(&point), &[]);
        let mut r = row(&point, &sols[0]);
        assert!(r.result.is_ok());
        r.mach = Some(mach);
        rows.push(r);
    }
    rows
}

#[test]
fn b737_rows_round_trip() {
    let rows = b737_rows();
    let text = table_csv(&rows).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next().unwrap(),
        header_full(rows[0].delcon.len(), false, true)
    );
    for (line, r) in lines.zip(&rows) {
        let f: Vec<&str> = line.split(',').collect();
        let m: f64 = f[5].parse().unwrap();
        assert_eq!(m.to_bits(), r.mach.unwrap().to_bits());
    }
    let back = read_table_csv(&text).unwrap();
    assert_eq!(table_csv(&back).unwrap(), text);
    for (a, b) in back.iter().zip(&rows) {
        assert_eq!(a.mach.map(f64::to_bits), b.mach.map(f64::to_bits));
        assert_eq!(a.delcon, b.delcon);
    }
    // Without the Mach numbers: the old table, no column.
    let plain: Vec<SweepRow> = rows
        .iter()
        .cloned()
        .map(|r| SweepRow { mach: None, ..r })
        .collect();
    let old = table_csv(&plain).unwrap();
    assert_eq!(
        old.lines().next().unwrap(),
        header_with(rows[0].delcon.len(), false)
    );
    let dropped: String = text
        .lines()
        .map(|l| {
            let mut f: Vec<&str> = l.split(',').collect();
            f.remove(5);
            f.join(",") + "\n"
        })
        .collect();
    assert_eq!(old, dropped);
    assert!(
        read_table_csv(&old)
            .unwrap()
            .iter()
            .all(|r| r.mach.is_none())
    );
}

#[test]
fn mixed_rows_and_long_lines_are_refused() {
    let r = |mach: Option<f64>| SweepRow {
        alpha: 0.0,
        beta: 0.0,
        wrot: [0.0; 3],
        delcon: vec![0.0],
        designs: Vec::new(),
        mach,
        result: Err("x".into()),
        derivatives: None,
        printed_moments: None,
        past_mcr: None,
    };
    assert_eq!(
        table_csv(&[r(Some(0.5)), r(Some(0.6)), r(None)]),
        Err(TableError::Mach { row: 2 })
    );
    assert_eq!(
        table_csv(&[r(None), r(Some(0.6))]),
        Err(TableError::Mach { row: 1 })
    );
    assert_eq!(
        TableError::Mach { row: 2 }.to_string(),
        "state 2 has a Mach number where state 0 has none, or none where it has"
    );
    // A row with a Mach number in a table without the column.
    let text = table_csv(&[r(None)]).unwrap();
    let (head, body) = text.split_once('\n').unwrap();
    let long = format!("{head}\n0.0,{body}");
    assert_eq!(read_table_csv(&long), Err(TableError::Line { line: 2 }));
}
