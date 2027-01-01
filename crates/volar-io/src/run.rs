//! AVL run-case files (`.run`) and run cases.
//!
//! - [`lines`]: which lines start a run case, which are constraint or
//!   parameter lines, and which are ignored (task T180).
//! - [`names`]: matching the names on constraint and parameter lines (T181).
//! - [`read`]: values, `NRUN` and read errors of a whole file (T182).
//! - [`tables`]: the variables, constraints and parameters of a run case,
//!   their names, keys, units and defaults (task T057).
//! - [`mod@write`]: the `.run` file AVL's `RUNSAV` writes (T059).
//! - [`mass`]: applying the mass file to run cases (`MSET`, T058).
//! - [`flight`]: the level and banked flight setup (`TRMSET`'s `C1`, T094).

pub mod flight;
pub mod lines;
pub mod mass;
pub mod names;
pub mod pull_up;
pub mod read;
pub mod tables;
pub mod write;
