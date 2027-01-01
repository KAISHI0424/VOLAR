//! Reading a whole `.run` file as AVL's `RUNGET` (`avl.f`) does (task T182):
//! the values on constraint and parameter lines, the run-case count `NRUN`
//! and the read errors.
//!
//! `RUNGET` writes into AVL's run-case arrays as it goes and keeps whatever
//! the file does not set. [`RunTables::zeroed`] is AVL's state at start-up
//! (fresh, zero arrays); a value line sets the variable's constraint and the
//! constraint's value (`ICON`, `CONVAL`) or one parameter (`PARVAL`).
//!
//! `RUNGET` reads each value into a local variable (`CONV` for constraint
//! lines, `PARV` for parameter lines) and then stores that variable. A null
//! value (`,`, `/`, `3*`) leaves the local variable as the previous line of
//! the same kind set it, so it stores *that* value again, not the old table
//! entry. Before the first value of its kind the local variable is
//! undefined in AVL (an uninitialised Fortran local); VOLAR uses 0.
//!
//! A value that is not a number ends the file: AVL prints
//! [`read_error_message`], sets `NRUN = 0` and reports an error, and its
//! caller then sets up default run cases. A blank value field, or a blank
//! run-case index, makes AVL stop with a Fortran runtime error ("End of
//! file"); VOLAR reports [`RunGetError::AvlCrash`] instead.

use super::lines::{LINE_LEN, NRMAX, RunLine, RunLines, out_of_range_message};
use super::names::RunNames;
use super::tables::{ICTOT, IPTOT, IVTOT, Parameter, Slot, Variable};
use crate::userio::{ReadError, read_reals};

/// AVL's run-case arrays as `RUNGET` leaves them. Case `ir` (1-based) is
/// at index `ir - 1`.
#[derive(Debug, Clone, PartialEq)]
pub struct RunTables {
    /// `NRUN`: the largest run-case index read.
    pub nrun: usize,
    /// `RTITLE`: each case's title, `None` while no header has set it.
    pub titles: Vec<Option<String>>,
    /// `ICON(IV, IR)`: the 1-based constraint index of each variable (0 =
    /// never set), fixed variables first, then one per control.
    pub icon: Vec<Vec<usize>>,
    /// `CONVAL(IC, IR)`, fixed constraints first, then one per control.
    pub conval: Vec<Vec<f64>>,
    /// `PARVAL(IP, IR)`, in `Parameter::ALL` order.
    pub parval: Vec<[f64; IPTOT]>,
}

/// A run case's title as AVL prints it: 40 NUL bytes for one that nothing has
/// set (T3220), as its table starts with zeros.
#[must_use]
pub fn title_or_nul(title: Option<&str>) -> &str {
    const NUL: &str = match std::str::from_utf8(&[0; 40]) {
        Ok(text) => text,
        Err(_) => "",
    };
    title.unwrap_or(NUL)
}

impl RunTables {
    /// Copies run case `from` into run case `to` (both from 1), as `RCOPY`
    /// does for the tables VOLAR keeps (constraints, their values, the
    /// parameters and the title; `ITRIM` and the eigenmodes live
    /// elsewhere).
    ///
    /// # Panics
    /// When either index is 0 or past the tables.
    // Ported from AVL 3.52 aoper.f: RCOPY
    pub fn copy_case(&mut self, to: usize, from: usize) {
        self.icon[to - 1] = self.icon[from - 1].clone();
        self.conval[to - 1] = self.conval[from - 1].clone();
        self.parval[to - 1] = self.parval[from - 1];
        self.titles[to - 1] = self.titles[from - 1].clone();
    }

    /// The variables (from 0: alpha, beta, pb/2V, qc/2V, rb/2V, then each
    /// control) of run case `ir` (from 0) that a constraint other than
    /// their own value drives, so that the case needs trim (task T909; as
    /// volar-aero's `operating_point` refuses a direct solve). Unset
    /// constraints are not listed.
    ///
    /// # Panics
    /// When `ir` is past the tables.
    pub fn trimmed_variables(&self, ir: usize) -> Vec<usize> {
        self.icon[ir]
            .iter()
            .enumerate()
            .filter(|&(k, &ic)| {
                let own = if k < IVTOT {
                    Variable::ALL[k].default_constraint().index()
                } else {
                    ICTOT + (k - IVTOT + 1)
                };
                ic != 0 && ic != own
            })
            .map(|(k, _)| k)
            .collect()
    }

