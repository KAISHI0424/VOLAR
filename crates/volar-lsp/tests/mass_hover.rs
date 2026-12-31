//! T515: hover help and column hints for `.mass` files.

use std::path::{Path, PathBuf};

use lsp_types::{Hover, HoverContents, InlayHintLabel, Position, Range};
use proptest::prelude::*;
use volar_lsp::layout::lsp_lines;
use volar_lsp::mass::{MassRole, mass_hover, mass_inlay_hints, mass_role};
use volar_testdata::{runs_dir, workspace_root};

fn read(path: &Path) -> String {
    volar_io::text::decode(&std::fs::read(path).unwrap())
        .text
        .into_owned()
}

fn text_of(h: &Hover) -> &str {
    match &h.contents {
        HoverContents::Markup(m) => &m.value,
        other => panic!("not markup: {other:?}"),
    }
}

fn show(text: &str, line: u32, ch: u32) -> String {
    match mass_hover(text, Position::new(line, ch)) {
        None => format!("{line}:{ch} none"),
        Some(h) => {
            let r = h.range.unwrap();
            format!(
                "{line}:{ch} {}-{} | {}",
                r.start.character,
                r.end.character,
                text_of(&h).replace('\n', "\\n")
            )
        }
    }
}

fn everything() -> Range {
    Range::new(Position::new(0, 0), Position::new(u32::MAX, 0))
}

fn label(h: &lsp_types::InlayHint) -> String {
    match &h.label {
        InlayHintLabel::String(s) => s.clone(),
        other => panic!("{other:?}"),
    }
}

fn mass_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(mass_files(&p));
        } else if p.extension().and_then(|x| x.to_str()) == Some("mass") {
            out.push(p);
        }
    }
    out.sort();
    out
}

#[test]
fn exact_hover_text_on_b737() {
    let t = read(&runs_dir().join("b737.mass"));
    let got: Vec<String> = [
        (10, 2),
        (11, 8),
        (17, 0),
        (18, 1),
        (28, 5),
        (30, 2),
        (31, 3),
        (32, 33),
        (32, 60),
        (43, 10),
    ]
    .iter()
    .map(|&(l, c)| show(&t, l, c))
    .collect();
    assert_eq!(
        got,
        [
            "10:2 0-7 | **Lunit** - the length unit: its size and name (`Lunit = 0.0254 m` for inches). Scales the table and all lengths and areas of the .avl file; 1 Lunit if absent.\\n\\nUnits AVL derives from this file's Lunit, Munit and Tunit:\\n- force: 0.138227 `N`\\n- area: 0.092903 `m^2`\\n- velocity: 0.3048 `m/s`\\n- acceleration: 0.3048 `m/s^2`\\n- inertia: 0.0421315 `kg-m^2`\\n- density: 16.0152 `kg/m^3`",
            // T2449: the value as AVL reads it.
            "11:8 8-17 | **1 Munit = 0.4535 kg**",
            "17:0 0-5 | **g** - gravitational acceleration, the default for trim, in the units above; 1.0 if absent. (AVL takes any line with a lowercase g before the = as this one.)",
            "18:1 0-5 | **rho** - air density, the default for trim, in the units above; 1.0 if absent.",
            "28:5 none",
            "30:2 2-6 | **mass** multiplier - applied to the mass column of every row after this line (until the next * line)\\n\\nApplies to 9 rows, on lines 32 to 40. Line 32 (cockpit) keeps mass 1700.63 kg.",
            "31:3 2-8 | **mass** (Munit) - the item's mass\\n\\nmass table, column 1",
            "32:33 30-36 | **Ixx** (Munit Lunit^2) - moment of inertia int (y^2 + z^2) dm about the item's own CG [optional, default 0]\\n\\nmass table, column 5",
            // T2441: the row's label gives the item as AVL keeps it.
            // T2517: scaled by Lunit = 0.3048 m and Munit = 0.4535 kg.
            "32:60 58-64 | **wing**: mass 11008.7 kg at x 22.098, y 0, z -0.381 m; Ixx 421315, Iyy 5266.44, Izz 426582, Ixy 0, Ixz 0, Iyz 0 kg-m^2 (after the `*` and `+` lines)",
            "43:10 10-14 | **x** adder (Lunit) - added to the x column of every row after this line (until the next + line)\\n\\nApplies to the row on line 45. Line 45 (PAX) keeps x 20.1168 m.",
        ]
    );
}

#[test]
fn roles_follow_masget() {
    assert_eq!(mass_role("# c"), MassRole::Comment);
    assert_eq!(mass_role("! c"), MassRole::Comment);
    assert_eq!(mass_role(" # c"), MassRole::Row);
    assert_eq!(mass_role("* 1 1"), MassRole::Multipliers);
    assert_eq!(mass_role("+ 0 1"), MassRole::Adders);
    assert_eq!(mass_role("Lunit = 1 m"), MassRole::Parameter("Lunit"));
    // First match in AVL's order wins; g matches any lowercase g.
    assert_eq!(mass_role("Munit Lunit = 1"), MassRole::Parameter("Lunit"));
    assert_eq!(mass_role("weight = 3"), MassRole::Parameter("g"));
    assert_eq!(mass_role("rho = 1.2"), MassRole::Parameter("rho"));
    assert_eq!(mass_role("= 3"), MassRole::Row);
    assert_eq!(mass_role("mass = 3"), MassRole::Row);
    assert_eq!(mass_role(""), MassRole::Row);
}

#[test]
fn exact_hints_on_a_small_file() {
    let t = "Lunit = 1 m\n# mass x\n*  2 1\n 1.0 2.0, 3.0 4 5 6 7 8 9 10 11 ! big\n 1 x 3\n\n+ 0\n";
    let got: Vec<String> = mass_inlay_hints(t, everything())
        .iter()
        .map(|h| format!("{}:{} {}", h.position.line, h.position.character, label(h)))
        .collect();
    assert_eq!(
        got,
        [
            "2:3 mass:",
            "2:5 x:",
            "3:1 mass:",
            "3:5 x:",
            "3:10 y:",
            "3:14 z:",
            "3:16 Ixx:",
            "3:18 Iyy:",
            "3:20 Izz:",
            "3:22 Ixy:",
            "3:24 Ixz:",
            "3:26 Iyz:",
            "4:1 mass:",
            "6:2 mass:",
        ]
    );
}

#[test]
fn hints_stop_at_avls_column_limits_and_count_utf16() {
    let long = format!("{}1 2", " ".repeat(126));
    let hints = mass_inlay_hints(&long, everything());
    assert_eq!(hints.len(), 1, "only the number inside column 128");
    assert_eq!(hints[0].position.character, 126);
    let star = format!("*{}1 2", " ".repeat(77));
    assert_eq!(mass_inlay_hints(&star, everything()).len(), 1);
    // The row label after "!" can hold any character; numbers before it
    // are where they are.
    let t = "1 2 ! 😀\n😀\n";
    assert_eq!(mass_inlay_hints(t, everything()).len(), 2);
    assert_eq!(
        show("Lunit😀 = 1 m\n", 0, 6),
        "0:6 0-9 | **Lunit** - the length unit: its size and name (`Lunit = 0.0254 m` for inches). Scales the table and all lengths and areas of the .avl file; 1 Lunit if absent.\\n\\nUnits AVL derives from this file's Lunit, Munit and Tunit:\\n- force: 1 `Munit-m/Tunit^2`\\n- area: 1 `m^2`\\n- velocity: 1 `m/Tunit`\\n- acceleration: 1 `m/Tunit^2`\\n- inertia: 1 `Munit-m^2`\\n- density: 1 `Munit/m^3`"
    );
}

