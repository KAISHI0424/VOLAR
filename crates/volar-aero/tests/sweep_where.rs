//! T3811: `rows_where` keeps the rows of a sweep's table that fit every
//! condition, each with its number in the file.

use proptest::prelude::*;
use volar_aero::sweep::{read_sweep_file_csv, sweep_summary, table_summary};
use volar_aero::sweep_where::{Compare, Condition, rows_where};

const CSV: &str = "Mach,alpha,CL,CD,error\n\
                   0.3,0,0.1,0.02,\n\
                   0.30000000000000004,2,0.3,0.021,\n\
                   0.6,0,0.12,0.025,\n\
                   0.6,2,,,no trim\n\
                   0.6,4,NaN,0.04,\n";

fn numbers(conditions: &[&str]) -> Result<Vec<usize>, String> {
    let conditions: Vec<Condition> = conditions.iter().map(|c| c.parse().unwrap()).collect();
    let table = read_sweep_file_csv(CSV).unwrap();
    let kept = rows_where(&table, &conditions)?;
    assert_eq!(kept.parameters, table.parameters);
    assert_eq!(kept.outputs, table.outputs);
    for r in &kept.rows {
        let own = format!("{:?}", table.rows[r.number - 1]);
        assert_eq!(format!("{r:?}"), own); // As text: NaN is not itself.
    }
    Ok(kept.rows.iter().map(|r| r.number).collect())
}

#[test]
fn the_rows_that_fit_all_conditions() {
    for (conditions, want) in [
        (&[][..], &[1, 2, 3, 4, 5][..]),
        (&["Mach=0.3"], &[1, 2]), // To six digits.
        (&["Mach > 0.3"], &[2, 3, 4, 5]),
        (&["Mach>=0.6"], &[3, 4, 5]),
        (&["Mach <= 0.3"], &[1]),
        (&["Mach < 0.6", "alpha=2"], &[2]),
        (&["CL > -1e9"], &[1, 2, 3]), // Neither the failed row nor NaN.
        (&["CD<1"], &[1, 2, 3, 5]),
        (&["row > 1", " row <= 4 "], &[2, 3, 4]),
        (&["row = 4"], &[4]),
    ] {
        assert_eq!(numbers(conditions), Ok(want.to_vec()), "{conditions:?}");
    }
}

/// T3867: infinite, very large and very small numbers, and a half of the sixth
/// digit; the sweep editor's filter keeps the same rows of the same file
/// (`editors/vscode/src/unit-test/sweep-results.test.ts`).
#[test]
fn the_rows_that_the_sweep_editor_keeps_too() {
    let read = |name: &str| {
        let dir = volar_testdata::workspace_root().join("tests/data/sweep-where");
        std::fs::read_to_string(dir.join(name)).unwrap()
    };
    let table = read_sweep_file_csv(&read("cells.csv")).unwrap();
    let want = read("rows.txt");
    assert_eq!(want.lines().count(), 15);
    for line in want.lines() {
        let (condition, rows) = line.split_once(": ").unwrap();
        let kept = rows_where(&table, &[condition.parse().unwrap()]);
        let got = kept.map_or("none".to_string(), |t| {
            let rows: Vec<String> = t.rows.iter().map(|r| r.number.to_string()).collect();
            rows.join(" ")
        });
        assert_eq!(got, rows, "{condition}");
    }
}

/// T3867: "=" at the halves of the sixth digit, which go away from zero as in
/// the sweep editor, and at their neighbours.
#[test]
fn a_half_of_the_sixth_digit_goes_away_from_zero() {
    for (v, digits, fits) in [
        (100_000.5, "100001", true),
        (100_000.5, "100000", false),
        (-100_000.5, "-100001", true),
        (100_001.5, "100002", true),
        (f64::from_bits(100_000.5_f64.to_bits() - 1), "100000", true),
        (f64::from_bits(100_000.5_f64.to_bits() + 1), "100001", true),
        (999_999.5, "1e6", true),
        (0.500_000_5, "0.500001", false), // The nearest double is below the half.
        (1_000_005.0, "1.00001e6", true),
        (0.0, "1e-300", false),
        (f64::MAX, "1.79769e308", true),
        (5e-324, "4.94066e-324", true),
    ] {
        let c: Condition = format!("x = {digits}").parse().unwrap();
        assert_eq!(c.fits(v), fits, "{v} = {digits}");
    }
}

