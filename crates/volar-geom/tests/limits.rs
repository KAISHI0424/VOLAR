//! T257: a file's counts against AVL 3.52's array limits (`limit_uses`,
//! printed by `volar check --limits`). On every sample and scenario file that
//! loads, the counts are AVL's own: the summary counts (pinned to AVL's
//! printed summary by `load_summary.rs`), and the body nodes equal AVL's
//! `NLNODE` from probe `body_chain`. Counts over a limit (AVL does not
//! check all of them) are marked and have a VOLAR warning, and the limit
//! scenario folders reach every limit exactly.

use std::collections::BTreeMap;
use std::path::PathBuf;

use volar_geom::input::{LoadSummary, limit_uses, limits_text, load_avl_bytes};
use volar_testdata::{probe_text, workspace_root};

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

/// `folder/file` -> AVL's NLNODE, from probe `body_chain`.
fn avl_nlnode() -> BTreeMap<String, usize> {
    probe_text("body_chain")
        .unwrap()
        .lines()
        .filter_map(|l| l.strip_prefix("FILE "))
        .map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            assert_eq!(f[1], "0", "{l}");
            (f[0].to_string(), f[3].parse().unwrap())
        })
        .collect()
}

#[test]
fn counts_are_avls_and_reach_every_limit() {
    let nlnode = avl_nlnode();
    assert_eq!(nlnode.len(), 14);
    let (mut loaded, mut nodes_checked, mut empty) = (0, 0, 0);
    let mut max = [0usize; 7];
    let mut at_limit: Vec<Vec<String>> = vec![Vec::new(); 7];
    let (mut over, mut marked) = ([0usize; 7], 0);
    for p in avl_files() {
        let dir = p.parent().unwrap();
        let Ok(f) = load_avl_bytes(&std::fs::read(&p).unwrap(), dir) else {
            continue;
        };
        let key = format!(
            "{}/{}",
            dir.file_name().unwrap().to_str().unwrap(),
            p.file_name().unwrap().to_str().unwrap()
        );
        let uses = limit_uses(&f, dir).unwrap();
        let s = LoadSummary::of(&f).unwrap();
        let what: Vec<(&str, &str, usize)> =
            uses.iter().map(|u| (u.what, u.avl_name, u.limit)).collect();
        assert_eq!(
            what,
            [
                ("surfaces", "NFMAX", 100),
                ("strips", "NSMAX", 500),
                ("vortices", "NVMAX", 5000),
                ("bodies", "NBMAX", 20),
                ("body nodes", "NLMAX", 500),
                ("control variables", "NDMAX", 30),
                ("design variables", "NGMAX", 20),
            ]
        );
        let used: Vec<usize> = uses.iter().map(|u| u.used).collect();
        assert_eq!(
            [used[0], used[1], used[2], used[3], used[5], used[6]],
            [
                s.surfaces, s.strips, s.vortices, s.bodies, s.controls, s.designs
            ],
            "{key}"
        );
        if let Some(&n) = nlnode.get(&key) {
            assert_eq!(used[4], n, "{key}");
            nodes_checked += 1;
        }
        // A file without bodies has no nodes; bodies have nodes, except
        // those with Nbody 0 or less (T259) when nothing else gives any.
        if used[3] == 0 {
            assert_eq!(used[4], 0, "{key}");
        } else if used[4] == 0 {
            assert!(key.starts_with("empty-bodies/e0"), "{key}");
            empty += 1;
        }
        for (k, u) in uses.iter().enumerate() {
            if u.used > u.limit {
                // VOLAR warns, naming AVL's arrays (e.g. "500-strip arrays").
                let arrays = format!("{}-", u.limit);
                assert!(
                    f.warnings
                        .iter()
                        .any(|w| w.message.contains(&arrays) && w.message.contains("arrays")),
                    "{key}: {u:?} without a warning"
                );
                over[k] += 1;
                let text = limits_text(&key, &uses);
                if text.lines().nth(k + 1).unwrap().ends_with(")  OVER") {
                    marked += 1;
                }
            }
            if u.used <= u.limit {
                assert!(
                    !limits_text(&key, &uses)
                        .lines()
                        .nth(k + 1)
                        .unwrap()
                        .contains("OVER")
                );
            }
            max[k] = max[k].max(u.used);
            if u.used == u.limit {
                at_limit[k].push(key.clone());
            }
        }
        loaded += 1;
    }
    // The 442 files AVL loads too and the 10 point-limits files only VOLAR loads.
    assert_eq!(loaded, 459);
    assert_eq!(nodes_checked, 14);
    // e01, e04, e05, e06: bodies, and no node slot at all.
    assert_eq!(empty, 4);
    // Over a limit AVL does not check: 21 counts in 20 files.
    assert_eq!(over, [4, 5, 5, 6, 1, 0, 0]);
    assert_eq!(marked, 21);
    assert_eq!(max[5..], [30, 20]);
    // The scenario folders of each limit reach it exactly.
    let folders = [
        "nfmax",
        "strips500",
        "nvmax",
        "nbmax",
        "nlmax",
        "ndmax",
        "ndmax",
    ];
    for (k, folder) in folders.iter().enumerate() {
        assert!(
            at_limit[k]
                .iter()
                .any(|f| f.starts_with(&format!("{folder}/"))),
            "{folder}: {:?}",
            at_limit[k]
        );
    }
}

#[test]
fn limits_text_layout() {
    let f = volar_io::avl::parse_avl(
        "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1.0 3 1.0\nYDUPLICATE\n0\nSECTION\n0 0 0 1 0\n\
         CONTROL\nflap 1 0.5 0 0 0 1\nSECTION\n0 1 0 1 0\n",
    )
    .unwrap();
    let uses = limit_uses(&f, &std::env::temp_dir()).unwrap();
    assert_eq!(
        limits_text("w.avl", &uses),
        "w.avl: AVL 3.52 array limits (used of limit):\n\
         \x20 surfaces               2 of   100  (NFMAX)\n\
         \x20 strips                 6 of   500  (NSMAX)\n\
         \x20 vortices              24 of  5000  (NVMAX)\n\
         \x20 bodies                 0 of    20  (NBMAX)\n\
         \x20 body nodes             0 of   500  (NLMAX)\n\
         \x20 control variables      1 of    30  (NDMAX)\n\
         \x20 design variables       0 of    20  (NGMAX)\n"
    );
}
