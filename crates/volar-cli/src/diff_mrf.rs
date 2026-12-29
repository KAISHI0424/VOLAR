//! `volar diff-mrf A B [--tol X]` (task T718): compares two MRF files as
//! VOLAR's tests compare its MRF output with AVL's, and prints the line with
//! the largest number difference.

use std::path::Path;
use std::process::ExitCode;

use volar_cli::mrf_diff::{Mismatch, compare};

/// Runs `volar diff-mrf`: exit 0 when the files agree within `tol`, 1 when
/// they differ or can't be read.
pub fn run(a: &Path, b: &Path, tol: f64) -> ExitCode {
    let read = |p: &Path| {
        volar_io::text::read_text(p)
            .map_err(|e| volar_cli::tell_line!("volar diff-mrf: can't read {}: {e}", p.display()))
    };
    let (Ok(ta), Ok(tb)) = (read(a), read(b)) else {
        return ExitCode::FAILURE;
    };
    let (na, nb) = (a.display(), b.display());
    match compare(&ta, &tb) {
        Ok(s) => {
            match s.worst {
                Some(w) => volar_cli::say_line!(
                    "line {}: {:e} vs {:e}, {:.2e} of the line's largest",
                    w.line,
                    w.a,
                    w.b,
                    w.err
                ),
                None => volar_cli::say_line!("every number is equal"),
            }
            let over = s.worst.is_some_and(|w| w.err > tol);
            volar_cli::say_line!(
                "{na} and {nb} {} {tol:e}: {} lines, {} numbers",
                if over {
                    "differ by more than"
                } else {
                    "agree to"
                },
                s.lines,
                s.numbers
            );
            if over {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(m) => {
            let line_of = |t: &str, l: usize| t.lines().nth(l - 1).unwrap_or("").to_string();
            match m {
                Mismatch::Lines { a: la, b: lb } => {
                    volar_cli::say_line!("{na} has {la} lines, {nb} has {lb}");
                }
                Mismatch::Layout { line } | Mismatch::Text { line } => {
                    let what = if matches!(m, Mismatch::Layout { .. }) {
                        "the numbers stand at different places"
                    } else {
                        "the text differs"
                    };
                    volar_cli::say_line!(
                        "line {line}: {what}\n< {}\n> {}",
                        line_of(&ta, line),
                        line_of(&tb, line)
                    );
                }
            }
            ExitCode::FAILURE
        }
    }
}
