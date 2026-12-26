//! AVL's `GETFLT` (`userio.f`), ported exactly: its own field count followed
//! by gfortran's list-directed `READ` of that many values.
//!
//! `GETFLT` first counts fields by splitting on blanks and commas only (a tab
//! is part of a field), then reads that many values with `READ(REC,*)`. The two
//! rules disagree in places, and AVL's results follow from that:
//!
//! - `1<TAB>2` is one field, so only `1` is read.
//! - `1,,2` is three fields; the middle one is a null value that leaves the
//!   old value in place.
//! - `1 2 / 3` is four fields; the `/` ends the read, so only two values are set.
//! - `1 ,2` is three fields but holds two values, so the `READ` runs past the
//!   end of the line, and AVL stops with a Fortran runtime error.
//!   [`getflt`] returns [`GetfltError::PastEnd`] instead.
//!
//! Only the first 128 characters are read, and a `!` ends the line.

use std::fmt;

/// The number of characters of a line that `GETFLT` reads.
pub const GETFLT_COLUMNS: usize = 128;

/// One field that `GETFLT` counted: its value, or `None` for a null value
/// (AVL keeps the array's old value there), and its 1-based column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    /// The value read, or `None` when the field is null (`,,`, a repeat count
    /// with no value such as `3*`, or a field after `/`).
    pub value: Option<f64>,
    /// 1-based column where the field's text starts (where the `READ` stood
    /// for a field after `/` or a null value).
    pub column: usize,
}

/// Why `GETFLT` could not read a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GetfltError {
    /// A field is not a number (AVL's `ERROR = .TRUE.`): 1-based `column`
    /// where the field starts, and its text.
    NotANumber { column: usize, text: String },
    /// `GETFLT` counted more fields than the line holds values, so its `READ`
    /// runs past the end of the line (as for `1 ,2`). AVL stops with a Fortran
    /// runtime error there. `column` is just past the last character read.
    PastEnd {
        column: usize,
        fields: usize,
        values: usize,
    },
}

impl fmt::Display for GetfltError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GetfltError::NotANumber { column, text } => {
                write!(f, "column {column}: expected a number, found '{text}'")
            }
            GetfltError::PastEnd {
                column,
                fields,
                values,
            } => write!(
                f,
                "column {column}: AVL counts {fields} fields here but the line holds only \
                 {values} (a blank before a comma, as in '1 ,2'); AVL stops with a runtime error"
            ),
        }
    }
}

impl std::error::Error for GetfltError {}

/// AVL's `GETFLT(INPUT, A, N, ERROR)`: read up to `n` numbers from `input`
/// into `a` (all fields when `n` is 0) and return how many fields were read.
/// Null fields leave `a` unchanged, as in AVL.
///
/// # Panics
/// If `a` is shorter than the number of fields read.
// Ported from AVL 3.52 userio.f: GETFLT
pub fn getflt(input: &str, a: &mut [f64], n: usize) -> Result<usize, GetfltError> {
    let fields = getflt_fields(input, n)?;
    for (slot, field) in a.iter_mut().zip(&fields) {
        if let Some(v) = field.value {
            *slot = v;
        }
    }
    assert!(a.len() >= fields.len(), "GETFLT array too short");
    Ok(fields.len())
}

/// The fields [`getflt`] reads from `input`, at most `n` of them (all when
/// `n` is 0), with null fields as `None`.
// Ported from AVL 3.52 userio.f: GETFLT
pub fn getflt_fields(input: &str, n: usize) -> Result<Vec<Field>, GetfltError> {
    fields_of(input, n, false)
}

/// AVL's `GETINT(INPUT, A, N, ERROR)`: [`getflt`]'s field count, then a
/// list-directed `READ` of that many default-kind integers into `a` (all
/// fields when `n` is 0). A field that is not a whole number in `i32`
/// range (`1.5`, `1e0`, `2147483648`) is [`GetfltError::NotANumber`], AVL's
/// `ERROR = .TRUE.` with `N = 0`. Null fields leave `a` unchanged.
///
/// # Panics
/// If `a` is shorter than the number of fields read.
// Ported from AVL 3.52 userio.f: GETINT
pub fn getint(input: &str, a: &mut [i32], n: usize) -> Result<usize, GetfltError> {
    let fields = getint_fields(input, n)?;
    assert!(a.len() >= fields.len(), "GETINT array too short");
    for (slot, field) in a.iter_mut().zip(&fields) {
        if let Some(v) = field.value {
            // The list read accepted it as an i32, so the cast is exact.
            *slot = v as i32;
        }
    }
    Ok(fields.len())
}