    /// AVL's arrays at start-up: all zero, `NRUN = 0`, for a model with
    /// `n_controls` controls.
    pub fn zeroed(n_controls: usize) -> Self {
        let n = NRMAX as usize;
        Self {
            nrun: 0,
            titles: vec![None; n],
            icon: vec![vec![0; IVTOT + n_controls]; n],
            conval: vec![vec![0.0; ICTOT + n_controls]; n],
            parval: vec![[0.0; IPTOT]; n],
        }
    }
}

/// Why `RUNGET` stopped early.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunGetError {
    /// A value or run-case index that is not a number (`ERR=80`): AVL
    /// prints [`read_error_message`] and sets `NRUN = 0`. `line` is
    /// 1-based; `text` is the line as AVL prints it (80 columns, stripped).
    ReadError { line: usize, text: String },
    /// A blank value or run-case index: AVL stops with "Fortran runtime
    /// error: End of file". `line` is 1-based.
    AvlCrash { line: usize },
}

/// A run case whose Mach number the solver can't use (task T147).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachProblem {
    /// The run case, from 1.
    pub case: usize,
    /// The check's error text (`volar_aero::mach::prandtl_glauert`'s).
    pub message: String,
}

impl std::fmt::Display for MachProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "run case {}: {}", self.case, self.message)
    }
}

impl std::error::Error for MachProblem {}

impl RunTables {
    /// Each of run cases 1 to `NRUN` whose Mach parameter `check` refuses,
    /// with `check`'s error text, in case order. AVL would run such a case
    /// with a NaN Prandtl-Glauert factor (Mach >= 1) or a factor above 1
    /// (negative Mach); VOLAR reports it instead. Pass
    /// `volar_aero::mach::prandtl_glauert` (this crate can't name it).
    pub fn mach_problems<T, E: std::fmt::Display>(
        &self,
        check: impl Fn(f64) -> Result<T, E>,
    ) -> Vec<MachProblem> {
        let k = super::tables::Parameter::Mach.index() - 1;
        self.parval[..self.nrun]
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                check(p[k]).err().map(|e| MachProblem {
                    case: i + 1,
                    message: e.to_string(),
                })
            })
            .collect()
    }
}

/// AVL's message for a read error (`FORMAT(/' Run case file  ',A,'  read
/// error on line', I4,':',A)`): a blank line, then the message.
pub fn read_error_message(file_name: &str, line: usize, text: &str) -> String {
    format!("\n Run case file  {file_name}  read error on line{line:>4}:{text}")
}

/// A line that `RUNGET` skips, or reads only in part, with its line number
/// (task T621). AVL prints some of these without a line number
/// ([`RunGetReport::messages`]) and skips the others silently; the values
/// read are AVL's either way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunWarning {
    /// The line, from 1.
    pub line: usize,
    /// What happened to it ([`RunWarning::text`] gives the full message).
    pub kind: RunWarningKind,
}

/// Why a line gets a [`RunWarning`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunWarningKind {
    /// An unknown variable, constraint or parameter name: AVL's own message
    /// (`Ignoring unrecognized ...`), without its leading blank.
    Unrecognized(String),
    /// A run-case index outside `1..=NRMAX`: AVL prints its NRMAX message
    /// and ignores the lines up to the next header.
    OutOfRange(i64),
    /// A value line (one with `=`) before the first valid run-case header:
    /// AVL ignores it without a message.
    BeforeFirstCase,
    /// A value line after a header whose index is outside `1..=NRMAX`
    /// (the index): AVL ignores it without a message.
    AfterOutOfRange(i64),
    /// The file starts with a byte order mark (T3213). In UTF-16 text this is
    /// the only warning.
    Mark(crate::text::Mark),
    /// A constraint line whose names AVL finds inside others' (T3573): the
    /// message of [`RunNames::read_as`]. AVL sets those without a message.
    ReadAs(String),
    /// A control's name (the first field) that the `.avl` file has in the
    /// other encoding, on the first line AVL ignores for it (T3846): this
    /// file is Latin-1 text and the `.avl` file UTF-8 (`latin1`), or the
    /// other way round. AVL says no more than [`Self::Unrecognized`].
    OtherEncoding {
        /// The control's name.
        name: String,
        /// Whether this file, not the `.avl` file, is the Latin-1 one.
        latin1: bool,
    },
    /// Text past column 80: AVL reads only `LINE`'s 80 columns and drops
    /// the rest without a message.
    PastColumn80,
    /// A run-case title cut inside a UTF-8 character by AVL's limit (40
    /// bytes of title, or 80 columns of line): VOLAR drops the character's
    /// leftover bytes (the first field), which are not text (task T654).
    TitleCut {
        /// Leftover bytes dropped.
        dropped: usize,
        /// The limit that cut the title: 40 or 80.
        limit: usize,
    },
}

