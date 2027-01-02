//! T112: `volar check` on three samples, as snapshots. The whole output (exit
//! code, standard output, standard error) of `volar check <name>.avl`, run in
//! the samples' folder, equals `tests/data/check-snapshots/<name>.txt`
//! (`VOLAR_UPDATE_SNAPSHOTS=1` writes the files again). The samples: `plane`
//! (surfaces and their `YDUPLICATE` images), `supra` (a body and design
//! parameters) and `sample` (a warning). The summary in each snapshot is
//! also AVL's own: it equals the lines the reference AVL printed after
//! `LOAD` (`reference/outputs/<name>/avl.log`). Since T628 `plane` and
//! `supra` end with their `.run` file's run-case count, since T298 after
//! their `.mass` file's summary line.

use assert_cmd::Command;
use volar_testdata::{outputs_dir, sample_path, workspace_root};

const SAMPLES: [&str; 3] = ["plane", "supra", "sample"];

fn snapshot(case: &str) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(sample_path(""))
        .args(["check", &format!("{case}.avl")])
        .output()
        .unwrap();
    format!(
        "exit {}\n--- stdout\n{}--- stderr\n{}",
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap()
    )
}

/// AVL's lines from ` Mach =` to ` N Design parameters` after `LOAD`.
fn avl_summary(case: &str) -> String {
    let log = std::fs::read_to_string(outputs_dir().join(case).join("avl.log"))
        .unwrap()
        .replace("\r\n", "\n");
    let start = log.find(" Mach =").unwrap();
    let end = start + log[start..].find(" Design parameters\n").unwrap();
    let end = end + " Design parameters\n".len();
    log[start..end].to_string()
}

#[test]
fn check_output_matches_the_snapshots() {
    let dir = workspace_root().join("tests/data/check-snapshots");
    let update = std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some();
    for case in SAMPLES {
        let got = snapshot(case);
        let path = dir.join(format!("{case}.txt"));
        if update {
            std::fs::write(&path, &got).unwrap();
        }
        let want = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .replace("\r\n", "\n");
        assert_eq!(got, want, "{case}");
        // The snapshot's summary is AVL's.
        let summary = avl_summary(case);
        assert!(want.contains(&summary), "{case}: AVL printed\n{summary}");
    }
}

/// What each snapshot shows, so that a regenerated file can't quietly drop it.
#[test]
fn snapshots_show_surfaces_bodies_and_warnings() {
    let s = |case: &str| snapshot(case);
    let plane = s("plane");
    assert!(plane.starts_with("exit 0\n"));
    assert!(plane.contains("    5 Solid surfaces\n"));
    // T298: the .mass file's summary line before the .run file's.
    assert!(plane.ends_with(
        "plane.avl: loaded, 5 surfaces and 0 bodies (images included), 0 warnings\n\
         plane.avl: note: the wake of WING passes 0.367 from STAB, inside its vortex cores \
         (radius up to 1.47), so the downwash there depends on the mesh; strips of WING no \
         wider than 0.18 or `CORE` 0 0.51 1 keep them apart\n\
         What these notes mean: https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md\n\
         plane.mass: mass 0.1773 slug, C.G. 0.02463 0 0.2239 ft, 1 item, 0 warnings\n\
         plane.run: 1 run case, 0 warnings\n--- stderr\n"
    ));
    let supra = s("supra");
    assert!(supra.contains("    1 Bodies\n"));
    assert!(supra.contains("    1 Design parameters\n"));
    assert!(
        supra.contains("supra.avl: loaded, 7 surfaces and 1 body (images included), 0 warnings\n")
    );
    // T628: the .run file beside the .avl.
    assert!(supra.contains(
        "supra.mass: mass 1.35785 kg, C.G. 0.0952429 0 0.0407305 m, 51 items, 0 warnings\n\
         supra.run: 5 run cases, 0 warnings\n\
         supra.run:3: note: run case 1 has mass 1.2502, Ixx 0.474178, Iyy 0.0957865 and Izz \
         0.566328, not supra.mass's 1.35785, 0.485764, 0.10082 and 0.582879; AVL 3.52 uses the \
         run case's until `MSET 0`\n--- stderr\n"
    ));
    let sample = s("sample");
    assert!(sample.starts_with("exit 0\n--- stdout\nsample.avl:52: warning: line ignored: END\n"));
    assert!(sample.contains(", 1 warning\n"));
}