/// AVL's `READI(N, IVAR, ERROR)` on one answer line: the line's first 80
/// characters (`A80`) through [`getint`] (at most 40 fields) into a copy
/// of `ivar`, copied back only without an error, so a blank answer (or
/// null fields) leaves `ivar` as it was. Returns `ERROR`.
// Ported from AVL 3.52 userio.f: READI
pub fn readi(line: &str, ivar: &mut [i32]) -> bool {
    let line: String = line.chars().take(80).collect();
    let mut tmp = [0_i32; 40];
    tmp[..ivar.len()].copy_from_slice(ivar);
    if getint(&line, &mut tmp, 40).is_err() {
        return true;
    }
    let n = ivar.len();
    ivar.copy_from_slice(&tmp[..n]);
    false
}

/// The fields [`getint`] reads from `input`, at most `n` of them (all when
/// `n` is 0), with null fields as `None` and integers as exact `f64` values.
// Ported from AVL 3.52 userio.f: GETINT
pub fn getint_fields(input: &str, n: usize) -> Result<Vec<Field>, GetfltError> {
    fields_of(input, n, true)
}

/// `GETFLT`'s and `GETINT`'s shared body: the field count, then the read.
fn fields_of(input: &str, n: usize, integer: bool) -> Result<Vec<Field>, GetfltError> {
    let bytes = input.as_bytes();
    let ilen = bytes.len().min(GETFLT_COLUMNS);
    // REC(1:ILENP) = INPUT(1:ILEN) // ' ,'
    let mut rec: Vec<u8> = bytes[..ilen].to_vec();
    rec.extend_from_slice(b" ,");
    // Everything from a '!' on is blanked.
    if let Some(k) = rec.iter().position(|&c| c == b'!') {
        for c in &mut rec[k.min(ilen)..ilen] {
            *c = b' ';
        }
    }

    let count = count_fields(&rec, ilen);
    let nread = if n > 0 { count.min(n) } else { count };
    let flags = vec![integer; nread];
    list_read(&rec[..ilen], nread, input, &flags).map_err(|e| match e {
        ListError::Bad { column, text, .. } => GetfltError::NotANumber { column, text },
        ListError::End {
            column,
            wanted,
            values,
        } => GetfltError::PastEnd {
            column,
            fields: wanted,
            values,
        },
    })
}

/// Why a list-directed `READ(LINE,*)` of reals failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// An item is not a number (AVL's `ERR=` branch): 1-based `column` and
    /// the item's text.
    NotANumber { column: usize, text: String },
    /// An INTEGER item is not a whole number (also AVL's `ERR=` branch).
    NotAnInteger { column: usize, text: String },
    /// The line ends before `wanted` items were read (AVL has no `END=` there,
    /// so it stops with a Fortran runtime error). `column` is just past the
    /// end of the line.
    EndOfLine { column: usize, wanted: usize },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::NotANumber { column, text } => {
                write!(f, "column {column}: expected a number, found '{text}'")
            }
            ReadError::NotAnInteger { column, text } => {
                write!(
                    f,
                    "column {column}: expected a whole number, found '{text}'"
                )
            }
            ReadError::EndOfLine { column, wanted } => write!(
                f,
                "column {column}: the line ends before {wanted} numbers were read; \
                 AVL stops with a runtime error"
            ),
        }
    }
}

impl std::error::Error for ReadError {}

/// gfortran's list-directed `READ(LINE,*)` of exactly `n` reals from `line`:
/// blanks, tabs and commas separate items, `,,` and `r*` give null items
/// (`None`, AVL keeps the variable's old value), `/` ends the read with the
/// remaining items null, and `r*v` repeats a value. Unlike [`getflt`], the
/// whole line is read and `!` is an ordinary character.
// Mirrors gfortran's list-directed READ as AVL 3.52 uses it (e.g. ainput.f: READ (LINE,*,ERR=990))
pub fn read_reals(line: &str, n: usize) -> Result<Vec<Field>, ReadError> {
    read_items(line, &vec![Item::Real; n])
}

/// One value of a list-directed `READ` that may span records
/// ([`read_reals_from_records`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordField {
    /// The value, or `None` for a null value (the variable keeps its old value).
    pub value: Option<f64>,
    /// 0-based index of the record (line) it was read from.
    pub record: usize,
    /// 1-based column in that record.
    pub column: usize,
}

/// Why a list-directed `READ(LU,*)` from a file failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordsError {
    /// The records ran out first (the `END=` branch).
    End,
    /// An item is not a number, or an INTEGER item not a whole number
    /// (the `ERR=` branch).
    NotANumber {
        /// 0-based record index.
        record: usize,
        /// 1-based column in that record.
        column: usize,
        /// The item's text.
        text: String,
    },
}

