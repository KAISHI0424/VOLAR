//! T795: sweep files (`volar_io::sweep`): a full file and the defaults, the
//! value expansions, every refusal with its exact line and message, CRLF
//! line ends, and property tests of the ranges.

use proptest::prelude::*;
use volar_io::sweep::{Parameter, Sampling, SweepError, SweepFile, Values, parse_sweep};

const FULL: &str = r#"# A b737 sweep
[sweep]
model = "b737.avl"
mass = "b737.mass"
run = "b737.run"
case = 2
sampling = "factorial"

[[parameter]]
path = "alpha"
values = [0, 2.5, 5]

[[parameter]]
path = "beta"
start = -4
stop = 4
count = 5

[[parameter]]
path = "Wing.section2.chord"
start = 1.0
stop = 0.0
step = -0.25

[output]
columns = ["CL", "CD", "Cm"]
csv = "out.csv"
"#;

#[test]
fn full_file() {
    let f = parse_sweep(FULL).unwrap();
    assert_eq!(
        f,
        SweepFile {
            model: "b737.avl".into(),
            mass: Some("b737.mass".into()),
            run: Some("b737.run".into()),
            case: Some(2),
            load_factor: None,
            load_factor_line: 0,
            sampling: Sampling::Factorial,
            parameters: vec![
                Parameter {
                    path: "alpha".into(),
                    values: Values::List(vec![0.0, 2.5, 5.0]),
                    line: 9
                },
                Parameter {
                    path: "beta".into(),
                    values: Values::Count {
                        start: -4.0,
                        stop: 4.0,
                        count: 5
                    },
                    line: 13
                },
                Parameter {
                    path: "Wing.section2.chord".into(),
                    values: Values::Step {
                        start: 1.0,
                        stop: 0.0,
                        step: -0.25
                    },
                    line: 19
                },
            ],
            columns: vec!["CL".into(), "CD".into(), "Cm".into()],
            column_lines: vec![26, 26, 26],
            sensitivities: Vec::new(),
            sensitivity_lines: Vec::new(),
            sensitivity_control: volar_io::sweep::SensitivityControl::default(),
            csv: Some("out.csv".into()),
            max_points: None,
            max_points_line: 0,
            model_line: 3,
            mass_line: 4,
            run_line: 5,
            fast: None,
            derived: Vec::new(),
            hq: None,
            mode_system: volar_io::sweep::ModeSystem::default(),
            lag_pair_lines: Vec::new(),
            kappa: None,
            polars: None,
        }
    );
    let v: Vec<Vec<f64>> = f.parameters.iter().map(|p| p.values.values()).collect();
    assert_eq!(v[0], [0.0, 2.5, 5.0]);
    assert_eq!(v[1], [-4.0, -2.0, 0.0, 2.0, 4.0]);
    assert_eq!(v[2], [1.0, 0.75, 0.5, 0.25, 0.0]);
    assert_eq!(f.parameters[2].values.len(), 5);
    // CRLF line ends read the same.
    assert_eq!(parse_sweep(&FULL.replace('\n', "\r\n")).unwrap(), f);
}

#[test]
fn defaults_zip_and_lhs() {
    let f =
        parse_sweep("[sweep]\nmodel='a.avl'\n[[parameter]]\npath='alpha'\nvalues=[1]\n").unwrap();
    assert_eq!(f.sampling, Sampling::Factorial);
    assert_eq!((f.mass, f.run, f.case, f.csv), (None, None, None, None));
    assert!(f.columns.is_empty());
    assert!(f.column_lines.is_empty());
    // Each column keeps its own line in a multi-line array.
    let f = parse_sweep(
        "[sweep]\nmodel='a'\n[[parameter]]\npath='v'\nvalues=[1]\n[output]\ncolumns = [\n  'CL',\n  'CD',\n]\n",
    )
    .unwrap();
    assert_eq!(f.column_lines, [8, 9]);
    let zip = "[sweep]\nmodel='a.avl'\nsampling='zip'\n\
               [[parameter]]\npath='alpha'\nvalues=[1,2,3]\n\
               [[parameter]]\npath='beta'\nstart=0\nstop=1\ncount=3\n";
    assert_eq!(parse_sweep(zip).unwrap().sampling, Sampling::Zip);
    let lhs = "[sweep]\nmodel='a.avl'\nsampling='lhs'\nsamples=50\nseed=0x10\n\
               [[parameter]]\npath='alpha'\nstart=-2\nstop=8\n";
    let f = parse_sweep(lhs).unwrap();
    assert_eq!(
        f.sampling,
        Sampling::Lhs {
            samples: 50,
            seed: 16
        }
    );
    assert_eq!(
        f.parameters[0].values,
        Values::Bounds {
            start: -2.0,
            stop: 8.0
        }
    );
    assert!(f.parameters[0].values.is_empty());
    assert!(f.parameters[0].values.values().is_empty());
    // Integers with underscores and exponents.
    let f = parse_sweep("[sweep]\nmodel='a'\n[[parameter]]\npath='v'\nvalues=[1_000, 2e2, -0.5]\n")
        .unwrap();
    assert_eq!(f.parameters[0].values.values(), [1000.0, 200.0, -0.5]);
}

