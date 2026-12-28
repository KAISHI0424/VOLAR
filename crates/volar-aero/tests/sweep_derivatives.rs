//! T999: derivative columns in the sweep table. On plane, each solved
//! state's CLa, CYb, Clp, Cmq, Cnr and Cma equal the `ST` MRF listing's
//! of the same state to 1e-12 relative (the MRF prints full precision);
//! a table with them round-trips bit for bit (a failed state keeps none);
//! mixing rows with and without them is refused with the exact error;
//! tables without them still read.

mod common;

use common::load_case;
use proptest::prelude::*;
use volar_aero::listings::{Listing, SolvedState};
use volar_aero::sweep::{
    DERIVATIVES, SweepRow, TableError, header_with, read_table_csv, row, row_with_derivatives,
    table_csv,
};
use volar_aero::{AxisOptions, OperatingPoint, Prepared, references};
use volar_geom::Vec3;

#[test]
fn derivatives_equal_the_st_listing_and_round_trip() {
    let (case, mesh) = load_case("plane");
    let h = &case.avl.header;
    let refs = references(h);
    let axes = AxisOptions::default();
    let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
    let mut points: Vec<OperatingPoint> = (0..6)
        .map(|k| OperatingPoint {
            alpha: (f64::from(k) * 2.0 - 2.0).to_radians(),
            beta: (f64::from(k) - 2.0).to_radians(),
            wrot: Vec3::new(0.01 * f64::from(k), -0.005, 0.0),
            delcon: vec![f64::from(k) - 1.0; mesh.n_controls],
            mach: h.mach,
            xyz_ref: h.xyz_ref,
            cdref: h.cdp_used(),
        })
        .collect();
    points[3].delcon.push(1.0);
    let sols: Vec<_> = points
        .iter()
        .map(|p| prep.solve(&case.avl, &mesh, p, &[]))
        .collect();
    let mut rows: Vec<SweepRow> = points
        .iter()
        .zip(&sols)
        .map(|(p, s)| row_with_derivatives(p, s, refs, axes))
        .collect();
    for (k, (p, s)) in points.iter().zip(&sols).enumerate() {
        let Ok(solution) = s else {
            assert_eq!(k, 3);
            assert!(rows[k].derivatives.is_none());
            continue;
        };
        let st = SolvedState {
            case: &case,
            mesh: &mesh,
            point: p,
            solution,
            run_case: 0,
            axes,
        }
        .mrf(Listing::St)
        .unwrap();
        let st = volar_testdata::parse_mrf(&st).unwrap();
        let d = rows[k].derivatives.unwrap();
        for (name, got) in DERIVATIVES.iter().zip(d) {
            let want = st
                .scalar(name)
                .unwrap_or_else(|| panic!("ST has no {name}"));
            assert!(
                (got - want).abs() <= 1e-12 * want.abs().max(1e-12),
                "state {k} {name}: {got:e} vs {want:e}"
            );
        }
        assert!(d[0] > 1.0, "CLa of a wing");
    }
    rows[3].delcon.pop();
    let text = table_csv(&rows).unwrap();
    assert_eq!(
        text.lines().next().unwrap(),
        header_with(mesh.n_controls, true)
    );
    assert!(
        text.lines()
            .next()
            .unwrap()
            .ends_with(",e,CLa,CYb,Clp,Cmq,Cnr,Cma,error")
    );
    assert_eq!(read_table_csv(&text).unwrap(), rows);
    // Mixed rows are refused.
    let mut mixed = rows.clone();
    mixed[4].derivatives = None;
    assert_eq!(table_csv(&mixed), Err(TableError::Derivatives { row: 4 }));
    let mut failed_with = rows.clone();
    failed_with[3].derivatives = Some([0.0; 6]);
    assert_eq!(
        table_csv(&failed_with),
        Err(TableError::Derivatives { row: 3 })
    );
    assert_eq!(
        TableError::Derivatives { row: 4 }.to_string(),
        "state 4 has derivatives where the others have none, or none where they have"
    );
    // Without derivatives the table is T998's.
    let plain: Vec<SweepRow> = points.iter().zip(&sols).map(|(p, s)| row(p, s)).collect();
    let mut plain = plain;
    plain[3].delcon.pop();
    let text = table_csv(&plain).unwrap();
    assert!(!text.contains("CLa"));
    assert_eq!(read_table_csv(&text).unwrap(), plain);
}

