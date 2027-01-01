//! T3935: moments of inertia that no solid body has.
//!
//! For masses `m` at `(x, y, z)` from the center of gravity `Ixx` is the sum
//! of `m (y^2 + z^2)`, `Iyy` of `m (x^2 + z^2)` and `Izz` of `m (x^2 + y^2)`:
//! none is negative, and none is over the sum of the other two, which it
//! reaches for a flat body (`Izz = Ixx + Iyy` in the plane `z = 0`). AVL reads
//! any numbers and finds the modes of them.

use super::MassFile;
use crate::text::six_digits;

/// How far one moment of inertia may pass the sum of the other two without a
/// note, as a part of that sum: rounded or estimated values of a flat part
/// do so (AVL's own `bd.mass` has one 1.9 % over).
pub const ROUNDED_INERTIA: f64 = 0.05;

/// Why no solid body has the moments of inertia `Ixx`, `Iyy` and `Izz`, or
/// `None` when one can: `Iyy is -2, but no body has a negative moment of
/// inertia`, or `Iyy 5 is over Ixx + Izz = 3, which no body's is; ...`.
/// `None` also when one is not a finite number.
pub fn no_solid_body(inertia: [f64; 3]) -> Option<String> {
    const NAMES: [&str; 3] = ["Ixx", "Iyy", "Izz"];
    if !inertia.iter().all(|i| i.is_finite()) {
        return None;
    }
    if let Some(k) = inertia.iter().position(|&i| i < 0.0) {
        let (name, value) = (NAMES[k], six_digits(inertia[k]));
        return Some(format!(
            "{name} is {value}, but no body has a negative moment of inertia"
        ));
    }
    let (k, a, b) = [(0, 1, 2), (1, 0, 2), (2, 0, 1)]
        .into_iter()
        .find(|&(k, a, b)| inertia[k] > (1.0 + ROUNDED_INERTIA) * (inertia[a] + inertia[b]))?;
    Some(format!(
        "{} {} is over {} + {} = {}, which no body's is: are two of them exchanged, or is one \
         missing or in other units?",
        NAMES[k],
        six_digits(inertia[k]),
        NAMES[a],
        NAMES[b],
        six_digits(inertia[a] + inertia[b]),
    ))
}

impl MassFile {
    /// The rows with a mass over zero whose own moments of inertia (after the
    /// `*` and `+` lines) no solid body has: each one's line and
    /// [`no_solid_body`]'s words. A row without a mass or with a negative one
    /// corrects others, so its inertias can be anything.
    pub fn odd_inertias(&self) -> Vec<(usize, String)> {
        let of = |item: &super::MassItem| {
            let [x, y, z, ..] = item.inertia;
            let doubt = no_solid_body([x, y, z]).filter(|_| item.mass > 0.0)?;
            Some((item.line, doubt))
        };
        self.items.iter().filter_map(of).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_reaches_the_sum_and_passes_it_by_a_rounding_only() {
        for body in [
            [0.0; 3],
            [1.0, 1.0, 1.0],
            [400.0, 200.0, 600.0],
            [0.0, 2.0, 2.0],
            [1.0, 2.0, 3.0 * 1.0499],
            [1e-30, 1e-30, 2e-30],
            [f64::NAN, 1.0, 9.0],
            [f64::INFINITY, 1.0, 1.0],
        ] {
            assert_eq!(no_solid_body(body), None, "{body:?}");
        }
        let over = |k: &str, a: &str, b: &str| {
            Some(format!(
                "{k} 3.1501 is over {a} + {b} = 3, which no body's is: are two of them \
                 exchanged, or is one missing or in other units?"
            ))
        };
        assert_eq!(no_solid_body([3.1501, 1.0, 2.0]), over("Ixx", "Iyy", "Izz"));
        assert_eq!(no_solid_body([1.0, 3.1501, 2.0]), over("Iyy", "Ixx", "Izz"));
        assert_eq!(no_solid_body([1.0, 2.0, 3.1501]), over("Izz", "Ixx", "Iyy"));
        let alone = no_solid_body([0.0, 1e-9, 0.0]).unwrap();
        assert!(alone.starts_with("Iyy 0.000000001 is over Ixx + Izz = 0, "));
        assert_eq!(
            no_solid_body([1.0, -2.0, 1.0]).unwrap(),
            "Iyy is -2, but no body has a negative moment of inertia"
        );
    }
}
