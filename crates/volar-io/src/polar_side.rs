//! The lines of a section-polar side file (`NAME.polars`, docs/polars.md),
//! read one at a time (T3065): `surface, section, file` lines, `flap` lines
//! and the `swept` line, with the polar files they name. Not in AVL. The
//! solver's readers (`volar_aero::polar::read_side_file`) stop at the first
//! refused line; an editor goes on to the next one.

use std::path::{Path, PathBuf};

use crate::avl::{AvlFile, Surface};
use crate::polar::PolarSet;

/// The side-file line that switches on simple sweep theory
/// for a case.
pub const SWEPT_KEYWORD: &str = "swept";

/// Whether a side file's text holds the [`SWEPT_KEYWORD`] line (a line
/// that is only that word, spaces around it allowed). It reads nothing
/// else: [`SideReader`] checks the rest.
#[must_use]
pub fn side_file_swept(text: &str) -> bool {
    text.lines().any(|l| l.trim() == SWEPT_KEYWORD)
}

/// The word a flap line starts with.
pub const FLAP_KEYWORD: &str = "flap";

/// Why a section-polar side file could not be read. Line numbers count
/// from 1.
#[derive(Debug, Clone, PartialEq)]
pub enum SideFileError {
    /// A line is not `surface, section, file`.
    Syntax {
        /// The line.
        line: usize,
    },
    /// No surface of the `.avl` file has this name.
    UnknownSurface {
        /// The line.
        line: usize,
        /// The name as written.
        name: String,
        /// The end of the message: the surface meant, or empty (T2981).
        hint: String,
    },
    /// The section number is not 1 to the surface's count.
    BadSection {
        /// The line.
        line: usize,
        /// The number as written.
        text: String,
        /// The surface's section count.
        count: usize,
    },
    /// A section named twice.
    Repeated {
        /// The second line.
        line: usize,
        /// The first.
        first: usize,
    },
    /// A polar CSV that could not be read.
    Csv {
        /// The line naming it.
        line: usize,
        /// The file's path as tried.
        path: PathBuf,
        /// What went wrong (the reader's or the system's message).
        message: String,
    },
    /// A flap line ([`FLAP_KEYWORD`], T1594) that is refused.
    Flap {
        /// The line.
        line: usize,
        /// What is wrong with it.
        problem: FlapLineProblem,
    },
}

impl SideFileError {
    /// The line the reader stopped on, from 1.
    #[must_use]
    pub fn line(&self) -> usize {
        match self {
            Self::Syntax { line }
            | Self::UnknownSurface { line, .. }
            | Self::BadSection { line, .. }
            | Self::Repeated { line, .. }
            | Self::Csv { line, .. }
            | Self::Flap { line, .. } => *line,
        }
    }

    /// What is wrong, without the `line N: ` that the error's text starts
    /// with.
    #[must_use]
    pub fn message(&self) -> String {
        let text = self.to_string();
        let place = format!("line {}: ", self.line());
        text.strip_prefix(&place).unwrap_or(&text).to_string()
    }
}

impl std::fmt::Display for SideFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax { line } => {
                write!(f, "line {line}: expected `surface, section, polar file`")
            }
            Self::UnknownSurface { line, name, hint } => {
                write!(f, "line {line}: no surface is named {name}{hint}")
            }
            Self::BadSection { line, text, count } => write!(
                f,
                "line {line}: section {text} is not a number from 1 to {count}"
            ),
            Self::Repeated { line, first } => {
                write!(
                    f,
                    "line {line}: this section already has a polar (line {first})"
                )
            }
            Self::Csv {
                line,
                path,
                message,
            } => write!(f, "line {line}: {}: {message}", path.display()),
            Self::Flap { line, problem } => write!(f, "line {line}: {problem}"),
        }
    }
}

impl std::error::Error for SideFileError {}

