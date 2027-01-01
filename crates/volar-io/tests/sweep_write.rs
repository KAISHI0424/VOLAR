//! T1243: `volar_io::sweep::write_sweep` writes a sweep file back in
//! docs/sweep.md's layout: the documented example and generated files
//! read back equal apart from the line fields (which are the written
//! file's), every number bit for bit, strings with escapes, the exact text
//! of a small file pinned, and writing a read-back file again gives the
//! same bytes.

use proptest::prelude::*;
use volar_io::sweep::{Parameter, Sampling, SweepFile, Values, parse_sweep, write_sweep};

/// The documented example of docs/sweep.md, without its `samples` and
/// `seed` lines (they go with `lhs` only).
fn doc_example() -> String {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let start = page.find("```toml\n").unwrap() + 8;
    let end = start + page[start..].find("```").unwrap();
    page[start..end]
        .lines()
        .filter(|l| !l.starts_with("samples") && !l.starts_with("seed"))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// `f` with the line fields of `text` as written: each `[[parameter]]`
/// header's line and the `columns =` line for every column.
fn with_written_lines(f: &SweepFile, text: &str) -> SweepFile {
    let mut g = f.clone();
    let headers: Vec<usize> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| *l == "[[parameter]]")
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(headers.len(), g.parameters.len());
    for (p, l) in g.parameters.iter_mut().zip(headers) {
        p.line = l;
    }
    let columns = text
        .lines()
        .position(|l| l.starts_with("columns = "))
        .map_or(0, |i| i + 1);
    g.column_lines = vec![columns; g.columns.len()];
    let sens = text
        .lines()
        .position(|l| l.starts_with("sensitivities = "))
        .map_or(0, |i| i + 1);
    g.sensitivity_lines = vec![sens; g.sensitivities.len()];
    let pairs = text
        .lines()
        .position(|l| l.starts_with("lag_pairs = "))
        .map_or(0, |i| i + 1);
    g.lag_pair_lines = vec![pairs; g.mode_system.lag_pairs.len()];
    // T1737: the mass and run keys' lines.
    for (key, line) in [
        ("model = ", &mut g.model_line),
        ("mass = ", &mut g.mass_line),
        ("run = ", &mut g.run_line),
        ("load_factor = ", &mut g.load_factor_line),
        (
            "polars = ",
            g.polars.as_mut().map_or(&mut 0, |p| &mut p.line),
        ),
    ] {
        *line = text
            .lines()
            .position(|l| l.starts_with(key))
            .map_or(0, |i| i + 1);
    }
    if let Some(p) = &mut g.polars {
        let of = |l: &str| l.starts_with("extend_polars = ");
        p.extend_line = text.lines().position(of).map_or(0, |i| i + 1);
    }
    g.max_points_line = text
        .lines()
        .position(|l| l.starts_with("max_points = "))
        .map_or(0, |i| i + 1);
    g
}

/// Bitwise equality of every number (PartialEq takes -0.0 == 0.0).
fn bits(f: &SweepFile) -> Vec<u64> {
    let mut v = Vec::new();
    for p in &f.parameters {
        match &p.values {
            Values::List(xs) => v.extend(xs.iter().map(|x| x.to_bits())),
            Values::Count { start, stop, count } => {
                v.extend([start.to_bits(), stop.to_bits(), *count as u64]);
            }
            Values::Step { start, stop, step } => {
                v.extend([start.to_bits(), stop.to_bits(), step.to_bits()]);
            }
            Values::Bounds { start, stop } => v.extend([start.to_bits(), stop.to_bits()]),
        }
    }
    v.extend(f.load_factor.map(f64::to_bits));
    v
}

