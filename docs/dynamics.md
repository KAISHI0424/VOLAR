# How VOLAR builds and solves the linear flight-dynamics system

AVL's MODE menu (`amode.f`) linearizes the equations of motion about a trimmed run case and prints the eigenmodes. VOLAR ports it in `crates/volar-dyn` line by line where AVL prints numbers or text, and adds what AVL leaves to its plots or to the user: left eigenvectors, mode names and time scales, sensitivities, and time and frequency responses. This page names the Rust items behind each part and the tests that pin them.

## The state and the system

The state has twelve entries in AVL's order (`volar_dyn::sysmat::je`): forward speed `u`, vertical speed `w`, pitch rate `q`, pitch angle `theta`, side speed `v`, roll rate `p`, yaw rate `r`, bank angle `phi`, then the earth positions `x`, `y`, `z` and the heading `psi`. The system is `x' = A x + B delta`, with one column of `B` per control. The positions and the heading never act back on the motion, so `A` is singular and the eight dynamic states hold every nonzero eigenvalue.

## The parts

| Part | What AVL does | VOLAR | Tests |
|---|---|---|---|
| Run-case parameters | `PARVAL` indices (`IPALFA` ... `IPZUSE`), the run-case table `RUNLST` | `volar_dyn::sysmat::ip`, `volar_dyn::listing::run_list` | `crates/volar-dyn/tests/sysmat_port.rs::sysmat_equals_avls_on_every_run_case` |
| Parameter menu | `PARMOD` (MODE's and OPER's `M`): the parameter list, the parameter commands with their checks and prompts, repeated keys for all run cases, `+`, `-`, a case number and `N` | `volar_dyn::parmod::parmod`, `volar_dyn::parmod::ParmodState`, `volar_dyn::parmod::ParmodStop`, `volar_dyn::parmod::parameter_listing`, `volar_dyn::parmod::run_fraction`, `volar_dyn::parmod::ParameterError`, `volar_dyn::parmod::check_parameter`, `volar_dyn::parmod::set_parameter` | `crates/volar-dyn/tests/parmod.rs::listings_of_three_samples`, `crates/volar-dyn/tests/parmod.rs::every_command_on_plane`, `crates/volar-dyn/tests/parmod.rs::run_case_commands_on_supra`, `crates/volar-dyn/tests/parmod.rs::askc_splits_like_avl`, `crates/volar-dyn/tests/oper_parmod.rs::supra_oper_session`, `crates/volar-dyn/tests/parmod.rs::listing_prints_blank_units_and_titles`, `crates/volar-dyn/tests/parmod.rs::mach_out_of_range_on_the_line_stops`, `crates/volar-dyn/tests/set_parameter.rs::boundaries_of_every_check`, `crates/volar-dyn/tests/set_parameter.rs::messages_are_avls`, `crates/volar-dyn/tests/set_parameter.rs::one_case_or_all_cases` |
| Time settings | MODE's `T` command: `DTIMED`, `DTMOVIE`, `TMOVIE` (defaults 0.025, 0.05, 10), their menu, the stale `RINP(1)` an empty field sets | `volar_dyn::modetime::TimeSettings`, `volar_dyn::modetime::TimeMenu`, `volar_dyn::modetime::time_menu`, `volar_dyn::modetime::time_settings_listing` | `crates/volar-dyn/tests/mode_time.rs::defaults_are_avls`, `crates/volar-dyn/tests/mode_time.rs::plane_session`, `crates/volar-dyn/tests/mode_time.rs::b737_session`, `crates/volar-dyn/tests/mode_time.rs::every_item_word_and_case`, `crates/volar-dyn/tests/mode_time.rs::prompt_reads_like_a_list_directed_read`, `crates/volar-dyn/tests/mode_time.rs::empty_field_takes_the_last_number`, `crates/volar-dyn/tests/mode_time.rs::input_running_out_stops` |
| Mode history | The numeric part of MODE's `X` animation (its plot is the GUI's): one mode's motion `Re(a v exp(lambda t))` at the movie frames `k DTMOVIE` up to `TMOVIE` | `volar_dyn::modetime::movie_frames`, `volar_dyn::modetime::mode_history`, `volar_dyn::modetime::FrameError`, `volar_dyn::modetime::MAX_FRAMES` | `crates/volar-dyn/tests/mode_history.rs::frames_of_the_default_and_other_settings`, `crates/volar-dyn/tests/mode_history.rs::plane_modes_follow_the_closed_form` |
| Mode animation frames | The pose per frame of MODE's `X` animation with camera panning (aplotmd.f's `PLOTMD`): the mode scaled so its largest state change is `EFRAC` of its reference (`EVNORM`) times the user's factor, its real part added to the trim attitude | `volar_dyn::animation::mode_frames`, `volar_dyn::animation::ModeFrame`, `volar_dyn::animation::evnorm`, `volar_dyn::animation::EFRAC` | `crates/volar-dyn/tests/mode_frames.rs::evnorm_scales_the_largest_change_to_efrac`, `crates/volar-dyn/tests/mode_frames.rs::plane_frames_follow_the_scaled_closed_form`, `crates/volar-dyn/tests/mode_frames.rs::b737_frames_follow_the_scaled_closed_form` |
| Moving mode animation | MODE's `X` animation with camera panning off: the trimmed flight path integrated frame by frame (`PLOTMD`'s predictor-corrector of `RATEKI3`/`ROTENS3`) plus the scaled mode | `volar_dyn::animation::baseline_path`, `volar_dyn::animation::PathPoint`, `volar_dyn::animation::moving_mode_frames` | `crates/volar-dyn/tests/mode_path.rs::level_flight_moves_straight_ahead`, `crates/volar-dyn/tests/mode_path.rs::steady_turn_follows_midpoint_chords`, `crates/volar-dyn/tests/mode_path.rs::moving_frames_are_the_path_plus_the_mode` |
| Animation frames file | The frames of either animation as CSV for the GUI (`time,x,y,z,phi,theta,psi`), read back bit for bit | `volar_dyn::animation::frames_csv`, `volar_dyn::animation::read_frames_csv`, `volar_dyn::animation::FramesCsvError`, `volar_dyn::animation::FRAMES_CSV_HEADER` | `crates/volar-dyn/tests/mode_frames_csv.rs::plane_frames_round_trip`, `crates/volar-dyn/tests/mode_frames_csv.rs::exact_errors` |
| Session animation | Every mode's frames for a MODE session in one call: the session's `T` movie frames, `EIGENF` 1 | `volar_dyn::animation::session_frames` | `crates/volar-dyn/tests/session_frames.rs::frames_of_every_mode`, `crates/volar-dyn/tests/session_frames.rs::invalid_settings_are_refused` |
| Saved animation frames | MODE's `G` movie toggle (`LSVMOV`): each mode's frames as `<name>_mode<k>.csv` when the toggle is on | `volar_dyn::animation::save_session_frames` | `crates/volar-dyn/tests/save_frames.rs::plane_frames_go_to_one_file_per_mode`, `crates/volar-dyn/tests/save_frames.rs::unwritable_folder_names_the_path` |
| MODE menu | The entry line (a debugging `write` in AVL 3.52), the run-case table and command list before each command (label 800), the `.MODE` prompt, "* Option not recognized" | `volar_dyn::modemenu::mode_entry_line`, `volar_dyn::modemenu::mode_menu`, `volar_dyn::modemenu::MODE_PROMPT`, `volar_dyn::modemenu::OPTION_NOT_RECOGNIZED` | `crates/volar-dyn/tests/mode_menu.rs::supra_menu_session`, `crates/volar-dyn/tests/mode_menu.rs::plane_menu_session`, `crates/volar-dyn/tests/mode_menu.rs::movie_toggle_and_selection_marks` |
| Run-case selection | A command `GETINT` reads as a number selects `IRUNE` (0 = all) or prints "* Selected new run case is not defined"; an empty field selects the stale `IINPUT(1)` the last command line left | `volar_dyn::modemenu::select_run_case`, `volar_dyn::modemenu::arguments_first_integer`, `volar_dyn::modemenu::CaseSelection`, `volar_dyn::modemenu::LastInteger`, `volar_dyn::modemenu::CASE_NOT_DEFINED` | `crates/volar-dyn/tests/mode_case_selection.rs::selections_on_supra`, `crates/volar-dyn/tests/mode_case_selection.rs::stale_integer_on_supra`, `crates/volar-dyn/tests/mode_case_selection.rs::selection_rules` |
| Eigenvalue overlay | MODE's `D` command: toggles `OVERLAY`, asks for the file (default from the configuration name with `.eig`, the last name kept on a blank answer), `EIGINP`, "File OPEN error", "File READ error", "Overlay plotting enabled/disabled" | `volar_dyn::modemenu::overlay_command`, `volar_dyn::modemenu::default_eig_name`, `volar_dyn::modemenu::Overlay`, `volar_dyn::modemenu::NameMissing` | `crates/volar-dyn/tests/mode_overlay.rs::plane_overlay_session`, `crates/volar-dyn/tests/mode_overlay.rs::read_error_keeps_what_was_read`, `crates/volar-dyn/tests/mode_overlay.rs::default_names_and_refusals` |
| MODE session | MODE's menu loop for the commands that need no plots: numbers, `?`, `M`, `T`, `D`, `G`, `Z`, `N` and `C` with a `ModeSolver` (OPER's solver in `volar-aero`: trim, system, eigenmodes, `EIGLST`), unknown commands and the blank line (IRUN restored); other commands stop the replay | `volar_dyn::modemenu::mode_session`, `volar_dyn::modemenu::ModeSession`, `volar_dyn::modemenu::ModeContext`, `volar_dyn::modemenu::ModeStop`, `volar_dyn::modemenu::ModeSolver` | `crates/volar-aero/tests/mode_nc.rs::plane_n_then_c`, `crates/volar-aero/tests/mode_nc.rs::plane_s_then_n_and_c`, `crates/volar-aero/tests/mode_nc.rs::bodies_follow_the_session_setup`, `crates/volar-aero/tests/mode_nc.rs::supra_all_cases_then_one`, `crates/volar-aero/tests/mode_nc.rs::supra_skips_an_ill_posed_case`, `crates/volar-dyn/tests/mode_session.rs::supra_session`, `crates/volar-dyn/tests/mode_session.rs::stops_and_unsupported_commands`, `crates/volar-dyn/tests/mode_session_props.rs::random_sessions_on_supra`, `crates/volar-dyn/tests/mode_session_props.rs::random_sessions_on_plane` |
| Eigenvalue file from MODE | MODE's `W` command: asks for the file (the last `D` or `W` name, or the configuration name with `.eig`), `LOWRIT`'s overwrite question (an answer starting with `N` or `n` keeps the file: "Eigenvalues not saved."), then `EIGOUT` of the eigenvalues `N` or `C` left for `IRUNE`'s run cases (only the header before `N`); a failed write prints nothing; `volar replay` writes the files into its `--dir` folder (T1525) | `volar_dyn::modemenu::save_command`, `volar_dyn::modemenu::mode_session_with_files`, `volar_dyn::modemenu::EigFiles`, `volar_dyn::modemenu::EigFolder`, `volar_dyn::modemenu::EigSave` | `crates/volar-aero/tests/mode_w.rs::w_writes_and_asks_as_avl_does`, `crates/volar-aero/tests/mode_w.rs::w_before_n_writes_the_header`, `crates/volar-aero/tests/mode_w.rs::w_writes_the_chosen_run_cases`, `crates/volar-aero/tests/mode_w.rs::w_stops_where_the_input_ends`, `crates/volar-aero/tests/mode_w.rs::w_after_a_skipped_case_keeps_its_old_eigenvalues`, `crates/volar-aero/tests/mode_w.rs::d_reads_back_the_file_w_wrote`, `crates/volar-aero/tests/mode_w.rs::w_after_c_writes_the_approximate_eigenvalues`, `crates/volar-aero/tests/mode_w.rs::w_to_a_name_with_a_blank`, `crates/volar-dyn/tests/mode_save.rs::names_and_overwrite_answers`, `crates/volar-dyn/tests/mode_save.rs::shown_names_and_kept_names`, `crates/volar-dyn/tests/mode_save.rs::run_cases_and_missing_input`, `crates/volar-dyn/tests/mode_save.rs::folder_files`, `crates/volar-cli/tests/replay.rs::mode_w_writes_and_asks_as_the_library` |
| System matrices from MODE | MODE's `S` and `SC` commands: " Run case  N...", `RUNCHK`, the run case's alpha, beta and rates set before `EXEC` (10 iterations), `SYSMAT`'s or `APPMAT`'s system as `SYSSHO` prints it, then the file prompt: a blank answer goes on, a name writes the same text (after `LOWRIT`'s question) and returns to the menu, a file that cannot be made prints "* File OPEN error" | `volar_dyn::modemenu::ModeSolver`, `volar_dyn::listing::sys_text` | `crates/volar-aero/tests/mode_s.rs::plane_s_and_sc_with_files`, `crates/volar-aero/tests/mode_s.rs::supra_all_cases_then_a_file_then_one_case`, `crates/volar-aero/tests/mode_s.rs::a_file_name_without_files_stops_the_replay`, `crates/volar-aero/tests/mode_s.rs::s_strips_the_file_name` |
| Well-posed check | `RUNCHK`: a run case whose variables share a constraint is skipped | `volar_dyn::runchk::run_check`, `volar_dyn::runchk::ill_posed_message` | `crates/volar-dyn/tests/runchk.rs::every_sample_run_case_passes`, `crates/volar-dyn/tests/runchk.rs::mode_skips_the_shared_case_as_avl_prints_it`, `crates/volar-dyn/tests/runchk.rs::fails_iff_an_index_repeats` |
| System matrices | `SYSMAT` (the `S` command): `A`, `B` and the residual `R` from the forces, their derivatives, the mass, inertia and apparent mass; `APPMAT` (`SC`): Etkin's decoupled approximation | `volar_dyn::sysmat::NSYS`, `volar_dyn::sysmat::SysInputs`, `volar_dyn::sysmat::StateSpace`, `volar_dyn::sysmat::sysmat`, `volar_dyn::sysmat::appmat`, `volar_dyn::autil::Mat3`, `volar_dyn::autil::Tensor3`, `volar_dyn::autil::m3inv`, `volar_dyn::autil::rateki3`, `volar_dyn::autil::rotens3` | `crates/volar-dyn/tests/sysmat_port.rs::sysmat_equals_avls_on_every_run_case`, `crates/volar-dyn/tests/sysmat_port.rs::appmat_equals_avls_on_every_run_case`, `crates/volar-dyn/tests/sysmat_port.rs::kinematic_rows_ignore_the_aerodynamics`, `crates/volar-dyn/tests/sysmat_port.rs::extra_derivatives_act_like_total_derivatives`, `crates/volar-dyn/tests/sysmat_port.rs::appmat_decouples_longitudinal_and_lateral` |
| Refusals | `SYSMAT` stops on a missing mass, inertia, speed or density and lists what is missing | `volar_dyn::sysmat::Missing`, `volar_dyn::sysmat::refusal_text` | `crates/volar-dyn/tests/sysmat_port.rs::missing_parameters_are_listed_in_avls_order`, `crates/volar-dyn/tests/sysmat_refusals.rs::refusals_byte_for_byte`, `crates/volar-dyn/tests/sysmat_refusals.rs::a_refused_case_prints_the_previous_matrices` |
| Matrix text | `SYSSHO`: the `S` and `SC` listings of `A` and `B` | `volar_dyn::listing::sys_text` | `crates/volar-dyn/tests/sys_text.rs::every_s_and_sc_text_byte_for_byte`, `crates/volar-dyn/tests/sys_text.rs::sign_changes_and_long_names` |
| Matrix text read back | MODE's `S` and `SC` text (and their files) read back to the control names, A and B, the `USGN` signs undone; refusals name the line | `volar_dyn::listing::read_sys_text`, `volar_dyn::listing::SysText`, `volar_dyn::listing::SysTextError` | `crates/volar-dyn/tests/sys_text_read.rs::every_reference_block_reads_back`, `crates/volar-dyn/tests/sys_text_read.rs::no_controls_and_long_exponents`, `crates/volar-dyn/tests/sys_text_read.rs::refusals_name_the_line`, `crates/volar-dyn/tests/sys_file_eigenvalues.rs::saved_systems_give_avls_eigenvalues` (a saved system's eigenvalues meet AVL's within the first-order bound of the 4-digit print) |
| Eigenvalues | `EIGSOL` with EISPACK's `RG`, dropping eigenvalues below `ETOL` (VOLAR uses `faer`'s eigensolver, after taking off the states that stand alone, as the position and the heading do, and scaling the others as `BALANC` does, T3139; without that step their zero eigenvalues, and a spiral mode as slow as 1e-4 1/s, come out with errors of 1e-5 to 1e-4 1/s) | `volar_dyn::eigen::eigenvalues`, `volar_dyn::eigen::Eigenvalue`, `volar_dyn::eigen::EigenError`, `volar_dyn::eigen::ETOL` | `crates/volar-dyn/tests/eigen_port.rs::eigenvalues_match_avls_eig_files`, `crates/volar-dyn/tests/eigen_props.rs::a_similarity_transform_keeps_them`, `crates/volar-dyn/tests/eigen_props.rs::scaling_scales_them`, `crates/volar-dyn/tests/eigen_props.rs::all_of_them_sum_to_the_trace`, `crates/volar-dyn/tests/eigen_props.rs::random_matrices_pairs_trace_determinant`, `crates/volar-dyn/tests/eigen_props.rs::random_matrices_similarity`, `crates/volar-dyn/tests/eigen_props.rs::a_dropped_pair_member_fails` |
| Eigenvectors | `EIGSOL`'s `EVEC` (VOLAR scales each to unit length) | `volar_dyn::eigen::eigenmodes`, `volar_dyn::eigen::Mode`, `volar_dyn::eigen::Complex` | `crates/volar-dyn/tests/eigen_vectors.rs::eigenvectors_of_every_sample_run_case`, `crates/volar-dyn/tests/eigen_vectors.rs::residual_catches_a_wrong_vector` |
| Mode order | The order of EISPACK `RG`'s `WR`, `WI` (the diagonal positions of its real Schur form after `BALANC`, `ELMHES` and the QR iteration), which MODE's `N` listing and `W` file follow; VOLAR ports the three routines (eigenvalues only) and puts `faer`'s modes in that order, bit for bit equal to AVL's EISPACK on 54 matrices (T1018) | `volar_dyn::eispack::rg_eigenvalues`, `volar_dyn::eispack::rg_order`, `volar_dyn::eigen::eigenmodes_rg_order` | `crates/volar-dyn/tests/eispack_rg.rs::eigenvalues_equal_eispack_bit_for_bit`, `crates/volar-dyn/tests/eispack_rg.rs::order_restores_rgs_order_from_any_permutation`, `crates/volar-dyn/tests/mode_list.rs::rg_order_is_avls_order`, `crates/volar-aero/tests/mode_w.rs::w_writes_and_asks_as_avl_does`; `volar modes --order eispack` lists the CLI's eigenvalues in this order (T1302): `crates/volar-cli/tests/modes_order.rs::eispack_order_equals_avls_mode_listing` |
| Mode listing | `EIGLST`: each mode's eigenvalue and vector as MODE prints them | `volar_dyn::listing::mode_list` | `crates/volar-dyn/tests/mode_list.rs::avls_numbers_reprint_byte_for_byte`, `crates/volar-dyn/tests/mode_list.rs::volars_vectors_equal_avls_up_to_scale` |
| Eigenvalue files | `EIGOUT` (`W`) writes them, `EIGINP` (`D`) reads a file back to overlay it | `volar_dyn::eigen::eig_file`, `volar_dyn::eigen::read_eig_file`, `volar_dyn::eigen::EigData`, `volar_dyn::eigen::EigFileError`, `volar_dyn::eigen::NRMAX`, `volar_dyn::eigen::pair_with_data`, `volar_dyn::eigen::Pairing` | `crates/volar-dyn/tests/eig_file.rs::every_eig_file_is_written_byte_for_byte`, `crates/volar-dyn/tests/eig_file.rs::header_only_and_title_cut_at_80_characters`, `crates/volar-dyn/tests/eig_file.rs::number_formats_of_g18_8`, `crates/volar-dyn/tests/eig_reader.rs::every_probe_file_reads_as_avl_reads_it`, `crates/volar-dyn/tests/eig_reader.rs::sample_files_round_trip`, `crates/volar-dyn/tests/eig_compare.rs::own_data_pairs_every_value_closely`, `crates/volar-dyn/tests/eig_compare.rs::other_data_pairs_by_nearest_value_and_reports_leftovers` |
| Mode names | Not in AVL: short period, phugoid, Dutch roll, roll and spiral, with frequency, damping ratio, period and time to half or double | `volar_dyn::names::ModeName`, `volar_dyn::names::ModeInfo`, `volar_dyn::names::mode_info`, `volar_dyn::names::mode_infos`, and their shapes for display: `volar_dyn::names::mode_shape`, `volar_dyn::names::ModeShape`, `volar_dyn::names::shape_scale` (`volar modes --shapes`, `crates/volar-cli/tests/modes_shapes.rs`, T3095), the Dutch roll's `volar_dyn::names::roll_sideslip_ratio`; pickers by eigenvector content where the names alone mislead (with profile drag): `volar_dyn::names::lateral_share`, `volar_dyn::names::dutch_roll`, `volar_dyn::names::roll_mode`, `volar_dyn::names::short_period`, `volar_dyn::names::phugoid`; the table for people `volar_dyn::listing::mode_summary`, `volar_dyn::listing::mode_summary_with_conditions` (with each eigenvalue's condition number) | `crates/volar-dyn/tests/mode_names.rs::every_level_run_case_has_the_five_classical_modes`, `crates/volar-dyn/tests/mode_names.rs::names_of_plane_b737_and_supra`, `crates/volar-dyn/tests/mode_names.rs::frequencies_damping_and_time_scales`, `crates/volar-dyn/tests/mode_names.rs::a_middle_oscillation_keeps_one_name`, `crates/volar-dyn/tests/mode_names.rs::halves_of_an_oscillation_are_named_alike`, `crates/volar-dyn/tests/mode_names.rs::the_halves_of_a_split_dutch_roll_keep_its_name`, `crates/volar-dyn/tests/mode_names.rs::a_name_changes_only_where_two_modes_met`, `crates/volar-dyn/tests/mode_shapes.rs::shapes_equal_avls_within_its_printed_digits`, `crates/volar-dyn/tests/mode_shapes.rs::references_follow_the_mode_names`, `crates/volar-dyn/tests/mode_shapes.rs::shapes_ignore_the_vectors_scale`, `crates/volar-dyn/tests/mode_summary.rs::snapshots_and_printed_numbers`, `crates/volar-dyn/tests/mode_summary.rs::real_and_complex_modes_line_up`, `crates/volar-dyn/tests/mode_summary.rs::condition_column_adds_to_the_summary`, `crates/volar-dyn/tests/roll_sideslip.rs::ratio_equals_the_free_motion_on_every_case`, `crates/volar-dyn/tests/mode_pickers.rs::pickers_agree_with_the_classical_names` |
| Mode approximations | Not in AVL: Etkin's closed forms of the five modes (short period from the `w`, `q` block, reduced phugoid, roll damping alone, spiral from the lateral polynomial, Dutch roll from the `v`, `r` block) | `volar_dyn::approx::mode_approximations` (`volar modes --closed-forms`, `crates/volar-cli/tests/modes_closed_forms.rs`, T3780), `volar_dyn::approx::Approximations`, `volar_dyn::approx::nearer_form_of`, `volar_dyn::approx::off_by`, `volar_dyn::approx::quadratic_roots`, `volar_dyn::approx::char_poly4`; each named mode's approximation `volar_dyn::approx::approximation_of` and the table `volar_dyn::approx::approximation_summary` | `crates/volar-dyn/tests/mode_approximations.rs::closed_forms_equal_their_blocks`, `crates/volar-dyn/tests/mode_approximations.rs::quadratic_roots_cover_every_kind`, `crates/volar-dyn/tests/mode_approximations.rs::approximations_against_the_full_modes`, `crates/volar-dyn/tests/approximation_summary.rs::snapshots_and_printed_numbers`, `crates/volar-dyn/tests/approximation_summary.rs::a_pair_takes_its_nearest_root` |
| Handling qualities | Not in AVL: MIL-F-8785C levels of each named mode for a flight-phase category and aircraft class, and of the short period's frequency (CAP bands and floors of figures 1 to 3) paired with its damping | `volar_dyn::hq::Category`, `volar_dyn::hq::AircraftClass`, `volar_dyn::hq::Level`, `volar_dyn::hq::short_period_level`, `volar_dyn::hq::short_period_frequency_level`, `volar_dyn::hq::short_period_pair_level`, `volar_dyn::hq::short_period_pair` (the frequency and damping ratio of the pair, two real roots as one motion), `volar_dyn::hq::mode_pair` (the same of a mode by its name: T3370, a Dutch roll too), `volar_dyn::hq::phugoid_level`, `volar_dyn::hq::dutch_roll_level`, `volar_dyn::hq::dutch_roll_ratio_level`, `volar_dyn::hq::omega2_phi_beta`, `volar_dyn::hq::dutch_roll_product_rise`, `volar_dyn::hq::roll_level`, `volar_dyn::hq::spiral_level`, `volar_dyn::hq::roll_spiral_level`, `volar_dyn::hq::mode_level`, `volar_dyn::hq::requirement` | `crates/volar-dyn/tests/handling_levels.rs::short_period_limits`, `crates/volar-dyn/tests/handling_levels.rs::phugoid_limits`, `crates/volar-dyn/tests/handling_levels.rs::dutch_roll_limits`, `crates/volar-dyn/tests/handling_levels.rs::roll_limits`, `crates/volar-dyn/tests/handling_levels.rs::spiral_limits`, `crates/volar-dyn/tests/handling_levels.rs::sample_ratings_snapshot`, `crates/volar-dyn/tests/handling_levels.rs::class_three_dutch_roll_damping_is_capped_at_0_7`, `crates/volar-dyn/tests/handling_levels.rs::a_large_roll_to_sideslip_ratio_raises_the_dutch_roll_product`, `crates/volar-dyn/tests/handling_levels.rs::samples_over_twenty`, `crates/volar-dyn/tests/handling_levels.rs::requirement_names`, `crates/volar-dyn/tests/cap_levels.rs::cap_bands`, `crates/volar-dyn/tests/cap_levels.rs::two_real_roots_are_one_short_period`, `crates/volar-dyn/tests/cap_levels.rs::a_real_pair_keeps_its_product_and_sum`, `crates/volar-dyn/tests/cap_levels.rs::frequency_and_n_alpha_floors`, `crates/volar-dyn/tests/cap_levels.rs::the_pair_is_the_worse_of_frequency_and_damping`, `crates/volar-dyn/tests/cap_levels.rs::plane_is_rated` |
| Control anticipation | Not in AVL: lift and lift slope of a system's state, load factor per angle of attack and the control anticipation parameter (MIL-F-8785C 3.2.2.2.1) from the short period | `volar_dyn::hq::lift_and_slope`, `volar_dyn::hq::load_factor_per_alpha`, `volar_dyn::hq::control_anticipation` | `crates/volar-dyn/tests/cap.rs::cap_and_n_alpha_of_the_level_cases` |
| Left eigenvectors | Not in AVL: `w^H A = lambda w^H`, scaled so `w^H v = 1`, and each state's participation in each mode | `volar_dyn::eigen::left_modes`, `volar_dyn::eigen::LeftMode`; each control's excitation of each mode `volar_dyn::eigen::control_participation` | `crates/volar-dyn/tests/left_modes.rs::left_eigenvectors_of_every_sample_run_case`, `crates/volar-dyn/tests/left_modes.rs::a_diagonal_system_has_unit_participation_on_its_own_state`, `crates/volar-dyn/tests/left_modes.rs::a_rotation_pair_has_conjugate_left_vectors`, `crates/volar-dyn/tests/left_modes.rs::random_matrices_left_vectors`, `crates/volar-dyn/tests/control_participation.rs::modal_coordinates_of_b`, `crates/volar-dyn/tests/control_participation.rs::plane_controls_split_by_motion` |
| Eigenvalue condition numbers | Not in AVL: the norm of each mode's left eigenvector (`w^H v = 1` for a unit right eigenvector `v`), the first-order bound on how far its eigenvalue moves per unit 2-norm change of A | `volar_dyn::eigen::condition_numbers` | `crates/volar-dyn/tests/condition_numbers.rs::numbers_bound_the_eigenvalue_moves`, `crates/volar-dyn/tests/condition_numbers.rs::numbers_bound_the_moves_of_approximate_systems` |
| Eigenvalue derivatives per entry of A | Not in AVL: `d lambda / d A_ij = conj(w_i) v_j` for each mode, a 12x12 table | `volar_dyn::eigen::entry_sensitivities` | `crates/volar-dyn/tests/entry_sensitivities.rs::entries_match_central_differences`, `crates/volar-dyn/tests/entry_sensitivities.rs::entries_sum_to_eigenvalue_change`, `crates/volar-dyn/tests/entry_sensitivities.rs::entries_give_the_sensitivity_table` |
| Sensitivities | Not in AVL: the first-order change `w^H dA v` of an eigenvalue when a stability derivative moves | `volar_dyn::eigen::eigenvalue_change`, and for all 36 force and moment derivatives `volar_dyn::eigen::sensitivity_table`, `volar_dyn::eigen::Derivative`; damping-ratio and natural-frequency changes `volar_dyn::eigen::damping_change`, `volar_dyn::eigen::DampingChange`, `volar_dyn::eigen::RealMode`, `volar_dyn::sysmat::derivative_pattern` (A's change per unit derivative, built directly), its three entries `volar_dyn::sysmat::derivative_entries` (`volar_dyn::sysmat::PatternEntries`), and the table from them `volar_dyn::eigen::sparse_sensitivity_table`; its damping-ratio and natural-frequency changes `volar_dyn::eigen::damping_table`; a mode's leading derivatives `volar_dyn::eigen::top_sensitivities`; changes per unit of mass and principal inertia `volar_dyn::eigen::mass_sensitivities`, `volar_dyn::eigen::MassParameter`; a control's modal coordinate per unit of its derivative `volar_dyn::eigen::control_sensitivity` (B's column change `volar_dyn::sysmat::control_entries`); a text report of each mode's leading derivatives `volar_dyn::listing::sensitivity_report` (`volar_dyn::listing::sensitivity_report_pairs` lists each conjugate pair once); the table as CSV `volar_dyn::listing::sensitivity_csv` (`volar_dyn::listing::SENSITIVITY_CSV_HEADER`), read back by `volar_dyn::listing::read_sensitivity_csv` (`volar_dyn::listing::SensitivityRow`, `volar_dyn::listing::SensitivityCsvError`); tables for a list of states `volar_dyn::eigen::sensitivity_sweep` (`volar_dyn::eigen::SweepSensitivities`, `volar_dyn::eigen::SensitivitySweepError`), its modes followed from state to state `volar_dyn::eigen::track_modes` (`volar_dyn::eigen::ModeCountChanged`; a conjugate pair stays together, also where it splits into two real modes), and their tables along the tracks as CSV `volar_dyn::listing::sweep_sensitivity_csv` (`volar_dyn::listing::SWEEP_SENSITIVITY_CSV_HEADER`), read back by `volar_dyn::listing::read_sweep_sensitivity_csv` (`volar_dyn::listing::SweepSensitivityRow`); the tracks' stability crossings `volar_dyn::eigen::crossings` (`volar_dyn::eigen::Crossing`), refined by `volar_dyn::eigen::refine_crossing` (`volar_dyn::eigen::RefinedCrossing`, `volar_dyn::eigen::NoCrossing`), and in one call for a derivative's scale `volar_dyn::eigen::stability_margin` (`volar_dyn::eigen::stability_margin_until_drop` stops where the mode count changes and is not back later in the range, T3152; `volar_dyn::eigen::mass_margin` scales the mass or a principal inertia instead; `volar_dyn::eigen::cg_margin` moves the CG aft, trimmed back by a couple, through `volar_dyn::sysmat::SysInputs::with_cg_moved` and `volar_dyn::sysmat::SysInputs::with_moments_held`: plane and b737 turn unstable within 0.00025 chord of AVL's `Xnp`; `volar modes --cg-margin`, T2817) (`volar_dyn::eigen::StabilityMargin`, `volar_dyn::eigen::MarginError`), for all 36 derivatives as text `volar_dyn::listing::margin_table` (`volar modes --margins FROM,TO`, T3126, at the scales of `volar_dyn::listing::margin_scales`) or rows `volar_dyn::listing::margin_rows`, with the mass and the principal inertias after them (`volar_dyn::listing::MARGIN_MASSES`), which `volar_dyn::listing::margin_csv` writes as CSV (`volar_dyn::listing::MARGIN_CSV_HEADER`), read back by `volar_dyn::listing::read_margin_csv` (`volar_dyn::listing::MarginRow`) | `crates/volar-dyn/tests/mode_sensitivity.rs::eigenvalue_change_equals_central_differences`, `crates/volar-dyn/tests/mode_sensitivity.rs::exact_changes_of_similar_diagonal_families`, `crates/volar-dyn/tests/sensitivity_table.rs::entries_equal_single_derivative_changes`, `crates/volar-dyn/tests/sensitivity_table.rs::names_and_order`, `crates/volar-dyn/tests/sensitivity_table.rs::plane_table_snapshot`, `crates/volar-dyn/tests/damping_sensitivity.rs::plane_against_central_differences`, `crates/volar-dyn/tests/damping_sensitivity.rs::closed_forms_on_exact_changes`, `crates/volar-dyn/tests/damping_sensitivity.rs::real_modes_are_refused`, `crates/volar-dyn/tests/derivative_pattern.rs::patterns_equal_sysmat_differences`, `crates/volar-dyn/tests/derivative_pattern.rs::refusals_are_sysmats`, `crates/volar-dyn/tests/derivative_pattern.rs::patterns_are_faster_than_sysmat_differences`, `crates/volar-dyn/tests/sparse_sensitivity.rs::sparse_table_equals_the_dense_one`, `crates/volar-dyn/tests/sparse_sensitivity.rs::entries_are_the_patterns`, `crates/volar-dyn/tests/sparse_sensitivity.rs::refusals_are_sysmats`, `crates/volar-dyn/tests/sparse_sensitivity.rs::sparse_table_is_faster`, `crates/volar-dyn/tests/damping_table.rs::entries_are_damping_changes_of_the_dense_table`, `crates/volar-dyn/tests/damping_table.rs::plane_damping_snapshot`, `crates/volar-dyn/tests/top_sensitivities.rs::plane_leaders`, `crates/volar-dyn/tests/top_sensitivities.rs::lists_equal_full_sorts`, `crates/volar-dyn/tests/top_sensitivities.rs::ties_keep_table_order`, `crates/volar-dyn/tests/mass_sensitivity.rs::changes_equal_eigenvalue_differences`, `crates/volar-dyn/tests/mass_sensitivity.rs::refusals_are_sysmats`, `crates/volar-dyn/tests/control_sensitivity.rs::entries_equal_sysmat_differences`, `crates/volar-dyn/tests/control_sensitivity.rs::refusals_are_sysmats`, `crates/volar-dyn/tests/sensitivity_report.rs::reports_read_back_and_match_snapshots`, `crates/volar-dyn/tests/sensitivity_report.rs::no_rows_and_no_modes`, `crates/volar-dyn/tests/sensitivity_report.rs::pairs_once`, `crates/volar-dyn/tests/sensitivity_csv.rs::csv_reads_back_exactly`, `crates/volar-dyn/tests/sensitivity_csv.rs::refusals_name_the_line`, `crates/volar-dyn/tests/sensitivity_sweep.rs::sweep_equals_single_states`, `crates/volar-dyn/tests/sensitivity_sweep.rs::a_refused_state_stops_the_sweep`, `crates/volar-dyn/tests/sensitivity_sweep.rs::a_nan_derivative_gives_the_eigen_error`, `crates/volar-dyn/tests/track_modes.rs::names_stay_on_their_tracks`, `crates/volar-dyn/tests/track_modes.rs::a_shuffled_state_is_put_back`, `crates/volar-dyn/tests/track_modes.rs::counts_must_stay`, `crates/volar-dyn/tests/track_modes.rs::the_real_roots_of_a_split_leave_from_the_pair`, `crates/volar-dyn/tests/track_modes.rs::a_pair_stays_together`, `crates/volar-dyn/tests/track_modes.rs::pairs_and_real_modes_by_hand`, `crates/volar-dyn/tests/sweep_sensitivity_csv.rs::csv_reads_back_along_the_tracks`, `crates/volar-dyn/tests/sweep_sensitivity_csv.rs::refusals_name_the_line`, `crates/volar-dyn/tests/crossings.rs::b737_pair_turns_stable_once`, `crates/volar-dyn/tests/crossings.rs::interpolation_and_direction`, `crates/volar-dyn/tests/refine_crossing.rs::refined_parameter_equals_bisection`, `crates/volar-dyn/tests/refine_crossing.rs::a_bracket_without_crossing_is_refused`, `crates/volar-dyn/tests/stability_margin.rs::margin_equals_the_hand_chain`, `crates/volar-dyn/tests/stability_margin.rs::no_crossing_gives_none`, `crates/volar-dyn/tests/stability_margin.rs::refusals_name_the_state`, `crates/volar-dyn/tests/margin_table.rs::rows_are_margins`, `crates/volar-dyn/tests/margin_names.rs::the_name_is_that_of_the_mode_that_crosses`, `crates/volar-dyn/tests/margin_table.rs::refusals_pass_through`, `crates/volar-dyn/tests/margin_until_drop.rs::cut_at_the_dropped_mode`, `crates/volar-dyn/tests/margin_until_drop.rs::no_drop_no_change`, `crates/volar-dyn/tests/margin_csv.rs::csv_reads_back_exactly`, `crates/volar-dyn/tests/margin_csv.rs::refusals_name_the_line`, `crates/volar-dyn/tests/mass_margin.rs::plane_equals_the_hand_chain`, `crates/volar-dyn/tests/mass_margin.rs::b737_has_none_and_zero_is_refused`, `crates/volar-cli/tests/cg_margin.rs::a_moved_cg_equals_a_solve_about_it`, `crates/volar-cli/tests/cg_margin.rs::a_moved_cg_of_a_turning_airplane`, `crates/volar-cli/tests/cg_margin.rs::margins_are_the_first_change_and_near_avls_neutral_point` |
| Root locus | Not in AVL: the eigenvalues over a sweep of one run-case parameter, each mode followed from row to row | `volar_dyn::locus::root_locus`, `volar_dyn::locus::level_speed_locus` (speed and density together, lift equal to weight), `volar_dyn::locus::level_density`, `volar_dyn::locus::mass_locus` (mass and inertias together), `volar_dyn::locus::inputs_locus` (rows from systems the caller builds, such as the CG sweep, which trims each row again), `volar_dyn::locus::inputs_locus_with` (each row's system from a builder, such as APPMAT's), `volar_dyn::locus::systems_locus` (systems built already: `volar locus --cg`, T3287), the rows of the level-flight and mass sweeps `volar_dyn::locus::level_speed_inputs` and `volar_dyn::locus::mass_inputs`, the locus over a damper's gain `volar_dyn::locus::gain_locus` (T3174, `volar locus --loop`), with a washout filter in the loop `volar_dyn::locus::washed_gain_locus`, whose filter's own mode `volar_dyn::washout::WashedLoop` finds and a row's system is a `volar_dyn::washout::RowSystem` (T3343), with a servo's lag `volar_dyn::locus::lagged_gain_locus`, whose own modes `volar_dyn::washout::LaggedLoop` gives as `volar_dyn::washout::OwnRoots` (T3362) and whose names stay in their columns over a meeting with another mode (T3785), `volar_dyn::locus::LocusRow`, `volar_dyn::locus::LocusError`, `volar_dyn::locus::locus_table`; where a mode turns unstable or stable along a sweep `volar_dyn::locus::locus_crossings`, `volar_dyn::locus::LocusCrossing` and `volar_dyn::locus::crossings_text` (T3292, `volar locus --crossings`), where an oscillation parts into two real modes or two join `volar_dyn::meetings::locus_meetings`, `volar_dyn::meetings::LocusMeeting` and `volar_dyn::meetings::meetings_text` (T3164, the same option), and where it changes its flying-qualities level `volar_dyn::locus_levels::level_changes` and `volar_dyn::locus_levels::LevelChange` (T3338, with `--levels` too); the rows of a one-parameter sweep `volar_dyn::locus::sweep_inputs` and their named modes `volar_dyn::locus::sweep_mode_table` | `crates/volar-dyn/tests/root_locus.rs::one_point_sweeps_equal_eigenvalues_bit_for_bit`, `crates/volar-dyn/tests/root_locus.rs::rows_follow_the_sweep_and_hold_their_eigenvalues`, `crates/volar-dyn/tests/root_locus.rs::plane_modes_are_followed_without_swaps`, `crates/volar-dyn/tests/root_locus.rs::a_refused_row_stops_the_sweep`, `crates/volar-dyn/tests/root_locus.rs::plane_velocity_table_snapshot`, `crates/volar-dyn/tests/root_locus.rs::gain_locus_holds_the_closed_loop`, `crates/volar-dyn/tests/washed_locus.rs::rows_hold_the_washed_loops_eigenvalues`, `crates/volar-dyn/tests/washed_locus.rs::a_filter_that_meets_a_mode`, `crates/volar-dyn/tests/washed_locus.rs::without_a_gain_the_airplane_keeps_its_modes`, `crates/volar-dyn/tests/washed_locus.rs::an_endless_filter_is_the_plain_loop`, `crates/volar-dyn/tests/washed_locus.rs::the_filter_is_where_small_steps_lead`, `crates/volar-dyn/tests/washed_locus.rs::a_spiral_beside_a_slow_filter_stays_the_spiral`, `crates/volar-dyn/tests/lagged_locus.rs::rows_hold_the_lagged_loops_eigenvalues`, `crates/volar-dyn/tests/lagged_locus.rs::a_filter_and_a_servo_that_meet`, `crates/volar-dyn/tests/lagged_locus.rs::without_a_gain_the_airplane_keeps_its_modes`, `crates/volar-dyn/tests/lagged_locus.rs::a_servo_without_a_lag_is_the_washed_loop`, `crates/volar-dyn/tests/lagged_locus.rs::the_filter_and_the_servo_are_where_small_steps_lead`, `crates/volar-dyn/tests/lagged_locus.rs::a_roll_that_meets_the_servo_stays_the_roll`, `crates/volar-dyn/tests/lagged_locus.rs::a_servo_turns_a_bank_hold_unstable`, `crates/volar-dyn/tests/lagged_locus.rs::a_mode_that_the_loop_does_not_move_keeps_its_name`, `crates/volar-dyn/tests/lagged_locus.rs::a_mode_that_the_loop_hardly_moves_is_passed_too`, `crates/volar-dyn/tests/level_speed_locus.rs::plane_in_level_flight_over_ten_speeds`, `crates/volar-dyn/tests/level_speed_locus.rs::no_lift_is_refused`, `crates/volar-dyn/tests/mass_locus.rs::rows_are_the_scaled_systems_on_every_sample`, `crates/volar-dyn/tests/mass_locus.rs::plane_keeps_its_phugoid_and_spiral`, `crates/volar-dyn/tests/mass_locus.rs::a_zero_mass_is_refused`, `crates/volar-aero/tests/cg_locus.rs::cg_locus_of_plane`, `crates/volar-dyn/tests/sweep_mode_table.rs::plane_speed_sweep`, `crates/volar-dyn/tests/sweep_mode_table.rs::a_refused_row_stops_the_table`, `crates/volar-dyn/tests/locus_builder.rs::sysmat_builder_and_row_helpers_equal_the_old_entries`, `crates/volar-dyn/tests/locus_builder.rs::appmat_rows_hold_appmat_eigenvalues`, `crates/volar-dyn/tests/locus_builder.rs::a_refused_appmat_row_stops_the_locus`, `crates/volar-cli/tests/locus_crossings.rs::a_mode_is_on_the_axis_at_every_crossing`, `crates/volar-cli/tests/locus_crossings.rs::known_crossings_are_found`, `crates/volar-cli/tests/level_changes.rs::a_change_separates_two_levels`, `crates/volar-cli/tests/level_changes.rs::known_changes_are_found`, `crates/volar-cli/tests/locus_cg.rs::each_row_is_the_modes_of_a_run_file_with_its_place` |
| Time responses | Not in AVL (MODE only animates the modes): step, doublet, free and sampled (zero-order and first-order hold) responses from the matrix exponential | `volar_dyn::response::expm`, `volar_dyn::response::step_response`, `volar_dyn::response::doublet_response`, `volar_dyn::response::Damper` (either, or a gust, with a damper at work, its control with a servo's lag or without: `volar_dyn::response::DampedResponse`), `volar_dyn::response::initial_response`, `volar_dyn::response::mode_initial_state` (a state that excites one mode alone), `volar_dyn::response::discretize`, `volar_dyn::response::sampled_response`, `volar_dyn::response::input_response` (first-order hold), `volar_dyn::response::InputError`, `volar_dyn::response::gust_inputs`, `volar_dyn::response::gust_response` (the air moving: the force and moment rows see the relative velocity), and as CSV for plotting `volar_dyn::response::response_csv`, `volar_dyn::response::response_csv_degrees`, `volar_dyn::response::read_response_csv_any`, `volar_dyn::response::CSV_HEADER_DEG`, `volar_dyn::response::ANGLE_STATES`, `volar_dyn::response::AngleUnit`, `volar_dyn::response::UnitHistory`, `volar_dyn::response::read_response_csv`, `volar_dyn::response::CSV_HEADER`, `volar_dyn::response::CsvError`; step metrics (peak, overshoot, 5 % settling) `volar_dyn::response::step_metrics`, `volar_dyn::response::StepMetrics` | `crates/volar-dyn/tests/step_response.rs::first_order_lag`, `crates/volar-dyn/tests/step_response.rs::undamped_oscillator`, `crates/volar-dyn/tests/step_response.rs::pure_integrator_and_zero_time`, `crates/volar-dyn/tests/step_response.rs::expm_closed_forms`, `crates/volar-dyn/tests/step_response.rs::semigroup_on_every_sample_system`, `crates/volar-dyn/tests/step_response.rs::expm_inverse_and_square`, `crates/volar-dyn/tests/doublet_response.rs::first_order_lag_doublet_and_release`, `crates/volar-dyn/tests/lagged_loop.rs::the_answer_is_the_plain_airplane_with_its_control_moved`, `crates/volar-dyn/tests/damped_response.rs::it_is_the_plain_airplane_with_its_control_moved`, `crates/volar-dyn/tests/damped_response.rs::it_is_the_closed_system`, `crates/volar-dyn/tests/damped_response.rs::a_gain_of_zero_is_the_airplane_alone`, `crates/volar-dyn/tests/damped_response.rs::one_state_by_hand`, `crates/volar-dyn/tests/damped_response.rs::the_filter_needs_a_time_above_zero`, `crates/volar-dyn/tests/doublet_response.rs::superposition_on_every_sample_system`, `crates/volar-dyn/tests/sampled_response.rs::held_step_and_doublet_on_every_sample_system`, `crates/volar-dyn/tests/sampled_response.rs::first_order_lag_samples`, `crates/volar-dyn/tests/response_check.rs::plane_responses_agree_three_ways`, `crates/volar-dyn/tests/gust_response.rs::gust_columns_and_the_relative_wind_identity`, `crates/volar-dyn/tests/response_csv.rs::header_follows_avls_state_order`, `crates/volar-dyn/tests/response_csv.rs::plane_step_response_round_trips`, `crates/volar-dyn/tests/response_csv.rs::broken_files_name_the_place`, `crates/volar-dyn/tests/response_csv.rs::any_numbers_round_trip`, `crates/volar-dyn/tests/step_metrics.rs::second_order_closed_forms`, `crates/volar-dyn/tests/step_metrics.rs::first_order_lag`, `crates/volar-dyn/tests/step_metrics.rs::plane_elevator_step`, `crates/volar-dyn/tests/input_response.rs::ramp_into_first_order_states_equals_the_closed_form`, `crates/volar-dyn/tests/input_response.rs::constant_history_equals_the_step_response_on_every_sample_system`, `crates/volar-dyn/tests/input_response.rs::ramp_on_every_sample_system_equals_one_exponential`, `crates/volar-dyn/tests/input_response.rs::refusals_have_exact_messages`, `crates/volar-dyn/tests/pure_mode.rs::every_plane_mode_stays_pure`, `crates/volar-dyn/tests/response_units.rs::degree_header_marks_exactly_the_angle_columns`, `crates/volar-dyn/tests/response_units.rs::both_forms_round_trip`, `crates/volar-dyn/tests/response_units.rs::a_known_value_in_degrees`, `crates/volar-dyn/tests/response_units.rs::refusals_name_the_line` |
| Frequency responses | Not in AVL: `(i w I - A)^-1 B` per state and control | `volar_dyn::response::frequency_response`, and Bode tables `volar_dyn::response::bode`, `volar_dyn::response::BodePoint`, `volar_dyn::response::log_frequencies`, `volar_dyn::response::decibels`; each state's largest gain and its bandwidth, found between the frequencies `volar_dyn::response::bode_summary`, `volar_dyn::response::BodeSummary` (T3075; a state that only rounding moves, `volar_dyn::response::STILL`, gets neither, T3080); the gain and phase margins of a loop that feeds a state back to a control `volar_dyn::response::loop_margins`, `volar_dyn::response::LoopMargins`, `volar_dyn::response::GainMargin`, `volar_dyn::response::PhaseMargin` (T3081), and the airplane with that loop closed `volar_dyn::response::closed_loop`, whose `volar_dyn::eigen::least_damped` mode among those that the loop moves says whether it is stable, `volar_dyn::response::closed_loop_mode` (`volar_dyn::response::OUTSIDE`; T3170), and with a washout filter `T s / (T s + 1)` in it `volar_dyn::response::washed_loop` (`volar_dyn::response::NWASHED` states, the filter's the last; T3341; with a servo's lag `1 / (S s + 1)` too `volar_dyn::response::lagged_loop`, `volar_dyn::response::NLAGGED` states; T3360, its margins `volar_dyn::response::lagged_loop_margins` and least damped mode `volar_dyn::response::lagged_loop_mode`; T3361), whose margins are `volar_dyn::response::washed_loop_margins` and least damped mode `volar_dyn::response::washed_loop_mode` (T3345); the command line's `volar bode` (T3054; `--summary`) | `crates/volar-dyn/tests/frequency_response.rs::first_order_lag`, `crates/volar-dyn/tests/frequency_response.rs::residual_and_modal_sum_on_every_sample_system`, `crates/volar-dyn/tests/frequency_response.rs::static_gain_of_nonsingular_matrices`, `crates/volar-dyn/tests/bode.rs::first_order_lag_corner`, `crates/volar-dyn/tests/bode.rs::log_spacing`, `crates/volar-dyn/tests/bode.rs::every_sample_pair_is_unwrapped`, `crates/volar-dyn/tests/bode.rs::a_lags_summary`, `crates/volar-dyn/tests/bode.rs::a_pairs_summary`, `crates/volar-dyn/tests/bode.rs::every_sample_pairs_summary`, `crates/volar-dyn/tests/bode.rs::margins_of_three_lags`, `crates/volar-dyn/tests/bode.rs::a_pairs_peak_passes_one_twice`, `crates/volar-dyn/tests/bode.rs::margins_of_every_sample`, `crates/volar-dyn/tests/washed_loop.rs::the_eigenvalues_are_the_zeros_of_the_determinant`, `crates/volar-dyn/tests/lagged_loop.rs::the_eigenvalues_are_the_zeros_of_the_determinant`, `crates/volar-dyn/tests/lagged_loop.rs::a_fast_servo_is_the_loop_without_one`, `crates/volar-dyn/tests/lagged_loop.rs::one_state_by_hand`, `crates/volar-dyn/tests/lagged_loop.rs::margins_with_the_servo`, `crates/volar-dyn/tests/lagged_loop.rs::a_margin_by_hand`, `crates/volar-dyn/tests/lagged_loop.rs::the_least_damped_mode_with_the_servo`, `crates/volar-dyn/tests/lagged_loop.rs::the_servo_needs_a_time_above_zero`, `crates/volar-dyn/tests/washed_loop.rs::the_ends_are_the_plain_loop_and_no_loop`, `crates/volar-dyn/tests/washed_loop.rs::a_lasting_state_goes_through`, `crates/volar-dyn/tests/washed_loop.rs::a_time_constant_must_be_above_zero`, `crates/volar-dyn/tests/washed_loop.rs::margins_with_the_filter`, `crates/volar-dyn/tests/washed_loop.rs::a_margin_by_hand`, `crates/volar-dyn/tests/washed_loop.rs::the_least_damped_mode_with_the_filter`, `crates/volar-cli/tests/bode.rs::rows_are_the_librarys_table` |
| Rate terms | Not in AVL (improvement plan A6): alpha-dot and beta-dot forces from the wake lag (`volar_aero::lag::rate_terms`) in the equations of motion, `x' = A x + B d + E x'` solved as `(I - E)^-1`; zero terms give SYSMAT's system bit for bit | `volar_dyn::lagterms::RateTerms`, `volar_dyn::lagterms::rate_matrix`, `volar_dyn::lagterms::with_rate_terms`, `volar_dyn::lagterms::SingularRateTerms` | `crates/volar-aero/tests/rate_terms_sysmat.rs::zero_rate_terms_leave_sysmat_bit_for_bit`, `crates/volar-aero/tests/rate_terms_sysmat.rs::rate_terms_sit_in_the_speed_columns_only`, `crates/volar-aero/tests/rate_terms_sysmat.rs::short_period_damping_rises_as_the_first_order_estimate` |
| Rate terms in MODE | Not in AVL: OPER's `O` menu item `RT` (off by default, `volar_aero::options::OperOptions` field `rate_terms`) makes MODE's `N` and `C` list the system with the rate terms, after one VOLAR line (`volar_aero::modesolve::RATE_TERMS_NOTE`), and `S` and `SC` print its matrices (T1294); item `AD` makes OPER's `ST` end with the alpha-dot derivatives (`volar_aero::operx::alpha_dot_listing`); item `PO` makes the trims and the system take the side file's section polars (T1092, `crates/volar-aero/tests/oper_polars.rs`) | `volar_dyn::lagterms::with_rate_terms` | `crates/volar-aero/tests/mode_rate_terms.rs::off_is_mode_as_today`, `crates/volar-aero/tests/mode_rate_terms.rs::on_n_and_c_list_the_system_with_rate_terms`, `crates/volar-aero/tests/mode_rate_terms.rs::on_s_and_sc_print_the_system_with_rate_terms`, `crates/volar-aero/tests/mode_rate_terms.rs::the_switch_in_the_options_menu`, `crates/volar-aero/tests/oper_alpha_dot.rs::the_block_equals_the_librarys_derivatives` |

The wake lag is measured in x by default, as in Etkin's tail-lag model. `volar_aero::lag::alpha_dot_derivatives_along` measures it along the freestream at the state's angle of attack instead (`volar_aero::lag::lag_distances_along`; `volar_aero::lag::alpha_dot_derivatives_with` takes any lag pairs). At alpha 0 the two agree bit for bit; on plane, Cm per alpha-hat moves from -7.1877 to -7.2269 at 5 degrees and from -7.0147 to -7.0376 at 10 degrees (0.5 % and 0.3 %): the projection adds the wing-to-tail z offset's share to each lag (`crates/volar-aero/tests/alpha_dot_along.rs`). `volar_aero::lag::beta_dot_derivatives_along` does the same for beta-dot along the full freestream direction, sideslip included (`volar_aero::lag::lag_distances_toward`, `volar_aero::lag::beta_dot_derivatives_with`); plane's Cn per beta-hat at 5 degrees moves from -0.000430 to -0.000434 (`crates/volar-aero/tests/beta_dot_along.rs`).

The lag pairs come from `COMPONENT`: a surface lags behind every surface of another component ahead of it. A model that puts every surface in one component, like b737, gets no pair and no alpha-dot terms. `volar check b737.avl` says so and gives the pairs to name (`volar_geom::mesh::Mesh::unlagged_pairs`: each surface that starts behind another, with the widest one ahead of it; T2761). `volar_aero::lag::lag_distances_named` (VOLAR's own option) pairs surfaces by name instead, a surface's `YDUPLICATE` image included, and `volar_aero::lag::lag_distances_between` by index; pass the pairs to `alpha_dot_derivatives_with`. On the command line, `volar derivs --alpha-dot --lag-pairs Wing:Stab,Wing:Fin` does the same, and `volar modes --rate-terms --lag-pairs Wing:Stab,Wing:Fin` builds the modes from those pairs' rate terms (`volar response` and `volar locus` take the same option) (b737's short-period damping ratio goes from 0.384 to 0.430; `crates/volar-cli/tests/modes_lag_pairs.rs`). With Wing -> Stab and Wing -> Fin, b737's Cm per alpha-hat is -20.09. Etkin's tail-lag estimate from b737's own lattice is -12.81: the in-situ stabilizer slope, the downwash gradient 0.153, and the 53.2 ft lag from the wing's quarter chord to the stabilizer's. VOLAR gives that same value when every lag is set to 53.2 ft. With each vortex's own lag the weighted lag of the stabilizer's wash is 89.1 ft, because the swept wing's inboard vortices sit far ahead (`crates/volar-aero/tests/lag_named_pairs.rs`).

The terms need a fine mesh when the tail lies near the wing's wake, because of the vortex cores (`CORE`, by default twice the strip width). With the tail 0.3 chords above the wake, Cm per alpha-hat is 21 %, 17 % and 5 % too large on three meshes, each twice as fine as the one before; with `CORE 0 0` (line vortices) the coarsest mesh is within 0.3 % (`crates/volar-aero/tests/alpha_dot_near_wake.rs`). `volar check` names a surface that another's wake passes inside its cores, how near, and the strip width or `CORE` line that keeps them apart (`volar_geom::mesh::Mesh::wake_cores`; T2675). It matters without the rate terms too: AVL's `vanilla.avl` has its tail 0.09 from the wing's wake, whose cores there have a radius of up to 1.06, and without cores (`CORE` 0 0 1) the neutral point of its first run case moves aft by 8.5 % of `Cref`. Of AVL's samples with the note, `supergee.avl` and vanilla's variants move by 5 to 8 % too, and the others by 0.4 to 1.5 %. One chord above the wake the default cores do no harm (`crates/volar-aero/tests/alpha_dot_convergence.rs`). `volar modes`, `response`, `bode` and `locus` say on stderr when the cores move the neutral point by 2 % of `Cref` or more (T3755): the short period stands on the same slope.

Beta-dot on the samples with a fin, the wing's surfaces paired with the fin by name: Cn per beta-hat is 3 % (plane), 11 % (b737) and 8 % (supra) above the fin-lag estimate from the same lattice, the fin's yawing moment times the wing's sidewash per unit sideslip (1.7 %, 1.9 % and 2.1 %) times one lag between the mean quarter chords. It adds 1.3 % to 2.2 % to the airplane's yaw damping (`crates/volar-aero/tests/beta_dot_samples.rs`).

On the Dutch roll of the same samples (run case 1, trimmed) these beta-dot terms raise the damping by 1.2 % (plane), 1.4 % (b737) and 1.0 % (supra) of its own size: the damping ratio goes from 0.1231 to 0.1245, 0.1542 to 0.1564 and 0.3932 to 0.3976. The one-line estimate `Δσ = Cn_β̇ q S b² / (4 V Izz)`, which only lets the airplane yaw against its sideslip, is 0.06 % under, 7.0 % over and 3.1 % over the change; the air's apparent yaw inertia explains the b737's gap (`crates/volar-aero/tests/dutch_roll_beta_dot.rs`, T2674).

`volar modes --rate-terms --table` lists under its modes what the terms moved: each mode's real part and damping ratio without and with them (T2753; `without_rate_terms` with `--json`). For plane's run case 1:

```text
   rate terms    real before       after  damping before     after
   roll            -1.2903e1   -1.2902e1               -         -
   short period    -7.0556e0   -7.4629e0          0.7233    0.7698
   Dutch roll     -2.4925e-1  -2.5222e-1          0.1231    0.1245
   phugoid        -6.4809e-3  -7.7919e-3          0.0124    0.0150
   spiral          1.7024e-2   1.7025e-2               -         -
