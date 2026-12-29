//! T629: `-` reads the input from standard input for `volar check` and
//! `volar mass`.
//!
//! - b737 (AFILE), bd (BFILE and AFILE) and vanilla (AFILE) checked from stdin
//!   in the sample folder give the file-path run's output, with `-` for the
//!   name, in every output mode.
//! - AFILE/BFILE paths are then relative to the current folder: from
//!   another folder that holds only the shape files, stdin gives the same.
//! - `volar mass -` gives the file-path run's summary (with `--avl` for the
//!   reference point, which stdin can't pair by name); without `--avl` it
//!   notes the 0 0 0 reference point.
//! - T3589: `volar fmt -` and `volar runcases -` do as with the file's path,
//!   for every sample; every other command says that it needs a file's name.
//! - Empty standard input is an exact error (exit 1), in text and JSON.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{doc_text, runs_dir};

fn volar(dir: &Path, args: &[&str], stdin: Option<Vec<u8>>) -> Output {
    let mut c = Command::cargo_bin("volar").unwrap();
    c.current_dir(dir).args(args);
    c.write_stdin(stdin.unwrap_or_default());
    c.output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `out`'s text with the file name `name` written as `-`, as the stdin run
/// names it. The file-path run's `.run` lines (T628) and `.mass` lines and
/// JSON `mass` object (T298) are dropped: stdin has no file name to pair a
/// `.run` or `.mass` file with.
fn as_stdin(s: &str, name: &str) -> String {
    let stem = name.strip_suffix(".avl").unwrap_or(name);
    let (run, mass) = (format!("{stem}.run:"), format!("{stem}.mass:"));
    let s: String = s
        .split_inclusive('\n')
        .filter(|l| !l.starts_with(&run) && !l.starts_with(&mass))
        .map(|l| match serde_json::from_str::<serde_json::Value>(l) {
            // `volar check`'s `mass` and `run` (T3321) objects, of the files
            // beside the model (`volar mass` has a `mass` number).
            Ok(serde_json::Value::Object(mut o))
                if ["mass", "run"]
                    .iter()
                    .any(|k| o.get(*k).is_some_and(serde_json::Value::is_object)) =>
            {
                o.retain(|k, v| !(v.is_object() && matches!(k.as_str(), "mass" | "run")));
                format!("{}\n", serde_json::Value::Object(o))
            }
            _ => l.to_string(),
        })
        .collect();
    s.replace(&format!("{name}:"), "-:")
        .replace(&format!("\"file\":\"{name}\""), "\"file\":\"-\"")
}

#[test]
fn check_from_stdin() {
    let dir = runs_dir();
    for name in ["b737.avl", "bd.avl", "vanilla.avl"] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        for extra in [
            &[][..],
            &["--json"][..],
            &["--controls", "--limits", "--names"][..],
            &["--json", "--controls", "--limits"][..],
        ] {
            let mut by_path = vec!["check"];
            by_path.extend_from_slice(extra);
            let mut by_stdin = by_path.clone();
            by_path.push(name);
            by_stdin.push("-");
            let want = volar(&dir, &by_path, None);
            let got = volar(&dir, &by_stdin, Some(bytes.clone()));
            assert_eq!(got.status.code(), Some(0), "{name} {extra:?}");
            assert_eq!(got.status.code(), want.status.code(), "{name} {extra:?}");
            assert_eq!(
                text(&got.stdout),
                as_stdin(&text(&want.stdout), name),
                "{name} {extra:?}"
            );
            assert_eq!(
                text(&got.stderr),
                as_stdin(&text(&want.stderr), name),
                "{name} {extra:?}"
            );
        }
    }
}