/// gfortran's list-directed `READ(LU,*)` of `n` reals from a file, starting
/// at the first of `records` (the file's remaining lines). Returns the values
/// and the number of records the read used: the next `READ` starts after them.
///
/// The read moves on to the next record while it needs values, so a pair can
/// span lines and blank lines are skipped. A record end counts as a blank,
/// except that a `,` at the start of a record after a value is only a
/// separator and a `;` there is an error, as gfortran does.
// Ported from AVL 3.52 airutil.f: READBL (READ(LU,*,END=56,ERR=99) XBT, YBT, gfortran's list-directed rules)
pub fn read_reals_from_records(
    records: &[&str],
    n: usize,
) -> Result<(Vec<RecordField>, usize), RecordsError> {
    read_items_from_records(records, &vec![Item::Real; n])
}

/// [`read_reals_from_records`] for items of the given types: an
/// [`Item::Integer`] item that is not a whole number is a
/// [`RecordsError::NotANumber`] (the `ERR=` branch); integers come back as
/// exact `f64` values.
// Mirrors gfortran's list-directed READ(LU,*) (e.g. amode.f: EIGINP, READ(LU,*,END=20,ERR=90) IR, SIGMA, OMEGA)
pub fn read_items_from_records(
    records: &[&str],
    items: &[Item],
) -> Result<(Vec<RecordField>, usize), RecordsError> {
    let n = items.len();
    if n == 0 {
        return Ok((Vec::new(), 0));
    }
    let integer: Vec<bool> = items.iter().map(|&i| i == Item::Integer).collect();
    // A read that succeeds or fails on a value within the first k records
    // does the same with more of them, so join a few records at a time.
    let mut k = 1;
    loop {
        let k_now = k.min(records.len());
        let joined = records[..k_now].join("\n");
        match list_read(joined.as_bytes(), n, &joined, &integer) {
            Ok(fields) => {
                let place = |column: usize| locate(&records[..k_now], column);
                let out: Vec<RecordField> = fields
                    .iter()
                    .map(|f| {
                        let (record, column) = place(f.column);
                        RecordField {
                            value: f.value,
                            record,
                            column,
                        }
                    })
                    .collect();
                let used = out.last().map_or(0, |f| f.record + 1);
                return Ok((out, used));
            }
            Err(ListError::Bad { column, text, .. }) => {
                let (record, column) = locate(&records[..k_now], column);
                return Err(RecordsError::NotANumber {
                    record,
                    column,
                    text,
                });
            }
            Err(ListError::End { .. }) if k_now == records.len() => {
                return Err(RecordsError::End);
            }
            Err(ListError::End { .. }) => k *= 2,
        }
    }
}

/// The 0-based record and 1-based column of 1-based character `column` of
/// `records` joined with `\n`.
fn locate(records: &[&str], mut column: usize) -> (usize, usize) {
    for (i, r) in records.iter().enumerate() {
        let len = r.chars().count();
        if column <= len + 1 {
            return (i, column);
        }
        column -= len + 1;
    }
    (records.len().saturating_sub(1), column)
}

/// The type of one item of a list-directed `READ`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// A `REAL` variable.
    Real,
    /// An `INTEGER` variable (default kind, 32 bits): an optional sign and
    /// digits only, so `1.0` is an error.
    Integer,
}

/// A list-directed `READ(LINE,*)` of items of the given types, as
/// [`read_reals`]; integers come back as exact `f64` values.
// Mirrors gfortran's list-directed READ as AVL 3.52 uses it (e.g. ainput.f: READ (LINE,*,ERR=990) IYSYM, IZSYM, ZSYM)
pub fn read_items(line: &str, items: &[Item]) -> Result<Vec<Field>, ReadError> {
    let integer: Vec<bool> = items.iter().map(|&i| i == Item::Integer).collect();
    list_read(line.as_bytes(), items.len(), line, &integer).map_err(|e| match e {
        ListError::Bad {
            column,
            text,
            integer: false,
        } => ReadError::NotANumber { column, text },
        ListError::Bad {
            column,
            text,
            integer: true,
        } => ReadError::NotAnInteger { column, text },
        ListError::End { column, wanted, .. } => ReadError::EndOfLine { column, wanted },
    })
}

/// GETFLT's own field count (its loop over `IPASS`), with 0-based `k`.
fn count_fields(rec: &[u8], ilen: usize) -> usize {
    let ilenp = ilen + 2;
    let mut n = 0;
    let mut k = 0; // Fortran K - 1
    for _ in 0..ilen {
        // INDEX finds the next blank and comma at or after K; the appended
        // " ," guarantees both exist.
        let kspace = k + rec[k..ilenp].iter().position(|&c| c == b' ').unwrap();
        let kcomma = k + rec[k..ilenp].iter().position(|&c| c == b',').unwrap();
        if k == kspace {
            k += 1;
        } else if k == kcomma {
            n += 1;
            k += 1;
        } else {
            n += 1;
            k = kspace.min(kcomma) + 1;
        }
        if k >= ilen {
            break;
        }
    }
    n
}

