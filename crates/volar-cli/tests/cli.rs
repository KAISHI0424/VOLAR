//! T111: the `volar` binary's skeleton, run as a user runs it.

use assert_cmd::Command;
use predicates::prelude::*;

fn volar() -> Command {
    Command::cargo_bin("volar").unwrap()
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The `--version` text after the program name and version (T156).
const VERSION_TAIL: &str = "Rust port of AVL 3.52 (Mark Drela and Harold Youngren, MIT)
License GPL-3.0-or-later: GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>.
This is free software: you are free to change and redistribute it.
There is NO WARRANTY, to the extent permitted by law.
";

#[test]
fn version_flags() {
    volar()
        .arg("--version")
        .assert()
        .success()
        .stdout(format!("volar {VERSION}\n{VERSION_TAIL}"))
        .stderr("");
    volar()
        .arg("-V")
        .assert()
        .success()
        .stdout(format!("volar {VERSION}\n"));
    // Subcommands share the version.
    volar()
        .args(["check", "--version"])
        .assert()
        .success()
        .stdout(format!("volar-check {VERSION}\n{VERSION_TAIL}"));
    volar()
        .args(["mass", "--version"])
        .assert()
        .success()
        .stdout(format!("volar-mass {VERSION}\n{VERSION_TAIL}"));
    // The version flag wins over a missing file and needs no other argument.
    volar()
        .args(["--version", "check"])
        .assert()
        .success()
        .stdout(format!("volar {VERSION}\n{VERSION_TAIL}"));
}

#[test]
fn help_lists_every_subcommand() {
    for flag in ["--help", "-h", "help"] {
        volar()
            .arg(flag)
            .assert()
            .success()
            .stdout(predicate::str::contains("Usage: volar <COMMAND>"))
            .stdout(predicate::str::contains(
                "  check        Load a configuration (.avl) as AVL does and report its problems",
            ))
            .stdout(predicate::str::contains(
                "  mass         Print the mass summary of a mass file (.mass), as AVL's MASS command does",
            ))
            .stdout(predicate::str::contains(
                "  fmt          Print a configuration (.avl) rewritten in VOLAR's layout (every value AVL reads is kept; comments and spacing are not)",
            ))
            .stdout(predicate::str::contains(
                "  runcases     List the run cases of a run-case file (.run) as AVL reads them, in the layout AVL saves them in (OPER, S)",
            ))
            .stdout(predicate::str::contains(
                "  stl          Write the surfaces (with airfoil thickness) and bodies of a configuration (.avl) as one STL, OBJ or VTK file, a named solid each",
            ))
            .stdout(predicate::str::contains(
                "  diff-mrf     Compare two MRF files (AVL's machine-readable output) as VOLAR's tests do: equal text and layout, numbers within a tolerance",
            ))
            .stdout(predicate::str::contains(
                "  compare      Compare the results of two `volar solve --json` files, such as two versions of an airplane's: each number of both and its change",
            ))
            .stdout(predicate::str::contains(
                "  solve        Run one run case of a configuration (.avl, with the .run file beside it) and print AVL's total forces (the FT listing)",
            ))
            .stdout(predicate::str::contains(
                "  derivs       Run one run case of a configuration and print AVL's total forces and stability-axis derivatives (the ST listing), or the geometry-axis derivatives (SB) with --body",
            ))
            .stdout(predicate::str::contains(
                "  hinge        Run one run case of a configuration and print AVL's control hinge moment table (the HM listing)",
            ))
            .stdout(predicate::str::contains(
                "  modes        Trim every run case of a configuration as AVL's session does before its MODE menu, and print the eigenvalues of each case's dynamics as AVL's eigenvalue file (eig.txt) holds them",
            ))
            .stdout(predicate::str::contains(
                "  trim         Trim one run case of a configuration with AVL's Newton loop (EXEC, as OPER's X command does, also for a case that needs no trim) and print its iteration listing and the total forces (FT)",
            ))
            .stdout(predicate::str::contains(
                "  shear        Run one run case of a configuration and print AVL's shear force and bending moment along the span of each surface (the VM listing)",
            ))
            .stdout(predicate::str::contains(
                "  run          Run every run case of a run-case file (.run) on its configuration and print AVL's total forces (FT) of each, as `volar solve --case all --run FILE` does (cases whose trim fails are named on stderr)",
            ))
            .stdout(predicate::str::contains(
                "  loads        Write the aerodynamic load of every vortex, strip drag polar and body segment of a run case's solved (or trimmed) state as CSV, for a structural model (see docs/loads.md)",
            ))
            .stdout(predicate::str::contains(
                "  grid         Solve a full-factorial grid of states about a run case's state (a VOLAR addition): every combination of the --vary values, as a CSV table of the inputs (angles in radians), forces, moments and Trefftz-plane values",
            ))
            .stdout(predicate::str::contains(
                "  response     Print the time history of a run case's linear dynamics (the state-space system `volar modes` uses, about the case trimmed as AVL's session does) after a control step or doublet, or a step gust, from rest, as CSV: the time, then the twelve states",
            ))
            .stdout(predicate::str::contains(
                "  locus        Print the root locus of a run case (a VOLAR addition): the eigenvalues of its dynamics (as `volar modes` builds them) over a sweep of the flight speed, the mass, the center of gravity or a damper's gain, each mode followed from row to row, one column pair (real, imaginary) per mode",
            ))
            .stdout(predicate::str::contains(
                "  polars       Write each strip's polar over an alpha sweep (a VOLAR addition): the run case's state solved with the section polars beside the .avl file (NAME.polars) at each alpha, every strip's Reynolds and Mach number, alpha, cl, cd and cm with its table's cd and cm at that cl, as CSV",
            ))
            .stdout(predicate::str::contains(
                "  replay       Feed an AVL keystroke file (what one types after starting avl FILE) through VOLAR's replays of AVL's OPER and MODE menus and print their terminal text (a VOLAR addition); a command VOLAR does not replay stops it with exit code 2",
            ))
            .stdout(predicate::str::contains(
                "  airfoil      Write a NACA 4- or 5-digit airfoil's coordinates, for an AFILE line of a .avl file (AVL's own NACA line knows 4 digits only) (a VOLAR addition)",
            ))
            .stdout(predicate::str::contains(
                "  completions  Print a completion script for a shell: volar's subcommands, options and their values, and the controls, design variables, surfaces, run cases and sweep columns of the files on the line (docs/cli-recipes.md has the lines that install it)",
            ))
            .stdout(predicate::str::contains("  help         "));
    }
    volar()
        .args(["help", "check"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Usage: volar check [OPTIONS] <FILE>",
        ))
        .stdout(predicate::str::contains("<FILE>...  The .avl file"))
        .stdout(predicate::str::contains(
            "--json           Print the result as one JSON object, or for several files an array of them (see docs/cli-json.md)",
        ))
        .stdout(predicate::str::contains(
            "--polars <FILE>  Also check a section-polar side file against the .avl file",
        ))
        .stdout(predicate::str::contains(
            "--controls       After the report, print AVL's variable/constraint table with the D1 ... Dn control variables, as OPER first shows it",
        ));
}

#[test]
fn no_arguments_prints_help_and_fails() {
    volar()
        .assert()
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains("Usage: volar <COMMAND>"));
}

