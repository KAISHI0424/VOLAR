//! Reader for AVL mass files (`.mass`): units, gravity, air density and the mass
//! and inertia table.
//!
//! Reads files exactly as AVL's `MASGET` does, so VOLAR gets the same totals:
//!
//! - A line whose **first column** is `#` or `!` is a comment.
//! - A line starting with `*` sets multipliers, and a line starting with `+` sets
//!   adders, for the table columns that follow. Each changes only the columns it
//!   gives and lasts until the next `*` or `+` line. AVL reads them from bytes
//!   2 to 80 only.
//! - A line with an `=` after its first column, whose text before the `=`
//!   contains `Lunit`, `Munit`, `Tunit`, `g` or `rho` (checked in that order,
//!   case-sensitive), sets that value. The first word after the `=` is the number
//!   and the rest of the line is the unit name.
//! - Every other line is a table row: mass, x, y, z, Ixx, Iyy, Izz, Ixy, Ixz, Iyz.
//!   Missing values are 0, values after the tenth are ignored, and text after `!`
//!   is a comment (VOLAR keeps it as the row's label). AVL reads only the first 128
//!   bytes; VOLAR does the same and warns when it drops text.
//! - AVL's line holds 256 bytes and a unit name 32 bytes. All these limits
//!   count bytes, in UTF-8 text too; see [`parse_mass_bytes`] for a limit
//!   that falls inside a character.
//! - A line AVL cannot read is skipped with a warning, as AVL does.
//! - VOLAR also warns, with the line number, where AVL silently drops or
//!   fills in data (task T651): text after column 80 of a `*` or `+` line
//!   or after column 256 of a `name = value` line, numbers (or other text)
//!   after the tenth on a row or a `*`/`+` line, and a row with only 1 to 3
//!   numbers (mass without a full position). The values read are the same.
//! - A parameter (`Lunit`, `Munit`, `Tunit`, `g`, `rho`) set again replaces
//!   the value, as in AVL, and VOLAR warns on the later line, naming the line
//!   that set it before (task T656).
//!
//! AVL's quirks are kept on purpose: a blank or comment-only line is a row of
//! zeros, so it adds the current adders (VOLAR keeps such a row only when it
//! changes the totals); a number with a `+` sign in column 1 makes the line an
//! adder line; and `g` matches any text with a lowercase `g` before an `=`.

use std::path::Path;

use crate::Warning;
use crate::lexer::Line;
use crate::userio::{ReadError, read_reals};

mod properties;
mod solid;
mod write;
pub use properties::{DerivedUnits, MassProperties};
pub use solid::{ROUNDED_INERTIA, no_solid_body};
pub use write::{WriteError, write_mass_file};

/// Number of columns in the mass table (and in `*` and `+` lines).
pub const MASS_COLUMNS: usize = 10;

/// AVL's `GETFLT` reads only this many bytes of a table row.
const ROW_LIMIT: usize = 128;

/// AVL reads `*` and `+` lines from byte 2 to this byte.
const FACTOR_LIMIT: usize = 80;

/// Length of AVL's `LINE` and `LINEU` buffers in `MASGET` (`CHARACTER*256`).
const LINE_LENGTH: usize = 256;

/// Length of AVL's unit names (`UNCHL` and the others are `CHARACTER*32`).
const UNIT_LENGTH: usize = 32;

/// A value and its unit name, such as `Lunit = 0.3048 m`.
#[derive(Debug, Clone, PartialEq)]
pub struct Quantity {
    /// The number.
    pub value: f64,
    /// The unit name: the rest of the line after the number, with blanks trimmed.
    pub unit: String,
}

impl Quantity {
    fn new(value: f64, unit: &str) -> Self {
        Self {
            value,
            unit: unit.to_string(),
        }
    }
}

/// One row of the mass table, after the `*` multipliers and `+` adders are applied.
#[derive(Debug, Clone, PartialEq)]
pub struct MassItem {
    /// 1-based line number in the file.
    pub line: usize,
    /// The comment after `!` on the row, if any (for example `wing`).
    pub label: Option<String>,
    /// Mass, in `Munit`.
    pub mass: f64,
    /// Location of the item's own CG, in `Lunit`, in the `.avl` file's axes.
    pub xyz: [f64; 3],
    /// Ixx, Iyy, Izz, Ixy, Ixz, Iyz about the item's own CG, in `Munit Lunit^2`.
    pub inertia: [f64; 6],
}

