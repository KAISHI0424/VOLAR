//! T383: the merge-train scripts in `tools/merge-train/` (docs/merging.md)
//! pass their dry-run self test, and `shellcheck` when it is installed.
//! Linux only: the scripts are bash and need git and python3.

#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::Command;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/merge-train")
}

#[test]
fn merge_train_selftest_passes() {
    let out = Command::new("bash")
        .arg(dir().join("selftest.sh"))
        .output()
        .expect("run bash");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "selftest failed: {stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("merge-train selftest: OK"), "{stdout}");
}

/// T3161: the page names every script of the folder, and each script it names is there.
#[test]
fn the_page_and_the_scripts_agree() {
    let page = volar_testdata::doc_text("docs/merging.md");
    let mut scripts = 0;
    for entry in std::fs::read_dir(dir()).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if name.ends_with(".sh") || name.ends_with(".py") {
            assert!(page.contains(&name), "docs/merging.md lacks {name}");
            scripts += 1;
        }
    }
    assert_eq!(scripts, 8);
    let named: Vec<&str> = page
        .split('`')
        .skip(1)
        .step_by(2)
        .flat_map(str::split_whitespace)
        .filter(|word| word.starts_with("tools/"))
        .collect();
    assert_eq!(named.len(), 6, "{named:?}");
    for path in named {
        assert!(dir().join("../..").join(path).exists(), "{path} is gone");
    }
}

#[test]
fn merge_train_scripts_pass_shellcheck() {
    let mut scripts: Vec<PathBuf> = std::fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "sh"))
        .collect();
    scripts.sort();
    assert_eq!(scripts.len(), 4, "{scripts:?}");
    let Ok(out) = Command::new("shellcheck").args(&scripts).output() else {
        eprintln!("shellcheck is not installed; skipped");
        return;
    };
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}
