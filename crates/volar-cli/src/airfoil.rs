//! `volar airfoil DIGITS`: a NACA 4- or 5-digit section as the coordinate
//! file an `AFILE` line reads (task T2575).

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use volar_geom::naca_airfoil::Naca;
use volar_geom::naca_shape::TrailingEdge;

/// Runs `volar airfoil`. Exit code 1, with nothing written, for digits that
/// name no section, a `thickness` (in percent) no section has, an output file that exists (without `force`) or one that
/// can't be written.
pub fn run(
    designation: &str,
    thickness: Option<f64>,
    output: Option<&Path>,
    n: usize,
    closed_te: bool,
    force: bool,
) -> ExitCode {
    let fail = |message: String| {
        volar_cli::tell_line!("volar airfoil: {message}");
        ExitCode::FAILURE
    };
    let naca = match Naca::parse(designation).and_then(|s| match thickness {
        Some(t) => s.with_thickness(t),
        None => Ok(s),
    }) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let te = if closed_te {
        TrailingEdge::Closed
    } else {
        TrailingEdge::Open
    };
    let text = naca.file_text(n, te);
    let Some(out) = output else {
        return match volar_cli::output::out().write_all(text.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    };
    let name = out.display();
    if !force && std::fs::symlink_metadata(out).is_ok() {
        return fail(format!("{name} exists; add --force to replace it"));
    }
    if let Err(e) = volar_cli::output::write_file(out, &text, true) {
        return fail(format!("can't write {name}: {e}"));
    }
    volar_cli::tell_line!(
        "volar airfoil: wrote {name}: {}, {} points",
        naca.name(),
        2 * n - 1
    );
    ExitCode::SUCCESS
}
