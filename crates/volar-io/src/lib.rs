//! VOLAR input/output: AVL input file parsers and writers.

pub mod avl;
pub mod case;
pub mod coords;
pub mod fortran_fmt;
pub mod lexer;
pub mod mass;
pub mod obj;
pub mod polar;
pub mod polar_extend;
pub mod polar_side;
pub mod run;
pub mod stl;
pub mod sweep;
pub mod text;
pub mod userio;
pub mod validation;
pub mod vtk;
mod warning;

pub use warning::Warning;

/// Name of this crate, used to check that the workspace builds.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_is_set() {
        assert_eq!(CRATE_NAME, "volar-io");
    }
}