/// Why the list-directed read failed (mapped to [`GetfltError`] or [`ReadError`]).
enum ListError {
    /// A bad item; `integer` when an INTEGER item was being read.
    Bad {
        column: usize,
        text: String,
        integer: bool,
    },
    /// The record ended before `wanted` items were read.
    End {
        column: usize,
        wanted: usize,
        values: usize,
    },
}

/// Where the list-directed read stands between items.
#[derive(Clone, Copy, PartialEq)]
enum Sep {
    /// At the start of the read: a comma here is a null value.
    Start,
    /// Just after a comma or `;`: a comma here is a null value.
    Comma,
    /// After a value separated by blanks only, on the same record.
    Blank,
    /// After the end of a record that followed a value (or the first record):
    /// a comma here is only a separator, and a `;` is an error.
    AfterRecord,
}

/// gfortran's list-directed `READ(REC,*)` of `nread` reals from `rec`.
fn list_read(
    rec: &[u8],
    nread: usize,
    input: &str,
    integer: &[bool],
) -> Result<Vec<Field>, ListError> {
    let col = |pos: usize| input.get(..pos).map_or(pos, |s| s.chars().count()) + 1;
    let is_blank = |c: u8| c == b' ' || c == b'\t';
    let mut out: Vec<Field> = Vec::with_capacity(nread);
    let mut pos = 0;
    let mut sep = Sep::Start;
    let mut values = 0;
    let is_int = |i: usize| integer.get(i).copied().unwrap_or(false);
    // A pending repeat: (count left, value or None for nulls, column, and
    // whether the value was read as an integer).
    let mut repeat: Option<(usize, Option<f64>, usize, bool)> = None;

    while out.len() < nread {
        if let Some((left, value, column, int)) = repeat {
            // gfortran refuses to repeat a value into an item of another type.
            if value.is_some() && int != is_int(out.len()) {
                return Err(ListError::Bad {
                    column,
                    integer: is_int(out.len()),
                    text: String::from_utf8_lossy(&rec[column - 1..])
                        .split([' ', '\t', ',', '/'])
                        .next()
                        .unwrap_or("")
                        .to_string(),
                });
            }
            out.push(Field { value, column });
            repeat = if left > 1 {
                Some((left - 1, value, column, int))
            } else {
                None
            };
            continue;
        }
        // Blanks, and record ends (`\n`, only in a read that spans records).
        loop {
            while pos < rec.len() && is_blank(rec[pos]) {
                pos += 1;
            }
            if pos < rec.len() && rec[pos] == b'\n' {
                pos += 1;
                if sep != Sep::Comma {
                    sep = Sep::AfterRecord;
                }
                continue;
            }
            break;
        }
        if pos >= rec.len() {
            return Err(ListError::End {
                column: col(rec.len()),
                wanted: nread,
                values,
            });
        }
        match rec[pos] {
            b'/' => {
                // The read ends; the remaining fields keep their old values.
                while out.len() < nread {
                    out.push(Field {
                        value: None,
                        column: col(pos),
                    });
                }
                break;
            }
            b',' if sep == Sep::AfterRecord => {
                pos += 1;
                sep = Sep::Comma;
                continue;
            }
            b',' if matches!(sep, Sep::Start | Sep::Comma) => {
                out.push(Field {
                    value: None,
                    column: col(pos),
                });
                pos += 1;
                continue;
            }
            // gfortran takes a ';' as a null value only after a value that
            // blanks ended; at the start, after a comma or after another ';'
            // it is an error (read below as a bad value).
            b';' if sep == Sep::Blank => {
                out.push(Field {
                    value: None,
                    column: col(pos),
                });
                pos += 1;
                sep = Sep::Comma;
                continue;
            }
            _ => {}
        }

        // A value: everything up to the next separator.
        let start = pos;
        while pos < rec.len() && !is_blank(rec[pos]) && !matches!(rec[pos], b',' | b'/' | b'\n') {
            pos += 1;
        }
        let text = &rec[start..pos];
        let bad = || ListError::Bad {
            column: col(start),
            text: String::from_utf8_lossy(text).into_owned(),
            integer: is_int(out.len()),
        };
        let (count, body) = split_repeat(text).ok_or_else(bad)?;
        let value = if body.is_empty() && count.is_some() {
            None
        } else if is_int(out.len()) {
            Some(fortran_integer(body).ok_or_else(bad)?)
        } else {
            Some(fortran_real(body).ok_or_else(bad)?)
        };
        if value.is_some() {
            values += count.unwrap_or(1);
        }
        let field = Field {
            value,
            column: col(start),
        };
        out.push(field);
        if let Some(r) = count
            && r > 1
        {
            repeat = Some((r - 1, value, field.column, is_int(out.len() - 1)));
        }

        // The separator after the value: blanks, then at most one comma.
        while pos < rec.len() && is_blank(rec[pos]) {
            pos += 1;
        }
        if pos < rec.len() && rec[pos] == b',' {
            pos += 1;
            sep = Sep::Comma;
        } else {
            sep = Sep::Blank;
        }
    }
    Ok(out)
}