```

Where they turn an oscillation into two real roots, as the short period of supra's faster run cases, each root stands beside the oscillation it came from, with `-` for its damping ratio. A mode that only has its name with them, as bd's spiral in run case 3, has nothing beside it.

The alpha-dot terms raise the short period's damping by 5.8 % (plane), 4.8 % (supra) and 3.5 % (bd). The textbook line `Δσ = Cm_α̇ q S c² / (4 V Iyy)`, which takes the angle of attack to grow as fast as the airplane pitches, gives 1.3, 2.2 and 4.2 times as much: on airplanes this light for their size the lift of the pitch rate itself slows that growth to 0.86, 0.68 and 0.52 of the pitch rate, and the tail's late downwash lightens the plunge damping. The plunge and pitch equations together hold both and give the change to 0.3 %, 7.4 % and 11.5 % (`crates/volar-aero/tests/short_period_alpha_dot.rs`, T2751).

On three samples at beta 0 (the .avl file's Mach number and reference point, controls at zero; `crates/volar-aero/tests/lag_axis_table.rs`). b737 puts every surface in one `COMPONENT`, so the lattice already couples them and no lag pair exists:

| Sample | Alpha (deg) | Cm per alpha-hat, x lags | Cm per alpha-hat, along | Cn per beta-hat, x lags | Cn per beta-hat, along |
|---|---|---|---|---|---|
| plane | 0 | -7.2520e0 | -7.2520e0 | -4.4346e-4 | -4.4346e-4 |
| plane | 5 | -7.1877e0 | -7.2269e0 | -4.3000e-4 | -4.3384e-4 |
| plane | 10 | -7.0147e0 | -7.0376e0 | -4.1326e-4 | -4.1818e-4 |
| b737 | 0 | 0.0000e0 | 0.0000e0 | 0.0000e0 | 0.0000e0 |
| b737 | 5 | 0.0000e0 | 0.0000e0 | 0.0000e0 | 0.0000e0 |
| b737 | 10 | 0.0000e0 | 0.0000e0 | 0.0000e0 | 0.0000e0 |
| supra | 0 | -4.0201e0 | -4.0201e0 | -7.1811e-4 | -7.1811e-4 |
| supra | 5 | -3.9746e0 | -3.9933e0 | -7.0989e-4 | -7.1497e-4 |
| supra | 10 | -3.8695e0 | -3.8763e0 | -6.9628e-4 | -7.0095e-4 |

The trimmed state that `SysInputs` needs comes from `crates/volar-aero` (see `docs/trim.md`); `crates/volar-aero/tests/modes_end_to_end.rs` runs the whole chain from the `.avl`, `.mass` and `.run` files to AVL's matrices and eigenvalues, and `volar_aero::mode_animation` returns a run case's modes, names and animation frames in one call (`crates/volar-aero/tests/mode_animation.rs`).

### The air's apparent inertia

AVL adds the apparent inertia of the air around the surfaces to the
airplane's, but takes it about the .avl file's origin (`APPGET`), not about
the CG as the airplane's own (T2818). Its modes therefore depend a little on
where the file puts its origin: about the CG, the modes of the samples' run case 1
change by this much (the inertia is the air's in pitch over the airplane's
`Iyy`; a mode's change is over its eigenvalue's size):

| Sample | Inertia, about the origin | Inertia, about the CG | Short period | Dutch roll |
|---|---|---|---|---|
| plane | 1.2 % | 1.1 % | 0.01 % | 0.00 % |
| b737 | 13.8 % | 0.6 % | 6.40 % | 4.65 % |
| bd | 13.0 % | 8.7 % | 1.89 % | 0.28 % |
| bd2 | 13.0 % | 8.7 % | 1.94 % | 0.26 % |
| bdc | 13.0 % | 8.7 % | 1.94 % | 0.26 % |
| supergee | 9.4 % | 5.6 % | 1.92 % | 0.31 % |
| supra | 6.8 % | 4.0 % | 1.33 % | 0.14 % |
| supra0 | 6.8 % | 4.0 % | 1.40 % | 0.38 % |
| suprad | 6.8 % | 4.0 % | 1.33 % | 0.38 % |

The b737's origin is 65 ft ahead of its CG, so AVL makes it 13 %
heavier to pitch than it is. The other modes change by at most 0.7 %.
Most of that is the fuselage's: a strip's apparent mass goes with the square
of its chord, and the strips that stand for the fuselage are as long as the
airplane. The share of each surface (T2824; its image counted with it), the
inertia about the origin less the one about the CG over the airplane's own:

| Surface | Pitch | Yaw |
|---|---|---|
| Wing | 1.5 % | 0.0 % |
| Stab | 1.2 % | 0.0 % |
| Fin | 0.0 % | 0.8 % |
| Fuselage H | 10.2 % | 0.0 % |
| Fuselage V Bottom | 0.0 % | 2.9 % |
| Fuselage V Top | 0.0 % | 6.2 % |
| Nacelle | 0.3 % | 0.2 % |
| all | 13.2 % | 10.1 % |

`volar mass b737.mass --apparent --by-surface` prints each surface's share of
the whole apparent mass and inertia (T3117).
In roll the shift is below 0.05 %, since the CG is hardly above the origin.
VOLAR's modes are AVL's, about the origin; `volar modes
--apparent-about-cg` takes the inertia about each case's CG
(`crates/volar-cli/tests/apparent_about_cg.rs`, T2822).

Without a `.mass` file there is no apparent mass at all: AVL's start-up
runs `APPGET` only after it has read one, also when the run case has its own
mass and inertia. VOLAR follows AVL there
(`volar_geom::apparent::ApparentMass::at_start_up`,
`crates/volar-cli/tests/modes_no_mass.rs`, T3130); a `.mass` file beside the
model, with any masses, brings the air's share back. `volar modes`,
`response`, `bode` and `locus` say so on stderr, their JSON holds
`no_apparent_mass`, and the extension's Modes table and its root locus, Bode
and time response plots have the note (T3131, T3138, T3884).

### Shapes without gravity

With `grav.acc. = 0` in the run case AVL's eigenvalues are right but some of
its mode shapes are noise. Nothing but the positions depends on the bank and
pitch angles then, save the round-off (about 1e-34) of straight flight's turn
rates, and `RG` balances the matrix as if that were the angles' size: for the
plane sample at CL 0.3 AVL prints a short period with a bank angle of 5.7 and
no roll rate. VOLAR takes how the angles turn one another for nothing below
1e-12 of the fastest state's own rate (T3229), so its shapes hold
`A v = lambda v`, and the modes get their right names. AVL's session is in
`tests/data/nogravity` (`crates/volar-cli/tests/modes_neutral_states.rs`,
T3230).

### Names in a banked turn

`volar_dyn::names::mode_infos` names a run case's modes together only
when their motions are clear: exactly four longitudinal modes (the two
fastest the short period, the two slowest the phugoid) and exactly two
real lateral ones (the faster the roll mode, the slower the spiral).
A roll mode and a spiral that meet become one slow lateral oscillation (a
"lateral phugoid", as with much dihedral and a slow roll mode). With no real
lateral mode left and two lateral oscillations, the slower is named
`roll-spiral` (`"roll_spiral"`) and the faster the Dutch roll (T3048,
`crates/volar-cli/tests/modes_roll_spiral.rs`).
A Dutch roll that a damper stops from oscillating becomes two real modes, and
both keep its name (T3364). Of the four real lateral modes there are then, the
fastest is the roll mode, and the spiral is the slowest if the two halves are
stable. So along a gain a name changes only where two modes meet or part.
In a banked turn the longitudinal and lateral motions couple, so each
mode is named alone by its largest states, and a slow real root can be
named a phugoid root. bd's run case 4 (a 30 degree bank) has three
phugoid roots and no spiral; a sweep's `spiral.*` cells are then `NaN`
(T1902, `crates/volar-cli/tests/modes_coupled_names.rs::bd_case_4_has_no_spiral`),
and `volar modes --table` ends such a case's table with `no mode named
spiral` and a pointer here (T1903,
`crates/volar-cli/tests/modes_coupled_names.rs::table_notes_the_missing_name`).
A steady sideslip couples them as well, and two oscillations can then have one
name: vanilla's run cases 3 to 5, at 10, 15 and 20 degrees of sideslip, have two
Dutch rolls. The table then says so, and which
of them the closed form with the roll is nearest to (T3784, `same_name` of the
JSON): in case 3 it is 449 % off the one at 0.24 rad/s and 23 % off the one at 1.07,
so the faster is the Dutch roll of level flight, and the slower took the
phugoid's place (`crates/volar-cli/tests/modes_same_name.rs`). A sweep's
`dutch_roll.*` columns stay on that one (`volar_dyn::approx::nearest_first`, T3796,
[sweep.md](sweep.md#mode-columns)).

### A turn too steep for the phugoid

The seven run cases of bd are one glider at one lift coefficient in turns of 0
to 60 degrees of bank. The steeper the turn past 10 degrees, the less its phugoid
is damped, and at 50 degrees it grows (T3835). The last four columns are what the
mass or an inertia alone has to be multiplied by for a mode to cross neutral, the
nearest one below 1 and the nearest one above it up to 3 (`volar modes bd.avl
--case all --table --margins=1,0`, then `=1,3`); it is the phugoid but for one:

| Bank, deg | Phugoid, 1/s | Damping ratio | Mass | `Ixx` | `Iyy` | `Izz` |
|---:|---:|---:|---:|---:|---:|---:|
| 0 | -0.1221 | 0.1100 | 2.406 | | | |
| 10 | -0.1511 | 0.1231 | | | | |
| 20 | -0.1815 | 0.1194 | | | | |
| 30 | -0.1577 | 0.0844 | 2.774 | | | |
| 40 | -0.0819 | 0.0374 | 0.034 | | 2.668 | 2.812 (Dutch roll) |
| 50 | 0.0011 | -0.0005 | 0.813, 1.040 | 1.083 | 0.977 | 0.285, 1.078 |
| 60 | 0.0544 | -0.0198 | 0.379, 1.615 | | | |

At 50 degrees the margins are short for almost everything, 36 of the 40
derivatives and masses when scaled between 0 and 2, because the mode itself is
next to neutral there: its amplitude takes 10 minutes to double. That is no
finding about each of them. The strongest, `Cl_v`, moves the real part by 0.0026
1/s for 1 % of its value, and a degree of bank moves it by 0.005 to 0.008. The
damping ratio warns a case earlier: at 40 degrees it is Level 2 of
[MIL-F-8785C](#flying-qualities-levels), at 50 degrees Level 3 and at 60 worse
(`crates/volar-cli/tests/modes_margins.rs::a_steep_turn_makes_the_phugoid_grow`).

### The phugoid in closed form

The textbook's reduced phugoid lets the angle of attack and the pitch rate
follow the speed and the pitch angle at once (Etkin and Reid, section 6.3). That
gives its frequency within a few percent, but up to four times its damping ratio.
The pitch rate comes late, by the change of alpha on the curved path and by the
inertia in pitch, and what comes late takes damping away (T3025,
`crates/volar-theory/tests/short_period_margin.rs`).
`volar_dyn::approx::Approximations::phugoid_with_lag` counts that lag to first
order (T3779): `s (I + A_sf A_ff^-2 A_fs) x = (A_ss - A_sf A_ff^-1 A_fs) x`, with
`s` for `u` and `theta` and `f` for `w` and `q`. The first run case of each sample
with a phugoid, its damping ratio and how far each form's eigenvalue is from the
mode's:

| sample | mode | reduced | with the lag | reduced is off by | with the lag |
|---|---|---|---|---|---|
| plane | 0.0124 | 0.0518 | 0.0124 | 3.9 % | 0.2 % |
| b737 | 0.0191 | 0.0190 | 0.0191 | 0.0 % | 0.0 % |
| supra | 0.1479 | 0.2236 | 0.1487 | 7.7 % | 1.0 % |
| bd | 0.1100 | 0.1891 | 0.1107 | 8.0 % | 1.0 % |
| bd2 | 0.1112 | 0.1960 | 0.1117 | 8.6 % | 1.1 % |
| bdc | 0.1108 | 0.1962 | 0.1113 | 8.7 % | 1.1 % |
| supergee | 0.1919 | 0.2544 | 0.1930 | 6.4 % | 0.6 % |
| supra0 | 0.1678 | 0.2304 | 0.1687 | 6.4 % | 0.7 % |
| suprad | 0.1007 | 0.1737 | 0.1009 | 7.4 % | 0.8 % |

(`crates/volar-dyn/tests/mode_approximations.rs`; every run case is in
`tests/data/approximations/phugoid.txt`.) `volar modes --closed-forms` prints both forms under
each case's table, with the other modes' (T3780). In a banked turn, bd's run cases 4 to
7, neither form is near: there the phugoid is coupled with the lateral motion.

### The Dutch roll in closed form

The textbook's Dutch roll (Etkin and Reid, section 6.4) is sideslip and yaw alone.
The airplane also rolls in it: the sideslip rolls it (the dihedral effect), and the
bank brings gravity and the roll rate brings yaw. The roll rate settles fast, by
the roll damping, so `volar_dyn::approx::Approximations::dutch_roll_with_roll`
lets it follow the sideslip, the yaw rate and the bank with its lag to first order
(T3783), as the phugoid's form above does for `w` and `q`: with `s` for `v`, `r` and
`phi`, `s (I + A_sp A_ps / A_pp^2) x = (A_ss - A_sp A_ps / A_pp) x`. Of its three
roots one is the spiral, the other two are the Dutch roll. The first run case of
each sample, its damping ratio and how far each form's eigenvalue is from the
mode's:

| sample | mode | textbook | with the roll | textbook is off by | with the roll |
|---|---|---|---|---|---|
| plane | 0.1231 | 0.1430 | 0.1233 | 11.7 % | 0.3 % |
| b737 | 0.1542 | 0.1504 | 0.1662 | 6.1 % | 3.3 % |
| supra | 0.3932 | 0.3949 | 0.3980 | 32.5 % | 0.7 % |
| bd | 0.4269 | 0.5969 | 0.4302 | 33.9 % | 0.7 % |
| bd2 | 0.4295 | 0.5685 | 0.4319 | 27.1 % | 0.6 % |
| bdc | 0.4316 | 0.5678 | 0.4339 | 26.7 % | 0.6 % |
| supergee | 0.4846 | 0.4957 | 0.4887 | 9.5 % | 0.6 % |
| supra0 | 0.5074 | 0.4265 | 0.5120 | 12.7 % | 0.5 % |
| suprad | 0.4422 | 0.5252 | 0.4465 | 22.7 % | 0.8 % |

(`crates/volar-dyn/tests/mode_approximations.rs`; every run case is in
`tests/data/approximations/dutch-roll.txt`.) It needs a roll rate that settles faster
than the airplane yaws to and fro. On vanilla the roll mode is only twice as fast
as the Dutch roll, and the form is 20.5 % off, where the textbook's, which has no
oscillation at all there, is 101.8 % off.

### When a formula will do

For a hand calculation: in how many of the 39 run cases that the tests hold a
formula comes within 5 and within 20 % of the mode, frequency and damping
together (the distance of the eigenvalues over the mode's own size). "Counting more"
is the phugoid with the lag and the Dutch roll with the roll; the other three modes
have one formula (T3787).

| mode | run cases with it | textbook within 5 % | within 20 % | counting more within 5 % | within 20 % |
|---|---|---|---|---|---|
| short period | 39 | 35 | 37 | 35 | 37 |
| phugoid | 39 | 14 | 32 | 29 | 32 |
| roll | 39 | 39 | 39 | 39 | 39 |
| spiral | 35 | 31 | 33 | 31 | 33 |
| Dutch roll | 39 | 4 | 17 | 36 | 39 |

- The short period and the roll can be worked out by hand, as well as the spiral
  in straight flight (within 9 %).
- The textbook's phugoid gives the period, not the damping. Its Dutch roll is a
  first guess: 4 cases of 39 are within 5 %, 36 when the roll is counted.
- What is outside 20 % with every formula is of two kinds. In bd's banked turns the
  longitudinal and the lateral motion are one: the spiral from 10 degrees of bank,
  the phugoid from 20 (the short period, the roll and the Dutch roll with the roll stay within 8 %).
  And with the center of gravity 16 % of the chord behind the neutral point, run case 7
  of bd2 and bdc, the short period and the phugoid are four real roots that lie close to each
  other, which the formulas take apart as a fast and a slow pair. Use `volar modes`
  for both. With `--closed-forms` it says so below the formulas (T3792): from 10
  degrees of bank, and for four real roots where the short period's slower one is
  less than ten times as fast as the phugoid's faster one, which it also is in run
  cases 5 and 6 of bd2 and bdc.

(`how_often_a_formula_will_do` in `crates/volar-dyn/tests/mode_approximations.rs`.)

### Which speed limit to believe

A root locus over the speed says where a mode turns unstable, and the answer
depends on what the sweep holds fixed (T3296). The real part of the phugoid of
bd's run case 1, which is trimmed at 5.648 m/s, in 1/s:

| m/s | `volar locus --speed` | with `--level` | `volar modes --velocity` |
|---|---|---|---|
| 3 | 0.047 | -0.377 | -0.614 |
| 4 | -0.025 | -0.243 | -0.273 |
| 6 | -0.140 | -0.113 | -0.115 |
| 8 | -0.237 | -0.057 | -0.085 |
| 12 | -0.411 | -0.021 | -0.092 |

- `volar locus --speed` keeps the trimmed state and the density. The lift is the
  weight at the case's own speed only: at 3 m/s it is about a quarter of it, and no
  airplane flies so. Its limit, 3.63 m/s, tells how the terms of the equations
  weigh against each other, not how slowly bd can fly.
- `--level` keeps the trimmed state and thins the air as the speed grows, so that
  the lift stays equal to the weight. It is a climb at one angle of attack: its
  limit, the Dutch roll at 28.2 m/s, is one of altitude, at a density of
  0.050 kg/m^3.
- `volar modes --velocity V` trims the case again for level flight at that
  speed, in the case's own air: a slower flight has more lift coefficient. A
  speed limit of the airplane is read from this one, and bd's phugoid has none
  here.
- `volar locus --trim-each` trims every speed again to the run case's own
  constraints (bd's is a lift coefficient), so it is `--speed` or `--level` with the
  section polars read at that speed's Reynolds numbers, not a new level flight.

A sweep of the mass or of a damper's gain leaves the state as it is as well; a gain
does not move the trim, so its limit is one of the airplane. A sweep of the center
of gravity (`volar locus --cg`, T3287) trims the case again at every place, so its
limit is one too: each row is `volar modes` for a run file with that `X_cg`.
b737's short period, the pair -0.68 +/- 1.43i with the center of gravity at 66, is two
real roots at 70, one of them unstable: the neutral point is at 68.11. With
`--crossings` it says where the airplane turns unstable, at 68.09 (T3304), and
where an oscillation parts into two real modes or two real modes join into one
(T3164): the short period parts at 68.07, just ahead of the neutral point, the
phugoid at 68.09, and at 68.31 one real root of each join as a new, slow
oscillation that stays stable, the third oscillatory mode of a relaxed airplane.
Both are found between two rows by the number of oscillations, so where one parts
and two others join between the same two rows it takes a finer sweep. With
`--levels C,III` it says under the table from which place to which each mode keeps
its flying-qualities level (below; T3299): the short period is worse than Level 3
from 70 on. With both options it says at which place a mode changes its level
(T3338): the short period goes from Level 1 to worse than Level 3 at 68.31, and not
at the 68.09 at which the airplane turns unstable, because up to there the unstable
real root has the phugoid's name. The systems solved for one mode's place show the other
modes too, so that a level left and taken again between two rows is found as well
(T3393): `volar locus b737.avl --loop p=0:1:2 --control aileron --degrees
--levels C,III --crossings` names the same ten changes from its two rows as from 2001,
in 148 systems. What none of them falls on needs more rows.

### What AVL's force options do to a damper

AVL leaves two parts of the forces out unless they are asked for: those on the
trailing legs over the chord (`--trailing-legs`, OPER's option `T`) and those of the
bodies' velocity on the bound legs (`--body-velocity`, option `N`). A yaw damper of
half a degree of rudder per degree per second (`volar bode FILE --control rudder
--loop r=-0.5 --degrees`) has these phase margins in degrees at its slowest and its
fastest crossing, for each sample's first run case (T3186):

| sample | slowest | `--trailing-legs` | `--body-velocity` | fastest | `--trailing-legs` | `--body-velocity` |
|---|---|---|---|---|---|---|
| plane | 83.01 | 85.34 | 83.01 | 106.47 | 106.30 | 106.47 |
| b737 | 104.86 | 105.46 | 104.86 | 108.86 | 108.53 | 108.86 |
| supra | 82.96 | 85.75 | 83.07 | 143.37 | 143.06 | 143.36 |
| bd | 98.72 | 99.57 | 98.78 | 134.12 | 134.28 | 134.09 |

- The margins move by 3 degrees at most, so a damper found with AVL's defaults
  keeps them.
- A limit of the gain moves more: plane's loop may take 94.2 times this gain, and
  68.2 times with the trailing legs. vanilla's Dutch roll is unstable without a
  damper, and turns stable at 0.497 degrees per degree per second by the defaults,
  at 0.690 with the trailing legs (`volar locus vanilla.avl --control rudder
  --loop r=0:-1:5 --degrees --crossings`), 39 % more.
- The legs trail along x, so in a sideslip the air crosses them and their forces roll
  the airplane: `Clb` goes from -0.081 to -0.095 on plane and from -0.182 to -0.230 on
  vanilla. A pitch damper (`--control elevator --loop q=-0.5`) has the same margins with
  and without them, to a thousandth of a degree, and the bodies' velocity moves its
  margins by 0.3 degrees at most.

### Flying-qualities levels

`volar_dyn::hq::mode_level` judges each named mode by one MIL-F-8785C
requirement (`volar_dyn::hq::requirement` gives its words, which `volar
modes --table --levels` and the VS Code Modes table's hover quote). The
limits for Levels 1, 2 and 3 (the functions' docs give the class
exceptions; T1991):

| Mode | Requirement | Level 1 | Level 2 | Level 3 |
|---|---|---|---|---|
| Short period | MIL-F-8785C 3.2.2.1.2, Table IV: short-period damping ratio | 0.35 to 1.30 (B: 0.30 to 2.0) | 0.25 to 2.0 (B: 0.20 to 2.0) | at least 0.15 |
| Phugoid | MIL-F-8785C 3.2.1.2: phugoid damping ratio (unstable: time to double) | at least 0.04 | at least 0 | time to double at least 55 s |
| Dutch roll | MIL-F-8785C 3.3.1.1, Table VI: Dutch roll damping ratio, damping times frequency and frequency | A: 0.19, 0.35, 0.4 or 1.0; B: 0.08, 0.15, 0.4; C: 0.08, 0.15 or 0.10, 0.4 or 1.0 | 0.02, 0.05, 0.4 | 0, 0, 0.4 |
| Roll | MIL-F-8785C 3.3.1.2, Table VII: roll mode time constant | at most 1.0 or 1.4 s | at most 1.4 or 3.0 s | at most 10 s |
| Spiral | MIL-F-8785C 3.3.1.3, Table VIII: spiral time to double amplitude | at least 12 s (B: 20 s) | at least 8 s | at least 4 s |
| Roll-spiral | MIL-F-8785C 3.3.1.4: coupled roll-spiral damping times frequency (none in Category A) | B, C: over 0.5 rad/s | over 0.3 rad/s | over 0.15 rad/s |

A Dutch roll whose frequency squared times its roll-to-sideslip ratio
`|phi/beta|` passes 20 (rad/s)^2 needs more damping times frequency: 0.014,
0.009 and 0.004 of what it is over 20, for Levels 1, 2 and 3, on top of the
table's (its last footnote, T1612). Of the samples only suprad's run case 5
passes 20, at 28.6, and stays Level 1. `volar modes --levels` prints the
ratio, the product and, past 20, how much the three limits rose (T2732,
T2743).

`crates/volar-dyn/tests/handling_levels.rs::requirement_names` checks the
requirement column against the function.

For the plane sample's run case 1, `volar modes plane.avl --table --levels
A,I --case 1` ends with this block (T2237): each named mode's level and
what it means, the short period's CAP, n/alpha and pair level, the
number the others were judged by (T2746), and the requirement. When the
short period is two real roots, its lines also say that they are judged
as one motion, with its frequency and damping ratio, or that one of them
grows (T2756). Without `--levels` a line under the table says the same
(T3026), and there is such a line for a Dutch roll of two real roots with
and without `--levels` (T3370).

```text
   MIL-F-8785C levels, category A, class I:
   roll            level 1 (satisfactory); time constant 7.7501e-2 s (level by MIL-F-8785C 3.3.1.2, Table VII: roll mode time constant)
   short period    level 1 (satisfactory); CAP 5.9313e0 (rad/s)^2/g, n/alpha 1.6042e1 g/rad, pair level 2 (acceptable) (level by MIL-F-8785C 3.2.2.1.2, Table IV: short-period damping ratio)
   Dutch roll      level 2 (acceptable); |phi/beta| 4.8750e-1, omega^2 |phi/beta| 1.9997e0 (rad/s)^2 up to 20 raises no limit (level by MIL-F-8785C 3.3.1.1, Table VI: Dutch roll damping ratio, damping times frequency and frequency)
   phugoid         level 2 (acceptable); damping ratio 1.2447e-2 (level by MIL-F-8785C 3.2.1.2: phugoid damping ratio (unstable: time to double))
   spiral          level 1 (satisfactory); time to double 4.0715e1 s (level by MIL-F-8785C 3.3.1.3, Table VIII: spiral time to double amplitude)
