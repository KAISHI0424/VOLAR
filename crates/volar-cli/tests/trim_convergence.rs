//! T3205: `volar trim --convergence`, the mesh error of CL and CDind at the
//! trimmed state: the mesh with twice the vortices is solved at the same
//! angles, rates and deflections, not trimmed again.

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use volar_testdata::{exact_match_tol, runs_dir, test_id};

fn volar(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .arg("-q")
        .output()
        .unwrap()
}

/// The output of a run that succeeds with nothing on stderr.
fn text(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success() && err.is_empty(), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// `--json`'s object.
fn json(dir: &Path, args: &[&str]) -> Value {
    let all = [args, &["--json"]].concat();
    serde_json::from_str(&text(dir, &all)).unwrap()
}

/// A folder of its own with AVL's sample `name`.
fn folder(tag: &str, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-trim-converge-{tag}-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        let file = e.file_name().into_string().unwrap();
        if file.starts_with(&format!("{name}.")) || file.ends_with(".dat") {
            std::fs::copy(e.path(), dir.join(file)).unwrap();
        }
    }
    dir
}

/// The run cases of `run`, the first one's constraints set to `state`, the
/// JSON of a trimmed case, every digit of it.
fn at_state(run: &str, state: &Value) -> String {
    let mut to: Vec<(&str, f64)> = ["alpha", "beta"]
        .iter()
        .map(|k| (*k, state["state"][k].as_f64().unwrap()))
        .collect();
    // A rate's constraint is about the stability axes.
    for (k, stability) in [("pb/2V", "p'b/2V"), ("qc/2V", "qc/2V"), ("rb/2V", "r'b/2V")] {
        to.push((k, state["state"][stability].as_f64().unwrap()));
    }
    for c in state["controls"].as_array().unwrap() {
        to.push((
            c["name"].as_str().unwrap(),
            c["deflection"].as_f64().unwrap(),
        ));
    }
    let mut set = 0;
    let lines = run.lines().map(|line| {
        let Some((variable, _)) = line.split_once("->").filter(|_| set < to.len()) else {
            return line.to_string();
        };
        let (name, value) = to[set];
        assert_eq!(variable.trim(), name);
        set += 1;
        format!(" {name} -> {name} = {value}")
    });
    let text = lines.collect::<Vec<_>>().join("\n") + "\n";
    assert_eq!(set, to.len());
    text
}

/// The estimate at a trimmed state is `volar solve --convergence`'s of a
/// `.run` file that sets that state, bit for bit, on plane and vanilla:
/// trimmed to a CL, and to a CL with no pitching moment by the elevator.
#[test]
fn the_estimate_is_the_trimmed_states() {
    for name in ["plane", "vanilla"] {
        let dir = folder(name, name);
        let avl = format!("{name}.avl");
        for targets in [
            &["--cl", "0.4"][..],
            &["--cl", "0.4", "--cm-zero", "elevator"],
        ] {
            let trim = [&["trim", &avl][..], targets].concat();
            let plain = json(&dir, &trim);
            let mut got = json(&dir, &[&trim[..], &["--convergence"]].concat());
            let state = got["cases"][0].clone();
            let estimate = got["cases"][0]
                .as_object_mut()
                .unwrap()
                .remove("convergence")
                .unwrap();
            assert_eq!(got, plain, "{name} {targets:?}: the trim is as without it");
            assert_eq!(estimate["CL"]["mesh"], state["totals"]["CL"]);
            assert!((state["totals"]["CL"].as_f64().unwrap() - 0.4).abs() < 1e-9);
            // Held, not trimmed again: the finer mesh has another lift.
            let twice = estimate["CL"]["twice"].as_f64().unwrap();
            assert!((twice - 0.4).abs() > 1e-6, "{name}: {twice}");

            let run = std::fs::read_to_string(dir.join(format!("{name}.run"))).unwrap();
            std::fs::write(dir.join("state.run"), at_state(&run, &state)).unwrap();
            let want = json(&dir, &["solve", &avl, "--run=state.run", "--convergence"]);
            let want = &want["cases"][0]["convergence"];
            // The state's angles pass through degrees, whose last bit is
            // glibc's.
            match exact_match_tol() {
                None => assert_eq!(&estimate, want, "{name} {targets:?}"),
                Some(tol) => {
                    for q in ["CL", "CDind"] {
                        let peak = want[q]["mesh"].as_f64().unwrap().abs();
                        for k in ["mesh", "twice", "extrapolated", "error"] {
                            let (a, b) = (&estimate[q][k], &want[q][k]);
                            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
                            assert!((a - b).abs() <= tol * peak, "{name} {q} {k}: {a} {b}");
                        }
                    }
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The block follows each trimmed case's listing, which stays as it is, and
/// the lift of its first column is the target; the sessions' own trims
/// without a target too.
#[test]
fn the_block_follows_each_trimmed_case() {
    let dir = runs_dir();
    for more in [&["--cl", "0.6"][..], &[]] {
        let trim = [&["trim", "bd.avl", "--case", "1,2"][..], more].concat();
        let plain = text(&dir, &trim);
        assert!(!plain.contains("Mesh convergence"));
        let all = text(&dir, &[&trim[..], &["--convergence"]].concat());
        let mut without = String::new();
        let mut rest = all.as_str();
        let head = |k: usize| {
            format!(
                " {}\n Mesh convergence of run case {k} (Richardson, first order; VOLAR's own)\n",
                "-".repeat(63)
            )
        };
        for k in 1..=2 {
            let (before, after) = rest.split_once(&head(k)).unwrap();
            without += before;
            let (block, after) = after.split_at(after.find("  CDind").unwrap());
            let lift = block.lines().find(|l| l.starts_with("  CLtot")).unwrap();
            if !more.is_empty() {
                assert_eq!(lift.split_whitespace().nth(1), Some("0.6000000"));
            }
            rest = &after[after.find('\n').unwrap() + 1..];
        }
        assert_eq!(without + rest, plain, "{more:?}");
    }
}

/// A mesh AVL's limits do not let double is an error of `volar trim`, with
/// nothing printed; options the doubled mesh has no answer to are refused.
#[test]
fn refusals() {
    let dir = runs_dir();
    let out = volar(&dir, &["trim", "d81.avl", "--convergence"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar trim: run case 1 of d81.avl: --convergence: mesh: surface 'Fuselage': twice its \
         Nchordwise is 64, over AVL's 50\n"
    );
    for with in [
        &["--polars", "p.polars"][..],
        &["--trailing-legs"],
        &["--no-profile-drag"],
        &["--body-velocity"],
    ] {
        let args = [&["trim", "plane.avl", "--convergence"][..], with].concat();
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(2), "{with:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains("cannot be used with"), "{err}");
    }
}
