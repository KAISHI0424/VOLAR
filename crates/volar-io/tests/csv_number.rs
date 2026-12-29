//! T3562: numbers of VOLAR's CSV files: the shortest text that reads back to
//! the same bits, with an exponent only below 1e-5 in size.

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
        (1e16, "10000000000000000"),
        (5e-324, "5e-324"),
        (f64::NAN, "NaN"),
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
        prop_assert_eq!(text.contains('e'), x != 0.0 && x.abs() < 1e-5);
        prop_assert_eq!(csv_shortened(x.to_string()), text);
    }
}