/// The contents of a `.mass` file, as AVL reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct MassFile {
    /// `Lunit`: the length unit of the table and of the `.avl` file. Default 1 `Lunit`.
    pub length_unit: Quantity,
    /// `Munit`: the mass unit of the table. Default 1 `Munit`.
    pub mass_unit: Quantity,
    /// `Tunit`: the time unit. Default 1 `Tunit`.
    pub time_unit: Quantity,
    /// `g`: gravity, the default for trim. Default 1 `Lunit/Tunit^2`.
    pub gravity: Quantity,
    /// `rho`: air density, the default for trim. Default 1 `Munit/Lunit^3`.
    pub density: Quantity,
    /// The table rows, in file order.
    pub items: Vec<MassItem>,
    /// Lines AVL skips, and text it drops, with the reason.
    pub warnings: Vec<Warning>,
    /// The file was read as Latin-1 (one byte per character), which is how
    /// AVL's byte limits count its text ([`crate::text`]).
    pub latin1: bool,
    /// For `Lunit`, `Munit` and `Tunit`: how many bytes AVL keeps after the
    /// unit name of a character its byte limit fell inside (0 to 3; VOLAR
    /// drops that character, with a warning). AVL's derived unit names
    /// count those bytes when they cut at 32 (task T297).
    pub unit_partial_bytes: [usize; 3],
}

impl Default for MassFile {
    /// AVL's values when a file sets nothing.
    fn default() -> Self {
        Self {
            length_unit: Quantity::new(1.0, "Lunit"),
            mass_unit: Quantity::new(1.0, "Munit"),
            time_unit: Quantity::new(1.0, "Tunit"),
            gravity: Quantity::new(1.0, "Lunit/Tunit^2"),
            density: Quantity::new(1.0, "Munit/Lunit^3"),
            items: Vec::new(),
            warnings: Vec::new(),
            latin1: false,
            unit_partial_bytes: [0; 3],
        }
    }
}

impl MassFile {
    /// T3854: whether a line of the file sets the gravity, not AVL's default
    /// of 1 in the file's units.
    pub fn gives_gravity(&self) -> bool {
        self.gravity != Self::default().gravity
    }

    /// T3854: whether a line of the file sets the air's density, as
    /// [`MassFile::gives_gravity`].
    pub fn gives_density(&self) -> bool {
        self.density != Self::default().density
    }

    /// T3858: of `g` and `rho` those that no line sets in a file that names
    /// its units, each with what AVL then does: it takes 1 of the file's
    /// units, so an airplane in m and kg flies at 1 m/s^2. Empty for a file
    /// without a unit's name, whose numbers go by themselves.
    pub fn not_set(&self) -> Vec<(&'static str, String)> {
        let plain = Self::default();
        let named = [
            (&self.length_unit, &plain.length_unit),
            (&self.mass_unit, &plain.mass_unit),
            (&self.time_unit, &plain.time_unit),
        ]
        .iter()
        .any(|(q, p)| !q.unit.is_empty() && q.unit != p.unit);
        let units = self.derived_units();
        [
            ("g", self.gives_gravity(), "a gravity", units.acceleration),
            ("rho", self.gives_density(), "an air density", units.density),
        ]
        .into_iter()
        .filter(|(_, given, ..)| named && !given)
        .map(|(name, _, what, unit)| {
            let unit = unit.unit;
            (
                name,
                format!(
                    "no `{name}` line: AVL takes {what} of 1 {unit}, and `MSET` writes it into the run cases"
                ),
            )
        })
        .collect()
    }
}

/// Parse the text of a `.mass` file. Never fails: like AVL, it skips the lines it
/// cannot read and lists them in [`MassFile::warnings`].
// Ported from AVL 3.52 amass.f: MASGET (reading the file)
pub fn parse_mass(text: &str) -> MassFile {
    parse(text, false)
}

/// [`parse_mass`] on a file's bytes, read as AVL reads them (see
/// [`crate::text`]): UTF-8, or any other text as Latin-1, one character
/// per byte. Either way the 80, 128 and 256-column limits and the 32-byte
/// unit names count bytes, as AVL's do. In UTF-8 text a limit can fall
/// inside a character: AVL then keeps its first bytes, which are not text.
/// In numbers VOLAR keeps such a character whole, so the line is bad as in
/// AVL; in a unit name VOLAR drops it, with a warning.
pub fn parse_mass_bytes(bytes: &[u8]) -> MassFile {
    let d = crate::text::decode(bytes);
    parse(&d.text, d.latin1)
}

/// [`parse_mass_bytes`] with every byte a character of its own, in UTF-8
/// text too, and [`MassFile::latin1`] set: the unit names then hold exactly
/// the bytes AVL's do, also the first ones of a character that a limit cuts
/// ([`MassFile::unit_partial_bytes`] stays 0).
pub fn parse_mass_bytewise(bytes: &[u8]) -> MassFile {
    let text: String = bytes.iter().map(|&b| char::from(b)).collect();
    parse(&text, true)
}

