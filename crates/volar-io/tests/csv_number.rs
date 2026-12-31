//! T3562: numbers of VOLAR's CSV files: the shortest text that reads back to
//! the same bits, with an exponent only below 1e-5 in size and (T3579) from
//! 1e16 on.

use proptest::prelude::*;
use volar_io::text::{csv_number, csv_shortened};

#[test]
fn the_text_of_a_number() {
    for (x, text) in [
        (0.0, "0"),
        (-0.0, "-0"),
        (4.141652298894627e-17, "4.141652298894627e-17"),
        (-4.141652298894627e-17, "-4.141652298894627e-17"),
        (9.999999999999999e-6, "9.999999999999999e-6"),
        (1e-5, "0.00001"),
        (-1e-5, "-0.00001"),
        (0.25, "0.25"),
        (30.0, "30"),
        (9999999999999998.0, "9999999999999998"),
        (-9999999999999998.0, "-9999999999999998"),
        (1e16, "1e16"),
        (-12345678901234568.0, "-1.2345678901234568e16"),
        (1e300, "1e300"),
        (f64::MAX, "1.7976931348623157e308"),
        (5e-324, "5e-324"),
        (f64::NAN, "NaN"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        assert_eq!(csv_number(x), text);
        assert_eq!(csv_shortened(x.to_string()), text);
    }
    // What is no such number stays: names, blanks, and digits of another form.
    for cell in [
        "",
        "yes",
        "0.00000",
        "0.0000010",
        "-0.00000x",
        "0.000001 m",
        "--0.000001",
        "12345678901234567",
        "1000000000000000x",
        "00000000000000000",
        "10000000000000000.5",
    ] {
        assert_eq!(csv_shortened(cell.to_string()), cell);
    }
}

proptest! {
    #[test]
    fn a_number_reads_back_bit_for_bit(x in any::<f64>()) {
        let text = csv_number(x);
        let back: f64 = text.parse().unwrap();
        prop_assert!(back.to_bits() == x.to_bits() || x.is_nan() && back.is_nan());
        prop_assert_eq!(text.contains('e'), x != 0.0 && x.is_finite() && !(1e-5..1e16).contains(&x.abs()));
        prop_assert_eq!(csv_shortened(x.to_string()), text);
    }
}
