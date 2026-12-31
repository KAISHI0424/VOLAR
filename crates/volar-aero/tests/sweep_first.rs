//! T2689: `first_rows` finds the first row where an output reaches a value,
//! in all or for each value of a parameter, and names the groups of rows
//! that never do.

use proptest::prelude::*;
use volar_aero::sweep::{
    Between, BetweenRows, FirstRows, SweepFileRow, SweepFileTable, Unreached, between_rows,
    first_rows, read_sweep_file_csv,
};

/// Lift by tip sweep: a falling count, a failed row, a NaN, a lift
/// that never solves and one with only a NaN.
const CSV: &str = "target(CL),xle,past_mcr,CD,error\n\
                   0.7,0,4,0.1,\n\
                   0.7,1,NaN,0.3,\n\
                   0.7,2,0,0.5,\n\
                   0.7,3,0,0.7,\n\
                   0.8,0,8,0.1,\n\
                   0.8,1,,,no trim\n\
                   0.8,2,3,0.45,\n\
                   0.9,0,,,singular\n\
                   1.1,0,NaN,0.2,\n";

fn table() -> SweepFileTable {
    read_sweep_file_csv(CSV).unwrap()
}

fn never(at: Option<f64>, range: Option<(f64, f64)>) -> Unreached {
    Unreached { at, range }
}

#[test]
fn one_row_of_the_table() {
    let t = table();
    for (column, value, row) in [
        ("past_mcr", 0.0, 2),
        ("past_mcr", -0.0, 2),
        // The first row itself.
        ("past_mcr", 4.0, 0),
        // Crossed downwards, upwards, and on the first row's far side.
        ("past_mcr", 1.0, 2),
        ("past_mcr", 6.0, 4),
        ("CD", 0.5, 2),
        ("CD", 0.31, 2),
        ("CD", 0.6, 3),
    ] {
        let want = FirstRows {
            per: None,
            rows: vec![row],
            unreached: vec![],
        };
        assert_eq!(
            first_rows(&t, column, value, None),
            Ok(want),
            "{column} {value}"
        );
    }
    let want = FirstRows {
        per: None,
        rows: vec![],
        unreached: vec![never(None, Some((0.1, 0.7)))],
    };
    assert_eq!(first_rows(&t, "CD", 0.71, None), Ok(want));
}

#[test]
fn one_row_for_each_parameter_value() {
    let t = table();
    for per in ["CL", "target(CL)"] {
        let want = FirstRows {
            per: Some("target(CL)".to_string()),
            rows: vec![2],
            unreached: vec![
                never(Some(0.8), Some((3.0, 8.0))),
                never(Some(0.9), None),
                never(Some(1.1), None),
            ],
        };
        assert_eq!(first_rows(&t, "past_mcr", 0.0, Some(per)), Ok(want));
    }
    // Each group has its own first row: 0.4 is crossed at 0.7 and at 0.8.
    let got = first_rows(&t, "CD", 0.4, Some("CL")).unwrap();
    assert_eq!(got.rows, [2, 6]);
}

#[test]
fn refused_names_and_an_empty_table() {
    let t = table();
    assert_eq!(
        first_rows(&t, "xle", 0.0, None),
        Err("`xle` is not an output column (past_mcr, CD)".to_string())
    );
    assert_eq!(
        first_rows(&t, "CD", 0.0, Some("past_mcr")),
        Err("`past_mcr` is not a parameter column (target(CL), xle)".to_string())
    );
    let none = read_sweep_file_csv("a,CD,error\n").unwrap();
    let got = first_rows(&none, "CD", 0.0, None).unwrap();
    assert_eq!((got.rows, got.unreached), (vec![], vec![never(None, None)]));
    let got = first_rows(&none, "CD", 0.0, Some("a")).unwrap();
    assert_eq!((got.rows, got.unreached), (vec![], vec![]));
}

/// T2692: `between_rows` for `first_rows`' own answer.
fn line(
    t: &SweepFileTable,
    column: &str,
    value: f64,
    per: Option<&str>,
) -> Result<BetweenRows, String> {
    between_rows(t, column, value, &first_rows(t, column, value, per)?)
}

