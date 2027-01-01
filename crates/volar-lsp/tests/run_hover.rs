//! T2413: hover on a `.run` file's run case header lines.

use lsp_types::{HoverContents, Position};

fn runs() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs")
}

fn hover(text: &str, path: Option<&std::path::Path>, line: u32, ch: u32) -> Option<String> {
    volar_lsp::run::run_case_hover_at(text, path, Position::new(line, ch)).map(|h| {
        match h.contents {
            HoverContents::Markup(m) => m.value,
            other => panic!("{other:?}"),
        }
    })
}

fn read(p: &std::path::Path) -> String {
    String::from_utf8_lossy(&std::fs::read(p).unwrap()).into_owned()
}

#[test]
fn exact_words_on_b737_and_bd() {
    let b737 = runs().join("b737.run");
    let t = read(&b737);
    assert_eq!(
        hover(&t, Some(&b737), 2, 3).unwrap(),
        "Run case 1: -unnamed-\n\nTrims:\n- alpha -> CL = 0.544438\n- elevator -> Cm pitchmom = 0"
    );
    let bd = runs().join("bd.run");
    let t = read(&bd);
    assert_eq!(
        hover(&t, Some(&bd), 44, 20).unwrap(),
        "Run case 2: 10 deg. bank\n\nTrims:\n- alpha -> CL = 0.7\n- beta -> Cl roll mom = 0\n- elevator -> Cm pitchmom = 0\n- rudder -> Cn yaw  mom = 0"
    );
    // The range is the header line from its first character.
    let h = volar_lsp::run::run_case_hover_at(&t, Some(&bd), Position::new(44, 1)).unwrap();
    let r = h.range.unwrap();
    assert_eq!((r.start.line, r.start.character), (44, 1));
    assert_eq!(r.end.character as usize, t.lines().nth(44).unwrap().len());
    // Off header lines, without a path, or with no model beside it: none.
    assert_eq!(hover(&t, Some(&bd), 46, 3), None);
    assert_eq!(hover(&t, None, 44, 3), None);
    let lone = std::env::temp_dir().join(format!("volar-run-hover-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&lone).unwrap();
    assert_eq!(hover(&t, Some(&lone.join("bd.run")), 44, 3), None);
    std::fs::remove_dir_all(&lone).unwrap();
}

/// The editor's text, not the file on disk: an unsaved target, an
/// untrimmed case, and a renumbered header.
#[test]
fn hover_follows_the_editor_text() {
    let b737 = runs().join("b737.run");
    let t = read(&b737);
    let edited = t
        .replace("CL          =  0.544438", "CL          =  0.61")
        .replace("Cm pitchmom  =", "elevator    =");
    let h = hover(&edited, Some(&b737), 2, 3).unwrap();
    assert!(h.contains("- alpha -> CL = 0.61"), "{h}");
    let untrimmed = t
        .replace("alpha        ->  CL ", "alpha        ->  alpha")
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("elevator ") && l.contains("->") {
                " elevator     ->  elevator    =   0.00000    "
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        hover(&untrimmed, Some(&b737), 2, 3).unwrap(),
        "Run case 1: -unnamed-\n\nNo trims: every variable is set directly."
    );
    // AVL takes the header's number as the case's index.
    let renumbered = t.replace("Run case  1:", "Run case  9:");
    assert!(
        hover(&renumbered, Some(&b737), 2, 3)
            .unwrap()
            .starts_with("Run case 9: -unnamed-\n\nTrims:")
    );
}

/// Every header of every sample `.run` file with its model: the number is
/// the header's, and each trim line is one of the case's own lines
/// (blanks collapsed), with the same target value.
#[test]
fn every_sample_header_matches_its_lines() {
    let mut checked = 0;
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run")
            || !p.with_extension("avl").is_file()
        {
            continue;
        }
        let t = read(&p);
        let lines: Vec<&str> = t.lines().collect();
        let heads: Vec<usize> = (0..lines.len())
            .filter(|&k| lines[k].trim_start().starts_with("Run case"))
            .collect();
        for (n, &k) in heads.iter().enumerate() {
            let Some(h) = hover(&t, Some(&p), k as u32, 2) else {
                continue;
            };
            let number: usize = lines[k].trim_start()["Run case".len()..]
                .split(':')
                .next()
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            assert!(
                h.starts_with(&format!("Run case {number}:")),
                "{p:?}:{k} {h}"
            );
            let end = heads.get(n + 1).copied().unwrap_or(lines.len());
            let block: Vec<String> = lines[k..end]
                .iter()
                .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
                .collect();
            for trim in h.lines().filter_map(|l| l.strip_prefix("- ")) {
                let (lhs, value) = trim.rsplit_once(" = ").unwrap();
                let lhs = lhs.split_whitespace().collect::<Vec<_>>().join(" ");
                let row = block
                    .iter()
                    .find(|l| l.starts_with(&format!("{lhs} = ")))
                    .unwrap_or_else(|| panic!("{p:?}:{k}: no line {lhs}"));
                let file: f64 = row.rsplit(' ').next().unwrap().parse().unwrap();
                assert_eq!(file, value.parse::<f64>().unwrap(), "{p:?}:{k} {trim}");
                checked += 1;
            }
        }
    }
    assert!(checked >= 40, "{checked} trims checked");
}

/// T2415: each header line ends with its trim count, tooltip the hover's
/// words; on every sample with a model, one hint per case AVL reads.
#[test]
fn header_lines_count_their_trims() {
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(100000, 0));
    let shown = |h: &lsp_types::InlayHint| {
        let label = match &h.label {
            lsp_types::InlayHintLabel::String(s) => s.clone(),
            _ => panic!("a plain label"),
        };
        let tip = match &h.tooltip {
            Some(lsp_types::InlayHintTooltip::String(s)) => s.clone(),
            _ => panic!("a plain tooltip"),
        };
        (h.position.line, h.position.character, label, tip)
    };
    let bd = runs().join("bd.run");
    let t = read(&bd);
    let hints: Vec<_> = volar_lsp::run::run_case_hints(&t, Some(&bd), all)
        .iter()
        .map(shown)
        .collect();
    let heads: Vec<u32> = t
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with("Run case"))
        .map(|(k, _)| k as u32)
        .collect();
    assert_eq!(heads.len(), 7);
    assert_eq!(hints.len(), 7);
    for (h, &k) in hints.iter().zip(&heads) {
        assert_eq!(h.0, k);
        assert_eq!(h.1 as usize, t.lines().nth(k as usize).unwrap().len());
        assert_eq!(h.2, "4 trims");
        assert_eq!(Some(h.3.clone()), hover(&t, Some(&bd), k, 3));
    }
    // Only inside the range; none without a path.
    let early = lsp_types::Range::new(Position::new(0, 0), Position::new(45, 0));
    assert_eq!(
        volar_lsp::run::run_case_hints(&t, Some(&bd), early).len(),
        2
    );
    assert!(volar_lsp::run::run_case_hints(&t, None, all).is_empty());
    // Counts follow the editor text: 1 trim, then none.
    let b737 = runs().join("b737.run");
    let t = read(&b737);
    let one = t.replace("Cm pitchmom  =", "elevator    =");
    let one = one
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("elevator ") && l.contains("->") {
                " elevator     ->  elevator    =   0.00000    "
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let got = volar_lsp::run::run_case_hints(&one, Some(&b737), all);
    assert_eq!(shown(&got[0]).2, "1 trim");
    let none = one.replace("alpha        ->  CL ", "alpha        ->  alpha");
    let got = volar_lsp::run::run_case_hints(&none, Some(&b737), all);
    assert_eq!(shown(&got[0]).2, "no trims");
    // Every sample: as many hints as hovers on its header lines.
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run")
            || !p.with_extension("avl").is_file()
        {
            continue;
        }
        let t = read(&p);
        let hovers = t
            .lines()
            .enumerate()
            .filter(|(k, _)| hover(&t, Some(&p), *k as u32, 2).is_some())
            .count();
        assert_eq!(
            volar_lsp::run::run_case_hints(&t, Some(&p), all).len(),
            hovers,
            "{p:?}"
        );
    }
}

/// T2417: a constraint line's words, before its `=`.
#[test]
fn constraint_lines_in_words() {
    let line_hover = |t: &str, line: u32, ch: u32| {
        volar_lsp::run::run_line_hover(t, Position::new(line, ch)).map(|h| {
            let r = h.range.unwrap();
            let HoverContents::Markup(m) = h.contents else {
                panic!("plain text")
            };
            (r.start.character, r.end.character, m.value)
        })
    };
    let t = read(&runs().join("bd.run"));
    let lines: Vec<&str> = t.lines().collect();
    let at = |needle: &str| lines.iter().position(|l| l.starts_with(needle)).unwrap() as u32;
    let alpha = at(" alpha ");
    let got = line_hover(&t, alpha, 3).unwrap();
    assert_eq!(
        got.2,
        "alpha: the angle of attack, in degrees. Driven until the lift coefficient CL is 0.700000 (a trim)."
    );
    let line = lines[alpha as usize];
    assert_eq!(got.0, 1);
    assert_eq!(
        &line[..got.1 as usize].trim_end()[line.find('=').unwrap() + 1..].trim(),
        &"0.700000"
    );
    // On the constraint's name too; not after the `=`.
    assert!(line_hover(&t, alpha, 20).is_some());
    let eq = line.find('=').unwrap() as u32;
    assert!(line_hover(&t, alpha, eq).is_some());
    assert!(line_hover(&t, alpha, eq + 3).is_none());
    assert_eq!(
        line_hover(&t, at(" beta "), 2).unwrap().2,
        "beta: the sideslip angle, in degrees. Driven until the rolling moment coefficient Cl is 0.00000 (a trim)."
    );
    assert_eq!(
        line_hover(&t, at(" pb/2V "), 2).unwrap().2,
        "pb/2V: the nondimensional roll rate p b/2V. Set directly to 0.00000."
    );
    assert_eq!(
        line_hover(&t, at(" elevator "), 2).unwrap().2,
        "elevator: a control deflection of the model, in degrees. Driven until the pitching moment coefficient Cm is 0.00000 (a trim)."
    );
    assert_eq!(
        line_hover(&t, at(" rudder "), 2).unwrap().2,
        "rudder: a control deflection of the model, in degrees. Driven until the yawing moment coefficient Cn is 0.00000 (a trim)."
    );
    // Header, parameter and blank lines are not constraint lines.
    assert!(line_hover(&t, 2, 3).is_none());
    assert!(line_hover(&t, at(" alpha     "), 200).is_none());
    let param = lines
        .iter()
        .position(|l| l.trim_start().starts_with("CDo"))
        .unwrap() as u32;
    assert!(line_hover(&t, param, 3).is_none());
    assert!(line_hover("", 0, 0).is_none());
    // Every constraint line of every sample has words, each naming the
    // line's own variable and value.
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&p);
        for (k, l) in t.lines().enumerate() {
            let Some((v, rest)) = l.split_once("->") else {
                continue;
            };
            let value = rest
                .split_once('=')
                .unwrap()
                .1
                .split_whitespace()
                .next()
                .unwrap();
            let h = line_hover(&t, k as u32, 2).unwrap().2;
            assert!(h.starts_with(&format!("{}: ", v.trim())), "{p:?}:{k} {h}");
            assert!(h.contains(&format!(" {value}")), "{p:?}:{k} {h}");
        }
    }
}

/// T2419: a parameter line's name: its words and the unit AVL 3.52 writes
/// with the `.mass` file beside it, and when the line says otherwise.
#[test]
fn parameter_lines_in_words() {
    let bd = runs().join("bd.run");
    let t = read(&bd);
    let lines: Vec<&str> = t.lines().collect();
    let at = |needle: &str| lines.iter().position(|l| l.starts_with(needle)).unwrap() as u32;
    let words = |t: &str, path: Option<&std::path::Path>, line: u32, ch: u32| {
        volar_lsp::run::run_parameter_hover(t, path, Position::new(line, ch)).map(|h| {
            let r = h.range.unwrap();
            let HoverContents::Markup(m) = h.contents else {
                panic!("plain text")
            };
            (r.start.character, r.end.character, m.value)
        })
    };
    let v = at(" velocity ");
    assert_eq!(
        words(&t, Some(&bd), v, 3).unwrap(),
        (1, 9, "velocity: the flight speed, in m/s.".to_string())
    );
    assert_eq!(
        words(&t, Some(&bd), at(" CDo "), 2).unwrap().2,
        // T2502: bd.run's CDo is bd.avl's CDp.
        "CDo: the baseline drag coefficient added to CD. This is the value AVL 3.52 starts a new run case with (the .avl file's CDp)."
    );
    assert_eq!(
        words(&t, Some(&bd), at(" Izx "), 2).unwrap().2,
        "Izx: the product of inertia Izx about the CG, in kg-m^2."
    );
    // AVL 3.52 gives the CG the unit Lunit; this older file wrote none.
    assert_eq!(
        words(&t, Some(&bd), at(" X_cg "), 2).unwrap().2,
        // T2502: and bd.run's X_cg is bd.avl's Xref.
        "X_cg: the CG's x location, in Lunit. The line says no unit; AVL 3.52 writes `Lunit` with the .mass file beside it. This is the value AVL 3.52 starts a new run case with (the .avl file's Xref)."
    );
    // Without a .mass file (no path): AVL's default names.
    assert_eq!(
        words(&t, None, v, 3).unwrap().2,
        "velocity: the flight speed, in Lunit/Tunit. The line says `m/s`; AVL 3.52 writes `Lunit/Tunit` with the .mass file beside it."
    );
    // Only on the name; not after the `=`, nor on constraint or header lines.
    let eq = lines[v as usize].find('=').unwrap() as u32;
    assert!(words(&t, Some(&bd), v, eq).is_some());
    assert!(words(&t, Some(&bd), v, eq + 2).is_none());
    assert!(words(&t, Some(&bd), at(" alpha        ->"), 2).is_none());
    assert!(words(&t, Some(&bd), 2, 3).is_none());
    assert!(words(" nonsense = 3\n", None, 0, 2).is_none());
    // Every parameter line of every sample: 30 per case, each named.
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&p);
        let cases = t.lines().filter(|l| l.contains("Run case")).count();
        let mut n = 0;
        for (k, l) in t.lines().enumerate() {
            if let Some((_, _, h)) = words(&t, Some(&p), k as u32, 2) {
                let name = l.split_once('=').unwrap().0.trim();
                assert!(h.starts_with(&format!("{name}: the ")), "{p:?}:{k} {h}");
                n += 1;
            }
        }
        assert_eq!(n, 30 * cases, "{p:?}");
    }
}

/// T2422: completion between a constraint line's `->` and `=`: AVL's ten
/// constraint names, then the model's controls; nowhere else.
#[test]
fn constraint_name_completion() {
    let bd = runs().join("bd.run");
    let t = read(&bd);
    let lines: Vec<&str> = t.lines().collect();
    let alpha = lines.iter().position(|l| l.starts_with(" alpha ")).unwrap();
    let line = lines[alpha];
    let after = line.find("->").unwrap() as u32 + 2;
    let eq = line.find('=').unwrap() as u32;
    let items = volar_lsp::run::run_constraint_completion(
        &t,
        Some(&bd),
        Position::new(alpha as u32, after + 2),
    );
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "alpha",
            "beta",
            "pb/2V",
            "qc/2V",
            "rb/2V",
            "CL",
            "CY",
            "Cl roll mom",
            "Cm pitchmom",
            "Cn yaw  mom",
            "elevator",
            "rudder"
        ]
    );
    // Each replaces from after the arrow to the cursor, in AVL's spacing.
    let cl = &items[5];
    assert_eq!(cl.detail.as_deref(), Some("the lift coefficient CL"));
    let Some(lsp_types::CompletionTextEdit::Edit(e)) = &cl.text_edit else {
        panic!("a text edit")
    };
    assert_eq!(e.new_text, "  CL");
    assert_eq!(
        (e.range.start.character, e.range.end.character),
        (after, after + 2)
    );
    assert_eq!(cl.filter_text.as_deref(), Some("  CL"));
    assert_eq!(
        items[11].detail.as_deref(),
        Some("a control deflection of the model, in degrees")
    );
    // Sorted in AVL's order.
    let sorted: Vec<_> = items.iter().map(|i| i.sort_text.clone().unwrap()).collect();
    let mut want = sorted.clone();
    want.sort();
    assert_eq!(sorted, want);
    // Up to the `=`, not past it; not on the variable; not off such lines.
    let at = |line: usize, ch: u32| {
        volar_lsp::run::run_constraint_completion(&t, Some(&bd), Position::new(line as u32, ch))
            .len()
    };
    assert_eq!(at(alpha, eq), 12);
    assert_eq!(at(alpha, after), 12);
    assert_eq!(at(alpha, eq + 1), 0);
    assert_eq!(at(alpha, 2), 0);
    assert_eq!(at(2, 5), 0);
    // Without a path (no model): only AVL's ten.
    assert_eq!(
        volar_lsp::run::run_constraint_completion(&t, None, Position::new(alpha as u32, after))
            .len(),
        10
    );
}