fn err(text: &str) -> SweepError {
    parse_sweep(text).unwrap_err()
}

#[test]
fn refusals() {
    let head = "[sweep]\nmodel = 'a.avl'\n";
    let p = "[[parameter]]\npath = 'alpha'\nvalues = [1]\n";
    for (text, line, msg) in [
        ("", 1, "missing [sweep] table".to_string()),
        ("[sweep\n", 1, String::new()),
        (p, 1, "missing [sweep] table".into()),
        ("sweep = 3\n", 1, "`sweep` must be a table".into()),
        ("[sweep]\nmass='m'\n", 1, "[sweep] needs `model`".into()),
        (
            "[sweep]\nmodel=''\n",
            2,
            "`model` must be a non-empty string".into(),
        ),
        (
            "[sweep]\nmodel=4\n",
            2,
            "`model` must be a non-empty string".into(),
        ),
        (
            &format!("{head}colour='red'\n"),
            3,
            "unknown key `colour` in [sweep]".into(),
        ),
        (
            &format!("{head}{p}[extra]\n"),
            6,
            "unknown key `extra` in the file".into(),
        ),
        (
            &format!("{head}case=0\n{p}"),
            3,
            "`case` must be a positive integer".into(),
        ),
        (
            &format!("{head}case=1.5\n{p}"),
            3,
            "`case` must be a positive integer".into(),
        ),
        (
            &format!("{head}sampling='random'\n{p}"),
            3,
            "`sampling` must be \"factorial\", \"zip\" or \"lhs\", not \"random\"".into(),
        ),
        (
            &format!("{head}samples=4\n{p}"),
            3,
            "`samples` and `seed` go with sampling = \"lhs\" only".into(),
        ),
        (
            &format!("{head}seed=4\n{p}"),
            3,
            "`samples` and `seed` go with sampling = \"lhs\" only".into(),
        ),
        (
            &format!("{head}sampling='lhs'\nseed=1\n{p}"),
            3,
            "sampling = \"lhs\" needs `samples`".into(),
        ),
        (
            &format!("{head}sampling='lhs'\nsamples=3\n{p}"),
            3,
            "sampling = \"lhs\" needs `seed`".into(),
        ),
        (
            &format!("{head}sampling='lhs'\nsamples=3\nseed=-1\n{p}"),
            5,
            "`seed` must be an integer of at least 0".into(),
        ),
        (
            &format!("{head}sampling='lhs'\nsamples=3\nseed=1\n{p}"),
            8,
            "sampling = \"lhs\" takes `start` and `stop` only".into(),
        ),
        (
            &format!(
                "{head}sampling='lhs'\nsamples=3\nseed=1\n[[parameter]]\npath='a'\nstart=2\nstop=1\n"
            ),
            9,
            "`stop` must be greater than `start`".into(),
        ),
        (
            &format!("{head}sampling='lhs'\nsamples=3\nseed=1\n[[parameter]]\npath='a'\nstart=2\n"),
            6,
            "sampling = \"lhs\" needs `start` and `stop`".into(),
        ),
        (
            head.to_string().as_str(),
            1,
            "no [[parameter]] tables".into(),
        ),
        (
            &format!("parameter = 3\n{head}"),
            1,
            "`parameter` must be an array of tables ([[parameter]])".into(),
        ),
        (
            &format!("parameter = [3]\n{head}"),
            1,
            "`parameter` must be an array of tables ([[parameter]])".into(),
        ),
        (
            &format!("{head}[[parameter]]\nvalues=[1]\n"),
            3,
            "[[parameter]] needs `path`".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nvalue=[1]\n"),
            5,
            "unknown key `value` in [[parameter]]".into(),
        ),
        (
            &format!("{head}{p}{p}"),
            6,
            "parameter `alpha` is swept twice".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nvalues=[]\n"),
            5,
            "`values` is empty".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nvalues=3\n"),
            5,
            "`values` must be an array of numbers".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nvalues=[1,'x']\n"),
            5,
            "`values` must be a finite number".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nvalues=[nan]\n"),
            5,
            "`values` must be a finite number".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nvalues=[inf]\n"),
            5,
            "`values` must be a finite number".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nvalues=[1]\nstart=0\n"),
            6,
            "give `values` or `start`/`stop`, not both".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nstop=1\nvalues=[1]\n"),
            6,
            "give `values` or `start`/`stop`, not both".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nstart=0\nstop=1\ncount=1\n"),
            7,
            "`count` must be a positive integer".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nstart=0\nstop=1\ncount=3\nstep=0.5\n"),
            8,
            "give `count` or `step`, not both".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nstart=0\nstop=1\nstep=0\n"),
            7,
            "`step` must be nonzero and point from `start` to `stop`".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nstart=0\nstop=1\nstep=-0.5\n"),
            7,
            "`step` must be nonzero and point from `start` to `stop`".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nstart=0\nstop=1\n"),
            3,
            "[[parameter]] needs `values`, or `start` and `stop` with `count` or `step`".into(),
        ),
        (
            &format!("{head}[[parameter]]\npath='a'\nstart='x'\n"),
            5,
            "`start` must be a finite number".into(),
        ),
        (
            &format!("{head}sampling='zip'\n{p}[[parameter]]\npath='b'\nvalues=[1,2]\n"),
            7,
            "sampling = \"zip\" needs equal counts: `b` has 2, `alpha` has 1".into(),
        ),
        (&format!("{head}{p}output=1\n"), 6, String::new()),
        (
            &format!("{head}{p}[output]\nfile='x'\n"),
            7,
            "unknown key `file` in [output]".into(),
        ),
        (
            &format!("{head}{p}[output]\ncolumns='CL'\n"),
            7,
            "`columns` must be an array of strings".into(),
        ),
        (
            &format!("{head}{p}[output]\ncolumns=['CL',3]\n"),
            7,
            "`columns` must be a non-empty string".into(),
        ),
        (
            &format!("{head}{p}[output]\ncolumns=['CL',\n 'CL']\n"),
            8,
            "column `CL` is listed twice".into(),
        ),
        (
            &format!("{head}{p}[output]\ncsv=''\n"),
            7,
            "`csv` must be a non-empty string".into(),
        ),
    ] {
        let e = err(text);
        assert_eq!(e.line, line, "{text:?}: {e}");
        if !msg.is_empty() {
            assert_eq!(e.message, msg, "{text:?}");
            assert_eq!(e.to_string(), format!("line {line}: {msg}"));
        }
    }
    // `output = 1` after [[parameter]] belongs to the parameter table.
    assert_eq!(
        err(&format!("{head}{p}output=1\n")).message,
        "unknown key `output` in [[parameter]]"
    );
    // A TOML syntax error keeps the parser's message.
    let e = err("[sweep]\nmodel = 'a\n");
    assert_eq!(e.line, 2);
    assert!(!e.message.is_empty());
}