/// T2692: exact by hand: over a failed row and a NaN, downwards and
/// upwards, a row with the value itself, and an infinite output.
#[test]
fn the_parameter_between_two_rows() {
    let t = table();
    let at = |at: f64, before: Option<usize>| Between { at, before };
    for (column, value, per, points) in [
        // From 4 at xle 0 to 0 at xle 2, past the NaN at xle 1.
        ("past_mcr", 1.0, Some("CL"), vec![at(1.5, Some(0))]),
        // 0.8's own rows, past its failed one.
        (
            "past_mcr",
            4.0,
            Some("CL"),
            vec![at(0.0, None), at(1.6, Some(4))],
        ),
        // The value itself: that row's parameter.
        ("past_mcr", 0.0, Some("CL"), vec![at(2.0, None)]),
        ("past_mcr", -0.0, Some("CL"), vec![at(2.0, None)]),
        ("past_mcr", 9.0, Some("CL"), vec![]),
    ] {
        let want = BetweenRows {
            parameter: "xle".to_string(),
            points,
        };
        assert_eq!(line(&t, column, value, per), Ok(want), "{column} {value}");
    }
    let t = read_sweep_file_csv("a,b,CD,error\n1,5,inf,\n2,5,1,\n3,5,-inf,\n").unwrap();
    for (value, before) in [(2.0, 0), (0.5, 0)] {
        let got = line(&t, "CD", value, None).unwrap();
        assert_eq!(got.parameter, "a");
        assert_eq!(got.points.len(), 1);
        assert!(got.points[0].at.is_nan());
        assert_eq!(
            got.points[0].before,
            Some(before + usize::from(value < 1.0))
        );
    }
}

/// T3676: the least stall margin drops at the stall, so the line through the
/// two rows before it is carried on, in either direction of the parameter;
/// other columns and a lone row before it keep the line across, T3683 a value
/// past the stall is on the line from the stall to the row past it, and the answer stays between the two rows.
#[test]
fn the_stall_between_two_rows() {
    let at = |at: f64, before: usize| Between {
        at,
        before: Some(before),
    };
    let up = "0,4,\n1,3,\n2,2,\n3,1,\n4,-7,\n5,-8,\n";
    let down = "5,-8,\n4,-7,\n3,1,\n2,3,\n1,5,\n";
    // A failed row and a NaN beside the pair are passed over.
    let gaps = "0,4,\n1,3,\n2,,no\n3,1,\n4,NaN,\n5,-7,\n";
    let flat = "0,1,\n1,2,\n2,1.5,\n3,-3,\n";
    for (rows, column, value, want) in [
        (up, "stall_margin", 0.0, at(4.0, 3)),
        (up, "stall_margin", 0.25, at(3.75, 3)),
        // The stall is at the row past it, so the whole drop is there.
        (up, "stall_margin", -3.0, at(4.0, 3)),
        (down, "stall_margin", -3.5, at(3.75, 1)),
        (up, "stall_margin", 2.5, at(1.5, 1)),
        (up, "CL", 0.0, at(3.125, 3)),
        (&up[5..], "stall_margin", 0.0, at(4.0, 2)),
        // One row before the stall: the line across.
        (&up[15..], "stall_margin", 0.0, at(3.125, 0)),
        (down, "stall_margin", 0.0, at(3.5, 1)),
        (gaps, "stall_margin", 0.0, at(4.0, 3)),
        // 1.5 falling by 0.5 a row reaches 0 past the row that is stalled.
        (flat, "stall_margin", 0.0, at(3.0, 2)),
        (flat, "stall_margin", 0.5, at(3.0, 2)),
        (flat, "stall_margin", -2.0, at(3.0, 2)),
        // It rose before the stall: no line to carry on.
        ("0,1,\n1,2,\n2,-2,\n", "stall_margin", 0.0, at(1.5, 1)),
    ] {
        let t = read_sweep_file_csv(&format!("alpha,{column},error\n{rows}")).unwrap();
        let got = line(&t, column, value, None).unwrap();
        assert_eq!(got.points, [want], "{column} {value}\n{rows}");
    }
    // Each value of the other parameter has its own rows.
    let two =
        "flap,alpha,stall_margin,error\n0,0,2,\n10,0,1.5,\n0,1,1,\n10,1,0.5,\n0,2,-5,\n10,2,-6,\n";
    let t = read_sweep_file_csv(two).unwrap();
    let got = line(&t, "stall_margin", 0.0, Some("flap")).unwrap();
    assert_eq!(got.points, [at(2.0, 2), at(1.5, 3)]);
}

