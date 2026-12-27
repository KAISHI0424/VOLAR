//! Reader for airfoil and body coordinate files (`AFILE`, `BFILE`).
//!
//! Reads files exactly as AVL's `READBL` does (with one element), so VOLAR sees the
//! same points:
//!
//! - If the first line contains any character other than `0-9 - + . , E D e d` and
//!   blanks, it is the name; otherwise the file has no name line.
//! - After a name, a line with 4 numbers is an (ignored) grid-domain line.
//! - Coordinates are read as x, y pairs with the exact list-directed `READ`
//!   rules: a pair may span lines, blank lines are skipped, and text after the
//!   pair on its line is ignored.
//! - An `x = 999.0` line ends the element.
//! - Points in clockwise order (negative area) are reversed to counter-clockwise.
//!
//! See [`read_coordinates`] for the details and the errors.
//!
//! Lednicer-format files (a line with the upper and lower point counts after the
//! name) are not understood by AVL: it reads the counts as a point. VOLAR reads them
//! the same way, so results still match AVL, and reports the format in
//! [`CoordinateFile::format`] so callers can warn.

use crate::lexer::LexError;
use crate::userio::{GetfltError, RecordsError, getflt, read_reals_from_records};
use crate::warning::Warning;

/// AVL's limit on points per airfoil or body file (`IBX`); AVL stops on bigger files.
pub const AVL_MAX_POINTS: usize = 300;

/// How the file is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordFormat {
    /// Coordinates only, no name line.
    Plain,
    /// A name line, then coordinates in one loop (Selig format).
    Selig,
    /// A name line, then upper/lower point counts (Lednicer format). AVL misreads these.
    Lednicer,
}

/// The contents of a coordinate file, as AVL uses them.
#[derive(Debug, Clone, PartialEq)]
pub struct CoordinateFile {
    /// The name line, if any (trailing blanks removed).
    pub name: Option<String>,
    /// x, y points in counter-clockwise order (as AVL leaves them).
    pub points: Vec<[f64; 2]>,
    /// Detected layout.
    pub format: CoordFormat,
    /// `true` if the points were given clockwise and have been reversed.
    pub reversed: bool,
    /// Warnings: a name line whose 80-byte cut falls inside a UTF-8
    /// character, which VOLAR drops.
    pub warnings: Vec<Warning>,
    /// The file starts with a UTF-8 byte order mark and has no name line, so
    /// AVL takes its first line of numbers for the name (T3213).
    pub mark_hides_point: bool,
}

impl CoordinateFile {
    /// `true` if AVL would refuse this file for having too many points.
    pub fn exceeds_avl_limit(&self) -> bool {
        self.points.len() > AVL_MAX_POINTS
    }
}

const NUMERIC_CHARS: &str = "0123456789-+.,EDed ";

/// Length of READBL's `LINE` buffer and of AVL's airfoil name (`CHARACTER*80`).
const LINE_LENGTH: usize = 80;

/// Read a coordinate file's text exactly as AVL's `READBL` reads it with one
/// element (`NBX = 1`):
///
/// - The first 80 bytes of the first line decide whether it is a name:
///   any character other than `0-9 - + . , E D e d` and blanks makes it one,
///   and the name is those 80 bytes. In UTF-8 text the cut can fall inside
///   a character: AVL keeps its first bytes, which are not text; VOLAR drops
///   it from the name, with a warning.
/// - After a name, `GETFLT` reads up to 4 numbers from the first 80
///   bytes of the second line; with 4 of them it is a grid-domain line,
///   otherwise the coordinates start on the second line. A character the
///   cut falls inside is kept whole there (AVL's partial bytes are not a
///   number, and neither is it).
/// - Each `x, y` pair is one list-directed `READ` ([`read_reals_from_records`]):
///   a pair may span lines, blank lines are skipped, the rest of the last line
///   read is ignored, and a null value keeps the previous pair's value.
/// - `x = 999.0` ends the element; a second `999.0` makes AVL ignore the
///   whole file (no points), and any point after the first one makes AVL stop.
/// - Points in clockwise order (negative area) are reversed.
///
/// Errors: a bad number (AVL's "File READ error", after which it ignores the
/// file), and the cases where AVL stops with a runtime error or `STOP`
/// (an empty file, a name line with no second line, a null value before any
/// value was read, points after the end marker). A file with more than
/// [`AVL_MAX_POINTS`] points is read in full; [`CoordinateFile::exceeds_avl_limit`]
/// tells that AVL would stop on it.
// Ported from AVL 3.52 airutil.f: READBL (one element)
pub fn read_coordinates(text: &str) -> Result<CoordinateFile, LexError> {
    coordinates(text, false)
}