proptest! {
    #[test]
    fn counts_include_both_ends(start in -1e3f64..1e3, stop in -1e3f64..1e3, count in 2usize..60) {
        let v = Values::Count { start, stop, count }.values();
        prop_assert_eq!(v.len(), count);
        prop_assert_eq!(v[0], start);
        prop_assert_eq!(v[count - 1], stop);
        for w in v.windows(2) {
            prop_assert!((w[1] - w[0]) * (stop - start) >= 0.0);
        }
    }

    #[test]
    fn steps_stay_inside(start in -1e3f64..1e3, len in 0.0f64..1e3, n in 1usize..50, down in any::<bool>()) {
        let step = len / n as f64 + 1e-3;
        let (stop, step) = if down { (start - len, -step) } else { (start + len, step) };
        let vals = Values::Step { start, stop, step };
        let v = vals.values();
        prop_assert_eq!(v.len(), vals.len());
        prop_assert_eq!(v[0], start);
        for x in &v {
            prop_assert!((x - start) * step >= 0.0);
            prop_assert!((stop - x) * step >= -1e-9 * step.abs());
        }
        // The next value would pass the stop.
        let next = start + step * v.len() as f64;
        prop_assert!((next - stop) * step > 0.0);
    }
}

#[test]
fn max_points_key() {
    let f = parse_sweep(
        "[sweep]\nmodel = 'a.avl'\n\nmax_points = 12\n[[parameter]]\npath = 'alpha'\nvalues = [1]\n",
    )
    .unwrap();
    assert_eq!((f.max_points, f.max_points_line), (Some(12), 4));
    for (v, line) in [("0", 3), ("-1", 3), ("2.5", 3), ("'many'", 3)] {
        let e = parse_sweep(&format!(
            "[sweep]\nmodel = 'a.avl'\nmax_points = {v}\n[[parameter]]\npath = 'alpha'\nvalues = [1]\n"
        ))
        .unwrap_err();
        assert_eq!(
            e.to_string(),
            format!("line {line}: `max_points` must be a positive integer"),
            "{v}"
        );
    }
}

