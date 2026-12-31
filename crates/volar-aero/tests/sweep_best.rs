//! T2601: `best_rows` picks the row with an output's least (or greatest)
//! value, in all or for each value of a parameter; T3283: and `best_between`
//! the top of the parabola through it.

use proptest::prelude::*;
use volar_aero::sweep::{
    Alone, BestRows, SweepFileRow, SweepFileTable, best_between, best_rows, read_sweep_file_csv,
};

fn table(text: &str) -> SweepFileTable {
    read_sweep_file_csv(text).unwrap()
}

fn found(per: Option<&str>, rows: &[usize]) -> Result<BestRows, String> {
    Ok(BestRows {
        per: per.map(str::to_string),
        rows: rows.to_vec(),
    })
}

/// Two flaps by three CL: a tie, a failed row, a NaN and a flap that never
/// solves.
const CSV: &str = "flap,target(CL),CL,CD,error\n\
                   0,0.2,0.2,0.5,\n\
                   0,0.4,0.4,0.3,\n\
                   0,0.6,0.6,0.3,\n\
                   5,0.2,0.2,NaN,\n\
                   5,0.4,0.4,0.9,\n\
                   5,0.6,,,no trim\n\
                   -9,0.6,,,no trim\n\
                   3,0.2,0.2,NaN,\n";

#[test]
fn the_least_and_the_greatest() {
    let t = table(CSV);
    assert_eq!(best_rows(&t, "CD", false, None), found(None, &[1]));
    assert_eq!(best_rows(&t, "CD", true, None), found(None, &[4]));
    // The first of equal rows, also at the greatest.
    assert_eq!(best_rows(&t, "CL", true, None), found(None, &[2]));
    assert_eq!(best_rows(&t, "CL", false, None), found(None, &[0]));
}

#[test]
fn one_row_for_each_parameter_value() {
    let t = table(CSV);
    // Flap -9 has only a failed row and flap 3 only a NaN: no row.
    let flap = Some("flap");
    assert_eq!(best_rows(&t, "CD", false, flap), found(flap, &[1, 4]));
    assert_eq!(best_rows(&t, "CD", true, flap), found(flap, &[0, 4]));
    // The target's column by its name or the sweep file's path.
    let target = Some("target(CL)");
    for per in [target, Some("CL")] {
        assert_eq!(best_rows(&t, "CD", false, per), found(target, &[0, 1, 2]));
        assert_eq!(best_rows(&t, "CD", true, per), found(target, &[0, 4, 2]));
    }
    // A parameter of that very name comes first.
    let both = table("CL,target(CL),CD,error\n1,5,0.1,\n1,6,0.2,\n");
    assert_eq!(
        best_rows(&both, "CD", false, Some("CL")),
        found(Some("CL"), &[0])
    );
    // Negative zero is zero.
    let zero = table("a,CD,error\n0,2,\n-0,1,\n");
    assert_eq!(
        best_rows(&zero, "CD", false, Some("a")),
        found(Some("a"), &[1])
    );
}

#[test]
fn names_that_are_no_column() {
    let t = table(CSV);
    for (column, per, want) in [
        (
            "cd",
            None,
            "`cd` is not an output column (CL, CD); did you mean `CD`?",
        ),
        // T2931: AVL's own label; one of a column the table lacks says nothing.
        (
            "CLtot",
            None,
            "`CLtot` is not an output column (CL, CD); did you mean `CL`?",
        ),
        ("CYtot", None, "`CYtot` is not an output column (CL, CD)"),
        (
            "CD",
            Some("flpa"),
            "`flpa` is not a parameter column (flap, target(CL)); did you mean `flap`?",
        ),
        ("flap", None, "`flap` is not an output column (CL, CD)"),
        ("error", None, "`error` is not an output column (CL, CD)"),
        (
            "CD",
            Some("CD"),
            "`CD` is not a parameter column (flap, target(CL))",
        ),
        (
            "CD",
            Some("target(target(CL))"),
            "`target(target(CL))` is not a parameter column (flap, target(CL))",
        ),
    ] {
        assert_eq!(best_rows(&t, column, false, per), Err(want.to_string()));
    }
    let none = SweepFileTable {
        parameters: vec![],
        outputs: vec!["CL".to_string()],
        rows: vec![],
    };
    assert_eq!(best_rows(&none, "CL", false, None), found(None, &[]));
    assert_eq!(
        best_rows(&none, "CL", false, Some("a")),
        Err("`a` is not a parameter column (none)".to_string())
    );
}