/// Split a list-directed repeat count `r*` off a field: `(Some(r), rest)`, or
/// `(None, text)` when there is none. `None` for a bad or zero count.
fn split_repeat(text: &[u8]) -> Option<(Option<usize>, &[u8])> {
    match text.iter().position(|&c| c == b'*') {
        None => Some((None, text)),
        Some(k) => {
            let digits = &text[..k];
            if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let r: usize = std::str::from_utf8(digits).ok()?.parse().ok()?;
            if r == 0 {
                return None;
            }
            Some((Some(r), &text[k + 1..]))
        }
    }
}

/// A default-kind integer in list-directed input: an optional sign and at
/// least one digit, within the 32-bit range.
fn fortran_integer(text: &[u8]) -> Option<f64> {
    let s = std::str::from_utf8(text).ok()?;
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let v: i32 = s.strip_prefix('+').unwrap_or(s).parse().ok()?;
    Some(f64::from(v))
}

/// A real in list-directed input, as gfortran reads it: an optional sign,
/// digits with an optional point (at least one digit), and an optional
/// exponent written `E`, `D` or `Q` with an optional sign, or a sign alone
/// (`1.5+3` is 1500); or `Inf`, `Infinity` or `NaN` in any case.
fn fortran_real(text: &[u8]) -> Option<f64> {
    let s = std::str::from_utf8(text).ok()?;
    let (sign, body) = match s.as_bytes().first()? {
        b'+' => (1.0, &s[1..]),
        b'-' => (-1.0, &s[1..]),
        _ => (1.0, s),
    };
    let lower = body.to_ascii_lowercase();
    if lower == "inf" || lower == "infinity" {
        return Some(sign * f64::INFINITY);
    }
    if lower == "nan" {
        // gfortran keeps the sign: `-NaN` reads as a negative NaN (T766).
        return Some(if sign < 0.0 { -f64::NAN } else { f64::NAN });
    }
    let b = body.as_bytes();
    let mut i = 0;
    let mut digits = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    let mantissa = &body[..i];
    let mut exponent = String::new();
    if i < b.len() {
        let mut j = i;
        if matches!(b[j], b'e' | b'E' | b'd' | b'D' | b'q' | b'Q') {
            j += 1;
        } else if !matches!(b[j], b'+' | b'-') {
            return None;
        }
        let mut exp_sign = "";
        if j < b.len() && matches!(b[j], b'+' | b'-') {
            exp_sign = if b[j] == b'-' { "-" } else { "" };
            j += 1;
        }
        let exp_start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j == exp_start || j != b.len() {
            return None;
        }
        exponent = format!("e{exp_sign}{}", &body[exp_start..j]);
    }
    let v: f64 = format!("{mantissa}{exponent}").parse().ok()?;
    Some(sign * v)
}

/// The input ended while a menu waited for a line (AVL stops with a Fortran
/// end-of-file error there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputEnded;

impl std::fmt::Display for InputEnded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the input ended while a menu waited for a line")
    }
}

impl std::error::Error for InputEnded {}

/// `ASKR(prompt, value)`: a blank line keeps `value`, and so does a null
/// (`,`); a line whose first 80 characters are not a number asks again.
///
/// # Errors
/// [`InputEnded`] when the input ends at the question.
// Ported from AVL 3.52 userio.f: ASKR
pub fn askr<'i>(
    prompt: &str,
    value: f64,
    input: &mut impl Iterator<Item = &'i str>,
    out: &mut String,
) -> Result<f64, InputEnded> {
    loop {
        out.push('\n');
        out.push_str(prompt);
        out.push_str("   r>  ");
        let l: String = input.next().ok_or(InputEnded)?.chars().take(80).collect();
        if l.trim_matches(' ').is_empty() {
            return Ok(value);
        }
        if let Ok(f) = read_reals(&l, 1) {
            return Ok(f[0].value.unwrap_or(value));
        }
    }
}

