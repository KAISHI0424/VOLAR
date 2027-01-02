//! `volar`: the VOLAR command-line program.
//!
//! Each subcommand is one job on AVL's files. Subcommands whose task is not
//! done yet are listed so `--help` shows the plan, and say so when run.

// T3591, T3595: what is printed goes through `output`, which these macros of
// the standard library end the program at when nobody can read it.
#![deny(clippy::print_stdout, clippy::print_stderr)]

mod airfoil;
mod compare_cmd;
mod diff_mrf;
mod fmt;
mod locus;
mod modes;
mod polars;
mod replay;
mod replay_load;
mod response;
mod runcases;
mod solve;
mod stall;
mod startup;
mod state_from;
mod stl;
mod sweep;

use std::process::ExitCode;

use clap::Parser;
use volar_cli::cli::{Cli, Command};
// These modules are the library's; the program's own ask for them here.
use volar_cli::{check, input, mass};

fn run(cli: Cli) -> ExitCode {
    if let Some((name, task)) = cli.command.pending_task() {
        volar_cli::tell_line!("volar {name}: not implemented yet (task {task})");
        return ExitCode::FAILURE;
    }
    // T1671: `--mass FILE` instead of the .mass file beside the .avl file
    // (it must exist), for every place the command reads one.
    if let Some(m) = cli.command.mass_file() {
        if let Err(e) = std::fs::read(m) {
            volar_cli::tell_line!("can't read {}: {e}", m.display());
            return ExitCode::FAILURE;
        }
        volar_cli::mass_file::set(m.clone());
    }
    match cli.command {
        Command::Check {
            files,
            json,
            controls,
            designs,
            airfoils,
            limits,
            names,
            solve,
            polars,
            avl_text,
        } => {
            let of_models = [controls, designs, airfoils, limits, names, solve, avl_text]
                .contains(&true)
                || polars.is_some();
            // T2223: a sweep file gets the sweep's own checks.
            let sweep_file = |file: &std::path::Path| -> Option<Result<(), ExitCode>> {
                let is = file.extension().is_some_and(|e| e == "toml");
                is.then(|| {
                    if of_models {
                        volar_cli::tell_line!(
                            "volar check: {} is a sweep file: its check takes only --json",
                            file.display()
                        );
                        return Err(ExitCode::FAILURE);
                    }
                    Ok(())
                })
            };
            let one = |file: &std::path::Path| -> ExitCode {
                match sweep_file(file) {
                    Some(Ok(())) => return sweep::check(file, json),
                    Some(Err(code)) => return code,
                    None => {}
                }
                if avl_text {
                    return check::avl_text(file);
                }
                let code = check::run(
                    file,
                    json,
                    (controls, designs, airfoils),
                    limits,
                    names,
                    polars.as_deref(),
                );
                if !solve || code != ExitCode::SUCCESS {
                    return code;
                }
                solve::run(
                    file,
                    volar_cli::cli::CaseArg::All,
                    &solve::Overrides::default(),
                    solve::Listings {
                        quiet: true,
                        check_solve: true,
                        polars: polars.clone(),
                        ..solve::Listings::default()
                    },
                )
            };
            if let [file] = &files[..] {
                return one(file);
            }
            // T3097: several files, each as alone.
            if let Some(why) = check::not_for_several(&files, polars.is_some(), avl_text) {
                volar_cli::tell_line!("volar check: {why}");
                return ExitCode::from(2);
            }
            let mut worst = ExitCode::SUCCESS;
            if json {
                let mut objects = Vec::new();
                for file in &files {
                    let (text, passed) = match sweep_file(file) {
                        Some(Ok(())) => sweep::check_json(file),
                        Some(Err(code)) => return code,
                        None => check::file_json(
                            file,
                            check::JsonLists {
                                controls,
                                designs,
                                airfoils,
                                limits,
                            },
                            None,
                        ),
                    };
                    objects.push(text.trim_end().to_string());
                    if !passed {
                        worst = ExitCode::FAILURE;
                    }
                }
                volar_cli::say_line!("[{}]", objects.join(","));
                return worst;
            }
            for (k, file) in files.iter().enumerate() {
                let blank = if k == 0 { "" } else { "\n" };
                volar_cli::say_line!("{blank}==> {} <==", file.display());
                let code = one(file);
                if code != ExitCode::SUCCESS {
                    worst = code;
                }
            }
            worst
        }
        Command::Mass {
            file,
            avl,
            json,
            apparent,
            by_surface,
        } => mass::run(&file, avl.as_deref(), json, (apparent, by_surface)),
        Command::Fmt {
            file,
            check,
            write,
            quiet,
        } => fmt::run(&file, fmt::Mode::of(check, write), quiet),
        Command::Runcases {
            file,
            avl,
            json,
            needs_trim,
            mset,
            case,
        } => runcases::run(&file, avl.as_deref(), json, (needs_trim, mset), &case),
        Command::DiffMrf { a, b, tol } => diff_mrf::run(&a, &b, tol),
        Command::Compare {
            first,
            second,
            case,
            strips,
            changed,
            json,
            output,
            force,
        } => {
            let output = output.as_deref().map(|o| (o, force));
            compare_cmd::run(&first, &second, (case, strips), (changed, json), output)
        }
        Command::Solve {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            quiet,
            output,
            force,
            alpha,
            beta,
            mach,
            controls,
            forces,
            designs,
            surfaces,
            strips,
            elements,
            bodies,
            json,
            mrf,
            trace,
            timing,
            listing,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            critical_mach,
            decamber,
            extend_polars,
            convergence,
            whole_angles,
        } => solve::run(
            &file,
            case,
            &solve::Overrides {
                alpha,
                beta,
                mach,
                controls,
                designs,
                cl: None,
                ..Default::default()
            },
            solve::Listings {
                forces: forces.options(),
                run,
                quiet,
                output,
                force,
                surfaces,
                strips,
                elements,
                bodies,
                json,
                derivs: None,
                hinge: false,
                shear: false,
                trim: false,
                mrf,
                trace,
                listing,
                polars,
                karman_tsien,
                wave_drag,
                kappa,
                critical_mach,
                decamber,
                extend_polars,
                convergence,
                whole_angles,
                trim_convergence: false,
                whole_angle_trim: false,
                by_surface: false,
                per_g: false,
                per_g_speed: None,
                wake_cores: false,
                trefftz_slopes: false,
                alpha_dot: false,
                lag_along: false,
                lag_pairs: Vec::new(),
                mrf_file: None,
                max_iterations: None,
                as_run: false,
                loads: None,
                loads_json: false,
                loads_resultant: false,
                loads_couples: false,
                loads_per_strip: None,
                survey: None,
                pressures: None,
                torsion: None,
                timing,
                check_solve: false,
                grid: None,
            },
        ),
        Command::Derivs {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            quiet,
            output,
            force,
            alpha,
            beta,
            mach,
            roll_rate,
            pitch_rate,
            yaw_rate,
            controls,
            state_from,
            static_margin,
            targets,
            forces,
            designs,
            body,
            mixed,
            by_surface,
            per_g,
            wake_cores,
            trefftz_slopes,
            alpha_dot,
            lag,
            lag_pairs,
            mrf,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            json,
        } => {
            // T1656: the state a `volar trim --json` output reached (clap
            // refuses it with the options it stands for).
            let (alpha, beta, rates, controls) = match &state_from {
                None => (alpha, beta, [roll_rate, pitch_rate, yaw_rate], controls),
                Some(path) => match state_from::read(path, &case) {
                    Ok(s) => (Some(s.alpha), Some(s.beta), s.rates, s.controls),
                    Err(msg) => {
                        volar_cli::tell_line!("volar derivs: {msg}");
                        return ExitCode::FAILURE;
                    }
                },
            };
            solve::run(
                &file,
                case,
                &solve::Overrides {
                    alpha,
                    beta,
                    mach,
                    controls,
                    designs,
                    rates,
                    static_margin,
                    ..trim_targets(targets)
                },
                solve::Listings {
                    forces: forces.options(),
                    run,
                    quiet,
                    output,
                    force,
                    derivs: Some(if body {
                        volar_cli::derivs_json::Derivs::Body
                    } else if mixed {
                        volar_cli::derivs_json::Derivs::Mixed
                    } else {
                        volar_cli::derivs_json::Derivs::Stability
                    }),
                    json,
                    mrf_file: mrf,
                    by_surface,
                    per_g: per_g.is_some(),
                    per_g_speed: per_g.flatten(),
                    wake_cores,
                    trefftz_slopes,
                    alpha_dot,
                    lag_along: lag == volar_cli::cli::LagAxis::Along,
                    lag_pairs,
                    polars,
                    karman_tsien,
                    wave_drag,
                    kappa,
                    ..Default::default()
                },
            )
        }
        Command::Hinge {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            quiet,
            output,
            force,
            alpha,
            beta,
            mach,
            controls,
            designs,
            targets,
            forces,
            mrf,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            json,
        } => solve::run(
            &file,
            case,
            &solve::Overrides {
                alpha,
                beta,
                mach,
                controls,
                designs,
                ..trim_targets(targets)
            },
            solve::Listings {
                run,
                quiet,
                output,
                force,
                forces: forces.options(),
                hinge: true,
                json,
                mrf_file: mrf,
                polars,
                karman_tsien,
                wave_drag,
                kappa,
                ..Default::default()
            },
        ),
        Command::Locus {
            // T3140: read through volar_cli::mass_file.
            mass_file: _,
            file,
            case,
            run,
            speed,
            level,
            mass,
            cg,
            control,
            feedback,
            degrees,
            washout,
            servo,
            approximate,
            rate_terms,
            lag,
            lag_pairs,
            polars,
            trim_each,
            crossings,
            levels,
            karman_tsien,
            wave_drag,
            kappa,
            designs,
            forces,
            json,
            quiet,
            output,
            eig,
            force,
        } => {
            use locus::Asked;
            use volar_cli::locus_rows::Swept;
            let asked = match (speed, mass, cg, feedback) {
                (Some(s), ..) if level => Asked::Of(Swept::LevelSpeed(s.values())),
                (Some(s), ..) => Asked::Of(Swept::Speed(s.values())),
                (_, Some(m), ..) => Asked::Of(Swept::Mass(m.values())),
                (_, _, Some(x), _) => Asked::Cg(x.values()),
                (.., Some((state, gains))) => Asked::Gain {
                    control: control.expect("clap requires it with --loop"),
                    state,
                    gains: gains.values(),
                    degrees,
                    washout,
                    servo,
                },
                (None, None, None, None) => {
                    unreachable!("clap requires --speed, --mass, --cg or --loop")
                }
            };
            locus::run(
                (&file, run.as_deref()),
                case,
                asked,
                (approximate, rate_terms, &lag_model(lag, lag_pairs)),
                (polars.as_deref(), karman_tsien, wave_drag, kappa),
                (trim_each, crossings, levels),
                (&designs, forces.options()),
                (quiet, json, output.as_deref().map(|p| (p, force))),
                eig.as_deref().map(|p| (p, force)),
            )
        }
        Command::Polars {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            polars,
            strips,
            alpha,
            mach,
            beta,
            controls,
            designs,
            timing,
            trim_with_polars,
            karman_tsien,
            wave_drag,
            critical_mach,
            kappa,
            output,
            parquet,
            force,
            json,
            quiet,
        } => polars::run(
            &file,
            (case, run.as_deref(), polars.as_deref()),
            polars::State {
                alphas: &alpha,
                strips: strips.as_ref().map(|s| s.0.as_slice()),
                mach,
                beta,
                controls: &controls,
                designs: &designs,
                timing,
                trim_with_polars,
                karman_tsien,
                wave_drag,
                kappa,
                critical_mach,
            },
            (output.as_deref(), parquet.as_deref(), force),
            (json, quiet),
        ),
        Command::Stall {
            // Read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            polars,
            trim_with_polars,
            karman_tsien,
            kappa,
            alpha,
            mach,
            beta,
            controls,
            designs,
            induced_drag,
            other_drag,
            speed_polar,
            own_speed,
            damping,
            autorotation,
            cm_zero,
            x_cg,
            extend_polars,
            refine,
            at_cl,
            at_speed,
            output,
            force,
            json,
            quiet,
        } => stall::run(
            &file,
            (run.as_deref(), polars.as_deref()),
            &stall::State {
                case,
                alphas: &alpha.0,
                mach,
                beta,
                controls: &controls,
                designs: &designs,
                trim_with_polars,
                karman_tsien,
                kappa,
                induced: induced_drag,
                other_drag,
                speed_polar,
                own_speed,
                damping,
                autorotation,
                cm_zero: cm_zero.as_deref(),
                x_cg: x_cg.as_ref().map_or(&[], |x| &x.0),
                extend_polars,
                refine,
                at_cl: at_cl.as_ref().map_or(&[], |cl| &cl.0),
                at_speed: at_speed.as_ref().map_or(&[], |v| &v.0),
            },
            (output.as_deref(), force),
            (json, quiet),
        ),
        Command::Run {
            file,
            avl,
            json,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            forces,
            designs,
            output,
            force,
            quiet,
        } => {
            let avl = avl.unwrap_or_else(|| volar_io::case::companion_path(&file, "avl"));
            solve::run(
                &avl,
                volar_cli::cli::CaseArg::All,
                &solve::Overrides {
                    designs,
                    ..solve::Overrides::default()
                },
                solve::Listings {
                    forces: forces.options(),
                    run: Some(file),
                    json,
                    output,
                    force,
                    quiet,
                    as_run: true,
                    polars,
                    karman_tsien,
                    wave_drag,
                    kappa,
                    ..solve::Listings::default()
                },
            )
        }
        Command::Loads {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            alpha,
            beta,
            mach,
            controls,
            q,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            forces,
            targets,
            designs,
            json,
            resultant,
            couples,
            per_strip,
            at,
            output,
            force,
            quiet,
        } => solve::run(
            &file,
            case,
            &solve::Overrides {
                alpha,
                beta,
                mach,
                controls,
                designs,
                ..trim_targets(targets)
            },
            solve::Listings {
                forces: forces.options(),
                output,
                force,
                loads: Some(q),
                loads_json: json,
                loads_resultant: resultant,
                loads_couples: couples,
                loads_per_strip: per_strip.then(|| at.unwrap_or(0.25)),
                polars,
                karman_tsien,
                wave_drag,
                kappa,
                run,
                quiet,
                ..solve::Listings::default()
            },
        ),
        Command::Survey {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            points,
            line,
            grid,
            run,
            alpha,
            beta,
            mach,
            controls,
            state_from,
            targets,
            forces,
            designs,
            csv,
            json,
            vtk,
            output,
            force,
            quiet,
        } => {
            use volar_cli::survey::{Shape, SurveyFormat};
            // T2855: the state another command's JSON holds, as `derivs` reads it.
            let (alpha, beta, rates, controls) = match &state_from {
                None => (alpha, beta, [None; 3], controls),
                Some(path) => match state_from::read(path, &case) {
                    Ok(s) => (Some(s.alpha), Some(s.beta), s.rates, s.controls),
                    Err(msg) => {
                        volar_cli::tell_line!("volar survey: {msg}");
                        return ExitCode::FAILURE;
                    }
                },
            };
            let (mut at, mut shapes) = (Vec::new(), Vec::new());
            for f in &points {
                match volar_cli::survey::read_points(f) {
                    Ok(p) => {
                        shapes.push(Shape::Points(p.len()));
                        at.extend(p);
                    }
                    Err(e) => {
                        volar_cli::tell_line!("volar survey: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            at.extend(line.iter().flat_map(volar_cli::survey::Line::points));
            shapes.extend(line.iter().map(|l| Shape::Line(l.count)));
            at.extend(grid.iter().flat_map(volar_cli::survey::Patch::points));
            shapes.extend(grid.iter().map(|g| Shape::Patch(g.counts[0], g.counts[1])));
            let format = match (csv, json, vtk) {
                (true, _, _) => SurveyFormat::Csv,
                (_, true, _) => SurveyFormat::Json,
                (_, _, true) => SurveyFormat::Vtk(shapes),
                _ => SurveyFormat::Listing,
            };
            solve::run(
                &file,
                case,
                &solve::Overrides {
                    alpha,
                    beta,
                    mach,
                    rates,
                    controls,
                    designs,
                    ..trim_targets(targets)
                },
                solve::Listings {
                    output,
                    force,
                    survey: Some((at, format)),
                    forces: forces.options(),
                    run,
                    quiet,
                    ..solve::Listings::default()
                },
            )
        }
        Command::Pressures {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            alpha,
            beta,
            mach,
            controls,
            targets,
            forces,
            designs,
            format,
            json,
            output,
            force,
            quiet,
        } => solve::run(
            &file,
            case,
            &solve::Overrides {
                alpha,
                beta,
                mach,
                controls,
                designs,
                ..trim_targets(targets)
            },
            solve::Listings {
                output,
                force,
                pressures: Some((!json).then_some(format)),
                forces: forces.options(),
                run,
                quiet,
                ..solve::Listings::default()
            },
        ),
        Command::Grid {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            targets,
            designs,
            vary,
            states,
            fast,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            critical_mach,
            forces,
            derivatives,
            printed_moments,
            json,
            progress,
            timing,
            output,
            parquet,
            force,
            quiet,
        } => solve::run(
            &file,
            volar_cli::cli::CaseArg::One(case),
            &solve::Overrides {
                designs,
                ..trim_targets(targets)
            },
            solve::Listings {
                run,
                output,
                force,
                quiet,
                timing,
                polars,
                karman_tsien,
                wave_drag,
                kappa,
                critical_mach,
                forces: forces.options(),
                grid: Some(solve::Grid {
                    axes: vary.into_iter().map(|(n, s)| (n, s.values())).collect(),
                    fast,
                    derivatives,
                    printed_moments,
                    json,
                    progress,
                    states,
                    parquet,
                }),
                ..solve::Listings::default()
            },
        ),
        Command::Response {
            // T3140: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            control,
            gust,
            step,
            doublet,
            damper,
            washout,
            servo,
            time,
            dt,
            degrees,
            approximate,
            rate_terms,
            lag,
            lag_pairs,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            designs,
            forces,
            json,
            quiet,
            output,
            force,
        } => {
            let input = disturbance(control, gust);
            let asked = response::Asked::Time {
                step,
                doublet,
                range: (time, dt),
                damper: damper.map(|(control, state, gain)| response::DamperAsked {
                    control,
                    state,
                    gain,
                    washout,
                    servo,
                }),
            };
            response::run(
                (&file, run.as_deref()),
                case,
                &input,
                &asked,
                (degrees, approximate, rate_terms, &lag_model(lag, lag_pairs)),
                (polars.as_deref(), karman_tsien, wave_drag, kappa),
                (&designs, forces.options()),
                (quiet, json, output.as_deref().map(|p| (p, force))),
            )
        }
        Command::Bode {
            // T3140: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            control,
            gust,
            frequency,
            db,
            summary,
            feedback,
            washout,
            servo,
            degrees,
            approximate,
            rate_terms,
            lag,
            lag_pairs,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            designs,
            forces,
            json,
            quiet,
            output,
            force,
        } => {
            let input = disturbance(control, gust);
            let asked = response::Asked::Frequency {
                list: frequency.0,
                db,
                what: match feedback {
                    Some((state, gain)) => {
                        response::Frequencies::Loop(state, gain, (washout, servo))
                    }
                    None if summary => response::Frequencies::Summary,
                    None => response::Frequencies::Table,
                },
            };
            response::run(
                (&file, run.as_deref()),
                case,
                &input,
                &asked,
                (degrees, approximate, rate_terms, &lag_model(lag, lag_pairs)),
                (polars.as_deref(), karman_tsien, wave_drag, kappa),
                (&designs, forces.options()),
                (quiet, json, output.as_deref().map(|p| (p, force))),
            )
        }
        Command::Modes {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            json,
            eig,
            locus,
            system,
            quiet,
            table,
            conditions,
            levels,
            mass_sensitivities,
            cg_margin,
            margins,
            shapes,
            closed_forms,
            apparent_about_cg,
            order,
            approximate,
            rate_terms,
            lag,
            lag_pairs,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            cl,
            velocity,
            cm_zero,
            roll_zero,
            yaw_zero,
            x_cg,
            designs,
            forces,
            fresh,
            animate,
            dt_frame,
            movie_time,
            output,
            force,
        } => match animate {
            Some(dir) => modes::animate(
                &file,
                (case, run.as_deref(), &designs),
                (&dir, force),
                quiet,
                (dt_frame, movie_time),
            ),
            None => modes::run(
                &file,
                (case, run.as_deref()),
                (
                    json,
                    table,
                    order == volar_cli::cli::ModeOrder::Eispack,
                    conditions,
                    (
                        (levels, mass_sensitivities, cg_margin, margins),
                        (shapes, closed_forms),
                    ),
                ),
                [
                    eig.as_deref().map(|p| (p, force)),
                    locus.as_deref().map(|p| (p, force)),
                    system.as_deref().map(|p| (p, force)),
                ],
                quiet,
                (
                    approximate,
                    rate_terms,
                    &lag_model(lag, lag_pairs),
                    apparent_about_cg,
                    fresh,
                ),
                (polars.as_deref(), karman_tsien, wave_drag, kappa),
                &modes::Targets {
                    cl,
                    velocity,
                    zero_moments: zero_moments(&cm_zero, &roll_zero, &yaw_zero),
                    x_cg,
                    designs,
                    forces: forces.options(),
                },
                output.as_deref().map(|p| (p, force)),
            ),
        },
        Command::Trim {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            quiet,
            output,
            force,
            alpha,
            beta,
            mach,
            controls,
            forces,
            designs,
            max_iterations,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            critical_mach,
            decamber,
            extend_polars,
            static_margin,
            targets,
            convergence,
            trim_convergence,
            whole_angles,
            elements,
            mrf,
            json,
        } => solve::run(
            &file,
            case,
            &solve::Overrides {
                alpha,
                beta,
                mach,
                controls,
                designs,
                static_margin,
                ..trim_targets(targets)
            },
            solve::Listings {
                forces: forces.options(),
                run,
                quiet,
                max_iterations,
                output,
                force,
                elements,
                trim: true,
                trace: !json,
                json,
                mrf,
                polars,
                karman_tsien,
                wave_drag,
                kappa,
                critical_mach,
                decamber,
                extend_polars,
                convergence,
                trim_convergence,
                whole_angle_trim: whole_angles,
                ..Default::default()
            },
        ),
        Command::Shear {
            // T1671: read through volar_cli::mass_file.
            mass: _,
            file,
            case,
            run,
            quiet,
            output,
            force,
            alpha,
            beta,
            mach,
            controls,
            targets,
            designs,
            forces,
            mrf,
            polars,
            karman_tsien,
            wave_drag,
            kappa,
            torsion,
            at,
            json,
        } => solve::run(
            &file,
            case,
            &solve::Overrides {
                alpha,
                beta,
                mach,
                controls,
                designs,
                ..trim_targets(targets)
            },
            solve::Listings {
                run,
                quiet,
                output,
                force,
                forces: forces.options(),
                shear: true,
                listing: vec![volar_aero::Listing::Vm],
                mrf_file: mrf,
                json,
                polars,
                karman_tsien,
                wave_drag,
                kappa,
                torsion: torsion.then(|| at.unwrap_or(0.25)),
                ..Default::default()
            },
        ),
        Command::Sweep {
            summary: Some(csv),
            conditions,
            failed: true,
            ..
        } => sweep::failed_rows(&csv, &conditions),
        Command::Sweep {
            summary: Some(csv),
            conditions,
            best: Some(column),
            greatest,
            between,
            per,
            json,
            ..
        } => sweep::best(
            &csv,
            &conditions,
            (&column, greatest, per.as_deref()),
            between,
            json,
        ),
        Command::Sweep {
            summary: Some(csv),
            conditions,
            first: Some((column, value)),
            between,
            per,
            json,
            ..
        } => sweep::first(
            &csv,
            &conditions,
            (&column, value, per.as_deref()),
            between,
            json,
        ),
        Command::Sweep {
            summary: Some(csv),
            conditions,
            json,
            ..
        } => sweep::summary(&csv, &conditions, json),
        Command::Sweep {
            file: Some(file),
            dry_run: true,
            json,
            ..
        } => sweep::dry_run(&file, json),
        Command::Sweep {
            file: Some(file),
            models: Some(dir),
            force,
            ..
        } => volar_cli::sweep_models::run(&file, &dir, force),
        Command::Sweep {
            file: Some(file),
            failed_parameters: Some(csv),
            ..
        } => sweep::failed_parameters(&file, &csv),
        Command::Sweep {
            file: Some(file),
            sensitivities,
            tol,
            columns,
            sort,
            top,
            doubled,
            fast,
            exact,
            output,
            force,
            quiet,
            json,
            ..
        } if !sensitivities.is_empty() => sweep::sensitivities(
            &file,
            (&sensitivities, &columns),
            (sort.as_deref(), top.map(std::num::NonZeroUsize::get)),
            (tol, (fast || exact).then_some(fast), doubled),
            (output.as_deref(), force),
            (quiet, json),
        ),
        Command::Sweep {
            file,
            fast,
            exact,
            progress,
            output,
            parquet,
            force,
            no_summary,
            rerun_failed,
            json,
            quiet,
            ..
        } => sweep::run(
            &file.expect("clap requires FILE without --summary"),
            if fast {
                Some(true)
            } else if exact {
                Some(false)
            } else {
                None
            },
            progress,
            (output.as_deref(), parquet.as_deref(), force),
            (no_summary, quiet),
            (rerun_failed.as_deref(), json),
        ),
        Command::Replay {
            file,
            keys,
            dir,
            polars,
            check,
            round_off,
            skip_mode_shapes,
            json,
            start_up,
            progress,
        } => replay::run(
            &file,
            &keys,
            (dir.as_deref(), polars),
            check.as_deref(),
            volar_cli::logcheck::Rules {
                round_off,
                skip_mode_shapes,
            },
            (json, start_up, progress),
        ),
        Command::Airfoil {
            designation,
            thickness,
            output,
            points,
            closed_te,
            force,
        } => airfoil::run(
            &designation,
            thickness,
            output.as_deref(),
            usize::from(points),
            closed_te,
            force,
        ),
        Command::Completions { shell } => {
            // T915: the script on stdout, as `volar-xtask assets` writes it.
            let cmd = <Cli as clap::CommandFactory>::command();
            let out = volar_cli::completions::script(shell, cmd);
            if std::io::Write::write_all(&mut volar_cli::output::out(), &out).is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Command::Stl {
            file,
            output,
            format,
            ascii,
            chord_points,
            sharp_te,
            flat_thickness,
            skip,
            body_points,
            scale,
            info,
            json,
            quiet,
        } => stl::run(
            &file,
            output.as_deref(),
            &stl::Options {
                format,
                ascii,
                chord_points,
                sharp_te,
                flat_thickness,
                skip,
                body_points,
                scale,
                info,
                json,
                quiet,
            },
        ),
    }
}

/// The stack of the thread `volar` runs on. Windows gives the main thread
/// 1 MiB, which the subcommands' large stack frames overflowed in debug
/// builds (`volar solve`, CI on #515); Linux and macOS give 8 MiB.
const STACK_BYTES: usize = 64 << 20;

fn main() -> ExitCode {
    // T1716: sweep and replay name their mass file elsewhere; say where
    // instead of clap's "unexpected argument".
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if let Some(why) = volar_cli::cli::refused_mass(&args) {
        volar_cli::tell_line!("{why}");
        return ExitCode::from(2);
    }
    // T3432: what the completion scripts ask, before clap, which would list
    // even a hidden command in them.
    if args
        .first()
        .is_some_and(|w| w == volar_cli::completions::NAMES_COMMAND)
    {
        let Some(names) = volar_cli::completions::names(&args[1..]) else {
            return ExitCode::FAILURE;
        };
        volar_cli::say!("{names}");
        return ExitCode::SUCCESS;
    }
    std::thread::Builder::new()
        .name("volar".into())
        .stack_size(STACK_BYTES)
        .spawn(|| run(Cli::parse()))
        .expect("spawn the volar thread")
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// The rate terms' lag model of `--lag` and `--lag-pairs` (T1332, T1333).
fn lag_model(
    lag: volar_cli::cli::LagAxis,
    pairs: Vec<(String, String)>,
) -> volar_cli::dynamics::LagModel {
    if !pairs.is_empty() {
        volar_cli::dynamics::LagModel::Named(pairs)
    } else if lag == volar_cli::cli::LagAxis::Along {
        volar_cli::dynamics::LagModel::Along
    } else {
        volar_cli::dynamics::LagModel::X
    }
}

/// T3199: `volar trim`'s targets as overrides of the run case.
fn trim_targets(t: volar_cli::cli::TrimArgs) -> solve::Overrides {
    solve::Overrides {
        cl: t.cl,
        velocity: t.velocity,
        load_factor: t.load_factor,
        zero_moments: zero_moments(&t.cm_zero, &t.roll_zero, &t.yaw_zero),
        x_cg: t.x_cg,
        ..Default::default()
    }
}

/// T1631: `volar trim`'s `--cm-zero`, `--roll-zero` and `--yaw-zero`
/// controls with the moment each drives to zero and the option's name.
fn zero_moments(
    cm: &[String],
    roll: &[String],
    yaw: &[String],
) -> Vec<(volar_io::run::tables::Constraint, String, &'static str)> {
    use volar_io::run::tables::Constraint;
    let mut out = Vec::new();
    for (names, c, flag) in [
        (cm, Constraint::PitchMoment, "--cm-zero"),
        (roll, Constraint::RollMoment, "--roll-zero"),
        (yaw, Constraint::YawMoment, "--yaw-zero"),
    ] {
        out.extend(names.iter().map(|n| (c, n.clone(), flag)));
    }
    out
}

/// `--control` or `--gust` of `volar response` and `volar bode`.
fn disturbance(control: Option<String>, gust: Option<String>) -> response::Input {
    match (control, gust) {
        (Some(name), _) => response::Input::Control(name),
        (None, Some(axis)) => response::Input::Gust(
            ["u", "v", "w"]
                .iter()
                .position(|a| *a == axis)
                .expect("clap checked the axis"),
        ),
        (None, None) => unreachable!("clap requires --control or --gust"),
    }
}