/// What is wrong with a side file's flap line
/// ([`SideFileError::Flap`]).
#[derive(Debug, Clone, PartialEq)]
pub enum FlapLineProblem {
    /// The reader has no use for flap tables ([`FlapLines::Refused`]).
    NotUsed,
    /// The side file also has the `swept` line: simple sweep theory would
    /// turn a flap's polars too, by a hinge line's sweep nobody gave.
    Swept,
    /// Not `flap CONTROL, DEG = FILE; DEG = FILE; ...`.
    Syntax,
    /// No control of the `.avl` file has this name; and the end of the
    /// message, the one meant or nothing (T2981).
    UnknownControl(String, String),
    /// A control named on an earlier line, this one.
    Repeated(usize),
    /// A deflection that is not a finite number, as written.
    Deflection(String),
    /// A file with several polars (Reynolds and Mach numbers): which one the
    /// deflection has is open.
    Several {
        /// The file's path as tried.
        path: PathBuf,
        /// How many it holds.
        count: usize,
    },
    /// The deflections or the polars' rows don't make a table.
    Table(FlapTableProblem),
}

impl std::fmt::Display for FlapLineProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotUsed => write!(
                f,
                "flap tables are only read by `volar stall`, `volar solve --decamber` and `volar check`"
            ),
            Self::Swept => write!(f, "flap tables don't go with the `swept` line"),
            Self::Syntax => write!(
                f,
                "expected `flap control, degrees = polar file; degrees = polar file; ...`"
            ),
            Self::UnknownControl(name, hint) => {
                write!(f, "no control is named {name}{hint}")
            }
            Self::Repeated(first) => {
                write!(f, "this control already has a flap table (line {first})")
            }
            Self::Deflection(text) => write!(f, "{text:?} is not a deflection in degrees"),
            Self::Several { path, count } => write!(
                f,
                "{}: {count} polars; a flap table takes one per deflection",
                path.display()
            ),
            Self::Table(p) => p.fmt(f),
        }
    }
}

/// Why a flap table (a polar per deflection of a control) cannot be used
/// (T1040).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlapTableProblem {
    /// No deflections.
    Empty,
    /// The counts of deflections and polars differ.
    Counts {
        /// Deflections given.
        deflections: usize,
        /// Polars given.
        polars: usize,
    },
    /// A deflection is NaN or infinite.
    NotFinite,
    /// `next` follows `previous` but is not larger.
    NotIncreasing {
        /// The earlier deflection, degrees.
        previous: f64,
        /// The deflection after it, degrees.
        next: f64,
    },
    /// The polar at `deflection` has other alpha rows than the first one
    /// (at `first`).
    AlphaRows {
        /// The deflection whose polar differs, degrees.
        deflection: f64,
        /// The table's first deflection, degrees.
        first: f64,
    },
}

impl std::fmt::Display for FlapTableProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Empty => write!(f, "flap table: no deflections"),
            Self::Counts {
                deflections,
                polars,
            } => write!(
                f,
                "flap table: {deflections} deflections but {polars} polars"
            ),
            Self::NotFinite => {
                write!(f, "flap table: a deflection is not a finite number")
            }
            Self::NotIncreasing { previous, next } => write!(
                f,
                "flap table: deflections must increase: {next} after {previous}"
            ),
            Self::AlphaRows { deflection, first } => write!(
                f,
                "flap table: the polar at {deflection} deg has other alpha rows than the one at {first} deg"
            ),
        }
    }
}

impl FlapTableProblem {
    /// Whether `deflections` (degrees) and their `polars` make a flap table:
    /// as many of one as of the other, deflections that strictly increase,
    /// and polars on the same alpha rows.
    ///
    /// # Errors
    /// The first of these that fails.
    pub fn check(deflections: &[f64], polars: &[PolarSet]) -> Result<(), Self> {
        if deflections.is_empty() {
            return Err(Self::Empty);
        }
        if deflections.len() != polars.len() {
            return Err(Self::Counts {
                deflections: deflections.len(),
                polars: polars.len(),
            });
        }
        if deflections.iter().any(|d| !d.is_finite()) {
            return Err(Self::NotFinite);
        }
        if let Some(k) = (1..deflections.len()).find(|&k| deflections[k] <= deflections[k - 1]) {
            return Err(Self::NotIncreasing {
                previous: deflections[k - 1],
                next: deflections[k],
            });
        }
        if let Some(k) = (1..polars.len()).find(|&k| polars[k].alpha != polars[0].alpha) {
            return Err(Self::AlphaRows {
                deflection: deflections[k],
                first: deflections[0],
            });
        }
        Ok(())
    }
}