/// T2424: AVL's reading warnings and errors as marks, in `volar check`'s
/// words, from the editor text with the model's controls.
#[test]
fn run_file_marks() {
    let marks = |t: &str, path: Option<&std::path::Path>| -> Vec<(u32, u32, String, String)> {
        volar_lsp::run::run_diagnostics(t, path)
            .into_iter()
            .map(|d| {
                (
                    d.range.start.line,
                    d.range.end.character,
                    format!("{:?}", d.severity.unwrap()),
                    d.message,
                )
            })
            .collect()
    };
    // Every sample with its model reads cleanly but for what RUNGET says.
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run")
            || !p.with_extension("avl").is_file()
        {
            continue;
        }
        let t = read(&p);
        // T2544's information marks on differing units are checked in
        // differing_units_are_listed.
        for m in marks(&t, Some(&p))
            .into_iter()
            .filter(|m| m.2 != "Information")
        {
            assert_eq!(m.2, "Warning", "{p:?}: {m:?}");
        }
    }
    let bd = runs().join("bd.run");
    let t = read(&bd);
    assert!(marks(&t, Some(&bd)).is_empty());
    let lines: Vec<&str> = t.lines().collect();
    let elev = lines
        .iter()
        .position(|l| l.starts_with(" elevator "))
        .unwrap() as u32;
    // A misspelt constraint: AVL's message, on its line, to the line's end.
    let bad = t.replacen("Cm pitchmom", "Zz bogusnam", 1);
    let got = marks(&bad, Some(&bd));
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0].0, elev);
    assert_eq!(got[0].1 as usize, lines[elev as usize].len());
    assert_eq!(got[0].2, "Warning");
    // AVL's own message keeps 10 characters of the name.
    assert_eq!(got[0].3, "Ignoring unrecognized constraint: Zz bogusna");
    // T3566: and what it means, on the case's header.
    let header = lines.iter().position(|l| l.contains("Run case  1:"));
    let header = header.unwrap() as u32;
    assert_eq!((got[1].0, got[1].2.as_str()), (header, "Warning"));
    assert_eq!(
        got[1].3,
        format!(
            "run case 1 can't be trimmed: without the ignored line {}, `elevator` has no constraint",
            elev + 1
        )
    );
    // A misspelt variable (a control the model lacks).
    let bad = t.replacen(" rudder       ->", " rudderr      ->", 1);
    let got = marks(&bad, Some(&bd));
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0].3, "Ignoring unrecognized variable: rudderr");
    assert!(
        got[1].3.ends_with(", `rudder` has no constraint"),
        "{got:?}"
    );
    // T3566: a line left out, in the second case; the same thing held twice, in the third.
    let mut cut = lines.clone();
    let at = |what: &str, n: usize| {
        let at = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.starts_with(what));
        at.map(|(k, _)| k).nth(n).unwrap()
    };
    let held = lines[at(" elevator     ->", 2)].replacen(" elevator", " rudder  ", 1);
    cut[at(" rudder       ->", 2)] = &held;
    cut.remove(at(" pb/2V        ->", 1));
    assert_eq!(
        marks(&cut.join("\n"), Some(&bd))
            .into_iter()
            .map(|(row, _, kind, message)| (row as usize, kind, message))
            .collect::<Vec<_>>(),
        [
            (
                at(" Run case", 1),
                "Warning".to_string(),
                "run case 2 can't be trimmed: add `pb/2V -> pb/2V = 0` to the run case".to_string()
            ),
            (
                at(" Run case", 2) - 1,
                "Warning".to_string(),
                "run case 3 can't be trimmed: `elevator` and `rudder` both hold `Cm pitchmom`"
                    .to_string()
            ),
        ]
    );
    // A value that is not a number: AVL reads no run cases.
    let bad = t.replacen("0.700000", "0.7x", 1);
    let got = marks(&bad, Some(&bd));
    let last = got.last().unwrap();
    assert_eq!(last.2, "Error");
    assert!(last.3.starts_with("not a number: "), "{}", last.3);
    assert!(
        last.3
            .ends_with("; AVL 3.52 reads no run cases from the file and uses its default ones")
    );
    // A blank value: AVL stops.
    let bad = t.replacen("0.700000", "", 1);
    let got = marks(&bad, Some(&bd));
    assert_eq!(
        got.last().unwrap().3,
        "a blank value or run-case index; AVL 3.52 stops with \"Fortran runtime error: End of file\""
    );
    // No path, or no model beside: no marks (the controls are unknown).
    assert!(marks(&bad, None).is_empty());
    let lone = std::env::temp_dir().join(format!("volar-run-marks-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&lone).unwrap();
    assert!(marks(&bad, Some(&lone.join("bd.run"))).is_empty());
    std::fs::remove_dir_all(&lone).unwrap();
}

/// Apply one text edit to `text` (one line, ASCII), as the client would.
fn apply(text: &str, e: &lsp_types::TextEdit) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let l = &mut lines[e.range.start.line as usize];
    let (s, t) = (
        e.range.start.character as usize,
        e.range.end.character as usize,
    );
    l.replace_range(s..t, &e.new_text);
    lines.join("\n") + "\n"
}

/// T3846: a run case file in UTF-8 beside a Latin-1 model: the mark says so,
/// and no quick fix offers the name that already stands there.
#[test]
fn a_model_in_another_encoding_has_no_name_fix() {
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-encodings-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/accents");
    std::fs::copy(data.join("latin1/plane.avl"), dir.join("plane.avl")).unwrap();
    std::fs::copy(data.join("latin1/rumpf.dat"), dir.join("rumpf.dat")).unwrap();
    let path = dir.join("plane.run");
    let uri: lsp_types::Uri = "file:///runs/plane.run".parse().unwrap();
    let text = std::fs::read_to_string(data.join("utf8/plane.run")).unwrap();
    let said: Vec<String> = volar_lsp::run::run_diagnostics(&text, Some(&path))
        .into_iter()
        .map(|d| d.message)
        .filter(|m| m.contains("saved as"))
        .collect();
    assert_eq!(
        said,
        [
            "this file is saved as UTF-8 text and the .avl file as Latin-1, so 'Kl\u{f6}ppe' has \
             other bytes in the two and AVL ignores its lines: save both as UTF-8"
        ]
    );
    let all = (0, 10000);
    assert!(volar_lsp::run::run_name_fixes(&text, &uri, Some(&path), all).is_empty());
    // A name that is wrong in both still has its fix.
    let bad = text.replacen(" Ruder ", " Rudder ", 1);
    let fixes = volar_lsp::run::run_name_fixes(&bad, &uri, Some(&path), all);
    let titles: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles, ["Change to `Ruder`"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3849: a Latin-1 run case file that the editor shows as UTF-8 has lost
/// its accented letters: each marked name with one gets "Reopen as Latin-1"
/// and no name, and a really wrong name keeps its fix.
#[test]
fn a_name_with_a_lost_letter_is_read_again() {
    let dir = std::env::temp_dir().join(format!("volar-lsp-lost-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/accents/latin1");
    for name in ["plane.avl", "rumpf.dat"] {
        std::fs::copy(data.join(name), dir.join(name)).unwrap();
    }
    let run = dir.join("plane.run");
    let uri = volar_lsp::diagnostics::path_to_uri(&run).unwrap();
    let mut bytes = std::fs::read(data.join("plane.run")).unwrap();
    let at = bytes.windows(7).position(|w| w == b" Ruder ").unwrap();
    bytes.splice(at..at + 7, *b" Rudder");
    std::fs::write(&run, &bytes).unwrap();
    let fixes = |text: &str| -> Vec<(u32, String, Option<lsp_types::Command>)> {
        volar_lsp::run::run_name_fixes(text, &uri, Some(&run), (0, 10000))
            .into_iter()
            .map(|f| {
                let row = f.diagnostics.as_ref().unwrap()[0].range.start.line;
                assert_eq!(f.edit.is_some(), f.command.is_none());
                (row, f.title, f.command)
            })
            .collect()
    };
    // As the editor shows it, and with Windows' line ends.
    let shown = String::from_utf8_lossy(&bytes).into_owned();
    let row = |text: &str, name: &str| {
        let row = text.lines().position(|l| l.trim_start().starts_with(name));
        row.unwrap() as u32
    };
    for text in [
        shown.clone(),
        shown.replace("\r\n", "\n").replace('\n', "\r\n"),
    ] {
        let lost: Vec<u32> = (0..)
            .zip(text.lines())
            .filter(|(_, l)| l.split("->").next().unwrap().contains('\u{fffd}') && l.contains("->"))
            .map(|(k, _)| k)
            .collect();
        assert!(!lost.is_empty());
        let got = fixes(&text);
        let again: Vec<u32> = got
            .iter()
            .filter(|(_, title, _)| title == "Reopen as Latin-1")
            .map(|(row, _, command)| {
                let c = command.as_ref().unwrap();
                assert_eq!(c.command, "volar.reopenAsLatin1");
                assert_eq!(c.arguments, Some(vec![serde_json::json!(uri)]));
                *row
            })
            .collect();
        assert_eq!(again, lost);
        let others: Vec<(u32, &str)> = got
            .iter()
            .filter(|(_, _, command)| command.is_none())
            .map(|(row, title, _)| (*row, title.as_str()))
            .collect();
        assert_eq!(others, [(row(&text, "Rudder"), "Change to `Ruder`")]);
    }
    // Read as Latin-1, only the wrong name is left.
    let read = volar_lsp::diagnostics::file_text(&bytes);
    let titles: Vec<String> = fixes(&read).into_iter().map(|f| f.1).collect();
    assert_eq!(titles, ["Change to `Ruder`"]);
    // A file in UTF-8 that holds that very character has a wrong name.
    std::fs::write(&run, &shown).unwrap();
    let titles: Vec<String> = fixes(&shown).into_iter().map(|f| f.1).collect();
    assert!(
        !titles.is_empty() && titles.iter().all(|t| t.starts_with("Change to ")),
        "{titles:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3847: that mark's quick fix names the Latin-1 file of the two, the run
/// case file or the model, on the mark's line alone; none where both are in
/// one encoding.
#[test]
fn the_file_in_the_other_encoding_has_a_fix() {
    let dir =
        std::env::temp_dir().join(format!("volar-lsp-saveutf8-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = volar_testdata::workspace_root().join("tests/data/accents");
    let (avl, run) = (dir.join("plane.avl"), dir.join("plane.run"));
    let uri = volar_lsp::diagnostics::path_to_uri(&run).unwrap();
    let all = (0, 10000);
    let fix = |text: &str, rows| volar_lsp::run::run_save_as_utf8(text, &uri, Some(&run), rows);
    for (model, cases, wrong) in [
        ("latin1", "utf8", Some(&avl)),
        ("utf8", "latin1", Some(&run)),
        ("utf8", "utf8", None),
        ("latin1", "latin1", None),
    ] {
        for name in ["plane.avl", "rumpf.dat"] {
            std::fs::copy(data.join(model).join(name), dir.join(name)).unwrap();
        }
        std::fs::copy(data.join(cases).join("plane.run"), &run).unwrap();
        let text = volar_lsp::diagnostics::file_text(&std::fs::read(&run).unwrap());
        assert!(text.contains("Kl\u{f6}ppe"));
        let marks: Vec<u32> = volar_lsp::run::run_diagnostics(&text, Some(&run))
            .iter()
            .filter(|d| d.message.contains("saved as"))
            .map(|d| d.range.start.line)
            .collect();
        let Some(file) = wrong else {
            assert_eq!((marks.len(), fix(&text, all)), (0, None), "{model} {cases}");
            continue;
        };
        let [row] = marks[..] else {
            panic!("{marks:?}")
        };
        let action = fix(&text, (row, row)).unwrap();
        let name = file.file_name().unwrap().to_str().unwrap();
        assert_eq!(action.title, format!("Save {name} as UTF-8"));
        assert_eq!(
            (action.edit.as_ref(), action.is_preferred),
            (None, Some(true))
        );
        let command = action.command.unwrap();
        assert_eq!(command.command, "volar.saveAsUtf8");
        let target = volar_lsp::diagnostics::path_to_uri(file).unwrap();
        assert_eq!(command.arguments, Some(vec![serde_json::json!(target)]));
        assert_eq!(fix(&text, (0, row - 1)), None);
        assert_eq!(fix(&text, (row + 1, 10000)), None);
        // Once that file is in UTF-8 there is no mark and no fix.
        let saved = volar_lsp::diagnostics::file_text(&std::fs::read(file).unwrap());
        std::fs::write(file, saved).unwrap();
        assert_eq!(fix(&text, all), None);
        let left = volar_lsp::run::run_diagnostics(&text, Some(&run));
        assert!(left.iter().all(|d| !d.message.contains("saved as")));
    }
    assert_eq!(volar_lsp::run::run_save_as_utf8("", &uri, None, all), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2425: a quick fix changes an unknown name to the nearest one AVL
/// knows, keeping the `->` and `=` columns, and the mark goes away.
#[test]
fn unknown_name_quick_fix() {
    let bd = runs().join("bd.run");
    let uri: lsp_types::Uri = "file:///runs/bd.run".parse().unwrap();
    let t = read(&bd).replace("\r\n", "\n");
    let lines: Vec<&str> = t.lines().collect();
    let rud = lines
        .iter()
        .position(|l| l.starts_with(" rudder "))
        .unwrap();
    let elev = lines
        .iter()
        .position(|l| l.starts_with(" elevator "))
        .unwrap();
    let edit_of = |a: &lsp_types::CodeAction| {
        a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0].clone()
    };
    let all = (0, 10000);
    // A variable: "rudderr" -> "rudder", the only near one, preferred.
    let bad = t.replacen(" rudder       ->", " rudderr      ->", 1);
    let fixes = volar_lsp::run::run_name_fixes(&bad, &uri, Some(&bd), all);
    assert_eq!(fixes.len(), 1);
    assert_eq!(fixes[0].title, "Change to `rudder`");
    assert_eq!(fixes[0].is_preferred, Some(true));
    assert_eq!(fixes[0].kind, Some(lsp_types::CodeActionKind::QUICKFIX));
    assert_eq!(
        fixes[0].diagnostics.as_ref().unwrap()[0].message,
        "Ignoring unrecognized variable: rudderr"
    );
    let fixed = apply(&bad, &edit_of(&fixes[0]));
    assert_eq!(fixed, t, "back to the file as AVL wrote it");
    assert!(volar_lsp::run::run_diagnostics(&fixed, Some(&bd)).is_empty());
    // A constraint: "Cn yaw mox" (one off "Cn yaw  mom" by two edits).
    let bad = t.replacen("Cn yaw  mom", "Cn yawx mom", 1);
    assert!(!volar_lsp::run::run_diagnostics(&bad, Some(&bd)).is_empty());
    let fixes = volar_lsp::run::run_name_fixes(&bad, &uri, Some(&bd), all);
    let titles: Vec<&str> = fixes.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles[0], "Change to `Cn yaw  mom`", "{titles:?}");
    let fixed = apply(&bad, &edit_of(&fixes[0]));
    assert_eq!(fixed, t);
    // A shorter name keeps the columns: padded with blanks.
    let bad = t.replacen("Cm pitchmom", "Zm pitchmom", 1);
    let fixes = volar_lsp::run::run_name_fixes(&bad, &uri, Some(&bd), all);
    assert_eq!(fixes[0].title, "Change to `Cm pitchmom`");
    assert_eq!(apply(&bad, &edit_of(&fixes[0])), t);
    let bad = t.replacen(" rudder       ->", " ruder        ->", 1);
    let fixed = apply(
        &bad,
        &edit_of(&volar_lsp::run::run_name_fixes(&bad, &uri, Some(&bd), all)[0]),
    );
    assert_eq!(fixed, t);
    assert_eq!(
        fixed.lines().nth(rud).unwrap().find("->"),
        lines[rud].find("->")
    );
    // Only on the asked lines; nothing far from every name; no path.
    let bad = t.replacen(" rudder       ->", " rudderr      ->", 1);
    assert!(volar_lsp::run::run_name_fixes(&bad, &uri, Some(&bd), (0, elev as u32)).is_empty());
    let far = t.replacen(" rudder       ->", " qqqqqqqq     ->", 1);
    assert!(!volar_lsp::run::run_diagnostics(&far, Some(&bd)).is_empty());
    assert!(volar_lsp::run::run_name_fixes(&far, &uri, Some(&bd), all).is_empty());
    assert!(volar_lsp::run::run_name_fixes(&bad, &uri, None, all).is_empty());
}

/// T2429: the Outline lists each run case with its lines as children.
#[test]
fn run_file_outline() {
    let t = read(&runs().join("bd.run"));
    let lines: Vec<&str> = t.lines().collect();
    let symbols = volar_lsp::run::run_symbols(&t);
    let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Run case 1: 0 deg. bank",
            "Run case 2: 10 deg. bank",
            "Run case 3: 20 deg. bank",
            "Run case 4: 30 deg. bank",
            "Run case 5: 40 deg. bank",
            "Run case 6: 50 deg. bank",
            "Run case 7: 60 deg. bank"
        ]
    );
    let first = &symbols[0];
    assert_eq!(first.kind, lsp_types::SymbolKind::NAMESPACE);
    assert_eq!(first.range.start.line, 2);
    // Each case ends at its last line with text, before the next header.
    for w in symbols.windows(2) {
        assert!(w[0].range.end.line < w[1].range.start.line);
        assert!(lines[w[0].range.end.line as usize].contains('='));
    }
    let kids = first.children.as_ref().unwrap();
    // bd.run's cases: the five flight variables and two controls, then 30
    // parameters.
    assert_eq!(kids.len(), 7 + 30);
    let shown: Vec<(String, String)> = kids
        .iter()
        .map(|c| (c.name.clone(), c.detail.clone().unwrap()))
        .collect();
    assert_eq!(shown[0], ("alpha".into(), "-> CL = 0.700000".into()));
    assert_eq!(
        shown[6],
        ("rudder".into(), "-> Cn yaw mom = 0.00000".into())
    );
    assert_eq!(kids[0].kind, lsp_types::SymbolKind::FIELD);
    let velocity = kids.iter().find(|c| c.name == "velocity").unwrap();
    assert_eq!(velocity.detail.as_deref(), Some("= 5.64806 m/s"));
    assert_eq!(velocity.kind, lsp_types::SymbolKind::PROPERTY);
    // The selection is the name on its own line.
    let l = lines[velocity.range.start.line as usize];
    let s = velocity.selection_range;
    assert_eq!(
        &l[s.start.character as usize..s.end.character as usize],
        "velocity"
    );
    // Every sample: one symbol per header line, 30 parameters each.
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&p);
        let symbols = volar_lsp::run::run_symbols(&t);
        assert_eq!(
            symbols.len(),
            t.lines().filter(|l| l.contains("Run case")).count(),
            "{p:?}"
        );
        for s in &symbols {
            let params = s
                .children
                .as_ref()
                .unwrap()
                .iter()
                .filter(|c| c.kind == lsp_types::SymbolKind::PROPERTY)
                .count();
            assert_eq!(params, 30, "{p:?} {}", s.name);
        }
    }
    assert!(volar_lsp::run::run_symbols("").is_empty());
}

/// T2430: each run case folds from its header to its last line with text.
#[test]
fn run_cases_fold() {
    let t = read(&runs().join("bd.run"));
    let lines: Vec<&str> = t.lines().collect();
    let folds = volar_lsp::run::run_folding(&t);
    let spans: Vec<(u32, u32)> = folds.iter().map(|f| (f.start_line, f.end_line)).collect();
    let heads: Vec<u32> = (0..lines.len())
        .filter(|&k| lines[k].contains("Run case"))
        .map(|k| k as u32)
        .collect();
    assert_eq!(spans.len(), 7);
    for (k, &(s, e)) in spans.iter().enumerate() {
        assert_eq!(s, heads[k]);
        let next = heads.get(k + 1).copied().unwrap_or(lines.len() as u32);
        assert!(e < next);
        assert!(lines[e as usize].contains('='), "{}", lines[e as usize]);
        assert!(
            lines[e as usize + 1..next as usize]
                .iter()
                .all(|l| l.trim().is_empty() || l.trim_start().starts_with('-'))
        );
    }
    assert!(
        folds
            .iter()
            .all(|f| f.kind == Some(lsp_types::FoldingRangeKind::Region))
    );
    // A header alone folds nothing; every sample folds once per case.
    assert!(volar_lsp::run::run_folding(" Run case  1:  x\n").is_empty());
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&p);
        assert_eq!(
            volar_lsp::run::run_folding(&t).len(),
            t.lines().filter(|l| l.contains("Run case")).count(),
            "{p:?}"
        );
    }
}

/// T2466: Go to Definition on a control name of a constraint line.
#[test]
fn control_names_go_to_their_control_lines() {
    use volar_lsp::run::run_definition;
    let path = runs().join("bd.run");
    let text = read(&path);
    let avl = volar_lsp::diagnostics::path_to_uri(&runs().join("bd.avl")).unwrap();
    let at = |line: u32, ch: u32| -> Option<Vec<(u32, u32, u32)>> {
        match run_definition(&text, Some(&path), Position::new(line, ch))? {
            lsp_types::GotoDefinitionResponse::Array(v) => Some(
                v.into_iter()
                    .map(|l| {
                        assert_eq!(l.uri, avl);
                        assert_eq!(l.range.start.line, l.range.end.line);
                        (
                            l.range.start.line,
                            l.range.start.character,
                            l.range.end.character,
                        )
                    })
                    .collect(),
            ),
            other => panic!("{other:?}"),
        }
    };
    let row = |name: &str| {
        text.lines()
            .position(|l| l.trim_start().starts_with(name))
            .unwrap() as u32
    };
    // bd.avl lines 81, 87 (elevator) and 104, 110, 116 (rudder), 1-based.
    let elevator = Some(vec![(80, 0, 8), (86, 0, 8)]);
    assert_eq!(at(row("elevator"), 1), elevator);
    assert_eq!(at(row("elevator"), 8), elevator);
    assert_eq!(
        at(row("rudder"), 3),
        Some(vec![(103, 0, 6), (109, 0, 6), (115, 0, 6)])
    );
    // Past the name, on the value, or on a flight variable: none.
    assert_eq!(at(row("elevator"), 9), None);
    assert_eq!(at(row("elevator"), 40), None);
    assert_eq!(at(row("alpha"), 2), None);
    // The constraint side: a control constrained by name.
    let edited = text.replacen(
        " rudder       ->  Cn yaw  mom",
        " rudder       ->  elevator   ",
        1,
    );
    let r = row("rudder");
    assert_eq!(
        run_definition(&edited, Some(&path), Position::new(r, 19)).map(|d| match d {
            lsp_types::GotoDefinitionResponse::Array(v) => v.len(),
            _ => 0,
        }),
        Some(2)
    );
    // No .avl beside it, or no path: none.
    assert!(run_definition(&text, None, Position::new(row("rudder"), 3)).is_none());
    let lone = std::env::temp_dir().join(format!(
        "volar-t2466-none-{}.run",
        volar_testdata::test_id()
    ));
    assert!(run_definition(&text, Some(&lone), Position::new(row("rudder"), 3)).is_none());
    // Every sample: every control in a constraint line finds its lines,
    // each holding that name.
    let mut checked = 0;
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let avl_path = p.with_extension("avl");
        let Ok(model) = std::fs::read_to_string(&avl_path) else {
            continue;
        };
        let t = read(&p);
        for (k, l) in t.lines().enumerate() {
            let Some((v, _)) = l.split_once("->") else {
                continue;
            };
            let v = v.trim();
            if ["alpha", "beta", "pb/2V", "qc/2V", "rb/2V"].contains(&v) || v.is_empty() {
                continue;
            }
            let ch = (l.len() - l.trim_start().len()) as u32;
            let Some(lsp_types::GotoDefinitionResponse::Array(v2)) =
                run_definition(&t, Some(&p), Position::new(k as u32, ch))
            else {
                panic!("{p:?}:{k}: no CONTROL line for {v}");
            };
            for loc in v2 {
                let line = model.lines().nth(loc.range.start.line as usize).unwrap();
                assert_eq!(line.split_whitespace().next(), Some(v), "{p:?}:{k}");
            }
            checked += 1;
        }
    }
    assert!(checked >= 20, "{checked}");
}

