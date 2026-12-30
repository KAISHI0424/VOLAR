//! T3023: tools/run_tests_apart.py, which runs the coverage job's test
//! programs side by side, on shell scripts in place of test programs. Linux
//! only, as the other tests that need python3.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;
use volar_testdata::{doc_text, test_id, workspace_root, write_program};

/// A folder with a crate per program: `(name, shell commands)`.
fn folder(name: &str, programs: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-apart-{}-{name}", test_id()));
    let mut messages = String::from("   Compiling something\nnot a message\n");
    for (test, commands) in programs {
        let home = dir.join(test);
        std::fs::create_dir_all(&home).unwrap();
        let program = home.join("program");
        write_program(&program, &format!("#!/bin/sh\n{commands}\n"));
        messages += &artifact(&home, "test", true, Some(&program));
        // Cargo names libraries and examples too: neither is a test.
        messages += &artifact(&home, "example", false, Some(&program));
        messages += &artifact(&home, "test", true, None);
    }
    messages += "{\"reason\":\"build-finished\",\"success\":true}\n";
    std::fs::write(dir.join("tests.json"), messages).unwrap();
    dir
}

fn artifact(home: &Path, kind: &str, test: bool, program: Option<&Path>) -> String {
    // A path here has no character that JSON would write otherwise.
    let program = program.map_or("null".into(), |p| format!("{p:?}"));
    format!(
        "{{\"reason\":\"compiler-artifact\",\"manifest_path\":{:?},\"target\":{{\
         \"kind\":[{kind:?}],\"name\":\"tool\",\"src_path\":{:?}}},\
         \"profile\":{{\"test\":{test}}},\"executable\":{program}}}\n",
        home.join("Cargo.toml"),
        home.join("tests/a.rs"),
    )
}

