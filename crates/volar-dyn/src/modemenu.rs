//! MODE's menu text: the line MODE prints on entry, the run-case table
//! and command list it prints before each command (label 800), its
//! prompt, and the message for a command it does not know.

use volar_io::run::tables::{IPTOT, Parameter, UnitNames};

use volar_io::userio::getint_fields;

use crate::eigen::{EigData, Mode, eig_file, read_eig_file};
use crate::listing::{mode_list, run_list};
use crate::modetime::{TimeMenu, time_menu};
use crate::parmod::{ParmodState, ParmodStop, parmod};
use crate::runchk::{ill_posed_message, run_check};
use volar_io::run::read::RunTables;
use volar_io::userio::askc_split;

/// MODE's command prompt (`ASKC(' .MODE^', ...)`), with the blank line
/// before it.
pub const MODE_PROMPT: &str = "\n .MODE   c>  ";

/// What MODE prints for a command it does not know (a blank line from the
/// prompt's own line end, then the message).
pub const OPTION_NOT_RECOGNIZED: &str = "\n * Option not recognized\n";

/// The line AVL 3.52's MODE prints on entry, a debugging statement left
/// in the source (`write(*,*) 3, parnam(ipixx), '  ', parunch(ipixx)`):
/// the number 3, `PARNAM` of Ixx (10 characters) and the inertia unit
/// (32 bytes).
// Ported from AVL 3.52 amode.f: MODE (entry write)
pub fn mode_entry_line(units: &UnitNames) -> String {
    let name = Parameter::Ixx.name();
    let unit = volar_io::text::byte_field(&units.inertia, 32);
    format!("           3 {}  {unit}\n", String::from_utf8_lossy(&name))
}

/// MODE's menu (label 800): the run-case table header (format 1050),
/// `RUNLST` of `parval` with `irune` marked (0 = all), and the command
/// list (format 1052) with the movie toggle `lsvmov` as `T` or `F`. The
/// prompt ([`MODE_PROMPT`]) follows it.
// Ported from AVL 3.52 amode.f: MODE (formats 1050, 1052)
pub fn mode_menu(parval: &[[f64; IPTOT]], units: &UnitNames, irune: usize, lsvmov: bool) -> String {
    let mut out = String::from("\n  Run-case parameters for eigenmode analyses ... \n");
    out.push_str(&run_list(parval, units, irune));
    out.push_str(" ==========================================================\n\n");
    out.push_str(" \"#\" select run case for eigenmode analysis (0 = all)\n\n");
    out.push_str("  M odify parameters\n\n");
    out.push_str("  N ew eigenmode calculation\n\n");
    out.push_str("  P lot root locus\n");
    out.push_str("  B lowup window\n");
    out.push_str("  R eset to normal size\n");
    out.push_str(" eX amine selected eigenmode\n\n");
    out.push_str("  A nnotate current plot\n");
    out.push_str("  H ardcopy current plot\n");
    out.push_str("  T ime-integration parameters\n");
    out.push_str("  G enerate hardcopy movie toggle  ");
    out.push(if lsvmov { 'T' } else { 'F' });
    out.push_str("\n\n");
    out.push_str("  S ystem matrix output\n");
    out.push_str("  W rite eigenvalues to file\n");
    out.push_str("  D ata file overlay toggle\n\n");
    out.push_str("  Z oom\n");
    out.push_str("  U nzoom\n");
    out
}

/// What MODE prints when a number selects no run case.
pub const CASE_NOT_DEFINED: &str = "\n * Selected new run case is not defined\n";

/// What a MODE command line does as a run-case selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseSelection {
    /// The command is not a number (or starts with `T` or `F`): MODE goes
    /// on to its commands.
    NotANumber,
    /// `IRUNE` becomes this (0 = all run cases).
    Selected(usize),
    /// The number is below 0 or past the last run case
    /// ([`CASE_NOT_DEFINED`]); `IRUNE` stays.
    Undefined,
}

/// MODE's `IINPUT(1)`: the first integer the last command line left.
///
/// A command made of an empty field (`,`) selects whatever this holds, as
/// AVL's `GETINT` leaves a null value's slot alone. AVL starts with an
/// undefined value there (the recorded build said "not defined"), so VOLAR
/// starts with `None`, which selects nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LastInteger(pub Option<i32>);