/// T2469: references from a CONTROL name to the `.run` lines beside it.
#[test]
fn control_names_reference_their_run_lines() {
    use volar_lsp::run::{control_uses_in_run, run_definition};
    let avl_path = runs().join("bd.avl");
    let avl = read(&avl_path);
    let run_path = runs().join("bd.run");
    let run = read(&run_path);
    let run_uri = volar_lsp::diagnostics::path_to_uri(&run_path).unwrap();
    let uses = |line: u32, ch: u32| -> Vec<(u32, u32, u32)> {
        control_uses_in_run(&avl, &avl_path, Position::new(line, ch))
            .into_iter()
            .map(|l| {
                assert_eq!(l.uri, run_uri);
                (
                    l.range.start.line,
                    l.range.start.character,
                    l.range.end.character,
                )
            })
            .collect()
    };
    // bd.avl line 104 (1-based) names rudder: every rudder line of bd.run.
    let want: Vec<(u32, u32, u32)> = run
        .lines()
        .enumerate()
        .filter(|(_, l)| {
            l.split_once("->")
                .is_some_and(|(v, _)| v.trim() == "rudder")
        })
        .map(|(k, l)| {
            let s = (l.len() - l.trim_start().len()) as u32;
            (k as u32, s, s + 6)
        })
        .collect();
    assert!(want.len() >= 2, "{want:?}");
    assert_eq!(uses(103, 2), want);
    assert_eq!(uses(109, 5), want);
    // Past the name, on the CONTROL keyword or a comment: none.
    assert!(uses(103, 7).is_empty());
    assert!(uses(102, 1).is_empty());
    // Each use goes back to the CONTROL line it came from.
    for (k, s, _) in &want {
        let Some(lsp_types::GotoDefinitionResponse::Array(back)) =
            run_definition(&run, Some(&run_path), Position::new(*k, *s))
        else {
            panic!("no definition from {k}");
        };
        assert!(back.iter().any(|l| l.range.start.line == 103));
    }
    // A control named on the constraint side counts too.
    let dir = std::env::temp_dir().join(format!("volar-t2469-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bd.avl"), &avl).unwrap();
    let edited = run.replacen(
        " rudder       ->  Cn yaw  mom",
        " rudder       ->  elevator   ",
        1,
    );
    std::fs::write(dir.join("bd.run"), &edited).unwrap();
    let elevator = control_uses_in_run(&avl, &dir.join("bd.avl"), Position::new(80, 1));
    let sides: Vec<u32> = elevator.iter().map(|l| l.range.start.character).collect();
    assert!(sides.contains(&18), "{sides:?}");
    // No .run beside it: none.
    std::fs::remove_file(dir.join("bd.run")).unwrap();
    assert!(control_uses_in_run(&avl, &dir.join("bd.avl"), Position::new(103, 2)).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2471: renaming a control in the `.avl` and `.run` files together.
#[test]
fn renaming_a_control_edits_both_files() {
    use volar_lsp::run::{Beside, control_rename_from_avl, control_rename_from_run};
    let beside = Beside::default();
    let avl_path = runs().join("bd.avl");
    let run_path = runs().join("bd.run");
    let (avl, run) = (read(&avl_path), read(&run_path));
    let avl_uri = volar_lsp::diagnostics::path_to_uri(&avl_path).unwrap();
    let run_uri = volar_lsp::diagnostics::path_to_uri(&run_path).unwrap();
    let apply = |text: &str, edits: &[lsp_types::TextEdit]| -> String {
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut sorted = edits.to_vec();
        sorted.sort_by_key(|e| std::cmp::Reverse((e.range.start.line, e.range.start.character)));
        for e in sorted {
            assert_eq!(e.range.start.line, e.range.end.line);
            let l = &mut lines[e.range.start.line as usize];
            let s = e.range.start.character as usize;
            let t = e.range.end.character as usize;
            l.replace_range(s..t, &e.new_text);
        }
        lines.join("\n") + "\n"
    };
    let check = |edit: lsp_types::WorkspaceEdit, new: &str| {
        let changes: Vec<(lsp_types::Uri, Vec<lsp_types::TextEdit>)> =
            edit.changes.unwrap().into_iter().collect();
        assert_eq!(changes.len(), 2);
        let of = |u: &lsp_types::Uri| &changes.iter().find(|(k, _)| k == u).unwrap().1;
        let a = apply(&avl, of(&avl_uri));
        let r = apply(&run, of(&run_uri));
        // The .avl file: the three CONTROL lines say the new name.
        assert_eq!(of(&avl_uri).len(), 3);
        assert_eq!(a.matches(&format!("\n{new}  1.0   0.4")).count(), 3);
        assert!(!a.contains("\nrudder "));
        // The .run file: every rudder line renamed, the `->` and `=` in place.
        let (old_lines, new_lines): (Vec<&str>, Vec<&str>) =
            (run.lines().collect(), r.lines().collect());
        assert_eq!(old_lines.len(), new_lines.len());
        let mut renamed = 0;
        for (o, n) in old_lines.iter().zip(&new_lines) {
            if o.split_once("->")
                .is_some_and(|(v, _)| v.trim() == "rudder")
            {
                assert_eq!(n.split_once("->").unwrap().0.trim(), new);
                assert_eq!(o.find("->"), n.find("->"), "{o:?} -> {n:?}");
                assert_eq!(o.find('='), n.find('='));
                renamed += 1;
            } else {
                assert_eq!(o, n);
            }
        }
        assert!(renamed >= 2);
        // And AVL reads both as before, with the new name.
        let model = volar_geom::input::load_avl_bytes(a.as_bytes(), &runs()).unwrap();
        let names: Vec<String> = model
            .control_name_bytes()
            .iter()
            .map(|c| String::from_utf8_lossy(c).trim_end().to_string())
            .collect();
        assert_eq!(names, ["elevator", new]);
    };
    // From the .avl CONTROL line (104, 1-based) and from a .run line.
    check(
        control_rename_from_avl(
            (&avl, &avl_path),
            Beside {
                run: Some((&run, &run_path)),
                ..beside
            },
            Position::new(103, 2),
            "yaw_flap",
        )
        .unwrap()
        .unwrap(),
        "yaw_flap",
    );
    let row = run
        .lines()
        .position(|l| l.trim_start().starts_with("rudder "))
        .unwrap() as u32;
    check(
        control_rename_from_run(
            (&avl, &avl_path),
            (&run, &run_path),
            None,
            Position::new(row, 3),
            "rud",
        )
        .unwrap()
        .unwrap(),
        "rud",
    );
    // A name longer than the field: one blank before the `->`.
    let long = control_rename_from_avl(
        (&avl, &avl_path),
        Beside {
            run: Some((&run, &run_path)),
            ..beside
        },
        Position::new(103, 2),
        "rudder_trim_x",
    )
    .unwrap()
    .unwrap();
    let edits = &long.changes.unwrap()[&run_uri];
    assert!(
        edits.iter().all(|e| e.new_text == "rudder_trim_x "),
        "{edits:?}"
    );
    // Refused names, each with AVL's reason.
    let refuse = |new: &str| {
        control_rename_from_avl(
            (&avl, &avl_path),
            Beside {
                run: Some((&run, &run_path)),
                ..beside
            },
            Position::new(103, 2),
            new,
        )
        .unwrap_err()
    };
    assert_eq!(
        refuse(""),
        "`` is not a control name: AVL reads a name up to its first blank"
    );
    assert_eq!(
        refuse("a b"),
        "`a b` is not a control name: AVL reads a name up to its first blank"
    );
    assert_eq!(
        refuse("elevator"),
        "a control named `elevator` exists already"
    );
    assert_eq!(
        refuse("sixteen_chars_xx"),
        "`sixteen_chars_xx` has 16 or more characters: AVL keeps 16 and then never matches the name on the control's other CONTROL lines"
    );
    // Not on a control: nothing to rename.
    assert!(
        control_rename_from_avl((&avl, &avl_path), beside, Position::new(102, 1), "x")
            .unwrap()
            .is_none()
    );
    let alpha = run
        .lines()
        .position(|l| l.trim_start().starts_with("alpha "))
        .unwrap() as u32;
    assert!(
        control_rename_from_run(
            (&avl, &avl_path),
            (&run, &run_path),
            None,
            Position::new(alpha, 2),
            "x"
        )
        .unwrap()
        .is_none()
    );
    // Without a .run file: the .avl edits alone.
    let only =
        control_rename_from_avl((&avl, &avl_path), beside, Position::new(103, 2), "yaw_flap")
            .unwrap()
            .unwrap();
    assert_eq!(only.changes.unwrap().len(), 1);
}

/// T2474: renaming a DESIGN name in an `.avl` file.
#[test]
fn renaming_a_design_keeps_avls_grouping() {
    use volar_lsp::variables::{design_name_range, design_rename};
    let uri: lsp_types::Uri = "file:///d.avl".parse().unwrap();
    let supra = read(&runs().join("supra.avl"));
    let twist: Vec<u32> = supra
        .lines()
        .enumerate()
        .filter(|(_, l)| l.starts_with("twist "))
        .map(|(k, _)| k as u32)
        .collect();
    assert!(twist.len() >= 4);
    let edit = design_rename(&supra, &uri, Position::new(twist[1], 2), "washout")
        .unwrap()
        .unwrap();
    let edits = edit.changes.unwrap().remove(&uri).unwrap();
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start.line).collect();
    assert_eq!(lines, twist);
    for e in &edits {
        assert_eq!((e.range.start.character, e.range.end.character), (0, 5));
        assert_eq!(e.new_text, "washout");
    }
    assert_eq!(
        design_name_range(&supra, Position::new(twist[0], 3)).map(|r| r.end.character),
        Some(5)
    );
    assert_eq!(
        design_name_range(&supra, Position::new(twist[0] - 1, 3)),
        None
    );
    // testdes.avl: Des1..Des5. AVL matches a stored name starting with the
    // one read, so "Des" for Des2 would join Des1, and "Des3x" for Des1
    // would take in Des3.
    let des = read(&runs().join("testdes.avl"));
    let line = |n: &str| des.lines().position(|l| l.starts_with(n)).unwrap() as u32;
    let refuse =
        |at: u32, new: &str| design_rename(&des, &uri, Position::new(at, 1), new).unwrap_err();
    let msg = |n: &str| format!("`{n}` would change which DESIGN lines AVL reads as one variable");
    assert_eq!(refuse(line("Des2"), "Des"), msg("Des"));
    assert_eq!(refuse(line("Des1"), "Des3x"), msg("Des3x"));
    assert_eq!(
        refuse(line("Des1"), "a b"),
        "`a b` is not a design name: AVL reads a name up to its first blank"
    );
    assert_eq!(
        refuse(line("Des1"), ""),
        "`` is not a design name: AVL reads a name up to its first blank"
    );
    let ok = design_rename(&des, &uri, Position::new(line("Des1"), 1), "Camber")
        .unwrap()
        .unwrap();
    assert_eq!(ok.changes.unwrap().remove(&uri).unwrap().len(), 1);
    // Off a design name: nothing.
    assert!(
        design_rename(&des, &uri, Position::new(0, 1), "x")
            .unwrap()
            .is_none()
    );
}

/// T2476: Rename Symbol from a sweep file's `path` value.
#[test]
fn renaming_from_a_sweep_path() {
    use volar_lsp::sweep::{sweep_rename, sweep_rename_range};
    let dir = std::env::temp_dir().join(format!("volar-t2476-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.avl", "bd.run", "supra.avl"] {
        std::fs::write(dir.join(f), read(&runs().join(f))).unwrap();
    }
    let sweep = "[sweep]\nmodel = \"bd.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n[[parameter]]\npath = \"rudder\"\nvalues = [3, 0]\n\n[[parameter]]\npath =  \"rudder\"\nvalues = [1]\n";
    let sweep_path = dir.join("s.sweep.toml");
    let text_of = |p: &std::path::Path| std::fs::read_to_string(p).ok();
    let uri = |f: &str| volar_lsp::diagnostics::path_to_uri(&dir.join(f)).unwrap();
    let edit = sweep_rename(
        sweep,
        &sweep_path,
        Position::new(8, 10),
        "yaw_flap",
        text_of,
    )
    .unwrap()
    .unwrap();
    let changes: Vec<(lsp_types::Uri, Vec<lsp_types::TextEdit>)> =
        edit.changes.unwrap().into_iter().collect();
    let of = |u: &lsp_types::Uri| {
        changes
            .iter()
            .find(|(k, _)| k == u)
            .map(|c| c.1.clone())
            .unwrap()
    };
    assert_eq!(changes.len(), 3);
    assert_eq!(of(&uri("bd.avl")).len(), 3);
    assert!(of(&uri("bd.run")).len() >= 2);
    let mine: Vec<(u32, u32, u32, String)> = of(&uri("s.sweep.toml"))
        .into_iter()
        .map(|e| {
            (
                e.range.start.line,
                e.range.start.character,
                e.range.end.character,
                e.new_text,
            )
        })
        .collect();
    assert_eq!(
        mine,
        [
            (8, 8, 14, "yaw_flap".to_string()),
            (12, 9, 15, "yaw_flap".to_string())
        ]
    );
    // The prepare step names the value; not on alpha, nor past the quote.
    assert_eq!(
        sweep_rename_range(sweep, &sweep_path, Position::new(8, 10), text_of),
        Some(lsp_types::Range::new(
            Position::new(8, 8),
            Position::new(8, 14)
        ))
    );
    assert_eq!(
        sweep_rename_range(sweep, &sweep_path, Position::new(4, 9), text_of),
        None
    );
    assert_eq!(
        sweep_rename_range(sweep, &sweep_path, Position::new(8, 16), text_of),
        None
    );
    assert!(
        sweep_rename(sweep, &sweep_path, Position::new(4, 9), "x", text_of)
            .unwrap()
            .is_none()
    );
    // A refused name keeps the model's reason.
    assert_eq!(
        sweep_rename(
            sweep,
            &sweep_path,
            Position::new(8, 10),
            "elevator",
            text_of
        )
        .unwrap_err(),
        "a control named `elevator` exists already"
    );
    // A DESIGN name: the model's DESIGN lines and the sweep's paths.
    let des =
        "[sweep]\nmodel = \"supra.avl\"\n\n[[parameter]]\npath = \"twist\"\nvalues = [0, 1]\n";
    let edit = sweep_rename(des, &sweep_path, Position::new(4, 9), "washout", text_of)
        .unwrap()
        .unwrap();
    let changes: Vec<(lsp_types::Uri, Vec<lsp_types::TextEdit>)> =
        edit.changes.unwrap().into_iter().collect();
    assert_eq!(changes.len(), 2);
    let twists = read(&runs().join("supra.avl"))
        .lines()
        .filter(|l| l.starts_with("twist "))
        .count();
    assert_eq!(
        changes
            .iter()
            .find(|(k, _)| *k == uri("supra.avl"))
            .unwrap()
            .1
            .len(),
        twists
    );
    // No model on disk: nothing.
    let gone = "[sweep]\nmodel = \"none.avl\"\n\n[[parameter]]\npath = \"rudder\"\nvalues = [1]\n";
    assert!(
        sweep_rename(gone, &sweep_path, Position::new(4, 9), "x", text_of)
            .unwrap()
            .is_none()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2479: Find All References on a `.run` control name.
#[test]
fn run_control_names_find_their_references() {
    use volar_lsp::run::run_control_references;
    let path = runs().join("bd.run");
    let run = read(&path);
    let avl_uri = volar_lsp::diagnostics::path_to_uri(&runs().join("bd.avl")).unwrap();
    let run_uri = volar_lsp::diagnostics::path_to_uri(&path).unwrap();
    let rudder: Vec<u32> = run
        .lines()
        .enumerate()
        .filter(|(_, l)| {
            l.split_once("->")
                .is_some_and(|(v, _)| v.trim() == "rudder")
        })
        .map(|(k, _)| k as u32)
        .collect();
    let refs = |line: u32, ch: u32, decl: bool| -> Vec<(bool, u32)> {
        run_control_references(&run, &path, Position::new(line, ch), decl)
            .into_iter()
            .map(|l| {
                assert!(l.uri == avl_uri || l.uri == run_uri);
                (l.uri == avl_uri, l.range.start.line)
            })
            .collect()
    };
    let mut want: Vec<(bool, u32)> = vec![(true, 103), (true, 109), (true, 115)];
    want.extend(rudder.iter().map(|&k| (false, k)));
    assert_eq!(refs(rudder[0], 3, true), want);
    assert_eq!(refs(rudder[1], 3, false), want[3..]);
    // Not a control, or past the name: none.
    let alpha = run
        .lines()
        .position(|l| l.trim_start().starts_with("alpha "))
        .unwrap() as u32;
    assert!(refs(alpha, 2, true).is_empty());
    assert!(refs(rudder[0], 40, true).is_empty());
    // They agree with the .avl side's references into the .run file.
    let avl = read(&runs().join("bd.avl"));
    let from_avl: Vec<u32> =
        volar_lsp::run::control_uses_in_run(&avl, &runs().join("bd.avl"), Position::new(103, 2))
            .into_iter()
            .map(|l| l.range.start.line)
            .collect();
    assert_eq!(from_avl, rudder);
}

/// T2481: document highlights for a `.run` control name.
#[test]
fn run_control_names_are_highlighted() {
    use volar_lsp::run::run_highlights;
    let run = read(&runs().join("bd.run"));
    let rudder: Vec<u32> = run
        .lines()
        .enumerate()
        .filter(|(_, l)| {
            l.split_once("->")
                .is_some_and(|(v, _)| v.trim() == "rudder")
        })
        .map(|(k, _)| k as u32)
        .collect();
    let hl = |t: &str, line: u32, ch: u32| -> Vec<(u32, u32, u32, bool)> {
        run_highlights(t, Position::new(line, ch))
            .into_iter()
            .map(|h| {
                (
                    h.range.start.line,
                    h.range.start.character,
                    h.range.end.character,
                    h.kind == Some(lsp_types::DocumentHighlightKind::WRITE),
                )
            })
            .collect()
    };
    let want: Vec<(u32, u32, u32, bool)> = rudder.iter().map(|&k| (k, 1, 7, true)).collect();
    assert_eq!(hl(&run, rudder[0], 3), want);
    assert_eq!(hl(&run, rudder[0], 7), want);
    // On AVL's own names and off the words: nothing.
    let alpha = run
        .lines()
        .position(|l| l.trim_start().starts_with("alpha "))
        .unwrap() as u32;
    assert!(hl(&run, alpha, 2).is_empty());
    assert!(hl(&run, alpha, 20).is_empty());
    assert!(hl(&run, rudder[0], 40).is_empty());
    // A control named on the constraint side is a read.
    let t =
        " rudder       ->  Cn yaw  mom =   0.00000\n elevator     ->  rudder      =   2.00000\n";
    assert_eq!(hl(t, 0, 2), [(0, 1, 7, true), (1, 18, 24, false)]);
    assert_eq!(hl(t, 1, 20), [(0, 1, 7, true), (1, 18, 24, false)]);
}

/// T2483: document highlights on an `.avl` CONTROL or DESIGN name.
#[test]
fn avl_variable_names_are_highlighted() {
    use volar_lsp::variables::{highlights, occurrences, references};
    let uri: lsp_types::Uri = "file:///m.avl".parse().unwrap();
    let lines = |t: &str, line: u32, ch: u32| -> Vec<u32> {
        highlights(t, Position::new(line, ch))
            .into_iter()
            .map(|h| {
                assert_eq!(h.kind, Some(lsp_types::DocumentHighlightKind::TEXT));
                h.range.start.line
            })
            .collect()
    };
    let bd = read(&runs().join("bd.avl"));
    assert_eq!(lines(&bd, 103, 2), [103, 109, 115]);
    assert_eq!(lines(&bd, 80, 2), [80, 86]);
    assert!(lines(&bd, 102, 2).is_empty());
    let supra = read(&runs().join("supra.avl"));
    let twist: Vec<u32> = supra
        .lines()
        .enumerate()
        .filter(|(_, l)| l.starts_with("twist "))
        .map(|(k, _)| k as u32)
        .collect();
    assert_eq!(lines(&supra, twist[2], 1), twist);
    // The same lines as references with the declaration, on every sample.
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("avl") {
            continue;
        }
        let t = read(&p);
        for o in occurrences(&t) {
            let r: Vec<u32> = references(&t, &uri, o.range.start, true)
                .into_iter()
                .map(|l| l.range.start.line)
                .collect();
            assert_eq!(
                lines(&t, o.range.start.line, o.range.start.character),
                r,
                "{p:?}"
            );
        }
    }
}

/// T3195: a title's width is counted in the bytes the file is saved with:
/// 38 umlauts after two blanks fit AVL's 40 bytes in Latin-1, not in UTF-8,
/// and the blanks after the title keep the line's bytes.
#[test]
fn a_renamed_title_is_counted_in_the_files_bytes() {
    use volar_io::avl::avl_bytes;
    use volar_lsp::run::run_title_rename;
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    for (folder, latin1) in [("latin1", true), ("utf8", false)] {
        let path =
            volar_testdata::workspace_root().join(format!("tests/data/accents/{folder}/plane.run"));
        let bytes = std::fs::read(path).unwrap();
        let text = volar_io::text::decode(&bytes).text;
        let line = text.lines().nth(2).unwrap();
        assert!(line.contains("Schr\u{e4}ge"), "{line}");
        let at = Position::new(2, 17);
        let rename = |to: &str| run_title_rename(&text, &uri, at, to, latin1);
        let edit = rename("B\u{f6}e").unwrap().unwrap();
        let e = &edit.changes.unwrap()[&uri][0];
        let start = e.range.start.character as usize;
        assert_eq!(e.range.end.character as usize, line.chars().count());
        let old: String = line.chars().skip(start).collect();
        assert_eq!(e.new_text.trim_end(), "B\u{f6}e");
        assert_eq!(avl_bytes(&e.new_text, latin1), avl_bytes(&old, latin1));
        assert_eq!(rename(&"\u{f6}".repeat(38)).is_ok(), latin1);
        assert!(rename(&"\u{f6}".repeat(39)).is_err());
        assert!(rename(&"\u{f6}".repeat(19)).is_ok());
    }
}

/// T3195: the names of a Latin-1 model are matched in its `.run` file, as
/// saved and with unsaved edits, as in the UTF-8 one: no marks, the run
/// cases, the names offered after `->` and the way to the model.
#[test]
fn a_latin1_models_names_are_known() {
    use volar_lsp::run::{run_cases, run_diagnostics};
    let mut offered = Vec::new();
    for folder in ["latin1", "utf8"] {
        let dir = volar_testdata::workspace_root()
            .join("tests/data/accents")
            .join(folder);
        let read = |f: &str| {
            let bytes = std::fs::read(dir.join(f)).unwrap();
            volar_io::text::decode(&bytes).text.into_owned()
        };
        let (path, avl) = (dir.join("plane.run"), dir.join("plane.avl"));
        let (run, model) = (read("plane.run"), read("plane.avl"));
        let edited = run.replacen("1.50000", "1.25000", 1);
        assert_ne!(edited, run);
        for text in [&run, &edited] {
            assert_eq!(run_diagnostics(text, Some(&path)), vec![], "{folder}");
        }
        // A changed name is one the model hasn't.
        let wrong = edited.replacen("Kl\u{f6}ppe  ", "Kl\u{e4}ppe  ", 2);
        assert_ne!(wrong, edited);
        assert!(!run_diagnostics(&wrong, Some(&path)).is_empty(), "{folder}");
        let cases = run_cases(&avl, &format!("{model}\n"), Some(&edited));
        assert_eq!(cases["error"], serde_json::Value::Null);
        assert!(!cases["cases"].as_array().unwrap().is_empty());
        let row = run.lines().position(|l| l.contains("Kl\u{f6}ppe")).unwrap() as u32;
        let names: Vec<String> =
            volar_lsp::run::run_constraint_completion(&run, Some(&path), Position::new(row, 16))
                .into_iter()
                .map(|i| i.label)
                .collect();
        assert!(
            names.contains(&"Kl\u{f6}ppe".to_string()),
            "{folder}: {names:?}"
        );
        assert!(names.contains(&"Ruder".to_string()));
        offered.push(names.len());
        let there = volar_lsp::run::run_definition(&run, Some(&path), Position::new(row, 2));
        let Some(lsp_types::GotoDefinitionResponse::Array(found)) = there else {
            panic!("{folder}: no definition");
        };
        assert_eq!(found.len(), 2, "{folder}");
    }
    assert_eq!(offered[0], offered[1]);
}

/// T2489: Rename Symbol on a run case title.
#[test]
fn renaming_a_run_case_title() {
    use volar_lsp::run::{run_title_range, run_title_rename};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let run = read(&runs().join("bd.run"));
    let row = run
        .lines()
        .position(|l| l.contains("Run case  1:"))
        .unwrap() as u32;
    let line = run.lines().nth(row as usize).unwrap();
    let s = line.find("0 deg").unwrap() as u32;
    assert_eq!(
        run_title_range(&run, Position::new(row, s + 2)),
        Some(lsp_types::Range::new(
            Position::new(row, s),
            Position::new(row, s + 11)
        ))
    );
    assert_eq!(run_title_range(&run, Position::new(row, 3)), None);
    assert_eq!(run_title_range(&run, Position::new(row + 2, 3)), None);
    let edit = run_title_rename(&run, &uri, Position::new(row, s + 2), "cruise", false)
        .unwrap()
        .unwrap();
    let e = &edit.changes.unwrap()[&uri][0];
    let mut renamed = line.to_string();
    renamed.replace_range(
        e.range.start.character as usize..e.range.end.character as usize,
        &e.new_text,
    );
    assert_eq!(renamed.len(), line.len());
    assert_eq!(renamed.trim_end(), " Run case  1:  cruise");
    // AVL reads the new title, as case 1.
    let volar_io::run::lines::RunLine::Case { index, title } =
        volar_io::run::lines::RunLines::new().next_line_bytes(renamed.as_bytes(), true)
    else {
        panic!("not a header: {renamed:?}")
    };
    assert_eq!((index, title.as_str()), (1, "cruise"));
    // 40 bytes after the colon at most: the two blanks count.
    let fits = "x".repeat(38);
    assert!(run_title_rename(&run, &uri, Position::new(row, s + 2), &fits, false).is_ok());
    let long = "x".repeat(39);
    assert_eq!(
        run_title_rename(&run, &uri, Position::new(row, s + 2), &long, false).unwrap_err(),
        format!("AVL reads only the 40 bytes after the colon: `{long}` would be cut")
    );
    assert!(
        run_title_rename(&run, &uri, Position::new(row, 3), "x", false)
            .unwrap()
            .is_none()
    );
}

/// T2491: a code action copies the run case under the cursor to a new case.
#[test]
fn copying_a_run_case() {
    use volar_lsp::run::{run_cases, run_copy_case};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let avl_path = runs().join("bd.avl");
    let avl = read(&avl_path);
    let run = read(&runs().join("bd.run"));
    let headers: Vec<u32> = run
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with("Run case"))
        .map(|(k, _)| k as u32)
        .collect();
    assert_eq!(headers.len(), 7);
    let apply = |a: &lsp_types::CodeAction| -> String {
        let e = &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0];
        assert_eq!(e.range.start, e.range.end);
        let mut out = run.clone();
        assert_eq!(e.range.start.line as usize, run.split('\n').count() - 1);
        out.push_str(&e.new_text);
        out
    };
    let before = run_cases(&avl_path, &avl, Some(&run));
    let cases = before["cases"].as_array().unwrap().clone();
    for (k, &h) in headers.iter().enumerate() {
        let action = run_copy_case(&run, &uri, h).unwrap();
        assert_eq!(
            action.title,
            format!("Copy run case {} to a new run case 8", k + 1)
        );
        assert_eq!(action.kind, Some(lsp_types::CodeActionKind::REFACTOR));
        let copied = apply(&action);
        let after = run_cases(&avl_path, &avl, Some(&copied));
        let all = after["cases"].as_array().unwrap();
        assert_eq!(all.len(), 8, "{}", after);
        // The new case 8 reads as case k+1 did, but for its number.
        let mut new = all[7].clone();
        let mut old = cases[k].clone();
        for v in [&mut new, &mut old] {
            v.as_object_mut().unwrap().remove("number");
            v.as_object_mut().unwrap().remove("index");
            v.as_object_mut().unwrap().remove("line");
        }
        assert_eq!(new, old, "case {}", k + 1);
        assert_eq!(&all[..7], &cases[..]);
        // The header keeps its width.
        let line = copied
            .lines()
            .filter(|l| l.contains("Run case  8:"))
            .count();
        assert_eq!(line, 1);
    }
    // Off a header: none.
    assert!(run_copy_case(&run, &uri, headers[0] + 2).is_none());
    // Case 9 to 10 takes one blank of the padding.
    let t = " ---------------------------------------------\n Run case  9:  a\n\n alpha        ->  alpha       =   1.00000\n";
    let a = run_copy_case(t, &uri, 1).unwrap();
    let e = &a.edit.unwrap().changes.unwrap()[&uri][0].clone();
    assert!(
        e.new_text.contains("\n Run case 10:  a\n"),
        "{:?}",
        e.new_text
    );
}

/// Apply LSP edits (UTF-16 positions; ASCII text here) to `text`.
fn apply_edits(text: &str, edits: &[lsp_types::TextEdit]) -> String {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let off = |p: Position| starts[p.line as usize] + p.character as usize;
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|e| std::cmp::Reverse(off(e.range.start)));
    let mut out = text.to_string();
    for e in sorted {
        out.replace_range(off(e.range.start)..off(e.range.end), &e.new_text);
    }
    out
}

