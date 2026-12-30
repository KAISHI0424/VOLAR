//! VOLAR flight dynamics: trim, mass properties and eigenmodes.
//!
//! Ports of AVL 3.52's MODE menu (amode.f): the state-space system of a
//! trimmed run case ([`sysmat()`], [`appmat`]), its eigenvalues and
//! eigenvectors ([`eigenvalues`], [`eigenmodes`], with AVL's `ETOL`
//! filter), the well-posedness check ([`run_check`]) and MODE's text: the
//! eigenvalue file ([`eig_file`], [`read_eig_file`]), the run-case table
//! ([`run_list`]), the system matrices ([`sys_text`]) and the mode listing
//! ([`mode_list`]). VOLAR adds what AVL leaves to its plots: left
//! eigenvectors and sensitivities ([`left_modes`], [`eigenvalue_change`]),
//! mode names ([`mode_infos`]) and time and frequency responses
//! ([`step_response`], [`doublet_response`], [`sampled_response`],
//! [`frequency_response`]). `docs/dynamics.md` maps every part to AVL and
//! to its tests.
//!
//! # Example
//!
//! The eigenvalues of `plane`'s run case from the state AVL's MODE
//! command trimmed it to (`reference/outputs/plane/sys.txt`): SYSMAT, the
//! eigenvalues, and the line AVL's `W` command writes for each.
//!
//! ```
//! use volar_dyn::{SysInputs, eig_file, eigenvalues, sysmat};
//!
//! let st = &volar_testdata::sys_dump("plane").unwrap()[0].state;
//! let half = |v: &[f64; 6], m: usize| [v[3 * m], v[3 * m + 1], v[3 * m + 2]];
//! let inp = SysInputs {
//!     parval: st.parval.clone().try_into().unwrap(),
//!     unitl: st.refs[0],
//!     sref: st.refs[1],
//!     cref: st.refs[2],
//!     bref: st.refs[3],
//!     amass: st.amass,
//!     ainer: st.ainer,
//!     vinf: st.vinf,
//!     wrot: st.wrot,
//!     cftot: half(&st.ftot, 0),
//!     cmtot: half(&st.ftot, 1),
//!     cftot_u: st.ftot_u.map(|r| half(&r, 0)),
//!     cmtot_u: st.ftot_u.map(|r| half(&r, 1)),
//!     cftot_d: st.ftot_d.iter().map(|r| half(r, 0)).collect(),
//!     cmtot_d: st.ftot_d.iter().map(|r| half(r, 1)).collect(),
//! };
//! let system = sysmat(&inp).unwrap();
//! let vee = inp.parval[volar_dyn::sysmat::ip::VEE];
//! let values = eigenvalues(&system.a, vee, inp.bref, inp.unitl).unwrap();
//!
//! // plane's 8 eigenvalues, as AVL wrote them to eig.txt.
//! let eig = std::fs::read_to_string(volar_testdata::outputs_dir().join("plane/eig.txt")).unwrap();
//! let avl = volar_testdata::parse_eig(&eig).unwrap();
//! assert_eq!(values.len(), 8);
//! for w in &avl {
//!     let nearest = values
//!         .iter()
//!         .map(|v| (v.re - w.re).hypot(v.im - w.im))
//!         .fold(f64::INFINITY, f64::min);
//!     assert!(nearest <= 1e-6 * w.re.hypot(w.im));
//! }
//!
//! // The file text: three header lines, then one line per eigenvalue.
//! let text = eig_file("Plane Vanilla", &[(1, values)]);
//! assert_eq!(text.lines().count(), 3 + 8);
//! ```

#![warn(missing_docs)]

pub mod animation;
pub mod approx;
pub mod autil;
pub mod eigen;
pub mod eispack;
pub mod hq;
pub mod lagterms;
pub mod listing;
pub mod locus;
pub mod locus_levels;
pub mod meetings;
pub mod modemenu;
pub mod modetime;
pub mod names;
pub mod parmod;
pub mod response;
pub mod runchk;
pub mod sysmat;
pub mod washout;

pub use animation::{
    EFRAC, FRAMES_CSV_HEADER, FramesCsvError, ModeFrame, PathPoint, baseline_path, evnorm,
    frames_csv, mode_frames, moving_mode_frames, read_frames_csv, save_session_frames,
    session_frames,
};
pub use approx::{
    Approximations, approximation_of, approximation_summary, char_poly4, mode_approximations,
    quadratic_roots,
};
pub use autil::{Mat3, Tensor3, m3inv, rateki3, rotens3};
pub use eigen::{
    Complex, DampingChange, Derivative, ETOL, EigData, EigFileError, EigenError, Eigenvalue,
    LeftMode, Mode, Pairing, RealMode, control_participation, damping_change, eig_file, eigenmodes,
    eigenvalue_change, eigenvalues, left_modes, pair_with_data, read_eig_file, sensitivity_table,
};
pub use hq::{
    AircraftClass, Category, Level, dutch_roll_level, dutch_roll_product_rise,
    dutch_roll_ratio_level, mode_level, phugoid_level, roll_level, short_period_frequency_level,
    short_period_level, short_period_pair, short_period_pair_level, spiral_level,
};
pub use listing::{mode_list, mode_summary, run_list, sys_text};
pub use locus::{
    LocusError, LocusRow, inputs_locus, level_density, level_speed_locus, locus_table, root_locus,
    sweep_inputs, sweep_mode_table,
};
pub use modemenu::{
    CASE_NOT_DEFINED, CaseSelection, LastInteger, MODE_PROMPT, ModeContext, ModeSession, ModeStop,
    OPTION_NOT_RECOGNIZED, Overlay, arguments_first_integer, default_eig_name, mode_entry_line,
    mode_menu, mode_session, overlay_command, select_run_case,
};
pub use modetime::{
    TimeMenu, TimeSettings, mode_history, movie_frames, time_menu, time_settings_listing,
};
pub use names::{
    ModeInfo, ModeName, ModeShape, mode_info, mode_infos, mode_shape, roll_sideslip_ratio,
    shape_scale,
};
pub use parmod::{
    ParameterError, ParmodState, ParmodStop, check_parameter, parameter_listing, parmod,
    run_fraction, set_parameter,
};
pub use response::{
    ANGLE_STATES, AngleUnit, BodePoint, CSV_HEADER, CSV_HEADER_DEG, CsvError, InputError,
    StepMetrics, UnitHistory, bode, discretize, doublet_response, expm, frequency_response,
    gust_inputs, gust_response, initial_response, input_response, log_frequencies,
    read_response_csv, read_response_csv_any, response_csv, response_csv_degrees, sampled_response,
    step_metrics, step_response,
};
pub use runchk::{ill_posed_message, run_check};
pub use sysmat::{Missing, NSYS, StateSpace, SysInputs, appmat, refusal_text, sysmat};

/// `docs/dynamics.md`, so its code blocks run as doc tests.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/dynamics.md")]
pub struct DynamicsDoc;

/// Name of this crate, used to check that the workspace builds.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_is_set() {
        assert_eq!(CRATE_NAME, "volar-dyn");
    }
}