/// [`read_coordinates`] on a file's bytes, read as AVL reads them (see
/// [`crate::text`]): UTF-8, or any other text as Latin-1, one character
/// per byte. Either way the 80-byte name and domain lines count bytes, as
/// AVL's do.
pub fn read_coordinates_bytes(bytes: &[u8]) -> Result<CoordinateFile, LexError> {
    let d = crate::text::decode(bytes);
    coordinates(&d.text, d.latin1)
}

/// [`coordinates_in`], with what a byte order mark does to the file (T3213).
fn coordinates(text: &str, latin1: bool) -> Result<CoordinateFile, LexError> {
    use crate::text::{Mark, mark};
    let read = coordinates_in(text, latin1);
    match mark(text) {
        None => read,
        // The lines are no numbers to AVL.
        Some(Mark::Utf16) => read.map_err(|mut e| {
            if is_file_read_error(&e) {
                e.message = format!("{} {READ_ERROR_TAG}", Mark::Utf16.message());
            }
            e
        }),
        Some(Mark::Utf8) => read.map(|mut f| {
            let first = crate::lexer::records(text).next().unwrap_or_default();
            let rest = first.trim_start_matches(['\u{feff}', '\u{ef}', '\u{bb}', '\u{bf}']);
            if !rest.trim().is_empty() && rest.chars().all(|c| NUMERIC_CHARS.contains(c)) {
                f.mark_hides_point = true;
            }
            f
        }),
    }
}

fn coordinates_in(text: &str, latin1: bool) -> Result<CoordinateFile, LexError> {
    let lines: Vec<&str> = crate::lexer::records(text).collect();
    let err = |line: usize, column: usize, message: String| LexError {
        line,
        column,
        message,
    };
    let Some(first) = lines.first() else {
        return Err(err(
            1,
            1,
            "the file is empty (AVL stops with a runtime error)".into(),
        ));
    };

    // A character the cut falls inside is not numeric to AVL either.
    let (cut, split) = crate::lexer::avl_cut(first, LINE_LENGTH, latin1);
    let head = &first[..cut];
    let labeled = split.is_some() || head.chars().any(|c| !NUMERIC_CHARS.contains(c));
    let mut warnings = Vec::new();
    let (name, start, format) = if labeled {
        let Some(second) = lines.get(1) else {
            return Err(err(
                1,
                1,
                "the file ends after the name line (AVL stops with a runtime error)".into(),
            ));
        };
        let mut a = [0.0; 4];
        let n = getflt(&second[..cut_keeping(second, latin1)], &mut a, 4).map_err(|e| match e {
            GetfltError::NotANumber { column, text } => err(
                2,
                column,
                format!("expected a number, found '{text}' {READ_ERROR_TAG}"),
            ),
            GetfltError::PastEnd { column, .. } => err(
                2,
                column,
                "a field AVL counts but cannot read (AVL stops with a runtime error)".into(),
            ),
        })?;
        let lednicer = n == 2 && a[..2].iter().all(|&v| v > 1.5 && v.fract() == 0.0);
        let format = if lednicer {
            CoordFormat::Lednicer
        } else {
            CoordFormat::Selig
        };
        let start = if n < 4 { 1 } else { 2 };
        let name = match split {
            Some((c, kept, len)) => {
                warnings.push(Warning {
                    line: 1,
                    message: format!(
                        "the name line is longer than {LINE_LENGTH} bytes; AVL cuts it inside \
                         '{c}' (keeping {kept} of its {len} UTF-8 bytes, which are not text); \
                         VOLAR drops that character"
                    ),
                });
                // AVL's name ends with the partial bytes, so blanks before
                // them stay in it.
                head.to_string()
            }
            None => head.trim_end_matches(' ').to_string(),
        };
        (Some(name), start, format)
    } else {
        (None, 0, CoordFormat::Plain)
    };

    // READ(LU,*,END=56,ERR=99) XBT, YBT until the end of the file.
    let mut points = Vec::new();
    let mut xy: [Option<f64>; 2] = [None, None];
    let mut pos = start;
    let mut ended = false; // the 999.0 marker was read (AVL's N = 2)
    loop {
        let (fields, used) = match read_reals_from_records(&lines[pos..], 2) {
            Ok(r) => r,
            Err(RecordsError::End) => break,
            Err(RecordsError::NotANumber {
                record,
                column,
                text,
            }) => {
                return Err(err(
                    pos + record + 1,
                    column,
                    format!("expected a number, found '{text}' {READ_ERROR_TAG}"),
                ));
            }
        };
        let line = pos + fields[1].record + 1;
        for (v, f) in xy.iter_mut().zip(&fields) {
            if f.value.is_some() {
                *v = f.value;
            }
        }
        let (Some(x), Some(y)) = (xy[0], xy[1]) else {
            return Err(err(
                line,
                1,
                "an empty value before any number was read (AVL would use an undefined value)"
                    .into(),
            ));
        };
        pos += used;
        if x == 999.0 {
            if ended {
                // A second end marker: AVL's READBL returns NBL = 0.
                points.clear();
                break;
            }
            ended = true;
            continue;
        }
        if ended {
            return Err(err(
                line,
                1,
                "points after the 999.0 end marker (AVL stops: multi-element files are not supported)"
                    .into(),
            ));
        }
        points.push([x, y]);
    }

    // Shoelace area; clockwise points are reversed.
    let area: f64 = points
        .windows(2)
        .map(|w| {
            let (rx, ry) = (w[1][0] + w[0][0], w[1][1] + w[0][1]);
            let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            0.25 * (rx * dy - ry * dx)
        })
        .sum();
    let reversed = area < 0.0;
    if reversed {
        points.reverse();
    }

    Ok(CoordinateFile {
        name,
        points,
        format,
        reversed,
        warnings,
        mark_hides_point: false,
    })
}