/// T2494: a code action removes the run case under the cursor.
#[test]
fn removing_a_run_case() {
    use volar_lsp::run::{run_cases, run_remove_case};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let avl_path = runs().join("bd.avl");
    let avl = read(&avl_path);
    let run = read(&runs().join("bd.run"));
    let headers: Vec<u32> = run
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with("Run case"))
        .map(|(k, _)| k as u32)
        .collect();
    let strip = |v: &serde_json::Value| {
        let mut v = v.clone();
        for k in ["number", "index", "line"] {
            v.as_object_mut().unwrap().remove(k);
        }
        v
    };
    let cases = run_cases(&avl_path, &avl, Some(&run))["cases"]
        .as_array()
        .unwrap()
        .clone();
    for (k, &h) in headers.iter().enumerate() {
        let a = run_remove_case(&run, &uri, h).unwrap();
        assert_eq!(
            a.title,
            format!("Remove run case {} (later cases move up one)", k + 1)
        );
        let edits = &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri];
        let removed = apply_edits(&run, edits);
        let after = run_cases(&avl_path, &avl, Some(&removed));
        let all = after["cases"].as_array().unwrap();
        assert_eq!(all.len(), 6, "{after}");
        let want: Vec<serde_json::Value> = cases
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != k)
            .map(|(_, c)| strip(c))
            .collect();
        let got: Vec<serde_json::Value> = all.iter().map(strip).collect();
        assert_eq!(got, want, "removing case {}", k + 1);
        // Headers say 1 to 6, each line as wide as before.
        let numbers: Vec<String> = removed
            .lines()
            .filter(|l| l.trim_start().starts_with("Run case"))
            .map(|l| l[..l.find(':').unwrap()].to_string())
            .collect();
        let want_numbers: Vec<String> = (1..=6).map(|n| format!(" Run case {n:>2}")).collect();
        assert_eq!(numbers, want_numbers);
    }
    // Off a header, or the only case: none.
    assert!(run_remove_case(&run, &uri, headers[0] + 2).is_none());
    let one = " ---------------------------------------------\n Run case  1:  a\n\n alpha        ->  alpha       =   1.00000\n";
    assert!(run_remove_case(one, &uri, 1).is_none());
}