/// One polar table from a file's text: a polar CSV
/// ([`crate::polar::read_polar_csv`]) when its first line that is not
/// blank or a `#` comment holds a comma, otherwise an XFOIL polar file
/// ([`crate::polar::read_xfoil_polar`]) turned into one set
/// ([`crate::polar::XfoilPolar::to_set`]).
///
/// # Errors
/// The reader's message.
pub fn read_table_text(text: &str) -> Result<Vec<PolarSet>, String> {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'));
    if first.is_some_and(|l| l.contains(',')) {
        return crate::polar::read_polar_csv(text).map_err(|e| e.to_string());
    }
    let polar = crate::polar::read_xfoil_polar(text).map_err(|e| e.to_string())?;
    let set = polar.to_set().map_err(|e| e.to_string())?;
    Ok(vec![set])
}

/// The byte ranges in the side-file line `text` of the polar files it names,
/// in order: of a line `surface, section, file; file; ...`, or of a flap
/// line's `degrees = file` parts. Without the model `file` a line that starts
/// with the word `flap` is a flap line. Nothing for a line that names none.
#[must_use]
pub fn polar_file_spans(text: &str, file: Option<&AvlFile>) -> Vec<std::ops::Range<usize>> {
    let t = text.trim();
    if t.is_empty() || t.starts_with('#') || t == SWEPT_KEYWORD {
        return Vec::new();
    }
    let surfaces = file.map_or(&[][..], |f| &f.surfaces);
    let flap = flap_line(t, surfaces).is_some();
    // The files are after the comma that ends the control's name or the
    // section; another one is a refused line.
    let ends = match flap {
        true => {
            let from = text
                .find(FLAP_KEYWORD)
                .map_or(0, |k| k + FLAP_KEYWORD.len());
            control_comma(&text[from..], &controls_of(file)).map(|k| from + k)
        }
        false => name_comma(text, surfaces)
            .and_then(|k| text[k + 1..].find(',').map(|section| k + 1 + section)),
    };
    let Some(last) = ends.filter(|&k| !text[k + 1..].contains(',')) else {
        return Vec::new();
    };
    let mut at = last + 1;
    let mut out = Vec::new();
    for part in text[at..].split(';') {
        let skipped = match (flap, part.find('=')) {
            (true, Some(k)) => k + 1,
            (true, None) => part.len(),
            (false, _) => 0,
        };
        let name = &part[skipped..];
        let start = at + skipped + (name.len() - name.trim_start().len());
        if !name.trim().is_empty() {
            out.push(start..start + name.trim().len());
        }
        at += part.len() + 1;
    }
    out
}

fn controls_of(file: Option<&AvlFile>) -> Vec<&str> {
    file.map(AvlFile::control_names).unwrap_or_default()
}

/// What a side-file line names, as byte ranges in it ([`side_words`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideWords {
    /// Whether it is a flap line: `name` is a control's, else a surface's.
    pub flap: bool,
    /// The surface's or the control's name, which may be empty.
    pub name: std::ops::Range<usize>,
    /// The section's number, of a surface's line that has a second word.
    pub section: Option<std::ops::Range<usize>>,
}

/// The names in the side-file line `text`; none for a comment, an empty line
/// and the word `swept`. Without the model `file` a line that starts with the
/// word `flap` is a flap line.
#[must_use]
pub fn side_words(text: &str, file: Option<&AvlFile>) -> Option<SideWords> {
    let t = text.trim();
    if t.is_empty() || t.starts_with('#') || t == SWEPT_KEYWORD {
        return None;
    }
    let surfaces = file.map_or(&[][..], |f| &f.surfaces);
    let flap = flap_line(t, surfaces).is_some();
    // `from..to` without the blanks around it.
    let word = |from: usize, to: usize| {
        let part = &text[from..to];
        let start = from + (part.len() - part.trim_start().len());
        start..start + part.trim().len()
    };
    let from = match flap {
        true => text.find(FLAP_KEYWORD)? + FLAP_KEYWORD.len(),
        false => 0,
    };
    let comma = match flap {
        true => control_comma(&text[from..], &controls_of(file)).map(|k| from + k),
        false => name_comma(text, surfaces),
    };
    let name = word(from, comma.unwrap_or(text.len()));
    let section = comma.filter(|_| !flap).map(|k| {
        let rest = &text[k + 1..];
        word(k + 1, k + 1 + rest.find(',').unwrap_or(rest.len()))
    });
    Some(SideWords {
        flap,
        name,
        section,
    })
}

