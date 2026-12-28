//! T214: the warnings for a surface over AVL's chordwise (`KCMAX` = 50) or
//! spanwise (`KSMAX` = 500) vortex limits in MAKESURF, on the surface's
//! `Nchordwise Cspace [Nspanwise Sspace]` line, in line order.

use proptest::prelude::*;
use volar_io::avl::{
    CHORD_VORTEX_LIMIT, SPAN_VORTEX_LIMIT, Warning, makesurf_overflow_message, parse_avl,
};

const HEAD: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\n";
const SECS: &str = "SECTION\n0 0 0 1 0\nSECTION\n0 2 0 1 0\n";

fn warnings(src: &str) -> Vec<Warning> {
    parse_avl(&format!("{HEAD}{src}")).unwrap().warnings
}

fn over(line: usize, what: &str, n: i32) -> Warning {
    let (limit, name) = if what == "Nchordwise" {
        (50, "KCMAX")
    } else {
        (500, "KSMAX")
    };
    Warning::new(
        line,
        format!(
            "{what} {n} is over AVL's limit of {limit}; AVL 3.52 prints \
             \"* MAKESURF: Array overflow.  Increase {name} to{n:>12}\" and uses {limit}"
        ),
    )
}

/// T3409: the warning beside it for a surface built with 500 strips.
fn full(line: usize, name: &str) -> Warning {
    Warning::new(
        line,
        format!(
            "surface '{name}': with 500 strips AVL 3.52 and VOLAR put the first one's control point \
             at the other end, which spoils the loads; use 499 or fewer"
        ),
    )
}

#[test]
fn limits_and_messages() {
    assert_eq!((CHORD_VORTEX_LIMIT, SPAN_VORTEX_LIMIT), (50, 500));
    assert_eq!(
        makesurf_overflow_message("KCMAX", 51),
        "* MAKESURF: Array overflow.  Increase KCMAX to          51"
    );
    assert_eq!(
        makesurf_overflow_message("KSMAX", 600),
        "* MAKESURF: Array overflow.  Increase KSMAX to         600"
    );
}

#[test]
fn only_over_the_limits() {
    let none = [
        "50 1.0",
        "0 1.0",
        "-60 1.0",
        "50 1 499 1",
        "50 1 499.9989 1",
        "1 1 0 1",
        "1 1 -900 1",
        "50.9989 1",
        // No vortices at all.
        "0 1 500 1",
    ];
    for p in none {
        assert_eq!(warnings(&format!("SURFACE\nW\n{p}\n{SECS}")), vec![], "{p}");
    }
    // The counts over a limit, and whether the surface gets 500 strips.
    type Case = (&'static str, Vec<(&'static str, i32)>, bool);
    let cases: [Case; 9] = [
        ("50 1 500 1", vec![], true),
        ("1 1 500.9989 1", vec![], true),
        ("51 1.0", vec![("Nchordwise", 51)], false),
        ("50.999 1.0", vec![("Nchordwise", 51)], false),
        ("1 1 501 1", vec![("Nspanwise", 501)], true),
        (
            "60 1 600 1",
            vec![("Nchordwise", 60), ("Nspanwise", 600)],
            true,
        ),
        ("0 1 600 1", vec![("Nspanwise", 600)], false),
        // Three numbers: AVL reads no Nspanwise (NINPUT < 4).
        ("60 1 600", vec![("Nchordwise", 60)], false),
        ("1 1 2147483647 1", vec![("Nspanwise", 2_147_483_647)], true),
    ];
    for (p, want, strips) in cases {
        let w = warnings(&format!("SURFACE\nW\n{p}\n{SECS}"));
        let mut want: Vec<Warning> = want.iter().map(|(what, n)| over(8, what, *n)).collect();
        want.extend(strips.then(|| full(8, "W")));
        assert_eq!(w, want, "{p}");
    }
}

/// T3409: without a surface's `Nspanwise` its sections' counts, but for the
/// last one's, are its strips.
#[test]
fn five_hundred_strips_by_section() {
    for (surface, spans, strips) in [
        ("", [250, 250, 0], true),
        ("", [249, 250, 0], false),
        ("", [249, 250, 300], false),
        (" 0 1", [300, 200, 7], true),
        (" 499 1", [250, 250, 0], false),
        (" 500 1", [1, 1, 0], true),
    ] {
        let sections: String = (0..3)
            .map(|k| format!("SECTION\n0 {k} 0 1 0 {} 1\n", spans[k]))
            .collect();
        let w = warnings(&format!("SURFACE\nW\n4 1{surface}\n{sections}"));
        let want: Vec<Warning> = strips.then(|| full(8, "W")).into_iter().collect();
        assert_eq!(w, want, "{surface} {spans:?}");
    }
}

#[test]
fn once_per_surface_in_line_order_with_bodies() {
    let src = format!(
        "SURFACE\nWing\n70 1 4 1\nYDUPLICATE\n0\nFOO\n{SECS}\
         BODY\nPod\n150 1\nSURFACE\nTail\n4 1 510 1\n{SECS}"
    );
    let w = warnings(&src);
    let klmax = |line: usize, n: i32| {
        Warning::new(
            line,
            format!(
                "Nbody {n} is over AVL's limit of 101 nodes; AVL 3.52 prints \
                 \"* MAKEBODY: Array overflow.  Increase KLMAX to{n:>12}\" and, like VOLAR, uses 101"
            ),
        )
    };
    assert_eq!(
        w,
        vec![
            over(8, "Nchordwise", 70),
            Warning::new(11, "line ignored: FOO"),
            klmax(18, 150),
            over(21, "Nspanwise", 510),
            full(21, "Tail"),
        ]
    );
}

proptest! {
    /// One warning per count over its limit, Nchordwise first, on the
    /// surface's line; the list stays in line order.
    #[test]
    fn per_surface(ss in proptest::collection::vec((-5i32..120, prop::option::of(-5i32..900)), 0..6)) {
        let mut src = String::new();
        let mut want = Vec::new();
        let mut line = 6;
        for (i, (nc, ns)) in ss.iter().enumerate() {
            let p = match ns {
                Some(ns) => format!("{nc} 1.0 {ns} 1.0"),
                None => format!("{nc} 1.0"),
            };
            src += &format!("SURFACE\nS{i}\n{p}\n{SECS}");
            if *nc > 50 {
                want.push(over(line + 2, "Nchordwise", *nc));
            }
            if let Some(ns) = ns && *ns > 500 {
                want.push(over(line + 2, "Nspanwise", *ns));
            }
            if *nc > 0 && ns.is_some_and(|ns| ns >= 500) {
                want.push(full(line + 2, &format!("S{i}")));
            }
            line += 7;
        }
        let w = warnings(&src);
        prop_assert!(w.windows(2).all(|p| p[0].line <= p[1].line));
        prop_assert_eq!(w, want);
    }
}