#[test]
fn what_can_not_be_kept_says_why() {
    let columns = "(Mach, alpha, CL, CD, row)";
    for (conditions, want) in [
        (
            &["mach = 0.3"][..],
            format!("`mach` is not a column {columns}; did you mean `Mach`?"),
        ),
        (&["x>1"], format!("`x` is not a column {columns}")),
        (
            &["alpha<1", "Mach = 0.45"],
            "no row has `Mach = 0.45` (it goes from 0.3 to 0.6)".to_string(),
        ),
        (
            &["CL >= 0.31"],
            "no row has `CL >= 0.31` (it goes from 0.1 to 0.3)".to_string(),
        ),
        (
            &["Mach<0.4", "alpha > 2"],
            "no row has all of `Mach < 0.4`, `alpha > 2`".to_string(),
        ),
    ] {
        assert_eq!(numbers(conditions), Err(want), "{conditions:?}");
    }
    // A column of one value, and one without any.
    let of = |csv: &str, c: &str| {
        let table = read_sweep_file_csv(csv).unwrap();
        rows_where(&table, &[c.parse().unwrap()]).unwrap_err()
    };
    let one = "alpha,CL,error\n1,,no trim\n1,,no trim\n";
    assert_eq!(of(one, "alpha=2"), "no row has `alpha = 2` (it stays 1)");
    assert_eq!(of(one, "CL<9"), "no row has `CL < 9` (no row has a value)");
    let none = "alpha,CL,error\n";
    assert_eq!(
        of(none, "row=1"),
        "no row has `row = 1` (no row has a value)"
    );
}

#[test]
fn a_condition_is_a_column_a_sign_and_a_number() {
    let read = |text: &str| text.parse::<Condition>();
    for (text, column, compare, value) in [
        ("CL<0.5", "CL", Compare::Below, 0.5),
        (" CL  <= -1e-3 ", "CL", Compare::AtMost, -1e-3),
        ("margin(Cm_q) = +2", "margin(Cm_q)", Compare::Equal, 2.0),
        (
            "d(CL)/d(WING.angle)>=.5",
            "d(CL)/d(WING.angle)",
            Compare::AtLeast,
            0.5,
        ),
        ("row>3.", "row", Compare::Above, 3.0),
    ] {
        let c = read(text).unwrap();
        assert_eq!(
            (c.column.as_str(), c.compare, c.value),
            (column, compare, value)
        );
        assert_eq!(read(&c.to_string()), Ok(c), "{text}");
    }
    let shape = "expected a column, one of < <= = >= > and a number, such as \"Mach = 0.3\"";
    for text in ["", "CL", "CL 0.5", "=0.5", " > 1", "0.5"] {
        assert_eq!(read(text), Err(shape.to_string()), "{text}");
    }
    for (text, value) in [
        ("CL=", ""),
        ("CL==1", "=1"),
        ("CL=>1", ">1"),
        ("CL<nan", "nan"),
        ("CL<inf", "inf"),
        ("CL=a", "a"),
        ("CL>1>2", "1>2"),
        ("0<CL<1", "CL<1"),
    ] {
        let want = format!("`{value}` is not a finite number");
        assert_eq!(read(text), Err(want), "{text}");
    }
}

#[test]
fn the_summary_of_all_rows_is_the_files() {
    let table = read_sweep_file_csv(CSV).unwrap();
    let whole = sweep_summary(CSV).unwrap();
    assert_eq!(table_summary(&table), whole);
    assert_eq!((whole.solved, whole.failed_rows.as_slice()), (4, &[4][..]));
    let kept = rows_where(&table, &["Mach=0.6".parse().unwrap()]).unwrap();
    let part = table_summary(&kept);
    assert_eq!((part.solved, part.failed_rows.as_slice()), (2, &[4][..]));
    assert_eq!(part.columns[0].least, Some((0.12, 3)));
    assert_eq!(
        (part.columns[0].missing, part.columns[1].greatest),
        (1, Some((0.04, 5)))
    );
}

proptest! {
    /// A sign and its opposite part the rows that have a number between them.
    #[test]
    fn opposite_signs_part_the_values(v in -1e6..1e6_f64, bound in -1e6..1e6_f64) {
        let fits = |c: Compare, v| Condition { column: "x".into(), compare: c, value: bound }.fits(v);
        prop_assert_ne!(fits(Compare::Below, v), fits(Compare::AtLeast, v));
        prop_assert_ne!(fits(Compare::Above, v), fits(Compare::AtMost, v));
        prop_assert!(fits(Compare::Equal, bound));
        // Six digits: 1e-7 of the number away is it, 1e-4 away is another.
        prop_assert!(!fits(Compare::Equal, bound * 1.0001) || bound == 0.0);
        for c in [Compare::Below, Compare::AtMost, Compare::Equal, Compare::AtLeast, Compare::Above] {
            prop_assert!(!fits(c, f64::NAN));
        }
    }
}