#[test]
fn shape_files_come_from_the_current_folder() {
    let scratch = std::env::temp_dir().join(format!("volar-stdin-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let dir = runs_dir();
    for (name, shapes) in [
        (
            "bd.avl",
            &["fuseBD.dat", "ag35.dat", "ag36.dat", "ag37.dat"][..],
        ),
        ("vanilla.avl", &["sd7037.dat"][..]),
    ] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        // Without the shape files the file reads differently.
        let empty = volar(&scratch, &["check", "-"], Some(bytes.clone()));
        let want = volar(&dir, &["check", name], None);
        assert_ne!(
            (text(&empty.stdout), text(&empty.stderr)),
            (text(&want.stdout), as_stdin(&text(&want.stderr), name)),
            "{name}"
        );
        for s in shapes {
            std::fs::copy(dir.join(s), scratch.join(s)).unwrap();
        }
        let got = volar(&scratch, &["check", "-"], Some(bytes));
        assert_eq!(got.status.code(), want.status.code(), "{name}");
        assert_eq!(
            text(&got.stdout),
            as_stdin(&text(&want.stdout), name),
            "{name}"
        );
        assert_eq!(
            text(&got.stderr),
            as_stdin(&text(&want.stderr), name),
            "{name}"
        );
    }
    std::fs::remove_dir_all(&scratch).unwrap();
}

#[test]
fn mass_from_stdin() {
    let dir = runs_dir();
    for stem in ["b737", "bd", "supra"] {
        let mass = format!("{stem}.mass");
        let avl = format!("{stem}.avl");
        let bytes = std::fs::read(dir.join(&mass)).unwrap();
        for json in [false, true] {
            let mut by_path = vec!["mass", mass.as_str()];
            let mut by_stdin = vec!["mass", "-", "--avl", avl.as_str()];
            if json {
                by_path.push("--json");
                by_stdin.push("--json");
            }
            let want = volar(&dir, &by_path, None);
            let got = volar(&dir, &by_stdin, Some(bytes.clone()));
            assert_eq!(got.status.code(), Some(0), "{stem} {json}");
            assert_eq!(
                text(&got.stdout),
                as_stdin(&text(&want.stdout), &mass),
                "{stem} {json}"
            );
            assert_eq!(
                text(&got.stderr),
                as_stdin(&text(&want.stderr), &mass),
                "{stem} {json}"
            );
        }
        // Without --avl: no pairing, a 0 0 0 reference point.
        let got = volar(&dir, &["mass", "-"], Some(bytes.clone()));
        let want = volar(&dir, &["mass", &mass, "--avl", "no-such.avl"], None);
        assert_eq!(got.status.code(), Some(0), "{stem}");
        assert!(
            text(&got.stderr).ends_with("-: note: no .avl file, so the reference point is 0 0 0\n"),
            "{stem}: {}",
            text(&got.stderr)
        );
        assert_eq!(want.status.code(), Some(1), "{stem}");
        let json = volar(&dir, &["mass", "-", "--json"], Some(bytes));
        assert!(text(&json.stdout).starts_with("{\"avl\":null,"), "{stem}");
    }
}

/// T3589: the samples whose names end in `ending`.
fn samples(ending: &str) -> Vec<String> {
    let names = std::fs::read_dir(runs_dir()).unwrap();
    let mut names: Vec<String> = names
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(ending))
        .collect();
    names.sort();
    assert!(names.len() > 5, "{names:?}");
    names
}

#[test]
fn fmt_from_stdin() {
    let dir = runs_dir();
    let mut formatted = 0;
    for name in samples(".avl") {
        let bytes = std::fs::read(dir.join(&name)).unwrap();
        for extra in [&[][..], &["--quiet"][..], &["--check"][..]] {
            let line = |file| [&["fmt"], extra, &[file]].concat();
            let want = volar(&dir, &line(&name), None);
            let got = volar(&dir, &line("-"), Some(bytes.clone()));
            assert_eq!(got.status.code(), want.status.code(), "{name} {extra:?}");
            assert!(got.stdout == want.stdout, "{name} {extra:?}");
            let named = text(&want.stderr).replace(&name, "-");
            assert_eq!(text(&got.stderr), named, "{name} {extra:?}");
            formatted += usize::from(!got.stdout.is_empty());
        }
    }
    assert!(formatted > 20, "{formatted}");
    // There is no file to rewrite.
    let out = volar(&dir, &["fmt", "--write", "-"], Some(b"x".to_vec()));
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert_eq!(
        text(&out.stderr),
        "volar fmt: --write needs a file, not standard input (-)\n"
    );
    assert!(!dir.join("-").exists() && !dir.join("-.bak").exists());
}

