//! What a run case says about a pull-up (VOLAR's own, T3893, T3943, T3944): its
//! speed, its weight and the air's density.

use super::mass::MassValues;
use super::read::RunTables;
use super::tables::Parameter;

/// The speed of a run case, and its mass, gravity and density, else the mass
/// file's as OPER's C1 menu takes them, in the mass file's units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PullUp {
    pub velocity: f64,
    pub mass: f64,
    pub gravity: f64,
    pub density: f64,
    /// The `.avl` file's length unit (`Lunit`).
    pub length_unit: f64,
}

impl PullUp {
    /// Run case `case` (from 1) of `tables` with the mass file's `mass`.
    #[must_use]
    pub fn of(tables: &RunTables, case: usize, mass: &MassValues) -> Self {
        let of = |p: Parameter| tables.parval[case - 1][p as usize];
        let or = |p: Parameter, file: f64| if of(p) > 0.0 { of(p) } else { file };
        Self {
            velocity: of(Parameter::Velocity),
            mass: or(Parameter::Mass, mass.mass),
            gravity: or(Parameter::Gravity, mass.gravity),
            density: or(Parameter::Density, mass.density),
            length_unit: mass.length_unit,
        }
    }

    /// The first of the four that is not above zero, as a pull-up needs it.
    #[must_use]
    pub fn lacks(&self) -> Option<&'static str> {
        [
            ("velocity", self.velocity),
            ("mass", self.mass),
            ("gravity", self.gravity),
            ("density", self.density),
        ]
        .into_iter()
        .find_map(|(what, value)| (value <= 0.0 || value.is_nan()).then_some(what))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_case_comes_before_the_mass_file() {
        let mut tables = RunTables::zeroed(0);
        let mass = MassValues {
            mass: 3.0,
            gravity: 9.81,
            density: 1.2,
            length_unit: 0.5,
            ..MassValues::default()
        };
        let file = PullUp::of(&tables, 1, &mass);
        assert_eq!(
            (file.mass, file.gravity, file.density, file.length_unit),
            (3.0, 9.81, 1.2, 0.5)
        );
        // The mass file has no speed.
        assert_eq!((file.velocity, file.lacks()), (0.0, Some("velocity")));
        for (p, x) in [
            (Parameter::Velocity, 20.0),
            (Parameter::Mass, 4.0),
            (Parameter::Gravity, 10.0),
            (Parameter::Density, 0.9),
        ] {
            tables.parval[0][p as usize] = x;
        }
        let own = PullUp::of(&tables, 1, &mass);
        assert_eq!(
            (own.velocity, own.mass, own.gravity, own.density),
            (20.0, 4.0, 10.0, 0.9)
        );
        assert_eq!(own.lacks(), None);
        for (what, bad) in [
            (
                "velocity",
                PullUp {
                    velocity: f64::NAN,
                    ..own
                },
            ),
            ("mass", PullUp { mass: -1.0, ..own }),
            (
                "gravity",
                PullUp {
                    gravity: 0.0,
                    ..own
                },
            ),
            (
                "density",
                PullUp {
                    density: f64::NAN,
                    ..own
                },
            ),
        ] {
            assert_eq!(bad.lacks(), Some(what));
        }
    }
}