#[test]
fn fast_key() {
    let text = |v: &str| {
        format!(
            "[sweep]\nmodel = 'a.avl'\nfast = {v}\n[[parameter]]\npath = 'alpha'\nvalues = [1]\n"
        )
    };
    assert_eq!(parse_sweep(&text("true")).unwrap().fast, Some(true));
    assert_eq!(parse_sweep(&text("false")).unwrap().fast, Some(false));
    assert_eq!(
        parse_sweep(&text("1").replace("fast = 1\n", ""))
            .unwrap()
            .fast,
        None
    );
    for v in ["1", "'yes'", "[true]"] {
        assert_eq!(
            parse_sweep(&text(v)).unwrap_err().to_string(),
            "line 3: `fast` must be true or false",
            "{v}"
        );
    }
}

/// T1905: `[output]` `hq_category` and `hq_class` give the `sp_level`
/// column's MIL-F-8785C category and class, together, with the names
/// `volar modes --levels` takes; a round trip keeps them.
#[test]
fn hq_keys() {
    let text = |extra: &str| {
        format!(
            "[sweep]\nmodel = 'a.avl'\n[[parameter]]\npath = 'alpha'\nvalues = [1]\n[output]\ncolumns = ['sp_level']\n{extra}"
        )
    };
    assert_eq!(parse_sweep(&text("")).unwrap().hq, None);
    for a in volar_io::sweep::HQ_CATEGORIES {
        for b in volar_io::sweep::HQ_CLASSES {
            let f =
                parse_sweep(&text(&format!("hq_class = '{b}'\nhq_category = '{a}'\n"))).unwrap();
            assert_eq!(f.hq, Some((a.to_string(), b.to_string())));
            let back = parse_sweep(&volar_io::sweep::write_sweep(&f)).unwrap();
            assert_eq!(back.hq, f.hq);
        }
    }
    assert_eq!(volar_io::sweep::HQ_CATEGORIES, ["A", "B", "C"]);
    assert_eq!(
        volar_io::sweep::HQ_CLASSES,
        ["I", "IIL", "IIC", "III", "IV"]
    );
    for (extra, msg) in [
        (
            "hq_category = 'A'\n",
            "line 8: `hq_category` needs `hq_class`",
        ),
        (
            "hq_class = 'IIL'\n",
            "line 8: `hq_class` needs `hq_category`",
        ),
        (
            "hq_category = 'a'\nhq_class = 'IIL'\n",
            "line 8: `hq_category` must be a MIL-F-8785C category: A, B, C, not `a`",
        ),
        (
            "hq_category = 'D'\nhq_class = 'IIL'\n",
            "line 8: `hq_category` must be a MIL-F-8785C category: A, B, C, not `D`",
        ),
        (
            "hq_category = 'A'\nhq_class = 'II'\n",
            "line 9: `hq_class` must be a MIL-F-8785C class: I, IIL, IIC, III, IV, not `II`",
        ),
        (
            "hq_category = 'A'\nhq_class = 'II-L'\n",
            "line 9: `hq_class` must be a MIL-F-8785C class: I, IIL, IIC, III, IV, not `II-L`",
        ),
        (
            "hq_category = 1\nhq_class = 'IIL'\n",
            "line 8: `hq_category` must be a non-empty string",
        ),
        (
            "hq_category = 'A'\nhq_class = ''\n",
            "line 9: `hq_class` must be a non-empty string",
        ),
    ] {
        assert_eq!(
            parse_sweep(&text(extra)).unwrap_err().to_string(),
            msg,
            "{extra}"
        );
    }
}