/// MODE's run-case selection: `GETINT` of the 4-character command
/// (`askc_split`'s first part) with one number. A whole number from 0 to
/// `nrun` selects that run case (0 = all), others are undefined; a
/// command starting with `T` or `F`, or one `GETINT` refuses, is not a
/// selection. An empty field (`,`) selects [`LastInteger`].
// Ported from AVL 3.52 amode.f: MODE (run-case selection)
pub fn select_run_case(command: &str, nrun: usize, last: &mut LastInteger) -> CaseSelection {
    let Ok(fields) = getint_fields(command, 1) else {
        return CaseSelection::NotANumber;
    };
    let Some(field) = fields.first() else {
        return CaseSelection::NotANumber;
    };
    if command.starts_with('T') || command.starts_with('F') {
        return CaseSelection::NotANumber;
    }
    if let Some(v) = field.value {
        // getint_fields gives exact i32 values.
        #[allow(clippy::cast_possible_truncation)]
        let v = v as i32;
        last.0 = Some(v);
    }
    match last.0 {
        #[allow(clippy::cast_sign_loss)]
        Some(v) if v >= 0 && (v as usize) <= nrun => CaseSelection::Selected(v as usize),
        _ => CaseSelection::Undefined,
    }
}

/// `IINPUT(1)` after MODE reads a command's arguments (`GETINT` of
/// `COMARG` into a zeroed array): the first argument when the list read
/// takes it as an integer, even if a later one fails (`q 3 x` leaves 3),
/// else 0 (no argument, an empty field, `2.5`, a word).
///
/// Where AVL stops with a runtime error (`1 ,2`: its field count runs past
/// the line) VOLAR reads the first number.
// Ported from AVL 3.52 amode.f: MODE (command arguments, GETINT)
pub fn arguments_first_integer(arg: &str, last: &mut LastInteger) {
    let first = getint_fields(arg, 1)
        .ok()
        .and_then(|f| f.first().and_then(|f| f.value));
    // getint_fields gives exact i32 values.
    #[allow(clippy::cast_possible_truncation)]
    let v = first.map_or(0, |v| v as i32);
    last.0 = Some(v);
}

/// MODE's eigenvalue overlay (`D` command): AVL's `OVERLAY` flag, the file
/// name `FEVDEF` and the data `EIGINP` read (`NEIGENDAT`, `EVALDAT`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Overlay {
    /// `OVERLAY`: the plots show the file's eigenvalues.
    pub on: bool,
    /// `FEVDEF`: the file name last used (blank until the first `D`).
    pub file: String,
    /// The eigenvalues read from it, kept even when the read failed part
    /// way (AVL leaves them in `EVALDAT`), `None` before any read.
    pub data: Option<EigData>,
}

/// The input ran out where MODE's `D` command reads the file name (AVL
/// stops with a Fortran end-of-file error).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameMissing;

/// The default eigenvalue file name from the configuration file name AVL
/// was given (`FILDEF`, as typed, e.g. `plane` or `plane.avl`): up to and
/// with its first `.`, then `eig`, or the whole name and `.eig`.
// Ported from AVL 3.52 amode.f: MODE (D command, default FEVDEF)
pub fn default_eig_name(fildef: &str) -> String {
    match fildef.find('.') {
        Some(k) => format!("{}eig", &fildef[..=k]),
        None => format!("{}.eig", fildef.trim_end_matches(' ')),
    }
}