fn round_trip(f: &SweepFile) {
    let text = write_sweep(f);
    let g = parse_sweep(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(g, with_written_lines(f, &text), "{text}");
    assert_eq!(bits(&g), bits(f), "{text}");
    assert_eq!(write_sweep(&g), text);
}

#[test]
fn documented_example_round_trips() {
    let f = parse_sweep(&doc_example()).unwrap();
    round_trip(&f);
    let text = write_sweep(&f);
    assert_eq!(
        text,
        "[sweep]\n\
         model = \"b737.avl\"\n\
         mass = \"b737.mass\"\n\
         run = \"b737.run\"\n\
         case = 1\n\
         sampling = \"factorial\"\n\
         max_points = 10000\n\
         \n\
         [[parameter]]\n\
         path = \"alpha\"\n\
         values = [0.0, 2.0, 4.0]\n\
         \n\
         [[parameter]]\n\
         path = \"beta\"\n\
         start = -4.0\n\
         stop = 4.0\n\
         count = 5\n\
         \n\
         [[parameter]]\n\
         path = \"Wing.section2.chord\"\n\
         start = 1.0\n\
         stop = 0.0\n\
         step = -0.25\n\
         \n\
         [output]\n\
         columns = [\"CL\", \"CD\", \"Cm\"]\n\
         csv = \"out.csv\"\n"
    );
}

#[test]
fn small_files_exact() {
    let f = SweepFile {
        model: "a \"b\"\\c\u{1}\u{7f}\té.avl".to_string(),
        mass: None,
        run: None,
        case: None,
        load_factor: Some(-0.5),
        load_factor_line: 0,
        sampling: Sampling::Lhs {
            samples: 4,
            seed: i64::MAX as u64,
        },
        parameters: vec![Parameter {
            path: "x".to_string(),
            values: Values::Bounds {
                start: -1e-300,
                stop: 1e300,
            },
            line: 0,
        }],
        columns: Vec::new(),
        column_lines: Vec::new(),
        sensitivities: Vec::new(),
        sensitivity_lines: Vec::new(),
        sensitivity_control: volar_io::sweep::SensitivityControl::default(),
        csv: None,
        max_points: None,
        max_points_line: 0,
        model_line: 0,
        mass_line: 0,
        run_line: 0,
        fast: Some(true),
        derived: Vec::new(),
        hq: None,
        mode_system: volar_io::sweep::ModeSystem::default(),
        lag_pair_lines: Vec::new(),
        kappa: None,
        polars: None,
    };
    assert_eq!(
        write_sweep(&f),
        "[sweep]\n\
         model = \"a \\\"b\\\"\\\\c\\u0001\\u007F\\té.avl\"\n\
         load_factor = -0.5\n\
         sampling = \"lhs\"\n\
         samples = 4\n\
         seed = 9223372036854775807\n\
         fast = true\n\
         \n\
         [[parameter]]\n\
         path = \"x\"\n\
         start = -1e-300\n\
         stop = 1e300\n"
    );
    round_trip(&f);

    // Only a csv: [output] without columns; zip; tiny and signed numbers.
    let g = SweepFile {
        csv: Some("o.csv".to_string()),
        sampling: Sampling::Zip,
        parameters: vec![Parameter {
            path: "alpha".to_string(),
            values: Values::List(vec![-0.0, 5e-324, 0.1, 1e16, -123.456]),
            line: 0,
        }],
        ..f.clone()
    };
    let text = write_sweep(&g);
    assert!(
        text.ends_with(
            "values = [-0.0, 5e-324, 0.1, 1e16, -123.456]\n\n[output]\ncsv = \"o.csv\"\n"
        ),
        "{text}"
    );
    round_trip(&g);
    assert_eq!(
        parse_sweep(&text).unwrap().parameters[0].values,
        Values::List(vec![-0.0, 5e-324, 0.1, 1e16, -123.456])
    );
    let Values::List(xs) = &parse_sweep(&text).unwrap().parameters[0].values else {
        unreachable!()
    };
    assert!(xs[0].is_sign_negative());
}

#[test]
fn unreadable_files_are_written_as_they_are() {
    let mut f = parse_sweep(&doc_example()).unwrap();
    f.model = String::new();
    assert_eq!(
        parse_sweep(&write_sweep(&f)).unwrap_err().to_string(),
        "line 2: `model` must be a non-empty string"
    );
    let mut f = parse_sweep(&doc_example()).unwrap();
    f.parameters[0].values = Values::List(vec![f64::NAN]);
    assert!(write_sweep(&f).contains("values = [nan]"));
    assert_eq!(
        parse_sweep(&write_sweep(&f)).unwrap_err().to_string(),
        "line 11: `values` must be a finite number"
    );
    let mut f = parse_sweep(&doc_example()).unwrap();
    f.parameters[1].values = Values::Count {
        start: f64::NEG_INFINITY,
        stop: f64::INFINITY,
        count: 2,
    };
    assert!(write_sweep(&f).contains("start = -inf\nstop = inf\n"));
    assert!(parse_sweep(&write_sweep(&f)).is_err());
}

fn finite() -> impl Strategy<Value = f64> {
    prop_oneof![
        any::<f64>().prop_filter("finite", |x| x.is_finite()),
        (-1000i32..1000).prop_map(|n| f64::from(n) / 8.0),
        Just(0.0),
        Just(-0.0),
    ]
}

fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        "[A-Za-z][A-Za-z0-9_.]{0,12}",
        any::<String>().prop_filter("non-empty", |s| !s.is_empty()),
    ]
}

