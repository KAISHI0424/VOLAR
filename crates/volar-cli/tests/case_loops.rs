//! T3743: the loops of docs/cli.md's "Run cases", which run a command of one
//! case at a time for several, in the shells that a system has: each file
//! equals the single case's run. (`volar stall` has no more than the setup in
//! common from case to case, 0.06 s of supra.avl's, so it takes no list.)

use std::path::Path;
use std::process::Command;

use volar_testdata::{doc_text, runs_dir, workspace_root};

/// The page's loop that starts with `start`.
fn page_loop(start: &str) -> String {
    let page = doc_text("docs/cli.md");
    let (_, words) = page.split_once("\n## Run cases\n\n").unwrap();
    let at = words.find(&format!("`{start}")).unwrap();
    words[at + 1..].split('`').next().unwrap().to_string()
}

/// A folder with supra and its run cases as `wing.avl`, its inner wing on the
/// polar stall.csv.
fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-{name}-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "fuseSupra.dat",
        "ag40d.dat",
        "ag41d.dat",
        "ag42d.dat",
        "ag43d.dat",
    ] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    for end in ["avl", "run", "mass"] {
        let from = runs_dir().join(format!("supra.{end}"));
        std::fs::copy(from, dir.join(format!("wing.{end}"))).unwrap();
    }
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    std::fs::copy(polar, dir.join("stall.csv")).unwrap();
    let sections = "Inner Wing, 1, stall.csv\nInner Wing, 2, stall.csv\n";
    std::fs::write(dir.join("wing.polars"), sections).unwrap();
    dir
}

/// The files of cases 1 to 3 that `program` with `args` writes in `dir`, which
/// is deleted; `None` where there is no such program.
fn written(dir: &Path, program: &str, args: &[&str]) -> Option<Vec<String>> {
    let volar = Path::new(env!("CARGO_BIN_EXE_volar"));
    let mut path = vec![volar.parent().unwrap().to_path_buf()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("PATH", std::env::join_paths(path).unwrap())
        .output()
        .ok()?;
    assert!(out.status.success(), "{program}: {out:?}");
    let read = |n: usize| std::fs::read_to_string(dir.join(format!("stall{n}.csv"))).unwrap();
    Some((1..=3).map(read).collect())
}

#[test]
fn each_shells_loop_is_the_single_cases() {
    let (sh, power_shell, cmd) = (
        page_loop("for n in"),
        page_loop("foreach"),
        page_loop("for %n"),
    );
    // The single cases, without a shell.
    let dir = folder("loop-single");
    let line = sh.split_once("do ").unwrap().1.split(';').next().unwrap();
    let mut single = Vec::new();
    for n in ["1", "2", "3"] {
        let line = line.replace("$n", n);
        let args: Vec<&str> = line.split(' ').skip(1).collect();
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        single.push(std::fs::read_to_string(dir.join(format!("stall{n}.csv"))).unwrap());
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(single[0] != single[1] && single[1] != single[2]);
    assert!(single.iter().all(|s| s.lines().count() == 22));

    let mut shells = Vec::new();
    for (program, args) in [
        ("sh", vec!["-c", &sh]),
        ("pwsh", vec!["-NoProfile", "-Command", &power_shell]),
        ("powershell", vec!["-NoProfile", "-Command", &power_shell]),
        ("cmd", vec!["/d", "/c", &cmd]),
    ] {
        let dir = folder("loop");
        if let Some(got) = written(&dir, program, &args) {
            assert_eq!(got, single, "{program}");
            shells.push(program);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
    if cfg!(windows) {
        assert!(shells.contains(&"powershell") && shells.contains(&"cmd"));
    } else {
        assert!(shells.contains(&"sh"), "{shells:?}");
    }
}