/// MODE's `D` command: switch the eigenvalue overlay off, or ask for the
/// file name (the last one, or [`default_eig_name`] of `fildef`, is kept
/// on a blank answer), read it with `read` and [`read_eig_file`], and
/// switch it on when that worked. Returns the terminal text.
///
/// `read` opens a file by the name given (relative to where AVL runs); an
/// `Err` is AVL's "File OPEN error". A line that is not readable is "File
/// READ error" and leaves the overlay off. AVL replots a root-locus plot
/// after switching on; VOLAR has no plots, so nothing follows. A file of
/// fewer than 3 lines stops AVL with a runtime error; VOLAR prints "File
/// READ error" there.
///
/// # Errors
/// [`NameMissing`] when `input` has no line for the file name.
// Ported from AVL 3.52 amode.f: MODE (D command)
pub fn overlay_command<'i>(
    ov: &mut Overlay,
    fildef: &str,
    input: &mut impl Iterator<Item = &'i str>,
    read: impl FnOnce(&str) -> std::io::Result<String>,
) -> Result<String, NameMissing> {
    ov.on = !ov.on;
    if !ov.on {
        return Ok(" Overlay plotting disabled\n".to_string());
    }
    if ov.file.trim_matches(' ').is_empty() {
        ov.file = default_eig_name(fildef);
    }
    let shown = ov.file.trim_end_matches(' ');
    let shown = if shown.is_empty() { " " } else { shown };
    let mut out = format!(" Enter eigenvalue data filename: {shown}\n");
    let answer: String = input.next().ok_or(NameMissing)?.chars().take(256).collect();
    if !answer.trim_matches(' ').is_empty() {
        ov.file = answer;
    }
    // EIGINP clears the old data before it opens the file.
    ov.data = None;
    ov.on = false;
    let Ok(text) = read(ov.file.trim_end_matches(' ')) else {
        out.push_str(" File OPEN error\n");
        return Ok(out);
    };
    match read_eig_file(&text) {
        Ok(data) => {
            let failed = data.read_error;
            ov.data = Some(data);
            if failed {
                out.push_str(" File READ error\n");
            } else {
                ov.on = true;
                out.push_str(" Overlay plotting enabled\n");
            }
        }
        Err(_) => out.push_str(" File READ error\n"),
    }
    Ok(out)
}

/// MODE's state that outlives one command: `IRUNE` (0 = all run cases),
/// the stale `IINPUT(1)`, the `T` menu, the overlay and the movie toggle
/// `LSVMOV`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModeSession {
    /// `IRUNE`: the run case the commands work on, 0 for all.
    pub irune: usize,
    /// `IINPUT(1)` as the last command line left it.
    pub last: LastInteger,
    /// The `T` menu's settings and stale number.
    pub time: TimeMenu,
    /// The `D` command's overlay (`OVERLAY` is switched off on entry).
    pub overlay: Overlay,
    /// `LSVMOV`: the `G` command's movie toggle.
    pub lsvmov: bool,
    /// `NEIGEN`, `EVAL`, `EVEC`: the eigenmodes `N` or `C` computed, per
    /// run case (index from 0; empty when none were computed).
    pub modes: Vec<Vec<Mode>>,
    /// Whether a root-locus plot was drawn in this session (plotlib's
    /// `N_PRIM > 0`, which `REPLOT` checks for `H` and `U`; it outlives
    /// MODE's exit, unlike `LPLOT` and `CHPLOT`). Set by `N`, `C`, `P`
    /// and `R` when modes exist (T1055).
    pub plotted: bool,
}

/// What MODE's `N` and `C` commands need from a flow solver (`volar-aero`
/// implements it on its OPER solver).
pub trait ModeSolver: std::fmt::Debug {
    /// `NVTOT`: the flight variables and controls, so `RUNCHK` reads
    /// that many constraints of each run case.
    fn n_variables(&self) -> usize;

    /// `EXEC` on run case `ir` (from 1) of `tables` with MODE's 10
    /// iterations from the state the session holds, writing what `EXEC`
    /// prints to `out` and storing the converged values in the run case
    /// as `EXEC` does; then `SYSMAT` (or `APPMAT` when `approximate`) at
    /// the state `EXEC` left, and the eigenmodes (`EIGSOL`).
    ///
    /// # Errors
    /// A text naming what VOLAR does not replay (a trim error AVL goes on
    /// from with NaN, a refused system, a failed eigensolver).
    fn eigenmodes(
        &mut self,
        tables: &mut RunTables,
        ir: usize,
        approximate: bool,
        out: &mut String,
    ) -> Result<Vec<Mode>, String>;

