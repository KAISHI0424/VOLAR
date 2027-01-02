//! T3573: what the commands say of a control that a run file can't name
//! (tests/data/names-in-names; what AVL does with it is compared in
//! volar-geom's misread_controls.rs).

use assert_cmd::Command;
use volar_testdata::{doc_blocks, workspace_root};

fn volar(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(workspace_root().join("tests/data/names-in-names"))
        .args(args)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

const WHY: &str = "AVL 3.52 takes the first of its names that has the text in it";
const OTHER: &str = "give control `flap` another name, as AVL takes its line for that of `yawflap`";

#[test]
fn check_names_the_controls_and_the_lines() {
    let (code, out, err) = volar(&["check", "wing.avl"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    // After the model's numbers, as AVL lists them.
    let lines: Vec<&str> = (out.lines())
        .skip_while(|l| !l.starts_with("wing.avl: loaded, "))
        .collect();
    assert_eq!(
        lines[1..7],
        [
            "wing.avl: note: control `flap` can't be set in a run file: AVL 3.52 takes its line \
             for that of `yawflap`, which has `flap` in it; another name avoids it"
                .to_string(),
            "wing.avl: note: control `roll` can't be given a value in a run file: AVL 3.52 takes \
             `roll -> roll` for one that holds `Cl roll mom`, which has `roll` in it; another \
             name avoids it"
                .to_string(),
            volar_cli::check::NOTES_LINE.to_string(),
            format!("wing.run:2: warning: run case 1 can't be trimmed: {OTHER}"),
            format!("wing.run:10: warning: `flap -> flap` is read as `yawflap -> yawflap`: {WHY}"),
            format!("wing.run:11: warning: `roll -> roll` is read as `roll -> Cl roll mom`: {WHY}"),
        ]
    );
    let (code, out, _) = volar(&["check", "--json", "wing.avl"]);
    assert_eq!(code, Some(0));
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        v["misread_controls"],
        serde_json::json!([
            {"control": "flap", "variable": "yawflap", "constraint": "yawflap", "splits_at": null},
            {"control": "roll", "variable": null, "constraint": "Cl roll mom", "splits_at": null},
        ])
    );
    assert!(v.get("idle_controls").is_none());
    let lines: Vec<u64> = (v["run"]["warnings"].as_array().unwrap().iter())
        .map(|w| w["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [2, 10, 11]);
}

/// Each command that reads the run file says it too, and why it stops.
#[test]
fn a_command_says_why_it_stops() {
    let (code, out, err) = volar(&["solve", "wing.avl"]);
    assert_ne!(code, Some(0));
    assert_eq!(out, "");
    for line in ["10: warning: `flap -> flap`", "11: warning: `roll -> roll`"] {
        assert!(
            err.contains(&format!("wing.run:{line} is read as ")),
            "{err}"
        );
    }
    assert!(
        err.contains(&format!("? control 2 has no constraint ({OTHER}); see ")),
        "{err}"
    );
    // The page it points to shows both lines as `volar check` prints them.
    let (_, out, _) = volar(&["check", "wing.avl"]);
    let read_as = out
        .split_inclusive('\n')
        .filter(|l| l.contains(" is read as "));
    let page = doc_blocks("docs/run-files.md", "text");
    assert_eq!(read_as.collect::<String>(), page[7]);
}

/// T3574: a name that splits its line, in the text and in JSON.
#[test]
fn a_name_that_splits_its_line() {
    let dir = std::env::temp_dir().join(format!("volar-splits-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wing = workspace_root().join("tests/data/names-in-names/wing.avl");
    let wing = std::fs::read_to_string(wing).unwrap();
    for (name, at) in [("a:b", ":"), ("a=b", "="), ("a->b", "->")] {
        let file = dir.join("one.avl");
        std::fs::write(&file, wing.replace("yawflap ", &format!("{name} "))).unwrap();
        let file = file.to_str().unwrap();
        let (code, out, _) = volar(&["check", file]);
        assert_eq!(code, Some(0));
        let want = format!(
            "{file}: note: control `{name}` can't be set in a run file: AVL 3.52 splits its line \
             at the `{at}`; another name avoids it"
        );
        assert!(out.lines().any(|l| l == want), "{out}");
        let (_, out, _) = volar(&["check", "--json", file]);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        // `flap` has no `yawflap` before it now.
        assert_eq!(
            v["misread_controls"],
            serde_json::json!([
                {"control": name, "variable": null, "constraint": null, "splits_at": at},
                {"control": "roll", "variable": null, "constraint": "Cl roll mom", "splits_at": null},
            ])
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3575: OPER's `S` writes such a file without a word, as AVL does; the
/// replay names its lines, once for each file as it was saved last.
#[test]
fn replay_names_a_saved_file_that_reads_back_otherwise() {
    let dir = std::env::temp_dir().join(format!("volar-saved-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = workspace_root().join("tests/data/names-in-names");
    for f in ["wing.avl", "wing.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let flap = |rest: &str| format!("`flap -> flap` is read as `yawflap -> yawflap`: {WHY}{rest}");
    let replay = |keys: &str, more: &[&str]| {
        std::fs::write(dir.join("k.keys"), keys).unwrap();
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["replay", "wing.avl", "k.keys"])
            .args(more)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{keys}");
        // T3580: first of the file beside the model, which every session
        // reads.
        let err = String::from_utf8(out.stderr).unwrap();
        let read = format!(
            "volar replay: note: wing.run: line 10: {}\n",
            flap(" (and line 11)")
        );
        let rest = err.strip_prefix(&read).unwrap_or_else(|| panic!("{err}"));
        (rest.to_string(), out.stdout)
    };
    // As it was read, `flap` has no constraint, and none after it.
    assert_eq!(replay("oper\ns\nsame.run\n\nquit\n", &[]).0, "");
    let first = flap("");
    let note = |file: &str, line: usize, rest: &str| {
        format!(
            "volar replay: note: {file} does not read back as it was saved: line {line}: \
             {first}{rest}\n"
        )
    };
    let one = "oper\nd2 d2 3\ns\none.run\n\nquit\n";
    assert_eq!(replay(one, &[]).0, note("one.run", 11, ""));
    let two = "oper\nd2 d2 3\nd3 d3 1\ns\ntwo.run\n\nquit\n";
    let (err, text) = replay(two, &[]);
    assert_eq!(err, note("two.run", 11, " (and line 12)"));
    // The menus' text is AVL's alone.
    assert!(!String::from_utf8_lossy(&text).contains("read back"));
    // `volar check` says the same of the same lines.
    std::fs::copy(dir.join("two.run"), dir.join("wing.run")).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["check", "wing.avl"])
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    for line in [
        format!("wing.run:11: warning: {first}\n"),
        "wing.run:12: warning: `roll -> roll` is read as".to_string(),
    ] {
        assert!(said.contains(&line), "{said}");
    }
    std::fs::copy(data.join("wing.run"), dir.join("wing.run")).unwrap();
    // Two cases, then files that are saved again otherwise or without them.
    let cases = "oper\nd2 d2 3\nd3 d3 1\n+\ns\ncases.run\n\nquit\n";
    let (err, _) = replay(cases, &[]);
    let block = 5 + 8 + 30;
    let (a, b) = (11 + block, 12 + block);
    assert_eq!(
        err,
        note("cases.run", 11, &format!(" (and lines 12, {a} and {b})"))
    );
    let again = "oper\nd2 d2 3\ns\nagain.run\nd2 a 0\ns\nagain.run\ny\n\nquit\n";
    let err = replay(again, &[]).0;
    // Held by alpha, the line is still the first control's.
    let held = "`flap -> alpha` is read as `yawflap -> alpha`";
    assert_eq!(err.matches("does not read back").count(), 1, "{err}");
    assert!(err.contains(held), "{err}");
    let bad = "oper\n+\nd2 d2 3\ns\ngood.run\n\nquit\n";
    assert_eq!(replay(bad, &[]).0, note("good.run", 11 + block, ""));
    std::fs::remove_file(dir.join("good.run")).unwrap();
    let good = "oper\n+\nd2 d2 3\ns\ngood.run\n-\ns\ngood.run\ny\n\nquit\n";
    assert_eq!(replay(good, &[]).0, "");
    // T3580: `F` and `CASE` read a file; the note is of what happened last.
    let named =
        |line: usize| format!("volar replay: note: two.run: line {line}: {first} (and line 12)\n");
    for keys in ["oper\nf\ntwo.run\n\nquit\n", "case two.run\n\nquit\n"] {
        assert_eq!(replay(keys, &[]).0, named(11), "{keys}");
    }
    let both = "oper\nd2 d2 3\nd3 d3 1\ns\ntwo.run\ny\nf\ntwo.run\n\nquit\n";
    assert_eq!(replay(both, &[]).0, named(11));
    // A file that is not there, one without such lines, and one that AVL
    // says something of itself.
    std::fs::write(
        dir.join("plain.run"),
        "\n Run case  1:  t\n\n alpha -> alpha = 1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("odd.run"),
        "\n Run case  1:  t\n\n tail -> tail = 1\n",
    )
    .unwrap();
    for f in ["none.run", "plain.run", "odd.run"] {
        let (err, text) = replay(&format!("oper\nf\n{f}\n\nquit\n"), &[]);
        assert_eq!(err, "", "{f}");
        let text = String::from_utf8_lossy(&text).into_owned();
        assert_eq!(
            text.contains("Ignoring unrecognized"),
            f == "odd.run",
            "{text}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
