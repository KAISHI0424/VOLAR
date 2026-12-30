//! T2645: docs/ci-mac-jobs.md names every Mac job of the workflows a pull
//! request can start, its shares follow from its counts, and its two
//! tables count the same jobs.

use volar_testdata::workspace_root;

fn read(path: &str) -> String {
    std::fs::read_to_string(workspace_root().join(path))
        .unwrap()
        .replace("\r\n", "\n")
}

/// The cells of the rows of the table whose header starts with `head`.
fn table(page: &str, head: &str) -> Vec<Vec<String>> {
    page.lines()
        .skip_while(|l| !l.starts_with(head))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|l| {
            l.trim_matches('|')
                .split(" | ")
                .map(|c| c.trim().to_string())
                .collect()
        })
        .collect()
}

#[test]
fn the_page_names_the_workflows_mac_jobs() {
    let page = read("docs/ci-mac-jobs.md");
    let rows = table(&page, "| Job | Workflow |");
    assert_eq!(rows.len(), 7);
    for r in &rows {
        let workflow = read(&format!(".github/workflows/{}", r[1].trim_matches('`')));
        // `name (target)`: the target is in the job's matrix.
        let (name, target) = r[0].trim_end_matches(')').split_once(" (").unwrap();
        assert!(
            workflow.contains(&format!("name: {name} (${{{{ matrix.")),
            "{r:?}"
        );
        assert!(workflow.contains(target), "{r:?}");
    }
    // No other workflow that a pull request starts has a Mac job.
    let mut with_mac = Vec::new();
    for e in std::fs::read_dir(workspace_root().join(".github/workflows")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        let text = read(&format!(".github/workflows/{name}"));
        if text.contains("\n  pull_request:") && text.contains("macos-latest") {
            with_mac.push(format!("`{name}`"));
        }
    }
    with_mac.sort();
    let mut named: Vec<String> = rows.iter().map(|r| r[1].clone()).collect();
    named.sort();
    named.dedup();
    assert_eq!(named, with_mac);
}

/// T3326: every pull request also runs the numbers' tests on an ARM processor,
/// as Apple's chips are, with the math library that a Mac's build has.
#[test]
fn pull_requests_run_on_an_arm_processor() {
    let page = read("docs/ci-mac-jobs.md");
    let text = read(".github/workflows/ci.yml");
    assert!(text.contains("\n  pull_request:\n"));
    let name = "test on ARM (musl libm)";
    assert!(page.contains(&format!("`{name}`")) && page.contains("`ubuntu-26.04-arm`"));
    let (_, job) = text.split_once(&format!("    name: {name}\n")).unwrap();
    let job = job.split("\n\n").next().unwrap();
    assert!(job.starts_with("    runs-on: ubuntu-26.04-arm\n"), "{job}");
    assert!(!job.contains("if:"), "{job}");
    assert!(job.contains("--target aarch64-unknown-linux-musl"), "{job}");
    let words: Vec<&str> = job.split_whitespace().collect();
    for krate in ["math", "io", "geom", "aero", "dyn", "cli", "lsp"] {
        let package = ["-p", &format!("volar-{krate}")];
        assert!(words.windows(2).any(|w| w == package), "{krate}: {job}");
    }
}

