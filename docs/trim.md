# How VOLAR trims a run case

AVL's `X` command (OPER menu, subroutine `EXEC` in `aoper.f`) finds the flight state that meets a run case's constraints: alpha set by a lift coefficient, the controls by the moments, and so on. VOLAR ports `EXEC` line by line in `crates/volar-aero/src/exec.rs`, with AVL's quirks kept, so that every reference run case trims to the state AVL printed, in AVL's number of iterations. This page explains each part, names the Rust items that do it and the tests that pin it.

## The parts of EXEC

| Part | What AVL does | VOLAR | Tests |
|---|---|---|---|
| Run case | `CONSET`/`PARVAL`: each variable's constraint (`ICON`), each constraint's value (`CONVAL`), the run case's Mach number, reference point and `CDo` | `volar_aero::exec::case_constraints`, `volar_aero::exec::RunConstraints` | `crates/volar-aero/tests/trim_loop.rs::every_reference_session_replays` |
| Shared constraints | `XX` refuses a run case in which two variables share a constraint (`LCERRI`) and prints three lines | `volar_geom::input::shared_constraints`, `volar_geom::input::shared_constraint_message`, `volar_aero::exec::Session::execute_all`, `volar_aero::exec::CaseOutcome` | `crates/volar-geom/tests/constraint_check.rs::xx_refuses_a_shared_constraint_as_avl_prints_it`, `crates/volar-geom/tests/constraint_check.rs::message_numbers_are_twelve_wide`, `crates/volar-geom/tests/constraint_check.rs::shared_matches_conlst_marks`, `crates/volar-geom/tests/constraint_check.rs::no_reference_run_case_shares_a_constraint`, `crates/volar-aero/tests/xx.rs::xx_skips_a_shared_constraint`, `crates/volar-aero/tests/xx.rs::xx_runs_every_case_as_avl_does`, `crates/volar-aero/tests/xx.rs::last_digit_apart_accepts_one_unit_only` |
| Residuals | `VRES`: how far the state is from each constraint (alpha in radians, rates per `2/Bref` or `2/Cref`, CL, the moments, deflections) | `volar_aero::exec::constraint_residuals` | `crates/volar-aero/tests/trim_residuals.rs::every_constraint_is_met_at_avls_converged_state`, `crates/volar-aero/tests/trim_residuals.rs::a_shifted_target_is_not_met`, `crates/volar-aero/tests/trim_residuals.rs::a_wrong_constraint_is_not_met` |
| Jacobian | `VSYS`: the derivatives of each residual with respect to alpha, beta, the three body rates and each deflection, from `CLTOT_U`, `CLTOT_A`, `CYTOT_U`, `CMTOT_U`, the `_D` terms and `VINF_A`, `VINF_B` | `volar_aero::exec::newton_system` | `crates/volar-aero/tests/newton_system.rs::every_iteration_avl_printed`, `crates/volar-aero/tests/newton_system.rs::body_axis_rates_as_avl_builds_them`, `crates/volar-aero/tests/newton_system.rs::geometric_axes_as_avl_builds_them`, `crates/volar-aero/tests/newton_system.rs::design_changes_as_avl_builds_them`, `crates/volar-aero/tests/trim_loop.rs::geometric_axes_flip_the_lateral_targets`, `crates/volar-aero/tests/newton_system.rs::jacobian_equals_finite_differences_on_plane`, `crates/volar-aero/tests/newton_system.rs::jacobian_equals_finite_differences_off_symmetry` |
| Newton loop | Set the directly given variables, then solve, build the system, step, and repeat; stop when every step is below `EPS` | `volar_aero::exec::exec`, `volar_aero::exec::Trimmed`, `volar_aero::exec::TrimStep`, `volar_aero::exec::TRIM_EPS`, `volar_aero::exec::TRIM_ITERATIONS` | `crates/volar-aero/tests/trim_loop.rs::every_reference_session_replays`, `crates/volar-aero/tests/trim_loop.rs::iterations_pass_through_avls_states`, `crates/volar-aero/tests/trim_no_iterations.rs::no_iterations_solve_the_state_as_it_is`, `crates/volar-aero/tests/trim_sideslip.rs::vanilla_trims_from_sideslip_as_avl_does`, `crates/volar-aero/tests/trim_sideslip.rs::bd_trims_from_sideslip_as_avl_does`, `crates/volar-aero/tests/trim_props.rs::re_trimming_a_converged_state_takes_one_small_step`, `crates/volar-aero/tests/trim_props.rs::every_start_lands_on_the_same_trim`, `crates/volar-aero/tests/trim_loop.rs::the_residual_falls_quadratically` |
| Printed steps | FORMAT 1902 and 1905: the iteration header and one line per step | `volar_aero::exec::trim_listing` | `crates/volar-aero/tests/trim_loop.rs::every_reference_session_replays`, `crates/volar-aero/tests/trim_failures.rs::failures_follow_avls_session`, `crates/volar-aero/tests/trim_loop.rs::last_digit_apart_accepts_one_unit_only` (off glibc a printed step may differ by 1 in its last digit; Kaishi, 2026-12-11) |
| Step limits | A step that takes an angle past `DMAX` or a rate past `5 DMAX / Bref` stops with "Cannot trim."; no step below `EPS` in `NITMAX` iterations gives "Trim convergence failed" | `volar_aero::exec::TrimError`, `volar_aero::exec::TrimLimit`, `volar_aero::exec::TRIM_DMAX` | `crates/volar-aero/tests/trim_failures.rs::failures_follow_avls_session`, `crates/volar-aero/tests/trim_loop.rs::failures_stop_as_avl_does`, `crates/volar-aero/tests/trim_nan.rs::a_nan_target_fails_as_avl_does`, `crates/volar-aero/tests/trim_singular.rs::a_singular_system_stops_with_a_clear_error`, `crates/volar-aero/tests/trim_no_panic.rs::vanilla_trims_or_fails_as_avl_does`, `crates/volar-aero/tests/trim_no_panic.rs::bd_trims_or_fails_as_avl_does`, `crates/volar-aero/tests/trim_no_panic.rs::the_message_check_can_fail` |
| Converged state | Label 191 stores the trimmed alpha, beta, rates and CL back into the run case (`PARVAL`) | `volar_aero::exec::store_converged` | `crates/volar-aero/tests/runsav_after_x.rs::saved_run_cases_after_x_are_avls` |
| Results | FT and ST of every trimmed case | `volar_aero::listings::SolvedState` | `crates/volar-aero/tests/trim_loop.rs::trimmed_cases_give_avls_ft`, `crates/volar-aero/tests/trim_loop.rs::trimmed_cases_give_avls_st`, `crates/volar-aero/tests/trim_loop.rs::a_trim_carries_its_final_solution` |
| Session state | `ALFA`, `BETA`, `WROT`, `DELCON` and the bodies' setup stay in AVL's globals from one run case to the next | `volar_aero::exec::Session`, `volar_aero::exec::Session::exec`, `volar_aero::exec::Session::start`, `volar_aero::exec::Session::clear_state` (OPER's `I`), `volar_aero::exec::Session::set_reference` (OPER's `RE` menu `X`, `Y`, `Z`), `volar_aero::exec::Session::set_cdref` (its `CD` item, which keeps every setup), `volar_aero::exec::session_body_reference` | `crates/volar-aero/tests/trim_loop.rs::a_session_carries_the_state`, `crates/volar-aero/tests/session.rs::a_session_runs_every_reference_case_as_the_reference_session_did`, `crates/volar-aero/tests/session.rs::a_session_that_skips_case_1_gives_bd2_case_3_another_setup`, `crates/volar-aero/tests/trim_clear_state.rs::avl_restarts_from_zero_after_i`, `crates/volar-aero/tests/trim_clear_state.rs::clear_state_gives_avls_session`, `crates/volar-aero/tests/trim_clear_state.rs::a_wrong_listing_is_caught`, `crates/volar-aero/tests/trim_reference_reset.rs::only_the_re_menu_rebuilds_the_body_setup`, `crates/volar-aero/tests/trim_reference_reset.rs::the_m_menu_keeps_the_body_setup`, `crates/volar-aero/tests/trim_reference_reset.rs::the_re_menu_rebuilds_it`, `crates/volar-aero/tests/trim_reference_reset.rs::a_missing_reset_is_caught`, `crates/volar-aero/tests/trim_reference_reset.rs::a_needless_reset_is_caught`, `crates/volar-aero/tests/trim_reference_reset.rs::set_reference_resets_even_at_the_same_point`, `crates/volar-aero/tests/trim_reference_reset.rs::avls_y_item_slip_is_recorded`, `crates/volar-aero/tests/trim_cdref.rs::the_recorded_session_sets_cdo_twice`, `crates/volar-aero/tests/trim_cdref.rs::set_cdref_gives_avls_st_and_keeps_the_setup`, `crates/volar-aero/tests/trim_cdref.rs::a_missing_cdo_change_is_caught` |
| Convergence history | Not in AVL: each step keeps the residuals it started from | `volar_aero::exec::TrimStep` | `crates/volar-aero/tests/trim_loop.rs::every_step_holds_the_residuals_it_started_from` |
| Random targets | Not a part of AVL: plane trimmed to any CL from 0.2 to 1.0 with zero moments, bd (a body, beta trimmed by the rolling moment) to any CL from 0.3 to 1.0, and b737 at Mach 0.7 (aileron, elevator and rudder on the three moments, one shared setup through `volar_aero::exec::exec_with_setup`) to any CL from 0.2 to 0.9, from random starts; every converged trim meets its constraints to 1e-12 on plane; on bd (and b737) the constraints and what symmetry trims to zero end within the last Newton step's remainder, max(1e-12, largest last step squared) and a fresh solve at its state (with the same body setup) gives its solution bit for bit | `volar_aero::exec::exec`, `volar_aero::exec::solve`, `volar_aero::exec::solve_with_body_setup` | `crates/volar-aero/tests/trim_targets.rs::the_run_case_trims_what_the_task_says`, `crates/volar-aero/tests/trim_targets.rs::random_targets_trim_or_fail_as_avl_does`, `crates/volar-aero/tests/trim_targets.rs::every_target_trims_from_rest`, `crates/volar-aero/tests/trim_targets.rs::a_wrong_target_is_caught`, `crates/volar-aero/tests/trim_targets_bd.rs::the_run_case_trims_what_the_task_says`, `crates/volar-aero/tests/trim_targets_bd.rs::random_targets_trim_or_fail_as_avl_does`, `crates/volar-aero/tests/trim_targets_bd.rs::every_target_trims_from_rest`, `crates/volar-aero/tests/trim_targets_bd.rs::a_wrong_target_or_body_setup_is_caught`, `crates/volar-aero/tests/trim_targets_bd.rs::a_three_step_trim_keeps_the_last_steps_remainder`, `crates/volar-aero/tests/trim_targets_b737.rs::the_run_case_trims_what_the_task_says`, `crates/volar-aero/tests/trim_targets_b737.rs::random_targets_trim_or_fail_as_avl_does`, `crates/volar-aero/tests/trim_targets_b737.rs::every_target_trims_from_rest`, `crates/volar-aero/tests/trim_targets_b737.rs::the_shared_setup_is_a_fresh_one`, `crates/volar-aero/tests/trim_targets_b737.rs::a_wrong_target_or_solution_is_caught`, `crates/volar-aero/tests/trim_targets_b737.rs::a_setup_for_another_mach_number_is_refused` |
| Speed | AVL keeps the influence matrices, their factorization and the unit solutions between iterations, and between run cases while the Mach number does not change (`LAIC`, `LVEL`, `LSRD`); the `O` menu's `Z`, `CC`, `CW` and `CS` items drop all of it | `volar_aero::exec::Prepared`, `volar_aero::exec::Prepared::new`, `volar_aero::exec::Prepared::solve`, `volar_aero::exec::Session` (kept between run cases at the same Mach number, points, image planes and core sizes; a file with other image planes or core sizes resets the setup, and so does another mesh of the same size: the setup keeps a fingerprint of every number in the mesh), `volar_aero::exec::Session::kept_setup` | `crates/volar-aero/tests/trim_speed.rs::one_setup_serves_every_state_bit_for_bit`, `crates/volar-aero/tests/trim_speed.rs::a_setup_refuses_another_mach_number`, `crates/volar-aero/tests/trim_speed.rs::an_iteration_costs_a_small_part_of_a_full_solve`, `crates/volar-aero/tests/trim_speed.rs::a_kept_setup_changes_no_result`, `crates/volar-aero/tests/trim_speed.rs::the_next_case_reuses_the_setup`, `crates/volar-aero/tests/trim_mach_change.rs::avl_trims_at_each_mach_number`, `crates/volar-aero/tests/trim_mach_change.rs::a_session_follows_avl_across_mach_changes`, `crates/volar-aero/tests/trim_option_reset.rs::the_recorded_sessions_change_the_core_width`, `crates/volar-aero/tests/trim_option_reset.rs::a_core_change_rebuilds_the_setup_on_vanilla`, `crates/volar-aero/tests/trim_option_reset.rs::a_core_change_rebuilds_the_body_setup_on_bd`, `crates/volar-aero/tests/trim_option_reset.rs::a_missed_core_change_is_caught`, `crates/volar-aero/tests/trim_option_reset.rs::a_kept_setup_is_refused_after_each_option`, `crates/volar-aero/tests/trim_mesh_change.rs::a_moved_tail_builds_a_new_setup`, `crates/volar-aero/tests/trim_mesh_change.rs::the_same_mesh_keeps_the_setup`, `crates/volar-aero/tests/trim_mesh_change.rs::a_sign_of_zero_is_another_mesh` |