fn parse(text: &str, latin1: bool) -> MassFile {
    let mut file = MassFile {
        latin1,
        ..MassFile::default()
    };
    let mut fac = [1.0; MASS_COLUMNS];
    let mut add = [0.0; MASS_COLUMNS];
    let mark = crate::text::mark(text);
    // The line that last set Lunit, Munit, Tunit, g and rho (T656).
    let mut set_on: [Option<usize>; 5] = [None; 5];

    for (i, raw) in crate::lexer::records(text).enumerate() {
        let number = i + 1;
        match raw.chars().next() {
            Some('#' | '!') => continue,
            Some(c @ ('*' | '+')) => {
                // `*` and `+` are one byte, so AVL's column 2 is byte 1.
                let kept = &raw[..cut_keeping(raw, FACTOR_LIMIT, latin1)];
                let text = &raw[1..kept.len()];
                if dropped_text(raw, kept) {
                    file.warnings.push(past_column(number, FACTOR_LIMIT));
                }
                let line = Line {
                    number,
                    text,
                    full: text,
                    column: 2,
                };
                match line.getflt(MASS_COLUMNS) {
                    Ok(v) => {
                        if more_than_ten(text, &v) {
                            file.warnings.push(more_than_ten_warning(number));
                        }
                        let target = if c == '*' { &mut fac } else { &mut add };
                        target[..v.len()].copy_from_slice(&v);
                    }
                    Err(e) => file.warnings.push(bad_line(number, &e.message)),
                }
                continue;
            }
            _ => {}
        }

        // AVL's LINE holds 256 bytes; `=` and the value are looked for there.
        let (end, split) = crate::lexer::avl_cut(raw, LINE_LENGTH, latin1);
        let line = &raw[..end];
        if let Some(eq) = line.find('=').filter(|&eq| eq > 0)
            && let base = base_unit(&line[..eq])
            && let Some(slot) = parameter(&mut file, &line[..eq])
        {
            let past = split.is_none() && dropped_text(raw, line);
            match quantity(&line[eq + 1..], slot.value, split, latin1) {
                Ok((q, warning, partial)) => {
                    *slot = q;
                    let k = parameter_index(&line[..eq]);
                    if let Some(first) = set_on[k] {
                        file.warnings.push(Warning {
                            line: number,
                            message: format!(
                                "{} is set again (before on line {first}); AVL keeps this value",
                                PARAMETER_NAMES[k]
                            ),
                        });
                    }
                    set_on[k] = Some(number);
                    if past {
                        file.warnings.push(past_column(number, LINE_LENGTH));
                    }
                    if let Some(k) = base {
                        file.unit_partial_bytes[k] = partial;
                    }
                    file.warnings.extend(warning.map(|message| Warning {
                        line: number,
                        message,
                    }));
                }
                Err(reason) => file.warnings.push(bad_line(number, &reason)),
            }
            continue;
        }

        let text = &raw[..cut_keeping(raw, ROW_LIMIT, latin1)];
        if dropped_text(raw, text) {
            file.warnings.push(past_column(number, ROW_LIMIT));
        }
        let line = Line {
            number,
            text,
            full: text,
            column: 1,
        };
        match line.getflt(MASS_COLUMNS) {
            Ok(v) => {
                if more_than_ten(text, &v) {
                    file.warnings.push(more_than_ten_warning(number));
                }
                if (1..4).contains(&v.len()) {
                    file.warnings.push(Warning {
                        line: number,
                        message: format!(
                            "only {} of mass, x, y, z given: the rest are 0, as in AVL",
                            v.len()
                        ),
                    });
                }
                let mut r = [0.0; MASS_COLUMNS];
                r[..v.len()].copy_from_slice(&v);
                let val: [f64; MASS_COLUMNS] = std::array::from_fn(|k| fac[k] * r[k] + add[k]);
                let adds_nothing = val[0] == 0.0 && val[4..].iter().all(|&x| x == 0.0);
                if v.is_empty() && adds_nothing {
                    // A blank or comment-only line: a zero row that changes no total.
                    continue;
                }
                file.items.push(MassItem {
                    line: number,
                    label: label(raw),
                    mass: val[0],
                    xyz: [val[1], val[2], val[3]],
                    inertia: [val[4], val[5], val[6], val[7], val[8], val[9]],
                });
            }
            Err(e) => file.warnings.push(bad_line(number, &e.message)),
        }
    }
    // T3213: what is wrong with a marked file, first; with UTF-16 its lines'
    // own warnings say nothing more.
    if let Some(mark) = mark {
        if mark == crate::text::Mark::Utf16 {
            file.warnings.clear();
        }
        file.warnings.insert(0, Warning::new(1, mark.message()));
    }
    file
}

/// Read and parse a `.mass` file ([`parse_mass_bytes`]).
pub fn read_mass_file(path: &Path) -> std::io::Result<MassFile> {
    Ok(parse_mass_bytes(&std::fs::read(path)?))
}