proptest! {
    #[test]
    fn rows_with_derivatives_round_trip(
        rows in proptest::collection::vec(
            (
                proptest::collection::vec(-1e3..1e3f64, 7),
                proptest::collection::vec(-1e3..1e3f64, 16),
                any::<bool>(),
            ),
            1..10,
        ),
    ) {
        let rows: Vec<SweepRow> = rows
            .into_iter()
            .map(|(i, o, failed)| SweepRow {
                alpha: i[0],
                beta: i[1],
                wrot: [i[2], i[3], i[4]],
                delcon: i[5..].to_vec(),
                designs: Vec::new(),
                mach: None,
                result: if failed { Err("failed".into()) } else { Ok(o[..10].try_into().unwrap()) },
                derivatives: (!failed).then(|| o[10..].try_into().unwrap()),
                printed_moments: None,
                past_mcr: None,
            })
            .collect();
        let all_failed = rows.iter().all(|r| r.result.is_err());
        let back = read_table_csv(&table_csv(&rows).unwrap()).unwrap();
        prop_assert_eq!(&back, &rows);
        prop_assert_eq!(table_csv(&rows).unwrap().contains("CLa"), !all_failed);
    }
}

proptest! {
    /// T2596: a table with the printed moments, with or without the
    /// derivatives, a Mach number and controls, reads back; without the
    /// moments it is the old table.
    #[test]
    fn rows_with_printed_moments_round_trip(
        rows in proptest::collection::vec(
            (
                proptest::collection::vec(-1e3..1e3f64, 8),
                proptest::collection::vec(-1e3..1e3f64, 20),
                any::<bool>(),
            ),
            1..10,
        ),
        nc in 0..3usize,
        derivatives in any::<bool>(),
        mach in any::<bool>(),
    ) {
        use volar_aero::sweep::header_printed;
        let rows: Vec<SweepRow> = rows
            .into_iter()
            .map(|(i, o, failed)| SweepRow {
                alpha: i[0],
                beta: i[1],
                wrot: [i[2], i[3], i[4]],
                delcon: i[6..6 + nc].to_vec(),
                designs: Vec::new(),
                mach: mach.then(|| i[5]),
                result: if failed { Err("failed".into()) } else { Ok(o[..10].try_into().unwrap()) },
                derivatives: (derivatives && !failed).then(|| o[10..16].try_into().unwrap()),
                printed_moments: (!failed).then(|| o[16..].try_into().unwrap()),
                past_mcr: None,
            })
            .collect();
        let solved = rows.iter().any(|r| r.result.is_ok());
        let text = table_csv(&rows).unwrap();
        prop_assert_eq!(
            text.lines().next().unwrap(),
            header_printed(nc, derivatives && solved, mach, solved)
        );
        prop_assert_eq!(&read_table_csv(&text).unwrap(), &rows);
        let plain: Vec<SweepRow> = rows
            .iter()
            .cloned()
            .map(|r| SweepRow { printed_moments: None, ..r })
            .collect();
        let dropped: String = text
            .lines()
            .map(|l| {
                let mut f: Vec<&str> = l.split(',').collect();
                let n = f.len();
                if solved {
                    f.drain(n - 5..n - 1);
                }
                f.join(",") + "\n"
            })
            .collect();
        prop_assert_eq!(table_csv(&plain).unwrap(), dropped);
    }
}