    /// MODE's `S` (`approximate` false) and `SC` on run case `ir`: the
    /// run case's alpha, beta and rates set as the state `EXEC` starts
    /// from, `EXEC` with MODE's 10 iterations (its text to `out`, the
    /// converged values stored), then `SYSMAT`'s (or `APPMAT`'s) system
    /// printed by `SYSSHO` ([`crate::listing::sys_text`]), returned.
    ///
    /// # Errors
    /// As [`ModeSolver::eigenmodes`]; a solver that does not replay these
    /// commands says so (the default).
    fn system_text(
        &mut self,
        tables: &mut RunTables,
        ir: usize,
        approximate: bool,
        out: &mut String,
    ) -> Result<String, String> {
        let _ = (tables, ir, approximate, out);
        Err("MODE's S and SC are not replayed by this solver".to_string())
    }
}

/// What MODE's `S` and `SC` left undone: the replay stops there.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SystemStop {
    /// The input ended at the file name or the overwrite question.
    InputEnded,
    /// A file name was given but no [`EigSave`] to write it with.
    NoFiles,
    /// The solver stopped.
    Solver(String),
    /// See [`ModeStop::WriteFailed`].
    WriteFailed(String),
}

/// MODE's `S` (`approximate` false) and `SC`: for `IRUNE`'s run case (all
/// when 0) in order, " Run case  N...", `RUNCHK`, the solver's
/// [`ModeSolver::system_text`] printed, then "Enter output filename (or
/// <Return>): ". A blank answer goes on to the next case; a name writes
/// the same text to that file (after `LOWRIT`'s question when it exists;
/// an answer starting with `N` or `n` goes on to the next case) and
/// returns to the menu without the remaining cases, as AVL's `GO TO 800`
/// does; a file that cannot be made prints "* File OPEN error" and goes
/// on. Leading and trailing blanks of the name are dropped (`STRIP`).
// Ported from AVL 3.52 amode.f: MODE (commands S and SC)
fn system_command<'i>(
    s: &ModeSession,
    cx: &mut ModeContext<'_>,
    approximate: bool,
    save: Option<&mut EigSave<'_>>,
    input: &mut impl Iterator<Item = &'i str>,
    out: &mut String,
) -> Result<(), SystemStop> {
    let solver = cx.solver.as_deref_mut().expect("checked by the caller");
    let mut save = save;
    let (ir1, ir2) = if s.irune == 0 {
        (1, cx.tables.nrun)
    } else {
        (s.irune, s.irune)
    };
    let nv = solver.n_variables();
    for ir in ir1..=ir2 {
        out.push_str(&format!(
            "\n Run case{}...\n",
            volar_io::fortran_fmt::fortran_i(ir as i64, 3)
        ));
        let icon = &cx.tables.icon[ir - 1];
        if !run_check(&icon[..nv.min(icon.len())]) {
            out.push_str(&ill_posed_message(ir));
            continue;
        }
        let text = solver
            .system_text(cx.tables, ir, approximate, out)
            .map_err(SystemStop::Solver)?;
        out.push_str(&text);
        out.push_str("\n Enter output filename (or <Return>): ");
        let line: String = input
            .next()
            .ok_or(SystemStop::InputEnded)?
            .chars()
            .take(256)
            .collect();
        let name = line.trim_matches(' ');
        if name.is_empty() {
            continue;
        }
        let Some(save) = save.as_deref_mut() else {
            return Err(SystemStop::NoFiles);
        };
        if save.files.exists(name) {
            let padded: String = format!("{:<256}", name).chars().take(256).collect();
            let k = padded.find(' ').map_or(0, |k| k + 1);
            out.push_str(&format!(" File  {} exists.  Overwrite?  Y\n", &padded[..k]));
            let ans = input.next().ok_or(SystemStop::InputEnded)?;
            if matches!(ans.chars().next(), Some('N' | 'n')) {
                continue;
            }
        }
        match save.files.write(name, &text) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == not_whole() => {
                return Err(SystemStop::WriteFailed(e.to_string()));
            }
            Err(_) => out.push_str(" * File OPEN error\n"),
        }
    }
    Ok(())
}