/// Where READBL's 80-byte `LINE` ends `line`, keeping a character the cut
/// falls inside whole.
fn cut_keeping(line: &str, latin1: bool) -> usize {
    match crate::lexer::avl_cut(line, LINE_LENGTH, latin1) {
        (b, Some((c, ..))) => b + c.len_utf8(),
        (b, None) => b,
    }
}

/// Whether `e`, from [`read_coordinates`], is a bad number: AVL's "File READ
/// error", after which `READBL` returns no points (rather than stopping).
pub fn is_file_read_error(e: &LexError) -> bool {
    e.message.ends_with(READ_ERROR_TAG)
}

/// The end of every [`read_coordinates`] error that is AVL's "File READ error".
const READ_ERROR_TAG: &str = "(AVL: File READ error)";

/// Read a body shape file (`BFILE`): the same format as an airfoil file, giving the
/// body's side view (upper and lower outline, x along the body).
///
/// AVL drops a body whose file can't be read or has 2 points or fewer, so that is
/// an error here.
// Ported from AVL 3.52 ainput.f: INPUT (BFILE: IF(NB.LE.2) 'Body not defined')
pub fn read_body_shape(text: &str) -> Result<CoordinateFile, LexError> {
    let f = read_coordinates(text)?;
    if f.points.len() <= 2 {
        return Err(LexError {
            line: crate::lexer::records(text).count().max(1),
            column: 1,
            message: format!(
                "a body shape needs more than 2 points, found {}",
                f.points.len()
            ),
        });
    }
    Ok(f)
}