/// T2678: the count of strips past their critical Mach number is the last
/// column before `error`, beside any of the others, and reads back; some
/// solved states with it and others without are refused, as is a failed
/// state with it.
#[test]
fn past_mcr_is_the_last_column() {
    use volar_aero::sweep::{PAST_MCR, TableError, header_critical, header_printed};
    let r = |ok: bool, count: Option<usize>, full: bool| SweepRow {
        alpha: 0.1,
        beta: 0.0,
        wrot: [0.0; 3],
        delcon: vec![1.0, -2.0],
        designs: Vec::new(),
        mach: full.then_some(0.8),
        result: if ok { Ok([1.5; 10]) } else { Err("x".into()) },
        derivatives: (ok && full).then_some([3.0; 6]),
        printed_moments: (ok && full).then_some([2.0; 4]),
        past_mcr: count,
    };
    for full in [false, true] {
        let rows = [
            r(true, Some(0), full),
            r(false, None, full),
            r(true, Some(137), full),
        ];
        let text = table_csv(&rows).unwrap();
        let mut lines = text.lines();
        let head = lines.next().unwrap();
        assert_eq!(head, header_critical(2, full, full, full, true));
        let without = header_printed(2, full, full, full);
        assert_eq!(
            head,
            without.replace(",error", &format!(",{PAST_MCR},error"))
        );
        let ends: Vec<Vec<&str>> = lines.map(|l| l.rsplit(',').take(2).collect()).collect();
        assert_eq!(ends, [["", "0"], ["x", ""], ["", "137"]]);
        assert_eq!(read_table_csv(&text).unwrap(), rows);
        // A count is a whole number of strips.
        for bad in ["1.5", "-1", "many", ""] {
            let text = text.replace(",137,", &format!(",{bad},"));
            assert_eq!(
                read_table_csv(&text),
                Err(TableError::Line { line: 4 }),
                "{bad}"
            );
        }
        // Nor is there one beside an error.
        let text = text.replace(",,x", ",3,x");
        assert_eq!(read_table_csv(&text), Err(TableError::Line { line: 3 }));
    }
    for (rows, row) in [
        ([r(true, Some(1), false), r(true, None, false)], 1),
        ([r(true, None, false), r(true, Some(1), false)], 1),
        ([r(true, Some(1), false), r(false, Some(1), false)], 1),
    ] {
        assert_eq!(table_csv(&rows), Err(TableError::PastMcr { row }));
    }
    assert_eq!(
        TableError::PastMcr { row: 1 }.to_string(),
        "state 1 has a past_mcr where the others have none, or none where they have"
    );
}

/// T2596: some solved states with the moments and others without are
/// refused, as is a failed state with them; a header with only some of the
/// four columns is no table header.
#[test]
fn mixed_printed_moments_are_refused() {
    use volar_aero::sweep::{PRINTED_MOMENTS, TableError};
    let r = |ok: bool, moments: bool| SweepRow {
        alpha: 0.0,
        beta: 0.0,
        wrot: [0.0; 3],
        delcon: Vec::new(),
        designs: Vec::new(),
        mach: None,
        result: if ok { Ok([1.0; 10]) } else { Err("x".into()) },
        derivatives: None,
        printed_moments: moments.then_some([2.0; 4]),
        past_mcr: None,
    };
    for (rows, row) in [
        ([r(true, true), r(true, false)], 1),
        ([r(true, false), r(true, true)], 1),
        ([r(true, true), r(false, true)], 1),
        ([r(false, true), r(true, true)], 0),
    ] {
        assert_eq!(table_csv(&rows), Err(TableError::PrintedMoments { row }));
    }
    assert_eq!(
        TableError::PrintedMoments { row: 1 }.to_string(),
        "state 1 has printed moments where the others have none, or none where they have"
    );
    let text = table_csv(&[r(true, true), r(false, false)]).unwrap();
    assert!(read_table_csv(&text).is_ok());
    for name in PRINTED_MOMENTS {
        let bad = text.replacen(&format!(",{name},"), ",", 1);
        assert_ne!(bad, text);
        assert_eq!(read_table_csv(&bad), Err(TableError::Header), "{name}");
    }
}