/// The comma that ends the surface's name in the side-file line `text`, which
/// is not a flap line (T3851): a surface's name may hold commas too, but its
/// section and its files can't. So the name of a whole line ends at the last
/// comma but one, where `surfaces` has that name. Otherwise it is the first
/// comma, unless a longer name of `surfaces` starts the line (and what is
/// after the first comma is no section's number), or (for a line with commas
/// enough) one that is nearly right does.
#[must_use]
pub fn name_comma(text: &str, surfaces: &[Surface]) -> Option<usize> {
    let commas: Vec<usize> = text.match_indices(',').map(|(k, _)| k).collect();
    let first = *commas.first()?;
    let known = |k: &usize| surfaces.iter().any(|s| s.name == text[..*k].trim());
    let whole = (commas.len() > 2).then(|| commas[commas.len() - 2]);
    let near = |k: &usize| {
        let names: Vec<&str> = surfaces.iter().map(|s| s.name.as_str()).collect();
        !crate::sweep::name_hint(text[..*k].trim(), &names).is_empty()
    };
    let number = |k: &usize| {
        let word = text[k + 1..].split(',').next().unwrap_or_default();
        word.trim().parse::<usize>().is_ok()
    };
    whole
        .filter(known)
        .or_else(|| Some(first).filter(known).filter(number))
        .or_else(|| commas.iter().copied().rfind(|k| known(k)))
        .or_else(|| whole.filter(near))
        .or(Some(first))
}

/// The comma that ends the control's name in `rest`, what follows the first
/// word of a flap line (T3852): the last one that a name of `controls` ends
/// at, a deflection after it; else the line's last, which its deflections and
/// files don't hold, where a control with a comma has nearly that name; else
/// the last one after a name, or the first.
#[must_use]
pub fn control_comma(rest: &str, controls: &[&str]) -> Option<usize> {
    let first = rest.find(',')?;
    let name = |k: usize| rest[..k].trim();
    let commas: Vec<&str> = (controls.iter().copied())
        .filter(|c| c.contains(','))
        .collect();
    let near = |k: &usize| !crate::sweep::name_hint(name(*k), &commas).is_empty();
    let known = (rest.match_indices(',').map(|(k, _)| k)).rfind(|&k| controls.contains(&name(k)));
    // T3853: `flap,r` is no `flap`: a deflection would follow that with a `=`.
    let ended = |&k: &usize| {
        rest[k + 1..]
            .split(',')
            .next()
            .is_some_and(|t| t.contains('='))
    };
    known
        .filter(ended)
        .or_else(|| rest.rfind(',').filter(near))
        .or(known)
        .or(Some(first))
}

/// The part after `flap` when the side-file line `text` is a flap line: it
/// starts with that word, and no surface has the name that a surface's line
/// would name.
fn flap_line<'a>(text: &'a str, surfaces: &[Surface]) -> Option<&'a str> {
    let text = text.trim();
    let name = text[..name_comma(text, surfaces).unwrap_or(text.len())].trim();
    let rest = text.strip_prefix(FLAP_KEYWORD)?;
    let word = rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == ',');
    (word && surfaces.iter().all(|s| s.name != name)).then_some(rest)
}

/// What a [`SideReader`] does with flap lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlapLines {
    /// Refuses them: the caller has no use for flap tables.
    Refused,
    /// Reads them, unless the file also has the `swept` line.
    Read,
}

/// What a side file's line gives.
#[derive(Debug, Clone, PartialEq)]
pub enum SideLine {
    /// The polar of a section.
    Section {
        /// The surface, from 0.
        surface: usize,
        /// Its section, from 0.
        section: usize,
        /// The polar table, an index into [`SideReader::tables`].
        table: usize,
    },
    /// A control's flap table, which [`FlapTableProblem::check`] passed.
    Flap {
        /// The control, from 0 in [`AvlFile::control_names`]' order.
        control: usize,
        /// Its deflections, degrees.
        deflections: Vec<f64>,
        /// The polar at each.
        polars: Vec<PolarSet>,
    },
}