/// T2497: code actions move a run case up or down one place.
#[test]
fn moving_a_run_case() {
    use volar_lsp::run::{run_cases, run_move_case};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let avl_path = runs().join("bd.avl");
    let avl = read(&avl_path);
    let run = read(&runs().join("bd.run"));
    let headers: Vec<u32> = run
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with("Run case"))
        .map(|(k, _)| k as u32)
        .collect();
    let strip = |v: &serde_json::Value| {
        let mut v = v.clone();
        for k in ["number", "index", "line"] {
            v.as_object_mut().unwrap().remove(k);
        }
        v
    };
    let cases: Vec<serde_json::Value> = run_cases(&avl_path, &avl, Some(&run))["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(strip)
        .collect();
    for (k, &h) in headers.iter().enumerate() {
        let actions = run_move_case(&run, &uri, h);
        let titles: Vec<String> = actions.iter().map(|a| a.title.clone()).collect();
        let mut want_titles = Vec::new();
        if k > 0 {
            want_titles.push(format!("Move run case {} up", k + 1));
        }
        if k < 6 {
            want_titles.push(format!("Move run case {} down", k + 1));
        }
        assert_eq!(titles, want_titles);
        for a in &actions {
            let other = if a.title.ends_with("up") {
                k - 1
            } else {
                k + 1
            };
            let moved = apply_edits(
                &run,
                &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri],
            );
            assert_eq!(moved.lines().count(), run.lines().count(), "{}", a.title);
            assert_eq!(moved.ends_with('\n'), run.ends_with('\n'));
            let got: Vec<serde_json::Value> = run_cases(&avl_path, &avl, Some(&moved))["cases"]
                .as_array()
                .unwrap()
                .iter()
                .map(strip)
                .collect();
            let mut want = cases.clone();
            want.swap(k, other);
            assert_eq!(got, want, "{}", a.title);
            let numbers: Vec<String> = moved
                .lines()
                .filter(|l| l.trim_start().starts_with("Run case"))
                .map(|l| l[..l.find(':').unwrap()].to_string())
                .collect();
            let want_numbers: Vec<String> = (1..=7).map(|n| format!(" Run case {n:>2}")).collect();
            assert_eq!(numbers, want_numbers);
        }
    }
    assert!(run_move_case(&run, &uri, headers[0] + 2).is_empty());
}

/// T2499: a code action resets a constraint line to AVL's default (avl.f
/// gives each variable its own constraint at 0 in every new run case).
#[test]
fn resetting_a_constraint_line() {
    use volar_lsp::run::{run_cases, run_reset_constraint};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let avl_path = runs().join("bd.avl");
    let avl = read(&avl_path);
    let run = read(&runs().join("bd.run"));
    let lines: Vec<&str> = run.lines().collect();
    let at = |name: &str| {
        lines
            .iter()
            .position(|l| l.trim_start().starts_with(name))
            .unwrap() as u32
    };
    // alpha -> CL = 0.7 becomes alpha -> alpha = 0, same width, same columns.
    let a = run_reset_constraint(&run, &uri, at("alpha ")).unwrap();
    assert_eq!(a.title, "Reset to AVL's default: alpha -> alpha = 0");
    let reset = apply_edits(
        &run,
        &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri],
    );
    let old = lines[at("alpha ") as usize];
    let new = reset.lines().nth(at("alpha ") as usize).unwrap();
    assert_eq!(new.trim_end().len(), old.trim_end().len());
    assert_eq!(new.find("->"), old.find("->"));
    assert_eq!(new.find('='), old.find('='));
    assert_eq!(
        new.split_whitespace().collect::<Vec<_>>(),
        ["alpha", "->", "alpha", "=", "0.00000"]
    );
    // Case 1 now holds alpha at 0 directly; the other lines and cases stay.
    let before = run_cases(&avl_path, &avl, Some(&run));
    let after = run_cases(&avl_path, &avl, Some(&reset));
    let (b, c) = (&before["cases"][0], &after["cases"][0]);
    assert_ne!(b, c);
    assert_eq!(
        &before["cases"].as_array().unwrap()[1..],
        &after["cases"].as_array().unwrap()[1..]
    );
    // A line already at the default gets no action; nor a header.
    assert!(run_reset_constraint(&run, &uri, at("pb/2V ")).is_none());
    assert!(run_reset_constraint(&run, &uri, at("Run case  1")).is_none());
    // A control: rudder -> rudder = 0.
    let r = run_reset_constraint(&run, &uri, at("rudder ")).unwrap();
    let reset = apply_edits(&run, &r.edit.unwrap().changes.unwrap()[&uri]);
    let new = reset.lines().nth(at("rudder ") as usize).unwrap();
    assert_eq!(
        new.split_whitespace().collect::<Vec<_>>(),
        ["rudder", "->", "rudder", "=", "0.00000"]
    );
}

/// T2502: a parameter's hover says when its value is AVL's starting value.
#[test]
fn parameter_hovers_name_avls_starting_values() {
    let dir = std::env::temp_dir().join(format!("volar-t2502-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.avl", "bd.run"] {
        std::fs::write(dir.join(f), read(&runs().join(f))).unwrap();
    }
    let path = dir.join("bd.run");
    let t = read(&path);
    let header = volar_io::avl::parse_header(&read(&runs().join("bd.avl"))).unwrap();
    let note = |name: &str| -> String {
        let row = t
            .lines()
            .position(|l| !l.contains("->") && l.trim_start().starts_with(&format!("{name} ")))
            .unwrap() as u32;
        let h =
            volar_lsp::run::run_parameter_hover(&t, Some(&path), Position::new(row, 2)).unwrap();
        let HoverContents::Markup(m) = h.contents else {
            panic!("plain text")
        };
        m.value
            .split_once(". This is")
            .map_or(String::new(), |(_, n)| n.to_string())
    };
    let value = |name: &str| -> f64 {
        t.lines()
            .find(|l| !l.contains("->") && l.trim_start().starts_with(&format!("{name} ")))
            .unwrap()
            .split('=')
            .nth(1)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    let say = |w: &str| format!(" the value AVL 3.52 starts a new run case with ({w}).");
    // Zero starts, and the .avl header's values, as the file holds them.
    assert_eq!(note("beta"), say("0"));
    assert_eq!(note("bank"), say("0"));
    assert_eq!(value("alpha") == 0.0, note("alpha") == say("0"));
    assert_eq!(
        (value("Mach") - header.mach).abs() < 1e-9,
        note("Mach") == say("the .avl file's Mach")
    );
    assert_eq!(
        (value("X_cg") - header.xyz_ref[0]).abs() < 1e-6 * header.xyz_ref[0].abs().max(1.0),
        note("X_cg") == say("the .avl file's Xref")
    );
    // No .mass beside it: g and rho start at 1.
    // bd.run says 9.81, not the 1 AVL starts with without a .mass file.
    assert_eq!(value("grav.acc."), 9.81);
    assert_eq!(note("grav.acc."), "");
    // Mass and inertia get no note.
    assert_eq!(note("mass"), "");
    assert_eq!(note("Ixx"), "");
    // A changed value loses the note.
    let edited = t.replacen(" beta      =   0.00000", " beta      =   1.00000", 1);
    let row = edited
        .lines()
        .position(|l| !l.contains("->") && l.trim_start().starts_with("beta "))
        .unwrap() as u32;
    let h =
        volar_lsp::run::run_parameter_hover(&edited, Some(&path), Position::new(row, 2)).unwrap();
    let HoverContents::Markup(m) = h.contents else {
        panic!("plain text")
    };
    assert!(!m.value.contains("starts a new run case"), "{}", m.value);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2504: a code action sets a parameter back to AVL's starting value.
#[test]
fn resetting_a_parameter_line() {
    use volar_lsp::run::{run_parameter_hover, run_reset_parameter};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let dir = std::env::temp_dir().join(format!("volar-t2504-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.avl", "bd.run"] {
        std::fs::write(dir.join(f), read(&runs().join(f))).unwrap();
    }
    let path = dir.join("bd.run");
    let t = read(&path);
    let row = |t: &str, name: &str| {
        t.lines()
            .position(|l| !l.contains("->") && l.trim_start().starts_with(&format!("{name} ")))
            .unwrap() as u32
    };
    // alpha 2.68832 -> 0; the field keeps its width and AVL's spelling.
    let a = run_reset_parameter(&t, &uri, &path, row(&t, "alpha")).unwrap();
    assert_eq!(a.title, "Set alpha to AVL's starting value 0.00000 (0)");
    let reset = apply_edits(
        &t,
        &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri],
    );
    let (old, new) = (
        t.lines().nth(row(&t, "alpha") as usize).unwrap(),
        reset.lines().nth(row(&t, "alpha") as usize).unwrap(),
    );
    assert_eq!(new.len(), old.len());
    assert_eq!(new.replace("0.00000", "2.68832"), old);
    // The hover now gives the starting-value note; no second action.
    let h =
        run_parameter_hover(&reset, Some(&path), Position::new(row(&reset, "alpha"), 2)).unwrap();
    let lsp_types::HoverContents::Markup(m) = h.contents else {
        panic!("plain text")
    };
    assert!(
        m.value.ends_with("starts a new run case with (0)."),
        "{}",
        m.value
    );
    assert!(run_reset_parameter(&reset, &uri, &path, row(&reset, "alpha")).is_none());
    // grav.acc. 9.81 -> 1 without a .mass file beside it.
    let g = run_reset_parameter(&t, &uri, &path, row(&t, "grav.acc.")).unwrap();
    assert_eq!(
        g.title,
        "Set grav.acc. to AVL's starting value 1.00000 (the .mass file's g, 1 without one)"
    );
    // Already at the start, mass (no starting value here), a constraint line: none.
    assert!(run_reset_parameter(&t, &uri, &path, row(&t, "beta")).is_none());
    assert!(run_reset_parameter(&t, &uri, &path, row(&t, "mass")).is_none());
    let constraint = t.lines().position(|l| l.contains("->")).unwrap() as u32;
    assert!(run_reset_parameter(&t, &uri, &path, constraint).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2432: the unit AVL writes, after each parameter value that names none.
#[test]
fn unit_hints_on_every_sample() {
    use volar_lsp::run::{run_parameter_hover, run_unit_hints};
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(u32::MAX, 0));
    let mut total = 0;
    for entry in std::fs::read_dir(runs()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&path);
        let lines: Vec<&str> = t.lines().collect();
        for h in run_unit_hints(&t, Some(&path), all) {
            let line = lines[h.position.line as usize];
            let lsp_types::InlayHintLabel::String(unit) = &h.label else {
                panic!("label parts")
            };
            // The hint sits right after the only word after '=' (T2548:
            // or before unprintable bytes where the unit goes).
            let rest = line.split_once('=').unwrap().1;
            let words: Vec<&str> = rest.split_whitespace().collect();
            assert!(
                words.len() == 1 || (words.len() == 2 && words[1].chars().all(char::is_control)),
                "{}: {line}",
                path.display()
            );
            let value = rest.split_whitespace().next().unwrap();
            assert!(
                line[..h.position.character as usize].ends_with(value),
                "{line}"
            );
            // The hover names the same unit as the one AVL writes.
            let hover =
                run_parameter_hover(&t, Some(&path), Position::new(h.position.line, 2)).unwrap();
            let lsp_types::HoverContents::Markup(m) = hover.contents else {
                panic!("plain text")
            };
            assert!(
                m.value.contains(&format!("The line says no unit; AVL 3.52 writes `{unit}`"))
                    || m.value.contains(&format!(
                        "The line says unprintable bytes where the unit goes; AVL 3.52 writes `{unit}`"
                    )),
                "{}",
                m.value
            );
            total += 1;
        }
        // Every line the hover finds missing a unit gets a hint.
        let hinted: Vec<u32> = run_unit_hints(&t, Some(&path), all)
            .iter()
            .map(|h| h.position.line)
            .collect();
        for (row, _) in lines.iter().enumerate() {
            if let Some(h) = run_parameter_hover(&t, Some(&path), Position::new(row as u32, 2)) {
                let lsp_types::HoverContents::Markup(m) = h.contents else {
                    panic!("plain text")
                };
                let missing = m.value.contains("The line says no unit; AVL 3.52 writes `")
                    || m.value.contains(
                        "The line says unprintable bytes where the unit goes; AVL 3.52 writes `",
                    );
                assert_eq!(
                    missing,
                    hinted.contains(&(row as u32)),
                    "{} line {row}",
                    path.display()
                );
            }
        }
    }
    assert!(total > 0);
    // bd.run: X_cg, Y_cg and Z_cg in each of its cases get Lunit.
    let path = runs().join("bd.run");
    let t = read(&path);
    let hints = run_unit_hints(&t, Some(&path), all);
    let cases = t
        .lines()
        .filter(|l| l.trim_start().starts_with("Run case"))
        .count();
    assert_eq!(hints.len(), 3 * cases);
    for h in &hints {
        let line = t.lines().nth(h.position.line as usize).unwrap();
        assert!(
            ["X_cg", "Y_cg", "Z_cg"]
                .iter()
                .any(|n| line.trim_start().starts_with(n)),
            "{line}"
        );
        assert!(matches!(&h.label, lsp_types::InlayHintLabel::String(s) if s == "Lunit"));
    }
    // Only the hints inside the range.
    let first = hints[0].position;
    let one = lsp_types::Range::new(first, Position::new(first.line, first.character + 1));
    assert_eq!(run_unit_hints(&t, Some(&path), one).len(), 1);
    assert!(
        run_unit_hints(
            &t,
            Some(&path),
            lsp_types::Range::new(Position::new(0, 0), Position::new(1, 0))
        )
        .is_empty()
    );
}

/// T2509: a code action writes the missing unit in AVL's unit column.
#[test]
fn writing_a_missing_unit_on_every_sample() {
    use volar_lsp::run::{run_unit_hints, run_write_unit};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(u32::MAX, 0));
    let mut total = 0;
    for entry in std::fs::read_dir(runs()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&path);
        let hinted: Vec<u32> = run_unit_hints(&t, Some(&path), all)
            .iter()
            .map(|h| h.position.line)
            .collect();
        for row in 0..t.lines().count() as u32 {
            let action = run_write_unit(&t, &uri, Some(&path), row);
            assert_eq!(
                action.is_some(),
                hinted.contains(&row),
                "{} line {row}",
                path.display()
            );
            let Some(action) = action else { continue };
            let fixed = apply_edits(
                &t,
                &action.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri],
            );
            let (old, new) = (
                t.lines().nth(row as usize).unwrap(),
                fixed.lines().nth(row as usize).unwrap(),
            );
            // The unit starts where AVL's writer puts it; nothing else moves.
            let eq = old.find('=').unwrap();
            let unit = action
                .title
                .strip_prefix("Write the unit ")
                .unwrap()
                .strip_suffix(" as AVL 3.52 does")
                .unwrap();
            assert_eq!(&new[..eq + 16], &old[..eq + 16], "{old}");
            assert_eq!(new[eq + 16..].trim_end(), unit, "{new}");
            assert_eq!(new.len(), old.len().max(eq + 16 + unit.len()));
            // The other lines are untouched, and the line now has no hint.
            assert_eq!(fixed.lines().count(), t.lines().count());
            let one = lsp_types::Range::new(Position::new(row, 0), Position::new(row + 1, 0));
            assert!(run_unit_hints(&fixed, Some(&path), one).is_empty());
            assert!(run_write_unit(&fixed, &uri, Some(&path), row).is_none());
            total += 1;
        }
    }
    assert!(total > 0);
    // bd.run's X_cg: exactly AVL's writer layout.
    let path = runs().join("bd.run");
    let t = read(&path);
    let row = t
        .lines()
        .position(|l| l.trim_start().starts_with("X_cg"))
        .unwrap() as u32;
    let a = run_write_unit(&t, &uri, Some(&path), row).unwrap();
    assert_eq!(a.title, "Write the unit Lunit as AVL 3.52 does");
    let fixed = apply_edits(
        &t,
        &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri],
    );
    let new = fixed.lines().nth(row as usize).unwrap();
    assert_eq!(new, format!("{:<59}", " X_cg      =   3.40000     Lunit"));
}

/// T2511: one source action writes every missing unit.
#[test]
fn writing_all_missing_units_on_every_sample() {
    use volar_lsp::run::{run_unit_hints, run_write_all_units, run_write_unit};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(u32::MAX, 0));
    let mut files = 0;
    for entry in std::fs::read_dir(runs()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&path);
        let hints = run_unit_hints(&t, Some(&path), all);
        let Some(a) = run_write_all_units(&t, &uri, Some(&path)) else {
            assert!(hints.is_empty(), "{}", path.display());
            continue;
        };
        let n = hints.len();
        assert_eq!(
            a.title,
            format!(
                "Write all missing units as AVL 3.52 does ({n} line{})",
                if n == 1 { "" } else { "s" }
            )
        );
        assert_eq!(a.kind, Some(lsp_types::CodeActionKind::SOURCE));
        let fixed = apply_edits(
            &t,
            &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri],
        );
        // The same as applying each line's quick fix.
        let mut one_by_one = t.clone();
        for h in &hints {
            let fix = run_write_unit(&one_by_one, &uri, Some(&path), h.position.line).unwrap();
            one_by_one = apply_edits(&one_by_one, &fix.edit.unwrap().changes.unwrap()[&uri]);
        }
        assert_eq!(fixed, one_by_one, "{}", path.display());
        assert!(run_unit_hints(&fixed, Some(&path), all).is_empty());
        assert!(run_write_all_units(&fixed, &uri, Some(&path)).is_none());
        files += 1;
    }
    assert!(files > 0);
    let path = runs().join("bd.run");
    let t = read(&path);
    let cases = t
        .lines()
        .filter(|l| l.trim_start().starts_with("Run case"))
        .count();
    let a = run_write_all_units(&t, &uri, Some(&path)).unwrap();
    assert_eq!(
        a.title,
        format!(
            "Write all missing units as AVL 3.52 does ({} lines)",
            3 * cases
        )
    );
}