```

`crates/volar-cli/tests/modes_levels.rs::the_docs_example_is_the_output`
compares it with the command's output.

## JSON

With the `serde` feature (on by default) the results serialize with snake_case keys: eigenvalues, modes, left modes, derivatives, mode names (`"dutch_roll"`), infos, shapes, locus rows, Bode points and the handling-qualities enums (`"B"`, `"II-L"`, `"worse"`). `crates/volar-dyn/tests/dyn_json.rs::every_sample_round_trips`, `crates/volar-dyn/tests/dyn_json.rs::plane_locus_and_bode_round_trip` and `crates/volar-dyn/tests/dyn_json.rs::keys_and_words` pin them. Animation frames and path points (`volar_dyn::animation::ModeFrame`, `volar_dyn::animation::PathPoint`) serialize as `time`, `position`, `angles`: `crates/volar-dyn/tests/mode_frames_json.rs::plane_frames_round_trip` and `crates/volar-dyn/tests/mode_frames_json.rs::field_names_are_pinned`.

`volar modes --json` writes a case's modes with `volar_cli::modes_json::case_json`
(T2200), which the library also offers for a whole file as
`volar_cli::modes_json::file_cases_json`; the Python module's `volar.modes(path,
case, levels=..., mass_sensitivities=..., conditions=..., eispack=...)` (T2201)
returns the same objects as dicts (`case=None` for every case). With a side file of
section polars both give `volar modes --polars`' objects
(`volar_cli::modes_json::file_cases_json_with`, `polars=...`, T2672). The test
`crates/volar-cli/tests/modes_json_lib.rs` compares the library with the
program bit for bit.

`volar modes --system FILE` (T2767) writes each case's `A` and `B` as MODE's `S`
prints them (`volar_dyn::listing::sys_text`; `SC` with `--approximate`), and
`--json` then holds them at full precision (`matrices`), as the Python
module's `volar.modes(path, case, matrices=True)` does (T2768). The test
`crates/volar-cli/tests/modes_system.rs` compares nine run cases' files with
AVL's own. `--case N` still trims the cases before it first: with a body, AVL's
session keeps the first case's body setup, so case 7 of bd2 (whose CG moves
from case to case) has another system on its own; the same test compares all
seven with a recorded MODE session (T2773). `--fresh` (T3099) gives each case
that system of its own, as if it were the only one of its `.run` file
(`crates/volar-cli/tests/modes_fresh.rs`).

A run case that has no trim can take the others with it: the next cases start
from the state where its iterations stopped, as in AVL, and from a sideslip of
100 degrees none of them comes back. So `volar modes bd.avl --velocity 5`, a
speed at which the turns of cases 5 to 7 have no trim, gives no modes at all.
The message of a case that does trim by itself says so and names the cases that
do not (T3297), and `--fresh` gives the modes of cases 1 to 4.

## Example

A pitch oscillator (states `w` and `q` only, every other state at rest): its two modes, their names and time scales, and the response to a one-second elevator doublet.

```rust
use volar_dyn::eigen::{eigenmodes, left_modes};
use volar_dyn::names::mode_infos;
use volar_dyn::response::doublet_response;
use volar_dyn::sysmat::{NSYS, je};

