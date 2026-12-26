//! T3128: the main menu's `PLOP` against the recorded session of
//! `tests/data/plop` (every visit of the menu byte for byte), and what each
//! command leaves in the options.

use volar_aero::options::InputEnded;
use volar_aero::plotmenu::{PlotOptions, plot_listing, plot_menu};
use volar_testdata::workspace_root;

/// Runs the menu on `keys` (it must leave it) and returns the text.
fn menu(o: &mut PlotOptions, keys: &str) -> String {
    let mut out = String::new();
    plot_menu(o, &mut keys.lines(), &mut out).unwrap();
    out
}

fn after(keys: &str) -> PlotOptions {
    let mut o = PlotOptions::default();
    menu(&mut o, &format!("{keys}\n\n"));
    o
}

#[test]
fn every_visit_prints_avls_text() {
    let read = |f: &str| {
        std::fs::read_to_string(workspace_root().join("tests/data/plop").join(f)).unwrap()
    };
    let (keys, log) = (read("plane-plop.keys"), read("plane-plop.log"));
    let mut lines = keys.lines();
    let (mut o, mut at, mut visits) = (PlotOptions::default(), 0, 0);
    while let Some(l) = lines.next() {
        if !l.eq_ignore_ascii_case("plop") {
            continue;
        }
        let mut text = String::new();
        plot_menu(&mut o, &mut lines, &mut text).unwrap();
        // The next menu of the log, up to the main menu's prompt after it.
        let start = at + log[at..].find(" ......").expect("another menu");
        let end = start + log[start..].find("\n AVL   c>").unwrap();
        assert_eq!(text, log[start..end], "visit {visits}");
        at = end;
        visits += 1;
    }
    assert!(!log[at..].contains("Option, Value"), "a menu is left");
    assert_eq!(visits, 6);
}

#[test]
fn commands_change_their_own_option() {
    let start = PlotOptions::default();
    let with = |f: &dyn Fn(&mut PlotOptions)| {
        let mut o = start.clone();
        f(&mut o);
        o
    };
    for (keys, want) in [
        ("g", with(&|o| o.graphics = false)),
        ("C", with(&|o| o.color = false)),
        ("i", with(&|o| o.files = true)),
        ("b", with(&|o| o.cursor = true)),
        // Reverse video is not in the menu's text.
        ("r", with(&|o| o.reverse = true)),
        ("a .5", with(&|o| o.aspect = 0.5)),
        ("a\n.5", with(&|o| o.aspect = 0.5)),
        ("s 7", with(&|o| o.size = 7.0)),
        ("f .02", with(&|o| o.font = 0.02)),
        ("w .5", with(&|o| o.screen = 0.5)),
        ("w -.5", with(&|o| o.screen = 0.5)),
        ("p 8.5 11", with(&|o| o.page = [8.5, 11.0])),
        ("p 8.5\n11", with(&|o| o.page = [8.5, 11.0])),
        ("p 8.5\n", with(&|o| o.page = [8.5, 8.5])),
        ("p\n\n9", with(&|o| o.page = [11.0, 9.0])),
        ("m\n.1\nx\n.2", with(&|o| o.margins = [0.1, 0.2])),
        // A null number is zero, a line with a word has no numbers.
        ("m ,.3", with(&|o| o.margins = [0.0, 0.3])),
        ("s 7 x\n", start.clone()),
        ("h", start.clone()),
        ("", start.clone()),
        // Landscape to portrait: the page turns with the plot.
        (
            "o",
            with(&|o| {
                o.screen = -0.7;
                o.page = [8.5, 11.0];
            }),
        ),
        (
            "o\nw .5",
            with(&|o| {
                o.screen = -0.5;
                o.page = [8.5, 11.0];
            }),
        ),
        ("o\no", start.clone()),
        ("g\ng\nc\nc\ni\ni\nb\nb\nr\nr", start.clone()),
    ] {
        assert_eq!(after(keys), want, "{keys:?}");
    }
    assert!(plot_listing(&after("r")) == plot_listing(&start));
}

#[test]
fn the_input_can_end_at_every_question() {
    for keys in [
        "", "g", "s", "a", "p", "p 1", "p\n1", "m", "m 1", "f", "w", "s\nx",
    ] {
        let mut out = String::new();
        let r = plot_menu(&mut PlotOptions::default(), &mut keys.lines(), &mut out);
        assert_eq!(r, Err(InputEnded), "{keys:?}");
        assert!(out.ends_with(">  "), "{keys:?}: {out:?}");
    }
}

#[test]
fn a_word_for_a_letter_and_an_unknown_one() {
    let mut o = PlotOptions::default();
    let text = menu(&mut o, "size 4\nx\n0\n");
    assert_eq!(o.size, 4.0);
    assert_eq!(text.matches(" *** Item not recognized ***\n").count(), 1);
    assert_eq!(text.matches("G raphics-enable").count(), 3);
}
