//! T3966: the commands that fly a run case say on stderr, in `volar check`'s
//! words, that surfaces which meet stand in different components (T3964).
//!
//! - Each command prints the note once for a wing in three plain panels,
//!   before its answer, which stays what it is with `-q`, where there is no
//!   note; none for the panels in one component.
//! - A model in another folder: its airfoil files are found, and the note has
//!   the path as it was typed.
//! - None for AVL's samples, whose own run cases `left_out_notes` flies.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str]) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

/// A wing in three panels with sd7037 on it and a tail, each panel with the
/// lines `own`.
fn model(own: &str) -> String {
    let mut s = "Panels\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0.1 0 0\n".to_string();
    for (name, from, to) in [("Root", 0, 2), ("Mid", 2, 4), ("Tip", 4, 5)] {
        write!(
            s,
            "SURFACE\n{name}\n4 1.0 4 1.0\n{own}YDUPLICATE\n0.0\n\
             SECTION\n0 {from} 0 1 2\nAFILE\nsd7037.dat\nSECTION\n0 {to} 0 1 2\nAFILE\nsd7037.dat\n"
        )
        .unwrap();
    }
    s + "SURFACE\nTail\n4 1.0 4 1.0\nCOMPONENT\n9\nYDUPLICATE\n0.0\nSECTION\n5 0 1 0.6 0\n\
         CONTROL\nelevator 1 0.7 0 1 0 1\nSECTION\n5 1.5 1 0.6 0\nCONTROL\nelevator 1 0.7 0 1 0 1\n"
}

/// A level flight trimmed by the elevator, with a mass.
fn run() -> String {
    let case = std::fs::read_to_string(runs_dir().join("plane.run")).unwrap();
    let case = case.replace("\r\n", "\n");
    assert_eq!(case.matches("Run case").count(), 1);
    let keep = |l: &&str| !l.contains("aileron") && !l.contains("rudder");
    // The air at sea level: `volar stall` takes its viscosity from it.
    let air = |l| match str::starts_with(l, " density") {
        true => " density   =   1.22500     kg/m^3",
        false => l,
    };
    let lines: Vec<&str> = case.lines().filter(keep).map(air).collect();
    lines.join("\n") + "\n"
}

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-split-notes-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::copy(
        runs_dir().join("sd7037.dat"),
        dir.join("in").join("sd7037.dat"),
    )
    .unwrap();
    // For `volar stall`: one section polar for every surface.
    let root = volar_testdata::workspace_root();
    std::fs::copy(
        root.join("tests/data/polars/stall.csv"),
        dir.join("in").join("stall.csv"),
    )
    .unwrap();
    let side =
        ["Root", "Mid", "Tip", "Tail"].map(|s| format!("{s}, 1, stall.csv\n{s}, 2, stall.csv\n"));
    std::fs::write(dir.join("in").join("s.polars"), side.concat()).unwrap();
    for (name, own) in [("split", ""), ("joined", "COMPONENT\n1\n")] {
        let at = |ext: &str| dir.join("in").join(format!("{name}.{ext}"));
        std::fs::write(at("avl"), model(own)).unwrap();
        std::fs::write(at("run"), run()).unwrap();
        let sweep = format!(
            "[sweep]\nmodel = \"{name}.avl\"\n\n[[parameter]]\npath = \"alpha\"\n\
             values = [1.0, 2.0]\n\n[output]\ncolumns = [\"CL\"]\n"
        );
        std::fs::write(at("toml"), sweep).unwrap();
    }
    dir
}

#[test]
fn every_command_that_flies_a_case_says_it_once() {
    let dir = folder();
    let alpha = ["--alpha=2"];
    let commands: [(&str, &[&str]); 15] = [
        ("solve", &alpha),
        ("derivs", &alpha),
        ("trim", &[]),
        ("hinge", &alpha),
        ("shear", &alpha),
        ("loads", &["--alpha=2", "--json"]),
        ("survey", &["--alpha=2", "--line=2,0,0.5:3,0,0.5:2"]),
        ("pressures", &["--alpha=2", "--json"]),
        ("grid", &["--vary=alpha=1:2:2"]),
        ("modes", &[]),
        ("locus", &["--speed=10:20:2"]),
        ("response", &["--control=elevator", "--step=1"]),
        ("bode", &["--control=elevator"]),
        ("stall", &["--polars=in/s.polars", "--alpha=2:4:2"]),
        ("sweep", &["--no-summary"]),
    ];
    let note = "Root, Mid and Tip meet at their ends but stand in components 1, 3 and 5, so AVL's \
                vortex cores weaken what they do to each other there; `COMPONENT` 1 in each joins \
                them";
    for (command, more) in commands {
        let ext = if command == "sweep" { "toml" } else { "avl" };
        let fly = |name: &str, quiet: &[&str]| {
            let path = format!("in/{name}.{ext}");
            let out = volar(&dir, &[&[command, &path], more, quiet].concat());
            (
                String::from_utf8(out.stdout).unwrap(),
                // A sweep names its model beside its own file, on Windows as `in\split.avl`.
                String::from_utf8(out.stderr).unwrap().replace('\\', "/"),
            )
        };
        let (answer, said) = fly("split", &[]);
        let want = format!("in/split.avl: note: {note}\n");
        assert_eq!(said.matches(&want).count(), 1, "{command}: {said}");
        assert_eq!(said.matches(" meet at their ").count(), 1, "{command}");
        assert!(!answer.contains(" meet at their "), "{command}");
        let (quietly, nothing) = fly("split", &["-q"]);
        assert_eq!(quietly, answer, "{command}");
        // `volar stall -q` still tells what its numbers rest on.
        assert!(
            nothing.is_empty() || command == "stall",
            "{command}: {nothing}"
        );
        assert!(!nothing.contains(" meet at their "), "{command}");
        let (_, said) = fly("joined", &[]);
        assert!(!said.contains(" meet at their "), "{command}: {said}");
    }
}

/// T3969: and what only reads a sweep file says it as the sweep does.
#[test]
fn what_solves_nothing_says_it_of_a_sweeps_model() {
    let dir = folder();
    for command in [&["check"][..], &["sweep", "--dry-run"]] {
        for (name, count) in [("split", 1), ("joined", 0)] {
            let path = format!("in/{name}.toml");
            let out = volar(&dir, &[command, &[&path]].concat());
            // As in the test above, `in\split.avl` on Windows.
            let said = String::from_utf8(out.stderr).unwrap().replace('\\', "/");
            let want = "in/split.avl: note: Root, Mid and Tip meet at their ends but stand in \
                        components 1, 3 and 5, so AVL's vortex cores weaken what they do to each \
                        other there; `COMPONENT` 1 in each joins them\n";
            assert_eq!(said.matches(want).count(), count, "{command:?}: {said}");
            assert_eq!(said.matches(" meet at their ").count(), count);
            assert!(out.status.success());
        }
    }
}

#[test]
fn none_for_the_samples() {
    let mut files = 0;
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|x| x == "avl") {
            let bytes = std::fs::read(&path).unwrap();
            let file = volar_geom::input::load_avl_bytes(&bytes, &runs_dir()).unwrap();
            let found = volar_geom::split_wings::SplitWing::of(&file, &runs_dir(), false);
            assert_eq!(found, [], "{}", path.display());
            files += 1;
        }
    }
    assert_eq!(files, 55);
}
