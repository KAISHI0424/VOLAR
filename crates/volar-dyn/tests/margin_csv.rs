//! T1240: `margin_csv` for b737 over scales -1 to 2.4, read back by
//! `read_margin_csv` bit for bit equal to the `stability_margin_until_drop`
//! calls; refusals with line numbers.

mod common;

use common::inputs_of;
use volar_dyn::eigen::{Derivative, stability_margin_until_drop};
use volar_dyn::listing::{MARGIN_CSV_HEADER, margin_csv, read_margin_csv};
use volar_testdata::sys_dump;

#[test]
fn csv_reads_back_exactly() {
    let inp = inputs_of(&sys_dump("b737").unwrap()[0].state);
    // Up to 2.4, where a mode is missing (T3152: on to 3 it is back).
    let scales: Vec<f64> = (0..35).map(|i| -1.0 + 0.1 * f64::from(i)).collect();
    let text = margin_csv(&inp, &scales).unwrap();
    assert_eq!(text.lines().next(), Some(MARGIN_CSV_HEADER));
    let rows = read_margin_csv(&text).unwrap();
    assert_eq!(rows.len(), 36);
    let (mut margins, mut stops) = (0, 0);
    for (d, r) in Derivative::all().iter().zip(&rows) {
        assert_eq!(r.derivative, d.name());
        let value = if d.moment {
            inp.cmtot_u[d.component][d.axis]
        } else {
            inp.cftot_u[d.component][d.axis]
        };
        assert_eq!(r.value.to_bits(), value.to_bits());
        let (m, stop) = stability_margin_until_drop(&inp, *d, &scales).unwrap();
        assert_eq!(r.margin, m, "{}", d.name());
        if let (Some(a), Some(b)) = (r.margin, m) {
            assert_eq!(a.scale.to_bits(), b.scale.to_bits());
            assert_eq!(a.frequency.to_bits(), b.frequency.to_bits());
        }
        assert_eq!(r.stop, stop);
        margins += usize::from(m.is_some());
        stops += usize::from(stop.is_some());
    }
    assert!(margins > 0 && stops > 0, "{margins} {stops}");
    assert_eq!(read_margin_csv(&text.replace('\n', "\r\n")).unwrap(), rows);
}

#[test]
fn refusals_name_the_line() {
    let h = MARGIN_CSV_HEADER;
    let r = |t: &str| read_margin_csv(t).unwrap_err().to_string();
    assert_eq!(r("x\n"), format!("line 1: expected the header {h}"));
    assert!(read_margin_csv(&format!("{h}\n")).unwrap().is_empty());
    let good = "Cm_w,-1.8,0.1,-0.2,0.03,stable,short period,";
    let none = "CX_v,0,,,,,,2.4";
    assert_eq!(
        read_margin_csv(&format!("{h}\n{good}\n{none}\n"))
            .unwrap()
            .len(),
        2
    );
    for (row, why) in [
        (
            "Cm_w,-1.8,0.1,-0.2,0.03,stable,",
            "expected 8 fields, found 7",
        ),
        (",-1.8,0.1,-0.2,0.03,stable,,", "empty name"),
        ("Cm_w,x,0.1,-0.2,0.03,stable,,", "not a number: \"x\""),
        (
            "Cm_w,-1.8,0.1,-0.2,0.03,maybe,,",
            "not unstable or stable: \"maybe\"",
        ),
        ("Cm_w,-1.8,,-0.2,0.03,stable,,", "not a number: \"\""),
        ("Cm_w,-1.8,0.1,-0.2,0.03,,,", "not unstable or stable: \"\""),
        ("Cm_w,-1.8,,,,,roll,", "not a number: \"\""),
        (
            "Cm_w,-1.8,0.1,-0.2,0.03,stable,Roll,",
            "not a mode's name: \"Roll\"",
        ),
        ("Cm_w,-1.8,,,,,,y", "not a number: \"y\""),
    ] {
        assert_eq!(
            r(&format!("{h}\n{good}\n{row}\n")),
            format!("line 3: {why}"),
            "{row}"
        );
    }
}
