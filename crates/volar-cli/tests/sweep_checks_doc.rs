//! T1941: docs/sweep.md's "Checks before the first solve" lists the
//! refusals `volar sweep --dry-run` makes before the model is built, in
//! order, each with the message a dry run prints for the sweep over
//! tests/data/sweepfile with one thing changed (`...` is the system's own
//! message, which differs between systems).

use assert_cmd::Command;
use std::path::PathBuf;
use volar_testdata::workspace_root;

const BASE: &str = "[sweep]\nmodel = \"sub.avl\"\nrun = \"sub.run\"\ncase = 1\n\n\
                    [[parameter]]\npath = \"alpha\"\nvalues = [-2, 0, 4]\n\n\
                    [output]\ncolumns = [\"CL\"]\n";

/// The documented messages, in order.
fn listed() -> Vec<String> {
    // Windows checks text files out with CRLF line ends.
    let page = volar_testdata::doc_text("docs/sweep.md");
    let at = page.find("\n### Checks before the first solve\n").unwrap();
    let section = &page[at + 1..];
    let section = &section[..section.find("\n## ").unwrap()];
    section
        .lines()
        .filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|l| {
            let start = l.find("``").unwrap() + 2;
            let end = l.rfind("``").unwrap();
            l[start..end].to_string()
        })
        .collect()
}

/// Gives the run cases of `dir`'s sub.run a speed, which the modes take (T3941).
fn with_speed(dir: &std::path::Path) {
    let run = std::fs::read_to_string(dir.join("sub.run")).unwrap();
    let fast = run.replace("velocity  =    0.00000", "velocity  =   20.00000");
    assert_ne!(fast, run);
    std::fs::write(dir.join("sub.run"), fast).unwrap();
}

/// A dry run's stderr for BASE changed by `edit`, in a fresh copy of the
/// sample folder (`mass` copies plane.mass beside it as sub.mass, [`with_speed`]).
fn refusal(tag: &str, text: &str, mass: bool) -> String {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "volar-checks-doc-{}-{tag}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(
            workspace_root().join("tests/data/sweepfile").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    if mass {
        std::fs::copy(
            volar_testdata::runs_dir().join("plane.mass"),
            dir.join("sub.mass"),
        )
        .unwrap();
        with_speed(&dir);
    }
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["sweep", "s.toml", "--dry-run"])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1), "{tag}");
    assert!(out.stdout.is_empty(), "{tag}");
    let e = String::from_utf8(out.stderr).unwrap();
    e.strip_prefix("volar sweep: ")
        .and_then(|e| e.strip_suffix('\n'))
        .unwrap_or_else(|| panic!("{tag}: {e}"))
        .to_string()
}

/// T2224: `volar check`'s refusal of the same file, after `volar check: `.
fn check_refusal(tag: &str, text: &str, mass: bool) -> String {
    let page = volar_testdata::doc_text("docs/sweep.md");
    assert!(page.contains("`volar check FILE.toml` (T2223,"));
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "volar-checks-doc-{}-c-{tag}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(
            workspace_root().join("tests/data/sweepfile").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    if mass {
        std::fs::copy(
            volar_testdata::runs_dir().join("plane.mass"),
            dir.join("sub.mass"),
        )
        .unwrap();
        with_speed(&dir);
    }
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["check", "s.toml"])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1), "{tag}");
    let e = String::from_utf8(out.stderr).unwrap();
    e.strip_prefix("volar check: ")
        .and_then(|e| e.strip_suffix('\n'))
        .unwrap_or_else(|| panic!("{tag}: {e}"))
        .to_string()
}