/// Why [`mode_session`] stopped before the blank line that leaves MODE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModeStop {
    /// The input ended while MODE waited for a line.
    InputEnded,
    /// The `M` command's `PARMOD` stopped.
    Parmod(ParmodStop),
    /// A command VOLAR does not replay here (plots: `P`, `B`, `R`, `X`,
    /// `A`, `H`, `U`; `N`, `C`, `S` and `SC` without a [`ModeSolver`];
    /// `W` without an [`EigSave`]; a file name for `S` or `SC` without
    /// one), as `askc_split` gave it.
    Unsupported(String),
    /// `N` or `C` stopped at what the [`ModeSolver`] does not replay.
    Solver(String),
    /// `W`, `S` or `SC` opened its file and could not write it whole (a full
    /// disk), which ends AVL: the file and why (T3593).
    WriteFailed(String),
}

/// The stop in a sentence, after "MODE stopped: " (T3908).
impl std::fmt::Display for ModeStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InputEnded => ParmodStop::InputEnded.fmt(f),
            Self::Parmod(stop) => stop.fmt(f),
            Self::Unsupported(command) => {
                write!(
                    f,
                    "VOLAR does not replay the command {:?}",
                    command.trim_end()
                )
            }
            Self::Solver(why) => f.write_str(why),
            Self::WriteFailed(why) => {
                write!(f, "can't write {why} (AVL ends there with an error too)")
            }
        }
    }
}

impl std::error::Error for ModeStop {}

/// What [`mode_session`] works on besides its own state.
#[derive(Debug)]
pub struct ModeContext<'a> {
    /// The run-case tables `M` changes.
    pub tables: &'a mut RunTables,
    /// `IRUN`, OPER's current case (from 1): `M`'s `-` may move it, and
    /// MODE puts it back on the way out.
    pub irun: &'a mut usize,
    /// The unit names of the listings.
    pub units: &'a UnitNames,
    /// `FILDEF`, the configuration name AVL was given (for `D`'s default).
    pub fildef: &'a str,
    /// The flow solver `N` and `C` trim with, if any.
    pub solver: Option<&'a mut dyn ModeSolver>,
}

/// Where MODE's `W` command writes eigenvalue files, by the name typed
/// (relative to where AVL runs).
pub trait EigFiles {
    /// Whether a file of that name exists (`EIGOUT`'s `OPEN` with
    /// `STATUS='OLD'` works), so `LOWRIT` asks before overwriting it.
    fn exists(&self, name: &str) -> bool;

    /// Writes the whole file, replacing any old one. An `Err` is
    /// `EIGOUT`'s silent `OPEN` error (label 80), but for one of the kind
    /// `WriteZero` (T3593): the file was opened and could not be written
    /// whole, which ends AVL. `text` stands for its
    /// Latin-1 bytes inside [`volar_io::text::with_latin1_widths`].
    ///
    /// # Errors
    /// The file could not be written.
    fn write(&mut self, name: &str, text: &str) -> std::io::Result<()>;
}

/// [`EigFiles`] in a folder of the file system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EigFolder(pub std::path::PathBuf);

impl EigFolder {
    /// The file AVL opens for the typed `name`.
    fn path(&self, name: &str) -> std::path::PathBuf {
        let latin1 = volar_io::text::latin1_widths();
        self.0.join(&*volar_io::text::typed_file_name(name, latin1))
    }
}

impl EigFiles for EigFolder {
    fn exists(&self, name: &str) -> bool {
        self.path(name).is_file()
    }

    fn write(&mut self, name: &str, text: &str) -> std::io::Result<()> {
        use std::io::Write;
        let path = self.path(name);
        std::fs::File::create(&path)?
            .write_all(&volar_io::text::text_bytes(text))
            .map_err(|e| std::io::Error::new(not_whole(), format!("{}: {e}", path.display())))
    }
}

/// The kind of [`EigFiles::write`]'s error for a file that is not whole.
const fn not_whole() -> std::io::ErrorKind {
    std::io::ErrorKind::WriteZero
}

/// What MODE's `W` command needs: the configuration title (`TITLE`, the
/// file's first line) and where files go.
pub struct EigSave<'a> {
    /// `TITLE`, the `.avl` file's title.
    pub title: &'a str,
    /// Where the file is written.
    pub files: &'a mut dyn EigFiles,
}

impl std::fmt::Debug for EigSave<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EigSave")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