/// T2525: with a .mass file naming ft and slug, the parameter hover adds
/// the value in SI units.
#[test]
fn parameter_hover_in_si_units() {
    use volar_lsp::run::run_parameter_hover;
    let say = |t: &str, path: &std::path::Path, name: &str| -> String {
        let row = t
            .lines()
            .position(|l| !l.contains("->") && l.trim_start().starts_with(&format!("{name} ")))
            .unwrap() as u32;
        let h = run_parameter_hover(t, Some(path), Position::new(row, 2)).unwrap();
        let lsp_types::HoverContents::Markup(m) = h.contents else {
            panic!("plain text")
        };
        m.value
    };
    let si = |s: &str| -> String {
        s.split_once(" In SI units: ")
            .map_or(String::new(), |(_, v)| {
                v.split(". ")
                    .next()
                    .unwrap()
                    .trim_end_matches('.')
                    .to_string()
            })
    };
    let path = runs().join("plane.run");
    let t = read(&path);
    let (ft, slug): (f64, f64) = (0.3048, 0.45359237 * 9.80665 / 0.3048);
    assert_eq!(si(&say(&t, &path, "velocity")), "19.6717 m/s");
    assert!((64.5396 * ft - 19.6717).abs() < 5e-5);
    // slug/ft^3 = 515.379 kg/m^3.
    assert_eq!(si(&say(&t, &path, "density")), "0.30129 kg/m^3");
    assert!((0.5846e-3 * slug / ft.powi(3) - 0.30129).abs() < 5e-7);
    assert_eq!(
        si(&say(&t, &path, "grav.acc.")),
        format!("{} m/s^2", "9.80846")
    );
    // X_cg is in Lunit (1 ft here).
    assert_eq!(si(&say(&t, &path, "X_cg")), "0.00750722 m");
    assert_eq!(si(&say(&t, &path, "mass")), "2.5875 kg");
    assert_eq!(si(&say(&t, &path, "Ixx")), "1.83035 kg-m^2");
    // Unitless and angle parameters: nothing.
    assert_eq!(si(&say(&t, &path, "alpha")), "");
    assert_eq!(si(&say(&t, &path, "CDo")), "");
    // Every other sample names m, kg and s (or has no .mass): nothing.
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run")
            || p.file_name().unwrap() == "plane.run"
        {
            continue;
        }
        let t = read(&p);
        for row in 0..t.lines().count() as u32 {
            if let Some(h) = run_parameter_hover(&t, Some(&p), Position::new(row, 2)) {
                let lsp_types::HoverContents::Markup(m) = h.contents else {
                    panic!("plain text")
                };
                assert!(
                    !m.value.contains("In SI units"),
                    "{}: {}",
                    p.display(),
                    m.value
                );
            }
        }
    }
}

/// T2528: SI values at the end of plane.run's parameter lines, matching
/// the hover's; none on the other samples.
#[test]
fn si_hints_match_the_hover() {
    use volar_lsp::run::{run_parameter_hover, run_si_hints};
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(u32::MAX, 0));
    let path = runs().join("plane.run");
    let t = read(&path);
    let hints = run_si_hints(&t, Some(&path), all);
    let lines: Vec<&str> = t.lines().collect();
    let mut names = Vec::new();
    for h in &hints {
        let line = lines[h.position.line as usize];
        assert_eq!(h.position.character as usize, line.trim_end().len());
        let lsp_types::InlayHintLabel::String(label) = &h.label else {
            panic!("label parts")
        };
        let hover =
            run_parameter_hover(&t, Some(&path), Position::new(h.position.line, 2)).unwrap();
        let lsp_types::HoverContents::Markup(m) = hover.contents else {
            panic!("plain text")
        };
        let said = label.strip_prefix("= ").unwrap();
        assert!(
            m.value.contains(&format!(" In SI units: {said}.")),
            "{}",
            m.value
        );
        if names.len() < 11 {
            names.push(line.split('=').next().unwrap().trim().to_string());
        }
    }
    let cases = t
        .lines()
        .filter(|l| l.trim_start().starts_with("Run case"))
        .count();
    // velocity, density, grav.acc., turn_rad., X_cg, Y_cg, Z_cg, mass and
    // the six inertias: 14 a case.
    assert_eq!(hints.len(), 14 * cases);
    assert_eq!(
        names,
        [
            "velocity",
            "density",
            "grav.acc.",
            "turn_rad.",
            "X_cg",
            "Y_cg",
            "Z_cg",
            "mass",
            "Ixx",
            "Iyy",
            "Izz"
        ]
    );
    let vel = hints
        .iter()
        .find(|h| {
            lines[h.position.line as usize]
                .trim_start()
                .starts_with("velocity")
        })
        .unwrap();
    assert!(matches!(&vel.label, lsp_types::InlayHintLabel::String(s) if s == "= 19.6717 m/s"));
    // Range filter.
    let one = lsp_types::Range::new(
        vel.position,
        Position::new(vel.position.line, vel.position.character + 1),
    );
    assert_eq!(run_si_hints(&t, Some(&path), one).len(), 1);
    // No .mass beside it, or m/kg/s names: none.
    assert!(run_si_hints(&t, None, all).is_empty());
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("run")
            || p.file_name().unwrap() == "plane.run"
        {
            continue;
        }
        assert!(
            run_si_hints(&read(&p), Some(&p), all).is_empty(),
            "{}",
            p.display()
        );
    }
}

