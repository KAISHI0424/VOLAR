//! T219: `check_spanwise` on parsed files (the AVL-run scenarios are in
//! `volar-cli/tests/check.rs`).

use volar_geom::input::{SpanwiseError, check_spanwise};
use volar_geom::span::SpanSpacingStop;
use volar_io::avl::parse_avl;

const HEAD: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\n";

fn surface(name: &str, p: &str, ys: &[f64]) -> String {
    let mut s = format!("SURFACE\n{name}\n{p}\n");
    for y in ys {
        s += &format!("SECTION\n0 {y} 0 1 0\n");
    }
    s
}

#[test]
fn first_surface_avl_stops_on() {
    let src = format!(
        "{HEAD}{}{}{}",
        surface("Ok", "4 1 8 1", &[0.0, 1.0, 2.0]),
        surface("Bad", "4 1 1 0", &[0.0, 1.0, 2.0]),
        surface("Worse", "4 1 1 0", &[0.0, 1.0, 2.0, 3.0]),
    );
    let f = parse_avl(&src).unwrap();
    let e = check_spanwise(&f).unwrap_err();
    assert_eq!(
        e,
        SpanwiseError {
            line: 17,
            surface: "Bad".into(),
            n_span: 1,
            stop: SpanSpacingStop { section: 2 }
        }
    );
    assert_eq!(
        e.to_string(),
        "surface 'Bad': Nspanwise 1 is too few for its sections; AVL 3.52 prints \
         \"*** Cannot adjust spanwise spacing at section  2, on surface Bad *** Insufficient \
         number of spanwise vortices to work with\" and stops"
    );
}

#[test]
fn surfaces_without_a_surface_nspanwise_are_not_checked_here() {
    for p in ["4 1", "4 1 0 1", "4 1 0.0009 1"] {
        let src = format!("{HEAD}{}", surface("W", p, &[0.0, 1.0, 2.0, 3.0]));
        assert_eq!(check_spanwise(&parse_avl(&src).unwrap()), Ok(()), "{p}");
    }
    // x does not matter; the y-z trace does: a section straight behind
    // another is a zero-length interval.
    let src = format!(
        "{HEAD}SURFACE\nW\n4 1 6 1\nSECTION\n0 0 0 1 0\nSECTION\n5 0 0 1 0\nSECTION\n0 1 0 1 0\n"
    );
    assert!(check_spanwise(&parse_avl(&src).unwrap()).is_err());
    let src = format!(
        "{HEAD}SURFACE\nW\n4 1 6 1\nSECTION\n0 0 0 1 0\nSECTION\n5 0.5 0 1 0\nSECTION\n0 1 0 1 0\n"
    );
    assert_eq!(check_spanwise(&parse_avl(&src).unwrap()), Ok(()));
}

/// T3909: what VOLAR's own messages say of such a surface.
#[test]
fn the_stop_is_a_sentence() {
    assert_eq!(
        SpanSpacingStop { section: 2 }.to_string(),
        "section 2: too few spanwise vortices to place one on each side of it"
    );
}
