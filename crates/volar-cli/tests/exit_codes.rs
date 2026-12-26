//! T632: every row of `docs/cli-exit-codes.md`'s "Every case" table runs,
//! in order, in a copy of the sample folder (plus the page's extra files),
//! and exits with the row's code. The table covers codes 0, 1 and 2 of
//! every subcommand, and the codes it uses are the three the page's first
//! table explains.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use assert_cmd::Command;
use volar_testdata::runs_dir;

fn page() -> String {
    volar_testdata::doc_text("docs/cli-exit-codes.md")
}

/// (command line, code) of each row of the "Every case" table.
fn rows(page: &str) -> Vec<(String, i32)> {
    let (_, table) = page.split_once("## Every case").unwrap();
    let (table, _) = table.split_once("\n## ").unwrap();
    table
        .lines()
        .filter(|l| l.starts_with("| `volar"))
        .map(|l| {
            let cells: Vec<&str> = l.trim_matches('|').split(" | ").map(str::trim).collect();
            assert_eq!(cells.len(), 3, "{l}");
            let command = cells[0].trim_matches('`').to_string();
            (command, cells[2].parse().unwrap())
        })
        .collect()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

#[test]
fn every_row_gives_its_code() {
    let page = page();
    let dir = std::env::temp_dir().join(format!("volar-exitcodes-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&runs_dir(), &dir);
    std::fs::write(dir.join("refused.avl"), "Title\n").unwrap();
    std::fs::copy(dir.join("vanilla.avl"), dir.join("kept.avl")).unwrap();
    // T2960: the results that `volar compare` reads.
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["solve", "vanilla.avl", "--case", "1-2", "--json", "-q"])
        .args(["--output", "cases.json"])
        .assert()
        .success();
    // T3032: and two tables.
    for (angles, name) in [("0:2:2", "table.csv"), ("0:4:2", "other.csv")] {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["grid", "vanilla.avl", "-q", "--output", name])
            .args(["--vary", &format!("alpha={angles}")])
            .assert()
            .success();
    }
    std::fs::write(dir.join("kept.avl.bak"), "").unwrap();
    // T628: a run-case file with a blank value, which stops AVL.
    std::fs::copy(dir.join("vanilla.avl"), dir.join("stops.avl")).unwrap();
    let run = std::fs::read(dir.join("vanilla.run")).unwrap();
    let mut lines: Vec<&[u8]> = run.split_inclusive(|&b| b == b'\n').collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with(b" beta      ="))
        .unwrap();
    lines[at] = b" beta      =\n";
    std::fs::write(dir.join("stops.run"), lines.concat()).unwrap();
    // T718: an MRF file of AVL's.
    std::fs::copy(
        volar_testdata::outputs_dir().join("vanilla/mrf/fs-1.txt"),
        dir.join("fs.txt"),
    )
    .unwrap();

    // T1058: keystrokes for `volar replay`.
    std::fs::write(dir.join("oper.keys"), "oper\nx\n\nquit\n").unwrap();
    std::fs::write(dir.join("wide.keys"), b"\xff\xfeo\0p\0e\0r\0\n\0").unwrap();
    // T1056: an airfoil with more points than AVL reads.
    let quirks = volar_testdata::workspace_root().join("tests/data/avl-quirks");
    std::fs::copy(
        quirks.join("point-limits/p_airfoil_300.avl"),
        dir.join("limits.avl"),
    )
    .unwrap();
    // T1529: AVL's recorded W session and its log, for `--round-off`.
    let operw = volar_testdata::workspace_root().join("tests/data/operw");
    std::fs::copy(operw.join("plane-w.keys"), dir.join("w.keys")).unwrap();
    std::fs::copy(operw.join("plane-w.log"), dir.join("w.log")).unwrap();
    // T1138: test.avl with section polars beside it, for `volar polars`.
    let polars = volar_testdata::workspace_root().join("tests/data/polars");
    std::fs::copy(dir.join("test.avl"), dir.join("polar.avl")).unwrap();
    for (from, to) in [
        ("test.run", "polar.run"),
        ("test.polars", "polar.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
        // T2712: a polar with rows past stall, for `volar stall`.
        ("stall.polars", "stall.polars"),
        ("stall.csv", "stall.csv"),
    ] {
        std::fs::copy(polars.join(from), dir.join(to)).unwrap();
    }
    // T1272: a run case no polar trim reaches (alpha -> CL 50).
    std::fs::copy(dir.join("polar.avl"), dir.join("untrim.avl")).unwrap();
    std::fs::copy(dir.join("polar.polars"), dir.join("untrim.polars")).unwrap();
    let run = std::fs::read_to_string(dir.join("polar.run")).unwrap();
    let alpha = " alpha        ->  alpha       =   4.00000";
    assert_eq!(run.matches(alpha).count(), 1);
    std::fs::write(
        dir.join("untrim.run"),
        run.replace(alpha, " alpha        ->  CL          =   50.0000"),
    )
    .unwrap();
    // T1215: polar.avl with a design variable on its wing tip, for
    // `volar polars --design`.
    // Windows checks text files out with CRLF line ends.
    let avl = std::fs::read_to_string(dir.join("polar.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let tip = "0.2     5.0    1.0     0.6     0.0   0          0\n";
    assert_eq!(avl.matches(tip).count(), 1);
    std::fs::write(
        dir.join("design.avl"),
        avl.replace(tip, &format!("{tip}DESIGN\ntwist 1.0\n")),
    )
    .unwrap();
    for ext in ["run", "polars"] {
        std::fs::copy(
            dir.join(format!("polar.{ext}")),
            dir.join(format!("design.{ext}")),
        )
        .unwrap();
    }
    // T1555: a sweep file for `volar sweep -q`.
    std::fs::write(
        dir.join("plane.sweep.toml"),
        "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"alpha\"\n\
         values = [0, 2]\n\n[output]\ncolumns = [\"CL\"]\n",
    )
    .unwrap();
    let rows = rows(&page);
    let mut seen: BTreeMap<String, BTreeSet<i32>> = BTreeMap::new();
    let mut untrim_rows = 0;
    for (command, code) in &rows {
        let words: Vec<&str> = command.split_whitespace().collect();
        assert_eq!(words[0], "volar");
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(&words[1..])
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(*code),
            "{command}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        // Usage errors read and write nothing, and say so on stderr only.
        if *code == 2 {
            assert!(out.stdout.is_empty(), "{command}");
            assert!(!out.stderr.is_empty(), "{command}");
        }
        let sub = words.get(1).copied().unwrap_or("");
        // T1507: a failing polar trim of a dynamics command is one stderr
        // line naming the run case, and nothing on stdout.
        if ["response", "bode", "locus"].contains(&sub) && words.get(2) == Some(&"untrim.avl") {
            let err = String::from_utf8_lossy(&out.stderr);
            assert_eq!(err.lines().count(), 1, "{command}: {err}");
            assert!(
                err.starts_with(&format!("volar {sub}: run case 1 of untrim.run: ")),
                "{command}: {err}"
            );
            assert!(out.stdout.is_empty(), "{command}");
            untrim_rows += 1;
        }
        if [
            "check", "mass", "fmt", "runcases", "stl", "diff-mrf", "solve", "derivs", "hinge",
            "modes", "trim", "shear", "run", "loads", "grid", "response", "bode", "locus",
            "polars", "stall", "replay", "airfoil", "compare",
        ]
        .contains(&sub)
        {
            seen.entry(sub.to_string()).or_default().insert(*code);
        }
    }
    assert_eq!(rows.len(), 256);
    assert_eq!(untrim_rows, 3);
    for sub in [
        "check", "mass", "fmt", "runcases", "stl", "diff-mrf", "solve", "derivs", "hinge", "modes",
        "trim", "shear", "run", "loads", "grid", "response", "bode", "locus", "polars", "stall",
        "replay", "airfoil", "compare",
    ] {
        assert_eq!(
            seen[sub],
            BTreeSet::from([0, 1, 2]),
            "{sub} needs a row for each code"
        );
    }
    // The rows' side effects the page names.
    assert!(dir.join("vanilla.avl.bak").is_file());
    assert!(dir.join("vanilla.stl").is_file());
    assert!(dir.join("vanilla.vtk").is_file());
    assert!(!dir.join("kept.avl.bak.bak").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn codes_are_the_explained_ones() {
    let page = page();
    let explained: BTreeSet<i32> = page[..page.find("## Every case").unwrap()]
        .lines()
        .filter_map(|l| l.strip_prefix("| ")?.split(" | ").next()?.parse().ok())
        .collect();
    assert_eq!(explained, BTreeSet::from([0, 1, 2]));
    let used: BTreeSet<i32> = rows(&page).into_iter().map(|r| r.1).collect();
    assert_eq!(used, explained);
}

/// T1516: every subcommand whose help lists `-q, --quiet` has a row that
/// runs it with `-q` and exits 0.
#[test]
fn every_quiet_command_has_a_row() {
    let page = page();
    let rows = rows(&page);
    let help = Command::cargo_bin("volar")
        .unwrap()
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    let subs: Vec<String> = help
        .lines()
        .skip_while(|l| !l.starts_with("Commands:"))
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .filter_map(|l| l.split_whitespace().next().map(String::from))
        .filter(|s| s != "help")
        .collect();
    assert!(subs.len() > 15, "{subs:?}");
    let mut quiet = 0;
    for sub in &subs {
        let h = Command::cargo_bin("volar")
            .unwrap()
            .args([sub.as_str(), "--help"])
            .output()
            .unwrap();
        if !String::from_utf8_lossy(&h.stdout).contains("-q, --quiet") {
            continue;
        }
        quiet += 1;
        assert!(
            rows.iter().any(|(c, code)| {
                *code == 0
                    && c.starts_with(&format!("volar {sub} "))
                    && c.split_whitespace().any(|w| w == "-q")
            }),
            "volar {sub} has -q but no row runs it"
        );
    }
    assert_eq!(quiet, 19);
}