/// `ASKC`'s split of a line into a 4-character upper-case command and
/// the argument text.
// Ported from AVL 3.52 userio.f: ASKC
#[must_use]
pub fn askc_split(line: &str) -> (String, String) {
    // READ (*,1020) LINE: 128 characters, blank-padded; leading blanks
    // stripped.
    let raw: String = line.chars().take(128).collect();
    let text = raw.trim_start_matches(' ');
    let mut padded: Vec<char> = text.chars().collect();
    padded.resize(128, ' ');
    // The first blank, sign, point, comma or digit (0-based); none in 128
    // characters gives K = 5.
    let is_stop = |c: char| matches!(c, ' ' | '-' | '+' | '.' | ',') || c.is_ascii_digit();
    let k = padded.iter().position(|&c| is_stop(c)).unwrap_or(4);
    let com: String = if k == 0 {
        padded[..4].iter().collect()
    } else {
        padded[..k.min(4)].iter().collect()
    };
    let com = format!("{:<4}", com.to_ascii_uppercase());
    // CARGS = LINE(K:128) into the caller's 80 characters, then STRIP:
    // the 80 characters are counted from K, blanks included.
    let args: String = padded[k..].iter().take(80).collect();
    (com, args.trim_matches(' ').to_string())
}

#[cfg(test)]
mod tests {

    #[test]
    fn readi_keeps_values_on_blank_and_error() {
        let mut v = [0];
        assert!(!readi("", &mut v));
        assert_eq!(v, [0]);
        assert!(!readi("  7", &mut v));
        assert_eq!(v, [7]);
        assert!(readi("x", &mut v));
        assert_eq!(v, [7]);
        assert!(readi("1.5", &mut v));
        assert_eq!(v, [7]);
        assert!(!readi("-1 9", &mut v));
        assert_eq!(v, [-1]);
        let mut two = [3, 4];
        assert!(!readi("5", &mut two));
        assert_eq!(two, [5, 4]);
        assert!(!readi(",8", &mut two));
        assert_eq!(two, [5, 8]);
        // Only 80 characters are read.
        let far = format!("{}9", " ".repeat(80));
        assert!(!readi(&far, &mut v));
        assert_eq!(v, [-1]);
    }
    use super::*;
    use proptest::prelude::*;

    /// Values of `getflt_fields(text, n)`, with `None` for null fields.
    fn vals(text: &str, n: usize) -> Vec<Option<f64>> {
        getflt_fields(text, n)
            .unwrap()
            .iter()
            .map(|f| f.value)
            .collect()
    }

    #[test]
    fn avl_counting_quirks() {
        assert_eq!(vals("1 2 3", 0), [Some(1.0), Some(2.0), Some(3.0)]);
        assert_eq!(vals("1\t2", 0), [Some(1.0)]);
        assert_eq!(vals("1,,2", 0), [Some(1.0), None, Some(2.0)]);
        assert_eq!(vals("1 2 / 3", 0), [Some(1.0), Some(2.0), None, None]);
        assert_eq!(vals(",1", 0), [None, Some(1.0)]);
        assert_eq!(vals("1,", 0), [Some(1.0)]);
        assert_eq!(vals("2*7 1", 0), [Some(7.0), Some(7.0)]);
        assert_eq!(vals("3* 1", 0), [None, None]);
        assert_eq!(vals("1 ; 2", 0), [Some(1.0), None, Some(2.0)]);
        assert_eq!(vals("1 2 ! 3", 0), [Some(1.0), Some(2.0)]);
        assert_eq!(vals("!1 2", 0), []);
        assert_eq!(vals("", 0), []);
        assert_eq!(vals("   ", 3), []);
        // N limits the fields read; 0 reads them all.
        assert_eq!(vals("1 2 3 4", 2), [Some(1.0), Some(2.0)]);
        assert_eq!(vals("1 2", 5), [Some(1.0), Some(2.0)]);
    }

    #[test]
    fn fortran_real_forms() {
        let one = |t: &str| vals(t, 0)[0].unwrap();
        assert_eq!(one("1.5+3"), 1500.0);
        assert_eq!(one("2-1"), 0.2);
        assert_eq!(one("1.0D-3"), 1.0e-3);
        assert_eq!(one("1q2"), 100.0);
        assert_eq!(one(".5"), 0.5);
        assert_eq!(one("5."), 5.0);
        assert_eq!(one("+4"), 4.0);
        assert_eq!(one("-0").to_bits(), (-0.0f64).to_bits());
        assert_eq!(one("2.5e-310"), 2.5e-310);
        assert_eq!(one("inf"), f64::INFINITY);
        assert_eq!(one("-Infinity"), f64::NEG_INFINITY);
        assert!(one("NaN").is_nan());
        // The sign of a NaN as gfortran 13 reads it (bits checked with a
        // list-directed READ into REAL*8, T766).
        assert_eq!(one("-NaN").to_bits(), 0xFFF8_0000_0000_0000);
        assert_eq!(one("nan").to_bits(), 0x7FF8_0000_0000_0000);
        assert_eq!(one("+NAN").to_bits(), 0x7FF8_0000_0000_0000);
        assert_eq!(
            getflt_fields("1,5e", 0),
            Err(GetfltError::NotANumber {
                column: 3,
                text: "5e".into()
            })
        );
        for bad in [
            "abc", "1.2.3", "e5", "+", "-", ".", "1e", "1e+", "x7", "*", "2**3", "0*5", "1;2",
            "infx",
        ] {
            assert_eq!(
                getflt_fields(bad, 0),
                Err(GetfltError::NotANumber {
                    column: 1,
                    text: bad.to_string()
                }),
                "{bad}"
            );
        }
    }