/// The script's exit code, output and error output.
fn script(args: &[&str]) -> (i32, String, String) {
    let out = Command::new("python3")
        .arg(workspace_root().join("tools/run_tests_apart.py"))
        .args(args)
        .env_remove("RUST_MIN_STACK")
        .env("VOLAR_APART", "kept")
        .output()
        .expect("run python3");
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn every_program_runs_as_cargo_runs_it() {
    let show = "echo $PWD $CARGO_MANIFEST_DIR; echo $RAYON_NUM_THREADS $RUST_TEST_THREADS \
                $RUST_MIN_STACK $VOLAR_APART; echo to stderr >&2";
    let dir = folder("runs", &[("one", show), ("two", show)]);
    let (code, out, err) = script(&[dir.join("tests.json").to_str().unwrap()]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.lines().count(), 2 * 4 + 1, "{out}");
    for name in ["one", "two"] {
        let home = dir.join(name);
        let home = home.display();
        // The stack is .cargo/config.toml's.
        let want = format!("{home} {home}\n1 1 33554432 kept\nto stderr\n");
        let (_, after) = out.split_once(&format!("== {name}/tests/a.rs: ")).unwrap();
        let (seconds, words) = after.split_once(" s\n").unwrap();
        assert!(seconds.parse::<f64>().unwrap() < 60.0);
        assert!(words.starts_with(&want), "{words}");
    }
    assert!(out.ends_with("2 test programs, 0 failed\n"), "{out}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3725: the solver's threads as asked for, and one test at a time all the
/// same. What a program writes comes with one kind of line end, and letters
/// that a Windows console lacks are UTF-8.
#[test]
fn the_solver_gets_the_threads_asked_for() {
    let show = "printf '%s %s\\r\\n' \"$RAYON_NUM_THREADS\" \"$RUST_TEST_THREADS\"; echo 'α ≈ 2°'";
    let dir = folder("threads", &[("one", show)]);
    let file = dir.join("tests.json");
    let out = Command::new("python3")
        .arg(workspace_root().join("tools/run_tests_apart.py"))
        .args(["--threads", "2", file.to_str().unwrap(), "1"])
        .env("PYTHONIOENCODING", "cp1252")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{text}");
    let after = text.split_once(" s\n").unwrap().1;
    assert_eq!(after, "2 1\nα ≈ 2°\n1 test programs, 0 failed\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3043: cargo gives the programs of tests/ their own crate's binaries in
/// CARGO_BIN_EXE_<name>, wherever its messages name them; a library's unit
/// tests and other crates' tests get none.
#[test]
fn the_tests_of_a_crate_find_its_binaries() {
    let show = "echo \"tool: ${CARGO_BIN_EXE_tool-none}\"";
    let dir = folder("bins", &[("one", show), ("two", show)]);
    let (one, two) = (dir.join("one"), dir.join("two"));
    let file = dir.join("tests.json");
    let (binary, unit) = (one.join("tool"), two.join("program"));
    let first = std::fs::read_to_string(&file).unwrap();
    let after = [
        artifact(&one, "bin", false, Some(&binary)),
        // A binary's own unit tests are a program of the kind "bin" too.
        artifact(&one, "bin", true, Some(&unit)),
        artifact(&one, "lib", true, Some(&unit)),
    ];
    std::fs::write(&file, first + &after.concat()).unwrap();
    let (code, out, err) = script(&[file.to_str().unwrap(), "1"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let got: Vec<&str> = out.lines().filter(|l| l.starts_with("tool: ")).collect();
    let want = format!("tool: {}", binary.display());
    let none = "tool: none";
    assert_eq!(got, [&want, none, none, none], "{out}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_failure_is_named_and_stops_nothing() {
    let dir = folder(
        "fails",
        &[
            ("bad", "echo it broke; exit 101"),
            ("good", "echo fine"),
            ("killed", "kill -6 $$"),
        ],
    );
    let messages = dir.join("tests.json");
    // One at a time, the order is cargo's.
    let (code, out, err) = script(&[messages.to_str().unwrap(), "1"]);
    assert_eq!(code, 1);
    assert_eq!(
        err,
        "bad/tests/a.rs (exit code 101)\nkilled/tests/a.rs (exit code -6)\n"
    );
    let at = |what: &str| out.find(what).unwrap_or_else(|| panic!("{what}: {out}"));
    assert!(at("== bad/") < at("it broke") && at("it broke") < at("== good/"));
    assert!(at("fine") < at("== killed/"));
    assert!(out.ends_with("3 test programs, 2 failed\n"), "{out}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3666: with `--cargo` it asks cargo for the programs itself, runs the
/// documentation's tests after them, and tells which of both failed; what
/// doesn't build ends it.
#[test]
fn it_builds_the_programs_itself() {
    let dir = folder("cargo", &[("good", "echo fine"), ("bad", "exit 3")]);
    let cargo = dir.join("bin/cargo");
    std::fs::create_dir_all(cargo.parent().unwrap()).unwrap();
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let ask = |args: &[&str], docs: i32, build: i32| {
        write_program(
            &cargo,
            &format!(
                "#!/bin/sh\necho \"$*\" >> '{0}/asked'\ncase \"$*\" in\n\
                 *--doc) echo documentation; exit {docs};;\nesac\ncat '{0}/tests.json'; exit {build}\n",
                dir.display()
            ),
        );
        let out = Command::new("python3")
            .arg(workspace_root().join("tools/run_tests_apart.py"))
            .arg("--cargo")
            .args(args)
            .env("PATH", &path)
            .env_remove("PYTHONUNBUFFERED")
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        let asked = std::fs::read_to_string(dir.join("asked")).unwrap();
        std::fs::remove_file(dir.join("asked")).unwrap();
        (
            out.status.code().unwrap(),
            text(out.stdout),
            text(out.stderr),
            asked,
        )
    };
    let args = ["--release", "-p", "good"];
    let build = "test --release -p good --no-run --message-format=json-render-diagnostics\n";
    let bad = "bad/tests/a.rs (exit code 3)\n";
    for (docs, want) in [
        (0, bad.to_string()),
        (101, format!("{bad}the documentation's tests\n")),
    ] {
        let (code, out, err, asked) = ask(&args, docs, 0);
        assert_eq!((code, err), (1, want));
        assert!(out.contains("fine\n"), "{out}");
        assert!(
            out.ends_with("2 test programs, 1 failed\ndocumentation\n"),
            "{out}"
        );
        assert_eq!(asked, format!("{build}test --release -p good --doc\n"));
    }
    assert_eq!(
        ask(&args, 0, 101),
        (101, String::new(), String::new(), build.to_string())
    );
    // T3729: with programs picked cargo leaves the documentation out.
    for picked in [
        "--lib",
        "--bins",
        "--bin a",
        "--examples",
        "--example a",
        "--tests",
        "--test a",
        "--test=a",
        "--benches",
        "--bench a",
        "--all-targets",
    ] {
        let args: Vec<&str> = picked.split(' ').chain(["-p", "good"]).collect();
        let (code, out, err, asked) = ask(&args, 101, 0);
        assert_eq!((code, err.as_str()), (1, bad), "{picked}");
        assert!(out.ends_with("2 test programs, 1 failed\n"), "{out}");
        assert_eq!(asked, build.replace("--release", picked));
    }
    // A package or a feature that is named so picks nothing.
    for args in [["-p", "test"], ["--features", "lib"]] {
        assert!(ask(&args, 0, 0).3.ends_with(" --doc\n"));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Each of two programs waits for the other's file: one after the other,
/// the first would never see it.
#[test]
fn programs_run_side_by_side() {
    let meet = |mine: &str, other: &str| {
        format!(
            "touch ../{mine}; i=0; while [ ! -e ../{other} ]; do sleep 0.05; i=$((i+1)); \
             [ $i -lt 600 ] || exit 1; done"
        )
    };
    let (a, b) = (meet("a", "b"), meet("b", "a"));
    let dir = folder("meet", &[("one", &a), ("two", &b)]);
    let (code, out, _) = script(&[dir.join("tests.json").to_str().unwrap(), "2"]);
    assert_eq!(code, 0, "{out}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bad_input_is_refused() {
    let dir = folder("none", &[("one", "true")]);
    let file = dir.join("empty.json");
    std::fs::write(&file, "{\"reason\":\"build-finished\"}\n").unwrap();
    let file = file.to_str().unwrap();
    let none = "no test program: are these the messages of `cargo test --no-run`?\n";
    assert_eq!(script(&[file]), (1, String::new(), none.into()));
    let usage = "usage: run_tests_apart.py [--threads N] MESSAGES.json [PROGRAMS]\n       \
                 run_tests_apart.py [--threads N] --cargo CARGO-TEST-ARGS...\n";
    for args in [
        vec![],
        vec![file, "0"],
        vec![file, "x"],
        vec![file, "-1"],
        vec![file, "2", "3"],
        vec!["--threads"],
        vec!["--threads", "2"],
        vec!["--threads", "0", file],
        vec!["--threads", "two", file],
        vec![file, "--threads", "2"],
        vec!["--cargo"],
        vec!["--cargo", "-p", "one", "--", "--ignored"],
    ] {
        assert_eq!(script(&args), (1, String::new(), usage.into()), "{args:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// The job builds first, then runs the programs with the script.
#[test]
fn the_job_uses_it() {
    let job = doc_text(".github/workflows/coverage.yml");
    let at = |what: &str| job.find(what).unwrap_or_else(|| panic!("{what}"));
    let build = at("cargo test --workspace --no-run --message-format=json > tests.json\n");
    let run = at("python3 tools/run_tests_apart.py tests.json ");
    assert!(at("cargo llvm-cov show-env") < build && build < run);
    assert!(run < at("cargo llvm-cov report"));
    // Without a gate, the programs that failed show as a warning with their
    // number, and in the log.
    let failed = &job[run..];
    assert!(failed.contains("2> failed.txt || {") && failed.contains("cat failed.txt\n"));
    assert!(failed.contains("::warning::$(wc -l < failed.txt) test programs failed"));
}