/// Numbers at the start of a row, counted without the crate's helpers.
fn leading_numbers(line: &str, skip: usize) -> usize {
    let body: String = line.chars().skip(skip).take_while(|&c| c != '!').collect();
    body.split([' ', '\t', ','])
        .filter(|w| !w.is_empty())
        .take_while(|w| w.replace(['d', 'D'], "e").parse::<f64>().is_ok())
        .count()
        .min(10)
}

#[test]
fn one_hint_per_number_on_every_table_row_of_every_sample() {
    let mut files = mass_files(&runs_dir());
    files.extend(mass_files(&workspace_root().join("tests/data/avl-quirks")));
    let mut rows = 0;
    for p in &files {
        let t = read(p);
        let hints = mass_inlay_hints(&t, everything());
        let items = volar_io::mass::parse_mass(&t).items;
        for (n, line) in lsp_lines(&t).iter().enumerate() {
            let on = hints
                .iter()
                .filter(|h| h.position.line as usize == n)
                .count();
            match mass_role(line) {
                MassRole::Row => {
                    let want = leading_numbers(line, 0);
                    if line.chars().count() <= 128 {
                        assert_eq!(on, want, "{p:?} line {}", n + 1);
                    }
                    if items.iter().any(|it| it.line == n + 1) {
                        rows += 1;
                    }
                }
                MassRole::Multipliers | MassRole::Adders => {
                    assert_eq!(on, leading_numbers(line, 1), "{p:?} line {}", n + 1);
                }
                _ => assert_eq!(on, 0, "{p:?} line {}", n + 1),
            }
        }
    }
    assert!(rows > 100, "{rows}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// A hover's range holds the position, and a hint sits on a hovered number.
    #[test]
    fn hover_ranges_hold_the_position(line in 0u32..60, ch in 0u32..80) {
        let t = read(&runs_dir().join("b737.mass"));
        if let Some(h) = mass_hover(&t, Position::new(line, ch)) {
            let r = h.range.unwrap();
            prop_assert_eq!(r.start.line, line);
            prop_assert!(r.start.character <= ch && ch < r.end.character);
        }
        for h in mass_inlay_hints(&t, everything()).iter().filter(|h| h.position.line == line) {
            prop_assert!(mass_hover(&t, h.position).is_some());
        }
    }
}

/// T2409: the total mass and CG after the last mass row, with the
/// inertia about the CG as tooltip; checked by hand on a small file,
/// against MASGET's sums on every sample, and with nothing to sum.
#[test]
fn total_mass_hint_after_the_last_row() {
    use volar_lsp::mass::mass_total_hint;
    let tip = |h: &lsp_types::InlayHint| match &h.tooltip {
        Some(lsp_types::InlayHintTooltip::String(s)) => s.clone(),
        _ => panic!("a plain tooltip"),
    };
    // Two items: 1 kg at x 0, 3 kg at x 2 (times the * multipliers 2 and 1
    // on mass and x): CG x = (2*0 + 6*2)/8 = 1.5.
    let t = "Lunit = 1 m\nMunit = 1 kg\n*  2 1\n 1 0 0 0\n 3 2 0.5 -1 ! tail\n\n";
    let h = mass_total_hint(t, everything()).unwrap();
    assert_eq!((h.position.line, h.position.character), (4, 18));
    assert_eq!(label(&h), "total 8 kg, CG x 1.5 y 0.375 z -0.75 m");
    // About the CG (offsets -1.5, -0.375, 0.75 and 0.5, 0.125, -0.25):
    // Ixx = 2*(0.375^2 + 0.75^2) + 6*(0.125^2 + 0.25^2) = 1.875,
    // Iyy = 2*(1.5^2 + 0.75^2) + 6*(0.5^2 + 0.25^2) = 7.5, Izz = 6.375.
    assert_eq!(
        tip(&h),
        "2 mass items. About the CG, in kg-m^2: Ixx 1.875, Iyy 7.5, Izz 6.375, Ixy 1.5, Ixz -3, Iyz -0.75."
    );
    // Not when the row's end is outside the asked range.
    let early = lsp_types::Range::new(
        lsp_types::Position::new(0, 0),
        lsp_types::Position::new(4, 18),
    );
    assert!(mass_total_hint(t, early).is_none());
    // No rows, or masses that sum to zero: no hint.
    assert!(mass_total_hint("Lunit = 1 m\n", everything()).is_none());
    assert!(mass_total_hint("1 0 0 0\n-1 1 0 0\n", everything()).is_none());
    // Every sample: the label's numbers are MASGET's, to 6 digits.
    for p in mass_files(&runs_dir()) {
        let bytes = std::fs::read(&p).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let file = volar_io::mass::parse_mass(&text);
        let Some(props) = file.properties() else {
            assert!(mass_total_hint(&text, everything()).is_none(), "{p:?}");
            continue;
        };
        let h = mass_total_hint(&text, everything()).unwrap();
        assert_eq!(
            h.position.line as usize,
            file.items.last().unwrap().line - 1,
            "{p:?}"
        );
        let got: Vec<f64> = label(&h)
            .split_whitespace()
            .filter_map(|w| w.trim_end_matches(',').parse().ok())
            .collect();
        let want = [props.mass, props.cg[0], props.cg[1], props.cg[2]];
        assert_eq!(got.len(), 4, "{p:?}: {}", label(&h));
        for (g, w) in got.iter().zip(want) {
            assert!(
                (g - w).abs() <= 5e-6 * w.abs().max(1e-300),
                "{p:?}: {g} vs {w}"
            );
        }
        assert!(tip(&h).starts_with(&format!("{} mass item", file.items.len())));
    }
}

/// T2411: the Lunit, Munit and Tunit lines list the derived units (the
/// same list on each, from the whole file); g and rho do not; the units
/// follow the file's own names (slug-ft/s^2 is lb).
#[test]
fn unit_lines_list_the_derived_units() {
    let hover = |t: &str, line: u32| -> String {
        match mass_hover(t, lsp_types::Position::new(line, 1))
            .unwrap()
            .contents
        {
            lsp_types::HoverContents::Markup(m) => m.value,
            other => panic!("{other:?}"),
        }
    };
    let t = "Lunit = 1 ft\nMunit = 1 slug\nTunit = 1 s\ng = 32.2\nrho = 0.0023\n";
    let list = "\n\nUnits AVL derives from this file's Lunit, Munit and Tunit:\n- force: 1 `lb`\n- area: 1 `ft^2`\n- velocity: 1 `ft/s`\n- acceleration: 1 `ft/s^2`\n- inertia: 1 `slug-ft^2`\n- density: 1 `slug/ft^3`";
    for line in 0..3 {
        let h = hover(t, line);
        assert!(h.ends_with(list), "{line}: {h}");
        assert_eq!(h.matches("Units AVL derives").count(), 1);
    }
    for line in 3..5 {
        assert!(!hover(t, line).contains("Units AVL derives"), "{line}");
    }
    // Scaled units: 2 m, 3 kg, 0.5 s.
    let t = "Lunit = 2 m\nMunit = 3 kg\nTunit = 0.5 s\n";
    assert!(hover(t, 1).ends_with(
        "\n- force: 24 `N`\n- area: 4 `m^2`\n- velocity: 4 `m/s`\n- acceleration: 8 `m/s^2`\n- inertia: 12 `kg-m^2`\n- density: 0.375 `kg/m^3`"
    ));
}

/// T2439: the Outline of a `.mass` file: its unit lines, then each row
/// by its label, with the multiplied mass and location as detail.
#[test]
fn mass_file_outline() {
    let t = read(&runs_dir().join("b737.mass"));
    let symbols = volar_lsp::mass::mass_symbols(&t);
    let shown: Vec<(u32, &str, &str)> = symbols
        .iter()
        .map(|s| {
            (
                s.range.start.line,
                s.name.as_str(),
                s.detail.as_deref().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        &shown[..7],
        [
            (10, "Lunit", "0.3048 m"),
            (11, "Munit", "0.4535 kg"),
            (12, "Tunit", "1.0 s"),
            (17, "g", "9.81"),
            (18, "rho", "0.38"),
            // The * line multiplies by 1.25: 3000 -> 3750, x 8 -> 10, z 5 -> 6.25.
            // T2519: then scaled by Munit 0.4535 kg and Lunit 0.3048 m
            // (3750 * 0.4535 is 1700.625 in binary: a half goes up, T3869).
            (31, "cockpit", "1700.63 kg at (3.048, 0, 1.905) m"),
            (32, "wing", "11008.7 kg at (22.098, 0, -0.381) m"),
        ]
    );
    assert_eq!(symbols[0].kind, lsp_types::SymbolKind::CONSTANT);
    assert_eq!(symbols[5].kind, lsp_types::SymbolKind::OBJECT);
    // A row without a label is named by its line.
    let small = "Lunit = 1 m\n 2 1 0 0\n 3 0 0 0 ! tail\n";
    let names: Vec<String> = volar_lsp::mass::mass_symbols(small)
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, ["Lunit", "line 2", "tail"]);
    assert!(volar_lsp::mass::mass_symbols("").is_empty());
    // Every sample: one symbol per parameter line and per row AVL keeps,
    // in file order.
    for p in mass_files(&runs_dir()) {
        let t = read(&p);
        let file = volar_io::mass::parse_mass(&t);
        let params = t
            .lines()
            .filter(|l| matches!(volar_lsp::mass::mass_role(l), MassRole::Parameter(_)))
            .count();
        let symbols = volar_lsp::mass::mass_symbols(&t);
        assert_eq!(symbols.len(), params + file.items.len(), "{p:?}");
        // T2519: each item's detail starts with the label hover's mass.
        for item in &file.items {
            let s = symbols
                .iter()
                .find(|s| s.range.start.line as usize == item.line - 1)
                .unwrap();
            let mass: f64 = s
                .detail
                .as_deref()
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            let want = item.mass * file.mass_unit.value;
            assert!(
                (mass - want).abs() <= 5e-6 * want.abs(),
                "{p:?}: {mass} vs {want}"
            );
            assert!(
                s.detail
                    .as_deref()
                    .unwrap()
                    .ends_with(&format!(") {}", file.length_unit.unit)),
                "{p:?}: {:?}",
                s.detail
            );
        }
        let rows: Vec<u32> = symbols.iter().map(|s| s.range.start.line).collect();
        let mut sorted = rows.clone();
        sorted.sort();
        assert_eq!(rows, sorted, "{p:?}");
    }
}

/// T2441: every labelled row of every sample: the label's hover names
/// the label and the item's multiplied mass times the Munit value, to 6
/// digits.
#[test]
fn row_labels_give_the_item() {
    let mut checked = 0;
    for p in mass_files(&runs_dir()) {
        let t = read(&p);
        let file = volar_io::mass::parse_mass(&t);
        let lines: Vec<&str> = t.lines().collect();
        for item in &file.items {
            let line = lines[item.line - 1];
            let Some(bang) = line.find('!') else {
                continue;
            };
            let col = line[..bang].encode_utf16().count() as u32;
            let h =
                mass_hover(&t, lsp_types::Position::new(item.line as u32 - 1, col + 1)).unwrap();
            let lsp_types::HoverContents::Markup(m) = h.contents else {
                panic!("markup")
            };
            let label = item.label.as_deref().unwrap().trim();
            assert!(
                m.value.starts_with(&format!("**{label}**: mass ")),
                "{p:?}: {}",
                m.value
            );
            let mass: f64 = m.value[format!("**{label}**: mass ").len()..]
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            // T2517: in the named unit, as MASGET scales it by Munit.
            let want = item.mass * file.mass_unit.value;
            assert!(
                (mass - want).abs() <= 5e-6 * want.abs(),
                "{p:?}: {mass} vs {want}"
            );
            checked += 1;
        }
    }
    assert!(checked >= 20, "{checked}");
    // Before the `!`, the column hover as before; past the line, none.
    let t = " 2 1 0 0 ! tail\n";
    let col = mass_hover(t, lsp_types::Position::new(0, 1)).unwrap();
    let lsp_types::HoverContents::Markup(m) = col.contents else {
        panic!("markup")
    };
    assert!(m.value.starts_with("**mass**"), "{}", m.value);
    assert!(mass_hover(t, lsp_types::Position::new(0, 40)).is_none());
}

/// T2444: completion on a line of letters offers the parameter lines the
/// file does not set yet, in AVL's order, each `NAME = ` over the letters.
#[test]
fn missing_parameter_lines_complete() {
    use volar_lsp::mass::mass_completion;
    let labels = |t: &str, line: u32, ch: u32| -> Vec<String> {
        mass_completion(t, lsp_types::Position::new(line, ch))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    assert_eq!(labels("", 0, 0), ["Lunit", "Munit", "Tunit", "g", "rho"]);
    let t = "Lunit = 1 m\nrho = 1.2\nMu\n 1 0 0 0\n";
    assert_eq!(labels(t, 2, 2), ["Munit", "Tunit", "g"]);
    let items = mass_completion(t, lsp_types::Position::new(2, 2));
    let Some(lsp_types::CompletionTextEdit::Edit(e)) = &items[0].text_edit else {
        panic!("a text edit")
    };
    assert_eq!(e.new_text, "Munit = ");
    assert_eq!((e.range.start.character, e.range.end.character), (0, 2));
    let Some(lsp_types::Documentation::MarkupContent(doc)) = &items[0].documentation else {
        panic!("markdown")
    };
    assert!(
        doc.value.starts_with("**Munit** - the mass unit"),
        "{}",
        doc.value
    );
    // The line being typed does not count as set; others do.
    assert_eq!(
        labels("Lunit\n", 0, 5),
        ["Lunit", "Munit", "Tunit", "g", "rho"]
    );
    // Not after a digit, blank or `=`; not on a table row.
    assert!(labels(t, 3, 2).is_empty());
    assert!(labels(t, 0, 7).is_empty());
    assert!(labels(" Lu\n", 0, 3).is_empty());
    // A file setting all five: nothing.
    let all = "Lunit = 1 m\nMunit = 1 kg\nTunit = 1 s\ng = 9.81\nrho = 1.2\n\n";
    assert!(labels(all, 5, 0).is_empty());
    // b737.mass sets all five too.
    let b = read(&runs_dir().join("b737.mass"));
    assert!(labels(&format!("{b}\n"), b.lines().count() as u32, 0).is_empty());
}

/// T2449: the value of a parameter line in words, as AVL reads it.
#[test]
fn parameter_values_in_words() {
    let words = |t: &str, line: u32, ch: u32| -> Option<(String, u32, u32)> {
        let h = mass_hover(t, lsp_types::Position::new(line, ch))?;
        let lsp_types::HoverContents::Markup(m) = h.contents else {
            panic!("markup")
        };
        let r = h.range.unwrap();
        Some((m.value, r.start.character, r.end.character))
    };
    let t = "Lunit = 0.3048 m\nMunit = 0.4535 kg\nTunit = 1.0 s\ng = 32.18\nrho = 0.0023\n";
    assert_eq!(
        words(t, 0, 10).unwrap(),
        ("**1 Lunit = 0.3048 m**".into(), 8, 16)
    );
    assert_eq!(words(t, 1, 8).unwrap().0, "**1 Munit = 0.4535 kg**");
    assert_eq!(words(t, 2, 12).unwrap().0, "**1 Tunit = 1 s**");
    assert_eq!(
        words(t, 3, 5).unwrap(),
        ("**g = 32.18 m/s^2**".into(), 4, 9)
    );
    assert_eq!(words(t, 4, 7).unwrap().0, "**rho = 0.0023 kg/m^3**");
    // Two Lunit lines: AVL keeps the later one's value.
    let two = "Lunit = 0.3048 m\nLunit = 2 ft\n";
    assert_eq!(volar_io::mass::parse_mass(two).length_unit.value, 2.0);
    assert_eq!(
        words(two, 0, 9).unwrap().0,
        "**1 Lunit = 0.3048 m**\n\nAVL keeps another line's value: 1 Lunit = 2 ft."
    );
    assert_eq!(words(two, 1, 9).unwrap().0, "**1 Lunit = 2 ft**");
    // Between `=` and the value, and past the line: none.
    assert!(words(t, 0, 7).is_none());
    assert!(words(t, 0, 16).is_none());
    // Before the `=`, the parameter's own words as before.
    assert!(
        words(t, 0, 2)
            .unwrap()
            .0
            .starts_with("**Lunit** - the length unit")
    );
    // Every sample's unit lines agree with the parser's units.
    for p in mass_files(&runs_dir()) {
        let t = read(&p);
        let file = volar_io::mass::parse_mass(&t);
        for (k, line) in t.lines().enumerate() {
            if mass_role(line) != MassRole::Parameter("Lunit") {
                continue;
            }
            let eq = line.find('=').unwrap();
            let at = eq + 1 + line[eq + 1..].find(|c: char| !c.is_whitespace()).unwrap();
            let w = words(&t, k as u32, at as u32).unwrap().0;
            assert!(
                w.starts_with(&format!("**1 Lunit = {}", short(file.length_unit.value))),
                "{p:?}: {w}"
            );
        }
    }
}

fn short(v: f64) -> String {
    format!("{}", (v * 1e5).round() / 1e5)
}

/// T2455: a `*` or `+` line's hover names the rows it applies to.
#[test]
fn factor_lines_name_their_rows() {
    let tail = |t: &str, line: u32, ch: u32| -> String {
        let h = mass_hover(t, lsp_types::Position::new(line, ch)).unwrap();
        let lsp_types::HoverContents::Markup(m) = h.contents else {
            panic!("markup")
        };
        // T2520: without the first row's value (checked below).
        let last = m.value.split("\n\n").last().unwrap();
        last.split(" Line ").next().unwrap().to_string()
    };
    let t = "* 2 1 1 1\n 1 0 0 0\n# note\n 2 0 0 0\n+ 0 1\n* 1\n 3 0 0 0\n+ 0 2\n";
    assert_eq!(tail(t, 0, 2), "Applies to 2 rows, on lines 2 to 4.");
    assert_eq!(tail(t, 4, 4), "Applies to the row on line 7.");
    assert_eq!(tail(t, 5, 2), "Applies to the row on line 7.");
    assert_eq!(tail(t, 7, 4), "No row follows before the next + line.");
    assert_eq!(
        tail("* 1\n* 2\n 1 0 0 0\n", 0, 2),
        "No row follows before the next * line."
    );
    // T2520: the first row's value in that column as AVL keeps it: the
    // * and + lines applied, then Munit and Lunit, with the unit names.
    let full = |t: &str, line: u32, ch: u32| -> String {
        let h = mass_hover(t, lsp_types::Position::new(line, ch)).unwrap();
        let lsp_types::HoverContents::Markup(m) = h.contents else {
            panic!("markup")
        };
        m.value.split("\n\n").last().unwrap().to_string()
    };
    let u = "Lunit = 0.5 m\nMunit = 2 kg\n* 3 2 1 1 4\n+ 0 1 0 0\n 1 2 0 0 1 ! fin\n 5 0 0 0\n";
    assert_eq!(
        full(u, 2, 2),
        "Applies to 2 rows, on lines 5 to 6. Line 5 (fin) keeps mass 6 kg."
    );
    // x = (2 * 2 + 1) * 0.5.
    assert_eq!(
        full(u, 3, 4),
        "Applies to 2 rows, on lines 5 to 6. Line 5 (fin) keeps x 2.5 m."
    );
    // Ixx = 1 * 4 * 2 * 0.5^2.
    assert_eq!(
        full(u, 2, 10),
        "Applies to 2 rows, on lines 5 to 6. Line 5 (fin) keeps Ixx 2 kg-m^2."
    );
    // No label: just the line; no row: no value.
    assert_eq!(
        full("* 2\n 1 0 0 0\n", 0, 2),
        "Applies to the row on line 2. Line 2 keeps mass 2 Munit."
    );
    assert_eq!(full(t, 7, 4), "No row follows before the next + line.");
}

/// T2457: the row count at the end of each `*` and `+` line, in range.
#[test]
fn factor_lines_end_with_their_row_count() {
    use volar_lsp::mass::mass_factor_hints;
    let all = lsp_types::Range::new(
        lsp_types::Position::new(0, 0),
        lsp_types::Position::new(999, 0),
    );
    let hints = |t: &str, r: lsp_types::Range| -> Vec<(u32, u32, String)> {
        mass_factor_hints(t, r)
            .into_iter()
            .map(|h| {
                assert_eq!(h.padding_left, Some(true));
                let lsp_types::InlayHintLabel::String(s) = h.label else {
                    panic!("string label")
                };
                (h.position.line, h.position.character, s)
            })
            .collect()
    };
    let t = "* 2 1 1 1\n 1 0 0 0\n# note\n 2 0 0 0\n+ 0 1\n* 1\n 3 0 0 0\n+ 0 2\n";
    assert_eq!(
        hints(t, all),
        [
            (0, 9, "2 rows".to_string()),
            (4, 5, "1 row".to_string()),
            (5, 3, "1 row".to_string()),
            (7, 5, "no rows".to_string())
        ]
    );
    let some = lsp_types::Range::new(
        lsp_types::Position::new(4, 0),
        lsp_types::Position::new(5, 0),
    );
    assert_eq!(hints(t, some).len(), 2);
    // b737.mass: lines 31, 41, 43 (`*`) and 44 (`+`), 1-based.
    let b = read(&runs_dir().join("b737.mass"));
    let got: Vec<(u32, String)> = hints(&b, all)
        .into_iter()
        .map(|(l, _, s)| (l + 1, s))
        .collect();
    assert_eq!(
        got,
        [
            (31, "9 rows".to_string()),
            (41, "1 row".to_string()),
            (43, "1 row".to_string()),
            (44, "1 row".to_string())
        ]
    );
    // The count matches the hover's words on every sample.
    for p in mass_files(&runs_dir()) {
        let t = read(&p);
        for (l, c, s) in hints(&t, all) {
            let line = t.lines().nth(l as usize).unwrap();
            let at = line.find(|ch: char| ch.is_ascii_digit()).unwrap() as u32;
            let h = mass_hover(&t, lsp_types::Position::new(l, at)).unwrap();
            let lsp_types::HoverContents::Markup(m) = h.contents else {
                panic!("markup")
            };
            let n: usize = s.split(' ').next().unwrap().parse().unwrap_or(0);
            let words = m.value.split("\n\n").last().unwrap();
            let ok = match n {
                0 => words.starts_with("No row follows"),
                1 => words.starts_with("Applies to the row on line"),
                _ => words.starts_with(&format!("Applies to {n} rows")),
            };
            assert!(ok, "{p:?} {l}:{c}: {s} vs {words}");
        }
    }
}

/// T2459: folding of `*` blocks and comment runs.
#[test]
fn mass_folding_ranges() {
    use volar_lsp::mass::mass_folding;
    let folds = |t: &str| -> Vec<(u32, u32, bool)> {
        mass_folding(t)
            .into_iter()
            .map(|f| {
                (
                    f.start_line,
                    f.end_line,
                    f.kind == Some(lsp_types::FoldingRangeKind::Comment),
                )
            })
            .collect()
    };
    let t = "# a\n# b\n! c\nLunit = 1 m\n# one\n* 2\n 1 0 0 0\n\n 2 0 0 0\n* 1\n* 3\n 3 0 0 0\n";
    assert_eq!(folds(t), [(0, 2, true), (5, 8, false), (10, 11, false)]);
    assert!(folds("Lunit = 1 m\n 1 0 0 0\n").is_empty());
    // b737.mass: the `*` block of lines 31-40 (1-based) folds.
    let b = read(&runs_dir().join("b737.mass"));
    assert!(folds(&b).contains(&(30, 39, false)), "{:?}", folds(&b));
    // Every sample: ranges in order, inside the file, start < end, and no two cross.
    for p in mass_files(&runs_dir()) {
        let t = read(&p);
        let f = folds(&t);
        let n = t.lines().count() as u32;
        for (k, a) in f.iter().enumerate() {
            assert!(a.0 < a.1 && a.1 < n, "{p:?} {a:?}");
            for b in &f[k + 1..] {
                assert!(b.0 > a.1 || b.1 <= a.1, "{p:?} {a:?} crosses {b:?}");
            }
        }
    }
}

/// T2462: Go to Definition on a row: the `*` and `+` lines applied to it.
#[test]
fn rows_go_to_their_factor_lines() {
    use volar_lsp::mass::mass_definition;
    let uri: lsp_types::Uri = "file:///m.mass".parse().unwrap();
    let lines = |t: &str, line: u32| -> Option<Vec<(u32, u32, u32)>> {
        match mass_definition(t, &uri, lsp_types::Position::new(line, 1))? {
            lsp_types::GotoDefinitionResponse::Array(v) => Some(
                v.into_iter()
                    .map(|l| {
                        assert_eq!(l.uri, uri);
                        assert_eq!(l.range.start.character, 0);
                        (l.range.start.line, l.range.end.line, l.range.end.character)
                    })
                    .collect(),
            ),
            other => panic!("{other:?}"),
        }
    };
    let t = " 9 0 0 0\n* 2 1 1 1\n 1 0 0 0\n+ 0 1\n 2 0 0 0\n* 1\n 3 0 0 0\n";
    assert_eq!(lines(t, 0), None);
    assert_eq!(lines(t, 2), Some(vec![(1, 1, 9)]));
    assert_eq!(lines(t, 4), Some(vec![(1, 1, 9), (3, 3, 5)]));
    assert_eq!(lines(t, 6), Some(vec![(3, 3, 5), (5, 5, 3)]));
    // Not on the `*` or `+` lines themselves, nor past the file.
    assert_eq!(lines(t, 1), None);
    assert_eq!(lines(t, 3), None);
    assert_eq!(lines(t, 40), None);
    // b737.mass: the row on line 45 (1-based) gets lines 43 (`*`) and 44 (`+`).
    let b = read(&runs_dir().join("b737.mass"));
    let got: Vec<u32> = lines(&b, 44)
        .unwrap()
        .into_iter()
        .map(|(l, _, _)| l + 1)
        .collect();
    assert_eq!(got, [43, 44]);
    // Every sample row agrees with the hover's row lists.
    for p in mass_files(&runs_dir()) {
        let t = read(&p);
        for item in volar_io::mass::parse_mass(&t).items {
            let Some(found) = lines(&t, item.line as u32 - 1) else {
                continue;
            };
            for (l, _, _) in found {
                let line = t.lines().nth(l as usize).unwrap();
                let at = line.find(|c: char| c.is_ascii_digit()).unwrap() as u32;
                let h = mass_hover(&t, lsp_types::Position::new(l, at)).unwrap();
                let lsp_types::HoverContents::Markup(m) = h.contents else {
                    panic!("markup")
                };
                let words = m.value.split("\n\n").last().unwrap();
                // T2520: without the first row's value.
                let words = words.split(" Line ").next().unwrap().to_string();
                let n = item.line;
                let inside = if let Some(r) = words.split_once(" rows, on lines ") {
                    let (a, b) = r.1.trim_end_matches('.').split_once(" to ").unwrap();
                    (a.parse::<usize>().unwrap()..=b.parse::<usize>().unwrap()).contains(&n)
                } else {
                    words == format!("Applies to the row on line {n}.")
                };
                assert!(inside, "{p:?} row {n}: {words}");
            }
        }
    }
}

/// T2464: Find All References on a `*` or `+` line lists its rows.
#[test]
fn factor_lines_reference_their_rows() {
    use volar_lsp::mass::mass_references;
    let uri: lsp_types::Uri = "file:///m.mass".parse().unwrap();
    let refs = |t: &str, line: u32, decl: bool| -> Vec<u32> {
        mass_references(t, &uri, lsp_types::Position::new(line, 1), decl)
            .into_iter()
            .map(|l| {
                assert_eq!(l.uri, uri);
                assert_eq!(l.range.start.line, l.range.end.line);
                assert_eq!(l.range.start.character, 0);
                l.range.start.line
            })
            .collect()
    };
    let t = " 9 0 0 0\n* 2 1 1 1\n 1 0 0 0\n+ 0 1\n 2 0 0 0\n* 1\n 3 0 0 0\n+ 0 2\n";
    assert_eq!(refs(t, 1, false), [2, 4]);
    assert_eq!(refs(t, 1, true), [1, 2, 4]);
    assert_eq!(refs(t, 3, false), [4, 6]);
    assert_eq!(refs(t, 5, false), [6]);
    assert!(refs(t, 7, false).is_empty());
    assert_eq!(refs(t, 7, true), [7]);
    assert!(refs(t, 0, true).is_empty());
    assert!(refs(t, 50, true).is_empty());
    // b737.mass: the `*` line 31 (1-based) has the rows 32 to 40.
    let b = read(&runs_dir().join("b737.mass"));
    let got: Vec<u32> = refs(&b, 30, false).into_iter().map(|l| l + 1).collect();
    assert_eq!(got, (32..=40).collect::<Vec<u32>>());
    // References and Go to Definition agree on every sample.
    for p in mass_files(&runs_dir()) {
        let t = read(&p);
        for (k, line) in t.lines().enumerate() {
            if !matches!(mass_role(line), MassRole::Multipliers | MassRole::Adders) {
                continue;
            }
            for row in refs(&t, k as u32, false) {
                let Some(lsp_types::GotoDefinitionResponse::Array(back)) =
                    volar_lsp::mass::mass_definition(&t, &uri, lsp_types::Position::new(row, 1))
                else {
                    panic!("{p:?}: row {row} has no definition");
                };
                assert!(
                    back.iter().any(|l| l.range.start.line == k as u32),
                    "{p:?} {k} {row}"
                );
            }
        }
    }
}

/// T2485: document highlights in a `.mass` file.
#[test]
fn mass_highlights_marks_labels_and_factor_rows() {
    use lsp_types::DocumentHighlightKind as K;
    use volar_lsp::mass::mass_highlights;
    let hl = |t: &str, line: u32, ch: u32| -> Vec<(u32, u32, Option<K>)> {
        mass_highlights(t, lsp_types::Position::new(line, ch))
            .into_iter()
            .map(|h| (h.range.start.line, h.range.start.character, h.kind))
            .collect()
    };
    let t = "* 2 1 1 1\n 1 0 0 0 ! tank\n 2 0 0 0 ! wing\n+ 0 1\n 3 0 0 0 !  tank \n 4 0 0 0\n";
    assert_eq!(hl(t, 1, 11), [(1, 9, Some(K::TEXT)), (4, 9, Some(K::TEXT))]);
    assert_eq!(hl(t, 2, 12), [(2, 9, Some(K::TEXT))]);
    // Before the label, on a row without one, or on a parameter line: none.
    assert!(hl(t, 1, 2).is_empty());
    assert!(hl(t, 5, 2).is_empty());
    assert!(hl("Lunit = 1 m\n", 0, 2).is_empty());
    // A `*` line: itself, then its rows; a `+` line likewise.
    assert_eq!(
        hl(t, 0, 2),
        [
            (0, 0, Some(K::WRITE)),
            (1, 0, Some(K::READ)),
            (2, 0, Some(K::READ)),
            (4, 0, Some(K::READ)),
            (5, 0, Some(K::READ))
        ]
    );
    assert_eq!(
        hl(t, 3, 2),
        [
            (3, 0, Some(K::WRITE)),
            (4, 0, Some(K::READ)),
            (5, 0, Some(K::READ))
        ]
    );
    // b737.mass: the `*` line 31 (1-based) and its 9 rows; the factor
    // lines' reads equal their references.
    let b = read(&runs_dir().join("b737.mass"));
    let reads: Vec<u32> = hl(&b, 30, 2)
        .into_iter()
        .skip(1)
        .map(|(l, _, _)| l + 1)
        .collect();
    assert_eq!(reads, (32..=40).collect::<Vec<u32>>());
    let uri: lsp_types::Uri = "file:///m.mass".parse().unwrap();
    for p in mass_files(&runs_dir()) {
        let t = read(&p);
        for (k, line) in t.lines().enumerate() {
            if !matches!(mass_role(line), MassRole::Multipliers | MassRole::Adders) {
                continue;
            }
            let refs: Vec<u32> = volar_lsp::mass::mass_references(
                &t,
                &uri,
                lsp_types::Position::new(k as u32, 1),
                true,
            )
            .into_iter()
            .map(|l| l.range.start.line)
            .collect();
            let lines: Vec<u32> = hl(&t, k as u32, 1).into_iter().map(|(l, _, _)| l).collect();
            assert_eq!(lines, refs, "{p:?}:{k}");
        }
    }
}

/// T2487: Rename Symbol on a `.mass` row label.
#[test]
fn renaming_a_row_label() {
    use volar_lsp::mass::{mass_label_range, mass_label_rename};
    let uri: lsp_types::Uri = "file:///m.mass".parse().unwrap();
    let t = "Lunit = 1 m\n 1 0 0 0 ! tank\n 2 0 0 0 ! wing\n 3 0 0 0 !  tank \n 4 0 0 0\n";
    let pos = |l: u32, c: u32| lsp_types::Position::new(l, c);
    assert_eq!(
        mass_label_range(t, pos(1, 12)),
        Some(lsp_types::Range::new(pos(1, 11), pos(1, 15)))
    );
    assert_eq!(mass_label_range(t, pos(1, 3)), None);
    assert_eq!(mass_label_range(t, pos(4, 3)), None);
    assert_eq!(mass_label_range(t, pos(0, 3)), None);
    let edit = mass_label_rename(t, &uri, pos(3, 13), "fuel tank")
        .unwrap()
        .unwrap();
    let edits = edit.changes.unwrap().remove(&uri).unwrap();
    let got: Vec<(u32, u32, u32, &str)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start.line,
                e.range.start.character,
                e.range.end.character,
                e.new_text.as_str(),
            )
        })
        .collect();
    assert_eq!(got, [(1, 11, 15, "fuel tank"), (3, 12, 16, "fuel tank")]);
    // The renamed file reads the same items, with the new labels.
    let mut lines: Vec<String> = t.lines().map(str::to_string).collect();
    for e in edits.iter().rev() {
        let l = &mut lines[e.range.start.line as usize];
        l.replace_range(
            e.range.start.character as usize..e.range.end.character as usize,
            &e.new_text,
        );
    }
    let renamed = lines.join("\n") + "\n";
    let (a, b) = (
        volar_io::mass::parse_mass(t),
        volar_io::mass::parse_mass(&renamed),
    );
    assert_eq!(a.items.len(), b.items.len());
    for (x, y) in a.items.iter().zip(&b.items) {
        assert_eq!((x.mass, x.xyz, x.inertia), (y.mass, y.xyz, y.inertia));
    }
    let labels: Vec<Option<String>> = b
        .items
        .iter()
        .map(|i| i.label.as_deref().map(|s| s.trim().to_string()))
        .collect();
    assert_eq!(
        labels,
        [
            Some("fuel tank".into()),
            Some("wing".into()),
            Some("fuel tank".into()),
            None
        ]
    );
    assert_eq!(
        mass_label_rename(t, &uri, pos(1, 12), "  ").unwrap_err(),
        "a label needs some text after the `!`"
    );
    assert!(
        mass_label_rename(t, &uri, pos(1, 2), "x")
            .unwrap()
            .is_none()
    );
}