/// Reads a side file's lines one by one for a model.
#[derive(Debug)]
pub struct SideReader<'a> {
    file: &'a AvlFile,
    controls: Vec<&'a str>,
    dir: &'a Path,
    flaps: FlapLines,
    swept: bool,
    /// The line of each section's polar and of each control's flap table; 0
    /// for none yet.
    section_lines: Vec<Vec<usize>>,
    flap_lines: Vec<usize>,
    /// The files of each table: a list named again is read once.
    files: Vec<Vec<PathBuf>>,
    tables: Vec<Vec<PolarSet>>,
}

impl<'a> SideReader<'a> {
    /// A reader for the side file `text` of the model `file`, whose polar
    /// files' paths are relative to `dir`.
    #[must_use]
    pub fn new(text: &str, file: &'a AvlFile, dir: &'a Path, flaps: FlapLines) -> Self {
        let controls = file.control_names();
        let sections = file.surfaces.iter().map(|s| vec![0; s.sections.len()]);
        Self {
            file,
            dir,
            flaps,
            swept: side_file_swept(text),
            section_lines: sections.collect(),
            flap_lines: vec![0; controls.len()],
            controls,
            files: Vec::new(),
            tables: Vec::new(),
        }
    }

    /// The polar tables read so far, a table shared by the sections that
    /// name the same files.
    #[must_use]
    pub fn tables(&self) -> &[Vec<PolarSet>] {
        &self.tables
    }

    /// [`SideReader::tables`], when every line is read.
    #[must_use]
    pub fn into_tables(self) -> Vec<Vec<PolarSet>> {
        self.tables
    }

    /// The next line `text`, number `line` (from 1); `None` for a blank
    /// line, a `#` comment and the `swept` line. The lines are given in
    /// order, for a section or a control may have one only.
    ///
    /// # Errors
    /// Why the line is refused. The reader can go on to the next one.
    pub fn read(&mut self, line: usize, text: &str) -> Result<Option<SideLine>, SideFileError> {
        let t = text.trim();
        if t.is_empty() || t.starts_with('#') || t == SWEPT_KEYWORD {
            return Ok(None);
        }
        if let Some(rest) = flap_line(t, &self.file.surfaces) {
            let problem = match self.flaps {
                FlapLines::Refused => FlapLineProblem::NotUsed,
                FlapLines::Read if self.swept => FlapLineProblem::Swept,
                FlapLines::Read => return self.flap(line, rest).map(Some),
            };
            return Err(SideFileError::Flap { line, problem });
        }
        self.section(line, t).map(Some)
    }

    /// A `surface, section, file` line.
    fn section(&mut self, line: usize, t: &str) -> Result<SideLine, SideFileError> {
        let syntax = SideFileError::Syntax { line };
        let Some(comma) = name_comma(t, &self.file.surfaces) else {
            return Err(syntax);
        };
        let name = t[..comma].trim();
        let parts: Vec<&str> = t[comma + 1..].split(',').map(str::trim).collect();
        let [section, csv] = parts[..] else {
            return Err(syntax);
        };
        if name.is_empty() || csv.is_empty() {
            return Err(SideFileError::Syntax { line });
        }
        let s = self
            .file
            .surfaces
            .iter()
            .position(|s| s.name == name)
            .ok_or_else(|| SideFileError::UnknownSurface {
                line,
                name: name.to_string(),
                hint: {
                    let names: Vec<&str> =
                        self.file.surfaces.iter().map(|s| s.name.as_str()).collect();
                    crate::sweep::name_hint(name, &names)
                },
            })?;
        let count = self.file.surfaces[s].sections.len();
        let k = section
            .parse::<usize>()
            .ok()
            .filter(|k| (1..=count).contains(k))
            .ok_or_else(|| SideFileError::BadSection {
                line,
                text: section.to_string(),
                count,
            })?
            - 1;
        if self.section_lines[s][k] != 0 {
            return Err(SideFileError::Repeated {
                line,
                first: self.section_lines[s][k],
            });
        }
        let files: Vec<PathBuf> = csv
            .split(';')
            .map(str::trim)
            .map(|f| self.dir.join(f))
            .collect();
        if csv.split(';').any(|f| f.trim().is_empty()) {
            return Err(SideFileError::Syntax { line });
        }
        let table = match self.files.iter().position(|p| *p == files) {
            Some(t) => t,
            None => {
                let mut sets: Vec<PolarSet> = Vec::new();
                for path in &files {
                    let err = |message: String| SideFileError::Csv {
                        line,
                        path: path.clone(),
                        message,
                    };
                    let text = crate::text::read_polar_text(path)
                        .map_err(|e| err(crate::text::missing(self.dir, path, &e)))?;
                    for set in read_table_text(&text).map_err(err)? {
                        if sets
                            .iter()
                            .any(|o| o.reynolds == set.reynolds && o.mach == set.mach)
                        {
                            return Err(err(format!(
                                "a second polar at Re {} and Mach {} for this section",
                                set.reynolds, set.mach
                            )));
                        }
                        sets.push(set);
                    }
                }
                self.tables.push(sets);
                self.files.push(files);
                self.tables.len() - 1
            }
        };
        // T3069: only a line that is read claims its section.
        self.section_lines[s][k] = line;
        Ok(SideLine::Section {
            surface: s,
            section: k,
            table,
        })
    }

