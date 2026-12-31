//! Flap tables from a section-polar side file (T1594): lines
//! `flap CONTROL, DEG = FILE; DEG = FILE; ...` beside
//! [`crate::polar::read_side_file`]'s, one polar file per deflection
//! (degrees, increasing) of the control, for
//! [`crate::decamber::flapped_sections`]. Not in AVL.

use std::path::Path;

use volar_io::avl::AvlFile;
use volar_io::polar_side::FlapLines;
pub use volar_io::polar_side::{FLAP_KEYWORD, FlapLineProblem};

use crate::decamber::FlapTable;
use crate::polar::{SideFileError, SpanPolars, read_lines};

/// Where docs/stall.md says what a stall without a flap table gets wrong.
pub const WITHOUT_FLAP_TABLE: &str =
    "https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md#without-a-flap-table";

/// The least deflection of a strip, degrees, that counts as turned (T3768): a trim
/// tab's fraction of a degree moves the stall by as little.
pub const TURNED: f64 = 1.0;

/// A control's flap table read from a side file.
#[derive(Debug, Clone, PartialEq)]
pub struct SideFlap {
    /// The control, from 0 in [`AvlFile::control_names`]' order.
    pub control: usize,
    /// Its polars per deflection.
    pub table: FlapTable,
}

/// [`crate::polar::read_side_file`] of a side file that may also hold flap lines, and
/// their tables in line order.
///
/// # Errors
/// [`SideFileError`], for the first line that is refused.
pub fn read_side_file_with_flaps(
    text: &str,
    file: &AvlFile,
    dir: &Path,
) -> Result<(SpanPolars, Vec<SideFlap>), SideFileError> {
    read_lines(text, file, dir, FlapLines::Read)
}

/// The side-file line that gives the control `control` a flap table: each
/// deflection (degrees) with its polar file's name. `None` for a line that
/// would not read back: no deflection, one that is not finite, a name that
/// is empty, starts or ends with a space, or, for a file, holds a comma or a
/// semicolon.
#[must_use]
pub fn write_flap_line(control: &str, polars: &[(f64, &str)]) -> Option<String> {
    let plain = |n: &str| !n.is_empty() && n.trim() == n && !n.contains(['\n', '\r']);
    let entries: Option<Vec<String>> = polars
        .iter()
        .map(|&(degrees, name)| {
            let fits = degrees.is_finite() && plain(name) && !name.contains([',', ';']);
            fits.then(|| format!("{degrees} = {name}"))
        })
        .collect();
    let entries = entries.filter(|e| !e.is_empty() && plain(control))?;
    Some(format!(
        "{FLAP_KEYWORD} {control}, {}\n",
        entries.join("; ")
    ))
}