/// T1603: `[output]` `approximate`, `rate_terms` and `lag`, as `volar modes`
/// takes them (`--lag` needs `--rate-terms`); a round trip keeps them.
#[test]
fn mode_system_keys() {
    use volar_io::sweep::ModeSystem;
    let text = |extra: &str| {
        format!(
            "[sweep]\nmodel = 'a.avl'\n[[parameter]]\npath = 'alpha'\nvalues = [1]\n[output]\ncolumns = ['roll.re']\n{extra}"
        )
    };
    let system = |approximate, rate_terms, lag: Option<&str>| ModeSystem {
        approximate,
        rate_terms,
        lag: lag.map(str::to_string),
        lag_pairs: Vec::new(),
    };
    for (extra, want) in [
        ("", ModeSystem::default()),
        ("approximate = true\n", system(Some(true), None, None)),
        ("approximate = false\n", system(Some(false), None, None)),
        ("rate_terms = true\n", system(None, Some(true), None)),
        ("rate_terms = false\n", system(None, Some(false), None)),
        // In either order.
        (
            "lag = 'along'\nrate_terms = true\n",
            system(None, Some(true), Some("along")),
        ),
        (
            "rate_terms = true\nlag = 'x'\napproximate = true\n",
            system(Some(true), Some(true), Some("x")),
        ),
    ] {
        let f = parse_sweep(&text(extra)).unwrap();
        assert_eq!(f.mode_system, want, "{extra}");
        let back = parse_sweep(&volar_io::sweep::write_sweep(&f)).unwrap();
        assert_eq!(back.mode_system, want, "{extra}");
    }
    for (extra, msg) in [
        (
            "approximate = 1\n",
            "line 8: `approximate` must be true or false",
        ),
        (
            "approximate = true\nrate_terms = 'yes'\n",
            "line 9: `rate_terms` must be true or false",
        ),
        (
            "rate_terms = true\nlag = 'z'\n",
            "line 9: `lag` must be \"x\" or \"along\", not `z`",
        ),
        (
            "rate_terms = true\nlag = 'Along'\n",
            "line 9: `lag` must be \"x\" or \"along\", not `Along`",
        ),
        (
            "rate_terms = true\nlag = 1\n",
            "line 9: `lag` must be a non-empty string",
        ),
        ("lag = 'x'\n", "line 8: `lag` needs `rate_terms = true`"),
        (
            "rate_terms = false\nlag = 'x'\n",
            "line 9: `lag` needs `rate_terms = true`",
        ),
    ] {
        assert_eq!(
            parse_sweep(&text(extra)).unwrap_err().to_string(),
            msg,
            "{extra}"
        );
    }
}