impl RunWarning {
    /// The message VOLAR prints: `line N: ...`.
    pub fn text(&self) -> String {
        format!("line {}: {}", self.line, self.message())
    }

    /// The message without its line number (T649).
    pub fn message(&self) -> String {
        match &self.kind {
            RunWarningKind::Unrecognized(m) | RunWarningKind::ReadAs(m) => m.clone(),
            RunWarningKind::OutOfRange(i) => format!(
                "run case index {i} is outside 1..{NRMAX}; the lines up to the next run case are ignored"
            ),
            RunWarningKind::BeforeFirstCase => {
                "value line before the first run case header is ignored".to_string()
            }
            RunWarningKind::AfterOutOfRange(i) => {
                format!("value line in run case {i} (outside 1..{NRMAX}) is ignored")
            }
            RunWarningKind::Mark(mark) => mark.message(),
            RunWarningKind::OtherEncoding { name, latin1 } => {
                let (this, other) = if *latin1 {
                    ("Latin-1", "UTF-8")
                } else {
                    ("UTF-8", "Latin-1")
                };
                format!(
                    "this file is saved as {this} text and the .avl file as {other}, so '{name}' \
                     has other bytes in the two and AVL ignores its lines: save both as UTF-8"
                )
            }
            RunWarningKind::PastColumn80 => {
                "text past column 80 is ignored (AVL reads 80 columns)".to_string()
            }
            RunWarningKind::TitleCut { dropped, limit } => {
                let what = if *limit == super::lines::TITLE_LEN {
                    "title's 40 bytes"
                } else {
                    "line's 80 columns"
                };
                let bytes = if *dropped == 1 { "byte" } else { "bytes" };
                format!(
                    "the run case title is cut inside a character at the end of AVL's {what}; \
                     VOLAR drops the character's {dropped} leftover {bytes}"
                )
            }
        }
    }
}

impl std::fmt::Display for RunWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

/// What `RUNGET` printed and how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunGetReport {
    /// The messages, in order: unknown names and run cases out of range.
    pub messages: Vec<String>,
    /// VOLAR's warnings with line numbers, in line order (T621): one for
    /// each of [`RunGetReport::messages`], plus the lines AVL skips or cuts
    /// silently. Lines after an error are not read and get none.
    pub warnings: Vec<RunWarning>,
    /// `Some` when the file ended early.
    pub error: Option<RunGetError>,
    /// Whether the file's text was read as Latin-1 ([`crate::text::decode`]):
    /// its titles and messages then stand for the file's own bytes
    /// ([`crate::text::latin1_bytes`] gives them back).
    pub latin1: bool,
}

/// `LINE(1:NLI)` after `STRIP`: the first 80 bytes, blanks removed at both
/// ends.
fn stripped_line(line: &[u8], latin1: bool) -> String {
    let b = &line[..line.len().min(80)];
    let start = b.iter().position(|&c| c != b' ').unwrap_or(b.len());
    let end = b.iter().rposition(|&c| c != b' ').map_or(start, |e| e + 1);
    super::lines::text_of(&b[start..end], latin1)
}

/// The lines of a file's bytes, as [`str::lines`] splits text: at `\n`,
/// with a `\r` before it dropped, and no empty line after a final `\n`.
fn byte_lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let body = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let empty = bytes.is_empty();
    body.split(|&b| b == b'\n')
        .filter(move |_| !empty)
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
}

/// Read the lines of a `.run` file into `tables` as `RUNGET` does, with
/// the name tables of the model.
// Ported from AVL 3.52 avl.f: RUNGET (values, NRUN, read errors)
pub fn read_run(text: &str, names: &RunNames, tables: &mut RunTables) -> RunGetReport {
    read_lines(text.as_bytes(), false, names, tables)
}