#[test]
fn runcases_from_stdin() {
    let dir = runs_dir();
    let mut listed = 0;
    for name in samples(".run") {
        let avl = name.replace(".run", ".avl");
        if !dir.join(&avl).is_file() {
            continue;
        }
        let bytes = std::fs::read(dir.join(&name)).unwrap();
        for extra in [&[][..], &["--json"][..], &["--needs-trim"][..]] {
            let line = |file| [&["runcases", "--avl", &avl], extra, &[file]].concat();
            let want = volar(&dir, &line(&name), None);
            let got = volar(&dir, &line("-"), Some(bytes.clone()));
            assert_eq!(got.status.code(), want.status.code(), "{name} {extra:?}");
            let named = |b: &[u8]| text(b).replace(&name, "-");
            assert_eq!(text(&got.stdout), named(&want.stdout), "{name} {extra:?}");
            assert_eq!(text(&got.stderr), named(&want.stderr), "{name} {extra:?}");
            listed += usize::from(got.status.success());
        }
    }
    assert!(listed > 10, "{listed}");
    let run = std::fs::read(dir.join("vanilla.run")).unwrap();
    let out = volar(&dir, &["runcases", "-"], Some(run.clone()));
    assert_eq!(out.status.code(), Some(1));
    let why = "standard input (-) needs --avl FILE, whose controls the run cases name";
    assert_eq!(text(&out.stderr), format!("volar runcases: {why}\n"));
    let out = volar(&dir, &["runcases", "--json", "-"], Some(run));
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stdout).contains(why) && out.stderr.is_empty());
}

/// Every command of `docs/cli.md` with a file argument either says that it
/// reads standard input, or refuses `-` for a file's name.
#[test]
fn the_other_commands_need_a_name() {
    let page = doc_text("docs/cli.md");
    let (mut read, mut refused) = (Vec::new(), 0);
    for section in page.split("\n## `volar ").skip(1) {
        let command = section.split('`').next().unwrap();
        let files: Vec<&str> = section
            .lines()
            .filter(|l| l.starts_with("| `<"))
            .filter(|l| {
                ["FILE", "A", "B", "FIRST", "SECOND"]
                    .iter()
                    .any(|n| l.starts_with(&format!("| `<{n}>`")))
            })
            .collect();
        if files.is_empty() {
            assert!(["airfoil", "completions"].contains(&command), "{command}");
            continue;
        }
        if files
            .iter()
            .any(|l| l.contains("- to read it from standard input"))
        {
            read.push(command);
            continue;
        }
        // The replay's file is the model; its keystrokes come from standard input.
        if command == "replay" {
            continue;
        }
        for k in 0..files.len() {
            let mut args = vec![command];
            args.extend((0..=k).map(|j| if j == k { "-" } else { "a" }));
            let out = volar(&runs_dir(), &args, Some(b"x".to_vec()));
            let err = text(&out.stderr);
            assert_eq!(out.status.code(), Some(2), "{args:?}: {err}");
            assert!(
                err.starts_with("error: invalid value '-' for '"),
                "{args:?}: {err}"
            );
            let why = ">': this needs a file's name (./- is a file named -); \
                       volar check, fmt, mass, replay and runcases read standard input\n";
            assert!(
                err.replace("...'", "'").replace("]'", ">'").contains(why),
                "{args:?}: {err}"
            );
            refused += 1;
        }
    }
    assert_eq!(read, ["check", "mass", "fmt", "runcases"]);
    assert_eq!(refused, 22);
}

/// T3590: every option of `docs/cli.md` that reads a file either says that
/// `-` is standard input, or refuses it for a file's name.
#[test]
fn the_options_that_read_a_file() {
    let page = doc_text("docs/cli.md");
    let (mut read, mut refused) = (Vec::new(), BTreeMap::new());
    for section in page.split("\n## `volar ").skip(1) {
        let command = section.split('`').next().unwrap();
        for row in section.lines().filter(|l| l.starts_with("| `-")) {
            let long = row.split('`').find(|w| w.starts_with("--")).unwrap();
            let reads = [
                "--run",
                "--mass",
                "--mass-file",
                "--polars",
                "--avl",
                "--points",
                "--state-from",
                "--summary",
                "--rerun-failed",
                "--failed-parameters",
            ];
            // `volar locus --mass` is a sweep of the mass; `--summary` alone is
            // a flag of other commands.
            if !reads.contains(&long)
                || !(row.contains("<FILE>") || row.contains("<CSV>") || row.contains("<AVL>"))
            {
                continue;
            }
            if row.contains("- reads ") || row.contains("- to read them from standard input") {
                read.push(format!("{command} {long}"));
                continue;
            }
            let out = volar(&runs_dir(), &[command, "a", long, "-"], Some(b"x".to_vec()));
            let err = text(&out.stderr);
            assert_eq!(out.status.code(), Some(2), "{command} {long}: {err}");
            let start = format!("error: invalid value '-' for '{long} <");
            assert!(err.starts_with(&start), "{command} {long}: {err}");
            let why = ">': this needs a file's name (./- is a file named -); ";
            assert!(err.contains(why), "{command} {long}: {err}");
            *refused.entry(long).or_insert(0) += 1;
        }
    }
    let sweep = ["summary", "rerun-failed", "failed-parameters"].map(|o| format!("sweep --{o}"));
    let others = [
        "derivs --state-from",
        "survey --points",
        "survey --state-from",
    ];
    let want: Vec<String> = others
        .iter()
        .map(ToString::to_string)
        .chain(sweep)
        .collect();
    assert_eq!(read, want);
    assert_eq!(refused.values().sum::<usize>(), 48, "{refused:?}");
}