proptest! {
    /// Any table: each parameter value with a number has exactly one row,
    /// in order of first appearance; no row of its value is better, and
    /// none before it is as good. The greatest is the least of the
    /// negated column.
    #[test]
    fn no_row_is_better(
        cells in prop::collection::vec((0i32..4, prop::option::of(-3i32..=3), any::<bool>()), 0..30),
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
        let value = |k: usize| {
            t.rows[k].result.as_ref().ok().map(|v| v[0]).filter(|v| !v.is_nan())
        };
        let got = best_rows(&t, "x", false, Some("p")).unwrap().rows;
        let mut groups: Vec<f64> = Vec::new();
        for r in &t.rows {
            if !groups.contains(&r.values[0]) {
                groups.push(r.values[0]);
            }
        }
        let with: Vec<f64> = groups
            .into_iter()
            .filter(|g| (0..t.rows.len()).any(|k| t.rows[k].values[0] == *g && value(k).is_some()))
            .collect();
        prop_assert_eq!(got.iter().map(|&k| t.rows[k].values[0]).collect::<Vec<_>>(), with);
        for &k in &got {
            let best = value(k).unwrap();
            for other in (0..t.rows.len()).filter(|&o| t.rows[o].values == t.rows[k].values) {
                if let Some(v) = value(other) {
                    prop_assert!(best < v || (best == v && k <= other));
                }
            }
        }
        prop_assert_eq!(best_rows(&make(-1.0), "x", true, Some("p")).unwrap().rows, got);
    }
}

/// A table of one parameter `x` and one output `CL`.
fn curve(points: &[(f64, f64)]) -> SweepFileTable {
    let lines = points.iter().map(|(x, y)| format!("{x},{y},\n"));
    table(&format!("x,CL,error\n{}", lines.collect::<String>()))
}

#[test]
fn why_a_row_stands_alone() {
    let top = |t: &SweepFileTable, greatest: bool| {
        let found = best_rows(t, "CL", greatest, None).unwrap();
        let b = best_between(t, "CL", &found).unwrap();
        assert_eq!((b.parameter.as_str(), b.points.len()), ("x", 1));
        let p = b.points[0];
        (p.at, p.value, p.beside)
    };
    let rising = curve(&[(1.0, 1.0), (2.0, 2.0), (3.0, 3.0)]);
    assert_eq!(top(&rising, false), (1.0, 1.0, Err(Alone::End)));
    assert_eq!(top(&rising, true), (3.0, 3.0, Err(Alone::End)));
    // The first of equal rows is the middle one here.
    let flat = curve(&[(2.0, 5.0), (3.0, 5.0), (1.0, 5.0), (0.0, 4.0)]);
    assert_eq!(top(&flat, true), (2.0, 5.0, Err(Alone::Flat)));
    // A failed row, a NaN and an infinity beside the best row; the row past it
    // does not take its place.
    for gap in ["2,,no trim", "2,NaN,", "2,inf,"] {
        let t = table(&format!("x,CL,error\n0,1,\n1,0,\n{gap}\n3,2,\n"));
        assert_eq!(top(&t, false), (1.0, 0.0, Err(Alone::NoValue)), "{gap}");
    }
    let t = curve(&[(0.0, 1.0), (1.0, f64::NEG_INFINITY), (2.0, 1.0)]);
    assert_eq!(
        top(&t, false),
        (1.0, f64::NEG_INFINITY, Err(Alone::NoValue))
    );
    // An equal row on one side: half way to it.
    let t = curve(&[(0.0, 3.0), (1.0, 1.0), (3.0, 1.0)]);
    let (at, value, beside) = top(&t, false);
    assert_eq!((at, beside), (2.0, Ok((0, 2))));
    assert!((value - (1.0 - 2.0 / 3.0)).abs() < 1e-15, "{value}");

    // None or two parameters that vary.
    let one = curve(&[(1.0, 1.0)]);
    let found = best_rows(&one, "CL", false, None).unwrap();
    let none = "no parameter varies, so there is nothing between two rows";
    assert_eq!(best_between(&one, "CL", &found), Err(none.to_string()));
    let two = table("a,b,CL,error\n0,0,1,\n1,1,0,\n2,2,1,\n");
    let found = best_rows(&two, "CL", false, None).unwrap();
    let both = "a, b vary together: a value between two rows needs one varying parameter (--per \
                takes one)";
    assert_eq!(best_between(&two, "CL", &found), Err(both.to_string()));
    // No solved row at all has no best one.
    let failed = table("x,CL,error\n0,,no\n1,,no\n");
    let found = best_rows(&failed, "CL", false, None).unwrap();
    assert_eq!(best_between(&failed, "CL", &found).unwrap().points, []);
}