/// [`read_run`] on a `.run` file's bytes, as AVL reads them (T233): text
/// that is not UTF-8 is read as Latin-1 ([`crate::text::decode`]), and every
/// cut and match is on the file's own bytes.
pub fn read_run_bytes(bytes: &[u8], names: &RunNames, tables: &mut RunTables) -> RunGetReport {
    read_run_in(bytes, false, names, tables)
}

/// [`read_run_bytes`] with every byte a character of its own when
/// `bytewise`, in UTF-8 text too, and [`RunGetReport::latin1`] set (T3209):
/// for a session that holds its texts so. A title then holds exactly the
/// bytes AVL's does, also the first ones of a character that its 40 bytes
/// cut.
pub fn read_run_in(
    bytes: &[u8],
    bytewise: bool,
    names: &RunNames,
    tables: &mut RunTables,
) -> RunGetReport {
    let decoded = crate::text::decode(bytes);
    let latin1 = decoded.latin1 || bytewise;
    let mut report = read_lines(bytes, latin1, &names.clone().with_latin1(latin1), tables);
    if let Some(mark) = crate::text::mark(&decoded.text) {
        if mark == crate::text::Mark::Utf16 {
            report.warnings.clear();
        }
        let kind = RunWarningKind::Mark(mark);
        report.warnings.insert(0, RunWarning { line: 1, kind });
    }
    report
}

/// T3319: a run case without a line for a parameter that the `.avl` file
/// gives a value other than 0. `RUNGET` starts from zeros, not from that
/// value (`RUNINI` copies it only into a case made without a `.run` file),
/// so the case flies about x = 0 or at Mach 0 without a word from AVL.
#[derive(Debug, Clone, PartialEq)]
pub struct LeftOut {
    /// The line of the run case's (first) header, from 1.
    pub line: usize,
    /// The run case, from 1.
    pub case: usize,
    /// The parameters without a line, in [`Parameter::ALL`] order, with the
    /// `.avl` file's values: of `CDo`, `Mach`, `X_cg`, `Y_cg` and `Z_cg`.
    pub parameters: Vec<(Parameter, f64)>,
}

/// `words` as a sentence lists them: `a`, `a and b`, `a, b and c`.
pub fn listed(words: impl Iterator<Item = String>) -> String {
    let words: Vec<String> = words.collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

impl LeftOut {
    /// The note, without its line number: `run case 1 has no X_cg line; AVL
    /// 3.52 takes 0 there, not the .avl file's 0.05`.
    pub fn message(&self) -> String {
        let names = listed(
            self.parameters
                .iter()
                .map(|(p, _)| String::from_utf8_lossy(&p.name()).trim_end().to_string()),
        );
        let values = listed(self.parameters.iter().map(|(_, x)| x.to_string()));
        format!(
            "run case {} has no {names} line{}; AVL 3.52 takes 0 there, not the .avl file's {values}",
            self.case,
            if self.parameters.len() == 1 { "" } else { "s" },
        )
    }
}

/// The run cases of a `.run` file that leave out what the `.avl` file's
/// `header` gives ([`LeftOut`]), in the order of their headers; `report` is
/// [`read_run_bytes`]'s for the same bytes and names. None when AVL stops on
/// the file or takes its default case instead.
pub fn left_out(
    bytes: &[u8],
    names: &RunNames,
    report: &RunGetReport,
    header: &crate::avl::Header,
) -> Vec<LeftOut> {
    if report.error.is_some() {
        return Vec::new();
    }
    let given = [
        (Parameter::Cd0, header.cdp_used()),
        (Parameter::Mach, header.mach),
        (Parameter::XCg, header.xyz_ref[0]),
        (Parameter::YCg, header.xyz_ref[1]),
        (Parameter::ZCg, header.xyz_ref[2]),
    ];
    let names = names.clone().with_latin1(report.latin1);
    let mut out: Vec<LeftOut> = Vec::new();
    let mut state = RunLines::new();
    for (k, line) in byte_lines(bytes).enumerate() {
        match state.next_line_bytes(line, report.latin1) {
            RunLine::Case { index, .. } if out.iter().all(|c| c.case != index) => {
                out.push(LeftOut {
                    line: k + 1,
                    case: index,
                    parameters: given.into_iter().filter(|(_, x)| *x != 0.0).collect(),
                });
            }
            RunLine::Parameter { name, .. } => {
                let case = state.current() as usize;
                if let Ok(p) = names.parameter(&name)
                    && let Some(c) = out.iter_mut().find(|c| c.case == case)
                {
                    c.parameters.retain(|(q, _)| *q != p);
                }
            }
            _ => {}
        }
    }
    out.retain(|c| !c.parameters.is_empty());
    out
}

/// T3842: a run case with a mass or an inertia, so one meant for `volar
/// modes`, that has no line for something else the modes need; (T3949) or one
/// with none beside a `.mass` file with masses. `RUNGET`
/// leaves 0 there, and AVL's MODE stops at some of these and goes on without
/// air or weight at the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotForModes {
    /// The line of the run case's (first) header, from 1.
    pub line: usize,
    /// The run case, from 1.
    pub case: usize,
    /// The parameters without a line, in [`Parameter::ALL`] order: of the
    /// velocity, the density, the gravity, the mass and `Ixx`, `Iyy`, `Izz`.
    pub parameters: Vec<Parameter>,
    /// T3949: whether the case gives no mass and no inertia at all.
    pub bare: bool,
}

