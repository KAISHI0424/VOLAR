//! Input text as AVL reads it: bytes.
//!
//! AVL reads its files byte by byte, and its column limits (80, 40, 16, ...)
//! count bytes. VOLAR reads UTF-8 text as characters (with the non-ASCII
//! warning, since a limit can then cut differently from AVL), and any other
//! text as Latin-1: one character per byte, so every limit cuts exactly
//! where AVL's does.

use std::borrow::Cow;
use std::cell::Cell;
use std::path::Path;

/// Text decoded from a file's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded<'a> {
    /// The text.
    pub text: Cow<'a, str>,
    /// `true` when the bytes were not UTF-8 and were read as Latin-1, one
    /// character per byte.
    pub latin1: bool,
}

/// `bytes` as UTF-8 if they are valid UTF-8, otherwise as Latin-1 (each
/// byte the character with that code, U+0000 to U+00FF).
pub fn decode(bytes: &[u8]) -> Decoded<'_> {
    match std::str::from_utf8(bytes) {
        Ok(s) => Decoded {
            text: Cow::Borrowed(s),
            latin1: false,
        },
        Err(_) => Decoded {
            text: Cow::Owned(bytes.iter().map(|&b| char::from(b)).collect()),
            latin1: true,
        },
    }
}

/// The byte order mark a UTF-8 file can start with (Windows' programs write
/// one). AVL reads its three bytes as text.
pub const UTF8_MARK: &[u8] = b"\xef\xbb\xbf";

/// Whether `bytes` start with UTF-16's byte order mark, of either order: no
/// text AVL can read, and not one [`decode`] makes sense of.
#[must_use]
pub fn is_utf16(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff")
}

/// A byte order mark at the start of a file's text (T3213).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// [`UTF8_MARK`]: AVL reads its three bytes as text.
    Utf8,
    /// UTF-16's ([`is_utf16`]): AVL can't read the file.
    Utf16,
}

/// The mark that `text`, from [`decode`] or with a character per byte,
/// starts with.
#[must_use]
pub fn mark(text: &str) -> Option<Mark> {
    if text.starts_with(['\u{feff}']) || text.starts_with("\u{ef}\u{bb}\u{bf}") {
        Some(Mark::Utf8)
    } else if text.starts_with("\u{ff}\u{fe}") || text.starts_with("\u{fe}\u{ff}") {
        Some(Mark::Utf16)
    } else {
        None
    }
}

/// What a UTF-16 file is, after "the file is ".
pub const UTF16_TEXT: &str = "UTF-16 text (Windows PowerShell's > and Notepad's \"UTF-16\" write it), which AVL can't read: save it as UTF-8 without a byte order mark";

impl Mark {
    /// What the mark means for the file: a warning's message, or a UTF-16
    /// file's error.
    #[must_use]
    pub fn message(self) -> String {
        match self {
            Self::Utf8 => "the file starts with a UTF-8 byte order mark, which AVL reads as text \
                           of its first line: save it without one"
                .to_string(),
            Self::Utf16 => format!("the file is {UTF16_TEXT}"),
        }
    }
}

/// The text of a file that only VOLAR reads, a `.polars` side file or a polar
/// table (T3850): UTF-8 without its byte order mark, which AVL does not see
/// here and Excel's "CSV UTF-8" writes, or else Latin-1 as in [`decode`].
///
/// # Errors
/// The system's, or [`std::io::ErrorKind::InvalidData`] for UTF-16 and for a
/// file that is neither UTF-8 nor text (it has a NUL byte).
pub fn read_polar_text(path: &Path) -> std::io::Result<String> {
    let refused = |why: &str| Err(std::io::Error::new(std::io::ErrorKind::InvalidData, why));
    let bytes = std::fs::read(path)?;
    if is_utf16(&bytes) {
        return refused("the file is UTF-16 text: save it as UTF-8");
    }
    let text = decode(bytes.strip_prefix(UTF8_MARK).unwrap_or(&bytes));
    if text.latin1 && bytes.contains(&0) {
        return refused("the file is not text");
    }
    Ok(text.text.into_owned())
}

/// Text read back as Latin-1 bytes: each character U+0000 to U+00FF as its
/// byte, or `None` if the text has a character beyond U+00FF.
pub fn latin1_bytes(text: &str) -> Option<Vec<u8>> {
    text.chars().map(|c| u8::try_from(c).ok()).collect()
}

