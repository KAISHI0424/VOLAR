//! T1601: `volar solve --convergence`, CL and CDind of the file's mesh
//! against their Richardson estimates from a mesh at twice the vortex
//! counts (`volar_aero::convergence`, T1051), on the elliptic wing of
//! reference/theory/validation.

use std::path::{Path, PathBuf};
use std::process::Output;

use volar_testdata::{runs_dir, test_id, workspace_root};

const COUNTS: &str = "\n8 1.0 40 -2.0\n";

/// A folder with the elliptic wing at 2 x 16 vortices a side (`w.avl`) and
/// at twice that (`w2.avl`), its section 3 with a design variable `twist`.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-convergence-{tag}-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = std::fs::read_to_string(
        workspace_root().join("reference/theory/validation/elliptic-ar8.avl"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    let third = "0.01084615 1.03527618 0.0 1.22985496 0.0\n";
    assert!(text.contains(COUNTS) && text.contains(third));
    let text = text.replace(third, &format!("{third}DESIGN\ntwist 1.0\n"));
    for (name, counts) in [("w.avl", "2 1.0 16"), ("w2.avl", "4 1.0 32")] {
        let t = text.replace(COUNTS, &format!("\n{counts} -2.0\n"));
        std::fs::write(dir.join(name), t).unwrap();
    }
    dir
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(["solve", "-q"])
        .args(args)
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

/// Case 1 of `--json`.
fn case(dir: &Path, args: &[&str]) -> serde_json::Value {
    let mut all = vec!["--json"];
    all.extend(args);
    let mut v: serde_json::Value = serde_json::from_str(&text(dir, &all)).unwrap();
    v["cases"][0].take()
}

/// The block follows the listings, which stay as they are without it.
#[test]
fn the_block_of_the_elliptic_wing() {
    let dir = folder("text");
    for more in [&[][..], &["--strips"], &["--listing", "st"]] {
        let mut args = vec!["w.avl", "--alpha", "4"];
        args.extend(more);
        let plain = text(&dir, &args);
        assert!(!plain.contains("convergence"));
        args.push("--convergence");
        let out = text(&dir, &args);
        let block = out.strip_prefix(&plain).expect("the listings first");
        assert_eq!(
            block,
            " ---------------------------------------------------------------
 Mesh convergence of run case 1 (Richardson, first order; VOLAR's own)

            this mesh   twice the counts   extrapolated    this mesh is off by
  CLtot     0.3331980          0.3332654      0.3333328   -0.0001348 (-0.04 %)
  CDind     0.0043625          0.0043926      0.0044226   -0.0000600 (-1.36 %)
"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `twice` is what the file with its counts doubled by hand solves to, with
/// a design variable set too, and the rest is Richardson's arithmetic.
#[test]
fn twice_the_counts_is_the_doubled_file() {
    let dir = folder("json");
    for more in [&[][..], &["--design", "twist=2.5", "--mach", "0.4"]] {
        let run = |file: &str, last: &[&str]| {
            let mut args = vec![file, "--alpha", "4"];
            args.extend(more);
            args.extend(last);
            case(&dir, &args)
        };
        let mut c = run("w.avl", &["--convergence"]);
        let (one, two) = (run("w.avl", &[]), run("w2.avl", &[]));
        for key in ["CL", "CDind"] {
            let f = |k: &str| c["convergence"][key][k].as_f64().unwrap();
            let totals = |v: &serde_json::Value| v["totals"][key].as_f64().unwrap();
            let same = |a: f64, b: f64| assert!((a - b).abs() <= 1e-12 * b.abs(), "{key} {a} {b}");
            same(f("mesh"), totals(&one));
            same(f("twice"), totals(&two));
            assert_eq!(f("extrapolated"), f("twice") + (f("twice") - f("mesh")));
            assert_eq!(f("error"), f("mesh") - f("extrapolated"));
            assert!(f("error") != 0.0);
        }
        c.as_object_mut().unwrap().remove("convergence").unwrap();
        assert_eq!(c, one);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every case asked for has its own block, a trimmed one at its trimmed
/// state, and `--timing` names the second setup's time.
#[test]
fn trimmed_cases_and_timing() {
    let dir = runs_dir();
    let plain = text(&dir, &["bd.avl", "--case", "1,2"]);
    let out = volar(
        &dir,
        &["bd.avl", "--case", "1,2", "--convergence", "--timing"],
    );
    assert!(out.status.success());
    let (all, err) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    for k in 1..=2 {
        assert_eq!(
            all.matches(&format!("convergence of run case {k} ("))
                .count(),
            1
        );
        let stage = format!("case {k}: mesh convergence (setup and solve at twice the counts) ");
        assert_eq!(err.matches(&stage).count(), 1, "{err}");
    }
    assert!(all.len() > plain.len());
    // The lift of the block is the listing's.
    for (k, block) in all
        .split("Mesh convergence of run case")
        .skip(1)
        .enumerate()
    {
        let v = case(&dir, &["bd.avl", "--case", &(k + 1).to_string()]);
        let line = block.lines().find(|l| l.starts_with("  CLtot")).unwrap();
        let printed: f64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
        assert!((printed - v["totals"]["CL"].as_f64().unwrap()).abs() < 6e-8);
    }
}

/// The block docs/cli-recipes.md shows.
#[test]
fn the_recipes_block() {
    let out = text(&runs_dir(), &["bd.avl", "--convergence"]);
    let at = out.find(" Mesh convergence").unwrap();
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    assert!(
        page.contains(&format!("```text\n{}```\n", &out[at..])),
        "{out}"
    );
}

/// A surface that AVL's 50 chordwise vortices would cut is refused by name.
#[test]
fn refusals() {
    let dir = runs_dir();
    let out = volar(&dir, &["d81.avl", "--convergence"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar solve: run case 1 of d81.avl: --convergence: mesh: surface 'Fuselage': twice its \
         Nchordwise is 64, over AVL's 50\n"
    );
}