/// Read a coordinate file from disk. `name` is taken relative to `dir`, the folder
/// of the `.avl` file, unless it is absolute.
pub fn read_coordinate_file(
    dir: &std::path::Path,
    name: &str,
) -> std::io::Result<Result<CoordinateFile, LexError>> {
    let bytes = std::fs::read(dir.join(name))?;
    Ok(read_coordinates_bytes(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELIG: &str = "TEST FOIL\n 1.0 0.0\n 0.5 0.05\n 0.0 0.0\n 0.5 -0.04\n 1.0 0.0\n";

    #[test]
    fn reads_selig_file() {
        let f = read_coordinates(SELIG).unwrap();
        assert_eq!(f.name.as_deref(), Some("TEST FOIL"));
        assert_eq!(f.format, CoordFormat::Selig);
        assert_eq!(f.points.len(), 5);
        assert_eq!(f.points[1], [0.5, 0.05]);
        assert!(!f.reversed);
    }

    #[test]
    fn reads_plain_file() {
        let f = read_coordinates(" 1.0 0.0\n 0.0 0.0\n 1.0 -0.1\n").unwrap();
        assert_eq!(f.name, None);
        assert_eq!(f.format, CoordFormat::Plain);
        assert_eq!(f.points.len(), 3);
    }

    #[test]
    fn reverses_clockwise_points() {
        let cw = "CW\n 1.0 0.0\n 0.5 -0.04\n 0.0 0.0\n 0.5 0.05\n 1.0 0.0\n";
        let f = read_coordinates(cw).unwrap();
        assert!(f.reversed);
        assert_eq!(f.points[1], [0.5, 0.05]);
    }

    #[test]
    fn pairs_may_span_lines_and_skip_blanks() {
        let f =
            read_coordinates("N\n1.0\n0.0 junk-is-ignored\n\n0.0, 0.0\n0.5 -0.1 7 8\n").unwrap();
        assert_eq!(f.points, [[1.0, 0.0], [0.0, 0.0], [0.5, -0.1]]);
    }

    #[test]
    fn domain_line_is_skipped() {
        let f = read_coordinates("N\n-1 2 -1 1\n1 0\n0 0\n").unwrap();
        assert_eq!(f.points, [[1.0, 0.0], [0.0, 0.0]]);
    }

    #[test]
    fn end_marker_and_multiple_elements() {
        let f = read_coordinates("N\n1 0\n0 0\n999.0 999.0\n").unwrap();
        assert_eq!(f.points.len(), 2);
        let e = read_coordinates("N\n1 0\n0 0\n999 999\n1 0\n").unwrap_err();
        assert_eq!(e.line, 5);
    }

    #[test]
    fn lednicer_is_detected_and_read_like_avl() {
        let f =
            read_coordinates("NACA X\n3. 3.\n\n0 0\n0.5 0.1\n1 0\n\n0 0\n0.5 -0.1\n1 0\n").unwrap();
        assert_eq!(f.format, CoordFormat::Lednicer);
        // AVL takes the counts line as a point.
        assert!(f.points.contains(&[3.0, 3.0]));
    }

    #[test]
    fn name_detection_uses_avl_characters() {
        // "DEE" only has characters AVL counts as numeric, so it's not a name,
        // and reading it as a number then fails, as in AVL.
        assert!(read_coordinates("DEE\n1 0\n").is_err());
        assert!(read_coordinates("").is_err());
    }

    #[test]
    fn bad_number_reports_line() {
        let e = read_coordinates("N\n1 0\nx 0\n").unwrap_err();
        assert_eq!(e.line, 3);
    }

    fn sample(name: &str) -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../reference/avl-3.52/runs")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn reads_sample_airfoils() {
        let f = read_coordinates(&sample("sd7037.dat")).unwrap();
        assert_eq!(f.name.as_deref(), Some("SD7037"));
        assert_eq!(f.format, CoordFormat::Selig);
        assert!(f.points.len() > 50);
        let f = read_coordinates(&sample("d8f0c.dat")).unwrap();
        assert_eq!(f.format, CoordFormat::Plain);
    }

    #[test]
    fn reads_sample_body_files() {
        let bd = read_body_shape(&sample("fuseBD.dat")).unwrap();
        assert_eq!(bd.name.as_deref(), Some("BubbleDancer fuselage"));
        assert_eq!(bd.points[0], [24.168_69, 0.388_517]);
        assert!(bd.points.len() > 20);
        let supra = read_body_shape(&sample("fuseSupra.dat")).unwrap();
        assert_eq!(supra.name.as_deref(), Some("_F3J Fuse"));
        assert!(supra.points.len() > 20);
        // Points are counter-clockwise after reading, as AVL leaves them.
        for f in [&bd, &supra] {
            let area: f64 = f
                .points
                .windows(2)
                .map(|w| {
                    (w[1][0] + w[0][0]) * (w[1][1] - w[0][1])
                        - (w[1][1] + w[0][1]) * (w[1][0] - w[0][0])
                })
                .sum();
            assert!(area >= 0.0);
        }
    }

    #[test]
    fn body_needs_more_than_two_points() {
        assert!(read_body_shape("B\n1 0\n0 0\n").is_err());
        assert!(read_body_shape("B\n1 0\n0 0.1\n0 -0.1\n").is_ok());
    }

    #[test]
    fn reads_files_relative_to_the_avl_folder() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
        let f = read_coordinate_file(&dir, "sd7037.dat").unwrap().unwrap();
        assert_eq!(f.name.as_deref(), Some("SD7037"));
        assert!(read_coordinate_file(&dir, "no-such-file.dat").is_err());
    }

    #[test]
    fn reads_every_sample_airfoil_file() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/avl-3.52/runs");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            // w04.dat and w10.dat are wing data tables, not coordinate files.
            if !name.ends_with(".dat") || name == "w04.dat" || name == "w10.dat" {
                continue;
            }
            let f = read_coordinates(&std::fs::read_to_string(&p).unwrap())
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(f.points.len() > 10, "{name}");
            assert!(!f.exceeds_avl_limit(), "{name}");
            assert_ne!(f.format, CoordFormat::Lednicer, "{name}");
            n += 1;
        }
        assert_eq!(n, 35);
    }

    /// T288: non-ASCII text gives no warning (the 80-byte limits count
    /// bytes, as AVL's do); ASCII none either.
    #[test]
    fn non_ascii_text_gives_no_warning() {
        assert!(read_coordinates(SELIG).unwrap().warnings.is_empty());
        let f = read_coordinates("Profil \u{e9}\n1 0\n0 0\n1 -0.1 ! \u{221e}\n").unwrap();
        assert_eq!(f.points.len(), 3);
        assert!(f.warnings.is_empty());
        assert_eq!(f.name.as_deref(), Some("Profil \u{e9}"));
    }

    /// T288: the name is the first 80 bytes; a character the cut falls
    /// inside is dropped with the exact warning, and blanks before it stay.
    #[test]
    fn the_name_is_80_bytes() {
        let e = "\u{e9}";
        let f = read_coordinates(&format!("{}\n1 0\n0 0\n", e.repeat(50))).unwrap();
        assert_eq!(f.name, Some(e.repeat(40)));
        assert!(f.warnings.is_empty());
        let f = read_coordinates(&format!("a{}\n1 0\n0 0\n", e.repeat(40))).unwrap();
        assert_eq!(f.name, Some(format!("a{}", e.repeat(39))));
        assert_eq!(
            f.warnings,
            [Warning::new(
                1,
                "the name line is longer than 80 bytes; AVL cuts it inside '\u{e9}' (keeping 1 \
                 of its 2 UTF-8 bytes, which are not text); VOLAR drops that character"
            )]
        );
        let f = read_coordinates(&format!("x{}{e}\n1 0\n0 0\n", " ".repeat(78))).unwrap();
        assert_eq!(f.name, Some(format!("x{}", " ".repeat(78))));
        // Numbers and blanks up to byte 79, then a split character: a name.
        let f = read_coordinates(&format!("1 0{}{e}\n1 0\n0 0\n", " ".repeat(76))).unwrap();
        assert_eq!(f.format, CoordFormat::Selig);
        assert_eq!(f.name, Some(format!("1 0{}", " ".repeat(76))));
        // One byte later the character is past byte 80: a plain file.
        let f = read_coordinates(&format!("1 0{}{e}\n0 0\n", " ".repeat(77))).unwrap();
        assert_eq!((f.format, f.name), (CoordFormat::Plain, None));
        // Latin-1 text: one byte per character.
        let mut bytes = vec![0xe9; 90];
        bytes.extend_from_slice(b"\n1 0\n0 0\n");
        let f = read_coordinates_bytes(&bytes).unwrap();
        assert_eq!(f.name, Some(e.repeat(80)));
        assert!(f.warnings.is_empty());
    }

    /// T288: a domain line keeps a character its 80-byte cut falls inside,
    /// so it is not a number, as AVL's partial bytes are not.
    #[test]
    fn the_domain_line_is_80_bytes() {
        let e = "\u{e9}";
        let third = format!("NAME\n0 1 2{}{e}\n1 0\n0 0\n", " ".repeat(74));
        let err = read_coordinates(&third).unwrap_err();
        assert!(is_file_read_error(&err), "{err}");
        // As a fifth field it is never read: a domain line.
        let fifth = format!("NAME\n0 1 2 3{}{e}\n1 0\n0 0\n", " ".repeat(72));
        let f = read_coordinates(&fifth).unwrap();
        assert_eq!(f.points, [[1.0, 0.0], [0.0, 0.0]]);
    }
}
