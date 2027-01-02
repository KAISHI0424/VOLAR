//! T350: `volar solve FILE.avl [--case N]` prints AVL's total-forces
//! listing (`FT`) of one run case (trimmed by EXEC's Newton loop when its
//! variables are not all set directly, T759).
//!
//! - testdes case 1: the listing equals AVL's own text listing byte for
//!   byte (`reference/outputs/testdes/text/ft-1.txt`).
//! - Every run case of every sample with reference outputs is run: an
//!   case prints a listing whose every number is AVL's (from
//!   the full-precision MRF file `ft-N.txt`) rounded as printed, wherever
//!   a fresh solve is what AVL's session computed (the bodies' setup
//!   about the case's own reference point, see T098); the 46 cases that
//!   need trim converge from a fresh session's state to AVL's numbers
//!   too; the case after the last fails with "does not exist".
//! - Without a `.run` file: AVL's one default case (exit 0), and case 2
//!   doesn't exist. A `.run` file with a blank value stops (exit 1); one
//!   with a value that is not a number warns and solves the default case.
//! - A missing file and a refused file exit 1; `--case 0` exits 2.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_io::case::RunFile;
use volar_io::run::tables::Parameter;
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

#[test]
fn testdes_equals_avls_listing() {
    let out = volar(&runs_dir(), &["solve", "testdes.avl"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stderr), "");
    let want = std::fs::read_to_string(outputs_dir().join("testdes/text/ft-1.txt"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(text(&out.stdout), want);
    // --case 1 is the default.
    let one = volar(&runs_dir(), &["solve", "testdes.avl", "--case", "1"]);
    assert_eq!(one.stdout, out.stdout);
}

/// The `label = value` pairs of a listing, in order.
fn pairs(listing: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in listing.lines() {
        // Titles are free text (a title may hold `=`).
        let t = line.trim_start();
        if t.starts_with("Configuration:") || t.starts_with("Run case:") {
            continue;
        }
        // Fortran may print a value right after `=` (`Xref =-0.50000E-01`).
        let mut rest = line;
        let mut label = String::new();
        while let Some(eq) = rest.find('=') {
            label.push_str(&rest[..eq]);
            let after = rest[eq + 1..].trim_start();
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            let value = &after[..end];
            out.push((
                label.split_whitespace().collect::<Vec<_>>().join(" "),
                value.to_string(),
            ));
            label.clear();
            rest = &after[end..];
        }
    }
    out
}

/// Half a unit in the last printed digit of `token`.
fn half_unit(token: &str) -> f64 {
    let (mantissa, exp) = match token.split_once(['E', 'e']) {
        Some((m, e)) => (m, e.parse::<i32>().unwrap()),
        None => (token, 0),
    };
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len()) as i32;
    0.5 * 10f64.powi(exp - decimals)
}

/// Checks every number of `listing` against AVL's MRF values; returns how
/// many numbers were compared.
fn check_numbers(what: &str, listing: &str, avl: &volar_testdata::MrfFile) -> usize {
    let mut n = 0;
    let mut controls = avl.controls.iter().chain(avl.designs.iter());
    for (label, token) in pairs(listing) {
        let got: f64 = token
            .parse()
            .unwrap_or_else(|_| panic!("{what}: {label} = {token}"));
        let key = match label.as_str() {
            "# Surfaces" => "# surfaces",
            "# Strips" => "# strips",
            "# Vortices" => "# vortices",
            other => other,
        };
        let want = match avl.scalar(key) {
            Some(v) => v,
            None => {
                // Controls, then design variables, in order.
                let (name, v) = controls
                    .next()
                    .unwrap_or_else(|| panic!("{what}: no AVL value for {label}"));
                assert_eq!(name, &label, "{what}");
                *v
            }
        };
        let tol = half_unit(&token) * (1.0 + 1e-9) + 1e-10 * want.abs().max(1.0);
        assert!(
            (got - want).abs() <= tol,
            "{what}: {label} = {token}, AVL {want:e}"
        );
        n += 1;
    }
    assert!(controls.next().is_none(), "{what}: listed every control");
    n
}

/// The warning lines `volar check` prints for `file` (also `volar solve`'s
/// first lines on stderr), without its notes for `--rate-terms` (T2761),
/// which `volar solve` doesn't take, on a wake near a tail (T2675),
/// on uneven strips at a joint (T3968), on listed slopes (T3129) and on a
/// section without an airfoil (T3631).
fn warnings(dir: &Path, file: &str) -> String {
    let out = volar(dir, &["check", file]);
    text(&out.stdout)
        .lines()
        .filter(|l| {
            l.starts_with(&format!("{file}:"))
                && (l.contains(": warning: ") || l.contains(": note: "))
                && !l.contains(": note: all ")
                && !l.contains(": note: the wake of ")
                && !l.contains(": note: the strips of ")
                && !l.contains(": note: iYsym and ")
                && !l.contains(" no airfoil, though the surface has cambered ones: ")
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

fn samples() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(outputs_dir())
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            let name = p.file_name()?.to_str()?.to_string();
            (p.join("ft-1.txt").exists() && runs_dir().join(format!("{name}.avl")).exists())
                .then_some(name)
        })
        .collect();
    out.sort();
    out
}

#[test]
fn every_reference_run_case() {
    let dir = runs_dir();
    let (mut compared, mut stale, mut trimmed, mut numbers) = (0, 0, 0, 0);
    for name in samples() {
        let file = format!("{name}.avl");
        let reference = reference_case(&name).unwrap();
        let case = volar_io::case::load(&dir.join(&file)).unwrap();
        let nrun = reference.forces.len();
        let warnings = warnings(&dir, &file);
        for k in 1..=nrun {
            let what = format!("{name} case {k}");
            let out = volar(&dir, &["solve", &file, "--case", &k.to_string()]);
            let err = text(&out.stderr);
            // The .avl file's warnings come first.
            assert!(err.starts_with(&warnings), "{what}: {err}");
            let err = err[warnings.len()..].to_string();
            // T759: a case that needs trim runs EXEC's Newton loop.
            let needs_trim = matches!(
                volar_aero::operating_point(
                    &case.run,
                    &case.avl.header,
                    case.avl.control_names().len(),
                    k - 1,
                    volar_aero::AxisOptions::default()
                ),
                Err(volar_aero::DirectError::Trimmed { .. })
            );
            trimmed += usize::from(needs_trim);
            assert_eq!(out.status.code(), Some(0), "{what}: {err}");
            assert_eq!(err, "", "{what}");
            let own_ref = match &case.run {
                RunFile::Read { tables, .. } => {
                    let p = &tables.parval[k - 1];
                    [
                        p[Parameter::XCg as usize],
                        p[Parameter::YCg as usize],
                        p[Parameter::ZCg as usize],
                    ]
                }
                _ => case.avl.header.xyz_ref,
            };
            let session = volar_aero::session_body_reference(&case.run, &case.avl.header, k - 1);
            if !case.avl.bodies.is_empty() && session != Some(own_ref) {
                // AVL's session kept an earlier case's body setup (T098):
                // that moves the rate derivatives (ST), not these totals.
                stale += 1;
            }
            numbers += check_numbers(&what, &text(&out.stdout), &reference.forces[k - 1]);
            compared += 1;
        }
        let past = volar(&dir, &["solve", &file, "--case", &(nrun + 1).to_string()]);
        assert_eq!(past.status.code(), Some(1), "{name}");
        assert!(past.stdout.is_empty());
        let source = match case.run {
            RunFile::Read { .. } => format!("{name}.run"),
            _ => format!("{name}.avl (no run-case file read: AVL's one default case)"),
        };
        assert_eq!(
            text(&past.stderr)[warnings.len()..],
            format!(
                "volar solve: {source}: run case {} does not exist ({nrun} read)\n",
                nrun + 1
            ),
            "{name}"
        );
    }
    // All 89 reference cases, 46 of them trimmed by EXEC's Newton loop
    // (T759); 12 (bd2 and bdc cases 2-7) ran in AVL's session with an
    // earlier case's body setup, which leaves these totals unchanged.
    assert_eq!((compared, stale, trimmed, numbers), (89, 12, 46, 3158));
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-solve-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    d
}

#[test]
fn without_a_run_file_the_default_case() {
    let dir = scratch("default");
    let out = volar(&dir, &["solve", "vanilla.avl"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "");
    let listing = text(&out.stdout);
    assert!(listing.contains("\n Run case:  -unnamed-  "), "{listing}");
    // RUNINI's case: zero angles, rates and deflections; the .avl file's
    // Mach number and reference point.
    let p = pairs(&listing);
    let get = |k: &str| p.iter().find(|x| x.0 == k).unwrap().1.clone();
    assert_eq!(get("Alpha"), "0.00000");
    assert_eq!(get("Mach"), "0.000");
    assert_eq!(get("Xref"), "0.50000");
    for c in ["flap", "aileron", "elevator", "rudder"] {
        assert_eq!(get(c), "0.00000", "{c}");
    }
    let two = volar(&dir, &["solve", "vanilla.avl", "--case", "2"]);
    assert_eq!(two.status.code(), Some(1));
    assert_eq!(
        text(&two.stderr),
        "volar solve: vanilla.avl (no run-case file read: AVL's one default case): run case 2 \
         does not exist (1 read)\n"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// vanilla.run with the first `beta` value line replaced by `to`.
fn vanilla_run_with_beta(to: &str) -> Vec<u8> {
    let run = std::fs::read(runs_dir().join("vanilla.run")).unwrap();
    let mut lines: Vec<&[u8]> = run.split_inclusive(|&b| b == b'\n').collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with(b" beta      ="))
        .unwrap();
    let new = format!("{to}\n");
    lines[at] = new.as_bytes();
    lines.concat()
}

#[test]
fn run_files_avl_stops_on_or_gives_up() {
    let dir = scratch("runfile");
    std::fs::write(
        dir.join("vanilla.run"),
        vanilla_run_with_beta(" beta      ="),
    )
    .unwrap();
    let out = volar(&dir, &["solve", "vanilla.avl"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        text(&out.stderr),
        "vanilla.run:16: error: a blank value or run-case index; AVL 3.52 stops with \
         \"Fortran runtime error: End of file\"\n"
    );
    // A value that is not a number: AVL reads no case from the file and
    // runs its default one, as without the file.
    std::fs::write(
        dir.join("vanilla.run"),
        vanilla_run_with_beta(" beta      =   abc"),
    )
    .unwrap();
    let out = volar(&dir, &["solve", "vanilla.avl"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stderr),
        "vanilla.run:16: warning: not a number: beta      =   abc; AVL 3.52 reads no run \
         cases from the file and uses its default one\n"
    );
    std::fs::remove_file(dir.join("vanilla.run")).unwrap();
    let plain = volar(&dir, &["solve", "vanilla.avl"]);
    assert_eq!(out.stdout, plain.stdout);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn input_and_usage_errors() {
    let dir = scratch("errors");
    std::fs::write(dir.join("refused.avl"), "Title\n").unwrap();
    let out = volar(&dir, &["solve", "missing.avl"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).starts_with("volar solve: can't read missing.avl: "),
        "{}",
        text(&out.stderr)
    );
    let out = volar(&dir, &["solve", "refused.avl"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    // The same error as `volar check`'s.
    let check = volar(&dir, &["check", "refused.avl"]);
    assert_eq!(out.stderr, check.stderr);
    for bad in ["--case=0", "--case=-1", "--case=x"] {
        let out = volar(&dir, &["solve", "vanilla.avl", bad]);
        assert_eq!(out.status.code(), Some(2), "{bad}");
        assert!(
            text(&out.stderr).contains("must be a whole number from 1 up"),
            "{bad}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
