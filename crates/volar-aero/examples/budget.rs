//! T793 (improvement plan B3d): the cost budget of the fast paths.
//!
//! For b737 and plane it times, in one run on one machine:
//! - the setup without and with the unit velocities (`Prepared::new`, then
//!   `Prepared::unit_velocities`): the fast path switched off and on;
//! - one exact state (`Prepared::solve`) and one fast state
//!   (`Prepared::solve_fast`), the best of several runs;
//! - a 48-state batch (`Prepared::solve_batch`) against 48 exact states;
//! - a decambered state (T1042: `decamber::decamber` with its lattice lift
//!   and sensitivity matrix) against an exact state;
//! - a decambered state past Newton's reach (T2723:
//!   `DecamberOptions::follow`) against an exact state;
//! - the strips' camber solutions (T2709: `Prepared::strip_camber`) against
//!   the setup;
//! - the AIC matrix after the fin moves (T1605: `update_aic` on the fin's
//!   rows and columns) against a full `normalwash_aic`;
//! - a setup after a hinge line moves (T3039: `Prepared::with_moved` with the
//!   first setup's matrices and factors) against a fresh one;
//! - the sensitivities to 16 dimensions of the tail (T3387:
//!   `geomsens::trimmed_sensitivities` fast) against the exact ones;
//! - the velocities of eight states in one pass over the pairs of vortices
//!   (T3581: `velsum::velsum_once_states`) against one state's;
//! - a sensitivity of eight states, and of eight that trim (T3606:
//!   `geomsens::sensitivities_at`, `trimmed_sensitivities_at`), against one
//!   state's.
//!
//! It prints the timings and the ratios, and exits with status 1 when a
//! ratio passes its limit in `tools/bench/budget.txt`. Ratios of timings
//! from one run are what is budgeted, not absolute times, so the limits
//! hold on any runner. `VOLAR_BUDGET_SLOWDOWN_MS=x` adds x ms to every fast
//! state (a sleep inside the timed part): the nightly job runs once with
//! it to show that a slowdown fails the gate.
//!
//! Run: `cargo run --release -p volar-aero --example budget`.

use std::collections::BTreeMap;

/// `sample.ratio = limit` lines; `#` starts a comment.
///
/// # Errors
/// A line that is not `name = positive number`.
fn parse_budget(text: &str) -> Result<BTreeMap<String, f64>, String> {
    let mut out = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("line {}: no '='", i + 1))?;
        let v: f64 = v
            .trim()
            .parse()
            .map_err(|e| format!("line {}: {e}", i + 1))?;
        if v.is_nan() || v <= 0.0 || v.is_infinite() {
            return Err(format!("line {}: a limit must be positive", i + 1));
        }
        out.insert(k.trim().to_string(), v);
    }
    Ok(out)
}

/// The cores that `tools/bench/budget.txt`'s limits are measured on.
const CORES: usize = 4;

/// What a run that passed a limit says when it had fewer `cores` (T3047):
/// some ratios compare work that runs in parallel with work that does not.
fn few_cores_note(cores: usize) -> Option<String> {
    let one = if cores == 1 { "core" } else { "cores" };
    (cores < CORES).then(|| {
        format!(
            "note: this run had {cores} {one}, and the limits are for {CORES}; \
             run it on {CORES} before looking for what got slower"
        )
    })
}

/// The ratios that pass their limits (a missing limit or ratio is a
/// failure too, so the file and the measurements stay in step).
fn over_budget(ratios: &BTreeMap<String, f64>, budget: &BTreeMap<String, f64>) -> Vec<String> {
    let mut out = Vec::new();
    for (k, r) in ratios {
        match budget.get(k) {
            None => out.push(format!("{k}: no limit in the budget file")),
            Some(l) if r.is_nan() || r > l => {
                out.push(format!("{k} = {r:.4} passes its limit {l}"))
            }
            Some(_) => {}
        }
    }
    for k in budget.keys() {
        if !ratios.contains_key(k) {
            out.push(format!("{k}: limited but not measured"));
        }
    }
    out
}

#[cfg(not(test))]
mod run {
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    use volar_aero::{OperatingPoint, Prepared, horseshoes};

