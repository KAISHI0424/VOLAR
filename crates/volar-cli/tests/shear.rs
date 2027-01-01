//! T705: `volar shear FILE.avl [--case N]` prints AVL's shear force and
//! bending moment listing (VM) of one run case.
//!
//! - vanilla, plane, bd, b737 and supra at AVL's state (alpha, beta and
//!   every deflection from AVL's full-precision `ft-1.txt`, set with the
//!   T381 overrides): AVL's `text/vm-1.txt` byte for byte, except data
//!   lines where AVL printed rounding noise (shear and moment both below
//!   1e-10 of the listing's largest; the fins in symmetric flight), which
//!   keep the layout and the `2Y/Bref` column.
//! - testdes (AVL's default case): AVL's file byte for byte. b737's case 1
//!   trimmed by VOLAR itself (T759): AVL's file but for noise lines.
//!   `--case all` prints each case's listing in order.
//! - A case that doesn't exist, `--case 0`, an unknown control: exit 1 or
//!   2, the message names `volar shear`.

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{outputs_dir, reference_case, runs_dir};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn avl_text(name: &str) -> String {
    std::fs::read_to_string(outputs_dir().join(format!("{name}/text/vm-1.txt")))
        .unwrap()
        .replace("\r\n", "\n")
}

/// The overrides that put run case 1 of `name` at AVL's state.
fn avl_state(name: &str) -> Vec<String> {
    let ft = &reference_case(name).unwrap().forces[0];
    let mut state = vec![
        format!("--alpha={:e}", ft.scalar("Alpha").unwrap()),
        format!("--beta={:e}", ft.scalar("Beta").unwrap()),
    ];
    for (c, v) in &ft.controls {
        state.push(format!("--control={c}={v:e}"));
    }
    state
}

/// The numbers of a VM data line (`2Y/Bref`, shear, moment), or `None`
/// for any other line.
fn data(line: &str) -> Option<[f64; 3]> {
    let v: Vec<f64> = line
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    <[f64; 3]>::try_from(v).ok()
}

/// `got` against AVL's `want`: equal byte for byte, except data lines
/// where AVL printed rounding noise (shear and moment both below 1e-10
/// of the listing's largest), which keep the layout and the `2Y/Bref`.
/// Returns (lines equal, noise lines).
fn compare(what: &str, got: &str, want: &str) -> (usize, usize) {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    assert_eq!(g.len(), w.len(), "{what}");
    let peak = |k: usize| {
        w.iter()
            .filter_map(|l| data(l))
            .fold(0.0f64, |m, d| m.max(d[k].abs()))
    };
    let (shear, moment) = (peak(1), peak(2));
    assert!(shear > 0.0 && moment > 0.0, "{what}");
    let (mut exact, mut noisy) = (0, 0);
    for (k, (a, b)) in g.iter().zip(&w).enumerate() {
        if a == b {
            exact += 1;
            continue;
        }
        let (x, y) = (data(a), data(b));
        let noise = |d: Option<[f64; 3]>| {
            d.is_some_and(|d| d[1].abs() < 1e-10 * shear && d[2].abs() < 1e-10 * moment)
        };
        assert!(
            noise(x) && noise(y) && a.len() == b.len() && a[..10] == b[..10],
            "{what} line {}:\n{a}\n{b}",
            k + 1
        );
        noisy += 1;
    }
    (exact, noisy)
}

/// Lines equal to AVL's byte for byte, and noise lines, over the five
/// samples at AVL's state (with glibc).
const LINES: (usize, usize) = (650, 64);

#[test]
fn samples_at_avls_state() {
    let dir = runs_dir();
    let (mut exact, mut noisy) = (0, 0);
    for name in ["vanilla", "plane", "bd", "b737", "supra"] {
        let file = format!("{name}.avl");
        let state = avl_state(name);
        let mut args = vec!["shear", file.as_str()];
        args.extend(state.iter().map(String::as_str));
        let out = volar(&dir, &args);
        assert_eq!(out.status.code(), Some(0), "{name}: {}", text(&out.stderr));
        // T3963: where a wing goes on from another surface, and nothing else.
        let err = text(&out.stderr);
        let joints = err
            .lines()
            .filter(|l| l.contains(" goes on from the tip of "));
        let want = usize::from(["b737", "supra"].contains(&name));
        assert_eq!(
            (joints.count(), err.lines().count()),
            (want, want),
            "{name}: {err}"
        );
        let (e, n) = compare(name, &text(&out.stdout), &avl_text(name));
        exact += e;
        noisy += n;
    }
    eprintln!("{exact} lines byte for byte, {noisy} with noise");
    assert_eq!(exact + noisy, LINES.0 + LINES.1);
    if volar_testdata::GLIBC_MATH {
        assert_eq!((exact, noisy), LINES);
    }
}