impl NotForModes {
    /// The note, without its line number: `run case 1 has a mass or
    /// an inertia, but no density line, which `volar modes` needs too; ...`.
    /// With the `.mass` file beside it and its name also which of them that
    /// file gives (T3854): `...; plane.mass gives density, which AVL's
    /// `MSET 0` writes into the run cases`. Of a [`Self::bare`] case: `run case 1
    /// has no mass, Ixx, Iyy and Izz lines, which `volar modes` needs; ...`.
    pub fn message(&self, mass: Option<(&str, &crate::mass::MassFile)>) -> String {
        let names = self.parameters.iter().map(|p| p.name());
        let several = self.parameters.len() > 1;
        let there = mass.and_then(|(name, mass)| {
            let given = super::mass::given_by(mass, &self.parameters);
            let names = given.iter().map(|(p, _)| p.name());
            let names = names.map(|n| String::from_utf8_lossy(&n).trim_end().to_string());
            (!given.is_empty()).then(|| {
                format!(
                    "; {name} gives {}, which AVL's `MSET 0` writes into the run cases",
                    listed(names)
                )
            })
        });
        let (own, too) = if self.bare {
            ("", "")
        } else {
            (" a mass or an inertia, but", " too")
        };
        format!(
            "run case {} has{own} no {} line{}, which `volar modes` needs{too}; AVL 3.52 takes 0 \
             there{}",
            self.case,
            listed(names.map(|n| String::from_utf8_lossy(&n).trim_end().to_string())),
            if several { "s" } else { "" },
            there.unwrap_or_default(),
        )
    }
}

/// The run cases of a `.run` file that give a mass or an inertia and leave out
/// another value `volar modes` needs ([`NotForModes`]), in the order of their
/// headers; `report` is [`read_run_bytes`]'s for the same bytes and names.
/// With a `mass` file beside it that has masses also those that give neither
/// (T3949): who writes one wants the modes, and AVL takes it in only at `MSET`.
/// None when AVL stops on the file or takes its default case instead.
pub fn not_for_modes(
    bytes: &[u8],
    names: &RunNames,
    report: &RunGetReport,
    mass: Option<&crate::mass::MassFile>,
) -> Vec<NotForModes> {
    use Parameter::{Density, Gravity, Ixx, Iyy, Izz, Mass, Velocity};
    if report.error.is_some() {
        return Vec::new();
    }
    let headers = case_headers(bytes, report.latin1);
    let nrun = headers.iter().map(|(case, _)| *case).max().unwrap_or(0);
    let given = parameters_given(bytes, names, report, nrun);
    let masses = mass.is_some_and(|m| m.properties().is_some());
    let mut out: Vec<NotForModes> = Vec::new();
    for (case, line) in headers {
        let has = |p: &Parameter| given[case - 1][p.index() - 1];
        let bare = ![Mass, Ixx, Iyy, Izz].iter().any(has);
        if out.iter().any(|c| c.case == case) || (bare && !masses) {
            continue;
        }
        let needed = [Velocity, Density, Gravity, Mass, Ixx, Iyy, Izz];
        let parameters: Vec<Parameter> = needed.into_iter().filter(|p| !has(p)).collect();
        if !parameters.is_empty() {
            out.push(NotForModes {
                line,
                case,
                parameters,
                bare,
            });
        }
    }
    out
}