fn values(lhs: bool, zip_len: usize) -> BoxedStrategy<Values> {
    if lhs {
        return (finite(), finite())
            .prop_filter("a < b", |(a, b)| a < b)
            .prop_map(|(start, stop)| Values::Bounds { start, stop })
            .boxed();
    }
    if zip_len > 0 {
        return prop::collection::vec(finite(), zip_len)
            .prop_map(Values::List)
            .boxed();
    }
    prop_oneof![
        prop::collection::vec(finite(), 1..6).prop_map(Values::List),
        (finite(), finite(), 2usize..1000).prop_map(|(start, stop, count)| Values::Count {
            start,
            stop,
            count
        }),
        (finite(), finite(), finite())
            .prop_filter("step points from start to stop", |(a, b, h)| {
                *h != 0.0 && (b - a) * h >= 0.0
            })
            .prop_map(|(start, stop, step)| Values::Step { start, stop, step }),
    ]
    .boxed()
}

fn sweep_file() -> impl Strategy<Value = SweepFile> {
    let sampling = prop_oneof![
        Just(Sampling::Factorial),
        Just(Sampling::Zip),
        (1usize..100, 0..=i64::MAX as u64)
            .prop_map(|(samples, seed)| Sampling::Lhs { samples, seed }),
    ];
    (
        name(),
        prop::option::of(name()),
        prop::option::of(name()),
        prop::option::of(1usize..1000),
        sampling,
        prop::collection::btree_set(name(), 1..5),
        prop::collection::btree_set(name(), 0..5),
        prop::option::of(name()),
        1usize..6,
        (
            prop::option::of(1usize..=i64::MAX as usize),
            prop::option::of(any::<bool>()),
        ),
    )
        .prop_flat_map(
            |(
                model,
                mass,
                run,
                case,
                sampling,
                paths,
                columns,
                csv,
                zip_len,
                (max_points, fast),
            )| {
                let lhs = matches!(sampling, Sampling::Lhs { .. });
                let zip = if sampling == Sampling::Zip {
                    zip_len
                } else {
                    0
                };
                let n = paths.len();
                (
                    Just((
                        model, mass, run, case, sampling, paths, columns, csv, max_points, fast,
                    )),
                    prop::collection::vec(values(lhs, zip), n),
                )
            },
        )
        .prop_map(
            |((model, mass, run, case, sampling, paths, columns, csv, max_points, fast), vals)| {
                SweepFile {
                    model,
                    mass,
                    run,
                    case,
                    load_factor: None,
                    load_factor_line: 0,
                    sampling,
                    parameters: paths
                        .into_iter()
                        .zip(vals)
                        .map(|(path, values)| Parameter {
                            path,
                            values,
                            line: 0,
                        })
                        .collect(),
                    column_lines: vec![0; columns.len()],
                    sensitivities: Vec::new(),
                    sensitivity_lines: Vec::new(),
                    sensitivity_control: volar_io::sweep::SensitivityControl::default(),
                    columns: columns.into_iter().collect(),
                    csv,
                    max_points,
                    max_points_line: 0,
                    model_line: 0,
                    mass_line: 0,
                    run_line: 0,
                    fast,
                    derived: Vec::new(),
                    hq: None,
                    mode_system: volar_io::sweep::ModeSystem::default(),
                    lag_pair_lines: Vec::new(),
                    kappa: None,
                    polars: None,
                }
            },
        )
        // T1905: with or without a category and class.
        .prop_flat_map(|f| {
            (
                Just(f),
                prop::option::of((
                    prop::sample::select(volar_io::sweep::HQ_CATEGORIES.to_vec()),
                    prop::sample::select(volar_io::sweep::HQ_CLASSES.to_vec()),
                )),
            )
        })
        .prop_map(|(mut f, hq)| {
            f.hq = hq.map(|(a, b)| (a.to_string(), b.to_string()));
            f
        })
        // T1603: every set of mode options the parser takes.
        .prop_flat_map(|f| {
            (
                Just(f),
                prop::option::of(any::<bool>()),
                prop::option::of(any::<bool>()),
                prop::option::of(prop::sample::select(volar_io::sweep::LAG_AXES.to_vec())),
                // T2764: or lag pairs, each once.
                prop::collection::btree_set(("[^:]{1,8}", "[^:]{1,8}"), 0..4),
            )
        })
        .prop_map(|(mut f, approximate, rate_terms, lag, pairs)| {
            f.mode_system = volar_io::sweep::ModeSystem {
                approximate,
                rate_terms,
                lag: lag.filter(|_| rate_terms == Some(true)).map(str::to_string),
                lag_pairs: if rate_terms == Some(true) && lag.is_none() {
                    pairs.into_iter().collect()
                } else {
                    Vec::new()
                },
            };
            f
        })
        // T3959: a load factor.
        .prop_flat_map(|f| (Just(f), prop::option::of(-1e300..1e300f64)))
        .prop_map(|(mut f, load_factor)| {
            f.load_factor = load_factor;
            f
        })
        // T2680: a technology factor.
        .prop_flat_map(|f| (Just(f), prop::option::of(1e-300..1e300f64)))
        .prop_map(|(mut f, kappa)| {
            f.kappa = kappa;
            f
        })
        // T2992: section polars with their options, in a file that has
        // nothing they can't go with.
        .prop_flat_map(|f| {
            let polars = (
                "[^\\s]{1,8}",
                any::<bool>(),
                prop::option::of(1e-300..1e300f64),
                any::<bool>(),
            );
            (Just(f), prop::option::of(polars))
        })
        .prop_map(|(mut f, polars)| {
            if let Some((file, karman_tsien, wave_drag, extend)) = polars {
                f.sensitivities.clear();
                f.sensitivity_lines.clear();
                f.sensitivity_control = volar_io::sweep::SensitivityControl::default();
                f.mode_system = volar_io::sweep::ModeSystem::default();
                f.kappa = f.kappa.filter(|_| wave_drag.is_none());
                f.polars = Some(volar_io::sweep::SweepPolars {
                    file,
                    line: 0,
                    karman_tsien,
                    wave_drag,
                    extend,
                    extend_line: 0,
                });
            }
            f
        })
        // T1559: steps for the sensitivity paths, a tolerance, or both.
        .prop_flat_map(|f| {
            let n = f.sensitivities.len();
            (
                Just(f),
                prop::option::of(prop::collection::vec(1e-300..1e300f64, n)),
                prop::option::of(prop::num::f64::POSITIVE | prop::num::f64::SUBNORMAL),
            )
        })
        .prop_map(|(mut f, steps, tol)| {
            if !f.sensitivities.is_empty() {
                f.sensitivity_control = volar_io::sweep::SensitivityControl {
                    steps: steps.unwrap_or_default(),
                    tol: tol.map(f64::abs).filter(|t| t.is_finite() && *t > 0.0),
                };
            }
            f
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn generated_files_round_trip(f in sweep_file()) {
        round_trip(&f);
    }
}