#[test]
fn the_listed_checks_give_their_messages_in_order() {
    let case = "case = 1\n";
    let cases = [
        ("parse", BASE.replace(case, "case = 1\nnope = 2\n"), false),
        (
            "max",
            BASE.replace(case, "case = 1\nmax_points = 2\n"),
            false,
        ),
        ("model", BASE.replace("sub.avl", "gone.avl"), false),
        (
            "mass",
            BASE.replace(case, "case = 1\nmass = \"gone.mass\"\n"),
            false,
        ),
        ("run", BASE.replace("sub.run", "gone.run"), false),
        (
            "polars",
            BASE.replace(case, "case = 1\npolars = \"gone.polars\"\n"),
            false,
        ),
        (
            "stall",
            BASE.replace("[\"CL\"]", "[\"CL\", \"stall_margin\"]"),
            false,
        ),
        (
            "levels",
            BASE.replace("[\"CL\"]", "[\"CL\", \"sp_level\"]"),
            true,
        ),
        (
            "derived",
            format!("{BASE}\n[[derived]]\npath = \"Cref\"\nexpr = \"1 / alpha\"\n"),
            false,
        ),
    ];
    let listed = listed();
    assert_eq!(listed.len(), cases.len(), "{listed:?}");
    for ((tag, text, mass), want) in cases.iter().zip(&listed) {
        let got = refusal(tag, text, *mass);
        // T2224: `volar check FILE.toml` refuses with the same message.
        assert_eq!(check_refusal(tag, text, *mass), got, "{tag}");
        match want.strip_suffix("...") {
            Some(prefix) => assert!(got.starts_with(prefix), "{tag}: {got:?} vs {want:?}"),
            None => assert_eq!(&got, want, "{tag}"),
        }
    }
    // Each later check only shows once the earlier ones pass: a file with
    // both a bad max_points and a dividing derived value names max_points.
    let both = format!(
        "{}\n[[derived]]\npath = \"Cref\"\nexpr = \"1 / alpha\"\n",
        BASE.replace(case, "case = 1\nmax_points = 2\n")
    );
    assert_eq!(refusal("both", &both, false), listed[1]);
}

/// T2222: the section's one warning is what a dry run of BASE with a Mach
/// parameter over 0.5 and 1.2 prints, and the dry run still succeeds.
#[test]
fn the_listed_mach_warning_is_exact() {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let at = page.find("\n### Checks before the first solve\n").unwrap();
    let section = &page[at..];
    let section = &section[..section.find("\n## ").unwrap()];
    let line = section
        .lines()
        .find(|l| l.starts_with("``warning: "))
        .expect("the warning line");
    let want = line.trim_matches('`');
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "volar-checks-doc-{}-mach",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(
            workspace_root().join("tests/data/sweepfile").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    let text = BASE.replace(
        "[output]",
        "[[parameter]]\npath = \"Mach\"\nvalues = [0.5, 1.2]\n\n[output]",
    );
    // Factorial: alpha slowest, so Mach 1.2 is every second point.
    let text = text.replace("values = [-2, 0, 4]", "values = [-2]");
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["sweep", "s.toml", "--dry-run"])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(0));
    let err = String::from_utf8(out.stderr).unwrap();
    let warned: Vec<&str> = err
        .lines()
        .filter_map(|l| l.strip_prefix("volar sweep: "))
        .filter(|l| l.starts_with("warning"))
        .collect();
    assert_eq!(warned, vec![want], "{err}");
}

/// T2367: the dropped-trim note docs/sweep.md shows is the one a dry run
/// of its example (run case 2 of tests/data/sweepfile, sweeping alpha)
/// prints on stderr, word for word.
#[test]
fn documented_dropped_trim_note_is_the_dry_run_s() {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let at = page.find("drops that trim").unwrap();
    let block = &page[at..];
    let start = block.find("```text\n").unwrap() + 8;
    let documented = block[start..start + block[start..].find("\n```").unwrap()].to_string();
    let data = workspace_root().join("tests/data/sweepfile");
    let dir = std::env::temp_dir().join(format!("volar-doc-trim-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["sub.avl", "sub.dat", "sub.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let sweep = "[sweep]\nmodel = \"sub.avl\"\nrun = \"sub.run\"\ncase = 2\n\n\
                 [[parameter]]\npath = \"alpha\"\nvalues = [0, 3]\n\n\
                 [output]\ncolumns = [\"CL\", \"Cm\"]\n";
    std::fs::write(dir.join("s.toml"), sweep).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["sweep", "s.toml", "--dry-run"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        stderr.lines().collect::<Vec<_>>(),
        [
            "volar sweep: 2 points; model sub.avl, mass none, run sub.run",
            documented.as_str()
        ]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2372: the dropped-trim paragraph names every place the note shows.
#[test]
fn dropped_trim_paragraph_names_every_output() {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let at = page.find("drops that trim").unwrap();
    let para = &page[at..];
    let para = para[..para.find("\n### ").unwrap()].replace('\n', " ");
    for name in [
        "`volar sweep --dry-run`",
        "`dropped_trims`",
        "`--rerun-failed`",
        "`volar check FILE.toml`",
        "`volar check: note: ...`",
        "`volar.sweep_points`",
        "`volar.check_sweep`",
        "Problems view",
        "Sweeps view",
    ] {
        assert!(para.contains(name), "{name}");
    }
}