let mut a = [[0.0; NSYS]; NSYS];
a[je::W][je::W] = -1.2;
a[je::W][je::Q] = 50.0;
a[je::Q][je::W] = -0.08;
a[je::Q][je::Q] = -1.5;
let mut b = vec![vec![0.0]; NSYS];
b[je::Q] = vec![-6.0];

// Two complex modes: a damped oscillation.
let modes = eigenmodes(&a, 50.0, 10.0, 1.0).unwrap();
assert_eq!(modes.len(), 2);
assert!(modes.iter().all(|m| m.value.re < 0.0 && m.value.im != 0.0));
let info = &mode_infos(&modes, 50.0)[0];
assert!(info.damping_ratio > 0.0 && info.damping_ratio < 1.0);

// Every participation factor list adds up to one.
for l in left_modes(&a, &modes).unwrap() {
    let sum: f64 = l.participation.iter().map(|p| p.re).sum();
    assert!((sum - 1.0).abs() < 1e-12);
}

// A doublet of half period 0.5 s: the pitch rate settles back to zero.
let x = doublet_response(&a, &b, &[0.02], 0.5, &[0.25, 20.0]);
assert!(x[0][je::Q] < 0.0);
assert!(x[1][je::Q].abs() < 1e-6);
```

### In Python, over speed

`volar.modes` of the Python module (`python/volar-py`) takes the targets of
`volar modes --velocity` and `--cm-zero`, so a loop over speeds needs no run
files. With the plane sample's files in the current folder:

```python
import volar