## The loop step by step

1. **Direct settings.** Every variable whose constraint is itself (alpha by alpha, a rate by that rate, a control by its own deflection) is set to its value before the first solve, as AVL does when `NITER > 0`. The body rates are set from `CONVAL * 2 / Bref` (or `2 / Cref` for the pitch rate) in body axes.
2. **Solve.** The solver chain runs at the state: influence matrices, unit solutions, circulation, forces and their derivatives.
3. **Newton system.** `constraint_residuals` gives the residuals, `newton_system` adds the Jacobian, and the step is the solution of the linear system with the sign flipped. A singular system stops the trim (`TrimError::Singular`); AVL divides by zero there and carries on with whatever it gets.
4. **Limits.** Before the step is taken, AVL checks alpha and beta against `DMAX` (1.5708, its rounded 90 degrees) and the body rates against `5 DMAX / Bref`. The first one broken stops the trim with AVL's message, and the state stays where it was.
5. **Step and test.** The step is added, the state is solved again, and the trim has converged when every part of the step is below `EPS` (2e-5): alpha and beta in radians, the rates as `pb/2V`, `qc/2V` and `rb/2V`, the deflections in degrees. After `NITMAX` (20) steps without convergence, AVL prints "Trim convergence failed".

By default the roll and yaw rates are constrained in stability axes (`LSA_RATES` is true in `avl.f`) with standard-axis signs; `volar_aero::exec::AxisOptions` switches either off, as the `A` and `R` items of AVL's OPER `O` menu (`OPTGET`) do.