/// T2513: SI values after unit lines that name a non-SI unit.
#[test]
fn si_hints_after_non_si_unit_lines() {
    use volar_lsp::mass::mass_unit_si_hints;
    let all = lsp_types::Range::new(
        lsp_types::Position::new(0, 0),
        lsp_types::Position::new(u32::MAX, 0),
    );
    let labels = |t: &str| -> Vec<(u32, u32, String)> {
        mass_unit_si_hints(t, all)
            .into_iter()
            .map(|h| {
                let lsp_types::InlayHintLabel::String(s) = h.label else {
                    panic!("label parts")
                };
                (h.position.line, h.position.character, s)
            })
            .collect()
    };
    let runs =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
    let mut seen = 0;
    for entry in std::fs::read_dir(&runs).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("mass") {
            continue;
        }
        let t = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        let got = labels(&t);
        if path.file_name().unwrap() == "plane.mass" {
            assert_eq!(
                got,
                vec![
                    (14, 14, "= 0.3048 m".to_string()),
                    (15, 16, "= 14.5939 kg".to_string())
                ]
            );
        } else {
            // m, kg and s lines get none.
            assert!(got.is_empty(), "{}: {got:?}", path.display());
        }
        seen += 1;
    }
    assert!(seen >= 5);
    // AVL takes the whole rest of a unit line as the name, so "g ! grams"
    // is no known unit.
    let t = "Lunit = 2 in\nMunit = 3 g ! grams\nTunit = 2 min\nLunit = 1 slug\nMunit = 1 lbm\n  1 2 3 4 ft\n";
    assert_eq!(
        labels(t),
        vec![
            (0, 12, "= 0.0508 m".to_string()),
            (2, 13, "= 120 s".to_string()),
            (4, 13, "= 0.453592 kg".to_string()),
        ]
    );
    let h = &mass_unit_si_hints(t, all)[0];
    let Some(lsp_types::InlayHintTooltip::String(tip)) = &h.tooltip else {
        panic!("no tooltip")
    };
    assert_eq!(
        tip,
        "1 in = 0.0254 m. AVL 3.52 uses the unit name only as a label."
    );
    // Only the hints inside the range.
    let one = lsp_types::Range::new(
        lsp_types::Position::new(2, 0),
        lsp_types::Position::new(3, 0),
    );
    assert_eq!(mass_unit_si_hints(t, one).len(), 1);
    assert_eq!(
        labels("Munit = 3 g\n"),
        vec![(0, 11, "= 0.003 kg".to_string())]
    );
}

