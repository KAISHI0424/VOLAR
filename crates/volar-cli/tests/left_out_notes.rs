//! T3322: the commands that fly a run case say on stderr, before the
//! answer, what that case leaves out of the `.avl` file's (T3319), in
//! `volar check`'s words: for the cases asked for alone, less what an option
//! gives, and not with `-q`. T3323: so do the sweeps and `volar stall`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use volar_testdata::{AVL_VERSION, workspace_root};

fn runs() -> PathBuf {
    workspace_root().join(format!("reference/avl-{AVL_VERSION}/runs"))
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// bd in a folder of its own, its Mach number 0.1, with no `X_cg` line in
/// run cases 2 and 3 and no `Mach` line in case 3; the lines of the seven
/// headers.
fn folder(name: &str) -> (PathBuf, Vec<usize>) {
    let dir = std::env::temp_dir().join(format!(
        "volar-left-out-{name}-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.mass", "fuseBD.dat", "ag35.dat", "ag36.dat", "ag37.dat"] {
        std::fs::copy(runs().join(f), dir.join(f)).unwrap();
    }
    let read = |f: &str| {
        std::fs::read_to_string(runs().join(f))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let avl = read("bd.avl");
    assert!(avl.lines().nth(1).unwrap().contains("Mach"));
    let avl: Vec<&str> = avl
        .lines()
        .enumerate()
        .map(|(k, l)| if k == 1 { "0.1" } else { l })
        .collect();
    std::fs::write(dir.join("bd.avl"), avl.join("\n") + "\n").unwrap();
    let (mut case, mut kept) = (0, Vec::new());
    let run = read("bd.run");
    for l in run.lines() {
        case += usize::from(l.starts_with(" Run case"));
        let gone =
            matches!(case, 2 | 3) && l.starts_with(" X_cg") || case == 3 && l.starts_with(" Mach");
        if !gone {
            kept.push(l);
        }
    }
    std::fs::write(dir.join("bd.run"), kept.join("\n") + "\n").unwrap();
    let headers = (1..)
        .zip(&kept)
        .filter(|(_, l)| l.starts_with(" Run case"))
        .map(|(n, _)| n)
        .collect();
    (dir, headers)
}

#[test]
fn the_flown_case_says_what_it_leaves_out() {
    let (dir, headers) = folder("cases");
    let note = |case: usize, what: &str, values: &str| {
        format!(
            "bd.run:{}: note: run case {case} has no {what}; AVL 3.52 takes 0 there, not the \
             .avl file's {values}\n",
            headers[case - 1]
        )
    };
    let two = note(2, "X_cg line", "3.4");
    let three = note(3, "Mach and X_cg lines", "0.1 and 3.4");
    let notes = |args: &[&str]| -> String {
        let out = volar(&dir, args);
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stderr)
            .unwrap()
            .split_inclusive('\n')
            .filter(|l| l.contains(": note: run case"))
            .collect()
    };
    let every = format!("{two}{three}");
    for (args, want) in [
        (&["solve", "bd.avl"][..], ""),
        (&["solve", "bd.avl", "--case", "2"], &two),
        (&["solve", "bd.avl", "--case", "3", "--json"], &three),
        (&["solve", "bd.avl", "--case", "all"], &every),
        (&["solve", "bd.avl", "--case", "1,3"], &three),
        (&["solve", "bd.avl", "--case", "2", "-q"], ""),
        (
            &["solve", "bd.avl", "--case", "3", "--mach", "0"],
            &note(3, "X_cg line", "3.4"),
        ),
        (&["trim", "bd.avl", "--case", "2"], &two),
        (&["trim", "bd.avl", "--case", "2", "--cg", "3.4"], ""),
        (
            &["derivs", "bd.avl", "--case", "3", "--cg", "3.4"],
            &note(3, "Mach line", "0.1"),
        ),
        (&["modes", "bd.avl", "--case", "2", "--cg", "3.4"], ""),
        (&["modes", "bd.avl", "--case", "2"], &two),
        (
            &["locus", "bd.avl", "--case", "2", "--mass", "0.1:0.2:2"],
            &two,
        ),
        (
            &["locus", "bd.avl", "--case", "3", "--cg", "3.3:3.4:2"],
            &note(3, "Mach line", "0.1"),
        ),
        (
            &[
                "response",
                "bd.avl",
                "--case",
                "2",
                "--control",
                "elevator",
                "--step",
                "1",
            ],
            &two,
        ),
    ] {
        assert_eq!(notes(args), want, "{args:?}");
    }
    // `volar check --solve` has them once, with its report.
    let out = volar(&dir, &["check", "bd.avl", "--solve"]);
    assert_eq!(String::from_utf8(out.stderr).unwrap(), "");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains(&every), "{stdout}");
    assert_eq!(stdout.matches(": note: run case").count(), 2);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3323: `volar sweep`, its dry run and `volar check FILE.toml` say it of
/// the base run case, less what the sweep sets itself.
#[test]
fn a_sweep_s_base_case_says_what_it_leaves_out() {
    let (dir, headers) = folder("sweep");
    let note = |what: &str, values: &str| {
        format!(
            "bd.run:{}: note: run case 3 has no {what}; AVL 3.52 takes 0 there, not the .avl \
             file's {values}\n",
            headers[2]
        )
    };
    let both = note("Mach and X_cg lines", "0.1 and 3.4");
    for (case, path, values, want) in [
        (3, "alpha", "1, 2", both.as_str()),
        (3, "Mach", "0, 0.1", &note("X_cg line", "3.4")),
        (3, "X_cg", "3.3, 3.4", &note("Mach line", "0.1")),
        (1, "alpha", "1, 2", ""),
    ] {
        let text = format!(
            "[sweep]\nmodel = \"bd.avl\"\ncase = {case}\n\n[[parameter]]\npath = \
             \"{path}\"\nvalues = [{values}]\n\n[output]\ncolumns = [\"CL\"]\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        for args in [
            &["sweep", "s.toml"][..],
            &["sweep", "s.toml", "--dry-run"],
            &["check", "s.toml"],
        ] {
            let out = volar(&dir, args);
            let stderr = String::from_utf8(out.stderr).unwrap();
            assert!(out.status.success(), "{args:?}: {stderr}");
            let got: String = stderr
                .split_inclusive('\n')
                .filter(|l| l.contains(": note: run case"))
                .collect();
            assert_eq!(got, want, "{args:?} {path}");
        }
    }
    let out = volar(&dir, &["sweep", "s.toml", "--quiet", "--no-summary"]);
    assert_eq!(String::from_utf8(out.stderr).unwrap(), "");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3323: `volar stall`, less what `--mach` gives.
#[test]
fn a_stall_run_s_case_says_what_it_leaves_out() {
    let dir = std::env::temp_dir().join(format!(
        "volar-left-out-stall-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    for f in ["stall.polars", "stall.csv"] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    let read = |f: &str| {
        std::fs::read_to_string(runs().join(f))
            .unwrap()
            .replace("\r\n", "\n")
    };
    // The header's third line is the Mach number.
    let avl = read("test.avl").replacen(" 0.0    \n", " 0.1\n", 1);
    assert_eq!(avl.lines().nth(2), Some(" 0.1"));
    std::fs::write(dir.join("test.avl"), avl).unwrap();
    let run: String = read("test.run")
        .split_inclusive('\n')
        .filter(|l| !l.starts_with(" Mach") && !l.starts_with(" X_cg"))
        .collect();
    std::fs::write(dir.join("test.run"), run).unwrap();
    let note = |what: &str, values: &str| {
        format!(
            "test.run:3: note: run case 1 has no {what}; AVL 3.52 takes 0 there, not the .avl \
             file's {values}\n"
        )
    };
    let args = [
        "stall",
        "test.avl",
        "--polars",
        "stall.polars",
        "--alpha",
        "0:2:2",
    ];
    for (more, want) in [
        (&[][..], note("Mach and X_cg lines", "0.1 and 0.5")),
        (&["--mach", "0.1"], note("X_cg line", "0.5")),
        (&["-q"], String::new()),
    ] {
        let out = volar(&dir, &[&args[..], more].concat());
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.success(), "{more:?}: {stderr}");
        let got: String = stderr
            .split_inclusive('\n')
            .filter(|l| l.contains(": note: run case"))
            .collect();
        assert_eq!(got, want, "{more:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// None of the repository's sweep files gains a line.
#[test]
fn the_sweep_files_say_nothing() {
    let mut seen = 0;
    for dir in ["recipes", "sweepfile"] {
        let dir = workspace_root().join("tests/data").join(dir);
        for entry in std::fs::read_dir(&dir).unwrap() {
            let file = entry.unwrap().path();
            if file.extension().is_none_or(|e| e != "toml") {
                continue;
            }
            let name = file.file_name().unwrap().to_str().unwrap();
            let stderr = String::from_utf8(volar(&dir, &["check", name]).stderr).unwrap();
            assert!(!stderr.contains(": note: run case"), "{name}: {stderr}");
            seen += 1;
        }
    }
    assert_eq!(seen, 13);
}

/// None of AVL's samples gains a line.
#[test]
fn the_samples_say_nothing() {
    let mut seen = 0;
    for entry in std::fs::read_dir(runs()).unwrap() {
        let run = entry.unwrap().path();
        if run.extension().is_none_or(|e| e != "run") || !run.with_extension("avl").exists() {
            continue;
        }
        let avl = run.with_extension("avl");
        let name = avl.file_name().unwrap().to_str().unwrap();
        let out = volar(&runs(), &["solve", name]);
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(!stderr.contains(": note: run case"), "{stderr}");
        seen += 1;
    }
    assert!(seen >= 14, "{seen} samples");
}

/// T3939: the same commands name a run case whose center of gravity lies far
/// outside the airplane (T3938), in `volar check`'s words: for the cases asked
/// for alone, not where an option gives the place, and not with `-q`.
#[test]
fn the_flown_case_names_a_center_far_outside_the_airplane() {
    let dir = std::env::temp_dir().join(format!("volar-far-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.mass"] {
        std::fs::copy(runs().join(f), dir.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(runs().join("plane.run")).unwrap();
    let run = run.replace("\r\n", "\n");
    // A second case with its center at 24.63, the first's in inches or so.
    let second: String = (run.lines())
        .map(|l| match l.split('=').next().unwrap().trim() {
            "X_cg" => " X_cg = 24.63\n".into(),
            _ => l.replace("Run case  1", "Run case  2") + "\n",
        })
        .collect();
    let both = format!("{run}{second}");
    std::fs::write(dir.join("plane.run"), &both).unwrap();
    let header = both
        .lines()
        .position(|l| l.contains("Run case  2"))
        .unwrap()
        + 1;
    let want = format!(
        "plane.run:{header}: note: run case 2: X_cg 24.63 is far outside the airplane, which lies \
         between x = -0.25 and 6.3: is it in other units than the .avl file's?\n"
    );
    let notes = |args: &[&str]| -> String {
        let out = volar(&dir, args);
        let said = String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap();
        (said.split_inclusive('\n'))
            .filter(|l| l.contains("far outside"))
            .collect()
    };
    assert_eq!(notes(&["check", "plane.avl"]), want);
    let commands: [&[&str]; 7] = [
        &["solve", "plane.avl"],
        &["trim", "plane.avl"],
        &["derivs", "plane.avl"],
        &["modes", "plane.avl"],
        &["locus", "plane.avl", "--speed=20:30:2"],
        &["response", "plane.avl", "--control=elevator", "--step=1"],
        &["bode", "plane.avl", "--control=elevator"],
    ];
    for command in commands {
        let with = |more: &[&str]| notes(&[command, more].concat());
        assert_eq!(with(&["--case=2"]), want, "{command:?}");
        assert_eq!(with(&["--case=1"]), "", "{command:?}");
        assert_eq!(with(&["--case=2", "-q"]), "", "{command:?}");
    }
    assert_eq!(notes(&["modes", "plane.avl", "--case=all"]), want);
    for command in ["trim", "modes"] {
        let at = [command, "plane.avl", "--case=2", "--cg=0.1"];
        assert_eq!(notes(&at), "", "{command}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