/// T2904: a pull request's Mac jobs ask for an Intel Mac and all others for
/// an Apple chip one, as the page says; a job that builds for one processor
/// runs what it built only on such a machine.
#[test]
fn pull_requests_run_on_intel_macs() {
    let page = read("docs/ci-mac-jobs.md");
    let machines = table(&page, "| Started by | Machine |");
    assert_eq!(machines.len(), 2);
    let names = |r: &[String], os: &str| r[1].starts_with(&format!("`{os}`"));
    assert!(names(&machines[0], "macos-15-intel") && machines[0][0] == "a pull request");
    assert!(names(&machines[1], "macos-latest"));
    let runs_on = "\n    runs-on: ${{ matrix.os == 'macos-latest' && \
        github.event_name == 'pull_request' && 'macos-15-intel' || matrix.os }}\n";
    let mut packages = 0;
    for file in [
        "ci.yml",
        "python.yml",
        "vscode.yml",
        "release-py.yml",
        "release.yml",
    ] {
        let text = read(&format!(".github/workflows/{file}"));
        assert_eq!(text.matches(runs_on).count(), 1, "{file}");
        assert!(!text.contains("runs-on: ${{ matrix.os }}"), "{file}");
        assert!(!text.contains("runs-on: macos"), "{file}");
        for line in text.lines().filter(|l| l.contains("target: ")) {
            let Some((_, target)) = line.split_once("target: ") else {
                continue;
            };
            let arch = match target.split_once('-').unwrap().0 {
                "x86_64" => "X64",
                "aarch64" => "ARM64",
                // A cargo or vsce argument.
                _ => continue,
            };
            assert!(line.ends_with(&format!(", arch: {arch} }}")), "{line}");
            packages += 1;
        }
        // The steps that run the program or the extension's tests.
        for step in ["npm test", "name: Smoke-test the binary"] {
            for (at, _) in text.match_indices(step) {
                let near = &text[at.saturating_sub(120)..(at + 80).min(text.len())];
                assert!(near.contains("if: matrix.arch == runner.arch"), "{near}");
            }
        }
    }
    assert_eq!(packages, 8);
}

#[test]
fn the_counts_agree() {
    let page = read("docs/ci-mac-jobs.md");
    let number = |s: &String| s.parse::<f64>().unwrap();
    let jobs = table(&page, "| Job | Workflow |");
    for r in &jobs {
        let (ran, dropped) = (number(&r[3]), number(&r[4]));
        let share = format!("{:.0}%", 100.0 * dropped / (ran + dropped));
        assert_eq!(r[5], share, "{r:?}");
    }
    let days = table(&page, "| Day | Ran |");
    assert_eq!(days.len(), 5);
    let sum = |rows: &[Vec<String>], k: usize| rows.iter().map(|r| number(&r[k])).sum::<f64>();
    let totals = (sum(&jobs, 3), sum(&jobs, 4));
    assert_eq!(totals, (sum(&days, 1), sum(&days, 2)));
    assert_eq!(totals, (389.0, 164.0));
    // T2898: the shares and the retries told in words.
    let since: Vec<Vec<String>> = days[3..].to_vec();
    let (ran, dropped) = (sum(&since, 1), sum(&since, 2));
    let (early, late) = (number(&days[0][2]), ran + dropped);
    let of = early + number(&days[0][1]);
    let words =
        format!("{early} of {of} jobs up to December 20, {dropped} of {late} since\nDecember 23");
    assert!(page.contains(&words), "{words}");
    let retried = sum(&table(&page, "| Retries | Jobs |"), 1);
    // Each retry but a job's last was dropped too.
    let again: f64 = table(&page, "| Retries | Jobs |")
        .iter()
        .map(|r| number(&r[0]) * number(&r[1]))
        .sum();
    assert!(page.contains("The other 73 dropped jobs"));
    assert!(again + 73.0 <= totals.1 && retried < again);
    // The queries are written down.
    for part in ["/runs?per_page=100", "/jobs?filter=all", "/annotations"] {
        assert!(page.contains(part), "{part}");
    }
}