    /// The best of `n` timings of `f`.
    fn best(n: usize, mut f: impl FnMut()) -> f64 {
        (0..n)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64()
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// T1003: a grid over 3 Mach numbers x 2 Xref x 41 alphas through
    /// `solve_grid` (fast path: 3 factorized setups, moved to the 2 Xref;
    /// with bodies too since T1006) against as many fresh solves (one fresh
    /// solve timed, times the count).
    fn grid_ratio(
        name: &str,
        case: &volar_io::case::Case,
        mesh: &volar_geom::mesh::Mesh,
        p0: &OperatingPoint,
        d: &[f64],
        slowdown: Duration,
        ratios: &mut BTreeMap<String, f64>,
    ) {
        let dtr = std::f64::consts::PI / 180.0;
        let grid_pts = volar_aero::sweep::grid(
            p0,
            &[
                volar_aero::sweep::SweepAxis {
                    variable: volar_aero::sweep::SweepVariable::Mach,
                    values: vec![0.0, 0.3, 0.6],
                },
                volar_aero::sweep::SweepAxis {
                    variable: volar_aero::sweep::SweepVariable::Xref,
                    values: vec![case.avl.header.xyz_ref[0], case.avl.header.xyz_ref[0] + 0.1],
                },
                volar_aero::sweep::SweepAxis {
                    variable: volar_aero::sweep::SweepVariable::Alpha,
                    values: (0..41)
                        .map(|k| (-10.0 + 0.5 * f64::from(k)) * dtr)
                        .collect(),
                },
            ],
            &case.avl.control_names(),
        )
        .unwrap();
        let fresh = best(2, || {
            drop(volar_aero::solve(&case.avl, mesh, p0, d).unwrap());
        });
        let grid = best(2, || {
            let (r, setups) = volar_aero::sweep::solve_grid(&case.avl, mesh, &grid_pts, d, true);
            assert_eq!((r.len(), setups), (246, 3));
            assert!(r.iter().all(Result::is_ok));
            std::thread::sleep(slowdown * 246);
        });
        println!(
            "{name}: grid of 246 states (3 setups) {:.1} ms; a fresh solve {:.2} ms",
            grid * 1e3,
            fresh * 1e3
        );
        ratios.insert(format!("{name}.grid_vs_fresh"), grid / (fresh * 246.0));
    }

    /// Only the grid ratio, for a sample with bodies (T1006).
    pub fn measure_grid(name: &str, slowdown: Duration, ratios: &mut BTreeMap<String, f64>) {
        let dir = volar_testdata::runs_dir();
        let path = dir.join(format!("{name}.avl"));
        let bytes = std::fs::read(&path).unwrap();
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let case = volar_io::case::load(&path).unwrap();
        let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, latin1).unwrap();
        let h = &case.avl.header;
        let p0 = OperatingPoint {
            alpha: 0.05,
            beta: 0.0,
            wrot: volar_geom::Vec3::new(0.0, 0.0, 0.0),
            delcon: vec![0.0; mesh.n_controls],
            mach: h.mach,
            xyz_ref: h.xyz_ref,
            cdref: h.cdp_used(),
        };
        let d = vec![0.0; mesh.n_designs];
        grid_ratio(name, &case, &mesh, &p0, &d, slowdown, ratios);
    }