thread_local! {
    /// Whether [`byte_field`] counts a byte per character
    /// ([`with_latin1_widths`]).
    static LATIN1_WIDTHS: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` with the fields of AVL's listings ([`byte_field`]) counted for
/// texts read as Latin-1 (`latin1` true: a byte per character) or as UTF-8
/// (false, the rule outside this function). It holds for this thread until
/// `f` ends, by a panic too.
///
/// The listings take plain names and titles, which don't say how their file
/// was read; whoever read the file wraps the call that prints them.
pub fn with_latin1_widths<T>(latin1: bool, f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            LATIN1_WIDTHS.set(self.0);
        }
    }
    let _restore = Restore(LATIN1_WIDTHS.replace(latin1));
    f()
}

/// The rule this thread's fields follow now, to hand to other threads.
#[must_use]
pub fn latin1_widths() -> bool {
    LATIN1_WIDTHS.get()
}

/// `text` as the bytes AVL would write: its Latin-1 bytes inside
/// [`with_latin1_widths`] (its UTF-8 ones when it has a character past
/// U+00FF), its UTF-8 bytes outside.
#[must_use]
pub fn text_bytes(text: &str) -> Vec<u8> {
    latin1_widths()
        .then(|| latin1_bytes(text))
        .flatten()
        .unwrap_or_else(|| text.as_bytes().to_vec())
}

/// AVL's `bytes` as text: a character for each inside [`with_latin1_widths`],
/// so that [`text_bytes`] gives them back, and [`decode`]d outside.
#[must_use]
pub fn bytes_text(bytes: &[u8]) -> Cow<'_, str> {
    if latin1_widths() {
        bytes.iter().map(|&b| char::from(b)).collect()
    } else {
        decode(bytes).text
    }
}

/// `text` in a Fortran `CHARACTER*width` field: padded with blanks, or cut
/// after `width` bytes, each character counting its UTF-8 bytes or, inside
/// [`with_latin1_widths`], one. AVL cuts bytes; a UTF-8 character that
/// would be split is left out whole (and its bytes padded with blanks), so
/// the result is always `width` bytes of valid text.
#[must_use]
pub fn byte_field(text: &str, width: usize) -> String {
    let latin1 = latin1_widths();
    let mut used = 0;
    let mut out = String::with_capacity(width);
    for c in text.chars() {
        let bytes = if latin1 { 1 } else { c.len_utf8() };
        if used + bytes > width {
            break;
        }
        used += bytes;
        out.push(c);
    }
    out.extend(std::iter::repeat_n(' ', width - used));
    out
}

/// A file name typed in a session whose texts are a byte per character
/// (`latin1`): the name its bytes spell in UTF-8, where they do, so that
/// UTF-8 keystrokes beside a Latin-1 configuration name the same file as
/// they do for AVL. Any other name as it is.
#[must_use]
pub fn typed_file_name(name: &str, latin1: bool) -> Cow<'_, str> {
    if !latin1 || name.is_ascii() {
        return Cow::Borrowed(name);
    }
    match latin1_bytes(name).map(String::from_utf8) {
        Some(Ok(typed)) => Cow::Owned(typed),
        _ => Cow::Borrowed(name),
    }
}

/// Read a file's text with [`decode`].
pub fn read_text(path: &std::path::Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(decode(&bytes).text.into_owned())
}

/// Read the `AFILE` or `BFILE` file `name` of a `.avl` file in folder
/// `dir` (an absolute name as it is), as AVL opens it: the text, or why it
/// can't be read, followed by the path tried and the folder it was looked
/// for in (task T622): `<OS message>; tried <path>, in folder <folder>`
/// (`in the current folder` when the `.avl` file's folder is empty), the
/// path with the system's own separators.
pub fn read_shape_file(dir: &std::path::Path, name: &str) -> Result<String, String> {
    let path = dir.join(name);
    read_text(&path).map_err(|e| {
        // Rebuilt from its components, so the message shows the system's
        // own separators whatever mix the folder and name were written
        // with (`tests/data` inside a Windows path, or a path from a
        // `file:` URI in the language server).
        let path: std::path::PathBuf = path.components().collect();
        let folder = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => format!("folder {}", p.display()),
            _ => "the current folder".to_string(),
        };
        let why = missing(dir, &path, &e);
        let there = &why[e.to_string().len()..];
        format!("{e}; tried {}, in {folder}{there}", path.display())
    })
}

/// How many files and folders [`missing`] looks at.
const LOOKED_AT: usize = 4000;

/// Why the file `path`, which a file in the folder `dir` names, can't be
/// read (`error`); where there is none, with the file that is likely meant
/// (T3520), as a name from `dir`: `; there is foils/sd7037.dat`.
///
/// It has the same name, or one that differs in capitals alone, and is in
/// the folder `path` is in, in `dir` or up to two folders below it, or it has
/// the very name in the folder above `dir`; the first in this order, and one
/// of the very name before the others.
#[must_use]
pub fn missing(dir: &Path, path: &Path, error: &std::io::Error) -> String {
    let there = (error.kind() == std::io::ErrorKind::NotFound)
        .then(|| likely(dir, path))
        .flatten();
    there.map_or_else(|| error.to_string(), |name| format!("{error}{THERE}{name}"))
}

const THERE: &str = "; there is ";

/// The likely file that a `message` with [`missing`]'s words names (T3529),
/// also where an airfoil's warning goes on after it.
#[must_use]
pub fn likely_in(message: &str) -> Option<&str> {
    let (_, name) = message.split_once(THERE)?;
    let end = name.find("); AVL 3.52 ").unwrap_or(name.len());
    Some(&name[..end])
}

/// The file that [`missing`] names for `path`, whether that exists or not.
#[must_use]
pub fn likely(dir: &Path, path: &Path) -> Option<String> {
    let wanted = path.file_name()?.to_str()?;
    let lower = wanted.to_lowercase();
    // The folders to look in, each with its name from `dir` and how many
    // folders below it are looked in too.
    let beside = path.parent()?.strip_prefix(dir).ok();
    let own = beside.and_then(|p| p.to_str()).filter(|p| !p.is_empty());
    let mut folders = std::collections::VecDeque::new();
    folders.extend(own.map(|p| (format!("{}/", p.replace('\\', "/")), 0)));
    folders.push_back((String::new(), 2));
    let mut left = LOOKED_AT;
    // Every folder that is no deeper is looked in before those below it.
    while let Some((folder, below)) = folders.pop_front() {
        let place = if folder.is_empty() && dir.as_os_str().is_empty() {
            Path::new(".").to_path_buf()
        } else {
            dir.join(&folder)
        };
        let mut found: Vec<String> = Vec::new();
        let mut inside: Vec<String> = Vec::new();
        for entry in std::fs::read_dir(place)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
        {
            if left == 0 {
                break;
            }
            left -= 1;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if is_dir && below > 0 && !name.starts_with('.') {
                inside.push(name);
            } else if !is_dir && name.to_lowercase() == lower {
                found.push(name);
            }
        }
        found.sort_by_key(|name| (name != wanted, name.clone()));
        if let Some(name) = found.into_iter().next() {
            return Some(folder + &name);
        }
        inside.sort();
        folders.extend((inside.into_iter()).map(|name| (format!("{folder}{name}/"), below - 1)));
    }
    // The folder above may hold anything, so it is not listed.
    (dir.join("..").join(wanted).is_file()).then(|| format!("../{wanted}"))
}

/// `x` rounded to six significant digits, a half of the last one away from
/// zero (T3867, T3869): 1.015625 is 1.01563, as the pages of the VS Code
/// extension show it, where Rust's own format takes the even digit, 1.01562.
#[must_use]
pub fn six_digits(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    // The digits of a half end within 17, so 40 tell it from its neighbours.
    let exact = format!("{:.40e}", x.abs());
    let half = exact[7..].starts_with('5') && exact[8..41].bytes().all(|d| d == b'0');
    // The next number away from zero lies above the half.
    let above = if half {
        f64::from_bits(x.to_bits() + 1)
    } else {
        x
    };
    format!("{above:.5e}").parse().unwrap_or(x)
}

/// A number as VOLAR's CSV files have it: the shortest text that reads back to
/// the same bits, with an exponent below 1e-5 in size (`4.14e-17`, as JSON
/// has it, not `0.0000000000000000414`; T3562) and (T3579) from 1e16 on
/// (`1e300`, not a one with 300 zeros: a ratio such as the span efficiency
/// where the lift is round-off). `NaN`, `inf` and `-inf` as they are.
#[must_use]
pub fn csv_number(x: f64) -> String {
    let size = x.abs();
    if x != 0.0 && size < 1e-5 || size.is_finite() && size >= 1e16 {
        format!("{x:e}")
    } else {
        x.to_string()
    }
}

/// A CSV cell with [`csv_number`]'s text where it is a number of
/// `f64`'s own `to_string`; any other as it is.
#[must_use]
pub fn csv_shortened(cell: String) -> String {
    let digits = cell.strip_prefix('-').unwrap_or(&cell);
    let whole = |t: &str| t.len() > 16 && t.bytes().all(|b| b.is_ascii_digit());
    if !digits.starts_with("0.00000") && !whole(digits) {
        return cell;
    }
    match cell.parse::<f64>() {
        Ok(x) if x.to_string() == cell => csv_number(x),
        _ => cell,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_digits_round_a_half_away_from_zero() {
        // The page's side of the same file: sweep-results.test.ts.
        let rows = include_str!("../../../tests/data/sweep-where/six-digits.txt");
        let mut read = 0;
        for line in rows.lines() {
            let (x, want) = line.split_once(' ').unwrap();
            let x: f64 = x.parse().unwrap();
            assert_eq!(six_digits(x).to_string(), want, "{line}");
            read += 1;
        }
        assert_eq!(read, 19);
        for x in [f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(six_digits(x), x);
        }
        assert!(six_digits(f64::NAN).is_nan());
        assert_eq!(six_digits(-0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(six_digits(f64::MAX), 1.797_69e308);
        assert_eq!(six_digits(5e-324), 5e-324);
    }

    #[test]
    fn typed_file_names() {
        let bytes: String = "gr\u{f6}\u{df}e.run".bytes().map(char::from).collect();
        assert_eq!(typed_file_name(&bytes, true), "gr\u{f6}\u{df}e.run");
        // In a UTF-8 session a name is what it says.
        assert_eq!(typed_file_name(&bytes, false), bytes);
        // Latin-1 bytes that are no UTF-8, and letters past a byte.
        for name in ["gr\u{f6}\u{df}e.run", "\u{20ac}.run", "plane.run", ""] {
            assert_eq!(typed_file_name(name, true), name);
        }
    }

    #[test]
    fn a_field_is_padded_and_cut_in_bytes() {
        assert_eq!(byte_field("flap", 6), "flap  ");
        assert_eq!(byte_field("", 3), "   ");
        assert_eq!(byte_field("elevator", 4), "elev");
        assert_eq!(byte_field("ailer\u{f3}", 7), "ailer\u{f3}");
        // Cut inside the character: it is left out, its byte is a blank.
        assert_eq!(byte_field("ailer\u{f3}", 6), "ailer ");
        assert_eq!(byte_field("ailer\u{f3}", 6).len(), 6);
        // Nothing after the character that was split is kept.
        assert_eq!(byte_field("\u{f3}a", 1), " ");
    }

    #[test]
    fn a_latin1_field_counts_a_byte_per_character() {
        with_latin1_widths(true, || {
            assert_eq!(byte_field("ailer\u{f3}", 7), "ailer\u{f3} ");
            assert_eq!(byte_field("ailer\u{f3}", 6), "ailer\u{f3}");
            assert_eq!(byte_field("ailer\u{f3}", 5), "ailer");
            assert_eq!(text_bytes("\u{f3}a"), b"\xf3a");
            // Any bytes come back, UTF-8 ones too.
            let all: Vec<u8> = (0..=255).collect();
            assert_eq!(bytes_text(&all).chars().count(), 256);
            assert_eq!(text_bytes(&bytes_text(&all)), all);
            assert_eq!(bytes_text("\u{f3}".as_bytes()), "\u{c3}\u{b3}");
            assert_eq!(text_bytes("\u{f3}\u{3b1}"), "\u{f3}\u{3b1}".as_bytes());
            // Inside, the other rule; then this one again.
            with_latin1_widths(false, || {
                assert_eq!(byte_field("\u{f3}", 3), "\u{f3} ");
            });
            assert_eq!(byte_field("\u{f3}", 3), "\u{f3}  ");
        });
        assert_eq!(byte_field("\u{f3}", 3), "\u{f3} ");
        assert_eq!(text_bytes("\u{f3}a"), "\u{f3}a".as_bytes());
        assert_eq!(bytes_text("\u{f3}a".as_bytes()), "\u{f3}a");
        assert_eq!(bytes_text(b"\xf3a"), "\u{f3}a");
        // A panic inside doesn't leave the rule on.
        let caught = std::panic::catch_unwind(|| with_latin1_widths(true, || panic!("stop")));
        assert!(caught.is_err());
        assert_eq!(byte_field("\u{f3}", 3), "\u{f3} ");
    }

    proptest::proptest! {
        /// A field is always `width` bytes in the text's own encoding, and
        /// starts as the text does.
        #[test]
        fn a_field_is_width_bytes(text in "[ -~\u{a0}-\u{ff}]{0,60}", width in 0usize..50) {
            let utf8 = byte_field(&text, width);
            proptest::prop_assert_eq!(utf8.len(), width);
            let latin1 = with_latin1_widths(true, || byte_field(&text, width));
            let (got, all) = (latin1_bytes(&latin1).unwrap(), latin1_bytes(&text).unwrap());
            proptest::prop_assert_eq!(got.len(), width);
            let kept = all.len().min(width);
            proptest::prop_assert_eq!(&got[..kept], &all[..kept]);
            proptest::prop_assert!(got[kept..].iter().all(|b| *b == b' '));
            if text.is_ascii() {
                proptest::prop_assert_eq!(utf8, latin1);
            }
        }
    }

    /// T3850: UTF-8 without its mark, Latin-1, and what is no text.
    #[test]
    fn a_polar_files_text() {
        let path =
            std::env::temp_dir().join(format!("volar-polar-text-{}", volar_testdata::test_id()));
        let read = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            read_polar_text(&path).map_err(|e| (e.kind(), e.to_string()))
        };
        for text in ["", "Fl\u{fc}gel, 1\r\n", "a\0b", "\u{221e}"] {
            assert_eq!(read(text.as_bytes()).as_deref(), Ok(text));
            let marked = [UTF8_MARK, text.as_bytes()].concat();
            assert_eq!(read(&marked).as_deref(), Ok(text));
        }
        // One mark goes, not two; every other byte is a letter.
        let twice = [UTF8_MARK, UTF8_MARK].concat();
        assert_eq!(read(&twice).as_deref(), Ok("\u{feff}"));
        let bytes: Vec<u8> = (1..=255).collect();
        assert_eq!(latin1_bytes(&read(&bytes).unwrap()), Some(bytes));
        let invalid = std::io::ErrorKind::InvalidData;
        let utf16 = "the file is UTF-16 text: save it as UTF-8".to_string();
        for bytes in [b"\xff\xfea\0", b"\xfe\xff\0a"] {
            assert_eq!(read(bytes), Err((invalid, utf16.clone())));
        }
        let binary = (invalid, "the file is not text".to_string());
        assert_eq!(read(b"PK\0\xe9"), Err(binary));
        std::fs::remove_file(&path).unwrap();
        let gone = read_polar_text(&path).unwrap_err();
        assert_eq!(gone.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn utf8_stays_utf8_and_anything_else_is_latin1() {
        let d = decode("Aile \u{e9}".as_bytes());
        assert_eq!((d.text.as_ref(), d.latin1), ("Aile \u{e9}", false));
        assert!(matches!(d.text, Cow::Borrowed(_)));
        let d = decode(b"Aile \xe9");
        assert_eq!((d.text.as_ref(), d.latin1), ("Aile \u{e9}", true));
        assert_eq!(d.text.chars().count(), 6);
        // Every byte value maps to its own character.
        let all: Vec<u8> = (0..=255).collect();
        let d = decode(&all);
        assert!(d.latin1);
        assert_eq!(d.text.chars().count(), 256);
        assert_eq!(latin1_bytes(&d.text).unwrap(), all);
        assert_eq!(decode(b"").text, "");
        assert!(!decode(b"").latin1);
        assert_eq!(latin1_bytes("\u{221e}"), None);
    }
}