/// T2764: `[output]` `lag_pairs`, the surfaces that lag by name, as `volar
/// modes --lag-pairs`: with `rate_terms = true`, not with `lag`; each pair
/// has its line and a round trip keeps them.
#[test]
fn lag_pairs_key() {
    use volar_io::sweep::{lag_pair_error, parse_lag_pair, write_sweep};
    let text = |extra: &str| {
        format!(
            "[sweep]\nmodel = 'a.avl'\n[[parameter]]\npath = 'alpha'\nvalues = [1]\n[output]\ncolumns = ['roll.re']\n{extra}"
        )
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let f = parse_sweep(&text(
        "lag_pairs = ['Wing:Stab',\n 'Main \"wing\":Fin']\nrate_terms = true\n",
    ))
    .unwrap();
    assert_eq!(
        f.mode_system.lag_pairs,
        [pair("Wing", "Stab"), pair("Main \"wing\"", "Fin")]
    );
    assert_eq!(f.lag_pair_lines, [8, 9]);
    let written = write_sweep(&f);
    assert!(
        written.contains("lag_pairs = [\"Wing:Stab\", \"Main \\\"wing\\\":Fin\"]\n"),
        "{written}"
    );
    let back = parse_sweep(&written).unwrap();
    assert_eq!(back.mode_system, f.mode_system);
    for (extra, msg) in [
        (
            "rate_terms = true\nlag_pairs = 'Wing:Stab'\n",
            "line 9: `lag_pairs` must be an array of strings",
        ),
        (
            "rate_terms = true\nlag_pairs = []\n",
            "line 9: `lag_pairs` must hold at least one pair",
        ),
        (
            "rate_terms = true\nlag_pairs = ['Wing:Stab',\n 'Wing']\n",
            "line 10: a lag pair is \"UPSTREAM:DOWNSTREAM\" surface names, not `Wing`",
        ),
        (
            "rate_terms = true\nlag_pairs = [':Stab']\n",
            "line 9: a lag pair is \"UPSTREAM:DOWNSTREAM\" surface names, not `:Stab`",
        ),
        (
            "rate_terms = true\nlag_pairs = ['Wing:']\n",
            "line 9: a lag pair is \"UPSTREAM:DOWNSTREAM\" surface names, not `Wing:`",
        ),
        (
            "rate_terms = true\nlag_pairs = ['a:b:c']\n",
            "line 9: a lag pair is \"UPSTREAM:DOWNSTREAM\" surface names, not `a:b:c`",
        ),
        (
            "rate_terms = true\nlag_pairs = ['a:b', 'a:b']\n",
            "line 9: lag pair `a:b` is listed twice",
        ),
        (
            "rate_terms = true\nlag_pairs = [1]\n",
            "line 9: `lag_pairs` must be a non-empty string",
        ),
        (
            "lag_pairs = ['a:b']\n",
            "line 8: `lag_pairs` needs `rate_terms = true`",
        ),
        (
            "rate_terms = false\nlag_pairs = ['a:b']\n",
            "line 9: `lag_pairs` needs `rate_terms = true`",
        ),
        (
            "rate_terms = true\nlag = 'x'\nlag_pairs = ['a:b']\n",
            "line 10: give `lag` or `lag_pairs`, not both",
        ),
    ] {
        let e = parse_sweep(&text(extra)).unwrap_err();
        assert_eq!(e.to_string(), msg, "{extra}");
    }
    assert_eq!(parse_lag_pair("a:b"), Some(pair("a", "b")));
    assert_eq!(parse_lag_pair("ab"), None);
    // The names: a surface's own and its image's, blanks at the end aside.
    let avl = volar_io::avl::parse_avl(
        "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nMain wing  \n4 1 4 1\nYDUPLICATE\n0\nSECTION\n0 0 0 1 0\n\
         SECTION\n0 1 0 1 0\nSURFACE\nFin\n4 1 4 1\nSECTION\n2 0 0 1 0\nSECTION\n2 0 1 1 0\n",
    )
    .unwrap();
    // T2981: with the one meant by a name in another case or a letter off.
    let meant = "; did you mean `Main wing`?";
    for (a, b, missing, hint) in [
        ("Main wing", "Fin", None, ""),
        ("Main wing (YDUP)", "Fin", None, ""),
        ("Main wing", "Fin (YDUP)", Some("Fin (YDUP)"), ""),
        ("main wing", "Tail", Some("main wing"), meant),
        ("Main wng", "Fin", Some("Main wng"), meant),
        ("Fin", "Tail", Some("Tail"), ""),
    ] {
        assert_eq!(
            lag_pair_error(&avl, &pair(a, b)),
            missing.map(|m| format!(
                "lag pair `{a}:{b}`: no surface is named `{m}` (the model has Main wing, Fin){hint}"
            )),
            "{a}:{b}"
        );
    }
}

/// T2680: `[output]` `kappa`, a positive number, with or without the
/// `past_mcr` column; a round trip keeps it.
#[test]
fn kappa_key() {
    let text = |output: &str| {
        format!(
            "[sweep]\nmodel = 'a.avl'\n[[parameter]]\npath = 'alpha'\nvalues = [1]\n[output]\n{output}\n"
        )
    };
    for (output, want) in [
        ("columns = ['past_mcr']", None),
        ("columns = ['past_mcr']\nkappa = 0.95", Some(0.95)),
        ("kappa = 1", Some(1.0)),
    ] {
        let f = parse_sweep(&text(output)).unwrap();
        assert_eq!(f.kappa, want, "{output}");
        let back = parse_sweep(&volar_io::sweep::write_sweep(&f)).unwrap();
        assert_eq!(back.kappa, want, "{output}");
    }
    for (value, msg) in [
        ("0", "line 7: `kappa` must be positive, not 0"),
        ("-0.9", "line 7: `kappa` must be positive, not -0.9"),
        ("'a'", "line 7: `kappa` must be a finite number"),
        ("nan", "line 7: `kappa` must be a finite number"),
    ] {
        let e = parse_sweep(&text(&format!("kappa = {value}"))).unwrap_err();
        assert_eq!(e.to_string(), msg);
    }
}

/// T3959: `[sweep]` `load_factor`: a finite number at its line, and what the
/// parser says to anything else.
#[test]
fn load_factor_key() {
    let text = |key: &str| {
        format!("[sweep]\nmodel = 'a.avl'\n{key}\n[[parameter]]\npath = 'beta'\nvalues = [1]\n")
    };
    for (key, want) in [
        ("load_factor = 2.5", (Some(2.5), 3)),
        ("case = 2\nload_factor = -1", (Some(-1.0), 4)),
        ("load_factor = 0", (Some(0.0), 3)),
        ("", (None, 0)),
    ] {
        let f = parse_sweep(&text(key)).unwrap();
        assert_eq!((f.load_factor, f.load_factor_line), want, "{key}");
        assert_eq!(f.asks_of_the_case(), want.0.is_some());
        let uses = f.used_lines("a.avl", None, None);
        let case = f.case.unwrap_or(1);
        let more = want
            .0
            .map_or(String::new(), |n| format!(", load factor {n}"));
        assert!(uses[0].ends_with(&format!(", run case {case}{more}")));
    }
    for value in ["inf", "nan", "'2'", "true"] {
        let e = parse_sweep(&text(&format!("load_factor = {value}"))).unwrap_err();
        assert_eq!(
            (e.line, e.message.contains("`load_factor` must be a")),
            (3, true),
            "{e}"
        );
    }
}

/// T2992: `[sweep]` `polars` with `karman_tsien` and `wave_drag`, in any
/// order; what they need and what they can't go with, each on its line.
#[test]
fn polars_keys() {
    let text = |keys: &str, output: &str| {
        format!(
            "[sweep]\nmodel = 'a.avl'\n{keys}\n[[parameter]]\npath = 'alpha'\nvalues = [1]\n[output]\n{output}\n"
        )
    };
    for (keys, want) in [
        ("fast = true", None),
        ("polars = 'w.polars'", Some((3, false, None))),
        (
            "karman_tsien = false\npolars = 'w.polars'",
            Some((4, false, None)),
        ),
        (
            "wave_drag = 1\nkarman_tsien = true\npolars = 'w.polars'",
            Some((5, true, Some(1.0))),
        ),
        (
            "polars = 'w.polars'\nwave_drag = 0.87",
            Some((3, false, Some(0.87))),
        ),
        // T3674: off is as without it.
        (
            "polars = 'w.polars'\nextend_polars = false",
            Some((3, false, None)),
        ),
    ] {
        let want = want.map(
            |(line, karman_tsien, wave_drag)| volar_io::sweep::SweepPolars {
                file: "w.polars".to_string(),
                line,
                karman_tsien,
                wave_drag,
                extend: false,
                extend_line: 0,
            },
        );
        let mut f = parse_sweep(&text(keys, "columns = ['CD', 'past_mcr', 'phugoid.re']")).unwrap();
        if let Some(p) = &mut f.polars {
            assert_eq!(p.extend_line, if keys.contains("extend") { 4 } else { 0 });
            p.extend_line = 0;
        }
        assert_eq!(f.polars, want, "{keys}");
        let written = volar_io::sweep::write_sweep(&f);
        let mut back = parse_sweep(&written).unwrap().polars;
        if let (Some(b), Some(w)) = (&mut back, &want) {
            b.line = w.line;
        }
        assert_eq!(back, want, "{written}");
    }
    // T3674: the polars carried on, and the line of a key that nothing reads.
    for (columns, idle) in [
        ("['CL']", Some(3)),
        ("['CL', 'stall_margin']", None),
        ("['stalled_strips']", None),
    ] {
        let keys = "extend_polars = true\npolars = 'w.polars'";
        let f = parse_sweep(&text(keys, &format!("columns = {columns}"))).unwrap();
        assert_eq!(f.idle_extend(), idle, "{columns}");
        let used = f.used_lines("m.avl", None, None);
        assert_eq!(used[1], "polars w.polars, carried on past stall");
        let written = volar_io::sweep::write_sweep(&f);
        assert!(
            written.contains("polars = \"w.polars\"\nextend_polars = true\n"),
            "{written}"
        );
    }
    let refused = |keys: &str, output: &str| {
        let e = parse_sweep(&text(keys, output)).unwrap_err();
        e.to_string()
    };
    for (keys, want) in [
        ("polars = ''", "line 3: `polars` must be a non-empty string"),
        ("polars = 1", "line 3: `polars` must be a non-empty string"),
        (
            "karman_tsien = true",
            "line 3: `karman_tsien` needs `polars`",
        ),
        (
            "karman_tsien = false",
            "line 3: `karman_tsien` needs `polars`",
        ),
        ("wave_drag = 0.87", "line 3: `wave_drag` needs `polars`"),
        (
            "extend_polars = false",
            "line 3: `extend_polars` needs `polars`",
        ),
        (
            "polars = 'w'\nextend_polars = 'yes'",
            "line 4: `extend_polars` must be true or false",
        ),
        (
            "polars = 'w'\nkarman_tsien = 1",
            "line 4: `karman_tsien` must be true or false",
        ),
        (
            "polars = 'w'\nwave_drag = 0",
            "line 4: `wave_drag` must be positive, not 0",
        ),
        (
            "polars = 'w'\nwave_drag = inf",
            "line 4: `wave_drag` must be a finite number",
        ),
    ] {
        assert_eq!(refused(keys, "columns = ['CD']"), want);
    }
    let with = "polars = 'w'\nwave_drag = 0.87";
    for (output, want) in [
        (
            "kappa = 0.95",
            "line 9: `kappa` can't go with `wave_drag`, whose factor `past_mcr` takes",
        ),
        (
            "columns = ['CD']\napproximate = true",
            "line 10: `approximate = true` can't go with [sweep] `polars`",
        ),
        (
            "columns = ['CD']\nrate_terms = true",
            "line 10: `rate_terms = true` can't go with [sweep] `polars`",
        ),
    ] {
        assert_eq!(refused(with, output), want);
        assert!(parse_sweep(&text("", output)).is_ok(), "{output}");
    }
    // T3413, T3414: sensitivities and mesh errors go with them.
    let output = "columns = ['CD', 'CL_mesh_error', 'CDind_mesh_error']\nsensitivities = ['Sref']";
    let f = parse_sweep(&text(with, output)).unwrap();
    assert_eq!(f.columns.len(), 3);
    assert_eq!(f.sensitivities, ["Sref"]);
    // Off, they are what the polars take anyway; `kappa` is without the
    // wave drag's.
    let off = "approximate = false\nrate_terms = false\nkappa = 0.95";
    let f = parse_sweep(&text("polars = 'w'", off)).unwrap();
    assert_eq!(f.kappa, Some(0.95));
}

/// T2590: every run-case variable by the run file's name for it, and only
/// that one; a control by the 12 bytes AVL keeps of its name.
#[test]
fn a_path_sets_the_run_files_variable() {
    use volar_io::run::tables::Variable;
    use volar_io::sweep::{RUN_CASE_NAMES, sets_variable};
    for (k, v) in Variable::ALL.iter().enumerate() {
        let name = v.name();
        let name = std::str::from_utf8(name.trim_ascii_end()).unwrap();
        for (j, path) in RUN_CASE_NAMES.iter().enumerate() {
            assert_eq!(sets_variable(path, name), j == k, "{path} {name}");
        }
        assert!(!sets_variable("elevator", name));
        assert!(!sets_variable("", name));
    }
    assert!(
        !sets_variable("pb/2V", "pb/2V"),
        "no sweep path is so spelled"
    );
    assert!(sets_variable("elevator", "elevator"));
    assert!(!sets_variable("elevator", "elevato"));
    assert!(!sets_variable("elevato", "elevator"));
    assert!(sets_variable("aileron_outerLR", "aileron_oute"));
    assert!(!sets_variable("aileron_outerLR", "aileron_outerLR"));
    // A cut inside a letter: no panic, and AVL's bytes don't read as UTF-8.
    assert!(!sets_variable("aileron_oute\u{e9}", "aileron_outeé"));
    assert!(!sets_variable("aileron_out\u{e9}", "aileron_out"));
}
