//! T650: files VOLAR's `RUNSAV` writer produces give no `.run` warnings
//! (T621) when read back, and every value read back is exactly the number
//! the file shows (`G14.6` text parsed as `f64`), for 2,000 random run
//! tables: 1 to `NRMAX` cases, 0 to 4 controls with random names, any
//! constraint choice (unset ones included), titles set or never set, and
//! values from zero and subnormals to 1e300, NaN and infinities included.
//!
//! One exception, as in AVL: a variable no constraint line set (`ICON = 0`)
//! is written with 12 zero bytes for its constraint name (what the
//! reference AVL 3.52 build wrote, T059), and reading that back gives
//! exactly one "Ignoring unrecognized constraint" warning on that line;
//! the variable stays unset.
//!
//! The random control names avoid what RUNGET itself misreads, which the
//! last two tests pin: names holding `:`, `=` or `->` (the line splits
//! there) and names inside a fixed or earlier name (RUNGET's `INDEX` match
//! finds that entry first, silently).

use proptest::prelude::*;
use volar_io::fortran_fmt::fortran_g;
use volar_io::run::lines::NRMAX;
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunGetError, RunTables, RunWarning, RunWarningKind, read_run_bytes};
use volar_io::run::tables::{Constraint, ICTOT, IPTOT, IVTOT, Parameter, UnitNames, Variable};
use volar_io::run::write::{read_otherwise, write_run};

fn value() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(0.0),
        Just(-0.0),
        Just(f64::NAN),
        Just(f64::INFINITY),
        Just(f64::NEG_INFINITY),
        Just(f64::MIN_POSITIVE),
        Just(5e-324),
        Just(f64::MAX),
        (-1e6..1e6f64),
        (-300i32..300, -9.99..9.99f64).prop_map(|(e, m)| m * 10f64.powi(e)),
        any::<f64>(),
    ]
}

/// What a `G14.6` field reads back as.
fn shown(v: f64) -> f64 {
    let text = fortran_g(v, 14, 6);
    let t = text.trim();
    match t {
        "NaN" => f64::NAN,
        "Infinity" | "+Infinity" | "Inf" | "+Inf" => f64::INFINITY,
        "-Infinity" | "-Inf" => f64::NEG_INFINITY,
        _ if t.starts_with('*') => f64::NAN, // never expected: field overflow
        _ => {
            // A 3-digit exponent drops the `E` (`0.179769+309`), which
            // Fortran input reads as `0.179769E+309`.
            let t = match t[1..].rfind(['+', '-']) {
                Some(k) if !t.contains(['E', 'e']) => format!("{}e{}", &t[..k + 1], &t[k + 1..]),
                _ => t.to_string(),
            };
            t.parse::<f64>()
                .unwrap_or_else(|_| panic!("G14.6 text {text:?}"))
        }
    }
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()) || (a == 0.0 && b == 0.0)
}

#[derive(Debug, Clone)]
struct Case {
    title: Option<String>,
    icon: Vec<usize>,
    conval: Vec<f64>,
    parval: Vec<f64>,
}

/// The fixed variable and constraint names (`VARNAM`, `CONNAM`).
fn fixed_names() -> Vec<Vec<u8>> {
    Variable::ALL
        .iter()
        .map(|v| v.name().to_vec())
        .chain(Constraint::ALL.iter().map(|c| c.name().to_vec()))
        .collect()
}