## AVL's quirks that VOLAR keeps

- **`X` does not check shared constraints.** `X` tests `LCERR`, which nothing sets, so it runs `EXEC` even when two variables share a constraint. Only `XX` checks (`LCERRI`). No reference run case shares one; the recorded plane session in `tests/data/conset/` and the `XX` sessions in `tests/data/xx/` pin AVL's behaviour.
- **Two terms missing from the Jacobian.** The side-force row misses `CDREF * VINF_B(2)` (the baseline drag turned by sideslip), and the lift row's `CLTOT_A` misses the bodies' `-CD`. They only slow convergence; the converged state is the same. On bd trimmed from sideslip with the rudder driven by the side force, the missing `CDREF` term turns AVL's quadratic convergence into a linear one (6 and 7 iterations instead of 4, `tests/data/trimbeta/`). `jacobian_equals_finite_differences_on_plane` and `jacobian_equals_finite_differences_off_symmetry` measure the missing terms and pin that they are there. Offering an exact Jacobian is a decision for Kaishi (T763).
- **Stale body setup.** `EXEC` rebuilds the bodies' setup only when the Mach number changes, so a later run case of one session that moves the centre of gravity keeps the first case's reference point in the body terms of its rate derivatives. `session_body_reference` follows that, and `Session` does it for you. Moving the centre of gravity in the `M` menu (`PARMOD`) keeps the old setup too; only OPER's `RE` menu (its `X`, `Y` and `Z` items) rebuilds it, which `Session::set_reference` does (it moves the run case's point and calls `Session::reset_body_setup`; recorded bd sessions, `tests/data/refreset/`). AVL slip kept out of VOLAR: `RE`'s `Y` item with its value on the line (`y 0.1`) reads the value into `ZREF` and stores the routine's unset local `YREF` as the run case's Y (a denormal, 0.68995-309, in the recorded `bd-re-y` session); Z is unchanged.
- **A NaN target never converges.** A NaN target (a CL, an alpha or a deflection) or an infinite CL makes the Newton system NaN: AVL runs all 20 iterations, prints NaN steps and "Trim convergence failed", and the NaN stays in the session's state, because `EXEC` sets only the five flight variables directly. VOLAR does the same (`TrimError::NotConverged`): its convergence test keeps a NaN step instead of dropping it, and a Newton system holding a NaN gives a NaN step rather than an error. The recorded sessions are in `tests/data/trimnan/`.
- **A singular system is where VOLAR differs.** When a variable moves nothing (an aileron with gain 0 driven by the rolling moment), AVL's `LUDCMP` divides by zero, takes a NaN step and ends like a NaN target, with a NaN state. VOLAR stops at once with `TrimError::Singular` ("matrix is singular: zero pivot in column 6") and keeps the finite state, so the next run case can still trim. The recorded session is in `tests/data/trimsing/`.
- **State carried between run cases.** Each run case starts from the state the previous one left. Replaying the 55 reference sessions case by case reproduces AVL's 187 iterations; a trim started from zero may take another number of steps.

