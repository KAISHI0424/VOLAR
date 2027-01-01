//! VOLAR's command-line program as a library: its argument definitions
//! ([`cli`]), for the `volar` binary and for tools that document it, and
//! the MRF comparison behind `volar diff-mrf` ([`mrf_diff`]), and the run
//! cases' linear dynamics behind `volar modes` and `volar response`
//! ([`dynamics`]), and the log comparison of `volar replay --check`
//! ([`logcheck`]), and the Parquet form of a sweep's CSV behind
//! `volar sweep --parquet` ([`sweep_parquet`]), and how `volar trim` and
//! `volar modes` edit a run case for their targets ([`trim_edit`]), and
//! which `.mass` file a command reads ([`mass_file`]), and the per-case
//! JSON of `volar modes --json` ([`modes_json`]), and the table of
//! `volar sweep --sensitivities` ([`sensitivities`]), and the JSON of
//! `volar sweep --summary --best` ([`sweep_best`]), and the per-case JSON
//! of `volar derivs --json` ([`derivs_json`]), and the strip polars
//! behind `volar polars` ([`strip_polars`]), and the per-case JSON of
//! `volar hinge --json` ([`hinge_json`]), `volar shear --json`
//! ([`shear_json`]) and `volar solve --json` ([`solve_json`]), and the
//! strips' critical Mach numbers of `--critical-mach` ([`critical`]), and
//! the states and rows of `volar grid`'s table ([`grid_table`]), and
//! `volar check`'s report ([`check`]) with the `.mass` file's ([`mass`]), and
//! the solver's setup that run cases share ([`last_setup`]).

// T3591, T3595: what is printed goes through `output`, which these macros of
// the standard library end the program at when nobody can read it.
#![deny(clippy::print_stdout, clippy::print_stderr)]

pub mod by_surface;
pub mod check;
pub mod cli;
pub mod compare;
pub mod compare_tables;
pub mod completions;
pub mod critical;
pub mod decambered;
pub mod derivs_json;
pub mod diagnostic;
pub mod downwash;
pub mod dynamics;
pub mod extend_polars;
pub mod force_options;
pub mod grid_table;
pub mod hinge_json;
pub mod input;
pub mod last_setup;
pub mod locus_rows;
pub mod logcheck;
pub mod mass;
pub mod mass_file;
pub mod modes_json;
pub mod mrf_diff;
pub mod names;
pub mod output;
pub mod per_g;
pub mod progress;
pub mod sensitivities;
pub mod shear_json;
pub mod solve_json;
pub mod stall_at_cl;
pub mod stall_at_speed;
pub mod stall_deflections;
pub mod stall_table;
pub mod stall_yaw;
pub mod strip_polars;
pub mod survey;
pub mod sweep_best;
pub mod sweep_models;
#[cfg(feature = "parquet")]
pub mod sweep_parquet;
pub mod sweep_trims;
pub mod trefftz_slopes;
pub mod trim_convergence;
pub mod trim_edit;
pub mod wake_cores;