/// T2951: `main`'s Mac jobs after its last merges, from GitHub's saved
/// answers (a `gh` that reads them stands in for the real one): every state,
/// a retry (its last attempt counts), and a commit older than the last three
/// (left out). The exit code follows the newest run of each job: the older
/// failure of the tests is covered by the run that is going on. T3045: the
/// warnings of the newest commit's jobs that passed, of every workflow; not
/// the notices, nor those of a job that failed.
#[cfg(target_os = "linux")]
#[test]
fn the_script_shows_mains_jobs() {
    let dir = std::env::temp_dir().join(format!("volar-main-jobs-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let gh = dir.join("gh");
    volar_testdata::write_program(
        &gh,
        "#!/usr/bin/env python3\nimport json, os, sys\nassert sys.argv[1] == 'api'\n\
         print(json.dumps(json.load(open(os.environ['ANSWERS']))[sys.argv[2]]))\n",
    );
    let saved = workspace_root().join("tests/data/ci/main-answers.json");
    let run = |answers: &std::path::Path| {
        let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
        let out = std::process::Command::new("python3")
            .arg(workspace_root().join("tools/mac_jobs.py"))
            .arg("main")
            .env("PATH", path)
            .env("ANSWERS", answers)
            .env("VOLAR_CI_REPO", "o/r")
            .output()
            .expect("run python3");
        assert!(
            out.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        (
            String::from_utf8(out.stdout).unwrap(),
            out.status.code().unwrap(),
        )
    };
    let url = "https://github.com/o/r/actions/runs";
    let want = format!(
        "\
aaaaaaa:
  failed    clippy + test (macos-latest)  {url}/11/job/111
  passed    wheel (macos-latest)  {url}/21/job/212
  passed    extension (darwin-arm64)  {url}/31/job/311
  passed    extension (darwin-x64)  {url}/31/job/312
bbbbbbb:
  cancelled clippy + test (macos-latest)  {url}/12/job/122
  passed    wheel (macos-latest)  {url}/22/job/221
ccccccc:
  running   clippy + test (macos-latest)  {url}/13/job/131
  dropped   wheel (macos-latest)  {url}/23/job/231
  waiting   extension (darwin-arm64)  {url}/33/job/331
  failed    extension (darwin-x64)  {url}/33/job/332
The newest run of each job: 2 failed or dropped.
Warnings of jobs that passed on ccccccc: 2.
  2 test programs failed with coverage on: the report lacks what they cover: coverage report (llvm-cov, no gate)
  Node.js 20 is deprecated: coverage report (llvm-cov, no gate), wheel (ubuntu-latest)
"
    );
    assert_eq!(run(&saved), (want.clone(), 1));
    // Both passed instead: nothing to look at.
    let text = std::fs::read_to_string(&saved).unwrap();
    let (before, after) = text.split_once("\"id\": 231,").unwrap();
    let after = after.replacen("\"cancelled\"", "\"success\"", 1).replacen(
        "\"timed_out\"",
        "\"success\"",
        1,
    );
    let later = dir.join("later.json");
    std::fs::write(&later, format!("{before}\"id\": 231,{after}")).unwrap();
    let want = want
        .replace(
            "dropped   wheel (macos-latest)",
            "passed    wheel (macos-latest)",
        )
        .replace("failed    extension", "passed    extension")
        .replace("2 failed", "none failed");
    assert_eq!(run(&later), (want.clone(), 0));
    // T3045: no warning.
    let quiet = text.replace("\"annotations_count\": 2", "\"annotations_count\": 0");
    std::fs::write(&later, quiet).unwrap();
    let (got, code) = run(&later);
    assert!(
        got.ends_with("\nWarnings of jobs that passed on ccccccc: none.\n"),
        "{got}"
    );
    assert_eq!(code, 1);
    std::fs::remove_dir_all(dir).unwrap();
}

/// T2898: the script behind the counts, on saved jobs of four runs: retries
/// of a dropped job, jobs that passed copied into a re-run's list (counted
/// once), a job that failed, and one cancelled by a newer push (left out).
/// T2954: jobs saved with their labels are counted by machine too.
/// Linux only, as the other tests that need python3.
#[cfg(target_os = "linux")]
#[test]
fn the_script_counts_saved_jobs() {
    let saved = workspace_root().join("tests/data/ci/mac-jobs.json");
    let count_of = |jobs: &std::path::Path, more: &[&str]| {
        let out = std::process::Command::new("python3")
            .arg(workspace_root().join("tools/mac_jobs.py"))
            .arg("count")
            .arg(jobs)
            .args(more)
            .output()
            .expect("run python3");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let count = |more: &[&str]| count_of(&saved, more);
    let all = "\
| Job | Workflow | Ran | Dropped | Share dropped |
|-----|----------|-----|---------|---------------|
| clippy + test (macos-latest) | `ci.yml` | 1 | 6 | 86% |
| wheel (macos-latest) | `python.yml` | 1 | 1 | 50% |
| extension (darwin-arm64) | `vscode.yml` | 1 | 4 | 80% |
| extension (darwin-x64) | `vscode.yml` | 1 | 3 | 75% |

| Day | Ran | Dropped | Share dropped |
|-----|-----|---------|---------------|
| 2026-12-23 | 4 | 14 | 78% |

| Retries a dropped job took | Jobs |
|----------------------------|------|
| 3 | 1 |
| 4 | 1 |
| 6 | 1 |
| not run again, or never ran | 1 |

From the drop until the job started: 1.9 hours in the middle case, 4.0 at most.
";
    assert_eq!(count(&[]), all);
    assert_eq!(count(&["2026-12-24"]), all);
    // Nothing before that day: empty tables, and no hours.
    let none = count(&["2026-12-23"]);
    assert!(
        none.ends_with("| not run again, or never ran | 0 |\n"),
        "{none}"
    );
    assert!(!none.contains("ci.yml"), "{none}");

    // T2954: the test job's last try and one extension on an Intel Mac, the
    // others on an Apple chip, and the wheels saved without labels.
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut labelled = String::new();
    for (k, part) in text.split("\"id\": ").enumerate() {
        if k > 0 {
            let id = part.split(',').next().unwrap();
            labelled += match id {
                "158926112115" | "158763481976" => "\"labels\": [\"macos-15-intel\"], \"id\": ",
                "158732743615" | "158245847638" | "158258832708" => "\"id\": ",
                _ => "\"labels\": [\"macos-latest\"], \"id\": ",
            };
        }
        labelled += part;
    }
    let path = std::env::temp_dir().join(format!("volar-mac-{}.json", volar_testdata::test_id()));
    std::fs::write(&path, labelled).unwrap();
    let got = count_of(&path, &[]);
    std::fs::remove_file(&path).unwrap();
    let (tables, rest) = got.split_once("| Day |").unwrap();
    assert_eq!(
        tables,
        "\
| Job | Workflow | Machine | Ran | Dropped | Share dropped |
|-----|----------|---------|-----|---------|---------------|
| clippy + test (macos-latest) | `ci.yml` | Apple | 0 | 6 | 100% |
| clippy + test (macos-latest) | `ci.yml` | Intel | 1 | 0 | 0% |
| wheel (macos-latest) | `python.yml` | unknown | 1 | 1 | 50% |
| extension (darwin-arm64) | `vscode.yml` | Apple | 1 | 3 | 75% |
| extension (darwin-arm64) | `vscode.yml` | Intel | 0 | 1 | 100% |
| extension (darwin-x64) | `vscode.yml` | Apple | 1 | 3 | 75% |

| Machine | Ran | Dropped | Share dropped |
|---------|-----|---------|---------------|
| unknown | 1 | 1 | 50% |
| Apple | 2 | 12 | 86% |
| Intel | 1 | 1 | 50% |

"
    );
    // The days and the retries are the same.
    assert_eq!(rest, all.split_once("| Day |").unwrap().1);
}

/// T2949: the counts after pull requests went to the Intel Macs are the
/// script's on the jobs saved for the page, and so are the retries and the
/// test job's times.
#[cfg(target_os = "linux")]
#[test]
fn the_page_has_the_counts_after_the_change() {
    let page = read("docs/ci-mac-jobs.md");
    let (_, part) = page
        .split_once("### After it: December 25 to 29\n")
        .unwrap();
    let part = part.split("\n## ").next().unwrap();
    let saved = workspace_root().join("tests/data/ci/mac-jobs-after.json");
    let out = std::process::Command::new("python3")
        .arg(workspace_root().join("tools/mac_jobs.py"))
        .args(["count".as_ref(), saved.as_os_str()])
        .output()
        .expect("run python3");
    assert!(out.status.success(), "{:?}", out.stderr);
    let counted = String::from_utf8(out.stdout).unwrap();

    // The machines' table as the script prints it.
    let tables: Vec<&str> = counted.split("\n\n").collect();
    assert!(tables[1].starts_with("| Machine |"));
    assert!(
        part.contains(&format!("\n{}\n", tables[1])),
        "{}",
        tables[1]
    );
    let machines = table(&counted, "| Machine |");
    let jobs = table(&counted, "| Job | Workflow | Machine |");
    let listed = table(part, "| Job | Ran, Apple |");
    assert_eq!(listed.len(), 4);
    let cells = |job: &str, machine: &str| {
        let row = jobs.iter().find(|r| r[0] == job && r[2] == machine);
        row.unwrap()[3..5].to_vec()
    };
    for r in &listed {
        let want = [cells(&r[0], "Apple"), cells(&r[0], "Intel")].concat();
        assert_eq!(r[1..], want, "{r:?}");
    }

    let number = |s: &str| s.parse::<u32>().unwrap();
    let dropped = table(&counted, "| Retries a dropped job took |");
    let (never, ran) = dropped.split_last().unwrap();
    let ran_at_last: u32 = ran.iter().map(|r| number(&r[1])).sum();
    let hours = counted.trim_end().lines().last().unwrap();
    assert_eq!(
        hours,
        "From the drop until the job started: 1.0 hours in the middle case, 3.7 at most."
    );
    let of = ran_at_last + number(&never[1]);
    let said = part.replace('\n', " ");
    for words in [
        format!("Of the {of} jobs that GitHub dropped at least once, {ran_at_last} ran in the end"),
        format!("{} of them at the first retry", ran[0][1]),
        format!("none needed more than {}.", ran.last().unwrap()[0]),
        "That took 1.0 hour after the drop in the middle case and 3.7 hours at most.".to_string(),
        format!("The other {} were not tried again", never[1]),
    ] {
        assert!(said.contains(&words), "{words}");
    }
    let share = |r: &[String]| number(r[3].trim_end_matches('%'));
    assert!((35..45).contains(&share(&machines[0])) && share(&machines[1]) < 5);

    // The minutes of the test jobs that passed.
    // One job a line.
    let jobs = read("tests/data/ci/mac-jobs-after.json");
    let minutes = |machine: &str| {
        let at = |j: &str, key: &str| {
            let (_, t) = j.split_once(&format!("\"{key}\": \"")).unwrap();
            let part = |from: usize| f64::from(number(&t[from..from + 2]));
            // The days are all of one month.
            ((part(8) * 24.0 + part(11)) * 60.0 + part(14)) + part(17) / 60.0
        };
        let has = [
            "\"name\": \"clippy + test (macos-latest)\"".to_string(),
            format!("\"labels\": [\"{machine}\"]"),
            "\"conclusion\": \"success\"".to_string(),
        ];
        let passed = jobs.lines().filter(|j| has.iter().all(|h| j.contains(h)));
        let mut all: Vec<f64> = passed
            .map(|j| at(j, "completed_at") - at(j, "started_at"))
            .collect();
        all.sort_by(f64::total_cmp);
        let half = all.len() / 2;
        let middle = 0.5 * (all[half] + all[all.len() - 1 - half]);
        let whole = |x: f64| format!("{x:.0}");
        (whole(middle), whole(all[0]), whole(all[all.len() - 1]))
    };
    let (intel, apple) = (minutes("macos-15-intel"), minutes("macos-latest"));
    let words = format!(
        "The test job took {} minutes on them in the middle case ({} to {}) and {} on Apple \
         chips ({} to {}).",
        intel.0, intel.1, intel.2, apple.0, apple.1, apple.2
    );
    assert!(said.contains(&words), "{words}");
}
