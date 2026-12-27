//! T3322: the commands that fly a run case say on stderr, before the
//! answer, what that case leaves out of the `.avl` file's (T3319), in
//! `volar check`'s words: for the cases asked for alone, less what an option
//! gives, and not with `-q`.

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
    std::fs::copy(runs().join("bd.mass"), dir.join("bd.mass")).unwrap();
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