fn tables() -> impl Strategy<Value = (Vec<String>, Vec<Case>)> {
    // Control names: printable, no blanks, 1-16 bytes, distinct in their
    // first 12 bytes (AVL matches 12), without `:`, `=` and `>` (RUNGET
    // splits lines there: see `names_that_split_lines`).
    proptest::collection::btree_set("[!-9;<?-~]{1,16}", 0..=4).prop_flat_map(|set| {
        let mut names: Vec<String> = Vec::new();
        for n in set {
            let key = &n.as_bytes()[..n.len().min(12)];
            // RUNGET takes the first entry that contains the name: a name
            // inside a fixed name or an earlier control's name would read
            // back as that one (see `names_inside_other_names`).
            let mut hay: Vec<Vec<u8>> = fixed_names();
            hay.extend(
                names
                    .iter()
                    .map(|m| m.as_bytes()[..m.len().min(12)].to_vec()),
            );
            let inside = hay.iter().any(|h| h.windows(key.len()).any(|w| w == key));
            if !inside {
                names.push(n);
            }
        }
        let nc = names.len();
        let case = (
            proptest::option::weighted(0.9, "[ -~]{0,38}"),
            proptest::collection::vec(
                prop_oneof![9 => 1usize..=ICTOT + nc, 1 => Just(0usize)],
                IVTOT + nc,
            ),
            proptest::collection::vec(value(), ICTOT + nc),
            proptest::collection::vec(value(), IPTOT),
        )
            .prop_map(|(title, icon, conval, parval)| Case {
                title: title.map(|t| t.trim_matches(' ').to_string()),
                icon,
                conval,
                parval,
            });
        (
            Just(names),
            proptest::collection::vec(case, 1..=NRMAX as usize),
        )
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]
    #[test]
    fn written_files_read_back_without_warnings((names, cases) in tables()) {
        let controls: Vec<&[u8]> = names.iter().map(|n| n.as_bytes()).collect();
        let nc = controls.len();
        let mut t = RunTables::zeroed(nc);
        t.nrun = cases.len();
        for (ir, c) in cases.iter().enumerate() {
            t.titles[ir] = c.title.clone();
            t.icon[ir] = c.icon.clone();
            t.conval[ir] = c.conval.clone();
            t.parval[ir].copy_from_slice(&c.parval);
        }
        let units = UnitNames::default();
        let w = write_run(&t, &controls, &units, false);
        let mut b = RunTables::zeroed(nc);
        let r = read_run_bytes(&w, &RunNames::new(&controls), &mut b);
        prop_assert_eq!(&r.error, &None);
        // T3575: nothing to say of such a file.
        prop_assert_eq!(read_otherwise(&w, &t, &controls), vec![]);
        // Case ir's lines: blank, dashes, header, blank, then the variables.
        let per_case = 5 + IVTOT + nc + IPTOT;
        let mut want_warnings = Vec::new();
        for (ir, icon) in t.icon[..t.nrun].iter().enumerate() {
            for (iv, &ic) in icon.iter().enumerate() {
                if ic == 0 {
                    want_warnings.push(RunWarning {
                        line: ir * per_case + 5 + iv,
                        kind: RunWarningKind::Unrecognized(format!(
                            "Ignoring unrecognized constraint: {}",
                            "\0".repeat(10)
                        )),
                    });
                }
            }
        }
        prop_assert_eq!(&r.warnings, &want_warnings);
        // AVL's printed messages keep their leading blank.
        let want_messages: Vec<String> =
            want_warnings.iter().map(|w| format!(" {}", w.message())).collect();
        prop_assert_eq!(&r.messages, &want_messages);
        prop_assert_eq!(b.nrun, t.nrun);
        let i = |p: Parameter| p.index() - 1;
        for ir in 0..t.nrun {
            for iv in 0..IVTOT + nc {
                let ic = t.icon[ir][iv];
                prop_assert_eq!(b.icon[ir][iv], ic);
                if ic == 0 {
                    continue;
                }
                // Several variables may name one constraint: the last wins.
                let last = (0..IVTOT + nc).rev().find(|&k| t.icon[ir][k] == ic).unwrap();
                if last == iv {
                    let (got, v) = (b.conval[ir][ic - 1], t.conval[ir][ic - 1]);
                    prop_assert!(same(got, shown(v)), "case {} var {}: {} vs {}", ir + 1, iv + 1, got, v);
                }
            }
            // `visc CL_u`/`visc CM_u` land in `_a` (PARN keeps 8 bytes).
            let mut want: Vec<f64> = t.parval[ir].iter().map(|&v| shown(v)).collect();
            want[i(Parameter::ViscClA)] = want[i(Parameter::ViscClU)];
            want[i(Parameter::ViscCmA)] = want[i(Parameter::ViscCmU)];
            want[i(Parameter::ViscClU)] = 0.0;
            want[i(Parameter::ViscCmU)] = 0.0;
            for (ip, (&got, &w)) in b.parval[ir].iter().zip(&want).enumerate() {
                prop_assert!(same(got, w), "case {} parameter {}: {} vs {}", ir + 1, ip + 1, got, w);
            }
        }
    }
}

/// A control name holding `:`, `=` or `->` makes RUNSAV's own variable
/// line split where RUNGET looks for a header, a value or an arrow, as in
/// AVL: a crash (blank index before `:`), a read error, a warning, or (for
/// `->`) an empty variable name that silently matches the first variable.
#[test]
fn names_that_split_lines() {
    let line = 5 + IVTOT; // the control's variable line
    let read_error = |text: &str| {
        Some(RunGetError::ReadError {
            line,
            text: text.to_string(),
        })
    };
    let cases: [(&str, Option<RunGetError>, Vec<RunWarning>); 6] = [
        (":", Some(RunGetError::AvlCrash { line }), vec![]),
        (
            "ab:c",
            read_error("ab:c         ->  CL          =   0.00000"),
            vec![],
        ),
        (
            "a=b",
            read_error("a=b          ->  CL          =   0.00000"),
            vec![],
        ),
        (
            "=",
            read_error("=            ->  CL          =   0.00000"),
            vec![],
        ),
        (
            "x->y",
            None,
            vec![RunWarning {
                line,
                kind: RunWarningKind::Unrecognized(
                    "Ignoring unrecognized constraint: y         ->".into(),
                ),
            }],
        ),
        ("->", None, vec![]),
    ];
    for (name, error, warnings) in cases {
        let controls: Vec<&[u8]> = vec![name.as_bytes()];
        let mut t = RunTables::zeroed(1);
        t.nrun = 1;
        t.titles[0] = Some("t".into());
        t.icon[0] = (1..=IVTOT + 1).collect();
        let w = write_run(&t, &controls, &UnitNames::default(), false);
        let mut b = RunTables::zeroed(1);
        let r = read_run_bytes(&w, &RunNames::new(&controls), &mut b);
        assert_eq!(r.error, error, "{name:?}");
        assert_eq!(r.warnings, warnings, "{name:?}");
        // T3575: each of them is told, the silent one too.
        let told = read_otherwise(&w, &t, &controls);
        let lost = "AVL 3.52 takes the line for another variable or constraint";
        let want = match (&error, &warnings[..]) {
            (Some(RunGetError::ReadError { text, .. }), _) => vec![(
                line,
                format!("AVL 3.52 can't read `{text}`, and takes no run case of the file"),
            )],
            (Some(RunGetError::AvlCrash { .. }), _) => {
                vec![(line, "AVL 3.52 stops as it reads the line".to_string())]
            }
            (None, [w]) => vec![(line, w.message())],
            // The control's line sets alpha.
            (None, _) => vec![(5, lost.to_string()), (line, lost.to_string())],
        };
        assert_eq!(told, want, "{name:?}");
        if name == "->" {
            // The control's line ` ->           ->  CL  = 0` splits at its
            // first `->`: an empty variable name (the first variable,
            // alpha) and the constraint text `          ->  CL`, which
            // RUNGET cuts to 12 bytes (`          ->`) and strips to `->`:
            // the control's own constraint.
            assert_eq!(b.icon[0][0], ICTOT + 1);
            assert_eq!(b.icon[0][IVTOT], 0);
            assert_eq!(&b.icon[0][1..IVTOT], &t.icon[0][1..IVTOT]);
        }
    }
}

/// A control name found inside a fixed name or an earlier control's name
/// (RUNGET's `INDEX` match, T181) reads back as that entry: RUNSAV's file
/// moves the value, as in AVL. AVL says nothing; VOLAR names the line
/// (T3573).
#[test]
fn names_inside_other_names() {
    // (controls, the variable slot the last control's line sets)
    let cases: [(&[&str], usize, Option<&str>); 5] = [
        (&["h"], 0, Some("`h -> CL` is read as `alpha -> CL`")),
        (&["2V"], 2, Some("`2V -> CL` is read as `pb/2V -> CL`")),
        (&["et"], 1, Some("`et -> CL` is read as `beta -> CL`")),
        (
            &["flap", "la"],
            IVTOT,
            Some("`la -> CL` is read as `flap -> CL`"),
        ),
        (&["flap", "flap2"], IVTOT + 1, None), // "flap2" is not inside "flap": fine
    ];
    for (names, slot, read_as) in cases {
        let controls: Vec<&[u8]> = names.iter().map(|n| n.as_bytes()).collect();
        let nc = controls.len();
        let mut t = RunTables::zeroed(nc);
        t.nrun = 1;
        t.titles[0] = Some("t".into());
        // Every variable names its own constraint, except the last
        // control, which names CL.
        t.icon[0] = (1..=IVTOT + nc)
            .map(|iv| if iv <= IVTOT { iv } else { ICTOT + iv - IVTOT })
            .collect();
        let cl = Constraint::ALL
            .iter()
            .position(|c| c.name().starts_with(b"CL "))
            .unwrap()
            + 1;
        t.icon[0][IVTOT + nc - 1] = cl;
        let w = write_run(&t, &controls, &UnitNames::default(), false);
        let mut b = RunTables::zeroed(nc);
        let r = read_run_bytes(&w, &RunNames::new(&controls), &mut b);
        assert_eq!(r.error, None, "{names:?}");
        assert_eq!(r.messages, Vec::<String>::new(), "{names:?}");
        let why = "AVL 3.52 takes the first of its names that has the text in it";
        let warning = |m: &str| RunWarning {
            line: 4 + IVTOT + nc,
            kind: RunWarningKind::ReadAs(format!("{m}: {why}")),
        };
        let want: Vec<RunWarning> = read_as.into_iter().map(warning).collect();
        assert_eq!(r.warnings, want, "{names:?}");
        let mut want = t.icon[0].clone();
        if slot != IVTOT + nc - 1 {
            want[slot] = cl;
            want[IVTOT + nc - 1] = 0;
        }
        assert_eq!(b.icon[0], want, "{names:?}");
        let told = read_otherwise(&w, &t, &controls);
        let same: Vec<(usize, String)> = r.warnings.iter().map(|w| (w.line, w.message())).collect();
        assert_eq!(told, same, "{names:?}");
        // Without a constraint of its own, the line sets nothing.
        t.icon[0][IVTOT + nc - 1] = 0;
        let w = write_run(&t, &controls, &UnitNames::default(), false);
        assert_eq!(read_otherwise(&w, &t, &controls), vec![], "{names:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]
    /// T3575: whatever the controls are called, a file with nothing to say
    /// of it gives every variable its constraint back.
    #[test]
    fn a_silent_file_reads_back(
        (names, icons) in proptest::collection::btree_set("[ab:=>-]{1,4}|[abhpl2V/]{1,3}", 1..=3)
            .prop_flat_map(|names| {
                let n = names.len();
                let icon = proptest::collection::vec(0..=ICTOT + n, IVTOT + n);
                (Just(names), proptest::collection::vec(icon, 1..=3))
            }),
    ) {
        let controls: Vec<&[u8]> = names.iter().map(|n| n.as_bytes()).collect();
        let mut t = RunTables::zeroed(controls.len());
        t.nrun = icons.len();
        for (ir, icon) in icons.iter().enumerate() {
            t.titles[ir] = Some("t".into());
            t.icon[ir].clone_from(icon);
        }
        let w = write_run(&t, &controls, &UnitNames::default(), false);
        let mut b = RunTables::zeroed(controls.len());
        let r = read_run_bytes(&w, &RunNames::new(&controls), &mut b);
        let told = read_otherwise(&w, &t, &controls);
        if told.is_empty() {
            prop_assert_eq!(&r.error, &None);
            prop_assert_eq!(b.nrun, t.nrun);
            prop_assert_eq!(&b.icon[..t.nrun], &t.icon[..t.nrun]);
        }
        let lines = w.split(|&c| c == b'\n').count();
        prop_assert!(told.iter().all(|(n, m)| (1..=lines).contains(n) && !m.is_empty()));
    }
}
