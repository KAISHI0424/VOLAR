//! T1249: `SweepFile::point_count` equals `points().len()` on generated
//! refusal-free files small enough to build (all three samplings, lists,
//! counts and steps, read through `parse_sweep`), and gives `None` for a
//! factorial product or a step count past `usize::MAX` without building
//! anything.

use proptest::prelude::*;
use volar_io::sweep::{Parameter, Sampling, SweepFile, Values, parse_sweep, write_sweep};

fn file(sampling: Sampling, values: Vec<Values>) -> SweepFile {
    SweepFile {
        model: "m.avl".to_string(),
        mass: None,
        run: None,
        case: None,
        load_factor: None,
        load_factor_line: 0,
        sampling,
        parameters: values
            .into_iter()
            .enumerate()
            .map(|(i, values)| Parameter {
                path: format!("p{i}"),
                values,
                line: 0,
            })
            .collect(),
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
        fast: None,
        derived: Vec::new(),
        hq: None,
        mode_system: volar_io::sweep::ModeSystem::default(),
        lag_pair_lines: Vec::new(),
        kappa: None,
        polars: None,
    }
}

#[test]
fn hand_counts() {
    let list = Values::List(vec![1.0, 2.0, 3.0]);
    let count = Values::Count {
        start: 0.0,
        stop: 1.0,
        count: 4,
    };
    // 0, 0.1, ..., 1.0 reached by rounding: 11 values.
    let step = Values::Step {
        start: 0.0,
        stop: 1.0,
        step: 0.1,
    };
    let f = file(Sampling::Factorial, vec![list.clone(), count, step]);
    assert_eq!(f.point_count(), Some(3 * 4 * 11));
    assert_eq!(f.points().len(), 132);
    let z = file(
        Sampling::Zip,
        vec![list.clone(), Values::List(vec![0.0; 3])],
    );
    assert_eq!(z.point_count(), Some(3));
    let l = file(
        Sampling::Lhs {
            samples: 17,
            seed: 3,
        },
        vec![Values::Bounds {
            start: 0.0,
            stop: 1.0,
        }],
    );
    assert_eq!(l.point_count(), Some(17));
    assert_eq!(l.points().len(), 17);
}

#[test]
fn too_large_is_none() {
    let big = Values::Count {
        start: 0.0,
        stop: 1.0,
        count: usize::MAX / 2 + 1,
    };
    let f = file(
        Sampling::Factorial,
        vec![big.clone(), Values::List(vec![0.0, 1.0])],
    );
    assert_eq!(f.point_count(), None);
    // One factor less fits.
    let f = file(
        Sampling::Factorial,
        vec![big.clone(), Values::List(vec![0.0])],
    );
    assert_eq!(f.point_count(), Some(usize::MAX / 2 + 1));
    // A step far too small for its range, alone and zipped.
    let tiny = Values::Step {
        start: -1e308,
        stop: 1e308,
        step: 1e-300,
    };
    assert_eq!(
        file(Sampling::Factorial, vec![tiny.clone()]).point_count(),
        None
    );
    assert_eq!(file(Sampling::Zip, vec![tiny]).point_count(), None);
    // The range overflows to infinity.
    let inf = Values::Step {
        start: -f64::MAX,
        stop: f64::MAX,
        step: 1.0,
    };
    assert_eq!(file(Sampling::Factorial, vec![inf]).point_count(), None);
    // A readable file (counts are TOML integers) whose product is 2^64.
    let c32 = Values::Count {
        start: 0.0,
        stop: 1.0,
        count: 1 << 32,
    };
    let f = file(Sampling::Factorial, vec![c32.clone(), c32]);
    assert_eq!(parse_sweep(&write_sweep(&f)).unwrap().point_count(), None);
}

fn small() -> impl Strategy<Value = f64> {
    (-400i32..400).prop_map(|n| f64::from(n) / 16.0)
}

fn values(lhs: bool, zip_len: usize) -> BoxedStrategy<Values> {
    if lhs {
        return (small(), 1i32..100)
            .prop_map(|(start, w)| Values::Bounds {
                start,
                stop: start + f64::from(w),
            })
            .boxed();
    }
    if zip_len > 0 {
        return prop::collection::vec(small(), zip_len)
            .prop_map(Values::List)
            .boxed();
    }
    prop_oneof![
        prop::collection::vec(small(), 1..6).prop_map(Values::List),
        (small(), small(), 2usize..12).prop_map(|(start, stop, count)| Values::Count {
            start,
            stop,
            count
        }),
        (small(), small(), 1i32..40).prop_map(|(start, stop, k)| {
            let h = f64::from(k) / 8.0;
            Values::Step {
                start,
                stop,
                step: if stop >= start { h } else { -h },
            }
        }),
        (small(), 1u32..30).prop_map(|(start, n)| Values::Step {
            start,
            stop: start + 0.1 * f64::from(n),
            step: 0.1,
        }),
    ]
    .boxed()
}

fn sweep_file() -> impl Strategy<Value = SweepFile> {
    (
        prop_oneof![
            Just(Sampling::Factorial),
            Just(Sampling::Zip),
            (1usize..60, any::<u32>()).prop_map(|(samples, seed)| Sampling::Lhs {
                samples,
                seed: u64::from(seed),
            }),
        ],
        1usize..5,
        1usize..8,
    )
        .prop_flat_map(|(sampling, n, zip_len)| {
            let lhs = matches!(sampling, Sampling::Lhs { .. });
            let zip = if sampling == Sampling::Zip {
                zip_len
            } else {
                0
            };
            (Just(sampling), prop::collection::vec(values(lhs, zip), n))
        })
        .prop_map(|(sampling, vals)| file(sampling, vals))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn equals_the_points_built(f in sweep_file()) {
        // Through the text, so the file is one parse_sweep accepts.
        let g = parse_sweep(&write_sweep(&f)).unwrap();
        let n = g.point_count().unwrap();
        prop_assert_eq!(n, g.points().len());
        prop_assert_eq!(n, f.point_count().unwrap());
    }
}