/// T2516: a row number's hover in a file with non-SI unit names adds the
/// value in SI units, after the `*` and `+` lines.
#[test]
fn row_numbers_in_si_units() {
    let tail = |t: &str, line: u32, ch: u32| -> String {
        let h = mass_hover(t, Position::new(line, ch)).unwrap();
        let s = text_of(&h);
        s.split_once("\n\nIn SI units, after the `*` and `+` lines: ")
            .map_or(String::new(), |(_, v)| v.to_string())
    };
    // plane.mass: ft and slug; the first row on line 24.
    let t = read(&runs_dir().join("plane.mass"));
    assert_eq!(tail(&t, 23, 2), "2.5875 kg");
    assert_eq!(tail(&t, 23, 9), "0.00750722 m");
    assert_eq!(tail(&t, 23, 30), "1.83035 kg-m^2");
    // The same numbers from the factors (slug = 14.5939 kg, ft = 0.3048 m).
    let slug: f64 = 0.45359237 * 9.80665 / 0.3048;
    assert!((0.1773 * slug - 2.5875).abs() < 5e-5);
    assert!((1.350 * slug * 0.3048 * 0.3048 - 1.83035).abs() < 5e-6);
    // Files with m and kg names: nothing added.
    for p in mass_files(&runs_dir()) {
        if p.file_name().unwrap() == "plane.mass" {
            continue;
        }
        let t = read(&p);
        let file = volar_io::mass::parse_mass(&t);
        for item in &file.items {
            if let Some(h) = mass_hover(&t, Position::new(item.line as u32 - 1, 1)) {
                assert!(!text_of(&h).contains("In SI units"), "{p:?}");
            }
        }
    }
    // Mixed: lb with m; a * line doubles the mass first.
    let t = "Lunit = 1 m\nMunit = 1 lb\n* 2 1 1 1 1 1 1\n 2 1 0 0 1 1 1\n";
    assert_eq!(tail(t, 3, 1), "1.81437 kg");
    assert_eq!(tail(t, 3, 3), "");
    assert_eq!(tail(t, 3, 9), "0.453592 kg-m^2");
    // An unknown name: nothing.
    assert_eq!(tail("Lunit = 1 furlong\n 2 1 0 0\n", 1, 3), "");
    // A * line's number: no SI words.
    assert_eq!(tail(t, 2, 2), "");
}