/// The value a `name = value unit` line sets, matched like AVL: the first of
/// `Lunit`, `Munit`, `Tunit`, `g`, `rho` that appears anywhere in `key`.
fn parameter<'a>(file: &'a mut MassFile, key: &str) -> Option<&'a mut Quantity> {
    if key.contains("Lunit") {
        Some(&mut file.length_unit)
    } else if key.contains("Munit") {
        Some(&mut file.mass_unit)
    } else if key.contains("Tunit") {
        Some(&mut file.time_unit)
    } else if key.contains('g') {
        Some(&mut file.gravity)
    } else if key.contains("rho") {
        Some(&mut file.density)
    } else {
        None
    }
}

/// The parameters in [`parameter`]'s order.
const PARAMETER_NAMES: [&str; 5] = ["Lunit", "Munit", "Tunit", "g", "rho"];

/// Which of [`PARAMETER_NAMES`] a parameter line sets, in [`parameter`]'s
/// order of tests (call only where [`parameter`] found one).
fn parameter_index(key: &str) -> usize {
    if key.contains("Lunit") {
        0
    } else if key.contains("Munit") {
        1
    } else if key.contains("Tunit") {
        2
    } else if key.contains('g') {
        3
    } else {
        4
    }
}

/// Which of `Lunit`, `Munit` and `Tunit` (0, 1, 2) the line sets, in
/// [`parameter`]'s order; `None` for `g`, `rho` and other lines.
fn base_unit(key: &str) -> Option<usize> {
    ["Lunit", "Munit", "Tunit"]
        .iter()
        .position(|k| key.contains(k))
}

/// True if AVL reads a line whose text before the `=` is `key` as a parameter
/// line (see [`parameter`]).
fn names_parameter(key: &str) -> bool {
    ["Lunit", "Munit", "Tunit", "g", "rho"]
        .iter()
        .any(|n| key.contains(n))
}

/// Parse the text after `=` as AVL does: strip leading blanks (`STRIP`),
/// read one REAL from the text up to and including the first blank
/// (`READ(LINEU(1:KB),*)`), and take the next 32 bytes after that blank,
/// stripped, as the unit name (`UNCHL` is `CHARACTER*32`).
///
/// `rest` ends where AVL's 256-byte `LINE` ends; `split` is the character
/// that cut falls inside, if any (AVL keeps its first bytes, which are not
/// text). In the number they make the line bad, as in AVL; in the unit
/// name VOLAR drops them, and drops a character the 32-byte cut falls
/// inside, with the warning returned beside the value.
///
/// A null value (`,` or `/`) keeps `old`, as the Fortran `READ` leaves the
/// variable alone; the unit name is still replaced. Nothing after `=` is an
/// error: AVL's `READ` hits the end of the record and stops with a runtime
/// error.
// Ported from AVL 3.52 amass.f: MASGET (the Lunit, Munit, Tunit, g and rho lines)
fn quantity(
    rest: &str,
    old: f64,
    split: Option<(char, usize, usize)>,
    latin1: bool,
) -> Result<(Quantity, Option<String>, usize), String> {
    let rest = rest.trim_start_matches(' ');
    let Some(kb) = rest.find(' ') else {
        // The number runs to the end of LINE: the cut's partial bytes, if
        // any, are part of it.
        if let Some((c, ..)) = split {
            return Err(format!(
                "expected a number after '=', found '{rest}' and part of '{c}' (AVL reads \
                 {LINE_LENGTH} bytes of the line)"
            ));
        }
        if rest.is_empty() {
            return Err("expected a number after '=', the line ends first".to_string());
        }
        return quantity_of(rest, "", old).map(|q| (q, None, 0));
    };
    let (word, unit) = (&rest[..=kb], &rest[kb + 1..]);
    let (cut, unit_split) = crate::lexer::avl_cut(unit, UNIT_LENGTH, latin1);
    let (warning, partial) = match (unit_split, split) {
        (Some((c, k, w)), _) => (
            Some(split_message("the unit name", UNIT_LENGTH, c, k, w)),
            k,
        ),
        // The line's own cut lands in the unit name when the name is
        // shorter than 32 bytes.
        (None, Some((c, k, w))) if unit.len() < UNIT_LENGTH => {
            (Some(split_message("the line", LINE_LENGTH, c, k, w)), k)
        }
        _ => (None, 0),
    };
    quantity_of(word, &unit[..cut], old).map(|mut q| {
        if warning.is_some() {
            // AVL's name ends with the partial bytes, so blanks before
            // them stay in it (STRIP trims only after the last non-blank).
            q.unit = unit[..cut].trim_start_matches(' ').to_string();
        }
        (q, warning, partial)
    })
}

/// The warning for a character AVL's byte limit cuts inside.
fn split_message(what: &str, limit: usize, c: char, kept: usize, len: usize) -> String {
    format!(
        "{what} is longer than {limit} bytes; AVL cuts it inside '{c}' (keeping {kept} of its \
         {len} UTF-8 bytes, which are not text); VOLAR drops that character"
    )
}