    #[test]
    fn exact_errors() {
        let e = getflt_fields("  1.0 abc 3", 0).unwrap_err();
        assert_eq!(
            e,
            GetfltError::NotANumber {
                column: 7,
                text: "abc".into()
            }
        );
        assert_eq!(e.to_string(), "column 7: expected a number, found 'abc'");
        let e = getflt_fields("1 ,2", 0).unwrap_err();
        assert_eq!(
            e,
            GetfltError::PastEnd {
                column: 5,
                fields: 3,
                values: 2
            }
        );
        assert_eq!(
            e.to_string(),
            "column 5: AVL counts 3 fields here but the line holds only 2 (a blank before a \
             comma, as in '1 ,2'); AVL stops with a runtime error"
        );
        // With N = 2 the same line reads fine.
        assert_eq!(vals("1 ,2", 2), [Some(1.0), Some(2.0)]);
    }

    #[test]
    fn only_128_columns_are_read() {
        let line = format!("{}45 6", " ".repeat(126));
        assert_eq!(vals(&line, 0), [Some(45.0)]);
        let line = format!("{}123", " ".repeat(126));
        assert_eq!(vals(&line, 0), [Some(12.0)]);
        let fields = getflt_fields(&format!("{}7", " ".repeat(127)), 0).unwrap();
        assert_eq!(
            fields,
            [Field {
                value: Some(7.0),
                column: 128
            }]
        );
        assert_eq!(vals(&format!("{}7", " ".repeat(128)), 0), []);
    }

    #[test]
    fn getflt_keeps_old_values_in_null_fields() {
        let mut a = [9.0; 6];
        assert_eq!(getflt("1,,3 / 4", &mut a, 0), Ok(5));
        assert_eq!(a, [1.0, 9.0, 3.0, 9.0, 9.0, 9.0]);
        let mut a = [9.0; 2];
        assert_eq!(getflt("5 6 7", &mut a, 2), Ok(2));
        assert_eq!(a, [5.0, 6.0]);
    }

    #[test]
    fn read_reals_rules() {
        let v = |t: &str, n: usize| -> Vec<Option<f64>> {
            read_reals(t, n).unwrap().iter().map(|f| f.value).collect()
        };
        assert_eq!(v("0.5 2 3", 1), [Some(0.5)]);
        assert_eq!(v("1 2 3 4", 3), [Some(1.0), Some(2.0), Some(3.0)]);
        assert_eq!(v("1\t2", 2), [Some(1.0), Some(2.0)]);
        assert_eq!(v("1,,3", 3), [Some(1.0), None, Some(3.0)]);
        assert_eq!(v("1 , 2", 2), [Some(1.0), Some(2.0)]);
        assert_eq!(v("1 / 2", 3), [Some(1.0), None, None]);
        assert_eq!(v("2*4.5", 2), [Some(4.5), Some(4.5)]);
        assert_eq!(v("", 0), []);
        // No 128-column limit, unlike GETFLT.
        let long = format!("{}9", " ".repeat(200));
        assert_eq!(v(&long, 1), [Some(9.0)]);
        // '!' is an ordinary character for READ: the comment is read too.
        assert_eq!(
            read_reals("1 2 ! three", 3),
            Err(ReadError::NotANumber {
                column: 5,
                text: "!".into()
            })
        );
        let e = read_reals("1 2", 3).unwrap_err();
        assert_eq!(
            e,
            ReadError::EndOfLine {
                column: 4,
                wanted: 3
            }
        );
        assert_eq!(
            e.to_string(),
            "column 4: the line ends before 3 numbers were read; AVL stops with a runtime error"
        );
        let e = read_reals("1 x", 2).unwrap_err();
        assert_eq!(e.to_string(), "column 3: expected a number, found 'x'");
    }