    /// A flap line, `rest` what follows its first word.
    fn flap(&mut self, line: usize, rest: &str) -> Result<SideLine, SideFileError> {
        let refuse = |problem| SideFileError::Flap { line, problem };
        let syntax = || refuse(FlapLineProblem::Syntax);
        let comma = control_comma(rest, &self.controls).ok_or_else(syntax)?;
        let (name, entries) = (rest[..comma].trim(), &rest[comma + 1..]);
        if name.is_empty() || entries.contains(',') {
            return Err(syntax());
        }
        let control = self
            .controls
            .iter()
            .position(|n| *n == name)
            .ok_or_else(|| {
                let hint = crate::sweep::name_hint(name, &self.controls);
                refuse(FlapLineProblem::UnknownControl(name.to_string(), hint))
            })?;
        if self.flap_lines[control] != 0 {
            return Err(refuse(FlapLineProblem::Repeated(self.flap_lines[control])));
        }
        let (mut deflections, mut polars) = (Vec::new(), Vec::new());
        for entry in entries.split(';') {
            let (degrees, polar) = entry.split_once('=').ok_or_else(syntax)?;
            let (degrees, polar) = (degrees.trim(), polar.trim());
            if degrees.is_empty() || polar.is_empty() {
                return Err(syntax());
            }
            let value = degrees.parse::<f64>().ok().filter(|d| d.is_finite());
            deflections.push(
                value.ok_or_else(|| refuse(FlapLineProblem::Deflection(degrees.to_string())))?,
            );
            let path = self.dir.join(polar);
            let unread = |message: String| SideFileError::Csv {
                line,
                path: path.clone(),
                message,
            };
            let text = crate::text::read_polar_text(&path)
                .map_err(|e| unread(crate::text::missing(self.dir, &path, &e)))?;
            let mut sets = read_table_text(&text).map_err(unread)?;
            if sets.len() != 1 {
                let count = sets.len();
                return Err(refuse(FlapLineProblem::Several { path, count }));
            }
            polars.append(&mut sets);
        }
        FlapTableProblem::check(&deflections, &polars)
            .map_err(|p| refuse(FlapLineProblem::Table(p)))?;
        self.flap_lines[control] = line;
        Ok(SideLine::Flap {
            control,
            deflections,
            polars,
        })
    }
}

/// Every line of the side file `text` for the model `file` that is refused,
/// in the file's order; none when [`SideReader`] reads them all. A refused
/// line does not claim its section or control, so a good one after it is read
/// (T3069).
#[must_use]
pub fn refused_lines(
    text: &str,
    file: &AvlFile,
    dir: &Path,
    flaps: FlapLines,
) -> Vec<SideFileError> {
    let mut reader = SideReader::new(text, file, dir, flaps);
    let lines = text.lines().enumerate();
    lines
        .filter_map(|(k, line)| reader.read(k + 1, line).err())
        .collect()
}