/// The value read from `word` (a null value keeps `old`) and the unit name
/// `unit`, stripped.
fn quantity_of(word: &str, unit: &str, old: f64) -> Result<Quantity, String> {
    let value = match read_reals(word, 1) {
        Ok(fields) => fields[0].value.unwrap_or(old),
        Err(ReadError::NotANumber { text, .. }) => {
            return Err(format!("expected a number after '=', found '{text}'"));
        }
        Err(_) => return Err("expected a number after '=', the line ends first".to_string()),
    };
    Ok(Quantity::new(value, unit.trim_matches(' ')))
}

/// Where AVL's `len`-byte limit ends `raw` (see [`crate::lexer::avl_cut`]),
/// keeping a character the limit falls inside whole: AVL's partial bytes
/// are not a number, and neither is the character, so a line of numbers
/// reads the same.
fn cut_keeping(raw: &str, len: usize, latin1: bool) -> usize {
    match crate::lexer::avl_cut(raw, len, latin1) {
        (b, Some((c, ..))) => b + c.len_utf8(),
        (b, None) => b,
    }
}

/// True if AVL's column limit cut off anything but blanks (spaces and tabs,
/// which separate AVL's numbers) or a comment. Any other character, a
/// Latin-1 NBSP or 0x85 included, is text to AVL.
fn dropped_text(raw: &str, kept: &str) -> bool {
    if kept.contains('!') {
        return false;
    }
    let rest = &raw[kept.len()..];
    let rest = rest.split('!').next().unwrap_or("");
    !rest.trim_matches([' ', '\t']).is_empty()
}

/// The comment after the first `!`, with blanks stripped as AVL's `STRIP`
/// strips them (only the ASCII blank), if it is not empty.
fn label(raw: &str) -> Option<String> {
    let (_, comment) = raw.split_once('!')?;
    let comment = comment.trim_matches(' ');
    (!comment.is_empty()).then(|| comment.to_string())
}

/// AVL's `GETFLT` read all ten numbers it was asked for: does the line
/// hold more (a number, or any text but a comment, after the tenth)?
fn more_than_ten(text: &str, read: &[f64]) -> bool {
    read.len() == MASS_COLUMNS
        && match crate::userio::getflt_fields(text, MASS_COLUMNS + 1) {
            Ok(f) => f.len() > MASS_COLUMNS,
            Err(_) => true,
        }
}

fn more_than_ten_warning(line: usize) -> Warning {
    Warning {
        line,
        message: format!(
            "only the first {MASS_COLUMNS} numbers are read, as in AVL: the rest is ignored"
        ),
    }
}

fn past_column(line: usize, column: usize) -> Warning {
    Warning {
        line,
        message: format!("text after column {column} is ignored, as in AVL"),
    }
}