for v in (40, 50, 60, 70):  # ft/s, the .mass file's units
    case = volar.modes("plane.avl", 1, velocity=v, cm_zero="elevator")
    modes = {m["name"]: m for m in case["modes"]}
    sp, ph = modes["short_period"], modes["phugoid"]
    print(
        f"{v} alpha {case['state']['alpha']:.2f}",
        f"short period {sp['damping_ratio']:.3f} at {sp['natural_frequency']:.2f} rad/s,",
        f"phugoid {ph['damping_ratio']:.4f} at {ph['natural_frequency']:.3f} rad/s",
    )
```

prints

```text
40 alpha 6.10 short period 0.718 at 6.05 rad/s, phugoid 0.0205 at 0.839 rad/s
50 alpha 2.44 short period 0.722 at 7.57 rad/s, phugoid 0.0125 at 0.672 rad/s
60 alpha 0.46 short period 0.723 at 9.07 rad/s, phugoid 0.0116 at 0.560 rad/s
70 alpha -0.73 short period 0.723 at 10.58 rad/s, phugoid 0.0142 at 0.480 rad/s
```

Each case is level flight at that speed with the elevator holding pitch trim.
The short period's frequency grows with speed while its damping ratio hardly
changes; the phugoid slows down as the airplane speeds up.

## Animation

MODE's `X` command animates one mode: the eigenvector is scaled so that its largest state change is half of its reference (`EVNORM`: positions over `Bref`, speeds over `V`, rates over `V / Bref`, Euler angles over 0.5 rad), times the user's factor `EIGENF`, and the real part of `EFAC exp(lambda t) v` is added to the trimmed pose. Positions are in Earth axes in the geometry's length unit (x aft, y right, z up, as AVL draws them); angles are bank, elevation and heading in radians. With camera panning on (AVL's default) the trimmed aircraft stays put; with it off it flies its trimmed path. Both come as CSV (`time,x,y,z,phi,theta,psi`) or JSON for the GUI.

```rust
use volar_dyn::animation::{frames_csv, mode_frames, moving_mode_frames, read_frames_csv};
use volar_dyn::eigen::eigenmodes;
use volar_dyn::sysmat::{NSYS, ip, je};

