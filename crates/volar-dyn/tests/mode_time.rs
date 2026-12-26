//! T859: MODE's `T` menu (time-integration settings) replayed on recorded
//! AVL 3.52 sessions (`tests/data/modetime`, see its README): VOLAR's text
//! equals AVL's byte for byte from the first settings block to the prompt
//! that got the blank line, and the settings it ends with are the ones
//! AVL printed last.

use volar_dyn::modetime::{TimeMenu, TimeSettings, time_menu, time_settings_listing};
use volar_io::userio::InputEnded;
use volar_testdata::workspace_root;

/// The lines MODE's `T` read: those after `mode` and `t`, up to and with
/// the blank line at the `Select item` prompt that ends it.
fn replay(scenario: &str) -> (String, String, TimeMenu) {
    let dir = workspace_root().join("tests/data/modetime");
    let keys = std::fs::read_to_string(dir.join(format!("{scenario}.keys"))).unwrap();
    let log = std::fs::read_to_string(dir.join(format!("{scenario}.log"))).unwrap();
    let lines: Vec<&str> = keys.lines().collect();
    assert_eq!(&lines[..2], ["mode", "t"]);
    let mut menu = TimeMenu::default();
    let (text, end) = time_menu(&mut menu, lines[2..].iter().copied());
    assert_eq!(end, Ok(()), "{scenario}");
    let start = log
        .find("\n ===========================\n  I ntegration")
        .unwrap();
    let got = &log[start..(start + text.len()).min(log.len())];
    if got != text {
        let k = got
            .bytes()
            .zip(text.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or(got.len().min(text.len()));
        panic!(
            "{scenario}: differs at byte {k}:\nAVL:  {:?}\nVOLAR: {:?}",
            &got[k.saturating_sub(200)..(k + 80).min(got.len())],
            &text[k.saturating_sub(200)..(k + 80).min(text.len())]
        );
    }
    // MODE's menu prompt follows the menu's blank line.
    let rest = &log[start + text.len()..];
    assert!(
        rest.starts_with("\n .MODE   c>  "),
        "{scenario}: {:?}",
        &rest[..40.min(rest.len())]
    );
    (text, log, menu)
}

#[test]
fn defaults_are_avls() {
    let s = TimeSettings::default();
    assert_eq!(
        (s.dt_integration, s.dt_frame, s.movie_time),
        (0.025, 0.05, 10.0)
    );
    assert_eq!(
        time_settings_listing(&s),
        "\n ===========================\n  I ntegration  delta(t): 0.25000E-01\n  O utput-frame delta(t): 0.50000E-01\n  M aximum movie time   :  10.000    \n"
    );
}

#[test]
fn plane_session() {
    let (text, _, menu) = replay("plane-settings");
    let s = menu.settings;
    assert_eq!(
        (s.dt_integration, s.dt_frame, s.movie_time),
        (1.5, 0.2, -4.0)
    );
    // "m ," set the stale number of "O 2,3".
    assert!(text.contains("  M aximum movie time   :  2.0000    "));
    assert_eq!(text.matches("Item not recognized").count(), 2);
    assert_eq!(text.matches("Select item,value").count(), 12);
}

#[test]
fn b737_session() {
    let (text, _, menu) = replay("b737-settings");
    let s = menu.settings;
    assert_eq!(s.dt_integration, 0.04);
    assert!(s.dt_frame == 0.0 && s.dt_frame.is_sign_negative());
    assert_eq!(s.movie_time, 7.0);
    // The first "M ," reads the start value 0.
    assert!(text.contains("  M aximum movie time   :  0.0000    "));
    assert!(text.contains(": 0.10000E+41\n"));
    // "m" then a blank line (skipped), another, and 7: one prompt.
    assert!(text.contains("c>   Enter new maximum movie time: \n"));
    assert_eq!(menu.last_number, -0.0);
}

#[test]
fn every_item_word_and_case() {
    for (line, which) in [
        ("i 1", 0),
        ("I 1", 0),
        ("integ 1", 0),
        ("o 1", 1),
        ("Output 1", 1),
        ("m 1", 2),
        ("MAX 1", 2),
    ] {
        let mut menu = TimeMenu::default();
        let (_, end) = time_menu(&mut menu, [line, ""]);
        assert_eq!(end, Ok(()));
        let s = menu.settings;
        let mut want = [0.025, 0.05, 10.0];
        want[which] = 1.0;
        assert_eq!([s.dt_integration, s.dt_frame, s.movie_time], want, "{line}");
        assert_eq!(menu.last_number, 1.0);
    }
    for line in ["x 1", "/", "5", "t 2"] {
        let mut menu = TimeMenu::default();
        let (text, end) = time_menu(&mut menu, [line, ""]);
        assert_eq!(end, Ok(()));
        assert_eq!(menu.settings, TimeSettings::default(), "{line}");
        assert!(text.contains("c>   Item not recognized\n"), "{line}");
    }
}

#[test]
fn prompt_reads_like_a_list_directed_read() {
    // (answer lines, value, prompts)
    let cases: [(&[&str], f64, usize); 7] = [
        (&["0.5"], 0.5, 1),
        (&["", "  ", "0.5"], 0.5, 1),
        (&["/"], 0.025, 1),
        (&[","], 0.025, 1),
        (&["abc", "x", "2d-1"], 0.2, 3),
        (&["3 4"], 3.0, 1),
        (&["1e40"], 1e40, 1),
    ];
    for (answers, value, prompts) in cases {
        let mut menu = TimeMenu::default();
        let mut input = vec!["i"];
        input.extend_from_slice(answers);
        input.push("");
        let (text, end) = time_menu(&mut menu, input);
        assert_eq!(end, Ok(()), "{answers:?}");
        assert_eq!(menu.settings.dt_integration, value, "{answers:?}");
        assert_eq!(
            text.matches(" Enter new integration delta(t): ").count(),
            prompts,
            "{answers:?}"
        );
        // A prompt's answer is not a command-line number.
        assert_eq!(menu.last_number, 0.0, "{answers:?}");
    }
}

#[test]
fn empty_field_takes_the_last_number() {
    let mut menu = TimeMenu::default();
    let (_, end) = time_menu(&mut menu, ["o 3,4", "m ,", "i , 9", ""]);
    assert_eq!(end, Ok(()));
    let s = menu.settings;
    assert_eq!(
        (s.dt_integration, s.dt_frame, s.movie_time),
        (3.0, 3.0, 3.0)
    );
    // A comment or a word asks.
    let mut menu = TimeMenu::default();
    let (text, end) = time_menu(&mut menu, ["i !5", "0.1", "o word", "0.2", ""]);
    assert_eq!(end, Ok(()));
    assert_eq!(
        (menu.settings.dt_integration, menu.settings.dt_frame),
        (0.1, 0.2)
    );
    assert_eq!(text.matches("Enter new").count(), 2);
}

#[test]
fn input_running_out_stops() {
    for input in [
        &[][..],
        &["i"][..],
        &["i", "abc"][..],
        &["i", ""][..],
        &["i 2"][..],
    ] {
        let mut menu = TimeMenu::default();
        let (_, end) = time_menu(&mut menu, input.iter().copied());
        assert_eq!(end, Err(InputEnded), "{input:?}");
    }
}
