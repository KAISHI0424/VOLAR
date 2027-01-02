//! T818: `volar check` reports the reference values `Sref Cref Bref` AVL
//! changes or keeps without a word (T366, `tests/data/refvalues`): a
//! warning for a value of zero or less (AVL's INPUT uses 1), an error
//! (exit code 1) for NaN or an infinite value, at the value's line and
//! column. Exact text for each of the six scenario files; nothing for
//! plane or any other sample.

use std::path::Path;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

fn check(dir: &Path, file: &str) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["check", file])
        .output()
        .unwrap()
}

/// The lines of `volar check` that name a reference value.
fn reference_lines(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|l| {
            ["Sref is", "Cref is", "Bref is"]
                .iter()
                .any(|k| l.contains(k))
        })
        .collect()
}

#[test]
fn each_scenario_file() {
    let dir = workspace_root().join("tests/data/refvalues");
    let fin =
        "not a finite number; AVL keeps it and its results are NaN (VOLAR's solver refuses it)";
    let pos = "not positive; AVL uses 1 instead";
    for (file, code, want) in [
        (
            "plane-sref0.avl",
            0,
            vec![format!("plane-sref0.avl:10:1: warning: Sref is 0, {pos}")],
        ),
        (
            "plane-cref0.avl",
            0,
            vec![format!("plane-cref0.avl:10:10: warning: Cref is 0, {pos}")],
        ),
        (
            "plane-bref0.avl",
            0,
            vec![format!("plane-bref0.avl:10:18: warning: Bref is 0, {pos}")],
        ),
        (
            "plane-negative.avl",
            0,
            vec![
                format!("plane-negative.avl:10:1: warning: Sref is -12, {pos}"),
                format!("plane-negative.avl:10:11: warning: Cref is -1, {pos}"),
                format!("plane-negative.avl:10:20: warning: Bref is -15, {pos}"),
            ],
        ),
        (
            "plane-sref-nan.avl",
            1,
            vec![format!(
                "plane-sref-nan.avl:10:1: error: Sref is NaN, {fin}"
            )],
        ),
        (
            "plane-bref-inf.avl",
            1,
            vec![format!(
                "plane-bref-inf.avl:10:18: error: Bref is inf, {fin}"
            )],
        ),
    ] {
        let out = check(&dir, file);
        assert_eq!(out.status.code(), Some(code), "{file}");
        assert!(out.stderr.is_empty(), "{file}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(reference_lines(&stdout), want, "{file}");
        // They follow the summary line, and the rest is plane's report.
        let loaded =
            format!("{file}: loaded, 5 surfaces and 0 bodies (images included), 0 warnings\n");
        let after = &stdout[stdout.find(&loaded).unwrap() + loaded.len()..];
        // T2675: plane's note follows, which needs no reference value.
        let note = "note: the wake of WING passes 0.367 from STAB, inside its vortex cores \
             (radius up to 1.47), so the downwash there depends on the mesh; strips of WING no \
             wider than 0.18 or `CORE` 0 0.51 1 keep them apart\n";
        assert_eq!(
            after,
            format!(
                "{}\n{file}: {note}{}\n",
                want.join("\n"),
                volar_cli::check::NOTES_LINE
            ),
            "{file}"
        );
        // The column points at the value itself on line 10.
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        let line10 = text.lines().nth(9).unwrap();
        for w in &want {
            let col: usize = w.split(':').nth(2).unwrap().parse().unwrap();
            let label = &w[w.find(": ").unwrap() + 2..];
            let value = label
                .split(" is ")
                .nth(1)
                .unwrap()
                .split(',')
                .next()
                .unwrap();
            let token = line10[col - 1..].split_whitespace().next().unwrap();
            assert_eq!(
                token.parse::<f64>().map(|x| x.to_string()).unwrap(),
                value,
                "{file}: {w}"
            );
        }
    }
}

#[test]
fn no_sample_gets_one() {
    let dir = runs_dir();
    let mut n = 0;
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|x| x != "avl") {
            continue;
        }
        let file = p.file_name().unwrap().to_str().unwrap().to_string();
        let out = check(&dir, &file);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(reference_lines(&stdout).is_empty(), "{file}");
        n += 1;
    }
    assert!(n >= 50, "{n}");
}

#[test]
fn commas_and_tabs_separate_values() {
    let dir = std::env::temp_dir().join(format!("volar-check-refs-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let plane = std::fs::read_to_string(runs_dir().join("plane.avl")).unwrap();
    let lines: Vec<&str> = plane.lines().collect();
    assert_eq!(lines[9].split_whitespace().count(), 3, "{}", lines[9]);
    for (row, want) in [
        ("12.0,0,15.0", "x.avl:10:6: warning: Cref is 0"),
        (
            "\t12.0\t1.0\t-1e300",
            "x.avl:10:11: warning: Bref is -1e300, not positive",
        ),
        ("  0 , 1 , 15", "x.avl:10:3: warning: Sref is 0"),
        (
            "1 -2.5e-7 1",
            "x.avl:10:3: warning: Cref is -2.5e-7, not positive",
        ),
    ] {
        let mut l = lines.clone();
        l[9] = row;
        std::fs::write(dir.join("x.avl"), l.join("\n") + "\n").unwrap();
        let out = check(&dir, "x.avl");
        let stdout = String::from_utf8(out.stdout).unwrap();
        let got = reference_lines(&stdout);
        assert_eq!(got.len(), 1, "{row:?}: {stdout}");
        assert!(got[0].starts_with(want), "{row:?}: {}", got[0]);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