#[test]
fn usage_errors_exit_with_code_2() {
    volar()
        .arg("frobnicate")
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "error: unrecognized subcommand 'frobnicate'",
        ));
    volar()
        .arg("check")
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "error: the following required arguments were not provided:\n  <FILE>",
        ));
    volar()
        .args(["mass", "a.mass", "b.mass"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "error: unexpected argument 'b.mass'",
        ));
    volar()
        .arg("--frobnicate")
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "error: unexpected argument '--frobnicate'",
        ));
}

/// `volar mass` is implemented (T113): a missing file is a read error, not
/// "not implemented".
#[test]
fn mass_on_a_missing_file_is_a_read_error() {
    volar()
        .args(["mass", "a.mass"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::starts_with(
            "volar mass: can't read a.mass: ",
        ));
}

/// The usage lines name `volar` whatever name the program is started under
/// (`volar.exe` on Windows: there the tests above check it; here the
/// process is started with another `argv[0]`).
#[cfg(unix)]
#[test]
fn usage_names_volar_whatever_the_program_name() {
    use std::os::unix::process::CommandExt;
    let bin = assert_cmd::cargo::cargo_bin("volar");
    let run = |args: &[&str]| {
        std::process::Command::new(&bin)
            .arg0("renamed-volar.exe")
            .args(args)
            .output()
            .unwrap()
    };
    let out = run(&[]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("Usage: volar <COMMAND>"), "{err}");
    assert!(!err.contains("renamed"), "{err}");
    let help = String::from_utf8(run(&["help", "check"]).stdout).unwrap();
    assert!(help.contains("Usage: volar check "), "{help}");
    assert!(!help.contains("renamed"), "{help}");
}