/// MODE's `W` command: the file-name prompt (the last name `D` or `W`
/// used, or [`default_eig_name`] of `fildef`, kept on a blank answer),
/// `LOWRIT`'s question when the file exists (an answer starting with `N`
/// or `n` keeps the file: "Eigenvalues not saved."; anything else,
/// a blank line too, overwrites it), then [`eig_file`] of the
/// eigenvalues `N` or `C` left for `IRUNE`'s run case, or for every run
/// case of `nrun` when `IRUNE` is 0 (none for a case never computed, so
/// `W` before `N` writes the three header lines). A failed write prints
/// nothing, as `EIGOUT`'s `OPEN` error. The terminal text goes to `out`,
/// also when the input ends.
///
/// `LOWRIT` shows the name up to and with its first blank (AVL's
/// `FNAME(1:K)`, the whole name and one blank for a name without one).
///
/// # Errors
/// [`ModeStop::InputEnded`] when `input` has no line for the name or the
/// answer, [`ModeStop::WriteFailed`] for a file that is not whole.
// Ported from AVL 3.52 amode.f: MODE (W command)
// Ported from AVL 3.52 amode.f: EIGOUT
// Ported from AVL 3.52 avl.f: LOWRIT
pub fn save_command<'i>(
    s: &mut ModeSession,
    nrun: usize,
    fildef: &str,
    save: &mut EigSave<'_>,
    input: &mut impl Iterator<Item = &'i str>,
    out: &mut String,
) -> Result<(), ModeStop> {
    let ov = &mut s.overlay;
    if ov.file.starts_with(' ') || ov.file.is_empty() {
        ov.file = default_eig_name(fildef);
    }
    let shown = ov.file.trim_end_matches(' ');
    let shown = if shown.is_empty() { " " } else { shown };
    out.push_str(&format!(" Enter eigenvalue save filename: {shown}\n"));
    let answer: String = input
        .next()
        .ok_or(ModeStop::InputEnded)?
        .chars()
        .take(256)
        .collect();
    if !answer.trim_matches(' ').is_empty() {
        ov.file = answer;
    }
    let name = ov.file.trim_end_matches(' ').to_string();
    if save.files.exists(&name) {
        let padded: String = format!("{:<256}", ov.file).chars().take(256).collect();
        let k = padded.find(' ').map_or(0, |k| k + 1);
        out.push_str(&format!(" File  {} exists.  Overwrite?  Y\n", &padded[..k]));
        let ans = input.next().ok_or(ModeStop::InputEnded)?;
        if matches!(ans.chars().next(), Some('N' | 'n')) {
            out.push_str(" Eigenvalues not saved.\n");
            return Ok(());
        }
    }
    let (ir1, ir2) = if s.irune == 0 {
        (1, nrun)
    } else {
        (s.irune, s.irune)
    };
    let runs: Vec<_> = (ir1..=ir2)
        .map(|ir| {
            let values = s
                .modes
                .get(ir - 1)
                .map_or_else(Vec::new, |m| m.iter().map(|mode| mode.value).collect());
            (ir, values)
        })
        .collect();
    // EIGOUT's OPEN error (label 80) prints nothing.
    match save.files.write(&name, &eig_file(save.title, &runs)) {
        Err(e) if e.kind() == not_whole() => Err(ModeStop::WriteFailed(e.to_string())),
        _ => Ok(()),
    }
}

const UNSUPPORTED: [&str; 5] = ["N   ", "C   ", "S   ", "SC  ", "W   "];

/// AVL's answer to `P`, `R` and `X` when no run case of the selection has
/// eigenmodes.
const NO_MODES: &str = " First compute eigenmodes with N command\n";