proptest! {
    /// A parabola's own top comes back from any three or more of its points in
    /// any order, for both signs, at large and small scales; and of any curve
    /// the point stays within half a step of the row and beyond its value.
    #[test]
    fn the_top_of_a_parabola(
        top in -5.0f64..5.0,
        height in -3.0f64..3.0,
        bend in 0.1f64..10.0,
        down in any::<bool>(),
        steps in proptest::collection::vec(0.1f64..2.0, 6),
        scale in -150i32..150,
        turn in 0usize..7,
        noise in proptest::collection::vec(0.0f64..1.0, 7),
    ) {
        let size = 10f64.powi(scale);
        let sign = if down { -1.0 } else { 1.0 };
        let mut xs = vec![top - steps[..3].iter().sum::<f64>()];
        for s in &steps {
            xs.push(xs.last().unwrap() + s);
        }
        xs.rotate_left(turn);
        let y = |x: f64| sign * bend * (x - top).powi(2) + height;
        let points: Vec<(f64, f64)> = xs.iter().map(|&x| (x, size * y(x))).collect();
        let t = curve(&points);
        let found = best_rows(&t, "CL", down, None).unwrap();
        let p = best_between(&t, "CL", &found).unwrap().points[0];
        prop_assert!(p.beside.is_ok());
        prop_assert!((p.at - top).abs() < 1e-9, "{} {top}", p.at);
        prop_assert!((p.value - size * height).abs() < 1e-9 * size, "{} {height}", p.value);

        let any: Vec<(f64, f64)> = xs.iter().zip(&noise).map(|(&x, &y)| (x, y)).collect();
        let t = curve(&any);
        let found = best_rows(&t, "CL", down, None).unwrap();
        let p = best_between(&t, "CL", &found).unwrap().points[0];
        let (x, y) = any[found.rows[0]];
        match p.beside {
            Ok((a, b)) => {
                let mut sorted = xs.clone();
                sorted.sort_by(f64::total_cmp);
                let at = sorted.iter().position(|v| *v == x).unwrap();
                prop_assert_eq!((any[a].0, any[b].0), (sorted[at - 1], sorted[at + 1]));
                prop_assert!(p.at >= 0.5 * (any[a].0 + x) - 1e-12);
                prop_assert!(p.at <= 0.5 * (any[b].0 + x) + 1e-12);
                let beyond = if down { p.value >= y } else { p.value <= y };
                prop_assert!(beyond, "{} {y}", p.value);
            }
            Err(_) => prop_assert_eq!((p.at, p.value), (x, y)),
        }
    }
}