/// T2523: the total hint's tooltip adds SI values in a non-SI file.
#[test]
fn total_tooltip_in_si_units() {
    use volar_lsp::mass::mass_total_hint;
    let tip = |t: &str| match mass_total_hint(t, everything()).unwrap().tooltip {
        Some(lsp_types::InlayHintTooltip::String(s)) => s,
        _ => panic!("a plain tooltip"),
    };
    let slug: f64 = 0.45359237 * 9.80665 / 0.3048;
    // 2 slug at x 1 ft and 2 slug at x 3 ft: 4 slug, CG x 2 ft;
    // Iyy about the CG = 2 * 1 + 2 * 1 = 4 slug-ft^2.
    let t = "Lunit = 1 ft\nMunit = 1 slug\n 2 1 0 0\n 2 3 0 0\n";
    let s = tip(t);
    let want = format!(
        " In SI units: {} kg, CG x 0.6096 y 0 z 0 m; Ixx 0, Iyy {}, Izz {} kg-m^2.",
        "58.3756", "5.42327", "5.42327"
    );
    assert!(s.ends_with(&want), "{s}");
    assert!((4.0 * slug - 58.3756).abs() < 5e-5);
    assert!((4.0 * slug * 0.3048 * 0.3048 - 5.42327).abs() < 5e-6);
    // m and kg: nothing added; an unknown name: nothing added.
    assert!(!tip("Lunit = 1 m\nMunit = 1 kg\n 2 1 0 0\n").contains("In SI units"));
    assert!(!tip("Lunit = 1 furlong\nMunit = 1 slug\n 2 1 0 0\n").contains("In SI units"));
    // plane.mass names ft and slug.
    let plane = read(&runs_dir().join("plane.mass"));
    assert!(tip(&plane).contains(". In SI units: "), "{}", tip(&plane));
}