// The pitch oscillator of the example above, flying at 50 m/s with the
// nose 2 degrees up.
let mut a = [[0.0; NSYS]; NSYS];
a[je::W][je::W] = -1.2;
a[je::W][je::Q] = 50.0;
a[je::Q][je::W] = -0.08;
a[je::Q][je::Q] = -1.5;
let modes = eigenmodes(&a, 50.0, 10.0, 1.0).unwrap();
let mut parval = [0.0; ip::TOT];
parval[ip::VEE] = 50.0;
parval[ip::ALFA] = 2.0;
parval[ip::THE] = 2.0;

// Panning on: 21 frames over two seconds; no frame moves the aircraft.
let times: Vec<f64> = (0..21).map(|k| 0.1 * f64::from(k)).collect();
let frames = mode_frames(&modes[0], &parval, 10.0, 1.0, 1.0, &times);
assert_eq!(frames.len(), 21);
assert!(frames.iter().all(|f| f.position == [0.0; 3]));
// The pitch attitude starts within EVNORM's bound of the trim attitude.
let trim = 2.0_f64.to_radians();
assert!((frames[0].angles[1] - trim).abs() <= 0.5 * 0.5);

// The CSV reads back bit for bit.
let csv = frames_csv(&frames);
assert!(csv.starts_with("time,x,y,z,phi,theta,psi\n"));
assert_eq!(read_frames_csv(&csv).unwrap(), frames);

// Panning off: the aircraft also flies forward (-x) at 50 length units a second.
let moving = moving_mode_frames(&modes[0], &parval, 10.0, 1.0, 1.0, 1.0, 0.1, 21);
assert!((moving[20].position[0] + 50.0 * 2.0).abs() < 1e-9);
```