/// T3590: the options that read standard input print what they print of the
/// same text in a file.
#[test]
fn options_from_stdin() {
    let dir = std::env::temp_dir().join(format!("volar-stdin-o-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.run", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    // Mach 1.5 is refused, so two of its four points fail.
    let sweep = "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n\n\
                 [[parameter]]\npath = \"Mach\"\nvalues = [0.1, 1.5]\n\n[output]\ncolumns = [\"CL\"]\n";
    std::fs::write(dir.join("a.toml"), sweep).unwrap();
    let words = |l: &'static str| l.split(' ').collect::<Vec<_>>();
    let made = |l: &'static str| volar(&dir, &words(l), None).stdout;
    let csv = made("sweep a.toml --quiet");
    let trimmed = made("trim plane.avl --json");
    let points = b"0 0 1\n0.5, 1, -2 ! above\n# none\n".to_vec();
    for (line, input) in [
        ("sweep --summary F", &csv),
        ("sweep --summary F --json", &csv),
        ("sweep --summary F --failed", &csv),
        ("sweep --summary F --best CL", &csv),
        ("sweep a.toml --rerun-failed F", &csv),
        ("sweep a.toml --failed-parameters F", &csv),
        ("derivs plane.avl --state-from F", &trimmed),
        (
            "survey plane.avl --line 0,0,1:1,0,1:3 --state-from F",
            &trimmed,
        ),
        ("survey plane.avl --points F", &points),
    ] {
        assert!(!input.is_empty(), "{line}");
        std::fs::write(dir.join("F"), input).unwrap();
        let args = words(line);
        let want = volar(&dir, &args, None);
        let dash: Vec<&str> = args
            .iter()
            .map(|a| if *a == "F" { "-" } else { a })
            .collect();
        let got = volar(&dir, &dash, Some(input.clone()));
        assert!(!want.stdout.is_empty(), "{line}: {}", text(&want.stderr));
        assert_eq!(got.status.code(), want.status.code(), "{line}");
        assert_eq!(text(&got.stdout), text(&want.stdout), "{line}");
        assert_eq!(text(&got.stderr), text(&want.stderr), "{line}");
        // Nothing to read.
        let none = volar(&dir, &dash, None);
        assert_eq!(none.status.code(), Some(1), "{line}");
        let why = "can't read -: standard input is empty\n";
        assert!(
            text(&none.stderr).ends_with(why),
            "{line}: {}",
            text(&none.stderr)
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn empty_stdin() {
    let dir = runs_dir();
    for (args, stdout, stderr) in [
        (
            &["check", "-"][..],
            "",
            "volar check: can't read -: standard input is empty\n",
        ),
        (
            &["check", "--json", "-"][..],
            "{\"error\":{\"column\":null,\"line\":null,\"message\":\"can't read -: standard input is empty\"},\"file\":\"-\",\"status\":\"error\"}",
            "",
        ),
        (
            &["mass", "-"][..],
            "",
            "volar mass: can't read -: standard input is empty\n",
        ),
        (
            &["fmt", "-"][..],
            "",
            "volar fmt: can't read -: standard input is empty\n",
        ),
        (
            &["runcases", "-", "--avl", "vanilla.avl"][..],
            "",
            "volar runcases: can't read -: standard input is empty\n",
        ),
    ] {
        let out = volar(&dir, args, None);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert_eq!(text(&out.stdout).trim_end(), stdout, "{args:?}");
        assert_eq!(text(&out.stderr), stderr, "{args:?}");
    }
    let out = volar(&dir, &["mass", "--json", "-"], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stdout).contains("\"can't read -: standard input is empty\""),
        "{}",
        text(&out.stdout)
    );
}