/// T2539: a quick fix rewrites a unit AVL writes differently.
#[test]
fn rewriting_a_differing_unit() {
    use volar_lsp::run::{run_fix_unit, run_parameter_hover};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let note = |t: &str, path: &std::path::Path, row: u32| -> Option<String> {
        let h = run_parameter_hover(t, Some(path), Position::new(row, 2))?;
        let lsp_types::HoverContents::Markup(m) = h.contents else {
            panic!("plain text")
        };
        m.value
            .split_once(" The line says `")
            .map(|(_, r)| r.to_string())
    };
    for entry in std::fs::read_dir(runs()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&path);
        for row in 0..t.lines().count() as u32 {
            let said = note(&t, &path, row).filter(|r| !r.contains("AVL 3.52 writes none"));
            let fix = run_fix_unit(&t, &uri, Some(&path), row);
            assert_eq!(
                fix.is_some(),
                said.is_some(),
                "{} line {row}: {said:?}",
                path.display()
            );
            let Some(fix) = fix else { continue };
            let after = apply_edits(&t, &fix.edit.unwrap().changes.unwrap()[&uri]);
            assert!(note(&after, &path, row).is_none(), "{}", path.display());
        }
    }
    // A copy of bd.run with density in slug/ft^3 beside bd.mass (kg, m).
    let dir = std::env::temp_dir().join(format!("volar-t2539-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.avl", "bd.mass"] {
        std::fs::write(dir.join(f), read(&runs().join(f))).unwrap();
    }
    let path = dir.join("bd.run");
    let t = read(&runs().join("bd.run")).replacen("kg/m^3   ", "slug/ft^3", 1);
    std::fs::write(&path, &t).unwrap();
    let row = t.lines().position(|l| l.contains("slug/ft^3")).unwrap() as u32;
    let fix = run_fix_unit(&t, &uri, Some(&path), row).unwrap();
    assert_eq!(
        fix.title,
        "Write the unit kg/m^3 in place of slug/ft^3, as AVL 3.52 does"
    );
    let after = apply_edits(&t, &fix.edit.unwrap().changes.unwrap()[&uri]);
    let line = after.lines().nth(row as usize).unwrap();
    assert!(
        line.starts_with(" density   =   1.22500     kg/m^3"),
        "{line}"
    );
    // A matching unit, a missing unit, no .mass beside it for velocity's
    // unit (empty name), a constraint line: none.
    let velocity = t
        .lines()
        .position(|l| l.trim_start().starts_with("velocity"))
        .unwrap() as u32;
    assert!(run_fix_unit(&t, &uri, Some(&path), velocity).is_none());
    let xcg = t
        .lines()
        .position(|l| l.trim_start().starts_with("X_cg"))
        .unwrap() as u32;
    assert!(run_fix_unit(&t, &uri, Some(&path), xcg).is_none());
    let constraint = t.lines().position(|l| l.contains("->")).unwrap() as u32;
    assert!(run_fix_unit(&t, &uri, Some(&path), constraint).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2542: one source action writes AVL's unit on every line, missing or
/// differing; offered only when some unit differs.
#[test]
fn writing_avl_units_everywhere() {
    use volar_lsp::run::{run_fix_unit, run_unit_hints, run_write_avl_units, run_write_unit};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(u32::MAX, 0));
    // The samples: no differing unit, so no such action.
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) == Some("run") {
            let t = read(&p);
            let differing = (0..t.lines().count() as u32)
                .any(|r| run_fix_unit(&t, &uri, Some(&p), r).is_some());
            assert_eq!(
                run_write_avl_units(&t, &uri, Some(&p)).is_some(),
                differing,
                "{}",
                p.display()
            );
        }
    }
    let dir = std::env::temp_dir().join(format!("volar-t2542-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.avl", "bd.mass"] {
        std::fs::write(dir.join(f), read(&runs().join(f))).unwrap();
    }
    let path = dir.join("bd.run");
    // Two density units changed in a file whose X/Y/Z_cg lack units.
    let t = read(&runs().join("bd.run")).replace("kg/m^3   ", "slug/ft^3");
    std::fs::write(&path, &t).unwrap();
    let cases = t
        .lines()
        .filter(|l| l.trim_start().starts_with("Run case"))
        .count();
    let a = run_write_avl_units(&t, &uri, Some(&path)).unwrap();
    assert_eq!(
        a.title,
        format!("Write AVL 3.52's units everywhere ({} lines)", 4 * cases)
    );
    let after = apply_edits(
        &t,
        &a.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri],
    );
    // Same as each line's fix in turn; then nothing left to write.
    let mut each = t.clone();
    for row in 0..t.lines().count() as u32 {
        if let Some(f) = run_fix_unit(&each, &uri, Some(&path), row)
            .or_else(|| run_write_unit(&each, &uri, Some(&path), row))
        {
            each = apply_edits(&each, &f.edit.unwrap().changes.unwrap()[&uri]);
        }
    }
    assert_eq!(after, each);
    assert!(!after.contains("slug/ft^3"));
    assert!(run_unit_hints(&after, Some(&path), all).is_empty());
    assert!(run_write_avl_units(&after, &uri, Some(&path)).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2544: an information diagnostic on each differing unit, where the
/// T2539 quick fix applies; none on the samples.
#[test]
fn differing_units_are_listed() {
    use volar_lsp::run::{run_diagnostics, run_fix_unit};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let info = |t: &str, p: &std::path::Path| -> Vec<lsp_types::Diagnostic> {
        run_diagnostics(t, Some(p))
            .into_iter()
            .filter(|d| d.severity == Some(lsp_types::DiagnosticSeverity::INFORMATION))
            // Not T3855's, of the supra samples.
            .filter(|d| {
                !d.message
                    .ends_with("; AVL 3.52 uses the run case's until `MSET 0`")
            })
            .collect()
    };
    for entry in std::fs::read_dir(runs()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) == Some("run") {
            let t = read(&p);
            let rows: Vec<u32> = info(&t, &p).iter().map(|d| d.range.start.line).collect();
            // Without a .mass file beside it: none (AVL's default names
            // would mark every unit).
            let fixable: Vec<u32> = if p.with_extension("mass").exists() {
                (0..t.lines().count() as u32)
                    .filter(|&r| run_fix_unit(&t, &uri, Some(&p), r).is_some())
                    .collect()
            } else {
                Vec::new()
            };
            assert_eq!(rows, fixable, "{}", p.display());
        }
    }
    let dir = std::env::temp_dir().join(format!("volar-t2544-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.avl", "bd.mass"] {
        std::fs::write(dir.join(f), read(&runs().join(f))).unwrap();
    }
    let path = dir.join("bd.run");
    let t = read(&runs().join("bd.run")).replacen("kg/m^3   ", "slug/ft^3", 1);
    std::fs::write(&path, &t).unwrap();
    let d = info(&t, &path);
    assert_eq!(d.len(), 1);
    let row = t.lines().position(|l| l.contains("slug/ft^3")).unwrap() as u32;
    assert_eq!(
        d[0].range,
        lsp_types::Range::new(Position::new(row, 27), Position::new(row, 36))
    );
    assert_eq!(
        d[0].message,
        "density is in kg/m^3 with the .mass file beside it; the line says slug/ft^3"
    );
    assert_eq!(d[0].source.as_deref(), Some("volar"));
    std::fs::remove_file(dir.join("bd.mass")).unwrap();
    assert!(info(&t, &path).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2547: vanilla.run holds NUL bytes where a unit goes; the hover says
/// so in words.
#[test]
fn unprintable_units_in_words() {
    use volar_lsp::run::run_parameter_hover;
    let path = runs().join("vanilla.run");
    let t = read(&path);
    let row = t
        .lines()
        .position(|l| !l.contains("->") && l.trim_start().starts_with("alpha "))
        .unwrap() as u32;
    assert!(t.lines().nth(row as usize).unwrap().contains('\0'));
    let h = run_parameter_hover(&t, Some(&path), Position::new(row, 2)).unwrap();
    let lsp_types::HoverContents::Markup(m) = h.contents else {
        panic!("plain text")
    };
    assert!(
        m.value.contains(
            " The line says unprintable bytes where the unit goes; AVL 3.52 writes `deg`"
        ),
        "{}",
        m.value
    );
    assert!(!m.value.contains('\0'));
}

/// T2548: vanilla.run's NUL bytes where a unit goes get AVL's unit as a
/// hint, and the quick fix writes it over them.
#[test]
fn unprintable_units_get_hints() {
    use volar_lsp::run::{run_fix_unit, run_unit_hints, run_write_unit};
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let path = runs().join("vanilla.run");
    let t = read(&path);
    let row = t
        .lines()
        .position(|l| !l.contains("->") && l.trim_start().starts_with("alpha "))
        .unwrap() as u32;
    let one = lsp_types::Range::new(Position::new(row, 0), Position::new(row + 1, 0));
    let h = run_unit_hints(&t, Some(&path), one);
    assert_eq!(h.len(), 1);
    assert!(matches!(&h[0].label, lsp_types::InlayHintLabel::String(s) if s == "deg"));
    assert!(run_fix_unit(&t, &uri, Some(&path), row).is_none());
    let fix = run_write_unit(&t, &uri, Some(&path), row).unwrap();
    let after = apply_edits(&t, &fix.edit.unwrap().changes.unwrap()[&uri]);
    let line = after.lines().nth(row as usize).unwrap();
    assert!(!line.contains('\0'));
    assert_eq!(line.trim_end(), " alpha     =   8.24035     deg");
}

/// T2507: on every parameter line of every sample run file, a hint names
/// AVL's starting value exactly where the hover doesn't say that the value
/// is it, and the code action of T2504 can set it back.
#[test]
fn start_value_hints_match_the_hover_and_the_reset() {
    use volar_lsp::run::{run_parameter_hover, run_reset_parameter, run_start_value_hints};
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(u32::MAX, 0));
    let uri: lsp_types::Uri = "file:///r.run".parse().unwrap();
    let mut hinted = 0;
    let mut own = 0;
    for entry in std::fs::read_dir(runs()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let t = read(&path);
        let hints = run_start_value_hints(&t, &path, all);
        assert!(hints.is_sorted_by_key(|h| h.position.line));
        for (row, line) in t.lines().enumerate() {
            let at = format!("{} {}: {line}", path.display(), row + 1);
            let here: Vec<_> = hints
                .iter()
                .filter(|h| h.position.line as usize == row)
                .collect();
            let reset = run_reset_parameter(&t, &uri, &path, row as u32);
            assert_eq!(here.len(), usize::from(reset.is_some()), "{at}");
            let Some(h) = here.first() else {
                let says = run_parameter_hover(&t, Some(&path), Position::new(row as u32, 2));
                if says.is_some_and(|h| format!("{h:?}").contains("AVL 3.52 starts")) {
                    own += 1;
                }
                continue;
            };
            hinted += 1;
            assert_eq!(
                h.position.character as usize,
                line.trim_end().encode_utf16().count(),
                "{at}"
            );
            let lsp_types::InlayHintLabel::String(label) = &h.label else {
                panic!("label parts")
            };
            // The value the code action writes, to its six digits.
            let start: f64 = label.strip_prefix("start ").unwrap().parse().unwrap();
            let edits = reset.unwrap().edit.unwrap().changes.unwrap().into_values();
            let written: f64 = edits
                .flatten()
                .next()
                .unwrap()
                .new_text
                .trim()
                .parse()
                .unwrap();
            assert!(
                (start - written).abs() <= 1e-5 * written.abs(),
                "{at}: {start} {written}"
            );
            let says = run_parameter_hover(&t, Some(&path), Position::new(row as u32, 2)).unwrap();
            assert!(!format!("{says:?}").contains("AVL 3.52 starts"), "{at}");
        }
    }
    assert!(
        hinted > 50 && own > 50,
        "{hinted} hints, {own} at the start"
    );
}

#[test]
fn start_value_hints_say_where_the_value_is_from() {
    use volar_lsp::run::run_start_value_hints;
    let dir = std::env::temp_dir().join(format!("volar-start-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs().join("bd.avl"), dir.join("bd.avl")).unwrap();
    let path = dir.join("bd.run");
    let t = " alpha  ->  CL  =  0.7\n velocity  =  12.5  Lunit/Tunit\n alpha     =   0.00000\n \
             X_cg      =   3.60000     Lunit\n grav.acc. =   9.81\n mass      =   2.0\n velocity  =  abc\n \
             nothing   =   1.0\n";
    let all = lsp_types::Range::new(Position::new(0, 0), Position::new(u32::MAX, 0));
    let got: Vec<_> = run_start_value_hints(t, &path, all)
        .into_iter()
        .map(|h| {
            let (
                lsp_types::InlayHintLabel::String(l),
                Some(lsp_types::InlayHintTooltip::String(tip)),
            ) = (h.label, h.tooltip)
            else {
                panic!("not text")
            };
            (h.position.line, l, tip)
        })
        .collect();
    let want = [
        (1, "start 0", "AVL starts a new run case's velocity at 0."),
        (
            3,
            "start 3.4",
            "AVL starts a new run case's X_cg at 3.4 (the .avl file's Xref).",
        ),
        (
            4,
            "start 1",
            "AVL starts a new run case's grav.acc. at 1 (the .mass file's g, 1 without one).",
        ),
    ];
    assert_eq!(
        got,
        want.map(|(l, a, b)| (l, a.to_string(), b.to_string())),
        "not the constraint, a starting value, the mass, a word or an unknown name"
    );
    // Only the lines asked for.
    let one = lsp_types::Range::new(Position::new(3, 0), Position::new(4, 0));
    assert_eq!(run_start_value_hints(t, &path, one).len(), 1);
    // Without the .avl file its values have no hint, the others do.
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(run_start_value_hints(t, &path, all).len(), 2);
}

/// T3319: a run case that leaves out what the `.avl` file gives has an
/// information mark on its header line, in `volar check`'s words.
#[test]
fn what_a_case_leaves_out_is_marked() {
    let path = runs().join("bd.run");
    let t: String = read(&path)
        .split_inclusive('\n')
        .scan(0, |case, l| {
            *case += usize::from(l.contains("Run case"));
            Some((*case, l))
        })
        .filter(|(case, l)| !(*case == 2 && l.trim_start().starts_with("X_cg")))
        .map(|(_, l)| l)
        .collect();
    let d = volar_lsp::run::run_diagnostics(&t, Some(&path));
    assert_eq!(d.len(), 1, "{d:?}");
    let row = t
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("Run case"))
        .nth(1)
        .unwrap()
        .0;
    assert_eq!(d[0].range.start.line, row as u32);
    assert_eq!(
        d[0].severity,
        Some(lsp_types::DiagnosticSeverity::INFORMATION)
    );
    assert_eq!(
        d[0].message,
        "run case 2 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 3.4"
    );
}

/// T3842: a case with a mass and no density line has an information mark on
/// its header line, in `volar check`'s words.
#[test]
fn what_the_modes_lack_is_marked() {
    let path = runs().join("bd.run");
    let whole = read(&path);
    assert_eq!(volar_lsp::run::run_diagnostics(&whole, Some(&path)), []);
    let mut case = 0;
    let t: String = whole
        .split_inclusive('\n')
        .filter(|l| {
            case += usize::from(l.contains("Run case"));
            case != 2 || !l.trim_start().starts_with("density")
        })
        .collect();
    let row = (0..)
        .zip(t.lines())
        .filter(|(_, l)| l.contains("Run case"))
        .nth(1)
        .unwrap()
        .0;
    for text in [t.clone(), t.replace("\r\n", "\n").replace('\n', "\r\n")] {
        let d = volar_lsp::run::run_diagnostics(&text, Some(&path));
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].range.start.line, row);
        assert_eq!(
            d[0].severity,
            Some(lsp_types::DiagnosticSeverity::INFORMATION)
        );
        assert_eq!(
            d[0].message,
            "run case 2 has a mass or an inertia, but no density line, which `volar modes` needs \
             too; AVL 3.52 takes 0 there; bd.mass gives density, which AVL's `MSET 0` writes into \
             the run cases"
        );
    }
}

/// T3855: a run file whose masses are not the mass file's any more has an
/// information mark on its first case, in `volar check`'s words.
#[test]
fn masses_that_are_not_the_mass_files() {
    let marks = |name: &str, change: &dyn Fn(String) -> String| {
        let path = runs().join(format!("{name}.run"));
        let text = change(read(&path));
        let all = volar_lsp::run::run_diagnostics(&text, Some(&path));
        all.into_iter()
            .filter(|d| d.message.contains(".mass's"))
            .map(|d| (d.range.start.line, d.severity.unwrap(), d.message))
            .collect::<Vec<_>>()
    };
    let end = "; AVL 3.52 uses the run case's until `MSET 0`";
    let note = lsp_types::DiagnosticSeverity::INFORMATION;
    assert_eq!(marks("plane", &|t| t), []);
    assert_eq!(
        marks("plane", &|t| t.replace("0.177300", "0.187300")),
        [(
            2,
            note,
            format!("run case 1 has mass 0.1873, not plane.mass's 0.1773{end}")
        )]
    );
    let supra = marks("supra", &|t| t);
    assert_eq!(supra.len(), 1);
    assert!(
        supra[0]
            .2
            .starts_with("run case 1 has mass 1.2502, Ixx 0.474178, ")
    );
}

/// The text with the one insertion of `action`, and the action's title.
fn inserted(t: &str, action: lsp_types::CodeAction) -> (String, String) {
    let mut changes = action.edit.unwrap().changes.unwrap().into_values();
    let edits = changes.next().unwrap();
    assert_eq!((edits.len(), changes.next()), (1, None));
    let (at, new) = (edits[0].range.start, &edits[0].new_text);
    assert_eq!(edits[0].range.end, at);
    let lines = t.split_inclusive('\n').take(at.line as usize);
    let byte = lines.map(str::len).sum::<usize>() + at.character as usize;
    (format!("{}{new}{}", &t[..byte], &t[byte..]), action.title)
}

/// T3848: on every sample with a mass file, the quick fix gives a case that
/// has lost some of its lines the values AVL gave it after `MSET 0`
/// (tests/data/mset), exactly those of the mass file.
#[test]
fn a_case_gets_its_missing_masses_from_the_mass_file() {
    use volar_io::run::mass::{MassValues, put_mass};
    use volar_io::run::read::{RunTables, read_run_bytes};
    use volar_io::run::tables::Parameter as P;
    use volar_lsp::run::{run_diagnostics, run_fill_from_mass};
    let uri = "file:///x.run".parse().unwrap();
    let mut with_products = 0;
    let names = [
        "b737", "bd", "bd2", "bdc", "plane", "supergee", "supra", "supra0", "suprad",
    ];
    for name in names {
        let path = runs().join(format!("{name}.run"));
        let recorded = read(&runs().join(format!("../../../tests/data/mset/runs__{name}__0.run")));
        let recorded = recorded.replace("\r\n", "\n");
        let model = volar_io::avl::parse_avl(&read(&path.with_extension("avl"))).unwrap();
        let controls = model.control_name_bytes();
        let table = |t: &str| {
            let mut tables = RunTables::zeroed(controls.len());
            let names = volar_io::run::names::RunNames::new(&controls);
            let report = read_run_bytes(t.as_bytes(), &names, &mut tables);
            assert!(report.error.is_none() && report.warnings.is_empty(), "{t}");
            tables
        };
        let mass = volar_io::mass::read_mass_file(&path.with_extension("mass")).unwrap();
        let mut exact = RunTables::zeroed(0);
        put_mass(&mut exact, 1..=1, &MassValues::from_file(Some(&mass)));
        let exact = exact.parval[0];
        let avl = table(&recorded);
        // The parameters that stay, and those that the fix then writes.
        let products = [P::Ixy, P::Iyz, P::Izx].map(|p| (p, exact[p as usize] != 0.0));
        for (gone, products) in [
            (&[P::Density][..], false),
            (&[P::Mass, P::Gravity], false),
            (&[P::Iyy, P::Ixy, P::Iyz, P::Izx], true),
            (
                &[P::Density, P::Gravity, P::Mass, P::Ixx, P::Izz, P::Izx],
                false,
            ),
            // T3949: none of its own.
            (
                &[
                    P::Density,
                    P::Gravity,
                    P::Mass,
                    P::Ixx,
                    P::Iyy,
                    P::Izz,
                    P::Ixy,
                    P::Iyz,
                    P::Izx,
                ],
                true,
            ),
        ]
        .map(|(gone, all)| {
            let inertia = [P::Ixx, P::Iyy, P::Izz].iter().any(|p| gone.contains(p));
            let of = products
                .into_iter()
                .filter(|(p, there)| *there && gone.contains(p));
            let of: Vec<P> = of.map(|(p, _)| p).filter(|_| inertia).collect();
            with_products += usize::from(all && !of.is_empty());
            (gone, of)
        }) {
            let label = |p: &P| String::from_utf8_lossy(&p.name()).trim_end().to_string();
            let kept = |l: &&str| {
                let key = l.split('=').next().unwrap().trim();
                l.contains("->") || !gone.iter().any(|p| label(p) == key)
            };
            let cut: String = recorded.split_inclusive('\n').filter(kept).collect();
            for eol in ["\n", "\r\n"] {
                let cut = cut.replace('\n', eol);
                let row = cut.lines().position(|l| l.contains("Run case")).unwrap() as u32;
                let action = run_fill_from_mass(&cut, &uri, Some(&path), row).unwrap();
                let (fixed, title) = inserted(&cut, action);
                assert_eq!(fixed.matches('\n').count(), fixed.matches(eol).count());
                let mut order: Vec<P> = P::ALL.into_iter().filter(|p| gone.contains(p)).collect();
                order.retain(|p| !matches!(p, P::Ixy | P::Iyz | P::Izx) || products.contains(p));
                for p in &order {
                    assert!(title.contains(&label(p)), "{title}");
                }
                assert!(title.ends_with(&format!(" from {name}.mass")), "{title}");
                let mark = "`volar modes` needs";
                let before = run_diagnostics(&cut, Some(&path));
                assert!(
                    before
                        .iter()
                        .any(|d| d.range.start.line == row && d.message.contains(mark)),
                    "{name}: {before:?}"
                );
                let marks = run_diagnostics(&fixed, Some(&path));
                assert!(
                    marks
                        .iter()
                        .all(|d| d.range.start.line != row || !d.message.contains(mark)),
                    "{name}: {marks:?}"
                );
                assert!(run_fill_from_mass(&fixed, &uri, Some(&path), row).is_none());
                let got = table(&fixed);
                for p in P::ALL {
                    let (got, avl) = (got.parval[0][p as usize], avl.parval[0][p as usize]);
                    if order.contains(&p) {
                        assert_eq!(got, exact[p as usize], "{name} {p:?}");
                    }
                    // AVL writes six digits.
                    assert!(
                        (got - avl).abs() <= 5.001e-6 * avl.abs(),
                        "{name} {p:?}: {got} {avl}"
                    );
                }
                // The other cases stay as they are.
                assert_eq!(got.parval[1..got.nrun], table(&cut).parval[1..got.nrun]);
            }
        }
    }
    assert!(with_products > 0);
}

/// The text with every edit of `action`, and the action's title.
fn all_inserted(t: &str, action: lsp_types::CodeAction) -> (String, String) {
    let mut changes = action.edit.unwrap().changes.unwrap().into_values();
    let mut edits = changes.next().unwrap();
    assert_eq!(changes.next(), None);
    edits.sort_by_key(|e| std::cmp::Reverse((e.range.start, e.range.end)));
    let mut out = t.to_string();
    let mut last = t.len();
    for e in edits {
        let byte = |p: Position| {
            let lines = t.split_inclusive('\n').take(p.line as usize);
            lines.map(str::len).sum::<usize>() + p.character as usize
        };
        let (from, to) = (byte(e.range.start), byte(e.range.end));
        assert!(from <= to && to <= last, "overlapping edits");
        out.replace_range(from..to, &e.new_text);
        last = from;
    }
    (out, action.title)
}

/// T3956: where no case has the mass file's masses the fix of that mark gives
/// every case the twelve numbers it has after AVL's `MSET 0` (tests/data/mset),
/// unrounded, and changes those lines alone; no fix without the mark.
#[test]
fn old_masses_are_replaced_by_the_mass_files() {
    use volar_io::run::mass::{MSET_PARAMETERS, MassValues, put_mass};
    use volar_io::run::read::{RunTables, read_run_bytes};
    use volar_lsp::run::{run_diagnostics, run_take_masses};
    let uri = "file:///x.run".parse().unwrap();
    for name in ["supra", "supra0", "suprad"] {
        let path = runs().join(format!("{name}.run"));
        let recorded = read(&runs().join(format!("../../../tests/data/mset/runs__{name}__0.run")));
        let recorded = recorded.replace("\r\n", "\n");
        let model = volar_io::avl::parse_avl(&read(&path.with_extension("avl"))).unwrap();
        let controls = model.control_name_bytes();
        let table = |t: &str| {
            let mut tables = RunTables::zeroed(controls.len());
            let names = volar_io::run::names::RunNames::new(&controls);
            let report = read_run_bytes(t.as_bytes(), &names, &mut tables);
            assert!(report.error.is_none() && report.warnings.is_empty(), "{t}");
            tables
        };
        let mass = volar_io::mass::read_mass_file(&path.with_extension("mass")).unwrap();
        let whole = read(&path).replace("\r\n", "\n");
        // As it is, and with lines missing and a number without a unit.
        let thin: String = whole
            .split_inclusive('\n')
            .filter(|l| {
                !l.starts_with(" X_cg") && !l.starts_with(" Iyy") && !l.starts_with(" density")
            })
            .collect::<String>()
            .replace(" lb", "");
        assert_ne!(thin, whole);
        for (text, full) in [(whole, true), (thin, false)] {
            for eol in ["\n", "\r\n"] {
                let text = text.replace('\n', eol);
                let mark = |t: &str| {
                    let all = run_diagnostics(t, Some(&path)).into_iter();
                    let mut ours = all.filter(|d| d.message.contains(".mass's "));
                    ours.next().map(|d| d.range.start.line)
                };
                let row = mark(&text).unwrap();
                for other in (0..text.lines().count() as u32).filter(|r| *r != row) {
                    assert!(run_take_masses(&text, &uri, Some(&path), other).is_none());
                }
                let a = run_take_masses(&text, &uri, Some(&path), row).unwrap();
                let (fixed, title) = all_inserted(&text, a);
                assert_eq!(
                    title,
                    format!("Put the masses of {name}.mass in every run case, as MSET 0 does")
                );
                assert_eq!(mark(&fixed), None);
                assert!(run_take_masses(&fixed, &uri, Some(&path), row).is_none());
                assert_eq!(fixed.matches('\n').count(), fixed.matches(eol).count());
                // The tables are those after MSET 0, and AVL's file but for its digits.
                let (got, avl) = (table(&fixed), table(&recorded));
                let mut want = table(&text);
                let cases = want.nrun;
                put_mass(&mut want, 1..=cases, &MassValues::from_file(Some(&mass)));
                assert_eq!((got.nrun, &got.parval), (cases, &want.parval), "{name}");
                assert_eq!((&got.icon, &got.conval), (&want.icon, &want.conval));
                for (g, a) in got.parval[..cases].iter().zip(&avl.parval) {
                    for p in MSET_PARAMETERS {
                        let (g, a) = (g[p as usize], a[p as usize]);
                        assert!((g - a).abs() <= 5.001e-6 * a.abs(), "{name} {p:?}: {g} {a}");
                    }
                }
                if !full {
                    continue;
                }
                // Line by line: the twelve alone change, up to their unit.
                assert_eq!(fixed.lines().count(), text.lines().count());
                for (a, b) in text.lines().zip(fixed.lines()).filter(|(a, b)| a != b) {
                    let (key, old) = a.split_once('=').unwrap();
                    let (same, new) = b.split_once('=').unwrap();
                    assert_eq!(key, same);
                    let names = MSET_PARAMETERS.map(|p| p.name());
                    let named = |n: &[u8; 10]| n.trim_ascii_end() == key.trim().as_bytes();
                    assert!(names.iter().any(named), "{a}");
                    let unit = |s: &str| {
                        s.trim_start()
                            .split_once(' ')
                            .map(|u| u.1.trim().to_string())
                    };
                    assert_eq!(unit(old), unit(new), "{a} / {b}");
                }
            }
        }
    }
    for name in ["bd", "plane", "b737"] {
        let path = runs().join(format!("{name}.run"));
        let text = read(&path);
        for row in 0..text.lines().count() as u32 {
            assert!(run_take_masses(&text, &uri, Some(&path), row).is_none());
        }
    }
}

/// T3951: on the samples with several cases and a mass file the fix for every
/// case is the one-case fixes used in turn, and leaves the cases that lack
/// nothing alone; one case alone has no second fix.
#[test]
fn every_case_gets_its_missing_masses_at_once() {
    use volar_lsp::run::{run_fill_all_from_mass, run_fill_from_mass};
    let uri = "file:///x.run".parse().unwrap();
    for (name, count) in [("bd", 7), ("bd2", 7), ("bdc", 7), ("supra", 5)] {
        let path = runs().join(format!("{name}.run"));
        let whole = read(&path).replace("\r\n", "\n");
        // Case k without the lines of `gone(k)`.
        let without = |gone: &dyn Fn(usize) -> &'static [&'static str]| {
            let mut case = 0;
            let lines = whole.split_inclusive('\n').filter(|l| {
                case += usize::from(l.contains("Run case"));
                l.contains("->") || !gone(case).contains(&l.split('=').next().unwrap().trim())
            });
            lines.collect::<String>()
        };
        let all: &[&str] = &[
            "mass",
            "Ixx",
            "Iyy",
            "Izz",
            "Ixy",
            "Iyz",
            "Izx",
            "density",
            "grav.acc.",
        ];
        let light: &[&str] = &["density"];
        for (cut, lack) in [
            (without(&|_| all), count),
            // The first case lacks nothing, the others different lines.
            (
                without(&|k| match k {
                    1 => &[],
                    2 => &["density"],
                    _ => &["Iyy", "grav.acc."],
                }),
                count - 1,
            ),
            (without(&|k| if k == 2 { light } else { &[] }), 1),
            (whole.clone(), 0),
        ] {
            for eol in ["\n", "\r\n"] {
                let cut = cut.replace('\n', eol);
                let headers = |t: &str| {
                    let rows = (0..).zip(t.lines()).filter(|(_, l)| l.contains("Run case"));
                    rows.map(|(row, _)| row).collect::<Vec<u32>>()
                };
                // One after the other, from the last, so that the rows above stay.
                let (mut each, mut done) = (cut.clone(), Vec::new());
                for row in headers(&cut).into_iter().rev() {
                    if let Some(a) = run_fill_from_mass(&each, &uri, Some(&path), row) {
                        each = inserted(&each, a).0;
                        done.push(row);
                    }
                }
                assert_eq!(done.len(), lack, "{name}");
                for row in 0..cut.lines().count() as u32 {
                    let a = run_fill_all_from_mass(&cut, &uri, Some(&path), row);
                    assert_eq!(a.is_some(), lack > 1 && done.contains(&row), "{name} {row}");
                    let Some(a) = a else { continue };
                    let (fixed, title) = all_inserted(&cut, a);
                    assert_eq!(
                        title,
                        format!("Add what {lack} run cases lack for their modes from {name}.mass")
                    );
                    assert_eq!(fixed, each, "{name}");
                    assert_eq!(fixed.matches('\n').count(), fixed.matches(eol).count());
                }
                let left = volar_lsp::run::run_diagnostics(&each, Some(&path));
                assert!(
                    left.iter()
                        .all(|d| !d.message.contains("`volar modes` needs")),
                    "{left:?}"
                );
            }
        }
    }
}