/// T2531: SI values after g and rho in a file with non-SI unit names.
#[test]
fn g_and_rho_in_si_units() {
    use volar_lsp::mass::mass_g_rho_si_hints;
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(u32::MAX, 0));
    let labels = |t: &str| -> Vec<(u32, String)> {
        mass_g_rho_si_hints(t, all)
            .into_iter()
            .map(|h| {
                let lsp_types::InlayHintLabel::String(s) = h.label else {
                    panic!("label parts")
                };
                (h.position.line, s)
            })
            .collect()
    };
    let (ft, slug): (f64, f64) = (0.3048, 0.45359237 * 9.80665 / 0.3048);
    // plane.mass: g = 32.18 ft/s^2, rho = 0.002378 slug/ft^3.
    let plane = read(&runs_dir().join("plane.mass"));
    assert_eq!(
        labels(&plane),
        [
            (18, "= 9.80846 m/s^2".to_string()),
            (19, "= 1.22557 kg/m^3".to_string())
        ]
    );
    assert!((32.18 * ft - 9.80846).abs() < 5e-6);
    assert!((0.002378 * slug / ft.powi(3) - 1.22557).abs() < 5e-6);
    // Every other sample names m, kg and s: none.
    for p in mass_files(&runs_dir()) {
        if p.file_name().unwrap() != "plane.mass" {
            assert!(labels(&read(&p)).is_empty(), "{p:?}");
        }
    }
    // Mixed names: g needs only length and time; without a Tunit line the
    // time unit is named "Tunit", which is no known unit.
    assert_eq!(
        labels("Lunit = 1 in\nMunit = 1 kg\nTunit = 1 s\ng = 386.1\nrho = 1\n"),
        [
            (3, "= 9.80694 m/s^2".to_string()),
            (4, "= 61023.7 kg/m^3".to_string())
        ]
    );
    assert_eq!(
        labels("Lunit = 1 in\nMunit = 1 kg\ng = 386.1\nrho = 1\n"),
        [(3, "= 61023.7 kg/m^3".to_string())]
    );
    assert_eq!(
        labels("Lunit = 1 m\nMunit = 1 lb\ng = 9.81\nrho = 2\n"),
        [(3, "= 0.907185 kg/m^3".to_string())]
    );
    // An unknown name: none.
    assert!(labels("Lunit = 1 furlong\ng = 1\n").is_empty());
}