/// MODE's `N` (`approximate` false) and `C`: for `IRUNE`'s run case (all
/// when 0) in order, `RUNCHK` ("** Skipping ill-posed run case"), then the
/// solver's `EXEC`, system and eigenmodes, stored in the session, and the
/// listing `EIGLST` prints after a blank line.
// Ported from AVL 3.52 amode.f: MODE (commands N and C)
fn eigenmode_command(
    s: &mut ModeSession,
    cx: &mut ModeContext<'_>,
    approximate: bool,
    out: &mut String,
) -> Result<bool, String> {
    let solver = cx.solver.as_deref_mut().expect("checked by the caller");
    let mut plotted = false;
    let (ir1, ir2) = if s.irune == 0 {
        (1, cx.tables.nrun)
    } else {
        (s.irune, s.irune)
    };
    if s.modes.len() < cx.tables.nrun {
        s.modes.resize(cx.tables.nrun, Vec::new());
    }
    let nv = solver.n_variables();
    for ir in ir1..=ir2 {
        let icon = &cx.tables.icon[ir - 1];
        if !run_check(&icon[..nv.min(icon.len())]) {
            out.push_str(&ill_posed_message(ir));
            continue;
        }
        let modes = solver.eigenmodes(cx.tables, ir, approximate, out)?;
        let title = cx.tables.titles[ir - 1]
            .clone()
            .unwrap_or_else(|| volar_io::run::tables::UNNAMED.to_string());
        out.push('\n');
        out.push_str(&mode_list(ir, &title, &modes));
        s.modes[ir - 1] = modes;
        // PLEMAP draws the root locus of the cases so far.
        plotted = true;
    }
    Ok(plotted)
}

/// Whether a run case of `IRUNE`'s selection (all `nrun` when 0) has
/// eigenmodes (`NEIGEN(IR) > 0`).
fn has_modes(s: &ModeSession, nrun: usize) -> bool {
    let (ir1, ir2) = if s.irune == 0 {
        (1, nrun)
    } else {
        (s.irune, s.irune)
    };
    (ir1..=ir2).any(|ir| s.modes.get(ir - 1).is_some_and(|m| !m.is_empty()))
}

/// One call of AVL's MODE menu, replayed line by line: the entry line,
/// then the menu before each command and the prompt, for the commands
/// that need no plot: a run-case number, `?`, `M` (`PARMOD` on `IRUNE`),
/// `T`, `D` (files opened with `read`), `G`, `Z` ("No plot to zoom", the
/// prompt without the menu), `N` and `C` with `cx.solver` (the
/// eigenmodes, kept in `s.modes`), unknown commands and the blank line
/// that leaves (`IRUN` restored). The plot commands answer as AVL does
/// without a plot (T1055): `P`, `R`, `X` "First compute eigenmodes with N
/// command" (prompt only) when no selected case has modes, `B` "No plot to
/// blow up" (prompt only), `A` "No active plot" before a plot of this
/// MODE call, `H` and `U` "No active plot" before any plot of the session;
/// once modes exist `P`, `R` and `U` redraw (no text). Returns the
/// terminal text.
///
/// # Errors
/// [`ModeStop`] when the input ends, `PARMOD` stops, or a command needs
/// what VOLAR does not replay here.
// Ported from AVL 3.52 amode.f: MODE (menu loop)
pub fn mode_session<'i>(
    s: &mut ModeSession,
    cx: &mut ModeContext<'_>,
    input: impl IntoIterator<Item = &'i str>,
    read: impl FnMut(&str) -> std::io::Result<String>,
) -> (String, Result<(), ModeStop>) {
    mode_session_with_files(s, cx, input, read, None)
}