## How exact are the control derivatives

AVL doesn't turn the lattice for a control: it solves once for the circulation's slope with each control and adds slope times deflection, for the forces, the derivatives and the trim alike (as it does with the [design variables](designs.md)). That slope counts the freestream, the rotation and the bodies along the turned normals (asetup.f's `GUCALC`), but not the velocity the vortices themselves give there. So AVL's control derivatives are not the slope of a solve with the control's normals turned, even at zero deflection. They come out up to 2.5 % small on AVL's samples (the slat's Cm 1.4 % large), and a trim then finds a deflection that much too large. VOLAR gives AVL's numbers. The table shows both, per degree at 4 degrees of alpha with the controls at zero (the rows that are 0 by symmetry are left out):

| Sample | Control | Derivative | AVL | Normals turned | AVL is below by |
| --- | --- | --- | --- | --- | --- |
| plane | aileron | Cl | 2.016e-2 | 2.037e-2 | 1.0 % |
| plane | aileron | Cn | 6.169e-4 | 6.233e-4 | 1.0 % |
| plane | elevator | CL | 1.054e-2 | 1.054e-2 | 0.1 % |
| plane | elevator | Cm | -6.134e-2 | -6.138e-2 | 0.1 % |
| plane | rudder | Cl | 8.005e-5 | 8.054e-5 | 0.6 % |
| plane | rudder | Cn | -6.162e-4 | -6.197e-4 | 0.6 % |
| supra | flap | CL | 5.304e-2 | 5.382e-2 | 1.5 % |
| supra | flap | Cm | 2.104e-4 | 2.148e-4 | 2.1 % |
| supra | aileron | Cl | -1.049e-2 | -1.063e-2 | 1.4 % |
| supra | aileron | Cn | -4.819e-4 | -4.889e-4 | 1.4 % |
| supra | elevator | CL | 7.085e-3 | 7.090e-3 | 0.1 % |
| supra | elevator | Cm | -3.035e-2 | -3.037e-2 | 0.1 % |
| supra | rudder | Cl | 9.583e-5 | 9.621e-5 | 0.4 % |
| supra | rudder | Cn | -9.088e-4 | -9.114e-4 | 0.3 % |
| b737 | slat | CL | -1.237e-3 | -1.239e-3 | 0.2 % |
| b737 | slat | Cm | -5.903e-4 | -5.821e-4 | -1.4 % |
| b737 | flap | CL | 3.873e-2 | 3.969e-2 | 2.4 % |
| b737 | flap | Cm | 5.746e-3 | 5.770e-3 | 0.4 % |
| b737 | aileron | Cl | -2.943e-3 | -2.993e-3 | 1.6 % |
| b737 | aileron | Cn | -2.220e-4 | -2.257e-4 | 1.7 % |
| b737 | elevator | CL | 1.590e-2 | 1.606e-2 | 1.0 % |
| b737 | elevator | Cm | -8.420e-2 | -8.508e-2 | 1.0 % |
| b737 | rudder | Cl | 1.120e-3 | 1.148e-3 | 2.4 % |
| b737 | rudder | Cn | -5.036e-3 | -5.166e-3 | 2.5 % |

`crates/volar-aero/tests/control_slopes.rs::the_page_has_the_table` makes the table. `crates/volar-aero/tests/control_slopes.rs::the_full_slope_is_the_tangent` checks the reason: with the vortices' own velocity added, the circulation's slope is the tangent of the turned solve.

The table is for small angles. `Mesh::set_deflections` turns the normals themselves by the whole deflection (the finite rotation that AVL's ENCALC has in lines it commented out), so its solve has neither of AVL's two approximations: the missing velocity above, and the straight line. What each control's main coefficient gains from zero deflection, at 4 degrees of alpha:

| Sample | Control | Coefficient | Degrees | AVL | Normals turned | AVL is below by |
| --- | --- | --- | --- | --- | --- | --- |
| plane | aileron | Cl | 1 | 2.0158e-2 | 2.0368e-2 | 1.0 % |
| plane | aileron | Cl | 5 | 1.0079e-1 | 1.0209e-1 | 1.3 % |
| plane | aileron | Cl | 10 | 2.0158e-1 | 2.0578e-1 | 2.0 % |
| plane | elevator | Cm | 1 | -6.1332e-2 | -6.1371e-2 | 0.1 % |
| plane | elevator | Cm | 5 | -3.0640e-1 | -3.0735e-1 | 0.3 % |
| plane | elevator | Cm | 10 | -6.1217e-1 | -6.1877e-1 | 1.1 % |
| plane | rudder | Cn | 1 | -6.1617e-4 | -6.1973e-4 | 0.6 % |
| plane | rudder | Cn | 5 | -3.0808e-3 | -3.1062e-3 | 0.8 % |
| plane | rudder | Cn | 10 | -6.1617e-3 | -6.2604e-3 | 1.6 % |
| supra | flap | CL | 1 | 5.3041e-2 | 5.3913e-2 | 1.6 % |
| supra | flap | CL | 5 | 2.6529e-1 | 2.7194e-1 | 2.4 % |
| supra | flap | CL | 10 | 5.3078e-1 | 5.5234e-1 | 3.9 % |
| supra | aileron | Cl | 1 | -1.0487e-2 | -1.0634e-2 | 1.4 % |
| supra | aileron | Cl | 5 | -5.2434e-2 | -5.3295e-2 | 1.6 % |
| supra | aileron | Cl | 10 | -1.0487e-1 | -1.0737e-1 | 2.3 % |
| supra | elevator | Cm | 1 | -3.0348e-2 | -3.0374e-2 | 0.1 % |
| supra | elevator | Cm | 5 | -1.5170e-1 | -1.5221e-1 | 0.3 % |
| supra | elevator | Cm | 10 | -3.0332e-1 | -3.0667e-1 | 1.1 % |
| b737 | flap | CL | 1 | 3.8726e-2 | 3.9770e-2 | 2.6 % |
| b737 | flap | CL | 5 | 1.9356e-1 | 2.0080e-1 | 3.6 % |
| b737 | flap | CL | 10 | 3.8695e-1 | 4.0845e-1 | 5.3 % |
| b737 | aileron | Cl | 1 | -2.9435e-3 | -2.9931e-3 | 1.7 % |
| b737 | aileron | Cl | 5 | -1.4717e-2 | -1.5000e-2 | 1.9 % |
| b737 | aileron | Cl | 10 | -2.9435e-2 | -3.0218e-2 | 2.6 % |
| b737 | elevator | Cm | 1 | -8.4219e-2 | -8.5171e-2 | 1.1 % |
| b737 | elevator | Cm | 5 | -4.2153e-1 | -4.2851e-1 | 1.6 % |
| b737 | elevator | Cm | 10 | -8.4416e-1 | -8.6755e-1 | 2.7 % |
| b737 | rudder | Cn | 1 | -5.0360e-3 | -5.1665e-3 | 2.5 % |
| b737 | rudder | Cn | 5 | -2.5180e-2 | -2.5890e-2 | 2.7 % |
| b737 | rudder | Cn | 10 | -5.0360e-2 | -5.2142e-2 | 3.4 % |

Most of the gap at 1 degree is the missing velocity; it grows by about 1 to 3 points up to 10 degrees. The panels stay where they are in both, and there is no stall in either, so a real flap at large angles usually gives less than both. On a rectangular tail that turns as a whole, the turned solve is the solve with the same angle in the tail's `Ainc`, to round-off (`crates/volar-aero/tests/control_slopes.rs::an_all_moving_tail_is_its_incidence`). `volar` itself solves AVL's way; `volar solve --whole-angles` (`volar.solve(..., whole_angles=True)` in Python) prints the totals with the normals turned beside AVL's, and with `--decamber` the [strips that stall](decambering.md) for both. It holds the state, so for a trimmed case it shows the moment that is left. The library has `volar_aero::whole_angles::solve_whole_angles`.

`volar_aero::whole_angles::trim_whole_angles` finds the state that meets a run case's constraints with the normals turned: AVL's Newton loop with the turned solve at every state, until no constraint is off by 1e-10 (2 to 4 steps on these samples from AVL's own trimmed state, each with a setup of its own). AVL's columns for the controls are straight lines that leave out part of a control's effect, so after each step the change they missed is put on the controls that moved (Broyden's update). That is what finds large deflections: plane with its center of gravity 3 chords ahead trims at `CL` 1 with the elevator at -46 degrees in 7 steps, and not in 40 without it. No step turns a surface by more than 30 degrees, or by more than half of what it has left to a right angle, and a control that gets within a degree of one ends the trim ("Control 2 too large", the second control of the list). Alpha and the deflections in degrees:

| Sample | Trimmed to | Variable | AVL | Normals turned | Apart by |
| --- | --- | --- | --- | --- | --- |
| plane | `CL` 1 | alpha | 6.012 | 6.012 | 0.000 |
| plane | `CL` 1 | elevator | -4.673 | -4.660 | 0.013 |
| plane | `CL` 0.6, beta 5 | alpha | 2.011 | 2.011 | 0.000 |
| plane | `CL` 0.6, beta 5 | aileron | -0.340 | -0.337 | 0.003 |
| plane | `CL` 0.6, beta 5 | elevator | -1.063 | -1.062 | 0.001 |
| plane | `CL` 0.6, beta 5 | rudder | -3.740 | -3.730 | 0.010 |
| plane | `CL` 0.6, `pb/2V` 0.05 | alpha | 1.960 | 1.959 | 0.001 |
| plane | `CL` 0.6, `pb/2V` 0.05 | aileron | -1.784 | -1.770 | 0.014 |
| plane | `CL` 0.6, `pb/2V` 0.05 | elevator | -1.018 | -1.016 | 0.002 |
| supra | `CL` 1 | alpha | 6.687 | 6.687 | 0.000 |
| supra | `CL` 1 | elevator | -1.633 | -1.631 | 0.002 |
| supra | `CL` 0.6, `pb/2V` 0.05 | alpha | 2.698 | 2.694 | 0.004 |
| supra | `CL` 0.6, `pb/2V` 0.05 | aileron | 3.088 | 3.049 | 0.039 |
| supra | `CL` 0.6, `pb/2V` 0.05 | elevator | -0.465 | -0.463 | 0.002 |
| b737 | `CL` 1 | alpha | 6.004 | 6.004 | 0.000 |
| b737 | `CL` 1 | elevator | -7.531 | -7.414 | 0.117 |
| b737 | `CL` 1, flap 10 | alpha | 2.504 | 2.327 | 0.176 |
| b737 | `CL` 1, flap 10 | elevator | -2.520 | -2.279 | 0.241 |
| b737 | `CL` 0.6, beta 5 | alpha | 2.565 | 2.560 | 0.004 |
| b737 | `CL` 0.6, beta 5 | aileron | 6.109 | 6.007 | 0.102 |
| b737 | `CL` 0.6, beta 5 | elevator | -3.366 | -3.352 | 0.014 |
| b737 | `CL` 0.6, beta 5 | rudder | -5.584 | -5.597 | 0.012 |
| b737 | `CL` 0.6, `pb/2V` 0.05 | alpha | 2.508 | 2.500 | 0.008 |
| b737 | `CL` 0.6, `pb/2V` 0.05 | aileron | 10.205 | 9.970 | 0.235 |
| b737 | `CL` 0.6, `pb/2V` 0.05 | elevator | -3.196 | -3.189 | 0.007 |

In AVL's trim the controls turn up to 2.4 % further, but for b737's rudder in the sideslip (0.2 % less). The gap is largest where another control is held: with b737's flap at 10 degrees AVL gives the flap too little lift, so alpha makes up for it with 0.18 degrees and the elevator follows with 0.24. On a tail that turns as a whole the deflection found is the incidence that trims the model (`crates/volar-aero/tests/trim_whole_angles.rs::an_all_moving_tail_trims_at_its_incidence`).

`volar trim --whole-angles` (`volar.solve(..., whole_angle_trim=True)` in Python) prints this trim beside AVL's. With `--polars` (`polars=`) both commands' turned solves read the strips' drag and pitching moments from the section polars too, at the lift the turned strips have (T3618, `volar_aero::whole_angles::solve_whole_angles_with` and `volar_aero::whole_angles::trim_whole_angles_with`): without a deflection that is the plain solve with the polars, bit for bit, and on a tail that turns as a whole the tail with that incidence (`crates/volar-aero/tests/whole_angle_polars.rs::a_whole_tail_is_its_incidence`). A warning names the strips that leave their polars' tables only when turned (T3625). A polar is its section's with the flap up: it says nothing of a flap's own drag or stall.

The tests: `crates/volar-aero/tests/trim_whole_angles.rs::the_page_has_the_table_of_whole_angle_trims` makes the table and checks every constraint; `crates/volar-aero/tests/trim_whole_angles.rs::any_start_and_either_side`, `crates/volar-aero/tests/trim_whole_angles.rs::a_held_state_is_only_solved` and `crates/volar-aero/tests/trim_whole_angles.rs::what_cannot_be_trimmed_says_so` check the start, a case with nothing to trim and the failures; `crates/volar-aero/tests/trim_whole_angles.rs::large_deflections_in_few_steps` finds elevators of 30 to 46 degrees and checks each against a scan, `crates/volar-aero/tests/trim_whole_angles.rs::a_far_center_of_gravity_takes_no_whole_turns` goes up to 73 degrees, and `crates/volar-aero/tests/trim_whole_angles.rs::the_limits_are_on_the_turn_of_the_surface` has tails that turn more or less than their control.

## Where the reference data comes from

- `tools/run_avl_ref.sh` runs one AVL session per sample over all its run cases; the logs in `reference/outputs/<case>/avl.log` hold the printed steps and the FT and ST files hold the converged states.
- `tools/probes/exec/` is AVL's `EXEC` with print statements added: the states and Newton systems of every iteration of run case 1 of six samples, in `tests/data/probes/exec/` (with OPER's options R and A for plane, bd and b737, and with design changes set on testdes).
- `tests/data/trimfail/` is a recorded plane session that breaks each step limit, `tests/data/trimnan/` the sessions with a NaN or infinite target, `tests/data/trimsing/` the one with a singular system, `tests/data/trimbeta/` the sideslipped trims (with the EXEC probe's lines for the same sessions), `tests/data/xx/` the `XX` sessions, `tests/data/operi/` OPER's `I` between two trims, `tests/data/refreset/` the CG moved in the `M` and `RE` menus (and `RE`'s `Y` slip), `tests/data/cdreset/` the baseline drag `CDo` set twice in `RE` between trims, `tests/data/machchange/` the Mach number changed between trims, `tests/data/optreset/` a vortex core size changed in the `O` menu between trims, and `tests/data/runsav-x/` the run files AVL saves after `X`.