#[test]
fn not_one_varying_parameter() {
    let two = "target(CL), xle vary together: a value between two rows needs one varying parameter";
    assert_eq!(
        line(&table(), "CD", 0.4, None),
        Err(format!("{two} (--per takes one)"))
    );
    let zip = read_sweep_file_csv("a,b,c,CD,error\n1,1,1,1,\n1,2,2,2,\n2,1,5,5,\n").unwrap();
    assert_eq!(
        line(&zip, "CD", 1.5, Some("a")),
        Err("b, c vary together: a value between two rows needs one varying parameter".to_string())
    );
    let none = Err("no parameter varies, so there is nothing between two rows".to_string());
    let one = read_sweep_file_csv("a,CD,error\n1,1,\n2,3,\n").unwrap();
    assert_eq!(line(&one, "CD", 1.0, Some("a")), none);
    assert_eq!(
        line(
            &read_sweep_file_csv("a,CD,error\n1,1,\n").unwrap(),
            "CD",
            1.0,
            None
        ),
        none
    );
    assert_eq!(
        between_rows(&one, "a", 1.0, &first_rows(&one, "CD", 1.0, None).unwrap()),
        Err("`a` is not an output column (CD)".to_string())
    );
}

proptest! {
    /// T3676: a margin that falls evenly to the stall and then drops gives
    /// the stall itself, however far the drop, both ways through the table.
    #[test]
    fn a_margin_gives_the_stall_itself(
        steps in prop::collection::vec(1i32..40, 3..12),
        slope in 1i32..40,
        within in 0.01f64..0.99,
        at in 0usize..20,
        drop in 0.01f64..50.0,
        back in any::<bool>(),
    ) {
        let mut xs = vec![0.0];
        for s in &steps {
            xs.push(xs[xs.len() - 1] + f64::from(*s) / 8.0);
        }
        // The stall lies between two rows with two or more before it.
        let k = 1 + at % (xs.len() - 2);
        let stall = xs[k] + within * (xs[k + 1] - xs[k]);
        let m = f64::from(slope) / 16.0;
        let margin = |x: f64| m * (stall - x) - if x > stall { drop } else { 0.0 };
        if back {
            xs.reverse();
        }
        let t = SweepFileTable {
            parameters: vec!["alpha".to_string()],
            outputs: vec!["stall_margin".to_string()],
            rows: xs
                .iter()
                .map(|&x| SweepFileRow { number: 0, values: vec![x], result: Ok(vec![margin(x)]) })
                .collect(),
        };
        let got = line(&t, "stall_margin", 0.0, None).unwrap();
        let tol = 1e-12 * xs.iter().fold(1.0, |a: f64, b| b.max(a)) * 40.0;
        prop_assert!((got.points[0].at - stall).abs() < tol);
        // T3683: half of what the row past the stall has is half way from the stall to it.
        let past = margin(xs[got.points[0].before.unwrap() + 1]).min(margin(xs[got.points[0].before.unwrap()]));
        let half = line(&t, "stall_margin", past / 2.0, None).unwrap().points[0];
        if half.before == got.points[0].before {
            let beyond = xs.iter().copied().filter(|x| *x > stall).fold(f64::INFINITY, f64::min);
            prop_assert!((half.at - 0.5 * (stall + beyond)).abs() < 40.0 * tol, "{} {beyond}", half.at);
        }
    }

    /// T2692: on a linear column the answer is the line's own parameter,
    /// whatever the grid; on any column it lies between the two rows and
    /// the straight line has the value there.
    #[test]
    fn a_linear_column_gives_the_line_itself(
        xs in prop::collection::vec(-1000i32..1000, 2..12),
        (slope, offset) in (prop_oneof![-50i32..0, 1i32..50], -100i32..100),
        within in 0.0f64..1.0,
        bent in any::<bool>(),
    ) {
        let xs: Vec<f64> = xs.into_iter().map(|x| f64::from(x) / 8.0).collect();
        prop_assume!(xs.iter().any(|x| *x != xs[0]));
        let (m, b) = (f64::from(slope) / 16.0, f64::from(offset) / 4.0);
        let y = |x: f64| if bent { (m * x + b).powi(3) } else { m * x + b };
        let t = SweepFileTable {
            parameters: vec!["p".to_string(), "x".to_string()],
            outputs: vec!["y".to_string()],
            rows: xs
                .iter()
                .map(|&x| SweepFileRow { number: 0, values: vec![7.0, x], result: Ok(vec![y(x)]) })
                .collect(),
        };
        let other = *xs.iter().find(|x| **x != xs[0]).unwrap();
        let target = xs[0] + within * (other - xs[0]);
        let value = y(target);
        let found = first_rows(&t, "y", value, None).unwrap();
        prop_assume!(!found.rows.is_empty());
        let got = between_rows(&t, "y", value, &found).unwrap();
        prop_assert_eq!(&got.parameter, "x");
        let (p, row) = (got.points[0], found.rows[0]);
        let Some(before) = p.before else {
            prop_assert_eq!(p.at.to_bits(), xs[row].to_bits());
            prop_assert_eq!(y(xs[row]), value);
            return Ok(());
        };
        prop_assert_eq!(before, row - 1);
        let (x0, x1) = (xs[before], xs[row]);
        prop_assert!(x0.min(x1) <= p.at && p.at <= x0.max(x1));
        let scale = xs.iter().fold(b.abs() / m.abs() + 1.0, |s, x| s.max(x.abs()));
        if bent {
            let on_line = y(x0) + (p.at - x0) / (x1 - x0) * (y(x1) - y(x0));
            let size = y(x0).abs().max(y(x1).abs());
            // The parameter's own rounding, times the line's slope.
            let slope = ((y(x1) - y(x0)) / (x1 - x0)).abs();
            prop_assert!((on_line - value).abs() <= 1e-14 * (size + slope * scale));
        } else {
            prop_assert!((p.at - target).abs() <= 1e-13 * scale, "{} {target}", p.at);
        }
    }

    /// Any table: every parameter value is either found or unreached; the
    /// row found reaches the value and none of its group before it does; an
    /// unreached group's range holds the value strictly outside; and
    /// negating the column and the value changes nothing.
    #[test]
    fn nothing_before_the_row_reaches_the_value(
        cells in prop::collection::vec((0i32..4, prop::option::of(-3i32..=3), any::<bool>()), 0..30),
        twice in -7i32..=7,
    ) {
        let make = |sign: f64| SweepFileTable {
            parameters: vec!["p".to_string()],
            outputs: vec!["x".to_string()],
            rows: cells
                .iter()
                .map(|&(p, x, solved)| SweepFileRow {
                    number: 0,
                    values: vec![f64::from(p)],
                    result: if solved {
                        Ok(vec![x.map_or(f64::NAN, |x| sign * f64::from(x))])
                    } else {
                        Err("failed".to_string())
                    },
                })
                .collect(),
        };
        let t = make(1.0);
        let value = f64::from(twice) / 2.0;
        let got = first_rows(&t, "x", value, Some("p")).unwrap();
        // Each group's numbers with their rows, in order.
        let mut groups: Vec<(f64, Vec<(usize, f64)>)> = Vec::new();
        for (k, r) in t.rows.iter().enumerate() {
            if !groups.iter().any(|g| g.0 == r.values[0]) {
                groups.push((r.values[0], vec![]));
            }
            let g = groups.iter_mut().find(|g| g.0 == r.values[0]).unwrap();
            if let Ok(v) = &r.result && !v[0].is_nan() {
                g.1.push((k, v[0]));
            }
        }
        let (mut rows, mut unreached) = (got.rows.iter(), got.unreached.iter());
        for (at, numbers) in &groups {
            let low = numbers.iter().all(|n| n.1 < value);
            let high = numbers.iter().all(|n| n.1 > value);
            if low || high {
                let u = unreached.next().unwrap();
                prop_assert_eq!(u.at, Some(*at));
                let least = numbers.iter().map(|n| n.1).reduce(f64::min);
                let greatest = numbers.iter().map(|n| n.1).reduce(f64::max);
                prop_assert_eq!(u.range, least.zip(greatest));
                continue;
            }
            let k = *rows.next().unwrap();
            let i = numbers.iter().position(|n| n.0 == k).unwrap();
            let before = &numbers[..i];
            let x = numbers[i].1;
            prop_assert!(before.iter().all(|n| n.1 < value) || before.iter().all(|n| n.1 > value));
            prop_assert!(x == value || before.first().is_some_and(|n| (n.1 < value) != (x < value)));
        }
        prop_assert!(rows.next().is_none() && unreached.next().is_none());
        prop_assert_eq!(first_rows(&make(-1.0), "x", -value, Some("p")).unwrap().rows, got.rows);
    }
}