    /// T3637: a b737 sweep over five places of the center of gravity over the
    /// same sweep at one, for a direct state, a trimmed one and a fast chain
    /// of four fin positions. Each place with a matrix of its own would take
    /// four to five times as long (3.7, 4.8 and 4.6 before T3628).
    pub fn measure_places(slowdown: Duration, ratios: &mut BTreeMap<String, f64>) {
        let dir = std::env::temp_dir().join(format!("volar-budget-cg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (from, to) in [
            ("b737.avl", "b737.avl"),
            ("a1.dat", "a1.dat"),
            // Beside the model it would trim the other sweeps too.
            ("b737.run", "trims.run"),
        ] {
            std::fs::copy(volar_testdata::runs_dir().join(from), dir.join(to)).unwrap();
        }
        let alpha = "[[parameter]]\npath = 'alpha'\nvalues = [2]\n";
        let fin = "[[parameter]]\npath = 'Fin.translate_x'\nvalues = [0, 0.5, 1, 1.5]\n";
        for (what, head, more) in [
            ("states", "", alpha.to_string()),
            ("trims", "run = 'trims.run'\ncase = 1", String::new()),
            ("chains", "fast = true", format!("{fin}{alpha}")),
        ] {
            let [one, five] = [(1, "54"), (5, "50, 52, 54, 56, 58")].map(|(n, places)| {
                let file = dir.join("places.toml");
                let text = format!(
                    "[sweep]\nmodel = 'b737.avl'\n{head}\n\
                     [[parameter]]\npath = 'X_cg'\nvalues = [{places}]\n{more}"
                );
                std::fs::write(&file, text).unwrap();
                let axes = volar_aero::exec::AxisOptions::default();
                best(5, || {
                    let csv = volar_aero::sweep::run_sweep_file(&file, axes, None).unwrap();
                    let rows = n * if what == "chains" { 4 } else { 1 };
                    // No error in the last column of any row.
                    assert_eq!(
                        csv.lines().skip(1).filter(|r| r.ends_with(',')).count(),
                        rows
                    );
                    std::thread::sleep(slowdown * n as u32);
                })
            });
            println!(
                "b737: {what} at five centers of gravity {:.0} ms, at one {:.0} ms",
                five * 1e3,
                one * 1e3
            );
            ratios.insert(format!("b737.five_places_{what}_vs_one"), five / one);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T3239: a b737 sweep over eight twists of the wing (a design variable
    /// added to its sections) over the same sweep at one, for a direct state,
    /// a trimmed one and a fast direct one. They share one setup (T1280,
    /// T3238): with one each, as eight Mach numbers have, eight would take
    /// 5.2, 7.6 and 5.5 times as long as one.
    pub fn measure_designs(slowdown: Duration, ratios: &mut BTreeMap<String, f64>) {
        let dir = std::env::temp_dir().join(format!("volar-budget-twist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let runs = volar_testdata::runs_dir();
        let model = std::fs::read_to_string(runs.join("b737.avl")).unwrap();
        let section = "AFILE\na1.dat\n";
        let model = model.replace("\r\n", "\n");
        assert!(model.matches(section).count() > 3);
        let designed = format!("{section}DESIGN\ntwist 1.0\n");
        std::fs::write(dir.join("b737.avl"), model.replace(section, &designed)).unwrap();
        std::fs::copy(runs.join("a1.dat"), dir.join("a1.dat")).unwrap();
        // Beside the model it would trim the other sweeps too.
        std::fs::copy(runs.join("b737.run"), dir.join("trims.run")).unwrap();
        for (what, head) in [
            ("states", ""),
            ("trims", "run = 'trims.run'\ncase = 1"),
            ("fast", "fast = true"),
        ] {
            let [one, eight] =
                [(1, "0.5"), (8, "-2, -1.5, -1, -0.5, 0.5, 1, 1.5, 2")].map(|(n, twists)| {
                    let file = dir.join("twists.toml");
                    let text = format!(
                        "[sweep]\nmodel = 'b737.avl'\n{head}\n\
                     [[parameter]]\npath = 'twist'\nvalues = [{twists}]\n"
                    );
                    std::fs::write(&file, text).unwrap();
                    let axes = volar_aero::exec::AxisOptions::default();
                    best(5, || {
                        let csv = volar_aero::sweep::run_sweep_file(&file, axes, None).unwrap();
                        // No error in the last column of any row.
                        let solved = csv.lines().skip(1).filter(|r| r.ends_with(',')).count();
                        assert_eq!(solved, n);
                        std::thread::sleep(slowdown * n as u32);
                    })
                });
            println!(
                "b737: {what} at eight twists {:.0} ms, at one {:.0} ms",
                eight * 1e3,
                one * 1e3
            );
            ratios.insert(format!("b737.eight_designs_{what}_vs_one"), eight / one);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub fn measure(name: &str, slowdown: Duration, ratios: &mut BTreeMap<String, f64>) {
        let dir = volar_testdata::runs_dir();
        let path_avl = dir.join(format!("{name}.avl"));
        let bytes = std::fs::read(&path_avl).unwrap();
        let latin1 = volar_io::text::decode(&bytes).latin1;
        let case = volar_io::case::load(&path_avl).unwrap();
        let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, latin1).unwrap();
        let h = &case.avl.header;
        let new = || Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
        let setup_off = best(3, || drop(new()));
        let setup_on = best(3, || {
            let p = new();
            let _ = p.unit_velocities();
        });
        let prep = new();
        let _ = prep.unit_velocities();
        let dtr = std::f64::consts::PI / 180.0;
        let points: Vec<OperatingPoint> = (0..48)
            .map(|k| OperatingPoint {
                alpha: (-4.0 + 0.25 * k as f64) * dtr,
                beta: ((k % 7) as f64 - 3.0) * dtr,
                wrot: volar_geom::Vec3::new(0.001 * (k % 5) as f64, -0.002, 0.001),
                delcon: (0..mesh.n_controls)
                    .map(|n| (k + n) as f64 % 9.0 - 4.0)
                    .collect(),
                mach: h.mach,
                xyz_ref: h.xyz_ref,
                cdref: h.cdp_used(),
            })
            .collect();
        let d = vec![0.0; mesh.n_designs];
        let p0 = &points[7];
        let exact = best(5, || drop(prep.solve(&case.avl, &mesh, p0, &d).unwrap()));
        let fast = best(21, || {
            drop(prep.solve_fast(&case.avl, &mesh, p0, &d).unwrap());
            std::thread::sleep(slowdown);
        });
        let batch = best(5, || {
            let r = prep.solve_batch(&case.avl, &mesh, &points, &d);
            assert!(r.iter().all(Result::is_ok));
            std::thread::sleep(slowdown * 48);
        });
        let exact_all = exact * points.len() as f64;
        grid_ratio(name, &case, &mesh, p0, &d, slowdown, ratios);
        println!(
            "{name}: {} vortices; setup {:.1} ms without, {:.1} ms with unit velocities; \
             exact state {:.3} ms, fast state {:.3} ms; 48 states {:.2} ms ({:.0} states/s)",
            horseshoes(&mesh).len(),
            setup_off * 1e3,
            setup_on * 1e3,
            exact * 1e3,
            fast * 1e3,
            batch * 1e3,
            points.len() as f64 / batch
        );
        // T1088: a 25-alpha sweep with section polars (one table on every
        // section, `solve_batch_with_polars`) against the same sweep
        // without polars (both exact states, in parallel).
        let table = volar_io::polar::read_polar_csv(
            "re,mach,alpha,cl,cd,cm\n\
             1e5,0,-6,-0.4,0.014,-0.03\n1e5,0,10,1.1,0.024,-0.06\n\
             1e7,0,-6,-0.45,0.006,-0.035\n1e7,0,10,1.2,0.010,-0.065\n",
        )
        .unwrap();
        let polars = volar_aero::polar::SpanPolars {
            sweep_cos: None,
            karman_tsien: false,
            wave_drag: None,
            tables: vec![table],
            sections: case
                .avl
                .surfaces
                .iter()
                .map(|s| vec![Some(0); s.sections.len()])
                .collect(),
        };
        let re = vec![1e6; mesh.strips.len()];
        let sweep_pts: Vec<OperatingPoint> = (0..25)
            .map(|k| OperatingPoint {
                alpha: (-4.0 + 0.5 * f64::from(k)) * dtr,
                ..points[0].clone()
            })
            .collect();
        let sweep = |polars: Option<&volar_aero::polar::SpanPolars>| {
            let r = volar_aero::polar::solve_batch_with_polars(
                &prep, &case.avl, &mesh, &sweep_pts, &d, polars, &re,
            );
            assert!(r.iter().all(Result::is_ok));
        };
        let with_polars = best(3, || {
            sweep(Some(&polars));
            std::thread::sleep(slowdown * 25);
        });
        let without = best(3, || sweep(None));
        println!(
            "{name}: 25-alpha sweep {:.1} ms with section polars, {:.1} ms without",
            with_polars * 1e3,
            without * 1e3
        );
        ratios.insert(format!("{name}.polar_sweep"), with_polars / without);
        // T1042 (plan D9): a decambered state (lattice lift, sensitivity
        // matrix at the state, Newton from the previous state's
        // decambering) over an exact state, as the mean over an 11-state
        // alpha sweep (0 to 10 deg) with a smooth nonlinear section polar
        // on every strip. The strips' camber solutions are setup, not
        // timed per state.
        let camber = prep.strip_camber(&mesh).unwrap();
        // T2709: that setup over the model's own; b737 only (plane's takes
        // about a millisecond).
        if name == "b737" {
            let camber_setup = best(3, || {
                std::hint::black_box(prep.strip_camber(&mesh).unwrap());
            });
            println!(
                "{name}: strip camber setup {:.1} ms, setup {:.1} ms",
                camber_setup * 1e3,
                setup_off * 1e3
            );
            ratios.insert(
                format!("{name}.strip_camber_vs_setup"),
                camber_setup / setup_off,
            );
        }
        let rows: Vec<f64> = (-15..=25).map(f64::from).collect();
        let lift = |a: f64| {
            let r = a.to_radians();
            0.2 + 5.7 * r - 9.0 * r * r * r
        };
        let set = volar_io::polar::PolarSet {
            reynolds: 1e6,
            mach: 0.0,
            alpha: rows.clone(),
            cl: rows.iter().map(|&a| lift(a)).collect(),
            cd: vec![0.01; rows.len()],
            cm: vec![0.0; rows.len()],
        };
        let sections =
            vec![Some(volar_aero::decamber::StripSection::new(set).unwrap()); mesh.strips.len()];
        let decambered = || {
            let mut start = vec![0.0; mesh.strips.len()];
            for k in 0..=10 {
                let p = OperatingPoint {
                    alpha: f64::from(k) * dtr,
                    ..points[0].clone()
                };
                let cl0 = prep.strip_cl0(&mesh, &p, &d);
                let s = camber.matrix(&mesh, volar_aero::vinfab(p.alpha, p.beta).v, p.wrot);
                let r = volar_aero::decamber::decamber(
                    &cl0,
                    &s,
                    &sections,
                    &start,
                    volar_aero::decamber::DecamberOptions::default(),
                )
                .unwrap_or_else(|e| panic!("{name} at {k} deg: {e}"));
                start = r.delta;
                std::thread::sleep(slowdown);
            }
        };
        let decamber_state = best(3, decambered) / 11.0;
        println!(
            "{name}: a decambered state {:.3} ms ({} strips)",
            decamber_state * 1e3,
            mesh.strips.len()
        );
        ratios.insert(format!("{name}.decamber_vs_exact"), decamber_state / exact);
        // T2723: the first state that Newton's steps don't reach, found by
        // following the strips' equations through the polar's rows (T1590),
        // with a polar that peaks at 22.5 deg; b737 only, whose 137 strips
        // make it slow.
        if name == "b737" {
            let set = volar_io::polar::PolarSet {
                reynolds: 1e6,
                mach: 0.0,
                alpha: (-22..=40).map(f64::from).collect(),
                cl: (-22..=40)
                    .map(|a| 1.5 * (4.0 * f64::from(a).to_radians()).sin())
                    .collect(),
                cd: vec![0.01; 63],
                cm: vec![0.0; 63],
            };
            // T4057: one strip's stall a hair's breadth off its mirror
            // image's, for which the whole wing has to be followed.
            let mut other = set.clone();
            other.cl[44] += 1e-9;
            let [section, other] =
                [set, other].map(|s| volar_aero::decamber::StripSection::new(s).unwrap());
            let sections = vec![Some(section); mesh.strips.len()];
            let straight = OperatingPoint {
                beta: 0.0,
                wrot: volar_geom::Vec3::new(0.0, 0.0, 0.0),
                delcon: vec![0.0; mesh.n_controls],
                ..points[0].clone()
            };
            let state = |at: &OperatingPoint, sections: &[_], deg: u8, start: &[f64], follow| {
                let p = OperatingPoint {
                    alpha: f64::from(deg) * dtr,
                    ..at.clone()
                };
                let cl0 = prep.strip_cl0(&mesh, &p, &d);
                let s = camber.matrix(&mesh, volar_aero::vinfab(p.alpha, p.beta).v, p.wrot);
                let opts = volar_aero::decamber::DecamberOptions {
                    follow,
                    ..volar_aero::decamber::DecamberOptions::default()
                };
                volar_aero::decamber::decamber(&cl0, &s, sections, start, opts)
            };
            let first_past = |at: &OperatingPoint, sections: &[_]| {
                let mut start = vec![0.0; mesh.strips.len()];
                let mut first = 0;
                while let Ok(r) = state(at, sections, first, &start, false) {
                    start = r.delta;
                    first += 1;
                }
                (first, start)
            };
            let time = |at: &OperatingPoint, sections: &[_], (first, start): &(u8, Vec<f64>)| {
                best(3, || {
                    let r = state(at, sections, *first, start, true);
                    drop(r.unwrap_or_else(|e| panic!("{name} at {first} deg: {e}")));
                    std::thread::sleep(slowdown);
                })
            };
            let past = first_past(&points[0], &sections);
            let followed = time(&points[0], &sections, &past);
            let first = past.0;
            println!(
                "{name}: the first state past Newton's reach, {first} deg, {:.1} ms",
                followed * 1e3
            );
            ratios.insert(format!("{name}.follow_vs_exact"), followed / exact);
            // T4057: without sideslip the path is that of one half (T4056).
            // The fin and the body's upright strips have no mirror image, but
            // rest (T4064); followed too they would take ten times as long,
            // so the whole wing goes without them.
            let mut lying = sections.clone();
            for (section, strip) in lying.iter_mut().zip(&mesh.strips) {
                if strip.le.y == 0.0 {
                    *section = None;
                }
            }
            let past = first_past(&straight, &lying);
            lying[0] = Some(other);
            let [half, whole] = [&sections, &lying].map(|s| time(&straight, s, &past));
            println!(
                "{name}: without sideslip at {} deg, {:.1} ms by one half, {:.1} ms by both",
                past.0,
                half * 1e3,
                whole * 1e3
            );
            ratios.insert(format!("{name}.follow_half_vs_whole"), half / whole);
        }
        // T1605 (plan B8a): the AIC matrix after the fin moves, by
        // updating its rows and columns over a full assembly.
        let fin = if name == "b737" { "Fin" } else { "FIN" };
        let path = format!("{fin}.translate_x");
        let mut moved = case.avl.clone();
        let x = volar_io::avl::model_value(&moved, &path).unwrap();
        volar_io::avl::set_model_value(&mut moved, &path, x + 0.1).unwrap();
        let moved_mesh = volar_geom::mesh::Mesh::from_avl(&moved, &dir, latin1).unwrap();
        let beta = volar_aero::prandtl_glauert(h.mach).unwrap();
        let (planes, core) = (volar_aero::image_planes(h), volar_aero::core_size(h));
        let full = best(3, || {
            drop(volar_aero::normalwash_aic(
                &moved_mesh,
                beta,
                &planes,
                &core,
            ));
        });
        let changed = volar_aero::changed_vortices(&mesh, &moved_mesh).unwrap();
        // The update in place (the copy of the old matrix is not timed).
        let mut a = prep.aic().clone();
        let updated = best(3, || {
            volar_aero::update_aic(&mut a, &moved_mesh, beta, &planes, &core, &changed);
            std::thread::sleep(slowdown);
        });
        println!(
            "{name}: AIC after the fin moves {:.2} ms updated ({} of {} vortices), {:.2} ms in full",
            updated * 1e3,
            changed.len(),
            mesh.vortices.len(),
            full * 1e3
        );
        ratios.insert(format!("{name}.aic_update_vs_full"), updated / full);
        // T3039: a hinge line moves no vortex, so the moved setup shares the
        // matrices and the factors and solves only the unit solutions.
        if name == "b737" {
            let hinge = "Stab.section1.elevator.xhinge";
            let x = volar_io::avl::model_value(&case.avl, hinge).unwrap();
            let mut f = case.avl.clone();
            volar_io::avl::set_model_value(&mut f, hinge, x + 0.01).unwrap();
            let m = volar_geom::mesh::Mesh::from_avl(&f, &dir, latin1).unwrap();
            let shared = best(3, || {
                std::hint::black_box(prep.with_moved(&mesh, &f, &m).unwrap());
                std::thread::sleep(slowdown);
            });
            println!(
                "{name}: setup after a hinge line moves {:.1} ms, fresh {:.1} ms",
                shared * 1e3,
                setup_off * 1e3
            );
            ratios.insert(format!("{name}.hinge_setup_vs_fresh"), shared / setup_off);
        }
        // T3586: the velocities of eight states in one pass (T3581) against
        // one state's. Eight passes would show as a ratio of 8.
        if name == "b737" {
            use volar_aero::velsum::velsum_once_states;
            let units: [Vec<f64>; 6] = std::array::from_fn(|u| prep.unit_gamma(u).to_vec());
            let controls: Vec<_> = (0..mesh.n_controls)
                .map(|k| prep.control_gammas(k).clone())
                .collect();
            let none = vec![0.0; mesh.n_controls];
            let at = |k: u8| {
                let flow = volar_aero::gamsum::Flow {
                    vinf: volar_geom::Vec3::new(1.0, 0.0, 0.01 * f64::from(k)),
                    wrot: volar_geom::Vec3::ZERO,
                };
                let circ = volar_aero::gamsum::gamsum(&units, &controls, &[], &none, &[], &flow);
                (circ, flow)
            };
            let states: Vec<_> = (0..8).map(at).collect();
            let states: Vec<_> = states.iter().map(|(c, f)| (c, f)).collect();
            let options = (beta, &planes, &core);
            let [one, eight] = [1, 8].map(|n| {
                best(5, || {
                    let some = &states[..n];
                    std::hint::black_box(velsum_once_states(&mesh, options, some, None));
                    std::thread::sleep(slowdown);
                })
            });
            println!(
                "{name}: velocities of eight states in a pass {:.1} ms, of one {:.1} ms",
                eight * 1e3,
                one * 1e3
            );
            ratios.insert(format!("{name}.eight_states_vs_one"), eight / one);
        }
        // T1561: every unit, control and design right-hand side solved with
        // the stored factors (T1292) against building the factors. A
        // second factorization in there would show as a ratio past 1.
        if name == "b737" {
            let aic = prep.aic();
            let mut lu = None;
            let factor = best(5, || {
                lu = Some(volar_aero::Lu::from_rows(aic.n, &aic.matrix).unwrap());
            });
            let lu = lu.unwrap();
            let units = best(5, || {
                drop(
                    volar_aero::all_unit_solutions_from_lu(&mesh, aic, &lu, h.xyz_ref, None)
                        .unwrap(),
                );
                std::thread::sleep(slowdown);
            });
            println!(
                "{name}: {} unit solutions {:.1} ms with the factors, LU {:.1} ms",
                6 + mesh.n_controls + mesh.n_designs,
                units * 1e3,
                factor * 1e3
            );
            ratios.insert(format!("{name}.unit_solutions_vs_lu"), units / factor);
        }
        // T1609 (plan B8b): a 20-point sweep of the fin's x on the fast
        // path, its setups chained through the first one's bordered
        // factors, over 20 fresh one-point fast sweeps (b737 only: plane's
        // setup is too small to gain).
        if name == "b737" {
            let x0 = volar_io::avl::model_value(&case.avl, &path).unwrap();
            let xs: Vec<String> = (0..20)
                .map(|k| format!("{}", x0 + 0.05 * f64::from(k)))
                .collect();
            // b737.avl alone: its run file's cases are trimmed.
            let tmp = std::env::temp_dir().join(format!("volar-budget-{}", std::process::id()));
            std::fs::create_dir_all(&tmp).unwrap();
            std::fs::copy(&path_avl, tmp.join("b737.avl")).unwrap();
            let alone = volar_io::case::load(&tmp.join("b737.avl")).unwrap();
            let _ = std::fs::remove_dir_all(&tmp);
            let n = case.avl.control_names().len();
            let base = volar_aero::exec::case_values(&alone.run, h, n, 0).unwrap();
            let s = volar_io::sweep::parse_sweep(&format!(
                "[sweep]\nmodel = 'b737.avl'\n[[parameter]]\npath = '{path}'\nvalues = [{}]\n",
                xs.join(",")
            ))
            .unwrap();
            let one = volar_io::sweep::parse_sweep(
                "[sweep]\nmodel = 'b737.avl'\n[[parameter]]\npath = 'alpha'\nvalues = [0]\n",
            )
            .unwrap();
            let axes = volar_aero::exec::AxisOptions::default();
            let chain = best(1, || {
                volar_aero::sweep::sweep_file_csv_models_with(
                    &s,
                    &case.avl,
                    &mesh,
                    &dir,
                    latin1,
                    &base,
                    &d,
                    axes,
                    true,
                    &mut |_, _| {},
                )
                .unwrap();
                std::thread::sleep(slowdown * 20);
            });
            let fresh = best(1, || {
                for x in &xs {
                    let mut f = case.avl.clone();
                    volar_io::avl::set_model_value(&mut f, &path, x.parse().unwrap()).unwrap();
                    let m = volar_geom::mesh::Mesh::from_avl(&f, &dir, latin1).unwrap();
                    volar_aero::sweep::sweep_file_csv(&one, &f, &m, &base, &d, axes, true).unwrap();
                }
            });
            println!(
                "{name}: 20-point fin sweep {:.2} s chained, {:.2} s fresh",
                chain, fresh
            );
            ratios.insert(format!("{name}.moved_sweep_vs_fresh"), chain / fresh);
            // T3387: the trimmed sensitivities to 16 dimensions of the
            // tail, from the base setup's factors over each side's own.
            let (n, header) = (case.avl.control_names().len(), &case.avl.header);
            let trimmed = volar_aero::exec::case_constraints(&case.run, header, n, 0).unwrap();
            let paths: Vec<_> = [
                "Stab.section2",
                "Stab.section3",
                "Fin.section1",
                "Fin.section2",
            ]
            .iter()
            .flat_map(|s| ["xle", "yle", "zle", "chord"].map(|k| (format!("{s}.{k}"), None)))
            .collect();
            let time = |fast: bool| {
                best(1, || {
                    let tol = Some(1e-6);
                    let s = volar_aero::geomsens::trimmed_sensitivities(
                        &case.avl, &dir, latin1, &trimmed, &d, &paths, tol, axes, fast,
                    )
                    .unwrap();
                    assert!(s.iter().all(|s| s.derivatives.is_ok()));
                    if fast {
                        std::thread::sleep(slowdown * 64);
                    }
                })
            };
            let (quick, exact) = (time(true), time(false));
            println!("{name}: 16 sensitivities {quick:.2} s fast, {exact:.2} s exact");
            ratios.insert(format!("{name}.sensitivities_vs_exact"), quick / exact);
            // T3606: the sensitivities of eight states share the setups of
            // the path's sides (T1611, T3601); taken one after another they
            // would be eight times one state's.
            let path = [("Stab.angle".to_string(), None)];
            let states: Vec<_> = (0..8)
                .map(|k| {
                    let mut c = base.clone();
                    c.alpha = f64::from(k) - 2.0;
                    c
                })
                .collect();
            let to_trim: Vec<_> = (0..8)
                .map(|k| {
                    let mut c = trimmed.clone();
                    // Alpha for a lift.
                    (c.icon[0], c.conval[5]) = (6, 0.2 + 0.05 * f64::from(k));
                    (c, d.clone())
                })
                .collect();
            let [one, eight] = [1, 8].map(|n| {
                let fixed = best(3, || {
                    let s = volar_aero::geomsens::sensitivities_at(
                        &case.avl,
                        &dir,
                        latin1,
                        &states[..n],
                        &d,
                        &path,
                        axes,
                        true,
                    );
                    assert!(s.unwrap().iter().all(|s| s[0].derivatives.is_ok()));
                    std::thread::sleep(slowdown * 16);
                });
                let trims = best(3, || {
                    let s = volar_aero::geomsens::trimmed_sensitivities_at(
                        &case.avl,
                        &dir,
                        latin1,
                        &to_trim[..n],
                        &path,
                        None,
                        axes,
                        true,
                    );
                    assert!(s.unwrap().iter().all(|s| s[0].derivatives.is_ok()));
                    std::thread::sleep(slowdown * 16);
                });
                [fixed, trims]
            });
            for (what, k) in [("state", 0), ("trim", 1)] {
                println!(
                    "{name}: a sensitivity of eight {what}s {:.2} s, of one {:.2} s",
                    eight[k], one[k]
                );
                ratios.insert(
                    format!("{name}.eight_{what}s_sensitivity_vs_one"),
                    eight[k] / one[k],
                );
            }
        }
        ratios.insert(format!("{name}.fast_vs_exact"), fast / exact);
        ratios.insert(format!("{name}.setup_with_fast"), setup_on / setup_off);
        ratios.insert(format!("{name}.batch_vs_exact"), batch / exact_all);
    }
}

#[cfg(not(test))]
fn main() {
    let root = volar_testdata::workspace_root();
    let text = std::fs::read_to_string(root.join("tools/bench/budget.txt")).unwrap();
    let budget = parse_budget(&text).unwrap_or_else(|e| panic!("tools/bench/budget.txt: {e}"));
    let slowdown_ms = std::env::var("VOLAR_BUDGET_SLOWDOWN_MS")
        .ok()
        .map_or(0.0, |v| {
            v.parse::<f64>()
                .expect("VOLAR_BUDGET_SLOWDOWN_MS: a number")
        });
    let slowdown = std::time::Duration::from_secs_f64(slowdown_ms / 1e3);
    if cfg!(debug_assertions) {
        eprintln!("note: a debug build; run with --release for meaningful numbers");
    }
    let mut ratios = BTreeMap::new();
    for name in ["b737", "plane"] {
        run::measure(name, slowdown, &mut ratios);
    }
    run::measure_grid("bd", slowdown, &mut ratios);
    run::measure_places(slowdown, &mut ratios);
    run::measure_designs(slowdown, &mut ratios);
    for (k, r) in &ratios {
        let limit = budget
            .get(k)
            .map_or_else(|| "none".to_string(), f64::to_string);
        println!("{k} = {r:.4} (limit {limit})");
    }
    let over = over_budget(&ratios, &budget);
    if over.is_empty() {
        println!("within budget");
    } else {
        for o in &over {
            eprintln!("over budget: {o}");
        }
        if let Some(note) = few_cores_note(rayon::current_num_threads()) {
            eprintln!("{note}");
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, f64)]) -> BTreeMap<String, f64> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn the_budget_file_parses() {
        let text = std::fs::read_to_string(
            volar_testdata::workspace_root().join("tools/bench/budget.txt"),
        )
        .unwrap();
        let b = parse_budget(&text).unwrap();
        assert_eq!(b.len(), 31);
        for what in ["states", "trims", "chains"] {
            assert!(b.contains_key(&format!("b737.five_places_{what}_vs_one")));
        }
        for what in ["states", "trims", "fast"] {
            assert!(b.contains_key(&format!("b737.eight_designs_{what}_vs_one")));
        }
        assert!(b.contains_key("bd.grid_vs_fresh"));
        assert!(b.contains_key("b737.moved_sweep_vs_fresh"));
        assert!(b.contains_key("b737.sensitivities_vs_exact"));
        assert!(b.contains_key("b737.eight_states_vs_one"));
        assert!(b.contains_key("b737.eight_states_sensitivity_vs_one"));
        assert!(b.contains_key("b737.eight_trims_sensitivity_vs_one"));
        assert!(b.contains_key("b737.unit_solutions_vs_lu"));
        assert!(b.contains_key("b737.strip_camber_vs_setup"));
        assert!(b.contains_key("b737.follow_vs_exact"));
        assert!(b["b737.follow_half_vs_whole"] < 1.0);
        assert!(b.contains_key("b737.hinge_setup_vs_fresh"));
        for s in ["b737", "plane"] {
            for r in [
                "fast_vs_exact",
                "setup_with_fast",
                "batch_vs_exact",
                "grid_vs_fresh",
                "polar_sweep",
                "decamber_vs_exact",
                "aic_update_vs_full",
            ] {
                assert!(b.contains_key(&format!("{s}.{r}")), "{s}.{r}");
            }
        }
    }

    #[test]
    fn a_run_on_fewer_cores_says_so() {
        for (cores, words) in [(1, "1 core, and"), (3, "3 cores, and")] {
            let note = few_cores_note(cores).unwrap();
            assert!(note.starts_with(&format!("note: this run had {words} the limits are for 4;")));
        }
        assert_eq!((few_cores_note(4), few_cores_note(64)), (None, None));
    }

    #[test]
    fn bad_lines_are_refused() {
        assert!(parse_budget("a.b 1").unwrap_err().contains("line 1"));
        assert!(parse_budget("# c\na.b = x").unwrap_err().contains("line 2"));
        assert!(parse_budget("a.b = 0").is_err());
        assert!(parse_budget("a.b = -1").is_err());
        assert!(parse_budget("a.b = nan").is_err());
        assert!(parse_budget("a.b = inf").is_err());
        assert_eq!(parse_budget("a.b = 2 # two").unwrap(), map(&[("a.b", 2.0)]));
    }

    #[test]
    fn a_ratio_over_its_limit_fails() {
        let b = map(&[("x.r", 0.1), ("x.s", 2.0)]);
        assert!(over_budget(&map(&[("x.r", 0.1), ("x.s", 1.9)]), &b).is_empty());
        let o = over_budget(&map(&[("x.r", 0.1001), ("x.s", 1.9)]), &b);
        assert_eq!(o.len(), 1, "{o:?}");
        assert!(o[0].starts_with("x.r"));
        // A NaN ratio, an unlimited ratio and an unmeasured limit fail.
        let nan = over_budget(&map(&[("x.r", f64::NAN), ("x.s", 1.0)]), &b);
        assert_eq!(nan.len(), 1);
        let extra = over_budget(&map(&[("x.r", 0.0), ("x.s", 1.0), ("y", 1.0)]), &b);
        assert_eq!(extra.len(), 1);
        assert_eq!(over_budget(&map(&[("x.r", 0.0)]), &b).len(), 1);
    }
}