/// T3839: for each run case (from 1, the first one's at 0) which of AVL's
/// parameters a line of the `.run` file gives, by [`Parameter::index`] minus 1;
/// `RUNGET` leaves 0 in the others. `report` is [`read_run_bytes`]'s for the
/// same bytes and `names`, one without an error, and `nrun` the number of its
/// cases.
pub fn parameters_given(
    bytes: &[u8],
    names: &RunNames,
    report: &RunGetReport,
    nrun: usize,
) -> Vec<[bool; IPTOT]> {
    let names = names.clone().with_latin1(report.latin1);
    let mut out = vec![[false; IPTOT]; nrun];
    let mut state = RunLines::new();
    for line in byte_lines(bytes) {
        if let RunLine::Parameter { name, .. } = state.next_line_bytes(line, report.latin1)
            && let Ok(p) = names.parameter(&name)
            && let Some(case) = (state.current() as usize).checked_sub(1)
            && let Some(given) = out.get_mut(case)
        {
            given[p.index() - 1] = true;
        }
    }
    out
}

/// The run cases that the headers of a `.run` file start (from 1), each with
/// its header's line (T3566): a case with two headers is there twice;
/// `latin1` is [`read_run_bytes`]'s.
pub fn case_headers(bytes: &[u8], latin1: bool) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut state = RunLines::new();
    for (k, line) in byte_lines(bytes).enumerate() {
        if let RunLine::Case { index, .. } = state.next_line_bytes(line, latin1) {
            out.push((index, k + 1));
        }
    }
    out
}

