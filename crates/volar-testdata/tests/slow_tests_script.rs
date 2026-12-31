//! T2935: tools/slow_tests.py, which found why the Mac checks were slow
//! (T2934), on short logs in the forms GitHub's Mac and Windows jobs write.
//! Linux only, as the other tests that need python3.
#![cfg(target_os = "linux")]

use std::process::Command;
use volar_testdata::{doc_text, test_id, workspace_root};

/// A folder of its own, removed at the end.
struct Logs(std::path::PathBuf);

impl Logs {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("volar-slow-{name}-{}", test_id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn save(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path.to_str().unwrap().to_owned()
    }
}

impl Drop for Logs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The script's exit code, output and error output.
fn script(args: &[&str]) -> (i32, String, String) {
    let out = Command::new("python3")
        .arg(workspace_root().join("tools/slow_tests.py"))
        .args(args)
        .output()
        .expect("run python3");
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// One log line, `seconds` after 14:29:50.
fn at(seconds: f64, words: &str) -> String {
    let whole = seconds as u32;
    let (minutes, rest) = ((29 * 60 + 50 + whole) / 60, (29 * 60 + 50 + whole) % 60);
    let part = ((seconds - f64::from(whole)) * 1e7).round() as u32;
    let (hour, minute) = (14 + minutes / 60, minutes % 60);
    format!("2026-12-24T{hour:02}:{minute:02}:{rest:02}.{part:07}Z {words}\n")
}

const RUN: &str = "\u{1b}[1m\u{1b}[92m     Running\u{1b}[0m";
const DOC: &str = "\u{1b}[1m\u{1b}[92m   Doc-tests\u{1b}[0m";

/// A Mac job: a mark at the start of the file, a build before the tests,
/// a file's own output (with and without a time stamp), a crate that has a
/// file named like another's, and the steps after the tests.
fn mac() -> String {
    let file =
        |t, name: &str, dir: &str| at(t, &format!("{RUN} {name} (target/debug/build/{dir})"));
    [
        "\u{feff}".to_owned() + &at(0.0, "Current runner version: '2.338.2'"),
        at(
            0.5,
            "\u{1b}[1m\u{1b}[92m    Finished\u{1b}[0m `test` profile in 12m 37s",
        ),
        file(
            1.25,
            "unittests src/lib.rs",
            "volar-aero/3b5c/out/volar_aero-3b5c",
        ),
        at(54.25, "test result: ok. 104 passed; 0 failed"),
        file(
            54.25,
            "tests/bordered_lu.rs",
            "volar-aero/3076/out/bordered_lu-3076",
        ),
        "     Running a line of a test's own, without a stamp\n".to_owned(),
        at(60.0, "Running tests/nothing.rs in a test's own words"),
        file(
            323.75,
            "unittests src/lib.rs",
            "volar-io/70e3/out/volar_io-70e3",
        ),
        file(
            324.75,
            "tests/mac_only.rs",
            "volar-io/70e4/out/mac_only-70e4",
        ),
        at(330.75, &format!("{DOC} volar_io")),
        at(331.0, "test result: ok. 1 passed; 0 failed"),
        at(331.25, "Post job cleanup."),
        at(400.0, "[command]/opt/homebrew/bin/git version"),
    ]
    .concat()
}

/// The same job on Windows: back slashes, `.exe`, CR LF.
fn windows() -> String {
    let file = |t, name: &str, dir: &str| {
        at(
            t,
            &format!("{RUN} {name} (target\\debug\\build\\{dir}.exe)"),
        )
    };
    [
        file(
            0.0,
            "unittests src\\lib.rs",
            "volar-aero/7019\\out\\volar_aero-7019",
        ),
        file(
            6.625,
            "tests\\bordered_lu.rs",
            "volar-aero/b6ec\\out\\bordered_lu-b6ec",
        ),
        file(
            14.325,
            "unittests src\\lib.rs",
            "volar-io/55aa\\out\\volar_io-55aa",
        ),
        at(14.325, &format!("{DOC} volar_io")),
        at(15.325, "test result: ok. 1 passed; 0 failed"),
    ]
    .concat()
    .replace('\n', "\r\n")
}

#[test]
fn the_slowest_files_come_first() {
    let logs = Logs::new("table");
    let (a, b) = (
        logs.save("mac.log", &mac()),
        logs.save("win.log", &windows()),
    );
    let whole = "\
4 test files in both logs: 5.4 and 0.3 minutes
1 in one log only, left out

| Crate | Test file | First (s) | Second (s) | Times |
|-------|-----------|-----------|------------|-------|
| volar-aero | `tests/bordered_lu.rs` | 269.5 | 7.7 | 35.0 |
| volar-aero | `src/lib.rs` | 53.0 | 6.6 | 8.0 |
| volar-io | `src/lib.rs` | 1.0 | 0.0 | - |
| volar-io | `doc tests` | 0.5 | 1.0 | 0.5 |
";
    assert_eq!(
        script(&["compare", &a, &b]),
        (0, whole.into(), String::new())
    );
    // Fewer rows; the totals stay.
    let (code, two, _) = script(&["compare", &a, &b, "2"]);
    assert_eq!(code, 0);
    let expected: Vec<&str> = whole.lines().take(7).collect();
    assert_eq!(two.lines().collect::<Vec<_>>(), expected);
    // A log against itself: every file, each as long as itself.
    let (_, same, _) = script(&["compare", &a, &a]);
    assert!(same.starts_with("5 test files in both logs: 5.5 and 5.5 minutes\n\n"));
    assert_eq!(same.matches("| 1.0 |\n").count(), 5, "{same}");
}

#[test]
fn a_log_without_tests_and_wrong_arguments_are_refused() {
    let logs = Logs::new("refused");
    let good = logs.save("mac.log", &mac());
    let none = logs.save("none.log", &at(0.0, "cargo fmt --all -- --check"));
    let empty = logs.save("empty.log", "");
    for (a, b) in [(&good, &none), (&none, &good), (&good, &empty)] {
        let (code, out, err) = script(&["compare", a, b]);
        assert_eq!((code, out.as_str()), (1, ""));
        assert_eq!(
            err,
            "no test file in the log: is it a job that ran `cargo test`?\n"
        );
    }
    for log in [&none, &empty] {
        let (code, out, err) = script(&["slowest", log]);
        assert_eq!((code, out.as_str()), (1, ""));
        assert!(err.starts_with("no test file in the log"), "{err}");
    }
    let wrong: [&[&str]; 8] = [
        &[],
        &["compare", &good],
        &["compare", &good, &good, "0"],
        &["compare", &good, &good, "-3"],
        &["fastest", &good],
        &["slowest"],
        &["slowest", &good, "0"],
        &["slowest", &good, "ten"],
    ];
    for args in wrong {
        let (code, out, err) = script(args);
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
        assert!(err.contains("tools/slow_tests.py compare mac.log linux.log"));
    }
}

/// T3427: what `cargo test` writes, without GitHub's time stamps: a program
/// that fails, one that a crate has twice (its library's own tests), one with
/// a line like cargo's of its own, one whose end is missing, and a doc test.
const PLAIN: &str = "\
warning: something
     Running unittests src/lib.rs (target/debug/build/volar-aero/3b5c/out/volar_aero-3b5c)

running 2 tests
test a ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.25s

     Running tests/recipes.rs (target/debug/build/volar-cli/11/out/recipes-11)
Running tests/nothing.rs in a test's own words
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 118.04s

     Running tests/cut_short.rs (target/debug/build/volar-cli/12/out/cut_short-12)
     Running unittests src/main.rs (target/debug/build/volar-cli/13/out/volar-13)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests volar_aero
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.61s
";

#[test]
fn the_slowest_programs_of_one_log() {
    let logs = Logs::new("slowest");
    let plain = logs.save("tests.log", PLAIN);
    let whole = "\
4 test programs, 2.2 minutes. The slowest:

| Crate | Test file | Seconds |
|-------|-----------|---------|
| volar-cli | `tests/recipes.rs` | 118.0 |
| volar-aero | `src/lib.rs` | 12.2 |
| volar-aero | `doc tests` | 0.7 |
| volar-cli | `src/main.rs` | 0.0 |
";
    assert_eq!(
        script(&["slowest", &plain]),
        (0, whole.into(), String::new())
    );
    let (_, two, _) = script(&["slowest", &plain, "2"]);
    let expected: Vec<&str> = whole.lines().take(6).collect();
    assert_eq!(two.lines().collect::<Vec<_>>(), expected);
    // The same with GitHub's stamps and cargo's colours.
    let stamped: String = PLAIN
        .replace("     Running ", &format!("{RUN} "))
        .replace("   Doc-tests", DOC)
        .lines()
        .enumerate()
        .map(|(k, l)| at(k as f64, l))
        .collect();
    let stamped = logs.save("job.log", &stamped);
    assert_eq!(
        script(&["slowest", &stamped]),
        (0, whole.into(), String::new())
    );
}

/// T3725: a job that ran its test programs side by side, as
/// tools/run_tests_apart.py writes them: each program's own seconds, however
/// late its output came, and the documentation's tests after them.
#[test]
fn a_log_of_programs_side_by_side() {
    let logs = Logs::new("apart");
    let apart = [
        at(0.0, "Current runner version: '2.338.2'"),
        at(60.0, "== volar-cli/tests/recipes.rs: 59.5 s"),
        at(60.0, "running 11 tests"),
        at(
            60.0,
            "test result: ok. 11 passed; 0 failed; finished in 58.25s",
        ),
        at(60.5, "== volar-aero/src/lib.rs: 7.0 s"),
        at(
            60.5,
            "test result: ok. 9 passed; 0 failed; finished in 6.50s",
        ),
        at(60.5, "2 test programs, 0 failed"),
        at(61.0, &format!("{DOC} volar_aero")),
        at(63.5, "Post job cleanup."),
    ];
    let apart = logs.save("apart.log", &apart.concat());
    let plain = [
        at(
            0.0,
            "     Running unittests src/lib.rs (target/debug/build/volar-aero/1a/out/volar_aero-1a)",
        ),
        at(
            3.5,
            "     Running tests/recipes.rs (target/debug/build/volar-cli/2b/out/recipes-2b)",
        ),
        at(33.25, "   Doc-tests volar_aero"),
        at(34.25, "Post job cleanup."),
    ];
    let plain = logs.save("plain.log", &plain.concat());
    let whole = "\
3 test files in both logs: 1.1 and 0.6 minutes

| Crate | Test file | First (s) | Second (s) | Times |
|-------|-----------|-----------|------------|-------|
| volar-cli | `tests/recipes.rs` | 59.5 | 29.8 | 2.0 |
| volar-aero | `src/lib.rs` | 7.0 | 3.5 | 2.0 |
| volar-aero | `doc tests` | 2.5 | 1.0 | 2.5 |
";
    assert_eq!(
        script(&["compare", &apart, &plain]),
        (0, whole.into(), String::new())
    );
    let slowest = "\
2 test programs, 1.1 minutes. The slowest:

| Crate | Test file | Seconds |
|-------|-----------|---------|
| volar-cli | `tests/recipes.rs` | 58.2 |
| volar-aero | `src/lib.rs` | 6.5 |
";
    assert_eq!(
        script(&["slowest", &apart]),
        (0, slowest.into(), String::new())
    );
}

/// T3427: the Linux job keeps cargo's exit code through `tee`, and lists the
/// slowest tests also after a failure; the Mac runs them the same way, and Windows
/// the same tests, a program per processor at a time (T3728).
#[test]
fn the_linux_job_lists_them() {
    let ci = doc_text(".github/workflows/ci.yml");
    let (_, job) = ci.split_once("\n  check:\n").unwrap();
    let job = job.split("\n  musl:\n").next().unwrap();
    let steps: Vec<&str> = job.split("\n      - ").collect();
    let tests = "cargo test --workspace --no-fail-fast";
    let apart = "run: python3 tools/run_tests_apart.py --threads 2 --cargo --workspace";
    let one = |what: &str| {
        let found: Vec<&&str> = steps.iter().filter(|s| s.contains(what)).collect();
        assert_eq!(found.len(), 1, "{what}: {job}");
        *found[0]
    };
    // GitHub's `shell: bash` is `bash --noprofile --norc -eo pipefail`.
    let others = one(apart);
    assert!(others.starts_with("if: runner.os == 'Windows'\n        shell: bash\n"));
    assert!(others.lines().any(|l| l.trim() == apart));
    let mac = one("if: runner.os == 'macOS'");
    let mac = format!("{mac}\n");
    assert!(mac.starts_with(&format!("if: runner.os == 'macOS'\n        run: {tests}\n")));
    let linux = one("| tee ");
    assert!(linux.starts_with("if: runner.os == 'Linux'\n        shell: bash\n"));
    assert!(linux.contains(&format!("{tests} 2>&1 | tee \"$RUNNER_TEMP/tests.log\"")));
    let last = steps.last().unwrap();
    assert!(last.contains("if: ${{ !cancelled() && runner.os == 'Linux' }}"));
    assert!(last.contains(
        "tools/slow_tests.py slowest \"$RUNNER_TEMP/tests.log\" >> \"$GITHUB_STEP_SUMMARY\""
    ));
}
