//! T257: `volar check --limits <file.avl>`, run as a user runs it. On every
//! sample and scenario file, the output is the plain report followed by
//! `limits_text` of `limit_uses` (whose counts `limits.rs` pins to AVL's),
//! then with `--controls` AVL's table; a refused file prints the same error
//! as without the flag. `--json --limits` adds a `limits` list with the same
//! numbers. Exact text on 3 samples and on one file of each limit folder.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_geom::input::{limit_uses, limits_text, load_avl_bytes, variable_table};
use volar_testdata::workspace_root;

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn avl_files() -> Vec<PathBuf> {
    let root = workspace_root();
    let mut out = Vec::new();
    let mut stack = vec![
        root.join("reference/avl-3.52/runs"),
        root.join("tests/data/avl-quirks"),
    ];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "avl") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

#[test]
fn every_file_gets_its_limits_after_the_report() {
    let (mut loaded, mut refused) = (0, 0);
    for p in avl_files() {
        let dir = p.parent().unwrap();
        let name = p.file_name().unwrap().to_str().unwrap();
        let plain = run(dir, &["check", name]);
        let with = run(dir, &["check", "--limits", name]);
        assert_eq!(with.status.code(), plain.status.code(), "{name}");
        assert_eq!(with.stderr, plain.stderr, "{name}");
        match load_avl_bytes(&std::fs::read(&p).unwrap(), dir) {
            Ok(f) => {
                let uses = limit_uses(&f, dir).unwrap();
                let mut want = plain.stdout.clone();
                want.extend_from_slice(limits_text(name, &uses).as_bytes());
                assert_eq!(
                    String::from_utf8_lossy(&with.stdout),
                    String::from_utf8_lossy(&want),
                    "{name}"
                );
                // JSON: the same numbers, in the same order.
                let json = run(dir, &["check", "--json", "--limits", name]);
                let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
                let got: Vec<(String, String, u64, u64)> = v["limits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| {
                        let keys: Vec<&String> = l.as_object().unwrap().keys().collect();
                        assert_eq!(keys, ["avl", "limit", "used", "what"], "{name}");
                        (
                            l["what"].as_str().unwrap().to_string(),
                            l["avl"].as_str().unwrap().to_string(),
                            l["used"].as_u64().unwrap(),
                            l["limit"].as_u64().unwrap(),
                        )
                    })
                    .collect();
                let want: Vec<(String, String, u64, u64)> = uses
                    .iter()
                    .map(|u| {
                        (
                            u.what.to_string(),
                            u.avl_name.to_string(),
                            u.used as u64,
                            u.limit as u64,
                        )
                    })
                    .collect();
                assert_eq!(got, want, "{name}");
                loaded += 1;
            }
            Err(_) => {
                assert!(with.stdout.is_empty(), "{name}");
                refused += 1;
            }
        }
    }
    assert_eq!((loaded, refused), (459, 202));
}

/// The exact block for the given counts (in `limit_uses` order).
fn block(name: &str, used: [usize; 7]) -> String {
    let rows = [
        ("surfaces", 100, "NFMAX"),
        ("strips", 500, "NSMAX"),
        ("vortices", 5000, "NVMAX"),
        ("bodies", 20, "NBMAX"),
        ("body nodes", 500, "NLMAX"),
        ("control variables", 30, "NDMAX"),
        ("design variables", 20, "NGMAX"),
    ];
    let mut out = format!("{name}: AVL 3.52 array limits (used of limit):\n");
    for ((what, limit, avl), n) in rows.iter().zip(used) {
        let over = if n > *limit { "  OVER" } else { "" };
        out += &format!("  {what:<18}{n:>6} of {limit:>5}  ({avl}){over}\n");
    }
    out
}

fn tail(dir: &Path, name: &str) -> String {
    let out = run(dir, &["check", "--limits", name]);
    assert_eq!(out.status.code(), Some(0), "{name}");
    let text = String::from_utf8(out.stdout).unwrap();
    let at = text
        .find(&format!("{name}: AVL 3.52 array limits"))
        .unwrap();
    text[at..].to_string()
}

#[test]
fn exact_limits_on_samples_and_limit_folders() {
    let runs = workspace_root().join("reference/avl-3.52/runs");
    assert_eq!(
        tail(&runs, "b737.avl"),
        "b737.avl: AVL 3.52 array limits (used of limit):\n  \
         surfaces              11 of   100  (NFMAX)\n  \
         strips               137 of   500  (NSMAX)\n  \
         vortices            1505 of  5000  (NVMAX)\n  \
         bodies                 0 of    20  (NBMAX)\n  \
         body nodes             0 of   500  (NLMAX)\n  \
         control variables      5 of    30  (NDMAX)\n  \
         design variables       0 of    20  (NGMAX)\n"
    );
    assert_eq!(
        tail(&runs, "vanilla.avl"),
        block("vanilla.avl", [5, 41, 294, 0, 0, 4, 0])
    );
    assert_eq!(
        tail(&runs, "bd.avl"),
        block("bd.avl", [5, 83, 484, 1, 12, 2, 0])
    );
    // One file of each limit's scenario folder.
    let q = workspace_root().join("tests/data/avl-quirks");
    for (folder, file, used) in LIMIT_FILES {
        assert_eq!(
            tail(&q.join(folder), file),
            block(file, *used),
            "{folder}/{file}"
        );
    }
    // With --controls too: the limits come before AVL's table.
    let out = run(&runs, &["check", "--limits", "--controls", "b737.avl"]);
    let text = String::from_utf8(out.stdout).unwrap();
    let limits = text.find("AVL 3.52 array limits").unwrap();
    let table = text.find("  variable          constraint").unwrap();
    assert!(limits < table);
    let f = load_avl_bytes(&std::fs::read(runs.join("b737.avl")).unwrap(), &runs).unwrap();
    assert!(text.ends_with(std::str::from_utf8(&variable_table(&f)).unwrap()));
}

/// A file at each limit and, where AVL does not check it, one over it.
const LIMIT_FILES: &[(&str, &str, [usize; 7])] = &[
    ("nfmax", "f01_plain_100.avl", [100, 100, 100, 0, 0, 0, 0]),
    ("nfmax", "f05_plain_101.avl", [101, 101, 101, 0, 0, 0, 0]),
    ("strips500", "s0_500.avl", [1, 500, 2000, 0, 0, 0, 0]),
    (
        "nsmax",
        "a05_two_surfaces_501.avl",
        [2, 501, 1002, 0, 0, 0, 0],
    ),
    ("nvmax", "b03_one_5000.avl", [1, 100, 5000, 0, 0, 0, 0]),
    ("nvmax", "b04_one_5050.avl", [1, 101, 5050, 0, 0, 0, 0]),
    ("nbmax", "g01_plain_20.avl", [1, 4, 16, 20, 200, 0, 0]),
    ("nbmax", "g04_plain_21.avl", [1, 4, 16, 21, 210, 0, 0]),
    ("nlmax", "n03_images_fit_500.avl", [1, 4, 16, 5, 500, 0, 0]),
    ("nlmax", "n05_stray_node_501.avl", [1, 4, 16, 6, 501, 0, 0]),
    ("ndmax", "v01_controls_30.avl", [2, 8, 16, 0, 0, 30, 0]),
    ("ndmax", "v07_designs_20.avl", [2, 8, 16, 0, 0, 0, 20]),
];