fn read_lines(
    bytes: &[u8],
    latin1: bool,
    names: &RunNames,
    tables: &mut RunTables,
) -> RunGetReport {
    let mut messages = Vec::new();
    let mut warnings = Vec::new();
    let mut state = RunLines::new();
    // The last out-of-range index while no valid case is open.
    let mut out_of_range: Option<i64> = None;
    let mut other_encoding = false;
    // RUNGET's locals CONV and PARV (undefined in AVL before the first read).
    let (mut conv, mut parv) = (0.0, 0.0);
    for (k, line) in byte_lines(bytes).enumerate() {
        let number = k + 1;
        let ir = state.current() as usize;
        let fail = |e: ReadError| match e {
            ReadError::EndOfLine { .. } => RunGetError::AvlCrash { line: number },
            _ => RunGetError::ReadError {
                line: number,
                text: stripped_line(line, latin1),
            },
        };
        let mut warn = |kind| {
            warnings.push(RunWarning { line: number, kind });
        };
        if line.len() > LINE_LEN && line[LINE_LEN..].iter().any(|&b| b != b' ' && b != b'\t') {
            warn(RunWarningKind::PastColumn80);
        }
        let has_equals = line[..line.len().min(LINE_LEN)].contains(&b'=');
        let mut unrecognized = |m: String, messages: &mut Vec<String>| {
            warnings.push(RunWarning {
                line: number,
                kind: RunWarningKind::Unrecognized(m.trim_start_matches(' ').to_string()),
            });
            messages.push(m);
        };
        let error = match state.next_line_bytes(line, latin1) {
            RunLine::Case { index, title } => {
                if !latin1 && let Some((dropped, limit)) = super::lines::title_cut(line) {
                    warnings.push(RunWarning {
                        line: number,
                        kind: RunWarningKind::TitleCut { dropped, limit },
                    });
                }
                out_of_range = None;
                tables.nrun = tables.nrun.max(index);
                tables.titles[index - 1] = Some(title);
                None
            }
            RunLine::OutOfRange { index } => {
                out_of_range = Some(index);
                warnings.push(RunWarning {
                    line: number,
                    kind: RunWarningKind::OutOfRange(index),
                });
                messages.push(out_of_range_message(index));
                None
            }
            RunLine::Ignored if has_equals => {
                warnings.push(RunWarning {
                    line: number,
                    kind: match out_of_range {
                        Some(i) => RunWarningKind::AfterOutOfRange(i),
                        None => RunWarningKind::BeforeFirstCase,
                    },
                });
                None
            }
            RunLine::ReadError => Some(RunGetError::ReadError {
                line: number,
                text: stripped_line(line, latin1),
            }),
            RunLine::IndexMissing => Some(RunGetError::AvlCrash { line: number }),
            RunLine::Ignored | RunLine::Other => None,
            RunLine::Constraint {
                variable,
                constraint,
                value,
            } => match names.constraint_line(&variable, &constraint) {
                Err(w) => {
                    unrecognized(w, &mut messages);
                    if !other_encoding
                        && let Some(name) = names.in_other_encoding(&variable, &constraint)
                    {
                        other_encoding = true;
                        warnings.push(RunWarning {
                            line: number,
                            kind: RunWarningKind::OtherEncoding { name, latin1 },
                        });
                    }
                    None
                }
                Ok((var, con)) => match read_reals(&value, 1) {
                    Err(e) => Some(fail(e)),
                    Ok(f) => {
                        let iv = match var {
                            Slot::Fixed(v) => v.index(),
                            Slot::Control(n) => IVTOT + n,
                        };
                        let ic = match con {
                            Slot::Fixed(c) => c.index(),
                            Slot::Control(n) => ICTOT + n,
                        };
                        if let Some(x) = f[0].value {
                            conv = x;
                        }
                        if let Some(m) = names.read_as(&variable, &constraint) {
                            warnings.push(RunWarning {
                                line: number,
                                kind: RunWarningKind::ReadAs(m),
                            });
                        }
                        tables.icon[ir - 1][iv - 1] = ic;
                        tables.conval[ir - 1][ic - 1] = conv;
                        None
                    }
                },
            },
            RunLine::Parameter { name, value } => match names.parameter(&name) {
                Err(w) => {
                    unrecognized(w, &mut messages);
                    None
                }
                Ok(p) => match read_reals(&value, 1) {
                    Err(e) => Some(fail(e)),
                    Ok(f) => {
                        if let Some(x) = f[0].value {
                            parv = x;
                        }
                        tables.parval[ir - 1][p.index() - 1] = parv;
                        None
                    }
                },
            },
        };
        if let Some(error) = error {
            if matches!(error, RunGetError::ReadError { .. }) {
                tables.nrun = 0;
            }
            return RunGetReport {
                messages,
                warnings,
                error: Some(error),
                latin1,
            };
        }
    }
    RunGetReport {
        messages,
        warnings,
        error: None,
        latin1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_error_message_matches_avl() {
        // Printed by the reference AVL for a file `x.run` whose first line
        // is `:g` (T180 scenario).
        assert_eq!(
            read_error_message("x.run", 1, ":g"),
            "\n Run case file  x.run  read error on line   1::g"
        );
    }

    #[test]
    fn null_value_stores_the_previous_value_of_its_kind() {
        let names = RunNames::new(&[]);
        let mut t = RunTables::zeroed(0);
        let text =
            " Run case  1: a\n Mach = 0.25\n alpha -> CL = 0.75\n CL = ,\n beta -> beta = /\n";
        assert_eq!(read_run(text, &names, &mut t).error, None);
        assert_eq!(t.parval[0][5], 0.25, "CL gets Mach's value");
        assert_eq!(t.conval[0][1], 0.75, "beta gets the CL constraint's value");
        assert_eq!(t.icon[0][1], 2);
    }

    #[test]
    fn values_and_errors() {
        let names = RunNames::new(&[]);
        let mut t = RunTables::zeroed(0);
        let r = read_run(
            " Run case  2: two\n alpha -> CL = 0.5\n Mach = 0.3\n CL = x\n",
            &names,
            &mut t,
        );
        assert_eq!(
            r.error,
            Some(RunGetError::ReadError {
                line: 4,
                text: "CL = x".into()
            })
        );
        assert_eq!(t.nrun, 0);
        assert_eq!(t.icon[1][0], 6);
        assert_eq!(t.conval[1][5], 0.5);
        assert_eq!(t.parval[1][10], 0.3);
        let mut t = RunTables::zeroed(0);
        let r = read_run(" Run case  1: a\n alpha -> CL =\n", &names, &mut t);
        assert_eq!(r.error, Some(RunGetError::AvlCrash { line: 2 }));
        assert_eq!(t.nrun, 1);
    }
}
