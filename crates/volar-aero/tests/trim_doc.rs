//! T761: `docs/trim.md` explains how VOLAR's trim follows AVL's EXEC and
//! names the Rust items and tests behind each part. This test keeps the
//! page true: every `volar_aero::<module>::<item>` (or
//! `volar_geom::<module>::<item>`, and `Type::method`) it names is public
//! in that module's source file, every `<file>.rs::<test>` is a test
//! function of an existing file, every other path it names exists, and
//! every test of the trim test files is named on the page.

use volar_testdata::workspace_root;

fn read(path: &str) -> String {
    std::fs::read_to_string(workspace_root().join(path))
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .replace("\r\n", "\n")
}

/// The words in backticks.
fn quoted(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

/// Whether `src` declares `name` public as a function, type or constant.
fn declares_pub(src: &str, name: &str) -> bool {
    ["fn", "struct", "enum", "const", "type"].iter().any(|k| {
        let head = format!("pub {k} {name}");
        src.match_indices(&head).any(|(i, _)| {
            src[i + head.len()..]
                .chars()
                .next()
                .is_some_and(|c| !c.is_alphanumeric() && c != '_')
        })
    })
}

/// The `#[test]` functions of a test file.
fn test_functions(src: &str) -> Vec<String> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if l.trim() != "#[test]" {
            continue;
        }
        let f = lines[i + 1..]
            .iter()
            .find(|s| s.trim_start().starts_with("fn "))
            .unwrap();
        let name = f.trim_start()["fn ".len()..].split('(').next().unwrap();
        out.push(name.to_string());
    }
    out
}

/// The test files whose every test the page must name.
const TRIM_TESTS: [&str; 25] = [
    "crates/volar-geom/tests/constraint_check.rs",
    "crates/volar-aero/tests/trim_residuals.rs",
    "crates/volar-aero/tests/newton_system.rs",
    "crates/volar-aero/tests/trim_loop.rs",
    "crates/volar-aero/tests/trim_props.rs",
    "crates/volar-aero/tests/trim_failures.rs",
    "crates/volar-aero/tests/trim_nan.rs",
    "crates/volar-aero/tests/trim_singular.rs",
    "crates/volar-aero/tests/trim_sideslip.rs",
    "crates/volar-aero/tests/trim_no_iterations.rs",
    "crates/volar-aero/tests/trim_no_panic.rs",
    "crates/volar-aero/tests/trim_targets.rs",
    "crates/volar-aero/tests/trim_targets_bd.rs",
    "crates/volar-aero/tests/trim_targets_b737.rs",
    "crates/volar-aero/tests/trim_clear_state.rs",
    "crates/volar-aero/tests/trim_reference_reset.rs",
    "crates/volar-aero/tests/trim_cdref.rs",
    "crates/volar-aero/tests/trim_mach_change.rs",
    "crates/volar-aero/tests/trim_option_reset.rs",
    "crates/volar-aero/tests/trim_mesh_change.rs",
    "crates/volar-aero/tests/xx.rs",
    "crates/volar-aero/tests/runsav_after_x.rs",
    "crates/volar-aero/tests/trim_speed.rs",
    "crates/volar-aero/tests/trim_whole_angles.rs",
    "crates/volar-aero/tests/session.rs",
];

#[test]
fn the_trim_page_names_real_items_and_tests() {
    let page = read("docs/trim.md");
    let (mut items, mut tests, mut paths) = (0, 0, 0);
    let mut named_tests: Vec<String> = Vec::new();
    for q in quoted(&page) {
        if let Some((file, test)) = q.split_once(".rs::") {
            let file = format!("{file}.rs");
            let fns = test_functions(&read(&file));
            assert!(fns.iter().any(|f| f == test), "{q}: no such test");
            named_tests.push(q.to_string());
            tests += 1;
        } else if q.starts_with("volar_aero::") || q.starts_with("volar_geom::") {
            let parts: Vec<&str> = q.split("::").collect();
            assert!((3..=4).contains(&parts.len()), "{q}");
            let krate = parts[0].replace('_', "-");
            let src = read(&format!("crates/{krate}/src/{}.rs", parts[1]));
            assert!(
                declares_pub(&src, parts[2]),
                "{q}: {} is not public",
                parts[2]
            );
            if let Some(method) = parts.get(3) {
                assert!(src.contains(&format!("impl {} {{", parts[2])), "{q}");
                assert!(declares_pub(&src, method), "{q}: {method} is not public");
            }
            items += 1;
        } else if q.starts_with("crates/")
            || q.starts_with("tools/")
            || q.starts_with("tests/data/")
        {
            assert!(workspace_root().join(q).exists(), "{q} does not exist");
            paths += 1;
        }
    }
    // Every test of the trim test files has its place on the page.
    for file in TRIM_TESTS {
        for f in test_functions(&read(file)) {
            let name = format!("{file}::{f}");
            assert!(
                named_tests.contains(&name),
                "docs/trim.md does not name {name}"
            );
        }
    }
    assert_eq!((items, tests, paths), (39, 98, 21));
}

#[test]
fn a_wrong_name_is_caught() {
    let exec = read("crates/volar-aero/src/exec.rs");
    assert!(declares_pub(&exec, "exec"));
    assert!(declares_pub(&exec, "Prepared"));
    assert!(declares_pub(&exec, "TRIM_EPS"));
    assert!(!declares_pub(&exec, "exe"));
    assert!(!declares_pub(&exec, "Prepare"));
    assert!(!declares_pub(&exec, "no_such_item"));
    let fns = test_functions(&read("crates/volar-aero/tests/trim_speed.rs"));
    assert_eq!(fns.len(), 5);
    assert!(!fns.iter().any(|f| f == "state"), "a helper is not a test");
}