/// T3954: the same of the lines that the `.avl` file's values stand in for.
#[test]
fn every_case_gets_what_it_leaves_out_at_once() {
    use volar_lsp::run::{run_fill_all_left_out, run_fill_left_out};
    let uri: lsp_types::Uri = "file:///x.run".parse().unwrap();
    for (name, count) in [("bd", 7_usize), ("vanilla", 5), ("supra", 5)] {
        let path = runs().join(format!("{name}.run"));
        let whole = read(&path).replace("\r\n", "\n");
        // All cases but the first `keep`, without the lines of the center of
        // gravity, and the last one without its Mach number too.
        for keep in 0..=count {
            let mut case = 0;
            let cut: String = whole
                .split_inclusive('\n')
                .filter(|l| {
                    case += usize::from(l.contains("Run case"));
                    let key = l.split('=').next().unwrap().trim();
                    let gone = key == "X_cg" || (key == "Mach" && case == count);
                    !gone || case <= keep || l.contains("->")
                })
                .collect();
            for eol in ["\n", "\r\n"] {
                let cut = cut.replace('\n', eol);
                let rows = (0..)
                    .zip(cut.lines())
                    .filter(|(_, l)| l.contains("Run case"));
                let rows: Vec<u32> = rows.map(|(row, _)| row).collect();
                let (mut each, mut done) = (cut.clone(), Vec::new());
                for &row in rows.iter().rev() {
                    if let Some(a) = run_fill_left_out(&each, &uri, Some(&path), row) {
                        each = inserted(&each, a).0;
                        done.push(row);
                    }
                }
                let lack = count - keep;
                assert_eq!(done.len(), lack, "{name} {keep}");
                for row in 0..cut.lines().count() as u32 {
                    let a = run_fill_all_left_out(&cut, &uri, Some(&path), row);
                    assert_eq!(a.is_some(), lack > 1 && done.contains(&row), "{name} {row}");
                    let Some(a) = a else { continue };
                    let (fixed, title) = all_inserted(&cut, a);
                    assert_eq!(
                        title,
                        format!("Add what {lack} run cases lack from the .avl file")
                    );
                    assert_eq!(fixed, each, "{name}");
                }
                assert!(run_fill_left_out(&each, &uri, Some(&path), rows[0]).is_none());
                assert!(run_fill_all_left_out(&each, &uri, Some(&path), rows[0]).is_none());
                assert!(run_fill_all_left_out(&cut, &uri, None, rows[0]).is_none());
            }
        }
    }
}

/// T3848: what the fix is not offered for, and its text.
#[test]
fn what_the_mass_file_cannot_give() {
    use volar_lsp::run::run_fill_from_mass;
    let dir = std::env::temp_dir().join(format!("volar-t3848-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (path, uri) = (dir.join("m.run"), "file:///m.run".parse().unwrap());
    let fix = |t: &str, row: u32| run_fill_from_mass(t, &uri, Some(&path), row);
    let avl =
        "t\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n1 1 4 1\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n";
    std::fs::write(dir.join("m.avl"), avl).unwrap();
    let t = " Run case  1:  a\n\n mass      =   2.00000\n Ixx       =   1.00000\n\n \
             Run case  2:  b\n\n velocity  =   30.0000\n Ixx       =   1.00000\n Iyy       =   1.00000\n \
             Izz       =   1.00000\n mass      =   1.00000\n density   =   1.00000\n";
    // No mass file, one that gives none of these (AVL's defaults of 1 for g
    // and rho are no values of it), and one without a mass.
    assert!(fix(t, 0).is_none());
    std::fs::write(dir.join("m.mass"), "Lunit = 1 m\n").unwrap();
    assert!(fix(t, 0).is_none());
    std::fs::write(dir.join("m.mass"), "Lunit = 1 m\ng = 9.81\nrho = 1.225\n").unwrap();
    assert_eq!(
        inserted(t, fix(t, 0).unwrap()).1,
        "Add density and grav.acc. from m.mass"
    );
    std::fs::write(dir.join("m.mass"), "1 0 0 0 1 1 1\n").unwrap();
    assert_eq!(
        inserted(t, fix(t, 0).unwrap()).1,
        "Add Iyy and Izz from m.mass"
    );
    let mass = "Lunit = 1 m\nMunit = 1 kg\nTunit = 1 s\ng = 9.81\nrho = 1.225\n3 0 0 0 0.5 0.25 0.75 0 0.125\n";
    std::fs::write(dir.join("m.mass"), mass).unwrap();
    // The speed stays missing; a product of inertia comes with a moment.
    let (fixed, title) = inserted(t, fix(t, 0).unwrap());
    assert_eq!(
        title,
        "Add density, grav.acc., Iyy, Izz and Izx from m.mass"
    );
    assert_eq!(
        fixed,
        t.replacen(
            "1.00000\n\n",
            "1.00000\n density   =         1.225 kg/m^3\n grav.acc. =          9.81 m/s^2\n \
             Iyy       =          0.25 kg-m^2\n Izz       =          0.75 kg-m^2\n \
             Izx       =        -0.125 kg-m^2\n\n",
            1
        )
    );
    let left = volar_lsp::run::run_diagnostics(&fixed, Some(&path));
    assert!(
        left.iter().any(|d| d.message.contains("no velocity line")),
        "{left:?}"
    );
    assert!(fix(&fixed, 0).is_none());
    // One value, on the second case's header alone.
    let (_, title) = inserted(t, fix(t, 5).unwrap());
    assert_eq!(title, "Add grav.acc. = 9.81 from m.mass");
    for row in [1, 2, 3, 4, 6, 99] {
        assert!(fix(t, row).is_none(), "{row}");
    }
    // Through the server, on the mark's line.
    let uri = volar_lsp::diagnostics::path_to_uri(&path).unwrap();
    let mut server = volar_lsp::Server::new();
    server.handle_notification(lsp_server::Notification::new(
        "textDocument/didOpen".to_string(),
        serde_json::json!({"textDocument":
            {"uri": uri, "languageId": "avl-run", "version": 1, "text": t}}),
    ));
    let at = Position::new(5, 0);
    let r = server.handle_request(lsp_server::Request::new(
        1.into(),
        "textDocument/codeAction".to_string(),
        serde_json::json!({"textDocument": {"uri": uri}, "range": lsp_types::Range::new(at, at),
            "context": {"diagnostics": []}}),
    ));
    let r = r.response_result.unwrap();
    let all = "Add what 2 run cases lack for their modes from m.mass";
    for title in [title.as_str(), all] {
        let titles = r.as_array().unwrap().iter().map(|a| &a["title"]);
        assert_eq!(titles.filter(|t| **t == title).count(), 1, "{r}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3320: the quick fix on that mark writes the missing lines where and as
/// AVL does, and the case then has the `.avl` file's values and no mark.
#[test]
fn what_a_case_leaves_out_is_filled_in() {
    use volar_lsp::run::{run_cases, run_diagnostics, run_fill_left_out};
    let dir = std::env::temp_dir().join(format!("volar-t3320-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let avl = |mach: &str, reference: &str, cdp: &str| {
        let text = format!(
            "t\n{mach}\n0 0 0\n1 1 1\n{reference}\n{cdp}\nSURFACE\nW\n1 1 4 1\n\
             SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n"
        );
        std::fs::write(dir.join("m.avl"), text).unwrap();
    };
    let (path, uri) = (dir.join("m.run"), "file:///m.run".parse().unwrap());
    // Nothing is told but (T3566) what these short cases need for a trim.
    let filled = |t: &str| {
        let marks = run_diagnostics(t, Some(&path));
        !marks.is_empty()
            && marks
                .iter()
                .all(|d| d.message.contains(" can't be trimmed: "))
    };
    // The text with the fix of `row`, and the fix's title.
    let fixed = |t: &str, row: u32| -> (String, String) {
        let a = run_fill_left_out(t, &uri, Some(&path), row).unwrap();
        let edits = a.edit.unwrap().changes.unwrap().remove(&uri).unwrap();
        assert_eq!(edits.len(), 1);
        let (at, new) = (edits[0].range.start, &edits[0].new_text);
        assert_eq!(edits[0].range.end, at);
        // The byte place of that position.
        let mut byte = 0;
        for l in t.split_inclusive('\n').take(at.line as usize) {
            byte += l.len();
        }
        byte += at.character as usize;
        (format!("{}{new}{}", &t[..byte], &t[byte..]), a.title)
    };
    let one = " Run case  1:  a\n\n alpha        ->  alpha       =   1.00000\n\n \
               velocity  =   30.0000\n\n Run case  2:  b\n X_cg      =   2.00000";
    avl("0", "0.08333333333333333 0 0", "");
    let (t, title) = fixed(one, 0);
    assert_eq!(title, "Add X_cg = 0.08333333333333333 from the .avl file");
    assert_eq!(
        t,
        one.replace(
            "30.0000\n",
            "30.0000\n X_cg      =0.08333333333333333 Lunit\n"
        )
    );
    assert!(filled(&t));
    // Only the marked case's header has it.
    for row in [1, 2, 4, 6, 7, 99] {
        assert!(
            run_fill_left_out(one, &uri, Some(&path), row).is_none(),
            "{row}"
        );
    }
    // Several, in AVL's columns: in a case with constraints alone, with a
    // blank line between, at the end of a file without a line break; with
    // CR LF line ends; in one with nothing but its header.
    avl("0.3", "0.05 0 -1.5", "0.02");
    let block = " CDo       =          0.02\n Mach      =           0.3\n \
                 X_cg      =          0.05 Lunit\n Z_cg      =          -1.5 Lunit";
    let alone = " Run case  1:  a\n\n alpha        ->  alpha       =   1.00000";
    let (t, title) = fixed(alone, 0);
    assert_eq!(title, "Add CDo, Mach, X_cg and Z_cg from the .avl file");
    assert_eq!(t, format!("{alone}\n\n{block}"));
    let crlf = format!("{alone}\n\n Run case  2:  b\n").replace('\n', "\r\n");
    let (first, _) = fixed(&crlf, 0);
    assert_eq!(
        first,
        format!("{alone}\n\n{block}\n\n Run case  2:  b\n").replace('\n', "\r\n")
    );
    let row = first.lines().position(|l| l.contains("case  2")).unwrap() as u32;
    let (both, _) = fixed(&first, row);
    assert_eq!(
        both,
        format!("{first}\n{block}\n")
            .replace("\r\n", "\n")
            .replace('\n', "\r\n")
    );
    assert!(filled(&both));
    let model = std::fs::read_to_string(dir.join("m.avl")).unwrap();
    let cases = run_cases(&dir.join("m.avl"), &model, Some(&both));
    for k in 0..2 {
        assert_eq!(cases["cases"][k]["xCg"], serde_json::json!(0.05), "{cases}");
    }
    // The lengths' unit is Lunit with a .mass file too, as AVL writes it.
    std::fs::write(
        dir.join("m.mass"),
        "Lunit = 0.3048 m\nMunit = 1 kg\nTunit = 1 s\n1 0 0 0 1 1 1\n",
    )
    .unwrap();
    assert_eq!(fixed(alone, 0).0, t);
    // No .avl file, no fix.
    std::fs::remove_file(dir.join("m.avl")).unwrap();
    assert!(run_fill_left_out(alone, &uri, Some(&path), 0).is_none());
    assert!(run_fill_left_out(alone, &uri, None, 0).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3572: the fix on a case that lacks constraint lines adds them, each
/// variable held at 0, in AVL's columns and order: for every choice of
/// vanilla's nine lines in its second case, with both line ends.
#[test]
fn the_constraint_lines_that_a_case_lacks_are_added() {
    use volar_lsp::run::{run_add_constraints, run_diagnostics};
    let path = runs().join("vanilla.run");
    let uri: lsp_types::Uri = "file:///vanilla.run".parse().unwrap();
    let whole = read(&path).replace("\r\n", "\n");
    let lines: Vec<&str> = whole.lines().collect();
    let header = |lines: &[&str], n: usize| {
        let mut at = (0..lines.len()).filter(|&k| lines[k].starts_with(" Run case"));
        at.nth(n).unwrap()
    };
    let first = header(&lines, 1) + 2;
    let own = &lines[first..first + 9];
    assert!(own.iter().all(|l| l.contains("->")) && !lines[first + 9].contains("->"));
    let names: Vec<&str> = own.iter().map(|l| l[..14].trim()).collect();
    assert_eq!(names[..3], ["alpha", "beta", "pb/2V"]);
    let zero = |name: &str| format!(" {name:<12} ->  {name:<12}=   0.00000");
    let asked = |text: &str, row: usize| run_add_constraints(text, &uri, Some(&path), row as u32);
    let fixed = |text: &str, row: usize| -> (String, String) {
        let a = asked(text, row).unwrap();
        let mut edits = a.edit.unwrap().changes.unwrap().remove(&uri).unwrap();
        // From the last to the first, so that no row moves.
        edits.sort_by_key(|e| std::cmp::Reverse(e.range.start.line));
        let mut out: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
        for e in &edits {
            assert_eq!(e.range.start, e.range.end);
            out[e.range.start.line as usize]
                .insert_str(e.range.start.character as usize, &e.new_text);
        }
        (out.concat(), a.title)
    };
    let trims = |text: &str| {
        let marks = run_diagnostics(text, Some(&path));
        !marks.iter().any(|d| d.message.contains("can't be trimmed"))
    };
    for eol in ["\n", "\r\n"] {
        for gone in 0..1_usize << 9 {
            let lacks = |k: usize| gone >> k & 1 == 1;
            let mut cut: Vec<&str> = lines[..first].to_vec();
            cut.extend((0..9).filter(|&k| !lacks(k)).map(|k| own[k]));
            cut.extend(&lines[first + 9..]);
            let row = header(&cut, 1);
            let text = cut.join(eol) + eol;
            if gone == 0 {
                assert!(asked(&text, row).is_none() && trims(&text));
                continue;
            }
            assert!(!trims(&text));
            let (new, title) = fixed(&text, row);
            let added: Vec<String> = (0..9)
                .filter(|&k| lacks(k))
                .map(|k| format!("{} = 0", names[k]))
                .collect();
            let listed = volar_io::run::read::listed(added.into_iter());
            assert_eq!(title, format!("Add {listed}"));
            let mut want: Vec<String> = lines[..first].iter().map(ToString::to_string).collect();
            want.extend((0..9).map(|k| {
                if lacks(k) {
                    zero(names[k])
                } else {
                    own[k].to_string()
                }
            }));
            want.extend(lines[first + 9..].iter().map(ToString::to_string));
            if gone == 511 {
                // Without any, they stand under the header, after a blank
                // line: the two that were there follow them.
                want.insert(first + 9, String::new());
            }
            assert_eq!(new, want.join(eol) + eol, "{gone:b}");
            assert!(trims(&new), "{gone:b}");
            assert!(asked(&new, row).is_none(), "{gone:b}");
            // The other cases' headers have none.
            assert!(asked(&text, header(&cut, 0)).is_none());
            assert!(asked(&text, row + 1).is_none());
        }
    }
    // A line that AVL ignores is the thing to correct; two that hold the
    // same thing are no missing line; without a path nothing is known.
    let bad = whole.replacen(" rudder       ->", " ruder        ->", 1);
    let twice = whole.replacen("Cn yaw  mom", "Cl roll mom", 1);
    for text in [&bad, &twice] {
        assert!(!trims(text));
        assert!(asked(text, header(&lines, 0)).is_none());
    }
    let cut = whole.replacen(&format!("{}\n", lines[header(&lines, 0) + 2]), "", 1);
    assert!(asked(&cut, header(&lines, 0)).is_some());
    assert!(run_add_constraints(&cut, &uri, None, header(&lines, 0) as u32).is_none());
}

/// T3572: a control's name of more than 12 characters is written as AVL
/// writes it; one that an earlier name contains, which AVL would read as
/// that one's, gets no fix.
#[test]
fn added_lines_name_the_controls_as_avl_reads_them() {
    use volar_lsp::run::{run_add_constraints, run_diagnostics};
    let dir = std::env::temp_dir().join(format!("volar-add-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (path, uri) = (dir.join("m.run"), "file:///m.run".parse().unwrap());
    let model = |names: [&str; 2]| {
        let control = |n: &str| format!("CONTROL\n{n} 1 0.7 0 1 0 1\n");
        let both = names.map(control).concat();
        let text = format!(
            "t\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n1 0 2 0\n\
             SECTION\n0 0 0 1 0\n{both}SECTION\n0 1 0 1 0\n{both}"
        );
        std::fs::write(dir.join("m.avl"), text).unwrap();
    };
    let run = " Run case  1:  a\n";
    model(["long_elevator_1", "flap"]);
    let a = run_add_constraints(run, &uri, Some(&path), 0).unwrap();
    assert_eq!(
        a.title,
        "Add alpha = 0, beta = 0, pb/2V = 0, qc/2V = 0, rb/2V = 0, long_elevato = 0 and flap = 0"
    );
    let edits = a.edit.unwrap().changes.unwrap().remove(&uri).unwrap();
    let text = format!(" Run case  1:  a{}\n", edits[0].new_text);
    assert_eq!(
        text,
        " Run case  1:  a\n\n \
         alpha        ->  alpha       =   0.00000\n \
         beta         ->  beta        =   0.00000\n \
         pb/2V        ->  pb/2V       =   0.00000\n \
         qc/2V        ->  qc/2V       =   0.00000\n \
         rb/2V        ->  rb/2V       =   0.00000\n \
         long_elevato ->  long_elevato=   0.00000\n \
         flap         ->  flap        =   0.00000\n"
    );
    assert!(run_diagnostics(&text, Some(&path)).is_empty());
    model(["yawflap", "flap"]);
    assert!(run_add_constraints(run, &uri, Some(&path), 0).is_none());
    // T3573: `roll -> roll = 0` would hold the rolling moment at 0.
    model(["flap", "roll"]);
    let text = text.replace("long_elevato", "flap        ");
    let rows: Vec<&str> = text.lines().take(8).collect();
    let text = rows.join("\n") + "\n";
    let marks = run_diagnostics(&text, Some(&path));
    let [mark] = &marks[..] else {
        panic!("{marks:?}");
    };
    assert_eq!(
        mark.message,
        "run case 1 can't be trimmed: give control `roll` another name, as AVL takes a value for \
         it for `Cl roll mom`"
    );
    assert!(run_add_constraints(&text, &uri, Some(&path), 0).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}