/// T2534: completion after a unit line's number offers the unit names.
#[test]
fn unit_names_complete_after_the_number() {
    use volar_lsp::mass::mass_completion;
    let items = |line: &str| -> Vec<(String, String, u32)> {
        let pos = Position::new(0, line.encode_utf16().count() as u32);
        mass_completion(line, pos)
            .into_iter()
            .map(|i| {
                let Some(lsp_types::CompletionTextEdit::Edit(e)) = i.text_edit else {
                    panic!("no edit")
                };
                assert_eq!(e.new_text, i.label);
                assert_eq!(e.range.end, pos);
                (i.label, i.detail.unwrap(), e.range.start.character)
            })
            .collect()
    };
    let s = |v: &[(&str, &str, u32)]| -> Vec<(String, String, u32)> {
        v.iter().map(|&(a, b, c)| (a.into(), b.into(), c)).collect()
    };
    assert_eq!(
        items("Lunit = 0.0254 "),
        s(&[
            ("m", "SI (m)", 15),
            ("ft", "1 ft = 0.3048 m", 15),
            ("in", "1 in = 0.0254 m", 15),
            ("cm", "1 cm = 0.01 m", 15),
            ("mm", "1 mm = 0.001 m", 15),
            ("km", "1 km = 1000 m", 15),
        ])
    );
    // Over the letters typed so far.
    let partial = items("Munit = 1  sl");
    assert_eq!(partial.len(), 4);
    assert!(partial.iter().all(|(_, _, start)| *start == 11));
    assert_eq!(
        partial[1],
        ("slug".into(), "1 slug = 14.5939 kg".into(), 11)
    );
    assert_eq!(
        items("Tunit = 1 "),
        s(&[("s", "SI (s)", 10), ("min", "1 min = 60 s", 10)])
    );
    // Not before the number ends, not after a non-number, not on g or
    // a row; then the parameter-name completion applies as before.
    assert!(items("Lunit = 1").is_empty());
    assert!(items("Lunit = x ").is_empty());
    assert!(items("g = 9.81 ").is_empty());
    assert!(items(" 1 2 3 ").is_empty());
    assert!(items("Lunit = 1 ft/").is_empty());
    assert_eq!(mass_completion("Lu", Position::new(0, 2)).len(), 5);
}

