//! T3252: every action that the workflows use is a version whose program runs
//! on a Node.js that GitHub still has. GitHub takes an old Node.js off its
//! machines and first warns in every run (T3045 lists those warnings).

use volar_testdata::workspace_root;

/// The least major version of each action whose `action.yml` says `node24`,
/// or `None` for one that is made of steps and runs no Node.js of its own.
/// Look a new action up at `https://github.com/NAME/blob/VERSION/action.yml`.
const LEAST: [(&str, Option<u32>); 8] = [
    ("Swatinem/rust-cache", Some(2)),
    ("actions/checkout", Some(5)),
    ("actions/download-artifact", Some(7)),
    ("actions/setup-node", Some(5)),
    ("actions/setup-python", Some(6)),
    ("actions/upload-artifact", Some(6)),
    ("pypa/gh-action-pypi-publish", None),
    ("taiki-e/install-action", None),
];

/// What is wrong with the action `used` (`NAME@VERSION`), if anything.
fn fault(used: &str) -> Option<String> {
    let Some((name, version)) = used.split_once('@') else {
        return Some(format!("`{used}` names no version"));
    };
    let Some((_, least)) = LEAST.iter().find(|(n, _)| *n == name) else {
        return Some(format!("`{name}` is not in LEAST: look its Node.js up"));
    };
    let least = (*least)?;
    let major = version.strip_prefix('v').and_then(|v| v.split('.').next());
    match major.map(str::parse::<u32>) {
        Some(Ok(v)) if v >= least => None,
        Some(Ok(_)) => Some(format!("`{used}` is older than v{least}")),
        _ => Some(format!("`{used}` has no version number")),
    }
}

/// The actions of a workflow's text, each with its line.
fn actions(text: &str) -> Vec<(usize, &str)> {
    (text.lines().enumerate())
        .filter_map(|(k, line)| {
            let line = line.trim_start();
            let line = line.strip_prefix("- ").unwrap_or(line);
            let used = line.trim_start().strip_prefix("uses:")?;
            Some((k + 1, used.split('#').next()?.trim()))
        })
        .collect()
}

#[test]
fn every_action_runs_on_a_current_node() {
    let dir = workspace_root().join(".github/workflows");
    let mut seen = Vec::new();
    let mut wrong = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        // None is written in a way that the reading above would pass over.
        assert_eq!(text.matches("uses:").count(), actions(&text).len());
        for (line, used) in actions(&text) {
            let name = used.split('@').next().unwrap().to_string();
            if !seen.contains(&name) {
                seen.push(name);
            }
            if let Some(f) = fault(used) {
                let file = path.file_name().unwrap().to_string_lossy();
                wrong.push(format!("{file}:{line}: {f}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    seen.sort();
    assert_eq!(seen, LEAST.map(|(n, _)| n), "LEAST has only what is used");
}

#[test]
fn older_and_unknown_actions_are_faults() {
    for good in [
        "actions/upload-artifact@v6",
        "actions/upload-artifact@v10.1",
        "pypa/gh-action-pypi-publish@release/v1",
    ] {
        assert_eq!(fault(good), None);
    }
    for (used, why) in [
        (
            "actions/upload-artifact@v4",
            "`actions/upload-artifact@v4` is older than v6",
        ),
        (
            "actions/setup-python@v5.9.1",
            "`actions/setup-python@v5.9.1` is older than v6",
        ),
        (
            "actions/cache@v4",
            "`actions/cache` is not in LEAST: look its Node.js up",
        ),
        ("actions/checkout", "`actions/checkout` names no version"),
        (
            "actions/checkout@main",
            "`actions/checkout@main` has no version number",
        ),
    ] {
        assert_eq!(fault(used).as_deref(), Some(why));
    }
    let text = "steps:\n  - uses: a/b@v1 # why\n  - name: x\n    uses: c/d@v2\n";
    assert_eq!(actions(text), [(2, "a/b@v1"), (4, "c/d@v2")]);
}