fn bad_line(line: usize, reason: &str) -> Warning {
    Warning {
        line,
        message: format!("bad data line ignored: {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_has_avl_defaults() {
        let f = parse_mass("");
        assert_eq!(f, MassFile::default());
        assert_eq!(f.length_unit, Quantity::new(1.0, "Lunit"));
        assert_eq!(f.gravity.unit, "Lunit/Tunit^2");
        assert_eq!(f.density.unit, "Munit/Lunit^3");
    }

    #[test]
    fn reads_units_gravity_and_density() {
        let src =
            "Lunit = 0.3048 m\nMunit = 0.4535 kg\nTunit = 1.0    s\n\ng   = 9.81\nrho = 0.38\n";
        let f = parse_mass(src);
        assert_eq!(f.length_unit, Quantity::new(0.3048, "m"));
        assert_eq!(f.mass_unit, Quantity::new(0.4535, "kg"));
        assert_eq!(f.time_unit, Quantity::new(1.0, "s"));
        assert_eq!(f.gravity, Quantity::new(9.81, ""));
        assert_eq!(f.density, Quantity::new(0.38, ""));
        assert!(f.items.is_empty() && f.warnings.is_empty());
    }

    #[test]
    fn unit_name_is_the_rest_of_the_line() {
        let f = parse_mass("rho = 1.225D0   kg / m^3  \n");
        assert_eq!(f.density, Quantity::new(1.225, "kg / m^3"));
    }

    #[test]
    fn keywords_are_found_anywhere_before_the_equals_sign() {
        // AVL searches the text before `=` for `g`, so `wing` sets gravity.
        let f = parse_mass("my Lunit=2 in\nwing = 5\n");
        assert_eq!(f.length_unit, Quantity::new(2.0, "in"));
        assert_eq!(f.gravity.value, 5.0);
        assert!(f.items.is_empty());
    }

    #[test]
    fn reads_table_rows_with_missing_values_as_zero() {
        let f = parse_mass(" 0.1773 0.02463 0.  0.2239   1.350   0.7509  2.095\n");
        assert_eq!(
            f.items,
            [MassItem {
                line: 1,
                label: None,
                mass: 0.1773,
                xyz: [0.02463, 0.0, 0.2239],
                inertia: [1.350, 0.7509, 2.095, 0.0, 0.0, 0.0],
            }]
        );
    }

    #[test]
    fn keeps_the_comment_as_a_label_and_ignores_extra_values() {
        let f = parse_mass("1 2 3 4 5 6 7 8 9 10 11 ! wing  \n");
        let item = &f.items[0];
        assert_eq!(item.label.as_deref(), Some("wing"));
        assert_eq!(item.inertia, [5.0, 6.0, 7.0, 8.0, 9.0, 10.0]);
    }

    #[test]
    fn multipliers_and_adders_apply_to_later_rows() {
        let src = "\
1 1 0 0
* 2 3
1 1 0 0
+ 0 10
1 1 0 0
* 1 1
1 1 0 0
";
        let f = parse_mass(src);
        let got: Vec<(f64, f64)> = f.items.iter().map(|i| (i.mass, i.xyz[0])).collect();
        assert_eq!(got, [(1.0, 1.0), (2.0, 3.0), (2.0, 13.0), (1.0, 11.0)]);
    }

    #[test]
    fn blank_lines_add_the_current_adders_like_avl() {
        // Without adders a blank line adds nothing and is dropped.
        assert!(parse_mass("\n   \n  ! note\n").items.is_empty());
        // With a mass adder, AVL counts each blank line as a row.
        let f = parse_mass("+ 2\n\n1\n");
        let masses: Vec<f64> = f.items.iter().map(|i| i.mass).collect();
        assert_eq!(masses, [2.0, 3.0]);
        assert_eq!(f.items[0].line, 2);
    }

    #[test]
    fn explicit_zero_rows_are_kept() {
        let f = parse_mass("0.0  -8.3  0.0  0.0  0 0 0  ! nose wt.\n");
        assert_eq!(f.items.len(), 1);
        assert_eq!(f.items[0].xyz[0], -8.3);
    }

    #[test]
    fn bad_lines_are_skipped_with_a_warning() {
        let src = "Mass 1 2\n* 2 x\n1 1\nfoo = 3\n= 4\n";
        let f = parse_mass(src);
        let lines: Vec<usize> = f.warnings.iter().map(|w| w.line).collect();
        assert_eq!(lines, [1, 2, 3, 4, 5]);
        assert!(f.warnings[0].message.starts_with("bad data line ignored"));
        assert_eq!(
            f.warnings[2].message,
            "only 2 of mass, x, y, z given: the rest are 0, as in AVL"
        );
        // The bad `*` line changed no multiplier.
        assert_eq!(f.items.len(), 1);
        assert_eq!(f.items[0].mass, 1.0);
    }

    #[test]
    fn bad_parameter_value_is_skipped() {
        let f = parse_mass("g = 9.81m/s2\n");
        assert_eq!(f.gravity, Quantity::new(1.0, "Lunit/Tunit^2"));
        assert_eq!(f.warnings.len(), 1);
    }

    #[test]
    fn indented_hash_is_not_a_comment() {
        let f = parse_mass("  # mass x y z\n");
        assert_eq!(f.warnings.len(), 1);
    }

    #[test]
    fn plus_sign_in_column_one_makes_an_adder_line() {
        let f = parse_mass("+5 1\n1 1\n");
        assert_eq!(f.items.len(), 1);
        assert_eq!(f.items[0].mass, 6.0);
    }

    #[test]
    fn text_past_column_128_is_ignored_with_a_warning() {
        let row = format!("1 2{}9", " ".repeat(130));
        let f = parse_mass(&row);
        assert_eq!(f.items[0].xyz, [2.0, 0.0, 0.0]);
        let messages: Vec<&str> = f.warnings.iter().map(|w| w.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "text after column 128 is ignored, as in AVL",
                "only 2 of mass, x, y, z given: the rest are 0, as in AVL"
            ]
        );
        // A comment past the limit is not worth a warning.
        let row = format!("1 2 3 4{}! note", " ".repeat(130));
        assert!(parse_mass(&row).warnings.is_empty());
    }

    #[test]
    fn factor_lines_are_read_to_column_80_only() {
        let line = format!("*{}2", " ".repeat(80));
        let f = parse_mass(&format!("{line}\n1\n"));
        assert_eq!(f.items[0].mass, 1.0);
    }

    #[test]
    fn windows_line_endings_are_fine() {
        let f = parse_mass("Lunit = 1.0 ft\r\n1 2 3 4\r\n");
        assert_eq!(f.length_unit.unit, "ft");
        assert_eq!(f.items[0].xyz, [2.0, 3.0, 4.0]);
    }

    /// The value after `=` is one list-directed `READ` of the text up to the
    /// first blank (after `STRIP`), so commas, repeat counts, `/`, tabs and
    /// gfortran's number forms behave as in AVL.
    #[test]
    fn parameter_values_are_read_like_avl() {
        let cases = [
            ("Lunit = 0.0254 m", 0.0254, "m"),
            ("Lunit=2.5", 2.5, ""),
            ("Lunit =     3 in", 3.0, "in"),
            ("Lunit = 2,7 in", 2.0, "in"),
            ("Lunit = 3*0.5 in", 0.5, "in"),
            ("Lunit = 4/junk in", 4.0, "in"),
            ("Lunit = 1.5+3 mm", 1500.0, "mm"),
            ("Lunit = 2.0D-1 dm", 0.2, "dm"),
            ("Lunit = 7 ! a comment", 7.0, "! a comment"),
            ("Lunit =\t6 m", 6.0, "m"),
            ("Lunit = 6\tm  cm", 6.0, "cm"),
            // A null value keeps the old number; the unit name still changes.
            ("Lunit = , ft", 1.0, "ft"),
            ("Lunit = / ft", 1.0, "ft"),
            ("Lunit = 2* ft", 1.0, "ft"),
        ];
        for (line, value, unit) in cases {
            let f = parse_mass(line);
            assert_eq!(f.warnings, [], "{line}");
            assert_eq!(f.length_unit, Quantity::new(value, unit), "{line}");
        }
        // A null value keeps the value an earlier line set.
        let f = parse_mass("Munit = 3 kg\nMunit = , g\n");
        assert_eq!(f.mass_unit, Quantity::new(3.0, "g"));
    }

    #[test]
    fn bad_parameter_values_give_avl_warnings_and_keep_the_old_value() {
        let cases = [
            ("g = 9.81m/s2", "expected a number after '=', found '9.81m'"),
            ("g = abc", "expected a number after '=', found 'abc'"),
            ("g = 1..2", "expected a number after '=', found '1..2'"),
            ("g = ", "expected a number after '=', the line ends first"),
            ("g =", "expected a number after '=', the line ends first"),
            (
                "g =\t m",
                "expected a number after '=', the line ends first",
            ),
        ];
        for (line, reason) in cases {
            let f = parse_mass(&format!("g = 2 ft/s^2\n{line}\n"));
            assert_eq!(f.gravity, Quantity::new(2.0, "ft/s^2"), "{line}");
            assert_eq!(
                f.warnings,
                [Warning {
                    line: 2,
                    message: format!("bad data line ignored: {reason}"),
                }],
                "{line}"
            );
        }
    }

    #[test]
    fn unit_names_keep_32_characters_and_lines_keep_256() {
        let long = "abcdefghijklmnopqrstuvwxyz0123456789";
        let f = parse_mass(&format!("Tunit = 1 {long}\n"));
        assert_eq!(f.time_unit, Quantity::new(1.0, &long[..32]));
        // The 32 characters are counted before leading blanks are stripped.
        let f = parse_mass(&format!("Tunit = 1 {}s\n", " ".repeat(31)));
        assert_eq!(f.time_unit, Quantity::new(1.0, "s"));
        let f = parse_mass(&format!("Tunit = 1 {}s\n", " ".repeat(32)));
        assert_eq!(f.time_unit, Quantity::new(1.0, ""));
        // An '=' past column 256 is not seen, so the line is a table row.
        let row = format!("1{}Lunit = 5", " ".repeat(255));
        let f = parse_mass(&row);
        assert_eq!(f.length_unit, Quantity::new(1.0, "Lunit"));
        assert_eq!(f.items.len(), 1);
        // A value that runs past column 256 is cut there.
        let line = format!("Lunit ={}12345", " ".repeat(246));
        assert_eq!(line.find('1'), Some(253));
        assert_eq!(parse_mass(&line).length_unit.value, 123.0);
    }

    /// T287: non-ASCII text gives no warning (its limits count bytes, as
    /// AVL's do); only the bad line does.
    #[test]
    fn non_ascii_text_gives_no_warning() {
        let f = parse_mass("x y\n1 2 3 4 ! aile \u{e9}\n2 0 0 0 ! \u{221e}\n");
        assert_eq!(
            f.warnings,
            [Warning {
                line: 1,
                message: "bad data line ignored: expected a number, found 'x'".into(),
            }]
        );
        assert_eq!(f.items.len(), 2);
    }

    /// T287: UTF-8 unit names are cut at 32 bytes, Latin-1 ones at 32
    /// characters (one byte each).
    #[test]
    fn unit_names_count_bytes() {
        let e16 = "\u{e9}".repeat(16);
        let f = parse_mass(&format!("Lunit = 1.0 {e16}\u{e9}\n"));
        // 17 two-byte characters: the cut falls between characters 16 and 17.
        assert_eq!(f.length_unit.unit, e16);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
        // Byte by byte, UTF-8 text keeps the first bytes of a cut character.
        let name = format!("a{}", "\u{20ac}".repeat(11));
        let line = format!("Munit = 1.0 {name}\nLunit = 0.5 \u{b5}m\n");
        let (cut, bytewise) = (
            parse_mass_bytes(line.as_bytes()),
            parse_mass_bytewise(line.as_bytes()),
        );
        assert_eq!(cut.unit_partial_bytes, [0, 1, 0]);
        assert_eq!(bytewise.unit_partial_bytes, [0; 3]);
        assert!(bytewise.latin1 && bytewise.warnings.is_empty());
        let bytes = |s: &str| crate::text::latin1_bytes(s).unwrap();
        assert_eq!(bytes(&bytewise.mass_unit.unit), name.as_bytes()[..32]);
        assert_eq!(bytes(&bytewise.length_unit.unit), "\u{b5}m".as_bytes());
        assert_eq!(bytewise.length_unit.value, 0.5);
        let f = parse_mass_bytes(&[b"Lunit = 1.0 ".as_slice(), &[0xe9; 40]].concat());
        assert_eq!(f.length_unit.unit, "\u{e9}".repeat(32));
        assert!(f.warnings.is_empty());
    }

    /// T287: a character the 32-byte unit cut falls inside is dropped, with
    /// the exact warning, and blanks before it stay in the name.
    #[test]
    fn a_split_unit_character_is_dropped_with_a_warning() {
        let f = parse_mass(&format!("Munit = 2 a{}\n", "\u{20ac}".repeat(11)));
        assert_eq!(
            f.mass_unit,
            Quantity::new(2.0, &format!("a{}", "\u{20ac}".repeat(10)))
        );
        assert_eq!(
            f.warnings,
            [Warning {
                line: 1,
                message: "the unit name is longer than 32 bytes; AVL cuts it inside '\u{20ac}' \
                          (keeping 1 of its 3 UTF-8 bytes, which are not text); VOLAR drops that \
                          character"
                    .into()
            }]
        );
        let f = parse_mass(&format!("Munit = 2 kg{}\u{e9}\n", " ".repeat(29)));
        assert_eq!(f.mass_unit.unit, format!("kg{}", " ".repeat(29)));
        assert_eq!(f.warnings.len(), 1);
    }

    /// T287: the line's 256-byte cut: inside the unit name the character is
    /// dropped with a warning; inside the number the line is bad.
    #[test]
    fn the_256_byte_cut_counts_bytes() {
        let key = format!("Lunit {}", "\u{e9}".repeat(110));
        let pad = |tail: &str| 255 - key.len() - tail.len();
        let tail = " = 2.0 m";
        let line = format!("{key}{}{tail}\u{e9}x\n", " ".repeat(pad(tail)));
        let f = parse_mass(&line);
        assert_eq!(f.length_unit, Quantity::new(2.0, "m"));
        assert_eq!(
            f.warnings[0].message,
            "the line is longer than 256 bytes; AVL cuts it inside '\u{e9}' (keeping 1 of its 2 \
             UTF-8 bytes, which are not text); VOLAR drops that character"
        );
        let tail = " = 2.0";
        let line = format!("{key}{}{tail}\u{e9}m\n", " ".repeat(pad(tail)));
        let f = parse_mass(&line);
        assert_eq!(f.length_unit, Quantity::new(1.0, "Lunit"));
        assert_eq!(
            f.warnings[0].message,
            "bad data line ignored: expected a number after '=', found '2.0' and part of \
             '\u{e9}' (AVL reads 256 bytes of the line)"
        );
        // An '=' past byte 256 is not seen: the line is a table row.
        let f = parse_mass(&format!("1 2 3 ! wing {} = 7\n", "\u{e9}".repeat(130)));
        assert_eq!((f.gravity.value, f.items.len()), (1.0, 1));
    }

    /// T287: rows and `*`/`+` lines keep a character their byte limit falls
    /// inside, so the line is bad as in AVL.
    #[test]
    fn rows_and_factor_lines_keep_a_split_character() {
        let row = format!("2 1{}\u{e9}\n", " ".repeat(124));
        assert_eq!(row.find('\u{e9}'), Some(127));
        let f = parse_mass(&row);
        assert!(f.items.is_empty());
        assert_eq!(
            f.warnings[0].message,
            // GETFLT reads 128 bytes, so the message shows AVL's partial byte.
            "bad data line ignored: expected a number, found '\u{fffd}'"
        );
        let fac = format!("* 2{}\u{e9}\n1 0 0 0\n", " ".repeat(76));
        assert_eq!(fac.find('\u{e9}'), Some(79));
        let f = parse_mass(&fac);
        assert_eq!(f.items[0].mass, 1.0);
        assert_eq!(f.warnings.len(), 1);
        // One byte later the character lies past AVL's column 80: dropped,
        // with T651's warning.
        let f = parse_mass(&format!("* 2{}\u{e9}\n1 0 0 0\n", " ".repeat(77)));
        assert_eq!(f.items[0].mass, 2.0);
        assert_eq!(
            f.warnings,
            [Warning {
                line: 1,
                message: "text after column 80 is ignored, as in AVL".into()
            }]
        );
    }
}