/// T3196: AVL keeps 32 bytes of a unit's name, so 20 accented letters stay
/// whole in a Latin-1 file, saved or with unsaved edits, and are cut to 16 in
/// a UTF-8 one. The hints and hovers print what `volar mass` reads.
#[test]
fn a_latin1_files_names_are_cut_by_its_bytes() {
    use lsp_server::{Notification, Request};
    use lsp_types::notification::{DidOpenTextDocument, Notification as _};
    use lsp_types::request::{HoverRequest, InlayHintRequest, Request as _};
    let name = "\u{e9}".repeat(20);
    let text = format!("Lunit = 1 m\nMunit = 1 {name}\nTunit = 1 s\n#\n2. 1. 0. 0. 0. 0. 0.\n");
    let dir = std::env::temp_dir().join(format!("volar-lsp-mass-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (latin1, letters) in [(true, 20), (false, 16)] {
        for edited in [false, true] {
            let path = dir.join(format!("m{latin1}{edited}.mass"));
            let bytes = |t: &str| {
                if latin1 {
                    volar_io::text::latin1_bytes(t).unwrap()
                } else {
                    t.as_bytes().to_vec()
                }
            };
            std::fs::write(&path, bytes(&text)).unwrap();
            let open = if edited {
                text.replace("2. 1.", "3. 1.")
            } else {
                text.clone()
            };
            let read = volar_io::mass::parse_mass_bytes(&bytes(&open));
            let unit = &read.mass_unit.unit;
            assert_eq!(*unit, "\u{e9}".repeat(letters));

            let uri = volar_lsp::diagnostics::path_to_uri(&path).unwrap();
            let mut server = volar_lsp::Server::new();
            server.handle_notification(Notification::new(
                DidOpenTextDocument::METHOD.to_string(),
                serde_json::json!({"textDocument": {
                    "uri": uri, "languageId": "avl-mass", "version": 1, "text": open,
                }}),
            ));
            let mut ask = |method: &str, more: serde_json::Value| {
                let mut p = more;
                p["textDocument"] = serde_json::json!({ "uri": uri });
                let r = Request::new(1.into(), method.to_string(), p);
                serde_json::to_string(&server.handle_request(r)).unwrap()
            };
            let all = serde_json::json!({"start": {"line": 0, "character": 0},
                "end": {"line": 9, "character": 0}});
            let hints = ask(
                InlayHintRequest::METHOD,
                serde_json::json!({ "range": all }),
            );
            let mass = if edited { 3 } else { 2 };
            let total = format!("total {mass} {unit}, CG x 1 y 0 z 0 m");
            assert!(hints.contains(&total), "{latin1} {edited}: {hints}");
            let at = serde_json::json!({"line": 1, "character": 1});
            let hover = ask(HoverRequest::METHOD, serde_json::json!({ "position": at }));
            for q in [
                read.derived_units().density.unit,
                read.derived_units().inertia.unit,
            ] {
                assert!(hover.contains(&format!("`{q}`")), "{q}: {hover}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