/// [`mode_session`] with MODE's `W` command when `save` is given
/// ([`save_command`]; without it `W` stops the replay as unsupported).
///
/// # Errors
/// As [`mode_session`]; `W` stops it with [`ModeStop::InputEnded`] when
/// the input ends at its file name or overwrite question.
// Ported from AVL 3.52 amode.f: MODE (menu loop)
pub fn mode_session_with_files<'i>(
    s: &mut ModeSession,
    cx: &mut ModeContext<'_>,
    input: impl IntoIterator<Item = &'i str>,
    mut read: impl FnMut(&str) -> std::io::Result<String>,
    mut save: Option<EigSave<'_>>,
) -> (String, Result<(), ModeStop>) {
    let mut lines = input.into_iter();
    let irun0 = *cx.irun;
    let mut out = mode_entry_line(cx.units);
    s.overlay.on = false;
    // CHPLOT == 'P ' and LPLOT, both reset on MODE's entry.
    let (mut chplot, mut lplot) = (false, false);
    let mut menu = true;
    let r = loop {
        if menu {
            out.push_str(&mode_menu(
                &cx.tables.parval[..cx.tables.nrun],
                cx.units,
                s.irune,
                s.lsvmov,
            ));
        }
        menu = true;
        out.push_str(MODE_PROMPT);
        let Some(line) = lines.next() else {
            break Err(ModeStop::InputEnded);
        };
        let (com, arg) = askc_split(line);
        if com == "    " {
            *cx.irun = irun0;
            break Ok(());
        }
        if com == "?   " {
            continue;
        }
        match select_run_case(&com, cx.tables.nrun, &mut s.last) {
            CaseSelection::Selected(ir) => {
                s.irune = ir;
                continue;
            }
            CaseSelection::Undefined => {
                out.push_str(CASE_NOT_DEFINED);
                continue;
            }
            CaseSelection::NotANumber => arguments_first_integer(&arg, &mut s.last),
        }
        match com.as_str() {
            "M   " => {
                let mut st = ParmodState {
                    tables: cx.tables,
                    irun: cx.irun,
                    irune: &mut s.irune,
                };
                let ire = *st.irune;
                let (text, end) = parmod(&mut st, cx.units, ire, lines.by_ref());
                out.push_str(&text);
                if let Err(e) = end {
                    break Err(ModeStop::Parmod(e));
                }
            }
            "T   " => {
                let (text, end) = time_menu(&mut s.time, lines.by_ref());
                out.push_str(&text);
                if end.is_err() {
                    break Err(ModeStop::InputEnded);
                }
                menu = false;
            }
            "D   " => match overlay_command(&mut s.overlay, cx.fildef, &mut lines, &mut read) {
                Ok(text) => out.push_str(&text),
                Err(NameMissing) => break Err(ModeStop::InputEnded),
            },
            "G   " => s.lsvmov = !s.lsvmov,
            "Z   " if !chplot => {
                out.push_str(" No plot to zoom\n");
                menu = false;
            }
            "P   " | "R   " | "X   " if !has_modes(s, cx.tables.nrun) => {
                out.push_str(NO_MODES);
                menu = false;
            }
            "P   " | "R   " => {
                // The root locus redrawn (R at normal size): no text.
                chplot = true;
                lplot = true;
                s.plotted = true;
            }
            "B   " if !chplot => {
                out.push_str(" No plot to blow up\n");
                menu = false;
            }
            "A   " if !lplot => out.push_str(" No active plot\n"),
            "H   " | "U   " if !s.plotted => {
                // REPLOT with nothing logged; H also ends LPLOT.
                out.push_str(" No active plot\n");
                if com == "H   " {
                    lplot = false;
                }
            }
            "U   " => {} // the plot redrawn unzoomed: no text
            // The cursor (X, B, Z on a plot), annotation (A) and the
            // PostScript hardcopy (H) need a screen or a plot file.
            "X   " | "B   " | "Z   " | "A   " | "H   " => break Err(ModeStop::Unsupported(com)),
            "W   " if save.is_some() => {
                let save = save.as_mut().expect("checked by the guard");
                let saved = save_command(s, cx.tables.nrun, cx.fildef, save, &mut lines, &mut out);
                if let Err(stop) = saved {
                    break Err(stop);
                }
            }
            "S   " | "SC  " if cx.solver.is_some() => {
                match system_command(s, cx, com == "SC  ", save.as_mut(), &mut lines, &mut out) {
                    Ok(()) => {}
                    Err(SystemStop::InputEnded) => break Err(ModeStop::InputEnded),
                    Err(SystemStop::WriteFailed(why)) => break Err(ModeStop::WriteFailed(why)),
                    Err(SystemStop::NoFiles) => break Err(ModeStop::Unsupported(com)),
                    Err(SystemStop::Solver(e)) => break Err(ModeStop::Solver(e)),
                }
            }
            "N   " | "C   " if cx.solver.is_some() => {
                match eigenmode_command(s, cx, com == "C   ", &mut out) {
                    Ok(drawn) => {
                        chplot = true;
                        if drawn {
                            lplot = true;
                            s.plotted = true;
                        }
                    }
                    Err(e) => break Err(ModeStop::Solver(e)),
                }
            }
            c if UNSUPPORTED.contains(&c) => break Err(ModeStop::Unsupported(com)),
            _ => out.push_str(OPTION_NOT_RECOGNIZED),
        }
    };
    (out, r)
}