#[test]
fn testdes_and_trimmed_cases() {
    let dir = runs_dir();
    // AVL's default case of testdes (zero alpha, no load): byte for byte.
    let out = volar(&dir, &["shear", "testdes.avl"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), avl_text("testdes"));
    // b737's case 1, trimmed by VOLAR itself (T759).
    let out = volar(&dir, &["shear", "b737.avl"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    compare("b737 trimmed", &text(&out.stdout), &avl_text("b737"));
    // --case all is each case in order.
    let all = volar(&dir, &["shear", "vanilla.avl", "--case", "all"]);
    assert_eq!(all.status.code(), Some(0));
    let mut each = String::new();
    for k in ["1", "2", "3", "4", "5"] {
        let out = volar(&dir, &["shear", "vanilla.avl", "--case", k]);
        assert_eq!(out.status.code(), Some(0));
        each += &text(&out.stdout);
    }
    assert_eq!(text(&all.stdout), each);
}

#[test]
fn refused_cases() {
    let dir = runs_dir();
    let out = volar(&dir, &["shear", "testdes.avl", "--case", "2"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    assert!(
        text(&out.stderr).starts_with("volar shear: "),
        "{}",
        text(&out.stderr)
    );
    let out = volar(&dir, &["shear", "testdes.avl", "--case", "0"]);
    assert_eq!(out.status.code(), Some(2));
    let out = volar(&dir, &["shear", "testdes.avl", "--control", "flap=1"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "volar shear: --control flap=1: testdes.avl has no control named \"flap\" (it has none)\n"
    );
}

/// T1312: a surface without vortex elements (`Nchordwise` 0) before the
/// wing. `volar shear` gives it zero curves between its strips' edges, and
/// the wing's curves are the ones without it. A control on it used to stop
/// every solve.
#[test]
fn surface_without_vortices() {
    let head = "T\n0.0\n0 0 0.0\n4.0 1.0 4.0\n0.0 0.0 0.0\n";
    let tail = "SURFACE\nTail\n0 1.0 4 1.0\nSECTION\n3.0 0.0 0 1 0\nCONTROL\nelevator 1 0.6 0 1 0 1\nSECTION\n3.0 1.0 0 1 0\nCONTROL\nelevator 1 0.6 0 1 0 1\n";
    let wing = "SURFACE\nWing\n4 1.0 6 1.0\nSECTION\n0.0 0.0 0 1 0\nSECTION\n0.1 2.0 0 0.6 0\n";
    let dir = std::env::temp_dir().join(format!("volar-shear-empty-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("both.avl"), format!("{head}{tail}{wing}")).unwrap();
    std::fs::write(dir.join("wing.avl"), format!("{head}{wing}")).unwrap();
    let shear = |file: &str| {
        let out = volar(&dir, &["shear", file, "--alpha", "3"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        text(&out.stdout)
    };
    let (both, wing) = (shear("both.avl"), shear("wing.avl"));
    let (a, b) = (
        both.find(" Surface:   2").unwrap(),
        wing.find(" Surface:   1").unwrap(),
    );
    let curves = |t: &str| t.lines().skip(1).map(String::from).collect::<Vec<_>>();
    assert_eq!(curves(&both[a..]), curves(&wing[b..]));
    let empty = &both[both.find(" Surface:   1").unwrap()..a];
    let limit = |name: &str| -> f64 {
        let line = empty.lines().find(|l| l.contains(name)).unwrap();
        line.split_whitespace().last().unwrap().parse().unwrap()
    };
    assert_eq!((limit("2Ymin"), limit("2Ymax")), (0.0, 0.5));
    let rows: Vec<[f64; 3]> = empty.lines().filter_map(data).collect();
    assert_eq!(rows.len(), 6);
    assert!(rows.iter().all(|r| r[1] == 0.0 && r[2] == 0.0), "{empty}");
    let _ = std::fs::remove_dir_all(dir);
}