    fn numbers() -> impl Strategy<Value = Vec<f64>> {
        prop::collection::vec(-1.0e6f64..1.0e6, 0..8)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        /// Numbers printed in Rust's shortest form and separated by blanks or
        /// commas are read back exactly.
        #[test]
        fn reads_printed_numbers_exactly(xs in numbers(), comma in any::<bool>()) {
            let sep = if comma { "," } else { " " };
            let text = xs.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(sep);
            prop_assume!(text.len() <= GETFLT_COLUMNS);
            let got = vals(&text, 0);
            prop_assert_eq!(got, xs.iter().map(|&x| Some(x)).collect::<Vec<_>>());
        }

        /// Reading fewer fields gives a prefix of reading them all.
        #[test]
        fn limited_read_is_a_prefix(text in "[0-9 ,/;*.!\\t-]{0,40}", n in 1usize..6) {
            if let Ok(all) = getflt_fields(&text, 0) {
                let some = getflt_fields(&text, n).unwrap();
                prop_assert_eq!(&some[..], &all[..some.len()]);
                prop_assert_eq!(some.len(), all.len().min(n));
            }
        }

        /// GETFLT is its field count followed by this READ: on a line it reads
        /// whole (no '!', at most 128 columns), reading n <= count items gives
        /// the same result both ways.
        #[test]
        fn getflt_is_count_then_read(text in "[0-9 ,/;*.e+\t-]{0,60}", n in 1usize..6) {
            let mut rec = text.as_bytes().to_vec();
            rec.extend_from_slice(b" ,");
            prop_assume!(count_fields(&rec, text.len()) >= n);
            match (getflt_fields(&text, n), read_reals(&text, n)) {
                (Ok(a), Ok(b)) => prop_assert_eq!(a, b),
                (Err(GetfltError::NotANumber { column, text: t }),
                 Err(ReadError::NotANumber { column: c2, text: t2 })) => {
                    prop_assert_eq!((column, t), (c2, t2));
                }
                (Err(GetfltError::PastEnd { column, .. }), Err(ReadError::EndOfLine { column: c2, .. })) => {
                    prop_assert_eq!(column, c2);
                }
                (a, b) => prop_assert!(false, "GETFLT {:?} but READ {:?}", a, b),
            }
        }

        /// Reading one item more extends a successful read by one item.
        #[test]
        fn reading_more_extends(text in "[0-9 ,/*.\t-]{0,40}", n in 0usize..6) {
            if let (Ok(a), Ok(b)) = (read_reals(&text, n), read_reals(&text, n + 1)) {
                prop_assert_eq!(&b[..n], &a[..]);
            }
        }

        /// Never panics, and every field column lies within the line.
        #[test]
        fn columns_are_inside_the_line(text in "[0-9a-e ,/;*.!+\\t-]{0,140}") {
            if let Ok(fields) = getflt_fields(&text, 0) {
                for f in fields {
                    prop_assert!(f.column >= 1 && f.column <= text.chars().count().max(1));
                }
            }
        }
    }
}

#[cfg(test)]
mod askr_tests {
    use super::{InputEnded, askr};

    fn ask(lines: &[&str], value: f64) -> (Result<f64, InputEnded>, String) {
        let mut out = String::new();
        let got = askr("Enter mass", value, &mut lines.iter().copied(), &mut out);
        (got, out)
    }

    const PROMPT: &str = "\nEnter mass   r>  ";

    /// T1876: ASKR keeps the value on a blank line, takes a number, asks
    /// again (prompt repeated) after a line that is not a number, keeps the
    /// value on a null (`,`), reads only the first 80 characters, and stops
    /// when the input ends.
    #[test]
    fn askr_reads_as_avl() {
        assert_eq!(ask(&[""], 3.0), (Ok(3.0), PROMPT.to_string()));
        assert_eq!(ask(&["   "], 3.0).0, Ok(3.0));
        assert_eq!(ask(&["2.5"], 3.0), (Ok(2.5), PROMPT.to_string()));
        assert_eq!(ask(&[" -1e2 7"], 3.0).0, Ok(-100.0));
        assert_eq!(ask(&["abc", "x1", "4"], 3.0), (Ok(4.0), PROMPT.repeat(3)));
        assert_eq!(ask(&[","], 3.0).0, Ok(3.0));
        let past_80 = format!("{}9", " ".repeat(80));
        assert_eq!(ask(&[&past_80], 3.0).0, Ok(3.0));
        let at_80 = format!("{}9", " ".repeat(79));
        assert_eq!(ask(&[&at_80], 3.0).0, Ok(9.0));
        assert_eq!(ask(&["abc"], 3.0), (Err(InputEnded), PROMPT.repeat(2)));
        assert_eq!(ask(&[], 3.0).0, Err(InputEnded));
    }
}
